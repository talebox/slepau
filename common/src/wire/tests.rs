//! The wire's load-bearing refusals, pinned.
//!
//! The plan names these by hand: a ping never travels two hops (pinned, not
//! assumed), the handshake refuses an unenrolled key, a stale peer is
//! fenced by doc delivery, and a dropped wire re-syncs by high-water
//! comparison rather than by replay.

use std::collections::BTreeMap;

use pool::{
	head::{Applied, HEAD_FORMAT, Head, SignedHead},
	release::RootKey,
	seal::Address,
};

use super::*;
use crate::{federation::BoxEntry, reach::ReachCard};

// ── scaffolding ────────────────────────────────────────────────────────

fn secret(byte: u8) -> [u8; 32] { [byte; 32] }

fn wire_key(byte: u8) -> WireKey { WireKey::from_bytes(secret(byte)) }

fn entry(pk: [u8; 32], household: &str) -> BoxEntry {
	BoxEntry {
		key: pk,
		household: household.into(),
		share: 1,
		at: vec![],
		root: false,
		blind: false,
		mobile: false,
		pin: vec![],
	}
}

/// A two-box record holding both wire keys, plus their names.
fn federation() -> (Doc, WireKey, WireKey) {
	let (a, b) = (wire_key(1), wire_key(2));
	let mut doc =
		Doc::bootstrap_at(&Doc::node_name(&a.public()), a.public(), "north", vec![
			"http://north.test:4000".into(),
		]);
	doc
		.boxes
		.insert(Doc::node_name(&b.public()), entry(b.public(), "south"));
	(doc, a, b)
}

fn heads(pairs: &[(&str, u64)]) -> BTreeMap<String, u64> {
	pairs.iter().map(|(d, s)| (d.to_string(), *s)).collect()
}

fn users(list: &[&str]) -> std::collections::HashSet<String> {
	list.iter().map(|v| v.to_string()).collect()
}

/// Round-trips a ping through the codec, so these tests assert on what a
/// peer would actually read rather than on a struct copy.
fn round_trip(p: Ping) -> Ping {
	match Wire::decode(&Wire::Ping(p).encode().unwrap()).unwrap() {
		Wire::Ping(p) => p,
		other => panic!("a ping decoded as {}", other.kind()),
	}
}

// ── a ping never travels two hops ──────────────────────────────────────

#[test]
fn a_ping_never_travels_two_hops() {
	let wire = WireHandle::new();
	let mut out = wire.subscribe();
	let tx_resource: ResourceSender = broadcast::channel(8).0;
	let mut local = tx_resource.subscribe();

	// A peer's ping lands, and reaches this node's clients.
	assert!(wire.deliver_ping(Ping::from(&ResourceMessage::from("chunks")), &tx_resource));
	let delivered = local.try_recv().expect("clients hear a peer's ping");
	assert_eq!(delivered.message.resource, "chunks");

	// The transport now sees that very broadcast on the local channel — the
	// exact shape that would loop — and must not put it back on the wire.
	assert!(
		!wire.broadcast_ping(&delivered),
		"a delivered ping is terminal; fanning it out again is how two nodes \
		 trade one ping forever"
	);
	assert!(out.try_recv().is_err(), "nothing went out");

	// And a locally-born broadcast still does go out, so the guard is
	// narrow rather than a switch that turned the wire off.
	let mine = ResourceMessage::from("chunks");
	assert!(wire.broadcast_ping(&mine));
	assert!(matches!(out.try_recv(), Ok(Wire::Ping(p)) if p.hops == 0));
}

#[test]
fn a_ping_that_already_crossed_a_wire_is_refused_outright() {
	let wire = WireHandle::new();
	let tx_resource: ResourceSender = broadcast::channel(8).0;
	let mut local = tx_resource.subscribe();
	let forwarded = Ping {
		hops: 1,
		..Ping::from(&ResourceMessage::from("chunks"))
	};
	assert!(
		!wire.deliver_ping(forwarded, &tx_resource),
		"the hop count is the belt to the delivered-id braces"
	);
	assert!(local.try_recv().is_err(), "and nothing reached the clients");
}

/// **The belt has to hold where the braces don't.** The delivered-id set
/// lives on one handle; a ping that came off the wire and reaches a
/// *different* handle — the two-handle mistake `Node::at` takes the handle
/// as an argument to prevent — is the echo the braces never saw. The hop
/// count on the local message is what stops it there (FED-10).
#[test]
fn a_delivered_ping_never_goes_back_out_past_a_handle_that_never_saw_it() {
	let wire = WireHandle::new();
	let tx_resource: ResourceSender = broadcast::channel(8).0;
	let mut local = tx_resource.subscribe();
	assert!(wire.deliver_ping(Ping::from(&ResourceMessage::from("chunks")), &tx_resource));
	let delivered = local.try_recv().expect("clients hear a peer's ping");

	let other = WireHandle::new();
	let mut out = other.subscribe();
	assert!(
		!other.broadcast_ping(&delivered),
		"a message that already crossed one wire never crosses another, \
		 whichever handle is asked"
	);
	assert!(out.try_recv().is_err(), "nothing went out");
	assert_eq!(delivered.hops, 1, "and the message says how it knows");
}

#[test]
fn a_ping_carries_the_scoping_a_flip_needs() {
	// Ownership flips reuse `close_for_users` verbatim to drop client
	// sockets, so it has to survive the crossing.
	let m = ResourceMessage {
		close_for_users: Some(users(&["anna"])),
		..ResourceMessage::from(("chunks", users(&["bob"])))
	};
	let there = round_trip(Ping::from(&m));
	assert_eq!(there.close_for_users, m.close_for_users);
	assert_eq!(there.users, m.users);
	assert_eq!(there.message.resource, "chunks");
}

/// **A suppressed wake crosses; an ordinary ping pays no byte for the flag.**
///
/// `Ping::wake` rides the wire **only** when it says a ping may not arm a wake
/// (`Some(false)`); `None` — the field absent — is "may wake", which is every
/// ordinary ping and exactly what a peer on the older build already assumes.
/// The skip is the whole point: a fleet mid-upgrade sees the same bytes it saw
/// yesterday, so nothing about its behaviour moves until both ends carry the
/// field — and then a turn in flight's ping lands on the far box quiet
/// (`ResourceMessage::wake`, `common::push::news`).
#[test]
fn a_suppressed_wake_crosses_and_an_ordinary_ping_pays_no_bytes() {
	// Ordinary: the flag is not on the wire, and the bytes are the pre-field
	// shape exactly — hops, the resource, the audience, and nothing else.
	let ordinary = Wire::Ping(Ping::from(&ResourceMessage::from((
		"chunks",
		users(&["anna"]),
	))));
	let text = ordinary.encode().unwrap();
	assert!(
		!text.contains("wake"),
		"a ping that may wake says nothing: {text}"
	);
	assert_eq!(
		text,
		r#"{"type":"Ping","value":{"hops":0,"message":{"resource":"chunks"},"users":["anna"]}}"#
	);

	// Suppressed: the flag crosses, and it reads as what it says on the far
	// side of the codec — not merely on the struct copy.
	let mut quiet = ResourceMessage::from(("conversations", users(&["anna"])));
	quiet.wake = false;
	let there = round_trip(Ping::of("tavla", &quiet));
	assert_eq!(there.wake, Some(false), "the flag crossed the codec");
	assert!(
		!ResourceMessage::from(there).wake,
		"and the far box reads it as no wake"
	);

	// An older peer's ping — no field at all — is not a suppression: absence
	// means "may wake".
	let old: Ping = serde_json::from_str(
		r#"{"hops":0,"message":{"resource":"conversations"},"users":["anna"]}"#,
	)
	.expect("an old ping decodes");
	assert_eq!(old.wake, None, "the field is absent, not false");
	assert!(
		ResourceMessage::from(old).wake,
		"and absence means may wake"
	);
}

// ── the handshake ──────────────────────────────────────────────────────

#[test]
fn an_enrolled_peer_proves_itself() {
	let (doc, a, b) = federation();
	let hello = Hello::new(a.public(), doc.epoch);
	let peer = verify_proof(&hello, &b.prove(&hello), &doc).unwrap();
	assert_eq!(peer.name, Doc::node_name(&b.public()));
	assert_eq!(peer.tier, Tier::Member);
}

#[test]
fn an_unenrolled_key_is_refused() {
	let (doc, a, _) = federation();
	let stranger = wire_key(9);
	let hello = Hello::new(a.public(), doc.epoch);
	// The signature is perfectly valid. The doc is the CA, so it is refused
	// anyway — enrollment is the only way onto this plane.
	assert!(matches!(
		verify_proof(&hello, &stranger.prove(&hello), &doc),
		Err(PoolError::Refused(_))
	));
}

#[test]
fn a_proof_over_the_wrong_challenge_is_refused() {
	let (doc, a, b) = federation();
	let ours = Hello::new(a.public(), doc.epoch);
	let elsewhere = Hello::new(a.public(), doc.epoch);
	assert!(
		matches!(
			verify_proof(&ours, &b.prove(&elsewhere), &doc),
			Err(PoolError::Signature(_))
		),
		"a proof harvested from another connection is not a credential"
	);
}

#[test]
fn a_peer_cannot_answer_with_our_own_key() {
	let (doc, a, _) = federation();
	let ours = Hello::new(a.public(), doc.epoch);
	let reflected = a.prove(&ours);
	assert!(matches!(
		verify_proof(&ours, &reflected, &doc),
		Err(PoolError::Signature(_))
	));
}

#[test]
fn a_wire_proof_can_never_verify_as_a_head_or_a_doc() {
	let (doc, a, b) = federation();
	let hello = Hello::new(a.public(), doc.epoch);
	let proof = b.prove(&hello);

	// Same key, same 64 bytes, offered as a head.
	let forged = SignedHead {
		head: a_head(),
		node: proof.node_pk,
		sig: proof.sig,
	};
	assert!(
		forged.verify_any(&[proof.node_pk]).is_err(),
		"a handshake signature is not a durability record"
	);

	// …and offered as a record.
	let forged = SignedDoc {
		doc: doc.to_toml().unwrap(),
		root: proof.node_pk,
		sig: proof.sig,
	};
	assert!(
		forged.verify(&proof.node_pk).is_err(),
		"a handshake signature is not a federation membership decision"
	);

	// The reverse direction, for the same reason: the domains differ in
	// their first bytes, so no two payloads can ever collide.
	let payload = challenge_payload(&hello.nonce, &proof.node_pk);
	assert!(payload.starts_with(WIRE_DOMAIN));
	assert!(!payload.starts_with(crate::federation::DOC_DOMAIN));
	assert!(!payload.starts_with(b"talebox-head-v1"));
}

// ── fencing by delivery ────────────────────────────────────────────────

fn signed(doc: &Doc) -> SignedDoc {
	SignedDoc::sign(&RootKey::from_bytes([7u8; 32]), doc).unwrap()
}

fn a_head() -> Head {
	Head {
		format: HEAD_FORMAT,
		dataset: "chunk".into(),
		manifest: Address::of(&[0u8; 32]),
		seq: 1,
		secs: 0,
		key_epoch: 0,
		applied: Default::default(),
	}
}

#[test]
fn a_stale_peer_is_answered_with_the_doc() {
	let (mut doc, _, _) = federation();
	doc.epoch = 5;
	let ours = signed(&doc);
	match fence_by_delivery(4, [0u8; 32], Some(&ours)) {
		Some(Wire::Doc(sent)) => assert_eq!(sent, ours),
		other => panic!("a peer behind us gets the doc, got {other:?}"),
	}
}

#[test]
fn a_current_or_ahead_peer_is_left_alone() {
	let (mut doc, _, _) = federation();
	doc.epoch = 5;
	let ours = signed(&doc);
	assert!(fence_by_delivery(5, ours.digest(), Some(&ours)).is_none());
	assert!(
		fence_by_delivery(6, [0u8; 32], Some(&ours)).is_none(),
		"a peer ahead of us is not corrected downward \u{2014} the fence only \
		 ever pushes forward"
	);
}

#[test]
fn a_federation_of_zero_sends_nothing() {
	assert!(fence_by_delivery(0, [0u8; 32], None).is_none());
}

#[test]
fn an_equal_epoch_fork_is_resolved_by_the_lower_digest() {
	let (mut doc, _, _) = federation();
	doc.epoch = 5;
	let one = signed(&doc);
	// The same epoch, a different body — the fork the epoch alone can't see.
	for entry in doc.boxes.values_mut() {
		entry.at = vec!["http://elsewhere.test".into()];
	}
	let two = signed(&doc);
	assert_ne!(one.digest(), two.digest());
	let (winner, loser) = if one.digest() < two.digest() {
		(&one, &two)
	} else {
		(&two, &one)
	};
	// The winner hands its doc over when it hears the loser…
	match fence_by_delivery(5, loser.digest(), Some(winner)) {
		Some(Wire::Doc(sent)) => assert_eq!(&sent, winner),
		other => panic!("the tiebreak winner sends its doc, got {other:?}"),
	}
	// …the loser sends nothing, so exactly one side ever acts…
	assert!(fence_by_delivery(5, winner.digest(), Some(loser)).is_none());
	// …and a peer that didn't say (a zero digest) is left alone.
	assert!(fence_by_delivery(5, [0u8; 32], Some(winner)).is_none());
}

// ── the cap ────────────────────────────────────────────────────────────

#[test]
fn the_cap_refuses_an_oversized_message() {
	let mut beacon = Beacon::now("babab", 1, 0);
	for i in 0..500u32 {
		beacon.heads.insert(format!("dataset_{i}"), i as u64);
	}
	let message = Wire::Beacon(beacon);
	assert!(
		serde_json::to_string(&message).unwrap().len() > WIRE_MAX_BYTES,
		"the fixture has to actually be too big"
	);
	assert!(matches!(message.encode(), Err(PoolError::Refused(_))));
}

/// **The fullest head this design can produce still rides the wire.**
///
/// `pool` sets [`pool::head::APPLIED_MAX_BYTES`] against this number and
/// cannot name it, so the arithmetic is checked here, where
/// [`Wire::encode`] is the thing that would refuse: a head that doesn't fit
/// is a dataset that stops replicating, which is a far worse failure than
/// news arriving late. Worst case on every axis at once — the longest legal
/// dataset name, and an applied set filled by names as long as a user name
/// can be.
#[test]
fn the_fullest_head_still_fits_the_wire() {
	let applied: Applied = (0..500)
		.map(|i| (format!("{i:0>32}"), format!("op_{i:0>8}")))
		.collect();
	assert!(!applied.is_empty());
	let head = Head {
		format: HEAD_FORMAT,
		// 32 chars, the longest `Heads::check_name` allows
		dataset: "n".repeat(32),
		manifest: Address::of(&[0u8; 32]),
		seq: u64::MAX,
		secs: u64::MAX,
		key_epoch: 0,
		applied,
	};
	// The signature is 64 bytes and the key 32 whoever made them, so a
	// fixture's are as heavy as an owner's.
	let message = Wire::Head(SignedHead {
		head,
		node: [0xab; 32],
		sig: [0xcd; 64],
	});
	let text = message
		.encode()
		.expect("a full head is still a wire message");
	assert!(text.len() < WIRE_MAX_BYTES, "{} bytes", text.len());
	assert_eq!(Wire::decode(&text).unwrap(), message);
}

#[test]
fn the_cap_applies_on_the_way_in_too() {
	let text = format!("{:width$}", "", width = WIRE_MAX_BYTES + 1);
	assert!(matches!(Wire::decode(&text), Err(PoolError::Refused(_))));
}

/// A card whose serialized JSON is exactly `len` bytes. Two maximum-length
/// addresses of quotes (each escaping to two bytes) and a relay of plain
/// bytes land the total exactly on the number with every field still inside
/// its own bound, so the fixture that rides the wire below is the heaviest
/// card [`ReachCard::check`] ever lets through — the same construction the
/// client's own bound test uses.
fn card_of_json_len(len: usize) -> ReachCard {
	let mut card = ReachCard {
		key: [7u8; 32],
		at: vec![
			"\"".repeat(crate::reach::ADDR_LEN_MAX),
			"\"".repeat(crate::reach::ADDR_LEN_MAX),
		],
		relay: String::new(),
		secs: 0,
	};
	let base = card.to_json().unwrap().len();
	assert!(
		len >= base,
		"the two max addresses alone serialize to {base}"
	);
	card.relay = "x".repeat(len - base);
	assert!(card.relay.len() <= crate::reach::RELAY_LEN_MAX);
	assert_eq!(card.to_json().unwrap().len(), len);
	card
}

/// **The heaviest legal card still leaves its beacon inside 4 KiB.** The
/// refusal that makes this true is [`ReachCard::check`]'s 1 KiB card bound,
/// at sign time; this is the arithmetic checked where the wrong answer is a
/// beacon that can't be sent — a peer that looks dead, which is exactly why
/// the plan refuses an oversized card rather than discovering it at the
/// socket. Zero heads here, because that is the last shape `fit()` can
/// reach.
#[test]
fn a_beacon_with_a_card_at_the_bound_still_fits_the_wire() {
	let card = card_of_json_len(crate::reach::REACH_MAX_BYTES);
	let mut beacon = Beacon::now("babab", 1, 0);
	beacon.reach = Some(SignedReach {
		// The signature is 64 bytes and the key 32 whoever made them, so a
		// fixture's are as heavy as a box's.
		card,
		sig: [0xcd; 64],
	});
	let message = Wire::Beacon(beacon);
	let text = message
		.encode()
		.expect("a legal card always rides a beacon");
	assert!(text.len() < WIRE_MAX_BYTES, "{} bytes", text.len());
	assert_eq!(Wire::decode(&text).unwrap(), message);
}

#[test]
fn every_message_round_trips() {
	let (doc, a, b) = federation();
	let hello = Hello::new(a.public(), doc.epoch);
	let proof = b.prove(&hello);
	for message in [
		Wire::Doc(signed(&doc)),
		Wire::Beacon(Beacon::now(Doc::node_name(&a.public()), 3, 0)),
		Wire::Head(SignedHead {
			head: a_head(),
			node: proof.node_pk,
			sig: proof.sig,
		}),
		Wire::Ping(Ping::from(&ResourceMessage::from("chunks"))),
		Wire::Key(SealedKey {
			from: "babab".into(),
			epoch: 3,
			to: b.public(),
			sealed: vec![1, 2, 3],
			sig: proof.sig,
		}),
	] {
		let text = message.encode().unwrap();
		assert!(
			text.starts_with("{\"type\":\""),
			"the tag reads like a SocketMessage's: {text}"
		);
		assert_eq!(Wire::decode(&text).unwrap(), message);
	}
	// And the handshake, which rides the same connection before any of them.
	let text = serde_json::to_string(&hello).unwrap();
	assert_eq!(serde_json::from_str::<Hello>(&text).unwrap(), hello);
	let text = serde_json::to_string(&proof).unwrap();
	assert_eq!(serde_json::from_str::<Proof>(&text).unwrap(), proof);
}

// ── the family key, sealed ─────────────────────────────────────────────

/// Two boxes with pools of their own: `north` holds the household's key,
/// `south` one it minted. The wire keys are the pools' node keys, as on a
/// real box — the same `<home>/node.k` is both.
fn two_pools(test: &str) -> (crate::test_env::TmpDir, Pool, WireKey, Pool, WireKey) {
	let dir = crate::test_env::TmpDir::new("wire_key", test);
	let open = |name: &str| {
		let keys = dir.join(name);
		let pool = Pool::open_at(
			keys.join("pool"),
			&keys.join("family.k"),
			&keys.join("node.k"),
		)
		.unwrap();
		let key = WireKey::load(&keys.join("node.k")).unwrap();
		(pool, key)
	};
	let (north, nk) = open("north");
	let (south, sk) = open("south");
	(dir, north, nk, south, sk)
}

#[test]
fn a_sealed_key_fits_the_wire_and_round_trips() {
	let (_dir, north, nk, south, _sk) = two_pools("fits");
	let key = SealedKey::seal(&nk, "north", 7, south.node_public(), &north).unwrap();
	let text = Wire::Key(key.clone())
		.encode()
		.expect("a sealed key is a wire message");
	assert!(text.len() < WIRE_MAX_BYTES / 4, "{} bytes", text.len());
	assert_eq!(Wire::decode(&text).unwrap(), Wire::Key(key));
}

/// The signature is checked against the key the *doc* records for the
/// sender, never one the message names; and a key sealed to another box
/// is refused before any arithmetic on it.
#[test]
fn a_sealed_key_is_taken_only_from_the_key_the_doc_names() {
	let (_dir, north, nk, south, sk) = two_pools("sender");
	let key = SealedKey::seal(&nk, "north", 7, south.node_public(), &north).unwrap();
	key
		.verify(&nk.public(), &south.node_public())
		.expect("the pen signed it");
	assert!(matches!(
		key.verify(&sk.public(), &south.node_public()),
		Err(PoolError::Signature(_))
	));
	assert!(matches!(
		key.verify(&nk.public(), &nk.public()),
		Err(PoolError::Refused(_))
	));
	// Opened: south seals under north's key now.
	assert_ne!(south.family_key_id(), north.family_key_id());
	assert_eq!(key.open(&south).unwrap(), Installed::Replaced);
	assert_eq!(south.family_key_id(), north.family_key_id());
}

/// Re-attributed, re-dated or bent in flight: the signature refuses, and
/// so would the tag — the AAD binds the same three things.
#[test]
fn a_sealed_key_bent_in_flight_neither_verifies_nor_opens() {
	let (_dir, north, nk, south, _sk) = two_pools("bent");
	let key = SealedKey::seal(&nk, "north", 7, south.node_public(), &north).unwrap();
	let me = south.node_public();

	let mut renamed = key.clone();
	renamed.from = "east".into();
	assert!(renamed.verify(&nk.public(), &me).is_err());
	assert!(
		renamed.open(&south).is_err(),
		"the tag refuses a sender it wasn't bound to"
	);

	let mut later = key.clone();
	later.epoch += 1;
	assert!(later.verify(&nk.public(), &me).is_err());
	assert!(later.open(&south).is_err());

	let mut bent = key.clone();
	bent.sealed[40] ^= 1;
	assert!(bent.verify(&nk.public(), &me).is_err());
	assert!(bent.open(&south).is_err());

	// Nothing above touched south's key; the untouched original still lands.
	assert_ne!(south.family_key_id(), north.family_key_id());
	assert_eq!(key.open(&south).unwrap(), Installed::Replaced);
	assert_eq!(south.family_key_id(), north.family_key_id());
}

/// A sealed key's bytes can never verify as a wire proof, and a proof can
/// never verify as a sealed key: different domain strings under one key.
#[test]
fn a_sealed_key_can_never_verify_as_a_wire_proof() {
	let (_dir, north, nk, south, _sk) = two_pools("domains");
	let key = SealedKey::seal(&nk, "north", 7, south.node_public(), &north).unwrap();
	let hello = Hello::new(nk.public(), 7);
	let verifying = VerifyingKey::from_bytes(&nk.public()).unwrap();
	assert!(
		verifying
			.verify(
				&challenge_payload(&hello.nonce, &nk.public()),
				&Signature::from_bytes(&key.sig)
			)
			.is_err()
	);
	let proof = nk.prove(&hello);
	let mut spent = key.clone();
	spent.sig = proof.sig;
	assert!(spent.verify(&nk.public(), &south.node_public()).is_err());
}

// ── re-sync by high-water comparison ───────────────────────────────────

#[test]
fn the_high_water_diff_picks_exactly_what_is_behind() {
	let mine = heads(&[("chunk", 9), ("auth", 4), ("media", 2)]);
	let peer = Beacon {
		heads: heads(&[
			// behind us
			("chunk", 7),
			// level with us
			("auth", 4),
			// ahead of us
			("media", 5),
			// we've never heard of it
			("vreji", 1),
		]),
		..Default::default()
	};
	assert_eq!(datasets_behind(&mine, &peer), vec![
		"media".to_string(),
		"vreji".to_string()
	]);
}

#[test]
fn a_peer_with_nothing_new_costs_one_comparison() {
	let mine = heads(&[("chunk", 9)]);
	let peer = Beacon {
		heads: heads(&[("chunk", 9)]),
		..Default::default()
	};
	assert!(
		datasets_behind(&mine, &peer).is_empty(),
		"a reconnect after a quiet minute asks for nothing, which is why this \
		 is a comparison and not a replay"
	);
}

// ── backoff ────────────────────────────────────────────────────────────

#[test]
fn backoff_doubles_and_then_stops_doubling() {
	let mut b = Backoff::new(Duration::from_secs(1), Duration::from_secs(30));
	let mut windows = vec![];
	for _ in 0..8 {
		windows.push(b.window());
		let waited = b.next_wait();
		let window = *windows.last().unwrap();
		assert!(
			waited >= window / 2 && waited <= window,
			"jitter stays inside the window: {waited:?} in {window:?}"
		);
	}
	assert_eq!(&windows[..5], &[
		Duration::from_secs(1),
		Duration::from_secs(2),
		Duration::from_secs(4),
		Duration::from_secs(8),
		Duration::from_secs(16),
	]);
	assert!(
		windows[5..].iter().all(|w| *w == Duration::from_secs(30)),
		"a whole household's uplink coming back must not become an \
		 un-capped dial storm"
	);
	assert_eq!(b.attempts(), 8);
	b.reset();
	assert_eq!(b.window(), Duration::from_secs(1));
}

// ── the handle is free when nobody is listening ────────────────────────

#[test]
fn a_solo_service_has_no_wire_and_does_not_care() {
	let wire = WireHandle::new();
	assert!(!wire.is_wired());
	assert!(!wire.broadcast_ping(&ResourceMessage::from("chunks")));
	assert!(!wire.beacon(Beacon::default()));
}
