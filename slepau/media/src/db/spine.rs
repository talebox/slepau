//! The spine (docs/anchor.md, M0b): redb is the truth on disk, behind the
//! *existing* `DB` API.
//!
//! **The shape is write-through.** The hot indexes stay in memory exactly
//! as before — every read path (the planner, the views, the tree walks)
//! is untouched — and every mutation commits its rows here, plus its
//! [`Op`] into the op-log, in one transaction. This is deliberately the
//! lower-risk half of the anchor's ask: the spine on disk behind the
//! fixed API, not a rewrite of every read. v1 loads the indexes at boot
//! with one range scan per table ([`load`]); the honesty benchmark in the
//! tests measures what that costs at scale.
//!
//! **Durability is two-speed.** Rare, precious commits (`del`, a tier
//! flip, a tree op, a finished conversion) fsync immediately. The batched
//! hot paths — an ingest's thousand parts, the count-bump hints — commit
//! with [`Durability::None`] (atomic, crash-consistent, not yet synced)
//! and a door ends its request with one [`Spine::barrier`]: one fsync per
//! request, never one per record, and nothing is acknowledged to a client
//! before it is durable. A kill -9 between the two loses only work that
//! was never answered — redb recovers to the last durable commit, whole.
//!
//! **Boot.** [`boot`] opens `MEDIA_FOLDER/spine.redb`. Initialized →
//! it is the truth and the savefile is ignored. Not yet → the common
//! recovery ladder (savefile, pool head, legacy backups) is read one
//! last time and imported in a single transaction; a crash mid-import
//! leaves no marker and the next boot simply imports again.

use std::{
	collections::HashMap,
	path::{Path, PathBuf},
	sync::atomic::{AtomicU64, Ordering},
};

use common::{conf::Conf, utils::get_secs};
use log::{error, info};
use media::MEDIA_FOLDER;
use redb::{
	Database, Durability, ReadableDatabase, ReadableTable, ReadableTableMetadata,
	TableDefinition,
};

use super::{
	DB, Media, MediaId,
	def::DBData,
	oplog::{Op, OpEntry},
	tree::{Entry, EntryId, Tree, TreeData},
};

/// `id → Media` (JSON) — the records, whole. Versions, counts and probes
/// ride along: they're derived, but they're cheap here and losing them
/// would re-run real work.
const RECORDS: TableDefinition<u64, &[u8]> = TableDefinition::new("records");
/// `(owner, id) → ()` — one row per ownership; the `by_owner` index is
/// this table, hot in memory.
const OWNERS: TableDefinition<(&str, u64), ()> = TableDefinition::new("owners");
/// `id → BTreeSet<ClaimSource>` (JSON) — the reference registry.
const CLAIMS: TableDefinition<u64, &[u8]> = TableDefinition::new("claims");
/// `id → Entry` (JSON) — the tree's inode table.
const ENTRIES: TableDefinition<u64, &[u8]> = TableDefinition::new("tree_entries");
/// `(parent, name) → id` — the tree's directory slots, range-scannable by
/// parent exactly like the in-memory `BTreeMap`.
const CHILDREN: TableDefinition<(u64, &str), u64> = TableDefinition::new("tree_children");
/// `(owner, ts, id) → ()` — the timeline's index: dated records only,
/// range-scannable per owner in timestamp order. Derived from the
/// records (each carries its `taken`), maintained write-through so a
/// future lazy read path can page it straight off disk.
const TAKEN: TableDefinition<(&str, i64, u64), ()> = TableDefinition::new("taken");
/// The scalars: `allow_public_post`, the `initialized` marker, the
/// op-log's next seq.
const CONFIG: TableDefinition<&str, &[u8]> = TableDefinition::new("config");
/// `seq → OpEntry` (JSON) — the op-log (see [`super::oplog`]).
const OPLOG: TableDefinition<u64, &[u8]> = TableDefinition::new("oplog");

const K_INITIALIZED: &str = "initialized";
const K_NEXT_SEQ: &str = "oplog_next_seq";
const K_PUBLIC_POST: &str = "allow_public_post";
/// Legacy rows: the version policies used to be stamped in at import,
/// freezing the initializing binary's defaults into every box — policy is
/// code now (`INITIAL_VERSIONS`/`DEFAULT_VERSION`), and these keys exist
/// only so [`Spine::drop_policy_rows`] can delete them.
const K_INITIAL_VERSIONS: &str = "initial_versions";
const K_DEFAULT_VERSION: &str = "default_version";
/// The public-claim grants (`DB::public_sources`), whole — the set is
/// small (one row per publicly shared referrer).
const K_PUBLIC_SOURCES: &str = "public_sources";

/// Where the spine lives: under the media data folder, beside the blobs.
pub fn path() -> PathBuf { Path::new(MEDIA_FOLDER.as_str()).join("spine.redb") }

/// The row-level half of one commit. Deletes apply before puts, per
/// table, so a batch that vacates a slot and refills it lands right.
#[derive(Default)]
pub struct Rows {
	pub records_put: Vec<Media>,
	pub records_del: Vec<MediaId>,
	pub owners_put: Vec<(String, MediaId)>,
	pub owners_del: Vec<(String, MediaId)>,
	pub claims_put: Vec<(MediaId, Vec<u8>)>,
	pub claims_del: Vec<MediaId>,
	pub entries_put: Vec<Entry>,
	pub entries_del: Vec<EntryId>,
	pub children_put: Vec<(EntryId, String, EntryId)>,
	pub children_del: Vec<(EntryId, String)>,
	pub taken_put: Vec<(String, i64, MediaId)>,
	pub taken_del: Vec<(String, i64, MediaId)>,
	/// The whole grants set, re-stated — [`K_PUBLIC_SOURCES`]'s new value.
	pub public_put: Option<Vec<u8>>,
}

impl Rows {
	fn is_empty(&self) -> bool {
		self.records_put.is_empty()
			&& self.records_del.is_empty()
			&& self.owners_put.is_empty()
			&& self.owners_del.is_empty()
			&& self.claims_put.is_empty()
			&& self.claims_del.is_empty()
			&& self.entries_put.is_empty()
			&& self.entries_del.is_empty()
			&& self.children_put.is_empty()
			&& self.children_del.is_empty()
			&& self.taken_put.is_empty()
			&& self.taken_del.is_empty()
			&& self.public_put.is_none()
	}
}

pub struct Spine {
	db: Database,
	/// The op-log's next seq, kept here (and in [`CONFIG`], transactionally)
	/// rather than derived from the last key — a trimmed-empty log must not
	/// restart at zero.
	next_seq: AtomicU64,
}

impl std::fmt::Debug for Spine {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "Spine(seq {})", self.next_seq.load(Ordering::Relaxed))
	}
}

impl Spine {
	pub fn open(path: &Path) -> Result<Self, String> {
		if let Some(parent) = path.parent() {
			std::fs::create_dir_all(parent).ok();
		}
		let db = Database::create(path).map_err(|e| e.to_string())?;
		// Seqs start at 1, so `oplog_since(0, …)` is "everything"
		let next_seq = read_config(&db, K_NEXT_SEQ)
			.and_then(|v| serde_json::from_slice(&v).ok())
			.unwrap_or(1u64);
		Ok(Self {
			db,
			next_seq: AtomicU64::new(next_seq),
		})
	}

	/// Has a savefile (or an empty world) been imported here already? Set
	/// in the same transaction as the import, so a crash mid-import means
	/// "not yet" and the next boot imports again.
	pub fn initialized(&self) -> bool { read_config(&self.db, K_INITIALIZED).is_some() }

	/// The one-time import: every state table written from the savefile's
	/// shape in a single transaction, counts verified before the commit,
	/// marker last-but-together. A count that doesn't match aborts the
	/// transaction — no marker, nothing half-adopted, the savefile intact.
	fn import(&self, data: &DBData) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut txn = self.db.begin_write().map_err(|e| err(&e))?;
		txn.set_durability(Durability::Immediate).ok();
		{
			let mut records = txn.open_table(RECORDS).map_err(|e| err(&e))?;
			for media in &data.media {
				records
					.insert(media.id.inner(), json(media)?.as_slice())
					.map_err(|e| err(&e))?;
			}
			let mut owners = txn.open_table(OWNERS).map_err(|e| err(&e))?;
			for (owner, ids) in &data.by_owner {
				for id in ids {
					owners
						.insert((owner.as_str(), id.inner()), ())
						.map_err(|e| err(&e))?;
				}
			}
			let mut claims = txn.open_table(CLAIMS).map_err(|e| err(&e))?;
			for (id, sources) in &data.claims {
				claims
					.insert(id.inner(), json(sources)?.as_slice())
					.map_err(|e| err(&e))?;
			}
			let tree = TreeData::from(&data.tree);
			let mut entries = txn.open_table(ENTRIES).map_err(|e| err(&e))?;
			for entry in &tree.entries {
				entries
					.insert(entry.id.inner(), json(entry)?.as_slice())
					.map_err(|e| err(&e))?;
			}
			let mut children = txn.open_table(CHILDREN).map_err(|e| err(&e))?;
			for (parent, name, id) in &tree.children {
				children
					.insert((parent.inner(), name.as_str()), id.inner())
					.map_err(|e| err(&e))?;
			}
			// The timeline's index: one row per (owner, dated record)
			let mut taken = txn.open_table(TAKEN).map_err(|e| err(&e))?;
			let dated: HashMap<u64, i64> = data
				.media
				.iter()
				.filter_map(|m| m.taken.map(|t| (m.id.inner(), t.ts)))
				.collect();
			let mut taken_rows = 0usize;
			for (owner, ids) in &data.by_owner {
				for id in ids {
					if let Some(ts) = dated.get(&id.inner()) {
						taken
							.insert((owner.as_str(), *ts, id.inner()), ())
							.map_err(|e| err(&e))?;
						taken_rows += 1;
					}
				}
			}
			// Verify the counts before anything commits: what the savefile
			// said is what the tables hold, or none of this happened
			let owner_rows: usize = data.by_owner.values().map(|ids| ids.len()).sum();
			let verify = [
				(
					"records",
					records.len().map_err(|e| err(&e))?,
					data.media.len(),
				),
				("owners", owners.len().map_err(|e| err(&e))?, owner_rows),
				(
					"claims",
					claims.len().map_err(|e| err(&e))?,
					data.claims.len(),
				),
				(
					"entries",
					entries.len().map_err(|e| err(&e))?,
					tree.entries.len(),
				),
				(
					"children",
					children.len().map_err(|e| err(&e))?,
					tree.children.len(),
				),
				("taken", taken.len().map_err(|e| err(&e))?, taken_rows),
			];
			for (table, got, expected) in verify {
				if got != expected as u64 {
					return Err(format!(
						"The import lost rows: {table} holds {got}, the savefile said {expected}."
					));
				}
			}
			let mut config = txn.open_table(CONFIG).map_err(|e| err(&e))?;
			config
				.insert(K_PUBLIC_POST, json(&data.allow_public_post)?.as_slice())
				.map_err(|e| err(&e))?;
			if !data.public_sources.is_empty() {
				config
					.insert(K_PUBLIC_SOURCES, json(&data.public_sources)?.as_slice())
					.map_err(|e| err(&e))?;
			}
			config
				.insert(K_INITIALIZED, json(&true)?.as_slice())
				.map_err(|e| err(&e))?;
			// The op-log table exists from day one, even empty
			txn.open_table(OPLOG).map_err(|e| err(&e))?;
		}
		txn.commit().map_err(|e| err(&e))
	}

	/// Everything back out, savefile-shaped — one range scan per table.
	/// [`DB::from`] then rebuilds the derived indexes exactly as a
	/// savefile load always has.
	fn export(&self) -> Result<DBData, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let txn = self.db.begin_read().map_err(|e| err(&e))?;
		let mut data = DBData {
			allow_public_post: read_config(&self.db, K_PUBLIC_POST)
				.and_then(|v| serde_json::from_slice(&v).ok())
				.unwrap_or(false),
			..Default::default()
		};
		data.public_sources = read_config(&self.db, K_PUBLIC_SOURCES)
			.and_then(|v| serde_json::from_slice(&v).ok())
			.unwrap_or_default();

		let records = txn.open_table(RECORDS).map_err(|e| err(&e))?;
		for row in records.range::<u64>(..).map_err(|e| err(&e))? {
			let (_, v) = row.map_err(|e| err(&e))?;
			let media: Media = serde_json::from_slice(v.value()).map_err(|e| err(&e))?;
			data.media.push(media);
		}
		let owners = txn.open_table(OWNERS).map_err(|e| err(&e))?;
		for row in owners.range::<(&str, u64)>(..).map_err(|e| err(&e))? {
			let (k, _) = row.map_err(|e| err(&e))?;
			let (owner, id) = k.value();
			data
				.by_owner
				.entry(owner.to_string())
				.or_default()
				.insert(id.into());
		}
		let claims = txn.open_table(CLAIMS).map_err(|e| err(&e))?;
		for row in claims.range::<u64>(..).map_err(|e| err(&e))? {
			let (k, v) = row.map_err(|e| err(&e))?;
			data.claims.insert(
				k.value().into(),
				serde_json::from_slice(v.value()).map_err(|e| err(&e))?,
			);
		}
		let mut tree = TreeData::default();
		let entries = txn.open_table(ENTRIES).map_err(|e| err(&e))?;
		for row in entries.range::<u64>(..).map_err(|e| err(&e))? {
			let (_, v) = row.map_err(|e| err(&e))?;
			tree
				.entries
				.push(serde_json::from_slice(v.value()).map_err(|e| err(&e))?);
		}
		let children = txn.open_table(CHILDREN).map_err(|e| err(&e))?;
		for row in children.range::<(u64, &str)>(..).map_err(|e| err(&e))? {
			let (k, v) = row.map_err(|e| err(&e))?;
			let (parent, name) = k.value();
			tree
				.children
				.push((parent.into(), name.to_string(), v.value().into()));
		}
		data.tree = Tree::from(tree);
		Ok(data)
	}

	/// One-time heal: spines initialized before policy moved back into code
	/// carry the stamping binary's `initial_versions`/`default_version` —
	/// rows nothing reads anymore. Deleted so nobody ever mistakes them for
	/// config again; a no-op (txn dropped, nothing written) once they're gone.
	fn drop_policy_rows(&self) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let txn = self.db.begin_write().map_err(|e| err(&e))?;
		let stale = {
			let mut config = txn.open_table(CONFIG).map_err(|e| err(&e))?;
			let a = config
				.remove(K_INITIAL_VERSIONS)
				.map_err(|e| err(&e))?
				.is_some();
			let b = config
				.remove(K_DEFAULT_VERSION)
				.map_err(|e| err(&e))?
				.is_some();
			a || b
		};
		if stale {
			txn.commit().map_err(|e| err(&e))?;
			info!("Dropped the spine's stale policy rows — policy is code now.");
		}
		Ok(())
	}

	/// The write-through: one transaction of row changes plus their ops.
	/// `durable: false` is the batch lane — atomic and crash-consistent,
	/// synced by the next durable commit (see [`Spine::barrier`]).
	///
	/// Answers the op-log seqs this commit wrote — what a door hands back
	/// so its caller can undo exactly what it caused (`canon::undo`).
	///
	/// A failure here is loud and non-fatal: memory stays consistent and
	/// keeps serving; the next commit tries again. The alternative —
	/// panicking mid-request over a transient disk error — trades a stale
	/// row for an outage.
	pub fn commit(&self, rows: Rows, ops: Vec<Op>, actor: &str, durable: bool) -> Vec<u64> {
		if rows.is_empty() && ops.is_empty() {
			return Vec::new();
		}
		match self.try_commit(rows, ops, actor, durable) {
			Ok(seqs) => seqs,
			Err(e) => {
				error!("The spine couldn't commit: {e}");
				Vec::new()
			},
		}
	}

	fn try_commit(
		&self,
		rows: Rows,
		ops: Vec<Op>,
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
			let mut records = txn.open_table(RECORDS).map_err(|e| err(&e))?;
			for id in &rows.records_del {
				records.remove(id.inner()).map_err(|e| err(&e))?;
			}
			for media in &rows.records_put {
				records
					.insert(media.id.inner(), json(media)?.as_slice())
					.map_err(|e| err(&e))?;
			}
			let mut owners = txn.open_table(OWNERS).map_err(|e| err(&e))?;
			for (owner, id) in &rows.owners_del {
				owners
					.remove((owner.as_str(), id.inner()))
					.map_err(|e| err(&e))?;
			}
			for (owner, id) in &rows.owners_put {
				owners
					.insert((owner.as_str(), id.inner()), ())
					.map_err(|e| err(&e))?;
			}
			let mut claims = txn.open_table(CLAIMS).map_err(|e| err(&e))?;
			for id in &rows.claims_del {
				claims.remove(id.inner()).map_err(|e| err(&e))?;
			}
			for (id, value) in &rows.claims_put {
				claims
					.insert(id.inner(), value.as_slice())
					.map_err(|e| err(&e))?;
			}
			let mut entries = txn.open_table(ENTRIES).map_err(|e| err(&e))?;
			for id in &rows.entries_del {
				entries.remove(id.inner()).map_err(|e| err(&e))?;
			}
			for entry in &rows.entries_put {
				entries
					.insert(entry.id.inner(), json(entry)?.as_slice())
					.map_err(|e| err(&e))?;
			}
			let mut children = txn.open_table(CHILDREN).map_err(|e| err(&e))?;
			for (parent, name) in &rows.children_del {
				children
					.remove((parent.inner(), name.as_str()))
					.map_err(|e| err(&e))?;
			}
			for (parent, name, id) in &rows.children_put {
				children
					.insert((parent.inner(), name.as_str()), id.inner())
					.map_err(|e| err(&e))?;
			}
			let mut taken = txn.open_table(TAKEN).map_err(|e| err(&e))?;
			for (owner, ts, id) in &rows.taken_del {
				taken
					.remove((owner.as_str(), *ts, id.inner()))
					.map_err(|e| err(&e))?;
			}
			for (owner, ts, id) in &rows.taken_put {
				taken
					.insert((owner.as_str(), *ts, id.inner()), ())
					.map_err(|e| err(&e))?;
			}
			if rows.public_put.is_some() || !ops.is_empty() {
				let mut config = txn.open_table(CONFIG).map_err(|e| err(&e))?;
				if let Some(value) = &rows.public_put {
					config
						.insert(K_PUBLIC_SOURCES, value.as_slice())
						.map_err(|e| err(&e))?;
				}
				if !ops.is_empty() {
					let mut oplog = txn.open_table(OPLOG).map_err(|e| err(&e))?;
					let time = get_secs();
					let mut seq = self.next_seq.load(Ordering::Relaxed);
					for op in ops {
						let entry = OpEntry {
							seq,
							time,
							actor: actor.into(),
							op,
						};
						oplog
							.insert(seq, json(&entry)?.as_slice())
							.map_err(|e| err(&e))?;
						seqs.push(seq);
						seq += 1;
					}
					config
						.insert(K_NEXT_SEQ, json(&seq)?.as_slice())
						.map_err(|e| err(&e))?;
					self.next_seq.store(seq, Ordering::Relaxed);
				}
			}
		}
		txn.commit().map_err(|e| err(&e))?;
		Ok(seqs)
	}

	/// One empty, durable commit: everything the batch lane wrote before
	/// this is on disk when it returns. A door calls it once per request.
	pub fn barrier(&self) {
		let commit = || -> Result<(), String> {
			let txn = self.db.begin_write().map_err(|e| e.to_string())?;
			txn.commit().map_err(|e| e.to_string())
		};
		if let Err(e) = commit() {
			error!("The spine couldn't sync: {e}");
		}
	}

	// ── the op-log's read API — what the window and the wire start from ──

	/// Where the log ends: the seq the *next* entry will get.
	pub fn oplog_end(&self) -> u64 { self.next_seq.load(Ordering::Relaxed) }

	/// The tail: every entry with `seq > after`, oldest first, up to
	/// `limit`. `oplog_since(0, …)` from a fresh follower is the wire's
	/// first pull; a `seq` cursor makes every later pull incremental.
	pub fn oplog_since(&self, after: u64, limit: usize) -> Vec<OpEntry> {
		self.oplog_read(Some, after.saturating_add(1), limit)
	}

	/// The window: entries with `from_secs <= time < to_secs`, oldest
	/// first, up to `limit`. Times are nondecreasing in seq (one clock,
	/// appended under one lock), so this is one range walk.
	pub fn oplog_between(
		&self,
		from_secs: u64,
		to_secs: u64,
		limit: usize,
	) -> Vec<OpEntry> {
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

	/// The shared walk: map each entry (`None` stops, `seq == u64::MAX`
	/// skips), starting at `from` in key order.
	fn oplog_read(
		&self,
		mut keep: impl FnMut(OpEntry) -> Option<OpEntry>,
		from: u64,
		limit: usize,
	) -> Vec<OpEntry> {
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
				let entry: OpEntry = serde_json::from_slice(v.value()).map_err(|e| err(&e))?;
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

	/// Retention: drops entries older than `cutoff_secs`, front of the log
	/// first, and returns how many went. The seq counter survives a trim —
	/// a follower's cursor stays meaningful. The window this enforces is
	/// [`media::MEDIA_HISTORY_WINDOW_SECS`]; blob GC's grace period must
	/// be ≥ it (docs/anchor.md's invariant), and reads the same constant
	/// when it arrives.
	pub fn oplog_trim(&self, cutoff_secs: u64) -> usize {
		let trim = || -> Result<usize, String> {
			let err = |e: &dyn std::fmt::Display| e.to_string();
			let txn = self.db.begin_write().map_err(|e| err(&e))?;
			let removed;
			{
				let mut table = txn.open_table(OPLOG).map_err(|e| err(&e))?;
				let mut old = Vec::new();
				for row in table.range::<u64>(..).map_err(|e| err(&e))? {
					let (k, v) = row.map_err(|e| err(&e))?;
					let entry: OpEntry = serde_json::from_slice(v.value()).map_err(|e| err(&e))?;
					if entry.time >= cutoff_secs {
						break;
					}
					old.push(k.value());
				}
				removed = old.len();
				for seq in old {
					table.remove(seq).map_err(|e| err(&e))?;
				}
			}
			txn.commit().map_err(|e| err(&e))?;
			Ok(removed)
		};
		match trim() {
			Ok(removed) => removed,
			Err(e) => {
				error!("The spine couldn't trim its op-log: {e}");
				0
			},
		}
	}
}

fn json<T: serde::Serialize>(value: &T) -> Result<Vec<u8>, String> {
	serde_json::to_vec(value).map_err(|e| e.to_string())
}

/// One config row, read outside any caller transaction.
fn read_config(db: &Database, key: &str) -> Option<Vec<u8>> {
	let txn = db.begin_read().ok()?;
	let table = txn.open_table(CONFIG).ok()?;
	let row = table.get(key).ok()??;
	Some(row.value().to_vec())
}

/// The whole spine as savefile-shaped JSON — a stopped box's state, for
/// whoever used to read `media.db.json` (talebox's `it` suite does).
/// Needs the box stopped: redb holds its file exclusively.
pub fn export_json(path: &Path) -> Result<serde_json::Value, String> {
	if !path.exists() {
		return Err(format!("No spine at {path:?}."));
	}
	let spine = Spine::open(path)?;
	let data = spine.export()?;
	serde_json::to_value(&data).map_err(|e| e.to_string())
}

/// media's boot: the spine when it's the truth, the old recovery ladder
/// (savefile → pool head → legacy backups) imported once when it isn't.
pub async fn boot(conf: &'static Conf) -> DB {
	let path = path();
	let spine = Spine::open(&path).unwrap_or_else(|e| {
		// A media that can't open its truth must not serve and quietly
		// rebuild an empty world over it
		panic!("Couldn't open the spine at {path:?}: {e}");
	});
	if spine.initialized() {
		load(spine)
	} else {
		let mut db = common::init::init::<DB>(conf).await;
		adopt(&mut db, spine);
		// The savefile is imported and verified — set it aside rather than
		// delete it, so the pre-transplant original survives verbatim. (The
		// backup loop keeps writing fresh snapshots at the old path for the
		// pool seal; those are exports of the spine's truth, never read back
		// while the marker stands.)
		let savefile = Path::new(conf.db_path.as_str());
		if savefile.is_file() {
			let aside = format!("{}.imported", conf.db_path);
			match std::fs::rename(savefile, &aside) {
				Ok(()) => info!("Savefile set aside at {aside}."),
				Err(e) => error!("Couldn't set the savefile aside at {aside}: {e}"),
			}
		}
		db
	}
}

/// Second boot onward: the spine is the truth, loaded whole into the same
/// in-memory shape a savefile load always built (heal, derived indexes,
/// `tick_all`). One range scan per table — measured in the tests' honesty
/// benchmark, and the named v1 tradeoff: correctness and the fixed API
/// over a lazy read path.
pub fn load(spine: Spine) -> DB {
	if let Err(e) = spine.drop_policy_rows() {
		// Dead rows are harmless; the load must not be
		error!("Couldn't drop the stale policy rows: {e}");
	}
	let data = spine
		.export()
		.unwrap_or_else(|e| panic!("Couldn't read the spine back: {e}"));
	info!(
		"The spine is the truth: {} media record(s), op-log at seq {}.",
		data.media.len(),
		spine.oplog_end()
	);
	let mut db = DB::from(data);
	db.spine = Some(std::sync::Arc::new(spine));
	db
}

/// First boot: whatever the ladder found — a real savefile, a pool head,
/// or an empty world — goes into the spine in one transaction, counts
/// verified before the commit, and the savefile is never read again
/// (though the backup service keeps exporting snapshots beside the pool;
/// see the module docs).
pub fn adopt(db: &mut DB, spine: Spine) {
	let data = DBData::from(&*db);
	spine
		.import(&data)
		.unwrap_or_else(|e| panic!("Couldn't import the savefile into the spine: {e}"));
	info!(
		"Imported the savefile into the spine ({} media record(s), counts verified) — \
		 redb is the truth now.",
		data.media.len()
	);
	db.spine = Some(std::sync::Arc::new(spine));
}

#[cfg(test)]
mod test {
	use std::{collections::BTreeSet, time::Instant};

	use media::test_env::{self, TmpDir};
	use serde_json::Value;

	use super::*;
	use crate::db::{
		ClaimSource,
		meta::FileMeta,
		taken::{Confidence, Taken},
		tree::{EntryKind, Stat, Tree},
	};

	fn tmp(test: &str) -> TmpDir { TmpDir::new("spine", test) }

	fn spine_at(dir: &std::path::Path) -> Spine {
		Spine::open(&dir.join("spine.redb")).unwrap()
	}

	/// A media with real content-derived metadata, like an upload's
	fn test_media(id: u64, data: &Vec<u8>) -> Media {
		Media {
			id: id.into(),
			name: format!("file_{id}.bin"),
			meta: FileMeta::from(data),
			..Default::default()
		}
	}

	fn claim(id: &str) -> ClaimSource {
		ClaimSource {
			service: "chunk".into(),
			id: id.into(),
		}
	}

	/// The whole DB as one comparable value: `DBData`'s JSON with its
	/// unordered halves (HashMap-fed arrays) sorted.
	fn canonical(db: &DB) -> Value {
		let mut v = serde_json::to_value(DBData::from(db)).unwrap();
		let sort = |arr: &mut Value, key: &str| {
			if let Some(arr) = arr.as_array_mut() {
				arr.sort_by_key(|m| m[key].as_str().map(str::to_owned));
			}
		};
		sort(&mut v["media"], "id");
		sort(&mut v["tree"]["entries"], "id");
		if let Some(owners) = v["by_owner"].as_object_mut() {
			for ids in owners.values_mut() {
				if let Some(ids) = ids.as_array_mut() {
					ids.sort_by_key(|id| id.as_str().map(str::to_owned));
				}
			}
		}
		v
	}

	/// The date ladder and the public-claim grants ride the spine: the
	/// import writes the taken index and the grants row, commits maintain
	/// them, and a reload rebuilds the same state.
	#[test]
	fn taken_rows_and_grants_survive_the_spine() {
		test_env::init();
		let dir = tmp("taken");
		let mut db = DB::default();
		let mut media = test_media(1, &vec![1u8, 2, 3]);
		media.taken = Some(Taken {
			ts: 1_562_889_600,
			confidence: Confidence::Name,
		});
		db.add(media, "john".into());
		db.set_claims(claim("note1"), [MediaId::from(1u64)].into());
		db.reconcile_public(
			"chunk",
			&["note1".into()].into(),
			["note1".into()].into(),
			false,
		);
		adopt(&mut db, spine_at(&dir));

		// Post-adopt mutations ride commits: a dated add, and a late date
		let mut media = test_media(2, &vec![4u8, 5]);
		media.taken = Some(Taken {
			ts: 1_600_000_000,
			confidence: Confidence::Exif,
		});
		db.add(media, "john".into());
		db.add(test_media(3, &vec![6u8]), "john".into());
		db.set_taken(
			3u64.into(),
			Some(Taken {
				ts: 1_700_000_000,
				confidence: Confidence::Exif,
			}),
		);
		db.persist_barrier();
		drop(db);

		let db = load(spine_at(&dir));
		let dated: Vec<MediaId> = db
			.dated_desc("john", None)
			.map(|m| m.read().unwrap().id)
			.collect();
		assert_eq!(
			dated,
			vec![3u64.into(), 2u64.into(), 1u64.into()],
			"the index rebuilt, newest capture first"
		);
		assert!(
			db.public_readable(1u64.into()),
			"the grant survived the reload"
		);
		// The on-disk index holds exactly the dated rows
		let spine = db.spine().unwrap();
		let txn = spine.db.begin_read().unwrap();
		let table = txn.open_table(TAKEN).unwrap();
		assert_eq!(table.len().unwrap(), 3);
	}

	/// M0b's boot-migration gate, in-crate: a savefile built the old way
	/// imports on first boot; the marker says redb is the truth; the second
	/// boot reads the spine and never the savefile.
	#[test]
	fn a_savefile_imports_once_then_the_spine_is_the_truth() {
		test_env::init();
		let dir = tmp("import");

		// The old world, exactly as a savefile-era media built it
		let mut old = DB::default();
		let a = old
			.add(test_media(1, &vec![1u8, 2, 3]), "alice".into())
			.read()
			.unwrap()
			.id;
		old.add_owner(a, "bob".into());
		let b = old
			.add(test_media(2, &vec![4u8, 5]), "bob".into())
			.read()
			.unwrap()
			.id;
		old.set_curated(b, false).unwrap();
		old.set_claims(claim("babab_dabab"), [a].into());
		let dir_id = old
			.tree_mut()
			.ensure_path(Tree::root(), ["hosts", "laptop"], "alice")
			.unwrap();
		let (file_id, _) = old
			.tree_mut()
			.upsert(
				dir_id,
				"a.txt",
				Stat {
					kind: EntryKind::File,
					size: 3,
					mtime: 7,
					..Default::default()
				},
				"alice",
			)
			.unwrap();
		let savefile = serde_json::to_string(&old).unwrap();

		// First boot: the ladder's parse, then the one-time import
		let mut db: DB = serde_json::from_str(&savefile).unwrap();
		let spine = spine_at(&dir);
		assert!(!spine.initialized(), "a fresh spine has no marker");
		adopt(&mut db, spine);
		let before = canonical(&db);
		// redb holds its file exclusively — the reboot needs it back
		drop(db);

		// Second boot: the marker is what skips the import — `boot` never
		// touches the ladder again
		let spine = spine_at(&dir);
		assert!(spine.initialized(), "redb is the truth now, and says so");
		let db = load(spine);
		assert_eq!(canonical(&db), before, "everything rode the transplant");

		// …readable through the same API as ever
		assert!(db.is_owner(a, "alice") && db.is_owner(a, "bob"));
		assert_eq!(db.get_all("bob").len(), 1, "the kept record stays hidden");
		assert_eq!(db.referenced_by(a), vec![claim("babab_dabab")]);
		let hash = FileMeta::from(&vec![1u8, 2, 3]).b3().unwrap();
		assert_eq!(db.get_by_hash(&hash).unwrap().read().unwrap().id, a);
		assert_eq!(db.tree().lookup(dir_id, "a.txt"), Some(file_id));
		assert_eq!(db.tree().stat(file_id).unwrap().mtime, 7);

		// …and a mutation after the load writes through like any other
		let mut db = db;
		let c = db
			.add(test_media(3, &vec![9u8]), "carol".into())
			.read()
			.unwrap()
			.id;
		db.persist_barrier();
		let again = canonical(&db);
		drop(db);
		let reloaded = load(spine_at(&dir));
		assert_eq!(canonical(&reloaded), again);
		assert!(reloaded.is_owner(c, "carol"));
	}

	/// The op-log's promise: the ops a writer journaled, replayed into a
	/// fresh DB, are the writer's state — the history window and the wire
	/// are this one identity.
	#[test]
	fn mutations_replay_from_the_op_log_to_the_same_state() {
		test_env::init();
		let dir = tmp("replay");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));

		// One of everything the log records
		let a = db
			.add(test_media(1, &vec![1u8, 2, 3]), "alice".into())
			.read()
			.unwrap()
			.id;
		db.add_owner(a, "bob".into());
		db.patch(a, Some("sunset.jpg".into()), Some(true)).unwrap();
		let b = db
			.add(test_media(2, &vec![4u8, 5]), "bob".into())
			.read()
			.unwrap()
			.id;
		db.set_curated(b, false).unwrap();
		let base = db
			.tree_mut()
			.ensure_path(Tree::root(), ["hosts", "laptop", "docs"], "alice")
			.unwrap();
		let (file_id, _) = db
			.tree_mut()
			.upsert(
				base,
				"a.txt",
				Stat {
					kind: EntryKind::File,
					size: 3,
					mtime: 7,
					..Default::default()
				},
				"alice",
			)
			.unwrap();
		let spare = db.tree_mut().mkdir(base, "spare", "alice").unwrap();
		db.tree_mut()
			.mv(file_id, spare, Some("renamed.txt"))
			.unwrap();
		let doomed = db.tree_mut().mkdir(base, "doomed", "alice").unwrap();
		db.tree_mut().rm(doomed).unwrap();
		db.flush_tree("alice");
		// A claim keeps a record past its last owner, then lets it go — the
		// orphan's removal is its own journal entry
		let c = db
			.add(test_media(3, &vec![7u8, 8]), "carol".into())
			.read()
			.unwrap()
			.id;
		db.set_claims(claim("kobab_kobab"), [c].into());
		assert!(matches!(db.del(c, "carol"), Ok(None)));
		let removed = db.set_claims(claim("kobab_kobab"), BTreeSet::new());
		assert_eq!(removed.len(), 1, "the orphan collected");
		assert!(matches!(db.del(a, "alice"), Ok(None)), "bob remains");

		let ops = db.spine().unwrap().oplog_since(0, usize::MAX);
		assert!(!ops.is_empty());
		assert!(
			ops.iter().any(|e| e.actor == "alice"),
			"actors ride the entries where they were cheap to know"
		);

		let mut fresh = DB::default();
		for entry in &ops {
			fresh.apply(&entry.op);
		}
		assert_eq!(
			canonical(&fresh),
			canonical(&db),
			"the log replays to the writer's state"
		);
	}

	/// Retention: the window trims from the front, the cursor's meaning
	/// survives — a follower never sees a seq reused.
	#[test]
	fn the_log_trims_its_window_and_the_seq_survives() {
		test_env::init();
		let dir = tmp("trim");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));

		db.add(test_media(1, &vec![1u8]), "alice".into());
		db.add(test_media(2, &vec![2u8]), "alice".into());
		let spine = db.spine().unwrap();
		let written = spine.oplog_since(0, usize::MAX);
		assert_eq!(written.len(), 2);
		assert_eq!(spine.oplog_end(), 3, "seqs start at 1");
		assert_eq!(
			spine.oplog_between(0, get_secs() + 10, usize::MAX).len(),
			2,
			"the time range sees them too"
		);

		// Everything is older than a cutoff from the future
		assert_eq!(spine.oplog_trim(get_secs() + 100), 2);
		assert!(spine.oplog_since(0, usize::MAX).is_empty());

		// The counter survived the trim: the next entry continues the line
		db.add(test_media(3, &vec![3u8]), "alice".into());
		let tail = db.spine().unwrap().oplog_since(0, usize::MAX);
		assert_eq!(tail.len(), 1);
		assert_eq!(tail[0].seq, 3, "a trimmed log never reuses a seq");
		// …and a cursor past the trim still tails correctly
		assert!(db.spine().unwrap().oplog_since(3, usize::MAX).is_empty());
	}

	/// The attic's `list` door pages with `readdir_after(parent, cursor)` —
	/// one range scan per page. The transplant must not bend that: a wide
	/// directory written through the spine and read back from disk pages to
	/// the same complete, ordered listing, page by page, no dup, no miss.
	#[test]
	fn readdir_pages_the_same_through_a_reload() {
		test_env::init();
		let dir = tmp("paging");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));

		let wide = db
			.tree_mut()
			.ensure_path(Tree::root(), ["hosts", "pc", "wide"], "anna")
			.unwrap();
		for i in 0..1000usize {
			db.tree_mut()
				.upsert(
					wide,
					&format!("file_{i:04}"),
					Stat {
						kind: EntryKind::File,
						size: i as u64,
						mtime: i as u64,
						..Default::default()
					},
					"anna",
				)
				.unwrap();
		}
		db.flush_tree("anna");
		let whole: Vec<String> = db
			.tree()
			.readdir(wide)
			.map(|(name, _)| name.to_string())
			.collect();
		assert_eq!(whole.len(), 1000);
		drop(db);

		// Reloaded from disk, the door's exact walk: pages of 137 from a
		// name cursor, until an empty page says the end
		let db = load(spine_at(&dir));
		let mut paged: Vec<String> = Vec::new();
		let mut cursor = String::new();
		loop {
			let page: Vec<String> = db
				.tree()
				.readdir_after(wide, &cursor)
				.take(137)
				.map(|(name, entry)| {
					assert!(entry.kind == EntryKind::File);
					name.to_string()
				})
				.collect();
			let Some(last) = page.last() else { break };
			cursor = last.clone();
			paged.extend(page);
		}
		assert_eq!(paged, whole, "every page, in order, no dup, no miss");
	}

	/// The storm half of the kill -9 test — only meaningful under its
	/// parent below, which points it at a spine via env and then kills it
	/// mid-write. Journals one record per durable barrier, acknowledging
	/// each in a progress file, forever.
	#[test]
	#[ignore]
	fn the_kill_storm_child_runs_forever() {
		let Some(dir) = std::env::var_os("MEDIA_SPINE_KILL_DIR") else {
			return;
		};
		let dir = std::path::PathBuf::from(dir);
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));
		let progress = dir.join("progress");
		for i in 1u64.. {
			db.add(test_media(i, &i.to_le_bytes().to_vec()), "storm".into());
			db.persist_barrier();
			// Only acknowledged (durable) work counts
			std::fs::write(&progress, i.to_string()).unwrap();
		}
	}

	/// Crash honesty: a real `kill -9` lands mid-storm. Whatever was
	/// acknowledged survives, and state and log never tear — each mutation
	/// and its op-log entry rode one transaction, so the reopened spine
	/// holds exactly the records its journal says, no half of either.
	#[test]
	fn a_kill_9_mid_storm_loses_nothing_acknowledged_and_tears_nothing() {
		test_env::init();
		let dir = tmp("kill");

		let exe = std::env::current_exe().unwrap();
		let mut child = std::process::Command::new(exe)
			.args([
				"db::spine::test::the_kill_storm_child_runs_forever",
				"--ignored",
				"--exact",
				"--nocapture",
			])
			.env("MEDIA_SPINE_KILL_DIR", &*dir)
			.stdout(std::process::Stdio::null())
			.stderr(std::process::Stdio::null())
			.spawn()
			.unwrap();

		// Let it get some acknowledged writes in, then kill -9, mid-whatever
		let progress = dir.join("progress");
		let deadline = Instant::now() + std::time::Duration::from_secs(30);
		let acknowledged = loop {
			let n: u64 = std::fs::read_to_string(&progress)
				.ok()
				.and_then(|v| v.parse().ok())
				.unwrap_or(0);
			if n >= 20 {
				break n;
			}
			assert!(Instant::now() < deadline, "the child never got going");
			std::thread::sleep(std::time::Duration::from_millis(5));
		};
		child.kill().unwrap(); // SIGKILL — no destructors, no goodbyes
		child.wait().unwrap();

		// The reopened spine: recovered whole, state and log in agreement
		let spine = spine_at(&dir);
		let data = spine.export().unwrap();
		let record_ids: BTreeSet<MediaId> = data.media.iter().map(|m| m.id).collect();
		let op_ids: BTreeSet<MediaId> = spine
			.oplog_since(0, usize::MAX)
			.iter()
			.filter_map(|entry| match &entry.op {
				Op::MediaAdd { media, .. } => Some(media.id),
				_ => None,
			})
			.collect();
		assert_eq!(
			op_ids, record_ids,
			"a mutation and its journal entry commit together or not at all"
		);
		assert_eq!(
			data.by_owner.get("storm").map(|ids| ids.len()).unwrap_or(0),
			record_ids.len(),
			"every surviving record kept its owner row"
		);
		assert!(
			record_ids.len() as u64 >= acknowledged,
			"acknowledged writes survive the kill: {} < {acknowledged}",
			record_ids.len()
		);
	}

	/// The honesty benchmark (not a gate — run with `--ignored`): what the
	/// v1 choice costs at the anchor's scale argument. Reads are the same
	/// in-memory structures as before the transplant; the new costs are the
	/// journaled writes and the boot load's range scan. 200k records +
	/// 500k tree entries, timed.
	#[test]
	#[ignore]
	fn the_honesty_benchmark_200k_records_500k_entries() {
		test_env::init();
		let dir = tmp("bench");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));

		// 200k records, one commit each — exactly what the upload/ingest
		// doors do per file — fsynced in batches like an ingest request
		let records = 200_000u64;
		let write_records = Instant::now();
		for i in 1..=records {
			db.add(test_media(i, &i.to_le_bytes().to_vec()), "anna".into());
			if i % 1000 == 0 {
				db.persist_barrier();
			}
		}
		db.persist_barrier();
		let write_records = write_records.elapsed();

		let dirs = 500usize;
		let files = 1000usize;
		let write = Instant::now();
		let base = db
			.tree_mut()
			.ensure_path(Tree::root(), ["hosts", "bench"], "anna")
			.unwrap();
		let mut first_dir = None;
		for d in 0..dirs {
			let parent = db
				.tree_mut()
				.ensure_dir(base, &format!("dir_{d:03}"), "anna")
				.unwrap();
			first_dir.get_or_insert(parent);
			for f in 0..files {
				db.tree_mut()
					.upsert(
						parent,
						&format!("file_{f:04}"),
						Stat {
							kind: EntryKind::File,
							size: f as u64,
							mtime: f as u64,
							..Default::default()
						},
						"anna",
					)
					.unwrap();
			}
			// One commit per journal batch, like the ingest door
			db.flush_tree("anna");
		}
		db.persist_barrier();
		let write = write.elapsed();

		let parent = first_dir.unwrap();
		let file = db.tree().lookup(parent, "file_0500").unwrap();

		// The unchanged read path, measured for the record
		let t = Instant::now();
		for _ in 0..10_000 {
			std::hint::black_box(db.tree().stat(file));
		}
		let stat_live = t.elapsed();
		let t = Instant::now();
		let page: Vec<_> = db
			.tree()
			.readdir_after(parent, "file_0500")
			.take(100)
			.collect();
		assert_eq!(page.len(), 100);
		let readdir_live = t.elapsed();

		// The new cost: the boot load's range scan
		drop(db);
		let t = Instant::now();
		let db = load(spine_at(&dir));
		let boot = t.elapsed();
		assert!(
			db.get(MediaId::from(records)).is_some(),
			"everything came back"
		);
		let t = Instant::now();
		for i in 1..=10_000u64 {
			std::hint::black_box(db.get(MediaId::from(i)));
		}
		let get_loaded = t.elapsed();
		let t = Instant::now();
		for _ in 0..10_000 {
			std::hint::black_box(db.tree().stat(file));
		}
		let stat_loaded = t.elapsed();
		let t = Instant::now();
		let page: Vec<_> = db
			.tree()
			.readdir_after(parent, "file_0500")
			.take(100)
			.collect();
		assert_eq!(page.len(), 100);
		let readdir_loaded = t.elapsed();

		eprintln!(
			"{records} records + {}k entries — journaled adds: {write_records:?}, \
			 journaled tree writes: {write:?} ({dirs} commits), boot load: {boot:?}, \
			 get x10k: {get_loaded:?}, stat x10k: {stat_live:?} live / {stat_loaded:?} loaded, \
			 readdir(100): {readdir_live:?} live / {readdir_loaded:?} loaded",
			dirs * files / 1000
		);
	}
}
