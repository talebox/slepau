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
	path::Path,
	sync::{Mutex, OnceLock},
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

use crate::{conf::Conf, federation::SignedDoc, node::Plane, utils::get_secs};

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
	/// When the pen published this table — the register's counter. The
	/// file's mtime at signing, so an unchanged table re-signs identically
	/// often and never churns a carrier's slot.
	pub secs: u64,
	/// The signing node key, hex.
	pub node: String,
	pub sig: String,
}

impl SignedWatermark {
	/// `talebox-watermark-v1 ‖ secs ‖ (user ‖ mark)*` — the table in its
	/// BTreeMap order, so both ends serialize the same bytes.
	pub fn signing_payload(&self) -> Vec<u8> {
		let mut out = Vec::with_capacity(WATERMARK_DOMAIN.len() + 16 * self.table.len());
		out.extend_from_slice(WATERMARK_DOMAIN);
		out.extend_from_slice(&self.secs.to_le_bytes());
		for (user, mark) in &self.table {
			out.extend_from_slice(&(user.len() as u32).to_le_bytes());
			out.extend_from_slice(user.as_bytes());
			out.extend_from_slice(&mark.to_le_bytes());
		}
		out
	}

	/// Signs `table` as of `secs` with this box's node key.
	pub fn sign(key: &SigningKey, table: BTreeMap<String, u64>, secs: u64) -> Self {
		let mut signed = Self {
			table,
			secs,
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
/// is the pen (stamped with the file's mtime, so an unchanged table hands
/// out identical bytes), and the last verified copy verbatim everywhere
/// else.
pub fn watermark_handout() -> Option<SignedWatermark> {
	if i_hold_auth_pen() {
		let key = node_key()?;
		let path = Path::new(REVOKED_PATH.as_str());
		let table: BTreeMap<String, u64> = fs::read(path)
			.ok()
			.and_then(|bytes| serde_json::from_slice(&bytes).ok())
			.unwrap_or_default();
		if table.is_empty() {
			return None;
		}
		let secs = fs::metadata(path)
			.and_then(|m| m.modified())
			.ok()
			.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
			.map(|d| d.as_secs())
			.unwrap_or_else(get_secs);
		return Some(SignedWatermark::sign(key, table, secs));
	}
	serde_json::from_slice(&fs::read(REVOKED_CARRY_PATH.as_str()).ok()?).ok()
}

/// **A watermark off an edge.** Verified against auth's pen, kept verbatim
/// for onward carry if newer, and max-merged into the `revoked.json` every
/// slepau on this box reads. Returns whether anything advanced.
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
	let held: SignedWatermark = fs::read(REVOKED_CARRY_PATH.as_str())
		.ok()
		.and_then(|bytes| serde_json::from_slice(&bytes).ok())
		.unwrap_or_default();
	if signed.secs <= held.secs {
		return false;
	}
	// Keep the envelope verbatim (what we hand the next pocket)…
	if let Ok(text) = serde_json::to_string(signed) {
		write_atomic(Path::new(REVOKED_CARRY_PATH.as_str()), text.as_bytes());
	}
	// …and merge the table, max-wise, into the file `authenticate` reads.
	// Max-merge is what makes a replay free and a rewind unrepresentable.
	let path = Path::new(REVOKED_PATH.as_str());
	let mut table: BTreeMap<String, u64> = fs::read(path)
		.ok()
		.and_then(|bytes| serde_json::from_slice(&bytes).ok())
		.unwrap_or_default();
	let mut moved: std::collections::HashSet<String> = Default::default();
	for (user, mark) in &signed.table {
		let held = table.entry(user.clone()).or_insert(0);
		if *mark > *held {
			*held = *mark;
			moved.insert(user.clone());
		}
	}
	if !moved.is_empty() {
		if let Ok(text) = serde_json::to_string(&table) {
			write_atomic(path, text.as_bytes());
		}
		info!(
			"[gossip] The revocation watermark advanced to {} off a carried copy; \
			 {} member(s) moved on it.",
			signed.secs,
			moved.len()
		);
		// A freshly-revoked member's sockets close now, on this box, rather
		// than on the next validity check — and only theirs.
		crate::node::close_sessions(moved);
		return true;
	}
	false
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
		later.secs = 43;
		assert!(!later.verified_by(&pen.verifying_key().to_bytes()));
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
