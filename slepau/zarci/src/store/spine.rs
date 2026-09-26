//! The spine (docs/persistence.md, migration step 2): redb is zarci's
//! truth on disk, behind the existing [`Store`] API — zarci's [`Schema`]
//! over the generic core ([`common::spine`], proven by media and auth).
//!
//! **Zarci is the pure event log the doc describes.** The `events` rows
//! are the truth and are never trimmed — the op-log is the delta
//! mechanism (pool seals, audit, undo) and trims behind checkpoints; the
//! rows don't. `stock` is a fold over the events ([`Store::take_stock`]),
//! rebuilt at boot and never serialized again — an old savefile that
//! carries a `stock` key still parses, the key is ignored.
//!
//! **Every commit is durable.** Sales are money: the ack means the event
//! is on disk, and a `kill -9` one millisecond later loses nothing —
//! which is the 2-hour window this migration closes.
//!
//! **Boot.** [`boot`] opens the spine beside the savefile. Initialized →
//! it is the truth and the savefile is ignored. Not yet → the recovery
//! ladder (savefile → pool head → empty) is read one last time and
//! imported in a single transaction; a crash mid-import leaves no marker
//! and the next boot simply imports again.
//!
//! **The facts face** (`docs/family_services.md`, zarci): on a fold-lane
//! dataset every member holds the whole log, and this is where a cargo of
//! facts lands — [`adopt_facts`] adopts, folds and writes the row diff in
//! **one** transaction ([`Spine::union_facts_with`]), then [`reload`] hands
//! back the state the rows now say. The fold itself is `store::fold`.

use std::{
	borrow::Borrow,
	collections::BTreeSet,
	path::{Path, PathBuf},
	sync::Arc,
};

use common::{
	conf::Conf,
	spine::{Fact, FactKey, Schema, config_get_txn, config_put_txn, json},
	utils::get_secs,
};
use log::info;
use pool::head::Marks;
use redb::{
	ReadTransaction, ReadableTable, ReadableTableMetadata, TableDefinition,
	WriteTransaction,
};
use serde::{Deserialize, Serialize};

use super::{
	Store,
	defs::{Event, Item, ItemId, ItemKey, Product},
};

/// zarci's spine: the generic core carrying [`ZarciSchema`].
pub type Spine = common::spine::Spine<ZarciSchema>;

/// `index → Event` (JSON) — the truth, in the order it happened. Append
/// only, never trimmed: the whole business is a fold over this table.
const EVENTS: TableDefinition<u64, &[u8]> = TableDefinition::new("events");
/// `item id → Product` (JSON) — how the UI groups and sells the items.
const PRODUCTS: TableDefinition<u32, &[u8]> = TableDefinition::new("products");
/// `(id << 32 | tag/serial-or-count) → Item` (JSON) — the scanned uniques.
const ITEMS: TableDefinition<u64, &[u8]> = TableDefinition::new("items");

/// When the store was first created — a config row, not a data row.
const K_CREATION_TIME: &str = "creation_time";

/// Where the spine lives: beside the savefile the box used to write —
/// `ZARCI_DB_PATH`'s folder, `zarci.spine.redb`.
pub fn path(conf: &Conf) -> PathBuf {
	Path::new(&conf.db_path)
		.parent()
		.unwrap_or_else(|| Path::new(""))
		.join("zarci.spine.redb")
}

/// One [`ItemKey`] as a fixed redb key: the item id in the high half,
/// the serial-or-count word (tag bit restored) in the low.
fn item_key_u64(key: &ItemKey) -> u64 {
	((key.id.inner() as u64) << 32)
		| ((key.sc.is_count() as u64) << 31)
		| key.sc.payload() as u64
}

/// The row-level half of one commit. Deletes apply before puts, per
/// table; events have no delete — truth rows are never trimmed.
#[derive(Default)]
pub struct Rows {
	pub events_put: Vec<(u64, Event)>,
	/// Event rows the fold no longer holds — canonical positions beyond the
	/// fold's length. The events table is the log's cache, rewritten whole;
	/// items are never touched (a row no fact can speak for survives).
	pub events_del: Vec<u64>,
	pub products_put: Vec<Product>,
	pub products_del: Vec<ItemId>,
	pub items_put: Vec<Item>,
	pub items_del: Vec<ItemKey>,
}

impl Rows {
	fn is_empty(&self) -> bool {
		self.events_put.is_empty()
			&& self.events_del.is_empty()
			&& self.products_put.is_empty()
			&& self.products_del.is_empty()
			&& self.items_put.is_empty()
			&& self.items_del.is_empty()
	}
}

/// The op body — one entry per mutation. Ops carry post-state records,
/// so [`Store::apply`] replays any sequence of these into the state the
/// writer had; a pool head — checkpoint + ops-since — folds back
/// mechanically. Stock never rides an op: it's a fold, rebuilt at boot.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
	/// One sale/inventory event appended at `index` — the money row. The
	/// index is **advisory**: the fold orders events by
	/// `(counter, author, op_id)`, never arrival, and rewrites the rows in
	/// that canonical order (docs/family_services.md, zarci).
	EventPush {
		index: u64,
		event: Event,
	},
	/// A product created or restated — carried whole.
	ProductSet {
		id: ItemId,
		product: Box<Product>,
	},
	ProductDel {
		id: ItemId,
	},
}

/// **One fact's counter, beside its body**, as auth's `Stamped` is for the
/// roster. The store's fold orders events by `(counter, author, op_id)`, and
/// the counter is the author's own: the ordinal of the fact in the sequence
/// *they* minted, never a wall clock and never an arrival order. A box
/// derives its next counter from every fact of that author its log already
/// holds ([`Spine::next_counter`]), so a write made after seeing a peer's
/// fact sorts after it, and two boxes that wrote concurrently tie — broken
/// by the author's name, then by the fact's own id.
///
/// **The body is flattened**, so an entry keeps the spelling it always had:
/// `op` is the tag and the body sits beside it. Every fact carries a counter;
/// a counter-less entry is refused, not read at zero (progra's and samn's own
/// rule).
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

/// Zarci's [`Schema`]: three state tables, the savefile-shaped [`Store`]
/// itself as `Data` (its derived `stock`/`shortfall` and its spine handle
/// are `#[serde(skip)]`), and the [`Stamped`] fact vocabulary above.
pub struct ZarciSchema;

impl Schema for ZarciSchema {
	const SERVICE: &'static str = "zarci";
	type Data = Store;
	type Op = Stamped;
	type Rows = Rows;

	fn rows_empty(rows: &Rows) -> bool { rows.is_empty() }

	fn apply_rows(txn: &WriteTransaction, rows: &Rows) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut events = txn.open_table(EVENTS).map_err(|e| err(&e))?;
		for index in &rows.events_del {
			events.remove(*index).map_err(|e| err(&e))?;
		}
		for (index, event) in &rows.events_put {
			events
				.insert(*index, json(event)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut products = txn.open_table(PRODUCTS).map_err(|e| err(&e))?;
		for id in &rows.products_del {
			products.remove(id.inner()).map_err(|e| err(&e))?;
		}
		for product in &rows.products_put {
			products
				.insert(product.item_id.inner(), json(product)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut items = txn.open_table(ITEMS).map_err(|e| err(&e))?;
		for key in &rows.items_del {
			items.remove(item_key_u64(key)).map_err(|e| err(&e))?;
		}
		for item in &rows.items_put {
			let key: &ItemKey = item.borrow();
			items
				.insert(item_key_u64(key), json(item)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		Ok(())
	}

	/// The one-time import: every state table written from the savefile's
	/// shape, counts verified before returning. A count that doesn't
	/// match aborts the whole transaction — no marker, nothing
	/// half-adopted, the savefile intact.
	fn import(txn: &WriteTransaction, data: &Store) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut events = txn.open_table(EVENTS).map_err(|e| err(&e))?;
		for (index, event) in data.events.iter().enumerate() {
			events
				.insert(index as u64, json(event)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut products = txn.open_table(PRODUCTS).map_err(|e| err(&e))?;
		for product in data.products.values() {
			products
				.insert(product.item_id.inner(), json(product)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let mut items = txn.open_table(ITEMS).map_err(|e| err(&e))?;
		for (key, item) in &data.items {
			items
				.insert(item_key_u64(key), json(item)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let verify = [
			(
				"events",
				events.len().map_err(|e| err(&e))?,
				data.events.len(),
			),
			(
				"products",
				products.len().map_err(|e| err(&e))?,
				data.products.len(),
			),
			("items", items.len().map_err(|e| err(&e))?, data.items.len()),
		];
		for (table, got, expected) in verify {
			if got != expected as u64 {
				return Err(format!(
					"The import lost rows: {table} holds {got}, the savefile said {expected}."
				));
			}
		}
		// When the store was born becomes a config row
		config_put_txn(txn, K_CREATION_TIME, &data.creation_time)?;
		Ok(())
	}

	/// Everything back out, savefile-shaped — one range scan per table.
	/// The events come back in index order; the stock is the *caller's*
	/// fold ([`load`]), never a stored row.
	fn export(txn: &ReadTransaction) -> Result<Store, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut data = Store {
			creation_time: config_get_txn(txn, K_CREATION_TIME).unwrap_or_else(get_secs),
			events: Default::default(),
			items: Default::default(),
			products: Default::default(),
			stock: Default::default(),
			shortfall: Default::default(),
			spine: None,
		};
		let events = txn.open_table(EVENTS).map_err(|e| err(&e))?;
		for row in events.range::<u64>(..).map_err(|e| err(&e))? {
			let (_, v) = row.map_err(|e| err(&e))?;
			data
				.events
				.push(serde_json::from_slice(v.value()).map_err(|e| err(&e))?);
		}
		let products = txn.open_table(PRODUCTS).map_err(|e| err(&e))?;
		for row in products.range::<u32>(..).map_err(|e| err(&e))? {
			let (_, v) = row.map_err(|e| err(&e))?;
			let product: Product = serde_json::from_slice(v.value()).map_err(|e| err(&e))?;
			data.products.insert(product.item_id, product);
		}
		let items = txn.open_table(ITEMS).map_err(|e| err(&e))?;
		for row in items.range::<u64>(..).map_err(|e| err(&e))? {
			let (_, v) = row.map_err(|e| err(&e))?;
			let item: Item = serde_json::from_slice(v.value()).map_err(|e| err(&e))?;
			let key: &ItemKey = item.borrow();
			data.items.insert(*key, item);
		}
		Ok(data)
	}

	fn tables() -> &'static [&'static str] { &["events", "products", "items"] }

	fn table_len(txn: &ReadTransaction, name: &str) -> Result<u64, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		match name {
			"events" => txn.open_table(EVENTS).map_err(|e| err(&e))?.len(),
			"products" => txn.open_table(PRODUCTS).map_err(|e| err(&e))?.len(),
			"items" => txn.open_table(ITEMS).map_err(|e| err(&e))?.len(),
			_ => return Err(format!("zarci has no table named '{name}'")),
		}
		.map_err(|e| err(&e))
	}

	/// `cat <id>`: an event by its index, else a product by its quint —
	/// the things a human asks a stopped store about.
	fn cat(txn: &ReadTransaction, id: &str) -> Result<Option<serde_json::Value>, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		if let Ok(index) = id.parse::<u64>() {
			let events = txn.open_table(EVENTS).map_err(|e| err(&e))?;
			if let Some(row) = events.get(index).map_err(|e| err(&e))? {
				return serde_json::from_slice(row.value())
					.map(Some)
					.map_err(|e| err(&e));
			}
		}
		if let Ok(quint) = id.parse::<ItemId>() {
			let products = txn.open_table(PRODUCTS).map_err(|e| err(&e))?;
			if let Some(row) = products.get(quint.inner()).map_err(|e| err(&e))? {
				return serde_json::from_slice(row.value())
					.map(Some)
					.map_err(|e| err(&e));
			}
		}
		Ok(None)
	}
}

/// The whole spine as savefile-shaped JSON — a stopped box's state in one
/// document, for a keeper's eyes. Needs the box stopped: redb
/// holds its file exclusively.
pub fn export_json(path: &Path) -> Result<serde_json::Value, String> {
	common::spine::export_json::<ZarciSchema>(path)
}

/// [`Spine::union_facts_with`]'s rows half: the fold's row diff, built off
/// the transaction's own tables.
///
/// **Events are rewritten whole, in the fold's canonical order** — the
/// table is the log's cache, not a second truth, and one canonical order is
/// what two boxes can agree on. Products are touched only for the ids the
/// log can speak for (`ProductSet`/`ProductDel`); a row no fact names — an
/// item, or a product a savefile import carried in before the migration
/// wave deletes those — survives exactly as it stands.
fn rows_for(
	txn: &WriteTransaction,
	_fresh: &[Fact<Stamped>],
	data: &Store,
) -> Result<Rows, String> {
	let err = |e: &dyn std::fmt::Display| e.to_string();
	let mut rows = Rows::default();

	// Events: canonical positions 0..n, and the stale tail the fold's
	// shorter length leaves behind.
	let events = txn.open_table(EVENTS).map_err(|e| err(&e))?;
	let held = events.len().map_err(|e| err(&e))?;
	for index in (data.events.len() as u64)..held {
		rows.events_del.push(index);
	}
	drop(events);
	for (index, event) in data.events.iter().enumerate() {
		rows.events_put.push((index as u64, event.clone()));
	}

	// Products: the ids this log's facts can speak for.
	let mut spoken: BTreeSet<ItemId> = BTreeSet::new();
	for entry in Spine::oplog_since_txn(txn, 0, usize::MAX)? {
		match &entry.op.op {
			Op::ProductSet { id, .. } | Op::ProductDel { id } => {
				spoken.insert(*id);
			},
			Op::EventPush { .. } => {},
		}
	}
	let products = txn.open_table(PRODUCTS).map_err(|e| err(&e))?;
	for row in products.range::<u32>(..).map_err(|e| err(&e))? {
		let (key, _) = row.map_err(|e| err(&e))?;
		let id: ItemId = key.value().into();
		if spoken.contains(&id) && !data.products.contains_key(&id) {
			rows.products_del.push(id);
		}
	}
	drop(products);
	for product in data.products.values() {
		rows.products_put.push(product.clone());
	}
	Ok(rows)
}

/// **The union receiver's one call**: adopt the facts, fold them, and make
/// the rows say what the fold says — one durable transaction
/// ([`Spine::union_facts_with`]), so a crash can no longer leave rows
/// behind the log boot trusts.
pub fn adopt_facts(
	spine: &Spine,
	facts: &[Fact<Stamped>],
) -> Result<(usize, Store), String> {
	spine.union_facts_with(facts, rows_for)
}

/// The in-memory state a union receiver swaps in after its one
/// transaction: the rows exactly as redb now holds them — [`load`]'s shape,
/// including a row no fact can speak for — with the stock refolded
/// totalized.
pub fn reload(spine: &Arc<Spine>) -> Result<Store, String> {
	let mut store = spine.export()?;
	store.take_stock();
	store.spine = Some(spine.clone());
	Ok(store)
}

/// Installs this box's fact key, when it has one, so every op committed from
/// here on carries a proof (`docs/replication.md`, "Idempotence").
///
/// **No `K_NODE` in reach is the test shape**, and a keyless spine takes
/// unsigned facts on purpose; production always has the key, minted at pool
/// open. A key file that is there and unreadable is neither shape, and
/// carrying on would silently return to signing nothing — so that one is
/// fatal, like a spine that won't open.
fn sign_facts(spine: &Spine) {
	let path = Path::new(pool::K_NODE.as_str());
	match FactKey::load(path) {
		Ok(key) => spine.sign_facts_with(key),
		Err(pool::PoolError::NotFound(_)) => {},
		Err(e) => panic!("Couldn't load the node key at {path:?}: {e}"),
	}
}

/// zarci's boot: the spine when it's the truth, the old recovery ladder
/// (savefile → pool head → empty) imported once when it isn't.
pub fn boot(conf: &'static Conf) -> Store {
	let path = path(conf);
	let spine = Spine::open(&path).unwrap_or_else(|e| {
		// A store that can't open its truth must not serve and quietly
		// rebuild an empty world over it
		panic!("Couldn't open the spine at {path:?}: {e}");
	});
	// The fact key goes in before anything can commit: a box that signs its
	// heads signs its facts with the same key, and the log already on disk
	// has its next ops signed too.
	sign_facts(&spine);
	if spine.initialized() {
		load(spine)
	} else {
		let (mut store, marks) = ladder(conf);
		adopt_with_marks(&mut store, spine, marks);
		// The savefile is imported and verified — set it aside rather than
		// delete it, so the pre-transplant original survives verbatim.
		common::spine::set_aside_savefile(&conf.db_path);
		store
	}
}

/// Second boot onward: the spine is the truth, loaded whole, the stock
/// refolded from the events — exactly the boot the fold was written for.
pub fn load(spine: Spine) -> Store {
	let mut store = spine
		.export()
		.unwrap_or_else(|e| panic!("Couldn't read the spine back: {e}"));
	fold_stock(&mut store);
	info!(
		"The spine is the truth: {} event(s), {} product(s), op-log at seq {}.",
		store.events.len(),
		store.products.len(),
		spine.oplog_end()
	);
	store.spine = Some(Arc::new(spine));
	store
}

/// First boot: whatever the ladder found — a real savefile, a pool head,
/// or an empty world — goes into the spine in one transaction, counts
/// verified before the commit, and the savefile is never read again.
pub fn adopt(store: &mut Store, spine: Spine) {
	adopt_with_marks(store, spine, Marks::default());
}

/// [`adopt`] with the coverage a restored pool head advertised. The marks
/// are seeded **last** (auth's `adopt_data` is the shape): the import's own
/// facts are a fresh count, and seeding the difference keeps this box's
/// next seal from being refused as a rewind against the high-water it
/// already published.
fn adopt_with_marks(store: &mut Store, spine: Spine, marks: Marks) {
	// A caller that builds a spine here rather than through [`boot`] — the
	// tests, the CLI's import path — gets the box key installed the same
	// way, so the log's next ops are signed.
	sign_facts(&spine);
	spine
		.import(store)
		.unwrap_or_else(|e| panic!("Couldn't import the savefile into the spine: {e}"));
	info!(
		"Imported the savefile into the spine ({} event(s), counts verified) — redb is \
		 the truth now.",
		store.events.len()
	);
	if !marks.is_empty() {
		spine
			.seed_marks(&marks)
			.unwrap_or_else(|e| panic!("Couldn't seed the restored marks: {e}"));
	}
	store.spine = Some(Arc::new(spine));
}

/// The recovery ladder ([`common::spine::boot::ladder_with_marks`]),
/// zarci-shaped: whatever Data it found folds into a [`Store`], an envelope
/// head's ops-since replay through [`Store::apply`], the stock refolds, and
/// the head's marks ride back for the import to seed.
fn ladder(conf: &'static Conf) -> (Store, Marks) {
	let (mut store, ops, marks) =
		common::spine::boot::ladder_with_marks::<ZarciSchema>(conf);
	for entry in &ops {
		store.apply(&entry.op);
	}
	fold_stock(&mut store);
	(store, marks)
}

/// The boot fold: `stock` and the named shortfall from the events. Total —
/// history is never refused, and the events are intact either way.
fn fold_stock(store: &mut Store) { store.take_stock(); }

#[cfg(test)]
mod tests {
	use serde_json::{Value, json};

	use super::*;
	use crate::store::{
		defs::EventType,
		fixture::{adopt_signed, adopted, key, signed, spine_at, tmp},
	};

	/// A product with just its id; `Product`'s serde(default) shape fills
	/// the rest — exactly what a minimal TOML insert builds.
	fn product(id: u32) -> Product {
		let id: ItemId = id.into();
		serde_json::from_value(json!({ "item_id": id })).unwrap()
	}

	/// The whole store as one comparable value — serde already skips the
	/// derived `stock` and the spine handle.
	fn canonical(store: &Store) -> Value { serde_json::to_value(store).unwrap() }

	/// **A fact without a counter is not read.** Every fact this build writes
	/// carries its author's ordinal; an entry without one was written before
	/// there were counters, has no place in the order, and is refused rather
	/// than read at zero (progra's own rule).
	#[test]
	fn a_counter_less_fact_is_refused() {
		let stamped = Stamped::new(3, Op::ProductDel { id: 42u32.into() });
		let mut body = serde_json::to_value(&stamped).unwrap();
		body.as_object_mut().unwrap().remove("counter");
		assert!(
			serde_json::from_value::<Stamped>(body).is_err(),
			"a counter-less entry is not read at zero"
		);
	}

	/// The boot-migration gate, in-crate: a savefile built the old way —
	/// `stock` serialized and all — imports on first boot with the stock
	/// key ignored and refolded; the marker says redb is the truth; the
	/// second boot reads the spine and never the savefile.
	#[test]
	fn a_savefile_imports_once_then_the_spine_is_the_truth() {
		let dir = tmp("zarci_spine", "import");

		// The old world, exactly as a savefile-era zarci wrote it: the
		// derived stock rode inside the blob
		let mut old = Store::default();
		old.set_product(product(42), "");
		old
			.push((EventType::Stocked, [(55, 4)]).into(), "")
			.unwrap();
		old
			.push((EventType::Order { order_id: 2 }, [(55, 1)]).into(), "")
			.unwrap();
		let mut savefile = canonical(&old);
		savefile["stock"] = json!({ "55": 3 });

		// First boot: the ladder's parse (stock ignored), the fold, then
		// the one-time import
		let mut db: Store = serde_json::from_value(savefile).unwrap();
		assert!(db.stock.is_empty(), "the serialized stock is ignored");
		db.take_stock();
		assert_eq!(db.stock.get(&55), Some(&3), "the fold rebuilt it");
		let spine = spine_at(&dir);
		assert!(!spine.initialized(), "a fresh spine has no marker");
		adopt_signed(&mut db, spine);
		let before = canonical(&db);
		let stock = db.stock.clone();
		// redb holds its file exclusively — the reboot needs it back
		drop(db);

		// Second boot: the marker is what skips the import
		let spine = spine_at(&dir);
		assert!(spine.initialized(), "redb is the truth now, and says so");
		let db = load(spine);
		assert_eq!(canonical(&db), before, "everything rode the transplant");
		assert_eq!(db.stock, stock, "the stock refolds to the same counts");
	}

	/// The op-log's promise: the ops a writer journaled, replayed into a
	/// fresh Store and refolded, are the writer's state — what makes a
	/// checkpoint+ops pool head recoverable.
	#[test]
	fn mutations_replay_from_the_op_log_to_the_same_state() {
		let dir = tmp("zarci_spine", "replay");
		let mut db = adopted(&dir);

		// One of everything the log records
		db.set_product(product(42), "anna");
		db.set_product(product(43), "anna");
		db.del_product(43u32.into(), "anna");
		db.push((EventType::Stocked, [(55, 4)]).into(), "anna")
			.unwrap();
		db.push((EventType::Order { order_id: 1 }, [(55, 1)]).into(), "anna")
			.unwrap();

		let ops = db.spine().unwrap().oplog_since(0, usize::MAX);
		assert_eq!(ops.len(), 5, "every mutation journaled exactly once");
		assert!(
			ops.iter().all(|e| e.actor == "anna"),
			"the actor rides every entry"
		);

		let mut fresh = Store {
			creation_time: db.creation_time,
			..Default::default()
		};
		for entry in &ops {
			fresh.apply(&entry.op);
		}
		fresh.take_stock();
		assert_eq!(
			canonical(&fresh),
			canonical(&db),
			"the log replays to the writer's state"
		);
		assert_eq!(fresh.stock, db.stock, "…and the fold agrees");
	}

	/// The ack is the contract: events pushed through a live store are
	/// rows on disk the moment push returns — a reload finds them all, in
	/// order, and rebuilds the stock nobody saved.
	#[test]
	fn events_survive_a_reload_and_the_stock_refolds() {
		let dir = tmp("zarci_spine", "reload");
		let mut db = adopted(&dir);
		db.push((EventType::Stocked, [(55, 4)]).into(), "").unwrap();
		db.push((EventType::Order { order_id: 2 }, [(55, 1)]).into(), "")
			.unwrap();
		db.set_product(product(55), "");
		let before = canonical(&db);
		let stock = db.stock.clone();
		drop(db);

		let db = load(spine_at(&dir));
		assert_eq!(db.events.len(), 2, "the truth rows came back in order");
		assert_eq!(canonical(&db), before);
		assert_eq!(db.stock.get(&55), Some(&3));
		assert_eq!(
			db.stock, stock,
			"nobody saved the stock; the fold rebuilt it"
		);
	}

	/// **The rule the fixtures are shaped around**: a spine with a signer
	/// takes a fact only with a proof that verifies under its key. The same
	/// op is refused unsigned and lands once signed.
	#[test]
	fn a_signing_spine_refuses_an_unsigned_fact_and_takes_the_signed_one() {
		let dir = tmp("zarci_spine", "signing");
		let db = adopted(&dir);
		let spine = db.spine().unwrap();
		let id: ItemId = 42u32.into();

		let unsigned = Fact::new(
			"anna",
			Stamped::new(1, Op::ProductSet {
				id,
				product: Box::new(product(42)),
			}),
		);
		let refused = adopt_facts(&spine, std::slice::from_ref(&unsigned))
			.expect_err("a signing spine admits no unsigned fact");
		assert!(
			refused.contains("carries no proof"),
			"the refusal names the missing proof: {refused}"
		);
		assert!(spine.facts().is_empty(), "a refused cargo lands nothing");

		let (landed, data) = adopt_facts(&spine, &[signed(unsigned, &key())]).unwrap();
		assert_eq!(landed, 1, "the same op, signed by the spine's key, adopts");
		assert!(data.get_product(id).is_some(), "and the fold sees it");
	}

	/// **The settling cell for Q2** (`the 2026-09-11 review`): a box
	/// restores from a pool head, keeps that pool's `high.json`, commits one
	/// fact and seals — its own seal must land, not be refused as a rewind
	/// against the marks the head already advertised ([`Spine::seed_marks`],
	/// the step auth's `adopt_data` takes).
	#[test]
	fn a_restored_box_seals_over_the_head_it_came_from() {
		use common::{conf::Conf, spine::seal::Sealer};
		use pool::{Budget, head::Applied};

		let dir = tmp("zarci_spine", "restore_seal");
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
			let mut writer = Store::default();
			adopt(&mut writer, Spine::open(&dir.join("writer.redb")).unwrap());
			writer.set_product(product(42), "anna");
			writer
				.push((EventType::Stocked, [(55, 4)]).into(), "anna")
				.unwrap();
			let mut sealer = Sealer::new(writer.spine().unwrap());
			let marks = sealer.marks();
			assert_eq!(marks.get("anna"), 2, "one product, one event");
			pool
				.snapshot_with(
					"zarci",
					&sealer.envelope(common::utils::get_secs()).unwrap(),
					&Budget::default(),
					Applied::default().with_marks(marks),
				)
				.unwrap();
		}

		// The restore: no savefile, no redb — the head and `high.json` stand.
		let conf: &'static Conf =
			Box::leak(Box::new(Conf::resolve_from("zarci", |name| match name {
				"DB_PATH" => Some(dir.join("zarci.db.json").display().to_string()),
				"POOL_DATASET" => Some("zarci".into()),
				_ => None,
			})));
		let mut restored = boot(conf);

		// One new fact, sealed under the same high-water: accepted, not a rewind.
		restored
			.push((EventType::Order { order_id: 2 }, [(55, 1)]).into(), "anna")
			.unwrap();
		let spine = restored.spine().unwrap();
		let mut sealer = Sealer::new(spine.clone());
		let marks = sealer.marks();
		pool
			.snapshot_with(
				"zarci",
				&sealer.envelope(common::utils::get_secs()).unwrap(),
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
