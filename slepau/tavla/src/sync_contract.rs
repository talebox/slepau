//! The phase-1 gate of docs/tavla_sync.md: one scripted turn against a
//! mock upstream, and at every point — before send, mid-stream, mid-tool,
//! after stop, after the natural end — the transcript view is complete and
//! message-shaped. `seq` never goes backwards, `pending` is a message, a
//! node is never shown twice, a stopped turn keeps its partial.
//!
//! The devices' seam is exercised for real: sends go through
//! `proxy::chat_endpoint`, views through `socket::dispatch` — the same
//! functions the HTTP door and `/tavla/stream` call.

// The writer's spine guard is a process-global lock and it is held across
// the awaits below on purpose: the window
// `a_drop_under_a_finishing_turn_is_refused_until_the_save_lands` pins is
// the turn's last save on its way, and the lock is what holds the save back.
// Dropping it before the await would close the window.
#![allow(
	clippy::await_holding_lock,
	reason = "this module holds the spine lock to pin the finishing window; the lock is what holds the save back"
)]

use std::{
	collections::VecDeque,
	convert::Infallible,
	net::{IpAddr, Ipv4Addr},
	sync::{Arc, Mutex, OnceLock, RwLock},
	time::Duration,
};

use auth::UserClaims;
use axum::{
	Extension, Json, Router,
	body::{Body, to_bytes},
	extract::{Path, State},
	http::{HeaderMap, StatusCode, header},
	response::{IntoResponse, Response},
	routing::post,
};
use bytes::Bytes;
use common::{
	client_ip::ClientIp,
	socket::{ResourceMessage, SocketMessage},
	utils::{LockRecover, LockedAtomic, MutexRecover},
};
use futures::StreamExt;
use serde_json::{Value, json};
use tokio::sync::{Semaphore, broadcast, mpsc};
use tokio_stream::wrappers::UnboundedReceiverStream;

use crate::{
	config::{AppConfig, build_http_client},
	conversation, ends, proxy,
	serve::AppState,
	socket,
	turns::Turns,
	types::{ChatRequest, Message},
};

const USER: &str = "sync_gate_tester";
const B3: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

// ============================================================================
// The rig: a scripted upstream, a holdable librarian, the app state
// ============================================================================

pub(super) type Bodies = Arc<Mutex<VecDeque<mpsc::UnboundedReceiver<Bytes>>>>;

/// Each POST to the mock upstream answers with the next scripted body,
/// streamed frame by frame as the test feeds its channel.
pub(super) async fn next_body(State(bodies): State<Bodies>) -> Response {
	let rx = bodies
		.mlock()
		.pop_front()
		.expect("a scripted upstream body");
	(
		[(header::CONTENT_TYPE, "text/event-stream")],
		Body::from_stream(UnboundedReceiverStream::new(rx).map(Ok::<_, Infallible>)),
	)
		.into_response()
}

/// The mock library door: holds every `/told` until the test opens the gate,
/// so "mid-tool" is a place the test can stand still in.
async fn told(State(gate): State<Arc<Semaphore>>) -> Json<Value> {
	gate.acquire().await.unwrap().forget();
	Json(json!({ "text": "noted" }))
}

pub(super) async fn serve_router(app: Router) -> String {
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addr = listener.local_addr().unwrap();
	tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
	format!("http://{addr}")
}

/// One pings channel for the whole test binary: `socket::set_sender` is a
/// process-wide once, so every test taps the same stream and filters.
pub(super) fn pings() -> broadcast::Receiver<ResourceMessage> {
	static PINGS: OnceLock<broadcast::Sender<ResourceMessage>> = OnceLock::new();
	PINGS
		.get_or_init(|| {
			let (tx, _rx) = broadcast::channel(1024);
			socket::set_sender(tx.clone());
			tx
		})
		.subscribe()
}

async fn rig(bodies: Bodies, gate: Arc<Semaphore>) -> AppState {
	// This process's own home, emptied: the tests below save rooms under
	// `crate::config::data_dir` — `common::home::local("tavla")` plus a name —
	// and record a dial under `<home>/knobs.state.json`.
	common::test_env::own_home();
	let upstream = serve_router(
		Router::new()
			.route("/v1/chat/completions", post(next_body))
			.with_state(bodies),
	)
	.await;
	let kurji =
		serve_router(Router::new().route("/told", post(told)).with_state(gate)).await;
	let config = AppConfig {
		upstream_url: upstream,
		kurji_url: Some(kurji),
		max_iterations: 4,
		..Default::default()
	};
	AppState {
		client: build_http_client(&config),
		config: Arc::new(config),
		turns: Turns::new(),
		resource_tx: broadcast::channel(64).0,
		// Nothing here shuts anything down, and no test drives the socket
		// loop — the receiver is the state's, not this rig's.
		shutdown_rx: tokio::sync::watch::channel(()).1,
		// No node key in a test process: saves stay file-only here.
		writer: None,
		recent: crate::once::Once::new(),
	}
}

// ============================================================================
// Speaking both dialects: sends like a device, frames like a model
// ============================================================================

fn claims() -> UserClaims {
	UserClaims {
		user: USER.to_string(),
		..Default::default()
	}
}

fn headers() -> HeaderMap {
	let mut h = HeaderMap::new();
	// The user's own token, so the librarian tool has a session to act with.
	h.insert(header::COOKIE, "auth=test_token".parse().unwrap());
	h
}

async fn send(app: &AppState, id: &str, text: &str) -> (StatusCode, Value) {
	let request = ChatRequest {
		messages: vec![Message::user(text)],
		tools: None,
		conversation: Some(id.to_string()),
		anchor: None,
		detach: true,
		client_id: None,
		members: None,
		assistant: None,
		title: None,
		extra: serde_json::Map::new(),
	};
	let resp = proxy::chat_endpoint(
		State(app.clone()),
		Extension(claims()),
		ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST)),
		headers(),
		Json(request),
	)
	.await;
	let status = resp.status();
	let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
	let value = serde_json::from_slice(&bytes)
		.unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));
	(status, value)
}

fn frame(v: &Value) -> Bytes { Bytes::from(format!("data: {v}\n\n")) }

pub(super) fn text_delta(s: &str) -> Bytes {
	frame(&json!({ "choices": [{ "delta": { "content": s } }] }))
}

fn think_delta(s: &str) -> Bytes {
	frame(&json!({ "choices": [{ "delta": { "reasoning_content": s } }] }))
}

fn librarian_call() -> Bytes {
	let args = json!({ "b3s": [B3], "text": "the lake one is from 2019" }).to_string();
	frame(&json!({ "choices": [{ "delta": { "tool_calls": [{
		"index": 0,
		"id": "call_1",
		"function": { "name": "tell_librarian", "arguments": args },
	}] } }] }))
}

pub(super) const DONE: &[u8] = b"data: [DONE]\n\n";

// ============================================================================
// The view, checked on every look
// ============================================================================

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

/// The reasoning part of a message-shaped value, if it has one. Thinking is
/// a part of the message (never a field beside it), on `pending` and on a
/// saved `messages` entry alike — the same text, from the same tree.
fn reasoning_of(m: &Value) -> Option<&str> {
	m["parts"]
		.as_array()?
		.iter()
		.find(|p| p["kind"] == "reasoning")?
		.get("text")?
		.as_str()
}

/// The first tools part of a message-shaped value, if it has one — parts
/// come in arrival order, and thinking may sit on either side of one.
fn tools_part(m: &Value) -> Option<&Value> {
	m["parts"].as_array()?.iter().find(|p| p["kind"] == "tools")
}

/// Every fetch passes through here: complete, message-shaped, `seq` never
/// backwards, and no node shown twice — the contract's shape, at any
/// instant whatsoever.
fn check(v: &Value, last_seq: &mut u64) {
	let seq = v["seq"].as_u64().expect("seq is a number");
	assert!(
		seq >= *last_seq,
		"seq went backwards: {seq} < {last_seq}\n{v}"
	);
	*last_seq = seq;
	let mut nodes: Vec<&str> = Vec::new();
	for m in v["messages"].as_array().expect("messages is an array") {
		assert!(
			matches!(m["role"].as_str(), Some("user") | Some("assistant")),
			"a message has a role\n{m}"
		);
		assert!(m["content"].is_string(), "a message has content\n{m}");
		// **Every message says who said it** (`docs/tavla.md` §0) — the fact's
		// author, and a display name for it — so a room is never a wall of
		// unattributed text.
		assert!(m["author"].is_string(), "a message has an author\n{m}");
		assert!(
			m["name"].as_str().is_some_and(|n| !n.is_empty()),
			"a message has a display name\n{m}"
		);
		// Thinking is a part (it is in the tree and the file); a `thinking`
		// field was the old device-side copy and is not coming back.
		assert!(m.get("thinking").is_none(), "no thinking field\n{m}");
		nodes.push(m["node"].as_str().expect("every message has a node"));
	}
	let pending = &v["pending"];
	if !pending.is_null() {
		assert_eq!(
			pending["role"], "assistant",
			"pending is message-shaped\n{pending}"
		);
		assert!(pending["content"].is_string());
		assert!(
			pending["name"].as_str().is_some_and(|n| !n.is_empty()),
			"pending names its speaker too\n{pending}"
		);
		nodes.push(pending["node"].as_str().expect("pending has a node"));
	}
	let unique: std::collections::HashSet<&&str> = nodes.iter().collect();
	assert_eq!(
		unique.len(),
		nodes.len(),
		"a node is never shown twice\n{v}"
	);
}

/// Fetch until `pred` holds, checking shape and `seq` on the way.
async fn view_when(
	turns: &Arc<Turns>,
	id: &str,
	last_seq: &mut u64,
	what: &str,
	pred: impl Fn(&Value) -> bool,
) -> Value {
	for _ in 0..1000 {
		let v = fetch(turns, id);
		check(&v, last_seq);
		if pred(&v) {
			return v;
		}
		tokio::time::sleep(Duration::from_millis(5)).await;
	}
	panic!("{what} never showed; last view:\n{}", fetch(turns, id));
}

/// Wait for a ping naming `resource`, scoped to exactly this user.
///
/// [`pings`] hands out receivers on one process-wide sender, so every test in
/// this binary shares the channel — a sibling's ping for a sibling's user
/// lands here too, and under a loaded `--workspace` run it lands *first*.
/// Somebody else's ping is not this cell's news, so it is skipped rather than
/// failed on. Both halves of the contract still bite: a ping with no users at
/// all is a bug wherever it came from, and ours is scoped to exactly us.
///
/// The sidebar resource is the one a sibling can share: `conversations` is
/// every room's, so a *room* ping from another cell — its members, and one of
/// them is a person this cell also calls [`USER`] — carries more than one
/// user and is still somebody else's news. A conversation's own resource is
/// unshared, so there the count is the claim.
async fn ping_for(rx: &mut broadcast::Receiver<ResourceMessage>, resource: &str) {
	for _ in 0..1000 {
		while let Ok(m) = rx.try_recv() {
			if m.message.resource == resource && m.message.value.is_none() {
				let users = m.users.expect("pings are scoped");
				if !users.contains(USER) {
					continue;
				}
				if resource == "conversations" && users.len() != 1 {
					continue;
				}
				assert_eq!(users.len(), 1, "a ping is scoped to exactly its owner");
				return;
			}
		}
		tokio::time::sleep(Duration::from_millis(5)).await;
	}
	panic!("no ping for {resource}");
}

fn drain(rx: &mut broadcast::Receiver<ResourceMessage>) { while rx.try_recv().is_ok() {} }

/// Wait for the next ping naming `resource` **from a hand that is not the
/// test's own** — the box's save, whose `author` is the assistant's name and
/// not [`USER`]. The turn machinery's own pings (`Turn::ping_send`: a token, a
/// boundary, a tool result) are authored by the asker, so this skips them and
/// hands back the landing the rules are about.
async fn next_box_ping(
	rx: &mut broadcast::Receiver<ResourceMessage>,
	resource: &str,
) -> ResourceMessage {
	for _ in 0..1000 {
		while let Ok(m) = rx.try_recv() {
			if m.message.resource == resource
				&& m.message.value.is_none()
				&& m.author.as_deref() != Some(USER)
			{
				return m;
			}
		}
		tokio::time::sleep(Duration::from_millis(5)).await;
	}
	panic!("no box ping for {resource}");
}

// ============================================================================
// The gate
// ============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn a_scripted_turn_reads_whole_at_every_point() {
	let mut ping_rx = pings();
	let id = conversation::u32_to_proquint(0x5EED_0001);
	conversation::delete_conversation(None, USER, &id).ok();

	// Three POSTs will reach the upstream: the tool round, the answer
	// round, and the second turn (the one that gets stopped).
	let (tx1, rx1) = mpsc::unbounded_channel::<Bytes>();
	let (tx2, rx2) = mpsc::unbounded_channel::<Bytes>();
	let (tx3, rx3) = mpsc::unbounded_channel::<Bytes>();
	let bodies: Bodies = Arc::new(Mutex::new(VecDeque::from([rx1, rx2, rx3])));
	let gate = Arc::new(Semaphore::new(0));
	let app = rig(bodies, gate.clone()).await;
	let mut seq = 0u64;

	// BEFORE SEND — a well-formed id nobody saved yet is the empty
	// transcript, not an error.
	let v = fetch(&app.turns, &id);
	check(&v, &mut seq);
	assert_eq!(v["id"], json!(id));
	assert_eq!(v["seq"], 0);
	assert_eq!(v["messages"], json!([]));
	assert!(v["pending"].is_null());

	// SEND — the receipt is exactly {conversation, seq}, and the user
	// message is on disk before the reply.
	let (status, receipt) =
		send(&app, &id, "tell the librarian about the lake photo").await;
	assert_eq!(status, StatusCode::ACCEPTED);
	println!("RECEIPT: {receipt}");
	assert_eq!(receipt["conversation"], json!(id));
	assert_eq!(receipt["seq"], 1);
	assert_eq!(
		receipt.as_object().unwrap().len(),
		2,
		"node and forked are gone"
	);
	let v = fetch(&app.turns, &id);
	check(&v, &mut seq);
	assert_eq!(v["seq"], 1);
	assert_eq!(
		v["messages"][0]["content"],
		"tell the librarian about the lake photo"
	);
	assert!(!v["pending"].is_null(), "a turn is in flight");
	drain(&mut ping_rx);

	// MID-STREAM — pending grows, message-shaped; nothing but the user
	// message in `messages`; the first change pings at once. (The model
	// thinks first, then talks: the parts land in that order.)
	tx1.send(think_delta("they keep the dates")).unwrap();
	tx1.send(text_delta("Let me ask")).unwrap();
	let v = view_when(&app.turns, &id, &mut seq, "the first tokens", |v| {
		v["pending"]["content"] == "Let me ask"
	})
	.await;
	assert_eq!(v["messages"].as_array().unwrap().len(), 1);
	assert_eq!(v["pending"]["parts"][0]["kind"], "reasoning");
	assert_eq!(v["pending"]["parts"][1]["kind"], "text");
	ping_for(&mut ping_rx, &format!("conversations/{id}")).await;

	// (No whitespace at the seam: the markdown save trims block edges, and
	// this test wants the settled text byte-equal to the pending one.)
	tx1.send(text_delta(" the librarian.")).unwrap();
	let v = view_when(
		&app.turns,
		&id,
		&mut seq,
		"growing text and thinking",
		|v| {
			v["pending"]["content"] == "Let me ask the librarian."
				&& reasoning_of(&v["pending"]) == Some("they keep the dates")
		},
	)
	.await;
	assert_eq!(v["seq"], 1, "no save mid-stream");

	// MID-TOOL — the chip is there, unfinished; the tree nodes the batch
	// added aren't saved yet, and nothing is shown twice.
	tx1.send(librarian_call()).unwrap();
	tx1.send(Bytes::from_static(DONE)).unwrap();
	drop(tx1);
	let v = view_when(&app.turns, &id, &mut seq, "the tool chip", |v| {
		tools_part(&v["pending"]).is_some_and(|p| p["tools"][0]["name"] == "tell_librarian")
	})
	.await;
	println!("MID-TOOL VIEW: {v}");
	assert_eq!(
		tools_part(&v["pending"]).unwrap()["tools"][0]["done"],
		false
	);
	assert_eq!(v["messages"].as_array().unwrap().len(), 1);
	assert_eq!(
		reasoning_of(&v["pending"]),
		Some("they keep the dates"),
		"the reasoning is the model's own words and nothing else — the box \
		 narrates the calls through the chips, never inside the thinking it \
		 sends back upstream\n{v}"
	);

	// The librarian answers; the chip settles, the batch saves, and the
	// second round streams the answer — all while `messages` still end at
	// the user message.
	gate.add_permits(1);
	tx2.send(text_delta("It's noted.")).unwrap();
	let v = view_when(
		&app.turns,
		&id,
		&mut seq,
		"the settled chip and more text",
		|v| {
			tools_part(&v["pending"]).is_some_and(|p| p["tools"][0]["done"] == true)
				&& v["pending"]["content"] == "Let me ask the librarian.It's noted."
		},
	)
	.await;
	assert_eq!(v["seq"], 2, "the tool batch saved");
	assert_eq!(v["messages"].as_array().unwrap().len(), 1);
	assert!(
		tools_part(&v["pending"]).unwrap()["tools"][0]["result"]
			.as_str()
			.unwrap()
			.contains("noted")
	);

	// NATURAL END — pending null, the whole answer in `messages`, once.
	// (The turn rides `pending` until its finishing save is durable, so the
	// fetch that finds `pending: null` finds the answer saved; `check` ran on
	// every look, the gap included.)
	tx2.send(Bytes::from_static(DONE)).unwrap();
	drop(tx2);
	let v = view_when(&app.turns, &id, &mut seq, "the settled turn", |v| {
		v["pending"].is_null() && v["seq"] == 3
	})
	.await;
	let messages = v["messages"].as_array().unwrap();
	assert_eq!(messages.len(), 2);
	assert_eq!(messages[1]["role"], "assistant");
	assert_eq!(
		messages[1]["content"],
		"Let me ask the librarian.It's noted."
	);
	assert_eq!(tools_part(&messages[1]).unwrap()["tools"][0]["done"], true);
	assert_eq!(
		messages[1]["parts"].as_array().unwrap().last().unwrap()["kind"],
		"text"
	);
	assert_eq!(
		reasoning_of(&messages[1]),
		Some("they keep the dates"),
		"the thinking the device watched is in the tree now — nothing to keep \
		 on the side, and nothing added to it\n{v}"
	);
	assert_eq!(messages[1]["parts"][0]["kind"], "reasoning");
	assert_eq!(
		messages
			.iter()
			.filter(|m| m["content"].as_str().unwrap().contains("It's noted."))
			.count(),
		1,
		"the answer lands in exactly one message"
	);
	ping_for(&mut ping_rx, "conversations").await;

	// SECOND TURN — a second send while it runs is 409 with nothing
	// saved; stop keeps the partial.
	let (status, receipt) = send(&app, &id, "and the mountain one?").await;
	assert_eq!(status, StatusCode::ACCEPTED);
	assert_eq!(receipt["seq"], 4);
	tx3.send(text_delta("42 is")).unwrap();
	let v = view_when(&app.turns, &id, &mut seq, "the second turn's tokens", |v| {
		v["pending"]["content"] == "42 is"
	})
	.await;
	let before = (v["seq"].clone(), v["messages"].as_array().unwrap().len());

	let (status, refusal) = send(&app, &id, "impatient retry").await;
	assert_eq!(status, StatusCode::CONFLICT);
	assert!(refusal.as_str().unwrap().contains("Still answering"));
	let v = fetch(&app.turns, &id);
	check(&v, &mut seq);
	assert_eq!(
		(v["seq"].clone(), v["messages"].as_array().unwrap().len()),
		before,
		"a refused send saves nothing"
	);

	// AFTER STOP — from "any device": the door, not the turn handle.
	let resp =
		ends::stop_turn(State(app.clone()), Extension(claims()), Path(id.clone())).await;
	assert_eq!(resp.status(), StatusCode::OK);
	let v = view_when(&app.turns, &id, &mut seq, "the stopped turn", |v| {
		v["pending"].is_null() && v["seq"] == 5
	})
	.await;
	let messages = v["messages"].as_array().unwrap();
	assert_eq!(messages.len(), 4);
	assert_eq!(messages[3]["content"], "42 is", "the partial is kept");

	// And with nothing running, stop has nothing to stop.
	let resp =
		ends::stop_turn(State(app.clone()), Extension(claims()), Path(id.clone())).await;
	assert_eq!(resp.status(), StatusCode::NOT_FOUND);
	drop(tx3);
}

/// **A turn in flight arms no wake** — the notification bug this cell is for.
///
/// Every step of a tool run is saved as it lands (`TurnState::save_step`), and
/// that save pings the room's sockets so a live desk refetches. But the room is
/// still answering: a phone rung for the tool call, or for a burst of thinking,
/// is rung **before the answer exists** (the owner's report: an early
/// notification while Lyra was still calling tools, or at the end of a
/// reasoning block). The intermediate ping is **quiet**
/// (`common::push::news` sees `wake: false` and resolves nobody) while the wire
/// still names the member; the wake is the answer's — the ping the turn's own
/// end makes. Red before the cure: the tool batch's save armed the person's
/// wake (`save_conversation`'s armed ping) and the phone buzzed mid-turn.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_in_flight_pings_the_socket_and_arms_no_wake() {
	let mut ping_rx = pings();
	let id = conversation::u32_to_proquint(0x5EED_0012);
	conversation::delete_conversation(None, USER, &id).ok();

	// One scripted body per round: the tool round and the answer's. The batch
	// parks on the gate, so "the step saved" is a place the test can stand in.
	let (tx1, rx1) = mpsc::unbounded_channel::<Bytes>();
	let (tx2, rx2) = mpsc::unbounded_channel::<Bytes>();
	let bodies: Bodies = Arc::new(Mutex::new(VecDeque::from([rx1, rx2])));
	let gate = Arc::new(Semaphore::new(0));
	let app = rig(bodies, gate.clone()).await;
	let mut seq = 0u64;

	let (status, _receipt) = send(&app, &id, "ask the librarian").await;
	assert_eq!(status, StatusCode::ACCEPTED);
	view_when(&app.turns, &id, &mut seq, "the turn in flight", |v| {
		!v["pending"].is_null()
	})
	.await;
	drain(&mut ping_rx);

	// The step thinks, then calls; the batch parks on the still-closed gate.
	tx1.send(think_delta("let me check")).unwrap();
	tx1.send(librarian_call()).unwrap();
	tx1.send(Bytes::from_static(DONE)).unwrap();
	drop(tx1);
	view_when(&app.turns, &id, &mut seq, "the chip", |v| {
		tools_part(&v["pending"]).is_some_and(|p| p["tools"][0]["done"] == false)
	})
	.await;
	drain(&mut ping_rx);

	// THE LANDING — the librarian answers, the batch's nodes are saved, and the
	// save pings the room before the answer is even asked for.
	gate.add_permits(1);
	view_when(&app.turns, &id, &mut seq, "the batch's save", |v| {
		v["seq"] == 2
	})
	.await;
	let landing = next_box_ping(&mut ping_rx, &format!("conversations/{id}")).await;
	assert!(
		landing
			.users
			.as_ref()
			.is_some_and(|users| users.contains(USER)),
		"the live socket still hears the landing: the wire names the member"
	);
	assert!(
		common::push::news(&landing).is_none(),
		"and no wake is armed while the room is still answering"
	);

	// THE ANSWER — the turn settles, and its ping is the news for the person.
	tx2.send(text_delta("It's noted.")).unwrap();
	tx2.send(Bytes::from_static(DONE)).unwrap();
	drop(tx2);
	view_when(&app.turns, &id, &mut seq, "the settled answer", |v| {
		v["pending"].is_null() && v["messages"].as_array().unwrap().len() == 2
	})
	.await;
	let answer = next_box_ping(&mut ping_rx, &format!("conversations/{id}")).await;
	assert!(
		common::push::news(&answer).is_some(),
		"the answer's own landing arms the person's wake"
	);
	conversation::delete_conversation(None, USER, &id).ok();
}

/// **The words right before a tool call are told to a device.** A step's end
/// is a boundary, and a boundary is not the rate gate's to refuse
/// (`turns::Turn::ping_boundary`). The upstream's tool-call frames are
/// suppressed (`proxy::process_sse_line`) and the `finish_reason` frame
/// carries no words, so the last tokens of a step pinged nothing; the batch's
/// `tool_start` then took a refusal from a gate a few ms old, and nothing
/// pinged until the tools came back. The state was whole throughout — the
/// words were never dropped, only untold (the owner's report, 2026-10-07: her
/// thinking cut mid-sentence while four `web_search` calls ran). This cell
/// pins both halves: the state whole, and the step's end pinged anyway.
#[tokio::test(flavor = "multi_thread")]
async fn the_words_before_a_tool_call_are_told_at_the_boundary() {
	let mut ping_rx = pings();
	let id = conversation::u32_to_proquint(0x5EED_0005);
	conversation::delete_conversation(None, USER, &id).ok();

	// One scripted body: the step's words, then the call and DONE. The batch
	// it starts parks on the librarian gate, so "mid-tool" is a place the
	// test can stand still in.
	let (tx1, rx1) = mpsc::unbounded_channel::<Bytes>();
	let bodies: Bodies = Arc::new(Mutex::new(VecDeque::from([rx1])));
	let gate = Arc::new(Semaphore::new(0));
	let app = rig(bodies, gate.clone()).await;
	let mut seq = 0u64;

	let (status, _receipt) = send(&app, &id, "ask the librarian").await;
	assert_eq!(status, StatusCode::ACCEPTED);
	view_when(&app.turns, &id, &mut seq, "the turn in flight", |v| {
		!v["pending"].is_null()
	})
	.await;
	drain(&mut ping_rx);

	// THE WORDS — pushed with no sleeps between them, as tokens arrive right
	// up to the call. The state takes them; the first change's ping is the
	// last the gate allows before the call.
	const WORDS: &str = "... note uncertainty where things are moving fast. \
		I'll do 3-4 searches in parallel.";
	tx1.send(think_delta(WORDS)).unwrap();
	view_when(&app.turns, &id, &mut seq, "the step's words", |v| {
		reasoning_of(&v["pending"]) == Some(WORDS)
	})
	.await;
	drain(&mut ping_rx);

	// THE CALL — the tool-call frame is suppressed upstream-side (no delta,
	// no ping), and the batch that starts parks on the still-closed gate.
	tx1.send(librarian_call()).unwrap();
	tx1.send(Bytes::from_static(DONE)).unwrap();
	drop(tx1);
	let v = view_when(&app.turns, &id, &mut seq, "the chip and its words", |v| {
		tools_part(&v["pending"]).is_some_and(|p| p["tools"][0]["done"] == false)
	})
	.await;

	// THE STATE IS WHOLE — the words were never dropped, only (before the
	// cure) untold.
	assert_eq!(
		reasoning_of(&v["pending"]),
		Some(WORDS),
		"the whole step's thinking is in the state\n{v}"
	);

	// THE BOUNDARY PING — the chip entering the pending ends the step, and
	// the gate may not eat it. Red before the cure: nothing pings until the
	// held batch returns.
	ping_for(&mut ping_rx, &format!("conversations/{id}")).await;
}

/// **A drop offered under a finishing turn is refused, never undone**
/// (`TurnState::finish`): the turn keeps its place on the registry until its
/// last save is durable, so the window the old order left open is gone. In
/// that window a device used to be answered the state *before* the turn —
/// the ask in `messages`, `pending: null` — which made it offer the ✕; a
/// `drop` that landed there was read from a file the answer had not reached
/// yet, and the turn's own write then put the dropped message back, under a
/// newer `seq` every device had to accept. The message flashed back
/// (`docs/tavla_sync.md`, Views).
///
/// The window is held open the honest way: the test holds the writer's own
/// write lock (`spine`), the one the relay takes for an adoption and every
/// save takes, so the finishing save stops there and the file cannot advance
/// under the fetch. While it is held the turn is still on the record — the
/// view shows the answer as `pending`, never the pre-turn state — and the
/// drop door refuses (409); once the save lands the same drop lands, and
/// stays. Nothing else is frozen: the fetch reads the file and the registry
/// exactly as a device's does (`socket::dispatch`, and no spine lock on the
/// transcript path).
#[tokio::test(flavor = "multi_thread")]
async fn a_drop_under_a_finishing_turn_is_refused_until_the_save_lands() {
	let _keep_sender_alive = pings();
	let id = conversation::u32_to_proquint(0x5EED_0004);
	conversation::delete_conversation(None, USER, &id).ok();

	// Two scripted bodies, one per turn: the first turn's answer, then the
	// second ask's.
	let (tx1, rx1) = mpsc::unbounded_channel::<Bytes>();
	let (tx2, rx2) = mpsc::unbounded_channel::<Bytes>();
	let bodies: Bodies = Arc::new(Mutex::new(VecDeque::from([rx1, rx2])));
	let gate = Arc::new(Semaphore::new(0));
	let mut app = rig(bodies, gate).await;

	// A spine behind the box, so saves go through the writer whose lock is
	// the holdable one. (The gate's own rig is a keyless box: file-only.)
	let dir = common::test_env::TmpDir::new("tavla_sync", "drop_finish");
	let spine: LockedAtomic<Arc<conversation::spine::Spine>> = Arc::new(RwLock::new(
		Arc::new(conversation::spine::boot_at(&dir.join("tavla.spine.redb"))),
	));
	app.writer = Some(conversation::spine::Writer::new(
		spine.clone(),
		"box".into(),
	));

	// FIRST TURN, settled: "why cats?" and its answer are on the file.
	let (status, _receipt) = send(&app, &id, "why cats?").await;
	assert_eq!(status, StatusCode::ACCEPTED);
	tx1.send(text_delta("The cat sat down.")).unwrap();
	tx1.send(Bytes::from_static(DONE)).unwrap();
	drop(tx1);
	let mut seq = 0u64;
	let settled = view_when(&app.turns, &id, &mut seq, "the settled first turn", |v| {
		v["pending"].is_null() && v["messages"].as_array().unwrap().len() == 2
	})
	.await;
	let ask = settled["messages"][0]["node"]
		.as_str()
		.expect("the ask's node")
		.to_string();

	// SECOND TURN — the ask is saved, the turn is on the record, and it is
	// waiting on this body.
	let (status, _receipt) = send(&app, &id, "and dogs?").await;
	assert_eq!(status, StatusCode::ACCEPTED);
	let asked_seq = fetch(&app.turns, &id)["seq"]
		.as_u64()
		.expect("the ask's save");

	// The writer's lock, held from here: the finishing save stops at it.
	let held = spine.wlock();
	tx2.send(text_delta("Dogs are fine.")).unwrap();
	tx2.send(Bytes::from_static(DONE)).unwrap();
	drop(tx2);

	// THE WINDOW — the turn is at its last save and the file has not moved.
	// The view is complete and it is *live*: the answer rides `pending`, so
	// no device is offered the ✕ by the state before the turn.
	let window = view_when(&app.turns, &id, &mut seq, "the save on its way", |v| {
		v["pending"]["content"] == "Dogs are fine."
	})
	.await;
	// Give the loop time to reach the save it is blocked on, then look: the
	// pen is still the turn's. Under the old order it was gone by now.
	for _ in 0..20 {
		tokio::time::sleep(Duration::from_millis(5)).await;
		assert!(
			app.turns.is_running(&id),
			"the turn holds the conversation through its last save:\n{window}"
		);
	}
	assert_eq!(
		fetch(&app.turns, &id)["seq"].as_u64(),
		Some(asked_seq),
		"the save is still held, so the file has not moved"
	);

	// A drop offered there is refused — the turn's tree is what will land,
	// and a drop that landed first would be written over by it.
	let (status, refusal) = patch(&app, &id, json!({ "drop": ask })).await;
	assert_eq!(status, StatusCode::CONFLICT, "{refusal}");
	assert!(
		refusal.as_str().unwrap().contains("Still answering"),
		"the refusal says why: {refusal}"
	);

	// RELEASED — the save lands, the answer joins `messages` once, and the
	// turn leaves the record.
	drop(held);
	let end = view_when(&app.turns, &id, &mut seq, "the save", |v| {
		v["pending"].is_null() && v["seq"].as_u64().unwrap_or(0) > asked_seq
	})
	.await;
	assert_eq!(
		end["messages"].as_array().unwrap().len(),
		4,
		"the answer landed:\n{end}"
	);
	// The tail that follows the ask whose drop comes next: its nodes are the
	// identity every device keys its log by, so the drop must move them, never
	// mint them anew (`ConversationTree::drop_message`).
	let node_of = |v: &Value, i: usize| -> String {
		v["messages"].as_array().unwrap()[i]["node"]
			.as_str()
			.unwrap()
			.to_string()
	};
	let tail: Vec<String> = (2..4).map(|i| node_of(&end, i)).collect();

	// THE SAME DROP, now that the pen is free: it lands — and it stays, on
	// the reply and on a fresh fetch alike.
	let (status, dropped) = patch(&app, &id, json!({ "drop": ask })).await;
	assert_eq!(status, StatusCode::OK, "{dropped}");
	let said = |v: &Value| -> Vec<String> {
		v["messages"]
			.as_array()
			.unwrap()
			.iter()
			.map(|m| m["content"].as_str().unwrap().to_string())
			.collect()
	};
	let out = said(&dropped);
	assert!(
		!out
			.iter()
			.any(|s| s.contains("why cats?") || s.contains("The cat sat down.")),
		"the dropped question and its answer are out:\n{dropped}"
	);
	assert!(out.iter().any(|s| s.contains("and dogs?")));
	assert!(out.iter().any(|s| s.contains("Dogs are fine.")));
	let v = fetch(&app.turns, &id);
	check(&v, &mut seq);
	assert!(
		!said(&v).iter().any(|s| s.contains("why cats?")),
		"nothing wrote it back:\n{v}"
	);
	assert_eq!(
		(0..2).map(|i| node_of(&v, i)).collect::<Vec<_>>(),
		tail,
		"the messages after the drop kept their keys — no device re-mounts them"
	);
}

/// Somebody else's token, for the doors a room's second member uses.
fn claims_of(user: &str) -> UserClaims {
	UserClaims {
		user: user.to_string(),
		..Default::default()
	}
}

/// The transcript view `user`'s device fetches — the room's own wall
/// (`conversation::open_conversation`), with the box's log behind it.
fn fetch_as(app: &AppState, user: &str, id: &str) -> Value {
	let m = socket::dispatch(
		SocketMessage {
			resource: format!("conversations/{id}"),
			..Default::default()
		},
		&app.turns,
		user,
		app.writer.as_ref(),
	)
	.expect("the transcript view answers")
	.expect("with a value");
	serde_json::from_str(m.value.as_deref().unwrap()).unwrap()
}

/// The messages a transcript view holds, as a device renders them.
fn said(v: &Value) -> Vec<String> {
	v["messages"]
		.as_array()
		.unwrap()
		.iter()
		.map(|m| m["content"].as_str().unwrap().to_string())
		.collect()
}

/// The drop door, as a device drives it (`ends::patch_conversation`): the
/// status and the body it answers with.
async fn patch(app: &AppState, id: &str, body: Value) -> (StatusCode, Value) {
	let resp = ends::patch_conversation(
		State(app.clone()),
		Extension(claims()),
		Path(id.to_string()),
		Json(serde_json::from_value::<ends::ConversationPatch>(body).unwrap()),
	)
	.await;
	let status = resp.status();
	let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
	let value = serde_json::from_slice(&bytes)
		.unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));
	(status, value)
}

/// **A room's message is never swallowed by a turn** (`docs/tavla.md` §4 —
/// "a mention is never dropped", and a plain line no more than a mention),
/// and the whole of the human's report:
///
/// > the server sends 202 accepted but the seq is increasing in increments
/// > of 2 and his messages NEVER appear on the chat
///
/// While the box answers one person, another speaks through the plain door:
/// the save lands, `seq` steps by exactly two (the message and the head
/// register that names it, below), the room's devices are pinged on both
/// resources — and the view every member fetches must *show* the message.
/// The turn's own words above its anchor ride `pending`; a person's words
/// ride nothing, so a transcript that cuts at the anchor and stops there is
/// a message the box accepted and never delivered.
#[tokio::test(flavor = "multi_thread")]
async fn a_rooms_message_lands_while_the_box_answers_and_is_never_hidden() {
	let mut ping_rx = pings();
	let id = conversation::u32_to_proquint(0x5EED_0009);
	let other = "sync_gate_other";
	for user in [USER, other] {
		conversation::delete_conversation(None, user, &id).ok();
	}

	// One scripted body, held open by the test: the turn stays on the record
	// while the other member speaks. (The turn settles when the test releases
	// this body; no second upstream request is made.)
	let (tx1, rx1) = mpsc::unbounded_channel::<Bytes>();
	let bodies: Bodies = Arc::new(Mutex::new(VecDeque::from([rx1])));
	let gate = Arc::new(Semaphore::new(0));
	let mut app = rig(bodies, gate).await;
	// A spine behind the box, so a room's saves land one file per member.
	let dir = common::test_env::TmpDir::new("tavla_sync", "message_under_turn");
	let spine: LockedAtomic<Arc<conversation::spine::Spine>> = Arc::new(RwLock::new(
		Arc::new(conversation::spine::boot_at(&dir.join("tavla.spine.redb"))),
	));
	app.writer = Some(conversation::spine::Writer::new(
		spine.clone(),
		"box".into(),
	));

	// Two people, one room, the box in it.
	let mut room = conversation::ConversationTree::new(id.clone(), Default::default());
	let first = room.add_node(None, Message::user("morning all"));
	room.nodes[first].author = USER.to_string();
	room.set_head(Some(first));
	room.metrics.members = Some(vec![other.to_string(), USER.to_string()]);
	room.metrics.assistant = Some(true);
	conversation::save_conversation(app.writer.as_ref(), USER, &mut room).unwrap();

	// One member names the box: a turn starts, and the scripted upstream
	// holds it open.
	let (status, receipt) = send(&app, &id, "@box, why cats?").await;
	assert_eq!(status, StatusCode::ACCEPTED, "{receipt}");
	tx1.send(text_delta("Thinking about cats…")).unwrap();
	let mut seq = 0u64;
	let live = view_when(&app.turns, &id, &mut seq, "the turn streaming", |v| {
		v["pending"]["content"] == "Thinking about cats…"
	})
	.await;
	assert_eq!(said(&live), vec!["morning all", "@box, why cats?"]);
	drain(&mut ping_rx);

	// THE OTHER MEMBER SPEAKS while the box is answering — the plain door,
	// their own token.
	let body: ends::MessageBody =
		serde_json::from_value(json!({ "text": "and dogs?" })).unwrap();
	let response = ends::post_message(
		State(app.clone()),
		Extension(claims_of(other)),
		Path(id.clone()),
		Json(body),
	)
	.await;
	assert_eq!(
		response.status(),
		StatusCode::ACCEPTED,
		"the plain door takes it"
	);
	let receipt: Value =
		serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
			.unwrap();
	assert_eq!(
		receipt["seq"].as_u64(),
		live["seq"].as_u64().map(|s| s + 2),
		"a plain save is the message and its head, one fact each: {receipt}"
	);

	// …and the room's view shows it, with the turn still riding `pending`.
	let v = fetch_as(&app, other, &id);
	check(&v, &mut seq);
	assert!(
		said(&v).iter().any(|s| s == "and dogs?"),
		"the message landed above the running turn's anchor and must show:\n{v}"
	);
	assert_eq!(
		v["pending"]["content"],
		json!("Thinking about cats…"),
		"the turn is still the pending answer:\n{v}"
	);

	// The ping a device refetches on: both resources, **both members** — the
	// missing piece was never the ping (docs/tavla.md §2/§6).
	let mut saw_sidebar = false;
	let mut saw_transcript = false;
	for _ in 0..200 {
		while let Ok(m) = ping_rx.try_recv() {
			if m.message.value.is_some() {
				continue;
			}
			let users = m.users.clone().expect("pings are scoped");
			if users.len() != 2 || !users.contains(USER) || !users.contains(other) {
				continue;
			}
			match m.message.resource.as_str() {
				"conversations" => saw_sidebar = true,
				r if r == format!("conversations/{id}") => saw_transcript = true,
				_ => {},
			}
		}
		if saw_sidebar && saw_transcript {
			break;
		}
		tokio::time::sleep(Duration::from_millis(5)).await;
	}
	assert!(
		saw_sidebar && saw_transcript,
		"every member hears both resources (sidebar {saw_sidebar}, transcript {saw_transcript})"
	);

	// RELEASE — the answer lands above the message; nothing is lost, nothing
	// is shown twice, and the arrival order is the room's.
	tx1.send(text_delta(" because they purr.")).unwrap();
	tx1.send(Bytes::from_static(DONE)).unwrap();
	drop(tx1);
	let settled = view_when(&app.turns, &id, &mut seq, "the settled answer", |v| {
		v["pending"].is_null() && v["messages"].as_array().unwrap().len() == 4
	})
	.await;
	assert_eq!(
		said(&settled),
		vec![
			"morning all",
			"@box, why cats?",
			"and dogs?",
			"Thinking about cats… because they purr."
		],
		"arrival order, nothing swallowed:\n{settled}"
	);
	for user in [USER, other] {
		conversation::delete_conversation(None, user, &id).ok();
	}
}

/// **The writer's own socket hears their own write** — the ghost's death,
/// and the regression a room ping's `due` filter introduced.
///
/// A desk tab's optimistic bubble dies only when a view with `seq` at or
/// past its receipt arrives (`web/apps/tavla/lib/sync.js`); a tab that is
/// never pinged for its own message never fetches that view, so the bubble
/// stands until a reload. A room's change reaches **every** member's socket
/// (`docs/tavla.md` §2), and the wake is the smaller audience that skips the
/// already-caught-up (§6). A one-person room with the writer caught up is
/// both: on the wire, and off the wake.
#[tokio::test(flavor = "multi_thread")]
async fn a_writers_own_socket_hears_their_plain_save() {
	let mut ping_rx = pings();
	let id = conversation::u32_to_proquint(0x5EED_0011);
	conversation::delete_conversation(None, USER, &id).ok();
	let (tx, rx) = mpsc::unbounded_channel::<Bytes>();
	drop(tx);
	let bodies: Bodies = Arc::new(Mutex::new(VecDeque::from([rx])));
	let mut app = rig(bodies, Arc::new(Semaphore::new(0))).await;
	let dir = common::test_env::TmpDir::new("tavla_sync", "writer_hears_self");
	let spine: LockedAtomic<Arc<conversation::spine::Spine>> = Arc::new(RwLock::new(
		Arc::new(conversation::spine::boot_at(&dir.join("tavla.spine.redb"))),
	));
	app.writer = Some(conversation::spine::Writer::new(
		spine.clone(),
		"box".into(),
	));

	// One person, a room of one: their first line, so the next one is their
	// own write from a device that is already up to date.
	let mut room = conversation::ConversationTree::new(id.clone(), Default::default());
	let first = room.add_node(None, Message::user("the first word"));
	room.nodes[first].author = USER.to_string();
	room.set_head(Some(first));
	room.metrics.members = Some(vec![USER.to_string()]);
	room.metrics.assistant = Some(true);
	conversation::save_conversation(app.writer.as_ref(), USER, &mut room).unwrap();
	drain(&mut ping_rx);

	let body: ends::MessageBody =
		serde_json::from_value(json!({ "text": "mine, and mine to see" })).unwrap();
	let response = ends::post_message(
		State(app.clone()),
		Extension(claims()),
		Path(id.clone()),
		Json(body),
	)
	.await;
	assert_eq!(response.status(), StatusCode::ACCEPTED);

	let transcript = format!("conversations/{id}");
	let mut heard = None;
	for _ in 0..200 {
		while let Ok(m) = ping_rx.try_recv() {
			if m.message.resource == transcript {
				heard = Some(m);
			}
		}
		if heard.is_some() {
			break;
		}
		tokio::time::sleep(Duration::from_millis(5)).await;
	}
	let heard = heard.expect("the writer's own socket is told their write landed");
	assert_eq!(
		heard.users.unwrap(),
		std::collections::HashSet::from([USER.to_string()]),
		"the writer is on the wire: the view that kills the ghost rides this ping"
	);
	assert_eq!(
		heard.author.as_deref(),
		Some(USER),
		"and the wake knows whose hand it was"
	);
	assert_eq!(
		heard.caught_up,
		std::collections::HashSet::from([USER.to_string()]),
		"the hand that wrote it is caught up: the socket leg reaches them, the wake does not"
	);
	conversation::delete_conversation(None, USER, &id).ok();
}

/// **Why `seq` steps by two on a plain save** (`docs/tavla_sync.md`, Send —
/// the human's "increments of 2"): the save commits two facts — the message
/// (`Op::MessageAdded`) and the head register that names it (`Op::HeadMoved`)
/// — and `seq` is the number of facts the conversation holds
/// ([`conversation::spine::fold_conversations`]). The receipt moving by two
/// is the log saying where the words sit, not a message written twice; the
/// sidebar's preview and the transcript's head both read the register.
#[tokio::test(flavor = "multi_thread")]
async fn a_plain_save_is_the_message_and_its_head() {
	let _keep_sender_alive = pings();
	let id = conversation::u32_to_proquint(0x5EED_000A);
	conversation::delete_conversation(None, USER, &id).ok();
	let (tx, rx) = mpsc::unbounded_channel::<Bytes>();
	drop(tx);
	let bodies: Bodies = Arc::new(Mutex::new(VecDeque::from([rx])));
	let mut app = rig(bodies, Arc::new(Semaphore::new(0))).await;
	let dir = common::test_env::TmpDir::new("tavla_sync", "plain_two_facts");
	let spine: LockedAtomic<Arc<conversation::spine::Spine>> = Arc::new(RwLock::new(
		Arc::new(conversation::spine::boot_at(&dir.join("tavla.spine.redb"))),
	));
	app.writer = Some(conversation::spine::Writer::new(
		spine.clone(),
		"box".into(),
	));

	let mut room = conversation::ConversationTree::new(id.clone(), Default::default());
	let first = room.add_node(None, Message::user("the room opens"));
	room.nodes[first].author = USER.to_string();
	room.set_head(Some(first));
	conversation::save_conversation(app.writer.as_ref(), USER, &mut room).unwrap();

	let before = fetch(&app.turns, &id)["seq"].as_u64().unwrap_or(0);
	let body: ends::MessageBody =
		serde_json::from_value(json!({ "text": "one more thing" })).unwrap();
	let response = ends::post_message(
		State(app.clone()),
		Extension(claims()),
		Path(id.clone()),
		Json(body),
	)
	.await;
	assert_eq!(response.status(), StatusCode::ACCEPTED);
	let receipt: Value =
		serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
			.unwrap();
	assert_eq!(receipt["seq"].as_u64(), Some(before + 2), "{receipt}");

	// The log's own word: one message fact and one head fact, nothing else —
	// no second save, no system node, no receipt-fixing rewrite.
	let guard = spine.rlock();
	let facts: Vec<String> = guard
		.facts()
		.into_iter()
		.filter(|f| f.op.op.conversation() == id.as_str())
		.map(|f| match f.op.op {
			conversation::spine::Op::MessageAdded { .. } => "message".to_string(),
			conversation::spine::Op::MessageDropped { .. } => "dropped".to_string(),
			conversation::spine::Op::HeadMoved { .. } => "head".to_string(),
			conversation::spine::Op::MembersSet { .. } => "members".to_string(),
			conversation::spine::Op::TitleSet { .. } => "title".to_string(),
			conversation::spine::Op::EffortSet { .. } => "effort".to_string(),
			conversation::spine::Op::Seen { .. } => "seen".to_string(),
			conversation::spine::Op::ConversationDeleted { .. } => "deleted".to_string(),
		})
		.collect();
	drop(guard);
	assert_eq!(
		facts,
		vec!["message", "head", "message", "head"],
		"the birth's save and this one: each is a message and where it sits"
	);
	assert_eq!(
		receipt["seq"].as_u64(),
		Some(facts.len() as u64),
		"seq is the facts the conversation holds"
	);
	conversation::delete_conversation(None, USER, &id).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plain_openai_client_still_streams_sse_on_the_post() {
	// No `detach`: the POST body is the stream — OpenAI chunks, then
	// `[DONE]`. No caught_up, no named events, nothing else.
	let _keep_sender_alive = pings();
	let id = conversation::u32_to_proquint(0x5EED_0002);
	conversation::delete_conversation(None, USER, &id).ok();

	let (tx, rx) = mpsc::unbounded_channel::<Bytes>();
	let bodies: Bodies = Arc::new(Mutex::new(VecDeque::from([rx])));
	let app = rig(bodies, Arc::new(Semaphore::new(0))).await;

	// The whole script upfront: the body streams it back out.
	tx.send(text_delta("Hi")).unwrap();
	tx.send(text_delta(" there")).unwrap();
	tx.send(Bytes::from_static(DONE)).unwrap();
	drop(tx);

	let request = ChatRequest {
		messages: vec![Message::user("hello?")],
		tools: None,
		conversation: Some(id.clone()),
		anchor: None,
		detach: false,
		client_id: None,
		members: None,
		assistant: None,
		title: None,
		extra: serde_json::Map::new(),
	};
	let resp = proxy::chat_endpoint(
		State(app.clone()),
		Extension(claims()),
		ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST)),
		HeaderMap::new(),
		Json(request),
	)
	.await;
	assert_eq!(resp.status(), StatusCode::OK);
	assert_eq!(
		resp.headers().get(header::CONTENT_TYPE).unwrap(),
		"text/event-stream"
	);
	let body = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
	let body = String::from_utf8(body.to_vec()).unwrap();
	assert_eq!(
		body,
		"data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n\
		 data: {\"choices\":[{\"delta\":{\"content\":\" there\"}}]}\n\n\
		 data: [DONE]\n\n"
	);

	// And the box owns the result like any other turn.
	let mut seq = 0u64;
	let v = view_when(&app.turns, &id, &mut seq, "the settled plain turn", |v| {
		v["pending"].is_null() && v["messages"].as_array().unwrap().len() == 2
	})
	.await;
	assert_eq!(v["messages"][1]["content"], "Hi there");
}
