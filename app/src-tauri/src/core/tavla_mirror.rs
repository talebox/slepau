//! **The app's per-family tavla mirror** — what this device has of each
//! conversation, so a page can be answered here when the box can't be asked.
//!
//! Tavla's conversation state belongs to the core, and the webview only draws
//! a **window** over it (`view::project_window` on the box). So the core has
//! to hold enough of each transcript to answer that window offline, and this
//! is it.
//!
//! **A node's text is immutable** — an edit forks — so a message is a
//! resource with a key and never a version to reconcile. Only the order,
//! `head`, `pending`, `seq` and a member's `seen` move. That is what makes a
//! chunk-style mirror the right shape here: messages go in by key, set-if-
//! absent, and the *order* the box actually said is kept beside them as
//! **runs** — one contiguous stretch of keys per answer, merged when two
//! touch. A drawn page is then the run that holds the anchor, sliced around
//! it — never an index into a list this device re-sliced on its own.
//!
//! Per conversation, held:
//!
//! - `messages`: key → the `ViewMessage` the box sent, verbatim.
//! - `runs`: each answer's own stretch of keys, with its `before` key and its
//!   `has_before`/`has_after`.
//! - `head`, `pending`, `seq`, `checked_at`, plus the header a transcript
//!   answer carries (`title`, `effort`, `effort_used`).
//!
//! A total byte budget per family evicts whole conversations least-recently-
//! used, the way [`crate::blob_cache`] does its own LRU. A conversation that
//! is evicted is simply not here; nothing claims otherwise.

use std::{
	collections::HashMap,
	fs::{self, File},
	io::{self, Write},
	path::{Path, PathBuf},
};

use log::{debug, warn};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How much of every conversation the app keeps for offline pages. Text is
/// cheap; 16 MiB holds a long history and still leaves the media cache its
/// room.
const CAP: u64 = 16 * 1024 * 1024;

/// **One answer's own contiguous stretch of keys**, exactly as the box said
/// it — never adjacency this device invented.
///
/// `before` is the key of the displayed message just above `keys[0]` (so a
/// page slice can carry its own context and the day label or burst clock
/// does not fire at a boundary the window did not earn), and `has_before` /
/// `has_after` are the box's own word about what lies beyond the stretch.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
struct Run {
	keys: Vec<String>,
	before: Option<String>,
	has_before: bool,
	has_after: bool,
}

impl Default for Run {
	fn default() -> Self {
		Self {
			keys: Vec::new(),
			before: None,
			has_before: false,
			has_after: false,
		}
	}
}

/// What this device holds of one conversation.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Conversation {
	title: String,
	effort: Option<String>,
	effort_used: Option<String>,
	head: Option<String>,
	pending: Option<Value>,
	seq: u64,
	/// Unix seconds of the last `conversations/<id>` answer absorbed here
	checked_at: u64,
	/// The LRU stamp: bumped on every read and every absorb.
	used: u64,
	/// An approximate on-disk size, for the byte budget.
	bytes: u64,
	/// Every message held, by its node key — the box's bytes, verbatim.
	messages: HashMap<String, Value>,
	/// The order(s) the box has told us about.
	runs: Vec<Run>,
}

/// The file's shape: the conversations and the LRU clock they were stamped
/// with.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Held {
	conversations: HashMap<String, Conversation>,
	clock: u64,
}

/// One family's tavla mirror, opened over its own file. In memory while the
/// app runs; [`Self::flush`] writes it whole, atomically.
pub struct TavlaMirror {
	path: PathBuf,
	cap: u64,
	conversations: HashMap<String, Conversation>,
	clock: u64,
	/// Nothing changed since the last flush.
	dirty: bool,
}

impl TavlaMirror {
	/// Opens (and creates the directory for) the mirror at `path`. A missing
	/// or torn file degrades to an empty mirror with a warning — it is a
	/// cache, and the box can refill it.
	pub fn open(path: impl Into<PathBuf>) -> io::Result<Self> {
		let path = path.into();
		if let Some(dir) = path.parent()
			&& !dir.as_os_str().is_empty()
		{
			fs::create_dir_all(dir)?;
		}
		let held = read(&path);
		debug!(
			"Tavla mirror '{}': {} conversations.",
			path.display(),
			held.conversations.len()
		);
		Ok(Self {
			path,
			cap: CAP,
			conversations: held.conversations,
			clock: held.clock,
			dirty: false,
		})
	}

	/// **Absorbs one `conversations/<id>` answer** — the whole view, the
	/// tail, or a page — into what this device holds.
	///
	/// Messages merge by key, **set-if-absent**: what we already hold for a
	/// key stands, because a node's text is immutable and a differing body
	/// under one key is a bug somewhere. The header (`head`, `pending`,
	/// `seq`, `title`, …) is the newest answer's word — except `pending`,
	/// which only an answer that holds the tail (`has_after: false`) may
	/// speak for. The answer's own stretch of keys goes in as a run, merged
	/// with any run it touches.
	///
	/// Returns how many message bodies arrived under a key already held with
	/// different bytes — each is warned, and this makes the count testable.
	pub fn absorb(&mut self, id: &str, answer: &Value) -> usize {
		let Some(obj) = answer.as_object() else {
			warn!("tavla: {id}'s answer isn't an object; not absorbing it.");
			return 0;
		};
		let Some(messages) = obj.get("messages").and_then(Value::as_array) else {
			warn!("tavla: {id}'s answer carries no message list; not absorbing it.");
			return 0;
		};
		// Every displayed message is one node's words. A message with no key
		// can't be held under one, and a run built across the gap it would
		// leave would claim an adjacency the box never said — so the whole
		// answer is refused, loudly.
		let mut keyed: Vec<(&str, &Value)> = Vec::with_capacity(messages.len());
		for m in messages {
			match m.get("node").and_then(Value::as_str) {
				Some(key) if !key.is_empty() => keyed.push((key, m)),
				_ => {
					warn!("tavla: a message in {id}'s answer names no node; not absorbing it.");
					return 0;
				},
			}
		}
		let before = obj.get("before").filter(|b| !b.is_null());
		let before_key = before
			.and_then(|b| b.get("node"))
			.and_then(Value::as_str)
			.filter(|key| !key.is_empty());
		let has_before = obj
			.get("has_before")
			.and_then(Value::as_bool)
			.unwrap_or(false);
		let has_after = obj
			.get("has_after")
			.and_then(Value::as_bool)
			.unwrap_or(false);

		let clock = self.tick();
		let conv = self.conversations.entry(id.to_owned()).or_default();
		conv.used = clock;
		conv.checked_at = now();

		let mut conflicts = 0;
		// The message above the page is a resource too: hold it, so a later
		// window whose slice starts here can carry its own `before`.
		if let (Some(key), Some(body)) = (before_key, before) {
			conflicts += hold(&mut conv.messages, key, body);
		}
		for (key, body) in &keyed {
			conflicts += hold(&mut conv.messages, key, body);
		}

		// What the box told us about the order, as one more run.
		if !keyed.is_empty() {
			let run = Run {
				keys: keyed.iter().map(|(key, _)| (*key).to_owned()).collect(),
				before: before_key.map(str::to_owned),
				has_before,
				has_after,
			};
			conv.runs = merge_runs(std::mem::take(&mut conv.runs), run);
		}

		// The header is the newest answer's word.
		if let Some(title) = obj.get("title").and_then(Value::as_str) {
			conv.title = title.to_owned();
		}
		set_opt(&mut conv.effort, obj.get("effort"));
		set_opt(&mut conv.effort_used, obj.get("effort_used"));
		if let Some(head) = obj.get("head") {
			conv.head = head.as_str().map(str::to_owned);
		}
		if let Some(seq) = obj.get("seq").and_then(Value::as_u64) {
			conv.seq = seq;
		}
		// **Only an answer that holds the tail can speak for `pending`**: a
		// page from the middle carries no turn's end, and taking its `null`
		// would blank a turn still in flight.
		if !has_after {
			conv.pending = obj.get("pending").filter(|p| !p.is_null()).cloned();
		}

		conv.bytes = size_of(conv);
		self.dirty = true;
		self.evict(id);
		conflicts
	}

	/// **Answers a page around `around` from here**, or fails with a
	/// sentence.
	///
	/// The run that holds `around` is the whole of the answer: its keys,
	/// sliced around the anchor when `limit` asks for fewer, with `before` /
	/// `has_before` / `has_after` taken from the slice's own edges (and the
	/// run's when a slice reaches them). An anchor no run holds is `Err` — a
	/// neighbouring page is never returned as if it were the one asked for,
	/// and neither is the whole view.
	pub fn page(
		&mut self,
		id: &str,
		around: &str,
		limit: Option<usize>,
	) -> Result<String, String> {
		let conv = self
			.conversations
			.get(id)
			.ok_or_else(|| format!("Nothing of conversation {id} is here yet."))?;
		if !conv
			.runs
			.iter()
			.any(|run| run.keys.iter().any(|key| key == around))
		{
			return Err(format!(
				"I don't have a page around {around} for conversation {id} here."
			));
		}
		let clock = self.tick();
		self.dirty = true;
		let conv = self.conversations.get_mut(id).expect("just checked");
		conv.used = clock;
		let run = conv
			.runs
			.iter()
			.find(|run| run.keys.iter().any(|key| key == around))
			.expect("just checked");
		let at = run
			.keys
			.iter()
			.position(|key| key == around)
			.expect("just checked");
		let (start, end) = window(run.keys.len(), at, limit);
		let messages: Vec<Value> = run.keys[start..end]
			.iter()
			.filter_map(|key| conv.messages.get(key).cloned())
			.collect();
		// The message just above the slice: the one we hold inside the run,
		// or the run's own `before` when the slice starts at the run's edge.
		let (before, has_before) = if start > 0 {
			(conv.messages.get(&run.keys[start - 1]).cloned(), true)
		} else if run.has_before {
			(
				run
					.before
					.as_ref()
					.and_then(|key| conv.messages.get(key))
					.cloned(),
				true,
			)
		} else {
			(None, false)
		};
		let has_after = end < run.keys.len() || run.has_after;
		// A turn in flight lives at the tail, so only a slice that reaches it
		// may carry one.
		let pending = if has_after {
			None
		} else {
			conv.pending.clone()
		};
		// `cached` is this side's own word that the box did not answer: the
		// socket has no header to hang `x-talebox-cached` on, so the marker
		// rides the transcript JSON like the box's other fields.
		Ok(
			serde_json::json!({
				"id": id,
				"seq": conv.seq,
				"title": conv.title,
				"effort": conv.effort,
				"effort_used": conv.effort_used,
				"head": conv.head,
				"messages": messages,
				"pending": pending,
				"before": before,
				"has_before": has_before,
				"has_after": has_after,
				"cached": true,
			})
			.to_string(),
		)
	}

	/// Persists. Cheap enough for the flush loop and for exit.
	pub fn flush(&mut self) -> io::Result<()> {
		if !self.dirty {
			return Ok(());
		}
		let held = Held {
			conversations: std::mem::take(&mut self.conversations),
			clock: self.clock,
		};
		let json = serde_json::to_string(&held).expect("the tavla mirror serializes");
		// Temp file, fsync, rename over: a torn write costs a round trip,
		// never a wrong room. The same dance `client::cache` does.
		let tmp = tmp_path(&self.path);
		let written = File::create(&tmp).and_then(|mut file| {
			file.write_all(json.as_bytes())?;
			file.sync_all()
		});
		if let Err(err) = written {
			fs::remove_file(&tmp).ok();
			return Err(err);
		}
		fs::rename(&tmp, &self.path)?;
		if let Some(dir) = self.path.parent()
			&& let Ok(dir) = File::open(dir)
		{
			dir.sync_all().ok();
		}
		self.conversations = held.conversations;
		self.dirty = false;
		Ok(())
	}

	/// One LRU stamp. Reads (page asks) and absorbs both take one, so the
	/// room least recently touched is the first to go.
	fn tick(&mut self) -> u64 {
		self.clock += 1;
		self.clock
	}

	/// Drops whole conversations, least-recently-used first, until the family
	/// fits its budget again. **The answer's own conversation is never the
	/// one evicted** — it is the one just named — and a family holding only
	/// that one may sit over the cap rather than lose the room being read.
	fn evict(&mut self, keep: &str) {
		loop {
			let total: u64 = self.conversations.values().map(|conv| conv.bytes).sum();
			if total <= self.cap {
				return;
			}
			let victim = self
				.conversations
				.iter()
				.filter(|(id, _)| id.as_str() != keep)
				.min_by_key(|(_, conv)| conv.used)
				.map(|(id, _)| id.clone());
			match victim {
				Some(id) => {
					debug!("Tavla mirror: dropping conversation {id} for room.");
					self.conversations.remove(&id);
					self.dirty = true;
				},
				None => return,
			}
		}
	}
}

/// Holds one message under its key, set-if-absent. A differing body under a
/// key we already hold is kept as it stands and warned: a node's text is
/// immutable, so two bodies under one key is a bug somewhere and silence
/// would hide it. Returns 1 when it warned.
fn hold(messages: &mut HashMap<String, Value>, key: &str, body: &Value) -> usize {
	match messages.get(key) {
		None => {
			messages.insert(key.to_owned(), body.clone());
			0
		},
		Some(held) if held != body => {
			warn!("tavla: the box sent a different body for node {key}; keeping what we hold.");
			1
		},
		Some(_) => 0,
	}
}

/// One answer's run folded into what we hold: every run it touches is merged
/// with it, and the merge is repeated until nothing else touches.
fn merge_runs(runs: Vec<Run>, run: Run) -> Vec<Run> {
	let mut runs = runs;
	let mut run = run;
	let mut at = 0;
	while at < runs.len() {
		if touches(&runs[at], &run) {
			let old = runs.swap_remove(at);
			run = combine(old, run);
			// `run` may now touch a run on either side; start over.
			at = 0;
		} else {
			at += 1;
		}
	}
	runs.push(run);
	runs
}

/// Do two runs touch? Either they share a key, or the last key of one is the
/// `before` of the other — the only adjacencies an answer can state.
fn touches(a: &Run, b: &Run) -> bool {
	b.before
		.as_deref()
		.is_some_and(|key| a.keys.last().map(String::as_str) == Some(key))
		|| a
			.before
			.as_deref()
			.is_some_and(|key| b.keys.last().map(String::as_str) == Some(key))
		|| a.keys.iter().any(|key| b.keys.contains(key))
}

/// Two touching runs as one. The order is the one the answers imply — a
/// `before` link first, then whichever run's first key the other does not
/// hold — and the union's leading edge is the run that owns its first key,
/// its trailing edge the run that owns its last.
fn combine(a: Run, b: Run) -> Run {
	let a_first = a.keys.first().map(String::as_str);
	let b_first = b.keys.first().map(String::as_str);
	let (first, second) = if b.before.as_deref() == a.keys.last().map(String::as_str) {
		(a, b)
	} else if a.before.as_deref() == b.keys.last().map(String::as_str) {
		(b, a)
	} else if let (Some(a_first), Some(b_first)) = (a_first, b_first) {
		// Overlap with no boundary link: the run whose first key the other
		// does not hold starts the union (the other extends it leftward).
		if b.keys.iter().any(|key| key == a_first) && !a.keys.iter().any(|key| key == b_first)
		{
			(b, a)
		} else {
			(a, b)
		}
	} else {
		(a, b)
	};
	let mut keys = first.keys.clone();
	for key in &second.keys {
		if !keys.contains(key) {
			keys.push(key.clone());
		}
	}
	let tail_is_first = first.keys.last() == keys.last();
	Run {
		keys,
		before: first.before.clone(),
		has_before: first.has_before,
		has_after: if tail_is_first {
			first.has_after
		} else {
			second.has_after
		},
	}
}

/// The slice `[start, end)` of a run of `len` keys, centred on `at` when
/// `limit` asks for fewer than the run holds. No limit (or one that covers
/// the run) is the whole run.
fn window(len: usize, at: usize, limit: Option<usize>) -> (usize, usize) {
	match limit.filter(|n| *n > 0) {
		Some(n) if n < len => {
			let start = at.saturating_sub(n / 2).min(len - n);
			(start, start + n)
		},
		_ => (0, len),
	}
}

/// An approximate on-disk size, so the byte budget counts what a flush would
/// write. Recomputed per answer; transcripts are folded messages, and an
/// answer is not per render.
fn size_of(conv: &Conversation) -> u64 {
	serde_json::to_string(conv)
		.map(|json| json.len() as u64)
		.unwrap_or(0)
}

/// Sets an optional string field from the answer **only when the answer
/// names it** — an absent field is not a value to clear.
fn set_opt(slot: &mut Option<String>, value: Option<&Value>) {
	if let Some(value) = value {
		*slot = value.as_str().map(str::to_owned);
	}
}

/// `<name>.tmp`, a sibling so the rename stays inside one filesystem.
fn tmp_path(path: &Path) -> PathBuf {
	let mut name = path.file_name().unwrap_or_default().to_os_string();
	name.push(".tmp");
	path.with_file_name(name)
}

fn read(path: &Path) -> Held {
	let raw = match fs::read_to_string(path) {
		Ok(raw) => raw,
		Err(err) => {
			if err.kind() != io::ErrorKind::NotFound {
				warn!(
					"Tavla mirror '{}' unreadable ({err}), starting empty.",
					path.display()
				);
			}
			return Held::default();
		},
	};
	serde_json::from_str(&raw).unwrap_or_else(|err| {
		warn!(
			"Tavla mirror '{}' corrupt ({err}), starting empty.",
			path.display()
		);
		Held::default()
	})
}

fn now() -> u64 {
	std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map(|elapsed| elapsed.as_secs())
		.unwrap_or(0)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn mirror(name: &str) -> TavlaMirror {
		let dir = std::env::temp_dir().join(format!(
			"talebox_tavla_mirror_{name}_{}_{}",
			std::process::id(),
			now()
		));
		fs::remove_dir_all(&dir).ok();
		TavlaMirror::open(dir.join("tavla_mirror.json")).unwrap()
	}

	/// One displayed message, the shape `view::ViewMessage` serializes to.
	fn vm(key: &str, content: &str) -> Value {
		serde_json::json!({
			"role": "user", "author": "anna", "name": "anna",
			"content": content, "node": key, "at": 1,
		})
	}

	/// One transcript answer (`Transcript` on the wire): `keys` in order, an
	/// optional message above the page, and the box's word about the edges.
	fn answer(
		keys: &[(&str, &str)],
		before: Option<(&str, &str)>,
		has_before: bool,
		has_after: bool,
	) -> Value {
		serde_json::json!({
			"id": "room", "seq": 1, "title": "A chat",
			"effort": null, "effort_used": null,
			"head": keys.last().map(|(key, _)| *key),
			"messages": keys.iter().map(|(key, words)| vm(key, words)).collect::<Vec<_>>(),
			"pending": null,
			"before": before.map(|(key, words)| vm(key, words)),
			"has_before": has_before,
			"has_after": has_after,
		})
	}

	fn drawn(mirror: &mut TavlaMirror, around: &str, limit: Option<usize>) -> Value {
		let page = mirror.page("room", around, limit).unwrap();
		serde_json::from_str(&page).unwrap()
	}

	fn contents(page: &Value) -> Vec<String> {
		page["messages"]
			.as_array()
			.unwrap()
			.iter()
			.map(|m| m["content"].as_str().unwrap().to_owned())
			.collect()
	}

	/// **Set-if-absent.** A re-read never overwrites a node's text, and a
	/// differing body under one key is warned and counted rather than
	/// swallowed.
	#[test]
	fn a_re_read_never_overwrites_a_nodes_text_and_a_differing_body_warns() {
		let mut m = mirror("set_if_absent");
		assert_eq!(
			m.absorb("room", &answer(&[("k1", "one")], None, false, false)),
			0
		);
		// The same bytes again: still no conflict
		assert_eq!(
			m.absorb("room", &answer(&[("k1", "one")], None, false, false)),
			0
		);
		// A different body under the same key: what we hold stands, and it
		// is counted (and warned where a person can see it)
		assert_eq!(
			m.absorb("room", &answer(&[("k1", "TWO")], None, false, false)),
			1
		);
		assert_eq!(contents(&drawn(&mut m, "k1", None)), ["one"]);
	}

	/// **Runs merge when they touch**, and do not when they do not. Two pages
	/// meeting at a key, or linked by a `before`, are one stretch; a page
	/// elsewhere is its own.
	#[test]
	fn runs_merge_when_they_touch_and_not_when_they_do_not() {
		let mut m = mirror("runs");
		// A page and the one directly above it, linked by the `before` key
		m.absorb(
			"room",
			&answer(&[("k1", "one"), ("k2", "two")], None, false, true),
		);
		m.absorb(
			"room",
			&answer(
				&[("k3", "three"), ("k4", "four")],
				Some(("k2", "two")),
				true,
				false,
			),
		);
		assert_eq!(
			m.conversations["room"].runs.len(),
			1,
			"the second page's before names the first's last key"
		);
		assert_eq!(
			contents(&drawn(&mut m, "k3", None)),
			["one", "two", "three", "four"],
			"the merged run is the whole stretch"
		);
		// A page elsewhere does not merge
		m.absorb("room", &answer(&[("k9", "nine")], None, false, false));
		assert_eq!(m.conversations["room"].runs.len(), 2);
		assert_eq!(contents(&drawn(&mut m, "k9", None)), ["nine"]);
		assert_eq!(drawn(&mut m, "k9", None)["has_before"], false);
		assert_eq!(drawn(&mut m, "k9", None)["has_after"], false);
	}

	/// A page around a key makes **that key drawable with its neighbours and
	/// its own `before`** — the context a day label or a burst clock needs so
	/// it does not fire at a boundary the window did not earn.
	#[test]
	fn a_page_around_a_key_carries_its_neighbours_and_its_own_before() {
		let mut m = mirror("around");
		m.absorb(
			"room",
			&answer(
				&[("k3", "three"), ("k4", "four"), ("k5", "five")],
				Some(("k2", "two")),
				true,
				true,
			),
		);
		let page = drawn(&mut m, "k4", Some(3));
		assert_eq!(contents(&page), ["three", "four", "five"]);
		assert_eq!(page["before"]["content"], "two");
		assert_eq!(page["has_before"], true);
		assert_eq!(page["has_after"], true);
		assert_eq!(page["cached"], true, "an answer from here says so");

		// A window smaller than the run is centred on the anchor, and the
		// message above the slice is its own before
		m.absorb(
			"room",
			&answer(
				&[("k6", "six"), ("k7", "seven"), ("k8", "eight")],
				Some(("k5", "five")),
				true,
				false,
			),
		);
		let page = drawn(&mut m, "k7", Some(3));
		assert_eq!(contents(&page), ["six", "seven", "eight"]);
		let page = drawn(&mut m, "k6", Some(1));
		assert_eq!(contents(&page), ["six"]);
		assert_eq!(page["before"]["content"], "five");
		assert_eq!(page["has_after"], true);
	}

	/// **`head`, `seq` follow the newest answer**; `pending` only an answer
	/// that holds the tail may speak for. A page from the middle never
	/// blanks a turn still in flight.
	#[test]
	fn head_seq_and_pending_follow_the_newest_answer() {
		let mut m = mirror("newest");
		let mut tail = answer(&[("k1", "one")], None, false, false);
		tail["seq"] = serde_json::json!(5);
		tail["head"] = serde_json::json!("k1");
		tail["pending"] = vm("p1", "answering…");
		m.absorb("room", &tail);
		assert_eq!(m.conversations["room"].seq, 5);
		assert_eq!(m.conversations["room"].head.as_deref(), Some("k1"));
		assert!(m.conversations["room"].pending.is_some());

		// A mid-page answer: head/seq move, but it holds no tail, so the
		// running turn stays
		let mut mid = answer(&[("k1", "one")], None, false, true);
		mid["seq"] = serde_json::json!(6);
		mid["head"] = serde_json::json!("k2");
		mid["pending"] = serde_json::json!(null);
		m.absorb("room", &mid);
		assert_eq!(
			m.conversations["room"].seq, 6,
			"the newest answer's seq wins"
		);
		assert_eq!(m.conversations["room"].head.as_deref(), Some("k2"));
		assert!(
			m.conversations["room"].pending.is_some(),
			"a mid-page answer cannot end a turn"
		);

		// A tail answer that says the turn is over: now it clears
		let mut done = answer(&[("k1", "one")], None, false, false);
		done["seq"] = serde_json::json!(7);
		done["head"] = serde_json::json!("k2");
		m.absorb("room", &done);
		assert_eq!(m.conversations["room"].seq, 7);
		assert!(m.conversations["room"].pending.is_none());
	}

	/// **A page before the start of the run chain reports `has_before:
	/// false`** — nothing above it, and no invented predecessor.
	#[test]
	fn a_page_before_the_start_reports_has_before_false() {
		let mut m = mirror("start");
		m.absorb(
			"room",
			&answer(&[("k1", "one"), ("k2", "two")], None, false, true),
		);
		let page = drawn(&mut m, "k1", None);
		assert_eq!(page["has_before"], false);
		assert_eq!(page["before"], serde_json::json!(null));
		assert_eq!(page["has_after"], true);
	}

	/// **An ask the mirror cannot answer fails with a sentence** — never a
	/// neighbouring page dressed as the one asked for, and never a whole
	/// view.
	#[test]
	fn an_ask_the_mirror_cannot_answer_fails_with_a_sentence() {
		let mut m = mirror("cannot");
		m.absorb(
			"room",
			&answer(&[("k1", "one"), ("k2", "two")], None, false, false),
		);
		let err = m.page("room", "elsewhere", None).unwrap_err();
		assert!(
			err.contains("elsewhere"),
			"the sentence names the key: {err}"
		);
		assert!(
			m.page("another-room", "k1", None).is_err(),
			"a conversation we hold nothing of answers nothing"
		);
	}

	/// The byte budget **evicts the least-recently-used conversation**, and
	/// never the one just answered.
	#[test]
	fn the_byte_cap_evicts_the_least_recently_used_conversation() {
		let mut m = mirror("cap");
		m.cap = 4_000;
		// Big enough that a couple of these blow the budget
		let big = "x".repeat(400);
		m.absorb(
			"first",
			&answer(&[("a", &big), ("b", &big), ("c", &big)], None, false, false),
		);
		m.absorb(
			"second",
			&answer(&[("d", &big), ("e", &big), ("f", &big)], None, false, false),
		);
		// Touch `first`: `second` is now the least recently used
		m.page("first", "a", None).unwrap();
		m.absorb(
			"third",
			&answer(&[("g", &big), ("h", &big), ("i", &big)], None, false, false),
		);
		assert!(
			m.conversations.contains_key("third"),
			"the newest is never evicted"
		);
		assert!(
			m.conversations.contains_key("first"),
			"the one just read stays"
		);
		assert!(
			!m.conversations.contains_key("second"),
			"the least recently used room is the one dropped"
		);
	}

	/// A conversation the mirror was never fed answers nothing at all — not
	/// an empty chat that looks real.
	#[test]
	fn a_mirror_never_fed_answers_nothing() {
		let mut m = mirror("empty");
		assert!(m.page("room", "any-key", None).is_err());
	}

	/// A family switch does not leak one family's mirror into another: the
	/// file is per family, and a fresh one holds nothing.
	#[test]
	fn one_familys_mirror_is_not_anothers() {
		let dir = std::env::temp_dir().join(format!(
			"talebox_tavla_family_{}_{}",
			std::process::id(),
			now()
		));
		fs::remove_dir_all(&dir).ok();
		let a = dir.join("a").join("tavla_mirror.json");
		let b = dir.join("b").join("tavla_mirror.json");
		{
			let mut first = TavlaMirror::open(&a).unwrap();
			first.absorb("room", &answer(&[("k1", "one")], None, false, false));
			first.flush().unwrap();
		}
		let mut second = TavlaMirror::open(&b).unwrap();
		assert!(
			second.page("room", "k1", None).is_err(),
			"the other family's mirror is empty"
		);
		second.absorb("room", &answer(&[("k9", "other")], None, false, false));
		second.flush().unwrap();
		// Back to the first: its own room is intact, untouched by the second
		let mut first = TavlaMirror::open(&a).unwrap();
		assert_eq!(contents(&drawn(&mut first, "k1", None)), ["one"]);
	}

	/// The mirror survives a flush and a reopen, and a torn file degrades to
	/// empty rather than erroring.
	#[test]
	fn the_mirror_round_trips_through_its_file() {
		let dir = std::env::temp_dir().join(format!(
			"talebox_tavla_roundtrip_{}_{}",
			std::process::id(),
			now()
		));
		fs::remove_dir_all(&dir).ok();
		let path = dir.join("tavla_mirror.json");
		let mut m = TavlaMirror::open(&path).unwrap();
		m.absorb(
			"room",
			&answer(&[("k1", "one"), ("k2", "two")], None, false, false),
		);
		m.flush().unwrap();
		let mut again = TavlaMirror::open(&path).unwrap();
		assert_eq!(contents(&drawn(&mut again, "k2", None)), ["one", "two"]);
		drop(again);

		fs::write(&path, b"{\"conversations\": {\"room\":").unwrap();
		let mut torn = TavlaMirror::open(&path).unwrap();
		assert!(torn.page("room", "k1", None).is_err());
	}
}
