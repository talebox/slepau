//! **zarci's fold** — a set of facts to state, with no dependence on arrival
//! order, wall time, or local history (`docs/replication.md`, "The engine";
//! `docs/family_services.md`, zarci).
//!
//! A fact is one [`Stamped`] op under its author. Events are a union by
//! construction: two boxes that both sold something both keep both sales.
//! Products are a register per id: last writer wins by
//! `(counter, author, op_id)`, a `ProductDel` is a tombstone that beats
//! anything older, and a newer `ProductSet` revives the id.
//!
//! **The stock fold is total.** [`Store::push`] is the door's courtesy
//! check — it still refuses a sale the local stock can't cover — but the
//! merge rule cannot refuse: two people really did sell the same unit while
//! parted, and dropping one sale from the log is the silent loss the family
//! refuses. Every event lands, a subtraction the running stock can't cover
//! clamps at zero, and the missing units are named in `Store::shortfall`.
//! A shop that means "never oversell" names one writer in the record
//! (`docs/family_services.md`, zarci's stop condition); the fold then has
//! one author and no shortfall arises. That is a record choice, not a
//! second arithmetic — and the fold does not make it silently.
//!
//! `creation_time` is not here: it is a config row, and a fold that read a
//! wall clock would not be a function of its facts.

use std::collections::{BTreeMap, BTreeSet};

use common::spine::{Fact, Fold};

use super::{
	Store,
	defs::{Event, ItemId, Product},
	spine::{Op, Stamped, ZarciSchema},
};

impl Fold for ZarciSchema {
	/// A fact is named by its canonical bytes, hashed — stable across every
	/// replica, and distinct per fact even when two boxes mint the same
	/// counter for one author. The counter rides inside the hash: two
	/// structurally identical sales are two facts when their counters
	/// differ, which is what keeps the union a union.
	fn op_id(op: &Stamped) -> String {
		blake3::hash(&serde_json::to_vec(op).expect("a zarci op is JSON"))
			.to_hex()
			.to_string()
	}

	fn fold(facts: &[Fact<Stamped>]) -> Store { fold_store(facts) }
}

/// One fact's place in the order two replicas fold in: its counter, its
/// author, and its id — the doc's `(counter, author)` with the id as the
/// final tie-break (two boxes can mint the same counter for one author).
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
		op: ZarciSchema::op_id(&fact.op),
	}
}

/// **The fold itself.** Events keep every fact, sorted by
/// `(counter, author, op_id)` — never arrival; products pick one winner per
/// id, a tombstone or a set, under the same order.
pub fn fold_store(facts: &[Fact<Stamped>]) -> Store {
	// A fact is its `(author, op_id)`. The spine hands a deduped slice, but
	// the fold's contract is the set — a caller may hand it a torn cargo.
	let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
	let mut unique: Vec<&Fact<Stamped>> = Vec::new();
	for fact in facts {
		let id = ZarciSchema::op_id(&fact.op);
		if seen.insert((fact.author.clone(), id)) {
			unique.push(fact);
		}
	}

	let mut events: Vec<(Order, Event)> = Vec::new();
	let mut products: BTreeMap<ItemId, (Order, Option<Product>)> = BTreeMap::new();
	for fact in &unique {
		let stamp = order(fact);
		match &fact.op.op {
			Op::EventPush { event, .. } => events.push((stamp, event.clone())),
			Op::ProductSet { product, .. } => {
				land_product(
					&mut products,
					product.item_id,
					stamp,
					Some((**product).clone()),
				);
			},
			Op::ProductDel { id } => {
				land_product(&mut products, *id, stamp, None);
			},
		}
	}
	events.sort_by(|(a, _), (b, _)| a.cmp(b));

	let mut store = Store::empty();
	store.events = events.into_iter().map(|(_, event)| event).collect();
	store.products = products
		.into_iter()
		.filter_map(|(id, (_, set))| set.map(|product| (id, product)))
		.collect();
	// Stock and the clamped shortfall are the same totalized walk the door
	// and the boot use; the fold is one of its callers, never a second copy.
	store.take_stock();
	store
}

/// One register's next word: the newest stamp wins, `None` is a tombstone.
fn land_product(
	products: &mut BTreeMap<ItemId, (Order, Option<Product>)>,
	id: ItemId,
	stamp: Order,
	set: Option<Product>,
) {
	match products.get_mut(&id) {
		Some(held) if stamp > held.0 => *held = (stamp, set),
		Some(_) => {},
		None => {
			products.insert(id, (stamp, set));
		},
	}
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;
	use crate::store::defs::EventType;

	fn fact(author: &str, counter: u64, op: Op) -> Fact<Stamped> {
		Fact::new(author, Stamped::new(counter, op))
	}

	fn stocked(counter: u64) -> Op {
		Op::EventPush {
			index: counter,
			event: (EventType::Stocked, [(55, 4)]).into(),
		}
	}

	fn product(id: u32, name: &str) -> Product {
		let id: ItemId = id.into();
		serde_json::from_value(json!({ "item_id": id, "name": name })).unwrap()
	}

	/// The fold's contract is the *set*: the same facts handed in any order
	/// (and with a torn duplicate) fold to the same state — the two-box
	/// test in `store::union` is the same property with real spines under
	/// it.
	#[test]
	fn the_fold_is_a_function_of_the_set_not_the_slice() {
		let set = vec![
			fact("anna", 1, stocked(1)),
			fact("bob", 1, Op::ProductSet {
				id: 42u32.into(),
				product: Box::new(product(42, "Widget")),
			}),
			fact("anna", 2, Op::ProductDel { id: 42u32.into() }),
			fact("bob", 2, Op::ProductSet {
				id: 43u32.into(),
				product: Box::new(product(43, "Gadget")),
			}),
		];

		let forward = serde_json::to_value(fold_store(&set)).unwrap();
		let mut reversed = set.clone();
		reversed.reverse();
		reversed.push(set[0].clone()); // a torn cargo re-offers one fact
		let backward = serde_json::to_value(fold_store(&reversed)).unwrap();
		assert_eq!(forward, backward, "one set, one state");

		let folded = fold_store(&set);
		assert_eq!(folded.stock.get(&55), Some(&4));
		assert!(folded.products.contains_key(&43u32.into()));
		assert_eq!(
			folded.shortfall().len(),
			0,
			"nothing was clamped, so nothing is named"
		);
	}

	/// The newer word about a product wins whatever its kind: a tombstone
	/// beats an older set, and a set newer than the tombstone revives the
	/// id — on the total order `(counter, author, op_id)`, not on arrival.
	#[test]
	fn a_tombstone_beats_an_older_set_and_a_newer_set_revives() {
		let id: ItemId = 42u32.into();
		let set = fact("anna", 1, Op::ProductSet {
			id,
			product: Box::new(product(42, "Widget")),
		});
		let del = fact("anna", 2, Op::ProductDel { id });
		let revival = fact("bob", 3, Op::ProductSet {
			id,
			product: Box::new(product(42, "Widget v2")),
		});

		assert!(
			fold_store(&[set.clone(), del.clone()])
				.get_product(id)
				.is_none(),
			"the tombstone is the newest word"
		);
		let folded = fold_store(&[set, del, revival]);
		assert!(folded.get_product(id).is_some(), "a newer set revives");
	}
}
