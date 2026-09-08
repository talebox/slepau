//! Tool implementations for Tavla.
//!
//! Every tool lives in its own module and exposes:
//! - a `definition() -> Value` returning its OpenAI function schema
//! - a `run(args, ctx) -> Value` runner (async for async-native tools)
//!
//! (`basic.rs` bundles several tiny tools and prefixes those with
//! `def_` / `run_` instead.)
//!
//! The `TOOLS` registry below is the single source of truth wiring a tool
//! name to both its schema and its runner. Adding a tool means writing the
//! module and adding one `ToolSpec` entry here.

pub mod about;
pub mod basic;
pub mod execute;
pub mod find_photos;
pub mod gen_chart;
pub mod gen_image;
pub mod lanli_client;
pub mod system_info;
pub mod tell_librarian;
pub mod views;
pub mod weather;
pub mod web_search;

use std::{future::Future, pin::Pin, sync::OnceLock, time::Duration};

use serde_json::Value;

use crate::engine::context::ToolContext;

// ============================================================================
// Registry
// ============================================================================

pub type ToolFn = fn(Value, &ToolContext) -> Value;
pub type AsyncToolFn =
	fn(Value, ToolContext) -> Pin<Box<dyn Future<Output = Value> + Send>>;

/// How a tool executes.
pub enum Runner {
	/// Blocking implementation; the executor runs it via `spawn_blocking`.
	Blocking(ToolFn),
	/// Async-native implementation; runs directly on the runtime.
	Async(AsyncToolFn),
}

/// A registered tool: name + OpenAI schema + runner.
pub struct ToolSpec {
	pub name: &'static str,
	pub definition: fn() -> Value,
	pub runner: Runner,
}

pub static TOOLS: &[ToolSpec] = &[
	ToolSpec {
		name: "get_random_number",
		definition: basic::def_random_number,
		runner: Runner::Blocking(basic::run_random_number),
	},
	ToolSpec {
		name: "get_current_time",
		definition: basic::def_current_time,
		runner: Runner::Blocking(basic::run_current_time),
	},
	ToolSpec {
		name: "generate_uuid",
		definition: basic::def_generate_uuid,
		runner: Runner::Blocking(basic::run_generate_uuid),
	},
	ToolSpec {
		name: "calculate_expression",
		definition: basic::def_calculate_expression,
		runner: Runner::Blocking(basic::run_calculate_expression),
	},
	ToolSpec {
		name: "web_search",
		definition: web_search::definition,
		runner: Runner::Async(|args, ctx| {
			Box::pin(async move { web_search::run(args, &ctx).await })
		}),
	},
	ToolSpec {
		name: "execute",
		definition: execute::definition,
		runner: Runner::Blocking(execute::run),
	},
	ToolSpec {
		name: "weather",
		definition: weather::definition,
		runner: Runner::Blocking(weather::run),
	},
	ToolSpec {
		name: "gen_image",
		definition: gen_image::definition,
		runner: Runner::Blocking(gen_image::run),
	},
	ToolSpec {
		name: "gen_chart",
		definition: gen_chart::definition,
		runner: Runner::Blocking(gen_chart::run),
	},
	ToolSpec {
		name: "system_info",
		definition: system_info::definition,
		runner: Runner::Blocking(system_info::run),
	},
	// The librarian answers with the user's own token, so these only ever
	// see (and say things about) what the user owns. The cards tool
	// (`review_filing`) never ships (docs/lanli.md, seam 4) — the
	// librarian holds no pen to review a filing with any more.
	ToolSpec {
		name: "find_photos",
		definition: find_photos::definition,
		runner: Runner::Blocking(find_photos::run),
	},
	ToolSpec {
		name: "tell_librarian",
		definition: tell_librarian::definition,
		runner: Runner::Blocking(tell_librarian::run),
	},
	// Seam 9's trio: `search` (find_photos, above), `about` and `views` —
	// each a plain GET with the asker's own token, never tavla's service
	// identity, never proposing or acting (docs/lanli.md, seam 9;
	// `shelves` superseded by kurji's `views`, docs/timeline.md phase 7).
	ToolSpec {
		name: "about",
		definition: about::definition,
		runner: Runner::Blocking(about::run),
	},
	ToolSpec {
		name: "views",
		definition: views::definition,
		runner: Runner::Blocking(views::run),
	},
];

/// May this tool exist for this request?
///
/// The whitelist rule: empty means every tool **except `execute`**. A
/// remote shell is never a default — it has to be named in
/// `TAVLA_TOOL_WHITELIST`, and even named it only exists for a **keeper's**
/// turn: a shell on this box is the super's, by the rule the whole ladder
/// is drawn from (docs/auth_super.md, "The rule" — could the keeper do it
/// anyway with a shell on the machine? then it is super's). An admin runs
/// the people, and the assistant handing them a shell would be the box
/// arriving by the back door.
fn allowed(t: &ToolSpec, whitelist: &[String], keeper: bool) -> bool {
	let named = whitelist.iter().any(|w| w == t.name);
	if t.name == "execute" {
		return named && keeper;
	}
	whitelist.is_empty() || named
}

/// Look up a tool by name, respecting the whitelist and the shell gate.
pub fn find(name: &str, whitelist: &[String], keeper: bool) -> Option<&'static ToolSpec> {
	TOOLS
		.iter()
		.find(|t| t.name == name)
		.filter(|t| allowed(t, whitelist, keeper))
}

/// All tool schemas this request may see, in registry order.
///
/// The `woman` style is always stripped from `gen_image`'s schema: nsfw is
/// a claim someday, not a server config, so today it is off for everyone.
pub fn get_tool_definitions(whitelist: &[String], keeper: bool) -> Vec<Value> {
	TOOLS
		.iter()
		.filter(|t| allowed(t, whitelist, keeper))
		.map(|t| {
			let def = (t.definition)();
			if t.name == "gen_image" {
				strip_woman_style(&def)
			} else {
				def
			}
		})
		.collect()
}

/// Remove `"woman"` from the `gen_image` style enum so the LLM never offers it.
fn strip_woman_style(def: &Value) -> Value {
	let mut d = def.clone();
	if let Some(style) = d
		.get_mut("function")
		.and_then(|f| f.get_mut("parameters"))
		.and_then(|p| p.get_mut("properties"))
		.and_then(|p| p.get_mut("style"))
		.and_then(|s| s.get_mut("enum"))
		.and_then(|e| e.as_array_mut())
	{
		style.retain(|v| v.as_str() != Some("woman"));
	}
	d
}

// ============================================================================
// Shared HTTP client
// ============================================================================

/// Shared blocking HTTP client for tools (connection pooling + sane timeouts).
/// Only call from blocking runners (`Runner::Blocking` runs on a blocking
/// thread, so this is safe there).
pub(crate) fn http_client() -> &'static reqwest::blocking::Client {
	static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
	CLIENT.get_or_init(|| {
		reqwest::blocking::Client::builder()
			.connect_timeout(Duration::from_secs(5))
			.timeout(Duration::from_secs(20))
			.user_agent("tavla-tools/0.1")
			.build()
			.expect("failed to build blocking HTTP client")
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn test_registry_names_match_definitions() {
		let mut seen = std::collections::HashSet::new();
		for spec in TOOLS {
			assert!(seen.insert(spec.name), "duplicate tool name: {}", spec.name);
			let def = (spec.definition)();
			assert_eq!(
				def["function"]["name"].as_str(),
				Some(spec.name),
				"schema name mismatch for '{}'",
				spec.name
			);
			assert_eq!(def["type"].as_str(), Some("function"));
			assert!(
				def["function"]["parameters"]["type"].as_str() == Some("object"),
				"'{}' parameters must be an object schema",
				spec.name
			);
		}
	}

	#[test]
	fn test_find() {
		let all: Vec<String> = Vec::new();
		assert!(find("weather", &all, false).is_some());
		assert!(find("nope", &all, false).is_none());

		let restricted = vec!["weather".to_string()];
		assert!(find("weather", &restricted, false).is_some());
		assert!(find("execute", &restricted, false).is_none());
	}

	#[test]
	fn execute_is_the_keepers_only_and_never_a_default() {
		let all: Vec<String> = Vec::new();
		// Out of the default whitelist, even for the keeper of the box
		assert!(find("execute", &all, true).is_none());
		assert!(find("execute", &all, false).is_none());

		// Named in the whitelist: still only a keeper's tool
		let named = vec!["execute".to_string()];
		assert!(find("execute", &named, true).is_some());
		assert!(find("execute", &named, false).is_none());

		// …and the schema handed to the model says the same thing
		let names = |defs: Vec<Value>| {
			defs
				.iter()
				.map(|d| d["function"]["name"].as_str().unwrap().to_owned())
				.collect::<Vec<_>>()
		};
		assert!(!names(get_tool_definitions(&all, true)).contains(&"execute".into()));
		assert!(names(get_tool_definitions(&named, true)).contains(&"execute".into()));
		assert!(!names(get_tool_definitions(&named, false)).contains(&"execute".into()));
	}

	#[test]
	fn the_woman_style_is_always_stripped() {
		// nsfw is a claim someday, not a server config — no request sees it
		let defs = get_tool_definitions(&[], true);
		let gen_def = defs
			.iter()
			.find(|d| d["function"]["name"] == "gen_image")
			.unwrap();
		let styles = gen_def["function"]["parameters"]["properties"]["style"]["enum"]
			.as_array()
			.unwrap();
		assert!(!styles.iter().any(|v| v == "woman"));
	}
}
