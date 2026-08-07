//! Manifests, signed heads, and the per-dataset sequence high-water.

use std::{
	collections::BTreeSet,
	fs,
	path::{Path, PathBuf},
	sync::RwLock,
};

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use log::warn;
use serde::{Deserialize, Serialize};

use crate::{
	seal::{read_key, write_key, Address},
	store::{mkdir, read_dir},
	PoolError, PoolResult,
};

/// Manifest layout version. A manifest from a newer pool is refused.
pub const MANIFEST_FORMAT: u32 = 1;
/// Head layout version — "format versions ride heads" from the first release,
/// so old code never loads a snapshot from the future.
pub const HEAD_FORMAT: u32 = 1;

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
	/// is a `u64` fencing counter for the placement doc. Two epochs, two
	/// jobs: this one re-keys, that one fences. The names are kept apart on
	/// purpose — the field still serializes as `epoch`, because the byte was
	/// reserved in chapter 2 and a rename is not a format change.
	#[serde(default, rename = "epoch")]
	pub key_epoch: u8,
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

	/// The same check against a *set* of trusted keys — the doc's enrolled
	/// nodes. Chapter 2 trusted exactly one key; the set is the only thing
	/// that changed, which is why nothing else here moved.
	pub fn verify_any(&self, enrolled: &[[u8; 32]]) -> PoolResult<()> {
		if !enrolled.contains(&self.node) {
			return Err(PoolError::Signature("Head signed by an unenrolled node"));
		}
		if self.head.format > HEAD_FORMAT {
			return Err(PoolError::FromTheFuture {
				what: "head",
				found: self.head.format,
				understood: HEAD_FORMAT,
			});
		}
		if self.head.key_epoch != 0 {
			return Err(PoolError::FromTheFuture {
				what: "head key epoch",
				found: self.head.key_epoch as u32,
				understood: 0,
			});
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

	/// Reads the node key at `path`, minting and persisting one if absent.
	pub fn load_or_mint(path: &Path) -> PoolResult<Self> {
		match read_key::<32>(path)? {
			Some(bytes) => Ok(Self(SigningKey::from_bytes(&bytes))),
			None => {
				let key = Self::mint();
				write_key(path, &key.0.to_bytes())?;
				log::info!("Minted a node key at {path:?}.");
				Ok(key)
			},
		}
	}

	pub fn public(&self) -> [u8; 32] { self.0.verifying_key().to_bytes() }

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
/// rewind it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct HighWater {
	pub seq: u64,
	/// The key epoch, in the file it already writes. Always 0 today. See
	/// [`Head::key_epoch`] for why it is not the doc epoch.
	#[serde(rename = "epoch")]
	pub key_epoch: u8,
}

/// `<pool>/heads/<dataset>/` — one file per retained head plus `high.json`.
///
/// `enrolled` is the set of keys every head here is verified against.
/// Single-node that is the pool's own; the placement doc
/// (`common::federation`) widens it to every enrolled node, and nothing
/// else moved.
pub struct Heads {
	root: PathBuf,
	/// Behind a lock, and deliberately: the enrolled set changes when a doc
	/// arrives on the wire, which is long after every service took its
	/// shared `&Pool`. Requiring `&mut` here would mean either a mutex
	/// around the whole pool or a second `Heads` pointed at the same
	/// directory — and two `Heads` over one directory is two answers to
	/// "whose heads do I trust".
	enrolled: RwLock<Vec<[u8; 32]>>,
	/// This box's own key, so [`Heads::accept`] can tell a head *we* signed
	/// from a head the owner signed and sent us. Only the first kind is
	/// this node publishing.
	mine: [u8; 32],
	/// Whether this box is a stage, and what it still owns. Behind the same
	/// kind of lock and for the same reason as `enrolled`: the answer
	/// changes when a doc lands, long after every service took its `&Pool`.
	pen: RwLock<Pen>,
}

impl Heads {
	pub fn new(root: impl Into<PathBuf>, node: [u8; 32]) -> PoolResult<Self> {
		let root = root.into().join("heads");
		mkdir(&root)?;
		Ok(Self {
			root,
			enrolled: RwLock::new(vec![node]),
			mine: node,
			pen: RwLock::new(Pen::Held),
		})
	}

	/// Puts this box in shared-stage mode for head purposes: from here on it
	/// signs heads only for the datasets in `owns`.
	///
	/// Called with what the placement doc says this node owns, on every doc
	/// delivery, exactly as [`Heads::enroll`] is — so a pen arriving back is
	/// a doc receipt like any other and needs no restart.
	pub fn stage(&self, owns: impl IntoIterator<Item = String>) {
		let pen = Pen::staging(owns);
		log::warn!(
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
	/// re-applying a doc on every delivery costs nothing.
	///
	/// Additive on purpose: this node's own key can never be dropped by a
	/// doc, so a mis-signed doc cannot lock a box out of reading its own
	/// history. Retiring a key is a separate, deliberate act.
	pub fn enroll(&self, keys: impl IntoIterator<Item = [u8; 32]>) {
		let Ok(mut enrolled) = self.enrolled.write() else {
			return;
		};
		for key in keys {
			if !enrolled.contains(&key) {
				enrolled.push(key);
			}
		}
	}

	pub fn enrolled(&self) -> Vec<[u8; 32]> {
		self.enrolled.read().map(|e| e.clone()).unwrap_or_default()
	}

	/// Dataset names are directory names, so they're kept boring on purpose:
	/// a bad name is an error, never a silent normalization that merges two
	/// datasets into one folder.
	///
	/// The grammar grew exactly one character in chapter 3: a single `/`,
	/// making `<prefix>/<service>` (`tuvok/chunk`) a nested directory. Bare
	/// chapter-2 names keep reading and keep working — migration is
	/// additive, and `auth` stays the one global unprefixed dataset. `pool`
	/// deliberately doesn't check that the prefix is a proquint: that a node
	/// name is a quint is the placement doc's business
	/// (`common::federation`), not the store's.
	pub fn check_name(dataset: &str) -> PoolResult<()> {
		let segment = |s: &str| {
			(1..=32).contains(&s.len())
				&& s
					.bytes()
					.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
		};
		let ok = match dataset.split_once('/') {
			Some((prefix, service)) => segment(prefix) && segment(service),
			None => segment(dataset),
		};
		if ok {
			Ok(())
		} else {
			Err(PoolError::Format(format!(
				"Dataset '{dataset}' isn't 1-32 chars of [a-z0-9_], optionally as \
				 <prefix>/<service>"
			)))
		}
	}

	/// The prefix half of a dataset name, if it has one. `tuvok/chunk` is
	/// owned by `tuvok`; `auth` is owned by nobody in particular.
	pub fn prefix_of(dataset: &str) -> Option<&str> {
		dataset.split_once('/').map(|(prefix, _)| prefix)
	}

	fn dir(&self, dataset: &str) -> PathBuf { self.root.join(dataset) }
	fn path_of(&self, dataset: &str, seq: u64) -> PathBuf {
		// Zero-padded so a lexicographic readdir is already in sequence order
		self.dir(dataset).join(format!("{seq:020}.json"))
	}
	fn high_path(&self, dataset: &str) -> PathBuf { self.dir(dataset).join("high.json") }

	/// Every dataset on disk, bare and prefixed alike, sorted.
	///
	/// One level of nesting, because the grammar allows exactly one `/`: a
	/// top-level directory holding head files *is* a dataset, a top-level
	/// directory holding directories is a prefix. Both are enumerated, so a
	/// chapter-2 pool mid-migration reports honestly rather than losing half
	/// its datasets to a rename.
	pub fn datasets(&self) -> PoolResult<Vec<String>> {
		let mut out: Vec<String> = vec![];
		for path in read_dir(&self.root)? {
			if !path.is_dir() {
				continue;
			}
			let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
				continue;
			};
			let inside = read_dir(&path)?;
			if inside.iter().any(|p| p.is_file()) {
				out.push(name.to_string());
			}
			for sub in inside.iter().filter(|p| p.is_dir()) {
				if let Some(leaf) = sub.file_name().and_then(|n| n.to_str()) {
					out.push(format!("{name}/{leaf}"));
				}
			}
		}
		out.sort();
		Ok(out)
	}

	pub fn high_water(&self, dataset: &str) -> PoolResult<HighWater> {
		let path = self.high_path(dataset);
		let Ok(text) = fs::read_to_string(&path) else {
			return Ok(HighWater::default());
		};
		serde_json::from_str(&text).map_err(|e| PoolError::Format(format!("{path:?}: {e}")))
	}

	/// Every *verified* head for a dataset, ascending by sequence. Heads that
	/// fail verification are dropped with a warning rather than poisoning the
	/// list — recovery wants the highest head it can actually believe.
	pub fn all(&self, dataset: &str) -> PoolResult<Vec<SignedHead>> {
		let mut out = vec![];
		let enrolled = self.enrolled();
		for path in read_dir(&self.dir(dataset))? {
			if path.is_dir() || path.file_name().is_some_and(|n| n == "high.json") {
				continue;
			}
			let Ok(text) = fs::read_to_string(&path) else {
				continue;
			};
			match serde_json::from_str::<SignedHead>(&text) {
				Ok(signed) => match signed.verify_any(&enrolled) {
					Ok(()) => out.push(signed),
					Err(e) => warn!("Ignoring head {path:?}: {e}"),
				},
				Err(e) => warn!("Ignoring head {path:?}: {e}"),
			}
		}
		out.sort_by_key(|s| s.head.seq);
		Ok(out)
	}

	pub fn latest(&self, dataset: &str) -> PoolResult<Option<SignedHead>> {
		Ok(self.all(dataset)?.pop())
	}

	/// Verifies, refuses anything at or below the high-water, then persists.
	///
	/// The head file lands before the high-water file: a crash between them
	/// leaves a head that is simply re-acceptable, never a high-water
	/// pointing at a head that isn't there.
	pub fn accept(&self, signed: &SignedHead) -> PoolResult<()> {
		let dataset = &signed.head.dataset;
		Self::check_name(dataset)?;
		signed.verify_any(&self.enrolled())?;
		// The stage's one refusal, in the same place as the other two, and
		// only against our own signature: a head the owner signed is
		// replication, and a stage replicates like any holder. See [`Pen`].
		if signed.node == self.mine {
			self.pen().may_publish(dataset)?;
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
		mkdir(&self.dir(dataset))?;
		write_json(&self.path_of(dataset, signed.head.seq), signed)?;
		write_json(&self.high_path(dataset), &HighWater {
			seq: signed.head.seq,
			key_epoch: signed.head.key_epoch,
		})
	}

	/// Drops a head the retention policy no longer keeps. The high-water
	/// never moves down with it — that's the whole point of a high-water.
	pub fn forget(&self, dataset: &str, seq: u64) -> PoolResult<()> {
		let path = self.path_of(dataset, seq);
		match fs::remove_file(&path) {
			Ok(()) => Ok(()),
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
			Err(e) => Err(PoolError::Io(format!("{path:?}: {e}"))),
		}
	}
}

/// `.part`-then-rename for the small JSON files too: heads are the one thing
/// a torn write would make unreadable.
fn write_json<T: Serialize>(path: &Path, value: &T) -> PoolResult<()> {
	let text = serde_json::to_string(value)
		.map_err(|e| PoolError::Format(format!("{path:?}: {e}")))?;
	let part = path.with_extension("part");
	fs::write(&part, text).map_err(|e| PoolError::Io(format!("{part:?}: {e}")))?;
	fs::rename(&part, path).map_err(|e| PoolError::Io(format!("{path:?}: {e}")))
}
