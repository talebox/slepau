//! `tell_librarian` — what the user says about their photos, remembered
//! (docs/lanli.md: "Told facts", the one dataset nobody can re-derive
//! from bytes).
//!
//! Two doors, both with the asking user's own token, both scoped to what
//! that token owns:
//!
//! - **text** → lanli's `POST /told` `{b3s, text}`; the row comes back
//!   and rides the search ranking from then on;
//! - **date** → kurji's `PATCH /{id}` `{"taken": {"ts"}}`, one record at
//!   a time — the hand-set rung of the date ladder, above the camera
//!   and the filename.
//!
//! Only on the user's explicit say-so: the model is told as much in the
//! schema, and the tool never guesses which photos are meant — the
//! ids/b3s come from a `find_photos` result in hand.

use chrono::NaiveDate;
use serde_json::{Value, json};

use super::lanli_client::{patch_json, post_json};
use crate::engine::context::ToolContext;

pub fn definition() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "tell_librarian",
			"description": "Tell the household's librarian something about the user's photos — who's in them, where it was, what was going on — or set the date they were taken. Only on the user's explicit say-so, and only about photos from a find_photos result: pass their b3 hashes for text, their ids for a date. What's told is remembered in the user's words and found by future searches.",
			"parameters": {
				"type": "object",
				"properties": {
					"b3s": {
						"type": "array",
						"items": { "type": "string" },
						"description": "The full b3 hashes (from find_photos) the text is about. Needed for text."
					},
					"ids": {
						"type": "array",
						"items": { "type": "string" },
						"description": "The media ids (from find_photos) to date. Needed for date."
					},
					"text": {
						"type": "string",
						"description": "What the user said about these photos, in their words. Required unless date is given."
					},
					"date": {
						"type": "string",
						"description": "When these were taken, as YYYY-MM-DD, YYYY-MM or YYYY. Sets the date by hand, above what the camera or filename said."
					}
				},
				"required": ["b3s"]
			}
		}
	})
}

pub fn run(args: Value, ctx: &ToolContext) -> Value {
	let Some(lanli) = ctx.lanli_url.as_deref() else {
		return json!({"error": "No librarian on this box — nobody to tell."});
	};
	let Some(cookie) = ctx.auth_cookie.as_deref() else {
		return json!({"error": "No session to tell with."});
	};
	let ask = match Ask::parse(&args) {
		Ok(a) => a,
		Err(e) => return json!({"error": e}),
	};
	let lanli = lanli.trim_end_matches('/');
	let mut errors: Vec<String> = ask.errors;

	let told = match &ask.text {
		Some(text) => {
			match post_json(
				&format!("{lanli}/told"),
				cookie,
				&json!({"b3s": ask.b3s, "text": text}),
			) {
				Ok(row) => row,
				Err(e) => {
					errors.push(format!("Couldn't tell the librarian: {e}"));
					Value::Null
				},
			}
		},
		None => Value::Null,
	};

	let mut dated: Vec<String> = Vec::new();
	if let Some(ts) = ask.ts {
		match ctx.kurji_url.as_deref() {
			None => errors.push("No kurji on this box — nothing to date.".into()),
			Some(media) => {
				let media = media.trim_end_matches('/');
				for id in &ask.ids {
					match patch_json(
						&format!("{media}/{id}"),
						cookie,
						&json!({"taken": {"ts": ts}}),
					) {
						Ok(_) => dated.push(id.clone()),
						Err(e) => errors.push(format!("Couldn't date {id}: {e}")),
					}
				}
			},
		}
	}

	json!({ "told": told, "dated": dated, "errors": errors })
}

/// The request, checked: what to say, about which hashes; what date, on
/// which ids. Hashes that aren't hashes are dropped and named in `errors`.
#[derive(Debug, PartialEq)]
struct Ask {
	b3s: Vec<String>,
	ids: Vec<String>,
	text: Option<String>,
	/// The date as seconds since epoch, noon UTC.
	ts: Option<i64>,
	errors: Vec<String>,
}

impl Ask {
	fn parse(args: &Value) -> Result<Self, String> {
		let mut errors = Vec::new();
		let strings = |key: &str| -> Vec<String> {
			args[key]
				.as_array()
				.into_iter()
				.flatten()
				.filter_map(Value::as_str)
				.map(str::trim)
				.filter(|s| !s.is_empty())
				.map(str::to_owned)
				.collect()
		};
		let (b3s, bad): (Vec<String>, Vec<String>) =
			strings("b3s").into_iter().partition(|s| is_b3(s));
		for b in bad {
			errors.push(format!(
				"'{b}' isn't a full b3 hash — use the ones find_photos gave."
			));
		}
		let ids = strings("ids");
		let text = args["text"]
			.as_str()
			.map(str::trim)
			.filter(|t| !t.is_empty())
			.map(str::to_owned);
		let ts = match args["date"]
			.as_str()
			.map(str::trim)
			.filter(|d| !d.is_empty())
		{
			None => None,
			Some(d) => Some(date_to_ts(d).ok_or_else(|| {
				format!("'{d}' isn't a date I know — YYYY-MM-DD, YYYY-MM or YYYY.")
			})?),
		};

		if text.is_none() && ts.is_none() {
			return Err("Say what to tell — some text, or a date.".into());
		}
		if text.is_some() && b3s.is_empty() {
			return Err("Say which photos — their b3 hashes from find_photos.".into());
		}
		if ts.is_some() && ids.is_empty() {
			return Err("Say which photos to date — their ids from find_photos.".into());
		}
		Ok(Self {
			b3s,
			ids,
			text,
			ts,
			errors,
		})
	}
}

/// A blake3, spelled out: 64 hex digits.
fn is_b3(s: &str) -> bool { s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) }

/// `YYYY-MM-DD`, `YYYY-MM` or `YYYY` → seconds since epoch at noon UTC;
/// a month or a year lands on its first day.
fn date_to_ts(date: &str) -> Option<i64> {
	let mut parts = date.split('-');
	let y: i32 = parts.next()?.parse().ok()?;
	let m: u32 = parts.next().map_or(Some(1), |p| p.parse().ok())?;
	let d: u32 = parts.next().map_or(Some(1), |p| p.parse().ok())?;
	if parts.next().is_some() {
		return None;
	}
	Some(
		NaiveDate::from_ymd_opt(y, m, d)?
			.and_hms_opt(12, 0, 0)?
			.and_utc()
			.timestamp(),
	)
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, Mutex};

	use axum::{
		Router,
		extract::{Path, State},
		http::HeaderMap,
		response::IntoResponse,
		routing::{patch, post},
	};
	use common::utils::MutexRecover;

	use super::*;

	const B3: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

	#[test]
	fn a_date_lands_at_noon_utc_on_the_first() {
		assert_eq!(date_to_ts("1970-01-01"), Some(12 * 3600));
		assert_eq!(date_to_ts("1970"), Some(12 * 3600));
		assert_eq!(date_to_ts("1970-01"), Some(12 * 3600));
		assert_eq!(date_to_ts("1970-02"), Some(31 * 86400 + 12 * 3600));
		assert_eq!(date_to_ts("2004-02-29"), Some(1078056000));
		assert_eq!(date_to_ts("2003-02-29"), None);
		assert_eq!(date_to_ts("2003-13"), None);
		assert_eq!(date_to_ts("2003-01-01-01"), None);
		assert_eq!(date_to_ts("yesterday"), None);
	}

	#[test]
	fn the_ask_is_checked_before_any_wire() {
		// Nothing to say
		assert!(
			Ask::parse(&json!({"b3s": [B3]}))
				.unwrap_err()
				.contains("text")
		);
		// Text without hashes; a date without ids
		assert!(
			Ask::parse(&json!({"text": "dad"}))
				.unwrap_err()
				.contains("b3")
		);
		assert!(
			Ask::parse(&json!({"b3s": [B3], "date": "2020"}))
				.unwrap_err()
				.contains("ids")
		);
		// A date that isn't one
		assert!(
			Ask::parse(&json!({"ids": ["babab"], "date": "soon"}))
				.unwrap_err()
				.contains("YYYY")
		);
		// The full ask, a bad hash dropped and named
		let ask = Ask::parse(&json!({
			"b3s": [B3, "nope"],
			"ids": ["babab_dabab"],
			"text": "  Dad at the lake.  ",
			"date": "2019-07",
		}))
		.unwrap();
		assert_eq!(ask.b3s, vec![B3.to_string()]);
		assert_eq!(ask.ids, vec!["babab_dabab".to_string()]);
		assert_eq!(ask.text.as_deref(), Some("Dad at the lake."));
		assert_eq!(ask.ts, date_to_ts("2019-07-01"));
		assert_eq!(ask.errors.len(), 1);
		assert!(ask.errors[0].contains("nope"));
	}

	/// The fake box: a lanli that echoes what it was told, a kurji that
	/// records every patch (and its cookie).
	#[derive(Default)]
	struct Box_ {
		/// (id, body, cookie) per kurji patch, in order.
		patches: Mutex<Vec<(String, Value, String)>>,
	}

	async fn lanli_told(axum::Json(body): axum::Json<Value>) -> impl IntoResponse {
		axum::Json(json!({
			"id": "told_1",
			"b3s": body["b3s"],
			"text": body["text"],
			"by": "anna",
			"when": 1,
		}))
	}

	async fn media_patch(
		State(b): State<Arc<Box_>>,
		Path(id): Path<String>,
		headers: HeaderMap,
		axum::Json(body): axum::Json<Value>,
	) -> impl IntoResponse {
		let cookie = headers
			.get(axum::http::header::COOKIE)
			.and_then(|v| v.to_str().ok())
			.unwrap_or_default()
			.to_string();
		b.patches.mlock().push((id.clone(), body, cookie));
		axum::Json(json!({"id": id}))
	}

	async fn fake_box(b: Arc<Box_>) -> String {
		let app = Router::new()
			.route("/told", post(lanli_told))
			.route("/{id}", patch(media_patch))
			.with_state(b);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
		format!("http://{addr}")
	}

	fn ctx_at(base: &str) -> ToolContext {
		ToolContext {
			lanli_url: Some(base.to_string()),
			kurji_url: Some(base.to_string()),
			auth_cookie: Some("v4.public.usertoken".into()),
			user: "anna".into(),
			..Default::default()
		}
	}

	async fn run_tool(args: Value, ctx: ToolContext) -> Value {
		tokio::task::spawn_blocking(move || run(args, &ctx))
			.await
			.unwrap()
	}

	#[tokio::test]
	async fn text_is_told_and_dates_are_patched_as_the_user() {
		let b = Arc::new(Box_::default());
		let base = fake_box(b.clone()).await;
		let out = run_tool(
			json!({
				"b3s": [B3],
				"ids": ["babab_dabab", "dabab_babab"],
				"text": "Dad at the lake.",
				"date": "2019-07-04",
			}),
			ctx_at(&base),
		)
		.await;

		assert_eq!(out["told"]["id"], "told_1");
		assert_eq!(out["told"]["text"], "Dad at the lake.");
		assert_eq!(out["dated"], json!(["babab_dabab", "dabab_babab"]));
		assert_eq!(out["errors"], json!([]));

		let patches = b.patches.mlock();
		assert_eq!(patches.len(), 2);
		let ts = date_to_ts("2019-07-04").unwrap();
		assert!(
			patches
				.iter()
				.all(|(_, body, _)| body == &json!({"taken": {"ts": ts}}))
		);
		// The user's own cookie, never a tavla credential
		assert!(
			patches
				.iter()
				.all(|(.., c)| c == "auth=v4.public.usertoken")
		);
	}

	#[tokio::test]
	async fn text_alone_never_touches_media_and_refusals_are_plain() {
		let b = Arc::new(Box_::default());
		let base = fake_box(b.clone()).await;
		let out = run_tool(
			json!({"b3s": [B3], "text": "Grandma's lake trip."}),
			ctx_at(&base),
		)
		.await;
		assert_eq!(out["told"]["text"], "Grandma's lake trip.");
		assert_eq!(out["dated"], json!([]));
		assert!(b.patches.mlock().is_empty());

		// No say-so about what: a named refusal, no wire touched
		let out = run_tool(json!({"b3s": [B3]}), ctx_at(&base)).await;
		assert!(out["error"].as_str().unwrap().contains("text"));

		// No librarian / no session
		let out = run_tool(json!({"b3s": [B3], "text": "x"}), ToolContext {
			kurji_url: Some(base.clone()),
			auth_cookie: Some("t".into()),
			..Default::default()
		})
		.await;
		assert!(out["error"].as_str().unwrap().contains("librarian"));
		let out = run_tool(json!({"b3s": [B3], "text": "x"}), ToolContext {
			lanli_url: Some(base.clone()),
			..Default::default()
		})
		.await;
		assert!(out["error"].as_str().unwrap().contains("session"));
	}
}
