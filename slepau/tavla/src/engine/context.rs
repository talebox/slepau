//! Tool execution context.

use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

/// Context provided to tools during execution.
///
/// `progress` is an optional channel for tools to report multi-step status
/// updates mid-execution (e.g. "rewriting prompt…", "generating image…").
/// Each update is a JSON object sent as a `tool_progress` SSE event.
/// The sender is unbounded so blocking tools (on `spawn_blocking`) can call
/// `report_progress` without `.await`ing.
#[derive(Clone, Default)]
pub struct ToolContext {
	pub image_gen_url: String,
	/// Smaller/faster model endpoint, used for auxiliary tasks (e.g. prompt rewriting).
	pub upstream_small_url: String,
	/// Engines the embedded metasearch queries (searxng-rs engine names).
	pub search_engines: Vec<String>,
	/// Host whose reachability `system_info` reports.
	pub probe_host: String,
	/// Whitelist of tool names. Empty means all tools allowed.
	pub tool_whitelist: Vec<String>,
	/// Enables the `woman` style (NSFW) in `gen_image`.
	pub nsfw: bool,
	/// Optional channel for mid-execution progress updates (JSON values).
	progress: Option<UnboundedSender<Value>>,
}

impl std::fmt::Debug for ToolContext {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("ToolContext")
			.field("image_gen_url", &self.image_gen_url)
			.field("upstream_small_url", &self.upstream_small_url)
			.field("search_engines", &self.search_engines)
			.field("probe_host", &self.probe_host)
			.field("tool_whitelist", &self.tool_whitelist)
			.field("nsfw", &self.nsfw)
			.field("progress", &self.progress.is_some())
			.finish()
	}
}

impl ToolContext {
	/// Construct from the app config fields (no progress channel).
	pub fn new(
		image_gen_url: String,
		upstream_small_url: String,
		search_engines: Vec<String>,
		probe_host: String,
		tool_whitelist: Vec<String>,
		nsfw: bool,
	) -> Self {
		Self {
			image_gen_url,
			upstream_small_url,
			search_engines,
			probe_host,
			tool_whitelist,
			nsfw,
			progress: None,
		}
	}

	/// Set the progress channel. Called by the executor before running a tool.
	pub fn with_progress(mut self, tx: UnboundedSender<Value>) -> Self {
		self.progress = Some(tx);
		self
	}

	/// Report a progress update. Silently no-ops if no channel is configured.
	/// `data` can be any JSON value — typically `{"status": "...", "detail": "..."}`.
	pub fn report_progress(&self, data: Value) {
		if let Some(tx) = &self.progress {
			let _ = tx.send(data);
		}
	}
}
