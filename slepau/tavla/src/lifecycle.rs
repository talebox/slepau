//! The turn's lifecycle edges — what docs/tavla_sync.md left to the box
//! and the robustness sweep found open (TAVLA-1..4): the door refuses
//! whoever isn't a member, caps what a body carries and how often one
//! address may knock; a turn that leaks (its driver dropped, panicked,
//! silent past the TTL, or stopped) never locks its conversation; an
//! upstream that hangs ends the turn with a sentence; a transcript torn
//! on disk is never written over.
//!
//! Each test asserts the promise, through the real router
//! (`serve::router`, driven with `oneshot`) or the real handlers, against
//! an upstream that is a socket the test controls — never the network.

use std::{
	fs,
	path::Path,
	sync::{Arc, Once},
};

use axum::{
	Router,
	body::{Body, to_bytes},
	http::{Request, StatusCode},
	response::Response,
};
use pasetors::{
	claims::Claims,
	keys::{AsymmetricKeyPair, Generate},
	public,
	version4::V4,
};
use tokio::sync::{broadcast, watch};
use tower::ServiceExt;

use crate::{
	config::{AppConfig, build_http_client},
	serve::{self, AppState},
	turns::Turns,
};

// ============================================================================
// The rig: the real router, a token minted here
// ============================================================================

/// A keypair for this test process, generated into `.tmp/` (the shape of
/// auth's own `test_env`, which is `pub(crate)` there) and pointed at
/// before anything touches `auth::validate::KP` — which panics without
/// key files, and a worktree has none.
fn keys() {
	static ONCE: Once = Once::new();
	ONCE.call_once(|| {
		let dir = Path::new(concat!(
			env!("CARGO_MANIFEST_DIR"),
			"/../../.tmp/test_tavla_keys"
		));
		fs::remove_dir_all(dir).ok();
		fs::create_dir_all(dir).unwrap();
		let kp = AsymmetricKeyPair::<V4>::generate().unwrap();
		fs::write(dir.join("public.k"), kp.public.as_bytes()).unwrap();
		fs::write(dir.join("secret.k"), kp.secret.as_bytes()).unwrap();
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("K_PUBLIC", dir.join("public.k")) };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("K_SECRET", dir.join("secret.k")) };
	});
}

/// The cookie a signed-in `user` carries, minted the way login mints.
fn cookie(user: &str) -> String {
	keys();
	let mut claims = Claims::new().unwrap();
	claims.issuer("talebox").unwrap();
	claims.audience("talebox").unwrap();
	claims.add_additional("user", user).unwrap();
	let token = public::sign(&auth::validate::KP.secret, &claims, None, None).unwrap();
	format!("auth={token}")
}

/// The real router over a state whose upstream is `upstream`.
fn app(upstream: &str) -> (Router, AppState) {
	keys();
	let state = AppState {
		config: Arc::new(AppConfig {
			upstream_url: upstream.to_string(),
			max_iterations: 4,
			..Default::default()
		}),
		client: build_http_client(),
		turns: Turns::new(),
		resource_tx: broadcast::channel(64).0,
	};
	(serve::router(state.clone(), watch::channel(()).1), state)
}

/// A request the way nginx hands one over: `x-real-ip` names the client
/// (the limiter's key — without it the key extractor answers 500, which
/// is not any refusal these tests assert on).
fn req(
	method: &str,
	uri: &str,
	ip: &str,
	cookie: Option<&str>,
	body: impl Into<Body>,
) -> Request<Body> {
	let mut b = Request::builder()
		.method(method)
		.uri(uri)
		.header("x-real-ip", ip)
		.header("content-type", "application/json");
	if let Some(cookie) = cookie {
		b = b.header("cookie", cookie);
	}
	b.body(body.into()).unwrap()
}

async fn text(res: Response) -> String {
	let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
	String::from_utf8_lossy(&bytes).into_owned()
}

/// Nothing listens here: had a request reached `forward`, the answer
/// would be the upstream's failure, never the door's refusal.
const NOWHERE: &str = "http://127.0.0.1:1";

// ============================================================================
// TAVLA-1: the door
// ============================================================================

#[tokio::test]
async fn the_passthrough_is_members_only() {
	let (app, _) = app(NOWHERE);
	for (method, uri) in [
		("POST", "/v1/completions"),
		("POST", "/tavla/v1/embeddings"),
		("GET", "/v1/models"),
	] {
		let res = app
			.clone()
			.oneshot(req(method, uri, "10.1.1.1", None, r#"{"prompt":"hi"}"#))
			.await
			.unwrap();
		assert_eq!(
			res.status(),
			StatusCode::FORBIDDEN,
			"{method} {uri} reached the upstream logged out"
		);
	}
	// A member passes the door; what they meet past it is the upstream.
	let res = app
		.oneshot(req(
			"POST",
			"/v1/completions",
			"10.1.1.1",
			Some(&cookie("door_tester")),
			r#"{"prompt":"hi"}"#,
		))
		.await
		.unwrap();
	assert_ne!(res.status(), StatusCode::FORBIDDEN);
	assert_ne!(res.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn a_body_past_the_cap_is_refused_not_buffered() {
	let (app, _) = app(NOWHERE);
	let big = vec![b'{'; serve::BODY_MAX + 1];
	let res = app
		.clone()
		.oneshot(req(
			"POST",
			"/v1/completions",
			"10.1.1.2",
			Some(&cookie("cap_tester")),
			big,
		))
		.await
		.unwrap();
	assert_eq!(res.status(), StatusCode::PAYLOAD_TOO_LARGE);
	assert!(text(res).await.contains("too big"));

	// Logged out, the cap is never even reached: the refusal comes first,
	// so a stranger's body isn't buffered at all.
	let big = vec![b'{'; serve::BODY_MAX + 1];
	let res = app
		.oneshot(req("POST", "/v1/completions", "10.1.1.2", None, big))
		.await
		.unwrap();
	assert_eq!(res.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn one_address_cannot_flood_the_door() {
	let (app, _) = app(NOWHERE);
	let (_, burst) = common::utils::rate_limit(2, 5);
	for i in 0..burst {
		let res = app
			.clone()
			.oneshot(req("POST", "/v1/completions", "10.1.1.3", None, "{}"))
			.await
			.unwrap();
		assert_ne!(
			res.status(),
			StatusCode::TOO_MANY_REQUESTS,
			"request {i} is within the burst"
		);
	}
	let res = app
		.clone()
		.oneshot(req("POST", "/v1/completions", "10.1.1.3", None, "{}"))
		.await
		.unwrap();
	assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);
	// Another address is another bucket.
	let res = app
		.oneshot(req("POST", "/v1/completions", "10.1.1.4", None, "{}"))
		.await
		.unwrap();
	assert_ne!(res.status(), StatusCode::TOO_MANY_REQUESTS);
}
