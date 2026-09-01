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
//! ladder (savefile → pool head → legacy backups → default) is read one
//! last time and imported in a single transaction; a crash mid-import
//! leaves no marker and the next boot simply imports again.

use std::{
	borrow::Borrow,
	path::{Path, PathBuf},
	sync::Arc,
};

use common::{
	conf::Conf,
	spine::{Schema, config_get_txn, config_put_txn, json},
	utils::get_secs,
};
use log::{error, info};
use redb::{ReadTransaction, ReadableTableMetadata, TableDefinition, WriteTransaction};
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
	pub products_put: Vec<Product>,
	pub products_del: Vec<ItemId>,
	pub items_put: Vec<Item>,
	pub items_del: Vec<ItemKey>,
}

impl Rows {
	fn is_empty(&self) -> bool {
		self.events_put.is_empty()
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
	/// One sale/inventory event appended at `index` — the money row.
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

/// Zarci's [`Schema`]: three state tables, the savefile-shaped [`Store`]
/// itself as `Data` (its derived `stock` and its spine handle are
/// `#[serde(skip)]`), and the [`Op`] vocabulary above.
pub struct ZarciSchema;

impl Schema for ZarciSchema {
	const SERVICE: &'static str = "zarci";
	type Data = Store;
	type Op = Op;
	type Rows = Rows;

	fn rows_empty(rows: &Rows) -> bool { rows.is_empty() }

	fn apply_rows(txn: &WriteTransaction, rows: &Rows) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut events = txn.open_table(EVENTS).map_err(|e| err(&e))?;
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

/// The whole spine as savefile-shaped JSON — a stopped box's state, for
/// whoever used to read `zarci.db.json`. Needs the box stopped: redb
/// holds its file exclusively.
pub fn export_json(path: &Path) -> Result<serde_json::Value, String> {
	common::spine::export_json::<ZarciSchema>(path)
}

/// zarci's boot: the spine when it's the truth, the old recovery ladder
/// (savefile → pool head → legacy backups) imported once when it isn't.
pub fn boot(conf: &'static Conf) -> Store {
	let path = path(conf);
	let spine = Spine::open(&path).unwrap_or_else(|e| {
		// A store that can't open its truth must not serve and quietly
		// rebuild an empty world over it
		panic!("Couldn't open the spine at {path:?}: {e}");
	});
	if spine.initialized() {
		load(spine)
	} else {
		let mut store = ladder(conf);
		adopt(&mut store, spine);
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
	spine
		.import(store)
		.unwrap_or_else(|e| panic!("Couldn't import the savefile into the spine: {e}"));
	info!(
		"Imported the savefile into the spine ({} event(s), counts verified) — redb is \
		 the truth now.",
		store.events.len()
	);
	store.spine = Some(Arc::new(spine));
}

/// The recovery ladder ([`common::spine::boot::ladder`]), zarci-shaped:
/// whatever Data it found folds into a [`Store`], an envelope head's
/// ops-since replay through [`Store::apply`], and the stock refolds.
fn ladder(conf: &'static Conf) -> Store {
	let (mut store, ops) = common::spine::boot::ladder::<ZarciSchema>(conf);
	for entry in &ops {
		store.apply(&entry.op);
	}
	fold_stock(&mut store);
	store
}

/// The boot fold: `stock` from the events, or a loud error and an empty
/// stock — the events are intact either way.
fn fold_stock(store: &mut Store) {
	if let Err(e) = store.take_stock() {
		error!("The stock fold refused an event out of history: {e:?} — stock starts empty.");
	}
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;
	use serde_json::{Value, json};

	use super::*;
	use crate::store::defs::EventType;

	fn tmp(test: &str) -> TmpDir { TmpDir::new("zarci_spine", test) }

	fn spine_at(dir: &Path) -> Spine { Spine::open(&dir.join("zarci.spine.redb")).unwrap() }

	/// A product with just its id; `Product`'s serde(default) shape fills
	/// the rest — exactly what a minimal TOML insert builds.
	fn product(id: u32) -> Product {
		let id: ItemId = id.into();
		serde_json::from_value(json!({ "item_id": id })).unwrap()
	}

	/// The whole store as one comparable value — serde already skips the
	/// derived `stock` and the spine handle.
	fn canonical(store: &Store) -> Value { serde_json::to_value(store).unwrap() }

	/// The boot-migration gate, in-crate: a savefile built the old way —
	/// `stock` serialized and all — imports on first boot with the stock
	/// key ignored and refolded; the marker says redb is the truth; the
	/// second boot reads the spine and never the savefile.
	#[test]
	fn a_savefile_imports_once_then_the_spine_is_the_truth() {
		let dir = tmp("import");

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
		db.take_stock().unwrap();
		assert_eq!(db.stock.get(&55), Some(&3), "the fold rebuilt it");
		let spine = spine_at(&dir);
		assert!(!spine.initialized(), "a fresh spine has no marker");
		adopt(&mut db, spine);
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
		let dir = tmp("replay");
		let mut db = Store::default();
		adopt(&mut db, spine_at(&dir));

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

		let mut fresh = Store::default();
		fresh.creation_time = db.creation_time;
		for entry in &ops {
			fresh.apply(&entry.op);
		}
		fresh.take_stock().unwrap();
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
		let dir = tmp("reload");
		let mut db = Store::default();
		adopt(&mut db, spine_at(&dir));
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
}
