//! **The node's end of the pocket** — registers, mint-requests, envelopes
//! and payload bytes, exchanged over any authenticated edge (D5–D7).
//!
//! [`client::pocket`] is the carrier's half: a phone stores what it picks
//! up and hands it over where it lands. This module is what a *node* does
//! with one [`Bundle`] and how it builds the answer — one function,
//! [`exchange`], called by chunk's socket arm (the phone edge) and the
//! union HTTP hop (the node edge), so the two doors cannot drift.
//!
//! ## What an exchange does, in order
//!
//! - **registers in**: the carried doc and heads go through the *same
//!   accepts the wire uses* — [`Plane`]'s installed [`Gossip`] sink is
//!   `talebox::fed::Node::{take_doc, take_head}` — so a doc off a pocket
//!   fences, demotes and closes moved sessions exactly like a doc off the
//!   wire, and a head off a pocket clears stage journals through
//!   `union::heard`. Epidemic propagation is not a protocol; it is
//!   permission to call `accept` off the wire.
//! - **the watermark in**: verified against the **pen of auth's dataset**
//!   — the same one-check `union::heard` makes for heads — then max-merged
//!   into the `revoked.json` every slepau already reads. A pocket carries
//!   the boot to the campsite.
//! - **requests and envelopes**: spooled in this box's own
//!   [`client::pocket::Pocket`] (a node's spool *is* a pocket), and where
//!   this box holds auth's pen, answered on the spot through the
//!   registered [`Minter`].
//! - **the answer out**: this box's registers, its spool, its **want
//!   list** (sealed blobs its heads name that its store lacks), and the
//!   payload bytes the carrier's want list asked for, budget-bounded.
//!
//! ## Why a carried register can never hurt
//!
//! Every register here is signed and monotonic with a persisted
//! high-water on the receiving side — `Heads::accept`, `Fed::accept`, and
//! the watermark's max-merge. A stale or malicious carrier can *delay*
//! freshness, never rewind it, which is the property that makes "any
//! authenticated edge" safe to say.

use std::{
	collections::{BTreeMap, BTreeSet},
	fs,
	future::Future,
	io,
	path::{Path, PathBuf},
	sync::{Mutex, OnceLock},
	time::UNIX_EPOCH,
};

use base64::prelude::{BASE64_STANDARD, Engine};
use client::{
	envelope::{Envelope, MintRequest},
	pocket::{BLOB_CARRY_MAX, Blob, Bundle, Pocket, WANTS_MAX},
};
use ed25519_dalek::{Signer, SigningKey};
use lazy_static::lazy_static;
use log::{debug, error, info, warn};
use pool::{
	head::SignedHead,
	seal::{Address, read_key32},
};
use serde::{Deserialize, Serialize};

use crate::{
	conf::Conf,
	federation::{Doc, SignedDoc},
	node::Plane,
	utils::get_secs,
};

/// What a watermark signature covers — its own domain, like every other
/// signature in the tree.
pub const WATERMARK_DOMAIN: &[u8] = b"talebox-watermark-v1";

lazy_static! {
	/// Where the revocation watermarks live — auth writes it, every slepau
	/// reads it (`auth::revoke` re-exports this). Defined here because the
	/// gossip plane merges into the same file.
	pub static ref REVOKED_PATH: String =
		std::env::var("REVOKED_PATH").unwrap_or_else(|_| "keys/revoked.json".into());
	/// The signed watermark this box last accepted off an edge, verbatim —
	/// what a box that cannot sign one (every box but auth's pen) hands out.
	pub static ref REVOKED_CARRY_PATH: String = std::env::var("REVOKED_CARRY_PATH")
		.unwrap_or_else(|_| "keys/revoked.carry.json".into());
	/// This node's gossip spool. A node's spool is a pocket — the same
	/// type a phone carries, on a box that doesn't move.
	pub static ref POCKET_DIR: String =
		std::env::var("POCKET_DIR").unwrap_or_else(|_| "pocket".into());
}

// ── the revocation file, as every writer sees it ────────────────────────

/// **`revoked.json`'s body**: the per-user table every slepau reads, and
/// the register's counter beside it.
///
/// The counter is what a carried watermark is ordered by —
/// [`absorb_watermark`] refuses one at or below what it holds. It used to
/// be the file's mtime, which a same-second rewrite or a clock step-back
/// leaves where it was, so the newest revocation never left the pen
/// (FED-10). Now it lives in the body, moves on every write that changes
/// the table, and merges as a max on every box: if auth's pen ever moves,
/// the new pen's handout continues above the old one's and no peer refuses
/// it as stale.
///
/// A bare table — the shape every box wrote before the counter existed —
/// still reads, with the counter seeded from the file's mtime in seconds:
/// exactly the number the old code handed out last, so the first bump
/// lands above what every peer already holds and nothing regresses at
/// upgrade. The seed is used once; from the first counted write on, the
/// clock has no say.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Revoked {
	pub counter: u64,
	pub table: BTreeMap<String, u64>,
}

/// Both shapes the file has ever had. `Counted` first: a bare table is an
/// object of numbers and can never satisfy it.
#[derive(Deserialize)]
#[serde(untagged)]
enum RevokedBody {
	Counted {
		counter: u64,
		table: BTreeMap<String, u64>,
	},
	Bare(BTreeMap<String, u64>),
}

impl Revoked {
	/// Parses either shape. `seed` is the counter a bare table gets.
	/// `Ok((table, counted))` says which shape it was, so a writer can put
	/// a bare file into today's shape once and leave a counted one alone
	/// when nothing moved.
	pub fn parse(bytes: &[u8], seed: u64) -> Result<(Self, bool), serde_json::Error> {
		Ok(match serde_json::from_slice::<RevokedBody>(bytes)? {
			RevokedBody::Counted { counter, table } => (Self { counter, table }, true),
			RevokedBody::Bare(table) => (
				Self {
					counter: seed,
					table,
				},
				false,
			),
		})
	}

	/// Reads `path`, either shape, seeding a bare table off its mtime.
	/// `NotFound` is the caller's to interpret; bytes that are neither
	/// shape are `InvalidData`.
	pub fn read(path: &Path) -> io::Result<Self> {
		let bytes = fs::read(path)?;
		Self::parse(&bytes, mtime_secs(path))
			.map(|(v, _)| v)
			.map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
	}

	/// **The max-fold**: every mark in `from` that is above the one held
	/// advances it. The users whose mark moved. A mark only ever advances,
	/// so two copies of the table can disagree only by one being behind —
	/// which is what makes a replay free and a rewind unrepresentable.
	pub fn fold(&mut self, from: &BTreeMap<String, u64>) -> BTreeSet<String> {
		let mut moved = BTreeSet::new();
		for (user, mark) in from {
			let held = self.table.entry(user.clone()).or_insert(0);
			if *mark > *held {
				*held = *mark;
				moved.insert(user.clone());
			}
		}
		moved
	}
}

fn mtime_secs(path: &Path) -> u64 {
	fs::metadata(path)
		.and_then(|m| m.modified())
		.ok()
		.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
		.map(|d| d.as_secs())
		.unwrap_or(0)
}

/// What a locked read of the revocation file found.
#[derive(Debug)]
pub enum Found {
	/// Today's shape.
	Counted(Revoked),
	/// The shape from before the counter, seeded — a write puts it into
	/// today's shape.
	Bare(Revoked),
	/// Never written here.
	Absent,
	/// Present and provably not a table. Its mtime rides along as the
	/// floor a rewrite continues the counter from, for the same reason a
	/// bare table is seeded.
	Corrupt { why: String, seed: u64 },
}

/// **The one read-modify-write on the revocation file**, under an
/// exclusive `flock` on `<file>.lock` beside it.
///
/// Auth's boot fold, its publish, and the gossip absorb all edit the same
/// file from whichever process holds them — the one binary and the CLI,
/// or a split deployment's several — and each used to read, max, and
/// write with nothing between: an absorb landing between a boot's read
/// and its write lost its mark until the next carry (P3/P4). The lock is
/// held from the read to the rename. Readers (`auth::revoke::reload`,
/// every request) take no lock: the write is a rename, so they see one
/// whole table or the other.
pub struct RevokedEdit {
	_lock: fs::File,
	path: PathBuf,
	/// What the file said under the lock, before this edit.
	pub found: Found,
}

impl RevokedEdit {
	/// Takes the lock on [`REVOKED_PATH`] and reads it.
	pub fn open() -> io::Result<Self> { Self::open_at(Path::new(REVOKED_PATH.as_str())) }

	/// Takes the lock beside `path` and reads. `Err` is a file that is
	/// there and cannot be read — and then nothing may be written over it,
	/// because the bytes may be a perfect table that is merely not this
	/// process's to read, and a rename would drop what gossip carried in.
	pub fn open_at(path: &Path) -> io::Result<Self> {
		if let Some(parent) = path.parent() {
			fs::create_dir_all(parent)?;
		}
		let lock = fs::OpenOptions::new()
			.create(true)
			.truncate(false)
			.write(true)
			.open(lock_path(path))?;
		lock.lock()?;
		let found = match fs::read(path) {
			Ok(bytes) => match Revoked::parse(&bytes, mtime_secs(path)) {
				Ok((table, true)) => Found::Counted(table),
				Ok((table, false)) => Found::Bare(table),
				Err(err) => Found::Corrupt {
					why: err.to_string(),
					seed: mtime_secs(path),
				},
			},
			Err(err) if err.kind() == io::ErrorKind::NotFound => Found::Absent,
			Err(err) => return Err(err),
		};
		Ok(Self {
			_lock: lock,
			path: path.to_path_buf(),
			found,
		})
	}

	/// The table as found — empty where there is none to keep.
	pub fn table(&self) -> BTreeMap<String, u64> {
		match &self.found {
			Found::Counted(v) | Found::Bare(v) => v.table.clone(),
			Found::Absent | Found::Corrupt { .. } => BTreeMap::new(),
		}
	}

	/// The counter every write continues from.
	pub fn counter(&self) -> u64 {
		match &self.found {
			Found::Counted(v) | Found::Bare(v) => v.counter,
			Found::Absent => 0,
			Found::Corrupt { seed, .. } => *seed,
		}
	}

	/// Is the file already in today's shape, holding exactly `table`? Then
	/// a write would only churn the counter — and every carrier's slot with
	/// it.
	pub fn holds(&self, table: &BTreeMap<String, u64>) -> bool {
		matches!(&self.found, Found::Counted(v) if v.table == *table)
	}

	/// Writes `table` with the counter moved past what was held: every
	/// write that changes the table is a new register. Atomic —
	/// tmp-then-rename. The counter written.
	pub fn write(self, table: BTreeMap<String, u64>) -> io::Result<u64> {
		let counter = self.counter() + 1;
		self.write_at(counter, table)?;
		Ok(counter)
	}

	/// Writes with the counter given — the absorb's `max(held, carried)`,
	/// which must **not** bump: the carried number *is* the register.
	pub fn write_at(self, counter: u64, table: BTreeMap<String, u64>) -> io::Result<()> {
		let text = serde_json::to_string(&Revoked { counter, table })
			.map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
		let tmp = self.path.with_extension("tmp");
		fs::write(&tmp, text.as_bytes())?;
		fs::rename(&tmp, &self.path)
	}
}

fn lock_path(path: &Path) -> PathBuf { path.with_extension("lock") }

// ── the revocation watermark, as a register ─────────────────────────────

/// **Auth's per-user revocation watermark, signed by the pen.**
///
/// The table is already register-shaped — a monotonic per-user max — but
/// until D5 it travelled only as a file the slepau on one box share, so a
/// revoked token could reconnect at any *other* box until TTL. Signed by
/// the node key of the box the doc gives auth's dataset to, it rides any
/// edge; max-merge on arrival is what makes a replayed or reordered copy
/// harmless.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SignedWatermark {
	pub table: BTreeMap<String, u64>,
	/// The register's counter — [`Revoked::counter`] as the pen held it
	/// when it signed. Bumped by the pen on every change and never by the
	/// clock, so a same-second rewrite or a step-back still orders
	/// (FED-10). An unchanged table re-signs with the same number, so it
	/// hands out identical bytes and never churns a carrier's slot.
	///
	/// On the wire this was `secs` — the file's mtime — and the alias keeps
	/// a watermark an older pen signed verifying: the bytes under the
	/// signature are the same eight, whatever the field was called.
	#[serde(alias = "secs")]
	pub counter: u64,
	/// The signing node key, hex.
	pub node: String,
	pub sig: String,
}

impl SignedWatermark {
	/// `talebox-watermark-v1 ‖ counter ‖ (user ‖ mark)*` — the table in its
	/// BTreeMap order, so both ends serialize the same bytes.
	pub fn signing_payload(&self) -> Vec<u8> {
		let mut out = Vec::with_capacity(WATERMARK_DOMAIN.len() + 16 * self.table.len());
		out.extend_from_slice(WATERMARK_DOMAIN);
		out.extend_from_slice(&self.counter.to_le_bytes());
		for (user, mark) in &self.table {
			out.extend_from_slice(&(user.len() as u32).to_le_bytes());
			out.extend_from_slice(user.as_bytes());
			out.extend_from_slice(&mark.to_le_bytes());
		}
		out
	}

	/// Signs `table` at register `counter` with this box's node key.
	pub fn sign(key: &SigningKey, table: BTreeMap<String, u64>, counter: u64) -> Self {
		let mut signed = Self {
			table,
			counter,
			node: hex::encode(key.verifying_key().to_bytes()),
			sig: String::new(),
		};
		signed.sig = hex::encode(key.sign(&signed.signing_payload()).to_bytes());
		signed
	}

	/// Did `pen` sign this? Malformed and unverifying are one `false`.
	pub fn verified_by(&self, pen: &[u8; 32]) -> bool {
		hex::decode(&self.node).ok().as_deref() == Some(pen)
			&& client::secret::verify(&self.node, &self.signing_payload(), &self.sig)
	}
}

/// **Whose key holds the pen for auth's dataset** — the register's one
/// trust anchor, same shape as `talebox::union::pen_key`.
fn auth_pen() -> Option<[u8; 32]> {
	let doc = crate::node::doc()?;
	let dataset = &Conf::of("auth").pool_dataset;
	doc
		.owner_of(dataset)
		.and_then(|owner| doc.node(owner))
		.map(|owner| owner.node_pk)
}

/// Does this box hold auth's pen? A box in no federation does — a solo
/// family's one box is everything's pen, which is what lets it mint.
fn i_hold_auth_pen() -> bool {
	match (auth_pen(), node_key()) {
		(Some(pen), Some(key)) => key.verifying_key().to_bytes() == pen,
		(None, _) => crate::node::doc().is_none(),
		_ => false,
	}
}

/// This box's node signing key, loaded once. `None` on a box with no pool
/// — which is a box with no registers to sign either.
fn node_key() -> Option<&'static SigningKey> {
	static KEY: OnceLock<Option<SigningKey>> = OnceLock::new();
	KEY
		.get_or_init(|| {
			read_key32(Path::new(pool::K_NODE.as_str()))
				.ok()
				.flatten()
				.map(|bytes| SigningKey::from_bytes(&bytes))
		})
		.as_ref()
}

/// The watermark this box may hand a carrier: signed fresh where this box
/// is the pen (at the file's own counter, so an unchanged table hands out
/// identical bytes), and the last verified copy verbatim everywhere else.
pub fn watermark_handout() -> Option<SignedWatermark> {
	if i_hold_auth_pen() {
		let key = node_key()?;
		let revoked = Revoked::read(Path::new(REVOKED_PATH.as_str())).ok()?;
		if revoked.table.is_empty() {
			return None;
		}
		return Some(SignedWatermark::sign(key, revoked.table, revoked.counter));
	}
	serde_json::from_slice(&fs::read(REVOKED_CARRY_PATH.as_str()).ok()?).ok()
}

/// **A watermark off an edge.** Verified against auth's pen, kept verbatim
/// for onward carry if newer, and max-merged into the `revoked.json` every
/// slepau on this box reads. Returns whether anybody's mark advanced.
pub fn absorb_watermark(signed: &SignedWatermark) -> bool {
	let Some(pen) = auth_pen() else {
		// No doc, no pen, no anchor: a solo box takes nobody's word on who
		// is revoked, exactly as it did before there was gossip.
		return false;
	};
	if !signed.verified_by(&pen) {
		warn!(
			"[gossip] A carried revocation watermark isn't the pen's ({}); refused.",
			signed.node
		);
		return false;
	}
	if i_hold_auth_pen() {
		// Our file is the original; a carried copy of it is never news here.
		return false;
	}
	let moved = absorb_verified(
		signed,
		Path::new(REVOKED_CARRY_PATH.as_str()),
		Path::new(REVOKED_PATH.as_str()),
	);
	if moved.is_empty() {
		return false;
	}
	info!(
		"[gossip] The revocation watermark advanced to {} off a carried copy; {} \
		 member(s) moved on it.",
		signed.counter,
		moved.len()
	);
	// A freshly-revoked member's sockets close now, on this box, rather
	// than on the next validity check — and only theirs.
	crate::node::close_sessions(moved.into_iter().collect());
	true
}

/// The file half of [`absorb_watermark`], after the signature: is this
/// newer than the copy at `carry`, and what in its table advances the
/// file at `revoked`. Split from the trust half so the ordering rule can
/// be pinned without a placement doc in the process.
///
/// Newer means **a higher counter**, nothing else. The carry is the last
/// handout this box verified *and folded*; the file's own counter takes
/// the max, so this box would hand out something at least as new if the
/// pen came to it. The users whose mark moved — empty for a replay, a
/// stale copy, or a fresh copy of the same table.
///
/// The fold first, the carry after: a copy this box couldn't fold — the
/// file there and unreadable, or a write that failed — leaves the carry
/// where it was, so the same register is delivered again at the next
/// exchange and folds once the file reads. Advancing the carry first made
/// that redelivery a "replay", and the marks waited for a newer register
/// that might never come.
pub(crate) fn absorb_verified(
	signed: &SignedWatermark,
	carry: &Path,
	revoked: &Path,
) -> BTreeSet<String> {
	let held: SignedWatermark = fs::read(carry)
		.ok()
		.and_then(|bytes| serde_json::from_slice(&bytes).ok())
		.unwrap_or_default();
	if signed.counter <= held.counter {
		return BTreeSet::new();
	}
	// Fold the table into the file `authenticate` reads, under the lock
	// every writer of it takes…
	let edit = match RevokedEdit::open_at(revoked) {
		Ok(edit) => edit,
		Err(err) => {
			// Present and unreadable: not ours to write over — see
			// `RevokedEdit::open_at`. The carry stays where it was, so the
			// next exchange delivers this copy again.
			error!(
				"[gossip] Reading {revoked:?}: {err}; the carried marks wait for a human, \
				 and come again at the next exchange."
			);
			return BTreeSet::new();
		},
	};
	if let Found::Corrupt { why, .. } = &edit.found {
		error!(
			"[gossip] Parsing {revoked:?}: {why}. Writing it again from the carried copy."
		);
	}
	let mut table = Revoked {
		counter: edit.counter().max(signed.counter),
		table: edit.table(),
	};
	let moved = table.fold(&signed.table);
	let unchanged =
		moved.is_empty() && table.counter == edit.counter() && edit.holds(&table.table);
	if !unchanged {
		// A fresh copy of what is already here, in today's shape, is not
		// written: a rewrite would only make every reader re-parse.
		if let Err(err) = edit.write_at(table.counter, table.table) {
			error!("[gossip] Writing {revoked:?}: {err}");
			return BTreeSet::new();
		}
	}
	// …and only then keep the envelope verbatim, what we hand the next
	// pocket.
	if let Ok(text) = serde_json::to_string(signed) {
		write_atomic(carry, text.as_bytes());
	}
	moved
}

fn write_atomic(path: &Path, bytes: &[u8]) {
	if let Some(parent) = path.parent() {
		fs::create_dir_all(parent).ok();
	}
	let tmp = path.with_extension("tmp");
	if let Err(err) = fs::write(&tmp, bytes).and_then(|()| fs::rename(&tmp, path)) {
		error!("[gossip] Writing {path:?}: {err}");
	}
}

// ── the seams the node plane carries ────────────────────────────────────

/// **What a node does with a register off any edge** — installed by the
/// binary that owns the wire (`talebox::fed::Node`), so a doc or head off
/// a pocket takes exactly the path one off the wire takes: same accept,
/// same fencing, same demotion, same `union::heard`.
pub trait Gossip: Send + Sync {
	fn take_doc(&self, from: &str, signed: &SignedDoc) -> bool;
	fn take_head(&self, from: &str, signed: &SignedHead) -> bool;

	/// **Hands a doc to one named node and waits for its word** — the fence
	/// a flip needs before the new owner may open. `Ok` is the old owner's
	/// own sentence about the epoch it ended up on; `Err` is why there is
	/// no such evidence (no address, nobody answered, the frame went out
	/// into silence), and a ceremony that takes it as a fence has two pens
	/// on one page (FED-4b). When `name` is this box, the node takes the
	/// doc in-process — the same accept, the same session close, the same
	/// demotion a doc off the wire gets — and answers in kind.
	///
	/// On this trait rather than a sibling, deliberately: the node's
	/// accepts and its deliveries are the two ends of one wire, the plane
	/// already has exactly one registry for it, and a second registry would
	/// be a second place to forget (`Intake::canon` made the same call).
	fn fence_owner<'a>(
		&'a self,
		name: &'a str,
		doc: &'a Doc,
		signed: &'a SignedDoc,
	) -> std::pin::Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>>;
}

/// **What answers a mint-request** — registered by auth, asked by
/// [`exchange`]. `Err` is a refusal in the minter's words; the request
/// stays spooled either way, so a refusal here is a delay, not a loss.
pub trait Minter: Send + Sync {
	fn mint(&self, request: &MintRequest) -> Result<Envelope, String>;
}

/// This node's spool — a [`Pocket`], because a node's spool is a pocket
/// on a box that doesn't move. Opened once, at [`POCKET_DIR`].
pub fn pocket() -> Option<&'static Mutex<Pocket>> {
	static POCKET: OnceLock<Option<Mutex<Pocket>>> = OnceLock::new();
	POCKET
		.get_or_init(|| match Pocket::open(POCKET_DIR.as_str()) {
			Ok(pocket) => Some(Mutex::new(pocket)),
			Err(err) => {
				error!(
					"[gossip] Couldn't open the spool at '{}': {err}",
					POCKET_DIR.as_str()
				);
				None
			},
		})
		.as_ref()
}

// ── the exchange ────────────────────────────────────────────────────────

/// **One bundle in, one bundle out** — the whole node side of a pocket
/// exchange, whichever door it arrived through. `from` is for log lines
/// only; nothing here trusts the carrier with anything but carriage.
pub fn exchange(from: &str, theirs: &Bundle) -> Bundle {
	let now = get_secs();
	take(from, theirs, now);
	answer(theirs, now)
}

/// The inbound half alone — registers through their accepts, the spool
/// fed, requests minted where this box may — for the caller that already
/// *has* the answer in hand (`talebox::union::gossip_sweep` absorbing what
/// the owner sent back).
pub fn take(from: &str, theirs: &Bundle, now: u64) {
	let plane = Plane::current();
	if let Some(gossip) = plane.and_then(Plane::gossip) {
		if let Some(doc) = &theirs.doc {
			match serde_json::from_value::<SignedDoc>(doc.clone()) {
				Ok(signed) => {
					gossip.take_doc(from, &signed);
				},
				Err(err) => debug!("[gossip] {from} carried a doc that isn't one: {err}"),
			}
		}
		for head in &theirs.heads {
			match serde_json::from_value::<SignedHead>(head.clone()) {
				Ok(signed) => {
					gossip.take_head(from, &signed);
				},
				Err(err) => debug!("[gossip] {from} carried a head that isn't one: {err}"),
			}
		}
	}
	if let Some(watermark) = &theirs.watermark {
		match serde_json::from_value::<SignedWatermark>(watermark.clone()) {
			Ok(signed) => {
				absorb_watermark(&signed);
			},
			Err(err) => debug!("[gossip] {from} carried a watermark that isn't one: {err}"),
		}
	}
	let Some(pocket) = pocket() else {
		return;
	};
	let Ok(mut pocket) = pocket.lock() else {
		return;
	};
	// The spool takes the small stuff: requests, envelopes, receipts. It
	// re-checks signatures, windows and receipts itself.
	pocket
		.absorb(
			&Bundle {
				requests: theirs.requests.clone(),
				envelopes: theirs.envelopes.clone(),
				received: theirs.received.clone(),
				..Default::default()
			},
			now,
		)
		.ok();
	// Mint what this box is entitled to answer: fresh, proven requests with
	// no envelope already spooled — an ask answered twice is a session
	// recorded twice, for nobody. The minter enforces the rest (the fence,
	// the device registry, the window).
	if let Some(minter) = plane.and_then(Plane::minter) {
		let mut minted = Vec::new();
		let spool = pocket.handout(now);
		for request in spool.requests {
			if spool.envelopes.iter().any(|e| e.id == request.id) {
				continue;
			}
			match minter.mint(&request) {
				Ok(envelope) => {
					info!(
						"[gossip] Minted a fresh session for {} ({}), sealed to their \
						 device. It rides home in whatever pocket comes.",
						request.user, request.id
					);
					minted.push(envelope);
				},
				Err(why) => debug!("[gossip] Not minting {}: {why}", request.id),
			}
		}
		if !minted.is_empty() {
			pocket
				.absorb(
					&Bundle {
						envelopes: minted,
						..Default::default()
					},
					now,
				)
				.ok();
		}
	}
}

/// The outbound half: this box's registers, its spool, its wants, and the
/// bytes the carrier's wants asked for.
fn answer(theirs: &Bundle, now: u64) -> Bundle {
	let fed = Plane::current().and_then(|plane| plane.fed().cloned());
	let mut out = Bundle {
		node: fed.as_ref().and_then(|fed| fed.me()).unwrap_or_default(),
		doc: fed
			.as_ref()
			.and_then(|fed| fed.signed().ok().flatten())
			.and_then(|signed| serde_json::to_value(signed).ok()),
		watermark: watermark_handout().and_then(|w| serde_json::to_value(w).ok()),
		..Default::default()
	};
	if let Some(pocket) = pocket() {
		if let Ok(mut pocket) = pocket.lock() {
			pocket.sweep(now);
			let spool = pocket.handout(now);
			out.requests = spool.requests;
			out.envelopes = spool.envelopes;
			out.received = spool.received;
		}
	}
	let Some(pool) = crate::init::pool() else {
		return out;
	};
	let doc = crate::node::doc();
	// The newest head per dataset — the pen's word where the doc names a
	// pen, because only the pen's head is an ack; any newest head
	// otherwise, because freshness is still freshness.
	for dataset in pool.datasets().unwrap_or_default() {
		let pen = doc.as_ref().and_then(|doc| {
			doc
				.owner_of(&dataset)
				.and_then(|owner| doc.node(owner))
				.map(|owner| owner.node_pk)
		});
		let head = match pen {
			Some(pen) => pool.latest_head_by(&dataset, &pen).ok().flatten(),
			None => pool.latest_head(&dataset).ok().flatten(),
		};
		if let Some(head) = head {
			if let Ok(value) = serde_json::to_value(&head) {
				out.heads.push(value);
			}
		}
		if out.heads.len() >= client::pocket::HEADS_MAX {
			break;
		}
	}
	out.wants = wants(pool);
	// Payload bytes, exactly as asked: the carrier's want list against this
	// box's store, bounded. Sealed ciphertext, content-addressed — safe in
	// any pocket, verified by address at the far end.
	let mut spent = 0u64;
	for address in theirs.wants.iter().take(WANTS_MAX) {
		let Ok(address) = address.parse::<Address>() else {
			continue;
		};
		let Ok(bytes) = pool.store().get(&address) else {
			continue;
		};
		if spent + bytes.len() as u64 > BLOB_CARRY_MAX {
			continue;
		}
		spent += bytes.len() as u64;
		out.blobs.push(Blob {
			address: address.to_hex(),
			b64: BASE64_STANDARD.encode(bytes),
		});
	}
	// What the carrier holds that this box already has (or just took) can
	// stop riding: `taken` is how a pocket empties.
	out.taken = theirs
		.carrying
		.iter()
		.filter(|address| {
			address
				.parse::<Address>()
				.map(|a| pool.store().has(&a))
				.unwrap_or(false)
		})
		.cloned()
		.collect();
	out
}

/// **What this box is missing**: every blob its newest heads name that its
/// store doesn't hold — a manifest that never arrived is itself the want.
/// Bounded, deduplicated, and recomputed per exchange; a family's pool has
/// datasets in the tens, not the millions.
fn wants(pool: &pool::Pool) -> Vec<String> {
	let mut out = BTreeSet::new();
	for dataset in pool.datasets().unwrap_or_default() {
		let Ok(Some(head)) = pool.latest_head(&dataset) else {
			continue;
		};
		match pool.blobs_of(&head) {
			Ok(blobs) => out.extend(
				blobs
					.into_iter()
					.filter(|address| !pool.store().has(address))
					.map(|address| address.to_hex()),
			),
			// The head is here and its manifest isn't: the manifest is the
			// want, and the rest follows once it lands.
			Err(_) => {
				out.insert(head.head.manifest.to_hex());
			},
		}
		if out.len() >= WANTS_MAX {
			break;
		}
	}
	out.into_iter().take(WANTS_MAX).collect()
}

/// **Carried payload bytes, delivered.** Stores each blob whose content
/// matches its claimed address and returns the addresses this box now
/// holds — including ones it already had, so the carrier can stop carrying
/// either way. A blob whose bytes hash elsewhere is dropped silently: it
/// was never the thing that was wanted.
pub fn take_blobs(blobs: &[Blob]) -> Vec<String> {
	let Some(pool) = crate::init::pool() else {
		return Vec::new();
	};
	let mut taken = Vec::new();
	for blob in blobs {
		let Ok(claimed) = blob.address.parse::<Address>() else {
			continue;
		};
		let Ok(bytes) = BASE64_STANDARD.decode(&blob.b64) else {
			continue;
		};
		if Address::of(&bytes) != claimed {
			warn!(
				"[gossip] A carried blob's bytes aren't its address ({}); dropped.",
				blob.address
			);
			continue;
		}
		match pool.store().put(&bytes) {
			Ok(_) => taken.push(blob.address.clone()),
			Err(err) => error!("[gossip] Couldn't store a carried blob: {err}"),
		}
	}
	if !taken.is_empty() {
		info!("[gossip] {} wanted blob(s) arrived by pocket.", taken.len());
	}
	taken
}

#[cfg(test)]
mod tests {
	use super::*;

	fn key(fill: u8) -> SigningKey { SigningKey::from_bytes(&[fill; 32]) }

	#[test]
	fn a_watermark_verifies_only_under_its_pen() {
		let pen = key(1);
		let table = BTreeMap::from([("nina".to_string(), 1_700_000_000u64)]);
		let signed = SignedWatermark::sign(&pen, table, 42);
		assert!(signed.verified_by(&pen.verifying_key().to_bytes()));
		assert!(!signed.verified_by(&key(2).verifying_key().to_bytes()));
		// A bent table is nothing.
		let mut bent = signed.clone();
		bent.table.insert("nina".into(), 0);
		assert!(!bent.verified_by(&pen.verifying_key().to_bytes()));
		let mut later = signed.clone();
		later.counter = 43;
		assert!(!later.verified_by(&pen.verifying_key().to_bytes()));
	}

	/// A watermark an older pen signed named the register `secs` and put
	/// the file's mtime in it. The same eight bytes sit under the
	/// signature, so it still verifies here — and orders, as the number it
	/// is.
	#[test]
	fn a_watermark_signed_under_the_old_field_name_still_verifies() {
		let pen = key(1);
		let table = BTreeMap::from([("nina".to_string(), 1_700_000_000u64)]);
		let old = serde_json::to_string(&SignedWatermark::sign(&pen, table, 1_700_000_042))
			.unwrap()
			.replace("\"counter\"", "\"secs\"");
		assert!(old.contains("\"secs\""), "{old}");
		let parsed: SignedWatermark = serde_json::from_str(&old).unwrap();
		assert_eq!(parsed.counter, 1_700_000_042);
		assert!(parsed.verified_by(&pen.verifying_key().to_bytes()));
	}

	// ── the file, and its counter ──────────────────────────────────

	fn scratch(test: &str) -> crate::test_env::TmpDir {
		crate::test_env::TmpDir::new("common_gossip", test)
	}

	fn table(marks: &[(&str, u64)]) -> BTreeMap<String, u64> {
		marks.iter().map(|(u, m)| ((*u).to_string(), *m)).collect()
	}

	/// The shape every box wrote before the counter: a bare table. It
	/// reads, and its counter is what the old pen would have handed out —
	/// the file's mtime — so the first counted write lands above every
	/// peer's held copy rather than at 1, which every peer would refuse
	/// forever.
	#[test]
	fn a_bare_table_reads_with_its_mtime_as_the_counter() {
		let dir = scratch("bare");
		let path = dir.join("revoked.json");
		fs::write(&path, r#"{"nina": 1700000000}"#).unwrap();
		let mtime = mtime_secs(&path);
		assert!(mtime > 0);
		let read = Revoked::read(&path).unwrap();
		assert_eq!(read.table, table(&[("nina", 1_700_000_000)]));
		assert_eq!(read.counter, mtime, "seeded from the mtime, once");

		let edit = RevokedEdit::open_at(&path).unwrap();
		assert!(matches!(edit.found, Found::Bare(_)));
		let counter = edit.write(read.table.clone()).unwrap();
		assert_eq!(
			counter,
			mtime + 1,
			"the first counted write is above the seed"
		);
		let edit = RevokedEdit::open_at(&path).unwrap();
		assert!(matches!(&edit.found, Found::Counted(v) if v.counter == mtime + 1));
	}

	/// **Two writes in one second are two registers.** Ordered by the
	/// mtime they were one, and the newest revocation never left the pen
	/// (FED-10).
	#[test]
	fn a_rewrite_in_the_same_second_still_advances_the_counter() {
		let dir = scratch("same_second");
		let path = dir.join("revoked.json");
		let first = RevokedEdit::open_at(&path)
			.unwrap()
			.write(table(&[("nina", 1)]))
			.unwrap();
		let second = RevokedEdit::open_at(&path)
			.unwrap()
			.write(table(&[("nina", 1), ("olu", 2)]))
			.unwrap();
		assert_eq!(second, first + 1);
		assert_eq!(Revoked::read(&path).unwrap().counter, second);
	}

	/// …and a clock that stepped back has no say either: the counter is in
	/// the body, so a file whose mtime went *backwards* still moves forward.
	#[test]
	fn a_clock_step_back_never_rewinds_the_counter() {
		let dir = scratch("step_back");
		let path = dir.join("revoked.json");
		let before = RevokedEdit::open_at(&path)
			.unwrap()
			.write(table(&[("nina", 1)]))
			.unwrap();
		fs::File::options()
			.write(true)
			.open(&path)
			.unwrap()
			.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1))
			.unwrap();
		let after = RevokedEdit::open_at(&path)
			.unwrap()
			.write(table(&[("nina", 2)]))
			.unwrap();
		assert_eq!(after, before + 1);
	}

	/// **The peer orders a carried watermark by its counter**, and by
	/// nothing else: the copy it holds is what an older pen handed out
	/// (under the old field name, mtime-valued), and the pen's next
	/// register — one above, in the same second or after a step-back —
	/// absorbs. The same copy again, or a stale one, does not.
	#[test]
	fn a_carried_watermark_is_ordered_by_its_counter_not_its_second() {
		let dir = scratch("ordered");
		let (carry, revoked) = (dir.join("revoked.carry.json"), dir.join("revoked.json"));
		let pen = key(1);
		let held = 1_700_000_000u64; // the old scheme's last handout: an mtime
		let old =
			serde_json::to_string(&SignedWatermark::sign(&pen, table(&[("nina", 10)]), held))
				.unwrap()
				.replace("\"counter\"", "\"secs\"");
		fs::write(&carry, old).unwrap();
		fs::write(
			&revoked,
			serde_json::to_string(&Revoked {
				counter: held,
				table: table(&[("nina", 10)]),
			})
			.unwrap(),
		)
		.unwrap();

		// The pen re-signed within the same second it last did: one register up.
		let next = SignedWatermark::sign(&pen, table(&[("nina", 10), ("olu", 11)]), held + 1);
		let moved = absorb_verified(&next, &carry, &revoked);
		assert_eq!(moved, BTreeSet::from(["olu".to_string()]));
		let file = Revoked::read(&revoked).unwrap();
		assert_eq!(file.table, table(&[("nina", 10), ("olu", 11)]));
		assert_eq!(file.counter, held + 1, "the file's counter took the max");
		let kept: SignedWatermark =
			serde_json::from_slice(&fs::read(&carry).unwrap()).unwrap();
		assert_eq!(kept, next, "kept verbatim for the next pocket");

		// A replay is free, and a stale copy is nothing.
		assert!(absorb_verified(&next, &carry, &revoked).is_empty());
		let stale = SignedWatermark::sign(&pen, table(&[("nina", 10), ("ada", 99)]), held);
		assert!(absorb_verified(&stale, &carry, &revoked).is_empty());
		assert_eq!(Revoked::read(&revoked).unwrap().table.get("ada"), None);
	}

	/// **A copy this box couldn't fold is not a copy it absorbed.** The
	/// file is there and won't read — not this process's to write over —
	/// so nothing folds; the carry must not advance past it, or the same
	/// register delivered again reads as a replay and the marks wait for a
	/// *newer* one that may never come.
	#[test]
	fn a_carried_watermark_the_file_refused_folds_when_the_file_reads_again() {
		let dir = scratch("unreadable_then_fixed");
		let (carry, revoked) = (dir.join("revoked.carry.json"), dir.join("revoked.json"));
		let pen = key(1);
		// Present and not a file: the read fails with anything but "not there".
		fs::create_dir_all(&revoked).unwrap();
		let next = SignedWatermark::sign(&pen, table(&[("olu", 11)]), 5);
		assert!(
			absorb_verified(&next, &carry, &revoked).is_empty(),
			"nothing folds while the file won't read"
		);
		fs::remove_dir(&revoked).unwrap();
		assert_eq!(
			absorb_verified(&next, &carry, &revoked),
			BTreeSet::from(["olu".to_string()]),
			"the same register, delivered again, folds once the file reads"
		);
		assert_eq!(
			Revoked::read(&revoked).unwrap().table,
			table(&[("olu", 11)])
		);
		let kept: SignedWatermark =
			serde_json::from_slice(&fs::read(&carry).unwrap()).unwrap();
		assert_eq!(kept, next, "and only then is it the copy handed on");
	}

	/// The edit is one critical section from read to rename, across
	/// processes: a second writer waits for the first to let go.
	#[test]
	fn two_writers_on_the_revocation_file_take_turns() {
		let dir = scratch("lock");
		let path = dir.join("revoked.json");
		let first = RevokedEdit::open_at(&path).unwrap();
		let (tx, rx) = std::sync::mpsc::channel();
		let second = std::thread::spawn({
			let path = path.clone();
			move || {
				let edit = RevokedEdit::open_at(&path).unwrap();
				tx.send(()).unwrap();
				edit.write(table(&[("olu", 2)])).unwrap()
			}
		});
		assert!(
			rx.recv_timeout(std::time::Duration::from_millis(300))
				.is_err(),
			"the second writer got in while the first held the lock"
		);
		first.write(table(&[("nina", 1)])).unwrap();
		rx.recv_timeout(std::time::Duration::from_secs(5))
			.expect("the second writer gets in once the first lets go");
		assert_eq!(
			second.join().unwrap(),
			2,
			"and continues the counter the first wrote"
		);
	}

	#[test]
	fn the_watermark_payload_is_order_stable() {
		let pen = key(1);
		let a = SignedWatermark::sign(
			&pen,
			BTreeMap::from([("a".to_string(), 1u64), ("b".to_string(), 2u64)]),
			7,
		);
		let b = SignedWatermark::sign(
			&pen,
			BTreeMap::from([("b".to_string(), 2u64), ("a".to_string(), 1u64)]),
			7,
		);
		assert_eq!(a, b, "one table, one signature, however it was built");
	}

	/// The pool half of the exchange, against a real pool: what a box says
	/// it is missing, and what a pocket's delivery does about it.
	///
	/// One test rather than three, because [`crate::init::pool`] is a
	/// process-wide `OnceLock` reading process-wide env — the same reason
	/// `tests/pool_backup.rs` is its own binary. The scratch dir leaks on
	/// purpose when the test fails.
	#[test]
	fn wants_name_the_missing_and_a_pocket_delivery_fills_them() {
		let dir = crate::test_env::TmpDir::new("common_gossip", "pool");
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("POOL_FOLDER", dir.join("pool")) };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("K_FAMILY", dir.join("family.k")) };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("K_NODE", dir.join("node.k")) };
		let pool = crate::init::pool().expect("a fresh pool opens");

		let plain = br#"{"note": "the packing list, all of it"}"#;
		let (head, _) = pool
			.snapshot("north/chunk", plain, &pool::Budget::unlimited())
			.unwrap();
		assert!(wants(pool).is_empty(), "holding everything its heads name");

		// A chunk goes missing — the disk was pulled, the copy never landed.
		let lost = *pool.blobs_of(&head).unwrap().last().unwrap();
		let bytes = pool.store().get(&lost).unwrap();
		pool.store().delete(&lost).unwrap();
		assert_eq!(wants(pool), vec![lost.to_hex()], "the want list says so");

		// A carried blob whose bytes hash elsewhere is nothing…
		let forged = Blob {
			address: lost.to_hex(),
			b64: BASE64_STANDARD.encode(b"not those bytes"),
		};
		assert!(take_blobs(&[forged]).is_empty());
		assert_eq!(wants(pool).len(), 1);

		// …and the real bytes, off any pocket at all, make the box whole.
		let delivery = Blob {
			address: lost.to_hex(),
			b64: BASE64_STANDARD.encode(&bytes),
		};
		assert_eq!(take_blobs(&[delivery]), vec![lost.to_hex()]);
		assert!(wants(pool).is_empty());
		assert_eq!(
			pool.restore_head(&head).unwrap(),
			plain.to_vec(),
			"reassembles byte for byte — the address was the whole verification"
		);
	}
}
