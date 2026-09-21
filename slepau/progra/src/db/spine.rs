//! progra's spine (docs/persistence.md, migration step 2): redb is the
//! truth on disk behind the existing [`DB`] API — progra's [`Schema`] over
//! the generic core, as chunk's, auth's and zarci's are.
//!
//! **The repo register is the row.** One `repos` table keyed by the
//! proquint's inner `u64`; a repo moves whole (refs + bundle + media), so a
//! batch is one put.
//!
//! **Every commit is durable.** A push's ack means its fact is on disk;
//! `try_commit` hands a failure back rather than swallowing it, and the
//! caller refuses instead of reporting a push that never landed.
//!
//! **Boot.** [`boot`] opens the spine beside the savefile. Initialized →
//! it is the truth. Not yet → the recovery ladder (savefile → pool head →
//! empty) is read once, imported in one transaction, and the savefile is
//! set aside (`docs/family_services.md`, progra: the import runs once, as
//! kurji's and chunk's ladders already do).
//!
//! **The facts face** (`docs/replication.md`, "Facts and union"): [`adopt_facts`] lands
//! a cargo, folds the whole log and writes the row diff in **one**
//! transaction ([`Spine::union_facts_with`]), then [`reload`] hands back
//! the state the rows now say. The fold itself is `db::fold`.

use std::{
	collections::BTreeMap,
	path::{Path, PathBuf},
	sync::Arc,
};

use common::{
	conf::Conf,
	spine::{Fact, FactKey, Schema, json},
};
use log::info;
use pool::head::Marks;
use redb::{ReadTransaction, ReadableTableMetadata, TableDefinition, WriteTransaction};
use serde::{Deserialize, Serialize};

use super::{DB, Repo, RepoId};

/// progra's spine: the generic core carrying [`PrograSchema`].
pub type Spine = common::spine::Spine<PrograSchema>;

/// `repo id (u64) → Repo` (JSON) — the register's rows. A repo's move is
/// one put; there is no delete door and no tombstone (`docs/family_services.md`,
/// progra), so the table only ever grows.
const REPOS: TableDefinition<u64, &[u8]> = TableDefinition::new("repos");

/// Where the spine lives: beside the savefile the box used to write —
/// `PROGRA_DB_PATH`'s folder, `progra.spine.redb`.
pub fn path(conf: &Conf) -> PathBuf {
	Path::new(&conf.db_path)
		.parent()
		.unwrap_or_else(|| Path::new(""))
		.join("progra.spine.redb")
}

/// The row-level half of one commit. One register moves whole, so there is
/// one put and no deletes: no door deletes a repo, and a row no fact can
/// speak for survives the fold by construction (the conservative rule).
#[derive(Default)]
pub struct Rows {
	pub repos_put: Vec<(RepoId, Repo)>,
}

impl Rows {
	fn is_empty(&self) -> bool { self.repos_put.is_empty() }
}

/// The op body — progra's fact vocabulary. A push carries `base`, the
/// bundle hash it was made against, so the fold can tell a word that stood
/// on the standing bundle from one that stood on somebody else's
/// (`docs/family_services.md`, progra).
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
	/// A repo created — carried whole, and the repo's own register: the
	/// derived id means every honest opener of this repo says the same
	/// owner, name and remote.
	RepoOpened {
		id: RepoId,
		owner: String,
		name: String,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		remote: Option<String>,
	},
	/// A bundle pushed: the refs and the pointer, whole.
	RepoPushed {
		id: RepoId,
		refs: BTreeMap<String, String>,
		/// blake3 (64 hex) of the pushed bundle, anchored in kurji
		bundle: String,
		/// The media record holding those bytes
		media: String,
		/// The bundle this push was made against; `None` when the pusher's
		/// box held no bundle for the repo.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		base: Option<String>,
	},
}

/// **One fact's counter, beside its body**, as auth's and zarci's `Stamped`
/// are. The register's fold orders writers by `(counter, author, op_id)`,
/// and the counter is the author's own ordinal — never a wall clock and
/// never an arrival order. A box derives its next counter from every fact
/// of that author its log already holds ([`common::spine::Spine::next_counter`]),
/// so a write made after seeing a peer's fact sorts after it.
///
/// **The body is flattened**, so an entry keeps the top-level spelling
/// (`op` is the tag, the body sits beside it). Every fact carries a
/// counter; a counter-less entry is refused, not read at zero.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Stamped {
	/// The author's ordinal for this fact.
	pub counter: u64,
	#[serde(flatten)]
	pub op: Op,
}

impl Stamped {
	pub fn new(counter: u64, op: Op) -> Self { Self { counter, op } }
}

/// progra's [`Schema`]: one register table, the savefile-shaped [`DB`] as
/// `Data`, and the [`Stamped`] fact vocabulary above.
pub struct PrograSchema;

impl Schema for PrograSchema {
	const SERVICE: &'static str = "progra";
	type Data = DB;
	type Op = Stamped;
	type Rows = Rows;

	fn rows_empty(rows: &Rows) -> bool { rows.is_empty() }

	fn apply_rows(txn: &WriteTransaction, rows: &Rows) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut repos = txn.open_table(REPOS).map_err(|e| err(&e))?;
		for (id, repo) in &rows.repos_put {
			repos
				.insert(id.inner(), json(repo)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		Ok(())
	}

	/// The one-time import: every repo written, counts verified before
	/// returning. A count that doesn't match aborts the whole transaction —
	/// no marker, nothing half-adopted, the savefile intact.
	fn import(txn: &WriteTransaction, data: &DB) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut repos = txn.open_table(REPOS).map_err(|e| err(&e))?;
		for (id, repo) in &data.repos {
			repos
				.insert(id.inner(), json(repo)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let got = repos.len().map_err(|e| err(&e))?;
		if got != data.repos.len() as u64 {
			return Err(format!(
				"The import lost rows: repos holds {got}, the savefile said {}.",
				data.repos.len()
			));
		}
		Ok(())
	}

	/// Everything back out, savefile-shaped — one range scan.
	fn export(txn: &ReadTransaction) -> Result<DB, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut db = DB::default();
		let repos = txn.open_table(REPOS).map_err(|e| err(&e))?;
		for row in repos.range::<u64>(..).map_err(|e| err(&e))? {
			let (key, value) = row.map_err(|e| err(&e))?;
			db.repos.insert(
				RepoId::from(key.value()),
				serde_json::from_slice(value.value()).map_err(|e| err(&e))?,
			);
		}
		Ok(db)
	}

	fn tables() -> &'static [&'static str] { &["repos"] }

	fn table_len(txn: &ReadTransaction, name: &str) -> Result<u64, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		match name {
			"repos" => txn.open_table(REPOS).map_err(|e| err(&e))?.len(),
			_ => return Err(format!("progra has no table named '{name}'")),
		}
		.map_err(|e| err(&e))
	}

	/// `cat <id>`: a repo by its proquint.
	fn cat(txn: &ReadTransaction, id: &str) -> Result<Option<serde_json::Value>, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let Ok(id) = id.parse::<RepoId>() else {
			return Ok(None);
		};
		let repos = txn.open_table(REPOS).map_err(|e| err(&e))?;
		match repos.get(id.inner()).map_err(|e| err(&e))? {
			Some(row) => serde_json::from_slice(row.value())
				.map(Some)
				.map_err(|e| err(&e)),
			None => Ok(None),
		}
	}
}

/// The whole spine as savefile-shaped JSON — a stopped box's state, for
/// whoever used to read `progra.db.json`. Needs the box stopped: redb
/// holds its file exclusively.
pub fn export_json(path: &Path) -> Result<serde_json::Value, String> {
	common::spine::export_json::<PrograSchema>(path)
}

/// [`Spine::union_facts_with`]'s rows half: the fold re-materialized onto
/// the transaction's own tables.
///
/// **Every repo the fold holds is re-put; nothing is ever deleted.** That is
/// every id in `data.repos` — not only the ids this cargo's facts touched —
/// so each adoption rewrites the whole register, and an upsert never moves a
/// row the incoming facts already agree with. The fold only speaks for repos
/// a fact built (an open, with pushes on top), so a row a savefile import
/// carried in — or one whose facts a trim took out of the log — survives
/// exactly as it stands. That is the conservative rule
/// (`docs/family_services.md`, progra): with no delete door, the whole-fold
/// put is also all the diff there is.
fn rows_for(
	_txn: &WriteTransaction,
	_fresh: &[Fact<Stamped>],
	data: &DB,
) -> Result<Rows, String> {
	Ok(Rows {
		repos_put: data
			.repos
			.iter()
			.map(|(id, repo)| (*id, repo.clone()))
			.collect(),
	})
}

/// **The union receiver's one call**: adopt the facts, fold them, and make
/// the rows say what the fold says — one durable transaction
/// ([`Spine::union_facts_with`]), so a crash cannot leave the rows behind
/// the log boot trusts. Answers how many facts were new and the state the
/// whole log now folds to.
pub fn adopt_facts(
	spine: &Spine,
	facts: &[Fact<Stamped>],
) -> Result<(usize, DB), String> {
	spine.union_facts_with(facts, rows_for)
}

/// The in-memory state a union receiver swaps in after its one
/// transaction: the rows exactly as redb now holds them — including a row
/// no fact can speak for, which the fold alone does not hold.
pub fn reload(spine: &Arc<Spine>) -> Result<DB, String> {
	let mut db = spine.export()?;
	db.spine = Some(spine.clone());
	Ok(db)
}

/// Installs this box's fact key, when it has one, so every op committed
/// from here on carries a proof (`docs/replication.md`, "Idempotence").
///
/// **No `K_NODE` in reach is the test shape**, and a keyless spine takes
/// unsigned facts on purpose; production always has the key, minted at
/// pool open. A key file that is there and unreadable is neither shape,
/// and carrying on would silently return to signing nothing — so that one
/// is fatal, like a spine that won't open.
fn sign_facts(spine: &Spine) {
	let path = Path::new(pool::K_NODE.as_str());
	match FactKey::load(path) {
		Ok(key) => spine.sign_facts_with(key),
		Err(pool::PoolError::NotFound(_)) => {},
		Err(e) => panic!("Couldn't load the node key at {path:?}: {e}"),
	}
}

/// progra's boot: the spine when it's the truth, the recovery ladder
/// (savefile → pool head → empty) imported once when it isn't.
pub fn boot(conf: &'static Conf) -> DB {
	let path = path(conf);
	let spine = Spine::open(&path).unwrap_or_else(|e| {
		// A progra that can't open its truth must not serve and quietly
		// rebuild an empty world over it
		panic!("Couldn't open the spine at {path:?}: {e}");
	});
	// The fact key goes in before anything can commit: a box that signs its
	// heads signs its facts with the same key, and the log the ladder
	// imports below has its next ops signed too.
	sign_facts(&spine);
	if spine.initialized() {
		load(spine)
	} else {
		let (mut db, marks) = ladder(conf);
		adopt_with_marks(&mut db, spine, marks);
		// The savefile is imported and verified — set it aside rather than
		// delete it, so the pre-transplant original survives verbatim.
		common::spine::set_aside_savefile(&conf.db_path);
		db
	}
}

/// Second boot onward: the spine is the truth, loaded whole into the same
/// in-memory shape a savefile load always built.
pub fn load(spine: Spine) -> DB {
	let mut db = spine
		.export()
		.unwrap_or_else(|e| panic!("Couldn't read the spine back: {e}"));
	info!(
		"The spine is the truth: {} repo(s), op-log at seq {}.",
		db.repos.len(),
		spine.oplog_end()
	);
	db.spine = Some(Arc::new(spine));
	db
}

/// First boot: whatever the ladder found — a real savefile, a pool head,
/// or an empty world — goes into the spine in one transaction, counts
/// verified before the commit, and the savefile is never read again.
pub fn adopt(db: &mut DB, spine: Spine) { adopt_with_marks(db, spine, Marks::default()); }

/// [`adopt`] with the coverage a restored pool head advertised. The marks
/// are seeded **last** (auth's `adopt_data` is the shape): the import's own
/// facts are a fresh count, and seeding the difference keeps this box's
/// next seal from being refused as a rewind against the high-water it
/// already published.
fn adopt_with_marks(db: &mut DB, spine: Spine, marks: Marks) {
	// A caller that builds a spine here rather than through [`boot`] — the
	// tests, the CLI's import path — gets the box key installed the same
	// way, so the log's next ops are signed.
	sign_facts(&spine);
	spine
		.import(db)
		.unwrap_or_else(|e| panic!("Couldn't import the savefile into the spine: {e}"));
	info!(
		"Imported the savefile into the spine ({} repo(s), counts verified) — redb is the \
		 truth now.",
		db.repos.len()
	);
	if !marks.is_empty() {
		spine
			.seed_marks(&marks)
			.unwrap_or_else(|e| panic!("Couldn't seed the restored marks: {e}"));
	}
	db.spine = Some(Arc::new(spine));
}

/// The recovery ladder ([`common::spine::boot::ladder_with_marks`]),
/// progra-shaped: whatever Data it found, plus an envelope head's ops-since
/// replayed through [`DB::apply`] — the same per-fact walk the fold runs,
/// one entry at a time — and the head's marks for the import to seed.
fn ladder(conf: &'static Conf) -> (DB, Marks) {
	let (mut db, ops, marks) = common::spine::boot::ladder_with_marks::<PrograSchema>(conf);
	for entry in &ops {
		db.apply(&entry.op, &entry.actor);
	}
	(db, marks)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::db::{
		Push,
		fixture::{adopt_signed, adopted, key, pushed, signed, spine_at, tmp},
	};

	/// A savefile's shape imports once, then the spine is the truth: the
	/// rows export back byte-for-byte, and the second boot doesn't read the
	/// savefile again.
	#[test]
	fn a_savefile_imports_once_then_the_spine_is_the_truth() {
		let dir = tmp("progra_spine", "import");
		let mut savefile = DB::default();
		let (id, _) = savefile.create_or_match("anna", "notes", None).unwrap();
		savefile
			.set_bundle(id, Default::default(), "b3-one", "media_one", "anna")
			.unwrap();

		let mut booted = savefile;
		adopt_signed(&mut booted, spine_at(&dir));
		assert_eq!(booted.get(id).unwrap().bundle.as_deref(), Some("b3-one"));

		drop(booted);
		// The spine alone, off the same path, says everything the savefile did
		let again = load(spine_at(&dir));
		assert_eq!(again.repos.len(), 1);
		assert_eq!(again.get(id).unwrap().bundle.as_deref(), Some("b3-one"));
	}

	/// A push committed through `set_bundle` is a fact the log hands back,
	/// signed by the spine's key: the local write *is* the fact.
	#[test]
	fn a_local_push_is_a_fact_and_a_repush_is_not() {
		let dir = tmp("progra_spine", "local");
		let mut db = adopted(&dir);
		let (id, _) = db.create_or_match("anna", "notes", None).unwrap();
		db.set_bundle(id, Default::default(), "b3-one", "media_one", "anna")
			.unwrap();
		let facts = db.spine().unwrap().facts();
		assert_eq!(facts.len(), 2, "one open, one push");
		assert_eq!(facts[1].op.counter, 2);
		assert!(
			facts[1].proof.is_some(),
			"a fixture with a key signs what it commits"
		);
		// The same bytes again: no fact, no move
		assert_eq!(
			db.set_bundle(id, Default::default(), "b3-one", "media_one", "anna")
				.unwrap(),
			Some(Push::Unchanged)
		);
		assert_eq!(db.spine().unwrap().facts().len(), 2);
	}

	/// The folded register survives a reload: facts in, rows out, and the
	/// `lost` name the fold computed is already in the row the receiver
	/// reads back.
	#[test]
	fn the_rows_and_the_fold_agree_after_adoption() {
		let dir = tmp("progra_spine", "adopt");
		let mut db = adopted(&dir);
		let (id, _) = db.create_or_match("anna", "notes", None).unwrap();
		let key = key();
		let winner = signed(pushed(id, "anna", 2, "b3-a"), &key);
		let loser = signed(pushed(id, "bob", 3, "b3-b"), &key);
		let (landed, data) = adopt_facts(&db.spine().unwrap(), &[winner, loser]).unwrap();
		assert_eq!(landed, 2);
		let repo = data.get(id).unwrap();
		assert_eq!(repo.bundle.as_deref(), Some("b3-a"));
		assert_eq!(repo.lost.len(), 1, "the losing word is named: {repo:?}");
		let reloaded = reload(&db.spine().unwrap()).unwrap();
		assert_eq!(reloaded.get(id).unwrap().lost.len(), 1);
	}

	/// **The rule the fixtures are shaped around**: a spine with a signer
	/// takes a fact only with a proof that verifies under its key. The same
	/// op is refused unsigned and lands once signed.
	#[test]
	fn a_signing_spine_refuses_an_unsigned_fact_and_takes_the_signed_one() {
		let dir = tmp("progra_spine", "signing");
		let mut db = adopted(&dir);
		let (id, _) = db.create_or_match("anna", "notes", None).unwrap();
		let spine = db.spine().unwrap();
		let before = spine.facts().len();

		let unsigned = pushed(id, "anna", 2, "b3-a");
		let refused = adopt_facts(&spine, std::slice::from_ref(&unsigned))
			.err()
			.expect("a signing spine admits no unsigned fact");
		assert!(
			refused.contains("carries no proof"),
			"the refusal names the missing proof: {refused}"
		);
		assert_eq!(spine.facts().len(), before, "a refused cargo lands nothing");

		let (landed, data) = adopt_facts(&spine, &[signed(unsigned, &key())]).unwrap();
		assert_eq!(landed, 1, "the same op, signed by the spine's key, adopts");
		assert_eq!(data.get(id).unwrap().bundle.as_deref(), Some("b3-a"));
	}

	/// **The settling cell for Q2** (`the 2026-09-11 review`): a box
	/// restores from a pool head, keeps that pool's `high.json`, commits one
	/// fact and seals — its own seal must land, not be refused as a rewind
	/// against the marks the head already advertised ([`Spine::seed_marks`],
	/// the step auth's `adopt_data` takes).
	#[test]
	fn a_restored_box_seals_over_the_head_it_came_from() {
		use common::{conf::Conf, spine::seal::Sealer, utils::get_secs};
		use pool::{Budget, head::Applied};

		let dir = tmp("progra_spine", "restore_seal");
		// The process pool is opened once, off env (`common::init::pool`):
		// point it at a throwaway folder before anything dereferences it.
		// Nextest runs one test per process, so nothing here leaks.
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe {
			std::env::set_var("POOL_FOLDER", dir.join("pool"));
			std::env::set_var("K_FAMILY", dir.join("family.k"));
			std::env::set_var("K_NODE", dir.join("node.k"));
		}
		let pool = common::init::pool().expect("a throwaway pool opens");

		// The world that gets restored: two anna facts, sealed with her marks.
		{
			let mut writer = DB::default();
			adopt(&mut writer, Spine::open(&dir.join("writer.redb")).unwrap());
			let (id, _) = writer.create_or_match("anna", "notes", None).unwrap();
			writer
				.set_bundle(id, Default::default(), "b3-one", "media_one", "anna")
				.unwrap();
			let mut sealer = Sealer::new(writer.spine().unwrap());
			let marks = sealer.marks();
			assert_eq!(marks.get("anna"), 2, "one open, one push");
			pool
				.snapshot_with(
					"progra",
					&sealer.envelope(get_secs()).unwrap(),
					&Budget::default(),
					Applied::default().with_marks(marks),
				)
				.unwrap();
		}

		// The restore: no savefile, no redb — the head and `high.json` stand.
		let conf: &'static Conf =
			Box::leak(Box::new(Conf::resolve_from("progra", |name| match name {
				"DB_PATH" => Some(dir.join("progra.db.json").display().to_string()),
				"POOL_DATASET" => Some("progra".into()),
				_ => None,
			})));
		let mut restored = boot(conf);

		// One new fact, sealed under the same high-water: accepted, not a rewind.
		restored.create_or_match("anna", "second", None).unwrap();
		let spine = restored.spine().unwrap();
		let mut sealer = Sealer::new(spine.clone());
		let marks = sealer.marks();
		pool
			.snapshot_with(
				"progra",
				&sealer.envelope(get_secs()).unwrap(),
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
