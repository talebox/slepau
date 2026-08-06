//! The web dist, served as nginx serves it.
//!
//! nginx answers two kinds of request for this stack: the ones it proxies
//! to a slepau, and the ones it reads off disk. The proxied half is
//! nginx's job and stays nginx's job — replacing it is a chapter-3
//! question (`docs/talebox_family.md`, scope honesty #3). This module is
//! the *disk* half, moved into the binary so a node is one file: the front
//! door `scripts/nginx.nu` renders from `config/routes.toml` (its pages,
//! `/web/` and `/login`), rule for rule.
//!
//! | request | file, under the dist root |
//! |---|---|
//! | `/web/<rest>` | `<rest>` (`location /web/ { alias …dist/; }`) |
//! | `/` | `talebox/home.html` (`index home.html index.html`) |
//! | `/<name>` | `talebox/<name>`, the front door's own root |
//! | `/emojis`, `/emojis/` | `emojis/index.html` |
//! | `/login…` (GET) | `login/index.html` |
//! | `/auth/`, `/chunk/`, `/media/` | `<svc>/home.html` |
//! | `/auth/app…`, `/chunk/app…`, `/media/app…` | `<svc>/index.html` |
//!
//! The last row is the SPA fallback, and it is a *prefix* match on
//! purpose: `location ~ ^/chunk/app` answers `/chunk/app/babab-dabab`
//! with the same `index.html`, which is what makes a deep route survive a
//! reload (commit `dc6784c`, which made the shell's own `shell.js` and
//! `shell.css` absolute for exactly this reason — a relative one resolves
//! against `/chunk/app/…` and 404s).
//!
//! Pre-compressed twins are served the way `brotli_static on` serves
//! them: `<file>.br` when the client says it takes br, the plain file
//! otherwise. Parcel writes both.

use std::{
	future::IntoFuture,
	net::SocketAddr,
	path::{Path, PathBuf},
	str::FromStr,
};

use axum::{
	body::Body,
	extract::Request,
	http::{header, HeaderValue, StatusCode},
	response::{IntoResponse, Response},
	routing::get,
	Router,
};
use log::{error, info};
use tokio::{sync::watch, task::JoinHandle};

mod embedded {
	include!(concat!(env!("OUT_DIR"), "/dist.rs"));
}

/// Where the dist comes from: baked in, or read off disk.
///
/// `TALEBOX_WEB_DIST` wins when set, so a release binary can still be
/// pointed at a freshly built dist without a rebuild; otherwise it is
/// whatever `build.rs` embedded, and failing that `web/dist` relative to
/// the working directory — which is what every `run_*` script means.
#[derive(Clone, Debug)]
pub enum Dist {
	Embedded,
	Dir(PathBuf),
}

impl Dist {
	pub fn resolve() -> Self {
		match std::env::var("TALEBOX_WEB_DIST") {
			Ok(dir) if !dir.is_empty() => Dist::Dir(dir.into()),
			_ if !embedded::FILES.is_empty() => Dist::Embedded,
			_ => Dist::Dir("web/dist".into()),
		}
	}

	/// How many files it can serve, for the boot log. `None` means it is
	/// reading a folder, so the answer changes under it.
	pub fn len(&self) -> Option<usize> {
		match self {
			Dist::Embedded => Some(embedded::FILES.len()),
			Dist::Dir(_) => None,
		}
	}

	fn get(&self, rel: &str) -> Option<Vec<u8>> {
		match self {
			Dist::Embedded => embedded::FILES
				.binary_search_by_key(&rel, |(k, _)| k)
				.ok()
				.map(|i| embedded::FILES[i].1.to_vec()),
			// `..` can't climb out: every path this module builds is made
			// of literals and one url-decoded segment list (see `clean`).
			Dist::Dir(root) => std::fs::read(root.join(rel)).ok(),
		}
	}
}

/// Serves the dist on `TALEBOX_WEB_SOCKET` (default `0.0.0.0:4000` — the
/// one port in the 400x block no slepau uses).
///
/// `TALEBOX_WEB=0` turns it off, for a deployment where nginx keeps
/// reading the files off disk and the binary needn't answer for them.
pub async fn spawn(mut shutdown_rx: watch::Receiver<()>) -> Option<JoinHandle<()>> {
	if matches!(
		std::env::var("TALEBOX_WEB").as_deref(),
		Ok("0" | "off" | "false" | "no")
	) {
		info!("[talebox] TALEBOX_WEB is off; nginx serves the dist off disk.");
		return None;
	}
	let socket = SocketAddr::from_str(
		&std::env::var("TALEBOX_WEB_SOCKET").unwrap_or_else(|_| "0.0.0.0:4000".into()),
	)
	.expect("TALEBOX_WEB_SOCKET to be valid");

	let dist = Dist::resolve();
	match dist.len() {
		Some(n) => info!("[talebox] Serving {n} embedded web files on '{socket}'."),
		None => info!("[talebox] Serving the web from {dist:?} on '{socket}'."),
	}

	let listener = tokio::net::TcpListener::bind(socket)
		.await
		.unwrap_or_else(|err| panic!("the web listener couldn't bind {socket}: {err}"));
	let server = axum::serve(listener, routes(dist).into_make_service())
		.with_graceful_shutdown(async move {
			shutdown_rx.changed().await.ok();
			info!("[talebox] Web listener shutting down gracefully");
		});
	Some(tokio::spawn(async move {
		if let Err(err) = server.into_future().await {
			error!("[talebox] The web listener stopped: {err}");
		}
	}))
}

/// The disk half of nginx, as a router.
///
/// Plus the two things the *binary* answers for on this port and nowhere
/// else: `/version`, and the release lane ([`crate::release`]) a phone
/// installs the family's APK from.
pub fn routes(dist: Dist) -> Router {
	Router::new()
		.route("/version", get(version))
		.merge(crate::release::routes())
		.fallback(move |req: Request| {
			let dist = dist.clone();
			async move { serve(&dist, req) }
		})
}

/// What this node is running — E point 3's "the front door toasts the
/// version" needs something to read, and E point 4's format versions
/// belong beside it: they are what an older build refuses a snapshot on.
async fn version() -> Response {
	let body = serde_json::json!({
		"name": "talebox",
		"version": crate::VERSION,
		"built": option_env!("APP_BUILD_TIME"),
		"format": {
			"head": pool::head::HEAD_FORMAT,
			"manifest": pool::head::MANIFEST_FORMAT,
		},
	});
	(
		[(header::CONTENT_TYPE, "application/json")],
		body.to_string(),
	)
		.into_response()
}

fn serve(dist: &Dist, req: Request) -> Response {
	let path = req.uri().path().to_owned();
	let Some(rel) = route(&path, req.method()) else {
		return StatusCode::NOT_FOUND.into_response();
	};
	let br = req
		.headers()
		.get(header::ACCEPT_ENCODING)
		.and_then(|v| v.to_str().ok())
		.is_some_and(|v| v.split(',').any(|v| v.trim().starts_with("br")));

	if br {
		if let Some(body) = dist.get(&format!("{rel}.br")) {
			return file(&rel, body, true);
		}
	}
	match dist.get(&rel) {
		Some(body) => file(&rel, body, false),
		None => StatusCode::NOT_FOUND.into_response(),
	}
}

fn file(rel: &str, body: Vec<u8>, br: bool) -> Response {
	let mut res = Response::new(Body::from(body));
	res.headers_mut().insert(
		header::CONTENT_TYPE,
		HeaderValue::from_static(content_type(rel)),
	);
	if br {
		res
			.headers_mut()
			.insert(header::CONTENT_ENCODING, HeaderValue::from_static("br"));
	}
	res
}

/// The request path a nginx `location` would have resolved, as a path
/// relative to the dist root. `None` is a 404.
fn route(path: &str, method: &axum::http::Method) -> Option<String> {
	// `location /login` is GET-for-the-page, POST-to-auth. The proxy half
	// is nginx's; here a POST is simply not a file.
	let readable = matches!(method, &axum::http::Method::GET | &axum::http::Method::HEAD);

	if let Some(rest) = path.strip_prefix("/web/") {
		return clean(rest);
	}
	if path == "/login" || path.starts_with("/login/") {
		return readable.then(|| "login/index.html".into());
	}
	if path == "/emojis" || path == "/emojis/" {
		return Some("emojis/index.html".into());
	}
	for svc in ["auth", "chunk", "media"] {
		if path == format!("/{svc}/") {
			return Some(format!("{svc}/home.html"));
		}
		// A prefix, not an exact match: the SPA's deep routes reload
		if path.starts_with(&format!("/{svc}/app")) {
			return Some(format!("{svc}/index.html"));
		}
	}
	// The front door's own root, `index home.html index.html`
	if path == "/" {
		return Some("talebox/home.html".into());
	}
	let rest = path.strip_prefix('/')?;
	if rest.contains('/') {
		// Deeper than the front door's root: nginx would have needed a
		// `location` for it, and there isn't one
		return None;
	}
	clean(rest).map(|v| format!("talebox/{v}"))
}

/// A relative path with no way out of the dist root.
fn clean(rest: &str) -> Option<String> {
	let rest = rest.split(['?', '#']).next().unwrap_or_default();
	if rest.is_empty() {
		return None;
	}
	let mut out = Vec::new();
	for part in rest.split('/') {
		match part {
			"" | "." => continue,
			".." => return None,
			v => out.push(v),
		}
	}
	(!out.is_empty()).then(|| out.join("/"))
}

fn content_type(rel: &str) -> &'static str {
	match Path::new(rel).extension().and_then(|v| v.to_str()) {
		Some("html") => "text/html; charset=utf-8",
		Some("js" | "mjs") => "text/javascript; charset=utf-8",
		Some("css") => "text/css; charset=utf-8",
		Some("json" | "map") => "application/json",
		Some("svg") => "image/svg+xml",
		Some("png") => "image/png",
		Some("jpg" | "jpeg") => "image/jpeg",
		Some("webp") => "image/webp",
		Some("gif") => "image/gif",
		Some("ico") => "image/x-icon",
		Some("woff2") => "font/woff2",
		Some("woff") => "font/woff",
		Some("ttf") => "font/ttf",
		Some("wasm") => "application/wasm",
		Some("txt" | "md") => "text/plain; charset=utf-8",
		Some("webmanifest") => "application/manifest+json",
		_ => "application/octet-stream",
	}
}

#[cfg(test)]
mod tests {
	use axum::http::Method;

	use super::*;

	fn get(path: &str) -> Option<String> { route(path, &Method::GET) }

	#[test]
	fn the_front_door_is_taleboxs_home() {
		assert_eq!(get("/").as_deref(), Some("talebox/home.html"));
		assert_eq!(
			get("/favicon.png").as_deref(),
			Some("talebox/favicon.png"),
			"root = dist/talebox"
		);
	}

	#[test]
	fn web_is_the_whole_dist() {
		assert_eq!(
			get("/web/chunk/index.abc.js").as_deref(),
			Some("chunk/index.abc.js")
		);
		assert_eq!(
			get("/web/login/index.html").as_deref(),
			Some("login/index.html")
		);
	}

	#[test]
	fn a_deep_spa_route_reloads_into_the_apps_index() {
		// The rule commit dc6784c depends on: `location ~ ^/chunk/app`
		for path in ["/chunk/app", "/chunk/app/", "/chunk/app/babab-dabab"] {
			assert_eq!(get(path).as_deref(), Some("chunk/index.html"), "{path}");
		}
		assert_eq!(get("/media/app/xyz").as_deref(), Some("media/index.html"));
		assert_eq!(get("/auth/app").as_deref(), Some("auth/index.html"));
	}

	#[test]
	fn a_services_own_slash_is_its_home_page() {
		assert_eq!(get("/chunk/").as_deref(), Some("chunk/home.html"));
		assert_eq!(get("/auth/").as_deref(), Some("auth/home.html"));
		assert_eq!(get("/media/").as_deref(), Some("media/home.html"));
	}

	#[test]
	fn login_is_a_page_to_read_and_an_api_to_post() {
		assert_eq!(get("/login").as_deref(), Some("login/index.html"));
		assert_eq!(
			get("/login/?path=%2Fchunk").as_deref(),
			Some("login/index.html")
		);
		assert_eq!(
			route("/login", &Method::POST),
			None,
			"the POST half is auth's, through nginx"
		);
	}

	#[test]
	fn emojis_has_its_one_location() {
		assert_eq!(get("/emojis").as_deref(), Some("emojis/index.html"));
		assert_eq!(get("/emojis/").as_deref(), Some("emojis/index.html"));
	}

	#[test]
	fn nothing_climbs_out_of_the_dist() {
		assert_eq!(get("/web/../../etc/passwd"), None);
		assert_eq!(get("/web/chunk/../login/index.html"), None);
		// Proxied paths are nginx's; this half doesn't invent an answer
		assert_eq!(get("/chunk/chunks"), None);
		assert_eq!(get("/page/babab-dabab"), None);
	}

	#[test]
	fn content_types_are_the_ones_a_module_script_needs() {
		// Serving .js as text/plain is what a hand-rolled config gets
		// wrong, and browsers refuse the module (see scripts/app.nu)
		assert_eq!(
			content_type("chunk/index.js"),
			"text/javascript; charset=utf-8"
		);
		assert_eq!(content_type("chunk/index.html"), "text/html; charset=utf-8");
		assert_eq!(content_type("a.css"), "text/css; charset=utf-8");
	}
}
