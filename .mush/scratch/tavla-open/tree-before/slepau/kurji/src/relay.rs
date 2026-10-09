//! **kurji's end of the union verb** — where another box's facts become
//! this box's log (`docs/replication.md`, "Facts and union", the facts face;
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

use crate::db::{
	DB,
	spine::{KurjiSchema, Spine, Stamped},
};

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

impl FactsFace for Relay {
	type Schema = KurjiSchema;

	fn spine(&self) -> Option<Arc<Spine>> { self.db.rlock().spine() }

	fn landed(&self, facts: &[Fact<Stamped>]) -> Result<usize, String> {
		self.db.wlock().absorb_facts(facts)
	}

	fn fanout(&self) -> &ResourceSender { &self.tx_resource }

	const SERVICE: &'static str = "kurji";
	const PING: &'static str = "media";
}

impl Intake for Relay {
	/// The fold-lane answer to the union verb's offer question: does this
	/// log already hold `(user, op)`? The same lookup [`Intake::facts_held`]
	/// answers in bulk.
	fn seen(&self, user: &str, op: &str) -> bool { FactsFace::has_fact(self, user, op) }

	/// **Not a shape kurji has.** A carried entry is a client journal's
	/// write — chunk's `chunks/<id>/value` — and kurji's writes are HTTP
	/// doors, none of them journaled by a client. A mailbox-lane cargo for
	/// the media dataset would have to be something this box cannot name,
	/// and no record makes that nameable — `Invalid`, not `Refused`: this
	/// will refuse identically on every round (`Intake::take`'s own split).
	fn take(
		&self,
		from: &str,
		user: &str,
		entry: &Entry,
	) -> Result<Took, common::error::Error> {
		let _ = entry;
		Err(common::error::Error::invalid(format!(
			"{from} carried {user}'s write to kurji, but kurji folds facts — it \
			 takes no carried entries."
		)))
	}

	/// The facts half is [`common::node::FactsFace`]'s, forwarded whole —
	/// only the entry lane is kurji's own.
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
		path::Path,
		sync::{Arc, RwLock},
	};

	use common::{socket::ResourceMessage, test_env::TmpDir};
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
