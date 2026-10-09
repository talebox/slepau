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
	net::{IpAddr, Ipv4Addr},
	sync::{Arc, Mutex},
	time::Duration,
};

use auth::UserClaims;
use axum::{
	Extension, Json, Router,
	body::{Body, Bytes, to_bytes},
	extract::{Path as AxumPath, State},
	http::{HeaderMap, Request, StatusCode, Uri, header},
	response::{IntoResponse, Response},
	routing::{get, post},
};
use common::{client_ip::ClientIp, socket::SocketMessage, utils::MutexRecover};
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

/// The other member of a test's room. A valid username (`auth::User::new`),
/// and nobody a real box has.
const ROOMMATE: &str = "roommate";

// ============================================================================
// The rig: the real router, a session minted by the box key
// ============================================================================

/// The cookie a signed-in `user` carries — a box-signed session over the
/// record [`crate::test_env`] installs, minted the way login mints.
fn cookie(user: &str) -> String { format!("auth={}", crate::test_env::token(user)) }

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
	// This process's own home, emptied: the doors these tests drive save
	// transcripts under `crate::config::data_dir` — the home plus `tavla/` —
	// and record a dial under `<home>/knobs.state.json`.
	common::test_env::own_home();
	AppState {
		client: build_http_client(&config),
		config: Arc::new(config),
		turns: Turns::new(),
		resource_tx: broadcast::channel(64).0,
		// The sender is kept by the caller in production; here nothing
		// shuts anything down, and no test drives the socket loop.
		shutdown_rx: watch::channel(()).1,
		// No node key in a test process: saves stay file-only here.
		writer: None,
		recent: crate::once::Once::new(),
	}
}

/// The same, with a log behind it — a writer over a scratch spine, so the
/// turns, messages and watermarks a test drives land as facts and the fold is
/// there to ask (`docs/tavla.md` §4). The guard comes back so the scratch
/// folder lives as long as the test does.
fn logged(config: AppConfig, name: &str) -> (AppState, common::test_env::TmpDir) {
	let dir = common::test_env::TmpDir::new("tavla_lifecycle", name);
	let spine = Arc::new(std::sync::RwLock::new(Arc::new(
		crate::conversation::spine::boot_at(&dir.join("tavla.spine.redb")),
	)));
	let state = AppState {
		writer: Some(crate::conversation::spine::Writer::new(spine, "box".into())),
		..state(config)
	};
	(state, dir)
}

/// The real router over a state whose upstream is `upstream`.
fn app(upstream: &str) -> (Router, AppState) {
	crate::test_env::init();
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
			Some(&cookie("dora")),
			r#"{"prompt":"hi"}"#,
		))
		.await
		.unwrap();
	assert_ne!(res.status(), StatusCode::FORBIDDEN);
	assert_ne!(res.status(), StatusCode::TOO_MANY_REQUESTS);
}

/// Charts are a transcript's own pictures, so they keep the door the rest of
/// tavla keeps: a stranger gets the refusal, never the drawing. (Which member
/// a chart belongs to is the room's question — the generalization's membership
/// check — so this pins the door, not an owner.)
#[tokio::test]
async fn charts_are_members_only() {
	let (app, _) = app(NOWHERE);
	for uri in ["/charts/babab_dabab.svg", "/tavla/charts/babab_dabab.svg"] {
		let res = app
			.clone()
			.oneshot(req("GET", uri, "10.1.1.5", None, ""))
			.await
			.unwrap();
		assert_eq!(
			res.status(),
			StatusCode::FORBIDDEN,
			"{uri} reached a chart logged out"
		);
	}
	// A member passes the door; whether the file exists is the next question.
	let res = app
		.oneshot(req(
			"GET",
			"/charts/babab_dabab.svg",
			"10.1.1.5",
			Some(&cookie("dora")),
			"",
		))
		.await
		.unwrap();
	assert_eq!(res.status(), StatusCode::NOT_FOUND);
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
			Some(&cookie("cara")),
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

fn claims() -> UserClaims { claims_of(USER) }

/// The claims a member's device carries — the same shape a verified token
/// gives (`Asker::of` reads exactly these fields).
fn claims_of(user: &str) -> UserClaims {
	UserClaims {
		user: user.to_string(),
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
	send_as(app, USER, id, text, detach, stream)
}

/// The same, for whoever is asking — a room has more than one member.
fn send_as(
	app: &AppState,
	user: &str,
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
		client_id: None,
		members: None,
		assistant: None,
		title: None,
		extra: json!({ "stream": stream }).as_object().cloned().unwrap(),
	};
	let claims = claims_of(user);
	proxy::chat_endpoint(
		State(app.clone()),
		Extension(claims),
		ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST)),
		HeaderMap::new(),
		Json(request),
	)
}

/// The same door as [`send`], for a message that names the one it answers
/// (`types::Message::reply_to`): the key rides the person's own message.
fn send_replying(
	app: &AppState,
	id: &str,
	text: &str,
	reply_to: &str,
) -> impl Future<Output = Response> {
	let request = ChatRequest {
		messages: vec![Message {
			reply_to: Some(reply_to.to_string()),
			..Message::user(text)
		}],
		tools: None,
		conversation: Some(id.to_string()),
		anchor: None,
		detach: true,
		client_id: None,
		members: None,
		assistant: None,
		title: None,
		extra: json!({ "stream": true }).as_object().cloned().unwrap(),
	};
	let claims = claims_of(USER);
	proxy::chat_endpoint(
		State(app.clone()),
		Extension(claims),
		ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST)),
		HeaderMap::new(),
		Json(request),
	)
}

/// The cookie a request carries: the user's own token, which tavla forwards
/// when it acts for them (reading media for a prompt, posting a generated
/// image).
fn headers() -> HeaderMap {
	let mut h = HeaderMap::new();
	h.insert(header::COOKIE, "auth=test_token".parse().unwrap());
	h
}

/// The transcript view, as `/tavla/stream` answers it. No log: the transcript
/// itself is the file's (`docs/tavla.md` §3), and the doors this file drives
/// have their own writer where one matters.
fn fetch(turns: &Arc<Turns>, id: &str) -> Value {
	let m = socket::dispatch(
		SocketMessage {
			resource: format!("conversations/{id}"),
			..Default::default()
		},
		turns,
		USER,
		None,
	)
	.expect("the transcript view answers")
	.expect("with a value");
	serde_json::from_str(m.value.as_deref().unwrap()).unwrap()
}

/// The sidebar view, as `/tavla/stream` answers it, over `app`'s own log when
/// it has one — the room and the member's watermark live there (§3, §5).
fn sidebar(app: &AppState, user: &str) -> Value {
	let m = socket::dispatch(
		SocketMessage {
			resource: "conversations".into(),
			..Default::default()
		},
		&app.turns,
		user,
		app.writer.as_ref(),
	)
	.expect("the sidebar view answers")
	.expect("with a value");
	serde_json::from_str(m.value.as_deref().unwrap()).unwrap()
}

/// This member's row in the sidebar, wherever it is.
fn row(v: &Value, id: &str) -> Value {
	v.as_array()
		.expect("rows")
		.iter()
		.find(|r| r["id"] == serde_json::json!(id))
		.unwrap_or_else(|| panic!("no row for {id}: {v}"))
		.clone()
}

/// Poll a member's sidebar until the room's newest word is `answer` — the
/// turn is over **and the save that ended it has landed**, which is the
/// state the cells below read.
///
/// The turn rides `pending` (and the row's `running`) until that save is
/// durable, so its end and the answer arrive together; a cell still polls to
/// the state it is about to assert, because a fetch can always be behind a
/// save it has not heard about. The finishing window is held open by
/// `sync_contract.rs`'s
/// `a_drop_under_a_finishing_turn_is_refused_until_the_save_lands`; the
/// blind suite's `settled(box, cookie, id, answer)` is the same shape.
async fn settled(app: &AppState, user: &str, id: &str, answer: &str) {
	for _ in 0..600 {
		let r = row(&sidebar(app, user), id);
		if r["last"]["preview"]
			.as_str()
			.is_some_and(|word| word.contains(answer))
		{
			return;
		}
		tokio::time::sleep(Duration::from_millis(5)).await;
	}
	panic!(
		"the room's newest word never became {answer:?}; the row says:\n{}",
		row(&sidebar(app, user), id)
	);
}

/// Poll the view until `pred` holds. (The turn leaves the record — and
/// stops riding `pending` — only once its finishing save is durable, so the
/// answer and the turn's end arrive together; a test still waits for the
/// state it is about to assert.)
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
	conversation::delete_conversation(None, USER, &id).ok();
	id
}

// ============================================================================
// The prompt rule: the box's thinking goes upstream, a client's does not
// ============================================================================

/// An upstream that hands every request body back to the test — how a test
/// asks what the model was actually told — and answers from a script: the
/// next SSE body, or a plain "noted" when the script runs out.
#[derive(Clone)]
struct Recorder {
	seen: mpsc::UnboundedSender<Value>,
	scripts: Arc<Mutex<VecDeque<Bytes>>>,
}

async fn recorded(State(rec): State<Recorder>, body: Bytes) -> Response {
	let _ = rec
		.seen
		.send(serde_json::from_slice(&body).unwrap_or_default());
	let sse = rec
		.scripts
		.mlock()
		.pop_front()
		.unwrap_or_else(|| Bytes::from(DONE));
	([(header::CONTENT_TYPE, "text/event-stream")], sse).into_response()
}

/// A recording upstream, plus the channel its requests arrive on.
async fn recording(scripts: Vec<Bytes>) -> (String, mpsc::UnboundedReceiver<Value>) {
	let (seen, rx) = mpsc::unbounded_channel();
	let upstream = serve_router(
		Router::new()
			.route("/v1/chat/completions", post(recorded))
			.with_state(Recorder {
				seen,
				scripts: Arc::new(Mutex::new(VecDeque::from(scripts))),
			}),
	)
	.await;
	(upstream, rx)
}

/// An SSE body of whole frames, as one write.
fn scripted_frames(frames: &[Value]) -> Bytes {
	let mut out = String::new();
	for frame in frames {
		out.push_str(&format!("data: {frame}\n"));
	}
	out.push('\n');
	out.push_str("data: [DONE]\n\n");
	Bytes::from(out)
}

/// A client's `reasoning_content` is not the box's to keep — and, since the
/// prompt is rebuilt from what the box kept, not the model's to read either,
/// even when it sits where the client put it: before the last question.
#[tokio::test(flavor = "multi_thread")]
async fn thinking_a_client_sends_never_reaches_the_model() {
	let _keep_sender_alive = pings();
	let id = fresh_id(0x11FE_0005);
	let (upstream, mut seen) = recording(vec![]).await;
	let app = state(quick(&upstream));

	// A plain client replaying our own frames back: thinking on an assistant
	// message, ahead of the new question.
	let request = ChatRequest {
		messages: vec![
			Message::user("what's the weather?"),
			Message::assistant(Some("It's sunny.".into()))
				.with_reasoning(Some("the client's own words".into())),
			Message::user("and tomorrow?"),
		],
		tools: None,
		conversation: Some(id.clone()),
		anchor: None,
		detach: true,
		client_id: None,
		members: None,
		assistant: None,
		title: None,
		extra: serde_json::Map::new(),
	};
	let res = proxy::chat_endpoint(
		State(app.clone()),
		Extension(claims()),
		ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST)),
		HeaderMap::new(),
		Json(request),
	)
	.await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);

	let body = seen.recv().await.expect("the upstream was dialled");
	let messages = body["messages"].as_array().unwrap();
	assert!(
		messages[0]["content"]
			.as_str()
			.unwrap()
			.contains("assistant"),
		"the box's own system prompt leads:\n{body}"
	);
	// The messages as they were said, and nothing else: an exact `json!`
	// comparison leaves no room for a `reasoning_content` key to ride along.
	// The speaker is prefixed onto what a person said (`docs/tavla.md` §0),
	// and only onto that: the box's own turns carry no name.
	assert_eq!(
		messages[1],
		json!({ "role": "user", "content": format!("{USER}: what's the weather?") })
	);
	assert_eq!(
		messages[2],
		json!({ "role": "assistant", "content": "It's sunny." }),
		"the client's thinking is not on its way back, and the box needs no name:\n{body}"
	);
	assert_eq!(
		messages[3],
		json!({ "role": "user", "content": format!("{USER}: and tomorrow?") })
	);
	assert!(
		messages
			.iter()
			.all(|m| m.get("reasoning_content").is_none()),
		"nothing the client wrote as the box's thinking is in the prompt:\n{body}"
	);

	// …and nothing of it is on disk either: the transcript keeps the box's
	// thinking, and the box never thought this. (The state to wait for is the
	// settled one: the replay's three frames, then the box's own "didn't
	// answer" note for the model that said nothing — silence must not look
	// like a turn that never happened — and `pending: null`, which now comes
	// with the save landed and only then.)
	let v = view_when(&app, &id, |v| {
		v["pending"].is_null() && v["messages"].as_array().is_some_and(|m| m.len() == 4)
	})
	.await;
	assert_eq!(v["messages"].as_array().unwrap().len(), 4, "{v}");
	let tree = conversation::load_conversation(USER, &id).unwrap();
	assert!(
		tree
			.nodes
			.iter()
			.all(|n| n.message.reasoning_content.is_none()),
		"a client's thinking is not the box's to keep"
	);
}

/// The in-flight half of the rule: the thinking *this* turn's model emitted
/// before a tool call comes back to it — the loop has to stay a continuation of
/// what the engine already holds, so a step's own thinking rides with it the
/// moment the next request goes out (`execute_tool_batch`). The history half is
/// the box's whole prompt now (`inject_params`), and the client half is dropped
/// at the door; this cell holds the middle one.
#[tokio::test(flavor = "multi_thread")]
async fn a_turns_own_thinking_goes_back_upstream() {
	let _keep_sender_alive = pings();
	let id = fresh_id(0x11FE_0006);
	let script = scripted_frames(&[
		json!({ "choices": [{ "delta": { "reasoning_content": "I should tell the librarian" } }] }),
		json!({ "choices": [{ "delta": { "tool_calls": [{
			"index": 0, "id": "call_1",
			"function": { "name": "tell_librarian", "arguments": "{\"b3s\":[],\"text\":\"the lake one is from 2019\"}" },
		}] } }] }),
	]);
	let (upstream, mut seen) = recording(vec![script]).await;
	let app = state(quick(&upstream));

	let res = send(
		&app,
		&id,
		"tell the librarian about the lake photo",
		true,
		true,
	)
	.await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);

	// The first request is the question itself: nothing was thought yet.
	let first = seen.recv().await.expect("the first request");
	assert!(
		first["messages"]
			.as_array()
			.unwrap()
			.iter()
			.all(|m| m.get("reasoning_content").is_none())
	);

	// The tool ran (there is no librarian here, so it answers with its
	// refusal) and the turn asked again — with the step it is continuing.
	let second = tokio::time::timeout(Duration::from_secs(10), seen.recv())
		.await
		.expect("the tool round comes back upstream, promptly")
		.expect("the second request");
	let messages = second["messages"].as_array().unwrap();
	let call = messages
		.iter()
		.find(|m| m.get("tool_calls").is_some())
		.expect("the call it made is in the prompt");
	// The step's own thinking, verbatim — the model's words and nothing else.
	// Nothing the box wrote joins them, so the round-trip is the token-exact
	// continuation the engine holds: this is the byte a narration would
	// invalidate.
	assert_eq!(call["reasoning_content"], "I should tell the librarian");
	assert_eq!(
		messages
			.iter()
			.filter(|m| m.get("reasoning_content").is_some())
			.count(),
		1,
		"the step being continued — the only thinking this conversation has:\n{second}"
	);
	// The script is out, so the answer is empty: the finishing save adds no
	// word to the view, and this cell asserts only what went upstream.
}

/// **A new turn is the last prompt, the model's own reply, and one message**
/// (the owner's ask, 2026-10-04: *assert that a new turn from a user has
/// exactly what server replied reasoning+final answer AND only the new user's
/// message … so it only has to process the new user message*).
///
/// That is what an upstream's KV cache is worth, and it is a property of the
/// prompt the box builds rather than of the model: what a turn was answered on
/// comes back **byte for byte** — the same system prompt, the same line with its
/// speaker prefix (`inject_params`, `docs/tavla.md` §0), the same
/// `reasoning_content` the server replied with
/// (`history_thinking_always_reaches_the_upstream`) — and appended to it is
/// exactly what the model said, then the new message. One reworded byte in the
/// middle re-reads the whole conversation, so **the third turn is the one that
/// matters**: its prefix is what the second turn sent with the second turn's
/// reply, and the reply has to be identical, thinking and all.
///
/// **A tool round is the sharpest case of it.** A turn that calls a tool dials
/// the upstream twice, and the second dial is the first prompt *plus* the step
/// the model declared — its own `reasoning_content` and its call — and the
/// result it got. Nothing of the box's own may sit in there: not one word of
/// narration in the model's thinking, because the upstream re-reads every byte
/// after it on every turn that follows (`proxy::process_upstream_stream`).
/// The second turn below reaches for the librarian for exactly that reason.
///
/// **The one tail the box may rewrite** is the time note: it rides only when the
/// hour changed, it never enters the tree, and it goes last (`inject_params`) —
/// so a fresh chat's first prompt ends with one and the turns after it do not.
/// The cell drops that note from the comparison and says why, rather than
/// letting its absence read as churn.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_turn_is_the_last_prompt_plus_the_reply_plus_one_message() {
	let _keep_sender_alive = pings();
	let id = fresh_id(0x11FE_0008);
	let reply = |thought: &str, said: &str| {
		scripted_frames(&[
			json!({ "choices": [{ "delta": { "reasoning_content": thought } }] }),
			json!({ "choices": [{ "delta": { "content": said } }] }),
		])
	};
	let ask_librarian = r#"{"b3s":[],"text":"when is the beach one from?"}"#;
	let call = |thought: &str, arguments: &str| {
		scripted_frames(&[
			json!({ "choices": [{ "delta": { "reasoning_content": thought } }] }),
			json!({ "choices": [{ "delta": { "tool_calls": [{
				"index": 0, "id": "call_1",
				"function": { "name": "tell_librarian", "arguments": arguments },
			}] } }] }),
		])
	};
	let (upstream, mut seen) = recording(vec![
		reply("the lake one is from 2019", "It's from 2019."),
		call("the beach one is the librarian's", ask_librarian),
		reply("the librarian says 2021", "That one's 2021."),
		reply("the mountain is oldest", "Mountain: 2014."),
	])
	.await;
	let app = state(quick(&upstream));

	// A prompt of `n` messages that is settled: the turn is over, saved, and
	// nothing is riding `pending` (`writer: None` here, so the transcript view is
	// what says so — `answered` is the two-message case of this).
	let settled_at = |n: usize| {
		move |v: &Value| {
			v["pending"].is_null() && v["messages"].as_array().is_some_and(|m| m.len() == n)
		}
	};
	// One question, and the prompts it dialled the upstream with — a plain turn
	// dials once, a turn that calls a tool dials again with the step and its
	// result appended.
	let mut ask = async |text: &str, dials: usize| {
		let res = send(&app, &id, text, true, true).await;
		assert_eq!(res.status(), StatusCode::ACCEPTED);
		let mut sent = Vec::new();
		for _ in 0..dials {
			sent.push(
				tokio::time::timeout(Duration::from_secs(10), seen.recv())
					.await
					.expect("the turn was dialled upstream, promptly")
					.expect("a body to read"),
			);
		}
		sent
	};

	// A fresh chat's first turn: system prompt, the question, the time note.
	let first = ask("when is the lake photo from?", 1).await.remove(0);
	view_when(&app, &id, settled_at(2)).await;
	let was = first["messages"].as_array().unwrap().clone();
	let note = usize::from(was.last().is_some_and(|m| m["role"] == "system"));
	assert_eq!(
		note, 1,
		"a fresh chat's first prompt ends with the time note"
	);
	let cached = &was[..was.len() - note];
	assert_eq!(
		cached.len(),
		2,
		"system, then the question — nothing else yet"
	);

	// The second turn asks the librarian: it thinks, declares the call, reads
	// the result (there is no librarian on this box, so the tool refuses), and
	// only then says the date. Two dials, and the first is the promise again.
	let asked = "and the beach one? — ask the librarian";
	let question = format!("{USER}: {asked}");
	let second = ask(asked, 2).await;
	view_when(&app, &id, settled_at(4)).await;
	let was2 = second[0]["messages"].as_array().unwrap();
	assert_eq!(
		&was2[..cached.len()],
		cached,
		"the earlier prompt came back byte for byte:\n{}",
		second[0]
	);
	assert_eq!(
		was2.len(),
		cached.len() + 2,
		"the reply and the new message, nothing else:\n{}",
		second[0]
	);
	assert_eq!(
		was2[cached.len()],
		json!({
			"role": "assistant",
			"content": "It's from 2019.",
			"reasoning_content": "the lake one is from 2019",
		}),
		"the server's own thinking and answer, exactly as they came back"
	);
	assert_eq!(
		was2[cached.len() + 1],
		json!({ "role": "user", "content": question }),
		"and the question that was just asked — not the one before it again"
	);

	// **The tool round continues that very prompt** — the step the model
	// declared and the result it was handed, and not a byte besides. The step's
	// thinking is the model's own words: an aside of the box's in here would be
	// re-read by the upstream on every turn after it, which is the whole point
	// of this cell.
	let after_tool = second[1]["messages"].as_array().unwrap();
	assert_eq!(
		&after_tool[..was2.len()],
		was2,
		"the tool round is the first dial's prompt, untouched:\n{}",
		second[1]
	);
	assert_eq!(
		after_tool.len(),
		was2.len() + 2,
		"the declared step and its result, nothing else:\n{}",
		second[1]
	);
	let step = &after_tool[was2.len()];
	assert_eq!(
		step["reasoning_content"], "the beach one is the librarian's",
		"the model's thinking and nothing else — the box narrates the call \
		 through the chips, never inside the thinking it sends back\n{}",
		second[1]
	);
	assert_eq!(step["tool_calls"][0]["function"]["name"], "tell_librarian");
	assert_eq!(
		step["tool_calls"][0]["function"]["arguments"], ask_librarian,
		"the call exactly as the model declared it:\n{}",
		second[1]
	);
	assert_eq!(after_tool[was2.len() + 1]["role"], "tool");

	// **The third turn is the promise**: everything the second turn's last dial
	// sent comes back whole — the call's own step among it, thinking and
	// arguments — and one reply and one question are all that is added. This is
	// the byte a cache would have re-read.
	let third = ask("and the mountain?", 1).await.remove(0);
	let was3 = third["messages"].as_array().unwrap();
	assert_eq!(
		&was3[..after_tool.len()],
		after_tool,
		"the whole prompt the last dial was answered on, untouched:\n{third}"
	);
	assert_eq!(
		was3.len(),
		after_tool.len() + 2,
		"the second reply and the new message, nothing else:\n{third}"
	);
	assert_eq!(
		was3[after_tool.len()],
		json!({
			"role": "assistant",
			"content": "That one's 2021.",
			"reasoning_content": "the librarian says 2021",
		})
	);
	assert_eq!(
		was3[after_tool.len() + 1],
		json!({ "role": "user", "content": format!("{USER}: and the mountain?") }),
		"…and the one sentence that is new"
	);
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
		app.turns.is_running(&id),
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
	settled(&app, USER, &id, "ok").await;
}

/// An attachment reaches the model as content, and the transcript keeps the
/// reference — through the real router, with a kurji that is a socket the
/// test controls.
#[tokio::test(flavor = "multi_thread")]
async fn an_attachment_reaches_the_model_and_the_transcript_keeps_it() {
	const PIC: &str = "hobab_dabab_kizuz_bogab";
	const PIXELS: &[u8] = b"\xFF\xD8\xFFpixels";

	// A stand-in kurji: one picture, served to whoever holds a token — the
	// type on the `HEAD` and the bytes on the rung a model reads.
	async fn picture(uri: Uri, AxumPath(id): AxumPath<String>) -> Response {
		if id != PIC {
			return (StatusCode::NOT_FOUND, "no such record").into_response();
		}
		if uri.query() == Some("type=image/jpeg&max=1000_2&strict=1") {
			return ([(header::CONTENT_TYPE, "image/jpeg")], PIXELS).into_response();
		}
		[(header::CONTENT_TYPE, "image/jpeg")].into_response()
	}

	let _keep_sender_alive = pings();
	let id = fresh_id(0x11FE_0007);
	let kurji = serve_router(Router::new().route("/kurji/{id}", get(picture))).await;
	let (upstream, mut seen) = recording(vec![]).await;
	let app = state(AppConfig {
		// The one box of this test that can see.
		vision: Some(true),
		kurji_url: Some(kurji),
		..quick(&upstream)
	});

	let request = ChatRequest {
		messages: vec![Message::user("what is this?").with_attachments(vec![
			crate::types::Attachment {
				id: PIC.to_string(),
				name: "cat.png".to_string(),
			},
		])],
		tools: None,
		conversation: Some(id.clone()),
		anchor: None,
		detach: true,
		client_id: None,
		members: None,
		assistant: None,
		title: None,
		extra: serde_json::Map::new(),
	};
	let res = proxy::chat_endpoint(
		State(app.clone()),
		Extension(claims()),
		ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST)),
		headers(),
		Json(request),
	)
	.await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);

	// The model is handed the picture itself, after the words — and the words
	// are prefixed with the speaker they came from (`docs/tavla.md` §0).
	let body = seen.recv().await.expect("the upstream was dialled");
	let parts = body["messages"][1]["content"]
		.as_array()
		.unwrap_or_else(|| panic!("a parts array for a message with a picture: {body}"));
	assert_eq!(parts[0]["type"], "text");
	assert_eq!(parts[0]["text"], format!("{USER}: what is this?"));
	assert_eq!(parts[1]["type"], "image_url");
	assert!(
		parts[1]["image_url"]["url"]
			.as_str()
			.unwrap()
			.starts_with("data:image/jpeg;base64,"),
		"the bytes, inlined: {body}"
	);

	// The device sees a message with its file, and the file on disk says so
	// too — which is what keeps the bytes out of GC's reach. (The ask's save
	// carries the file; the turn's answer here is empty, so the state to wait
	// for is the ask itself.)
	let v = view_when(&app, &id, |v| {
		v["pending"].is_null() && v["messages"][0]["attachments"][0]["name"] == "cat.png"
	})
	.await;
	let attached = &v["messages"][0]["attachments"];
	assert_eq!(attached[0]["name"], "cat.png");
	assert_eq!(attached[0]["url"], format!("/kurji/{PIC}"));
	// …and **no kind on the view**: the tree keeps no mime and the view no
	// longer guesses one from the name (`conversation/view.rs`); the client
	// asks the record itself, one `HEAD` (`attachments.rs`'s own door).
	assert_eq!(
		attached[0].get("image"),
		None,
		"a kind here would be a second, worse answer beside the box's: {attached}"
	);

	let text = std::fs::read_to_string(conversation::spine::conversation_path(
		&crate::config::data_dir(),
		USER,
		&id,
	))
	.unwrap();
	assert!(
		text.contains(&format!("[File: cat.png /kurji/{PIC}]")),
		"the clause is what the registry reads:\n{text}"
	);
	assert_eq!(
		crate::claims::refs_in(&text),
		[PIC.to_string()].into(),
		"and the id is well-formed media"
	);
}

#[tokio::test]
async fn a_turn_silent_past_the_ttl_is_reaped() {
	let turns = Turns::new();
	let stale = turns
		.start(USER, "babab", None, "bafab".into(), "box")
		.unwrap();
	let fresh = turns
		.start(USER, "dabab", None, "bafab".into(), "box")
		.unwrap();
	tokio::time::sleep(Duration::from_millis(30)).await;
	fresh.note("still here");

	let reaped = turns.reap(Duration::from_millis(10), None);
	assert_eq!(reaped.len(), 1, "silence is what gets reaped, not age");
	assert!(Arc::ptr_eq(&reaped[0], &stale));
	assert!(!turns.is_running("babab"));
	assert!(turns.is_running("dabab"));
	// The reaped turn is told, and anyone following it is let go.
	assert!(stale.is_cancelled());
	assert!(stale.is_done());
	// Its loop, if it is still out there, holds no pen: finishing it
	// touches nothing.
	assert!(!turns.finish(&stale));
	// And the conversation takes a new turn.
	assert!(
		turns
			.start(USER, "babab", None, "bafab".into(), "box")
			.is_ok()
	);
}

#[tokio::test(start_paused = true)]
async fn stop_frees_a_turn_that_wont_finish() {
	let app = state(AppConfig::default());
	// A conversation this member has — the door checks membership before it
	// looks for a turn (`conversation::open_conversation`) — and a turn in it
	// with nothing behind it: whatever drove it is gone.
	let id = fresh_id(0x5709_0001);
	let mut tree = conversation::ConversationTree::new(id.clone(), Default::default());
	let node = tree.add_node(None, Message::user("still there?"));
	tree.nodes[node].author = USER.to_string();
	conversation::save_conversation(None, USER, &mut tree).unwrap();
	let turn = app
		.turns
		.start(USER, &id, None, "bafab".into(), "box")
		.unwrap();

	let res = ends::stop_turn(
		State(app.clone()),
		Extension(claims()),
		AxumPath(id.clone()),
	)
	.await;
	assert_eq!(res.status(), StatusCode::OK);
	assert!(turn.is_cancelled());
	assert!(
		!app.turns.is_running(&id),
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
		said.contains("Five minutes"),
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
	assert!(said.contains("Five minutes"), "{said:?}");
	drop(tx);
}

// ============================================================================
// The room: two people, one pen, and the box in the middle
// ============================================================================

/// A room landed on this box, with both members' copies and the register in
/// the log (`docs/tavla.md` §1). Answers nothing; the caller keeps its keys.
fn room(app: &AppState, id: &str, text: &str) {
	let mut tree = conversation::ConversationTree::new(id.to_string(), Default::default());
	let first = tree.add_node(None, Message::user(text));
	tree.set_head(Some(first));
	tree.metrics.members = Some(vec![USER.to_string(), ROOMMATE.to_string()]);
	tree.metrics.assistant = Some(true);
	conversation::save_conversation(app.writer.as_ref(), USER, &mut tree).unwrap();
}

/// The words a transcript view shows, in order.
fn said(v: &serde_json::Value) -> Vec<String> {
	v["messages"]
		.as_array()
		.map(|ms| {
			ms.iter()
				.map(|m| {
					m["content"]
						.as_str()
						.map(str::to_string)
						.unwrap_or_else(|| serde_json::to_string(m).unwrap())
				})
				.collect()
		})
		.unwrap_or_default()
}

/// **A room's head is the newest message** (`docs/tavla.md` §4 — step 2's
/// vocabulary cell, asserted where a turn's save meets a mid-turn message).
///
/// The box is answering the tester's question; the roommate says something
/// through the plain door — no 409, no turn, just a save — and when the turn
/// settles its answer hangs **under** that message rather than off its own
/// anchor: every message keeps its place, the head register names the newest
/// word, and the box starts the next turn itself for the mention the first
/// answer does not cover ("a mention is never dropped").
#[tokio::test(flavor = "multi_thread")]
async fn a_rooms_head_is_the_newest_message() {
	let _keep_sender_alive = pings();
	let id = fresh_id(0x21FE_0009);
	let (upstream, mut seen) = recording(vec![
		scripted_frames(&[json!({ "choices": [{ "delta": { "content": "Sunny." } }] })]),
		scripted_frames(&[
			json!({ "choices": [{ "delta": { "content": "The news is good." } }] }),
		]),
	])
	.await;
	let (app, _dir) = logged(quick(&upstream), "room_head");
	room(&app, &id, "good morning");

	// The tester asks: the turn takes the pen and streams.
	let res = send(&app, &id, "what's the weather?", true, true).await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);
	// The door takes the pen before it answers, so the turn is on the record
	// the moment the receipt is.
	assert!(app.turns.is_running(&id), "the turn took the pen");

	// The roommate speaks while the box is answering. The plain door saves it,
	// and touches no model of its own.
	let name = common::knobs::text("assistant.name");
	let mention = format!("@{name} and the news?");
	let res = ends::post_message(
		State(app.clone()),
		Extension(claims_of(ROOMMATE)),
		AxumPath(id.clone()),
		Json(ends::MessageBody {
			text: mention.clone(),
			attachments: Vec::new(),
			client_id: Some("d-1".into()),
			members: None,
			assistant: None,
			title: None,
			reply_to: None,
		}),
	)
	.await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);

	// Both turns settle: the first answer, then the box's own, for the mention
	// the first one does not cover.
	let v = view_when(&app, &id, |v| {
		v["pending"].is_null()
			&& said(v).len() == 4
			&& said(v)[3].contains("The news is good.")
	})
	.await;
	let msgs = v["messages"].as_array().unwrap();
	assert_eq!(msgs[0]["content"], json!("good morning"));
	assert_eq!(msgs[1]["content"], json!("what's the weather?"));
	assert_eq!(
		msgs[2]["content"],
		json!(mention),
		"the mention keeps its place in the room"
	);
	// Two assistant nodes in a row render as one message (the transcript's own
	// rule), and they are in the order they were said: the answer that does
	// not cover the mention first, then the box's own.
	assert_eq!(
		msgs[3]["content"],
		json!("Sunny.The news is good."),
		"the answer lands after the message it never saw"
	);
	assert_eq!(
		v["head"], msgs[3]["node"],
		"the head register names the newest message"
	);

	// The chained turn read the whole head path: the roommate's words are in
	// its prompt, and were not in the first turn's.
	let first = seen.recv().await.expect("the first turn's body");
	let second = seen.recv().await.expect("the box's own turn's body");
	assert!(!first.to_string().contains(&mention), "{first}");
	assert!(second.to_string().contains(&mention), "{second}");

	// And that is all: the second answer covers the mention, so the box does
	// not start a third turn chasing its own words (the chain's guard).
	tokio::time::sleep(Duration::from_millis(50)).await;
	assert!(!app.turns.is_running(&id));
	assert_eq!(said(&fetch(&app.turns, &id)).len(), 4);
}

/// **The OpenAI door carries the room a chat is born with** (`docs/tavla.md`
/// §1/§9 step 4): the seamed fields are read exactly when the door *mints* the
/// conversation — a device that starts a room with an addressed first line
/// names the people in the same body — and ignored entirely on a conversation
/// this box already holds, where membership changes are the `PATCH` door's.
///
/// The room is born with the sender in it whatever the list says, in the
/// canonical order, with the box's place as the body has it, and every
/// member's copy lands on this box. A name that can't be a username is refused
/// before anything is written.
#[tokio::test(flavor = "multi_thread")]
async fn the_openai_door_carries_the_room_a_new_chat_is_born_with() {
	let _keep_sender_alive = pings();
	let (anna, bob, carol) = ("anna", "bob", "carol");
	let id = fresh_id(0x21FE_000D);
	// **The markdown outlives the run** (`config::data_dir()` is the process's,
	// not the log's): `fresh_id` clears the test user's copy of the id, and this
	// cell's people are anna, bob and carol — a room still on disk under any of
	// them would make the first send a plain save into a chat the box already
	// holds, and no mint, no room and no name would be read at all.
	for who in [anna, bob, carol] {
		conversation::delete_conversation(None, who, &id).ok();
	}
	let (upstream, _seen) = recording(vec![scripted_frames(&[json!({
		"choices": [{ "delta": { "content": "Morning, both." } }]
	})])])
	.await;
	let (app, _dir) = logged(quick(&upstream), "door_room");

	let ask = |members: Option<Vec<String>>,
	           assistant: Option<bool>,
	           title: Option<String>,
	           user: &str| {
		let request = ChatRequest {
			messages: vec![Message::user("@lyra, morning")],
			tools: None,
			conversation: Some(id.clone()),
			anchor: None,
			detach: true,
			client_id: None,
			members,
			assistant,
			title,
			extra: serde_json::Map::new(),
		};
		let app = app.clone();
		let user = user.to_string();
		async move {
			proxy::chat_endpoint(
				State(app),
				Extension(claims_of(&user)),
				ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST)),
				HeaderMap::new(),
				Json(request),
			)
			.await
		}
	};

	// The device picked bob and carol and named itself too: the room is the
	// three of them, once each, in the canonical order. (An actual household's
	// names — `REGEX_USERNAME` is the door's, and these must pass it to have
	// files.) The picker's own field named the room on the same send, and the
	// door cleans it (`ends::born_title` → `view::clean_title`), so the sidebar
	// reads a name — **a group's alone**: a pair is named by the person and
	// reads its stored title never (`view::row_title`).
	let res = ask(
		Some(vec![bob.into(), anna.into(), carol.into(), bob.into()]),
		Some(true),
		Some("  the lake   plan ".into()),
		anna,
	)
	.await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);
	settled(&app, anna, &id, "Morning, both.").await;
	for who in [anna, bob, carol] {
		let mine = row(&sidebar(&app, who), &id);
		assert_eq!(
			mine["members"],
			json!([anna, bob, carol]),
			"{who} reads the room the first send carried him into"
		);
		assert_eq!(
			mine["title"],
			json!("the lake plan"),
			"{who} reads the name the picker gave the room, cleaned"
		);
		assert_eq!(
			mine["last"]["preview"],
			json!("Morning, both."),
			"the answer to the mention is the room's newest word"
		);
	}

	// A conversation this box already holds ignores all three fields: the room
	// is not something a send can change (`docs/tavla.md` §1) and neither is the
	// name (§2's `PATCH` is).
	let res = ask(
		Some(vec![anna.into()]),
		Some(false),
		Some("not the name".into()),
		bob,
	)
	.await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);
	let mine = row(&sidebar(&app, anna), &id);
	assert_eq!(
		mine["members"],
		json!([anna, bob, carol]),
		"a send cannot shrink a room"
	);
	assert_eq!(
		mine["title"],
		json!("the lake plan"),
		"a send cannot rename one"
	);

	// A name that can't be a username is refused with a sentence, and the chat
	// nobody minted stays unminted.
	let bad = fresh_id(0x21FE_000E);
	let request = ChatRequest {
		messages: vec![Message::user("@lyra, morning")],
		tools: None,
		conversation: Some(bad.clone()),
		anchor: None,
		detach: true,
		client_id: None,
		members: Some(vec!["not a name".into()]),
		assistant: None,
		title: None,
		extra: serde_json::Map::new(),
	};
	let res = proxy::chat_endpoint(
		State(app.clone()),
		Extension(claims_of(anna)),
		ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST)),
		HeaderMap::new(),
		Json(request),
	)
	.await;
	assert_eq!(res.status(), StatusCode::BAD_REQUEST);
	assert_eq!(
		text(res).await,
		"Those aren't usernames I can put in a room."
	);
	assert!(
		!conversation::list_conversations(anna)
			.iter()
			.any(|tree| tree.id == bad),
		"a refusal writes nothing"
	);
}

/// **The sidebar's three new fields** (`docs/tavla.md` §3), end to end: the
/// room's people, the member's own dot, and the newest message — through the
/// plain door and the fold, with the watermark the `/seen` door writes
/// (§5).
#[tokio::test(flavor = "multi_thread")]
async fn the_sidebar_row_carries_the_room_the_dot_and_the_last_word() {
	let _keep_sender_alive = pings();
	let (app, _dir) = logged(AppConfig::default(), "sidebar_row");
	let id = fresh_id(0x21FE_000C);
	room(&app, &id, "good morning");

	// Her own first word: nobody has marked anything, and her own line is not
	// news to her (`docs/tavla.md` §5).
	let mine = row(&sidebar(&app, USER), &id);
	assert_eq!(
		mine["members"],
		json!([USER, ROOMMATE]),
		"the room's people, in the canonical order"
	);
	assert_eq!(mine["unread"], json!(false), "her own words never unread");
	assert_eq!(mine["last"]["author"], json!(USER));
	assert_eq!(mine["last"]["name"], json!(USER));
	assert_eq!(mine["last"]["preview"], json!("good morning"));
	assert!(mine["last"]["at"].is_u64(), "a row dates its last word");

	// The roommate speaks through the plain door: the row turns unread for
	// her, shows who said the last thing, and stays quiet for the one who
	// said it.
	let res = ends::post_message(
		State(app.clone()),
		Extension(claims_of(ROOMMATE)),
		AxumPath(id.clone()),
		Json(ends::MessageBody {
			text: "the news is good".into(),
			attachments: Vec::new(),
			client_id: None,
			members: None,
			assistant: None,
			title: None,
			reply_to: None,
		}),
	)
	.await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);

	let theirs = row(&sidebar(&app, USER), &id);
	assert_eq!(theirs["unread"], json!(true), "somebody else spoke");
	assert_eq!(theirs["last"]["author"], json!(ROOMMATE));
	assert_eq!(theirs["last"]["name"], json!(ROOMMATE));
	assert_eq!(theirs["last"]["preview"], json!("the news is good"));

	// The same head in every copy: the bytes are one file, written once per
	// member (`docs/tavla.md` §1), so a mark made off one is a mark on all.
	let head = fetch(&app.turns, &id)["head"]
		.as_str()
		.expect("a head")
		.to_string();
	let mark = |who: &str, node: &str| {
		let state = app.clone();
		let id = id.clone();
		let who = claims_of(who);
		let node = node.to_string();
		async move {
			ends::post_seen(
				State(state),
				Extension(who),
				AxumPath(id),
				Json(ends::SeenBody { node }),
			)
			.await
			.status()
		}
	};

	// The roommate read up to her own line; her own words, wherever they were
	// typed, are never news to her — but they are news to the room (§5).
	assert_eq!(mark(ROOMMATE, &head).await, StatusCode::OK);
	assert_eq!(row(&sidebar(&app, ROOMMATE), &id)["unread"], json!(false));
	let res = ends::post_message(
		State(app.clone()),
		Extension(claims_of(ROOMMATE)),
		AxumPath(id.clone()),
		Json(ends::MessageBody {
			text: "and again".into(),
			attachments: Vec::new(),
			client_id: None,
			members: None,
			assistant: None,
			title: None,
			reply_to: None,
		}),
	)
	.await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);
	assert_eq!(
		row(&sidebar(&app, ROOMMATE), &id)["unread"],
		json!(false),
		"her own words are not news to her, wherever they were typed"
	);
	assert_eq!(
		row(&sidebar(&app, USER), &id)["unread"],
		json!(true),
		"and they are to everybody else"
	);

	// And marking read clears the dot: the watermark is the member's own.
	let head = fetch(&app.turns, &id)["head"]
		.as_str()
		.expect("a head")
		.to_string();
	assert_eq!(mark(USER, &head).await, StatusCode::OK);
	assert_eq!(
		row(&sidebar(&app, USER), &id)["unread"],
		json!(false),
		"read clears the dot"
	);
}

/// **The pen is the conversation's** (`docs/tavla.md` §4): while the box is
/// answering, a room's second send is *saved and queued* — never a 409 that
/// loses a message — where a one-to-one keeps the sync contract's 409 and
/// saves nothing (`docs/tavla_sync.md`, Send).
#[tokio::test(flavor = "multi_thread")]
async fn a_rooms_second_send_is_saved_and_queued_where_a_one_to_one_is_409() {
	let _keep_sender_alive = pings();
	// A box that accepts and never answers: the pen stays taken for as long as
	// the test needs it, and every message is answered by nobody.
	let (app, _dir) = logged(quick(&black_hole().await), "second_send");

	// The room.
	let room_id = fresh_id(0x21FE_000A);
	room(&app, &room_id, "first words");
	assert_eq!(
		send(&app, &room_id, "what's the weather?", true, true)
			.await
			.status(),
		StatusCode::ACCEPTED
	);
	assert!(app.turns.is_running(&room_id), "the turn took the pen");

	let res = send_as(
		&app,
		ROOMMATE,
		&room_id,
		"@anybody about the news?",
		true,
		true,
	)
	.await;
	assert_eq!(
		res.status(),
		StatusCode::ACCEPTED,
		"a room's second mention is saved and queued, never refused"
	);
	// The message is saved: the log holds it and the file is the log's view —
	// and a device sees it at once, because the view cuts at the running
	// turn's anchor only for the turn's own answer. A queued mention is in
	// `messages` while the turn still rides `pending`
	// (`conversation::view::path_under_turn`, `docs/tavla.md` §4).
	let file = std::fs::read_to_string(
		crate::config::data_dir()
			.join("conversations")
			.join(ROOMMATE)
			.join(format!("{room_id}.md")),
	)
	.unwrap();
	assert!(file.contains("@anybody about the news?"), "{file}");
	let m = socket::dispatch(
		SocketMessage {
			resource: format!("conversations/{room_id}"),
			..Default::default()
		},
		&app.turns,
		ROOMMATE,
		app.writer.as_ref(),
	)
	.expect("the transcript view answers")
	.expect("with a value");
	let view: Value = serde_json::from_str(m.value.as_deref().unwrap()).unwrap();
	assert!(
		view["messages"]
			.as_array()
			.unwrap()
			.iter()
			.any(|m| m["content"] == json!("@anybody about the news?")),
		"the queued mention is visible while the box answers:\n{view}"
	);
	assert!(
		!view["pending"].is_null(),
		"the turn still rides pending:\n{view}"
	);
	assert!(
		app.turns.is_running(&room_id),
		"one turn, which the room shares"
	);

	// The one-to-one, the same second send: 409, nothing saved.
	let dm_id = fresh_id(0x21FE_000B);
	assert_eq!(
		send(&app, &dm_id, "hello?", true, true).await.status(),
		StatusCode::ACCEPTED
	);
	assert!(app.turns.is_running(&dm_id), "the turn took the pen");
	let res = send(&app, &dm_id, "are you there?", true, true).await;
	assert_eq!(res.status(), StatusCode::CONFLICT);
	let file = std::fs::read_to_string(
		crate::config::data_dir()
			.join("conversations")
			.join(USER)
			.join(format!("{dm_id}.md")),
	)
	.unwrap();
	assert!(
		!file.contains("are you there?"),
		"a refused send saves nothing: {file}"
	);
}

// ============================================================================
// The reply: a reference the file keeps, the view resolves, the prompt reads
// ============================================================================

/// **A reply is a reference, end to end** (`types::Message::reply_to`): the
/// turn keeps the key in the saved file, the transcript view carries the
/// resolved bar, and the prompt the upstream received carries the clause — the
/// quote composed from the tree, on that person's own line.
///
/// Then the target is deleted. The key stays in the file (a fact is not taken
/// back), the same message's bar reads `gone` — a tap that cannot land says so
/// — and the next turn's prompt carries **no clause at all**: the box never
/// hands the model a pointer to nothing. That next turn is a *new* reply to
/// the same dead key, and the door keeps it (the node is still in the tree, on
/// the branch the delete left behind), because a key that dangles *later* is
/// the view's business, not the door's.
#[tokio::test(flavor = "multi_thread")]
async fn a_reply_is_a_reference_the_file_keeps_the_view_resolves_and_the_prompt_reads() {
	let _keep_sender_alive = pings();
	let id = fresh_id(0x21FE_000F);
	let (upstream, mut seen) = recording(vec![
		scripted_frames(&[json!({ "choices": [{ "delta": {
			"content": "the lake one is from 2019"
		} }] })]),
		scripted_frames(&[json!({ "choices": [{ "delta": {
			"content": "Noted."
		} }] })]),
		scripted_frames(&[json!({ "choices": [{ "delta": {
			"content": "Sure."
		} }] })]),
	])
	.await;
	let app = state(quick(&upstream));

	// The ask, and the answer a reply will point at.
	let res = send(&app, &id, "which lake photo?", true, true).await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);
	let v = view_when(&app, &id, answered).await;
	let target = v["messages"][1]["node"]
		.as_str()
		.expect("the answer's key")
		.to_string();
	assert_eq!(
		v["messages"][1]["content"],
		json!("the lake one is from 2019")
	);

	// Her reply: the request carries the key, and the file keeps it — the key
	// and not one word of the message it answers.
	let res = send_replying(&app, &id, "yes, the boat one", &target).await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);
	let v = view_when(&app, &id, |v| {
		v["pending"].is_null() && v["messages"].as_array().is_some_and(|m| m.len() == 4)
	})
	.await;
	let file = std::fs::read_to_string(
		crate::config::data_dir()
			.join("conversations")
			.join(USER)
			.join(format!("{id}.md")),
	)
	.unwrap();
	assert!(
		file.contains(&format!("[Reply: {target}] yes, the boat one")),
		"the file keeps the key, on the line's own leading clause:\n{file}"
	);

	// The drawing resolves it: the bar names the speaker the transcript names
	// and previews the target's own line — never the whole of it.
	let bar = &v["messages"][2]["reply"];
	assert_eq!(bar["node"], json!(target));
	assert_eq!(bar["gone"], json!(false));
	assert_eq!(bar["author"], json!(conversation::view::assistant_name()));
	assert_eq!(bar["preview"], json!("the lake one is from 2019"));

	// The model reads a pointer on her line, composed from the tree.
	let first = seen.recv().await.expect("the first turn's body");
	assert!(!first.to_string().contains("replying to"), "{first}");
	let second = seen.recv().await.expect("the reply's body");
	let line = second["messages"].as_array().unwrap().last().unwrap()["content"]
		.as_str()
		.unwrap()
		.to_string();
	assert_eq!(
		line,
		format!(
			"{USER}: [replying to {}: \"the lake one is from 2019\"] yes, the boat one",
			conversation::view::assistant_name()
		)
	);

	// Delete the target. The key is still in the file, the same message's bar
	// now reads `gone`, and the tap it would have aimed at nothing.
	let res = ends::patch_conversation(
		State(app.clone()),
		Extension(claims()),
		AxumPath(id.clone()),
		Json(ends::ConversationPatch {
			drop: Some(target.clone()),
			..Default::default()
		}),
	)
	.await;
	assert_eq!(res.status(), StatusCode::OK);
	let dropped: Value =
		serde_json::from_slice(&to_bytes(res.into_body(), usize::MAX).await.unwrap())
			.unwrap();
	let msgs = dropped["messages"].as_array().unwrap();
	assert_eq!(
		msgs.len(),
		3,
		"the ask, the reply, and the answer it got: {dropped}"
	);
	let bar = &msgs[1]["reply"];
	assert_eq!(bar["node"], json!(target), "the address is still carried");
	assert_eq!(bar["gone"], json!(true));
	assert_eq!(bar["author"], Value::Null, "same keys always: {bar}");
	assert_eq!(bar["preview"], Value::Null);
	assert_eq!(
		fetch(&app.turns, &id)["messages"][1]["reply"]["gone"],
		json!(true),
		"the file the fold reads says the same"
	);

	// A new reply to the same dead key: the door keeps it (the node is in the
	// tree, on the branch the delete left), and the prompt quotes nothing.
	let res = send_replying(&app, &id, "and the boat one?", &target).await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);
	let v = view_when(&app, &id, |v| {
		v["pending"].is_null()
			&& v["messages"].as_array().is_some_and(|m| m.len() == 5)
			&& v["messages"][3]["content"] == json!("and the boat one?")
	})
	.await;
	assert_eq!(v["messages"][3]["reply"]["gone"], json!(true));
	let file = std::fs::read_to_string(
		crate::config::data_dir()
			.join("conversations")
			.join(USER)
			.join(format!("{id}.md")),
	)
	.unwrap();
	assert!(
		file.contains(&format!("[Reply: {target}] and the boat one?")),
		"the door kept the key: the node still exists, off the read:\n{file}"
	);
	let third = seen.recv().await.expect("the next turn's body");
	assert!(
		!third.to_string().contains("replying to"),
		"off the path, no clause at all:\n{third}"
	);
}
