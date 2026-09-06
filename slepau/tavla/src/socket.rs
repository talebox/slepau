//! tavla's `/stream`: resource dispatch only — the loop, reply
//! bookkeeping, ping and broadcast filtering come from `common::socket`.
//!
//! The views, every one scoped to whose token is asking:
//!
//! - `conversations` → `[ { id, title, updated, created, effort, running } ]`,
//!   newest first — the sidebar (its spinners are the `running` flags).
//! - `conversations/<id>` → the transcript (`conversation::view::Transcript`):
//!   `{ seq, messages, pending, … }`, complete at any instant. While a turn
//!   runs, `messages` stop at the node it continues from and `pending`
//!   carries the rest, message-shaped. A well-formed id nobody saved yet is
//!   the empty transcript, not an error — a chat exists once its first send
//!   saves.
//! - `user` → `{ effort }`, the default new chats start at.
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
use common::socket::{
	ResourceMessage, ResourceSender, SocketMessage, SocketOpts, upgrade_socket,
};
use tokio::sync::watch;

use crate::{
	conversation::{
		ConversationTree, is_u32_proquint, list_conversations, load_conversation, view,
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
pub fn ping(user: &str, resource: &str) {
	if let Some(tx) = SENDER.get() {
		let users: HashSet<String> = HashSet::from([user.to_string()]);
		tx.send(ResourceMessage::from((resource, users))).ok();
	}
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
	Extension(rx_shutdown): Extension<watch::Receiver<()>>,
	ConnectInfo(address): ConnectInfo<SocketAddr>,
) -> Response {
	let opts = socket_opts(&user);
	let dispatch_user = user.user.clone();
	let turns = app.turns.clone();
	upgrade_socket(
		ws,
		user.user,
		address,
		app.resource_tx.clone(),
		rx_shutdown,
		opts,
		move |m, _ctx| dispatch(m, &turns, &dispatch_user),
	)
}

/// A conversation id is a path component: refuse anything that isn't one.
pub fn valid_id(id: &str) -> bool {
	!id.is_empty() && id.len() <= 64 && !id.contains(['/', '\\', '.'])
}

/// Resource dispatch: turns a request into a reply, or an error reason.
pub fn dispatch(
	m: SocketMessage,
	turns: &Arc<Turns>,
	user: &str,
) -> Result<Option<SocketMessage>, String> {
	let resource = m.resource.as_str();

	if resource == "conversations" {
		let rows: Vec<view::Summary> = list_conversations(user)
			.iter()
			.map(|t| view::summary(t, turns.is_running(user, &t.id)))
			.collect();
		return Ok(Some((&rows).into()));
	}
	if let Some(id) = resource.strip_prefix("conversations/") {
		if !valid_id(id) {
			return Err("That isn't a conversation id".to_string());
		}
		let tree = match load_conversation(user, id) {
			Ok(tree) => tree,
			// A chat exists once its first send saves; until then a minted
			// id is the empty transcript, never an error.
			Err(e) if e.kind() == std::io::ErrorKind::NotFound && is_u32_proquint(id) => {
				ConversationTree::new(id.to_string(), Default::default())
			},
			Err(_) => return Err(format!("No conversation {id}")),
		};
		let running = turns.get(user, id);
		let transcript = view::transcript(
			&tree,
			running.as_ref().map(|t| (t.anchor.as_deref(), t.pending())),
		);
		return Ok(Some((&transcript).into()));
	}
	if resource == "user" {
		return Ok(Some((&settings::load(user).view()).into()));
	}

	Err(format!("Resource '{resource}' not recognized"))
}

#[cfg(test)]
mod tests {
	use serde_json::Value;

	use super::*;

	fn msg(resource: &str) -> SocketMessage {
		SocketMessage {
			resource: resource.into(),
			..Default::default()
		}
	}

	fn value_json(r: &SocketMessage) -> Value {
		serde_json::from_str(r.value.as_deref().unwrap()).unwrap()
	}

	#[test]
	fn user_answers_and_unknown_is_refused() {
		let turns = Turns::new();
		let r = dispatch(msg("user"), &turns, "anna").unwrap().unwrap();
		assert!(value_json(&r)["effort"].is_string());

		assert!(dispatch(msg("nope"), &turns, "anna").is_err());
		assert!(
			dispatch(msg("turns"), &turns, "anna").is_err(),
			"the turns resource is gone"
		);
		assert!(dispatch(msg("turns/babab_dabab"), &turns, "anna").is_err());
		assert!(dispatch(msg("conversations/../x"), &turns, "anna").is_err());
		// Well-formed shape, invalid proquint letters: still a refusal.
		assert!(dispatch(msg("conversations/zzzzz_zzzzz"), &turns, "anna").is_err());
	}

	#[test]
	fn an_unsaved_minted_id_is_the_empty_transcript() {
		// A chat exists once its first send saves — before that, a device
		// asking about the id it just minted gets an empty view, no error.
		let turns = Turns::new();
		let id = crate::conversation::u32_to_proquint(0xF01D_C0DE);
		let r = dispatch(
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
}
