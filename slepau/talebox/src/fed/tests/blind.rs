//! Floor A's **blind cells** — authored under AGENTS.md's blind rule.
//!
//! Everything in this file asserts what the *contract* says should happen
//! (docs/talebox_federation.md, docs/talebox_family.md, docs/offline.md,
//! docs/promises.toml), written by an author who has not read the
//! implementation. A red cell here is a finding — either the code broke a
//! promise or a doc lied — and is never "fixed" by weakening the assertion.

use super::*;

// ── the doc: verification edges ────────────────────────────────────────

/// "TOML body, signed by the root key over a domain-separated byte
/// payload" and "tampered doc refused" (talebox_federation.md, workstream
/// A). A doc signed by the wrong root, and a genuine doc whose body was
/// edited after signing, must both bounce — and neither may move the
/// epoch fence.
#[tokio::test]
async fn a_doc_the_root_did_not_sign_is_refused_wrong_key_or_tampered_body() {
	let mut a = Box_::new("blind_wrong_root_a");
	let b = Box_::new("blind_wrong_root_b");
	let na = a.open(&doc_of(&a, &b, 1, None));

	// Signed by somebody else's root key entirely.
	let body = doc_of(&a, &b, 2, None).parse().unwrap();
	let foreign = SignedDoc::sign(&RootKey::from_bytes([9u8; 32]), &body).unwrap();
	assert!(
		na.fed.accept(&foreign).is_err(),
		"a doc signed by a key that is not the family root took force"
	);
	assert_eq!(
		na.fed.seen_epoch(),
		1,
		"a refused doc moved the epoch fence"
	);

	// Signed by the right root, then edited: what a human read is no longer
	// what the root signed.
	let genuine = doc_of(&a, &b, 2, None);
	let tampered = SignedDoc {
		doc: genuine.doc.replace("south", "wrong"),
		root: genuine.root,
		sig: genuine.sig,
	};
	assert_ne!(
		tampered.doc, genuine.doc,
		"the fixture failed to tamper anything"
	);
	assert!(
		na.fed.accept(&tampered).is_err(),
		"a doc edited after signing took force"
	);
	assert_eq!(
		na.fed.seen_epoch(),
		1,
		"a tampered doc moved the epoch fence"
	);

	// And the untampered epoch-2 doc lands — proving the two refusals above
	// were about the signature, not about the fixture.
	na.fed.accept(&genuine).expect("the genuine doc to verify");
	assert_eq!(na.fed.seen_epoch(), 2);
}

/// "each node persists its highest-seen epoch (`<pool>/fed/epoch.json` …)
/// and refuses lower docs — without that byte the control plane has a
/// replay attack" (talebox_federation.md, workstream A item 2). The doc in
/// force must stand.
#[tokio::test]
async fn a_lower_epoch_doc_is_refused_and_the_doc_in_force_stands() {
	let mut a = Box_::new("blind_lower_epoch_a");
	let b = Box_::new("blind_lower_epoch_b");
	let na = a.open(&doc_of(&a, &b, 5, None));
	assert_eq!(na.fed.seen_epoch(), 5);

	let stale = doc_of(&a, &b, 3, None);
	assert!(
		na.fed.accept(&stale).is_err(),
		"an epoch-3 doc was accepted over the epoch-5 doc in force — the replay attack"
	);
	assert_eq!(
		na.fed.seen_epoch(),
		5,
		"a refused replay moved the fence backwards"
	);
	assert_eq!(
		na.doc().unwrap().epoch,
		5,
		"the doc in force was displaced by a lower-epoch doc"
	);
}

/// "Node names are **one quint**, derived from the node key"
/// (talebox_federation.md, M0 table). A doc that enrolls a key under a name
/// its key does not derive must never take force — whichever gate refuses
/// it (signing or acceptance), refuse it something must.
#[tokio::test]
async fn a_doc_naming_a_node_off_its_key_never_takes_force() {
	let mut a = Box_::new("blind_wrong_name_a");
	let b = Box_::new("blind_wrong_name_b");
	let na = a.open(&doc_of(&a, &b, 1, None));

	// A perfectly shaped quint that b's key does not derive.
	let mut pk = b.node_pk;
	pk[0] ^= 0xFF;
	let mut wrong = Doc::node_name(&pk);
	if wrong == a.name {
		pk[1] ^= 0xFF;
		wrong = Doc::node_name(&pk);
	}
	let mut doc = Doc {
		epoch: 2,
		..Doc::bootstrap_at(&a.name, a.node_pk, "north", vec![
			"http://north.weather.test".into(),
		])
	};
	doc
		.boxes
		.insert(wrong.clone(), entry(b.node_pk, "south", &[], false));
	match SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc) {
		// Refused at signing time — the promise held at the earlier gate.
		Err(_) => {},
		Ok(signed) => {
			assert!(
				na.fed.accept(&signed).is_err(),
				"a doc naming '{wrong}' for a key that derives '{}' took force",
				b.name
			);
		},
	}
}

/// "Nobody owns a dataset; the record may name one writer" — and a name
/// the record does not enroll can never be that writer (docs/family.md,
/// "The stance" and "The record"). A `write` pointing at a ghost can
/// never be allowed to route — a route to a ghost is a route to nowhere.
/// The docs never say which gate refuses it, so this asserts the
/// disjunction: refused at signing, refused at acceptance, or never
/// answered by `owner_of`.
#[tokio::test]
async fn a_dataset_exception_pointing_at_a_ghost_owner_never_routes() {
	let mut a = Box_::new("blind_ghost_owner_a");
	let b = Box_::new("blind_ghost_owner_b");
	let na = a.open(&doc_of(&a, &b, 1, None));

	let ghost = ["vavav", "zuzuz", "gigig"]
		.iter()
		.find(|n| **n != a.name && **n != b.name)
		.unwrap();
	let ds = "photos".to_string();
	let mut doc = doc_of(&a, &b, 2, None).parse().unwrap();
	doc.datasets.insert(ds.clone(), DatasetEntry {
		write: Some(Write::Boxes(vec![ghost.to_string()])),
		..Default::default()
	});
	match SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc) {
		Err(_) => {},
		Ok(signed) => match na.fed.accept(&signed) {
			Err(_) => {},
			Ok(doc) => {
				let owner = doc.owner_of(&ds);
				assert!(
					owner.is_none_or(|o| doc.boxes.contains_key(o)),
					"{ds} routes to {owner:?}, a node the doc does not enroll"
				);
			},
		},
	}
}

// ── ownership: the one routing rule ────────────────────────────────────

/// "Nobody owns a dataset; the record may name one writer (`write =
/// \"ridif\"`), and a dataset with one writer is simply that writer's
/// history" and "Dataset names are opaque and bare … nothing parses
/// them" (docs/family.md, "The stance" and "The record"). Ownership is
/// the `[datasets.*]` line and nothing else: a name never routes, so a
/// dataset the record does not name is local.
#[tokio::test]
async fn the_write_names_the_owner_and_a_dataset_the_doc_does_not_name_is_local() {
	let mut a = Box_::new("blind_owner_of_a");
	let b = Box_::new("blind_owner_of_b");
	let exc = "chunk".to_string();
	let na = a.open(&doc_owning(&a, &b, 1, None, &exc, &b.name));
	let doc = na.doc().unwrap();

	assert_eq!(
		doc.owner_of(&exc),
		Some(b.name.as_str()),
		"the [datasets.*] `write` is the whole routing answer"
	);
	// A name that reads like a box's own quint is just a name: bare names
	// are opaque, and only a `write` makes a pen.
	assert_eq!(
		doc.owner_of(&a.name),
		None,
		"a dataset named like a box is still nobody's without a `write`"
	);
	assert_eq!(
		doc.owner_of("media"),
		None,
		"a dataset the record does not name is local — no pen, no route"
	);
}

// ── heads: the high-water promises ─────────────────────────────────────

/// "Head high-water … lower heads refused. … a stale or malicious holder
/// can delay a dataset, never rewind it" (talebox_family.md, workstream B).
#[tokio::test]
async fn a_head_below_the_high_water_is_refused_and_nothing_rewinds() {
	let mut a = Box_::new("blind_rollback_a");
	let b = Box_::new("blind_rollback_b");
	let na = a.open(&doc_owning(&a, &b, 1, None, "chunk", &b.name));
	let ds = "chunk";

	na.heads
		.accept(&b.head(ds, 5))
		.expect("the owner's head at 5");
	assert!(
		na.heads.accept(&b.head(ds, 3)).is_err(),
		"a head below the high-water was accepted — the rewind the plan forbids"
	);
	assert_eq!(
		na.heads.high_water(ds).unwrap().seq,
		5,
		"the high-water rewound"
	);
}

/// "The wire gets loss tests (dropped, reordered, duplicated messages)"
/// and "re-syncs heads by high-water comparison, not by replay"
/// (talebox_federation.md). At-least-once delivery must be harmless: the
/// same head twice never rewinds anything, and news arriving with a gap in
/// `seq` still lands — heads are snapshots, not a log. (Whether the
/// duplicate answers Ok or a refusal the docs don't say, so neither is
/// asserted; only that the water stands and later news still flows.)
#[tokio::test]
async fn a_duplicated_or_gapping_head_never_rewinds_and_later_news_still_lands() {
	let mut a = Box_::new("blind_replay_a");
	let b = Box_::new("blind_replay_b");
	let na = a.open(&doc_owning(&a, &b, 1, None, "chunk", &b.name));
	let ds = "chunk";

	let head = b.head(ds, 5);
	na.heads.accept(&head).expect("the first delivery");
	let _ = na.heads.accept(&head); // the duplicate — must be harmless
	assert_eq!(
		na.heads.high_water(ds).unwrap().seq,
		5,
		"a duplicated head moved the high-water"
	);

	na.heads
		.accept(&b.head(ds, 9))
		.expect("a gap in seq is fine: recovery takes the highest verified seq");
	assert_eq!(na.heads.high_water(ds).unwrap().seq, 9);
}

/// "receiver runs `Heads::accept` against the doc's enrolled keys"
/// (talebox_federation.md, workstream B item 4). A head signed by a key no
/// doc ever enrolled proves nothing, however good the signature.
#[tokio::test]
async fn a_head_signed_by_a_key_the_doc_never_enrolled_is_refused() {
	let mut a = Box_::new("blind_unenrolled_a");
	let b = Box_::new("blind_unenrolled_b");
	let c = Box_::new("blind_unenrolled_c"); // never in any doc
	let na = a.open(&doc_of(&a, &b, 1, None));

	let ds = "chunk";
	assert!(
		na.heads.accept(&c.head(ds, 1)).is_err(),
		"a head signed by a key the doc never enrolled was accepted"
	);
}

/// "Dataset names are opaque and bare (`auth`, `chunk`, `samn`): nothing
/// parses them … A clean install starts bare-named; a name from the old
/// prefix world is refused, not migrated" (docs/family.md, "The record";
/// `docs/timeline.md`, the clean-install rule). A dataset name is one bare
/// segment of `[a-z0-9_]` — a slash, a dot, a capital or a segment over 32
/// is refused, because a name is a directory and a bad one must never be
/// normalized into a neighbour.
#[tokio::test]
async fn a_dataset_name_is_one_bare_segment_and_the_old_prefix_spelling_is_refused() {
	let mut a = Box_::new("blind_grammar_a");
	let b = Box_::new("blind_grammar_b");
	let na = a.open(&doc_of(&a, &b, 1, None));

	na.heads
		.accept(&b.head("notes", 1))
		.expect("one bare segment — the clean-install grammar");

	let bad = [
		format!("{}/notes", b.name), // the old prefix spelling
		format!("{}/x/y", b.name),   // two slashes
		format!("{}/..", b.name),    // dots — a directory escape
		format!("{}/Notes", b.name), // uppercase
		format!("{}/", b.name),      // empty segment
		format!("{}/{}", b.name, "a".repeat(33)), // segment over 32
		"Notes".to_string(),         // uppercase, bare
		"..".to_string(),            // dots, bare
		"a".repeat(33),              // over 32, bare
	];
	for name in bad {
		assert!(
			matches!(
				na.heads.accept(&b.head(&name, 1)),
				Err(PoolError::Format(_))
			),
			"dataset name {name:?} was not refused by name — the clean-install \
			 grammar is one bare [a-z0-9_]{{1,32}} segment"
		);
	}
}

// ── the wire's receipt path ────────────────────────────────────────────

/// "a lower-epoch peer is answered with the newer doc (fencing by
/// delivery)" (talebox_federation.md, workstream B item 1). A beacon
/// wearing epoch 1 at a node holding epoch 2 must come back carrying the
/// epoch-2 doc.
#[tokio::test]
async fn a_stale_beacon_is_answered_with_the_newer_doc() {
	let mut a = Box_::new("blind_stale_beacon_a");
	let b = Box_::new("blind_stale_beacon_b");
	let na = a.open(&doc_of(&a, &b, 2, None));

	let stale = Wire::Beacon(Beacon::now(&b.name, 1, 0)).encode().unwrap();
	let replies = inbound(&na, &b.name, &stale);
	let fenced = replies.iter().any(|w| match w {
		Wire::Doc(signed) => signed.parse().map(|d| d.epoch).unwrap_or(0) >= 2,
		_ => false,
	});
	assert!(
		fenced,
		"a beacon at epoch 1 was not answered with the epoch-2 doc; replies: {replies:?}"
	);
}

/// "`Head` over the wire hits the same high-water refusals as local"
/// (talebox_federation.md, workstream B test list) — and "heads propagate
/// and refuse rollback" (M1 acceptance): forward news over the wire lands,
/// a rollback over the wire does not.
#[tokio::test]
async fn a_wire_head_hits_the_same_rollback_refusal_as_a_local_one() {
	let mut a = Box_::new("blind_wire_head_a");
	let b = Box_::new("blind_wire_head_b");
	let na = a.open(&doc_owning(&a, &b, 1, None, "chunk", &b.name));
	let ds = "chunk";

	na.heads
		.accept(&b.head(ds, 7))
		.expect("the local head at 7");

	inbound(&na, &b.name, &Wire::Head(b.head(ds, 2)).encode().unwrap());
	assert_eq!(
		na.heads.high_water(ds).unwrap().seq,
		7,
		"a rollback head arriving on the wire rewound the high-water"
	);

	inbound(&na, &b.name, &Wire::Head(b.head(ds, 8)).encode().unwrap());
	assert_eq!(
		na.heads.high_water(ds).unwrap().seq,
		8,
		"a forward head arriving on the wire did not land"
	);
}

/// "**`Doc`** — pushed on signing; receiver verifies, persists, fences"
/// (talebox_federation.md, workstream B item 2). Verifies comes first: a
/// forged doc on the wire moves nothing, and the genuine one that follows
/// both fences and persists.
#[tokio::test]
async fn a_wire_doc_is_verified_before_it_fences() {
	let mut a = Box_::new("blind_wire_doc_a");
	let b = Box_::new("blind_wire_doc_b");
	let na = a.open(&doc_of(&a, &b, 1, None));

	let body = doc_of(&a, &b, 9, None).parse().unwrap();
	let forged = SignedDoc::sign(&RootKey::from_bytes([9u8; 32]), &body).unwrap();
	inbound(&na, &b.name, &Wire::Doc(forged).encode().unwrap());
	assert_eq!(
		na.fed.seen_epoch(),
		1,
		"a forged doc arriving on the wire moved the epoch fence"
	);

	inbound(
		&na,
		&b.name,
		&Wire::Doc(doc_of(&a, &b, 3, None)).encode().unwrap(),
	);
	assert_eq!(
		na.fed.seen_epoch(),
		3,
		"a genuine doc arriving on the wire did not fence"
	);
}

// ── removal: what a doc takes away ─────────────────────────────────────

/// "receiver runs `Heads::accept` against **the doc's enrolled keys**" —
/// the doc in force, not a doc remembered. A node the new doc no longer
/// names has no say from that moment: its key is out of the enrolled set
/// and its new heads bounce. What it published while enrolled stands —
/// "a stale or malicious holder can delay a dataset, never rewind it".
#[tokio::test]
async fn a_node_removed_from_the_doc_loses_its_say_but_its_history_stands() {
	let mut a = Box_::new("blind_removed_a");
	let b = Box_::new("blind_removed_b");
	let na = a.open(&doc_owning(&a, &b, 1, None, "chunk", &b.name));
	let ds = "chunk";

	na.heads
		.accept(&b.head(ds, 4))
		.expect("the head while enrolled");

	// Epoch 2 enrolls a alone; b is gone.
	let removal = SignedDoc::sign(&RootKey::from_bytes(ROOT), &Doc {
		epoch: 2,
		..Doc::bootstrap_at(&a.name, a.node_pk, "north", vec![
			"http://north.weather.test".into(),
		])
	})
	.unwrap();
	na.fed.accept(&removal).expect("the removal doc to verify");

	assert!(
		!na.heads.enrolled().contains(&b.node_pk),
		"a node the doc no longer names is still enrolled"
	);
	assert!(
		na.heads.accept(&b.head(ds, 5)).is_err(),
		"a removed node's fresh head was accepted after its removal took force"
	);
	assert_eq!(
		na.heads.high_water(ds).unwrap().seq,
		4,
		"removal rewound history — delay is allowed, rewind never"
	);
}

/// "The doc is the CA" (talebox_federation.md, workstream B item 1) read
/// with promise 17, "revocation is honest; live sockets drop on the wire's
/// word": a peer the doc in force no longer enrolls cannot keep the
/// session its old enrollment opened. The handshake refuses an unenrolled
/// key at the door; the strictest reading is that removal closes the door
/// on a session already inside, too — otherwise removal means nothing
/// until the peer happens to reconnect.
#[tokio::test]
async fn a_peer_removed_from_the_doc_does_not_keep_its_live_session() {
	let mut a = Box_::new("blind_removed_wire_a");
	let mut b = Box_::new("blind_removed_wire_b");
	let signed = doc_of(&a, &b, 1, None);
	let na = a.open(&signed);
	let nb = b.open(&signed);

	let addr = serve(na.clone()).await;
	wire_to(nb.clone(), addr).await;
	until("the peer's session to register", || na.links.holds(&b.name)).await;

	// Epoch 2 removes b; delivered the way the wire would deliver it.
	let removal = SignedDoc::sign(&RootKey::from_bytes(ROOT), &Doc {
		epoch: 2,
		..Doc::bootstrap_at(&a.name, a.node_pk, "north", vec![
			"http://north.weather.test".into(),
		])
	})
	.unwrap();
	inbound(&na, &b.name, &Wire::Doc(removal).encode().unwrap());

	until("the removed peer's session to drop", || {
		!na.links.holds(&b.name)
	})
	.await;
}
