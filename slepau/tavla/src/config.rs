//! Paths, configuration, and the shared HTTP client.
//!
//! Standalone for now: at wire-in this module gives way to `common::conf`
//! (`TAVLA_*` env from `config/*.toml`) and a `routes.toml` entry.

use std::{env, fs, path::PathBuf};

use serde::Deserialize;

// ============================================================================
// Path Utilities
// ============================================================================

/// Runtime data directory (conversations, charts, images, system_prompt.md).
///
/// `TAVLA_DATA` overrides. The debug default keeps savefiles under the
/// repo's `.tmp/`, where every other slepau's dev lane puts them; a release
/// binary uses `./data` next to wherever it runs.
pub fn data_dir() -> PathBuf {
	if let Ok(dir) = env::var("TAVLA_DATA") {
		return PathBuf::from(dir);
	}

	#[cfg(debug_assertions)]
	return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.tmp/tavla");

	#[cfg(not(debug_assertions))]
	PathBuf::from("data")
}

/// Where config.toml lives: `TAVLA_CONFIG` override, the crate dir in debug,
/// the cwd in release.
fn config_path() -> PathBuf {
	if let Ok(path) = env::var("TAVLA_CONFIG") {
		return PathBuf::from(path);
	}

	#[cfg(debug_assertions)]
	return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config.toml");

	#[cfg(not(debug_assertions))]
	PathBuf::from("config.toml")
}

// ============================================================================
// Configuration
// ============================================================================

#[derive(Debug, Deserialize, Clone)]
pub struct ServerConfig {
	#[serde(default = "default_host")]
	pub host: String,
	#[serde(default = "default_port")]
	pub port: u16,
}

#[derive(Debug, Deserialize, Clone)]
pub struct UpstreamConfig {
	pub url: String,
	/// Smaller/faster model endpoint, used for auxiliary tasks (e.g. prompt rewriting).
	#[serde(default)]
	pub url_small: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ToolsConfig {
	#[serde(default)]
	pub image_gen_url: String,
	/// Engines the embedded web_search metasearch queries (searxng-rs names).
	#[serde(default = "default_search_engines")]
	pub search_engines: Vec<String>,
	/// Maximum number of tool-execution round-trips per turn.
	#[serde(default = "default_max_iterations")]
	pub max_iterations: u8,
	/// Host whose reachability `system_info` probes (defaults to the upstream host).
	#[serde(default)]
	pub probe_host: Option<String>,
	/// Whitelist of tool names exposed to the LLM. Tools not listed here are hidden.
	/// Defaults to all tools if empty or absent.
	#[serde(default)]
	pub tool_whitelist: Vec<String>,
	/// Enables the `woman` style (NSFW LoRAs + explicit prompt rewriting) in `gen_image`.
	#[serde(default)]
	pub nsfw: bool,
}

fn default_host() -> String { "0.0.0.0".to_string() }

fn default_port() -> u16 { 9001 }

fn default_max_iterations() -> u8 { 12 }

fn default_search_engines() -> Vec<String> {
	["duckduckgo", "brave", "wikipedia"]
		.map(String::from)
		.to_vec()
}

impl Default for ServerConfig {
	fn default() -> Self {
		Self {
			host: default_host(),
			port: default_port(),
		}
	}
}

impl Default for ToolsConfig {
	fn default() -> Self {
		Self {
			image_gen_url: String::new(),
			search_engines: default_search_engines(),
			max_iterations: default_max_iterations(),
			probe_host: None,
			tool_whitelist: Vec::new(),
			nsfw: false,
		}
	}
}

#[derive(Debug, Deserialize, Clone)]
pub struct AppConfig {
	#[serde(default)]
	pub server: ServerConfig,
	pub upstream: UpstreamConfig,
	#[serde(default)]
	pub tools: ToolsConfig,
}

impl AppConfig {
	/// Load config.toml (see [`config_path`]), then apply env overrides
	/// (`TAVLA_HOST`, `TAVLA_PORT`, `TAVLA_UPSTREAM_URL`).
	pub fn load() -> Result<Self, Box<dyn std::error::Error>> {
		let path = config_path();
		let text = fs::read_to_string(&path).map_err(|e| {
			format!(
				"no config at {} ({}) — copy config.example.toml there and set your upstream",
				path.display(),
				e
			)
		})?;
		let mut config: Self = toml::from_str(&text)?;

		if let Ok(host) = env::var("TAVLA_HOST") {
			config.server.host = host;
		}
		if let Ok(port) = env::var("TAVLA_PORT") {
			config.server.port = port.parse()?;
		}
		if let Ok(url) = env::var("TAVLA_UPSTREAM_URL") {
			config.upstream.url = url;
		}
		if let Ok(url) = env::var("TAVLA_UPSTREAM_SMALL_URL") {
			config.upstream.url_small = url;
		}

		Ok(config)
	}

	/// Host to probe in `system_info`: explicit config or the upstream host.
	pub fn probe_host(&self) -> String {
		if let Some(host) = &self.tools.probe_host {
			return host.clone();
		}
		url::Url::parse(&self.upstream.url)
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

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn test_data_dir() {
		// Debug builds land in the repo's .tmp; either way the leaf is tavla's.
		assert!(data_dir().ends_with("tavla") || data_dir().ends_with("data"));
	}
}
