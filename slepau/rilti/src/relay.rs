//! **rilti's end of the union verb** — where another member box's plays
//! become this box's log (`docs/replication.md`, "Facts and union", the facts
//! face; `docs/rilti.md` §1).
//!
//! This is [`common::node::Intake`] for rilti: the node's door offers this
//! box's log ([`Relay::facts_held`]), hands each wanted fact on as JSON
//! ([`Relay::facts_cargo`]), and lands a cargo through
//! [`Relay::adopt_facts`] — parse, verify the proving box, adopt and fold in
//! one redb transaction. A malformed or forged fact refuses the whole cargo;
//! the carrier keeps every one of them, the loud direction promise 2 wants.
//!
//! There is no entry-shaped door here: a carried [`Entry`] is a client
//! journal's write, and rilti's writes are its one HTTP door (`POST
//! /rilti/played`) — no client journals a play — so [`Relay::take`] refuses
//! the mailbox lane out loud, as kurji's and tavla's do.
//!
//! **Nothing materializes.** The log is the state ([`crate::spine`]), so a
//! landed cargo changes nothing but the log itself, and the next read folds
//! it.

use std::sync::Arc;

use client::{
	journal::Entry,
	union::{Held, Took},
};
use common::{
	error::Error,
	node::{FactsFace, Intake},
	socket::ResourceSender,
	spine::Fact,
};

use crate::{
	play::Stamped,
	spine::{RiltiSchema, Spine},
};

/// The play log's facts face, holding exactly what an adoption needs.
pub struct Relay {
	spine: Arc<Spine>,
	tx: ResourceSender,
}

impl Relay {
	pub fn new(spine: Arc<Spine>, tx: ResourceSender) -> Self { Self { spine, tx } }
}

impl FactsFace for Relay {
	type Schema = RiltiSchema;

	fn spine(&self) -> Option<Arc<Spine>> { Some(self.spine.clone()) }

	fn landed(&self, facts: &[Fact<Stamped>]) -> Result<usize, String> {
		crate::spine::adopt_facts(&self.spine, facts)
	}

	fn fanout(&self) -> &ResourceSender { &self.tx }

	const SERVICE: &'static str = "rilti";
	const PING: &'static str = "history";
}

impl Intake for Relay {
	/// The fold-lane answer to the union verb's offer question: does this
	/// log already hold `(user, op)`? The same lookup
	/// [`Intake::facts_held`] answers in bulk.
	fn seen(&self, user: &str, op: &str) -> bool { FactsFace::has_fact(self, user, op) }

	/// **Not a shape rilti has.** A carried entry is a client journal's write
	/// and rilti's one write is an HTTP door, so no record makes a
	/// rilti-shaped entry nameable — `Invalid`, not `Refused`: this refuses
	/// identically on every round (`Intake::take`'s own split).
	fn take(&self, from: &str, user: &str, entry: &Entry) -> Result<Took, Error> {
		let _ = entry;
		Err(Error::invalid(format!(
			"{from} carried {user}'s write to rilti, but rilti folds plays — it \
			 takes no carried entries."
		)))
	}

	/// The facts half is [`common::node::FactsFace`]'s, forwarded whole —
	/// only the entry lane is rilti's own.
	fn facts_held(&self) -> Option<Vec<Held>> { FactsFace::held(self) }

	fn facts_cargo(&self, want: &[Held]) -> Option<Vec<serde_json::Value>> {
		FactsFace::cargo(self, want)
	}

	fn adopt_facts(&self, facts: &[serde_json::Value]) -> Result<usize, Error> {
		FactsFace::adopt(self, facts)
	}
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;
	use tokio::sync::broadcast;

	use super::*;
	use crate::play::{Ended, Op};

	fn tmp(test: &str) -> TmpDir { TmpDir::new("rilti_relay", test) }

	fn boxed(
		test: &str,
	) -> (
		TmpDir,
		Relay,
		broadcast::Receiver<common::socket::ResourceMessage>,
	) {
		let dir = tmp(test);
		let spine = crate::spine::boot_at(&dir.join("rilti.spine.redb"));
		let (tx, rx) = broadcast::channel(8);
		(dir, Relay::new(spine, tx), rx)
	}

	/// The face speaks the wire's JSON both ways: one box's play is offered,
	/// carried, parsed and landed at the other — one ping for the cargo, and
	/// a replay lands nothing.
	#[test]
	fn a_play_carried_to_another_box_is_one_ping() {
		let (_dir_a, a, _rx_a) = boxed("relay_a");
		let (_dir_b, b, mut rx_b) = boxed("relay_b");

		let fact = Fact::new(
			"anna",
			Stamped::new(1, Op::Played {
				id: "babab_dabab".into(),
				at: 1_700_000_000,
				heard_ms: 213_000,
				ended: Ended::Done,
			}),
		);
		a.spine().unwrap().apply_facts(&[fact]).unwrap();

		let held = a.facts_held().unwrap();
		assert_eq!(held.len(), 1, "one play is one fact");
		let cargo = a.facts_cargo(&held).unwrap();
		assert!(cargo[0]["op"]["op"] == "played", "the body rides whole");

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
	/// good fact that rode beside it.
	#[test]
	fn a_malformed_fact_refuses_the_whole_cargo() {
		let (_dir_a, a, _rx_a) = boxed("malformed_a");
		let (_dir_b, b, mut rx_b) = boxed("malformed_b");
		a.spine()
			.unwrap()
			.apply_facts(&[Fact::new(
				"anna",
				Stamped::new(1, Op::Played {
					id: "one".into(),
					at: 1,
					heard_ms: 1,
					ended: Ended::Done,
				}),
			)])
			.unwrap();
		let good = a.facts_cargo(&a.facts_held().unwrap()).unwrap();
		let mut cargo = good.clone();
		cargo.push(serde_json::json!({
			"author": "mallory",
			"op": { "op": "played", "id": "x", "at": 1, "heard_ms": 1, "ended": "bogus" }
		}));

		assert!(b.adopt_facts(&cargo).is_err());
		assert_eq!(b.facts_held().unwrap(), Vec::new(), "nothing landed");
		assert!(rx_b.try_recv().is_err(), "and nobody was told");
	}
}
