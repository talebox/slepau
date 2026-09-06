//! Running turns, owned by the box rather than by a connection.
//!
//! A turn used to live exactly as long as the response body that started
//! it: the client closing the tab was the Stop button. Now the loop writes
//! into a [`Turn`] — the message the answer is becoming. Close the app and
//! the answer keeps coming; every device sees it by fetching the
//! transcript view, where the turn rides along whole as `pending`
//! (`conversation::view::Pending`), thinking included.
//!
//! There is no event vocabulary to devices: a change to `pending` sends a
//! bare `conversations/<id>` ping, throttled to [`PING_EVERY`] (leading
//! edge immediate; the turn-end save's own ping settles the tail), and
//! whoever heard it refetches the whole view. The one live tap left is
//! [`Turn::follow`] — SSE frames for a plain OpenAI client still holding
//! the POST that started the turn. No replay, no indices: that reader
//! subscribes before the first token.
//!
//! The registry holds one turn per conversation per user: the second
//! device asking the same conversation to answer while it already is gets
//! a 409, and the file save is never raced.

use std::{
	collections::HashMap,
	sync::{Arc, Mutex},
	time::{Duration, Instant},
};

use bytes::Bytes;
use futures::Stream;
use tokio::sync::{broadcast, watch};

use crate::{
	conversation::view::{Part, Pending, ToolView, ViewMessage, ViewRole},
	socket,
	types::ToolCall,
};

/// Mid-turn pings ride `conversations/<id>` at most this often — the
/// device-facing token rate is a refetch rate, so it is bounded here.
const PING_EVERY: Duration = Duration::from_millis(250);

/// A rate gate: opens at once the first time, then at most once per
/// interval. No trailing edge — the caller's own final ping covers it.
#[derive(Default)]
struct Throttle(Mutex<Option<Instant>>);

impl Throttle {
	fn open(&self, every: Duration) -> bool {
		let mut last = self.0.lock().unwrap();
		if last.is_none_or(|t| t.elapsed() >= every) {
			*last = Some(Instant::now());
			return true;
		}
		false
	}
}

/// What the turn has said so far, in the shape the view hands out.
struct PendingState {
	msg: ViewMessage,
	thinking: String,
}

impl PendingState {
	/// Fold text in the way `view::project` does: grow the last text part
	/// or start one, and keep `content` the concatenation of all of them.
	fn push_text(&mut self, text: &str) {
		self.msg.content.push_str(text);
		match self.msg.parts.last_mut() {
			Some(Part::Text { text: t, full, .. }) => {
				t.push_str(text);
				full.push_str(text);
			},
			_ => self.msg.parts.push(Part::Text {
				text: text.to_string(),
				full: text.to_string(),
				segs: Vec::new(),
			}),
		}
	}
}

pub struct Turn {
	pub user: String,
	pub conversation: String,
	/// Key of the node this turn continues from — the last message the
	/// tree had before it. The transcript view stops here while the turn
	/// runs; `pending` is the rest.
	pub anchor: Option<String>,
	pending: Mutex<PendingState>,
	/// SSE frames for the plain OpenAI client that may be reading the POST
	/// which started this turn. Detached turns have no receiver and every
	/// send is a cheap no-op.
	live: broadcast::Sender<Bytes>,
	done: watch::Sender<bool>,
	cancel: watch::Sender<bool>,
	ping_gate: Throttle,
}

impl std::fmt::Debug for Turn {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Turn")
			.field("user", &self.user)
			.field("conversation", &self.conversation)
			.field("anchor", &self.anchor)
			.field("said", &self.pending.lock().map(|p| p.msg.content.len()))
			.field("done", &self.is_done())
			.field("cancelled", &self.is_cancelled())
			.finish()
	}
}

impl Turn {
	/// `node` is the key `pending` carries — minted free in the tree, so
	/// it never collides with a saved message's node (and for a plain text
	/// answer it is exactly the key the finishing save will use).
	fn new(
		user: &str,
		conversation: &str,
		anchor: Option<String>,
		node: String,
	) -> Arc<Self> {
		Arc::new(Self {
			user: user.to_string(),
			conversation: conversation.to_string(),
			anchor,
			pending: Mutex::new(PendingState {
				msg: ViewMessage {
					role: ViewRole::Assistant,
					content: String::new(),
					node,
					parts: Vec::new(),
				},
				thinking: String::new(),
			}),
			live: broadcast::channel(1024).0,
			done: watch::channel(false).0,
			cancel: watch::channel(false).0,
			ping_gate: Throttle::default(),
		})
	}

	/// The turn as the transcript view shows it (`Transcript::pending`).
	pub fn pending(&self) -> Pending {
		let p = self.pending.lock().unwrap();
		Pending {
			message: p.msg.clone(),
			thinking: p.thinking.clone(),
		}
	}

	/// One SSE frame to whoever holds the POST body, if anyone does.
	fn frame(&self, data: &serde_json::Value) {
		self
			.live
			.send(Bytes::from(format!("data: {}\n\n", data)))
			.ok();
	}

	/// Tell the user's devices `pending` changed — at most once per
	/// [`PING_EVERY`], first change at once. The turn-end save's own ping
	/// settles everyone, so nothing trails.
	fn ping(&self) {
		if self.ping_gate.open(PING_EVERY) {
			socket::ping(&self.user, &format!("conversations/{}", self.conversation));
		}
	}

	/// An upstream delta chunk: the raw frame to any plain client, the
	/// text and thinking folded into `pending`, a ping when it grew.
	pub fn delta(
		&self,
		data: &serde_json::Value,
		content: Option<&str>,
		thinking: Option<&str>,
	) {
		self.frame(data);
		let content = content.filter(|c| !c.is_empty());
		let thinking = thinking.filter(|t| !t.is_empty());
		if content.is_none() && thinking.is_none() {
			return;
		}
		{
			let mut p = self.pending.lock().unwrap();
			if let Some(c) = content {
				p.push_text(c);
			}
			if let Some(t) = thinking {
				p.thinking.push_str(t);
			}
		}
		self.ping();
	}

	/// A proxy-made note: streamed like a token, part of the answer.
	pub fn note(&self, text: &str) {
		self.frame(&delta_json(text, false));
		self.pending.lock().unwrap().push_text(text);
		self.ping();
	}

	/// A proxy-made aside ("[Using tools: …]"), streamed as thinking.
	pub fn note_thinking(&self, text: &str) {
		self.frame(&delta_json(text, true));
		self.pending.lock().unwrap().thinking.push_str(text);
		self.ping();
	}

	/// The calls a tool batch is about to run: a tools part, every chip
	/// still unfinished. Nothing rides the plain stream — the aside above
	/// already said it in words.
	pub fn tool_start(&self, calls: &[ToolCall]) {
		{
			let mut p = self.pending.lock().unwrap();
			let tools = calls
				.iter()
				.map(|c| ToolView {
					id: c.id.clone(),
					name: c.function.name.clone(),
					arguments: c.function.arguments.clone(),
					result: None,
					done: false,
				})
				.collect();
			p.msg.parts.push(Part::Tools { tools });
		}
		self.ping();
	}

	/// What a running call says mid-way: rides the chip's `result` until
	/// the real one lands (`done` stays false).
	pub fn tool_progress(&self, id: &str, data: &serde_json::Value) {
		if self.with_tool(id, |t| t.result = Some(data.to_string())) {
			self.ping();
		}
	}

	/// The call's answer: the chip settles.
	pub fn tool_result(&self, id: &str, result: &str) {
		if self.with_tool(id, |t| {
			t.result = Some(result.to_string());
			t.done = true;
		}) {
			self.ping();
		}
	}

	fn with_tool(&self, id: &str, f: impl FnOnce(&mut ToolView)) -> bool {
		let mut p = self.pending.lock().unwrap();
		let tool = p.msg.parts.iter_mut().rev().find_map(|part| match part {
			Part::Tools { tools } => tools.iter_mut().find(|t| t.id == id && !t.done),
			_ => None,
		});
		match tool {
			Some(t) => {
				f(t);
				true
			},
			None => false,
		}
	}

	/// Nothing more will be said: `follow` finishes and closes.
	pub fn end(&self) { self.done.send_replace(true); }

	pub fn is_done(&self) -> bool { *self.done.borrow() }

	/// The Stop button, from any device.
	pub fn cancel(&self) { self.cancel.send_replace(true); }

	pub fn is_cancelled(&self) -> bool { *self.cancel.borrow() }

	/// Resolves once someone stopped the turn. Never resolves for a turn
	/// that runs to its end — select it against the work.
	pub async fn cancelled(&self) {
		let mut rx = self.cancel.subscribe();
		while !*rx.borrow_and_update() {
			if rx.changed().await.is_err() {
				return;
			}
		}
	}

	/// Resolves once the turn has said its last word.
	pub async fn finished(&self) {
		let mut rx = self.done.subscribe();
		while !*rx.borrow_and_update() {
			if rx.changed().await.is_err() {
				return;
			}
		}
	}

	/// Everything the turn says from the subscription on, as SSE, then
	/// `data: [DONE]` — the terminator a plain OpenAI client waits for.
	/// No replay: the one reader (the POST that started the turn)
	/// subscribes before the first token.
	pub fn follow(self: &Arc<Self>) -> impl Stream<Item = Bytes> + Send + use<> {
		const DONE: Bytes = Bytes::from_static(b"data: [DONE]\n\n");
		let rx = self.live.subscribe();
		let done = self.done.subscribe();
		futures::stream::unfold((rx, done, false), |(mut rx, mut done, ended)| async move {
			if ended {
				return None;
			}
			loop {
				// Drain what's queued before believing `done`: the last
				// frames always land before the flag flips.
				match rx.try_recv() {
					Ok(frame) => return Some((frame, (rx, done, false))),
					Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
					Err(broadcast::error::TryRecvError::Empty) => {},
					Err(broadcast::error::TryRecvError::Closed) => {
						return Some((DONE, (rx, done, true)));
					},
				}
				if *done.borrow_and_update() {
					return Some((DONE, (rx, done, true)));
				}
				tokio::select! {
					r = rx.recv() => match r {
						Ok(frame) => return Some((frame, (rx, done, false))),
						Err(broadcast::error::RecvError::Lagged(_)) => {},
						Err(broadcast::error::RecvError::Closed) => {
							return Some((DONE, (rx, done, true)));
						},
					},
					res = done.changed() => {
						if res.is_err() {
							return Some((DONE, (rx, done, true)));
						}
					},
				}
			}
		})
	}
}

/// A proxy-made delta chunk, in the shape upstream's come in, so a plain
/// OpenAI client reads it like any other token.
fn delta_json(content: &str, thinking: bool) -> serde_json::Value {
	let field = if thinking {
		"reasoning_content"
	} else {
		"content"
	};
	serde_json::json!({ "choices": [{ "delta": { field: content } }] })
}

#[derive(Default)]
pub struct Turns {
	inner: Mutex<HashMap<(String, String), Arc<Turn>>>,
}

impl Turns {
	pub fn new() -> Arc<Self> { Arc::new(Self::default()) }

	/// Register a turn for `conversation`, or hand back the one already
	/// running there. `node` is the key its `pending` will carry.
	pub fn start(
		&self,
		user: &str,
		conversation: &str,
		anchor: Option<String>,
		node: String,
	) -> Result<Arc<Turn>, Arc<Turn>> {
		let mut map = self.inner.lock().unwrap();
		let key = (user.to_string(), conversation.to_string());
		if let Some(running) = map.get(&key) {
			return Err(running.clone());
		}
		let turn = Turn::new(user, conversation, anchor, node);
		map.insert(key, turn.clone());
		Ok(turn)
	}

	pub fn get(&self, user: &str, conversation: &str) -> Option<Arc<Turn>> {
		self
			.inner
			.lock()
			.unwrap()
			.get(&(user.to_string(), conversation.to_string()))
			.cloned()
	}

	pub fn is_running(&self, user: &str, conversation: &str) -> bool {
		self.get(user, conversation).is_some()
	}

	/// Take `turn` off the registry — only if it is still the one there, so
	/// a slow finish never evicts a successor.
	pub fn finish(&self, turn: &Arc<Turn>) {
		let mut map = self.inner.lock().unwrap();
		let key = (turn.user.clone(), turn.conversation.clone());
		if map.get(&key).is_some_and(|t| Arc::ptr_eq(t, turn)) {
			map.remove(&key);
		}
	}
}

#[cfg(test)]
mod tests {
	use futures::StreamExt;
	use serde_json::json;

	use super::*;
	use crate::types::FunctionCall;

	fn call(id: &str, name: &str) -> ToolCall {
		ToolCall {
			id: id.into(),
			tool_type: "function".into(),
			function: FunctionCall {
				name: name.into(),
				arguments: "{}".into(),
			},
		}
	}

	fn text(b: Bytes) -> String { String::from_utf8(b.to_vec()).unwrap() }

	const DONE: &str = "data: [DONE]\n\n";

	#[tokio::test]
	async fn pending_grows_message_shaped() {
		let turns = Turns::new();
		let turn = turns
			.start("anna", "babab_babab", Some("babad".into()), "bafab".into())
			.unwrap();

		// Fresh: an empty assistant message with the minted node.
		let p = serde_json::to_value(turn.pending()).unwrap();
		assert_eq!(
			p,
			json!({ "role": "assistant", "content": "", "node": "bafab" })
		);

		turn.delta(&json!({}), Some("Let me look. "), Some("hmm"));
		turn.tool_start(&[call("jarob", "find_photos")]);
		turn.tool_progress("jarob", &json!({ "status": "searching" }));

		let p = turn.pending();
		assert_eq!(p.message.content, "Let me look. ");
		assert_eq!(p.thinking, "hmm");
		assert_eq!(p.message.parts.len(), 2);
		match &p.message.parts[1] {
			Part::Tools { tools } => {
				assert!(!tools[0].done, "mid-call the chip is unfinished");
				assert_eq!(
					tools[0].result.as_deref(),
					Some(r#"{"status":"searching"}"#)
				);
			},
			other => panic!("expected tools, got {other:?}"),
		}

		turn.tool_result("jarob", "[1]");
		turn.delta(&json!({}), Some("Found it"), None);
		let p = turn.pending();
		assert_eq!(p.message.content, "Let me look. Found it");
		assert_eq!(
			p.message.parts.len(),
			3,
			"text after tools starts a new part"
		);
		match &p.message.parts[1] {
			Part::Tools { tools } => {
				assert!(tools[0].done);
				assert_eq!(tools[0].result.as_deref(), Some("[1]"));
			},
			other => panic!("expected tools, got {other:?}"),
		}
		// A result for a chip nobody started goes nowhere, quietly.
		turn.tool_result("nope", "x");

		// The serialized shape is a `messages` entry plus `thinking`.
		let v = serde_json::to_value(turn.pending()).unwrap();
		assert_eq!(v["role"], "assistant");
		assert_eq!(v["node"], "bafab");
		assert_eq!(v["thinking"], "hmm");
		assert_eq!(v["parts"][0]["kind"], "text");
		assert_eq!(v["parts"][1]["kind"], "tools");
	}

	#[tokio::test]
	async fn a_plain_client_gets_frames_then_done_and_no_replay() {
		let turns = Turns::new();
		let turn = turns.start("anna", "babab", None, "bafab".into()).unwrap();

		// Subscribed before the first token — the POST's own timeline.
		let mut live = Box::pin(turn.follow());
		turn.delta(
			&json!({ "choices": [{ "delta": { "content": "one" } }] }),
			Some("one"),
			None,
		);
		turn.note_thinking("\n[Using tools: weather]\n\n");
		assert_eq!(
			text(live.next().await.unwrap()),
			"data: {\"choices\":[{\"delta\":{\"content\":\"one\"}}]}\n\n"
		);
		assert_eq!(
			text(live.next().await.unwrap()),
			"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"\\n[Using tools: weather]\\n\\n\"}}]}\n\n"
		);

		// Tool traffic is view-only: nothing rides the plain stream.
		turn.tool_start(&[call("jarob", "weather")]);
		turn.tool_result("jarob", "sunny");

		let t2 = turn.clone();
		let writer = tokio::spawn(async move {
			t2.note("two");
			t2.end();
		});
		assert_eq!(
			text(live.next().await.unwrap()),
			"data: {\"choices\":[{\"delta\":{\"content\":\"two\"}}]}\n\n"
		);
		assert_eq!(text(live.next().await.unwrap()), DONE);
		assert!(live.next().await.is_none());
		writer.await.unwrap();

		// A follower after the fact gets no replay — just the terminator.
		let got: Vec<String> = turn.follow().map(text).collect().await;
		assert_eq!(got, [DONE.to_string()]);
	}

	#[tokio::test]
	async fn one_turn_per_conversation_and_finish_is_exact() {
		let turns = Turns::new();
		let first = turns.start("anna", "babab", None, "bafab".into()).unwrap();
		let again = turns.start("anna", "babab", None, "bafab".into());
		assert!(Arc::ptr_eq(again.as_ref().err().unwrap(), &first));
		// Another user, same id: their own conversation, their own turn.
		assert!(turns.start("bo", "babab", None, "bafab".into()).is_ok());
		assert!(turns.is_running("anna", "babab"));

		turns.finish(&first);
		assert!(!turns.is_running("anna", "babab"));
		// Finishing a turn that was already replaced leaves the successor.
		let second = turns.start("anna", "babab", None, "bafab".into()).unwrap();
		turns.finish(&first);
		assert!(
			turns
				.get("anna", "babab")
				.is_some_and(|t| Arc::ptr_eq(&t, &second))
		);
	}

	#[tokio::test]
	async fn cancel_and_finished_wake_their_waiters() {
		let turns = Turns::new();
		let turn = turns.start("anna", "babab", None, "bafab".into()).unwrap();
		assert!(!turn.is_cancelled());
		let t2 = turn.clone();
		let waiter = tokio::spawn(async move { t2.cancelled().await });
		turn.cancel();
		waiter.await.unwrap();
		assert!(turn.is_cancelled());

		let t3 = turn.clone();
		let waiter = tokio::spawn(async move { t3.finished().await });
		assert!(!turn.is_done());
		turn.end();
		waiter.await.unwrap();
		assert!(turn.is_done());
	}

	#[test]
	fn the_ping_gate_opens_at_once_then_holds_the_rate() {
		let gate = Throttle::default();
		let every = Duration::from_millis(30);
		assert!(gate.open(every), "leading edge is immediate");
		assert!(!gate.open(every));
		assert!(!gate.open(every));
		std::thread::sleep(every);
		assert!(gate.open(every), "one more after the interval");
		assert!(!gate.open(every));
	}
}
