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
	resolve, search, when,
};

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct WhenBody {
	text: String,
}

/// The reading step behind `/when` and `/correct` (`docs/lanli.md`,
/// "Corrections": "the reader sits behind it"). The big model reads a
/// sentence into a when and a where — dates from words is where a small
/// model slips — and the small one stands in when there is no big one;
/// `Err` names why there's no reading (no model configured, or a reply
/// that wasn't the shape), never a made-up date.
async fn read_sentence(text: &str) -> Result<when::Reading, String> {
	let env = crate::pass::PassEnv::from_env();
	let (chat, model) = match (env.upstream.as_deref(), env.chat.as_deref()) {
		(Some(big), _) => (big, env.big_model.as_str()),
		(None, Some(small)) => (small, env.small_model.as_str()),
		(None, None) => return Err("No model here to read it — a year will do.".into()),
	};
	let client = reqwest::Client::builder()
		.connect_timeout(std::time::Duration::from_secs(5))
		.timeout(std::time::Duration::from_secs(30))
		.build()
		.expect("a plain http client builds");
	let today = when::today_line(get_secs());
	let reply =
		crate::pass::ask_chat(&client, chat, &when::request_body(model, &today, text))
			.await
			.map_err(|err| format!("The model didn't answer: {err}"))?;
	crate::pass::answer_text(&reply)
		.ok_or("the reply had no content".to_string())
		.and_then(|c| when::parse_reply(&c))
		.map_err(|why| format!("I couldn't read that: {why}"))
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
	log_actor("lanli_when", ip.0, &user_claims.user);
	let reading = read_sentence(&text).await.map_err(|why| {
		let status = if why.starts_with("No model") {
			StatusCode::SERVICE_UNAVAILABLE
		} else {
			StatusCode::BAD_GATEWAY
		};
		(status, why)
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
pub struct CorrectBody {
	b3s: Vec<B3>,
	/// A whole group at once — the 27-scan gate: name the pile, not each
	/// scan. Wins over `b3s` when both are sent.
	group: Option<String>,
	text: String,
	/// The topic, named outright instead of left for the reader to find
	/// in the sentence — what a caller with a label already in hand sends
	/// (kurji's drop-in into a label view, `docs/kurji.md`'s write-
	/// semantics table: a label is "always invertible"). It wins over
	/// anything the reader pulls out of `text`, and it is what
	/// `POST /resolve {label}` looks the content back up by.
	label: Option<String>,
}

/// `POST /correct` `{b3s | group, text, label?}` — a told that says what
/// it is: a date, a topic, or just the words, read out of `text` by the
/// same reader `/when` uses (`docs/lanli.md`, "Corrections"). The reader
/// is an enhancement, never a requirement — with no model configured, or
/// a reply that isn't the shape, the sentence still lands as a plain
/// told. A caller that already knows the topic says so in `label` and
/// never depends on a model to find it again.
/// Answers the row plus `members`: the b3s and media ids it covers right
/// now, so the caller knows exactly what to PATCH. **lanli never applies
/// a date anywhere** — when `date` comes back non-null, the caller
/// PATCHes `media/media/{id}` (`taken`) for each of `members`, as the
/// person, with the person's own token; lanli only remembers the word.
pub async fn correct(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	ip: ClientIp,
	Json(body): Json<CorrectBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let text = body.text.trim();
	if text.is_empty() {
		return Err((StatusCode::BAD_REQUEST, "Say something first.".into()));
	}
	// Best-effort: a correction never needs the model to land (`docs/
	// lanli.md`'s stance — unknown is a shelf, not a question); it only
	// needs one to come back structured
	let reading = read_sentence(text).await.ok();
	let row = {
		let mut db = db.write().unwrap();
		db.correct(
			&user_claims.user,
			&body.b3s,
			body.group.as_deref(),
			text,
			body.label.as_deref(),
			reading,
			get_secs(),
		)
		.map_err(|why| (StatusCode::BAD_REQUEST, why))?
	};
	log_actor("lanli_correct", ip.0, &user_claims.user);
	write_down(&db).await;
	tx_resource.send("facets".into()).ok();
	let members: Vec<Value> = {
		let db = db.read().unwrap();
		db.told_members(&row)
			.iter()
			.filter_map(|b3| db.get(b3).map(|f| json!({ "b3": b3, "media": f.media })))
			.collect()
	};
	let mut view = row.view();
	view["members"] = json!(members);
	Ok(Json(view))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ToldQuery {
	b3: Option<String>,
}

/// `GET /told?b3=` — everything said about one content you own; `GET
/// /told` with no `b3` — the table itself, your own words, newest first
/// (`docs/lanli.md`, §Memory). The bare listing is author-scoped, like
/// `DELETE /told/{id}`: it is what makes that delete discoverable at all.
pub async fn told_get(
	Query(query): Query<ToldQuery>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> impl IntoResponse {
	let db = db.read().unwrap();
	let rows: Vec<Value> = match &query.b3 {
		Some(b3) => db.told_for(&user_claims.user, b3),
		None => db.told_by(&user_claims.user),
	}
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

// ── arrivals ─────────────────────────────────────────────────────────────

/// `GET /arrivals` — what's arrived, in the person's own words: a drop's
/// batch, an ingest run's, or one owner's day among the unstamped, most
/// recent first (`docs/lanli.md`, seam 7). The home strip's whole budget:
/// one quiet sentence for whichever just settled, then silence — nothing
/// here pushes, counts or badges, and nothing here is ever asked twice a
/// day about the same thing.
pub async fn arrivals(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Json<Value> {
	let rows: Vec<Value> = db
		.read()
		.unwrap()
		.arrivals(&user_claims.user, get_secs())
		.iter()
		.map(crate::arrivals::Arrival::view)
		.collect();
	Json(json!(rows))
}

// ── guesses ──────────────────────────────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct GuessesBody {
	b3s: Vec<B3>,
}

/// `POST /guesses` `{b3s}` — the bulk `when_guess`, scoped like `/about`:
/// the web needs to band a whole page of thumbnails by era, never one
/// `/about` per thumbnail. Answers `{b3: "YYYY"|"YYYYs"}` for whatever of
/// `b3s` the asker owns and still wears the mark; everything else — not
/// yours, never heard of, already dated by a told word — is simply
/// missing from the reply, never an error.
pub async fn guesses(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(body): Json<GuessesBody>,
) -> Json<Value> {
	let out = db.read().unwrap().guesses(&user_claims.user, &body.b3s);
	Json(json!(out))
}

// ── resolve ──────────────────────────────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ResolveBody {
	filters: Vec<resolve::Filter>,
}

/// `POST /resolve` `{filters: [{label|person|event|text: "…"}, …]}` — the
/// door kurji's views ask meaning through (the view contract): every
/// filter must hold (AND), answered from the index and `told` alone,
/// scoped to the asker like `/search`. Never a model call — this sits on
/// the render path. Answers `{ids: [<media id>, …]}`.
pub async fn resolve(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(body): Json<ResolveBody>,
) -> Json<Value> {
	let ids = db.read().unwrap().resolve(&user_claims.user, &body.filters);
	Json(json!({ "ids": ids }))
}

/// `GET /vocabulary` — the corpus's own label/person/event vocabulary,
/// scoped to the asker, each with a real count (`docs/kurji.md`, "Where
/// views are born"): the view builder's inventory, before any filter is
/// even picked. Never a model call.
pub async fn vocabulary(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Json<Value> {
	Json(json!(db.read().unwrap().vocabulary(&user_claims.user)))
}

// ── the device profile ─────────────────────────────────────────────────────

/// `GET /devices` — every machine's placard the asker owns any of: what
/// its judgment says it is, sharpened as its children's judgments land,
/// plus `rhythm` — free mtime evidence no listing shows
/// (`docs/kurji.md`, "The device profile"). A pull surface, never
/// announced.
pub async fn devices(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Json<Value> {
	Json(json!(db.read().unwrap().device_profiles(&user_claims.user)))
}

// ── the person profile ───────────────────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ProfileBody {
	text: String,
}

/// `POST /profile` `{text}` — a person's own word about themselves: how
/// they like things filed, named, dated (`docs/kurji.md`, "The person
/// profile"). Told data, like `/told`: rides the savefile whole, briefs
/// every judgment for a group this person owns, and is the same door
/// tavla reads into its own context.
pub async fn profile_post(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	ip: ClientIp,
	Json(body): Json<ProfileBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let row = db
		.write()
		.unwrap()
		.tell_profile(&user_claims.user, &body.text, get_secs())
		.map_err(|why| (StatusCode::BAD_REQUEST, why))?;
	log_actor("lanli_profile", ip.0, &user_claims.user);
	write_down(&db).await;
	tx_resource.send("facets".into()).ok();
	Ok(Json(row.view()))
}

/// `GET /profile` — everything the asker has said about themselves,
/// oldest first: the exact door tavla reads, so the mouth and the memory
/// stay one entity to the user.
pub async fn profile_get(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Json<Value> {
	let rows: Vec<Value> = db
		.read()
		.unwrap()
		.profile_for(&user_claims.user)
		.iter()
		.map(|n| n.view())
		.collect();
	Json(json!(rows))
}

/// `DELETE /profile/{id}` — the author takes it back; nobody else can.
pub async fn profile_delete(
	Path(id): Path<String>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Value>, (StatusCode, String)> {
	db.write()
		.unwrap()
		.untell_profile(&user_claims.user, &id)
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
	Ok(Json(json!({ "id": id })))
}
