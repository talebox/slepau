//! The one connection to the configured home node.
//!
//! Reconnect backoff mirrors `SocketDB`'s (10s, ×1.3, capped at 60s) so
//! the app and the browser behave the same way when the network goes.
//! On every (re)connect the journal drains **before anything else**: the
//! owner hears what happened offline before it hears what we want now.
//!
//! After the drain, the pocket speaks (`crate::union`): `union/pickup`
//! collects whatever the node was holding for us, then `union/offer` and
//! `union/cargo` deliver what we carry for other people. The own-queue
//! path is untouched — a carried entry rides the exchange, never the
//! drain, and [`Event::Pending`] counts this device's own writes exactly
//! as before, because a write John carries for Anna is not John's promise.
//!
//! The session also keeps itself alive: near its cliff — or past it, when
//! the node answers the whoami probe with `public` — it asks the home door
//! for a fresh one ([`refresh`]), signed by this device, and reconnects
//! with the answer. The app hears [`Event::Token`] and persists it; only
//! when the door says no does anyone hear [`Status::SignedOut`].

use std::{
	collections::HashMap,
	future::Future,
	path::{Path, PathBuf},
	pin::Pin,
	sync::Arc,
	time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use log::{debug, error, info, warn};
use serde::Deserialize;
use tokio::{
	io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
	net::TcpStream,
	sync::{mpsc, oneshot},
	// tokio's `Instant` is std's in a shipped binary, and the paused clock
	// in tests — the stall/flap pins below run on virtual time.
	time::{self, Instant},
};
use tokio_rustls::{
	TlsConnector,
	rustls::{ClientConfig, RootCertStore, pki_types::ServerName},
};
use tokio_tungstenite::{
	WebSocketStream, client_async,
	tungstenite::{Message, handshake::client::generate_key, http::Request},
};

use crate::{
	batch::Segment,
	envelope::{Envelope, MintRequest},
	journal::{Acked as JournalAcked, Entry, Journal, Outcome, now_secs},
	pocket::{self, BLOB_CARRY_MAX, Bundle, Pocket},
	proto::{self, MessageType, SEALED, Sealed, SocketMessage, remint_resource},
	secret::{self, DeviceKey},
	union::{Cargo, Held, Landings, Offer, Want},
	upload::{self, Spool, Upload},
};

/// Mirrors `SocketDB.timeout_ms`
const BACKOFF_START: Duration = Duration::from_secs(10);
const BACKOFF_MAX: Duration = Duration::from_secs(60);
/// A reply that never comes must not latch the drain
const REPLY_TIMEOUT: Duration = Duration::from_secs(30);
/// How many journaled writes may sit on the wire unanswered before the
/// drain reads replies instead of sending more. The node answers each
/// frame before it reads the next (`common::socket`'s loop), so a client
/// that fires its whole queue without reading fills the node's send buffer
/// with replies nobody takes; the node blocks on one and stops reading;
/// the client blocks on its own next send — write against write, forever,
/// on a wire that is not silent (CLIENT-2, P8). 32 is a few kilobytes of
/// replies at most — far under any socket buffer, so the node can always
/// answer without waiting on us — and enough pipelining that a slow link
/// doesn't pay one round trip per note.
const DRAIN_WINDOW: usize = 32;
/// A *read* is a UI holding its breath: `SocketDB` gives up at 15s, so the
/// cache must get its turn well before that — a wire gone silent (no FIN,
/// just nothing) answers reads slower than the member's patience otherwise.
/// Ops and probes keep [`REPLY_TIMEOUT`]: nothing watches them with a
/// spinner, and they stay queued rather than failing.
const READ_TIMEOUT: Duration = Duration::from_secs(8);
/// How often stale replies are swept. With [`READ_TIMEOUT`] this bounds a
/// read's worst case (≈13s), still inside the UI's 15s.
const SWEEP_EVERY: Duration = Duration::from_secs(5);
/// Our ping cadence — the node's own is 20s, this only proves the send half
const PING_EVERY: Duration = Duration::from_secs(20);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// How long an HTTP answer may go quiet before the request is given up
/// on. Idle, not total: a 2 GB blob on a slow link must be allowed to take
/// its time, but a door that accepted and never answers — or went silent
/// halfway — used to hold the caller forever, and under dacru's
/// single-threaded FUSE dispatch that froze the whole mount (DACRU-2, P7).
/// Every hand-rolled helper below reads its answer through [`read_answer`].
const READ_IDLE: Duration = Duration::from_secs(30);
/// The node pings every 20s, so 45s of silence means the wire is gone:
/// two missed pings plus slack.
const WIRE_SILENT: Duration = Duration::from_secs(45);

/// The campsite exchange's resources, on the journal's own socket
/// (chunk's). Pinned with the node half in `slepau/chunk/src/socket.rs`.
const UNION_PICKUP: &str = "union/pickup";
const UNION_OFFER: &str = "union/offer";
const UNION_CARGO: &str = "union/cargo";
const UNION_REGISTERS: &str = "union/registers";
const UNION_BLOBS: &str = "union/blobs";

/// The furthest ahead of expiry a token asks for its successor (D7). Two
/// days: wide enough that one Saturday in town renews the whole cabin's
/// week. Shorter sessions ask at half their life — see [`refresh_ahead`].
const REFRESH_AHEAD_SECS: u64 = 2 * 24 * 3600;
/// The freshness window a refresh request rides a pocket under.
const REFRESH_WINDOW_SECS: u64 = 7 * 24 * 3600;
/// The home door's refresh (`/auth/refresh`): where a session sitting at
/// home renews, with the same signed request a pocket would carry.
const REFRESH_POST: &str = "/auth/refresh";
/// A request asked at the door is answered now, so its window is only as
/// wide as the two clocks might disagree: this much either side.
const REFRESH_SKEW_SECS: u64 = 5 * 60;
/// How long a refused or failed renewal waits before asking again — long
/// enough not to be noise, short enough that a node that comes back
/// mid-morning renews before lunch.
const REFRESH_RETRY: Duration = Duration::from_secs(15 * 60);

/// The configured home node. Members type this once, on first run.
#[derive(Clone, Debug)]
pub struct Config {
	/// `https://host[:port]` — own domain, DDNS, or a WireGuard address
	pub node: String,
	/// The service's socket path on that node, e.g. `/chunk/stream`
	pub stream: String,
	/// chunk speaks brotli-compressed binary replies; everyone else text
	pub brotli: bool,
	/// Is this the connection the journal belongs to?
	///
	/// The core holds one of those, and — since the app carries kurji's
	/// stream as well as chunk's — possibly others that only carry reads.
	/// A secondary connection skips the whoami probe and the seal poll:
	/// both are questions about the *node*, already asked and answered on
	/// the primary, and a service that doesn't recognize them would log an
	/// error for a question nobody needed to ask twice.
	pub primary: bool,
	/// Where this device's [`Pocket`] lives — the registers, requests,
	/// envelopes and payload bytes it carries between nodes (D5–D7).
	/// `None` is a core that syncs its own writes and carries no freshness,
	/// which is every secondary connection and every caller from before
	/// there were pockets.
	pub pocket: Option<std::path::PathBuf>,
	/// The session's way onto the wire, swappable only in a test build:
	/// `None` is the real [`connect`], and a test hands in a connector
	/// that answers with a websocket over an in-memory pipe instead — the
	/// same seam `fed::Node` gives its dialers. Never compiled into a
	/// shipped binary, which keeps faith with
	/// `no_shipped_config_can_turn_a_test_knob_on`.
	#[cfg(test)]
	pub(crate) connector: Option<TestConnector>,
}

/// See [`Config::connector`]. A newtype so `Config` keeps its derives.
#[cfg(test)]
#[derive(Clone)]
pub(crate) struct TestConnector(
	Arc<
		dyn Fn(
				Option<String>,
			)
				-> Pin<Box<dyn Future<Output = Result<WebSocketStream<Stream>, String>> + Send>>
			+ Send
			+ Sync,
	>,
);

#[cfg(test)]
impl std::fmt::Debug for TestConnector {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		f.write_str("TestConnector")
	}
}

impl Config {
	/// (tls, host, port)
	fn address(&self) -> Result<(bool, String, u16), String> {
		let (tls, rest) = match self.node.split_once("://") {
			Some(("https", rest)) => (true, rest),
			Some(("http", rest)) => (false, rest),
			_ => {
				return Err(format!(
					"'{}' needs an http:// or https:// scheme",
					self.node
				));
			},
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
			return Err(format!("'{}' has no host", self.node));
		}
		Ok((tls, host.to_owned(), port))
	}
}

/// What the widget says out loud. Mirrors `socket_status$`: connected is
/// the absence of a reason, everything else names itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
	Connecting,
	Online,
	Offline(String),
	/// The token is stale. The journal keeps everything and waits for a
	/// re-login — "signed out — tap to sync", never a spinner.
	SignedOut,
}

/// What the core tells the app
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
	Status(Status),
	/// A broadcast, or a value we asked for without holding the reply
	Message(SocketMessage),
	/// The owner spoke about a queued write, which has left the journal
	Acked {
		op: String,
		/// What the write was addressed to, as it was sent. The host needs
		/// it to know which of its own predictions this answer settles —
		/// an outcome that isn't `Applied` means the value the host laid
		/// over this resource is one the owner never took.
		resource: String,
		outcome: Outcome,
		/// The chunk it landed on
		id: Option<String>,
		/// The copy it landed in, when it conflicted
		conflict_id: Option<String>,
	},
	/// The owner refused a queued write. It stays in the journal, and
	/// stays visible: silently dropping someone's note is the one thing
	/// this whole design exists to prevent.
	Refused {
		op: String,
		resource: String,
		reason: String,
	},
	/// A client-minted id was already taken, so the write was re-queued
	/// under a freshly minted one. Creates are conflict-free; this is how.
	Reminted {
		from: String,
		to: String,
	},
	/// The queue changed. The journal lives in the core, so this is how
	/// the UI gets `pending_count()` and per-resource pending state — the
	/// grey checks and the header count are fed from here.
	Pending {
		count: usize,
		resources: Vec<String>,
	},
	/// A fresh session arrived by pocket (D7) and the core is already using
	/// it. The app persists it in its [`crate::secret::TokenStore`] — no
	/// `set_token` needed, the reconnect is already happening.
	Token(String),
}

pub enum Command {
	/// Queue a write. It lands in the journal first, always.
	Write {
		resource: String,
		value: String,
		base: Option<String>,
	},
	/// [`Command::Write`], answered once the line is in the journal (the
	/// op id) or refused (why) — for a caller whose own ack must not
	/// outrun this one, like dacru's outbox.
	WriteJournaled {
		resource: String,
		value: String,
		base: Option<String>,
		reply: oneshot::Sender<Result<String, String>>,
	},
	/// Queue a media upload: the bytes are spooled beside the journal and
	/// the entry points at them. Answers with the resource it queued under,
	/// so the caller can name what the grey check is counting.
	Upload {
		bytes: Vec<u8>,
		mime: String,
		reply: oneshot::Sender<Result<String, String>>,
	},
	/// A read. Answered with the node's value, or an error reason when
	/// there's nobody to ask — the caller falls back to its cache.
	Request {
		resource: String,
		value: Option<String>,
		reply: oneshot::Sender<Result<Option<String>, String>>,
	},
	/// Hand over a token after a login (or `None` to sign out)
	SetToken(Option<String>),
	/// The app just came back to the foreground. A wire sitting out its
	/// backoff dials now instead of in a minute; a connected one ignores it.
	Poke,
	Shutdown,
}

/// The app's end of the core
#[derive(Clone)]
pub struct Handle(mpsc::UnboundedSender<Command>);

impl Handle {
	/// Queues a write. Offline is not an error, it's just a slower drain.
	pub fn write(&self, resource: &str, value: &str, base: Option<&str>) {
		self.send(Command::Write {
			resource: resource.into(),
			value: value.into(),
			base: base.map(Into::into),
		});
	}
	/// [`Self::write`], answered once the line is in the journal — the op
	/// id — or refused. A caller that acks something of its own on the
	/// strength of this write (dacru's outbox) waits for this, not for
	/// [`Self::write`]'s send.
	pub async fn write_journaled(
		&self,
		resource: &str,
		value: &str,
		base: Option<&str>,
	) -> Result<String, String> {
		let (reply, rx) = oneshot::channel();
		self.send(Command::WriteJournaled {
			resource: resource.into(),
			value: value.into(),
			base: base.map(Into::into),
			reply,
		});
		rx.await.unwrap_or_else(|_| Err("Core stopped".into()))
	}
	/// Queues an upload. Offline is not an error here either: the bytes go
	/// to the spool and the entry to the journal, and the drain posts it
	/// when there is somebody to post it to.
	pub async fn upload(&self, bytes: Vec<u8>, mime: &str) -> Result<String, String> {
		let (reply, rx) = oneshot::channel();
		self.send(Command::Upload {
			bytes,
			mime: mime.into(),
			reply,
		});
		rx.await.unwrap_or_else(|_| Err("Core stopped".into()))
	}
	pub async fn request(
		&self,
		resource: &str,
		value: Option<&str>,
	) -> Result<Option<String>, String> {
		let (reply, rx) = oneshot::channel();
		self.send(Command::Request {
			resource: resource.into(),
			value: value.map(Into::into),
			reply,
		});
		rx.await.unwrap_or_else(|_| Err("Core stopped".into()))
	}
	pub fn set_token(&self, token: Option<String>) { self.send(Command::SetToken(token)); }
	/// The app resumed — retry now if the wire was waiting out a backoff.
	pub fn poke(&self) { self.send(Command::Poke); }
	pub fn shutdown(&self) { self.send(Command::Shutdown); }
	fn send(&self, c: Command) {
		if self.0.send(c).is_err() {
			warn!("Core stopped, command dropped.");
		}
	}
}

/// What the node did with a spooled upload.
///
/// Deliberately not [`Outcome`]: a POST has no `base`, can't conflict and
/// can't be re-minted, so three answers cover it.
pub enum Posted {
	/// The node holds the content. `duplicate` means this POST only told it
	/// something it already had — which is exactly what an
	/// ambiguous-failure retry looks like from the outside, and why kurji's
	/// `by_hash` makes retrying safe rather than merely tolerable.
	Landed {
		/// The media id the content lives under, when the node named it
		id: Option<String>,
		duplicate: bool,
		/// The snapshot sequence it will seal under, when the owner pools
		seq: Option<u64>,
	},
	/// The node answered, and the answer won't change on a retry (over the
	/// size limit, not allowed, unreadable). The entry stays queued and the
	/// app is told: silently dropping somebody's photo is the one thing
	/// this design exists to prevent.
	Refused(String),
	/// Nobody answered, or the answer was lost on the way back. The entry
	/// stays queued and goes again on the next reconnect.
	Unreachable(String),
}

/// Posts a spooled upload to the node.
///
/// A trait because the host owns the HTTP: the app hands the core an
/// uploader built on the bridge's own transport (cookie, node resolution
/// and all), and the headless core uses [`NodeUploader`].
///
/// `op` is the journal's op id, carried on the request so a retry is one
/// request end to end wherever anybody is reading logs.
pub trait Uploader: Send + Sync + 'static {
	fn post(
		&self,
		token: Option<String>,
		upload: Upload,
		path: PathBuf,
		op: String,
	) -> Pin<Box<dyn Future<Output = Posted> + Send>>;
}

/// Everything the core needs to carry uploads: where the bytes live, and
/// who posts them. A core without one journals no uploads and says so.
pub struct Uploads {
	pub spool: Spool,
	pub uploader: Arc<dyn Uploader>,
}

impl Uploads {
	pub fn new(spool: Spool, uploader: Arc<dyn Uploader>) -> Self {
		Self { spool, uploader }
	}
}

/// Starts the core against `cfg`, owning `journal` for the duration.
pub fn spawn(
	cfg: Config,
	token: Option<String>,
	journal: Journal,
) -> (Handle, mpsc::UnboundedReceiver<Event>) {
	spawn_with(cfg, token, journal, None)
}

/// [`spawn`], plus the spool and uploader that make media uploads part of
/// the same queue everything else is in.
pub fn spawn_with(
	cfg: Config,
	token: Option<String>,
	journal: Journal,
	uploads: Option<Uploads>,
) -> (Handle, mpsc::UnboundedReceiver<Event>) {
	let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
	let (ev_tx, ev_rx) = mpsc::unbounded_channel();
	tokio::spawn(run(cfg, token, journal, uploads, cmd_rx, ev_tx));
	(Handle(cmd_tx), ev_rx)
}

/// Why a session ended
enum Exit {
	/// The app asked us to stop
	Shutdown,
	/// Try again (after a backoff, unless the token changed)
	Reconnect { now: bool },
}

async fn run(
	cfg: Config,
	mut token: Option<String>,
	mut journal: Journal,
	uploads: Option<Uploads>,
	mut cmd_rx: mpsc::UnboundedReceiver<Command>,
	ev_tx: mpsc::UnboundedSender<Event>,
) {
	// A kill between spooling a photo and journaling it leaves bytes with
	// nothing pointing at them. Nobody will ever send those, so they go.
	sweep(&journal, uploads.as_ref());
	// What the disk remembers, said before anything is dialed: a restarted
	// app over a full queue badges it now, connection or no connection —
	// the grey check is fed by the journal, not by the wire (promise 12).
	publish_pending(&journal, &ev_tx);
	// The pocket, when the app gave this device one: opened once, survives
	// reconnects — what it carries is the whole point of the next trip.
	let mut pocket = cfg.pocket.as_ref().and_then(|dir| match Pocket::open(dir) {
		Ok(pocket) => Some(pocket),
		Err(err) => {
			error!("Couldn't open the pocket at '{}': {err}", dir.display());
			None
		},
	});
	let mut backoff = BACKOFF_START;
	// The first failure of an outage is news; the retries after it aren't
	let mut outage_told = false;
	// The session's renewal at the home door, remembered across reconnects
	let mut renewal = Renewal::default();
	// The renewal's answer lands here, off the socket. The channel is the
	// core's, not the session's: a socket that dies between the ask and the
	// door's answer would drop a session-owned receiver and lose a token
	// already minted, blocking the mount for `REFRESH_RETRY` (CLIENT-4).
	// Owned here, it buffers the answer for the next session to pick up.
	let (renew_tx, mut renew_rx) = mpsc::unbounded_channel::<Result<String, String>>();
	loop {
		ev_tx.send(Event::Status(Status::Connecting)).ok();
		// Nothing is in flight after a drop: the whole queue is eligible
		journal.reset_sent();

		let exit = match dial(
			&cfg,
			&mut token,
			&mut journal,
			uploads.as_ref(),
			&mut cmd_rx,
			&ev_tx,
		)
		.await
		{
			Dialed::Ws(ws) => {
				backoff = BACKOFF_START;
				outage_told = false;
				info!("Connected to {}{}", cfg.node, cfg.stream);
				session(
					ws,
					&cfg,
					&mut journal,
					&mut pocket,
					uploads.as_ref(),
					&mut token,
					&mut renewal,
					&renew_tx,
					&mut renew_rx,
					&mut cmd_rx,
					&ev_tx,
				)
				.await
			},
			// A fresh token arrived mid-dial: try again with it, now
			Dialed::Retry => continue,
			Dialed::Shutdown => break,
			Dialed::Failed(err) => {
				ev_tx.send(Event::Status(Status::Offline(err.clone()))).ok();
				if outage_told {
					debug!("Still can't reach {}: {err}", cfg.node);
				} else {
					outage_told = true;
					info!("Couldn't reach {}: {err}", cfg.node);
				}
				Exit::Reconnect { now: false }
			},
		};

		let wait = match exit {
			Exit::Shutdown => break,
			// A fresh token deserves an immediate attempt, not a minute
			// of staring at "signed out"
			Exit::Reconnect { now: true } => Duration::ZERO,
			Exit::Reconnect { now: false } => backoff,
		};
		if wait > Duration::ZERO {
			ev_tx
				.send(Event::Status(Status::Offline(
					"Connection lost, reconnecting…".into(),
				)))
				.ok();
			backoff = Duration::from_secs_f64(
				(backoff.as_secs_f64() * 1.3).min(BACKOFF_MAX.as_secs_f64()),
			);
			// Offline is still open for business: writes keep landing in
			// the journal while we wait
			if !offline_wait(
				wait,
				&mut journal,
				uploads.as_ref(),
				&mut token,
				&mut cmd_rx,
				&ev_tx,
			)
			.await
			{
				break;
			}
		}
	}
	info!("Core stopped.");
}

/// What [`dial`] came back with.
enum Dialed {
	Ws(WebSocketStream<Stream>),
	Failed(String),
	/// A fresh token arrived mid-dial — dial again with it, immediately
	Retry,
	Shutdown,
}

/// [`connect`], with the command channel still manned.
///
/// A handshake against a host that answers nothing hangs for
/// [`CONNECT_TIMEOUT`] — and a read queued behind it used to wait that out
/// in the channel, blowing the UI's 15s budget for what the cache could
/// answer at once. Connecting is offline until proven otherwise (the widget
/// already says so), so a read racing the dial is answered `Offline` — the
/// cache's moment — and a write still queues, exactly as in
/// [`offline_wait`].
async fn dial(
	cfg: &Config,
	token: &mut Option<String>,
	journal: &mut Journal,
	uploads: Option<&Uploads>,
	cmd_rx: &mut mpsc::UnboundedReceiver<Command>,
	ev_tx: &mpsc::UnboundedSender<Event>,
) -> Dialed {
	// Our own copy for the dial's lifetime: a SetToken must both restart the
	// dial and land in the caller's slot, which the borrow can't straddle.
	let dialing_with = token.clone();
	#[cfg(not(test))]
	let connecting = connect(cfg, dialing_with.as_deref());
	// The seam: a test's connector answers instead of TCP
	#[cfg(test)]
	let connecting = async {
		match &cfg.connector {
			Some(door) => (door.0)(dialing_with.clone()).await,
			None => connect(cfg, dialing_with.as_deref()).await,
		}
	};
	tokio::pin!(connecting);
	loop {
		tokio::select! {
			result = &mut connecting => return match result {
				Ok(ws) => Dialed::Ws(ws),
				Err(err) => Dialed::Failed(err),
			},
			c = cmd_rx.recv() => match c {
				None | Some(Command::Shutdown) => return Dialed::Shutdown,
				Some(Command::SetToken(v)) => {
					*token = v;
					return Dialed::Retry;
				},
				// Already dialing — a poke has nothing to add
				Some(Command::Poke) => {},
				Some(Command::Write { resource, value, base }) => {
					queue(journal, &resource, &value, base.as_deref(), ev_tx).ok();
				},
				Some(Command::WriteJournaled {
					resource,
					value,
					base,
					reply,
				}) => {
					reply
						.send(queue(journal, &resource, &value, base.as_deref(), ev_tx))
						.ok();
				},
				Some(Command::Upload { bytes, mime, reply }) => {
					reply.send(queue_upload(journal, uploads, &bytes, &mime, ev_tx)).ok();
				},
				Some(Command::Request { reply, .. }) => {
					reply.send(Err("Offline".into())).ok();
				},
			},
		}
	}
}

/// Accepts commands for `wait`. `false` when the app asked us to stop.
async fn offline_wait(
	wait: Duration,
	journal: &mut Journal,
	uploads: Option<&Uploads>,
	token: &mut Option<String>,
	cmd_rx: &mut mpsc::UnboundedReceiver<Command>,
	ev_tx: &mpsc::UnboundedSender<Event>,
) -> bool {
	let until = time::sleep(wait);
	tokio::pin!(until);
	loop {
		tokio::select! {
			_ = &mut until => return true,
			c = cmd_rx.recv() => match c {
				None | Some(Command::Shutdown) => return false,
				// A fresh token means try now, not in a minute. Losing it
				// here would reconnect us as nobody.
				Some(Command::SetToken(v)) => {
					*token = v;
					return true;
				},
				// Coming back to the app is the same news: try now, not in a minute
				Some(Command::Poke) => return true,
				Some(Command::Write { resource, value, base }) => {
					queue(journal, &resource, &value, base.as_deref(), ev_tx).ok();
				},
				Some(Command::WriteJournaled {
					resource,
					value,
					base,
					reply,
				}) => {
					reply
						.send(queue(journal, &resource, &value, base.as_deref(), ev_tx))
						.ok();
				},
				// The whole point: a photo picked in airplane mode is saved
				// here, exactly as a note is
				Some(Command::Upload { bytes, mime, reply }) => {
					reply.send(queue_upload(journal, uploads, &bytes, &mime, ev_tx)).ok();
				},
				Some(Command::Request { reply, .. }) => {
					reply.send(Err("Offline".into())).ok();
				},
			},
		}
	}
}

/// Publishes the queue, so nothing has to ask
fn publish_pending(journal: &Journal, ev_tx: &mpsc::UnboundedSender<Event>) {
	ev_tx
		.send(Event::Pending {
			count: journal.pending_count(),
			resources: journal.pending_resources(),
		})
		.ok();
}

/// Journals a write. Answers the op id it travels under, or why it
/// couldn't be saved — the same answer [`Command::WriteJournaled`] carries
/// back to a caller that waits for it.
fn queue(
	journal: &mut Journal,
	resource: &str,
	value: &str,
	base: Option<&str>,
	ev_tx: &mpsc::UnboundedSender<Event>,
) -> Result<String, String> {
	let queued = match journal.push(resource, value, base) {
		Ok(op) => {
			debug!("Queued {op} for {resource}.");
			Ok(op)
		},
		// A journal that can't persist is a promise we can't keep, so say
		// so rather than pretending the write is safe
		Err(err) => {
			error!("Couldn't queue a write for {resource}: {err}");
			let reason = format!("Couldn't save the write: {err}");
			ev_tx
				.send(Event::Refused {
					op: String::new(),
					resource: resource.into(),
					reason: reason.clone(),
				})
				.ok();
			Err(reason)
		},
	};
	publish_pending(journal, ev_tx);
	queued
}

/// Spools the bytes, then journals a reference to them. Returns the
/// resource the entry queued under, so the caller can name it.
///
/// Order matters: the file is on disk and fsync'd *before* anything
/// points at it. The other order would leave an entry naming bytes that
/// aren't there; this one leaves, at worst, bytes nobody names — and
/// [`sweep`] takes those.
fn queue_upload(
	journal: &mut Journal,
	uploads: Option<&Uploads>,
	bytes: &[u8],
	mime: &str,
	ev_tx: &mpsc::UnboundedSender<Event>,
) -> Result<String, String> {
	let uploads = uploads.ok_or("This core doesn't carry uploads")?;
	let upload = uploads
		.spool
		.add(bytes, mime)
		.map_err(|err| format!("Couldn't save that upload: {err}"))?;
	let value = serde_json::to_string(&upload).expect("an upload serializes");
	let resource = upload.resource();
	journal
		.push(&resource, &value, None)
		.map_err(|err| format!("Couldn't queue that upload: {err}"))?;
	debug!(
		"Queued {} bytes of {} as {resource}.",
		upload.size, upload.mime
	);
	publish_pending(journal, ev_tx);
	Ok(resource)
}

/// Keeps the spool to exactly the files the journal still refers to: the
/// queue **and** the awaiting-durable tail. An entry that only moved
/// along the tail hasn't finished leaving, so its bytes stay.
fn sweep(journal: &Journal, uploads: Option<&Uploads>) {
	if let Some(uploads) = uploads {
		uploads
			.spool
			.sweep(journal.iter().chain(journal.awaiting()));
	}
}

/// The next entry the **socket** should carry: the queue first, then
/// whatever a crash left in the awaiting-durable tail. Uploads are not
/// socket messages and are skipped here.
fn next_wire(journal: &Journal) -> Option<Entry> {
	journal
		.iter()
		.find(|e| !journal.is_sent(&e.op) && !upload::is_upload(&e.resource))
		.or_else(|| {
			journal
				.next_redrain()
				.filter(|e| !upload::is_upload(&e.resource))
		})
		.cloned()
}

/// The next entry the **HTTP** path should carry, same order.
fn next_upload(journal: &Journal) -> Option<Entry> {
	journal
		.iter()
		.find(|e| !journal.is_sent(&e.op) && upload::is_upload(&e.resource))
		.or_else(|| {
			journal
				.next_redrain()
				.filter(|e| upload::is_upload(&e.resource))
		})
		.cloned()
}

/// What we're waiting for a reply to
enum Pending {
	/// A drained journal entry
	Op {
		op: String,
		resource: String,
	},
	/// A read the app is holding a channel for
	Read(oneshot::Sender<Result<Option<String>, String>>),
	/// The "who am I" probe below
	Whoami,
	/// The node's sealed sequence, asked for once on connect. After that
	/// the node volunteers it on every seal.
	SealedSeq,
	/// One leg of the campsite exchange. A reply correlates to its request
	/// exactly the way `Read` does; a leg that never answers is abandoned
	/// with the session, and the next connect re-runs the exchange from the
	/// journal on disk.
	UnionPickup,
	UnionOffer,
	UnionCargo,
	/// The freshness exchange (D5–D7), after the entries: registers,
	/// requests and envelopes out, the node's bundle back.
	UnionRegisters,
	/// Carried payload bytes the node's want list asked for (D6).
	UnionBlobs,
}

/// The reply shape of a journaled write
#[derive(Deserialize)]
struct OutcomeReply {
	outcome: Outcome,
	id: Option<String>,
	conflict_id: Option<String>,
	/// The snapshot sequence this write will seal under, when the owner
	/// pools. Absent means there is nothing to wait for.
	#[serde(default)]
	seq: Option<u64>,
	/// The node that answered is a **shared stage** (`common::stage`): it
	/// took this write for an owner it cannot reach and is holding it in a
	/// journal of its own until they meet again.
	///
	/// It always travels with an absent `seq`, and that is the whole of the
	/// promise: nothing here is durable-acked, so nothing here is claiming
	/// to be. The entry still leaves this journal — responsibility moved
	/// from one durable journal to another, it did not evaporate — and the
	/// badge a human sees comes off the *view*, which the stage flags on
	/// every read.
	#[serde(default)]
	staged: bool,
}

#[allow(clippy::too_many_arguments)]
async fn session<S>(
	ws: WebSocketStream<S>,
	cfg: &Config,
	journal: &mut Journal,
	pocket: &mut Option<Pocket>,
	uploads: Option<&Uploads>,
	token: &mut Option<String>,
	renewal: &mut Renewal,
	renew_tx: &mpsc::UnboundedSender<Result<String, String>>,
	renew_rx: &mut mpsc::UnboundedReceiver<Result<String, String>>,
	cmd_rx: &mut mpsc::UnboundedReceiver<Command>,
	ev_tx: &mpsc::UnboundedSender<Event>,
) -> Exit
where
	S: AsyncRead + AsyncWrite + Unpin,
{
	let (mut tx, mut rx) = ws.split();
	let mut next_id = 1usize;
	let mut inflight: HashMap<usize, (Pending, Instant)> = HashMap::new();
	// When the wire last proved itself: any received frame counts, the
	// auto-answered ping's pong included.
	let mut last_received = Instant::now();
	let mut signed_out = false;
	// The renewal at the home door: its answer lands on `renew_rx`, off the
	// socket and off this session — the channel is the core's, so a session
	// the node downgraded to `public` can ask before it says "signed out",
	// and the answer to that ask survives even if the socket dies first.
	// The token may simply have run out overnight, and a mount that wakes up
	// signed in has nothing to tell anyone.
	let mut renewing = false;
	// Held while the renewal is in flight, said only if it fails
	let mut signed_out_untold = false;
	// An upload is a POST on its own task: a photo must never hold the
	// socket — not while it uploads, and not while the node pings us.
	// One at a time, so a camera roll can't open twenty connections.
	let (up_tx, mut up_rx) = mpsc::unbounded_channel::<(String, String, Posted)>();
	let mut uploading = false;

	macro_rules! send {
		($m:expr, $pending:expr) => {{
			let id = next_id;
			next_id += 1;
			let mut m: SocketMessage = $m;
			m.id = Some(id);
			let out = if cfg.brotli {
				Message::Binary(proto::to_brotli(&m).into())
			} else {
				Message::Text(proto::to_text(&m).into())
			};
			match tx.send(out).await {
				Ok(()) => {
					inflight.insert(id, ($pending, Instant::now()));
					true
				},
				Err(err) => {
					info!("Couldn't send to the node: {err}");
					false
				},
			}
		}};
	}

	// A bad or expired cookie doesn't get rejected, it gets downgraded to
	// `public` — so ask who we are before trusting the connection with a
	// queue full of someone's notes. While the probe is in flight nothing
	// drains: a queue sprayed out before the answer would come back all
	// `Refused`.
	let mut probing = false;
	if cfg.primary && token.is_some() {
		if !send!(
			SocketMessage {
				resource: "user".into(),
				..Default::default()
			},
			Pending::Whoami
		) {
			return Exit::Reconnect { now: false };
		}
		probing = true;
	}
	// No token at all is honestly signed out; nothing to probe
	if token.is_none() {
		signed_out = true;
		ev_tx.send(Event::Status(Status::SignedOut)).ok();
	} else if !probing {
		// A probing session says nothing yet: a bad cookie rides this far
		// (the node downgrades it to `public` instead of refusing the
		// upgrade), so `Online` before the whoami answer would flash a live
		// state on a dead session — the lie promise 12 forbids. The answer
		// says it instead: `Online` as somebody, `SignedOut` as nobody.
		ev_tx.send(Event::Status(Status::Online)).ok();
	}

	// How far the node has sealed. Pollable on connect (it broadcasts the
	// same value on every seal after that), and the answer is what retires
	// whatever the awaiting-durable tail is holding from a previous run.
	if cfg.primary
		&& !signed_out
		&& !send!(
			SocketMessage {
				resource: SEALED.into(),
				..Default::default()
			},
			Pending::SealedSeq
		) {
		return Exit::Reconnect { now: false };
	}

	publish_pending(journal, ev_tx);
	// The journal drains on (re)connect before anything else — but only
	// once the whoami probe has answered as somebody
	let mut draining = !signed_out && !probing;
	// The pocket runs once per connect, after the own-queue drain. The
	// dataset's authoritative name is learned from the pickup's answer —
	// this client keeps no dataset registry of its own.
	let mut union_started = false;
	let mut union_dataset = String::new();
	// …and the freshness exchange once after that (D5–D7), on the same
	// socket. The host rides mint-requests, so auth can resolve the site
	// the way a login's `Host` header does.
	let mut registers_started = false;
	let host = cfg.address().map(|(_, host, _)| host).unwrap_or_default();
	// The sweep-and-ping cadence. One interval, not a sleep rebuilt every
	// select pass — that one reset on each event, so a chatty socket never
	// swept and a dropped reply pended forever. Sweeps run on the read
	// deadline's clock; pings keep their own slower one.
	let mut sweep_at = time::interval_at(time::Instant::now() + SWEEP_EVERY, SWEEP_EVERY);
	sweep_at.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
	let mut last_ping = Instant::now();

	loop {
		if draining {
			// Uploads leave over HTTP, not over this socket, so they drain
			// beside it rather than in front of it: a photo on a slow link
			// must not hold up a note typed on the train.
			if !uploading {
				if let Some(entry) = next_upload(journal) {
					journal.mark_sent(&entry.op);
					uploading = true;
					if let Err(reason) = start_upload(&entry, uploads, token.as_deref(), &up_tx) {
						uploading = false;
						warn!("Couldn't post {}: {reason}", entry.resource);
						ev_tx
							.send(Event::Refused {
								op: entry.op.clone(),
								resource: entry.resource.clone(),
								reason,
							})
							.ok();
					}
					continue;
				}
			}
			// The queue first, then whatever a crash left in the
			// awaiting-durable tail. Re-sending the latter leans on the
			// owner's op-id dedupe answering `duplicate` with the sequence it
			// recorded, which is the thing we lost — while the owner still
			// remembers the op; `Journal::next_redrain` names the window where
			// it has already forgotten it (CLIENT-7).
			//
			// At most `DRAIN_WINDOW` writes unanswered: past that, read
			// replies before sending more — the `select!` below does, and
			// every answer makes room. `draining` stays set, so the next
			// pass sends again.
			let on_the_wire = inflight
				.values()
				.filter(|(pending, _)| matches!(pending, Pending::Op { .. }))
				.count();
			if on_the_wire < DRAIN_WINDOW {
				match next_wire(journal) {
					Some(entry) => {
						let sent = send!(SocketMessage::write(&entry), Pending::Op {
							op: entry.op.clone(),
							resource: entry.resource.clone(),
						});
						if !sent {
							return Exit::Reconnect { now: false };
						}
						journal.mark_sent(&entry.op);
						continue;
					},
					None => {
						draining = false;
						// The own queue is home; now the pocket. Once per connect, on
						// the journal's own connection, and only as somebody.
						//
						// A socket that dies mid-exchange abandons it: the legs go
						// with the session, and nothing was cleared that wasn't
						// answered. The journal is on disk, so the next connect
						// re-runs the whole exchange idempotently — a delivered entry
						// whose answer was lost reads as `known` then, and clears for
						// free.
						if cfg.primary && !signed_out && !union_started {
							union_started = true;
							// The whoami probe gated the drain, so by the time the queue
							// is home the journal knows whose it is and `held()` offers
							// this device's own writes alongside what it carries.
							let offer = Offer {
								dataset: String::new(),
								held: journal.held(),
							};
							let value = serde_json::to_string(&offer).expect("an offer serializes");
							if !send!(
								SocketMessage {
									resource: UNION_PICKUP.into(),
									value: Some(value),
									..Default::default()
								},
								Pending::UnionPickup
							) {
								return Exit::Reconnect { now: false };
							}
						}
					},
				}
			}
		}

		tokio::select! {
				m = rx.next() => {
					let Some(m) = m else {
						info!("Node closed the connection.");
						return Exit::Reconnect { now: false };
					};
					if m.is_ok() {
						last_received = Instant::now();
					}
					let m = match m {
						Ok(Message::Text(t)) => proto::from_text(&t),
						Ok(Message::Binary(b)) => proto::from_brotli(&b),
						// tungstenite answers pings for us
						Ok(_) => None,
						Err(err) => {
							info!("Received {err} from the node.");
							return Exit::Reconnect { now: false };
						},
					};
					if let Some(m) = m {
						// A union reply drives the next leg of the exchange — a send
						// — so it is answered here where the socket lives, not in
						// `on_message`. The journal transitions themselves are the
						// three functions below, shared with the tests.
						let leg = m.id.and_then(|id| {
							matches!(
								inflight.get(&id),
								Some((
									Pending::UnionPickup
										| Pending::UnionOffer
										| Pending::UnionCargo
										| Pending::UnionRegisters
										| Pending::UnionBlobs,
									_,
								))
							)
							.then_some(id)
						});
						if let Some(id) = leg {
							let (pending, _) = inflight.remove(&id).expect("classified a moment ago");
							let failed = m._type == Some(MessageType::Error);
							let value = m.value.unwrap_or_default();
							// The entry exchange is over once the offer comes back empty
							// or the cargo lands; either way, the freshness exchange runs
							// next, once, on the same socket.
							let mut entries_done = false;
							match pending {
								Pending::UnionPickup => {
									picked_up(failed, &value, journal, &mut union_dataset);
									// Deliver: everything we now hold, post-pickup. The
									// dataset name is the node's own, learned from the
									// pickup — or "", which the node ignores.
									let offer = Offer {
										dataset: union_dataset.clone(),
										held: journal.held(),
									};
									let value =
										serde_json::to_string(&offer).expect("an offer serializes");
									if !send!(
										SocketMessage {
											resource: UNION_OFFER.into(),
											value: Some(value),
											..Default::default()
										},
										Pending::UnionOffer
									) {
										return Exit::Reconnect { now: false };
									}
								},
								Pending::UnionOffer => {
									if let Some(cargo) =
										offered(failed, &value, journal, &union_dataset)
									{
										let value =
											serde_json::to_string(&cargo).expect("a cargo serializes");
										if !send!(
											SocketMessage {
												resource: UNION_CARGO.into(),
												value: Some(value),
												..Default::default()
											},
											Pending::UnionCargo
										) {
											return Exit::Reconnect { now: false };
										}
									} else {
										entries_done = true;
									}
								},
								Pending::UnionCargo => {
									delivered(failed, &value, journal);
									entries_done = true;
								},
								Pending::UnionRegisters => {
									let news = registered(
										failed,
										&value,
										journal,
										pocket.as_mut(),
										&union_dataset,
									);
									publish_pending(journal, ev_tx);
									if let Some(fresh) = news.token {
										// The core starts using it now; the app hears about it
										// and persists it. The cookie rides the handshake, so a
										// fresh one means a fresh connection — the carried
										// payloads still in the pocket ride the next session.
										*token = Some(fresh.clone());
										ev_tx.send(Event::Token(fresh)).ok();
										return Exit::Reconnect { now: true };
									}
									if let Some(blobs) = news.blobs {
										let value =
											serde_json::to_string(&blobs).expect("a bundle serializes");
										if !send!(
											SocketMessage {
												resource: UNION_BLOBS.into(),
												value: Some(value),
												..Default::default()
											},
											Pending::UnionBlobs
										) {
											return Exit::Reconnect { now: false };
										}
									}
								},
								Pending::UnionBlobs => blobs_taken(failed, &value, pocket.as_mut()),
								_ => unreachable!("only the union legs classify"),
							}
							// The freshness exchange, once per connect, after the entries
							// have gone home. It rides only where a pocket exists and only
							// as somebody — registers are family facts, not lobby reading.
							if entries_done && !registers_started && !signed_out {
								if let Some(pocket) = pocket.as_mut() {
									registers_started = true;
									let bundle =
										registers_handout(pocket, journal, token.as_deref(), &host);
									let value =
										serde_json::to_string(&bundle).expect("a bundle serializes");
									if !send!(
										SocketMessage {
											resource: UNION_REGISTERS.into(),
											value: Some(value),
											..Default::default()
										},
										Pending::UnionRegisters
									) {
										return Exit::Reconnect { now: false };
									}
								}
							}
						} else {
							let was_probing = probing;
							if let Some(exit) = on_message(
								m,
								journal,
								&mut inflight,
								&mut signed_out,
								&mut probing,
								&mut draining,
								ev_tx,
							) {
								return exit;
							}
							// The whoami answer: as nobody, ask the door for a fresh
							// session before saying so; as somebody near the cliff,
							// ask now rather than at noon.
							if was_probing && !probing {
								let now = now_secs();
								let asking = signed_out
									|| token.as_deref().is_some_and(|t| due(t, now));
								if asking && !renewing && renewal.may_ask() {
									renewing = renewal.ask(cfg, journal, token.as_deref(), renew_tx);
								}
								if signed_out {
									// An ask already out — this session's or a past one whose
									// answer is still on its way — is not yet a signed-out
									// person: wait for the door before saying so.
									if renewal.awaiting() {
										signed_out_untold = true;
									} else {
										warn!("The node doesn't know us; waiting for a login.");
										ev_tx.send(Event::Status(Status::SignedOut)).ok();
									}
								} else {
									renewal.told = false;
								}
							}
						}
					}
				}
				c = cmd_rx.recv() => match c {
					None | Some(Command::Shutdown) => return Exit::Shutdown,
					Some(Command::SetToken(v)) => {
						*token = v;
						// The cookie rides the handshake, so a new one means a
						// new connection
						return Exit::Reconnect { now: true };
					},
					// A poke is the app coming back from a freeze. A wire silent
					// past two node pings is dead — waiting for TCP to give up
					// would read "Online" for minutes — so cut it now. Otherwise
					// the next ping/sweep proves the wire, nothing to add.
					Some(Command::Poke) => {
						if last_received.elapsed() > WIRE_SILENT {
							return Exit::Reconnect { now: true };
						}
					},
					Some(Command::Write { resource, value, base }) => {
						queue(journal, &resource, &value, base.as_deref(), ev_tx).ok();
						draining = !signed_out && !probing;
					},
					Some(Command::WriteJournaled {
						resource,
						value,
						base,
						reply,
					}) => {
						let queued = queue(journal, &resource, &value, base.as_deref(), ev_tx);
						draining = queued.is_ok() && !signed_out && !probing;
						reply.send(queued).ok();
					},
					Some(Command::Upload { bytes, mime, reply }) => {
						let queued = queue_upload(journal, uploads, &bytes, &mime, ev_tx);
						draining = queued.is_ok() && !signed_out && !probing;
						reply.send(queued).ok();
					},
					Some(Command::Request { resource, value, reply }) => {
						if signed_out {
							reply.send(Err("Signed out".into())).ok();
						} else if !send!(
							SocketMessage { resource, value, ..Default::default() },
							Pending::Read(reply)
						) {
							return Exit::Reconnect { now: false };
						}
					},
				},
				// Nothing may latch: time out stale replies, and keep the
				// proxy connection alive between them. A read's deadline is the
				// UI's, not the drain's — see [`READ_TIMEOUT`].
				_ = sweep_at.tick() => {
					let stale: Vec<usize> = inflight
						.iter()
						.filter(|(_, (pending, at))| {
							let limit = if matches!(pending, Pending::Read(_)) {
								READ_TIMEOUT
							} else {
								REPLY_TIMEOUT
							};
							at.elapsed() > limit
						})
						.map(|(id, _)| *id)
						.collect();
					for id in stale {
						if let Some((pending, _)) = inflight.remove(&id) {
							if timed_out(pending, journal, &mut draining) {
								// The drain is gated on the whoami answer; a probe that
								// never answers would hold the queue forever, so the
								// session is dead — reconnect and probe again.
								return Exit::Reconnect { now: false };
							}
						}
					}
					// Our ping only proves the send half; a wire silent past two
					// node pings is already gone
					if last_received.elapsed() > WIRE_SILENT {
						return Exit::Reconnect { now: true };
					}
					// The renewal's clock: a session that reached its cliff while
					// connected asks here, and a refused one asks again later. Only
					// while a token is held — signed out on purpose (a logout) is a
					// session the key must not quietly undo.
					if cfg.primary && !probing && !renewing && !renewal.awaiting() && renewal.may_ask()
					{
						let now = now_secs();
						if token.as_deref().is_some_and(|t| signed_out || due(t, now)) {
							renewing = renewal.ask(cfg, journal, token.as_deref(), renew_tx);
						}
					}
					if last_ping.elapsed() >= PING_EVERY {
						last_ping = Instant::now();
						if tx.send(Message::Ping(vec![50u8].into())).await.is_err() {
							return Exit::Reconnect { now: false };
						}
					}
			}
			Some((op, resource, posted)) = up_rx.recv() => {
				uploading = false;
				on_posted(op, resource, posted, journal, uploads, ev_tx);
				// The next photo (and anything the socket skipped meanwhile)
				draining = !signed_out && !probing;
			}
			Some(answer) = renew_rx.recv() => {
				renewing = false;
				match answer {
					Ok(fresh) => {
						info!("The session was renewed. Nobody did anything.");
						renewal.renewed();
						// The core starts using it now; the app hears about it and
						// persists it. The cookie rides the handshake, so a fresh one
						// means a fresh connection.
						*token = Some(fresh.clone());
						ev_tx.send(Event::Token(fresh)).ok();
						return Exit::Reconnect { now: true };
					},
					Err(reason) => {
						renewal.failed(&reason, signed_out);
						if signed_out_untold {
							signed_out_untold = false;
							ev_tx.send(Event::Status(Status::SignedOut)).ok();
						}
					},
				}
			}
		}
	}
}

/// Hands a spooled upload to the uploader, on a task of its own.
///
/// `Err` is a reason the entry can't be posted at all — no uploader, an
/// unreadable entry, bytes that are gone — and the caller says so out
/// loud rather than retrying it forever.
fn start_upload(
	entry: &Entry,
	uploads: Option<&Uploads>,
	token: Option<&str>,
	up_tx: &mpsc::UnboundedSender<(String, String, Posted)>,
) -> Result<(), String> {
	let uploads = uploads.ok_or("this core doesn't carry uploads")?;
	let upload = Upload::of(entry).ok_or("the journal entry isn't a readable upload")?;
	let path = uploads.spool.path(&upload);
	if !path.exists() {
		return Err(format!("the spooled file '{}' is gone", path.display()));
	}
	// Read before we write it: this is what tells the *next* attempt that
	// the answer to the last one was lost rather than never asked for.
	let retry = uploads.spool.attempted(&upload);
	uploads
		.spool
		.attempt(&upload)
		.map_err(|err| format!("couldn't record the attempt: {err}"))?;

	let uploader = uploads.uploader.clone();
	let token = token.map(str::to_owned);
	let op = entry.op.clone();
	let resource = entry.resource.clone();
	let up_tx = up_tx.clone();
	debug!("Posting {resource} ({} bytes, retry={retry}).", upload.size);
	tokio::spawn(async move {
		let posted = uploader.post(token, upload, path, op.clone()).await;
		// media answers a deduped POST exactly as it answers a stored one,
		// so what makes this a *duplicate* is our own record of having
		// asked before — the node can't tell us something it doesn't know.
		let posted = match posted {
			Posted::Landed { id, duplicate, seq } => Posted::Landed {
				id,
				duplicate: duplicate || retry,
				seq,
			},
			other => other,
		};
		up_tx.send((op, resource, posted)).ok();
	});
	Ok(())
}

/// What the node said about a posted upload.
fn on_posted(
	op: String,
	resource: String,
	posted: Posted,
	journal: &mut Journal,
	uploads: Option<&Uploads>,
	ev_tx: &mpsc::UnboundedSender<Event>,
) {
	match posted {
		Posted::Landed { id, duplicate, seq } => {
			let outcome = if duplicate {
				Outcome::Duplicate
			} else {
				Outcome::Created
			};
			let acked = match journal.ack(&op, outcome, seq) {
				Ok(v) => v,
				Err(err) => {
					error!("Couldn't clear upload {op} from the journal: {err}");
					JournalAcked::Unknown
				},
			};
			info!("{resource} is home as {id:?} ({outcome:?}).");
			if acked.left_the_queue() {
				ev_tx
					.send(Event::Acked {
						op,
						resource: resource.clone(),
						outcome,
						id,
						conflict_id: None,
					})
					.ok();
				publish_pending(journal, ev_tx);
			}
			// Only now, and only for what has finished leaving
			sweep(journal, uploads);
		},
		Posted::Refused(reason) => {
			warn!("The node refused {resource}: {reason}. It stays queued.");
			ev_tx
				.send(Event::Refused {
					op,
					resource,
					reason,
				})
				.ok();
		},
		// Marked sent, so the drain moves on; the reconnect un-marks it and
		// the op goes again. `by_hash` is what makes that free.
		Posted::Unreachable(reason) => {
			info!("{resource} didn't get through ({reason}); it stays queued.");
		},
	}
}

/// A reply that never came. A journaled write becomes eligible again and
/// the drain re-arms — the op id is what makes the re-send safe. `true`
/// for the whoami probe: the drain is gated on that answer, so the caller
/// must end the session.
fn timed_out(pending: Pending, journal: &mut Journal, draining: &mut bool) -> bool {
	match pending {
		Pending::Read(reply) => {
			reply.send(Err("Request timed out".into())).ok();
		},
		// Waiting for a reconnect to un-mark it would strand the write for
		// as long as the wire stays healthy — a sub-45s stall, a flap whose
		// clear halves keep the node's pings flowing — so it goes again on
		// this session. A late reply can't double-apply: its id left
		// `inflight` just now, and the owner's op-id dedupe answers the
		// re-send with `duplicate`.
		Pending::Op { op, resource } => {
			warn!("No reply for op {op} on {resource}; it goes again.");
			journal.clear_sent(&op);
			*draining = true;
		},
		Pending::Whoami => {
			warn!("The node didn't say who we are.");
			return true;
		},
		Pending::SealedSeq => warn!("The node didn't say how far it has sealed."),
		Pending::UnionPickup
		| Pending::UnionOffer
		| Pending::UnionCargo
		| Pending::UnionRegisters
		| Pending::UnionBlobs => {
			warn!(
				"[union] A leg of the campsite exchange never answered; the next \
				 connect re-runs it, and whatever the owner applied meanwhile reads \
				 as `known`."
			);
		},
	}
	false
}

/// `Some(exit)` when this message ends the session. The whoami answer
/// flips `probing` off and, as somebody, `draining` on — the select loop
/// re-reads the flag each pass, so that is all it takes to start.
fn on_message(
	m: SocketMessage,
	journal: &mut Journal,
	inflight: &mut HashMap<usize, (Pending, Instant)>,
	signed_out: &mut bool,
	probing: &mut bool,
	draining: &mut bool,
	ev_tx: &mpsc::UnboundedSender<Event>,
) -> Option<Exit> {
	let Some((pending, _)) = m.id.and_then(|id| inflight.remove(&id)) else {
		// The node sealed. Whatever the tail was waiting on at or below
		// that sequence is durable; the app hears it as a plain message, so
		// a widget can say "sealed n s ago" without a protocol of its own.
		if m.resource == SEALED {
			if let Some(v) = m.value.as_deref() {
				on_sealed(v, journal, ev_tx);
			}
		}
		// A broadcast, or a reply nobody's holding: the app decides
		ev_tx.send(Event::Message(m)).ok();
		return None;
	};
	let failed = m._type == Some(MessageType::Error);
	let value = m.value.unwrap_or_default();

	match pending {
		// The session answers union replies itself, where the socket is — one
		// landing here would be a leg nobody sent.
		Pending::UnionPickup
		| Pending::UnionOffer
		| Pending::UnionCargo
		| Pending::UnionRegisters
		| Pending::UnionBlobs => {},
		Pending::Read(reply) => {
			reply
				.send(if failed {
					Err(unquote(&value))
				} else {
					Ok(Some(value))
				})
				.ok();
		},
		Pending::SealedSeq => {
			if !failed {
				on_sealed(&value, journal, ev_tx);
			}
			// The app sees this one too, so it starts with a value rather
			// than waiting for the next seal
			ev_tx
				.send(Event::Message(SocketMessage {
					resource: SEALED.into(),
					value: Some(value),
					..Default::default()
				}))
				.ok();
		},
		Pending::Whoami => {
			*probing = false;
			// A downgraded cookie: we're talking to the node as nobody
			let me = serde_json::from_str::<Whoami>(&value)
				.map(|v| v.user)
				.unwrap_or_default();
			if failed || me == "public" || me.is_empty() {
				// The session says so — after asking the door for a fresh one,
				// since a token that ran out overnight is the usual reason.
				debug!("The node doesn't know us (as '{me}').");
				*signed_out = true;
			} else {
				// The pocket learns its name here: `held()` offers this device's
				// own queue only once the journal knows whose it is.
				journal.name(me);
				// Now the session is honestly online — the connect held this
				// status for the answer, the same way it held the queue.
				ev_tx.send(Event::Status(Status::Online)).ok();
				// The queue held for this answer starts moving
				*draining = true;
			}
		},
		Pending::Op { op, resource } => {
			let reason = unquote(&value);
			if failed {
				// A client-minted id someone else already has. Creates are
				// conflict-free because the client re-mints instead.
				if reason == "IdTaken" {
					remint(&op, &resource, journal, ev_tx, draining);
				} else {
					warn!("The owner refused op {op} on {resource}: {reason}");
					ev_tx
						.send(Event::Refused {
							op,
							resource,
							reason,
						})
						.ok();
				}
				return None;
			}
			let Ok(OutcomeReply {
				outcome,
				id,
				conflict_id,
				seq,
				staged,
			}) = serde_json::from_str::<OutcomeReply>(&value)
			else {
				warn!("Couldn't read the outcome of op {op}: '{value}'");
				return None;
			};
			if staged {
				info!(
					"Op {op} on {resource} was taken by a shared stage, not by the \
					 owner: it is held there and replays when they meet. Provisional \
					 until then."
				);
			}
			// Every outcome leaves the queue — a conflict copy *is* the
			// write landing, as a copy. With a sequence it waits in the
			// awaiting-durable tail for the seal that covers it; the grey
			// check fills either way.
			let acked = match journal.ack(&op, outcome, seq) {
				Ok(v) => v,
				Err(err) => {
					error!("Couldn't clear op {op} from the journal: {err}");
					JournalAcked::Unknown
				},
			};
			// A re-drained tail entry is not news: the app was told when it
			// first landed, before the crash
			if acked.left_the_queue() {
				ev_tx
					.send(Event::Acked {
						op,
						resource,
						outcome,
						id,
						conflict_id,
					})
					.ok();
				publish_pending(journal, ev_tx);
			}
		},
	}
	None
}

// ── the pocket: pickup, deliver, land ────────────────────────────────────
//
// The campsite story's client half (`crate::union`), as three journal
// transitions over three answers — no socket in sight, so the session's
// wiring and the tests run the same code, and a fake node is three
// closures over `union`'s pure functions.

/// **Pickup, answered.** Every entry the node held for us lands in the
/// journal through [`Journal::accept`] — the author's proof verbatim, or
/// unsigned when the proof doesn't cover what it rode with (`Log::store`'s
/// rule; this is just its caller). An `Err` is ordinary — a box with
/// nothing to hand us — and the deliver leg still runs: what we carry was
/// never that answer's business.
fn picked_up(failed: bool, value: &str, journal: &mut Journal, dataset: &mut String) {
	if failed {
		info!("[union] Pickup: {}", unquote(value));
		return;
	}
	let cargo: Cargo = match serde_json::from_str(value) {
		Ok(v) => v,
		Err(err) => {
			warn!("[union] Couldn't read the pickup's cargo: {err}");
			return;
		},
	};
	// The node's name for the dataset, not ours — we sent "" because we
	// didn't know it, and the answer is authoritative.
	*dataset = cargo.dataset.clone();
	let mut took = 0;
	for carried in &cargo.entries {
		match journal.accept(&carried.user, &carried.entry) {
			Ok(()) => took += 1,
			Err(err) => warn!(
				"[union] Couldn't hold {}'s write {}: {err}",
				carried.user, carried.entry.op
			),
		}
	}
	if took > 0 {
		info!("[union] Picked up {took} write(s) from '{dataset}'.");
	}
}

/// **Offer, answered.** The `known` half lands first — an op the owner
/// already applied clears with nothing but its id crossing — then the
/// cargo for what it lacks, whole runs in the journal's own order. `None`
/// ends the exchange without a cargo leg: an `Err` (the fenced sentence,
/// say) leaves the journal untouched, and the owner said why in its own
/// words.
fn offered(
	failed: bool,
	value: &str,
	journal: &mut Journal,
	dataset: &str,
) -> Option<Cargo> {
	if failed {
		info!(
			"[union] The node wouldn't take the offer: {}",
			unquote(value)
		);
		return None;
	}
	let want: Want = match serde_json::from_str(value) {
		Ok(v) => v,
		Err(err) => {
			warn!("[union] Couldn't read the node's want: {err}");
			return None;
		},
	};
	match journal.landed(&want.known) {
		Ok(0) => {},
		Ok(gone) => info!("[union] {gone} write(s) the owner already had cleared for free."),
		Err(err) => error!("[union] Couldn't clear what the owner already had: {err}"),
	}
	let entries = journal.cargo(&want.want);
	if entries.is_empty() {
		return None;
	}
	Some(Cargo {
		dataset: dataset.to_owned(),
		entries,
	})
}

/// **Cargo, answered.** Every landing with an outcome clears its entry; a
/// refusal (`outcome: None`) clears nothing — a wedged entry stays visible
/// in `carried_count`, never silently dropped. An `Err` here leaves the
/// journal exactly as it was: the entries are still held, the next connect
/// offers them again, and the owner's dedupe answers `known` for any that
/// did land.
fn delivered(failed: bool, value: &str, journal: &mut Journal) {
	if failed {
		warn!("[union] The cargo was refused: {}", unquote(value));
		return;
	}
	let landings: Landings = match serde_json::from_str(value) {
		Ok(v) => v,
		Err(err) => {
			warn!("[union] Couldn't read the landings: {err}");
			return;
		},
	};
	match journal.land(&landings.landings) {
		Ok(0) => {},
		Ok(cleared) => info!("[union] Delivered; {cleared} write(s) left the journal."),
		Err(err) => error!("[union] Couldn't land the answers: {err}"),
	}
}

// ── the freshness exchange: registers, envelopes, payload bytes ───────

/// **What this pocket says on this connection** — its whole handout, plus
/// a mint-request when this device's own session is close to its cliff
/// (D7). Asked once per connect, after the entries have gone home.
fn registers_handout(
	pocket: &mut Pocket,
	journal: &Journal,
	token: Option<&str>,
	host: &str,
) -> Bundle {
	let now = now_secs();
	pocket.sweep(now);
	// The refresh request, minted *before* the cliff: it needs a working
	// socket to ride out on, so a token allowed to expire first has missed
	// its window. Signed by this device, addressed back to this device.
	if let (Some(me), Some(key), Some(token)) = (journal.me(), journal.device_key(), token)
	{
		if due(token, now) && !host.is_empty() && !pocket.asking(key.public(), now) {
			let request = MintRequest::new(me, host, key, now, REFRESH_WINDOW_SECS);
			info!(
				"This session is near its cliff; asking for a fresh one ({}). The \
				 request rides any pocket that gets near auth's pen.",
				request.id
			);
			pocket.ask(request).ok();
		}
	}
	pocket.handout(now)
}

/// What [`registered`] found in the node's answer.
#[derive(Default)]
struct Registered {
	/// A fresh session, unsealed from an envelope addressed to this device.
	token: Option<String>,
	/// The carried payload bytes the node's want list asked for — the blobs
	/// leg's body, when there is one.
	blobs: Option<Bundle>,
}

/// **The node's bundle, absorbed.** Registers and the small stuff into the
/// pocket; the heads that name this journal's dataset also clear it — the
/// owner's applied-set and seal, arriving on this authenticated socket the
/// same way a plain ack does; envelopes addressed to this device open, and
/// the receipt rides from here on.
fn registered(
	failed: bool,
	value: &str,
	journal: &mut Journal,
	pocket: Option<&mut Pocket>,
	dataset: &str,
) -> Registered {
	let mut news = Registered::default();
	let Some(pocket) = pocket else {
		return news;
	};
	if failed {
		info!("[union] Registers: {}", unquote(value));
		return news;
	}
	let bundle: Bundle = match serde_json::from_str(value) {
		Ok(v) => v,
		Err(err) => {
			warn!("[union] Couldn't read the node's bundle: {err}");
			return news;
		},
	};
	let now = now_secs();
	if let Err(err) = pocket.absorb(&bundle, now) {
		error!("[union] Couldn't pocket the node's bundle: {err}");
	}
	// A head for *our* dataset is an ack: what its pen applied clears the
	// queue, and its seal retires the tail — same trust as the socket's own
	// acks, because this socket authenticated the node that handed it over.
	for head in &bundle.heads {
		if pocket::head_dataset(head) != Some(dataset) {
			continue;
		}
		let applied: Vec<Held> = pocket::head_applied(head)
			.into_iter()
			.map(|(user, op)| Held::new(user, op))
			.collect();
		match journal.landed(&applied) {
			Ok(0) => {},
			Ok(gone) => {
				info!("[union] A carried head cleared {gone} write(s). Nobody had to ask.")
			},
			Err(err) => error!("[union] Couldn't clear against a carried head: {err}"),
		}
		if let Some(seq) = pocket::head_seq(head) {
			journal.sealed(seq).ok();
		}
	}
	// Envelopes addressed to this device open here and nowhere else.
	if let Some(key) = journal.device_key().cloned() {
		for (id, kind, plain) in pocket.open_mine(&key, now) {
			match (kind.as_str(), String::from_utf8(plain)) {
				("token", Ok(fresh)) => {
					info!("A fresh session arrived by pocket ({id}). Nobody did anything.");
					news.token = Some(fresh);
				},
				(kind, _) => warn!("An envelope of a kind this build doesn't know: {kind}"),
			}
		}
	}
	// The payload leg, want-driven: only what this node said it lacks, of
	// what this pocket carries, bounded.
	let blobs = pocket.blobs_for(&bundle.wants, BLOB_CARRY_MAX);
	if !blobs.is_empty() {
		news.blobs = Some(Bundle {
			blobs,
			..Default::default()
		});
	}
	news
}

/// **The blobs leg, answered.** `taken` names what the node now holds, and
/// the pocket stops carrying it.
fn blobs_taken(failed: bool, value: &str, pocket: Option<&mut Pocket>) {
	let Some(pocket) = pocket else {
		return;
	};
	if failed {
		warn!("[union] The blobs leg was refused: {}", unquote(value));
		return;
	}
	let bundle: Bundle = match serde_json::from_str(value) {
		Ok(v) => v,
		Err(err) => {
			warn!("[union] Couldn't read the blobs answer: {err}");
			return;
		},
	};
	if let Err(err) = pocket.absorb(&bundle, now_secs()) {
		error!("[union] Couldn't clear delivered blobs: {err}");
	}
}

// ── renewing at home: the same request a pocket carries, asked at the door ──

/// How far ahead of expiry a session asks for its successor: half its
/// life, at most [`REFRESH_AHEAD_SECS`]. A day-long token asks at noon; a
/// week-long one two days out, as the pocket path always has. A token
/// that doesn't say when it was minted gets the two days.
pub fn refresh_ahead(life: Option<u64>) -> u64 {
	life.map_or(REFRESH_AHEAD_SECS, |life| {
		(life / 2).min(REFRESH_AHEAD_SECS)
	})
}

/// Should this session be asking for a fresh one at `now`? Near its
/// cliff, or past it — an expired token is the most due of all.
pub fn due(token: &str, now: u64) -> bool {
	secret::claims(token)
		.is_some_and(|c| c.exp.saturating_sub(now) < refresh_ahead(c.life()))
}

/// **Asks the home door for a fresh session** (D7 without the pocket):
/// `user`'s, signed by this device, answered with an envelope only this
/// device can open. The token in hand isn't sent — the node knows this key
/// from a login, and that is what vouches — so this works exactly as well
/// the morning after a cliff as the evening before it.
///
/// `Err` is the door's reason in a person's words, or the wire's.
pub async fn refresh(
	cfg: &Config,
	key: &DeviceKey,
	user: &str,
) -> Result<String, String> {
	let (_, host, _) = cfg.address()?;
	let now = now_secs();
	let request = MintRequest::new(
		user,
		&host,
		key,
		now.saturating_sub(REFRESH_SKEW_SECS),
		2 * REFRESH_SKEW_SECS,
	);
	let body = serde_json::to_vec(&request).map_err(|err| err.to_string())?;
	let (status, answer) =
		post_raw(cfg, REFRESH_POST, None, "application/json", &body).await?;
	if status != 200 {
		let reason = answer.trim();
		return Err(if reason.is_empty() {
			format!("{host} wouldn't renew the session ({status})")
		} else {
			reason.to_owned()
		});
	}
	let envelope: Envelope = serde_json::from_str(&answer)
		.map_err(|_| format!("{host} answered with something that isn't a session"))?;
	let plain = envelope
		.unseal(key)
		.ok_or_else(|| format!("{host}'s answer isn't addressed to this device"))?;
	String::from_utf8(plain).map_err(|_| format!("{host}'s session isn't text"))
}

/// What the one token goes by in a data dir. Named here because the
/// renewal below reads it, and a second spelling of "token" would be a
/// second session.
pub const TOKEN_FILE: &str = "token";
/// …and this device's identity key, which is what vouches for a renewal.
pub const DEVICE_KEY_FILE: &str = "device.key";

/// **Asks the door for a fresh session and saves it** — [`refresh`] with
/// the data dir's keys found for you, and the answer written where the
/// next verb will look. No due check: this is for a caller the node has
/// just told its token is done (`crate::media`).
///
/// `Err` is the reason in a person's words, and nothing was written.
pub async fn renew_saved(cfg: &Config, data: &Path) -> Result<String, String> {
	use secret::TokenStore;
	let store = secret::FileToken::new(data.join(TOKEN_FILE));
	let token = store
		.get()
		.ok_or("there's no session here to renew — sign in first")?;
	let user = secret::claims(&token)
		.map(|c| c.user)
		.filter(|u| !u.is_empty())
		.ok_or("that session doesn't say whose it is")?;
	let key = DeviceKey::open(data.join(DEVICE_KEY_FILE))
		.map_err(|err| format!("couldn't read this device's key: {err}"))?;
	let fresh = refresh(cfg, &key, &user).await?;
	store
		.set(&fresh)
		.map_err(|err| format!("couldn't save the new session: {err}"))?;
	Ok(fresh)
}

/// **The token to send with, renewed at the door when it's due** — what a
/// mount's session does on its own ([`due`] → [`refresh`]), for the
/// one-shot verbs and the watcher that have no session running.
///
/// `None` means nobody is signed in here. A renewal that doesn't take
/// leaves the old token in hand — the node is the one who gets to judge
/// it, and a send that then fails says so — and hands `(user, why)` to
/// `on_trouble`, which is where a caller puts its one warm line.
///
/// Safe for two processes over one data dir (a mount and a CLI verb, which
/// is the normal case): both may ask, both get a usable session, and the
/// last writer wins. The token file is written whole and renamed
/// ([`secret::FileToken`]), so a reader sees one session or the other and
/// never half of one.
pub async fn keep_fresh_with(
	cfg: &Config,
	data: &Path,
	on_trouble: impl FnOnce(&str, &str),
) -> Option<String> {
	use secret::TokenStore;
	let token = secret::FileToken::new(data.join(TOKEN_FILE)).get()?;
	if !due(&token, now_secs()) {
		return Some(token);
	}
	match renew_saved(cfg, data).await {
		Ok(fresh) => Some(fresh),
		Err(why) => {
			let user = secret::claims(&token).map(|c| c.user).unwrap_or_default();
			on_trouble(&user, &why);
			Some(token)
		},
	}
}

/// [`keep_fresh_with`], with the trouble logged rather than said out loud
/// — for a caller with nowhere to say it.
pub async fn keep_fresh(cfg: &Config, data: &Path) -> Option<String> {
	keep_fresh_with(cfg, data, |user, why| {
		warn!("Couldn't renew {user}'s session: {why}")
	})
	.await
}

/// The renewal's memory across sessions: when it last asked, and whether
/// the person has been told it isn't working. One line the first time, a
/// debug line after — a mount that can't renew is news once, not every
/// quarter hour.
#[derive(Default)]
struct Renewal {
	asked: Option<Instant>,
	told: bool,
	/// An ask is out and its answer hasn't landed yet. Lives across
	/// reconnects with the rest of `Renewal`, so a socket that dies between
	/// the ask and the door's answer doesn't count as a refusal: the reply
	/// channel outlives the session (owned by `run`, not `session`), so the
	/// answer lands in the next session, and a session that finds the ask
	/// still out stays quiet rather than flashing `SignedOut` (CLIENT-4).
	pending: bool,
}

impl Renewal {
	/// Time to ask again? Never sooner than [`REFRESH_RETRY`] after the last try.
	fn may_ask(&self) -> bool { self.asked.is_none_or(|at| at.elapsed() >= REFRESH_RETRY) }
	/// An ask is out and no answer has come back — through this session or
	/// a past one. While it's true a `public` whoami is not yet a signed-out
	/// person: the token that ran out overnight may be renewing right now.
	fn awaiting(&self) -> bool { self.pending }
	/// Who asks, for whom. `None` when this session can't: no key to sign
	/// with, or a token that doesn't say whose it is.
	fn asker(journal: &Journal, token: Option<&str>) -> Option<(Arc<DeviceKey>, String)> {
		let key = journal.device_key()?.clone();
		let user = journal
			.me()
			.map(str::to_owned)
			.or_else(|| secret::claims(token?).map(|c| c.user))
			.filter(|u| !u.is_empty())?;
		Some((key, user))
	}
	/// Sends the ask, on a task of its own — a renewal must never hold the
	/// socket. `false` when there's nobody to ask as.
	fn ask(
		&mut self,
		cfg: &Config,
		journal: &Journal,
		token: Option<&str>,
		reply: &mpsc::UnboundedSender<Result<String, String>>,
	) -> bool {
		let Some((key, user)) = Self::asker(journal, token) else {
			return false;
		};
		self.asked = Some(Instant::now());
		self.pending = true;
		debug!("Asking {} for a fresh session as {user}.", cfg.node);
		let (cfg, reply) = (cfg.clone(), reply.clone());
		tokio::spawn(async move {
			reply.send(refresh(&cfg, &key, &user).await).ok();
		});
		true
	}
	fn renewed(&mut self) {
		self.asked = None;
		self.told = false;
		self.pending = false;
	}
	/// The door said no, or never answered. Said once out loud.
	fn failed(&mut self, reason: &str, signed_out: bool) {
		self.pending = false;
		let line = if signed_out {
			format!(
				"Signed out — the node wouldn't renew the session: {reason}. Waiting for a login."
			)
		} else {
			format!("Couldn't renew the session ({reason}); trying again later.")
		};
		if self.told {
			debug!("{line}");
		} else {
			self.told = true;
			warn!("{line}");
		}
	}
}

/// The node's sealed sequence, however it arrived: retire whatever it
/// covers. A value we can't read is a node we don't understand, not a
/// reason to drop anybody's tail.
fn on_sealed(value: &str, journal: &mut Journal, ev_tx: &mpsc::UnboundedSender<Event>) {
	let Ok(Some(sealed)) = serde_json::from_str::<Option<Sealed>>(value) else {
		return;
	};
	match journal.sealed(sealed.seq) {
		Ok(0) => {},
		Ok(gone) => {
			debug!("Seal {} made {gone} acked write(s) durable.", sealed.seq);
			publish_pending(journal, ev_tx);
		},
		Err(err) => error!("Couldn't retire the awaiting-durable tail: {err}"),
	}
}

/// Re-queues a create under a freshly minted id
fn remint(
	op: &str,
	resource: &str,
	journal: &mut Journal,
	ev_tx: &mpsc::UnboundedSender<Event>,
	draining: &mut bool,
) {
	let Some(entry) = journal.iter().find(|e| e.op == op).cloned() else {
		return;
	};
	let Some(to) = remint_resource(resource) else {
		warn!("'{resource}' has no id to re-mint.");
		return;
	};
	// `Dropped` carries no sequence on purpose: this op never landed, so
	// no seal will ever cover it
	if let Err(err) = journal
		.push(&to, &entry.value, None)
		.and_then(|_| journal.ack(op, Outcome::Dropped, None).map(|_| ()))
	{
		error!("Couldn't re-mint {resource}: {err}");
		return;
	}
	info!("Re-minted {resource} as {to}.");
	// The re-queued create has to actually go: the refusal that brought us
	// here may have been the drain's last in-flight op, in which case the
	// session isn't draining anymore and nothing else would re-arm it —
	// "re-minted, conflict-free" is only true if the fresh id lands.
	*draining = true;
	ev_tx
		.send(Event::Reminted {
			from: resource.into(),
			to,
		})
		.ok();
	publish_pending(journal, ev_tx);
}

#[derive(Deserialize)]
struct Whoami {
	#[serde(default)]
	user: String,
}

/// Error values arrive as JSON strings; a human wants the string
fn unquote(v: &str) -> String {
	serde_json::from_str::<String>(v).unwrap_or_else(|_| v.to_owned())
}

// Transport: one TLS stack for the socket and for login

/// Either leg, so the websocket doesn't care which one it got
pub(crate) enum Stream {
	Plain(TcpStream),
	Tls(Box<tokio_rustls::client::TlsStream<TcpStream>>),
	/// The test connector's in-memory wire — see [`Config::connector`]
	#[cfg(test)]
	Test(tokio::io::DuplexStream),
}

macro_rules! delegate {
	($self:ident, $inner:ident, $call:expr) => {
		match &mut *$self {
			Stream::Plain($inner) => $call,
			Stream::Tls($inner) => $call,
			#[cfg(test)]
			Stream::Test($inner) => $call,
		}
	};
}

impl AsyncRead for Stream {
	fn poll_read(
		mut self: std::pin::Pin<&mut Self>,
		cx: &mut std::task::Context<'_>,
		buf: &mut tokio::io::ReadBuf<'_>,
	) -> std::task::Poll<std::io::Result<()>> {
		delegate!(self, s, std::pin::Pin::new(s).poll_read(cx, buf))
	}
}
impl AsyncWrite for Stream {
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

/// The one TLS config for everything that dials home: the websocket here,
/// and the app's reqwest (`tls_backend_preconfigured`). WebPKI roots baked
/// in — no platform verifier, which on Android would panic without a JNI
/// init nobody does.
pub fn tls_config() -> Arc<ClientConfig> {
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

async fn open(cfg: &Config) -> Result<Stream, String> {
	let (tls, host, port) = cfg.address()?;
	let tcp = time::timeout(CONNECT_TIMEOUT, TcpStream::connect((host.as_str(), port)))
		.await
		.map_err(|_| format!("{host}:{port} didn't answer"))?
		.map_err(|err| format!("{host}:{port}: {err}"))?;
	tcp.set_nodelay(true).ok();
	if !tls {
		return Ok(Stream::Plain(tcp));
	}
	let name = ServerName::try_from(host.clone())
		.map_err(|_| format!("'{host}' is not a valid server name"))?;
	let stream = TlsConnector::from(tls_config())
		.connect(name, tcp)
		.await
		.map_err(|err| format!("TLS to {host}: {err}"))?;
	Ok(Stream::Tls(Box::new(stream)))
}

pub(crate) async fn connect(
	cfg: &Config,
	token: Option<&str>,
) -> Result<WebSocketStream<Stream>, String> {
	let (tls, host, port) = cfg.address()?;
	let stream = open(cfg).await?;
	let scheme = if tls { "wss" } else { "ws" };
	// A hand-built request is taken as-is: tungstenite only fills these in
	// when it builds the request itself
	let mut req = Request::builder()
		.uri(format!("{scheme}://{host}:{port}{}", cfg.stream))
		.header("Host", format!("{host}:{port}"))
		.header("Connection", "Upgrade")
		.header("Upgrade", "websocket")
		.header("Sec-WebSocket-Version", "13")
		.header("Sec-WebSocket-Key", generate_key());
	// Exactly the cookie nginx/auth expect, on the handshake where a
	// browser would have put it
	if let Some(token) = token {
		req = req.header("Cookie", format!("auth={token}"));
	}
	let req = req
		.body(())
		.map_err(|err| format!("Bad request for {}: {err}", cfg.node))?;
	let (ws, _) = time::timeout(CONNECT_TIMEOUT, client_async(req, stream))
		.await
		.map_err(|_| format!("{} didn't finish the handshake", cfg.node))?
		.map_err(|err| format!("{}: {err}", cfg.node))?;
	Ok(ws)
}

/// Reads a `connection: close` answer to EOF — the way every helper here
/// does, no content-length or chunked parsing to get wrong — giving up
/// once the wire stays quiet for `idle`. A stalled peer is an error the
/// caller can act on, never a wait it can't.
async fn read_answer(
	stream: &mut Stream,
	raw: &mut Vec<u8>,
	host: &str,
	idle: Duration,
) -> Result<(), String> {
	let mut chunk = [0u8; 16 * 1024];
	loop {
		let n = match time::timeout(idle, stream.read(&mut chunk)).await {
			Ok(Ok(0)) => return Ok(()),
			Ok(Ok(n)) => n,
			Ok(Err(err)) => return Err(format!("Couldn't read {host}'s answer: {err}")),
			Err(_) => {
				return Err(format!(
					"{host} went quiet for {}s without finishing its answer",
					idle.as_secs()
				));
			},
		};
		raw.extend_from_slice(&chunk[..n]);
	}
}

/// Logs in over HTTPS and returns the `auth` token.
///
/// Deliberately a hand-rolled request: one TLS stack for the whole core
/// keeps the app's dependency tree (and its Android build) honest, and
/// the cookie has to be handled exactly, not approximately.
pub async fn login(cfg: &Config, user: &str, pass: &str) -> Result<String, String> {
	let (_, host, port) = cfg.address()?;
	let mut stream = open(cfg).await?;
	let body = serde_json::json!({"user": user, "pass": pass}).to_string();
	let req = format!(
		"POST /login HTTP/1.1\r\nHost: {host}:{port}\r\ncontent-type: application/json\r\n\
		 content-length: {}\r\nconnection: close\r\n\r\n{body}",
		body.len()
	);
	stream
		.write_all(req.as_bytes())
		.await
		.map_err(|err| format!("Couldn't ask {host} to log us in: {err}"))?;
	stream.flush().await.ok();

	// `connection: close` means read to EOF: no content-length or chunked
	// parsing to get wrong
	let mut raw = Vec::new();
	read_answer(&mut stream, &mut raw, &host, READ_IDLE).await?;
	let text = String::from_utf8_lossy(&raw);
	let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
	let status = head
		.lines()
		.next()
		.and_then(|l| l.split_whitespace().nth(1))
		.and_then(|c| c.parse::<u16>().ok())
		.ok_or_else(|| format!("{host} didn't answer with HTTP"))?;
	if status != 200 {
		let reason = body.trim();
		return Err(if reason.is_empty() {
			format!("Login failed ({status})")
		} else {
			format!("Login failed ({status}): {reason}")
		});
	}
	auth_cookie(head).ok_or_else(|| "Login gave us no token".to_owned())
}

/// One DELETE with a JSON body, hand-rolled the way [`login`] is and for
/// the same reason: one TLS stack for the whole core. dacru's true delete
/// (`rm` at the mount root) rides here — the one write the journal
/// doesn't express, sent the same way the app would send it.
pub async fn delete_json(
	cfg: &Config,
	endpoint: &str,
	token: Option<&str>,
	body: &str,
) -> Result<(u16, String), String> {
	let (_, host, port) = cfg.address()?;
	let mut stream = open(cfg).await?;
	let mut head = format!(
		"DELETE {endpoint} HTTP/1.1\r\nHost: {host}:{port}\r\ncontent-type: application/json\r\n\
		 content-length: {}\r\nconnection: close\r\n",
		body.len()
	);
	if let Some(token) = token {
		head.push_str(&format!("cookie: auth={token}\r\n"));
	}
	head.push_str("\r\n");
	stream
		.write_all(head.as_bytes())
		.await
		.map_err(|err| format!("Couldn't ask {host} to delete: {err}"))?;
	stream
		.write_all(body.as_bytes())
		.await
		.map_err(|err| format!("The request to {host} stopped partway: {err}"))?;
	stream.flush().await.ok();

	// `connection: close` means read to EOF, as login does
	let mut raw = Vec::new();
	read_answer(&mut stream, &mut raw, &host, READ_IDLE).await?;
	let text = String::from_utf8_lossy(&raw);
	let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
	let status = head
		.lines()
		.next()
		.and_then(|l| l.split_whitespace().nth(1))
		.and_then(|c| c.parse::<u16>().ok())
		.ok_or_else(|| format!("{host} didn't answer with HTTP"))?;
	Ok((status, body.trim().to_string()))
}

/// **A refusal in the node's own words**: what it said, with the status in
/// front of it — and just the status when it said nothing. Every door in
/// this crate hands its `Err` back through here, so a person sees one
/// shape whichever one they knocked on.
pub fn reason(status: u16, body: &str) -> String {
	let body = body.trim();
	if body.is_empty() {
		format!("the node answered {status}")
	} else {
		format!("{status}: {body}")
	}
}

/// One GET whose answer is JSON: 2xx parses as `T`, a not-found is `None`,
/// anything else is the node's [`reason`].
///
/// Two shapes of not-found, because a node has two ways of not having
/// something for you: its own 404, and chunk's `403 NotFound` — an id that
/// exists but that this session has no window on. Neither is an error to
/// carry up; both mean "not here for you".
pub async fn get_json<T: for<'de> Deserialize<'de>>(
	cfg: &Config,
	endpoint: &str,
	token: Option<&str>,
) -> Result<Option<T>, String> {
	let (status, body) = get_raw(cfg, endpoint, token).await?;
	let text = String::from_utf8_lossy(&body);
	if status == 404 || (status == 403 && text.contains("NotFound")) {
		return Ok(None);
	}
	if !(200..300).contains(&status) {
		return Err(reason(status, &text));
	}
	serde_json::from_str(&text)
		.map(Some)
		.map_err(|_| "the node's answer didn't make sense".into())
}

/// One POST with nothing to say — the doors that *do* something rather
/// than take something. 2xx is done; anything else is the node's
/// [`reason`].
pub async fn post_empty(
	cfg: &Config,
	endpoint: &str,
	token: Option<&str>,
) -> Result<(), String> {
	let (status, body) = post_raw(cfg, endpoint, token, "application/json", b"").await?;
	if (200..300).contains(&status) {
		return Ok(());
	}
	Err(reason(status, &body))
}

/// Pulls `auth=<token>` out of the response's Set-Cookie lines
fn auth_cookie(head: &str) -> Option<String> {
	head
		.lines()
		.filter_map(|l| l.split_once(':'))
		.filter(|(k, _)| k.trim().eq_ignore_ascii_case("set-cookie"))
		.filter_map(|(_, v)| v.trim().strip_prefix("auth=").map(|v| v.to_owned()))
		.map(|v| v.split(';').next().unwrap_or_default().trim().to_owned())
		.find(|v| !v.is_empty())
}

/// Where media takes an upload on a monolithic node
pub const MEDIA_POST: &str = "/kurji/kurji";

/// Posts spooled uploads to the node over the same hand-rolled HTTP
/// [`login`] uses, and for the same reason: one TLS stack for the whole
/// core, and no HTTP client in a crate that has to build for a phone.
///
/// The app does **not** use this — it already owns the bridge's transport
/// (cookie capture, node resolution, its own timeouts) and hands the core
/// an [`Uploader`] built on that. This exists so the headless core is
/// whole, which is what `test_e2e` drives.
pub struct NodeUploader {
	cfg: Config,
	/// The upload endpoint, e.g. [`MEDIA_POST`]
	path: String,
}

impl NodeUploader {
	pub fn new(cfg: Config, path: impl Into<String>) -> Self {
		Self {
			cfg,
			path: path.into(),
		}
	}
}

impl Uploader for NodeUploader {
	fn post(
		&self,
		token: Option<String>,
		upload: Upload,
		path: PathBuf,
		op: String,
	) -> Pin<Box<dyn Future<Output = Posted> + Send>> {
		let cfg = self.cfg.clone();
		let endpoint = self.path.clone();
		Box::pin(async move {
			// The recorded size becomes the content-length the wire promises,
			// so it's held against the file first: one that changed since it
			// was queued is refused whole, never sent torn. (A recorded 0 is
			// an entry from before sizes were kept — nothing to hold it to.)
			let len = match std::fs::metadata(&path) {
				Ok(m) => m.len(),
				Err(err) => {
					return Posted::Refused(format!("Couldn't read the spooled file: {err}"));
				},
			};
			if upload.size > 0 && len != upload.size {
				return Posted::Refused(format!(
					"The file changed size while it waited ({} bytes when queued, {len} now).",
					upload.size
				));
			}
			let mime = if upload.mime.is_empty() {
				"application/octet-stream".into()
			} else {
				upload.mime
			};
			// Streamed off disk — a spooled photo or dacru's repo bundle is
			// never whole in memory. `x-talebox-op` carries the journal's op
			// id, so a retry is one request end to end in the node's log;
			// media dedups on content, not on this.
			let file = [Segment::File {
				path,
				offset: 0,
				len,
			}];
			let patience = upload_timeout(len as usize);
			match time::timeout(
				patience,
				send_body(
					&cfg,
					"POST",
					&endpoint,
					token.as_deref(),
					&mime,
					&[("x-talebox-op", &op)],
					Body::Segments(&file),
				),
			)
			.await
			{
				Ok(Ok((status, body))) => Posted::from_http(status, &body),
				Ok(Err(reason)) => Posted::Unreachable(reason),
				// A freeze mid-POST leaves the read blocked forever otherwise,
				// and the photo queue behind it
				Err(_) => Posted::Unreachable("The upload took too long; will retry.".into()),
			}
		})
	}
}

/// How long a POST of `len` bytes gets before it's called unreachable:
/// a floor for the handshake plus time at a rate any live uplink beats
/// (a second per 32 KiB). `batch` paces its requests by the same clock.
pub fn upload_timeout(len: usize) -> Duration {
	Duration::from_secs(30 + (len / (32 * 1024)) as u64)
}

/// One POST with a caller-supplied content-type, hand-rolled the way
/// [`login`] is and for the same reason: one TLS stack for the whole core,
/// and no HTTP client in a crate that has to build for a phone. The ingest
/// doors (`crate::batch`) ride here.
pub async fn post_raw(
	cfg: &Config,
	endpoint: &str,
	token: Option<&str>,
	content_type: &str,
	body: &[u8],
) -> Result<(u16, String), String> {
	post_raw_with(cfg, endpoint, token, content_type, &[], body).await
}

/// [`post_raw`] with extra request headers — the ingest doors' run stamp
/// (`crate::batch::X_BATCH`) rides here. Names and values go on the wire
/// as given, so they must be header-clean: no CR or LF.
pub async fn post_raw_with(
	cfg: &Config,
	endpoint: &str,
	token: Option<&str>,
	content_type: &str,
	headers: &[(&str, &str)],
	body: &[u8],
) -> Result<(u16, String), String> {
	send_raw(cfg, "POST", endpoint, token, content_type, headers, body).await
}

/// [`post_raw_with`] with the verb spelled out. Everything the ingest side
/// asks for is a POST but one: kurji's record patch (`PATCH /kurji/<id>`,
/// the date ladder's hand-set rung, which the Takeout import writes). A
/// second hand-rolled request would be a second place to get HTTP wrong.
pub async fn send_raw(
	cfg: &Config,
	method: &str,
	endpoint: &str,
	token: Option<&str>,
	content_type: &str,
	headers: &[(&str, &str)],
	body: &[u8],
) -> Result<(u16, String), String> {
	send_body(
		cfg,
		method,
		endpoint,
		token,
		content_type,
		headers,
		Body::Bytes(body),
	)
	.await
}

/// What one request can put on the wire: bytes in hand, or [`Segment`]s —
/// framing in hand, file ranges copied off disk through a bounded buffer
/// ([`STREAM_BUF`]) — so a body is never whole in memory. Both are borrows
/// a retry can replay: the files are re-read each attempt, not held.
#[derive(Clone, Copy)]
pub(crate) enum Body<'a> {
	Bytes(&'a [u8]),
	Segments(&'a [Segment]),
}

impl Body<'_> {
	/// The exact content-length, known before any file is read — segment
	/// lengths answer from the plan, not the disk
	pub(crate) fn len(&self) -> u64 {
		match self {
			Body::Bytes(b) => b.len() as u64,
			Body::Segments(s) => s.iter().map(Segment::len).sum(),
		}
	}
}

/// The streamed lanes' buffer: file bytes cross in steps this size, so a
/// 128 MiB batch costs 256 KiB of RAM instead of two copies of itself.
const STREAM_BUF: usize = 256 * 1024;

/// The one request writer under [`send_raw`] and [`NodeUploader`]: the
/// head with an exact content-length, then the body — in hand, or copied
/// off disk in [`STREAM_BUF`] steps. Before the head goes out, every file
/// range is checked to still cover its plan: a stale plan refuses cleanly
/// here rather than tearing a request the node has already started
/// reading. (A file that shrinks *mid-copy* still tears one — its length
/// was already promised — and the next attempt's check answers that.)
pub(crate) async fn send_body(
	cfg: &Config,
	method: &str,
	endpoint: &str,
	token: Option<&str>,
	content_type: &str,
	headers: &[(&str, &str)],
	body: Body<'_>,
) -> Result<(u16, String), String> {
	let (_, host, port) = cfg.address()?;
	if let Body::Segments(segments) = body {
		for seg in segments {
			if let Segment::File { path, offset, len } = seg {
				let have = std::fs::metadata(path)
					.map_err(|err| format!("Couldn't read {}: {err}", path.display()))?
					.len();
				if offset + len > have {
					return Err(format!(
						"{} changed size since it was hashed",
						path.display()
					));
				}
			}
		}
	}
	let mut stream = open(cfg).await?;
	let mut head = format!(
		"{method} {endpoint} HTTP/1.1\r\nHost: {host}:{port}\r\ncontent-type: {content_type}\r\n\
		 content-length: {}\r\nconnection: close\r\n",
		body.len()
	);
	if let Some(token) = token {
		head.push_str(&format!("cookie: auth={token}\r\n"));
	}
	for (name, value) in headers {
		head.push_str(&format!("{name}: {value}\r\n"));
	}
	head.push_str("\r\n");
	stream
		.write_all(head.as_bytes())
		.await
		.map_err(|err| format!("Couldn't ask {host} to take the request: {err}"))?;
	let stopped = |err| format!("The request to {host} stopped partway: {err}");
	match body {
		Body::Bytes(bytes) => stream.write_all(bytes).await.map_err(stopped)?,
		Body::Segments(segments) => {
			let mut buf = vec![0u8; STREAM_BUF];
			for seg in segments {
				match seg {
					Segment::Bytes(bytes) => stream.write_all(bytes).await.map_err(stopped)?,
					Segment::File { path, offset, len } => {
						use std::io::{Read, Seek, SeekFrom};
						let cant = |err| format!("Couldn't read {}: {err}", path.display());
						let mut file = std::fs::File::open(path).map_err(cant)?;
						file.seek(SeekFrom::Start(*offset)).map_err(cant)?;
						let mut left = *len;
						while left > 0 {
							let want = left.min(STREAM_BUF as u64) as usize;
							let n = file.read(&mut buf[..want]).map_err(cant)?;
							if n == 0 {
								return Err(format!("{} shrank while it was being sent", path.display()));
							}
							stream.write_all(&buf[..n]).await.map_err(stopped)?;
							left -= n as u64;
						}
					},
				}
			}
		},
	}
	stream.flush().await.ok();

	// `connection: close` means read to EOF, as login does
	let mut raw = Vec::new();
	read_answer(&mut stream, &mut raw, &host, READ_IDLE).await?;
	let text = String::from_utf8_lossy(&raw);
	let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
	let status = head
		.lines()
		.next()
		.and_then(|l| l.split_whitespace().nth(1))
		.and_then(|c| c.parse::<u16>().ok())
		.ok_or_else(|| format!("{host} didn't answer with HTTP"))?;
	Ok((status, body.to_owned()))
}

/// One GET, hand-rolled the way [`login`] is and for the same reason: one
/// TLS stack for the whole core. **Binary-safe** — the blob door answers
/// raw bytes, and a lossy string round-trip would corrupt them — which is
/// why this returns `Vec<u8>` where [`post_raw`] returns text. The mount's
/// read doors (`crate::hosts`) ride here.
pub async fn get_raw(
	cfg: &Config,
	endpoint: &str,
	token: Option<&str>,
) -> Result<(u16, Vec<u8>), String> {
	let (_, host, port) = cfg.address()?;
	let mut stream = open(cfg).await?;
	let mut head =
		format!("GET {endpoint} HTTP/1.1\r\nHost: {host}:{port}\r\nconnection: close\r\n");
	if let Some(token) = token {
		head.push_str(&format!("cookie: auth={token}\r\n"));
	}
	head.push_str("\r\n");
	stream
		.write_all(head.as_bytes())
		.await
		.map_err(|err| format!("Couldn't ask {host}: {err}"))?;
	stream.flush().await.ok();

	// `connection: close` means read to EOF, as login does
	let mut raw = Vec::new();
	read_answer(&mut stream, &mut raw, &host, READ_IDLE).await?;
	let at = raw
		.windows(4)
		.position(|w| w == b"\r\n\r\n")
		.ok_or_else(|| format!("{host} didn't answer with HTTP"))?;
	let head = String::from_utf8_lossy(&raw[..at]);
	let status = head
		.lines()
		.next()
		.and_then(|l| l.split_whitespace().nth(1))
		.and_then(|c| c.parse::<u16>().ok())
		.ok_or_else(|| format!("{host} didn't answer with HTTP"))?;
	let body = &raw[at + 4..];
	// A proxy in front (the node's own door) may re-frame the body chunked;
	// the framing is not the bytes
	let chunked = head.lines().any(|l| {
		l.split_once(':').is_some_and(|(k, v)| {
			k.trim().eq_ignore_ascii_case("transfer-encoding")
				&& v.trim().eq_ignore_ascii_case("chunked")
		})
	});
	let body = if chunked {
		unchunk(body).ok_or_else(|| format!("{host}'s answer didn't make sense"))?
	} else {
		body.to_vec()
	};
	Ok((status, body))
}

/// Undoes `transfer-encoding: chunked` framing: `<hex len>\r\n<bytes>\r\n`
/// until a zero-length chunk. `None` when the framing lies.
fn unchunk(mut body: &[u8]) -> Option<Vec<u8>> {
	let mut out = Vec::new();
	loop {
		let line_end = body.windows(2).position(|w| w == b"\r\n")?;
		let size_line = std::str::from_utf8(&body[..line_end]).ok()?;
		// Chunk extensions (`;…`) are legal and ignorable
		let size = usize::from_str_radix(size_line.split(';').next()?.trim(), 16).ok()?;
		body = &body[line_end + 2..];
		if size == 0 {
			return Some(out);
		}
		if body.len() < size + 2 {
			return None;
		}
		out.extend_from_slice(&body[..size]);
		body = &body[size + 2..];
	}
}

impl Posted {
	/// What an upload's HTTP answer means for the entry that produced it.
	///
	/// The split that matters is "retry" vs "don't": anything the node
	/// could answer differently later leaves the photo queued, because a
	/// queued photo is visible and a dropped one is not. Shared by both
	/// uploaders — the node's answer means the same thing whichever HTTP
	/// client carried it.
	pub fn from_http(status: u16, body: &str) -> Self {
		if (200..300).contains(&status) {
			return Self::Landed {
				id: media_id(body),
				// media answers a `by_hash` hit exactly as it answers a store;
				// `start_upload` is what knows this was a second attempt
				duplicate: false,
				seq: None,
			};
		}
		let reason = body.trim();
		let reason = if reason.is_empty() {
			format!("the node answered {status}")
		} else {
			format!("{status}: {reason}")
		};
		// The core's one taxonomy ([`crate::batch::weather`]): a stale token
		// is a login away, not a lost photo, and so is a bad minute
		if crate::batch::weather(status) {
			Self::Unreachable(reason)
		} else {
			Self::Refused(reason)
		}
	}
}

/// The `id` out of the `Media` json media answers an upload with
fn media_id(body: &str) -> Option<String> {
	serde_json::from_str::<serde_json::Value>(body)
		.ok()?
		.get("id")?
		.as_str()
		.map(str::to_owned)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::test_env::TmpDir;

	fn cfg(node: &str) -> Config {
		Config {
			node: node.into(),
			stream: "/chunk/stream".into(),
			brotli: true,
			primary: true,
			pocket: None,
			connector: None,
		}
	}

	#[test]
	fn node_addresses() {
		assert_eq!(
			cfg("https://chunk.talebox.dev").address(),
			Ok((true, "chunk.talebox.dev".into(), 443))
		);
		// A WireGuard address, typed once on first run
		assert_eq!(
			cfg("http://10.0.0.2:8080/").address(),
			Ok((false, "10.0.0.2".into(), 8080))
		);
		assert_eq!(
			cfg("https://[::1]").address(),
			Ok((true, "[::1]".into(), 443))
		);
		assert!(cfg("chunk.talebox.dev").address().is_err(), "no scheme");
		assert!(cfg("https://host:nope").address().is_err(), "bad port");
		assert!(cfg("https://").address().is_err(), "no host");
	}

	#[test]
	fn the_auth_cookie_is_read_the_way_auth_sets_it() {
		let head = "HTTP/1.1 200 OK\r\nset-cookie: other=1; Path=/\r\n\
			Set-Cookie: auth=v4.local.abc; Domain=talebox.dev; Path=/; HttpOnly\r\n";
		assert_eq!(auth_cookie(head).as_deref(), Some("v4.local.abc"));
		assert_eq!(auth_cookie("HTTP/1.1 403 Forbidden\r\n"), None);
		// An expired cookie is no cookie
		assert_eq!(auth_cookie("Set-Cookie: auth=; Max-Age=0\r\n"), None);
	}

	#[test]
	fn reminting_only_replaces_the_id() {
		let to = remint_resource("chunks/babab_dabab/value").unwrap();
		assert!(to.starts_with("chunks/"));
		assert!(to.ends_with("/value"));
		assert_ne!(to, "chunks/babab_dabab/value");
		assert_eq!(remint_resource("chunks"), None);
	}

	#[test]
	fn error_values_read_as_human_text() {
		assert_eq!(unquote(r#""IdTaken""#), "IdTaken");
		assert_eq!(unquote("IdTaken"), "IdTaken");
	}

	#[test]
	fn an_outcome_reply_parses() {
		let r: OutcomeReply = serde_json::from_str(
			r#"{"outcome":"conflict","id":"a","conflict_id":"b","seq":4}"#,
		)
		.unwrap();
		assert_eq!(r.outcome, Outcome::Conflict);
		assert_eq!(r.conflict_id.as_deref(), Some("b"));
		assert_eq!(r.seq, Some(4));
		// The other three carry no copy, and a node that doesn't seal (or
		// predates the field) sends no sequence
		let r: OutcomeReply =
			serde_json::from_str(r#"{"outcome":"applied","id":"a"}"#).unwrap();
		assert_eq!(r.outcome, Outcome::Applied);
		assert_eq!(r.conflict_id, None);
		assert_eq!(r.seq, None);
	}

	/// The drain waits for the whoami answer: somebody starts it, nobody
	/// signs the session out and keeps the queue at home.
	#[test]
	fn the_whoami_answer_decides_whether_the_queue_drains() {
		let dir = TmpDir::new("client_conn", "whoami_gate");
		let (ev_tx, _ev_rx) = mpsc::unbounded_channel();
		// -> (signed_out, probing, draining), from a probing, not-yet-draining
		// session hearing `value` as the probe's answer
		let answer = |value: &str| {
			let mut journal = Journal::open(&*dir).unwrap();
			let mut inflight = HashMap::new();
			inflight.insert(1, (Pending::Whoami, Instant::now()));
			let m = SocketMessage {
				id: Some(1),
				value: Some(value.into()),
				..Default::default()
			};
			let (mut signed_out, mut probing, mut draining) = (false, true, false);
			on_message(
				m,
				&mut journal,
				&mut inflight,
				&mut signed_out,
				&mut probing,
				&mut draining,
				&ev_tx,
			);
			(signed_out, probing, draining)
		};
		assert_eq!(answer(r#"{"user":"john"}"#), (false, false, true));
		assert_eq!(answer(r#"{"user":"public"}"#), (true, false, false));
	}

	/// A silent whoami is the one timeout that ends the session — the
	/// drain is gated on it, so waiting longer would hold the queue forever.
	#[test]
	fn a_timed_out_whoami_ends_the_session() {
		let dir = TmpDir::new("client_conn", "timeouts");
		let mut j = Journal::open(&*dir).unwrap();
		let mut draining = false;
		assert!(timed_out(Pending::Whoami, &mut j, &mut draining));
		assert!(!timed_out(Pending::SealedSeq, &mut j, &mut draining));
		// …and a read still hears that its reply is never coming
		let (tx, mut rx) = oneshot::channel();
		assert!(!timed_out(Pending::Read(tx), &mut j, &mut draining));
		assert_eq!(rx.try_recv().unwrap(), Err("Request timed out".into()));
		assert!(!draining, "none of those touch the drain");
	}

	/// The weather lane's finding, at the mechanism: a sent op whose reply
	/// dies must not wait for a reconnect that may never come.
	#[test]
	fn a_timed_out_op_is_eligible_again() {
		let dir = TmpDir::new("client_conn", "op_timeout");
		let mut j = Journal::open(&*dir).unwrap();
		let op = j.push("chunks/a/value", "1", None).unwrap();
		j.mark_sent(&op);
		assert_eq!(next_wire(&j), None, "in flight, so the drain moved on");

		let mut draining = false;
		assert!(!timed_out(
			Pending::Op {
				op: op.clone(),
				resource: "chunks/a/value".into(),
			},
			&mut j,
			&mut draining,
		));
		assert!(draining, "the drain re-arms");
		assert_eq!(next_wire(&j).unwrap().op, op, "and the op goes again");
	}

	/// Pins the formula: a 30s floor for the handshake, plus a second per
	/// 32 KiB — a rate any live uplink beats.
	#[test]
	fn an_upload_gets_time_scaled_to_its_size() {
		// Small files sit on the floor
		assert_eq!(upload_timeout(0), Duration::from_secs(30));
		assert_eq!(upload_timeout(32 * 1024 - 1), Duration::from_secs(30));
		// A 10 MB photo gets ~5.5 minutes: over five, nowhere near forever
		let photo = upload_timeout(10 * 1024 * 1024);
		assert_eq!(photo, Duration::from_secs(30 + 320));
		assert!(photo > Duration::from_secs(5 * 60));
		assert!(photo < Duration::from_secs(10 * 60));
	}

	/// The node pings every 20s; the silence threshold must outlast two of
	/// them plus slack, or a healthy wire would be cut between pings.
	#[test]
	fn wire_silence_outlasts_two_node_pings() {
		assert!(WIRE_SILENT > Duration::from_secs(2 * 20));
	}

	/// A node that stores content once and recognizes it forever after —
	/// kurji's `by_hash`, in a struct — and that can be told to lose the
	/// answer to a POST it has already applied. That lost answer is the
	/// ambiguous failure acceptance item 8 is about.
	#[derive(Default)]
	struct FakeMedia {
		/// Every POST it received, in order: (op, bytes)
		posts: std::sync::Mutex<Vec<(String, Vec<u8>)>>,
		/// What it holds: content -> media id
		stored: std::sync::Mutex<std::collections::HashMap<Vec<u8>, String>>,
		/// How many more answers to drop on the way back
		lose: std::sync::Mutex<usize>,
	}

	impl FakeMedia {
		fn photos(&self) -> usize { self.stored.lock().unwrap().len() }
		fn ops(&self) -> Vec<String> {
			self
				.posts
				.lock()
				.unwrap()
				.iter()
				.map(|(op, _)| op.clone())
				.collect()
		}
	}

	impl Uploader for Arc<FakeMedia> {
		fn post(
			&self,
			_token: Option<String>,
			_upload: Upload,
			path: PathBuf,
			op: String,
		) -> Pin<Box<dyn Future<Output = Posted> + Send>> {
			let me = self.clone();
			Box::pin(async move {
				let bytes = std::fs::read(&path).expect("the spooled file");
				me.posts.lock().unwrap().push((op, bytes.clone()));
				let mut stored = me.stored.lock().unwrap();
				let duplicate = stored.contains_key(&bytes);
				let id = stored
					.entry(bytes)
					.or_insert_with(|| format!("babab_{}", proto::mint_op()))
					.clone();
				drop(stored);
				// Applied either way; only the answer is lost
				let mut lose = me.lose.lock().unwrap();
				if *lose > 0 {
					*lose -= 1;
					return Posted::Unreachable("the answer never came back".into());
				}
				Posted::Landed {
					id: Some(id),
					duplicate,
					seq: None,
				}
			})
		}
	}

	fn upload_dir(test: &str) -> TmpDir { TmpDir::new("client_conn_upload", test) }

	fn uploads_at(dir: &std::path::Path, node: &Arc<FakeMedia>) -> Uploads {
		Uploads::new(
			Spool::open(dir.join("spool")).unwrap(),
			Arc::new(node.clone()),
		)
	}

	#[test]
	fn an_upload_is_the_only_entry_the_socket_skips() {
		let dir = upload_dir("routing");
		let node = Arc::new(FakeMedia::default());
		let uploads = uploads_at(&dir, &node);
		let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
		let (tx, _rx) = mpsc::unbounded_channel();

		let note = j.push("chunks/a/value", "1", None).unwrap();
		let photo =
			queue_upload(&mut j, Some(&uploads), b"jpeg bytes", "image/jpeg", &tx).unwrap();
		assert!(photo.starts_with(upload::PREFIX));

		// Both are pending — one queue, one count, the same grey check
		assert_eq!(j.pending_count(), 2);
		assert_eq!(j.pending_resources(), vec![
			"chunks/a/value".to_string(),
			photo.clone()
		]);

		// …and each leaves by its own door
		assert_eq!(next_wire(&j).unwrap().op, note);
		assert_eq!(next_upload(&j).unwrap().resource, photo);
		j.mark_sent(&note);
		assert_eq!(next_wire(&j), None, "nothing else belongs on the socket");
	}

	#[tokio::test]
	async fn a_photo_drains_over_http_and_its_bytes_leave_with_the_entry() {
		let dir = upload_dir("drain");
		let node = Arc::new(FakeMedia::default());
		let uploads = uploads_at(&dir, &node);
		let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
		let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
		let (up_tx, mut up_rx) = mpsc::unbounded_channel();

		let photo =
			queue_upload(&mut j, Some(&uploads), b"a photo", "image/jpeg", &ev_tx).unwrap();
		let entry = next_upload(&j).unwrap();
		let spooled = uploads.spool.path(&Upload::of(&entry).unwrap());
		assert!(
			spooled.exists(),
			"the bytes are on disk, not in the journal"
		);

		j.mark_sent(&entry.op);
		start_upload(&entry, Some(&uploads), Some("tok"), &up_tx).unwrap();
		let (op, resource, posted) = up_rx.recv().await.unwrap();
		assert_eq!(
			(op.as_str(), resource.as_str()),
			(entry.op.as_str(), photo.as_str())
		);
		on_posted(op, resource, posted, &mut j, Some(&uploads), &ev_tx);

		// It landed once, under the journal's op id, and left the queue
		assert_eq!(node.photos(), 1);
		assert_eq!(node.ops(), vec![entry.op.clone()]);
		assert!(j.is_empty() && j.awaiting_count() == 0);
		assert!(!spooled.exists(), "and its bytes went with it");

		let acked = std::iter::from_fn(|| ev_rx.try_recv().ok())
			.find(|e| matches!(e, Event::Acked { .. }))
			.expect("an ack");
		assert!(matches!(acked, Event::Acked {
			outcome: Outcome::Created,
			id: Some(_),
			..
		}));
	}

	#[tokio::test]
	async fn an_ambiguous_failure_retries_and_leaves_one_photo() {
		// Acceptance item 8's second half: the request went out, the answer
		// was lost, the phone died. The retry must not make a second photo.
		let dir = upload_dir("ambiguous");
		let node = Arc::new(FakeMedia::default());
		*node.lose.lock().unwrap() = 1;
		let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
		let (up_tx, mut up_rx) = mpsc::unbounded_channel();

		let (op, spooled) = {
			let uploads = uploads_at(&dir, &node);
			let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
			queue_upload(&mut j, Some(&uploads), b"a photo", "image/jpeg", &ev_tx).unwrap();
			let entry = next_upload(&j).unwrap();
			j.mark_sent(&entry.op);
			start_upload(&entry, Some(&uploads), None, &up_tx).unwrap();
			let (op, resource, posted) = up_rx.recv().await.unwrap();
			assert!(
				matches!(posted, Posted::Unreachable(_)),
				"the answer was lost"
			);
			on_posted(op, resource, posted, &mut j, Some(&uploads), &ev_tx);
			// The node applied it; we have no way of knowing that
			assert_eq!(node.photos(), 1);
			assert_eq!(j.pending_count(), 1, "so it stays queued, and stays grey");
			let spooled = uploads.spool.path(&Upload::of(&entry).unwrap());
			assert!(spooled.exists(), "the bytes are still needed");
			(entry.op, spooled)
		};

		// kill -9, then a restart: the journal and the spool are real files
		let uploads = uploads_at(&dir, &node);
		let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
		let entry = next_upload(&j).expect("the photo re-drains from disk");
		assert_eq!(entry.op, op, "under the same op id");

		j.mark_sent(&entry.op);
		start_upload(&entry, Some(&uploads), None, &up_tx).unwrap();
		let (op, resource, posted) = up_rx.recv().await.unwrap();
		on_posted(op, resource, posted, &mut j, Some(&uploads), &ev_tx);

		// Two POSTs, one photo: `by_hash` is what makes the retry free
		assert_eq!(node.ops(), vec![entry.op.clone(), entry.op.clone()]);
		assert_eq!(node.photos(), 1, "no duplicate");
		assert!(j.is_empty(), "and the queue is finally empty");
		assert!(!spooled.exists(), "the spool follows the entry out");

		// And the app is told the honest thing: this one was a duplicate
		let acked = std::iter::from_fn(|| ev_rx.try_recv().ok())
			.filter_map(|e| match e {
				Event::Acked { outcome, .. } => Some(outcome),
				_ => None,
			})
			.collect::<Vec<_>>();
		assert_eq!(
			acked,
			vec![Outcome::Duplicate],
			"acked once, as a duplicate"
		);
	}

	#[tokio::test]
	async fn the_bytes_outlive_the_ack_when_a_seal_is_still_owed() {
		// A node that pools acks under a sequence, so the entry leaves the
		// queue for the awaiting-durable tail. It hasn't finished leaving,
		// so neither have its bytes.
		let dir = upload_dir("sealed");
		let node = Arc::new(FakeMedia::default());
		let uploads = uploads_at(&dir, &node);
		let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
		let (ev_tx, _ev_rx) = mpsc::unbounded_channel();

		queue_upload(&mut j, Some(&uploads), b"a photo", "image/jpeg", &ev_tx).unwrap();
		let entry = next_upload(&j).unwrap();
		let spooled = uploads.spool.path(&Upload::of(&entry).unwrap());
		j.mark_sent(&entry.op);
		on_posted(
			entry.op.clone(),
			entry.resource.clone(),
			Posted::Landed {
				id: Some("babab_dabab".into()),
				duplicate: false,
				seq: Some(9),
			},
			&mut j,
			Some(&uploads),
			&ev_tx,
		);
		assert!(j.is_empty(), "the grey check filled at ack, as always");
		assert_eq!(j.awaiting_count(), 1);
		assert!(spooled.exists(), "but the tail could still re-drain it");

		// The seal that covers it is what finally frees the bytes
		j.sealed(9).unwrap();
		sweep(&j, Some(&uploads));
		assert!(!spooled.exists());
	}

	#[test]
	fn an_upload_with_no_uploader_is_refused_out_loud() {
		let dir = upload_dir("refused");
		let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
		let (tx, _rx) = mpsc::unbounded_channel();
		assert!(queue_upload(&mut j, None, b"x", "image/png", &tx).is_err());
		assert!(j.is_empty(), "nothing queued that nobody could ever send");

		// And an entry whose bytes went missing says so rather than looping
		let node = Arc::new(FakeMedia::default());
		let uploads = uploads_at(&dir, &node);
		queue_upload(&mut j, Some(&uploads), b"x", "image/png", &tx).unwrap();
		let entry = next_upload(&j).unwrap();
		std::fs::remove_file(uploads.spool.path(&Upload::of(&entry).unwrap())).unwrap();
		let (up_tx, _up_rx) = mpsc::unbounded_channel();
		let err = start_upload(&entry, Some(&uploads), None, &up_tx).unwrap_err();
		assert!(err.contains("is gone"), "{err}");
	}

	#[test]
	fn an_uploads_http_answer_decides_whether_it_waits() {
		// Anything the node could answer differently later leaves the photo
		// queued: a queued photo is visible, a dropped one is not
		assert!(matches!(
			Posted::from_http(200, r#"{"id":"babab_dabab","name":""}"#),
			Posted::Landed { id: Some(id), duplicate: false, seq: None } if id == "babab_dabab"
		));
		// A 200 we can't read still landed; we just can't name where
		assert!(matches!(
			Posted::from_http(200, "not json"),
			Posted::Landed { id: None, .. }
		));
		for status in [401, 408, 429, 500, 502] {
			assert!(
				matches!(Posted::from_http(status, ""), Posted::Unreachable(_)),
				"{status} is worth asking again"
			);
		}
		assert!(matches!(
			Posted::from_http(413, "Body > 100 MB"),
			Posted::Refused(r) if r.contains("100 MB")
		));
		assert!(matches!(Posted::from_http(403, ""), Posted::Refused(_)));
		// And it is the core's taxonomy, not a copy of it that can drift
		for status in [400, 401, 403, 404, 408, 409, 413, 429, 500, 503] {
			assert_eq!(
				matches!(Posted::from_http(status, ""), Posted::Unreachable(_)),
				crate::batch::weather(status),
				"{status} must mean the same thing here as everywhere else"
			);
		}
	}

	/// A one-answer media door on a real port: reads one whole POST — the
	/// head, then exactly the body it announces — keeps both for the
	/// asserts, and answers. `batch`'s script door, shrunk to one request.
	#[allow(clippy::type_complexity)]
	fn media_door(
		status: u16,
		reply: &'static str,
	) -> (Config, Arc<std::sync::Mutex<(String, Vec<u8>)>>) {
		use std::io::{Read, Write};
		let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
		let port = listener.local_addr().unwrap().port();
		let got = Arc::new(std::sync::Mutex::new((String::new(), Vec::new())));
		let got_ = got.clone();
		std::thread::spawn(move || {
			let Ok((mut stream, _)) = listener.accept() else {
				return;
			};
			let mut raw = Vec::new();
			let mut chunk = [0u8; 4096];
			let (head, mut body) = loop {
				let n = stream.read(&mut chunk).unwrap_or(0);
				if n == 0 {
					break (String::new(), Vec::new());
				}
				raw.extend_from_slice(&chunk[..n]);
				if let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
					let body = raw.split_off(end + 4);
					break (String::from_utf8_lossy(&raw[..end]).into_owned(), body);
				}
			};
			let want: usize = head
				.lines()
				.find_map(|l| {
					l.split_once(':')
						.filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
				})
				.and_then(|(_, v)| v.trim().parse().ok())
				.unwrap_or(0);
			while body.len() < want {
				let n = stream.read(&mut chunk).unwrap_or(0);
				if n == 0 {
					break;
				}
				body.extend_from_slice(&chunk[..n]);
			}
			*got_.lock().unwrap() = (head, body);
			let answer = format!(
				"HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
				reply.len()
			);
			stream.write_all(answer.as_bytes()).ok();
		});
		(cfg(&format!("http://127.0.0.1:{port}")), got)
	}

	/// The spool's drain streams off disk now — so the door must still see
	/// exactly the file: the length announced before any read, and every
	/// byte in order, across several buffer's worths.
	#[tokio::test]
	async fn a_spooled_file_streams_out_whole_and_byte_for_byte() {
		let dir = upload_dir("streams");
		// A few buffer fills plus a ragged tail, patterned so any dropped or
		// reordered stretch would show
		let bytes: Vec<u8> = (0..600 * 1024 + 7).map(|i| (i * 31 % 251) as u8).collect();
		let path = dir.join("spooled");
		std::fs::write(&path, &bytes).unwrap();
		let (cfg, got) = media_door(200, r#"{"id":"babab_dabab"}"#);
		let posted = NodeUploader::new(cfg, MEDIA_POST)
			.post(
				Some("tok".into()),
				Upload {
					file: "spooled".into(),
					mime: "image/jpeg".into(),
					size: bytes.len() as u64,
				},
				path,
				"lusab_babad".into(),
			)
			.await;
		assert!(
			matches!(posted, Posted::Landed { id: Some(id), .. } if id == "babab_dabab"),
			"the answer reads as a landing"
		);
		let got = got.lock().unwrap();
		let (head, body) = (&got.0, &got.1);
		assert!(
			head.contains(&format!("content-length: {}", bytes.len())),
			"the length was known before any read:\n{head}"
		);
		assert!(head.contains("content-type: image/jpeg"), "{head}");
		assert!(head.contains("x-talebox-op: lusab_babad"), "{head}");
		assert!(head.contains("cookie: auth=tok"), "{head}");
		assert_eq!(body, &bytes, "every byte, in order, exactly once");
	}

	/// The recorded size is the content-length the wire would promise — a
	/// file that changed since it was queued is refused whole, before
	/// anything is dialed, never sent torn.
	#[tokio::test]
	async fn a_file_that_changed_size_since_queueing_stays_home() {
		let dir = upload_dir("changed");
		let path = dir.join("spooled");
		std::fs::write(&path, b"short now").unwrap();
		// Nothing listens here: a refusal must not even dial
		let posted = NodeUploader::new(cfg("http://127.0.0.1:1"), MEDIA_POST)
			.post(
				None,
				Upload {
					file: "spooled".into(),
					mime: String::new(),
					size: 1024,
				},
				path,
				"lusab_babad".into(),
			)
			.await;
		let Posted::Refused(why) = posted else {
			panic!("a changed file is refused, not retried or sent");
		};
		assert!(why.contains("changed size"), "{why}");
	}

	#[test]
	fn a_seal_retires_the_tail_it_covers() {
		let dir = TmpDir::new("client_conn", "seal");
		let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
		let op = j.push("chunks/a/value", "1", None).unwrap();
		j.ack(&op, Outcome::Created, Some(3)).unwrap();
		assert_eq!(j.awaiting_count(), 1);

		let (tx, _rx) = mpsc::unbounded_channel();
		// Whatever the node says it can't seal, the tail keeps waiting
		on_sealed("null", &mut j, &tx);
		on_sealed("not json", &mut j, &tx);
		on_sealed(r#"{"seq":2,"secs":10}"#, &mut j, &tx);
		assert_eq!(j.awaiting_count(), 1);
		// And the seal that covers it clears it
		on_sealed(r#"{"seq":3,"secs":11}"#, &mut j, &tx);
		assert_eq!(j.awaiting_count(), 0);
	}

	// ── the pocket, against a fake node ────────────────────────────────────

	use std::collections::HashSet;

	use crate::{
		secret::DeviceKey,
		union::{Carried, Held, Landing, Took, wanted},
	};

	/// The node half of the campsite exchange, as closures over `union`'s
	/// pure functions — no socket, which is the whole reason the legs are
	/// shaped as journal-transitions-over-answers.
	#[derive(Default)]
	struct FakeHome {
		/// What pickup hands out (what the campsite held for us)
		hands_out: Vec<Carried>,
		/// Ops the pen already applied: `chunk`'s dedupe ring, as a set
		seen: HashSet<Held>,
		/// Ops the pen refuses outright
		refuses: HashSet<Held>,
		/// Everything the pen took
		taken: Vec<Carried>,
		/// When set, every resource answers `Err` with this sentence — the
		/// box we are talking to does not hold the pen
		fenced: Option<String>,
	}

	impl FakeHome {
		/// A reply as the session sees one: `(failed, value)`.
		fn answer(&mut self, resource: &str, value: &str) -> (bool, String) {
			if let Some(sentence) = &self.fenced {
				return (true, sentence.clone());
			}
			match resource {
				UNION_PICKUP => {
					let cargo = Cargo {
						dataset: "home/chunk".into(),
						entries: std::mem::take(&mut self.hands_out),
					};
					(false, serde_json::to_string(&cargo).unwrap())
				},
				UNION_OFFER => {
					let offer: Offer = serde_json::from_str(value).unwrap();
					let want = wanted(&offer, |held| self.seen.contains(held));
					(false, serde_json::to_string(&want).unwrap())
				},
				UNION_CARGO => {
					let cargo: Cargo = serde_json::from_str(value).unwrap();
					let landings = cargo
						.entries
						.iter()
						.map(|carried| {
							let held = Held::new(&carried.user, &carried.entry.op);
							if self.refuses.contains(&held) {
								Landing::refused(&held, "not a chunk id")
							} else {
								self.taken.push(carried.clone());
								Landing::landed(&held, Took::new(Outcome::Applied, None))
							}
						})
						.collect();
					(
						false,
						serde_json::to_string(&Landings { landings }).unwrap(),
					)
				},
				_ => panic!("the exchange only asks three resources"),
			}
		}
	}

	/// The session's three legs, run against any answerer in the session's
	/// own order: pickup, then offer, then cargo. An empty pickup still
	/// offers, because the answer is what clears a journal.
	fn pocket_round(journal: &mut Journal, home: &mut FakeHome) {
		let mut dataset = String::new();
		let offer = Offer {
			dataset: String::new(),
			held: journal.held(),
		};
		let (failed, value) =
			home.answer(UNION_PICKUP, &serde_json::to_string(&offer).unwrap());
		picked_up(failed, &value, journal, &mut dataset);
		let offer = Offer {
			dataset: dataset.clone(),
			held: journal.held(),
		};
		let (failed, value) =
			home.answer(UNION_OFFER, &serde_json::to_string(&offer).unwrap());
		if let Some(cargo) = offered(failed, &value, journal, &dataset) {
			let (failed, value) =
				home.answer(UNION_CARGO, &serde_json::to_string(&cargo).unwrap());
			delivered(failed, &value, journal);
		}
	}

	/// One of Anna's writes, signed as her own device — the thing John's
	/// pocket is about to carry.
	fn annas_entry() -> (TmpDir, Entry) {
		let dir = TmpDir::new("client_conn_union", "anna");
		let mut anna = Journal::open(&*dir)
			.unwrap()
			.signed_by(Arc::new(DeviceKey::mint()))
			.as_user("anna");
		anna
			.push("chunks/babab_dabab/value", "# Packing list\n", None)
			.unwrap();
		let entry = anna.iter().next().unwrap().clone();
		assert!(
			entry.signed_by().is_some(),
			"self-verifying before it rides"
		);
		(dir, entry)
	}

	#[test]
	fn annas_write_rides_johns_pocket_home() {
		// Anna wrote at the campsite Pi. John's phone picks the write up,
		// offers it at home, delivers it, and clears it.
		let (_anna_dir, entry) = annas_entry();
		let dir = TmpDir::new("client_conn_union", "pocket");
		let mut john = Journal::open(&*dir).unwrap().as_user("john");
		let mut home = FakeHome {
			hands_out: vec![Carried {
				user: "anna".into(),
				entry,
			}],
			..Default::default()
		};

		// Pickup: her write comes aboard, counted apart and never his.
		assert_eq!(john.carried_count(), 0);
		let mut dataset = String::new();
		let offer = Offer {
			dataset: String::new(),
			held: john.held(),
		};
		let (failed, value) =
			home.answer(UNION_PICKUP, &serde_json::to_string(&offer).unwrap());
		picked_up(failed, &value, &mut john, &mut dataset);
		assert_eq!(john.carried_count(), 1);
		assert_eq!(john.pending_count(), 0, "her write is not John's promise");
		assert!(
			john.tail("anna")[0].signed_by().is_some(),
			"and the proof rode verbatim"
		);

		// Deliver: the pen lacks it, takes it, and the pocket empties.
		let offer = Offer {
			dataset: dataset.clone(),
			held: john.held(),
		};
		let (failed, value) =
			home.answer(UNION_OFFER, &serde_json::to_string(&offer).unwrap());
		let cargo = offered(failed, &value, &mut john, &dataset).expect("the pen lacks it");
		let (failed, value) =
			home.answer(UNION_CARGO, &serde_json::to_string(&cargo).unwrap());
		delivered(failed, &value, &mut john);
		assert_eq!(john.carried_count(), 0);
		assert_eq!(home.taken.len(), 1);
		assert!(
			home.taken[0].entry.signed_by().is_some(),
			"the pen got the proof, not the pocket's word"
		);
	}

	#[test]
	fn a_refused_landing_clears_nothing_and_survives_a_reopen() {
		let (_anna_dir, entry) = annas_entry();
		let held = Held::new("anna", &entry.op);
		let dir = TmpDir::new("client_conn_union", "refused");
		let mut john = Journal::open(&*dir).unwrap().as_user("john");
		john.accept("anna", &entry).unwrap();
		let mut home = FakeHome {
			refuses: [held].into_iter().collect(),
			..Default::default()
		};

		pocket_round(&mut john, &mut home);
		assert!(home.taken.is_empty());
		assert_eq!(john.carried_count(), 1, "a refusal clears nothing");

		// kill -9, then a restart: the journal is a real file
		drop(john);
		let john = Journal::open(&*dir).unwrap();
		assert_eq!(john.carried_count(), 1, "and the wedge is still visible");
	}

	#[test]
	fn what_the_owner_already_applied_clears_without_the_entry_crossing() {
		// Anna came home through her own door; John's pocket still holds its
		// copy. The pen answers `known`, and the entry clears on its id alone.
		let (_anna_dir, entry) = annas_entry();
		let dir = TmpDir::new("client_conn_union", "known");
		let mut john = Journal::open(&*dir).unwrap().as_user("john");
		john.accept("anna", &entry).unwrap();
		let mut home = FakeHome {
			seen: [Held::new("anna", &entry.op)].into_iter().collect(),
			..Default::default()
		};

		pocket_round(&mut john, &mut home);
		assert_eq!(john.carried_count(), 0, "cleared for free");
		assert!(home.taken.is_empty(), "nothing but the id crossed");
	}

	#[test]
	fn a_fenced_box_leaves_the_pocket_untouched() {
		let (_anna_dir, entry) = annas_entry();
		let dir = TmpDir::new("client_conn_union", "fenced");
		let mut john = Journal::open(&*dir).unwrap().as_user("john");
		john.accept("anna", &entry).unwrap();
		let mut home = FakeHome {
			fenced: Some("The pen for 'home/chunk' lives elsewhere; ask there.".into()),
			..Default::default()
		};

		pocket_round(&mut john, &mut home);
		assert_eq!(john.carried_count(), 1, "nothing moved, nothing was lost");
	}

	#[test]
	fn a_carried_write_never_moves_the_pending_count() {
		let (_anna_dir, entry) = annas_entry();
		let dir = TmpDir::new("client_conn_union", "pending");
		let mut john = Journal::open(&*dir).unwrap().as_user("john");
		john.push("chunks/zulab_babad/value", "mine", None).unwrap();
		john.accept("anna", &entry).unwrap();

		let (tx, mut rx) = mpsc::unbounded_channel();
		publish_pending(&john, &tx);
		match rx.try_recv() {
			Ok(Event::Pending { count, .. }) => {
				assert_eq!(count, 1, "his own, and only his own")
			},
			other => panic!("expected a Pending event, got {other:?}"),
		}
	}

	// ── the freshness exchange (D5–D7), against canned answers ──────────

	use crate::envelope::Envelope;

	#[test]
	fn a_carried_head_clears_the_journal_and_seals_the_tail() {
		let dir = TmpDir::new("client_conn_union", "registers_head");
		let mut john = Journal::open(dir.join("j")).unwrap().as_user("john");
		let mut pocket = Pocket::open(dir.join("pocket")).unwrap();
		let cleared = john.push("chunks/a/value", "1", None).unwrap();
		let sealed = john.push("chunks/b/value", "2", None).unwrap();
		john.ack(&sealed, Outcome::Created, Some(4)).unwrap();
		assert_eq!((john.pending_count(), john.awaiting_count()), (1, 1));

		let bundle = serde_json::json!({
			"node": "home",
			"heads": [{
				"head": {"dataset": "home/chunk", "seq": 5,
								 "applied": {"john": [cleared]}},
				"node": "aa", "sig": "bb",
			}],
		});
		let news = registered(
			false,
			&bundle.to_string(),
			&mut john,
			Some(&mut pocket),
			"home/chunk",
		);
		assert!(news.token.is_none() && news.blobs.is_none());
		// The applied-set cleared the queue; the sequence retired the tail.
		assert_eq!((john.pending_count(), john.awaiting_count()), (0, 0));
		// …and the head rides on in the pocket, for the next box.
		assert_eq!(pocket.heads().len(), 1);
	}

	#[test]
	fn a_token_envelope_opens_and_receipts_ride_on() {
		let dir = TmpDir::new("client_conn_union", "registers_token");
		let key = Arc::new(DeviceKey::mint());
		let mut john = Journal::open(dir.join("j"))
			.unwrap()
			.as_user("john")
			.signed_by(key.clone());
		let mut pocket = Pocket::open(dir.join("pocket")).unwrap();
		let until = now_secs() + 1000;
		let sealed =
			Envelope::seal("kajad", key.public(), "token", b"v4.public.fresh", until).unwrap();
		let bundle = serde_json::json!({"node": "home", "envelopes": [sealed]});
		let news = registered(
			false,
			&bundle.to_string(),
			&mut john,
			Some(&mut pocket),
			"home/chunk",
		);
		assert_eq!(news.token.as_deref(), Some("v4.public.fresh"));
		// The receipt is what clears every other carrier's copy.
		assert_eq!(pocket.handout(now_secs()).received, vec![
			"kajad".to_string()
		]);
	}

	#[test]
	fn the_blobs_leg_moves_only_what_was_wanted_and_stops_carrying_what_landed() {
		let dir = TmpDir::new("client_conn_union", "registers_blobs");
		let mut john = Journal::open(dir.join("j")).unwrap().as_user("john");
		let mut pocket = Pocket::open(dir.join("pocket")).unwrap();
		let addr = |fill: u8| hex::encode([fill; 32]);
		let blob = |fill: u8| crate::pocket::Blob {
			address: addr(fill),
			b64: {
				use base64::prelude::{BASE64_STANDARD, Engine};
				BASE64_STANDARD.encode(vec![fill; 64])
			},
		};
		// Carrying two blobs, picked up somewhere better stocked.
		pocket
			.absorb(
				&Bundle {
					blobs: vec![blob(1), blob(2)],
					..Default::default()
				},
				now_secs(),
			)
			.unwrap();
		// The node wants one of them.
		let bundle = serde_json::json!({"node": "pi", "wants": [addr(1)]});
		let news = registered(
			false,
			&bundle.to_string(),
			&mut john,
			Some(&mut pocket),
			"home/chunk",
		);
		let leg = news.blobs.expect("one wanted blob rides");
		assert_eq!(leg.blobs.len(), 1);
		assert_eq!(leg.blobs[0].address, addr(1));
		// The node answers `taken`, and the pocket stops carrying it.
		let answer = serde_json::json!({"taken": [addr(1)]});
		blobs_taken(false, &answer.to_string(), Some(&mut pocket));
		let carrying = pocket.handout(now_secs()).carrying;
		assert_eq!(carrying, vec![addr(2)]);
	}

	#[test]
	fn an_expiring_token_asks_once_and_a_fresh_one_never_asks() {
		use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine};
		let dir = TmpDir::new("client_conn_union", "registers_ask");
		let key = Arc::new(DeviceKey::mint());
		let john = Journal::open(dir.join("j"))
			.unwrap()
			.as_user("john")
			.signed_by(key.clone());
		let mut pocket = Pocket::open(dir.join("pocket")).unwrap();
		let token_until = |secs: u64| {
			let claims = serde_json::json!({"exp": rfc3339_of(secs)}).to_string();
			let mut bytes = claims.into_bytes();
			bytes.extend_from_slice(&[0u8; 64]);
			format!("v4.public.{}", BASE64_URL_SAFE_NO_PAD.encode(bytes))
		};
		// Plenty of life left: no request rides.
		let fresh = token_until(now_secs() + 30 * 24 * 3600);
		let out = registers_handout(&mut pocket, &john, Some(&fresh), "tale.box");
		assert!(out.requests.is_empty());
		// Near the cliff: exactly one request, signed by this device, and a
		// second handout doesn't stack another.
		let dying = token_until(now_secs() + 3600);
		let out = registers_handout(&mut pocket, &john, Some(&dying), "tale.box");
		assert_eq!(out.requests.len(), 1);
		assert_eq!(out.requests[0].user, "john");
		assert_eq!(out.requests[0].host, "tale.box");
		assert!(out.requests[0].verified());
		let again = registers_handout(&mut pocket, &john, Some(&dying), "tale.box");
		assert_eq!(again.requests.len(), 1, "asked once, not per connect");
	}

	/// The home door's clock: a day-long session asks at noon, a week-long
	/// one two days out, and one past its cliff is the most due of all.
	#[test]
	fn a_session_asks_at_half_life_and_never_later_than_two_days_out() {
		use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine};
		let day = 24 * 3600;
		assert_eq!(refresh_ahead(Some(day)), 12 * 3600);
		assert_eq!(refresh_ahead(Some(7 * day)), 2 * day);
		assert_eq!(refresh_ahead(None), 2 * day);
		let token = |iat: u64, exp: u64| {
			let claims = serde_json::json!({
				"user": "john", "iat": rfc3339_of(iat), "exp": rfc3339_of(exp),
			})
			.to_string();
			let mut bytes = claims.into_bytes();
			bytes.extend_from_slice(&[0u8; 64]);
			format!("v4.public.{}", BASE64_URL_SAFE_NO_PAD.encode(bytes))
		};
		let minted = 1_786_276_800;
		let daily = token(minted, minted + day);
		assert!(!due(&daily, minted + 11 * 3600), "morning: plenty left");
		assert!(due(&daily, minted + 13 * 3600), "afternoon: ask");
		assert!(due(&daily, minted + 2 * day), "yesterday's: most of all");
		let weekly = token(minted, minted + 7 * day);
		assert!(!due(&weekly, minted + 4 * day));
		assert!(due(&weekly, minted + 6 * day));
		assert!(!due("not a token", minted));

		// Who asks: the journal's name once whoami said it, the token's
		// before — and nobody without a key to sign with.
		let dir = TmpDir::new("client_conn", "asker");
		let nameless = Journal::open(dir.join("a")).unwrap();
		assert!(Renewal::asker(&nameless, Some(&daily)).is_none());
		let key = Arc::new(DeviceKey::mint());
		let keyed = Journal::open(dir.join("b")).unwrap().signed_by(key.clone());
		assert_eq!(
			Renewal::asker(&keyed, Some(&daily))
				.map(|(_, u)| u)
				.as_deref(),
			Some("john")
		);
		assert!(Renewal::asker(&keyed, None).is_none());
		let named = keyed.as_user("anna");
		assert_eq!(
			Renewal::asker(&named, None).map(|(_, u)| u).as_deref(),
			Some("anna")
		);
	}

	/// RFC3339 the way auth writes it, for the parser test.
	fn rfc3339_of(secs: u64) -> String {
		// Round-trip through our own parser's arithmetic, verified against a
		// couple of known instants in `the_token_clock_reads_rfc3339`.
		let days = secs / 86_400;
		let (mut y, mut rest) = (1970u64, days);
		loop {
			let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
			let len = if leap { 366 } else { 365 };
			if rest < len {
				break;
			}
			rest -= len;
			y += 1;
		}
		let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
		let months = [
			31,
			if leap { 29 } else { 28 },
			31,
			30,
			31,
			30,
			31,
			31,
			30,
			31,
			30,
			31,
		];
		let mut m = 0;
		while rest >= months[m] {
			rest -= months[m];
			m += 1;
		}
		format!(
			"{y:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
			m + 1,
			rest + 1,
			secs % 86_400 / 3_600,
			secs % 3_600 / 60,
			secs % 60
		)
	}

	#[test]
	fn the_token_clock_reads_rfc3339() {
		assert_eq!(secret::rfc3339_secs("1970-01-01T00:00:00Z"), Some(0));
		assert_eq!(
			secret::rfc3339_secs("2026-08-09T12:00:00Z"),
			Some(1_786_276_800)
		);
		assert_eq!(
			secret::rfc3339_secs("2026-08-09T12:00:00.123456Z"),
			Some(1_786_276_800),
			"fractional seconds are noise here"
		);
		assert_eq!(
			secret::rfc3339_secs("2026-08-09T12:00:00+00:00"),
			Some(1_786_276_800)
		);
		assert_eq!(secret::rfc3339_secs("not a date"), None);
		// And our test-side formatter agrees with the parser.
		assert_eq!(rfc3339_of(1_786_276_800), "2026-08-09T12:00:00Z");
	}

	// ── the whole loop, against a fake node over an in-memory wire ───────
	//
	// docs/net_testing.md's second catch, pinned at the cheap layer: the
	// connector seam ([`Config::connector`]) hands `run` a websocket over a
	// duplex pipe, the far half plays the node, and paused time makes the
	// 30 s reply timeout free. The lane's twin scenarios are
	// web/e2e/shell_weather.test.js's "the sky clears" and "flapping door".

	use std::sync::atomic::{AtomicUsize, Ordering};

	use tokio_tungstenite::tungstenite::protocol::Role;

	/// What the fake node's weather does with one incoming write
	enum Answer {
		/// Applied and answered, the ordinary way
		Now,
		/// Applied, but the answer is lost in a silence for this long
		After(Duration),
		/// The frame itself died on the wire: never applied, never answered
		Dropped,
	}

	/// A node that applies each op id exactly once — chunk's dedupe, in two
	/// Vecs — and pings every 20 s, so the wire never reads as *silent*:
	/// these silences are stalls, and must not lean on the reconnect path.
	#[derive(Default)]
	struct FakeNode {
		/// Every journaled write that reached it, in order
		received: std::sync::Mutex<Vec<String>>,
		/// First receipts only: what actually landed
		applied: std::sync::Mutex<Vec<String>>,
	}

	impl FakeNode {
		fn ops_received(&self) -> Vec<String> { self.received.lock().unwrap().clone() }
		fn ops_applied(&self) -> Vec<String> { self.applied.lock().unwrap().clone() }
	}

	/// Plays the node's half of one session: answers journaled writes per
	/// `weather`, dedupes on the op id, pings on the node's cadence.
	async fn serve(
		node: Arc<FakeNode>,
		ws: WebSocketStream<tokio::io::DuplexStream>,
		mut weather: impl FnMut(&str) -> Answer,
	) {
		let (mut tx, mut rx) = ws.split();
		let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Message>();
		let mut ping = time::interval(PING_EVERY);
		loop {
			tokio::select! {
				m = rx.next() => {
					let Some(Ok(m)) = m else { break };
					let Message::Text(t) = m else { continue };
					let Some(m) = proto::from_text(&t) else { continue };
					let Some(op) = m.op.clone() else { continue };
					node.received.lock().unwrap().push(op.clone());
					let answer = weather(&op);
					if matches!(answer, Answer::Dropped) {
						continue;
					}
					let mut applied = node.applied.lock().unwrap();
					let duplicate = applied.contains(&op);
					if !duplicate {
						applied.push(op.clone());
					}
					drop(applied);
					let outcome = if duplicate {
						Outcome::Duplicate
					} else {
						Outcome::Created
					};
					let reply = SocketMessage {
						id: m.id,
						_type: Some(MessageType::Ok),
						resource: m.resource.clone(),
						value: Some(
							serde_json::json!({
								"outcome": outcome,
								"id": m.resource.split('/').nth(1),
							})
							.to_string(),
						),
						..Default::default()
					};
					let frame = Message::Text(proto::to_text(&reply).into());
					match answer {
						Answer::Now => { out_tx.send(frame).ok(); },
						Answer::After(wait) => {
							let out_tx = out_tx.clone();
							tokio::spawn(async move {
								time::sleep(wait).await;
								out_tx.send(frame).ok();
							});
						},
						Answer::Dropped => unreachable!("handled above"),
					}
				},
				_ = ping.tick() => {
					if tx.send(Message::Ping(vec![].into())).await.is_err() {
						break;
					}
				},
				Some(frame) = out_rx.recv() => {
					if tx.send(frame).await.is_err() {
						break;
					}
				},
			}
		}
	}

	/// A connector answering every dial with a websocket over an in-memory
	/// pipe; the node's half arrives on `doors`, and `dials` counts how many
	/// times the wire was re-dialed — these pins recover *without* one.
	fn pipe_door(
		doors: mpsc::UnboundedSender<WebSocketStream<tokio::io::DuplexStream>>,
		dials: Arc<AtomicUsize>,
	) -> TestConnector {
		pipe_door_with(doors, move |_token| {
			dials.fetch_add(1, Ordering::SeqCst);
		})
	}

	/// [`pipe_door`], telling `on_dial` the token each dial rode in on —
	/// the way to see which session a fresh cookie reached.
	fn pipe_door_with(
		doors: mpsc::UnboundedSender<WebSocketStream<tokio::io::DuplexStream>>,
		on_dial: impl Fn(Option<String>) + Send + Sync + 'static,
	) -> TestConnector {
		pipe_door_sized(doors, on_dial, 1 << 20)
	}

	/// [`pipe_door`] over a wire that holds only `bytes` each way before
	/// the other side must read — a real socket once the node has stopped
	/// reading, scaled down so a few hundred frames are enough to fill it.
	fn narrow_pipe_door(
		doors: mpsc::UnboundedSender<WebSocketStream<tokio::io::DuplexStream>>,
		dials: Arc<AtomicUsize>,
		bytes: usize,
	) -> TestConnector {
		pipe_door_sized(
			doors,
			move |_token| {
				dials.fetch_add(1, Ordering::SeqCst);
			},
			bytes,
		)
	}

	/// The pipe behind every door above: `bytes` of buffer per direction.
	fn pipe_door_sized(
		doors: mpsc::UnboundedSender<WebSocketStream<tokio::io::DuplexStream>>,
		on_dial: impl Fn(Option<String>) + Send + Sync + 'static,
		bytes: usize,
	) -> TestConnector {
		TestConnector(Arc::new(move |token| {
			let doors = doors.clone();
			on_dial(token);
			Box::pin(async move {
				let (ours, theirs) = tokio::io::duplex(bytes);
				let ours =
					WebSocketStream::from_raw_socket(Stream::Test(ours), Role::Client, None).await;
				let theirs = WebSocketStream::from_raw_socket(theirs, Role::Server, None).await;
				doors
					.send(theirs)
					.map_err(|_| "the test hung up".to_string())?;
				Ok(ours)
			})
		}))
	}

	/// One core against the pipe: text frames, no whoami/seal/union legs (a
	/// secondary connection), so the fake only ever speaks the op resource.
	fn pipe_cfg(connector: TestConnector) -> Config {
		Config {
			brotli: false,
			primary: false,
			connector: Some(connector),
			..cfg("http://home.test")
		}
	}

	/// The lane's "the sky clears": a write whose frame dies in a *short*
	/// silence — pings still flowing, so `WIRE_SILENT` never fires and no
	/// reconnect ever comes — goes again after `REPLY_TIMEOUT` and lands,
	/// on the same wire.
	#[tokio::test(start_paused = true)]
	async fn a_write_lost_in_a_short_silence_goes_again_and_lands() {
		let dir = TmpDir::new("client_conn", "stall");
		let mut journal = Journal::open(&*dir).unwrap();
		let op = journal
			.push("chunks/babab_dabab/value", "\"# Note\"", None)
			.unwrap();

		let node = Arc::new(FakeNode::default());
		let (doors_tx, mut doors) = mpsc::unbounded_channel();
		let dials = Arc::new(AtomicUsize::new(0));
		let (_handle, mut ev_rx) = spawn(
			pipe_cfg(pipe_door(doors_tx, dials.clone())),
			Some("tok".into()),
			journal,
		);
		let door = doors.recv().await.expect("one dial");
		{
			// The silence: the first frame dies on the wire, everything after
			// is answered — and the pings never stop
			let mut first = true;
			tokio::spawn(serve(node.clone(), door, move |_op| {
				if std::mem::take(&mut first) {
					Answer::Dropped
				} else {
					Answer::Now
				}
			}));
		}

		let acked = time::timeout(Duration::from_secs(600), async {
			loop {
				if let Event::Acked { op, outcome, .. } =
					ev_rx.recv().await.expect("the core is alive")
				{
					break (op, outcome);
				}
			}
		})
		.await
		.expect("the op landed without a reconnect");
		assert_eq!(acked, (op.clone(), Outcome::Created));
		assert_eq!(
			node.ops_received(),
			vec![op.clone(), op],
			"sent, then sent again"
		);
		assert_eq!(dials.load(Ordering::SeqCst), 1, "the same wire, no redial");
	}

	/// The lane's "flapping door": a burst whose middle answer is lost and
	/// only wanders in late must end acked once each and applied once each
	/// — the client-minted op id is what folds the re-send and the late
	/// reply into one landing.
	#[tokio::test(start_paused = true)]
	async fn a_flapped_burst_lands_exactly_once_each() {
		let dir = TmpDir::new("client_conn", "flap");
		let mut journal = Journal::open(&*dir).unwrap();
		let ops: Vec<String> = (0..3)
			.map(|i| {
				journal
					.push(
						&format!("chunks/{}/value", proto::mint_op()),
						&format!("\"{i}\""),
						None,
					)
					.unwrap()
			})
			.collect();

		let node = Arc::new(FakeNode::default());
		let (doors_tx, mut doors) = mpsc::unbounded_channel();
		let dials = Arc::new(AtomicUsize::new(0));
		let (_handle, mut ev_rx) = spawn(
			pipe_cfg(pipe_door(doors_tx, dials.clone())),
			Some("tok".into()),
			journal,
		);
		let door = doors.recv().await.expect("one dial");
		{
			// The flap: the middle write is applied, but its answer is lost
			// in a silent half and only wanders in 40 s later — after the
			// client has given up on it and sent the op again
			let silent = ops[1].clone();
			let mut lost_once = false;
			tokio::spawn(serve(node.clone(), door, move |op| {
				if op == silent && !std::mem::replace(&mut lost_once, true) {
					Answer::After(Duration::from_secs(40))
				} else {
					Answer::Now
				}
			}));
		}

		// Every op acks…
		let mut acked: Vec<(String, Outcome)> = Vec::new();
		time::timeout(Duration::from_secs(600), async {
			while acked.len() < ops.len() {
				if let Event::Acked { op, outcome, .. } =
					ev_rx.recv().await.expect("the core is alive")
				{
					acked.push((op, outcome));
				}
			}
		})
		.await
		.unwrap_or_else(|_| panic!("only {acked:?} landed"));
		// …exactly once: give the late reply time to wander in, then look
		// for a second ack that must never come
		time::sleep(Duration::from_secs(60)).await;
		while let Ok(e) = ev_rx.try_recv() {
			assert!(!matches!(e, Event::Acked { .. }), "a second ack: {e:?}");
		}
		for op in &ops {
			assert_eq!(
				acked.iter().filter(|(o, _)| o == op).count(),
				1,
				"{acked:?}"
			);
		}

		// The middle one went twice and landed once; the dedupe answered
		// the re-send honestly
		assert_eq!(node.ops_applied(), ops, "each applied exactly once");
		assert_eq!(
			node.ops_received().iter().filter(|o| **o == ops[1]).count(),
			2,
			"the lost answer's op went again: {:?}",
			node.ops_received()
		);
		assert_eq!(
			acked.iter().find(|(o, _)| o == &ops[1]).unwrap().1,
			Outcome::Duplicate
		);
		assert_eq!(dials.load(Ordering::SeqCst), 1, "the same wire, no redial");
	}

	/// CLIENT-2 (P8): a reunion's queue meets a node that answers each
	/// frame before it reads the next (`common::socket`'s loop; `serve`
	/// above has the same shape). A drain that fires the whole queue
	/// without reading fills the node's send buffer with replies nobody
	/// takes; the node blocks on one and stops reading; the client blocks
	/// on its own next send — write against write, forever, on a wire that
	/// is not silent, so nothing times out. The pipe here holds 8 KiB each
	/// way, so three hundred notes are plenty to show it; a real socket
	/// buffer is bigger, and a stage's accumulated carry is too.
	#[tokio::test(start_paused = true)]
	async fn a_reunion_of_a_few_hundred_notes_drains_through_a_narrow_wire() {
		let dir = TmpDir::new("client_conn", "narrow");
		let mut journal = Journal::open(&*dir).unwrap();
		let ops: Vec<String> = (0..300)
			.map(|i| {
				journal
					.push(
						&format!("chunks/{}/value", proto::mint_op()),
						&format!("\"# Note {i}\""),
						None,
					)
					.unwrap()
			})
			.collect();

		let node = Arc::new(FakeNode::default());
		let (doors_tx, mut doors) = mpsc::unbounded_channel();
		let dials = Arc::new(AtomicUsize::new(0));
		let (_handle, mut ev_rx) = spawn(
			pipe_cfg(narrow_pipe_door(doors_tx, dials.clone(), 8 << 10)),
			Some("tok".into()),
			journal,
		);
		let door = doors.recv().await.expect("one dial");
		tokio::spawn(serve(node.clone(), door, |_op| Answer::Now));

		let mut acked = 0;
		time::timeout(Duration::from_secs(600), async {
			while acked < ops.len() {
				if let Event::Acked { .. } = ev_rx.recv().await.expect("the core is alive") {
					acked += 1;
				}
			}
		})
		.await
		.unwrap_or_else(|_| panic!("the drain wedged: {acked} of {} acked", ops.len()));
		assert_eq!(
			node.ops_applied(),
			ops,
			"each landed exactly once, in order"
		);
		assert_eq!(dials.load(Ordering::SeqCst), 1, "the same wire, no redial");
	}

	/// DACRU-2a (P7): a door that accepts and never answers must not hold
	/// the caller forever — under dacru's single-threaded FUSE dispatch that
	/// was the whole mount frozen. The answer is read through one idle
	/// deadline, so a stalled peer is an error within it.
	#[tokio::test]
	async fn a_door_that_accepts_and_never_answers_errors_within_the_deadline() {
		let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
		let port = listener.local_addr().unwrap().port();
		// Accepts, then sits on the connection until the test is over
		let (keep_tx, keep_rx) = std::sync::mpsc::channel::<()>();
		std::thread::spawn(move || {
			let held = listener.accept().ok();
			keep_rx.recv().ok();
			drop(held);
		});
		let c = cfg(&format!("http://127.0.0.1:{port}"));
		let mut stream = open(&c).await.expect("the dial itself is fine");
		stream.write_all(b"GET /x HTTP/1.1\r\n\r\n").await.unwrap();
		let idle = Duration::from_millis(300);
		let t0 = std::time::Instant::now();
		let mut raw = Vec::new();
		let err = read_answer(&mut stream, &mut raw, "127.0.0.1", idle)
			.await
			.expect_err("nobody answered: say so");
		assert!(err.contains("went quiet"), "{err}");
		assert!(
			t0.elapsed() < idle * 4,
			"the deadline is the bound: {:?}",
			t0.elapsed()
		);
		drop(keep_tx);
	}

	/// The class, not the instance: every hand-rolled helper reads its
	/// answer through [`read_answer`] — a bare `read_to_end` anywhere in
	/// this file would be a deadline-free wait creeping back in.
	#[test]
	fn every_http_helper_reads_through_the_idle_deadline() {
		let src = include_str!("conn.rs");
		// Spelled in two halves so this line doesn't count itself
		let call = concat!("read_to_", "end(");
		let bare = src
			.lines()
			.filter(|l| l.contains(call) && !l.trim_start().starts_with("//"))
			.count();
		assert_eq!(bare, 0, "a read_to_end without a deadline");
		let through = concat!("read_answer(&mut stream, ", "&mut raw, &host, READ_IDLE)");
		assert_eq!(
			src.matches(through).count(),
			4,
			"login, delete_json, send_body, get_raw"
		);
	}

	/// The home door's `/auth/refresh` on a real port: reads the signed
	/// request, holds its answer until the test says `go`, then seals
	/// `token` to the device that asked. `asks` counts what reached it.
	async fn refresh_door(
		listener: tokio::net::TcpListener,
		token: &'static str,
		asks: Arc<AtomicUsize>,
		mut go: mpsc::UnboundedReceiver<()>,
	) {
		while let Ok((mut stream, _)) = listener.accept().await {
			asks.fetch_add(1, Ordering::SeqCst);
			// The head, then exactly content-length bytes of body
			let mut raw = Vec::new();
			let mut chunk = [0u8; 4096];
			let body = loop {
				let n = stream.read(&mut chunk).await.unwrap();
				if n == 0 {
					break None;
				}
				raw.extend_from_slice(&chunk[..n]);
				let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
					continue;
				};
				let head = String::from_utf8_lossy(&raw[..at]).to_ascii_lowercase();
				let len: usize = head
					.lines()
					.find_map(|l| l.strip_prefix("content-length:"))
					.and_then(|v| v.trim().parse().ok())
					.unwrap_or(0);
				while raw.len() < at + 4 + len {
					let n = stream.read(&mut chunk).await.unwrap();
					if n == 0 {
						break;
					}
					raw.extend_from_slice(&chunk[..n]);
				}
				break Some(raw[at + 4..at + 4 + len].to_vec());
			};
			let request: MintRequest =
				serde_json::from_slice(&body.expect("a request body")).unwrap();
			assert!(request.verified(), "the ask is signed by the device");
			if go.recv().await.is_none() {
				break;
			}
			let envelope = Envelope::seal(
				&request.id,
				&request.device,
				"token",
				token.as_bytes(),
				request.until_secs,
			)
			.expect("a device key to seal to");
			let json = serde_json::to_string(&envelope).unwrap();
			let reply = format!(
				"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
				 connection: close\r\n\r\n{json}",
				json.len()
			);
			stream.write_all(reply.as_bytes()).await.unwrap();
			stream.shutdown().await.ok();
		}
	}

	/// A node that downgraded the cookie: answers the whoami probe as
	/// `public`, pings on its cadence, ignores the rest — and hangs up when
	/// the test says so, the socket dying under the session.
	async fn serve_as_nobody(
		ws: WebSocketStream<tokio::io::DuplexStream>,
		hangup: oneshot::Receiver<()>,
	) {
		let (mut tx, mut rx) = ws.split();
		let mut ping = time::interval(PING_EVERY);
		tokio::pin!(hangup);
		loop {
			tokio::select! {
				m = rx.next() => {
					let Some(Ok(m)) = m else { break };
					let Message::Text(t) = m else { continue };
					let Some(m) = proto::from_text(&t) else { continue };
					if m.resource != "user" {
						continue;
					}
					let reply = SocketMessage {
						id: m.id,
						_type: Some(MessageType::Ok),
						resource: m.resource,
						value: Some(r#"{"user":"public"}"#.into()),
						..Default::default()
					};
					if tx.send(Message::Text(proto::to_text(&reply).into())).await.is_err() {
						break;
					}
				},
				_ = ping.tick() => {
					if tx.send(Message::Ping(vec![].into())).await.is_err() {
						break;
					}
				},
				_ = &mut hangup => break,
			}
		}
	}

	/// CLIENT-4: the socket dies between the ask at the home door and its
	/// answer. The answer is the renewal's, not the session's: the next
	/// session uses it — one ask, nothing said about being signed out
	/// while it's on its way, and no `REFRESH_RETRY` sat out for a token
	/// that already arrived.
	#[tokio::test]
	async fn a_renewal_answered_after_its_session_died_is_the_next_sessions() {
		use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine};
		let dir = TmpDir::new("client_conn", "renewal_outlives_session");
		let key = Arc::new(DeviceKey::mint());
		let journal = Journal::open(&*dir).unwrap().signed_by(key.clone());
		// The home door's refresh, on a real port; its answer waits for `go`
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let port = listener.local_addr().unwrap().port();
		let asks = Arc::new(AtomicUsize::new(0));
		let (go, go_rx) = mpsc::unbounded_channel();
		tokio::spawn(refresh_door(listener, "fresh.token", asks.clone(), go_rx));
		// The node's socket over the pipe, as the primary: the whoami probe runs
		let (doors_tx, mut doors) = mpsc::unbounded_channel();
		let rode = Arc::new(std::sync::Mutex::new(Vec::<Option<String>>::new()));
		let seen = rode.clone();
		let cfg = Config {
			brotli: false,
			primary: true,
			connector: Some(pipe_door_with(doors_tx, move |token| {
				seen.lock().unwrap().push(token);
			})),
			..cfg(&format!("http://127.0.0.1:{port}"))
		};
		// John's cookie, run out overnight: the node downgrades it to nobody
		let stale = {
			let claims =
				serde_json::json!({"user": "john", "exp": rfc3339_of(now_secs() - 3600)})
					.to_string();
			let mut bytes = claims.into_bytes();
			bytes.extend_from_slice(&[0u8; 64]);
			format!("v4.public.{}", BASE64_URL_SAFE_NO_PAD.encode(bytes))
		};
		let (handle, mut ev_rx) = spawn(cfg, Some(stale), journal);
		let within = Duration::from_secs(5);
		let mut said = Vec::new();

		// Session one: nobody, so the core asks the door — then the socket
		// dies under it
		let door = doors.recv().await.expect("the first dial");
		let (hangup, hangup_rx) = oneshot::channel();
		tokio::spawn(serve_as_nobody(door, hangup_rx));
		time::timeout(within, async {
			while asks.load(Ordering::SeqCst) == 0 {
				time::sleep(Duration::from_millis(5)).await;
			}
		})
		.await
		.expect("the door was asked");
		hangup.send(()).unwrap();
		time::timeout(within, async {
			loop {
				let ev = ev_rx.recv().await.expect("the core is alive");
				let lost = matches!(&ev, Event::Status(Status::Offline(why)) if why.starts_with("Connection lost"));
				said.push(ev);
				if lost {
					break;
				}
			}
		})
		.await
		.expect("the session ended");
		// The backoff, skipped: the app came to the foreground
		handle.poke();

		// Session two, same stale cookie, same answer from the node — and
		// now the door answers the ask the first session made
		let door = doors.recv().await.expect("the second dial");
		let (_keep, hangup_rx) = oneshot::channel();
		tokio::spawn(serve_as_nobody(door, hangup_rx));
		go.send(()).unwrap();
		let fresh = time::timeout(within, async {
			loop {
				match ev_rx.recv().await.expect("the core is alive") {
					Event::Token(fresh) => break fresh,
					ev => said.push(ev),
				}
			}
		})
		.await
		.expect("a token that already arrived is used, not sat out");
		assert_eq!(fresh, "fresh.token");
		assert_eq!(
			asks.load(Ordering::SeqCst),
			1,
			"asked once, not per session"
		);
		assert!(
			!said
				.iter()
				.any(|ev| matches!(ev, Event::Status(Status::SignedOut))),
			"nothing to tell anyone while the answer is on its way: {said:?}"
		);
		// …and the next dial rides it
		let _door = doors.recv().await.expect("the third dial");
		assert_eq!(rode.lock().unwrap()[2].as_deref(), Some("fresh.token"));
		handle.shutdown();
	}

	// ── the one-shot verbs' renewal (D10) ────────────────────────────────

	/// A saved session for `user`, running out at `exp`.
	fn saved_token(data: &Path, user: &str, exp: u64) -> String {
		use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine};
		use secret::TokenStore;
		let claims = serde_json::json!({"user": user, "exp": rfc3339_of(exp)}).to_string();
		let mut bytes = claims.into_bytes();
		bytes.extend_from_slice(&[0u8; 64]);
		let token = format!("v4.public.{}", BASE64_URL_SAFE_NO_PAD.encode(bytes));
		secret::FileToken::new(data.join(TOKEN_FILE))
			.set(&token)
			.unwrap();
		token
	}

	/// **A session with life left is not renewed** — and not even dialled
	/// for. A verb that runs every minute must not ask the door every minute.
	#[tokio::test]
	async fn a_session_with_life_left_is_the_one_you_send_with() {
		let dir = TmpDir::new("client_conn", "keep_fresh_held");
		let token = saved_token(&dir, "anna", now_secs() + 30 * 24 * 3600);
		// A port nobody is listening on: dialling it at all would fail
		let cfg = cfg("http://127.0.0.1:1");
		assert_eq!(keep_fresh(&cfg, &dir).await.as_deref(), Some(&*token));
		// …and no token at all is no session, not an error
		let empty = TmpDir::new("client_conn", "keep_fresh_none");
		assert_eq!(keep_fresh(&cfg, &empty).await, None);
	}

	/// **A session at its cliff is renewed at the home door and saved** —
	/// the one renewal story a mount, `watch` and every one-shot verb share,
	/// so the next verb finds a fresh token instead of asking again.
	#[tokio::test]
	async fn a_due_session_is_renewed_at_the_door_and_written_down() {
		use secret::TokenStore;
		let dir = TmpDir::new("client_conn", "keep_fresh_renew");
		saved_token(&dir, "john", now_secs().saturating_sub(3600));
		DeviceKey::open(dir.join(DEVICE_KEY_FILE)).unwrap();
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let port = listener.local_addr().unwrap().port();
		let asks = Arc::new(AtomicUsize::new(0));
		let (go, go_rx) = mpsc::unbounded_channel();
		tokio::spawn(refresh_door(listener, "fresh.token", asks.clone(), go_rx));
		go.send(()).unwrap();
		let cfg = cfg(&format!("http://127.0.0.1:{port}"));
		assert_eq!(keep_fresh(&cfg, &dir).await.as_deref(), Some("fresh.token"));
		assert_eq!(asks.load(Ordering::SeqCst), 1, "asked once");
		assert_eq!(
			secret::FileToken::new(dir.join(TOKEN_FILE))
				.get()
				.as_deref(),
			Some("fresh.token"),
			"saved where the next verb looks"
		);
	}

	/// A renewal the door won't give: the old token rides on — the node is
	/// the one who gets to judge it — and the caller hears who and why, once,
	/// for its one warm line.
	#[tokio::test]
	async fn a_renewal_the_door_refuses_leaves_the_old_session_and_says_so() {
		let dir = TmpDir::new("client_conn", "keep_fresh_refused");
		let old = saved_token(&dir, "john", now_secs().saturating_sub(3600));
		DeviceKey::open(dir.join(DEVICE_KEY_FILE)).unwrap();
		let (cfg, _) = media_door(403, "this device isn't enrolled here");
		let mut heard = Vec::new();
		let token = keep_fresh_with(&cfg, &dir, |user, why| {
			heard.push((user.to_owned(), why.to_owned()))
		})
		.await;
		assert_eq!(token.as_deref(), Some(&*old), "the node judges it, not us");
		assert_eq!(heard.len(), 1, "said once: {heard:?}");
		assert_eq!(heard[0].0, "john", "who to sign in as, if it comes to that");
		assert!(
			heard[0].1.contains("isn't enrolled"),
			"the door's own reason: {}",
			heard[0].1
		);
	}

	/// The JSON GET's two shapes of not-here: the node's own 404, and
	/// chunk's `403 NotFound` for an id this session has no window on.
	/// Neither is an error to carry up — a refusal that *is* one comes back
	/// in the node's own words, which is what [`reason`] is for.
	#[tokio::test]
	async fn a_json_get_reads_not_here_two_ways_and_a_no_in_words() {
		#[derive(Deserialize, Debug, PartialEq)]
		struct Step {
			n: u64,
		}
		let (cfg, asked) = media_door(200, r#"{"n":3}"#);
		assert_eq!(
			get_json::<Step>(&cfg, "/chunk/history/konud_gabov", Some("tok")).await,
			Ok(Some(Step { n: 3 }))
		);
		assert!(
			asked
				.lock()
				.unwrap()
				.0
				.starts_with("GET /chunk/history/konud_gabov"),
			"a GET, at the endpoint it was given"
		);
		let (cfg, _) = media_door(404, "");
		assert_eq!(get_json::<Step>(&cfg, "/x", None).await, Ok(None));
		let (cfg, _) = media_door(403, r#""NotFound""#);
		assert_eq!(get_json::<Step>(&cfg, "/x", None).await, Ok(None));
		let (cfg, _) = media_door(403, r#""AuthError""#);
		assert_eq!(
			get_json::<Step>(&cfg, "/x", None).await,
			Err(r#"403: "AuthError""#.into())
		);
		let (cfg, _) = media_door(200, "not json");
		assert!(get_json::<Step>(&cfg, "/x", None).await.is_err());
		// …and the empty POST, for the doors that do something rather than
		// take something
		let (cfg, asked) = media_door(200, "");
		assert_eq!(
			post_empty(&cfg, "/chunk/rebuild", Some("tok")).await,
			Ok(())
		);
		assert!(asked.lock().unwrap().0.starts_with("POST /chunk/rebuild"));
		let (cfg, _) = media_door(500, "");
		assert_eq!(
			post_empty(&cfg, "/x", None).await,
			Err("the node answered 500".into())
		);
	}
}
