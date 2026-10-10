//! **The replica's door**: adopting another box's facts and reading the
//! registers back out (`docs/replication.md`, "The engine";
//! `docs/family_services.md`, lanli).
//!
//! A union receiver does three things and nothing else: the cargo's facts
//! land in the spine, idempotent by `(author, op id)`; the whole log folds
//! ([`LanliSchema`](super::spine::LanliSchema)'s `Fold`, `db::fold`); and
//! the fold is written back into the state tables — the rows are the
//! fold's cache, not a second truth. The three are one transaction
//! ([`Spine::union_facts_with`], through [`adopt_facts`]), and the
//! in-memory DB then becomes what the rows now say.
//!
//! **Which side of the wire the three happen on is the handle's answer.**
//! A `Local` spine does them here, exactly as it always did; a `Remote` one
//! is kurji's, so the whole verb rides the door and comes back as the state
//! the rows now say (`db::door`, `POST /librarian/union`). Nothing in
//! lanli's own process calls the remote arm after the facts face moved
//! (`slepau/kurji/src/library.rs`) — it stays honest because a handle may
//! be remote, and the local arm is what the tests pin.
//!
//! The box-local tables — the re-judgment memory, the leases, the vector
//! offsets — are never in that diff: no fact can reach them, which is what
//! "vectors are never facts" means at this layer.

use std::sync::Arc;

use common::spine::Fact;

use super::{
	DB, DBData,
	spine::{Spine, Stamped, adopt_facts},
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
	/// What the running box keeps across the swap: the model's patience,
	/// the two honesty rows, and the sidecar provenance. What it loses is
	/// only today's churn counts and every memo — derived, and re-derived
	/// by the next pass.
	pub fn absorb_facts(&mut self, facts: &[Fact<Stamped>]) -> Result<usize, String> {
		let Some(spine) = self.spine.clone() else {
			return Err(
				"This DB has no spine, so there is nowhere to union facts into.".into(),
			);
		};
		// The store is kurji's: adopt, fold and materialize all happen
		// there, and what comes back is the state the rows now say. The
		// rebase below is the local arm's own. Nothing in this process
		// calls this any more (the facts face moved with the store); it
		// stays because the handle may be a door and the arm would be a
		// lie otherwise.
		if let Some(door) = spine.remote() {
			let united = door.union(facts)?;
			if united.landed > 0 {
				self.rebase_from(united.data);
			}
			return Ok(united.landed);
		}
		let (landed, _) = adopt_facts(&spine, facts)?;
		if landed > 0 {
			self.rebase(&spine)?;
		}
		Ok(landed)
	}

	/// The in-memory half of an adoption: the rows now on disk, with this
	/// box's runtime state put back on top.
	fn rebase(&mut self, spine: &Arc<Spine>) -> Result<(), String> {
		let data = spine.export()?;
		self.rebase_from(data);
		Ok(())
	}

	/// [`DB::rebase`] over the state itself, whichever handle answered it —
	/// the door's arm has the data in hand and no second call to make.
	pub(crate) fn rebase_from(&mut self, data: DBData) {
		let spine = self.spine.clone();
		let (patience, last_sweep, last_pass, clusters_from, in_force) = (
			self.patience,
			self.last_sweep,
			self.last_pass,
			self.clusters_from.clone(),
			self.in_force.clone(),
		);
		*self = DB::from(data);
		self.spine = spine;
		self.patience = patience;
		self.last_sweep = last_sweep;
		self.last_pass = last_pass;
		self.clusters_from = clusters_from;
		self.in_force = in_force;
	}
}

#[cfg(test)]
mod tests {
	use std::{collections::BTreeMap, path::Path};

	use client::union::Held;
	use common::test_env::TmpDir;
	use serde_json::Value;
	use smuni::judgment::Judgment;

	use super::*;
	use crate::{
		db::{B3, DBData, Facts, b3, spine::Spine},
		told::Said,
	};

	fn tmp(test: &str) -> TmpDir { TmpDir::new("lanli_union", test) }

	fn spine_at(dir: &Path) -> Spine { Spine::open(&dir.join("lanli.spine.redb")).unwrap() }

	/// A fresh box with a keyless spine attached — the shape a boot builds,
	/// minus the process home's node key (tests open `Spine::open` + `import`
	/// rather than `adopt`, so no signing key can change what they prove).
	fn box_at(test: &str) -> (TmpDir, DB) {
		let dir = tmp(test);
		let spine = spine_at(&dir);
		spine.import(&DBData::default()).unwrap();
		let db = DB {
			spine: Some(Arc::new(spine)),
			..Default::default()
		};
		(dir, db)
	}

	/// The union verb's facts, no socket (auth's `db/union.rs` shape):
	/// `from` offers what it holds, `to` asks for what it lacks, and the
	/// cargo carries the answers whole.
	fn union(from: &Spine, to: &Spine) -> Vec<Fact<Stamped>> {
		let want: Vec<Held> = from
			.held()
			.into_iter()
			.filter(|held| !to.has_fact(&held.user, &held.op))
			.collect();
		from.cargo(&want)
	}

	/// The whole state as one comparable value — the shape both boxes must
	/// agree on, with the spine (which serde skips) out of it.
	fn canonical(db: &DB) -> Value { serde_json::to_value(DBData::from(db)).unwrap() }

	fn photo(owner: &str, name: &str, media: &str) -> Facts {
		Facts {
			kind: "image".into(),
			date: 1_562_198_400, // 2019-07-04
			source: smuni::rules::DateSource::Name,
			name: name.into(),
			media: media.into(),
			owners: [owner.to_string()].into(),
			..Default::default()
		}
	}

	fn photo_id(name: &str) -> B3 { b3(name) }

	/// The one group a two-file chain derives — the pile a word is aimed
	/// at, and the id a late arrival moves.
	fn one_group(db: &DB) -> String {
		let ids: Vec<&String> = db.groups().keys().collect();
		assert_eq!(ids.len(), 1, "{ids:?}");
		ids[0].clone()
	}

	/// One word said at a box, unioned: the other box answers with it, in
	/// its author's own scope, and both tables are one.
	#[test]
	fn a_told_written_at_one_box_answers_at_the_other() {
		let (_dir_a, mut a) = box_at("told_a");
		let (_dir_b, mut b) = box_at("told_b");
		let id = photo_id("a1");
		a.absorb_sweep(
			BTreeMap::from([(id, photo("anna", "lake.jpg", "id_a"))]),
			BTreeMap::new(),
		);

		a.tell("anna", &[id], "the lake", 7).unwrap();

		let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
		assert_eq!(facts.len(), 2, "one fact row, one told row ride");
		assert_eq!(b.absorb_facts(&facts).unwrap(), 2);

		let answers = b.told_for("anna", &id);
		assert_eq!(answers.len(), 1, "the word crossed: {answers:?}");
		assert_eq!(answers[0].text, "the lake");
		assert_eq!(answers[0].by, "anna");
		assert_eq!(canonical(&a), canonical(&b), "one fold, two boxes");
	}

	/// **A re-key is a fact, so a peer's fold carries it.** Box A's chain
	/// re-keys while A holds a word aimed at the pile, and A writes the
	/// move down in the word's own stream. B never watched the old id
	/// vanish — after a load the groups are empty, so the migration has
	/// nothing to reason about — and only the fold can land the word under
	/// the new group. That is what the fact buys.
	#[test]
	fn a_re_keyed_word_folds_under_the_new_group_at_the_other_box() {
		let t = 1_700_000_000;
		let (_dir_a, mut a) = box_at("rekey_a");
		let (_dir_b, mut b) = box_at("rekey_b");
		let (x, y, early) = (photo_id("a1"), photo_id("a2"), photo_id("early"));
		// A loose arrival — no walked dir, no drop stamp, a clock: what a
		// chain keys on, and what re-keys when an older one lands
		let loose = |name: &str, created: u64| Facts {
			created,
			..photo("anna", name, &format!("id_{name}"))
		};
		a.absorb_sweep(
			BTreeMap::from([(x, loose("a.jpg", t)), (y, loose("b.jpg", t + 30))]),
			BTreeMap::new(),
		);
		let old_id = one_group(&a);
		assert!(old_id.starts_with("chain/"), "{old_id}");
		let row = a
			.correct(
				"anna",
				&[],
				Some(&old_id),
				"at the lake",
				Said::default(),
				7,
			)
			.unwrap();

		a.absorb_sweep(
			BTreeMap::from([
				(x, loose("a.jpg", t)),
				(y, loose("b.jpg", t + 30)),
				(early, loose("early.jpg", t - 30)),
			]),
			BTreeMap::new(),
		);
		let new_id = one_group(&a);
		assert_ne!(new_id, old_id, "the id really did move");

		let cargo = union(&a.spine().unwrap(), &b.spine().unwrap());
		b.absorb_facts(&cargo).unwrap();

		assert_eq!(
			b.told()[&row.id].group.as_deref(),
			Some(new_id.as_str()),
			"the peer's fold lands the move"
		);
		assert_eq!(
			b.told_for("anna", &early).len(),
			1,
			"and the word reaches the late arrival at the other box"
		);
		assert_eq!(canonical(&a), canonical(&b), "one fold, two boxes");
	}

	/// An untell is a tombstone: the id the tell minted goes on both boxes,
	/// and neither answers with the row again.
	#[test]
	fn an_untell_tombstones_it_on_both() {
		let (_dir_a, mut a) = box_at("untell_a");
		let (_dir_b, mut b) = box_at("untell_b");
		let id = photo_id("b1");
		a.absorb_sweep(
			BTreeMap::from([(id, photo("anna", "lake.jpg", "id_a"))]),
			BTreeMap::new(),
		);
		let row = a.tell("anna", &[id], "the lake", 7).unwrap();
		let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
		b.absorb_facts(&facts).unwrap();
		assert_eq!(b.told_len(), 1);

		a.untell("anna", &row.id).unwrap();
		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		let b_to_a = union(&b.spine().unwrap(), &a.spine().unwrap());
		assert_eq!(b.absorb_facts(&a_to_b).unwrap(), 1, "the tombstone rides");
		assert_eq!(a.absorb_facts(&b_to_a).unwrap(), 0, "b has nothing new");

		assert_eq!(a.told_len(), 0, "gone where it was said");
		assert_eq!(b.told_len(), 0, "and gone where it was heard");
		assert!(b.told_for("anna", &id).is_empty());
		assert_eq!(canonical(&a), canonical(&b), "one fold, two boxes");
	}

	/// Two boxes judge one input before either hears the other: the cargoes
	/// cross both ways and the two caches converge on one row — the same
	/// winner on both, decided by `(counter, author, op_id)` and nothing
	/// else.
	#[test]
	fn concurrent_judgments_of_one_key_converge_on_one_row() {
		let (_dir_a, mut a) = box_at("judge_a");
		let (_dir_b, mut b) = box_at("judge_b");
		let key = b3("kk");
		a.remember(key, Judgment {
			output: serde_json::json!({ "caption": "anna's look" }),
			..Default::default()
		});
		b.remember(key, Judgment {
			output: serde_json::json!({ "caption": "bob's look" }),
			..Default::default()
		});

		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		let b_to_a = union(&b.spine().unwrap(), &a.spine().unwrap());
		b.absorb_facts(&a_to_b).unwrap();
		a.absorb_facts(&b_to_a).unwrap();

		assert_eq!(a.judgments_len(), 1, "one key, one row");
		assert_eq!(b.judgments_len(), 1);
		assert_eq!(canonical(&a), canonical(&b), "one fold, two boxes");
		assert_eq!(
			a.judgment(&key).unwrap().output,
			b.judgment(&key).unwrap().output,
			"both boxes pick the same winner"
		);
	}

	/// **A refusal from one box cannot overwrite another box's answer.** Box
	/// A describes an input; box B's model has a bad minute and refuses the
	/// same one, minting its refusal above A's counter on B's own stream.
	/// The fold merges rows last-writer-wins, so B's refusal used to land on
	/// both boxes — the description a person was looking at replaced by "I
	/// couldn't ask" for the refusal's TTL. The judgment register now ranks
	/// the answer above the refusal, whichever direction the cargoes cross.
	#[test]
	fn a_refusal_never_overwrites_another_boxes_answer() {
		let (_dir_a, mut a) = box_at("refusal_a");
		let (_dir_b, mut b) = box_at("refusal_b");
		let key = b3("kk");
		a.remember(key, Judgment {
			output: serde_json::json!({ "what": "holiday photos" }),
			tokens: 30,
			..Default::default()
		});
		// B's stream mints above A's: one thing first, then the refusal, so
		// the refusal out-sorts A's answer under the plain last-writer rule
		b.remember(b3("other"), Judgment {
			output: serde_json::json!({ "caption": "something else" }),
			..Default::default()
		});
		b.remember(
			key,
			smuni::judgment::refusal("big", "the model came back empty", 7),
		);

		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		let b_to_a = union(&b.spine().unwrap(), &a.spine().unwrap());
		b.absorb_facts(&a_to_b).unwrap();
		a.absorb_facts(&b_to_a).unwrap();

		for (who, db) in [("a", &a), ("b", &b)] {
			assert_eq!(
				db.judgment(&key).unwrap().refused(),
				None,
				"box {who} keeps the description"
			);
		}
		assert_eq!(canonical(&a), canonical(&b), "one fold, two boxes");
	}

	/// The facets are a function of the folded tables: a box that only
	/// heard the facts folds them to the same facet answers the box that
	/// swept them renders.
	#[test]
	fn the_facets_rebuild_identically_from_the_folded_tables() {
		let (_dir_a, mut a) = box_at("facets_a");
		let (_dir_b, mut b) = box_at("facets_b");
		let (one, two) = (photo_id("c1"), photo_id("c2"));
		a.absorb_sweep(
			BTreeMap::from([
				(one, photo("anna", "lake.jpg", "id_a")),
				(two, photo("anna", "cat.jpg", "id_b")),
			]),
			BTreeMap::new(),
		);

		let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
		assert_eq!(b.absorb_facts(&facts).unwrap(), 2);

		assert_eq!(canonical(&a), canonical(&b));
		assert_eq!(
			a.facet("anna", "date/2019/07"),
			b.facet("anna", "date/2019/07"),
			"one facet, two boxes"
		);
		assert_eq!(
			a.facet("anna", "kind/image").unwrap()["files"]
				.as_array()
				.unwrap()
				.len(),
			2,
			"the folded facts reach the facets"
		);
		assert!(
			b.get(&one).is_some() && b.get(&two).is_some(),
			"the rows are there to ask about"
		);
	}

	/// A re-delivery changes nothing: the op id is the fact's identity, the
	/// log does not grow, and the fold does not move.
	#[test]
	fn a_replayed_cargo_lands_nothing() {
		let (_dir_a, mut a) = box_at("replay_a");
		let (_dir_b, mut b) = box_at("replay_b");
		let id = photo_id("d1");
		a.absorb_sweep(
			BTreeMap::from([(id, photo("anna", "lake.jpg", "id_a"))]),
			BTreeMap::new(),
		);
		let facts = union(&a.spine().unwrap(), &b.spine().unwrap());
		b.absorb_facts(&facts).unwrap();

		let before = canonical(&b);
		let log = b.spine().unwrap().facts().len();
		assert_eq!(b.absorb_facts(&facts).unwrap(), 0, "nothing was new");
		assert_eq!(b.spine().unwrap().facts().len(), log, "the log stands");
		assert_eq!(canonical(&b), before, "and so does the state");
	}

	/// **Rows another process landed land in this box's memory** — the
	/// door's arm (`DB::absorb_rows`, `docs/lanli_plan.md` §5.1). A write
	/// made through `/librarian/rows` reaches the box that holds the store as
	/// rows on disk and as nothing else: this is what puts them where its own
	/// answers read from — a fact row, the register, and a row taken back.
	#[test]
	fn anothers_rows_land_in_this_boxs_memory() {
		let (_dir, mut db) = box_at("absorb_rows");
		assert!(db.spine().is_some(), "a store that committed none of this");
		let id = b3("a1");
		let told = crate::told::Told {
			id: "t1".into(),
			b3s: vec![id],
			text: "the lake".into(),
			by: "anna".into(),
			when: 7,
			..Default::default()
		};

		db.absorb_rows(crate::db::spine::Rows {
			facts_put: vec![(id, photo("anna", "lake.jpg", "id_a"))],
			told_put: vec![told],
			profile_put: vec![("anna".into(), crate::profile::ProfileNote {
				id: "p1".into(),
				..Default::default()
			})],
			..Default::default()
		});
		assert_eq!(db.facts_len(), 1, "the fact row is here, not only on disk");
		assert_eq!(db.told_for("anna", &id).len(), 1, "the word reaches it");
		assert_eq!(
			db.about("anna", &id).unwrap()["told"][0]["text"],
			"the lake",
			"and the reader answers it"
		);
		assert!(db.profile().contains_key("anna"));

		// A deletion lands the same way.
		db.absorb_rows(crate::db::spine::Rows {
			facts_del: vec![id],
			..Default::default()
		});
		assert_eq!(db.facts_len(), 0, "gone from memory too");
		assert!(db.about("anna", &id).is_none());
	}

	/// A box with no spine folds nothing, and says so instead of pretending.
	#[test]
	fn a_box_with_no_spine_doesnt_fold() {
		let mut db = DB::default();
		assert!(db.absorb_facts(&[]).is_err());
	}
}
