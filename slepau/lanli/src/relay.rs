//! **lanli's end of the union verb** — where another box's facts become
//! this box's log (`docs/family_cutover.md` §3, the facts face).
//!
//! This is [`common::node::Intake`] for lanli: the node's door offers this
//! box's log ([`Relay::facts_held`]), hands each wanted fact on as JSON
//! ([`Relay::facts_cargo`]), and lands a cargo through
//! [`Relay::adopt_facts`] — parse, verify the proving box, adopt, fold and
//! materialize in one transaction, then swap the in-memory DB for what the
//! rows now say. A malformed or forged fact refuses the whole cargo; the
//! carrier keeps every one of them, the loud direction promise 2 wants.
//!
//! There is no entry-shaped door here. A carried [`Entry`] is a client
//! journal's write, and no client journals lanli — everything crosses on
//! the fact lane, told included (`crate::told`'s writes mint `ToldSet`
//! facts). So [`Relay::take`] refuses, out loud, rather than pretending a
//! shape this service has never had.

use client::{
	journal::Entry,
	union::{Held, Took},
};
use common::{
	node::{Intake, Plane},
	socket::{ResourceMessage, ResourceSender},
	spine::Fact,
	utils::{LockRecover, LockedAtomic},
};

use crate::db::{self, spine::Stamped};

/// The registers' facts face, holding exactly what an adoption needs: the
/// `DB` the fold lands in, and the fanout the rest of the box reads its
/// result off.
pub struct Relay {
	db: LockedAtomic<db::DB>,
	tx_resource: ResourceSender,
}

impl Relay {
	pub fn new(db: LockedAtomic<db::DB>, tx_resource: ResourceSender) -> Self {
		Self { db, tx_resource }
	}
}

impl Intake for Relay {
	/// The fold-lane answer to the union verb's offer question: does this
	/// log already hold `(user, op)`? The same lookup [`Intake::facts_held`]
	/// answers in bulk.
	fn seen(&self, user: &str, op: &str) -> bool {
		self
			.db
			.rlock()
			.spine()
			.is_some_and(|spine| spine.has_fact(user, op))
	}

	/// **Not a shape lanli has.** A carried entry is a client journal's
	/// write; lanli's doors are HTTP, and every one of its writes is a fact.
	/// A mailbox-lane cargo for this dataset would have to be something this
	/// box cannot name, so it is refused with the sentence that says so.
	fn take(
		&self,
		from: &str,
		user: &str,
		entry: &Entry,
	) -> Result<Took, common::error::Error> {
		let _ = entry;
		Err(common::error::Error::refused(format!(
			"{from} carried {user}'s write to lanli, but lanli folds facts — it \
			 takes no carried entries."
		)))
	}

	/// The whole log, as union names. `None` is "this box has no spine and
	/// can't fold" — the only shape that gets one, so `Some(vec![])` stays
	/// what it means: a real log with nothing in it yet.
	fn facts_held(&self) -> Option<Vec<Held>> { Some(self.db.rlock().spine()?.held()) }

	/// The facts `want` names, as JSON `Fact<Stamped>` values — the
	/// carriage half. A fact that doesn't serialize drops the whole answer
	/// rather than riding half-formed: the caller keeps every one it already
	/// had and asks again next tick.
	fn facts_cargo(&self, want: &[Held]) -> Option<Vec<serde_json::Value>> {
		let spine = self.db.rlock().spine()?;
		spine
			.cargo(want)
			.into_iter()
			.map(|fact| serde_json::to_value(fact).ok())
			.collect()
	}

	/// **Parse, verify, adopt, fold, materialize** — the receiver's one call
	/// for a whole cargo, refused whole when anything in it is wrong.
	fn adopt_facts(
		&self,
		facts: &[serde_json::Value],
	) -> Result<usize, common::error::Error> {
		if facts.is_empty() {
			return Ok(0);
		}
		// Parse and verify the whole cargo before a single row is written: a
		// malformed or forged fact refuses the cargo, not just itself.
		let mut cargo = Vec::with_capacity(facts.len());
		for value in facts {
			let fact: Fact<Stamped> = serde_json::from_value(value.clone()).map_err(|err| {
				common::error::Error::invalid(format!(
					"A fact for lanli's spine didn't parse: {err}"
				))
			})?;
			if let Some(proof) = &fact.proof {
				// The proof covers the fact's own author and op; a carrier
				// that relabelled either one is refused here, before the
				// spine hears of it.
				proof
					.verify(&fact.author, &fact.op)
					.map_err(common::error::Error::invalid)?;
				// Enrollment is the record's question, and only a record can
				// answer it: a box with no doc in force — or no plane at all
				// — cannot say who may sign, and guessing yes is the one
				// answer that would take a stranger's fact.
				let enrolled = Plane::current()
					.and_then(|plane| plane.doc())
					.is_some_and(|doc| doc.node_by_key(&proof.node).is_some());
				if !enrolled {
					return Err(common::error::Error::refused(
						"A fact's proof names a box this record doesn't enroll.",
					));
				}
			}
			cargo.push(fact);
		}

		// One guard for the whole adoption: a door write that slipped
		// between the transaction and the state swap would otherwise be
		// overwritten by the swap. The parse above needs no guard.
		let mut guard = self.db.wlock();
		if guard.spine().is_none() {
			return Err(common::error::Error::refused(
				"This box has no spine, so there is nowhere to fold those facts.",
			));
		}
		let landed = guard
			.absorb_facts(&cargo)
			.map_err(common::error::Error::invalid)?;
		if landed == 0 {
			// A replay: nothing new to read back and nobody to tell.
			return Ok(0);
		}
		drop(guard);
		// One ping for the whole cargo: the views that re-request off it see
		// everything the transaction landed, and a replay returned above.
		let _ = self.tx_resource.send(ResourceMessage::from("facets"));
		Ok(landed)
	}
}

#[cfg(test)]
mod tests {
	use std::{
		collections::BTreeMap,
		path::Path,
		sync::{Arc, RwLock},
	};

	use common::test_env::TmpDir;
	use tokio::sync::broadcast;

	use super::*;
	use crate::db::{
		DB, Facts, b3,
		spine::{Op, Spine, load},
	};

	fn tmp(test: &str) -> TmpDir { TmpDir::new("lanli_relay", test) }

	fn spine_at(dir: &Path) -> Spine { Spine::open(&dir.join("lanli.spine.redb")).unwrap() }

	/// A DB with a spine attached, its facts face registered on the channel
	/// under test — the shape a boot builds. The spine is keyless by
	/// construction (`Spine::open` + `load`, not `adopt`), so these tests
	/// need no node key and no placement record: the receiver's enrollment
	/// gate is production's, and its own cells drive it.
	fn boxed(test: &str) -> (TmpDir, Relay, broadcast::Receiver<ResourceMessage>) {
		let dir = tmp(test);
		let spine = spine_at(&dir);
		spine.import(&crate::db::DBData::default()).unwrap();
		let db = load(spine);
		let (tx, rx) = broadcast::channel(8);
		let relay = Relay::new(Arc::new(RwLock::new(db)), tx);
		(dir, relay, rx)
	}

	fn photo(owner: &str, name: &str, media: &str) -> Facts {
		Facts {
			kind: "image".into(),
			name: name.into(),
			media: media.into(),
			owners: [owner.to_string()].into(),
			..Default::default()
		}
	}

	/// A box with no spine folds nothing, and says so instead of pretending.
	#[test]
	fn a_box_with_no_spine_doesnt_fold() {
		let (tx, _rx) = broadcast::channel(4);
		let relay = Relay::new(Arc::new(RwLock::new(DB::default())), tx);
		assert_eq!(relay.facts_held(), None);
		assert_eq!(relay.facts_cargo(&[]), None);

		let fact = Fact::new(
			"lanli",
			Stamped::new(1, Op::FactSet {
				b3: b3("aa"),
				facts: photo("anna", "a.jpg", "id_a"),
			}),
		);
		let json = serde_json::to_value(fact).unwrap();
		assert!(relay.adopt_facts(&[json]).is_err(), "nowhere to fold into");
	}

	/// The face speaks the wire's JSON both ways: one box's log is offered,
	/// carried, parsed and landed at the other — one ping for the cargo,
	/// and a replay lands nothing.
	#[test]
	fn the_facts_face_speaks_json_and_lands_a_cargo() {
		let (_dir_a, a, _rx_a) = boxed("relay_a");
		let (_dir_b, b, mut rx_b) = boxed("relay_b");
		{
			let mut db = a.db.wlock();
			db.absorb_sweep(
				BTreeMap::from([(b3("aa"), photo("anna", "a.jpg", "id_a"))]),
				BTreeMap::new(),
			);
			db.tell("anna", &[b3("aa")], "the lake", 7).unwrap();
		}

		let held = a.facts_held().unwrap();
		assert_eq!(held.len(), 2, "one fact row, one told row");
		let cargo = a.facts_cargo(&held).unwrap();
		assert_eq!(cargo.len(), 2, "the cargo answers the want");
		assert!(
			cargo[1]["op"]["op"] == "told_set",
			"the body rides whole: {:?}",
			cargo[1]
		);

		assert_eq!(b.adopt_facts(&cargo).unwrap(), 2);
		assert!(rx_b.try_recv().is_ok(), "one ping after the cargo landed");
		assert_eq!(
			b.facts_held().unwrap(),
			a.facts_held().unwrap(),
			"both boxes hold the same log"
		);
		assert_eq!(
			b.db.rlock().told_len(),
			1,
			"the told row is readable at the receiver"
		);

		assert_eq!(b.adopt_facts(&cargo).unwrap(), 0, "a replay lands nothing");
		assert!(rx_b.try_recv().is_err(), "and pings nobody");
	}

	/// `take` refuses the entry lane out loud — lanli has never had one.
	#[test]
	fn a_carried_entry_is_refused_by_name() {
		let (_dir, relay, _rx) = boxed("relay_take");
		let entry = Entry {
			resource: "told".into(),
			..Default::default()
		};
		let why = relay.take("peer", "anna", &entry).unwrap_err();
		assert!(
			format!("{why}").contains("folds facts"),
			"the refusal names the lane: {why}"
		);
	}
}
