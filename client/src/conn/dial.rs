//! Getting onto the wire and waiting out an outage: the dial, the backoff,
//! and the offline wait that keeps journaling while nobody answers.
//!
//! The transport lives here too — one TLS stack for the websocket and for
//! the hand-rolled HTTP (`super::http`), so the core has exactly one
//! [`tls_config`].

use std::{sync::Arc, time::Duration};

use log::{debug, error, info};
use tokio::{
	io::{AsyncRead, AsyncWrite},
	net::TcpStream,
	sync::mpsc,
	time,
};
use tokio_rustls::{
	TlsConnector,
	rustls::{ClientConfig, RootCertStore, pki_types::ServerName},
};
use tokio_tungstenite::{
	WebSocketStream, client_async,
	tungstenite::{handshake::client::generate_key, http::Request},
};

use super::{
	Command, Config, Event, Handle, Status, Uploads, publish_pending, queue, queue_upload,
	renew::Renewal,
	session::{Session, Wire},
	sweep,
};
use crate::{journal::Journal, pocket::Pocket};

/// Mirrors `SocketDB.timeout_ms`
const BACKOFF_START: Duration = Duration::from_secs(10);
const BACKOFF_MAX: Duration = Duration::from_secs(60);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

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
	let (ev_tx, ev_rx) = mpsc::unbounded_channel();
	tokio::spawn(run(cfg, token, journal, uploads, cmd_rx, ev_tx));
	(Handle(cmd_tx), ev_rx)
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

pub(super) async fn open(cfg: &Config) -> Result<Stream, String> {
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
