//! **The replica's door**: adopting another box's facts and reading the
//! store back out (`docs/replication.md`, "The engine";
//! `docs/family_services.md`, zarci).
//!
//! A union receiver does three things and nothing else: the cargo's facts
//! land in the spine, idempotent by `(author, op id)`; the whole log folds
//! ([`ZarciSchema`](super::spine::ZarciSchema)'s `Fold`); and the fold is
//! written back into the state tables — the rows are the fold's cache, not
//! a second truth. The three are one transaction
//! ([`Spine::union_facts_with`], through [`adopt_facts`]), and the
//! in-memory store then becomes what the rows now say.

use common::spine::Fact;

use super::{
	Store,
	spine::{Stamped, adopt_facts, reload},
};

impl Store {
	/// **Adopts foreign facts, folds, and writes the row diff — one durable
	/// transaction.** Answers how many facts were new; a set already held
	/// lands nothing and leaves every table (and therefore every answer)
	/// exactly where it was.
	///
	/// The facts carry their authors' own counters, so they keep their
	/// place in the merge order no matter whose box they reach. This box's
	/// next commit mints above whatever it has seen of that author
	/// ([`common::spine::Spine::next_counter`]).
	pub fn absorb_facts(&mut self, facts: &[Fact<Stamped>]) -> Result<usize, String> {
		let Some(spine) = self.spine.clone() else {
			return Err(
				"This store has no spine, so there is nowhere to union facts into.".into(),
			);
		};
		let (landed, _) = adopt_facts(&spine, facts)?;
		if landed > 0 {
			// The rows, whole — including a row no fact can speak for (an
			// item), which the fold alone does not hold.
			*self = reload(&spine)?;
		}
		Ok(landed)
	}
}

#[cfg(test)]
mod tests {
	use client::union::{Cargo, Carried, Offer, wanted};
	use common::{spine::Fact, test_env::TmpDir};
	use serde_json::{Value, json};

	use super::*;
	use crate::store::{
		defs::{EventType, ItemId, Product},
		fixture::{adopted, key, signed, tmp},
		spine::Spine,
	};

	/// A fresh box with a spine attached and the test key installed — the
	/// shape a boot builds, with the process home's `node.k` out of the
	/// picture.
	fn box_at(test: &str) -> (TmpDir, Store) {
		let dir = tmp("zarci_union", test);
		let store = adopted(&dir);
		(dir, store)
	}

	/// A product with just its id and name; `Product`'s serde(default)
	/// shape fills the rest — exactly what a minimal TOML insert builds.
	fn product(id: u32, name: &str) -> Product {
		let id: ItemId = id.into();
		serde_json::from_value(json!({ "item_id": id, "name": name })).unwrap()
	}

	/// The union verb's four messages, no socket (auth's `db/union.rs`
	/// shape): `from` offers, `to` asks for what it lacks, the facts ride a
	/// `Cargo<Stamped>`, and [`Store::absorb_facts`] lands them.
	fn union(from: &Spine, to: &Spine) -> Vec<Fact<Stamped>> {
		let offer = Offer {
			dataset: "zarci".into(),
			held: from.held(),
		};
		let want = wanted(&offer, |held| to.has_fact(&held.user, &held.op));
		let cargo: Cargo<Stamped> = Cargo {
			dataset: "zarci".into(),
			entries: from
				.cargo(&want.want)
				.into_iter()
				.map(|fact| Carried {
					user: fact.author,
					entry: fact.op,
				})
				.collect(),
		};
		assert_eq!(
			cargo.entries.len(),
			want.want.len(),
			"the cargo answers the want"
		);
		// `Carried` is `(user, entry)` — no room for the committing box's
		// proof — so the fixture re-mints it under the one fixed key every
		// box installs. Ed25519 is deterministic, so that is byte for byte
		// the proof the source box committed with, and the fold sees exactly
		// the facts the source box minted.
		cargo
			.entries
			.into_iter()
			.map(|carried| signed(Fact::new(carried.user, carried.entry), &key()))
			.collect()
	}

	/// The whole state as one comparable value — the savefile shape plus the
	/// two derived maps serde skips, minus `creation_time`, which is each
	/// box's own config row and never a fact's.
	fn canonical(store: &Store) -> Value {
		let mut value = serde_json::to_value(store).unwrap();
		value.as_object_mut().unwrap().remove("creation_time");
		value["stock"] = json!(store.stock);
		value["shortfall"] = json!(store.shortfall);
		value
	}

	/// A product's name, read back through the same serde shape the socket
	/// answers with — `Product`'s fields are its own module's business.
	fn name_of(store: &Store, id: ItemId) -> String {
		serde_json::to_value(store.get_product(id).unwrap()).unwrap()["name"]
			.as_str()
			.unwrap()
			.to_string()
	}

	/// **Two boxes, one log**: each wrote its own events, neither saw the
	/// other; the two deliveries cross; both folds land on the same state,
	/// in the same event order, with every sale in both logs.
	#[test]
	fn two_boxes_converge_whatever_the_order() {
		let (_dir_a, mut a) = box_at("converge_a");
		let (_dir_b, mut b) = box_at("converge_b");
		a.push((EventType::Stocked, [(55, 4)]).into(), "anna")
			.unwrap();
		a.push((EventType::Order { order_id: 1 }, [(55, 1)]).into(), "anna")
			.unwrap();
		b.push((EventType::Stocked, [(55, 2)]).into(), "bob")
			.unwrap();
		b.push((EventType::Lost, [(55, 1)]).into(), "bob").unwrap();

		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		let b_to_a = union(&b.spine().unwrap(), &a.spine().unwrap());
		assert_eq!(b.absorb_facts(&a_to_b).unwrap(), 2);
		assert_eq!(a.absorb_facts(&b_to_a).unwrap(), 2);

		assert_eq!(canonical(&a), canonical(&b), "one fold, two boxes");
		assert_eq!(
			a.spine().unwrap().facts().len(),
			4,
			"the union kept every event"
		);
		assert_eq!(a.stock.get(&55), Some(&4), "4 stocked + 2 - 1 - 1");
		assert_eq!(a.shortfall().len(), 0, "nobody sold what nobody had");

		// A replay is a no-op: the ids are the facts' identities.
		let before = canonical(&a);
		let log = a.spine().unwrap().facts().len();
		assert_eq!(a.absorb_facts(&b_to_a).unwrap(), 0);
		assert_eq!(a.spine().unwrap().facts().len(), log);
		assert_eq!(canonical(&a), before);
	}

	/// Concurrent `ProductSet`s pick one winner deterministically; a
	/// tombstone beats an older set, and a newer set revives the id. Both
	/// boxes agree at every step.
	#[test]
	fn products_are_last_writer_wins_with_tombstones() {
		let id: ItemId = 42u32.into();
		let (_dir_a, mut a) = box_at("product_a");
		let (_dir_b, mut b) = box_at("product_b");
		a.set_product(product(42, "Widget"), "anna");
		b.set_product(product(42, "Gadget"), "bob");

		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		let b_to_a = union(&b.spine().unwrap(), &a.spine().unwrap());
		assert_eq!(b.absorb_facts(&a_to_b).unwrap(), 1);
		assert_eq!(a.absorb_facts(&b_to_a).unwrap(), 1);
		assert_eq!(canonical(&a), canonical(&b), "one winner, both boxes");
		assert_eq!(
			name_of(&a, id),
			"Gadget",
			"the same counter, the greater author wins"
		);

		// The tombstone is a fact: anna's next word about the id.
		a.del_product(id, "anna");
		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		let b_to_a = union(&b.spine().unwrap(), &a.spine().unwrap());
		b.absorb_facts(&a_to_b).unwrap();
		a.absorb_facts(&b_to_a).unwrap();
		assert_eq!(canonical(&a), canonical(&b));
		assert!(
			a.get_product(id).is_none() && b.get_product(id).is_none(),
			"the tombstone beats the older set"
		);

		// A newer set revives the id — a delete is a word, not an absence.
		b.set_product(product(42, "Widget v2"), "bob");
		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		let b_to_a = union(&b.spine().unwrap(), &a.spine().unwrap());
		b.absorb_facts(&a_to_b).unwrap();
		a.absorb_facts(&b_to_a).unwrap();
		assert_eq!(canonical(&a), canonical(&b), "one revival, both boxes");
		assert_eq!(name_of(&a, id), "Widget v2");
	}

	/// **A partitioned oversell is a sentence, not a refusal.** The one unit
	/// was in both boxes' stock when they parted; each sold it. The union
	/// lands both sales (nothing dropped), clamps the second at zero, and
	/// names one shortfall on both boxes.
	#[test]
	fn a_partitioned_oversell_folds_to_one_clamped_named_shortfall() {
		let item: ItemId = 55u32.into();
		let (_dir_a, mut a) = box_at("oversell_a");
		let (_dir_b, mut b) = box_at("oversell_b");
		a.push((EventType::Stocked, [(55, 1)]).into(), "anna")
			.unwrap();

		// The one unit reaches b before the partition.
		let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
		assert_eq!(b.absorb_facts(&facts).unwrap(), 1);
		assert_eq!(b.stock.get(&55), Some(&1));

		// Both sell it while parted.
		a.push((EventType::Order { order_id: 1 }, [(55, 1)]).into(), "anna")
			.unwrap();
		b.push((EventType::Order { order_id: 1 }, [(55, 1)]).into(), "bob")
			.unwrap();
		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		let b_to_a = union(&b.spine().unwrap(), &a.spine().unwrap());
		b.absorb_facts(&a_to_b).unwrap();
		a.absorb_facts(&b_to_a).unwrap();

		assert_eq!(canonical(&a), canonical(&b), "one fold, two boxes");
		assert_eq!(a.events.len(), 3, "both sales landed — nothing was dropped");
		assert_eq!(a.stock.get(&55), Some(&0), "the stock clamped at zero");
		assert_eq!(a.shortfall().get(&item), Some(&1), "and the miss is named");
		assert_eq!(b.shortfall().get(&item), Some(&1));
	}

	/// A box with no spine cannot fold: the refusal is a sentence, not a
	/// silent no-op.
	#[test]
	fn a_box_with_no_spine_doesnt_fold() {
		let mut store = Store::default();
		assert!(
			store.absorb_facts(&[]).is_err(),
			"no spine, so nowhere to land the facts"
		);
	}
}
