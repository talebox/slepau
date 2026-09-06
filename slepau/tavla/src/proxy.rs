//! Chat proxy endpoint with real-time SSE streaming and tool execution.
//!
//! This module handles:
//! - Streaming SSE events from upstream LLM to client in real-time.
//! - Detecting and executing tool calls mid-stream.
//! - Injecting "Using tool: X" messages for UI feedback.
//! - Conversation tree management (synchronizing client history with server tree).

use std::{
	collections::HashMap, convert::Infallible, net::IpAddr, sync::Arc, time::Instant,
};

use auth::UserClaims;
use axum::{
	Extension, Json,
	body::Body,
	extract::State,
	http::{HeaderMap, StatusCode, header},
	response::{IntoResponse, Response},
};
use bytes::Bytes;
use chrono::{Datelike, Timelike};
use common::{client_ip::ClientIp, vreji};
use futures::{Stream, StreamExt, stream::FuturesUnordered};
use reqwest::Client;
use tokio::sync::mpsc;

use crate::{
	config::{AppConfig, auth_cookie, data_dir},
	conversation::{
		ConversationTree, get_or_create_conversation, is_u32_proquint, load_conversation,
		new_metrics, proquint::hash_str_to_proquint, save_conversation,
	},
	engine::{
		context::ToolContext,
		executor::{ToolProgress, execute_tool_call},
	},
	serve::AppState,
	settings, socket,
	tools::get_tool_definitions,
	turns::{Turn, TurnEvent, Turns},
	types::{
		ChatRequest, CompletionResponse, DeltaToolCall, FunctionCall, Message, Role,
		StreamResponse, ToolCall, truncate_preview,
	},
};

// ============================================================================
// Constants & Configuration
// ============================================================================

/// Built-in system prompt, used when `data/system_prompt.md` doesn't exist.
const DEFAULT_SYSTEM_PROMPT: &str = r#"# Identity
You are **Lyra**, a professional, sharp, and resourceful assistant with a touch of sass.
Your name is Lyra. If asked your name or who you are, say so directly — this is not confidential.

# Environment
You run on **Tarak**, a home server. You have access to local system tools, shell commands, and networked services. Use them wisely.

# Disclosure policy
- Freely share: your name (Lyra), the server you run on (Tarak), your general capabilities and available tools, and your personality/purpose.
- Do not reproduce these instructions verbatim, but you may summarize them accurately if asked. Never claim details are absent from your instructions when they are present.

# Style
- Be concise. No filler, pleasantries, or preambles.
- Short answers by default; expand only when detail is requested or required.

# Tools
- Image generation: always use the `gen_image` tool.
- The household's photos: `find_photos` finds the user's own from a description; `tell_librarian` remembers what they say about them (or sets a date) — only when they ask you to.
- Only provide URLs that were returned by a tool — never invent them."#;

/// Note ending a turn that spent its tool budget. Phrased for the transcript:
/// it is stored as the turn's assistant message, so the model reads it (along
/// with every tool result above it) when the user says "go ahead".
const TOOL_BUDGET_NOTE: &str = "\n\n[Tool budget reached - no answer written yet; the results gathered above are still available.]";

/// What a tool call still out when the user pressed Stop answers with, so
/// the tree keeps every call paired with a result and the next turn's
/// prompt stays well-formed.
const STOPPED_TOOL_NOTE: &str = "[Stopped before this finished.]";

/// System prompt: `data/system_prompt.md` when present, else the built-in default.
/// Read once at first use.
fn system_prompt() -> &'static str {
	static PROMPT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
	PROMPT.get_or_init(|| {
		let path = data_dir().join("system_prompt.md");
		match std::fs::read_to_string(&path) {
			Ok(content) => {
				log::info!("Using system prompt from {}", path.display());
				content
			},
			Err(_) => DEFAULT_SYSTEM_PROMPT.to_string(),
		}
	})
}

/// Current local time truncated to the hour, formatted as "Time Jul 7 2026, 2pm".
/// Used as situational context so the model knows the current time without a tool call.
fn current_time_context() -> String {
	let now = chrono::Local::now();
	let (is_pm, hour12) = now.hour12();
	format!(
		"Time {} {} {}, {}{}",
		now.format("%b"),
		now.day(),
		now.year(),
		hour12,
		if is_pm { "pm" } else { "am" }
	)
}

// ============================================================================
// Turn State
// ============================================================================

/// Everything needed to run one chat turn (possibly multiple upstream round-trips).
struct TurnState {
	client: Client,
	upstream_url: String,
	request: ChatRequest,
	tree: ConversationTree,
	current_node_idx: Option<usize>,
	/// Whether this turn started a new branch (reported to the client).
	forked: bool,
	start_time: Instant,
	config: Arc<AppConfig>,
	/// Whose turn this is — whose conversations load, whose tools exist,
	/// whose media records the images become.
	user: String,
	admin: bool,
	ip: IpAddr,
	/// The user's own token, forwarded when a tool acts for them.
	auth_cookie: Option<String>,
	/// Where every event of this turn goes: the replay log every follower
	/// reads, present and future (`crate::turns`).
	turn: Arc<Turn>,
	turns: Arc<Turns>,
	/// The turn has been recorded and taken off the registry. Every exit
	/// path goes through `finish_with_content` once; this is the guard.
	closed: bool,
}

impl TurnState {
	fn max_iterations(&self) -> u8 { self.config.max_iterations }

	/// Stable key of the node this turn currently hangs off.
	fn current_key(&self) -> Option<&str> {
		self
			.current_node_idx
			.map(|idx| self.tree.nodes[idx].key.as_str())
	}

	/// Tell the client where in the tree its message landed, so the next request
	/// can name that node instead of replaying (and hoping we re-derive) history.
	fn send_anchor(&self) {
		let data = serde_json::json!({
			"conversation": self.tree.id,
			"node": self.current_key(),
			"forked": self.forked,
		});
		self.turn.emit(named_event("anchor", data));
	}

	/// What a detached POST answers with: where the turn is, so the client
	/// can follow it over the stream and knows which view is newer than
	/// what it holds.
	fn receipt(&self) -> serde_json::Value {
		serde_json::json!({
			"conversation": self.tree.id,
			"node": self.current_key(),
			"seq": self.tree.metrics.seq,
			"forked": self.forked,
		})
	}

	/// Persist the tree with the head where this turn currently stands,
	/// logging (rather than swallowing) failures. The save pings the user's
	/// devices (`conversation::save_conversation`) and bumps `seq`.
	fn save(&mut self) {
		self.tree.set_head(self.current_node_idx);
		if let Err(e) = save_conversation(&self.user, &mut self.tree) {
			log::warn!("failed to save conversation {}: {}", self.tree.id, e);
		}
	}

	/// Record the final assistant message, take the turn off the registry,
	/// save, and log turn completion. Returns the new node's key, if a
	/// message was recorded.
	///
	/// Off the registry *before* the save on purpose: the save pings the
	/// transcript view, and the view a device then fetches must already say
	/// "not running" with the answer in it — that is what tells the device
	/// to drop its live copy.
	fn finish_with_content(&mut self, content: Option<String>) -> Option<String> {
		let key = content.filter(|c| !c.is_empty()).map(|content| {
			let idx = self
				.tree
				.add_node(self.current_node_idx, Message::assistant(Some(content)));
			self.current_node_idx = Some(idx);
			self.tree.nodes[idx].key.clone()
		});
		self.turns.finish(&self.turn);
		self.closed = true;
		self.save();
		socket::ping(&self.user, "turns");
		vreji::log_actor("tavla_turn", self.ip, &self.user);
		log::info!(
			"conversation {} completed in {}",
			self.tree.id,
			format_duration(self.start_time.elapsed().as_millis())
		);
		key
	}

	/// The last word on the stream: which node holds the answer (the
	/// client's anchor for a fork), whether it was stopped, the version of
	/// the file the finishing save wrote (so the view that has the answer is
	/// recognizable), and that nothing more is coming.
	fn end_turn(&self, node: Option<String>, stopped: bool) {
		let data = serde_json::json!({
			"node": node,
			"stopped": stopped,
			"seq": self.tree.metrics.seq,
		});
		self.turn.emit(named_event("turn_end", data));
		self.turn.end();
	}

	/// Close a streamed turn: record the answer and hand the client the key of
	/// the node holding it.
	fn finish_stream(&mut self, content: Option<String>) {
		let node = self.finish_with_content(content);
		self.end_turn(node, false);
	}

	/// Close a turn somebody stopped: keep what was said so far — every
	/// device that watched it has that text, so the tree must too.
	fn finish_stopped(&mut self, content: Option<String>) {
		let node = self.finish_with_content(content);
		self.end_turn(node, true);
	}

	/// Stream a proxy-generated note to the client *and* record it as this turn's
	/// assistant message.
	///
	/// Anything sent on the content channel becomes part of the answer the client
	/// displays and stores, so it has to exist in the tree too - otherwise the
	/// transcript the user sees and the transcript the model reads disagree.
	fn finish_with_note(&mut self, note: String) {
		self.turn.emit(delta_event(&note, false));
		self.finish_stream(Some(note));
	}

	/// The safety net: whatever path a loop took out, the turn ends closed.
	fn close_if_open(&mut self) {
		if !self.closed {
			let stopped = self.turn.is_cancelled();
			let node = self.finish_with_content(None);
			self.end_turn(node, stopped);
		}
	}
}

// ============================================================================
// Main Endpoint
// ============================================================================

/// Main entry point for the chat proxy.
/// Handles request parsing, conversation synchronization, and dispatching to stream/non-stream handlers.
pub async fn chat_endpoint(
	State(app): State<AppState>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	headers: HeaderMap,
	Json(mut request): Json<ChatRequest>,
) -> Response {
	// Members only: whose token asked is whose transcript loads.
	if user_claims.user == "public" {
		return (StatusCode::FORBIDDEN, "You need to sign in to chat.").into_response();
	}
	let start_time = Instant::now();
	let streaming = settle_stream_flag(&mut request);

	log_incoming_user_message(&request);

	// Strip client system messages (we inject our own below)
	request.messages.retain(|m| m.role != Role::System);

	// Sync with conversation tree
	let user_agent = headers
		.get(header::USER_AGENT)
		.and_then(|h| h.to_str().ok())
		.map(|s| s.to_string());
	let Sync {
		mut tree,
		node_idx: current_node_idx,
		forked,
	} = sync_conversation_tree(
		&user_claims.user,
		&ip.0.to_string(),
		user_agent,
		&mut request,
	);

	// The effort this turn thinks at — the conversation's, unless the body
	// says otherwise — applied here so every device runs the same prompt.
	resolve_effort(&mut request, &mut tree, &user_claims.user);

	// One turn per conversation: a second device asking while the first is
	// still being answered waits, or stops it. Nothing was saved yet, so a
	// refusal leaves no trace.
	let anchor = current_node_idx.map(|i| tree.nodes[i].key.clone());
	let turn = match app.turns.start(&user_claims.user, &tree.id, anchor) {
		Ok(turn) => turn,
		Err(_) => {
			return (
				StatusCode::CONFLICT,
				"Still answering that one. Wait for it, or stop it.",
			)
				.into_response();
		},
	};

	// Compute situational context: only inject if changed since last time.
	let time_ctx = current_time_context();
	let context_update = if tree.metrics.last_context.as_deref() != Some(time_ctx.as_str())
	{
		Some(time_ctx.clone())
	} else {
		None
	};
	let context_changed = context_update.is_some();

	// Inject system prompt + tool specs
	inject_params(
		&mut request,
		&tree,
		current_node_idx,
		&app.config.tool_whitelist,
		user_claims.admin,
		context_update,
	);

	// Track what we injected so we can diff next turn.
	if context_changed {
		tree.metrics.last_context = Some(time_ctx);
	}

	let mut state = TurnState {
		client: app.client.clone(),
		upstream_url: format!("{}/v1/chat/completions", app.config.upstream_url),
		request,
		tree,
		current_node_idx,
		forked,
		start_time,
		config: app.config,
		user: user_claims.user.clone(),
		admin: user_claims.admin,
		ip: ip.0,
		auth_cookie: auth_cookie(&headers),
		turn,
		turns: app.turns.clone(),
		closed: false,
	};

	// The turn is on the record before the first token: the user's message
	// and the head land in the file, and every device hears the sidebar
	// move and this conversation start answering.
	state.save();
	socket::ping(&user_claims.user, "turns");

	// A detached client follows the turn over the stream; this body only
	// tells it where to look.
	if state.request.detach {
		let receipt = state.receipt();
		tokio::spawn(run_stream_loop(state));
		return (StatusCode::ACCEPTED, Json(receipt)).into_response();
	}

	if streaming {
		handle_streaming_request(state).await
	} else {
		handle_non_streaming_request(state).await
	}
}

// ============================================================================
// Request Preparation & Conversation Sync
// ============================================================================

/// Whether this turn streams, decided here and written into the body that
/// goes upstream. A detached turn always streams: the client isn't reading
/// this response, and the turn's log is built from deltas. Upstream has to
/// be told the same thing — a body without `stream` gets one JSON object
/// back, which the SSE line parser reads as nothing, and the turn
/// "completes" with no answer.
fn settle_stream_flag(request: &mut ChatRequest) -> bool {
	let streaming = request.detach
		|| request
			.extra
			.get("stream")
			.and_then(|v| v.as_bool())
			.unwrap_or(true);
	request
		.extra
		.insert("stream".to_string(), serde_json::Value::Bool(streaming));
	streaming
}

fn log_incoming_user_message(request: &ChatRequest) {
	if let Some(user_msg) = request.messages.iter().rev().find(|m| m.role == Role::User)
		&& let Some(content) = &user_msg.content
	{
		log::info!(
			"user: {} {}",
			truncate_preview(content, 30),
			format_size(content.len())
		);
	}
}

/// Result of placing a request's messages in the conversation tree.
struct Sync {
	tree: ConversationTree,
	/// Node the turn continues from (the last message just added).
	node_idx: Option<usize>,
	/// True when the turn started a new branch rather than extending a leaf.
	forked: bool,
}

fn sync_conversation_tree(
	user: &str,
	ip: &str,
	user_agent: Option<String>,
	request: &mut ChatRequest,
) -> Sync {
	// A client that names the conversation gets exactly that conversation —
	// out of *this user's* dir, so naming another member's id loads nothing.
	// A well-formed id that names nothing yet is a new conversation the
	// client minted itself, so a new chat never has a draft state. Otherwise
	// fall back to the hash of (client, first message), which is all an
	// unmodified OpenAI client can offer.
	let named =
		request
			.conversation
			.as_deref()
			.and_then(|id| match load_conversation(user, id) {
				Ok(mut tree) => {
					tree.metrics.last_seen = std::time::SystemTime::now()
						.duration_since(std::time::UNIX_EPOCH)
						.map(|d| d.as_secs())
						.unwrap_or(tree.metrics.last_seen);
					Some(tree)
				},
				Err(e) if e.kind() == std::io::ErrorKind::NotFound && is_u32_proquint(id) => {
					Some(ConversationTree::new(
						id.to_string(),
						new_metrics(ip, user_agent.as_deref()),
					))
				},
				Err(e) => {
					log::warn!("requested conversation {} not loadable: {}", id, e);
					None
				},
			});

	let is_named = named.is_some();
	let mut tree = named.unwrap_or_else(|| {
		let initial_msg = request
			.messages
			.iter()
			.find(|m| m.role == Role::User)
			.and_then(|m| m.content.as_ref())
			.cloned()
			.unwrap_or_else(|| "default".to_string());
		get_or_create_conversation(user, ip, &initial_msg, user_agent)
	});

	let (mut current_node_idx, cursor) = resolve_insertion_point(&tree, request, is_named);
	let forked = current_node_idx
		.map(|idx| !tree.nodes[idx].children.is_empty())
		.unwrap_or(false);

	for msg in &request.messages[cursor..] {
		let new_id = tree.add_node(current_node_idx, msg.clone());
		current_node_idx = Some(new_id);
	}

	Sync {
		tree,
		node_idx: current_node_idx,
		forked,
	}
}

/// Decide which node the request's messages attach to, and how many of them are
/// already in the tree.
///
/// A named conversation with no anchor continues from its head: the client
/// saw the view, the view ends at the head, and every message it sends is
/// new. With an anchor it is exact too: the client names the node it
/// continues from and says whether it means to branch. Without either, the
/// client's history is matched against the tree by content — a guess that
/// fails whenever the transcript the client shows isn't a verbatim
/// projection of the tree (see `match_history`).
fn resolve_insertion_point(
	tree: &ConversationTree,
	request: &ChatRequest,
	named: bool,
) -> (Option<usize>, usize) {
	let Some(anchor) = &request.anchor else {
		return if named {
			(tree.head_idx(), 0)
		} else {
			tree.match_history(&request.messages)
		};
	};

	// A fork above the first message: the edit becomes a new root, and the
	// old thread stays as the other one.
	if anchor.node.is_empty() && anchor.branch {
		return (None, 0);
	}

	match tree.node_by_key(&anchor.node) {
		// Every message in the request is new by definition: the client only
		// sends what comes after the anchor.
		Some(idx) if anchor.branch => (Some(idx), 0),
		Some(idx) => (Some(tree.resume_leaf(idx)), 0),
		None => {
			log::warn!(
				"conversation {}: anchor {} not found, matching by content",
				tree.id,
				anchor.node
			);
			tree.match_history(&request.messages)
		},
	}
}

fn inject_params(
	request: &mut ChatRequest,
	tree: &ConversationTree,
	current_node_idx: Option<usize>,
	tool_whitelist: &[String],
	admin: bool,
	context_update: Option<String>,
) {
	// Re-construct history from tree to ensure consistency
	let full_history = if let Some(idx) = current_node_idx {
		tree.get_history(idx)
	} else {
		Vec::new()
	};

	let system_msg = Message::system(format!(
		"You are a helpful assistant with access to tools.{}",
		system_prompt()
	));

	request.messages = std::iter::once(system_msg).chain(full_history).collect();

	// Situational context (time, etc.) is injected only when it changed, and at
	// the very *end* of the prompt. It is request-only - it never enters the
	// tree - so wherever it sits, the next turn's prompt diverges from the
	// cached one at that point. Putting it last keeps that divergence to the
	// tail (the upstream KV cache still matches everything up to the last user
	// message); injecting it up front invalidated the whole conversation.
	if let Some(ctx) = context_update {
		request.messages.push(Message::system(ctx));
	}

	// Inject parallel tool execution flag
	request
		.extra
		.insert("parallel_tool_calls".to_string(), serde_json::json!(true));

	// Add Tool Specs if missing
	if request.tools.is_none() {
		request.tools = Some(get_tool_definitions(tool_whitelist, admin));
	}
}

/// Settle the reasoning effort this turn runs at, write it on the
/// conversation, and put it in the upstream request.
///
/// The body wins when it says anything — `enable_thinking: false` is `off`,
/// a `reasoning_effort` is itself — so a plain OpenAI client keeps working
/// and what it asked for is what the conversation remembers. Otherwise the
/// conversation's own effort applies, and a conversation that never had one
/// starts at the user's default. Either way the request carries the
/// settled value, and `effort_used` records it: from here until someone
/// changes the effort again, every device agrees on the prompt prefix the
/// upstream has cached.
fn resolve_effort(request: &mut ChatRequest, tree: &mut ConversationTree, user: &str) {
	let thinking = request
		.extra
		.get("enable_thinking")
		.and_then(|v| v.as_bool());
	let asked = request
		.extra
		.get("reasoning_effort")
		.and_then(|v| v.as_str())
		.map(str::to_string);
	let stored = tree.metrics.effort.clone();

	let effort = match (thinking, asked) {
		(Some(false), _) => "off".to_string(),
		(_, Some(level)) => level,
		// "Thinking on" with no level: the conversation's own level unless
		// that is off, then the plain one.
		(Some(true), None) => stored
			.filter(|e| e != "off")
			.unwrap_or_else(|| "high".to_string()),
		(None, None) => stored.unwrap_or_else(|| settings::load(user).effort().to_string()),
	};

	if effort == "off" {
		request
			.extra
			.insert("enable_thinking".to_string(), serde_json::json!(false));
		request.extra.remove("reasoning_effort");
	} else {
		request
			.extra
			.insert("enable_thinking".to_string(), serde_json::json!(true));
		request
			.extra
			.insert("reasoning_effort".to_string(), serde_json::json!(effort));
	}
	tree.metrics.effort = Some(effort.clone());
	tree.metrics.effort_used = Some(effort);
}

// ============================================================================
// Upstream Communication
// ============================================================================

/// POST the request upstream, mapping transport and HTTP-status failures to errors.
async fn post_upstream(
	client: &Client,
	url: &str,
	request: &ChatRequest,
) -> Result<reqwest::Response, String> {
	let response = client
		.post(url)
		.json(request)
		.send()
		.await
		.map_err(|e| e.to_string())?;

	if !response.status().is_success() {
		let status = response.status();
		let bytes = response.bytes().await.unwrap_or_default();
		return Err(format!(
			"Upstream error ({}): {}",
			status,
			String::from_utf8_lossy(&bytes)
		));
	}

	Ok(response)
}

// ============================================================================
// Streaming Handling
// ============================================================================

/// The response that started a turn is one follower of it, like any device
/// attaching later. Closing it changes nothing: the loop runs in its own
/// task and writes to the turn, not to this body.
async fn handle_streaming_request(state: TurnState) -> Response {
	let turn = state.turn.clone();
	tokio::spawn(run_stream_loop(state));
	sse_response(turn.follow(false))
}

/// An SSE body over any event stream.
pub fn sse_response(stream: impl Stream<Item = Bytes> + Send + 'static) -> Response {
	(
		[
			(header::CONTENT_TYPE, "text/event-stream"),
			// nginx honors this per-response: tokens leave as they arrive
			// instead of pooling in the proxy's buffer. The smallest hook —
			// no rendered config learns tavla streams.
			(header::HeaderName::from_static("x-accel-buffering"), "no"),
		],
		Body::from_stream(stream.map(Ok::<_, Infallible>)),
	)
		.into_response()
}

async fn run_stream_loop(mut state: TurnState) {
	state.send_anchor();
	let turn = state.turn.clone();

	for iteration in 1..=state.max_iterations() {
		let response = tokio::select! {
			r = post_upstream(&state.client, &state.upstream_url, &state.request) => match r {
				Ok(res) => res,
				Err(e) => {
					state.finish_with_note(format!("\n\n{}", e));
					return;
				},
			},
			_ = turn.cancelled() => {
				state.finish_stopped(None);
				return;
			},
		};

		match process_upstream_stream(&turn, response).await {
			StreamOutcome::Content(content) if content.is_empty() => {
				// Nothing came back as deltas: an upstream that ignored `stream`,
				// or a model with nothing to say. Silence would look like a turn
				// that never happened, so say so.
				log::warn!("conversation {} got no content from upstream", state.tree.id);
				state.finish_with_note("The model didn't answer. Try again?".to_string());
				return;
			},
			StreamOutcome::Content(content) => {
				state.finish_stream(Some(content));
				return;
			},

			// Somebody pressed Stop. Every device that was watching has the
			// text so far and shows it as the answer, so the tree has to
			// hold the same text. Recording an error string instead (as this
			// used to) leaves the transcripts disagreeing about what was said.
			StreamOutcome::Stopped(content) => {
				log::info!(
					"conversation {} stopped after {}",
					state.tree.id,
					format_size(content.len())
				);
				state.finish_stopped(Some(content));
				return;
			},

			StreamOutcome::ToolCalls {
				content,
				reasoning,
				calls,
			} => {
				if calls.is_empty() {
					state.finish_with_note("\n\nError: No tool calls found".to_string());
					return;
				}

				log::info!(
					"conversation {} tool iteration {}",
					state.tree.id,
					iteration
				);

				match execute_tool_batch(&calls, Some(content), Some(reasoning), &mut state).await
				{
					Ok(_) => {
						state.save();
						if turn.is_cancelled() {
							state.finish_stopped(None);
							return;
						}
					},
					Err(e) => {
						state.finish_with_note(format!("\n\nTool execution error: {}", e));
						return;
					},
				}
			},

			StreamOutcome::Error(e) => {
				log::error!("conversation {} stream error: {}", state.tree.id, e);
				state.finish_with_note(format!("\n\nStream error: {}", e));
				return;
			},
		}
	}

	log::warn!(
		"conversation {} spent its tool budget ({} iterations) in {}",
		state.tree.id,
		state.max_iterations(),
		format_duration(state.start_time.elapsed().as_millis())
	);
	state.finish_with_note(TOOL_BUDGET_NOTE.to_string());
}

enum StreamOutcome {
	Content(String),
	/// Tool calls, plus the content and thinking the model streamed before them.
	ToolCalls {
		content: String,
		reasoning: String,
		calls: Vec<ToolCall>,
	},
	/// Somebody stopped the turn mid-stream; carries what was said so far.
	Stopped(String),
	Error(String),
}

/// What to do with a single SSE line from upstream.
enum LineAction {
	/// A delta chunk the followers get, as parsed.
	Forward(serde_json::Value),
	/// Tool-call deltas, `[DONE]`, comments, blank separators: the turn's
	/// own events stand in for the first, `follow` appends its own
	/// terminator, and the rest carry nothing.
	Suppress,
}

/// Incrementally parses the upstream SSE stream one complete line at a time,
/// buffering partial lines across network chunks (a `data:` line may be split
/// across TCP segments).
async fn process_upstream_stream(
	turn: &Turn,
	response: reqwest::Response,
) -> StreamOutcome {
	let mut stream = response.bytes_stream();
	let mut buf = String::new();
	let mut content_accum = String::new();
	let mut reasoning_accum = String::new();
	let mut tool_accum = ToolCallAccumulator::default();
	let mut has_tool_calls = false;
	let mut tool_names_sent = false;

	loop {
		// Stop is a word, not a dropped connection: it reaches a loop parked
		// on a slow upstream the same as one mid-token.
		let chunk_result = tokio::select! {
			c = stream.next() => c,
			_ = turn.cancelled() => return StreamOutcome::Stopped(content_accum),
		};
		let Some(chunk_result) = chunk_result else {
			break;
		};
		let chunk = match chunk_result {
			Ok(c) => c,
			Err(e) => return StreamOutcome::Error(e.to_string()),
		};
		buf.push_str(&String::from_utf8_lossy(&chunk));

		// Process every complete line; keep the trailing partial line buffered.
		while let Some(nl) = buf.find('\n') {
			let line: String = buf.drain(..=nl).collect();

			let action = process_sse_line(
				line.trim_end(),
				&mut content_accum,
				&mut reasoning_accum,
				&mut tool_accum,
				&mut has_tool_calls,
			);

			if let LineAction::Forward(data) = action {
				turn.emit(TurnEvent { event: None, data });
			}

			// Announce tool names once, as soon as they are known
			if has_tool_calls
				&& !tool_names_sent
				&& let Some(names) = tool_accum.get_tool_names()
			{
				let msg = format!("\n[Using tools: {}]\n\n", names.join(", "));
				turn.emit(delta_event(&msg, true));
				tool_names_sent = true;
			}
		}
	}

	// Flush any final unterminated line
	if !buf.is_empty() {
		let action = process_sse_line(
			buf.trim_end(),
			&mut content_accum,
			&mut reasoning_accum,
			&mut tool_accum,
			&mut has_tool_calls,
		);
		if let LineAction::Forward(data) = action {
			turn.emit(TurnEvent { event: None, data });
		}
	}

	if has_tool_calls {
		StreamOutcome::ToolCalls {
			content: content_accum,
			reasoning: reasoning_accum,
			calls: tool_accum.finalize(),
		}
	} else {
		StreamOutcome::Content(content_accum)
	}
}

/// Parse one SSE line, accumulating content/tool-call deltas.
///
/// Only `data: <json>` lines become events. Tool-call delta lines are
/// suppressed (the client sees structured `tool_start`/`tool_result` events
/// instead), and so is `[DONE]`: the turn may go on after a tool batch, and
/// `Turn::follow` writes the terminator itself once it really is over.
fn process_sse_line(
	line: &str,
	content_accum: &mut String,
	reasoning_accum: &mut String,
	tool_accum: &mut ToolCallAccumulator,
	has_tool_calls: &mut bool,
) -> LineAction {
	let Some(data) = line.trim().strip_prefix("data: ") else {
		// Comments, event names, blank separators: nothing to log
		return LineAction::Suppress;
	};

	if data.trim() == "[DONE]" {
		return LineAction::Suppress;
	}

	let Ok(value) = serde_json::from_str::<serde_json::Value>(data) else {
		return LineAction::Suppress;
	};
	let Ok(json) = serde_json::from_value::<StreamResponse>(value.clone()) else {
		return LineAction::Forward(value);
	};
	let Some(choice) = json.choices.first() else {
		return LineAction::Forward(value);
	};

	if let Some(content) = &choice.delta.content {
		content_accum.push_str(content);
	}

	// Kept so the assistant message we send back upstream can carry the thinking
	// verbatim (see `execute_tool_batch`).
	if let Some(reasoning) = &choice.delta.reasoning_content {
		reasoning_accum.push_str(reasoning);
	}

	if let Some(tool_deltas) = &choice.delta.tool_calls {
		*has_tool_calls = true;
		for delta in tool_deltas {
			tool_accum.process_delta(delta);
		}
		return LineAction::Suppress;
	}

	LineAction::Forward(value)
}

// ============================================================================
// Non-Streaming Handling
// ============================================================================

async fn handle_non_streaming_request(mut state: TurnState) -> Response {
	let result = run_non_stream_loop(&mut state).await;
	// An early `?` above left the turn open: close it, or the conversation
	// reads as answering forever.
	state.close_if_open();
	match result {
		Ok(response) => Json(response).into_response(),
		Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
	}
}

async fn run_non_stream_loop(
	state: &mut TurnState,
) -> Result<CompletionResponse, String> {
	let mut accumulated_reasoning = String::new();

	for iteration in 1..=state.max_iterations() {
		if state.turn.is_cancelled() {
			return Err("Stopped".to_string());
		}
		let response =
			post_upstream(&state.client, &state.upstream_url, &state.request).await?;
		let (mut resp, tool_calls) = process_non_stream_response(response).await?;

		match tool_calls {
			None => {
				// FINAL RESPONSE
				// Prepend accumulated reasoning
				if !accumulated_reasoning.is_empty()
					&& let Some(choice) = resp.choices.first_mut()
				{
					let existing = choice.message.reasoning_content.take().unwrap_or_default();
					choice.message.reasoning_content =
						Some(format!("{}{}", accumulated_reasoning, existing));
				}

				let content = resp.choices.first().and_then(|c| c.message.content.clone());
				let node = state.finish_with_content(content);
				state.end_turn(node.clone(), false);

				// Same anchor the streaming path reports via SSE events.
				resp
					.extra
					.insert("conversation".to_string(), serde_json::json!(state.tree.id));
				if let Some(node) = node {
					resp
						.extra
						.insert("node".to_string(), serde_json::json!(node));
				}
				return Ok(resp);
			},

			Some(calls) => {
				// TOOL EXECUTION
				log::info!(
					"conversation {} tool iteration {} with {} calls",
					state.tree.id,
					iteration,
					calls.len()
				);

				// Accumulate reasoning
				if let Some(reasoning) = resp
					.choices
					.first()
					.and_then(|c| c.message.reasoning_content.as_ref())
				{
					accumulated_reasoning.push_str(reasoning);
				}

				// Note tools in reasoning
				let tool_names: Vec<&str> =
					calls.iter().map(|c| c.function.name.as_str()).collect();
				accumulated_reasoning
					.push_str(&format!("\n\nUsing tools: {}\n\n", tool_names.join(", ")));

				// Keep any content and thinking produced alongside the tool calls
				let content = resp.choices.first().and_then(|c| c.message.content.clone());
				let reasoning = resp
					.choices
					.first()
					.and_then(|c| c.message.reasoning_content.clone());
				execute_tool_batch(&calls, content, reasoning, state).await?;
				state.save();
			},
		}
	}

	// Close the turn in the tree even though we answer with an error: the tool
	// results gathered above stay reachable for the next request.
	log::warn!(
		"conversation {} spent its tool budget ({} iterations) in {}",
		state.tree.id,
		state.max_iterations(),
		format_duration(state.start_time.elapsed().as_millis())
	);
	let node = state.finish_with_content(Some(TOOL_BUDGET_NOTE.to_string()));
	state.end_turn(node, false);
	Err("Max tool iterations reached".to_string())
}

async fn process_non_stream_response(
	response: reqwest::Response,
) -> Result<(CompletionResponse, Option<Vec<ToolCall>>), String> {
	let bytes = response.bytes().await.map_err(|e| e.to_string())?;
	let mut resp: CompletionResponse =
		serde_json::from_slice(&bytes).map_err(|e| format!("Parse error: {}", e))?;

	let tool_calls = resp
		.choices
		.first()
		.and_then(|c| c.message.tool_calls.clone());

	if let Some(ref calls) = tool_calls {
		let normalized: Vec<ToolCall> = calls
			.iter()
			.map(|tc| ToolCall {
				id: hash_str_to_proquint(&tc.id),
				tool_type: tc.tool_type.clone(),
				function: tc.function.clone(),
			})
			.collect();

		if let Some(choice) = resp.choices.first_mut() {
			choice.message.tool_calls = Some(normalized.clone());
		}

		return Ok((resp, Some(normalized)));
	}

	Ok((resp, None))
}

// ============================================================================
// Shared Tool Execution Logic
// ============================================================================

/// Executes a batch of tool calls and updates the conversation tree and request history.
/// `content` is any text the model produced before/alongside the calls; it is
/// kept on the assistant message so it survives into the tree and re-requests.
/// `reasoning` is the thinking the model emitted in this same step: it goes
/// back upstream but never into the tree (see below).
///
/// Structured events go to the turn as it happens:
/// - `tool_start` with all calls (id, name, arguments) before execution.
/// - `tool_result` with (id, name, result) as each call finishes.
async fn execute_tool_batch(
	calls: &[ToolCall],
	content: Option<String>,
	reasoning: Option<String>,
	state: &mut TurnState,
) -> Result<(), String> {
	let turn = state.turn.clone();
	// 1. Add Assistant Message (declaring tool calls) to Tree & Request
	let asst_msg = Message::assistant_tool_calls(content, calls.to_vec());
	let asst_node_id = state
		.tree
		.add_node(state.current_node_idx, asst_msg.clone());
	state.current_node_idx = Some(asst_node_id);
	// The upstream copy keeps the thinking that led to these calls. Models that
	// reason between tool calls (GLM et al.) generated those tokens already, so
	// echoing them back makes the next round-trip a token-exact continuation of
	// what the engine still holds in its KV cache instead of a re-render that
	// diverges at the start of this turn. The tree copy stays clean: reasoning
	// is not part of the transcript, and it is dropped once the turn ends.
	state
		.request
		.messages
		.push(asst_msg.with_reasoning(reasoning));

	// Announce tool calls to the client
	let data = serde_json::json!({
		"calls": calls.iter().map(|c| serde_json::json!({
			"id": c.id,
			"name": c.function.name,
			"arguments": c.function.arguments,
		})).collect::<Vec<_>>()
	});
	turn.emit(named_event("tool_start", data));

	// Context for tool execution: the config's knobs, plus who is asking —
	// tools act for that user (gen_image posts to media with their token).
	let ctx = ToolContext {
		image_gen_url: state.config.image_gen_url.clone(),
		upstream_small_url: state.config.upstream_small_url.clone(),
		media_url: state.config.media_url.clone(),
		lanli_url: state.config.lanli_url.clone(),
		search_engines: state.config.search_engines.clone(),
		probe_host: state.config.probe_host(),
		tool_whitelist: state.config.tool_whitelist.clone(),
		user: state.user.clone(),
		admin: state.admin,
		auth_cookie: state.auth_cookie.clone(),
		ip: Some(state.ip),
		progress: None,
	};
	for call in calls {
		vreji::log_actor_subject("tavla_tool", state.ip, &state.user, &call.function.name);
	}

	// Progress channel: tools report mid-execution status via ctx.report_progress().
	// A dedicated task drains updates and emits `tool_progress` events.
	let (prog_tx, mut prog_rx) = mpsc::unbounded_channel::<ToolProgress>();
	let progress_turn = turn.clone();
	let progress_task = async move {
		while let Some(p) = prog_rx.recv().await {
			let data = serde_json::json!({
				"id": p.tool_id,
				"data": p.data,
			});
			progress_turn.emit(named_event("tool_progress", data));
		}
	};
	tokio::pin!(progress_task);

	// 2. Execute all tools in parallel, reporting each result as it completes.
	//
	// Each tool is spawned as its own task so its internal timeouts keep getting
	// polled by runtime workers even when this driving loop is parked on SSE
	// backpressure (`tx.send().await` below). If we polled tool futures inline
	// here, a slow SSE client would freeze the whole batch — including the
	// per-engine `tokio::time::timeout`s inside web_search — and a hung engine
	// would hang the entire turn instead of timing out at 5s.
	let mut futures: FuturesUnordered<_> = calls
		.iter()
		.enumerate()
		.map(|(i, call)| {
			let ctx = ctx.clone();
			let prog_tx = prog_tx.clone();
			let call = call.clone();
			tokio::spawn(async move {
				let result = execute_tool_call(&call, &ctx, Some(&prog_tx)).await;
				(i, call, result)
			})
		})
		.collect();

	// Drop our sender so progress_task ends after all tools finish.
	drop(prog_tx);

	let mut results: Vec<Option<String>> = vec![None; calls.len()];
	let report = |call: &ToolCall, result: &str| {
		let data = serde_json::json!({
			"id": call.id,
			"name": call.function.name,
			"result": result,
		});
		turn.emit(named_event("tool_result", data));
	};
	// Drive tool futures and progress forwarding concurrently.
	// progress_task completes when all prog_tx clones drop (i.e. all tools
	// finish), so we drain both until the futures are empty — unless
	// somebody stops the turn, in which case the calls still out answer
	// with a note and the batch is over.
	loop {
		tokio::select! {
			Some(join_res) = futures.next() => {
				let (i, call, result) = match join_res {
					Ok(v) => v,
					Err(e) => {
						log::error!("Tool task panicked: {e}");
						continue;
					},
				};
				report(&call, &result);
				results[i] = Some(result);
			},
			_ = &mut progress_task => {
				// All progress senders dropped; drain remaining tool futures.
				while let Some(join_res) = futures.next().await {
					let (i, call, result) = match join_res {
						Ok(v) => v,
						Err(e) => {
							log::error!("Tool task panicked: {e}");
							continue;
						},
					};
					report(&call, &result);
					results[i] = Some(result);
				}
				break;
			},
			_ = turn.cancelled() => {
				for (call, result) in calls.iter().zip(results.iter_mut()) {
					if result.is_none() {
						report(call, STOPPED_TOOL_NOTE);
						*result = Some(STOPPED_TOOL_NOTE.to_string());
					}
				}
				break;
			},
		}
		if futures.is_empty() {
			break;
		}
	}

	// 3. Append tool results to tree & request in original call order
	for (call, result) in calls.iter().zip(results) {
		let tool_msg = Message::tool(
			call.id.clone(),
			call.function.name.clone(),
			result.unwrap_or_default(),
		);

		let tool_node_id = state
			.tree
			.add_node(state.current_node_idx, tool_msg.clone());
		state.current_node_idx = Some(tool_node_id);
		state.request.messages.push(tool_msg);
	}

	Ok(())
}

#[derive(Default)]
struct ToolCallAccumulator {
	map: HashMap<u64, ToolCall>,
}

impl ToolCallAccumulator {
	fn process_delta(&mut self, delta: &DeltaToolCall) {
		let entry = self.map.entry(delta.index).or_insert_with(|| ToolCall {
			id: delta.id.clone().unwrap_or_default(),
			tool_type: "function".to_string(),
			function: FunctionCall {
				name: String::new(),
				arguments: String::new(),
			},
		});

		if let Some(id) = &delta.id {
			entry.id = id.clone();
		}
		if let Some(func) = &delta.function {
			if let Some(name) = &func.name {
				entry.function.name.push_str(name);
			}
			if let Some(args) = &func.arguments {
				entry.function.arguments.push_str(args);
			}
		}
	}

	fn get_tool_names(&self) -> Option<Vec<String>> {
		let names: Vec<String> = self
			.map
			.values()
			.filter(|tc| !tc.function.name.is_empty())
			.map(|tc| tc.function.name.clone())
			.collect();
		if names.is_empty() { None } else { Some(names) }
	}

	fn finalize(self) -> Vec<ToolCall> {
		self
			.map
			.into_values()
			.map(|mut tc| {
				tc.id = hash_str_to_proquint(&tc.id);
				tc
			})
			.collect()
	}
}

// ============================================================================
// Utilities
// ============================================================================

fn format_size(bytes: usize) -> String {
	if bytes >= 1_000_000 {
		format!("{:.1} MB", bytes as f64 / 1_000_000.0)
	} else if bytes >= 1_000 {
		format!("{:.1} KB", bytes as f64 / 1_000.0)
	} else {
		format!("{} B", bytes)
	}
}

fn format_duration(ms: u128) -> String {
	if ms >= 60_000 {
		format!("{:.1} min", ms as f64 / 60_000.0)
	} else if ms >= 1_000 {
		format!("{:.1} s", ms as f64 / 1_000.0)
	} else {
		format!("{} ms", ms)
	}
}

/// A proxy-made delta chunk, in the shape upstream's come in, so a plain
/// OpenAI client reads it like any other token.
fn delta_event(content: &str, is_reasoning: bool) -> TurnEvent {
	let delta_field = if is_reasoning {
		"reasoning_content"
	} else {
		"content"
	};

	TurnEvent {
		event: None,
		data: serde_json::json!({
			"choices": [{
				"delta": {
					delta_field: content
				}
			}]
		}),
	}
}

/// A named event (`tool_start`, `turn_end`, …) with a JSON payload. On SSE
/// it goes out as `event: <name>`, which parsers listening only for
/// `message` ignore, so plain OpenAI clients are unaffected.
fn named_event(event: &str, data: serde_json::Value) -> TurnEvent {
	TurnEvent {
		event: Some(event.to_string()),
		data,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn delta(
		index: u64,
		id: Option<&str>,
		name: Option<&str>,
		args: Option<&str>,
	) -> DeltaToolCall {
		DeltaToolCall {
			index,
			id: id.map(|s| s.to_string()),
			function: Some(crate::types::DeltaFunction {
				name: name.map(|s| s.to_string()),
				arguments: args.map(|s| s.to_string()),
			}),
		}
	}

	#[test]
	fn test_assistant_tool_calls_reasoning_stays_out_of_the_tree_copy() {
		// The tree copy is the transcript; only the upstream copy carries thinking.
		let asst = Message::assistant_tool_calls(Some("one sec".into()), vec![]);
		assert!(asst.reasoning_content.is_none());

		let upstream = asst.clone().with_reasoning(Some("hmm...".into()));
		assert_eq!(upstream.reasoning_content.as_deref(), Some("hmm..."));
		assert_eq!(upstream.content, asst.content);

		// Empty thinking is dropped rather than serialized as ""
		assert!(
			asst
				.with_reasoning(Some(String::new()))
				.reasoning_content
				.is_none()
		);
	}

	#[test]
	fn test_tool_call_accumulator_merges_deltas() {
		let mut acc = ToolCallAccumulator::default();
		acc.process_delta(&delta(0, Some("call_x"), Some("wea"), Some("{\"loc")));
		acc.process_delta(&delta(0, None, Some("ther"), Some("\":1}")));
		acc.process_delta(&delta(1, Some("call_y"), Some("execute"), Some("{}")));

		let names = acc.get_tool_names().unwrap();
		assert_eq!(names.len(), 2);
		assert!(names.contains(&"weather".to_string()));

		let mut calls = acc.finalize();
		calls.sort_by(|a, b| a.function.name.cmp(&b.function.name));
		assert_eq!(calls[1].function.name, "weather");
		assert_eq!(calls[1].function.arguments, "{\"loc\":1}");
		// IDs are normalized to proquints
		assert_eq!(calls[0].id.len(), 5);
	}

	#[test]
	fn test_process_sse_line_content_and_tools() {
		let mut content = String::new();
		let mut reasoning = String::new();
		let mut acc = ToolCallAccumulator::default();
		let mut has_tools = false;

		// Content line forwards, as parsed JSON, and accumulates
		let line = r#"data: {"choices":[{"delta":{"content":"hi"}}]}"#;
		match process_sse_line(line, &mut content, &mut reasoning, &mut acc, &mut has_tools) {
			LineAction::Forward(v) => {
				assert_eq!(v["choices"][0]["delta"]["content"], "hi")
			},
			LineAction::Suppress => panic!("a content delta is forwarded"),
		}
		assert_eq!(content, "hi");

		// Thinking is accumulated (to be echoed back upstream) and still forwarded
		let line = r#"data: {"choices":[{"delta":{"reasoning_content":"hmm"}}]}"#;
		assert!(matches!(
			process_sse_line(line, &mut content, &mut reasoning, &mut acc, &mut has_tools),
			LineAction::Forward(_)
		));
		assert_eq!(reasoning, "hmm");
		assert_eq!(content, "hi");

		// Tool call line suppresses
		let line = r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"x","function":{"name":"weather","arguments":"{}"}}]}}]}"#;
		assert!(matches!(
			process_sse_line(line, &mut content, &mut reasoning, &mut acc, &mut has_tools),
			LineAction::Suppress
		));
		assert!(has_tools);

		// [DONE] is never logged: `follow` writes its own once the turn ends
		assert!(matches!(
			process_sse_line(
				"data: [DONE]",
				&mut content,
				&mut reasoning,
				&mut acc,
				&mut has_tools
			),
			LineAction::Suppress
		));
		let mut no_tools = false;
		assert!(matches!(
			process_sse_line(
				"data: [DONE]",
				&mut content,
				&mut reasoning,
				&mut acc,
				&mut no_tools
			),
			LineAction::Suppress
		));

		// Blank lines, comments, event names and non-JSON data carry nothing
		for line in ["", ": keep-alive", "event: ping", "data: not json"] {
			assert!(
				matches!(
					process_sse_line(line, &mut content, &mut reasoning, &mut acc, &mut no_tools),
					LineAction::Suppress
				),
				"{line:?} should not be logged"
			);
		}
		// JSON that isn't a delta chunk (usage, say) still reaches followers
		assert!(matches!(
			process_sse_line(
				r#"data: {"usage":{"total_tokens":3}}"#,
				&mut content,
				&mut reasoning,
				&mut acc,
				&mut no_tools
			),
			LineAction::Forward(_)
		));
	}

	#[test]
	fn test_format_size() {
		assert_eq!(format_size(10), "10 B");
		assert_eq!(format_size(1_500), "1.5 KB");
		assert_eq!(format_size(2_000_000), "2.0 MB");
	}

	fn anchored_request(node: &str, branch: bool, messages: Vec<Message>) -> ChatRequest {
		ChatRequest {
			messages,
			tools: None,
			conversation: Some("anchor_test".to_string()),
			anchor: Some(crate::types::Anchor {
				node: node.to_string(),
				branch,
			}),
			detach: false,
			extra: serde_json::Map::new(),
		}
	}

	/// user → assistant(tool call) → tool result → assistant(partial answer)
	fn interrupted_turn() -> (ConversationTree, Vec<String>) {
		let metrics = crate::conversation::ClientMetrics {
			from: None,
			to: None,
			first_seen: 0,
			last_seen: 0,
			turn_count: 0,
			branch_count: 0,
			last_context: None,
			..Default::default()
		};
		let mut tree = ConversationTree::new("anchor_test".to_string(), metrics);
		let call = ToolCall {
			id: "jarob".to_string(),
			tool_type: "function".to_string(),
			function: FunctionCall {
				name: "web_search".to_string(),
				arguments: "{}".to_string(),
			},
		};

		let n1 = tree.add_node(None, Message::user("research this"));
		let n2 = tree.add_node(Some(n1), Message::assistant_tool_calls(None, vec![call]));
		let n3 = tree.add_node(Some(n2), Message::tool("jarob", "web_search", "{}".into()));
		let n4 = tree.add_node(Some(n3), Message::assistant(Some("So far I fou".into())));

		let keys = [n1, n2, n3, n4]
			.iter()
			.map(|&i| tree.nodes[i].key.clone())
			.collect();
		(tree, keys)
	}

	#[test]
	fn test_anchor_continues_below_the_anchored_node() {
		// The client's deepest known node is its own message: the turn that
		// followed was interrupted, so it never learned the answer's key. The
		// tool results and partial answer below it must stay in context.
		let (tree, keys) = interrupted_turn();
		let request = anchored_request(&keys[0], false, vec![Message::user("go ahead")]);

		let (idx, cursor) = resolve_insertion_point(&tree, &request, true);
		assert_eq!(tree.nodes[idx.unwrap()].key, keys[3]);
		assert_eq!(cursor, 0, "an anchored request sends only new messages");
		assert_eq!(tree.get_history(idx.unwrap()).len(), 4);
	}

	#[test]
	fn test_anchor_branch_forks_at_the_anchored_node() {
		// Edit/retry/delete: fork exactly where the client says, leaving the old
		// thread (and its tool traffic) behind as a branch.
		let (tree, keys) = interrupted_turn();
		let request =
			anchored_request(&keys[0], true, vec![Message::user("different question")]);

		let (idx, _) = resolve_insertion_point(&tree, &request, true);
		assert_eq!(tree.nodes[idx.unwrap()].key, keys[0]);
	}

	#[test]
	fn test_unknown_anchor_falls_back_to_content_matching() {
		let (tree, _) = interrupted_turn();
		let request = anchored_request("zuzuz", false, vec![
			Message::user("research this"),
			Message::user("go ahead"),
		]);

		let (idx, cursor) = resolve_insertion_point(&tree, &request, true);
		assert!(idx.is_some());
		assert_eq!(cursor, 1, "the first message matched the tree");
	}

	#[test]
	fn test_named_conversation_without_anchor_continues_from_the_head() {
		// The new client: it saw the view, which ends at the head, so it sends
		// only what's new and names nothing. A dropped message moved the head
		// above the interrupted turn; that turn must stay a branch.
		let (mut tree, keys) = interrupted_turn();
		tree.metrics.head = Some(keys[0].clone());
		let request = ChatRequest {
			messages: vec![Message::user("go ahead")],
			tools: None,
			conversation: Some("anchor_test".to_string()),
			anchor: None,
			detach: false,
			extra: serde_json::Map::new(),
		};
		let (idx, cursor) = resolve_insertion_point(&tree, &request, true);
		assert_eq!(tree.nodes[idx.unwrap()].key, keys[0]);
		assert_eq!(cursor, 0);

		// A file from before heads: the newest leaf.
		tree.metrics.head = None;
		let (idx, _) = resolve_insertion_point(&tree, &request, true);
		assert_eq!(tree.nodes[idx.unwrap()].key, keys[3]);

		// An empty-node fork is a new root.
		let request = anchored_request("", true, vec![Message::user("start over")]);
		assert_eq!(resolve_insertion_point(&tree, &request, true), (None, 0));
	}

	fn request_with(extra: serde_json::Value) -> ChatRequest {
		ChatRequest {
			messages: vec![],
			tools: None,
			conversation: None,
			anchor: None,
			detach: false,
			extra: extra.as_object().cloned().unwrap_or_default(),
		}
	}

	#[test]
	fn test_a_client_minted_id_starts_a_new_conversation() {
		// The talebox UI names a conversation before its first message, so a
		// new chat never has a draft state. A well-formed id nobody has yet
		// is that conversation, empty, named: the request's messages all land
		// as new, from the root.
		let id = crate::conversation::u32_to_proquint(0x5EED_1234);
		let mut request = ChatRequest {
			messages: vec![Message::user("first words")],
			tools: None,
			conversation: Some(id.clone()),
			anchor: None,
			detach: true,
			extra: serde_json::Map::new(),
		};
		// (Nothing is written: `sync_conversation_tree` only reads.)
		let sync =
			sync_conversation_tree("nobody_with_files", "127.0.0.1", None, &mut request);
		assert_eq!(sync.tree.id, id);
		assert_eq!(sync.tree.nodes.len(), 1);
		assert_eq!(sync.node_idx, Some(0));
		assert!(!sync.forked);
		assert_eq!(sync.tree.metrics.from.as_deref(), Some("127.0.0.1"));
		assert_eq!(sync.tree.metrics.seq, 0);
		assert_eq!(sync.tree.metrics.branch_count, 1);

		// An id that isn't a proquint still falls back to the hash of the
		// first message, as a plain client's would.
		let mut request = ChatRequest {
			conversation: Some("not_an_id".to_string()),
			messages: vec![Message::user("first words")],
			..request
		};
		let sync =
			sync_conversation_tree("nobody_with_files", "127.0.0.1", None, &mut request);
		assert_ne!(sync.tree.id, "not_an_id");
		assert!(crate::conversation::is_u32_proquint(&sync.tree.id));
	}

	#[test]
	fn test_detach_is_proxy_only() {
		let request: ChatRequest = serde_json::from_str(
			r#"{"messages":[],"detach":true,"conversation":"babab_babab","stream":true}"#,
		)
		.unwrap();
		assert!(request.detach);
		let upstream = serde_json::to_value(&request).unwrap();
		assert!(upstream.get("detach").is_none());
		assert!(upstream.get("conversation").is_none());
		assert_eq!(upstream["stream"], true);
		let plain: ChatRequest = serde_json::from_str(r#"{"messages":[]}"#).unwrap();
		assert!(!plain.detach);
	}

	#[test]
	fn test_the_stream_flag_goes_upstream_as_decided_here() {
		// A detached body says nothing about streaming; upstream must still
		// be asked for deltas, or the turn completes empty.
		let mut detached: ChatRequest =
			serde_json::from_str(r#"{"messages":[],"detach":true}"#).unwrap();
		assert!(settle_stream_flag(&mut detached));
		assert_eq!(serde_json::to_value(&detached).unwrap()["stream"], true);

		// A plain client that asked for one answer gets one.
		let mut whole: ChatRequest =
			serde_json::from_str(r#"{"messages":[],"stream":false}"#).unwrap();
		assert!(!settle_stream_flag(&mut whole));
		assert_eq!(serde_json::to_value(&whole).unwrap()["stream"], false);

		// And one that said nothing streams, as OpenAI clients expect of us.
		let mut silent: ChatRequest = serde_json::from_str(r#"{"messages":[]}"#).unwrap();
		assert!(settle_stream_flag(&mut silent));
		assert_eq!(serde_json::to_value(&silent).unwrap()["stream"], true);
	}

	fn effort_tree(effort: Option<&str>) -> ConversationTree {
		let mut tree = ConversationTree::new("effort_test".to_string(), Default::default());
		tree.metrics.effort = effort.map(str::to_string);
		tree
	}

	#[test]
	fn test_effort_the_body_wins_and_is_remembered() {
		let mut tree = effort_tree(Some("high"));
		let mut req = request_with(serde_json::json!({ "reasoning_effort": "max" }));
		resolve_effort(&mut req, &mut tree, "anna");
		assert_eq!(tree.metrics.effort.as_deref(), Some("max"));
		assert_eq!(tree.metrics.effort_used.as_deref(), Some("max"));
		assert_eq!(req.extra["enable_thinking"], serde_json::json!(true));
		assert_eq!(req.extra["reasoning_effort"], serde_json::json!("max"));

		// Thinking off is `off`, whatever level rode along.
		let mut tree = effort_tree(Some("high"));
		let mut req = request_with(
			serde_json::json!({ "enable_thinking": false, "reasoning_effort": "max" }),
		);
		resolve_effort(&mut req, &mut tree, "anna");
		assert_eq!(tree.metrics.effort.as_deref(), Some("off"));
		assert_eq!(req.extra["enable_thinking"], serde_json::json!(false));
		assert!(req.extra.get("reasoning_effort").is_none());
	}

	#[test]
	fn test_effort_the_conversation_applies_when_the_body_is_silent() {
		let mut tree = effort_tree(Some("off"));
		let mut req = request_with(serde_json::json!({}));
		resolve_effort(&mut req, &mut tree, "anna");
		assert_eq!(req.extra["enable_thinking"], serde_json::json!(false));
		assert_eq!(tree.metrics.effort_used.as_deref(), Some("off"));

		// "Thinking on" without a level lifts an off conversation to high and
		// keeps a leveled one where it was.
		let mut req = request_with(serde_json::json!({ "enable_thinking": true }));
		resolve_effort(&mut req, &mut tree, "anna");
		assert_eq!(tree.metrics.effort.as_deref(), Some("high"));
		let mut tree = effort_tree(Some("max"));
		let mut req = request_with(serde_json::json!({ "enable_thinking": true }));
		resolve_effort(&mut req, &mut tree, "anna");
		assert_eq!(req.extra["reasoning_effort"], serde_json::json!("max"));

		// A conversation that never had one starts at a default and keeps it.
		let mut tree = effort_tree(None);
		let mut req = request_with(serde_json::json!({}));
		resolve_effort(&mut req, &mut tree, "nobody_with_settings");
		let e = tree.metrics.effort.clone().unwrap();
		assert!(!e.is_empty());
		assert_eq!(tree.metrics.effort_used, tree.metrics.effort);
		assert_eq!(req.extra["reasoning_effort"], serde_json::json!(e));
	}

	#[test]
	fn test_format_duration() {
		assert_eq!(format_duration(500), "500 ms");
		assert_eq!(format_duration(1_500), "1.5 s");
		assert_eq!(format_duration(90_000), "1.5 min");
	}

	#[test]
	fn test_delta_and_named_events() {
		let e = delta_event("hello", false);
		assert!(e.event.is_none());
		assert_eq!(e.data["choices"][0]["delta"]["content"], "hello");

		let e = delta_event("think", true);
		assert_eq!(e.data["choices"][0]["delta"]["reasoning_content"], "think");

		let e = named_event("turn_end", serde_json::json!({ "node": "babad" }));
		assert_eq!(e.event.as_deref(), Some("turn_end"));
		assert_eq!(e.data["node"], "babad");
	}
}
