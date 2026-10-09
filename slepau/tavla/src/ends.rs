//! Axum endpoints: generated chart serving, upstream passthrough, and the
//! member's doors — a conversation's effort, naming it, who is in it,
//! dropping a message, deleting it, exporting it, stopping its running
//! turn, and the user's defaults.
//!
//! Reads are views on the stream (`crate::socket`); these are the writes.
//! Every write saves, bumps `seq` and pings, so every device settles on
//! the same view.

use std::{collections::HashSet, time::Duration};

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
use common::{models::Asked, utils::REGEX_USERNAME};
use serde::Deserialize;
use tokio_util::io::ReaderStream;

use crate::{
	config::data_dir,
	conversation::{self, Room, spine, view},
	once, proxy,
	serve::AppState,
	settings, socket,
	types::Role,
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
	/// **The room's people** (`docs/tavla.md` §1): the usernames who share
	/// this conversation. The list is whole — a name left out is out of the
	/// room — and **you are in it**: the picker is not how you leave your own
	/// chat, so a list without the sender is refused with a sentence rather
	/// than written down (a room you are not in is one you cannot open).
	#[serde(default)]
	pub members: Option<Vec<String>>,
	/// **Whether the box is one of the room's people** (`docs/tavla.md` §0):
	/// taken out, it does not answer here. The people are set by
	/// [`ConversationPatch::members`] and this says whether the box stays.
	#[serde(default)]
	pub assistant: Option<bool>,
}

/// What the plain message door takes (`docs/tavla.md` §2): a person's words,
/// the files they attached, and the id their device minted for the message.
/// A message may be files and no words — and it may be the first thing said in
/// a room the picker just made, in which case the body carries the room
/// ([`born_room`]) and the message is the send that starts the chat.
#[derive(Debug, Deserialize, Default)]
pub struct MessageBody {
	#[serde(default)]
	pub text: String,
	#[serde(default)]
	pub attachments: Vec<crate::types::Attachment>,
	/// **The message this one answers** (`Message::reply_to`): the node key of the
	/// target — a *reference*, never the answered words. This door is the one a
	/// room's non-mention message takes (`docs/tavla.md` §2, the web client's
	/// `DOOR_PLAIN`), so the pointer has to ride it exactly as it rides a turn
	/// (`proxy::chat_endpoint`); a key that names no node here is dropped below.
	#[serde(default)]
	pub reply_to: Option<String>,
	/// The device's own id for this message. A retry that carries one the box
	/// has already saved is a no-op (`crate::once`, `docs/tavla.md` §9 P8).
	#[serde(default)]
	pub client_id: Option<String>,
	/// **The people a room is born with**, when this message is the first thing
	/// said in it: the same two fields the OpenAI door takes
	/// ([`crate::types::ChatRequest`]), read only where the conversation is
	/// minted. A room of people with the box in it, from a plain message, and
	/// the box still says nothing — being born is not being addressed
	/// (`docs/tavla.md` §0).
	#[serde(default)]
	pub members: Option<Vec<String>>,
	#[serde(default)]
	pub assistant: Option<bool>,
	/// **The name the room is born with**: read with [`MessageBody::members`],
	/// only where this message mints the conversation, and cleaned exactly as a
	/// rename is ([`born_title`]).
	#[serde(default)]
	pub title: Option<String>,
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

fn bad_member() -> Response {
	(
		StatusCode::BAD_REQUEST,
		"Those aren't usernames I can put in a room.",
	)
		.into_response()
}

fn room_needs_you() -> Response {
	(
		StatusCode::BAD_REQUEST,
		"You're in this chat — you can't take yourself out.",
	)
		.into_response()
}

/// The refusal a member reads in a *room* reaching outside their own words
/// with `drop` (`docs/tavla.md` §2): there is somebody else in the chat, and
/// the line is not the sender's. Bad request, the status this door's other
/// refusals use ([`room_needs_you`], [`bad_effort`]): the sender is a member
/// here, so nothing is concealed and the answer is one sentence about the act.
fn not_yours() -> Response {
	(
		StatusCode::BAD_REQUEST,
		"That message isn't yours to delete.",
	)
		.into_response()
}

/// The `drop` key names a node this conversation does not read: not on the
/// path to the head — nobody's, so no author question is reached.
fn not_in_conversation() -> Response {
	(
		StatusCode::NOT_FOUND,
		"That message isn't in this conversation.",
	)
		.into_response()
}

/// **The room a body starts a conversation with** (`docs/tavla.md` §1/§9 step
/// 4): the people a device picked, resolved into what a new conversation is
/// born with — the canonical order, and **the owner always in it**
/// (`docs/tavla.md` §1: a room you are not in is one you cannot open, and a
/// device that names a room has no business naming one it cannot be in).
///
/// `Ok(None)` is a body that says nothing about a room — every plain OpenAI
/// client, and the assistant's own chat: the new conversation keeps the
/// fold's special case, untouched.
///
/// The refusals are the PATCH door's, said the same way: a name that can't be
/// a username is a sentence, never a folder `materialize` would warn about on
/// every box forever — and a fact cannot be taken back, so a bad name is
/// refused before it becomes one.
// The `Err` half is axum's `Response` — this door's answer type, the shape
// its routes are written in. Boxing it for a size lint would respell the
// signature for a memory hint.
#[allow(
	clippy::result_large_err,
	reason = "the Err half is axum's Response, the door's answer type — boxing it respells the route"
)]
pub(crate) fn born_room(
	members: Option<&[String]>,
	assistant: Option<bool>,
	owner: &str,
) -> Result<Option<(Vec<String>, bool)>, Response> {
	if members.is_none() && assistant.is_none() {
		return Ok(None);
	}
	let names = members.unwrap_or_default();
	if !names.iter().all(|name| REGEX_USERNAME.is_match(name)) {
		return Err(bad_member());
	}
	let mut room = Room::canonical(names);
	room.insert(owner.to_string());
	Ok(Some((
		room.into_iter().collect(),
		assistant.unwrap_or(true),
	)))
}

/// **The name a room is born with** (`docs/tavla.md` §1/§9 step 4): the
/// picker's own field, read exactly where [`born_room`] is — the same send, the
/// same mint, so a group is named once and never needs a second request after
/// it. A name is not a room: a body that carries one and no people mints
/// nothing (its 404 stands), and on a chat this box already holds a name is
/// `PATCH /conversations/{id}`'s (`ConversationPatch::title`). The words go
/// through the same [`view::clean_title`] a rename obeys, so a field left to
/// whitespace is no name here either — the room is named after its first words
/// instead, exactly as every group was before this field.
pub(crate) fn born_title(title: Option<&str>) -> Option<String> {
	title.and_then(view::clean_title)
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

/// `PATCH /conversations/{id}` — change the effort, name it, set who is in it,
/// or drop a message. Any member may: the room's name, the room's effort and
/// the room's people are the room's (`docs/tavla.md` §2). A `drop` is the
/// narrow one: in a **room** a person may take only **their own** message out —
/// another member's line, and the box's answers, are not theirs to take
/// ([`not_yours`]) — while a chat with nobody else in it is all the person's,
/// the box's answers included.
///
/// Refused while the conversation is answering: the running turn holds
/// the tree in memory and would write over the change at its next save.
///
/// A non-member is answered exactly as a stranger is — 404, never 403,
/// and nothing about the room (`conversation::open_conversation`). A
/// conversation nobody has saved yet is nothing to change: rooms are *born*
/// by the send that starts them (`docs/tavla_sync.md`, Send; the two doors
/// carry the room in the body that mints the chat), so this door only ever
/// edits a chat that exists.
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
	if let Some(names) = &patch.members {
		if !names.iter().all(|name| REGEX_USERNAME.is_match(name)) {
			return bad_member();
		}
		// The canonical order, whatever order the door was handed: the fold
		// compares the list as a set (`Room::canonical`), and the file writes
		// the same bytes for every replica.
		let room = Room::canonical(names);
		// **You stay in your own room** (`docs/tavla.md` §1): a list without the
		// sender — an empty one included — is refused with a sentence rather
		// than written down. A room you are not in is one you cannot open, and
		// this is not the door a person leaves by.
		if room.is_empty() {
			return (StatusCode::BAD_REQUEST, "A chat needs somebody in it.").into_response();
		}
		if !room.contains(&user.user) {
			return room_needs_you();
		}
		tree.metrics.members = Some(room.into_iter().collect());
	}
	if let Some(assistant) = patch.assistant {
		tree.metrics.assistant = Some(assistant);
	}
	if let Some(effort) = &patch.effort {
		if !settings::valid_effort(effort) {
			return bad_effort();
		}
		tree.metrics.effort = Some(effort.clone());
	}
	if let Some(title) = &patch.title {
		tree.metrics.title = view::clean_title(title);
	}
	if let Some(key) = &patch.drop {
		// **Whose words come out** (`docs/tavla.md` §2): in a chat with nobody
		// else in it the whole read is the person's to tidy, the box's answers
		// included, exactly as it always was. A **room** — somebody else's name
		// in `members`, whatever the box's own place beside it is — keeps the
		// narrow rule: only the author takes their own message out, so a node
		// that is not a person's (`Role::User`) or is not the sender's is
		// refused here, before the read moves and before anything is saved.
		let others = tree
			.metrics
			.room(&user.user)
			.members
			.iter()
			.any(|member| member != &user.user);
		if others {
			let Some(node) = tree.node_by_key(key).map(|i| &tree.nodes[i]) else {
				return not_in_conversation();
			};
			if node.message.role != Role::User || node.author != user.user {
				return not_yours();
			}
		}
		// The span itself is the tree's ([`ConversationTree::drop_message`]),
		// and its own edge is what keeps a room's other lines safe: a person's
		// span ends at the next *person's* line, so what leaves the read is
		// this one message and the box's answers it brought.
		if !tree.drop_message(key) {
			return not_in_conversation();
		}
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
///
/// **A file nothing can read is still its owner's to take away.** Every other
/// door reads the transcript first, so a conversation this box won't parse — a
/// leftover from before the writer signed a person's line
/// (`conversation::markdown::unreadable_reason`) — was un-deletable exactly as
/// it was unreadable: the drawer skipped it and this door answered 404. The
/// read path is not bent to open it: the door asks the two questions apart,
/// *is the file here and unreadable* ([`conversation::unreadable_copy`]) and
/// *does the log let this member touch it* ([`conversation::holds_member`]),
/// so a readable file, and a copy in a room the asker is not in, still answer
/// the 404 a stranger gets.
pub async fn delete_conversation(
	State(app): State<AppState>,
	Extension(user): Extension<UserClaims>,
	Path(id): Path<String>,
) -> Response {
	if !socket::valid_id(&id) {
		return bad_id();
	}
	// The two walls, asked apart (`conversation::open_conversation` is both at
	// once, and its read is what refuses a damaged file).
	let unreadable_here = conversation::unreadable_copy(&user.user, &id)
		&& conversation::holds_member(app.writer.as_ref(), &user.user, &id);
	if conversation::open_conversation(app.writer.as_ref(), &user.user, &id).is_none()
		&& !unreadable_here
	{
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
	if unreadable_here {
		log::warn!(
			"deleting conversation {id}: its file does not read, so nothing can open or export it"
		);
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
		// transcript stopped answering (`docs/tavla.md` §2). The box is the
		// author of that ending, so nobody is left out of the wake.
		let author = view::assistant_name();
		socket::ping_room(
			app.writer.as_ref(),
			&id,
			&turn.user,
			"conversations",
			Some(&author),
		);
		socket::ping_room(
			app.writer.as_ref(),
			&id,
			&turn.user,
			&format!("conversations/{id}"),
			Some(&author),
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
/// **A chat is born through a send** (`docs/tavla_sync.md`, Send) — and the
/// picker's first line in a room is a plain one, so this door is a birthing
/// door too: a device-minted id nobody has saved, carrying the room its device
/// picked ([`born_room`]), is the room's first save, and the box is not
/// addressed by it. Everything else stays exactly as it was: a well-formed id
/// nobody has saved with no room in the body has nothing to add a line to (it
/// answers the 404 a stranger gets, so an offline queue carries only chats
/// that exist), and a conversation this box already holds is untouched by
/// either field — membership changes go through `PATCH` there.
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
	let mut tree =
		match conversation::open_conversation(app.writer.as_ref(), &user.user, &id) {
			Some(tree) => tree,
			None => {
				let born = match born_room(body.members.as_deref(), body.assistant, &user.user) {
					Ok(Some(born)) => born,
					Ok(None) => return not_found(),
					Err(refusal) => return refusal,
				};
				// A name this box already holds — under anybody's file, or in the
				// log — is not a new chat, and is nobody's to open here.
				if !conversation::is_u32_proquint(&id)
					|| spine::held_room(app.writer.as_ref(), &id).is_some()
				{
					return not_found();
				}
				let mut tree = conversation::ConversationTree::new(
					id.clone(),
					conversation::ClientMetrics::default(),
				);
				tree.metrics.members = Some(born.0);
				tree.metrics.assistant = Some(born.1);
				// **The name the picker gave it** (`born_title`): the same mint, and
				// the same reading — one save, one room, named once.
				tree.metrics.title = born_title(body.title.as_deref());
				tree
			},
		};
	if let Some(client_id) = body.client_id.as_deref().filter(|id| once::usable(id))
		&& app.recent.seen(&id, client_id)
	{
		// The message is already in the log; the retry only wants to hear
		// that it is. Ping again, so a device that missed the first ping
		// settles its view and lets the ghost go — the writer's own device
		// above all: the socket leg reaches every member, and it is only the
		// wake that skips the hand that wrote it (`socket::ping_room`).
		socket::ping_room(
			app.writer.as_ref(),
			&id,
			&user.user,
			"conversations",
			Some(&user.user),
		);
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
	let mut message = crate::types::Message::user(body.text).with_attachments(files);
	// **A reply to nothing is no reference**: one home for the rule, so this door
	// and the model door cannot drift (`ConversationTree::drop_a_reply_to_nothing`).
	message.reply_to = body.reply_to;
	if let Some(key) = tree.drop_a_reply_to_nothing(&mut message) {
		log::warn!("conversation {id}: reply_to {key} names no node here; dropping it");
	}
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
/// about anybody else's place.
///
/// A mark that **moved** does two things. It pings **the member's own devices
/// only** — a read state is nobody else's business, so this is the one ping
/// that is not for the room, and the pusher leaves the reader's own endpoint
/// out of it (`common::push::news`: they made this write, so it arms no wake).
/// And it settles the room for them ([`common::push::settle`]): their *other*
/// devices are rung to fetch and take their own bubble down — or, when a wake
/// for this room is still waiting out its window, cancelled before it dials,
/// because a phone that was never told holds no bubble to take down.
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
		// The member's own live sockets hear the mark — a read state is nobody
		// else's business, so this is the one ping that is not for the room.
		// It carries the reader as its author, so the pusher resolves them out
		// (`common::push::news`) and arms no wake of its own: the reader is
		// caught up by definition, and it is their *other* devices `settle`
		// rings.
		socket::ping(&user.user, "conversations", Some(&user.user));
		// **A read is itself a reason to ring the member's devices.** One that
		// has not looked yet may be holding a bubble for this room, and one
		// whose wake is still waiting out its window must not be rung at all:
		// `settle` tells the two apart (`common::push::settle`).
		common::push::settle(
			common::push::Audience::Users(HashSet::from([user.user.clone()])),
			&id,
		);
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

/// `GET /conversations/{id}` — **the id as an address**.
///
/// tavla has no standalone page, so the shell opened on the room *is* the
/// page: this 307 is how a pasted `/x/{id}` reaches it
/// (`talebox/src/web/resolve.rs` knocks here), and the browser follows the
/// redirect to `/app/tavla?c={id}` with the room already open.
///
/// Membership is [`conversation::open_conversation`], the same check the
/// export door makes, so somebody else's chat — or a room this member is
/// not in — is the same 404, never a 403.
pub async fn get_conversation(
	State(app): State<AppState>,
	Extension(user): Extension<UserClaims>,
	Path(id): Path<String>,
) -> Response {
	if !socket::valid_id(&id) {
		return bad_id();
	}
	let Some(_tree) = conversation::open_conversation(app.writer.as_ref(), &user.user, &id)
	else {
		return not_found();
	};
	(StatusCode::TEMPORARY_REDIRECT, [(
		header::LOCATION,
		format!("/app/tavla?c={id}"),
	)])
		.into_response()
}

/// `GET /messages/{key}` — **a node key as an address**.
///
/// The door's `/x/{id}` asks here for a four-quint id that may be a message
/// (`talebox/src/web/resolve.rs`): the member's own logs are walked for the
/// conversation that draws the key (`view::conversation_holding`), and the
/// answer is a 307 that opens the shell on that chat **at that message**
/// (`?c={id}&n={key}`) — the same redirect the conversation face makes, with
/// the message's own leg added.
///
/// A key no conversation of theirs draws — another member's chat, a key
/// nothing minted — is the same 404 the export door makes, never a 403 and
/// never a word about whose it is. A key that is no node key's shape is a
/// 400 before any file is opened.
pub async fn get_message(
	State(app): State<AppState>,
	Extension(user): Extension<UserClaims>,
	Path(key): Path<String>,
) -> Response {
	if !conversation::markdown::is_node_key(&key) {
		return bad_id();
	}
	let Some(id) = view::conversation_holding(&user.user, &key) else {
		return not_found();
	};
	// The same membership the conversation face checks: the log's last word
	// takes a room away from a member it let go, so a stale copy a crash left
	// behind is not a chat this key opens.
	if conversation::open_conversation(app.writer.as_ref(), &user.user, &id).is_none() {
		return not_found();
	}
	(StatusCode::TEMPORARY_REDIRECT, [(
		header::LOCATION,
		format!("/app/tavla?c={id}&n={key}"),
	)])
		.into_response()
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
	let markdown = match conversation::markdown::to_markdown(&tree) {
		Ok(markdown) => markdown,
		Err(why) => {
			// The file could not be rendered as bytes this box reads back;
			// saying so beats handing back a file that lies (`to_markdown`
			// names the conversation and the node).
			log::warn!("export: {why}");
			return (StatusCode::INTERNAL_SERVER_ERROR, "Couldn't render that.")
				.into_response();
		},
	};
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
	let upstream = match state.config.upstream_url() {
		Asked::Model(row) => format!("{}{path}", row.url),
		// This door has no model to forward to, and the sentence is the answer
		// — the same one a turn gives (`proxy::dial_url`).
		Asked::None => {
			return (StatusCode::SERVICE_UNAVAILABLE, proxy::NO_MODEL).into_response();
		},
		Asked::Refused(why) => {
			return (StatusCode::SERVICE_UNAVAILABLE, why).into_response();
		},
	};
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
		conversation::{ClientMetrics, ConversationTree},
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
			writer: Some(spine::Writer::new(spine, "box".into())),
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
		// The home first: `saved` below writes a transcript under
		// `crate::config::data_dir`, which is read before `test_env::state`
		// would take this process's own.
		common::test_env::own_home();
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

	/// **The id as an address**: a member's own conversation answers the 307
	/// that opens the shell on it — through the real router, so a route
	/// registered under the wrong path or without its gate fails here rather
	/// than in a browser. An id nobody has is the same 404 a stranger gets,
	/// and a path that isn't an id is refused before any file is looked at.
	#[tokio::test]
	async fn a_conversation_id_redirects_to_the_shell_on_its_room() {
		use std::sync::Arc;

		use axum::{
			body::Body,
			http::{Request, StatusCode},
		};
		use tower::ServiceExt;

		crate::test_env::init();
		// A fixture name of its own: `saved` derives the id from the text, so
		// reusing `cara` here would race the export door's own cell over one
		// file (both `forget` it at the end).
		let user = "tinker";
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

		let ask = |cookie: Option<String>, ip: &'static str, uri: String| {
			let mut request = Request::builder()
				.method("GET")
				.uri(uri)
				// What nginx sets: the limiter's key, without which the key
				// extractor answers 500 rather than any refusal here.
				.header("x-real-ip", ip);
			if let Some(cookie) = cookie {
				request = request.header("cookie", cookie);
			}
			request.body(Body::empty()).unwrap()
		};
		let cookie = |user: &str| Some(format!("auth={}", crate::test_env::token(user)));

		let response = app
			.clone()
			.oneshot(ask(
				cookie(user),
				"10.3.3.3",
				format!("/tavla/conversations/{id}"),
			))
			.await
			.unwrap();
		assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
		let location = response
			.headers()
			.get(header::LOCATION)
			.and_then(|v| v.to_str().ok())
			.unwrap_or_default()
			.to_string();
		assert_eq!(location, format!("/app/tavla?c={id}"));

		// Another member: the chat is not theirs, and whether it exists is
		// nobody's business — the same 404, never a 403.
		let response = app
			.clone()
			.oneshot(ask(
				cookie("wren"),
				"10.3.3.4",
				format!("/tavla/conversations/{id}"),
			))
			.await
			.unwrap();
		assert_eq!(response.status(), StatusCode::NOT_FOUND);
		// An id-shaped token nobody has is simply nobody's — `valid_id` only
		// bars path separators, so the 400 below needs one.
		let response = app
			.clone()
			.oneshot(ask(
				cookie(user),
				"10.3.3.5",
				"/tavla/conversations/nope".to_string(),
			))
			.await
			.unwrap();
		assert_eq!(response.status(), StatusCode::NOT_FOUND);
		// A path that isn't an id is refused before any file is looked at.
		let response = app
			.clone()
			.oneshot(ask(
				cookie(user),
				"10.3.3.6",
				"/tavla/conversations/..".to_string(),
			))
			.await
			.unwrap();
		assert_eq!(response.status(), StatusCode::BAD_REQUEST);
		forget(user);
	}

	/// **A message key as an address**: the door's `/x/` knocks on
	/// `/tavla/messages/{key}` for a four-quint id that may be a message
	/// (`talebox/src/web/resolve.rs`), and the answer is the 307 that opens
	/// the shell on the chat that draws the key **at that message**. A key in a
	/// chat the caller is not in — or a key nothing draws — is the same 404,
	/// and a path that is no node key is refused before any file is looked at.
	#[tokio::test]
	async fn a_message_key_redirects_to_the_shell_on_its_chat_at_that_message() {
		use axum::{
			body::Body,
			http::{Request, StatusCode},
		};
		use tower::ServiceExt;

		crate::test_env::init();
		let (state, _dir) = boxed("message_face");
		let (anna, bob) = ("mf_anna", "mf_bob");
		forget(anna);
		forget(bob);
		let id = crate::conversation::u32_to_proquint(0x4D50_00FF);
		let tree = room(&state, &id, anna, &[anna, bob], "the lake photo please");
		// A saved node wears the four-quint key a link carries (`spine::node_key`).
		let key = tree.nodes[0].key.clone();
		assert!(crate::conversation::markdown::is_node_key(&key));

		let app = crate::serve::router(state.clone());
		let ask = |cookie: Option<String>, ip: &'static str, uri: String| {
			let mut request = Request::builder()
				.method("GET")
				.uri(uri)
				.header("x-real-ip", ip);
			if let Some(cookie) = cookie {
				request = request.header("cookie", cookie);
			}
			request.body(Body::empty()).unwrap()
		};
		let cookie = |user: &str| Some(format!("auth={}", crate::test_env::token(user)));

		// The caller's own chat, by a key one of its messages wears: the shell
		// on that room, the key riding `n=`.
		let response = app
			.clone()
			.oneshot(ask(
				cookie(anna),
				"10.4.4.1",
				format!("/tavla/messages/{key}"),
			))
			.await
			.unwrap();
		assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
		let location = response
			.headers()
			.get(header::LOCATION)
			.and_then(|v| v.to_str().ok())
			.unwrap_or_default()
			.to_string();
		assert_eq!(location, format!("/app/tavla?c={id}&n={key}"));

		// A member of the room is in it too: the key is theirs to open.
		let response = app
			.clone()
			.oneshot(ask(
				cookie(bob),
				"10.4.4.2",
				format!("/tavla/messages/{key}"),
			))
			.await
			.unwrap();
		assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);

		// Somebody the room never held: not their chat, so not found — and no
		// word about whether it exists (the same 404, never a 403).
		let response = app
			.clone()
			.oneshot(ask(
				cookie("mf_wren"),
				"10.4.4.3",
				format!("/tavla/messages/{key}"),
			))
			.await
			.unwrap();
		assert_eq!(response.status(), StatusCode::NOT_FOUND);

		// A well-formed key no message of theirs wears is nobody's address.
		let response = app
			.clone()
			.oneshot(ask(
				cookie(anna),
				"10.4.4.4",
				"/tavla/messages/babab_babab_babab_babab".to_string(),
			))
			.await
			.unwrap();
		assert_eq!(response.status(), StatusCode::NOT_FOUND);

		// A path that is no node key's shape is refused before any file is read.
		let response = app
			.clone()
			.oneshot(ask(
				cookie(anna),
				"10.4.4.5",
				"/tavla/messages/nope".to_string(),
			))
			.await
			.unwrap();
		assert_eq!(response.status(), StatusCode::BAD_REQUEST);
		forget(anna);
		forget(bob);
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

	/// **A room is born by the send that starts it** (`docs/tavla.md` §1/§9
	/// step 4, `docs/tavla_sync.md` Send): a room's first line is a plain one —
	/// nobody is addressed yet — so the plain door mints the chat when the body
	/// carries the people its device picked. The room lands in the canonical
	/// order with **you always in it**, the box's place as the body says, and
	/// **the model is not touched**: being born is not being addressed (§0).
	///
	/// **The name rides the same send** (`ends::born_title`): the picker's own
	/// field, read where the room is minted, through the same `clean_title` a
	/// rename obeys — so a group is named once, at the birth, and a name on a
	/// chat the box already holds is the `PATCH` door's (`§2`).
	///
	/// A plain line with no room in it is still the stranger's 404 — a chat that
	/// is not a picked room is born by the OpenAI door, whose reply is an answer
	/// — so an offline queue still carries only chats that exist.
	#[tokio::test]
	async fn a_room_is_born_by_the_plain_send_that_starts_it() {
		let (state, _dir) = boxed("room_born");
		let (anna, bob) = ("born_anna", "born_bob");
		forget(anna);
		forget(bob);
		let post = |id: &str, body: serde_json::Value, user: &str| {
			let body: MessageBody = serde_json::from_value(body).unwrap();
			let state = state.clone();
			let id = id.to_string();
			let user = user.to_string();
			async move {
				post_message(State(state), Extension(claims(&user)), Path(id), Json(body)).await
			}
		};
		let id = crate::conversation::u32_to_proquint(0x0A0A_0002);

		// Nobody has saved this id, and the body names no room: a stranger's 404 —
		// **a name is not a room**, so a body that carries one and no people mints
		// nothing either (`born_title` is read where `born_room` is).
		let response = post(
			&id,
			serde_json::json!({ "text": "hello?", "title": "a name, and nobody in it" }),
			anna,
		)
		.await;
		assert_eq!(response.status(), StatusCode::NOT_FOUND);

		// The picker's first line: the room rides it, and the receipt is the one
		// every device's ghost dies on (`docs/tavla_sync.md`, Send). The picker's
		// field named it too, with a name the door has to clean (the extra spaces
		// are the field's, not the room's).
		let response = post(
			&id,
			serde_json::json!({
				"text": "morning all",
				"members": [bob, anna, anna],
				"title": "  the lake   plan ",
			}),
			anna,
		)
		.await;
		assert_eq!(response.status(), StatusCode::ACCEPTED);
		let receipt: serde_json::Value =
			serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
				.unwrap();
		assert_eq!(receipt["conversation"], serde_json::json!(id));
		assert!(
			receipt["seq"].as_u64().unwrap_or(0) >= 1,
			"the message is a save: {receipt}"
		);

		// The log's word: the room in the canonical order, the sender in it, the
		// box in it (the fold's own default), and the line attributed.
		let room_held = held(&state, &id).expect("the room is in the log");
		assert_eq!(
			room_held
				.room
				.members
				.iter()
				.map(String::as_str)
				.collect::<Vec<_>>(),
			vec![anna, bob],
			"sorted, no duplicates, the sender among them"
		);
		assert!(
			room_held.room.assistant,
			"the box is in a room unless taken out"
		);
		assert_eq!(room_held.tree.nodes.len(), 1, "the line landed");
		assert_eq!(room_held.tree.nodes[0].author, anna);
		// **The name the picker gave it**, cleaned exactly as a rename is: one
		// line, trimmed (`view::clean_title`) — and it is a register the file
		// keeps, so every member's copy says the same room by the same name.
		assert_eq!(
			room_held.tree.metrics.title.as_deref(),
			Some("the lake plan")
		);
		// One file each, both saying the same room — materialized on this box.
		for user in [anna, bob] {
			let file = std::fs::read_to_string(copy(user, &id)).unwrap_or_default();
			assert!(
				file.contains(&format!("members: {anna}, {bob}")),
				"{user}: {file}"
			);
		}

		// **Once the room exists, the body's room is ignored** (`docs/tavla.md`
		// §1): membership is the `PATCH` door's from then on, whichever member
		// sends — and so is the name, for the same reason: a register is written
		// where it is changed (§2), never by a send that happens to carry one
		// (§1's rename is the settings screen's `PATCH`).
		let response = post(
			&id,
			serde_json::json!({ "text": "and again", "members": [bob], "title": "not the name" }),
			bob,
		)
		.await;
		assert_eq!(response.status(), StatusCode::ACCEPTED);
		assert_eq!(
			held(&state, &id).unwrap().tree.metrics.title.as_deref(),
			Some("the lake plan"),
			"a send does not rename a room"
		);
		assert_eq!(
			held(&state, &id)
				.unwrap()
				.room
				.members
				.iter()
				.map(String::as_str)
				.collect::<Vec<_>>(),
			vec![anna, bob],
			"a send does not shrink a room"
		);

		// A name that can't be a folder is a sentence, and the chat stays unsaved.
		let bad = crate::conversation::u32_to_proquint(0x0A0A_0003);
		let response = post(
			&bad,
			serde_json::json!({ "text": "hi", "members": ["not a name"] }),
			anna,
		)
		.await;
		assert_eq!(response.status(), StatusCode::BAD_REQUEST);
		let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
		assert_eq!(
			String::from_utf8(body.to_vec()).unwrap(),
			"Those aren't usernames I can put in a room."
		);
		assert!(held(&state, &bad).is_none(), "a refusal writes nothing");

		// …and the box can be left out of a room from its very first word.
		let us = crate::conversation::u32_to_proquint(0x0A0A_0004);
		let response = post(
			&us,
			serde_json::json!({ "text": "just us", "members": [bob], "assistant": false }),
			anna,
		)
		.await;
		assert_eq!(response.status(), StatusCode::ACCEPTED);
		assert!(!held(&state, &us).unwrap().room.assistant);

		for user in [anna, bob] {
			forget(user);
		}
	}

	/// **The room's people are the door's** (`docs/tavla.md` §1/§2/§9 step 4):
	/// `PATCH` sets them on a conversation this member has, in the canonical
	/// order however the list was spelled, and says whether the box stays among
	/// them. The same list again lands no fact at all.
	///
	/// The refusals are sentences and they write nothing: a name that can't be a
	/// username, a list with nobody in it, and a list that leaves **you** out —
	/// a room you are not in is one you cannot open, and this is not the door a
	/// person leaves by. A non-member is answered the stranger's 404, and a
	/// conversation nobody has saved is nothing to change (the doors that mint
	/// are the sends).
	#[tokio::test]
	async fn the_patch_door_sets_the_rooms_people_and_the_boxes_place() {
		let (state, _dir) = boxed("room_door");
		let (anna, bob) = ("room_anna", "room_bob");
		forget(anna);
		forget(bob);
		let id = crate::conversation::u32_to_proquint(0x0A0A_0001);
		let patch = |body: serde_json::Value, user: &str| {
			let body: ConversationPatch = serde_json::from_value(body).unwrap();
			let state = state.clone();
			let id = id.clone();
			let user = user.to_string();
			async move {
				patch_conversation(State(state), Extension(claims(&user)), Path(id), Json(body))
					.await
			}
		};

		// An id nobody has saved is nothing to change: rooms are born by the
		// sends that start them, not by a patch (`docs/tavla_sync.md`, Send).
		let response = patch(serde_json::json!({ "members": [anna, bob] }), anna).await;
		assert_eq!(response.status(), StatusCode::NOT_FOUND);

		room(&state, &id, anna, &[anna], "first words");
		// The room's people, set by a member: canonical order, the box's place
		// said in the same breath.
		let response = patch(
			serde_json::json!({ "members": [bob, anna, bob], "assistant": false }),
			anna,
		)
		.await;
		assert_eq!(response.status(), StatusCode::OK);
		let room_held = held(&state, &id).expect("the room is in the log");
		assert_eq!(
			room_held
				.room
				.members
				.iter()
				.map(String::as_str)
				.collect::<Vec<_>>(),
			vec![anna, bob],
			"sorted, no duplicates"
		);
		assert!(!room_held.room.assistant, "the box was taken out");
		// One file each, both saying the same room — materialized on this box.
		for user in [anna, bob] {
			let file = std::fs::read_to_string(copy(user, &id)).unwrap_or_default();
			assert!(
				file.contains(&format!("members: {anna}, {bob}")),
				"{user}: {file}"
			);
		}
		// The same room again moves nothing: the registers already say so.
		let landed = state.writer.as_ref().unwrap().spine.rlock().facts().len();
		let response = patch(
			serde_json::json!({ "members": [anna, bob], "assistant": false }),
			bob,
		)
		.await;
		assert_eq!(response.status(), StatusCode::OK);
		assert_eq!(
			state.writer.as_ref().unwrap().spine.rlock().facts().len(),
			landed,
			"a room that is already this one writes nothing down"
		);

		// A name that isn't a username is a sentence — refused, not landed for
		// `materialize` to warn about on every box forever.
		let refusal = |response: Response| async move {
			(
				response.status(),
				String::from_utf8(
					to_bytes(response.into_body(), usize::MAX)
						.await
						.unwrap()
						.to_vec(),
				)
				.unwrap(),
			)
		};
		let response =
			patch(serde_json::json!({ "members": [anna, "not a name"] }), anna).await;
		assert_eq!(
			refusal(response).await,
			(
				StatusCode::BAD_REQUEST,
				"Those aren't usernames I can put in a room.".to_string()
			)
		);
		// Nobody at all, and *you* left out: both are a room you could not open.
		let response = patch(serde_json::json!({ "members": [] }), anna).await;
		assert_eq!(
			refusal(response).await,
			(
				StatusCode::BAD_REQUEST,
				"A chat needs somebody in it.".to_string()
			)
		);
		let response = patch(serde_json::json!({ "members": [bob] }), anna).await;
		assert_eq!(
			refusal(response).await,
			(
				StatusCode::BAD_REQUEST,
				"You're in this chat — you can't take yourself out.".to_string()
			)
		);
		assert_eq!(
			held(&state, &id).unwrap().room.members.len(),
			2,
			"a refusal writes nothing"
		);

		// A room this member is not in answers the stranger's 404, from either
		// member's device.
		let outsider = "room_outsider";
		forget(outsider);
		let response = patch(serde_json::json!({ "members": [outsider] }), outsider).await;
		assert_eq!(response.status(), StatusCode::NOT_FOUND);
		// The member's own effort and name still go through the same door — and
		// `assistant` alone is a change of the box's place, people untouched.
		let response = patch(
			serde_json::json!({ "effort": "off", "assistant": true }),
			bob,
		)
		.await;
		assert_eq!(response.status(), StatusCode::OK);
		let room_held = held(&state, &id).unwrap();
		assert_eq!(room_held.tree.metrics.effort.as_deref(), Some("off"));
		assert!(room_held.room.assistant, "back in, the people as they were");
		assert_eq!(room_held.room.members.len(), 2);

		for user in [anna, bob] {
			forget(user);
		}
	}

	/// **In a room, only the author takes their own words out** (`docs/tavla.md`
	/// §2): the `drop` a `PATCH` carries is checked against the node's role and
	/// author before the read moves, so a member cannot drop another member's
	/// line — and the span a person *may* drop stops at the next person's line,
	/// so their own drop leaves the rest of the room's lines standing
	/// (`ConversationTree::drop_message`).
	///
	/// A refusal is checked here the way the door promises: the sentence a
	/// person reads names the act, and the file and the head do not move.
	#[tokio::test]
	async fn a_room_drops_a_line_only_its_author_said() {
		let (state, _dir) = boxed("drop_own_line");
		let (anna, bob) = ("drop_anna", "drop_bob");
		forget(anna);
		forget(bob);
		// The room as the doors write it: anna's line and the answer it brought,
		// bob's line, and the answer to that — three speakers in one tree.
		let id = crate::conversation::u32_to_proquint(0x0A0A_0002);
		let mut tree = ConversationTree::new(id.clone(), ClientMetrics::default());
		let ask = tree.add_node(None, Message::user("anna asks about the lake"));
		tree.nodes[ask].author = anna.to_string();
		let said = tree.add_node(
			Some(ask),
			Message::assistant(Some("the box on the lake".into())),
		);
		tree.nodes[said].author = "box".to_string();
		let theirs = tree.add_node(Some(said), Message::user("bob says hello"));
		tree.nodes[theirs].author = bob.to_string();
		let back = tree.add_node(
			Some(theirs),
			Message::assistant(Some("the box says hello".into())),
		);
		tree.nodes[back].author = "box".to_string();
		tree.set_head(Some(back));
		tree.metrics.members = Some(vec![anna.to_string(), bob.to_string()]);
		tree.metrics.assistant = Some(true);
		crate::conversation::save_conversation(state.writer.as_ref(), anna, &mut tree)
			.unwrap();
		let keys: Vec<String> = [ask, said, theirs, back]
			.iter()
			.map(|&i| tree.nodes[i].key.clone())
			.collect();

		let patch = |body: serde_json::Value, user: &str| {
			let body: ConversationPatch = serde_json::from_value(body).unwrap();
			let state = state.clone();
			let id = id.clone();
			let user = user.to_string();
			async move {
				patch_conversation(State(state), Extension(claims(&user)), Path(id), Json(body))
					.await
			}
		};
		let answer = |response: Response| async move {
			(
				response.status(),
				String::from_utf8(
					to_bytes(response.into_body(), usize::MAX)
						.await
						.unwrap()
						.to_vec(),
				)
				.unwrap(),
			)
		};
		let file = || std::fs::read_to_string(copy(anna, &id)).unwrap();
		let head = || held(&state, &id).unwrap().tree.metrics.head.clone();
		let (before, before_head) = (file(), head());

		// Bob reaches for anna's line: the sentence, and nothing written.
		let response = patch(serde_json::json!({ "drop": keys[0] }), bob).await;
		assert_eq!(
			answer(response).await,
			(
				StatusCode::BAD_REQUEST,
				"That message isn't yours to delete.".to_string()
			)
		);
		// The box's own answer is not a person's to take, in a room either —
		// not even for the person whose line brought it.
		let response = patch(serde_json::json!({ "drop": keys[1] }), anna).await;
		assert_eq!(response.status(), StatusCode::BAD_REQUEST);
		assert_eq!(file(), before, "a refusal writes nothing");
		assert_eq!(head(), before_head, "and leaves the head where it was");
		// A key this conversation does not read is the 404 it always was.
		let response = patch(serde_json::json!({ "drop": "nope" }), anna).await;
		assert_eq!(
			answer(response).await,
			(
				StatusCode::NOT_FOUND,
				"That message isn't in this conversation.".to_string()
			)
		);

		// Her own line: it leaves the read with the answer it brought, and the
		// tail — bob's line and the answer to it — stands where it was.
		let response = patch(serde_json::json!({ "drop": keys[0] }), anna).await;
		assert_eq!(response.status(), StatusCode::OK);
		let read = to_bytes(response.into_body(), usize::MAX).await.unwrap();
		let read: serde_json::Value = serde_json::from_slice(&read).unwrap();
		let texts: Vec<&str> = read["messages"]
			.as_array()
			.expect("a transcript")
			.iter()
			.filter_map(|m| m["content"].as_str())
			.collect();
		assert_eq!(
			texts,
			vec!["bob says hello", "the box says hello"],
			"her line and the answer it brought left the read; bob's line stands"
		);
		assert_eq!(head(), before_head, "the read still ends where it did");
		assert_ne!(file(), before, "her own drop is written down");
		// The span's edge, said the tree's way: bob's line is the very node it
		// was — the move kept the key every device keys its log by.
		assert!(
			held(&state, &id)
				.unwrap()
				.tree
				.node_by_key(&keys[2])
				.is_some(),
			"the tail is the same node, under the same key"
		);

		for user in [anna, bob] {
			forget(user);
		}
	}

	/// **A chat with nobody else in it is the person's own** (`docs/tavla.md`
	/// §2): the box's answers are hers to tidy here, and a drop of one takes
	/// its whole run and leaves the question — while her own line goes too,
	/// taking the answer it brought (the span, `ConversationTree::drop_message`,
	/// whose edge is the next person's line).
	#[tokio::test]
	async fn a_one_to_one_with_the_box_is_hers_to_tidy() {
		let (state, _dir) = boxed("drop_own_line_pair");
		let anna = "drop_pair_anna";
		forget(anna);
		let id = crate::conversation::u32_to_proquint(0x0A0A_0003);
		let mut tree = ConversationTree::new(id.clone(), ClientMetrics::default());
		let ask = tree.add_node(None, Message::user("the lake photo please"));
		tree.nodes[ask].author = anna.to_string();
		// The answer is a run of two nodes (text, tool result): it leaves the
		// read whole, the way the view folds it.
		let said = tree.add_node(Some(ask), Message::assistant(Some("here it is".into())));
		tree.nodes[said].author = "box".to_string();
		let shown = tree.add_node(
			Some(said),
			Message::assistant(Some("one more thing".into())),
		);
		tree.nodes[shown].author = "box".to_string();
		let more = tree.add_node(Some(shown), Message::user("and the news?"));
		tree.nodes[more].author = anna.to_string();
		tree.set_head(Some(more));
		crate::conversation::save_conversation(state.writer.as_ref(), anna, &mut tree)
			.unwrap();
		let (ask_key, shown_key, more_key) = (
			tree.nodes[ask].key.clone(),
			tree.nodes[shown].key.clone(),
			tree.nodes[more].key.clone(),
		);

		let patch = |key: &str| {
			let body = ConversationPatch {
				drop: Some(key.to_string()),
				..Default::default()
			};
			let state = state.clone();
			let id = id.clone();
			async move {
				patch_conversation(State(state), Extension(claims(anna)), Path(id), Json(body))
					.await
			}
		};
		let texts = |response: Response| async move {
			let read = to_bytes(response.into_body(), usize::MAX).await.unwrap();
			let read: serde_json::Value = serde_json::from_slice(&read).unwrap();
			read["messages"]
				.as_array()
				.expect("a transcript")
				.iter()
				.filter_map(|m| m["content"].as_str().map(String::from))
				.collect::<Vec<String>>()
		};
		let head = || held(&state, &id).unwrap().tree.metrics.head.clone();

		// Her answer: allowed here, whole run and all, and the question it
		// answered stands where it was.
		let response = patch(&shown_key).await;
		assert_eq!(response.status(), StatusCode::OK);
		assert_eq!(texts(response).await, vec![
			"the lake photo please",
			"and the news?"
		]);
		assert_eq!(
			head(),
			Some(more_key.clone()),
			"the read still ends at her line"
		);

		// Her own line, and only itself leaves — nothing follows it now.
		let response = patch(&more_key).await;
		assert_eq!(response.status(), StatusCode::OK);
		assert_eq!(texts(response).await, vec!["the lake photo please"]);
		assert_eq!(head(), Some(ask_key.clone()), "back to the question");

		forget(anna);
	}

	/// **Two people are a room, box or no box** (`docs/tavla.md` §2): the rule
	/// is the *people* in the chat, not the box's own place among them, so a
	/// one-to-one with no assistant in it still refuses somebody else's line.
	#[tokio::test]
	async fn two_people_with_no_box_between_them_still_drop_only_their_own() {
		let (state, _dir) = boxed("drop_pair_people");
		let (anna, bob) = ("drop_people_anna", "drop_people_bob");
		forget(anna);
		forget(bob);
		let id = crate::conversation::u32_to_proquint(0x0A0A_0004);
		let mut tree = ConversationTree::new(id.clone(), ClientMetrics::default());
		let hers = tree.add_node(None, Message::user("anna says the first thing"));
		tree.nodes[hers].author = anna.to_string();
		let his = tree.add_node(Some(hers), Message::user("bob says the second"));
		tree.nodes[his].author = bob.to_string();
		tree.set_head(Some(his));
		tree.metrics.members = Some(vec![anna.to_string(), bob.to_string()]);
		tree.metrics.assistant = Some(false);
		crate::conversation::save_conversation(state.writer.as_ref(), anna, &mut tree)
			.unwrap();
		let (hers_key, his_key) = (tree.nodes[hers].key.clone(), tree.nodes[his].key.clone());

		let patch = |body: serde_json::Value, user: &str| {
			let body: ConversationPatch = serde_json::from_value(body).unwrap();
			let state = state.clone();
			let id = id.clone();
			let user = user.to_string();
			async move {
				patch_conversation(State(state), Extension(claims(&user)), Path(id), Json(body))
					.await
			}
		};
		let file = || std::fs::read_to_string(copy(anna, &id)).unwrap();
		let head = || held(&state, &id).unwrap().tree.metrics.head.clone();
		let (before, before_head) = (file(), head());

		// Bob reaching for anna's line: the room's refusal, and nothing written.
		let response = patch(serde_json::json!({ "drop": hers_key }), bob).await;
		assert_eq!(response.status(), StatusCode::BAD_REQUEST);
		let refusal = to_bytes(response.into_body(), usize::MAX).await.unwrap();
		assert_eq!(
			String::from_utf8(refusal.to_vec()).unwrap(),
			"That message isn't yours to delete."
		);
		assert_eq!(file(), before, "a refusal writes nothing");
		assert_eq!(head(), before_head, "and leaves the head where it was");

		// Her own line: allowed, and bob's line after it stands.
		let response = patch(serde_json::json!({ "drop": hers_key }), anna).await;
		assert_eq!(response.status(), StatusCode::OK);
		let read = to_bytes(response.into_body(), usize::MAX).await.unwrap();
		let read: serde_json::Value = serde_json::from_slice(&read).unwrap();
		let texts: Vec<&str> = read["messages"]
			.as_array()
			.expect("a transcript")
			.iter()
			.filter_map(|m| m["content"].as_str())
			.collect();
		assert_eq!(texts, vec!["bob says the second"]);
		assert_eq!(head(), Some(his_key.clone()));

		for user in [anna, bob] {
			forget(user);
		}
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

	/// **A reply in a room is a reference like any other** (the owner's ruling,
	/// 2026-10-04: a reply names the message it answers, `Message::reply_to`) —
	/// and this is the door a room's non-mention message takes, so without the
	/// field here a room's reply is silently dropped before the bar can draw
	/// (the audit's headline wire hole, `docs/tavla.md` §2). The key that names
	/// nothing is dropped with the words still landing: one rule, both doors
	/// (`ConversationTree::drop_a_reply_to_nothing`).
	#[tokio::test]
	async fn a_plain_message_carries_a_reply_and_drops_one_that_names_nothing() {
		let (state, _dir) = boxed("reply_door");
		forget("rd_cara");
		forget("rd_dave");
		let (cara, dave) = ("rd_cara", "rd_dave");
		let id = crate::conversation::u32_to_proquint(0x4D50_0004);
		let tree = room(
			&state,
			&id,
			cara,
			&[cara, dave],
			"when is the lake photo from?",
		);
		let asked = tree.nodes[0].key.clone();

		let post = |body: serde_json::Value, user: &str| {
			let body: MessageBody = serde_json::from_value(body).unwrap();
			let state = state.clone();
			let id = id.clone();
			let user = user.to_string();
			async move {
				post_message(State(state), Extension(claims(&user)), Path(id), Json(body)).await
			}
		};

		// The reply: the target's key, kept — in the tree the log folds and in the
		// file every member's copy carries, so a reload draws the same bar.
		let response = post(
			serde_json::json!({ "text": "the boat one", "reply_to": asked }),
			dave,
		)
		.await;
		assert_eq!(response.status(), StatusCode::ACCEPTED);
		let folded = held(&state, &id).unwrap().tree;
		assert_eq!(
			folded.nodes.last().unwrap().message.reply_to.as_deref(),
			Some(asked.as_str()),
			"the pointer rides the room's own door too"
		);
		let file = std::fs::read_to_string(copy(dave, &id)).unwrap();
		assert!(
			file.contains(&format!("[Reply: {asked}] the boat one")),
			"and the file says so: {file}"
		);

		// A key nothing answers: dropped, and the words still land.
		let response = post(
			serde_json::json!({ "text": "and the mountain one", "reply_to": "zuzuz_zuzuz" }),
			dave,
		)
		.await;
		assert_eq!(response.status(), StatusCode::ACCEPTED);
		let after = held(&state, &id).unwrap().tree;
		let last = &after.nodes.last().unwrap().message;
		assert_eq!(last.reply_to, None, "never a dangling pointer");
		assert_eq!(last.content.as_deref(), Some("and the mountain one"));
		let file = std::fs::read_to_string(copy(dave, &id)).unwrap();
		assert!(
			!file.contains("[Reply: zuzuz_zuzuz]"),
			"nor a clause the reader cannot resolve: {file}"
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

	/// **A file nothing can read is still the owner's to delete.** Every door
	/// reads the transcript first (`conversation::open_conversation`), so a chat
	/// this box won't parse — a leftover from before the writer signed a
	/// person's line — was un-deletable exactly as it was unreadable. The read
	/// path is not bent for it: the door asks the two walls apart, *is the file
	/// here and unreadable* and *does the log let this member touch it*.
	#[tokio::test]
	async fn an_unreadable_transcript_is_still_its_owners_to_delete() {
		use axum::{
			body::Body,
			http::{Request, StatusCode},
		};
		use tower::ServiceExt;

		crate::test_env::init();
		let (state, _dir) = boxed("unreadable_delete");
		// Names of their own: the data folder is the whole tree's, so a cell
		// that reused a neighbour's fixture name would delete its files
		// (`common::test_env::process_dir` pins only the keys).
		let (anna, bob) = ("dmg_anna", "dmg_bob");
		// A failed earlier run's residue is not this cell's fixture.
		forget(anna);
		forget(bob);
		let app = crate::serve::router(state.clone());
		let ask = |method: &'static str, id: &str, user: &str| {
			let request = Request::builder()
				.method(method)
				.uri(format!("/tavla/conversations/{id}"))
				.header("cookie", format!("auth={}", crate::test_env::token(user)))
				.header("x-real-ip", "10.10.0.1")
				.body(Body::empty())
				.unwrap();
			app.clone().oneshot(request)
		};
		// The shape from before there were speakers: keys, and a person's line
		// with no name. Nothing in the log, and nothing on this box can read it.
		let unreadable = |id: &str| {
			format!(
				"# Conversation {id}\n\ncreated: 1\nupdated: 2\nturns: 1\nbranches: 1\nseq: 2\n\n\
				 ## Main\nuser      [1 babab]: hi\nassistant [2 babac]: hello\n"
			)
		};

		// Her own copy of a conversation the log never held: hers to take away.
		let id = crate::conversation::u32_to_proquint(0x40D1_0001);
		std::fs::create_dir_all(copy(anna, &id).parent().unwrap()).unwrap();
		std::fs::write(copy(anna, &id), unreadable(&id)).unwrap();
		assert!(
			crate::conversation::open_conversation(state.writer.as_ref(), anna, &id).is_none(),
			"the read path still refuses it"
		);
		let response = ask("DELETE", &id, anna).await.unwrap();
		assert_eq!(response.status(), StatusCode::OK);
		assert!(!copy(anna, &id).exists(), "and the file is gone");

		// **The membership wall stands.** A copy a crash left in bob's folder,
		// for a room the log says he is not in, is not his — unreadable or not.
		let id = crate::conversation::u32_to_proquint(0x40D1_0002);
		room(&state, &id, anna, &[anna], "a room bob is not in");
		std::fs::create_dir_all(copy(bob, &id).parent().unwrap()).unwrap();
		std::fs::write(copy(bob, &id), unreadable(&id)).unwrap();
		let response = ask("DELETE", &id, bob).await.unwrap();
		assert_eq!(
			response.status(),
			StatusCode::NOT_FOUND,
			"a room bob is not in tells him nothing, unreadable copy or not"
		);
		assert!(copy(bob, &id).exists(), "and his copy is where it was");
		assert!(copy(anna, &id).exists(), "the room's own copy is untouched");

		forget(anna);
		forget(bob);
	}
}
