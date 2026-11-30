use std::{
	collections::HashSet,
	net::SocketAddr,
	sync::{
		Arc, OnceLock, RwLock,
		atomic::{AtomicUsize, Ordering},
	},
	time::Duration,
};

use axum::{
	extract::ws::{Message, WebSocket, WebSocketUpgrade},
	response::Response,
};
/// The wire types live in `client::proto` (pure serde + brotli, so the
/// app core can share them); this module keeps the axum loop and adapts
/// the codec. Every `common::socket::SocketMessage` path still compiles.
pub use client::proto::{MessageType, SEALED, Sealed, SocketMessage, mint_op};
use futures::{Sink, SinkExt, Stream, StreamExt};
use log::{error, info};
use serde::Serialize;
use tokio::{
	sync::{broadcast, watch},
	time,
};

/// …and a service's *surface* is a table beside them ([`crate::resource`]):
/// the names this loop's `handler` dispatches on, declared once and shared
/// with the browser — a `socket.rs` wanting one imports it from
/// [`crate::resource`] directly.
use crate::{conf::Conf, utils::LockRecover};

pub type ResourceSender = broadcast::Sender<ResourceMessage>;

/// How often a live connection is pinged — and, with it, how often its
/// credential is re-checked ([`SocketOpts::valid`]): the floor under
/// revocation wherever [`ResourceMessage::close_for_users`] can't reach.
pub const PING_EVERY: Duration = Duration::from_secs(20);

/// The resource a node broadcasts under when a record it just
/// accepted moved a dataset's pen on or off this box.
///
/// Suffixed with the dataset (`fed/owner/lusab/chunk`) so a client can see
/// *what* moved, and so two datasets changing hands in one epoch are two
/// broadcasts rather than one ambiguous nudge.
pub const PEN_MOVED: &str = "fed/owner";

#[derive(Clone, Debug)]
pub struct ResourceMessage {
	pub id: usize,
	pub users: Option<HashSet<String>>,
	/// **Who wrote the change this ping is about**, when the emitter knows.
	///
	/// A name in the client's own composition currency: a person's username,
	/// or the box's assistant name (`conversation::view::speaker_name` — the
	/// `name` the notification sentence reads off `last`,
	/// `app/src-tauri/src/notify.rs::chat_item`). `None` when nobody in
	/// particular wrote it: a cache nudge, a peer's delivered ping.
	///
	/// `common::push::news` wakes everyone the ping names **but this one**, so
	/// a room's own write never rings the writer's device — and, because
	/// nothing is resolved, arms no wake at all, which is what keeps the
	/// answer's own wake from being held behind it.
	pub author: Option<String>,
	/// **Who the change is *not* news for, beside the author.**
	///
	/// A room's ping has two audiences, and [`Self::users`] is the wider one:
	/// every live socket the change must reach, because a view that never
	/// fetches never settles (`docs/tavla.md` §2). This is the smaller one the
	/// wake serves — the members `conversation::view::due` leaves out, whose
	/// own mark already covers the newest word. Their devices still hear the
	/// ping, but `common::push::news` removes them before the wake resolves,
	/// so a buzz is never for words already read (§5/§6).
	///
	/// Empty for every producer but a room's own ping: a message with no
	/// `caught_up` wakes everyone it names but the author, exactly as before.
	pub caught_up: HashSet<String>,
	/// **Does this ping arm a wake?**
	///
	/// A message with `wake: false` is for **live sockets only**: the members it
	/// names still refetch and settle, but `common::push::news` resolves to
	/// nobody, so no endpoint is armed. It is what a **turn in flight** says — an
	/// intermediate landing (a tool call, a step's thinking, a partial burst) is
	/// worth a refetch, never a buzz, and the answer's own wake is the ping that
	/// follows the turn's end (`conversation::save_conversation_quiet`,
	/// `proxy::TurnState::save_step`; the owner's report: the notification arrived
	/// while Lyra was still calling tools). `true` for every other producer: a
	/// write a person made is news the moment it lands.
	pub wake: bool,
	/// If this is Some, sockets that have contained users will close.
	pub close_for_users: Option<HashSet<String>>,
	/// Close every session on this channel, whoever is holding it.
	///
	/// [`ResourceMessage::close_for_users`] needs names, and the one caller
	/// that has to drop sessions has none: when a node accepts a doc that
	/// takes a dataset's pen away, *every* socket that service is holding is
	/// talking to the wrong owner, and the doc says nothing about who those
	/// people are. Guessing a user set there would close some of the sockets
	/// that must reconnect and leave the rest writing at a fenced node.
	///
	/// Deliberately **not** a field on [`crate::wire::Ping`]: every node
	/// works the same ownership diff out of the same doc for itself, so a
	/// close that crossed the wire would drop the sessions of the node the
	/// clients are about to land on.
	pub close_all: bool,
	/// Wires this message has crossed: `0` for one born here, `1` for one a
	/// peer's [`crate::wire::Ping`] was delivered as. A message that has
	/// crossed once never goes back out — [`crate::wire::WireHandle::
	/// broadcast_ping_from`] refuses it whichever handle is asked, which is
	/// the belt under the delivered-id braces that live on one handle.
	pub hops: u8,

	pub message: SocketMessage,
}
impl Default for ResourceMessage {
	fn default() -> Self {
		Self {
			id: resource_id_next(),
			users: Default::default(),
			author: Default::default(),
			caught_up: Default::default(),
			wake: true,
			message: Default::default(),
			close_for_users: Default::default(),
			close_all: false,
			hops: 0,
		}
	}
}
/**
 * (Message)
 */
impl From<SocketMessage> for ResourceMessage {
	fn from(message: SocketMessage) -> Self {
		Self {
			message,
			..Default::default()
		}
	}
}
/**
 * (Message, Users)
 */
impl From<(SocketMessage, HashSet<String>)> for ResourceMessage {
	fn from((message, users): (SocketMessage, HashSet<String>)) -> Self {
		Self {
			message,
			users: Some(users),
			..Default::default()
		}
	}
}

/**
 * Resource
 */
impl From<&str> for ResourceMessage {
	fn from(value: &str) -> Self {
		Self {
			message: SocketMessage {
				resource: value.into(),
				..Default::default()
			},
			..Default::default()
		}
	}
}

/**
 * (Resource, Users)
 */
impl From<(&str, HashSet<String>)> for ResourceMessage {
	fn from((resource, users): (&str, HashSet<String>)) -> Self {
		Self {
			message: SocketMessage {
				resource: resource.into(),
				..Default::default()
			},
			users: Some(users),
			..Default::default()
		}
	}
}
/**
 * (Resource, Users, Value)
 */
impl<T: Serialize> From<(&str, HashSet<String>, &T)> for ResourceMessage {
	fn from((resource, users, value): (&str, HashSet<String>, &T)) -> Self {
		Self {
			message: SocketMessage::from((resource, value)),
			users: Some(users),
			..Default::default()
		}
	}
}

impl ResourceMessage {
	/// **A notice that carries the value it is about** (`docs/vidni.md` §7.1):
	/// the row a subscriber's store should hold, on a message with no id and no
	/// type — which is what makes it a notice and not a reply.
	///
	/// A spelling like `ResourceMessage::from((resource, &value))` would read
	/// better and cannot exist: a free `From<(&str, &T)>` collides with
	/// `From<(&str, HashSet<String>)>` above, so every `("x", y.into()).into()`
	/// in the tree loses its answer — six `E0282`s in
	/// `slepau/kurji/src/views.rs` were the price of trying it (2026-12-06), and
	/// no `cargo test` sees that class because the test configuration compiles
	/// the failing item.
	pub fn carrying(mut self, value: &impl Serialize) -> Self {
		self.message.value = serde_json::to_string(value).ok();
		self
	}
}

static RESOURCE_ID: AtomicUsize = AtomicUsize::new(0);
fn resource_id_next() -> usize { RESOURCE_ID.fetch_add(1, Ordering::Relaxed) }

/// A sealed-sequence receiver that never fires, for a service with no
/// pool. The sender is kept alive on purpose: a *dropped* one makes
/// `changed()` return immediately, forever, which is a spin loop.
fn never_sealed() -> watch::Receiver<Option<Sealed>> {
	static NEVER: OnceLock<watch::Sender<Option<Sealed>>> = OnceLock::new();
	NEVER.get_or_init(|| watch::channel(None).0).subscribe()
}

/// Options for [`handle_socket`]
#[derive(Default)]
pub struct SocketOpts {
	/// **What this box *speaks***: brotli-compressed binary replies (chunk's wire
	/// format) when set, plain-text replies when not. Broadcasts stay plain text
	/// either way. **Reading is wider than speaking**: every build accepts a
	/// text request, and a debug build accepts a binary one too
	/// (`run_socket`'s `decode` is asked with `brotli || cfg!(debug_assertions)`)
	/// — a client that speaks brotli may be pointed at a dev box, and a dev box
	/// must not drop its frames just because it answers in text.
	pub brotli: bool,
	/// Whose durability this connection reports. `None` sends no [`SEALED`]
	/// broadcasts at all — which is what a service with no pool should do,
	/// rather than repeating a neighbor's sequence.
	pub conf: Option<&'static Conf>,
	/// **Is this connection's credential still good?** Checked on every ping
	/// tick ([`PING_EVERY`]), on every message the client sends, and whenever
	/// a lag on the fanout may have hidden a close; `false` closes the socket.
	/// The loop asks one more question at the same three points, off `conf`
	/// rather than off this: whether the pen of this service's dataset moved
	/// since the socket opened ([`PenWatch`]) — the doc's `close_all` can be
	/// lagged past exactly as a revocation's `close_for_users` can.
	///
	/// A websocket is authenticated once, at upgrade, and never again — so a
	/// revocation that only lands at the next HTTP request never reaches the
	/// device that is holding a stream open. [`ResourceMessage::
	/// close_for_users`] is the instant answer, and it only works where the
	/// revoking process can reach this one's fanout (see
	/// [`crate::node::close_sessions`]). This is the floor underneath it: it
	/// costs one throttled `stat` per twenty seconds and it holds in *every*
	/// deployment, including separate processes behind nginx — and on every
	/// socket, busy or idle, which is what the pinned interval in the loop
	/// is for.
	///
	/// `None` never closes anything, which is right for a socket whose
	/// service does not authenticate.
	pub valid: Option<Box<dyn Fn() -> bool + Send + Sync>>,
}

impl SocketOpts {
	/// **The options every authenticated slepau socket mounts**: the
	/// service's own `conf` for the sealed-sequence broadcasts (or `None`
	/// for one with no pool, like tavla), and the credential re-checked on
	/// every ping tick.
	///
	/// The check itself is the caller's — `auth::revoke::still_valid` —
	/// because `common` sits *below* `auth` (audit §12); what is shared
	/// here is the shape, so a new service cannot mount a socket that
	/// broadcasts a neighbor's sequence or never checks a revocation.
	pub fn authenticated(
		conf: Option<&'static Conf>,
		still_valid: Box<dyn Fn() -> bool + Send + Sync>,
	) -> Self {
		Self {
			conf,
			valid: Some(still_valid),
			..Default::default()
		}
	}
}

/// **Has the pen of this connection's dataset moved since it opened?**
///
/// A doc that moves a pen puts [`ResourceMessage::close_all`] on the
/// owning service's fanout, and a socket that fell behind the ring gets
/// `Lagged` instead of it — the hole SOCK-1 closed for `close_for_users`
/// by asking the credential directly. Nothing in a credential knows about
/// the doc, so this is the question the lagged re-check and the ping tick
/// ask beside it: the owner of this service's dataset *now*, against the
/// one at open, this box on either side of the change — `pens_moved`'s
/// rule, for one dataset (FED-4c).
pub(crate) struct PenWatch(Box<dyn Fn() -> bool + Send + Sync>);

impl PenWatch {
	/// Watches `conf`'s dataset against the doc in force. Never moves on a
	/// box with no plane, no doc yet, or no name in the one it has: a
	/// federation of zero has no pens, and a socket that predates the first
	/// doc has nothing to be compared against — the node's own session
	/// close makes the same call for the first doc.
	pub(crate) fn of(conf: Option<&'static Conf>) -> Self {
		let Some(conf) = conf else {
			return Self::never();
		};
		let Some(plane) = crate::node::Plane::current() else {
			return Self::never();
		};
		let Some(me) = plane.fed().and_then(|fed| fed.me()) else {
			return Self::never();
		};
		if plane.doc().is_none() {
			return Self::never();
		}
		let dataset = conf.pool_dataset;
		let owner = move || {
			plane
				.doc()
				.and_then(|doc| doc.owner_of(dataset).map(str::to_owned))
		};
		let at_open = owner();
		Self(Box::new(move || {
			let now = owner();
			now != at_open
				&& (at_open.as_deref() == Some(me.as_str())
					|| now.as_deref() == Some(me.as_str()))
		}))
	}

	pub(crate) fn never() -> Self { Self(Box::new(|| false)) }

	#[cfg(test)]
	fn from_fn(moved: impl Fn() -> bool + Send + Sync + 'static) -> Self {
		Self(Box::new(moved))
	}

	fn moved(&self) -> bool { (self.0)() }
}

/// Per-connection context handed to the resource handler
///
/// **A clone is the same connection, not a second one**: both handles share the
/// set of ids this connection claimed, so a notice the box holds for a window
/// can keep its writer's handle and still claim the echo that one connection
/// must skip (`slepau/chunk/src/socket.rs::Notices`). A second connection is
/// [`SocketCtx::new`] with the same sender.
#[derive(Clone)]
pub struct SocketCtx {
	pub tx_resource: ResourceSender,
	/// Broadcast ids this connection sent itself, whose **value-carrying** echoes
	/// get skipped (a bare ping is delivered: it carries nothing to already hold)
	own_ids: Arc<RwLock<HashSet<usize>>>,
}
impl SocketCtx {
	pub fn new(tx_resource: ResourceSender) -> Self {
		Self {
			tx_resource,
			own_ids: Default::default(),
		}
	}
	/// Broadcast a message, skipping its echo when it comes back around
	pub fn notify(&self, m: ResourceMessage) {
		self.own_ids.wlock().insert(m.id);
		self.broadcast(m);
	}
	/// **Broadcast without claiming the echo.**
	///
	/// [`Self::notify`] is the answer's shadow: a value-carrying notice this socket
	/// sent itself is skipped when it comes back around ([`handle_resource`]),
	/// because the socket's reply already carried that value. That is right for a
	/// **reply** — one row, handed to its writer as the answer — and wrong for a
	/// **list**: a hand that pauses a screen draws the picker's list, and its own
	/// press is exactly when that list must move; skipping it would leave the
	/// panel showing `playing` until some other press or a 15 s beat
	/// (`slepau/chunk/src/socket.rs`, the roster's notice). So a notice whose
	/// value is not a copy of the writer's reply goes out through here: delivered
	/// to everyone, its author included. The skip law itself is untouched.
	pub fn broadcast(&self, m: ResourceMessage) { self.tx_resource.send(m).ok(); }
}

fn decode(m: Message, brotli: bool) -> Option<SocketMessage> {
	match m {
		Message::Text(t) => client::proto::from_text(&t),
		Message::Binary(b) if brotli => client::proto::from_brotli(&b),
		_ => None,
	}
}

/// Echoes the request's resource/id, reconciling the Ok type with id presence
fn reply(resource: &str, id: Option<usize>, mut v: SocketMessage) -> SocketMessage {
	v.resource = resource.to_owned();
	v.id = id;
	match v.id {
		Some(_) => {
			if v._type.is_none() {
				v._type = Some(MessageType::Ok)
			}
		},
		None => {
			if v._type == Some(MessageType::Ok) {
				v._type = None;
			};
		},
	}
	v
}

fn encode(v: &SocketMessage, brotli: bool) -> Message {
	if brotli {
		Message::Binary(client::proto::to_brotli(v).into())
	} else {
		Message::Text(client::proto::to_text(v).into())
	}
}

/// Filters a broadcast for this connection's user:
/// Ok(Some) gets delivered, Ok(None) gets skipped, Err closes the connection.
/// `close_for_users` wins over everything, including echo skipping.
///
/// Public so a service's own cells can put a notice through the loop's law
/// rather than a second copy of it (`slepau/chunk/src/socket.rs`'s roster cell:
/// a value-carrying notice reaches its author only when it went out through
/// [`SocketCtx::broadcast`]).
pub fn handle_resource(
	user: &str,
	ctx: &SocketCtx,
	message: ResourceMessage,
) -> Result<Option<String>, ()> {
	if message.close_all {
		return Err(());
	}
	if let Some(users) = &message.close_for_users
		&& users.contains(user)
	{
		return Err(());
	}
	// Skip the echo of a **value-carrying** message this socket sent itself — it
	// already holds that value (`chunks/<id>/value/diff` carries the diff the
	// writer just applied, and a `stage/{device}` notice carries the row its reply
	// already carried, `slepau/chunk/src/socket.rs`). **A bare ping is never
	// skipped**: it carries nothing, and it is the only push a client gets —
	// skipping it left the writer waiting for something else to move the row (a
	// screen's `stage` row up to `STAGE_BEAT_MS` later, the owner's *"out of sync
	// for a whole 15 seconds"*). Fewer pings are bare now that a notice can carry
	// its row, but the ones left are still never skipped; a writer hears such a
	// ping and re-reads its own state at once, and a read notifies nothing, so the
	// rule cannot feed a loop.
	//
	// The id is consumed whether it is skipped or not, so a redelivered message
	// is not skipped twice.
	let own = ctx.own_ids.wlock().remove(&message.id);
	if own && message.message.value.is_some() {
		return Ok(None);
	}
	// Only continue if the connected user is part of the list of users in the message
	if let Some(users) = &message.users
		&& !users.contains(user)
	{
		return Ok(None);
	}
	Ok(Some(serde_json::to_string(&message.message).unwrap()))
}

/**
 * The shared websocket loop: decoding, reply bookkeeping, broadcast
 * filtering, ping and shutdown handling. Services only supply the
 * resource dispatch via `handler`.
 *
 * The handler answers `Ok(Some(reply))` to reply, `Ok(None)` to stay
 * silent, or `Err(reason)` to log it and reply `Err(reason)`.
 *
 * One resource is handled here rather than by a service: [`SEALED`].
 * It is a fact about the node, not about anything a service owns, and
 * every connection needs it — the client's journal retires its
 * awaiting-durable tail off these broadcasts. Services still answer a
 * *request* for it from their dispatch, so it's pollable on connect too.
 */
pub async fn handle_socket<F>(
	socket: WebSocket,
	user: String,
	address: SocketAddr,
	tx_resource: ResourceSender,
	rx_shutdown: watch::Receiver<()>,
	opts: SocketOpts,
	handler: F,
) where
	F: Fn(SocketMessage, &SocketCtx) -> Result<Option<SocketMessage>, String>,
{
	let (tx_socket, rx_socket) = socket.split();
	let pen = PenWatch::of(opts.conf);
	run_socket(
		tx_socket,
		rx_socket,
		user,
		address,
		tx_resource,
		rx_shutdown,
		opts,
		pen,
		handler,
	)
	.await
}

/// [`handle_socket`]'s loop over any sink and stream of frames — the
/// websocket's two halves in every service, a pair of channels under a
/// paused clock in the tests below, where a real socket would make "does
/// the credential get re-checked on a busy connection" a twenty-second
/// wait with a real clock in it.
// The socket's whole wiring, handed over once at boot — one argument per
// end and knob the loop needs, and no caller has two of them.
#[allow(
	clippy::too_many_arguments,
	reason = "the socket's whole wiring, handed over once at boot"
)]
async fn run_socket<Tx, Rx, F>(
	mut tx_socket: Tx,
	mut rx_socket: Rx,
	user: String,
	address: SocketAddr,
	tx_resource: ResourceSender,
	mut rx_shutdown: watch::Receiver<()>,
	opts: SocketOpts,
	pen: PenWatch,
	handler: F,
) where
	Tx: Sink<Message> + Unpin,
	Tx::Error: std::fmt::Debug,
	Rx: Stream<Item = Result<Message, axum::Error>> + Unpin,
	F: Fn(SocketMessage, &SocketCtx) -> Result<Option<SocketMessage>, String>,
{
	let user = user.as_str();
	// Create a new receiver for our Broadcast
	let mut rx_resource = tx_resource.subscribe();
	let mut rx_sealed = match opts.conf {
		Some(conf) => conf.sealed_watch(),
		None => never_sealed(),
	};
	let ctx = SocketCtx::new(tx_resource);

	// Pinned out here, so nothing the loop does can restart it. `select!`
	// drops every losing future each turn, and a `sleep` made fresh per turn
	// only fires after twenty *silent* seconds — a socket on a chatty box
	// went the whole TTL without its credential being asked once. The
	// interval keeps its deadline across turns; `Delay` because a tick
	// missed while a send blocked is one check owed, not three.
	let mut tick = time::interval_at(time::Instant::now() + PING_EVERY, PING_EVERY);
	tick.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
	// Cheap wherever it's asked: the credential stats the watermark file at
	// most once a second, the pen is a map lookup on the doc in force.
	// `Some` is the one-line reason this socket is done.
	let stale = || {
		if opts.valid.as_ref().is_some_and(|valid| !valid()) {
			Some("credential no longer verifies")
		} else if pen.moved() {
			Some("dataset's pen moved, so this is the wrong box to be talking to")
		} else {
			None
		}
	};

	loop {
		tokio::select! {
			// Handles Websocket incoming
			m = rx_socket.next() => {
				match m {
					Some(Ok(m)) => {
						// The credential before the words: the ping tick below catches
						// an idle socket, this catches a live one mid-write — a message
						// from a session the watermark has revoked must never reach the
						// handler.
						if let Some(why) = stale() {
							info!("{user}'s {why}; closing {address}");
							tx_socket.close().await.ok();
							break;
						}
						// **A debug build reads both shapes and speaks text**: a box's
						// `brotli` option decides its reply (`encode`), never what it can
						// hear — the talebox client core sends brotli when its config says
						// so, and `cargo test` must still meet it.
						if let Some(req) = decode(m, opts.brotli || cfg!(debug_assertions)) {
							let req_resource = req.resource.clone();
							let req_id = req.id;
							let out = match handler(req, &ctx) {
								Ok(Some(v)) => Some(reply(&req_resource, req_id, v)),
								Ok(None) => None,
								Err(err) => {
									error!("{err}");
									Some(reply(&req_resource, req_id, (MessageType::Error, &err).into()))
								},
							};
							if let Some(v) = out
								&& tx_socket.send(encode(&v, opts.brotli)).await.is_err() {
									info!("Failed sending to {address}, client disconnected");
									break;
								};
						}
					},
					Some(Err(err)) => {
						info!("Received {err:?} from {address}, client disconnected");
						break;
					},
					None => {
						info!("Received None from {address}, client disconnected");
						break;
					},
				}
			}
			// Handles resource incoming
			m = rx_resource.recv() => {
				match m {
					Ok(m) => {
						match handle_resource(user, &ctx, m) {
							Ok(Some(m)) => {
								if tx_socket.feed(Message::Text(m.into())).await.is_err() {
									info!("Failed sending to {address}, client disconnected");
									break;
								}
								if let Err(err) = tx_socket.flush().await {
									info!("Got {err:?} while sending to {address}, assuming client disconnected");
									break;
								};
							},
							Ok(None) => {},
							Err(()) => break,
						}
					},
					// Receiver fell behind the broadcast channel; skip the missed
					// messages, closing the connection here is too drastic.
					Err(broadcast::error::RecvError::Lagged(n)) => {
						error!("Socket {address} lagged behind by {n} resource messages, skipping them.");
						// Unless one of them was this socket's own `close_for_users`,
						// or a pen move's `close_all`: each is one message among the
						// diffs, and the ring holds 128. What was skipped can't be
						// known; the credential and the doc can be asked.
						if let Some(why) = stale() {
							info!("{user}'s {why}; closing {address}");
							tx_socket.close().await.ok();
							break;
						}
						continue;
					},
					Err(err) => {
						error!("Received Err resource {err:?} on {address}, closing connection.");
						match tx_socket.close().await {
							Ok(()) => info!("Socket {address} closed successfully!"),
							Err(err) => error!("Got {err:?} on {address} while closing"),
						}
						break;
					},
				}
			}
			// The node sealed: tell everyone, so a journal can retire the
			// entries that sequence covers. Plain text, like every broadcast.
			_ = rx_sealed.changed() => {
				let sealed = { *rx_sealed.borrow_and_update() };
				let Some(sealed) = sealed else { continue };
				let m = client::proto::to_text(&SocketMessage::from((SEALED, &sealed)));
				if tx_socket.send(Message::Text(m.into())).await.is_err() {
					info!("Failed sending to {address}, client disconnected");
					break;
				};
				continue;
			}
			_ = rx_shutdown.changed() => {
				break;
			}
			// Send a ping message
			_ = tick.tick() => {
				// The credential first: a socket we are about to ping is a socket
				// we are about to keep, and a revoked one must not be kept — nor
				// one held against a pen that left.
				if let Some(why) = stale() {
					info!("{user}'s {why}; closing {address}");
					tx_socket.close().await.ok();
					break;
				}
				if tx_socket.send(Message::Ping(vec![50u8].into())).await.is_err() {
					info!("Failed pinging {address}, client disconnected");
					break;
				};
				continue;
			}
		}
	}

	info!("Closed socket with {user} on {address}");
}

/// The shared upgrade wrapper around [`handle_socket`]: logs the
/// connection and returns the upgrade response. Services only supply
/// their extracted state, [`SocketOpts`] and resource dispatch.
pub fn upgrade_socket<F>(
	ws: WebSocketUpgrade,
	user: String,
	address: SocketAddr,
	tx_resource: ResourceSender,
	rx_shutdown: watch::Receiver<()>,
	opts: SocketOpts,
	handler: F,
) -> Response
where
	F: Fn(SocketMessage, &SocketCtx) -> Result<Option<SocketMessage>, String>
		+ Send
		+ 'static,
{
	info!("Opening Websocket with {} on {}.", user, address);
	ws.on_upgrade(move |socket| {
		handle_socket(
			socket,
			user,
			address,
			tx_resource,
			rx_shutdown,
			opts,
			handler,
		)
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	fn test_ctx() -> SocketCtx { SocketCtx::new(broadcast::channel(1).0) }

	fn users(list: &[&str]) -> HashSet<String> {
		list.iter().map(|v| v.to_string()).collect()
	}

	// The wire format itself is pinned by `client::proto`'s tests, which
	// travel with the types.

	// reply()

	#[test]
	fn reply_with_id_gets_ok_type() {
		let r = reply("chunks", Some(1), SocketMessage::default());
		assert_eq!(r.id, Some(1));
		assert_eq!(r._type, Some(MessageType::Ok));
		assert_eq!(r.resource, "chunks");
	}

	#[test]
	fn reply_with_id_keeps_error_type() {
		let r = reply("chunks", Some(1), (MessageType::Error, &"bad").into());
		assert_eq!(r._type, Some(MessageType::Error));
		assert_eq!(r.value.as_deref(), Some("\"bad\""));
	}

	#[test]
	fn reply_without_id_strips_ok_type() {
		// Fire-and-forget replies must not look like request confirmations
		let r = reply("chunks", None, MessageType::Ok.into());
		assert_eq!(r.id, None);
		assert_eq!(r._type, None);
	}

	#[test]
	fn reply_without_id_keeps_error_type() {
		let r = reply("chunks", None, (MessageType::Error, &"bad").into());
		assert_eq!(r._type, Some(MessageType::Error));
	}

	// encode()/decode()

	#[test]
	fn text_roundtrip() {
		let m = SocketMessage::from(("chunks", &serde_json::json!({"a": 1})));
		let msg = encode(&m, false);
		assert!(matches!(msg, Message::Text(_)));
		assert_eq!(decode(msg, false), Some(m));
	}

	#[test]
	fn brotli_roundtrip() {
		let m = SocketMessage::from(("chunks/abc/value", &"hello world".to_string()));
		let msg = encode(&m, true);
		assert!(matches!(msg, Message::Binary(_)));
		assert_eq!(decode(msg, true), Some(m));
	}

	#[test]
	fn binary_rejected_without_brotli() {
		let m = SocketMessage {
			resource: "chunks".into(),
			..Default::default()
		};
		let msg = encode(&m, true);
		assert_eq!(decode(msg, false), None);
	}

	#[test]
	fn invalid_json_rejected() {
		assert_eq!(decode(Message::Text("not json".into()), false), None);
		assert_eq!(
			decode(Message::Text("{}".into()), false),
			Some(Default::default())
		);
	}

	// handle_resource()

	#[test]
	fn close_for_users_closes_listed_user() {
		let m = ResourceMessage {
			close_for_users: Some(users(&["anna"])),
			..ResourceMessage::from("chunks")
		};
		assert_eq!(handle_resource("anna", &test_ctx(), m), Err(()));
	}

	#[test]
	fn close_for_users_ignores_unlisted_user() {
		let m = ResourceMessage {
			close_for_users: Some(users(&["bob"])),
			..ResourceMessage::from("chunks")
		};
		assert!(matches!(
			handle_resource("anna", &test_ctx(), m),
			Ok(Some(_))
		));
	}

	#[test]
	fn close_all_closes_whoever_is_holding_it() {
		// Doc receipt has no user set to name: the pen moved, so every
		// session on this service's channel is talking to the wrong owner.
		let m = ResourceMessage {
			close_all: true,
			..ResourceMessage::from("fed/owner/lusab/chunk")
		};
		assert_eq!(handle_resource("anna", &test_ctx(), m.clone()), Err(()));
		assert_eq!(handle_resource("bob", &test_ctx(), m), Err(()));
	}

	#[test]
	fn close_all_beats_own_echo() {
		let ctx = test_ctx();
		let m = ResourceMessage {
			close_all: true,
			..ResourceMessage::from("fed/owner/lusab/chunk")
		};
		ctx.own_ids.wlock().insert(m.id);
		assert_eq!(handle_resource("anna", &ctx, m), Err(()));
	}

	#[test]
	fn close_beats_own_echo() {
		let ctx = test_ctx();
		let m = ResourceMessage {
			close_for_users: Some(users(&["anna"])),
			..ResourceMessage::from("chunks")
		};
		ctx.own_ids.wlock().insert(m.id);
		assert_eq!(handle_resource("anna", &ctx, m), Err(()));
	}

	#[test]
	fn own_value_echo_is_skipped_once() {
		let ctx = test_ctx();
		// a value the writer already holds (a diff's echo) is not sent back to it
		let m = ResourceMessage::from((
			"chunks/1/value/diff",
			users(&["anna"]),
			&serde_json::json!([1, 2]),
		));
		ctx.own_ids.wlock().insert(m.id);
		assert_eq!(handle_resource("anna", &ctx, m.clone()), Ok(None));
		// The id is consumed: the same message again is delivered normally
		assert!(matches!(handle_resource("anna", &ctx, m), Ok(Some(_))));
	}

	/// **A writer hears its own ping, and never its own value** (`docs/vidni.md`
	/// §7.1): a ping is a bare frame — no value at all — and it is the only push a
	/// client gets. Skipping it left a hand that pressed a screen it is not
	/// attached to waiting for the screen's next beat (15 s), the owner's *"out of
	/// sync for a whole 15 seconds… unacceptable"*. A ping carries no value, and the
	/// client answers it with a *read*, which notifies nothing — so the delivery
	/// cannot feed a write loop.
	#[test]
	fn a_sockets_own_ping_is_delivered_and_its_own_value_is_not() {
		let ctx = test_ctx();
		// the ping: delivered, with its resource intact
		let ping = ResourceMessage::from("stage/nunup_batum");
		ctx.own_ids.wlock().insert(ping.id);
		let Ok(Some(text)) = handle_resource("anna", &ctx, ping) else {
			panic!("a socket must hear the ping it sent itself")
		};
		let parsed: SocketMessage = serde_json::from_str(&text).unwrap();
		assert_eq!(parsed.resource, "stage/nunup_batum");
		assert!(parsed.value.is_none(), "a ping carries no value");

		// the value: still skipped, because the writer already holds it
		let diff = ResourceMessage::from((
			"chunks/1/value/diff",
			users(&["anna"]),
			&serde_json::json!({"a": 1}),
		));
		ctx.own_ids.wlock().insert(diff.id);
		assert_eq!(handle_resource("anna", &ctx, diff), Ok(None));

		// a ping the socket did *not* send is delivered too, and its own id is not
		// what made the difference
		assert!(matches!(
			handle_resource("anna", &test_ctx(), ResourceMessage::from("stage/x")),
			Ok(Some(_))
		));
	}

	/// **A broadcast value reaches its author; a notified value does not**
	/// (`docs/vidni.md` §7.1): a reply carries one row, and its writer already
	/// holds it — but a picker draws a list, and a hand's own press is exactly
	/// when that list must move. Two shapes, two methods, one skip law.
	#[test]
	fn a_broadcast_value_reaches_its_author_while_a_notified_value_does_not() {
		let ctx = test_ctx();
		// the roster: sent with no claim on its id, so the same socket hears it
		let roster = ResourceMessage::from("stage")
			.carrying(&serde_json::json!([{"device": "nunup_batum", "age_ms": 0}]));
		ctx.broadcast(roster.clone());
		let Ok(Some(text)) = handle_resource("anna", &ctx, roster) else {
			panic!("a picker's list must reach the hand that pressed")
		};
		let parsed: SocketMessage = serde_json::from_str(&text).unwrap();
		assert_eq!(parsed.resource, "stage");
		assert!(parsed.value.is_some(), "the list rides the notice");

		// the row: its writer's reply already carried it, so the echo is skipped
		let row = ResourceMessage::from("stage/nunup_batum")
			.carrying(&serde_json::json!({"at": 1, "by": "hand", "age_ms": 0}));
		ctx.notify(row.clone());
		assert_eq!(handle_resource("anna", &ctx, row), Ok(None));
	}

	#[test]
	fn a_second_socket_of_the_same_user_hears_the_value() {
		// **The skip is per socket, not per user** (`docs/vidni.md` §7.1): the
		// writer's own socket holds the row from its reply, and every other socket
		// the same person is holding — a phone, a television — hears the notice.
		let (tx, _rx) = broadcast::channel(1);
		let writer = SocketCtx::new(tx.clone());
		let other = SocketCtx::new(tx);
		let m = ResourceMessage::from("stage/nunup_batum").carrying(
			&serde_json::json!({"at": 1, "by": "hand", "idle": "gear", "age_ms": 0}),
		);
		writer.own_ids.wlock().insert(m.id);
		assert_eq!(handle_resource("anna", &writer, m.clone()), Ok(None));
		assert!(
			matches!(handle_resource("anna", &other, m), Ok(Some(_))),
			"the same user's other socket still hears the row"
		);
	}

	#[test]
	fn scoped_users_filter() {
		let m = ResourceMessage::from(("chunks", users(&["bob"])));
		assert_eq!(handle_resource("anna", &test_ctx(), m.clone()), Ok(None));
		assert!(matches!(
			handle_resource("bob", &test_ctx(), m),
			Ok(Some(_))
		));
	}

	#[test]
	fn unscoped_broadcast_reaches_everyone() {
		assert!(matches!(
			handle_resource("anna", &test_ctx(), ResourceMessage::from("chunks")),
			Ok(Some(_))
		));
	}

	#[test]
	fn delivered_message_is_serialized() {
		let m =
			ResourceMessage::from(("chunks", users(&["anna"]), &serde_json::json!([1, 2])));
		let Ok(Some(text)) = handle_resource("anna", &test_ctx(), m) else {
			panic!("message should be delivered")
		};
		let parsed: SocketMessage = serde_json::from_str(&text).unwrap();
		assert_eq!(parsed.resource, "chunks");
		assert_eq!(parsed.value.as_deref(), Some("[1,2]"));
	}

	// run_socket(): the loop itself, over channels, under a paused clock.

	use std::sync::atomic::AtomicBool;

	use futures::channel::mpsc;
	use tokio::{task::JoinHandle, time::timeout};

	/// One live connection for `anna`, whose credential is `valid`, on a
	/// dataset whose pen has `moved` or not.
	struct Live {
		task: JoinHandle<()>,
		/// What the wire would carry to the client.
		wire: mpsc::UnboundedReceiver<Message>,
		tx_resource: ResourceSender,
		/// Dropping these ends the loop — kept so it doesn't.
		_client: mpsc::UnboundedSender<Result<Message, axum::Error>>,
		_shutdown: watch::Sender<()>,
	}

	fn live(valid: Arc<AtomicBool>, moved: Arc<AtomicBool>, ring: usize) -> Live {
		let (tx_resource, _) = broadcast::channel(ring);
		let (_shutdown, rx_shutdown) = watch::channel(());
		let (tx_wire, wire) = mpsc::unbounded();
		let (_client, rx_client) = mpsc::unbounded();
		let opts = SocketOpts {
			valid: Some(Box::new(move || valid.load(Ordering::SeqCst))),
			..Default::default()
		};
		let task = tokio::spawn(run_socket(
			tx_wire,
			rx_client,
			"anna".into(),
			"127.0.0.1:1".parse().unwrap(),
			tx_resource.clone(),
			rx_shutdown,
			opts,
			PenWatch::from_fn(move || moved.load(Ordering::SeqCst)),
			|_, _| Ok(None),
		));
		Live {
			task,
			wire,
			tx_resource,
			_client,
			_shutdown,
		}
	}

	/// **A revoked credential closes the socket within one interval, however
	/// busy the box is.**
	///
	/// The ping tick is the floor under revocation in every deployment where
	/// `close_for_users` can't reach this process (promise 17, SOCK-1). A
	/// timer made fresh on every turn of the loop only fires after twenty
	/// *silent* seconds — and a family editing a shared note is never silent
	/// for twenty seconds, so the phone that was revoked kept receiving.
	#[tokio::test(start_paused = true)]
	async fn a_chatty_socket_still_loses_its_revoked_credential_within_the_interval() {
		let valid = Arc::new(AtomicBool::new(true));
		let mut live = live(valid.clone(), Arc::new(AtomicBool::new(false)), 128);

		// The chatter: a broadcast every five seconds, for as long as it takes.
		let chatter = tokio::spawn({
			let tx = live.tx_resource.clone();
			async move {
				loop {
					tx.send("chunks".into()).ok();
					time::sleep(Duration::from_secs(5)).await;
				}
			}
		});

		// Alive and hearing it.
		let first = timeout(Duration::from_secs(10), live.wire.next())
			.await
			.expect("the first broadcast reaches the wire");
		assert!(matches!(first, Some(Message::Text(_))));

		let revoked_at = time::Instant::now();
		valid.store(false, Ordering::SeqCst);

		timeout(PING_EVERY * 3, live.task)
			.await
			.expect("a revoked socket streaming past three intervals is a revoked phone that keeps receiving")
			.unwrap();
		assert!(
			revoked_at.elapsed() <= PING_EVERY + Duration::from_secs(1),
			"closed {:?} after the revocation; the floor is one interval",
			revoked_at.elapsed()
		);
		chatter.abort();

		// And the close reached the wire: after the frames it got, the end.
		while let Some(m) = live.wire.next().await {
			assert!(matches!(m, Message::Text(_) | Message::Ping(_)));
		}
	}

	/// **A close that fell out of the ring still closes.**
	///
	/// A revocation puts `close_for_users` on the fanout — one message among
	/// the diffs, in a ring of 128. A socket that fell that far behind gets
	/// `Lagged` instead of what it missed, and skipping the rest is fine;
	/// skipping the close is a revoked phone that keeps receiving. So a lag
	/// asks the credential directly, and the answer is "on the wire's word",
	/// not "at the next tick".
	#[tokio::test(start_paused = true)]
	async fn a_close_the_socket_lagged_past_still_closes_it() {
		let valid = Arc::new(AtomicBool::new(true));
		let live = live(valid.clone(), Arc::new(AtomicBool::new(false)), 4);
		// Let the loop subscribe and park before the burst.
		time::sleep(Duration::from_millis(1)).await;

		// The revocation: the watermark moves and the close goes on the fanout —
		// and then the box is chatty enough to push it out of the ring before
		// this socket turns around.
		valid.store(false, Ordering::SeqCst);
		live
			.tx_resource
			.send(ResourceMessage {
				close_for_users: Some(users(&["anna"])),
				..ResourceMessage::from("chunks")
			})
			.unwrap();
		for _ in 0..8 {
			live.tx_resource.send("chunks".into()).unwrap();
		}

		let lagged_at = time::Instant::now();
		timeout(Duration::from_secs(5), live.task)
			.await
			.expect("the close the socket lagged past never closed it")
			.unwrap();
		assert!(
			lagged_at.elapsed() < Duration::from_secs(1),
			"closed {:?} after the lag; the wire's word does not wait for the tick",
			lagged_at.elapsed()
		);
	}

	/// **A pen move the socket lagged past still closes it.**
	///
	/// A doc that takes this dataset's pen puts `close_all` on the fanout,
	/// one message among the diffs; a socket that fell behind gets `Lagged`
	/// and skips it — and the credential, which is what the lagged re-check
	/// asked, is perfectly valid. That socket kept streaming against a
	/// fenced owner. So the re-check asks about the pen too, and the answer
	/// is "on the doc's word", not "at the next tick" (FED-4c).
	#[tokio::test(start_paused = true)]
	async fn a_pen_move_the_socket_lagged_past_still_closes_it() {
		let valid = Arc::new(AtomicBool::new(true));
		let moved = Arc::new(AtomicBool::new(false));
		let live = live(valid, moved.clone(), 4);
		time::sleep(Duration::from_millis(1)).await;

		// The doc lands: the pen moves, the close goes on the fanout, and the
		// box is chatty enough to push it out of the ring first.
		moved.store(true, Ordering::SeqCst);
		live
			.tx_resource
			.send(ResourceMessage {
				close_all: true,
				..ResourceMessage::from(format!("{PEN_MOVED}/lusab/chunk").as_str())
			})
			.unwrap();
		for _ in 0..8 {
			live.tx_resource.send("chunks".into()).unwrap();
		}

		let lagged_at = time::Instant::now();
		timeout(Duration::from_secs(5), live.task)
			.await
			.expect("the pen move the socket lagged past never closed it")
			.unwrap();
		assert!(
			lagged_at.elapsed() < Duration::from_secs(1),
			"closed {:?} after the lag; the doc's word does not wait for the tick",
			lagged_at.elapsed()
		);
	}
}
