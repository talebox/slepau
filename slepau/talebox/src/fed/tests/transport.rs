//! FED-6: a black-holed peer must not wedge its pair.
//!
//! Every test here is a session that would otherwise sit forever on a
//! socket nothing can leave. A frame the peer never takes fails within the
//! write deadline and frees the pair's slot. A fresh, authenticated dial
//! from a peer whose old link went quiet replaces that link instead of being
//! refused as its duplicate — while a dial that *is* a duplicate, arriving
//! beside a link that is still talking, is refused as before. And a dialed
//! socket wears the kernel-side detectors (keepalive, a user timeout) that
//! make the deadline bite in seconds rather than whenever TCP gives up
//! retransmitting.
//!
//! Paused time and channels for sockets where the assertion is about the
//! session; a real loopback socket where it is about the socket.

use common::wire::Peer;
use tokio::{net::TcpListener, sync::mpsc};
use tokio_tungstenite::accept_async;

use super::*;

/// One hand-built link between two enrolled boxes, handshaken, with the
/// test keeping a clone of `a`'s outbox sender so it can fill it — the
/// shape of a kernel that took a socket buffer's worth and acknowledged
/// none of it.
struct Wired {
	/// `a`'s end, for a session.
	a: Link,
	/// `b`'s end, for the test to drive.
	b: Link,
	/// Who `a` saw.
	peer: Peer,
	/// `a`'s outbox. Held, the channel stays open even after `a` hangs up;
	/// drop it before asserting that `b` sees the hang-up.
	a_out: mpsc::Sender<String>,
}

async fn wired(na: &Node, nb: &Node) -> Wired {
	let (a_tx, a_rx) = mpsc::channel(WIRE_QUEUE);
	let (b_tx, b_rx) = mpsc::channel(WIRE_QUEUE);
	let mut a = Link::from_parts(a_tx.clone(), b_rx);
	let mut b = Link::from_parts(b_tx, a_rx);
	let (da, db) = (na.doc().unwrap(), nb.doc().unwrap());
	let (pa, pb) = tokio::join!(
		handshake(&mut a, &na.key, &da),
		handshake(&mut b, &nb.key, &db),
	);
	pb.expect("b to prove a");
	Wired {
		a,
		b,
		peer: pa.expect("a to prove b"),
		a_out: a_tx,
	}
}

/// Drains `link` until the far side's hang-up, or `secs` pass first.
async fn hung_up(link: &mut Link, secs: u64) -> bool {
	loop {
		match time::timeout(Duration::from_secs(secs), link.recv()).await {
			Ok(Some(_)) => continue,
			Ok(None) => return true,
			Err(_) => return false,
		}
	}
}

#[tokio::test(start_paused = true)]
async fn a_frame_the_peer_never_takes_fails_within_the_write_deadline_and_frees_the_slot()
{
	let (mut a, mut b) = (Box_::new("deadline_a"), Box_::new("deadline_b"));
	let signed = doc_of(&a, &b, 1, None);
	let (na, nb) = (a.open(&signed), b.open(&signed));
	let wire = wired(&na, &nb).await;
	// Everything `a` writes from here on sits in its outbox: the far side is
	// there, and takes nothing.
	for _ in 0..WIRE_QUEUE {
		wire
			.a_out
			.try_send("noise".into())
			.expect("room in the outbox");
	}
	let _b = wire.b;
	let session = tokio::spawn(session(na.clone(), wire.peer, wire.a));
	until("the session to claim its slot", || na.links.holds(&b.name)).await;

	time::sleep(Duration::from_secs(WRITE_SECS - 1)).await;
	assert!(
		na.links.holds(&b.name),
		"a beacon and a half of patience before the frame is given up on"
	);
	assert!(
		time::timeout(Duration::from_secs(WRITE_SECS), session)
			.await
			.is_ok(),
		"the session sat on a frame the peer never took for {} s and is still sitting",
		WRITE_SECS * 2
	);
	assert!(
		!na.links.holds(&b.name),
		"and the slot is free for the peer's fresh dial"
	);
}

#[tokio::test(start_paused = true)]
async fn a_fresh_dial_replaces_the_link_the_peer_went_quiet_on() {
	let (mut a, mut b) = (Box_::new("replace_a"), Box_::new("replace_b"));
	let signed = doc_of(&a, &b, 1, None);
	let (na, nb) = (a.open(&signed), b.open(&signed));

	let first = wired(&na, &nb).await;
	let (mut b1, a1_out) = (first.b, first.a_out);
	let s1 = tokio::spawn(session(na.clone(), first.peer, first.a));
	until("the first link to be wired", || na.links.holds(&b.name)).await;
	// The half-open router: `b`'s kernel keeps taking `a`'s beacons and `b`
	// itself is never heard from again.
	time::sleep(Duration::from_secs(stale_secs() + 1)).await;

	// `b` comes back and dials afresh. It holds no link to `a`, so from its
	// side the first one is gone — whatever `a`'s socket says.
	let second = wired(&na, &nb).await;
	let mut b2 = second.b;
	let s2 = tokio::spawn(session(na.clone(), second.peer, second.a));

	assert!(
		time::timeout(Duration::from_secs(5), s1).await.is_ok(),
		"the link `b` went quiet on is closed"
	);
	drop(a1_out);
	assert!(
		hung_up(&mut b1, 5).await,
		"…and `b`'s old end sees the hang-up"
	);
	assert!(
		matches!(
			time::timeout(Duration::from_secs(5), b2.recv()).await,
			Ok(Some(_))
		),
		"the fresh link is the one wired: `a` beacons on it"
	);
	assert!(
		na.links.holds(&b.name),
		"the old session leaving did not take the new claim with it"
	);
	assert!(
		!s2.is_finished(),
		"and the fresh session is the one running"
	);
}

#[tokio::test(start_paused = true)]
async fn a_second_dial_beside_a_link_that_is_talking_is_still_refused() {
	let (mut a, mut b) = (Box_::new("dup_talking_a"), Box_::new("dup_talking_b"));
	let signed = doc_of(&a, &b, 1, None);
	let (na, nb) = (a.open(&signed), b.open(&signed));

	let first = wired(&na, &nb).await;
	let b1 = first.b;
	let s1 = tokio::spawn(session(na.clone(), first.peer, first.a));
	until("the first link to be wired", || na.links.holds(&b.name)).await;

	// `b` speaks ten seconds in, as it would — one beacon.
	time::sleep(Duration::from_secs(10)).await;
	let beacon = Wire::Beacon(nb.beacon()).encode().unwrap();
	assert!(b1.send(beacon).await, "a's end takes it");
	// Well past two beacon intervals since the link was *wired*, but not
	// since `b` was last heard: the link is talking, so a second connection
	// is the duplicate the dial rule exists to prevent.
	time::sleep(Duration::from_secs(stale_secs() - 5)).await;

	let second = wired(&na, &nb).await;
	let (mut b2, a2_out) = (second.b, second.a_out);
	let s2 = tokio::spawn(session(na.clone(), second.peer, second.a));
	assert!(
		time::timeout(Duration::from_secs(5), s2).await.is_ok(),
		"the duplicate is dropped at once"
	);
	assert!(!s1.is_finished(), "the link that is talking keeps its slot");
	assert!(na.links.holds(&b.name));
	drop(a2_out);
	assert!(
		hung_up(&mut b2, 5).await,
		"and the duplicate's far end sees a hang-up, not a beacon"
	);
}

#[tokio::test]
async fn a_dialed_socket_wears_keepalive_and_a_user_timeout() {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addr = format!("http://{}", listener.local_addr().unwrap());
	let (stream, ..) = connect(&addr).await.expect("a loopback dial");
	let Stream::Plain(tcp) = stream else {
		panic!("http:// is the plain leg")
	};
	let sock = socket2::SockRef::from(&tcp);
	assert!(sock.keepalive().unwrap(), "keepalive is on");
	assert_eq!(
		sock.tcp_keepalive_time().unwrap(),
		Duration::from_secs(beacon_secs()),
		"probes start after one beacon interval of silence"
	);
	#[cfg(target_os = "linux")]
	assert_eq!(
		sock.tcp_user_timeout().unwrap(),
		Some(Duration::from_secs(WRITE_SECS)),
		"bytes the peer never acknowledges close the socket at the write deadline"
	);
}

/// The pump under a real socket: a door that upgrades and then never reads.
/// Once the kernel's buffers are full the writer sits on one frame; at the
/// deadline it lets the socket go, and the read half goes with it — which
/// is how a session on a socket nothing can leave finds out.
#[tokio::test(start_paused = true)]
async fn a_socket_the_peer_stops_reading_is_let_go_at_the_write_deadline() {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addr = format!("http://{}", listener.local_addr().unwrap());
	let _door = tokio::spawn(async move {
		let (tcp, _) = listener.accept().await.unwrap();
		let ws = accept_async(tcp).await.unwrap();
		std::future::pending::<()>().await;
		drop(ws);
	});
	let mut link = dial(&addr).await.expect("to dial the door");

	// Fill both kernels' buffers and then the outbox. Bounded: on a wire with
	// no deadline this loop would never return.
	let frame = "x".repeat(1 << 16);
	let fill = async { while link.send(frame.clone()).await {} };
	time::timeout(Duration::from_secs(WRITE_SECS * 3), fill)
		.await
		.ok();
	assert!(
		matches!(
			time::timeout(Duration::from_secs(WRITE_SECS * 3), link.recv()).await,
			Ok(None)
		),
		"the socket was let go, so the link is closed on both halves"
	);
}
