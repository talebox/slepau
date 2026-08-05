//! The one connection to the configured home node.
//!
//! Reconnect backoff mirrors `SocketDB`'s (10s, ×1.3, capped at 60s) so
//! the app and the browser behave the same way when the network goes.
//! On every (re)connect the journal drains **before anything else**: the
//! owner hears what happened offline before it hears what we want now.

use std::{
	collections::HashMap,
	sync::Arc,
	time::{Duration, Instant},
};

use futures_util::{SinkExt, StreamExt};
use log::{debug, error, info, warn};
use serde::Deserialize;
use tokio::{
	io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
	net::TcpStream,
	sync::{mpsc, oneshot},
	time,
};
use tokio_rustls::{
	rustls::{pki_types::ServerName, ClientConfig, RootCertStore},
	TlsConnector,
};
use tokio_tungstenite::{
	client_async,
	tungstenite::{handshake::client::generate_key, http::Request, Message},
	WebSocketStream,
};

use crate::{
	journal::{Journal, Outcome},
	proto::{self, MessageType, SocketMessage},
};

/// Mirrors `SocketDB.timeout_ms`
const BACKOFF_START: Duration = Duration::from_secs(10);
const BACKOFF_MAX: Duration = Duration::from_secs(60);
/// A reply that never comes must not latch the drain
const REPLY_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// The configured home node. Members type this once, on first run.
#[derive(Clone, Debug)]
pub struct Config {
	/// `https://host[:port]` — own domain, DDNS, or a WireGuard address
	pub node: String,
	/// The service's socket path on that node, e.g. `/chunk/stream`
	pub stream: String,
	/// chunk speaks brotli-compressed binary replies; everyone else text
	pub brotli: bool,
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
				))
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
}

pub enum Command {
	/// Queue a write. It lands in the journal first, always.
	Write {
		resource: String,
		value: String,
		base: Option<String>,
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
	pub fn shutdown(&self) { self.send(Command::Shutdown); }
	fn send(&self, c: Command) {
		if self.0.send(c).is_err() {
			warn!("Core stopped, command dropped.");
		}
	}
}

/// Starts the core against `cfg`, owning `journal` for the duration.
pub fn spawn(
	cfg: Config,
	token: Option<String>,
	journal: Journal,
) -> (Handle, mpsc::UnboundedReceiver<Event>) {
	let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
	let (ev_tx, ev_rx) = mpsc::unbounded_channel();
	tokio::spawn(run(cfg, token, journal, cmd_rx, ev_tx));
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
	mut cmd_rx: mpsc::UnboundedReceiver<Command>,
	ev_tx: mpsc::UnboundedSender<Event>,
) {
	let mut backoff = BACKOFF_START;
	loop {
		ev_tx.send(Event::Status(Status::Connecting)).ok();
		// Nothing is in flight after a drop: the whole queue is eligible
		journal.reset_sent();

		let exit = match connect(&cfg, token.as_deref()).await {
			Ok(ws) => {
				backoff = BACKOFF_START;
				info!("Connected to {}{}", cfg.node, cfg.stream);
				session(ws, &cfg, &mut journal, &mut token, &mut cmd_rx, &ev_tx).await
			},
			Err(err) => {
				ev_tx.send(Event::Status(Status::Offline(err.clone()))).ok();
				debug!("Couldn't reach {}: {err}", cfg.node);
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
			if !offline_wait(wait, &mut journal, &mut token, &mut cmd_rx, &ev_tx).await {
				break;
			}
		}
	}
	info!("Core stopped.");
}

/// Accepts commands for `wait`. `false` when the app asked us to stop.
async fn offline_wait(
	wait: Duration,
	journal: &mut Journal,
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
				Some(Command::Write { resource, value, base }) => {
					queue(journal, &resource, &value, base.as_deref(), ev_tx);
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

fn queue(
	journal: &mut Journal,
	resource: &str,
	value: &str,
	base: Option<&str>,
	ev_tx: &mpsc::UnboundedSender<Event>,
) {
	match journal.push(resource, value, base) {
		Ok(op) => debug!("Queued {op} for {resource}."),
		// A journal that can't persist is a promise we can't keep, so say
		// so rather than pretending the write is safe
		Err(err) => {
			error!("Couldn't queue a write for {resource}: {err}");
			ev_tx
				.send(Event::Refused {
					op: String::new(),
					resource: resource.into(),
					reason: format!("Couldn't save the write: {err}"),
				})
				.ok();
		},
	}
	publish_pending(journal, ev_tx);
}

/// What we're waiting for a reply to
enum Pending {
	/// A drained journal entry
	Op { op: String, resource: String },
	/// A read the app is holding a channel for
	Read(oneshot::Sender<Result<Option<String>, String>>),
	/// The "who am I" probe below
	Whoami,
}

/// The reply shape of a journaled write
#[derive(Deserialize)]
struct OutcomeReply {
	outcome: Outcome,
	id: Option<String>,
	conflict_id: Option<String>,
}

async fn session<S>(
	ws: WebSocketStream<S>,
	cfg: &Config,
	journal: &mut Journal,
	token: &mut Option<String>,
	cmd_rx: &mut mpsc::UnboundedReceiver<Command>,
	ev_tx: &mpsc::UnboundedSender<Event>,
) -> Exit
where
	S: AsyncRead + AsyncWrite + Unpin,
{
	let (mut tx, mut rx) = ws.split();
	let mut next_id = 1usize;
	let mut inflight: HashMap<usize, (Pending, Instant)> = HashMap::new();
	let mut signed_out = false;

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
	// queue full of someone's notes.
	if token.is_some()
		&& !send!(
			SocketMessage {
				resource: "user".into(),
				..Default::default()
			},
			Pending::Whoami
		) {
		return Exit::Reconnect { now: false };
	}
	// No token at all is honestly signed out; nothing to probe
	if token.is_none() {
		signed_out = true;
		ev_tx.send(Event::Status(Status::SignedOut)).ok();
	} else {
		ev_tx.send(Event::Status(Status::Online)).ok();
	}

	publish_pending(journal, ev_tx);
	// The journal drains on (re)connect before anything else
	let mut draining = !signed_out;

	loop {
		if draining {
			match journal.next_unsent().cloned() {
				Some(entry) => {
					let sent = send!(
						SocketMessage {
							resource: entry.resource.clone(),
							value: Some(entry.value.clone()),
							op: Some(entry.op.clone()),
							base: entry.base.clone(),
							..Default::default()
						},
						Pending::Op {
							op: entry.op.clone(),
							resource: entry.resource.clone(),
						}
					);
					if !sent {
						return Exit::Reconnect { now: false };
					}
					journal.mark_sent(&entry.op);
					continue;
				},
				None => draining = false,
			}
		}

		tokio::select! {
			m = rx.next() => {
				let Some(m) = m else {
					info!("Node closed the connection.");
					return Exit::Reconnect { now: false };
				};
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
					if let Some(exit) = on_message(m, journal, &mut inflight, &mut signed_out, ev_tx) {
						return exit;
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
				Some(Command::Write { resource, value, base }) => {
					queue(journal, &resource, &value, base.as_deref(), ev_tx);
					draining = !signed_out;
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
			// proxy connection alive between them
			_ = time::sleep(Duration::from_secs(20)) => {
				let stale: Vec<usize> = inflight
					.iter()
					.filter(|(_, (_, at))| at.elapsed() > REPLY_TIMEOUT)
					.map(|(id, _)| *id)
					.collect();
				for id in stale {
					if let Some((pending, _)) = inflight.remove(&id) {
						timed_out(pending);
					}
				}
				if tx.send(Message::Ping(vec![50u8].into())).await.is_err() {
					return Exit::Reconnect { now: false };
				}
			}
		}
	}
}

/// A reply that never came. A journaled write stays queued (marked sent,
/// so the drain moves on) and is retried on the next reconnect — the
/// op id is what makes that safe.
fn timed_out(pending: Pending) {
	match pending {
		Pending::Read(reply) => {
			reply.send(Err("Request timed out".into())).ok();
		},
		Pending::Op { op, resource } => {
			warn!("No reply for op {op} on {resource}; it stays queued.");
		},
		Pending::Whoami => warn!("The node didn't say who we are."),
	}
}

/// `Some(exit)` when this message ends the session
fn on_message(
	m: SocketMessage,
	journal: &mut Journal,
	inflight: &mut HashMap<usize, (Pending, Instant)>,
	signed_out: &mut bool,
	ev_tx: &mpsc::UnboundedSender<Event>,
) -> Option<Exit> {
	let Some((pending, _)) = m.id.and_then(|id| inflight.remove(&id)) else {
		// A broadcast, or a reply nobody's holding: the app decides
		ev_tx.send(Event::Message(m)).ok();
		return None;
	};
	let failed = m._type == Some(MessageType::Error);
	let value = m.value.unwrap_or_default();

	match pending {
		Pending::Read(reply) => {
			reply
				.send(if failed {
					Err(unquote(&value))
				} else {
					Ok(Some(value))
				})
				.ok();
		},
		Pending::Whoami => {
			// A downgraded cookie: we're talking to the node as nobody
			let me = serde_json::from_str::<Whoami>(&value)
				.map(|v| v.user)
				.unwrap_or_default();
			if failed || me == "public" || me.is_empty() {
				warn!("The node doesn't know us (as '{me}'); waiting for a login.");
				*signed_out = true;
				ev_tx.send(Event::Status(Status::SignedOut)).ok();
			}
		},
		Pending::Op { op, resource } => {
			let reason = unquote(&value);
			if failed {
				// A client-minted id someone else already has. Creates are
				// conflict-free because the client re-mints instead.
				if reason == "IdTaken" {
					remint(&op, &resource, journal, ev_tx);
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
			}) = serde_json::from_str::<OutcomeReply>(&value)
			else {
				warn!("Couldn't read the outcome of op {op}: '{value}'");
				return None;
			};
			// Every outcome clears: a conflict copy *is* the write
			// landing, as a copy
			if let Err(err) = journal.ack(&op, outcome) {
				error!("Couldn't clear op {op} from the journal: {err}");
			}
			ev_tx
				.send(Event::Acked {
					op,
					outcome,
					id,
					conflict_id,
				})
				.ok();
			publish_pending(journal, ev_tx);
		},
	}
	None
}

/// Re-queues a create under a freshly minted id
fn remint(
	op: &str,
	resource: &str,
	journal: &mut Journal,
	ev_tx: &mpsc::UnboundedSender<Event>,
) {
	let Some(entry) = journal.iter().find(|e| e.op == op).cloned() else {
		return;
	};
	let Some(to) = remint_resource(resource) else {
		warn!("'{resource}' has no id to re-mint.");
		return;
	};
	if let Err(err) = journal
		.push(&to, &entry.value, None)
		.and_then(|_| journal.ack(op, Outcome::Dropped).map(|_| ()))
	{
		error!("Couldn't re-mint {resource}: {err}");
		return;
	}
	info!("Re-minted {resource} as {to}.");
	ev_tx
		.send(Event::Reminted {
			from: resource.into(),
			to,
		})
		.ok();
	publish_pending(journal, ev_tx);
}

/// `chunks/<id>/value` → `chunks/<fresh id>/value`. Every id in the
/// stack is a proquint, so minting one is minting the other.
fn remint_resource(resource: &str) -> Option<String> {
	let mut parts: Vec<&str> = resource.split('/').collect();
	let fresh = proto::mint_op();
	*parts.get_mut(1)? = &fresh;
	Some(parts.join("/"))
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
enum Stream {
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

async fn connect(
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
	stream
		.read_to_end(&mut raw)
		.await
		.map_err(|err| format!("Couldn't read {host}'s answer: {err}"))?;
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

#[cfg(test)]
mod tests {
	use super::*;

	fn cfg(node: &str) -> Config {
		Config {
			node: node.into(),
			stream: "/chunk/stream".into(),
			brotli: true,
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
		let r: OutcomeReply =
			serde_json::from_str(r#"{"outcome":"conflict","id":"a","conflict_id":"b"}"#)
				.unwrap();
		assert_eq!(r.outcome, Outcome::Conflict);
		assert_eq!(r.conflict_id.as_deref(), Some("b"));
		// The other three carry no copy
		let r: OutcomeReply =
			serde_json::from_str(r#"{"outcome":"applied","id":"a"}"#).unwrap();
		assert_eq!(r.outcome, Outcome::Applied);
		assert_eq!(r.conflict_id, None);
	}
}
