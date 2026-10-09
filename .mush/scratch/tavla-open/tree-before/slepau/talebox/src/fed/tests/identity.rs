//! **Who said that.** FED-3 and FED-5 (robustness 2026-09-06).
//!
//! On this plane identity is the handshake: a peer proved a node key and
//! the doc said which name that key is. Nothing it *says* about itself
//! afterwards may outrank that — not the name in its beacon, and not the
//! fact that *some* enrolled box answered at an address the doc lists for
//! another one.
//!
//! Two doors here. A checkout's fence (`fence_owner`) dials the old owner's
//! addresses and counts one thing as confirmation: the old owner beaconing
//! the new epoch. A stale address answered by any other enrolled box used
//! to count too — the two-pen outcome the `Took` type exists to prevent.
//! And `heard` used to file a beacon under the name it carried, so a blind
//! holder could keep a dead node out of the down set and inflate the
//! release gate's reader count by beaconing in its name.

use common::{
	utils::LockRecover,
	wire::{Hello, Proof},
};
use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{WebSocketStream, accept_async, tungstenite::Message};

use super::*;

// ── a checkout's confirmation comes from the owner it named ────────────

/// Three keys and the doc that enrolls them: `me` signs, `owner` holds the
/// pen a checkout is taking (and is the one with an address), `other` is
/// enrolled and nothing else.
struct Three {
	me: WireKey,
	owner: WireKey,
	other: WireKey,
	owner_name: String,
	doc: Doc,
	signed: SignedDoc,
}

fn three(owner_addr: String) -> Three {
	let (me, owner, other) = (
		WireKey::from_bytes([21u8; 32]),
		WireKey::from_bytes([22u8; 32]),
		WireKey::from_bytes([23u8; 32]),
	);
	let owner_name = Doc::node_name(&owner.public());
	let mut doc = Doc {
		epoch: 2,
		..Doc::bootstrap(&Doc::node_name(&me.public()), me.public(), "north")
	};
	doc.boxes.insert(
		owner_name.clone(),
		entry(owner.public(), "south", &[owner_addr], false),
	);
	doc.boxes.insert(
		Doc::node_name(&other.public()),
		entry(other.public(), "east", &[], false),
	);
	assert_eq!(doc.boxes.len(), 3, "three keys, three names");
	let signed = SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc).unwrap();
	Three {
		me,
		owner,
		other,
		owner_name,
		doc,
		signed,
	}
}

async fn text_frame(ws: &mut WebSocketStream<TcpStream>) -> Option<String> {
	loop {
		match ws.next().await?.ok()? {
			Message::Text(t) => return Some(t.as_str().to_owned()),
			_ => continue,
		}
	}
}

async fn say(ws: &mut WebSocketStream<TcpStream>, text: String) {
	ws.send(Message::Text(text.into()))
		.await
		.expect("the dialer to be listening");
}

/// A door at the owner's address that proves `key`, takes the doc, and
/// beacons the doc's epoch back **under `claims`** — the confirmation a
/// checkout waits for, in whatever name the door chooses to use.
async fn door(listener: TcpListener, key: WireKey, doc: Doc, claims: String) {
	let (tcp, _) = listener.accept().await.unwrap();
	let mut ws = accept_async(tcp).await.unwrap();
	let Some(hello) = text_frame(&mut ws).await else {
		return;
	};
	let theirs: Hello = serde_json::from_str(&hello).unwrap();
	let ours = Hello::new(key.public(), doc.epoch);
	say(&mut ws, serde_json::to_string(&ours).unwrap()).await;
	say(&mut ws, serde_json::to_string(&key.prove(&theirs)).unwrap()).await;
	let Some(proof) = text_frame(&mut ws).await else {
		return;
	};
	let _: Proof = serde_json::from_str(&proof).unwrap();
	// The doc it hands over, then the beacon it wants back.
	let Some(_doc) = text_frame(&mut ws).await else {
		return;
	};
	say(
		&mut ws,
		Wire::Beacon(Beacon::now(claims, doc.epoch, 0))
			.encode()
			.unwrap(),
	)
	.await;
	while let Some(Ok(_)) = ws.next().await {}
}

/// **Any enrolled box at the owner's address is not the owner.** A stale
/// addr in the doc, or somebody in the middle, answers with its own —
/// enrolled, verifying — key and beacons the new epoch in the owner's name.
/// The old owner never saw the doc; the fence must say so.
#[tokio::test]
async fn a_checkout_is_confirmed_only_by_the_owner_it_named() {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addr = format!("http://{}", listener.local_addr().unwrap());
	let three = three(addr);
	tokio::spawn(door(
		listener,
		three.other,
		three.doc.clone(),
		three.owner_name.clone(),
	));

	let fenced = fence_owner(&three.owner_name, &three.doc, &three.signed, &three.me).await;
	assert!(
		fenced.is_err(),
		"another node answered at the owner's address and the fence called it \
		 confirmed: {fenced:?}"
	);
}

/// …and the owner itself, at its own address, is exactly the confirmation
/// the check above must not cost.
#[tokio::test]
async fn the_owner_answering_its_own_address_confirms_the_checkout() {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addr = format!("http://{}", listener.local_addr().unwrap());
	let three = three(addr);
	tokio::spawn(door(
		listener,
		three.owner,
		three.doc.clone(),
		three.owner_name.clone(),
	));

	let fenced = fence_owner(&three.owner_name, &three.doc, &three.signed, &three.me).await;
	assert!(
		matches!(&fenced, Ok(line) if line.contains("confirmed epoch 2")),
		"the owner beaconed the new epoch back: {fenced:?}"
	);
}

// ── a beacon is filed under the name that was proved ───────────────────

/// **A beacon in another node's name is not that node's heartbeat.** Over
/// `b`'s authenticated link arrives a beacon that says it is `c`. Filing it
/// under `c` would keep a dead `c` out of the down set and count it as a
/// reader for the release wave; filing it under `b` would make a lie a
/// heartbeat. It is answered with nothing and recorded nowhere.
#[tokio::test]
async fn a_beacon_in_another_nodes_name_is_not_that_nodes_heartbeat() {
	let (mut a, b, c) = (
		Box_::new("ident_a"),
		Box_::new("ident_b"),
		Box_::new("ident_c"),
	);
	let mut doc = Doc {
		epoch: 1,
		..Doc::bootstrap_at(&a.name, a.node_pk, "north", vec![
			"http://north.weather.test".into(),
		])
	};
	doc.boxes.insert(
		a.name.clone(),
		entry(a.node_pk, "north", &[A_ROAD.into()], true),
	);
	doc
		.boxes
		.insert(b.name.clone(), entry(b.node_pk, "south", &[], false));
	doc
		.boxes
		.insert(c.name.clone(), entry(c.node_pk, "east", &[], false));
	let signed = SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc).unwrap();
	let na = a.open(&signed);

	let lie = Wire::Beacon(Beacon::now(&c.name, 1, 0)).encode().unwrap();
	assert!(
		inbound(&na, &b.name, &lie).is_empty(),
		"a beacon in somebody else's name is answered with nothing"
	);
	{
		let peers = na.peers.rlock();
		assert!(
			!peers.contains_key(&c.name),
			"c was never heard from: b said so, and b is not c"
		);
		assert!(
			!peers.contains_key(&b.name),
			"…and a lie is not b's heartbeat either"
		);
	}

	let truth = Wire::Beacon(Beacon::now(&b.name, 1, 0)).encode().unwrap();
	inbound(&na, &b.name, &truth);
	assert!(
		na.peers.rlock().contains_key(&b.name),
		"the honest beacon lands exactly as before"
	);
}

/// …and it is offered no key either. The pen's offer rides the same arm as
/// `heard`, keyed by the proved name: a beacon `heard` refused is one that
/// nothing on this box answers.
#[tokio::test]
async fn a_beacon_in_another_nodes_name_is_offered_no_key() {
	let (mut a, mut b, c) = (
		Box_::new("ident_key_a"),
		Box_::new("ident_key_b"),
		Box_::new("ident_key_c"),
	);
	let mut doc = Doc {
		epoch: 1,
		..Doc::bootstrap_at(&a.name, a.node_pk, "north", vec![
			"http://north.weather.test".into(),
		])
	};
	doc.boxes.insert(
		a.name.clone(),
		entry(a.node_pk, "north", &[A_ROAD.into()], true),
	);
	for (box_, house) in [(&b, "south"), (&c, "east")] {
		doc
			.boxes
			.insert(box_.name.clone(), entry(box_.node_pk, house, &[], false));
	}
	let signed = SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc).unwrap();
	let (na, nb) = (a.open(&signed), b.open(&signed));
	let (pa, pb) = (a.custody(true), b.custody(false));
	assert_ne!(pa.family_key_id(), pb.family_key_id());

	let mut lie = nb.beacon();
	lie.node = c.name.clone();
	let answer = inbound(&na, &b.name, &Wire::Beacon(lie).encode().unwrap());
	assert!(
		answer.is_empty(),
		"a beacon in somebody else's name is answered with nothing \u{2014} no key \
		 either: {answer:?}"
	);
	let truth = inbound(&na, &b.name, &Wire::Beacon(nb.beacon()).encode().unwrap());
	assert!(
		truth.iter().any(|m| matches!(m, Wire::Key(_))),
		"in its own name, the member is offered the key"
	);
}
