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
//! node the turn continues from — the turn's own words above it ride
//! `pending` — and a **person's** message that landed above the cut stays
//! where it landed, because a message the box accepted is never made to
//! wait on somebody else's turn (`docs/tavla.md` §4). Thinking is a part
//! like any other: it lives in the tree, so it is in `messages` once a turn
//! settles, and no device has to keep a copy of what it watched.

use common::{knobs, models};
use serde::Serialize;

use super::{list_conversations, spine::Owned, tree::ConversationTree};
use crate::types::{Role, truncate_preview};

/// How many characters of the first message make the sidebar title.
const TITLE_CHARS: usize = 50;

/// How many characters of the newest message a sidebar row shows — one line,
/// a glance, not the message (`docs/tavla.md` §3).
const PREVIEW_CHARS: usize = 80;

/// **What the box answers as** (`docs/tavla.md` §0): what the household calls
/// its model, and behind it what the assistant calls itself — the name of the
/// row the `thinking` binding asks, never its address, and never a knob key the
/// web would have to know. Read now rather than at boot, so a super who points
/// the thinking model elsewhere, or renames the assistant, is heard on the next
/// view.
pub fn assistant_name() -> String {
	let named = match models::ask(models::THINKING) {
		models::Asked::Model(row) => row.name,
		_ => String::new(),
	};
	if named.is_empty() {
		knobs::text("assistant.name")
	} else {
		named
	}
}

/// **A speaker's display name** (`docs/tavla.md` §0): the author as it is for
/// a person's words, and the assistant's own name for the box's.
///
/// The role is what says which: everybody in a room is a `user` and only the
/// box is the `assistant`, so an answer — by this box or by another the
/// household runs — is one voice to the people reading it, whichever name
/// signed the fact.
pub fn speaker_name(role: Role, author: &str) -> String {
	named(&assistant_name(), role, author)
}

/// [`speaker_name`] with the assistant's name already in hand: a transcript
/// names every message with one read of the knob.
fn named(assistant: &str, role: Role, author: &str) -> String {
	match role {
		Role::User => author.to_string(),
		_ => assistant.to_string(),
	}
}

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
	/// **Who said it** (`docs/tavla.md` §0): the fact's author — a username, or
	/// the box's own name for an answer. Empty when nobody said (a tree no save
	/// has landed, an answer whose box a file never named).
	pub author: String,
	/// A display name for that author: the username as it is, or the
	/// assistant's own name when the words are the box's
	/// ([`speaker_name`]). What a device shows — it never reads a knob.
	pub name: String,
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
///
/// **No kind here on purpose.** The tree keeps no mime and a name is the
/// uploader's word ([`crate::types::Attachment`]), so what a file *is* comes
/// from the box that holds it: the client asks the record itself, one cheap
/// `HEAD` (a web chat reads kurji's `Content-Type` and caches it by id). An
/// extension guess on this struct would be a second, worse answer sitting
/// next to the true one — and it was.
#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct AttachmentView {
	pub id: String,
	pub name: String,
	/// Where the bytes are served (`/kurji/<id>`) — a same-origin route, so
	/// the transcript renders and downloads without asking the box anything else.
	pub url: String,
}

impl AttachmentView {
	pub fn of(file: &crate::types::Attachment) -> Self {
		Self {
			id: file.id.clone(),
			name: file.name.clone(),
			url: file.url(),
		}
	}
}

/// The turn in flight, message-shaped: the very schema a [`ViewMessage`]
/// has — partial parts (thinking so far, text so far, tool chips possibly
/// unfinished). A device renders it exactly like a message.
pub type Pending = ViewMessage;

/// The transcript view, `conversations/<id>` on the stream — complete at
/// any instant: the saved path, and the turn in flight if there is one.
/// The turn rides `pending` from its registration until its finishing save
/// is durable, so `pending: null` with the answer in `messages` is the
/// settled state — the answer and the turn's end arrive together — and a
/// fetch can still be behind a save it has not heard about.
///
/// While the turn runs, `messages` stop at the node it continues from,
/// except that a person's message above the cut is shown where it landed
/// ([`path_under_turn`]) — only the turn's own words ride `pending`.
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
	/// twice, here and there — and a person's message above that cut is
	/// still shown.
	pub pending: Option<Pending>,
}

/// One row of `conversations`, the sidebar (`docs/tavla.md` §3).
#[derive(Debug, Serialize, Clone)]
pub struct Summary {
	pub id: String,
	pub title: String,
	/// **Whether the title is a name** (`Op::TitleSet` — the settings screen's
	/// `rename`, the name a picker typed at the birth
	/// ([`crate::ends::born_title`]), or the one line a box 1:1 gave itself from
	/// its first exchange, [`crate::naming`]) and not the box's own derivation
	/// from the first thing said ([`title`]). A header reads the chat's name
	/// either way; a **drawer** needs them apart, because a room's row is who it
	/// is with: a chat that wears a name says it, and one that has none says its
	/// people rather than its first line.
	pub named: bool,
	/// Unix seconds.
	pub updated: u64,
	pub created: u64,
	pub effort: Option<String>,
	pub running: bool,
	/// The room's people, in the canonical order — what the UI draws its
	/// avatars and chips from.
	pub members: Vec<String>,
	/// Whether the box is in the room (`docs/tavla.md` §1) — the picker's other
	/// act, and what a device reads to know a mention in this room is
	/// addressed to nobody. Carried so a room made elsewhere reads the same on
	/// every device.
	pub assistant: bool,
	/// **The member's own dot** (`docs/tavla.md` §5, [`unread`]) — never
	/// anybody else's, and never a device's cache.
	pub unread: bool,
	/// The newest message on the head path, or `null` when the room has
	/// nothing said in it yet.
	pub last: Option<Last>,
}

/// The newest message, as a row shows it (`docs/tavla.md` §3): who said it,
/// and one line of what they said. The sidebar's second line — and what a
/// device composes a notification sentence from locally (§6): the carrier
/// still learns nothing.
#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct Last {
	pub author: String,
	pub name: String,
	pub preview: String,
	pub at: u64,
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

/// The path the transcript reads while a turn runs: [`visible_path`]'s cut at
/// the turn's anchor, **except that a person's message above the cut stays**.
///
/// The turn's own nodes above the anchor — its answer, its tool traffic —
/// ride `pending` and are never shown twice. A message somebody typed while
/// the box was answering is nobody's turn: the box accepted it, saved it and
/// pinged the room, so a view that cut it away would deliver a 202 for a
/// message that never appears until the turn ends — minutes later on a slow
/// model, and never on a stuck one (`docs/tavla.md` §4, "a mention is never
/// dropped"; `docs/tavla_sync.md`, Send).
fn path_under_turn(tree: &ConversationTree, upto: Option<&str>) -> Vec<usize> {
	let path = visible_path(tree, None);
	let Some(anchor) = upto else {
		return path;
	};
	let Some(pos) = path.iter().position(|&i| tree.nodes[i].key == anchor) else {
		// The anchor is off the path (a drop, a fork): the whole path reads.
		return path;
	};
	path
		.into_iter()
		.enumerate()
		.filter(|&(at, idx)| at <= pos || tree.nodes[idx].message.role == Role::User)
		.map(|(_, idx)| idx)
		.collect()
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

/// **Whitespace is not words** — the send end's own rule
/// (`web/apps/tavla/lib/attach.js::sendable`: *a box of spaces sends nothing*),
/// said again for what comes the other way. A model that emits a blank content
/// said nothing, and a part for it is a part that draws nothing: the bubble it
/// claims is a plate with padding and no line in it — the empty olive blob the
/// owner found under her name while she called a tool (2026-10-04), which is
/// exactly where a box writes one: `"\n\n"` between a thought and a call.
///
/// The *text* is never trimmed — a part is kept byte for byte (`Let me look. `
/// keeps its trailing space, pinned below); only a part with nothing in it is
/// not a part.
pub fn has_words(text: &str) -> bool {
	!text.trim().is_empty()
}

/// Fold the visible path into displayed messages. `upto` is the node a
/// running turn continues from — the turn's own words past it ride `pending`,
/// while a person's message that landed there is shown ([`path_under_turn`]).
pub fn project(tree: &ConversationTree, upto: Option<&str>) -> Vec<ViewMessage> {
	let mut out: Vec<ViewMessage> = Vec::new();
	let mut current: Option<ViewMessage> = None;
	// One read of the knob for the whole transcript.
	let assistant = assistant_name();

	let flush = |current: &mut Option<ViewMessage>, out: &mut Vec<ViewMessage>| {
		if let Some(m) = current.take()
			&& !m.parts.is_empty()
		{
			out.push(m);
		}
	};

	for idx in path_under_turn(tree, upto) {
		let node = &tree.nodes[idx];
		let msg = &node.message;
		match msg.role {
			Role::System => {},
			Role::User => {
				flush(&mut current, &mut out);
				out.push(ViewMessage {
					role: ViewRole::User,
					author: node.author.clone(),
					name: named(&assistant, msg.role, &node.author),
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
					author: node.author.clone(),
					name: named(&assistant, msg.role, &node.author),
					content: String::new(),
					node: node.key.clone(),
					at: node.timestamp,
					parts: Vec::new(),
					attachments: Vec::new(),
				});
				// Thinking came before anything this step said, and is its own
				// part: a step that thought, called, thought again, then answered
				// reads in that order.
				if let Some(thinking) = msg
					.reasoning_content
					.as_deref()
					.filter(|t| has_words(t))
				{
					a.parts.push(Part::Reasoning {
						text: thinking.to_string(),
					});
				}
				if let Some(text) = msg.content.as_deref().filter(|c| has_words(c)) {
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
				a.author = node.author.clone();
				a.name = named(&assistant, msg.role, &node.author);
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
					a.author = node.author.clone();
					a.name = named(&assistant, msg.role, &node.author);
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

/// **The member's dot** (`docs/tavla.md` §5): the rule, in one place.
///
/// A row is unread when the head path holds a message **after** the member's
/// watermark whose author is not them — their own messages never make a room
/// unread, wherever they were typed (the same message sent from a phone is
/// the same message at the laptop), and a message the box wrote is not theirs
/// either, so an answer that landed while they were away is exactly what the
/// dot is for (`Lyra finished in Groceries.`, §6). Or when the watermark is
/// **not on the head path at all** — someone dropped or edited around it —
/// because the safe direction is always *more* unread, never less. A member
/// who has marked nothing yet holds the same ground as one whose mark fell
/// off: everything is new to them.
///
/// `seen` is the watermark the **fold** holds ([`Owned::seen_of`]), never a
/// file's — a watermark is nobody else's business and never reaches a copy
/// (`docs/family_services.md`, tavla). A room with no messages is not unread:
/// there is nothing to have missed.
pub fn unread(tree: &ConversationTree, seen: Option<&str>, member: &str) -> bool {
	let Some(head) = tree.head_idx() else {
		return false;
	};
	let path = tree.path_to(head);
	// Where the watermark sits on the path; off it, everything counts.
	let start = match seen {
		Some(mark) => path
			.iter()
			.position(|&i| tree.nodes[i].key == mark)
			.map_or(0, |pos| pos + 1),
		None => 0,
	};
	path[start..]
		.iter()
		.any(|&i| tree.nodes[i].author != member)
}

/// The newest message on the head path, as a row shows it: the last node the
/// room reads that is a *message* — a person's line or an answer (tool
/// results are parts of the answer above them, and a system node is nobody's
/// words).
///
/// A message with no words previews its first file's name, the way the title
/// does; one that only thought previews nothing. Both are honest: a sidebar
/// row is a person's words, never a log line.
fn last_message(tree: &ConversationTree, assistant: &str) -> Option<Last> {
	let head = tree.head_idx()?;
	let node = tree
		.path_to(head)
		.into_iter()
		.rev()
		.map(|i| &tree.nodes[i])
		.find(|node| matches!(node.message.role, Role::User | Role::Assistant))?;
	let said = node
		.message
		.content
		.as_deref()
		.map(str::trim)
		.filter(|c| !c.is_empty())
		.map(|c| truncate_preview(c, PREVIEW_CHARS))
		.or_else(|| {
			node
				.message
				.attachments
				.first()
				.map(|file| truncate_preview(file.name.trim(), PREVIEW_CHARS))
		})
		.unwrap_or_default();
	Some(Last {
		author: node.author.clone(),
		name: named(assistant, node.message.role, &node.author),
		preview: said,
		at: node.timestamp,
	})
}

/// **One row of the sidebar**, from the log's word when this box has one.
///
/// `tree` is the member's own copy of the conversation — the file, which is
/// how the member's conversations are listed at all. `held` is what the log
/// folds that conversation to ([`Owned`]), and it is the better answer
/// wherever it is there: it carries the room (a `MembersSet` the file has not
/// written yet) and **the member's watermark**, which never reaches a file.
///
/// Where the log says nothing there is no watermark anywhere, and §5's own
/// reading of a member who has marked nothing applies: a room this box holds
/// anything in reads unread — the safe direction, and no lie about what it
/// cannot know. On a box with no log at all — a conversation no fact speaks
/// for — that dot is one nobody can clear: there is nowhere to write the
/// watermark to. The named residue, and the price of never hiding a message.
pub fn summary(
	tree: &ConversationTree,
	running: bool,
	member: &str,
	held: Option<&Owned>,
) -> Summary {
	let tree = held.map_or(tree, |owned| &owned.tree);
	let room = held.map_or_else(|| tree.metrics.room(member), |owned| owned.room.clone());
	Summary {
		id: tree.id.clone(),
		title: title(tree),
		named: tree.metrics.title.as_deref().is_some_and(|t| !t.is_empty()),
		updated: tree.metrics.last_seen,
		created: tree.metrics.first_seen,
		effort: tree.metrics.effort.clone(),
		running,
		members: room.members.into_iter().collect(),
		assistant: room.assistant,
		unread: unread(tree, held.and_then(|owned| owned.seen_of(member)), member),
		last: last_message(tree, &assistant_name()),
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
		conversation::{ClientMetrics, Room, spine::Owned},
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
			Message::tool("jarob", "[1]".into()),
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

	/// **A blank step is no part** (the owner's report, 2026-10-04: an empty plate
	/// under her name, with the spinner above it, while she called a tool). A box
	/// writes `"\n\n"` between a thought and a call, and the part it would open is
	/// a `.bubble` whose whole content is its padding — an empty plate; a blank
	/// *thinking* is the ledger's empty row. The text itself is never trimmed:
	/// `Let me look. ` above keeps its trailing space, and stays.
	#[test]
	fn a_blank_step_is_no_part() {
		let mut t = ConversationTree::new("blank_test".into(), ClientMetrics::default());
		let u = t.add_node(None, Message::user("draw me a duck"));
		let a1 = t.add_node(
			Some(u),
			Message::assistant_tool_calls(Some("\n\n".into()), vec![call(
				"vubok",
				"gen_image",
			)])
			.with_reasoning(Some("  \n ".into())),
		);
		let r1 = t.add_node(Some(a1), Message::tool("vubok", "[]".into()));
		t.add_node(Some(r1), Message::assistant(Some("Here it is.\n".into())));

		let msgs = project(&t, None);
		let a = &msgs[1];
		assert_eq!(a.parts.len(), 2, "the call, then her words: {:?}", a.parts);
		assert!(matches!(&a.parts[0], Part::Tools { .. }), "{:?}", a.parts);
		assert!(
			matches!(&a.parts[1], Part::Text { text, .. } if text == "Here it is.\n"),
			"{:?}",
			a.parts
		);
		assert_eq!(a.content, "Here it is.\n", "her words, and none of the blank");
	}

	/// A pending as a turn would hand out, for view tests: message-shaped,
	/// which is all `pending` is.
	fn pending(node: &str, text: &str) -> Pending {
		ViewMessage {
			role: ViewRole::Assistant,
			author: "box".into(),
			name: assistant_name(),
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

	/// The same conversation with speakers on it, the way a room's file has
	/// them (`ConversationNode::author`).
	fn spoken(mut t: ConversationTree) -> ConversationTree {
		for node in &mut t.nodes {
			node.author = match node.message.role {
				Role::User => "anna".to_string(),
				_ => "box".to_string(),
			};
		}
		t
	}

	/// What the log folds a conversation to — its tree, its room, and the
	/// members' watermarks (`spine::Owned`), for the sidebar's tests.
	fn owned(tree: &ConversationTree, members: &[&str], seen: &[(&str, &str)]) -> Owned {
		let names: Vec<String> = members.iter().map(|m| m.to_string()).collect();
		Owned {
			user: members[0].to_string(),
			tree: tree.clone(),
			room: Room {
				members: Room::canonical(&names),
				assistant: true,
			},
			folders: names.iter().cloned().collect(),
			seen: seen
				.iter()
				.map(|(who, key)| (who.to_string(), key.to_string()))
				.collect(),
		}
	}

	fn file(name: &str) -> crate::types::Attachment {
		crate::types::Attachment {
			id: "hobab_dabab_kizuz_bogab".into(),
			name: name.into(),
		}
	}

	/// **A message says who said it** (`docs/tavla.md` §0). Without it a room
	/// is a wall of unattributed text — for the people reading it and for the
	/// model.
	#[test]
	fn a_message_names_its_speaker() {
		let t = spoken(tree());
		let msgs = project(&t, None);
		assert_eq!(msgs[0].author, "anna");
		assert_eq!(msgs[0].name, "anna", "a person is their username");
		let a = &msgs[1];
		assert_eq!(a.author, "box", "the fact's author for an answer");
		assert_eq!(
			a.name,
			assistant_name(),
			"the box shows as the assistant, whichever name signed it"
		);
		assert!(!a.name.is_empty(), "a name, never a knob key");
		assert!(!a.name.contains("://"), "and never an address");

		// A line nobody signed says nothing, and still names the box:
		// the role is what makes an answer the assistant's.
		let bare = project(&tree(), None);
		assert_eq!(bare[0].author, "", "nobody signed this line");
		assert_eq!(bare[1].name, assistant_name());
	}

	/// **The member's dot** (`docs/tavla.md` §5), all of its cases: after the
	/// watermark counts, your own words never do, and a watermark off the path
	/// is unread in the safe direction.
	#[test]
	fn the_dot_is_computed_from_the_members_own_watermark() {
		let t = spoken(tree());
		let key = |i: usize| t.nodes[i].key.as_str();
		// user, assistant(tool call), tool, assistant, user, assistant.
		let head = key(5);

		assert!(
			unread(&t, None, "anna"),
			"nothing marked: everything is new"
		);
		assert!(unread(&t, Some(key(4)), "anna"), "the box spoke after it");
		assert!(
			unread(&t, Some("zzzzz"), "anna"),
			"a mark the room no longer reads is more unread, never less"
		);
		assert!(!unread(&t, Some(head), "anna"), "marked at the head");

		// Your own message, from wherever it was typed, is never news to you
		// (§5) — and is news to everybody else.
		let mut mine = ConversationTree::new("view_mine".into(), ClientMetrics::default());
		let first = mine.add_node(None, Message::user("one"));
		mine.add_node(Some(first), Message::user("two"));
		let mine = spoken(mine);
		assert!(!unread(&mine, Some(key(0)), "anna"), "her own second line");
		assert!(unread(&mine, Some(key(0)), "bo"), "but not to the room");
	}

	/// **The newest word** a row previews: the newest message on the head path —
	/// a tool result is part of the answer above it — and a message with no
	/// words previews its file, the way the title does.
	#[test]
	fn the_newest_word_is_the_newest_message() {
		// A conversation that ends in tool traffic: the assistant's call is the
		// newest message, and it said nothing.
		let mut t = ConversationTree::new("view_last".into(), ClientMetrics::default());
		let u = t.add_node(
			None,
			Message::user("look").with_attachments(vec![file("cat.png")]),
		);
		let a = t.add_node(
			Some(u),
			Message::assistant_tool_calls(None, vec![call("jarob", "find_photos")]),
		);
		t.add_node(Some(a), Message::tool("jarob", "[1]".into()));
		let t = spoken(t);
		let last = last_message(&t, &assistant_name()).expect("a message");
		assert_eq!(last.author, "box", "not the tool result it is folded into");
		assert_eq!(last.preview, "", "it said nothing, and the row says so");

		// The same conversation with the user's message at the head: a message
		// with no words is its file.
		let mut t = ConversationTree::new("view_last_file".into(), ClientMetrics::default());
		t.add_node(
			None,
			Message::user("").with_attachments(vec![file("cat.png")]),
		);
		let last = last_message(&spoken(t), &assistant_name()).expect("a message");
		assert_eq!(last.preview, "cat.png");
		assert_eq!(last.author, "anna");
	}

	/// **A row of the sidebar** (`docs/tavla.md` §3): the room's people, the
	/// member's own dot, and the newest message — three things a file does not
	/// hold all of, so the log's word wins where it is there.
	#[test]
	fn a_row_carries_members_the_dot_and_the_newest_word() {
		let t = spoken(tree());
		let head = t.nodes.last().unwrap().key.clone();

		// The file alone: §1's special case for the room, nobody's watermark
		// anywhere — which reads unread, the safe direction.
		let row = summary(&t, false, "anna", None);
		assert_eq!(row.members, ["anna"]);
		assert!(row.unread);
		assert_eq!(row.id, "view_test");
		assert_eq!(row.title, "find the lake photo please");
		assert!(!row.running);

		// And with the log behind it: both members, the reader's own mark.
		let held = owned(&t, &["anna", "bo"], &[("anna", &head)]);
		let row = summary(&t, true, "anna", Some(&held));
		assert_eq!(row.members, ["anna", "bo"]);
		assert!(!row.unread, "marked at the head: nothing after it");
		assert!(row.running);
		let last = row.last.expect("the newest message");
		assert_eq!(last.author, "box");
		assert_eq!(last.name, assistant_name());
		assert_eq!(last.preview, "Bye", "one line of what was said");
		assert_eq!(last.at, t.nodes[5].timestamp);

		// Bo has not read it, and the row says so.
		assert!(summary(&t, false, "bo", Some(&held)).unread);
	}

	/// A room with nothing in it: `last` is `null` — there is no newest
	/// message — and it is never unread, because there is nothing to miss.
	#[test]
	fn an_empty_room_has_no_last_and_is_never_unread() {
		let t = ConversationTree::new("view_empty".into(), ClientMetrics::default());
		let held = owned(&t, &["anna"], &[("anna", "zzzzz")]);
		let row = summary(&t, false, "anna", Some(&held));
		assert!(row.last.is_none());
		assert!(!row.unread, "an empty room is not a missed one");
		assert_eq!(row.members, ["anna"]);
		let v = serde_json::to_value(&row).unwrap();
		assert!(v["last"].is_null(), "the row says null, not nothing: {v}");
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
		let r1 = t.add_node(Some(a1), Message::tool("bafoj", "[1]".into()));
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
	fn dropping_a_message_moves_the_rest_onto_a_branch() {
		// Dropping an assistant turn takes its whole run (text, call, result)
		// and moves what followed onto the branch the run left, under the
		// question — the same nodes, under the same keys.
		let mut t = tree();
		let before = t.nodes.len();
		let run_end = t.nodes[3].key.clone();
		let tail: Vec<String> = [4, 5].iter().map(|&i| t.nodes[i].key.clone()).collect();
		assert!(t.drop_message(&run_end));
		let msgs = project(&t, None);
		let texts: Vec<&str> = msgs.iter().map(|m| m.content.as_str()).collect();
		assert_eq!(texts, ["find the lake photo\nplease", "thanks", "Bye"]);
		// Nothing deleted and nothing minted: the old run is still a branch,
		// and the tail is the same two nodes it was.
		assert_eq!(t.nodes.len(), before, "a move mints no node");
		assert_eq!(
			vec![t.nodes[4].key.clone(), t.nodes[5].key.clone()],
			tail,
			"the tail keeps its keys"
		);
		assert_eq!(
			t.metrics.head.as_deref(),
			Some(msgs.last().unwrap().node.as_str())
		);
		assert_eq!(
			t.nodes[0].children.len(),
			2,
			"the question now has two children: the dropped run and the branch"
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
