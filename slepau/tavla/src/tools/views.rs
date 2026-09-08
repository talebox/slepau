//! `views` — what exhibitions this person has, and what one is made of
//! (`docs/lanli.md`, seam 9's third tool: kurji's views supersede lanli's
//! `shelves`, `docs/timeline.md` phase 7; `docs/kurji.md`'s views are
//! "membership + layout + fence"). GETs to kurji's (media's) own view
//! doors, both with the asking user's own token — those doors already
//! scope to the owner (`slepau/media/src/views.rs`'s `login_required` +
//! per-owner lookups), so this tool adds nothing but a name lookup on
//! top of what they already answer.
//!
//! **The members door landed** (`GET /media/views/{id}?after=<media_id>`,
//! `slepau/media/src/views.rs`'s `views_get`): the same fence-aware
//! `resolve_view` the count comes from, sliced to a page of media ids —
//! up to 200, ascending, `after` an exclusive cursor. A named lookup
//! rides it, so "what's in Grandma's photos" answers with the actual
//! media ids, not just a size; `after` in the tool's own arguments pages
//! a big view the same way. `GET /media/views` (list) still answers only
//! names and counts — a page of every view's members would bloat a plain
//! "what views do I have" answer for nothing the question asked.

use serde_json::{Value, json};

use super::lanli_client::get_json;
use crate::engine::context::ToolContext;

pub fn definition() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "views",
			"description": "List the user's own views — their saved photo collections, like 'Grandma's photos' or 'Tax stuff' — or look one up by name to see what it's made of, how many things are in it, and the media ids of what's actually inside.",
			"parameters": {
				"type": "object",
				"properties": {
					"name": {
						"type": "string",
						"description": "The view's name (or part of it) to look up. Omit to list every view the user has."
					},
					"after": {
						"type": "string",
						"description": "Only with `name`: page past this media id (the last one from a previous answer) to see more of a big view."
					}
				}
			}
		}
	})
}

pub fn run(args: Value, ctx: &ToolContext) -> Value {
	let Some(media) = ctx.media_url.as_deref() else {
		return json!({"error": "No media on this box — nothing to look at."});
	};
	let Some(cookie) = ctx.auth_cookie.as_deref() else {
		return json!({"error": "No session to look with."});
	};
	let media = media.trim_end_matches('/');
	let name = args["name"]
		.as_str()
		.map(str::trim)
		.filter(|s| !s.is_empty());
	let after = args["after"]
		.as_str()
		.map(str::trim)
		.filter(|s| !s.is_empty());

	let views = match get_json(&format!("{media}/views"), cookie) {
		Ok(v) => v.as_array().cloned().unwrap_or_default(),
		Err(e) => return json!({"error": e}),
	};

	match name {
		None => Value::Array(
			views
				.iter()
				.map(|v| with_count(v, get_count(media, v, cookie)))
				.collect(),
		),
		Some(name) => match find_by_name(&views, name) {
			None => json!({
				"error": format!("No view called '{name}' — say a name from your views."),
			}),
			Some(v) => with_members(v, get_view_page(media, v, cookie, after)),
		},
	}
}

/// The named view, matched first exact (case-insensitive), then by
/// substring — same forgiving lookup `find_photos`' words already are.
fn find_by_name<'a>(views: &'a [Value], name: &str) -> Option<&'a Value> {
	let wanted = name.to_lowercase();
	views
		.iter()
		.find(|v| {
			v["name"]
				.as_str()
				.is_some_and(|n| n.to_lowercase() == wanted)
		})
		.or_else(|| {
			views.iter().find(|v| {
				v["name"]
					.as_str()
					.is_some_and(|n| n.to_lowercase().contains(&wanted))
			})
		})
}

/// `GET /media/views/{id}[?after=]`'s own answer, whole — `count`, a page
/// of `members`, and `more` — or `None` when the id is missing or the
/// door refuses (never a guessed number, never a fabricated list).
fn get_view_page(
	media: &str,
	view: &Value,
	cookie: &str,
	after: Option<&str>,
) -> Option<Value> {
	let id = view["id"].as_str()?;
	let mut path = format!("{media}/views/{id}");
	if let Some(after) = after {
		path.push_str("?after=");
		path.push_str(after);
	}
	get_json(&path, cookie).ok()
}

/// One view's resolved count alone, from `GET /media/views/{id}` — the
/// listing's own need, which never wants a member page for every view
/// just to answer "what views do I have".
fn get_count(media: &str, view: &Value, cookie: &str) -> Option<u64> {
	get_view_page(media, view, cookie, None)?["count"].as_u64()
}

/// A view, trimmed to what the chat needs: its shape and its size, never
/// the fence's raw ids or the owner field (redundant — it's the asker).
fn with_count(view: &Value, count: Option<u64>) -> Value {
	json!({
		"id": view["id"],
		"name": view["name"],
		"membership": view["membership"],
		"layout": view["layout"],
		"starter": view["starter"],
		"count": count,
	})
}

/// A named lookup's answer: the view plus a page of its actual members —
/// "show me what's in it", answerable for real now that the members door
/// has landed. `members`/`more` mirror the page door's own honesty:
/// absent when the page couldn't resolve, never a guessed list.
fn with_members(view: &Value, page: Option<Value>) -> Value {
	let count = page.as_ref().and_then(|p| p["count"].as_u64());
	let mut out = with_count(view, count);
	if let Some(page) = page {
		out["members"] = page.get("members").cloned().unwrap_or(Value::Null);
		if page.get("more") == Some(&json!(true)) {
			out["more"] = json!(true);
		}
	}
	out
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, Mutex};

	use axum::{
		Router,
		extract::{Path, Query, State},
		http::HeaderMap,
		response::IntoResponse,
		routing::get,
	};

	use super::*;

	/// A fake kurji: two owners, each with their own named views, scoped
	/// by cookie exactly like `slepau/media/src/views.rs`'s real doors.
	#[derive(Default)]
	struct FakeMedia {
		cookies: Mutex<Vec<String>>,
	}

	fn owner_of(cookie: &str) -> &'static str {
		if cookie.contains("anna") {
			"anna"
		} else {
			"bob"
		}
	}

	fn views_for(owner: &str) -> Value {
		match owner {
			"anna" => json!([
				{"id": "aaaaa_bbbbb", "name": "Grandma's photos", "owner": "anna",
				 "membership": {}, "layout": {"shape": "flat", "name": "given"}, "starter": false},
			]),
			_ => json!([
				{"id": "ccccc_ddddd", "name": "Tax stuff", "owner": "bob",
				 "membership": {}, "layout": {"shape": "flat", "name": "given"}, "starter": false},
			]),
		}
	}

	/// Every id a view holds, ascending, owner-scoped — the fake's own
	/// `resolve_view`. Anna's runs to five so the paging test has
	/// something to page through; a two-a-page limit stands in for the
	/// real door's 200.
	fn members_of(id: &str) -> &'static [&'static str] {
		match id {
			"aaaaa_bbbbb" => &["m1", "m2", "m3", "m4", "m5"],
			"ccccc_ddddd" => &["t1"],
			_ => &[],
		}
	}
	const FAKE_PAGE_LIMIT: usize = 2;

	async fn views_list_door(
		State(b): State<Arc<FakeMedia>>,
		headers: HeaderMap,
	) -> axum::Json<Value> {
		let cookie = headers
			.get(axum::http::header::COOKIE)
			.and_then(|v| v.to_str().ok())
			.unwrap_or_default()
			.to_string();
		b.cookies.lock().unwrap().push(cookie.clone());
		axum::Json(views_for(owner_of(&cookie)))
	}

	#[derive(serde::Deserialize, Default)]
	struct AfterQuery {
		after: Option<String>,
	}

	async fn views_get_door(
		State(b): State<Arc<FakeMedia>>,
		Path(id): Path<String>,
		Query(q): Query<AfterQuery>,
		headers: HeaderMap,
	) -> axum::response::Response {
		let cookie = headers
			.get(axum::http::header::COOKIE)
			.and_then(|v| v.to_str().ok())
			.unwrap_or_default()
			.to_string();
		b.cookies.lock().unwrap().push(cookie.clone());
		let mine = views_for(owner_of(&cookie));
		match mine
			.as_array()
			.unwrap()
			.iter()
			.find(|v| v["id"].as_str() == Some(id.as_str()))
		{
			Some(v) => {
				let all = members_of(&id);
				let mut page: Vec<&str> = all
					.iter()
					.copied()
					.filter(|m| q.after.as_deref().is_none_or(|after| *m > after))
					.collect();
				let more = page.len() > FAKE_PAGE_LIMIT;
				page.truncate(FAKE_PAGE_LIMIT);
				let mut out = json!({
					"count": all.len(),
					"id": v["id"],
					"name": v["name"],
					"members": page,
				});
				if more {
					out["more"] = json!(true);
				}
				axum::Json(out).into_response()
			},
			None => (axum::http::StatusCode::NOT_FOUND, "No view like that.").into_response(),
		}
	}

	async fn fake_media(b: Arc<FakeMedia>) -> String {
		let app = Router::new()
			.route("/views", get(views_list_door))
			.route("/views/{id}", get(views_get_door))
			.with_state(b);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
		format!("http://{addr}")
	}

	fn ctx_at(base: &str, cookie: &str) -> ToolContext {
		ToolContext {
			media_url: Some(base.to_string()),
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
	async fn listing_with_no_name_answers_every_view_with_its_count() {
		let b = Arc::new(FakeMedia::default());
		let base = fake_media(b.clone()).await;
		let out = run_tool(json!({}), ctx_at(&base, "anna-token")).await;
		let rows = out.as_array().unwrap();
		assert_eq!(rows.len(), 1);
		assert_eq!(rows[0]["name"], "Grandma's photos");
		assert_eq!(rows[0]["count"], 5);
		assert!(
			rows[0].get("owner").is_none(),
			"owner is redundant, dropped"
		);
		assert!(
			rows[0].get("members").is_none(),
			"a plain listing never pages every view's members — nobody asked \"what's in it\" yet"
		);
	}

	#[tokio::test]
	async fn a_name_looks_up_one_view_exact_or_by_substring() {
		let b = Arc::new(FakeMedia::default());
		let base = fake_media(b.clone()).await;

		let exact = run_tool(
			json!({"name": "grandma's photos"}),
			ctx_at(&base, "anna-token"),
		)
		.await;
		assert_eq!(exact["id"], "aaaaa_bbbbb");
		assert_eq!(exact["count"], 5);

		let partial = run_tool(json!({"name": "grandma"}), ctx_at(&base, "anna-token")).await;
		assert_eq!(partial["id"], "aaaaa_bbbbb");

		let miss = run_tool(json!({"name": "vacation"}), ctx_at(&base, "anna-token")).await;
		assert!(miss["error"].as_str().unwrap().contains("No view called"));
	}

	/// **The members gate**: "show me what's in it" answers with the
	/// view's actual media ids now that `GET /media/views/{id}` carries
	/// them, and a big view pages by `after` the way the door documents —
	/// the tool's own `after` argument rides straight through.
	#[tokio::test]
	async fn a_named_lookup_answers_with_its_actual_members_paged_by_after() {
		let b = Arc::new(FakeMedia::default());
		let base = fake_media(b.clone()).await;

		let first = run_tool(json!({"name": "grandma"}), ctx_at(&base, "anna-token")).await;
		assert_eq!(first["count"], 5);
		assert_eq!(first["members"], json!(["m1", "m2"]));
		assert_eq!(first["more"], json!(true), "{first}");

		let second = run_tool(
			json!({"name": "grandma", "after": "m2"}),
			ctx_at(&base, "anna-token"),
		)
		.await;
		assert_eq!(second["members"], json!(["m3", "m4"]));
		assert_eq!(second["more"], json!(true), "{second}");

		let last = run_tool(
			json!({"name": "grandma", "after": "m4"}),
			ctx_at(&base, "anna-token"),
		)
		.await;
		assert_eq!(last["members"], json!(["m5"]));
		assert!(last.get("more").is_none(), "the end omits it: {last}");
	}

	/// The gate: a second member's own token, asked for the first
	/// member's view by name, sees nothing of it — their own (empty or
	/// unrelated) views, never the first member's, and that includes its
	/// members.
	#[tokio::test]
	async fn a_second_member_sees_nothing_of_the_firsts_views() {
		let b = Arc::new(FakeMedia::default());
		let base = fake_media(b.clone()).await;

		let bob_list = run_tool(json!({}), ctx_at(&base, "bob-token")).await;
		let rows = bob_list.as_array().unwrap();
		assert_eq!(rows.len(), 1);
		assert_eq!(rows[0]["name"], "Tax stuff", "bob's own, not anna's");

		let bob_lookup =
			run_tool(json!({"name": "grandma"}), ctx_at(&base, "bob-token")).await;
		assert!(
			bob_lookup["error"]
				.as_str()
				.unwrap()
				.contains("No view called")
		);

		// bob's own view, looked up by name, answers with only his own
		// member — never anna's m1..m5
		let bob_own = run_tool(json!({"name": "tax"}), ctx_at(&base, "bob-token")).await;
		assert_eq!(bob_own["members"], json!(["t1"]), "{bob_own}");

		let cookies = b.cookies.lock().unwrap();
		assert!(cookies.iter().all(|c| c == "auth=bob-token"));
	}

	#[tokio::test]
	async fn no_media_or_no_session_refuses_without_a_wire_call() {
		let out = run_tool(json!({}), ToolContext {
			auth_cookie: Some("t".into()),
			..Default::default()
		})
		.await;
		assert!(out["error"].as_str().unwrap().contains("media"));

		let out = run_tool(json!({}), ToolContext {
			media_url: Some("http://127.0.0.1:1".into()),
			..Default::default()
		})
		.await;
		assert!(out["error"].as_str().unwrap().contains("session"));
	}
}
