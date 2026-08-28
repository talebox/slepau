//! The transport shim behind the bridge's `fetch`.
//!
//! The webview holds no cookie and no origin it could talk to: every
//! `/auth/...`, `/chunk/...` request the bundles make comes through here,
//! gets the core's cookie attached, and goes to the configured node. That
//! keeps the promise the plan makes — **all network belongs to the core** —
//! and it means a login form in any bundled SPA logs *the core* in, because
//! we keep the `Set-Cookie` it comes back with.

use std::{future::Future, path::PathBuf, pin::Pin, sync::Arc, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD};
use client::{
	conn::{Posted, Uploader},
	secret::TokenStore,
	upload::Upload,
};
use log::{debug, info, warn};
use serde::{Deserialize, Serialize};

use crate::core::Shell;

/// A request that never answers must not hang the UI
const TIMEOUT: Duration = Duration::from_secs(20);
/// Where a device tells a node its name. auth records it against whoever
/// the token names, and grants it nothing.
const DEVICE_ENROLL: &str = "/auth/user/device";
/// Who the token says we are — the one HTTP answer the shell caches. Every
/// island decides "am I a member?" by this fetch, so a node that can't
/// answer must read as *offline*, never as "you're nobody": the cached
/// notes all sit behind that gate. The leading slash keeps the key out of
/// the socket resources' namespace (`user`, `views/…`).
pub(crate) const WHOAMI: &str = "/auth/user";
/// …except a photo on a slow link — going either way — which is allowed to
/// take a while before we decide nobody is listening
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(300);

/// Headers that describe *this* hop, not the answer. The webview rebuilds a
/// `Response` from what we hand back, and a `content-length` that no longer
/// matches (or an encoding we already undid) only confuses it.
const HOP_BY_HOP: [&str; 5] = [
	"content-encoding",
	"content-length",
	"transfer-encoding",
	"connection",
	"keep-alive",
];

#[derive(Deserialize)]
pub struct HttpRequest {
	pub method: String,
	/// A path (`/auth/user`) or an absolute URL on the configured node
	pub url: String,
	#[serde(default)]
	pub headers: Vec<(String, String)>,
	/// A text body: JSON APIs, form posts — everything `fetchE` sends
	#[serde(default)]
	pub body: Option<String>,
	/// A binary body, base64. An upload is a `File`/`Blob` in the webview and
	/// there is no honest way to make that text, so the bridge encodes it
	/// (see `bytes_of` there). Base64 rather than Tauri's raw-body IPC because
	/// this request also carries a method, a url and headers — one shape for
	/// every request beats two.
	#[serde(default)]
	pub body_base64: Option<String>,
}

#[derive(Serialize)]
pub struct HttpReply {
	pub status: u16,
	pub status_text: String,
	pub headers: Vec<(String, String)>,
	/// The answer as text — empty when `body_base64` carries it instead
	pub body: String,
	/// The answer's exact bytes, base64, when they aren't UTF-8 text (this
	/// reply is IPC-JSON, and a photo lossy-decoded into a `String` is mush).
	/// Absent means `body` is the whole answer.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub body_base64: Option<String>,
}

pub async fn forward(shell: &Arc<Shell>, req: HttpRequest) -> Result<HttpReply, String> {
	let node = shell
		.node()
		.ok_or("No node configured yet — enter your home address first")?;
	let url = resolve(&node, &req.url)?;
	let method = reqwest::Method::from_bytes(req.method.to_uppercase().as_bytes())
		.map_err(|_| format!("'{}' is not an HTTP method", req.method))?;

	let upload = is_upload(&req);
	let whoami = method == reqwest::Method::GET && path_of(&req.url) == WHOAMI;
	let mut out = shell.http.request(method, &url).timeout(if upload {
		UPLOAD_TIMEOUT
	} else {
		TIMEOUT
	});
	let mut has_cookie = false;
	let mut mime = String::new();
	for (k, v) in &req.headers {
		if k.eq_ignore_ascii_case("cookie") {
			has_cookie = true;
		}
		if k.eq_ignore_ascii_case("content-type") {
			mime = v.clone();
		}
		out = out.header(k, v);
	}
	// One token, for the one node, presented the way auth sets it
	if !has_cookie {
		if let Some(token) = shell.token().get() {
			out = out.header("cookie", format!("auth={token}"));
		}
	}
	// A photo we may have to queue. The copy is the price of being able to
	// keep it when the node isn't there, and it is only paid for uploads.
	let mut keep: Option<Vec<u8>> = None;
	match (req.body, req.body_base64) {
		(_, Some(b64)) => {
			let bytes = STANDARD
				.decode(b64.as_bytes())
				.map_err(|err| format!("That upload didn't survive the trip: {err}"))?;
			debug!("{} carries {} bytes.", req.url, bytes.len());
			if upload {
				keep = Some(bytes.clone());
			}
			out = out.body(bytes);
		},
		(Some(body), None) => out = out.body(body),
		(None, None) => {},
	}

	debug!("Forwarding {} to the node.", req.url);
	let reply = match out.send().await {
		Ok(reply) => reply,
		// Nobody answered, or the answer was lost on the way back. For a
		// photo that is not a failure, it is a queue: the bytes go to the
		// journal's spool and the grey check counts them. media's `by_hash`
		// is what makes the retry that follows harmless — including after
		// the ambiguous case, where the node took it and we never heard.
		Err(err) => {
			let reason = reason(&err);
			if let Some(bytes) = keep {
				return queue_upload(shell, bytes, &mime, &reason).await;
			}
			if whoami {
				if let Some(reply) = cached_whoami(shell, &reason) {
					return Ok(reply);
				}
			}
			return Err(format!("Couldn't reach {node}: {reason}"));
		},
	};

	let status = reply.status();
	let headers = take_headers(shell, &reply);
	let bytes = reply
		.bytes()
		.await
		.map_err(|err| format!("Couldn't read {node}'s answer: {}", reason(&err)))?;
	// Text stays text; anything else travels as base64 rather than being
	// lossy-decoded into bytes the webview can't use.
	let (body, body_base64) = match String::from_utf8(bytes.to_vec()) {
		Ok(text) => (text, None),
		Err(_) => (String::new(), Some(STANDARD.encode(&bytes))),
	};

	if whoami {
		if status.is_success() {
			remember_whoami(shell, &body);
		} else if status.is_server_error() {
			// The front door answered but the box behind it couldn't — the
			// same truth as nobody answering, and not a sign-out.
			if let Some(reply) = cached_whoami(shell, status.as_str()) {
				return Ok(reply);
			}
		}
	}

	Ok(HttpReply {
		status: status.as_u16(),
		status_text: status.canonical_reason().unwrap_or("").to_owned(),
		headers,
		body,
		body_base64,
	})
}

/// The claims the node last handed us, replayed only while the shell still
/// holds a token: signed in yesterday and unreachable today is *offline*,
/// not signed out. No token stays an honest sign-out — the cache doesn't
/// get to overrule a logout.
fn cached_whoami(shell: &Arc<Shell>, reason: &str) -> Option<HttpReply> {
	shell.token().get()?;
	let claims = shell.cached(WHOAMI)?;
	info!("The node couldn't say who we are ({reason}); answering from the cache.");
	Some(HttpReply {
		status: 200,
		status_text: "OK".into(),
		headers: vec![
			("content-type".into(), "application/json".into()),
			// So a live answer and a replayed one read apart in the devtools
			("x-talebox-cached".into(), "1".into()),
		],
		body: claims,
		body_base64: None,
	})
}

/// Keeps claims worth repeating offline: a somebody's. An answer of
/// `public` is a downgraded cookie — signed out is then the truth, and the
/// cache must not outlive it.
fn remember_whoami(shell: &Arc<Shell>, body: &str) {
	let user = serde_json::from_str::<serde_json::Value>(body)
		.ok()
		.and_then(|v| v.get("user").and_then(|u| u.as_str()).map(str::to_owned))
		.unwrap_or_default();
	if user.is_empty() || user == "public" {
		shell.cache_remove(WHOAMI);
	} else {
		shell.cache_set(WHOAMI, body);
	}
}

/// The answer's headers, minus the ones that describe this hop — and with any
/// `auth` cookie absorbed on the way past.
///
/// A login anywhere in the app logs the core in (we capture the `Set-Cookie`);
/// a logout logs it out (`auth=; Max-Age=0`). Both the bridge's `fetch` and the
/// front-door protocol come through here, so a bundled SPA manages the token
/// whichever door it used.
fn take_headers(shell: &Arc<Shell>, reply: &reqwest::Response) -> Vec<(String, String)> {
	let mut headers = Vec::new();
	let mut minted = None;
	let mut cleared = false;
	for (k, v) in reply.headers() {
		let value = v.to_str().unwrap_or_default().to_owned();
		if k.as_str().eq_ignore_ascii_case("set-cookie") {
			match auth_cookie(&value) {
				CookieAction::Set(token) => minted = Some(token),
				CookieAction::Clear => cleared = true,
				CookieAction::None => {},
			}
		}
		if HOP_BY_HOP.contains(&k.as_str()) {
			continue;
		}
		headers.push((k.as_str().to_owned(), value));
	}

	if let Some(token) = minted {
		info!("The node handed us a token; the core is signed in.");
		// A fresh token is a fresh somebody until the node says who: claims
		// cached under the old one must not answer for it offline.
		shell.cache_remove(WHOAMI);
		if let Err(err) = shell.token().set(&token) {
			// Worth saying out loud: the session works until the app closes
			info!("Couldn't save the token ({err}); it lives in memory only.");
		}
		for handle in shell.handles() {
			handle.set_token(Some(token.clone()));
		}
		// A login is the one moment we certainly hold a good token, so it is
		// when this device says its name. Off this request's path, because
		// the answer here is the login's and nothing about enrolling may
		// delay or fail it.
		tauri::async_runtime::spawn(enroll(shell.clone(), token));
	} else if cleared {
		info!("The node cleared the token; the core is signed out.");
		shell.token().clear().ok();
		shell.cache_remove(WHOAMI);
		for handle in shell.handles() {
			handle.set_token(None);
		}
		// The key stays. It is this device's name, not a credential: a
		// signed-out phone is the same phone, and the entries it queued
		// before are still its own.
	}
	headers
}

/// Tells the node which device this is.
///
/// Best-effort by design. A device the node hasn't heard of yet writes
/// perfectly well — its entries simply read as unsigned to the owner until
/// the next login gets through — so nothing here is worth a failed login or
/// a message in front of a member.
async fn enroll(shell: Arc<Shell>, token: String) {
	let Some(node) = shell.node() else { return };
	let Ok(url) = resolve(&node, DEVICE_ENROLL) else {
		return;
	};
	let device = shell.device();
	let sent = shell
		.http
		.post(&url)
		.timeout(TIMEOUT)
		.header("content-type", "application/json")
		.header("cookie", format!("auth={token}"))
		.body(serde_json::json!({ "key": device.public() }).to_string())
		.send()
		.await;
	match sent {
		Ok(reply) if reply.status().is_success() => {
			debug!("{node} knows this device ({}).", device.id())
		},
		Ok(reply) => debug!(
			"{node} didn't take this device ({}); writes still land, they just \
			 won't say who made them.",
			reply.status()
		),
		Err(err) => debug!("Couldn't tell {node} about this device: {}", reason(&err)),
	}
}

/// What the node answered, in bytes.
pub struct BytesReply {
	pub status: u16,
	pub headers: Vec<(String, String)>,
	pub body: Vec<u8>,
}

/// One request to the node, answered in bytes: [`forward`]'s twin for
/// [`crate::protocol`].
///
/// Same client, same cookie, same `resolve` — and no text conversion, because
/// a photo is not a `String`. The caller owns the request headers (the
/// protocol forwards the webview's `Range`, `Accept`, conditionals) and the
/// cookie is ours to add, as always.
pub async fn fetch_bytes(
	shell: &Arc<Shell>,
	method: reqwest::Method,
	url: &str,
	headers: Vec<(String, String)>,
	body: Vec<u8>,
) -> Result<BytesReply, String> {
	let node = shell
		.node()
		.ok_or("No node configured yet — enter your home address first")?;
	let url = resolve(&node, url)?;
	let mut out = shell.http.request(method, &url).timeout(timeout_for(&url));
	for (k, v) in &headers {
		out = out.header(k, v);
	}
	if let Some(token) = shell.token().get() {
		out = out.header("cookie", format!("auth={token}"));
	}
	if !body.is_empty() {
		out = out.body(body);
	}

	let reply = out
		.send()
		.await
		.map_err(|err| format!("Couldn't reach {node}: {}", reason(&err)))?;
	let status = reply.status().as_u16();
	let headers = take_headers(shell, &reply);
	let body = reply
		.bytes()
		.await
		.map_err(|err| format!("Couldn't read {node}'s answer: {}", reason(&err)))?;
	Ok(BytesReply {
		status,
		headers,
		body: body.to_vec(),
	})
}

/// The node wasn't there, so the photo goes into the journal instead of
/// into the bin — the same queue a note typed in airplane mode lands in,
/// counted by the same widget.
///
/// The answer is a real `202 Accepted`, not an invented `Media`: the app
/// does not get to tell the webview a photo is at home when it isn't.
async fn queue_upload(
	shell: &Arc<Shell>,
	bytes: Vec<u8>,
	mime: &str,
	reason: &str,
) -> Result<HttpReply, String> {
	let Some(handle) = shell.handle() else {
		return Err(format!(
			"Couldn't reach the node ({reason}), and there's no queue to hold it"
		));
	};
	let size = bytes.len();
	let resource = handle.upload(bytes, mime).await?;
	info!("The node didn't take {size} bytes ({reason}); queued as {resource}.");
	Ok(HttpReply {
		status: 202,
		status_text: "Accepted".into(),
		headers: vec![("content-type".into(), "application/json".into())],
		body: serde_json::json!({"queued": true, "resource": resource, "reason": reason})
			.to_string(),
		body_base64: None,
	})
}

/// Is this the webview handing us a photo? Only media's upload endpoint
/// counts, and only with bytes on it: a PATCH or a DELETE is a request
/// that means nothing once it's stale, and journaling it would be us
/// inventing a queue nobody asked for.
fn is_upload(req: &HttpRequest) -> bool {
	req.method.eq_ignore_ascii_case("POST")
		&& req.body_base64.is_some()
		&& path_of(&req.url).trim_end_matches('/') == client::conn::MEDIA_POST
}

/// media gets [`UPLOAD_TIMEOUT`]: a photo or a video range on a slow link,
/// going either way, is allowed to take a while. Everything else answers in
/// API time or doesn't — a wedged node must not pin an `<img>` for minutes.
fn timeout_for(url: &str) -> Duration {
	if path_of(url).starts_with("/media/") {
		UPLOAD_TIMEOUT
	} else {
		TIMEOUT
	}
}

/// The last segment of a url's path — the name a download gets when the
/// link doesn't offer one.
pub fn filename_of(url: &str) -> String {
	path_of(url)
		.rsplit('/')
		.find(|s| !s.is_empty())
		.unwrap_or("download")
		.to_owned()
}

/// The path of a url, absolute or relative, without its query
fn path_of(url: &str) -> &str {
	let path = match url.split_once("://") {
		Some((_, rest)) => rest.find('/').map(|i| &rest[i..]).unwrap_or("/"),
		None => url,
	};
	path.split(['?', '#']).next().unwrap_or(path)
}

/// The bridge's HTTP path, wearing the core's [`Uploader`] hat.
///
/// Same client, same cookie, same node the webview's own uploads go to:
/// this is [`forward`] with the body coming off the journal's spool
/// instead of out of the IPC. The core owns *when* a queued photo is
/// posted; this owns *how*, and it is the only "how" the app has.
pub struct ShellUploader {
	http: reqwest::Client,
	/// `https://host[:port]`, the configured node
	node: String,
}

impl ShellUploader {
	pub fn new(http: reqwest::Client, node: String) -> Self { Self { http, node } }
}

impl Uploader for ShellUploader {
	fn post(
		&self,
		token: Option<String>,
		upload: Upload,
		path: PathBuf,
		op: String,
	) -> Pin<Box<dyn Future<Output = Posted> + Send>> {
		let http = self.http.clone();
		let url = format!("{}{}", self.node, client::conn::MEDIA_POST);
		Box::pin(async move {
			let bytes = match tokio::fs::read(&path).await {
				Ok(v) => v,
				Err(err) => {
					warn!("Spooled upload {} is unreadable: {err}", path.display());
					return Posted::Refused(format!("Couldn't read the queued photo: {err}"));
				},
			};
			let mime = if upload.mime.is_empty() {
				"application/octet-stream".to_owned()
			} else {
				upload.mime.clone()
			};
			let mut out = http
				.post(&url)
				.timeout(UPLOAD_TIMEOUT)
				.header("content-type", mime)
				// The journal's op id, so a retry is one request end to end
				// wherever anybody is reading logs. media dedups on content.
				.header("x-talebox-op", op)
				.body(bytes);
			if let Some(token) = token {
				out = out.header("cookie", format!("auth={token}"));
			}
			let reply = match out.send().await {
				Ok(v) => v,
				Err(err) => return Posted::Unreachable(reason(&err)),
			};
			let status = reply.status().as_u16();
			let body = reply.text().await.unwrap_or_default();
			Posted::from_http(status, &body)
		})
	}
}

/// Paths resolve against the node; an absolute URL is only allowed if it
/// *is* the node. The webview doesn't get to pick who we talk to.
fn resolve(node: &str, url: &str) -> Result<String, String> {
	if url.starts_with('/') {
		return Ok(format!("{node}{url}"));
	}
	// The node's letters must end where its authority does: `evil.com`
	// dressed as `https://node.evil.com` or `https://node@evil.com` also
	// starts with the node, and the cookie must not follow it there. Only
	// nothing or a path may come after; a `?`/`#` is nothing we ever send.
	if let Some(rest) = url.strip_prefix(node) {
		if rest.is_empty() {
			return Ok(format!("{node}/"));
		}
		if rest.starts_with('/') {
			return Ok(format!("{node}{rest}"));
		}
	}
	// The webview's own origin, which is where a relative URL ends up:
	// `tauri://localhost/…` on desktop, `http(s)://tauri.localhost/…` on
	// Android. Both are ours — the bundles built the URL against the page,
	// and the page came off this shell.
	if let Some((_, rest)) = url.split_once("://") {
		if let Some((host, path)) = rest.split_once('/') {
			let host = host.split(':').next().unwrap_or(host);
			if host == "localhost" || host == "tauri.localhost" {
				return Ok(format!("{node}/{path}"));
			}
		}
	}
	Err(format!("'{url}' isn't on {node}"))
}

/// What a `Set-Cookie: auth=…` line tells us to do with the token
enum CookieAction {
	/// `auth=<value>` — store this token
	Set(String),
	/// `auth=; Max-Age=0` (or `Expires` in the past) — forget the token
	Clear,
	/// Not an `auth` cookie at all
	None,
}

/// `auth=<token>` out of one Set-Cookie line, the way `auth` sets it on
/// login (`auth=v4.local.…; …`) and clears it on logout
/// (`auth=; Max-Age=0; …`).
fn auth_cookie(line: &str) -> CookieAction {
	let Some(rest) = line.trim().strip_prefix("auth=") else {
		return CookieAction::None;
	};
	let value = rest.split(';').next().unwrap_or_default().trim();
	if value.is_empty() {
		CookieAction::Clear
	} else {
		CookieAction::Set(value.to_owned())
	}
}

/// Human-readable, because this ends up in front of a member
fn reason(err: &reqwest::Error) -> String {
	if err.is_timeout() {
		return "it didn't answer in time".into();
	}
	if err.is_connect() {
		return "nothing answered".into();
	}
	err.to_string()
}

#[cfg(test)]
mod tests {
	use super::*;

	const NODE: &str = "https://talebox.example";

	#[test]
	fn whoami_replays_from_the_cache_only_behind_a_token() {
		let dir =
			std::env::temp_dir().join(format!("talebox_app_whoami_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		let shell = Arc::new(Shell::open(dir));

		// Nothing cached yet: nothing to replay
		assert!(cached_whoami(&shell, "test").is_none());

		let claims = r#"{"user":"mom","admin":false}"#;
		remember_whoami(&shell, claims);
		// No token is an honest sign-out, cached claims or not
		assert!(cached_whoami(&shell, "test").is_none());

		shell.token().set("v4.local.tok").unwrap();
		let reply = cached_whoami(&shell, "test").unwrap();
		assert_eq!(reply.status, 200);
		assert_eq!(reply.body, claims);
		assert!(
			reply
				.headers
				.iter()
				.any(|(k, v)| k == "x-talebox-cached" && v == "1")
		);

		// A downgraded cookie's answer (`public`) clears the claims: signed
		// out is the truth then, and the cache must not outlive it
		remember_whoami(&shell, r#"{"user":"public"}"#);
		assert!(cached_whoami(&shell, "test").is_none());

		// And an unreadable answer is never worth repeating
		remember_whoami(&shell, claims);
		remember_whoami(&shell, "not json");
		assert!(cached_whoami(&shell, "test").is_none());
	}

	#[test]
	fn paths_resolve_against_the_node() {
		assert_eq!(
			resolve(NODE, "/auth/user").unwrap(),
			"https://talebox.example/auth/user"
		);
		assert_eq!(
			resolve(NODE, "https://talebox.example/chunk/chunks").unwrap(),
			"https://talebox.example/chunk/chunks"
		);
		assert_eq!(resolve(NODE, NODE).unwrap(), "https://talebox.example/");
		// The webview's own origin, which is where a relative URL ends up
		assert_eq!(
			resolve(NODE, "tauri://localhost/auth/user").unwrap(),
			"https://talebox.example/auth/user"
		);
		// …and Android's spelling of the same origin
		assert_eq!(
			resolve(NODE, "http://tauri.localhost/auth/health").unwrap(),
			"https://talebox.example/auth/health"
		);
		// Anywhere else is not ours to fetch
		assert!(resolve(NODE, "https://example.invalid/steal").is_err());
	}

	#[test]
	fn the_nodes_name_is_not_a_prefix_anyone_may_extend() {
		// The node's letters on somebody else's host — a longer domain, and
		// the node as userinfo. The token must not ride to either.
		assert!(resolve(NODE, "https://talebox.example.evil.com/x").is_err());
		assert!(resolve(NODE, "https://talebox.example@evil.com/x").is_err());
		// A query straight after the host is same-host, but nothing we send
		// looks like that; rejecting it keeps the rule one line long
		assert!(resolve(NODE, "https://talebox.example?x=1").is_err());
	}

	#[test]
	fn only_media_waits_like_an_upload() {
		assert_eq!(
			timeout_for("/media/media/babab_dabab?max=500"),
			UPLOAD_TIMEOUT
		);
		assert_eq!(
			timeout_for("https://talebox.example/media/babab_dabab"),
			UPLOAD_TIMEOUT
		);
		assert_eq!(timeout_for("/auth/user"), TIMEOUT);
		assert_eq!(timeout_for("/chunk/chunks"), TIMEOUT);
		assert_eq!(timeout_for("/media"), TIMEOUT);
	}

	fn req(method: &str, url: &str, bytes: bool) -> HttpRequest {
		HttpRequest {
			method: method.into(),
			url: url.into(),
			headers: vec![],
			body: None,
			body_base64: bytes.then(|| "AAEC".to_owned()),
		}
	}

	#[test]
	fn only_a_photo_post_is_worth_queueing() {
		// The one request whose failure means "later", not "no"
		assert!(is_upload(&req("POST", "/media/media", true)));
		assert!(is_upload(&req("post", "/media/media/", true)));
		assert!(is_upload(&req(
			"POST",
			"tauri://localhost/media/media",
			true
		)));
		// A GET, a PATCH, a DELETE: stale the moment they fail, and a queue
		// for them would be one we invented
		assert!(!is_upload(&req("GET", "/media/media", true)));
		assert!(!is_upload(&req("PATCH", "/media/media/babab_dabab", true)));
		// A POST somewhere else, and a POST with no bytes
		assert!(!is_upload(&req("POST", "/auth/login", true)));
		assert!(!is_upload(&req("POST", "/media/media", false)));
	}

	#[test]
	fn a_path_is_read_without_its_query() {
		assert_eq!(path_of("/media/media?max=500"), "/media/media");
		assert_eq!(
			path_of("https://talebox.example/media/media"),
			"/media/media"
		);
		assert_eq!(path_of("tauri://localhost/chunk/app#x"), "/chunk/app");
		assert_eq!(path_of("https://talebox.example"), "/");
	}

	#[test]
	fn a_download_is_named_after_the_link() {
		assert_eq!(filename_of("/media/babab_dabab?raw=true"), "babab_dabab");
		assert_eq!(
			filename_of("https://talebox.example/a/b/photo.jpg"),
			"photo.jpg"
		);
		assert_eq!(filename_of("/"), "download");
	}

	#[test]
	fn the_auth_cookie_is_read_the_way_auth_sets_it() {
		assert!(matches!(
			auth_cookie("auth=v4.local.tok; Path=/; HttpOnly; SameSite=Lax"),
			CookieAction::Set(t) if t == "v4.local.tok"
		));
		assert!(matches!(auth_cookie("other=1; Path=/"), CookieAction::None));
		// auth's logout: `auth=; Max-Age=0; HttpOnly; …`
		assert!(matches!(
			auth_cookie(
				"auth=; Domain=chunk.localhost; Path=/; SameSite=Strict; Max-Age=0; HttpOnly"
			),
			CookieAction::Clear
		));
	}
}
