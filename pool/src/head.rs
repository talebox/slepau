//! Manifests, signed heads, and the per-dataset sequence high-water.

use std::{
	collections::{BTreeMap, BTreeSet},
	fs,
	path::{Path, PathBuf},
	sync::{Mutex, MutexGuard, RwLock},
};

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use log::warn;
use serde::{Deserialize, Serialize};

use crate::{
	PoolError, PoolResult,
	release::is_channel_dataset,
	seal::{Address, read_key, write_key},
	store::{DirLock, mkdir, read_dir, remove_ok, sweep_partials_in, write_atomic},
};

/// `<pool>/enrolled.json` — every node key a record ever enrolled
/// here, kept on top of whatever doc is in force. What a head *on disk* is
/// believed against ([`Heads::believed`]).
///
/// Accepting is exact — the doc in force and nothing else — so a key's
/// heads can only have landed here while it was enrolled. Reading them back
/// against the set in force alone made a doc that dropped a node unbelieve
/// its whole history: the mark couldn't reach those blobs and the sweep took
/// them (POOL-5). Remembering who was ever enrolled is the cheaper of the two
/// honest fixes — one small file, no per-head record, no doc epochs in the
/// pool — and honest for the same reason accept is exact.
pub const ENROLLED_FILE: &str = "enrolled.json";

/// The record at [`ENROLLED_FILE`]: hex node keys.
#[derive(Serialize, Deserialize, Default)]
struct Enrolled {
	ever: Vec<String>,
}

/// Manifest layout version. A manifest from a newer pool is refused.
pub const MANIFEST_FORMAT: u32 = 1;

/// **Head layout version — the one this build writes and reads.**
///
/// A head is always format 3: ops and marks both ride it when it has them,
/// and a head with nothing to say still says so at the same number. There is
/// no older layout to fall back to — the clean cut deleted the formats this
/// build no longer signs — so a head at anything else is refused by
/// **version**: a higher one as [`PoolError::FromTheFuture`], a lower one as
/// [`PoolError::Format`]. The difference is the point. A peer mid-release is
/// a release to finish; a signature failure is a key bug to hunt at midnight,
/// and no version mismatch ever reads as one.
pub const HEAD_FORMAT: u32 = 3;

/// **A head that isn't [`HEAD_FORMAT`] is refused by version, never by
/// signature** — the why is at the constant. Shared by
/// [`SignedHead::verify_any`] and [`format_verdict`]'s pre-parse so one
/// sentence covers both.
///
/// There is no compat reader behind this: the clean-install rule
/// (`docs/family_services.md`) says an old layout is *said*, not read.
pub fn check_format(format: u32) -> PoolResult<()> {
	if format > HEAD_FORMAT {
		return Err(PoolError::FromTheFuture {
			what: "head",
			found: format,
			understood: HEAD_FORMAT,
		});
	}
	if format < HEAD_FORMAT {
		return Err(PoolError::Format(format!(
			"A head at format {format} is older than the only layout this build writes \
			 (format {HEAD_FORMAT}); upgrade the box that wrote it."
		)));
	}
	Ok(())
}

/// Just enough of a head to read its format, for a head this build may not
/// be able to parse at all — the same move `release::FormatPeek` makes one
/// format over.
#[derive(Deserialize)]
struct FormatPeek {
	head: FormatOnly,
}

#[derive(Deserialize)]
struct FormatOnly {
	#[serde(default)]
	format: u32,
}

/// The version verdict on raw head JSON, *before* the whole head is parsed.
///
/// Serde reports the older layout as `missing field 'ops'`, which reads as
/// corruption; the truth is a format question, and corruption is a different
/// remedy from an upgrade. [`Heads::read`] and `exit::read_heads` both ask
/// here first, so a head from another build is refused by version in one
/// voice — and nothing builds a compat reader for it (the clean-install
/// rule, `docs/family_services.md`).
pub fn format_verdict(bytes: &[u8]) -> Option<PoolError> {
	serde_json::from_slice::<FormatPeek>(bytes)
		.ok()
		.and_then(|peek| check_format(peek.head.format).err())
}

/// The top of the sequence space a head may actually use — everything above
/// is a reserved band, refused at accept.
///
/// No honest dataset gets within light-years of `u64::MAX / 2` (a head a
/// second for ten billion years doesn't), so a sequence up there is poison
/// or disk corruption, never history. Reserving the band is what makes a
/// high-water found in it *provably* corrupt — no accept can have written
/// it — and therefore safe to rebuild from the heads on disk
/// ([`Heads::high_water`]) instead of wedging the dataset forever.
pub const SEQ_CEILING: u64 = u64::MAX / 2;

/// How many bytes of a head an [`Applied`] set may be.
///
/// A head rides [`common::wire::WIRE_MAX_BYTES`] — 4 KiB, a control plane on
/// purpose — and everything else in one is a few hundred bytes, so this is
/// the room there is with the margin a signature and a JSON envelope need.
/// A ceiling and not a page size: news that doesn't fit rides the next head,
/// and the entries it would have cleared clear on the union that was always
/// going to happen anyway.
pub const APPLIED_MAX_BYTES: usize = 2048;

/// The ordered chunk list a snapshot reassembles from. Sealed like any other
/// blob, so a keyless holder learns nothing from it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
	pub format: u32,
	/// [`crate::chunker::CHUNKER_VERSION`] at the time of the cut. Restore
	/// doesn't need it (the chunk list is explicit) — it exists so a
	/// parameter change is visible instead of silently re-splitting the world.
	pub chunker: u32,
	/// Plaintext length, checked on reassembly.
	pub len: u64,
	pub chunks: Vec<Address>,
}

impl Manifest {
	/// [`MANIFEST_FORMAT`]'s one parse — every reader of a manifest goes
	/// through here, so a newer layout is refused in one voice. `Pool` calls
	/// it through `Pool::manifest_at`; offline `verify`, which has no pool and
	/// no keyring, calls it directly for a release document it reassembles
	/// itself.
	pub fn parse(bytes: &[u8]) -> PoolResult<Self> {
		let manifest: Self = serde_json::from_slice(bytes)
			.map_err(|e| PoolError::Format(format!("manifest: {e}")))?;
		if manifest.format > MANIFEST_FORMAT {
			return Err(PoolError::FromTheFuture {
				what: "manifest",
				found: manifest.format,
				understood: MANIFEST_FORMAT,
			});
		}
		Ok(manifest)
	}
}

/// **What the pen applied, and the per-author marks the seal covers** —
/// both riding the head it already signs.
///
/// `(user, op)` pairs, exactly as `client::union::Held` names them, because
/// a dedupe ring is keyed per user and two campers colliding on a 32-bit
/// proquint must not make one of them invisible.
///
/// A journal that hears a head learns which of its entries landed — without
/// the socket that queued them, and without asking anybody. That is the
/// whole of D3 (`docs/talebox_implementation.md`): a carrier clears what it
/// relayed, a stage clears what a camper drained through some other door,
/// and neither costs a round trip.
///
/// **Why it is inside the head and not beside it.** An ack empties a queue,
/// so an ack anybody could mint is silent loss — the one failure promise 2
/// exists to refuse. Riding *inside* the head means the owner's signature
/// already covers it ([`Head::signing_payload`]), the high-water already
/// orders it, and [`Heads::accept`] already persists it: nothing new to
/// verify, nothing new to store, and one anti-rollback rule instead of two.
///
/// **A window, not a ledger.** [`APPLIED_MAX_BYTES`] of news, newest first;
/// what doesn't fit rides the next head. The complete answer is still the
/// union verb asking the pen directly — this is the half that costs
/// nothing.
///
/// **Marks ride beside the ops window.** The two halves are fields, not one
/// nested blob, so each reads as itself: `{ "ops": …, "marks": … }` when
/// marks are there, and an ops-only window is `{ "ops": … }`. The head's
/// canonical bytes are not this JSON — [`Head::signing_payload`] is — so the
/// shape is free to say exactly what it holds.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Applied {
	/// `(user, op)` pairs, newest first per user — the D3 window.
	ops: BTreeMap<String, Vec<String>>,
	/// Per-author marks — the monotone half, absent when the head has none.
	#[serde(default, skip_serializing_if = "Marks::is_empty")]
	marks: Marks,
}

/// **The per-author marks a seal carries.**
///
/// `author → n`, where `n` is how many of that author's facts the fold
/// behind the seal includes, in the log's per-author order: each author's
/// facts as their author minted them, which is the order union ships a run
/// (`client::union` ships runs FIFO and intact).
///
/// **A count, not an op id**, because *lower* has to mean something for the
/// rule this type exists for: a replica refuses a mark lower than one it has
/// already seen, for that author only. Op ids are random proquints with no
/// order; the count is monotone wherever facts only append, and two replicas
/// holding the same facts of one author hold the same prefix of them.
///
/// The union of the marks advertised by live seals is the oldest thing
/// anyone still needs — what GC may keep, and nothing older
/// (`docs/replication.md`, "Author marks, not high-waters").
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(transparent)]
pub struct Marks(BTreeMap<String, u64>);

impl Marks {
	pub fn is_empty(&self) -> bool { self.0.is_empty() }

	/// Authors named here.
	pub fn len(&self) -> usize { self.0.len() }

	/// One author's mark; `0` for an author the seal says nothing about.
	pub fn get(&self, author: &str) -> u64 { self.0.get(author).copied().unwrap_or(0) }

	/// Every `(author, mark)`, in author order.
	pub fn iter(&self) -> impl Iterator<Item = (&str, u64)> {
		self.0.iter().map(|(author, mark)| (author.as_str(), *mark))
	}

	/// Raises one author's mark. `false` when it was already at least this —
	/// a mark only ever rises, so a replay moves nothing.
	pub fn raise(&mut self, author: &str, mark: u64) -> bool {
		if mark <= self.get(author) {
			return false;
		}
		self.0.insert(author.to_owned(), mark);
		true
	}

	/// The per-author max of `other`, folded into `self`. `true` when
	/// anything moved — what a `high.json` write needs to know.
	pub fn merge(&mut self, other: &Marks) -> bool {
		let mut moved = false;
		for (author, mark) in other.iter() {
			moved |= self.raise(author, mark);
		}
		moved
	}

	/// **The first rollback this mark carries against one already seen**: an
	/// author `self` claims lower than `seen` does, with both numbers. `None`
	/// when every author `self` names is at or above `seen`.
	///
	/// An author `self` does not name is **not** a rollback and not a
	/// promise: a head that predates marks, or a sealer that hasn't seen that
	/// author's latest, is silent about them, not claiming zero. Reading
	/// silence as zero would refuse every old head and every lagging replica,
	/// which is the opposite of what the migration rule asks.
	pub fn rollback(&self, seen: &Marks) -> Option<(&str, u64, u64)> {
		self
			.iter()
			.find(|(author, mark)| *mark < seen.get(author))
			.map(|(author, mark)| (author, mark, seen.get(author)))
	}

	/// What a head signs of this, appended to the payload by
	/// [`Head::signing_payload`] after the ops window.
	///
	/// **Nothing at all when it is empty**, so a head with no marks signs the
	/// ops window alone — and a head with neither signs nothing extra, which is
	/// the payload a bare manifest head always had.
	fn sign_into(&self, out: &mut Vec<u8>) {
		if self.is_empty() {
			return;
		}
		out.extend_from_slice(&(self.0.len() as u32).to_le_bytes());
		for (author, mark) in &self.0 {
			out.extend_from_slice(&(author.len() as u32).to_le_bytes());
			out.extend_from_slice(author.as_bytes());
			out.extend_from_slice(&mark.to_le_bytes());
		}
	}
}

impl FromIterator<(String, u64)> for Marks {
	fn from_iter<I: IntoIterator<Item = (String, u64)>>(pairs: I) -> Self {
		let mut marks = Marks::default();
		for (author, mark) in pairs {
			marks.raise(&author, mark);
		}
		marks
	}
}

impl Applied {
	pub fn is_empty(&self) -> bool { self.ops.is_empty() && self.marks.is_empty() }

	/// Ops named here, across everybody.
	pub fn len(&self) -> usize { self.ops.values().map(Vec::len).sum() }

	/// The per-author marks the seal covers.
	pub fn marks(&self) -> &Marks { &self.marks }

	/// The same window, with the marks a fold leaves behind.
	pub fn with_marks(mut self, marks: Marks) -> Self {
		self.marks = marks;
		self
	}

	/// Roughly what this costs a head, in the JSON it will be sent as —
	/// always a little over, never under.
	///
	/// Counted rather than serialized, because the one caller that must not
	/// be fooled is [`SignedHead::verify_any`] deciding whether a stranger's
	/// head is over the ceiling — and a check that has to build the thing it
	/// is bounding first is not a bound.
	///
	/// **Over-counts because every name here is `[a-z0-9_]`**: ops are
	/// proquints and user names are `common::stage`'s file-safe grammar, so
	/// no string a pen puts in this map costs serde more than its own length.
	/// A name that needed escaping would cost up to six bytes a character and
	/// this would be an under-count — which is the second reason a head off a
	/// wire is bounded there too (`common::wire::WIRE_MAX_BYTES`), by the
	/// bytes that actually arrived rather than by anybody's arithmetic.
	pub fn size(&self) -> usize {
		// `{"ops":{}}` is ten bytes; every entry can cost at most its strings
		// plus the quotes, brackets and commas serde puts around them.
		let mut size = 10
			+ self
				.ops
				.iter()
				.map(|(user, ops)| {
					// "user":[],  and  "op",
					user.len() + 6 + ops.iter().map(|op| op.len() + 3).sum::<usize>()
				})
				.sum::<usize>();
		if self.marks.is_empty() {
			return size;
		}
		// `,"marks":{}` and one `"author":n,` each, counted the same
		// over-generous way: author names are `[a-z0-9_]`, and a u64 never
		// writes more than twenty digits.
		size += 11
			+ self
				.marks
				.iter()
				.map(|(author, mark)| author.len() + 4 + mark.to_string().len())
				.sum::<usize>();
		size
	}

	/// Adds one op if there is room for it. `false` is a full head, and the
	/// caller stops — it was handing them over newest first, so what is left
	/// is the oldest news and the least missed.
	pub fn push(&mut self, user: &str, op: &str) -> bool {
		if self.has(user, op) {
			return true;
		}
		if self.size() + user.len() + op.len() + 9 > APPLIED_MAX_BYTES {
			return false;
		}
		self
			.ops
			.entry(user.to_owned())
			.or_default()
			.push(op.to_owned());
		true
	}

	pub fn has(&self, user: &str, op: &str) -> bool {
		self
			.ops
			.get(user)
			.is_some_and(|ops| ops.iter().any(|v| v == op))
	}

	/// Every `(user, op)` in it, in the order a head signs them.
	pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
		self
			.ops
			.iter()
			.flat_map(|(user, ops)| ops.iter().map(move |op| (user.as_str(), op.as_str())))
	}

	/// What a head signs of this: the ops window, nothing when it is empty.
	///
	/// [`Head::signing_payload`] appends the marks after this; a head with
	/// neither ops nor marks adds no bytes at all.
	fn sign_into(&self, out: &mut Vec<u8>) {
		if self.is_empty() {
			return;
		}
		// The ops window first — and the count is written even when the window
		// is empty but the marks are not, so a marks-only head still signs the
		// bytes it always did.
		out.extend_from_slice(&(self.ops.len() as u32).to_le_bytes());
		for (user, ops) in &self.ops {
			out.extend_from_slice(&(user.len() as u32).to_le_bytes());
			out.extend_from_slice(user.as_bytes());
			out.extend_from_slice(&(ops.len() as u32).to_le_bytes());
			for op in ops {
				out.extend_from_slice(&(op.len() as u32).to_le_bytes());
				out.extend_from_slice(op.as_bytes());
			}
		}
	}
}

impl FromIterator<(String, String)> for Applied {
	/// **The window, built newest first.** Takes `(user, op)` pairs until the
	/// head is full and drops the rest — which is why the caller hands them
	/// over in the order the pen applied them, newest first.
	fn from_iter<I: IntoIterator<Item = (String, String)>>(ops: I) -> Self {
		let mut applied = Self::default();
		for (user, op) in ops {
			if !applied.push(&user, &op) {
				break;
			}
		}
		applied
	}
}

/// The tiny record everything durable hangs from: which manifest, at which
/// sequence, for which dataset.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Head {
	pub format: u32,
	pub dataset: String,
	pub manifest: Address,
	pub seq: u64,
	/// Seconds since the UNIX epoch; the freshness gate reads this.
	pub secs: u64,
	/// The **key** epoch, kept here (and in [`HighWater`]) so the re-keying
	/// story is a value change rather than a format change. Always 0 today;
	/// a non-zero one is refused until it means something.
	///
	/// Not to be confused with the *doc* epoch (`common::federation`), which
	/// is a `u64` fencing counter for the record. Two epochs, two
	/// jobs: this one re-keys, that one fences. The names are kept apart on
	/// purpose — the field still serializes as `epoch`, because the byte was
	/// reserved in chapter 2 and a rename is not a format change.
	#[serde(default, rename = "epoch")]
	pub key_epoch: u8,

	/// **What this pen applied lately** — the ack that reaches a journal with
	/// nobody's socket in the middle (D3). Empty on every head that has no
	/// news, which is most of them. A replicated fold also puts its [`Marks`]
	/// in here — see [`Applied`].
	#[serde(default, skip_serializing_if = "Applied::is_empty")]
	pub applied: Applied,
}

impl Head {
	/// What the node key actually signs.
	///
	/// A byte concatenation rather than the head's JSON: serde field order
	/// and formatting are not a wire format, and a signature that depends on
	/// them breaks the day somebody adds `skip_serializing_if`. The domain
	/// string keeps these bytes from ever verifying as anything else.
	pub fn signing_payload(&self) -> Vec<u8> {
		let mut out = Vec::with_capacity(96 + self.dataset.len());
		out.extend_from_slice(b"talebox-head-v1");
		out.extend_from_slice(&self.format.to_le_bytes());
		out.extend_from_slice(&(self.dataset.len() as u32).to_le_bytes());
		out.extend_from_slice(self.dataset.as_bytes());
		out.extend_from_slice(self.manifest.as_bytes());
		out.extend_from_slice(&self.seq.to_le_bytes());
		out.extend_from_slice(&self.secs.to_le_bytes());
		out.push(self.key_epoch);
		// The ops window, then the marks — one composition, two halves. A
		// marks-only window still writes the empty ops count first, so its
		// bytes are the ones this build always signed.
		self.applied.sign_into(&mut out);
		self.applied.marks().sign_into(&mut out);
		out
	}
}

/// A [`Head`] plus the node key that vouches for it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SignedHead {
	pub head: Head,
	/// The signing node's Ed25519 public key.
	#[serde(with = "hex::serde")]
	pub node: [u8; 32],
	#[serde(with = "hex::serde")]
	pub sig: [u8; 64],
}

impl SignedHead {
	/// Checks the signature against `node` — the key the *caller* trusts, not
	/// the one the head carries. A head is only ever as good as the key you
	/// already had a reason to believe.
	pub fn verify(&self, node: &[u8; 32]) -> PoolResult<()> {
		self.verify_any(std::slice::from_ref(node))
	}

	/// Integrity only: the signature against the key the head itself
	/// carries. What a `release_*` head gets — the node key is a carrier
	/// there, and authority is the root-signed document inside
	/// (`release::Channel::read` checks it against `release.pub` on every
	/// read).
	pub fn verify_carrier(&self) -> PoolResult<()> {
		self.verify_any(std::slice::from_ref(&self.node))
	}

	/// The same check against a *set* of trusted keys — the doc's enrolled
	/// nodes. Chapter 2 trusted exactly one key; the set is the only thing
	/// that changed, which is why nothing else here moved.
	pub fn verify_any(&self, enrolled: &[[u8; 32]]) -> PoolResult<()> {
		if !enrolled.contains(&self.node) {
			return Err(PoolError::Signature("Head signed by an unenrolled node"));
		}
		// A head at another format is refused by **version**, never by
		// signature: a mixed-version family gets a release to finish rather
		// than a key bug at midnight. See [`check_format`].
		check_format(self.head.format)?;
		if self.head.key_epoch != 0 {
			return Err(PoolError::FromTheFuture {
				what: "head key epoch",
				found: self.head.key_epoch as u32,
				understood: 0,
			});
		}
		// The same ceiling the wire has, arrived at from the other side: a head
		// is a control-plane message, and freshness that costs a peer an
		// unbounded parse is not freshness.
		if self.head.applied.size() > APPLIED_MAX_BYTES {
			return Err(PoolError::Refused(format!(
				"A head naming {} op(s) and {} mark(s) is over the \
				 {APPLIED_MAX_BYTES}-byte ceiling on what a head may say; the rest \
				 rides the next one.",
				self.head.applied.len(),
				self.head.applied.marks().len()
			)));
		}
		let key = VerifyingKey::from_bytes(&self.node)
			.map_err(|_| PoolError::Signature("Node key is not a valid Ed25519 key"))?;
		key
			.verify(
				&self.head.signing_payload(),
				&Signature::from_bytes(&self.sig),
			)
			.map_err(|_| PoolError::Signature("Head signature does not verify"))
	}
}

/// The node's Ed25519 identity, minted at pool init.
///
/// Deliberately *not* the root key: heads are signed by the owner node, and
/// chapter 3's join ceremony then adds node keys to a doc instead of
/// redesigning signatures. The root key signs only the release channel and
/// the escrow object.
///
/// On `ed25519-dalek` over the `ed25519-compact` that `pasetors` already
/// drags in: that one is pasetors' implementation detail, and coupling head
/// signatures to a token library's private dependency would turn a pasetors
/// bump into a format question. `pool` has no business knowing `auth` exists.
pub struct NodeKey(SigningKey);

impl NodeKey {
	pub fn mint() -> Self { Self(SigningKey::from_bytes(&rand::random())) }

	/// Reads the node key at `path`; `None` if there isn't one yet.
	pub fn load(path: &Path) -> PoolResult<Option<Self>> {
		Ok(read_key::<32>(path)?.map(|bytes| Self(SigningKey::from_bytes(&bytes))))
	}

	/// Reads the node key at `path`, minting and persisting one if absent.
	/// Whether absent means first boot is the caller's call — see
	/// [`crate::Pool::open_at`].
	pub fn load_or_mint(path: &Path) -> PoolResult<Self> {
		match Self::load(path)? {
			Some(key) => Ok(key),
			None => {
				let key = Self::mint();
				write_key(path, &key.0.to_bytes())?;
				log::info!("Minted a node key at {path:?}.");
				Ok(key)
			},
		}
	}

	pub fn public(&self) -> [u8; 32] { self.0.verifying_key().to_bytes() }

	/// The X25519 half of this key — the bytes
	/// [`crate::seal::FamilyKey::unseal_for`] opens a sealed family key with,
	/// and nothing else. `pub(crate)` on purpose: the wire proves itself with
	/// `common::wire::WireKey`, and that stays a separate type.
	pub(crate) fn scalar_bytes(&self) -> [u8; 32] { self.0.to_scalar_bytes() }

	pub fn sign(&self, head: Head) -> SignedHead {
		let sig = self.0.sign(&head.signing_payload()).to_bytes();
		SignedHead {
			head,
			node: self.public(),
			sig,
		}
	}

	/// [`NodeKey::sign`] with the stage's refusal in front of it, for a
	/// caller that would rather never hold the signature than hold one it
	/// must not use.
	///
	/// Belt and braces: [`Heads::accept`] refuses the same head, and a head
	/// nothing accepted is a head nothing published. This exists so the
	/// refusal can also be the *first* thing that happens, which is where a
	/// reader looking for it will expect to find it.
	pub fn sign_as(&self, pen: &Pen, head: Head) -> PoolResult<SignedHead> {
		pen.may_publish(&head.dataset)?;
		Ok(self.sign(head))
	}
}

// ── the load-bearing refusal ───────────────────────────────────────────

/// **What this node may put its own signature on.**
///
/// Shared-stage mode (`common::stage`) lets a box at a campsite accept
/// writes for a dataset owned by a node it cannot reach: it journals them,
/// serves them badged as provisional, and replays them home. The whole
/// safety of that rests on one sentence — *a stage never publishes heads,
/// never merges, never claims ownership* — and this type is that sentence
/// in a place the compiler can reach.
///
/// A head is not a note. A note staged and replayed is at worst a visible
/// conflict copy; a **head** is the durable record of a dataset's state at
/// a sequence, signed by a node the doc enrolled. A stage that signed one
/// would be a second author of a single-writer dataset's history — the one
/// failure this design exists to make impossible, and one that no later
/// reconciliation can undo, because both sides would be signed and both
/// sides would verify.
///
/// So the refusal is not conditional on remembering to check. It lives
/// where every head this box publishes must pass ([`Heads::accept`],
/// beside the `unenrolled node` and `FromTheFuture` refusals), and it
/// distinguishes exactly one thing: whose key signed it. A head signed by
/// the *owner* and arriving over the wire is replication, and a stage
/// replicates like any other holder — refusing that would turn a stage
/// into a node that cannot hold what it was pinned to hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Pen {
	/// Not a stage. This box signs heads for whatever it holds — chapter 2,
	/// byte for byte, and every box unless a human said otherwise.
	#[default]
	Held,
	/// A shared stage. It may sign heads only for the datasets it actually
	/// owns; for everything else it holds a journal and nothing more.
	///
	/// `owns` rather than "the datasets it stages for" on purpose: an
	/// allow-list fails closed. A dataset nobody thought about is refused
	/// rather than waved through, which is the same reasoning
	/// [`crate::head`]'s sibling `common::fenced::is_write` uses on HTTP
	/// methods.
	Stage { owns: BTreeSet<String> },
}

impl Pen {
	/// A stage that owns nothing — the Pi in the glovebox.
	pub fn stage() -> Self {
		Self::Stage {
			owns: BTreeSet::new(),
		}
	}

	/// A stage that still holds pens of its own, named.
	pub fn staging(owns: impl IntoIterator<Item = String>) -> Self {
		Self::Stage {
			owns: owns.into_iter().collect(),
		}
	}

	pub fn is_stage(&self) -> bool { matches!(self, Self::Stage { .. }) }

	/// The decision, pure: may this node put *its own* signature on a head
	/// for `dataset`?
	///
	/// The error is written for the human who will read it in a log at a
	/// campsite with no signal, so it says what happened to their writes
	/// rather than only what was refused.
	pub fn may_publish(&self, dataset: &str) -> PoolResult<()> {
		let Self::Stage { owns } = self else {
			return Ok(());
		};
		if owns.contains(dataset) {
			return Ok(());
		}
		Err(PoolError::Refused(format!(
			"This node is a shared stage and does not own '{dataset}', so it will \
			 not sign a head for it. Authority is what splits brains, and a stage \
			 carries none: the writes it took are journaled and replay to the \
			 owner on reconnect. Heads for '{dataset}' come from the owner, over \
			 the wire, and this node accepts those like any other holder."
		)))
	}
}

/// The refusal line: a stale or malicious holder can delay a dataset, never
/// rewind it. Under replication it is per author too: [`HighWater::marks`]
/// never moves down for one author because a later seal knows less about
/// them, and the dataset `seq` still fences the snapshot itself.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct HighWater {
	pub seq: u64,
	/// The key epoch, in the file it already writes. Always 0 today. See
	/// [`Head::key_epoch`] for why it is not the doc epoch.
	#[serde(rename = "epoch")]
	pub key_epoch: u8,
	/// Per-author marks this box has already seen — the anti-rollback state a
	/// merge-able seal is checked against. Absent in every `high.json` written
	/// before marks existed, which reads as "no per-author state yet" and
	/// refuses nothing.
	#[serde(default, skip_serializing_if = "Marks::is_empty")]
	pub marks: Marks,
}

/// **The floor a trim may drop to**, read off the heads live peers
/// advertise right now (docs/replication.md, "Author marks, not
/// high-waters"; docs/persistence.md, "Checkpoints, deltas, trim").
///
/// `floor` names an author only when **every** queried key has a believable
/// head that names them, and the value is the *lowest* mark among those
/// heads: the oldest fact of that author every live peer already holds, so
/// dropping it costs nobody a fact they will ask for. An author absent from
/// the floor is one no head proved — a peer that says nothing about them
/// may still be owed their facts, and silence is not a claim of zero
/// ([`Marks::rollback`]'s own rule) — and a trim withholds them entirely.
///
/// `complete: false` means some key has no believable head at all: the
/// floor cannot be proven, so a caller must withhold the whole trim rather
/// than trust the partial answer (a peer that hasn't sealed yet may need
/// anything).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveMarks {
	pub floor: Marks,
	pub complete: bool,
}

/// What the record says about ownership, as plain data — `pool`
/// cannot see a `Doc` (the dependency points the other way), so the doc
/// hands these maps down at enroll time ([`Heads::bind_owners`]).
#[derive(Default)]
struct Owners {
	/// Node name → node key. The name is the doc's, used only by the
	/// overrides below; the key is what [`Heads::entitled`] compares.
	keys: BTreeMap<String, [u8; 32]>,
	/// Dataset → owner node name — the doc's `write`, the one authority a
	/// head's signer is bound by.
	overrides: BTreeMap<String, String>,
}

/// `<pool>/heads/<dataset>/` — one file per retained head plus `high.json`.
///
/// `enrolled` is the set of keys a head is *accepted* under. Single-node
/// that is the pool's own; the record (`common::federation`) widens
/// it to every enrolled node. A head already on disk is believed against
/// that set plus everyone a doc ever enrolled here (`ever`), because history
/// a node wrote while enrolled stands after the doc drops it.
pub struct Heads {
	root: PathBuf,
	/// The pool folder — what the writer lock is taken on ([`DirLock`]),
	/// so a later ledger or sweep can share it.
	pool: PathBuf,
	/// Behind a lock, and deliberately: the enrolled set changes when a doc
	/// arrives on the wire, which is long after every service took its
	/// shared `&Pool`. Requiring `&mut` here would mean either a mutex
	/// around the whole pool or a second `Heads` pointed at the same
	/// directory — and two `Heads` over one directory is two answers to
	/// "whose heads do I trust".
	enrolled: RwLock<Vec<[u8; 32]>>,
	/// Every key a doc ever enrolled here, from [`ENROLLED_FILE`] and grown
	/// on every enrollment. Read-side only; see [`Heads::believed`].
	ever: RwLock<BTreeSet<[u8; 32]>>,
	/// This box's own key, so [`Heads::accept`] can tell a head *we* signed
	/// from a head the owner signed and sent us. Only the first kind is
	/// this node publishing.
	mine: [u8; 32],
	/// Whether this box is a stage, and what it still owns. Behind the same
	/// kind of lock and for the same reason as `enrolled`: the answer
	/// changes when a doc lands, long after every service took its `&Pool`.
	pen: RwLock<Pen>,
	/// Who owns which dataset, per the doc in force — the knowledge that
	/// binds a head's signer to its dataset ([`Heads::bind_owners`]). Behind
	/// the same kind of lock and for the same reason as `enrolled`. Empty
	/// (no doc yet, or a dataset nothing resolves) reads as chapter 2:
	/// any enrolled key.
	owners: RwLock<Owners>,
	/// Serializes every head write inside this process; [`Heads::hold`]
	/// adds the `flock` that reaches the other one. Without both, two
	/// writers both read the same high-water, both sign seq n+1, and the
	/// second rename silently replaces a head the first caller believes
	/// was durably accepted.
	write: Mutex<()>,
}

/// The head writer's critical section: this process's mutex, then the
/// pool folder's `flock`. Both, in that order, always — see [`DirLock`].
struct Hold<'a> {
	_thread: MutexGuard<'a, ()>,
	_process: DirLock,
}

impl Heads {
	pub fn new(root: impl Into<PathBuf>, node: [u8; 32]) -> PoolResult<Self> {
		let pool = root.into();
		let root = pool.join("heads");
		mkdir(&root)?;
		let ever = Self::read_ever(&pool)?;
		Ok(Self {
			root,
			pool,
			enrolled: RwLock::new(vec![node]),
			ever: RwLock::new(ever),
			mine: node,
			pen: RwLock::new(Pen::Held),
			owners: RwLock::new(Owners::default()),
			write: Mutex::new(()),
		})
	}

	/// Puts this box in shared-stage mode for head purposes: from here on it
	/// signs heads only for the datasets in `owns`.
	///
	/// Called with what the record says this node owns, on every doc
	/// delivery, exactly as [`Heads::enroll`] is — so a pen arriving back is
	/// a doc receipt like any other and needs no restart.
	pub fn stage(&self, owns: impl IntoIterator<Item = String>) {
		let pen = Pen::staging(owns);
		log::info!(
			"This pool is a shared stage: it will publish heads for {} dataset(s) \
			 it owns, and for nothing else.",
			match &pen {
				Pen::Stage { owns } => owns.len(),
				Pen::Held => 0,
			}
		);
		if let Ok(mut current) = self.pen.write() {
			*current = pen;
		}
	}

	/// The pen this box holds right now. A poisoned lock reads as a stage:
	/// the failure mode of guessing wrong here is a second author of a
	/// dataset's history, so the guess goes the safe way.
	pub fn pen(&self) -> Pen {
		match self.pen.read() {
			Ok(pen) => pen.clone(),
			Err(_) => Pen::stage(),
		}
	}

	/// Trusts these keys too, on top of this node's own. Idempotent, so
	/// re-applying it costs nothing.
	///
	/// Additive — for a caller widening trust outside a doc delivery. A
	/// doc delivery goes through [`Heads::enroll_exactly`] instead, because
	/// a doc's word on who is enrolled includes who *isn't* anymore.
	pub fn enroll(&self, keys: impl IntoIterator<Item = [u8; 32]>) {
		let keys: Vec<[u8; 32]> = keys.into_iter().collect();
		if let Ok(mut enrolled) = self.enrolled.write() {
			for key in &keys {
				if !enrolled.contains(key) {
					enrolled.push(*key);
				}
			}
		}
		self.remember(&keys);
	}

	/// The doc's word, replacing any earlier doc's: the enrolled set
	/// becomes exactly `keys` plus this box's own key. A node the doc no
	/// longer names loses its say from this moment — its fresh heads
	/// bounce — while everything it published while enrolled stands:
	/// nothing on disk is touched, a high-water never moves down, and its
	/// heads are still believed, read and kept by the sweep, because the
	/// key stays in [`ENROLLED_FILE`] for good.
	///
	/// The own key survives every doc on purpose: a mis-signed doc must
	/// not lock a box out of reading its own history.
	pub fn enroll_exactly(&self, keys: impl IntoIterator<Item = [u8; 32]>) {
		let keys: Vec<[u8; 32]> = keys.into_iter().collect();
		if let Ok(mut enrolled) = self.enrolled.write() {
			let mut next = vec![self.mine];
			for key in &keys {
				if !next.contains(key) {
					next.push(*key);
				}
			}
			*enrolled = next;
		}
		self.remember(&keys);
	}

	pub fn enrolled(&self) -> Vec<[u8; 32]> {
		self.enrolled.read().map(|e| e.clone()).unwrap_or_default()
	}

	/// Every key a head on disk may be signed by: the set in force plus
	/// every key a doc ever enrolled here. See [`ENROLLED_FILE`].
	fn believed(&self) -> Vec<[u8; 32]> {
		let mut out = self.enrolled();
		if let Ok(ever) = self.ever.read() {
			for key in ever.iter() {
				if !out.contains(key) {
					out.push(*key);
				}
			}
		}
		out
	}

	/// The record at [`ENROLLED_FILE`]: empty when there is none yet, an
	/// error when there is one and it can't be read. Believing history is
	/// what it is for, and a guess here is a stranger's head believed or an
	/// owner's forfeited — so, like a key that won't read, it refuses.
	fn read_ever(pool: &Path) -> PoolResult<BTreeSet<[u8; 32]>> {
		let path = pool.join(ENROLLED_FILE);
		let text = match fs::read_to_string(&path) {
			Ok(text) => text,
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
			Err(e) => return Err(PoolError::Io(format!("{path:?}: {e}"))),
		};
		let bad = |why: String| {
			PoolError::Format(format!(
				"{path:?}: {why}. This file lists every node whose heads your pool \
				 believes \u{2014} put it back, or delete it and apply your record \
				 again."
			))
		};
		let record: Enrolled = serde_json::from_str(&text).map_err(|e| bad(e.to_string()))?;
		record
			.ever
			.iter()
			.map(|hex| {
				let mut key = [0u8; 32];
				hex::decode_to_slice(hex, &mut key).map_err(|e| bad(format!("'{hex}': {e}")))?;
				Ok(key)
			})
			.collect()
	}

	/// Writes down the keys a doc just enrolled that this pool hadn't seen
	/// before — under the pool lock, folded into whatever the other process
	/// wrote since (POOL-7). Not fatal when the record can't be written: the
	/// keys are believed for this session either way, it is warned about,
	/// and the next doc delivery tries again.
	fn remember(&self, keys: &[[u8; 32]]) {
		let fresh: Vec<[u8; 32]> = {
			let Ok(ever) = self.ever.read() else {
				return;
			};
			keys.iter().copied().filter(|k| !ever.contains(k)).collect()
		};
		if fresh.is_empty() {
			return;
		}
		if let Ok(mut ever) = self.ever.write() {
			ever.extend(fresh.iter().copied());
		}
		let written = DirLock::take(&self.pool).and_then(|_hold| {
			let mut on_disk = Self::read_ever(&self.pool)?;
			let before = on_disk.len();
			on_disk.extend(fresh.iter().copied());
			if on_disk.len() == before {
				return Ok(());
			}
			let record = Enrolled {
				ever: on_disk.iter().map(hex::encode).collect(),
			};
			let text = serde_json::to_vec(&record)
				.map_err(|e| PoolError::Format(format!("{ENROLLED_FILE}: {e}")))?;
			write_atomic(&self.pool.join(ENROLLED_FILE), &text)
		});
		if let Err(e) = written {
			warn!(
				"Couldn't write down the nodes this pool believes: {e}. They are believed \
				 for now; the next record tries again."
			);
		}
	}

	/// Teaches this store who owns which dataset, from the record:
	/// node-name → key, plus the dataset → owner-name exceptions. Called
	/// with what the doc says, on every doc delivery, exactly as
	/// [`Heads::enroll`] is.
	///
	/// Replaces rather than merges: ownership follows the doc *in force*,
	/// not the union of every doc ever seen — a pen that moved must actually
	/// have moved.
	pub fn bind_owners(
		&self,
		keys: BTreeMap<String, [u8; 32]>,
		overrides: BTreeMap<String, String>,
	) {
		if let Ok(mut owners) = self.owners.write() {
			*owners = Owners { keys, overrides };
		}
	}

	/// The keys entitled to sign heads for `dataset`: the doc's explicit
	/// writer, if it names one. Empty when nothing resolves (no doc yet, or a
	/// dataset no `write` names), which reads as "no owner knowledge" —
	/// chapter 2's any-enrolled-key rule.
	fn entitled(&self, dataset: &str) -> Vec<[u8; 32]> {
		let Ok(owners) = self.owners.read() else {
			return vec![];
		};
		owners
			.overrides
			.get(dataset)
			.and_then(|n| owners.keys.get(n))
			.copied()
			.into_iter()
			.collect()
	}

	/// Enrollment, then ownership: a head must be signed by a key *entitled*
	/// to its dataset, not merely an enrolled one — otherwise any member
	/// could move any other household's high-water and lock the owner out of
	/// its own dataset.
	///
	/// This box's own snapshot of somebody else's dataset stays legal —
	/// that's chapter-2 replication into its own store, and it closes
	/// nothing back up: a signature is not a thing a peer can borrow, so
	/// every *other* box holds this check against that head.
	fn verify_owned(&self, signed: &SignedHead, enrolled: &[[u8; 32]]) -> PoolResult<()> {
		signed.verify_any(enrolled)?;
		if signed.node == self.mine {
			return Ok(());
		}
		let entitled = self.entitled(&signed.head.dataset);
		if entitled.is_empty() || entitled.contains(&signed.node) {
			return Ok(());
		}
		Err(PoolError::Refused(format!(
			"Head for '{}' signed by a node that doesn't own it",
			signed.head.dataset
		)))
	}

	/// Dataset names are directory names, so they're kept boring on purpose:
	/// a bad name is an error, never a silent normalization that merges two
	/// datasets into one folder.
	///
	/// One bare segment of 1-32 `[a-z0-9_]` — the clean-install grammar.
	/// There is no `<prefix>/<service>` spelling: ownership is the doc's
	/// `write`, bound through [`Heads::bind_owners`], never something a name
	/// says. `pool` deliberately doesn't check that the name is a proquint:
	/// that a node name is a quint is the record's business
	/// (`common::federation`), not the store's.
	pub fn check_name(dataset: &str) -> PoolResult<()> {
		let ok = (1..=32).contains(&dataset.len())
			&& dataset
				.bytes()
				.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
		if ok {
			Ok(())
		} else {
			Err(PoolError::Format(format!(
				"Dataset '{dataset}' isn't 1-32 chars of [a-z0-9_]"
			)))
		}
	}

	/// Takes the writer lock, waiting for whoever has it.
	fn hold(&self) -> PoolResult<Hold<'_>> {
		let thread = self.write.lock().unwrap_or_else(|p| p.into_inner());
		let process = DirLock::take(&self.pool)?;
		Ok(Hold {
			_thread: thread,
			_process: process,
		})
	}

	/// The same without waiting: `None` if a writer — here or in the other
	/// process — is mid-flight.
	fn try_hold(&self) -> PoolResult<Option<Hold<'_>>> {
		let Ok(thread) = self.write.try_lock() else {
			return Ok(None);
		};
		Ok(DirLock::try_take(&self.pool)?.map(|process| Hold {
			_thread: thread,
			_process: process,
		}))
	}

	fn dir(&self, dataset: &str) -> PathBuf { self.root.join(dataset) }
	pub(crate) fn path_of(&self, dataset: &str, seq: u64) -> PathBuf {
		// Zero-padded so a lexicographic readdir is already in sequence order
		self.dir(dataset).join(format!("{seq:020}.json"))
	}
	fn high_path(&self, dataset: &str) -> PathBuf { self.dir(dataset).join("high.json") }

	/// When a head file landed on this box, as seconds since the UNIX epoch
	/// — the file's clock, not the head's: a carrier writes whatever `secs`
	/// it likes into a head, and can't write anything into an mtime.
	/// `None` when it can't be read, which the caller must treat as young.
	pub fn landed_secs(&self, dataset: &str, seq: u64) -> Option<u64> {
		fs::metadata(self.path_of(dataset, seq))
			.ok()?
			.modified()
			.ok()?
			.duration_since(std::time::UNIX_EPOCH)
			.ok()
			.map(|d| d.as_secs())
	}

	/// Reaps stale `.part` files a crashed head write left under `heads/`
	/// — [`crate::store::sweep_partials_in`] for this folder's two levels.
	pub fn sweep_partials(pool: &Path) -> PoolResult<usize> {
		sweep_partials_in(&pool.join("heads"), 2)
	}

	/// Whether `<pool>/heads/` holds any head at all — the question
	/// [`crate::Pool::open_at`] asks before it may mint a key, and it has
	/// no `Heads` yet to ask. Same walk as [`Heads::datasets`], stopping at
	/// the first file.
	pub fn any_on_disk(pool: &Path) -> PoolResult<bool> {
		for dir in read_dir(&pool.join("heads"))? {
			if !dir.is_dir() {
				continue;
			}
			if read_dir(&dir)?.iter().any(|p| p.is_file()) {
				return Ok(true);
			}
		}
		Ok(false)
	}

	/// Every dataset on disk, sorted.
	///
	/// A top-level directory holding a head file *is* a dataset — one bare
	/// segment, so that is the whole walk. A `.part` a crash left is not a
	/// file that makes a dataset: gc would read one as a dataset that was
	/// never sealed and hold every deletion on it.
	pub fn datasets(&self) -> PoolResult<Vec<String>> {
		let mut out: Vec<String> = vec![];
		for path in read_dir(&self.root)? {
			if !path.is_dir() {
				continue;
			}
			let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
				continue;
			};
			if read_dir(&path)?
				.iter()
				.any(|p| p.is_file() && p.extension().is_none_or(|e| e != "part"))
			{
				out.push(name.to_string());
			}
		}
		out.sort();
		Ok(out)
	}

	/// The dataset's high-water, **in whichever of the two readings it has**.
	///
	/// For an owner dataset that is the anti-rollback **floor**: the sequence
	/// no later snapshot may land at or below ([`Heads::accept_locked`])
	/// — read from `high.json`, and rebuilt from the believable heads when
	/// that file is missing, torn, or sits in the reserved band.
	///
	/// A **release channel** has no floor to report: anyone can carrier-sign
	/// a head, so a monotonic mark would be a stranger's to move, and the
	/// ordering is the root-signed document inside the head
	/// ([`is_channel_dataset`], `docs/talebox_release.md`). What a channel
	/// *has* is a **position** — the newest believable head on disk, the
	/// same number [`Heads::accept_next`] walks past to hand the next
	/// publish its sequence — so that is the honest answer, and `high.json`
	/// is not consulted for one: a box that ran an older build left a number
	/// in it that nothing advances, and reading it is how a caller got a
	/// stale lie. A channel with no believable head at all is seq 0, the
	/// silence every caller's `> 0` filter keeps.
	pub fn high_water(&self, dataset: &str) -> PoolResult<HighWater> {
		if is_channel_dataset(dataset) {
			return Ok(
				self
					.latest(dataset)?
					.map(|s| HighWater {
						seq: s.head.seq,
						key_epoch: s.head.key_epoch,
						// A channel keeps no per-author floor either: a carried
						// head's marks are unchecked by design, so reporting them
						// as coverage would be the same lie moved to a new field.
						marks: Marks::default(),
					})
					.unwrap_or_default(),
			);
		}
		let path = self.high_path(dataset);
		// Only "not there yet" reads as a fresh dataset. Anything else — a
		// permissions error, a dying disk — must error, or the anti-rollback
		// this file *is* silently reads as seq 0 and accepts a replay.
		let text = match fs::read_to_string(&path) {
			Ok(text) => text,
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
				return Ok(HighWater::default());
			},
			Err(e) => return Err(PoolError::Io(format!("{path:?}: {e}"))),
		};
		// Nothing writes this file but a whole JSON document renamed into
		// place, so bytes that don't parse are corruption (a bad sector, a
		// torn disk), provably not history — the reserved band's verdict,
		// and the same repair. Erroring here instead wedged every future
		// accept for the dataset, and the tempting fix, deleting the file,
		// reset to 0 and let new snapshots land *below* retained heads.
		let high: HighWater = match serde_json::from_str(&text) {
			Ok(high) => high,
			Err(e) => {
				return self.rebuild_high_water(dataset, &path, &format!("didn't parse: {e}"));
			},
		};
		// A high-water in the reserved band is provably corrupt — no accept
		// writes one ([`SEQ_CEILING`]) — so it heals rather than wedging the
		// dataset: rebuilt, deterministically, from the highest head this box
		// can still believe.
		if high.seq > SEQ_CEILING {
			let why = format!("was {} — past the ceiling, which nothing writes", high.seq);
			return self.rebuild_high_water(dataset, &path, &why);
		}
		Ok(high)
	}

	/// The high-water a dataset's believable heads imply, persisted when
	/// nobody is mid-write — an accept in flight, here or in the other
	/// process, holds the lock and rewrites the file itself.
	fn rebuild_high_water(
		&self,
		dataset: &str,
		path: &Path,
		why: &str,
	) -> PoolResult<HighWater> {
		// The marks come off *every* believable head on disk, not just the
		// newest: a rebuild must not lose a mark an older head raised, or the
		// anti-rollback it bought would be given back by a torn file.
		let mut marks = Marks::default();
		let latest = self.latest(dataset)?;
		for head in self.all(dataset)? {
			marks.merge(head.head.applied.marks());
		}
		let high = latest
			.map(|s| HighWater {
				seq: s.head.seq,
				key_epoch: s.head.key_epoch,
				marks,
			})
			.unwrap_or_default();
		warn!(
			"High-water for '{dataset}' {why}. Rebuilt from the heads on disk: {}.",
			high.seq
		);
		if let Some(_hold) = self.try_hold()? {
			write_json(path, &high)?;
		}
		Ok(high)
	}

	/// One head file: believed, on disk but not believed (and why), or not
	/// there. `Err` only when the disk itself failed. A head this box can't
	/// *read* is not a head that doesn't exist, and one it can't *believe*
	/// is not one either — gc's mark set has to know both, because an
	/// incomplete mark set must never authorize a sweep.
	fn read(
		&self,
		dataset: &str,
		path: &Path,
		believed: &[[u8; 32]],
	) -> PoolResult<Loaded> {
		let text = match fs::read_to_string(path) {
			Ok(text) => text,
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Loaded::Absent),
			Err(e) => return Err(PoolError::Io(format!("{path:?}: {e}"))),
		};
		// A head at another format is refused by version *before* the full
		// parse: serde calls the older layout "missing field `ops`", which
		// reads as corruption, and corruption is a different remedy from the
		// format question it is (see [`format_verdict`]).
		if let Some(refusal) = format_verdict(text.as_bytes()) {
			return Ok(Loaded::Unbelievable(refusal.to_string()));
		}
		let signed: SignedHead = match serde_json::from_str(&text) {
			Ok(signed) => signed,
			Err(e) => return Ok(Loaded::Unbelievable(format!("not a head: {e}"))),
		};
		// A head in the reserved band is poison or corruption, never history
		// — see [`SEQ_CEILING`]. Not believed, so recovery and the healed
		// high-water never take its word for anything.
		if !is_channel_dataset(dataset) && signed.head.seq > SEQ_CEILING {
			return Ok(Loaded::Unbelievable(format!(
				"seq {} is in the reserved ceiling band",
				signed.head.seq
			)));
		}
		// A release head's node key is a carrier, not an authority — see
		// [`SignedHead::verify_carrier`]. An owner head is believed against
		// every key a doc ever enrolled here ([`Heads::believed`]) and asked
		// nothing else: ownership is accept's question, and a head on disk
		// already answered it — a doc that moved the pen since must not
		// unbelieve what the old pen wrote.
		let verdict = if is_channel_dataset(dataset) {
			signed.verify_carrier()
		} else {
			signed.verify_any(believed)
		};
		Ok(match verdict {
			Ok(()) => Loaded::Believed(signed),
			Err(e) => Loaded::Unbelievable(e.to_string()),
		})
	}

	/// [`Heads::read`] for a reader that wants the believable heads and
	/// nothing else — recovery, the healed high-water: the rest is warned
	/// about and skipped, because recovery wants the highest head it can
	/// actually believe. The strict twin is [`Heads::all_checked`].
	fn load(
		&self,
		dataset: &str,
		path: &Path,
		believed: &[[u8; 32]],
	) -> PoolResult<Option<SignedHead>> {
		Ok(match self.read(dataset, path, believed)? {
			Loaded::Believed(signed) => Some(signed),
			Loaded::Unbelievable(why) => {
				warn!("Ignoring head {path:?}: {why}");
				None
			},
			Loaded::Absent => None,
		})
	}

	/// The dataset's head files as `(seq, path)`, ascending. A head is
	/// named by its zero-padded sequence and nothing else is — `high.json`,
	/// a `.part` a crash left, a file a human dropped here — so anything
	/// else is not a head this pool wrote and isn't read as one.
	fn head_paths(&self, dataset: &str) -> PoolResult<Vec<(u64, PathBuf)>> {
		let mut paths: Vec<(u64, PathBuf)> = read_dir(&self.dir(dataset))?
			.into_iter()
			.filter(|p| !p.is_dir())
			.filter_map(|p| {
				let seq = p
					.file_name()?
					.to_str()?
					.strip_suffix(".json")?
					.parse::<u64>()
					.ok()?;
				Some((seq, p))
			})
			.collect();
		paths.sort();
		Ok(paths)
	}

	/// Every head file for a dataset, sorted into the heads this box
	/// believes and the files it can't. What gc reads: an owner head it
	/// can't believe is a snapshot whose blobs it can't mark, and that
	/// holds every deletion rather than quietly forfeiting the snapshot
	/// (POOL-5).
	pub fn all_checked(&self, dataset: &str) -> PoolResult<HeadFiles> {
		let believed = self.believed();
		let mut out = HeadFiles {
			believed: vec![],
			unbelievable: vec![],
		};
		for (seq, path) in self.head_paths(dataset)? {
			match self.read(dataset, &path, &believed)? {
				Loaded::Believed(signed) => out.believed.push(signed),
				Loaded::Unbelievable(why) => {
					warn!("Can't believe head {path:?}: {why}");
					out.unbelievable.push((seq, why));
				},
				Loaded::Absent => {},
			}
		}
		out.believed.sort_by_key(|s| s.head.seq);
		Ok(out)
	}

	/// Every *believed* head for a dataset, ascending by sequence. Heads
	/// that can't be believed are dropped with a warning rather than
	/// poisoning the list — recovery wants the highest head it can actually
	/// believe. Deletion wants the other half too: [`Heads::all_checked`].
	pub fn all(&self, dataset: &str) -> PoolResult<Vec<SignedHead>> {
		Ok(self.all_checked(dataset)?.believed)
	}

	/// The highest believed head, read from the top down: one verification
	/// is the usual price, not one per retained head.
	pub fn latest(&self, dataset: &str) -> PoolResult<Option<SignedHead>> {
		let believed = self.believed();
		for (_, path) in self.head_paths(dataset)?.iter().rev() {
			if let Some(signed) = self.load(dataset, path, &believed)? {
				return Ok(Some(signed));
			}
		}
		Ok(None)
	}

	/// The highest believed head for a dataset **that `node` signed**.
	///
	/// Not the same question as [`Heads::latest`], and the difference is the
	/// whole of it: chapter 2 lets any holder seal its own snapshot of
	/// somebody else's dataset, and that head is perfectly legal and may sit
	/// at a higher sequence than the owner's. Legal is not authoritative — a
	/// holder's snapshot is its local view, and a caller reading canon off it
	/// would be taking a replica's word for what the pen did. So the key is an
	/// argument rather than a filter applied afterwards, and *which* key is
	/// the doc's answer, one layer up (`talebox::union::pen_key`).
	pub fn latest_by(
		&self,
		dataset: &str,
		node: &[u8; 32],
	) -> PoolResult<Option<SignedHead>> {
		let believed = self.believed();
		for (_, path) in self.head_paths(dataset)?.iter().rev() {
			if let Some(signed) = self.load(dataset, path, &believed)?
				&& &signed.node == node
			{
				return Ok(Some(signed));
			}
		}
		Ok(None)
	}

	/// **The live floor for a dataset** — per author, the minimum mark the
	/// believable heads of `keys` carry, and whether every key has one.
	///
	/// The heads come from [`Heads::latest_by`], so an unverifiable or absent
	/// head is *no* head: it sets `complete: false` and, because silence is
	/// not a claim ([`Marks::rollback`]), it takes its author out of the
	/// floor rather than reading them as a zero — an author only enters when
	/// every key names them. What the result is for is the seal lane's trim
	/// gate (`Spine::oplog_trim_marks`): the oldest fact every live peer
	/// already holds is the only fact a trim may drop (`docs/replication.md`,
	/// "Author marks").
	pub fn live_marks(&self, dataset: &str, keys: &[[u8; 32]]) -> PoolResult<LiveMarks> {
		let mut heads = Vec::with_capacity(keys.len());
		let mut complete = true;
		for key in keys {
			match self.latest_by(dataset, key)? {
				Some(head) => heads.push(head),
				None => complete = false,
			}
		}
		let mut floor = Marks::default();
		if let Some((first, rest)) = heads.split_first() {
			for (author, mark) in first.head.applied.marks().iter() {
				let mut min = mark;
				for head in rest {
					let named = head.head.applied.marks().get(author);
					// A head that doesn't name them withholds the author from
					// the floor entirely — `0` is silence, not a mark.
					if named == 0 {
						min = 0;
						break;
					}
					min = min.min(named);
				}
				if min > 0 {
					floor.raise(author, min);
				}
			}
		}
		Ok(LiveMarks { floor, complete })
	}

	/// Verifies, refuses anything at or below the high-water, then persists.
	///
	/// The head file lands before the high-water file: a crash between them
	/// leaves a head that is simply re-acceptable, never a high-water
	/// pointing at a head that isn't there.
	pub fn accept(&self, signed: &SignedHead) -> PoolResult<()> {
		let _hold = self.hold()?;
		self.accept_locked(signed)
	}

	/// Takes the dataset's next sequence under the writer lock, lets the
	/// caller sign a head at it, and accepts the result — one critical
	/// section, so two writers can never both sign seq n+1, not even from
	/// two processes ([`Heads::hold`]).
	///
	/// `want`: a caller that already promised a sequence to somebody (a
	/// release document signs its own) says so, and is refused with
	/// [`PoolError::StaleSeq`] *before* anything lands if the dataset moved
	/// under it.
	pub(crate) fn accept_next<F>(
		&self,
		dataset: &str,
		want: Option<u64>,
		sign: F,
	) -> PoolResult<SignedHead>
	where
		F: FnOnce(u64) -> SignedHead,
	{
		let _hold = self.hold()?;
		let next = if is_channel_dataset(dataset) {
			self.max_seq_on_disk(dataset)? + 1
		} else {
			self.high_water(dataset)?.seq + 1
		};
		if let Some(want) = want
			&& want != next
		{
			return Err(PoolError::StaleSeq {
				have: next - 1,
				got: want,
			});
		}
		let signed = sign(next);
		self.accept_locked(&signed)?;
		Ok(signed)
	}

	fn accept_locked(&self, signed: &SignedHead) -> PoolResult<()> {
		let dataset = &signed.head.dataset;
		Self::check_name(dataset)?;
		// Release heads are carrier-verified: the publisher's node isn't
		// enrolled here, and the document inside is root-checked on read.
		if is_channel_dataset(dataset) {
			signed.verify_carrier()?;
		} else {
			self.verify_owned(signed, &self.enrolled())?;
			// The reserved band at the top of the space — see [`SEQ_CEILING`].
			// Refused for everyone, the owner included: nothing legitimate
			// lives there, and keeping it empty is what makes a high-water
			// found in it healable instead of a wedge.
			if signed.head.seq > SEQ_CEILING {
				return Err(PoolError::Refused(format!(
					"Head for '{dataset}' at seq {} is in the reserved ceiling band \
					 (past {SEQ_CEILING}); no honest dataset ever gets there.",
					signed.head.seq
				)));
			}
		}
		// The stage's one refusal, in the same place as the other two, and
		// only against our own signature: a head the owner signed is
		// replication, and a stage replicates like any holder. See [`Pen`].
		if signed.node == self.mine {
			self.pen().may_publish(dataset)?;
		}
		let path = self.path_of(dataset, signed.head.seq);
		if is_channel_dataset(dataset) {
			// Sequences are 1-based; a head at 0 is refused as the nonsense it is.
			if signed.head.seq == 0 {
				return Err(PoolError::StaleSeq { have: 0, got: 0 });
			}
			// A channel's rollback protection is the root-signed document
			// inside (whose signed seq must match the head's on read), so the
			// high-water stays out of it: anyone can carrier-sign a head, and
			// letting one move a monotonic mark would let a stranger's head
			// at a huge sequence wedge the channel for the real publisher
			// forever. A taken sequence is taken — first writer wins, and a
			// replay of the same head is a no-op.
			match self.load(dataset, &path, &[])? {
				Some(existing) if existing == *signed => return Ok(()),
				Some(_) => {
					return Err(PoolError::StaleSeq {
						have: signed.head.seq,
						got: signed.head.seq,
					});
				},
				None => {},
			}
			mkdir(&self.dir(dataset))?;
			return write_json(&path, signed);
		}
		let high = self.high_water(dataset)?;
		// Sequences are 1-based, so a fresh dataset's high-water of 0 refuses
		// nothing real and a head at 0 is refused as the nonsense it is.
		if signed.head.seq <= high.seq || signed.head.seq == 0 {
			return Err(PoolError::StaleSeq {
				have: high.seq,
				got: signed.head.seq,
			});
		}
		// **Per author, and only per author** (docs/replication.md, "Author
		// marks, not high-waters"): a head that claims less of one author than
		// this box has already seen is a rewind of that author's coverage and
		// is refused; an author the head says nothing about is silence, not a
		// claim of zero, and refuses nothing (an old head, or a sealer that
		// hasn't seen them yet). The stored marks only ever merge upward.
		if let Some((author, got, have)) = signed.head.applied.marks().rollback(&high.marks) {
			return Err(PoolError::Refused(format!(
				"Head for '{dataset}' marks {author} at {got}, below the {have} this box \
				 has already seen for them; a mark only rises."
			)));
		}
		let mut marks = high.marks;
		marks.merge(signed.head.applied.marks());
		mkdir(&self.dir(dataset))?;
		write_json(&path, signed)?;
		write_json(&self.high_path(dataset), &HighWater {
			seq: signed.head.seq,
			key_epoch: signed.head.key_epoch,
			marks,
		})
	}

	/// The highest sequence any head *file* sits at, believable or not —
	/// what [`Heads::accept_next`] hands out next for channel datasets,
	/// which keep no high-water.
	fn max_seq_on_disk(&self, dataset: &str) -> PoolResult<u64> {
		Ok(self.head_paths(dataset)?.last().map_or(0, |(seq, _)| *seq))
	}

	/// Drops a head the retention policy no longer keeps. The high-water
	/// never moves down with it — that's the whole point of a high-water.
	pub fn forget(&self, dataset: &str, seq: u64) -> PoolResult<()> {
		remove_ok(&self.path_of(dataset, seq))
	}
}

/// One head file, read — see [`Heads::read`].
enum Loaded {
	Believed(SignedHead),
	/// On disk, and not a head this box stands behind: why.
	Unbelievable(String),
	Absent,
}

/// A dataset's head files, read: the heads this box believes, ascending by
/// sequence, and the files it can't — each with its sequence and the
/// reason. See [`Heads::all_checked`].
pub struct HeadFiles {
	pub believed: Vec<SignedHead>,
	pub unbelievable: Vec<(u64, String)>,
}

/// `.part`-then-rename for the small JSON files too: heads are the one thing
/// a torn write would make unreadable.
fn write_json<T: Serialize>(path: &Path, value: &T) -> PoolResult<()> {
	let text = serde_json::to_string(value)
		.map_err(|e| PoolError::Format(format!("{path:?}: {e}")))?;
	write_atomic(path, text.as_bytes())
}
