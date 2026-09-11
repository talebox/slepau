//! **progra's fold** — a set of facts to state, with no dependence on
//! arrival order, wall time, or local history (`docs/replication.md`,
//! "The engine"; `docs/family_services.md`, progra).
//!
//! A fact is one [`Stamped`] op under its author. Repos are a register per
//! derived id, last writer wins by `(counter, author, op_id)`; the register
//! moves whole (`refs` and the bundle pointer together). A push carries
//! `base`, the bundle it was made against: when that matches the standings
//! bundle it lands, and when it doesn't it is a **loser** — the fold keeps
//! the winner and names the loser in the register's `lost` list, because
//! the loser's bytes are anchored under its own hash and the person pulls
//! and re-pushes. Nothing silently dropped.
//!
//! **Opens are applied before pushes**, whichever way the counters order
//! them: a register has to exist before a word can stand on it, and an
//! author's counter is their own ordinal, not a clock — a fresh author's
//! push can carry a lower counter than the open it builds on.
//!
//! There is no tombstone: no door deletes a repo.

use std::collections::BTreeSet;

use common::spine::{Fact, Fold};

use super::{
	DB, LostPush, Repo,
	spine::{Op, PrograSchema, Stamped},
};

/// **The op's stable name under its author** — the canonical bytes hashed,
/// auth's and zarci's spelling. `(author, op_id)` is the fact's whole
/// identity, and the counter rides inside the hash, so two structurally
/// identical pushes at different counters stay two facts.
pub fn op_id(op: &Stamped) -> String {
	blake3::hash(&serde_json::to_vec(op).expect("a progra op is JSON"))
		.to_hex()
		.to_string()
}

impl Fold for PrograSchema {
	fn op_id(op: &Self::Op) -> String { crate::db::fold::op_id(op) }

	fn fold(facts: &[Fact<Self::Op>]) -> DB { fold_repos(facts) }
}

impl DB {
	/// Replays one op — the reader's half of the log, on the *stored*
	/// shape. The boot ladder folds an envelope head's Data and then
	/// applies its ops-since through here, in the writer's own order; the
	/// per-fact rule is the fold's ([`fold_repos`]), so a replay reproduces
	/// the state the writer held and never invents a new one. Never writes
	/// through — replay is not a new mutation to journal.
	pub fn apply(&mut self, op: &Stamped, author: &str) { land(self, author, op); }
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
/// deduped slice, but the fold's contract is the set, so a torn cargo is
/// fine — then opens, then pushes, both in canonical `(counter, author,
/// op_id)` order.
pub fn fold_repos(facts: &[Fact<Stamped>]) -> DB {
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

	let mut db = DB::default();
	// Registers first: an open is a create, and every honest opener of one
	// derived id says the same owner, name and remote, so the order among
	// opens moves nothing.
	for (_, fact) in &keyed {
		if matches!(fact.op.op, Op::RepoOpened { .. }) {
			land(&mut db, &fact.author, &fact.op);
		}
	}
	// Then the words about them, in the order that decides.
	for (_, fact) in &keyed {
		if matches!(fact.op.op, Op::RepoPushed { .. }) {
			land(&mut db, &fact.author, &fact.op);
		}
	}
	db
}

/// One fact onto the register it names — the fold's only state transition,
/// shared by [`fold_repos`] and [`DB::apply`].
fn land(db: &mut DB, author: &str, op: &Stamped) {
	match &op.op {
		Op::RepoOpened {
			id,
			owner,
			name,
			remote,
		} => {
			db.repos.entry(*id).or_insert_with(|| Repo {
				name: name.clone(),
				owner: owner.clone(),
				remote: remote.clone(),
				updated: op.counter,
				..Default::default()
			});
		},
		Op::RepoPushed {
			id,
			refs,
			bundle,
			media,
			base,
		} => {
			// An open for this id is in the set by construction (the fold's
			// first pass); a replay that meets a push before its open leaves
			// it alone rather than guessing an owner.
			let Some(repo) = db.repos.get_mut(id) else {
				return;
			};
			if repo.bundle.as_deref() == base.as_deref() {
				repo.refs = refs.clone();
				repo.bundle = Some(bundle.clone());
				repo.media = Some(media.clone());
				repo.updated = op.counter;
			} else {
				repo.lost.push(LostPush {
					author: author.to_string(),
					op_id: op_id(op),
					bundle: bundle.clone(),
					media: media.clone(),
					base: base.clone(),
				});
			}
		},
	}
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use super::*;
	use crate::db::{RepoId, repo_id};

	fn id() -> RepoId { repo_id("anna", "notes", None) }

	fn opened(counter: u64) -> Fact<Stamped> {
		Fact::new(
			"anna",
			Stamped::new(counter, Op::RepoOpened {
				id: id(),
				owner: "anna".into(),
				name: "notes".into(),
				remote: None,
			}),
		)
	}

	/// One push fact, for tests that don't go through `set_bundle`.
	fn pushed(
		author: &str,
		counter: u64,
		bundle: &str,
		base: Option<&str>,
	) -> Fact<Stamped> {
		Fact::new(
			author,
			Stamped::new(counter, Op::RepoPushed {
				id: id(),
				refs: BTreeMap::new(),
				bundle: bundle.into(),
				media: format!("media-{bundle}"),
				base: base.map(str::to_string),
			}),
		)
	}

	fn state(facts: &[Fact<Stamped>]) -> serde_json::Value {
		serde_json::to_value(fold_repos(facts)).unwrap()
	}

	/// The fold's contract is the *set*: a slice in any order, with a torn
	/// duplicate, folds to one state. The two-box test in `db::union` is
	/// the same property with real spines under it.
	#[test]
	fn the_fold_is_a_function_of_the_set_not_the_slice() {
		let set = vec![
			pushed("bob", 3, "b3-b", None),
			opened(1),
			pushed("anna", 2, "b3-a", None),
		];

		let forward = state(&set);
		let mut reversed = set.clone();
		reversed.reverse();
		reversed.push(set[0].clone()); // a torn cargo re-offers one fact
		let backward = state(&reversed);
		assert_eq!(forward, backward, "one set, one state");

		// The register is there, the first word in order landed, and the
		// other is named rather than dropped.
		let repos = &forward["repos"];
		let repo = &repos[id().to_quint().as_str()];
		assert_eq!(repo["bundle"], "b3-a");
		assert_eq!(repo["lost"].as_array().unwrap().len(), 1);
		assert_eq!(repo["lost"][0]["author"], "bob");
		assert_eq!(repo["lost"][0]["bundle"], "b3-b");
	}

	/// A push lands only on the bundle it was made against; one made
	/// against another state is not dropped — it joins `lost`, named by its
	/// author and the author's own op id.
	#[test]
	fn a_push_lands_on_its_base_and_a_stray_is_named_lost() {
		let on_top = fold_repos(&[
			opened(1),
			pushed("anna", 2, "b3-a", None),
			pushed("anna", 3, "b3-b", Some("b3-a")),
		]);
		let repo = on_top.get(id()).unwrap();
		assert_eq!(repo.bundle.as_deref(), Some("b3-b"));
		assert!(repo.lost.is_empty(), "built on the winner, nothing lost");

		let stray = fold_repos(&[
			opened(1),
			pushed("anna", 2, "b3-a", None),
			pushed("bob", 3, "b3-b", Some("b3-old")),
		]);
		let repo = stray.get(id()).unwrap();
		assert_eq!(repo.bundle.as_deref(), Some("b3-a"), "the winner stands");
		assert_eq!(repo.lost.len(), 1);
		let lost = &repo.lost[0];
		assert_eq!(lost.author, "bob");
		assert_eq!(lost.bundle, "b3-b");
		assert_eq!(lost.base.as_deref(), Some("b3-old"));
		assert_eq!(
			lost.op_id,
			op_id(&Stamped::new(3, Op::RepoPushed {
				id: id(),
				refs: BTreeMap::new(),
				bundle: "b3-b".into(),
				media: "media-b3-b".into(),
				base: Some("b3-old".into()),
			})),
			"the loser is named by its author's own op id"
		);
	}

	/// An open is applied before every push for its repo even when a fresh
	/// author's counter sorts it under them: a register has to exist before
	/// a word can stand on it, and counters are author-local. Bob's push
	/// would have been silently skipped had it been judged before the open;
	/// with the register in place it is judged, and named.
	#[test]
	fn an_open_comes_before_a_lower_countered_push_to_its_own_repo() {
		let repo = fold_repos(&[
			pushed("bob", 1, "b3-b", Some("b3-a")),
			opened(5),
			pushed("anna", 6, "b3-a", None),
		]);
		let repo = repo.get(id()).unwrap();
		assert_eq!(repo.bundle.as_deref(), Some("b3-a"));
		assert_eq!(
			repo.lost.len(),
			1,
			"bob's stray is named, not skipped for its low counter"
		);
		assert_eq!(repo.lost[0].author, "bob");
		assert_eq!(repo.lost[0].base.as_deref(), Some("b3-a"));
	}
}
