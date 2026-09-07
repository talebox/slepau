//! The doc's load-bearing refusals, pinned.
//!
//! These are the tests the plan asks for by name: sign/verify round-trip,
//! lower-epoch refusal, the default ownership rule and its exception,
//! unknown prefix = local, a tampered doc refused, and the fence surviving
//! a crash between writing the doc and writing the fence.

use std::{fs, path::Path, sync::Arc};

use pool::{Policy, PoolError, Spread, release::RootKey, seal::Address};

use super::*;
use crate::{fenced::Fence, stage::Verdict, test_env::TmpDir, wire::Wire};

// ── scaffolding ────────────────────────────────────────────────────────

/// The workspace's one guard (docs/dedup_2026-08-30.md 2.16) — kept on
/// panic with its path announced, gone otherwise.
fn tmp(what: &str) -> TmpDir { TmpDir::new("fed", what) }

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

// ── the roads (FED-11) ─────────────────────────────────────────────────

/// A founding box that knows its door writes it into its own entry at epoch
/// 1, so the second node has somebody to dial the day it joins. The join
/// ceremony used to leave both entries address-less, and no wire formed
/// until an operator signed one in by hand.
#[test]
fn a_founding_box_records_the_door_it_was_given() {
	let me = Doc::node_name(&key(1));
	let doc = Doc::bootstrap_at(&me, key(1), "home", vec![
		"http://north.example:4000".into(),
	]);
	assert_eq!(doc.node(&me).unwrap().addrs, vec![
		"http://north.example:4000"
	]);
	let signed = SignedDoc::sign(&root_key(), &doc).unwrap();
	assert!(
		signed.doc.contains("north.example:4000"),
		"in the signed body, not a cache: {}",
		signed.doc
	);
	// …and the plain bootstrap is a box that knows none, which stays legal.
	assert!(
		Doc::bootstrap(&me, key(1), "home")
			.node(&me)
			.unwrap()
			.addrs
			.is_empty()
	);
}

/// A wire needs one address between two boxes — whichever side lists it,
/// the other dials. Neither is the pair nobody connects.
#[test]
fn a_wire_forms_when_either_side_lists_an_address() {
	let (mut doc, north, south) = two_households();
	assert!(
		!doc.wire_between(&north, &south),
		"two address-less entries: nobody dials"
	);
	doc.nodes.get_mut(&north).unwrap().addrs = vec!["http://north.example:4000".into()];
	assert!(
		doc.wire_between(&north, &south),
		"north listed one, so south dials it"
	);
	assert!(doc.wire_between(&south, &north), "…in either order");
	doc.nodes.get_mut(&north).unwrap().addrs.clear();
	doc.nodes.get_mut(&south).unwrap().addrs = vec!["http://south.example:4000".into()];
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
		"nor to a name the doc doesn't know"
	);
}

// ── the wire's ceiling, at signing time (FED-7) ────────────────────────

/// A node as a family actually enrolls one: one dialable address, a
/// household, member tier. The realistic size per row is what decides how
/// many of them one doc holds.
fn realistic(byte: u8) -> NodeEntry {
	NodeEntry {
		addrs: vec![format!("https://house-{byte}.example.net:4000")],
		..node(key(byte), &format!("house-{byte}"), &[CAP_MEMBER])
	}
}

/// **What `sign` accepts, the wire carries — and one node past the ceiling
/// is refused at signing time, never at send.** Nothing checked size at
/// sign; `Wire::encode` refused the doc later, in a log line, and a fleet
/// that grew past ~a dozen nodes looked healthy (beacons flow) and stopped
/// converging on epochs. The refusal has to be where the human is: the
/// click, the `doc sign`, the ceremony.
#[test]
fn a_doc_is_refused_at_signing_time_the_moment_it_outgrows_the_wire() {
	let root = root_key();
	let mut doc = Doc::bootstrap(&Doc::node_name(&key(1)), key(1), "house-1");
	let mut last_fit: Option<Doc> = None;
	for byte in 2..=200u8 {
		doc
			.nodes
			.insert(Doc::node_name(&key(byte)), realistic(byte));
		match SignedDoc::sign(&root, &doc) {
			Ok(signed) => {
				assert!(
					Wire::Doc(signed).encode().is_ok(),
					"{} nodes signed, and the wire refuses to carry it",
					doc.nodes.len()
				);
				last_fit = Some(doc.clone());
			},
			Err(PoolError::Refused(why)) => {
				let fits = last_fit.expect("at least a federation of one fits");
				assert!(
					why.contains("bytes"),
					"the refusal names the count, so a human knows how far over: {why}"
				);
				// The wire's doc comment promises "a placement doc for a
				// family-sized federation, with room to spare".
				assert!(
					fits.nodes.len() >= 12,
					"a family-sized federation fits: only {} realistic nodes did",
					fits.nodes.len()
				);
				// …and `Fed::sign` refuses before it writes anything.
				let dir = tmp("ceiling");
				let fed = fed(&dir, &root);
				fed.sign(&root, &fits).unwrap();
				assert!(
					matches!(fed.sign(&root, &doc), Err(PoolError::Refused(_))),
					"one node past the ceiling"
				);
				assert_eq!(
					fed.doc().unwrap().doc_epoch,
					1,
					"nothing was written: the doc in force did not move"
				);
				assert_eq!(fed.seen_epoch(), 1, "and the fence didn't either");
				return;
			},
			Err(other) => panic!("a doc that outgrows the wire is a refusal, got {other:?}"),
		}
	}
	panic!("200 realistic nodes signed under the wire's ceiling, which is not this format");
}

// ── one signer at a time (FED-9) ───────────────────────────────────────

/// **An approval based on a doc that moved is refused, not re-signed over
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

	// Both admins read the doc in force at epoch 1.
	let read_by_a = (*fed.doc().unwrap()).clone();
	let read_by_b = read_by_a.clone();

	let mut first = read_by_a;
	first
		.nodes
		.insert(east.clone(), node(key(3), "east", &[CAP_MEMBER]));
	fed.sign(&root, &first).unwrap();

	let mut second = read_by_b;
	second
		.nodes
		.insert(west.clone(), node(key(4), "west", &[CAP_MEMBER]));
	match fed.sign(&root, &second) {
		Err(PoolError::Refused(why)) => assert!(
			why.contains("epoch 2") && why.contains("epoch 1"),
			"both epochs, so the admin knows what happened: {why}"
		),
		other => panic!("a stale base must be refused, got {other:?}"),
	}
	let doc = fed.doc().unwrap();
	assert_eq!(doc.doc_epoch, 2, "the doc in force did not move");
	assert!(doc.nodes.contains_key(&east), "the first approval stands");
	assert!(!doc.nodes.contains_key(&west));

	// Re-based on the doc in force, the same edit goes through.
	let mut rebased = (*doc).clone();
	rebased
		.nodes
		.insert(west.clone(), node(key(4), "west", &[CAP_MEMBER]));
	fed.sign(&root, &rebased).unwrap();
	let doc = fed.doc().unwrap();
	assert_eq!(doc.doc_epoch, 3);
	assert!(doc.nodes.contains_key(&east) && doc.nodes.contains_key(&west));
}

/// **Concurrent approvals never both sign one epoch, and none vanishes.**
/// Eight handles over one `fed/` — eight processes, as far as the on-disk
/// state can tell, since each holds its own mutex — each approving the same
/// way a human would: read the doc in force, edit, sign, and start again
/// from the doc in force when told it moved. Every edit is in the final
/// doc, one epoch apart, and no reader ever met a torn file.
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
						let current = fed.reload().unwrap().expect("a doc in force");
						let mut next = (*current).clone();
						let entry = next
							.nodes
							.entry(mine.clone())
							.or_insert_with(|| node(key(10 + i), &format!("house-{i}"), &[CAP_MEMBER]));
						entry.weight = round;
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
		let weight = doc
			.nodes
			.get(&Doc::node_name(&key(10 + i)))
			.map(|e| e.weight);
		assert_eq!(
			weight,
			Some(ROUNDS),
			"handle {i}'s last approval is in force"
		);
	}
	assert_eq!(
		doc.doc_epoch,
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
/// flip's shape (FED-9 × FED-4b): a doc minted at N+1 from N, held while
/// the old owner confirms, accepted only then. An approval that signed N+1
/// in between used to meet it at the tiebreak; from its base it is refused
/// with the sentence `Fed::sign` gives, and the doc in force is untouched.
/// The bytes already in force are the one exception: the self-fence
/// delivered them, and a redelivery is free.
#[test]
fn an_accept_from_a_base_that_moved_is_refused_not_tiebroken() {
	let dir = tmp("base_moved");
	let root = root_key();
	let (base, north, south) = two_households();
	let fed = fed(&dir, &root);
	fed.sign(&root, &base).unwrap();
	let planned = (*fed.doc().unwrap()).clone();
	let checkout = |doc: &Doc, epoch: u64| {
		let mut next = doc.clone();
		next.doc_epoch = epoch;
		next
			.datasets
			.insert(format!("{south}/chunk"), DatasetEntry {
				owner: north.clone(),
				policy: None,
			});
		SignedDoc::sign(&root, &next).unwrap()
	};

	// The flip's doc, minted from epoch 1 — and, while its old owner was
	// confirming, an approval that took epoch 2.
	let flip = checkout(&planned, 2);
	let mut approval = planned.clone();
	approval
		.nodes
		.insert(Doc::node_name(&key(3)), node(key(3), "east", &[CAP_MEMBER]));
	fed.sign(&root, &approval).unwrap();

	match fed.accept_from_base(&flip, 1) {
		Err(PoolError::Refused(why)) => assert!(
			why.contains("moved") && why.contains("epoch 2") && why.contains("epoch 1"),
			"both epochs, the same sentence a stale signature gets: {why}"
		),
		other => panic!("a moved base is refused, got {other:?}"),
	}
	let doc = fed.doc().unwrap();
	assert_eq!(doc.doc_epoch, 2, "the doc in force did not move");
	assert!(
		doc.nodes.contains_key(&Doc::node_name(&key(3))),
		"the approval stands, whichever digest is lower"
	);
	assert!(doc.datasets.is_empty(), "the flip never took force");

	// From the base in force the same flip lands…
	let again = checkout(&doc, 3);
	fed.accept_from_base(&again, 2).unwrap();
	assert_eq!(fed.doc().unwrap().doc_epoch, 3);
	// …and the bytes already in force are free from any base: the old
	// owner that is this very box took them through the node in the fence.
	fed
		.accept_from_base(&again, 2)
		.expect("a redelivery of the doc in force is free");
}

/// **An unreadable doc is not "no doc".** A box with no doc on disk takes
/// any base at signing — that is how a wiped doc re-bootstraps above its
/// fence — and `Fed::signed` used to answer "none" for *any* read error, so
/// a permission blip on `doc.json` made the next signature base-less. The
/// fence file still bounded the epoch, so nothing rewound; but a sign that
/// should have been refused went through. Anything but "not there" is held
/// (P1), the way boot already holds it (FED-2).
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
		"a doc that can't be read is an error, not an absence"
	);
	assert!(
		fed.sign(&root, &doc).is_err(),
		"and nothing signs over a doc it couldn't read"
	);
	fs::set_permissions(&path, readable).unwrap();
	assert!(
		fed.signed().unwrap().is_some(),
		"readable again, it is the doc it always was"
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

// ── an unreadable doc at boot (FED-2) ──────────────────────────────────

/// **A box that ever held a doc is told apart from one that never did.**
/// That is the question boot asks before it decides what an unreadable one
/// means: never held → a federation of zero, solo; held and unreadable →
/// fenced. The fence file counts, since it outlives a wiped doc on purpose.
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
		"the torn doc refuses to open, which is the branch boot has to classify"
	);
	assert!(Fed::held_a_doc(&dir), "torn is held, not absent");

	fs::remove_file(&doc).unwrap();
	assert!(
		Fed::held_a_doc(&dir),
		"wiped is held too: the fence remembers"
	);
}

/// **A closed fed serves every read and refuses every write, with the
/// reason.** No doc in force, so nothing routes anywhere but here — and no
/// owner to name, so there is nobody to stage a journaled write for either.
#[test]
fn a_closed_fed_serves_reads_and_refuses_every_write() {
	let dir = tmp("closed");
	let fed = Arc::new(Fed::closed(&dir, "Your placement doc can't be read."));
	assert!(fed.doc().is_none(), "nothing is in force");
	assert!(fed.me().is_none());

	let fence = Fence::of(fed.clone(), "tuvok/chunk");
	assert!(fence.check(false).is_ok(), "reads are always served");
	let refused = fence.check(true).unwrap_err();
	assert!(
		refused.to_string().contains("can't be read"),
		"the refusal is the reason, not a pen move: {refused}"
	);
	assert!(
		refused.owner.is_empty() && refused.addrs.is_empty(),
		"and names no owner to redirect to"
	);
	assert!(
		matches!(fence.verdict("tuvok/chunk", true, true), Verdict::Fenced(_)),
		"a journaled write is refused too: nobody to stage it for"
	);
	assert!(matches!(
		fence.verdict("tuvok/chunk", false, false),
		Verdict::Write
	));
	// A bare, unowned dataset is no exception — with no doc there is no
	// telling which datasets an exception table had signed away.
	assert!(Fence::of(fed, "auth").check(true).is_err());
}

/// The carve-out the base check in [`Fed::sign`] keeps: a box whose doc was
/// wiped but whose fence survived re-bootstraps *above* the fence, not at
/// 1 — `talebox::doc::bootstrap` relies on it.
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
		.sign(&root, &Doc::bootstrap(&north, key(1), "north"))
		.expect("epoch 1 claims no base against a wiped doc");
	assert_eq!(signed.epoch().unwrap(), 3, "above the fence, not at 1");
}
