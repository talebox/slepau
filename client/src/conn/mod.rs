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
//!
//! The seams behind this facade: `dial` gets onto the wire and waits out
//! an outage, `session` owns one connected socket, `pocket` carries the
//! campsite and freshness exchanges, `http` is the one hand-rolled HTTP
//! and TLS stack, and `renew` keeps the token alive.

mod dial;
mod http;
mod pocket;
mod renew;
mod session;

#[cfg(test)]
mod tests;

use std::{future::Future, path::PathBuf, pin::Pin, sync::Arc};

use log::{debug, error, warn};
use tokio::sync::{mpsc, oneshot};
#[cfg(test)]
use tokio_tungstenite::WebSocketStream;

pub(crate) use self::{
	dial::{Stream, connect},
	http::{Body, send_body},
};
pub use self::{
	dial::{spawn, spawn_with, tls_config},
	http::{
		MEDIA_POST, NodeUploader, delete_json, get_json, get_raw, login, post_empty,
		post_raw, post_raw_with, reason, send_raw, upload_timeout,
	},
	renew::{
		DEVICE_KEY_FILE, TOKEN_FILE, due, keep_fresh, keep_fresh_with, refresh,
		refresh_ahead, renew_saved,
	},
};
use crate::{
	journal::{Journal, Outcome},
	proto::SocketMessage,
	upload::{Spool, Upload},
};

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
	/// Where this device's [`crate::pocket::Pocket`] lives — the registers, requests,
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
