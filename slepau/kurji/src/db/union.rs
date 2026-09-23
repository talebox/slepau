//! **The replica's door**: adopting another box's facts and reading the
//! media dataset back out (`docs/replication.md`, "The engine";
//! `docs/family_services.md`, "kurji — records are facts, bytes are
//! blobs").
//!
//! A union receiver does three things and nothing else: the cargo's facts
//! land in the spine, idempotent by `(author, op id)`; the whole log folds
//! (`KurjiSchema`'s `Fold`, [`super::fold`]); and the fold is written back
//! into the state tables — the rows are the fold's cache, not a second
//! truth. All three are one transaction ([`super::spine::adopt_facts`]).
//! The in-memory [`DB`] then becomes what the rows now say, with the rows
//! no fact can speak for still in place.
//!
//! What this deliberately does not do: move bytes. A record is a fact and
//! its original is a blob (`docs/replication.md`'s kurji row), but the
//! blob plane — placement, claims, the 307 to a holder — is a separate
//! slice; a box that folds a fact before holding the bytes serves what it
//! has and waits, exactly as the plan's "bytes half" says.

use common::spine::Fact;

use super::{
	DB,
	spine::{Stamped, adopt_facts, reload},
};

impl DB {
	/// **Adopts foreign facts, folds, and writes the row diff — one durable
	/// transaction** ([`common::spine::Spine::union_facts_with`],
	/// `docs/replication.md`, "Facts and union"). Answers how many facts were new; a set
	/// already held lands nothing and leaves every table (and therefore
	/// every answer) exactly where it was.
	///
	/// The facts carry their authors' own counters, so they keep their
	/// place in the merge order no matter whose box they reach. This box's
	/// next commit mints above whatever it has seen of that author
	/// ([`common::spine::Spine::next_counter`]).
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

	/// **Re-reads the whole log's fold** into the state tables and the
	/// in-memory DB — the repair entry point for the day the rows and the
	/// log disagree ([`super::spine::materialize`]). Answers how many row
	/// changes were written.
	pub fn refold(&mut self) -> Result<usize, String> {
		let Some(spine) = self.spine.clone() else {
			return Err("This DB has no spine to fold.".into());
		};
		let data = spine.fold();
		let touched = super::spine::materialize(&spine, &data)?;
		if touched > 0 {
			*self = reload(&spine)?;
		}
		Ok(touched)
	}
}

#[cfg(test)]
mod tests {
	use client::union::{Cargo, Carried, Offer, wanted};
	use common::{spine::Fact, test_env::TmpDir, utils::LockRecover};

	use super::*;
	use crate::{
		db::{
			Media, MediaId,
			def::DBData,
			fixture::{adopt_signed, adopted, key, signed, tmp},
			meta::{BlobHash, FileMeta},
			oplog::Op,
			spine::{Spine, load, materialize},
			tree::{EntryKind, Stat, Tree},
		},
		test_env,
	};

	/// A fresh box with a spine attached and the test key installed — the
	/// shape a boot builds, with the shell's `K_NODE` out of the picture.
	fn box_at(test: &str) -> (TmpDir, DB) {
		let dir = tmp("kurji_union", test);
		let db = adopted(&dir);
		(dir, db)
	}

	/// The union verb's four messages, no socket: `from` offers, `to` asks
	/// for what it lacks, the facts ride a `Cargo<Stamped>`, and the caller
	/// lands them with [`DB::absorb_facts`]. Answers the cargo.
	fn union(from: &Spine, to: &Spine) -> Vec<Fact<Stamped>> {
		let offer = Offer {
			dataset: "media".into(),
			held: from.held(),
		};
		let want = wanted(&offer, |held| to.has_fact(&held.user, &held.op));
		let cargo: Cargo<Stamped> = Cargo {
			dataset: "media".into(),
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

	/// The whole state as one comparable value — the savefile shape, which
	/// is what both boxes must agree on.
	fn canonical(db: &DB) -> serde_json::Value {
		serde_json::to_value(DBData::from(db)).unwrap()
	}

	fn file_meta(bytes: &[u8]) -> (BlobHash, FileMeta) {
		let b3 = BlobHash::from(blake3::hash(bytes));
		let mut meta = FileMeta::from(&bytes.to_vec());
		meta.set_b3(b3);
		(b3, meta)
	}

	fn born(db: &mut DB, bytes: &[u8], name: &str, owner: &str) -> (BlobHash, MediaId) {
		let (b3, meta) = file_meta(bytes);
		let id = db.id_for_hash(&b3).unwrap();
		db.add(
			Media {
				id,
				name: name.into(),
				meta,
				..Default::default()
			},
			owner.into(),
		);
		(b3, id)
	}

	/// **Two boxes upload the same bytes and converge on one record.** The
	/// id derives from the blake3, so each box mints the same one; the
	/// union carries both `MediaAdd`s; the fold dedupes by hash and unions
	/// the owners. One record, two owners, one state — and a re-delivery
	/// lands nothing.
	#[test]
	fn two_boxes_uploading_the_same_bytes_fold_to_one_record() {
		test_env::init();
		let (_dir_a, mut a) = box_at("same_a");
		let (_dir_b, mut b) = box_at("same_b");
		let bytes = b"a lake, at dusk";
		let (_b3, id_a) = born(&mut a, bytes, "anna's name", "anna");
		let (_b3, id_b) = born(&mut b, bytes, "bob's name", "bob");
		assert_eq!(
			id_a, id_b,
			"the same bytes derive the same id, whichever box"
		);

		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		let b_to_a = union(&b.spine().unwrap(), &a.spine().unwrap());
		assert_eq!(a.absorb_facts(&b_to_a).unwrap(), 1);
		assert_eq!(b.absorb_facts(&a_to_b).unwrap(), 1);

		assert_eq!(canonical(&a), canonical(&b), "one fold, two boxes");
		assert_eq!(a.record_count(), 1, "one record, not two");
		assert!(a.is_owner(id_a, "anna") && a.is_owner(id_a, "bob"));
		assert_eq!(
			a.get(id_a).unwrap().rlock().name,
			b.get(id_a).unwrap().rlock().name,
			"and one winner for the name"
		);

		let log = a.spine().unwrap().facts().len();
		assert_eq!(
			a.absorb_facts(&b_to_a).unwrap(),
			0,
			"a replay lands nothing"
		);
		assert_eq!(a.spine().unwrap().facts().len(), log, "and grows no log");
	}

	/// **Concurrent patches pick the same winner.** Both boxes patch the
	/// same record before hearing the other; the fold orders the two facts
	/// by `(counter, author, op_id)` and both boxes land on the same name.
	#[test]
	fn concurrent_patches_pick_the_same_winner() {
		test_env::init();
		let (_dir_a, mut a) = box_at("patch_a");
		let (_dir_b, mut b) = box_at("patch_b");
		let (_b3, id) = born(&mut a, b"the bytes", "original", "anna");
		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		b.absorb_facts(&a_to_b).unwrap();

		a.patch(id, Some("anna's later".into()), None, None, "anna")
			.unwrap();
		b.patch(id, Some("bob's".into()), None, None, "bob")
			.unwrap();
		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		let b_to_a = union(&b.spine().unwrap(), &a.spine().unwrap());
		a.absorb_facts(&b_to_a).unwrap();
		b.absorb_facts(&a_to_b).unwrap();

		assert_eq!(canonical(&a), canonical(&b));
		assert_eq!(
			a.get(id).unwrap().rlock().name,
			b.get(id).unwrap().rlock().name
		);
	}

	/// **A tombstone is a fact, not an absence:** the deleting box drops
	/// the record and every owner with it; the other box folds the delete
	/// when it hears of it, and neither serves the record again.
	#[test]
	fn a_tombstone_crosses_and_takes_the_record_with_it() {
		test_env::init();
		let (_dir_a, mut a) = box_at("del_a");
		let (_dir_b, mut b) = box_at("del_b");
		let (_b3, id) = born(&mut a, b"the bytes", "gone", "anna");
		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		b.absorb_facts(&a_to_b).unwrap();
		assert!(b.get(id).is_some());

		a.del(id, "anna").expect("the owner may delete");
		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		assert!(
			a_to_b
				.iter()
				.any(|fact| matches!(fact.op.op, Op::MediaDel { .. }))
		);
		b.absorb_facts(&a_to_b).unwrap();

		assert!(b.get(id).is_none(), "the tombstone took it at b too");
		assert_eq!(canonical(&a), canonical(&b));
	}

	/// **The tree converges.** A move at one box and an unlink at the
	/// other, made concurrently: slots are registers, so the mover's
	/// destination stays visible even where the unlink tombstoned the
	/// entry — nothing is silently lost, and both boxes agree.
	#[test]
	fn a_move_and_an_unlink_converge() {
		test_env::init();
		let (_dir_a, mut a) = box_at("tree_a");
		let (_dir_b, mut b) = box_at("tree_b");
		let (b3, _id) = born(&mut a, b"filed", "filed.txt", "anna");
		let room = a
			.tree_mut()
			.ensure_dir(Tree::root(), "tree", "anna")
			.unwrap();
		a.flush_tree("anna");
		let (file, _) = a
			.tree_mut()
			.upsert(
				room,
				"filed.txt",
				Stat {
					kind: EntryKind::File,
					blob: Some(b3),
					size: 5,
					mtime: 1,
				},
				"anna",
			)
			.unwrap();
		a.flush_tree("anna");

		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		b.absorb_facts(&a_to_b).unwrap();
		assert_eq!(canonical(&a), canonical(&b), "the tree crossed");

		// The race: one box moves it, the other unlinks it.
		a.tree_mut()
			.mv(file, Tree::root(), Some("moved.txt"))
			.unwrap();
		a.flush_tree("anna");
		b.tree_mut().rm(file).unwrap();
		b.flush_tree("bob");
		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		let b_to_a = union(&b.spine().unwrap(), &a.spine().unwrap());
		a.absorb_facts(&b_to_a).unwrap();
		b.absorb_facts(&a_to_b).unwrap();

		assert_eq!(canonical(&a), canonical(&b), "one tree, two boxes");
		assert_eq!(
			a.tree().lookup(Tree::root(), "moved.txt"),
			Some(file),
			"the move's destination stays visible"
		);
	}

	/// **A row no fact can speak for survives** — chunk's rule. One record
	/// is written straight into the rows with no op behind it (a savefile
	/// import, a pre-family row); the union lands facts for another record;
	/// the factless row is still there afterwards, and a repair
	/// ([`DB::refold`]) does not delete it either.
	#[test]
	fn an_adoption_keeps_a_row_no_fact_can_speak_for() {
		test_env::init();
		let (dir_b, b) = box_at("keep_b");
		let (_dir_a, mut a) = box_at("keep_a");
		let (factless_b3, factless_meta) = file_meta(b"nobody's fact");
		let factless_id = b.id_for_hash(&factless_b3).unwrap();
		{
			let spine = b.spine().unwrap();
			let mut rows = super::super::spine::Rows::default();
			rows.records_put.push(Media {
				id: factless_id,
				name: "imported.jpg".into(),
				meta: factless_meta,
				..Default::default()
			});
			rows.owners_put.push(("keeper".into(), factless_id));
			spine.try_commit(rows, vec![], "", true).unwrap();
		}
		let mut b = reload(&b.spine().unwrap()).unwrap();
		let _ = dir_b;

		let (_b3, id) = born(&mut a, b"a fact", "factful.jpg", "anna");
		let a_to_b = union(&a.spine().unwrap(), &b.spine().unwrap());
		assert_eq!(b.absorb_facts(&a_to_b).unwrap(), 1);

		assert!(b.get(id).is_some(), "the fact's record landed");
		assert!(
			b.get(factless_id).is_some(),
			"the row no fact can speak for survived"
		);
		assert!(b.is_owner(factless_id, "keeper"));

		// …and so does a repair pass over the same log.
		b.refold().unwrap();
		assert!(b.get(factless_id).is_some(), "still there after a refold");
	}

	/// **One transaction, then the rows are the truth**: after adoption the
	/// spine can be reopened and read back with no materialize call, and a
	/// re-materialize of the same fold is idempotent.
	#[test]
	fn the_rows_already_fold_the_log_and_a_rematerialize_is_idempotent() {
		test_env::init();
		let dir = tmp("kurji_union", "rows");
		let path = dir.join("spine.redb");
		let path_b = dir.join("b.spine.redb");
		let facts = {
			let mut a = DB::default();
			adopt_signed(&mut a, Spine::open(&path).unwrap());
			born(&mut a, b"one", "one.jpg", "anna");
			born(&mut a, b"two", "two.jpg", "bob");
			a.spine().unwrap().facts()
		};

		// A fresh box is handed the log, and the one adoption writes rows.
		let mut b = DB::default();
		adopt_signed(&mut b, Spine::open(&path_b).unwrap());
		let landed = b.absorb_facts(&facts).unwrap();
		assert_eq!(landed, facts.len());
		let before = canonical(&b);
		drop(b);

		let spine = Spine::open(&path_b).unwrap();
		let db = load(spine);
		assert_eq!(db.record_count(), 2, "the rows say what the log folds to");
		assert_eq!(
			canonical(&db),
			before,
			"a reopen reads what the adoption wrote — no materialize needed"
		);

		// A repair pass changes nothing the second time.
		let data = db.spine().unwrap().fold();
		let first = materialize(&db.spine().unwrap(), &data).unwrap();
		let before = canonical(&db);
		let again = db.spine().unwrap().fold();
		assert_eq!(
			serde_json::to_value(&data).unwrap(),
			serde_json::to_value(&again).unwrap(),
			"the fold is a function of the set"
		);
		let second = materialize(&db.spine().unwrap(), &again).unwrap();
		assert_eq!(first, second, "re-materializing is idempotent");
		assert_eq!(canonical(&db), before);
	}
}
