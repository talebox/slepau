//! Getting onto the wire and waiting out an outage: the dial plan, the
//! per-target failure windows, and the offline wait that keeps journaling
//! while nobody answers.
//!
//! The plan is a pure function of the family's record plus the reach cache
//! (`crate::family::FamilyCell::plan`), consumed here in two pieces:
//! [`Failover`] remembers which roads failed and when they may be tried
//! again, and the `run` loop walks the plan in order, so a dead seed costs
//! one dial and the next box's turn comes immediately. When every road is
//! in its window the loop falls back to the old overall backoff (10s, ×1.3,
//! capped at 60s) and [`offline_wait`] keeps the journal open for business.
//!
//! The connect prologue also repairs: the box that just answered is asked
//! for `GET /f/<its own root>` through [`crate::family::source::AtBase`],
//! and the answer is offered to the cell under boot's verify/fence rules —
//! never fatally to the session. [`TlsFetch`] is the wire half that makes
//! an `https://` directory or box askable; `http://` delegates to the pure
//! fetcher.
//!
//! When every road has failed, the same fetch asks a *directory* for the
//! family's reach cards (`GET /f/<root>/at` through
//! [`crate::family::source::Directory`]) and hands each to the cell — the
//! other half of the dead-seed repair, for a box whose beacons were never
//! heard. [`crate::conn::Config::over`] runs the same step once at the boot
//! door, when the record names nowhere to dial at all, so a no-road family
//! is not refused before the card door is tried. A fetched card joins the
//! plan only through the seed-then-card rule, so it is never dialed before a
//! record seed.
//!
//! The transport lives here too — one TLS stack for the websocket and for
//! the hand-rolled HTTP (`super::http`), so the core has exactly one
//! [`tls_config`].

use std::{
	collections::HashMap,
	io::{Read, Write},
	net::{TcpStream as StdTcp, ToSocketAddrs},
	sync::Arc,
	time::Duration,
};

use log::{debug, error, info};
use tokio::{
	io::{AsyncRead, AsyncWrite},
	net::TcpStream,
	sync::{mpsc, watch},
	time::{self, Instant},
};
use tokio_rustls::{
	TlsConnector,
	rustls::{
		ClientConfig, ClientConnection, RootCertStore, StreamOwned, pki_types::ServerName,
	},
};
use tokio_tungstenite::{
	WebSocketStream, client_async,
	tungstenite::{handshake::client::generate_key, http::Request},
};

use super::{
	Command, Config, Event, Handle, Status, Target, Uploads, publish_pending, queue,
	queue_upload,
	renew::Renewal,
	session::{Session, Wire},
	sweep,
};
use crate::{
	family::{
		FamilyCell, Fence,
		source::{
			AtBase, Directory, Fetch, HttpAnswer, Plain, RecordSource, SourceError, bases_from,
		},
	},
	journal::Journal,
	pocket::Pocket,
};

/// Mirrors `SocketDB.timeout_ms`
const BACKOFF_START: Duration = Duration::from_secs(10);
const BACKOFF_MAX: Duration = Duration::from_secs(60);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// How long one road that failed sits out before it is offered again. The
/// longest of the all-dead backoffs, so a dead seed cannot re-cost the
/// ladder every cycle while the other roads are still being walked.
const TARGET_WINDOW: Duration = BACKOFF_MAX;

/// Why a session ended
pub(super) enum Exit {
	/// The app asked us to stop
	Shutdown,
	/// Try again (after a backoff, unless the token changed)
	Reconnect { now: bool },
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
	let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
	let (fwd_tx, fwd_rx) = mpsc::unbounded_channel();
	// The wire's health, kept beside its events: a status becomes something
	// a holder of the handle can await (`Handle::online`) without draining
	// the event stream the app already pumps. This task ends with the wire,
	// and that is how `online` learns that online is never coming.
	let (status_tx, status_rx) = watch::channel(Status::Connecting);
	tokio::spawn(async move {
		while let Some(event) = ev_rx.recv().await {
			if let Event::Status(status) = &event {
				status_tx.send_replace(status.clone());
			}
			if fwd_tx.send(event).is_err() {
				break;
			}
		}
	});
	tokio::spawn(run(cfg, token, journal, uploads, cmd_rx, ev_tx));
	(
		Handle {
			cmd: cmd_tx,
			status: status_rx,
		},
		fwd_rx,
	)
}

/// The dial ladder's memory: when each road may be tried again, and the
/// all-dead backoff that is today's loop, unchanged.
///
/// A road that failed is out for [`TARGET_WINDOW`]; [`Failover::pick`] asks
/// the connection's plan for the first road not in a window. When every
/// road is in one, [`Failover::wait`] says how long — the window's own
/// remainder, or the growing backoff, whichever is sooner — and
/// [`Failover::grow`] nudges the backoff through the old 10s → ×1.3 → 60s
/// ladder. A box answering, a poke or a fresh token clears the windows:
/// "try now" means the whole plan, not the remainder of a penalty.
pub(super) struct Failover {
	windows: HashMap<String, Instant>,
	backoff: Duration,
}

impl Failover {
	fn new() -> Self {
		Self {
			windows: HashMap::new(),
			backoff: BACKOFF_START,
		}
	}

	/// The next road the plan offers, if one is due.
	fn pick(&mut self, cfg: &Config) -> Option<Target> {
		let now = Instant::now();
		let failed: Vec<String> = self
			.windows
			.iter()
			.filter(|(_, until)| **until > now)
			.map(|(base, _)| base.clone())
			.collect();
		cfg.targets(&failed).into_iter().next()
	}

	/// This road didn't answer. It sits out its window.
	fn failed(&mut self, target: &Target) {
		self
			.windows
			.insert(target.base.clone(), Instant::now() + TARGET_WINDOW);
	}

	/// A box answered: the ladder resets, and the backoff goes home.
	fn answered(&mut self) {
		self.windows.clear();
		self.backoff = BACKOFF_START;
	}

	/// Try the whole plan now — a poke, a fresh token, a renew.
	fn reset(&mut self) { self.windows.clear(); }

	/// How long to wait when every road is in a window.
	fn wait(&self) -> Duration {
		let now = Instant::now();
		let soonest = self
			.windows
			.values()
			.filter(|until| **until > now)
			.min()
			.copied();
		match soonest {
			Some(until) => (until - now).min(self.backoff),
			None => self.backoff,
		}
	}

	fn grow(&mut self) {
		self.backoff = Duration::from_secs_f64(
			(self.backoff.as_secs_f64() * 1.3).min(BACKOFF_MAX.as_secs_f64()),
		);
	}
}

async fn run(
	mut cfg: Config,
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
	let mut failover = Failover::new();
	// The first failure of an outage is news; the retries after it aren't
	let mut outage_told = false;
	// The session's renewal at the answering box, remembered across reconnects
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

		// The plan: the answering box first, then the family's other roads.
		// Every road in a failure window means every road has been tried:
		// fall back to today's overall backoff, in full.
		let Some(target) = failover.pick(&cfg) else {
			ev_tx
				.send(Event::Status(Status::Offline(
					"Connection lost, reconnecting…".into(),
				)))
				.ok();
			// Every road this plan offers — every record seed, then every
			// card it already held — has just failed. That is the moment to
			// ask a directory whether the box has published a card nobody
			// has heard yet (the NAT/dead-seed repair). It runs off the
			// worker like `repair`, lands in the cache under the same
			// verify/record/newer-secs rules, and `roads` is untouched: a
			// fetched card becomes a road only once it is offered, and it is
			// offered only when every record seed for its box has failed.
			if let Some(family) = cfg.family.clone() {
				ask_directory_for_cards(family);
			}
			let wait = failover.wait();
			failover.grow();
			match offline_wait(
				wait,
				&mut journal,
				uploads.as_ref(),
				&mut token,
				&mut cmd_rx,
				&ev_tx,
			)
			.await
			{
				Woke::Stop => break,
				Woke::Elapsed => {},
				// "Try now" is the whole plan, not the rest of a penalty.
				Woke::Poke | Woke::Token => failover.reset(),
			}
			continue;
		};
		cfg.target = target.clone();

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
				failover.answered();
				outage_told = false;
				if let Some(family) = cfg.family.clone() {
					family.answered(&target);
					// The first contact repairs: the box that answered is
					// asked for its own record, and the answer rides the
					// boot fence. Never fatal to the session.
					repair(family, cfg.target.base.clone());
				}
				info!("Connected to {}{}", cfg.target.base, cfg.stream);
				Session::new(ws, &cfg, uploads.as_ref(), Wire {
					journal: &mut journal,
					pocket: &mut pocket,
					token: &mut token,
					renewal: &mut renewal,
					renew_tx: &renew_tx,
					renew_rx: &mut renew_rx,
					cmd_rx: &mut cmd_rx,
					ev_tx: &ev_tx,
				})
				.run()
				.await
			},
			// A fresh token arrived mid-dial: try again with it, now,
			// across the whole plan.
			Dialed::Retry => {
				failover.reset();
				continue;
			},
			Dialed::Shutdown => break,
			Dialed::Failed(err) => {
				failover.failed(&target);
				ev_tx.send(Event::Status(Status::Offline(err.clone()))).ok();
				if outage_told {
					debug!("Still can't reach {}: {err}", cfg.target.base);
				} else {
					outage_told = true;
					info!("Couldn't reach {}: {err}", cfg.target.base);
				}
				// The next road's turn comes immediately. The failed one's
				// window is what keeps it from re-costing every cycle.
				continue;
			},
		};

		match exit {
			Exit::Shutdown => break,
			// A renew or a poke: the whole plan, now.
			Exit::Reconnect { now: true } => failover.reset(),
			// The wire died on this box; the next dial takes the next road.
			Exit::Reconnect { now: false } => failover.failed(&target),
		}
	}
	info!("Core stopped.");
}

/// **The connect prologue's repair**: ask the box that just answered for
/// `/f/<its own root>` and offer the answer to the family, under boot's
/// verify/fence rules. Runs off the runtime's worker (the fetcher is
/// blocking), and every outcome — a box that doesn't serve it, a wire that
/// times out, a record behind the cache, a fork it loses — is a log line,
/// never fatal to the session.
fn repair(family: Arc<FamilyCell>, base: String) {
	let root = family.root();
	tokio::task::spawn_blocking(move || {
		let source = AtBase::with_fetch(base.clone(), Arc::new(TlsFetch));
		match source.record(&root) {
			Ok(candidate) => match family.repair(&candidate) {
				Ok(Fence::Adopt) => info!(
					"{base} moved the family's record to epoch {}.",
					family.epoch()
				),
				Ok(verdict) => {
					debug!("{base}'s record didn't move the family ({verdict:?}).")
				},
				Err(err) => debug!("{base}'s record wasn't adopted: {err}"),
			},
			Err(err) => debug!("{base} didn't answer for the family's record: {err}"),
		}
	});
}

/// **The directories the card door asks**: the configured bases
/// (`TALEBOX_DIRECTORY`, the compiled default when unset), spoken to by the
/// one TLS fetcher. An off or empty list is no base at all — the door then
/// finds no card rather than failing, exactly as [`Directory::cards`] says.
pub(crate) fn directory_of_env() -> Directory {
	let bases = bases_from(std::env::var("TALEBOX_DIRECTORY").ok().as_deref());
	Directory::with_fetch(bases, Arc::new(TlsFetch))
}

/// **The one card door.** Ask the directories for the family's reach cards
/// and take what verifies ([`FamilyCell::take_cards`]). Both halves of the
/// dead-seed repair are this call — [`Config::over`]'s no-road door, and
/// `run`'s all-roads-failed branch — so a card becomes a road by exactly one
/// rule, whatever road it arrived by. Returns how many cards moved the
/// cache.
///
/// Blocking, as the boot ladder's own fetches are; `run` calls it on the
/// blocking pool. Every failure — no directory, an empty list, a card the
/// cache refused — is a log line there, never fatal to the session.
pub(super) fn take_cards_from(family: &FamilyCell, directory: &Directory) -> usize {
	let moved = family.take_cards(directory);
	if moved > 0 {
		info!("A directory answered {moved} new reach card(s); the plan will use them.");
	}
	moved
}

/// The dead-seed repair's other half, on the blocking pool: ask the
/// configured directories and fill the cache, so the next [`Failover::pick`]
/// can plan a road nobody had heard of. The boot door
/// ([`Config::over`]) runs the same [`take_cards_from`] synchronously, since
/// it is already on the boot thread.
fn ask_directory_for_cards(family: Arc<FamilyCell>) {
	tokio::task::spawn_blocking(move || {
		take_cards_from(&family, &directory_of_env());
	});
}

/// What [`dial`] came back with.
// A dial's own answer, alive for one call: the caller drops it at once, so
// boxing the socket would buy an allocation per dial and save nothing.
#[allow(
	clippy::large_enum_variant,
	reason = "a dial's own answer, alive for one call — boxing would add an allocation per dial"
)]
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

/// How the offline wait ended — the caller acts on it, so plain `bool`
/// isn't enough: a poke or a token deserves "try the whole plan now", while
/// an elapsed timer just walks into the ordinary next cycle.
enum Woke {
	Elapsed,
	Poke,
	Token,
	Stop,
}

/// Accepts commands for `wait`. [`Woke::Stop`] when the app asked us to stop.
async fn offline_wait(
	wait: Duration,
	journal: &mut Journal,
	uploads: Option<&Uploads>,
	token: &mut Option<String>,
	cmd_rx: &mut mpsc::UnboundedReceiver<Command>,
	ev_tx: &mpsc::UnboundedSender<Event>,
) -> Woke {
	let until = time::sleep(wait);
	tokio::pin!(until);
	loop {
		tokio::select! {
			_ = &mut until => return Woke::Elapsed,
			c = cmd_rx.recv() => match c {
				None | Some(Command::Shutdown) => return Woke::Stop,
				// A fresh token means try now, not in a minute. Losing it
				// here would reconnect us as nobody.
				Some(Command::SetToken(v)) => {
					*token = v;
					return Woke::Token;
				},
				// Coming back to the app is the same news: try now, not in a minute
				Some(Command::Poke) => return Woke::Poke,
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

/// The one TLS config for everything that dials a box: the websocket here,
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

pub(super) async fn open(target: &Target) -> Result<Stream, String> {
	let (host, port) = (target.host.clone(), target.port);
	let tcp = time::timeout(CONNECT_TIMEOUT, TcpStream::connect((host.as_str(), port)))
		.await
		.map_err(|_| format!("{host}:{port} didn't answer"))?
		.map_err(|err| format!("{host}:{port}: {err}"))?;
	tcp.set_nodelay(true).ok();
	if !target.tls {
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
	let target = &cfg.target;
	let stream = open(target).await?;
	let scheme = if target.tls { "wss" } else { "ws" };
	let authority = target.authority();
	// A hand-built request is taken as-is: tungstenite only fills these in
	// when it builds the request itself
	let mut req = Request::builder()
		.uri(format!("{scheme}://{authority}{}", cfg.stream))
		.header("Host", authority)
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
		.map_err(|err| format!("Bad request for {}: {err}", target.base))?;
	let (ws, _) = time::timeout(CONNECT_TIMEOUT, client_async(req, stream))
		.await
		.map_err(|_| format!("{} didn't finish the handshake", target.base))?
		.map_err(|err| format!("{}: {err}", target.base))?;
	Ok(ws)
}

// The fetch the boot ladder and the repair use

/// One GET's whole budget, matching `family::source`'s plain fetcher.
const FETCH_TIMEOUT: Duration = Duration::from_secs(10);

/// The most answer the ladder will read, matching `family::source`.
const ANSWER_MAX: usize = 64 * 1024;

/// **The source's `Fetch`, with TLS.** `family::source`'s [`Plain`] speaks
/// `http://` only and refuses `https://` by name; this is the wire half F3
/// injects through `Directory::with_fetch`/`AtBase::with_fetch`, so a
/// directory or a box behind a real certificate is askable at boot and at
/// first contact.
///
/// Blocking on purpose: boot and repair run before (or beside) the
/// connection's own socket, and the one TLS stack is [`tls_config`], the
/// same one the websocket dials with.
pub struct TlsFetch;

impl Fetch for TlsFetch {
	fn get(&self, url: &str) -> Result<HttpAnswer, SourceError> {
		if url.starts_with("http://") {
			return Plain.get(url);
		}
		let target = Target::parse(url).map_err(|err| SourceError::Transport {
			base: url.to_string(),
			detail: err.to_string(),
		})?;
		if !target.tls {
			return Plain.get(url);
		}
		fetch_tls(&target)
	}
}

fn fetch_tls(target: &Target) -> Result<HttpAnswer, SourceError> {
	let transport = |err: String| SourceError::Transport {
		base: target.base.clone(),
		detail: err,
	};
	let addr = (target.host.as_str(), target.port)
		.to_socket_addrs()
		.map_err(|err| transport(format!("{} doesn't resolve: {err}", target.host)))?
		.next()
		.ok_or_else(|| transport(format!("{} resolves to no address", target.host)))?;
	let tcp = StdTcp::connect_timeout(&addr, FETCH_TIMEOUT)
		.map_err(|err| transport(err.to_string()))?;
	tcp.set_read_timeout(Some(FETCH_TIMEOUT)).ok();
	tcp.set_write_timeout(Some(FETCH_TIMEOUT)).ok();
	let name = ServerName::try_from(target.host.clone())
		.map_err(|_| transport(format!("'{}' is not a valid server name", target.host)))?;
	let conn = ClientConnection::new(tls_config(), name)
		.map_err(|err| transport(err.to_string()))?;
	let mut stream = StreamOwned::new(conn, tcp);
	let request = format!(
		"GET {} HTTP/1.1\r\nhost: {}\r\naccept: application/json\r\n\
		 connection: close\r\n\r\n",
		target.path(),
		target.authority()
	);
	stream
		.write_all(request.as_bytes())
		.map_err(|err| transport(err.to_string()))?;
	let mut raw = Vec::new();
	stream
		.take(ANSWER_MAX as u64 + 1)
		.read_to_end(&mut raw)
		.map_err(|err| transport(err.to_string()))?;
	if raw.len() > ANSWER_MAX {
		return Err(transport(format!("the answer is over {ANSWER_MAX} bytes")));
	}
	let split = raw
		.windows(4)
		.position(|window| window == b"\r\n\r\n")
		.ok_or_else(|| transport("no HTTP head in the answer".to_string()))?;
	let head = std::str::from_utf8(&raw[..split])
		.map_err(|_| transport("the HTTP head isn't text".to_string()))?;
	let status = head
		.lines()
		.next()
		.and_then(|line| line.split_whitespace().nth(1))
		.and_then(|code| code.parse::<u16>().ok())
		.ok_or_else(|| transport("the status line doesn't read".to_string()))?;
	let body = String::from_utf8(raw[split + 4..].to_vec())
		.map_err(|_| transport("the answer isn't UTF-8".to_string()))?;
	Ok(HttpAnswer { status, body })
}

#[cfg(test)]
mod tests {
	//! F3's live half against real loopback sockets: the per-target window
	//! and the all-dead backoff, the seed-before-card order on the wire, and
	//! the rule that an HTTP answer never causes a hop while a dead wire
	//! does. The pure plan cells live beside [`crate::family`]'s.

	use std::sync::atomic::{AtomicUsize, Ordering};

	use ed25519_dalek::{Signer, SigningKey};
	use tokio::io::{AsyncReadExt, AsyncWriteExt};

	use super::*;
	use crate::{
		conn::{Config, get_raw},
		family::{Boot, BootOrigin, store::Store},
		record::SignedRecord,
		test_env::TmpDir,
	};

	fn pen() -> SigningKey { SigningKey::from_bytes(&rand::random()) }

	fn key_of(pen: &SigningKey) -> [u8; 32] { pen.verifying_key().to_bytes() }

	fn sign(text: &str, root: &SigningKey) -> SignedRecord {
		let mut payload = b"talebox-doc-v1".to_vec();
		payload.extend_from_slice(&(text.len() as u32).to_le_bytes());
		payload.extend_from_slice(text.as_bytes());
		SignedRecord {
			doc: text.to_string(),
			root: key_of(root),
			sig: root.sign(&payload).to_bytes(),
		}
	}

	/// A cell over a signed record naming `boxes`, all at their real
	/// loopback addresses.
	fn cell(tmp: &TmpDir, boxes: &[(&str, &SigningKey, &str)]) -> Arc<FamilyCell> {
		let root = pen();
		let mut body = format!(
			"format = 1\nepoch = 1\nroot = \"ed25519:{}\"\n",
			hex::encode(key_of(&root))
		);
		for (name, box_pen, at) in boxes {
			body.push_str(&format!(
				"\n[boxes.{name}]\nkey = \"ed25519:{}\"\nat = [\"{at}\"]\nroot = false\n\
				 blind = false\nmobile = false\n",
				hex::encode(key_of(box_pen))
			));
		}
		let signed = sign(&body, &root);
		let record = signed.verify(&key_of(&root)).unwrap();
		let store = Store::open(&**tmp).unwrap();
		FamilyCell::from_boot(store, Boot {
			signed,
			record,
			origin: BootOrigin::Source("test".into()),
			behind: Vec::new(),
		})
	}

	fn cfg_over(family: Arc<FamilyCell>) -> Config {
		let target = family.first_target().unwrap();
		Config {
			target,
			stream: "/chunk/stream".into(),
			brotli: false,
			primary: false,
			pocket: None,
			family: Some(family),
			connector: None,
		}
	}

	/// A real loopback HTTP door that counts every request and answers the
	/// same status. Runs until the test drops the runtime.
	async fn stub(status: u16, body: &'static str, hits: Arc<AtomicUsize>) -> String {
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let base = format!("http://{}", listener.local_addr().unwrap());
		tokio::spawn(async move {
			loop {
				let Ok((mut stream, _)) = listener.accept().await else {
					return;
				};
				hits.fetch_add(1, Ordering::SeqCst);
				let mut raw = [0u8; 4096];
				// The stub answers the same status whatever arrived: one read
				// is enough to let the request land, and whether it was short
				// or closed is nothing this test asserts on.
				#[allow(clippy::unused_io_amount)]
				stream.read(&mut raw).await.ok();
				let reply = format!(
					"HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
					body.len()
				);
				stream.write_all(reply.as_bytes()).await.ok();
			}
		});
		base
	}

	/// An address nobody is listening on: bound once and given straight back.
	async fn vacant() -> String {
		let held = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		format!("http://{}", held.local_addr().unwrap())
	}

	/// The plan walks its roads and a failed one costs one dial, not a wait:
	/// the next box's turn is immediate, and only when every road is spent
	/// does the old all-dead backoff (10 s → ×1.3 → 60 s) take over.
	#[tokio::test(start_paused = true)]
	async fn a_failed_road_sits_out_its_window_and_the_ladder_moves_on() {
		let tmp = TmpDir::new("client_dial", "ladder");
		let (anna, bob) = (pen(), pen());
		let cell = cell(&tmp, &[
			("anna", &anna, "http://anna.example:4000"),
			("bob", &bob, "http://bob.example:4000"),
		]);
		let cfg = cfg_over(cell);
		let mut failover = Failover::new();

		let first = failover.pick(&cfg).expect("a road");
		assert_eq!(first.base, "http://anna.example:4000");
		failover.failed(&first);
		let second = failover.pick(&cfg).expect("the next road is due now");
		assert_eq!(second.base, "http://bob.example:4000");
		failover.failed(&second);
		assert!(
			failover.pick(&cfg).is_none(),
			"every road sits out its window"
		);

		let first_wait = failover.wait();
		assert!(
			first_wait <= BACKOFF_START,
			"the all-dead wait starts at the old backoff: {first_wait:?}"
		);
		failover.grow();
		assert!(failover.wait() > BACKOFF_START, "and grows from there");

		// The window runs out and the first road is offered again.
		time::advance(TARGET_WINDOW + Duration::from_secs(1)).await;
		assert_eq!(
			failover.pick(&cfg).expect("the window lapsed").base,
			"http://anna.example:4000"
		);
	}

	/// A 4xx is the box's word, not a lost wire: the helper returns it and
	/// never touches the next box. (A 5xx is the same — the plan's rule is
	/// "an HTTP answer", any answer.)
	#[tokio::test]
	async fn an_http_answer_never_causes_a_hop() {
		let tmp = TmpDir::new("client_dial", "no_hop");
		let (anna, bob) = (pen(), pen());
		let anna_hits = Arc::new(AtomicUsize::new(0));
		let bob_hits = Arc::new(AtomicUsize::new(0));
		let anna_at = stub(403, "not for you", anna_hits.clone()).await;
		let bob_at = stub(200, "fine", bob_hits.clone()).await;
		let cell = cell(&tmp, &[("anna", &anna, &anna_at), ("bob", &bob, &bob_at)]);
		let cfg = cfg_over(cell);

		let (status, body) = get_raw(&cfg, "/x", None).await.expect("an answer");
		assert_eq!(status, 403);
		assert_eq!(body, b"not for you");
		assert_eq!(
			anna_hits.load(Ordering::SeqCst),
			1,
			"the first box was asked"
		);
		assert_eq!(
			bob_hits.load(Ordering::SeqCst),
			0,
			"an HTTP refusal is not a hop"
		);
	}

	/// A wire that doesn't answer is a hop: the next box's answer comes back.
	#[tokio::test]
	async fn a_dead_targets_wire_steps_to_the_next_box() {
		let tmp = TmpDir::new("client_dial", "hop");
		let (anna, bob) = (pen(), pen());
		let dead = vacant().await;
		let bob_hits = Arc::new(AtomicUsize::new(0));
		let bob_at = stub(200, "from bob", bob_hits.clone()).await;
		let cell = cell(&tmp, &[("anna", &anna, &dead), ("bob", &bob, &bob_at)]);
		let cfg = cfg_over(cell);

		let (status, body) = get_raw(&cfg, "/x", None).await.expect("the next box");
		assert_eq!(status, 200);
		assert_eq!(body, b"from bob");
		assert_eq!(bob_hits.load(Ordering::SeqCst), 1);
	}
}
