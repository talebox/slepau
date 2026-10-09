//! **The front door, in this process.** The router `serve.rs` mounts, asked
//! questions with no listener, no port and no box.
//!
//! This suite is what `src/lib.rs` is for. Before `talebox` was a library
//! every question about the door cost a booted node and five listeners, so
//! the answers that got asserted were the ones a spawned process makes
//! cheap — and the ones it doesn't (what exactly does `/version` say? what
//! does an unknown path answer? does a pre-compressed twin actually get
//! served?) went unasked. [`tower::ServiceExt::oneshot`] is the same
//! pattern `auth::ends` and `auth::validate` already test their routers
//! with; this is that pattern arriving at the node's own door.
//!
//! The division of labour with the two suites next to it:
//!
//! | file | asks |
//! |---|---|
//! | `src/web/tests.rs` | *what does this path resolve to* — one `Route` value per request, no I/O at all |
//! | this file | *what does the door answer* — status, headers, bytes |
//! | `tests/it/one_binary.rs` | *does a real process bind and serve it* |
//!
//! No federation here on purpose: [`talebox::web::routes`] takes `None` for
//! both the node and the blob plane, which is a box in a federation of zero
//! — the behaviour every doc-layer rule is a diff against.

use axum::{
	body::Body,
	http::{Request, StatusCode},
};
use talebox::web::{Dist, routes};
use tower::ServiceExt;

use crate::{node::fake_dist, tmp::TmpDir};

/// The door off a scratch dist, with no wire and no blob plane.
fn door(test: &str) -> (TmpDir, axum::Router) {
	let dir = TmpDir::new("door", test);
	fake_dist(&dir);
	let router = routes(Dist::Dir(dir.to_path_buf()), None, None);
	(dir, router)
}

async fn get(router: axum::Router, path: &str) -> (StatusCode, String) {
	let res = router
		.oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
		.await
		.unwrap();
	let status = res.status();
	let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
		.await
		.unwrap();
	(status, String::from_utf8_lossy(&bytes).into_owned())
}

/// E point 3's toast has to have something to read, and E point 4's refusal
/// has to have something to compare: an older build declines a snapshot from
/// the future by *format*, so the format numbers are part of the answer and
/// not decoration on it.
#[tokio::test]
async fn the_door_says_what_build_it_is_and_what_formats_it_speaks() {
	let (_dir, router) = door("version");
	let (status, body) = get(router, "/version").await;
	assert_eq!(status, StatusCode::OK);
	let v: serde_json::Value = serde_json::from_str(&body).expect("/version is JSON");
	assert_eq!(v["name"], "talebox");
	assert_eq!(v["version"], talebox::VERSION);
	assert_eq!(v["format"]["head"], pool::head::HEAD_FORMAT);
	assert_eq!(v["format"]["manifest"], pool::head::MANIFEST_FORMAT);
}

/// The door's own root is a file in the dist, not a redirect and not a
/// directory listing. A family that types the box's address gets the page.
#[tokio::test]
async fn the_root_is_the_front_doors_own_page() {
	let (_dir, router) = door("root");
	let (status, body) = get(router, "/").await;
	assert_eq!(status, StatusCode::OK);
	assert!(body.contains("front door"), "got: {body:?}");
}

/// **An unknown path is a 404, never a guess.** The fallback is where every
/// path that matched no rule lands, and a door that invented a service for
/// one would forward a stranger's request into a slepau.
///
/// Deliberately not in the list: anything under a service prefix. `/chunk/…`
/// is *chunk's* to answer however it likes, 404 included — the door's job
/// there is to strip the prefix and proxy, and with no chunk behind it that
/// is a 502 rather than a routing decision. Asserting 404 on one of those
/// would be asserting that the door second-guesses the service.
#[tokio::test]
async fn a_path_no_rule_matches_is_a_404_and_not_a_guess() {
	let (_dir, router) = door("unknown");
	for path in ["/nope", "/nope/deeper", "/web/not-a-file.js"] {
		let (status, _) = get(router.clone(), path).await;
		assert_eq!(
			status,
			StatusCode::NOT_FOUND,
			"{path} matched something it shouldn't have"
		);
	}
}

/// `/chunk` is a `301` to `/chunk/` — nginx's directory behaviour, made
/// explicit. Permanent, because the trailing slash is the canonical form and
/// a browser may remember it.
#[tokio::test]
async fn a_service_root_without_its_slash_is_a_permanent_redirect() {
	let (_dir, router) = door("slash");
	let res = router
		.oneshot(
			Request::builder()
				.uri("/chunk")
				.body(Body::empty())
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(res.status(), StatusCode::MOVED_PERMANENTLY);
	assert_eq!(
		res.headers().get("location").unwrap(),
		"/chunk/",
		"the redirect has to name the canonical form"
	);
}

/// **A deep SPA route survives a reload.** `/app/chunk/babab-dabab` is a
/// prefix match onto the shell, which is what makes a bookmarked note open
/// instead of 404ing — and the reason commit `dc6784c` made the shell's own
/// assets absolute. The *old* member door (`/chunk/app…`) bounces to the one
/// member url instead of serving a second copy of the app.
#[tokio::test]
async fn a_deep_app_route_is_answered_by_the_shell_it_reloads_into() {
	let (_dir, router) = door("spa");
	for path in [
		"/app",
		"/app/chunk",
		"/app/chunk/babab-dabab",
		"/app/chunk/a/b/c",
	] {
		let (status, body) = get(router.clone(), path).await;
		assert_eq!(status, StatusCode::OK, "{path}");
		assert!(body.contains("shell"), "{path} got: {body:?}");
	}
	for (path, to) in [
		("/chunk/app", "/app/chunk"),
		("/chunk/app/babab-dabab", "/app/chunk/babab-dabab"),
	] {
		let res = door("spa")
			.1
			.oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
			.await
			.unwrap();
		assert_eq!(res.status(), StatusCode::FOUND, "{path}");
		assert_eq!(res.headers().get("location").unwrap(), to, "{path}");
	}
}

/// Parcel writes `<file>` and `<file>.br`; the door serves the twin only to a
/// client that said it takes it, exactly as `brotli_static on` does. The
/// `Content-Encoding` is the assertion: a browser handed brotli bytes without
/// it renders mojibake.
#[tokio::test]
async fn a_client_that_takes_brotli_gets_the_twin_and_is_told_so() {
	let dir = TmpDir::new("door", "brotli");
	fake_dist(&dir);
	std::fs::write(dir.join("talebox/home.html.br"), b"\x00compressed").unwrap();
	let router = routes(Dist::Dir(dir.to_path_buf()), None, None);

	let plain = router
		.clone()
		.oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
		.await
		.unwrap();
	assert!(
		plain.headers().get("content-encoding").is_none(),
		"a client that didn't ask for brotli must get the plain file"
	);

	let br = router
		.oneshot(
			Request::builder()
				.uri("/")
				.header("accept-encoding", "gzip, deflate, br")
				.body(Body::empty())
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(br.headers().get("content-encoding").unwrap(), "br");
	assert_eq!(
		br.headers().get("content-type").unwrap(),
		"text/html; charset=utf-8",
		"the twin keeps the *original* file's type — the encoding is the only \
		 thing that changed"
	);
}
