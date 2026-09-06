//! Running turns, owned by the box rather than by a connection.
//!
//! A turn used to live exactly as long as the response body that started
//! it: the client closing the tab was the Stop button. Now the loop writes
//! into a [`Turn`] — a replay log of every event it has emitted plus a
//! wake-up for whoever is following — and a connection is just one
//! follower. Close the app and the answer keeps coming; open it on another
//! device and [`Turn::follow`] replays what was said so far and then
//! streams the rest. Stop is its own word ([`Turn::cancel`]).
//!
//! Every event lands twice: in the log, where [`Turn::snapshot`] and
//! [`Turn::follow`] read it, and on the user's sockets as a `turns/<id>`
//! broadcast carrying its index in that log — so a device following over
//! `/tavla/stream` can tell a gap from a duplicate and re-request the
//! snapshot when it missed one.
//!
//! The registry holds one turn per conversation per user: the second
//! device asking the same conversation to answer while it already is gets
//! a 409, and the file save is never raced.

use std::{
	collections::HashMap,
	sync::{Arc, Mutex},
};

use bytes::Bytes;
use futures::Stream;
use serde::Serialize;
use tokio::sync::watch;

use crate::socket;

#[derive(Clone, Copy, Default, Debug)]
struct Progress {
	/// Events in the log so far.
	len: usize,
	/// No more will come.
	done: bool,
}

/// One thing a turn said.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TurnEvent {
	/// `None` for an OpenAI delta chunk; otherwise `anchor`, `tool_start`,
	/// `tool_progress`, `tool_result`, `turn_end`.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub event: Option<String>,
	pub data: serde_json::Value,
}

impl TurnEvent {
	/// The event as one SSE frame: `event: <name>` when named, then `data:`.
	fn to_sse(&self) -> Bytes {
		let frame = match &self.event {
			Some(name) => format!("event: {}\ndata: {}\n\n", name, self.data),
			None => format!("data: {}\n\n", self.data),
		};
		Bytes::from(frame)
	}
}

/// The whole log so far, `turns/<id>` on the stream. `next` is the index
/// the next broadcast will carry.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Snapshot {
	pub events: Vec<TurnEvent>,
	pub next: usize,
	pub done: bool,
}

impl Snapshot {
	/// What `turns/<id>` answers when nothing is running there.
	pub fn empty() -> Self {
		Self {
			events: Vec::new(),
			next: 0,
			done: true,
		}
	}
}

/// One event as it rides the socket: where in the log it sits, then the
/// event itself flattened in.
#[derive(Serialize)]
struct Broadcast<'a> {
	i: usize,
	#[serde(flatten)]
	event: &'a TurnEvent,
}

pub struct Turn {
	pub user: String,
	pub conversation: String,
	/// Key of the node this turn continues from — the last message the
	/// client had before it. A view of a running conversation stops here;
	/// the live stream is the rest.
	pub anchor: Option<String>,
	log: Mutex<Vec<TurnEvent>>,
	progress: watch::Sender<Progress>,
	cancel: watch::Sender<bool>,
}

impl std::fmt::Debug for Turn {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Turn")
			.field("user", &self.user)
			.field("conversation", &self.conversation)
			.field("anchor", &self.anchor)
			.field("events", &self.log.lock().map(|l| l.len()).unwrap_or(0))
			.field("done", &self.is_done())
			.field("cancelled", &self.is_cancelled())
			.finish()
	}
}

/// One row of the `turns` view.
#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct TurnInfo {
	pub conversation: String,
	pub anchor: Option<String>,
}

impl Turn {
	fn new(user: &str, conversation: &str, anchor: Option<String>) -> Arc<Self> {
		Arc::new(Self {
			user: user.to_string(),
			conversation: conversation.to_string(),
			anchor,
			log: Mutex::new(Vec::new()),
			progress: watch::channel(Progress::default()).0,
			cancel: watch::channel(false).0,
		})
	}

	pub fn info(&self) -> TurnInfo {
		TurnInfo {
			conversation: self.conversation.clone(),
			anchor: self.anchor.clone(),
		}
	}

	/// Append one event for every follower, present and future, and tell
	/// the user's sockets. Never fails: a turn with nobody watching is
	/// still a turn.
	pub fn emit(&self, event: TurnEvent) {
		let mut log = self.log.lock().unwrap();
		let i = log.len();
		log.push(event.clone());
		let len = log.len();
		drop(log);
		self.progress.send_modify(|p| p.len = len);
		socket::broadcast(
			&self.user,
			&format!("turns/{}", self.conversation),
			&Broadcast { i, event: &event },
		);
	}

	/// Nothing more will be said: followers finish their replay and close.
	pub fn end(&self) { self.progress.send_modify(|p| p.done = true); }

	pub fn is_done(&self) -> bool { self.progress.borrow().done }

	/// Everything said so far, in one piece. `done` is read after the log:
	/// `end` only ever follows the last `emit`, so a snapshot that says done
	/// has every event.
	pub fn snapshot(&self) -> Snapshot {
		let events = self.log.lock().unwrap().clone();
		Snapshot {
			next: events.len(),
			events,
			done: self.is_done(),
		}
	}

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
		let mut rx = self.progress.subscribe();
		while !rx.borrow_and_update().done {
			if rx.changed().await.is_err() {
				return;
			}
		}
	}

	/// Everything said so far, then everything still to come, as SSE, and
	/// `data: [DONE]` once the turn has ended — the terminator a plain
	/// OpenAI client waits for (upstream's is never logged).
	///
	/// With `caught_up`, an `event: caught_up` frame is emitted once right
	/// after the replay — so a client attaching mid-turn can show the
	/// backlog at once and pace only the live tail. Reading the log and
	/// marking it seen happen under one version, so an event landing
	/// between the two is never skipped.
	pub fn follow(
		self: &Arc<Self>,
		caught_up: bool,
	) -> impl Stream<Item = Bytes> + Send + use<> {
		let turn = self.clone();
		let rx = self.progress.subscribe();
		let mark_at = caught_up.then(|| rx.borrow().len);
		futures::stream::unfold(
			(turn, 0usize, rx, mark_at, false),
			|(turn, cursor, mut rx, mark_at, ended)| async move {
				if ended {
					return None;
				}
				loop {
					if mark_at == Some(cursor) {
						let mark = Bytes::from_static(b"event: caught_up\ndata: {}\n\n");
						return Some((mark, (turn, cursor, rx, None, false)));
					}
					let p = *rx.borrow_and_update();
					if cursor < p.len {
						let event = turn.log.lock().unwrap()[cursor].to_sse();
						return Some((event, (turn, cursor + 1, rx, mark_at, false)));
					}
					if p.done {
						let done = Bytes::from_static(b"data: [DONE]\n\n");
						return Some((done, (turn, cursor, rx, None, true)));
					}
					if rx.changed().await.is_err() {
						return None;
					}
				}
			},
		)
	}
}

#[derive(Default)]
pub struct Turns {
	inner: Mutex<HashMap<(String, String), Arc<Turn>>>,
}

impl Turns {
	pub fn new() -> Arc<Self> { Arc::new(Self::default()) }

	/// Register a turn for `conversation`, or hand back the one already
	/// running there.
	pub fn start(
		&self,
		user: &str,
		conversation: &str,
		anchor: Option<String>,
	) -> Result<Arc<Turn>, Arc<Turn>> {
		let mut map = self.inner.lock().unwrap();
		let key = (user.to_string(), conversation.to_string());
		if let Some(running) = map.get(&key) {
			return Err(running.clone());
		}
		let turn = Turn::new(user, conversation, anchor);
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

	/// What `user` has running right now, for the sidebar's spinners.
	pub fn running(&self, user: &str) -> Vec<TurnInfo> {
		let mut rows: Vec<TurnInfo> = self
			.inner
			.lock()
			.unwrap()
			.values()
			.filter(|t| t.user == user)
			.map(|t| t.info())
			.collect();
		rows.sort_by(|a, b| a.conversation.cmp(&b.conversation));
		rows
	}
}

#[cfg(test)]
mod tests {
	use futures::StreamExt;
	use serde_json::json;

	use super::*;

	fn delta(s: &str) -> TurnEvent {
		TurnEvent {
			event: None,
			data: json!({ "choices": [{ "delta": { "content": s } }] }),
		}
	}

	fn named(name: &str, data: serde_json::Value) -> TurnEvent {
		TurnEvent {
			event: Some(name.to_string()),
			data,
		}
	}

	fn text(b: Bytes) -> String { String::from_utf8(b.to_vec()).unwrap() }

	const MARK: &str = "event: caught_up\ndata: {}\n\n";
	const DONE: &str = "data: [DONE]\n\n";

	#[tokio::test]
	async fn a_follower_gets_the_backlog_then_the_live_tail() {
		let turns = Turns::new();
		let turn = turns.start("anna", "babab", Some("babab".into())).unwrap();
		turn.emit(delta("one"));
		turn.emit(named("tool_start", json!({ "calls": [] })));

		// Attached mid-turn: the two said so far, the mark, then what comes.
		let mut late = Box::pin(turn.follow(true));
		assert_eq!(late.next().await.unwrap(), delta("one").to_sse());
		assert_eq!(
			text(late.next().await.unwrap()),
			"event: tool_start\ndata: {\"calls\":[]}\n\n"
		);
		assert_eq!(text(late.next().await.unwrap()), MARK);

		let t2 = turn.clone();
		let writer = tokio::spawn(async move {
			t2.emit(delta("three"));
			t2.end();
		});
		assert_eq!(late.next().await.unwrap(), delta("three").to_sse());
		// The terminator plain OpenAI clients wait for, then nothing.
		assert_eq!(text(late.next().await.unwrap()), DONE);
		assert!(late.next().await.is_none());
		writer.await.unwrap();

		// A follower from the very start gets the mark first.
		let got: Vec<String> = turn.follow(true).map(text).collect().await;
		// (mark_at was taken at subscribe time — here the log is full, so the
		// mark comes after the replay, like above)
		assert_eq!(got, [
			text(delta("one").to_sse()),
			"event: tool_start\ndata: {\"calls\":[]}\n\n".to_string(),
			text(delta("three").to_sse()),
			MARK.to_string(),
			DONE.to_string(),
		]);
	}

	#[tokio::test]
	async fn the_mark_leads_when_nothing_was_said_yet() {
		let turns = Turns::new();
		let turn = turns.start("anna", "dabab", None).unwrap();
		let mut f = Box::pin(turn.follow(true));
		turn.emit(delta("a"));
		turn.end();
		let got: Vec<String> = (&mut f).map(text).collect().await;
		assert_eq!(got, [
			MARK.to_string(),
			text(delta("a").to_sse()),
			DONE.to_string()
		]);

		// And no mark at all when none was asked for.
		let got: Vec<String> = turn.follow(false).map(text).collect().await;
		assert_eq!(got, [text(delta("a").to_sse()), DONE.to_string()]);
	}

	#[tokio::test]
	async fn a_snapshot_is_the_whole_log_and_whether_it_is_over() {
		let turns = Turns::new();
		let turn = turns.start("anna", "babab", None).unwrap();
		assert_eq!(turn.snapshot(), Snapshot {
			events: vec![],
			next: 0,
			done: false
		});

		turn.emit(named("anchor", json!({ "node": "babad" })));
		turn.emit(delta("hi"));
		let snap = turn.snapshot();
		assert_eq!(snap.next, 2);
		assert!(!snap.done);
		assert_eq!(snap.events, [
			named("anchor", json!({ "node": "babad" })),
			delta("hi")
		]);
		// A delta has no `event` on the wire; a named one does.
		let v = serde_json::to_value(&snap).unwrap();
		assert_eq!(v["events"][0]["event"], "anchor");
		assert!(v["events"][1].get("event").is_none());
		assert_eq!(
			v["events"][1]["data"]["choices"][0]["delta"]["content"],
			"hi"
		);

		turn.end();
		let snap = turn.snapshot();
		assert!(snap.done);
		assert_eq!(snap.next, 2);
		assert_eq!(Snapshot::empty(), Snapshot {
			events: vec![],
			next: 0,
			done: true
		});
	}

	#[test]
	fn a_broadcast_is_the_event_with_its_index() {
		let event = named("turn_end", json!({ "node": null, "stopped": false }));
		let v = serde_json::to_value(Broadcast {
			i: 4,
			event: &event,
		})
		.unwrap();
		assert_eq!(
			v,
			json!({
				"i": 4,
				"event": "turn_end",
				"data": { "node": null, "stopped": false }
			})
		);
		let event = delta("x");
		let v = serde_json::to_value(Broadcast {
			i: 0,
			event: &event,
		})
		.unwrap();
		assert_eq!(v, json!({ "i": 0, "data": event.data }));
	}

	#[tokio::test]
	async fn one_turn_per_conversation_and_finish_is_exact() {
		let turns = Turns::new();
		let first = turns.start("anna", "babab", None).unwrap();
		let again = turns.start("anna", "babab", None);
		assert!(Arc::ptr_eq(again.as_ref().err().unwrap(), &first));
		// Another user, same id: their own conversation, their own turn.
		assert!(turns.start("bo", "babab", None).is_ok());
		assert_eq!(turns.running("anna").len(), 1);
		assert_eq!(turns.running("anna")[0].conversation, "babab");

		turns.finish(&first);
		assert!(!turns.is_running("anna", "babab"));
		// Finishing a turn that was already replaced leaves the successor.
		let second = turns.start("anna", "babab", None).unwrap();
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
		let turn = turns.start("anna", "babab", None).unwrap();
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
}
