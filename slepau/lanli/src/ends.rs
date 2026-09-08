//! lanli's HTTP endpoints — few, on purpose: the views live on the socket
//! (`crate::socket`), and lanli serves listings, never bytes.
//!
//! The told doors (`crate::told`) and search (`crate::search`) are HTTP
//! because their callers are: a fetch from the browser, a tool call from
//! tavla. Every answer is scoped to what the asker owns. The librarian
//! never asks and never writes — there is no inbox door here
//! (`docs/lanli.md`, seam 4): a card apparatus would be permission
//! machinery for a pen the librarian no longer holds.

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
	vreji::log_actor,
};
use hyper::StatusCode;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
	db::{B3, DB, DBStats},
	search, when,
};

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct WhenBody {
	text: String,
}

/// `POST /when` `{text}` — the librarian reads a when and a where out of
/// one sentence, for the page's Save when its own parser found neither.
/// Answers `{date: "YYYY[-MM[-DD]]" | null, place: "a/folder" | null,
/// note}`: suggestions for the person to confirm, never applied here. 503
/// when no model is configured, 502 when the model didn't answer the
/// shape.
pub async fn when(
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(body): Json<WhenBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let text: String = body.text.trim().chars().take(500).collect();
	if text.is_empty() {
		return Err((StatusCode::BAD_REQUEST, "Say something first.".into()));
	}
	// The big model reads this one — dates from words is where a small
	// model slips — and the small one stands in when there is no big one
	let env = crate::pass::PassEnv::from_env();
	let (chat, model) = match (env.upstream.as_deref(), env.chat.as_deref()) {
		(Some(big), _) => (big, env.big_model.as_str()),
		(None, Some(small)) => (small, env.small_model.as_str()),
		(None, None) => {
			return Err((
				StatusCode::SERVICE_UNAVAILABLE,
				"No model here to read it — a year will do.".into(),
			));
		},
	};
	let client = reqwest::Client::builder()
		.connect_timeout(std::time::Duration::from_secs(5))
		.timeout(std::time::Duration::from_secs(30))
		.build()
		.expect("a plain http client builds");
	log_actor("lanli_when", ip.0, &user_claims.user);
	let today = when::today_line(get_secs());
	let reply =
		crate::pass::ask_chat(&client, chat, &when::request_body(model, &today, &text))
			.await
			.map_err(|err| {
				(
					StatusCode::BAD_GATEWAY,
					format!("The model didn't answer: {err}"),
				)
			})?;
	let reading = crate::pass::answer_text(&reply)
		.ok_or("the reply had no content".to_string())
		.and_then(|c| when::parse_reply(&c))
		.map_err(|why| {
			(
				StatusCode::BAD_GATEWAY,
				format!("I couldn't read that: {why}"),
			)
		})?;
	let note = if reading.note.is_empty() {
		text.clone()
	} else {
		reading.note
	};
	Ok(Json(
		json!({ "date": reading.date, "place": reading.place, "note": note }),
	))
}

/// `GET /stats` — the two tables' sizes and the last sweep's account.
/// Logged-in, like media's.
pub async fn stats(Extension(db): Extension<LockedAtomic<DB>>) -> impl IntoResponse {
	Json(DBStats::from(&*db.read().unwrap()))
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
