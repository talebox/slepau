//! lanli's HTTP endpoints — few, on purpose: the views live on the socket
//! (`crate::socket`), and lanli serves listings, never bytes.
//!
//! The proposal doors are HTTP because their callers are: the inbox (a
//! fetch from the chrome) and tavla's review tool. The contract they all
//! share (`docs/lanli.md`, "Proposals"): **lanli never executes** —
//! accept flips state and answers the op list, and the *caller* runs
//! those ops against media's `tree/` doors with the accepting user's own
//! token, then (if it undoes) tells the undone door. Every answer and
//! every flip is scoped to what the asker owns.
//!
//! The told doors (`crate::told`) and search (`crate::search`) are HTTP
//! for the same reason: a fetch from the browser, a tool call from tavla.
//! Same scoping, same voice.

use auth::UserClaims;
use axum::{
	Extension, Json,
	extract::{Path, Query},
	response::IntoResponse,
};
use common::{
	client_ip::ClientIp,
	socket::ResourceSender,
	utils::{LockedAtomic, get_secs},
	vreji::{log_actor, log_node},
};
use hyper::StatusCode;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
	db::{B3, DB, DBStats},
	proposals::{
		Answer, Proposal, State, date_secs, is_batch, left_view, ops_for, taken_ops,
	},
	search, told, when,
};

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct WhenBody {
	text: String,
}

/// `POST /when` `{text}` — the librarian reads a when out of one sentence,
/// for the page's Save when its own parser found none. Answers
/// `{date: "YYYY[-MM[-DD]]" | null}`: a suggestion for the person to
/// confirm, never applied here. 503 when no model is configured, 502 when
/// the model didn't answer the shape.
pub async fn when(
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(body): Json<WhenBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let text: String = body.text.trim().chars().take(500).collect();
	if text.is_empty() {
		return Err((StatusCode::BAD_REQUEST, "Say something first.".into()));
	}
	let env = crate::pass::PassEnv::from_env();
	let Some(chat) = env.chat.as_deref() else {
		return Err((
			StatusCode::SERVICE_UNAVAILABLE,
			"No model here to read it — a year is enough.".into(),
		));
	};
	let client = reqwest::Client::builder()
		.connect_timeout(std::time::Duration::from_secs(5))
		.timeout(std::time::Duration::from_secs(30))
		.build()
		.expect("a plain http client builds");
	log_actor("lanli_when", ip.0, &user_claims.user);
	let today = when::today_ymd(get_secs());
	let reply = crate::pass::ask_chat(
		&client,
		chat,
		&when::request_body(&env.tier2_model, &today, &text),
	)
	.await
	.map_err(|err| {
		(
			StatusCode::BAD_GATEWAY,
			format!("The model didn't answer: {err}"),
		)
	})?;
	let answer = crate::pass::answer_text(&reply)
		.ok_or("the reply had no content".to_string())
		.and_then(|c| when::parse_reply(&c))
		.map_err(|why| {
			(
				StatusCode::BAD_GATEWAY,
				format!("I couldn't read that: {why}"),
			)
		})?;
	Ok(Json(json!({ "date": answer })))
}

/// `GET /stats` — the two tables' sizes and the last sweep's account.
/// Logged-in, like media's.
pub async fn stats(Extension(db): Extension<LockedAtomic<DB>>) -> impl IntoResponse {
	Json(DBStats::from(&*db.read().unwrap()))
}

/// `GET /proposals` — the asker's open proposals, grouped by cause: sure
/// rows as a count (plus a sample), the unsure tail whole.
pub async fn proposals(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> impl IntoResponse {
	Json(db.read().unwrap().proposal_groups(&user_claims.user))
}

/// `GET /left` — what the librarian would leave where it is, for the
/// asker: `[ { what: "dir"|"file", path, name, media?, reason, confidence,
/// count? } ]`, newest judgment first. A left dir is one unit, its
/// descendants folded into `count`.
pub async fn left(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> impl IntoResponse {
	Json(left_view(&db.read().unwrap(), &user_claims.user))
}

/// `GET /proposals/{id}` — one row's evidence, one tap away.
pub async fn proposal_why(
	Path(id): Path<String>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Value>, (StatusCode, String)> {
	db.read()
		.unwrap()
		.proposal_why(&user_claims.user, &id)
		.map(Json)
		.ok_or((StatusCode::NOT_FOUND, "Nothing there.".into()))
}

/// Which rows a door means: named ids exactly, else a whole batch — and,
/// for a question group, the person's answer.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ProposalAction {
	batch: Option<String>,
	ids: Vec<String>,
	answer: Option<Answer>,
}

/// `POST /proposals/accept` `{batch}` or `{ids}`, plus `answer: {date,
/// text?}` for a question — flips the rows and answers the ops. A batch
/// accept takes the sure rows only (the tail is answered one by one); the
/// CALLER runs the ops against media with the user's own token — a `mkdir`
/// answering 409 ("already there") is fine to skip, the seqs media answers
/// are a filing's undo, and a `taken` op is `PATCH {media}/media/{media}`
/// with `body` (its undo rides `undo_ops`). A batch REQUIRES a date — a
/// year is enough; the date becomes the members' `taken`, and `text`, if
/// given, is told about all of them in the asker's name (`told`).
pub async fn proposals_accept(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	ip: ClientIp,
	Json(body): Json<ProposalAction>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let user = &user_claims.user;
	// A question needs its answer before anything flips
	let asks_a_date = {
		let db = db.read().unwrap();
		body.batch.as_deref().is_some_and(is_batch)
			|| body
				.ids
				.iter()
				.any(|id| db.proposals().get(id).is_some_and(|p| is_batch(&p.batch)))
	};
	let answer = body.answer.unwrap_or_default();
	let ts = if asks_a_date {
		Some(date_secs(&answer.date).ok_or((
			StatusCode::BAD_REQUEST,
			"Say when — a year is enough.".to_string(),
		))?)
	} else {
		None
	};
	let text = answer.text.trim();
	if text.chars().count() > told::TEXT_MAX {
		return Err((
			StatusCode::BAD_REQUEST,
			format!("Keep it under {} characters.", told::TEXT_MAX),
		));
	}

	let rows = db.write().unwrap().proposal_flip(
		user,
		body.batch.as_deref(),
		&body.ids,
		State::Open,
		State::Accepted,
		true,
	);
	if rows.is_empty() {
		return Err((StatusCode::NOT_FOUND, "Nothing open matches that.".into()));
	}
	let (questions, filings): (Vec<Proposal>, Vec<Proposal>) =
		rows.iter().cloned().partition(|p| is_batch(&p.batch));
	let mut ops = ops_for(&filings);
	let mut undo_ops = Vec::new();
	if let (Some(ts), false) = (ts, questions.is_empty()) {
		let (dated, undo) = taken_ops(&questions, ts);
		ops.extend(dated);
		undo_ops.extend(undo);
	}
	// What they said about the batch, in their words — the one thing here
	// nobody can recompute, so it's on disk before the reply
	let mut told = Value::Null;
	if !questions.is_empty() && !text.is_empty() {
		let b3s: Vec<B3> = questions.iter().map(|p| p.b3.clone()).collect();
		if let Ok(row) = db.write().unwrap().tell(user, &b3s, text, get_secs()) {
			log_actor("lanli_told", ip.0, user);
			told = row.view();
		}
	}
	log_node("lanli_proposals", [0, rows.len() as u64, 0, 0, 0]);
	if !told.is_null() {
		write_down(&db).await;
		tx_resource.send("facets".into()).ok();
	}
	tx_resource.send("proposals".into()).ok();
	Ok(Json(json!({
		"ids": rows.iter().map(|p| p.id.clone()).collect::<Vec<_>>(),
		"count": rows.len(),
		"ops": ops,
		"undo_ops": undo_ops,
		"told": told,
	})))
}

/// `POST /proposals/dismiss` — a state flip, nothing else. The judgment
/// stays cached; the same thing is never re-proposed. A batch dismiss
/// covers every open row of the cause, tail included — the human said no
/// to the whole idea.
pub async fn proposals_dismiss(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	Json(body): Json<ProposalAction>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let rows = db.write().unwrap().proposal_flip(
		&user_claims.user,
		body.batch.as_deref(),
		&body.ids,
		State::Open,
		State::Dismissed,
		false,
	);
	if rows.is_empty() {
		return Err((StatusCode::NOT_FOUND, "Nothing open matches that.".into()));
	}
	log_node("lanli_proposals", [0, 0, rows.len() as u64, 0, 0]);
	tx_resource.send("proposals".into()).ok();
	Ok(Json(json!({ "count": rows.len() })))
}

/// `POST /proposals/undone` — the caller ran media's undo and the files
/// are back; the rows flip so the librarian remembers it was wrong and
/// never re-proposes it.
pub async fn proposals_undone(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	Json(body): Json<ProposalAction>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let rows = db.write().unwrap().proposal_flip(
		&user_claims.user,
		body.batch.as_deref(),
		&body.ids,
		State::Accepted,
		State::Undone,
		false,
	);
	if rows.is_empty() {
		return Err((
			StatusCode::NOT_FOUND,
			"Nothing accepted matches that.".into(),
		));
	}
	log_node("lanli_proposals", [0, 0, 0, rows.len() as u64, 0]);
	tx_resource.send("proposals".into()).ok();
	Ok(Json(json!({ "count": rows.len() })))
}

// ── told ────────────────────────────────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct TellBody {
	b3s: Vec<B3>,
	text: String,
}

/// `POST /told` `{b3s, text}` — says something about content you own.
/// Hashes that aren't yours are dropped quietly; none left is a 400.
pub async fn told_post(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	ip: ClientIp,
	Json(body): Json<TellBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let row = db
		.write()
		.unwrap()
		.tell(&user_claims.user, &body.b3s, &body.text, get_secs())
		.map_err(|why| (StatusCode::BAD_REQUEST, why))?;
	log_actor("lanli_told", ip.0, &user_claims.user);
	// A told fact is the one thing here nobody can recompute: on disk now,
	// not at shutdown
	write_down(&db).await;
	// The leaves carry what was said — open views re-request off this
	tx_resource.send("facets".into()).ok();
	Ok(Json(row.view()))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ToldQuery {
	b3: String,
}

/// `GET /told?b3=` — everything said about one content you own.
pub async fn told_get(
	Query(query): Query<ToldQuery>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> impl IntoResponse {
	let rows: Vec<Value> = db
		.read()
		.unwrap()
		.told_for(&user_claims.user, &query.b3)
		.iter()
		.map(|t| t.view())
		.collect();
	Json(rows)
}

/// `DELETE /told/{id}` — the author takes it back; nobody else can.
pub async fn told_delete(
	Path(id): Path<String>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
) -> Result<Json<Value>, (StatusCode, String)> {
	db.write()
		.unwrap()
		.untell(&user_claims.user, &id)
		.map_err(|(there, why)| {
			(
				if there {
					StatusCode::FORBIDDEN
				} else {
					StatusCode::NOT_FOUND
				},
				why,
			)
		})?;
	write_down(&db).await;
	tx_resource.send("facets".into()).ok();
	Ok(Json(json!({ "id": id })))
}

/// The savefile, written off the runtime — what the told doors call after
/// a write, so a crash never eats what a person said.
async fn write_down(db: &LockedAtomic<DB>) {
	let db = db.clone();
	tokio::task::spawn_blocking(move || {
		common::init::save_db(crate::serve::conf(), &db, false)
	})
	.await
	.ok();
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct AboutQuery {
	b3: String,
}

/// `GET /about?b3=` — one content as the librarian sees it, for its owner:
/// what the look saw and what people told it, newest first. Not yours, or
/// never heard of, is a 404.
pub async fn about(
	Query(query): Query<AboutQuery>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Value>, (StatusCode, String)> {
	db.read()
		.unwrap()
		.about(&user_claims.user, &query.b3)
		.map(Json)
		.ok_or((StatusCode::NOT_FOUND, "Nothing there.".into()))
}

// ── search ────────────────────────────────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct SearchQuery {
	q: String,
	limit: Option<usize>,
}

/// `GET /search?q=&limit=` — your contents in your words, best first:
/// `[ { media, b3, name, caption, score } ]`. Nothing asked is a 400.
pub async fn search(
	Query(query): Query<SearchQuery>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<Json<Vec<Value>>, (StatusCode, String)> {
	if search::tokens(&query.q).is_empty() {
		return Err((StatusCode::BAD_REQUEST, "What are you looking for?".into()));
	}
	let rows = db.read().unwrap().search(
		&user_claims.user,
		&query.q,
		query.limit.unwrap_or(search::LIMIT),
	);
	log_actor("lanli_search", ip.0, &user_claims.user);
	Ok(Json(rows))
}
