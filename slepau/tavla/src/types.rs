//! Shared message and wire types (OpenAI chat-completion shapes).

use std::str::FromStr;

use serde::{Deserialize, Serialize};

// ============================================================================
// String Utilities
// ============================================================================

/// UTF-8-safe single-line preview of `s`, at most `max` characters,
/// with newlines flattened and `...` appended when truncated.
pub fn truncate_preview(s: &str, max: usize) -> String {
	let flat = s.replace('\n', " ");
	match flat.char_indices().nth(max) {
		Some((idx, _)) => format!("{}...", &flat[..idx]),
		None => flat,
	}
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

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Message {
	pub role: Role,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub content: Option<String>,
	/// Thinking the model emitted for this message.
	///
	/// It is part of the message on both sides. In the tree it is kept — the
	/// transcript shows it on every device, and the markdown format carries it
	/// in a `[Thinking: …]` clause — so nothing has to remember it on the side.
	/// Upstream it is attached only to the steps of the turn in flight
	/// (`execute_tool_batch`), where the model's own last words have to come
	/// back verbatim for the prompt to stay a token-exact continuation of what
	/// the engine already holds; history goes without it (`inject_params`).
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reasoning_content: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub name: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub tool_calls: Option<Vec<ToolCall>>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub tool_call_id: Option<String>,
}

impl Message {
	pub fn new(role: Role, content: Option<String>) -> Self {
		Self {
			role,
			content,
			reasoning_content: None,
			name: None,
			tool_calls: None,
			tool_call_id: None,
		}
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

	pub fn tool(
		call_id: impl Into<String>,
		name: impl Into<String>,
		content: String,
	) -> Self {
		Self {
			name: Some(name.into()),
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
	fn test_message_constructors() {
		let m = Message::tool("id1", "weather", "{}".to_string());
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
