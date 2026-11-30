//! The spine (docs/anchor.md, M0b): redb is the truth on disk, behind the
//! *existing* `DB` API — kurji's [`Schema`] over the generic core
//! ([`common::spine`], docs/persistence.md), which kurji's spine proved
//! and then donated: the container, the op-log, the verified import and
//! the two-speed durability live there now. What's here is kurji's shape:
//! the six state tables, the row batches, the policy keys and the boot
//! ladder.
//!
//! **The shape is write-through.** The hot indexes stay in memory exactly
//! as before — every read path (the planner, the views, the tree walks)
//! is untouched — and every mutation commits its rows here, plus its
//! [`Op`] into the op-log, in one transaction. v1 loads the indexes at
//! boot with one range scan per table ([`load`]); the honesty benchmark
//! in the tests measures what that costs at scale.
//!
//! **Durability is two-speed.** Rare, precious commits (`del`, a tier
//! flip, a tree op, a finished conversion) fsync immediately. The batched
//! hot paths — an ingest's thousand parts, the count-bump hints — commit
//! unsynced and a door ends its request with one [`Spine::barrier`]: one
//! fsync per request, never one per record, and nothing is acknowledged
//! to a client before it is durable.
//!
//! **Boot.** [`boot`] opens the spine at [`path`] —
//! `<home>/kurji.spine.redb`, flat in the home beside the pool and the
//! originals folder. A spine that holds a world is the truth
//! ([`Spine::has_world`]) and the ladder is never read. Not yet → the
//! common recovery ladder (pool head, empty) is read one last time and
//! imported in a single transaction; a crash mid-import leaves no world
//! and the next boot simply imports again.

use std::{
	collections::{BTreeMap, BTreeSet, HashMap},
	io::Write,
	path::{Path, PathBuf},
	sync::Arc,
};

use common::{
	conf::Conf,
	spine::{
		Fact, Schema,
		boot::{open_signed, sign_facts},
		config_get_txn, config_put_raw_txn, config_put_txn, json,
	},
	utils::err_string as err,
};
use kurji::media_folder;
use log::{error, info};
use pool::head::Marks;
use redb::{
	ReadTransaction, ReadableTable, ReadableTableMetadata, TableDefinition,
	WriteTransaction,
};
use serde::{Deserialize, Serialize};

use super::{
	ClaimSource, DB, Media, MediaId, VersionInfo, blobs,
	def::{self, DBData},
	oplog::Op,
	plans,
	probe::Probe,
	tree::{Entry, EntryId, Tree, TreeData},
	version::VersionString,
	views::{View, ViewId},
};

/// kurji's spine: the generic core carrying [`KurjiSchema`].
pub type Spine = common::spine::Spine<KurjiSchema>;

/// `id → Media` (JSON) — the records, whole. Versions, counts and probes
/// ride along: they're derived, but they're cheap here and losing them
/// would re-run real work.
const RECORDS: TableDefinition<u64, &[u8]> = TableDefinition::new("records");
/// `(owner, id) → ()` — one row per ownership; the in-memory
/// `owner_ids` index is this table, hot.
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

/// May guests post? The row an older box was set up with — and still the
/// floor under `media.guest_posts` ([`kurji::guest_posts`]), because auth
/// is the only writer of `knobs.json` and media may not lift it across.
/// `talebox spine kurji config allow_public_post true` still turns it; the
/// settings page takes over the moment anybody saves there.
const K_PUBLIC_POST: &str = "allow_public_post";
/// The public-claim grants (`DB::public_sources`), whole — the set is
/// small (one row per publicly shared referrer).
const K_PUBLIC_SOURCES: &str = "public_sources";
/// The views (`docs/kurji.md`'s seam 2), whole — small and per-person,
/// same courtesy as `K_PUBLIC_SOURCES`: one JSON blob, not a table.
const K_VIEWS: &str = "views";
/// The runs' own state (`docs/ingest_status.md` §5), whole — one entry per
/// run id: the plan its caller announced, the clocks the box heard from it,
/// the end it announced and the receipt it left. Same courtesy as
/// [`K_VIEWS`]: a small map on one key, not a table; the box has no run
/// table to hang it on (`db::plans` says why). The key keeps the name the
/// plan map landed under; the entries have outgrown it.
pub(super) const K_INGEST_PLANS: &str = "ingest_plans";
/// Which birth-sniff generation this corpus has been healed to
/// (`probe::retag_sweep`): the one-shot pass's marker, absent on a box that
/// has never run it. It rides the spine and not the box's home because it is
/// about **this corpus** — a spine restored from an older head is owed the
/// pass again, and a fresh one must not be skipped.
pub(super) const K_SNIFF: &str = "sniff_generation";

/// The generic core's config table, opened here by name so kurji can read
/// [`K_VIEWS`]'s **raw bytes** ([`load_views`]).
///
/// `common::spine::config_get_txn` answers `Option<T>` and swallows a
/// decode error as `None`, which for a blob holding *every owner's views*
/// meant one unreadable view silently reset the whole box's view set to
/// empty — and the starters were then re-minted, so it
/// looked freshly healthy rather than broken. The core's signature is
/// right for the policy keys it was written for; this is kurji widening
/// only its own blast radius, exactly where the cost is.
const CONFIG: TableDefinition<&str, &[u8]> = TableDefinition::new("config");

/// The views this build couldn't decode: their ids, and their JSON
/// **exactly as the blob held it** — the half of [`K_VIEWS`] a write must
/// put back rather than restate ([`views_bytes`]).
///
/// It travels the same roads the decoded views do — `DB::unread_views`,
/// `DBData::unread_views`, [`Current`] — because every one of those roads
/// ends in a whole-blob write, and a hole in any of them is a newer box's
/// view erased by this one.
pub(super) type UnreadViews = BTreeMap<ViewId, serde_json::Value>;

/// The views blob, read the careful way (`docs/kurji.md`, the
/// forward-compat fix). Three outcomes, and they are three different
/// things:
///
/// - **no key** — a box that has never held a view. An empty map, quietly.
/// - **the blob decodes** — the views, whole, and nothing unread.
/// - **the blob doesn't** — every view that *can* be read is kept, one at
///   a time, and every view that *can't* is kept **verbatim** (its JSON,
///   by id). That second half is not a statistic: `K_VIEWS` is one blob
///   restated whole by every write by any owner, so it is the difference
///   between a newer box's view surviving a write here and vanishing from
///   the spine. The `error!` below names both halves.
///
/// A view carrying a filter type this build doesn't know is not a decode
/// failure at all any more: `Filter::Unknown` reads it, and the view
/// answers honest-absent (`Filter::unreadable`). The salvage below is for
/// what is left — a value shape no catch-all can cover, or a genuinely
/// corrupt row.
fn load_views(txn: &ReadTransaction) -> (HashMap<ViewId, View>, UnreadViews) {
	let Ok(table) = txn.open_table(CONFIG) else {
		return (HashMap::new(), UnreadViews::new());
	};
	match table.get(K_VIEWS) {
		Ok(Some(row)) => views_from_bytes(row.value()),
		// No key: this box has never held a view. Not a failure.
		Ok(None) => (HashMap::new(), UnreadViews::new()),
		Err(e) => {
			error!(
				"Couldn't read the views ({K_VIEWS}): {e}. Nothing was lost — they're \
				        still on disk."
			);
			(HashMap::new(), UnreadViews::new())
		},
	}
}

/// The decode half of [`load_views`], split out so the union receiver can
/// read the same blob out of a write transaction (`rows_for`). Both halves
/// come back: what decoded, and what didn't — verbatim, keyed by id.
fn views_from_bytes(raw: &[u8]) -> (HashMap<ViewId, View>, UnreadViews) {
	match serde_json::from_slice::<HashMap<ViewId, View>>(raw) {
		Ok(views) => (views, UnreadViews::new()),
		Err(e) => {
			// Per view, so one bad row costs one view and not the box.
			let salvage: UnreadViews = serde_json::from_slice(raw).unwrap_or_default();
			let mut kept = HashMap::new();
			let mut unread = UnreadViews::new();
			let mut lost = Vec::new();
			for (id, value) in salvage {
				match serde_json::from_value::<View>(value.clone()) {
					Ok(view) => {
						kept.insert(id, view);
					},
					Err(why) => {
						lost.push(format!("{id}: {why}"));
						unread.insert(id, value);
					},
				}
			}
			error!(
				"The views blob ({K_VIEWS}) didn't decode: {e}. Kept {} of them, and kept the \
				 {} this build can't read **verbatim** — they go back to disk untouched on \
				 the next write: {}",
				kept.len(),
				unread.len(),
				lost.join("; ")
			);
			(kept, unread)
		},
	}
}

/// **The one door a views blob is written through.** `K_VIEWS` is a
/// whole-map register restated by every write by any owner, so the two
/// halves are put back together here: the views this build decoded, and —
/// verbatim — the ones it couldn't ([`UnreadViews`]). Omitting the second
/// half is exactly how a newer box's view used to be erased from the
/// spine by a write somewhere else entirely.
///
/// `None` means the blob couldn't be built: the caller writes **no** row,
/// so the spine keeps the blob it has and the edit waits. Nothing is ever
/// written short.
pub(super) fn views_bytes<'a>(
	views: impl Iterator<Item = (&'a ViewId, &'a View)>,
	unread: &UnreadViews,
) -> Option<Vec<u8>> {
	let mut all: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
	for (id, view) in views {
		match serde_json::to_value(view) {
			Ok(value) => {
				all.insert(id.to_string(), value);
			},
			Err(e) => {
				error!(
					"Couldn't write the view {id}: {e}. The blob keeps what it has rather \
					 than lose the rest."
				);
				return None;
			},
		}
	}
	for (id, raw) in unread {
		if all.contains_key(id.to_string().as_str()) {
			// Can't happen — the salvage splits the blob by decodability —
			// and if it ever does, the readable copy is the one to keep.
			error!("A view is both readable and unreadable ({id}); the readable one wins.");
			continue;
		}
		all.insert(id.to_string(), raw.clone());
	}
	serde_json::to_vec(&serde_json::Value::Object(all))
		.map_err(|e| {
			error!("Couldn't write the views blob: {e}. Nothing was rewritten.");
			e
		})
		.ok()
}

/// The key prefix a run's receipt lives under, one key per `(owner, run)`
/// — `ingest_receipt\u{1f}<owner>\u{1f}<run>`. A receipt is the one end
/// that must survive a crash, so it is written at once, on its own, never
/// through the whole-map blob whose debounce a crash can outrun
/// ([`plans::DB::note_run_receipt`]); [`load_run_states`] merges the keys
/// back. The unit separator is never in an owner or a run id (an HTTP
/// header's `to_str` rejects control characters), so the spelling is
/// unambiguous.
pub(super) const K_RUN_RECEIPT: &str = "ingest_receipt";

/// The receipt key for one run ([`K_RUN_RECEIPT`]).
pub(super) fn receipt_key(owner: &str, run: &str) -> String {
	format!("{K_RUN_RECEIPT}\u{1f}{owner}\u{1f}{run}")
}

/// One run's receipt as its own config key carries it: the pair it belongs
/// to, so a map that is stale or absent can still be rebuilt from it.
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct StoredReceipt {
	pub owner: String,
	pub run: String,
	pub receipt: plans::Receipt,
}

/// The runs' state, read the plain way: the key's absence (a box that never
/// saw a run, or an old one) is an empty map, and a decode failure is
/// logged and answered as empty — a lost plan falls back to counts ("so
/// far"), a lost `seen` to the records' own newest stamp, which is the
/// absent-safe side, never a made-up total. [`load_views`]'s per-entry
/// salvage is not needed here: an entry is a few optional facts, and there
/// is no partial truth to rescue. An entry written before `seen`/`ended`/
/// `receipt` existed decodes as the plan it was (`#[serde(default)]` on
/// every new field), and the flat `{run: state}` an owner-blind build
/// wrote reads as the unowned entries [`plans::RunStates`] documents.
///
pub(super) fn load_run_states(txn: &ReadTransaction) -> plans::RunStates {
	let Ok(table) = txn.open_table(CONFIG) else {
		return plans::RunStates::default();
	};
	let mut states: plans::RunStates = match table.get(K_INGEST_PLANS) {
		Ok(Some(row)) => serde_json::from_slice(row.value()).unwrap_or_else(|e| {
			error!(
				"Couldn't read the runs' state ({K_INGEST_PLANS}): {e}. Nothing was \
				 lost — it's still on disk."
			);
			plans::RunStates::default()
		}),
		_ => plans::RunStates::default(),
	};
	// The receipts' own keys: written the moment one landed, so a crash
	// between that write and the next whole-map write leaves the map stale
	// and this key the only record of the run's end. Merged here — and an
	// entry the stale map doesn't hold at all is *created* from the key, or
	// the receipt would be durable and unreachable.
	let prefix = format!("{K_RUN_RECEIPT}\u{1f}");
	if let Ok(rows) = table.range::<&str>(prefix.as_str()..) {
		for row in rows.flatten() {
			let (key, value) = row;
			let Some(_) = key.value().strip_prefix(prefix.as_str()) else {
				break;
			};
			match serde_json::from_slice::<StoredReceipt>(value.value()) {
				Ok(stored) => {
					let entry = states.entry(&stored.owner, &stored.run);
					if entry.at == 0 {
						entry.at = stored.receipt.at;
					}
					entry.seen = entry.seen.max(stored.receipt.at);
					if entry
						.receipt
						.as_ref()
						.is_none_or(|kept| kept.at <= stored.receipt.at)
					{
						entry.receipt = Some(stored.receipt);
					}
				},
				Err(e) => error!(
					"Couldn't read a run's receipt ({}): {e}. Nothing was lost — \
					 it's still on disk.",
					key.value()
				),
			}
		}
	}
	states
}

/// Where the spine lives: [`common::home::spine`] — `<home>/kurji.spine.redb`,
/// flat in the home beside the pool and `kurji/`, not inside the latter.
/// Unlike every other path here it is the spine's own name and not
/// [`crate::media_folder`]'s: the spine is the service's estate, and the
/// folders under the home are for the bytes that are somebody's to read,
/// edit or lose.
pub fn path(conf: &Conf) -> PathBuf { conf.spine_path.clone() }

impl DB {
	/// Many record rows, one transaction — the batch lane's multi-row
	/// write ([`DB::flush_hits`], the budget eviction's row updates).
	///
	/// One `begin_write`, N inserts, one commit, `Durability::None`, and
	/// **no barrier**: whichever durable commit comes next carries them to
	/// disk. That is the whole point — the paths that call this were
	/// paying one transaction (and, for eviction, one *fsync*) per record,
	/// with the DB's guard held over every one of them (the hardening
	/// plan's P1/P2). A `DB` with no spine — every unit test — writes
	/// nothing and says so by doing nothing.
	pub(crate) fn persist_records(&self, medias: Vec<Media>) {
		if medias.is_empty() {
			return;
		}
		let rows = Rows {
			records_put: medias,
			..Default::default()
		};
		self.spine_commit(rows, vec![], "", false);
	}
}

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
	/// The whole views map, re-stated — [`K_VIEWS`]'s new value.
	pub views_put: Option<Vec<u8>>,
}

impl Rows {
	/// Whether this diff has nothing to write at all.
	///
	/// **The destructuring pattern is the point, and it has no `..`**: a
	/// row kind added to [`Rows`] stops this compiling until it is
	/// answered for. The hand-written list this replaces had the opposite
	/// failure — a field nobody listed made a touched commit read as an
	/// untouched one, silently.
	fn is_empty(&self) -> bool {
		let Rows {
			records_put,
			records_del,
			owners_put,
			owners_del,
			claims_put,
			claims_del,
			entries_put,
			entries_del,
			children_put,
			children_del,
			taken_put,
			taken_del,
			public_put,
			views_put,
		} = self;
		records_put.is_empty()
			&& records_del.is_empty()
			&& owners_put.is_empty()
			&& owners_del.is_empty()
			&& claims_put.is_empty()
			&& claims_del.is_empty()
			&& entries_put.is_empty()
			&& entries_del.is_empty()
			&& children_put.is_empty()
			&& children_del.is_empty()
			&& taken_put.is_empty()
			&& taken_del.is_empty()
			&& public_put.is_none()
			&& views_put.is_none()
	}

	/// How many row changes this diff carries — the count [`materialize`]
	/// answers with. The same exhaustive pattern, so a row kind missing
	/// from the sum is a compile error and never an undercount.
	fn touched(&self) -> usize {
		let Rows {
			records_put,
			records_del,
			owners_put,
			owners_del,
			claims_put,
			claims_del,
			entries_put,
			entries_del,
			children_put,
			children_del,
			taken_put,
			taken_del,
			public_put,
			views_put,
		} = self;
		records_put.len()
			+ records_del.len()
			+ owners_put.len()
			+ owners_del.len()
			+ claims_put.len()
			+ claims_del.len()
			+ entries_put.len()
			+ entries_del.len()
			+ children_put.len()
			+ children_del.len()
			+ taken_put.len()
			+ taken_del.len()
			+ public_put.iter().count()
			+ views_put.iter().count()
	}
}

/// Kurji's [`Schema`]: the six state tables, savefile-shaped [`DBData`],
/// the op vocabulary from [`super::oplog`].
pub struct KurjiSchema;

/// One JSON literal — the punctuation [`KurjiSchema::export_writer`]
/// supplies where the buffered path had a container do it for it.
fn lit(out: &mut dyn Write, s: &str) -> Result<(), String> {
	out.write_all(s.as_bytes()).map_err(|e| e.to_string())
}

/// One value, byte for byte as `serde_json::to_vec` would write it —
/// including as an object *key*: serde_json escapes a string key through
/// the same writer it escapes a string value through.
fn val<T: serde::Serialize + ?Sized>(out: &mut dyn Write, v: &T) -> Result<(), String> {
	serde_json::to_writer(out, v).map_err(|e| e.to_string())
}

/// **One fact's counter, beside its body** — the `Stamped` pattern auth,
/// zarci and progra use (`docs/family_services.md`, kurji).
///
/// The counter is the author's own: the ordinal of the fact in the
/// sequence *they* minted, never a wall clock and never an arrival order. A
/// box derives its next counter from every fact of that author its log
/// already holds ([`common::spine::Spine::next_counter`]), so a write made
/// after seeing a peer's fact sorts after it; two boxes that wrote
/// concurrently tie on the counter and the fold breaks the tie by author,
/// then by the fact's own id.
///
/// **The body is flattened**, so the JSON an entry has always been keeps
/// its spelling: `op` is the tag and the body sits beside it at the top
/// level. The counter defaults, so an entry written before this build
/// still reads — it sorts at zero, below anything this build mints.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Stamped {
	/// The author's ordinal for this fact.
	#[serde(default)]
	pub counter: u64,
	#[serde(flatten)]
	pub op: Op,
}

impl Stamped {
	pub fn new(counter: u64, op: Op) -> Self { Self { counter, op } }
}

impl Schema for KurjiSchema {
	const SERVICE: &'static str = "kurji";
	type Data = DBData;
	type Op = Stamped;
	type Rows = Rows;

	fn rows_empty(rows: &Rows) -> bool { rows.is_empty() }

	fn apply_rows(txn: &WriteTransaction, rows: &Rows) -> Result<(), String> {
		// The commit-failure seam the R7 door tests arm: a refusal here is
		// what a full disk gives the spine — the transaction aborts,
		// `Spine::commit_failures` counts it, the door gets the error.
		// One-shot and test-only, so production has no seam and pays
		// nothing (see `db::def::test_counters`).
		#[cfg(test)]
		if crate::db::def::test_counters::rows_refused() {
			return Err("test: the rows write said no".into());
		}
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
		if let Some(value) = &rows.public_put {
			config_put_raw_txn(txn, K_PUBLIC_SOURCES, value)?;
		}
		if let Some(value) = &rows.views_put {
			config_put_raw_txn(txn, K_VIEWS, value)?;
		}
		Ok(())
	}

	/// The one-time import: every state table written from the savefile's
	/// shape, counts verified before returning. A count that doesn't
	/// match aborts the whole transaction — no world
	/// half-adopted, nothing written.
	fn import(txn: &WriteTransaction, data: &DBData) -> Result<(), String> {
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
		config_put_txn(txn, K_PUBLIC_POST, &data.allow_public_post)?;
		if !data.public_sources.is_empty() {
			config_put_txn(txn, K_PUBLIC_SOURCES, &data.public_sources)?;
		}
		if !data.views.is_empty() || !data.unread_views.is_empty() {
			// One blob, both halves ([`views_bytes`]) — the same shape the
			// spine holds, so a savefile import can't drop what a checkpoint
			// carried.
			if let Some(blob) = views_bytes(data.views.iter(), &data.unread_views) {
				config_put_raw_txn(txn, K_VIEWS, &blob)?;
			}
		}
		if !data.run_states.is_empty() {
			config_put_txn(txn, K_INGEST_PLANS, &data.run_states)?;
		}
		Ok(())
	}

	/// Everything back out, savefile-shaped — one range scan per table.
	/// [`DB::from`] then rebuilds the derived indexes exactly as a
	/// savefile load always has.
	fn export(txn: &ReadTransaction) -> Result<DBData, String> {
		let mut data = DBData {
			allow_public_post: config_get_txn(txn, K_PUBLIC_POST).unwrap_or(false),
			..Default::default()
		};
		data.public_sources = config_get_txn(txn, K_PUBLIC_SOURCES).unwrap_or_default();
		let (views, unread) = load_views(txn);
		data.views = views.into_iter().collect();
		data.unread_views = unread;
		data.run_states = load_run_states(txn);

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

	/// [`Schema::export`]'s streaming twin (docs/ram.md, K1): the same
	/// bytes, written a row at a time, so a checkpoint never holds the
	/// corpus as a `Vec<Media>` *and* again as a 180 MB `Vec<u8>`.
	///
	/// **These bytes are a pool address.** Every field below is written in
	/// [`DBData`]'s serde order, omitted under exactly its
	/// `skip_serializing_if`, and ordered the way its `BTree*` container
	/// would have ordered it — redb's key order is the same order, which
	/// is why a range scan can stand in for the collect. A row goes through
	/// `Media`/`Entry` and back out rather than straight from the table:
	/// the stored bytes are not necessarily what serde writes today (the
	/// wire shim folds a retired field, `sorted_versions` orders the map),
	/// and `export` round-trips them too.
	///
	/// `a_streamed_export_is_the_buffered_one` is the pin. Drift here is
	/// silent dedup loss — nothing fails while it happens.
	fn export_writer(
		txn: &ReadTransaction,
		out: &mut dyn std::io::Write,
	) -> Result<(), String> {
		// serde_json writes a token at a time, so an unbuffered `out` would
		// be a syscall per brace. The seal lane hands us a `BufWriter`
		// already — this layer is then a memcpy, and a caller that forgets
		// one still pays nothing.
		let mut buffered = std::io::BufWriter::new(out);
		let out = &mut buffered;

		lit(out, "{\"allow_public_post\":")?;
		val(out, &config_get_txn(txn, K_PUBLIC_POST).unwrap_or(false))?;

		lit(out, ",\"media\":[")?;
		let records = txn.open_table(RECORDS).map_err(|e| err(&e))?;
		let mut first = true;
		for row in records.range::<u64>(..).map_err(|e| err(&e))? {
			let (_, v) = row.map_err(|e| err(&e))?;
			let media: Media = serde_json::from_slice(v.value()).map_err(|e| err(&e))?;
			if !first {
				lit(out, ",")?;
			}
			first = false;
			val(out, &media)?;
		}
		lit(out, "]")?;

		// `by_owner` is a `BTreeMap<String, BTreeSet<MediaId>>`; the owners
		// table is keyed `(owner, id)` and redb compares tuples element by
		// element, so one scan hands them over already grouped and sorted.
		lit(out, ",\"by_owner\":{")?;
		let owners = txn.open_table(OWNERS).map_err(|e| err(&e))?;
		let mut open: Option<String> = None;
		for row in owners.range::<(&str, u64)>(..).map_err(|e| err(&e))? {
			let (k, _) = row.map_err(|e| err(&e))?;
			let (owner, id) = k.value();
			if open.as_deref() == Some(owner) {
				lit(out, ",")?;
			} else {
				if open.is_some() {
					lit(out, "],")?;
				}
				val(out, owner)?;
				lit(out, ":[")?;
				open = Some(owner.to_string());
			}
			val(out, &MediaId::from(id))?;
		}
		if open.is_some() {
			lit(out, "]")?;
		}
		lit(out, "}")?;

		// An empty registry is an absent key, so a db.json from before it
		// existed round-trips unchanged (`DBData::claims`)
		let claims = txn.open_table(CLAIMS).map_err(|e| err(&e))?;
		if claims.len().map_err(|e| err(&e))? > 0 {
			lit(out, ",\"claims\":{")?;
			let mut first = true;
			for row in claims.range::<u64>(..).map_err(|e| err(&e))? {
				let (k, v) = row.map_err(|e| err(&e))?;
				let sources: BTreeSet<ClaimSource> =
					serde_json::from_slice(v.value()).map_err(|e| err(&e))?;
				if !first {
					lit(out, ",")?;
				}
				first = false;
				val(out, &MediaId::from(k.value()))?;
				lit(out, ":")?;
				val(out, &sources)?;
			}
			lit(out, "}")?;
		}

		let public: BTreeSet<ClaimSource> =
			config_get_txn(txn, K_PUBLIC_SOURCES).unwrap_or_default();
		if !public.is_empty() {
			lit(out, ",\"public_sources\":")?;
			val(out, &public)?;
		}

		// `Tree::is_empty` asks whether *`children`* is empty — a rows-only
		// tree (entries and no slots) still omits the whole key, exactly as
		// the buffered path does
		let entries = txn.open_table(ENTRIES).map_err(|e| err(&e))?;
		let children = txn.open_table(CHILDREN).map_err(|e| err(&e))?;
		if children.len().map_err(|e| err(&e))? > 0 {
			lit(out, ",\"tree\":{\"entries\":[")?;
			// `Tree::from` mints a root when the rows carry none, and the
			// export sorts by id — where a root (id 0) lands first
			let mut first = true;
			if entries
				.get(Tree::root().inner())
				.map_err(|e| err(&e))?
				.is_none()
			{
				val(out, &Tree::root_entry())?;
				first = false;
			}
			for row in entries.range::<u64>(..).map_err(|e| err(&e))? {
				let (_, v) = row.map_err(|e| err(&e))?;
				let entry: Entry = serde_json::from_slice(v.value()).map_err(|e| err(&e))?;
				if !first {
					lit(out, ",")?;
				}
				first = false;
				val(out, &entry)?;
			}
			lit(out, "],\"children\":[")?;
			let mut first = true;
			for row in children.range::<(u64, &str)>(..).map_err(|e| err(&e))? {
				let (k, v) = row.map_err(|e| err(&e))?;
				let (parent, name) = k.value();
				if !first {
					lit(out, ",")?;
				}
				first = false;
				val(
					out,
					&(EntryId::from(parent), name, EntryId::from(v.value())),
				)?;
			}
			lit(out, "]}")?;
		}

		let (views, unread) = load_views(txn);
		let views: BTreeMap<ViewId, View> = views.into_iter().collect();
		if !views.is_empty() {
			lit(out, ",\"views\":")?;
			val(out, &views)?;
		}
		// Right after `views`, the way `DBData` declares it — a keystream
		// that drifts from the buffered path is silent dedup loss
		// (`a_streamed_export_is_the_buffered_one`).
		if !unread.is_empty() {
			lit(out, ",\"unread_views\":")?;
			val(out, &unread)?;
		}

		// Same shape as the buffered path: the key stands only when there
		// are entries, and its order is `DBData`'s (a `BTreeMap`, so redb and
		// serde walk it the same way) — a keystream that drifts from the
		// buffered path is silent dedup loss. The wire name keeps the one the
		// plan map landed under; the entries have outgrown it. Read through
		// [`load_run_states`], not the blob alone: a receipt whose own key
		// landed after the last whole-map write rides the export too, or a
		// sealed head would drop the one end the crash rule protects.
		let states = load_run_states(txn);
		if !states.is_empty() {
			lit(out, ",\"run_plans\":")?;
			val(out, &states)?;
		}
		lit(out, "}")?;
		out.flush().map_err(|e| err(&e))
	}

	fn tables() -> &'static [&'static str] {
		&[
			"records",
			"owners",
			"claims",
			"tree_entries",
			"tree_children",
			"taken",
		]
	}

	fn table_len(txn: &ReadTransaction, name: &str) -> Result<u64, String> {
		match name {
			"records" => txn.open_table(RECORDS).map_err(|e| err(&e))?.len(),
			"owners" => txn.open_table(OWNERS).map_err(|e| err(&e))?.len(),
			"claims" => txn.open_table(CLAIMS).map_err(|e| err(&e))?.len(),
			"tree_entries" => txn.open_table(ENTRIES).map_err(|e| err(&e))?.len(),
			"tree_children" => txn.open_table(CHILDREN).map_err(|e| err(&e))?.len(),
			"taken" => txn.open_table(TAKEN).map_err(|e| err(&e))?.len(),
			_ => return Err(format!("media has no table named '{name}'")),
		}
		.map_err(|e| err(&e))
	}

	/// `cat <id>`: a media record by its quint, else a tree entry — the
	/// two tables a human asks about by id.
	fn cat(txn: &ReadTransaction, id: &str) -> Result<Option<serde_json::Value>, String> {
		let Ok(id) = id.parse::<MediaId>() else {
			return Err(format!("'{id}' isn't an id I recognize."));
		};
		let records = txn.open_table(RECORDS).map_err(|e| err(&e))?;
		if let Some(row) = records.get(id.inner()).map_err(|e| err(&e))? {
			return serde_json::from_slice(row.value())
				.map(Some)
				.map_err(|e| err(&e));
		}
		drop(records);
		let entries = txn.open_table(ENTRIES).map_err(|e| err(&e))?;
		if let Some(row) = entries.get(id.inner()).map_err(|e| err(&e))? {
			return serde_json::from_slice(row.value())
				.map(Some)
				.map_err(|e| err(&e));
		}
		Ok(None)
	}
}

// ── the lazy read path (docs/ram.md, K5) ─────────────────────────────
//
// The `records` table is the record of authority; the in-memory map is a
// bounded cache over it (`super::cache`). These three are the only way
// down to the rows outside a boot, and they exist so that a fill and a
// walk each cost **one** read transaction rather than one per record.

/// One record row by id — the cache's fallthrough on a miss.
/// `Ok(None)` is "no such row", which for an id the cache says exists is
/// a spine that lost a row, not a record that was never here.
pub(crate) fn read_record(spine: &Spine, id: MediaId) -> Result<Option<Media>, String> {
	let txn = spine.read_txn()?;
	let records = txn.open_table(RECORDS).map_err(|e| err(&e))?;
	match records.get(id.inner()).map_err(|e| err(&e))? {
		Some(row) => serde_json::from_slice(row.value())
			.map(Some)
			.map_err(|e| err(&e)),
		None => Ok(None),
	}
}

/// A run of record rows under **one** read transaction — what a page of
/// somebody's records costs when none of them are hot. Ids with no row
/// are simply absent from the answer.
pub(crate) fn read_records(
	spine: &Spine,
	ids: impl IntoIterator<Item = MediaId>,
) -> Result<Vec<Media>, String> {
	let txn = spine.read_txn()?;
	let records = txn.open_table(RECORDS).map_err(|e| err(&e))?;
	let mut out = Vec::new();
	for id in ids {
		if let Some(row) = records.get(id.inner()).map_err(|e| err(&e))? {
			out.push(serde_json::from_slice(row.value()).map_err(|e| err(&e))?);
		}
	}
	Ok(out)
}

/// Every record row, in id order. The callback gets the id first and the
/// row's bytes behind a closure, so a caller already holding that record
/// in memory never pays the parse — which is the common case, and the
/// reason this isn't just `Vec<Media>`.
pub(crate) fn scan_records(
	spine: &Spine,
	mut f: impl FnMut(MediaId, &mut dyn FnMut() -> Result<Media, String>) -> Result<(), String>,
) -> Result<(), String> {
	let txn = spine.read_txn()?;
	let records = txn.open_table(RECORDS).map_err(|e| err(&e))?;
	for row in records.range::<u64>(..).map_err(|e| err(&e))? {
		let (k, v) = row.map_err(|e| err(&e))?;
		let bytes = v.value();
		let mut parse = || serde_json::from_slice::<Media>(bytes).map_err(|e| err(&e));
		f(k.value().into(), &mut parse)?;
	}
	Ok(())
}

/// The whole spine as savefile-shaped JSON — a stopped box's state, for
/// whoever used to read `media.db.json` (talebox's `it` suite does).
/// Needs the box stopped: redb holds its file exclusively.
pub fn export_json(path: &Path) -> Result<serde_json::Value, String> {
	common::spine::export_json::<KurjiSchema>(path)
}

/// kurji's boot: the spine when it holds a world, the common recovery
/// ladder (pool head → empty) imported once when it doesn't.
pub fn boot(conf: &'static Conf) -> DB {
	let path = path(conf);
	let (spine, _) = open_signed::<KurjiSchema>(&path);
	if spine.has_world() {
		return load(spine);
	}
	// First boot: the recovery ladder, once
	// ([`common::spine::boot::ladder_with_marks`]), the head's marks
	// seeded on the way in.
	let (mut data, ops, marks) =
		common::spine::boot::ladder_with_marks::<KurjiSchema>(conf);
	if ops.is_empty() {
		// **Straight in** (docs/ram.md, D1). A pool head's checkpoint or
		// an empty world is already `DBData`, which is already the
		// import's shape — so it goes into the spine as it stands and the
		// ordinary load reads it back. It used to go
		// `DBData` → `DB::from` → `DBData::from(&DB)` → import, which held
		// the corpus three times over at the one moment a box is *also*
		// holding whatever the ladder just parsed.
		//
		// Importing pre-heal rows is safe because `heal` and the policy
		// stamp are a *load*'s job, not an import's — `def::hydrate` runs
		// them on every record every load, and now on every record read
		// back afterwards. The count-verified import is untouched.
		//
		// The one shape the import itself has to heal: a record from
		// before the blob store, whose original sits flat under its id
		// ([`land_flat_originals`]). No door can mint it, and only a
		// restored pre-fanout head still carries it.
		let landed = land_flat_originals(&mut data);
		import(&data, &spine);
		// The flat copies can go now that the rows naming the store are
		// durable: the lane's own "store first, record second, flat file
		// last" — its window here is one boot, not one request. A crash
		// before the import commits leaves every flat file where it was,
		// and the next boot heals again (hashing and staging are both
		// idempotent).
		for flat in landed {
			std::fs::remove_file(&flat).ok();
		}
		// The head's marks are the last step (auth's `adopt_data` is the
		// shape): the import's own facts are a fresh count, and seeding
		// the difference keeps this box's next seal from being refused as
		// a rewind against the high-water it already published.
		if !marks.is_empty() {
			spine
				.seed_marks(&marks)
				.unwrap_or_else(|e| panic!("Couldn't seed the restored marks: {e}"));
		}
		load(spine)
	} else {
		// A pool head with ops since its checkpoint. The ops are a
		// `DB`-shaped replay ([`DB::apply`]) and the *folded* state is
		// what has to be imported, so this rung keeps the fold — one
		// implementation of "ops become state", on the path where losing
		// them would be losing the last thing the box did.
		let mut db = DB::from(data);
		for entry in &ops {
			db.apply(&entry.op.op);
		}
		adopt_with_marks(&mut db, spine, marks);
		db
	}
}

/// The pre-fanout heal, at the one moment the shape can enter the spine.
///
/// A savefile from before the fanout names its original flat in
/// [`crate::media_folder`], under the record's id, and knows only the short hash.
/// Every door has hashed its bytes on the way in since M0a, so this is the
/// only producer left — and here is where the record is healed: the flat
/// file is rehashed, staged into the blob store under its full hash, and
/// the record taught it. The flat paths come back for the caller to remove
/// once the import has committed them, so no window can see neither file.
/// A record whose flat file is gone (or never was) stays `b3`-less — its
/// [`Media::original_path`] then names the (absent) flat file, the 404 it
/// already answered.
///
/// The sweep that used to do this on every boot was deleted as dead
/// machinery (merge #203): no box that took the cut can hold a `b3`-less
/// record. True — and beside the point, because the transplant is the one
/// rung that carries one in.
fn land_flat_originals(data: &mut DBData) -> Vec<PathBuf> {
	let mut landed = vec![];
	for media in &mut data.media {
		if media.meta.b3().is_some() {
			continue;
		}
		let flat = media_folder().join(media.id.to_quint());
		let Ok(b3) = blobs::hash_file(&flat) else {
			continue;
		};
		if b3.quint() != media.meta.hash() {
			log::warn!(
				"Legacy original {} hashes to {} — its record disagreed; the file wins.",
				media.id,
				b3.hex()
			);
		}
		if let Err(e) = blobs::stage(&flat, &b3) {
			log::warn!(
				"Couldn't land the flat original of {} into the blob store: {e}",
				media.id
			);
			continue;
		}
		media.meta.set_b3(b3);
		landed.push(flat);
	}
	landed
}

/// The one-time import, with the sentence a keeper reads. Refusing to
/// start is right here: a half-adopted box that serves is worse than one
/// that doesn't.
fn import(data: &DBData, spine: &Spine) {
	spine
		.import(data)
		.unwrap_or_else(|e| panic!("Couldn't import the savefile into the spine: {e}"));
	info!(
		"Imported the savefile into the spine ({} media record(s), counts verified) — \
		 redb is the truth now.",
		data.media.len()
	);
}

/// Second boot onward: the spine is the truth, loaded whole into the same
/// in-memory shape a savefile load always built (heal, derived indexes,
/// `tick_all`). One range scan per table — measured in the tests' honesty
/// benchmark, and the named v1 tradeoff: correctness and the fixed API
/// over a lazy read path.
pub fn load(spine: Spine) -> DB {
	let mut db =
		read_db(&spine).unwrap_or_else(|e| panic!("Couldn't read the spine back: {e}"));
	info!(
		"The spine is the truth: {} media record(s), op-log at seq {}.",
		db.record_count(),
		spine.oplog_end()
	);
	db.attach_spine(spine);
	db
}

/// [`load`]'s row loop (docs/ram.md, K3): every table scanned once,
/// straight into the maps the DB keeps.
///
/// This used to be `spine.export()` → [`DBData`] → `DB::from`, which
/// materialized the corpus **twice** at every boot — once as a
/// `Vec<Media>` that was dropped a moment later, once as the map that
/// survives — for a peak of ~2× live. The rows now go through
/// [`def::DBBuild`], the same door `From<DBData>` feeds, so a record is
/// touched once and the intermediate `DBData` never exists.
///
/// `From<DBData>` stays: the recovery ladder starts from owned data
/// anyway, and this plan deletes producers, never readers.
/// `a_streamed_load_is_the_buffered_one` pins the two against each other.
fn read_db(spine: &Spine) -> Result<DB, String> {
	let txn = spine.read_txn()?;
	let mut build = def::DBBuild::default();

	let records = txn.open_table(RECORDS).map_err(|e| err(&e))?;
	for row in records.range::<u64>(..).map_err(|e| err(&e))? {
		let (_, v) = row.map_err(|e| err(&e))?;
		build.record(serde_json::from_slice(v.value()).map_err(|e| err(&e))?);
	}
	// Ownership hangs weak refs off the records, so this scan comes second
	// ([`def::DBBuild`]) — every record is in the map by now
	let owners = txn.open_table(OWNERS).map_err(|e| err(&e))?;
	for row in owners.range::<(&str, u64)>(..).map_err(|e| err(&e))? {
		let (k, _) = row.map_err(|e| err(&e))?;
		let (owner, id) = k.value();
		build.own(owner, id.into());
	}
	let claims = txn.open_table(CLAIMS).map_err(|e| err(&e))?;
	for row in claims.range::<u64>(..).map_err(|e| err(&e))? {
		let (k, v) = row.map_err(|e| err(&e))?;
		build.claim(
			k.value().into(),
			serde_json::from_slice(v.value()).map_err(|e| err(&e))?,
		);
	}

	// The tree's two tables land in their map shapes directly
	// ([`Tree::from_maps`]) — no `TreeData` in between either
	let mut entries: HashMap<EntryId, Entry> = Default::default();
	let entries_table = txn.open_table(ENTRIES).map_err(|e| err(&e))?;
	for row in entries_table.range::<u64>(..).map_err(|e| err(&e))? {
		let (_, v) = row.map_err(|e| err(&e))?;
		let entry: Entry = serde_json::from_slice(v.value()).map_err(|e| err(&e))?;
		entries.insert(entry.id, entry);
	}
	let mut children: BTreeMap<(EntryId, String), EntryId> = Default::default();
	let children_table = txn.open_table(CHILDREN).map_err(|e| err(&e))?;
	for row in children_table
		.range::<(u64, &str)>(..)
		.map_err(|e| err(&e))?
	{
		let (k, v) = row.map_err(|e| err(&e))?;
		let (parent, name) = k.value();
		children.insert((parent.into(), name.to_string()), v.value().into());
	}

	let (views, unread_views) = load_views(&txn);
	Ok(build.finish(
		config_get_txn(&txn, K_PUBLIC_POST).unwrap_or(false),
		config_get_txn(&txn, K_PUBLIC_SOURCES).unwrap_or_default(),
		Tree::from_maps(entries, children),
		views,
		unread_views,
		load_run_states(&txn),
	))
}

/// What the log can speak for — the only rows a fold is allowed to touch
/// (chunk's conservative rule, `docs/family_services.md`'s checklist 4).
///
/// A row no fact accounts for survives: a savefile import, a derived index
/// row, a view from before facts existed. The fold is a partial view of the
/// world, and materializing it must not delete the rest of it.
#[derive(Default)]
struct Spoken {
	media: BTreeSet<MediaId>,
	claims: BTreeSet<MediaId>,
	public_services: BTreeSet<String>,
	views: BTreeSet<ViewId>,
	entries: BTreeSet<EntryId>,
	slots: BTreeSet<(EntryId, String)>,
}

/// The ids and slots these facts can speak for. Takes ops rather than
/// facts because the union receiver reads them from the transaction's
/// fresh arrivals ([`rows_for`]) and the repair path from the whole log
/// ([`materialize`]) — the union's diff is scoped to the registers its
/// cargo names, and the repair's to everything.
fn spoken_for<'a>(ops: impl Iterator<Item = &'a Op>) -> Spoken {
	let mut spoken = Spoken::default();
	for op in ops {
		match op {
			Op::MediaAdd { media, .. } => {
				spoken.media.insert(media.id);
			},
			Op::OwnerAdd { id, .. }
			| Op::OwnerDel { id, .. }
			| Op::MediaDel { id }
			| Op::CounterSet { id, .. }
			| Op::MediaPatch { id, .. } => {
				spoken.media.insert(*id);
			},
			Op::ClaimsSet { ids, .. } => {
				spoken.claims.extend(ids.iter().copied());
			},
			Op::PublicSet { service, .. } => {
				spoken.public_services.insert(service.clone());
			},
			Op::ViewSet { view } => {
				spoken.views.insert(view.id);
			},
			Op::ViewDel { id } => {
				spoken.views.insert(*id);
			},
			Op::TreeMkdir {
				entry,
				parent,
				name,
			}
			| Op::TreeUpsert {
				entry,
				parent,
				name,
			}
			| Op::TreeLink {
				entry,
				parent,
				name,
			} => {
				spoken.entries.insert(entry.id);
				spoken.slots.insert((*parent, name.clone()));
			},
			Op::TreeMv {
				id,
				from_parent,
				from_name,
				parent,
				name,
			} => {
				spoken.entries.insert(*id);
				spoken.slots.insert((*from_parent, from_name.clone()));
				spoken.slots.insert((*parent, name.clone()));
			},
			Op::TreeRm {
				id, parent, name, ..
			} => {
				spoken.entries.insert(*id);
				spoken.slots.insert((*parent, name.clone()));
			},
		}
	}
	spoken
}

/// The rows the materializer must diff against on the *unspoken* side of
/// each table: ownership and timeline rows are restated per spoken record,
/// and the two whole-blob registers (views, public grants) are merged so a
/// row no fact accounts for survives.
#[derive(Default)]
struct Current {
	/// The derived half of the standing record rows, for the ids the diff
	/// touches. The fold's fields are the facts'; the rest of a row — its
	/// `versions`, its probe — is derived data no fact speaks for, and
	/// restating the record from the fold alone would erase it.
	records: BTreeMap<MediaId, RowDerived>,
	owners: BTreeMap<String, BTreeSet<MediaId>>,
	taken: BTreeMap<MediaId, Vec<(String, i64)>>,
	/// One claim row per id — the reverse of the `(service, referrer)`
	/// statements, so a statement that loses a referrer's ids can name them
	/// without walking the log.
	claims: BTreeMap<MediaId, BTreeSet<ClaimSource>>,
	views: BTreeMap<ViewId, View>,
	/// The other half of the views row: kept verbatim, so the whole-map
	/// write `rows_against` builds puts them back.
	unread_views: UnreadViews,
	public_sources: BTreeSet<ClaimSource>,
}

/// The part of a standing record row no fact can restate — built versions
/// and the probe — carried through a `records_put` the way views and
/// grants are merged (`docs/family_services.md`, kurji's merge table).
#[derive(Default)]
struct RowDerived {
	versions: HashMap<VersionString, VersionInfo>,
	probe: Option<Box<Probe>>,
}

impl RowDerived {
	fn of(media: &Media) -> Self {
		Self {
			versions: media.versions.clone(),
			probe: media.meta.probe.clone(),
		}
	}
}

/// [`Current`] read from the transaction's own tables — the rows as they
/// stand before this adoption writes them, and only for the ids the fresh
/// facts touch (`wanted`).
fn current_rows_txn(txn: &WriteTransaction, wanted: &Spoken) -> Result<Current, String> {
	let mut current = Current::default();
	let records = txn.open_table(RECORDS).map_err(|e| err(&e))?;
	for id in &wanted.media {
		if let Some(row) = records.get(id.inner()).map_err(|e| err(&e))? {
			let media: Media = serde_json::from_slice(row.value()).map_err(|e| err(&e))?;
			current.records.insert(*id, RowDerived::of(&media));
		}
	}
	drop(records);
	let owners = txn.open_table(OWNERS).map_err(|e| err(&e))?;
	for row in owners.range::<(&str, u64)>(..).map_err(|e| err(&e))? {
		let (k, _) = row.map_err(|e| err(&e))?;
		let (owner, id) = k.value();
		current
			.owners
			.entry(owner.to_string())
			.or_default()
			.insert(id.into());
	}
	drop(owners);
	let taken = txn.open_table(TAKEN).map_err(|e| err(&e))?;
	for row in taken.range::<(&str, i64, u64)>(..).map_err(|e| err(&e))? {
		let (k, _) = row.map_err(|e| err(&e))?;
		let (owner, ts, id) = k.value();
		current
			.taken
			.entry(id.into())
			.or_default()
			.push((owner.to_string(), ts));
	}
	drop(taken);
	let claims = txn.open_table(CLAIMS).map_err(|e| err(&e))?;
	for row in claims.range::<u64>(..).map_err(|e| err(&e))? {
		let (k, v) = row.map_err(|e| err(&e))?;
		current.claims.insert(
			k.value().into(),
			serde_json::from_slice(v.value()).map_err(|e| err(&e))?,
		);
	}
	drop(claims);
	let config = txn.open_table(CONFIG).map_err(|e| err(&e))?;
	if let Ok(Some(row)) = config.get(K_VIEWS) {
		let (views, unread) = views_from_bytes(row.value());
		current.views = views.into_iter().collect();
		current.unread_views = unread;
	}
	if let Ok(Some(row)) = config.get(K_PUBLIC_SOURCES) {
		current.public_sources = serde_json::from_slice(row.value()).unwrap_or_default();
	}
	Ok(current)
}

/// [`Current`] derived from a whole export — the repair path's
/// ([`materialize`]), where the rows are already a value.
fn current_of(data: &DBData) -> Current {
	let mut current = Current {
		records: data
			.media
			.iter()
			.map(|media| (media.id, RowDerived::of(media)))
			.collect(),
		owners: data.by_owner.clone(),
		claims: data.claims.clone(),
		views: data.views.clone(),
		unread_views: data.unread_views.clone(),
		public_sources: data.public_sources.clone(),
		..Default::default()
	};
	for media in &data.media {
		let Some(taken) = media.taken else { continue };
		for owner in data
			.by_owner
			.iter()
			.filter(|(_, ids)| ids.contains(&media.id))
		{
			current
				.taken
				.entry(media.id)
				.or_default()
				.push((owner.0.clone(), taken.ts));
		}
	}
	current
}

/// The row diff that makes the state tables say what `data` says, over the
/// ids the log can speak for and nothing else. One builder for the repair
/// path ([`materialize`]) and the union receiver's transaction
/// ([`rows_for`]), so the two can never disagree about which rows a fold
/// owns.
fn rows_against(spoken: &Spoken, data: &DBData, current: &Current) -> Rows {
	let mut rows = Rows::default();
	let records: HashMap<MediaId, &Media> =
		data.media.iter().map(|media| (media.id, media)).collect();
	// Inside out, once: a spoken id's current owners, so the per-id walk is a
	// point lookup rather than a scan of every ownership on the box.
	let mut held_by: BTreeMap<MediaId, Vec<&str>> = BTreeMap::new();
	for (owner, ids) in &current.owners {
		for id in ids {
			held_by.entry(*id).or_default().push(owner.as_str());
		}
	}
	for id in &spoken.media {
		// Restate the record, its ownerships and its timeline rows whole:
		// every row this id currently has goes, and the fold's come back.
		rows.records_del.push(*id);
		for owner in held_by.get(id).into_iter().flatten() {
			rows.owners_del.push(((*owner).to_string(), *id));
		}
		if let Some(taken) = current.taken.get(id) {
			for (owner, ts) in taken {
				rows.taken_del.push((owner.clone(), *ts, *id));
			}
		}
		if let Some(media) = records.get(id) {
			// The fold speaks for the record's *facts*; what a row carries
			// besides them — the built versions, the probe — is derived data
			// no fact can restate, and erasing it here erases it on every
			// box (the artifact files stay on disk with nobody pointing at
			// them, and the next boot's sweep deletes them). So the standing
			// row's derived half rides through the put, exactly as the views
			// and grants below merge rather than restate. A record with no
			// row — a birth, a revive after a delete — has nothing to carry.
			let mut media = (*media).clone();
			if let Some(row) = current.records.get(id) {
				media.versions.extend(
					row
						.versions
						.iter()
						.map(|(key, info)| (key.clone(), info.clone())),
				);
				if row.probe.is_some() {
					media.meta.probe.clone_from(&row.probe);
				}
			}
			let taken = media.taken;
			rows.records_put.push(media);
			for (owner, ids) in &data.by_owner {
				if ids.contains(id) {
					rows.owners_put.push((owner.clone(), *id));
					if let Some(taken) = taken {
						rows.taken_put.push((owner.clone(), taken.ts, *id));
					}
				}
			}
		}
	}
	for id in &spoken.claims {
		rows.claims_del.push(*id);
		if let Some(sources) = data.claims.get(id) {
			rows
				.claims_put
				.push((*id, serde_json::to_vec(sources).unwrap_or_default()));
		}
	}
	if !spoken.views.is_empty() {
		// A whole-map register: the spoken ids are the fold's, the rest keep
		// whatever row no fact can account for — **including the rows this
		// build can't read**, which ride through verbatim unless a fact names
		// their id (a `ViewDel` is a delete, not a re-mint).
		let mut views = current.views.clone();
		let mut unread = current.unread_views.clone();
		for id in &spoken.views {
			views.remove(id);
			unread.remove(id);
		}
		for (id, view) in &data.views {
			views.insert(*id, view.clone());
		}
		for (id, raw) in &data.unread_views {
			unread.entry(*id).or_insert_with(|| raw.clone());
		}
		rows.views_put = views_bytes(views.iter(), &unread);
	}
	for id in &spoken.entries {
		rows.entries_del.push(*id);
		if let Some(entry) = data.tree.stat(*id) {
			rows.entries_put.push(entry.clone());
		}
	}
	for (parent, name) in &spoken.slots {
		rows.children_del.push((*parent, name.clone()));
		if let Some(id) = data.tree.lookup(*parent, name) {
			rows.children_put.push((*parent, name.clone(), id));
		}
	}
	if !spoken.public_services.is_empty() {
		let mut public = current.public_sources.clone();
		public.retain(|source| !spoken.public_services.contains(&source.service));
		public.extend(data.public_sources.iter().cloned());
		rows.public_put = Some(serde_json::to_vec(&public).unwrap_or_default());
	}
	rows
}

/// [`Spine::union_facts_with`]'s rows half: the same diff [`materialize`]
/// builds, off the transaction's own tables — the rows as they stand before
/// `apply_rows`, and the registers the fresh facts **actually touch**, not
/// the whole log's. A register is written by the facts that name it, so an
/// id no fresh fact names is already what the fold says about it; walking
/// the whole log per cargo restates every record a box has ever heard of,
/// which is how a cargo used to erase the derived rows of records it said
/// nothing about (and how every union re-probed the corpus). [`materialize`]
/// still walks the whole log: that is the repair entry point.
fn rows_for(
	txn: &WriteTransaction,
	fresh: &[Fact<Stamped>],
	data: &DBData,
) -> Result<Rows, String> {
	let mut spoken = spoken_for(fresh.iter().map(|fact| &fact.op.op));
	let current = current_rows_txn(txn, &spoken)?;
	// A statement that loses `(service, referrer)` drops the ids it used to
	// name, and those rows are the statement's own — the current rows are
	// where the losing half is read from (the fresh fact carries the new
	// half only).
	for fact in fresh {
		let Op::ClaimsSet {
			service, referrer, ..
		} = &fact.op.op
		else {
			continue;
		};
		let source = ClaimSource {
			service: service.clone(),
			id: referrer.clone(),
		};
		for (id, sources) in &current.claims {
			if sources.contains(&source) {
				spoken.claims.insert(*id);
			}
		}
	}
	Ok(rows_against(&spoken, data, &current))
}

/// **The union receiver's one call**: adopt the facts, fold them, and make
/// the rows say what the fold says — one durable transaction
/// ([`Spine::union_facts_with`]), so a crash cannot leave rows behind the
/// log boot trusts. Answers how many facts were new and the state the whole
/// log now folds to.
pub fn adopt_facts(
	spine: &Spine,
	facts: &[Fact<Stamped>],
) -> Result<(usize, DBData), String> {
	spine.union_facts_with(facts, rows_for)
}

/// **Writes the fold back into the state tables** — the repair half of
/// "the log is the truth, the rows are its cache" (`docs/replication.md`,
/// "The engine"). A union receiver does not call this: its rows land in
/// the same transaction as its facts ([`adopt_facts`]). This is the repair
/// entry point for the day the rows and the log disagree.
///
/// **Only the ids this spine's log can speak for are touched** (chunk's
/// rule): a row no fact accounts for — a savefile import, a derived row, a
/// pre-fact view — is left exactly where it was. Idempotent: materializing
/// the same fold twice is one commit of the same rows.
///
/// Answers how many row changes were written.
pub fn materialize(spine: &Spine, data: &DBData) -> Result<usize, String> {
	let facts = spine.facts();
	if facts.is_empty() {
		return Ok(0);
	}
	let spoken = spoken_for(facts.iter().map(|fact| &fact.op.op));
	let current = current_of(&spine.export()?);
	let rows = rows_against(&spoken, data, &current);
	let touched = rows.touched();
	if !rows.is_empty() {
		spine.try_commit(rows, Vec::new(), "", true)?;
	}
	Ok(touched)
}

/// The in-memory state a union receiver swaps in after its one
/// transaction: the rows exactly as redb now holds them — [`load`]'s
/// shape, plus the rows no fact can speak for, which the fold alone doesn't
/// hold.
pub fn reload(spine: &Arc<Spine>) -> Result<DB, String> {
	let mut db = read_db(spine)?;
	db.attach_spine_arc(Arc::clone(spine));
	Ok(db)
}

/// A `DB` already in hand, written into a fresh spine in one
/// transaction, counts verified before the commit — the pool-head rung
/// of first boot ([`boot`]), where the ops have been folded into state
/// and only a `DB` knows what that state is, and every test that wants a
/// spine behind a box it built by hand.
///
/// The ladder's `DBData` no longer comes through here (docs/ram.md, D1): a
/// no-ops fold goes straight to [`import`], with no `DB` in between to
/// convert back out of.
pub fn adopt(db: &mut DB, spine: Spine) { adopt_with_marks(db, spine, Marks::default()); }

/// [`adopt`] with the coverage a restored pool head advertised. The marks
/// are seeded **last** (auth's `adopt_data` is the shape): the import's own
/// facts are a fresh count, and seeding the difference keeps this box's
/// next seal from being refused as a rewind against the high-water it
/// already published.
fn adopt_with_marks(db: &mut DB, spine: Spine, marks: Marks) {
	sign_facts(&spine);
	import(&DBData::from(&*db), &spine);
	if !marks.is_empty() {
		spine
			.seed_marks(&marks)
			.unwrap_or_else(|e| panic!("Couldn't seed the restored marks: {e}"));
	}
	db.attach_spine(spine);
}

#[cfg(test)]
mod test {
	use std::{collections::BTreeSet, time::Instant};

	use common::utils::{LockRecover, get_secs};
	use kurji::test_env::{self, TmpDir};
	use serde_json::Value;

	use super::*;
	use crate::db::{
		ClaimSource,
		meta::FileMeta,
		taken::{self, Confidence, Taken},
		tree::{EntryKind, Stat, Tree},
	};

	fn tmp(test: &str) -> TmpDir { TmpDir::new("spine", test) }

	/// **One row of any kind is a touched commit.** `is_empty` and
	/// `touched` restate the field list by name — as destructuring
	/// patterns with no `..`, so a row kind nobody answers for stops the
	/// build. This is the behavior half, every field in turn: one row
	/// landed, of any kind, is not empty and counts as exactly one change.
	#[test]
	fn one_row_of_any_kind_is_a_touched_commit() {
		let none = Rows::default();
		assert!(none.is_empty(), "nothing landed, nothing to write");
		assert_eq!(none.touched(), 0, "and nothing to count");

		let one = |what: &str, set: &dyn Fn(&mut Rows)| {
			let mut rows = Rows::default();
			set(&mut rows);
			assert!(!rows.is_empty(), "{what} landed");
			assert_eq!(rows.touched(), 1, "{what} is one change");
		};
		one("a record", &|rows| {
			rows.records_put.push(test_media(1, &vec![1u8]))
		});
		one("a record's removal", &|rows| {
			rows.records_del.push(1.into())
		});
		one("an owner", &|rows| {
			rows.owners_put.push(("anna".into(), 1.into()))
		});
		one("an owner's removal", &|rows| {
			rows.owners_del.push(("anna".into(), 1.into()))
		});
		one("a claim", &|rows| rows.claims_put.push((1.into(), vec![1])));
		one("a claim's removal", &|rows| rows.claims_del.push(1.into()));
		one("an entry", &|rows| rows.entries_put.push(Entry::default()));
		one("an entry's removal", &|rows| {
			rows.entries_del.push(1.into())
		});
		one("a child", &|rows| {
			rows.children_put.push((1.into(), "a".into(), 2.into()))
		});
		one("a child's removal", &|rows| {
			rows.children_del.push((1.into(), "a".into()))
		});
		one("a taken date", &|rows| {
			rows.taken_put.push(("anna".into(), 7, 1.into()))
		});
		one("a taken date's removal", &|rows| {
			rows.taken_del.push(("anna".into(), 7, 1.into()))
		});
		one("the grants set", &|rows| rows.public_put = Some(vec![1]));
		one("the views map", &|rows| rows.views_put = Some(vec![1]));
	}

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

	/// **The transplant's pre-fanout shape.** A record from before the blob
	/// store carries no `b3`, its original flat in [`crate::media_folder`]
	/// named by id — the shape merge #203 read as dead, and rightly: no door
	/// mints it. A restored pre-fanout head is the producer it missed, so the
	/// import heals it: the flat file is rehashed into the store under its
	/// full hash and the record taught it, before its rows are written. The
	/// move of the flat file is the caller's, after the commit — so this test
	/// also pins that the heal alone leaves it.
	#[test]
	fn a_pre_fanout_flat_original_lands_in_the_blob_store() {
		test_env::init();
		let bytes = b"hello spine".to_vec();
		let id = MediaId::from(77u64);
		// A record as a pre-fanout savefile holds it: quint hash only, no `b3`
		let media: Media = serde_json::from_value(serde_json::json!({
			"id": id.to_quint(),
			"meta": {
				"hash": crate::db::meta::hash_stable(&bytes).to_quint(),
				"size": bytes.len(),
				"type": "image/png",
			},
		}))
		.unwrap();
		assert!(media.meta.b3().is_none(), "the record predates the store");
		// …with its original sitting flat in [`crate::media_folder`], named by id
		let flat = media_folder().join(id.to_quint());
		std::fs::create_dir_all(flat.parent().unwrap()).unwrap();
		std::fs::write(&flat, &bytes).unwrap();

		let mut data = DBData {
			media: vec![media],
			..Default::default()
		};
		let landed = land_flat_originals(&mut data);

		let b3 = data.media[0]
			.meta
			.b3()
			.expect("the record learned its hash");
		assert_eq!(b3.hex(), blake3::hash(&bytes).to_hex().to_string());
		assert_eq!(std::fs::read(blobs::path(&b3)).unwrap(), bytes);
		assert_eq!(data.media[0].original_path(), blobs::path(&b3));
		assert_eq!(landed, vec![flat.clone()]);
		assert!(
			flat.exists(),
			"the flat copy goes only after the rows commit"
		);
		for f in landed {
			std::fs::remove_file(&f).unwrap();
		}
		assert!(!flat.exists(), "and then it is moved, not copied");

		// Nothing on disk to rehash: the record keeps the 404 it already
		// answered — the heal is not an adoption of strays
		let mut data = DBData {
			media: vec![Media {
				id: MediaId::from(78u64),
				..Default::default()
			}],
			..Default::default()
		};
		assert!(land_flat_originals(&mut data).is_empty());
		assert!(data.media[0].meta.b3().is_none());
		assert_eq!(
			data.media[0].original_path(),
			blobs::legacy_path(MediaId::from(78u64)),
			"and the record's original is still its flat file"
		);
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

	/// The hardening plan's P2/R5: serving a built artifact bumps its
	/// counters in memory and touches the spine **not at all**. The rows
	/// move when the flusher runs — and the whole batch of them costs one
	/// transaction, not one per hit.
	#[test]
	fn a_cache_hit_never_writes_through() {
		test_env::init();
		let dir = tmp("hits");
		let mut db = DB::default();
		// Two records, each with one built artifact on disk
		let key = crate::db::version::VersionString::from("type=image/webp");
		let ids = [1u64, 2u64].map(MediaId::from);
		let mut paths = vec![];
		for id in ids {
			let mut media = test_media(id.inner(), &vec![id.inner() as u8, 9]);
			media.meta._type = "image/png".into();
			media.versions.insert(key.clone(), Default::default());
			db.add(media, "anna".into());
			let path = crate::db::version::VersionReference::from((id, key.clone())).path_out();
			std::fs::create_dir_all(path.parent().unwrap()).unwrap();
			std::fs::write(&path, b"artifact").unwrap();
			paths.push(path);
		}
		adopt(&mut db, spine_at(&dir));

		// What the row says right now, straight off redb
		let on_disk = |db: &DB, id: MediaId| -> usize {
			let data = db.spine().unwrap().export().unwrap();
			data
				.media
				.iter()
				.find(|m| m.id == id)
				.and_then(|m| m.versions.get(&key).map(|v| v.count))
				.unwrap_or(0)
		};
		assert_eq!(on_disk(&db, ids[0]), 0);

		// Four hits across the two records — the 99% path
		for id in ids {
			for _ in 0..2 {
				assert!(matches!(
					db.version_path((id, key.clone()).into()),
					crate::db::version::VersionPath::Ready(_)
				));
			}
		}
		assert_eq!(
			db.get(ids[0]).unwrap().rlock().versions[&key].count,
			2,
			"memory counts every hit, as it always did"
		);
		assert_eq!(
			(on_disk(&db, ids[0]), on_disk(&db, ids[1])),
			(0, 0),
			"…and not one of them wrote through"
		);

		// The flusher: one batched transaction covers both records
		let commits =
			crate::db::def::test_counters::get(&crate::db::def::test_counters::COMMITS);
		assert_eq!(db.flush_hits(), 2, "both dirty records, once each");
		assert_eq!(
			crate::db::def::test_counters::get(&crate::db::def::test_counters::COMMITS)
				- commits,
			1,
			"one transaction for the batch"
		);
		assert_eq!(
			(on_disk(&db, ids[0]), on_disk(&db, ids[1])),
			(2, 2),
			"the counts are on disk now"
		);
		assert_eq!(db.flush_hits(), 0, "nothing dirty, nothing written");

		for path in paths {
			std::fs::remove_file(path).ok();
		}
	}

	/// **A refused record birth is refused out loud** (the hardening plan's
	/// R7): the spine counts the failure as always, and the acknowledged
	/// spelling hands the refusal back with memory put back the way disk has
	/// it — no record in RAM, no ownership, no row on the box.
	#[test]
	fn a_refused_add_hands_back_the_refusal() {
		test_env::init();
		let dir = tmp("refused_add");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));
		let id: MediaId = 41u64.into();
		let media = test_media(41, &vec![1u8, 2, 3]);

		// The disk says no on the next row write, the way a full one does
		crate::db::def::test_counters::refuse_rows();
		let refused = match db.add_with(media, "anna".into(), true) {
			Ok(_) => panic!("a refused commit must not be an ack"),
			Err(e) => e,
		};
		assert_eq!(refused.to_string(), crate::db::def::COMMIT_REFUSED);
		assert_eq!(
			db.spine().unwrap().commit_failures(),
			1,
			"the spine counted the refusal, as it always did"
		);
		assert!(db.get(id).is_none(), "memory went back: no record");
		assert!(!db.is_owner(id, "anna"), "…and no ownership");
		assert!(
			db.get_all("anna").is_empty(),
			"the owner's index is back where disk has it"
		);

		// The next boot is the other judge: the row never landed
		drop(db);
		let reloaded = load(spine_at(&dir));
		assert!(reloaded.get(id).is_none(), "no row on disk either");
	}

	/// **A statement that says nothing writes nothing.** A referrer re-states its
	/// whole claims set on a clock (chunk's sweep, every 300 s); before the guard
	/// in `DB::set_claims`, an idle box committed a `ClaimsSet` op per tick, and
	/// the backup sealed the spine per tick — a log nobody was writing to grew
	/// forever.
	#[test]
	fn a_repeated_claims_statement_grows_no_log() {
		test_env::init();
		let dir = tmp("claims-repeated");
		let mut db = DB::default();
		db.add(test_media(1, &vec![1u8, 2, 3]), "john".into());
		adopt(&mut db, spine_at(&dir));

		let note = claim("note1");
		db.set_claims(note.clone(), [MediaId::from(1u64)].into());
		db.persist_barrier();
		let log = db.spine().unwrap().facts().len();

		// Three ticks of the sweep, the same set each time
		for _ in 0..3 {
			let removed = db.set_claims(note.clone(), [MediaId::from(1u64)].into());
			assert!(removed.is_empty(), "nothing lost a claim");
			db.persist_barrier();
		}
		assert_eq!(
			db.spine().unwrap().facts().len(),
			log,
			"the repeated statement grew no log"
		);
		assert!(
			db.is_owner(1u64.into(), "john"),
			"and the claim it already had still stands"
		);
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
		let dated: Vec<MediaId> = db.dated_desc("john", None).map(|m| m.rlock().id).collect();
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
		let txn = spine.read_txn().unwrap();
		let table = txn.open_table(TAKEN).unwrap();
		assert_eq!(table.len().unwrap(), 3);
	}

	/// A view (`docs/kurji.md`'s seam 2) rides the savefile whole — one
	/// JSON config key (`K_VIEWS`), the same courtesy as `public_sources`
	/// — and survives create, edit and a reload through the real spine.
	#[test]
	fn views_survive_create_edit_and_the_spine() {
		use crate::db::views::{Edit, Layout, Membership, NameScheme, Order, Shape};

		test_env::init();
		let dir = tmp("views");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));

		let view = db.create_view(
			"anna".into(),
			"quantum".into(),
			Membership {
				folders: vec!["hosts/laptop/quantum".into()],
				..Default::default()
			},
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			Order::default(),
		);
		db.edit_view(view.id, "anna", Edit {
			name: Some("renamed".into()),
			..Default::default()
		})
		.unwrap();
		drop(db);

		let mut db = load(spine_at(&dir));
		let views = db.views_of("anna");
		assert_eq!(views.len(), 2, "the view, and the room's own library");
		let view = views
			.iter()
			.find(|v| v.name == "renamed")
			.expect("the edit replaced it, not doubled it");
		assert_eq!(view.membership.folders, vec![
			"hosts/laptop/quantum".to_string()
		]);
		assert!(
			views.iter().any(|v| v.root && v.name == "library"),
			"the home view rides the same blob, and a reload keeps it"
		);
		db.delete_view(view.id, "anna").unwrap();
		assert!(db.get_view(view.id, "anna").is_none());
	}

	/// Two exports of one spine are the same bytes. Every hash-fed section
	/// is ordered on the way out — `DBData`'s BTree halves, the tree's and
	/// `versions`' sort — because the seal's chunker dedups on stable bytes:
	/// a fresh iteration order per checkpoint re-chunked ~everything while
	/// the state hadn't moved.
	#[test]
	fn an_export_is_the_same_bytes_every_time() {
		use crate::db::views::{Layout, Membership, NameScheme, Order, Shape};

		test_env::init();
		let dir = tmp("stable_export");
		let mut db = DB::default();
		// Enough spread that a reshuffle can't hide: two owners, versions on
		// every record, claims, and a tree a dozen entries wide
		for i in 1..40u64 {
			let mut m = test_media(i, &vec![i as u8, 7]);
			m.versions.insert(
				format!("max={i}x{i}&type=image/webp").as_str().into(),
				Default::default(),
			);
			m.versions
				.insert("type=image/jpeg".into(), Default::default());
			db.add(m, if i % 2 == 0 { "anna" } else { "john" }.into());
		}
		db.set_claims(claim("note1"), [MediaId::from(1u64), 3u64.into()].into());
		db.set_claims(claim("note2"), [MediaId::from(2u64)].into());
		let snaps = db
			.tree_mut()
			.ensure_path(Tree::root(), ["hosts", "pc", "snaps"], "anna")
			.unwrap();
		for i in 0..12u64 {
			db.tree_mut()
				.upsert(
					snaps,
					&format!("f{i:02}"),
					Stat {
						kind: EntryKind::File,
						size: i,
						mtime: i,
						..Default::default()
					},
					"anna",
				)
				.unwrap();
		}
		adopt(&mut db, spine_at(&dir));
		let flat = Layout {
			shape: Shape::Flat,
			name: NameScheme::Given,
		};
		for (owner, name) in [("anna", "trips"), ("john", "receipts")] {
			db.create_view(
				owner.into(),
				name.into(),
				Membership::default(),
				flat.clone(),
				Order::default(),
			);
		}

		let spine = db.spine().unwrap();
		let a = serde_json::to_string(&spine.export().unwrap()).unwrap();
		let b = serde_json::to_string(&spine.export().unwrap()).unwrap();
		assert_eq!(a, b, "same state, same bytes — the seal dedups on this");
	}

	/// A box with something of everything, adopted into a spine at `dir`
	/// and handed back live: probed and unprobed records, dated ones,
	/// versions, three owners whose names don't sort the way they were
	/// added, claims, a grant, a tree, views — and two records on one
	/// blob, the one place `by_hash` has an order to get wrong.
	///
	/// Shared by the two identity pins (K1's export, K3's load), because a
	/// fixture that isn't the same fixture proves less than it looks.
	fn populated_box(dir: &std::path::Path) -> DB {
		use crate::db::{
			probe::{Probe, SourceKind},
			views::{Layout, Membership, NameScheme, Order, Shape},
		};

		let mut db = DB::default();
		for i in 1..40u64 {
			let mut m = test_media(i, &vec![i as u8, 7]);
			m.meta._type = "image/png".into();
			// Half the corpus probed, half not — `Option<Probe>` has no
			// `skip_serializing_if`, so both write a key, but a null and a
			// struct are very different bytes
			if i % 2 == 0 {
				m.meta.probe = Some(Box::new(Probe {
					width: Some(64 + i as u32),
					height: Some(48),
					kind: SourceKind::Raster,
					date_read: true,
					..Default::default()
				}));
				// Never persisted (`FileMeta::exif` is `#[serde(skip)]`) —
				// here so the pins would catch it if that ever changed
				m.meta.exif = Some(Default::default());
			}
			if i % 3 == 0 {
				m.taken = Some(Taken {
					ts: 1_700_000_000 + i as i64,
					confidence: Confidence::Exif,
				});
			}
			// A third of them came in with a batch. `arrival` is
			// `skip_serializing_if = "Option::is_none"`, and K4 put it
			// behind a `Box` — the pin needs both sides of that skip, or
			// nothing would have noticed if the box changed the condition.
			if i % 3 == 1 {
				m.arrival = Some(Box::new(crate::db::Arrival::ingested(format!("run_{i}"))));
			}
			m.versions
				.insert("type=image/webp".into(), Default::default());
			db.add(m, ["zoe", "anna", "john"][i as usize % 3].into());
		}
		db.set_claims(claim("note1"), [MediaId::from(1u64), 3u64.into()].into());
		db.set_claims(claim("note2"), [MediaId::from(2u64)].into());
		db.set_public_mem("chunk", ["note1".to_string()].into());
		let snaps = db
			.tree_mut()
			.ensure_path(Tree::root(), ["hosts", "pc", "snaps"], "anna")
			.unwrap();
		for i in 0..12u64 {
			db.tree_mut()
				.upsert(
					snaps,
					&format!("f{i:02}"),
					Stat {
						kind: EntryKind::File,
						size: i,
						mtime: i,
						..Default::default()
					},
					"anna",
				)
				.unwrap();
		}
		// A run's state: inside the two windows, so neither export path
		// prunes it, and with both numbers and one absent — `skip_serializing_if`
		// on both sides, like `arrival`'s pin above
		db.note_run_call("anna", "ingest_fixture_01", Some(3), Some(30));
		db.note_run_call("anna", "ingest_fixture_02", None, Some(4096));
		adopt(&mut db, spine_at(dir));
		for (owner, name) in [("anna", "trips"), ("john", "receipts")] {
			db.create_view(
				owner.into(),
				name.into(),
				Membership::default(),
				Layout {
					shape: Shape::Flat,
					name: NameScheme::Given,
				},
				Order::default(),
			);
		}
		// Two records on one blob. `add` refuses to make that — known bytes
		// join the record that has them — so the twin is stated on the
		// record and written through. `by_hash` then has a tenant count to
		// get right, and *which* record it answers with is decided by the
		// order the loader walks the corpus in.
		let twin = db
			.get(MediaId::from(4u64))
			.unwrap()
			.rlock()
			.meta
			.b3()
			.unwrap();
		let target = db.get(MediaId::from(5u64)).unwrap();
		target.wlock().meta.set_b3(twin);
		db.persist_media(&target, true);
		db
	}

	/// The K1 pin, on one spine: what [`KurjiSchema::export_writer`]
	/// streams is what `to_vec(&export())` buffers, to the byte.
	fn assert_streamed_is_buffered(spine: &Spine, what: &str) {
		let buffered = serde_json::to_vec(&spine.export().unwrap()).unwrap();
		let mut streamed = Vec::new();
		spine.export_writer_with_seq(&mut streamed).unwrap();
		if streamed == buffered {
			return;
		}
		// A corpus-sized dump names nothing. The byte where they part is
		// the whole finding — with enough either side to see which field
		// it is.
		let at = streamed
			.iter()
			.zip(&buffered)
			.position(|(a, b)| a != b)
			.unwrap_or(streamed.len().min(buffered.len()));
		let window = |v: &[u8]| {
			String::from_utf8_lossy(&v[at.saturating_sub(120)..(at + 120).min(v.len())])
				.into_owned()
		};
		panic!(
			"{what}: the streamed export drifted from the buffered one at byte {at} \
			 ({} streamed vs {} buffered)\n  streamed: …{}…\n  buffered: …{}…",
			streamed.len(),
			buffered.len(),
			window(&streamed),
			window(&buffered)
		);
	}

	/// **The streamed export is the buffered export, byte for byte**
	/// (docs/ram.md, K1). `export_writer` writes JSON straight off the
	/// tables — no `Vec<Media>`, no [`DBData`], no 180 MB `Vec<u8>` — and
	/// those bytes are what the seal chunks and addresses. A field written
	/// out of `DBData`'s order, a `skip_serializing_if` that fires on a
	/// different condition, or a range scan whose order isn't its
	/// `BTreeMap`'s re-addresses every chunk after the first difference:
	/// dedup goes to zero and *nothing fails while it happens*. Which is
	/// why this is a test and not a review note.
	///
	/// Four fixtures, so both sides of every optional key are walked: an
	/// empty box (no claims, no grants, no tree, no views), a populated one
	/// (records with and without a probe, several owners, claims, grants, a
	/// tree, views), and a spine whose entries table carries no root row —
	/// the one branch where the writer has to *mint* a row the buffered
	/// path gets from `Tree::from`.
	#[test]
	fn a_streamed_export_is_the_buffered_one() {
		test_env::init();

		// An empty box: every optional key absent
		let empty = tmp("stream_empty");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&empty));
		assert_streamed_is_buffered(&db.spine().unwrap(), "an empty box");
		drop(db);

		let dir = tmp("stream_full");
		let mut db = populated_box(&dir);
		assert_streamed_is_buffered(&db.spine().unwrap(), "a populated box");

		// …and the same box with its claims and its grant gone, so the two
		// `skip_serializing_if` keys are walked absent as well as present
		db.reconcile_claims("chunk", Default::default(), true);
		db.reconcile_public("chunk", &Default::default(), Default::default(), true);
		db.persist_barrier();
		{
			// Both of those are memory-first APIs; the point of this fixture
			// is the *rows*, so say so rather than assume it
			let txn = db.spine().unwrap().read_txn().unwrap();
			assert_eq!(
				txn.open_table(CLAIMS).unwrap().len().unwrap(),
				0,
				"the claims left the spine, not just memory"
			);
			assert!(
				config_get_txn::<BTreeSet<ClaimSource>>(&txn, K_PUBLIC_SOURCES)
					.unwrap_or_default()
					.is_empty(),
				"…and so did the grant"
			);
		}
		assert_streamed_is_buffered(&db.spine().unwrap(), "a box with no claims");
		drop(db);

		// The rootless entries table: `Tree::from` mints a root the rows
		// don't carry, and the writer has to mint the same one. Nothing
		// journals the root, so the only way here is to take the row out.
		let path = dir.join("spine.redb");
		let raw = redb::Database::open(&path).unwrap();
		let txn = raw.begin_write().unwrap();
		{
			let mut entries = txn.open_table(ENTRIES).unwrap();
			assert!(
				entries.remove(Tree::root().inner()).unwrap().is_some(),
				"the import wrote a root row"
			);
		}
		txn.commit().unwrap();
		drop(raw);
		let spine = Spine::open(&path).unwrap();
		assert_streamed_is_buffered(&spine, "a spine with no root row");
	}

	/// Every index a load *derives*, as one comparable value — the half
	/// of a DB that serializing it doesn't cover. Flattened to sorted
	/// strings because `Tenancy` has no equality of its own.
	fn derived_indexes(db: &DB) -> Vec<String> {
		let mut rows = vec![format!("conversion_bytes {}", db.conversion_bytes())];
		for (hash, tenancy) in &db.by_hash {
			rows.push(format!(
				"by_hash {} {:?} {}",
				hash.hex(),
				tenancy.id,
				tenancy.others
			));
		}
		for (owner, ids) in &db.owner_ids {
			rows.push(format!("owner_ids {owner} {ids:?}"));
		}
		for (owner, dated) in &db.by_taken {
			rows.push(format!("by_taken {owner} {dated:?}"));
		}
		for (source, ids) in &db.by_claim {
			rows.push(format!("by_claim {source:?} {ids:?}"));
		}
		for (id, sources) in &db.claims {
			rows.push(format!("claims {id:?} {sources:?}"));
		}
		rows.sort();
		rows
	}

	/// **The two first-boot rungs land on the same box** (docs/ram.md,
	/// D1).
	///
	/// A savefile's `DBData` now goes straight into the spine, where it
	/// used to be folded into a `DB` and converted back out
	/// (`DBData` → `DB::from` → `DBData::from(&DB)` → import) — three
	/// copies of the corpus at the one moment a box is also holding what
	/// the ladder just parsed.
	///
	/// The thing that makes it safe is that `heal` and the policy stamp
	/// are a *load*'s job, not an import's: the imported rows are the
	/// savefile's, unhealed, and `def::hydrate` heals every record on the
	/// way back. The fixture carries an errored version row — exactly
	/// what `heal` drops — so this test would notice if that stopped
	/// being true.
	#[test]
	fn importing_the_ladders_data_lands_where_folding_it_did() {
		test_env::init();
		let a = tmp("d1_import");
		let b = tmp("d1_fold");

		// A savefile, as the ladder hands one over
		let savefile = {
			let mut db = DB::default();
			for i in 1..12u64 {
				let mut m = test_media(i, &vec![i as u8, 4]);
				m.meta._type = "image/png".into();
				if i % 3 == 0 {
					m.taken = Some(Taken {
						ts: 1_700_000_000 + i as i64,
						confidence: Confidence::Exif,
					});
				}
				// A build that failed. `heal` drops it on load, so the two
				// rungs only agree if the import path heals on the way back.
				if i % 4 == 0 {
					m.versions
						.insert("type=image/webp".into(), crate::db::VersionInfo {
							error: Some("disk full".into()),
							..Default::default()
						});
				}
				db.add(m, ["anna", "john"][i as usize % 2].into());
			}
			db.set_claims(claim("note1"), [MediaId::from(1u64)].into());
			serde_json::to_string(&DBData::from(&db)).unwrap()
		};
		let parse = || serde_json::from_str::<DBData>(&savefile).unwrap();

		// The rung this change is about: the data goes in as it stands
		let imported = {
			import(&parse(), &spine_at(&a));
			load(spine_at(&a))
		};
		// …and the one it replaced, still here for a pool head's ops
		let folded = {
			let mut db = DB::from(parse());
			adopt(&mut db, spine_at(&b));
			drop(db);
			load(spine_at(&b))
		};

		assert!(imported.record_count() > 8, "the fixture actually loaded");
		assert_eq!(
			serde_json::to_string(&DBData::from(&imported)).unwrap(),
			serde_json::to_string(&DBData::from(&folded)).unwrap(),
			"importing the ladder's data and folding it first disagree on what the box holds"
		);
		assert_eq!(
			derived_indexes(&imported),
			derived_indexes(&folded),
			"…or on an index they derive from it"
		);
	}

	// ── the record cache (docs/ram.md, K5) ─────────────────────────────

	/// **A walk of the rows is a walk of the records.**
	///
	/// `DB::for_each_record` is the one door for a whole-corpus question
	/// — the breakdown, the probe sweep's backlog, the cache sweep's
	/// referenced set, the eviction scan. With a spine it range-scans the
	/// `records` table instead of walking the record map, because the map
	/// is a bounded cache and walking it would answer for the hot records
	/// and quietly leave out the rest.
	///
	/// So the two have to say the same thing, and a record that isn't
	/// resident has to come back **healed and stamped** — the same
	/// `def::hydrate` a boot ran on it — or a record would change the
	/// moment it fell out of memory.
	#[test]
	fn a_walk_of_the_rows_is_a_walk_of_the_records() {
		test_env::init();
		let dir = tmp("walk_rows");
		drop(populated_box(&dir));
		let db = load(spine_at(&dir));

		// Every record, read the ordinary way — each one faulted in off
		// its row and hydrated
		let mut resident: Vec<String> = db
			.media_ids()
			.into_iter()
			.filter_map(|id| db.get(id))
			.map(|m| serde_json::to_string(&*m.rlock()).unwrap())
			.collect();
		resident.sort();
		assert!(resident.len() > 30, "the fixture actually loaded");

		// …and the same corpus through the walk, with nothing resident to
		// shortcut through
		db.evict_everything_for_test();
		assert_eq!(db.resident_count(), 0, "the fixture went cold");
		let mut scanned: Vec<String> = vec![];
		db.for_each_record(|m| scanned.push(serde_json::to_string(m).unwrap()))
			.unwrap();
		scanned.sort();
		assert_eq!(
			scanned, resident,
			"a record read off its row isn't the record the load held"
		);
		assert_eq!(
			db.resident_count(),
			0,
			"a walk doesn't drag the corpus back into memory"
		);
	}

	/// **A record never forks** — the one thing the cache exists to
	/// refuse (docs/ram.md, K5; `db::cache`'s write model).
	///
	/// An entry evicted while somebody still holds it must not come back
	/// as a *second* live copy, because the two would write over each
	/// other and the loser's edit would simply reappear as the old value
	/// with nothing having failed.
	#[test]
	fn a_held_record_is_never_evicted_out_from_under_its_holder() {
		test_env::init();
		let dir = tmp("no_fork");
		drop(populated_box(&dir));
		let db = load(spine_at(&dir));
		let id = MediaId::from(7u64);

		let held = db.get(id).expect("the record is on the box");
		// Everything the cache can let go of, goes
		db.evict_everything_for_test();
		assert_eq!(
			db.resident_count(),
			1,
			"the one somebody is holding stayed, and only that one"
		);

		let again = db.get(id).unwrap();
		assert!(
			std::sync::Arc::ptr_eq(&held, &again),
			"the cache handed out a second copy of one record"
		);
		// And the identity is the point, not the pointer: an edit through
		// one is the edit the other sees.
		held.wlock().name = "renamed under the holder".into();
		assert_eq!(again.rlock().name, "renamed under the holder");

		// Once nobody holds it, it can go — and comes back off its row
		drop(held);
		drop(again);
		db.evict_everything_for_test();
		assert_eq!(db.resident_count(), 0);
		assert_eq!(
			db.get(id).unwrap().rlock().name,
			format!("file_{}.bin", id.inner()),
			"…as the row has it, since the rename was never committed"
		);
	}

	/// **The bound holds, and a record under it is still a record.**
	/// Residency stops growing with the corpus; every id still answers,
	/// every owner still owns what they owned, and the box's own count
	/// is of records, not of what happens to be in memory.
	#[test]
	fn the_record_cache_stays_bounded_and_still_answers() {
		test_env::init();
		let dir = tmp("bounded");
		drop(populated_box(&dir));
		let mut db = load(spine_at(&dir));
		db.bound_for_test(8);

		assert_eq!(db.resident_count(), 0, "a load holds no records");
		assert!(db.record_count() > 30, "…but it knows about all of them");

		// Read every one of them, one at a time, holding none
		let ids = db.media_ids();
		for id in &ids {
			assert!(db.get(*id).is_some(), "{id} reads back off its row");
		}
		assert!(
			db.resident_count() <= 8,
			"residency ran past the bound: {}",
			db.resident_count()
		);

		// The indexes are whole regardless of who is in memory
		assert_eq!(
			db.owned("anna").len() + db.owned("john").len() + db.owned("zoe").len(),
			ids.len(),
			"a cold record still belongs to whoever owns it"
		);
		assert!(
			db.get(MediaId::from(999u64)).is_none(),
			"and an id the box never held costs no read at all"
		);
	}

	/// **Boot builds the DB the savefile path builds** (docs/ram.md, K3).
	/// [`load`] streams redb's rows straight into the final maps now,
	/// instead of `export() → DBData → From<DBData>` — which materialized
	/// the corpus twice at every boot, once as a `Vec<Media>` nobody kept.
	///
	/// The two paths must land on the same DB. The bytes cover the
	/// persisted half; the derived indexes are the half a serialization
	/// can't see, and a `by_hash` naming the other twin or a `by_taken`
	/// short one row breaks quietly, a page at a time, long after boot.
	#[test]
	fn a_streamed_load_is_the_buffered_one() {
		test_env::init();
		let dir = tmp("stream_load");
		// redb holds its file exclusively, so the two loads take turns
		drop(populated_box(&dir));

		let streamed = load(spine_at(&dir));
		let streamed_bytes = serde_json::to_vec(&DBData::from(&streamed)).unwrap();
		let streamed_indexes = derived_indexes(&streamed);
		assert!(streamed.record_count() > 30, "the fixture actually loaded");
		drop(streamed);

		let buffered = DB::from(spine_at(&dir).export().unwrap());
		assert_eq!(
			String::from_utf8_lossy(&serde_json::to_vec(&DBData::from(&buffered)).unwrap()),
			String::from_utf8_lossy(&streamed_bytes),
			"the one-pass load and the `DBData` load disagree on what they hold"
		);
		assert_eq!(
			derived_indexes(&buffered),
			streamed_indexes,
			"…or on an index they derive from it"
		);
	}

	/// **The silent wipe, closed** (`docs/kurji.md`, the forward-compat
	/// fix). `K_VIEWS` is one JSON blob holding *every owner's* views, and
	/// a filter type the running binary didn't know used to be a hard
	/// decode error — which `config_get_txn` swallowed as `None`, which
	/// reset the whole box's view set to empty, after which
	/// the starters were re-minted and the box looked
	/// freshly healthy rather than broken.
	///
	/// So: a blob written by a newer Talebox **loads**, every view that can
	/// be read is kept, and the unreadable one answers honest-absent
	/// instead of taking the others down with it — and is written back out
	/// exactly as it came.
	#[test]
	fn a_views_blob_from_a_newer_box_loads_and_keeps_every_view_it_can_read() {
		use std::collections::BTreeSet;

		use crate::db::views::{Edit, Filter, Layout, Membership, NameScheme, Order, Shape};

		test_env::init();
		let dir = tmp("views_forward");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));
		let flat = Layout {
			shape: Shape::Flat,
			name: NameScheme::Given,
		};
		let readable = db.create_view(
			"anna".into(),
			"by hand".into(),
			Membership {
				all_of: vec![Filter::Arrival(crate::db::Arrived::Drop)],
				..Default::default()
			},
			flat.clone(),
			Order::default(),
		);
		let newer = db.create_view(
			"anna".into(),
			"like this".into(),
			Membership::default(),
			flat,
			Order::default(),
		);

		// Rewrite the blob the way a newer binary would have: one view
		// carrying a filter type — and a layout — this build has never
		// heard of.
		let alien = serde_json::json!({"type": "hologram", "value": {"seed": "quantum"}});
		{
			// The arc has to go before the reopen: redb holds its file
			// exclusively, and `db`'s own handle isn't the only one.
			let spine = db.spine().unwrap();
			let mut blob: serde_json::Value = {
				let txn = spine.read_txn().unwrap();
				let table = txn.open_table(CONFIG).unwrap();
				serde_json::from_slice(table.get(K_VIEWS).unwrap().unwrap().value()).unwrap()
			};
			blob[newer.id.to_string()]["membership"]["all_of"] =
				serde_json::json!([alien.clone()]);
			blob[newer.id.to_string()]["layout"]["shape"] = serde_json::json!("spiral");
			spine.config_put(K_VIEWS, &blob).unwrap();
		}
		drop(db);

		let mut db = load(spine_at(&dir));
		let views = db.views_of("anna");
		assert_eq!(
			views.len(),
			3,
			"both views survive — one unreadable filter must never cost the box its \
			 views — and the ask mints the home view they never had: {views:?}"
		);
		let kept = db.get_view(readable.id, "anna").expect("the readable one");
		assert_eq!(kept.name, "by hand");
		let alien_view = db.get_view(newer.id, "anna").expect("and the newer one");
		assert_eq!(
			alien_view.membership.all_of,
			vec![Filter::Unknown(alien.clone())],
			"the filter is kept whole, not dropped"
		);
		assert_eq!(
			alien_view.layout.shape.degraded(),
			Shape::Flat,
			"an unknown layout degrades — a render falls back, it doesn't refuse"
		);

		// The readable view still resolves; the unreadable one is honestly
		// absent, with a sentence — never an empty set reading as "nothing
		// matched".
		let ask = |_: &[Filter]| -> Result<BTreeSet<crate::db::MediaId>, String> {
			Ok(BTreeSet::new())
		};
		assert!(db.resolve_view("anna", &kept, &ask).is_ok());
		let why = db
			.resolve_view("anna", &alien_view, &ask)
			.expect_err("honest-absent, not a silent everything");
		assert!(why.contains("newer Talebox"), "{why}");

		// …and editing the *other* view doesn't flatten it on the way back
		// to disk.
		db.edit_view(readable.id, "anna", Edit {
			name: Some("renamed".into()),
			..Default::default()
		})
		.unwrap();
		drop(db);
		let mut db = load(spine_at(&dir));
		assert_eq!(
			db.get_view(newer.id, "anna").unwrap().membership.all_of,
			vec![Filter::Unknown(alien)],
			"a rewrite of someone else's view must not cost this one its words"
		);
		assert_eq!(db.views_of("anna").len(), 3);
	}

	/// **The silent wipe's second half** (`docs/kurji.md`, the
	/// forward-compat fix): a view this build can't decode *at all* — not
	/// just a filter it can't read — is kept **verbatim** on disk, and a
	/// later write by anyone must not drop it.
	///
	/// The salvage above keeps every view it can read; the one it can't
	/// used to exist only in the log line, and `persist_view` restates the
	/// whole blob on any write by any owner — so the next write anywhere on
	/// the box erased the newer box's view from the spine. If that view was
	/// an owner's home view, the room then re-minted a fresh one, so the
	/// loss read as "freshly healthy" rather than "lost".
	#[test]
	fn an_undecodable_view_survives_a_later_write() {
		use crate::db::views::{Edit, Layout, Membership, NameScheme, Order, Shape};

		test_env::init();
		let dir = tmp("views_unread_kept");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));
		let flat = Layout {
			shape: Shape::Flat,
			name: NameScheme::Given,
		};
		let ours = db.create_view(
			"anna".into(),
			"ours".into(),
			Membership::default(),
			flat.clone(),
			Order::default(),
		);
		let newer = db.create_view(
			"bob".into(),
			"theirs".into(),
			Membership::default(),
			flat,
			Order::default(),
		);

		// A newer binary's view: `layout.name` is a naming scheme this build
		// has never heard of, and *no* salvaged field reads it — so the whole
		// view fails to decode, unlike an unknown filter, which
		// `Filter::Unknown` reads whole.
		{
			let spine = db.spine().unwrap();
			let mut blob: serde_json::Value = {
				let txn = spine.read_txn().unwrap();
				let table = txn.open_table(CONFIG).unwrap();
				serde_json::from_slice(table.get(K_VIEWS).unwrap().unwrap().value()).unwrap()
			};
			blob[newer.id.to_string()]["layout"]["name"] =
				serde_json::json!("shorten-and-hyphenate");
			spine.config_put(K_VIEWS, &blob).unwrap();
		}
		drop(db);

		let mut db = load(spine_at(&dir));
		assert_eq!(
			db.unread_views.len(),
			1,
			"the undecodable view is salvaged *and kept*, not only counted"
		);
		// The next write is another owner's, and it restates the whole map.
		db.edit_view(ours.id, "anna", Edit {
			name: Some("renamed".into()),
			..Default::default()
		})
		.unwrap();
		// The export shape carries the same half, so a checkpoint, a savefile
		// or a repair fold cannot drop what the blob kept.
		assert_eq!(DBData::from(&db).unread_views.len(), 1);
		drop(db);

		let spine = spine_at(&dir);
		let raw: serde_json::Value = {
			let txn = spine.read_txn().unwrap();
			let table = txn.open_table(CONFIG).unwrap();
			serde_json::from_slice(table.get(K_VIEWS).unwrap().unwrap().value()).unwrap()
		};
		assert_eq!(
			raw[newer.id.to_string()]["layout"]["name"],
			serde_json::json!("shorten-and-hyphenate"),
			"the newer box's view is still in the spine, exactly as it was written"
		);
		assert_eq!(
			raw[ours.id.to_string()]["name"],
			serde_json::json!("renamed"),
			"…and the edit that restated the blob did land"
		);
	}

	/// The boot-migration gate, in-crate: a fresh world imports on first
	/// boot; [`Spine::has_world`] says redb is the truth; the second boot
	/// reads the spine and never the ladder.
	#[test]
	fn a_savefile_imports_once_then_the_spine_is_the_truth() {
		test_env::init();
		let dir = tmp("import");

		// The old world, exactly as a savefile-era media built it
		let mut old = DB::default();
		let a = old
			.add(test_media(1, &vec![1u8, 2, 3]), "alice".into())
			.rlock()
			.id;
		old.add_owner(a, "bob".into());
		let b = old
			.add(test_media(2, &vec![4u8, 5]), "bob".into())
			.rlock()
			.id;
		old.put_on_the_counter(b, false, "bob").unwrap();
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
		let savefile = serde_json::to_string(&DBData::from(&old)).unwrap();

		// First boot: the ladder's parse, then the one-time import
		let mut db: DB = serde_json::from_str(&savefile).unwrap();
		let spine = spine_at(&dir);
		assert!(!spine.has_world(), "a fresh spine holds no world");
		adopt(&mut db, spine);
		let before = canonical(&db);
		// redb holds its file exclusively — the reboot needs it back
		drop(db);

		// Second boot: the world is what skips the import — `boot` never
		// touches the ladder again
		let spine = spine_at(&dir);
		assert!(spine.has_world(), "redb is the truth now, and says so");
		let db = load(spine);
		assert_eq!(canonical(&db), before, "everything rode the transplant");

		// …readable through the same API as ever
		assert!(db.is_owner(a, "alice") && db.is_owner(a, "bob"));
		assert_eq!(db.get_all("bob").len(), 1, "the kept record stays hidden");
		assert_eq!(db.referenced_by(a), vec![claim("babab_dabab")]);
		let hash = FileMeta::from(&vec![1u8, 2, 3]).b3().unwrap();
		assert_eq!(db.get_by_hash(&hash).unwrap().rlock().id, a);
		assert_eq!(db.tree().lookup(dir_id, "a.txt"), Some(file_id));
		assert_eq!(db.tree().stat(file_id).unwrap().mtime, 7);

		// …and a mutation after the load writes through like any other
		let mut db = db;
		let c = db.add(test_media(3, &vec![9u8]), "carol".into()).rlock().id;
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
			.rlock()
			.id;
		db.add_owner(a, "bob".into());
		db.patch(a, Some("sunset.jpg".into()), Some(true), None, "alice")
			.unwrap();
		// The hand-set date: told, then cleared back onto the ladder (the
		// name rung, once the name carries one) — both ride the journal
		db.patch(a, None, None, Some(taken::told(1_700_000_000)), "alice")
			.unwrap();
		db.patch(
			a,
			Some("IMG-20190712-WA0001.jpg".into()),
			None,
			Some(None),
			"alice",
		)
		.unwrap();
		assert_eq!(
			db.get(a).unwrap().rlock().taken.map(|t| t.confidence),
			Some(Confidence::Name)
		);
		let b = db
			.add(test_media(2, &vec![4u8, 5]), "bob".into())
			.rlock()
			.id;
		db.put_on_the_counter(b, false, "bob").unwrap();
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
			.rlock()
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
			fresh.apply(&entry.op.op);
		}
		assert_eq!(
			canonical(&fresh),
			canonical(&db),
			"the log replays to the writer's state"
		);
	}

	/// Retention: the window's boundary is a seq, and until kurji folds over a
	/// base the gate withholds instead of dropping — the cursor's meaning
	/// survives either way, and a follower never sees a seq reused.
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

		// Everything is older than a cutoff from the future: the time window
		// becomes a seq boundary. No base is installed here, so the one gate
		// drops nothing and withholds every author — a fact no base covers
		// keeps its place (`docs/persistence.md`, "Checkpoints, deltas,
		// trim"); `the_trim_drops_the_folded_prefix_once_a_base_covers_it`
		// is the capable half.
		let keep_from = spine.oplog_keep_from(get_secs() + 100);
		let trimmed = spine.oplog_trim_marks(keep_from, None);
		assert_eq!(trimmed.dropped, 0, "no base: the window withholds");
		assert_eq!(spine.oplog_since(0, usize::MAX).len(), 2, "nothing went");
		assert!(!trimmed.withheld.is_empty(), "and it names what it kept");

		// The counter still continues the line: the log never reuses a seq,
		// trimmed or not.
		db.add(test_media(3, &vec![3u8]), "alice".into());
		let tail = db.spine().unwrap().oplog_since(0, usize::MAX);
		assert_eq!(tail.len(), 3);
		assert_eq!(tail.last().unwrap().seq, 3, "the line continues at 3");
		// …and a cursor at the live end still tails correctly
		assert!(db.spine().unwrap().oplog_since(3, usize::MAX).is_empty());
	}

	/// **The trim now drops what the fold covers** — the debt the service
	/// docs carried: "`Fold::fold_over` for the kurji schema is not
	/// written, so `DB::trim_oplog` runs and drops nothing."
	///
	/// `DB::trim_oplog` is the consumer: it asks the history window for the
	/// seq it keeps and hands that to the gate. An aged log — every entry
	/// past the horizon, which is what `oplog_keep_from` answers the log's
	/// end for — is reached here by handing the same boundary in
	/// ([`DB::trim_oplog_at`]); everything after it is the production road.
	///
	/// The gate drops nothing without a base, however old the facts: the
	/// base is what makes a drop safe, and for kurji it is the checkpoint's
	/// fold now (`common::spine::seal::Sealer`, `docs/persistence.md`,
	/// "Checkpoints, deltas, trim").
	#[test]
	fn the_trim_drops_the_folded_prefix_once_a_base_covers_it() {
		test_env::init();
		let dir = tmp("trim_drops");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));
		db.add(test_media(1, &vec![1u8, 2]), "anna".into());
		db.add(test_media(2, &vec![3u8, 4]), "bob".into());
		let spine = db.spine().unwrap();
		assert_eq!(spine.held().len(), 2, "two adds, two facts");
		let whole = serde_json::to_value(spine.fold()).unwrap();

		// No base yet: the window is stepped past every fact and the gate
		// withholds — the invariant a schema that cannot fold keeps.
		db.trim_oplog_at(u64::MAX);
		assert_eq!(spine.held().len(), 2, "no base: nothing goes");

		// The capable seal lane's order: the fold at the cut is installed as
		// the base, and the trim behind it drops what the base covers.
		let base = spine.fold();
		let cut = spine.oplog_end();
		spine.install_base(cut, &base).unwrap();
		db.trim_oplog_at(u64::MAX);
		assert!(spine.held().is_empty(), "the folded prefix went");

		// …and the fold is still the fold of every fact the trim dropped:
		// the base, folded with nothing since its cut.
		assert_eq!(
			serde_json::to_value(spine.fold()).unwrap(),
			whole,
			"the fold after a trim is the fold of the whole"
		);

		// A fact after the trim still folds onto the base, rows and all.
		db.add(test_media(3, &vec![5u8, 6]), "anna".into());
		let after = spine.fold();
		assert_eq!(after.media.len(), 3, "the new record folds onto the base");
		assert!(after.by_owner["anna"].contains(&3u64.into()));
	}

	/// **Silence withholds at boot too** — the seal lane's doctrine
	/// (`common::init::backup`'s `live_floor_with`, pinned by its
	/// `a_member_with_no_live_floor_keeps_its_facts`), applied to kurji's own
	/// boot trim. A box with a record in force gets an **empty** floor: a peer
	/// that is off — or simply not yet heard from, which is how a boot sweep
	/// always starts — may still be owed every fact behind this box's
	/// checkpoint, and the union lane has no other road to them
	/// (`db::union`; `docs/replication.md`, "Author marks").
	///
	/// [`DB::trim_oplog_at`] is the federation-of-zero road (`None`, the
	/// checkpoint gate alone); the boot's [`DB::trim_oplog`] asks
	/// [`DB::boot_floor_with`] for the member half. What this cannot drive
	/// in-process is the plane itself: `common::node::doc()` reads a
	/// process-global `Plane` (`OnceLock`), one per process and not per test,
	/// so the wiring into `node::doc()` is read, not exercised — the floor
	/// argument it hands the gate is what is pinned here.
	#[test]
	fn a_members_boot_trim_withholds_every_author() {
		test_env::init();
		let dir = tmp("boot_trim_withholds");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));
		db.add(test_media(1, &vec![1u8, 2]), "anna".into());
		db.add(test_media(2, &vec![3u8, 4]), "bob".into());
		let spine = db.spine().unwrap();

		// The same shape the seal lane's trim runs in: a base covers the
		// folded prefix, so the gate *could* drop everything the window is
		// past — the floor is the only thing that stops it.
		let base = spine.fold();
		let cut = spine.oplog_end();
		spine.install_base(cut, &base).unwrap();

		// A box with a record in force: the boot floor is the empty one, and
		// no entry may go however old it is.
		let doc =
			common::federation::Doc::bootstrap_at("north", [1u8; 32], "household", vec![]);
		let floor = DB::boot_floor_with(Some(&doc));
		assert!(
			floor.as_ref().is_some_and(Marks::is_empty),
			"a member box's floor is empty, not absent — silence withholds"
		);
		db.trim_oplog_floor(u64::MAX, floor);
		assert_eq!(spine.held().len(), 2, "nothing went");

		// No record in force is the federation-of-zero answer: `None`, the
		// checkpoint gate alone — the folded prefix goes, as
		// [`DB::trim_oplog_at`] drives it.
		assert!(DB::boot_floor_with(None).is_none());
		db.trim_oplog_floor(u64::MAX, None);
		assert!(spine.held().is_empty(), "a federation of zero may trim");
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
		// The child storms until its parent kills it; the explicit bound is
		// what makes that intent compile clean (`for_unbounded_range`).
		for i in 1u64..=u64::MAX {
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
			.filter_map(|entry| match &entry.op.op {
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
		// A load holds no records now (docs/ram.md, K5), so this is 10k
		// *cold* reads: a redb get, a parse and a heal each. The work
		// didn't appear — it moved off boot and onto first use.
		let t = Instant::now();
		for i in 1..=10_000u64 {
			std::hint::black_box(db.get(MediaId::from(i)));
		}
		let get_loaded = t.elapsed();
		// …and the same ids again, hot: what the cache is for
		let t = Instant::now();
		for i in 1..=10_000u64 {
			std::hint::black_box(db.get(MediaId::from(i)));
		}
		let get_hot = t.elapsed();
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
			 get x10k: {get_loaded:?} cold / {get_hot:?} hot, stat x10k: {stat_live:?} live \
			 / {stat_loaded:?} loaded, readdir(100): {readdir_live:?} live / \
			 {readdir_loaded:?} loaded",
			dirs * files / 1000
		);
	}

	/// **The settling cell for Q2** (`the 2026-09-11 review`): a box
	/// restores from a pool head, keeps that pool's `high.json`, commits one
	/// fact and seals — its own seal must land, not be refused as a rewind
	/// against the marks the head already advertised ([`Spine::seed_marks`],
	/// the step auth's `adopt_data` takes).
	///
	/// The work rides a child process: `common::init::pool` is a process-wide
	/// `OnceLock` reading process-wide env, and under this suite's single
	/// thread an earlier test (the knobs ones) may have frozen it at the dev
	/// pool. A fresh process is the only place the env can point at a
	/// throwaway pool — the same reason `the_kill_storm_child_runs_forever`
	/// has a parent. The child is `#[ignore]`d so it only ever runs here.
	#[test]
	fn a_restored_box_seals_over_the_head_it_came_from() {
		let dir = tmp("restore_seal");
		let exe = std::env::current_exe().unwrap();
		let out = std::process::Command::new(exe)
			.args([
				"db::spine::test::the_settling_child_seals_over_the_restored_head",
				"--ignored",
				"--exact",
				"--nocapture",
			])
			.env("KURJI_RESTORE_DIR", &*dir)
			.output()
			.unwrap();
		assert!(
			out.status.success(),
			"the settling child failed ({:?}):\n{}\n{}",
			out.status,
			String::from_utf8_lossy(&out.stdout),
			String::from_utf8_lossy(&out.stderr)
		);
	}

	/// The child half of [`a_restored_box_seals_over_the_head_it_came_from`]
	/// — see its doc for why this is a sidecar. `KURJI_RESTORE_DIR` is the
	/// parent's scratch; without it there is nothing to run and this is a
	/// no-op.
	#[test]
	#[ignore]
	fn the_settling_child_seals_over_the_restored_head() {
		let Some(dir) = std::env::var_os("KURJI_RESTORE_DIR") else {
			return;
		};
		let dir = std::path::PathBuf::from(dir);
		use common::{conf::Conf, spine::seal::Sealer};
		use pool::{Budget, head::Applied};

		// This process runs one test (`--exact`): point the box's home at the
		// parent's scratch before the first dereference. **One name for the
		// four it replaces** (`MEDIA_FOLDER`/`POOL_FOLDER`/`K_FAMILY`/`K_NODE`):
		// the pool is `<home>/pool`, the keys are `<home>/family.k` and
		// `<home>/node.k`, and the spine and savefile are the home's own names.
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("TALEBOX_DATA", &dir) };
		let pool = common::init::pool().expect("a throwaway pool opens");

		// The world that gets restored: two anna uploads, sealed with her marks.
		{
			let mut writer = DB::default();
			adopt(&mut writer, Spine::open(&dir.join("writer.redb")).unwrap());
			writer.add(test_media(1, &vec![1, 9]), "anna".into());
			writer.add(test_media(2, &vec![2, 9]), "anna".into());
			let mut sealer = Sealer::new(writer.spine().unwrap());
			let marks = sealer.marks();
			assert_eq!(marks.get("anna"), 2, "two uploads, one author");
			pool
				.snapshot_reader_with(
					"kurji",
					&sealer.envelope(get_secs()).unwrap()[..],
					&Budget::default(),
					Applied::default().with_marks(marks),
				)
				.unwrap();
		}

		// The restore: no local world, no redb — the head and `high.json` stand.
		// `resolve_from` with nothing set is the box's own config: the home
		// just named decides the spine (`<home>/kurji.spine.redb`, absent),
		// which is what makes the ladder fall through to the head.
		let conf: &'static Conf = Box::leak(Box::new(Conf::resolve_from("kurji", |_| None)));
		let mut restored = boot(conf);

		// One new fact, sealed under the same high-water: accepted, not a rewind.
		restored.add(test_media(3, &vec![3, 9]), "anna".into());
		let spine = restored.spine().unwrap();
		let mut sealer = Sealer::new(spine.clone());
		let marks = sealer.marks();
		pool
			.snapshot_reader_with(
				"kurji",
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

	// ── the names the fold drops (2026-09-23) ─────────────────────────

	/// **Run A's shape**: records born under the person, their names patched
	/// in the client's newest-first order. A record's birth and its name
	/// must share one counter stream — both authored by the person — so the
	/// fold keeps every name. Before the fix the name patches were authored
	/// `""`, and the two counter streams crossed in the middle of the run:
	/// every name below the crossing folded away. The run is a hundred and
	/// twenty records rather than run A's thousand and eighty so the suite
	/// pays seconds, not minutes: the crossing is the same shape, and
	/// `the_run_a_shape_a_boot_repairs` replays the full thousand at once.
	#[test]
	fn every_name_survives_the_fold_after_a_newest_first_run() {
		test_env::init();
		let dir = tmp("run_a_names");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));
		const N: u64 = 120;
		for id in 1..=N {
			db.add(test_media(id, &id.to_le_bytes().to_vec()), "rubend".into());
		}
		// The client sends newest first: the last record's name is written
		// first, so the naming stream runs the other way across the adds.
		for id in (1..=N).rev() {
			db.patch_with(
				id.into(),
				Some(format!("file_{id}.jpg")),
				None,
				None,
				false,
				"rubend",
			)
			.unwrap();
		}
		db.persist_barrier();
		let folded = db.spine().unwrap().fold();
		let missing: Vec<u64> = folded
			.media
			.iter()
			.filter(|m| m.name != format!("file_{}.jpg", m.id.inner()))
			.map(|m| m.id.inner())
			.collect();
		assert!(
			missing.is_empty(),
			"{} of {N} names folded away; first missing: {:?}",
			missing.len(),
			missing.first()
		);
	}

	/// **An old rename must not come back on a re-added record** — and
	/// today it does: the rename rode the service's stream (`""`), whose
	/// counters ran long enough to out-sort the record's own re-add. With
	/// one stream the order is the person's: birth, rename, delete, re-add,
	/// and the re-add states the record whole.
	#[test]
	fn an_old_rename_does_not_revive_on_a_readded_record() {
		test_env::init();
		let dir = tmp("readd_stale");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));
		let id = db
			.add(test_media(1, &vec![1, 2, 3]), "rubend".into())
			.rlock()
			.id;
		// The rename and a few later ones: the stream that carries them is
		// longer than the record's own, which is the shape that revived it.
		for _ in 0..10 {
			db.patch_with(id, Some("stale.jpg".into()), None, None, false, "rubend")
				.unwrap();
		}
		db.del_named(id, "rubend").unwrap();
		let again = db
			.add(test_media(1, &vec![1, 2, 3]), "rubend".into())
			.rlock()
			.id;
		assert_eq!(again, id, "the same bytes, the same record");
		db.persist_barrier();
		let folded = db.spine().unwrap().fold();
		let name = folded
			.media
			.iter()
			.find(|m| m.id == id)
			.map(|m| m.name.clone());
		assert_eq!(
			name.as_deref(),
			Some("file_1.bin"),
			"the re-add's own name stands; the old rename must not revive"
		);
	}

	/// **A rename after a re-add must land.** The person renamed the
	/// freshly re-added record; with the rename authored by them it sits
	/// above the re-add in their own stream and the fold keeps it. Today it
	/// is authored `""` with a counter below the re-add and folds away.
	#[test]
	fn a_rename_after_a_readd_lands() {
		test_env::init();
		let dir = tmp("readd_rename");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));
		let id = db
			.add(test_media(1, &vec![1, 2, 3]), "rubend".into())
			.rlock()
			.id;
		db.del_named(id, "rubend").unwrap();
		let again = db
			.add(test_media(1, &vec![1, 2, 3]), "rubend".into())
			.rlock()
			.id;
		assert_eq!(again, id, "the same bytes, the same record");
		db.patch_with(id, Some("renamed.jpg".into()), None, None, false, "rubend")
			.unwrap();
		db.persist_barrier();
		let folded = db.spine().unwrap().fold();
		let name = folded
			.media
			.iter()
			.find(|m| m.id == id)
			.map(|m| m.name.clone());
		assert_eq!(
			name.as_deref(),
			Some("renamed.jpg"),
			"the rename came after the re-add and must stand"
		);
	}

	/// **One historical lane**: replay `ops` onto the state and commit them
	/// under `actor` in one batch, the rows the batch implies riding the
	/// same commit (what every door's own `spine_commit` writes). This is
	/// how the pre-fix naming lane's facts got their counters — the shape
	/// the repair exists for.
	fn commit_lane(db: &mut DB, actor: &str, ops: Vec<Op>) {
		let mut rows = Rows::default();
		for op in &ops {
			db.apply(op);
			match op {
				Op::MediaAdd { media, owner } => {
					rows.records_put.push((**media).clone());
					rows.owners_put.push((owner.clone(), media.id));
				},
				Op::OwnerAdd { id, owner } => rows.owners_put.push((owner.clone(), *id)),
				Op::OwnerDel { id, owner } => rows.owners_del.push((owner.clone(), *id)),
				Op::MediaDel { id } => rows.records_del.push(*id),
				Op::MediaPatch { id, .. } | Op::CounterSet { id, .. } => {
					if let Some(media) = db.get(*id) {
						rows.records_put.push(media.rlock().clone());
					}
				},
				_ => {},
			}
		}
		db.spine_commit(rows, ops, actor, false);
	}

	/// The records a fold names differently from the tree leg's own name.
	fn lost_names(folded: &DBData) -> Vec<u64> {
		folded
			.media
			.iter()
			.filter(|m| m.name != format!("file_{}.jpg", m.id.inner()))
			.map(|m| m.id.inner())
			.collect()
	}

	/// The records a fold dates differently from the naming lane's rung —
	/// the date the patch carried beside the name.
	fn lost_dates(folded: &DBData) -> Vec<u64> {
		folded
			.media
			.iter()
			.filter(|m| m.taken != Some(naming_date(m.id.inner())))
			.map(|m| m.id.inner())
			.collect()
	}

	/// The date the naming lane's patch carried for one record.
	fn naming_date(id: u64) -> Taken {
		Taken {
			ts: 1_700_000_000 + id as i64,
			confidence: Confidence::Name,
		}
	}

	/// One record's materialized name, or `None` when the fold took it.
	fn folded_name(folded: &DBData, id: MediaId) -> Option<String> {
		folded
			.media
			.iter()
			.find(|m| m.id == id)
			.map(|m| m.name.clone())
	}

	/// **Run A's shape, and the repair a boot runs.** A thousand and eighty
	/// records born under one author with ascending counters, their names
	/// patched under the service (`""`) in the client's newest-first order —
	/// the facts run A left behind, in the batches the old lane wrote them
	/// in. The fold drops every name whose patch sorts below its add; the
	/// rows still hold them; [`DB::repair_dropped_names`] restates them
	/// under the person, and both a whole fold and a fold over a base land
	/// every name. The second run restates nothing.
	#[test]
	fn the_run_a_shape_a_boot_repairs() {
		use common::spine::Fold as _;
		test_env::init();
		let dir = tmp("run_a_repair");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));
		const N: u64 = 1080;
		fn record(id: u64) -> Media { test_media(id, &id.to_le_bytes().to_vec()) }
		fn patched(id: u64) -> Op {
			Op::MediaPatch {
				id: id.into(),
				name: Some(format!("file_{id}.jpg")),
				shared: None,
				// The naming lane's patch stated the name rung's date beside
				// the name, as `DB::patch_with` computes it.
				taken: Some(Some(naming_date(id))),
				pool: None,
			}
		}
		// The births: one commit, counters ascending.
		let adds: Vec<Op> = (1..=N)
			.map(|id| Op::MediaAdd {
				media: Box::new(record(id)),
				owner: "rubend".into(),
			})
			.collect();
		commit_lane(&mut db, "rubend", adds);
		// The client sends newest first: record N is named first.
		let names: Vec<Op> = (1..=N).rev().map(patched).collect();
		commit_lane(&mut db, "", names);
		db.persist_barrier();

		// A boot: the rows come back from redb, the fold from the log.
		drop(db);
		let mut db = load(spine_at(&dir));
		let before = lost_names(&db.spine().unwrap().fold());
		assert_eq!(
			before.len(),
			(N / 2) as usize,
			"the shape loses half its names to the fold"
		);
		assert_eq!(
			lost_dates(&db.spine().unwrap().fold()).len(),
			(N / 2) as usize,
			"and the dates the same patches carried"
		);
		let restated = db.repair_dropped_names();
		assert_eq!(
			restated,
			before.len(),
			"every dropped name is restated as the person's own"
		);
		let folded = db.spine().unwrap().fold();
		assert!(lost_names(&folded).is_empty(), "every name comes back");
		assert!(
			lost_dates(&folded).is_empty(),
			"and so does every date the naming lane stated"
		);

		// The fold-over-base path (`Fold::fold_over`) lands every name too.
		let facts = db.spine().unwrap().facts();
		let (prefix, tail) = facts.split_at(facts.len() / 3);
		let base = KurjiSchema::fold(prefix);
		let over =
			KurjiSchema::fold_over(&base, tail).expect("kurji folds over its own base");
		assert!(
			lost_names(&over).is_empty(),
			"a tail folded over a base drops them"
		);
		assert_eq!(db.repair_dropped_names(), 0, "idempotent");
	}

	/// **The repair reads the room, not the resurrected old rename.** A
	/// record deleted and re-added after a service-authored rename still
	/// folds to the old name (the facts are the old shape) while its row
	/// says what the re-add stated: the repair restates the row's name under
	/// the person, so a later refold keeps the re-add's word — the repair
	/// does not undo the delete/re-add rule it exists beside. The person
	/// here keeps uploading past the re-add, as run A's rubend did (2163
	/// facts against the service's 1078), so their next counter out-sorts
	/// the stale write.
	#[test]
	fn the_repair_reads_the_readds_name_not_a_resurrected_rename() {
		test_env::init();
		let dir = tmp("readd_repair");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));
		let id = db
			.add(test_media(1, &vec![1, 2, 3]), "rubend".into())
			.rlock()
			.id;
		// The old lane's rename, and enough of them that its stream outlives
		// the record's own — the shape that revives it past a re-add.
		let rename = Op::MediaPatch {
			id,
			name: Some("stale.jpg".into()),
			shared: None,
			taken: None,
			pool: None,
		};
		for _ in 0..10 {
			commit_lane(&mut db, "", vec![rename.clone()]);
		}
		db.del_named(id, "rubend").unwrap();
		let again = db
			.add(test_media(1, &vec![1, 2, 3]), "rubend".into())
			.rlock()
			.id;
		assert_eq!(again, id, "the same bytes, the same record");
		// The library behind the person, written after the re-add, so their
		// stream is the long one at repair time.
		for spare in 100..126u64 {
			db.add(
				test_media(spare, &spare.to_le_bytes().to_vec()),
				"rubend".into(),
			);
		}
		db.persist_barrier();
		let folded = db.spine().unwrap().fold();
		assert_eq!(
			folded_name(&folded, id).as_deref(),
			Some("stale.jpg"),
			"the old shape still revives the rename"
		);
		assert_eq!(
			db.get(id).unwrap().rlock().name,
			"file_1.bin",
			"the row says what the re-add stated"
		);
		assert_eq!(db.repair_dropped_names(), 1);
		assert_eq!(
			folded_name(&db.spine().unwrap().fold(), id).as_deref(),
			Some("file_1.bin"),
			"the re-add's word stands after the repair"
		);
		assert_eq!(db.repair_dropped_names(), 0, "idempotent");
	}

	/// **A name no owner's stream can lift is left alone.** The same shape
	/// without the library behind the person: the stale service write is
	/// longer than anything their own run can mint, so the repair leaves the
	/// record to the fold's answer rather than mint a fact that loses — and
	/// the second pass writes nothing, so the log never grows chasing a race
	/// it cannot win.
	#[test]
	fn a_name_no_owner_stream_can_lift_is_left_alone() {
		test_env::init();
		let dir = tmp("readd_residue");
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));
		for media_id in 1..=2u64 {
			let id = db
				.add(
					test_media(media_id, &vec![media_id as u8, 2, 3]),
					"rubend".into(),
				)
				.rlock()
				.id;
			let rename = Op::MediaPatch {
				id,
				name: Some(format!("stale_{media_id}.jpg")),
				shared: None,
				taken: None,
				pool: None,
			};
			for _ in 0..10 {
				commit_lane(&mut db, "", vec![rename.clone()]);
			}
			db.del_named(id, "rubend").unwrap();
			db.add(
				test_media(media_id, &vec![media_id as u8, 2, 3]),
				"rubend".into(),
			);
		}
		db.persist_barrier();
		let log = db.spine().unwrap().facts().len();
		assert_eq!(db.repair_dropped_names(), 0, "nothing the repair can lift");
		assert_eq!(
			db.repair_dropped_names(),
			0,
			"and no growth on the next pass"
		);
		assert_eq!(
			db.spine().unwrap().facts().len(),
			log,
			"the repair never restates a fact that would lose"
		);
	}
}
