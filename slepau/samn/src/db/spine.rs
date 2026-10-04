//! **samn's spine** — the antenna's fact log, and only the antenna's
//! (`docs/family_services.md`, "samn — the antenna keeps its pen").
//!
//! ## The antenna keeps its pen
//!
//! The record's row says `facts = "writer"`, `blobs = "writer"`,
//! `write = "<the antenna's box>"`: the log never leaves the box that owns
//! the radio. The vocabulary still folds — LWW by `(counter, author)` per
//! node id, [`Op::ScheduleSet`] a whole-text register — because that is
//! what lets a writer change replay one history ([`fold_samn`]). A box the
//! record does not name holds facts and serves none of them; that half is
//! `super::union`.
//!
//! ## Materialize, and what is not in one transaction
//!
//! The rows are `addresses` and `node_ui_data`, and the schedule is a
//! config row whose *view* is `schedule.txt`. The fold writes the two maps
//! in the same durable transaction as the facts that moved them; the file
//! is restated with its own fsynced tmp-then-rename
//! ([`super::schedule`]), because a file cannot join a redb transaction. A
//! crash between the two leaves the file stale, which is the direction
//! [`boot`] repairs — it restates the file from the fold.
//!
//! ## First boot is empty
//!
//! The old JSON blob and its savefile ladder are deleted: nothing is
//! imported, and nodes appear when they check in — samn's own "stateless by
//! design" readme. Runtime fields (radio times, queues, the limb cache)
//! are never persisted and stay the radio loop's to rebuild, exactly as
//! they were.

use std::{
	collections::{BTreeSet, HashMap},
	path::{Path, PathBuf},
	sync::Arc,
};

use bimap::BiMap;
use common::{
	conf::Conf,
	federation::Doc,
	proquint::Proquint,
	spine::{Fact, FactKey, Fold, Schema, config_get_txn, config_put_txn, json},
};
use redb::{ReadTransaction, ReadableTableMetadata, TableDefinition, WriteTransaction};
use samn_common::node::{NodeAddress, NodeId};
use serde::{Deserialize, Serialize};

use super::{DB, NodeUiData, schedule::schedule_file};

/// samn's spine: the generic core carrying [`SamnSchema`].
pub type Spine = common::spine::Spine<SamnSchema>;

/// The service name the record's `[datasets.samn]` row is keyed by.
const SERVICE: &str = "samn";

/// `node id → the address the writer issued` — the writer's word, never
/// re-derived by the fold.
const ADDRESSES: TableDefinition<u32, u16> = TableDefinition::new("addresses");
/// `node id → the name a person gave it` (JSON [`NodeUiData`]).
const NODE_UI: TableDefinition<u32, &[u8]> = TableDefinition::new("node_ui_data");
/// The schedule's whole text, one config row; `schedule.txt` is its view.
const K_SCHEDULE: &str = "schedule_raw";

/// Which radio an address was issued on: [`Radio::Nrf24`] is the side above
/// `HQADDRESS`, [`Radio::Cc1101`] the side below. Carried because the fact
/// is the writer's word — a replica never re-derives an address, so it
/// never re-derives the side either.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Radio {
	Nrf24,
	Cc1101,
}

/// **samn's fact vocabulary** (`docs/family_services.md`, samn): a node's
/// name, an address the writer issued, the schedule's whole text. Readings
/// stay sonnerie records and never become facts.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
	/// The name a person gave node `id` — a register per id.
	NodeNamed { id: NodeId, name: String },
	/// The writer handed node `id` address `address` on `radio`.
	AddressIssued {
		id: NodeId,
		address: NodeAddress,
		radio: Radio,
	},
	/// The schedule, whole: the file is this register's view.
	ScheduleSet { raw: String },
}

/// **One fact's counter, beside its body**, as auth's, zarci's and tavla's
/// `Stamped` are. The merge orders by `(counter, author, op_id)` — the
/// doc's `(counter, author)` with the fact's own id as the final tie-break,
/// so two boxes can never disagree about one set of facts.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Stamped {
	/// The author's ordinal for this fact — its own box's run, never a wall
	/// clock and never an arrival order.
	pub counter: u64,
	#[serde(flatten)]
	pub op: Op,
}

impl Stamped {
	pub fn new(counter: u64, op: Op) -> Self { Self { counter, op } }
}

/// Everything the log folds to: the addresses, the names, the schedule's
/// whole text. This is also the spine's `Data` — the savefile-shaped state
/// a checkpoint writes and a restore imports — because it *is* the blob the
/// old build kept, with the schedule's register beside it.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Folded {
	/// Id <> Address, as the old blob held it.
	pub addresses: BiMap<NodeId, NodeAddress>,
	pub node_ui_data: HashMap<NodeId, NodeUiData>,
	pub schedule_raw: String,
}

impl Folded {
	pub fn is_empty(&self) -> bool {
		self.addresses.is_empty()
			&& self.node_ui_data.is_empty()
			&& self.schedule_raw.is_empty()
	}
}

/// The row-level half of one commit. **Put-only**: no samn fact ever
/// removes a row — an address and a name are registers, and the schedule is
/// one more — so the batch a writer flip writes is the batch a first
/// adoption would.
#[derive(Default)]
pub struct Rows {
	pub addresses_put: Vec<(NodeId, NodeAddress)>,
	pub ui_put: Vec<(NodeId, NodeUiData)>,
	/// `Some` when this batch restates the schedule's config row.
	pub schedule: Option<String>,
}

impl Rows {
	fn is_empty(&self) -> bool {
		self.addresses_put.is_empty() && self.ui_put.is_empty() && self.schedule.is_none()
	}
}

/// samn's [`Schema`]: the two state tables, the schedule's register, and
/// the [`Folded`] state itself as `Data`.
pub struct SamnSchema;

impl Schema for SamnSchema {
	const SERVICE: &'static str = SERVICE;
	type Data = Folded;
	type Op = Stamped;
	type Rows = Rows;

	fn rows_empty(rows: &Rows) -> bool { rows.is_empty() }

	fn apply_rows(txn: &WriteTransaction, rows: &Rows) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut addresses = txn.open_table(ADDRESSES).map_err(|e| err(&e))?;
		for (id, address) in &rows.addresses_put {
			addresses.insert(*id, *address).map_err(|e| err(&e))?;
		}
		let mut ui = txn.open_table(NODE_UI).map_err(|e| err(&e))?;
		for (id, data) in &rows.ui_put {
			ui.insert(*id, json(data)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		if let Some(raw) = &rows.schedule {
			config_put_txn(txn, K_SCHEDULE, raw)?;
		}
		Ok(())
	}

	/// The one-time import: the two tables and the schedule's register,
	/// counts verified before returning. A count that doesn't match aborts
	/// the whole transaction — no marker, nothing half-adopted.
	fn import(txn: &WriteTransaction, data: &Folded) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut addresses = txn.open_table(ADDRESSES).map_err(|e| err(&e))?;
		for (id, address) in &data.addresses {
			addresses.insert(*id, *address).map_err(|e| err(&e))?;
		}
		let mut ui = txn.open_table(NODE_UI).map_err(|e| err(&e))?;
		for (id, item) in &data.node_ui_data {
			ui.insert(*id, json(item)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let verify = [
			(
				"addresses",
				addresses.len().map_err(|e| err(&e))?,
				data.addresses.len(),
			),
			(
				"node_ui_data",
				ui.len().map_err(|e| err(&e))?,
				data.node_ui_data.len(),
			),
		];
		for (table, got, expected) in verify {
			if got != expected as u64 {
				return Err(format!(
					"The import lost rows: {table} holds {got}, the fold said {expected}."
				));
			}
		}
		config_put_txn(txn, K_SCHEDULE, &data.schedule_raw)?;
		Ok(())
	}

	/// Everything back out, savefile-shaped — one range scan per table, and
	/// the schedule's config row.
	fn export(txn: &ReadTransaction) -> Result<Folded, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut data = Folded::default();
		let addresses = txn.open_table(ADDRESSES).map_err(|e| err(&e))?;
		for row in addresses.range::<u32>(..).map_err(|e| err(&e))? {
			let (id, address) = row.map_err(|e| err(&e))?;
			data.addresses.insert(id.value(), address.value());
		}
		let ui = txn.open_table(NODE_UI).map_err(|e| err(&e))?;
		for row in ui.range::<u32>(..).map_err(|e| err(&e))? {
			let (id, value) = row.map_err(|e| err(&e))?;
			let item: NodeUiData =
				serde_json::from_slice(value.value()).map_err(|e| err(&e))?;
			data.node_ui_data.insert(id.value(), item);
		}
		data.schedule_raw = config_get_txn(txn, K_SCHEDULE).unwrap_or_default();
		Ok(data)
	}

	fn tables() -> &'static [&'static str] { &["addresses", "node_ui_data"] }

	fn table_len(txn: &ReadTransaction, name: &str) -> Result<u64, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		match name {
			"addresses" => txn.open_table(ADDRESSES).map_err(|e| err(&e))?.len(),
			"node_ui_data" => txn.open_table(NODE_UI).map_err(|e| err(&e))?.len(),
			_ => return Err(format!("samn has no table named '{name}'")),
		}
		.map_err(|e| err(&e))
	}

	/// `cat <node>`: the address and the name a node's facts gave it, by
	/// its quint — the things a human asks a stopped antenna about.
	fn cat(txn: &ReadTransaction, id: &str) -> Result<Option<serde_json::Value>, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let Ok(quint) = Proquint::<NodeId>::from_quint(id) else {
			return Ok(None);
		};
		let node = quint.inner();
		let address = {
			let table = txn.open_table(ADDRESSES).map_err(|e| err(&e))?;
			table.get(node).map_err(|e| err(&e))?.map(|row| row.value())
		};
		let name = {
			let table = txn.open_table(NODE_UI).map_err(|e| err(&e))?;
			table
				.get(node)
				.map_err(|e| err(&e))?
				.map(|row| -> Result<String, String> {
					serde_json::from_slice::<NodeUiData>(row.value())
						.map(|ui| ui.name)
						.map_err(|e| err(&e))
				})
				.transpose()?
		};
		if address.is_none() && name.is_none() {
			return Ok(None);
		}
		Ok(Some(serde_json::json!({
			"node": quint.to_quint(),
			"address": address,
			"name": name,
		})))
	}
}

impl Fold for SamnSchema {
	/// The fact's stable name under its author: its canonical bytes hashed,
	/// auth's and zarci's spelling. `(author, op_id)` is the whole identity,
	/// so a re-delivery appends nothing.
	fn op_id(op: &Stamped) -> String {
		blake3::hash(&serde_json::to_vec(op).expect("a samn op is JSON"))
			.to_hex()
			.to_string()
	}

	fn fold(facts: &[Fact<Stamped>]) -> Folded { fold_samn(facts) }
}

/// One fact's place in the order two boxes fold in: its counter, its
/// author, and its id — the doc's `(counter, author)` with the id as the
/// final tie-break, as tavla's.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Order {
	counter: u64,
	author: String,
	op: String,
}

fn order(fact: &Fact<Stamped>) -> Order {
	Order {
		counter: fact.op.counter,
		author: fact.author.clone(),
		op: SamnSchema::op_id(&fact.op),
	}
}

/// **The fold itself**: a set of facts to the state they leave.
///
/// A fact is its `(author, op_id)`, so the fold's contract is the set — the
/// spine hands it deduped and sorted, a caller may hand it a torn cargo.
/// Each node id's name and address are separate last-writer-wins registers;
/// [`Op::ScheduleSet`] is one whole-text register. Runtime state is not
/// here: it is rebuilt by the radio loop, never replayed from a fact.
pub fn fold_samn(facts: &[Fact<Stamped>]) -> Folded {
	let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
	let mut unique: Vec<&Fact<Stamped>> = Vec::new();
	for fact in facts {
		let id = SamnSchema::op_id(&fact.op);
		if seen.insert((fact.author.clone(), id)) {
			unique.push(fact);
		}
	}
	unique.sort_by_cached_key(|fact| order(fact));

	let mut folded = Folded::default();
	for fact in unique {
		match &fact.op.op {
			Op::NodeNamed { id, name } => {
				folded
					.node_ui_data
					.insert(*id, NodeUiData { name: name.clone() });
			},
			Op::AddressIssued { id, address, .. } => {
				folded.addresses.insert(*id, *address);
			},
			Op::ScheduleSet { raw } => folded.schedule_raw = raw.clone(),
		}
	}
	folded
}

/// [`Spine::union_facts_with`]'s rows half: every row the fold holds, whole.
/// The tables are the fold's cache, not a second truth, so a repair pass and
/// a first adoption write the very same batch.
fn rows_for(
	_txn: &WriteTransaction,
	_fresh: &[Fact<Stamped>],
	data: &Folded,
) -> Result<Rows, String> {
	Ok(rows_from(data))
}

/// The whole fold as one put-batch — what [`rows_for`] hands the union, and
/// what a writer flip writes with no ops at all.
pub(crate) fn rows_from(data: &Folded) -> Rows {
	Rows {
		addresses_put: data.addresses.iter().map(|(id, a)| (*id, *a)).collect(),
		ui_put: data
			.node_ui_data
			.iter()
			.map(|(id, ui)| (*id, ui.clone()))
			.collect(),
		schedule: Some(data.schedule_raw.clone()),
	}
}

/// **The receiver's one call**: adopt the facts, fold them, and make the
/// rows say what the fold says — one durable transaction
/// ([`Spine::union_facts_with`]).
pub fn adopt_facts(
	spine: &Spine,
	facts: &[Fact<Stamped>],
) -> Result<(usize, Folded), String> {
	spine.union_facts_with(facts, rows_for)
}

/// The whole spine as savefile-shaped JSON — a stopped antenna's state. A
/// box's own `talebox spine` arm would read this; the CLI has none for samn
/// yet.
pub fn export_json(path: &Path) -> Result<serde_json::Value, String> {
	common::spine::export_json::<SamnSchema>(path)
}

/// Where the spine lives: [`common::home::spine`], i.e.
/// `<home>/samn.spine.redb` — flat in the box's home, where the box's live
/// truth sits beside every other service's and the backup story is one line.
pub fn path(conf: &Conf) -> PathBuf { conf.spine_path.clone() }

/// Installs this box's fact key, when it has one, and answers the name its
/// facts are authored under ([`Doc::node_name`] of the key that signs
/// them).
///
/// **A node key in reach that is unreadable is neither shape** — a keyless
/// test spine or a signing box — and is fatal, as chunk's, zarci's and
/// vreji's boots have it.
fn sign_facts(spine: &Spine) -> Option<String> {
	let path = common::home::file("node.k");
	match FactKey::load(&path) {
		Ok(key) => {
			let name = Doc::node_name(&key.public());
			spine.sign_facts_with(key);
			Some(name)
		},
		Err(pool::PoolError::NotFound(_)) => None,
		Err(e) => panic!("Couldn't load the node key at {path:?}: {e}"),
	}
}

/// Is this box the dataset's writer? The record names one; a box with no
/// record in force is the antenna by chapter 2 (a standalone samn, and the
/// tests). A `write` this box isn't in — a member or root dataset — folds
/// everywhere, so it answers yes too.
fn writer_here(name: Option<&str>) -> bool {
	let Some(name) = name else { return true };
	match common::node::Plane::current().and_then(|plane| plane.doc()) {
		Some(doc) => doc.owner_of(SERVICE).is_none_or(|owner| owner == name),
		None => true,
	}
}

/// samn's boot: the spine when it's the truth, an empty world when it
/// isn't — there is no savefile to import and no ladder to climb
/// (`docs/family_services.md`, samn; the clean-install rule).
pub fn boot(conf: &'static Conf) -> DB {
	let mut db = boot_at(&path(conf));
	db.restate_schedule(schedule_file());
	db
}

/// [`boot`] at a caller's path — the tests' shape. The schedule file is the
/// caller's to restate ([`DB::restate_schedule`]).
pub fn boot_at(path: &Path) -> DB {
	let spine = Spine::open(path)
		.unwrap_or_else(|e| panic!("Couldn't open samn's spine at {path:?}: {e}"));
	let name = sign_facts(&spine);
	let writer = writer_here(name.as_deref());
	if !spine.initialized() {
		spine
			.import(&Folded::default())
			.unwrap_or_else(|e| panic!("Couldn't initialize samn's spine at {path:?}: {e}"));
	}
	let spine = Arc::new(spine);
	let mut db = DB::default();
	db.attach(spine.clone(), writer, name.unwrap_or_default());
	let folded = spine
		.export()
		.unwrap_or_else(|e| panic!("Couldn't read samn's spine at {path:?} back: {e}"));
	if writer {
		if folded.is_empty() && !spine.facts().is_empty() {
			// A log no fold ever wrote here: a carrier the record has now made
			// the writer. One replay — the whole history this box holds — and
			// the rows and the schedule file follow it.
			db.become_writer()
				.unwrap_or_else(|e| panic!("Couldn't fold samn's held facts at {path:?}: {e}"));
		} else {
			db.adopt_folded(folded);
		}
	}
	// A carrier serves none of it: rows a past life left, or facts its log
	// now holds, are not a box's own state to answer with.
	db
}

#[cfg(test)]
mod tests {
	use samn_common::node::{NodeAddress, NodeId};

	use super::*;

	const RAW: &str = "at 9am for hizig_dujig set light on";

	fn fact(author: &str, counter: u64, id: NodeId, address: NodeAddress) -> Fact<Stamped> {
		Fact::new(
			author,
			Stamped::new(counter, Op::AddressIssued {
				id,
				address,
				radio: Radio::Nrf24,
			}),
		)
	}

	/// **The fold is a function of the set, not the delivery.** The same
	/// facts reach the fold in opposite orders and leave one state; a later
	/// fact about one id beats an earlier one, whatever the author.
	#[test]
	fn the_fold_is_a_function_of_the_set_not_the_delivery() {
		let mut facts = vec![
			Fact::new(
				"ridif",
				Stamped::new(1, Op::NodeNamed {
					id: 16,
					name: "Kitchen".into(),
				}),
			),
			fact("ridif", 1, 16, 0x9798),
			Fact::new(
				"ridif",
				Stamped::new(2, Op::ScheduleSet { raw: RAW.into() }),
			),
			// The same register, later and by another author: the greater
			// counter wins, deterministically.
			Fact::new(
				"wenka",
				Stamped::new(9, Op::NodeNamed {
					id: 16,
					name: "Pantry".into(),
				}),
			),
		];
		let mut reversed = facts.clone();
		reversed.reverse();
		facts.extend(reversed);

		let folded = fold_samn(&facts);
		assert_eq!(folded.addresses.get_by_left(&16), Some(&0x9798));
		assert_eq!(folded.node_ui_data.get(&16).unwrap().name, "Pantry");
		assert_eq!(folded.schedule_raw, RAW);
		assert!(Folded::default().is_empty(), "an empty fold says so");
	}

	/// **First boot is empty and the rows carry the state.** A writer's own
	/// words land in the spine and the tables; the second boot reads them
	/// back without replaying anything.
	#[test]
	fn first_boot_is_empty_and_the_rows_carry_the_state() {
		let dir = common::test_env::TmpDir::new("samn_spine", "boot");
		let path = dir.join("samn.spine.redb");

		let mut db = boot_at(&path);
		// The shell's key must not decide this test: the fixture's fixed key
		// goes in over whatever boot found.
		db.spine()
			.unwrap()
			.sign_facts_with(FactKey::from_bytes([7; 32]));
		assert!(db.addresses.is_empty(), "first boot is empty");
		assert!(db.node_ui_data.is_empty());
		assert_eq!(db.schedule_raw, "");
		assert!(db.is_writer(), "a box with no record is the antenna");

		db.issue_address(16, true);
		db.set_ui_data(16, NodeUiData {
			name: "Kitchen".into(),
		});
		db.set_schedule(RAW.into());
		// The writer's own words journal too, not just their rows: they are
		// what a writer flip replays.
		let ops = db.spine().unwrap().oplog_since(0, usize::MAX);
		assert_eq!(ops.len(), 3, "one fact per word");
		assert!(
			ops.iter().all(|entry| entry.proof.is_some()),
			"and every one carries the box's proof"
		);
		drop(db);

		let db = boot_at(&path);
		assert_eq!(
			db.addresses.get_by_left(&16),
			Some(&(crate::db::HQADDRESS + 1))
		);
		assert_eq!(db.node_ui_data.get(&16).unwrap().name, "Kitchen");
		assert_eq!(db.schedule_raw, RAW);
	}
}
