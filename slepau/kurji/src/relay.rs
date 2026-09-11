//! **kurji's end of the union verb** — where another box's facts become
//! this box's log (`docs/family_cutover.md` §3, the facts face;
//! `docs/family_services.md`, "kurji — records are facts, bytes are
//! blobs").
//!
//! This is [`common::node::Intake`] for kurji: the node's door offers this
//! box's log ([`Relay::facts_held`]), hands each wanted fact on as JSON
//! ([`Relay::facts_cargo`]), and lands a cargo through
//! [`Relay::adopt_facts`] — parse, verify the proving box, adopt, fold and
//! materialize in one transaction, then swap the in-memory DB for what the
//! rows now say. A malformed or forged fact refuses the whole cargo; the
//! carrier keeps every one of them, the loud direction promise 2 wants.
//!
//! There is no entry-shaped door here. Kurji's writes are HTTP doors — an
//! upload, a patch, a claim, a tree op — and no client journals media
//! records, so [`Relay::take`] refuses the mailbox lane out loud rather
//! than pretending a shape this service has never had.
//!
//! **This face moves no bytes.** A record is a fact and its original is a
//! blob; the blob plane's placement, claims and 307-to-a-holder are a
//! separate slice (`docs/family_services.md`, "The bytes half"). A box
//! that folds a fact before holding its bytes answers what it has and
//! waits for the rest.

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

use crate::db::{DB, spine::Stamped};

/// The corpus's facts face, holding exactly what an adoption needs: the
/// `DB` the fold lands in, and the fanout the rest of the box reads its
/// result off.
pub struct Relay {
	db: LockedAtomic<DB>,
	tx_resource: ResourceSender,
}

impl Relay {
	pub fn new(db: LockedAtomic<DB>, tx_resource: ResourceSender) -> Self {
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

	/// **Not a shape kurji has.** A carried entry is a client journal's
	/// write — chunk's `chunks/<id>/value` — and kurji's writes are HTTP
	/// doors, none of them journaled by a client. A mailbox-lane cargo for
	/// the media dataset would have to be something this box cannot name,
	/// so it is refused with the sentence that says so.
	fn take(
		&self,
		from: &str,
		user: &str,
		entry: &Entry,
	) -> Result<Took, common::error::Error> {
		let _ = entry;
		Err(common::error::Error::refused(format!(
			"{from} carried {user}'s write to kurji, but kurji folds facts — it \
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
					"A fact for kurji's spine didn't parse: {err}"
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

		// One guard for the whole adoption: a door's write that slipped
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
		let _ = self.tx_resource.send(ResourceMessage::from("media"));
		Ok(landed)
	}
}

#[cfg(test)]
mod tests {
	use std::{
		path::Path,
		sync::{Arc, RwLock},
	};

	use common::test_env::TmpDir;
	use tokio::sync::broadcast;

	use super::*;
	use crate::db::{
		Media,
		def::DBData,
		meta::{BlobHash, FileMeta},
		oplog::Op,
		spine::{Spine, load},
	};

	fn tmp(test: &str) -> TmpDir { TmpDir::new("kurji_relay", test) }

	fn spine_at(dir: &Path) -> Spine { Spine::open(&dir.join("spine.redb")).unwrap() }

	/// A DB with a spine attached, its facts face registered on the channel
	/// under test — the shape a boot builds. The spine is keyless by
	/// construction (`Spine::open` + `import` + `load`, not `adopt`), so these
	/// tests need no node key and no placement record: a signed fact would
	/// meet the receiver's enrollment gate, which production owns and its own
	/// cells drive.
	fn boxed(test: &str) -> (TmpDir, Relay, broadcast::Receiver<ResourceMessage>) {
		let dir = tmp(test);
		let spine = spine_at(&dir);
		spine.import(&DBData::default()).unwrap();
		let db = load(spine);
		let (tx, rx) = broadcast::channel(8);
		let relay = Relay::new(Arc::new(RwLock::new(db)), tx);
		(dir, relay, rx)
	}

	/// A box with no spine folds nothing, and says so instead of pretending.
	#[test]
	fn a_box_with_no_spine_doesnt_fold() {
		let (tx, _rx) = broadcast::channel(4);
		let relay = Relay::new(Arc::new(RwLock::new(DB::default())), tx);
		assert_eq!(relay.facts_held(), None);
		assert_eq!(relay.facts_cargo(&[]), None);

		let fact = Fact::new("anna", Stamped::new(1, Op::MediaDel { id: 7u64.into() }));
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
			let bytes = b"one little picture";
			let mut meta = FileMeta::from(&bytes.to_vec());
			meta.set_b3(BlobHash::from(blake3::hash(bytes)));
			let id = db.id_for_hash(meta.b3().as_ref().unwrap()).unwrap();
			db.add(
				Media {
					id,
					name: "one.jpg".into(),
					meta,
					..Default::default()
				},
				"anna".into(),
			);
		}

		let held = a.facts_held().unwrap();
		assert_eq!(held.len(), 1, "one record is one fact");
		let cargo = a.facts_cargo(&held).unwrap();
		assert_eq!(cargo.len(), 1, "the cargo answers the want");
		assert!(cargo[0]["op"]["op"] == "media_add", "the body rides whole");

		assert_eq!(b.adopt_facts(&cargo).unwrap(), 1);
		assert!(rx_b.try_recv().is_ok(), "one ping after the cargo landed");
		assert_eq!(
			b.facts_held().unwrap(),
			a.facts_held().unwrap(),
			"both boxes hold the same log"
		);

		assert_eq!(b.adopt_facts(&cargo).unwrap(), 0, "a replay lands nothing");
		assert!(rx_b.try_recv().is_err(), "and pings nobody");
	}

	/// A malformed fact refuses the whole cargo — nothing lands, not even the
	/// good fact that rode beside it (the loud direction promise 2 wants).
	#[test]
	fn a_malformed_fact_refuses_the_whole_cargo() {
		let (_dir_a, a, _rx_a) = boxed("malformed_a");
		let (_dir_b, b, mut rx_b) = boxed("malformed_b");
		{
			let mut db = a.db.wlock();
			let bytes = b"a good picture";
			let mut meta = FileMeta::from(&bytes.to_vec());
			meta.set_b3(BlobHash::from(blake3::hash(bytes)));
			let id = db.id_for_hash(meta.b3().as_ref().unwrap()).unwrap();
			db.add(
				Media {
					id,
					name: "good.jpg".into(),
					meta,
					..Default::default()
				},
				"anna".into(),
			);
		}
		let good = a.facts_cargo(&a.facts_held().unwrap()).unwrap();
		let mut cargo = good.clone();
		cargo.push(serde_json::json!({
			"author": "mallory",
			"op": { "op": "media_del", "id": "not-a-proquint" }
		}));

		assert!(b.adopt_facts(&cargo).is_err());
		assert_eq!(b.facts_held().unwrap(), Vec::new(), "nothing landed");
		assert!(rx_b.try_recv().is_err(), "and nobody was told");

		// The good fact alone still lands.
		assert_eq!(b.adopt_facts(&good).unwrap(), 1);
		assert!(rx_b.try_recv().is_ok());
	}
}
