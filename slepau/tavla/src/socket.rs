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
//!   an error — a chat exists once its first send saves.
//! - `user` → `{ effort, model, assistant }` — the default new chats start
//!   at, the name the box answers *as* (the empty state greets with it), and
//!   the name it answers *to*: the very string its mention parse reads
//!   (`proxy::mentions`), so a device can tell an addressed message from a
//!   plain one without ever seeing a knob key. The web never reads a knob.
//! - `search` → the member's own chats holding a query: an **ask**
//!   (`docs/tavla.md` §3) — `{"q": "…"}` in, `[{id, title, snippet, at}]`
//!   back, at most [`view::SEARCH_LIMIT`] rows.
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
	knobs,
	socket::{ResourceMessage, ResourceSender, SocketMessage, SocketOpts, upgrade_socket},
	utils::LockRecover,
};
use serde::{Deserialize, Serialize};

use crate::{
	conversation::{
		ConversationTree, is_u32_proquint, list_conversations, load_conversation, spine, view,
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
pub fn ping(user: &str, resource: &str) { ping_users([user], resource); }

/// [`ping`] for a set of people in one message — a room's members, or a
/// member's own devices and nobody else's (`docs/tavla.md` §2). Pings carry
/// no value; a ping means "refetch" (`docs/tavla_sync.md`).
pub fn ping_users<'a>(users: impl IntoIterator<Item = &'a str>, resource: &str) {
	if let Some(tx) = SENDER.get() {
		let users: HashSet<String> = users.into_iter().map(str::to_string).collect();
		if users.is_empty() {
			return;
		}
		tx.send(ResourceMessage::from((resource, users))).ok();
	}
}

/// Ping **every member of `conversation`'s room** — the people a durable
/// change is theirs as well as the caller's (`docs/tavla.md` §2/§6). The room
/// comes from the log this box writes to; a box without one, or a
/// conversation it does not hold, falls back to `fallback` alone (the person
/// whose device is asking).
pub fn ping_room(
	writer: Option<&crate::conversation::spine::Writer>,
	conversation: &str,
	fallback: &str,
	resource: &str,
) {
	let Some(writer) = writer else {
		return ping(fallback, resource);
	};
	let guard = writer.spine.rlock();
	let members = guard.fold().members_of(conversation, fallback);
	drop(guard);
	ping_users(members.iter().map(String::as_str), resource);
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
/// fetch that shows a dot has to be able to ask it.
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
		let folded = writer.map(|writer| writer.spine.rlock().fold());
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
		let tree = match load_conversation(user, id) {
			Ok(tree) => tree,
			// A chat exists once its first send saves; until then a minted
			// id is the empty transcript, never an error.
			Err(e) if e.kind() == std::io::ErrorKind::NotFound && is_u32_proquint(id) => {
				ConversationTree::new(id.to_string(), Default::default())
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
		let transcript = view::transcript(
			&tree,
			running.as_ref().map(|t| (anchor.as_deref(), t.pending())),
		);
		return Ok(Some((&transcript).into()));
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

/// The `user` view: the defaults new chats start at, and the box's two names.
#[derive(Debug, Serialize)]
struct UserView {
	effort: String,
	/// The name of the row the `thinking` binding asks, and `assistant.name`
	/// behind it (`docs/tavla.md` §0) — the empty state names the model with
	/// this, so the web never has to know a knob key, let alone an address. The
	/// same name a message carries when the box is the one speaking
	/// (`view::speaker_name`).
	model: String,
	/// **The name the box answers to** (`assistant.name`, `docs/tavla.md` §0):
	/// the string its own mention parse looks for (`proxy::mentions`), and
	/// therefore the one a device needs to pick the composer's door — a room's
	/// plain message takes the plain message door, a mention takes the OpenAI
	/// one. Not the model's display name: `model` above may be a string nobody
	/// can name. Empty is honest — a box with no name cannot be named.
	assistant: String,
}

fn user_view(user: &str) -> UserView {
	UserView {
		effort: settings::load(user).view().effort,
		model: view::assistant_name(),
		assistant: knobs::text("assistant.name"),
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
			model == crate::conversation::view::assistant_name()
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

	/// Search is the member's own files: another member's chats are not there
	/// to find, whichever spelling of the query is asked.
	#[test]
	fn search_finds_the_members_own_words_and_nobody_elses() {
		let (mine, theirs) = ("socket_search_tester", "socket_search_other");
		let id = crate::conversation::u32_to_proquint(0x5EA4C0DE);
		// A dead run may have left these behind, and a save refuses a file it
		// cannot parse (`save_conversation`).
		for user in [mine, theirs] {
			let _ = std::fs::remove_file(
				crate::config::data_dir()
					.join("conversations")
					.join(user)
					.join(format!("{id}.md")),
			);
		}
		let mut tree = ConversationTree::new(id.clone(), Default::default());
		let node = tree.add_node(None, crate::types::Message::user("the lake photo please"));
		tree.nodes[node].author = mine.to_string();
		crate::conversation::save_conversation(None, mine, &mut tree).unwrap();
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
}
