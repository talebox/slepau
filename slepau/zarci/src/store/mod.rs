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
pub mod spine;

use std::{collections::HashMap, sync::Arc};

use common::utils::get_secs;
use defs::*;
use serde::{Deserialize, Serialize};

use self::spine::{Op, Rows};

#[derive(Serialize, Debug)]
pub enum StoreError {
	NotEnoughInStock(String),
}

type Stock = HashMap<u32, u32>;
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
	/// Derived: a fold over `events` ([`Store::take_stock`]), rebuilt at
	/// boot and kept incrementally by [`Store::push`] — never serialized.
	/// An old savefile that carries a `stock` key still parses; the key is
	/// ignored.
	#[serde(skip)]
	stock: Stock,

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
			spine: None,
		}
	}
}
impl Store {
	/// The spine, once [`spine::boot`] attached it — what the seal lane
	/// rides.
	pub fn spine(&self) -> Option<Arc<spine::Spine>> { self.spine.clone() }

	/// The write-through: one durable transaction of row changes plus
	/// their ops. A no-op without a spine — the unit tests' Store, and
	/// exactly what a savefile-era Store was.
	fn commit(&self, rows: Rows, ops: Vec<Op>, actor: &str) {
		if let Some(spine) = &self.spine {
			spine.commit(rows, ops, actor, true);
		}
	}

	/// Replays one op — the reader's half of the log. Ops carry
	/// post-state records, so replay is an upsert/remove of whole rows:
	/// folding a pool head's `Data` and then applying its ops in order
	/// reproduces the state the writer sealed. Stock is not touched —
	/// the boot refolds it after the replay.
	///
	/// Never writes through — replay is not a new mutation to journal.
	pub fn apply(&mut self, op: &Op) {
		match op {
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
		// Perform business logic to make sure the event is valid.

		// Then take stock and push it to the list of events
		self.stock = Self::take_stock_of_event(self.stock.clone(), &event)?;
		let index = self.events.len() as u64;
		self.events.push(event.clone());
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

	// The full rebuild — the boot fold, and for when events are edited
	// rather than pushed.
	fn take_stock(&mut self) -> Result<(), StoreError> {
		let mut new_stock = Default::default();
		for event in self.events.iter() {
			new_stock = Self::take_stock_of_event(new_stock, &event)?;
		}
		self.stock = new_stock;
		Ok(())
	}

	fn take_stock_of_event(mut stock: Stock, event: &Event) -> Result<Stock, StoreError> {
		for item in event.items.iter() {
			let item_count = if item.sc.is_count() {
				item.sc.payload()
			} else {
				1
			};
			match event.ty {
				EventType::Stocked | EventType::Cancel { order_id: _ } => {
					stock
						.entry(*item.id)
						.and_modify(|v| *v += item_count)
						.or_insert(item_count);
				},
				EventType::Lost | EventType::Order { order_id: _ } => {
					if let Some(stock_item) = stock.get_mut(&item.id) {
						if *stock_item < item_count {
							return Err(StoreError::NotEnoughInStock(format!(
								"Item {:?} only has {:?} in stock. {:?} attemting to remove {:?}.",
								item.id, *stock_item, event.ty, item_count
							)));
						}
						*stock_item -= item_count;
					} else {
						return Err(StoreError::NotEnoughInStock(format!(
							"Item {:?} has never been stocked. {:?} attemting to remove {:?}.",
							item.id, event.ty, item_count
						)));
					}
				},
				_ => {},
			};
		}
		Ok(stock)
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
