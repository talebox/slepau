//! The write journal: every write lands here first, always. Online is
//! just a journal that drains instantly.
//!
//! Append-only file, one JSON record per line, fsync'd after **every**
//! append — real files, real fsync, so the browser-storage eviction
//! problem never gets to exist.
//!
//! Record kinds: a full [`Entry`] (`Put`), a tombstone (`Ack`, carrying
//! the op + [`Outcome`]), and the two the awaiting-durable tail needs
//! (`Durable`, `Sealed`). Replay is "last `Put` per op wins, an `Ack`
//! removes that op", which is what makes a coalescing push just another
//! `Put` under the same op id.
//!
//! # The awaiting-durable tail
//!
//! An owner's `Ok` outcome can carry a **sequence**: the snapshot the
//! write will be sealed under (`common::init::backup::pending_seq`).
//! When it does, the entry doesn't vanish at ack — it moves to the tail
//! and leaves when [`Journal::sealed`] is told the node reached that
//! sequence. An outcome with no sequence clears at once, exactly as it
//! always did: a node that doesn't seal has nothing to wait for.
//!
//! None of this changes the UX. [`Journal::pending_count`] and
//! [`Journal::pending_resources`] count the *queue* only, so the grey
//! check still fills at ack; the tail is the honesty behind it.
//!
//! Re-draining the tail after a crash is harmless by construction: the
//! ops go back over the wire, chunk's op-id dedupe answers `duplicate`
//! with the sequence it recorded the first time, and the tail clears when
//! that sequence seals. [`Journal::next_redrain`] hands out only the
//! entries this process read off disk, so a live reconnect doesn't
//! re-send what it already knows about.

use std::{
	collections::HashSet,
	fs::{self, File, OpenOptions},
	io::{self, BufRead, BufReader, Write},
	path::{Path, PathBuf},
	sync::Arc,
	time::{SystemTime, UNIX_EPOCH},
};

use log::{debug, warn};
use serde::{Deserialize, Serialize};

use crate::{
	proto::mint_op,
	secret::{self, DeviceKey},
};

/// Dead records have to outnumber the live ones *and* pass this before we
/// rewrite the file. "More than a handful": small enough that a phone's
/// journal never carries much garbage, big enough that a drain of a few
/// writes doesn't rewrite anything.
const COMPACT_MIN_DEAD: usize = 8;

/// How many acked ops may sit in the awaiting-durable tail.
///
/// The tail drains on every seal (seconds, on a node that pools), so this
/// is a bound on pathology, not on normal life: a client writing hard
/// against a node whose seal loop has died. Dropping the oldest costs
/// nothing anybody can see — the write itself landed and was acked; all
/// that is lost is our wait for the confirmation it was sealed.
const AWAITING_MAX: usize = 256;

/// What an entry signature covers, prefixed to the fields so these bytes
/// can never verify as a head, a doc, a release, a blob or a wire
/// handshake. Same shape as every other signature in the tree
/// (`pool::head::Head::signing_payload`): domain string, then each field
/// length-prefixed so no two different entries can produce the same bytes
/// by concatenation.
pub const ENTRY_DOMAIN: &[u8] = b"talebox-entry-v1";

/// One queued write.
///
/// Immutable, op-id'd, and — once a device has a key — **self-verifying**:
/// the entry says which device wrote it and proves it, so it no longer
/// needs the socket it arrived on to vouch for it. That is the whole
/// point: a fact anyone may carry (`docs/talebox_implementation.md`, D1).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Entry {
	/// Client-minted op id (see `proto::mint_op`)
	pub op: String,
	/// e.g. "chunks/babab_dabab/value"
	pub resource: String,
	pub value: String,
	/// The `value_hash` this write was made against; `None` = a create
	pub base: Option<String>,
	/// Unix seconds
	pub queued_at: u64,

	/// The public half of the [`DeviceKey`] that signed this, hex.
	///
	/// Absent on everything queued before this device had a key, and on
	/// every replayed entry whose value has since been folded — a signature
	/// covers a value, so a coalesced run is not the thing that was signed.
	/// Defaulted and skipped, so a journal written by either build reads in
	/// the other.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub device: Option<String>,
	/// The signature over [`Entry::signing_payload`], hex.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub sig: Option<String>,
}

impl Entry {
	/// `talebox-entry-v1 ‖ device ‖ op ‖ resource ‖ value ‖ base ‖ queued_at`,
	/// each string length-prefixed.
	///
	/// The device is *in* the payload, so a signature can't be lifted onto
	/// another device's name; `base` carries a presence byte, because "a
	/// create" and "an edit against the empty version" are different writes.
	pub fn signing_payload(&self, device: &str) -> Vec<u8> {
		let mut out = Vec::with_capacity(
			ENTRY_DOMAIN.len() + 64 + self.resource.len() + self.value.len(),
		);
		out.extend_from_slice(ENTRY_DOMAIN);
		let mut push = |v: &str| {
			out.extend_from_slice(&(v.len() as u32).to_le_bytes());
			out.extend_from_slice(v.as_bytes());
		};
		push(device);
		push(&self.op);
		push(&self.resource);
		push(&self.value);
		match &self.base {
			Some(base) => {
				out.push(1);
				out.extend_from_slice(&(base.len() as u32).to_le_bytes());
				out.extend_from_slice(base.as_bytes());
			},
			None => out.push(0),
		}
		out.extend_from_slice(&self.queued_at.to_le_bytes());
		out
	}

	/// Signs this entry as `key`'s device, replacing whatever was there.
	pub fn sign(&mut self, key: &DeviceKey) {
		let sig = key.sign(&self.signing_payload(key.public()));
		self.device = Some(key.public().to_owned());
		self.sig = Some(sig);
	}

	/// Drops the signature: what a caller does when it changes the value
	/// under someone else's name (a stage folding a run, a replay rewriting
	/// a resource). An entry with a signature that doesn't cover it would be
	/// worse than an unsigned one.
	pub fn unsign(&mut self) {
		self.device = None;
		self.sig = None;
	}

	/// **The device that wrote this, if the entry proves it.**
	///
	/// The one question a reader of a carried entry asks. Unsigned is
	/// `None`; so is a signature that doesn't verify — there is no third
	/// answer, and no error to log-and-continue past. Who that device
	/// *belongs* to is auth's registry to say, never this crate's.
	pub fn signed_by(&self) -> Option<&str> {
		let (device, sig) = (self.device.as_deref()?, self.sig.as_deref()?);
		secret::verify(device, &self.signing_payload(device), sig).then_some(device)
	}
}

/// What the owner did with a queued write. Every variant is the write
/// *landing* — a conflict copy is the write landing, as a copy.
///
/// What decides how long the entry stays is the **sequence** beside it,
/// not the variant (see [`Journal::ack`]): chapter 2 upgrades the meaning
/// of that sequence from "sealed locally" to "K replicas hold it" and
/// nothing here moves.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
	Applied,
	Created,
	Conflict,
	Duplicate,
	/// Client-side only, never sent by an owner: the entry left the queue
	/// without landing under *this* op, because the client re-minted a
	/// taken id and re-queued the write under a fresh one.
	Dropped,
}

/// A line of the journal file.
#[derive(Serialize, Deserialize, Clone, Debug)]
enum Record {
	/// A queued write; supersedes any earlier `Put` with the same op
	Put(Entry),
	/// The owner spoke and had nothing durable to promise, so the op
	/// leaves for good — whatever the outcome
	Ack { op: String, outcome: Outcome },
	/// The owner acked under a snapshot sequence: the op leaves the queue
	/// for the awaiting-durable tail. Repeats keep the highest sequence.
	Durable { op: String, seq: u64 },
	/// The node sealed up to here; everything in the tail at or below it
	/// is durable and gone.
	Sealed { seq: u64 },
}

/// One op in the awaiting-durable tail.
struct Waiting {
	/// Kept whole so a restart can re-drain it. Compaction writes one
	/// record per op, and [`AWAITING_MAX`] bounds how many there are.
	entry: Entry,
	/// The highest sequence the owner has acked this op under
	seq: u64,
	/// Read off disk rather than acked in this process's lifetime, so
	/// nobody here has seen the owner say so. Runtime only, like
	/// [`Journal::sent`]: re-draining is a crash-recovery move.
	redrain: bool,
}

/// What an [`Journal::ack`] did with the op — the caller decides what to
/// tell the app from this, and an entry that only moved along the tail is
/// not news.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acked {
	/// Not ours: a duplicate ack, or an op we never queued
	Unknown,
	/// The op left the journal for good
	Cleared,
	/// The op left the queue for the awaiting-durable tail, at this
	/// sequence
	Awaiting(u64),
	/// The op was already in the tail (a re-drain being answered); its
	/// sequence is now this
	StillAwaiting(u64),
}

impl Acked {
	/// Whether this ack is the one the app should hear about: the op left
	/// the queue, so a grey check somewhere just filled.
	pub fn left_the_queue(&self) -> bool {
		matches!(self, Self::Cleared | Self::Awaiting(_))
	}
}

pub struct Journal {
	path: PathBuf,
	/// This device's identity, when it has one. Every write *this* journal
	/// mints is signed with it; nothing it merely holds for somebody else
	/// ever is.
	device: Option<Arc<DeviceKey>>,
	/// Open in append mode for the life of the journal
	file: File,
	/// Queue order, oldest first. FIFO across resources.
	entries: Vec<Entry>,
	/// Acked under a sequence, waiting for the node to seal it. Not part
	/// of the queue: nothing here is pending, it all landed.
	awaiting: Vec<Waiting>,
	/// Ops handed to the connection. Runtime only: nothing is in flight
	/// after a restart, so this is deliberately never persisted.
	sent: HashSet<String>,
	/// Records currently in the file; anything beyond what the live set
	/// needs is dead
	records: usize,
}

impl Journal {
	/// Opens (or creates) the journal at `path`, replaying what's there.
	/// A torn final record from a kill -9 is discarded, not fatal.
	pub fn open(path: impl Into<PathBuf>) -> io::Result<Self> {
		let path = path.into();
		if let Some(dir) = path.parent() {
			if !dir.as_os_str().is_empty() {
				fs::create_dir_all(dir)?;
			}
		}
		let (entries, awaiting, records) = replay(&path)?;
		let file = OpenOptions::new().append(true).create(true).open(&path)?;
		let mut journal = Self {
			path,
			device: None,
			file,
			entries,
			awaiting,
			sent: HashSet::new(),
			records,
		};
		debug!(
			"Journal '{}': {} pending, {} awaiting durable, {} records.",
			journal.path.display(),
			journal.entries.len(),
			journal.awaiting.len(),
			journal.records
		);
		journal.maybe_compact()?;
		Ok(journal)
	}

	/// Signs everything this journal queues from here on with this device.
	///
	/// Builder form, for the one line an app writes at startup:
	/// `Journal::open(path)?.signed_by(device)`.
	pub fn signed_by(mut self, device: Arc<DeviceKey>) -> Self {
		self.device = Some(device);
		self
	}

	/// The device this journal signs as, if any (hex public key).
	pub fn device(&self) -> Option<&str> { self.device.as_deref().map(DeviceKey::public) }

	/// Queues a write, coalescing with a pending, not-yet-sent entry for
	/// the same resource. Returns the op id the write will travel under.
	pub fn push(
		&mut self,
		resource: &str,
		value: &str,
		base: Option<&str>,
	) -> io::Result<String> {
		self.push_at(resource, value, base, self.now())
	}

	/// [`Self::push`] with the clock supplied, for callers (and tests)
	/// that need a deterministic `queued_at`.
	pub fn push_at(
		&mut self,
		resource: &str,
		value: &str,
		base: Option<&str>,
		queued_at: u64,
	) -> io::Result<String> {
		// Coalesce into the accumulating entry for this resource, if any.
		// An already-sent entry is untouchable: the server may have
		// recorded that op, and mutating it would break op-id dedupe — so
		// a resource holds at most one in-flight plus one accumulating
		// entry.
		let pending = self
			.entries
			.iter()
			.position(|e| e.resource == resource && !self.sent.contains(&e.op));
		// Cloned out first so the entry below can borrow itself mutably; an
		// `Arc` clone, not a key copy.
		let device = self.device.clone();
		let entry = if let Some(i) = pending {
			let entry = &mut self.entries[i];
			// Net effect wins, but the *oldest* base stays: the version
			// the first of these edits was made against, so a reunion
			// produces at most one conflict copy per resource. A create
			// (`base == None`) stays a create — `base` never appears on an
			// entry that started as one. Op id and queue position are the
			// original's; nobody has seen either yet.
			entry.value = value.into();
			// The signature covers the value, so the fold re-signs: it is this
			// device's own write either way, under the id nobody has seen yet.
			match &device {
				Some(key) => entry.sign(key),
				None => entry.unsign(),
			}
			entry.clone()
		} else {
			let mut entry = Entry {
				op: mint_op(),
				resource: resource.into(),
				value: value.into(),
				base: base.map(Into::into),
				queued_at,
				..Default::default()
			};
			if let Some(key) = &device {
				entry.sign(key);
			}
			self.entries.push(entry.clone());
			entry
		};
		let op = entry.op.clone();
		self.append(Record::Put(entry))?;
		self.maybe_compact()?;
		Ok(op)
	}

	/// Queues a write under an **op id the caller already holds**, folding
	/// it into nothing and minting nothing.
	///
	/// [`Self::push`] mints an id and coalesces into whatever is
	/// accumulating for the resource, which is right for a human typing. A
	/// replay is the other case: [`crate::demote`] hands over ops that
	/// already exist, and the owner's op-id dedupe is the only thing between
	/// a retried reunion and a second conflict copy. Mint a fresh id here
	/// and that dedupe has nothing to match on.
	///
	/// Returns whether the queue now carries the op. `false` means it landed
	/// before and is only waiting to be sealed, so re-queuing it would ask
	/// the owner about a write it has already answered.
	///
	/// An op already queued keeps its resource, base and queue position —
	/// only the value moves, exactly as coalescing does — so running the
	/// same replay twice queues one write, not two. An op already **in
	/// flight** is untouchable for the same reason it is in [`Self::push`]:
	/// the owner may have recorded it under that id already.
	///
	/// It takes a whole [`Entry`] because an entry may carry its author's
	/// signature, and a signature is only worth anything travelling *with*
	/// the fields it covers. This journal never signs here: what a stage or
	/// a returning node replays is somebody else's write, and a box that
	/// signed those as itself would be inventing provenance. What arrives
	/// unsigned, or signed over something else, is stored unsigned — see
	/// [`Self::store`].
	pub fn push_op(&mut self, entry: &Entry) -> io::Result<bool> {
		let op = entry.op.as_str();
		if self.awaiting.iter().any(|w| w.entry.op == op) {
			debug!("Op {op} already landed; not re-queuing it.");
			return Ok(false);
		}
		let stored = match self.entries.iter().position(|e| e.op == op) {
			Some(_) if self.sent.contains(op) => return Ok(true),
			Some(i) => {
				let stored = &mut self.entries[i];
				stored.value = entry.value.clone();
				stored.device = entry.device.clone();
				stored.sig = entry.sig.clone();
				Self::store(stored);
				stored.clone()
			},
			None => {
				let mut fresh = entry.clone();
				Self::store(&mut fresh);
				self.entries.push(fresh.clone());
				fresh
			},
		};
		self.append(Record::Put(stored))?;
		self.maybe_compact()?;
		Ok(true)
	}

	/// Drops a signature that doesn't cover the entry it is on.
	///
	/// One rule instead of a case per caller: a replay that re-mints a
	/// resource, a stage that folds a run, an entry that arrived with a
	/// forged signature — all of them are "the proof doesn't match the
	/// fields", and all of them end up honestly unsigned rather than
	/// carrying a lie a later carrier would be blamed for.
	fn store(entry: &mut Entry) {
		if entry.device.is_some() && entry.signed_by().is_none() {
			warn!(
				"Entry {} came with a signature that doesn't cover it; storing it \
				 unsigned.",
				entry.op
			);
			entry.unsign();
		}
	}

	/// FIFO across resources: entries in queue order, oldest first.
	pub fn iter(&self) -> impl Iterator<Item = &Entry> { self.entries.iter() }

	/// The oldest entry not yet marked sent, if any.
	pub fn next_unsent(&self) -> Option<&Entry> {
		self.entries.iter().find(|e| !self.sent.contains(&e.op))
	}

	/// Marks an op as in flight (runtime only — nothing is in flight
	/// after a restart, so this is deliberately not persisted).
	pub fn mark_sent(&mut self, op: &str) { self.sent.insert(op.into()); }

	/// Un-marks everything: called when the connection drops, so the
	/// whole queue is eligible again on reconnect.
	pub fn reset_sent(&mut self) { self.sent.clear(); }

	/// Whether `op` is in flight.
	pub fn is_sent(&self, op: &str) -> bool { self.sent.contains(op) }

	/// The owner spoke about `op`.
	///
	/// `seq` is the snapshot sequence the write will be sealed under, when
	/// the owner pools. With one, the entry moves to the awaiting-durable
	/// tail and leaves at [`Self::sealed`]; without one there is nothing
	/// to wait for and it clears here, as every outcome always did.
	///
	/// The *field* decides, not the [`Outcome`]: an owner that seals
	/// conflicts and creates alike says so by sending a sequence for both,
	/// and a refusal never reaches this function at all.
	pub fn ack(
		&mut self,
		op: &str,
		outcome: Outcome,
		seq: Option<u64>,
	) -> io::Result<Acked> {
		if let Some(w) = self.awaiting.iter_mut().find(|w| w.entry.op == op) {
			// A re-drained op being answered. It already landed; all this
			// changes is which seal we're waiting for.
			w.redrain = false;
			self.sent.remove(op);
			let Some(seq) = seq else {
				// The owner stopped pooling: nothing will ever seal it
				return self.forget(op, outcome).map(|_| Acked::Cleared);
			};
			w.seq = w.seq.max(seq);
			let seq = w.seq;
			self.append(Record::Durable { op: op.into(), seq })?;
			self.maybe_compact()?;
			return Ok(Acked::StillAwaiting(seq));
		}

		let Some(i) = self.entries.iter().position(|e| e.op == op) else {
			warn!("Journal ack for unknown op '{op}' ({outcome:?}), ignoring.");
			return Ok(Acked::Unknown);
		};
		self.sent.remove(op);
		let Some(seq) = seq else {
			self.entries.remove(i);
			self.append(Record::Ack {
				op: op.into(),
				outcome,
			})?;
			self.maybe_compact()?;
			return Ok(Acked::Cleared);
		};
		let entry = self.entries.remove(i);
		self.awaiting.push(Waiting {
			entry,
			seq,
			redrain: false,
		});
		self.append(Record::Durable { op: op.into(), seq })?;
		self.trim_awaiting();
		self.maybe_compact()?;
		Ok(Acked::Awaiting(seq))
	}

	/// The node sealed up to `seq`: everything the tail was waiting on at
	/// or below it is durable. Returns how many entries left.
	pub fn sealed(&mut self, seq: u64) -> io::Result<usize> {
		let before = self.awaiting.len();
		self.awaiting.retain(|w| w.seq > seq);
		let gone = before - self.awaiting.len();
		if gone == 0 {
			return Ok(0);
		}
		self.append(Record::Sealed { seq })?;
		self.maybe_compact()?;
		debug!("Seal {seq} retired {gone} awaiting-durable op(s).");
		Ok(gone)
	}

	/// Ops acked but not yet known to be sealed.
	pub fn awaiting_count(&self) -> usize { self.awaiting.len() }

	/// The highest sequence the tail is waiting on, i.e. the seal that
	/// would empty it.
	pub fn awaiting_seq(&self) -> Option<u64> { self.awaiting.iter().map(|w| w.seq).max() }

	/// The tail's entries, oldest first.
	pub fn awaiting(&self) -> impl Iterator<Item = &Entry> {
		self.awaiting.iter().map(|w| &w.entry)
	}

	/// The oldest tail entry this process read off disk and hasn't sent.
	///
	/// Only those: an op acked in *this* session is one whose sequence we
	/// already have, and re-sending it would buy nothing. After a crash we
	/// have no such luck, so they go back over the wire and the owner's
	/// op-id dedupe answers `duplicate` with the sequence it recorded.
	pub fn next_redrain(&self) -> Option<&Entry> {
		self
			.awaiting
			.iter()
			.find(|w| w.redrain && !self.sent.contains(&w.entry.op))
			.map(|w| &w.entry)
	}

	/// Drops the op from wherever it is, for good.
	fn forget(&mut self, op: &str, outcome: Outcome) -> io::Result<()> {
		self.entries.retain(|e| e.op != op);
		self.awaiting.retain(|w| w.entry.op != op);
		self.sent.remove(op);
		self.append(Record::Ack {
			op: op.into(),
			outcome,
		})?;
		self.maybe_compact()
	}

	/// Keeps the tail under [`AWAITING_MAX`], oldest out first.
	fn trim_awaiting(&mut self) {
		if self.awaiting.len() <= AWAITING_MAX {
			return;
		}
		let over = self.awaiting.len() - AWAITING_MAX;
		warn!(
			"Journal '{}': {over} acked op(s) waited too long to be sealed; \
			they landed, we just stopped watching.",
			self.path.display()
		);
		self.awaiting.drain(..over);
	}

	pub fn pending_count(&self) -> usize { self.entries.len() }

	pub fn is_pending(&self, resource: &str) -> bool {
		self.entries.iter().any(|e| e.resource == resource)
	}

	pub fn pending_resources(&self) -> Vec<String> {
		let mut seen = HashSet::new();
		self
			.entries
			.iter()
			.filter(|e| seen.insert(&e.resource))
			.map(|e| e.resource.clone())
			.collect()
	}

	/// Whether the *queue* is empty. The awaiting-durable tail is not part
	/// of it: those writes landed, and the UI already said so.
	pub fn is_empty(&self) -> bool { self.entries.is_empty() }

	/// Unix seconds, never going backwards on us: a phone's clock can
	/// jump, and queue order is the truth we care about.
	fn now(&self) -> u64 {
		let now = SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.map(|d| d.as_secs())
			.unwrap_or(0);
		now.max(self.entries.last().map(|e| e.queued_at).unwrap_or(0))
	}

	fn append(&mut self, record: Record) -> io::Result<()> {
		let mut line = serde_json::to_string(&record).expect("record serializes");
		line.push('\n');
		self.file.write_all(line.as_bytes())?;
		self.file.sync_data()?;
		self.records += 1;
		Ok(())
	}

	/// What a compacted file would hold: one `Put` per queued entry, plus
	/// a `Put` and a `Durable` for each op in the awaiting-durable tail.
	fn live(&self) -> usize { self.entries.len() + self.awaiting.len() * 2 }

	/// Rewrites the file when dead records outnumber the live ones and
	/// pass [`COMPACT_MIN_DEAD`], and whenever the journal has just
	/// emptied — an empty journal should be an empty file.
	fn maybe_compact(&mut self) -> io::Result<()> {
		let live = self.live();
		let dead = self.records.saturating_sub(live);
		if dead == 0 {
			return Ok(());
		}
		if live == 0 || (dead > live && dead > COMPACT_MIN_DEAD) {
			self.compact()?;
		}
		Ok(())
	}

	/// Atomically: temp file in the same directory, fsync, rename over
	/// the original, fsync the directory if the platform lets us.
	fn compact(&mut self) -> io::Result<()> {
		let tmp = tmp_path(&self.path);
		{
			let mut file = File::create(&tmp)?;
			let mut write = |record: Record| -> io::Result<()> {
				let mut line = serde_json::to_string(&record).expect("record serializes");
				line.push('\n');
				file.write_all(line.as_bytes())
			};
			for entry in &self.entries {
				write(Record::Put(entry.clone()))?;
			}
			// The tail keeps its entries so a restart can re-drain them, and
			// exactly one sequence each — the highest it has been acked under
			for w in &self.awaiting {
				write(Record::Put(w.entry.clone()))?;
				write(Record::Durable {
					op: w.entry.op.clone(),
					seq: w.seq,
				})?;
			}
			file.sync_all()?;
		}
		fs::rename(&tmp, &self.path)?;
		if let Some(dir) = self.path.parent() {
			if let Ok(dir) = File::open(dir) {
				dir.sync_all().ok();
			}
		}
		self.file = OpenOptions::new()
			.append(true)
			.create(true)
			.open(&self.path)?;
		self.records = self.live();
		debug!(
			"Journal '{}' compacted to {} records.",
			self.path.display(),
			self.records
		);
		Ok(())
	}
}

/// `<name>.tmp`, a sibling so the rename stays inside one filesystem.
fn tmp_path(path: &Path) -> PathBuf {
	let mut name = path.file_name().unwrap_or_default().to_os_string();
	name.push(".tmp");
	path.with_file_name(name)
}

/// Replays the file into the queue and the awaiting-durable tail,
/// returning both plus how many records were read. Unparseable lines (a
/// torn tail from a kill -9, most likely) are warned about and skipped;
/// nothing here panics.
fn replay(path: &Path) -> io::Result<(Vec<Entry>, Vec<Waiting>, usize)> {
	let file = match File::open(path) {
		Ok(file) => file,
		Err(err) if err.kind() == io::ErrorKind::NotFound => {
			return Ok((Vec::new(), Vec::new(), 0))
		},
		Err(err) => return Err(err),
	};
	let mut entries: Vec<Entry> = Vec::new();
	let mut awaiting: Vec<Waiting> = Vec::new();
	let mut records = 0;
	for (n, line) in BufReader::new(file).lines().enumerate() {
		let line = line?;
		if line.trim().is_empty() {
			continue;
		}
		let Ok(record) = serde_json::from_str::<Record>(&line) else {
			warn!(
				"Journal '{}' line {}: unparseable, skipping.",
				path.display(),
				n + 1
			);
			continue;
		};
		records += 1;
		match record {
			// Last Put per op wins, and keeps its queue position
			Record::Put(entry) => match entries.iter().position(|e| e.op == entry.op) {
				Some(i) => entries[i] = entry,
				None => entries.push(entry),
			},
			Record::Ack { op, .. } => {
				entries.retain(|e| e.op != op);
				awaiting.retain(|w| w.entry.op != op);
			},
			// The queue entry becomes a tail entry, at the highest sequence
			// anybody has acked it under
			Record::Durable { op, seq } => {
				if let Some(w) = awaiting.iter_mut().find(|w| w.entry.op == op) {
					w.seq = w.seq.max(seq);
				} else if let Some(i) = entries.iter().position(|e| e.op == op) {
					awaiting.push(Waiting {
						entry: entries.remove(i),
						seq,
						// Nobody in *this* process saw the owner say so
						redrain: true,
					});
				}
			},
			Record::Sealed { seq } => awaiting.retain(|w| w.seq > seq),
		}
	}
	Ok((entries, awaiting, records))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::test_env::TmpDir;

	/// A directory of our own under the OS temp dir, emptied first so a
	/// panicking run doesn't poison the next one, and taken away again when
	/// the test passes.
	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("client_journal", test) }

	fn ops(journal: &Journal) -> Vec<&str> {
		journal.iter().map(|e| e.op.as_str()).collect()
	}

	#[test]
	fn fifo_across_resources() {
		let dir = tmp_dir("fifo");
		let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
		let a = j.push("chunks/a/value", "1", Some("h1")).unwrap();
		let b = j.push("chunks/b/value", "2", None).unwrap();
		let c = j.push("chunks/c/value", "3", Some("h3")).unwrap();
		assert_eq!(
			ops(&j),
			[a.as_str(), b.as_str(), c.as_str()],
			"queue order, oldest first"
		);
		assert_eq!(j.next_unsent().unwrap().op, a);
		j.mark_sent(&a);
		assert_eq!(j.next_unsent().unwrap().op, b, "sent entries are skipped");
		j.reset_sent();
		assert_eq!(
			j.next_unsent().unwrap().op,
			a,
			"a drop makes everything eligible"
		);
	}

	#[test]
	fn edits_to_a_resource_coalesce() {
		let dir = tmp_dir("coalesce");
		let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
		let a = j
			.push_at("chunks/a/value", "1", Some("base_1"), 100)
			.unwrap();
		let other = j
			.push_at("chunks/b/value", "x", Some("base_b"), 101)
			.unwrap();
		let second = j
			.push_at("chunks/a/value", "2", Some("base_2"), 102)
			.unwrap();
		let third = j
			.push_at("chunks/a/value", "3", Some("base_3"), 103)
			.unwrap();
		assert_eq!(second, a, "the op nobody has seen is kept");
		assert_eq!(third, a);
		assert_eq!(j.pending_count(), 2, "three edits, one net write");
		assert_eq!(ops(&j), [a.as_str(), other.as_str()], "position preserved");
		let e = j.iter().next().unwrap();
		assert_eq!(e.value, "3", "newest value: the net effect");
		assert_eq!(
			e.base.as_deref(),
			Some("base_1"),
			"oldest base: one conflict copy"
		);
		assert_eq!(e.queued_at, 100, "queue position is the original's");
	}

	#[test]
	fn creates_coalesce_into_one_create() {
		let dir = tmp_dir("create");
		let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
		// A create, then edits to the same brand new id. `base` is what
		// the *later* edits were made against, and must not stick.
		let op = j.push("chunks/new/value", "draft", None).unwrap();
		assert_eq!(
			j.push("chunks/new/value", "draft 2", Some("h1")).unwrap(),
			op
		);
		assert_eq!(j.push("chunks/new/value", "final", Some("h2")).unwrap(), op);
		assert_eq!(j.pending_count(), 1);
		let e = j.iter().next().unwrap();
		assert_eq!(e.value, "final");
		assert_eq!(e.base, None, "a create stays a create");
		// And it survives a restart as one create
		drop(j);
		let j = Journal::open(dir.join("j.jsonl")).unwrap();
		assert_eq!(j.iter().next().unwrap().base, None);
		assert_eq!(j.iter().next().unwrap().value, "final");
	}

	#[test]
	fn a_sent_entry_is_never_mutated() {
		let dir = tmp_dir("sent");
		let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
		let first = j.push("chunks/a/value", "1", Some("h1")).unwrap();
		j.mark_sent(&first);
		let second = j.push("chunks/a/value", "2", Some("h2")).unwrap();
		assert_ne!(second, first, "in flight: a new op, not a mutation");
		assert_eq!(j.pending_count(), 2, "one in flight + one accumulating");
		let e: Vec<_> = j.iter().collect();
		assert_eq!(
			(e[0].op.as_str(), e[0].value.as_str()),
			(first.as_str(), "1")
		);
		assert_eq!(
			(e[1].op.as_str(), e[1].value.as_str()),
			(second.as_str(), "2")
		);
		// The accumulating one still coalesces
		assert_eq!(j.push("chunks/a/value", "3", Some("h3")).unwrap(), second);
		assert_eq!(j.pending_count(), 2);
		assert_eq!(j.iter().last().unwrap().value, "3");
	}

	#[test]
	fn an_outcome_without_a_sequence_clears() {
		// A node that doesn't seal has nothing to promise, so an ack is the
		// end of the entry — exactly what every outcome used to do
		let dir = tmp_dir("ack");
		let path = dir.join("j.jsonl");
		for outcome in [
			Outcome::Applied,
			Outcome::Created,
			Outcome::Conflict,
			Outcome::Duplicate,
		] {
			let mut j = Journal::open(&path).unwrap();
			let op = j.push("chunks/a/value", "1", None).unwrap();
			j.mark_sent(&op);
			assert_eq!(
				j.ack(&op, outcome, None).unwrap(),
				Acked::Cleared,
				"{outcome:?} clears"
			);
			assert!(j.is_empty(), "{outcome:?} leaves nothing pending");
			assert_eq!(j.awaiting_count(), 0, "and nothing awaiting durable");
			assert!(!j.is_sent(&op));
			assert_eq!(
				j.ack(&op, outcome, None).unwrap(),
				Acked::Unknown,
				"a duplicate ack isn't ours"
			);
			assert_eq!(j.ack("babab_babab", outcome, None).unwrap(), Acked::Unknown);
			// Cleared for good, across a restart
			drop(j);
			assert!(Journal::open(&path).unwrap().is_empty());
		}
	}

	#[test]
	fn an_acked_write_waits_for_the_seal_that_covers_it() {
		let dir = tmp_dir("durable");
		let path = dir.join("j.jsonl");
		let mut j = Journal::open(&path).unwrap();
		let a = j.push("chunks/a/value", "1", None).unwrap();
		let b = j.push("chunks/b/value", "2", None).unwrap();
		j.mark_sent(&a);
		j.mark_sent(&b);

		assert_eq!(
			j.ack(&a, Outcome::Created, Some(4)).unwrap(),
			Acked::Awaiting(4)
		);
		assert_eq!(
			j.ack(&b, Outcome::Applied, Some(5)).unwrap(),
			Acked::Awaiting(5)
		);
		// The grey check still fills at ack: the queue is empty, the tail is
		// where the honesty lives
		assert!(j.is_empty() && j.pending_count() == 0);
		assert!(j.pending_resources().is_empty());
		assert_eq!(j.awaiting_count(), 2);
		assert_eq!(j.awaiting_seq(), Some(5));

		// A seal that doesn't reach them changes nothing
		assert_eq!(j.sealed(3).unwrap(), 0);
		assert_eq!(j.awaiting_count(), 2);
		// One that reaches the first retires exactly it
		assert_eq!(j.sealed(4).unwrap(), 1);
		assert_eq!(
			j.awaiting().map(|e| e.op.clone()).collect::<Vec<_>>(),
			vec![b.clone()]
		);
		assert_eq!(j.sealed(9).unwrap(), 1, "a later seal covers the rest");
		assert_eq!(j.awaiting_count(), 0);

		// Drained empty means an empty file, tail included
		assert_eq!(fs::metadata(&path).unwrap().len(), 0);
		drop(j);
		let j = Journal::open(&path).unwrap();
		assert!(j.is_empty() && j.awaiting_count() == 0);
	}

	#[test]
	fn the_tail_redrains_as_duplicate_after_a_kill() {
		let dir = tmp_dir("redrain");
		let path = dir.join("j.jsonl");
		let value = {
			let mut j = Journal::open(&path).unwrap();
			let op = j.push("chunks/a/value", "# On the train\n", None).unwrap();
			j.mark_sent(&op);
			j.ack(&op, Outcome::Created, Some(7)).unwrap();
			// Nothing to re-drain: this process watched the owner ack it
			assert!(j.next_redrain().is_none());
			let value = j.awaiting().next().unwrap().value.clone();
			value
		};

		// kill -9 is just a drop with no goodbyes. The write landed, but
		// this process never learned whether the seal did.
		let mut j = Journal::open(&path).unwrap();
		assert!(
			j.is_empty(),
			"nothing pending: it was acked before the kill"
		);
		assert_eq!(j.awaiting_count(), 1, "the tail survived");
		let entry = j.next_redrain().cloned().expect("a tail to re-drain");
		assert_eq!(entry.value, value, "whole enough to send again");
		assert_eq!(entry.resource, "chunks/a/value");

		// Re-drained: the owner's op-id dedupe answers `duplicate`, carrying
		// the sequence it recorded the first time. Harmless — nothing
		// applies twice and nothing leaves the queue, because it already had.
		j.mark_sent(&entry.op);
		assert!(j.next_redrain().is_none(), "one at a time");
		let acked = j.ack(&entry.op, Outcome::Duplicate, Some(7)).unwrap();
		assert_eq!(acked, Acked::StillAwaiting(7));
		assert!(!acked.left_the_queue(), "the app hears nothing new");
		assert!(j.next_redrain().is_none(), "answered, so not again");
		assert!(j.is_empty() && j.awaiting_count() == 1);

		// And the seal it was waiting for clears it
		assert_eq!(j.sealed(7).unwrap(), 1);
		assert_eq!(j.awaiting_count(), 0);
		drop(j);
		let j = Journal::open(&path).unwrap();
		assert!(j.is_empty() && j.awaiting_count() == 0, "cleared for good");
	}

	#[test]
	fn a_node_that_stops_sealing_doesnt_strand_the_tail() {
		let dir = tmp_dir("unsealed");
		let path = dir.join("j.jsonl");
		let mut j = Journal::open(&path).unwrap();
		let op = j.push("chunks/a/value", "1", None).unwrap();
		j.ack(&op, Outcome::Created, Some(2)).unwrap();
		drop(j);

		// The re-drain comes back from a node with no pool any more: there
		// will never be a seal to wait for, so stop waiting
		let mut j = Journal::open(&path).unwrap();
		let entry = j.next_redrain().cloned().unwrap();
		assert_eq!(
			j.ack(&entry.op, Outcome::Duplicate, None).unwrap(),
			Acked::Cleared
		);
		assert_eq!(j.awaiting_count(), 0);
	}

	#[test]
	fn the_tail_is_bounded() {
		let dir = tmp_dir("bounded");
		let path = dir.join("j.jsonl");
		let mut j = Journal::open(&path).unwrap();
		// A node whose seal loop has died: acks keep coming, seals never do
		for i in 0..(AWAITING_MAX + 50) {
			let op = j.push(&format!("chunks/{i}/value"), "v", None).unwrap();
			j.ack(&op, Outcome::Created, Some(1)).unwrap();
		}
		assert_eq!(j.awaiting_count(), AWAITING_MAX);
		assert!(j.is_empty(), "and the queue never grew at all");
		let size = fs::metadata(&path).unwrap().len();
		assert!(
			size < 64 * 1024,
			"the file stays near the live set, got {size}"
		);
	}

	#[test]
	fn survives_a_kill_mid_queue() {
		let dir = tmp_dir("crash");
		let path = dir.join("j.jsonl");
		let (before, acked) = {
			let mut j = Journal::open(&path).unwrap();
			j.push("chunks/a/value", "1", Some("h1")).unwrap();
			j.push("chunks/b/value", "2", None).unwrap();
			let acked = j.push("chunks/c/value", "3", Some("h3")).unwrap();
			j.push("chunks/a/value", "1 edited", Some("h9")).unwrap();
			j.mark_sent(&acked);
			j.ack(&acked, Outcome::Applied, None).unwrap();
			(j.iter().cloned().collect::<Vec<_>>(), acked)
		};
		// kill -9 is just a drop with no goodbyes
		let j = Journal::open(&path).unwrap();
		assert_eq!(
			j.iter().cloned().collect::<Vec<_>>(),
			before,
			"nothing lost"
		);
		assert_eq!(
			j.pending_count(),
			2,
			"nothing doubled: the coalesced pair is one"
		);
		assert!(j.iter().all(|e| e.op != acked), "an acked op stays gone");
		drop(j);

		// Now a torn final record, as a kill mid-append leaves behind
		let mut file = OpenOptions::new().append(true).open(&path).unwrap();
		file
			.write_all(b"{\"Put\":{\"op\":\"lusab_babad\",\"resource\":\"chunks/z/v")
			.unwrap();
		file.sync_data().unwrap();
		drop(file);
		let j = Journal::open(&path).unwrap();
		assert_eq!(
			j.iter().cloned().collect::<Vec<_>>(),
			before,
			"torn tail dropped"
		);
		assert!(!j.is_pending("chunks/z/value"));
	}

	#[test]
	fn compaction_bounds_the_file() {
		let dir = tmp_dir("compact");
		let path = dir.join("j.jsonl");
		let mut j = Journal::open(&path).unwrap();
		// A long drain: push/ack cycles, plus a resource being edited over
		// and over (each coalescing push appends a record too).
		for i in 0..200 {
			let op = j
				.push(&format!("chunks/{i}/value"), "v", Some("h"))
				.unwrap();
			j.mark_sent(&op);
			j.push("chunks/hot/value", &format!("v{i}"), Some("h"))
				.unwrap();
			j.ack(&op, Outcome::Applied, None).unwrap();
		}
		let size = fs::metadata(&path).unwrap().len();
		assert!(
			size < 4096,
			"file stays near the live set, got {size} bytes"
		);
		assert_eq!(j.pending_count(), 1);

		// Drained empty means an empty file
		let hot = j.iter().next().unwrap().op.clone();
		j.ack(&hot, Outcome::Conflict, None).unwrap();
		assert_eq!(
			fs::metadata(&path).unwrap().len(),
			0,
			"empty journal, empty file"
		);

		// And a reopen after all that still gives the right queue
		let a = j.push("chunks/a/value", "1", Some("h1")).unwrap();
		let b = j.push("chunks/b/value", "2", None).unwrap();
		let expect = j.iter().cloned().collect::<Vec<_>>();
		drop(j);
		let j = Journal::open(&path).unwrap();
		assert_eq!(j.iter().cloned().collect::<Vec<_>>(), expect);
		assert_eq!(ops(&j), [a.as_str(), b.as_str()]);
	}

	#[test]
	fn pending_state_for_the_ui() {
		let dir = tmp_dir("pending");
		// A fresh path in a directory that doesn't exist yet
		let path = dir.join("nested/deeper/j.jsonl");
		let mut j = Journal::open(&path).unwrap();
		assert!(j.is_empty() && j.pending_count() == 0);
		assert!(j.pending_resources().is_empty());
		j.push("chunks/a/value", "1", Some("h1")).unwrap();
		let b = j.push("chunks/b/value", "2", None).unwrap();
		j.push("chunks/a/value", "1 again", Some("h1")).unwrap();
		assert_eq!(j.pending_count(), 2);
		assert!(j.is_pending("chunks/a/value") && j.is_pending("chunks/b/value"));
		assert!(!j.is_pending("chunks/c/value"));
		assert_eq!(
			j.pending_resources(),
			vec!["chunks/a/value".to_string(), "chunks/b/value".to_string()],
			"deduped, in queue order"
		);
		j.ack(&b, Outcome::Duplicate, None).unwrap();
		assert_eq!(j.pending_resources(), vec!["chunks/a/value".to_string()]);
	}

	// ── signed entries (D1) ───────────────────────────────────────────

	fn device() -> Arc<DeviceKey> { Arc::new(DeviceKey::mint()) }

	#[test]
	fn a_signed_entry_says_who_wrote_it_after_a_restart() {
		let dir = tmp_dir("signed");
		let path = dir.join("j.jsonl");
		let key = device();
		{
			let mut j = Journal::open(&path).unwrap().signed_by(key.clone());
			assert_eq!(j.device(), Some(key.public()));
			j.push("chunks/a/value", "# Packing list\n", None).unwrap();
			j.push("chunks/b/value", "# Firewood\n", Some("h1"))
				.unwrap();
		}
		// The proof is on disk, not in the process that made it: a phone that
		// reboots at the campsite still has writes anyone can attribute
		let j = Journal::open(&path).unwrap();
		for entry in j.iter() {
			assert_eq!(entry.signed_by(), Some(key.public()));
		}
	}

	#[test]
	fn a_fold_re_signs_what_it_folded() {
		let dir = tmp_dir("signed_fold");
		let key = device();
		let mut j = Journal::open(dir.join("j.jsonl"))
			.unwrap()
			.signed_by(key.clone());
		j.push("chunks/a/value", "v1", Some("h1")).unwrap();
		j.push("chunks/a/value", "v2", Some("h1")).unwrap();
		let entry = j.iter().next().unwrap();
		assert_eq!(entry.value, "v2");
		assert_eq!(
			entry.signed_by(),
			Some(key.public()),
			"forty edits are one write, and the one write is signed"
		);
	}

	#[test]
	fn a_journal_with_no_key_writes_exactly_what_it_always_did() {
		let dir = tmp_dir("unsigned");
		let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
		j.push("chunks/a/value", "1", None).unwrap();
		let entry = j.iter().next().unwrap();
		assert_eq!(j.device(), None);
		assert_eq!(
			(entry.device.as_deref(), entry.sig.as_deref()),
			(None, None)
		);
		assert_eq!(entry.signed_by(), None);
	}

	#[test]
	fn an_entry_signature_lives_on_its_own_plane() {
		let key = DeviceKey::mint();
		let payload = Entry {
			op: "lusab_babad".into(),
			resource: "chunks/a/value".into(),
			value: "1".into(),
			..Default::default()
		}
		.signing_payload(key.public());
		assert!(payload.starts_with(ENTRY_DOMAIN));
		// A device key is not a node key, and these bytes must never verify as
		// anything a node signs — the domain string is what makes that true by
		// construction rather than by everyone remembering.
		for other in [
			&b"talebox-head-v1"[..],
			b"talebox-doc-v1",
			b"talebox-release-v1",
			b"talebox-wire-v1",
			b"talebox-blob-v1",
		] {
			assert!(!payload.starts_with(other));
		}
	}

	#[test]
	fn two_different_writes_can_never_share_a_payload() {
		// The length prefixes are the reason: without them "ab"+"c" and
		// "a"+"bc" are the same bytes, and one signature covers two writes.
		let key = DeviceKey::mint();
		let of = |resource: &str, value: &str| {
			Entry {
				op: "lusab_babad".into(),
				resource: resource.into(),
				value: value.into(),
				..Default::default()
			}
			.signing_payload(key.public())
		};
		assert_ne!(of("chunks/ab/value", "c"), of("chunks/a/value", "bc"));

		// And a create is not an edit against nothing
		let create = Entry {
			op: "lusab_babad".into(),
			base: None,
			..Default::default()
		};
		let edit = Entry {
			base: Some(String::new()),
			..create.clone()
		};
		assert_ne!(
			create.signing_payload(key.public()),
			edit.signing_payload(key.public())
		);
	}

	#[test]
	fn a_carried_entry_keeps_its_authors_proof_and_never_gains_ours() {
		let dir = tmp_dir("carried");
		let anna = DeviceKey::mint();
		let mut entry = Entry {
			op: "lusab_babad".into(),
			resource: "chunks/a/value".into(),
			value: "# Firewood\n".into(),
			base: None,
			queued_at: 1_700_000_000,
			..Default::default()
		};
		entry.sign(&anna);

		// The Pi has a key of its own, and it is nobody's alibi
		let mut j = Journal::open(dir.join("j.jsonl"))
			.unwrap()
			.signed_by(device());
		assert!(j.push_op(&entry).unwrap());
		assert_eq!(j.iter().next().unwrap().signed_by(), Some(anna.public()));

		// A forged proof is stored as no proof at all, never as a proof
		let mut forged = entry.clone();
		forged.op = "babab_babab".into();
		forged.value = "# Firewood, and take the car\n".into();
		assert!(j.push_op(&forged).unwrap());
		let stored = j.iter().find(|e| e.op == "babab_babab").unwrap();
		assert_eq!(stored.signed_by(), None);
		assert_eq!(stored.device, None, "an unproven claim isn't kept either");
		assert_eq!(stored.value, "# Firewood, and take the car\n");
	}
}
