//! The record's load-bearing refusals, pinned.
//!
//! These are the tests the plan asks for by name: sign/verify round-trip,
//! lower-epoch refusal, the single-writer rule and its refusals, a bare
//! dataset name, a tampered record refused, and the fence surviving a crash
//! between writing the record and writing the fence. Plus the record reader:
//! a signed body round-trips, and every refusal in `check` has a fixture.

use std::{collections::BTreeSet, fs, path::Path, sync::Arc};

use pool::{PoolError, Width, release::RootKey, seal::Address};

use super::*;
use crate::{fenced::Fence, stage::Verdict, test_env::TmpDir, wire::Wire};

// ── scaffolding ────────────────────────────────────────────────────────

/// The workspace's one guard (docs/dedup_2026-08-30.md 2.16) — kept on
/// panic with its path announced, gone otherwise.
fn tmp(what: &str) -> TmpDir { TmpDir::new("fed", what) }

fn key(byte: u8) -> [u8; 32] { [byte; 32] }

fn node(pk: [u8; 32], household: &str, tier: Tier) -> BoxEntry {
	BoxEntry {
		key: pk,
		household: household.into(),
		share: 1,
		at: vec![],
		root: tier == Tier::Root,
		blind: tier == Tier::Blind,
		mobile: false,
		pin: vec![],
	}
}

fn mobile(mut entry: BoxEntry) -> BoxEntry {
	entry.mobile = true;
	entry
}

/// A two-household record: north is root+member with a road, south is a
/// plain member. The road is there because `check` refuses a record nobody
/// can dial — the common fixture fix this wave.
fn two_households() -> (Doc, String, String) {
	let north = Doc::node_name(&key(1));
	let south = Doc::node_name(&key(2));
	let mut doc = Doc::bootstrap_at(&north, key(1), "north", vec![
		"http://north.example:4000".into(),
	]);
	doc
		.boxes
		.insert(south.clone(), node(key(2), "south", Tier::Member));
	(doc, north, south)
}

fn fed(dir: &Path, root: &RootKey) -> Fed { Fed::open(dir, root.public()).unwrap() }

fn root_key() -> RootKey { RootKey::from_bytes([7u8; 32]) }

// ── format and signature ───────────────────────────────────────────────

#[test]
fn a_doc_round_trips_through_toml_and_a_signature() {
	let root = root_key();
	let (mut doc, north, _) = two_households();
	let signed = SignedDoc::sign(&root, &doc).unwrap();
	doc.root = root.public();
	let back = signed.verify(&root.public()).unwrap();
	assert_eq!(
		back, doc,
		"TOML is a lossless round trip for the whole record"
	);
	assert_eq!(back.node(&north).unwrap().tier(), Tier::Root);
	assert!(
		signed.doc.contains("epoch = 1"),
		"the fence is spelled `epoch` in the file a human reads: {}",
		signed.doc
	);
	assert!(
		signed.doc.contains("ed25519:"),
		"the body's keys carry their algorithm, so a record that travels as \
		 a file says what they are: {}",
		signed.doc
	);
}

#[test]
fn a_tampered_doc_is_refused() {
	let root = root_key();
	let (doc, _, south) = two_households();
	let mut signed = SignedDoc::sign(&root, &doc).unwrap();
	// Move a household. The bytes changed; the signature did not.
	signed.doc = signed.doc.replace("south", "north");
	assert!(
		matches!(signed.verify(&root.public()), Err(PoolError::Signature(_))),
		"a record whose text moved must not verify"
	);
	assert!(south.len() == 5, "box names are one quint");
}

#[test]
fn a_doc_signed_by_a_stranger_is_refused() {
	let (doc, _, _) = two_households();
	let signed = SignedDoc::sign(&RootKey::from_bytes([9u8; 32]), &doc).unwrap();
	assert!(matches!(
		signed.verify(&root_key().public()),
		Err(PoolError::Signature(_))
	));
}

/// A body can name a root of its own; it has to name the one that signed it.
/// A valid signature over a contradictory body is exactly the shape a
/// papered-over fork would take.
#[test]
fn a_body_that_names_another_root_is_refused() {
	let root = root_key();
	let (doc, _, _) = two_households();
	let signed = SignedDoc::sign(&root, &doc).unwrap();
	let mut forged = signed.clone();
	forged.doc = forged.doc.replace(
		&format!("ed25519:{}", hex::encode(root.public())),
		&format!("ed25519:{}", hex::encode(key(9))),
	);
	forged.sig = root.sign_bytes(&SignedDoc::signing_payload(&forged.doc));
	assert!(matches!(
		forged.verify(&root.public()),
		Err(PoolError::Signature(_))
	));
}

#[test]
fn a_doc_from_the_future_is_refused_rather_than_guessed_at() {
	let mut doc = two_households().0;
	doc.format = DOC_FORMAT + 1;
	assert!(matches!(doc.check(), Err(PoolError::FromTheFuture { .. })));
}

#[test]
fn the_grammar_is_closed_on_both_ends() {
	let mut doc = two_households().0;
	// A box name that isn't a quint would make an ID's prefix ambiguous.
	doc
		.boxes
		.insert("northbox".into(), node(key(3), "north", Tier::Member));
	assert!(matches!(doc.check(), Err(PoolError::Format(_))));

	let mut doc = two_households().0;
	doc.boxes.insert(
		Doc::node_name(&key(3)).clone(),
		node(key(1), "n", Tier::Member),
	);
	assert!(
		matches!(doc.check(), Err(PoolError::Format(_))),
		"two boxes sharing a key is two names for one signer"
	);
}

// ── the single-writer rule ─────────────────────────────────────────────

/// A bare name written by exactly one box resolves to that box — the one
/// owner a pen can move.
#[test]
fn a_bare_named_single_writer_is_that_box() {
	let (mut doc, north, south) = two_households();
	doc.datasets.insert("chunk".into(), DatasetEntry {
		write: Some(Write::Boxes(vec![south.clone()])),
		..Default::default()
	});
	assert_eq!(doc.owner_of("chunk"), Some(south.as_str()));
	assert!(doc.writable_by("chunk", &south));
	assert!(
		!doc.writable_by("chunk", &north),
		"the ex-owner is fenced the moment it reads this record"
	);
}

/// A `write` that names no single box — the `member`/`root` defaults, or
/// several boxes — has no owner: the dataset is local everywhere.
#[test]
fn a_write_that_names_no_single_box_has_no_owner() {
	let (doc, north, _) = two_households();
	// Bare names the defaults cover.
	assert_eq!(doc.owner_of("chunk"), None);
	assert_eq!(doc.owner_of("auth"), None);
	assert!(
		doc.writable_by("chunk", &north),
		"an enrolled member writes the member's datasets"
	);
	assert!(
		!doc.writable_by("chunk", "whoever"),
		"a box the record doesn't name is not a member, whatever it calls itself"
	);

	let (mut doc, north, south) = two_households();
	doc.datasets.insert("chunk".into(), DatasetEntry {
		write: Some(Write::Boxes(vec![north, south])),
		..Default::default()
	});
	assert_eq!(
		doc.owner_of("chunk"),
		None,
		"two writers on one dataset is no one writer to route to"
	);
}

#[test]
fn an_exception_naming_a_stranger_is_refused_at_signing_time() {
	let (mut doc, _, _) = two_households();
	doc.datasets.insert("chunk".into(), DatasetEntry {
		write: Some(Write::Boxes(vec!["lusab".into()])),
		..Default::default()
	});
	assert!(matches!(doc.check(), Err(PoolError::Format(_))));
}

/// **The record is the answer every box reads.** A signature carries the
/// same `write` to any replica, and `owner_of` is a property of the record,
/// never of the box asking.
#[test]
fn a_bare_single_writer_resolves_through_write_at_any_box() {
	let root = root_key();
	let (mut doc, _, south) = two_households();
	doc.datasets.insert("chunk".into(), DatasetEntry {
		write: Some(Write::Boxes(vec![south.clone()])),
		..Default::default()
	});
	let signed = SignedDoc::sign(&root, &doc).unwrap();
	let read_here = signed.verify(&root.public()).unwrap();
	assert_eq!(read_here.owner_of("chunk"), Some(south.as_str()));
	assert!(read_here.writable_by("chunk", &south));
}

/// A dataset name is bare: it does not carry the box that mints the ids
/// inside it, and `check` refuses a name that says otherwise.
#[test]
fn a_dataset_name_with_a_prefix_is_refused() {
	let (mut doc, north, _) = two_households();
	doc.datasets.insert(format!("{north}/chunk"), DatasetEntry {
		write: Some(Write::Boxes(vec![north.clone()])),
		..Default::default()
	});
	assert!(
		matches!(doc.check(), Err(PoolError::Format(_))),
		"a dataset's name is bare, so a box's name is not part of it"
	);
}

// ── the record reader ──────────────────────────────────────────────────

#[test]
fn a_record_in_the_new_spelling_round_trips_and_a_signature_holds() {
	let root = root_key();
	let (mut doc, _, south) = two_households();
	doc.dataset_defaults.write = Write::Root;
	doc.datasets.insert("samn".into(), DatasetEntry {
		facts: Some(Width::Writer),
		blobs: Some(Width::Writer),
		write: Some(Write::Boxes(vec![south.clone()])),
		history: Some("7d,1m".parse().unwrap()),
	});

	let text = doc.to_toml().unwrap();
	assert_eq!(
		Doc::from_toml(&text).unwrap(),
		doc,
		"the new spelling round-trips"
	);

	let signed = SignedDoc::sign(&root, &doc).unwrap();
	doc.root = root.public();
	assert_eq!(
		signed.verify(&root.public()).unwrap(),
		doc,
		"signed, parsed and verified is one record"
	);
}

/// **Listing is opt-in and additive.** `format` stays 1: a body that says
/// nothing reads as unlisted and serializes to exactly the bytes this format
/// wrote before the field existed; `listing = true` is one root-signed line
/// that round-trips with the signature over it.
#[test]
fn a_listing_field_round_trips_and_a_body_that_says_nothing_is_unlisted() {
	let root = root_key();
	let (mut doc, _, _) = two_households();

	let plain = doc.to_toml().unwrap();
	assert!(
		!plain.contains("listing"),
		"unlisted is the default and stays out of the body: {plain}"
	);
	assert!(
		!Doc::from_toml(&plain).unwrap().listing,
		"a body that says nothing is unlisted"
	);

	doc.listing = true;
	let text = doc.to_toml().unwrap();
	assert!(
		text.contains("listing = true"),
		"the opt-in is a line: {text}"
	);
	assert!(
		Doc::from_toml(&text).unwrap().listing,
		"true round-trips through the reader"
	);

	let signed = SignedDoc::sign(&root, &doc).unwrap();
	doc.root = root.public();
	assert_eq!(
		signed.verify(&root.public()).unwrap(),
		doc,
		"the signature covers the opt-in like every other line"
	);
}

/// A box that says nothing is its own household; an explicitly empty word is
/// a mistake and is refused, because a count that can't count is not a
/// default.
#[test]
fn an_absent_household_is_the_name_and_an_empty_one_is_refused() {
	let north = Doc::node_name(&key(1));
	let body = format!(
		"format = 1\n\
		 epoch = 1\n\
		 root = \"ed25519:{root}\"\n\
		 \n\
		 [boxes.{north}]\n\
		 key = \"ed25519:{key}\"\n\
		 root = true\n\
		 at = [\"http://north.example:4000\"]\n",
		root = hex::encode(key(9)),
		key = hex::encode(key(1)),
	);
	let doc = Doc::from_toml(&body).unwrap();
	assert_eq!(doc.node(&north).unwrap().household, north);

	let mut doc = two_households().0;
	doc.boxes.get_mut(&north).unwrap().household = String::new();
	assert!(matches!(doc.check(), Err(PoolError::Format(_))));
}

// ── check's rules, one fixture each ────────────────────────────────────

#[test]
fn a_record_needs_one_live_root() {
	let (mut doc, north, _) = two_households();
	doc.boxes.get_mut(&north).unwrap().root = false;
	assert!(matches!(doc.check(), Err(PoolError::Format(_))));
}

#[test]
fn a_root_never_lives_on_a_blind_box() {
	let (mut doc, north, _) = two_households();
	let entry = doc.boxes.get_mut(&north).unwrap();
	entry.root = true;
	entry.blind = true;
	assert!(matches!(doc.check(), Err(PoolError::Format(_))));
}

#[test]
fn a_record_needs_one_box_anyone_can_dial() {
	let north = Doc::node_name(&key(1));
	// The plain bootstrap knows no address, and a record nobody can dial is
	// a family nobody reaches.
	assert!(matches!(
		Doc::bootstrap(&north, key(1), "north").check(),
		Err(PoolError::Format(_))
	));

	// A blind box with an address is not a door either: it can't serve what
	// it would be pointed at.
	let south = Doc::node_name(&key(2));
	let mut doc = Doc::bootstrap(&north, key(1), "north");
	doc.boxes.insert(south, BoxEntry {
		at: vec!["http://south.example:4000".into()],
		blind: true,
		..node(key(2), "south", Tier::Blind)
	});
	assert!(matches!(doc.check(), Err(PoolError::Format(_))));
}

#[test]
fn a_writer_width_needs_exactly_one_writer() {
	let (mut doc, _, _) = two_households();
	doc.dataset_defaults.facts = Width::Writer;
	assert!(
		matches!(doc.check(), Err(PoolError::Format(_))),
		"`writer` over a `member` default names nobody"
	);

	// A dataset that names two boxes is just as wrong, and one that names a
	// box is right.
	let (mut doc, _, south) = two_households();
	doc.datasets.insert("samn".into(), DatasetEntry {
		facts: Some(Width::Writer),
		write: Some(Write::Boxes(vec![south.clone(), south])),
		..Default::default()
	});
	assert!(matches!(doc.check(), Err(PoolError::Format(_))));
	let (mut doc, _, south) = two_households();
	doc.datasets.insert("samn".into(), DatasetEntry {
		facts: Some(Width::Writer),
		write: Some(Write::Boxes(vec![south])),
		..Default::default()
	});
	assert!(doc.check().is_ok());
}

#[test]
fn a_blind_box_is_never_a_named_writer() {
	let (mut doc, _, _) = two_households();
	let cousin = Doc::node_name(&key(4));
	doc
		.boxes
		.insert(cousin.clone(), node(key(4), "cousin", Tier::Blind));
	doc.datasets.insert("samn".into(), DatasetEntry {
		write: Some(Write::Boxes(vec![cousin])),
		..Default::default()
	});
	assert!(
		matches!(doc.check(), Err(PoolError::Format(_))),
		"a blind box never writes, so the record may not say it does"
	);
}

// ── placement ──────────────────────────────────────────────────────────

fn address(byte: u8) -> Address { Address::of(&[byte; 32]) }

#[test]
fn a_count_puts_one_copy_in_each_household() {
	let (doc, _, _) = two_households();
	for byte in 0..32u8 {
		let holders = doc.holders_of(&address(byte), "chunk");
		assert_eq!(holders.len(), 2, "blobs: 2");
		assert_ne!(
			holders[0].1.household, holders[1].1.household,
			"two copies in one house are one fire"
		);
	}
}

#[test]
fn a_mobile_node_never_counts_toward_k() {
	let (mut doc, _, _) = two_households();
	let pi = Doc::node_name(&key(3));
	doc
		.boxes
		.insert(pi.clone(), mobile(node(key(3), "campsite", Tier::Member)));
	doc.dataset_defaults.blobs = Width::Count(3);
	for byte in 0..32u8 {
		let holders = doc.holders_of(&address(byte), "chunk");
		assert!(
			!holders.iter().any(|(n, _)| *n == pi),
			"pins hold, never count \u{2014} otherwise the pool believes a blob is safe \
			 and then the Pi drives away"
		);
	}
}

#[test]
fn a_drained_node_holds_nothing_new_without_leaving_the_doc() {
	let (mut doc, _, south) = two_households();
	doc.boxes.get_mut(&south).unwrap().share = 0;
	let holders = doc.holders_of(&address(1), "chunk");
	assert!(!holders.iter().any(|(n, _)| *n == south));
}

#[test]
fn a_blind_holder_holds_but_never_serves() {
	let (mut doc, _, _) = two_households();
	let cousin = Doc::node_name(&key(4));
	doc
		.boxes
		.insert(cousin.clone(), node(key(4), "cousin", Tier::Blind));
	doc.dataset_defaults.blobs = Width::Count(3);
	let mut ever_held = false;
	for byte in 0..64u8 {
		let addr = address(byte);
		let holders = doc.holders_of(&addr, "chunk");
		ever_held |= holders.iter().any(|(n, _)| *n == cousin);
		assert!(
			!doc
				.serving_holders(&addr, "chunk")
				.iter()
				.any(|(n, _)| *n == cousin),
			"a 307 must never land on a blind holder"
		);
	}
	assert!(ever_held, "a blind holder is a real holder, for durability");
	assert_eq!(doc.blind_holders().len(), 1);
	assert_eq!(doc.members().len(), 2, "root implies member");
}

/// **The one 307 target, chosen by the record.** A caller must never be
/// redirected to itself, to a box that stopped beaconing, or to a blind
/// holder — this is [`Doc::serving_holders`] plus those three refusals.
#[test]
fn the_first_serving_holder_skips_self_the_down_and_the_blind() {
	let (mut doc, north, south) = two_households();
	doc.boxes.get_mut(&north).unwrap().at = vec!["https://north.example".into()];
	doc.boxes.get_mut(&south).unwrap().at = vec!["https://south.example/".into()];
	// A blind cousin is a real holder for durability and no door at all.
	let cousin = Doc::node_name(&key(4));
	let mut blind = node(key(4), "cousin", Tier::Blind);
	blind.at = vec!["https://cousin.example".into()];
	doc.boxes.insert(cousin.clone(), blind);
	doc.dataset_defaults.blobs = Width::Count(3);

	for byte in 0..32u8 {
		let addr = address(byte);
		let (first, at) = doc
			.first_serving_holder(&addr, "chunk", None, None)
			.expect("two member-tier holders with roads");
		assert_ne!(first, cousin, "a 307 must never land on a blind holder");
		assert!(first == north || first == south, "a member with a road");
		assert!(at.starts_with("https://"), "a dialable base: {at}");
		assert!(!at.ends_with('/'), "the trailing slash is trimmed: {at}");

		// Ourselves: the same address, asked from that box, goes to the other.
		let (other, _) = doc
			.first_serving_holder(&addr, "chunk", Some(&first), None)
			.expect("the other member is still a door");
		assert_ne!(other, first, "self is never a 307 target");

		// A down box is skipped, whichever one `first` turned out to be.
		let down: std::collections::BTreeSet<String> = [first.clone()].into();
		let (second, _) = doc
			.first_serving_holder(&addr, "chunk", None, Some(&down))
			.expect("the other member is still a door");
		assert_eq!(second, other, "the down holder is skipped, not fatal");

		// Everything skipped at once: no road left, and no invented one.
		let down: std::collections::BTreeSet<String> = [other.clone()].into();
		assert_eq!(
			doc.first_serving_holder(&addr, "chunk", Some(&first), Some(&down)),
			None,
			"self and the down box are the whole serving set"
		);
	}

	// A holder with no address is no more a door than a stopped one.
	doc.boxes.get_mut(&south).unwrap().at.clear();
	let addr = address(1);
	assert!(
		doc
			.serving_holders(&addr, "chunk")
			.iter()
			.any(|(n, _)| *n == south),
		"south is still a serving holder, it just lists no road"
	);
	assert_eq!(
		doc
			.first_serving_holder(&addr, "chunk", None, None)
			.map(|(n, _)| n),
		Some(north.clone()),
		"the roadless serving holder is skipped, not fatal"
	);
}

/// `everywhere` means one holder per household; `writer` means the box the
/// dataset's `write` names, and nobody else.
#[test]
fn the_widths_place_where_they_say() {
	let (mut doc, north, south) = two_households();

	doc.dataset_defaults.blobs = Width::Everywhere;
	let holders = doc.holders_of(&address(1), "chunk");
	assert_eq!(holders.len(), 2, "every household, one holder each");
	assert_eq!(
		holders
			.iter()
			.map(|(_, e)| e.household.as_str())
			.collect::<std::collections::BTreeSet<_>>()
			.len(),
		2
	);

	doc.datasets.insert("samn".into(), DatasetEntry {
		facts: Some(Width::Writer),
		blobs: Some(Width::Writer),
		write: Some(Write::Boxes(vec![south.clone()])),
		..Default::default()
	});
	doc.dataset_defaults.blobs = Width::Count(2);
	let holders = doc.holders_of(&address(1), "samn");
	assert_eq!(holders.len(), 1);
	assert_eq!(holders[0].0, south);
	assert!(
		!doc.writable_by("samn", &north),
		"the member default does not reach a dataset with one named writer"
	);
	assert!(doc.writable_by("samn", &south));
}

#[test]
fn a_doc_edit_moves_about_one_nth_of_the_addresses() {
	// The chunker-parameters lesson: a placement change must never silently
	// re-place the world. Rendezvous bounds it at ~1/N; this pins that.
	let (mut doc, _, _) = two_households();
	doc.dataset_defaults.blobs = Width::Count(1);
	let before: Vec<String> = (0..=255u8)
		.map(|b| doc.holders_of(&address(b), "chunk")[0].0.to_string())
		.collect();

	let third = Doc::node_name(&key(5));
	doc
		.boxes
		.insert(third.clone(), node(key(5), "west", Tier::Member));
	let after: Vec<String> = (0..=255u8)
		.map(|b| doc.holders_of(&address(b), "chunk")[0].0.to_string())
		.collect();

	let moved = before.iter().zip(&after).filter(|(a, b)| a != b).count();
	let onto_new = after.iter().filter(|n| **n == third).count();
	assert_eq!(
		moved, onto_new,
		"every address that moved, moved onto the new box \u{2014} nothing churned \
		 between the boxes that stayed"
	);
	assert!(
		(40..=130).contains(&moved),
		"~1/3 of 256 should move, not the world: {moved}"
	);
}

// ── the fence ──────────────────────────────────────────────────────────

#[test]
fn a_lower_epoch_doc_is_refused() {
	let dir = tmp("fence");
	let root = root_key();
	let fed = fed(&dir, &root);
	let (doc, _, _) = two_households();

	let first = fed.sign(&root, &doc).unwrap();
	assert_eq!(fed.doc().unwrap().epoch, 1);
	let second = fed.sign(&root, &doc).unwrap();
	assert_eq!(fed.doc().unwrap().epoch, 2);

	match fed.accept(&first) {
		Err(PoolError::StaleSeq { have, got }) => assert_eq!((have, got), (2, 1)),
		other => panic!("a replayed record must be fenced, got {other:?}"),
	}
	// …and the record in force did not move.
	assert_eq!(fed.doc().unwrap().epoch, 2);
	assert_eq!(second.verify(&root.public()).unwrap().epoch, 2);
}

#[test]
fn the_same_doc_redelivered_is_free_but_a_fork_is_refused() {
	let dir = tmp("fork");
	let root = root_key();
	let fed = fed(&dir, &root);
	let (doc, _, south) = two_households();
	let signed = fed.sign(&root, &doc).unwrap();

	fed
		.accept(&signed)
		.expect("redelivery is normal and must be free");

	// A fork has a digest of its own, and `Fed::accept` takes the lower one.
	// This test is about the losing side, so pick a body that loses.
	let losing = (0..64).find_map(|i| {
		let mut f = doc.clone();
		f.epoch = 1;
		f.boxes.get_mut(&south).unwrap().household = format!("elsewhere-{i}");
		let f = SignedDoc::sign(&root, &f).unwrap();
		(f.digest() >= signed.digest()).then_some(f)
	});
	let forked = losing.expect("a fork on the losing side of the tiebreak exists");
	assert!(
		matches!(fed.accept(&forked), Err(PoolError::Refused(_))),
		"a fork that loses the tiebreak is refused, and the record in force stands"
	);
	assert_eq!(fed.doc().unwrap().epoch, 1);
}

#[test]
fn the_fence_survives_a_crash_between_the_doc_and_the_epoch_file() {
	let dir = tmp("crash");
	let root = root_key();
	let (doc, _, _) = two_households();
	{
		let fed = fed(&dir, &root);
		fed.sign(&root, &doc).unwrap();
		fed.sign(&root, &doc).unwrap();
	}
	// The crash: the record landed at epoch 2, the fence file didn't.
	fs::remove_file(dir.join(FED_DIR).join(EPOCH_FILE)).unwrap();

	let fed = fed(&dir, &root);
	assert_eq!(
		fed.seen_epoch(),
		2,
		"the record's own epoch is the fence's floor, so the window closes itself"
	);
	let stale = SignedDoc::sign(&root, &{
		let mut d = doc.clone();
		d.epoch = 1;
		d
	})
	.unwrap();
	assert!(matches!(
		fed.accept(&stale),
		Err(PoolError::StaleSeq { .. })
	));
}

#[test]
fn succession_spells_the_fence_once() {
	let root = root_key();
	let (doc, south, _) = two_households();
	let at = |epoch: u64| {
		let mut d = doc.clone();
		d.epoch = epoch;
		SignedDoc::sign(&root, &d).unwrap()
	};

	let one = at(1);
	let two = at(2);
	assert_eq!(one.succession(None).unwrap(), Succession::Newer);
	assert_eq!(two.succession(Some(&one)).unwrap(), Succession::Newer);
	assert_eq!(one.succession(Some(&two)).unwrap(), Succession::Stale);
	assert_eq!(one.succession(Some(&one)).unwrap(), Succession::Same);

	// A fork: two different bodies at one epoch. The lower digest wins,
	// whichever side of the pair you ask — the same answer
	// `fence_by_delivery` picks.
	let mut flipped = doc.clone();
	flipped.epoch = 1;
	flipped.boxes.get_mut(&south).unwrap().household = "elsewhere".into();
	let fork = SignedDoc::sign(&root, &flipped).unwrap();
	assert_ne!(fork, one);
	let (winner, loser) = if one.digest() < fork.digest() {
		(&one, &fork)
	} else {
		(&fork, &one)
	};
	assert_eq!(winner.succession(Some(loser)).unwrap(), Succession::Fork);
	assert_eq!(loser.succession(Some(winner)).unwrap(), Succession::Loses);
}

#[test]
fn the_epoch_is_readable_off_the_envelope_without_a_parse() {
	let (mut doc, _, _) = two_households();
	doc.epoch = 48;
	let signed = SignedDoc::sign(&root_key(), &doc).unwrap();
	assert_eq!(signed.epoch().unwrap(), 48);
	assert_eq!(signed.epoch().unwrap(), signed.parse().unwrap().epoch);
}

#[test]
fn a_box_knows_which_node_it_is_exactly_once() {
	let dir = tmp("me");
	let root = root_key();
	let (doc, north, _) = two_households();
	let fed = Fed::open(&dir, root.public()).unwrap().as_node(key(1));
	assert_eq!(fed.me(), None, "no record, no name");
	fed.sign(&root, &doc).unwrap();
	assert_eq!(fed.me().as_deref(), Some(north.as_str()));
	assert_eq!(fed.my_tier(), Some(Tier::Root));

	let stranger = Fed::open(&dir, root.public()).unwrap().as_node(key(9));
	assert_eq!(
		stranger.me(),
		None,
		"a box not enrolled in the record in force is not federated, and says so"
	);
}

#[test]
fn a_box_with_no_doc_is_a_federation_of_zero_and_that_is_fine() {
	let dir = tmp("empty");
	let fed = fed(&dir, &root_key());
	assert!(fed.doc().is_none());
	assert_eq!(fed.seen_epoch(), 0);
	assert!(fed.signed().unwrap().is_none());
}

#[test]
fn signing_with_the_wrong_root_is_refused_before_anything_is_written() {
	let dir = tmp("wrongroot");
	let fed = fed(&dir, &root_key());
	let (doc, _, _) = two_households();
	assert!(matches!(
		fed.sign(&RootKey::from_bytes([9u8; 32]), &doc),
		Err(PoolError::Signature(_))
	));
	assert!(fed.doc().is_none(), "nothing was written");
}

#[test]
fn first_boot_signs_a_federation_of_one() {
	let dir = tmp("bootstrap");
	let root = root_key();
	let fed = fed(&dir, &root);
	let me = Doc::node_name(&key(1));
	fed
		.sign(
			&root,
			&Doc::bootstrap_at(&me, key(1), "home", vec!["http://home.example:4000".into()]),
		)
		.unwrap();

	let doc = fed.doc().unwrap();
	assert_eq!(doc.epoch, 1);
	assert_eq!(doc.enrolled(), vec![key(1)]);
	assert_eq!(doc.node(&me).unwrap().tier(), Tier::Root);
	assert_eq!(
		doc.owner_of("chunk"),
		None,
		"the defaults name no single writer, so the pen is nobody's in particular"
	);
	assert!(
		doc.writable_by("chunk", &me),
		"and writes its own bare datasets"
	);
	assert_eq!(
		doc.holders_of(&address(1), "chunk").len(),
		1,
		"blobs: 2 against one box is a shortfall, not an error"
	);
}

// ── the roads (FED-11) ─────────────────────────────────────────────────

/// A founding box that knows its door writes it into its own entry at epoch
/// 1, so the second box has somebody to dial the day it joins. The join
/// ceremony used to leave both entries address-less, and no wire formed
/// until an operator signed one in by hand.
#[test]
fn a_founding_box_records_the_door_it_was_given() {
	let me = Doc::node_name(&key(1));
	let doc = Doc::bootstrap_at(&me, key(1), "home", vec![
		"http://north.example:4000".into(),
	]);
	assert_eq!(doc.node(&me).unwrap().at, vec!["http://north.example:4000"]);
	let signed = SignedDoc::sign(&root_key(), &doc).unwrap();
	assert!(
		signed.doc.contains("north.example:4000"),
		"in the signed body, not a cache: {}",
		signed.doc
	);
	// …and the plain bootstrap is a box that knows none, which is still a
	// body you can build — `check` is what refuses to sign it.
	assert!(
		Doc::bootstrap(&me, key(1), "home")
			.node(&me)
			.unwrap()
			.at
			.is_empty()
	);
}

/// A wire needs one address between two boxes — whichever side lists it,
/// the other dials. Neither is the pair nobody connects.
#[test]
fn a_wire_forms_when_either_side_lists_an_address() {
	let (mut doc, north, south) = two_households();
	doc.boxes.get_mut(&north).unwrap().at.clear();
	assert!(
		!doc.wire_between(&north, &south),
		"two address-less entries: nobody dials"
	);
	doc.boxes.get_mut(&north).unwrap().at = vec!["http://north.example:4000".into()];
	assert!(
		doc.wire_between(&north, &south),
		"north listed one, so south dials it"
	);
	assert!(doc.wire_between(&south, &north), "…in either order");
	doc.boxes.get_mut(&north).unwrap().at.clear();
	doc.boxes.get_mut(&south).unwrap().at = vec!["http://south.example:4000".into()];
	assert!(
		doc.wire_between(&north, &south),
		"or south listed one, and north dials"
	);
	assert!(
		!doc.wire_between(&north, &north),
		"a box is not a wire to itself"
	);
	assert!(
		!doc.wire_between(&north, "zzzzz"),
		"nor to a name the record doesn't know"
	);
}

// ── the wire's ceiling, at signing time (FED-7) ────────────────────────

/// A box as a family actually enrolls one: one dialable address, a
/// household, member tier. The realistic size per row is what decides how
/// many of them one record holds.
fn realistic(byte: u8) -> BoxEntry {
	BoxEntry {
		at: vec![format!("https://house-{byte}.example.net:4000")],
		..node(key(byte), &format!("house-{byte}"), Tier::Member)
	}
}

/// **What `sign` accepts, the wire carries — and one box past the ceiling
/// is refused at signing time, never at send.** Nothing checked size at
/// sign; `Wire::encode` refused the record later, in a log line, and a fleet
/// that grew past ~a dozen boxes looked healthy (beacons flow) and stopped
/// converging on epochs. The refusal has to be where the human is: the
/// click, the `doc sign`, the ceremony.
#[test]
fn a_doc_is_refused_at_signing_time_the_moment_it_outgrows_the_wire() {
	let root = root_key();
	let north = Doc::node_name(&key(1));
	let mut doc = Doc::bootstrap_at(&north, key(1), "house-1", vec![
		"https://house-1.example.net:4000".into(),
	]);
	let mut last_fit: Option<Doc> = None;
	for byte in 2..=200u8 {
		doc
			.boxes
			.insert(Doc::node_name(&key(byte)), realistic(byte));
		match SignedDoc::sign(&root, &doc) {
			Ok(signed) => {
				assert!(
					Wire::Doc(signed).encode().is_ok(),
					"{} boxes signed, and the wire refuses to carry it",
					doc.boxes.len()
				);
				last_fit = Some(doc.clone());
			},
			Err(PoolError::Refused(why)) => {
				let fits = last_fit.expect("at least a federation of one fits");
				assert!(
					why.contains("bytes"),
					"the refusal names the count, so a human knows how far over: {why}"
				);
				// The wire's `WIRE_MAX_BYTES` doc comment promises "a record
				// for a family-sized federation, with room to spare".
				assert!(
					fits.boxes.len() >= 12,
					"a family-sized federation fits: only {} realistic boxes did",
					fits.boxes.len()
				);
				// …and `Fed::sign` refuses before it writes anything.
				let dir = tmp("ceiling");
				let fed = fed(&dir, &root);
				fed.sign(&root, &fits).unwrap();
				assert!(
					matches!(fed.sign(&root, &doc), Err(PoolError::Refused(_))),
					"one box past the ceiling"
				);
				assert_eq!(
					fed.doc().unwrap().epoch,
					1,
					"nothing was written: the record in force did not move"
				);
				assert_eq!(fed.seen_epoch(), 1, "and the fence didn't either");
				return;
			},
			Err(other) => panic!("a record that outgrows the wire is a refusal, got {other:?}"),
		}
	}
	panic!("200 realistic boxes signed under the wire's ceiling, which is not this format");
}

// ── one signer at a time (FED-9) ───────────────────────────────────────

/// **An approval based on a record that moved is refused, not re-signed over
/// the change it never saw.** Two admins read epoch 1; the first signs 2;
/// the second's edit still carries epoch 1 as its base. Signing it at 3
/// would quietly drop the first approval — one enrollment vanishes — so it
/// is refused with both epochs named, and goes through once re-based.
#[test]
fn an_approval_based_on_a_doc_that_moved_is_refused_not_signed_over_it() {
	let dir = tmp("stale_base");
	let root = root_key();
	let fed = fed(&dir, &root);
	let (base, _, _) = two_households();
	fed.sign(&root, &base).unwrap();
	let (east, west) = (Doc::node_name(&key(3)), Doc::node_name(&key(4)));

	// Both admins read the record in force at epoch 1.
	let read_by_a = (*fed.doc().unwrap()).clone();
	let read_by_b = read_by_a.clone();

	let mut first = read_by_a;
	first
		.boxes
		.insert(east.clone(), node(key(3), "east", Tier::Member));
	fed.sign(&root, &first).unwrap();

	let mut second = read_by_b;
	second
		.boxes
		.insert(west.clone(), node(key(4), "west", Tier::Member));
	match fed.sign(&root, &second) {
		Err(PoolError::Refused(why)) => assert!(
			why.contains("epoch 2") && why.contains("epoch 1"),
			"both epochs, so the admin knows what happened: {why}"
		),
		other => panic!("a stale base must be refused, got {other:?}"),
	}
	let doc = fed.doc().unwrap();
	assert_eq!(doc.epoch, 2, "the record in force did not move");
	assert!(doc.boxes.contains_key(&east), "the first approval stands");
	assert!(!doc.boxes.contains_key(&west));

	// Re-based on the record in force, the same edit goes through.
	let mut rebased = (*doc).clone();
	rebased
		.boxes
		.insert(west.clone(), node(key(4), "west", Tier::Member));
	fed.sign(&root, &rebased).unwrap();
	let doc = fed.doc().unwrap();
	assert_eq!(doc.epoch, 3);
	assert!(doc.boxes.contains_key(&east) && doc.boxes.contains_key(&west));
}

/// **Concurrent approvals never both sign one epoch, and none vanishes.**
/// Eight handles over one `fed/` — eight processes, as far as the on-disk
/// state can tell, since each holds its own mutex — each approving the same
/// way a human would: read the record in force, edit, sign, and start again
/// from the record in force when told it moved. Every edit is in the final
/// record, one epoch apart, and no reader ever met a torn file.
#[test]
fn concurrent_approvals_never_both_sign_one_epoch_and_none_vanishes() {
	const HANDLES: u8 = 8;
	const ROUNDS: u32 = 8;
	let dir = tmp("race");
	let root = root_key();
	let (base, _, _) = two_households();
	fed(&dir, &root).sign(&root, &base).unwrap();

	std::thread::scope(|s| {
		for i in 0..HANDLES {
			let (dir, root) = (&dir, &root);
			s.spawn(move || {
				let fed = Fed::open(dir, root.public()).unwrap();
				let mine = Doc::node_name(&key(10 + i));
				for round in 1..=ROUNDS {
					let mut signed = false;
					for _attempt in 0..200 {
						// `reload` reads the file, so a torn one fails right here.
						let current = fed.reload().unwrap().expect("a record in force");
						let mut next = (*current).clone();
						let entry = next
							.boxes
							.entry(mine.clone())
							.or_insert_with(|| node(key(10 + i), &format!("house-{i}"), Tier::Member));
						entry.share = round;
						match fed.sign(root, &next) {
							Ok(_) => {
								signed = true;
								break;
							},
							Err(PoolError::Refused(why)) => {
								assert!(why.contains("moved"), "the one refusal there is: {why}")
							},
							Err(other) => panic!("{other}"),
						}
					}
					assert!(signed, "handle {i} never got round {round} in");
				}
			});
		}
	});

	let doc = fed(&dir, &root).doc().unwrap();
	for i in 0..HANDLES {
		let share = doc
			.boxes
			.get(&Doc::node_name(&key(10 + i)))
			.map(|e| e.share);
		assert_eq!(
			share,
			Some(ROUNDS),
			"handle {i}'s last approval is in force"
		);
	}
	assert_eq!(
		doc.epoch,
		1 + u64::from(HANDLES) * u64::from(ROUNDS),
		"one epoch per approval, none shared"
	);
	let leftovers: Vec<_> = fs::read_dir(dir.join(FED_DIR))
		.unwrap()
		.flatten()
		.map(|e| e.file_name().to_string_lossy().into_owned())
		.filter(|n| n.contains(".part"))
		.collect();
	assert!(
		leftovers.is_empty(),
		"every part was renamed away: {leftovers:?}"
	);
}

/// **An accept from a base that moved is refused, not tiebroken** — the
/// flip's shape (FED-9 × FED-4b): a record minted at N+1 from N, held while
/// the old owner confirms, accepted only then. An approval that signed N+1
/// in between used to meet it at the tiebreak; from its base it is refused
/// with the sentence `Fed::sign` gives, and the record in force is
/// untouched. The bytes already in force are the one exception: the
/// self-fence delivered them, and a redelivery is free.
#[test]
fn an_accept_from_a_base_that_moved_is_refused_not_tiebroken() {
	let dir = tmp("base_moved");
	let root = root_key();
	let (base, north, _) = two_households();
	let fed = fed(&dir, &root);
	fed.sign(&root, &base).unwrap();
	let planned = (*fed.doc().unwrap()).clone();
	let checkout = |doc: &Doc, epoch: u64| {
		let mut next = doc.clone();
		next.epoch = epoch;
		next.datasets.insert("chunk".into(), DatasetEntry {
			write: Some(Write::Boxes(vec![north.clone()])),
			..Default::default()
		});
		SignedDoc::sign(&root, &next).unwrap()
	};

	// The flip's record, minted from epoch 1 — and, while its old owner was
	// confirming, an approval that took epoch 2.
	let flip = checkout(&planned, 2);
	let mut approval = planned.clone();
	approval
		.boxes
		.insert(Doc::node_name(&key(3)), node(key(3), "east", Tier::Member));
	fed.sign(&root, &approval).unwrap();

	match fed.accept_from_base(&flip, 1) {
		Err(PoolError::Refused(why)) => assert!(
			why.contains("moved") && why.contains("epoch 2") && why.contains("epoch 1"),
			"both epochs, the same sentence a stale signature gets: {why}"
		),
		other => panic!("a moved base is refused, got {other:?}"),
	}
	let doc = fed.doc().unwrap();
	assert_eq!(doc.epoch, 2, "the record in force did not move");
	assert!(
		doc.boxes.contains_key(&Doc::node_name(&key(3))),
		"the approval stands, whichever digest is lower"
	);
	assert!(doc.datasets.is_empty(), "the flip never took force");

	// From the base in force the same flip lands…
	let again = checkout(&doc, 3);
	fed.accept_from_base(&again, 2).unwrap();
	assert_eq!(fed.doc().unwrap().epoch, 3);
	// …and the bytes already in force are free from any base: the old
	// owner that is this very box took them through the box in the fence.
	fed
		.accept_from_base(&again, 2)
		.expect("a redelivery of the record in force is free");
}

/// **An unreadable record is not "no record".** A box with no record on
/// disk takes any base at signing — that is how a wiped record re-bootstraps
/// above its fence — and `Fed::signed` used to answer "none" for *any* read
/// error, so a permission blip on `doc.json` made the next signature
/// base-less. The fence file still bounded the epoch, so nothing rewound;
/// but a sign that should have been refused went through. Anything but "not
/// there" is held (P1), the way boot already holds it (FED-2).
#[test]
fn an_unreadable_doc_is_refused_not_mistaken_for_none() {
	use std::os::unix::fs::PermissionsExt;
	let dir = tmp("unreadable");
	let root = root_key();
	let (doc, _, _) = two_households();
	let fed = fed(&dir, &root);
	fed.sign(&root, &doc).unwrap();

	let path = dir.join(FED_DIR).join(DOC_FILE);
	let readable = fs::metadata(&path).unwrap().permissions();
	fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
	if fs::read(&path).is_ok() {
		// Root reads anything; the assertion below would be about nothing.
		fs::set_permissions(&path, readable).unwrap();
		eprintln!("running as root; an unreadable file can't be staged");
		return;
	}
	assert!(
		matches!(fed.signed(), Err(PoolError::Io(_))),
		"a record that can't be read is an error, not an absence"
	);
	assert!(
		fed.sign(&root, &doc).is_err(),
		"and nothing signs over a record it couldn't read"
	);
	fs::set_permissions(&path, readable).unwrap();
	assert!(
		fed.signed().unwrap().is_some(),
		"readable again, it is the record it always was"
	);
	fed.sign(&root, &doc).expect("and signing resumes");
}

/// The temp name beside `doc.json` carries the pid, so the CLI signing beside
/// the daemon can never truncate the daemon's half-written bytes (POOL-3's
/// helper, reused).
#[test]
fn the_doc_write_uses_a_part_name_no_other_writer_shares() {
	let path = Path::new("/pool/fed").join(DOC_FILE);
	let (a, b) = (pool::store::part_of(&path), pool::store::part_of(&path));
	let name = a.file_name().unwrap().to_string_lossy().into_owned();
	assert!(
		name.starts_with(&format!("{DOC_FILE}.{}-", std::process::id())),
		"{name}"
	);
	assert_ne!(a, b, "and two writes in one process get two names");
}

// ── an unreadable record at boot (FED-2) ───────────────────────────────

/// **A box that ever held a record is told apart from one that never did.**
/// That is the question boot asks before it decides what an unreadable one
/// means: never held → a federation of zero, solo; held and unreadable →
/// fenced. The fence file counts, since it outlives a wiped record on
/// purpose.
#[test]
fn a_box_that_ever_held_a_doc_is_told_apart_from_one_that_never_did() {
	let dir = tmp("held");
	let root = root_key();
	assert!(!Fed::held_a_doc(&dir), "a fresh box");
	let fed = fed(&dir, &root);
	assert!(!Fed::held_a_doc(&dir), "an opened fed/ with nothing in it");
	fed.sign(&root, &two_households().0).unwrap();
	assert!(Fed::held_a_doc(&dir));

	let doc = dir.join(FED_DIR).join(DOC_FILE);
	fs::write(&doc, "{\"doc\": \"epoch = 1").unwrap();
	assert!(
		Fed::open(&dir, root.public()).is_err(),
		"the torn record refuses to open, which is the branch boot has to classify"
	);
	assert!(Fed::held_a_doc(&dir), "torn is held, not absent");

	fs::remove_file(&doc).unwrap();
	assert!(
		Fed::held_a_doc(&dir),
		"wiped is held too: the fence remembers"
	);
}

/// **A closed fed serves every read and refuses every write, with the
/// reason.** No record in force, so nothing routes anywhere but here — and
/// no writer to name, so there is nobody to stage a journaled write for
/// either.
#[test]
fn a_closed_fed_serves_reads_and_refuses_every_write() {
	let dir = tmp("closed");
	let fed = Arc::new(Fed::closed(&dir, "Your record can't be read."));
	assert!(fed.doc().is_none(), "nothing is in force");
	assert!(fed.me().is_none());

	let fence = Fence::of(fed.clone(), "chunk");
	assert!(fence.check(false).is_ok(), "reads are always served");
	let refused = fence.check(true).unwrap_err();
	assert!(
		refused.to_string().contains("can't be read"),
		"the refusal is the reason, not a pen move: {refused}"
	);
	assert!(
		refused.owner.is_empty() && refused.addrs.is_empty(),
		"and names no writer to redirect to"
	);
	assert!(
		matches!(fence.verdict("chunk", true, true), Verdict::Fenced(_)),
		"a journaled write is refused too: nobody to stage it for"
	);
	assert!(matches!(
		fence.verdict("chunk", false, false),
		Verdict::Write
	));
	// A bare, unowned dataset is no exception — with no record there is no
	// telling which datasets an override had signed away.
	assert!(Fence::of(fed, "auth").check(true).is_err());
}

/// The carve-out the base check in [`Fed::sign`] keeps: a box whose record
/// was wiped but whose fence survived re-bootstraps *above* the fence, not
/// at 1 — `talebox::doc::bootstrap` relies on it.
#[test]
fn a_wiped_doc_re_bootstraps_above_its_fence() {
	let dir = tmp("wiped");
	let root = root_key();
	let (doc, north, _) = two_households();
	{
		let fed = fed(&dir, &root);
		fed.sign(&root, &doc).unwrap();
		fed.sign(&root, &doc).unwrap();
	}
	fs::remove_file(dir.join(FED_DIR).join(DOC_FILE)).unwrap();
	let fed = fed(&dir, &root);
	assert!(fed.doc().is_none());
	let signed = fed
		.sign(
			&root,
			&Doc::bootstrap_at(&north, key(1), "north", vec![
				"http://north.example:4000".into(),
			]),
		)
		.expect("epoch 1 claims no base against a wiped record");
	assert_eq!(signed.epoch().unwrap(), 3, "above the fence, not at 1");
}

// ── the client's projection ────────────────────────────────────────────

/// F0's one pin: whatever `client::record` projects out of a signed record,
/// `Doc`'s own parse of the same bytes agrees on every field a client dials
/// with. The client cannot reach `common`
/// (`pool::tests::the_pool_never_reaches_the_app`), so this test is what
/// keeps its projection from becoming a second spelling.
#[test]
fn the_clients_projection_agrees_with_doc_on_every_dialed_field() {
	let root = root_key();
	let (mut doc, north, south) = two_households();
	// Give the projection something to lose: two roads on the root box, and
	// a mobile member with a road of its own.
	doc.boxes.get_mut(&north).unwrap().at = vec![
		"https://north.example:4443".into(),
		"north.example:4000".into(),
	];
	{
		let entry = doc.boxes.get_mut(&south).unwrap();
		entry.mobile = true;
		entry.at = vec!["https://south.example".into()];
	}
	let signed = SignedDoc::sign(&root, &doc).unwrap();
	doc.root = root.public();

	// Over the wire it goes as JSON — the exact bytes `fed/doc.json` and a
	// box's `GET /f/<root>` carry.
	let json = serde_json::to_string(&signed).unwrap();
	let theirs: client::record::SignedRecord = serde_json::from_str(&json).unwrap();
	assert_eq!(
		serde_json::to_string(&theirs).unwrap(),
		json,
		"the envelope is byte-identical both ways"
	);

	// The fence can read the epoch off the bytes without a body parse, and
	// the fork tiebreak is the same 32 bytes.
	assert_eq!(theirs.epoch().unwrap(), signed.epoch().unwrap());
	assert_eq!(theirs.digest(), signed.digest());

	let view = theirs.verify(&root.public()).unwrap();
	assert_eq!(
		client::record::RECORD_FORMAT,
		DOC_FORMAT,
		"one format number, not two"
	);
	assert_eq!(view.format, doc.format);
	assert_eq!(view.epoch, doc.epoch);
	assert_eq!(view.root, doc.root);
	assert_eq!(view.boxes.len(), doc.boxes.len());
	for (name, entry) in &doc.boxes {
		let seen = view
			.boxes
			.get(name)
			.unwrap_or_else(|| panic!("the projection lost box '{name}'"));
		assert_eq!(seen.key, entry.key, "box '{name}': key");
		assert_eq!(seen.at, entry.at, "box '{name}': addresses");
		assert_eq!(seen.root, entry.root, "box '{name}': root");
		assert_eq!(seen.blind, entry.blind, "box '{name}': blind");
		assert_eq!(seen.mobile, entry.mobile, "box '{name}': mobile");
	}
}

/// **The pocket reads the epoch where the pen wrote it.** A pocket keeps one
/// doc slot and advances it only when a carried copy reads newer, so a
/// reader reaching into the envelope for an epoch the writer never emits
/// freezes the slot at whatever it first took. The epoch lives inside the
/// signed TOML body; the client's two readers must agree on that.
#[test]
fn the_pocket_reads_the_doc_epoch_off_the_signed_body() {
	let root = root_key();
	let (mut doc, ..) = two_households();
	doc.epoch = 4;
	let signed = SignedDoc::sign(&root, &doc).unwrap();
	let wire = serde_json::to_value(&signed).unwrap();
	assert_eq!(client::pocket::doc_epoch(&wire), Some(4));
	// A body with no epoch is not an epoch-0 one.
	let bare = serde_json::json!({"doc": "format = 1\n", "root": "aa", "sig": "bb"});
	assert_eq!(client::pocket::doc_epoch(&bare), None);
}

// ── the spec in the docs ───────────────────────────────────────────────

/// `docs/doc_format.toml` is the record, field by field — the spec a human
/// reads before writing one by hand, and the one `family.md` cites. Nothing
/// compiled it, so it could only drift in silence: a field added to `Doc`
/// would live in serde's derive and the spec would go on describing the
/// record that was. This is the compiler for it.
///
/// The shape is compared against what serde *writes*, not against a list kept
/// here — a second list would drift one edit later. JSON reads the field
/// names out (TOML has no null, and a dataset entry is all `Option`s), from a
/// value with every field carrying something, so a `skip_serializing_if`
/// cannot hide a name.
fn written_fields<T: serde::Serialize>(value: &T) -> BTreeSet<String> {
	serde_json::to_value(value)
		.expect("a record serializes")
		.as_object()
		.expect("a record is a table")
		.keys()
		.cloned()
		.collect()
}

/// A box with every field carrying something, so the comparison sees all of
/// them whatever serde skips when a field is empty.
fn a_box_with_every_field() -> BoxEntry {
	BoxEntry {
		key: key(7),
		household: "north".to_owned(),
		share: 4,
		at: vec!["https://tuvok.example.net".to_owned()],
		root: true,
		blind: true,
		mobile: true,
		pin: vec!["chunk".to_owned()],
	}
}

/// The keys a spec section's example tables show, unioned across them — an
/// example names what it wants to teach, so one box shows `blind` and the
/// next shows `pin`.
fn shown_in(spec: &toml::Table, section: &str) -> BTreeSet<String> {
	spec
		.get(section)
		.and_then(|v| v.as_table())
		.unwrap_or_else(|| panic!("docs/doc_format.toml should show [{section}.*]"))
		.values()
		.flat_map(|entry| {
			entry
				.as_table()
				.unwrap_or_else(|| panic!("[{section}.*] should be tables"))
				.keys()
				.cloned()
		})
		.collect()
}

#[test]
fn the_record_s_spec_in_the_docs_names_every_field_the_type_writes() {
	let path = Path::new(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/../docs/doc_format.toml"
	));
	let text = fs::read_to_string(path).expect("docs/doc_format.toml should be readable");
	let spec: toml::Table = text.parse().expect("docs/doc_format.toml should parse");

	// The record itself: one key per field, and no key without a field.
	let record = Doc {
		format: DOC_FORMAT,
		epoch: 1,
		root: key(7),
		listing: true,
		dataset_defaults: DatasetPolicy::default(),
		boxes: [("tuvok".to_owned(), a_box_with_every_field())]
			.into_iter()
			.collect(),
		datasets: [("samn".to_owned(), DatasetEntry::default())]
			.into_iter()
			.collect(),
	};
	assert_eq!(
		spec.keys().cloned().collect::<BTreeSet<_>>(),
		written_fields(&record),
		"the record's top-level keys and Doc's fields have parted; the spec is \
		 the page a human reads before writing a record by hand"
	);

	// A box, a dataset's defaults, and a dataset's overrides.
	assert_eq!(
		shown_in(&spec, "boxes"),
		written_fields(&a_box_with_every_field()),
		"the [boxes.*] examples no longer show every field of BoxEntry"
	);
	assert_eq!(
		spec
			.get("dataset_defaults")
			.and_then(|v| v.as_table())
			.expect("[dataset_defaults] should be a table")
			.keys()
			.cloned()
			.collect::<BTreeSet<_>>(),
		written_fields(&DatasetPolicy::default()),
		"[dataset_defaults] no longer shows every field of DatasetPolicy"
	);
	// A dataset names only what differs, so its examples are a *subset* — but
	// every field one may name has to be named somewhere in the spec (three
	// are keys under `[datasets.samn]`; `history` is the paragraph below
	// them, and a key under the defaults).
	let overrides = shown_in(&spec, "datasets");
	let fields = written_fields(&DatasetEntry::default());
	assert!(
		overrides.is_subset(&fields),
		"[datasets.*] names something DatasetEntry has not got: {:?}",
		overrides.difference(&fields).collect::<Vec<_>>()
	);
	for field in &fields {
		assert!(
			text.contains(field.as_str()),
			"DatasetEntry::{field} is not named anywhere in the spec"
		);
	}
}
