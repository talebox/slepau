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
//!
//! A long chat is read a page at a time: [`project_window`] folds the same
//! path around a key the caller named and keeps the messages of that page,
//! with the message above it and the two edges that say whether the log goes
//! on. The fold is one rule either way (`fold_span`).

use common::{knobs, models};
use serde::Serialize;

use super::{
	list_conversations,
	spine::Owned,
	tree::{ConversationNode, ConversationTree, Room},
};
use crate::types::{Message, Role, truncate_preview};

/// How many characters of the first message make the sidebar title.
const TITLE_CHARS: usize = 50;

/// How many characters of the newest message a sidebar row shows — one line,
/// a glance, not the message (`docs/tavla.md` §3).
const PREVIEW_CHARS: usize = 80;

/// **What the box answers as** (`docs/tavla.md` §0): the name the household
/// gave her (`assistant.name` — the settings screen's *Its name*), and behind
/// it the name of the row the `thinking` binding asks, so a box nobody named
/// is still called something rather than nothing. Never an address, and never
/// a knob key the web would have to know. Read now rather than at boot, so a
/// super who renames her is heard on the next view.
///
/// **One box, one name.** Everything else already calls her this: the prompt
/// tells her so (`proxy::system_prompt`), the mention parse looks for it
/// (`proxy::mentions`), the notification sentence says it and the settings
/// screen shows it — so the transcript draws it too. The *model* behind her is
/// a different question ([`model_name`]): a household names its model
/// `llm-big` and its assistant `Lyra`.
pub fn assistant_name() -> String {
	let called = knobs::text("assistant.name");
	if called.is_empty() {
		model_name()
	} else {
		called
	}
}

/// **The model behind her** — the name of the row the `thinking` binding asks,
/// falling back to what the assistant is called when that row has no name.
///
/// A different question from [`assistant_name`], and the reason both exist:
/// the empty state names the model a new chat will think with
/// (`socket::user_view`'s `model`), while every message wears her own name.
/// Read now rather than at boot, so a super who points the thinking model
/// elsewhere is heard on the next view.
pub fn model_name() -> String {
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

/// A slice of an assistant message — the same shape streaming and settled,
/// so a device renders the pending turn and the saved one alike.
#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Part {
	/// What the model thought before it said or called anything. A part of
	/// the transcript, saved in the tree like the text — and never sent
	/// upstream as history (`proxy::inject_params`).
	Reasoning {
		text: String,
	},
	/// What the model said, once: `text` is its own words, and
	/// [`ViewMessage::content`] is the concatenation of every text part's —
	/// nothing else on the wire repeats them (the copy path reads `content`,
	/// the reveal reads `text`).
	Text {
		text: String,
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
	/// **The message as the one line a person reads** — [`readable_markdown`]'s
	/// words, markers gone and every word kept, or a file's own name when it said
	/// none, bounded to [`PREVIEW_CHARS`] the way a row's last line is. What a
	/// phone's shade can show: Android's bubble and title take a plain
	/// `CharSequence` and render no markdown, so the box hands the words rather
	/// than the `content` that drew them
	/// (`app/src-tauri/src/notify.rs::tail_lines`). Absent when the message said
	/// nothing a one-liner can show — the same emptiness the row's preview has.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub preview: String,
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
	/// What this message answers, resolved (`Message::reply_to` in the tree): a
	/// quote bar above a person's bubble. Absent when it answers nothing.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reply: Option<ReplyView>,
}

/// One attachment as a device shows it.
///
/// **No kind here on purpose.** The tree keeps no mime and a name is the
/// uploader's word ([`crate::types::Attachment`]), so what a file *is* comes
/// from the box that holds it: the client asks the record itself, one cheap
/// `HEAD` (a web chat reads kurji's `Content-Type` and the `x-media-width`/
/// `-height` a picture's box is reserved from before its bytes, and caches
/// both by id). An extension guess on this struct would be a second, worse
/// answer sitting next to the true one — and it was.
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

/// **What a message answers**, resolved — the quote bar above a person's
/// bubble (`crate::types::Message::reply_to`).
///
/// A *reference, never a copy*: `node` is the address the tap aims at, and the
/// target's words are not here at all — the full message stays where it is,
/// which is the whole point (in a long chat the target may be far up the log,
/// and a copy would have had to be trimmed).
///
/// When the key names no node *this view draws* — deleted since, or on a
/// branch the read left behind — every field is still here and `gone` says so
/// first, so a device reads one shape and decides: a `gone` bar is drawn as
/// gone and taps nothing, because a failure is never silent.
#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct ReplyView {
	/// The node key the reply answers — the address a tap aims at.
	pub node: String,
	/// Whether that address is still on the path this view folds.
	pub gone: bool,
	/// The target's speaker, in the transcript's own spelling ([`speaker_name`]);
	/// `null` when gone.
	pub author: Option<String>,
	/// One line of the target's words as a person reads them
	/// ([`preview_of`]: a picture says its own alt words, not its URL) — its
	/// first file's name when it has none — `null` when gone. A **preview,
	/// never a stand-in**.
	pub preview: Option<String>,
}

/// **One line of a message's words** — [`readable_markdown`]'s words, or a
/// file's own name when it said none, bounded to `max`. The one rule
/// [`preview_of`] (a drawer's last line, a reply bar) and
/// [`ViewMessage::preview`] (a phone's bubble) both read, so a room's preview
/// and its bubble can never disagree.
fn preview_line(content: Option<&str>, first_file: Option<&str>, max: usize) -> String {
	match content.map(str::trim).filter(|c| !c.is_empty()) {
		Some(words) => truncate_preview(readable_markdown(words).trim(), max),
		None => first_file.map_or(String::new(), |name| truncate_preview(name.trim(), max)),
	}
}

/// [`preview_of`] with the message already reduced to its words: the one line
/// a turn still being written shows ([`crate::turns::Turn::pending`]), read
/// now so a device never sees a stale one.
pub fn preview_now(content: &str) -> String {
	preview_line(Some(content), None, PREVIEW_CHARS)
}

/// **One line of a message**, as a preview: its words as a person reads them
/// ([`readable_markdown`]), or the name of its first file when it said none.
/// The rule a drawer's last line, a reply bar (`reply_view`) and the prompt's
/// reply quote (`proxy::quote_line`) all read, with `max` for how much of it
/// fits the place it is going.
pub fn preview_of(message: &Message, max: usize) -> String {
	preview_line(
		message.content.as_deref(),
		message.attachments.first().map(|f| f.name.as_str()),
		max,
	)
}

/// A picture that wrote no alt text, in a preview ([`readable_markdown`]).
const PICTURE: &str = "a picture";

/// **What a person reads in a line of markdown** — the words a preview is cut
/// from, with **every marker gone and every word kept**: an image embed says
/// its own alt words (`![a cat](url)` → `a cat`, and [`PICTURE`] when it wrote
/// none), a link says its text (`[docs](url)` → `docs`), a heading, a list item
/// or a blockquote loses its block marker (`# h`, `- h`, `> h` → `h`), emphasis
/// and code lose their ticks (`**bold**` → `bold`, `` `code` `` → `code`), and
/// runs of whitespace collapse to one space, so the whole of a message reads as
/// the one line a preview is. Nothing is invented.
///
/// The models write pictures as markdown — `gen_image`'s answer *is*
/// `![title](url)` — so a preview that took the line whole showed a URL and cut
/// it mid-path (the owner's report, 2026-10-04: a reply bar quoting
/// `![young woman …](/kurji/ragil_hurur_sojif_ju…`).
///
/// **One rule, two readers.** The notification and the chat list row both read
/// the box's own `preview` ([`preview_of`]), and a phone's shade and bubble take
/// a plain string — no markdown — so the strip is the box's job and these are
/// the words it hands over (the owner's report: the notification and the drawer
/// row showed `**`). The browser's twin is
/// `web/apps/tavla/lib/reply.js::readable_markdown`, which carries the same
/// rules for the reference a tap builds.
fn readable_markdown(line: &str) -> String {
	// The link and image rule first, over the whole line: a URL is never read
	// back as a word, and a marker inside a label is still a marker.
	let linked = link_words(line);
	let mut lines: Vec<String> = Vec::new();
	for raw in linked.lines() {
		let body = strip_ticks(strip_block(raw));
		let words: Vec<&str> = body.split_whitespace().collect();
		if !words.is_empty() {
			lines.push(words.join(" "));
		}
	}
	lines.join(" ")
}

/// The link and image half of [`readable_markdown`]: an embed's own words, its
/// label or [`PICTURE`], never its URL.
fn link_words(line: &str) -> String {
	let chars: Vec<char> = line.chars().collect();
	let mut out = String::new();
	let mut at = 0;
	while at < chars.len() {
		let image = chars[at] == '!' && chars.get(at + 1) == Some(&'[');
		let open = if image { at + 1 } else { at };
		if chars[at] == '[' || image {
			let close = chars
				.iter()
				.skip(open + 1)
				.position(|c| *c == ']')
				.map(|at| at + open + 1);
			let shut = close.and_then(|close| {
				(chars.get(close + 1) == Some(&'(')).then(|| {
					chars
						.iter()
						.skip(close + 2)
						.position(|c| *c == ')')
						.map(|at| at + close + 2)
				})
			});
			if let (Some(close), Some(Some(shut))) = (close, shut) {
				let label: String = chars[open + 1..close].iter().collect();
				let label = label.trim();
				if !label.is_empty() {
					out.push_str(label);
				} else if image {
					out.push_str(PICTURE);
				}
				at = shut + 1;
				continue;
			}
		}
		out.push(chars[at]);
		at += 1;
	}
	out
}

/// The block markers [`readable_markdown`] drops from the front of a line: a
/// blockquote's `>` (however deeply nested), a heading's `#`s, a list's bullet
/// (`- `, `* `, `+ `) or number (`1. `, `1) `). A `#` or `-` with no word
/// boundary behind it is nobody's marker — `#talebox` is a tag and `-5` a
/// number, so they stay.
fn strip_block(line: &str) -> &str {
	let mut s = line.trim_start();
	while let Some(rest) = s.strip_prefix('>') {
		s = rest.trim_start();
	}
	let hashes = s.len() - s.trim_start_matches('#').len();
	if hashes > 0 && s[hashes..].chars().next().is_some_and(char::is_whitespace) {
		s = s[hashes..].trim_start();
	}
	if s.starts_with(['-', '*', '+'])
		&& s[1..].chars().next().is_some_and(char::is_whitespace)
	{
		return s[1..].trim_start();
	}
	let digits = s.bytes().take_while(u8::is_ascii_digit).count();
	if let Some(rest) = s.get(digits..)
		&& let Some(rest) = rest.strip_prefix('.').or_else(|| rest.strip_prefix(')'))
		&& rest.chars().next().is_none_or(char::is_whitespace)
	{
		return rest.trim_start();
	}
	s
}

/// The inline half of [`readable_markdown`]: code ticks, and the emphasis
/// markers a word wears (`**bold**`, `_italic_`, `` `code` ``). A run of `*` or
/// `_` is a marker only where it opens or closes a word — a `_` inside
/// `snake_case` is a letter of it, and a `*` between spaces is nobody's.
fn strip_ticks(line: &str) -> String {
	let chars: Vec<char> = line.chars().collect();
	let mut out = String::new();
	let mut at = 0;
	while at < chars.len() {
		let c = chars[at];
		if c == '`' {
			while at < chars.len() && chars[at] == '`' {
				at += 1;
			}
			continue;
		}
		if c == '*' || c == '_' {
			let mut end = at;
			while end < chars.len() && chars[end] == c {
				end += 1;
			}
			let before = at == 0 || chars[at - 1].is_whitespace();
			let after = end == chars.len() || chars[end].is_whitespace();
			if end - at <= 3 && (before != after) {
				at = end;
				continue;
			}
		}
		out.push(c);
		at += 1;
	}
	out
}

/// Resolve one `reply_to` against the keys this view folds.
///
/// **A node that is not drawn is gone, however it left.** A delete keeps the
/// node in the tree and moves the read past it (`ConversationTree::drop_message`),
/// and a fork leaves the old branch where it was — in both cases the key still
/// names a node, and neither is a place a tap can land. So the question is the
/// *path this view folds*, never the tree at large.
fn reply_view(
	tree: &ConversationTree,
	key: &str,
	drawn: &std::collections::HashSet<&str>,
	assistant: &str,
) -> ReplyView {
	match tree.node_by_key(key).filter(|_| drawn.contains(key)) {
		Some(idx) => {
			let node = &tree.nodes[idx];
			ReplyView {
				node: key.to_string(),
				gone: false,
				author: Some(named(assistant, node.message.role, &node.author)),
				preview: Some(preview_of(&node.message, PREVIEW_CHARS)),
			}
		},
		None => ReplyView {
			node: key.to_string(),
			gone: true,
			author: None,
			preview: None,
		},
	}
}

/// The conversation of the caller's own that draws `key`, if any: the walk and
/// the wall [`conversation_holding`] and [`node_view`] share.
///
/// Membership is the **path the view folds** ([`path_under_turn`]), and only
/// the caller's own directory is read ([`list_conversations`]).
fn tree_holding(user: &str, key: &str) -> Option<ConversationTree> {
	list_conversations(user).into_iter().find(|tree| {
		let path = path_under_turn(tree, None);
		path.iter().any(|&i| tree.nodes[i].key == key)
	})
}

/// **Which of the member's own conversations draws `key`** — the chat a
/// message link opens, or `None`.
///
/// Membership is the **path the view folds** ([`path_under_turn`]), the same
/// question the window read asks before it opens around a key: a node a drop
/// or a fork left behind is not drawn, and a key nothing draws is nobody's
/// address. Only the caller's own directory is read
/// ([`list_conversations`]), so a key in another member's chat is not found
/// here at all — the wall the drawer, search and every other read keep.
/// The walk itself is [`tree_holding`]'s.
///
/// **What the lookup costs**: one walk of the member's conversations — each
/// file's parse is cached (`manager::load_conversation`), so it is one in-memory
/// path read per chat until the key is found, and nothing is written.
/// The overlay's own search pays the same walk for the same reason.
pub fn conversation_holding(user: &str, key: &str) -> Option<String> {
	tree_holding(user, key).map(|tree| tree.id)
}

/// **The message a node key names**, in the shape a reply bar wears
/// ([`ReplyView`]) — a key standing on its own: a `/x/` link inside another
/// record, or the socket's `messages/<key>`. `gone` when no conversation of
/// the member's own draws it, exactly as a deleted target reads, so a device
/// reads one shape either way and a key nobody holds is never a card.
///
/// The same walk and the same wall as [`conversation_holding`], both
/// [`tree_holding`]'s: the caller's own logs only, so somebody else's message
/// is found here by nobody.
pub fn node_view(user: &str, key: &str) -> ReplyView {
	let assistant = assistant_name();
	if let Some(tree) = tree_holding(user, key) {
		let path = path_under_turn(&tree, None);
		let drawn: std::collections::HashSet<&str> =
			path.iter().map(|&i| tree.nodes[i].key.as_str()).collect();
		return reply_view(&tree, key, &drawn, &assistant);
	}
	ReplyView {
		node: key.to_string(),
		gone: true,
		author: None,
		preview: None,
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
	/// The displayed message just above `messages` when this read is a page
	/// ([`transcript_window`]) — the neighbour a client feeds its day-label,
	/// burst-clock and run-head rules, so a page's first message does not earn a
	/// boundary row it did not earn ([`Window::before`], `docs/tavla.md` §3).
	/// Omitted (`null`) on the whole view: there is nothing above the whole read.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub before: Option<ViewMessage>,
	/// Whether the path holds a displayed message above `before` — what a "load
	/// earlier" reads. Always present; false on the whole view.
	pub has_before: bool,
	/// Whether the path holds a displayed message below the page's last — what a
	/// "load later" reads, and the edge that says the page holds the tail, where
	/// `pending` lives. Always present; false on the whole view.
	pub has_after: bool,
	/// The turn answering right now, or null. While it runs, `messages`
	/// stop at the node it continues from — the same node is never shown
	/// twice, here and there — and a person's message above that cut is
	/// still shown. On a page it rides **only** a page that holds the tail
	/// ([`transcript_window`]).
	pub pending: Option<Pending>,
}

/// One row of `conversations`, the sidebar (`docs/tavla.md` §3).
#[derive(Debug, Serialize, Clone)]
pub struct Summary {
	pub id: String,
	/// **The row's own name for the chat**, viewer-aware where the member is
	/// known (`row_title`): a room with one other person is named by that person,
	/// whatever `metrics.title` holds. Everybody else reads [`title`] — a group
	/// its name or first line, the box's own thread its name.
	pub title: String,
	/// **Whether the stored title is a name** (`Op::TitleSet` — the settings
	/// screen's `rename`, the name a picker typed at the birth
	/// ([`crate::ends::born_title`]), or the one line a box 1:1 gave itself from
	/// its first exchange, [`crate::naming`]) and not the box's own derivation
	/// from the first thing said ([`title`]). A header reads the chat's name
	/// either way; a **drawer** needs them apart, because a room's row is who it
	/// is with: a chat that wears a name says it, and one that has none says its
	/// people rather than its first line. A **pair** is the exception either way:
	/// its row title is the other person (`row_title`), so `named` reads the
	/// stored title there and never what the row shows.
	pub named: bool,
	/// **Is this room a pair** — exactly one other person in it ([`others`])?
	/// The same fact [`row_title`] reads to name the row by that person, said
	/// once more for a reader that needs it apart from the name: a notice's
	/// sentence (`notify::chat_notice`) must not name a pair's room at all — the
	/// row already says `milo`, and `milo wrote in milo.` is nobody's sentence —
	/// while the bubble's own title still reads that person (`Summary::title`).
	/// Never a redefinition of [`Summary::named`]: a pair's stored title is still
	/// a name there.
	pub pair: bool,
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
	/// **The member's own read mark** for the room ([`Owned::seen_of`],
	/// `docs/tavla.md` §5): the node their `Seen` watermark has reached, or
	/// `null` when the box holds no mark for them — a box with no log holds
	/// none, and [`unread`] reads that as everything new. Rides the row so a
	/// device can ask its room only for what is new past it (`notify::tails`),
	/// never the lines it has already read.
	pub seen: Option<String>,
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
	/// **The node this line was said at** — the key [`last_message`] found, and
	/// the one thing the row's `at` cannot stand in for: `/seen` marks a node,
	/// not a time (`crate::ends::post_seen`). It rides the row so a notification
	/// bubble can say what it drew and mark exactly that read (`notify::Notice`).
	pub node: String,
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
///
/// **This is the box's own title, not a row's** — it knows no viewer. A room
/// with one other person does not wear it at all ([`row_title`]).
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
		.map(|c| truncate_preview(readable_markdown(c.trim()).trim(), TITLE_CHARS))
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

/// **What a row calls the chat, for the member reading it** — the web's own
/// rule (`web/apps/tavla/lib/rooms.js::row_title`, the owner's ruling of
/// 2026-09-28), said again where the box knows the viewer: **a room with
/// exactly one other person is named by that person**, whatever `metrics.title`
/// holds. A pair cannot be renamed (`lib/rooms.js::pair`), so a `TitleSet` on
/// it is read by nothing — and the name one side's box minted is the *other*
/// side's name, which is exactly what must not show (`rubend` over a room milo
/// knows as himself). Everybody else reads [`title`]: a group its name or its
/// first line, the box's own thread its name, a room with nobody else its first
/// line.
fn row_title(tree: &ConversationTree, room: &Room, member: &str) -> String {
	match others(room, member).as_slice() {
		[only] => (*only).clone(),
		_ => title(tree),
	}
}

/// The room's people besides `member`, in the room's own canonical order —
/// the one read [`row_title`]'s pair rule and a row's own [`Summary::pair`]
/// both come from, so a row never names a room its sentence refuses to name.
fn others<'a>(room: &'a Room, member: &str) -> Vec<&'a String> {
	room
		.members
		.iter()
		.filter(|name| name.as_str() != member)
		.collect()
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
pub fn has_words(text: &str) -> bool { !text.trim().is_empty() }

/// Where one displayed message begins and ends, as positions into `path`.
///
/// A message is a person's node, or the run of assistant and tool nodes
/// between two of them — [`fold_span`] is what makes a run one message. A page
/// is measured in these, never in nodes, so it can be sliced without ever
/// splitting a run.
fn span_at(tree: &ConversationTree, path: &[usize], at: usize) -> std::ops::Range<usize> {
	if tree.nodes[path[at]].message.role == Role::User {
		return at..at + 1;
	}
	let mut start = at;
	while start > 0 && tree.nodes[path[start - 1]].message.role != Role::User {
		start -= 1;
	}
	let mut end = at + 1;
	while end < path.len() && tree.nodes[path[end]].message.role != Role::User {
		end += 1;
	}
	start..end
}

/// The span immediately above `at`, where `at` begins one — `None` at the
/// start of the path.
fn span_before(
	tree: &ConversationTree,
	path: &[usize],
	at: usize,
) -> Option<std::ops::Range<usize>> {
	at.checked_sub(1).map(|prev| span_at(tree, path, prev))
}

/// Fold **one displayed message** out of the path — the node→message rule,
/// written once, which [`project`] runs over every span of the path and
/// [`project_window`] over the page alone.
///
/// `span` covers one message's nodes ([`span_at`]); `drawn` is the key set of
/// the **whole** path, never of a page (a reply resolves against the path the
/// view folds, [`reply_view`]), and `assistant` is the name one read of the
/// knob gave.
///
/// A person's node is a message whether or not it has words in it. A run of
/// assistant and tool nodes is one message when it holds a part — a thought, a
/// text, a call — and **no message at all** when it does not: a blank step
/// must not widen a page ([`has_words`]).
fn fold_span(
	tree: &ConversationTree,
	path: &[usize],
	span: std::ops::Range<usize>,
	drawn: &std::collections::HashSet<&str>,
	assistant: &str,
) -> Option<ViewMessage> {
	let mut current: Option<ViewMessage> = None;

	for &idx in &path[span] {
		let node = &tree.nodes[idx];
		let msg = &node.message;
		match msg.role {
			Role::System => {},
			Role::User => {
				// A person's node is a message of its own, and the span that
				// holds it holds nothing else ([`span_at`]).
				current = Some(ViewMessage {
					role: ViewRole::User,
					author: node.author.clone(),
					name: named(assistant, msg.role, &node.author),
					content: msg.content.clone().unwrap_or_default(),
					// The one rule, over the message's own words ([`preview_line`]).
					preview: String::new(),
					node: node.key.clone(),
					at: node.timestamp,
					parts: Vec::new(),
					attachments: msg.attachments.iter().map(AttachmentView::of).collect(),
					reply: msg
						.reply_to
						.as_deref()
						.map(|key| reply_view(tree, key, drawn, assistant)),
				});
			},
			Role::Assistant => {
				let a = current.get_or_insert_with(|| ViewMessage {
					role: ViewRole::Assistant,
					author: node.author.clone(),
					name: named(assistant, msg.role, &node.author),
					content: String::new(),
					// Filled from the run's own words when it is folded ([`fold_span`]).
					preview: String::new(),
					node: node.key.clone(),
					at: node.timestamp,
					parts: Vec::new(),
					attachments: Vec::new(),
					// A reply is a person's act (`Message::reply_to`): the box's
					// own run carries no quote bar.
					reply: None,
				});
				// Thinking came before anything this step said, and is its own
				// part: a step that thought, called, thought again, then answered
				// reads in that order.
				if let Some(thinking) = msg.reasoning_content.as_deref().filter(|t| has_words(t))
				{
					a.parts.push(Part::Reasoning {
						text: thinking.to_string(),
					});
				}
				if let Some(text) = msg.content.as_deref().filter(|c| has_words(c)) {
					a.content.push_str(text);
					match a.parts.last_mut() {
						Some(Part::Text { text: t }) => t.push_str(text),
						_ => a.parts.push(Part::Text {
							text: text.to_string(),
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
				a.name = named(assistant, msg.role, &node.author);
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
					a.name = named(assistant, msg.role, &node.author);
				}
			},
		}
	}
	// A run that holds no part is no message at all — the page it would sit in
	// is not widened by it.
	let mut m = current?;
	if m.role == ViewRole::Assistant {
		if m.parts.is_empty() {
			return None;
		}
		// A view is a settled transcript: a call the tree never saw answered
		// (a turn stopped between the call and its result) is over, not pending.
		for p in &mut m.parts {
			if let Part::Tools { tools } = p {
				for t in tools {
					t.done = true;
				}
			}
		}
	}
	// The one line, from the words the message folded to — [`preview_of`]'s rule
	// with the message already in hand.
	m.preview = preview_line(
		Some(&m.content),
		m.attachments.first().map(|f| f.name.as_str()),
		PREVIEW_CHARS,
	);
	Some(m)
}

/// The `limit` displayed messages of `path` immediately above `at` — the
/// newest of them last, in order — with the displayed message just above
/// *them* and whether anything displayed lies above **that**.
///
/// This is the fold both a page and the tail read by, and it is the rule
/// [`Window`]'s three seam fields exist for: a message's span
/// ([`span_at`]/`span_before`) is folded whole — a run is one message, never
/// split — and a blank step is no message and is walked over, never counted,
/// so a page's width is measured in what a device draws. `at` is a position
/// where a message begins ([`span_at`]), or the path's end; `limit` of 0 gives
/// an empty page with `before` the message above it (a centred page's
/// `limit == 1`). `floor` is what a since-window is — a page that only counts
/// messages at or after a mark, a span beginning below it going to `before`
/// instead.
fn page_above(
	tree: &ConversationTree,
	path: &[usize],
	drawn: &std::collections::HashSet<&str>,
	assistant: &str,
	floor: usize,
	at: usize,
	limit: usize,
) -> (Vec<ViewMessage>, Option<ViewMessage>, bool) {
	let fold = |span: std::ops::Range<usize>| fold_span(tree, path, span, drawn, assistant);
	let mut head: Vec<ViewMessage> = Vec::new();
	let mut before: Option<ViewMessage> = None;
	let mut has_before = false;
	let mut cursor = at;
	while cursor > 0 {
		let prev = span_before(tree, path, cursor).expect("above the start lies a span");
		cursor = prev.start;
		let Some(m) = fold(prev) else {
			continue;
		};
		if cursor >= floor && head.len() < limit {
			head.push(m);
		} else if before.is_none() {
			before = Some(m);
		} else {
			has_before = true;
			break;
		}
	}
	head.reverse();
	(head, before, has_before)
}

/// Fold the visible path into displayed messages. `upto` is the node a
/// running turn continues from — the turn's own words past it ride `pending`,
/// while a person's message that landed there is shown ([`path_under_turn`]).
pub fn project(tree: &ConversationTree, upto: Option<&str>) -> Vec<ViewMessage> {
	// One read of the knob for the whole transcript.
	let assistant = assistant_name();
	let path = path_under_turn(tree, upto);
	// The keys this view draws: what a reply's `node` can be tapped to. A target
	// that is not here reads `gone` ([`reply_view`]). The **whole** path's keys,
	// never a page's: [`project_window`] resolves against the same set.
	let drawn: std::collections::HashSet<&str> =
		path.iter().map(|&i| tree.nodes[i].key.as_str()).collect();

	let mut out = Vec::new();
	let mut at = 0;
	while at < path.len() {
		let span = span_at(tree, &path, at);
		if let Some(m) = fold_span(tree, &path, span.clone(), &drawn, &assistant) {
			out.push(m);
		}
		// A message is whole however many nodes it took: the next one begins
		// where this one ended.
		at = span.end;
	}
	out
}

/// One page of a long chat: the messages around a key the caller named, the
/// neighbour above it for context, and the two edges that say whether the log
/// continues.
///
/// **The three fields around `messages` are the seams, not decoration.** A
/// page's first message is not the log's first, so a client feeds `before`
/// into `lib/time.js::day_labels`, `lib/runs.js::time_marks` and its run-head
/// test — without it the page's first message earns a day label, a burst clock
/// and (in a room) a re-owed name it did not earn — and the sticky row
/// (`Log.svelte::on_scroll`) can stand down only while its own day row is on
/// screen, so a page that dropped the row would say the day twice. A window
/// carries its predecessor rather than relaxing those rules.
/// `has_before` and `has_after` say whether the path continues past what the
/// page — and `before` — hold, which is what a "load earlier/later" reads.
#[derive(Debug, Clone)]
pub struct Window {
	pub messages: Vec<ViewMessage>,
	/// The displayed message just above the window's first: context for the day
	/// label and the burst clock, never drawn. `None` when the window reaches
	/// the start of the path.
	pub before: Option<ViewMessage>,
	/// Whether the path holds a displayed message above `before`.
	pub has_before: bool,
	/// Whether the path holds a displayed message below the window's last.
	pub has_after: bool,
}

/// The page holding `anchor`, `limit` displayed messages wide, centred on it
/// and clamped at either end: about half the limit above it and the rest
/// below, so a page near the start or the end of the path is shorter than
/// `limit` rather than slid away from its anchor.
///
/// **Displayed messages, never raw nodes**: an assistant run is one message
/// (`fold_span`) and a page keeps whole messages, so a boundary that would
/// land inside a run never does. The fold is run over the page's own spans and
/// the messages above it that the walk looks up; only the path is walked whole,
/// cheaply, because a reply's `gone` is a question about the path
/// ([`ReplyView`]).
///
/// `None` when the anchor is not a message this view draws — a key off the
/// path the view folds, a key naming nothing, or a node the fold draws no
/// message for (a blank step). The caller answers for that
/// ([`ReplyView`]'s `gone`); a window is never silently the tail.
///
/// `upto` is the same cut [`project`] takes, so a windowed device and the tail
/// agree about a running turn: **a window carries no turn**, and `pending` is
/// not this function's business.
///
/// A `limit` of 0 is a caller error and **reads as 1**: a window always holds
/// the anchor's own message, never an empty page a device would draw as
/// "nothing here".
pub fn project_window(
	tree: &ConversationTree,
	upto: Option<&str>,
	anchor: &str,
	limit: usize,
) -> Option<Window> {
	let limit = limit.max(1);
	let half = limit / 2;
	let assistant = assistant_name();
	let path = path_under_turn(tree, upto);
	// **The whole path's keys**, never a page's: a reply whose target sits in
	// another page still resolves — the address is on the path the view folds
	// (`view::ReplyView`).
	let drawn: std::collections::HashSet<&str> =
		path.iter().map(|&i| tree.nodes[i].key.as_str()).collect();
	let at = path.iter().position(|&i| tree.nodes[i].key == anchor)?;
	let held = span_at(tree, &path, at);
	let fold =
		|span: std::ops::Range<usize>| fold_span(tree, &path, span, &drawn, &assistant);
	// The anchor must name a message this view draws, or there is no page to
	// open around it.
	fold(held.clone())?;

	// Up from the anchor's message: the first `half` displayed messages are the
	// page's head, the next one above is `before`, and one above *that* is what
	// `has_before` says ([`page_above`]).
	let (mut messages, before, has_before) =
		page_above(tree, &path, &drawn, &assistant, 0, held.start, half);

	// The page itself: the head, the anchor's message, and then as many of the
	// path's remaining messages as the limit holds.
	let mut end = held.start;
	while end < path.len() && messages.len() < limit {
		let span = span_at(tree, &path, end);
		end = span.end;
		if let Some(m) = fold(span) {
			messages.push(m);
		}
	}
	// Anything displayed below the page's last message.
	let mut has_after = false;
	let mut below = end;
	while below < path.len() {
		let span = span_at(tree, &path, below);
		below = span.end;
		if fold(span).is_some() {
			has_after = true;
			break;
		}
	}

	Some(Window {
		messages,
		before,
		has_before,
		has_after,
	})
}

/// **The newest page**: the last `limit` displayed messages of the read, their
/// predecessor carried and `has_after` false — a tail is where the turn lives.
///
/// This is the read a device parked at the bottom wants on every ping
/// (`PING_EVERY`, `crate::turns`): the whole path re-folded and re-shipped is
/// ~149 KiB of JSON per device per ping on the owner's biggest chat, while a
/// screen shows a screenful. **The same rules as [`project_window`]** — a page
/// is measured in displayed messages and never splits an assistant run
/// ([`span_at`]/[`fold_span`]) — and the same `upto` cut, so the tail page and
/// the whole view agree about a running turn.
///
/// It is **not a centred window clamped at the end**: a `limit` of `n` here is
/// the newest `n`, never `n/2`. A `limit` past the path is the whole read —
/// every message, `before: None`, `has_before: false` — which is byte for byte
/// what [`transcript`] folds. `limit` of 0 reads as 1
/// ([`project_window`]'s own zero rule): a tail page always holds the newest
/// message, never an empty page a device would draw as "nothing here".
pub fn project_tail_window(
	tree: &ConversationTree,
	upto: Option<&str>,
	limit: usize,
) -> Window {
	let limit = limit.max(1);
	let assistant = assistant_name();
	let path = path_under_turn(tree, upto);
	// **The whole path's keys**, never a page's: a reply whose target sits in
	// another page still resolves — the address is on the path the view folds
	// (`view::ReplyView`).
	let drawn: std::collections::HashSet<&str> =
		path.iter().map(|&i| tree.nodes[i].key.as_str()).collect();
	let (messages, before, has_before) =
		page_above(tree, &path, &drawn, &assistant, 0, path.len(), limit);
	Window {
		messages,
		before,
		has_before,
		// The tail: nothing displayed lies below it, which is what makes it the
		// page `pending` may ride ([`transcript_tail_window`]).
		has_after: false,
	}
}

/// **The newest `limit` displayed messages strictly after a read mark** — the
/// read a notification bubble makes, so it shows only what is new past this
/// device's own watermark and never a line already read
/// (`docs/tavla.md` §5/§6, `notify::tails`).
///
/// The same rules as [`project_tail_window`]/[`page_above`]: measured in
/// displayed messages and never raw nodes, so an assistant run comes whole
/// ([`span_at`]/[`fold_span`]); `drawn` is the whole path's keys and `upto` the
/// same cut [`project`] takes (`path_under_turn`). It is a tail —
/// `has_after: false` — and `before` is the displayed message just above the
/// window, `has_before` accordingly.
///
/// **A `since` that is not on the path counts every displayed message**, the
/// safe direction [`unread`] already takes ("off it, everything counts"): a
/// dropped or forked-away mark leaves no place to measure from, and showing
/// more is never the lie.
///
/// `limit` of 0 reads as 1 ([`project_window`]'s own zero rule), and a mark at
/// or below the newest displayed message answers an **empty `messages`** — the
/// honest "nothing new", which the caller draws as a bubble of its one
/// sentence.
pub fn project_since_window(
	tree: &ConversationTree,
	upto: Option<&str>,
	since: &str,
	limit: usize,
) -> Window {
	let limit = limit.max(1);
	let assistant = assistant_name();
	let path = path_under_turn(tree, upto);
	// **The whole path's keys**, never a window's: a reply whose target sits in
	// another message still resolves (`view::ReplyView`).
	let drawn: std::collections::HashSet<&str> =
		path.iter().map(|&i| tree.nodes[i].key.as_str()).collect();
	// The first node after the mark — or the path's own start when the mark is
	// not on it (a drop, a fork): off the path, everything counts.
	let at = path
		.iter()
		.position(|&i| tree.nodes[i].key == since)
		.map_or(0, |pos| pos + 1);
	// The page the mark's own rule is: [`page_above`] with the mark as its
	// `floor`.
	let (messages, before, has_before) =
		page_above(tree, &path, &drawn, &assistant, at, path.len(), limit);
	Window {
		messages,
		before,
		has_before,
		// A since-window reaches the path's newest message whenever the mark is
		// on it: nothing displayed lies below it.
		has_after: false,
	}
}

/// The cut a read takes from the turn registry: `None` when no turn runs;
/// when one does, the key of the node it continues from (the cut) and what it
/// has said so far. Cutting at the anchor is the dedupe: whatever the turn
/// already saved sits below it, so a node lives in `messages` or in `pending`,
/// never both.
fn turn_cut(running: Option<(Option<&str>, Pending)>) -> (Option<&str>, Option<Pending>) {
	match running {
		Some((upto, pending)) => (upto, Some(pending)),
		None => (None, None),
	}
}

pub fn transcript(
	tree: &ConversationTree,
	running: Option<(Option<&str>, Pending)>,
) -> Transcript {
	let (upto, pending) = turn_cut(running);
	Transcript {
		id: tree.id.clone(),
		seq: tree.metrics.seq,
		title: title(tree),
		effort: tree.metrics.effort.clone(),
		effort_used: tree.metrics.effort_used.clone(),
		head: tree.head_idx().map(|i| tree.nodes[i].key.clone()),
		messages: project(tree, upto),
		// The whole view **is** the whole read: nothing above it, nothing
		// below it — an honest pair of edges, not a page pretending to be one.
		before: None,
		has_before: false,
		has_after: false,
		pending,
	}
}

/// The transcript view **of a page**: [`project_window`]'s page around
/// `anchor`, with the same header, turn cut and `seq` as [`transcript`].
///
/// **`pending` rides only a page that holds the tail** (`has_after == false`).
/// While a turn runs it pings `conversations/<id>` at ~4/s, and every ping is a
/// refetch: a reader parked in old history must not be dragged to the bottom
/// because a turn they cannot see said another word. A page whose last message
/// is the path's own last reads the turn exactly as the whole view does —
/// `upto` is the same anchor cut [`project_window`] takes, so the page and the
/// tail agree about it.
///
/// `seq` stays the conversation's own fact count: a page does not redefine it.
///
/// `None` when `anchor` names no message this view draws (a key off the path
/// the view folds, a key naming nothing, a blank step) — the door answers with
/// a sentence naming the key, never silently the tail (`crate::socket::dispatch`).
/// `limit` is [`project_window`]'s own: 0 reads as a page of one.
pub fn transcript_window(
	tree: &ConversationTree,
	running: Option<(Option<&str>, Pending)>,
	anchor: &str,
	limit: usize,
) -> Option<Transcript> {
	let (upto, pending) = turn_cut(running);
	let window = project_window(tree, upto, anchor, limit)?;
	Some(page_transcript(tree, pending, window))
}

/// **The transcript view of the tail**: [`project_tail_window`]'s newest page,
/// with the same header, turn cut and `seq` as [`transcript`] — the read
/// `{"limit": <n>}` answers with no `around` (`crate::socket::dispatch`).
///
/// `pending` rides it: a tail page holds the path's own last message, which is
/// exactly where the turn is, so it reads as the whole view does. A `limit`
/// past the path is the whole view byte for byte — same messages, no `before`,
/// both edges false — which is the whole view's own answer.
/// `limit` of 0 reads as 1 ([`project_tail_window`]).
pub fn transcript_tail_window(
	tree: &ConversationTree,
	running: Option<(Option<&str>, Pending)>,
	limit: usize,
) -> Transcript {
	let (upto, pending) = turn_cut(running);
	page_transcript(tree, pending, project_tail_window(tree, upto, limit))
}

/// **The transcript view of what is new**: [`project_since_window`]'s newest
/// messages after `since`, with the same header, turn cut and `seq` as
/// [`transcript`] — the read `{"since": "<node key>", "limit": <n>}` answers
/// (`crate::socket::dispatch`).
///
/// A since read is a tail whenever its mark is on the path, so `pending` rides
/// it exactly as it rides [`transcript_tail_window`]. A mark at or below the
/// newest displayed message answers an empty `messages`: the room's own
/// "nothing new".
pub fn transcript_since_window(
	tree: &ConversationTree,
	running: Option<(Option<&str>, Pending)>,
	since: &str,
	limit: usize,
) -> Transcript {
	let (upto, pending) = turn_cut(running);
	page_transcript(
		tree,
		pending,
		project_since_window(tree, upto, since, limit),
	)
}

/// The transcript view of a folded page — [`transcript`]'s header and `seq`,
/// and the turn rule both page reads share: `pending` rides **only** a page
/// that holds the tail (`has_after == false`), because the turn's ~4/s pings
/// must not drag a reader parked in old history to the bottom.
fn page_transcript(
	tree: &ConversationTree,
	pending: Option<Pending>,
	window: Window,
) -> Transcript {
	let pending = if window.has_after { None } else { pending };
	Transcript {
		id: tree.id.clone(),
		seq: tree.metrics.seq,
		title: title(tree),
		effort: tree.metrics.effort.clone(),
		effort_used: tree.metrics.effort_used.clone(),
		head: tree.head_idx().map(|i| tree.nodes[i].key.clone()),
		messages: window.messages,
		before: window.before,
		has_before: window.has_before,
		has_after: window.has_after,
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

/// **Who a room's write is for**: the members who are not already caught up
/// with it.
///
/// A member whose own watermark covers the newest word is dropped — their
/// device would fetch and say nothing, so a wake is a buzz for nothing
/// ([`unread`], the same rule the sidebar's dot reads). Everybody else is
/// due, the box's own answer included: an answer nobody has read is exactly
/// what a wake is for.
///
/// What the wake is for, and no further: the emitters name **every** member on
/// the wire and carry these as the smaller audience the pusher rings
/// (`crate::socket::ping_room`, `conversation::manager::save_conversation`,
/// `common::push::news`; [`caught_up`] is their complement).
pub fn due(owned: &Owned) -> Vec<String> {
	owned
		.room
		.members
		.iter()
		.filter(|member| unread(&owned.tree, owned.seen_of(member), member))
		.cloned()
		.collect()
}

/// The mirror of [`due`]: the room's members a live ping still names but a
/// wake must skip — the ones whose own mark already covers the newest word.
///
/// A save can change a room without a new authored node (a rename, a
/// membership change), and the writer's own message is news for their device
/// whether or not the wake follows, so **every** member is on the wire
/// (`crate::socket::ping_room`). Only the wake is theirs to skip, and these
/// are the names that say so: the room minus [`due`], carried on the ping
/// (`common::push::news`).
///
/// [`due`] is the spelling the rule is written in — a member who is due is
/// rung — so this is derived from it rather than repeating [`unread`], and the
/// two can never drift.
pub fn caught_up(owned: &Owned) -> Vec<String> {
	let behind = due(owned);
	owned
		.room
		.members
		.iter()
		.filter(|member| !behind.contains(*member))
		.cloned()
		.collect()
}

/// The newest message on the head path, as a row shows it: the last node the
/// room reads that is a *message* — a person's line or an answer (tool
/// results are parts of the answer above them, and a system node is nobody's
/// words).
///
/// A message with no words previews its first file's name, the way the title
/// does; one that only thought previews nothing. Both are honest: a sidebar
/// row is a person's words, never a log line.
///
/// The row carries the **node** it found ([`Last::node`]): a read is a node and
/// not a time (`crate::conversation::spine::mark_seen`), so a bubble that drew
/// this line says exactly this key back at `/seen`.
fn last_message(tree: &ConversationTree, assistant: &str) -> Option<Last> {
	let head = tree.head_idx()?;
	let node = tree
		.path_to(head)
		.into_iter()
		.rev()
		.map(|i| &tree.nodes[i])
		.find(|node| matches!(node.message.role, Role::User | Role::Assistant))?;
	let said = preview_of(&node.message, PREVIEW_CHARS);
	Some(Last {
		author: node.author.clone(),
		name: named(assistant, node.message.role, &node.author),
		preview: said,
		at: node.timestamp,
		node: node.key.clone(),
	})
}

/// **Who wrote the newest word** — the name a row will wear after it refetches
/// (`notify::chat_item` reads `last.name`), and so the one a ping carries as
/// its write's author, for the pusher to leave that person's own devices out
/// of (`common::push::news`). Same currency as [`speaker_name`]: a person's
/// username, or the box's own name.
pub fn last_speaker(tree: &ConversationTree) -> Option<String> {
	last_message(tree, &assistant_name()).map(|last| last.name)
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
	// The dot's own watermark, read once: `unread` and the row's `seen` are the
	// same mark, so a device can never be told a room is unread and then asked
	// for the lines after some other place.
	let seen = held.and_then(|owned| owned.seen_of(member));
	// The pair rule's own read, once: `row_title` names a pair's row by the
	// other person, and `pair` says the same fact to a sentence that must not
	// name the room at all (`notify::chat_notice`).
	let beside = others(&room, member);
	Summary {
		id: tree.id.clone(),
		title: row_title(tree, &room, member),
		named: tree.metrics.title.as_deref().is_some_and(|t| !t.is_empty()),
		pair: beside.len() == 1,
		updated: tree.metrics.last_seen,
		created: tree.metrics.first_seen,
		effort: tree.metrics.effort.clone(),
		running,
		members: room.members.into_iter().collect(),
		assistant: room.assistant,
		unread: unread(tree, seen, member),
		seen: seen.map(str::to_owned),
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
/// **The house's one matching rule** — `common::search`, mirrored in the
/// browser by `web/common/utils/match.js`: `q` is lowercased and cut on
/// every char that is not a letter or a digit, and a field holds it when
/// **every** word of `q` starts a word of the field, case-folded. So `lake`
/// finds "the lakes", `ake` finds nothing, `stale wrong` needs both words,
/// nothing but punctuation is nothing to look for, and `café` does not find
/// `cafe` (accents are not folded — folding them would merge two rooms into
/// one answer). Never a substring, and never a pattern the caller typed.
///
/// A chat whose **name** holds the words ranks above one that only says
/// them, stable over the drawer's own newest-first order. A chat is one
/// text — its name and the words it says together — so two words need not
/// share a field. Thinking is not searched and neither are tool results:
/// copy and search see the words the model *said* (`docs/tavla_sync.md`,
/// Thinking). Indexed retrieval — lanli's embedding space,
/// `docs/anchor.md`'s "tavla retrieval" — is the seam this leaves open.
///
/// Every path in here is the caller's own directory: a member searching
/// reaches `conversations/<member>/` and nothing beside it.
pub fn search(user: &str, q: &str) -> Vec<Hit> {
	let words = common::search::words(q);
	if words.is_empty() {
		return Vec::new();
	}
	let mut rows: Vec<(bool, Hit)> = list_conversations(user)
		.iter()
		.filter_map(|tree| hit(user, tree, &words))
		.collect();
	// A title hit first, then the drawer's own order within each half.
	rows.sort_by_key(|(in_title, _)| !*in_title);
	rows
		.into_iter()
		.take(SEARCH_LIMIT)
		.map(|(_, row)| row)
		.collect()
}

/// One conversation's row, and whether its *name* held the words (the half
/// [`search`] ranks by) — `None` when `words` is nowhere in it. **A chat is
/// one text** — its name and the words on its visible path together — so
/// every word lands somewhere in the chat, not necessarily in the same
/// message; the row's excerpt points at the first message that says one of
/// the words. A name a person gave the room is a match on its own: the
/// sidebar names things so they can be found again.
///
/// **The name is the row's own** ([`row_title`]): a pair's row reads the
/// other person, and a search for that person finds it as a name hit — the
/// stored title one side's box minted names nobody (`title`).
fn hit(user: &str, tree: &ConversationTree, words: &[String]) -> Option<(bool, Hit)> {
	let room = tree.metrics.room(user);
	let title = row_title(tree, &room, user);
	let in_title = common::search::holds(&title, words);
	// The words the person and the model said on the visible path, each
	// message whole so the row's excerpt can point at one.
	let spoken: Vec<&ConversationNode> = visible_path(tree, None)
		.into_iter()
		.map(|i| &tree.nodes[i])
		.filter(|node| {
			matches!(node.message.role, Role::User | Role::Assistant)
				&& node.message.content.is_some()
		})
		.collect();
	// One word against one field is `holds`' own unit; a word lands if the
	// name or some message starts it.
	let said =
		|field: &str, word: &String| common::search::holds(field, std::slice::from_ref(word));
	let message_says = |node: &ConversationNode, word: &String| {
		said(node.message.content.as_deref().unwrap_or_default(), word)
	};
	if !words.iter().all(|word| {
		said(&title, word) || spoken.iter().copied().any(|n| message_says(n, word))
	}) {
		return None;
	}
	// The message the excerpt points at: the first that says a word of the
	// query. A chat whose words are only in its name keeps no excerpt — the
	// name is the where then.
	let matched = spoken
		.iter()
		.copied()
		.find(|node| words.iter().any(|word| message_says(node, word)));
	Some((in_title, Hit {
		id: tree.id.clone(),
		title,
		snippet: matched
			.and_then(|node| node.message.content.as_deref())
			.map(|content| excerpt(content, words))
			.unwrap_or_default(),
		// When that message was said; a title-only match is dated by the
		// conversation's own last word.
		at: matched.map_or(tree.metrics.last_seen, |node| node.timestamp),
	}))
}

/// A search excerpt: one line, [`SNIPPET_BEFORE`] characters of run-up and
/// [`SNIPPET_AFTER`] after the first matched word, `…` where it was cut.
fn excerpt(content: &str, words: &[String]) -> String {
	let flat = content.replace('\n', " ");
	let Some((start, end)) = first_match(&flat, words) else {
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

/// The span, in `text`'s own bytes, of the first word that starts with one
/// of `words` — the match [`common::search::holds`] made, in the text a row
/// will show. `None` when no word of the text starts with any of them.
fn first_match(text: &str, words: &[String]) -> Option<(usize, usize)> {
	let folded = fold(text);
	let (from, to) = matched_word(&folded, words)?;
	span_of_fold(text, from, to)
}

/// The first word of an already-folded field that starts with one of
/// `words`, as a span of the fold's own bytes.
fn matched_word(folded: &str, words: &[String]) -> Option<(usize, usize)> {
	let mut open: Option<usize> = None;
	// A separator past the end, so the field's last word closes like any
	// other.
	for (i, c) in folded
		.char_indices()
		.chain(std::iter::once((folded.len(), ' ')))
	{
		if c.is_alphanumeric() {
			open.get_or_insert(i);
			continue;
		}
		let Some(from) = open.take() else { continue };
		if let Some(w) = words
			.iter()
			.find(|w| folded[from..i].starts_with(w.as_str()))
		{
			return Some((from, from + w.len()));
		}
	}
	None
}

/// Where the fold's byte span `[from, to)` sits in `text`'s own bytes.
fn span_of_fold(text: &str, from: usize, to: usize) -> Option<(usize, usize)> {
	// Walk the original and its fold together — one step per char — so the
	// folded span lands back on the text the row will show.
	let mut folded = 0usize;
	let mut start = None;
	let mut end = text.len();
	for (i, c) in text.char_indices() {
		if folded >= to {
			end = i;
			break;
		}
		if start.is_none() && folded >= from {
			start = Some(i);
		}
		folded += c.to_lowercase().map(char::len_utf8).sum::<usize>();
	}
	Some((start?, end))
}

/// A string as search compares it: per-char lowercase, so every byte of the
/// fold belongs to exactly one char of the original and a match can be cut
/// back out of the text a person reads.
fn fold(s: &str) -> String { s.chars().flat_map(char::to_lowercase).collect() }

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
		let r1 = t.add_node(Some(a1), Message::tool("jarob", "[1]".into()));
		let a2 = t.add_node(Some(r1), Message::assistant(Some("Found it".into())));
		let u2 = t.add_node(Some(a2), Message::user("thanks"));
		t.add_node(Some(u2), Message::assistant(Some("Bye".into())));
		t
	}

	/// **A reply bar resolves what it answers, and never carries it whole.**
	/// `reply_to` is a node key the view resolves (`Message::reply_to`): the bar
	/// gets the target's speaker and one line of its words — a *preview*, so a
	/// long target is cut to the row's own [`PREVIEW_CHARS`] and the full
	/// message stays where it is.
	#[test]
	fn a_reply_bar_resolves_its_target_as_a_preview() {
		let mut t = ConversationTree::new("reply_view".into(), ClientMetrics::default());
		let u1 = t.add_node(None, Message::user("which lake photo?"));
		let long = format!(
			"{}\nthe rest of it",
			"the lake one is from 2019 ".repeat(12)
		);
		let a1 = t.add_node(Some(u1), Message::assistant(Some(long.clone())));
		let answered = t.nodes[a1].key.clone();
		let u2 = t.add_node(Some(a1), Message {
			reply_to: Some(answered.clone()),
			..Message::user("yes, the boat one")
		});
		t.nodes[u2].author = "sara".into();
		t.nodes[a1].author = "box".into();

		let msgs = project(&t, None);
		let bar = msgs[2].reply.as_ref().expect("the reply resolves");
		assert_eq!(
			bar.node, answered,
			"the tap's address is the key it was given"
		);
		assert!(!bar.gone);
		assert_eq!(bar.author.as_deref(), Some(assistant_name().as_str()));
		let preview = bar.preview.as_deref().unwrap();
		assert!(
			preview.starts_with("the lake one is from 2019"),
			"one line of the target's own words: {preview:?}"
		);
		assert!(preview.ends_with("..."), "cut, and said so: {preview:?}");
		assert!(
			preview.chars().count() <= PREVIEW_CHARS + 3,
			"the row's own cap: {preview:?}"
		);
		assert!(!preview.contains('\n'), "one line: {preview:?}");
		assert!(
			!preview.contains("the rest of it"),
			"a preview is not a stand-in: {preview:?}"
		);

		// A message with no words previews its first file, the way a drawer
		// row does.
		let filed = t.add_node(
			Some(u2),
			Message::user("").with_attachments(vec![file("boat.png")]),
		);
		t.nodes[filed].author = "sara".into();
		let u3 = t.add_node(Some(filed), Message {
			reply_to: Some(t.nodes[filed].key.clone()),
			..Message::user("that one")
		});
		t.nodes[u3].author = "sara".into();
		let msgs = project(&t, None);
		assert_eq!(
			msgs[4].reply.as_ref().unwrap().preview.as_deref(),
			Some("boat.png")
		);
		assert_eq!(
			msgs[4].reply.as_ref().unwrap().author.as_deref(),
			Some("sara"),
			"a person's name is the one the transcript uses"
		);
	}

	/// **A target the view does not draw reads `gone`** — with every field still
	/// there, so a device reads one shape. A delete keeps the node in the tree
	/// and moves the read past it (`ConversationTree::drop_message`), so the
	/// question is the folded path, never the tree at large.
	#[test]
	fn a_reply_to_a_message_the_view_does_not_draw_reads_gone() {
		let mut t = ConversationTree::new("reply_gone".into(), ClientMetrics::default());
		let u1 = t.add_node(None, Message::user("which lake photo?"));
		let a1 = t.add_node(
			Some(u1),
			Message::assistant(Some("the lake one is from 2019".into())),
		);
		let answered = t.nodes[a1].key.clone();
		let u2 = t.add_node(Some(a1), Message {
			reply_to: Some(answered.clone()),
			..Message::user("yes, the boat one")
		});
		t.nodes[u2].author = "sara".into();

		// Delete the answer the reply points at: its tail (the reply) stays on
		// the read, the answer is left on the branch the delete made.
		assert!(t.drop_message(&answered));
		let msgs = project(&t, None);
		assert_eq!(msgs.len(), 2, "the ask, then the reply: {:?}", msgs);
		let bar = msgs[1].reply.as_ref().expect("the key is still kept");
		assert_eq!(bar.node, answered, "the address is the key it was given");
		assert!(bar.gone, "a tap that cannot land says so");
		assert_eq!(bar.author, None);
		assert_eq!(bar.preview, None);

		// A key that names nothing at all has the same shape.
		let mut t2 = ConversationTree::new("reply_missing".into(), ClientMetrics::default());
		let n = t2.add_node(None, Message {
			reply_to: Some("nope".into()),
			..Message::user("who?")
		});
		t2.nodes[n].author = "sara".into();
		let bar = project(&t2, None)[0].reply.clone().expect("a bar");
		assert!(bar.gone);
		assert_eq!(bar.node, "nope");
		assert_eq!(bar.author, None);
		assert_eq!(bar.preview, None);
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

	/// **The words cross the wire once, in the part.** The message carries them
	/// a second time as `content`'s concatenation (copy and the echo path read
	/// it), and never a third: a text part used to spell the same string again in
	/// `full` and a `segs` nobody read — a whole extra copy of her words. This
	/// pins the shape (equality on the part's JSON) *and* the cost (the count in
	/// the serialized message). Before the cut the words stood three times —
	/// ≈74 KiB of the owner's biggest chat's ≈149 KiB of JSON, per device per
	/// ping.
	#[test]
	fn a_text_part_spells_the_words_once() {
		let t = tree();
		let a = &project(&t, None)[1];
		assert_eq!(
			serde_json::to_value(&a.parts[0]).unwrap(),
			serde_json::json!({"kind": "text", "text": "Let me look. "}),
			"a settled text part is exactly its words: {:?}",
			a.parts[0]
		);
		let wire = serde_json::to_string(a).unwrap();
		assert_eq!(
			wire.matches("Found it").count(),
			3,
			"the part, `content`, and the box's own one-line `preview`: {wire}"
		);
		// **The words ride three times, and each copy is a reader's**: the part
		// (what the web draws), `content` (what copy takes and the prompt
		// echoes), and `preview` — the box's own one line, markers stripped and
		// bounded, because a phone's shade renders no markdown
		// ([`ViewMessage::preview`]). No fourth copy.
		// The cost this message's own JSON pays for the two dead fields, for the
		// record: `,\"full\":\"…\",\"segs\":[]` is 20 bytes of key and
		// punctuation around every text part's words — this message was 362 bytes
		// before the cut and is 301 now, the box's one-line preview aside.
	}

	/// **The cut is `Text`'s two dead fields, nothing else** (`Part::Text`): a
	/// reasoning part and a tool part serialize exactly as they did before the
	/// cut, so the client's ledger and its chips read the same JSON.
	#[test]
	fn a_reasoning_part_and_a_tool_part_are_unchanged() {
		let mut t = ConversationTree::new("view_cut".into(), ClientMetrics::default());
		let u = t.add_node(None, Message::user("draw me a cat"));
		let a1 = t.add_node(
			Some(u),
			Message::assistant_tool_calls(Some("On it. ".into()), vec![call(
				"bafoj",
				"gen_image",
			)])
			.with_reasoning(Some("a cat, then another".into())),
		);
		t.add_node(Some(a1), Message::tool("bafoj", "[1]".into()));

		let a = &project(&t, None)[1];
		assert_eq!(
			serde_json::to_value(&a.parts[0]).unwrap(),
			serde_json::json!({"kind": "reasoning", "text": "a cat, then another"})
		);
		assert_eq!(
			serde_json::to_value(&a.parts[1]).unwrap(),
			serde_json::json!({"kind": "text", "text": "On it. "})
		);
		assert_eq!(
			serde_json::to_value(&a.parts[2]).unwrap(),
			serde_json::json!({"kind": "tools", "tools": [{
				"id": "bafoj", "name": "gen_image", "arguments": "{}",
				"result": "[1]", "done": true
			}]})
		);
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
		assert_eq!(
			a.content, "Here it is.\n",
			"her words, and none of the blank"
		);
	}

	/// A pending as a turn would hand out, for view tests: message-shaped,
	/// which is all `pending` is.
	fn pending(node: &str, text: &str) -> Pending {
		ViewMessage {
			role: ViewRole::Assistant,
			author: "box".into(),
			name: assistant_name(),
			content: text.to_string(),
			preview: preview_now(text),
			node: node.to_string(),
			at: 0,
			parts: vec![Part::Text {
				text: text.to_string(),
			}],
			attachments: Vec::new(),
			reply: None,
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

	/// **Who a room's write is for** ([`due`]): the members who are not already
	/// caught up with it. A member whose watermark covers the newest word is
	/// dropped — their device would fetch and say nothing — and one who has
	/// marked nothing is due, which is [`unread`]'s own reading of them.
	#[test]
	fn a_caught_up_member_is_not_due() {
		let t = spoken(tree());
		let head = t.nodes.last().unwrap().key.clone();

		let held = owned(&t, &["anna", "bo"], &[("anna", &head)]);
		assert_eq!(
			due(&held),
			vec!["bo".to_string()],
			"only the member who has not read it is due"
		);

		// The same member caught up too: nothing left to tell.
		let held = owned(&t, &["anna", "bo"], &[("anna", &head), ("bo", &head)]);
		assert!(due(&held).is_empty(), "a room nobody has missed is quiet");

		// A member's own words never make them due; the room is what is left
		// (`docs/tavla.md` §5).
		let held = owned(&t, &["anna", "bo"], &[("bo", &head)]);
		assert_eq!(due(&held), vec!["anna".to_string()]);
	}

	/// **A preview says what a person reads**, not the markdown that drew it:
	/// a picture says its own alt words, an alt-less one says `a picture`, a
	/// link says its text, every other marker is gone and its words kept, and
	/// words that were only words are left alone (the owner's reports,
	/// 2026-10-04: a reply bar quoting an image embed showed
	/// `![young woman …](/kurji/ragil_hurur_sojif_ju…`; and the notification and
	/// the chat list row showed `**`).
	#[test]
	fn a_preview_reads_a_picture_as_its_own_words() {
		let of = |content: &str| preview_of(&Message::user(content), PREVIEW_CHARS);
		assert_eq!(
			of("![a young woman leaning back in a chair](/kurji/ragil_hurur_sojif_ju)"),
			"a young woman leaning back in a chair"
		);
		assert_eq!(of("![](/kurji/ragil)"), "a picture");
		assert_eq!(of("see [the docs](/docs) now"), "see the docs now");
		assert_eq!(of("plain words"), "plain words");
		assert_eq!(
			of("look at this ![a bare tree](/kurji/abc)"),
			"look at this a bare tree"
		);
		// Every other marker is gone, its words kept.
		assert_eq!(of("**bold** and *em*"), "bold and em");
		assert_eq!(of("__bold__ and _em_"), "bold and em");
		assert_eq!(of("a `code` word"), "a code word");
		assert_eq!(of("# a heading"), "a heading");
		assert_eq!(of("## deeper"), "deeper");
		assert_eq!(of("- a bullet"), "a bullet");
		assert_eq!(of("1. a number"), "a number");
		assert_eq!(of("> a quote"), "a quote");
		assert_eq!(of("**bold** in [a link](/x)"), "bold in a link");
		// Whitespace collapses — the whole of a message reads as one line.
		assert_eq!(of("one   two\n\nthree"), "one two three");
		// Nothing invented: a marker with no word boundary behind it is prose.
		assert_eq!(of("#talebox shipped"), "#talebox shipped");
		assert_eq!(of("snake_case stays"), "snake_case stays");
		assert_eq!(of("2 * 3 * 4"), "2 * 3 * 4");
		assert_eq!(of("a -5 deficit"), "a -5 deficit");
		// A message that said nothing still names its file.
		let file_only = Message::user("").with_attachments(vec![file("cat.png")]);
		assert_eq!(preview_of(&file_only, PREVIEW_CHARS), "cat.png");
	}

	/// **A message reaches the transcript view as words, not the markdown that
	/// drew it.** `ViewMessage::preview` is the one line a phone's bubble can
	/// show — Android takes a plain `CharSequence` and renders no markdown — so
	/// the box strips it at the source: `**bold**`, `` `code` `` and `# heading`
	/// arrive as their words, bounded to [`PREVIEW_CHARS`] the way a row's own
	/// line is, while `content` keeps the markdown the web draws.
	#[test]
	fn a_view_message_previews_as_words_not_the_markdown_that_drew_it() {
		let mut t = ConversationTree::new("view_preview".into(), ClientMetrics::default());
		t.add_node(None, Message::user("# heading\n**bold** and `code`"));
		let t = spoken(t);
		let v = &project(&t, None)[0];
		assert_eq!(v.preview, "heading bold and code");
		assert_eq!(
			v.content, "# heading\n**bold** and `code`",
			"content is still the markdown the web renders"
		);

		// Bounded like a row's own line: a bubble gets one line, not a paragraph.
		let long = "word ".repeat(PREVIEW_CHARS);
		let mut t =
			ConversationTree::new("view_preview_long".into(), ClientMetrics::default());
		t.add_node(None, Message::user(&long));
		let t = spoken(t);
		let v = &project(&t, None)[0];
		assert!(
			v.preview.chars().count() <= PREVIEW_CHARS + 3,
			"a preview is cut to the bound, with its ellipsis: {} chars",
			v.preview.chars().count()
		);

		// A message that said nothing but carried a file says its name — the
		// same rule the row's own last line takes.
		let mut t =
			ConversationTree::new("view_preview_file".into(), ClientMetrics::default());
		t.add_node(
			None,
			Message::user("").with_attachments(vec![file("cat.png")]),
		);
		let t = spoken(t);
		let v = &project(&t, None)[0];
		assert_eq!(v.preview, "cat.png");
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
		assert_eq!(last.node, t.nodes[5].key, "the key the line was said at");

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

	/// **A pair is named by the other person, whatever the box titled it** (the
	/// owner's ruling, 2026-09-28; the web's own rule,
	/// `web/apps/tavla/lib/rooms.js::row_title`). A pair cannot be renamed
	/// (`lib/rooms.js::pair`), so its stored `TitleSet` is read by nothing — and
	/// the bug: the name the *other* side's box minted for the room (`naming`)
	/// reached the phone as the bubble's name, so Rubend saw his own name over
	/// the chat Milo knows as himself.
	#[test]
	fn a_pair_is_named_by_the_other_person_even_when_a_title_was_stored() {
		let mut t = tree();
		// The name Milo's box minted for the room: his own, as Rubend reads it.
		t.metrics.title = Some("rubend".into());
		let held = owned(&t, &["milo", "rubend"], &[]);
		let row = summary(&t, false, "rubend", Some(&held));
		assert_eq!(row.title, "milo", "the stored title is read by nothing");
		assert!(
			row.named,
			"the stored title is still there, and still a name"
		);
		assert!(
			row.pair,
			"and the row says the same fact a sentence reads to refuse the room clause"
		);
		// **The row on the wire says it too** (`notify::Item::pair`): the app
		// reads the pair rule off this field and never re-derives it.
		let printed = serde_json::to_value(&row).unwrap();
		assert_eq!(printed["pair"], serde_json::json!(true));
	}

	/// **A pair's viewer never sees their own name** — the bug's own cell. The
	/// same room read by each side: Milo's row says Rubend, Rubend's says Milo,
	/// and neither ever says the reader's own.
	#[test]
	fn a_pair_viewer_never_sees_their_own_name() {
		let mut t = tree();
		t.metrics.title = Some("milo".into()); // the name Rubend's box minted
		let both = owned(&t, &["milo", "rubend"], &[]);
		for (me, other) in [("rubend", "milo"), ("milo", "rubend")] {
			let title = summary(&t, false, me, Some(&both)).title;
			assert_eq!(title, other, "{me} reads the chat as {other}");
			assert_ne!(title, me, "{me} is never their own chat's name");
		}
	}

	/// **A group keeps its stored name** (`Summary::named`, a `TitleSet`): the
	/// pair rule is a pair's alone, and three people in a room read the name
	/// somebody gave it, whoever is looking.
	#[test]
	fn a_group_keeps_its_stored_name() {
		let mut t = tree();
		t.metrics.title = Some("The Trio".into());
		let held = owned(&t, &["anna", "bo", "milo"], &[]);
		for me in ["anna", "bo", "milo"] {
			assert_eq!(summary(&t, false, me, Some(&held)).title, "The Trio");
			assert!(
				!summary(&t, false, me, Some(&held)).pair,
				"three is no pair"
			);
		}
	}

	/// **A group nobody named keeps [`title`]'s own line** — the box's row is the
	/// first thing said, and this is not a rewrite of a group's row into the
	/// web's people ([`row_title`] is the pair's rule and no more).
	#[test]
	fn a_group_nobody_named_keeps_its_first_line() {
		let t = tree();
		let held = owned(&t, &["anna", "bo", "milo"], &[]);
		for me in ["anna", "bo", "milo"] {
			assert_eq!(
				summary(&t, false, me, Some(&held)).title,
				"find the lake photo please"
			);
		}
	}

	/// **The box's own thread keeps its name** — one person in the room and no
	/// other, so [`title`] answers: the name [`crate::naming`] minted for her,
	/// else the first thing said.
	#[test]
	fn the_boxs_own_thread_keeps_its_name() {
		let mut t = tree();
		t.metrics.title = Some("The lake".into());
		let held = owned(&t, &["anna"], &[]);
		assert_eq!(summary(&t, false, "anna", Some(&held)).title, "The lake");
		t.metrics.title = None;
		let held = owned(&t, &["anna"], &[]);
		assert_eq!(summary(&t, false, "anna", Some(&held)).title, title(&t));
	}

	/// **A row's newest line carries the node it was said at** (`Last::node`):
	/// the key the sidebar's second line belongs to, and the one thing a phone's
	/// bubble needs to mark a read — `/seen` marks **a node, not a time**
	/// (`conversation::spine::mark_seen`, `docs/tavla.md` §3), so the row's own
	/// `at` could never stand in for it.
	#[test]
	fn a_rows_newest_line_carries_the_node_it_was_said_at() {
		let t = spoken(tree());
		let head = t.nodes.last().unwrap().key.clone();
		let held = owned(&t, &["anna", "bo"], &[("anna", &head)]);
		let printed = serde_json::to_value(summary(&t, true, "anna", Some(&held))).unwrap();
		let last = &printed["last"];
		assert_eq!(
			last["node"],
			serde_json::json!(t.nodes[5].key),
			"the key, not the stamp"
		);
		// The same node the row dates its line with, and the row's own quote of
		// it never drifts from the line's.
		assert_eq!(last["at"], serde_json::json!(t.nodes[5].timestamp));

		// A room with nothing said in it has no line, and so no node at all — a
		// bubble seeded from it offers nothing to mark.
		let empty = ConversationTree::new("view_node_empty".into(), ClientMetrics::default());
		let printed = serde_json::to_value(summary(&empty, false, "anna", None)).unwrap();
		assert!(printed["last"].is_null(), "no line, no node: {printed}");
	}

	/// **A row carries the member's own read mark** ([`Summary::seen`]): the same
	/// watermark the dot is read from, so a device can ask its room for only what
	/// is new past it (`notify::tails`). A member with no mark, and a box with no
	/// log, have none to carry — the same absence [`unread`] reads as everything
	/// new.
	#[test]
	fn a_row_carries_the_members_own_read_mark() {
		let t = spoken(tree());
		let head = t.nodes.last().unwrap().key.clone();
		let held = owned(&t, &["anna", "bo"], &[("anna", &head)]);
		let row = summary(&t, true, "anna", Some(&held));
		assert_eq!(row.seen.as_deref(), Some(head.as_str()));
		assert_eq!(
			summary(&t, true, "bo", Some(&held)).seen,
			None,
			"a member who has marked nothing carries no mark"
		);
		assert_eq!(
			summary(&t, false, "anna", None).seen,
			None,
			"a box with no log holds no watermark"
		);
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

	/// **A page's turn is the tail's alone** ([`transcript_window`]): a page that
	/// holds the path's last message carries `pending` exactly as the whole view
	/// does, and a page parked in old history carries `null` however loudly the
	/// turn pings — a reader in old history is never dragged to the bottom.
	#[test]
	fn a_page_carries_the_turn_only_when_it_holds_the_tail() {
		let t = chat(4);
		let head = key_of(&t, "answer 3");
		let running = || Some((Some(head.as_str()), pending("zumiv", "half an answer")));

		// The page holding the newest message is the tail: the turn rides.
		let page = transcript_window(&t, running(), &head, 3).expect("on the path");
		assert_eq!(page.messages.last().unwrap().node, head);
		assert!(!page.has_after, "the page reaches the path's end");
		assert_eq!(
			page.pending.as_ref().map(|p| p.content.as_str()),
			Some("half an answer")
		);

		// A page around an old key does not hold the tail: no turn.
		let old = key_of(&t, "question 0");
		let page = transcript_window(&t, running(), &old, 2).expect("on the path");
		assert!(page.has_after, "the path goes on below the page");
		assert!(page.pending.is_none(), "old history carries no ghost");
		assert_eq!(
			page.seq, t.metrics.seq,
			"a page keeps the conversation's own count"
		);

		// A key that names nothing is no page at all — the door answers for it.
		assert!(transcript_window(&t, None, "zzzzz", 4).is_none());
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

	/// The row a conversation answers `q` with, or `None` — what [`search`]
	/// asks of every tree it walks (the member is the row's own reader here:
	/// these trees hold nobody, so the room is the member's own).
	fn one(t: &ConversationTree, q: &str) -> Option<Hit> {
		hit("me", t, &common::search::words(q)).map(|(_, row)| row)
	}

	#[test]
	fn a_search_finds_the_words_said_whatever_the_case() {
		let t = tree();
		let row = one(&t, "LAKE").expect("the first question says lake");
		assert_eq!(row.id, "view_test");
		assert_eq!(row.title, "find the lake photo please");
		assert!(row.snippet.contains("lake photo"), "{}", row.snippet);
		assert_eq!(row.at, t.nodes[0].timestamp, "dated by the node it matched");

		// The answer's own words are searched the same way, and the excerpt
		// comes from the node the match is in.
		let row = one(&t, "found").expect("the answer says Found");
		assert!(row.snippet.contains("Found it"), "{}", row.snippet);
		assert_eq!(row.at, t.nodes[3].timestamp);

		assert!(one(&t, "zeppelin").is_none(), "nothing said that");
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
			one(&t, "zeppelin").is_none(),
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
		assert!(one(&t, "zeppelin").is_none(), "search sees what was said");

		// A tool result is a machine's words, not the model's.
		assert!(
			one(&tree(), "[1]").is_none(),
			"tool results are not searched"
		);
	}

	#[test]
	fn a_search_matches_the_name_a_person_gave_the_room() {
		let mut t = tree();
		t.metrics.title = Some("Groceries".into());
		t.metrics.last_seen = 42;
		let row = one(&t, "grocer").expect("the title is the room's name");
		assert_eq!(row.title, "Groceries");
		assert_eq!(row.snippet, "", "the title is the excerpt then");
		assert_eq!(row.at, 42, "a title-only match is dated by the last word");
	}

	/// **A chat is one text** — its name and the words it says together — so
	/// two words need not share a field: `lake` in the name and `photo` in a
	/// message still hold the chat, and the excerpt points at the message.
	#[test]
	fn a_chat_reads_as_one_text() {
		let mut t = ConversationTree::new("view_one_text".into(), ClientMetrics::default());
		t.metrics.title = Some("Lake house".into());
		t.metrics.last_seen = 7;
		let n = t.add_node(None, Message::user("a photo of the porch"));
		t.nodes[n].author = "me".into();

		let row = one(&t, "lake photo").expect("the name says lake, the message says photo");
		assert_eq!(row.title, "Lake house");
		assert!(row.snippet.contains("photo"), "{}", row.snippet);

		// Both in the name: no excerpt needed — the name is the where.
		assert_eq!(
			one(&t, "lake house").expect("the name holds both").snippet,
			""
		);

		// A word said nowhere still holds nothing.
		assert!(one(&t, "lake zeppelin").is_none());
	}

	/// **A room named for the words ranks above one that only says them**, and
	/// a fragment mid-word is not a word — the two halves of the rule a chat
	/// row is picked by.
	#[test]
	fn a_search_ranks_the_name_and_never_a_fragment() {
		common::test_env::own_home();
		let me = "view_search_ranker";
		let dir = crate::config::data_dir().join("conversations").join(me);
		let _ = std::fs::remove_dir_all(&dir);
		// The chat that is *named* for it, and the one that only says it —
		// the second is the newer, so the drawer lists the body hit first
		// and the rank has to move it down.
		let named = crate::conversation::u32_to_proquint(0x5EA4_C0DE);
		let said = crate::conversation::u32_to_proquint(0x5EA4_C0DF);

		let mut tree = ConversationTree::new(named.clone(), ClientMetrics::default());
		tree.metrics.title = Some("Lake house".into());
		tree.metrics.last_seen = 10;
		let n = tree.add_node(None, Message::user("what did we decide"));
		tree.nodes[n].author = me.into();
		crate::conversation::save_conversation(None, me, &mut tree).unwrap();

		let mut tree = ConversationTree::new(said.clone(), ClientMetrics::default());
		// A name of its own that holds neither word: only the message says
		// them, so this chat is the body half of the rule.
		tree.metrics.title = Some("Groceries".into());
		tree.metrics.last_seen = 20;
		let n = tree.add_node(None, Message::user("bring the lake map"));
		tree.nodes[n].author = me.into();
		crate::conversation::save_conversation(None, me, &mut tree).unwrap();

		let rows = search(me, "lake");
		assert_eq!(rows.len(), 2, "{rows:?}");
		assert_eq!(rows[0].id, named, "the name it was given ranks first");
		assert_eq!(rows[0].snippet, "", "the title is the excerpt then");
		assert_eq!(rows[1].id, said);
		assert!(rows[1].snippet.contains("lake"), "{}", rows[1].snippet);

		// `ake` starts in the middle of `lake`, so it is no word at all.
		assert!(search(me, "ake").is_empty());

		let _ = std::fs::remove_dir_all(&dir);
	}

	/// **A pair's search hit shows the person** ([`row_title`]), not the stored
	/// name one side's box minted: a search result for a pair reads what the
	/// sidebar reads, and a search for that person is a name hit — the stored
	/// title names nobody (the same rule, through `search`'s own ranking by
	/// name).
	#[test]
	fn a_pairs_search_hit_shows_the_person() {
		common::test_env::own_home();
		// The reader is one side of the pair; the other person is `milo`.
		let me = "rubend";
		let dir = crate::config::data_dir().join("conversations").join(me);
		let _ = std::fs::remove_dir_all(&dir);
		let id = crate::conversation::u32_to_proquint(0x5EA4_C0DE);
		let mut tree = ConversationTree::new(id.clone(), ClientMetrics::default());
		// The name the box minted for the room — the reader's own, and what the
		// hit used to show.
		tree.metrics.title = Some("rubend".into());
		tree.metrics.members = Some(vec!["milo".into(), me.into()]);
		tree.metrics.last_seen = 10;
		let n = tree.add_node(None, Message::user("bring the milk"));
		tree.nodes[n].author = me.into();
		crate::conversation::save_conversation(None, me, &mut tree).unwrap();

		let rows = search(me, "milk");
		assert_eq!(rows.len(), 1);
		assert_eq!(rows[0].title, "milo", "the row is the other person");
		assert!(rows[0].snippet.contains("milk"), "{}", rows[0].snippet);

		// The sidebar names things so they can be found again: the person is a
		// name hit, and the stored `rubend` is read by nothing.
		let rows = search(me, "milo");
		assert_eq!(rows.len(), 1, "found by the name the row wears");
		assert_eq!(rows[0].title, "milo");
		assert_eq!(rows[0].snippet, "", "the title is the excerpt then");
		assert!(
			search(me, "rubend").is_empty(),
			"the stored name is the reader's own and names nothing"
		);

		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn an_excerpt_frames_the_match_on_one_line() {
		let content = format!(
			"{}\nthe lake photo is in there, somewhere {}",
			"x".repeat(80),
			"y".repeat(120)
		);
		let out = excerpt(&content, &common::search::words("LAKE"));
		assert!(!out.contains('\n'), "a row is one line: {out}");
		assert!(out.contains("the lake photo"), "{out}");
		assert!(out.starts_with('…') && out.ends_with('…'), "{out}");

		// A match near the start keeps its head; one near the end keeps its tail.
		let out = excerpt("the lake photo\nand more", &common::search::words("lake"));
		assert_eq!(out, "the lake photo and more");
		let out = excerpt(
			&format!("lake {}", "y".repeat(200)),
			&common::search::words("lake"),
		);
		assert!(out.starts_with("lake ") && out.ends_with('…'), "{out}");
	}

	/// The fold is per char, so a match can be cut back out of the original —
	/// including a char whose lowercase is a different length ('İ' folds to
	/// two chars, one of them combining, and the span is the one char).
	#[test]
	fn a_match_is_found_on_a_char_boundary_whatever_the_script() {
		let (start, end) = first_match("İstanbul'da", &common::search::words("İstanbul"))
			.expect("its own words");
		assert_eq!(&"İstanbul'da"[start..end], "İ", "the char, whole");

		let (start, end) =
			first_match("un café très fort", &common::search::words("CAFÉ")).expect("folded");
		assert_eq!(&"un café très fort"[start..end], "café");

		assert!(first_match("un café", &[]).is_none(), "nothing to look for");
		assert!(first_match("", &common::search::words("café")).is_none());
	}

	// ── The window: one page around a key (recon §5, §6) ──────────────────

	/// A chat of `turns` questions, each answered: 2·`turns` displayed
	/// messages, so a page can be told apart from the run of nodes it covers.
	fn chat(turns: usize) -> ConversationTree {
		let mut t = ConversationTree::new("window_test".into(), ClientMetrics::default());
		let mut parent = None;
		for i in 0..turns {
			let u = t.add_node(parent, Message::user(format!("question {i}")));
			let a = t.add_node(Some(u), Message::assistant(Some(format!("answer {i}"))));
			parent = Some(a);
		}
		t
	}

	/// The key of the message whose words are `said` — a test's own address
	/// into a chat it built.
	fn key_of(t: &ConversationTree, said: &str) -> String {
		t.nodes
			.iter()
			.find(|n| n.message.content.as_deref() == Some(said))
			.unwrap_or_else(|| panic!("nothing said {said:?}"))
			.key
			.clone()
	}

	/// A page's words, in order.
	fn said(w: &Window) -> Vec<&str> {
		w.messages.iter().map(|m| m.content.as_str()).collect()
	}

	/// **A window is measured in displayed messages, never raw nodes**: the
	/// assistant run `project` accumulates into one message is one message in a
	/// page too, and it comes whole — a boundary never lands inside it.
	#[test]
	fn a_window_is_measured_in_messages_and_never_splits_a_run() {
		// user → assistant("Let me look" + call) → tool → assistant("Found it")
		// is four nodes and one displayed message.
		let t = tree();
		assert_eq!(project(&t, None).len(), 4, "the run is one of them");

		let w = project_window(&t, None, &t.nodes[0].key, 2).expect("the first message");
		assert_eq!(
			w.messages.len(),
			2,
			"two messages over four nodes: {:?}",
			said(&w)
		);
		assert_eq!(said(&w), [
			"find the lake photo\nplease",
			"Let me look. Found it"
		]);
		assert_eq!(w.messages[1].parts.len(), 3, "the run came whole");
		assert_eq!(w.messages[1].node, t.nodes[3].key, "keyed by its last node");

		// An anchor on a node *inside* the run draws the run, not the step.
		let w = project_window(&t, None, &t.nodes[2].key, 1).expect("the run holds it");
		assert_eq!(said(&w), ["Let me look. Found it"]);
		assert_eq!(w.messages[0].node, t.nodes[3].key);
	}

	/// **The anchor's message is always inside**, about half the limit above it
	/// and the rest below, and a page near an end of the path is clamped
	/// shorter rather than slid: the anchor stays where it says.
	#[test]
	fn a_window_is_centred_on_its_anchor_and_clamped_at_either_end() {
		let t = chat(6);
		let anchor = key_of(&t, "question 3");
		let w = project_window(&t, None, &anchor, 4).expect("on the path");
		assert_eq!(said(&w), [
			"question 2",
			"answer 2",
			"question 3",
			"answer 3"
		]);
		assert_eq!(w.messages[2].node, anchor, "two above it, one below");

		// The start of the path: the page opens at the first message.
		let w = project_window(&t, None, &key_of(&t, "question 0"), 4).expect("on the path");
		assert_eq!(said(&w), [
			"question 0",
			"answer 0",
			"question 1",
			"answer 1"
		]);
		assert!(w.before.is_none(), "nothing above the page");
		assert!(!w.has_before);
		assert!(w.has_after, "the path goes on below it");

		// The end: the page is short, and the anchor is still its last word.
		let last = key_of(&t, "answer 5");
		let w = project_window(&t, None, &last, 4).expect("on the path");
		assert_eq!(said(&w), ["answer 4", "question 5", "answer 5"]);
		assert_eq!(w.messages.last().unwrap().node, last);
		assert!(w.has_before);
		assert!(!w.has_after, "the path ends here");
	}

	/// **`before` is the displayed message immediately above the page** — one
	/// message even when a run took three nodes — and `has_before` is about the
	/// message above *it*: the context `lib/time.js::day_labels`,
	/// `lib/runs.js::time_marks` and `Log.svelte::on_scroll` need so a window's
	/// first message does not earn a boundary row it did not earn, and the
	/// sticky row does not say the day twice (recon R27).
	#[test]
	fn a_window_carries_the_message_above_it_and_the_two_edges() {
		let t = tree();
		let anchor = t.nodes[4].key.clone(); // "thanks"

		// A page of one: the message above it is the run, whole.
		let w = project_window(&t, None, &anchor, 1).expect("on the path");
		assert_eq!(said(&w), ["thanks"]);
		let before = w.before.as_ref().expect("the run sits above the page");
		assert_eq!(before.node, t.nodes[3].key, "the run's own last node");
		assert_eq!(before.content, "Let me look. Found it");
		assert_eq!(before.parts.len(), 3, "carried whole, not as a node");
		assert!(w.has_before, "the first question is above it");
		assert!(w.has_after, "the answer after the page");

		// `has_before` is about `before`'s own neighbour: at the second message
		// of the path there is a `before`, and nothing above it.
		let w = project_window(&t, None, &anchor, 3).expect("on the path");
		assert_eq!(said(&w), ["Let me look. Found it", "thanks", "Bye"]);
		assert_eq!(
			w.before.as_ref().map(|m| m.content.as_str()),
			Some("find the lake photo\nplease"),
			"the page's own neighbour"
		);
		assert!(!w.has_before, "nothing sits above that one");
		assert!(!w.has_after, "the page reaches the end");

		// The page at the very start of the path has no `before` at all.
		let w = project_window(&t, None, &t.nodes[0].key, 1).expect("on the path");
		assert!(w.before.is_none());
		assert!(!w.has_before);
		assert!(w.has_after);
	}

	/// **A reply resolves against the whole path this view folds, never against
	/// the page**: a bar whose target sits in another page still reads
	/// `gone: false`, because the address is on the path (`view::ReplyView`). A
	/// target dropped or forked away reads `gone: true` exactly as the tail
	/// reads it — the windowed fold resolves against the path's own key set.
	#[test]
	fn a_window_resolves_a_reply_against_the_path_not_the_page() {
		let mut t = ConversationTree::new("window_reply".into(), ClientMetrics::default());
		let q0 = t.add_node(None, Message::user("which lake photo?"));
		let a0 = t.add_node(
			Some(q0),
			Message::assistant(Some("the one from 2019".into())),
		);
		let target = t.nodes[a0].key.clone();
		let mut parent = a0;
		for i in 0..4 {
			let q = t.add_node(Some(parent), Message::user(format!("aside {i}")));
			let a = t.add_node(Some(q), Message::assistant(Some(format!("sure {i}"))));
			parent = a;
		}
		let reply = t.add_node(Some(parent), Message {
			reply_to: Some(target.clone()),
			..Message::user("yes, that one")
		});
		let reply_key = t.nodes[reply].key.clone();

		let w = project_window(&t, None, &reply_key, 3).expect("on the path");
		assert!(
			w.messages.iter().all(|m| m.node != target),
			"the target is pages above this one: {:?}",
			said(&w)
		);
		let bar = w
			.messages
			.iter()
			.find(|m| m.node == reply_key)
			.expect("the anchor's message is in its own page")
			.reply
			.as_ref()
			.expect("the bar is still there");
		assert!(!bar.gone, "the address is on the path the view folds");
		assert_eq!(bar.node, target);
		assert!(bar.preview.is_some(), "and it still resolves");

		// Dropped: the target is off the path, and the page says `gone` the way
		// the tail does.
		assert!(t.drop_message(&target));
		let w = project_window(&t, None, &reply_key, 3).expect("on the path");
		let bar = w
			.messages
			.iter()
			.find(|m| m.node == reply_key)
			.unwrap()
			.reply
			.clone()
			.unwrap();
		assert!(bar.gone);
		assert_eq!(bar.author, None);
		assert_eq!(bar.preview, None);
		let tail = project(&t, None);
		assert_eq!(
			tail.last().unwrap().reply.as_ref().unwrap().gone,
			bar.gone,
			"the page and the tail fold the same path"
		);
	}

	/// **A window carries no turn** (`pending` is the tail's business): `upto`
	/// is the same cut [`project`] takes, so a windowed device and the tail
	/// agree about a running turn — the person's message above the cut stays,
	/// the turn's own words past it do not.
	#[test]
	fn a_window_takes_the_same_cut_as_the_tail_and_carries_no_turn() {
		let t = tree();
		let anchor = t.nodes[4].key.clone(); // "thanks"
		let w = project_window(&t, Some(&anchor), &anchor, 8).expect("on the path");
		let tail = project(&t, Some(&anchor));
		assert_eq!(w.messages.len(), tail.len());
		assert_eq!(
			w.messages
				.iter()
				.map(|m| m.node.clone())
				.collect::<Vec<_>>(),
			tail.iter().map(|m| m.node.clone()).collect::<Vec<_>>(),
			"the page and the tail fold the same cut"
		);
		assert_eq!(w.messages.last().unwrap().content, "thanks");
		assert!(
			w.messages.iter().all(|m| m.content != "Bye"),
			"the turn's own words past the cut ride `pending`, never a page"
		);
	}

	/// `limit == 0` is a caller error and reads as one message: a page always
	/// holds the anchor's own, never an empty window a device would draw as
	/// "nothing here".
	#[test]
	fn a_zero_limit_is_a_window_of_one() {
		let t = chat(3);
		let anchor = key_of(&t, "answer 1");
		let w = project_window(&t, None, &anchor, 0).expect("on the path");
		assert_eq!(said(&w), ["answer 1"]);
		assert_eq!(w.messages[0].node, anchor);
	}

	/// A node the fold draws no message for takes no slot in a page: a system
	/// note is not something anybody said, so a window around a later message
	/// does not widen to hold it.
	#[test]
	fn a_node_that_is_no_message_does_not_take_a_place_in_a_page() {
		let mut t = ConversationTree::new("window_note".into(), ClientMetrics::default());
		let first = t.add_node(None, Message::user("hello"));
		let note = t.add_node(Some(first), Message::system("a note to the box"));
		let again = t.add_node(Some(note), Message::user("again"));
		let last = t.add_node(Some(again), Message::assistant(Some("sure".into())));
		// The read goes through the note, so it is on the path — it is just not
		// a message.
		t.set_head(Some(last));
		assert_eq!(project(&t, None).len(), 3, "two people and an answer");

		let w = project_window(&t, None, &t.nodes[last].key, 2).expect("on the path");
		assert_eq!(said(&w), ["again", "sure"], "the note took no place");
		assert_eq!(
			w.before.as_ref().map(|m| m.content.as_str()),
			Some("hello"),
			"the message above the page is the person's, not the note"
		);
		assert!(!w.has_before, "nothing is above that one");
	}

	/// **A window is never silently the tail**: an anchor that is not a message
	/// this view draws is `None`, and the caller answers for it
	/// (`view::ReplyView`'s `gone`).
	#[test]
	fn an_anchor_that_is_no_drawn_message_is_no_window() {
		// A branch the head left behind: in the tree, not in the chat.
		let mut t = tree();
		let branch = t.add_node(Some(3), Message::assistant(Some("a branch".into())));
		t.set_head(Some(5));
		assert!(project_window(&t, None, &t.nodes[branch].key, 4).is_none());

		// A key that names nothing at all.
		assert!(project_window(&t, None, "zzzzz", 4).is_none());

		// A node the fold draws no message for: a blank step is no part, so
		// there is no message holding it.
		let mut t = ConversationTree::new("window_blank".into(), ClientMetrics::default());
		let u = t.add_node(None, Message::user("hello"));
		let blank = t.add_node(Some(u), Message::assistant(None));
		assert_eq!(project(&t, None).len(), 1, "the blank step folds away");
		assert!(project_window(&t, None, &t.nodes[blank].key, 4).is_none());
	}

	/// **A tail page is the newest messages, never a centred page clamped at the
	/// end**: a `limit` of `n` is the newest `n` — not `n/2` — carrying the message
	/// above the page and `has_after` false, and a `limit` past the path is the
	/// whole read with nothing above it (`view::project_tail_window`).
	#[test]
	fn a_tail_window_is_the_newest_messages_and_never_a_centred_page() {
		let t = chat(6);
		let w = project_tail_window(&t, None, 4);
		assert_eq!(said(&w), [
			"question 4",
			"answer 4",
			"question 5",
			"answer 5"
		]);
		assert_eq!(
			w.before.as_ref().map(|m| m.content.as_str()),
			Some("answer 3"),
			"the message above the page"
		);
		assert!(w.has_before);
		assert!(!w.has_after, "a tail page is where the turn lives");

		// A limit the path cannot fill is the whole read: every message, nothing
		// above them, both edges false — the tail's own.
		let whole = project(&t, None);
		let w = project_tail_window(&t, None, 50);
		assert_eq!(
			said(&w),
			whole.iter().map(|m| m.content.as_str()).collect::<Vec<_>>()
		);
		assert!(w.before.is_none());
		assert!(!w.has_before);
		assert!(!w.has_after);

		// Zero reads as one, the newest message — `project_window`'s own rule.
		let w = project_tail_window(&t, None, 0);
		assert_eq!(said(&w), ["answer 5"]);
		assert_eq!(
			w.before.as_ref().map(|m| m.content.as_str()),
			Some("question 5")
		);
	}

	/// **The tail page measures in displayed messages and never splits a run**,
	/// exactly as a centred page does: a chat whose newest message is the second
	/// node of an assistant run takes the whole run as one message.
	#[test]
	fn a_tail_window_never_splits_a_run() {
		let mut t = ConversationTree::new("tail_run".into(), ClientMetrics::default());
		let u = t.add_node(None, Message::user("look"));
		let a1 = t.add_node(
			Some(u),
			Message::assistant_tool_calls(Some("Let me look. ".into()), vec![call(
				"jarob",
				"find_photos",
			)]),
		);
		let r = t.add_node(Some(a1), Message::tool("jarob", "[1]".into()));
		let a2 = t.add_node(Some(r), Message::assistant(Some("Found it".into())));

		let w = project_tail_window(&t, None, 1);
		assert_eq!(said(&w), ["Let me look. Found it"], "the run, whole");
		assert_eq!(w.messages.len(), 1, "four nodes, one displayed message");
		assert_eq!(
			w.messages[0].node, t.nodes[a2].key,
			"keyed by its last node"
		);
		assert_eq!(w.before.as_ref().map(|m| m.content.as_str()), Some("look"));
		assert!(!w.has_before);
		assert!(!w.has_after);
	}

	/// **A since-window is only the displayed messages after the mark** — what a
	/// notification bubble shows, so it can never repeat what the member has
	/// already read (`view::project_since_window`, `docs/tavla.md` §5/§6).
	#[test]
	fn a_since_window_shows_only_what_is_after_the_mark() {
		let t = chat(6);
		// The mark is "answer 1": the messages after it, and nothing before.
		let w = project_since_window(&t, None, &key_of(&t, "answer 1"), 12);
		assert_eq!(said(&w), [
			"question 2",
			"answer 2",
			"question 3",
			"answer 3",
			"question 4",
			"answer 4",
			"question 5",
			"answer 5"
		]);
		assert!(
			w.messages.iter().all(|m| m.content != "answer 1"),
			"never the mark's own message"
		);
		assert_eq!(
			w.before.as_ref().map(|m| m.content.as_str()),
			Some("answer 1"),
			"the message above the window is the one the mark stands on"
		);
		assert!(w.has_before, "the read goes on above it");
		assert!(!w.has_after, "a since-window is a tail");
	}

	/// **A mark off the path counts every displayed message** — the same safe
	/// reading [`unread`] takes ("off it, everything counts") — so it answers the
	/// newest `limit`, exactly what the tail answers.
	#[test]
	fn a_since_window_off_the_path_is_the_newest_messages() {
		let t = chat(6);
		let w = project_since_window(&t, None, "zzzzz", 4);
		let tail = project_tail_window(&t, None, 4);
		assert_eq!(said(&w), said(&tail));
		assert_eq!(said(&w), [
			"question 4",
			"answer 4",
			"question 5",
			"answer 5"
		]);
		assert_eq!(
			w.before.as_ref().map(|m| m.content.as_str()),
			Some("answer 3")
		);
		assert!(w.has_before);
		assert!(!w.has_after);
	}

	/// **A mark at the head yields an empty window** — nothing new to show, which
	/// the caller draws as a bubble of its one sentence.
	#[test]
	fn a_mark_at_the_head_is_an_empty_window() {
		let t = chat(3);
		let head = key_of(&t, "answer 2");
		let w = project_since_window(&t, None, &head, 8);
		assert!(w.messages.is_empty(), "nothing said after the head");
		assert_eq!(
			w.before.as_ref().map(|m| m.content.as_str()),
			Some("answer 2"),
			"the head is the message above the empty window"
		);
		assert!(w.has_before, "the path goes on above it");
		assert!(!w.has_after);
	}

	/// **The message just above the window is carried whole and `has_before` is
	/// about the one above *it***, and a `limit` of 0 reads as 1
	/// ([`project_window`]'s own zero rule).
	#[test]
	fn a_since_window_carries_the_message_above_it() {
		let t = tree();
		// The run "Let me look. Found it" took three nodes and is one message;
		// the mark is on its last node, so the run is the message above the
		// window.
		let w = project_since_window(&t, None, &t.nodes[3].key, 8);
		assert_eq!(said(&w), ["thanks", "Bye"]);
		let before = w.before.as_ref().expect("the run sits above the window");
		assert_eq!(before.content, "Let me look. Found it");
		assert_eq!(before.parts.len(), 3, "carried whole, not as a node");
		assert!(w.has_before, "the first question is above the run");
		assert!(!w.has_after);

		// A limit of 0 is a window of one: the newest message, with the one above
		// it as `before`.
		let w = project_since_window(&t, None, &t.nodes[1].key, 0);
		assert_eq!(said(&w), ["Bye"], "zero reads as one");
		assert_eq!(
			w.before.as_ref().map(|m| m.content.as_str()),
			Some("thanks")
		);
		assert!(w.has_before);
	}
}
