//! The front door, inside the app.
//!
//! Tauri's own `tauri://localhost` handler only knows the embedded bundle, so
//! `<img src="/media/…">` — an element load, not a `fetch` — used to get
//! `index.html` back with a cheerful 200. This replaces that handler
//! (registering `tauri` ourselves makes Tauri skip its own) and routes the
//! same table nginx does: a **node path** is proxied to the configured node
//! with the core's cookie on it, everything else is the asset it always was.
//!
//! Doing it here rather than in the bridge is what makes it complete. There is
//! no list of elements to keep up with — `src`, `srcset`, `<source>`,
//! `<video poster>`, `<audio>`, `<object data>`, CSS `url()`, a download link,
//! XHR, `EventSource`, a `Request` object the `fetch` patch declines to touch
//! — and no list of services either: every slepau the front door routes is
//! carried, not just media.

use std::sync::Arc;

use client::secret::TokenStore;
use log::{debug, warn};
use tauri::{
	http::{header, Request, Response, StatusCode},
	AppHandle, Manager, Runtime, UriSchemeContext, UriSchemeResponder,
};

use crate::{core::Shell, http};

/// The scheme we take over. Tauri only registers its own when we haven't.
pub const SCHEME: &str = "tauri";

/// Every slepau the door routes (`config/routes.toml`), including the two that
/// only exist behind a cargo feature. Twin of `NODE_PATH` in `app/src/bridge.js`.
const SERVICES: [&str; 6] = ["auth", "chunk", "media", "vreji", "zarci", "samn"];

/// …minus the pages this shell serves itself (`/chunk/app`, `/chunk/`, …).
/// Twin of `APP_PATH` there.
const PAGES: [&str; 3] = ["auth", "chunk", "media"];

/// The origin the webview sees us as, which is the only one allowed to read
/// what we hand back.
#[cfg(any(windows, target_os = "android"))]
const ORIGIN: &str = "http://tauri.localhost";
#[cfg(not(any(windows, target_os = "android")))]
const ORIGIN: &str = "tauri://localhost";

/// Request headers that describe *this* hop, or that we set ourselves.
/// `accept-encoding` is dropped deliberately: this client doesn't decompress
/// (no gzip/brotli features), so asking for an encoding we can't undo would
/// hand the webview bytes it can't read.
const SKIP_REQUEST: [&str; 7] = [
	"host",
	"origin",
	"referer",
	"cookie",
	"accept-encoding",
	"connection",
	"content-length",
];

/// Answer headers the webview doesn't get. The core keeps the token, so a
/// cookie for `tauri://localhost` would be a second, useless copy of it; the
/// origin is ours to state. Hop-by-hop ones are already gone (`http.rs`).
const SKIP_REPLY: [&str; 2] = ["set-cookie", "access-control-allow-origin"];

/// Is this the node's to answer, rather than the bundle's?
pub fn is_node_path(path: &str) -> bool {
	let Some((service, rest)) = path.strip_prefix('/').and_then(|p| p.split_once('/'))
	else {
		return false;
	};
	if !SERVICES.contains(&service) {
		return false;
	}
	!(PAGES.contains(&service) && (rest.is_empty() || rest.starts_with("app")))
}

pub fn front_door<R: Runtime>(
	ctx: UriSchemeContext<'_, R>,
	request: Request<Vec<u8>>,
	responder: UriSchemeResponder,
) {
	let app = ctx.app_handle().clone();
	let uri = request.uri().clone();
	let method = request.method().to_string();
	let headers = request_headers(request.headers());
	let body = request.into_body();

	let path = uri.path().to_owned();
	let target = match uri.query() {
		Some(query) => format!("{path}?{query}"),
		None => path.clone(),
	};

	tauri::async_runtime::spawn(async move {
		let answer = if is_node_path(&path) {
			from_node(&app, &method, &target, headers, body).await
		} else {
			from_bundle(&app, &path, &target).await
		};
		responder.respond(answer);
	});
}

/// The node's answer, with the core's cookie on the way out. Unreachable is a
/// `503` with the reason in it — an element only ever says "error", and the
/// text is what `retry_after` and the logs get to read.
async fn from_node<R: Runtime>(
	app: &AppHandle<R>,
	method: &str,
	target: &str,
	headers: Vec<(String, String)>,
	body: Vec<u8>,
) -> Response<Vec<u8>> {
	let Some(shell) = app.try_state::<Arc<Shell>>().map(|s| s.inner().clone()) else {
		return text(StatusCode::SERVICE_UNAVAILABLE, "The core isn't up yet");
	};
	let method =
		reqwest::Method::from_bytes(method.as_bytes()).unwrap_or(reqwest::Method::GET);

	let has_token = shell.token().get().is_some();
	match http::fetch_bytes(&shell, method.clone(), target, headers, body).await {
		Ok(reply) => {
			debug!("{method} {target} -> {} (token={has_token})", reply.status);
			node_response(reply)
		},
		Err(reason) => {
			debug!("{method} {target} didn't resolve: {reason} (token={has_token})");
			text(StatusCode::SERVICE_UNAVAILABLE, &reason)
		},
	}
}

/// The node's status and headers, as the webview may see them.
fn node_response(reply: http::BytesReply) -> Response<Vec<u8>> {
	let mut out = Response::builder()
		.status(StatusCode::from_u16(reply.status).unwrap_or(StatusCode::BAD_GATEWAY))
		.header("Access-Control-Allow-Origin", ORIGIN);
	for (k, v) in reply.headers {
		if SKIP_REPLY.iter().any(|s| k.eq_ignore_ascii_case(s)) {
			continue;
		}
		out = out.header(k, v);
	}
	out
		.body(reply.body)
		.unwrap_or_else(|err| text(StatusCode::BAD_GATEWAY, &err.to_string()))
}

/// The embedded bundle, resolved exactly the way Tauri's own handler does
/// (`path` → `path.html` → `path/index.html` → `index.html`), which is why
/// `/chunk/app` resolves and an unknown path lands on the shell's screen.
async fn from_bundle<R: Runtime>(
	app: &AppHandle<R>,
	path: &str,
	target: &str,
) -> Response<Vec<u8>> {
	if let Some(asset) = app.asset_resolver().get(path.to_owned()) {
		let mut out = Response::builder()
			.header("Access-Control-Allow-Origin", ORIGIN)
			.header(header::CONTENT_TYPE, &asset.mime_type);
		if let Some(csp) = &asset.csp_header {
			out = out.header("Content-Security-Policy", csp);
		}
		return out
			.body(asset.bytes)
			.unwrap_or_else(|err| text(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string()));
	}
	// `cargo tauri android dev`: the bundle is on the CLI's dev server, not in
	// the binary. Desktop dev serves itself and never reaches this.
	match app.config().build.dev_url.clone() {
		Some(dev) => from_dev_server(app, &dev, target).await,
		None => {
			warn!("No asset at {path}.");
			text(StatusCode::NOT_FOUND, &format!("No asset at {path}"))
		},
	}
}

async fn from_dev_server<R: Runtime>(
	app: &AppHandle<R>,
	dev: &tauri::Url,
	target: &str,
) -> Response<Vec<u8>> {
	let Some(shell) = app.try_state::<Arc<Shell>>().map(|s| s.inner().clone()) else {
		return text(StatusCode::SERVICE_UNAVAILABLE, "The core isn't up yet");
	};
	let url = format!("{}{}", dev.as_str().trim_end_matches('/'), target);
	match shell.http.get(&url).send().await {
		Ok(reply) => {
			let status = reply.status();
			let mime = reply
				.headers()
				.get(header::CONTENT_TYPE)
				.and_then(|v| v.to_str().ok())
				.unwrap_or("application/octet-stream")
				.to_owned();
			let body = reply.bytes().await.unwrap_or_default().to_vec();
			Response::builder()
				.status(status.as_u16())
				.header("Access-Control-Allow-Origin", ORIGIN)
				.header(header::CONTENT_TYPE, mime)
				.body(body)
				.unwrap_or_else(|err| text(StatusCode::BAD_GATEWAY, &err.to_string()))
		},
		Err(err) => text(
			StatusCode::SERVICE_UNAVAILABLE,
			&format!("The dev server at {dev} didn't answer: {err}"),
		),
	}
}

fn request_headers(headers: &header::HeaderMap) -> Vec<(String, String)> {
	headers
		.iter()
		.filter(|(k, _)| !SKIP_REQUEST.contains(&k.as_str()))
		.filter_map(|(k, v)| Some((k.as_str().to_owned(), v.to_str().ok()?.to_owned())))
		.collect()
}

fn text(status: StatusCode, body: &str) -> Response<Vec<u8>> {
	Response::builder()
		.status(status)
		.header("Access-Control-Allow-Origin", ORIGIN)
		.header(header::CONTENT_TYPE, "text/plain;charset=utf-8")
		.body(body.as_bytes().to_vec())
		.expect("a plain text response")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_door_routes_what_nginx_routes() {
		// The pixels this whole module exists for, in every shape the bundles
		// ask for them (`UserPhotos.svelte`, `Media.svelte`, `formatting.js`)
		assert!(is_node_path("/media/babab_dabab"));
		assert!(is_node_path("/media/media/babab_dabab"));
		assert!(is_node_path("/media/stream"));
		// And every other service the door carries, not just media
		assert!(is_node_path("/auth/user/babab_dabab/photo"));
		assert!(is_node_path("/chunk/chunks"));
		assert!(is_node_path("/vreji/logs"));
		assert!(is_node_path("/zarci/parts"));
		assert!(is_node_path("/samn/nodes"));
	}

	#[test]
	fn the_pages_the_shell_serves_stay_ours() {
		// `app_dist` mirrors these into the binary; asking the node for them
		// would be a round trip for a file we're holding
		for path in [
			"/chunk/",
			"/chunk/app",
			"/chunk/app/babab_dabab",
			"/auth/app",
		] {
			assert!(!is_node_path(path), "{path} is the bundle's");
		}
		// Assets, the shell's own screen, and the login page
		for path in [
			"/",
			"/web/chunk/index.js",
			"/login",
			"/index.html",
			"/chunk",
		] {
			assert!(!is_node_path(path), "{path} is the bundle's");
		}
		// Not a service at all
		assert!(!is_node_path("/page/babab_dabab"));
		assert!(!is_node_path("relative"));
	}

	#[test]
	fn what_the_webview_asks_for_travels_except_this_hop() {
		let mut headers = header::HeaderMap::new();
		// Seeking a video and revalidating a thumbnail have to reach the node
		headers.insert("range", "bytes=0-1023".parse().unwrap());
		headers.insert("if-none-match", "\"abc\"".parse().unwrap());
		headers.insert("accept", "image/webp,*/*".parse().unwrap());
		// Ours to set, or true of this hop only
		headers.insert("cookie", "auth=stolen".parse().unwrap());
		headers.insert("host", "tauri.localhost".parse().unwrap());
		headers.insert("origin", "tauri://localhost".parse().unwrap());
		// We don't decompress, so we must not ask anyone to
		headers.insert("accept-encoding", "gzip, br".parse().unwrap());

		let mut out = request_headers(&headers);
		out.sort();
		assert_eq!(out, vec![
			("accept".to_owned(), "image/webp,*/*".to_owned()),
			("if-none-match".to_owned(), "\"abc\"".to_owned()),
			("range".to_owned(), "bytes=0-1023".to_owned()),
		]);
	}

	#[test]
	fn the_node_answers_for_itself_but_never_hands_over_the_token() {
		// media's "not yet": the status and Retry-After are the whole message,
		// and `Media.svelte`'s on_error loop reads them through `retry_after`
		let out = node_response(http::BytesReply {
			status: 202,
			headers: vec![
				("retry-after".into(), "5".into()),
				("content-type".into(), "image/webp".into()),
				("set-cookie".into(), "auth=v4.local.tok; Path=/".into()),
				(
					"access-control-allow-origin".into(),
					"https://elsewhere".into(),
				),
			],
			body: b"building".to_vec(),
		});
		assert_eq!(out.status(), StatusCode::ACCEPTED);
		assert_eq!(out.headers().get("retry-after").unwrap(), "5");
		assert_eq!(out.headers().get("content-type").unwrap(), "image/webp");
		assert!(out.headers().get("set-cookie").is_none());
		assert_eq!(
			out.headers().get("access-control-allow-origin").unwrap(),
			ORIGIN,
			"the node doesn't get to say who may read this"
		);
		assert_eq!(out.body(), b"building");

		// Bytes are bytes: a partial answer stays partial, range and all
		let out = node_response(http::BytesReply {
			status: 206,
			headers: vec![("content-range".into(), "bytes 0-1023/4096".into())],
			body: vec![0, 1, 250, 255],
		});
		assert_eq!(out.status(), StatusCode::PARTIAL_CONTENT);
		assert_eq!(
			out.headers().get("content-range").unwrap(),
			"bytes 0-1023/4096"
		);
		assert_eq!(out.body(), &vec![0, 1, 250, 255]);
	}
}
