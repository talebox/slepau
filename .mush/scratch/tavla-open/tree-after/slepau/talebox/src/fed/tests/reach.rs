//! **W4: the reach card on the wire.** A box signs its own card; a peer
//! verifies it against the record in force and caches it under the full
//! 32-byte key; a dialer that fails every seed reaches for the card — seed,
//! card `at`, relay (`docs/family.md`, "Reach cards";
//! `docs/family_directory.md`, W4).
//!
//! The accept rule is [`Node::heard`]'s and it is one sentence: the
//! handshake proved the name, the record maps that name to a key, the card
//! verifies under *that* key, and only a strictly newer `secs` replaces what
//! is held. The consult rule is [`Node::reach_of`]'s: a card is only ever
//! read for a name the record still names, so a dropped box stops dialing
//! with no eviction at all.
//!
//! These drive whole nodes over their real sockets (the connector seam), not
//! `hear_reach` directly, so the wire shapes the shipped box produces are the
//! ones under test.

use common::reach::{ADDR_LEN_MAX, CardKey, REACH_MAX_BYTES, ReachCard, SignedReach};

use super::*;

/// **A beacon carries the box's own card, and a peer caches it under the
/// full 32-byte key.** The name is two bytes and collides across families by
/// construction, so the key — the one the handshake proved — is the cache's
/// only spelling. The card survives a reopen, because the cache is a folder
/// beside the record, not process state.
#[tokio::test]
async fn a_beacon_carries_a_boxs_card_and_a_peer_caches_it_under_its_key() {
	let (mut a, mut b) = (Box_::new("reach_ride_a"), Box_::new("reach_ride_b"));
	let signed = doc_of(&a, &b, 1, Some("http://north.weather.test".into()));
	let (na, nb) = (a.open(&signed), b.open(&signed));
	// The test's moved address, not the shell's: a card is the box's own
	// word and this is the word under test.
	na.set_reach(
		vec!["http://north.moved.test".into()],
		"https://relay.north.test".into(),
	);

	let beacon = na.beacon();
	let card = beacon
		.reach
		.clone()
		.expect("a beacon carries its box's card");
	card
		.verify(&a.node_pk)
		.expect("signed by the key the record names");
	assert_eq!(card.card.at, vec!["http://north.moved.test".to_string()]);
	assert_eq!(card.card.relay, "https://relay.north.test");
	assert!(card.card.secs > 0, "the card carries the clock");

	nb.heard(&a.name, &beacon);
	let held = nb.reach_of(&a.name).expect("the card landed");
	assert_eq!(held, card);
	assert_eq!(nb.reach.get(&a.node_pk), Some(card.clone()));
	assert!(
		nb.reach.get(&[0u8; 32]).is_none(),
		"the key is the full 32 bytes, not a name"
	);

	// A reboot reads the folder back; the address outlives the process.
	let reopened = b.open(&signed);
	assert_eq!(
		reopened.reach_of(&a.name),
		Some(card),
		"the cache is on disk beside the record"
	);
}

/// **A card from a key the record does not name is ignored**, however well
/// it verifies under itself — and a signature bent to name the record's key
/// does not verify at all. Then the real card lands, so the test can't pass
/// by ignoring everything.
#[tokio::test]
async fn a_card_from_a_key_the_record_does_not_name_is_ignored() {
	let (mut a, mut b) = (Box_::new("reach_wrong_a"), Box_::new("reach_wrong_b"));
	let signed = doc_of(&a, &b, 1, Some("http://north.weather.test".into()));
	let (na, nb) = (a.open(&signed), b.open(&signed));
	let mut beacon = na.beacon();

	let stranger = CardKey::from_bytes([9u8; 32]);
	let at = |secs: u64, addr: &str| ReachCard {
		key: [0u8; 32],
		at: vec![addr.to_string()],
		relay: String::new(),
		secs,
	};
	// A perfectly signed card, by a key no record here names.
	beacon.reach = Some(stranger.sign(&at(10, "http://evil.test")).unwrap());
	nb.heard(&a.name, &beacon);
	assert!(
		nb.reach_of(&a.name).is_none(),
		"a card is not an introduction"
	);

	// The stranger's signature with the record's key stamped in after the
	// fact: the payload no longer verifies under anything.
	let mut forged = stranger.sign(&at(10, "http://evil.test")).unwrap();
	forged.card.key = a.node_pk;
	beacon.reach = Some(forged);
	nb.heard(&a.name, &beacon);
	assert!(
		nb.reach_of(&a.name).is_none(),
		"a bent key is not a signature"
	);

	na.set_reach(vec!["http://north.moved.test".into()], String::new());
	nb.heard(&a.name, &na.beacon());
	assert!(
		nb.reach_of(&a.name).is_some(),
		"the box's own card still lands after the forgeries"
	);
}

/// **Newer wins; older and equal are refused.** Nothing expires a card —
/// `secs` is self-reported and wall clocks are the reason the plan leaves it
/// open — so strictly newer is the whole freshness rule, and the address
/// that survives is the newest one heard.
#[tokio::test]
async fn an_older_card_never_replaces_the_one_in_the_cache() {
	let (mut a, mut b) = (Box_::new("reach_age_a"), Box_::new("reach_age_b"));
	let signed = doc_of(&a, &b, 1, Some("http://north.weather.test".into()));
	let (na, nb) = (a.open(&signed), b.open(&signed));

	// The pen the box itself signs with — same secret as `<home>/node.k`.
	let pen = CardKey::load(&a.node_key()).expect("this box's card pen");
	let card = |secs: u64, addr: &str| {
		pen
			.sign(&ReachCard {
				key: [0u8; 32],
				at: vec![addr.to_string()],
				relay: String::new(),
				secs,
			})
			.unwrap()
	};
	let mut beacon = na.beacon();

	beacon.reach = Some(card(100, "http://north.one.test"));
	nb.heard(&a.name, &beacon);
	assert_eq!(nb.reach_of(&a.name).unwrap().card.secs, 100);

	// Newer replaces.
	beacon.reach = Some(card(200, "http://north.two.test"));
	nb.heard(&a.name, &beacon);
	assert_eq!(nb.reach_of(&a.name).unwrap().card.secs, 200);

	// Older, and equal-with-different-bytes: neither replaces what is held.
	beacon.reach = Some(card(150, "http://north.three.test"));
	nb.heard(&a.name, &beacon);
	beacon.reach = Some(card(200, "http://north.four.test"));
	nb.heard(&a.name, &beacon);
	let held = nb.reach_of(&a.name).unwrap();
	assert_eq!(held.card.secs, 200);
	assert_eq!(held.card.at, vec!["http://north.two.test".to_string()]);
}

/// **A record that drops a key stops that key's card from dialing.** The
/// cache keeps the bytes — *nothing evicts on eviction* — but the consult
/// reads the record in force, so the name no longer resolves to the key and
/// no dialer is ever handed the card.
#[tokio::test]
async fn a_record_that_drops_a_key_stops_that_keys_card_from_dialing() {
	let (mut a, mut b) = (Box_::new("reach_drop_a"), Box_::new("reach_drop_b"));
	let signed = doc_of(&a, &b, 1, Some("http://north.weather.test".into()));
	let (na, nb) = (a.open(&signed), b.open(&signed));
	na.set_reach(vec!["http://north.moved.test".into()], String::new());
	nb.heard(&a.name, &na.beacon());
	assert!(nb.reach.get(&a.node_pk).is_some(), "north's card is cached");

	// The next record is south alone, and south holds the root cap so the
	// record can be signed again: north is out of the family.
	let mut doc = Doc {
		epoch: 2,
		..Doc::bootstrap(&b.name, b.node_pk, "south")
	};
	doc.boxes.insert(
		b.name.clone(),
		entry(
			b.node_pk,
			"south",
			&["http://south.weather.test".into()],
			true,
		),
	);
	let e2 = SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc).unwrap();
	nb.fed.accept(&e2).unwrap();

	assert!(
		nb.reach.get(&a.node_pk).is_some(),
		"nothing evicted the card when the record dropped the box"
	);
	assert!(
		nb.reach_of(&a.name).is_none(),
		"but the name no longer resolves, so no dialer is handed it"
	);
}

/// **The dial order, exactly.** Every seed from the record first; only when
/// all of them have failed, the card's `at`; then its relay. Cards are
/// addresses to dial, never URLs to fetch.
#[test]
fn the_seed_is_dialed_before_the_card_and_the_relay_after_both() {
	let seeds = vec![
		"http://north.seed.test".to_string(),
		"http://north.seed2.test".to_string(),
	];
	let card = a_card(
		&["http://north.card.test", "http://north.card2.test"],
		"https://relay.north.test",
	);
	assert_eq!(dial_roads(&seeds, Some(&card)), vec![
		"http://north.seed.test",
		"http://north.seed2.test",
		"http://north.card.test",
		"http://north.card2.test",
		"https://relay.north.test",
	]);
	// No card is no repair: the record's seeds are the whole list.
	assert_eq!(dial_roads(&seeds, None), seeds);
	// An empty relay never becomes a road.
	let no_relay = a_card(&["http://north.card.test"], "");
	assert_eq!(
		dial_roads(&["http://north.seed.test".into()], Some(&no_relay)),
		vec!["http://north.seed.test", "http://north.card.test"]
	);
}

/// **A dead seed yields to the card's address.** The record points at an
/// address nothing answers; the box's own card carries the live one; the
/// dialer, with exactly those two roads in its atlas, fails the first and
/// forms the wire on the second.
#[tokio::test(start_paused = true)]
async fn a_dead_seed_yields_to_the_card() {
	let seed = 20260911u64;
	let (mut a, mut b) = (Box_::new("reach_dead_a"), Box_::new("reach_dead_b"));
	const DEAD: &str = "http://north.dead.test";
	const CARD: &str = "http://north.card.test";
	let signed = doc_of(&a, &b, 1, Some(DEAD.into()));
	let (na, nb) = (a.open(&signed), b.open(&signed));
	na.set_reach(vec![CARD.into()], String::new());
	nb.heard(&a.name, &na.beacon());
	assert!(nb.reach_of(&a.name).is_some(), "south holds north's card");

	// A dialer handed any address outside this atlas panics, so the wire can
	// only form by trying `DEAD` and then `CARD`, in that order.
	nb.set_connector(weather_roads(BTreeMap::from([
		(DEAD.to_string(), Road::to(&na, no_road())),
		(CARD.to_string(), Road::to(&na, clear_road(seed))),
	])));
	let task = tokio::spawn(dialer(nb.clone(), a.name.clone()));
	until_seeded(seed, "the card's address to carry the wire", || {
		na.links.holds(&b.name) && nb.links.holds(&a.name)
	})
	.await;
	task.abort();
}

/// **A card whose only road is its relay is dialed when the seed is
/// empty.** North's record entry is the NAT'd shape — no address at all —
/// and its own card is the whole plan: the seed list is empty, the card's
/// `at` is empty too, and the relay is the only road left. South is the
/// record's one dialable box (a record nobody can dial is refused at
/// signing time, "someone must be dialable"), and the dialer it runs forms
/// the wire over north's relay.
#[tokio::test(start_paused = true)]
async fn a_card_whose_only_road_is_its_relay_is_dialed_when_the_seed_is_empty() {
	let seed = 20260911u64;
	let (mut a, mut b) = (Box_::new("reach_relay_a"), Box_::new("reach_relay_b"));
	const RELAY: &str = "https://relay.north.example";

	let e1 = {
		let mut doc = Doc {
			epoch: 1,
			..Doc::bootstrap(&a.name, a.node_pk, "north")
		};
		// North is the NAT'd household: nothing in the record to dial, and
		// its own word is the only road between the two. South carries the
		// record's one address; it is not the box under test.
		doc
			.boxes
			.insert(a.name.clone(), entry(a.node_pk, "north", &[], true));
		doc.boxes.insert(
			b.name.clone(),
			entry(
				b.node_pk,
				"south",
				&["http://south.weather.test".into()],
				false,
			),
		);
		SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc).unwrap()
	};
	let (na, nb) = (a.open(&e1), b.open(&e1));
	na.set_reach(vec![], RELAY.into());

	let beacon = na.beacon();
	assert!(beacon.reach.is_some(), "north carries its own card");
	nb.heard(&a.name, &beacon);
	let held = nb.reach_of(&a.name).expect("south cached the card");
	assert!(
		nb.doc().unwrap().node(&a.name).unwrap().at.is_empty(),
		"the record's seed for north is empty"
	);
	assert!(held.card.at.is_empty(), "and the card carries no address");
	assert_eq!(dial_roads(&[], Some(&held)), vec![RELAY.to_string()]);

	// A dialer handed any address outside this atlas panics, so the wire can
	// only form by dialing the relay.
	nb.set_connector(weather_roads(BTreeMap::from([(
		RELAY.to_string(),
		Road::to(&na, clear_road(seed)),
	)])));
	let task = tokio::spawn(dialer(nb.clone(), a.name.clone()));
	until_seeded(seed, "the relay road to carry the wire", || {
		na.links.holds(&b.name) && nb.links.holds(&a.name)
	})
	.await;
	task.abort();
}

/// **The node's half of the relay word.** `lasna`'s test pins the
/// composition (`the_public_relay_url_is_composed_from_the_device_id_and_the_base`);
/// this is the same rule as the card's signer spells it — the box's own
/// name in front of the base's host. The failure it catches is the two
/// spellings drifting while each side's own test stays green.
#[test]
fn the_relay_word_is_the_boxes_name_in_front_of_the_base() {
	assert_eq!(
		public_relay_url("losab", "https://relay.example").as_deref(),
		Some("https://losab.relay.example")
	);
	assert_eq!(
		public_relay_url("losab", "http://relay.example:8080/base").as_deref(),
		Some("http://losab.relay.example:8080/base")
	);
	assert_eq!(public_relay_url("losab", "relay.example"), None);
}

/// **The card is never the thing `fit` drops.** A legal card is bounded at
/// 1 KiB by `ReachCard::check`, so the head map is what shrinks — a beacon
/// without its heads is late, a beacon without its card is a box nobody can
/// dial after it moves.
#[test]
fn the_card_stays_while_the_heads_are_dropped() {
	let mut card = ReachCard {
		key: [7u8; 32],
		at: vec!["\"".repeat(ADDR_LEN_MAX), "\"".repeat(ADDR_LEN_MAX)],
		relay: String::new(),
		secs: 1,
	};
	// Pad the relay so the card's JSON is exactly the 1 KiB bound.
	let base = card.to_json().unwrap().len();
	card.relay = "x".repeat(REACH_MAX_BYTES - base);
	assert_eq!(card.to_json().unwrap().len(), REACH_MAX_BYTES);
	let heaviest = SignedReach {
		card,
		sig: [0xcd; 64],
	};

	let mut beacon = Beacon::now("babab", 1, 0);
	beacon.reach = Some(heaviest.clone());
	for i in 0..500u64 {
		beacon.heads.insert(format!("dataset_{i}"), i + 1);
	}
	assert!(
		Wire::Beacon(beacon.clone()).encode().is_err(),
		"the fixture has to actually be too big"
	);
	let trimmed = fit(beacon);
	assert!(
		Wire::Beacon(trimmed.clone()).encode().is_ok(),
		"it fits now"
	);
	assert_eq!(
		trimmed.reach,
		Some(heaviest),
		"the card is never the thing dropped"
	);
	assert!(
		!trimmed.heads.is_empty(),
		"and the busiest heads still say something"
	);
}
