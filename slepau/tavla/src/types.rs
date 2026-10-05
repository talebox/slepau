//! Shared message and wire types (OpenAI chat-completion shapes).

use std::str::FromStr;

use common::proquint::Quintable;
use serde::{Deserialize, Serialize};

// ============================================================================
// String Utilities
// ============================================================================

/// UTF-8-safe single-line preview of `s`: newlines flattened, cut at `max`
/// characters with `...` appended when something was cut — so at most
/// `max + 3` characters, because the `max` a call site passes is the words it
/// wants to keep, not the length of the string it gets back (`view::preview_of`,
/// `proxy::REPLY_QUOTE_CHARS` both read it that way).
pub fn truncate_preview(s: &str, max: usize) -> String {
	let flat = s.replace('\n', " ");
	match flat.char_indices().nth(max) {
		Some((idx, _)) => format!("{}...", &flat[..idx]),
		None => flat,
	}
}

/// The most one tool result may add to the tree, the prompt and the wire.
/// A shell command can print megabytes and a page fetched for the model can
/// be longer than the whole conversation; past this the model gets the head
/// and a tail that says what was cut.
pub const TOOL_RESULT_MAX: usize = 64 * 1024;

/// Cut `s` down to [`TOOL_RESULT_MAX`], on a character boundary, with
/// `…[truncated]` where the rest was.
pub fn cap_tool_result(s: String) -> String {
	if s.len() <= TOOL_RESULT_MAX {
		return s;
	}
	let mut cut = TOOL_RESULT_MAX;
	while !s.is_char_boundary(cut) {
		cut -= 1;
	}
	format!("{}\n…[truncated]", &s[..cut])
}

// ============================================================================
// Message Types
// ============================================================================

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
	System,
	User,
	Assistant,
	Tool,
}

impl Role {
	pub fn as_str(&self) -> &'static str {
		match self {
			Role::System => "system",
			Role::User => "user",
			Role::Assistant => "assistant",
			Role::Tool => "tool",
		}
	}
}

impl std::fmt::Display for Role {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		// `f.pad` so width specifiers like `{:<9}` work.
		f.pad(self.as_str())
	}
}

impl FromStr for Role {
	type Err = String;

	fn from_str(s: &str) -> Result<Self, Self::Err> {
		match s {
			"system" => Ok(Role::System),
			"user" => Ok(Role::User),
			"assistant" => Ok(Role::Assistant),
			"tool" => Ok(Role::Tool),
			other => Err(format!("unknown role: {}", other)),
		}
	}
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ToolCall {
	pub id: String,
	#[serde(rename = "type")]
	pub tool_type: String,
	pub function: FunctionCall,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FunctionCall {
	pub name: String,
	pub arguments: String,
}

/// A file the user attached to a message.
///
/// **The bytes are not here.** They are a media record in kurji
/// (`/kurji/<id>`), uploaded by the person whose message carries it, and kept
/// alive by this conversation's claim on the id (`crate::claims` scans the
/// saved file for exactly that route). The tree keeps the reference; the
/// markdown line keeps a `[File: …]` clause; and only the prompt ever holds
/// the bytes — as an inline part, when the model can read them
/// (`crate::attachments`).
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Attachment {
	/// The media record's proquint id, as [`media_id`] spells it.
	pub id: String,
	/// What the file was called when it was attached — a label for the
	/// transcript and the prompt. **Not where its type is read from**: the tree
	/// keeps no mime, and a name is the uploader's word, so what a file *is*
	/// comes from the box that holds it ([`crate::attachments`]).
	pub name: String,
}

/// Whether `raw` names a media record, spelled the way this box spells them:
/// a canonical proquint of a u64 — lowercase letters in groups of five, `_`
/// between them, exactly the spelling `crate::claims` finds in a saved file.
///
/// Canonical on purpose. `u64::from_quint` also takes `-` as a separator, and
/// an id spelled that way fetches fine but is invisible to the registry that
/// keeps the bytes alive — GC bait. One spelling, checked at one door.
pub fn media_id(raw: &str) -> bool {
	let groups: Vec<&str> = raw.split('_').collect();
	groups.len() == 4
		&& groups
			.iter()
			.all(|g| g.len() == 5 && g.bytes().all(is_quint_letter))
		&& u64::from_quint(raw).is_ok()
}

/// One message's files, made fit to keep: every id has to name a record this
/// box holds ([`media_id`]), and one file is one file — the same id twice (a
/// part *and* a field, or twice over) would be fetched and inlined twice.
///
/// One home for the refusal, because there are two doors that take files now:
/// [`Message`]'s own deserializer, and the plain message door
/// (`ends::post_message`, `docs/tavla.md` §2).
pub fn check_attachments(files: &mut Vec<Attachment>) -> Result<(), String> {
	for file in files.iter() {
		if !media_id(&file.id) {
			return Err(
				"A message's files have to be records this box keeps: upload the \
				file to /kurji/ first, then send its id as `attachments` (or as an \
				image_url of /kurji/<id>)."
					.to_string(),
			);
		}
	}
	let mut seen = std::collections::HashSet::new();
	files.retain(|f| seen.insert(f.id.clone()));
	Ok(())
}

/// The 20 letters a proquint is written in (`REGEX_PROQUINT`'s class).
fn is_quint_letter(b: u8) -> bool {
	matches!(
		b,
		b'a'
			| b'i'
			| b'o'
			| b'u'
			| b'b'
			| b'd'
			| b'f'
			| b'g'
			| b'h'
			| b'j'
			| b'k'
			| b'l'
			| b'm'
			| b'n'
			| b'p'
			| b'r'
			| b's'
			| b't'
			| b'v'
			| b'z'
	)
}

impl Attachment {
	/// The route that serves it — what the transcript links and what the
	/// registry claims.
	pub fn url(&self) -> String { format!("/kurji/{}", self.id) }

	/// The file's lowercased extension.
	fn extension(&self) -> String {
		self
			.name
			.rsplit_once('.')
			.map(|(_, e)| e.to_ascii_lowercase())
			.unwrap_or_default()
	}

	/// Whether the *name* says picture — the prompt's `!` only.
	///
	/// **A guess about a word, never a decision about a file.** A model that
	/// cannot see the bytes reads the markdown `![name](/kurji/id)` and knows a
	/// picture was attached; whether the bytes *are* a picture is kurji's word
	/// about the record, not the uploader's about the name (`crate::attachments`
	/// reads the served type for that). The transcript used to read this too and
	/// no longer does: it asks the record ([`crate::conversation::view`]'s
	/// `AttachmentView`).
	pub fn is_image(&self) -> bool {
		matches!(
			self.extension().as_str(),
			"png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "avif" | "heic"
		)
	}
}

#[derive(Debug, Serialize, Clone)]
pub struct Message {
	pub role: Role,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub content: Option<String>,
	/// Thinking the model emitted for this message.
	///
	/// It is part of the message on both sides. In the tree it is kept — the
	/// transcript shows it on every device, and the markdown format carries it
	/// in a `[Thinking: …]` clause — so nothing has to remember it on the side.
	/// **Upstream it rides the whole prompt**: a step's own thinking goes back
	/// with that step (`execute_tool_batch`, whose loop is a token-exact
	/// continuation of what the engine already holds) and every earlier turn's
	/// goes back with *its* turn (`inject_params`), so the model reads its own
	/// past reasoning about this conversation (the owner's ruling, 2026-10-04:
	/// *history thinking ALWAYS reaches upstream*). The one thing that never
	/// arrives this way is a *client's* own `reasoning_content`, dropped at the
	/// door (`proxy::chat_endpoint`).
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reasoning_content: Option<String>,
	/// Files this message carries — the user's uploads, as media ids. Part of
	/// the message like its text: saved in the tree, shown on every device,
	/// and resolved into the prompt per turn (`crate::attachments`).
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub attachments: Vec<Attachment>,
	/// **The message this one answers** — the node key of its target
	/// (`conversation::tree::ConversationNode::key`), and a *reference, never a
	/// copy*: the saved file keeps the key (`conversation::markdown`), the box
	/// resolves it against the tree (`conversation::view::project`), and the
	/// prompt derives the quoted line from the tree every turn
	/// (`proxy::inject_params`). Nothing goes stale, because nothing is copied.
	///
	/// It belongs to a **user** message only: replying is the person's own act,
	/// and the box's own answers never carry one — the deserializer below keeps
	/// it on a `user` line and drops it anywhere else, so the tree has one
	/// spelling of it too. A key that names no node is cleared at the door
	/// (`proxy::sync_conversation_tree`); a target that leaves the path
	/// *later* — deleted, or forked onto a branch the read no longer walks — is
	/// the view's business: it reads `gone`, and the prompt writes no clause.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reply_to: Option<String>,
	/// A name a *client* put on its message (OpenAI's `name`). Nothing the box
	/// writes sets it: a call's name rides the assistant step that declared it,
	/// and a tool result keeps its call id ([`Message::tool`]). A message that
	/// arrives with one keeps it — the prompt is the client's to spell.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub name: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub tool_calls: Option<Vec<ToolCall>>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub tool_call_id: Option<String>,
}

/// What a client may send as `content`: a string, or OpenAI's parts array.
///
/// The array is the one plain clients speak for pictures. Only parts that
/// name a record we already hold are taken — a `/kurji/<id>` the user owns —
/// because everything else would mean either storing a foreign URL or
/// fetching it, and neither is this door's business. Inline base64 is
/// refused with the sentence below: the bytes belong in kurji, uploaded from
/// the client that has them.
impl<'de> Deserialize<'de> for Message {
	fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
		use serde::de::Error;

		#[derive(Deserialize)]
		struct Wire {
			role: Role,
			#[serde(default)]
			content: Option<Content>,
			#[serde(default)]
			reasoning_content: Option<String>,
			#[serde(default)]
			attachments: Vec<Attachment>,
			#[serde(default)]
			reply_to: Option<String>,
			#[serde(default)]
			name: Option<String>,
			#[serde(default)]
			tool_calls: Option<Vec<ToolCall>>,
			#[serde(default)]
			tool_call_id: Option<String>,
		}

		#[derive(Deserialize)]
		#[serde(untagged)]
		enum Content {
			Text(String),
			Parts(Vec<Part>),
		}

		#[derive(Deserialize)]
		#[serde(tag = "type", rename_all = "snake_case")]
		enum Part {
			Text { text: String },
			ImageUrl { image_url: ImageUrl },
		}

		#[derive(Deserialize)]
		#[serde(untagged)]
		enum ImageUrl {
			Object { url: String },
			Url(String),
		}

		let wire = Wire::deserialize(d)?;
		let (content, mut attachments) = match wire.content {
			None => (None, Vec::new()),
			Some(Content::Text(t)) => (Some(t), Vec::new()),
			Some(Content::Parts(parts)) => {
				let mut text = String::new();
				let mut files = Vec::new();
				for part in parts {
					match part {
						Part::Text { text: t } => text.push_str(&t),
						Part::ImageUrl { image_url } => {
							let url = match image_url {
								ImageUrl::Object { url } | ImageUrl::Url(url) => url,
							};
							// A `data:` URL carries the bytes inline, in a format no one
							// here chose. A model reads jpeg or png only
							// (`attachments::for_model`), and this door never transcodes:
							// the bytes belong in kurji, which stores them and can
							// convert them. Refused with the format named, never
							// forwarded.
							if let Some(rest) = url.strip_prefix("data:") {
								let mime = rest.split(|c| c == ';' || c == ',').next().unwrap_or("");
								return Err(D::Error::custom(format!(
									"an inline `{mime}` picture isn't taken: upload the file to \
									 /kurji/ and send its id, and the box stores it and \
									 converts it to the jpeg or png a model reads."
								)));
							}
							// A part names a record, and nothing else: no foreign URL is
							// fetched, and inline base64 has nowhere to land. The id is
							// validated below with every other one, so both spellings of
							// "attach this file" get the same sentence.
							let id = url
								.strip_prefix("/kurji/")
								.or_else(|| url.strip_prefix("/media/"))
								.unwrap_or(&url);
							files.push(Attachment {
								id: id.to_string(),
								name: id.to_string(),
							});
						},
					}
				}
				(Some(text).filter(|t| !t.is_empty()), files)
			},
		};
		attachments.extend(wire.attachments);
		check_attachments(&mut attachments).map_err(D::Error::custom)?;
		// **Replying is a person's act** ([`Message::reply_to`]): the key rides
		// a `user` line and nowhere else — the box's own answers never name the
		// message they answer, and a client's `reply_to` on an assistant frame
		// is a reference to keep nowhere.
		let reply_to = match wire.role {
			Role::User => wire.reply_to,
			_ => None,
		};
		Ok(Message {
			role: wire.role,
			content,
			reasoning_content: wire.reasoning_content,
			attachments,
			reply_to,
			name: wire.name,
			tool_calls: wire.tool_calls,
			tool_call_id: wire.tool_call_id,
		})
	}
}

impl Message {
	pub fn new(role: Role, content: Option<String>) -> Self {
		Self {
			role,
			content,
			reasoning_content: None,
			attachments: Vec::new(),
			reply_to: None,
			name: None,
			tool_calls: None,
			tool_call_id: None,
		}
	}

	/// Attach files to this message (the user's uploads, by media id).
	pub fn with_attachments(mut self, attachments: Vec<Attachment>) -> Self {
		self.attachments = attachments;
		self
	}

	pub fn system(content: impl Into<String>) -> Self {
		Self::new(Role::System, Some(content.into()))
	}

	pub fn user(content: impl Into<String>) -> Self {
		Self::new(Role::User, Some(content.into()))
	}

	pub fn assistant(content: Option<String>) -> Self {
		Self::new(Role::Assistant, content)
	}

	/// Assistant message that declares tool calls, optionally with content the
	/// model produced before calling (e.g. "Here's your chart! <tool_call>…").
	pub fn assistant_tool_calls(content: Option<String>, calls: Vec<ToolCall>) -> Self {
		Self {
			tool_calls: Some(calls),
			..Self::new(Role::Assistant, content.filter(|c| !c.is_empty()))
		}
	}

	/// A tool's answer, paired with the call it answers.
	///
	/// **No `name`.** The tree's own record of a tool result is the file's line,
	/// `tool [ts key <call id>]: result` (`conversation::markdown`), which keeps
	/// the id and nothing else — and the prompt is rebuilt from the tree
	/// (`inject_params`) on every turn after the one that called. A field only
	/// the live request carried would be a byte of the prompt that changes the
	/// moment the turn ends, and the upstream re-reads everything after a byte
	/// like that (`docs/tavla_sync.md` §Thinking). A call's name is the assistant
	/// step's above it.
	pub fn tool(call_id: impl Into<String>, content: String) -> Self {
		Self {
			tool_call_id: Some(call_id.into()),
			..Self::new(Role::Tool, Some(content))
		}
	}

	/// Attach the model's thinking for this message (dropped when empty).
	pub fn with_reasoning(mut self, reasoning: Option<String>) -> Self {
		self.reasoning_content = reasoning.filter(|r| !r.is_empty());
		self
	}

	/// True for traffic the client cannot echo back in its history: tool
	/// results, and assistant messages with no text at all — a bare tool call,
	/// or a step that only thought before the turn ended. Used when matching a
	/// client-supplied history onto the conversation tree.
	pub fn is_ephemeral(&self) -> bool {
		self.role == Role::Tool
			|| (self.role == Role::Assistant
				&& self.content.as_deref().is_none_or(str::is_empty))
	}
}

/// Where in the conversation tree a request continues from.
///
/// Clients that track node keys (see `ConversationNode::key`) send one of these
/// instead of replaying their whole history, so the proxy never has to guess the
/// insertion point by comparing message text.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Anchor {
	/// Stable key of the node this request continues from.
	pub node: String,
	/// Fork at `node` instead of continuing the newest chain below it. Set when
	/// the user edits, retries, or deletes: the old thread stays as a branch.
	#[serde(default)]
	pub branch: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ChatRequest {
	pub messages: Vec<Message>,
	#[serde(default)]
	pub tools: Option<Vec<serde_json::Value>>,
	/// Server-side conversation id (proquint) the client is continuing.
	/// Proxy-only: never forwarded upstream.
	#[serde(default, skip_serializing)]
	pub conversation: Option<String>,
	/// Insertion point in that conversation. Proxy-only.
	#[serde(default, skip_serializing)]
	pub anchor: Option<Anchor>,
	/// Answer at once with `202 {conversation, seq}` and run the turn in
	/// the background instead of streaming it on this body. The talebox UI
	/// watches the transcript view over `/tavla/stream` — the turn rides it
	/// as `pending`, whole on every ping. Proxy-only: never forwarded
	/// upstream.
	#[serde(default, skip_serializing)]
	pub detach: bool,
	/// The id the sending device minted for this message, when it sends one:
	/// a retry that carries an id the box has already saved is a no-op
	/// (`crate::once`, `docs/tavla.md` §9 P8). Optional, like `conversation`
	/// — a plain OpenAI client sends neither spelling and is answered every
	/// time, exactly as before. Proxy-only: never forwarded upstream.
	#[serde(default, skip_serializing)]
	pub client_id: Option<String>,
	/// **The people a room is born with** (`docs/tavla.md` §1/§9 step 4): the
	/// usernames a picker chose, sent with the message that starts the room.
	/// Read **only when the door mints the conversation** — a chat nobody has
	/// saved, under the id the device named — and ignored entirely on one this
	/// box already holds, where membership changes go through
	/// `PATCH /conversations/{id}`. The sender is always in the room, whatever
	/// the list says ([`crate::ends::born_room`]); everybody else is as named.
	/// Proxy-only: never forwarded upstream, and a body that says nothing about
	/// a room leaves the conversation exactly as it was (the special case,
	/// `docs/tavla.md` §1).
	#[serde(default, skip_serializing)]
	pub members: Option<Vec<String>>,
	/// **Whether the box is one of them** (`docs/tavla.md` §1): read with
	/// [`ChatRequest::members`] and only when the door mints the conversation.
	/// Omitted reads as the fold's own default, `true`.
	#[serde(default, skip_serializing)]
	pub assistant: Option<bool>,
	/// **The name the room is born with** (`docs/tavla.md` §1/§9 step 4): what
	/// the picker's own field said, sent with the message that starts the room.
	/// Read with [`ChatRequest::members`] and only where the door mints the
	/// conversation ([`crate::ends::born_title`]) — a name on a chat this box
	/// already holds is `PATCH /conversations/{id}`'s business
	/// (`crate::ends::ConversationPatch::title`), and a body that carries a name
	/// and no room mints nothing at all: a name is not a room. Proxy-only:
	/// never forwarded upstream.
	#[serde(default, skip_serializing)]
	pub title: Option<String>,
	#[serde(flatten)]
	pub extra: serde_json::Map<String, serde_json::Value>,
}

// SSE Parsing Structs

#[derive(Debug, Deserialize)]
pub struct Delta {
	pub content: Option<String>,
	pub reasoning_content: Option<String>,
	pub tool_calls: Option<Vec<DeltaToolCall>>,
}

#[derive(Debug, Deserialize)]
pub struct DeltaToolCall {
	pub index: u64,
	pub id: Option<String>,
	pub function: Option<DeltaFunction>,
}

#[derive(Debug, Deserialize)]
pub struct DeltaFunction {
	pub name: Option<String>,
	pub arguments: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct StreamChoice {
	pub delta: Delta,
}

#[derive(Debug, Deserialize)]
pub struct StreamResponse {
	pub choices: Vec<StreamChoice>,
}

// Non-streaming response types

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CompletionMessage {
	pub role: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub content: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reasoning_content: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub tool_calls: Option<Vec<ToolCall>>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CompletionChoice {
	pub index: u32,
	pub message: CompletionMessage,
	pub finish_reason: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CompletionResponse {
	pub id: String,
	pub object: String,
	pub created: u64,
	pub model: String,
	pub choices: Vec<CompletionChoice>,
	#[serde(flatten)]
	pub extra: serde_json::Map<String, serde_json::Value>,
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn test_truncate_preview_ascii() {
		assert_eq!(truncate_preview("hello", 10), "hello");
		assert_eq!(truncate_preview("hello world", 5), "hello...");
		assert_eq!(truncate_preview("a\nb", 10), "a b");
	}

	/// The cap keeps the head, never splits a character, and says so.
	#[test]
	fn a_tool_result_is_capped_on_a_character_boundary() {
		let small = "short".to_string();
		assert_eq!(
			cap_tool_result(small.clone()),
			small,
			"under the cap: whole"
		);

		let big = "x".repeat(TOOL_RESULT_MAX + 1);
		let capped = cap_tool_result(big);
		assert!(capped.starts_with(&"x".repeat(TOOL_RESULT_MAX)));
		assert!(capped.ends_with("…[truncated]"));

		// A multi-byte character straddling the cap is not split in half.
		// (`a` shifts every `é` to an odd offset, so the cap lands inside one.)
		let wide = format!("a{}", "é".repeat(TOOL_RESULT_MAX));
		assert_eq!(
			cap_tool_result(wide),
			format!("a{}\n…[truncated]", "é".repeat((TOOL_RESULT_MAX - 1) / 2))
		);
	}

	#[test]
	fn test_truncate_preview_multibyte() {
		// Must not panic on non-ASCII boundaries
		let s = "héllo wörld émoji 🦀🦀🦀";
		let t = truncate_preview(s, 5);
		assert!(t.starts_with("héllo"));
		let t2 = truncate_preview("🦀🦀🦀🦀", 2);
		assert_eq!(t2, "🦀🦀...");
	}

	#[test]
	fn test_role_serde_roundtrip() {
		let m = Message::user("hi");
		let json = serde_json::to_string(&m).unwrap();
		assert!(json.contains("\"role\":\"user\""));
		let back: Message = serde_json::from_str(&json).unwrap();
		assert_eq!(back.role, Role::User);
	}

	#[test]
	fn test_role_display_padding() {
		assert_eq!(format!("{:<9}", Role::User), "user     ");
		assert_eq!("assistant".parse::<Role>().unwrap(), Role::Assistant);
		assert!("bogus".parse::<Role>().is_err());
	}

	#[test]
	fn a_message_takes_a_string_or_openai_parts() {
		// The plain shape, and the parts array a vision client speaks.
		let m: Message = serde_json::from_value(serde_json::json!({
			"role": "user", "content": "look at this"
		}))
		.unwrap();
		assert_eq!(m.content.as_deref(), Some("look at this"));
		assert!(m.attachments.is_empty());

		let m: Message = serde_json::from_value(serde_json::json!({
			"role": "user",
			"content": [
				{ "type": "text", "text": "what is " },
				{ "type": "text", "text": "this?" },
				{ "type": "image_url",
					"image_url": { "url": "/kurji/hobab_dabab_kizuz_bogab" } },
			],
		}))
		.unwrap();
		assert_eq!(m.content.as_deref(), Some("what is this?"));
		assert_eq!(m.attachments.len(), 1);
		assert_eq!(m.attachments[0].id, "hobab_dabab_kizuz_bogab");
		assert_eq!(m.attachments[0].url(), "/kurji/hobab_dabab_kizuz_bogab");

		// A picture we don't hold is refused, with the sentence that says
		// where pictures come from.
		let err = serde_json::from_value::<Message>(serde_json::json!({
			"role": "user",
			"content": [{ "type": "image_url",
				"image_url": { "url": "https://example.com/cat.png" } }],
		}))
		.unwrap_err();
		assert!(err.to_string().contains("upload the file"), "{err}");

		// tavla's own field, alongside whatever the content was.
		let m: Message = serde_json::from_value(serde_json::json!({
			"role": "user", "content": "see attached",
			"attachments": [{ "id": "hobab_dabab_kizuz_bogab", "name": "cat.png" }],
		}))
		.unwrap();
		assert_eq!(m.attachments[0].name, "cat.png");
		assert!(m.attachments[0].is_image(), "the name says picture");
		assert!(
			!Attachment {
				id: "hobab_dabab_kizuz_bogab".into(),
				name: "notes.md".into()
			}
			.is_image(),
			"a name is a hint, and this one says words"
		);
	}

	/// A `data:` URL carries the bytes inline, in a format no one here chose.
	/// A model reads jpeg or png only (`attachments::for_model`), and this door
	/// never transcodes — the bytes belong in kurji, which stores and converts
	/// them. Refused at the door, named, never forwarded.
	#[test]
	fn an_inline_data_picture_is_refused_with_its_format_named() {
		let err = serde_json::from_value::<Message>(serde_json::json!({
			"role": "user",
			"content": [{ "type": "image_url",
				"image_url": { "url": "data:image/webp;base64,UklGRg==" } }],
		}))
		.unwrap_err();
		assert!(err.to_string().contains("image/webp"), "{err}");
		assert!(err.to_string().contains("/kurji/"), "{err}");
	}

	/// The door takes one spelling of "this record", and it is the one the
	/// claims registry can read back out of a saved file.
	#[test]
	fn a_file_has_to_name_a_record_we_spell_our_way() {
		let ask = |files: serde_json::Value| {
			serde_json::from_value::<Message>(serde_json::json!({
				"role": "user", "content": "see attached", "attachments": files,
			}))
		};
		let one = |id: &str| serde_json::json!([{ "id": id, "name": "cat.png" }]);

		assert!(ask(one("hobab_dabab_kizuz_bogab")).is_ok());
		for bad in [
			// A dashed spelling fetches fine and is invisible to the registry,
			// which reads `_`: the bytes would be GC bait.
			"hobab-dabab-kizuz-bogab",
			// Nothing but a media id — no path, no scheme, no short id.
			"../../stats",
			"https://example.com/cat.png",
			"babab",
		] {
			let err = ask(one(bad)).expect_err("refused at the door");
			assert!(
				err.to_string().contains("upload the file"),
				"{bad} should be told where files come from: {err}"
			);
		}

		// The same file twice is one attachment: it would otherwise be fetched
		// and inlined twice.
		let m = ask(serde_json::json!([
			{ "id": "hobab_dabab_kizuz_bogab", "name": "cat.png" },
			{ "id": "hobab_dabab_kizuz_bogab", "name": "cat copy.png" },
		]))
		.unwrap();
		assert_eq!(m.attachments.len(), 1);
	}

	/// **Replying is a person's act** ([`Message::reply_to`]): the key that
	/// names the message a line answers rides a `user` line, and nowhere else.
	#[test]
	fn only_a_person_s_message_keeps_a_reply() {
		let m: Message = serde_json::from_value(serde_json::json!({
			"role": "user", "content": "yes, the boat one", "reply_to": "babab",
		}))
		.unwrap();
		assert_eq!(m.reply_to.as_deref(), Some("babab"));

		// An assistant frame that carries one is not refused — a reference is
		// not an error — it is simply not the box's to keep.
		let m: Message = serde_json::from_value(serde_json::json!({
			"role": "assistant", "content": "sure.", "reply_to": "babab",
		}))
		.unwrap();
		assert_eq!(m.reply_to, None, "the box's answers answer nobody by name");

		// And it is on the wire only when there is one.
		let json = serde_json::to_string(&Message::user("hi")).unwrap();
		assert!(!json.contains("reply_to"), "{json}");
	}

	/// An `image_url` part is a picture the client is *saying* is one — the
	/// record's own type is what decides (kurji's word, `attachments.rs`).
	#[test]
	fn a_parts_array_and_the_attachments_field_are_one_list() {
		let m: Message = serde_json::from_value(serde_json::json!({
			"role": "user",
			"content": [
				{ "type": "image_url",
					"image_url": { "url": "/kurji/hobab_dabab_kizuz_bogab" } },
			],
			"attachments": [{ "id": "hobab_dabab_kizuz_bogab", "name": "cat.png" }],
		}))
		.unwrap();
		assert!(
			m.content.is_none(),
			"a message with only a file says nothing"
		);
		assert_eq!(m.attachments.len(), 1, "one file, named once");
	}

	#[test]
	fn test_message_constructors() {
		let m = Message::tool("id1", "{}".to_string());
		assert_eq!(m.role, Role::Tool);
		assert_eq!(m.tool_call_id.as_deref(), Some("id1"));
		assert!(m.is_ephemeral());

		let m = Message::assistant_tool_calls(None, vec![]);
		assert!(m.is_ephemeral());

		// Pre-tool content makes the message part of the visible conversation
		let m = Message::assistant_tool_calls(Some("Here's your chart!".into()), vec![]);
		assert!(!m.is_ephemeral());
		assert_eq!(m.content.as_deref(), Some("Here's your chart!"));

		let m = Message::assistant(Some("hi".into()));
		assert!(!m.is_ephemeral());

		// Thinking is not something a client's history can carry: a step that
		// only thought (or an empty assistant message) is skipped the same way.
		let m = Message::assistant(None).with_reasoning(Some("hmm".into()));
		assert!(m.is_ephemeral());
		assert!(Message::assistant(None).is_ephemeral());
		assert!(Message::assistant(Some(String::new())).is_ephemeral());
	}
}
