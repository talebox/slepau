//! Paths, configuration, and the shared HTTP client.
//!
//! Env config in the `common::conf` shape: every name resolves as
//! `TAVLA_{NAME}` first and `{NAME}` second, so the one binary and the
//! per-service dev lane read the very same values out of
//! `config/tavla/*.toml` / `config/talebox/*.toml`.

use std::{path::PathBuf, sync::OnceLock};

use common::conf::Conf;

use crate::serve::SERVICE;

/// One env read, through the service's prefix rule.
fn var(name: &str) -> Option<String> { Conf::var(SERVICE, name) }

// ============================================================================
// Path Utilities
// ============================================================================

/// Runtime data directory (conversations, charts, system_prompt.md).
///
/// `TAVLA_DATA_FOLDER` overrides. The debug default keeps savefiles under
/// the repo's `.tmp/`, where every other slepau's dev lane puts them; a
/// release binary uses `./data` next to wherever it runs.
pub fn data_dir() -> PathBuf {
	if let Some(dir) = var("DATA_FOLDER") {
		return PathBuf::from(dir);
	}

	#[cfg(debug_assertions)]
	return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.tmp/tavla");

	#[cfg(not(debug_assertions))]
	PathBuf::from("data")
}

// ============================================================================
// Configuration
// ============================================================================

#[derive(Debug, Clone, Default)]
pub struct AppConfig {
	/// The LLM upstream (`TAVLA_UPSTREAM_URL`). Empty means every chat turn
	/// answers with an error — the service still boots, so a box without an
	/// inference URL isn't a boot failure.
	pub upstream_url: String,
	/// Smaller/faster model endpoint, used for auxiliary tasks (e.g. prompt
	/// rewriting). `TAVLA_UPSTREAM_SMALL_URL`.
	pub upstream_small_url: String,
	/// ComfyUI, for `gen_image`. `TAVLA_IMAGE_GEN_URL`.
	pub image_gen_url: String,
	/// Where media listens — generated images land there as the user's own
	/// records, never in tavla's data dir. See [`media_url`].
	pub media_url: Option<String>,
	/// Where lanli listens — `review_filing` reads the librarian's open
	/// proposals there with the asking user's token. See [`lanli_url`].
	pub lanli_url: Option<String>,
	/// Engines the embedded web_search metasearch queries (searxng-rs names).
	/// `TAVLA_SEARCH_ENGINES`, comma-separated.
	pub search_engines: Vec<String>,
	/// Maximum number of tool-execution round-trips per turn.
	pub max_iterations: u8,
	/// Host whose reachability `system_info` probes (defaults to the
	/// upstream host).
	pub probe_host: Option<String>,
	/// Whitelist of tool names exposed to the LLM (`TAVLA_TOOL_WHITELIST`,
	/// comma-separated). Empty means every tool **except `execute`**: a
	/// remote shell is opt-in by name, never a default — and even named it
	/// stays admin-only (see `tools::find`).
	pub tool_whitelist: Vec<String>,
}

fn default_search_engines() -> Vec<String> {
	["duckduckgo", "brave", "wikipedia"]
		.map(String::from)
		.to_vec()
}

/// Where media listens, if this box knows: `TAVLA_MEDIA_URL`, `MEDIA_URL`
/// (the one binary's config and the stack set it), else `MEDIA_SOCKET`
/// dressed as a loopback URL. `None` disables `gen_image` and the claims
/// reconciler — a box with no media has nowhere to put an image.
pub fn media_url() -> Option<String> {
	var("MEDIA_URL").or_else(|| {
		var("MEDIA_SOCKET").map(|v| format!("http://{}", v.replace("0.0.0.0", "127.0.0.1")))
	})
}

/// Where lanli listens, the same rule: `TAVLA_LANLI_URL`, `LANLI_URL`,
/// else `LANLI_SOCKET` dressed as a loopback URL. `None` disables
/// `review_filing` — a box with no librarian has nothing to review.
pub fn lanli_url() -> Option<String> {
	var("LANLI_URL").or_else(|| {
		var("LANLI_SOCKET").map(|v| format!("http://{}", v.replace("0.0.0.0", "127.0.0.1")))
	})
}

impl AppConfig {
	/// Resolve out of the environment, once per process.
	pub fn from_env() -> Self {
		Self {
			upstream_url: var("UPSTREAM_URL").unwrap_or_default(),
			upstream_small_url: var("UPSTREAM_SMALL_URL").unwrap_or_default(),
			image_gen_url: var("IMAGE_GEN_URL").unwrap_or_default(),
			media_url: media_url(),
			lanli_url: lanli_url(),
			search_engines: var("SEARCH_ENGINES")
				.map(|v| v.split(',').map(|s| s.trim().to_string()).collect())
				.unwrap_or_else(default_search_engines),
			max_iterations: var("MAX_ITERATIONS")
				.and_then(|v| v.parse().ok())
				.unwrap_or(12),
			probe_host: var("PROBE_HOST"),
			tool_whitelist: var("TOOL_WHITELIST")
				.map(|v| v.split(',').map(|s| s.trim().to_string()).collect())
				.unwrap_or_default(),
		}
	}

	/// Host to probe in `system_info`: explicit config or the upstream host.
	pub fn probe_host(&self) -> String {
		if let Some(host) = &self.probe_host {
			return host.clone();
		}
		url::Url::parse(&self.upstream_url)
			.ok()
			.and_then(|u| u.host_str().map(|h| h.to_string()))
			.unwrap_or_default()
	}
}

// ============================================================================
// HTTP Client
// ============================================================================

/// Build the shared reqwest client used for upstream requests.
/// Compression is disabled so SSE chunks pass through unmodified.
pub fn build_http_client() -> reqwest::Client {
	reqwest::Client::builder()
		.no_gzip()
		.no_brotli()
		.no_deflate()
		.build()
		.expect("failed to build HTTP client")
}

/// The auth cookie's value off a request's headers — the user's own token,
/// forwarded when tavla acts *for* them (the image POST to media).
pub fn auth_cookie(headers: &axum::http::HeaderMap) -> Option<String> {
	headers
		.get(axum::http::header::COOKIE)?
		.to_str()
		.ok()?
		.split(';')
		.filter_map(|kv| kv.trim().split_once('='))
		.find(|(k, _)| *k == "auth")
		.map(|(_, v)| v.to_string())
}

static CONFIG: OnceLock<AppConfig> = OnceLock::new();

/// The process-wide config handle, resolved on first use.
pub fn config() -> &'static AppConfig { CONFIG.get_or_init(AppConfig::from_env) }

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn test_data_dir() {
		// Debug builds land in the repo's .tmp; either way the leaf is tavla's.
		assert!(data_dir().ends_with("tavla") || data_dir().ends_with("data"));
	}

	#[test]
	fn test_auth_cookie() {
		let mut headers = axum::http::HeaderMap::new();
		headers.insert(
			axum::http::header::COOKIE,
			"other=1; auth=v4.public.token; x=2".parse().unwrap(),
		);
		assert_eq!(auth_cookie(&headers).as_deref(), Some("v4.public.token"));
		assert_eq!(auth_cookie(&Default::default()), None);
	}
}
