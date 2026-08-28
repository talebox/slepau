//! The doc's load-bearing refusals, pinned.
//!
//! These are the tests the plan asks for by name: sign/verify round-trip,
//! lower-epoch refusal, the default ownership rule and its exception,
//! unknown prefix = local, a tampered doc refused, and the fence surviving
//! a crash between writing the doc and writing the fence.

use std::{
	fs,
	path::{Path, PathBuf},
	sync::atomic::{AtomicU32, Ordering},
};

use pool::{Policy, PoolError, Spread, release::RootKey, seal::Address};

use super::*;

// ── scaffolding ────────────────────────────────────────────────────────

static N: AtomicU32 = AtomicU32::new(0);

/// A directory that removes itself. `pool`'s tests have the same one; it is
/// four lines and importing it would make `pool` export a test helper.
struct TmpDir(PathBuf);
impl std::ops::Deref for TmpDir {
	type Target = Path;
	fn deref(&self) -> &Path { &self.0 }
}
impl Drop for TmpDir {
	fn drop(&mut self) { fs::remove_dir_all(&self.0).ok(); }
}

fn tmp(what: &str) -> TmpDir {
	let n = N.fetch_add(1, Ordering::SeqCst);
	let dir = std::env::temp_dir().join(format!("fed-{what}-{}-{n}", std::process::id()));
	fs::remove_dir_all(&dir).ok();
	fs::create_dir_all(&dir).unwrap();
	TmpDir(dir)
}

fn key(byte: u8) -> [u8; 32] { [byte; 32] }

fn node(pk: [u8; 32], household: &str, caps: &[&str]) -> NodeEntry {
	NodeEntry {
		addrs: vec![],
		node_pk: pk,
		household: household.into(),
		caps: caps.iter().map(|c| c.to_string()).collect(),
		weight: 1,
		pin: vec![],
	}
}

/// A two-household doc: north is root+member, south is a plain member.
fn two_households() -> (Doc, String, String) {
	let north = Doc::node_name(&key(1));
	let south = Doc::node_name(&key(2));
	let mut doc = Doc::bootstrap(&north, key(1), "north");
	doc
		.nodes
		.insert(south.clone(), node(key(2), "south", &[CAP_MEMBER]));
	(doc, north, south)
}

fn fed(dir: &Path, root: &RootKey) -> Fed { Fed::open(dir, root.public()).unwrap() }

fn root_key() -> RootKey { RootKey::from_bytes([7u8; 32]) }

// ── format and signature ───────────────────────────────────────────────

#[test]
fn a_doc_round_trips_through_toml_and_a_signature() {
	let root = root_key();
	let (doc, north, _) = two_households();
	let signed = SignedDoc::sign(&root, &doc).unwrap();
	let back = signed.verify(&root.public()).unwrap();
	assert_eq!(back, doc, "TOML is a lossless round trip for the whole doc");
	assert_eq!(back.node(&north).unwrap().tier(), Tier::Root);
	assert!(
		signed.doc.contains("epoch = 1"),
		"the fence is spelled `epoch` in the file a human reads: {}",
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
		"a doc whose text moved must not verify"
	);
	assert!(south.len() == 5, "node names are one quint");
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

#[test]
fn a_doc_from_the_future_is_refused_rather_than_guessed_at() {
	let mut doc = two_households().0;
	doc.format = DOC_FORMAT + 1;
	assert!(matches!(doc.check(), Err(PoolError::FromTheFuture { .. })));
}

#[test]
fn the_grammar_is_closed_on_both_ends() {
	let mut doc = two_households().0;
	// A node name that isn't a quint would make an ID's prefix ambiguous.
	doc
		.nodes
		.insert("northbox".into(), node(key(3), "north", &[]));
	assert!(matches!(doc.check(), Err(PoolError::Format(_))));

	let mut doc = two_households().0;
	doc
		.nodes
		.insert(Doc::node_name(&key(3)).clone(), node(key(1), "n", &[]));
	assert!(
		matches!(doc.check(), Err(PoolError::Format(_))),
		"two nodes sharing a key is two names for one signer"
	);
}

// ── the default ownership rule ─────────────────────────────────────────

#[test]
fn nodes_own_what_they_mint() {
	let (doc, north, south) = two_households();
	assert_eq!(
		doc.owner_of(&format!("{north}/chunk")),
		Some(north.as_str())
	);
	assert_eq!(
		doc.owner_of(&format!("{south}/chunk")),
		Some(south.as_str())
	);
}

#[test]
fn the_exception_table_wins_because_that_is_what_a_checkout_writes() {
	let (mut doc, north, south) = two_households();
	let dataset = format!("{north}/chunk");
	doc.datasets.insert(dataset.clone(), DatasetEntry {
		owner: south.clone(),
		policy: None,
	});
	assert_eq!(doc.owner_of(&dataset), Some(south.as_str()));
	assert!(doc.writable_by(&dataset, &south));
	assert!(
		!doc.writable_by(&dataset, &north),
		"the ex-owner is fenced the moment it reads this doc"
	);
}

#[test]
fn an_unknown_prefix_is_local_not_a_refusal() {
	let (doc, _, _) = two_households();
	// Chapter 2's bare names, and the one deliberately global dataset.
	assert_eq!(doc.owner_of("chunk"), None);
	assert_eq!(doc.owner_of("auth"), None);
	// A prefix that names no node in this doc: not federated, so ours.
	assert_eq!(doc.owner_of("kilim/chunk"), None);
	assert!(doc.writable_by("chunk", "whoever"));
}

#[test]
fn an_exception_naming_a_stranger_is_refused_at_signing_time() {
	let (mut doc, north, _) = two_households();
	doc.datasets.insert(format!("{north}/chunk"), DatasetEntry {
		owner: "lusab".into(),
		policy: None,
	});
	assert!(matches!(doc.check(), Err(PoolError::Format(_))));
}

// ── placement ──────────────────────────────────────────────────────────

fn address(byte: u8) -> Address { Address::of(&[byte; 32]) }

#[test]
fn spread_puts_one_copy_in_each_household() {
	let (doc, _, _) = two_households();
	for byte in 0..32u8 {
		let holders = doc.holders_of(&address(byte), "chunk");
		assert_eq!(holders.len(), 2, "copies: 2");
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
	doc.nodes.insert(
		pi.clone(),
		node(key(3), "campsite", &[CAP_MEMBER, CAP_MOBILE]),
	);
	doc.policy.default = Policy {
		copies: 3,
		spread: Spread::Nodes,
		..Default::default()
	};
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
	doc.nodes.get_mut(&south).unwrap().weight = 0;
	let holders = doc.holders_of(&address(1), "chunk");
	assert!(!holders.iter().any(|(n, _)| *n == south));
}

#[test]
fn a_blind_holder_holds_but_never_serves() {
	let (mut doc, _, _) = two_households();
	let cousin = Doc::node_name(&key(4));
	doc
		.nodes
		.insert(cousin.clone(), node(key(4), "cousin", &[CAP_BLIND]));
	doc.policy.default = Policy {
		copies: 3,
		spread: Spread::Households,
		..Default::default()
	};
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

#[test]
fn a_doc_edit_moves_about_one_nth_of_the_addresses() {
	// The chunker-parameters lesson: a placement change must never silently
	// re-place the world. Rendezvous bounds it at ~1/N; this pins that.
	let (mut doc, _, _) = two_households();
	doc.policy.default = Policy {
		copies: 1,
		spread: Spread::Nodes,
		..Default::default()
	};
	let before: Vec<String> = (0..=255u8)
		.map(|b| doc.holders_of(&address(b), "chunk")[0].0.to_string())
		.collect();

	let third = Doc::node_name(&key(5));
	doc
		.nodes
		.insert(third.clone(), node(key(5), "west", &[CAP_MEMBER]));
	let after: Vec<String> = (0..=255u8)
		.map(|b| doc.holders_of(&address(b), "chunk")[0].0.to_string())
		.collect();

	let moved = before.iter().zip(&after).filter(|(a, b)| a != b).count();
	let onto_new = after.iter().filter(|n| **n == third).count();
	assert_eq!(
		moved, onto_new,
		"every address that moved, moved onto the new node \u{2014} nothing churned \
		 between the nodes that stayed"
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
	assert_eq!(fed.doc().unwrap().doc_epoch, 1);
	let second = fed.sign(&root, &doc).unwrap();
	assert_eq!(fed.doc().unwrap().doc_epoch, 2);

	match fed.accept(&first) {
		Err(PoolError::StaleSeq { have, got }) => assert_eq!((have, got), (2, 1)),
		other => panic!("a replayed doc must be fenced, got {other:?}"),
	}
	// …and the doc in force did not move.
	assert_eq!(fed.doc().unwrap().doc_epoch, 2);
	assert_eq!(second.verify(&root.public()).unwrap().doc_epoch, 2);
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

	let mut forked = doc.clone();
	forked.doc_epoch = 1;
	forked.nodes.get_mut(&south).unwrap().household = "elsewhere".into();
	let forked = SignedDoc::sign(&root, &forked).unwrap();
	assert!(
		matches!(fed.accept(&forked), Err(PoolError::Refused(_))),
		"two different docs at one epoch is a fork, and this plane resolves nothing"
	);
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
	// The crash: the doc landed at epoch 2, the fence file didn't.
	fs::remove_file(dir.join(FED_DIR).join(EPOCH_FILE)).unwrap();

	let fed = fed(&dir, &root);
	assert_eq!(
		fed.seen_epoch(),
		2,
		"the doc's own epoch is the fence's floor, so the window closes itself"
	);
	let stale = SignedDoc::sign(&root, &{
		let mut d = doc.clone();
		d.doc_epoch = 1;
		d
	})
	.unwrap();
	assert!(matches!(
		fed.accept(&stale),
		Err(PoolError::StaleSeq { .. })
	));
}

#[test]
fn the_epoch_is_readable_off_the_envelope_without_a_parse() {
	let (doc, _, _) = two_households();
	let mut doc = doc;
	doc.doc_epoch = 48;
	let signed = SignedDoc::sign(&root_key(), &doc).unwrap();
	assert_eq!(signed.epoch().unwrap(), 48);
	assert_eq!(signed.epoch().unwrap(), signed.parse().unwrap().doc_epoch);
}

#[test]
fn a_box_knows_which_node_it_is_exactly_once() {
	let dir = tmp("me");
	let root = root_key();
	let (doc, north, _) = two_households();
	let fed = Fed::open(&dir, root.public()).unwrap().as_node(key(1));
	assert_eq!(fed.me(), None, "no doc, no name");
	fed.sign(&root, &doc).unwrap();
	assert_eq!(fed.me().as_deref(), Some(north.as_str()));
	assert_eq!(fed.my_tier(), Some(Tier::Root));

	let stranger = Fed::open(&dir, root.public()).unwrap().as_node(key(9));
	assert_eq!(
		stranger.me(),
		None,
		"a box not enrolled in the doc in force is not federated, and says so"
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
		.sign(&root, &Doc::bootstrap(&me, key(1), "home"))
		.unwrap();

	let doc = fed.doc().unwrap();
	assert_eq!(doc.doc_epoch, 1);
	assert_eq!(doc.enrolled(), vec![key(1)]);
	assert_eq!(doc.node(&me).unwrap().tier(), Tier::Root);
	assert_eq!(
		doc.owner_of(&format!("{me}/chunk")),
		Some(me.as_str()),
		"a federation of one still owns what it mints"
	);
	assert!(
		doc.writable_by("chunk", &me),
		"and writes its own bare datasets"
	);
	assert_eq!(
		doc.holders_of(&address(1), "chunk").len(),
		1,
		"copies: 2 against one node is a shortfall, not an error"
	);
}
