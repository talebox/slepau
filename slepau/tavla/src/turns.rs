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
//! edge immediate; the turn-end save's ping and the pen's release, right
//! after it, settle the tail), and whoever heard it refetches the whole
//! view. The one live tap left is
//! [`Turn::follow`] — SSE frames for a plain OpenAI client still holding
//! the POST that started the turn. No replay, no indices: that reader
//! subscribes before the first token.
//!
//! The registry holds one turn per conversation: the second device asking the
//! same conversation to answer while it already is gets a 409 in a one-to-one,
//! and the file save is never raced. A room shares the one pen — the second
//! mention is saved and queued, and the pen is the conversation's, never a
//! person's (`docs/tavla.md` §4).
//!
//! The record is also the pen: only the turn on it writes the file, and it
//! keeps the record until its last write is durable
//! (`proxy::TurnState::finish`), so an edit door — a `drop` among them — is
//! refused for the turn's whole life, its finishing save included. A
//! loop that panics or is torn down frees it on the way out
//! (`proxy::TurnState`'s guard); Stop frees it after a grace when nothing
//! answers the signal; the reaper frees whatever has been silent past
//! [`TURN_TTL`]. A loop that lost the pen ends without writing.

use std::{
	collections::HashMap,
	sync::{Arc, Mutex},
	time::{Duration, Instant},
};

use bytes::Bytes;
use common::utils::{LockRecover, MutexRecover, get_secs};
use futures::Stream;
use tokio::sync::{broadcast, watch};

use crate::{
	conversation::{
		spine::Writer,
		view::{
			Part, Pending, ToolView, ViewMessage, ViewRole, assistant_name, has_words,
			preview_now, speaker_name,
		},
	},
	socket,
	types::{Role, ToolCall},
};

/// A stream of tokens rides `conversations/<id>` at most this often — the
/// device-facing token rate is a refetch rate, so the tokens are bounded
/// here. A **boundary** (a step's end) is not a token and does not ride
/// this gate: it pings at once ([`Turn::ping_boundary`]).
const PING_EVERY: Duration = Duration::from_millis(250);

/// A turn that has said nothing for this long is dead, whatever drove it:
/// the upstream's idle deadline (`config::UPSTREAM_IDLE_SECS`) and every
/// tool's own timeout are shorter, so a live loop can't be this quiet.
/// The reaper takes it off the registry — without that, one leaked turn
/// answers "still answering" for its conversation until a restart.
pub const TURN_TTL: Duration = Duration::from_secs(15 * 60);

/// How often the reaper looks. A leak is freed within a minute of the
/// TTL; the sweep itself is a walk over a handful of entries.
const REAP_EVERY: Duration = Duration::from_secs(60);

/// A rate gate: opens at once the first time, then at most once per
/// interval. It keeps no trailing edge of its own — a stream of tokens
/// covers its last with the next token, and a boundary pings outside the
/// gate and re-arms it ([`Turn::ping_boundary`]) — so nothing trails.
#[derive(Default)]
struct Throttle(Mutex<Option<Instant>>);

impl Throttle {
	fn open(&self, every: Duration) -> bool {
		let mut last = self.0.mlock();
		if last.is_none_or(|t| t.elapsed() >= every) {
			*last = Some(Instant::now());
			return true;
		}
		false
	}

	/// Start the interval again from now, whatever [`Throttle::open`] would
	/// have answered: the next `open` waits a full `every`. A boundary sends
	/// its ping ungated and lands here, so the next throttled ping is a
	/// proper interval behind it ([`Turn::ping_boundary`]).
	fn rearm(&self) { *self.0.mlock() = Some(Instant::now()); }
}

/// What the turn has said so far, in the shape the view hands out.
struct PendingState {
	msg: ViewMessage,
}

impl PendingState {
	/// Fold text in the way `view::project` does: grow the last text part
	/// or start one, and keep `content` the concatenation of all of them.
	///
	/// **A blank chunk opens no part** (`view::has_words`, the rule the saved
	/// fold applies): `"\n\n"` before a call would otherwise leave a bubble
	/// with padding and no line in it (the owner's report, 2026-10-04). It is
	/// still a byte she said, though — landing on an open text part it grows it
	/// like any other delta. The save keeps every byte of a step (`proxy.rs`'s
	/// `content_accum` → `Message::assistant`, folded whole by
	/// `view::fold_span`), so refusing to *append* here dropped her paragraph
	/// breaks and fences from the live answer until it landed (the owner's
	/// report, 2026-10-07: *some tokens are getting eaten while streaming*).
	///
	/// A blank landing where **no** text part is open — a leading blank of a
	/// step, after a thought or a call — is still dropped. It is invisible where
	/// it would land: it can only be blank lines at the head of the part to
	/// come, and `marked` discards those.
	fn push_text(&mut self, text: &str) {
		if !has_words(text) && !matches!(self.msg.parts.last(), Some(Part::Text { .. })) {
			return;
		}
		self.msg.content.push_str(text);
		match self.msg.parts.last_mut() {
			Some(Part::Text { text: t }) => t.push_str(text),
			_ => self.msg.parts.push(Part::Text {
				text: text.to_string(),
			}),
		}
	}

	/// The same, for thinking — which is a part of the message like any other
	/// (`view::Part::Reasoning`), so the pending shape and the saved one are
	/// the same shape and no device has to keep a copy of what it watched.
	/// Grows only a reasoning tail: thinking that follows text or chips is a
	/// step of its own, never more of the last one.
	fn push_thinking(&mut self, text: &str) {
		match self.msg.parts.last_mut() {
			Some(Part::Reasoning { text: t }) => t.push_str(text),
			_ => self.msg.parts.push(Part::Reasoning {
				text: text.to_string(),
			}),
		}
	}
}

pub struct Turn {
	/// The member this turn runs for: whose tools, whose media, whose answer.
	/// The *pen* is not theirs — it is the conversation's (`docs/tavla.md` §4).
	pub user: String,
	pub conversation: String,
	/// Key of the node this turn continues from — the last message the tree had
	/// before it, in **the log's own spelling**. The door mints a placeholder
	/// (`tree.mint_key`) and the first save rekeys it to its content-derived
	/// one, so the door re-points this the moment the save lands
	/// (`TurnState::reanchor`). Two readers want the key the log holds: the
	/// transcript view, which stops here while the turn runs, and the chain
	/// rule, which asks what landed above it (`docs/tavla.md` §4).
	anchor: Mutex<Option<String>>,
	pending: Mutex<PendingState>,
	/// SSE frames for the plain OpenAI client that may be reading the POST
	/// which started this turn. Detached turns have no receiver and every
	/// send is a cheap no-op.
	live: broadcast::Sender<Bytes>,
	done: watch::Sender<bool>,
	cancel: watch::Sender<bool>,
	ping_gate: Throttle,
	/// When the turn last said anything — a token, a note, a tool's
	/// chip moving. What the reaper measures silence from.
	progress: Mutex<Instant>,
}

impl std::fmt::Debug for Turn {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Turn")
			.field("user", &self.user)
			.field("conversation", &self.conversation)
			.field("anchor", &self.anchor())
			.field("said", &self.pending.lock().map(|p| p.msg.content.len()))
			.field("done", &self.is_done())
			.field("cancelled", &self.is_cancelled())
			.finish()
	}
}

impl Turn {
	/// The node this turn continues from, in the log's own spelling — `None`
	/// for a conversation's first turn, where nothing came before.
	pub fn anchor(&self) -> Option<String> { self.anchor.mlock().clone() }

	/// Re-point the anchor after a save rekeyed the node it names. The door's
	/// key was a placeholder (`tree.mint_key`), and the drift is what
	/// `docs/tavla.md` §9 P1 names: "the key is a placeholder, not a promise —
	/// the save rekeys".
	pub fn set_anchor(&self, key: Option<String>) { *self.anchor.mlock() = key; }

	/// `node` is the key `pending` carries — minted outside every spelling a
	/// saved node can have (`proxy::pending_node`), so it never collides with
	/// one: the view shows a person's message that landed under this turn
	/// beside `pending` (`conversation::view::path_under_turn`), and two nodes
	/// a client cannot tell apart would be one node shown twice. It is a
	/// placeholder, not a promise: through a writer the finishing save rekeys
	/// the answer to its content-derived spelling ([`spine::commit`]) and the
	/// two keys differ
	/// (`conversation::tests::a_writer_rekeys_the_node_a_pending_key_only_guessed`).
	/// Nothing depends on them matching — the ghost dies by `seq`, and the
	/// view answers `pending: null` the moment the save lands
	/// (`docs/tavla_sync.md`).
	///
	/// `author` is the name the box's answers are signed with
	/// (`Writer::box_name`), so `pending` says who is speaking exactly as the
	/// saved answer will (`docs/tavla.md` §0); it is empty on a box with no
	/// log, whose answers read as the box by role.
	fn new(
		user: &str,
		conversation: &str,
		anchor: Option<String>,
		node: String,
		author: &str,
	) -> Arc<Self> {
		Arc::new(Self {
			user: user.to_string(),
			conversation: conversation.to_string(),
			anchor: Mutex::new(anchor),
			pending: Mutex::new(PendingState {
				msg: ViewMessage {
					role: ViewRole::Assistant,
					author: author.to_string(),
					// The display name is read at every fetch ([`Turn::pending`]).
					name: String::new(),
					content: String::new(),
					// Read from the words said so far at every fetch ([`Turn::pending`]).
					preview: String::new(),
					node,
					// When the answer started. The finishing save dates the
					// message by the node it settles on, the way the key is
					// rekeyed there too — the turn's own stamp is the honest one
					// while it streams.
					at: get_secs(),
					parts: Vec::new(),
					attachments: Vec::new(),
					// The box's own run answers nobody by name (`Message::reply_to`).
					reply: None,
				},
			}),
			live: broadcast::channel(1024).0,
			done: watch::channel(false).0,
			cancel: watch::channel(false).0,
			ping_gate: Throttle::default(),
			progress: Mutex::new(Instant::now()),
		})
	}

	fn touch(&self) { *self.progress.mlock() = Instant::now(); }

	/// How long since the turn last said anything.
	pub fn idle(&self) -> Duration { self.progress.mlock().elapsed() }

	/// The turn as the transcript view shows it (`Transcript::pending`).
	///
	/// The display name is read **now** rather than when the turn started, the
	/// way the `user` view reads the model's name: a super who renames it from
	/// a phone is heard by the next fetch. So is the **preview** — the same one
	/// line a settled message carries ([`ViewMessage::preview`]), from the words
	/// said so far, so a device never shows a stale one.
	pub fn pending(&self) -> Pending {
		let mut msg = self.pending.mlock().msg.clone();
		msg.name = speaker_name(Role::Assistant, &msg.author);
		msg.preview = preview_now(&msg.content);
		msg
	}

	/// One SSE frame to whoever holds the POST body, if anyone does.
	fn frame(&self, data: &serde_json::Value) {
		self
			.live
			.send(Bytes::from(format!("data: {}\n\n", data)))
			.ok();
	}

	/// Tell the user's devices `pending` changed — at most once per
	/// [`PING_EVERY`] while words stream, first change at once. A step's end
	/// is not a token and does not ride this gate: it is a boundary
	/// ([`Turn::ping_boundary`]). The turn-end save's ping and the pen's
	/// release right after it settle everyone, so nothing trails.
	fn ping(&self) {
		if self.ping_gate.open(PING_EVERY) {
			self.ping_send();
		}
	}

	/// The `socket::ping` itself, ungated: what [`Turn::ping`] sends when the
	/// rate allows, and what [`Turn::ping_boundary`] sends whether it does or
	/// not.
	fn ping_send(&self) {
		// The asker is the author: a turn still streaming has saved nothing,
		// so the newest word in the room is their question
		// (`conversation::view::last_speaker`) and this refetch is not news
		// for their own pocket — which is what keeps the settled answer's
		// wake from being held behind it (`common::push::news`).
		socket::ping(
			&self.user,
			&format!("conversations/{}", self.conversation),
			Some(&self.user),
		);
	}

	/// A boundary's ping: sent whatever the gate says, and it starts the
	/// gate's clock from there, so the next throttled ping is a full
	/// [`PING_EVERY`] later. A token stream needs no such thing — its next
	/// token is its trailing edge — but a step's end is not a token. The
	/// upstream's call frames are suppressed and the `finish_reason` frame
	/// carries no words (`proxy::process_sse_line`), so without this the last
	/// words before a call, and the chips themselves, sat untold on every
	/// device for the whole tool run (the owner's report, 2026-10-07: her
	/// thinking cut mid-sentence while four `web_search` calls ran).
	fn ping_boundary(&self) {
		self.ping_send();
		self.ping_gate.rearm();
	}

	/// An upstream delta chunk: the raw frame to any plain client, the
	/// text and thinking folded into `pending`, a ping when it grew.
	pub fn delta(
		&self,
		data: &serde_json::Value,
		content: Option<&str>,
		thinking: Option<&str>,
	) {
		// Any frame from upstream is a sign of life, words in it or not.
		self.touch();
		self.frame(data);
		let content = content.filter(|c| !c.is_empty());
		let thinking = thinking.filter(|t| !t.is_empty());
		if content.is_none() && thinking.is_none() {
			return;
		}
		{
			let mut p = self.pending.mlock();
			// Thinking first: a step thinks, then says. (Frames arrive as
			// separate deltas in practice; this is the order when one carries
			// both, and it is the order `view::project` folds a saved step in.)
			if let Some(t) = thinking {
				p.push_thinking(t);
			}
			if let Some(c) = content {
				p.push_text(c);
			}
		}
		self.ping();
	}

	/// A proxy-made note: streamed like a token, part of the answer.
	pub fn note(&self, text: &str) {
		self.touch();
		self.frame(&delta_json(text, false));
		self.pending.mlock().push_text(text);
		self.ping();
	}

	/// The calls a tool batch is about to run: a tools part, every chip
	/// still unfinished. Nothing rides the plain stream, and nothing of the
	/// box's own rides the thinking (`proxy::process_upstream_stream`): the
	/// chips are the reading, and the model's own words the rest.
	///
	/// This is a **boundary** ping ([`Turn::ping_boundary`]), not a throttled
	/// one: the upstream's call frames are suppressed and the `finish_reason`
	/// frame carries no words, so the tokens just before the call pinged last
	/// — without this the chips and those words sit untold for the whole run
	/// (the owner's report, 2026-10-07).
	pub fn tool_start(&self, calls: &[ToolCall]) {
		self.touch();
		{
			let mut p = self.pending.mlock();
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
		self.ping_boundary();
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
		self.touch();
		let mut p = self.pending.mlock();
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
	/// One pen per **conversation** (`docs/tavla.md` §4): two people in a room
	/// share it, so the second mention is never a 409 that loses a message.
	inner: Mutex<HashMap<String, Arc<Turn>>>,
}

impl Turns {
	pub fn new() -> Arc<Self> { Arc::new(Self::default()) }

	/// Register a turn for `conversation`, or hand back the one already
	/// running there. `user` rides the turn (whose tools, whose media, whose
	/// answer this is); the pen is the conversation's. `node` is the key its
	/// `pending` will carry, and `author` the name the box's answers are
	/// signed with — its `pending`'s speaker (`docs/tavla.md` §0).
	pub fn start(
		&self,
		user: &str,
		conversation: &str,
		anchor: Option<String>,
		node: String,
		author: &str,
	) -> Result<Arc<Turn>, Arc<Turn>> {
		let mut map = self.inner.mlock();
		let key = conversation.to_string();
		if let Some(running) = map.get(&key) {
			return Err(running.clone());
		}
		let turn = Turn::new(user, conversation, anchor, node, author);
		map.insert(key, turn.clone());
		Ok(turn)
	}

	pub fn get(&self, conversation: &str) -> Option<Arc<Turn>> {
		self.inner.mlock().get(conversation).cloned()
	}

	pub fn is_running(&self, conversation: &str) -> bool {
		self.get(conversation).is_some()
	}

	/// Is `turn` still the one on record for its conversation? The record
	/// is the pen: a turn that was reaped or stopped past its grace has
	/// lost it, and must not write the file any more.
	pub fn holds(&self, turn: &Arc<Turn>) -> bool {
		self
			.inner
			.mlock()
			.get(&turn.conversation)
			.is_some_and(|t| Arc::ptr_eq(t, turn))
	}

	/// Take `turn` off the registry — only if it is still the one there, so
	/// a slow finish never evicts a successor. Answers whether it was.
	///
	/// The caller keeps it on the record until its last write has landed
	/// (`proxy::TurnState::finish`): the registry is the pen, so an edit door
	/// is refused for the whole life of the turn, and a drop can never be
	/// read from a file the turn's own write has not reached yet.
	pub fn finish(&self, turn: &Arc<Turn>) -> bool {
		let mut map = self.inner.mlock();
		if map
			.get(&turn.conversation)
			.is_some_and(|t| Arc::ptr_eq(t, turn))
		{
			map.remove(&turn.conversation);
			return true;
		}
		false
	}

	/// Take every turn silent for `ttl` or longer off the registry: each
	/// is told to stop (a loop still out there ends without the pen),
	/// its followers are let go, and every member's devices refetch — the
	/// transcript they were watching is no longer answering. Answers
	/// what was reaped.
	pub fn reap(&self, ttl: Duration, writer: Option<&Writer>) -> Vec<Arc<Turn>> {
		let stale: Vec<Arc<Turn>> = {
			let mut map = self.inner.mlock();
			let keys: Vec<_> = map
				.iter()
				.filter(|(_, t)| t.idle() >= ttl)
				.map(|(k, _)| k.clone())
				.collect();
			keys.iter().filter_map(|k| map.remove(k)).collect()
		};
		for turn in &stale {
			log::warn!(
				"conversation {} said nothing for {}s; freeing it",
				turn.conversation,
				turn.idle().as_secs()
			);
			turn.cancel();
			turn.end();
			let members = room(writer, turn);
			// The box is the author of the ending — the turn stopped answering
			// — so no member is left out of the wake.
			let author = assistant_name();
			socket::ping_users(
				members.iter().map(String::as_str),
				"conversations",
				Some(&author),
				[],
			);
			socket::ping_users(
				members.iter().map(String::as_str),
				&format!("conversations/{}", turn.conversation),
				Some(&author),
				[],
			);
		}
		stale
	}

	/// The reaper: every [`REAP_EVERY`], [`reap`](Self::reap) what has
	/// been silent for [`TURN_TTL`]. Runs until shutdown.
	pub async fn reaper(
		self: Arc<Self>,
		writer: Option<Writer>,
		mut shutdown_rx: watch::Receiver<()>,
	) {
		let mut tick = tokio::time::interval(REAP_EVERY);
		// The first tick is immediate, and nothing is running at boot.
		tick.tick().await;
		loop {
			tokio::select! {
				_ = shutdown_rx.changed() => break,
				_ = tick.tick() => {
					self.reap(TURN_TTL, writer.as_ref());
				},
			}
		}
	}
}

/// Who hears that a turn left the registry: the room's people, or the person
/// whose turn it was when this box has no log to ask (`docs/tavla.md` §2).
fn room(writer: Option<&Writer>, turn: &Turn) -> Vec<String> {
	let Some(writer) = writer else {
		return vec![turn.user.clone()];
	};
	writer
		.spine
		.rlock()
		.fold()
		.members_of(&turn.conversation, &turn.user)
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
			.start(
				"anna",
				"babab_babab",
				Some("babad".into()),
				"bafab".into(),
				"box",
			)
			.unwrap();

		// Fresh: an empty assistant message with the minted node, the moment the
		// answer started, and the name the box's answers are signed with — with
		// the assistant's own display name on `name`, read at every fetch. (No
		// `parts` key while there are none — the field is skipped when empty.)
		// The stamp is a placeholder the way the key is: the finishing save
		// dates the message by the node it settles on.
		let p = serde_json::to_value(turn.pending()).unwrap();
		let at = p["at"].as_u64().expect("a pending carries when it started");
		assert!(at > 0);
		let mut keys: Vec<String> =
			p.as_object().expect("an object").keys().cloned().collect();
		keys.sort();
		assert_eq!(
			keys,
			["at", "author", "content", "name", "node", "role"],
			"pending is message-shaped: {p}"
		);
		assert_eq!(p["role"], "assistant");
		assert_eq!(p["content"], "");
		assert_eq!(p["node"], "bafab");
		assert_eq!(p["author"], "box", "the name the box's answers carry");
		assert_eq!(
			p["name"],
			crate::conversation::view::assistant_name(),
			"and the name a device shows for it"
		);

		turn.delta(&json!({}), Some("Let me look. "), Some("hmm"));

		// **A blank chunk opens no part — it grows the one already open** (the
		// owner's reports of 2026-10-04 and 2026-10-07, one rule). `"\n\n"` is
		// what a box writes between a thought and a call: with a text part open it
		// is a byte she said and lands in that part and in `content`, byte for byte
		// — the save never trims it (`proxy.rs`'s `content_accum` →
		// `Message::assistant`), so dropping it here is what collapsed her
		// paragraph breaks mid-stream. (`view::has_words` still keeps a blank from
		// *opening* a part; the cell below pins that half.)
		turn.delta(&json!({}), Some("\n\n"), None);
		let p = turn.pending();
		assert_eq!(p.parts.len(), 2, "…and opened none: {:?}", p.parts);
		assert_eq!(
			p.content, "Let me look. \n\n",
			"the blank grew the open text part and `content`"
		);

		turn.tool_start(&[call("jarob", "find_photos")]);
		turn.tool_progress("jarob", &json!({ "status": "searching" }));

		let p = turn.pending();
		assert_eq!(p.content, "Let me look. \n\n");
		assert_eq!(p.parts.len(), 3, "thinking, text, then the chips");
		assert!(matches!(&p.parts[0], Part::Reasoning { text } if text == "hmm"));
		match &p.parts[2] {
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
		assert_eq!(p.content, "Let me look. \n\nFound it");
		assert_eq!(
			p.preview, "Let me look. Found it",
			"and the pending carries the same one line a settled message does"
		);
		assert_eq!(p.parts.len(), 4, "text after tools starts a new part");
		match &p.parts[2] {
			Part::Tools { tools } => {
				assert!(tools[0].done);
				assert_eq!(tools[0].result.as_deref(), Some("[1]"));
			},
			other => panic!("expected tools, got {other:?}"),
		}
		// A result for a chip nobody started goes nowhere, quietly.
		turn.tool_result("nope", "x");

		// The serialized shape is exactly a `messages` entry — thinking is a
		// part of it, not a field beside it.
		let v = serde_json::to_value(turn.pending()).unwrap();
		assert_eq!(v["role"], "assistant");
		assert_eq!(v["node"], "bafab");
		assert_eq!(v["at"].as_u64(), Some(at), "the turn's own stamp stands");
		assert!(v.get("thinking").is_none());
		assert_eq!(v["parts"][0]["kind"], "reasoning");
		assert_eq!(v["parts"][1]["kind"], "text");
		assert_eq!(v["parts"][2]["kind"], "tools");
		// **The streaming part is the settled shape** (`view::Part::Text`): her
		// words once in the part, no `full`, no `segs` — nothing for a device to
		// strip once the turn lands.
		assert_eq!(
			v["parts"][1],
			json!({"kind": "text", "text": "Let me look. \n\n"}),
			"a text part on the wire is exactly its words: {v}"
		);
	}

	/// **A blank delta grows an open text part, and opens none itself** — the two
	/// halves of one rule (`turns.rs::push_text`, `view::has_words`).
	///
	/// *Grows*: the save keeps every byte of a step's content (`proxy.rs`'s
	/// `content_accum` → `Message::assistant`, folded whole by `view::fold_span`),
	/// and the live fold dropping a blank delta is what collapsed her paragraph
	/// breaks and fences until the answer landed (the owner's report, 2026-10-07).
	///
	/// *Opens none*: a blank landing where no text part is open — before the first
	/// word, or after a thought or a call — is no step of its own, so the empty
	/// plate under her name (the owner's report, 2026-10-04) cannot come back.
	#[tokio::test]
	async fn a_blank_delta_grows_an_open_text_part_and_opens_none() {
		let turns = Turns::new();
		let turn = turns
			.start("anna", "babab", None, "bafab".into(), "box")
			.unwrap();

		// Nothing open yet: a blank says nothing and opens nothing.
		turn.delta(&json!({}), Some("\n\n"), None);
		let p = turn.pending();
		assert_eq!(p.content, "", "no text part to grow: {p:?}");
		assert!(p.parts.is_empty(), "and none opened: {:?}", p.parts);

		// An open text part: the blank is a byte she said, in `content` and in
		// the part — exactly the bytes the save would carry.
		turn.delta(&json!({}), Some("one"), None);
		turn.delta(&json!({}), Some("\n\n"), None);
		turn.delta(&json!({}), Some("two"), None);
		let p = turn.pending();
		assert_eq!(p.content, "one\n\ntwo");
		assert_eq!(p.parts.len(), 1, "one text part, grown: {:?}", p.parts);
		assert!(
			matches!(&p.parts[0], Part::Text { text } if text == "one\n\ntwo"),
			"the blank is in the part, byte for byte: {:?}",
			p.parts
		);

		// After a call: the blank opens nothing and grows nothing — the empty
		// plate stays fixed (the 2026-10-04 rule, kept).
		turn.tool_start(&[call("jarob", "weather")]);
		turn.delta(&json!({}), Some("\n\n"), None);
		let p = turn.pending();
		assert_eq!(p.content, "one\n\ntwo", "a blank after chips says nothing");
		assert_eq!(p.parts.len(), 2, "…and opened no third part: {:?}", p.parts);
	}

	#[tokio::test]
	async fn a_plain_client_gets_frames_then_done_and_no_replay() {
		let turns = Turns::new();
		let turn = turns
			.start("anna", "babab", None, "bafab".into(), "box")
			.unwrap();

		// Subscribed before the first token — the POST's own timeline.
		let mut live = Box::pin(turn.follow());
		turn.delta(
			&json!({ "choices": [{ "delta": { "content": "one" } }] }),
			Some("one"),
			None,
		);
		assert_eq!(
			text(live.next().await.unwrap()),
			"data: {\"choices\":[{\"delta\":{\"content\":\"one\"}}]}\n\n"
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

	/// **One pen per conversation** (`docs/tavla.md` §4): the second person in
	/// a room asking does not run a second turn — the registry is keyed by the
	/// conversation alone, so whoever asks first is the one answering, and the
	/// caller decides what the second ask becomes (a 409 for a one-to-one, a
	/// saved-and-queued message for a room).
	#[tokio::test]
	async fn one_turn_per_conversation_and_finish_is_exact() {
		let turns = Turns::new();
		let first = turns
			.start("anna", "babab", None, "bafab".into(), "box")
			.unwrap();
		let again = turns.start("anna", "babab", None, "bafab".into(), "box");
		assert!(Arc::ptr_eq(again.as_ref().err().unwrap(), &first));
		// Another person, same conversation: the room shares the pen, so their
		// ask meets the running turn rather than starting a second one.
		let other = turns.start("bo", "babab", None, "bafab".into(), "box");
		assert!(Arc::ptr_eq(other.as_ref().err().unwrap(), &first));
		assert_eq!(first.user, "anna", "the turn still runs for whoever asked");
		assert!(turns.is_running("babab"));

		turns.finish(&first);
		assert!(!turns.is_running("babab"));
		// Finishing a turn that was already replaced leaves the successor.
		let second = turns
			.start("bo", "babab", None, "bafab".into(), "box")
			.unwrap();
		turns.finish(&first);
		assert!(turns.get("babab").is_some_and(|t| Arc::ptr_eq(&t, &second)));
	}

	#[tokio::test]
	async fn cancel_and_finished_wake_their_waiters() {
		let turns = Turns::new();
		let turn = turns
			.start("anna", "babab", None, "bafab".into(), "box")
			.unwrap();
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

		// A boundary re-arms the gate ([`Throttle::rearm`]): the clock moves
		// to now, so the next `open` is a full interval behind the boundary,
		// not behind the token that pinged last.
		let was = *gate.0.mlock();
		std::thread::sleep(Duration::from_millis(1));
		gate.rearm();
		assert!(*gate.0.mlock() > was, "rearm moves the gate's clock to now");
		assert!(!gate.open(every), "and the interval runs from there");
		std::thread::sleep(every);
		assert!(gate.open(every));
	}
}
