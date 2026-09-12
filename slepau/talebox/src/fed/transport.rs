//! **The socket.** Dial, accept, handshake, reconnect, and the one
//! short-lived connection `talebox doc push` opens per peer.
//!
//! Everything here is I/O; every *decision* it acts on belongs to
//! [`super::node`] ([`Node::heard`], [`inbound`]) or to
//! [`common::wire`] (the arithmetic). Keeping them apart is what lets the
//! decisions be tested without a network and the network be read without
//! the decisions — see [`super`]'s module doc for the map, the dial rules
//! and why exactly one connection exists per pair.

use std::{
	collections::{BTreeMap, BTreeSet},
	net::SocketAddr,
	sync::{
		Arc, RwLock,
		atomic::{AtomicU64, Ordering},
	},
	time::Duration,
};

use axum::{
	Router,
	extract::{
		ConnectInfo,
		ws::{Message, WebSocket, WebSocketUpgrade},
	},
	routing::get,
};
use common::{
	federation::{Doc, SignedDoc},
	reach::SignedReach,
	utils::LockRecover,
	wire::{Backoff, Hello, Peer, Proof, WIRE_QUEUE, Wire, WireKey, verify_proof},
};
use futures_util::{SinkExt, StreamExt};
use log::{debug, error, info, warn};
use pool::{PoolError, PoolResult};
use tokio::{
	net::TcpStream,
	sync::{broadcast, mpsc, watch},
	task::JoinHandle,
	time,
};
use tokio_rustls::{
	TlsConnector,
	rustls::{ClientConfig, RootCertStore, pki_types::ServerName},
};
use tokio_tungstenite::{
	WebSocketStream, client_async,
	tungstenite::{Message as Frame, handshake::client::generate_key, http::Request},
};

// Every rule this file acts on is decided next door: [`Node`] holds what
// the box believes, [`inbound`] says what a frame is answered with. This
// file owns none of them — it owns the socket they travel on.
use super::node::{Node, inbound};

/// The beacon cadence — the same twenty seconds the socket layer already
/// pings on, so a proxy that would drop an idle connection sees traffic on
/// both planes at the same rate and there is one number to reason about.
///
/// This is the *shipped* answer; the running node asks [`beacon_secs`].
pub const BEACON_SECS: u64 = 20;

/// The beacon cadence this node runs at — [`BEACON_SECS`], or the test
/// lane's `TALEBOX_BEACON_SECS`.
///
/// A two-box convergence a suite watches is a handful of beacons at the
/// shipped 20 s and a couple of seconds at the lane's 2 s. The *ratios* are
/// the semantics — [`stale_secs`] is two beacons, [`scan_secs`] one — so the
/// knob scales the three together, the same shape as `TALEBOX_JOIN_POLL_MS`
/// (`fed::join::poll_interval`): a cadence on the shipped loop, not another
/// code path. Unset, zero and garbage all answer the shipped number.
pub(super) fn beacon_secs() -> u64 {
	std::env::var("TALEBOX_BEACON_SECS")
		.ok()
		.and_then(|v| v.parse().ok())
		.filter(|s| *s > 0)
		.unwrap_or(BEACON_SECS)
}

/// How long a link may go without a frame before a fresh dial from the same
/// peer replaces it instead of being refused as a duplicate: two beacon
/// intervals (the old `STALE_SECS` constant, now scaled with the cadence).
///
/// A peer dials only while it holds no link to us, so a second connection is
/// one of two things: the dial rule's rare simultaneous pair — both ends
/// fresh, both beaconing — or the peer coming back from a link that died
/// quietly on our side. Two beacon intervals tell them apart: the first has
/// heard a beacon inside one, and a link silent for two is the one whose
/// fresh dial "one per pair" was refusing.
pub(super) fn stale_secs() -> u64 { beacon_secs() * 2 }

/// How often the supervisor re-reads the doc for peers to dial — one beacon
/// (the old `SCAN_SECS` constant).
///
/// A doc arrives by wire or by `talebox doc sign` in another process, and
/// either way a node that only noticed at restart would be a node whose
/// federation membership needs a reboot.
pub(super) fn scan_secs() -> u64 { beacon_secs() }

/// How long a handshake may take before the connection is dropped.
///
/// Four small frames over an already-open socket. A peer that can't manage
/// them in ten seconds is a peer whose connection we should be re-dialing,
/// not holding open — a half-finished handshake occupies the one slot the
/// registry allows that pair.
pub(super) const HANDSHAKE_SECS: u64 = 10;

/// TCP connect / websocket upgrade timeout, dialing out.
pub(super) const CONNECT_SECS: u64 = 15;

/// How long one frame may sit unsent before the connection is called dead.
///
/// One number, set in three places: the kernel's user timeout on a dialed
/// socket (bytes the peer hasn't acknowledged in this long close it — the
/// black-holed peer's real detector, which turns TCP's quarter of an hour of
/// retransmissions into half a minute), the pump's write, and the session's
/// send. A beacon is due every twenty seconds, so thirty is a beacon and a
/// half of the peer taking nothing, and a reconnect costs one handshake —
/// cheaper than any wait longer than this.
pub(super) const WRITE_SECS: u64 = 30;

/// Beacon ticks between *idle* gossip sweeps — an empty spool still asks
/// auth's pen for freshness (the revocation watermark, mostly) every five
/// minutes or so, which is what bounds how long a revoked token outlives
/// its revocation on a box no pocket visits.
pub(super) const GOSSIP_IDLE_TICKS: u64 = 15;

/// The live connections, one per peer name.
///
/// This answers "is this pair already wired?" — and, since FED-6, "is that
/// wire alive?": a slot remembers when its session last heard the peer, and
/// a fresh, authenticated connection arriving beside a slot that has been
/// silent past [`stale_secs`] takes it over rather than being refused. The
/// registry still owns no socket. Taking a slot over drops the old
/// session's [`watch`] sender, and the session ends itself on that; and a
/// session leaving only forgets a claim that is still its own, so the one
/// that replaced it is never released by the one it replaced.
#[derive(Default)]
pub(super) struct Links {
	slots: RwLock<BTreeMap<String, Slot>>,
	/// Claims are numbered so a release can tell its own slot from a
	/// successor's; a name alone can't.
	serial: AtomicU64,
}

struct Slot {
	serial: u64,
	/// The last frame in on this connection — tokio's clock, so a paused
	/// test can age a link without waiting.
	heard: time::Instant,
	/// The session holds the receiving end; dropping this is its cue to go.
	_alive: watch::Sender<()>,
}

/// A claimed slot, held by the session that claimed it for its whole life.
pub(super) struct Held {
	serial: u64,
	/// The claim took a quiet link over rather than an empty slot.
	pub(super) replaced: bool,
	gone: watch::Receiver<()>,
}

impl Held {
	/// Resolves once a fresh connection has taken this slot over.
	pub(super) async fn taken(&mut self) {
		// Nothing is ever sent on the channel: the only way `changed` returns
		// is the sender being dropped, which is exactly the takeover.
		while self.gone.changed().await.is_ok() {}
	}
}

impl Links {
	/// Claims the slot for `peer`: `None` if a live connection holds it.
	///
	/// A connection silent past [`stale_secs`] is not live. It is told to
	/// close, and the claim says so (`replaced`), so the log can tell a
	/// takeover from a first wiring.
	pub(super) fn claim(&self, peer: &str) -> Option<Held> {
		let mut slots = self.slots.wlock();
		let replaced = match slots.get(peer) {
			None => false,
			Some(slot) if slot.heard.elapsed() >= Duration::from_secs(stale_secs()) => true,
			Some(_) => return None,
		};
		let serial = self.serial.fetch_add(1, Ordering::Relaxed) + 1;
		let (alive, gone) = watch::channel(());
		// The insert drops the old slot, sender and all — the old session's cue.
		slots.insert(peer.to_owned(), Slot {
			serial,
			heard: time::Instant::now(),
			_alive: alive,
		});
		Some(Held {
			serial,
			replaced,
			gone,
		})
	}

	/// A frame came in on the connection holding `held`.
	pub(super) fn heard(&self, peer: &str, held: &Held) {
		if let Some(slot) = self.slots.wlock().get_mut(peer) {
			if slot.serial == held.serial {
				slot.heard = time::Instant::now();
			}
		}
	}

	/// Forgets the claim — if it is still `held`'s. A slot taken over belongs
	/// to the newer session, and the old one leaving must not take it along.
	pub(super) fn release(&self, peer: &str, held: &Held) {
		let mut slots = self.slots.wlock();
		if slots
			.get(peer)
			.is_some_and(|slot| slot.serial == held.serial)
		{
			slots.remove(peer);
		}
	}

	pub(super) fn holds(&self, peer: &str) -> bool { self.slots.rlock().contains_key(peer) }
}

// ── who dials whom ──────────────────────────────────────────────

/// Which side of a pair opens the connection.
///
/// One connection per pair or two nodes trade duplicate beacons and every
/// ping arrives twice. See the module docs for the three rules; they are
/// here rather than inline so the answer is a test.
///
/// `my_roads` is where *we* can be reached (the record's addresses, plus the
/// relay word when the box has one) and `peer_card` is the peer's own last
/// word. A card counts exactly the way a record address does: a box whose
/// record entry is empty — NAT'd, in the plan's words — is still dialable
/// when its card carries an address or a relay, so the pair picks its one
/// dialer instead of both giving up (*W4*, `docs/family_directory.md`).
pub fn should_dial(
	me: &str,
	my_roads: &[String],
	peer: &str,
	peer_seeds: &[String],
	peer_card: Option<&SignedReach>,
) -> bool {
	let peer_dialable = !peer_seeds.is_empty()
		|| peer_card
			.is_some_and(|card| !card.card.at.is_empty() || !card.card.relay.is_empty());
	if !peer_dialable {
		// Nothing to dial. A household behind NAT lists no address and
		// reaches out instead, exactly as a client does.
		return false;
	}
	if my_roads.is_empty() {
		// We are the unreachable one, so the duty is ours whatever the names
		// say — otherwise a NAT'd node with the higher name waits forever for
		// a dial that cannot arrive.
		return true;
	}
	me < peer
}

/// The roads one dialer tries, in the one order the design fixes: every seed
/// in the record first, then — only when all of them have failed — the
/// peer's own card, its `at` and then its relay.
///
/// Cards are **addresses to dial, never URLs to fetch** (`docs/family.md`,
/// "Reach cards"): the caller hands each one to the socket, and an address
/// change costs no epoch and no root signature.
pub(super) fn dial_roads(seeds: &[String], card: Option<&SignedReach>) -> Vec<String> {
	let mut roads = seeds.to_vec();
	if let Some(card) = card {
		roads.extend(card.card.at.iter().cloned());
		if !card.card.relay.is_empty() {
			roads.push(card.card.relay.clone());
		}
	}
	roads
}

// ── the transport, reduced to two channels ─────────────────────────────

/// A peer connection as text frames and nothing else.
///
/// Both directions collapse to this: axum's `WebSocket` on the way in,
/// tungstenite's on the way out. Reducing them here means [`session`] is
/// written once, and that a test can drive the very same code over a pair
/// of channels with no socket at all — which is how the loss tests inject a
/// drop, a reorder and a duplicate.
pub struct Link {
	out: mpsc::Sender<String>,
	inbox: mpsc::Receiver<String>,
}

impl Link {
	/// A pair of links wired to each other. The test seam, and the shape
	/// both pumps below produce.
	#[cfg(test)]
	pub fn pair() -> (Self, Self) {
		let (a_tx, a_rx) = mpsc::channel(WIRE_QUEUE);
		let (b_tx, b_rx) = mpsc::channel(WIRE_QUEUE);
		(
			Self {
				out: a_tx,
				inbox: b_rx,
			},
			Self {
				out: b_tx,
				inbox: a_rx,
			},
		)
	}

	/// A link from raw halves — how [`super::weather`] builds one with its
	/// interposer task in the middle. Test-only for the same reason
	/// [`Link::pair`] is.
	#[cfg(test)]
	pub(super) fn from_parts(
		out: mpsc::Sender<String>,
		inbox: mpsc::Receiver<String>,
	) -> Self {
		Self { out, inbox }
	}

	/// `false` means the far side is gone — or that its outbox has been full
	/// for [`WRITE_SECS`], which is the same thing wearing an open socket.
	pub async fn send(&self, text: String) -> bool {
		time::timeout(Duration::from_secs(WRITE_SECS), self.out.send(text))
			.await
			.is_ok_and(|sent| sent.is_ok())
	}

	/// `None` means the far side is gone.
	pub async fn recv(&mut self) -> Option<String> { self.inbox.recv().await }

	async fn recv_within(&mut self, secs: u64) -> Option<String> {
		time::timeout(Duration::from_secs(secs), self.recv())
			.await
			.ok()
			.flatten()
	}
}

/// Splits a websocket into the two pump tasks a [`Link`] is made of.
///
/// Binary frames are dropped rather than decoded: this plane is JSON text,
/// the same format [`common::socket::SocketMessage`] uses, so a human
/// tailing either plane reads one thing. Pings and closes are tungstenite's
/// and axum's business, not ours.
///
/// The writer gives a frame [`WRITE_SECS`] to leave. A socket the kernel
/// hasn't drained in that long is a peer that is gone whatever the socket
/// says, and the writer ends the reader too: a black hole never errors, so
/// a reader left waiting on it would keep the session — and the pair's one
/// slot — alive on a socket nothing can leave. Both halves gone is the
/// socket closed, and the session finds out the ordinary way, as a `None`.
macro_rules! pump {
	($ws:expr, $frame:path, $text:expr) => {{
		let (mut sink, mut stream) = $ws.split();
		let (out_tx, mut out_rx) = mpsc::channel::<String>(WIRE_QUEUE);
		let (in_tx, in_rx) = mpsc::channel::<String>(WIRE_QUEUE);
		let reader = tokio::spawn(async move {
			while let Some(Ok(message)) = stream.next().await {
				#[allow(clippy::redundant_closure_call)]
				let Some(text) = ($text)(message) else {
					continue;
				};
				if in_tx.send(text).await.is_err() {
					break;
				}
			}
		});
		tokio::spawn(async move {
			let deadline = Duration::from_secs(WRITE_SECS);
			while let Some(text) = out_rx.recv().await {
				let sent = time::timeout(deadline, sink.send($frame(text.into()))).await;
				if !matches!(sent, Ok(Ok(()))) {
					break;
				}
			}
			// The close frame gets the same patience, and the reader goes
			// either way: after a goodbye there is nothing left to hear, and
			// after a deadline there was never going to be.
			time::timeout(deadline, sink.close()).await.ok();
			reader.abort();
		});
		Link {
			out: out_tx,
			inbox: in_rx,
		}
	}};
}

fn axum_link(socket: WebSocket) -> Link {
	pump!(socket, Message::Text, |m| match m {
		Message::Text(t) => Some(t.as_str().to_owned()),
		_ => None,
	})
}

fn dialed_link(ws: WebSocketStream<Stream>) -> Link {
	pump!(ws, Frame::Text, |m| match m {
		Frame::Text(t) => Some(t.as_str().to_owned()),
		_ => None,
	})
}

// ── the handshake ──────────────────────────────────────────────────────

/// Node-key mutual proof, identical on both sides.
///
/// Each side sends a [`Hello`] with a fresh challenge, then answers the
/// other's with a [`Proof`] signed by its node key. [`verify_proof`] checks
/// that signature **against the placement doc** — there is no WebPKI here,
/// the doc is the CA, and an Ed25519 signature that verifies perfectly is
/// still refused unless the key it verified under is enrolled. Enrollment
/// is the only way onto this plane, which is what makes signing a doc the
/// whole access story.
pub async fn handshake(link: &mut Link, key: &WireKey, doc: &Doc) -> PoolResult<Peer> {
	let ours = Hello::new(key.public(), doc.epoch);
	let text = serde_json::to_string(&ours)
		.map_err(|e| PoolError::Format(format!("wire hello: {e}")))?;
	if !link.send(text).await {
		return Err(PoolError::Refused("The peer hung up before hello".into()));
	}
	let theirs: Hello = read(link, "hello").await?;
	let proof = key.prove(&theirs);
	let text = serde_json::to_string(&proof)
		.map_err(|e| PoolError::Format(format!("wire proof: {e}")))?;
	if !link.send(text).await {
		return Err(PoolError::Refused("The peer hung up before proving".into()));
	}
	let answer: Proof = read(link, "proof").await?;
	verify_proof(&ours, &answer, doc).inspect_err(|err| {
		// A stranger at the door is worth a record, not just a log line: an
		// unenrolled key knocking repeatedly is the shape of both a
		// misconfigured join and somebody trying one. The name is derived
		// from the key it offered, so a merged log can count the knocks.
		vreji::fed::log_epoch(
			&Doc::node_name(&answer.node_pk),
			theirs.doc_epoch,
			doc.epoch,
			false,
		);
		warn!("[fed] Refusing a peer: {err}");
	})
}

async fn read<T: serde::de::DeserializeOwned>(
	link: &mut Link,
	what: &str,
) -> PoolResult<T> {
	let Some(text) = link.recv_within(HANDSHAKE_SECS).await else {
		return Err(PoolError::Refused(format!(
			"No {what} from the peer within {HANDSHAKE_SECS}s"
		)));
	};
	serde_json::from_str(&text).map_err(|e| PoolError::Format(format!("wire {what}: {e}")))
}

// ── the session ────────────────────────────────────────────────────────

/// One peer connection, from a finished handshake to a dead socket.
///
/// Written once and shared by both directions: after the handshake there is
/// no such thing as a client or a server here, only two nodes with the same
/// four messages and the same duties.
pub async fn session(node: Arc<Node>, peer: Peer, mut link: Link) {
	let name = peer.name.clone();
	let Some(mut held) = node.links.claim(&name) else {
		// The duplicate this pair's dial rule was meant to prevent. Closing
		// is the whole handling: the surviving connection is already
		// beaconing, and two would double every message.
		info!("[fed] Dropping a second connection to {name}; one per pair.");
		return;
	};
	if held.replaced {
		info!(
			"[fed] {name} is back on a fresh connection; closing the one it went quiet on."
		);
	}
	info!("[fed] Wired to {name} ({}).", peer.tier.as_str());

	let opened = pool::now_secs();
	let mut msgs_in = 0u64;
	let mut msgs_out = 0u64;
	let mut wire_rx = node.wire.subscribe();
	let mut shutdown = node.shutdown.clone();
	let mut doc_applied = node.doc_applied.subscribe();

	// Ours first, unprompted: the peer can fence us and we can fence it
	// without either waiting out a beacon interval. A peer that won't take
	// even this one ends the session here, not after a wait for a frame that
	// is never coming.
	let mut alive = send(&link, Wire::Beacon(node.beacon()), &mut msgs_out).await;

	while alive {
		tokio::select! {
			_ = shutdown.changed() => alive = false,
			// A fresh, authenticated connection from this peer took the slot.
			// It dials only while it holds no link to us, so this one is dead
			// from its side whatever our socket says.
			_ = held.taken() => alive = false,
			// The doc is the CA, and it stays the CA after the handshake: a
			// doc that no longer names this peer closes the session it opened
			// while enrolled — otherwise removal means nothing until the peer
			// happens to reconnect.
			changed = doc_applied.changed() => {
				if changed.is_err() {
					alive = false;
					continue;
				}
				let named = node
					.doc()
					.and_then(|doc| doc.node(&name).map(|e| e.key == peer.node_pk))
					.unwrap_or(false);
				if !named {
					info!("[fed] The doc in force no longer names {name}; closing its session.");
					alive = false;
				}
			},
			frame = link.recv() => {
				let Some(text) = frame else {
					alive = false;
					continue;
				};
				node.links.heard(&name, &held);
				msgs_in += 1;
				for reply in inbound(&node, &name, &text) {
					if !send(&link, reply, &mut msgs_out).await {
						alive = false;
						break;
					}
				}
			},
			message = wire_rx.recv() => match message {
				Ok(message) => {
					// A sealed key is for exactly one box. Every other session
					// lets it pass: nobody else could open it, and nobody else
					// should hold it.
					if let Wire::Key(key) = &message {
						if key.to != peer.node_pk {
							continue;
						}
					}
					if !send(&link, message, &mut msgs_out).await {
						alive = false;
					}
				},
				// The queue is a broadcast and not a bounded mpsc precisely so
				// one wedged peer can't block every other. A lost ping is
				// survivable by design; a lost doc or head is repaired by the
				// next beacon comparison.
				Err(broadcast::error::RecvError::Lagged(n)) => {
					warn!("[fed] {name} fell {n} message(s) behind; the next beacon repairs it.");
				},
				Err(broadcast::error::RecvError::Closed) => alive = false,
			},
		}
	}

	node.links.release(&name, &held);
	let up = pool::now_secs().saturating_sub(opened);
	let epoch = node
		.peers
		.rlock()
		.get(&name)
		.map(|s| s.beacon.epoch)
		.unwrap_or(0);
	// On a finished round rather than on connect: "last heard from kilim"
	// has to mean the wire carried something both ways, or a half-open
	// socket that never errors is a peer the screen calls healthy.
	vreji::fed::log_sync(&name, epoch, msgs_in, msgs_out, up);
	info!("[fed] {name} disconnected after {up}s ({msgs_in} in, {msgs_out} out).");
}

async fn send(link: &Link, message: Wire, count: &mut u64) -> bool {
	let kind = message.kind();
	let text = match message.encode() {
		Ok(v) => v,
		// The ceiling, refused where the thing that grew is still on the
		// stack. A peer discovering it for us would only report a dropped
		// connection.
		Err(err) => {
			error!("[fed] Not sending a {kind}: {err}");
			return true;
		},
	};
	*count += 1;
	link.send(text).await
}

// ── the server side ────────────────────────────────────────────────────

/// `/fed/stream`, mounted on the node's own front door.
///
/// An empty router when this box has no wire, so an unfederated node's
/// `/fed/stream` is a 404 from the door's fallback — which is the truth,
/// rather than a websocket that accepts and then refuses everyone.
pub fn routes(node: Option<Arc<Node>>) -> Router {
	let Some(node) = node else {
		return Router::new();
	};
	Router::new().route(
		crate::web::routing::FED_STREAM,
		get(
			move |upgrade: WebSocketUpgrade, ConnectInfo(who): ConnectInfo<SocketAddr>| {
				let node = node.clone();
				async move { upgrade.on_upgrade(move |socket| accept(node, who, socket)) }
			},
		),
	)
}

async fn accept(node: Arc<Node>, who: SocketAddr, socket: WebSocket) {
	let Some(doc) = node.doc() else {
		info!("[fed] {who} knocked, but this box has no placement doc to check it against.");
		return;
	};
	let mut link = axum_link(socket);
	let peer = match handshake(&mut link, &node.key, &doc).await {
		Ok(v) => v,
		Err(err) => {
			warn!("[fed] Refused {who}: {err}");
			return;
		},
	};
	session(node, peer, link).await;
}

// ── the dial-out side ──────────────────────────────────────────────────

/// Either leg, so the websocket doesn't care which one it got. The same
/// shape `client/src/conn.rs` dials home with — one TLS stack for the tree,
/// not two.
pub(super) enum Stream {
	Plain(TcpStream),
	Tls(Box<tokio_rustls::client::TlsStream<TcpStream>>),
}

macro_rules! delegate {
	($self:ident, $inner:ident, $call:expr) => {
		match &mut *$self {
			Stream::Plain($inner) => $call,
			Stream::Tls($inner) => $call,
		}
	};
}

impl tokio::io::AsyncRead for Stream {
	fn poll_read(
		mut self: std::pin::Pin<&mut Self>,
		cx: &mut std::task::Context<'_>,
		buf: &mut tokio::io::ReadBuf<'_>,
	) -> std::task::Poll<std::io::Result<()>> {
		delegate!(self, s, std::pin::Pin::new(s).poll_read(cx, buf))
	}
}

impl tokio::io::AsyncWrite for Stream {
	fn poll_write(
		mut self: std::pin::Pin<&mut Self>,
		cx: &mut std::task::Context<'_>,
		buf: &[u8],
	) -> std::task::Poll<std::io::Result<usize>> {
		delegate!(self, s, std::pin::Pin::new(s).poll_write(cx, buf))
	}
	fn poll_flush(
		mut self: std::pin::Pin<&mut Self>,
		cx: &mut std::task::Context<'_>,
	) -> std::task::Poll<std::io::Result<()>> {
		delegate!(self, s, std::pin::Pin::new(s).poll_flush(cx))
	}
	fn poll_shutdown(
		mut self: std::pin::Pin<&mut Self>,
		cx: &mut std::task::Context<'_>,
	) -> std::task::Poll<std::io::Result<()>> {
		delegate!(self, s, std::pin::Pin::new(s).poll_shutdown(cx))
	}
}

/// `(tls, host, port)` from a doc address. The same parse
/// `client::conn::Config::address` does, and the same refusal for a bare
/// host: a scheme-less address is ambiguous about TLS, and guessing wrong
/// is either a failed dial or a plaintext one.
///
/// `pub(crate)` because the blob plane dials the very same `addrs` out of
/// the very same doc: two parsers over one column is one of them learning
/// about a scheme the other refuses, and the disagreement would show up as
/// a plaintext dial rather than as a compile error.
pub(crate) fn address(addr: &str) -> Result<(bool, String, u16), String> {
	let (tls, rest) = match addr.split_once("://") {
		Some(("https" | "wss", rest)) => (true, rest),
		Some(("http" | "ws", rest)) => (false, rest),
		_ => return Err(format!("'{addr}' needs an http:// or https:// scheme")),
	};
	let rest = rest.trim_end_matches('/');
	let default_port = if tls { 443 } else { 80 };
	// A bare ipv6 literal ends in ']': its colons aren't a port
	let (host, port) = match rest.rsplit_once(':') {
		Some((host, port)) if !rest.ends_with(']') => (
			host,
			port
				.parse::<u16>()
				.map_err(|_| format!("'{port}' is not a port"))?,
		),
		_ => (rest, default_port),
	};
	if host.is_empty() {
		return Err(format!("'{addr}' has no host"));
	}
	Ok((tls, host.to_owned(), port))
}

/// WebPKI roots, for a peer that happens to sit behind a public certificate.
///
/// This is **not** what authenticates the peer — the handshake is, against
/// the doc. TLS here buys confidentiality on a hop that may cross the open
/// internet; a self-signed or absent certificate changes nothing about who
/// is allowed on the plane.
fn tls_config() -> Arc<ClientConfig> {
	use std::sync::OnceLock;
	static CONFIG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
	CONFIG
		.get_or_init(|| {
			let roots = RootCertStore {
				roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
			};
			Arc::new(
				ClientConfig::builder()
					.with_root_certificates(roots)
					.with_no_client_auth(),
			)
		})
		.clone()
}

pub(super) async fn connect(addr: &str) -> Result<(Stream, bool, String, u16), String> {
	let (tls, host, port) = address(addr)?;
	// The address is not repeated in these: every caller already has it, and
	// `deliver`'s per-peer line prefixes the doc's own spelling of it. Saying
	// it twice is how a report stops being read.
	let tcp = time::timeout(
		Duration::from_secs(CONNECT_SECS),
		TcpStream::connect((host.as_str(), port)),
	)
	.await
	.map_err(|_| format!("didn't answer within {CONNECT_SECS}s"))?
	.map_err(|err| err.to_string())?;
	tcp.set_nodelay(true).ok();
	if let Err(err) = tune(&tcp) {
		// Not fatal: the pump's own deadline still bounds the wedge, only
		// later than the kernel would have.
		warn!("[fed] Couldn't set keepalive on the socket to {host}: {err}");
	}
	if !tls {
		return Ok((Stream::Plain(tcp), tls, host, port));
	}
	let name = ServerName::try_from(host.clone())
		.map_err(|_| format!("'{host}' is not a valid server name"))?;
	let stream = TlsConnector::from(tls_config())
		.connect(name, tcp)
		.await
		.map_err(|err| format!("TLS to {host}: {err}"))?;
	Ok((Stream::Tls(Box::new(stream)), tls, host, port))
}

/// What a dialed socket wears besides nodelay, so the kernel finds a black
/// hole in seconds.
///
/// Keepalive probes after one beacon interval of quiet, every five seconds,
/// three times — a NAT that forgets an idle mapping hears from us first, and
/// a peer that vanished without a FIN is found inside [`stale_secs`]. And,
/// where the kernel offers it, a user timeout of [`WRITE_SECS`]: bytes the
/// peer never acknowledges close the socket then, instead of after TCP's
/// quarter of an hour of retransmissions — which is the wedge FED-6 names,
/// since a session beacons every twenty seconds and so always has bytes in
/// flight. A healthy link notices neither.
///
/// The accepting side is not tuned here: that socket is hyper's, behind the
/// front door's nginx, whose proxy timeouts play the same part.
pub(super) fn tune(tcp: &TcpStream) -> std::io::Result<()> {
	let sock = socket2::SockRef::from(tcp);
	let keepalive = socket2::TcpKeepalive::new()
		.with_time(Duration::from_secs(beacon_secs()))
		.with_interval(Duration::from_secs(5));
	#[cfg(any(target_os = "linux", target_os = "android", target_os = "macos"))]
	let keepalive = keepalive.with_retries(3);
	sock.set_tcp_keepalive(&keepalive)?;
	#[cfg(any(target_os = "linux", target_os = "android"))]
	sock.set_tcp_user_timeout(Some(Duration::from_secs(WRITE_SECS)))?;
	Ok(())
}

/// Opens `/fed/stream` on one of the peer's addresses.
pub(super) async fn dial(addr: &str) -> Result<Link, String> {
	let (stream, tls, host, port) = connect(addr).await?;
	let scheme = if tls { "wss" } else { "ws" };
	let path = crate::web::routing::FED_STREAM;
	// Hand-built so tungstenite takes it as-is, exactly as `client`'s does.
	let request = Request::builder()
		.uri(format!("{scheme}://{host}:{port}{path}"))
		.header("Host", format!("{host}:{port}"))
		.header("Connection", "Upgrade")
		.header("Upgrade", "websocket")
		.header("Sec-WebSocket-Version", "13")
		.header("Sec-WebSocket-Key", generate_key())
		.body(())
		.map_err(|err| format!("bad request for {addr}: {err}"))?;
	let (ws, _) = time::timeout(
		Duration::from_secs(CONNECT_SECS),
		client_async(request, stream),
	)
	.await
	.map_err(|_| format!("{addr} didn't finish the handshake"))?
	.map_err(|err| format!("{addr}: {err}"))?;
	Ok(dialed_link(ws))
}

/// How a dialer reaches an address. Test-only: the default is [`dial`],
/// and a test hands the node a connector that answers with a weathered
/// [`Link`] into the peer's accept path instead — which is what lets two
/// whole nodes run [`spawn`]'s full loop in one process, under weather,
/// with nothing mocked but the socket (docs/net_testing.md, instrument 1).
#[cfg(test)]
pub(super) type Connector = Arc<
	dyn Fn(String) -> futures_util::future::BoxFuture<'static, Result<Link, String>>
		+ Send
		+ Sync,
>;

/// The one place the dial-out side escapes [`Link`] into real TCP — or, in
/// a test build holding a connector, doesn't. `node` is only read for that
/// connector, so a non-test build has no use for it.
#[cfg_attr(not(test), allow(unused_variables))]
async fn connect_link(node: &Node, addr: &str) -> Result<Link, String> {
	#[cfg(test)]
	{
		let connector = node.connector.rlock().clone();
		if let Some(connect) = connector {
			return connect(addr.to_owned()).await;
		}
	}
	dial(addr).await
}

/// One peer, kept connected.
///
/// Exits when the peer leaves the doc or the node shuts down. The backoff
/// resets only on a session that actually ran — a connection that came up
/// and immediately died is the same outage, and resetting on it turns
/// backoff into a tight loop.
pub(super) async fn dialer(node: Arc<Node>, name: String) {
	let mut backoff = Backoff::default();
	let mut shutdown = node.shutdown.clone();
	loop {
		let (seeds, card) = match node.doc().and_then(|d| d.node(&name).cloned()) {
			Some(entry) => (entry.at, node.reach_of(&name)),
			None => {
				info!("[fed] {name} is no longer in the doc; not dialing it any more.");
				return;
			},
		};
		let roads = dial_roads(&seeds, card.as_ref());
		if !node.links.holds(&name) {
			for addr in &roads {
				match connect_link(&node, addr).await {
					Ok(link) => {
						if attempt(&node, &name, link).await {
							backoff.reset();
						}
						break;
					},
					Err(err) => debug!("[fed] {name} at {addr}: {err}"),
				}
			}
		}
		let wait = backoff.next_wait();
		tokio::select! {
			_ = shutdown.changed() => return,
			_ = time::sleep(wait) => {},
		}
	}
}

/// Handshakes and runs one session. `true` if it got as far as a session.
async fn attempt(node: &Arc<Node>, name: &str, mut link: Link) -> bool {
	let Some(doc) = node.doc() else {
		return false;
	};
	let peer = match handshake(&mut link, &node.key, &doc).await {
		Ok(v) => v,
		Err(err) => {
			warn!("[fed] {name} refused us, or we refused it: {err}");
			return false;
		},
	};
	if peer.name != name {
		// The address in the doc answered with a different node's key. Not a
		// failure to retry quietly: somebody's addrs are wrong, or somebody
		// is standing in the middle.
		error!(
			"[fed] Dialed {name} and {} answered. Check the doc's addrs.",
			peer.name
		);
		return false;
	}
	session(node.clone(), peer, link).await;
	true
}

// ── the tasks ──────────────────────────────────────────────────────────

/// Every node-level task the wire needs. Empty when this box has no wire.
///
/// `blob` is the node's HTTP plane, and it is here because the beacon
/// loop's down-sweep is where a stage's held writes go home: the sweep sees
/// the WAN come back, and [`crate::union::deliver_stages`] needs a key to
/// sign the hop with. `serve.rs` builds it after the wire, which is why it
/// arrives as an argument rather than off the node.
pub fn spawn(
	node: Option<Arc<Node>>,
	blob: Option<Arc<crate::blob::Plane>>,
) -> Vec<JoinHandle<()>> {
	let Some(node) = node else {
		return vec![];
	};
	match node.me() {
		Some(me) => info!(
			"[fed] This box is '{me}' on doc epoch {}.",
			node.fed.seen_epoch()
		),
		None => info!(
			"[fed] No placement doc naming this box yet \u{2014} a federation of zero, \
			 which is exactly one node's worth of behaviour."
		),
	}
	// No `pings` task here: each carried service's fanout is drained by
	// `common::node::Plane`, one task per service, registered when the
	// service is built. Two producers on one loop guard would be one
	// producer too many.
	vec![
		tokio::spawn(beacons(node.clone(), blob)),
		tokio::spawn(supervisor(node)),
	]
}

/// The 20s cadence: re-read the doc, beacon, notice who went quiet, and
/// take a returning owner what was held for it.
async fn beacons(node: Arc<Node>, blob: Option<Arc<crate::blob::Plane>>) {
	let mut shutdown = node.shutdown.clone();
	let mut tick = time::interval(Duration::from_secs(beacon_secs()));
	let mut ticks: u64 = 0;
	tick.tick().await;
	loop {
		tokio::select! {
			_ = shutdown.changed() => return,
			_ = tick.tick() => {},
		}
		// A doc signed by `talebox doc sign` in another process lands on
		// disk, not in this one's cache. Re-reading here is what makes a
		// ceremony take effect without a restart — the whole delivery, see
		// `Node::reread_doc`.
		node.reread_doc();
		node.wire.beacon(node.beacon());
		// The WAN coming back is the stage's whole event, and this sweep is the
		// only thing in the process that can see it happen: a peer leaving the
		// down set means its beacon arrived after a silence long enough to have
		// been journaled through.
		for peer in node.sweep_down() {
			node.drain_stages(&peer);
		}
		// The sweep above is the *event* — the WAN coming back — and it is not
		// the only opportunity: a Pi that lost power at the campsite and boots
		// at home never sees a peer leave a down set it was never in. So the
		// delivery is a pass over what is actually still held, every tick, and
		// it makes no request at all when there is nothing to say. `None` is a
		// box with no pool and so no node key — nothing to sign a union with,
		// and nothing federated to deliver to.
		if let Some(blob) = &blob {
			crate::union::deliver_held(&node, blob).await;
			// …and the fold lane's half: the facts this box holds for every
			// member-writable dataset, offered to every live member. Silent when
			// the box folds nothing, which is the commonest box there is.
			crate::union::deliver_facts(&node, blob).await;
			// …and the node's pocket goes to auth's pen: spooled mint-requests
			// out, envelopes and the revocation watermark back (D5/D7). Every
			// tick while the spool has something to say; a few minutes apart
			// otherwise, so freshness still crosses a quiet WAN for the price
			// of one tiny POST.
			let carrying = common::gossip::pocket()
				.and_then(|p| p.lock().ok().map(|p| p.carrying()))
				.unwrap_or(0);
			if carrying > 0 || ticks % GOSSIP_IDLE_TICKS == 0 {
				crate::union::gossip_sweep(&node, blob).await;
			}
		}
		ticks += 1;
	}
}

/// Keeps one dialer per peer this node is the one to dial.
async fn supervisor(node: Arc<Node>) {
	let mut shutdown = node.shutdown.clone();
	let mut dialing: BTreeSet<String> = BTreeSet::new();
	let mut tick = time::interval(Duration::from_secs(scan_secs()));
	loop {
		tokio::select! {
			_ = shutdown.changed() => return,
			_ = tick.tick() => {},
		}
		let (Some(doc), Some(me)) = (node.doc(), node.me()) else {
			continue;
		};
		let mut mine = doc.node(&me).map(|e| e.at.clone()).unwrap_or_default();
		// Our own relay is a road too — the same word our card carries —
		// so a NAT'd box with one is not "the unreachable one" any more and
		// the pair's names pick the dialer, exactly one.
		if let Some(relay) = node.relay() {
			mine.push(relay);
		}
		for (name, entry) in &doc.boxes {
			if name == &me || dialing.contains(name) {
				continue;
			}
			if !should_dial(&me, &mine, name, &entry.at, node.reach_of(name).as_ref()) {
				continue;
			}
			dialing.insert(name.clone());
			tokio::spawn(dialer(node.clone(), name.clone()));
		}
		// A peer that left the record: its dialer exits on its own next round,
		// so this only forgets it here so a re-added peer is re-spawned.
		dialing.retain(|name| doc.boxes.contains_key(name));
	}
}

// ── `talebox doc push`'s delivery ──────────────────────────────────────

/// **The seam `src/doc.rs` lands on.** Hands the doc in force to every peer.
///
/// One short-lived connection per peer rather than the persistent one,
/// because `doc push` runs in its own process: a CLI invocation cannot
/// reach a running node's [`WireHandle`], and inventing an IPC channel so it
/// could would be a second delivery path to keep honest forever. The dial,
/// the handshake and the encoding are the identical code the persistent
/// task uses — only the lifetime differs, and a ceremony a human runs by
/// hand wants a per-peer report anyway.
///
/// Peers with no address dial *us*; there is nothing to push to them here,
/// and they take the new doc on their next beacon by
/// [`fence_by_delivery`] — which is reported rather than passed over,
/// because "delivered to 2 of 3" is the fact a human needs.
///
/// `src/doc.rs`'s `deliver` wraps this in a current-thread runtime and
/// prints the pairs; that is the only caller, and the only place in the CLI
/// that needs a runtime at all.
pub async fn deliver(
	me: Option<&str>,
	doc: &Doc,
	signed: &SignedDoc,
	key: &WireKey,
) -> Vec<(String, Result<String, String>)> {
	deliver_except(me, &[], doc, signed, key).await
}

/// [`deliver`], minus the peers the caller has already dealt with.
///
/// The checkout ceremony has its own, stricter answer for the node losing
/// the pen — it refuses the whole flip unless that one *confirmed* the epoch
/// — and dialing it a second time here would report it twice and, on a bad
/// day, say two different things about it.
pub async fn deliver_except(
	me: Option<&str>,
	done: &[&str],
	doc: &Doc,
	signed: &SignedDoc,
	key: &WireKey,
) -> Vec<(String, Result<String, String>)> {
	let mut out = vec![];
	for name in doc.boxes.keys() {
		if Some(name.as_str()) == me || done.contains(&name.as_str()) {
			continue;
		}
		out.push((
			name.clone(),
			deliver_to(name, doc, signed, key)
				.await
				.map(|took| took.to_string()),
		));
	}
	out
}

/// What one delivery actually achieved.
///
/// The distinction is the whole reason [`fence_owner`] can exist: a frame
/// that left this box is not a doc a peer read, and a ceremony that treats
/// the two the same is a ceremony that signs away a pen into a partition.
/// `doc push` prints both and is happy either way, because the beacon
/// comparison repairs it; a checkout is not.
#[derive(Clone, Debug)]
pub enum Took {
	/// The peer beaconed back an epoch at least as high as the doc we handed
	/// it. It read it, verified it, and is fenced by it.
	Epoch { addr: String, epoch: u64 },
	/// The frame went out and the peer never said where it landed.
	Sent { addr: String, peer: String },
}

impl std::fmt::Display for Took {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		match self {
			Self::Epoch { addr, epoch } => write!(f, "{addr} \u{2014} epoch {epoch}"),
			Self::Sent { addr, peer } => {
				write!(f, "{addr} \u{2014} sent to {peer}, no epoch confirmed yet")
			},
		}
	}
}

/// Hands the doc to one named peer, over whichever of its addresses answers.
pub async fn deliver_to(
	name: &str,
	doc: &Doc,
	signed: &SignedDoc,
	key: &WireKey,
) -> Result<Took, String> {
	let Some(entry) = doc.node(name) else {
		return Err(format!("'{name}' is not a box in this record"));
	};
	if entry.at.is_empty() {
		return Err(
			"no address in the record \u{2014} it takes the record when it dials us".into(),
		);
	}
	let mut result = Err("no address answered".to_string());
	for addr in &entry.at {
		match push_to(name, addr, doc, signed, key).await {
			Ok(v) => return Ok(v),
			// Prefixed with the address **as the doc spells it**, not as the
			// resolver saw it: the thing a human is about to go and fix is
			// the line in the doc.
			Err(err) => result = Err(format!("{addr} \u{2014} {err}")),
		}
	}
	result
}

/// **The fence, as a yes or a no.** [`deliver_to`] with the one outcome a
/// checkout is allowed to count: the old owner said, in its own beacon, that
/// it is on the new epoch.
///
/// Everything else — no address, nobody answered, the frame went out into
/// silence — is an `Err` carrying the sentence the refusal prints. A flip
/// the old owner never read is two pens on one page, and the difference
/// between that and a working federation is exactly this return type.
pub async fn fence_owner(
	name: &str,
	doc: &Doc,
	signed: &SignedDoc,
	key: &WireKey,
) -> Result<String, String> {
	match deliver_to(name, doc, signed, key).await? {
		Took::Epoch { addr, epoch } => Ok(format!("{addr} \u{2014} confirmed epoch {epoch}")),
		Took::Sent { addr, peer } => Err(format!(
			"{addr} \u{2014} the doc went out to {peer} and it never beaconed the new \
			 epoch back, so there is no evidence it read it"
		)),
	}
}

/// **Is this peer answering right now?** A handshake and nothing else — no
/// doc, no epoch, nothing signed.
///
/// What `--dry-run` asks, because a dry run has no signed doc to deliver and
/// must not mint one to find out whether it could. A successful handshake
/// proves the peer is up, enrolled, and holding a key the doc names, which
/// is every part of deliverability except the delivery itself.
pub async fn reachable(name: &str, doc: &Doc, key: &WireKey) -> Result<String, String> {
	let Some(entry) = doc.node(name) else {
		return Err(format!("'{name}' is not a box in this record"));
	};
	if entry.at.is_empty() {
		return Err(
			"no address in the record \u{2014} it takes the record when it dials us".into(),
		);
	}
	let mut result = Err("no address answered".to_string());
	for addr in &entry.at {
		match probe(addr, doc, key).await {
			Ok(v) => return Ok(v),
			Err(err) => result = Err(format!("{addr} \u{2014} {err}")),
		}
	}
	result
}

async fn probe(addr: &str, doc: &Doc, key: &WireKey) -> Result<String, String> {
	let mut link = dial(addr).await?;
	let peer = handshake(&mut link, key, doc)
		.await
		.map_err(|err| err.to_string())?;
	Ok(format!(
		"{addr} \u{2014} {} answered and proved its node key",
		peer.name
	))
}

async fn push_to(
	name: &str,
	addr: &str,
	doc: &Doc,
	signed: &SignedDoc,
	key: &WireKey,
) -> Result<Took, String> {
	let mut link = dial(addr).await?;
	let peer = handshake(&mut link, key, doc)
		.await
		.map_err(|err| err.to_string())?;
	if peer.name != name {
		// The address the doc lists for `name` answered with another node's
		// key — enrolled, verifying, and not the one whose confirmation this
		// is. Counting it would fence nobody: the old owner never saw the
		// doc, and that is the two-pen outcome `Took` exists to prevent. The
		// persistent dialer refuses the same answer the same way.
		return Err(format!(
			"{} answered, not {name} \u{2014} check the doc's addrs",
			peer.name
		));
	}
	let text = Wire::Doc(signed.clone())
		.encode()
		.map_err(|err| err.to_string())?;
	if !link.send(text).await {
		return Err("the peer hung up before taking it".into());
	}
	// Its next beacon carries the epoch it ended up on, which is the only
	// confirmation worth printing: "sent" is not "took it". A peer that
	// accepted answers one immediately ([`inbound`]), so this deadline is
	// for the peer that didn't.
	let deadline = time::Instant::now() + Duration::from_secs(HANDSHAKE_SECS);
	while let Ok(Some(text)) = time::timeout_at(deadline, link.recv()).await {
		if let Ok(Wire::Beacon(beacon)) = Wire::decode(&text) {
			// In its own name, on its own link: a beacon counts under the name
			// the handshake proved, here as in `Node::heard`.
			if beacon.node == name && beacon.epoch >= doc.epoch {
				return Ok(Took::Epoch {
					addr: addr.to_owned(),
					epoch: beacon.epoch,
				});
			}
		}
	}
	Ok(Took::Sent {
		addr: addr.to_owned(),
		peer: peer.name,
	})
}
