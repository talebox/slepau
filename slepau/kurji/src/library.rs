//! **The library's facts face** — the union verb's end in the box that
//! holds the store (`docs/lanli_plan.md` §5.1; `docs/replication.md`,
//! "Facts and union").
//!
//! This is lanli's own `relay.rs`, moved here with the store it speaks for,
//! and the reason is one sentence: **whoever holds the fact log holds the
//! face.** [`FactsFace::spine`] must hand out the real
//! [`common::spine::Spine`], and lanli's process now holds a client handle,
//! which cannot answer one — a box whose facts face answered `None` would
//! silently stop folding the register. The union lane finds the log here
//! now, under lanli's service name, exactly as it found it in lanli's own
//! process before.
//!
//! The node's door offers this box's log ([`Relay::facts_held`]), hands
//! each wanted fact on as JSON ([`Relay::facts_cargo`]), and lands a cargo
//! through [`Relay::adopt_facts`] — parse, verify the proving box, adopt,
//! fold and materialize in one transaction, then swap the in-memory DB for
//! what the rows now say. A malformed or forged fact refuses the whole
//! cargo; the carrier keeps every one of them, the loud direction promise 2
//! wants.
//!
//! There is no entry-shaped door here. A carried [`Entry`] is a client
//! journal's write, and no client journals the library — everything crosses
//! on the fact lane, told included (`lanli::told`'s writes mint `ToldSet`
//! facts). So [`Relay::take`] refuses, out loud, rather than pretending a
//! shape this dataset has never had.

use std::sync::Arc;

use client::{
	journal::Entry,
	union::{Held, Took},
};
use common::{
	node::{FactsFace, Intake},
	socket::ResourceSender,
	spine::Fact,
	utils::{LockRecover, LockedAtomic},
};
use lanli::db::{
	self,
	spine::{LanliSchema, Stamped},
};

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

impl FactsFace for Relay {
	type Schema = LanliSchema;

	/// **The real spine**, which is only here because the store is
	/// (`lanli::db::spine::Spine::direct`). A handle at the door answers
	/// `None`, which is exactly why the face left lanli's process with the
	/// store.
	fn spine(&self) -> Option<Arc<common::spine::Spine<LanliSchema>>> {
		self.db.rlock().spine()?.direct()
	}

	fn landed(&self, facts: &[Fact<Stamped>]) -> Result<usize, String> {
		self.db.wlock().absorb_facts(facts)
	}

	fn fanout(&self) -> &ResourceSender { &self.tx_resource }

	const SERVICE: &'static str = "lanli";
	const PING: &'static str = "facets";
}

impl Intake for Relay {
	/// The fold-lane answer to the union verb's offer question: does this
	/// log already hold `(user, op)`? The same lookup [`Intake::facts_held`]
	/// answers in bulk.
	fn seen(&self, user: &str, op: &str) -> bool { FactsFace::has_fact(self, user, op) }

	/// **Not a shape this dataset has.** A carried entry is a client
	/// journal's write; the library's doors are HTTP, and every one of its
	/// writes is a fact. A mailbox-lane cargo for this dataset would have to
	/// be something this box cannot name, and no record makes that
	/// nameable — `Invalid`, not `Refused`: this will refuse identically on
	/// every round (`Intake::take`'s own split).
	fn take(
		&self,
		from: &str,
		user: &str,
		entry: &Entry,
	) -> Result<Took, common::error::Error> {
		let _ = entry;
		Err(common::error::Error::invalid(format!(
			"{from} carried {user}'s write to the library, but the library folds \
			 facts — it takes no carried entries."
		)))
	}

	/// The facts half is [`common::node::FactsFace`]'s, forwarded whole —
	/// only the entry lane is this dataset's own.
	fn facts_held(&self) -> Option<Vec<Held>> { FactsFace::held(self) }

	fn facts_cargo(&self, want: &[Held]) -> Option<Vec<serde_json::Value>> {
		FactsFace::cargo(self, want)
	}

	fn adopt_facts(
		&self,
		facts: &[serde_json::Value],
	) -> Result<usize, common::error::Error> {
		FactsFace::adopt(self, facts)
	}
}

#[cfg(test)]
mod tests {
	use std::{
		collections::BTreeMap,
		path::Path,
		sync::{Arc, RwLock},
	};

	use common::socket::ResourceMessage;
	use lanli::db::{
		B3, DB, DBData, Facts,
		spine::{Op, Spine, Stamped, load},
	};
	use tokio::sync::broadcast;

	use super::*;
	use crate::test_env::TmpDir;

	fn tmp(test: &str) -> TmpDir { TmpDir::new("kurji_library", test) }

	fn spine_at(dir: &Path) -> Spine { Spine::open(&dir.join("lanli.spine.redb")).unwrap() }

	/// A fixture hash from a stem — the shared one (`crate::test_env::b3`),
	/// which is lanli's own fixture spelling restated.
	fn b3(stem: &str) -> B3 { crate::test_env::b3(stem) }

	/// A DB with a spine attached, its facts face registered on the channel
	/// under test — the shape a boot builds. The spine is keyless by
	/// construction (`Spine::open` + `load`, not `adopt`), so these tests
	/// need no node key and no placement record: the receiver's enrollment
	/// gate is production's, and its own cells drive it.
	fn boxed(test: &str) -> (TmpDir, Relay, broadcast::Receiver<ResourceMessage>) {
		let dir = tmp(test);
		let spine = spine_at(&dir);
		spine.import(&DBData::default()).unwrap();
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

	/// `take` refuses the entry lane out loud — the library has never had
	/// one — with the kind a carrier can branch on: the shape will refuse
	/// identically forever, so it is `Invalid`, not a state that could turn.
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
		assert_eq!(
			why.kind(),
			common::error::Kind::Invalid,
			"the lane shape is forever: {why}"
		);
	}
}
