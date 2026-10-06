//! The spine (docs/persistence.md): redb as a service's truth on disk,
//! behind that service's existing in-memory API.
//!
//! Extracted from kurji's spine — the built reference (docs/anchor.md,
//! M0b) — because the container is the same for every service: rows +
//! config + op-log, write-through per mutation, a one-time verified
//! import, two-speed durability. What varies is the [`Schema`]: the state
//! tables, the savefile shape, the op vocabulary.
//!
//! **The shape is write-through.** The hot indexes stay in memory; every
//! mutation commits its rows here, plus its ops into the op-log, in one
//! transaction.
//!
//! **Durability is two-speed.** Rare, precious commits fsync immediately.
//! Batched hot paths commit with [`Durability::None`] (atomic,
//! crash-consistent, not yet synced) and a door ends its request with one
//! [`Spine::barrier`]: one fsync per request, never one per record, and
//! nothing is acknowledged to a client before it is durable.
//!
//! **The CLI door is the API's forcing function** (docs/persistence.md):
//! a stopped box answers `ls` / `cat <id>` / `oplog tail` / `export` /
//! `verify` / `compact` off exactly what this module exposes, for any
//! `Spine<S>`.
//!
//! The core owns three tables — `config` (`&str → &[u8]`, JSON values),
//! `oplog` (`u64 → &[u8]`) and `base` (one row: the newest checkpoint's
//! fold) — and four of config's keys: `oplog_next_seq`, `checkpoints`,
//! `base`, and `oplog_marks_dropped` (the marks a trim has taken out of
//! the log, so [`Spine::marks`] only ever rises). A service's own policy
//! keys ride the same config table through
//! [`Spine::config_get`]/[`Spine::config_put`].
//!
//! **And under replication the log is the truth.** [`facts`] exposes the
//! op-log as a set of immutable, union-able [`Fact`]s and a schema's fold
//! as a pure function of them (`docs/replication.md`); the write-through
//! rows above remain the fold's cache. A schema opts in with [`Fold`], and
//! a spine with a box key ([`Spine::sign_facts_with`]) mints every fact
//! with the committing node's [`Proof`].

use std::{
	collections::BTreeMap,
	marker::PhantomData,
	path::Path,
	sync::{
		Mutex,
		atomic::{AtomicU64, Ordering},
	},
};

use log::error;
use pool::head::Marks;
use redb::{
	Database, Durability, ReadTransaction, ReadableDatabase, ReadableTable,
	ReadableTableMetadata, TableDefinition, TableHandle, WriteTransaction,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
	conf::Conf,
	utils::{MutexRecover, get_secs},
};

pub mod boot;
pub mod config;
pub mod facts;
pub mod notes;
pub mod seal;
pub mod tally;
#[cfg(test)]
pub(crate) mod toy;

pub use boot::ladder;
pub use facts::{Fact, FactKey, Fold, Proof, admit_fact, cargo_json};

/// The scalars: the op-log's next seq, the checkpoint list, plus the
/// service's own policy keys.
const CONFIG: TableDefinition<&str, &[u8]> = TableDefinition::new("config");
/// `seq → OpEntry` (JSON) — the op-log.
const OPLOG: TableDefinition<u64, &[u8]> = TableDefinition::new("oplog");
/// One row: the newest checkpoint's fold, at the cut it was taken at — the
/// durable base a trim behind that cut may drop facts against
/// ([`Spine::install_base`], [`Spine::fold_txn`]). Written only by a seal
/// lane whose schema folds over a base ([`Fold::fold_over`]), so a schema
/// that cannot fold keeps its facts instead of losing them.
const BASE: TableDefinition<&str, &[u8]> = TableDefinition::new("base");

const K_NEXT_SEQ: &str = "oplog_next_seq";
const K_CHECKPOINTS: &str = "checkpoints";
/// The [`BASE`] table's one row.
const K_BASE: &str = "base";
/// Per-author counts of facts a trim has taken out of the log — the base
/// [`Spine::marks`] adds the log's own count to, so a mark does not fall
/// when the front of the log goes (docs/persistence.md, "Checkpoints, deltas, trim").
const K_MARKS_DROPPED: &str = "oplog_marks_dropped";

/// **The core's own config keys** — bookkeeping, never a knob. The CLI lists
/// them and refuses to set or unset them; a schema never names them. One
/// list, spelled beside the keys it names, so it cannot drift from them (the
/// `oplog_marks_dropped` row is what [`Spine::marks`] reads to keep a mark
/// from falling — a CLI that could unset it would let a later head rewind).
pub const RESERVED: [&str; 4] = [K_NEXT_SEQ, K_CHECKPOINTS, K_BASE, K_MARKS_DROPPED];

/// What [`Spine::open`] says when the file is held by a running box —
/// the one refusal a caller acts on differently, so it is a constant both
/// sides name rather than a sentence one side greps out of the other.
///
/// The voice is the tale's: what happened, and what to do about it.
pub const BOX_IS_RUNNING: &str =
	"The box is running — stop it first, it holds the spine.";

/// How many [`Checkpoint`]s the bookkeeping keeps. The gate only reads the
/// newest; a couple more cost nothing and help a human read the history.
const CHECKPOINTS_KEPT: usize = 4;

/// redb's page-cache ceiling for one spine, in MiB.
///
/// The builder's default is 1 GiB **per database** — with a spine per
/// slepau on one box, that default was most of an OOM'd box's resident
/// baseline. 256 MiB is plenty for a write-through spine.
///
/// Per-service ([`Conf::var`]), not a process-wide static: the one binary
/// opens five of these, and the service whose corpus is 274k records is
/// not the one holding eight users. `{SERVICE}_SPINE_CACHE_MB` raises
/// (or lowers) one of them; bare `SPINE_CACHE_MB` still moves them all,
/// which is what every existing config means.
fn cache_mb(service: &str) -> usize {
	Conf::var(service, "SPINE_CACHE_MB")
		.and_then(|v| v.parse().ok())
		.unwrap_or(256)
}

/// What a service teaches the core about its data: the state tables, the
/// savefile shape, the op vocabulary. Everything here runs inside a
/// transaction the core opened — the core decides durability, verifies
/// the import, and owns the op-log.
pub trait Schema: Sized + Send + Sync + 'static {
	const SERVICE: &'static str;
	/// The savefile-shaped full state — the import/export/checkpoint unit.
	type Data: Serialize + DeserializeOwned + Send;
	/// One replayable mutation (the op-log's body).
	type Op: Serialize + DeserializeOwned + Clone + Send;
	/// A batch of row writes — one commit's row-level half.
	type Rows: Default + Send;

	/// `true` when a batch says nothing — the commit skips the
	/// transaction entirely (unless ops ride along).
	fn rows_empty(rows: &Self::Rows) -> bool;
	/// One batch into the state tables: deletes before puts, per table,
	/// in a fixed table order — so a batch that vacates a slot and
	/// refills it lands right.
	fn apply_rows(txn: &WriteTransaction, rows: &Self::Rows) -> Result<(), String>;
	/// The one-time import: every state table written from `data`,
	/// counts verified before returning. `Err` aborts the transaction —
	/// no world half-adopted, nothing written.
	fn import(txn: &WriteTransaction, data: &Self::Data) -> Result<(), String>;
	/// Everything back out, savefile-shaped — one range scan per table.
	fn export(txn: &ReadTransaction) -> Result<Self::Data, String>;
	/// [`Schema::export`]'s streaming twin: the same bytes
	/// `serde_json::to_writer(&Schema::export(txn))` would write, without
	/// ever holding a corpus-sized `Data` or a corpus-sized `Vec<u8>`
	/// (docs/ram.md, S2/K1).
	///
	/// **The default delegates**, so a schema whose corpus is small — auth,
	/// chunk, zarci — is correct by construction and never has to write a
	/// second byte-producer. A schema that overrides it owes the identity
	/// test: byte-for-byte with `to_vec(&Self::export(txn))` on a populated
	/// fixture. Those bytes are a pool address; drift is silent dedup loss,
	/// not a failure.
	///
	/// **`out` is not promised to be buffered, and serde_json writes a
	/// token per `write_all`.** The default wraps it; an override must do
	/// the same, or a corpus-sized export becomes millions of syscalls.
	fn export_writer(
		txn: &ReadTransaction,
		out: &mut dyn std::io::Write,
	) -> Result<(), String> {
		let data = Self::export(txn)?;
		let mut out = std::io::BufWriter::new(out);
		serde_json::to_writer(&mut out, &data).map_err(|e| e.to_string())?;
		std::io::Write::flush(&mut out).map_err(|e| e.to_string())
	}
	/// The state tables' names — what the CLI's `ls` walks. A table this
	/// build knows and the file doesn't hold reads as empty
	/// ([`table_or_empty`]).
	fn tables() -> &'static [&'static str];
	/// One table's row count, for `ls`/`verify`.
	fn table_len(txn: &ReadTransaction, name: &str) -> Result<u64, String>;
	/// How many rows of state this schema holds — what the seal lane's
	/// checkpoint policy scales its op budget against (docs/ram.md, S4).
	///
	/// **The default sums every table [`Schema::tables`] names**, rather
	/// than reading "the first one". Which table is the corpus is a fact
	/// only the schema knows, and a default that read `tables()[0]` would
	/// make the *order* of that list load-bearing with nothing to fail
	/// when somebody reorders it. Over-counting an index-heavy schema only
	/// lengthens the interval between folds — the direction this policy
	/// moves anyway — and [`seal::CHECKPOINT_OPS`] is the floor
	/// underneath, so nobody folds *less* often than they used to.
	///
	/// Every implementation is `table.len()`, which redb answers off the
	/// table header: this runs on the seal loop's every wake.
	fn core_rows(txn: &ReadTransaction) -> Result<u64, String> {
		let mut rows = 0u64;
		for name in Self::tables() {
			rows = rows.saturating_add(Self::table_len(txn, name)?);
		}
		Ok(rows)
	}
	/// One record as greppable JSON, for the CLI's `cat <id>`. `Ok(None)`
	/// is a well-formed id this spine doesn't hold.
	fn cat(txn: &ReadTransaction, id: &str) -> Result<Option<serde_json::Value>, String>;
}

/// One journal row: what happened, when, and who did it.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct OpEntry<O> {
	pub seq: u64,
	/// Seconds since epoch, as this box's clock said at write time — one
	/// clock per batch, so times are nondecreasing in seq.
	pub time: u64,
	/// The user or service that moved — `""` when the writer didn't
	/// cheaply know.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub actor: String,
	/// The signing box's proof over `(actor, op)` — `None` on a spine with no
	/// key (tests, and a box that has never sealed one), which is why the
	/// field is skipped when absent: an unsigned entry's bytes are exactly
	/// what they always were, and `default` opens them again.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub proof: Option<Proof>,
	#[serde(flatten)]
	pub op: O,
}

/// One checkpoint's bookkeeping row (docs/persistence.md, "Checkpoints,
/// deltas, trim") — kept in config under `checkpoints`, newest last.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checkpoint {
	/// The op-log seq the checkpoint was cut at — the *next* entry's seq,
	/// so ops with `seq >= seq` happened after it.
	pub seq: u64,
	pub time: u64,
}

/// The [`BASE`] table's one row: the cut and the whole fold at it. The Data
/// is the schema's own savefile shape — for a schema whose fold leaves
/// ordering keys the roster carries no room for, those ride here too.
#[derive(Serialize, Deserialize)]
struct BaseRow<D> {
	seq: u64,
	data: D,
}

/// What [`Spine::oplog_trim_marks`] did: how many entries went, and which
/// authors stayed because the floor did not cover them.
///
/// `withheld` is `(author, mark_needed)` per author with entries under the
/// keep-from the gate refused to drop: `mark_needed` is the highest ordinal
/// among that author's withheld entries, i.e. the mark a live seal has to
/// name before those facts may go. Nothing here is an error — a withheld
/// trim is the system working (`docs/persistence.md`, "Checkpoints, deltas, trim").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trimmed {
	pub dropped: usize,
	pub withheld: Vec<(String, u64)>,
}

pub struct Spine<S: Schema> {
	db: Database,
	/// Where the redb file is. Kept so the seal lane can name its
	/// checkpoint spool *beside* the truth it came from — one directory,
	/// one disk, one thing to back up or wipe (docs/ram.md, S2).
	path: std::path::PathBuf,
	/// The op-log's next seq, kept here (and in config, transactionally)
	/// rather than derived from the last key — a trimmed-empty log must
	/// not restart at zero.
	next_seq: AtomicU64,
	/// Write transactions this spine couldn't land since it opened — see
	/// [`Spine::commit_failures`].
	commit_failures: AtomicU64,
	/// The box key every op is signed with, once
	/// [`Spine::sign_facts_with`] installs it. `None` is the keyless test
	/// shape, which signs nothing and takes unsigned facts.
	facts_key: Mutex<Option<FactKey>>,
	/// Per-author counts of facts a trim has dropped — the base
	/// [`Spine::marks`] adds the surviving log's own counts to. Loaded from
	/// [`K_MARKS_DROPPED`] at open and raised in the trim's transaction, so a
	/// reopen remembers.
	dropped: Mutex<Marks>,
	/// **The cached per-author counters** [`Spine::next_counter`] answers
	/// from — so numbering a commit never walks the op-log. A walk there
	/// was O(n) per write and O(n²) per ingest, and a full parse every
	/// five seconds through the rows-only commits the hit flusher makes.
	///
	/// `None` until the first read: the seed is one `marks()` walk *then*,
	/// not at open — the CLI's verbs open spines they never write to, and
	/// a box that mints no fact should never pay for the corpus. From that
	/// point it must stay **exactly** equal to `marks()`, and four places
	/// move the two halves of that sum (the log; the dropped ledger):
	///
	/// - [`Spine::commit_txn`] — local ops appended: raised by the batch's
	///   own count.
	/// - [`Spine::apply_facts`]/[`Spine::union_facts_with`] — foreign facts
	///   absorbed: raised per fresh fact's author.
	/// - [`Spine::try_trim_marks`] — facts move from the log into the
	///   dropped ledger, so the sum *cannot* move; the cache is thrown away
	///   anyway, because the two halves move in one commit and a reader
	///   must never see them split.
	/// - [`Spine::seed_marks`] — the ledger jumps against a restored head:
	///   the cache is thrown away with it.
	///
	/// A raise takes this lock *before* the commit that lands the facts and
	/// holds it through the raise, and the seed walks under it, so a seed
	/// can never slip between the two — either it sees the log without the
	/// ops and the raise lands after it, or it sees them and the raise
	/// follows a fresh walk. A divergence would be a wire bug, not a
	/// caching trade: the counter must answer exactly what
	/// `marks().get(author)` does, at every commit.
	counters: Mutex<Option<Marks>>,
	_schema: PhantomData<S>,
}

impl<S: Schema> std::fmt::Debug for Spine<S> {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(
			f,
			"Spine({} seq {})",
			S::SERVICE,
			self.next_seq.load(Ordering::Relaxed)
		)
	}
}

impl<S: Schema> Spine<S> {
	pub fn open(path: &Path) -> Result<Self, String> {
		if let Some(parent) = path.parent() {
			std::fs::create_dir_all(parent).ok();
		}
		let db = Database::builder()
			.set_cache_size(cache_mb(S::SERVICE) * 1024 * 1024)
			.create(path)
			.map_err(|e| match e {
				// **Matched on redb's type, not on redb's wording.** The CLI
				// wants to say "stop the box first" rather than "couldn't
				// open", and it used to find out by grepping `"already open"`
				// out of this string — a sentence belonging to a crate that
				// may reword it in any patch release, after which the CLI
				// silently degrades to the generic message and nobody learns
				// why. [`BOX_IS_RUNNING`] is ours, and the CLI compares
				// against the constant.
				redb::DatabaseError::DatabaseAlreadyOpen => BOX_IS_RUNNING.to_string(),
				other => other.to_string(),
			})?;
		// Seqs start at 1, so `oplog_since(0, …)` is "everything"
		let next_seq = read_config(&db, K_NEXT_SEQ)
			.and_then(|v| serde_json::from_slice(&v).ok())
			.unwrap_or(1u64);
		// The trim's own ledger: facts a trim dropped, which the log can no
		// longer count. Absent on a spine nothing has trimmed.
		let dropped = read_config(&db, K_MARKS_DROPPED)
			.and_then(|v| serde_json::from_slice(&v).ok())
			.unwrap_or_default();
		Ok(Self {
			db,
			path: path.to_path_buf(),
			next_seq: AtomicU64::new(next_seq),
			commit_failures: AtomicU64::new(0),
			facts_key: Mutex::new(None),
			dropped: Mutex::new(dropped),
			counters: Mutex::new(None),
			_schema: PhantomData,
		})
	}

	/// Where this spine's redb file is — what the seal lane spools its
	/// checkpoint beside.
	pub fn path(&self) -> &Path { &self.path }

	/// Does this spine hold a world?
	///
	/// **The op-log table's existence is the mark.** [`Spine::import`]
	/// creates it "from day one, even empty" in the same transaction as the
	/// world it wrote, so the table is the durable, crash-safe record that
	/// there is something here to load — a file [`Spine::open`] created but
	/// never imported reads as no world, and the caller boots into one.
	///
	/// This replaced the `initialized` config row, which meant the same
	/// thing but had to be kept in step with the table it described. The
	/// table *is* the thing, so the boot asks it directly — and it works
	/// for a schema like tavla's whose only durable content is the log.
	pub fn has_world(&self) -> bool {
		let Ok(txn) = self.db.begin_read() else {
			return false;
		};
		let Ok(tables) = txn.list_tables() else {
			return false;
		};
		tables.into_iter().any(|t| t.name() == OPLOG.name())
	}

	/// The one-time import: the schema writes and verifies every state
	/// table, then the op-log table lands in the same transaction —
	/// last-but-together, and it is what [`Spine::has_world`] reads. An
	/// `Err` from the schema aborts the whole transaction, leaving the
	/// spine as it was.
	pub fn import(&self, data: &S::Data) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut txn = self.db.begin_write().map_err(|e| err(&e))?;
		txn.set_durability(Durability::Immediate).ok();
		{
			S::import(&txn, data)?;
			// The op-log table exists from day one, even empty — and its
			// existence is the world's mark
			txn.open_table(OPLOG).map_err(|e| err(&e))?;
		}
		txn.commit().map_err(|e| err(&e))
	}

	/// Everything back out, savefile-shaped. The service's load then
	/// rebuilds its derived indexes exactly as a savefile load always has.
	pub fn export(&self) -> Result<S::Data, String> {
		let txn = self.db.begin_read().map_err(|e| e.to_string())?;
		S::export(&txn)
	}

	/// [`Spine::export`] plus the op-log's next seq, off the *same*
	/// snapshot — so a checkpoint's claimed seq can never be older than
	/// the data it labels (a commit racing in lands in the ops-since,
	/// never silently inside the base).
	pub fn export_with_seq(&self) -> Result<(S::Data, u64), String> {
		let txn = self.db.begin_read().map_err(|e| e.to_string())?;
		let data = S::export(&txn)?;
		let seq = config_get_txn(&txn, K_NEXT_SEQ).unwrap_or(1);
		Ok((data, seq))
	}

	/// [`Spine::export_with_seq`] as a stream: the export's bytes go to
	/// `out` ([`Schema::export_writer`]) and only the seq comes back, so a
	/// corpus-sized checkpoint never exists as a `Data` *or* a `Vec<u8>`
	/// (docs/ram.md, S2). One read transaction covers both, exactly as the
	/// buffered twin does — the seq belongs to the state that was written.
	pub fn export_writer_with_seq(
		&self,
		out: &mut dyn std::io::Write,
	) -> Result<u64, String> {
		let txn = self.db.begin_read().map_err(|e| e.to_string())?;
		S::export_writer(&txn, out)?;
		Ok(config_get_txn(&txn, K_NEXT_SEQ).unwrap_or(1))
	}

	/// **The newest base, or the honest reason there is none**: `Ok(Some(_))`
	/// is the fold at the cut of a checkpoint a capable seal lane took
	/// ([`Spine::install_base`]); `Ok(None)` is **no base at all** — a trim
	/// drops nothing then, because the whole log is still what folds it;
	/// `Err` is a base row that is **there and this build cannot read it**,
	/// and that is not the same answer. A trimmed log folded as if no base
	/// existed loses its prefix, and a checkpoint over that fold would
	/// install the loss as the next base (the 2026-09-11 review,
	/// Q6). A caller that can refuse, refuses — the seal lane does before
	/// it cuts ([`seal::Sealer::checkpoint`]); the read-side fold, which
	/// cannot, falls back loudly ([`Spine::base_of_read`]).
	pub fn base(&self) -> Result<Option<(u64, S::Data)>, String> {
		let txn = self.db.begin_read().map_err(|e| e.to_string())?;
		self.base_row_of_read(&txn)
	}

	/// [`Spine::base`] off a caller's snapshot: the table and row are absent
	/// (`Ok(None)` — a spine nothing has checkpointed, including the table a
	/// write transaction creates on first touch) or they are there and won't
	/// read (`Err`, naming which). The three silent `.ok()?`s this replaces
	/// were Q6's bug.
	fn base_row_of_read(
		&self,
		txn: &ReadTransaction,
	) -> Result<Option<(u64, S::Data)>, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let table = match txn.open_table(BASE) {
			Ok(table) => table,
			Err(redb::TableError::TableDoesNotExist(_)) => return Ok(None),
			Err(e) => return Err(format!("The base table won't open: {}", err(&e))),
		};
		let Some(row) = table.get(K_BASE).map_err(|e| err(&e))? else {
			return Ok(None);
		};
		let row: BaseRow<S::Data> = serde_json::from_slice(row.value())
			.map_err(|e| format!("The base row won't parse: {e}"))?;
		Ok(Some((row.seq, row.data)))
	}

	/// [`Spine::base`] for the fold, whose `Option` shape leaves it no way to
	/// refuse: an unreadable base row is logged and answered as absent, and
	/// the caller folds what it has. Callers that **can** refuse ask
	/// [`Spine::base`] before folding — the seal lane asks before it cuts or
	/// re-spools a checkpoint, so the prefix-less fold is never installed as
	/// the next base (`the 2026-09-11 review`, Q6).
	fn base_of_read(&self, txn: &ReadTransaction) -> Option<(u64, S::Data)> {
		match self.base_row_of_read(txn) {
			Ok(base) => base,
			Err(e) => {
				error!("A base row is there and won't read ({e}); folding without it.");
				None
			},
		}
	}

	fn base_of_write(txn: &WriteTransaction) -> Option<(u64, S::Data)> {
		// Opening a table in a write transaction creates it when absent;
		// an empty base table is exactly "no base", so that is the right
		// shape for a spine that never checkpointed through a capable schema.
		let table = txn.open_table(BASE).ok()?;
		let row = table.get(K_BASE).ok()??;
		let row: BaseRow<S::Data> = serde_json::from_slice(row.value()).ok()?;
		Some((row.seq, row.data))
	}

	/// **Installs the base a checkpoint was cut at**, durably and before the
	/// trim behind it may drop a fact. A crash between the two leaves
	/// untrimmed facts — a visible disk cost — never a trimmed log whose
	/// fold is missing its prefix.
	pub fn install_base(&self, seq: u64, data: &S::Data) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let row = BaseRow { seq, data };
		let bytes = json(&row)?;
		let mut txn = self.db.begin_write().map_err(|e| err(&e))?;
		txn.set_durability(Durability::Immediate).ok();
		{
			let mut table = txn.open_table(BASE).map_err(|e| err(&e))?;
			table
				.insert(K_BASE, bytes.as_slice())
				.map_err(|e| err(&e))?;
		}
		txn.commit().map_err(|e| err(&e))
	}

	/// The write-through: one transaction of row changes plus their ops.
	/// `durable: false` is the batch lane — atomic and crash-consistent,
	/// synced by the next durable commit (see [`Spine::barrier`]).
	///
	/// Answers the op-log seqs this commit wrote — what a door hands back
	/// so its caller can undo exactly what it caused.
	///
	/// This is the swallowing door: a failure is logged, counted
	/// ([`Spine::commit_failures`]) and answered as no seqs at all —
	/// memory stays consistent and keeps serving, the next commit tries
	/// again, and panicking mid-request over a transient disk error would
	/// trade a stale row for an outage. That is the right trade for a
	/// hint or a derived row, and the wrong one for anything a door has
	/// already told a client is done: those take [`Spine::try_commit`]
	/// and refuse out loud.
	pub fn commit(
		&self,
		rows: S::Rows,
		ops: Vec<S::Op>,
		actor: &str,
		durable: bool,
	) -> Vec<u64> {
		self
			.try_commit(rows, ops, actor, durable)
			.unwrap_or_default()
	}

	/// [`Spine::commit`] with the failure handed back instead of
	/// swallowed — for the mutations a door acknowledges. The `error!`
	/// and the failure count happen either way; what a caller gains here
	/// is the chance to answer that the write didn't stick and put memory
	/// back the way disk has it, instead of answering 200 over a row that
	/// never landed and watching the next boot resurrect it.
	///
	/// A batch that says nothing commits nothing and answers `Ok`.
	pub fn try_commit(
		&self,
		rows: S::Rows,
		ops: Vec<S::Op>,
		actor: &str,
		durable: bool,
	) -> Result<Vec<u64>, String> {
		if S::rows_empty(&rows) && ops.is_empty() {
			return Ok(Vec::new());
		}
		self.commit_txn(rows, ops, actor, durable).inspect_err(|e| {
			self.commit_failures.fetch_add(1, Ordering::Relaxed);
			error!("The spine couldn't commit: {e}");
		})
	}

	/// How many write transactions this spine failed to land since it
	/// opened — commits and [`Spine::barrier`]s alike. Monotonic, and
	/// zero on a healthy box: any other number means a door served over a
	/// disk that said no, so memory is ahead of the truth on disk until
	/// the next boot rebuilds the indexes from the rows.
	pub fn commit_failures(&self) -> u64 { self.commit_failures.load(Ordering::Relaxed) }

	/// **Installs the box key facts are signed with** — once, at boot,
	/// before the spine takes a write. From here on every op this spine
	/// commits carries a [`Proof`] over its `(author, op)`, the entry keeps
	/// it, and [`Spine::apply_facts`] refuses a fact that arrives unsigned
	/// or forged.
	///
	/// A spine nobody calls this on stays keyless: it signs nothing and
	/// takes unsigned facts, which is the shape the tests use. It is not a
	/// production mode — a service's boot installs
	/// `FactKey::load(crate::home::file("node.k"))` here.
	pub fn sign_facts_with(&self, key: FactKey) { *self.facts_key.mlock() = Some(key); }

	/// One write transaction — rows, then ops, then the seq bookkeeping,
	/// all or nothing.
	fn commit_txn(
		&self,
		rows: S::Rows,
		ops: Vec<S::Op>,
		actor: &str,
		durable: bool,
	) -> Result<Vec<u64>, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut seqs = Vec::new();
		let mut txn = self.db.begin_write().map_err(|e| err(&e))?;
		if !durable {
			txn.set_durability(Durability::None).ok();
		}
		{
			S::apply_rows(&txn, &rows)?;
			if !ops.is_empty() {
				let mut oplog = txn.open_table(OPLOG).map_err(|e| err(&e))?;
				let time = get_secs();
				// One proof per op, from the box key when one is installed;
				// a keyless spine (tests) writes the entry unsigned.
				let key = self.facts_key.mlock();
				let mut seq = self.next_seq.load(Ordering::Relaxed);
				for op in ops {
					let proof = match key.as_ref() {
						Some(key) => Some(Proof::sign(key, actor, &op)?),
						None => None,
					};
					let entry = OpEntry {
						seq,
						time,
						actor: actor.into(),
						proof,
						op,
					};
					oplog
						.insert(seq, json(&entry)?.as_slice())
						.map_err(|e| err(&e))?;
					seqs.push(seq);
					seq += 1;
				}
				drop(oplog);
				// The new next_seq lands in the same transaction as the
				// entries it accounts for
				let mut config = txn.open_table(CONFIG).map_err(|e| err(&e))?;
				config
					.insert(K_NEXT_SEQ, json(&seq)?.as_slice())
					.map_err(|e| err(&e))?;
				self.next_seq.store(seq, Ordering::Relaxed);
			}
		}
		// The cached counters move with the log: the lock is taken *before*
		// the commit lands and held through the raise, so a seed (which
		// walks under the same lock) can never sit between the two — see
		// [`Spine::counters`].
		let mut counters = self.counters.mlock();
		txn.commit().map_err(|e| err(&e))?;
		Self::raise_counters(&mut counters, actor, seqs.len() as u64);
		Ok(seqs)
	}

	/// One empty, durable commit: everything the batch lane wrote before
	/// this is on disk when it returns. A door calls it once per request.
	///
	/// The swallowing door, like [`Spine::commit`] — a door that
	/// acknowledges *after* its barrier wants [`Spine::try_barrier`].
	pub fn barrier(&self) { let _ = self.try_barrier(); }

	/// [`Spine::barrier`] with the failure handed back: on `Err` nothing
	/// the batch lane wrote is guaranteed on disk, so the ack that was
	/// waiting on this barrier has something to say.
	pub fn try_barrier(&self) -> Result<(), String> {
		let commit = || -> Result<(), String> {
			let txn = self.db.begin_write().map_err(|e| e.to_string())?;
			txn.commit().map_err(|e| e.to_string())
		};
		commit().inspect_err(|e| {
			self.commit_failures.fetch_add(1, Ordering::Relaxed);
			error!("The spine couldn't sync: {e}");
		})
	}

	// ── config: the service's policy keys, and the core's own ────────────

	/// One config row, parsed.
	pub fn config_get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
		read_config(&self.db, key).and_then(|v| serde_json::from_slice(&v).ok())
	}

	/// One config row written durably, on its own transaction.
	pub fn config_put<T: Serialize>(&self, key: &str, value: &T) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let txn = self.db.begin_write().map_err(|e| err(&e))?;
		config_put_txn(&txn, key, value)?;
		txn.commit().map_err(|e| err(&e))
	}

	/// Drops config rows, answering whether any were there. A no-op
	/// leaves no transaction behind (nothing written, nothing synced).
	pub fn config_del(&self, keys: &[&str]) -> Result<bool, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let txn = self.db.begin_write().map_err(|e| err(&e))?;
		let mut removed = false;
		{
			let mut config = txn.open_table(CONFIG).map_err(|e| err(&e))?;
			for key in keys {
				removed |= config.remove(*key).map_err(|e| err(&e))?.is_some();
			}
		}
		if removed {
			txn.commit().map_err(|e| err(&e))?;
		}
		Ok(removed)
	}

	// ── the op-log's read API — what the window and the wire start from ──

	/// Where the log ends: the seq the *next* entry will get.
	pub fn oplog_end(&self) -> u64 { self.next_seq.load(Ordering::Relaxed) }

	/// The tail: every entry with `seq > after`, oldest first, up to
	/// `limit`. `oplog_since(0, …)` from a fresh follower is the wire's
	/// first pull; a `seq` cursor makes every later pull incremental.
	pub fn oplog_since(&self, after: u64, limit: usize) -> Vec<OpEntry<S::Op>> {
		self.oplog_read(Some, after.saturating_add(1), limit)
	}

	/// [`Spine::oplog_since`] against a caller's write transaction — the
	/// log as *that* transaction sees it, uncommitted appends included.
	///
	/// This is what [`Spine::union_facts_with`] folds, and what its
	/// `rows_for` closure reads: a fresh read snapshot outside the
	/// transaction would not see the facts the same transaction just
	/// appended, which is exactly the state the rows must match. The table
	/// is opened by name, so a spine that never journaled answers empty
	/// rather than failing.
	pub fn oplog_since_txn(
		txn: &WriteTransaction,
		after: u64,
		limit: usize,
	) -> Result<Vec<OpEntry<S::Op>>, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut out = Vec::new();
		let table = txn.open_table(OPLOG).map_err(|e| err(&e))?;
		for row in table
			.range(after.saturating_add(1)..)
			.map_err(|e| err(&e))?
		{
			let (_, v) = row.map_err(|e| err(&e))?;
			out.push(serde_json::from_slice(v.value()).map_err(|e| err(&e))?);
			if out.len() >= limit {
				break;
			}
		}
		Ok(out)
	}

	/// [`Spine::oplog_since_txn`] against a caller's *read* transaction —
	/// what [`Spine::fold_txn`] folds and what a checkpoint's fold and its
	/// seq are read off together.
	pub fn oplog_since_read(
		txn: &ReadTransaction,
		after: u64,
		limit: usize,
	) -> Result<Vec<OpEntry<S::Op>>, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut out = Vec::new();
		let table = txn.open_table(OPLOG).map_err(|e| err(&e))?;
		for row in table
			.range(after.saturating_add(1)..)
			.map_err(|e| err(&e))?
		{
			let (_, v) = row.map_err(|e| err(&e))?;
			out.push(serde_json::from_slice(v.value()).map_err(|e| err(&e))?);
			if out.len() >= limit {
				break;
			}
		}
		Ok(out)
	}

	/// The window: entries with `from_secs <= time < to_secs`, oldest
	/// first, up to `limit`. Times are nondecreasing in seq (one clock,
	/// appended under one lock), so this is one range walk.
	pub fn oplog_between(
		&self,
		from_secs: u64,
		to_secs: u64,
		limit: usize,
	) -> Vec<OpEntry<S::Op>> {
		self.oplog_read(
			|entry| {
				if entry.time >= to_secs {
					None
				} else if entry.time >= from_secs {
					Some(entry)
				} else {
					// Older than the window: skip, keep walking
					Some(OpEntry {
						seq: u64::MAX,
						..entry
					})
				}
			},
			0,
			limit,
		)
	}

	/// The newest `n` entries, oldest first — the CLI's `oplog tail`.
	pub fn oplog_tail(&self, n: usize) -> Vec<OpEntry<S::Op>> {
		let mut out = Vec::new();
		let mut read = || -> Result<(), String> {
			let err = |e: &dyn std::fmt::Display| e.to_string();
			let txn = self.db.begin_read().map_err(|e| err(&e))?;
			let table = match txn.open_table(OPLOG) {
				Ok(v) => v,
				Err(redb::TableError::TableDoesNotExist(_)) => return Ok(()),
				Err(e) => return Err(err(&e)),
			};
			for row in table.range::<u64>(..).map_err(|e| err(&e))?.rev().take(n) {
				let (_, v) = row.map_err(|e| err(&e))?;
				out.push(serde_json::from_slice(v.value()).map_err(|e| err(&e))?);
			}
			Ok(())
		};
		if let Err(e) = read() {
			error!("The spine couldn't read its op-log: {e}");
		}
		out.reverse();
		out
	}

	/// The shared walk: map each entry (`None` stops, `seq == u64::MAX`
	/// skips), starting at `from` in key order.
	fn oplog_read(
		&self,
		mut keep: impl FnMut(OpEntry<S::Op>) -> Option<OpEntry<S::Op>>,
		from: u64,
		limit: usize,
	) -> Vec<OpEntry<S::Op>> {
		let mut out = Vec::new();
		let mut read = || -> Result<(), String> {
			let err = |e: &dyn std::fmt::Display| e.to_string();
			let txn = self.db.begin_read().map_err(|e| err(&e))?;
			let table = match txn.open_table(OPLOG) {
				Ok(v) => v,
				// A spine that never journaled has nothing to say
				Err(redb::TableError::TableDoesNotExist(_)) => return Ok(()),
				Err(e) => return Err(err(&e)),
			};
			for row in table.range(from..).map_err(|e| err(&e))? {
				let (_, v) = row.map_err(|e| err(&e))?;
				let entry: OpEntry<S::Op> =
					serde_json::from_slice(v.value()).map_err(|e| err(&e))?;
				match keep(entry) {
					None => break,
					Some(entry) if entry.seq == u64::MAX => {},
					Some(entry) => out.push(entry),
				}
				if out.len() >= limit {
					break;
				}
			}
			Ok(())
		};
		if let Err(e) = read() {
			error!("The spine couldn't read its op-log: {e}");
		}
		out
	}

	/// **The streaming walk over the whole op-log**, in key order: one entry
	/// in flight, handed to `visit` as it is read — where [`Spine::marks`]
	/// and [`Spine::seed_marks`] count authors, so the seal lane's every-seal
	/// `marks()` never materializes the corpus (docs/ram.md's rule,
	/// `best_practices.md` §6; the 2026-09-11 review, Q4).
	///
	/// [`Spine::oplog_read`]'s twin, minus the output `Vec`: a spine that
	/// never journaled has nothing to say, and an entry that won't parse
	/// stops the walk with the reason, having handed over every entry before
	/// it.
	fn oplog_for_each(&self, mut visit: impl FnMut(OpEntry<S::Op>)) -> Result<(), String> {
		#[cfg(test)]
		OPLOG_WALKS.with(|walks| walks.set(walks.get() + 1));
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let txn = self.db.begin_read().map_err(|e| err(&e))?;
		let table = match txn.open_table(OPLOG) {
			Ok(v) => v,
			// A spine that never journaled has nothing to say
			Err(redb::TableError::TableDoesNotExist(_)) => return Ok(()),
			Err(e) => return Err(err(&e)),
		};
		for row in table.range::<u64>(..).map_err(|e| err(&e))? {
			let (_, v) = row.map_err(|e| err(&e))?;
			visit(serde_json::from_slice(v.value()).map_err(|e| err(&e))?);
		}
		Ok(())
	}

	/// **The gate: drops each author's facts below `keep_from` *and* below
	/// the live floor, and nothing else** (docs/persistence.md, "Checkpoints, deltas, trim",
	/// docs/replication.md, "Author marks").
	///
	/// One walk counts each author's ordinal — the position of every entry
	/// in that author's run, including the ordinals earlier trims dropped, so
	/// the count matches [`Spine::marks`] and a floor can be compared to it.
	/// An entry goes when `seq < keep_from` **and** a base covers it (the
	/// newest [`BASE`] was cut at or after its seq) **and** the floor either
	/// is `None` (no wire, no peers: the checkpoint gate alone applies) or
	/// names the author at or above the entry's ordinal. An author the floor
	/// does not name is withheld entirely — a peer that says nothing about
	/// them may still be owed their facts. Wall time is not a reason to drop
	/// truth.
	///
	/// **With no base, nothing goes.** A checkpoint whose schema cannot fold
	/// over a base keeps every fact, however clean the floor: the fold would
	/// otherwise lose its prefix and every reader built on it (the rows, a
	/// union's row diff, a restore) would regress. The disk cost is visible
	/// and honest; a trimmed log that cannot fold is silent loss.
	///
	/// The dropped counts land in [`K_MARKS_DROPPED`] in the same transaction
	/// as the removal, so [`Spine::marks`] rises monotonically across trims
	/// and no later head rewinds a mark this one already carried.
	pub fn oplog_trim_marks(&self, keep_from: u64, floor: Option<&Marks>) -> Trimmed {
		self.try_trim_marks(keep_from, floor).unwrap_or_else(|e| {
			error!("The spine couldn't trim its op-log: {e}");
			Trimmed::default()
		})
	}

	fn try_trim_marks(
		&self,
		keep_from: u64,
		floor: Option<&Marks>,
	) -> Result<Trimmed, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let txn = self.db.begin_write().map_err(|e| err(&e))?;
		// The base is what makes a drop safe: an entry below the base's cut
		// is inside the fold that cut covers. Nothing below `cap` may go.
		let cap = match Self::base_of_write(&txn) {
			Some((seq, _)) => keep_from.min(seq),
			None => 0,
		};
		let dropped;
		let withheld: Vec<(String, u64)>;
		let mut base;
		{
			let mut table = txn.open_table(OPLOG).map_err(|e| err(&e))?;
			let mut counts: BTreeMap<String, u64> = BTreeMap::new();
			let mut kept: BTreeMap<String, u64> = BTreeMap::new();
			let mut doomed: Vec<u64> = Vec::new();
			base = self.dropped_marks();
			// Ordinals are counted from the dropped marks this trim opened
			// with, not from `base` as the walk raises it — otherwise every
			// drop would count itself twice.
			let opened = base.clone();
			for row in table.range::<u64>(..).map_err(|e| err(&e))? {
				let (k, v) = row.map_err(|e| err(&e))?;
				let seq = k.value();
				// Seqs only grow, so nothing from here on is under the cut.
				if seq >= keep_from {
					break;
				}
				let entry: OpEntry<S::Op> =
					serde_json::from_slice(v.value()).map_err(|e| err(&e))?;
				let count = counts.entry(entry.actor.clone()).or_insert(0);
				*count += 1;
				let ordinal = opened.get(&entry.actor) + *count;
				let drop = seq < cap
					&& match floor {
						None => true,
						Some(floor) => {
							let mark = floor.get(&entry.actor);
							mark > 0 && ordinal <= mark
						},
					};
				if drop {
					base.raise(&entry.actor, ordinal);
					doomed.push(seq);
				} else {
					// The mark a live seal has to name before this one may go:
					// the highest ordinal left behind for that author.
					kept.insert(entry.actor, ordinal);
				}
			}
			dropped = doomed.len();
			for seq in doomed {
				table.remove(seq).map_err(|e| err(&e))?;
			}
			drop(table);
			if dropped > 0 {
				config_put_txn(&txn, K_MARKS_DROPPED, &base)?;
			}
			withheld = kept.into_iter().collect();
		}
		// The log and the dropped ledger move together here — the counter
		// cache reads both, so the lock is taken before the commit and held
		// through the ledger's half, and a trim that dropped anything throws
		// the cache away rather than adjusting it: one fresh walk on the
		// next commit is cheaper than an answer read across a half-moved
		// log (see [`Spine::counters`]).
		let mut counters = self.counters.mlock();
		txn.commit().map_err(|e| err(&e))?;
		if dropped > 0 {
			*self.dropped.mlock() = base;
			*counters = None;
		}
		drop(counters);
		Ok(Trimmed { dropped, withheld })
	}

	/// The seq a **time** window starts keeping: the first entry with
	/// `time >= cutoff_secs`, or the log's end when every entry is older.
	/// Times are nondecreasing in seq, so this is one range walk — the
	/// boundary [`Spine::oplog_trim_marks`] wants from a wall-clock
	/// retention rule (kurji's media history).
	pub fn oplog_keep_from(&self, cutoff_secs: u64) -> u64 {
		self
			.oplog_between(cutoff_secs, u64::MAX, 1)
			.first()
			.map(|entry| entry.seq)
			.unwrap_or_else(|| self.oplog_end())
	}

	/// The per-author counts of facts a trim has dropped — the base
	/// [`Spine::marks`] adds the surviving log's own counts to.
	pub(crate) fn dropped_marks(&self) -> Marks { self.dropped.mlock().clone() }

	/// **This spine's log as per-author marks** — the count of each
	/// author's entries, which is exactly the coverage a seal puts in its
	/// head (`pool::head::Marks`, `docs/replication.md`, "Author marks").
	///
	/// The count is a mark only because this log only appends: the first `n`
	/// entries of an author here are the first `n` on any replica that holds
	/// them, union shipping an author's run intact. A trim drops a *prefix*
	/// of each author's run and those counts ride [`Spine::dropped_marks`],
	/// so the number only ever rises. **One streaming walk of the log**
	/// ([`Spine::oplog_for_each`]), no `Fold` bound: every spine that seals
	/// carries marks, folded schemas and the services still on their way
	/// there alike. One entry in flight and one count per author are all
	/// that is resident, so the seal lane's every-seal call never
	/// materializes the corpus (docs/ram.md's rule, `best_practices.md` §6;
	/// the 2026-09-11 review, Q4).
	///
	/// **This stays a walk on purpose.** The write path's numbering reads
	/// the cached counters (`Spine`'s `counters`, [`Spine::next_counter`]),
	/// but a seal's coverage claim is the number this box is prepared to
	/// stand behind, and it is derived from the log every time it is made.
	pub fn marks(&self) -> Marks {
		let mut marks = self.dropped_marks();
		if let Err(e) = self.oplog_for_each(|entry| {
			let next = marks.get(&entry.actor) + 1;
			marks.raise(&entry.actor, next);
		}) {
			error!("The spine couldn't read its op-log for marks: {e}");
		}
		marks
	}

	/// **Seeds the dropped ledger from a restored head's marks.** A boot off
	/// a pool head inherits the head's coverage claim: it names facts the
	/// head's fold (or its import) already covers and this log never
	/// counted. Each author's dropped mark is raised to `head mark − the
	/// log's own count`, saturating, so [`Spine::marks`] reports at least
	/// what the head did — a mark only ever rises — and the next seal is not
	/// refused as a rewind against a high-water this box already published.
	///
	/// A head that is silent about an author says nothing about them
	/// ([`Marks`]' own rule), and a mark already at or above the head's
	/// moves nothing.
	///
	/// The log is counted by one streaming walk ([`Spine::oplog_for_each`]),
	/// so the corpus is never collected to seed from it. A log that can't be
	/// read part-way is an `Err`, not a partial count: seeds raise a dropped
	/// mark by `head − have` saturating, and a `have` short of the truth
	/// would advertise coverage this box does not hold.
	pub fn seed_marks(&self, marks: &Marks) -> Result<(), String> {
		let mut counts: BTreeMap<String, u64> = BTreeMap::new();
		self.oplog_for_each(|entry| {
			*counts.entry(entry.actor).or_insert(0) += 1;
		})?;
		let mut dropped = self.dropped_marks();
		let mut moved = false;
		for (author, mark) in marks.iter() {
			let have = counts.get(author).copied().unwrap_or(0);
			moved |= dropped.raise(author, mark.saturating_sub(have));
		}
		if !moved {
			return Ok(());
		}
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut txn = self.db.begin_write().map_err(|e| err(&e))?;
		txn.set_durability(Durability::Immediate).ok();
		config_put_txn(&txn, K_MARKS_DROPPED, &dropped)?;
		// The ledger jumped: the cache's number is short of the truth now,
		// and the lock keeps a seed from reading the two halves split (see
		// [`Spine::counters`]). The next read walks once.
		let mut counters = self.counters.mlock();
		txn.commit().map_err(|e| err(&e))?;
		*self.dropped.mlock() = dropped;
		*counters = None;
		drop(counters);
		Ok(())
	}

	// ── checkpoints — the seal lane's base ─────────────────────────────────

	/// The bookkeeping, newest last.
	pub fn checkpoints(&self) -> Vec<Checkpoint> {
		self.config_get(K_CHECKPOINTS).unwrap_or_default()
	}

	/// Records a checkpoint cut at `seq`, in one durable transaction, and
	/// answers it. **No trim**: a checkpoint is a base, not a gate — the seal
	/// lane calls [`Spine::oplog_trim_marks`] once after this with the live
	/// floor, so there is one trim and one gate (`docs/persistence.md`,
	/// "Checkpoints, deltas, trim").
	pub fn checkpoint_at(&self, seq: u64, time: u64) -> Result<Checkpoint, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let cp = Checkpoint { seq, time };
		let mut list = self.checkpoints();
		list.push(cp);
		if list.len() > CHECKPOINTS_KEPT {
			list.drain(..list.len() - CHECKPOINTS_KEPT);
		}
		let txn = self.db.begin_write().map_err(|e| err(&e))?;
		config_put_txn(&txn, K_CHECKPOINTS, &list)?;
		txn.commit().map_err(|e| err(&e))?;
		Ok(cp)
	}

	// ── the CLI's remaining verbs ─────────────────────────────────────────

	/// Every table's row count — the state tables, then the core's own.
	pub fn ls(&self) -> Result<Vec<(String, u64)>, String> {
		let txn = self.db.begin_read().map_err(|e| e.to_string())?;
		let mut out = Vec::new();
		for name in S::tables() {
			out.push((name.to_string(), S::table_len(&txn, name)?));
		}
		out.push(("config".into(), core_len(&txn, CONFIG)?));
		out.push(("oplog".into(), core_len(&txn, OPLOG)?));
		Ok(out)
	}

	/// One record as greppable JSON. `Ok(None)` is an id this spine
	/// doesn't hold.
	pub fn cat(&self, id: &str) -> Result<Option<serde_json::Value>, String> {
		let txn = self.db.begin_read().map_err(|e| e.to_string())?;
		S::cat(&txn, id)
	}

	/// [`Schema::core_rows`] on its own read snapshot — what the seal
	/// lane's checkpoint policy scales against.
	///
	/// `0` when the count can't be read, which lands the policy on its
	/// flat [`seal::CHECKPOINT_OPS`] floor: a spine that won't answer how
	/// big it is folds exactly as often as it did before there was a
	/// scaling rule, rather than on a number nobody has.
	pub fn core_rows(&self) -> u64 {
		let read = || -> Result<u64, String> {
			let txn = self.db.begin_read().map_err(|e| e.to_string())?;
			S::core_rows(&txn)
		};
		read().unwrap_or_else(|e| {
			error!("The spine couldn't count its rows: {e}");
			0
		})
	}

	/// Reclaims the file's never-shrinking space — a trim frees pages for
	/// reuse, not disk. The CLI's verb, for a stopped box.
	pub fn compact(&mut self) -> Result<bool, String> {
		self.db.compact().map_err(|e| e.to_string())
	}

	/// A raw read transaction — for a service's own range scans over
	/// tables the core doesn't know (and its tests).
	pub fn read_txn(&self) -> Result<ReadTransaction, String> {
		self.db.begin_read().map_err(|e| e.to_string())
	}

	/// **The counter cache's write side**: one author's mark, raised by `n`
	/// facts that just landed. The guard is the caller's, and it is taken
	/// *before* the commit that lands them — see [`Spine::counters`] for
	/// why a seed must not slip between the two.
	fn raise_counters(counters: &mut Option<Marks>, author: &str, n: u64) {
		if n == 0 {
			return;
		}
		if let Some(marks) = counters.as_mut() {
			let next = marks.get(author) + n;
			marks.raise(author, next);
		}
	}

	/// [`Spine::raise_counters`] for a freshly landed batch, grouped by
	/// author — one transaction can carry several authors' facts.
	fn raise_counters_for(counters: &mut Option<Marks>, facts: &[facts::Fact<S::Op>]) {
		let mut per: BTreeMap<&str, u64> = BTreeMap::new();
		for fact in facts {
			*per.entry(fact.author.as_str()).or_insert(0) += 1;
		}
		for (author, n) in per {
			Self::raise_counters(counters, author, n);
		}
	}
}

// How many times this thread has walked the op-log ([`Spine::oplog_for_each`])
// — the counter cache's own instrument, `cfg(test)` only, so a release
// build carries neither the cell nor the increment. The pin it exists for:
// after the seed, [`Spine::next_counter`] must answer without moving it.
//
// Plain comment, not `///`: rustdoc generates nothing for a macro
// invocation, so the doc-comment form is unused.
#[cfg(test)]
thread_local! {
	static OPLOG_WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// [`OPLOG_WALKS`], for the tests that pin the counter cache.
#[cfg(test)]
pub(crate) fn oplog_walks() -> usize { OPLOG_WALKS.with(|walks| walks.get()) }

/// A row's JSON bytes — the encoding every table speaks (law 5:
/// transactional container, greppable rows, swappable encoding).
pub fn json<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
	serde_json::to_vec(value).map_err(|e| e.to_string())
}

/// One config row, read outside any caller transaction.
fn read_config(db: &Database, key: &str) -> Option<Vec<u8>> {
	let txn = db.begin_read().ok()?;
	let table = txn.open_table(CONFIG).ok()?;
	let row = table.get(key).ok()??;
	Some(row.value().to_vec())
}

/// One config row off a caller's read snapshot — what a [`Schema`]'s
/// `export` uses for its policy keys.
pub fn config_get_txn<T: DeserializeOwned>(
	txn: &ReadTransaction,
	key: &str,
) -> Option<T> {
	let table = txn.open_table(CONFIG).ok()?;
	let row = table.get(key).ok()??;
	serde_json::from_slice(row.value()).ok()
}

/// One config row into a caller's write transaction — what a [`Schema`]'s
/// `import`/`apply_rows` use for their policy keys.
pub fn config_put_txn<T: Serialize>(
	txn: &WriteTransaction,
	key: &str,
	value: &T,
) -> Result<(), String> {
	config_put_raw_txn(txn, key, json(value)?.as_slice())
}

/// [`config_put_txn`] for a value already serialized.
pub fn config_put_raw_txn(
	txn: &WriteTransaction,
	key: &str,
	value: &[u8],
) -> Result<(), String> {
	let err = |e: &dyn std::fmt::Display| e.to_string();
	let mut table = txn.open_table(CONFIG).map_err(|e| err(&e))?;
	table.insert(key, value).map_err(|e| err(&e))?;
	Ok(())
}

/// **A table this build knows and the spine doesn't hold is empty.**
///
/// Every read of a state table opens a table *this* build writes, and a
/// spine written by an older release holds only the tables that existed
/// then. One missing table used to fail the whole read — `Table 'marks'
/// does not exist` — and, through `slepau/chunk/src/db/spine.rs::load`,
/// the box's own boot: `marks` (#295's member place) panicked on an
/// upgraded spine while a fresh file (every `it` lane, every new box)
/// imported one and worked, so no lane saw it. A read that finds no table
/// has zero rows to read: the rows are absent, not hidden.
///
/// **The write side is redb's own rule**: `open_table` in a write
/// transaction creates what isn't there ([`Schema::import`] and
/// [`Schema::apply_rows`] both rely on it), so a box that upgrades in
/// place grows the table on its first commit and this stays a read-side
/// rule. `None` is no table, so the caller that wants rows says what an
/// absent table means for it — `0` rows, or an empty fold.
pub fn table_or_empty<K, V>(
	txn: &ReadTransaction,
	def: TableDefinition<K, V>,
) -> Result<Option<redb::ReadOnlyTable<K, V>>, String>
where
	K: redb::Key + 'static,
	V: redb::Value + 'static,
{
	match txn.open_table(def) {
		Ok(table) => Ok(Some(table)),
		Err(redb::TableError::TableDoesNotExist(_)) => Ok(None),
		Err(e) => Err(e.to_string()),
	}
}

/// A core table's row count, `0` when it was never created.
fn core_len<K: redb::Key + 'static, V: redb::Value + 'static>(
	txn: &ReadTransaction,
	def: TableDefinition<K, V>,
) -> Result<u64, String> {
	match table_or_empty(txn, def)? {
		Some(table) => table.len().map_err(|e| e.to_string()),
		None => Ok(0),
	}
}

/// Whether a spine at `path` holds a world — [`Spine::has_world`], read
/// without creating anything. A cheap probe (open, read, drop) for gates
/// that run before the service does; redb's exclusive lock is held only
/// for the read.
pub fn has_world_at(path: &Path) -> bool {
	let Ok(db) = Database::open(path) else {
		return false;
	};
	let Ok(txn) = db.begin_read() else {
		return false;
	};
	let Ok(tables) = txn.list_tables() else {
		return false;
	};
	tables.into_iter().any(|t| t.name() == OPLOG.name())
}

/// The whole spine as savefile-shaped JSON — a stopped box's state, the
/// CLI's break-glass `export`. Needs the box stopped: redb holds its file
/// exclusively.
pub fn export_json<S: Schema>(path: &Path) -> Result<serde_json::Value, String> {
	if !path.exists() {
		return Err(format!("No spine at {path:?}."));
	}
	let spine = Spine::<S>::open(path)?;
	let data = spine.export()?;
	serde_json::to_value(&data).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
	use serde_json::json as j;

	use super::{tally::*, toy::*, *};
	use crate::test_env::TmpDir;

	fn tmp(test: &str) -> TmpDir { TmpDir::new("common_spine", test) }

	fn spine_at(dir: &Path) -> Spine<Toy> { Spine::open(&dir.join("spine.redb")).unwrap() }

	fn data(pairs: &[(u64, &str)]) -> ToyData {
		ToyData {
			notes: pairs.iter().map(|(id, s)| (*id, s.to_string())).collect(),
		}
	}

	fn put(id: u64, text: &str) -> ToyRows {
		ToyRows {
			put: vec![(id, text.into())],
			del: Vec::new(),
		}
	}

	fn op(id: u64, text: &str) -> ToyOp {
		ToyOp::Put {
			id,
			text: text.into(),
		}
	}

	/// Set while [`Fickle`]'s one test wants its writes refused.
	static REFUSE: std::sync::atomic::AtomicBool =
		std::sync::atomic::AtomicBool::new(false);

	/// A [`Toy`] that refuses to write while `REFUSE` is set — the honest
	/// way to reach a failed commit with no filesystem fault to inject: a
	/// schema's `Err` and a disk's `Err` leave [`Spine::try_commit`]
	/// through the same arm.
	struct Fickle;

	impl Schema for Fickle {
		const SERVICE: &'static str = "fickle";
		type Data = ToyData;
		type Op = ToyOp;
		type Rows = ToyRows;

		fn rows_empty(rows: &ToyRows) -> bool { Toy::rows_empty(rows) }

		fn apply_rows(txn: &WriteTransaction, rows: &ToyRows) -> Result<(), String> {
			if REFUSE.load(Ordering::Relaxed) {
				return Err("the disk said no".into());
			}
			Toy::apply_rows(txn, rows)
		}

		fn import(txn: &WriteTransaction, data: &ToyData) -> Result<(), String> {
			Toy::import(txn, data)
		}

		fn export(txn: &ReadTransaction) -> Result<ToyData, String> { Toy::export(txn) }

		fn tables() -> &'static [&'static str] { Toy::tables() }

		fn table_len(txn: &ReadTransaction, name: &str) -> Result<u64, String> {
			Toy::table_len(txn, name)
		}

		fn cat(txn: &ReadTransaction, id: &str) -> Result<Option<serde_json::Value>, String> {
			Toy::cat(txn, id)
		}
	}

	/// The core's whole life in one file: a verified import gives the spine
	/// a world, commits journal, the CLI verbs answer, and a reopen finds
	/// the same world at the same seq.
	#[test]
	fn a_spine_imports_once_commits_and_reads_back() {
		let dir = tmp("core");
		let spine = spine_at(&dir);
		assert!(!spine.has_world(), "a fresh spine holds no world");
		spine.import(&data(&[(1, "a")])).unwrap();
		assert!(spine.has_world());

		// One commit: rows + op in one transaction, seqs answered
		let mut rows = ToyRows::default();
		rows.put.push((2, "b".into()));
		let seqs = spine.commit(
			rows,
			vec![ToyOp::Put {
				id: 2,
				text: "b".into(),
			}],
			"anna",
			true,
		);
		assert_eq!(seqs, vec![1], "seqs start at 1");
		assert_eq!(spine.export().unwrap(), data(&[(1, "a"), (2, "b")]));

		// The CLI's verbs, off the same handle a stopped box would open
		let ls = spine.ls().unwrap();
		assert!(ls.contains(&("notes".into(), 2)));
		assert!(ls.iter().any(|(name, _)| name == "oplog"));
		assert_eq!(spine.cat("2").unwrap(), Some(j!("b")));
		assert_eq!(spine.cat("9").unwrap(), None);
		let tail = spine.oplog_tail(5);
		assert_eq!(tail.len(), 1);
		assert_eq!(tail[0].actor, "anna");

		// Reopened: the world, the state and the seq counter survive
		drop(spine);
		let mut spine = spine_at(&dir);
		assert!(spine.has_world(), "redb is the truth now, and says so");
		assert_eq!(spine.oplog_end(), 2);
		assert_eq!(spine.export().unwrap(), data(&[(1, "a"), (2, "b")]));
		spine.compact().unwrap();
		assert_eq!(spine.export().unwrap(), data(&[(1, "a"), (2, "b")]));
	}

	/// A commit that can't land says so to whoever asked, counts itself,
	/// and leaves nothing half-written — the swallowing door keeps its
	/// old shape beside it (R7, `docs/kurji.md`, "Hardening (2026-09-09)").
	#[test]
	fn a_failed_commit_says_so_and_counts_itself() {
		let dir = tmp("commit_failure");
		let spine: Spine<Fickle> = Spine::open(&dir.join("spine.redb")).unwrap();
		spine.import(&data(&[(1, "a")])).unwrap();
		assert_eq!(spine.commit_failures(), 0, "a healthy spine has none");

		let seqs = spine
			.try_commit(put(2, "b"), vec![op(2, "b")], "anna", true)
			.unwrap();
		assert_eq!(seqs, vec![1], "a commit that lands answers its seqs");
		assert_eq!(spine.commit_failures(), 0);

		REFUSE.store(true, Ordering::Relaxed);
		// The fallible door hands the reason to its caller...
		let e = spine
			.try_commit(put(3, "c"), vec![op(3, "c")], "anna", true)
			.unwrap_err();
		assert!(e.contains("the disk said no"), "the reason travels: {e}");
		// ...the swallowing one keeps answering "no seqs"...
		assert!(
			spine
				.commit(put(4, "d"), vec![op(4, "d")], "anna", true)
				.is_empty()
		);
		// ...and both are counted
		assert_eq!(spine.commit_failures(), 2);

		REFUSE.store(false, Ordering::Relaxed);
		assert_eq!(
			spine.export().unwrap(),
			data(&[(1, "a"), (2, "b")]),
			"a refused transaction leaves nothing behind"
		);
		assert!(
			spine
				.try_commit(ToyRows::default(), vec![], "", true)
				.unwrap()
				.is_empty(),
			"an empty batch never reaches the disk, so it can't fail"
		);
		assert_eq!(
			spine.commit_failures(),
			2,
			"monotonic, and only real failures"
		);
	}

	/// **Marks gate the trim** (`docs/persistence.md`, "Checkpoints, deltas,
	/// trim"): A holds three of anna's facts and one of john's, B holds only
	/// anna's first, so A's floor from B's head is `{anna: 1, john: silent}`
	/// — after a checkpoint anna #1 goes, anna #2/#3 and john's stay, and A's
	/// marks still name all four.
	/// A peer with no believable head withholds everything; no peers at all
	/// (`None`) lets the checkpoint gate drop everything the base covers
	/// behind the cut. The schema is [`Tally`], the model that folds over its
	/// base; [`Toy`] cannot, and a trim with no base drops nothing
	/// (`a_trim_without_a_base_drops_nothing`).
	#[test]
	fn marks_gate_the_trim() {
		let dir = tmp("marks_gate");
		let a = Spine::<Tally>::open(&dir.join("a.redb")).unwrap();
		a.import(&TallyData::default()).unwrap();
		for (author, by) in [("anna", 1i64), ("anna", 2), ("anna", 3), ("john", 4)] {
			a.commit(
				TallyRows::default(),
				vec![TallyOp::Add {
					key: format!("{author}{by}"),
					by,
				}],
				author,
				true,
			);
		}
		let b = Spine::<Tally>::open(&dir.join("b.redb")).unwrap();
		b.import(&TallyData::default()).unwrap();
		b.commit(
			TallyRows::default(),
			vec![TallyOp::Add {
				key: "anna1".into(),
				by: 1,
			}],
			"anna",
			true,
		);

		// B's head carries `b.marks()`: one anna fact, and no john at all.
		let floor = b.marks();
		assert_eq!(floor.get("anna"), 1);
		assert_eq!(floor.get("john"), 0, "silence is not a claim");

		let cp = a.checkpoint_at(5, get_secs()).unwrap();
		// What makes a drop safe: the base the checkpoint is the cut of. The
		// seal lane installs it first; here by hand, so the gate's own answer
		// stays legible.
		a.install_base(cp.seq, &a.fold()).unwrap();
		let trimmed = a.oplog_trim_marks(cp.seq, Some(&floor));
		assert_eq!(trimmed.dropped, 1, "only anna #1 goes");
		assert_eq!(
			trimmed.withheld,
			vec![("anna".to_string(), 3), ("john".to_string(), 1)],
			"what the floor does not cover yet stays"
		);
		assert_eq!(authors(&a), vec!["anna", "anna", "john"]);
		assert_eq!(a.marks().get("anna"), 3, "the dropped count is remembered");
		assert_eq!(a.marks().get("john"), 1);

		// A peer with no believable head proves nothing: an empty floor
		// names nobody, so the gate withholds every author.
		let trimmed = a.oplog_trim_marks(cp.seq, Some(&Marks::default()));
		assert_eq!(trimmed.dropped, 0);
		assert_eq!(trimmed.withheld, vec![
			("anna".to_string(), 3),
			("john".to_string(), 1)
		]);
		assert_eq!(authors(&a), vec!["anna", "anna", "john"], "nothing moved");

		// No peers at all: the checkpoint gate alone applies, and everything
		// the base covers behind the cut goes.
		let trimmed = a.oplog_trim_marks(cp.seq, None);
		assert_eq!(trimmed.dropped, 3);
		assert!(trimmed.withheld.is_empty());
		assert!(authors(&a).is_empty(), "nothing is left behind the cut");
		assert_eq!(a.marks().get("anna"), 3, "marks survive the log");
		assert_eq!(a.marks().get("john"), 1);
		assert_eq!(
			a.fold().counts.get("anna1"),
			Some(&1),
			"the fold still is the whole"
		);

		// And the ledger is durable: a reopen still names every fact.
		drop(a);
		let a = Spine::<Tally>::open(&dir.join("a.redb")).unwrap();
		assert_eq!(a.marks().get("anna"), 3);
		assert_eq!(a.marks().get("john"), 1);
	}

	/// **A trim does not move an author's counter.** The facts it drops go
	/// from the log into the dropped ledger in one commit — a sum that cannot
	/// move — and the cached counters must still answer what the walk does,
	/// on either side of it. A commit after the trim numbers from there.
	#[test]
	fn a_trim_leaves_the_counter_where_marks_does() {
		let dir = tmp("counter_trim");
		let a = Spine::<Tally>::open(&dir.join("a.redb")).unwrap();
		a.import(&TallyData::default()).unwrap();
		for (author, by) in [("anna", 1i64), ("anna", 2), ("john", 4)] {
			a.commit(
				TallyRows::default(),
				vec![TallyOp::Add {
					key: format!("{author}{by}"),
					by,
				}],
				author,
				true,
			);
		}
		assert_eq!(a.next_counter("anna"), 3, "the seed sees both of anna's");

		// A base covers the cut, so the trim may drop the whole front
		let (data, seq) = a.fold_with_seq().unwrap();
		a.install_base(seq, &data).unwrap();
		let trimmed = a.oplog_trim_marks(seq, None);
		assert_eq!(trimmed.dropped, 3, "everything the base covers");
		let marks = a.marks();
		assert_eq!(marks.get("anna"), 2, "the marks did not fall");
		assert_eq!(marks.get("john"), 1);
		for author in ["anna", "john"] {
			assert_eq!(a.next_counter(author), marks.get(author) + 1, "{author}");
		}

		// …and the next fact numbers after the trim, not before it
		a.commit(
			TallyRows::default(),
			vec![TallyOp::Add {
				key: "anna9".into(),
				by: 9,
			}],
			"anna",
			true,
		);
		assert_eq!(a.next_counter("anna"), 4);
		assert_eq!(a.next_counter("anna"), a.marks().get("anna") + 1);
	}

	/// A restored head's marks raise the dropped ledger
	/// ([`Spine::seed_marks`]); the counter cache must ride that jump rather
	/// than keep a number the walk no longer agrees with.
	#[test]
	fn a_seeded_head_raises_the_counter_cache() {
		let dir = tmp("counter_seed");
		let a = spine_at(&dir);
		a.import(&ToyData::default()).unwrap();
		a.commit(Default::default(), vec![op(1, "a")], "anna", true);
		assert_eq!(a.next_counter("anna"), 2, "seeded by the commit's own read");

		// The head says anna has four facts: two the log never carried
		let mut head = Marks::default();
		head.raise("anna", 4);
		a.seed_marks(&head).unwrap();
		assert_eq!(
			a.next_counter("anna"),
			5,
			"the head's coverage is the floor"
		);
		assert_eq!(
			a.marks().get("anna") + 1,
			5,
			"…and that is what the walk says"
		);
		assert_eq!(
			a.next_counter("john"),
			1,
			"an author the head is silent about"
		);
	}

	/// The log's surviving authors, in seq order — enough to see which facts
	/// stayed behind a trim.
	fn authors(spine: &Spine<Tally>) -> Vec<String> {
		spine
			.oplog_since(0, usize::MAX)
			.iter()
			.map(|entry| entry.actor.clone())
			.collect()
	}

	/// **Marks are counted by a streaming walk** (the 2026-09-11 review,
	/// Q4): [`Spine::oplog_for_each`] hands every entry over exactly once, in
	/// seq order — the coverage [`Spine::marks`] counts on, with no collected
	/// `Vec` of the corpus in the path the seal lane wakes to. (What a cell
	/// can't witness cheaply is the absence of that allocation; the walk's
	/// one-entry-at-a-time shape is the structural answer, and this pins its
	/// order and counts.)
	#[test]
	fn the_marks_walk_hands_every_entry_over_once_in_seq_order() {
		let dir = tmp("marks_walk");
		let spine = spine_at(&dir);
		spine.import(&ToyData::default()).unwrap();
		for (author, id) in [("anna", 1u64), ("john", 2), ("anna", 3)] {
			spine.commit(put(id, "x"), vec![op(id, "x")], author, true);
		}

		let mut seen: Vec<(u64, String)> = Vec::new();
		spine
			.oplog_for_each(|entry| seen.push((entry.seq, entry.actor)))
			.unwrap();
		assert_eq!(seen, vec![
			(1, "anna".to_string()),
			(2, "john".to_string()),
			(3, "anna".to_string()),
		]);

		// …and the walk's counts are the marks: one per entry, per author.
		let marks = spine.marks();
		assert_eq!(marks.get("anna"), 2);
		assert_eq!(marks.get("john"), 1);
	}

	/// **A trim with no base drops nothing.** The base is what makes a drop
	/// safe: the fold would otherwise lose the facts behind the cut, and
	/// every reader built on it — a row diff, a restore — would regress. So
	/// the gate withholds every author the cut would have taken, floor or no
	/// floor, and the cost stays on disk where it can be seen.
	#[test]
	fn a_trim_without_a_base_drops_nothing() {
		let dir = tmp("trim_no_base");
		let spine = Spine::<Tally>::open(&dir.join("spine.redb")).unwrap();
		spine.import(&TallyData::default()).unwrap();
		for (author, key) in [("anna", "a"), ("anna", "b"), ("john", "c")] {
			spine.commit(
				TallyRows::default(),
				vec![TallyOp::Add {
					key: key.into(),
					by: 1,
				}],
				author,
				true,
			);
		}
		let trimmed = spine.oplog_trim_marks(4, None);
		assert_eq!(trimmed.dropped, 0, "no base covers the cut");
		assert_eq!(trimmed.withheld, vec![
			("anna".to_string(), 2),
			("john".to_string(), 1)
		]);
		assert_eq!(authors(&spine), vec!["anna", "anna", "john"]);

		// A live floor moves nothing either: the gate is closed below the
		// base, whatever the peers say.
		let trimmed = spine.oplog_trim_marks(4, Some(&Marks::default()));
		assert_eq!(trimmed.dropped, 0);
		assert_eq!(authors(&spine).len(), 3);
	}

	/// **A base caps the trim at its cut.** `keep_from` may say five, but a
	/// fact above the newest base is not inside the fold the base holds —
	/// dropping it would trim past what the base covers.
	#[test]
	fn a_base_caps_the_trim() {
		let dir = tmp("trim_cap");
		let spine = Spine::<Tally>::open(&dir.join("spine.redb")).unwrap();
		spine.import(&TallyData::default()).unwrap();
		for (author, key) in [("anna", "a"), ("anna", "b")] {
			spine.commit(
				TallyRows::default(),
				vec![TallyOp::Add {
					key: key.into(),
					by: 1,
				}],
				author,
				true,
			);
		}
		// The base at seq 3 covers ops 1 and 2; op 3 lands above it.
		let base = spine.fold();
		spine.install_base(3, &base).unwrap();
		spine.commit(
			TallyRows::default(),
			vec![TallyOp::Add {
				key: "c".into(),
				by: 1,
			}],
			"anna",
			true,
		);
		let trimmed = spine.oplog_trim_marks(5, None);
		assert_eq!(trimmed.dropped, 2, "only what the base covers goes");
		assert_eq!(
			authors(&spine),
			vec!["anna"],
			"the fact above the cut stays"
		);
		assert_eq!(spine.marks().get("anna"), 3, "the drop is remembered");
		assert_eq!(
			spine.fold().counts.values().sum::<i64>(),
			3,
			"base + the surviving op is still the whole tally"
		);
	}

	/// **An unreadable base is not "no base"** (the 2026-09-11 review,
	/// Q6). [`Spine::base`] answers `Ok(None)` only when nothing was ever
	/// checkpointed; a row that is there and won't parse is an `Err`, so a
	/// caller with a trimmed log cannot fold it as prefix-less — and the seal
	/// lane refuses to cut a checkpoint from that fold
	/// (`spine::seal::tests::a_checkpoint_refuses_over_an_unreadable_base`).
	#[test]
	fn an_unreadable_base_is_not_no_base() {
		let dir = tmp("base_honest");
		let spine = Spine::<Tally>::open(&dir.join("spine.redb")).unwrap();
		spine.import(&TallyData::default()).unwrap();

		// Never checkpointed: the one answer `None` is allowed to mean.
		assert!(matches!(spine.base(), Ok(None)), "no base is Ok(None)");

		// A base a capable lane installed, read back at its cut.
		spine.install_base(1, &TallyData::default()).unwrap();
		assert!(
			matches!(spine.base(), Ok(Some((1, _)))),
			"an installed base reads back"
		);

		// Corruption: the row is there. The answer must not fall back into
		// "never checkpointed" — that is how a trimmed log folds without its
		// prefix and how the wrong fold gets installed as the next base.
		let txn = spine.db.begin_write().unwrap();
		{
			let mut table = txn.open_table(BASE).unwrap();
			table
				.insert(K_BASE, b"{ this is not a base row".as_slice())
				.unwrap();
		}
		txn.commit().unwrap();
		let err = spine
			.base()
			.expect_err("a base row that won't read is an error");
		assert!(
			err.contains("base row"),
			"the refusal names what won't read: {err}"
		);
	}

	/// The service's policy keys ride the core's config table — written,
	/// read back, and healed away without touching anything else.
	#[test]
	fn config_rows_hold_the_policy_keys() {
		let dir = tmp("config");
		let spine = spine_at(&dir);
		spine.import(&ToyData::default()).unwrap();

		assert_eq!(spine.config_get::<bool>("allow_things"), None);
		spine.config_put("allow_things", &true).unwrap();
		assert_eq!(spine.config_get("allow_things"), Some(true));

		assert!(spine.config_del(&["allow_things", "never_was"]).unwrap());
		assert_eq!(spine.config_get::<bool>("allow_things"), None);
		assert!(
			!spine.config_del(&["allow_things"]).unwrap(),
			"a heal that finds nothing says so (and writes nothing)"
		);
		assert!(spine.has_world(), "the world never went anywhere");
	}
}
