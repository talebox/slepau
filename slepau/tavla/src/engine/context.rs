//! Tool execution context.

use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

/// Context provided to tools during execution.
///
/// Carries who is asking (`user`, `ip`, `keeper`, their `auth_cookie`)
/// because tools act *for* that user: `gen_image` posts its output to media
/// with the user's own token, so the image is their record, and vreji logs
/// name them.
///
/// The addresses and the engines are the box's settings as they stood when
/// this turn began (`config::model_images`, `config::model_small`,
/// `config::search_engines`) — built here per turn rather than pinned at
/// boot, so a super who types a new one on a phone is answered on the next
/// one. Which tools exist is asked later still, at the call itself
/// (`tools::allowed`).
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
	/// Where media listens; generated images land there. `None` = no media
	/// on this box, `gen_image` refuses.
	pub media_url: Option<String>,
	/// Where lanli listens; `find_photos`/`tell_librarian` read and tell it
	/// things with the asking user's own token. `None` = no librarian, the
	/// tools refuse.
	pub lanli_url: Option<String>,
	/// Engines the embedded metasearch queries (searxng-rs engine names).
	pub search_engines: Vec<String>,
	/// Host whose reachability `system_info` reports.
	pub probe_host: String,
	/// Who is asking, off the verified token.
	pub user: String,
	/// …and what this turn may reach for: whether they keep this box (the
	/// only turn a shell exists for) and which tools are theirs
	/// (`tools::allowed`, docs/auth_super.md §§10-11).
	pub who: crate::tools::Asker,
	/// The user's own `auth` token, forwarded when tavla acts for them.
	pub auth_cookie: Option<String>,
	/// The client address, for vreji records.
	pub ip: Option<std::net::IpAddr>,
	/// Optional channel for mid-execution progress updates (JSON values).
	/// Set through [`ToolContext::with_progress`]; public only so the proxy
	/// can build a context with struct syntax + `Default`.
	pub progress: Option<UnboundedSender<Value>>,
}

impl std::fmt::Debug for ToolContext {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("ToolContext")
			.field("image_gen_url", &self.image_gen_url)
			.field("upstream_small_url", &self.upstream_small_url)
			.field("media_url", &self.media_url)
			.field("lanli_url", &self.lanli_url)
			.field("search_engines", &self.search_engines)
			.field("probe_host", &self.probe_host)
			.field("user", &self.user)
			.field("who", &self.who)
			.field("ip", &self.ip)
			.field("progress", &self.progress.is_some())
			.finish()
	}
}

impl ToolContext {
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
