//! **A box that answers the question a fresh install has no way to ask**
//! (`docs/vidni.md` §7.9).
//!
//! Pairing by code gave a television with no keyboard a way to join. It did
//! not give it an **address** — a browser tab gets one free because the page
//! was served by the box, but a fresh app knows no family and so nothing to
//! mint a code against. This is the box's half of the answer: one UDP
//! responder, one datagram in, one out, no state.
//!
//! The wire is [`client::discover`]'s — the same crate the app links, so the
//! probe and the reply cannot be spelled two ways. Its module doc is the
//! table; what this file adds is the three rules a box has to keep:
//!
//! - **Only the exact probe is answered.** A malformed or oversized datagram
//!   gets silence, never a diagnostic: a diagnostic is free amplification and
//!   a battery drain a stranger's port scan pays for.
//! - **Nothing secret rides.** The root key, the family's spoken name, this
//!   box's LAN addresses and its front door's port — the same facts the
//!   record hands out and the directory lists. The invite secret, the family
//!   key and a password are not here and never were.
//! - **Announcing is a knob, and it is on.** `network.discover` (`config/
//!   knobs.toml`) is the keeper's word; off, the socket is never bound at all
//!   — a box that must not be seen is not a box that answers slowly.
//!
//! **Discovery grants nothing.** Admission is still slice G's code and the
//! approving hand's signature: a stranger who reads this reply learns where
//! the box is, which is the same thing a WiFi scan and one ping teach them.

use std::{net::IpAddr, sync::Arc};

use client::discover::{self as wire, Reply};
use log::{info, warn};
use tokio::sync::watch;

use crate::{blob, fed};

/// The knob that decides whether this box announces itself. On by default —
/// the owner's word (2026-11-25), because a fresh television that cannot find
/// the house is the bug this file exists to end — and off is the opt-out for
/// a box whose family name must not be readable on the wifi.
pub const KNOB: &str = "network.discover";

/// Where the listener binds: every interface, at [`wire::PORT`] — the port is
/// the only fixed thing, because the reply goes to the sender's own.
fn spelling() -> String { format!("0.0.0.0:{}", wire::port()) }

/// The facts one answer is made of, read off the record in force.
///
/// `addrs` is what the box already says about itself
/// ([`crate::first_boot::my_addrs`], the operator's word or the door's own
/// bind); only [`wire::is_lan`] ones are kept, because the reply is for the
/// house and not for the directory. `None` is a box with no family in force:
/// there is nothing to announce, and silence is the honest answer.
pub fn facts(
	doc: Option<&common::federation::Doc>,
	addrs: &[String],
	port: u16,
) -> Option<Facts> {
	let doc = doc?;
	let root = doc.root;
	if root == [0u8; 32] {
		return None;
	}
	let at: Vec<String> = addrs
		.iter()
		.filter(|a| wire::is_lan(a))
		.take(4)
		.cloned()
		.collect();
	Some(Facts {
		root: hex::encode(root),
		name: client::record::family_name(&root),
		at,
		port,
	})
}

/// What this box may say about itself, already decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
	pub root: String,
	pub name: String,
	pub at: Vec<String>,
	pub port: u16,
}

/// The datagram for one peer: the facts, plus **the address this peer reaches
/// us at** — which is the one address the asker certainly can dial, and one
/// the box cannot know until somebody asks.
pub fn answer(facts: &Facts, here: Option<IpAddr>) -> Option<String> {
	let mut at = facts.at.clone();
	if let Some(ip) = here.filter(|ip| !ip.is_unspecified()) {
		let mine = format!("http://{ip}:{}", facts.port);
		if !at.contains(&mine) {
			at.insert(0, mine);
		}
	}
	at.truncate(4);
	Reply::new(facts.root.clone(), facts.name.clone(), at, facts.port).json()
}

/// **Where the peer's own route says we are** — a socket that is bound and
/// connected but sends nothing, so the kernel picks the source address it
/// would use for this peer. That is exactly the address the asker can reach,
/// which a wildcard-bound listener cannot otherwise learn.
fn here_toward(peer: std::net::SocketAddr) -> Option<IpAddr> {
	let probe = std::net::UdpSocket::bind(if peer.is_ipv4() {
		"0.0.0.0:0"
	} else {
		"[::]:0"
	})
	.ok()?;
	probe.connect(peer).ok()?;
	probe.local_addr().ok().map(|addr| addr.ip())
}

/// **The listener.** One datagram in, one out, no state: an answer is built
/// from the record read *now* (a flip under the door changes the address list
/// the next answer carries) and the box keeps no table of who asked.
///
/// `facts` is a function so a test can hand in its own and a box can read its
/// doc per datagram — the injection `slepau/auth/src/pair.rs` uses for its
/// clock, for the same reason.
pub async fn listen(
	socket: tokio::net::UdpSocket,
	mut shutdown: watch::Receiver<()>,
	facts: impl Fn() -> Option<Facts>,
) {
	// Anything longer than the probe is truncated into this buffer and so
	// fails the exact match below — the oversized datagram's silence is the
	// buffer's size, not a second rule.
	let mut buf = [0u8; 64];
	loop {
		tokio::select! {
			_ = shutdown.changed() => return,
			got = socket.recv_from(&mut buf) => {
				let Ok((len, peer)) = got else {
					// A socket error is not a person: keep listening.
					continue;
				};
				if !wire::answers(&buf[..len]) {
					continue;
				}
				let Some(facts) = facts() else { continue };
				let Some(text) = answer(&facts, here_toward(peer)) else { continue };
				let _ = socket.send_to(text.as_bytes(), peer).await;
			},
		}
	}
}

/// **The box's one UDP socket**, spawned by [`crate::serve::run`].
///
/// `None` is a box that does not announce itself: the knob is off, there is
/// no record to announce, or the port is taken by something else — and none
/// of the three is a boot failure, because a box that cannot answer a
/// question nobody asked is still the family's box.
pub async fn spawn(
	node: Option<Arc<fed::Node>>,
	blob: Option<Arc<blob::Plane>>,
	shutdown: watch::Receiver<()>,
) -> Option<tokio::task::JoinHandle<()>> {
	if !wanted() {
		info!("[talebox] Discovery is off ({KNOB}): this box never answers a probe.");
		return None;
	}
	let doc_in_force = move || {
		node
			.as_deref()
			.and_then(|n| n.doc())
			.or_else(|| blob.as_deref().and_then(|p| p.doc()))
	};
	let port = crate::first_boot::web_port();
	if facts(
		doc_in_force().as_deref(),
		&crate::first_boot::my_addrs(),
		port,
	)
	.is_none()
	{
		info!("[talebox] Discovery has no record to announce yet.");
	}
	let spelling = spelling();
	let socket = match std::net::UdpSocket::bind(&spelling) {
		Ok(socket) => socket,
		Err(err) => {
			warn!("[talebox] Discovery couldn't listen on {spelling}: {err}");
			return None;
		},
	};
	socket.set_nonblocking(true).ok();
	let socket = match tokio::net::UdpSocket::from_std(socket) {
		Ok(socket) => socket,
		Err(err) => {
			warn!("[talebox] Discovery couldn't take the socket: {err}");
			return None;
		},
	};
	if let Ok(local) = socket.local_addr() {
		info!("[talebox] Discovery answers probes on {local} — `{KNOB}` turns it off.");
	}
	let facts = move || {
		facts(
			doc_in_force().as_deref(),
			&crate::first_boot::my_addrs(),
			port,
		)
	};
	Some(tokio::spawn(listen(socket, shutdown, facts)))
}

/// **Is this box announcing itself?** The knob, read the way every other
/// setting is: the keeper's row, then the installer's env, then
/// `config/knobs.toml`'s default — which is `true`.
pub fn wanted() -> bool { common::knobs::flag(KNOB) }

#[cfg(test)]
mod tests {
	use std::{net::SocketAddr, time::Duration};

	use common::federation::Doc;

	use super::*;

	const ROOT: [u8; 32] = [0x51; 32];

	fn doc() -> Doc {
		let me = Doc::node_name(&[1u8; 32]);
		let mut doc =
			Doc::bootstrap_at(&me, ROOT, "north", vec!["http://192.168.1.10:4000".into()]);
		// The body's own root — set by the signing a record in force has been
		// through, and the thing a reply announces.
		doc.root = ROOT;
		doc
	}

	/// A listener on a port the OS picked, and a client to ask through: the
	/// whole cell is real sockets on loopback, which is the honest ceiling
	/// outside a real television. The shutdown sender comes back with them so
	/// the channel stays open for as long as the cell runs.
	async fn pair(
		facts: Facts,
	) -> (
		tokio::net::UdpSocket,
		SocketAddr,
		tokio::task::JoinHandle<()>,
		watch::Sender<()>,
	) {
		let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
		let addr = socket.local_addr().unwrap();
		let (tx, rx) = watch::channel(());
		let task = tokio::spawn(listen(socket, rx, move || Some(facts.clone())));
		let client = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
		(client, addr, task, tx)
	}

	/// **A probe gets the family's name, its key, and where to dial it** —
	/// exactly what a fresh install has no other way to learn.
	#[tokio::test]
	async fn a_probe_gets_the_family_its_key_and_where_to_dial_it() {
		let doc = doc();
		let facts = facts(Some(&doc), &["http://192.168.1.10:4000".into()], 4000)
			.expect("a family in force is something to announce");
		let (client, addr, task, _tx) = pair(facts).await;

		client.send_to(wire::PROBE, addr).await.unwrap();
		let mut buf = [0u8; wire::DATAGRAM_MAX];
		let (len, _) =
			tokio::time::timeout(Duration::from_millis(800), client.recv_from(&mut buf))
				.await
				.expect("the box answers a probe")
				.unwrap();
		let reply = Reply::parse(&buf[..len]).expect("an answer of this wire's own format");

		assert_eq!(reply.root, hex::encode(ROOT));
		assert_eq!(reply.name, client::record::family_name(&ROOT));
		assert!(
			reply.at.contains(&"http://192.168.1.10:4000".to_owned()),
			"the box's own LAN address rides the answer: {:?}",
			reply.at
		);
		assert_eq!(reply.port, 4000);
		task.abort();
	}

	/// **Anything that is not the probe is silence** — and the responder is
	/// still alive afterwards, which is what makes the silence a rule rather
	/// than a dead socket. The timeout is short on purpose: a cell that waits a
	/// second to prove nothing happened is a suite that waits a minute.
	#[tokio::test]
	async fn a_malformed_or_oversized_datagram_gets_no_answer() {
		let doc = doc();
		let facts = facts(Some(&doc), &["http://192.168.1.10:4000".into()], 4000).unwrap();
		let (client, addr, task, _tx) = pair(facts).await;

		let oversized = vec![b'x'; 4096];
		for wrong in [
			b"TALEBOX-DISCOVER 2".as_slice(),
			b"hello".as_slice(),
			b"".as_slice(),
			oversized.as_slice(),
		] {
			client.send_to(wrong, addr).await.ok();
			let mut buf = [0u8; wire::DATAGRAM_MAX];
			assert!(
				tokio::time::timeout(Duration::from_millis(150), client.recv_from(&mut buf))
					.await
					.is_err(),
				"a datagram that isn't the probe must not be answered"
			);
		}

		// …and the very next probe is answered: the silence was a rule, not a
		// socket that fell over on the first stranger.
		client.send_to(wire::PROBE, addr).await.unwrap();
		let mut buf = [0u8; wire::DATAGRAM_MAX];
		let (len, _) =
			tokio::time::timeout(Duration::from_millis(800), client.recv_from(&mut buf))
				.await
				.expect("the responder is still listening")
				.unwrap();
		assert!(Reply::parse(&buf[..len]).is_some());
		task.abort();
	}

	/// **The knob turns the answer off, and it is *on* for a fresh box** — the
	/// owner's word (2026-11-25), and the reason a television can find a house
	/// at all. Off, `spawn` binds nothing at all: the port is never reached.
	#[tokio::test]
	async fn the_knob_turns_the_answer_off_and_is_on_by_default() {
		common::test_env::own_home();
		common::knobs::forget();
		assert!(wanted(), "a fresh box announces itself");

		turn(false);
		assert!(!wanted(), "the keeper's row is the word");
		let (_tx, rx) = watch::channel(());
		assert!(
			spawn(None, None, rx).await.is_none(),
			"off is off, and nothing is bound"
		);

		turn(true);
		assert!(wanted(), "and back on is one row away");
	}

	/// Write the knob's row and drop the cache `common::knobs` keeps: the
	/// keeper's row is what `resolve` reads first, exactly as the page's save
	/// leaves it.
	fn turn(on: bool) {
		let mut rows = common::knobs::turned();
		rows.insert(KNOB.to_owned(), serde_json::Value::Bool(on));
		common::knobs::write(&rows).expect("a test's own home");
		common::knobs::forget();
	}

	/// **A box with no family announces nothing** — there is no name, no key
	/// and no road, and a reply made of blanks would be a lie in JSON.
	#[test]
	fn a_family_with_no_record_answers_nothing() {
		assert_eq!(
			facts(None, &["http://192.168.1.10:4000".into()], 4000),
			None
		);
		assert_eq!(
			facts(Some(&Doc::default()), &[], 4000),
			None,
			"a record with no root yet is no family"
		);
	}

	/// **Only this network's addresses ride**, and the peer's own route is put
	/// first: the one address the asker certainly can dial is the one the
	/// kernel picked to answer it.
	#[test]
	fn the_answer_carries_this_network_and_puts_the_peers_own_road_first() {
		let doc = doc();
		let facts = facts(
			Some(&doc),
			&[
				"https://home.example:4000".into(),
				"http://192.168.1.10:4000".into(),
			],
			4000,
		)
		.unwrap();
		assert_eq!(facts.at, vec!["http://192.168.1.10:4000".to_owned()]);

		let here: IpAddr = "192.168.1.20".parse().unwrap();
		let text = answer(&facts, Some(here)).unwrap();
		let reply = Reply::parse(text.as_bytes()).unwrap();
		assert_eq!(reply.at[0], "http://192.168.1.20:4000");
		assert!(reply.at.contains(&"http://192.168.1.10:4000".to_owned()));
	}
}
