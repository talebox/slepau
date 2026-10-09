//! **The pocket** — freshness, riding whoever drove to town (D5–D7).
//!
//! Entries got their carrier in step 5; this is everything else that is
//! safe to hop through an untrusted pocket, stored on whatever device is
//! moving and handed over wherever it lands:
//!
//! - **registers** (D5): the record, the newest signed head per
//!   dataset, auth's signed revocation watermark. All signed + monotonic +
//!   high-watered, so a stale or malicious carrier can *delay* them, never
//!   rewind them — the verification lives at the receiving node
//!   (`common::gossip`), never here.
//! - **mint-requests and envelopes** (D7): signed asks and sealed
//!   answers. A pocket holds ciphertext it cannot spend.
//! - **payload bytes** (D6): sealed, content-addressed blobs a node said
//!   it was missing. Want-driven, never a firehose — a pocket carries
//!   what a destination asked for, budget-gated, evicted before anything
//!   that matters.
//!
//! ## What this type deliberately does not do
//!
//! It verifies nothing it can't (a phone holds no doc and no pool) and
//! trusts nothing it doesn't have to. Registers are opaque JSON here —
//! carried verbatim, judged at the node by the same `accept` the wire
//! uses. The only reading this does is *hygiene*: two heads for one
//! dataset and it keeps the newer sequence, because a pocket has one
//! slot's worth of attention per name, not because its opinion counts.
//!
//! ## The eviction ladder, structurally
//!
//! The budget applies to payload bytes and to nothing else. Registers are
//! KBs and are never budgeted out ("truth always rides"); requests,
//! envelopes and receipts expire by their own windows; and this type
//! simply holds no handle to the journal, so "never evict somebody's
//! unacked write" is not a rule here — it is an absence.

use std::{collections::BTreeMap, fs, io, path::PathBuf};

use base64::prelude::{BASE64_STANDARD, Engine};
use log::warn;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::envelope::{Envelope, MintRequest};

/// How many heads one bundle may carry — a family's datasets plus its
/// release channels, with room to spare.
pub const HEADS_MAX: usize = 64;
/// How many requests or envelopes ride one bundle, each.
pub const CARRY_MAX: usize = 64;
/// How many receipt ids ride one bundle.
pub const RECEIPTS_MAX: usize = 256;
/// How many blob addresses one want list names.
pub const WANTS_MAX: usize = 256;
/// Payload bytes per exchange — what one leg may put on a socket.
pub const BLOB_CARRY_MAX: u64 = 8 * 1024 * 1024;
/// The pocket's payload budget when nobody chose one.
pub const BUDGET_DEFAULT: u64 = 64 * 1024 * 1024;
/// How long a receipt is remembered: as long as the longest envelope
/// window it could be clearing, plus slack for a slow pocket.
pub const RECEIPT_KEEP_SECS: u64 = 2 * crate::envelope::WINDOW_MAX_SECS;
/// How long an undelivered payload blob rides before it stops being
/// worth its bytes. Losing one costs a want re-listed, never data.
pub const BLOB_KEEP_SECS: u64 = 7 * 24 * 3600;

/// One carried payload blob: sealed ciphertext, named by its content
/// address — which is why delivery needs no trust in the pocket: the
/// receiver hashes what arrived and either it *is* that address or it is
/// nothing.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Blob {
	pub address: String,
	pub b64: String,
}

/// **Everything one exchange moves**, both directions, one shape.
///
/// A phone hands one of these to a node and gets one back; two nodes do
/// the same over the union HTTP hop. Every field is bounded, every field
/// defaults, and an empty bundle is a legal, meaningless exchange.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Bundle {
	/// The answering node's name in the doc — how a pocket learns whose
	/// wants it is shopping for. Empty from a phone.
	pub node: String,
	/// A `SignedDoc`, opaque to the pocket.
	pub doc: Option<Value>,
	/// `SignedHead`s, opaque to the pocket, newest per dataset.
	pub heads: Vec<Value>,
	/// A `SignedWatermark` (`common::gossip`), opaque to the pocket.
	pub watermark: Option<Value>,
	pub requests: Vec<MintRequest>,
	pub envelopes: Vec<Envelope>,
	/// Envelope ids their recipients have opened — what lets every carrier
	/// drop its copy.
	pub received: Vec<String>,
	/// Blob addresses the *sender* is missing — the want list that keeps
	/// payload carry demand-driven.
	pub wants: Vec<String>,
	/// Blob addresses the sender is carrying and could hand over if asked.
	pub carrying: Vec<String>,
	/// Payload bytes themselves: what the receiver's want list asked for.
	pub blobs: Vec<Blob>,
	/// Blob addresses the receiver took (or already had) — the sender may
	/// stop carrying them.
	pub taken: Vec<String>,
}

impl Bundle {
	/// Anything in it at all? An empty bundle is not worth a log line.
	pub fn is_empty(&self) -> bool { *self == Self::default() }
}

// ── reading registers without believing them ───────────────────────────

/// The dataset a signed head names, read off the JSON. Hygiene, not
/// verification — see the module docs.
pub fn head_dataset(signed: &Value) -> Option<&str> {
	signed.get("head")?.get("dataset")?.as_str()
}

/// The sequence a signed head carries.
pub fn head_seq(signed: &Value) -> Option<u64> {
	signed.get("head")?.get("seq")?.as_u64()
}

/// The `(user, op)` pairs a signed head says its pen applied — what a
/// journal clears against ([`crate::journal::Journal::landed`]).
///
/// The head's `applied` is pool's `{"ops": …, "marks": …}`; the marks
/// ride beside that window and are none of a journal's business.
pub fn head_applied(signed: &Value) -> Vec<(String, String)> {
	let Some(ops) = signed
		.get("head")
		.and_then(|h| h.get("applied"))
		.and_then(|a| a.get("ops"))
	else {
		return Vec::new();
	};
	serde_json::from_value::<BTreeMap<String, Vec<String>>>(ops.clone())
		.map(|table| {
			table
				.into_iter()
				.flat_map(|(user, ops)| ops.into_iter().map(move |op| (user.clone(), op)))
				.collect()
		})
		.unwrap_or_default()
}

/// The doc epoch a signed doc claims — read from the TOML body inside the
/// envelope, the same walk `client::record`'s epoch reader does, never a
/// `doc_epoch` field no writer emits. `None` when the body carries no
/// epoch: an unreadable register is not an epoch-0 one.
pub fn doc_epoch(signed: &Value) -> Option<u64> {
	crate::record::body_epoch(signed.get("doc")?.as_str()?).ok()
}

/// The register's counter a signed watermark claims — `SignedWatermark`'s
/// `counter`, moved by the pen and never by the clock. `None` when absent,
/// and never a `secs`.
pub fn watermark_counter(signed: &Value) -> Option<u64> {
	signed.get("counter")?.as_u64()
}

// ── the pocket itself ──────────────────────────────────────────────────

/// What the pocket keeps between trips: one JSON file, plus a `blobs/`
/// directory of payload bytes beside it.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct State {
	doc: Option<Value>,
	/// dataset → newest signed head seen.
	heads: BTreeMap<String, Value>,
	watermark: Option<Value>,
	requests: BTreeMap<String, MintRequest>,
	envelopes: BTreeMap<String, Envelope>,
	/// envelope id → when the receipt was heard, for expiry.
	received: BTreeMap<String, u64>,
	/// node name → what it said it was missing, last time we spoke.
	wants: BTreeMap<String, Vec<String>>,
	/// address → which node wanted it, and when it was picked up.
	blobs: BTreeMap<String, BlobMeta>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct BlobMeta {
	for_node: String,
	len: u64,
	at: u64,
}

const STATE_FILE: &str = "pocket.json";
const BLOB_DIR: &str = "blobs";

pub struct Pocket {
	dir: PathBuf,
	state: State,
	/// Payload budget, bytes. Registers and the small stuff are exempt.
	budget: u64,
}

impl Pocket {
	/// Opens (or starts) the pocket at `dir`. A state file that won't parse
	/// is started over, loudly — everything in a pocket is somebody else's
	/// redundancy, so losing it costs staleness, never data.
	pub fn open(dir: impl Into<PathBuf>) -> io::Result<Self> {
		let dir = dir.into();
		fs::create_dir_all(dir.join(BLOB_DIR))?;
		let state = match fs::read(dir.join(STATE_FILE)) {
			Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|err| {
				warn!(
					"The pocket at '{}' won't parse ({err}); starting it over.",
					dir.display()
				);
				State::default()
			}),
			Err(_) => State::default(),
		};
		Ok(Self {
			dir,
			state,
			budget: BUDGET_DEFAULT,
		})
	}

	/// The payload budget, in bytes. The one knob a human sets.
	pub fn with_budget(mut self, bytes: u64) -> Self {
		self.budget = bytes;
		self
	}

	// ── what rides out ───────────────────────────────────────────────────

	/// **Everything this pocket has to say**, bounded — the first leg of an
	/// exchange. Payload bytes don't ride here (they are the second leg,
	/// [`Self::blobs_for`]); their addresses do, so the other end can ask.
	pub fn handout(&self, now: u64) -> Bundle {
		Bundle {
			node: String::new(),
			doc: self.state.doc.clone(),
			heads: self.state.heads.values().take(HEADS_MAX).cloned().collect(),
			watermark: self.state.watermark.clone(),
			requests: self
				.state
				.requests
				.values()
				.filter(|r| r.fresh_at(now))
				.take(CARRY_MAX)
				.cloned()
				.collect(),
			envelopes: self
				.state
				.envelopes
				.values()
				.filter(|e| !e.expired(now))
				.take(CARRY_MAX)
				.cloned()
				.collect(),
			received: self
				.state
				.received
				.keys()
				.take(RECEIPTS_MAX)
				.cloned()
				.collect(),
			wants: self.shopping().into_iter().take(WANTS_MAX).collect(),
			carrying: self.state.blobs.keys().cloned().collect(),
			blobs: Vec::new(),
			taken: Vec::new(),
		}
	}

	/// Every address some node said it was missing and this pocket isn't
	/// already carrying — the shopping list it runs against better-stocked
	/// boxes.
	fn shopping(&self) -> Vec<String> {
		let mut out: Vec<String> = self
			.state
			.wants
			.values()
			.flatten()
			.filter(|addr| !self.state.blobs.contains_key(*addr))
			.cloned()
			.collect();
		out.sort();
		out.dedup();
		out
	}

	/// **The payload bytes `wants` asked for**, of what this pocket carries,
	/// up to `limit` bytes — the second leg, sender side.
	pub fn blobs_for(&self, wants: &[String], limit: u64) -> Vec<Blob> {
		let mut out = Vec::new();
		let mut spent = 0u64;
		for address in wants {
			let Some(meta) = self.state.blobs.get(address) else {
				continue;
			};
			if spent + meta.len > limit {
				break;
			}
			let Ok(bytes) = fs::read(self.blob_path(address)) else {
				continue;
			};
			spent += bytes.len() as u64;
			out.push(Blob {
				address: address.clone(),
				b64: BASE64_STANDARD.encode(bytes),
			});
		}
		out
	}

	// ── what rides in ────────────────────────────────────────────────────

	/// **Takes what a node handed back.** Newest register wins per name;
	/// requests and envelopes merge by id; receipts clear both sides;
	/// payload bytes land under the budget, oldest evicted first.
	pub fn absorb(&mut self, bundle: &Bundle, now: u64) -> io::Result<()> {
		// Registers: keep the newer, by each register's own counter. A
		// pocket that kept the older would still be safe — the node's
		// high-water refuses rewinds — it would just be wasting its one slot.
		if let Some(doc) = &bundle.doc {
			let newer = match (doc_epoch(doc), self.state.doc.as_ref().and_then(doc_epoch)) {
				(Some(incoming), Some(held)) => incoming > held,
				(Some(_), None) => true,
				// A body whose epoch can't be read is refused, never
				// treated as epoch 0 and let in by a tie.
				(None, _) => false,
			};
			if newer {
				self.state.doc = Some(doc.clone());
			}
		}
		for head in &bundle.heads {
			let Some(dataset) = head_dataset(head) else {
				continue;
			};
			let held = self
				.state
				.heads
				.get(dataset)
				.and_then(head_seq)
				.unwrap_or(0);
			if head_seq(head).unwrap_or(0) > held {
				self.state.heads.insert(dataset.to_owned(), head.clone());
			}
		}
		if let Some(watermark) = &bundle.watermark {
			let newer = match (
				watermark_counter(watermark),
				self.state.watermark.as_ref().and_then(watermark_counter),
			) {
				(Some(incoming), Some(held)) => incoming > held,
				(Some(_), None) => true,
				// A watermark the reader can't order is not a zero.
				(None, _) => false,
			};
			if newer {
				self.state.watermark = Some(watermark.clone());
			}
		}
		// Receipts first, so an envelope and its receipt arriving together
		// cost no carry at all.
		for id in &bundle.received {
			self.state.received.entry(id.clone()).or_insert(now);
		}
		for request in bundle.requests.iter().take(CARRY_MAX) {
			// A pocket checks what it can: a request that doesn't prove
			// itself, or is already answered or stale, is dead weight.
			if request.verified()
				&& request.fresh_at(now)
				&& !self.state.received.contains_key(&request.id)
			{
				self
					.state
					.requests
					.entry(request.id.clone())
					.or_insert(request.clone());
			}
		}
		for envelope in bundle.envelopes.iter().take(CARRY_MAX) {
			if !envelope.expired(now) && !self.state.received.contains_key(&envelope.id) {
				self
					.state
					.envelopes
					.entry(envelope.id.clone())
					.or_insert(envelope.clone());
			}
		}
		// The answerer's own wants replace what we remembered of it: a want
		// satisfied since we last visited must stop being shopped for.
		if !bundle.node.is_empty() {
			self
				.state
				.wants
				.insert(bundle.node.clone(), bundle.wants.clone());
		}
		for taken in &bundle.taken {
			self.drop_blob(taken);
		}
		for blob in &bundle.blobs {
			self.take_blob(blob, now)?;
		}
		self.sweep(now);
		self.save()
	}

	/// One payload blob in, tagged with whoever wanted it, budget enforced.
	fn take_blob(&mut self, blob: &Blob, now: u64) -> io::Result<()> {
		if !safe_address(&blob.address) || self.state.blobs.contains_key(&blob.address) {
			return Ok(());
		}
		let Ok(bytes) = BASE64_STANDARD.decode(&blob.b64) else {
			return Ok(());
		};
		let len = bytes.len() as u64;
		if len > self.budget {
			return Ok(());
		}
		// Evict oldest payloads until this one fits. Only payloads: the
		// ladder's lower rungs are the only thing this loop can see.
		while self.blob_bytes() + len > self.budget {
			let Some(oldest) = self
				.state
				.blobs
				.iter()
				.min_by_key(|(_, meta)| meta.at)
				.map(|(addr, _)| addr.clone())
			else {
				break;
			};
			self.drop_blob(&oldest);
		}
		let for_node = self
			.state
			.wants
			.iter()
			.find(|(_, wants)| wants.contains(&blob.address))
			.map(|(node, _)| node.clone())
			.unwrap_or_default();
		fs::write(self.blob_path(&blob.address), &bytes)?;
		self.state.blobs.insert(blob.address.clone(), BlobMeta {
			for_node,
			len,
			at: now,
		});
		Ok(())
	}

	// ── receipts, on the one device that can issue them ─────────────────

	/// **Opens everything addressed to this device**: returns
	/// `(id, kind, plaintext)` per envelope opened, marks each received —
	/// so the receipt rides the next handout and every carrier drops its
	/// copy — and persists.
	pub fn open_mine(
		&mut self,
		key: &crate::secret::DeviceKey,
		now: u64,
	) -> Vec<(String, String, Vec<u8>)> {
		let mut opened = Vec::new();
		let mine: Vec<Envelope> = self
			.state
			.envelopes
			.values()
			.filter(|e| e.to == key.public() && !e.expired(now))
			.cloned()
			.collect();
		for envelope in mine {
			let Some(plain) = envelope.unseal(key) else {
				// Addressed to us and unopenable: broken in transit or forged.
				// Either way it is never going to get better.
				warn!(
					"An envelope addressed to this device ({}) won't open; dropping it.",
					envelope.id
				);
				self.state.envelopes.remove(&envelope.id);
				continue;
			};
			self.state.received.insert(envelope.id.clone(), now);
			self.state.envelopes.remove(&envelope.id);
			self.state.requests.remove(&envelope.id);
			opened.push((envelope.id, envelope.kind, plain));
		}
		if !opened.is_empty() {
			self.save().ok();
		}
		opened
	}

	/// Queues this device's own mint-request. Idempotent per id; a fresh
	/// request for the same thing replaces nothing — the old one expires by
	/// its own window.
	pub fn ask(&mut self, request: MintRequest) -> io::Result<()> {
		self.state.requests.insert(request.id.clone(), request);
		self.save()
	}

	/// Is a fresh, unanswered request for this device already riding?
	pub fn asking(&self, device: &str, now: u64) -> bool {
		self
			.state
			.requests
			.values()
			.any(|r| r.device == device && r.fresh_at(now))
	}

	// ── bookkeeping ──────────────────────────────────────────────────────

	/// Drops everything past its window. Receipts age out too — they only
	/// matter while copies of their envelope could still be circulating,
	/// and those expire first.
	pub fn sweep(&mut self, now: u64) {
		let received = &self.state.received;
		self
			.state
			.requests
			.retain(|id, r| r.fresh_at(now) && !received.contains_key(id));
		self
			.state
			.envelopes
			.retain(|id, e| !e.expired(now) && !received.contains_key(id));
		self
			.state
			.received
			.retain(|_, heard| now.saturating_sub(*heard) < RECEIPT_KEEP_SECS);
		let stale: Vec<String> = self
			.state
			.blobs
			.iter()
			.filter(|(_, meta)| now.saturating_sub(meta.at) > BLOB_KEEP_SECS)
			.map(|(addr, _)| addr.clone())
			.collect();
		for address in stale {
			self.drop_blob(&address);
		}
	}

	/// Payload bytes on disk right now.
	pub fn blob_bytes(&self) -> u64 { self.state.blobs.values().map(|m| m.len).sum() }

	pub fn heads(&self) -> Vec<Value> { self.state.heads.values().cloned().collect() }

	pub fn carrying(&self) -> usize {
		self.state.requests.len() + self.state.envelopes.len() + self.state.blobs.len()
	}

	fn drop_blob(&mut self, address: &str) {
		if self.state.blobs.remove(address).is_some() {
			fs::remove_file(self.blob_path(address)).ok();
		}
	}

	fn blob_path(&self, address: &str) -> PathBuf { self.dir.join(BLOB_DIR).join(address) }

	/// Tmp-then-rename, like every other savefile here.
	fn save(&self) -> io::Result<()> {
		let path = self.dir.join(STATE_FILE);
		let tmp = path.with_extension("tmp");
		fs::write(&tmp, serde_json::to_vec(&self.state)?)?;
		fs::rename(&tmp, &path)
	}
}

/// A content address that is also a safe file name: lowercase hex, the
/// length blake3 makes. Anything else never touches the file system.
fn safe_address(address: &str) -> bool {
	address.len() == 64
		&& address
			.bytes()
			.all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;
	use crate::{secret::DeviceKey, test_env::TmpDir};

	fn tmp(name: &str) -> TmpDir { TmpDir::new("client_pocket", name) }

	fn head(dataset: &str, seq: u64) -> Value {
		json!({"head": {"dataset": dataset, "seq": seq,
		                "applied": {"ops": {"anna": ["kajad"]}}},
		       "node": "aa", "sig": "bb"})
	}

	fn addr(fill: u8) -> String { hex::encode([fill; 32]) }

	/// A `SignedDoc` as the wire carries it — `common::federation::SignedDoc`:
	/// `doc` is the exact TOML body, byte for byte, so the epoch lives in that
	/// text and not in the envelope. The signature isn't checked here; the
	/// pocket only reads registers.
	fn a_doc(epoch: u64) -> Value {
		json!({
			"doc": format!(
				"format = 1\nepoch = {epoch}\nroot = \"ed25519:{root}\"\n",
				root = hex::encode([0x11u8; 32]),
			),
			"root": hex::encode([0x11u8; 32]),
			"sig": hex::encode([0u8; 64]),
		})
	}

	/// A `SignedWatermark` as `common::gossip` serializes it: the register's
	/// monotone `counter`, moved by the pen and never by the clock.
	fn a_watermark(counter: u64) -> Value {
		json!({
			"table": {"nina": 1_700_000_000u64},
			"counter": counter,
			"node": hex::encode([0x22u8; 32]),
			"sig": hex::encode([0u8; 64]),
		})
	}

	#[test]
	fn newer_registers_replace_and_older_ones_bounce() {
		let dir = tmp("registers");
		let mut pocket = Pocket::open(dir.join("pocket")).unwrap();
		pocket
			.absorb(
				&Bundle {
					doc: Some(a_doc(3)),
					heads: vec![head("north/chunk", 5)],
					watermark: Some(a_watermark(100)),
					..Default::default()
				},
				1000,
			)
			.unwrap();
		pocket
			.absorb(
				&Bundle {
					doc: Some(a_doc(2)),
					heads: vec![head("north/chunk", 4), head("south/media", 9)],
					watermark: Some(a_watermark(50)),
					..Default::default()
				},
				1000,
			)
			.unwrap();
		let out = pocket.handout(1000);
		assert_eq!(doc_epoch(out.doc.as_ref().unwrap()), Some(3));
		assert_eq!(out.heads.len(), 2);
		assert_eq!(
			out.heads.iter().find_map(|h| {
				(head_dataset(h) == Some("north/chunk"))
					.then(|| head_seq(h))
					.flatten()
			}),
			Some(5)
		);
		assert_eq!(
			watermark_counter(out.watermark.as_ref().unwrap()),
			Some(100)
		);
		// A body with no epoch, or a watermark with no counter, is not a
		// zero: neither displaces what the pocket already holds.
		pocket
			.absorb(
				&Bundle {
					doc: Some(json!({"doc": "format = 1\n", "root": "aa", "sig": "bb"})),
					watermark: Some(json!({"table": {}, "node": "aa", "sig": "bb"})),
					..Default::default()
				},
				1000,
			)
			.unwrap();
		let out = pocket.handout(1000);
		assert_eq!(doc_epoch(out.doc.as_ref().unwrap()), Some(3));
		assert_eq!(
			watermark_counter(out.watermark.as_ref().unwrap()),
			Some(100)
		);
		// And the pocket survives a pocket change of trousers.
		let again = Pocket::open(pocket.dir.clone()).unwrap();
		assert_eq!(
			doc_epoch(again.handout(1000).doc.as_ref().unwrap()),
			Some(3)
		);
	}

	#[test]
	fn the_applied_set_reads_back_off_a_carried_head() {
		assert_eq!(head_applied(&head("north/chunk", 5)), vec![(
			"anna".to_string(),
			"kajad".to_string()
		)]);
		// Marks ride beside the ops window; the window still reads.
		let marked = json!({"head": {"dataset": "north/chunk", "seq": 5,
		                          "applied": {"ops": {"anna": ["kajad"]},
		                                      "marks": {"anna": 3}}}});
		assert_eq!(head_applied(&marked), vec![(
			"anna".to_string(),
			"kajad".to_string()
		)]);
		assert_eq!(
			head_applied(&json!({"head": {"dataset": "x", "seq": 1}})),
			vec![]
		);
	}

	#[test]
	fn a_receipt_clears_the_envelope_off_every_pocket() {
		let dir = tmp("receipts");
		let mut pocket = Pocket::open(dir.join("pocket")).unwrap();
		let sealed =
			Envelope::seal("kajad", DeviceKey::mint().public(), "token", b"x", 5000).unwrap();
		pocket
			.absorb(
				&Bundle {
					envelopes: vec![sealed.clone()],
					..Default::default()
				},
				1000,
			)
			.unwrap();
		assert_eq!(pocket.handout(1000).envelopes.len(), 1);
		// The receipt arrives from some other pocket: the copy drops, and the
		// receipt itself rides on.
		pocket
			.absorb(
				&Bundle {
					received: vec!["kajad".into()],
					..Default::default()
				},
				1001,
			)
			.unwrap();
		let out = pocket.handout(1001);
		assert_eq!(out.envelopes.len(), 0);
		assert_eq!(out.received, vec!["kajad".to_string()]);
		// And re-absorbing the envelope beside its receipt carries nothing.
		pocket
			.absorb(
				&Bundle {
					envelopes: vec![sealed],
					..Default::default()
				},
				1002,
			)
			.unwrap();
		assert_eq!(pocket.handout(1002).envelopes.len(), 0);
	}

	#[test]
	fn opening_mine_issues_the_receipt() {
		let dir = tmp("mine");
		let key = DeviceKey::mint();
		let mut pocket = Pocket::open(dir.join("pocket")).unwrap();
		let mine = Envelope::seal("kajad", key.public(), "token", b"fresh", 5000).unwrap();
		let theirs =
			Envelope::seal("lomab", DeviceKey::mint().public(), "token", b"na", 5000).unwrap();
		pocket
			.absorb(
				&Bundle {
					envelopes: vec![mine, theirs],
					..Default::default()
				},
				1000,
			)
			.unwrap();
		let opened = pocket.open_mine(&key, 1000);
		assert_eq!(opened, vec![(
			"kajad".into(),
			"token".into(),
			b"fresh".to_vec()
		)]);
		let out = pocket.handout(1000);
		// Somebody else's still rides; ours became a receipt.
		assert_eq!(out.envelopes.len(), 1);
		assert_eq!(out.received, vec!["kajad".to_string()]);
		// Opening twice hands the app nothing twice.
		assert_eq!(pocket.open_mine(&key, 1000), vec![]);
	}

	#[test]
	fn requests_ride_only_while_they_prove_themselves_and_stay_fresh() {
		let dir = tmp("requests");
		let key = DeviceKey::mint();
		let mut pocket = Pocket::open(dir.join("pocket")).unwrap();
		let good = MintRequest::new("anna", "tale.box", &key, 1000, 3600);
		let mut forged = good.clone();
		forged.user = "john".into();
		pocket
			.absorb(
				&Bundle {
					requests: vec![good.clone(), forged],
					..Default::default()
				},
				1000,
			)
			.unwrap();
		assert_eq!(pocket.handout(1000).requests, vec![good]);
		// Nine days later: the window closed, the pocket is empty.
		pocket.sweep(1_000_000);
		assert_eq!(pocket.handout(1_000_000).requests, vec![]);
	}

	#[test]
	fn payloads_are_want_driven_budgeted_and_evicted_first() {
		let dir = tmp("blobs");
		let mut pocket = Pocket::open(dir.join("pocket")).unwrap().with_budget(2048);
		// A node said what it was missing…
		pocket
			.absorb(
				&Bundle {
					node: "pi".into(),
					wants: vec![addr(1), addr(2), addr(3)],
					..Default::default()
				},
				1000,
			)
			.unwrap();
		assert_eq!(pocket.handout(1000).wants, vec![addr(1), addr(2), addr(3)]);
		// …and a better-stocked box answers the shopping list.
		let blob = |fill: u8, len: usize| Blob {
			address: addr(fill),
			b64: BASE64_STANDARD.encode(vec![fill; len]),
		};
		pocket
			.absorb(
				&Bundle {
					node: "home".into(),
					blobs: vec![blob(1, 1024), blob(2, 1024)],
					..Default::default()
				},
				1001,
			)
			.unwrap();
		assert_eq!(pocket.blob_bytes(), 2048);
		// Carried bytes stop being shopped for.
		assert_eq!(pocket.handout(1001).wants, vec![addr(3)]);
		// Over budget: the oldest payload leaves, nothing else can.
		pocket
			.absorb(
				&Bundle {
					blobs: vec![blob(3, 1024)],
					..Default::default()
				},
				1002,
			)
			.unwrap();
		assert_eq!(pocket.blob_bytes(), 2048);
		let carrying = pocket.handout(1002).carrying;
		assert!(!carrying.contains(&addr(1)), "oldest evicted");
		assert!(carrying.contains(&addr(3)));
		// Delivery: the wanting box takes them, the pocket stops carrying.
		let for_pi = pocket.blobs_for(&[addr(2), addr(3)], BLOB_CARRY_MAX);
		assert_eq!(for_pi.len(), 2);
		pocket
			.absorb(
				&Bundle {
					node: "pi".into(),
					taken: vec![addr(2), addr(3)],
					..Default::default()
				},
				1003,
			)
			.unwrap();
		assert_eq!(pocket.blob_bytes(), 0);
	}

	#[test]
	fn the_blob_leg_respects_its_byte_limit() {
		let dir = tmp("blob_limit");
		let mut pocket = Pocket::open(dir.join("pocket")).unwrap();
		pocket
			.absorb(
				&Bundle {
					blobs: (1..=3u8)
						.map(|fill| Blob {
							address: addr(fill),
							b64: BASE64_STANDARD.encode(vec![fill; 600]),
						})
						.collect(),
					..Default::default()
				},
				1000,
			)
			.unwrap();
		let wants: Vec<String> = (1..=3u8).map(addr).collect();
		assert_eq!(pocket.blobs_for(&wants, 1300).len(), 2);
	}

	#[test]
	fn an_unsafe_address_never_touches_the_disk() {
		let dir = tmp("unsafe");
		let mut pocket = Pocket::open(dir.join("pocket")).unwrap();
		pocket
			.absorb(
				&Bundle {
					blobs: vec![Blob {
						address: "../../../etc/passwd".into(),
						b64: BASE64_STANDARD.encode(b"nope"),
					}],
					..Default::default()
				},
				1000,
			)
			.unwrap();
		assert_eq!(pocket.blob_bytes(), 0);
	}
}
