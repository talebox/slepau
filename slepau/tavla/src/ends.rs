//! Axum endpoints: generated chart serving, upstream passthrough, and the
//! member's doors — a conversation's effort, naming it, dropping a
//! message, deleting it, exporting it, stopping its running turn, and the
//! user's defaults.
//!
//! Reads are views on the stream (`crate::socket`); these are the writes.
//! Every write saves, bumps `seq` and pings, so every device settles on
//! the same view.

use std::time::Duration;

use auth::UserClaims;
use axum::{
	Extension, Json,
	body::{Body, Bytes},
	extract::{
		FromRequest, Path, Request, State,
		rejection::{BytesRejection, FailedToBufferBody},
	},
	http::{HeaderMap, StatusCode, header},
	response::{IntoResponse, Response},
};
use serde::Deserialize;
use tokio_util::io::ReaderStream;

use crate::{
	config::data_dir,
	conversation::{self, view},
	once, proxy,
	serve::AppState,
	settings, socket,
};

// ============================================================================
// The member's doors
// ============================================================================

#[derive(Debug, Deserialize, Default)]
pub struct ConversationPatch {
	/// The effort this conversation thinks at from its next turn on.
	#[serde(default)]
	pub effort: Option<String>,
	/// Take one displayed message out of the conversation, by the node key
	/// the view gave it (`ConversationTree::drop_message`).
	#[serde(default)]
	pub drop: Option<String>,
	/// A name for the sidebar. Empty clears it: the first question is the
	/// title again.
	#[serde(default)]
	pub title: Option<String>,
}

/// What the plain message door takes (`docs/tavla.md` §2): a person's words,
/// the files they attached, and the id their device minted for the message.
/// A message may be files and no words.
#[derive(Debug, Deserialize, Default)]
pub struct MessageBody {
	#[serde(default)]
	pub text: String,
	#[serde(default)]
	pub attachments: Vec<crate::types::Attachment>,
	/// The device's own id for this message. A retry that carries one the box
	/// has already saved is a no-op (`crate::once`, `docs/tavla.md` §9 P8).
	#[serde(default)]
	pub client_id: Option<String>,
}

/// What the watermark door takes: the node this member has just seen.
#[derive(Debug, Deserialize, Default)]
pub struct SeenBody {
	#[serde(default)]
	pub node: String,
}

#[derive(Debug, Deserialize, Default)]
pub struct UserPatch {
	#[serde(default)]
	pub effort: Option<String>,
}

fn bad_id() -> Response {
	(StatusCode::BAD_REQUEST, "That isn't a conversation id").into_response()
}

fn not_found() -> Response {
	(StatusCode::NOT_FOUND, "No such conversation").into_response()
}

fn bad_effort() -> Response {
	(
		StatusCode::BAD_REQUEST,
		"An effort is a short word: off, high, max, or one your model knows.",
	)
		.into_response()
}

/// The message door's reply, and the OpenAI door's detached receipt: what a
/// device needs to settle its optimistic echo — which conversation, and the
/// version the save wrote (`docs/tavla_sync.md`, Send). Both doors answer the
/// same shape, so a device's ghost dies on the same rule whichever door it
/// used.
pub(crate) fn receipt(id: &str, seq: u64) -> Response {
	(
		StatusCode::ACCEPTED,
		Json(serde_json::json!({ "conversation": id, "seq": seq })),
	)
		.into_response()
}

/// `PATCH /conversations/{id}` — change the effort, name it, or drop a
/// message. Any member may: the room's name and the room's effort are the
/// room's (`docs/tavla.md` §2).
///
/// Refused while the conversation is answering: the running turn holds
/// the tree in memory and would write over the change at its next save.
///
/// A non-member is answered exactly as a stranger is — 404, never 403,
/// and nothing about the room (`conversation::open_conversation`).
pub async fn patch_conversation(
	State(app): State<AppState>,
	Extension(user): Extension<UserClaims>,
	Path(id): Path<String>,
	Json(patch): Json<ConversationPatch>,
) -> Response {
	if !socket::valid_id(&id) {
		return bad_id();
	}
	if app.turns.is_running(&id) {
		return (
			StatusCode::CONFLICT,
			"Still answering. Change it once it's done, or stop it.",
		)
			.into_response();
	}
	let Some(mut tree) =
		conversation::open_conversation(app.writer.as_ref(), &user.user, &id)
	else {
		return not_found();
	};
	if let Some(effort) = &patch.effort {
		if !settings::valid_effort(effort) {
			return bad_effort();
		}
		tree.metrics.effort = Some(effort.clone());
	}
	if let Some(title) = &patch.title {
		tree.metrics.title = view::clean_title(title);
	}
	if let Some(key) = &patch.drop
		&& !tree.drop_message(key)
	{
		return (
			StatusCode::NOT_FOUND,
			"That message isn't in this conversation.",
		)
			.into_response();
	}
	if let Err(e) =
		conversation::save_conversation(app.writer.as_ref(), &user.user, &mut tree)
	{
		log::warn!("failed to save conversation {id}: {e}");
		return (StatusCode::INTERNAL_SERVER_ERROR, "Couldn't save that.").into_response();
	}
	Json(view::transcript(&tree, None)).into_response()
}

/// `DELETE /conversations/{id}` — gone for good, by any member (`docs/tavla.md`
/// §2: `ConversationDeleted` already replicates the disappearance). A turn
/// still answering is stopped first and given a moment to close, so it can't
/// write the file back after it's gone.
pub async fn delete_conversation(
	State(app): State<AppState>,
	Extension(user): Extension<UserClaims>,
	Path(id): Path<String>,
) -> Response {
	if !socket::valid_id(&id) {
		return bad_id();
	}
	if conversation::open_conversation(app.writer.as_ref(), &user.user, &id).is_none() {
		return not_found();
	}
	if let Some(turn) = app.turns.get(&id) {
		turn.cancel();
		if tokio::time::timeout(Duration::from_secs(10), turn.finished())
			.await
			.is_err()
		{
			return (
				StatusCode::CONFLICT,
				"Still answering and not stopping. Try again in a moment.",
			)
				.into_response();
		}
	}
	match conversation::delete_conversation(app.writer.as_ref(), &user.user, &id) {
		Ok(()) => StatusCode::OK.into_response(),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => not_found(),
		Err(e) => {
			log::warn!("failed to delete conversation {id}: {e}");
			(StatusCode::INTERNAL_SERVER_ERROR, "Couldn't delete that.").into_response()
		},
	}
}

/// How long Stop gives the loop to write its last words before the
/// conversation is taken back by force. Every arm of the loop answers a
/// cancel at once, so a turn that takes longer has nothing behind it.
const STOP_GRACE: Duration = Duration::from_secs(5);

/// `DELETE /conversations/{id}/turn` — the Stop button, from any member's
/// device. The partial answer is saved by the turn's own loop; the save's ping
/// settles everyone. A turn whose loop doesn't answer the signal — gone,
/// hung — is freed here, so Stop always leaves the conversation free.
pub async fn stop_turn(
	State(app): State<AppState>,
	Extension(user): Extension<UserClaims>,
	Path(id): Path<String>,
) -> Response {
	if !socket::valid_id(&id) {
		return bad_id();
	}
	if conversation::open_conversation(app.writer.as_ref(), &user.user, &id).is_none() {
		return not_found();
	}
	let Some(turn) = app.turns.get(&id) else {
		return (StatusCode::NOT_FOUND, "Nothing answering here right now.").into_response();
	};
	turn.cancel();
	if tokio::time::timeout(STOP_GRACE, turn.finished())
		.await
		.is_err()
	{
		log::warn!("conversation {id}: stopped, but nothing answered; freeing it");
		app.turns.finish(&turn);
		turn.end();
		// Every member's devices, not the stopper's alone: the room's
		// transcript stopped answering (`docs/tavla.md` §2).
		socket::ping_room(app.writer.as_ref(), &id, &turn.user, "conversations");
		socket::ping_room(
			app.writer.as_ref(),
			&id,
			&turn.user,
			&format!("conversations/{id}"),
		);
	}
	StatusCode::OK.into_response()
}

/// `POST /conversations/{id}/messages` — **a person's message**
/// (`docs/tavla.md` §2): `{text, attachments, client_id}`.
///
/// Saves, commits to the spine, pings every member's devices, and **touches
/// no model**: this is the door a room uses for what it says, and the one an
/// offline device queues against. It starts no turn and waits on nothing —
/// an answer comes through the OpenAI door, or from the box's own chain rule
/// when the message names it (`docs/tavla.md` §4).
///
/// The reply is [`receipt`] — `202 {conversation, seq}`, the same shape the
/// detached OpenAI door answers — so a device's optimistic echo dies on the
/// first view at or past that version, exactly as it does for a send.
///
/// A `client_id` the box has already saved for this conversation makes the
/// whole thing a no-op (`crate::once`): the same receipt, no second message,
/// no second ping. The id is remembered only once the message has landed.
///
/// **A chat is born through a send.** A well-formed id nobody has saved is
/// nothing to add a line to — creation belongs to the OpenAI door, whose
/// reply is an answer — so this door answers the 404 a stranger gets, and an
/// offline queue carries only chats that exist.
pub async fn post_message(
	State(app): State<AppState>,
	Extension(user): Extension<UserClaims>,
	Path(id): Path<String>,
	Json(body): Json<MessageBody>,
) -> Response {
	if !socket::valid_id(&id) {
		return bad_id();
	}
	// The door opens for members, and answers everyone else the way a
	// stranger is answered — before anything is looked at twice, so a probe
	// with a stale client id learns nothing either way.
	let Some(mut tree) =
		conversation::open_conversation(app.writer.as_ref(), &user.user, &id)
	else {
		return not_found();
	};
	if let Some(client_id) = body.client_id.as_deref().filter(|id| once::usable(id))
		&& app.recent.seen(&id, client_id)
	{
		// The message is already in the log; the retry only wants to hear
		// that it is. Ping again, so a device that missed the first ping
		// settles its view and lets the ghost go.
		socket::ping_room(app.writer.as_ref(), &id, &user.user, "conversations");
		return receipt(&id, tree.metrics.seq);
	}
	let mut files = body.attachments;
	if let Err(sentence) = crate::types::check_attachments(&mut files) {
		return (StatusCode::BAD_REQUEST, sentence).into_response();
	}
	// A message may be files and no words; it may not be nothing at all.
	if body.text.trim().is_empty() && files.is_empty() {
		return (StatusCode::BAD_REQUEST, "A message needs words or a file.").into_response();
	}
	let message = crate::types::Message::user(body.text).with_attachments(files);
	let idx = tree.add_node(tree.head_idx(), message);
	// **Who said it** (`docs/tavla.md` §0): the door's own person. A save
	// through a log re-authors the node from the fact; a box with no log (the
	// CLI, a test) writes this straight into the file, and the room still
	// reads who spoke.
	tree.nodes[idx].author = user.user.clone();
	tree.set_head(Some(idx));
	if let Err(e) =
		conversation::save_conversation(app.writer.as_ref(), &user.user, &mut tree)
	{
		log::warn!("failed to save a message into {id}: {e}");
		return (StatusCode::INTERNAL_SERVER_ERROR, "Couldn't save that.").into_response();
	}
	if let Some(client_id) = body.client_id.as_deref() {
		app.recent.remember(&id, client_id);
	}
	receipt(&id, tree.metrics.seq)
}

/// `POST /conversations/{id}/seen` — **the watermark** (`docs/tavla.md` §2/§5):
/// `{node}`, the last node this member rendered.
///
/// Idempotent and monotone: a mark at or before the one held — or a node this
/// room no longer reads — is a no-op, and the answer says so without a word
/// about anybody else's place. Pings go to **the member's own devices only**:
/// a read state is nobody else's business, so this is the one ping that is not
/// for the room.
pub async fn post_seen(
	State(app): State<AppState>,
	Extension(user): Extension<UserClaims>,
	Path(id): Path<String>,
	Json(body): Json<SeenBody>,
) -> Response {
	if !socket::valid_id(&id) {
		return bad_id();
	}
	if conversation::open_conversation(app.writer.as_ref(), &user.user, &id).is_none() {
		return not_found();
	}
	let Some(writer) = app.writer.as_ref() else {
		return (
			StatusCode::SERVICE_UNAVAILABLE,
			"This box can't write down a read yet.",
		)
			.into_response();
	};
	// The log is the last word on membership, and `mark_seen` refuses a
	// non-member, a missing conversation and a node at or before the mark. A
	// refusal that reached here is a door question, so it answers 404.
	let moved =
		match conversation::spine::mark_seen(Some(writer), &user.user, &id, &body.node) {
			Ok(moved) => moved,
			Err(why) => {
				log::warn!("{id}: couldn't write {}'s place down: {why}", user.user);
				return not_found();
			},
		};
	if moved {
		socket::ping(&user.user, "conversations");
	}
	Json(serde_json::json!({ "conversation": id, "seen": body.node })).into_response()
}

/// `PATCH /user` — the defaults new chats start with.
pub async fn patch_user(
	Extension(user): Extension<UserClaims>,
	Json(patch): Json<UserPatch>,
) -> Response {
	let mut current = settings::load(&user.user);
	if let Some(effort) = patch.effort {
		if !settings::valid_effort(&effort) {
			return bad_effort();
		}
		current.effort = Some(effort);
	}
	if let Err(e) = settings::save(&user.user, &current) {
		log::warn!("failed to save settings for {}: {e}", user.user);
		return (StatusCode::INTERNAL_SERVER_ERROR, "Couldn't save that.").into_response();
	}
	Json(current.view()).into_response()
}

/// How long an export's file name may be before the `.md`.
const EXPORT_NAME_MAX: usize = 60;

/// `GET /conversations/{id}/export` — the markdown the box already renders,
/// as a download (`docs/tavla.md` §2).
///
/// The file a conversation lives in *is* that markdown
/// (`conversation::manager::load_conversation` reads it, `to_markdown`
/// writes it), so this folds the loaded tree and hands back the same bytes a
/// save would have written. Membership is [`conversation::open_conversation`]:
/// the file is read under the asking member's own directory, so somebody
/// else's chat — or a room they are not in — answers the same 404 a stranger
/// gets, never a 403.
pub async fn export_conversation(
	State(app): State<AppState>,
	Extension(user): Extension<UserClaims>,
	Path(id): Path<String>,
) -> Response {
	if !socket::valid_id(&id) {
		return bad_id();
	}
	let Some(tree) = conversation::open_conversation(app.writer.as_ref(), &user.user, &id)
	else {
		return not_found();
	};
	let markdown = conversation::markdown::to_markdown(&tree);
	let disposition = format!(
		"attachment; filename=\"{}\"",
		export_name(&view::title(&tree))
	);
	(
		[
			(header::CONTENT_TYPE, "text/markdown; charset=utf-8"),
			(header::CONTENT_DISPOSITION, disposition.as_str()),
		],
		markdown,
	)
		.into_response()
}

/// The name a transcript downloads under: the conversation's title, made fit
/// to be a file name — ASCII, no separators, at most [`EXPORT_NAME_MAX`]
/// characters, `.md` — and `chat` when nothing of the title is left (a title
/// in another script, or none). Never an id: a name a person can read back.
///
/// ASCII because the header it rides in carries no other kind of character:
/// kurji's twin (`attic::content_disposition`) writes a unicode name into an
/// RFC 5987 `filename*` instead, and this door takes the plain form. A name is
/// not the title, so a title that loses an accent here keeps every one of them
/// in the transcript.
fn export_name(title: &str) -> String {
	let kept: String = title
		.chars()
		.filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '-' | '_'))
		.collect();
	let one_line = kept.split_whitespace().collect::<Vec<_>>().join(" ");
	let trimmed = one_line.trim_matches([' ', '.', '-', '_']);
	// ASCII only, so a byte cut is a character cut.
	let cut = &trimmed[..trimmed.len().min(EXPORT_NAME_MAX)];
	let name = cut.trim_matches([' ', '.', '-', '_']);
	format!("{}.md", if name.is_empty() { "chat" } else { name })
}

// ============================================================================
// Files and passthrough
// ============================================================================

/// Serve a generated file from a data subdir, content type by extension.
async fn serve_data_file(dir: &str, id: String, missing: &'static str) -> Response {
	if id.contains('/') || id.contains('\\') || id.contains("..") {
		return (StatusCode::BAD_REQUEST, "Invalid id").into_response();
	}
	let path = data_dir().join(dir).join(&id);
	let Ok(file) = tokio::fs::File::open(&path).await else {
		return (StatusCode::NOT_FOUND, missing).into_response();
	};
	let content_type = match path.extension().and_then(|e| e.to_str()) {
		Some("png") => "image/png",
		Some("svg") => "image/svg+xml",
		Some("jpg") | Some("jpeg") => "image/jpeg",
		Some("webp") => "image/webp",
		Some("gif") => "image/gif",
		_ => "application/octet-stream",
	};
	(
		[(header::CONTENT_TYPE, content_type)],
		Body::from_stream(ReaderStream::new(file)),
	)
		.into_response()
}

pub async fn serve_chart(Path(chart_id): Path<String>) -> Response {
	serve_data_file("charts", chart_id, "Chart not found").await
}

/// Forward the request upstream unchanged (OpenAI API + llama.cpp extras).
/// Members only (the router says so), and never more than
/// `serve::BODY_MAX` of it: the body is read through axum's limit, so an
/// oversized one is refused at the cap rather than buffered whole.
pub async fn forward(State(state): State<AppState>, req: Request) -> Response {
	// Both spellings arrive here; upstream only knows the bare one.
	let path = req
		.uri()
		.path_and_query()
		.map(|pq| pq.as_str())
		.unwrap_or("");
	let path = path.strip_prefix("/tavla").unwrap_or(path);
	let upstream = format!("{}{}", state.config.upstream_url(), path);
	let method = req.method().clone();

	// Prepare headers: drop host and content-length (reqwest recomputes them)
	let mut headers = HeaderMap::new();
	for (k, v) in req.headers() {
		if k != header::HOST && k != header::CONTENT_LENGTH {
			headers.insert(k.clone(), v.clone());
		}
	}

	let body = match Bytes::from_request(req, &()).await {
		Ok(b) => b,
		Err(BytesRejection::FailedToBufferBody(FailedToBufferBody::LengthLimitError(_))) => {
			return (
				StatusCode::PAYLOAD_TOO_LARGE,
				"That's too big to send along.",
			)
				.into_response();
		},
		Err(e) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
	};

	match state
		.client
		.request(method, &upstream)
		.headers(headers)
		.body(body)
		.send()
		.await
	{
		Ok(resp) => {
			let mut response = Response::builder().status(resp.status());
			for (k, v) in resp.headers() {
				if k != header::CONTENT_LENGTH && k != header::TRANSFER_ENCODING {
					response = response.header(k, v);
				}
			}
			response
				.body(Body::from_stream(resp.bytes_stream()))
				.unwrap_or_else(|e| {
					(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response()
				})
		},
		// The upstream, not this box, is what failed: a plain client reads
		// the same sentence a device would.
		Err(e) => (StatusCode::BAD_GATEWAY, proxy::wire_sentence(&e)).into_response(),
	}
}

#[cfg(test)]
mod tests {
	use std::sync::Arc;

	use axum::body::to_bytes;
	use common::utils::LockRecover;

	use super::*;
	use crate::{
		conversation::{ClientMetrics, ConversationTree, spine},
		types::Message,
	};

	fn claims(user: &str) -> UserClaims {
		UserClaims {
			user: user.to_string(),
			..Default::default()
		}
	}

	/// Save one conversation for `user`, and answer its id. The message is
	/// theirs, the way a door writes it (`ConversationNode::author`), so the
	/// file this lands is the shape the box really writes.
	fn saved(user: &str, text: &str) -> String {
		let id = crate::conversation::u32_to_proquint(0xE470_0000 | text.len() as u32);
		let mut tree = ConversationTree::new(id.clone(), ClientMetrics::default());
		let idx = tree.add_node(None, Message::user(text));
		tree.nodes[idx].author = user.to_string();
		crate::conversation::save_conversation(None, user, &mut tree).unwrap();
		id
	}

	fn forget(user: &str) {
		std::fs::remove_dir_all(crate::config::data_dir().join("conversations").join(user))
			.ok();
	}

	/// A box with a log of its own — a writer over a scratch spine, so a test
	/// can land a room on this box and drive the real doors over it. Keyless
	/// (no node key in a test process) and in a scratch folder of its own, so
	/// every run starts from an empty log; the guard comes back so the folder
	/// lives as long as the test does. (The markdown the doors write is the
	/// data folder's, as every other test here, under its own fixture names.)
	fn boxed(name: &str) -> (AppState, common::test_env::TmpDir) {
		let dir = common::test_env::TmpDir::new("tavla_doors", name);
		let spine = Arc::new(std::sync::RwLock::new(Arc::new(spine::boot_at(
			&dir.join("tavla.spine.redb"),
		))));
		let state = AppState {
			writer: Some(spine::Writer {
				spine,
				box_name: "box".into(),
			}),
			..crate::test_env::state()
		};
		(state, dir)
	}

	/// A room landed on this box: one markdown file per member (`docs/tavla.md`
	/// §1), and the register in the log. Answers the tree it wrote, so a caller
	/// can mark or drop a node by key.
	fn room(
		state: &AppState,
		id: &str,
		owner: &str,
		members: &[&str],
		text: &str,
	) -> ConversationTree {
		let mut tree = ConversationTree::new(id.to_string(), ClientMetrics::default());
		tree.add_node(None, Message::user(text));
		tree.set_head(Some(0));
		tree.metrics.members = Some(members.iter().map(|m| m.to_string()).collect());
		tree.metrics.assistant = Some(true);
		crate::conversation::save_conversation(state.writer.as_ref(), owner, &mut tree)
			.unwrap();
		tree
	}

	/// The transcript for `id` under the log, as a reader of the fold sees it.
	fn held(state: &AppState, id: &str) -> Option<spine::Owned> {
		let writer = state.writer.as_ref()?;
		let guard = writer.spine.rlock();
		let folded = guard.fold();
		folded.conversations.get(id).cloned()
	}

	/// The file a member's copy of `id` lives in.
	fn copy(user: &str, id: &str) -> std::path::PathBuf {
		crate::config::data_dir()
			.join("conversations")
			.join(user)
			.join(format!("{id}.md"))
	}

	/// The door answers the markdown the file holds, as a download named for
	/// the conversation — and somebody else's chat is a 404, never a 403.
	#[tokio::test]
	async fn an_export_is_the_transcript_as_a_download() {
		let user = "export_tester";
		let id = saved(user, "the lake photo please");
		let state = crate::test_env::state();
		let response = export_conversation(
			State(state.clone()),
			Extension(claims(user)),
			Path(id.clone()),
		)
		.await;
		assert_eq!(response.status(), StatusCode::OK);
		let disposition = response
			.headers()
			.get(header::CONTENT_DISPOSITION)
			.and_then(|v| v.to_str().ok())
			.unwrap_or_default()
			.to_string();
		assert_eq!(
			disposition,
			"attachment; filename=\"the lake photo please.md\""
		);
		let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
		let text = String::from_utf8(body.to_vec()).unwrap();
		// Exactly what the file holds: the same fold a save writes.
		let disk = std::fs::read_to_string(
			crate::config::data_dir()
				.join("conversations")
				.join(user)
				.join(format!("{id}.md")),
		)
		.unwrap();
		assert_eq!(text, disk);
		assert!(text.contains("the lake photo please"));

		// The same door, another member: no file under their own name.
		let response = export_conversation(
			State(state.clone()),
			Extension(claims("export_stranger")),
			Path(id.clone()),
		)
		.await;
		assert_eq!(response.status(), StatusCode::NOT_FOUND);
		// A path that isn't an id is refused before any file is looked at.
		let response = export_conversation(
			State(state),
			Extension(claims(user)),
			Path("../export_tester_secret".into()),
		)
		.await;
		assert_eq!(response.status(), StatusCode::BAD_REQUEST);
		forget(user);
	}

	/// The door as a *device* reaches it: mounted where the other member
	/// doors are, behind the same gate, answering the transcript to a member
	/// and a 404 — never a 403 — to somebody whose chat it isn't.
	///
	/// The unit test above calls the handler; this one drives the real router
	/// (`serve::router`, `oneshot`), so a route registered under the wrong
	/// path or without its gate fails here rather than in a browser.
	#[tokio::test]
	async fn the_export_door_is_member_only_and_mounted_at_the_members_path() {
		use std::sync::Arc;

		use axum::{
			body::Body,
			http::{Request, StatusCode},
		};
		use tower::ServiceExt;

		crate::test_env::init();
		// The crate's own fixture names (`lifecycle.rs`): valid usernames
		// (`auth::User::new`), and nobody a real box has.
		let user = "cara";
		let id = saved(user, "the lake photo please");
		let config = crate::config::AppConfig::default();
		let app = crate::serve::router(crate::serve::AppState {
			client: crate::config::build_http_client(&config),
			config: Arc::new(config),
			turns: crate::turns::Turns::new(),
			resource_tx: tokio::sync::broadcast::channel(8).0,
			shutdown_rx: tokio::sync::watch::channel(()).1,
			writer: None,
			recent: crate::once::Once::new(),
		});

		let ask = |cookie: Option<String>| {
			let mut request = Request::builder()
				.method("GET")
				.uri(format!("/tavla/conversations/{id}/export"))
				// What nginx sets: the limiter's key, without which the key
				// extractor answers 500 rather than any refusal here.
				.header("x-real-ip", "10.2.2.2");
			if let Some(cookie) = cookie {
				request = request.header("cookie", cookie);
			}
			request.body(Body::empty()).unwrap()
		};
		let cookie = |user: &str| Some(format!("auth={}", crate::test_env::token(user)));

		let response = app.clone().oneshot(ask(cookie(user))).await.unwrap();
		assert_eq!(response.status(), StatusCode::OK);
		assert!(
			response
				.headers()
				.get(header::CONTENT_DISPOSITION)
				.is_some(),
			"a download, not a page"
		);

		// Signed out: the same gate as every other member door.
		let response = app.clone().oneshot(ask(None)).await.unwrap();
		assert_eq!(response.status(), StatusCode::FORBIDDEN);
		// Another member: the chat is not theirs to read, and whether it
		// exists is nobody's business but its members'.
		let response = app.clone().oneshot(ask(cookie("dora"))).await.unwrap();
		assert_eq!(response.status(), StatusCode::NOT_FOUND);
		forget(user);
	}

	/// The name is a name, not a path: whatever the title says, the header
	/// carries ASCII with no separator, no quote and no id in it.
	#[test]
	fn an_export_name_is_ascii_and_is_never_a_path() {
		assert_eq!(export_name("the lake photo"), "the lake photo.md");
		assert_eq!(export_name("  Groceries  "), "Groceries.md");
		assert_eq!(export_name("../../etc/passwd"), "etcpasswd.md");
		assert_eq!(export_name("a\"quoted\" name"), "aquoted name.md");
		assert_eq!(export_name("Café notes"), "Caf notes.md");
		assert_eq!(export_name("日本語"), "chat.md", "nothing left is chat");
		assert_eq!(export_name("   "), "chat.md");
		assert_eq!(export_name("..."), "chat.md");

		let long = export_name(&"a".repeat(200));
		assert_eq!(long.len(), EXPORT_NAME_MAX + "md".len() + 1);
		assert!(long.ends_with(".md"));
		// A cut that lands on the edge the trim takes off is trimmed again.
		let cut = format!("{}   ...   more", "b".repeat(EXPORT_NAME_MAX - 3));
		let name = export_name(&cut);
		assert!(
			name.ends_with(".md") && name.len() <= EXPORT_NAME_MAX + 3,
			"{name}"
		);
	}

	// ========================================================================
	// The doors a room has
	// ========================================================================

	/// **A non-member's doors 404, never 403** (`docs/tavla.md` §1/§2 — step
	/// 2's vocabulary cell).
	///
	/// Every door a conversation has, driven through the real router by a member
	/// who is not in the room: `PATCH`, `DELETE`, `DELETE …/turn`, `…/export`,
	/// the new `…/messages` and `…/seen` — and each answers exactly what a chat
	/// nobody has ever saved answers, word for word, so nothing here says
	/// whether the room exists at all. The room itself does not move, and the
	/// transcript view on the socket answers the empty chat a stranger would.
	///
	/// A signed-out stranger's 403 is a different line — the door's own gate,
	/// which the blind suite's `a_stranger_is_refused_403_at_every_member_door`
	/// already holds.
	#[tokio::test]
	async fn a_non_members_doors_are_404_and_never_403() {
		use axum::{
			body::Body,
			http::{Request, StatusCode},
		};
		use tower::ServiceExt;

		crate::test_env::init();
		let (state, _dir) = boxed("non_member_doors");
		let (anna, outsider) = ("anna", "outsider");
		// A failed earlier run may have left a copy in her folder; the cell
		// below wants a box that has never heard of her.
		forget(outsider);
		let id = crate::conversation::u32_to_proquint(0x40D0_0001);
		let nowhere = crate::conversation::u32_to_proquint(0x40D0_0002);
		let mut tree = room(&state, &id, anna, &[anna, "bob"], "the lake photo please");
		tree.metrics.title = Some("the lake".into());
		crate::conversation::save_conversation(state.writer.as_ref(), anna, &mut tree)
			.unwrap();
		let node = tree.nodes[0].key.clone();
		let app = crate::serve::router(state.clone());

		let ask = |method: &'static str,
		           uri: String,
		           body: String,
		           ip: String,
		           user: Option<&str>| {
			let mut request = Request::builder()
				.method(method)
				.uri(uri)
				.header("content-type", "application/json")
				// What nginx sets, and one address per call: the door's limiter
				// is per address, and this cell knocks twelve times.
				.header("x-real-ip", ip);
			if let Some(user) = user {
				request =
					request.header("cookie", format!("auth={}", crate::test_env::token(user)));
			}
			request.body(Body::from(body)).unwrap()
		};

		let doors: Vec<(&'static str, String, String)> = vec![
			(
				"PATCH",
				format!("/tavla/conversations/{id}"),
				r#"{"title":"mine now"}"#.into(),
			),
			(
				"DELETE",
				format!("/tavla/conversations/{id}"),
				String::new(),
			),
			(
				"DELETE",
				format!("/tavla/conversations/{id}/turn"),
				String::new(),
			),
			(
				"GET",
				format!("/tavla/conversations/{id}/export"),
				String::new(),
			),
			(
				"POST",
				format!("/tavla/conversations/{id}/messages"),
				r#"{"text":"hello in there"}"#.into(),
			),
			(
				"POST",
				format!("/tavla/conversations/{id}/seen"),
				format!(r#"{{"node":"{node}"}}"#),
			),
		];
		for (i, (method, uri, body)) in doors.iter().enumerate() {
			let response = app
				.clone()
				.oneshot(ask(
					method,
					uri.clone(),
					body.clone(),
					format!("10.9.0.{}", 2 * i + 1),
					Some(outsider),
				))
				.await
				.unwrap();
			assert_eq!(response.status(), StatusCode::NOT_FOUND, "{method} {uri}");
			let theirs = to_bytes(response.into_body(), usize::MAX).await.unwrap();

			// The same request for an id nobody ever saved: a room and a
			// rumour read alike, status and words both.
			let rumour = app
				.clone()
				.oneshot(ask(
					method,
					uri.replace(&id, &nowhere),
					body.clone(),
					format!("10.9.0.{}", 2 * i + 2),
					Some(outsider),
				))
				.await
				.unwrap();
			assert_eq!(
				rumour.status(),
				StatusCode::NOT_FOUND,
				"rumour: {method} {uri}"
			);
			let rumour = to_bytes(rumour.into_body(), usize::MAX).await.unwrap();
			assert_eq!(
				theirs, rumour,
				"{method} {uri}: a room this member is not in tells her nothing"
			);
		}

		// Nothing moved: no file in her folder, the room's own copy the same
		// bytes, the title still the one the member gave it, no fact landed.
		assert!(!copy(outsider, &id).exists());
		assert!(
			std::fs::read_to_string(copy(anna, &id))
				.unwrap()
				.contains("the lake"),
			"the room is where it was"
		);
		let room_held = held(&state, &id).expect("the room is in the log");
		assert_eq!(room_held.tree.metrics.title.as_deref(), Some("the lake"));
		assert!(
			room_held.seen_of(outsider).is_none(),
			"no watermark was written"
		);
		assert_eq!(room_held.tree.nodes.len(), 1, "no message landed");

		// The socket's transcript view is the same nothing, never an error:
		// exactly what a rumour answers (the id she asked about aside).
		let without_id = |mut v: serde_json::Value| {
			v.as_object_mut().expect("an object").remove("id");
			v
		};
		let view = |who: &str, about: &str| {
			let m = crate::socket::dispatch(
				common::socket::SocketMessage {
					resource: format!("conversations/{about}"),
					..Default::default()
				},
				&state.turns,
				who,
				state.writer.as_ref(),
			)
			.expect("the view answers")
			.expect("with a value");
			serde_json::from_str::<serde_json::Value>(m.value.as_deref().unwrap()).unwrap()
		};
		assert_eq!(
			without_id(view(outsider, &id)),
			without_id(view(outsider, &nowhere)),
			"a room this member is not in reads exactly like a room nobody saved"
		);
		assert_eq!(view(outsider, &id)["seq"], serde_json::json!(0));

		// The file wall is not the only one. A copy a crash left behind — or a
		// folder a room let go of — is still not a key: the doors ask the log
		// (`conversation::open_conversation`), and the view asks the copy's own
		// room line, so neither is a way into a room that is not hers.
		let mut hers = held(&state, &id).expect("the room").tree.clone();
		crate::conversation::save_conversation(None, outsider, &mut hers).unwrap();
		assert_eq!(
			without_id(view(outsider, &id)),
			without_id(view(outsider, &nowhere)),
			"her copy names a room she is not in"
		);
		let response = app
			.clone()
			.oneshot(ask(
				"POST",
				format!("/tavla/conversations/{id}/messages"),
				r#"{"text":"hello in there"}"#.into(),
				"10.9.0.20".into(),
				Some(outsider),
			))
			.await
			.unwrap();
		assert_eq!(response.status(), StatusCode::NOT_FOUND);

		forget(outsider);
	}

	/// **The plain message door** (`docs/tavla.md` §2): a person's words and
	/// files land, the reply is the receipt the OpenAI door also answers, and
	/// the same `client_id` twice is one message (`crate::once`, §9 P8) — a
	/// retry after a lost reply saves nothing and answers the same receipt.
	#[tokio::test]
	async fn a_message_lands_once_and_a_retry_is_a_no_op() {
		let (state, _dir) = boxed("message_door");
		forget("md_anna");
		forget("md_bob");
		let (anna, bob) = ("md_anna", "md_bob");
		let id = crate::conversation::u32_to_proquint(0x4D50_0001);
		room(&state, &id, anna, &[anna, bob], "first words");
		// A message that is files and no words needs a record this box keeps:
		// a media id is a u64 quint, the spelling kurji holds.
		let pic = format!(
			"{}_{}",
			crate::conversation::u32_to_proquint(0x4D50_0002),
			crate::conversation::u32_to_proquint(0x4D50_0003)
		);
		let files = serde_json::json!({
			"attachments": [{ "id": pic, "name": "cat.png" }],
		});
		let seq_of = |state: &AppState| held(state, &id).unwrap().tree.metrics.seq;

		let post = |body: serde_json::Value, user: &str| {
			let body: MessageBody = serde_json::from_value(body).unwrap();
			let state = state.clone();
			let id = id.clone();
			let user = user.to_string();
			async move {
				post_message(State(state), Extension(claims(&user)), Path(id), Json(body)).await
			}
		};

		// One message, with the id its device minted.
		let response = post(
			serde_json::json!({ "text": "the lake photo please", "client_id": "d-1" }),
			anna,
		)
		.await;
		assert_eq!(response.status(), StatusCode::ACCEPTED);
		let receipt: serde_json::Value =
			serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
				.unwrap();
		assert_eq!(receipt["conversation"], serde_json::json!(id));
		let landed = seq_of(&state);
		assert_eq!(receipt["seq"], serde_json::json!(landed));

		// The retry: the same id, the same receipt, one message in the log.
		let response = post(
			serde_json::json!({ "text": "the lake photo please", "client_id": "d-1" }),
			anna,
		)
		.await;
		assert_eq!(response.status(), StatusCode::ACCEPTED);
		assert_eq!(seq_of(&state), landed, "nothing was saved twice");
		let file = std::fs::read_to_string(copy(anna, &id)).unwrap();
		assert_eq!(
			file.matches("the lake photo please").count(),
			1,
			"the words are in the room once: {file}"
		);

		// Another id is another message, and every member's copy is the room.
		let response = post(
			serde_json::json!({ "text": "and one more", "client_id": "d-2" }),
			anna,
		)
		.await;
		assert_eq!(response.status(), StatusCode::ACCEPTED);
		assert!(seq_of(&state) > landed);
		assert_eq!(
			std::fs::read_to_string(copy(bob, &id)).unwrap(),
			std::fs::read_to_string(copy(anna, &id)).unwrap(),
			"one room, one view, one file per member"
		);

		// Files and no words is a message; a file that is not a record this box
		// keeps is refused with a sentence rather than saved as a broken link.
		let response = post(files.clone(), bob).await;
		assert_eq!(response.status(), StatusCode::ACCEPTED);
		assert!(
			std::fs::read_to_string(copy(anna, &id))
				.unwrap()
				.contains("cat.png")
		);
		let response = post(
			serde_json::json!({ "attachments": [{ "id": "not-a-record", "name": "x" }] }),
			bob,
		)
		.await;
		assert_eq!(response.status(), StatusCode::BAD_REQUEST);
		let response = post(serde_json::json!({}), bob).await;
		assert_eq!(
			response.status(),
			StatusCode::BAD_REQUEST,
			"an empty message"
		);

		// The room's head is the newest message, and every one of them is on it.
		let held = held(&state, &id).unwrap();
		let path = held.tree.path_to(held.tree.head_idx().unwrap());
		assert_eq!(path.len(), 4, "the first words, two more, and the file");
		assert_eq!(
			held.tree.metrics.head.as_deref(),
			Some(held.tree.nodes[*path.last().unwrap()].key.as_str())
		);
	}

	/// **The watermark door** (`docs/tavla.md` §2/§5): idempotent and monotone,
	/// and the one ping that is not for the room — a read state is nobody else's
	/// business, so only the member's own devices hear it.
	#[tokio::test]
	async fn a_watermark_moves_forward_and_only_its_owner_hears_it() {
		let (state, _dir) = boxed("watermark_door");
		forget("wm_anna");
		forget("wm_bob");
		let (anna, bob) = ("wm_anna", "wm_bob");
		let id = crate::conversation::u32_to_proquint(0x5EE0_0001);
		let first = room(&state, &id, anna, &[anna, bob], "morning");
		let first_key = first.nodes[0].key.clone();
		// A second message, so there is a place to move to.
		let mut more = held(&state, &id).unwrap().tree;
		let idx = more.add_node(more.head_idx(), Message::user("and the news?"));
		more.set_head(Some(idx));
		crate::conversation::save_conversation(state.writer.as_ref(), anna, &mut more)
			.unwrap();
		let second_key = held(&state, &id).unwrap().tree.nodes[idx].key.clone();

		// The channel is process-wide (every test in this binary taps one
		// sender), so a sibling's ping is skipped rather than failed on.
		let mut rx = crate::sync_contract::pings();
		while rx.try_recv().is_ok() {}
		let seen = |node: &str, user: &str| {
			let state = state.clone();
			let id = id.clone();
			let node = node.to_string();
			let user = user.to_string();
			async move {
				post_seen(
					State(state),
					Extension(claims(&user)),
					Path(id),
					Json(SeenBody { node }),
				)
				.await
			}
		};

		let before = state.writer.as_ref().unwrap().spine.rlock().facts().len();
		let response = seen(&second_key, anna).await;
		assert_eq!(response.status(), StatusCode::OK);
		assert_eq!(
			held(&state, &id).unwrap().seen_of(anna),
			Some(second_key.as_str()),
			"the mark moved"
		);
		assert!(
			held(&state, &id).unwrap().seen_of(bob).is_none(),
			"nobody else's place was touched"
		);

		// A read state is nobody else's business: the ping names the member,
		// never the room.
		let mut heard: Vec<std::collections::HashSet<String>> = Vec::new();
		for _ in 0..200 {
			while let Ok(m) = rx.try_recv() {
				if m.message.resource == "conversations" {
					heard.push(m.users.unwrap_or_default());
				}
			}
			if !heard.is_empty() {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(5)).await;
		}
		let mine = heard
			.iter()
			.find(|users| users.contains(anna))
			.expect("the member's own devices hear it");
		assert!(!mine.contains(bob), "and the room's other member does not");

		// Monotone and idempotent: the node it already holds, an older one, and
		// a node this room does not read are all no-ops — and no fact lands.
		let landed = state.writer.as_ref().unwrap().spine.rlock().facts().len();
		assert!(landed > before);
		for node in [&second_key, &first_key, &"babad_babad".to_string()] {
			let response = seen(node, anna).await;
			assert_eq!(response.status(), StatusCode::OK, "a no-op is still fine");
		}
		assert_eq!(
			state.writer.as_ref().unwrap().spine.rlock().facts().len(),
			landed,
			"a mark that cannot move writes nothing down"
		);
		assert_eq!(
			held(&state, &id).unwrap().seen_of(anna),
			Some(second_key.as_str())
		);
	}
}
