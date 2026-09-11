//! The settings door: what it answers, what it refuses, and the two
//! promises that are easy to lose — a secret never comes back out, and a
//! save is one group's worth.

use std::{fs, path::PathBuf};

use common::federation::{DatasetEntry, Doc, Fed, Write};
use pool::release::RootKey;
use serde_json::json;

use super::*;
use crate::test_env;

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
