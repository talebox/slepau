//! lanli's HTTP endpoints — few, on purpose: the views live on the socket
//! (`crate::socket`), and lanli serves listings, never bytes.
//!
//! The told doors (`crate::told`) and search (`crate::search`) are HTTP
//! because their callers are: a fetch from the browser, a tool call from
//! tavla. Every answer is scoped to what the asker owns. The librarian
//! never asks and never writes — there is no inbox door here
//! (`docs/lanli.md`, seam 4): a card apparatus would be permission
//! machinery for a pen the librarian no longer holds.

use std::collections::HashSet;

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
	near, resolve, search, told, when,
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
/// Logged-in, like kurji's.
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
	/// A name on the record, named outright — the same deal as `label`,
	/// for a drop-in into a person view. `POST /resolve {person}` looks
	/// the content back up by it, so the drop becomes meaning every other
	/// room in the house agrees with, not just this view's fence.
	person: Option<String>,
	/// The occasion, named outright — likewise for a drop-in into an
	/// event view.
	event: Option<String>,
	/// Where it sits: `keep`, `tuck` or `system`. A shelf is a judgment,
	/// and a judgment is tellable — so a drop-in into a shelf view says so
	/// here, and `POST /resolve {shelf}` finds it again. Anything but
	/// those three words is nothing said.
	shelf: Option<String>,
}

/// How long `/correct` waits on the reader. Well inside the route's own
/// 30 s: the word is already on the record by then, and what a person
/// waits for here is the *answer* — the members to PATCH. A model still
/// thinking past this simply didn't sharpen this one.
const CORRECT_READ_SECS: u64 = 10;

/// `POST /correct`'s own order, apart from axum so it can be driven with
/// no model anywhere: **the word lands first**, then — only for a
/// person's own sentence — the reader may sharpen it. Both halves matter:
///
/// - The reader used to run *before* the write, under this route's 30 s
///   timeout, so a slow model took the correction down with it. It is
///   "an enhancement, never a requirement" (`docs/lanli.md`) — so it
///   cannot be in front of the thing it enhances.
/// - A drop-in's sentence is machine-composed ("This wears the wedding
///   label.", `views::invert_filter`). There is no date in it to find,
///   and a reader asked anyway can invent one the caller then PATCHes
///   into `taken`. Anything [`Said`] names outright is that sentence.
async fn land_then_read<F, Fut>(
	db: &LockedAtomic<DB>,
	user: &str,
	body: &CorrectBody,
	read: F,
) -> Result<told::Told, String>
where
	F: FnOnce(String) -> Fut,
	Fut: std::future::Future<Output = Result<when::Reading, String>>,
{
	let text = body.text.trim().to_string();
	let said = told::Said {
		label: body.label.as_deref(),
		person: body.person.as_deref(),
		event: body.event.as_deref(),
		shelf: body.shelf.as_deref(),
	};
	let row = db.write().unwrap().correct(
		user,
		&body.b3s,
		body.group.as_deref(),
		&text,
		said,
		get_secs(),
	)?;
	if said.named() {
		return Ok(row);
	}
	let Ok(reading) = read(text).await else {
		return Ok(row);
	};
	Ok(
		db.write()
			.unwrap()
			.read_into(user, &row.id, reading)
			.unwrap_or(row),
	)
}

/// `POST /correct` `{b3s | group, text, label?, person?, event?}` — a
/// told that says what it is: a date, a topic, a name, an occasion, or
/// just the words, read out of `text` by the same reader `/when` uses
/// (`docs/lanli.md`, "Corrections"). The reader is an enhancement, never
/// a requirement — the word is written before it is ever asked, and with
/// no model configured the sentence still stands as a plain told. A
/// caller that already knows the meaning says so in `label`/`person`/
/// `event` and never depends on a model to find it again.
/// Answers the row plus `members`: the b3s and media ids **of the
/// asker's own** it covers right now, so the caller knows exactly what to
/// PATCH. **lanli never applies a date anywhere** — when `date` comes
/// back non-null, the caller PATCHes `kurji/kurji/{id}` (`taken`) for
/// each of `members`, as the person, with the person's own token; lanli
/// only remembers the word.
pub async fn correct(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	ip: ClientIp,
	Json(body): Json<CorrectBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	if body.text.trim().is_empty() {
		return Err((StatusCode::BAD_REQUEST, "Say something first.".into()));
	}
	let row = land_then_read(&db, &user_claims.user, &body, |text| async move {
		let bound = std::time::Duration::from_secs(CORRECT_READ_SECS);
		match tokio::time::timeout(bound, read_sentence(&text)).await {
			Ok(reading) => reading,
			Err(_) => Err("The model took too long — the word landed anyway.".into()),
		}
	})
	.await
	.map_err(|why| (StatusCode::BAD_REQUEST, why))?;
	log_actor("lanli_correct", ip.0, &user_claims.user);
	write_down(&db).await;
	tx_resource.send("facets".into()).ok();
	let members: Vec<Value> = {
		let db = db.read().unwrap();
		db.told_members(&user_claims.user, &row)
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
	let db = db.read().unwrap();
	let vecs = db.vectors(&crate::serve::conf().db_path);
	let ids = db.resolve(&user_claims.user, &body.filters, &vecs);
	Json(json!({ "ids": ids }))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct MembersBody {
	filters: Vec<resolve::Filter>,
}

/// `POST /members` `{filters: [{label|person|event|text|shelf, min?}, …]}`
/// — `/resolve`'s un-ANDed, scored sibling, and the engine behind kurji's
/// counts door (`docs/kurji.md`, item 6): every chip on a rail of sixty
/// needs its own members, and one request per chip is a rate limit
/// waiting to happen. Answers `{sets: [[[<media id>, <score>], …], …]}` —
/// **one set per requested filter, in request order, never merged**,
/// strongest first. Scoped to the asker like `/resolve`, and never a
/// model call.
pub async fn members(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(body): Json<MembersBody>,
) -> Json<Value> {
	let db = db.read().unwrap();
	let vecs = db.vectors(&crate::serve::conf().db_path);
	let sets = db.members(&user_claims.user, &body.filters, &vecs);
	Json(json!({ "sets": sets }))
}

/// `POST /closest` `{filters: […]}` — **the order, never the gate**
/// (`docs/kurji.md`, item 11): one score per record, the weighted mean
/// across every clause of the question, strongest first. What kurji's
/// `Order::Closest` sorts a view's own membership by.
///
/// Deliberately not `/members` with a sum bolted on. Membership is min of
/// max and rank is the weighted mean — same inputs, two reducers, and
/// only the second one may move the grid; a door that answered both from
/// one number is exactly how the play room's "order by strength" came out
/// indistinguishable from newest-first. Every clause is loosened to the
/// widest detent here, because the gate has already removed everything
/// below and the tail is what an order is for.
///
/// Answers `{closest: [[<media id>, <score>], …]}`. A record it says
/// nothing about is unranked, not last — the caller keeps its own
/// tie-break for those.
pub async fn closest(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(body): Json<MembersBody>,
) -> Json<Value> {
	let db = db.read().unwrap();
	let vecs = db.vectors(&crate::serve::conf().db_path);
	let out = db.closest(&user_claims.user, &body.filters, &vecs);
	Json(json!({ "closest": out }))
}

// ── the anchors ────────────────────────────────────────────────────────────

/// `GET /anchors` — the fixed basis, as ten `{key, phrase}` rows.
///
/// The whole point of item 10's colour rule is that this list is the same
/// on every box and never moves: a phrase embeds to the same 256 floats
/// everywhere, forever, so a legend printed once stays true. Nothing here
/// is per-corpus and nothing here is learned.
pub async fn anchors() -> Json<Value> {
	Json(json!(
		near::ANCHORS
			.iter()
			.map(|(key, phrase)| json!({ "key": key, "phrase": phrase }))
			.collect::<Vec<Value>>()
	))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ColoursBody {
	/// Media ids. Empty means every record the asker owns that has a
	/// vector — the grid case, in one request rather than one per cell.
	ids: Vec<String>,
	/// Folder paths, coloured off the mean of their members' vectors.
	places: Vec<String>,
	/// Bare words — a label, a person, an event, whatever a slab is
	/// wearing. One embed each, no corpus involved.
	words: Vec<String>,
}

/// How many words one ask may colour. A rail is sixty slabs; a caller
/// sending thousands is asking this box to run the model thousands of
/// times for one hover, which is the cost the whole one-walk shape
/// exists to remove.
const MAX_COLOUR_WORDS: usize = 128;

/// `POST /colours` `{ids?: […], places?: […], words?: […]}` — where
/// records, folders and bare words sit against the fixed basis:
/// `[<id|path|word>, <anchor key>, <purity>]` each, under `records`,
/// `places` and `words`.
///
/// **Hue is the anchor, chroma is the purity, and a mixed folder comes
/// out grey rather than lying** (item 10): blending two anchor hues lands
/// on a third anchor's hue, so a renderer needs the purity number and
/// never a blend. Grey is real information about a junk drawer.
///
/// A record with no vector yet is simply absent from the answer — "not
/// swept", never "no colour". Scoped to the asker like every other door.
///
/// **A word is embedded, never looked up** ([`near::anchor_of_word`]):
/// the basis is ten phrases in the source, so a word needs no corpus and
/// no sweep to be placed, and a word nothing in this model can say comes
/// back absent rather than tinted. That is what lets a People or Places
/// slab wear the same hue its records wear instead of a distinguisher
/// colour that claims a meaning nobody computed — and it is **one
/// request for a rail**, never one per slab, which is the same rule the
/// `ids` half already follows.
pub async fn colours(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(body): Json<ColoursBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	if body.words.len() > MAX_COLOUR_WORDS {
		return Err((
			StatusCode::BAD_REQUEST,
			format!("That's more than {MAX_COLOUR_WORDS} words to colour at once."),
		));
	}
	let db = db.read().unwrap();
	let vecs = db.vectors(&crate::serve::conf().db_path);
	let user = &user_claims.user;
	let row = |id: &str, p: near::Placement| json!([id, p.anchor, p.purity]);
	// One walk whichever way it was asked: a grid of two hundred cells
	// must not cost two hundred scans of the corpus
	let asked: HashSet<&str> = body.ids.iter().map(String::as_str).collect();
	let mut records = Vec::new();
	for (b3, f) in db.facts_iter() {
		if !f.owners.contains(user) {
			continue;
		}
		if !asked.is_empty()
			&& !(asked.contains(f.media.as_str()) || asked.contains(b3.as_str()))
		{
			continue;
		}
		if let Some(p) = vecs.get(b3).and_then(|v| near::anchor_of(&v)) {
			records.push(row(&f.media, p));
		}
	}
	let places: Vec<Value> = body
		.places
		.iter()
		.filter_map(|path| {
			let g = db.groups().get(path.as_str())?;
			if !g.owners.contains(user) {
				return None;
			}
			let p = near::anchor_of(&vecs.mean(g.members.iter())?)?;
			Some(row(path, p))
		})
		.collect();
	// One embed per *distinct* word: a rail can name the same word in two
	// bars, and the model has better things to do than say it twice.
	let mut seen: HashSet<&str> = HashSet::new();
	let words: Vec<Value> = body
		.words
		.iter()
		.map(String::as_str)
		.filter(|w| !w.trim().is_empty() && seen.insert(*w))
		.filter_map(|w| Some(row(w, near::anchor_of_word(w)?)))
		.collect();
	Ok(Json(
		json!({ "records": records, "places": places, "words": words }),
	))
}

/// `GET /vocabulary` — the corpus's own label/person/event vocabulary,
/// scoped to the asker, each with a real count (`docs/kurji.md`, "Where
/// views are born"): the view builder's inventory, before any filter is
/// even picked. Counted at the default floor, which is what tapping the
/// chip returns. Never a model call.
pub async fn vocabulary(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Json<Value> {
	Json(json!(db.read().unwrap().vocabulary(&user_claims.user)))
}

/// `GET /marks` — the librarian's own scores in bulk, word-major, plus
/// the colours block: the snapshot the room evaluates view-filters from
/// locally (`docs/room.md` §2). `{words: [{word, kind, marks: [[media
/// id, score, told]]}], colours: [[media id, anchor, purity]]}` —
/// scoped to the asker, floored at the widest detent, scores at two
/// decimals. One read of the index and `told`, one pass over the
/// sidecar; never a model call, never the network. ~0.7–1.5 MB raw at
/// 10 k records and nginx compresses it 5–10×, so no pagination — the
/// `after` seam is named in [`crate::db::DB::marks`] if a corpus ever
/// outgrows one answer.
pub async fn marks(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Json<resolve::Marks> {
	let db = db.read().unwrap();
	let vecs = db.vectors(&crate::serve::conf().db_path);
	Json(db.marks(&user_claims.user, &vecs))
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

#[cfg(test)]
mod tests {
	use std::{
		collections::BTreeMap,
		sync::{
			Arc, RwLock,
			atomic::{AtomicBool, Ordering},
		},
	};

	use super::*;
	use crate::db::Facts;

	fn db() -> LockedAtomic<DB> {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		new.insert("aa".repeat(32), Facts {
			kind: "image".into(),
			name: "a.jpg".into(),
			media: "id_a".into(),
			owners: ["anna".to_string()].into(),
			..Default::default()
		});
		db.replace_facts(new);
		Arc::new(RwLock::new(db))
	}

	/// **One request for a rail, never one per slab.** The Places and
	/// People bars want the same anchor a record wears; without it a slab
	/// wearing a hue would be claiming a meaning nobody computed, so the
	/// builder correctly used a plain distinguisher colour instead.
	///
	/// A word needs no corpus: nothing under this db has been swept, and
	/// every word still places. A word the model has nothing for is
	/// absent from the answer, the way a record with no vector is —
	/// never a tint standing in for "I couldn't say".
	#[tokio::test]
	async fn the_colours_door_places_a_rail_of_bare_words_in_one_ask() {
		let db = db();
		let ask = async |words: Vec<&str>| {
			colours(
				Extension(db.clone()),
				Extension(UserClaims {
					user: "anna".into(),
					..Default::default()
				}),
				Json(ColoursBody {
					words: words.into_iter().map(String::from).collect(),
					..Default::default()
				}),
			)
			.await
		};

		let v = ask(vec!["guitar", "invoice", "guitar", "", "\u{1f389}"])
			.await
			.unwrap()
			.0;
		let words = v["words"].as_array().unwrap();
		assert_eq!(
			words.len(),
			2,
			"the repeat is embedded once, and the two the model can't say are absent"
		);
		assert_eq!(words[0][0], "guitar");
		assert_eq!(words[0][1], "music");
		assert!(words[0][2].as_f64().unwrap() > 0.0, "a real purity");
		assert_eq!(words[1][0], "invoice");
		assert_eq!(words[1][1], "finances");
		// The other two halves still answer, and an ask with no words at
		// all is exactly the answer it always was.
		assert!(v["records"].is_array() && v["places"].is_array());
		let v = ask(vec![]).await.unwrap().0;
		assert_eq!(v["words"], json!([]));

		// A rail is sixty slabs; thousands is a model run per slab and a
		// refusal that says so.
		let too_many: Vec<&str> = std::iter::repeat_n("x", MAX_COLOUR_WORDS + 1).collect();
		let (status, why) = ask(too_many).await.unwrap_err();
		assert_eq!(status, StatusCode::BAD_REQUEST);
		assert!(why.contains("words to colour at once"), "{why}");
	}

	/// Two people's marks in one box: anna's records wear a judged label
	/// (0.72), a rule (`camera`, 1.0), her own words (a told label, a
	/// person, a tucked pile), the two detents rounding must not break
	/// (0.8, 0.6), and one render under the widest floor (0.005). bob owns
	/// one record with its own 0.9 render — the fence the door must never
	/// leak through.
	fn marks_db() -> LockedAtomic<DB> {
		let mut db = DB::default();
		let (a, b, c, d) = (
			"aa".repeat(32),
			"bb".repeat(32),
			"cc".repeat(32),
			"dd".repeat(32),
		);
		let fact = |name: &str, media: &str, owner: &str| Facts {
			kind: "image".into(),
			name: name.into(),
			media: media.into(),
			owners: [owner.to_string()].into(),
			..Default::default()
		};
		let mut new = BTreeMap::new();
		new.insert(a.clone(), fact("receipt.jpg", "id_a", "anna"));
		new.insert(b.clone(), fact("receipt2.jpg", "id_b", "anna"));
		let mut camera = fact("dscn001.jpg", "id_c", "anna");
		camera.labels = ["camera".to_string()].into(); // the rule that fired
		new.insert(c.clone(), camera);
		new.insert(d.clone(), fact("bobs.jpg", "id_d", "bob"));
		db.replace_facts(new);
		db.set_labels(
			[
				(
					"finances/receipts".to_string(),
					[(a.clone(), 0.72f32), (d.clone(), 0.9)].into(),
				),
				("certain".to_string(), [(a.clone(), 0.8f32)].into()),
				("likely".to_string(), [(b.clone(), 0.6f32)].into()),
				("dust".to_string(), [(b.clone(), 0.005f32)].into()),
			]
			.into(),
		);
		db.set_events([("wedding".to_string(), [(a.clone(), 0.65f32)].into())].into());
		db.correct(
			"anna",
			&[b.clone()],
			None,
			"these are receipts too",
			told::Said {
				label: Some("finances/receipts"),
				..Default::default()
			},
			7,
		)
		.unwrap();
		db.correct(
			"anna",
			&[a.clone()],
			None,
			"Rosa is in this one",
			told::Said {
				person: Some("rosa"),
				..Default::default()
			},
			8,
		)
		.unwrap();
		db.correct(
			"anna",
			&[b],
			None,
			"tuck these away",
			told::Said {
				shelf: Some("tuck"),
				..Default::default()
			},
			9,
		)
		.unwrap();
		Arc::new(RwLock::new(db))
	}

	/// The marks door, through the same serializer the wire uses — the
	/// f32 formatting (two decimals, `0.72` and never `0.7200000286`) is
	/// part of what's under test.
	async fn ask_marks(db: &LockedAtomic<DB>, user: &str) -> Value {
		let answer = marks(
			Extension(db.clone()),
			Extension(UserClaims {
				user: user.into(),
				..Default::default()
			}),
		)
		.await
		.0;
		serde_json::from_str(&serde_json::to_string(&answer).unwrap()).unwrap()
	}

	/// **The room's snapshot, whole** (`docs/room.md` §2): every kind
	/// word-major in (kind, word) order, marks strongest first with the
	/// told bit — a person's word `true`, a rule's 1.0 and every render
	/// `false` — the shelf as three words, the 0.005 render under the
	/// widest floor absent, the empty `system` shelf omitted, and no
	/// colours because nothing here was ever swept.
	#[tokio::test]
	async fn the_marks_door_ships_every_kind_word_major_with_the_told_bit() {
		let v = ask_marks(&marks_db(), "anna").await;
		assert_eq!(
			v,
			json!({
				"words": [
					{"word": "wedding", "kind": "event",
						"marks": [["id_a", 0.65, false]]},
					{"word": "camera", "kind": "label",
						"marks": [["id_c", 1.0, false]]},
					{"word": "certain", "kind": "label",
						"marks": [["id_a", 0.8, false]]},
					{"word": "finances/receipts", "kind": "label",
						"marks": [["id_b", 1.0, true], ["id_a", 0.72, false]]},
					{"word": "likely", "kind": "label",
						"marks": [["id_b", 0.6, false]]},
					{"word": "rosa", "kind": "person",
						"marks": [["id_a", 1.0, true]]},
					{"word": "keep", "kind": "shelf",
						"marks": [["id_a", 1.0, false], ["id_c", 1.0, false]]},
					{"word": "tuck", "kind": "shelf",
						"marks": [["id_b", 1.0, true]]},
				],
				"colours": [],
			}),
		);
	}

	/// The fence, both ways: bob's answer is his one record and nothing
	/// of anna's — and anna's answer never carries his.
	#[tokio::test]
	async fn marks_are_owner_scoped_both_ways() {
		let db = marks_db();
		let bob = ask_marks(&db, "bob").await;
		assert_eq!(
			bob["words"],
			json!([
				{"word": "finances/receipts", "kind": "label",
					"marks": [["id_d", 0.9, false]]},
				{"word": "keep", "kind": "shelf",
					"marks": [["id_d", 1.0, false]]},
			]),
			"bob sees his one record and none of anna's"
		);
		let anna = serde_json::to_string(&ask_marks(&db, "anna").await).unwrap();
		assert!(!anna.contains("id_d"), "anna never sees bob's: {anna}");
		let carol = ask_marks(&db, "carol").await;
		assert_eq!(
			carol,
			json!({"words": [], "colours": []}),
			"no owned records is no words at all, not somebody else's"
		);
	}

	/// The client prices the detents itself, so a stored f32 `0.8`/`0.6`
	/// — which carry sub-decimal noise — must still clear `>= 0.8` /
	/// `>= 0.6` after the two-decimal trip, and the widest detent is the
	/// floor: a 0.005 render is not a mark.
	#[tokio::test]
	async fn a_rounded_score_still_clears_its_detent_and_the_floor_holds() {
		let v = ask_marks(&marks_db(), "anna").await;
		let words = v["words"].as_array().unwrap();
		let score_of = |word: &str| {
			words.iter().find(|w| w["word"] == word).unwrap()["marks"][0][1]
				.as_f64()
				.unwrap()
		};
		assert!(score_of("certain") >= 0.8, "{}", score_of("certain"));
		assert!(score_of("likely") >= 0.6, "{}", score_of("likely"));
		assert_eq!(score_of("finances/receipts"), 1.0, "strongest first");
		assert!(
			words.iter().all(|w| w["word"] != "dust"),
			"under the widest floor there is no mark and no word"
		);
	}

	fn body(text: &str, label: Option<&str>) -> CorrectBody {
		CorrectBody {
			b3s: vec!["aa".repeat(32)],
			text: text.into(),
			label: label.map(String::from),
			..Default::default()
		}
	}

	/// **The word lands before the model is asked.** The reader used to
	/// run first, under this route's own 30 s timeout — overrun and the
	/// handler was dropped with the correction still unwritten. It is "an
	/// enhancement, never a requirement" (`docs/lanli.md`), so the row is
	/// already on the record by the time a reader is handed anything, and
	/// a reader that answers nothing costs only the sharpening.
	#[tokio::test]
	async fn the_word_is_on_the_record_before_the_reader_is_ever_asked() {
		let db = db();
		let row = land_then_read(&db, "anna", &body("summer at the lake", None), |_| {
			let told = db.read().unwrap().told_len();
			async move {
				assert_eq!(told, 1, "the word landed before the model was asked");
				Err("the model took too long".into())
			}
		})
		.await
		.unwrap();
		assert_eq!(row.text, "summer at the lake", "verbatim, unsharpened");
		assert_eq!(row.date, None, "and nothing invented");
		assert_eq!(db.read().unwrap().told_len(), 1);
	}

	/// A drop-in's sentence is machine-composed (`views::invert_filter`:
	/// "This wears the wedding label."). There is no date in it to find,
	/// and a reader asked anyway can pull one out of thin air — which the
	/// caller then PATCHes into `taken` as if a person had said it. So a
	/// told that names its own meaning is handed to no reader at all.
	#[tokio::test]
	async fn a_drop_ins_own_sentence_is_never_handed_to_the_reader() {
		let db = db();
		let asked = AtomicBool::new(false);
		let row = land_then_read(
			&db,
			"anna",
			&body("This wears the wedding label.", Some("wedding")),
			|_| {
				asked.store(true, Ordering::SeqCst);
				async {
					Ok(when::Reading {
						date: Some("1999".into()),
						place: Some("finances".into()),
						note: "wedding".into(),
					})
				}
			},
		)
		.await
		.unwrap();
		assert!(!asked.load(Ordering::SeqCst), "nothing to read in it");
		assert_eq!(row.label.as_deref(), Some("wedding"));
		assert_eq!(row.date, None, "no date was invented out of a fence line");
		assert_eq!(row.text, "This wears the wedding label.");
	}

	/// And when there *is* something to read, it sharpens the row that
	/// already landed — same id, one row.
	#[tokio::test]
	async fn a_reading_sharpens_the_row_that_already_landed() {
		let db = db();
		let row = land_then_read(
			&db,
			"anna",
			&body("summer 1999 at the lake", None),
			|_| async {
				Ok(when::Reading {
					date: Some("1999".into()),
					place: None,
					note: "at the lake".into(),
				})
			},
		)
		.await
		.unwrap();
		assert_eq!(row.date.as_deref(), Some("1999"));
		assert_eq!(row.text, "at the lake");
		assert_eq!(db.read().unwrap().told_len(), 1, "one row, sharpened");
	}
}
