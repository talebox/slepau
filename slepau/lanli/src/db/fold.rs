//! **lanli's fold** — a set of facts to state, with no dependence on
//! arrival order, wall time, or local history (`docs/replication.md`,
//! "The engine"; `docs/family_services.md`, lanli).
//!
//! Five registers, one merge rule:
//!
//! | register | key | the fact |
//! |---|---|---|
//! | facts | b3 | [`Op::FactSet`] |
//! | judgments | input hash | [`Op::JudgmentCached`] |
//! | told | the row's own id | [`Op::ToldSet`] / [`Op::ToldUnset`] |
//! | answers | group id | [`Op::AnswerSet`] |
//! | profile | note id | [`Op::ProfileSet`] / [`Op::ProfileUnset`] |
//!
//! Every write is a register move, **last writer wins by `(counter,
//! author, op_id)`** — the counter is the author's own ordinal, the
//! author's name breaks its ties, and the op's content-addressed id breaks
//! the tie two boxes minting one counter for one author can still leave.
//! No wall clock ever decides a merge.
//!
//! **ToldUnset and ProfileUnset are tombstones**, and a later set under
//! the same id revives — "later" meaning a higher counter, per the rule
//! above, never an arrival. The other three registers have no unset in
//! the vocabulary on purpose: a fact row is the sweep's derivation of
//! content kurji holds, a judgment is a cache (a `JudgmentCached` whose
//! fact set has since moved is still a row — the sweep re-derives only
//! what it must), and no door deletes an answer.
//!
//! **Vectors are never facts.** The f16 sidecar is derived and stays
//! where the bytes are; a replica re-embeds or reads numbers. The leases,
//! the re-judgment memory (`judged`) and every facet are runtime or
//! derived state the spine carries or rebuilds, never a fact in the log.

use std::collections::BTreeSet;

use common::spine::{Fact, Fold};

use super::{
	DBData,
	spine::{LanliSchema, Op, Stamped},
};

/// **The op's stable name under its author** — the canonical bytes
/// hashed, auth's, progra's and zarci's spelling. `(author, op_id)` is the
/// fact's whole identity, and the counter rides inside the hash, so two
/// structurally identical rows minted at different counters stay two
/// facts.
pub fn op_id(op: &Stamped) -> String {
	blake3::hash(&serde_json::to_vec(op).expect("a lanli op is JSON"))
		.to_hex()
		.to_string()
}

impl Fold for LanliSchema {
	fn op_id(op: &Self::Op) -> String { crate::db::fold::op_id(op) }

	fn fold(facts: &[Fact<Self::Op>]) -> Self::Data { fold_lanli(facts) }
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

/// **The fold itself.** Dedupe by `(author, op_id)` — the spine hands a
/// deduped slice, but the fold's contract is the set — then apply in
/// canonical `(counter, author, op_id)` order, so the last write wins
/// deterministically.
pub fn fold_lanli(facts: &[Fact<Stamped>]) -> DBData {
	let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
	let mut keyed: Vec<(Order, &Fact<Stamped>)> = Vec::new();
	for fact in facts {
		let id = op_id(&fact.op);
		if seen.insert((fact.author.clone(), id.clone())) {
			keyed.push((
				Order {
					counter: fact.op.counter,
					author: fact.author.clone(),
					op: id,
				},
				fact,
			));
		}
	}
	keyed.sort_by(|a, b| a.0.cmp(&b.0));

	let mut data = DBData::default();
	for (_, fact) in keyed {
		land(&mut data, &fact.op.op);
	}
	data
}

/// One op onto the register it names — the fold's only state transition.
fn land(data: &mut DBData, op: &Op) {
	match op {
		Op::FactSet { b3, facts } => {
			data.facts.insert(b3.clone(), facts.clone());
		},
		Op::JudgmentCached { key, judgment } => {
			data.judgments.insert(key.clone(), judgment.clone());
		},
		Op::ToldSet { told } => {
			data.told.insert(told.id.clone(), told.clone());
		},
		Op::ToldUnset { id } => {
			data.told.remove(id);
		},
		Op::AnswerSet { key, answer } => {
			data.answers.insert(key.clone(), answer.clone());
		},
		Op::ProfileSet { key, note } => {
			data.profile.insert(key.clone(), note.clone());
		},
		Op::ProfileUnset { key } => {
			data.profile.remove(key);
		},
	}
}

#[cfg(test)]
mod tests {
	use smuni::judgment::Judgment;

	use super::*;
	use crate::{
		db::{Facts, GroupAnswer, b3},
		profile::ProfileNote,
		told::Told,
	};

	fn fact(author: &str, counter: u64, op: Op) -> Fact<Stamped> {
		Fact::new(author, Stamped::new(counter, op))
	}

	fn told(id: &str, text: &str) -> Told {
		Told {
			id: id.into(),
			text: text.into(),
			by: "anna".into(),
			..Default::default()
		}
	}

	fn state(facts: &[Fact<Stamped>]) -> serde_json::Value {
		serde_json::to_value(fold_lanli(facts)).unwrap()
	}

	/// The fold's contract is the *set*: a slice in any order, with a torn
	/// duplicate, folds to one state. The two-box test in `db::union` is
	/// the same property with real spines under it.
	#[test]
	fn the_fold_is_a_function_of_the_set_not_the_slice() {
		let set = vec![
			fact("bob", 3, Op::ToldSet {
				told: told("t1", "bob's word"),
			}),
			fact("anna", 1, Op::FactSet {
				b3: b3("aa"),
				facts: Facts {
					kind: "image".into(),
					name: "lake.jpg".into(),
					..Default::default()
				},
			}),
			fact("anna", 2, Op::ToldSet {
				told: told("t1", "anna's word"),
			}),
		];
		let forward = state(&set);
		let mut reversed = set.clone();
		reversed.reverse();
		reversed.push(set[0].clone()); // a torn cargo re-offers one fact
		assert_eq!(state(&reversed), forward, "one set, one state");
		assert_eq!(
			forward["told"]["t1"]["text"], "bob's word",
			"the highest counter's word stands"
		);
	}

	/// A judgment is last-writer-wins per key by `(counter, author)`: two
	/// boxes judging one input concurrently converge on one row, whichever
	/// order the facts arrive.
	#[test]
	fn concurrent_judgments_converge_on_one_row() {
		let a = fact("anna", 4, Op::JudgmentCached {
			key: b3("kk"),
			judgment: Judgment {
				output: serde_json::json!({ "caption": "anna's look" }),
				..Default::default()
			},
		});
		let b = fact("bob", 4, Op::JudgmentCached {
			key: b3("kk"),
			judgment: Judgment {
				output: serde_json::json!({ "caption": "bob's look" }),
				..Default::default()
			},
		});
		let one = state(&[a.clone(), b.clone()]);
		let other = state(&[b, a]);
		assert_eq!(one, other, "one fold, two arrival orders");
		assert_eq!(one["judgments"].as_object().unwrap().len(), 1);
	}

	/// An untell tombstones its id, and a later set under the same id
	/// revives it — a set ordered before the unset does not.
	#[test]
	fn an_untell_tombstones_and_a_later_set_revives() {
		let set = |counter| {
			fact("anna", counter, Op::ToldSet {
				told: told("t1", "still here"),
			})
		};
		let unset = |counter| fact("anna", counter, Op::ToldUnset { id: "t1".into() });

		let gone = state(&[set(1), unset(2)]);
		assert!(gone["told"]["t1"].is_null(), "the tombstone stands");

		let back = state(&[set(1), unset(2), set(3)]);
		assert_eq!(
			back["told"]["t1"]["text"], "still here",
			"a later word revives"
		);

		let before = state(&[unset(2), set(1)]);
		assert!(before["told"]["t1"].is_null(), "a lower counter cannot");
	}

	/// The profile's delete is a tombstone like told's, and the answer
	/// register has no unset at all.
	#[test]
	fn a_profile_unset_tombstones_too() {
		let note = ProfileNote {
			id: "p1".into(),
			text: "date day-first".into(),
			by: "anna".into(),
			when: 3,
		};
		let data = fold_lanli(&[
			fact("anna", 1, Op::ProfileSet {
				key: "p1".into(),
				note: note.clone(),
			}),
			fact("anna", 2, Op::AnswerSet {
				key: "hosts/pics".into(),
				answer: GroupAnswer {
					text: "left alone".into(),
					..Default::default()
				},
			}),
			fact("anna", 3, Op::ProfileUnset { key: "p1".into() }),
		]);
		assert!(data.profile.is_empty());
		assert_eq!(data.answers["hosts/pics"].text, "left alone");
	}

	/// The op's bytes are its identity: the same op at two counters is two
	/// facts, and a fact's id is stable across serialization.
	#[test]
	fn the_same_op_at_two_counters_is_two_facts() {
		let one = fact("anna", 1, Op::ToldUnset { id: "t1".into() });
		let two = fact("anna", 2, Op::ToldUnset { id: "t1".into() });
		assert_ne!(op_id(&one.op), op_id(&two.op));
		let round = serde_json::from_str(&serde_json::to_string(&one.op).unwrap()).unwrap();
		assert_eq!(op_id(&round), op_id(&one.op));
	}

	/// `FactSet` rows are registers too: a later sweep wins, and the map is
	/// keyed once per content.
	#[test]
	fn a_healed_fact_row_is_one_register() {
		let row = |name: &str| Facts {
			kind: "image".into(),
			name: name.into(),
			..Default::default()
		};
		let data = fold_lanli(&[
			fact("lanli", 1, Op::FactSet {
				b3: b3("aa"),
				facts: row("lake.jpg"),
			}),
			fact("lanli", 2, Op::FactSet {
				b3: b3("aa"),
				facts: row("lake (1).jpg"),
			}),
		]);
		assert_eq!(data.facts.len(), 1);
		assert_eq!(data.facts[&b3("aa")].name, "lake (1).jpg");
	}
}
