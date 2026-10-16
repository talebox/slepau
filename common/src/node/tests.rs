//! The join between the two planes, pinned at the seam.
//!
//! [`crate::wire`]'s own tests pin the loop guard on a [`WireHandle`] held
//! by hand. These pin it where it will actually be wired: a [`Plane`] with
//! carried services joined to it, a fanout task really running, and a ping
//! really round-tripped through the codec. A guard that holds in the
//! message layer and not at the seam is a guard that holds nowhere.
//!
//! **No test installs a plane.** [`Plane::install`] is a process-wide
//! `OnceLock`, so an install here would leak into every other test in this
//! binary and make the chapter-two case untestable. Everything below builds
//! its own [`Plane`] value; [`Plane::current`] stays `None` throughout,
//! which is exactly what a dev binary sees.

use std::time::Duration;

use tokio::time;

use super::*;
use crate::{socket::SocketMessage, wire::Wire};

// ── scaffolding ────────────────────────────────────────────────────────

/// A plane with no federation behind it — the wire is all these tests need.
fn plane() -> Plane { Plane::new(WireHandle::new(), None) }

fn users(list: &[&str]) -> std::collections::HashSet<String> {
	list.iter().map(|v| v.to_string()).collect()
}

/// The next message the transport would read, or `None` if the wire stayed
/// quiet long enough that it never will.
async fn out(rx: &mut broadcast::Receiver<Wire>) -> Option<Wire> {
	time::timeout(Duration::from_secs(2), rx.recv())
		.await
		.ok()
		.and_then(|v| v.ok())
}

/// A ping the way a peer would actually deliver it: through the codec, so
/// these tests assert on bytes that crossed rather than on a struct copy.
fn crossed(ping: Ping) -> Ping {
	match Wire::decode(&Wire::Ping(ping).encode().unwrap()).unwrap() {
		Wire::Ping(p) => p,
		other => panic!("a ping decoded as {}", other.kind()),
	}
}

/// A locally-born broadcast that must reach the wire, used to prove that
/// something *else* did not: the fanout task handles one channel in order,
/// so a sentinel arriving first says the message before it was dropped —
/// which is a fact, where "nothing showed up in 50ms" is a guess.
fn sentinel() -> ResourceMessage { ResourceMessage::from("sentinel") }

// ── outbound: local broadcasts cross, once ─────────────────────────────

#[tokio::test]
async fn a_local_broadcast_reaches_the_wire_exactly_once() {
	let plane = plane();
	let mut peer = plane.wire().subscribe();
	let (_shutdown, shutdown_rx) = watch::channel(());
	let tx: ResourceSender = broadcast::channel(8).0;
	plane.join("chunk", tx.clone(), shutdown_rx);

	tx.send(ResourceMessage::from("chunks")).unwrap();
	tx.send(sentinel()).unwrap();

	let Some(Wire::Ping(first)) = out(&mut peer).await else {
		panic!("a chunk saved here has to re-request a view over there")
	};
	assert_eq!(first.message.resource, "chunks");
	assert_eq!(
		first.service, "chunk",
		"the far side has to know whose it is"
	);
	assert_eq!(first.hops, 0);

	let Some(Wire::Ping(second)) = out(&mut peer).await else {
		panic!("the sentinel is a normal broadcast and must cross too")
	};
	assert_eq!(
		second.message.resource, "sentinel",
		"one broadcast is one ping; a duplicate here is every client \
		 re-requesting twice"
	);
}

#[tokio::test]
async fn a_service_broadcast_is_tagged_with_that_service() {
	let plane = plane();
	let mut peer = plane.wire().subscribe();
	let (_shutdown, shutdown_rx) = watch::channel(());
	let kurji: ResourceSender = broadcast::channel(8).0;
	plane.join("kurji", kurji.clone(), shutdown_rx);

	kurji.send(ResourceMessage::from("media")).unwrap();
	let Some(Wire::Ping(ping)) = out(&mut peer).await else {
		panic!("kurji's broadcast never crossed")
	};
	assert_eq!(ping.service, "kurji");
}

// ── inbound: the right service, and no further ─────────────────────────

#[tokio::test]
async fn a_peer_ping_lands_on_the_right_services_fanout() {
	let plane = plane();
	let (_shutdown, shutdown_rx) = watch::channel(());
	let chunk: ResourceSender = broadcast::channel(8).0;
	let kurji: ResourceSender = broadcast::channel(8).0;
	let (mut to_chunk, mut to_kurji) = (chunk.subscribe(), kurji.subscribe());
	plane.join("chunk", chunk, shutdown_rx.clone());
	plane.join("kurji", kurji, shutdown_rx);

	let ping = crossed(Ping::of("chunk", &ResourceMessage::from("chunks")));
	assert_eq!(plane.deliver_ping(ping), Delivered::Applied);

	assert_eq!(to_chunk.try_recv().unwrap().message.resource, "chunks");
	assert!(
		to_kurji.try_recv().is_err(),
		"a ping on the wrong channel wakes an app that has nothing to \
		 re-request, and leaves the one that does asking nothing"
	);
}

#[tokio::test]
async fn a_delivered_ping_does_not_go_back_out() {
	let plane = plane();
	let mut peer = plane.wire().subscribe();
	let (_shutdown, shutdown_rx) = watch::channel(());
	let chunk: ResourceSender = broadcast::channel(8).0;
	plane.join("chunk", chunk.clone(), shutdown_rx);

	// The exact shape that loops: a peer's ping lands on the local fanout,
	// where the fanout task sees it like any other broadcast.
	let ping = crossed(Ping::of("chunk", &ResourceMessage::from("chunks")));
	assert_eq!(plane.deliver_ping(ping), Delivered::Applied);
	// …and right behind it, one that must cross.
	chunk.send(sentinel()).unwrap();

	let Some(Wire::Ping(first)) = out(&mut peer).await else {
		panic!(
			"the sentinel must still cross \u{2014} the guard is narrow, not a \
			switch that turned the wire off"
		)
	};
	assert_eq!(
		first.message.resource, "sentinel",
		"the delivered ping came back out; two nodes would now trade it \
		 until one of them fell over"
	);
}

#[tokio::test]
async fn a_ping_that_already_crossed_a_wire_is_refused_at_the_seam() {
	let plane = plane();
	let (_shutdown, shutdown_rx) = watch::channel(());
	let chunk: ResourceSender = broadcast::channel(8).0;
	let mut to_chunk = chunk.subscribe();
	plane.join("chunk", chunk, shutdown_rx);

	let ping = crossed(Ping {
		hops: 1,
		..Ping::of("chunk", &ResourceMessage::from("chunks"))
	});
	assert_eq!(plane.deliver_ping(ping), Delivered::Forwarded);
	assert!(to_chunk.try_recv().is_err(), "and no client heard it");
}

#[tokio::test]
async fn a_ping_for_a_service_this_box_doesnt_carry_is_dropped() {
	let plane = plane();
	let (_shutdown, shutdown_rx) = watch::channel(());
	plane.join("chunk", broadcast::channel(8).0, shutdown_rx);

	let untagged = crossed(Ping::from(&ResourceMessage::from("chunks")));
	assert_eq!(
		plane.deliver_ping(untagged),
		Delivered::Unknown,
		"an untagged ping has no channel to land on, and guessing one is \
		 worse than dropping it"
	);
	let elsewhere = crossed(Ping::of("samn", &ResourceMessage::from("nodes")));
	assert_eq!(plane.deliver_ping(elsewhere), Delivered::Unknown);
}

// ── what has to survive the crossing ───────────────────────────────────

#[tokio::test]
async fn scoping_and_close_for_users_survive_the_crossing() {
	let plane = plane();
	let (_shutdown, shutdown_rx) = watch::channel(());
	let chunk: ResourceSender = broadcast::channel(8).0;
	let mut to_chunk = chunk.subscribe();
	plane.join("chunk", chunk, shutdown_rx);

	// An ownership flip's session drop: scoped to the users it concerns,
	// and closing the sockets of the ones whose pen moved.
	let mine = ResourceMessage {
		close_for_users: Some(users(&["anna"])),
		..ResourceMessage::from(("chunks", users(&["anna", "bob"])))
	};
	assert_eq!(
		plane.deliver_ping(crossed(Ping::of("chunk", &mine))),
		Delivered::Applied
	);

	let there = to_chunk.try_recv().unwrap();
	assert_eq!(
		there.users, mine.users,
		"a broadcast that widened its \
		audience on the way over would show one family's notes to another"
	);
	assert_eq!(
		there.close_for_users, mine.close_for_users,
		"this is how a flip drops client sockets so apps reconnect to the \
		 new owner; without it the app keeps writing at the fenced node"
	);
	assert_eq!(there.message.resource, "chunks");
}

#[tokio::test]
async fn a_suppressed_wake_survives_the_crossing() {
	// A turn in flight at the near box pings the far box's sockets but must
	// not ring its phones. The flag that says so rides the ping, crosses the
	// codec, and is read off the message the far box's local fanout carries —
	// the one `push::news` wakes (or refuses to wake) from.
	let plane = plane();
	let (_shutdown, shutdown_rx) = watch::channel(());
	let tavla: ResourceSender = broadcast::channel(8).0;
	let mut to_tavla = tavla.subscribe();
	plane.join("tavla", tavla, shutdown_rx);

	let quiet = ResourceMessage {
		wake: false,
		..ResourceMessage::from(("conversations", users(&["anna"])))
	};
	assert_eq!(
		plane.deliver_ping(crossed(Ping::of("tavla", &quiet))),
		Delivered::Applied
	);

	let there = to_tavla.try_recv().unwrap();
	assert!(
		!there.wake,
		"a turn in flight crossed as an ordinary ping: the far box would \
		 ring a phone for a step that is not the answer"
	);
	assert_eq!(there.message.resource, "conversations");
}

#[tokio::test]
async fn a_delivered_ping_gets_a_local_id_of_its_own() {
	let plane = plane();
	let (_shutdown, shutdown_rx) = watch::channel(());
	let chunk: ResourceSender = broadcast::channel(8).0;
	let mut to_chunk = chunk.subscribe();
	plane.join("chunk", chunk, shutdown_rx);

	let mine = ResourceMessage::from("chunks");
	plane.deliver_ping(crossed(Ping::of("chunk", &mine)));

	assert_ne!(
		to_chunk.try_recv().unwrap().id,
		mine.id,
		"`ResourceMessage::id` is a process-local counter; carrying the \
		 peer's would make two nodes' echo suppression collide by accident"
	);
}

#[tokio::test]
async fn a_ping_carries_no_id_across_the_codec() {
	// The belt to the test above, at the wire format: there is no field for
	// it, so nothing downstream can start depending on one.
	let text = Wire::Ping(Ping::of("chunk", &ResourceMessage::from("chunks")))
		.encode()
		.unwrap();
	assert!(
		!text.contains("\"id\""),
		"a ping must not carry an id: {text}"
	);
	assert!(text.contains("\"service\":\"chunk\""));
}

// ── revocation reaching the sockets it names ────────────────────────

/// A revoke names a user; the sockets live in every carried service. Promise
/// 17's *"live sockets drop"* is that hop, and it is the one nobody could
/// make before: `close_for_users` existed with no caller on the revoke path.
#[tokio::test]
async fn a_revoke_closes_that_users_sockets_on_every_carried_service() {
	let plane = plane();
	let (_shutdown, shutdown_rx) = watch::channel(());
	let chunk: ResourceSender = broadcast::channel(8).0;
	let kurji: ResourceSender = broadcast::channel(8).0;
	let (mut to_chunk, mut to_kurji) = (chunk.subscribe(), kurji.subscribe());
	plane.join("chunk", chunk, shutdown_rx.clone());
	plane.join("kurji", kurji, shutdown_rx);

	plane.close_sessions(users(&["grandma"]));

	// Both, because a token carries a username and nothing else: whichever
	// app the stolen phone has open is the one that has to let go.
	for (service, rx) in [("chunk", &mut to_chunk), ("kurji", &mut to_kurji)] {
		let m = rx
			.try_recv()
			.unwrap_or_else(|err| panic!("{service} heard nothing: {err}"));
		assert_eq!(
			m.close_for_users,
			Some(users(&["grandma"])),
			"{service}'s sockets have to be told, by name"
		);
		assert!(
			!m.close_all,
			"a revocation is one person's. Closing everything would log the \
			 whole family out because the help desk reset one password"
		);
	}
}

#[test]
fn a_revoke_with_no_plane_falls_back_to_the_watermark_and_says_nothing() {
	// The split deployment: auth is its own process and reaches no fanout, so
	// this must be a silent no-op rather than a panic. The bound there is the
	// ping-tick check in `SocketOpts::valid`, which reads the same file.
	assert!(Plane::current().is_none());
	close_sessions(users(&["grandma"]));
}

// ── a federation of zero is chapter two ────────────────────────────────

#[test]
fn a_service_with_no_plane_behaves_exactly_as_before() {
	// Nothing in this binary installs one, and neither does any `run_*`
	// dev binary. Everything below follows from that single fact.
	assert!(
		Plane::current().is_none(),
		"a dev binary carries one slepau and no federation"
	);

	// So `Slepau::with_resource`'s `if let` is never taken: no fanout task
	// is spawned, no second receiver is put on the service's channel, and
	// nothing is registered for a peer to deliver to. The service's
	// broadcasts go exactly where they went in chapter 2 and nowhere else.
	let handle = wire();
	assert!(!handle.is_wired(), "nothing is draining it");
	assert!(
		!handle.broadcast_ping_from("chunk", &ResourceMessage::from("chunks")),
		"and a send is an uncontended lock and a push nobody receives"
	);

	// The fence, likewise: mounted the same way in the router either way,
	// and refusing nothing without a doc to refuse against.
	let conf = Conf::of("zarci");
	let fence = fence(conf);
	assert_eq!(fence.dataset, conf.pool_dataset);
	assert!(fence.doc().is_none());
	fence.check(true).expect("no doc fences nothing");
	fence
		.check_socket(&SocketMessage {
			resource: "chunks".into(),
			value: Some("hello".into()),
			..Default::default()
		})
		.expect("not over the socket either");
}

#[tokio::test]
async fn an_unwired_plane_still_delivers_locally() {
	// A node in a federation whose peers are all down: pings still have
	// somewhere to land, and the fanout's sends simply reach nobody.
	let plane = plane();
	let (_shutdown, shutdown_rx) = watch::channel(());
	let chunk: ResourceSender = broadcast::channel(8).0;
	let mut to_chunk = chunk.subscribe();
	plane.join("chunk", chunk.clone(), shutdown_rx);
	assert!(!plane.wire().is_wired());

	let ping = crossed(Ping::of("chunk", &ResourceMessage::from("chunks")));
	assert_eq!(plane.deliver_ping(ping), Delivered::Applied);
	assert_eq!(to_chunk.try_recv().unwrap().message.resource, "chunks");
}

// ── shutdown ───────────────────────────────────────────────────────────

#[tokio::test]
async fn the_fanout_task_stops_with_the_service() {
	let plane = plane();
	let (shutdown, shutdown_rx) = watch::channel(());
	let task = plane.join("chunk", broadcast::channel(8).0, shutdown_rx);

	shutdown.send(()).unwrap();
	time::timeout(Duration::from_secs(2), task)
		.await
		.expect(
			"`Slepau::run` joins this task; a fanout that outlives its \
			shutdown hangs the whole process",
		)
		.unwrap();
}
