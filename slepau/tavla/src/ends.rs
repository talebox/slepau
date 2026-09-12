//! Axum endpoints: generated chart serving, upstream passthrough, and the
//! member's doors — a conversation's effort, naming it, dropping a
//! message, deleting it, stopping its running turn, and the user's
//! defaults.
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
