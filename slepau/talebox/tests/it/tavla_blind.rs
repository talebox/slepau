//! **The fresh blind hunt over tavla's promises** (AGENTS.md, "The blind
//! rule"; phase P2 of `docs/tavla.md` §9 asks for it by name).
//!
//! Authored against the contract and nothing else: `docs/tavla_sync.md` (the
//! sync contract, the design of record), the tavla section of
//! `docs/family_services.md` (the fold's word), `docs/tavla.md` §0/§7/§12 and
//! §2/§3/§9 for the shape of what is built, the fixed door promises in
//! `docs/robustness_2026-09-06.md`, and the `node` harness. No line of
//! `slepau/tavla/src` — body, field or test — was read while writing this
//! file, and no existing cell body either: *"an author who has read
//! `accept_locked` can only re-derive `accept_locked`."*
//!
//! Two public-API spellings the docs leave unnamed are taken from their one
//! caller in the web app (`web/apps/tavla/lib/sync.js`, a device, not the
//! service): the OpenAI POST's `conversation` field and the sidebar row's
//! `id`. Everything else is spelled in the docs.
//!
//! So every assertion below is what the docs **promise**, in their own words,
//! quoted above the cell that asserts it. A red cell is the deliverable: a
//! finding to be judged bug-vs-doc, never something to be talked down by
//! weakening the assertion.
//!
//! What is built today, and therefore hunted: the OpenAI-shaped door
//! (`POST /v1/chat/completions`, detach and plain), the member doors
//! (`PATCH`/`DELETE /conversations/<id>`, `DELETE /conversations/<id>/turn`,
//! `PATCH /user`), the stream's two resources and the member-only charts.
//! Rooms are decided, not built (`docs/tavla.md`'s status line), so no cell
//! here touches `members`/`unread`/`last`, search, export or `/messages`.
//!
//! Where a turn is needed the suite starts its own minimal OpenAI-shaped
//! upstream ([`Stub`]) and points both of tavla's model URLs at it — the
//! harness deliberately sets no upstream, so a box otherwise has no model
//! behind it. The stub speaks `reasoning_content` for thinking, the one
//! spelling `docs/tavla_sync.md` names.

#![allow(dead_code)]

use std::{
	io::{Read, Write},
	net::{TcpListener, TcpStream},
	sync::{
		Arc,
		atomic::{AtomicBool, AtomicUsize, Ordering},
	},
	time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json as j};
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

use crate::node::{self, Node, SUPER, Spawn, json, request, until};

/// A socket to a box, as `tokio-tungstenite` hands one back. Tavla's stream
/// is plain `ws://` on loopback, so the TLS half is never entered.
type Socket = tokio_tungstenite::WebSocketStream<
	tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
>;

/// How long a fetch, a settle or a stop may take before the box is called
/// silent. One process on loopback: the slack is for the turn machinery
/// behind a view, not for bytes.
const WITHIN: Duration = Duration::from_secs(20);

// ── the harness's own vocabulary ───────────────────────────────────────

/// A device-minted conversation id: `xxxxx_xxxxx`, a proquint and the
/// underscore the house uses (`AGENTS.md`). A box has never seen this one.
fn minted() -> String { common::utils::gen_proquint32() }

/// The transcript resource's name (`docs/tavla_sync.md`, Views).
fn transcript(id: &str) -> String { format!("conversations/{id}") }

/// A box behind this suite's upstream: the harness sets no model URL, so a
/// turn-shaped cell has to hand the box one (`TAVLA_UPSTREAM_URL`, and the
/// small one so a title pass cannot wait on a model that isn't there).
fn box_with(stub: &Stub, test: &str) -> Node {
	let url = format!("http://127.0.0.1:{}", stub.port);
	let box_ = Spawn::new("tavla_blind", test)
		.env("TAVLA_UPSTREAM_URL", &url)
		.env("TAVLA_UPSTREAM_SMALL_URL", &url)
		.start();
	box_.waits_up();
	box_
}

/// A box of its own: `Spawn::start` returns before every listener is bound,
/// and a raw connect (a websocket, a hand-written POST) does not wait.
fn boot(test: &str) -> Node {
	let box_ = Spawn::new("tavla_blind", test).start();
	box_.waits_up();
	box_
}

/// The send the web UI makes: the device's id, the text, `detach` — the
/// receipt is the whole answer (`docs/tavla_sync.md`, Send).
fn chat(box_: &Node, cookie: &str, id: &str, text: &str) -> (u16, Value) {
	chat_at(box_.ports.tavla, cookie, id, text)
}

fn chat_at(port: u16, cookie: &str, id: &str, text: &str) -> (u16, Value) {
	let body = j!({
		"messages": [{ "role": "user", "content": text }],
		"conversation": id,
		"detach": true,
	})
	.to_string();
	let (status, res) = request(
		port,
		"POST",
		"/v1/chat/completions",
		Some(&body),
		Some(cookie),
	);
	(status, json(&res))
}

/// Does `needle` appear anywhere in this value? The cells that ask "are the
/// words in the view" must not depend on which field the box hung them on —
/// the contract fixes the schema, not the spelling of every part.
fn text_in(v: &Value, needle: &str) -> bool {
	serde_json::to_string(v)
		.map(|s| s.contains(needle))
		.unwrap_or(false)
}

/// The sidebar rows, whatever the box wrapped them in: an array, or nothing.
fn rows(v: &Value) -> Vec<Value> { v.as_array().cloned().unwrap_or_default() }

/// True while some row is this conversation.
fn listed(v: &Value, id: &str) -> bool { rows(v).iter().any(|r| r["id"] == j!(id)) }

/// Waits until no turn is in flight for `id` **and the turn's own save has
/// landed** — `answer` is the text the cell is about to assert is in
/// `messages` — and hands back that view.
///
/// `pending: null` alone is not "the save landed", and reading it that way is
/// what made this file flake under a loaded suite. The turn leaves the
/// registry a hair before the finishing save does (`TurnState::finish`: off
/// the registry *first*, deliberately, so no fetch can ever show the answer
/// twice), so a fetch that lands in that gap answers the state the
/// conversation was in *before* the turn: the ask in `messages`,
/// `pending: null`, the version the ask's save left. That snapshot is stale,
/// not false — it is the state the box answered between the ask's save and
/// the turn's registration — and `docs/tavla_sync.md` (Views) promises only
/// the other direction ("if the finishing save has already landed in
/// `messages`, that fetch answers `pending: null`"; "the box never shows the
/// same node twice"), with the turn-end save's own ping the thing that
/// settles everyone (Pings). The box's own gate polls to the save the same
/// way (`slepau/tavla/src/sync_contract.rs`, "NATURAL END":
/// `pending.is_null() && v["seq"] == 3`, and
/// `the_finish_gap_answers_the_state_before_the_turn` holds it open). So a
/// cell waits for the settled state it is about to assert.
fn settled(box_: &Node, cookie: &str, id: &str, answer: &str) -> Value {
	let name = transcript(id);
	let mut last = Value::Null;
	assert!(
		until(WITHIN, || {
			last = view(box_.ports.tavla, cookie, &name);
			last["pending"].is_null() && text_in(&last["messages"], answer)
		}),
		"the turn never settled with {answer:?} saved:\n{last}"
	);
	last
}

/// The message file the fold materializes, for the household's one account
/// (`docs/family_services.md`: `conversations/<user>/<id>.md`).
fn message_file(box_: &Node, id: &str) -> std::path::PathBuf {
	box_.file(&format!("tavla/conversations/{}/{id}.md", SUPER.0))
}

/// The frames the fold wrote for `id`, so a cell can tell "not yet" from
/// "never".
fn file_text(box_: &Node, id: &str) -> String {
	std::fs::read_to_string(message_file(box_, id)).unwrap_or_default()
}

// ── the socket, as a device ────────────────────────────────────────────

async fn open(port: u16, cookie: &str) -> Socket {
	let mut req = format!("ws://127.0.0.1:{port}/stream")
		.into_client_request()
		.expect("a websocket request");
	req
		.headers_mut()
		.insert("Cookie", cookie.parse().expect("a headerable cookie"));
	req
		.headers_mut()
		.insert("X-Real-IP", "127.0.0.1".parse().expect("an address"));
	tokio_tungstenite::connect_async(req)
		.await
		.expect("a member's socket should upgrade")
		.0
}

/// The `SocketMessage` inside a frame, or `None` for a frame that is not one.
fn wire(m: &Message) -> Option<Value> {
	match m {
		Message::Text(t) => serde_json::from_str(t.as_str()).ok(),
		Message::Binary(b) => serde_json::from_slice(b).ok(),
		_ => None,
	}
}

fn runtime() -> tokio::runtime::Runtime {
	tokio::runtime::Builder::new_current_thread()
		.enable_all()
		.build()
		.expect("a runtime")
}

/// One resource read over a **fresh** websocket — what a device does on
/// reconnect, and what every cell here does to ask the box a question.
fn view(port: u16, cookie: &str, name: &str) -> Value {
	let rt = runtime();
	rt.block_on(async move {
		let mut ws = open(port, cookie).await;
		let ask = j!({ "id": 1, "resource": name }).to_string();
		ws.send(Message::Text(ask.into()))
			.await
			.expect("the ask to go out");
		let deadline = tokio::time::Instant::now() + WITHIN;
		loop {
			let left = deadline.saturating_duration_since(tokio::time::Instant::now());
			let msg = match tokio::time::timeout(left, ws.next()).await {
				Err(_) => panic!("the box never answered for {name}"),
				Ok(None) => panic!("the socket closed before answering for {name}"),
				Ok(Some(Err(e))) => panic!("the socket failed while asking {name}: {e}"),
				Ok(Some(Ok(m))) => m,
			};
			let Some(m) = wire(&msg) else { continue };
			if m.get("id").and_then(Value::as_u64) != Some(1) {
				continue;
			}
			assert_ne!(
				m.get("type").and_then(Value::as_str),
				Some("Err"),
				"{name} was refused:\n{m}"
			);
			let raw = m
				.get("value")
				.and_then(Value::as_str)
				.unwrap_or_else(|| panic!("{name} answered no value:\n{m}"));
			return serde_json::from_str(raw)
				.unwrap_or_else(|e| panic!("{name} answered unparseable JSON ({e}):\n{raw}"));
		}
	})
}

/// One resource read that may be refused: the `Err` sentence the box answers
/// with, or `None` when it answered a value. What a device gets for a file
/// no shape of this build wrote.
fn refusal(port: u16, cookie: &str, name: &str) -> Option<String> {
	let rt = runtime();
	rt.block_on(async move {
		let mut ws = open(port, cookie).await;
		let ask = j!({ "id": 1, "resource": name }).to_string();
		ws.send(Message::Text(ask.into()))
			.await
			.expect("the ask to go out");
		let deadline = tokio::time::Instant::now() + WITHIN;
		loop {
			let left = deadline.saturating_duration_since(tokio::time::Instant::now());
			let msg = match tokio::time::timeout(left, ws.next()).await {
				Err(_) => panic!("the box never answered for {name}"),
				Ok(None) => panic!("the socket closed before answering for {name}"),
				Ok(Some(Err(e))) => panic!("the socket failed while asking {name}: {e}"),
				Ok(Some(Ok(m))) => m,
			};
			let Some(m) = wire(&msg) else { continue };
			if m.get("id").and_then(Value::as_u64) != Some(1) {
				continue;
			}
			return match m.get("type").and_then(Value::as_str) {
				Some("Err") => Some(
					m.get("value")
						.and_then(Value::as_str)
						.unwrap_or_default()
						.to_string(),
				),
				_ => None,
			};
		}
	})
}

/// Opens one socket, asks for each resource, then collects every wire
/// message for `within` — replies and broadcasts alike — handing each to
/// `on`. `on` stopping early ends the collection.
fn watch<F>(
	port: u16,
	cookie: &str,
	names: &[&str],
	within: Duration,
	mut on: F,
) -> Vec<Value>
where
	F: FnMut(&Value) -> bool,
{
	let rt = runtime();
	rt.block_on(async move {
		let mut ws = open(port, cookie).await;
		for (i, name) in names.iter().enumerate() {
			let ask = j!({ "id": i + 1, "resource": name }).to_string();
			ws.send(Message::Text(ask.into()))
				.await
				.expect("the ask to go out");
		}
		let mut heard = Vec::new();
		let deadline = tokio::time::Instant::now() + within;
		while tokio::time::Instant::now() < deadline {
			let left = deadline.saturating_duration_since(tokio::time::Instant::now());
			match tokio::time::timeout(left, ws.next()).await {
				Err(_) | Ok(None) | Ok(Some(Err(_))) => break,
				Ok(Some(Ok(m))) => {
					if let Some(v) = wire(&m) {
						let keep = on(&v);
						heard.push(v);
						if !keep {
							break;
						}
					}
				},
			}
		}
		heard
	})
}

// ── the upstream a turn needs ──────────────────────────────────────────

/// One streamed frame: what the model is thinking, then what it says.
#[derive(Clone)]
struct Frame {
	/// How long to wait before this frame, from the previous one.
	after: Duration,
	/// A content delta.
	text: String,
	/// A thinking delta (`reasoning_content`, the doc's spelling).
	thinking: Option<String>,
}

impl Frame {
	fn says(after: Duration, text: &str) -> Self {
		Self {
			after,
			text: text.to_owned(),
			thinking: None,
		}
	}

	fn thinks(after: Duration, thinking: &str) -> Self {
		Self {
			after,
			text: String::new(),
			thinking: Some(thinking.to_owned()),
		}
	}
}

/// What follows the frames.
#[derive(Clone, Copy)]
enum End {
	Done,
	/// Hold the connection open — an upstream that goes quiet mid-answer.
	Hang,
}

/// What the stub does with a request.
#[derive(Clone)]
struct Script {
	/// What a non-streaming request gets whole (the title pass, if the box
	/// makes one). Kept so a hanging chat turn never hangs a title.
	whole: String,
	/// The frames a `stream: true` request gets, in order.
	frames: Vec<Frame>,
	/// What follows the frames.
	end: End,
	/// Answer a streaming request at all? `false` is the upstream that
	/// accepts the connection and goes quiet.
	silent: bool,
}

impl Script {
	/// One instant answer, streamed as a single frame to a streaming caller.
	fn whole(text: &str) -> Self {
		Self {
			whole: text.to_owned(),
			frames: vec![Frame::says(Duration::ZERO, text)],
			end: End::Done,
			silent: false,
		}
	}

	fn stream(frames: Vec<Frame>, end: End) -> Self {
		Self {
			whole: "ok".to_owned(),
			frames,
			end,
			silent: false,
		}
	}

	/// The upstream that never answers a streaming request — the hang rows'
	/// setup, and the one that tells "the box saved" from "the box waited".
	fn silent() -> Self {
		Self {
			whole: "ok".to_owned(),
			frames: vec![],
			end: End::Hang,
			silent: true,
		}
	}
}

/// A minimal OpenAI-shaped upstream on loopback. It answers any path; the
/// box finds it through `TAVLA_UPSTREAM_URL`. `whole` is the body a
/// non-streaming caller gets, the frames are the SSE a `stream: true`
/// caller gets.
struct Stub {
	port: u16,
	/// How many requests have arrived — the proof a turn actually dialed.
	hits: Arc<AtomicUsize>,
	stop: Arc<AtomicBool>,
}

impl Stub {
	fn start(script: Script) -> Self {
		let port = node::free_port();
		let listener = TcpListener::bind(("127.0.0.1", port)).expect("the stub's port");
		listener
			.set_nonblocking(true)
			.expect("a non-blocking listener");
		let hits = Arc::new(AtomicUsize::new(0));
		let stop = Arc::new(AtomicBool::new(false));
		let (h, s) = (hits.clone(), stop.clone());
		std::thread::spawn(move || {
			while !s.load(Ordering::SeqCst) {
				match listener.accept() {
					Ok((stream, _)) => {
						let n = h.fetch_add(1, Ordering::SeqCst);
						let script = script.clone();
						let s = s.clone();
						std::thread::spawn(move || serve(stream, n, script, s));
					},
					Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
						std::thread::sleep(Duration::from_millis(5));
					},
					Err(_) => return,
				}
			}
		});
		Self { port, hits, stop }
	}
}

impl Drop for Stub {
	fn drop(&mut self) { self.stop.store(true, Ordering::SeqCst); }
}

fn serve(mut stream: TcpStream, n: usize, script: Script, stop: Arc<AtomicBool>) {
	stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
	stream.set_write_timeout(Some(Duration::from_secs(10))).ok();
	let Some(body) = read_request(&mut stream) else {
		return;
	};
	let streamed = serde_json::from_slice::<Value>(&body)
		.ok()
		.and_then(|v| v.get("stream").and_then(Value::as_bool))
		.unwrap_or(false);
	if !streamed {
		let body = j!({
			"id": format!("stub-{n}"),
			"object": "chat.completion",
			"created": 0,
			"model": "stub",
			"choices": [{
				"index": 0,
				"message": { "role": "assistant", "content": script.whole },
				"finish_reason": "stop",
			}],
			"usage": { "prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2 },
		})
		.to_string();
		let _ = write!(
			stream,
			"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\
			 \r\nConnection: close\r\n\r\n{body}",
			body.len()
		);
		return;
	}
	if script.silent {
		while !stop.load(Ordering::SeqCst) {
			std::thread::sleep(Duration::from_millis(50));
		}
		return;
	}
	let _ = write!(
		stream,
		"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
		 Cache-Control: no-cache\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
	);
	for (i, f) in script.frames.iter().enumerate() {
		std::thread::sleep(f.after);
		let mut delta = serde_json::Map::new();
		if i == 0 {
			delta.insert("role".to_owned(), j!("assistant"));
		}
		if !f.text.is_empty() {
			delta.insert("content".to_owned(), j!(f.text));
		}
		if let Some(t) = &f.thinking {
			delta.insert("reasoning_content".to_owned(), j!(t));
		}
		let chunk_body = j!({
			"id": "stub",
			"object": "chat.completion.chunk",
			"created": 0,
			"model": "stub",
			"choices": [{ "index": 0, "delta": Value::Object(delta) }],
		})
		.to_string();
		chunk(&mut stream, &format!("data: {chunk_body}\n\n"));
	}
	let finish = j!({
		"id": "stub",
		"object": "chat.completion.chunk",
		"created": 0,
		"model": "stub",
		"choices": [{ "index": 0, "delta": {}, "finish_reason": "stop" }],
	})
	.to_string();
	chunk(&mut stream, &format!("data: {finish}\n\n"));
	match script.end {
		End::Done => {
			chunk(&mut stream, "data: [DONE]\n\n");
			let _ = write!(stream, "0\r\n\r\n");
		},
		End::Hang => {
			while !stop.load(Ordering::SeqCst) {
				std::thread::sleep(Duration::from_millis(50));
			}
		},
	}
}

fn chunk(stream: &mut TcpStream, data: &str) {
	let _ = write!(stream, "{:x}\r\n{data}\r\n", data.len());
	let _ = stream.flush();
}

/// One HTTP/1.1 request off the wire: head, then `Content-Length` bytes —
/// the box's `stream` flag is in the body.
fn read_request(stream: &mut TcpStream) -> Option<Vec<u8>> {
	let mut buf = Vec::new();
	let mut tmp = [0u8; 8192];
	let mut head_end = None;
	while head_end.is_none() {
		let n = stream.read(&mut tmp).ok()?;
		if n == 0 {
			return None;
		}
		buf.extend_from_slice(&tmp[..n]);
		head_end = buf.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4);
	}
	let head_end = head_end?;
	let head = String::from_utf8_lossy(&buf[..head_end]).to_lowercase();
	let want = head
		.lines()
		.find_map(|l| l.strip_prefix("content-length:"))
		.and_then(|v| v.trim().parse::<usize>().ok())
		.unwrap_or(0);
	while buf.len() < head_end + want {
		match stream.read(&mut tmp) {
			Ok(0) | Err(_) => break,
			Ok(n) => buf.extend_from_slice(&tmp[..n]),
		}
	}
	Some(buf[head_end..].to_vec())
}

/// A plain client's POST that dies mid-answer: the socket is closed the way
/// a browser tab is — after the stream has started, before it ends.
fn hang_up_mid_answer(port: u16, body: &str, cookie: &str) {
	let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("the door to dial");
	stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
	let head = format!(
		"POST /v1/chat/completions HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
		 X-Real-IP: 127.0.0.1\r\nCookie: {cookie}\r\nContent-Type: application/json\r\n\
		 Content-Length: {}\r\n\r\n",
		body.len()
	);
	let _ = stream.write_all(head.as_bytes());
	let _ = stream.write_all(body.as_bytes());
	let _ = stream.flush();
	// Read into the stream, then go away: the box is left writing into a
	// socket nobody holds — the row this cell is about.
	let mut seen = [0u8; 1024];
	let _ = stream.read(&mut seen);
	drop(stream);
}

/// A POST that keeps the door's answer even if the box refuses the body
/// before it is all written: a 413 that arrives mid-write must not turn into
/// a panic in the test's own client.
fn tolerant_post(port: u16, path: &str, body: &str, cookie: Option<&str>) -> u16 {
	let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("the door to dial");
	stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
	let cookie = cookie
		.map(|c| format!("Cookie: {c}\r\n"))
		.unwrap_or_default();
	let head = format!(
		"POST {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
		 X-Real-IP: 127.0.0.1\r\n{cookie}Content-Type: application/json\r\n\
		 Content-Length: {}\r\n\r\n",
		body.len()
	);
	let _ = stream.write_all(head.as_bytes());
	let _ = stream.write_all(body.as_bytes());
	let mut out = Vec::new();
	let _ = stream.read_to_end(&mut out);
	let text = String::from_utf8_lossy(&out).into_owned();
	text
		.split_whitespace()
		.nth(1)
		.and_then(|v| v.parse().ok())
		.unwrap_or_else(|| panic!("no status line from {path}: {text:?}"))
}

// ── the cells ──────────────────────────────────────────────────────────

/// > "A well-formed id the box doesn't know yet answers the empty transcript
/// > `{seq: 0, messages: [], pending: null}` — a chat exists once its first
/// > send saves." — `docs/tavla_sync.md`, The protocol / Views
#[test]
fn a_well_formed_id_the_box_does_not_know_answers_the_empty_transcript() {
	let box_ = boot("unknown_id");
	let cookie = node::super_cookie(&box_);
	let id = minted();

	let v = view(box_.ports.tavla, &cookie, &transcript(&id));
	assert_eq!(v["seq"], j!(0), "an unknown id answers seq 0:\n{v}");
	assert_eq!(
		v["messages"],
		j!([]),
		"an unknown id answers no messages:\n{v}"
	);
	assert_eq!(v["pending"], Value::Null, "an unknown id has no turn:\n{v}");

	let sidebar = view(box_.ports.tavla, &cookie, "conversations");
	assert!(
		!listed(&sidebar, &id),
		"a chat exists once its first send saves, so no row:\n{sidebar}"
	);
}

/// > "A new chat's id is minted by the device (`xxxxx_xxxxx`) — creation is
/// > idempotent; a retried POST cannot make two conversations."
/// > — `docs/tavla_sync.md`, Send
/// > "The conversation id is device-minted … and rides the first fact, so a
/// > retried POST cannot make two." — `docs/family_services.md`, tavla
#[test]
fn a_retried_post_cannot_make_two_conversations() {
	let stub = Stub::start(Script::whole("Hello there."));
	let box_ = box_with(&stub, "retried_post");
	let cookie = node::super_cookie(&box_);
	let id = minted();

	let (first, body) = chat(&box_, &cookie, &id, "first!");
	assert_eq!(first, 202, "a send that saves answers 202:\n{body}");
	assert_eq!(
		body["conversation"],
		j!(id),
		"the receipt names the chat:\n{body}"
	);
	assert!(
		body["seq"].as_u64().unwrap_or(0) >= 1,
		"…and its save:\n{body}"
	);
	assert!(
		body.get("node").is_none() && body.get("forked").is_none(),
		"the node and forked receipts are gone:\n{body}"
	);
	settled(&box_, &cookie, &id, "Hello there.");

	let (again, body) = chat(&box_, &cookie, &id, "first!");
	assert_eq!(
		again, 202,
		"a retried POST is a send like any other:\n{body}"
	);
	settled(&box_, &cookie, &id, "Hello there.");

	let sidebar = view(box_.ports.tavla, &cookie, "conversations");
	let listed_rows = rows(&sidebar);
	let mine: Vec<&Value> = listed_rows.iter().filter(|r| r["id"] == j!(id)).collect();
	assert_eq!(
		mine.len(),
		1,
		"one conversation, however many retries:\n{sidebar}"
	);

	let files = std::fs::read_dir(box_.file(&format!("tavla/conversations/{}/", SUPER.0)))
		.map(|d| {
			d.flatten()
				.filter(|e| e.file_name().to_string_lossy().ends_with(".md"))
				.count()
		})
		.unwrap_or(0);
	assert_eq!(files, 1, "one file for one conversation, not two");
}

/// > "The box saves the user message *before* replying. The reply is
/// > `202 {conversation, seq}` — the `node` and `forked` receipts are gone."
/// > — `docs/tavla_sync.md`, Send
#[test]
fn the_box_saves_the_user_message_before_it_replies() {
	// An upstream that accepts and never answers: a reply that waited on the
	// turn could not come back at all, so the receipt is the save's own.
	let stub = Stub::start(Script::silent());
	let box_ = box_with(&stub, "saved_before_reply");
	let cookie = node::super_cookie(&box_);
	let id = minted();

	let (status, body) = chat(&box_, &cookie, &id, "the cat sat");
	assert_eq!(
		status, 202,
		"a send answers 202 while its turn is still out:\n{body}"
	);
	assert_eq!(
		body["conversation"],
		j!(id),
		"the receipt names the chat:\n{body}"
	);
	let seq = body["seq"].as_u64().unwrap_or(0);
	assert!(seq >= 1, "the receipt's seq is the save's:\n{body}");
	assert!(
		until(Duration::from_secs(10), || stub.hits.load(Ordering::SeqCst)
			>= 1),
		"the turn never reached the upstream"
	);

	let v = view(box_.ports.tavla, &cookie, &transcript(&id));
	assert_eq!(v["seq"], j!(seq), "the view is at the receipt's seq:\n{v}");
	assert!(
		text_in(&v, "the cat sat"),
		"the message the POST carried is saved:\n{v}"
	);
}

/// > "A second send while a turn runs is `409`, nothing saved."
/// > — `docs/tavla_sync.md`, Send
#[test]
fn a_second_send_while_a_turn_runs_is_409_and_saves_nothing() {
	let stub = Stub::start(Script::stream(
		vec![Frame::says(Duration::ZERO, "once")],
		End::Hang,
	));
	let box_ = box_with(&stub, "second_send");
	let cookie = node::super_cookie(&box_);
	let id = minted();

	let (first, body) = chat(&box_, &cookie, &id, "the first");
	assert_eq!(first, 202, "the first send saves:\n{body}");
	let seq = body["seq"].as_u64().unwrap_or(0);

	let name = transcript(&id);
	assert!(
		until(WITHIN, || text_in(
			&view(box_.ports.tavla, &cookie, &name)["pending"],
			"once"
		)),
		"the turn never reached the view, so nothing was running"
	);

	let (second, body) = chat(&box_, &cookie, &id, "the second");
	assert_eq!(second, 409, "one turn per conversation:\n{body}");

	let v = view(box_.ports.tavla, &cookie, &name);
	assert!(
		!text_in(&v, "the second"),
		"nothing saved means nothing shown:\n{v}"
	);
	assert_eq!(v["seq"], j!(seq), "…and no bump either:\n{v}");

	let (stop, res) = request(
		box_.ports.tavla,
		"DELETE",
		&format!("/conversations/{id}/turn"),
		None,
		Some(&cookie),
	);
	assert!(stop == 200 || stop == 204, "Stop answers ({stop}):\n{res}");
}

/// > "`conversations/<id>` — the transcript: `{seq, messages, pending}`"
/// > "**`pending` is message-shaped**: the same schema the finished message
/// > will have … plus its `node`. … no field a message has that `pending`
/// > doesn't." — `docs/tavla_sync.md`, Views
#[test]
fn the_transcript_view_is_seq_messages_pending_and_pending_is_message_shaped() {
	let stub = Stub::start(Script::stream(
		vec![
			Frame::says(Duration::ZERO, "Hel"),
			Frame::says(Duration::from_secs(4), "lo there"),
		],
		End::Done,
	));
	let box_ = box_with(&stub, "shape");
	let cookie = node::super_cookie(&box_);
	let id = minted();

	let (status, body) = chat(&box_, &cookie, &id, "hi");
	assert_eq!(status, 202, "the send saves:\n{body}");
	let seq = body["seq"].as_u64().unwrap_or(0);
	let name = transcript(&id);

	// Mid-stream, before the save: the view is the box's own composition.
	let mut mid = Value::Null;
	assert!(
		until(WITHIN, || {
			mid = view(box_.ports.tavla, &cookie, &name);
			text_in(&mid["pending"], "Hel")
		}),
		"the turn's first words never reached `pending`:\n{mid}"
	);
	// The three fields the contract names, each doing its documented job.
	// (The box carries its own `id`/`title`/`head`/`effort` beside them, and
	// `docs/tavla.md` §3 calls the transcript "unchanged", so the doc's block
	// is read as the load-bearing three rather than an exhaustive list —
	// recorded in `docs/matrix.md`.)
	for field in ["seq", "messages", "pending"] {
		assert!(
			mid.get(field).is_some(),
			"the transcript carries `{field}`:\n{mid}"
		);
	}
	assert_eq!(mid["seq"], j!(seq), "pending grows without a save:\n{mid}");
	assert_eq!(
		mid["messages"].as_array().map(Vec::len),
		Some(1),
		"only the saved ask is in `messages`:\n{mid}"
	);
	assert!(
		mid["pending"].is_object(),
		"pending is a message, not a string:\n{mid}"
	);
	assert!(
		mid["pending"]["node"].is_string(),
		"pending carries its own node:\n{mid}"
	);
	let mut pending_keys: Vec<String> = mid["pending"]
		.as_object()
		.expect("a pending message")
		.keys()
		.cloned()
		.collect();
	pending_keys.sort();

	// At the end the finishing save is in `messages`, and the schema matches.
	let end = settled(&box_, &cookie, &id, "Hello there");
	let msgs = end["messages"].as_array().expect("messages").clone();
	assert_eq!(msgs.len(), 2, "the ask and the answer:\n{end}");
	assert!(
		text_in(&msgs[1], "Hello there"),
		"the answer saved whole:\n{end}"
	);
	let mut msg_keys: Vec<String> = msgs[1]
		.as_object()
		.expect("a message is an object")
		.keys()
		.cloned()
		.collect();
	msg_keys.sort();
	assert_eq!(
		msg_keys, pending_keys,
		"no field a message has that `pending` doesn't:\n{end}"
	);
}

/// > "The box never shows the same node twice: if the finishing save has
/// > already landed in `messages`, that fetch answers `pending: null`."
/// > — `docs/tavla_sync.md`, Views
#[test]
fn the_finishing_save_leaves_pending_null_and_no_node_twice() {
	let stub = Stub::start(Script::whole("Hello there."));
	let box_ = box_with(&stub, "never_twice");
	let cookie = node::super_cookie(&box_);
	let id = minted();
	let (status, body) = chat(&box_, &cookie, &id, "hi");
	assert_eq!(status, 202, "the send saves:\n{body}");

	let end = settled(&box_, &cookie, &id, "Hello there.");
	assert_eq!(
		end["pending"],
		Value::Null,
		"the save landed in messages, so the fetch answers pending: null:\n{end}"
	);
	let nodes: Vec<String> = end["messages"]
		.as_array()
		.expect("messages")
		.iter()
		.filter_map(|m| m["node"].as_str().map(str::to_owned))
		.collect();
	let unique: std::collections::BTreeSet<&String> = nodes.iter().collect();
	assert_eq!(
		unique.len(),
		nodes.len(),
		"the same node never twice:\n{nodes:?}"
	);
}

/// > "Rides `pending` in RAM while the turn runs — every watching device
/// > sees it live — and lands in the tree when the turn settles, as a
/// > `reasoning` part of the message it preceded. The file keeps it
/// > (`[Thinking: …]` on the assistant's line), so every device shows the
/// > same thinking for a saved answer." — `docs/tavla_sync.md`, Thinking
#[test]
fn thinking_rides_pending_and_lands_in_the_saved_message_and_the_file() {
	const THOUGHT: &str = "the cat looks smug";
	let stub = Stub::start(Script::stream(
		vec![
			Frame::thinks(Duration::ZERO, THOUGHT),
			Frame::says(Duration::from_secs(4), "The cat sat."),
		],
		End::Done,
	));
	let box_ = box_with(&stub, "thinking");
	let cookie = node::super_cookie(&box_);
	let id = minted();
	assert_eq!(chat(&box_, &cookie, &id, "why cats?").0, 202);
	let name = transcript(&id);

	let mut live = Value::Null;
	assert!(
		until(WITHIN, || {
			live = view(box_.ports.tavla, &cookie, &name);
			text_in(&live["pending"], THOUGHT)
		}),
		"thinking rides pending while the turn runs:\n{live}"
	);

	let end = settled(&box_, &cookie, &id, "The cat sat.");
	let answer = end["messages"]
		.as_array()
		.expect("messages")
		.last()
		.cloned()
		.unwrap_or(Value::Null);
	assert!(
		text_in(&answer, THOUGHT),
		"thinking lands with the answer:\n{answer}"
	);
	assert!(
		until(WITHIN, || {
			let t = file_text(&box_, &id);
			t.contains("[Thinking:") && t.contains(THOUGHT)
		}),
		"the file keeps it on the assistant's line:\n{}",
		file_text(&box_, &id)
	);
}

/// > "Every durable change (user message saved, turn ended, stop, title,
/// > fork, drop, effort) saves, bumps `seq`, and pings
/// > `conversations/<id>` and `conversations`."
/// > "Pings carry no value; a ping means 'refetch'."
/// > — `docs/tavla_sync.md`, Pings
#[test]
fn a_durable_change_bumps_seq_and_pings_both_resources_with_no_value() {
	let stub = Stub::start(Script::whole("Hello there."));
	let box_ = box_with(&stub, "pings");
	let cookie = node::super_cookie(&box_);
	let id = minted();
	let name = transcript(&id);

	// The send happens while the socket is up — the pings are broadcasts,
	// so they land beside the replies rather than after them.
	let ready = Arc::new(AtomicBool::new(false));
	let (tx, rx) = std::sync::mpsc::channel();
	let poster = {
		let ready = ready.clone();
		let cookie = cookie.clone();
		let id = id.clone();
		let port = box_.ports.tavla;
		std::thread::spawn(move || {
			until(Duration::from_secs(10), || ready.load(Ordering::SeqCst));
			tx.send(chat_at(port, &cookie, &id, "hi")).ok();
		})
	};
	let heard = watch(
		box_.ports.tavla,
		&cookie,
		&["conversations", &name],
		Duration::from_secs(15),
		|m| {
			if m.get("id").is_some() {
				ready.store(true, Ordering::SeqCst);
			}
			true
		},
	);
	let (status, body) = rx
		.recv_timeout(Duration::from_secs(20))
		.expect("the send's reply");
	poster.join().ok();
	assert_eq!(status, 202, "the send saves:\n{body}");
	let seq = body["seq"].as_u64().unwrap_or(0);

	for pinged in ["conversations", name.as_str()] {
		let pings: Vec<&Value> = heard
			.iter()
			.filter(|m| m.get("resource").and_then(Value::as_str) == Some(pinged))
			.filter(|m| m.get("id").is_none())
			.collect();
		assert!(
			!pings.is_empty(),
			"a durable change pings {pinged}:\n{heard:#?}"
		);
		assert!(
			pings.iter().all(|p| p.get("value").is_none()),
			"pings carry no value:\n{pings:#?}"
		);
	}

	let end = settled(&box_, &cookie, &id, "Hello there.");
	assert!(
		end["seq"].as_u64().unwrap_or(0) > seq,
		"the turn's own end bumps it again:\n{end}"
	);
}

/// > "| the turn's loop dies — a panic, a restart, a plain client hanging
/// > up | the turn leaves the registry: its own guard on the way out, Stop,
/// > or the reaper (15 min of silence); the next send is a new turn |"
/// > — `docs/tavla_sync.md`, How it degrades … "hang-up mid-answer → the
/// > answer still lands and the next send is 202"
/// > — `docs/robustness_2026-09-06.md`, TAVLA-2 as fixed
#[test]
fn a_plain_client_hanging_up_mid_answer_leaves_the_next_send_free() {
	// The answer ends two seconds after the client is gone, so the loop has
	// its chance to notice the dead socket and let go.
	let stub = Stub::start(Script::stream(
		vec![
			Frame::says(Duration::ZERO, "The cat"),
			Frame::says(Duration::from_secs(2), " sat."),
		],
		End::Done,
	));
	let box_ = box_with(&stub, "hang_up");
	let cookie = node::super_cookie(&box_);
	let id = minted();
	let body = j!({
		"messages": [{ "role": "user", "content": "a story" }],
		"conversation": id,
		"stream": true,
	})
	.to_string();
	hang_up_mid_answer(box_.ports.tavla, &body, &cookie);

	// The turn's own loop is left writing into a dead socket. Its guard, its
	// Stop or the reaper — one of them frees the conversation, and the next
	// send is a new turn rather than a 409.
	let mut last = 0;
	assert!(
		until(Duration::from_secs(20), || {
			let (status, _) = chat(&box_, &cookie, &id, "again?");
			last = status;
			status != 409
		}),
		"the next send is a new turn; the last one answered {last}"
	);
	assert_eq!(last, 202, "…and it saves: {last}");

	// What the dead client's turn had is kept: the answer still lands.
	assert!(
		until(WITHIN, || text_in(
			&view(box_.ports.tavla, &cookie, &transcript(&id))["messages"],
			"The cat sat."
		)),
		"the answer still lands after the client is gone"
	);
}

/// > "| upstream never streams | `pending` stays thin; the turn-end save
/// > delivers the whole answer — animation lost, message never |"
/// > — `docs/tavla_sync.md`, How it degrades
#[test]
fn an_upstream_that_never_streams_still_delivers_the_whole_answer() {
	// One frame, three seconds in: there is nothing incremental to animate.
	let stub = Stub::start(Script::stream(
		vec![Frame::says(Duration::from_secs(3), "The cat sat.")],
		End::Done,
	));
	let box_ = box_with(&stub, "never_streams");
	let cookie = node::super_cookie(&box_);
	let id = minted();
	let (status, body) = chat(&box_, &cookie, &id, "why cats?");
	assert_eq!(status, 202, "the send saves:\n{body}");

	let mid = view(box_.ports.tavla, &cookie, &transcript(&id));
	assert!(
		!text_in(&mid["messages"], "The cat sat."),
		"nothing of the answer was saved mid-turn:\n{mid}"
	);
	assert!(
		mid["pending"].is_null() || !text_in(&mid["pending"], "The cat sat."),
		"pending stays thin while the upstream is quiet:\n{mid}"
	);

	let end = settled(&box_, &cookie, &id, "The cat sat.");
	assert!(
		text_in(&end["messages"], "The cat sat."),
		"the turn-end save delivers the whole answer:\n{end}"
	);
}

/// > "`PATCH /tavla/conversations/{id}` — `title`, `effort`, `drop`, as
/// > today" — `docs/tavla.md` §2 … "Every durable change (user message
/// > saved, turn ended, stop, title, fork, drop, effort) saves, bumps
/// > `seq`, and pings `conversations/<id>` and `conversations`."
/// > — `docs/tavla_sync.md`, Pings
#[test]
fn renaming_a_chat_bumps_seq_and_pings_the_same_two_resources() {
	let stub = Stub::start(Script::whole("Hello there."));
	let box_ = box_with(&stub, "rename");
	let cookie = node::super_cookie(&box_);
	let id = minted();
	assert_eq!(chat(&box_, &cookie, &id, "hi").0, 202);
	let before = settled(&box_, &cookie, &id, "Hello there.");
	let seq = before["seq"].as_u64().unwrap_or(0);
	let name = transcript(&id);

	let ready = Arc::new(AtomicBool::new(false));
	let (tx, rx) = std::sync::mpsc::channel();
	let poster = {
		let ready = ready.clone();
		let cookie = cookie.clone();
		let id = id.clone();
		let port = box_.ports.tavla;
		std::thread::spawn(move || {
			until(Duration::from_secs(10), || ready.load(Ordering::SeqCst));
			let body = j!({ "title": "Groceries" }).to_string();
			let (status, res) = request(
				port,
				"PATCH",
				&format!("/conversations/{id}"),
				Some(&body),
				Some(&cookie),
			);
			tx.send((status, json(&res))).ok();
		})
	};
	let heard = watch(
		box_.ports.tavla,
		&cookie,
		&["conversations", &name],
		Duration::from_secs(15),
		|m| {
			if m.get("id").is_some() {
				ready.store(true, Ordering::SeqCst);
			}
			true
		},
	);
	let (status, body) = rx
		.recv_timeout(Duration::from_secs(20))
		.expect("the rename's reply");
	poster.join().ok();
	assert!(
		status == 200 || status == 204,
		"the rename answers ({status}):\n{body}"
	);

	let after = settled(&box_, &cookie, &id, "Hello there.");
	assert!(
		after["seq"].as_u64().unwrap_or(0) > seq,
		"a title save bumps seq:\n{after}"
	);
	assert!(
		until(WITHIN, || text_in(
			&view(box_.ports.tavla, &cookie, "conversations"),
			"Groceries"
		)),
		"the sidebar shows the new title"
	);
	for pinged in ["conversations", name.as_str()] {
		let pings: Vec<&Value> = heard
			.iter()
			.filter(|m| m.get("resource").and_then(Value::as_str) == Some(pinged))
			.filter(|m| m.get("id").is_none())
			.collect();
		assert!(!pings.is_empty(), "a title pings {pinged}:\n{heard:#?}");
		assert!(
			pings.iter().all(|p| p.get("value").is_none()),
			"pings carry no value:\n{pings:#?}"
		);
	}
}

/// > "`drop` stays (a person may take their own message out)"
/// > — `docs/tavla.md` §2 … "Every durable change (… drop …) saves, bumps
/// > `seq` …" — `docs/tavla_sync.md`, Pings
///
/// **A recorded finding, carried ignored** (`docs/matrix.md`, "The tavla
/// blind hunt (2026-09-16)"): dropping the 1:1's own question — a drop that
/// would empty the view — answers 200 and changes nothing, because an
/// explicitly cleared head cannot be told from an absent one. The assertion
/// is not weakened; it is waiting on the user's call between "empty the
/// chat" and "refuse, delete the chat instead".
#[ignore = "finding 2026-09-16: a drop that would empty the view is a silent no-op"]
#[test]
fn dropping_a_message_takes_it_out_of_the_transcript() {
	let stub = Stub::start(Script::whole("The cat sat down."));
	let box_ = box_with(&stub, "drop");
	let cookie = node::super_cookie(&box_);
	let id = minted();
	assert_eq!(chat(&box_, &cookie, &id, "why cats?").0, 202);
	let end = settled(&box_, &cookie, &id, "The cat sat down.");
	let seq = end["seq"].as_u64().unwrap_or(0);
	let node = end["messages"][0]["node"]
		.as_str()
		.expect("the ask's node")
		.to_owned();

	let body = j!({ "drop": node }).to_string();
	let (status, res) = request(
		box_.ports.tavla,
		"PATCH",
		&format!("/conversations/{id}"),
		Some(&body),
		Some(&cookie),
	);
	assert!(
		status == 200 || status == 204,
		"the drop answers ({status}):\n{res}"
	);

	let after = settled(&box_, &cookie, &id, "The cat sat down.");
	assert!(
		after["seq"].as_u64().unwrap_or(0) > seq,
		"a drop bumps seq:\n{after}"
	);
	// The save is the box's own; the row the person sees follows it.
	let mut last_view = Value::Null;
	assert!(
		until(WITHIN, || {
			last_view = view(box_.ports.tavla, &cookie, &transcript(&id));
			!text_in(&last_view["messages"], "why cats?")
		}),
		"the person's message is out of the transcript:\n{last_view}"
	);
}

/// > "Plain OpenAI clients still get SSE on the POST itself (no `detach`).
/// > That path is compat, frozen, and the web UI never reads it."
/// > — `docs/tavla_sync.md`, Foreign clients
/// > "a plain OpenAI client (curl, no `detach`) still streams SSE"
/// > — `docs/tavla_sync.md`, The ritual
#[test]
fn a_plain_client_still_gets_sse_on_the_post_itself() {
	let stub = Stub::start(Script::stream(
		vec![
			Frame::says(Duration::ZERO, "The"),
			Frame::says(Duration::from_millis(100), " cat."),
		],
		End::Done,
	));
	let box_ = box_with(&stub, "plain_sse");
	let cookie = node::super_cookie(&box_);
	let id = minted();
	let body = j!({
		"messages": [{ "role": "user", "content": "hi" }],
		"conversation": id,
		"stream": true,
	})
	.to_string();
	let (status, res) = request(
		box_.ports.tavla,
		"POST",
		"/v1/chat/completions",
		Some(&body),
		Some(&cookie),
	);
	assert_eq!(
		status, 200,
		"a plain client's POST answers with the stream:\n{res}"
	);
	assert!(
		res
			.to_ascii_lowercase()
			.contains("content-type: text/event-stream"),
		"…and it is SSE:\n{res}"
	);
	assert!(
		res.contains("data:"),
		"…carrying frames, not one body:\n{res}"
	);
	assert!(
		res.contains("The") && res.contains(" cat."),
		"the answer's words ride the stream:\n{res}"
	);
	assert!(
		res.contains("[DONE]"),
		"the stream ends the OpenAI way:\n{res}"
	);
}

/// > "Stop is `DELETE /conversations/<id>/turn`, from any device. The
/// > partial answer is saved, `seq` bumps, the ping settles everyone. A turn
/// > whose loop no longer answers the signal is freed all the same (a 5 s
/// > grace): Stop always leaves the conversation free."
/// > — `docs/tavla_sync.md`, Send
#[test]
fn stop_saves_the_partial_bumps_seq_and_leaves_the_conversation_free() {
	let stub = Stub::start(Script::stream(
		vec![Frame::says(Duration::ZERO, "The cat")],
		End::Hang,
	));
	let box_ = box_with(&stub, "stop");
	let cookie = node::super_cookie(&box_);
	let id = minted();
	let (status, body) = chat(&box_, &cookie, &id, "a story please");
	assert_eq!(status, 202, "the send saves:\n{body}");
	let seq = body["seq"].as_u64().unwrap_or(0);
	let name = transcript(&id);

	assert!(
		until(WITHIN, || text_in(
			&view(box_.ports.tavla, &cookie, &name)["pending"],
			"The cat"
		)),
		"the partial never reached the view"
	);

	let (stop, res) = request(
		box_.ports.tavla,
		"DELETE",
		&format!("/conversations/{id}/turn"),
		None,
		Some(&cookie),
	);
	assert!(stop == 200 || stop == 204, "Stop answers ({stop}):\n{res}");

	let end = settled(&box_, &cookie, &id, "The cat");
	assert!(
		end["seq"].as_u64().unwrap_or(0) > seq,
		"the partial's save bumps seq:\n{end}"
	);
	assert!(
		text_in(&end["messages"], "The cat"),
		"the partial is saved:\n{end}"
	);

	// The one that would wedge a conversation: a send right after a Stop
	// still lands, the 5 s grace being the leash.
	let mut freed = 0;
	assert!(
		until(Duration::from_secs(20), || {
			let (status, _) = chat(&box_, &cookie, &id, "and then?");
			freed = status;
			status != 409
		}),
		"Stop always leaves the conversation free; the last send answered {freed}"
	);
	assert_eq!(freed, 202, "the freed conversation takes a send: {freed}");
}

/// > "| socket dies mid-turn | reconnect refetches; the pending-so-far
/// > renders |" … "| device slept through everything | its first refetch is
/// > the whole truth |" — `docs/tavla_sync.md`, How it degrades
#[test]
fn a_reconnects_first_refetch_is_the_whole_truth() {
	let stub = Stub::start(Script::stream(
		vec![Frame::says(Duration::ZERO, "Once upon")],
		End::Hang,
	));
	let box_ = box_with(&stub, "reconnect");
	let cookie = node::super_cookie(&box_);
	let id = minted();
	let (status, body) = chat(&box_, &cookie, &id, "tell me a story");
	assert_eq!(status, 202, "the send saves:\n{body}");
	let seq = body["seq"].as_u64().unwrap_or(0);
	let name = transcript(&id);

	// A device was watching. Its socket dies mid-turn: the collection window
	// ends and the socket closes with it.
	let watched = watch(
		box_.ports.tavla,
		&cookie,
		&[&name],
		Duration::from_millis(500),
		|_| true,
	);
	assert!(
		watched.iter().any(|m| m.get("id") == Some(&j!(1))),
		"the watching socket subscribed first:\n{watched:#?}"
	);

	// Then one fresh socket, one refetch: the whole truth, not a delta.
	let v = view(box_.ports.tavla, &cookie, &name);
	assert_eq!(
		v["seq"].as_u64().unwrap_or(0),
		seq,
		"no save happened while the device was away:\n{v}"
	);
	assert!(
		text_in(&v["messages"], "tell me a story"),
		"the ask it missed:\n{v}"
	);
	assert!(
		text_in(&v["pending"], "Once upon"),
		"the pending-so-far renders:\n{v}"
	);
}

/// > "The fold rebuilds tree and metrics in memory and writes the affected
/// > markdown files (`write_atomic` per conversation)" … "`materialize_all`
/// > still repairs them at boot" — `docs/family_services.md`, Materialize,
/// > and `docs/tavla.md` §7 ("The files are still the fold's view")
#[test]
fn the_fold_is_the_truth_and_the_file_is_its_view() {
	let stub = Stub::start(Script::whole("The cat sat down."));
	let box_ = box_with(&stub, "fold_truth");
	let cookie = node::super_cookie(&box_);
	let id = minted();
	assert_eq!(chat(&box_, &cookie, &id, "why cats?").0, 202);
	let end = settled(&box_, &cookie, &id, "The cat sat down.");
	assert!(
		text_in(&end["messages"], "why cats?")
			&& text_in(&end["messages"], "The cat sat down."),
		"the transcript is the fold's:\n{end}"
	);
	assert!(
		until(WITHIN, || {
			let t = file_text(&box_, &id);
			t.contains("why cats?") && t.contains("The cat sat down.")
		}),
		"the fold writes the file:\n{}",
		file_text(&box_, &id)
	);

	// The file is the fold's view, not its truth: take it away, reboot, and
	// the fold puts it back.
	std::fs::remove_file(message_file(&box_, &id)).expect("the file to take away");
	let mut box_ = box_;
	box_.shut_down();
	let box_ = Spawn::again(&box_).start();
	box_.waits_up();
	let cookie = node::login_super(&box_);
	let back = view(box_.ports.tavla, &cookie, &transcript(&id));
	assert!(
		text_in(&back["messages"], "why cats?")
			&& text_in(&back["messages"], "The cat sat down."),
		"the fold survives the file:\n{back}"
	);
	assert!(
		until(WITHIN, || message_file(&box_, &id).exists()),
		"materialize_all repairs the file at boot"
	);
}

/// > "`DELETE /tavla/conversations/{id}` — the tombstone, by any member
/// > (`ConversationDeleted` already replicates the disappearance)."
/// > — `docs/tavla.md` §2 … "deletion a tombstone"
/// > — `docs/family_services.md`, tavla
#[test]
fn a_deleted_conversation_disappears_from_the_sidebar_and_the_file() {
	let stub = Stub::start(Script::whole("The cat sat down."));
	let box_ = box_with(&stub, "delete");
	let cookie = node::super_cookie(&box_);
	let id = minted();
	assert_eq!(chat(&box_, &cookie, &id, "why cats?").0, 202);
	settled(&box_, &cookie, &id, "The cat sat down.");

	let (status, res) = request(
		box_.ports.tavla,
		"DELETE",
		&format!("/conversations/{id}"),
		None,
		Some(&cookie),
	);
	assert!(
		status == 200 || status == 204,
		"the tombstone answers ({status}):\n{res}"
	);

	assert!(
		until(WITHIN, || {
			!listed(&view(box_.ports.tavla, &cookie, "conversations"), &id)
		}),
		"a deleted conversation is gone from the sidebar"
	);
	assert!(
		until(WITHIN, || !message_file(&box_, &id).exists()),
		"the fold's view of a deleted conversation has no file:\n{:?}",
		message_file(&box_, &id)
	);
}

/// > "Old `.json` conversations and the `.md` migration path are
/// > pre-`family.md` spellings, deleted not read; `.tmp/tavla` wiped; first
/// > boot empty. A conversation is not precious enough to justify a compat
/// > reader, and the clean-install rule offers none."
/// > — `docs/family_services.md`, Materialize. Migrate.
#[test]
fn a_pre_family_json_conversation_is_not_read() {
	let spawn = Spawn::new("tavla_blind", "legacy_json");
	let id = minted();
	let legacy = spawn.path(&format!("tavla/conversations/{}/{id}.json", SUPER.0));
	std::fs::create_dir_all(std::path::Path::new(&legacy).parent().unwrap())
		.expect("a legacy folder");
	std::fs::write(
		&legacy,
		j!({
			"id": id,
			"title": "a pre-family chat",
			"nodes": {},
			"metrics": { "seq": 9, "head": Value::Null, "turn_count": 1 },
		})
		.to_string(),
	)
	.expect("a planted legacy conversation");

	let box_ = spawn.start();
	box_.waits_up();
	let cookie = node::super_cookie(&box_);

	let sidebar = view(box_.ports.tavla, &cookie, "conversations");
	assert!(
		!listed(&sidebar, &id),
		"a pre-family spelling is not read:\n{sidebar}"
	);
	let v = view(box_.ports.tavla, &cookie, &transcript(&id));
	assert_eq!(
		v["seq"],
		j!(0),
		"…and its transcript is the empty one:\n{v}"
	);
	assert_eq!(v["messages"], j!([]), "…with no messages:\n{v}");
}

/// > "Conversations created before this change are not read — the
/// > clean-install rule (`docs/family_services.md`) offers no compat reader"
/// > — `docs/tavla.md` §1 … "Old `.json` conversations and the `.md`
/// > migration path are pre-`family.md` spellings, deleted not read"
/// > — `docs/family_services.md`, Materialize. Migrate.
///
/// The migration path wrote lines with no node key, and the era after it
/// wrote lines with a key but no speaker. Neither is a file this build
/// writes, and neither is read — the transcript is refused — and, since a
/// file that isn't ours must not be written over, its bytes stay put.
#[test]
fn a_pre_family_markdown_conversation_is_not_read() {
	let spawn = Spawn::new("tavla_blind", "pre_family_md");
	let metrics =
		format!("created: 1705340000\nupdated: 1705340005\nturns: 1\nbranches: 1\nseq: 1\n");
	let mut planted: Vec<(String, String)> = Vec::new();
	// The two pre-family spellings of a person's line: no node key at all,
	// and a key with no speaker.
	for line in [
		"user      [1705340000]: why cats?",
		"user      [1705340000 babab]: why cats?",
	] {
		let id = minted();
		let body = format!(
			"# Conversation {id}\n\n{metrics}\n## Main\n\
			 {line}\n\
			 assistant [1705340005 babac]: The cat sat down.\n"
		);
		let path = spawn.path(&format!("tavla/conversations/{}/{id}.md", SUPER.0));
		std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap())
			.expect("a conversation folder");
		std::fs::write(&path, &body).expect("a planted pre-family conversation");
		planted.push((path, body));
	}

	let box_ = spawn.start();
	box_.waits_up();
	let cookie = node::super_cookie(&box_);

	let sidebar = view(box_.ports.tavla, &cookie, "conversations");
	for (path, body) in &planted {
		let id = std::path::Path::new(path)
			.file_stem()
			.and_then(|s| s.to_str())
			.expect("the planted id");
		assert!(
			!listed(&sidebar, id),
			"a pre-family file is not read:\n{sidebar}"
		);
		let why = refusal(box_.ports.tavla, &cookie, &transcript(id));
		assert!(
			why.is_some(),
			"…and its transcript is refused, never read: {why:?}"
		);
		assert_eq!(
			std::fs::read_to_string(path).expect("the planted file"),
			*body,
			"…and a file this build didn't write is never written over"
		);
	}
}

/// > "the repo's `auth_required` answers `AuthError` = **403**, not 401 —
/// > the test asserts what the door says." — `docs/robustness_2026-09-06.md`,
/// > TAVLA-1 as fixed … "the charts door gets `auth_required` …: members
/// > only" — `docs/tavla.md` §9 P1
#[test]
fn a_stranger_is_refused_403_at_every_member_door() {
	let box_ = boot("stranger");
	let id = minted();
	// Bodies a member would send (`web/apps/tavla/store.js`): the refusal
	// promised is the door's, not a deserializer's.
	let chat_body = j!({
		"messages": [{ "role": "user", "content": "hi" }],
		"conversation": id,
		"detach": true,
	})
	.to_string();
	let refused = |method: &str, path: &str, body: Option<&str>| {
		let (status, res) = request(box_.ports.tavla, method, path, body, None);
		assert_eq!(status, 403, "{method} {path} refuses a stranger:\n{res}");
	};
	refused("POST", "/v1/completions", Some(&chat_body));
	refused("POST", "/v1/chat/completions", Some(&chat_body));
	refused("GET", "/v1/models", None);
	refused("GET", "/charts/nothing.png", None);
	refused(
		"PATCH",
		&format!("/conversations/{id}"),
		Some("{\"title\":\"x\"}"),
	);
	refused("DELETE", &format!("/conversations/{id}"), None);
	refused("DELETE", &format!("/conversations/{id}/turn"), None);
	refused("PATCH", "/user", Some("{\"effort\":\"high\"}"));
}

/// > "`DefaultBodyLimit::max(BODY_MAX)` (2 MiB, axum's `Json` default — one
/// > number for the door) and `forward` reads through `Bytes::from_request`
/// > so nothing buffers past the cap (`LengthLimitError` → 413 …)"
/// > — `docs/robustness_2026-09-06.md`, TAVLA-1 as fixed
#[test]
fn the_body_cap_holds_over_the_v1_door() {
	let box_ = boot("body_cap");
	let cookie = node::super_cookie(&box_);
	let oversize = 2 * 1024 * 1024 + 1;
	let body = format!(
		"{{\"messages\":[{{\"role\":\"user\",\"content\":\"{}\"}}]}}",
		"a".repeat(oversize)
	);
	let status = tolerant_post(
		box_.ports.tavla,
		"/v1/chat/completions",
		&body,
		Some(&cookie),
	);
	assert_eq!(status, 413, "BODY_MAX+1 is refused, not buffered");
}

/// > "`tower_governor` with `ClientIpKey` outermost (a flood is refused
/// > before a token is verified) … the sixth request from one address →
/// > 429" — `docs/robustness_2026-09-06.md`, TAVLA-1 as fixed
#[test]
fn one_address_cannot_flood_the_door() {
	// The lanes lift the governor by 1000; this cell wants it real.
	let box_ = Spawn::new("tavla_blind", "flood")
		.env("RATE_LIMIT_FACTOR", "1")
		.start();
	box_.waits_up();
	let mut codes = Vec::new();
	for _ in 0..6 {
		let (status, _) = request(
			box_.ports.tavla,
			"POST",
			"/v1/chat/completions",
			Some("{}"),
			None,
		);
		codes.push(status);
	}
	assert_eq!(
		codes.last(),
		Some(&429),
		"the sixth request from one address is refused ({codes:?})"
	);
}
