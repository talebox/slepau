//! What a device sees of a conversation: the path to the head, folded into
//! the messages the chat renders.
//!
//! The tree holds every node — user turns, assistant text, tool calls, tool
//! results, and the branches edits left behind. A client shows one linear
//! transcript where an assistant turn is a single message with *parts*
//! (text, a group of tool chips, more text) in arrival order. This module
//! is that fold, done once on the box so every device renders the same
//! shape (docs/tavla_sync.md).
//!
//! While a turn runs, the view is still complete: `messages` stop at the
//! node the turn continues from, and `pending` — the same message shape,
//! partial — carries everything said since. Thinking is a part like any
//! other: it lives in the tree, so it is in `messages` once a turn settles,
//! and no device has to keep a copy of what it watched.

use serde::Serialize;

use super::{list_conversations, tree::ConversationTree};
use crate::types::{Role, truncate_preview};

/// How many characters of the first message make the sidebar title.
const TITLE_CHARS: usize = 50;

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ViewRole {
	User,
	Assistant,
}

/// One tool call as the chat shows it: a chip with its arguments, and its
/// result once it has one. Always `done` in a view — a call still running
/// belongs to the live stream, not the saved transcript.
#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct ToolView {
	pub id: String,
	pub name: String,
	pub arguments: String,
	pub result: Option<String>,
	pub done: bool,
}

/// A slice of an assistant message, in the shape the client's reveal loop
/// leaves a streamed part in once it has settled (`text == full`, no
/// segments left to fade in).
#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Part {
	/// What the model thought before it said or called anything. A part of
	/// the transcript, saved in the tree like the text — and never sent
	/// upstream as history (`proxy::inject_params`).
	Reasoning {
		text: String,
	},
	Text {
		text: String,
		full: String,
		segs: Vec<()>,
	},
	Tools {
		tools: Vec<ToolView>,
	},
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct ViewMessage {
	pub role: ViewRole,
	/// All the text of the message. For an assistant turn, the text parts
	/// concatenated — what copy takes and what a follow-up echoes.
	pub content: String,
	/// Key of the last tree node in this message: the anchor a fork names,
	/// and what `drop` takes to remove the message.
	pub node: String,
	/// When the message was said — Unix seconds, the node's own stamp. The
	/// same node the key names, so the two agree; a chat shows it on hover
	/// (`docs/tavla.md` §9, P4).
	pub at: u64,
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub parts: Vec<Part>,
	/// Files the message carried — the user's uploads, as media references.
	/// The bytes live in kurji; this is what the chip and the thumbnail read.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub attachments: Vec<AttachmentView>,
}

/// One attachment as a device shows it.
#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct AttachmentView {
	pub id: String,
	pub name: String,
	/// Where the bytes are served (`/kurji/<id>`) — a same-origin route, so
	/// the chip renders and downloads without asking the box anything else.
	pub url: String,
	/// Whether this is a picture a phone can show inline.
	pub image: bool,
}

impl AttachmentView {
	pub fn of(file: &crate::types::Attachment) -> Self {
		Self {
			id: file.id.clone(),
			name: file.name.clone(),
			url: file.url(),
			image: file.is_image(),
		}
	}
}

/// The turn in flight, message-shaped: the very schema a [`ViewMessage`]
/// has — partial parts (thinking so far, text so far, tool chips possibly
/// unfinished). A device renders it exactly like a message.
pub type Pending = ViewMessage;

/// The transcript view, `conversations/<id>` on the stream — complete at
/// any instant: the saved path, and the turn in flight if there is one.
#[derive(Debug, Serialize, Clone)]
pub struct Transcript {
	pub id: String,
	/// Version of the file this view was folded from (`ClientMetrics::seq`):
	/// a device drops a view older than the one it holds.
	pub seq: u64,
	pub title: String,
	pub effort: Option<String>,
	pub effort_used: Option<String>,
	pub head: Option<String>,
	pub messages: Vec<ViewMessage>,
	/// The turn answering right now, or null. While it runs, `messages`
	/// stop at the node it continues from — the same node is never shown
	/// twice, here and there.
	pub pending: Option<Pending>,
}

/// One row of `conversations`, the sidebar.
#[derive(Debug, Serialize, Clone)]
pub struct Summary {
	pub id: String,
	pub title: String,
	/// Unix seconds.
	pub updated: u64,
	pub created: u64,
	pub effort: Option<String>,
	pub running: bool,
}

/// The path the conversation currently reads along: root to head, cut after
/// `upto` when that node is on it.
fn visible_path(tree: &ConversationTree, upto: Option<&str>) -> Vec<usize> {
	let Some(head) = tree.head_idx() else {
		return Vec::new();
	};
	let mut path = tree.path_to(head);
	if let Some(key) = upto
		&& let Some(pos) = path.iter().position(|&i| tree.nodes[i].key == key)
	{
		path.truncate(pos + 1);
	}
	path
}

/// How long a name the user gives a conversation may be.
pub const TITLE_MAX: usize = 80;

/// A name as the user typed it, made fit for the header: one line, trimmed,
/// at most [`TITLE_MAX`] characters. `None` when nothing is left — that
/// clears the name, and the derived title is back.
pub fn clean_title(raw: &str) -> Option<String> {
	let one_line = raw.split_whitespace().collect::<Vec<_>>().join(" ");
	if one_line.is_empty() {
		return None;
	}
	Some(
		one_line
			.chars()
			.take(TITLE_MAX)
			.collect::<String>()
			.trim_end()
			.to_string(),
	)
}

/// The sidebar title: the name the user gave it, else the first thing they
/// said on the visible path, flattened to one line. A first message that was
/// only a file is named for the file.
pub fn title(tree: &ConversationTree) -> String {
	if let Some(t) = &tree.metrics.title
		&& !t.is_empty()
	{
		return t.clone();
	}
	let first = visible_path(tree, None)
		.into_iter()
		.map(|i| &tree.nodes[i].message)
		.find(|m| m.role == Role::User);
	let said = first
		.and_then(|m| m.content.as_deref())
		.map(|c| truncate_preview(c.trim(), TITLE_CHARS))
		.filter(|t| !t.is_empty());
	if let Some(said) = said {
		return said;
	}
	first
		.and_then(|m| m.attachments.first())
		.map(|f| truncate_preview(f.name.trim(), TITLE_CHARS))
		.filter(|t| !t.is_empty())
		.unwrap_or_else(|| "New chat".to_string())
}

/// Fold the visible path into displayed messages. `upto` is the node a
/// running turn continues from — the view stops there, the stream has the
/// rest.
pub fn project(tree: &ConversationTree, upto: Option<&str>) -> Vec<ViewMessage> {
	let mut out: Vec<ViewMessage> = Vec::new();
	let mut current: Option<ViewMessage> = None;

	let flush = |current: &mut Option<ViewMessage>, out: &mut Vec<ViewMessage>| {
		if let Some(m) = current.take()
			&& !m.parts.is_empty()
		{
			out.push(m);
		}
	};

	for idx in visible_path(tree, upto) {
		let node = &tree.nodes[idx];
		let msg = &node.message;
		match msg.role {
			Role::System => {},
			Role::User => {
				flush(&mut current, &mut out);
				out.push(ViewMessage {
					role: ViewRole::User,
					content: msg.content.clone().unwrap_or_default(),
					node: node.key.clone(),
					at: node.timestamp,
					parts: Vec::new(),
					attachments: msg.attachments.iter().map(AttachmentView::of).collect(),
				});
			},
			Role::Assistant => {
				let a = current.get_or_insert_with(|| ViewMessage {
					role: ViewRole::Assistant,
					content: String::new(),
					node: node.key.clone(),
					at: node.timestamp,
					parts: Vec::new(),
					attachments: Vec::new(),
				});
				// Thinking came before anything this step said, and is its own
				// part: a step that thought, called, thought again, then answered
				// reads in that order.
				if let Some(thinking) = msg.reasoning_content.as_deref().filter(|t| !t.is_empty())
				{
					a.parts.push(Part::Reasoning {
						text: thinking.to_string(),
					});
				}
				if let Some(text) = msg.content.as_deref().filter(|c| !c.is_empty()) {
					a.content.push_str(text);
					match a.parts.last_mut() {
						Some(Part::Text { text: t, full, .. }) => {
							t.push_str(text);
							full.push_str(text);
						},
						_ => a.parts.push(Part::Text {
							text: text.to_string(),
							full: text.to_string(),
							segs: Vec::new(),
						}),
					}
				}
				if let Some(calls) = &msg.tool_calls
					&& !calls.is_empty()
				{
					let views = calls.iter().map(|c| ToolView {
						id: c.id.clone(),
						name: c.function.name.clone(),
						arguments: c.function.arguments.clone(),
						result: None,
						done: false,
					});
					match a.parts.last_mut() {
						Some(Part::Tools { tools }) => tools.extend(views),
						_ => a.parts.push(Part::Tools {
							tools: views.collect(),
						}),
					}
				}
				a.node = node.key.clone();
				a.at = node.timestamp;
				// The box attaches nothing to its own words, but a fork or a
				// foreign writer could: dropping them here would be the view
				// lying about what the message said.
				a.attachments
					.extend(msg.attachments.iter().map(AttachmentView::of));
			},
			Role::Tool => {
				if let Some(a) = current.as_mut() {
					let id = msg.tool_call_id.as_deref().unwrap_or_default();
					let tool = a.parts.iter_mut().rev().find_map(|p| match p {
						Part::Tools { tools } => tools.iter_mut().find(|t| t.id == id && !t.done),
						_ => None,
					});
					if let Some(t) = tool {
						t.result = Some(msg.content.clone().unwrap_or_default());
						t.done = true;
					}
					a.node = node.key.clone();
					a.at = node.timestamp;
				}
			},
		}
	}
	flush(&mut current, &mut out);

	// A view is a settled transcript: a call the tree never saw answered
	// (a turn stopped between the call and its result) is over, not pending.
	for m in &mut out {
		for p in &mut m.parts {
			if let Part::Tools { tools } = p {
				for t in tools {
					t.done = true;
				}
			}
		}
	}
	out
}

/// `running`: `None` when no turn runs; when one does, the key of the node
/// it continues from (the cut) and what it has said so far. Cutting at the
/// anchor is the dedupe: whatever the turn already saved sits below it, so
/// a node lives in `messages` or in `pending`, never both.
pub fn transcript(
	tree: &ConversationTree,
	running: Option<(Option<&str>, Pending)>,
) -> Transcript {
	let (upto, pending) = match running {
		Some((upto, pending)) => (upto, Some(pending)),
		None => (None, None),
	};
	Transcript {
		id: tree.id.clone(),
		seq: tree.metrics.seq,
		title: title(tree),
		effort: tree.metrics.effort.clone(),
		effort_used: tree.metrics.effort_used.clone(),
		head: tree.head_idx().map(|i| tree.nodes[i].key.clone()),
		messages: project(tree, upto),
		pending,
	}
}

pub fn summary(tree: &ConversationTree, running: bool) -> Summary {
	Summary {
		id: tree.id.clone(),
		title: title(tree),
		updated: tree.metrics.last_seen,
		created: tree.metrics.first_seen,
		effort: tree.metrics.effort.clone(),
		running,
	}
}

/// One row of `search` (`docs/tavla.md` §3): the conversation, its title, the
/// excerpt the match sits in, and when that was said — Unix seconds.
#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct Hit {
	pub id: String,
	pub title: String,
	/// A one-line excerpt around the first match — empty when only the title
	/// matched, because the title is the excerpt then. A device picks the
	/// match back out of whichever of the two it shows.
	pub snippet: String,
	pub at: u64,
}

/// How many rows a search answers with: a screenful (`docs/tavla.md` §3).
pub const SEARCH_LIMIT: usize = 20;

/// How much of a message a row shows on either side of the match.
const SNIPPET_BEFORE: usize = 30;
const SNIPPET_AFTER: usize = 110;

/// The member's own conversations that hold `q`, newest first, at most
/// [`SEARCH_LIMIT`] rows.
///
/// Plain substring, case-folded both sides — the house's taste
/// (`slepau/kurji/src/socket.rs` folds the same way) — over the title and
/// over the words on the visible path. Thinking is not searched and neither
/// are tool results: copy and search see the words the model *said*
/// (`docs/tavla_sync.md`, Thinking). Indexed retrieval — lanli's embedding
/// space, `docs/anchor.md`'s "tavla retrieval" — is the seam this leaves
/// open.
///
/// Every path in here is the caller's own directory: a member searching
/// reaches `conversations/<member>/` and nothing beside it.
pub fn search(user: &str, q: &str) -> Vec<Hit> {
	let q = q.trim();
	if q.is_empty() {
		return Vec::new();
	}
	list_conversations(user)
		.iter()
		.filter_map(|tree| hit(tree, q))
		.take(SEARCH_LIMIT)
		.collect()
}

/// One conversation's row, or `None` when `q` is nowhere in it.
fn hit(tree: &ConversationTree, q: &str) -> Option<Hit> {
	let title = title(tree);
	let matched = visible_path(tree, None)
		.into_iter()
		.map(|i| &tree.nodes[i])
		.find(|node| {
			matches!(node.message.role, Role::User | Role::Assistant)
				&& node
					.message
					.content
					.as_deref()
					.is_some_and(|c| find_fold(c, q).is_some())
		});
	let snippet = matched
		.and_then(|node| node.message.content.as_deref())
		.map(|c| excerpt(c, q))
		.unwrap_or_default();
	// A name a person gave the room is a match on its own — the sidebar
	// names things so they can be found again.
	if snippet.is_empty() && find_fold(&title, q).is_none() {
		return None;
	}
	Some(Hit {
		id: tree.id.clone(),
		title,
		snippet,
		// When the matched message was said; a title-only match is dated by
		// the conversation's own last word.
		at: matched.map_or(tree.metrics.last_seen, |node| node.timestamp),
	})
}

/// A search excerpt: one line, [`SNIPPET_BEFORE`] characters of run-up and
/// [`SNIPPET_AFTER`] after the first match, `…` where it was cut.
fn excerpt(content: &str, q: &str) -> String {
	let flat = content.replace('\n', " ");
	let Some((start, end)) = find_fold(&flat, q) else {
		return truncate_preview(&flat, SNIPPET_AFTER);
	};
	let head = floor_boundary(&flat, start.saturating_sub(SNIPPET_BEFORE));
	let tail = ceil_boundary(&flat, end + SNIPPET_AFTER);
	format!(
		"{}{}{}",
		if head > 0 { "…" } else { "" },
		flat[head..tail].trim(),
		if tail < flat.len() { "…" } else { "" }
	)
}

/// A string as search compares it: per-char lowercase, so every byte of the
/// fold belongs to exactly one char of the original and a match can be cut
/// back out of the text a person reads.
fn fold(s: &str) -> String { s.chars().flat_map(char::to_lowercase).collect() }

/// Where `q` sits in `text`, case-folded; `None` when it isn't there. The
/// span comes back in `text`'s own bytes, so it can frame a snippet.
fn find_fold(text: &str, q: &str) -> Option<(usize, usize)> {
	let needle = fold(q);
	if needle.is_empty() {
		return None;
	}
	let hay = fold(text);
	let at = hay.find(&needle)?;
	let ends = at + needle.len();
	// Walk the original and its fold together — one step per char — so the
	// folded span lands back on the text the row will show.
	let mut folded = 0usize;
	let mut start = None;
	let mut end = text.len();
	for (i, c) in text.char_indices() {
		if folded >= ends {
			end = i;
			break;
		}
		if start.is_none() && folded >= at {
			start = Some(i);
		}
		folded += c.to_lowercase().map(char::len_utf8).sum::<usize>();
	}
	Some((start?, end))
}

/// The largest char boundary at or before `at`.
fn floor_boundary(s: &str, at: usize) -> usize {
	let mut i = at.min(s.len());
	while !s.is_char_boundary(i) {
		i -= 1;
	}
	i
}

/// The smallest char boundary at or after `at`.
fn ceil_boundary(s: &str, at: usize) -> usize {
	let mut i = at.min(s.len());
	while !s.is_char_boundary(i) {
		i += 1;
	}
	i
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		conversation::ClientMetrics,
		types::{FunctionCall, Message, ToolCall},
	};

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

	/// user → assistant("Let me look" + call) → tool → assistant("Found it")
	/// → user → assistant("Bye")
	fn tree() -> ConversationTree {
		let mut t = ConversationTree::new("view_test".into(), ClientMetrics::default());
		let u1 = t.add_node(None, Message::user("find the lake photo\nplease"));
		let a1 = t.add_node(
			Some(u1),
			Message::assistant_tool_calls(Some("Let me look. ".into()), vec![call(
				"jarob",
				"find_photos",
			)]),
		);
		let r1 = t.add_node(
			Some(a1),
			Message::tool("jarob", "find_photos", "[1]".into()),
		);
		let a2 = t.add_node(Some(r1), Message::assistant(Some("Found it".into())));
		let u2 = t.add_node(Some(a2), Message::user("thanks"));
		t.add_node(Some(u2), Message::assistant(Some("Bye".into())));
		t
	}

	#[test]
	fn an_assistant_turn_is_one_message_with_parts_in_order() {
		let t = tree();
		let msgs = project(&t, None);
		assert_eq!(msgs.len(), 4);
		assert_eq!(msgs[0].role, ViewRole::User);
		assert_eq!(msgs[0].node, t.nodes[0].key);

		let a = &msgs[1];
		assert_eq!(a.role, ViewRole::Assistant);
		assert_eq!(a.content, "Let me look. Found it");
		assert_eq!(a.node, t.nodes[3].key, "the last node of the run");
		assert_eq!(a.parts.len(), 3);
		assert!(matches!(&a.parts[0], Part::Text { text, .. } if text == "Let me look. "));
		match &a.parts[1] {
			Part::Tools { tools } => {
				assert_eq!(tools.len(), 1);
				assert_eq!(tools[0].name, "find_photos");
				assert_eq!(tools[0].result.as_deref(), Some("[1]"));
				assert!(tools[0].done);
			},
			other => panic!("expected tools, got {other:?}"),
		}
		assert!(matches!(&a.parts[2], Part::Text { text, .. } if text == "Found it"));
		assert_eq!(msgs[3].content, "Bye");
	}

	/// A pending as a turn would hand out, for view tests: message-shaped,
	/// which is all `pending` is.
	fn pending(node: &str, text: &str) -> Pending {
		ViewMessage {
			role: ViewRole::Assistant,
			content: text.to_string(),
			node: node.to_string(),
			at: 0,
			parts: vec![Part::Text {
				text: text.to_string(),
				full: text.to_string(),
				segs: Vec::new(),
			}],
			attachments: Vec::new(),
		}
	}

	#[test]
	fn a_running_turn_cuts_the_view_at_its_anchor() {
		let mut t = tree();
		let anchor = t.nodes[4].key.clone(); // "thanks"
		let v = transcript(&t, Some((Some(&anchor), pending("zumiv", "By"))));
		assert_eq!(v.messages.len(), 3);
		assert_eq!(v.messages.last().unwrap().content, "thanks");
		assert_eq!(v.seq, 0);
		// The turn rides along, message-shaped; "Bye" below the anchor is
		// cut — a node is in `messages` or in `pending`, never both.
		let p = v.pending.as_ref().unwrap();
		assert_eq!(p.content, "By");
		assert!(v.messages.iter().all(|m| m.node != p.node));

		t.metrics.seq = 3;
		let v = transcript(&t, None);
		assert!(v.pending.is_none());
		assert_eq!(v.messages.len(), 4);
		assert_eq!(v.seq, 3, "the view carries the file's version");
	}

	#[test]
	fn a_pending_serializes_message_shaped_and_the_view_says_null() {
		// The very schema a `messages` entry has — `pending` adds nothing of
		// its own — and a settled view spells out `pending: null`.
		let t = tree();
		let v = serde_json::to_value(transcript(&t, None)).unwrap();
		assert!(v["pending"].is_null());
		assert!(v.get("running").is_none(), "running died with the stream");

		let p = pending("zumiv", "So far");
		let v = serde_json::to_value(&p).unwrap();
		assert_eq!(v["role"], "assistant");
		assert_eq!(v["content"], "So far");
		assert_eq!(v["node"], "zumiv");
		assert_eq!(v["parts"][0]["kind"], "text");
		assert!(v.get("thinking").is_none(), "no second field, no thinking");
	}

	#[test]
	fn thinking_is_a_part_of_what_it_came_before() {
		// Each step's thinking sits where it happened: thought → text → call →
		// result → thought → answer. It is in the tree, so a saved message
		// reads the same as the pending one did.
		let mut t = ConversationTree::new("view_think".into(), ClientMetrics::default());
		let u1 = t.add_node(None, Message::user("draw me a cat"));
		let a1 = t.add_node(
			Some(u1),
			Message::assistant_tool_calls(Some("On it. ".into()), vec![call(
				"bafoj",
				"gen_image",
			)])
			.with_reasoning(Some("a cat, then another".into())),
		);
		let r1 = t.add_node(Some(a1), Message::tool("bafoj", "gen_image", "[1]".into()));
		t.add_node(
			Some(r1),
			Message::assistant(Some("Here they are.".into()))
				.with_reasoning(Some("the second one is better".into())),
		);

		let msgs = project(&t, None);
		let a = &msgs[1];
		assert_eq!(a.content, "On it. Here they are.");
		assert_eq!(a.parts.len(), 5);
		assert!(
			matches!(&a.parts[0], Part::Reasoning { text } if text == "a cat, then another")
		);
		assert!(matches!(&a.parts[1], Part::Text { text, .. } if text == "On it. "));
		assert!(matches!(&a.parts[2], Part::Tools { .. }));
		assert!(
			matches!(&a.parts[3], Part::Reasoning { text } if text == "the second one is better")
		);
		assert!(matches!(&a.parts[4], Part::Text { text, .. } if text == "Here they are."));
		// The reasoning part is the shape the client already renders.
		let json = serde_json::to_value(&a.parts[0]).unwrap();
		assert_eq!(
			json,
			serde_json::json!({"kind": "reasoning", "text": "a cat, then another"})
		);
	}

	#[test]
	fn a_step_that_only_thought_is_still_a_message() {
		// Stopped mid-thought: nothing was said, but every watching device saw
		// the thinking, so the transcript has to show it too.
		let mut t = ConversationTree::new("view_think_only".into(), ClientMetrics::default());
		let u1 = t.add_node(None, Message::user("is the pixel 11 worth it?"));
		t.add_node(
			Some(u1),
			Message::assistant(None).with_reasoning(Some("hmm, let me think".into())),
		);

		let msgs = project(&t, None);
		assert_eq!(msgs.len(), 2, "the thought is a message, not nothing");
		assert_eq!(msgs[1].content, "", "content is still text only");
		assert!(
			matches!(&msgs[1].parts[0], Part::Reasoning { text } if text == "hmm, let me think")
		);
	}

	#[test]
	fn a_given_name_beats_the_first_question() {
		let mut t = tree();
		t.metrics.title = clean_title("  Lake   photo\nhunt  ");
		assert_eq!(t.metrics.title.as_deref(), Some("Lake photo hunt"));
		assert_eq!(title(&t), "Lake photo hunt");
		t.metrics.title = clean_title("   \n ");
		assert_eq!(t.metrics.title, None);
		assert_eq!(title(&t), "find the lake photo please");
		let long = "x".repeat(200);
		assert_eq!(clean_title(&long).unwrap().chars().count(), TITLE_MAX);
	}

	#[test]
	fn the_title_is_the_first_line_of_the_first_question() {
		let t = tree();
		assert_eq!(title(&t), "find the lake photo please");
		assert_eq!(
			title(&ConversationTree::new("x".into(), ClientMetrics::default())),
			"New chat"
		);
	}

	#[test]
	fn the_view_follows_the_head_not_the_deepest_leaf() {
		let mut t = tree();
		// Move the head up to "Found it": the later turn becomes invisible.
		t.set_head(Some(3));
		let msgs = project(&t, None);
		assert_eq!(msgs.len(), 2);
		assert_eq!(msgs[1].content, "Let me look. Found it");
		// And a head that names nothing falls back to the newest leaf.
		t.metrics.head = Some("zzzzz".into());
		assert_eq!(project(&t, None).len(), 4);
	}

	#[test]
	fn dropping_a_message_replays_the_rest_onto_a_branch() {
		// Dropping an assistant turn takes its whole run (text, call, result)
		// and replays what followed onto a branch under the question.
		let mut t = tree();
		let before = t.nodes.len();
		let run_end = t.nodes[3].key.clone();
		assert!(t.drop_message(&run_end));
		let msgs = project(&t, None);
		let texts: Vec<&str> = msgs.iter().map(|m| m.content.as_str()).collect();
		assert_eq!(texts, ["find the lake photo\nplease", "thanks", "Bye"]);
		// Nothing deleted: the old thread is still in the tree; "thanks" and
		// "Bye" were copied onto the new branch.
		assert_eq!(t.nodes.len(), before + 2);
		assert_eq!(
			t.metrics.head.as_deref(),
			Some(msgs.last().unwrap().node.as_str())
		);
		assert_eq!(
			t.nodes[0].children.len(),
			2,
			"the question now has two answers: the old run and the branch"
		);

		// Dropping a question takes its answer with it.
		let mut t = tree();
		let thanks = t.nodes[4].key.clone();
		assert!(t.drop_message(&thanks));
		let texts: Vec<String> = project(&t, None)
			.iter()
			.map(|m| m.content.clone())
			.collect();
		assert_eq!(texts, [
			"find the lake photo\nplease",
			"Let me look. Found it"
		]);
		assert_eq!(t.metrics.head.as_deref(), Some(t.nodes[3].key.as_str()));

		// A key off the visible path is refused.
		assert!(!t.drop_message("nope"));
	}

	#[test]
	fn dropping_the_first_message_starts_a_new_root() {
		let mut t = tree();
		let first = t.nodes[0].key.clone();
		assert!(t.drop_message(&first));
		let msgs = project(&t, None);
		assert_eq!(msgs[0].content, "thanks");
		assert_eq!(msgs[1].content, "Bye");
		assert_eq!(t.nodes.iter().filter(|n| n.parent_id.is_none()).count(), 2);
	}

	// ── Search: the words a person said, folded (docs/tavla.md §3) ────────

	#[test]
	fn a_search_finds_the_words_said_whatever_the_case() {
		let t = tree();
		let row = hit(&t, "LAKE").expect("the first question says lake");
		assert_eq!(row.id, "view_test");
		assert_eq!(row.title, "find the lake photo please");
		assert!(row.snippet.contains("lake photo"), "{}", row.snippet);
		assert_eq!(row.at, t.nodes[0].timestamp, "dated by the node it matched");

		// The answer's own words are searched the same way, and the excerpt
		// comes from the node the match is in.
		let row = hit(&t, "found").expect("the answer says Found");
		assert!(row.snippet.contains("Found it"), "{}", row.snippet);
		assert_eq!(row.at, t.nodes[3].timestamp);

		assert!(hit(&t, "zeppelin").is_none(), "nothing said that");
	}

	#[test]
	fn a_search_reads_the_visible_path_and_never_the_thinking() {
		let mut t = tree();
		// A branch the head left behind: still in the tree, not in the chat.
		t.add_node(
			Some(3),
			Message::assistant(Some("the zeppelin was a branch".into())),
		);
		// The head is the thread the chat shows; the branch stays in the tree.
		t.set_head(Some(5));
		assert!(
			hit(&t, "zeppelin").is_none(),
			"a branch off the head is not what the conversation says"
		);

		// Thinking is a part of the transcript, not a word the model said.
		let mut t = tree();
		let u = t.add_node(None, Message::user("another thread"));
		t.add_node(
			Some(u),
			Message::assistant(Some("yes".into()))
				.with_reasoning(Some("consider the zeppelin".into())),
		);
		assert!(hit(&t, "zeppelin").is_none(), "search sees what was said");

		// A tool result is a machine's words, not the model's.
		assert!(
			hit(&tree(), "[1]").is_none(),
			"tool results are not searched"
		);
	}

	#[test]
	fn a_search_matches_the_name_a_person_gave_the_room() {
		let mut t = tree();
		t.metrics.title = Some("Groceries".into());
		t.metrics.last_seen = 42;
		let row = hit(&t, "grocer").expect("the title is the room's name");
		assert_eq!(row.title, "Groceries");
		assert_eq!(row.snippet, "", "the title is the excerpt then");
		assert_eq!(row.at, 42, "a title-only match is dated by the last word");
	}

	#[test]
	fn an_excerpt_frames_the_match_on_one_line() {
		let content = format!(
			"{}\nthe lake photo is in there, somewhere {}",
			"x".repeat(80),
			"y".repeat(120)
		);
		let out = excerpt(&content, "LAKE");
		assert!(!out.contains('\n'), "a row is one line: {out}");
		assert!(out.contains("the lake photo"), "{out}");
		assert!(out.starts_with('…') && out.ends_with('…'), "{out}");

		// A match near the start keeps its head; one near the end keeps its tail.
		let out = excerpt("the lake photo\nand more", "lake");
		assert_eq!(out, "the lake photo and more");
		let out = excerpt(&format!("lake {}", "y".repeat(200)), "lake");
		assert!(out.starts_with("lake ") && out.ends_with('…'), "{out}");
	}

	/// The fold is per char, so a match can be cut back out of the original —
	/// including a char whose lowercase is a different length ('İ' folds to
	/// two chars, one of them combining).
	#[test]
	fn a_match_is_found_on_a_char_boundary_whatever_the_script() {
		let (start, end) = find_fold("İstanbul", "stan").expect("stan is in İstanbul");
		assert_eq!(&"İstanbul"[start..end], "stan");

		let (start, end) = find_fold("un café très fort", "CAFÉ").expect("folded");
		assert_eq!(&"un café très fort"[start..end], "café");

		assert!(find_fold("un café", "").is_none(), "nothing to look for");
		assert!(find_fold("", "café").is_none());
	}
}
