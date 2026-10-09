// Only the `web-search` feature builds this module: `searxng-rs` is a whole
// second HTTP/TLS stack (openssl, reqwest 0.11, axum 0.7, tera …), 129.5s of
// unit time in the dev graph's cold build. A build without the feature gets an
// empty module and no `web_search` entry in `TOOLS` — see `tools/mod.rs`.
#![cfg(feature = "web-search")]

//! Web search via the embedded `searxng-rs` metasearch library.
//!
//! The `Search` executor is built once (lazily): engine construction and the
//! pooled HTTP client are the expensive parts, and reusing the client keeps
//! connection pooling effective. `Search::execute` fans out to all requested
//! engines concurrently with per-engine timeouts, so a query costs roughly the
//! latency of the slowest engine (bounded at 5s by default).

use std::{
	collections::HashMap,
	sync::{Arc, OnceLock},
};

use searxng::{
	Search, SearchQuery, config::Settings, engines::EngineLoader, network::HttpClient,
	query::TimeRange, search::EngineRef,
};
use serde_json::{Value, json};

use crate::engine::context::ToolContext;

pub fn definition() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "web_search",
			"description": "Search the web for information (metasearch across multiple engines)",
			"parameters": {
				"type": "object",
				"properties": {
					"query": {"type": "string"},
					"top_n": {"type": "integer", "default": 5},
					"recency_days": {"type": "integer"}
				},
				"required": ["query"]
			}
		}
	})
}

/// Shared search executor: all engines loaded + one pooled HTTP client.
fn search() -> Result<&'static Search, String> {
	static SEARCH: OnceLock<Result<Search, String>> = OnceLock::new();
	SEARCH
		.get_or_init(|| {
			let settings = Settings::default();
			let client = HttpClient::with_settings(&settings.outgoing)
				.map_err(|e| format!("Failed to build search HTTP client: {}", e))?;
			let registry = EngineLoader::load(&settings)
				.map_err(|e| format!("Failed to load search engines: {}", e))?;
			Ok(Search::new(client, Arc::new(registry)))
		})
		.as_ref()
		.map_err(|e| e.clone())
}

fn time_range_from_days(days: u64) -> TimeRange {
	match days {
		0..=1 => TimeRange::Day,
		2..=7 => TimeRange::Week,
		8..=31 => TimeRange::Month,
		_ => TimeRange::Year,
	}
}

/// Execute a web search. Async-native: runs directly on the runtime,
/// engines are queried in parallel by the library.
pub async fn run(args: Value, ctx: &ToolContext) -> Value {
	let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
	if query.trim().is_empty() {
		return json!({"error": "Missing 'query' argument"});
	}
	let top_n = args.get("top_n").and_then(|v| v.as_u64()).unwrap_or(5) as usize;
	let time_range = args
		.get("recency_days")
		.and_then(|v| v.as_u64())
		.map(time_range_from_days);

	let search = match search() {
		Ok(s) => s,
		Err(e) => return json!({"error": e}),
	};

	let engine_refs: Vec<EngineRef> = ctx
		.search_engines
		.iter()
		.map(|name| EngineRef::new(name.as_str(), "general"))
		.collect();
	if engine_refs.is_empty() {
		return json!({"error": "No search engines are on — a super turns some on in Settings."});
	}

	let search_query = SearchQuery {
		query: query.to_string(),
		engine_refs,
		lang: "all".to_string(),
		safesearch: 0,
		pageno: 1,
		time_range,
		timeout_limit: None,
		external_bang: None,
		redirect_to_first: false,
		engine_data: HashMap::new(),
	};

	let container = search.execute(&search_query).await;

	// Compact output: only what the LLM needs, ordered by relevance score.
	let results: Vec<Value> = container
		.get_ordered_results()
		.into_iter()
		.take(top_n)
		.map(|r| {
			let mut entry = json!({
				"title": r.title,
				"url": r.url,
				"engines": r.engines.iter().cloned().collect::<Vec<_>>(),
			});
			if let Some(content) = r.content {
				entry["content"] = json!(content);
			}
			if let Some(date) = r.metadata.published_date {
				entry["published_date"] = json!(date);
			}
			entry
		})
		.collect();

	let no_results = results.is_empty();
	let mut out = json!({"query": query, "results": results});

	let answers: Vec<String> = container
		.get_answers()
		.into_iter()
		.map(|a| a.answer)
		.collect();
	if !answers.is_empty() {
		out["answers"] = json!(answers);
	}

	// Surface engine failures only when they matter (nothing came back).
	let unresponsive = container.get_unresponsive();
	if no_results && !unresponsive.is_empty() {
		out["unresponsive_engines"] = json!(
			unresponsive
				.into_iter()
				.map(|e| format!("{}: {}", e.name, e.error))
				.collect::<Vec<_>>()
		);
	}

	out
}

#[cfg(test)]
mod tests {
	use std::{
		sync::Arc,
		time::{Duration, Instant},
	};

	use super::*;

	#[test]
	fn test_time_range_mapping() {
		assert!(matches!(time_range_from_days(1), TimeRange::Day));
		assert!(matches!(time_range_from_days(7), TimeRange::Week));
		assert!(matches!(time_range_from_days(30), TimeRange::Month));
		assert!(matches!(time_range_from_days(365), TimeRange::Year));
	}

	#[tokio::test]
	async fn test_run_requires_query() {
		let ctx = ToolContext::default();
		let out = run(json!({}), &ctx).await;
		assert!(out.get("error").is_some());
	}

	/// Requires internet access.
	#[tokio::test]
	#[ignore]
	async fn test_live_search() {
		let ctx = ToolContext {
			search_engines: vec!["duckduckgo".into(), "brave".into(), "wikipedia".into()],
			..Default::default()
		};
		let out = run(
			json!({"query": "rust programming language", "top_n": 3}),
			&ctx,
		)
		.await;
		println!("{}", serde_json::to_string_pretty(&out).unwrap());
		let results = out["results"].as_array().expect("results array");
		assert!(!results.is_empty(), "expected live results: {}", out);
		assert!(results.len() <= 3);
		assert!(results[0]["url"].is_string());
	}

	/// Requires internet access.
	///
	/// Regression guard for a hang where multiple concurrent `web_search` calls
	/// (each fanning out to 3 engines through the shared `OnceLock` executor and
	/// pooled HTTP client) stalled the driving task on SSE backpressure, which
	/// starved the per-engine `tokio::time::timeout`s so they never fired.
	/// The fix spawns each tool call as its own task; this test asserts that N
	/// concurrent searches all complete within a bounded wall-clock budget
	/// (each search is internally bounded at ~5s by the executor's per-engine
	/// timeout, so the whole batch should finish well under the budget). A
	/// regression hangs the test rather than passing silently.
	#[tokio::test]
	#[ignore]
	async fn test_live_concurrent_searches() {
		let ctx = Arc::new(ToolContext {
			search_engines: vec!["duckduckgo".into(), "brave".into(), "wikipedia".into()],
			..Default::default()
		});
		let queries = [
			"Anthropic Claude generating broken bad code for LLM training instead of refusing",
			"Anthropic Claude sabotage malicious code LLM development sneaky refusal",
		];

		// Bounded budget: 3 concurrent searches, each ≤ ~5s per-engine timeout,
		// fanned out → expect well under 30s. Use 60s as a generous ceiling so
		// transient network slowness doesn't flake, but a true hang (no
		// timeout ever firing) blows past it.
		const BUDGET: Duration = Duration::from_secs(60);

		let started = Instant::now();
		let mut handles = Vec::new();
		for q in queries {
			let ctx = ctx.clone();
			handles.push(tokio::spawn(async move {
				run(json!({"query": q, "top_n": 3}), &ctx).await
			}));
		}

		let mut all_results = Vec::new();
		for h in handles {
			let out = tokio::time::timeout(BUDGET, h)
				.await
				.expect("search task did not complete within budget")
				.expect("search task panicked");
			let results = out["results"].as_array().expect("results array");
			assert!(
				!results.is_empty(),
				"expected live results for query: {} (got: {})",
				out["query"],
				out
			);
			assert!(results[0]["url"].is_string());
			all_results.push(out);
		}

		let elapsed = started.elapsed();
		assert!(
			elapsed < BUDGET,
			"concurrent batch took {:?}, expected < {:?}",
			elapsed,
			BUDGET
		);
		assert_eq!(all_results.len(), queries.len());
		println!("3 concurrent searches completed in {:?}", elapsed);
	}

	/// Requires internet access.
	///
	/// Reproduces the server's exact tool-execution path: runs `web_search`
	/// through `execute_tool_call` (which wraps the async runner in a
	/// `select!` with a progress-forwarder) with a live progress channel and
	/// two concurrent calls — matching the scenario that hung in production.
	/// A regression hangs this test past the budget.
	#[tokio::test]
	#[ignore]
	async fn test_live_concurrent_via_executor() {
		use crate::{engine::executor::execute_tool_call, types::ToolCall};

		let ctx = Arc::new(ToolContext {
			search_engines: vec!["duckduckgo".into(), "brave".into(), "wikipedia".into()],
			..Default::default()
		});
		let queries = [
			"Anthropic Claude generating broken bad code for LLM training instead of refusing",
			"Anthropic Claude sabotage malicious code LLM development sneaky refusal",
		];
		const BUDGET: Duration = Duration::from_secs(60);

		let started = Instant::now();
		let mut handles = Vec::new();
		for (i, q) in queries.iter().enumerate() {
			let call = ToolCall {
				id: format!("test-{i}"),
				tool_type: "function".to_string(),
				function: crate::types::FunctionCall {
					name: "web_search".to_string(),
					arguments: json!({"query": q, "top_n": 3}).to_string(),
				},
			};
			let ctx = ctx.clone();
			handles.push(tokio::spawn(async move {
				let (prog_tx, _prog_rx) = tokio::sync::mpsc::unbounded_channel();
				execute_tool_call(&call, &ctx, Some(&prog_tx)).await
			}));
		}

		for (i, h) in handles.into_iter().enumerate() {
			let result = tokio::time::timeout(BUDGET, h)
				.await
				.expect("executor task did not complete within budget")
				.expect("executor task panicked");
			assert!(
				!result.is_empty(),
				"empty result for query {}: {}",
				queries[i],
				result
			);
		}
		println!(
			"2 concurrent executor searches completed in {:?}",
			started.elapsed()
		);
	}
}
