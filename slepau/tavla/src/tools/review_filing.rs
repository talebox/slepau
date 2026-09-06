//! `review_filing` — the conversation for the ambiguous tail
//! (docs/lanli.md: "tavla is the review surface for the ambiguous tail —
//! conversation for the residue, the inbox for the bulk").
//!
//! The same one-accept contract the inbox follows, tool-shaped:
//!
//! - **reads** lanli's open proposals with the asking user's own token —
//!   lanli scopes every answer to what that token owns;
//! - **acts only on the user's say-so**, and only with the user's own
//!   rights: accept asks lanli (a state flip that answers the op list),
//!   then runs those ops against media's `tree/` doors with the same
//!   forwarded token. lanli never executes; tavla never holds a right of
//!   its own — which is why this tool is not `execute` and lives in the
//!   default whitelist;
//! - **keeps the undo in hand**: media answers the journal seqs of every
//!   op it ran; they ride the tool's reply so "put it back" is one
//!   `/tree/undo` away (the inbox offers the same tap);
//! - **carries a question's answer**: a batch (`kind: "question"`, docs/
//!   lanli.md "Batches — the librarian asks") is answered with a date the
//!   user gives; lanli turns it into `taken` ops the tool runs as `PATCH
//!   {media}/{id}` with the same cookie, exactly like `tell_librarian`.

use serde_json::{Value, json};

use super::http_client;
use crate::engine::context::ToolContext;

pub fn definition() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "review_filing",
			"description": "Look over what the household's librarian wants to file, and what it wants to ask. It groups what it's sure of and keeps an unsure tail for review — that tail is what conversation is for. Groups of kind 'question' are batches: undated photos that came in together, which the librarian asks one date for — ask the user when they were taken, then accept with the answer. List the open groups, show one row's evidence, and — only when the user says so — accept or dismiss. Accepting files the entries (or dates the batch) with the user's own account, and can be undone.",
			"parameters": {
				"type": "object",
				"properties": {
					"action": {
						"type": "string",
						"enum": ["list", "why", "accept", "dismiss", "reply", "undo", "seen"],
						"description": "list: the open cards. why: one row's evidence (needs id). accept/dismiss: answer a card (group) or single rows (ids) — only on the user's explicit say-so; a question's accept carries answer {date?, text?, yes?}, and answer.to files a card under the user's own place. reply: a word back on a card (text) — the librarian thinks again with it. undo: put a receipt back. seen: put a receipt away once the user has read it."
					},
					"group": {
						"type": "string",
						"description": "A card's group key from list (e.g. 'dates', 'hosts/laptop/old', 'drop/…', 'chain/…', 'part/…', 'flag/…'). Accept takes the card's sure rows; dismiss covers the whole card; undo puts a receipt back; seen puts a receipt away."
					},
					"batch": {
						"type": "string",
						"description": "A group's batch key from list (e.g. 'dates', 'label/home/taxes', 'batch/…'). Accept takes the group's sure rows; dismiss covers the whole group."
					},
					"answer": {
						"type": "object",
						"description": "What the user said, on accept. date — YYYY, YYYY-MM or YYYY-MM-DD, a year is enough — dates a question's files; to is a place of the user's own ('resumes', 'home/finances/taxes') that files the card there instead of where the librarian wanted; text is anything else they said, remembered in their words; yes answers the folder guard.",
						"properties": {
							"date": { "type": "string" },
							"to": { "type": "string" },
							"text": { "type": "string" },
							"yes": { "type": "boolean" }
						}
					},
					"text": {
						"type": "string",
						"description": "For reply: what the user said back about the card, in their words."
					},
					"ids": {
						"type": "array",
						"items": { "type": "string" },
						"description": "Individual row ids — how the unsure tail is answered, one decision at a time."
					},
					"id": {
						"type": "string",
						"description": "One row id, for why."
					}
				},
				"required": ["action"]
			}
		}
	})
}

pub fn run(args: Value, ctx: &ToolContext) -> Value {
	let Some(lanli) = ctx.lanli_url.as_deref() else {
		return json!({"error": "No librarian on this box — nothing to review."});
	};
	let Some(cookie) = ctx.auth_cookie.as_deref() else {
		return json!({"error": "No session to review with."});
	};
	let lanli = lanli.trim_end_matches('/');
	let action = args["action"].as_str().unwrap_or("list");

	match action {
		"list" => {
			let groups = match get_json(&format!("{lanli}/proposals"), cookie) {
				Ok(v) => v,
				Err(e) => return json!({"error": e}),
			};
			if groups.as_array().is_some_and(|a| a.is_empty()) {
				return json!({"groups": [], "note": "Nothing waiting — the librarian has no open suggestions for you."});
			}
			let kinds: Vec<&str> = groups
				.as_array()
				.into_iter()
				.flatten()
				.filter_map(|g| g["kind"].as_str())
				.collect();
			let mut note = String::from(
				"Each card is one group of files that arrived together ('group' is its key; 'what' is what the librarian thinks they are). Kind 'action' proposes a place: 'count' rows are the sure ones (accepted together), 'unsure' rows are reviewed one by one, by id. Nothing moves until the user says so.",
			);
			if kinds.contains(&"question") {
				note.push_str(
					" Kind 'question' asks the user one thing ('question'; 'answer.type' hints what helps: a date, a name, a place, or yes/no; 'when_guess' is the librarian's guess, never a fact). Answer by accepting the group with answer {date?, text?, yes?}: a date dates them, text is remembered in the user's words, and a word with no date still closes the question.",
				);
			}
			if kinds.contains(&"receipt") {
				note.push_str(
					" Kind 'receipt' is what the librarian already did on its own (dated pictures filed by day; each row's 'to' is where it went); 'receipt.undo' says one tap puts it back — the undo action does that. Once the user has read it, seen puts it away; unread, it folds away on its own after a week.",
				);
			}
			json!({ "groups": groups, "note": note })
		},
		"why" => {
			let Some(id) = args["id"].as_str() else {
				return json!({"error": "Say which row — its id."});
			};
			match get_json(&format!("{lanli}/proposals/{id}"), cookie) {
				Ok(v) => v,
				Err(e) => json!({"error": e}),
			}
		},
		"reply" => {
			let mut body = action_body(&args);
			if body.is_null() {
				return json!({"error": "Say which card — a group, or ids."});
			}
			let text = args["text"].as_str().unwrap_or_default().trim();
			if text.is_empty() {
				return json!({"error": "Say what to tell it."});
			}
			body["text"] = json!(text);
			match post_json(&format!("{lanli}/proposals/reply"), cookie, &body) {
				Ok(v) => json!({
					"ok": true,
					"count": v["count"],
					"note": "Told. The librarian is thinking again; list in a moment for what it says now.",
				}),
				Err(e) => json!({"error": e}),
			}
		},
		"accept" => {
			let Some(media) = ctx.media_url.as_deref() else {
				return json!({"error": "No media service on this box — nowhere to file into."});
			};
			let mut body = action_body(&args);
			if body.is_null() {
				return json!({"error": "Say what to accept — a batch, or ids."});
			}
			// A question's answer rides along; lanli says if it's missing
			if args["answer"].is_object() {
				body["answer"] = args["answer"].clone();
			}
			// One: lanli flips the rows and answers the ops. It never
			// executes — that's the next step, with the user's own token.
			let accepted = match post_json(&format!("{lanli}/proposals/accept"), cookie, &body)
			{
				Ok(v) => v,
				Err(e) => return json!({"error": e}),
			};
			// Two: run the ops against media, in order, as the user.
			let media = media.trim_end_matches('/');
			let mut filed = 0u64;
			let mut dated = 0u64;
			let mut skipped: Vec<Value> = Vec::new();
			let mut undo_seqs: Vec<u64> = Vec::new();
			for op in accepted["ops"].as_array().into_iter().flatten() {
				let door = op["door"].as_str().unwrap_or_default();
				if door == "taken" {
					// A batch's answer: the date, on each record, by hand
					let id = op["media"].as_str().unwrap_or_default();
					match patch_json(&format!("{media}/{id}"), cookie, &op["body"]) {
						Ok(_) => dated += 1,
						Err(e) => skipped.push(json!({ "op": op, "said": e })),
					}
					continue;
				}
				let url = format!("{media}/tree/{door}");
				match post_json(&url, cookie, &op["body"]) {
					Ok(done) => {
						if door == "link" {
							filed += 1;
						}
						undo_seqs.extend(
							done["seqs"]
								.as_array()
								.into_iter()
								.flatten()
								.filter_map(Value::as_u64),
						);
					},
					// A folder already existing is the goal, not a failure
					Err(e) if door == "mkdir" && e.contains("already there") => {},
					Err(e) => skipped.push(json!({ "op": op["body"], "said": e })),
				}
			}
			json!({
				"accepted": accepted["count"],
				"filed": filed,
				"dated": dated,
				"told": accepted["told"],
				"skipped": skipped,
				// What POST /media/tree/undo takes to put this batch back —
				// the inbox offers the same tap
				"undo_seqs": undo_seqs,
				// …and what clears a batch's dates again, op by op
				"undo_ops": accepted["undo_ops"],
			})
		},
		"dismiss" => {
			let body = action_body(&args);
			if body.is_null() {
				return json!({"error": "Say what to dismiss — a group, or ids."});
			}
			match post_json(&format!("{lanli}/proposals/dismiss"), cookie, &body) {
				Ok(v) => json!({"dismissed": v["count"]}),
				Err(e) => json!({"error": e}),
			}
		},
		"undo" => {
			// A receipt's undo: the librarian puts back what it filed itself
			let body = action_body(&args);
			if body.is_null() {
				return json!({"error": "Say which receipt — its group."});
			}
			match post_json(&format!("{lanli}/proposals/undo"), cookie, &body) {
				Ok(v) => json!({"undone": v["count"]}),
				Err(e) => json!({"error": e}),
			}
		},
		"seen" => {
			// A receipt read: off the list, undo folded with it
			let body = action_body(&args);
			if body.is_null() {
				return json!({"error": "Say which receipt — its group."});
			}
			match post_json(&format!("{lanli}/proposals/seen"), cookie, &body) {
				Ok(v) => json!({"seen": v["count"]}),
				Err(e) => json!({"error": e}),
			}
		},
		other => json!({"error": format!("'{other}' isn't something this tool does.")}),
	}
}

/// `{group}` (or the older `batch`) or `{ids}` out of the args — `Null`
/// when neither is said.
fn action_body(args: &Value) -> Value {
	if let Some(ids) = args["ids"].as_array().filter(|a| !a.is_empty()) {
		return json!({ "ids": ids });
	}
	if let Some(group) = args["group"]
		.as_str()
		.or_else(|| args["batch"].as_str())
		.filter(|b| !b.is_empty())
	{
		return json!({ "group": group, "batch": group });
	}
	Value::Null
}

pub(super) fn get_json(url: &str, cookie: &str) -> Result<Value, String> {
	let res = http_client()
		.get(url)
		.header(reqwest::header::COOKIE, format!("auth={cookie}"))
		// The chain is local and tavla speaks for the user
		// (`common::client_ip`).
		.header("x-real-ip", "127.0.0.1")
		.send()
		.map_err(|e| e.to_string())?;
	read(res)
}

pub(super) fn post_json(url: &str, cookie: &str, body: &Value) -> Result<Value, String> {
	let res = http_client()
		.post(url)
		.header(reqwest::header::COOKIE, format!("auth={cookie}"))
		.header("x-real-ip", "127.0.0.1")
		.json(body)
		.send()
		.map_err(|e| e.to_string())?;
	read(res)
}

pub(super) fn patch_json(url: &str, cookie: &str, body: &Value) -> Result<Value, String> {
	let res = http_client()
		.patch(url)
		.header(reqwest::header::COOKIE, format!("auth={cookie}"))
		.header("x-real-ip", "127.0.0.1")
		.json(body)
		.send()
		.map_err(|e| e.to_string())?;
	read(res)
}

/// A 2xx parses; anything else answers with the service's own sentence.
fn read(res: reqwest::blocking::Response) -> Result<Value, String> {
	let status = res.status();
	let text = res.text().unwrap_or_default();
	if !status.is_success() {
		return Err(if text.is_empty() {
			format!("{status}")
		} else {
			text
		});
	}
	serde_json::from_str(&text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
	use std::sync::{
		Arc, Mutex,
		atomic::{AtomicUsize, Ordering},
	};

	use axum::{
		Router,
		extract::{Path, State},
		http::{HeaderMap, StatusCode},
		response::IntoResponse,
		routing::{get, post},
	};

	use super::*;

	/// The fake box: a lanli that answers one canned accept, and a media
	/// that records every door knock (and its cookie).
	#[derive(Default)]
	struct Box_ {
		/// (door, body, cookie) per media call, in order.
		media_calls: Mutex<Vec<(String, Value, String)>>,
		lanli_accepts: AtomicUsize,
		/// What the last accept asked lanli, verbatim.
		lanli_accept_body: Mutex<Value>,
		mkdir_conflicts: AtomicUsize,
	}

	async fn lanli_proposals() -> impl IntoResponse {
		axum::Json(json!([{
			"batch": "label/home/taxes",
			"why": "Scans of tax letters.",
			"count": 2,
			"sample": [],
			"unsure": [{"id": "row_1", "from": "hosts/x/a.txt", "to": "tree/home/taxes/a.txt", "why": "Maybe.", "confidence": 0.4}],
		}]))
	}

	async fn lanli_accept(
		State(b): State<Arc<Box_>>,
		axum::Json(body): axum::Json<Value>,
	) -> axum::response::Response {
		b.lanli_accepts.fetch_add(1, Ordering::SeqCst);
		*b.lanli_accept_body.lock().unwrap() = body.clone();
		// A batch: the real door's contract — no date, no accept
		if body["batch"]
			.as_str()
			.is_some_and(|b| b.starts_with("batch/"))
		{
			let date = body["answer"]["date"].as_str().unwrap_or_default();
			if date.is_empty() {
				return (StatusCode::BAD_REQUEST, "Say when — a year is enough.").into_response();
			}
			let told = if body["answer"]["text"]
				.as_str()
				.is_some_and(|t| !t.is_empty())
			{
				json!({"id": "told_1", "b3s": ["aa", "bb"], "text": body["answer"]["text"], "by": "anna", "when": 1})
			} else {
				Value::Null
			};
			return axum::Json(json!({
				"ids": ["q1", "q2"],
				"count": 2,
				"ops": [
					{"door": "taken", "media": "babab", "body": {"taken": {"ts": 930830400}}},
					{"door": "taken", "media": "dabab", "body": {"taken": {"ts": 930830400}}},
				],
				"undo_ops": [
					{"door": "taken", "media": "babab", "body": {"taken": null}},
					{"door": "taken", "media": "dabab", "body": {"taken": null}},
				],
				"told": told,
			}))
			.into_response();
		}
		axum::Json(json!({
			"ids": ["p1", "p2"],
			"count": 2,
			"ops": [
				{"door": "mkdir", "body": {"parent": "", "name": "home"}},
				{"door": "mkdir", "body": {"parent": "home", "name": "taxes"}},
				{"door": "link", "body": {"parent": "home/taxes", "name": "a.txt", "blake3": "aa", "mtime": 1}},
				{"door": "link", "body": {"parent": "home/taxes", "name": "b.txt", "blake3": "bb", "mtime": 2}},
			],
			"undo_ops": [],
			"told": null,
		}))
		.into_response()
	}

	/// media's record door: a batch's answer lands here, one patch a record.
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
		b.media_calls
			.lock()
			.unwrap()
			.push((format!("patch {id}"), body, cookie));
		axum::Json(json!({"id": id, "taken": {"ts": 930830400, "confidence": "told"}}))
	}

	async fn media_door(
		State(b): State<Arc<Box_>>,
		Path(door): Path<String>,
		headers: HeaderMap,
		axum::Json(body): axum::Json<Value>,
	) -> impl IntoResponse {
		let cookie = headers
			.get(axum::http::header::COOKIE)
			.and_then(|v| v.to_str().ok())
			.unwrap_or_default()
			.to_string();
		b.media_calls
			.lock()
			.unwrap()
			.push((door.clone(), body.clone(), cookie));
		// The second mkdir already exists — the tool must shrug, not stop
		if door == "mkdir" && body["name"] == "taxes" {
			b.mkdir_conflicts.fetch_add(1, Ordering::SeqCst);
			return (
				StatusCode::CONFLICT,
				"'taxes' is already there.".to_string(),
			)
				.into_response();
		}
		let seq = 100 + b.media_calls.lock().unwrap().len() as u64;
		axum::Json(json!({"id": "babab", "seqs": [seq]})).into_response()
	}

	async fn fake_box(b: Arc<Box_>) -> String {
		let app = Router::new()
			.route("/proposals", get(lanli_proposals))
			.route("/proposals/accept", post(lanli_accept))
			.route(
				"/proposals/dismiss",
				post(|| async { axum::Json(json!({"count": 1})) }),
			)
			.route("/tree/{door}", post(media_door))
			.route("/{id}", axum::routing::patch(media_patch))
			.with_state(b);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
		format!("http://{addr}")
	}

	fn ctx_at(base: &str) -> ToolContext {
		ToolContext {
			lanli_url: Some(base.to_string()),
			media_url: Some(base.to_string()),
			auth_cookie: Some("v4.public.usertoken".into()),
			user: "anna".into(),
			..Default::default()
		}
	}

	/// The blocking runner, off the async test's runtime.
	async fn run_tool(args: Value, ctx: ToolContext) -> Value {
		tokio::task::spawn_blocking(move || run(args, &ctx))
			.await
			.unwrap()
	}

	#[tokio::test]
	async fn list_reads_the_groups_with_the_users_token() {
		let b = Arc::new(Box_::default());
		let base = fake_box(b).await;
		let out = run_tool(json!({"action": "list"}), ctx_at(&base)).await;
		assert_eq!(out["groups"][0]["batch"], "label/home/taxes");
		assert_eq!(out["groups"][0]["unsure"][0]["id"], "row_1");
	}

	#[tokio::test]
	async fn accept_runs_the_ops_as_the_user_and_hands_back_the_undo() {
		let b = Arc::new(Box_::default());
		let base = fake_box(b.clone()).await;
		let out = run_tool(
			json!({"action": "accept", "batch": "label/home/taxes"}),
			ctx_at(&base),
		)
		.await;

		assert_eq!(b.lanli_accepts.load(Ordering::SeqCst), 1);
		let calls = b.media_calls.lock().unwrap();
		// Every op ran, in order — mkdirs first, then the links — and each
		// carried the user's own cookie, never a tavla credential
		assert_eq!(
			calls.iter().map(|(d, ..)| d.as_str()).collect::<Vec<_>>(),
			["mkdir", "mkdir", "link", "link"]
		);
		assert!(calls.iter().all(|(.., c)| c == "auth=v4.public.usertoken"));
		drop(calls);

		// The 409 on the existing folder was a shrug, not a stop
		assert_eq!(b.mkdir_conflicts.load(Ordering::SeqCst), 1);
		assert_eq!(out["filed"], 2);
		assert_eq!(out["skipped"], json!([]));
		// …and the seqs media answered ride out, for the undo
		assert_eq!(
			out["undo_seqs"].as_array().unwrap().len(),
			3,
			"one per journaled op (the conflicted mkdir wrote nothing): {out}"
		);
	}

	#[tokio::test]
	async fn a_question_is_answered_with_a_date_and_dated_as_the_user() {
		let b = Arc::new(Box_::default());
		let base = fake_box(b.clone()).await;
		// No date: lanli's refusal comes through in its own words, and
		// nothing reaches media
		let out = run_tool(
			json!({"action": "accept", "batch": "batch/babab_dabab"}),
			ctx_at(&base),
		)
		.await;
		assert!(
			out["error"].as_str().unwrap().contains("a year is enough"),
			"{out}"
		);
		assert!(b.media_calls.lock().unwrap().is_empty());

		let out = run_tool(
			json!({
				"action": "accept",
				"batch": "batch/babab_dabab",
				"answer": {"date": "1999-07", "text": "the lake trip"},
			}),
			ctx_at(&base),
		)
		.await;
		// The answer went to lanli as given
		let asked = b.lanli_accept_body.lock().unwrap().clone();
		assert_eq!(asked["batch"], "batch/babab_dabab");
		assert_eq!(asked["answer"]["date"], "1999-07");
		assert_eq!(asked["answer"]["text"], "the lake trip");
		// …and every taken op ran as a patch on the record, as the user
		let calls = b.media_calls.lock().unwrap();
		assert_eq!(
			calls.iter().map(|(d, ..)| d.as_str()).collect::<Vec<_>>(),
			["patch babab", "patch dabab"]
		);
		assert!(
			calls
				.iter()
				.all(|(_, body, _)| body == &json!({"taken": {"ts": 930830400}}))
		);
		assert!(calls.iter().all(|(.., c)| c == "auth=v4.public.usertoken"));
		drop(calls);
		assert_eq!(out["accepted"], 2);
		assert_eq!(out["dated"], 2);
		assert_eq!(out["filed"], 0);
		assert_eq!(out["told"]["text"], "the lake trip");
		assert_eq!(out["skipped"], json!([]));
		assert_eq!(out["undo_ops"].as_array().unwrap().len(), 2, "{out}");
	}

	#[tokio::test]
	async fn dismiss_is_a_flip_and_the_refusals_are_polite() {
		let b = Arc::new(Box_::default());
		let base = fake_box(b.clone()).await;
		let out = run_tool(
			json!({"action": "dismiss", "ids": ["row_1"]}),
			ctx_at(&base),
		)
		.await;
		assert_eq!(out["dismissed"], 1);
		assert!(
			b.media_calls.lock().unwrap().is_empty(),
			"a dismissal never touches media"
		);

		// No say-so about what: a named refusal, no wire touched
		let out = run_tool(json!({"action": "accept"}), ctx_at(&base)).await;
		assert!(out["error"].as_str().unwrap().contains("batch"));

		// No librarian / no session: the tool refuses, plainly
		let out = run_tool(json!({"action": "list"}), ToolContext {
			media_url: Some(base.clone()),
			auth_cookie: Some("t".into()),
			..Default::default()
		})
		.await;
		assert!(out["error"].as_str().unwrap().contains("librarian"));
		let out = run_tool(json!({"action": "list"}), ToolContext {
			lanli_url: Some(base.clone()),
			..Default::default()
		})
		.await;
		assert!(out["error"].as_str().unwrap().contains("session"));
	}
}
