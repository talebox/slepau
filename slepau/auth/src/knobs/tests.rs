//! The settings door: what it answers, what it refuses, and the two
//! promises that are easy to lose — a secret never comes back out, and a
//! save is one group's worth.
//!
//! The second half is the family's: two in-process boxes, one union
//! through the relay, and the scope rule — a family register answers at
//! both, a box row answers only where it was set, a secret answers nowhere.

use std::{
	collections::BTreeSet,
	fs,
	path::PathBuf,
	sync::{Arc, MutexGuard, RwLockWriteGuard},
};

use client::union::{Held, Offer, wanted};
use common::{
	federation::{DatasetEntry, Doc, Fed, Write},
	knobs::Scope,
	node::Intake,
	test_env::TmpDir,
	utils::{LockRecover, LockedAtomic},
};
use pool::release::RootKey;
use serde_json::json;

use super::*;
use crate::{
	db::{
		DBAuth,
		spine::{Op, Rows, Spine, adopt, fold_knobs},
	},
	relay::AuthRelay,
	test_env,
};

fn set(group: &str, values: &[(&str, Value)]) -> GroupSet {
	GroupSet {
		group: group.into(),
		values: values
			.iter()
			.map(|(k, v)| ((*k).to_owned(), v.clone()))
			.collect(),
	}
}

/// The page asks once and gets everything it draws with: the bands, every
/// knob's kind and sentence, what is in force, and where that came from.
#[test]
fn the_view_is_the_whole_page_in_one_answer() {
	let _guard = test_env::knobs_guard();
	let view = view();

	assert!(!view.groups.is_empty() && !view.knobs.is_empty());
	for knob in &view.knobs {
		assert!(
			view.groups.iter().any(|g| g.name == knob.group),
			"{} is in a band the page doesn't draw",
			knob.name
		);
		assert!(!knob.sentence.is_empty(), "{} says nothing", knob.name);
	}

	// Nothing turned: every value is the schema's own answer, and the page
	// can say so rather than making somebody remember.
	let big = view.knobs.iter().find(|k| k.name == "models.big").unwrap();
	assert_eq!(big.origin, Origin::Default);
	assert_eq!(big.default, json!(""));
}

/// **A secret never comes back out.** The page needs to know whether there
/// is a key, and nothing else — so the value is a bool and the real one only
/// ever leaves this box towards the thing it authenticates against.
#[test]
fn a_secret_answers_whether_it_is_set_and_never_what_it_is() {
	let _guard = test_env::knobs_guard();
	let name = "models.transcriber_key";

	let unset = view();
	let unset = unset.knobs.iter().find(|k| k.name == name).unwrap();
	assert_eq!(unset.value, json!(false), "not set");

	save(&set("models", &[(name, json!("sk-the-real-thing"))])).unwrap();

	let held = view();
	let held = held.knobs.iter().find(|k| k.name == name).unwrap();
	assert_eq!(held.value, json!(true), "set — and that is all it says");
	assert_eq!(held.origin, Origin::Set);
	let whole = serde_json::to_string(&view()).unwrap();
	assert!(
		!whole.contains("sk-the-real-thing"),
		"the key must not be anywhere in what the page is sent"
	);

	// An empty string is how you take one away; the row goes.
	save(&set("models", &[(name, json!(""))])).unwrap();
	assert!(!common::knobs::turned().contains_key(name));
}

/// **One group at a time.** A phone saving the models must not clobber the
/// sign-ins somebody set on the kitchen tablet a minute ago, so a knob from
/// another band is refused rather than quietly written.
#[test]
fn a_save_is_one_groups_worth_and_says_so() {
	let _guard = test_env::knobs_guard();

	let crossed = save(&set("models", &[("signin.lasts", json!(3600))]));
	let why = crossed.unwrap_err();
	assert!(why.contains("signin"), "{why}");

	let unknown = save(&set("models", &[("models.enormous", json!("x"))]));
	assert!(unknown.unwrap_err().contains("isn't a setting"));

	let no_band = save(&set("nowhere", &[]));
	assert!(no_band.unwrap_err().contains("isn't a group"));

	// Nothing was written by any of the three.
	assert!(common::knobs::turned().is_empty());
}

/// **Back to default drops the row** — and what is underneath is whatever
/// the installer's env said, not the number that happened to be in force
/// this morning (docs/persistence.md, law 4).
#[test]
fn back_to_default_is_the_row_going_away() {
	let _guard = test_env::knobs_guard();

	save(&set("models", &[(
		"models.big",
		json!("http://attic:9000"),
	)]))
	.unwrap();
	assert_eq!(common::knobs::text("models.big"), "http://attic:9000");
	let turned = view();
	let turned = turned
		.knobs
		.iter()
		.find(|k| k.name == "models.big")
		.unwrap();
	assert_eq!(turned.origin, Origin::Set);

	save(&set("models", &[("models.big", Value::Null)])).unwrap();
	assert!(
		!common::knobs::turned().contains_key("models.big"),
		"a knob is a row only while it is turned"
	);
	let back = view();
	let back = back.knobs.iter().find(|k| k.name == "models.big").unwrap();
	assert_eq!(back.origin, Origin::Default);
	assert_eq!(back.value, back.default);
}

/// A box with no pool, or no name in a family, seals nothing and does not
/// fall over saying so — which is chapter 2, and most dev boxes.
#[test]
fn a_box_with_nowhere_to_seal_still_saves() {
	let _guard = test_env::knobs_guard();
	seal(None, "lusab", &Default::default());
	seal(None, "", &Default::default());
	materialize(None, "lusab");
	save(&set("assistant", &[("assistant.name", json!("Ada"))])).unwrap();
	assert_eq!(common::knobs::text("assistant.name"), "Ada");
}

/// **A `knobs.json` on the disk is the truth.** A boot that overwrote it
/// from a head would undo whatever the keeper did between the last seal and
/// the last restart, so materializing is only ever a *fill*.
#[test]
fn a_restore_never_overwrites_what_the_disk_already_says() {
	let _guard = test_env::knobs_guard();
	save(&set("assistant", &[("assistant.name", json!("Ada"))])).unwrap();
	// No pool here, so this returns early anyway — the assertion is that it
	// leaves the file alone, whatever it found.
	materialize(None, "lusab");
	assert_eq!(common::knobs::text("assistant.name"), "Ada");
}

/// A box with its own pool and a signed record inside it — one node, one
/// key, the shape a real boot has. Leaked, because [`seal`] takes the
/// `&'static` handle `common::init::pool` hands production.
fn box_with_a_record(test: &str) -> (&'static Pool, String) {
	let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.tmp"))
		.join(format!("test_auth_knobs_{test}"));
	fs::remove_dir_all(&dir).ok();
	fs::create_dir_all(&dir).unwrap();

	let pool = Box::leak(Box::new(
		Pool::open_at(dir.join("pool"), &dir.join("family.k"), &dir.join("node.k")).unwrap(),
	));
	let root = RootKey::load_or_mint(&dir.join("root.k"), &dir.join("root.pub")).unwrap();
	let fed = Fed::open(&dir.join("pool"), root.public()).unwrap();
	let me = pool.node_public();
	let name = Doc::node_name(&me);
	let mut doc =
		Doc::bootstrap_at(&name, me, "test", vec!["http://me.example:4000".into()]);
	// Box-local, said the record's way: one named writer. A name that
	// carried the box would be the prefix world's spelling, and the pool
	// refuses it before a head moves.
	doc.datasets.insert(DATASET.into(), DatasetEntry {
		write: Some(Write::Boxes(vec![name.clone()])),
		..Default::default()
	});
	fed.sign(&root, &doc).unwrap();
	pool.enroll(doc.enrolled());
	let (keys, owners) = doc.owner_maps();
	pool.bind_owners(keys, owners);
	(pool, name)
}

/// **A save survives the pool.** The cell the production casualty asked for:
/// `seal` spelled the dataset `<node>/knobs`, which the clean-strip grammar
/// refuses — so every seal was refused with a line in the log and no head,
/// and a restored box came back with nothing. Under the bare name the round
/// trip is whole: seal, then materialize with no `knobs.json` on the disk.
#[test]
fn the_boxs_choices_seal_and_materialize_on_a_box_with_a_record() {
	let _guard = test_env::knobs_guard();
	let (pool, node) = box_with_a_record("roundtrip");

	save(&set("assistant", &[("assistant.name", json!("Ada"))])).unwrap();
	seal(Some(pool), &node, &common::knobs::turned());

	let head = pool
		.latest_head(DATASET)
		.expect("the pool reads")
		.expect("a head under the bare name");
	assert_eq!(head.head.dataset, DATASET);
	assert_eq!(head.node, pool.node_public(), "the box's own snapshot");

	// A restored box has no `knobs.json`: materialize is the whole way back.
	fs::remove_file(common::knobs::KNOBS_PATH.as_str()).unwrap();
	common::knobs::forget();
	materialize(Some(pool), &node);
	assert_eq!(common::knobs::text("assistant.name"), "Ada");
}

// ── the family's half: two boxes, one union ─────────────────────────────────

/// A box with a spine and the relay boot registers over it — the union
/// lane's shape, no sockets. The box is named after its test, because a
/// `Box` register is materialized only by the box it names.
fn box_at(test: &str) -> (TmpDir, LockedAtomic<DBAuth>, AuthRelay) {
	let dir = TmpDir::new("auth_knobs_pair", test);
	let mut db = DBAuth::default();
	adopt(&mut db, Spine::open(&dir.join("auth.spine.redb")).unwrap());
	let db = Arc::new(std::sync::RwLock::new(db));
	let relay = AuthRelay::new(db.clone(), test.to_owned());
	(dir, db, relay)
}

/// The union verb's four messages, no socket: `from` offers what it holds,
/// `to` answers the want off its own log, and the cargo comes back as the
/// JSON the hop carries. Landed with [`AuthRelay::adopt_facts`].
fn union(from: &AuthRelay, to: &AuthRelay) -> Vec<serde_json::Value> {
	let offer = Offer {
		dataset: "auth".into(),
		held: from.facts_held().expect("a spine"),
	};
	let known: BTreeSet<Held> = to.facts_held().expect("a spine").into_iter().collect();
	let want = wanted(&offer, |held| known.contains(held));
	from.facts_cargo(&want.want).expect("a spine")
}

/// One keeper turns one knob, the fact and its row in one commit.
fn turn(db: &LockedAtomic<DBAuth>, scope: Scope, name: &str, value: Option<Value>) {
	db.wlock().turn_knob("john12", scope, name, value);
}

/// Hold every process-wide publication file still, clean: an adoption
/// projects into `revoked.json`, `devices.json`/`push.json` and
/// `knobs.json`, and each is one file per test process. The devices guard is
/// also what serializes two adopting tests, registry writes included.
fn quiet() -> (
	RwLockWriteGuard<'static, ()>,
	MutexGuard<'static, ()>,
	MutexGuard<'static, ()>,
) {
	let revoked = test_env::revoked_guard();
	let devices = test_env::devices_guard();
	let knobs = test_env::knobs_guard();
	crate::revoke::publish(Default::default());
	crate::device::publish(Default::default());
	crate::push::publish(Default::default());
	(revoked, devices, knobs)
}

/// **A family word reaches the whole family.** The model URL is set at one
/// box, rides the union as a register, folds at the other, and answers
/// there — `docs/replication.md` step 6's own gate.
#[test]
fn a_family_model_url_set_at_one_box_answers_at_the_other() {
	let _quiet = quiet();
	let (_dir_a, db_a, relay_a) = box_at("knob_family_a");
	let (_dir_b, _db_b, relay_b) = box_at("knob_family_b");

	turn(
		&db_a,
		Scope::Family,
		"models.big",
		Some(json!("http://attic:9000")),
	);
	assert_eq!(
		common::knobs::text("models.big"),
		"",
		"nothing is on b's disk yet"
	);

	let cargo = union(&relay_a, &relay_b);
	assert_eq!(cargo.len(), 1, "the register rides");
	assert_eq!(relay_b.adopt_facts(&cargo).unwrap(), 1);
	assert_eq!(
		common::knobs::text("models.big"),
		"http://attic:9000",
		"the address set at a answers at b"
	);
}

/// **A box override shadows the family word — and stays home.** `a` turns
/// both; its file answers its own row, `b` folds only the family register
/// and answers the family value, and the two boxes disagree on purpose:
/// that disagreement is the divergence the page shows.
#[test]
fn a_box_override_shadows_the_family_and_shows_as_divergence() {
	let _quiet = quiet();
	let (_dir_a, db_a, relay_a) = box_at("knob_shadow_a");
	let (_dir_b, _db_b, relay_b) = box_at("knob_shadow_b");

	turn(
		&db_a,
		Scope::Family,
		"models.big",
		Some(json!("http://family")),
	);
	turn(
		&db_a,
		Scope::Box {
			node: "knob_shadow_a".into(),
		},
		"models.big",
		Some(json!("http://only-a")),
	);
	publish(&db_a.rlock(), "knob_shadow_a");
	assert_eq!(
		common::knobs::text("models.big"),
		"http://only-a",
		"the box row shadows the family value in a's own file"
	);

	let cargo = union(&relay_a, &relay_b);
	assert_eq!(cargo.len(), 1, "only the family register crosses");
	assert_eq!(relay_b.adopt_facts(&cargo).unwrap(), 1);
	assert_eq!(
		common::knobs::text("models.big"),
		"http://family",
		"b answers the family word; the override never travelled"
	);
}

/// **The pin**: a box-scoped value set at one box is absent after a union at
/// the other — not merely unfolded there, *not in the cargo at all* — and
/// the box that set it answers it still.
#[test]
fn a_box_scoped_value_never_leaves_its_box_in_a_cargo() {
	let _quiet = quiet();
	let (_dir_a, db_a, relay_a) = box_at("knob_absent_a");
	let (_dir_b, db_b, relay_b) = box_at("knob_absent_b");

	turn(
		&db_a,
		Scope::Box {
			node: "knob_absent_a".into(),
		},
		"models.big",
		Some(json!("http://attic-a")),
	);
	publish(&db_a.rlock(), "knob_absent_a");
	assert_eq!(common::knobs::text("models.big"), "http://attic-a");

	// The offer does not name it, so a want cannot, so no cargo can carry
	// it — the sender half of the rule.
	assert!(
		relay_a.facts_held().unwrap().is_empty(),
		"the offer withholds the row"
	);
	let cargo = union(&relay_a, &relay_b);
	assert!(cargo.is_empty(), "and no cargo carries it");
	assert_eq!(relay_b.adopt_facts(&cargo).unwrap(), 0);
	assert!(
		db_b.rlock().spine().unwrap().facts().is_empty(),
		"b's log never holds it"
	);

	// A fresh file, materialized from b's fold alone, stays empty — the row
	// is absent at b, and still a's own. The receiver half: even a row that
	// arrived by some other road would be materialized only by its box.
	common::knobs::write(&Default::default()).unwrap();
	publish(&db_b.rlock(), "knob_absent_b");
	assert_eq!(common::knobs::text("models.big"), "", "absent at b");
	publish(&db_a.rlock(), "knob_absent_a");
	assert_eq!(
		common::knobs::text("models.big"),
		"http://attic-a",
		"still a's own"
	);
}

/// **An unset rides like a set** — a tombstone is a register too — and what
/// it uncovers at the other box is the default, not the value it beat.
#[test]
fn an_unset_rides_and_uncovers_the_default_at_both_boxes() {
	let _quiet = quiet();
	let (_dir_a, db_a, relay_a) = box_at("knob_unset_a");
	let (_dir_b, _db_b, relay_b) = box_at("knob_unset_b");

	turn(
		&db_a,
		Scope::Family,
		"models.big",
		Some(json!("http://attic")),
	);
	assert_eq!(relay_b.adopt_facts(&union(&relay_a, &relay_b)).unwrap(), 1);
	assert_eq!(common::knobs::text("models.big"), "http://attic");

	turn(&db_a, Scope::Family, "models.big", None);
	assert_eq!(relay_b.adopt_facts(&union(&relay_a, &relay_b)).unwrap(), 1);
	assert_eq!(
		common::knobs::text("models.big"),
		"",
		"back to default is the row going away"
	);
	assert_eq!(
		common::knobs::resolve("models.big").1,
		Origin::Default,
		"and the schema's own answer is underneath again"
	);
}

/// **A secret is never a crossing fact.** The register write refuses to mint
/// one; a hand-built op — the shape a bug or a modified box could author —
/// is still withheld from the offer, and should some other road land it, the
/// fold refuses to register it, so no file can ever show it. The `kind` in
/// the schema is the whole mechanism.
#[test]
fn a_secret_is_never_a_crossing_fact() {
	let _quiet = quiet();
	let (_dir_a, db_a, relay_a) = box_at("knob_secret_a");
	let (_dir_b, db_b, relay_b) = box_at("knob_secret_b");

	// The sanctioned write refuses it outright: no fact, no row.
	turn(
		&db_a,
		Scope::Family,
		"models.transcriber_key",
		Some(json!("sk-the-real-thing")),
	);
	assert!(
		db_a.rlock().spine().unwrap().facts().is_empty(),
		"a secret is never a fact"
	);

	// A hand-built op is still withheld from the offer, and the fold still
	// refuses to register it.
	db_a.rlock().commit_op(
		Rows::default(),
		Op::KnobSet {
			scope: Scope::Family,
			name: "models.transcriber_key".into(),
			value: json!("sk-the-real-thing"),
		},
		"john12",
	);
	assert!(
		relay_a.facts_held().unwrap().is_empty(),
		"the offer withholds a secret"
	);
	assert!(union(&relay_a, &relay_b).is_empty(), "no cargo carries it");

	// It is still in a's own log — the row is local, not lost — but the
	// fold drops it for good.
	let facts = db_a.rlock().spine().unwrap().facts();
	assert_eq!(facts.len(), 1);
	assert!(
		fold_knobs(&facts).is_empty(),
		"a secret never becomes a register"
	);

	// Even delivered by hand at b, it cannot reach b's file.
	let hand: Vec<serde_json::Value> = facts
		.iter()
		.map(|f| serde_json::to_value(f).unwrap())
		.collect();
	assert_eq!(
		relay_b.adopt_facts(&hand).unwrap(),
		1,
		"it lands in b's log"
	);
	publish(&db_b.rlock(), "knob_secret_b");
	assert!(!common::knobs::turned().contains_key("models.transcriber_key"));
	assert!(
		fold_knobs(&db_b.rlock().spine().unwrap().facts()).is_empty(),
		"and its fold never speaks for it"
	);
}
