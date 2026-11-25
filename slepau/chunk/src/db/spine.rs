//! The spine (docs/persistence.md, migration step 3): redb is chunk's
//! truth on disk, behind the *existing* [`DB`] API — chunk's [`Schema`]
//! over the generic core ([`common::spine`], proven by media and auth).
//!
//! **The shape is write-through, and every commit is durable.** A chunk
//! write is a person's keystrokes-become-save — human-scale volume — so
//! each mutation fsyncs at commit time and the ack contract holds: nothing
//! is acknowledged before it is durable on this box. (A journaled write is
//! two commits — the chunk and its ring entry — and both are durable
//! before `write_journaled` answers.)
//!
//! **The [`OpRing`] moves into its real home.** It rides the `op_ring`
//! table — one row per user, the row *is* the replay-dedupe truth — so it
//! exports inside [`DBData`] at checkpoint time, and a restored owner
//! still refuses to double-apply.
//!
//! **Ring changes ride the op-log too**, as [`Op::RingRecord`] — the
//! *delta* (one recorded outcome), not the whole row. Replaying it through
//! [`OpRing::record`] is the very mutation the writer made (append + trim
//! to the ring size, deterministic), so a pool head — checkpoint +
//! ops-since — folds back to the writer's complete state, ring included:
//! that is what makes per-commit pool deltas an honest RPO ≈ 0 for both
//! the notes and the dedupe promises about them.
//!
//! **Chunk ops carry post-state.** [`Op::ChunkSet`] holds the record
//! whole, and a base-carrying write also names the words it was written
//! against: a replay applies it where that version stands and folds it to a
//! conflict copy where it doesn't ([`DBData::apply`], [`crate::db::fold`]).
//! [`Op::ChunkDel`] names the id, whose note went for the audit trail, and
//! the value hash it took.
//!
//! **Boot.** [`boot`] opens the spine in the box's home. A spine that holds
//! a world is the truth ([`Spine::has_world`]) and the ladder is never read
//! again — which closed the old bug where a boot preferred a 2-hour-old
//! db.json over a newer pool head: the ladder only runs before the one-time
//! import, and after it the spine is write-through. Not yet → the recovery
//! ladder ([`common::spine::boot`]) is read one last time and imported in a
//! single transaction; a crash mid-import leaves no world and the next boot
//! imports again.

use std::{
	collections::BTreeSet,
	path::{Path, PathBuf},
	sync::Arc,
};

use common::{
	conf::Conf,
	spine::{
		Fact, Schema,
		boot::{open_signed, sign_facts},
		json, table_or_empty,
	},
};
use log::info;
use pool::head::Marks;
use redb::{
	ReadTransaction, ReadableTable, ReadableTableMetadata, TableDefinition,
	WriteTransaction,
};
use serde::{Deserialize, Serialize};

use super::{
	DB,
	chunk::{Chunk, ChunkId},
	conflict,
	dbchunk::DBChunk,
	def::DBData,
	device::Device,
	history::HistoryRow,
	mark::ReadRow,
	ops::{OpOutcome, RingRow},
	view::CONFLICT_OF,
};

/// chunk's spine: the generic core carrying [`ChunkSchema`].
pub type Spine = common::spine::Spine<ChunkSchema>;

/// `id → Chunk` (JSON) — the notes, whole. Keyed by the proquint's inner
/// `u32`, so the range scan walks the same order the in-memory `BTreeMap`
/// keeps.
const CHUNKS: TableDefinition<u32, &[u8]> = TableDefinition::new("chunks");
/// `user → RingRow` (JSON) — one row per user, the last [`super::ops`]
/// ring's worth of `(op, outcome)` pairs. The row is the replay-dedupe
/// truth and rides checkpoints inside [`DBData`]; the op-log carries its
/// deltas ([`Op::RingRecord`]).
const OP_RING: TableDefinition<&str, &[u8]> = TableDefinition::new("op_ring");
/// `id → HistoryRow` (JSON) — one row per note with steps back in the
/// window (`super::history`). Restated whole on every step, like the
/// ring; no op of its own, because it folds out of `ChunkSet`/`ChunkDel`.
const HISTORY: TableDefinition<u32, &[u8]> = TableDefinition::new("history");
/// Each member's place (`super::mark`): a name, and the `modified` second
/// they have read up to. A plain `u64`, not a JSON row — a mark is one
/// number and has no shape to grow. **Never retyped**: redb stores a
/// table's types, so changing this in place panics every existing spine.
/// The per-note reads live beside it, in `reads`.
const MARKS: TableDefinition<&str, u64> = TableDefinition::new("marks");
/// Each member's read rows (`super::mark::Reads`): a name, and their own
/// per-note read seconds as one JSON row — restated whole like
/// `OP_RING`/`HISTORY`, not one row per note. A table this build added, so
/// a spine written before it holds none and a *read* transaction cannot
/// create one ([`table_or_empty`]).
const READS: TableDefinition<&str, &[u8]> = TableDefinition::new("reads");
/// **A device's two durable facts** (`super::device::Device`): the `name` a hand
/// gave a screen and the `idle` it was pinned to, as one JSON row per device —
/// restated whole when either field moves, like `READS`. `docs/persistence.md`,
/// "The room's durable facts". A table this build added, so a spine written
/// before it holds none and a *read* transaction cannot create one
/// ([`table_or_empty`]).
const DEVICES: TableDefinition<&str, &[u8]> = TableDefinition::new("devices");

/// Where the spine lives: [`common::home::spine`], i.e.
/// `<home>/chunk.spine.redb` — flat in the box's home, where the box's live
/// truth sits beside every other service's and the backup story is one line.
pub fn path(conf: &Conf) -> PathBuf { conf.spine_path.clone() }

/// The row-level half of one commit. Deletes apply before puts, so a
/// batch that vacates a slot and refills it lands right.
#[derive(Default)]
pub struct Rows {
	pub chunks_put: Vec<Chunk>,
	pub chunks_del: Vec<ChunkId>,
	/// A user's whole ring row, restated post-record.
	pub ring_put: Vec<(String, RingRow)>,
	/// A note's whole history row, restated post-step.
	pub history_put: Vec<(ChunkId, HistoryRow)>,
	/// A note whose history the window emptied.
	pub history_del: Vec<ChunkId>,
	/// A member's whole mark row, restated after a move — never deleted,
	/// because a mark only advances.
	pub mark_put: Vec<(String, u64)>,
	/// A member's whole read row, restated after a read that moved — never
	/// deleted, because a read only advances.
	pub read_put: Vec<(String, ReadRow)>,
	/// A device's whole fact row, restated after an act moved its `name` or its
	/// `idle` — never deleted: an empty row is a screen with no name and no pin,
	/// which is a fact a reopen must keep saying.
	pub device_put: Vec<(String, Device)>,
}

impl Rows {
	fn is_empty(&self) -> bool {
		self.chunks_put.is_empty()
			&& self.chunks_del.is_empty()
			&& self.ring_put.is_empty()
			&& self.history_put.is_empty()
			&& self.history_del.is_empty()
			&& self.mark_put.is_empty()
			&& self.read_put.is_empty()
			&& self.device_put.is_empty()
	}

	/// How many row changes this diff carries — the count `materialize`
	/// answers with.
	fn touched(&self) -> usize {
		self.chunks_del.len()
			+ self.chunks_put.len()
			+ self.history_del.len()
			+ self.history_put.len()
			+ self.ring_put.len()
			+ self.mark_put.len()
			+ self.read_put.len()
			+ self.device_put.len()
	}
}

/// The op body — chunk's replay log, one entry per mutation. Chunk ops
/// carry the record whole (post-state), so [`DBData::apply`] replays any
/// sequence of these into the state the writer had.
///
/// Every entry carries the author's own op id, and — a delete always, an
/// edit when it replaced words — the `value_hash` it was written against,
/// which is what a fold needs ([`crate::db::fold`]).
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
	/// A note created or edited — carried whole.
	ChunkSet {
		chunk: Box<Chunk>,
		/// The author's own name for this write: `(author, op_id)` is the
		/// fact's identity.
		op_id: String,
		/// The `value_hash` this write was made against; absent = a create.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		base: Option<String>,
	},
	/// A note deleted; the owner rides for the audit trail, and the clock
	/// so a replay stamps the trash entry the way the writer did.
	ChunkDel {
		id: ChunkId,
		owner: String,
		/// The clock the delete was made at — its trash step and the sweep
		/// read it.
		at: u64,
		/// The author's own name for the delete. Same shape as
		/// [`Op::ChunkSet::op_id`].
		op_id: String,
		/// The `value_hash` of the words this delete took.
		base: String,
	},
	/// One outcome recorded in a user's dedupe ring — the delta, replayed
	/// through the same append-and-trim the writer ran.
	RingRecord {
		user: String,
		op_id: String,
		outcome: OpOutcome,
	},
	/// A member's place in the notes, moved forward by the member
	/// (`docs/notes.md`, "What is new for me"). Monotone: the fold takes the
	/// highest place, and the door refuses a rewind before it ever lands, so
	/// a re-delivery and a late arrival fold to the same mark.
	///
	/// No `op_id` rides in the body: a mark's own name is its place
	/// (`super::fold::op_id`), and a member cannot hold two places in one
	/// second, so the pair is already unique.
	Mark {
		/// The member the mark belongs to — the fact's author, and never
		/// anybody else's name on the door's lips.
		user: String,
		/// A `modified` second of this box's clock (`super::mark`'s
		/// compromise).
		place: u64,
	},
	/// **A member opened a note** (`docs/notes.md`, "What is new for me"):
	/// one read per (member, note), the value being the `modified` second
	/// that member saw of *that note* — not the id alone, because a chunk
	/// note is edited in place where a tavla node is immutable. Monotone
	/// per note: the fold takes the highest second, and the door refuses
	/// one at or before the held second before it lands, so a re-delivery
	/// and a late arrival fold to the same read.
	///
	/// No `op_id` rides in the body: a read's own name is `(note, second)`
	/// ([`crate::db::fold::op_id`]), and a member cannot open the same note
	/// at the same second twice, so the pair is already unique.
	Read {
		/// The member the read belongs to — the fact's author, and never
		/// anybody else's name on the door's lips.
		user: String,
		/// The note that was opened.
		chunk: ChunkId,
		/// The `modified` second of that note the member saw.
		modified: u64,
	},
}

impl DB {
	/// The write-through: one durable transaction of row changes plus
	/// their ops. A no-op without a spine — the unit tests' DB.
	pub(crate) fn commit(&self, rows: Rows, ops: Vec<Op>, actor: &str) {
		if let Some(spine) = &self.spine {
			spine.commit(rows, ops, actor, true);
		}
	}
}

impl DBData {
	/// Replays one op — the reader's half of the log, on the *stored*
	/// shape. The boot ladder folds an envelope head's Data and then
	/// applies its ops-since through here; [`crate::canon`] does the same
	/// to answer what the writer held. Never writes through — replay is
	/// not a new mutation to journal.
	///
	/// `actor` is the entry's — who made the move — because history names
	/// them, and the op body doesn't carry it twice.
	///
	/// A **base-carrying** write is the writer's own order replayed: it
	/// applies when its base names the value standing there, and when it
	/// doesn't it was a loser — it lands beside the original as a conflict
	/// copy, under the id derived from its own op. That is exactly what the
	/// live box did with it, so an envelope's checkpoint + ops-since fold
	/// back to the writer's state. A set with no base is a create: there
	/// are no words to check it against.
	pub fn apply(&mut self, op: &Op, actor: &str) {
		match op {
			Op::ChunkSet {
				chunk,
				op_id: name,
				base,
			} => {
				let held = self.chunks.iter().find(|c| c.id == chunk.id);
				let applies = match base {
					None => true,
					Some(base) => held
						.is_some_and(|held| *base == common::utils::fnv1a(&held.value).to_string()),
				};
				if applies {
					match self.chunks.iter_mut().find(|c| c.id == chunk.id) {
						Some(held) => {
							// The same step the writer recorded: a replaced value is
							// history, an unchanged one is not
							let was = std::mem::replace(held, (**chunk).clone());
							self.history.supersede(was, chunk, actor);
						},
						None => self.chunks.push((**chunk).clone()),
					}
				} else if base.is_some() {
					// A loser: the write lands beside the original, named by its
					// own op — no merge, and nothing lost (promise 6).
					let copy = conflict::copy_of(chunk, actor, name);
					if !self.chunks.iter().any(|c| c.id == copy.id) {
						self.chunks.push(copy);
					}
				}
			},
			Op::ChunkDel { id, at, base, .. } => {
				let held = self.chunks.iter().find(|c| c.id == *id);
				// The words this delete took are the words it may take: a
				// delete whose base names other words is a loser, not an
				// "anything standing goes".
				let applies =
					held.is_some_and(|held| *base == common::utils::fnv1a(&held.value).to_string());
				if applies && let Some(at_) = self.chunks.iter().position(|c| c.id == *id) {
					let was = self.chunks.remove(at_);
					self.history.delete(was, *at, actor);
					self.history.sweep(*at);
				}
			},
			Op::RingRecord {
				user,
				op_id,
				outcome,
			} => self.ops.record(user, op_id, outcome.clone()),
			Op::Mark { user, place } => {
				self.marks.raise(user, *place);
			},
			Op::Read {
				user,
				chunk,
				modified,
			} => {
				self.reads.raise(user, *chunk, *modified);
			},
		}
	}
}

/// Chunk's [`Schema`]: three state tables, the whole-state [`DBData`]
/// (the checkpoint and canon serde), the [`Op`] vocabulary above.
pub struct ChunkSchema;

impl Schema for ChunkSchema {
	const SERVICE: &'static str = "chunk";
	type Data = DBData;
	type Op = Op;
	type Rows = Rows;

	fn rows_empty(rows: &Rows) -> bool { rows.is_empty() }

	fn apply_rows(txn: &WriteTransaction, rows: &Rows) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut chunks = txn.open_table(CHUNKS).map_err(|e| err(&e))?;
		for id in &rows.chunks_del {
			chunks.remove(id.inner()).map_err(|e| err(&e))?;
		}
		for chunk in &rows.chunks_put {
			chunks
				.insert(chunk.id.inner(), json(chunk)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut ring = txn.open_table(OP_RING).map_err(|e| err(&e))?;
		for (user, row) in &rows.ring_put {
			ring
				.insert(user.as_str(), json(row)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut history = txn.open_table(HISTORY).map_err(|e| err(&e))?;
		for id in &rows.history_del {
			history.remove(id.inner()).map_err(|e| err(&e))?;
		}
		for (id, row) in &rows.history_put {
			history
				.insert(id.inner(), json(row)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut marks = txn.open_table(MARKS).map_err(|e| err(&e))?;
		for (user, place) in &rows.mark_put {
			marks.insert(user.as_str(), *place).map_err(|e| err(&e))?;
		}
		let mut reads = txn.open_table(READS).map_err(|e| err(&e))?;
		for (user, row) in &rows.read_put {
			reads
				.insert(user.as_str(), json(row)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut devices = txn.open_table(DEVICES).map_err(|e| err(&e))?;
		for (device, row) in &rows.device_put {
			devices
				.insert(device.as_str(), json(row)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		Ok(())
	}

	/// The one-time import: every state table written from the ladder's
	/// data, counts verified before returning. A count that doesn't
	/// match aborts the whole transaction — no world
	/// half-adopted, the data intact.
	fn import(txn: &WriteTransaction, data: &DBData) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut chunks = txn.open_table(CHUNKS).map_err(|e| err(&e))?;
		for chunk in &data.chunks {
			chunks
				.insert(chunk.id.inner(), json(chunk)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut ring = txn.open_table(OP_RING).map_err(|e| err(&e))?;
		for (user, row) in data.ops.rows() {
			ring
				.insert(user.as_str(), json(row)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut history = txn.open_table(HISTORY).map_err(|e| err(&e))?;
		for (id, row) in data.history.rows() {
			history
				.insert(id.inner(), json(row)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut marks = txn.open_table(MARKS).map_err(|e| err(&e))?;
		for (user, place) in data.marks.rows() {
			marks.insert(user.as_str(), *place).map_err(|e| err(&e))?;
		}
		let mut reads = txn.open_table(READS).map_err(|e| err(&e))?;
		for (user, row) in data.reads.rows() {
			reads
				.insert(user.as_str(), json(row)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut devices = txn.open_table(DEVICES).map_err(|e| err(&e))?;
		for (device, row) in data.devices.rows() {
			devices
				.insert(device.as_str(), json(row)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let verify = [
			(
				"chunks",
				chunks.len().map_err(|e| err(&e))?,
				data.chunks.len(),
			),
			(
				"op_ring",
				ring.len().map_err(|e| err(&e))?,
				data.ops.rows().len(),
			),
			(
				"history",
				history.len().map_err(|e| err(&e))?,
				data.history.rows().len(),
			),
			(
				"marks",
				marks.len().map_err(|e| err(&e))?,
				data.marks.rows().len(),
			),
			(
				"reads",
				reads.len().map_err(|e| err(&e))?,
				data.reads.rows().len(),
			),
			(
				"devices",
				devices.len().map_err(|e| err(&e))?,
				data.devices.rows().len(),
			),
		];
		for (table, got, expected) in verify {
			if got != expected as u64 {
				return Err(format!(
					"The import lost rows: {table} holds {got}, the data said {expected}."
				));
			}
		}
		Ok(())
	}

	/// Everything back out in [`DBData`]'s shape — one range scan per table.
	/// `DB::from` then rebuilds (links included) whole.
	fn export(txn: &ReadTransaction) -> Result<DBData, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		export_tables(
			txn.open_table(CHUNKS).map_err(|e| err(&e))?,
			txn.open_table(OP_RING).map_err(|e| err(&e))?,
			txn.open_table(HISTORY).map_err(|e| err(&e))?,
			table_or_empty(txn, MARKS).map_err(|e| err(&e))?,
			table_or_empty(txn, READS).map_err(|e| err(&e))?,
			table_or_empty(txn, DEVICES).map_err(|e| err(&e))?,
		)
	}

	fn tables() -> &'static [&'static str] {
		&["chunks", "op_ring", "history", "marks", "reads", "devices"]
	}

	fn table_len(txn: &ReadTransaction, name: &str) -> Result<u64, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		match name {
			"chunks" => txn.open_table(CHUNKS).map_err(|e| err(&e))?.len(),
			"op_ring" => txn.open_table(OP_RING).map_err(|e| err(&e))?.len(),
			"history" => txn.open_table(HISTORY).map_err(|e| err(&e))?.len(),
			"marks" => match table_or_empty(txn, MARKS).map_err(|e| err(&e))? {
				Some(marks) => marks.len(),
				None => Ok(0),
			},
			"reads" => match table_or_empty(txn, READS).map_err(|e| err(&e))? {
				Some(reads) => reads.len(),
				None => Ok(0),
			},
			"devices" => match table_or_empty(txn, DEVICES).map_err(|e| err(&e))? {
				Some(devices) => devices.len(),
				None => Ok(0),
			},
			_ => return Err(format!("chunk has no table named '{name}'")),
		}
		.map_err(|e| err(&e))
	}

	/// `cat <id>`: a note by its quint — or, when the note is gone, its
	/// trash entry — else a user's dedupe ring by name: the things a human
	/// asks a stopped box about.
	fn cat(txn: &ReadTransaction, id: &str) -> Result<Option<serde_json::Value>, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		if let Ok(quint) = id.parse::<ChunkId>() {
			let chunks = txn.open_table(CHUNKS).map_err(|e| err(&e))?;
			if let Some(row) = chunks.get(quint.inner()).map_err(|e| err(&e))? {
				return serde_json::from_slice(row.value())
					.map(Some)
					.map_err(|e| err(&e));
			}
			if let Some(row) = txn
				.open_table(HISTORY)
				.map_err(|e| err(&e))?
				.get(quint.inner())
				.map_err(|e| err(&e))?
			{
				return serde_json::from_slice(row.value())
					.map(Some)
					.map_err(|e| err(&e));
			}
		}
		let ring = txn.open_table(OP_RING).map_err(|e| err(&e))?;
		if let Some(row) = ring.get(id).map_err(|e| err(&e))? {
			return serde_json::from_slice(row.value())
				.map(Some)
				.map_err(|e| err(&e));
		}
		Ok(None)
	}
}

/// [`ChunkSchema::export`]'s walk, over whichever transaction opened the
/// tables: a read transaction's read-only ones, or a write transaction's —
/// which redb opens for reading too, and which [`rows_for`] must use to see
/// the state its own commit is about to replace.
///
/// **`marks` is a table this build added** (#295's member place), so a
/// spine written before it holds none and a *read* transaction can't make
/// one ([`table_or_empty`]): `None` walks nothing, which is a box where
/// nobody has marked anything yet. The write path always has one, because
/// a write transaction creates what it opens.
fn export_tables<C, R, H, M, E, D>(
	chunks: C,
	ring: R,
	history: H,
	marks: Option<M>,
	reads: Option<E>,
	devices: Option<D>,
) -> Result<DBData, String>
where
	C: ReadableTable<u32, &'static [u8]>,
	R: ReadableTable<&'static str, &'static [u8]>,
	H: ReadableTable<u32, &'static [u8]>,
	M: ReadableTable<&'static str, u64>,
	E: ReadableTable<&'static str, &'static [u8]>,
	D: ReadableTable<&'static str, &'static [u8]>,
{
	let err = |e: &dyn std::fmt::Display| e.to_string();
	let mut data = DBData::default();
	for row in chunks.range::<u32>(..).map_err(|e| err(&e))? {
		let (_, v) = row.map_err(|e| err(&e))?;
		data
			.chunks
			.push(serde_json::from_slice(v.value()).map_err(|e| err(&e))?);
	}
	for row in ring.range::<&str>(..).map_err(|e| err(&e))? {
		let (k, v) = row.map_err(|e| err(&e))?;
		data.ops.set_row(
			k.value().to_owned(),
			serde_json::from_slice(v.value()).map_err(|e| err(&e))?,
		);
	}
	for row in history.range::<u32>(..).map_err(|e| err(&e))? {
		let (k, v) = row.map_err(|e| err(&e))?;
		data.history.set_row(
			ChunkId::from(k.value()),
			serde_json::from_slice(v.value()).map_err(|e| err(&e))?,
		);
	}
	if let Some(marks) = marks {
		for row in marks.range::<&str>(..).map_err(|e| err(&e))? {
			let (k, v) = row.map_err(|e| err(&e))?;
			data.marks.set_row(k.value().to_owned(), v.value());
		}
	}
	if let Some(reads) = reads {
		for row in reads.range::<&str>(..).map_err(|e| err(&e))? {
			let (k, v) = row.map_err(|e| err(&e))?;
			data.reads.set_row(
				k.value().to_owned(),
				serde_json::from_slice(v.value()).map_err(|e| err(&e))?,
			);
		}
	}
	if let Some(devices) = devices {
		for row in devices.range::<&str>(..).map_err(|e| err(&e))? {
			let (k, v) = row.map_err(|e| err(&e))?;
			data.devices.set_row(
				k.value().to_owned(),
				serde_json::from_slice(v.value()).map_err(|e| err(&e))?,
			);
		}
	}
	Ok(data)
}

/// [`ChunkSchema::export`] against a write transaction — what [`rows_for`]
/// reads the pre-write rows with.
fn export_txn(txn: &WriteTransaction) -> Result<DBData, String> {
	let err = |e: &dyn std::fmt::Display| e.to_string();
	export_tables(
		txn.open_table(CHUNKS).map_err(|e| err(&e))?,
		txn.open_table(OP_RING).map_err(|e| err(&e))?,
		txn.open_table(HISTORY).map_err(|e| err(&e))?,
		Some(txn.open_table(MARKS).map_err(|e| err(&e))?),
		Some(txn.open_table(READS).map_err(|e| err(&e))?),
		Some(txn.open_table(DEVICES).map_err(|e| err(&e))?),
	)
}

/// The whole spine as [`DBData`] JSON — a stopped box's state, whole.
/// Needs the box stopped: redb holds its file exclusively.
pub fn export_json(path: &Path) -> Result<serde_json::Value, String> {
	common::spine::export_json::<ChunkSchema>(path)
}

/// **Writes the fold back into the state tables** — the repair half of
/// "the log is the truth, the rows are its cache" (`docs/replication.md`,
/// "The engine"). A union receiver does not call this: its rows land in
/// the same transaction as its facts ([`Spine::union_facts_with`],
/// [`adopt_facts`]). This is the repair entry point for the day the rows
/// and the log disagree.
///
/// **Only the ids this spine's log can speak for are touched.** For every
/// id a fact names, the main row and the history row come from `data`, and
/// the copies the fold derives replace whatever copy rows sat beside it.
/// A row no fact can account for — a note a pool-head import carried in,
/// whose facts live in the head's log and not this box's — is left exactly
/// as it was: a fold over a partial log must not delete state it cannot
/// reproduce. The ring rows of
/// users with [`Op::RingRecord`] facts are restated the same way (there is
/// no ring delete; a row no fact names stays, which is the conservative
/// direction for dedupe memory).
///
/// Answers how many row changes were written. Idempotent: materializing
/// the same fold twice is one commit of the same rows.
pub fn materialize(spine: &Spine, data: &DBData) -> Result<usize, String> {
	let facts = spine.facts();
	if facts.is_empty() {
		return Ok(0);
	}
	let (ids, users, marked, read) = spoken_for(facts.iter().map(|fact| &fact.op));
	let current = spine.export()?;
	let rows = rows_against(&ids, &users, &marked, &read, data, &current);
	let touched = rows.touched();
	spine.try_commit(rows, vec![], ChunkSchema::SERVICE, true)?;
	Ok(touched)
}

/// The ids, users and members this log's facts can speak for — the only
/// rows a fold may touch. Takes ops rather than facts because the union
/// receiver reads them from a write transaction ([`rows_for`]) and the
/// repair path from [`Spine::facts`].
fn spoken_for<'a>(
	ops: impl Iterator<Item = &'a Op>,
) -> (
	BTreeSet<ChunkId>,
	BTreeSet<String>,
	BTreeSet<String>,
	BTreeSet<String>,
) {
	let mut ids: BTreeSet<ChunkId> = BTreeSet::new();
	let mut users: BTreeSet<String> = BTreeSet::new();
	let mut marked: BTreeSet<String> = BTreeSet::new();
	let mut read: BTreeSet<String> = BTreeSet::new();
	for op in ops {
		match op {
			Op::ChunkSet { chunk, .. } => {
				ids.insert(chunk.id);
			},
			Op::ChunkDel { id, .. } => {
				ids.insert(*id);
			},
			Op::RingRecord { user, .. } => {
				users.insert(user.clone());
			},
			Op::Mark { user, .. } => {
				marked.insert(user.clone());
			},
			Op::Read { user, .. } => {
				read.insert(user.clone());
			},
		}
	}
	(ids, users, marked, read)
}

/// The row diff that makes the state tables say what `data` says, against
/// the rows `current` holds. One builder for the repair path
/// ([`materialize`]) and the union receiver's transaction ([`rows_for`]),
/// so the two can never disagree about which rows a fold owns.
fn rows_against(
	ids: &BTreeSet<ChunkId>,
	users: &BTreeSet<String>,
	marked: &BTreeSet<String>,
	read: &BTreeSet<String>,
	data: &DBData,
	current: &DBData,
) -> Rows {
	// Copy rows the last materialize left beside a fact-backed id: named
	// for that id, but not themselves fact-backed (a fact behind a copy
	// keeps it through its own id below).
	let mut stale: std::collections::BTreeMap<ChunkId, Vec<ChunkId>> = Default::default();
	for chunk in &current.chunks {
		if ids.contains(&chunk.id) {
			continue;
		}
		if let Some(original) = DBChunk::from(chunk.clone())
			.get_prop::<String>(CONFLICT_OF)
			.and_then(|v| v.parse::<ChunkId>().ok())
		{
			stale.entry(original).or_default().push(chunk.id);
		}
	}

	let mut rows = Rows::default();
	for id in ids {
		rows.chunks_del.push(*id);
		rows.history_del.push(*id);
		if let Some(chunk) = data.chunks.iter().find(|c| c.id == *id) {
			rows.chunks_put.push(chunk.clone());
		}
		if let Some(row) = data.history.row(*id) {
			rows.history_put.push((*id, row.clone()));
		}
		for gone in stale.get(id).into_iter().flatten() {
			if !ids.contains(gone) {
				rows.chunks_del.push(*gone);
			}
		}
		for copy in data.chunks.iter().filter(|c| {
			!ids.contains(&c.id)
				&& DBChunk::from((*c).clone())
					.get_prop::<String>(CONFLICT_OF)
					.and_then(|v| v.parse::<ChunkId>().ok())
					== Some(*id)
		}) {
			rows.chunks_del.push(copy.id);
			rows.chunks_put.push(copy.clone());
		}
	}
	for user in users {
		if let Some(row) = data.ops.row(user) {
			rows.ring_put.push((user.clone(), row.clone()));
		}
	}
	// A mark is monotone, so its row is only ever restated — there is no
	// mark delete to compute here.
	for user in marked {
		if let Some(place) = data.marks.get(user) {
			rows.mark_put.push((user.clone(), place));
		}
	}
	// A read only advances too: restate the member's whole row, never
	// delete it.
	for user in read {
		if let Some(row) = data.reads.of(user) {
			rows.read_put.push((user.clone(), row.clone()));
		}
	}
	rows
}

/// [`Spine::union_facts_with`]'s rows half: the same diff [`materialize`]
/// builds, off the transaction's own tables — the rows as they stand before
/// `apply_rows`, and the log as the transaction made it, the fresh facts
/// already in it. The ids come from the whole log, not only the new
/// arrivals: a fact that landed in an earlier cargo still speaks for its
/// rows.
fn rows_for(
	txn: &WriteTransaction,
	_fresh: &[Fact<Op>],
	data: &DBData,
) -> Result<Rows, String> {
	let entries = Spine::oplog_since_txn(txn, 0, usize::MAX)?;
	let (ids, users, marked, read) = spoken_for(entries.iter().map(|entry| &entry.op));
	let current = export_txn(txn)?;
	Ok(rows_against(&ids, &users, &marked, &read, data, &current))
}

/// **The union receiver's one call**: adopt the facts, fold them, and make
/// the rows say what the fold says — one durable transaction
/// ([`Spine::union_facts_with`]), so a crash can no longer leave rows
/// behind the log boot trusts. Answers how many facts were new and the
/// state the whole log now folds to.
pub fn adopt_facts(spine: &Spine, facts: &[Fact<Op>]) -> Result<(usize, DBData), String> {
	spine.union_facts_with(facts, rows_for)
}

/// The in-memory state a union receiver swaps in after its one
/// transaction: the rows exactly as redb now holds them — [`load`]'s shape,
/// plus the rows no fact can speak for, which the fold alone doesn't hold.
pub fn reload(spine: &Arc<Spine>) -> Result<DB, String> {
	let data = spine.export()?;
	let mut db = DB::from(data);
	db.spine = Some(spine.clone());
	Ok(db)
}

/// chunk's boot: the spine when it holds a world, the recovery ladder
/// (pool head → empty) imported once when it doesn't.
pub fn boot(conf: &'static Conf) -> DB {
	let path = path(conf);
	let (spine, _) = open_signed::<ChunkSchema>(&path);
	if spine.has_world() {
		load(spine)
	} else {
		let (mut db, marks) = ladder(conf);
		adopt_with_marks(&mut db, spine, marks);
		db
	}
}

/// Second boot onward: the spine is the truth, loaded whole into the
/// in-memory shape `DB::from` builds — links and all.
pub fn load(spine: Spine) -> DB {
	let data = spine
		.export()
		.unwrap_or_else(|e| panic!("Couldn't read the spine back: {e}"));
	info!(
		"The spine is the truth: {} chunk(s), op-log at seq {}.",
		data.chunks.len(),
		spine.oplog_end()
	);
	let mut db = DB::from(data);
	db.spine = Some(Arc::new(spine));
	// The window moves with the clock even while nobody writes: whatever
	// it no longer covers goes now, rows and all — no op, a sweep isn't a
	// move anyone made
	let swept = db.history.sweep(common::utils::get_secs());
	if !swept.is_empty() {
		let mut rows = Rows::default();
		db.restate_history(&mut rows, swept);
		db.commit(rows, vec![], ChunkSchema::SERVICE);
	}
	db
}

/// First boot: whatever the recovery ladder found goes into the spine in
/// one transaction, counts verified before the commit, and the ladder is
/// never read again.
pub fn adopt(db: &mut DB, spine: Spine) { adopt_with_marks(db, spine, Marks::default()); }

/// [`adopt`] with the coverage a restored pool head advertised. The marks
/// are seeded **last** (auth's `adopt_data` is the shape): the import's own
/// facts are a fresh count, and seeding the difference keeps this box's
/// next seal from being refused as a rewind against the high-water it
/// already published.
fn adopt_with_marks(db: &mut DB, spine: Spine, marks: Marks) {
	// A caller that builds a spine here rather than through [`boot`] — the
	// tests — gets the box key installed the same way, so the re-imported
	// log's next ops are signed.
	sign_facts(&spine);
	let data = DBData::from(&*db);
	spine
		.import(&data)
		.unwrap_or_else(|e| panic!("Couldn't import the recovered data into the spine: {e}"));
	info!(
		"Imported the recovered data into the spine ({} chunk(s), counts verified) — redb is \
		 the truth now.",
		data.chunks.len()
	);
	if !marks.is_empty() {
		spine
			.seed_marks(&marks)
			.unwrap_or_else(|e| panic!("Couldn't seed the restored marks: {e}"));
	}
	db.spine = Some(Arc::new(spine));
}

/// The recovery ladder ([`common::spine::boot::ladder_with_marks`]),
/// chunk-shaped: whatever Data it found, plus an envelope head's ops-since
/// replayed through [`DBData::apply`], and the head's marks for the import
/// to seed.
fn ladder(conf: &'static Conf) -> (DB, Marks) {
	let (mut data, ops, marks) =
		common::spine::boot::ladder_with_marks::<ChunkSchema>(conf);
	for entry in &ops {
		data.apply(&entry.op, &entry.actor);
	}
	(DB::from(data), marks)
}

#[cfg(test)]
mod tests {
	use std::collections::HashSet;

	use common::test_env::TmpDir;
	use serde_json::{Value, json};

	use super::*;
	use crate::db::ops::{OpOutcome, Outcome};

	fn tmp(test: &str) -> TmpDir { TmpDir::new("chunk_spine", test) }

	fn spine_at(dir: &Path) -> Spine { Spine::open(&dir.join("chunk.spine.redb")).unwrap() }

	fn outcome() -> OpOutcome {
		OpOutcome {
			outcome: Outcome::Applied,
			id: "lusab_babad".parse().unwrap(),
			conflict_id: None,
			seq: Some(7),
			staged: false,
		}
	}

	/// The whole DB as one comparable value: [`DBData`]'s JSON, chunks
	/// sorted by id so a Vec built in op order compares against one built
	/// off the `BTreeMap`.
	fn canonical(data: &DBData) -> Value {
		let mut v = serde_json::to_value(data).unwrap();
		if let Some(arr) = v.get_mut("chunks").and_then(Value::as_array_mut) {
			arr.sort_by_key(|c| c.get("id").and_then(Value::as_str).map(str::to_owned));
		}
		v
	}

	fn ids_of(db: &DB, user: &str) -> Vec<super::ChunkId> {
		db.get_chunks(user).iter().map(|c| c.chunk().id).collect()
	}

	/// The first-boot gate, in-crate: the data the recovery ladder found —
	/// round-tripped through the shape a checkpoint carries, ring row
	/// included — imports in one transaction; [`Spine::has_world`] says redb
	/// is the truth; the second boot reads the spine and never the ladder.
	#[test]
	fn the_ladders_data_imports_once_then_the_spine_is_the_truth() {
		let dir = tmp("import");

		// The world the ladder hands over, whole
		let mut old = DB::default();
		old
			.set_chunk("# Packing list\ntent".into(), "john")
			.unwrap();
		old
			.set_chunk("# Notes\nshare: nina r".into(), "john")
			.unwrap();
		old.op_record("anna", "babab_dabab", outcome());
		let world = serde_json::to_string(&old).unwrap();

		// First boot: the ladder's parse, then the one-time import
		let mut db: DB = serde_json::from_str(&world).unwrap();
		let spine = spine_at(&dir);
		assert!(!spine.has_world(), "a fresh spine holds no world");
		adopt(&mut db, spine);
		let before = canonical(&DBData::from(&db));
		// redb holds its file exclusively — the reboot needs it back
		drop(db);

		// Second boot: the world is what skips the import
		let spine = spine_at(&dir);
		assert!(spine.has_world(), "redb is the truth now, and says so");
		let db = load(spine);
		assert_eq!(
			canonical(&DBData::from(&db)),
			before,
			"everything rode the transplant"
		);
		assert_eq!(
			db.op_seen("anna", "babab_dabab"),
			Some(outcome()),
			"the ring row rode too — a restored owner still refuses to double-apply"
		);

		// …and a mutation after the load writes through like any other —
		// an edit's step back included, in the `history` table beside it
		let mut db = db;
		db.set_chunk("# After the transplant\n".into(), "nina")
			.unwrap();
		// Hers, not the one john shares with her — the listing's order is
		// nobody's promise
		let edited = db
			.get_chunks("nina")
			.iter()
			.map(|c| c.chunk().clone())
			.find(|c| c.owner == "nina")
			.map(|c| c.id)
			.unwrap();
		db.set_chunk(
			(edited, "# After the transplant\nand an edit").into(),
			"nina",
		)
		.unwrap();
		db.op_record("nina", "dabab_babab", outcome());
		let again = canonical(&DBData::from(&db));
		drop(db);
		let reloaded = load(spine_at(&dir));
		assert_eq!(canonical(&DBData::from(&reloaded)), again);
		assert!(reloaded.op_seen("nina", "dabab_babab").is_some());
		let steps = reloaded.history(edited, "nina").unwrap();
		assert_eq!(steps.len(), 1, "the step back survived the reboot");
		assert_eq!(steps[0].was.value, "# After the transplant\n");
		let ls = reloaded.spine().unwrap().ls().unwrap();
		assert!(
			ls.contains(&("history".to_string(), 1)),
			"one row, the edited note's: {ls:?}"
		);

		// The same boot machinery, one rung higher: a restore off a pool head.
		restored_box_seals_over_the_head_it_came_from();
	}

	/// The op-log's promise: the ops a writer journaled, replayed into a
	/// fresh Data, are the writer's state — ring included — which is what
	/// makes a checkpoint+ops pool head recoverable.
	#[test]
	fn mutations_replay_from_the_op_log_to_the_same_state() {
		let dir = tmp("replay");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));

		// One of everything the log records: create, edit, ring, delete
		db.set_chunk("# Todo\n".into(), "nina").unwrap();
		db.set_chunk("# Doomed\n".into(), "nina").unwrap();
		// Ids are minted at random, so pick by value rather than by order
		let edited = ids_of(&db, "nina")
			.into_iter()
			.find(|id| db.get_chunk_(*id).unwrap().chunk().value == "# Todo\n")
			.unwrap();
		db.set_chunk((edited, "# Todo\nbuy a tent").into(), "nina")
			.unwrap();
		db.op_record("nina", "babab_dabab", outcome());
		db.op_record("anna", "lusab_babad", outcome());
		assert!(
			db.read_note("nina", edited, 123),
			"a read rides the log like any other fact"
		);
		let doomed = ids_of(&db, "nina")
			.into_iter()
			.find(|id| *id != edited)
			.unwrap();
		db.del_chunk(HashSet::from([doomed]), "nina").unwrap();

		let ops = db.spine().unwrap().oplog_since(0, usize::MAX);
		assert!(!ops.is_empty());
		assert!(
			ops.iter().any(|e| e.actor == "nina"),
			"actors ride the entries"
		);

		let mut fresh = DBData::default();
		for entry in &ops {
			fresh.apply(&entry.op, &entry.actor);
		}
		assert_eq!(
			canonical(&fresh),
			canonical(&DBData::from(&db)),
			"the log replays to the writer's state"
		);
		// History has no op of its own: it is a fold of the edit and the
		// delete above, and the fold names who moved
		assert!(!fresh.history.is_empty(), "the replay folded history too");
		let step = fresh.history.steps(doomed).next().unwrap();
		assert_eq!(step.was.value, "# Doomed\n");
		assert_eq!(step.by, "nina");
		assert_eq!(
			fresh.history.steps(edited).next().unwrap().was.value,
			"# Todo\n"
		);
	}

	/// A note's bytes under `id`, in the format of record — line 1, a body,
	/// and a block that names the note's own id ([`crate::test_env::note`])
	fn v2(id: ChunkId, body: &str) -> String {
		crate::test_env::note("Notes")
			.under(id)
			.body(&format!("{body}\n"))
			.value()
	}

	fn chunk_fact(
		author: &str,
		op_id: &str,
		id: ChunkId,
		value: &str,
		base: Option<String>,
	) -> Fact<Op> {
		Fact::new(author, Op::ChunkSet {
			chunk: Box::new(Chunk {
				id,
				value: value.into(),
				owner: author.into(),
				created: 1,
				modified: 2,
			}),
			op_id: op_id.into(),
			base,
		})
	}

	/// **A read that does not move writes no fact.** The monotone check is
	/// [`Reads::raise`](super::super::mark::Reads::raise)'s, not the door's,
	/// so the fold holds the same rule a replay walks through; the fact
	/// follows only on a move, and a re-delivery costs a lookup.
	#[test]
	fn a_read_that_does_not_move_writes_no_fact() {
		let dir = tmp("read_noop");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));
		let fixture = crate::test_env::note("Notes");
		let id = fixture.id();
		db.set_chunk(fixture.chunk("anna"), "anna").unwrap();
		let spine = db.spine().unwrap();
		let before = spine.oplog_end();

		assert!(db.read_note("anna", id, 100), "the first read lands");
		assert_eq!(spine.oplog_end(), before + 1, "a move is one fact");
		assert!(
			!db.read_note("anna", id, 100),
			"the second already held is a no-op"
		);
		assert_eq!(spine.oplog_end(), before + 1, "a no-op writes no fact");
		assert!(!db.read_note("anna", id, 50), "a rewind is a no-op");
		assert_eq!(spine.oplog_end(), before + 1);

		// …and the read it wrote rides the spine back on the next boot.
		drop(spine);
		drop(db);
		let reloaded = load(spine_at(&dir));
		assert_eq!(
			reloaded
				.reads_of("anna")
				.and_then(|r| r.get(&id.to_quint()).copied()),
			Some(100),
			"the read rode the spine"
		);
	}

	/// **The new `reads` table is read as empty on a spine that predates it**
	/// — the [`table_or_empty`] path. A live spine written before this build
	/// holds no `reads`, and a *read* transaction cannot create one; the box
	/// must boot and answer "nothing read" rather than panic (the class of
	/// bug `7d64a046` fixed for `marks`).
	#[test]
	fn a_spine_without_its_reads_table_reads_them_as_empty() {
		let dir = tmp("no_reads");
		let path = dir.join("chunk.spine.redb");
		// A spine this build already had, minus `reads`.
		{
			let db = redb::Database::create(&path).unwrap();
			let txn = db.begin_write().unwrap();
			txn.open_table(CHUNKS).unwrap();
			txn.open_table(OP_RING).unwrap();
			txn.open_table(HISTORY).unwrap();
			txn.open_table(MARKS).unwrap();
			txn.commit().unwrap();
		}
		let spine = Spine::open(&path).unwrap();
		let data = spine.export().expect("a missing `reads` is zero rows");
		assert!(data.reads.is_empty(), "an absent table reads as no rows");
		assert_eq!(
			spine.ls().unwrap().into_iter().find(|(n, _)| n == "reads"),
			Some(("reads".to_string(), 0)),
			"`ls` counts it zero, not a failure"
		);
	}

	/// **The new `devices` table is read as empty on a spine that predates it**
	/// — the same [`table_or_empty`] path as `reads`: a box written before the
	/// device facts existed must boot with no names and no pins rather than
	/// refuse its own spine (`docs/persistence.md`, "The room's durable facts").
	#[test]
	fn a_spine_without_its_devices_table_reads_them_as_empty() {
		let dir = tmp("no_devices");
		let path = dir.join("chunk.spine.redb");
		// A spine this build already had, minus `devices`.
		{
			let db = redb::Database::create(&path).unwrap();
			let txn = db.begin_write().unwrap();
			txn.open_table(CHUNKS).unwrap();
			txn.open_table(OP_RING).unwrap();
			txn.open_table(HISTORY).unwrap();
			txn.open_table(MARKS).unwrap();
			txn.open_table(READS).unwrap();
			txn.commit().unwrap();
		}
		let spine = Spine::open(&path).unwrap();
		let data = spine.export().expect("a missing `devices` is zero rows");
		assert!(data.devices.is_empty(), "an absent table reads as no rows");
		assert_eq!(
			spine
				.ls()
				.unwrap()
				.into_iter()
				.find(|(n, _)| n == "devices"),
			Some(("devices".to_string(), 0)),
			"`ls` counts it zero, not a failure"
		);
		assert!(
			load(spine).cues.devices().is_empty(),
			"and the box boots with no device facts"
		);
	}

	/// **The `history` table is part of the shape a current box writes.**
	/// Every import and every commit opens all three tables, so a spine
	/// holding the other two and not this one is not a spine this build
	/// made — and its rows are not read as an empty window.
	#[test]
	fn a_spine_without_its_history_table_is_not_read() {
		let dir = tmp("no_history");
		let path = dir.join("chunk.spine.redb");
		// A spine from before the window existed: both state tables this
		// build already had, and no `history`.
		{
			let db = redb::Database::create(&path).unwrap();
			let txn = db.begin_write().unwrap();
			{
				let id: ChunkId = "lusab_babad".parse().unwrap();
				let chunk = Chunk {
					id,
					value: v2(id, "note"),
					owner: "john".into(),
					created: 1,
					modified: 2,
				};
				let mut chunks = txn.open_table(CHUNKS).unwrap();
				chunks
					.insert(id.inner(), json(&chunk).unwrap().as_slice())
					.unwrap();
				txn.open_table(OP_RING).unwrap();
			}
			txn.commit().unwrap();
		}

		let spine = Spine::open(&path).unwrap();
		assert!(
			spine.export().is_err(),
			"the rows of a spine with no history table are not read"
		);
		assert!(
			spine.ls().is_err(),
			"and the table list says it is not this build's shape"
		);
	}

	/// **The stored op shape has no optional half.** Every entry a current
	/// box writes names its own op; a delete also names the clock and the
	/// words it took. An entry missing one of those is a shape no current
	/// writer produces — there is nothing to read it as.
	#[test]
	fn an_op_missing_its_own_fields_is_not_read() {
		let id: ChunkId = "lusab_babad".parse().unwrap();
		let chunk = Chunk {
			id,
			value: v2(id, "note"),
			owner: "john".into(),
			created: 1,
			modified: 2,
		};

		// No op id: the fact has no identity, so the entry has no reader.
		let mut nameless = json!({"op": "chunk_set", "chunk": chunk, "op_id": "babab_dabab"});
		nameless.as_object_mut().unwrap().remove("op_id");
		assert!(
			serde_json::from_value::<Op>(nameless).is_err(),
			"an entry with no op id is not read"
		);

		// A create names no base — that one a box writes today, and reads.
		let create = json!({"op": "chunk_set", "chunk": chunk, "op_id": "babab_dabab"});
		assert!(matches!(
			serde_json::from_value::<Op>(create).unwrap(),
			Op::ChunkSet { base: None, .. }
		));

		// A delete names all three, or it is not a delete this build wrote.
		let del = json!({
			"op": "chunk_del", "id": id, "owner": "john", "at": 7,
			"op_id": "babab_dabab", "base": "deadbeef"
		});
		for gone in ["at", "op_id", "base"] {
			let mut torn = del.clone();
			torn.as_object_mut().unwrap().remove(gone);
			assert!(
				serde_json::from_value::<Op>(torn).is_err(),
				"a delete with no {gone} is not read"
			);
		}
	}

	/// **The fold is the authority for replicated state.** Two spines adopt
	/// the same facts in different orders; `adopt_facts` folds and
	/// materializes on each, and the rows come out identical — arrival order
	/// chose nothing. A row no fact can speak for survives: an imported row
	/// is not deleted by a fold that never saw it.
	#[test]
	fn adopting_facts_materializes_the_fold_whatever_the_order() {
		let (dir_a, dir_b) = (tmp("adopt_a"), tmp("adopt_b"));
		let (a, b) = (spine_at(&dir_a), spine_at(&dir_b));
		// A row with no fact behind it — the shape a pool-head import leaves —
		// on both boxes.
		let factless: ChunkId = "dabab_babab".parse().unwrap();
		let mut old = DBData::default();
		old.chunks.push(Chunk {
			id: factless,
			value: v2(factless, "untouched"),
			owner: "john".into(),
			created: 1,
			modified: 1,
		});
		a.import(&old).unwrap();
		b.import(&old).unwrap();

		let id: ChunkId = "lusab_babad".parse().unwrap();
		let base = common::utils::fnv1a(&v2(id, "seed")).to_string();
		let seed = chunk_fact("anna", "babab_babab", id, &v2(id, "seed"), None);
		let anna = chunk_fact(
			"anna",
			"kajad_babab",
			id,
			&v2(id, "anna's"),
			Some(base.clone()),
		);
		let john = chunk_fact("john", "lusab_babad", id, &v2(id, "john's"), Some(base));

		// The same set, two arrival orders.
		let (landed_a, _) =
			adopt_facts(&a, &[seed.clone(), anna.clone(), john.clone()]).unwrap();
		let (landed_b, _) =
			adopt_facts(&b, &[john.clone(), anna.clone(), seed.clone()]).unwrap();
		assert_eq!((landed_a, landed_b), (3, 3), "every fact was new to each");
		assert_eq!(
			a.facts().len(),
			b.facts().len(),
			"the logs hold the same set"
		);

		let (ra, rb) = (
			serde_json::to_value(a.export().unwrap()).unwrap(),
			serde_json::to_value(b.export().unwrap()).unwrap(),
		);
		assert_eq!(ra, rb, "arrival order never chose the rows");
		// The rows the log can speak for are the fold's, exactly; the one
		// factless row rides beside them untouched.
		let folded = serde_json::to_value(a.fold()).unwrap();
		let fold_chunks = folded["chunks"].as_array().unwrap();
		let on_disk = ra["chunks"].as_array().unwrap();
		for chunk in fold_chunks {
			assert!(on_disk.contains(chunk), "a folded row is missing: {chunk}");
		}
		assert_eq!(
			on_disk.len(),
			fold_chunks.len() + 1,
			"the factless row survives"
		);

		// Exactly one copy, named by the losing op; the untouched row rode
		// through the repair as it was.
		let copies: Vec<_> = a
			.export()
			.unwrap()
			.chunks
			.into_iter()
			.filter(|c| {
				DBChunk::from(c.clone())
					.get_prop::<String>(CONFLICT_OF)
					.as_deref()
					== Some(id.to_quint().as_str())
			})
			.collect();
		assert_eq!(copies.len(), 1, "exactly one copy");
		assert_eq!(
			copies[0].id,
			conflict::conflict_id(id, "john", "lusab_babad")
		);
		assert!(copies[0].value.contains("john's"));
		assert!(
			ra["chunks"]
				.as_array()
				.unwrap()
				.iter()
				.any(|c| c["id"] == "dabab_babab".parse::<ChunkId>().unwrap().to_quint())
		);

		// Idempotent, twice over.
		let before = a.oplog_end();
		let (again, _) = adopt_facts(&a, &[seed, anna, john]).unwrap();
		assert_eq!(again, 0, "a fact already held is not adopted twice");
		assert_eq!(a.oplog_end(), before);
		assert_eq!(
			serde_json::to_value(a.export().unwrap()).unwrap(),
			ra,
			"re-materializing changes nothing"
		);
	}

	/// **The settling cell for Q2** (`the 2026-09-11 review`). A
	/// box restores from a pool head, keeps that pool's `high.json`, commits
	/// one fact and seals: its own seal must land. Without the head's marks
	/// seeded ([`Spine::seed_marks`]), the new head names anna's count below
	/// the stored high-water and the pool refuses it as a rewind — the very
	/// self-refusal the seed exists to prevent.
	///
	/// It runs inside [`the_ladders_data_imports_once_then_the_spine_is_the_truth`]
	/// rather than as a test of its own: the process pool is opened once off
	/// the home (`common::init::pool`), the first deref deciding it for the
	/// whole process, so the scenario has to own the home before it — and the
	/// parent it rides leaves that to here. (The fixed test-devices fixture
	/// that once also forced the nesting is per-process since 2026-09-12; the
	/// pool latch is why it still rides.)
	fn restored_box_seals_over_the_head_it_came_from() {
		use common::{conf::Conf, spine::seal::Sealer, utils::get_secs};
		use pool::{Budget, head::Applied};

		let dir = tmp("restore_seal");
		// The home first: the pool, its `family.k`/`node.k` and the spine this
		// box restores into are all names under it, and `common::init::pool`
		// reads them once for the whole process. Nextest runs one test per
		// process, so nothing here leaks.
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("TALEBOX_DATA", dir.path()) };
		let pool = common::init::pool().expect("a throwaway pool opens");

		// The world that gets restored: anna's two notes, sealed as a
		// checkpoint head that advertises her coverage. `high.json` keeps it.
		{
			let mut writer = DB::default();
			let writer_spine = Spine::open(&dir.join("writer.redb")).unwrap();
			adopt(&mut writer, writer_spine);
			writer.set_chunk("# Note\nfirst".into(), "anna").unwrap();
			writer
				.set_chunk("# Note two\nsecond".into(), "anna")
				.unwrap();
			let mut sealer = Sealer::new(writer.spine().unwrap());
			let marks = sealer.marks();
			assert_eq!(marks.get("anna"), 2, "two facts, one author");
			pool
				.snapshot_reader_with(
					"chunk",
					&sealer.envelope(get_secs()).unwrap()[..],
					&Budget::default(),
					Applied::default().with_marks(marks),
				)
				.unwrap();
		}

		// The restore: no local world, no redb — the head and `high.json` stand.
		// The path in it is the home's own (`home::spine("chunk")`), which is
		// `dir` above.
		let conf: &'static Conf = Box::leak(Box::new(Conf::resolve_from("chunk", |_| None)));
		let mut restored = boot(conf);

		// One new fact, sealed under the same high-water. On a restore that
		// dropped the head's marks the spine's own marks come out behind the
		// head's claim, and this seal is refused as a rewind — the exact
		// self-refusal `Spine::seed_marks` exists to prevent.
		restored
			.set_chunk("# Note three\nthird".into(), "anna")
			.unwrap();
		let spine = restored.spine().unwrap();
		let mut sealer = Sealer::new(spine.clone());
		let marks = sealer.marks();
		pool
			.snapshot_reader_with(
				"chunk",
				&sealer.envelope(get_secs()).unwrap()[..],
				&Budget::default(),
				Applied::default().with_marks(marks.clone()),
			)
			.expect("the restored box's own seal must not be refused as a rewind");
		assert_eq!(
			marks.get("anna"),
			3,
			"the head's two facts, then the one this box committed"
		);
	}
}
