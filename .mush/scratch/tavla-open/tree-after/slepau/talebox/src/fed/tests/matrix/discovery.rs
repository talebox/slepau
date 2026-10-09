//! Floor A, the address move: a box's record seed goes stale, its own reach
//! card carries the live address, and peers keep dialing it — **with no new
//! epoch and no root signature** (`docs/family.md`, "Reach cards";
//! `docs/family_directory.md`, W4; docs/matrix.md's `address_moves` cell).
//!
//! The shape is the campsite one: a box's `at` in the record points where it
//! used to be, a NAT'd peer has no address at all, and the only road between
//! them is the card the peer already cached. South finds that out for itself
//! — dead seed, then card — and the wire forms while the record stays byte
//! for byte what the root signed.

use super::*;

/// **The address moves, the family stays reachable, and the record does not
/// change.** North's entry points at a dead seed; north's card, signed with
/// its own node key, carries the live address. South — which heard the card
/// before the move, the only way any peer ever has one — fails every seed
/// and then dials the card. The wire forms; the epoch and the root's
/// signature stay exactly where they were.
#[tokio::test(start_paused = true)]
async fn address_moves() {
	let seed = 20260911u64;
	let (mut a, mut b) = (Box_::new("reach_moves_a"), Box_::new("reach_moves_b"));
	const DEAD: &str = "http://north.reach.dead.test";
	const CARD: &str = "http://north.reach.card.test";

	let e1 = {
		let mut doc = Doc {
			epoch: 1,
			..Doc::bootstrap(&a.name, a.node_pk, "north")
		};
		doc.boxes.insert(
			a.name.clone(),
			entry(a.node_pk, "north", &[DEAD.to_string()], true),
		);
		// South is the NAT'd household: no address, so `should_dial` gives
		// it the duty whatever the names say, and the only way it reaches
		// north is the card.
		doc
			.boxes
			.insert(b.name.clone(), entry(b.node_pk, "south", &[], false));
		SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc).unwrap()
	};
	let (na, nb) = (a.open(&e1), b.open(&e1));
	// The box's own word: the live address is on the card, not in the record.
	na.set_reach(vec![CARD.to_string()], String::new());

	// South heard north's card before the move — a peer that was connected
	// once, which is the only way any peer ever has one.
	let beacon = na.beacon();
	assert!(beacon.reach.is_some(), "north carries its own card");
	nb.heard(&a.name, &beacon);
	assert!(nb.reach_of(&a.name).is_some(), "south cached the card");

	// A dialer handed any address outside this atlas panics, so the wire can
	// only form by trying the record's dead seed and then the card's road.
	nb.set_connector(weather_roads(BTreeMap::from([
		(DEAD.to_string(), Road::to(&na, no_road())),
		(CARD.to_string(), Road::to(&na, clear_road(seed))),
	])));
	// Both boxes run their whole loops, exactly as the shipped binary does;
	// north has no road to dial and south's duty is the one being tested.
	let _t = (spawn(Some(na.clone()), None), spawn(Some(nb.clone()), None));
	until_seeded(seed, "the wire to form over the card's address", || {
		na.links.holds(&b.name) && nb.links.holds(&a.name)
	})
	.await;

	// The record never moved: one epoch, one digest, on both boxes.
	assert_eq!(na.fed.seen_epoch(), 1);
	assert_eq!(nb.fed.seen_epoch(), 1);
	assert_eq!(na.fed.signed().unwrap().unwrap().digest(), e1.digest());
	assert_eq!(nb.fed.signed().unwrap().unwrap().digest(), e1.digest());

	// …and the word that did the work is the box's own, not the root's: a
	// card costs no root signature, which is the whole point of the cell.
	let card = nb.reach_of(&a.name).unwrap();
	assert_eq!(card.card.key, a.node_pk);
	assert_ne!(card.card.key, RootKey::from_bytes(ROOT).public());
}
