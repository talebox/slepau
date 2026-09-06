//! tavla's `/stream`: resource dispatch only — the loop, reply
//! bookkeeping, ping and broadcast filtering come from `common::socket`.
//!
//! The views, every one scoped to whose token is asking:
//!
//! - `conversations` → `[ { id, title, updated, created, effort, running } ]`,
//!   newest first — the sidebar.
//! - `conversations/<id>` → the transcript (`conversation::view::Transcript`):
//!   the path to the head folded into displayed messages. While a turn runs
//!   it stops at the node the turn continues from and says `running`; the
//!   rest is the live stream (`GET /conversations/<id>/turn`).
//! - `turns` → `[ { conversation, anchor } ]`, what's answering right now.
//! - `turns/<id>` → the running turn's log so far (`turns::Snapshot`:
//!   `{ events, next, done }`); `{ events: [], next: 0, done: true }` when
//!   nothing is answering there.
//! - `user` → `{ effort }`, the default new chats start at.
//!
//! The pings — `conversations`, `conversations/<id>` on every save, `turns`
//! when one starts or ends, `user` when the default changes — are sent
//! through [`ping`], scoped to the one user they concern. A running turn's
//! events ride the same socket through [`broadcast`]: one `turns/<id>`
//! message per event, `{ i, event?, data }` with `i` its index in the log,
//! so a device that sees a gap re-requests the snapshot. Plain OpenAI
//! clients still get the same events as SSE on the chat endpoint.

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
	conversation::{list_conversations, load_conversation, view},
	serve::AppState,
	settings,
	turns::{Snapshot, Turns},
};

static SENDER: OnceLock<ResourceSender> = OnceLock::new();

/// Where pings go. Set once at boot; before that (tests, the CLI) a ping
/// is a no-op, which is the right thing for a save with nobody listening.
pub fn set_sender(tx: ResourceSender) { SENDER.set(tx).ok(); }

/// Tell `user`'s devices that `resource` changed, so the ones watching it
/// re-request it. Nobody else hears it.
pub fn ping(user: &str, resource: &str) {
	if let Some(tx) = SENDER.get() {
		let users: HashSet<String> = HashSet::from([user.to_string()]);
		tx.send(ResourceMessage::from((resource, users))).ok();
	}
}

/// Hand `user`'s devices `value` under `resource` outright — no
/// re-request. A no-op with nobody to send to, like [`ping`].
pub fn broadcast(user: &str, resource: &str, value: &impl serde::Serialize) {
	if let Some(tx) = SENDER.get() {
		let users: HashSet<String> = HashSet::from([user.to_string()]);
		tx.send(ResourceMessage::from((resource, users, value)))
			.ok();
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
		let tree =
			load_conversation(user, id).map_err(|_| format!("No conversation {id}"))?;
		let running = turns.get(user, id);
		let transcript =
			view::transcript(&tree, running.as_ref().map(|t| t.anchor.as_deref()));
		return Ok(Some((&transcript).into()));
	}
	if let Some(id) = resource.strip_prefix("turns/") {
		if !valid_id(id) {
			return Err("That isn't a conversation id".to_string());
		}
		let snapshot = turns
			.get(user, id)
			.map(|t| t.snapshot())
			.unwrap_or_else(Snapshot::empty);
		return Ok(Some((&snapshot).into()));
	}
	if resource == "turns" {
		return Ok(Some((&turns.running(user)).into()));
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
	fn turns_and_user_answer_and_unknown_is_refused() {
		let turns = Turns::new();
		let r = dispatch(msg("turns"), &turns, "anna").unwrap().unwrap();
		assert_eq!(value_json(&r), serde_json::json!([]));

		turns.start("anna", "babab", Some("babab".into())).unwrap();
		turns.start("bo", "dabab", None).unwrap();
		let r = dispatch(msg("turns"), &turns, "anna").unwrap().unwrap();
		assert_eq!(
			value_json(&r),
			serde_json::json!([{ "conversation": "babab", "anchor": "babab" }])
		);

		let r = dispatch(msg("user"), &turns, "anna").unwrap().unwrap();
		assert!(value_json(&r)["effort"].is_string());

		assert!(dispatch(msg("nope"), &turns, "anna").is_err());
		assert!(dispatch(msg("conversations/../x"), &turns, "anna").is_err());
		assert!(dispatch(msg("conversations/zzzzz_zzzzz"), &turns, "anna").is_err());
	}

	#[test]
	fn a_turn_answers_with_its_log_so_far() {
		let turns = Turns::new();
		// Nothing running: an empty log that is over.
		let r = dispatch(msg("turns/babab_dabab"), &turns, "anna")
			.unwrap()
			.unwrap();
		assert_eq!(
			value_json(&r),
			serde_json::json!({ "events": [], "next": 0, "done": true })
		);

		let turn = turns
			.start("anna", "babab_dabab", Some("babab".into()))
			.unwrap();
		turn.emit(crate::turns::TurnEvent {
			event: Some("anchor".into()),
			data: serde_json::json!({ "conversation": "babab_dabab", "node": "babab" }),
		});
		turn.emit(crate::turns::TurnEvent {
			event: None,
			data: serde_json::json!({ "choices": [{ "delta": { "content": "hi" } }] }),
		});
		let r = dispatch(msg("turns/babab_dabab"), &turns, "anna")
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v["next"], 2);
		assert_eq!(v["done"], false);
		assert_eq!(v["events"][0]["event"], "anchor");
		assert_eq!(v["events"][0]["data"]["node"], "babab");
		assert!(v["events"][1].get("event").is_none());
		assert_eq!(
			v["events"][1]["data"]["choices"][0]["delta"]["content"],
			"hi"
		);

		// Another user's socket sees nothing of it.
		let r = dispatch(msg("turns/babab_dabab"), &turns, "bo")
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r)["done"], true);

		assert!(dispatch(msg("turns/../x"), &turns, "anna").is_err());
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
