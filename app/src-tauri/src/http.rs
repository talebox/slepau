//! The transport shim behind the bridge's `fetch`.
//!
//! The webview holds no cookie and no origin it could talk to: every
//! `/auth/...`, `/chunk/...` request the bundles make comes through here,
//! gets the core's cookie attached, and goes to the family's boxes. That
//! keeps the promise the plan makes — **all network belongs to the core** —
//! and it means a login form in any bundled SPA logs *the core* in, because
//! we keep the `Set-Cookie` it comes back with.

use std::{future::Future, path::PathBuf, pin::Pin, sync::Arc, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD};
use client::{
	conn::{Posted, Uploader},
	family::Target,
	secret::TokenStore,
	upload::Upload,
};
use log::{debug, info, warn};
use serde::{Deserialize, Serialize};
use tauri::{Manager, Runtime};

use crate::core::{Outgoing, Shell};

/// A request that never answers must not hang the UI
pub(crate) const TIMEOUT: Duration = Duration::from_secs(20);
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

pub async fn forward<R: Runtime>(
	app: &tauri::AppHandle<R>,
	shell: &Arc<Shell>,
	req: HttpRequest,
) -> Result<HttpReply, String> {
	let targets = shell.targets();
	if targets.is_empty() {
		return Err(NO_FAMILY.into());
	}
	let method = reqwest::Method::from_bytes(req.method.to_uppercase().as_bytes())
		.map_err(|_| format!("'{}' is not an HTTP method", req.method))?;

	let upload = is_upload(&req);
	let whoami = method == reqwest::Method::GET && path_of(&req.url) == WHOAMI;
	// The two chunk requests with an offline answer: a delete waits in a
	// queue, a search walks the mirror (docs/offline.md). Captured before
	// the body moves into the request.
	let delete_ids: Option<Vec<String>> = (is_chunk_delete(&req))
		.then(|| {
			req
				.body
				.as_deref()
				.and_then(|v| serde_json::from_str(v).ok())
		})
		.flatten();
	let search_term = is_chunk_search(&req).then(|| req.body.clone()).flatten();
	let mime = req
		.headers
		.iter()
		.find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
		.map(|(_, v)| v.clone())
		.unwrap_or_default();
	let has_cookie = req
		.headers
		.iter()
		.any(|(k, _)| k.eq_ignore_ascii_case("cookie"));
	// The body once: a retry at the next box clones the bytes, and a photo
	// we may have to queue keeps a copy.
	let body: Option<Vec<u8>> = match (&req.body, &req.body_base64) {
		(_, Some(b64)) => {
			let bytes = STANDARD
				.decode(b64.as_bytes())
				.map_err(|err| format!("That upload didn't survive the trip: {err}"))?;
			debug!("{} carries {} bytes.", req.url, bytes.len());
			Some(bytes)
		},
		(Some(text), None) => Some(text.as_bytes().to_vec()),
		(None, None) => None,
	};
	// The copy is the price of being able to keep it when no box is there,
	// and it is only paid for uploads.
	let keep = upload.then(|| body.clone()).flatten();
	let path = request_path(&req.url);

	// The plan, in order: a transport failure steps to the next box; an
	// HTTP answer — 4xx, 5xx — is the answer and never causes a hop
	// (`docs/family_client.md`, "Dialing and failover").
	let mut last: Option<String> = None;
	let mut attempted = false;
	for target in &targets {
		let url = match &path {
			Some(path) => format!("{}{path}", target.base),
			None => match resolve(target, &req.url) {
				Ok(url) => url,
				Err(reason) => {
					last = Some(reason);
					continue;
				},
			},
		};
		let mut out = shell.http.request(method.clone(), &url).timeout(if upload {
			UPLOAD_TIMEOUT
		} else {
			TIMEOUT
		});
		for (k, v) in &req.headers {
			out = out.header(k, v);
		}
		// One token, for the one family, presented the way auth sets it
		if !has_cookie && let Some(token) = shell.token().get() {
			out = out.header("cookie", format!("auth={token}"));
		}
		if let Some(bytes) = &body {
			out = out.body(bytes.clone());
		}

		debug!("Forwarding {} to {}.", req.url, target.base);
		attempted = true;
		let reply = match out.send().await {
			Ok(reply) => reply,
			// Nobody answered, or the answer was lost on the way back. For a
			// photo that is not a failure, it is a queue: the bytes go to the
			// journal's spool and the grey check counts them. kurji's `by_hash`
			// is what makes the retry that follows harmless — including after
			// the ambiguous case, where the box took it and we never heard.
			Err(err) => {
				last = Some(reason(&err));
				continue;
			},
		};

		let status = reply.status();
		let headers = take_headers(shell, &reply);
		let bytes = reply.bytes().await.map_err(|err| {
			format!("Couldn't read {}'s answer: {}", target.base, reason(&err))
		})?;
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

		return Ok(HttpReply {
			status: status.as_u16(),
			status_text: status.canonical_reason().unwrap_or("").to_owned(),
			headers,
			body,
			body_base64,
		});
	}

	let reason = last.unwrap_or_else(|| "nothing answered".into());
	// A request that resolved on no box at all is a foreign URL, not an
	// outage: refused before anything could be queued under its name.
	if !attempted {
		return Err(reason);
	}
	if let Some(bytes) = keep {
		return queue_upload(shell, bytes, &mime, &reason).await;
	}
	if let Some(ids) = delete_ids {
		return Ok(queue_deletes(app, shell, ids, &reason));
	}
	if let Some(term) = search_term {
		return Ok(local_search(shell, &term, &reason));
	}
	if whoami && let Some(reply) = cached_whoami(shell, &reason) {
		return Ok(reply);
	}
	// One line at `info` for a request that reached no box. Everything else on
	// this road is `debug`, which a release build never shows — and "which
	// request died" is the difference between a diagnosable app and a shrug.
	info!("{} reached no box: {reason}", req.url);
	Err(format!("Couldn't reach your family's boxes: {reason}"))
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

/// Tells the family's boxes which device this is.
///
/// Best-effort by design. A device no box has heard of yet writes
/// perfectly well — its entries simply read as unsigned to the owner until
/// the next login gets through — so nothing here is worth a failed login or
/// a message in front of a member. A transport failure steps to the next
/// box; an answer, whatever it says, is the answer.
pub(crate) async fn enroll(shell: Arc<Shell>, token: String) {
	let device = shell.device();
	let push = crate::wake::registered(shell.data());
	let body = enroll_body(device.public(), push.as_ref());
	let mut last = None;
	for target in shell.targets() {
		let Ok(url) = resolve(&target, DEVICE_ENROLL) else {
			continue;
		};
		let sent = shell
			.http
			.post(&url)
			.timeout(TIMEOUT)
			.header("content-type", "application/json")
			.header("cookie", format!("auth={token}"))
			.body(body.clone())
			.send()
			.await;
		match sent {
			Ok(reply) if reply.status().is_success() => {
				debug!("{} knows this device ({}).", target.base, device.id());
				return;
			},
			Ok(reply) => {
				debug!(
					"{} didn't take this device ({}); writes still land, they just \
					 won't say who made them.",
					target.base,
					reply.status()
				);
				return;
			},
			Err(err) => last = Some(reason(&err)),
		}
	}
	debug!(
		"Couldn't tell the family's boxes about this device: {}",
		last.unwrap_or_else(|| "nobody answered".into())
	);
}

/// What a device says its name is, and where it would like to be woken.
///
/// `push` is sent **either way** — the address when there is one, an
/// explicit `null` when there isn't. Both spellings mean the same thing to
/// auth, and the null is the one that matters: enrolment happens at every
/// login, so it is how a phone whose distributor was uninstalled withdraws
/// without anybody having to ask it to (docs/notifications.md, "Endpoints
/// ride device enrollment").
pub(crate) fn enroll_body(key: &str, push: Option<&crate::wake::Registration>) -> String {
	serde_json::json!({ "key": key, "push": push }).to_string()
}

/// What the node answered, in bytes.
pub struct BytesReply {
	pub status: u16,
	pub headers: Vec<(String, String)>,
	pub body: Vec<u8>,
}

/// One request, answered in bytes: [`forward`]'s twin for
/// [`crate::protocol`].
///
/// Same client, same cookie, same plan — and no text conversion, because
/// a photo is not a `String`. The caller owns the request headers (the
/// protocol forwards the webview's `Range`, `Accept`, conditionals) and the
/// cookie is ours to add, as always. A transport failure steps to the next
/// box; an answer, whatever its status, is the answer.
pub async fn fetch_bytes(
	shell: &Arc<Shell>,
	method: reqwest::Method,
	url: &str,
	headers: Vec<(String, String)>,
	body: Vec<u8>,
) -> Result<BytesReply, String> {
	// A cacheable media GET remembers its bytes and can answer offline:
	// media content is immutable under its URL (docs/offline.md, "Media").
	let blob_key = media_key(&method, url, &headers);
	let path = request_path(url);
	let mut last: Option<String> = None;
	let mut attempted = false;
	for target in shell.targets() {
		let url = match &path {
			Some(path) => format!("{}{path}", target.base),
			None => match resolve(&target, url) {
				Ok(url) => url,
				Err(reason) => {
					last = Some(reason);
					continue;
				},
			},
		};
		let mut out = shell
			.http
			.request(method.clone(), &url)
			.timeout(timeout_for(&url));
		for (k, v) in &headers {
			out = out.header(k, v);
		}
		if let Some(token) = shell.token().get() {
			out = out.header("cookie", format!("auth={token}"));
		}
		if !body.is_empty() {
			out = out.body(body.clone());
		}

		// The request's own timeout above covers the *body* — a photo on a
		// slow link, either way, may take its media time. The wait for a box
		// to *start* answering is bounded like any API call: a wire gone
		// silent (no FIN, just nothing) would otherwise pin an <img> for
		// minutes while the blob cache holds the very bytes it wants.
		attempted = true;
		let reply = match tokio::time::timeout(TIMEOUT, out.send()).await {
			Ok(Ok(reply)) => reply,
			answerless => {
				last = Some(match answerless {
					Ok(Err(err)) => reason(&err),
					_ => "Request timed out".to_owned(),
				});
				continue;
			},
		};
		let status = reply.status().as_u16();
		let headers = take_headers(shell, &reply);
		let body = reply.bytes().await.map_err(|err| {
			format!("Couldn't read {}'s answer: {}", target.base, reason(&err))
		})?;
		// Only a whole answer is worth keeping — a 206 is a window of a stream
		if status == 200
			&& let Some(key) = &blob_key
		{
			let mime = headers
				.iter()
				.find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
				.map(|(_, v)| v.as_str())
				.unwrap_or("application/octet-stream");
			shell.blob_put(key, mime, &body);
		}
		return Ok(BytesReply {
			status,
			headers,
			body: body.to_vec(),
		});
	}

	let reason = last.unwrap_or_else(|| "nothing answered".into());
	// Nobody answered — a photo we've seen still shows. A URL that resolved
	// on no box is a foreign one, and its bytes are not ours to serve.
	if attempted
		&& let Some((mime, bytes)) = blob_key.as_deref().and_then(|k| shell.blob_get(k))
	{
		debug!("{url} came from the media cache ({reason}).");
		return Ok(BytesReply {
			status: 200,
			headers: vec![
				("content-type".into(), mime),
				("x-talebox-cached".into(), "1".into()),
			],
			body: bytes,
		});
	}
	Err(format!("Couldn't reach your family's boxes: {reason}"))
}

/// The media cache's key for a request, or `None` for one that has no
/// business in it.
///
/// Only GETs of media content, and never a `Range` — a window of a stream is
/// not the file. Path and query, origin-independent, because a version
/// (`?max=500`) is its own bytes. Two doors call it: this one, which keeps what
/// it read, and [`crate::media_origin`], which keeps a whole answer as it
/// streams past and answers a range from what it holds.
///
/// `/kurji/kurji/…` is the viewer's road and `/kurji/blob/…` the attic's —
/// originals, which are what a camping trip needs, and both content-addressed
/// under their url, so both are safe to keep for ever.
pub(crate) fn media_key(
	method: &reqwest::Method,
	url: &str,
	headers: &[(String, String)],
) -> Option<String> {
	let path = path_of(url);
	if method != reqwest::Method::GET
		|| !(path.starts_with("/kurji/kurji/") || path.starts_with("/kurji/blob/"))
	{
		return None;
	}
	if headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("range")) {
		return None;
	}
	let query = url
		.split_once('?')
		.map(|(_, q)| q.split('#').next().unwrap_or(q))
		.filter(|q| !q.is_empty());
	Some(match query {
		Some(q) => format!("{path}?{q}"),
		None => path.to_owned(),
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

/// Is this the webview handing us a photo? Only kurji's upload endpoint
/// counts, and only with bytes on it: a PATCH is a request that means
/// nothing once it's stale, and journaling it would be us inventing a
/// queue nobody asked for.
fn is_upload(req: &HttpRequest) -> bool {
	req.method.eq_ignore_ascii_case("POST")
		&& req.body_base64.is_some()
		&& path_of(&req.url).trim_end_matches('/') == client::conn::MEDIA_POST
}

/// Is this the webview deleting notes? The one destructive verb with a
/// queue (docs/offline.md, "Deletes").
fn is_chunk_delete(req: &HttpRequest) -> bool {
	req.method.eq_ignore_ascii_case("DELETE")
		&& path_of(&req.url).trim_end_matches('/') == "/chunk/chunks"
}

/// …and searching them, the one read with a local fallback.
fn is_chunk_search(req: &HttpRequest) -> bool {
	req.method.eq_ignore_ascii_case("POST")
		&& path_of(&req.url).trim_end_matches('/') == "/chunk/search"
}

/// The node wasn't there, so the delete waits beside the journal instead
/// of failing: the notes disappear here now, and at home when it's back.
fn queue_deletes<R: Runtime>(
	app: &tauri::AppHandle<R>,
	shell: &Arc<Shell>,
	ids: Vec<String>,
	reason: &str,
) -> HttpReply {
	shell.queue_deletes(&ids);
	info!(
		"The node didn't hear a delete ({reason}); {} waiting.",
		ids.len()
	);
	crate::core::emit(app, crate::core::EV_PENDING, shell.pending());
	// The ping the node would have sent: every open view re-requests, and
	// the queued-away notes vanish from the lists at once
	crate::core::emit_socket(app, crate::core::STREAM, r#"{"resource":"chunks"}"#);
	HttpReply {
		status: 202,
		status_text: "Accepted".into(),
		headers: vec![("content-type".into(), "application/json".into())],
		body: serde_json::json!({"queued": true, "ids": ids, "reason": reason}).to_string(),
		body_base64: None,
	}
}

/// The node's search index answered from here: a substring walk over the
/// mirrored notes' **fields** — `props.title` and `body`, never a whole
/// value's text (`docs/offline.md`, "Search").
fn local_search(shell: &Arc<Shell>, term: &str, reason: &str) -> HttpReply {
	let rows = shell.search_cached(term);
	info!("Searching here instead ({reason}): {} found.", rows.len());
	HttpReply {
		status: 200,
		status_text: "OK".into(),
		headers: vec![
			("content-type".into(), "application/json".into()),
			("x-talebox-cached".into(), "1".into()),
		],
		body: serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into()),
		body_base64: None,
	}
}

/// Replays queued deletes once there's somebody to hear them — and only
/// once the journal is empty, so a queued create can't be deleted before
/// it lands. A 2xx confirms; so does a 4xx (a box saying "already gone"
/// or "not yours" won't change its mind on retry); anything else stays
/// queued for the next `Online`. A transport failure steps to the next box.
pub async fn drain_deletes<R: Runtime>(app: tauri::AppHandle<R>) {
	let shell = app.state::<Arc<Shell>>().inner().clone();
	let ids = shell.deletes();
	if ids.is_empty() || shell.journal_count() > 0 {
		return;
	}
	let body = serde_json::to_string(&ids).unwrap_or_default();
	let mut last: Option<String> = None;
	for target in shell.targets() {
		let Ok(url) = resolve(&target, "/chunk/chunks") else {
			continue;
		};
		let mut out = shell
			.http
			.delete(&url)
			.timeout(TIMEOUT)
			.header("content-type", "application/json");
		if let Some(token) = shell.token().get() {
			out = out.header("cookie", format!("auth={token}"));
		}
		match out.body(body.clone()).send().await {
			Ok(reply) if reply.status().is_success() => {
				info!("{} deletes from here landed at home.", ids.len());
				shell.confirm_deletes(&ids);
				crate::core::emit(&app, crate::core::EV_PENDING, shell.pending());
				tokio::spawn(crate::core::resync(app.clone()));
				return;
			},
			Ok(reply) if reply.status().is_client_error() => {
				warn!(
					"{} answered {} for a queued delete; letting it go.",
					target.base,
					reply.status()
				);
				shell.confirm_deletes(&ids);
				crate::core::emit(&app, crate::core::EV_PENDING, shell.pending());
				tokio::spawn(crate::core::resync(app.clone()));
				return;
			},
			Ok(reply) => {
				warn!(
					"{} kept the deleted notes ({}); they stay queued.",
					target.base,
					reply.status()
				);
				return;
			},
			Err(err) => {
				last = Some(format!("{} didn't answer: {}", target.base, reason(&err)));
			},
		}
	}
	debug!(
		"Couldn't send the queued deletes: {}",
		last.unwrap_or_else(|| "nothing answered".into())
	);
}

/// **The reply's door, and its body** — the path and the JSON a queued message
/// travels as (`POST /tavla/conversations/{id}/messages`,
/// `slepau/tavla/src/ends.rs::post_message`; the same call the UI makes,
/// `web/apps/tavla/store/views.js`). **Rust composes every word**: two fields,
/// the member's text and the id this device minted for it, and no attachments —
/// a reply from a bubble is a plain message, and a mention typed into one starts
/// no turn.
///
/// Pure, and the one shape this write has — so a desk can pin it which
/// `Notices.kt` carrying the text across the door can never compose.
pub fn reply_request(room: &str, text: &str, client_id: &str) -> (String, Vec<u8>) {
	let body = serde_json::json!({ "text": text, "client_id": client_id }).to_string();
	(
		format!("/tavla/conversations/{room}/messages"),
		body.into_bytes(),
	)
}

/// What the box's answer to a queued reply means for the outbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
	/// 2xx: the message is in the room, and the entry leaves the outbox.
	Landed,
	/// Not now: the box is answering, or coming up (408/409/5xx), it is asking
	/// for a fresh session or a slower pace (401/429), or it is standing behind a
	/// redirect this client will not follow (`redirect(Policy::none())`,
	/// `core/mod.rs`). The entry waits.
	Retry,
	/// The box's final no (a stranger's 404, a member's 403, a full chat's
	/// 413): it will not change its mind. The words stay in the outbox — a write
	/// that did not land never deletes them — and the reason reaches the member
	/// (`Bubbles.kt`'s `Notices.failed`).
	Rejected,
}

/// The three-way fork the wire's answer takes — the same one a webview's queue
/// makes (`web/apps/tavla/lib/sync.js::later`/`refused`): **2xx landed**,
/// **408/409/5xx, 401/429 and 3xx retry**, everything else is a final no.
/// A 401 is a session past its cap or revoked and a 429 a rate limiter — both
/// are "ask again", never "throw the words away" — and this client never
/// follows a redirect, so a 3xx is the box not answering at all. Pure, so a
/// cell can pin all three without a box.
pub fn reply_verdict(status: u16) -> Verdict {
	match status {
		200..=299 => Verdict::Landed,
		300..=399 | 401 | 408 | 409 | 429 | 500..=599 => Verdict::Retry,
		_ => Verdict::Rejected,
	}
}

/// Posts one queued reply and answers **the fork with the box's own words**
/// ([`reply_verdict`]): `Landed` is the only outcome that lets the caller
/// delete the entry — a `Retry` waits silently (a durable queue is not a
/// failure), a `Rejected` keeps the words and is the reason the member hears.
/// The box's own answer is logged here, because the round trip and its verdict
/// are the same act.
pub async fn post_reply(shell: &Arc<Shell>, out: &Outgoing) -> (Verdict, String) {
	let (url, body) = reply_request(&out.room, &out.text, &out.client_id);
	let headers = vec![("content-type".to_owned(), "application/json".to_owned())];
	match fetch_bytes(shell, reqwest::Method::POST, &url, headers, body).await {
		Ok(reply) => match reply_verdict(reply.status) {
			Verdict::Landed => {
				info!("A reply landed in {}.", out.room);
				(Verdict::Landed, String::new())
			},
			Verdict::Retry => (Verdict::Retry, format!("the box answered {}", reply.status)),
			Verdict::Rejected => {
				// The box will not change its mind — but the words are the member's,
				// and a write that did not land must not vanish with no witness. The
				// entry stays, and the reason is theirs to hear (`wake::reply`).
				warn!("{} refused a reply to {}.", reply.status, out.room);
				(
					Verdict::Rejected,
					format!("the box answered {}", reply.status),
				)
			},
		},
		Err(why) => (Verdict::Retry, why),
	}
}

/// **Drains the replies a bubble typed**, each posted and confirmed the moment
/// the box has **taken** it. Handle-free, so a cold wake — which owns the shell
/// it opened — can call it (`crate::wake::once`). One pass, oldest first: a
/// Retry and a final refusal both leave the entry where it is, because only a
/// landed write may delete the member's words.
pub async fn flush_outbox(shell: &Arc<Shell>) {
	for out in shell.outbox() {
		if post_reply(shell, &out).await.0 == Verdict::Landed {
			shell.confirm_reply(&out.client_id);
		}
	}
}

/// What `Online` calls: the queued replies go out, and the queue's own count
/// reaches the UI again — the same shape [`drain_deletes`] has.
pub async fn drain_outbox<R: Runtime>(app: tauri::AppHandle<R>) {
	let shell = app.state::<Arc<Shell>>().inner().clone();
	flush_outbox(&shell).await;
	crate::core::emit(&app, crate::core::EV_PENDING, shell.pending());
}

/// media gets [`UPLOAD_TIMEOUT`]: a photo or a video range on a slow link,
/// going either way, is allowed to take a while. Everything else answers in
/// API time or doesn't — a wedged node must not pin an `<img>` for minutes.
fn timeout_for(url: &str) -> Duration {
	if path_of(url).starts_with("/kurji/") {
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
/// Same client, same cookie, and the drain's own [`Target`] — the box the
/// session is standing on, not a stored address. This is [`forward`] with
/// the body coming off the journal's spool instead of out of the IPC. The
/// core owns *when* a queued photo is posted; this owns *how*, and it is
/// the only "how" the app has.
pub struct ShellUploader {
	http: reqwest::Client,
}

impl ShellUploader {
	pub fn new(http: reqwest::Client) -> Self { Self { http } }
}

impl Uploader for ShellUploader {
	fn post(
		&self,
		token: Option<String>,
		target: Target,
		upload: Upload,
		path: PathBuf,
		op: String,
	) -> Pin<Box<dyn Future<Output = Posted> + Send>> {
		let http = self.http.clone();
		let url = format!("{}{}", target.base, client::conn::MEDIA_POST);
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

/// Nobody has a family yet — the same sentence [`crate::commands`] answers
/// a write with. A request the webview makes before first run is a 503 with
/// this in its body, never a fabricated answer.
pub(crate) const NO_FAMILY: &str = "No family yet — enter your family key first";

/// The path when the webview asked by path — a relative URL, or one on the
/// webview's own origin, which is where a relative URL ends up:
/// `tauri://localhost/…` on desktop, `http(s)://tauri.localhost/…` on
/// Android. Both are ours — the bundles built the URL against the page, and
/// the page came off this shell. `None` is an absolute URL, which names a
/// box of its own and is never re-pointed at another.
fn request_path(url: &str) -> Option<String> {
	if url.starts_with('/') {
		return Some(url.to_owned());
	}
	let (_, rest) = url.split_once("://")?;
	let (host, path) = rest.split_once('/')?;
	let host = host.split(':').next().unwrap_or(host);
	(host == "localhost" || host == "tauri.localhost").then(|| format!("/{path}"))
}

/// Paths resolve against the box being tried; an absolute URL is only
/// allowed if it *is* that box. The webview doesn't get to pick who we talk
/// to — a request that resolves nowhere is refused, never handed on.
pub(crate) fn resolve(target: &Target, url: &str) -> Result<String, String> {
	if let Some(path) = request_path(url) {
		return Ok(format!("{}{path}", target.base));
	}
	// The box's letters must end where its authority does: `evil.com`
	// dressed as `https://box.evil.com` or `https://box@evil.com` also
	// starts with the box, and the cookie must not follow it there. Only
	// nothing or a path may come after; a `?`/`#` is nothing we ever send.
	if let Some(rest) = url.strip_prefix(target.base.as_str()) {
		if rest.is_empty() {
			return Ok(format!("{}/", target.base));
		}
		if rest.starts_with('/') {
			return Ok(format!("{}{rest}", target.base));
		}
	}
	Err(format!("'{url}' isn't on {}", target.base))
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
pub(crate) fn reason(err: &reqwest::Error) -> String {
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

	/// The one box the paths tests dial.
	fn target() -> Target { Target::parse(NODE).unwrap() }

	#[test]
	fn whoami_replays_from_the_cache_only_behind_a_token() {
		let dir =
			std::env::temp_dir().join(format!("talebox_app_whoami_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		let shell = Arc::new(Shell::open_bare(dir));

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
	fn enrolment_carries_the_wake_up_address_and_withdraws_it_by_name() {
		let body: serde_json::Value =
			serde_json::from_str(&enroll_body("deadbeef", None)).unwrap();
		assert_eq!(body["key"], "deadbeef");
		// Not absent — *null*. A login re-enrols, so this is the one path
		// that turns the wakes off when a distributor is uninstalled.
		assert_eq!(body["push"], serde_json::Value::Null);
		assert!(body.as_object().unwrap().contains_key("push"));

		let reg = crate::wake::Registration {
			kind: crate::wake::UNIFIEDPUSH.to_owned(),
			endpoint: "https://ntfy.example/UPxxxx".to_owned(),
		};
		let body: serde_json::Value =
			serde_json::from_str(&enroll_body("deadbeef", Some(&reg))).unwrap();
		assert_eq!(body["push"]["kind"], "unifiedpush");
		assert_eq!(body["push"]["endpoint"], "https://ntfy.example/UPxxxx");
	}

	#[test]
	fn paths_resolve_against_the_box() {
		assert_eq!(
			resolve(&target(), "/auth/user").unwrap(),
			"https://talebox.example/auth/user"
		);
		assert_eq!(
			resolve(&target(), "https://talebox.example/chunk/chunks").unwrap(),
			"https://talebox.example/chunk/chunks"
		);
		assert_eq!(
			resolve(&target(), NODE).unwrap(),
			"https://talebox.example/"
		);
		// The webview's own origin, which is where a relative URL ends up
		assert_eq!(
			resolve(&target(), "tauri://localhost/auth/user").unwrap(),
			"https://talebox.example/auth/user"
		);
		// …and Android's spelling of the same origin
		assert_eq!(
			resolve(&target(), "http://tauri.localhost/auth/health").unwrap(),
			"https://talebox.example/auth/health"
		);
		// Anywhere else is not ours to fetch
		assert!(resolve(&target(), "https://example.invalid/steal").is_err());
	}

	#[test]
	fn only_a_path_rides_the_whole_plan() {
		// A relative URL (or the page's own origin) is the plan's to carry to
		// whichever box answers; an absolute URL names one box and is never
		// re-pointed at another.
		assert_eq!(request_path("/auth/user").as_deref(), Some("/auth/user"));
		assert_eq!(
			request_path("tauri://localhost/a/b?q=1").as_deref(),
			Some("/a/b?q=1")
		);
		assert_eq!(
			request_path("http://tauri.localhost:1420/a").as_deref(),
			Some("/a")
		);
		assert_eq!(request_path(NODE), None);
		assert_eq!(request_path("https://example.invalid/x"), None);
		// A protocol-relative spelling is a *path* once it rides a base —
		// `https://box//evil/x` stays on the box.
		assert_eq!(request_path("//evil/x").as_deref(), Some("//evil/x"));
		assert_eq!(
			resolve(&target(), "//evil/x").unwrap(),
			"https://talebox.example//evil/x"
		);
	}

	#[test]
	fn the_boxes_name_is_not_a_prefix_anyone_may_extend() {
		// The box's letters on somebody else's host — a longer domain, and
		// the box as userinfo. The token must not ride to either.
		assert!(resolve(&target(), "https://talebox.example.evil.com/x").is_err());
		assert!(resolve(&target(), "https://talebox.example@evil.com/x").is_err());
		// A query straight after the host is same-host, but nothing we send
		// looks like that; rejecting it keeps the rule one line long
		assert!(resolve(&target(), "https://talebox.example?x=1").is_err());
	}

	#[test]
	fn only_media_waits_like_an_upload() {
		assert_eq!(
			timeout_for("/kurji/kurji/babab_dabab?max=500"),
			UPLOAD_TIMEOUT
		);
		assert_eq!(
			timeout_for("https://talebox.example/kurji/babab_dabab"),
			UPLOAD_TIMEOUT
		);
		assert_eq!(timeout_for("/auth/user"), TIMEOUT);
		assert_eq!(timeout_for("/chunk/chunks"), TIMEOUT);
		assert_eq!(timeout_for("/kurji"), TIMEOUT);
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
		assert!(is_upload(&req("POST", "/kurji/kurji", true)));
		assert!(is_upload(&req("post", "/kurji/kurji/", true)));
		assert!(is_upload(&req(
			"POST",
			"tauri://localhost/kurji/kurji",
			true
		)));
		// A GET, a PATCH, a DELETE: stale the moment they fail, and a queue
		// for them would be one we invented
		assert!(!is_upload(&req("GET", "/kurji/kurji", true)));
		assert!(!is_upload(&req("PATCH", "/kurji/kurji/babab_dabab", true)));
		// A POST somewhere else, and a POST with no bytes
		assert!(!is_upload(&req("POST", "/auth/login", true)));
		assert!(!is_upload(&req("POST", "/kurji/kurji", false)));
	}

	#[test]
	fn a_delete_and_a_search_are_the_requests_with_an_offline_answer() {
		// The delete: queued beside the journal (docs/offline.md, "Deletes")
		assert!(is_chunk_delete(&req("DELETE", "/chunk/chunks", false)));
		assert!(is_chunk_delete(&req("delete", "/chunk/chunks/", false)));
		assert!(is_chunk_delete(&req(
			"DELETE",
			"tauri://localhost/chunk/chunks",
			false
		)));
		// A delete of anything else fails honestly, like it always did
		assert!(!is_chunk_delete(&req("DELETE", "/kurji/kurji", false)));
		assert!(!is_chunk_delete(&req("PUT", "/chunk/chunks", false)));

		// The search: answered from the mirror when the node can't be asked
		assert!(is_chunk_search(&req("POST", "/chunk/search", false)));
		assert!(!is_chunk_search(&req("GET", "/chunk/search", false)));
		assert!(!is_chunk_search(&req("POST", "/chunk/chunks", false)));
	}

	#[test]
	fn only_a_whole_media_get_is_worth_remembering() {
		let get = reqwest::Method::GET;
		// Path and query, origin-independent: a version (`?max=500`) is its
		// own bytes
		assert_eq!(
			media_key(&get, "/kurji/kurji/babab_dabab?max=500", &[]).as_deref(),
			Some("/kurji/kurji/babab_dabab?max=500")
		);
		assert_eq!(
			media_key(&get, "https://talebox.example/kurji/kurji/babab_dabab", &[]).as_deref(),
			Some("/kurji/kurji/babab_dabab")
		);
		// A fragment is the webview's business, an empty query is no query
		assert_eq!(
			media_key(&get, "/kurji/kurji/babab_dabab?max=500#x", &[]).as_deref(),
			Some("/kurji/kurji/babab_dabab?max=500")
		);
		// A Range is a window of a stream, not the file
		let range = [("Range".to_owned(), "bytes=0-1".to_owned())];
		assert_eq!(media_key(&get, "/kurji/kurji/babab_dabab", &range), None);
		// Only GETs of media content
		assert_eq!(
			media_key(&reqwest::Method::POST, "/kurji/kurji/babab_dabab", &[]),
			None
		);
		assert_eq!(media_key(&get, "/chunk/chunks", &[]), None);
	}

	#[test]
	fn a_path_is_read_without_its_query() {
		assert_eq!(path_of("/kurji/kurji?max=500"), "/kurji/kurji");
		assert_eq!(
			path_of("https://talebox.example/kurji/kurji"),
			"/kurji/kurji"
		);
		assert_eq!(path_of("tauri://localhost/chunk/app#x"), "/chunk/app");
		assert_eq!(path_of("https://talebox.example"), "/");
	}

	#[test]
	fn a_download_is_named_after_the_link() {
		assert_eq!(filename_of("/kurji/babab_dabab?raw=true"), "babab_dabab");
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

	/// **Rust composes a reply's whole wire**: the room's own message door, and a
	/// body of the member's text and the id this device minted — two fields, and
	/// nothing a bubble could not know (docs/notifications.md, "Reply").
	#[test]
	fn a_reply_is_composed_here_and_rides_the_rooms_own_door() {
		let (url, body) = reply_request("babab_dabab", "see you at six", "kabab_dabad");
		assert_eq!(url, "/tavla/conversations/babab_dabab/messages");
		let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(body["text"], "see you at six");
		assert_eq!(body["client_id"], "kabab_dabad");
		// Two fields and nothing else: a mention typed into a bubble is a plain
		// message, never a turn, and there is no third word to become one.
		assert_eq!(body.as_object().unwrap().len(), 2);
	}

	/// **The three-way fork**: what the box's answer means for the outbox. A 2xx
	/// has it; 408/409 and 5xx are "not now"; **a 401, a 429 and a 3xx are "not
	/// now" too** — a session past its cap or a rate limiter is ask-again, and
	/// this client never follows a redirect (`redirect(Policy::none())`); the
	/// rest of the 4xx are final — the same fork `web/apps/tavla/lib/sync.js`
	/// makes for a webview's queue.
	#[test]
	fn a_replys_answer_is_landed_refused_or_later() {
		assert_eq!(reply_verdict(200), Verdict::Landed);
		assert_eq!(reply_verdict(202), Verdict::Landed);
		// 408/409 are the box's own "not now" (sync.js::later), and 5xx is a box
		// coming up — the queue holds the words.
		assert_eq!(reply_verdict(408), Verdict::Retry);
		assert_eq!(reply_verdict(409), Verdict::Retry);
		assert_eq!(reply_verdict(500), Verdict::Retry);
		assert_eq!(reply_verdict(503), Verdict::Retry);
		// **A 401 is a renewable session, not a final no** (a token past its cap
		// or revoked): the words wait for the login that renews it rather than
		// being deleted while the shade says "on its way". A 429 is a rate
		// limiter, and a 3xx is the box not answering at all — this client will
		// not follow it.
		assert_eq!(reply_verdict(401), Verdict::Retry);
		assert_eq!(reply_verdict(429), Verdict::Retry);
		assert_eq!(reply_verdict(302), Verdict::Retry);
		// Final noes: a stranger's 404, a member's 403, a full chat's 413, and a
		// malformed request's 400 — the member's words stay and the reason is
		// theirs to hear, never deleted on a write that did not land.
		assert_eq!(reply_verdict(403), Verdict::Rejected);
		assert_eq!(reply_verdict(404), Verdict::Rejected);
		assert_eq!(reply_verdict(413), Verdict::Rejected);
		assert_eq!(reply_verdict(400), Verdict::Rejected);
	}
}
