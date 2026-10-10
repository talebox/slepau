//! lanli's spine: redb is the truth on disk behind the existing [`DB`]
//! API — lanli's [`Schema`] over the generic core, as chunk's, auth's,
//! progra's and zarci's are.
//!
//! **The registers are the rows.** Four keyed tables — facts by content
//! hash, judgments by input hash, told by the row's own id, profile by
//! note id — and one `local` table holding the three
//! tables that are the box's own and never a fact: the re-judgment memory
//! (`judged`), the byte lease's answers, and the vector offset maps. The
//! offsets ride because they address files on this box's disk; the fact
//! lane never sees them.
//!
//! **Every write is durable, and a door's write is one transaction.**
//! A told write commits its row and its fact together ([`Spine::try_commit`]);
//! the sweep commits the rows it derived and the `FactSet` facts they are
//! the cache of ([`Spine::commit`], the swallowing door — a sweep
//! re-derives, so a transient disk error must not go deaf).
//!
//! **Boot.** [`boot`] connects to the box that holds the store (kurji,
//! `docs/lanli_plan.md` §5.1) and loads the state through the door; a box
//! whose store is unreachable serves and answers empty, it does not crash.
//! [`boot_at`] is the other side of the same boot — **kurji's own** — and
//! opens **a store of its own**, `<home>/library.spine.redb`, fresh. **No
//! store is migrated**: lanli's old `<home>/lanli.spine.redb` is nobody's
//! input — no fallback, no import, no backfill — and an empty store refills
//! itself, because everything in it is derived except what people said
//! (`told`, profiles). A spine that holds no world ([`Spine::has_world`])
//! is a fresh one, imported empty in one transaction. The old format-7
//! savefile is never read either: the plan's cut deleted it, and a stray
//! `lanli.db.json` is nobody's input now.
//!
//! **The handle.** [`Spine`] is one shape over two places the store can be:
//! `Local`, the store in this very process — kurji's own view of it, and
//! what every `cfg(test)` lane builds — and `Remote`, the door
//! (`db::door`), held by the box that owns it. Every method below keeps the
//! name the rest of the crate already called, so the call sites never
//! learned which handle they had.
//!
//! **The facts face** (`docs/replication.md`, "Facts and union"): [`adopt_facts`] lands
//! a cargo, folds the whole log and writes the row diff in **one**
//! transaction ([`Spine::union_facts_with`]), then `DB::rebase_from` hands
//! back the state the rows now say. The fold itself is `db::fold`.

use std::{
	collections::{BTreeMap, BTreeSet},
	path::{Path, PathBuf},
	sync::Arc,
};

use common::{
	conf::Conf,
	spine::{
		Fact, Schema,
		boot::{open_signed, sign_facts},
		json,
	},
	utils::err_string as err,
};
use log::info;
use redb::{
	ReadTransaction, ReadableTable, ReadableTableMetadata, TableDefinition,
	WriteTransaction,
};
use serde::{Deserialize, Serialize};

use super::{
	B3, DB, DBData, Facts, Judged, Judgment, Lease, LocalMoved, Told, VecIndex, door,
};

/// Where the store is: in this process ([`boot_at`], and every test), or
/// behind the door another process answers ([`boot`]).
pub(crate) enum Handle {
	/// The store in this very process — kurji's own view of it, and what
	/// every `cfg(test)` lane builds.
	Local(Arc<common::spine::Spine<LanliSchema>>),
	/// The door: the same store, held by the box that owns it (kurji).
	Remote(door::Door),
}

/// **lanli's spine, wherever the process holding it runs.** The name that
/// used to be the generic core itself is now the handle over local-or-remote:
/// the crate's call sites ask this for the same methods they always did, and
/// only [`Spine::direct`] — what a facts face needs — cares which it is.
pub struct Spine {
	handle: Handle,
}

/// Where the store is, never the store: a [`DB`] is printed in tests and
/// logs, and the whole log is not worth printing with it.
impl std::fmt::Debug for Spine {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str(match &self.handle {
			Handle::Local(_) => "Spine::Local",
			Handle::Remote(_) => "Spine::Remote",
		})
	}
}

/// `b3 hex → Facts` — the deterministic tier's rows.
const FACTS: TableDefinition<&str, &[u8]> = TableDefinition::new("facts");
/// `input hash hex → Judgment` — the model-output cache.
const JUDGMENTS: TableDefinition<&str, &[u8]> = TableDefinition::new("judgments");
/// `told id → Told` — what people said, tombstones excluded.
const TOLD: TableDefinition<&str, &[u8]> = TableDefinition::new("told");
/// `note id → ProfileNote`.
const PROFILE: TableDefinition<&str, &[u8]> = TableDefinition::new("profile");
/// The box-local tables, whole under three keys: `judged`, `leases`,
/// `vectors`. Never facts, and never touched by an adoption's row diff.
const LOCAL: TableDefinition<&str, &[u8]> = TableDefinition::new("local");

/// **Where lanli's own spine lived** — [`common::home::spine`], i.e.
/// `<home>/lanli.spine.redb`, flat in the box's home. The librarian's live
/// store is kurji's `<home>/library.spine.redb` now
/// (`docs/lanli_plan.md` §5.1), and nothing reads this one: it is left in
/// place, untouched, until stage 3 retires the service. What still asks is
/// the break-glass CLI (`talebox spine lanli export`), which reads a file
/// rather than a service.
pub fn path(conf: &Conf) -> PathBuf { conf.spine_path.clone() }

/// The registers a cargo's fresh facts name, deduped — the only rows a
/// fold is allowed to move. An op absent from this set leaves its row
/// exactly as it stands.
#[derive(Default)]
struct Touched {
	facts: BTreeSet<String>,
	judgments: BTreeSet<String>,
	told: BTreeSet<String>,
	profile: BTreeSet<String>,
}

/// The registers a cargo's fresh facts name, deduped — the only rows a
/// fold is allowed to move. An op absent from this set leaves its row
/// exactly as it stands.
fn touched(fresh: &[Fact<Stamped>]) -> Touched {
	let mut out = Touched::default();
	for fact in fresh {
		match &fact.op.op {
			Op::FactSet { b3, .. } => out.facts.insert(b3.hex().to_string()),
			Op::JudgmentCached { key, .. } => out.judgments.insert(key.hex().to_string()),
			Op::ToldSet { told } => out.told.insert(told.id.clone()),
			Op::ToldUnset { id } => out.told.insert(id.clone()),
			Op::ProfileSet { key, .. } | Op::ProfileUnset { key } => {
				out.profile.insert(key.clone())
			},
		};
	}
	out
}

/// The three box-local tables, whole — what `local` holds and what
/// [`DB::persist_local`] writes in one row each, and only where the row
/// has moved since the last write (`db::LocalMoved`).
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Local {
	pub judged: Option<BTreeMap<String, Judged>>,
	pub leases: Option<BTreeMap<B3, Lease>>,
	pub vectors: Option<BTreeMap<String, VecIndex>>,
}

/// The row-level half of one commit. Deletes apply before puts, per
/// table; `local` is a wholesale rewrite when present, and an adoption
/// leaves it `None` so no fact can ever touch a box-local row.
///
/// **`Serialize`/`Deserialize` because the door carries it**: a commit made
/// on a box that does not hold the store rides the wire in exactly this
/// shape (`db::door`, `POST /librarian/rows`), and the box that takes it
/// applies it to its own memory ([`DB::absorb_rows`]) as well as to the
/// store. `serde(default)` so a door's body may name the rows it has and
/// leave the rest out.
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Rows {
	pub facts_put: Vec<(B3, Facts)>,
	pub facts_del: Vec<B3>,
	pub judgments_put: Vec<(B3, Judgment)>,
	pub judgments_del: Vec<B3>,
	pub told_put: Vec<Told>,
	pub told_del: Vec<String>,
	pub profile_put: Vec<(String, crate::profile::ProfileNote)>,
	pub profile_del: Vec<String>,
	pub local: Option<Local>,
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
			facts_put,
			facts_del,
			judgments_put,
			judgments_del,
			told_put,
			told_del,
			profile_put,
			profile_del,
			local,
		} = self;
		facts_put.is_empty()
			&& facts_del.is_empty()
			&& judgments_put.is_empty()
			&& judgments_del.is_empty()
			&& told_put.is_empty()
			&& told_del.is_empty()
			&& profile_put.is_empty()
			&& profile_del.is_empty()
			&& local.is_none()
	}
}

/// The op body — lanli's fact vocabulary (`docs/family_services.md`,
/// lanli). Each variant is one register move; the merge rule lives in
/// `db::fold`, and [`Stamped`] carries the counter that orders it.
// The wire's own ops: every register move here is built and matched by
// name, so boxing the big variant would rewrite the constructors.
#[allow(
	clippy::large_enum_variant,
	reason = "the wire's own ops, built and matched by name everywhere — boxing a variant respells the constructors"
)]
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
	/// The deterministic tier's row for one content — the sweep's own
	/// derivation, committed under the `lanli` service author.
	FactSet { b3: B3, facts: Facts },
	/// One model-output cache row, keyed by the input's hash.
	JudgmentCached { key: B3, judgment: Judgment },
	/// One thing a person said (`crate::told`).
	ToldSet { told: Told },
	/// The author's `DELETE /told/{id}` — a tombstone, not an absence.
	ToldUnset { id: String },
	/// A person's word about themselves (`crate::profile`).
	ProfileSet {
		key: String,
		note: crate::profile::ProfileNote,
	},
	/// The author's `DELETE /profile/{id}` — [`ToldUnset`]'s twin.
	///
	/// **Not in the plan's five-line vocabulary, and it has to be here**:
	/// `untell_profile` is a real door that deletes a real row, and the
	/// plan's own merge rule is that a register only leaves by a
	/// tombstone. Report/wave note, not a liberty.
	ProfileUnset { key: String },
}

/// **One fact's counter, beside its body**, as auth's and progra's
/// `Stamped` are. The fold orders writers by `(counter, author, op_id)`,
/// and the counter is the author's own ordinal — never a wall clock and
/// never an arrival order. A box derives its next counter from every fact
/// of that author its log already holds ([`common::spine::Spine::next_counter`]),
/// so a write made after seeing a peer's fact sorts after it.
///
/// **The body is flattened**, so an entry keeps the top-level spelling
/// (`op` is the tag, the body sits beside it).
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

impl Spine {
	/// **The local handle**: the store in this very process. This is what
	/// every unit test builds ([`Spine::open`]) and what [`boot_at`] hands
	/// kurji, whose own view of the store this is.
	pub fn open(path: &Path) -> Result<Self, String> {
		Ok(Self::local(common::spine::Spine::open(path)?))
	}

	/// **The remote handle**: the same store, held by the box that owns it.
	/// Nothing is opened here — the door is built, and the first call says
	/// whether it answers.
	pub fn connect(base: &str) -> Result<Self, String> {
		Ok(Self {
			handle: Handle::Remote(door::Door::connect(base)?),
		})
	}

	fn local(spine: common::spine::Spine<LanliSchema>) -> Self {
		Self {
			handle: Handle::Local(Arc::new(spine)),
		}
	}

	/// **The real spine, when it is here.** The facts face needs the log
	/// itself — a client handle cannot answer `FactsFace::spine()` — so this
	/// is `Some` only on a `Local` handle and `None` behind the door.
	pub fn direct(&self) -> Option<Arc<common::spine::Spine<LanliSchema>>> {
		match &self.handle {
			Handle::Local(spine) => Some(spine.clone()),
			Handle::Remote(_) => None,
		}
	}

	/// The door, when this handle is one — how the sweep notices the store
	/// moved (`crate::sweep`) and how `DB::absorb_facts` reaches the union
	/// verb. `None` on `Local`, where both happen in-process.
	pub fn remote(&self) -> Option<&door::Door> {
		match &self.handle {
			Handle::Local(_) => None,
			Handle::Remote(door) => Some(door),
		}
	}

	/// Whether the store holds a world. A door handle cannot tell — the
	/// question is the store's own — and nothing asks it of one: the
	/// remote boot's answer is the state the door returns.
	pub fn has_world(&self) -> bool {
		match &self.handle {
			Handle::Local(spine) => spine.has_world(),
			Handle::Remote(_) => true,
		}
	}

	/// The one-time import. Local only: a box that does not hold the store
	/// has no transaction to write the first world into.
	pub fn import(&self, data: &DBData) -> Result<(), String> {
		match &self.handle {
			Handle::Local(spine) => spine.import(data),
			Handle::Remote(_) => Err("The store is kurji's now: lanli imports nothing, it loads what the door answers.".into()),
		}
	}

	pub fn export(&self) -> Result<DBData, String> {
		match &self.handle {
			Handle::Local(spine) => spine.export(),
			Handle::Remote(door) => door.state(),
		}
	}

	pub fn commit(
		&self,
		rows: Rows,
		ops: Vec<Stamped>,
		actor: &str,
		durable: bool,
	) -> Vec<u64> {
		match &self.handle {
			Handle::Local(spine) => spine.commit(rows, ops, actor, durable),
			Handle::Remote(door) => door
				.rows(&rows, &ops, actor)
				.map(|_| Vec::new())
				.unwrap_or_else(|why| {
					log::error!("The door wouldn't take a commit: {why}");
					Vec::new()
				}),
		}
	}

	pub fn try_commit(
		&self,
		rows: Rows,
		ops: Vec<Stamped>,
		actor: &str,
		durable: bool,
	) -> Result<Vec<u64>, String> {
		match &self.handle {
			Handle::Local(spine) => spine.try_commit(rows, ops, actor, durable),
			Handle::Remote(door) => door.rows(&rows, &ops, actor).map(|_| Vec::new()),
		}
	}

	/// **The counter is minted where the log is.** On a `Local` handle this
	/// numbers the batch from the store's own op-log, exactly as it always
	/// did; on the door handle it stamps nothing — the door numbers the ops
	/// it receives, which is the whole reason a write goes through it. The
	/// zero is a placeholder the door never reads.
	pub fn stamp<O>(
		&self,
		actor: &str,
		ops: Vec<O>,
		with: impl FnMut(u64, O) -> Stamped,
	) -> Vec<Stamped> {
		match &self.handle {
			Handle::Local(spine) => spine.stamp(actor, ops, with),
			Handle::Remote(_) => {
				let mut with = with;
				ops.into_iter().map(|op| with(0, op)).collect()
			},
		}
	}

	/// The author's next counter, which only the process holding the log can
	/// answer: a door handle numbers nothing (`stamp`), and a caller here
	/// would be asking the wrong process.
	pub fn next_counter(&self, author: &str) -> u64 {
		match &self.handle {
			Handle::Local(spine) => spine.next_counter(author),
			Handle::Remote(_) => 0,
		}
	}

	/// Where the op-log ends. The door answers it over HTTP, and a door that
	/// doesn't is a `0` the sweep's own ask (`crate::sweep`) never trusts —
	/// it asks [`Spine::remote`] directly and keeps the error.
	pub fn oplog_end(&self) -> u64 {
		match &self.handle {
			Handle::Local(spine) => spine.oplog_end(),
			Handle::Remote(door) => door.seq().unwrap_or_else(|why| {
				log::warn!("Couldn't ask the store where its log ends: {why}");
				0
			}),
		}
	}

	/// The union receiver's one call ([`adopt_facts`]). Local only: the fold
	/// and the row diff are one transaction over the store's own tables, and
	/// a handle that doesn't hold them goes through `db::door` instead
	/// (`DB::absorb_facts`).
	pub fn union_facts_with<F>(
		&self,
		facts: &[Fact<Stamped>],
		rows_for: F,
	) -> Result<(usize, DBData), String>
	where
		F: FnOnce(&WriteTransaction, &[Fact<Stamped>], &DBData) -> Result<Rows, String>,
	{
		match &self.handle {
			Handle::Local(spine) => spine.union_facts_with(facts, rows_for),
			Handle::Remote(_) => {
				Err("The store is kurji's: the union verb rides the door, not this fold.".into())
			},
		}
	}

	/// This box's log, as union names. The facts face moved with the store
	/// (`slepau/kurji/src/library.rs`), so nothing asks a door handle for
	/// these; an empty log is what a box that holds none has.
	pub fn held(&self) -> Vec<client::union::Held> {
		match &self.handle {
			Handle::Local(spine) => spine.held(),
			Handle::Remote(_) => Vec::new(),
		}
	}

	pub fn cargo(&self, want: &[client::union::Held]) -> Vec<Fact<Stamped>> {
		match &self.handle {
			Handle::Local(spine) => spine.cargo(want),
			Handle::Remote(_) => Vec::new(),
		}
	}

	pub fn has_fact(&self, author: &str, op: &str) -> bool {
		match &self.handle {
			Handle::Local(spine) => spine.has_fact(author, op),
			Handle::Remote(_) => false,
		}
	}

	pub fn facts(&self) -> Vec<Fact<Stamped>> {
		match &self.handle {
			Handle::Local(spine) => spine.facts(),
			Handle::Remote(_) => Vec::new(),
		}
	}
}

/// lanli's [`Schema`]: the four register tables plus `local`, the whole
/// [`DBData`] as the import/export shape, and the [`Stamped`] vocabulary.
pub struct LanliSchema;

impl Schema for LanliSchema {
	const SERVICE: &'static str = "lanli";
	type Data = DBData;
	type Op = Stamped;
	type Rows = Rows;

	fn rows_empty(rows: &Rows) -> bool { rows.is_empty() }

	fn apply_rows(txn: &WriteTransaction, rows: &Rows) -> Result<(), String> {
		let mut facts = txn.open_table(FACTS).map_err(|e| err(&e))?;
		for b3 in &rows.facts_del {
			facts.remove(b3.hex().as_ref()).map_err(|e| err(&e))?;
		}
		for (b3, row) in &rows.facts_put {
			facts
				.insert(b3.hex().as_ref(), json(row)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut judgments = txn.open_table(JUDGMENTS).map_err(|e| err(&e))?;
		for key in &rows.judgments_del {
			judgments.remove(key.hex().as_ref()).map_err(|e| err(&e))?;
		}
		for (key, judgment) in &rows.judgments_put {
			judgments
				.insert(key.hex().as_ref(), json(judgment)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut told = txn.open_table(TOLD).map_err(|e| err(&e))?;
		for id in &rows.told_del {
			told.remove(id.as_str()).map_err(|e| err(&e))?;
		}
		for row in &rows.told_put {
			told
				.insert(row.id.as_str(), json(row)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut profile = txn.open_table(PROFILE).map_err(|e| err(&e))?;
		for key in &rows.profile_del {
			profile.remove(key.as_str()).map_err(|e| err(&e))?;
		}
		for (key, note) in &rows.profile_put {
			profile
				.insert(key.as_str(), json(note)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		if let Some(local) = &rows.local {
			let mut table = txn.open_table(LOCAL).map_err(|e| err(&e))?;
			if let Some(judged) = &local.judged {
				table
					.insert("judged", json(judged)?.as_slice())
					.map_err(|e| err(&e))?;
			}
			if let Some(leases) = &local.leases {
				table
					.insert("leases", json(leases)?.as_slice())
					.map_err(|e| err(&e))?;
			}
			if let Some(vectors) = &local.vectors {
				table
					.insert("vectors", json(vectors)?.as_slice())
					.map_err(|e| err(&e))?;
			}
		}
		Ok(())
	}

	/// The one-time import: every table written from the shape, counts
	/// verified before returning. A count that doesn't match aborts the
	/// whole transaction — no world half-adopted.
	fn import(txn: &WriteTransaction, data: &DBData) -> Result<(), String> {
		let mut facts = txn.open_table(FACTS).map_err(|e| err(&e))?;
		for (b3, row) in &data.facts {
			facts
				.insert(b3.hex().as_ref(), json(row)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut judgments = txn.open_table(JUDGMENTS).map_err(|e| err(&e))?;
		for (key, judgment) in &data.judgments {
			judgments
				.insert(key.hex().as_ref(), json(judgment)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut told = txn.open_table(TOLD).map_err(|e| err(&e))?;
		for row in data.told.values() {
			told
				.insert(row.id.as_str(), json(row)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut profile = txn.open_table(PROFILE).map_err(|e| err(&e))?;
		for (key, note) in &data.profile {
			profile
				.insert(key.as_str(), json(note)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut local = txn.open_table(LOCAL).map_err(|e| err(&e))?;
		local
			.insert("judged", json(&data.judged)?.as_slice())
			.map_err(|e| err(&e))?;
		local
			.insert("leases", json(&data.leases)?.as_slice())
			.map_err(|e| err(&e))?;
		local
			.insert("vectors", json(&data.vectors)?.as_slice())
			.map_err(|e| err(&e))?;
		let verify = [
			("facts", facts.len().map_err(|e| err(&e))?, data.facts.len()),
			(
				"judgments",
				judgments.len().map_err(|e| err(&e))?,
				data.judgments.len(),
			),
			("told", told.len().map_err(|e| err(&e))?, data.told.len()),
			(
				"profile",
				profile.len().map_err(|e| err(&e))?,
				data.profile.len(),
			),
		];
		for (table, got, expected) in verify {
			if got != expected as u64 {
				return Err(format!(
					"The import lost rows: {table} holds {got}, the shape said {expected}."
				));
			}
		}
		Ok(())
	}

	/// Everything back out, savefile-shaped — one range scan per table,
	/// the box-local three under their own keys. Derived state (the index,
	/// dirs, groups, labels, clusters) never rides: [`DB::from`] rebuilds
	/// it exactly as a load always has.
	fn export(txn: &ReadTransaction) -> Result<DBData, String> {
		let mut data = DBData::default();
		let facts = txn.open_table(FACTS).map_err(|e| err(&e))?;
		for row in facts.range::<&str>(..).map_err(|e| err(&e))? {
			let (key, value) = row.map_err(|e| err(&e))?;
			data.facts.insert(
				B3::parse(key.value()).map_err(|e| err(&e))?,
				serde_json::from_slice(value.value()).map_err(|e| err(&e))?,
			);
		}
		let judgments = txn.open_table(JUDGMENTS).map_err(|e| err(&e))?;
		for row in judgments.range::<&str>(..).map_err(|e| err(&e))? {
			let (key, value) = row.map_err(|e| err(&e))?;
			data.judgments.insert(
				B3::parse(key.value()).map_err(|e| err(&e))?,
				serde_json::from_slice(value.value()).map_err(|e| err(&e))?,
			);
		}
		let told = txn.open_table(TOLD).map_err(|e| err(&e))?;
		for row in told.range::<&str>(..).map_err(|e| err(&e))? {
			let (_, value) = row.map_err(|e| err(&e))?;
			let row: Told = serde_json::from_slice(value.value()).map_err(|e| err(&e))?;
			data.told.insert(row.id.clone(), row);
		}
		let profile = txn.open_table(PROFILE).map_err(|e| err(&e))?;
		for row in profile.range::<&str>(..).map_err(|e| err(&e))? {
			let (key, value) = row.map_err(|e| err(&e))?;
			data.profile.insert(
				key.value().to_string(),
				serde_json::from_slice(value.value()).map_err(|e| err(&e))?,
			);
		}
		if let Ok(local) = txn.open_table(LOCAL) {
			for row in local.range::<&str>(..).map_err(|e| err(&e))? {
				let (key, value) = row.map_err(|e| err(&e))?;
				match key.value() {
					"judged" => {
						data.judged = serde_json::from_slice(value.value()).map_err(|e| err(&e))?
					},
					"leases" => {
						data.leases = serde_json::from_slice(value.value()).map_err(|e| err(&e))?
					},
					"vectors" => {
						data.vectors = serde_json::from_slice(value.value()).map_err(|e| err(&e))?
					},
					_ => {},
				}
			}
		}
		Ok(data)
	}

	fn tables() -> &'static [&'static str] {
		&["facts", "judgments", "told", "profile", "local"]
	}

	fn table_len(txn: &ReadTransaction, name: &str) -> Result<u64, String> {
		match name {
			"facts" => txn.open_table(FACTS).map_err(|e| err(&e))?.len(),
			"judgments" => txn.open_table(JUDGMENTS).map_err(|e| err(&e))?.len(),
			"told" => txn.open_table(TOLD).map_err(|e| err(&e))?.len(),
			"profile" => txn.open_table(PROFILE).map_err(|e| err(&e))?.len(),
			"local" => match txn.open_table(LOCAL) {
				Ok(table) => table.len(),
				Err(_) => return Ok(0),
			},
			_ => return Err(format!("lanli has no table named '{name}'")),
		}
		.map_err(|e| err(&e))
	}

	/// `cat <id>`: a content hash names its fact row, else its judgment; a
	/// told id or a profile note's id then get their turn — the things a
	/// human asks a stopped librarian about.
	fn cat(txn: &ReadTransaction, id: &str) -> Result<Option<serde_json::Value>, String> {
		if let Ok(b3) = B3::parse(id) {
			let hex = b3.hex();
			let facts = txn.open_table(FACTS).map_err(|e| err(&e))?;
			if let Some(row) = facts.get(hex.as_ref()).map_err(|e| err(&e))? {
				return serde_json::from_slice(row.value())
					.map(Some)
					.map_err(|e| err(&e));
			}
			let judgments = txn.open_table(JUDGMENTS).map_err(|e| err(&e))?;
			if let Some(row) = judgments.get(hex.as_ref()).map_err(|e| err(&e))? {
				return serde_json::from_slice(row.value())
					.map(Some)
					.map_err(|e| err(&e));
			}
		}
		let told = txn.open_table(TOLD).map_err(|e| err(&e))?;
		if let Some(row) = told.get(id).map_err(|e| err(&e))? {
			return serde_json::from_slice(row.value())
				.map(Some)
				.map_err(|e| err(&e));
		}
		let profile = txn.open_table(PROFILE).map_err(|e| err(&e))?;
		if let Some(row) = profile.get(id).map_err(|e| err(&e))? {
			return serde_json::from_slice(row.value())
				.map(Some)
				.map_err(|e| err(&e));
		}
		Ok(None)
	}
}

/// The whole spine as savefile-shaped JSON — a stopped box's state, for
/// whoever used to read `lanli.db.json`. Needs the box stopped: redb
/// holds its file exclusively.
pub fn export_json(path: &Path) -> Result<serde_json::Value, String> {
	common::spine::export_json::<LanliSchema>(path)
}

/// [`Spine::union_facts_with`]'s rows half: the row diff for exactly the
/// registers the fresh facts name.
///
/// **Only registers the log can speak for are touched, and only the ones
/// this cargo moved.** A row no fact names — a savefile import's, a row
/// whose fact a trim dropped — survives exactly as it stands (the
/// conservative rule). The box-local tables are never in the diff at all:
/// no fact may reach them, which is what "vectors are never facts" means
/// at this layer.
fn rows_for(
	txn: &WriteTransaction,
	fresh: &[Fact<Stamped>],
	data: &DBData,
) -> Result<Rows, String> {
	let want = touched(fresh);
	let mut rows = Rows::default();

	let facts = txn.open_table(FACTS).map_err(|e| err(&e))?;
	for hex in &want.facts {
		let key = B3::parse(hex).map_err(|e| err(&e))?;
		match data.facts.get(&key) {
			Some(row) => rows.facts_put.push((key, row.clone())),
			None if facts.get(hex.as_str()).map_err(|e| err(&e))?.is_some() => {
				rows.facts_del.push(key)
			},
			None => {},
		}
	}

	let judgments = txn.open_table(JUDGMENTS).map_err(|e| err(&e))?;
	for hex in &want.judgments {
		let key = B3::parse(hex).map_err(|e| err(&e))?;
		match data.judgments.get(&key) {
			Some(row) => rows.judgments_put.push((key, row.clone())),
			None if judgments.get(hex.as_str()).map_err(|e| err(&e))?.is_some() => {
				rows.judgments_del.push(key)
			},
			None => {},
		}
	}

	let told = txn.open_table(TOLD).map_err(|e| err(&e))?;
	for id in &want.told {
		match data.told.get(id) {
			Some(row) => rows.told_put.push(row.clone()),
			None if told.get(id.as_str()).map_err(|e| err(&e))?.is_some() => {
				rows.told_del.push(id.clone())
			},
			None => {},
		}
	}

	let profile = txn.open_table(PROFILE).map_err(|e| err(&e))?;
	for key in &want.profile {
		match data.profile.get(key) {
			Some(row) => rows.profile_put.push((key.clone(), row.clone())),
			None if profile.get(key.as_str()).map_err(|e| err(&e))?.is_some() => {
				rows.profile_del.push(key.clone())
			},
			None => {},
		}
	}
	Ok(rows)
}

/// **The union receiver's one call**: adopt the facts, fold them, and make
/// the rows say what the fold says — one durable transaction
/// ([`Spine::union_facts_with`]), so a crash cannot leave the rows behind
/// the log boot trusts. Answers how many facts were new and the state the
/// whole log now folds to.
pub fn adopt_facts(
	spine: &Spine,
	facts: &[Fact<Stamped>],
) -> Result<(usize, DBData), String> {
	spine.union_facts_with(facts, rows_for)
}

/// [`adopt_facts`]'s in-memory half, in one sentence: the state a union
/// receiver swaps in is the rows exactly as the store now holds them —
/// including a row no fact can speak for, which the fold alone does not
/// hold. The swap itself is `DB::rebase_from`, which reads the state off
/// whichever handle answered.
impl DB {
	/// The spine, once [`boot_at`] (or [`boot`], through the door) attached
	/// it — what the seal lane rides and what the facts face reads.
	pub fn spine(&self) -> Option<Arc<Spine>> { self.spine.clone() }

	/// **One durable write of rows plus the ops they are the cache of.**
	/// A no-op without a spine — the unit tests' DB, which is exactly what
	/// a savefile-era DB was.
	///
	/// `author` names the mover and mints the counters; the proof the
	/// spine attaches is the box's (`docs/replication.md`, "Idempotence"). The
	/// caller owes a rollback on `Err`: this is the door-acknowledged
	/// shape ([`Spine::try_commit`]).
	///
	/// **`pub` since the store moved** (`docs/lanli_plan.md` §5.1): the box
	/// that holds the spine (kurji) is the one a commit now passes through,
	/// from the librarian doors that used to be lanli's own — a caller in
	/// another crate, where this was `pub(crate)`.
	pub fn commit(&mut self, rows: Rows, ops: Vec<Op>, author: &str) -> Result<(), String> {
		let Some(spine) = &self.spine else {
			return Ok(());
		};
		let stamped = spine.stamp(author, ops, Stamped::new);
		spine.try_commit(rows, stamped, author, true)?;
		Ok(())
	}

	/// [`DB::commit`]'s swallowing twin for writes the box re-derives or
	/// has already answered for — a sweep's rows, a cache hit, the
	/// box-local tables. Memory stays consistent and the box keeps
	/// serving; the spine logs and counts the failure.
	pub fn commit_soon(&mut self, rows: Rows, ops: Vec<Op>, author: &str) {
		if self.spine.is_none() {
			return;
		}
		let _ = self.commit(rows, ops, author);
	}

	/// The box-local tables, whole, under the spine's three `local` keys —
	/// the re-judgment memory, the lease answers and the vector offsets.
	/// Never facts: no union adoption touches these rows, and no other box
	/// sees them.
	///
	/// **Only what moved is written.** The three are whole maps, and at a
	/// full corpus `vectors` alone is megabytes of JSON; cloning,
	/// serializing and committing them on every pass and every sweep that
	/// landed a fact was a write per cycle whether or not anything in them
	/// had moved, inside the write guard every door queues behind. The mark
	/// ([`LocalMoved`]) names the writers, and is cleared only where the
	/// commit landed, so a disk that says no keeps it and the next write
	/// carries the rows again.
	///
	/// Answers `false` only where a spine is here and the write did not
	/// land. Callers that ignore it get the swallowing behaviour the box
	/// always had; the one that does not is the compaction, which has just
	/// moved a file out from under the row and has to know whether the row
	/// followed (`crate::pass::compact_sidecar`).
	pub fn persist_local(&mut self) -> bool {
		if self.spine.is_none() || self.local_moved.clean() {
			return true;
		}
		let rows = Rows {
			local: Some(Local {
				judged: self.local_moved.judged.then(|| self.judged().clone()),
				leases: self.local_moved.leases.then(|| self.leases.clone()),
				vectors: self.local_moved.vectors.then(|| self.vectors.clone()),
			}),
			..Default::default()
		};
		let landed = self.commit(rows, Vec::new(), "lanli").is_ok();
		if landed {
			self.local_moved = LocalMoved::default();
			#[cfg(test)]
			{
				self.local_writes += 1;
			}
		}
		landed
	}
}

/// **lanli's boot: the door, and the state behind it**
/// (`docs/lanli_plan.md` §5.1). The store lives in the box that owns it
/// ([`boot_at`], kurji's own arm); this process opens nothing of its own and
/// loads what the door answers. A box whose store is unreachable serves —
/// its every commit a no-op and its every answer empty — exactly the way a
/// spineless DB always behaved, and never crashes on boot over a door that
/// is not up yet.
///
/// The old savefile was a pre-`family.md` spelling. Importing it would
/// carry its `told`, `answers` and `profile` forward, and the plan's cut
/// refuses that: those tables are people's, and the clean-install rule
/// says no installed box is worth keeping (`docs/family_services.md`,
/// lanli, "Materialize. Migrate."). Facts and judgments are re-derivable —
/// the sweep and the pass rebuild them from kurji — so the one
/// irrecoverable loss is named where it belongs.
pub fn boot(_conf: &'static Conf) -> DB {
	let Some(base) = crate::kurji_url() else {
		log::error!(
			"No KURJI_URL/KURJI_SOCKET, so the door to lanli's store is nowhere: \
			 the box serves with no spine."
		);
		return DB::default();
	};
	boot_from(&base)
}

/// [`boot`] with the door's address in hand rather than read off the box.
///
/// **Both a boot and a re-boot go through here** (`crate::sweep::refresh`,
/// `docs/lanli_plan.md` §5.1): in the one binary kurji and lanli wake in the
/// same pid, so lanli's boot regularly runs before kurji's listener is
/// bound — and a box whose first boot found nobody tries again on the
/// sweep's own beat. One rule for both, so a re-boot lands the state a boot
/// would have.
pub fn boot_from(base: &str) -> DB {
	let spine = match Spine::connect(base) {
		Ok(spine) => spine,
		Err(why) => {
			log::error!("Couldn't build the door to lanli's store at {base}: {why}");
			return DB::default();
		},
	};
	match load_result(spine) {
		Ok(db) => db,
		Err(why) => {
			log::error!(
				"The store at {base} wouldn't answer ({why}); the box serves with no \
				 spine."
			);
			DB::default()
		},
	}
}

/// **The store's own boot — kurji's arm**: open the spine at `path` (its
/// own `<home>/library.spine.redb`) and take it whole. A path that holds no
/// world is a fresh start — the empty world, imported in one transaction —
/// and **nothing is read from anywhere else**: lanli's old store is not an
/// input, and the format-7 savefile never was. What lives here is derived
/// and re-derivable except `told` and profiles, which is the loss the
/// rebuild takes (`docs/family_services.md`, lanli).
pub fn boot_at(path: &Path) -> DB {
	let (spine, _) = open_signed::<LanliSchema>(path);
	let spine = Spine::local(spine);
	if spine.has_world() {
		load(spine)
	} else {
		let mut db = DB::default();
		adopt(&mut db, spine);
		db
	}
}

/// Second boot onward: the spine is the truth, loaded whole into the same
/// in-memory shape a savefile load always built.
pub fn load(spine: Spine) -> DB {
	load_result(spine).unwrap_or_else(|e| panic!("Couldn't read the spine back: {e}"))
}

/// [`load`]'s answer handed back instead of panicking — the remote boot's
/// arm, where a door that refuses must leave a serving box rather than a
/// dead one.
fn load_result(spine: Spine) -> Result<DB, String> {
	let data = spine.export()?;
	info!(
		"The spine is the truth: {} fact row(s), {} judgment(s), op-log at seq {}.",
		data.facts.len(),
		data.judgments.len(),
		spine.oplog_end()
	);
	let mut db = DB::from(data);
	db.spine = Some(Arc::new(spine));
	Ok(db)
}

/// First boot: the empty world goes into the spine in one transaction,
/// counts verified before it commits, and the spine is the truth from
/// here on.
pub fn adopt(db: &mut DB, spine: Spine) {
	// A caller that builds a spine here rather than through [`boot_at`] — the
	// tests — gets the box key installed the same way, so the log's next
	// ops are signed.
	if let Some(real) = spine.direct() {
		sign_facts(&real);
	}
	let data = DBData::from(&*db);
	spine
		.import(&data)
		.unwrap_or_else(|e| panic!("Couldn't import the first world into the spine: {e}"));
	info!(
		"Started the spine ({} fact row(s), counts verified) — redb is the truth now.",
		data.facts.len()
	);
	db.spine = Some(Arc::new(spine));
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;
	use crate::db::{DirInfo, b3::b3};

	fn tmp(test: &str) -> TmpDir { TmpDir::new("lanli_spine", test) }

	/// **One row of any kind is a commit with something in it.**
	///
	/// `is_empty` restates the field list by name — as a destructuring
	/// pattern with no `..`, so a row kind nobody answers for stops the
	/// build. This is the behavior half, one field at a time, so a field
	/// wired to the wrong question fails here instead.
	#[test]
	fn one_row_of_any_kind_is_a_commit_to_write() {
		assert!(
			Rows::default().is_empty(),
			"nothing landed, nothing to write"
		);

		let one = |what: &str, set: &dyn Fn(&mut Rows)| {
			let mut rows = Rows::default();
			set(&mut rows);
			assert!(!rows.is_empty(), "{what} landed");
		};
		one("a fact", &|rows| {
			rows.facts_put.push((b3("aa"), Facts::default()))
		});
		one("a fact's removal", &|rows| rows.facts_del.push(b3("aa")));
		one("a judgment", &|rows| {
			rows.judgments_put.push((b3("aa"), Judgment::default()))
		});
		one("a judgment's removal", &|rows| {
			rows.judgments_del.push(b3("aa"))
		});
		one("a told row", &|rows| rows.told_put.push(Told::default()));
		one("a told row's removal", &|rows| {
			rows.told_del.push("tid".into())
		});
		one("a profile note", &|rows| {
			rows
				.profile_put
				.push(("anna".into(), crate::profile::ProfileNote::default()))
		});
		one("a profile note's removal", &|rows| {
			rows.profile_del.push("anna".into())
		});
		one("the box-local rows", &|rows| {
			rows.local = Some(Local::default())
		});
	}

	/// **The box-local rows are written when they moved, and only then.**
	/// The three maps are written whole — at a full corpus `vectors` alone
	/// is megabytes of JSON — and a pass wrote them on every cycle whether
	/// or not anything had moved, inside the write guard every door queues
	/// behind (`db::LocalMoved`). The meter and the boot together: an
	/// untouched cycle writes nothing, and a change to any one of the three
	/// survives it.
	#[test]
	fn a_box_local_write_hands_over_only_what_moved() {
		let dir = tmp("local_moved");
		let spine = Spine::open(&dir.join("lanli.spine.redb")).unwrap();
		spine.import(&DBData::default()).unwrap();
		let mut db = DB::from(DBData::default());
		db.spine = Some(Arc::new(spine));
		let content = b3("aa");

		// Nothing moved: nothing is cloned, serialized or committed
		db.persist_local();
		assert_eq!(db.local_writes(), 0, "an untouched cycle writes nothing");

		// …the re-judgment memory…
		db.judged_mut().insert("hosts/laptop".into(), Judged {
			key: "the key".into(),
			when: 7,
			..Default::default()
		});
		db.persist_local();
		assert_eq!(db.local_writes(), 1);
		// …the lease answers…
		db.remember_lease(content, Lease {
			max: 10,
			head: "the head".into(),
			..Default::default()
		});
		db.persist_local();
		assert_eq!(db.local_writes(), 2);
		// …and the vector offsets
		db.add_vector("m", 4, content, 0, Some(7)).unwrap();
		db.persist_local();
		assert_eq!(db.local_writes(), 3);
		db.persist_local();
		assert_eq!(db.local_writes(), 3, "nothing new moved");

		// And a boot reads all three back
		drop(db);
		let again = load(Spine::open(&dir.join("lanli.spine.redb")).unwrap());
		assert!(again.judged().contains_key("hosts/laptop"));
		assert_eq!(again.lease(&content, 10).unwrap().head, "the head");
		assert_eq!(again.vec_index("m").unwrap().offsets[&content], 0);
	}

	/// A second boot reads back everything the first one committed: the
	/// registers *and* the box-local three — the offsets, the leases and the
	/// re-judgment memory the savefile used to carry.
	#[test]
	fn a_boot_reads_back_everything_the_last_one_committed() {
		let dir = tmp("round_trip");
		let spine = Spine::open(&dir.join("lanli.spine.redb")).unwrap();
		spine.import(&DBData::default()).unwrap();
		let mut db = DB::from(DBData::default());
		db.spine = Some(Arc::new(spine));

		let content = b3("aa");
		db.absorb_sweep(
			BTreeMap::from([(content, Facts {
				kind: "text".into(),
				name: "notes.txt".into(),
				media: "id_a".into(),
				owners: ["anna".to_string()].into(),
				..Default::default()
			})]),
			BTreeMap::from([("hosts/laptop".to_string(), DirInfo::default())]),
		);
		db.tell("anna", &[content], "the lake", 7).unwrap();
		db.remember(b3("kk"), Judgment {
			output: serde_json::json!({ "caption": "a lake" }),
			..Default::default()
		});
		db.remember_lease(content, Lease {
			max: 10,
			head: "the head".into(),
			..Default::default()
		});
		db.add_vector("m", 4, content, 512, Some(7)).unwrap();
		db.judged_mut()
			.insert("hosts/laptop".into(), Judged::default());
		db.persist_local();
		drop(db);

		let again = load(Spine::open(&dir.join("lanli.spine.redb")).unwrap());
		assert_eq!(again.facts_len(), 1, "the fact row came back");
		assert_eq!(again.told_len(), 1, "and what a person said");
		assert_eq!(again.judgments_len(), 1, "and the model's answer");
		assert_eq!(again.lease(&content, 10).unwrap().head, "the head");
		assert_eq!(again.vec_index("m").unwrap().offsets[&content], 512);
		assert!(again.judged().contains_key("hosts/laptop"));
	}

	/// **An empty store refills itself** — the property stage 1 rests on
	/// (`docs/lanli_plan.md` §5.1): a record whose derived column is absent
	/// must be weighable again by the loop, because nothing is carried over
	/// and everything but a person's own words is derived.
	///
	/// [`boot_at`] on a path that holds no world starts an empty one; the
	/// next derivation lands the row in it, wearing the look the cache
	/// already holds. The facets half is
	/// `db::tests::regeneration_is_idempotent_savefile_or_not`, the caption
	/// refill's `pass::tests::the_look_captions_within_the_budget_and_never_twice`;
	/// this is the store's own half — the file a ported-over box starts
	/// from.
	#[test]
	fn an_empty_store_refills_itself() {
		use crate::look;

		let dir = tmp("fresh_store");
		let mut db = boot_at(&dir.join("library.spine.redb"));
		assert!(db.spine().is_some(), "a fresh store, opened");
		assert_eq!(db.facts_len(), 0, "nothing carried over: an empty world");

		// What the model answered once, in the cache…
		let id = b3("aa");
		db.remember(
			look::key_of("image", &id),
			look::judgment_of(
				"m",
				&look::Look {
					caption: "A paddle boat floats on a lake.".into(),
					..Default::default()
				},
				0,
				7,
			),
		);
		// …and the next sweep's derivation, landing the row wearing it.
		db.absorb_sweep(
			BTreeMap::from([(id, Facts {
				kind: "image".into(),
				name: "lake.jpg".into(),
				media: "id_a".into(),
				owners: ["anna".to_string()].into(),
				..Default::default()
			})]),
			BTreeMap::new(),
		);
		assert_eq!(db.facts_len(), 1, "the row is back");
		assert_eq!(
			db.about("anna", &id).unwrap()["caption"],
			"A paddle boat floats on a lake.",
			"and it is weighable again, in the model's own words"
		);
	}

	/// The import verifies its counts, and an empty cargo is a no-op — the
	/// fold's own idempotence, at the table layer.
	#[test]
	fn an_adoption_of_nothing_new_writes_nothing() {
		let dir = tmp("adopt_noop");
		let spine = Spine::open(&dir.join("lanli.spine.redb")).unwrap();
		spine.import(&DBData::default()).unwrap();
		let (landed, data) = adopt_facts(&spine, &[]).unwrap();
		assert_eq!(landed, 0);
		assert!(data.facts.is_empty());
		assert!(data.told.is_empty());
	}
}
