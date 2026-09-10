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
	collections::VecDeque,
	fs,
	net::{IpAddr, Ipv4Addr},
	path::Path,
	sync::{Arc, Mutex, Once},
	time::Duration,
};

use auth::UserClaims;
use axum::{
	Extension, Json, Router,
	body::{Body, to_bytes},
	extract::{Path as AxumPath, State},
	http::{HeaderMap, Request, StatusCode},
	response::Response,
	routing::post,
};
use bytes::Bytes;
use common::{client_ip::ClientIp, socket::SocketMessage};
use pasetors::{
	claims::Claims,
	keys::{AsymmetricKeyPair, Generate},
	public,
	version4::V4,
};
use serde_json::{Value, json};
use tokio::sync::{broadcast, mpsc, watch};
use tower::ServiceExt;

use crate::{
	config::{AppConfig, build_http_client},
	conversation, ends, proxy,
	serve::{self, AppState},
	socket,
	sync_contract::{Bodies, DONE, next_body, pings, serve_router, text_delta},
	turns::Turns,
	types::{ChatRequest, Message},
};

const USER: &str = "lifecycle_tester";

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

/// A config over `upstream` with deadlines a test can wait out: a hang
/// is a fraction of a second here, five minutes on a box.
fn quick(upstream: &str) -> AppConfig {
	AppConfig {
		upstream_url: upstream.to_string(),
		max_iterations: 4,
		upstream_connect: Duration::from_secs(1),
		upstream_idle: Duration::from_millis(500),
		..Default::default()
	}
}

fn state(config: AppConfig) -> AppState {
	AppState {
		client: build_http_client(&config),
		config: Arc::new(config),
		turns: Turns::new(),
		resource_tx: broadcast::channel(64).0,
		// The sender is kept by the caller in production; here nothing
		// shuts anything down, and no test drives the socket loop.
		shutdown_rx: watch::channel(()).1,
	}
}

/// The real router over a state whose upstream is `upstream`.
fn app(upstream: &str) -> (Router, AppState) {
	keys();
	let state = state(quick(upstream));
	(serve::router(state.clone()), state)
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

// ============================================================================
// The turn rig: a scripted upstream, sends through the real handler
// ============================================================================

/// The app over a scripted upstream: each POST answers with the next
/// body, streamed as the test feeds its channel (sync_contract's rig).
async fn scripted(bodies: Bodies) -> AppState {
	let _keep_sender_alive = pings();
	let upstream = serve_router(
		Router::new()
			.route("/v1/chat/completions", post(next_body))
			.with_state(bodies),
	)
	.await;
	state(quick(&upstream))
}

/// An upstream that accepts and never answers: every connection is held
/// open, nothing read, nothing written — a hung GPU box.
async fn black_hole() -> String {
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addr = listener.local_addr().unwrap();
	tokio::spawn(async move {
		let mut held = Vec::new();
		loop {
			let (socket, _) = listener.accept().await.unwrap();
			held.push(socket);
		}
	});
	format!("http://{addr}")
}

fn bodies(rxs: impl IntoIterator<Item = mpsc::UnboundedReceiver<Bytes>>) -> Bodies {
	Arc::new(Mutex::new(VecDeque::from_iter(rxs)))
}

fn claims() -> UserClaims {
	UserClaims {
		user: USER.to_string(),
		..Default::default()
	}
}

/// A send through `proxy::chat_endpoint`, the way every door reaches it.
/// `detach` is the web UI's shape; a plain client sets neither, or
/// `stream: false` for one whole answer.
fn send(
	app: &AppState,
	id: &str,
	text: &str,
	detach: bool,
	stream: bool,
) -> impl Future<Output = Response> {
	let request = ChatRequest {
		messages: vec![Message::user(text)],
		tools: None,
		conversation: Some(id.to_string()),
		anchor: None,
		detach,
		extra: json!({ "stream": stream }).as_object().cloned().unwrap(),
	};
	proxy::chat_endpoint(
		State(app.clone()),
		Extension(claims()),
		ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST)),
		HeaderMap::new(),
		Json(request),
	)
}

/// The transcript view, as `/tavla/stream` answers it.
fn fetch(turns: &Arc<Turns>, id: &str) -> Value {
	let m = socket::dispatch(
		SocketMessage {
			resource: format!("conversations/{id}"),
			..Default::default()
		},
		turns,
		USER,
	)
	.expect("the transcript view answers")
	.expect("with a value");
	serde_json::from_str(m.value.as_deref().unwrap()).unwrap()
}

/// Poll until the conversation is free, or say what it was doing.
async fn settled(app: &AppState, id: &str) {
	for _ in 0..600 {
		if !app.turns.is_running(USER, id) {
			return;
		}
		tokio::time::sleep(Duration::from_millis(5)).await;
	}
	panic!(
		"the turn never ended; the view says:\n{}",
		fetch(&app.turns, id)
	);
}

/// Poll the view until `pred` holds. (The turn leaves the registry a hair
/// before its finishing save lands; a fetch in that gap is complete and
/// well-formed, but not yet the answer — so a test waits for the save.)
async fn view_when(app: &AppState, id: &str, pred: impl Fn(&Value) -> bool) -> Value {
	for _ in 0..600 {
		let v = fetch(&app.turns, id);
		if pred(&v) {
			return v;
		}
		tokio::time::sleep(Duration::from_millis(5)).await;
	}
	panic!("never showed; last view:\n{}", fetch(&app.turns, id));
}

/// The turn is over and its answer saved: `pending` null, two messages.
fn answered(v: &Value) -> bool {
	v["pending"].is_null() && v["messages"].as_array().is_some_and(|m| m.len() == 2)
}

/// One whole non-streaming answer, in the OpenAI shape.
fn whole_answer(text: &str) -> Bytes {
	Bytes::from(
		json!({
			"id": "x", "object": "chat.completion", "created": 0, "model": "m",
			"choices": [{ "index": 0, "finish_reason": "stop",
				"message": { "role": "assistant", "content": text } }],
		})
		.to_string(),
	)
}

fn fresh_id(n: u32) -> String {
	let id = conversation::u32_to_proquint(n);
	conversation::delete_conversation(USER, &id).ok();
	id
}

// ============================================================================
// TAVLA-2: a leaked turn never locks its conversation
// ============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_hangs_up_mid_answer_still_gets_it_saved() {
	let id = fresh_id(0x11FE_0001);
	let (tx, rx) = mpsc::unbounded_channel::<Bytes>();
	let (tx2, rx2) = mpsc::unbounded_channel::<Bytes>();
	let app = scripted(bodies([rx, rx2])).await;

	// A plain client asks for one whole answer — the POST stays open until
	// the model is done — and hangs up before it is.
	let post = send(&app, &id, "one whole answer, please", false, false);
	assert!(
		tokio::time::timeout(Duration::from_millis(100), post)
			.await
			.is_err(),
		"the model hasn't answered, so the POST is still open"
	);
	assert!(
		app.turns.is_running(USER, &id),
		"the turn is the box's, not the connection's"
	);

	// The model finishes; the answer lands although nobody is reading.
	tx.send(whole_answer("forty-two")).unwrap();
	drop(tx);
	let v = view_when(&app, &id, answered).await;
	assert_eq!(v["messages"][1]["content"], "forty-two");

	// And the conversation takes the next question.
	tx2.send(text_delta("ok")).unwrap();
	tx2.send(Bytes::from_static(DONE)).unwrap();
	drop(tx2);
	let res = send(&app, &id, "and now?", true, true).await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);
	settled(&app, &id).await;
}

#[tokio::test]
async fn a_turn_silent_past_the_ttl_is_reaped() {
	let turns = Turns::new();
	let stale = turns.start(USER, "babab", None, "bafab".into()).unwrap();
	let fresh = turns.start(USER, "dabab", None, "bafab".into()).unwrap();
	tokio::time::sleep(Duration::from_millis(30)).await;
	fresh.note("still here");

	let reaped = turns.reap(Duration::from_millis(10));
	assert_eq!(reaped.len(), 1, "silence is what gets reaped, not age");
	assert!(Arc::ptr_eq(&reaped[0], &stale));
	assert!(!turns.is_running(USER, "babab"));
	assert!(turns.is_running(USER, "dabab"));
	// The reaped turn is told, and anyone following it is let go.
	assert!(stale.is_cancelled());
	assert!(stale.is_done());
	// Its loop, if it is still out there, holds no pen: finishing it
	// touches nothing.
	assert!(!turns.finish(&stale));
	// And the conversation takes a new turn.
	assert!(turns.start(USER, "babab", None, "bafab".into()).is_ok());
}

#[tokio::test(start_paused = true)]
async fn stop_frees_a_turn_that_wont_finish() {
	let app = state(AppConfig::default());
	// A turn with nothing behind it: whatever drove it is gone.
	let id = "babab_dabab";
	let turn = app.turns.start(USER, id, None, "bafab".into()).unwrap();

	let res = ends::stop_turn(
		State(app.clone()),
		Extension(claims()),
		AxumPath(id.to_string()),
	)
	.await;
	assert_eq!(res.status(), StatusCode::OK);
	assert!(turn.is_cancelled());
	assert!(
		!app.turns.is_running(USER, id),
		"Stop frees the conversation even when nothing answers the signal"
	);
	assert!(turn.is_done());
}

// ============================================================================
// TAVLA-3: an upstream that hangs ends the turn, with a sentence
// ============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn an_upstream_that_never_answers_ends_the_turn_with_a_sentence() {
	let _keep_sender_alive = pings();
	let id = fresh_id(0x11FE_0003);
	let app = state(quick(&black_hole().await));

	let res = send(&app, &id, "anyone there?", true, true).await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);
	// Within the idle deadline — not for as long as the kernel keeps a
	// half-open connection.
	let v = view_when(&app, &id, answered).await;
	let said = v["messages"][1]["content"].as_str().unwrap();
	assert!(
		said.contains("went quiet"),
		"the device sees a sentence: {said:?}"
	);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_upstream_that_goes_silent_mid_answer_keeps_the_partial() {
	let id = fresh_id(0x11FE_0004);
	let (tx, rx) = mpsc::unbounded_channel::<Bytes>();
	let app = scripted(bodies([rx])).await;

	let res = send(&app, &id, "the answer?", true, true).await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);
	tx.send(text_delta("42 is")).unwrap();
	// …and then nothing, with the connection held open: the wire is
	// alive, the model is not.
	let v = view_when(&app, &id, answered).await;
	let said = v["messages"][1]["content"].as_str().unwrap();
	assert!(said.starts_with("42 is"), "what was said is kept: {said:?}");
	assert!(said.contains("went quiet"), "{said:?}");
	drop(tx);
}
