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
	proxy,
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

/// `PATCH /conversations/{id}` — change the effort, name it, or drop a
/// message.
///
/// Refused while the conversation is answering: the running turn holds
/// the tree in memory and would write over the change at its next save.
pub async fn patch_conversation(
	State(app): State<AppState>,
	Extension(user): Extension<UserClaims>,
	Path(id): Path<String>,
	Json(patch): Json<ConversationPatch>,
) -> Response {
	if !socket::valid_id(&id) {
		return bad_id();
	}
	if app.turns.is_running(&user.user, &id) {
		return (
			StatusCode::CONFLICT,
			"Still answering. Change it once it's done, or stop it.",
		)
			.into_response();
	}
	let Ok(mut tree) = conversation::load_conversation(&user.user, &id) else {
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

/// `DELETE /conversations/{id}` — gone for good. A turn still answering is
/// stopped first and given a moment to close, so it can't write the file
/// back after it's gone.
pub async fn delete_conversation(
	State(app): State<AppState>,
	Extension(user): Extension<UserClaims>,
	Path(id): Path<String>,
) -> Response {
	if !socket::valid_id(&id) {
		return bad_id();
	}
	if let Some(turn) = app.turns.get(&user.user, &id) {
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

/// `DELETE /conversations/{id}/turn` — the Stop button, from any device.
/// The partial answer is saved by the turn's own loop; the save's ping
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
	let Some(turn) = app.turns.get(&user.user, &id) else {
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
		socket::ping(&user.user, "conversations");
		socket::ping(&user.user, &format!("conversations/{id}"));
	}
	StatusCode::OK.into_response()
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
/// save would have written. Membership is the path: the file is read under
/// the asking member's own directory, so somebody else's chat — or a room
/// they are not in — answers the same 404 a stranger gets, never a 403.
pub async fn export_conversation(
	Extension(user): Extension<UserClaims>,
	Path(id): Path<String>,
) -> Response {
	if !socket::valid_id(&id) {
		return bad_id();
	}
	let Ok(tree) = conversation::load_conversation(&user.user, &id) else {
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
	use axum::body::to_bytes;

	use super::*;
	use crate::{
		conversation::{ClientMetrics, ConversationTree},
		types::Message,
	};

	fn claims(user: &str) -> UserClaims {
		UserClaims {
			user: user.to_string(),
			..Default::default()
		}
	}

	/// Save one conversation for `user`, and answer its id.
	fn saved(user: &str, text: &str) -> String {
		let id = crate::conversation::u32_to_proquint(0xE470_0000 | text.len() as u32);
		let mut tree = ConversationTree::new(id.clone(), ClientMetrics::default());
		tree.add_node(None, Message::user(text));
		crate::conversation::save_conversation(None, user, &mut tree).unwrap();
		id
	}

	fn forget(user: &str) {
		std::fs::remove_dir_all(crate::config::data_dir().join("conversations").join(user))
			.ok();
	}

	/// The door answers the markdown the file holds, as a download named for
	/// the conversation — and somebody else's chat is a 404, never a 403.
	#[tokio::test]
	async fn an_export_is_the_transcript_as_a_download() {
		let user = "export_tester";
		let id = saved(user, "the lake photo please");
		let response = export_conversation(Extension(claims(user)), Path(id.clone())).await;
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
		let response =
			export_conversation(Extension(claims("export_stranger")), Path(id.clone())).await;
		assert_eq!(response.status(), StatusCode::NOT_FOUND);
		// A path that isn't an id is refused before any file is looked at.
		let response = export_conversation(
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
}
