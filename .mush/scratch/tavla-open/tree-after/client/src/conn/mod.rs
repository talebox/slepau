//! The one connection to the family's boxes.
//!
//! Reconnect backoff mirrors `SocketDB`'s (10s, ×1.3, capped at 60s); on top
//! of it, each target ([`Target`]) carries its own failure window, so one
//! dead seed does not re-cost the ladder every cycle. A session that dies
//! re-dials the next target; the plan comes from the family's record
//! ([`crate::family::FamilyCell`]) — a key, never a server.
//! On every (re)connect the journal drains **before anything else**: the
//! owner hears what happened offline before it hears what we want now.
//!
//! After the drain, the pocket speaks (`crate::union`): `union/pickup`
//! collects whatever the box was holding for us, then `union/offer` and
//! `union/cargo` deliver what we carry for other people. The own-queue
//! path is untouched — a carried entry rides the exchange, never the
//! drain, and [`Event::Pending`] counts this device's own writes exactly
//! as before, because a write John carries for Anna is not John's promise.
//!
//! The session also keeps itself alive: near its cliff — or past it, when
//! the box answers the whoami probe with `public` — it asks the box that
//! answered for a fresh one ([`refresh`]), signed by this device, and
//! reconnects with the answer. The app hears [`Event::Token`] and persists
//! it; only when the door says no does anyone hear [`Status::SignedOut`].
//!
//! The seams behind this facade: `dial` gets onto the wire, owns the dial
//! plan and waits out an outage, `session` owns one connected socket,
//! `pocket` carries the campsite and freshness exchanges, `http` is the one
//! hand-rolled HTTP and TLS stack, and `renew` keeps the token alive.

mod dial;
mod http;
mod pocket;
mod renew;
mod session;

#[cfg(test)]
mod tests;

use std::{future::Future, path::PathBuf, pin::Pin, sync::Arc};

use log::{debug, error, warn};
use tokio::sync::{mpsc, oneshot, watch};
#[cfg(test)]
use tokio_tungstenite::WebSocketStream;

pub(crate) use self::{
	dial::{Stream, connect},
	http::{Body, send_body},
};
pub use self::{
	dial::{TlsFetch, spawn, spawn_with, tls_config},
	http::{
		MEDIA_POST, NodeUploader, delete_json, get_json, get_raw, login, post_empty,
		post_raw, post_raw_with, reason, send_raw, upload_timeout,
	},
	renew::{
		DEVICE_KEY_FILE, TOKEN_FILE, due, keep_fresh, keep_fresh_at, keep_fresh_with,
		refresh, refresh_ahead, renew_saved,
	},
};
pub use crate::family::{Target, TargetError};
use crate::{
	family::{FamilyCell, source::Directory},
	journal::{Journal, Outcome},
	proto::SocketMessage,
	upload::{Spool, Upload},
};

/// The connected box. The plan is [`Config::targets`]: the answering box
/// first, then the family's other boxes, or the single compat target.
#[derive(Clone, Debug)]
pub struct Config {
	/// Where this connection is standing right now. `run` rotates it as the
	/// dial plan moves; a one-shot caller sets it to its first planned road.
	pub target: Target,
	/// The service's socket path on that box, e.g. `/chunk/stream`
	pub stream: String,
	/// chunk speaks brotli-compressed binary replies; everyone else text
	pub brotli: bool,
	/// Is this the connection the journal belongs to?
	///
	/// The core holds one of those, and — since the app carries kurji's
	/// stream as well as chunk's — possibly others that only carry reads.
	/// A secondary connection skips the whoami probe and the seal poll:
	/// both are questions about the *box*, already asked and answered on
	/// the primary, and a service that doesn't recognize them would log an
	/// error for a question nobody needed to ask twice.
	pub primary: bool,
	/// Where this device's [`crate::pocket::Pocket`] lives — the registers, requests,
	/// envelopes and payload bytes it carries between boxes (D5–D7).
	/// `None` is a core that syncs its own writes and carries no freshness,
	/// which is every secondary connection and every caller from before
	/// there were pockets.
	pub pocket: Option<std::path::PathBuf>,
	/// The family this connection serves: the record in force, its boxes and
	/// `last_good`. `None` is the address-shaped compatibility construction
	/// ([`Config::at`]) — one target, no plan, no repair road. The app moved
	/// off it in F5 and every product lane boots key-first; what still hands
	/// it an address is `dacru`'s no-family road, the in-tree tests, and
	/// `client_headless`'s `TALEBOX_AT` (the e2e Gate's instrument).
	pub family: Option<Arc<FamilyCell>>,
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
// The seam's signature itself: a boxed connector future, spelled here
// where the newtype is defined. An alias would only move it away.
#[allow(
	clippy::type_complexity,
	reason = "the test connector's boxed future, spelled once where the newtype is"
)]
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
	/// **The compatibility constructor: one address, one target.** The app's
	/// `core.rs` and dacru's un-migrated one-shot doors still build
	/// address-shaped connections; this is the one spelling left for them,
	/// and it is deliberately bare — no family means no plan, no cards, no
	/// first-contact repair.
	///
	/// **Burn-down owner: F5** migrates the app off it (`core/family.rs`
	/// carries the family cell); F7 sweeps whatever remains, per
	/// `docs/family_client.md`'s retire table rows 1 and 9.
	pub fn at(
		node: impl Into<String>,
		stream: impl Into<String>,
		brotli: bool,
		primary: bool,
	) -> Result<Self, TargetError> {
		Ok(Self {
			target: Target::parse(&node.into())?,
			stream: stream.into(),
			brotli,
			primary,
			pocket: None,
			family: None,
			#[cfg(test)]
			connector: None,
		})
	}

	/// A connection over a booted family, standing on the first road the
	/// plan offers.
	///
	/// When the record names nowhere to dial, the card door is asked before
	/// the answer is no: the configured directories' reach cards are taken
	/// and the plan is read again ([`Config::over_with`]), so a box whose
	/// peer published a card is still reachable. This is blocking, exactly
	/// as the boot ladder's own fetches are, and it runs only in the no-road
	/// case. `Err` is [`TargetError::NoRoad`]: neither the record nor the
	/// directories left a road — the app shows that sentence instead of a
	/// URL prompt.
	pub fn over(
		family: Arc<FamilyCell>,
		stream: impl Into<String>,
		brotli: bool,
		primary: bool,
	) -> Result<Self, TargetError> {
		Self::over_with(family, stream, brotli, primary, &dial::directory_of_env())
	}

	/// [`Config::over`], with the directories the no-road door asks injected:
	/// the configured list in production, a loopback stub in a test. The
	/// record's own road wins; only a record that names nowhere to dial asks
	/// the directory for the family's reach cards and re-plans
	/// ([`dial::take_cards_from`]) — a card is a repair, never the first word.
	pub(crate) fn over_with(
		family: Arc<FamilyCell>,
		stream: impl Into<String>,
		brotli: bool,
		primary: bool,
		directory: &Directory,
	) -> Result<Self, TargetError> {
		let target = match family.first_target() {
			Some(target) => target,
			None => {
				dial::take_cards_from(&family, directory);
				family.first_target().ok_or(TargetError::NoRoad)?
			},
		};
		Ok(Self {
			target,
			stream: stream.into(),
			brotli,
			primary,
			pocket: None,
			family: Some(family),
			#[cfg(test)]
			connector: None,
		})
	}

	/// **The dial plan for this connection**: the family's roads with this
	/// connection's current target first (the answering box), or the one
	/// compat target. `failed` are the roads already tried this cycle —
	/// [`crate::family::reach::roads`]' own list, so a box's card is offered
	/// only once its seeds are spent.
	pub fn targets(&self, failed: &[String]) -> Vec<Target> {
		match &self.family {
			Some(family) => {
				let mut plan = family.plan(failed);
				match plan.iter().position(|t| *t == self.target) {
					Some(at) => plan.swap(0, at),
					None if !failed.contains(&self.target.base) => {
						plan.insert(0, self.target.clone())
					},
					None => {},
				}
				plan
			},
			None if failed.contains(&self.target.base) => Vec::new(),
			None => vec![self.target.clone()],
		}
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
pub struct Handle {
	cmd: mpsc::UnboundedSender<Command>,
	/// The wire's last-known health, kept where a caller holding only this
	/// handle can wait on it. A read must not land on a wire still dialing
	/// (`app::core::Shell::start_alone`), and the app has no other way to
	/// watch a wire whose events it already pumps.
	status: watch::Receiver<Status>,
}

impl Handle {
	/// Wait until this wire is online — the one moment a read is worth
	/// asking. Answers at once when it is already up, and `false` only when
	/// the task that owned the wire has stopped, so online will never come.
	pub async fn online(&mut self) -> bool {
		loop {
			if matches!(*self.status.borrow(), Status::Online) {
				return true;
			}
			if self.status.changed().await.is_err() {
				return false;
			}
		}
	}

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
		if self.cmd.send(c).is_err() {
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

/// Posts a spooled upload to the box the session is standing on.
///
/// A trait because the host owns the HTTP: the app hands the core an
/// uploader built on the bridge's own transport (cookie, target resolution
/// and all), and the headless core uses [`NodeUploader`].
///
/// `op` is the journal's op id, carried on the request so a retry is one
/// request end to end wherever anybody is reading logs. `target` is the
/// drain's — the answering box, not a stored address.
pub trait Uploader: Send + Sync + 'static {
	fn post(
		&self,
		token: Option<String>,
		target: Target,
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
