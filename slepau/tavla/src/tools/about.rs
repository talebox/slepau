//! `about` — what the librarian knows about one thing, in the person's
//! own words (`docs/lanli.md`, seam 9: "search, about and shelves" — the
//! second of the trio, `shelves` superseded by kurji's `views`,
//! `docs/timeline.md` phase 7).
//!
//! One GET to kurji's `/about?b3=` with the asking user's own token —
//! scoped exactly like `find_photos`: not theirs, or never heard of,
//! comes back as kurji's own "Nothing there." The reply is that door's
//! `about()` object verbatim (`b3`, `media`, `caption`, `tags`,
//! `seen_text`, `people`, `when_guess`, `look_kind`, `told`) — everything
//! a person has said about it, newest word first.

use serde_json::{Value, json};

use super::lanli_client::get_json;
use crate::engine::context::ToolContext;

pub fn definition() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "about",
			"description": "What the household's librarian knows about one photo or file — its caption, tags, who's in it, and everything a person has told it about it, newest word first. Takes the b3 hash from a find_photos result.",
			"parameters": {
				"type": "object",
				"properties": {
					"b3": {
						"type": "string",
						"description": "The full b3 hash (from find_photos) to ask about."
					}
				},
				"required": ["b3"]
			}
		}
	})
}

pub fn run(args: Value, ctx: &ToolContext) -> Value {
	let Some(kurji) = ctx.kurji_url.as_deref() else {
		return json!({"error": "No kurji on this box — nobody's looked at the photos."});
	};
	let Some(cookie) = ctx.auth_cookie.as_deref() else {
		return json!({"error": "No session to ask with."});
	};
	let Some(b3) = parse_b3(&args) else {
		return json!({"error": "Say which photo — its b3 hash from find_photos."});
	};
	match get_json(&about_url(kurji, &b3), cookie) {
		Ok(v) => v,
		Err(e) => json!({"error": e}),
	}
}

/// The full b3 to ask about — `None` when it's missing, blank, or not a
/// b3 (64 hex digits) at all, so a made-up id never spends a wire call.
fn parse_b3(args: &Value) -> Option<String> {
	let b3 = args["b3"].as_str()?.trim();
	if b3.len() != 64 || !b3.bytes().all(|b| b.is_ascii_hexdigit()) {
		return None;
	}
	Some(b3.to_owned())
}

/// kurji's about door, the hash url-encoded (it never needs it, but a
/// stray character in `q` shouldn't break the query string).
fn about_url(kurji: &str, b3: &str) -> String {
	let q: String = url::form_urlencoded::byte_serialize(b3.as_bytes()).collect();
	format!("{}/about?b3={q}", kurji.trim_end_matches('/'))
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, Mutex};

	use axum::{
		Router, extract::State, http::HeaderMap, response::IntoResponse, routing::get,
	};
	use common::utils::MutexRecover;

	use super::*;

	const B3_ANNA: &str =
		"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

	#[test]
	fn a_b3_is_required_and_well_formed() {
		assert!(parse_b3(&json!({})).is_none());
		assert!(parse_b3(&json!({"b3": "  "})).is_none());
		assert!(parse_b3(&json!({"b3": "not-a-hash"})).is_none());
		assert_eq!(parse_b3(&json!({"b3": B3_ANNA})), Some(B3_ANNA.to_string()));
		assert_eq!(
			parse_b3(&json!({"b3": format!("  {B3_ANNA}  ")})),
			Some(B3_ANNA.to_string())
		);
	}

	#[test]
	fn the_door_is_encoded_and_the_prefix_tolerated() {
		assert_eq!(
			about_url("http://l/", B3_ANNA),
			format!("http://l/about?b3={B3_ANNA}")
		);
		assert_eq!(
			about_url("http://l/kurji", B3_ANNA),
			format!("http://l/kurji/about?b3={B3_ANNA}")
		);
	}

	/// The fake kurji: owns `B3_ANNA` for anna alone, answers 404 for
	/// anything a cookie doesn't own or never heard of — the same shape
	/// `slepau/kurji/src/librarian.rs::about` answers with.
	#[derive(Default)]
	struct FakeKurji {
		/// cookies seen, in order — proves the asker's own token rode along.
		cookies: Mutex<Vec<String>>,
	}

	async fn about_door(
		State(b): State<Arc<FakeKurji>>,
		headers: HeaderMap,
		axum::extract::Query(q): axum::extract::Query<
			std::collections::HashMap<String, String>,
		>,
	) -> axum::response::Response {
		let cookie = headers
			.get(axum::http::header::COOKIE)
			.and_then(|v| v.to_str().ok())
			.unwrap_or_default()
			.to_string();
		b.cookies.mlock().push(cookie.clone());
		let owner = if cookie.contains("anna") {
			"anna"
		} else {
			"bob"
		};
		let b3 = q.get("b3").cloned().unwrap_or_default();
		if owner == "anna" && b3 == B3_ANNA {
			axum::Json(json!({
				"b3": B3_ANNA, "media": "id_aa", "caption": "Dad laughing.",
			}))
			.into_response()
		} else {
			(axum::http::StatusCode::NOT_FOUND, "Nothing there.").into_response()
		}
	}

	async fn fake_kurji(b: Arc<FakeKurji>) -> String {
		let app = Router::new().route("/about", get(about_door)).with_state(b);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
		format!("http://{addr}")
	}

	fn ctx_at(base: &str, cookie: &str) -> ToolContext {
		ToolContext {
			kurji_url: Some(base.to_string()),
			auth_cookie: Some(cookie.to_string()),
			user: cookie.to_string(),
			..Default::default()
		}
	}

	async fn run_tool(args: Value, ctx: ToolContext) -> Value {
		tokio::task::spawn_blocking(move || run(args, &ctx))
			.await
			.unwrap()
	}

	#[tokio::test]
	async fn the_askers_own_token_rides_along_and_answers_only_their_own() {
		let b = Arc::new(FakeKurji::default());
		let base = fake_kurji(b.clone()).await;

		let anna = run_tool(json!({"b3": B3_ANNA}), ctx_at(&base, "anna-token")).await;
		assert_eq!(anna["caption"], "Dad laughing.");

		let cookies = b.cookies.mlock().clone();
		assert_eq!(cookies, vec!["auth=anna-token".to_string()]);
	}

	/// The gate: a second member's own token, asked about the first
	/// member's content, sees nothing of it — kurji's own "not yours"
	/// answer, not a leaked caption.
	#[tokio::test]
	async fn a_second_member_sees_nothing_of_the_firsts() {
		let b = Arc::new(FakeKurji::default());
		let base = fake_kurji(b.clone()).await;

		let bob = run_tool(json!({"b3": B3_ANNA}), ctx_at(&base, "bob-token")).await;
		assert!(bob["error"].as_str().unwrap().contains("Nothing there"));
		assert!(bob.get("caption").is_none());
	}

	#[tokio::test]
	async fn missing_kurji_session_or_hash_refuses_without_a_wire_call() {
		let out = run_tool(json!({"b3": B3_ANNA}), ToolContext {
			auth_cookie: Some("t".into()),
			..Default::default()
		})
		.await;
		assert!(out["error"].as_str().unwrap().contains("kurji"));

		let out = run_tool(json!({"b3": B3_ANNA}), ToolContext {
			kurji_url: Some("http://127.0.0.1:1".into()),
			..Default::default()
		})
		.await;
		assert!(out["error"].as_str().unwrap().contains("session"));

		let out = run_tool(json!({}), ctx_at("http://127.0.0.1:1", "t")).await;
		assert!(out["error"].as_str().unwrap().contains("b3 hash"));
	}
}
