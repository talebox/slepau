//! tavla's `/stream`: resource dispatch only — the loop, reply
//! bookkeeping, ping and broadcast filtering come from `common::socket`.
//!
//! The views, every one scoped to whose token is asking:
//!
//! - `conversations` → `[ { id, title, updated, created, effort, running,
//!   members, unread, last } ]`, newest first — the sidebar (its spinners are
//!   the `running` flags, `members` the room's people, `unread` the member's
//!   own dot, and `last` the newest message's speaker and preview;
//!   `docs/tavla.md` §3).
//! - `conversations/<id>` → the transcript (`conversation::view::Transcript`):
//!   `{ seq, messages, pending, … }`, complete at any instant. While a turn
//!   runs, `messages` stop at the node it continues from — the turn's own
//!   answer rides `pending` — **except** a person's message that landed
//!   above that cut, which is shown where it landed (`docs/tavla.md` §4).
//!   The turn keeps that place until its finishing save is durable, so a
//!   fetch is never answered the state *before* the turn (the ask alone,
//!   `pending: null`) and never offers a `drop` there. A fetch can still be
//!   behind a save it has not heard about: the ping is what settles every
//!   device. A well-formed id nobody saved yet is the empty transcript, not
//!   an error — a chat exists once its first send saves. The read takes an
//!   **optional value** — `{"around": "<node key>", "limit": <n>}` — and
//!   answers the page of history holding that key instead of the whole path;
//!   `{"limit": <n>}` with no key answers the **newest `n`** displayed
//!   messages, the tail a device parked at the bottom refetches on every
//!   ping; and `{"since": "<node key>", "limit": <n>}` answers the newest `n`
//!   displayed messages **after** that read mark and nothing before it — what
//!   a notification bubble fetches so it shows only what the member has not
//!   read (`notify::tails`). `around` wins over `since`, which wins over a
//!   bare `limit`. A value that is absent, empty or unreadable is today's
//!   whole view, unchanged (`view::transcript_window`,
//!   `view::transcript_tail_window`, `view::transcript_since_window`,
//!   `docs/tavla.md` §3).
//! - `user` → `{ effort, model, assistant }` — the default new chats start
//!   at, the name the box answers *as* (the empty state greets with it), and
//!   the name it answers *to*: the very string its mention parse reads
//!   (`proxy::mentions`), so a device can tell an addressed message from a
//!   plain one without ever seeing a knob key. The web never reads a knob.
//! - `search` → the member's own chats holding a query: an **ask**
//!   (`docs/tavla.md` §3) — `{"q": "…"}` in, `[{id, title, snippet, at}]`
//!   back, at most [`view::SEARCH_LIMIT`] rows.
//! - `messages/<key>` → the message a node key names, in the reply bar's own
//!   shape (`view::ReplyView`), for a `/x/` link inside another record — the
//!   caller's own chats only, so a key nobody draws answers `gone`.
//!
//! Everything on the wire to devices is a view or a bare ping, sent
//! through [`ping`] and scoped to the one user it concerns: every save
//! pings `conversations` and `conversations/<id>`, and a running turn
//! pings `conversations/<id>` throttled (`crate::turns`). A ping means
//! "refetch" — there is no event vocabulary.

use std::{
	collections::HashSet,
	net::SocketAddr,
	sync::{Arc, OnceLock},
};

use auth::UserClaims;
use axum::{
	Extension,
	extract::{ConnectInfo, State, WebSocketUpgrade},
	response::Response,
};
use common::{
	socket::{ResourceMessage, ResourceSender, SocketMessage, SocketOpts, upgrade_socket},
	utils::LockRecover,
};
use serde::{Deserialize, Serialize};

use crate::{
	conversation::{
		ConversationTree, is_u32_proquint, list_conversations, load_conversation, markdown,
		spine, view,
	},
	serve::AppState,
	settings,
	turns::Turns,
};

static SENDER: OnceLock<ResourceSender> = OnceLock::new();

/// Where pings go. Set once at boot; before that (tests, the CLI) a ping
/// is a no-op, which is the right thing for a save with nobody listening.
pub fn set_sender(tx: ResourceSender) { SENDER.set(tx).ok(); }

/// Tell `user`'s devices that `resource` changed, so the ones watching it
/// re-request it. Nobody else hears it, and it carries no value.
///
/// `author` is who wrote the change, when the caller knows — the name the
/// pusher removes before it wakes anybody (`common::push::news`), so a device
/// is never rung for its own user's write. `None` for a ping that is nobody's
/// write in particular: a nudge, a peer's relay.
///
/// Nobody here is [`ping_users`]'s caught-up set: a ping that names one
/// person means them, and this one has no room's watermark to ask.
pub fn ping(user: &str, resource: &str, author: Option<&str>) {
	ping_users([user], resource, author, []);
}

/// [`ping`] for a set of people in one message — a room's members, or a
/// member's own devices and nobody else's (`docs/tavla.md` §2). Pings carry
/// no value; a ping means "refetch" (`docs/tavla_sync.md`).
///
/// `author` rides along for the pusher's sake: a write is never news for the
/// hand that wrote it (`docs/tavla.md` §5), and leaving their endpoint alone
/// here is what keeps the writer's own ping from holding up the wake the
/// *next* one — the answer — needs (`common::push::news`). `None` when the
/// caller means nobody.
///
/// `caught_up` is the second audience a room's change needs
/// ([`common::socket::ResourceMessage::caught_up`]): the named members whose
/// own mark already covers the newest word, on the wire so their views settle
/// but off the wake the pusher arms (`view::due`'s complement,
/// `view::caught_up`). Empty — every named device is news — for a ping that is
/// a nudge or a member's own devices.
pub fn ping_users<'a>(
	users: impl IntoIterator<Item = &'a str>,
	resource: &str,
	author: Option<&str>,
	caught_up: impl IntoIterator<Item = &'a str>,
) {
	ping_users_wake(users, resource, author, caught_up, true)
}

/// [`ping_users`] for a ping that reaches **live sockets only** — it names the
/// members on the wire exactly as its twin does, and arms **no wake**
/// ([`common::socket::ResourceMessage::wake`]): the pusher resolves nobody, so a
/// phone asleep is not rung. It is what a **turn in flight** says as each
/// intermediate step lands — a tool call, a step's thinking — where a refetch is
/// owed and a buzz is not (`conversation::save_conversation_quiet`,
/// `proxy::TurnState::save_step`; the owner's report: the notification arrived
/// while Lyra was still calling tools). The answer's wake is the turn's own
/// ending ping, which goes through [`ping_users`].
pub fn ping_users_quiet<'a>(
	users: impl IntoIterator<Item = &'a str>,
	resource: &str,
	author: Option<&str>,
	caught_up: impl IntoIterator<Item = &'a str>,
) {
	ping_users_wake(users, resource, author, caught_up, false)
}

/// The one body both [`ping_users`] and [`ping_users_quiet`] write: the message
/// is the same save's, and only [`common::socket::ResourceMessage::wake`] — who
/// the pusher may ring — differs.
fn ping_users_wake<'a>(
	users: impl IntoIterator<Item = &'a str>,
	resource: &str,
	author: Option<&str>,
	caught_up: impl IntoIterator<Item = &'a str>,
	wake: bool,
) {
	if let Some(tx) = SENDER.get() {
		let users: HashSet<String> = users.into_iter().map(str::to_string).collect();
		if users.is_empty() {
			return;
		}
		let mut message = ResourceMessage::from((resource, users));
		message.author = author.map(str::to_string);
		message.caught_up = caught_up.into_iter().map(str::to_string).collect();
		message.wake = wake;
		tx.send(message).ok();
	}
}

/// Ping **every member of `conversation`'s room** — a live stream must be told
/// whenever the room changed, and a save can change it without a new authored
/// node (a rename, a membership change), so the writer's own devices and a
/// member who is already caught up hear it like anybody else
/// (`docs/tavla.md` §2). The wake is the smaller audience: the members
/// [`view::due`] says are behind are the ones the pusher rings, and everybody
/// else is named in `caught_up` for it to skip (§6).
///
/// The room and every watermark come from the log this box writes to; a box
/// without one, or a conversation it does not hold, has no watermark to ask,
/// so `fallback` alone is named and nobody is caught up (the safe direction for
/// a wake is *more* unread, never less — §5). `author` is who wrote the change,
/// so the pusher leaves their own devices out of the wake
/// (`socket::ping_users`).
pub fn ping_room(
	writer: Option<&crate::conversation::spine::Writer>,
	conversation: &str,
	fallback: &str,
	resource: &str,
	author: Option<&str>,
) {
	let Some(writer) = writer else {
		return ping(fallback, resource, author);
	};
	let guard = writer.spine.rlock();
	let (members, caught_up) = match guard.fold().conversations.get(conversation) {
		Some(owned) => (
			owned.room.members.iter().cloned().collect::<Vec<String>>(),
			view::caught_up(owned),
		),
		None => (vec![fallback.to_string()], Vec::new()),
	};
	drop(guard);
	ping_users(
		members.iter().map(String::as_str),
		resource,
		author,
		caught_up.iter().map(String::as_str),
	);
}

/// The socket options tavla's `/stream` runs with: plain text, no pool
/// (so no sealed-sequence broadcasts), and the credential re-checked on
/// every ping tick.
pub fn socket_opts(user: &UserClaims) -> SocketOpts {
	SocketOpts {
		conf: None,
		valid: Some(auth::revoke::still_valid(user)),
		..Default::default()
	}
}

pub async fn websocket_handler(
	ws: WebSocketUpgrade,
	State(app): State<AppState>,
	Extension(user): Extension<UserClaims>,
	ConnectInfo(address): ConnectInfo<SocketAddr>,
) -> Response {
	let opts = socket_opts(&user);
	let dispatch_user = user.user.clone();
	let turns = app.turns.clone();
	let writer = app.writer.clone();
	upgrade_socket(
		ws,
		user.user,
		address,
		app.resource_tx.clone(),
		app.shutdown_rx.clone(),
		opts,
		move |m, _ctx| dispatch(m, &turns, &dispatch_user, writer.as_ref()),
	)
}

/// A conversation id is a path component: refuse anything that isn't one.
pub fn valid_id(id: &str) -> bool {
	!id.is_empty() && id.len() <= 64 && !id.contains(['/', '\\', '.'])
}

/// Resource dispatch: turns a request into a reply, or an error reason.
///
/// `writer` is the box's log, when it has one
/// ([`crate::serve::AppState::writer`]): the sidebar's room and the member's
/// own watermark live there and nowhere else (`docs/tavla.md` §1/§5), so a
/// fetch that shows a dot has to be able to ask it — and it is the handle the
/// fold it reads is kept beside ([`spine::Writer::folded`]).
pub fn dispatch(
	m: SocketMessage,
	turns: &Arc<Turns>,
	user: &str,
	writer: Option<&spine::Writer>,
) -> Result<Option<SocketMessage>, String> {
	let resource = m.resource.as_str();

	if resource == "conversations" {
		// **The log's word, where there is one.** The conversations are
		// listed off the member's own files — a box with no log still has
		// those — and each row is answered from the fold when it holds the
		// conversation, because the room and the member's watermark are
		// facts, not file lines (`view::summary`).
		//
		// **The fold is a fetch's cost, and it is taken once per version of
		// the log** (`spine::Writer::folded`): `/seen` pings this resource on
		// a *read* (`ends.rs::post_seen`), so a drawer that refolded the whole
		// household's history behind every one of those pings would pay for a
		// dot. It changes nothing about what a fetch answers — a fold taken at
		// the log's current version is the fold a fresh one would be.
		let folded = writer.map(|writer| writer.folded());
		let rows: Vec<view::Summary> = list_conversations(user)
			.iter()
			.map(|t| {
				let held = folded
					.as_ref()
					.and_then(|folded| folded.conversations.get(&t.id));
				view::summary(t, turns.is_running(&t.id), user, held)
			})
			.collect();
		return Ok(Some((&rows).into()));
	}
	if let Some(id) = resource.strip_prefix("conversations/") {
		if !valid_id(id) {
			return Err("That isn't a conversation id".to_string());
		}
		// The read's optional value: the history **around** a node key, or the
		// **newest page** of it (`docs/tavla.md` §3). A value that isn't one is
		// the whole view — the same rule `search` reads a bad value by.
		let ask: Option<Page> = m
			.value
			.as_deref()
			.and_then(|v| serde_json::from_str(v).ok());
		// **Membership is the folder, and the copy's own room line**
		// (`docs/tavla.md` §1/§2). The transcript is read under the asking
		// member's own name, and the fold writes one copy per member — each
		// naming the room — and takes it away from a member the room let go.
		// So a room this member is not in answers exactly what a chat nobody
		// has saved yet answers: the empty transcript, never an error and
		// never a word about whether the room exists. A file that says nothing
		// about a room is §1's special case — one person's chat, the one this
		// copy is for. (The doors ask the *log* as well, through
		// `conversation::open_conversation`; the view's own wall is this one,
		// because a fetch mid-turn is ~4/s and the fold is not.)
		//
		// **A page never leaks past this wall**: whether or not the read asked
		// to open around a key, or asked for the tail, both privacy paths answer
		// the empty transcript (before: null, both edges false) — a page must
		// not make the question "does this room exist?" answerable.
		let tree = match load_conversation(user, id) {
			Ok(tree) => tree,
			// A chat exists once its first send saves; until then a minted
			// id is the empty transcript, never an error.
			Err(e) if e.kind() == std::io::ErrorKind::NotFound && is_u32_proquint(id) => {
				let empty = ConversationTree::new(id.to_string(), Default::default());
				return Ok(Some((&view::transcript(&empty, None)).into()));
			},
			Err(_) => return Err(format!("No conversation {id}")),
		};
		if let Some(members) = &tree.metrics.members
			&& !members.iter().any(|member| member == user)
		{
			let empty = ConversationTree::new(id.to_string(), Default::default());
			return Ok(Some((&view::transcript(&empty, None)).into()));
		}
		let running = turns.get(id);
		// The anchor names the node the prompt ended at, in the log's own
		// spelling (`Turn::anchor`) — the cut that keeps a node from being in
		// `messages` and `pending` at once.
		let anchor = running.as_ref().and_then(|t| t.anchor());
		let held = running.as_ref().map(|t| (anchor.as_deref(), t.pending()));
		let transcript = match ask {
			// **A node key is a first-class address** (recon §6): the read
			// opens the page holding the key the caller named, and `around`
			// wins over `since` and `limit` — both together are today's centred
			// page.
			Some(Page {
				around: Some(around),
				limit,
				..
			}) => {
				let limit = limit.map_or(WINDOW_DEFAULT, |n| n.max(1) as usize);
				match view::transcript_window(&tree, held, &around, limit) {
					Some(page) => page,
					// A key that is not on this read fails loudly, never silently
					// the tail: a device that cannot get the page knows the
					// address is dead (the reply bar that sent it there already
					// reads `gone`).
					None => {
						return Err(format!("No message {around} in this conversation"));
					},
				}
			},
			// **What is new past a read mark**: `{"since": "<node key>"}` asks
			// for the newest messages **after** that key and nothing before it —
			// the read a notification bubble makes, so it shows only what the
			// member has not read (`view::transcript_since_window`). A key the
			// read is not on counts everything, the safe direction `unread`
			// already takes.
			Some(Page {
				around: None,
				since: Some(since),
				limit,
			}) => {
				let limit = limit.map_or(WINDOW_DEFAULT, |n| n.max(1) as usize);
				view::transcript_since_window(&tree, held, &since, limit)
			},
			// **The tail, not a centred page**: `limit` with no key is the
			// newest `limit` displayed messages — the refetch a device parked
			// at the bottom makes on every ping
			// (`view::transcript_tail_window`).
			Some(Page {
				around: None,
				since: None,
				limit: Some(limit),
			}) => view::transcript_tail_window(&tree, held, limit.max(1) as usize),
			// Neither field: today's whole view, the compatibility promise.
			_ => view::transcript(&tree, held),
		};
		return Ok(Some((&transcript).into()));
	}
	if let Some(key) = resource.strip_prefix("messages/") {
		// **A node key standing on its own** (`view::node_view`): the shape a
		// reply bar wears, asked for a `/x/` link inside another record
		// (`@apps/tavla/InlineMessage.svelte`). The read is the caller's own
		// logs only, so a key in somebody else's chat answers `gone` — never a
		// word about whether it exists. A key that is no node key's shape is
		// refused, the way `conversations/<id>` refuses a bad id.
		if !markdown::is_node_key(key) {
			return Err("That isn't a message key".to_string());
		}
		return Ok(Some((&view::node_view(user, key)).into()));
	}
	if resource == "user" {
		return Ok(Some((&user_view(user)).into()));
	}
	if resource == "search" {
		// An ask: a value in, a value back. A value that isn't one is an
		// empty query — nothing to look for, nothing to say.
		let ask: Ask = m
			.value
			.as_deref()
			.and_then(|v| serde_json::from_str(v).ok())
			.unwrap_or_default();
		let rows = view::search(user, &ask.q);
		return Ok(Some((&rows).into()));
	}

	Err(format!("Resource '{resource}' not recognized"))
}

/// What `search` takes on the wire: the query. `{"q": "…"}` — a missing or
/// unreadable value is the empty query, which finds nothing.
#[derive(Debug, Default, Deserialize)]
struct Ask {
	#[serde(default)]
	q: String,
}

/// How many displayed messages a page holds when the ask names no `limit`: a
/// screenful or three, never the whole history.
const WINDOW_DEFAULT: usize = 50;

/// What `conversations/<id>` takes on the wire, optionally: the history around
/// one node key — `{"around": "<node key>", "limit": <n>}` — the **newest**
/// page of it, `{"limit": <n>}` alone, or **only what is new** past a read
/// mark, `{"since": "<node key>", "limit": <n>}` (`docs/tavla.md` §3,
/// `view::transcript_window` / `view::transcript_tail_window` /
/// `view::transcript_since_window`). The value is
/// optional, and one that isn't this shape is today's whole view — the rule
/// `search` reads a bad value by; that is the compatibility promise, so nothing
/// on the live lane changes shape or size.
#[derive(Debug, Deserialize)]
struct Page {
	/// The node key to open the history around. A key not on the read is
	/// refused with a sentence naming it (`dispatch`). **Present wins over
	/// `since` and `limit`**: both together are the centred page, unchanged.
	#[serde(default)]
	around: Option<String>,
	/// **A read mark**: the node the caller has already read to, so the read
	/// answers only the displayed messages **after** it
	/// (`view::transcript_since_window`) — what a notification bubble fetches
	/// so it never shows already-read words. A key that is not on the read
	/// counts everything, the safe direction `unread` takes. Read only when
	/// `around` is absent; `limit` bounds it the way it bounds the tail.
	#[serde(default)]
	since: Option<String>,
	/// How many displayed messages the page holds — the centred page's width
	/// when `around` is present, the whole **tail page**'s width when it is not.
	/// Absent reads [`WINDOW_DEFAULT`] around a key, and the whole view with no
	/// key. **Clamped, not refused**: a number below 1 — negative or zero —
	/// reads as `1`, `view::project_window`'s own zero rule, and a number past
	/// the path simply yields the whole path. A `limit` that is no integer this
	/// type can hold (a fraction, a string, a number past `i64`) makes the whole
	/// value unreadable — which is today's whole view, the rule above.
	#[serde(default)]
	limit: Option<i64>,
}

/// The `user` view: the defaults new chats start at, and the box's two names.
#[derive(Debug, Serialize)]
struct UserView {
	effort: String,
	/// The name of the row the `thinking` binding asks, and `assistant.name`
	/// behind it (`docs/tavla.md` §0, `view::model_name`) — the empty state
	/// names the model with this, so the web never has to know a knob key, let
	/// alone an address. **Not** the name a message wears: that is the
	/// assistant's own (`assistant` below), and a household names its model
	/// `llm-big` and its assistant `Lyra`.
	model: String,
	/// **The name the box answers to** (`view::assistant_name`, `docs/tavla.md`
	/// §0): the string its own mention parse looks for (`proxy::mentions`), the
	/// one the transcript draws on every answer, and therefore the one a device
	/// needs to pick the composer's door — a room's plain message takes the
	/// plain message door, a mention takes the OpenAI one. Empty is honest — a
	/// box with no name and no model row cannot be named.
	assistant: String,
}

fn user_view(user: &str) -> UserView {
	UserView {
		effort: settings::load(user).view().effort,
		model: view::model_name(),
		assistant: view::assistant_name(),
	}
}

#[cfg(test)]
mod tests {
	use common::knobs;
	use serde_json::Value;

	use super::*;

	/// A dispatch with no log behind it — the CLI's shape, and the tests' that
	/// ask about views which do not need one.
	fn ask_none(
		m: SocketMessage,
		turns: &Arc<Turns>,
		user: &str,
	) -> Result<Option<SocketMessage>, String> {
		dispatch(m, turns, user, None)
	}

	fn msg(resource: &str) -> SocketMessage {
		SocketMessage {
			resource: resource.into(),
			..Default::default()
		}
	}

	/// The wire's ask: `{resource: "search", value: "{\"q\": …}"}`.
	fn ask(q: &str) -> SocketMessage {
		SocketMessage {
			resource: "search".into(),
			value: Some(serde_json::json!({ "q": q }).to_string()),
			..Default::default()
		}
	}

	fn value_json(r: &SocketMessage) -> Value {
		serde_json::from_str(r.value.as_deref().unwrap()).unwrap()
	}

	#[test]
	fn user_answers_and_unknown_is_refused() {
		let turns = Turns::new();
		let r = ask_none(msg("user"), &turns, "anna").unwrap().unwrap();
		assert!(value_json(&r)["effort"].is_string());

		assert!(ask_none(msg("nope"), &turns, "anna").is_err());
		assert!(
			ask_none(msg("turns"), &turns, "anna").is_err(),
			"the turns resource is gone"
		);
		assert!(ask_none(msg("turns/babab_dabab"), &turns, "anna").is_err());
		assert!(ask_none(msg("conversations/../x"), &turns, "anna").is_err());
		// Well-formed shape, invalid proquint letters: still a refusal.
		assert!(ask_none(msg("conversations/zzzzz_zzzzz"), &turns, "anna").is_err());
	}

	#[test]
	fn an_unsaved_minted_id_is_the_empty_transcript() {
		// A chat exists once its first send saves — before that, a device
		// asking about the id it just minted gets an empty view, no error.
		let turns = Turns::new();
		let id = crate::conversation::u32_to_proquint(0xF01D_C0DE);
		let r = ask_none(
			msg(&format!("conversations/{id}")),
			&turns,
			"nobody_with_files",
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		assert_eq!(v["id"], serde_json::json!(id));
		assert_eq!(v["seq"], 0);
		assert_eq!(v["messages"], serde_json::json!([]));
		assert!(v["pending"].is_null());
	}

	#[test]
	fn ids_are_path_components() {
		assert!(valid_id("babab_dabab"));
		assert!(!valid_id(""));
		assert!(!valid_id("a/b"));
		assert!(!valid_id(".."));
		assert!(!valid_id("settings.json"));
	}

	/// The empty state names the model with what the `user` view carries —
	/// never a knob key, never an address (`docs/tavla.md` §0).
	#[test]
	fn the_user_view_names_the_model() {
		let turns = Turns::new();
		let r = ask_none(msg("user"), &turns, "anna").unwrap().unwrap();
		let model = value_json(&r)["model"]
			.as_str()
			.expect("the view names the model")
			.to_string();
		assert!(!model.is_empty(), "a name, not an address");
		assert!(!model.contains("://"), "never a URL");
		assert!(
			model == crate::conversation::view::model_name()
				|| model == knobs::text("assistant.name"),
			"the thinking model's name, assistant.name behind it — got {model}"
		);
	}

	/// **The name the box answers to** (`docs/tavla.md` §0): the one its mention
	/// parse reads, so a device can tell an addressed message from a plain one.
	/// It is the knob's own string, not the model's display name.
	#[test]
	fn the_user_view_names_the_box_the_way_its_mentions_are_parsed() {
		let turns = Turns::new();
		let r = ask_none(msg("user"), &turns, "anna").unwrap().unwrap();
		let v = value_json(&r);
		let assistant = v["assistant"].as_str().expect("the view names it");
		assert_eq!(assistant, knobs::text("assistant.name"));
		assert!(!assistant.contains("://"), "never a URL");
		// The name the composer's mention parse looks for is the same one the box
		// parses with: the knob, in one read, on both sides.
		assert!(crate::proxy::mentions(&format!("@{assistant}"), assistant));
		// …and a box with no name cannot be named (`proxy::mentions` refuses an
		// empty one), which is what this field tells a device.
		assert!(!crate::proxy::mentions("@anything", ""));
	}

	/// **Search is words, and the member's own files.** A word is a run of
	/// letters and digits, every word of the query must land, and another
	/// member's chats are not there to find whichever spelling is asked — nor
	/// is a query of nothing but punctuation an error.
	#[test]
	fn search_finds_the_members_own_words_and_nobody_elses() {
		// This process's own home, emptied: the conversations below are
		// `crate::config::data_dir`, the home plus a name.
		common::test_env::own_home();
		let (mine, theirs) = ("socket_search_tester", "socket_search_other");
		let id = crate::conversation::u32_to_proquint(0x5EA4C0DE);
		let id2 = crate::conversation::u32_to_proquint(0x5EA4C0DF);
		// A dead run may have left these behind, and a save refuses a file it
		// cannot parse (`save_conversation`).
		for user in [mine, theirs] {
			for file in [&id, &id2] {
				let _ = std::fs::remove_file(
					crate::config::data_dir()
						.join("conversations")
						.join(user)
						.join(format!("{file}.md")),
				);
			}
		}
		let mut tree = ConversationTree::new(id.clone(), Default::default());
		let node = tree.add_node(None, crate::types::Message::user("the lake photo please"));
		tree.nodes[node].author = mine.to_string();
		crate::conversation::save_conversation(None, mine, &mut tree).unwrap();
		// **A second chat of mine that holds only one of those words** — so an
		// AND is told from an OR: `lake photo` is the first chat's, and
		// `lake zebra` is nobody's.
		let mut second = ConversationTree::new(id2.clone(), Default::default());
		let node =
			second.add_node(None, crate::types::Message::user("a photo of the garden"));
		second.nodes[node].author = mine.to_string();
		crate::conversation::save_conversation(None, mine, &mut second).unwrap();
		let mut other = ConversationTree::new(id.clone(), Default::default());
		let node = other.add_node(None, crate::types::Message::user("the lake photo please"));
		other.nodes[node].author = theirs.to_string();
		crate::conversation::save_conversation(None, theirs, &mut other).unwrap();

		let turns = Turns::new();
		let r = ask_none(ask("LAKE"), &turns, mine).unwrap().unwrap();
		let rows = value_json(&r);
		assert_eq!(
			rows.as_array().map(Vec::len),
			Some(1),
			"one chat, mine: {rows}"
		);
		assert_eq!(rows[0]["id"], serde_json::json!(id));
		assert!(rows[0]["snippet"].as_str().unwrap().contains("lake"));
		assert!(rows[0]["at"].is_u64());

		// Theirs is theirs: the same words under another name are nowhere.
		let r = ask_none(ask("lake"), &turns, theirs).unwrap().unwrap();
		assert_eq!(value_json(&r).as_array().map(Vec::len), Some(1));
		let r = ask_none(ask("lake"), &turns, "nobody_with_files")
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r), serde_json::json!([]));

		// **Every word has to land, and the words are cut on punctuation.**
		// The second chat has *photo* and not *lake*, so the AND is the first
		// chat alone; no chat has *zebra*.
		let r = ask_none(ask("lake photo"), &turns, mine).unwrap().unwrap();
		let rows = value_json(&r);
		assert_eq!(rows.as_array().map(Vec::len), Some(1), "{rows}");
		assert_eq!(rows[0]["id"], serde_json::json!(id));
		let r = ask_none(ask("lake zebra"), &turns, mine).unwrap().unwrap();
		assert_eq!(value_json(&r), serde_json::json!([]));

		// Garbage is neither a pattern nor a fault: a query of pure
		// punctuation asks for nothing and gets it, and a paren is only one
		// more separator — `(lake` finds the word `lake` like any other.
		let r = ask_none(ask("((("), &turns, mine).unwrap().unwrap();
		assert_eq!(value_json(&r), serde_json::json!([]), "nothing asked");
		let r = ask_none(ask("(lake"), &turns, mine).unwrap().unwrap();
		let rows = value_json(&r);
		assert_eq!(rows.as_array().map(Vec::len), Some(1), "{rows}");
		assert_eq!(rows[0]["id"], serde_json::json!(id));

		// Nothing to look for is nothing found — and never an error.
		for q in ["", "   "] {
			let r = ask_none(ask(q), &turns, mine).unwrap().unwrap();
			assert_eq!(value_json(&r), serde_json::json!([]), "{q:?}");
		}
		// A value that isn't an ask at all reads as the empty query.
		let r = ask_none(msg("search"), &turns, mine).unwrap().unwrap();
		assert_eq!(value_json(&r), serde_json::json!([]));

		for user in [mine, theirs] {
			std::fs::remove_dir_all(crate::config::data_dir().join("conversations").join(user))
				.ok();
		}
	}

	// ── A message key standing on its own (`view::ReplyView`) ────────

	/// **A message key is an address in the caller's own logs** — the shape a
	/// reply bar wears (`view::node_view`), asked by the card a `/x/{key}` link
	/// renders inside another record. Another member's chat is not here to
	/// find, and a key nothing draws is `gone` — the same shape a deleted
	/// target wears — never an error about whether it exists.
	#[test]
	fn a_message_key_is_found_only_in_the_callers_own_chats() {
		common::test_env::own_home();
		let (mine, theirs) = ("socket_message_mine", "socket_message_theirs");
		let id = crate::conversation::u32_to_proquint(0x5EA4C0E0);
		// A four-quint key, the shape a link carries and `is_node_key` reads.
		let key = "babab_babab_babab_babab";
		for user in [mine, theirs] {
			let _ = std::fs::remove_dir_all(
				crate::config::data_dir().join("conversations").join(user),
			);
		}
		let mut tree = ConversationTree::new(id.clone(), Default::default());
		let node = tree.add_node(None, crate::types::Message::user("the lake photo please"));
		tree.nodes[node].key = key.to_string();
		tree.nodes[node].author = mine.to_string();
		tree.set_head(Some(node));
		crate::conversation::save_conversation(None, mine, &mut tree).unwrap();

		let turns = Turns::new();
		let r = ask_none(msg(&format!("messages/{key}")), &turns, mine)
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v["node"], serde_json::json!(key));
		assert_eq!(v["gone"], serde_json::json!(false));
		assert_eq!(v["author"], serde_json::json!(mine));
		assert!(v["preview"].as_str().unwrap().contains("lake"));

		// Theirs is theirs: the key is not in their folder, so it is nobody's
		// message here — `gone`, and no word about whose it is.
		let r = ask_none(msg(&format!("messages/{key}")), &turns, theirs)
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v["gone"], serde_json::json!(true));
		assert!(v["author"].is_null());

		// A well-formed key nothing mints is gone too, not an error.
		let r = ask_none(msg("messages/babab_babab_babab_babaz"), &turns, mine)
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r)["gone"], serde_json::json!(true));
		// …and a resource that is no node key's shape is refused.
		assert!(ask_none(msg("messages/nope"), &turns, mine).is_err());

		for user in [mine, theirs] {
			std::fs::remove_dir_all(crate::config::data_dir().join("conversations").join(user))
				.ok();
		}
	}

	// ── The read that returns a page of a long chat (recon §5 item 1) ─────

	/// The read under test: `conversations/<id>` with `value` as given — `None`
	/// is today's whole view.
	fn read(id: &str, value: Option<&str>) -> SocketMessage {
		SocketMessage {
			resource: format!("conversations/{id}"),
			value: value.map(str::to_string),
			..Default::default()
		}
	}

	/// The optional value as the wire spells it: `{"around": …, "limit": …}`.
	fn around(key: &str, limit: i64) -> String {
		serde_json::json!({ "around": key, "limit": limit }).to_string()
	}

	/// The tail read's value as the wire spells it: `{"limit": …}`, no `around`.
	fn tail(limit: i64) -> String { serde_json::json!({ "limit": limit }).to_string() }

	/// The since read's value as the wire spells it: `{"since": …, "limit": …}`.
	fn since(mark: &str, limit: i64) -> String {
		serde_json::json!({ "since": mark, "limit": limit }).to_string()
	}

	/// A chat of `turns` questions, each answered, saved where
	/// `load_conversation` reads it — the fixture the search cell already uses.
	/// Returns the displayed messages' node keys in order, so a cell can name an
	/// address without a second lookup.
	fn save_chat(user: &str, id: &str, turns: usize) -> Vec<String> {
		sweep(user);
		let mut tree = ConversationTree::new(id.to_string(), Default::default());
		let mut parent = None;
		let mut keys = Vec::new();
		for i in 0..turns {
			let u = tree.add_node(parent, crate::types::Message::user(format!("question {i}")));
			tree.nodes[u].author = user.to_string();
			keys.push(tree.nodes[u].key.clone());
			let a = tree.add_node(
				Some(u),
				crate::types::Message::assistant(Some(format!("answer {i}"))),
			);
			tree.nodes[a].author = user.to_string();
			keys.push(tree.nodes[a].key.clone());
			parent = Some(a);
		}
		crate::conversation::save_conversation(None, user, &mut tree).unwrap();
		keys
	}

	/// The conversation files a cell wrote, gone again — the search cell's own
	/// cleanup, so a rerun starts from nothing.
	fn sweep(user: &str) {
		// This process's own home, emptied, before the first `data_dir` write:
		// every caller follows with a save (`save_chat`) or a read of the files
		// it just wrote, and one process per test under nextest means a home
		// per test. The cells that build a path before this runs take their own
		// ([`search_finds_the_members_own_words_and_nobody_elses`],
		// [`a_rewrite_of_the_same_size_and_mtime_is_never_served_from_the_memo`]).
		common::test_env::own_home();
		std::fs::remove_dir_all(crate::config::data_dir().join("conversations").join(user))
			.ok();
	}

	/// The next ping for `resource` on the process-wide channel, or a panic. A
	/// sibling test's ping lands on the same sender (`crate::sync_contract::pings`),
	/// so the resource under test is what tells them apart.
	fn wait_room(
		rx: &mut tokio::sync::broadcast::Receiver<ResourceMessage>,
		resource: &str,
	) -> ResourceMessage {
		for _ in 0..200 {
			while let Ok(m) = rx.try_recv() {
				if m.message.resource == resource {
					return m;
				}
			}
			std::thread::sleep(std::time::Duration::from_millis(5));
		}
		panic!("no ping for {resource}");
	}

	/// The words of a page, in order.
	fn said(v: &Value) -> Vec<&str> {
		v["messages"]
			.as_array()
			.expect("a page is a list")
			.iter()
			.map(|m| m["content"].as_str().unwrap_or_default())
			.collect()
	}

	/// **The compatibility promise**: a read with no value is the whole view it
	/// always was — byte for byte — with the three new fields saying honestly
	/// that this read *is* the whole history: nothing above it, nothing below.
	#[test]
	fn a_read_with_no_value_is_the_whole_view() {
		let user = "socket_window_whole";
		let id = crate::conversation::u32_to_proquint(0x1A11_C0DE);
		save_chat(user, &id, 4);
		let turns = Turns::new();

		let r = ask_none(read(&id, None), &turns, user).unwrap().unwrap();
		let v = value_json(&r);
		// The very bytes `transcript` folds in one read of the tree.
		let tree = load_conversation(user, &id).unwrap();
		assert_eq!(
			v,
			serde_json::to_value(view::transcript(&tree, None)).unwrap(),
			"a value that isn't one changes nothing"
		);
		assert_eq!(v["messages"].as_array().map(Vec::len), Some(8));
		assert!(v.get("before").is_none(), "nothing above the whole read");
		assert_eq!(v["has_before"], serde_json::json!(false));
		assert_eq!(v["has_after"], serde_json::json!(false));
		sweep(user);
	}

	/// **The tail read**: `{"limit": n}` with no `around` is the **newest `n`**
	/// displayed messages of the read, in order — never a centred page clamped at
	/// the end — with `before` the message just above the page and the two edges
	/// saying it holds the tail (`view::transcript_tail_window`).
	#[test]
	fn a_tail_read_is_the_newest_messages_in_order() {
		let user = "socket_tail_newest";
		let id = crate::conversation::u32_to_proquint(0x1A21_C0DE);
		save_chat(user, &id, 6);
		let turns = Turns::new();

		let r = ask_none(read(&id, Some(&tail(4))), &turns, user)
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(said(&v), [
			"question 4",
			"answer 4",
			"question 5",
			"answer 5"
		]);
		assert_eq!(
			v["before"]["content"],
			serde_json::json!("answer 3"),
			"the message above the page"
		);
		assert_eq!(v["has_before"], serde_json::json!(true));
		assert_eq!(
			v["has_after"],
			serde_json::json!(false),
			"a tail page holds the tail"
		);
		assert!(v["pending"].is_null(), "no turn runs");
		sweep(user);
	}

	/// **The since read**: `{"since": <node key>}` asks for the displayed
	/// messages **after** that read mark and nothing before it — the read a
	/// notification bubble makes, so it can never show already-read words
	/// (`view::transcript_since_window`). A mark at the newest message answers
	/// an empty read: nothing new to show.
	#[test]
	fn a_since_read_answers_only_what_is_new() {
		let user = "socket_since_new";
		let id = crate::conversation::u32_to_proquint(0x1A31_C0DE);
		let keys = save_chat(user, &id, 6); // q0 a0 q1 a1 … q5 a5
		let turns = Turns::new();
		// The mark "answer 1" is keys[3]: the eight messages after it are new.
		let v = value_json(
			&ask_none(read(&id, Some(&since(&keys[3], 12))), &turns, user)
				.unwrap()
				.unwrap(),
		);
		assert_eq!(said(&v), [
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
			v["messages"]
				.as_array()
				.unwrap()
				.iter()
				.all(|m| m["node"] != serde_json::json!(keys[3])),
			"never the line the mark stands on"
		);
		assert_eq!(v["before"]["content"], serde_json::json!("answer 1"));
		assert_eq!(v["has_after"], serde_json::json!(false));
		assert!(v["pending"].is_null(), "no turn runs");

		// A mark at the newest message: nothing new, an empty read.
		let whole = value_json(&ask_none(read(&id, None), &turns, user).unwrap().unwrap());
		let head = whole["messages"].as_array().unwrap().last().unwrap()["node"]
			.as_str()
			.unwrap()
			.to_owned();
		let v = value_json(
			&ask_none(read(&id, Some(&since(&head, 8))), &turns, user)
				.unwrap()
				.unwrap(),
		);
		assert_eq!(said(&v), Vec::<&str>::new(), "nothing said after the head");
		sweep(user);
	}

	/// **A value that is not this shape is still the whole view** — the
	/// compatibility promise `around`/`limit` already keep, kept for `since` too:
	/// a wrong-typed mark, an unreadable `limit`, an empty object, and a value
	/// that is no JSON at all.
	#[test]
	fn a_since_value_that_is_no_shape_is_the_whole_view() {
		let user = "socket_since_bad";
		let id = crate::conversation::u32_to_proquint(0x1A32_C0DE);
		save_chat(user, &id, 4);
		let turns = Turns::new();
		let whole = value_json(&ask_none(read(&id, None), &turns, user).unwrap().unwrap());
		for bad in [
			r#"{"since": 12}"#,
			r#"{"since": "…", "limit": "4"}"#,
			"{}",
			"not json",
		] {
			let v = value_json(
				&ask_none(read(&id, Some(bad)), &turns, user)
					.unwrap()
					.unwrap(),
			);
			assert_eq!(v, whole, "{bad} is today's whole view");
		}
		sweep(user);
	}

	/// **A tail limit past the read is the whole read**, byte for byte: every
	/// message, no `before` and both edges false — the answer a read with no value
	/// gives, which is what makes the tail mode safe for a device that asks for
	/// more than there is.
	#[test]
	fn a_tail_limit_past_the_read_is_the_whole_read() {
		let user = "socket_tail_whole";
		let id = crate::conversation::u32_to_proquint(0x1A22_C0DE);
		save_chat(user, &id, 6); // twelve displayed messages
		let turns = Turns::new();
		let whole = value_json(&ask_none(read(&id, None), &turns, user).unwrap().unwrap());
		assert_eq!(whole["messages"].as_array().map(Vec::len), Some(12));

		for n in [12, 50] {
			let v = value_json(
				&ask_none(read(&id, Some(&tail(n))), &turns, user)
					.unwrap()
					.unwrap(),
			);
			assert_eq!(v, whole, "a limit of {n} is the whole read");
		}
		assert_eq!(whole["has_before"], serde_json::json!(false));
		assert_eq!(whole["has_after"], serde_json::json!(false));
		sweep(user);
	}

	/// **A tail page rides the turn and takes the whole view's cut**: `pending` is
	/// carried — the page holds the tail — and `messages` stop at the same node the
	/// whole view's do (the node the turn continues from), so no node is ever in
	/// both and the saved messages below the cut do not leak into the page.
	#[test]
	fn a_tail_page_rides_the_turn_and_takes_the_same_cut() {
		let user = "socket_tail_turn";
		let id = crate::conversation::u32_to_proquint(0x1A23_C0DE);
		let keys = save_chat(user, &id, 3);
		let anchor = keys[3].clone(); // "answer 1": a cut with history below it
		let turns = Turns::new();
		let turn = turns
			.start(user, &id, Some(anchor), "zzzzz".into(), "Lyra")
			.unwrap();
		turn.note("half an answer");

		let whole = value_json(&ask_none(read(&id, None), &turns, user).unwrap().unwrap());
		let v = value_json(
			&ask_none(read(&id, Some(&tail(3))), &turns, user)
				.unwrap()
				.unwrap(),
		);
		assert_eq!(said(&whole), [
			"question 0",
			"answer 0",
			"question 1",
			"answer 1",
			// The person's message that landed above the cut stays
			// (`view::path_under_turn`), and the turn's own words do not.
			"question 2"
		]);
		assert_eq!(
			said(&v),
			["question 1", "answer 1", "question 2"],
			"the tail page takes the same cut"
		);
		assert_eq!(
			v["pending"]["content"],
			serde_json::json!("half an answer"),
			"the tail carries the turn"
		);
		assert_eq!(v["pending"]["node"], serde_json::json!("zzzzz"));
		assert!(
			v["messages"]
				.as_array()
				.unwrap()
				.iter()
				.all(|m| m["node"] != serde_json::json!("zzzzz")),
			"no node twice: the turn's own is never in the page too"
		);
		sweep(user);
	}

	/// **A tail page never splits an assistant run**: a run is one displayed
	/// message however many nodes it took, so a chat whose newest message is the
	/// second node of a run still gets the whole run in a page of one — counted as
	/// one (`view::span_at`).
	#[test]
	fn a_tail_page_never_splits_an_assistant_run() {
		let user = "socket_tail_run";
		let id = crate::conversation::u32_to_proquint(0x1A24_C0DE);
		sweep(user);
		let mut tree = ConversationTree::new(id.clone(), Default::default());
		let q = tree.add_node(None, crate::types::Message::user("look at this"));
		tree.nodes[q].author = user.into();
		let a1 = tree.add_node(
			Some(q),
			crate::types::Message::assistant(Some("let me check\n".into())),
		);
		tree.nodes[a1].author = user.into();
		let a2 = tree.add_node(
			Some(a1),
			crate::types::Message::assistant(Some("the lake.".into())),
		);
		tree.nodes[a2].author = user.into();
		let newest = tree.nodes[a2].key.clone();
		crate::conversation::save_conversation(None, user, &mut tree).unwrap();

		let turns = Turns::new();
		let v = value_json(
			&ask_none(read(&id, Some(&tail(1))), &turns, user)
				.unwrap()
				.unwrap(),
		);
		assert_eq!(
			v["messages"].as_array().map(Vec::len),
			Some(1),
			"the run is one message: {:?}",
			said(&v)
		);
		assert_eq!(
			said(&v),
			["let me check\nthe lake."],
			"both nodes' words, one message"
		);
		assert_eq!(
			v["messages"][0]["node"],
			serde_json::json!(newest),
			"keyed by its last node"
		);
		assert_eq!(v["before"]["content"], serde_json::json!("look at this"));
		assert_eq!(v["has_before"], serde_json::json!(false));
		assert_eq!(v["has_after"], serde_json::json!(false));
		sweep(user);
	}

	/// **`around` still wins, and a zero `limit` is a page of one**: both fields
	/// together are today's centred page, unchanged, and `{"limit": 0}` reads as
	/// the newest message alone — the page always holds one, exactly as a centred
	/// page's zero reads as its anchor alone.
	#[test]
	fn around_still_wins_and_a_zero_limit_is_a_page_of_one() {
		let user = "socket_tail_zero";
		let id = crate::conversation::u32_to_proquint(0x1A25_C0DE);
		let keys = save_chat(user, &id, 6);
		let turns = Turns::new();

		let centred = value_json(
			&ask_none(read(&id, Some(&around(&keys[6], 4))), &turns, user)
				.unwrap()
				.unwrap(),
		);
		assert_eq!(said(&centred), [
			"question 2",
			"answer 2",
			"question 3",
			"answer 3"
		]);
		assert_eq!(centred["before"]["content"], serde_json::json!("answer 1"));
		assert_eq!(centred["has_before"], serde_json::json!(true));
		assert_eq!(centred["has_after"], serde_json::json!(true));

		let one = value_json(
			&ask_none(read(&id, Some(&tail(0))), &turns, user)
				.unwrap()
				.unwrap(),
		);
		assert_eq!(said(&one), ["answer 5"], "the newest message");
		assert_eq!(one["before"]["content"], serde_json::json!("question 5"));
		assert_eq!(one["has_before"], serde_json::json!(true));
		assert_eq!(one["has_after"], serde_json::json!(false));
		sweep(user);
	}

	/// **A value that has no `around` and no whole-number `limit` is the whole
	/// view**, exactly as an unreadable value is today: a keyless value, a string
	/// or a fraction for `limit`.
	#[test]
	fn a_limit_that_is_no_whole_number_is_the_whole_view() {
		let user = "socket_tail_bad";
		let id = crate::conversation::u32_to_proquint(0x1A26_C0DE);
		save_chat(user, &id, 3);
		let turns = Turns::new();
		let whole = value_json(&ask_none(read(&id, None), &turns, user).unwrap().unwrap());

		for bad in [
			"{}",
			"{\"limit\": \"4\"}",
			"{\"limit\": 1.5}",
			"{\"around\": null}",
		] {
			let r = ask_none(read(&id, Some(bad)), &turns, user)
				.unwrap()
				.unwrap();
			assert_eq!(value_json(&r), whole, "{bad} is the whole view");
		}
		sweep(user);
	}

	/// **A page in the middle of the history**: `around` lands on the anchor's own
	/// message, the limit bounds it, both edges are true, and `before` is the
	/// displayed message just above the page — the neighbour a day label and a
	/// burst clock need (`view::Window`).
	#[test]
	fn a_read_around_a_middle_message_is_bounded_and_edged() {
		let user = "socket_window_mid";
		let id = crate::conversation::u32_to_proquint(0x1A12_C0DE);
		let keys = save_chat(user, &id, 6);
		let anchor = keys[6].clone(); // "question 3"
		let turns = Turns::new();

		let r = ask_none(read(&id, Some(&around(&anchor, 4))), &turns, user)
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(said(&v), [
			"question 2",
			"answer 2",
			"question 3",
			"answer 3"
		]);
		assert!(
			v["messages"]
				.as_array()
				.unwrap()
				.iter()
				.any(|m| m["node"] == serde_json::json!(anchor)),
			"the anchor's own message is in its page"
		);
		assert_eq!(v["has_before"], serde_json::json!(true));
		assert_eq!(v["has_after"], serde_json::json!(true));
		assert_eq!(
			v["before"]["content"],
			serde_json::json!("answer 1"),
			"the message above the page"
		);
		assert!(v["pending"].is_null(), "no turn runs");
		sweep(user);
	}

	/// **A page at the tail carries the running turn**: `has_after` is false, and
	/// the turn's `pending` rides exactly as the whole view's does — the page and
	/// the tail agree about a running turn because `upto` is the same cut.
	#[test]
	fn a_read_at_the_tail_carries_the_running_turn() {
		let user = "socket_window_tail";
		let id = crate::conversation::u32_to_proquint(0x1A13_C0DE);
		let keys = save_chat(user, &id, 3);
		let head = keys[5].clone(); // "answer 2", the newest message
		let turns = Turns::new();
		let turn = turns
			.start(user, &id, Some(head.clone()), "zzzzz".into(), "Lyra")
			.unwrap();
		turn.note("half an answer");

		let r = ask_none(read(&id, Some(&around(&head, 3))), &turns, user)
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(
			v["has_after"],
			serde_json::json!(false),
			"the page holds the tail"
		);
		assert_eq!(v["pending"]["content"], serde_json::json!("half an answer"));
		assert_eq!(v["pending"]["node"], serde_json::json!("zzzzz"));
		sweep(user);
	}

	/// **A page in old history carries no turn**: the page is the old page and
	/// `pending` is null even while a turn runs, because the turn's ~4/s pings
	/// must not drag a reader parked in old history to the bottom.
	#[test]
	fn a_read_in_old_history_carries_no_turn() {
		let user = "socket_window_old";
		let id = crate::conversation::u32_to_proquint(0x1A14_C0DE);
		let keys = save_chat(user, &id, 3);
		let old = keys[0].clone(); // "question 0"
		let head = keys[5].clone();
		let turns = Turns::new();
		let turn = turns
			.start(user, &id, Some(head), "zzzzz".into(), "Lyra")
			.unwrap();
		turn.note("half an answer");

		let r = ask_none(read(&id, Some(&around(&old, 2))), &turns, user)
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(said(&v), ["question 0", "answer 0"], "the old page");
		assert_eq!(
			v["has_after"],
			serde_json::json!(true),
			"the path goes on below"
		);
		assert!(
			v["pending"].is_null(),
			"a running turn must not ride a page of old history"
		);
		sweep(user);
	}

	/// **A key that is not on the read fails loudly, never silently the tail**: a
	/// loadable conversation whose `around` names no drawn message is an `Err`
	/// whose sentence names the key, so a device knows the address is dead.
	#[test]
	fn a_read_around_a_key_not_on_the_read_is_refused() {
		let user = "socket_window_gone";
		let id = crate::conversation::u32_to_proquint(0x1A15_C0DE);
		save_chat(user, &id, 2);
		let turns = Turns::new();

		let key = "zzzzz_zzzzz";
		let err = ask_none(read(&id, Some(&around(key, 4))), &turns, user).unwrap_err();
		assert!(err.contains(key), "the sentence names the key: {err}");
		sweep(user);
	}

	/// **An unreadable value is the whole view, not an error** — the `search`
	/// precedent: a value that isn't one is the default. A missing `around`,
	/// a wrong type, a value that is not JSON at all.
	#[test]
	fn an_unreadable_value_is_the_whole_view() {
		let user = "socket_window_bad";
		let id = crate::conversation::u32_to_proquint(0x1A16_C0DE);
		save_chat(user, &id, 3);
		let turns = Turns::new();
		let whole = value_json(&ask_none(read(&id, None), &turns, user).unwrap().unwrap());

		for bad in ["", "not json", "[]", "{\"around\": 12}", "{}"] {
			let r = ask_none(read(&id, Some(bad)), &turns, user)
				.unwrap()
				.unwrap();
			assert_eq!(value_json(&r), whole, "{bad:?} is the whole view");
		}
		sweep(user);
	}

	/// **A page's reply bar resolves against the whole read, not the page**: a
	/// message in the page whose `reply_to` names a message outside the page still
	/// reads `gone: false`, because `gone` is path membership
	/// (`view::ReplyView`), never page membership.
	#[test]
	fn a_pages_reply_bar_resolves_against_the_whole_read() {
		let user = "socket_window_reply";
		let id = crate::conversation::u32_to_proquint(0x1A17_C0DE);
		sweep(user);
		let mut tree = ConversationTree::new(id.clone(), Default::default());
		let q = tree.add_node(None, crate::types::Message::user("which lake photo?"));
		tree.nodes[q].author = user.into();
		let target = tree.nodes[q].key.clone();
		let mut parent = q;
		for i in 0..4 {
			let u = tree.add_node(
				Some(parent),
				crate::types::Message::user(format!("aside {i}")),
			);
			tree.nodes[u].author = user.into();
			let a = tree.add_node(
				Some(u),
				crate::types::Message::assistant(Some(format!("sure {i}"))),
			);
			tree.nodes[a].author = user.into();
			parent = a;
		}
		let reply = tree.add_node(Some(parent), crate::types::Message {
			reply_to: Some(target.clone()),
			..crate::types::Message::user("yes, that one")
		});
		tree.nodes[reply].author = user.into();
		let reply_key = tree.nodes[reply].key.clone();
		crate::conversation::save_conversation(None, user, &mut tree).unwrap();

		let turns = Turns::new();
		let r = ask_none(read(&id, Some(&around(&reply_key, 2))), &turns, user)
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert!(
			v["messages"]
				.as_array()
				.unwrap()
				.iter()
				.all(|m| m["node"] != serde_json::json!(target)),
			"the target is pages above this one: {:?}",
			said(&v)
		);
		let bar = v["messages"]
			.as_array()
			.unwrap()
			.iter()
			.find(|m| m["node"] == serde_json::json!(reply_key))
			.expect("the anchor's own message")["reply"]
			.clone();
		assert_eq!(
			bar["gone"],
			serde_json::json!(false),
			"the address is on the whole read, not this page"
		);
		assert_eq!(bar["node"], serde_json::json!(target));
		assert!(bar["preview"].is_string(), "and it still resolves");
		sweep(user);
	}

	/// **A window ask never leaks whether a room exists**: both privacy paths —
	/// a minted id nobody saved, and a file whose room line does not name the
	/// asking member — answer the empty transcript whether or not `around` was
	/// given, with `before: null` and both edges false, never an error.
	#[test]
	fn a_window_ask_never_leaks_whether_a_room_exists() {
		let turns = Turns::new();

		// A minted id nobody has saved: the empty transcript, around or not.
		let unsaved = crate::conversation::u32_to_proquint(0x1A18_C0DE);
		let bare = value_json(
			&ask_none(read(&unsaved, None), &turns, "socket_window_stranger")
				.unwrap()
				.unwrap(),
		);
		let asked = value_json(
			&ask_none(
				read(&unsaved, Some(&around("babab_dabab", 4))),
				&turns,
				"socket_window_stranger",
			)
			.unwrap()
			.unwrap(),
		);
		assert_eq!(asked, bare, "`around` changes nothing here");
		assert_eq!(asked["messages"], serde_json::json!([]));
		assert!(asked.get("before").is_none());
		assert_eq!(asked["has_before"], serde_json::json!(false));
		assert_eq!(asked["has_after"], serde_json::json!(false));
		assert_eq!(
			value_json(
				&ask_none(
					read(&unsaved, Some(&tail(4))),
					&turns,
					"socket_window_stranger"
				)
				.unwrap()
				.unwrap()
			),
			bare,
			"and a tail ask reads the same empty transcript"
		);

		// A file that exists for this member but whose room line names somebody
		// else: the same empty answer, and never a word about the room.
		let user = "socket_window_stranger";
		let id = crate::conversation::u32_to_proquint(0x1A19_C0DE);
		sweep(user);
		let mut tree = ConversationTree::new(id.clone(), Default::default());
		tree.metrics.members = Some(vec!["anna".into(), "carol".into()]);
		let node = tree.add_node(None, crate::types::Message::user("a room they are not in"));
		tree.nodes[node].author = "anna".into();
		crate::conversation::save_conversation(None, user, &mut tree).unwrap();
		let asked = ask_none(read(&id, Some(&around("babab_dabab", 4))), &turns, user)
			.unwrap()
			.unwrap();
		assert_eq!(
			value_json(&asked)["messages"],
			serde_json::json!([]),
			"a non-member's window read is the empty transcript"
		);
		sweep(user);
	}

	// ── What a sidebar fetch costs (recon §3 R2, §4) ─────────────────────

	/// A box with a log of its own: a scratch spine and the writer over it —
	/// `ends.rs::boxed`'s shape, under this module's own fixture names, so a
	/// cell can drive the real fetch path (`socket.rs::dispatch`). The folder
	/// comes back so it lives as long as the test does.
	fn boxed(name: &str) -> (spine::Writer, common::test_env::TmpDir) {
		let dir = common::test_env::TmpDir::new("tavla_socket", name);
		let spine = std::sync::Arc::new(std::sync::RwLock::new(std::sync::Arc::new(
			spine::boot_at(&dir.join("tavla.spine.redb")),
		)));
		(spine::Writer::new(spine, "box".into()), dir)
	}

	/// The sidebar's fetch, as `dispatch` answers it: a row per conversation
	/// of `user`, off the log when the box has one and off the files when it
	/// does not (`socket.rs::dispatch`).
	fn sidebar(user: &str, writer: Option<&spine::Writer>) -> Value {
		let turns = Turns::new();
		let r = dispatch(msg("conversations"), &turns, user, writer)
			.unwrap()
			.expect("the sidebar is answered");
		value_json(&r)
	}

	/// **A fetch keeps the fold until the log moves** (recon §3 R2): the fold is
	/// the drawer's cost, and two fetches with no commit between them take one.
	/// The count is the pin — identical rows would prove nothing, since a stale
	/// fold holds the old row.
	#[test]
	fn a_sidebar_fetch_folds_the_log_once_until_a_save_moves_it() {
		common::test_env::own_home();
		let user = "socket_fold_user";
		let id = crate::conversation::u32_to_proquint(0x3EED_0001);
		sweep(user);
		let (writer, _dir) = boxed("fold_save");

		let mut tree = ConversationTree::new(id.clone(), Default::default());
		let ask = tree.add_node(None, crate::types::Message::user("the lake photo please"));
		tree.nodes[ask].author = user.to_string();
		tree.set_head(Some(ask));
		crate::conversation::save_conversation(Some(&writer), user, &mut tree).unwrap();

		spine::folds_reset();
		let first = sidebar(user, Some(&writer));
		let again = sidebar(user, Some(&writer));
		assert_eq!(first, again, "two fetches, one answer");
		assert_eq!(
			spine::folds_taken(),
			1,
			"the second fetch read the fold the first took — one fold, two fetches"
		);

		// A commit is a new version of the log: the next fetch folds again and
		// answers it. The row is the *fold's* tree wherever the log holds the
		// conversation (`view::summary`), so a memo that missed the commit would
		// answer the ask and no answer.
		let answer = tree.add_node(
			Some(ask),
			crate::types::Message::assistant(Some("here it is".to_string())),
		);
		tree.nodes[answer].author = "box".to_string();
		tree.set_head(Some(answer));
		crate::conversation::save_conversation(Some(&writer), user, &mut tree).unwrap();

		let moved = sidebar(user, Some(&writer));
		assert_eq!(spine::folds_taken(), 2, "the log moved, so the fold did");
		assert_eq!(
			moved[0]["last"]["preview"],
			serde_json::json!("here it is"),
			"the commit is in the very next fetch's row: {moved}"
		);
		sweep(user);
	}

	/// **A room's word and a member's watermark are commits too**, and the very
	/// next fetch answers them. The dot is the pin that cannot come off a file:
	/// a watermark never reaches one (`spine::Owned::seen`), so a memo that did
	/// not see `/seen`'s commit would show the row still unread — which is what
	/// `ends.rs::post_seen` pings this resource on a *read* for.
	#[test]
	fn a_room_and_a_seen_mark_land_in_the_next_fetch_not_in_the_memo() {
		let user = "socket_memo_room";
		let id = crate::conversation::u32_to_proquint(0x3EED_0002);
		sweep(user);
		let (writer, _dir) = boxed("memo_room");

		let mut tree = ConversationTree::new(id.clone(), Default::default());
		let ask = tree.add_node(None, crate::types::Message::user("the lake photo please"));
		tree.nodes[ask].author = user.to_string();
		let answer = tree.add_node(
			Some(ask),
			crate::types::Message::assistant(Some("here it is".to_string())),
		);
		tree.nodes[answer].author = "box".to_string();
		tree.set_head(Some(answer));
		tree.metrics.members = Some(vec![user.to_string(), "bob".to_string()]);
		tree.metrics.assistant = Some(true);
		crate::conversation::save_conversation(Some(&writer), user, &mut tree).unwrap();

		spine::folds_reset();
		let before = sidebar(user, Some(&writer));
		assert!(
			before[0]["members"]
				.as_array()
				.expect("a room's people")
				.iter()
				.any(|m| m == "bob"),
			"the room's other person is in the row: {before}"
		);
		assert_eq!(
			before[0]["unread"],
			serde_json::json!(true),
			"an answer nobody has read is the dot"
		);
		assert_eq!(before, sidebar(user, Some(&writer)));
		assert_eq!(spine::folds_taken(), 1, "still one fold");

		// `/seen` at the head: a fact, and the dot the next fetch answers is the
		// fold's — so the memo has to have seen the commit to clear it.
		let held = load_conversation(user, &id).unwrap();
		let head = held.metrics.head.clone().expect("a head after a save");
		assert!(spine::mark_seen(Some(&writer), user, &id, &head).unwrap());
		let after = sidebar(user, Some(&writer));
		assert_eq!(spine::folds_taken(), 2, "the watermark moved the log");
		assert_eq!(
			after[0]["unread"],
			serde_json::json!(false),
			"the mark is what a fetch reads: {after}"
		);
		sweep(user);
	}

	/// **A room's ping is for every member; the wake is for the ones behind**
	/// (`docs/tavla.md` §2/§6). The audience on the wire is the room itself —
	/// the writer's own device and a caught-up member alike must fetch, or a
	/// ghost never dies and a second tab never moves — and `caught_up` names the
	/// members [`view::due`] left out, the ones `common::push::news` drops before
	/// the wake resolves. The ping channel is the pin, because the names on the
	/// wire are the whole answer.
	#[test]
	fn a_room_ping_is_for_every_member_and_names_the_caught_up() {
		common::test_env::own_home();
		let user = "socket_due_anna";
		let other = "socket_due_bo";
		let id = crate::conversation::u32_to_proquint(0x3EED_0004);
		sweep(user);
		sweep(other);
		let (writer, _dir) = boxed("due_audience");

		let mut tree = ConversationTree::new(id.clone(), Default::default());
		let ask = tree.add_node(None, crate::types::Message::user("the lake photo please"));
		tree.nodes[ask].author = user.to_string();
		tree.set_head(Some(ask));
		tree.metrics.members = Some(vec![user.to_string(), other.to_string()]);
		tree.metrics.assistant = Some(true);
		crate::conversation::save_conversation(Some(&writer), user, &mut tree).unwrap();

		// `pings()` installs this process's sender (once); a sibling test's ping
		// lands on the same channel, so the one under test is told apart by its
		// resource.
		let room = format!("conversations/{id}");
		let mut rx = crate::sync_contract::pings();
		let head = load_conversation(user, &id).unwrap().metrics.head.unwrap();
		assert!(spine::mark_seen(Some(&writer), user, &id, &head).unwrap());
		while rx.try_recv().is_ok() {}

		// The writer has read their own line: their socket still hears the save,
		// and their wake is the one that is skipped.
		ping_room(Some(&writer), &id, user, &room, Some("box"));
		let mut heard = wait_room(&mut rx, &room);
		assert_eq!(
			heard.users.take().unwrap(),
			HashSet::from([user.to_string(), other.to_string()]),
			"every member is on the wire"
		);
		assert_eq!(
			heard.caught_up,
			HashSet::from([user.to_string()]),
			"and the member who has read it is named for the wake to skip"
		);

		// Both caught up: the socket ping still goes out for both, and both are
		// caught up — so the wake resolves to nobody, but the leg runs on.
		assert!(spine::mark_seen(Some(&writer), other, &id, &head).unwrap());
		while rx.try_recv().is_ok() {}
		ping_room(Some(&writer), &id, user, &room, Some("box"));
		let mut heard = wait_room(&mut rx, &room);
		assert_eq!(
			heard.users.take().unwrap(),
			HashSet::from([user.to_string(), other.to_string()]),
			"the socket leg never goes dark"
		);
		assert_eq!(
			heard.caught_up,
			HashSet::from([user.to_string(), other.to_string()]),
			"and a room nobody is behind wakes nobody"
		);
		sweep(user);
		sweep(other);
	}

	/// **The honest miss**: a box with no log has no folded answer to keep. The
	/// file list is the view (`socket.rs::dispatch`'s own comment), before and
	/// after the memo — and nothing folds behind a fetch, because there is
	/// nothing to fold.
	#[test]
	fn a_box_with_no_log_still_reads_the_files_it_always_did() {
		let user = "socket_memo_keyless";
		let id = crate::conversation::u32_to_proquint(0x3EED_0003);
		sweep(user);
		let mut tree = ConversationTree::new(id.clone(), Default::default());
		let node = tree.add_node(None, crate::types::Message::user("no log here"));
		tree.nodes[node].author = user.to_string();
		crate::conversation::save_conversation(None, user, &mut tree).unwrap();

		spine::folds_reset();
		let rows = sidebar(user, None);
		assert_eq!(
			rows.as_array().map(Vec::len),
			Some(1),
			"the file is the view"
		);
		assert!(
			rows[0]["members"]
				.as_array()
				.expect("the member's own row")
				.iter()
				.any(|m| m == user),
			"§1's special case, read off the file"
		);
		assert_eq!(rows[0]["last"]["preview"], serde_json::json!("no log here"));
		assert_eq!(spine::folds_taken(), 0, "a box with no log folds nothing");
		sweep(user);
	}

	/// **A fetch that changes nothing parses nothing** (recon §3 R2's second
	/// half): the read is per fetch — a file has to be read to know it is the
	/// one already parsed — and the parse is per file version.
	#[test]
	fn a_sidebar_fetch_parses_a_file_once_while_its_bytes_stand_still() {
		let user = "socket_parse_user";
		let id = crate::conversation::u32_to_proquint(0x3EED_0004);
		sweep(user);
		let mut tree = ConversationTree::new(id.clone(), Default::default());
		let node = tree.add_node(None, crate::types::Message::user("the lake photo please"));
		tree.nodes[node].author = user.to_string();
		crate::conversation::save_conversation(None, user, &mut tree).unwrap();

		crate::conversation::parses_reset();
		let first = sidebar(user, None);
		assert_eq!(
			crate::conversation::parses_taken(),
			1,
			"one chat, one parse"
		);
		let again = sidebar(user, None);
		assert_eq!(again, first, "the same row, off the same tree");
		assert_eq!(
			crate::conversation::parses_taken(),
			1,
			"the second fetch read the tree the first parsed"
		);
		sweep(user);
	}

	/// **The guard is the file's bytes, never `(size, mtime)`** (recon §3 R2): a
	/// file rewritten in place with the same length *and* its original mtime is
	/// still a new file, and the fetch answers it. A stat guard would serve the
	/// old chat here — which is why the memo compares content instead
	/// (`manager.rs::PARSED`).
	#[test]
	fn a_rewrite_of_the_same_size_and_mtime_is_never_served_from_the_memo() {
		common::test_env::own_home();
		let user = "socket_parse_rewrite";
		let id = crate::conversation::u32_to_proquint(0x3EED_0005);
		let path = crate::config::data_dir()
			.join("conversations")
			.join(user)
			.join(format!("{id}.md"));
		sweep(user);
		let mut tree = ConversationTree::new(id.clone(), Default::default());
		let node = tree.add_node(None, crate::types::Message::user("the lake photo please"));
		tree.nodes[node].author = user.to_string();
		crate::conversation::save_conversation(None, user, &mut tree).unwrap();

		crate::conversation::parses_reset();
		let before = sidebar(user, None);
		assert_eq!(
			before[0]["last"]["preview"],
			serde_json::json!("the lake photo please")
		);
		let stat = std::fs::metadata(&path).unwrap();
		let (size, mtime) = (stat.len(), stat.modified().unwrap());

		// The same number of bytes, different words — and the clock put back
		// where the first version's was, so `(size, mtime)` cannot tell the two
		// files apart at all.
		let was = std::fs::read_to_string(&path).unwrap();
		let now = was.replace("please", "nowish");
		assert_eq!(now.len(), was.len(), "the same size, exactly");
		assert_ne!(now, was, "and not the same words");
		std::fs::write(&path, &now).unwrap();
		std::fs::File::options()
			.write(true)
			.open(&path)
			.unwrap()
			.set_modified(mtime)
			.unwrap();
		let stat = std::fs::metadata(&path).unwrap();
		assert_eq!(
			stat.len(),
			size,
			"the size a stat guard would read is the same"
		);
		assert_eq!(stat.modified().unwrap(), mtime, "and so is its mtime");

		let after = sidebar(user, None);
		assert!(
			after[0]["last"]["preview"]
				.as_str()
				.unwrap_or_default()
				.contains("nowish"),
			"the fetch answers the file that is there: {after}"
		);
		assert_eq!(
			crate::conversation::parses_taken(),
			2,
			"a changed file is a parse, not a hit"
		);
		sweep(user);
	}
}
