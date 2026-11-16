//! The loopback origin element media reaches instead of the scheme door.
//!
//! A custom-scheme handler answers in one piece: [`tauri::UriSchemeResponder`]
//! takes a complete `Response<Vec<u8>>`, so an `<img>`, an `<audio>`, a
//! `<video>` or an `<object>` load is buffered whole before the webview sees
//! byte one, and what the webview is handed has no `content-length` (wry drops
//! it, and Android's `WebResourceResponse` has nowhere else to carry it). A
//! media element with no length cannot seek and its `duration` stays `NaN`; a
//! file past [`crate::protocol::MEDIA_WINDOW`] played one window and stopped.
//!
//! So the node's paths answer a second time, here: a real HTTP server on
//! **127.0.0.1**, one ephemeral port, forwarding the node's own answer through
//! untouched — status, `content-range`, `content-length` and all, streamed a
//! chunk at a time. The page points its elements at this origin; the door keeps
//! everything else (a `fetch`, a download, a page) and stays the fallback for
//! whatever the web has not moved yet.
//!
//! Two things then need saying out loud, because a loopback port is a door every
//! app on the phone can knock on:
//!
//! **The path carries a per-launch secret** —
//! `http://127.0.0.1:<port>/m/<32 hex>/kurji/blob/<hash>` — minted when the
//! server starts and handed to the page as `__talebox__.media_origin`, prefix
//! and all, so the web appends a node path and nothing else. A request without
//! it is a plain 404, so a stranger learns nothing, not even that a family has
//! the blob it asked for. And the core's cookie never leaves this process: it is
//! added on the way to the node, exactly as [`crate::http::fetch_bytes`] adds
//! it, and no answer header but media's own is handed back.
//!
//! **A camping trip still plays.** The node is unreachable, so an answer that
//! came back whole is kept as it streams past ([`Tee`]) and served from the
//! media cache when no box answers — with the range slicing a player needs, so a
//! track from the cache scrubs and not just plays. What that does *not* mean is
//! "downloaded": only a file whose every byte passed through here, and only up
//! to [`crate::blob_cache::ENTRY_MAX`], is ever there (`docs/offline.md`,
//! "Media").

use std::{
	net::{Ipv4Addr, SocketAddr, TcpListener},
	sync::Arc,
};

use axum::{
	Router,
	body::Body,
	extract::{Request, State},
	http::{HeaderMap, HeaderValue, Method, StatusCode, header},
	response::{IntoResponse, Response},
};
use client::secret::TokenStore;
use futures_util::StreamExt;
use log::{debug, info, warn};
use reqwest::Client;

use crate::{blob_cache, core::Shell, http, protocol};

/// Where the server listens: loopback, and no port of its own — the OS picks
/// one nothing else holds. Another app on the phone can reach a loopback port,
/// which is what the secret in the path is for.
const LOOPBACK: (Ipv4Addr, u16) = (Ipv4Addr::LOCALHOST, 0);

/// The answer headers forwarded verbatim, because they are what lets a media
/// element play at all: what the bytes are, how many there are, where in the
/// file a window sits and where the rest of it starts, and how long they may be
/// kept.
///
/// Everything else is this hop's own (`set-cookie`, `connection`, `location`) or
/// describes an encoding the page would have to undo — which is also why
/// `accept-encoding` is never asked for on the way out.
const PASS: [&str; 8] = [
	"content-type",
	"content-length",
	"content-range",
	"accept-ranges",
	"cache-control",
	"content-disposition",
	"etag",
	"last-modified",
];

/// What a request may say to the node through here: the window it wants, what
/// it can decode, and the conditionals a cache revalidates with. Nothing about
/// *this* hop — no `host`, no `cookie` (the core's own goes on instead), no
/// `accept-encoding` (see [`PASS`]).
const FORWARD: [&str; 5] = [
	"range",
	"accept",
	"if-none-match",
	"if-modified-since",
	"if-range",
];

/// What a cross-origin reader needs exposed to see a window for what it is. A
/// media element needs none of this; a page `fetch` of the same URL does.
const EXPOSE: &str = "content-range, content-length, accept-ranges";

/// The node's paths, served over loopback. Held by the app for as long as it
/// runs: the base url is what the page is handed, and the secret is what every
/// request is checked against.
pub struct Origin {
	/// Where it listens — loopback, one port the OS picked.
	addr: SocketAddr,
	/// The one thing standing between a loopback port and every other app on
	/// the phone.
	secret: String,
	/// The core's own client. Not a second one: on Android its TLS backend is
	/// preconfigured (`core/mod.rs`), and a plain `Client::new()` here would
	/// panic on the first dial home.
	client: Client,
	/// The family's boxes, the token that goes to them, and the media cache
	/// behind them.
	shell: Arc<Shell>,
	/// A test's stand-in for the node: one base url, with no family to boot.
	#[cfg(test)]
	stub: Option<String>,
}

impl Origin {
	/// Binds the loopback port and starts answering.
	///
	/// Called at setup, before the window exists, so the url the page is handed
	/// is already true when the first bundle boots. `None` means the port could
	/// not be taken: the door is then the only road, and the page is told so
	/// with an empty `media_origin` ([`script`]).
	pub fn start(shell: Arc<Shell>) -> Option<Arc<Self>> {
		let (origin, listener) = Self::bound(shell.clone(), shell.http.clone())?;
		serve(origin.clone(), listener);
		// The line the owner reads in logcat (`adb logcat -s Talebox`) to learn
		// which origin this launch serves and which prefix a media url carries.
		info!("[media] serving {}", origin.base());
		Some(origin)
	}

	/// The port, the secret and the state: everything but the accept loop, so
	/// that the url is known before the loop is running.
	fn bound(shell: Arc<Shell>, client: Client) -> Option<(Arc<Self>, TcpListener)> {
		let listener = match TcpListener::bind(LOOPBACK) {
			Ok(listener) => listener,
			Err(err) => {
				warn!("[media] no loopback port ({err}); element media stays on the door.");
				return None;
			},
		};
		let Ok(addr) = listener.local_addr() else {
			warn!(
				"[media] the loopback listener has no address; element media stays on the door."
			);
			return None;
		};
		// Not a stable secret: an app that guessed yesterday's prefix learns
		// nothing today. 128 bits of OS randomness, spelled as the path segment
		// it is used as.
		let secret = format!("{:032x}", rand::random::<u128>());
		let origin = Arc::new(Self {
			addr,
			secret,
			client,
			shell,
			#[cfg(test)]
			stub: None,
		});
		Some((origin, listener))
	}

	/// The page's address: the loopback origin, the prefix segment, and this
	/// launch's secret already on it — so the web appends a node path and
	/// nothing else. The trailing slash is deliberate: it makes the value a
	/// *base* a path resolves against (`new URL("kurji/blob/x", base)`) as well
	/// as one a string can be glued to, and [`Self::node_path`] treats the two
	/// spellings the same.
	pub fn base(&self) -> String {
		format!("http://127.0.0.1:{}/m/{}/", self.addr.port(), self.secret)
	}

	/// The request's node path, when it carries this launch's secret.
	///
	/// `None` for a path without the prefix and for one that isn't the node's,
	/// and the answer is the same plain 404 for both: a probe may not tell
	/// "there is a family here" from "wrong path".
	fn node_path(&self, path: &str) -> Option<String> {
		let rest = path.strip_prefix("/m/")?.strip_prefix(&self.secret)?;
		// The base ends in a slash and a page that glues a node path onto it
		// says `//kurji/…`. One leading slash is the node path; a second is the
		// page's spelling of the same thing.
		let node = format!("/{}", rest.trim_start_matches('/'));
		protocol::is_node_path(&node).then_some(node)
	}

	/// The boxes to try, in the order [`crate::http::fetch_bytes`] tries them.
	fn hops(&self) -> Vec<Hop> {
		#[cfg(test)]
		if let Some(base) = &self.stub {
			return vec![Hop {
				base: base.clone(),
				cookie: None,
			}];
		}
		let cookie = self
			.shell
			.token()
			.get()
			.map(|token| format!("auth={token}"));
		self
			.shell
			.targets()
			.into_iter()
			.map(|target| Hop {
				base: target.base,
				cookie: cookie.clone(),
			})
			.collect()
	}

	/// The node's answer, one box at a time.
	///
	/// A transport failure — or a box that never starts answering — steps to the
	/// next box; an HTTP status, whatever it says, *is* the answer and stops the
	/// walk (the plan `http::fetch_bytes` follows). Only the wait for headers is
	/// bounded: the body after it is a stream nobody times, which is the one
	/// thing a slow track must be allowed to take.
	async fn upstream(
		&self,
		method: &Method,
		target: &str,
		headers: &[(String, String)],
	) -> Result<reqwest::Response, String> {
		let mut last: Option<String> = None;
		for hop in self.hops() {
			let url = format!("{}{target}", hop.base);
			let mut out = self.client.request(method.clone(), &url);
			for (name, value) in headers {
				out = out.header(name, value);
			}
			if let Some(cookie) = hop.cookie {
				out = out.header("cookie", cookie);
			}
			match tokio::time::timeout(http::TIMEOUT, out.send()).await {
				Ok(Ok(reply)) => return Ok(reply),
				Ok(Err(err)) => last = Some(http::reason(&err)),
				Err(_) => last = Some("it didn't answer in time".into()),
			}
		}
		Err(last.unwrap_or_else(|| "nothing answered".into()))
	}

	/// What we already hold of this file, with the range slicing a player needs:
	/// a cached file is whole, so a window is cut here instead of at the node.
	/// Media is immutable under its URL (`docs/offline.md`, "Media"), which is
	/// what makes that the same bytes the node would have sent.
	fn cached(&self, target: &str, range: Option<&str>) -> Option<Response> {
		let key = http::media_key(&Method::GET, target, &[])?;
		let (mime, bytes) = self.shell.blob_get(&key)?;
		let len = bytes.len() as u64;
		let mut answer = Response::builder()
			.header(header::CONTENT_TYPE, mime)
			// Honest, and load-bearing: what makes a track from here scrub
			.header(header::ACCEPT_RANGES, "bytes")
			// The node's own line for the same bytes
			.header(
				header::CACHE_CONTROL,
				"private, max-age=31536000, immutable",
			)
			// So a live answer and a replayed one read apart in the devtools
			.header("x-talebox-cached", "1");
		let body = match span(range, len) {
			Span::Whole => {
				answer = answer
					.status(StatusCode::OK)
					.header(header::CONTENT_LENGTH, len.to_string());
				Body::from(bytes)
			},
			Span::Part(start, end) => {
				answer = answer
					.status(StatusCode::PARTIAL_CONTENT)
					.header(header::CONTENT_RANGE, range_of(start, end, len))
					.header(header::CONTENT_LENGTH, (end - start + 1).to_string());
				Body::from(bytes[start as usize..=end as usize].to_vec())
			},
			// Past the end: the total is how a player learns where the file
			// really ends, and the only body a 416 may have is none
			Span::Beyond => {
				answer = answer
					.status(StatusCode::RANGE_NOT_SATISFIABLE)
					.header(header::CONTENT_RANGE, format!("bytes */{len}"));
				Body::empty()
			},
		};
		Some(with_cors(answer.body(body).ok()?))
	}
}

/// Takes the bound listener over to the async runtime. The std listener was
/// bound first — synchronously, in setup — so that the port exists before the
/// window does; from here the accept loop is axum's, for as long as the app
/// runs.
fn serve(origin: Arc<Origin>, listener: TcpListener) {
	if let Err(err) = listener.set_nonblocking(true) {
		warn!("[media] the loopback listener won't go async ({err}).");
		return;
	}
	let router = Router::new().fallback(answer).with_state(origin);
	tauri::async_runtime::spawn(async move {
		let listener = match tokio::net::TcpListener::from_std(listener) {
			Ok(listener) => listener,
			Err(err) => {
				warn!("[media] the loopback listener wouldn't start: {err}");
				return;
			},
		};
		if let Err(err) = axum::serve(listener, router).await {
			warn!("[media] the loopback server stopped: {err}");
		}
	});
}

/// One box, and the cookie that box gets. Built once per request so the token
/// is read once, not once per hop.
struct Hop {
	base: String,
	cookie: Option<String>,
}

/// The init script the page gets: the bridge, then the one line that tells it
/// where element media lives.
///
/// The line comes **after** the bridge's IIFE, which returns early when
/// `__talebox__` already exists — so it is the one place a page learns the
/// per-launch prefix, and it is empty when the server never started, which is
/// the web's cue to keep using the door.
pub fn script(bridge: &str, origin: Option<&Origin>) -> String {
	let base = serde_json::to_string(&origin.map(Origin::base).unwrap_or_default())
		.unwrap_or_else(|_| "\"\"".to_owned());
	format!("{bridge}\nglobalThis.__talebox__.media_origin = {base};\n")
}

/// Every request, in one lane: the secret decides everything, so the router
/// matches nothing and lets this read the raw path.
async fn answer(State(origin): State<Arc<Origin>>, request: Request) -> Response {
	let method = request.method().clone();
	// Media elements do not preflight; a page `fetch` will
	if method == Method::OPTIONS {
		return preflight();
	}
	let Some(path) = origin.node_path(request.uri().path()) else {
		return plain(StatusCode::NOT_FOUND, "Not here");
	};
	if method != Method::GET && method != Method::HEAD {
		return plain(StatusCode::METHOD_NOT_ALLOWED, "Media is read, not written");
	}
	let target = match request.uri().query() {
		Some(query) => format!("{path}?{query}"),
		None => path,
	};
	let headers = forwardable(request.headers());
	let range = headers
		.iter()
		.find(|(name, _)| name.eq_ignore_ascii_case("range"))
		.map(|(_, value)| value.clone());
	let head = method == Method::HEAD;
	match origin.upstream(&method, &target, &headers).await {
		Ok(reply) => {
			debug!("[media] {method} {target} -> {}", reply.status());
			passthrough(&origin, &target, reply, head)
		},
		Err(reason) => match origin.cached(&target, range.as_deref()) {
			Some(answer) => {
				debug!("[media] {target} came from the media cache ({reason}).");
				answer
			},
			None => plain(
				StatusCode::SERVICE_UNAVAILABLE,
				&format!("Couldn't reach your family's boxes: {reason}"),
			),
		},
	}
}

/// The node's answer, as the node gave it: its status, its length, its ranges,
/// its body as it arrives.
fn passthrough(
	origin: &Origin,
	target: &str,
	reply: reqwest::Response,
	head: bool,
) -> Response {
	let status = reply.status();
	let mut answer = Response::builder().status(status);
	for (name, value) in reply.headers() {
		if PASS.iter().any(|pass| name == pass) {
			answer = answer.header(name.clone(), value.clone());
		}
	}
	// A HEAD answers headers and no body; neither does a 304, and a body on one
	// would be a lie about a file that did not change.
	let body = if head || status == StatusCode::NOT_MODIFIED {
		Body::empty()
	} else {
		let keep = Tee::of(origin, target, &reply);
		match keep {
			Some(mut tee) => Body::from_stream(reply.bytes_stream().inspect(move |chunk| {
				if let Ok(bytes) = chunk {
					tee.push(bytes);
				}
			})),
			None => Body::from_stream(reply.bytes_stream()),
		}
	};
	with_cors(
		answer
			.body(body)
			.unwrap_or_else(|err| plain(StatusCode::BAD_GATEWAY, &err.to_string())),
	)
}

/// A whole file, on its way past: the bytes stream on to the webview and a copy
/// gathers here for the media cache.
///
/// **Tee, never buffer.** Nothing waits for this answer to finish — the copy is
/// committed from [`Drop`], and only when what arrived is exactly the
/// `content-length` the node promised. A player that seeks away mid-file drops
/// the body, so a half-track can never become a cache entry.
struct Tee {
	shell: Arc<Shell>,
	key: String,
	mime: String,
	expected: u64,
	bytes: Vec<u8>,
}

impl Tee {
	/// The keeper for this answer, when it is one worth keeping.
	///
	/// Only a whole file: a `206` is a window of a stream, and a body with no
	/// `content-length` is one this could not tell whole from truncated — and a
	/// track is kept exactly so the next listen can start in the middle of it.
	/// Only one that fits, too: [`blob_cache::ENTRY_MAX`] is the size past which
	/// a single view would evict half the cache, and past which holding the copy
	/// in memory stops being free.
	fn of(origin: &Origin, target: &str, reply: &reqwest::Response) -> Option<Self> {
		if reply.status() != StatusCode::OK {
			return None;
		}
		let key = http::media_key(&Method::GET, target, &[])?;
		let expected = reply
			.headers()
			.get(header::CONTENT_LENGTH)?
			.to_str()
			.ok()?
			.parse::<u64>()
			.ok()?;
		if expected > blob_cache::ENTRY_MAX as u64 {
			debug!(
				"[media] {target} is {expected} bytes — past the {} MiB one cache entry holds, so \
				 it streams and is not kept for offline.",
				blob_cache::ENTRY_MAX / (1024 * 1024)
			);
			return None;
		}
		let mime = reply
			.headers()
			.get(header::CONTENT_TYPE)
			.and_then(|value| value.to_str().ok())
			.unwrap_or("application/octet-stream")
			.to_owned();
		Some(Self {
			shell: origin.shell.clone(),
			key,
			mime,
			expected,
			bytes: Vec::with_capacity(expected.min(1024 * 1024) as usize),
		})
	}

	fn push(&mut self, bytes: &[u8]) {
		// More than promised is not the whole file the answer claimed to be;
		// clearing what we have is what makes `Drop` decline to commit it.
		if self.bytes.len() + bytes.len() > self.expected as usize {
			self.bytes.clear();
			return;
		}
		self.bytes.extend_from_slice(bytes);
	}
}

impl Drop for Tee {
	fn drop(&mut self) {
		if self.bytes.len() as u64 == self.expected {
			self.shell.blob_put(&self.key, &self.mime, &self.bytes);
			debug!(
				"[media] kept {} bytes of {} for the camping trip.",
				self.bytes.len(),
				self.key
			);
		} else {
			debug!(
				"[media] {} stopped after {} of {} bytes; nothing kept.",
				self.key,
				self.bytes.len(),
				self.expected
			);
		}
	}
}

/// The page's own words about the file, kept: a player's `Range`, what the
/// element can decode, and the conditionals a cache revalidates with.
fn forwardable(headers: &HeaderMap) -> Vec<(String, String)> {
	headers
		.iter()
		.filter(|(name, _)| FORWARD.iter().any(|forward| name == forward))
		.filter_map(|(name, value)| {
			Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
		})
		.collect()
}

/// The origin's answer to the page, whichever origin the page is on: a loopback
/// port is cross-origin to both `http://tauri.localhost` (Android, Windows) and
/// `tauri://localhost` (elsewhere), so the one we are is stated on every answer.
fn with_cors(mut answer: Response) -> Response {
	answer.headers_mut().insert(
		header::ACCESS_CONTROL_ALLOW_ORIGIN,
		HeaderValue::from_static(protocol::ORIGIN),
	);
	answer.headers_mut().insert(
		header::ACCESS_CONTROL_EXPOSE_HEADERS,
		HeaderValue::from_static(EXPOSE),
	);
	answer
}

/// The preflight a page `fetch` sends before asking for a window itself. A media
/// element never gets here, which is why playback worked before this existed.
fn preflight() -> Response {
	let answer = Response::builder()
		.status(StatusCode::NO_CONTENT)
		.header(header::ACCESS_CONTROL_ALLOW_METHODS, "GET, HEAD, OPTIONS")
		.header(
			header::ACCESS_CONTROL_ALLOW_HEADERS,
			"range, accept, if-none-match, if-modified-since, if-range",
		)
		.header(header::ACCESS_CONTROL_MAX_AGE, "600")
		.body(Body::empty())
		.unwrap_or_else(|_| plain(StatusCode::INTERNAL_SERVER_ERROR, "no answer"));
	with_cors(answer)
}

fn plain(status: StatusCode, text: &str) -> Response {
	let answer = Response::builder()
		.status(status)
		.header(header::CONTENT_TYPE, "text/plain;charset=utf-8")
		.body(Body::from(text.to_owned()))
		.unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
	with_cors(answer)
}

/// The `content-range` a window wears: what was cut, and out of how much.
fn range_of(start: u64, end: u64, len: u64) -> String {
	format!("bytes {start}-{end}/{len}")
}

/// What a `Range` asks of a body we hold whole.
#[derive(Debug, PartialEq, Eq)]
enum Span {
	/// No range, or one this server won't parse: the whole file. A 200 is a
	/// legal answer to a `Range` request, and the honest one for a multi-range
	/// ask nothing here speaks (`multipart/byteranges`).
	Whole,
	/// `bytes=start-end`, both ends inclusive and inside the file.
	Part(u64, u64),
	/// Starting past the end.
	Beyond,
}

fn span(range: Option<&str>, len: u64) -> Span {
	let Some(spec) = range.and_then(|value| value.trim().strip_prefix("bytes=")) else {
		return Span::Whole;
	};
	let spec = spec.trim();
	if spec.contains(',') {
		return Span::Whole;
	}
	// `bytes=-N`: the last N bytes
	if let Some(suffix) = spec.strip_prefix('-') {
		let Ok(last) = suffix.trim().parse::<u64>() else {
			return Span::Whole;
		};
		if last == 0 || len == 0 {
			return Span::Beyond;
		}
		return Span::Part(len.saturating_sub(last), len - 1);
	}
	let Some((start, end)) = spec.split_once('-') else {
		return Span::Whole;
	};
	let Ok(start) = start.trim().parse::<u64>() else {
		return Span::Whole;
	};
	if start >= len {
		return Span::Beyond;
	}
	let end = match end.trim() {
		// `bytes=N-`: everything from N on, which is where a player starts
		"" => len - 1,
		value => match value.parse::<u64>() {
			Ok(end) => end.min(len - 1),
			Err(_) => return Span::Whole,
		},
	};
	if end < start {
		return Span::Whole;
	}
	Span::Part(start, end)
}

#[cfg(test)]
mod tests {
	use std::{
		sync::{Arc, Mutex},
		time::Duration,
	};

	use super::*;
	use crate::core::Shell;

	/// The stub node's file, byte by byte: `abcdefghij`.
	const TOTAL: u64 = 10;

	fn file() -> Vec<u8> { (0..TOTAL).map(|byte| b'a' + byte as u8).collect() }

	/// A stub node — kurji's blob door, without kurji. One loopback port that
	/// answers `206` with the window it was asked for and `200` with the whole
	/// file, and remembers every `Range` it saw, so a test can prove the range
	/// *went out* as well as that the answer came back untouched.
	fn node(seen: Arc<Mutex<Vec<String>>>) -> String {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		listener.set_nonblocking(true).unwrap();
		let port = listener.local_addr().unwrap().port();
		let router = Router::new().fallback(echo).with_state(seen);
		std::thread::spawn(move || {
			let runtime = tokio::runtime::Builder::new_current_thread()
				.enable_all()
				.build()
				.unwrap();
			runtime.block_on(async move {
				let listener = tokio::net::TcpListener::from_std(listener).unwrap();
				axum::serve(listener, router).await.unwrap();
			});
		});
		format!("http://127.0.0.1:{port}")
	}

	async fn echo(
		State(seen): State<Arc<Mutex<Vec<String>>>>,
		request: Request,
	) -> Response {
		let range = request
			.headers()
			.get("range")
			.and_then(|value| value.to_str().ok())
			.map(str::to_owned);
		seen.lock()
			.unwrap_or_else(|poison| poison.into_inner())
			.push(range.clone().unwrap_or_default());
		let mut answer = Response::builder()
			.header(header::CONTENT_TYPE, "audio/mpeg")
			.header(header::ACCEPT_RANGES, "bytes")
			.header(
				header::CACHE_CONTROL,
				"private, max-age=31536000, immutable",
			);
		let file = file();
		let body = match span(range.as_deref(), TOTAL) {
			Span::Part(start, end) => {
				answer = answer
					.status(StatusCode::PARTIAL_CONTENT)
					.header(header::CONTENT_RANGE, range_of(start, end, TOTAL))
					.header(header::CONTENT_LENGTH, (end - start + 1).to_string());
				Body::from(file[start as usize..=end as usize].to_vec())
			},
			_ => {
				answer = answer
					.status(StatusCode::OK)
					.header(header::CONTENT_LENGTH, TOTAL.to_string());
				Body::from(file)
			},
		};
		answer.body(body).unwrap()
	}

	/// An origin on a real loopback port, over the stub node — the same binding
	/// and the same accept loop the app takes, with one stub box where the
	/// family's boxes would be.
	fn origin() -> (Arc<Origin>, Arc<Shell>, Arc<Mutex<Vec<String>>>) {
		let seen = Arc::new(Mutex::new(Vec::new()));
		let base = node(seen.clone());
		let (origin, shell) = started(base);
		(origin, shell, seen)
	}

	/// An origin whose only box is nothing at all: `127.0.0.1:1` refuses at
	/// once, which is what a phone with no signal looks like.
	fn offline() -> (Arc<Origin>, Arc<Shell>) { started("http://127.0.0.1:1".into()) }

	fn started(node: String) -> (Arc<Origin>, Arc<Shell>) {
		let listener = TcpListener::bind(LOOPBACK).unwrap();
		let addr = listener.local_addr().unwrap();
		let secret = format!("{:032x}", rand::random::<u128>());
		let shell = Arc::new(Shell::open_bare(tmp()));
		let origin = Arc::new(Origin {
			addr,
			secret,
			client: Client::new(),
			shell: shell.clone(),
			stub: Some(node),
		});
		serve(origin.clone(), listener);
		(origin, shell)
	}

	fn tmp() -> std::path::PathBuf {
		let dir = std::env::temp_dir().join(format!(
			"talebox_media_origin_{}_{}",
			std::process::id(),
			std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.unwrap()
				.as_nanos()
		));
		std::fs::create_dir_all(&dir).unwrap();
		dir
	}

	/// One request to the origin, as an element makes it: the url it was handed,
	/// the range it wants, and nothing else.
	async fn ask(
		origin: &Origin,
		path: &str,
		range: Option<&str>,
	) -> (u16, HeaderMap, Vec<u8>) {
		let client = Client::new();
		let mut request = client.get(format!("{}{path}", origin.base()));
		if let Some(range) = range {
			request = request.header("range", range);
		}
		let reply = request.send().await.unwrap();
		let status = reply.status().as_u16();
		let headers = reply.headers().clone();
		(status, headers, reply.bytes().await.unwrap().to_vec())
	}

	fn header(headers: &HeaderMap, name: &str) -> String {
		headers
			.get(name)
			.and_then(|value| value.to_str().ok())
			.unwrap_or_default()
			.to_owned()
	}

	/// **The bug.** A player opens a file with an open-ended range; the answer
	/// must be the node's own `206` — its `content-range`, its `content-length`
	/// and its window — with nothing capped, nothing dropped, and the range
	/// itself forwarded rather than replaced.
	#[tokio::test]
	async fn a_ranged_answer_keeps_its_range_and_its_length() {
		let (origin, _shell, seen) = origin();
		let (status, headers, body) =
			ask(&origin, "/kurji/kurji/babab_dabab", Some("bytes=2-5")).await;
		assert_eq!(status, 206);
		assert_eq!(header(&headers, "content-range"), "bytes 2-5/10");
		assert_eq!(header(&headers, "content-length"), "4");
		assert_eq!(header(&headers, "content-type"), "audio/mpeg");
		assert_eq!(header(&headers, "accept-ranges"), "bytes");
		// A track that cannot be scrubbed is a track that cannot be scrubbed:
		// the window is what a player reads, so it must be exactly what was cut
		assert_eq!(body, b"cdef");
		// And the request that left here carried the page's range, untouched
		assert_eq!(
			seen.lock().unwrap_or_else(|poison| poison.into_inner()).as_slice(),
			["bytes=2-5"]
		);
	}

	/// A file under the old window is a whole `200` — and one whose bytes all
	/// passed through is kept, so the next listen works with no node at all.
	#[tokio::test]
	async fn a_whole_answer_keeps_its_length_and_is_kept_for_offline() {
		let (origin, shell, _seen) = origin();
		let (status, headers, body) = ask(&origin, "/kurji/kurji/babab_dabab", None).await;
		assert_eq!(status, 200);
		assert_eq!(header(&headers, "content-length"), "10");
		assert_eq!(body, file());
		// The copy is committed when the body ends, which is just after the
		// last byte reaches us
		for _ in 0..50 {
			if shell.blob_get("/kurji/kurji/babab_dabab").is_some() {
				return;
			}
			tokio::time::sleep(Duration::from_millis(20)).await;
		}
		panic!("a whole answer was not kept");
	}

	/// A path without this launch's secret is the same plain 404 as one that is
	/// not the node's — a loopback port says nothing to whoever knocks on it.
	#[tokio::test]
	async fn a_path_without_the_secret_is_nothing_at_all() {
		let (origin, _shell, seen) = origin();
		// What another app on the phone would try, against the bare port: the
		// node's own path, with no prefix at all.
		for path in ["/kurji/kurji/babab_dabab", "/kurji/blob/babab", "/"] {
			let status = Client::new()
				.get(format!("http://127.0.0.1:{}{path}", origin.addr.port()))
				.send()
				.await
				.unwrap()
				.status()
				.as_u16();
			assert_eq!(status, 404, "{path} should be nothing");
		}
		// And with a prefix that is not this launch's — or one that is, on a
		// path the node doesn't answer.
		let good = "/kurji/kurji/babab_dabab".to_owned();
		for path in [
			format!("/m/{}/index.html", origin.secret),
			format!("/m/{}/kurji/kurji/babab_dabab", "0".repeat(32)),
			// the prefix itself, exactly: no node path follows it
			format!("/m/{}", origin.secret),
		] {
			let (status, _, _) = ask(&origin, &path, None).await;
			assert_eq!(status, 404, "{path} should be nothing");
		}
		// Nothing was even dialed on the node's behalf
		assert!(seen.lock().unwrap_or_else(|poison| poison.into_inner()).is_empty());
		// …and with the secret on it, the very same path is the node's — twice
		// over, because a page may glue the node path straight onto a base that
		// already ends in a slash
		for good in [good.clone(), format!("/{good}")] {
			let (status, _, _) = ask(&origin, &good, None).await;
			assert_eq!(status, 200, "{good} is the node's road");
		}
	}

	/// The port is bound to loopback, which is the whole reason the secret has
	/// to exist: another app on the phone can reach it.
	#[test]
	fn the_listener_is_loopback_only() {
		let (origin, _shell, _seen) = origin();
		assert!(
			origin.addr.ip().is_loopback(),
			"not loopback: {}",
			origin.addr
		);
		let base = origin.base();
		assert!(base.starts_with("http://127.0.0.1:"), "{base}");
		assert!(
			base.contains(&origin.secret),
			"the page is handed the prefix it must append to: {base}"
		);
		// And it answers where it says it does
		assert!(std::net::TcpStream::connect(origin.addr).is_ok());
	}

	/// `HEAD` answers the headers a player reads before it asks for bytes, and
	/// no body at all.
	#[tokio::test]
	async fn head_is_headers_and_no_body() {
		let (origin, _shell, _seen) = origin();
		let reply = Client::new()
			.head(format!("{}/kurji/kurji/babab_dabab", origin.base()))
			.send()
			.await
			.unwrap();
		assert_eq!(reply.status(), reqwest::StatusCode::OK);
		assert_eq!(header(reply.headers(), "content-length"), "10");
		assert_eq!(header(reply.headers(), "content-type"), "audio/mpeg");
		assert!(
			reply.bytes().await.unwrap().is_empty(),
			"a HEAD has no body"
		);
	}

	/// **The camping trip.** Nothing answers, and the file we hold is served in
	/// full, in windows, and past its end — the three answers a player needs to
	/// play and scrub a track with no node.
	#[tokio::test]
	async fn with_nothing_answering_the_cache_plays_and_scrubs() {
		let (origin, shell) = offline();
		shell.blob_put("/kurji/kurji/babab_dabab", "audio/mpeg", &file());
		let (status, headers, body) = ask(&origin, "/kurji/kurji/babab_dabab", None).await;
		assert_eq!(status, 200);
		assert_eq!(header(&headers, "content-length"), "10");
		assert_eq!(body, file());
		assert_eq!(header(&headers, "x-talebox-cached"), "1");
		// A track from the cache must scrub, not just play
		let (status, headers, body) =
			ask(&origin, "/kurji/kurji/babab_dabab", Some("bytes=4-")).await;
		assert_eq!(status, 206);
		assert_eq!(header(&headers, "content-range"), "bytes 4-9/10");
		assert_eq!(header(&headers, "content-length"), "6");
		assert_eq!(header(&headers, "accept-ranges"), "bytes");
		assert_eq!(body, b"efghij");
		// And a player told the file is over learns so
		let (status, headers, _) =
			ask(&origin, "/kurji/kurji/babab_dabab", Some("bytes=99-")).await;
		assert_eq!(status, 416);
		assert_eq!(header(&headers, "content-range"), "bytes */10");
	}

	/// A window of a stream is not the file — the rule `http::fetch_bytes`
	/// already follows, and the reason a seek's own answer is never kept.
	#[test]
	fn only_a_whole_body_is_a_span_of_its_own() {
		// The whole file, and the open-ended range that means it
		assert_eq!(span(None, 10), Span::Whole);
		assert_eq!(span(Some("bytes=0-"), 10), Span::Part(0, 9));
		// A window, a suffix, and the end saturated to the file's
		assert_eq!(span(Some("bytes=2-5"), 10), Span::Part(2, 5));
		assert_eq!(span(Some("bytes=-3"), 10), Span::Part(7, 9));
		assert_eq!(span(Some("bytes=8-99"), 10), Span::Part(8, 9));
		// Past the end, and past the start
		assert_eq!(span(Some("bytes=10-"), 10), Span::Beyond);
		assert_eq!(span(Some("bytes=-0"), 10), Span::Beyond);
		// Nothing here speaks multi-range or nonsense: the whole file is a legal
		// answer to any of them
		assert_eq!(span(Some("bytes=0-1,4-5"), 10), Span::Whole);
		assert_eq!(span(Some("items=0-"), 10), Span::Whole);
		assert_eq!(span(Some("bytes=5-2"), 10), Span::Whole);
	}

	/// The page is told where its elements live, and that it is nowhere when the
	/// server never started — after the bridge, so the line lands on an object
	/// that exists.
	#[test]
	fn the_init_script_carries_the_prefix_after_the_bridge() {
		let (origin, _shell, _seen) = origin();
		let init = script("/* bridge */", Some(&origin));
		let line = init.lines().last().unwrap();
		assert_eq!(
			line,
			format!(
				"globalThis.__talebox__.media_origin = \"{}\";",
				origin.base()
			)
		);
		assert!(init.starts_with("/* bridge */\n"), "{init}");
		// A launch with no loopback port: the web is told plainly, and falls
		// back to the door
		assert_eq!(
			script("b", None).lines().last().unwrap(),
			"globalThis.__talebox__.media_origin = \"\";"
		);
	}
}
