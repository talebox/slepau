//! **The replica's door**: adopting another box's facts and reading the
//! repo dataset back out (`docs/replication.md`, "The engine";
//! `docs/family_services.md`, progra).
//!
//! A union receiver does three things and nothing else: the cargo's facts
//! land in the spine, idempotent by `(author, op id)`; the whole log folds
//! ([`PrograSchema`](super::spine::PrograSchema)'s `Fold`); and the fold is
//! written back into the state tables — the rows are the fold's cache, not
//! a second truth. The three are one transaction
//! ([`Spine::union_facts_with`], through [`adopt_facts`]), and the
//! in-memory DB then becomes what the rows now say.

use common::spine::Fact;

use super::{
	DB,
	spine::{Stamped, adopt_facts, reload},
};

impl DB {
	/// **Adopts foreign facts, folds, and writes the row diff — one durable
	/// transaction.** Answers how many facts were new; a set already held
	/// lands nothing and leaves every table (and therefore every answer)
	/// exactly where it was.
	///
	/// The facts carry their authors' own counters, so they keep their
	/// place in the merge order no matter whose box they reach. This box's
	/// next commit mints above whatever it has seen of that author
	/// ([`common::spine::Spine::next_counter`]).
	///
	/// A row no fact can speak for survives: `rows_for` only ever puts the
	/// fold's registers, and no delete is ever issued.
	pub fn absorb_facts(&mut self, facts: &[Fact<Stamped>]) -> Result<usize, String> {
		let Some(spine) = self.spine.clone() else {
			return Err(
				"This DB has no spine, so there is nowhere to union facts into.".into(),
			);
		};
		let (landed, _) = adopt_facts(&spine, facts)?;
		if landed > 0 {
			// The rows, whole — including a row no fact can speak for,
			// which the fold alone does not hold.
			*self = reload(&spine)?;
		}
		Ok(landed)
	}
}

#[cfg(test)]
mod tests {
	use std::{collections::BTreeMap, path::Path};

	use client::union::Held;
	use common::test_env::TmpDir;
	use serde_json::Value;

	use super::*;
	use crate::db::{
		Push,
		spine::{Spine, adopt},
	};

	fn tmp(test: &str) -> TmpDir { TmpDir::new("progra_union", test) }

	fn spine_at(dir: &Path) -> Spine {
		Spine::open(&dir.join("progra.spine.redb")).unwrap()
	}

	/// A fresh box with a spine attached — the shape a boot builds.
	fn box_at(test: &str) -> (TmpDir, DB) {
		let dir = tmp(test);
		let mut db = DB::default();
		adopt(&mut db, spine_at(&dir));
		(dir, db)
	}

	fn refs(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
		pairs
			.iter()
			.map(|(k, v)| (k.to_string(), v.to_string()))
			.collect()
	}

	/// The union verb's facts, no socket: `from` offers what it holds, `to`
	/// asks for what it lacks, and the cargo carries the answers whole.
	fn union(from: &Spine, to: &Spine) -> Vec<Fact<Stamped>> {
		let want: Vec<Held> = from
			.held()
			.into_iter()
			.filter(|held| !to.has_fact(&held.user, &held.op))
			.collect();
		from.cargo(&want)
	}

	/// The whole state as one comparable value — the savefile shape, with
	/// the spine (which serde skips) out of it.
	fn canonical(db: &DB) -> Value { serde_json::to_value(db).unwrap() }

	/// **Two boxes, one register**: the same repo asked for at both boxes is
	/// one repo (the id derives from the natural key), concurrent pushes
	/// with no common stand pick one deterministic winner, and the loser is
	/// named on both boxes; a push built on the winner then lands whole.
	#[test]
	fn two_boxes_converge_on_one_repo_and_name_the_same_loser() {
		let (_dir_a, mut a) = box_at("converge_a");
		let (_dir_b, mut b) = box_at("converge_b");

		let (id_a, created_a) = a.create_or_match("anna", "notes", None).unwrap();
		let (id_b, created_b) = b.create_or_match("anna", "notes", None).unwrap();
		assert!(created_a && created_b, "each box opened it locally");
		assert_eq!(id_a, id_b, "one natural key, one id");

		// Neither box has seen the other's push: both stand on no bundle.
		a.set_bundle(
			id_a,
			refs(&[("refs/heads/main", "aa")]),
			"b3-a",
			"media-a",
			"anna",
		)
		.unwrap();
		b.set_bundle(
			id_b,
			refs(&[("refs/heads/main", "bb")]),
			"b3-b",
			"media-b",
			"anna",
		)
		.unwrap();

		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		let b_to_a = union(&b.spine().unwrap(), &a.spine().unwrap());
		assert_eq!(
			b.absorb_facts(&a_to_b).unwrap(),
			1,
			"the open is the same fact"
		);
		assert_eq!(a.absorb_facts(&b_to_a).unwrap(), 1);

		assert_eq!(canonical(&a), canonical(&b), "one fold, two boxes");
		assert_eq!(a.repos.len(), 1, "one repo, not two");
		let repo = a.get(id_a).unwrap();
		assert_eq!(repo.lost.len(), 1, "one winner, one named loser: {repo:?}");
		assert_eq!(
			b.get(id_b).unwrap().lost,
			repo.lost,
			"both boxes name the same loser"
		);
		let winner = repo.bundle.clone().unwrap();
		assert_ne!(repo.lost[0].bundle, winner, "the loser is the other bundle");

		// A re-delivery lands nothing and moves nothing.
		let before = canonical(&a);
		assert_eq!(a.absorb_facts(&b_to_a).unwrap(), 0);
		assert_eq!(canonical(&a), before);

		// The person pulls the winner and pushes on top of it: the push
		// lands (its base is the standing bundle, read under the lock), and
		// both boxes stand on the new bundle.
		a.set_bundle(
			id_a,
			refs(&[("refs/heads/main", "cc")]),
			"b3-c",
			"media-c",
			"anna",
		)
		.unwrap();
		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		assert_eq!(b.absorb_facts(&a_to_b).unwrap(), 1);
		assert_eq!(canonical(&a), canonical(&b));
		assert_eq!(a.get(id_a).unwrap().bundle.as_deref(), Some("b3-c"));
	}

	/// A re-push of the standing bundle is no move at all: no fact, no row
	/// change, the same answer from either box.
	#[test]
	fn a_repush_of_the_standing_bundle_is_unchanged() {
		let (_dir_a, mut a) = box_at("repush_a");
		let (_dir_b, mut b) = box_at("repush_b");
		let (id, _) = a.create_or_match("anna", "notes", None).unwrap();
		b.create_or_match("anna", "notes", None).unwrap();
		a.set_bundle(
			id,
			refs(&[("refs/heads/main", "aa")]),
			"b3-a",
			"media-a",
			"anna",
		)
		.unwrap();
		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		b.absorb_facts(&a_to_b).unwrap();

		let log = a.spine().unwrap().facts().len();
		for boxed in [&mut a, &mut b] {
			assert_eq!(
				boxed
					.set_bundle(
						id,
						refs(&[("refs/heads/main", "aa")]),
						"b3-a",
						"media-a",
						"anna"
					)
					.unwrap(),
				Some(Push::Unchanged),
				"same bytes, nothing moves"
			);
		}
		assert_eq!(a.spine().unwrap().facts().len(), log, "no fact was minted");
		assert_eq!(canonical(&a), canonical(&b));
	}
}
