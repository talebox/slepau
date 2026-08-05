//! The write journal: every write lands here first, always. Online is
//! just a journal that drains instantly.
//!
//! Append-only file, one JSON record per line, fsync'd after **every**
//! append — real files, real fsync, so the browser-storage eviction
//! problem never gets to exist.
//!
//! Two record kinds: a full [`Entry`] (`Put`) and a tombstone (`Ack`,
//! carrying the op + [`Outcome`]). Replay is "last `Put` per op wins, an
//! `Ack` removes that op", which is what makes a coalescing push just
//! another `Put` under the same op id.

use std::{
	collections::HashSet,
	fs::{self, File, OpenOptions},
	io::{self, BufRead, BufReader, Write},
	path::{Path, PathBuf},
	time::{SystemTime, UNIX_EPOCH},
};

use log::{debug, warn};
use serde::{Deserialize, Serialize};

use crate::proto::mint_op;

/// Dead records have to outnumber the live ones *and* pass this before we
/// rewrite the file. "More than a handful": small enough that a phone's
/// journal never carries much garbage, big enough that a drain of a few
/// writes doesn't rewrite anything.
const COMPACT_MIN_DEAD: usize = 8;

/// One queued write.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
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
}

/// What the owner did with a queued write. Every variant clears the
/// entry — a conflict copy *is* the write landing, as a copy.
/// (In chapter 2 this upgrades from owner-ack to K-durable; the clearing
/// logic already keys on it, so only the meaning of the field changes.)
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
	/// The owner spoke, so the op leaves the queue — whatever the outcome
	Ack { op: String, outcome: Outcome },
}

pub struct Journal {
	path: PathBuf,
	/// Open in append mode for the life of the journal
	file: File,
	/// Queue order, oldest first. FIFO across resources.
	entries: Vec<Entry>,
	/// Ops handed to the connection. Runtime only: nothing is in flight
	/// after a restart, so this is deliberately never persisted.
	sent: HashSet<String>,
	/// Records currently in the file; `records - entries.len()` is dead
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
		let (entries, records) = replay(&path)?;
		let file = OpenOptions::new().append(true).create(true).open(&path)?;
		let mut journal = Self {
			path,
			file,
			entries,
			sent: HashSet::new(),
			records,
		};
		debug!(
			"Journal '{}': {} pending, {} records.",
			journal.path.display(),
			journal.entries.len(),
			journal.records
		);
		journal.maybe_compact()?;
		Ok(journal)
	}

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
		let entry = if let Some(i) = pending {
			let entry = &mut self.entries[i];
			// Net effect wins, but the *oldest* base stays: the version
			// the first of these edits was made against, so a reunion
			// produces at most one conflict copy per resource. A create
			// (`base == None`) stays a create — `base` never appears on an
			// entry that started as one. Op id and queue position are the
			// original's; nobody has seen either yet.
			entry.value = value.into();
			entry.clone()
		} else {
			let entry = Entry {
				op: mint_op(),
				resource: resource.into(),
				value: value.into(),
				base: base.map(Into::into),
				queued_at,
			};
			self.entries.push(entry.clone());
			entry
		};
		let op = entry.op.clone();
		self.append(Record::Put(entry))?;
		self.maybe_compact()?;
		Ok(op)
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

	/// Clears the entry for `op`; every `Outcome` clears. `false` when
	/// the op wasn't ours (a duplicate ack, say).
	pub fn ack(&mut self, op: &str, outcome: Outcome) -> io::Result<bool> {
		let Some(i) = self.entries.iter().position(|e| e.op == op) else {
			warn!("Journal ack for unknown op '{op}' ({outcome:?}), ignoring.");
			return Ok(false);
		};
		self.entries.remove(i);
		self.sent.remove(op);
		self.append(Record::Ack {
			op: op.into(),
			outcome,
		})?;
		self.maybe_compact()?;
		Ok(true)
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

	/// Rewrites the file when dead records outnumber the live ones and
	/// pass [`COMPACT_MIN_DEAD`], and whenever the queue has just
	/// drained — an empty journal should be an empty file.
	fn maybe_compact(&mut self) -> io::Result<()> {
		let dead = self.records.saturating_sub(self.entries.len());
		if dead == 0 {
			return Ok(());
		}
		if self.entries.is_empty() || (dead > self.entries.len() && dead > COMPACT_MIN_DEAD) {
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
			for entry in &self.entries {
				let mut line =
					serde_json::to_string(&Record::Put(entry.clone())).expect("record serializes");
				line.push('\n');
				file.write_all(line.as_bytes())?;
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
		debug!(
			"Journal '{}' compacted to {} records.",
			self.path.display(),
			self.entries.len()
		);
		self.records = self.entries.len();
		Ok(())
	}
}

/// `<name>.tmp`, a sibling so the rename stays inside one filesystem.
fn tmp_path(path: &Path) -> PathBuf {
	let mut name = path.file_name().unwrap_or_default().to_os_string();
	name.push(".tmp");
	path.with_file_name(name)
}

/// Replays the file into the queue, returning it plus how many records
/// were read. Unparseable lines (a torn tail from a kill -9, most
/// likely) are warned about and skipped; nothing here panics.
fn replay(path: &Path) -> io::Result<(Vec<Entry>, usize)> {
	let file = match File::open(path) {
		Ok(file) => file,
		Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok((Vec::new(), 0)),
		Err(err) => return Err(err),
	};
	let mut entries: Vec<Entry> = Vec::new();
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
			},
		}
	}
	Ok((entries, records))
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A directory of our own under the OS temp dir, emptied first so a
	/// panicking run doesn't poison the next one.
	fn tmp_dir(test: &str) -> PathBuf {
		let dir = std::env::temp_dir().join(format!(
			"client_journal_{}_{}",
			std::process::id(),
			test
		));
		fs::remove_dir_all(&dir).ok();
		fs::create_dir_all(&dir).unwrap();
		dir
	}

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
		fs::remove_dir_all(&dir).ok();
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
		fs::remove_dir_all(&dir).ok();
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
		fs::remove_dir_all(&dir).ok();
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
		fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn every_outcome_clears() {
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
			assert!(j.ack(&op, outcome).unwrap(), "{outcome:?} clears");
			assert!(j.is_empty(), "{outcome:?} leaves nothing pending");
			assert!(!j.is_sent(&op));
			assert!(!j.ack(&op, outcome).unwrap(), "a duplicate ack isn't ours");
			assert!(!j.ack("babab_babab", outcome).unwrap(), "unknown op");
			// Cleared for good, across a restart
			drop(j);
			assert!(Journal::open(&path).unwrap().is_empty());
		}
		fs::remove_dir_all(&dir).ok();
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
			j.ack(&acked, Outcome::Applied).unwrap();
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
		fs::remove_dir_all(&dir).ok();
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
			j.ack(&op, Outcome::Applied).unwrap();
		}
		let size = fs::metadata(&path).unwrap().len();
		assert!(
			size < 4096,
			"file stays near the live set, got {size} bytes"
		);
		assert_eq!(j.pending_count(), 1);

		// Drained empty means an empty file
		let hot = j.iter().next().unwrap().op.clone();
		j.ack(&hot, Outcome::Conflict).unwrap();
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
		fs::remove_dir_all(&dir).ok();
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
		j.ack(&b, Outcome::Duplicate).unwrap();
		assert_eq!(j.pending_resources(), vec!["chunks/a/value".to_string()]);
		fs::remove_dir_all(&dir).ok();
	}
}
