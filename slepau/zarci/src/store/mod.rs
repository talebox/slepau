/**
 * So basically the whole architecture is divided between backend events
 * and a frontend store.
 *
 * In the backend all we need to manage are a list of (timestamp,event,uniques)
 * which will be the source of truth for the entire store inventory and
 * logistics system.
 *
 * In the frontend we deal with Products and Listings whcih define
 * how the UI groups and sells different items, active listing statuses,
 * variants, categories, prices etc...
 *
 * Store events are optionally complemented by a Set of Items with Uniques containing
 * serial numbers, this means actual products scanned which contain extra data.
 *
 * Each store event type can have optional **unique ids/per event type**
 * that indicate whether items were part of a certain order/shipment/package.
 * These event ids can then have additional data associated with it. Ex an Order
 * will have the name of the customer and their shipping address.
 */
pub mod defs;
pub mod fold;
pub mod spine;
pub mod union;

#[cfg(test)]
pub(crate) mod fixture;

use std::{collections::HashMap, sync::Arc};

use common::utils::get_secs;
use defs::*;
use serde::{Deserialize, Serialize};

use self::spine::{Op, Rows, Stamped};

#[derive(Serialize, Debug)]
pub enum StoreError {
	NotEnoughInStock(String),
}

type Stock = HashMap<u32, u32>;

/// **The clamped shortfall**: per item, the units the log's subtractions
/// could not take because the stock had already gone to zero — a union of
/// two parted sales lands here instead of refusing one sale out of the log.
/// A fold product like `Store::stock`, never serialized; see
/// `Store::take_stock` and `store::fold`.
pub type Shortfall = std::collections::BTreeMap<ItemId, u64>;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Store {
	creation_time: u64,
	/// Backbone of the operation
	events: Events,
	/// Additional information about an ItemKey (id+serial)
	items: HashMap<ItemKey, Item>,

	/// Store Products
	products: HashMap<ItemId, Product>,
	/// Store Listings
	// products: HashMap<ItemId, Product>,

	/// The current inventory available.
	///
	/// Derived: a fold over `events` (`Store::take_stock`), rebuilt at
	/// boot and kept incrementally by [`Store::push`] — never serialized.
	/// An old savefile that carries a `stock` key still parses; the key is
	/// ignored.
	#[serde(skip)]
	stock: Stock,

	/// The units a totalized subtraction had to clamp, per item — the named
	/// shortfall (`docs/family_services.md`, zarci). Derived exactly like
	/// `stock`, and never serialized for the same reason.
	#[serde(skip)]
	shortfall: Shortfall,

	/// The spine (docs/persistence.md, step 2): redb as the truth on
	/// disk. Every mutation commits its rows and its op here, durably —
	/// sales are money, so the ack is the contract. `None` is a Store that
	/// lives in memory only — the unit tests' default, and exactly what a
	/// savefile-era Store was.
	#[serde(skip)]
	spine: Option<Arc<spine::Spine>>,
}
impl Default for Store {
	fn default() -> Self {
		Self {
			// When was this store first created
			creation_time: get_secs(),

			products: Default::default(),

			events: Default::default(),
			items: Default::default(),
			stock: Default::default(),
			shortfall: Default::default(),
			spine: None,
		}
	}
}
impl Store {
	/// A Store with no wall clock in it — the fold's own constructor. The
	/// `Default` impl stamps `creation_time = now`, which is a config row's
	/// business, never a fact's (`docs/family_services.md`, zarci); a fold
	/// that read a clock would not be a pure function of its facts.
	pub(crate) fn empty() -> Self {
		Self {
			creation_time: 0,
			..Default::default()
		}
	}

	/// The spine, once [`spine::boot`] attached it — what the seal lane
	/// rides.
	pub fn spine(&self) -> Option<Arc<spine::Spine>> { self.spine.clone() }

	/// The named, clamped shortfall the fold landed — what a screen reads
	/// ("two people sold the same unit while parted"), never a refusal.
	pub fn shortfall(&self) -> &Shortfall { &self.shortfall }

	/// The write-through: one durable transaction of row changes plus
	/// their ops. A no-op without a spine — the unit tests' Store, and
	/// exactly what a savefile-era Store was.
	///
	/// **Every op is stamped here** — the one place a fact is minted, as
	/// auth's `DBAuth::commit` is for its roster. The counter is the
	/// spine's own ([`common::spine::Spine::next_counter`]: one above every
	/// fact of that author this log holds), so a write made after seeing a
	/// peer's fact sorts after it; facts adopted from a peer keep the
	/// counter their author gave them (`store::union`).
	fn commit(&self, rows: Rows, ops: Vec<Op>, actor: &str) {
		if let Some(spine) = &self.spine {
			let mut counter = spine.next_counter(actor);
			let stamped: Vec<Stamped> = ops
				.into_iter()
				.map(|op| {
					let stamped = Stamped::new(counter, op);
					counter += 1;
					stamped
				})
				.collect();
			spine.commit(rows, stamped, actor, true);
		}
	}

	/// Replays one op — the reader's half of the log. Ops carry
	/// post-state records, so replay is an upsert/remove of whole rows:
	/// folding a pool head's `Data` and then applying its ops in order
	/// reproduces the state the writer sealed. Stock is not touched —
	/// the boot refolds it after the replay.
	///
	/// Never writes through — replay is not a new mutation to journal.
	/// The stamped counter is not read here: replay is the writer's own
	/// order, and [`fold_store`](fold::fold_store) is where a *set* of
	/// facts becomes state.
	pub fn apply(&mut self, op: &Stamped) {
		match &op.op {
			Op::EventPush { index, event } => {
				let index = *index as usize;
				if index < self.events.len() {
					self.events[index] = event.clone();
				} else {
					self.events.push(event.clone());
				}
			},
			Op::ProductSet { product, .. } => {
				self.products.insert(product.item_id, (**product).clone());
			},
			Op::ProductDel { id } => {
				self.products.remove(id);
			},
		}
	}

	pub fn set_product(&mut self, product: Product, actor: &str) {
		let id = product.item_id;
		self.products.insert(id, product.clone());
		self.commit(
			Rows {
				products_put: vec![product.clone()],
				..Default::default()
			},
			vec![Op::ProductSet {
				id,
				product: Box::new(product),
			}],
			actor,
		);
	}
	pub fn del_product(&mut self, id: ItemId, actor: &str) {
		self.products.remove(&id);
		self.commit(
			Rows {
				products_del: vec![id],
				..Default::default()
			},
			vec![Op::ProductDel { id }],
			actor,
		);
	}
	pub fn get_product(&self, id: ItemId) -> Option<Product> {
		self.products.get(&id).cloned()
	}
	pub fn products(&self) -> Vec<Product> { self.products.values().cloned().collect() }
	pub fn push(&mut self, event: Event, actor: &str) -> Result<(), StoreError> {
		// The door's courtesy check: a person at the shop is told "not
		// enough in stock" before the event is committed. The merge rule is
		// the totalized fold and never refuses (`store::fold`): a union of
		// two boxes' sales lands every event and names the clamped
		// shortfall, because two people really did sell the same unit.
		Self::fits(&self.stock, &event)?;

		let index = self.events.len() as u64;
		self.events.push(event.clone());
		// The event just passed the check, so this changes no shortfall; the
		// fold is still the one writer of both derived maps.
		Self::apply_event(&mut self.stock, &mut self.shortfall, &event);
		self.commit(
			Rows {
				events_put: vec![(index, event.clone())],
				..Default::default()
			},
			vec![Op::EventPush { index, event }],
			actor,
		);
		Ok(())
	}

	// The full rebuild — the boot fold, the union fold, and for when events
	// are edited rather than pushed. **Total**: every event lands, a
	// subtraction the running stock cannot cover clamps at zero, and the
	/// missing units are named in `Store::shortfall`. Nothing is refused
	// and nothing is dropped (`docs/family_services.md`, zarci).
	fn take_stock(&mut self) {
		let mut stock = Stock::default();
		let mut shortfall = Shortfall::default();
		for event in self.events.iter() {
			Self::apply_event(&mut stock, &mut shortfall, event);
		}
		self.stock = stock;
		self.shortfall = shortfall;
	}

	/// Would this event apply without clamping? Only the door asks — the
	/// fold's arithmetic cannot say no.
	fn fits(stock: &Stock, event: &Event) -> Result<(), StoreError> {
		for item in event.items.iter() {
			let item_count = if item.sc.is_count() {
				item.sc.payload()
			} else {
				1
			};
			if !matches!(event.ty, EventType::Lost | EventType::Order { .. }) {
				continue;
			}
			let held = stock.get(&item.id.inner()).copied().unwrap_or(0);
			if held < item_count {
				return Err(StoreError::NotEnoughInStock(format!(
					"Item {:?} only has {:?} in stock. {:?} attempting to remove {:?}.",
					item.id, held, event.ty, item_count
				)));
			}
		}
		Ok(())
	}

	/// **One event onto the running stock, totalized.** Stocked and Cancel
	/// add; Lost and Order take what is there and clamp at zero; the units
	/// that could not be taken land in `shortfall` under their item's name.
	/// The same walk is the door's incremental step and the boot/union
	/// fold's, so the two can never disagree about the counts.
	fn apply_event(stock: &mut Stock, shortfall: &mut Shortfall, event: &Event) {
		for item in event.items.iter() {
			let item_count = if item.sc.is_count() {
				item.sc.payload()
			} else {
				1
			};
			match event.ty {
				EventType::Stocked | EventType::Cancel { order_id: _ } => {
					stock
						.entry(item.id.inner())
						.and_modify(|v| *v += item_count)
						.or_insert(item_count);
				},
				EventType::Lost | EventType::Order { order_id: _ } => {
					let held = stock.entry(item.id.inner()).or_insert(0);
					let taken = (*held).min(item_count);
					*held -= taken;
					let missing = item_count - taken;
					if missing > 0 {
						*shortfall.entry(item.id).or_insert(0) += u64::from(missing);
					}
				},
				_ => {},
			};
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn business_logic() {
		let mut store = Store::default();
		assert!(
			store
				.push(
					// A shipment came in with 4 of item 55
					(EventType::Shipment { shipment_id: 1 }, [(55, 4)]).into(),
					"",
				)
				.is_ok()
		);
		assert_eq!(store.stock.get(&55), None);

		assert!(
			store
				.push(
					// We stocked 4 of item 55
					(EventType::Stocked, [(55, 4)]).into(),
					"",
				)
				.is_ok()
		);

		assert_eq!(store.stock.get(&55), Some(&4));

		assert!(
			store
				.push(
					// Someone ordered 1 of item 55
					(EventType::Order { order_id: 2 }, [(55, 1)]).into(),
					"",
				)
				.is_ok()
		);

		assert_eq!(store.stock.get(&55), Some(&3));

		assert!(
			store
				.push(
					// Lost 2 of item 55
					(EventType::Lost, [(55, 2)]).into(),
					"",
				)
				.is_ok()
		);

		assert_eq!(store.stock.get(&55), Some(&1));

		assert!(
			store
				.push(
					// Fulfilled 1 item 55 for order 2
					(
						EventType::Fullfilled {
							order_id: 2,
							package_id: 1,
						},
						[(55, 2)],
					)
						.into(),
					"",
				)
				.is_ok()
		);
		assert!(
			store
				.push(
					// Someone ordered 1 of item 55 on order 3
					(EventType::Order { order_id: 3 }, [(55, 1)]).into(),
					"",
				)
				.is_ok()
		);
		assert_eq!(store.stock.get(&55), Some(&0));
		assert!(
			store
				.push(
					// Someone cancelled 1 of item 55 on order 3
					(EventType::Cancel { order_id: 3 }, [(55, 1)]).into(),
					"",
				)
				.is_ok()
		);
		assert_eq!(store.stock.get(&55), Some(&1));

		assert!(
			store
				.push(
					// Someone tried ordering 2 of item 55 on order 10
					(EventType::Order { order_id: 10 }, [(55, 2)]).into(),
					"",
				)
				.is_err()
		);
		assert_eq!(store.stock.get(&55), Some(&1));
	}
}
