//! lanli's HTTP endpoints — few, on purpose: the views live on the socket
//! (`crate::socket`), and lanli serves listings, never bytes.
//!
//! The told doors (`crate::told`) and search (`crate::search`) are HTTP
//! because their callers are: a fetch from the browser, a tool call from
//! tavla. Every answer is scoped to what the asker owns. The librarian
//! never asks and never writes — there is no inbox door here
//! (`docs/lanli.md`, seam 4): a card apparatus would be permission
//! machinery for a pen the librarian no longer holds.

use std::{
	collections::HashSet,
	sync::{
		Arc,
		atomic::{AtomicBool, Ordering},
	},
	time::Duration,
};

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
use lazy_static::lazy_static;
use log::error;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{Notify, watch};

use crate::{
	db::{B3, DB, DBStats, read_db, write_db},
	near, resolve, search, told, when,
};

// ── the caps ────────────────────────────────────────────────────────────
//
// Every door below answers out of a walk of what the asker owns, so the
// size of a body is the size of the work: a clause is a pass, a hash is a
// lookup, an id is a comparison against every record. Unbounded, a 2 MB
// body is thousands of full-corpus walks inside one request — one
// person's request, the whole box's walk, and no rate limit can price it
// because it is a single call.
//
// These are ceilings a real caller never reaches: a rail is sixty slabs,
// a page of thumbnails a few hundred, a question a handful of clauses.
// Past them the answer is a 400 that names the ceiling, so a caller can
// shrink the ask instead of guessing.

/// Clauses in one `/resolve`, `/members` or `/closest` — each is its own
/// pass over what the asker owns.
const MAX_FILTERS: usize = 32;

/// Hashes named in one `/told`, `/correct` or `/guesses` body.
const MAX_B3S: usize = 4096;

/// Records or folders one `/colours` ask may place.
const MAX_COLOUR_IDS: usize = 1024;

/// How many words one ask may colour. A rail is sixty slabs; a caller
/// sending thousands is asking this box to run the model thousands of
/// times for one hover, which is the cost the whole one-walk shape
/// exists to remove.
const MAX_COLOUR_WORDS: usize = 128;

/// The one refusal all of them answer with, so every door says it the
/// same way.
fn at_most(got: usize, cap: usize, what: &str) -> Result<(), (StatusCode, String)> {
	if got > cap {
		return Err((
			StatusCode::BAD_REQUEST,
			format!("That's more than {cap} {what} at once."),
		));
	}
	Ok(())
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct WhenBody {
	text: String,
}

lazy_static! {
	/// The reader's one client, for the life of the process — the sweep
	/// has held its own since it was written. Built per call it was a new
	/// connection pool, a new TLS setup and a fresh `.expect` on every
	/// `/when` and every `/correct`, which is a lot of ceremony for a
	/// request whose whole point is that a model is slow.
	static ref READER: reqwest::Client = reqwest::Client::builder()
		.connect_timeout(Duration::from_secs(5))
		.timeout(Duration::from_secs(30))
		.build()
		.expect("a plain http client builds");
}

/// Why there is no reading — the two answers, told apart by *what
/// happened* rather than by how the sentence about it was worded.
///
/// `/when` used to pick 503 from 502 by testing whether the message
/// started with "No model", which makes every one of these strings part
/// of the wire contract: reword one and a box with no model configured
/// starts reporting a broken upstream. Nobody would ever see that
/// coming, so the shape says it instead.
#[derive(Debug)]
pub enum ReadErr {
	/// Nothing is wrong — there is just nobody on this box to ask.
	NoModel,
	/// A model that didn't answer, or didn't answer the shape.
	Bad(String),
}

impl ReadErr {
	/// What the person reads. Both are the librarian's own voice: a
	/// missing model is not an error, it is a year being enough.
	fn why(self) -> String {
		match self {
			ReadErr::NoModel => "No model here to read it — a year will do.".into(),
			ReadErr::Bad(why) => why,
		}
	}

	/// 503 for "not here", 502 for "here and unhelpful".
	fn status(&self) -> StatusCode {
		match self {
			ReadErr::NoModel => StatusCode::SERVICE_UNAVAILABLE,
			ReadErr::Bad(_) => StatusCode::BAD_GATEWAY,
		}
	}
}

/// The reading step behind `/when` and `/correct` (`docs/lanli.md`,
/// "Corrections": "the reader sits behind it"). The big model reads a
/// sentence into a when and a where — dates from words is where a small
/// model slips — and the small one stands in when there is no big one;
/// `Err` names why there's no reading (no model configured, or a reply
/// that wasn't the shape), never a made-up date.
async fn read_sentence(text: &str) -> Result<when::Reading, ReadErr> {
	let env = crate::pass::PassEnv::from_env();
	let (chat, model) = match (env.upstream.as_deref(), env.chat.as_deref()) {
		(Some(big), _) => (big, env.big_model.as_str()),
		(None, Some(small)) => (small, env.small_model.as_str()),
		(None, None) => return Err(ReadErr::NoModel),
	};
	let today = when::today_line(get_secs());
	let reply =
		crate::pass::ask_chat(&READER, chat, &when::request_body(model, &today, text))
			.await
			.map_err(|err| ReadErr::Bad(format!("The model didn't answer: {err}")))?;
	crate::pass::answer_text(&reply)
		.ok_or("the reply had no content".to_string())
		.and_then(|c| when::parse_reply(&c))
		.map_err(|why| ReadErr::Bad(format!("I couldn't read that: {why}")))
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
	let reading = read_sentence(&text)
		.await
		.map_err(|err| (err.status(), err.why()))?;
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
	Json(DBStats::from(&*read_db(&db)))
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
	Extension(saver): Extension<Saver>,
	ip: ClientIp,
	Json(body): Json<TellBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	at_most(body.b3s.len(), MAX_B3S, "hashes")?;
	let row = write_db(&db)
		.tell(&user_claims.user, &body.b3s, &body.text, get_secs())
		.map_err(|why| (StatusCode::BAD_REQUEST, why))?;
	log_actor("lanli_told", ip.0, &user_claims.user);
	// A told fact is the one thing here nobody can recompute: written down
	// within the debounce, never left for shutdown
	saver.mark();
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
	let row = write_db(db).correct(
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
		write_db(db)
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
	Extension(saver): Extension<Saver>,
	ip: ClientIp,
	Json(body): Json<CorrectBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	if body.text.trim().is_empty() {
		return Err((StatusCode::BAD_REQUEST, "Say something first.".into()));
	}
	at_most(body.b3s.len(), MAX_B3S, "hashes")?;
	let row = land_then_read(&db, &user_claims.user, &body, |text| async move {
		let bound = Duration::from_secs(CORRECT_READ_SECS);
		match tokio::time::timeout(bound, read_sentence(&text)).await {
			Ok(reading) => reading.map_err(ReadErr::why),
			Err(_) => Err("The model took too long — the word landed anyway.".into()),
		}
	})
	.await
	.map_err(|why| (StatusCode::BAD_REQUEST, why))?;
	log_actor("lanli_correct", ip.0, &user_claims.user);
	saver.mark();
	tx_resource.send("facets".into()).ok();
	let members: Vec<Value> = {
		let db = read_db(&db);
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
	let db = read_db(&db);
	let rows: Vec<Value> = match query.b3.as_deref().map(str::parse) {
		// What isn't a hash is nothing said, the way an unknown hash is
		Some(Ok(b3)) => db.told_for(&user_claims.user, &b3),
		Some(Err(_)) => Vec::new(),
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
	Extension(saver): Extension<Saver>,
) -> Result<Json<Value>, (StatusCode, String)> {
	write_db(&db)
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
	saver.mark();
	tx_resource.send("facets".into()).ok();
	Ok(Json(json!({ "id": id })))
}

// ── the savefile ────────────────────────────────────────────────────────

/// How long a told write waits for its neighbours. Long enough that a
/// drop-in correcting twenty files is one write instead of twenty, short
/// enough that "I said that" and "it is written down" are the same moment
/// to a person.
pub const SAVE_DEBOUNCE: Duration = Duration::from_secs(2);

/// The told doors' hand on the savefile: they mark, one task writes.
///
/// A told fact is the one thing here nobody can recompute, so every told
/// door used to write it through — and writing it through means
/// serializing the *whole* savefile, every fact and judgment and offset,
/// before the door answers. At the honest corpus that is tens of
/// megabytes per sentence, paid once per file of a twenty-file drop-in,
/// while the runtime holds a blocking thread and the door holds the
/// person.
///
/// So the doors mark instead. What a person said is on disk within
/// [`SAVE_DEBOUNCE`] of their saying it, and **a dirty DB is always
/// flushed on the way out** ([`saver_service`]) — a debounce that lost
/// the last correction at shutdown would be a worse bug than the write
/// amplification it fixes.
#[derive(Clone, Default)]
pub struct Saver(Arc<Dirty>);

/// The flag is the truth and the notify is only a nudge: a wake that goes
/// missing costs a wait, never a word, because the flag is still up for
/// the next mark and for the shutdown flush.
#[derive(Default)]
struct Dirty {
	set: AtomicBool,
	wake: Notify,
}

impl Saver {
	pub fn new() -> Self { Self::default() }

	/// Something nobody can recompute just changed — write it down soon.
	pub fn mark(&self) {
		self.0.set.store(true, Ordering::SeqCst);
		self.0.wake.notify_one();
	}

	/// Takes the flag: true once per burst, for the one hand that writes.
	fn take(&self) -> bool { self.0.set.swap(false, Ordering::SeqCst) }
}

/// The one hand that writes the savefile — [`common::init::save_db`] in
/// the service, a counter in the test that proves a burst is one write.
pub type SaveFn = Arc<dyn Fn() + Send + Sync>;

/// The saver loop: sleep until the first mark, wait out `debounce` so the
/// rest of the burst joins it, write once. On shutdown it writes whatever
/// is still dirty before it leaves. `debounce` is [`SAVE_DEBOUNCE`] in
/// the service; the tests hand it a brisk one so they measure the
/// coalescing rather than the clock.
///
/// **Failures are loud.** `save_db` says so itself when the file won't
/// write; a writer that *panicked* used to disappear into a `.ok()`, so
/// "on disk now" could be quietly false. Here the flag goes straight back
/// up and the next mark — or the flush on the way out — tries again.
pub async fn saver_service(
	saver: Saver,
	save: SaveFn,
	debounce: Duration,
	mut shutdown_rx: watch::Receiver<()>,
) {
	loop {
		tokio::select! {
			() = saver.0.wake.notified() => {},
			_ = shutdown_rx.changed() => break,
		}
		tokio::select! {
			() = tokio::time::sleep(debounce) => {},
			_ = shutdown_rx.changed() => break,
		}
		write_down(&saver, &save).await;
	}
	// The way out: what a person said two seconds ago is not theirs to
	// lose because the box was asked to stop.
	write_down(&saver, &save).await;
}

/// One write of the savefile, if there is anything to write.
async fn write_down(saver: &Saver, save: &SaveFn) {
	if !saver.take() {
		return;
	}
	let save = save.clone();
	if let Err(err) = tokio::task::spawn_blocking(move || save()).await {
		saver.mark();
		error!("The savefile didn't get written, so it is still owed: {err}");
	}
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
	// What isn't a hash is nothing this box has heard of — the same
	// answer an unknown hash gets, in the same words
	let nothing = || (StatusCode::NOT_FOUND, "Nothing there.".to_string());
	let b3 = query.b3.parse().map_err(|_| nothing())?;
	read_db(&db)
		.about(&user_claims.user, &b3)
		.map(Json)
		.ok_or_else(nothing)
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
	let rows = read_db(&db).search(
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
	let rows: Vec<Value> = read_db(&db)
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
) -> Result<Json<Value>, (StatusCode, String)> {
	at_most(body.b3s.len(), MAX_B3S, "hashes")?;
	let out = read_db(&db).guesses(&user_claims.user, &body.b3s);
	Ok(Json(json!(out)))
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
) -> Result<Json<Value>, (StatusCode, String)> {
	at_most(body.filters.len(), MAX_FILTERS, "filters")?;
	let db = read_db(&db);
	let vecs = db.vectors(&crate::serve::conf().db_path);
	let ids = db.resolve(&user_claims.user, &body.filters, &vecs);
	Ok(Json(json!({ "ids": ids })))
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
) -> Result<Json<Value>, (StatusCode, String)> {
	at_most(body.filters.len(), MAX_FILTERS, "filters")?;
	let db = read_db(&db);
	let vecs = db.vectors(&crate::serve::conf().db_path);
	let sets = db.members(&user_claims.user, &body.filters, &vecs);
	Ok(Json(json!({ "sets": sets })))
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
) -> Result<Json<Value>, (StatusCode, String)> {
	at_most(body.filters.len(), MAX_FILTERS, "filters")?;
	let db = read_db(&db);
	let vecs = db.vectors(&crate::serve::conf().db_path);
	let out = db.closest(&user_claims.user, &body.filters, &vecs);
	Ok(Json(json!({ "closest": out })))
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
	at_most(body.words.len(), MAX_COLOUR_WORDS, "words to colour")?;
	at_most(body.ids.len(), MAX_COLOUR_IDS, "records to colour")?;
	at_most(body.places.len(), MAX_COLOUR_IDS, "folders to colour")?;
	let db = read_db(&db);
	let vecs = db.vectors(&crate::serve::conf().db_path);
	let user = &user_claims.user;
	let row = |id: &str, p: near::Placement| json!([id, p.anchor, p.purity]);
	// One walk whichever way it was asked: a grid of two hundred cells
	// must not cost two hundred scans of the corpus
	let asked: HashSet<&str> = body.ids.iter().map(String::as_str).collect();
	let mut records = Vec::new();
	// One buffer down the whole walk, not a kilobyte of `Vec<f32>` thrown
	// away per record ([`near::Vectors::get_into`]).
	let mut vector: Vec<f32> = Vec::with_capacity(vecs.dim());
	for (b3, f) in db.facts_iter() {
		if !f.owners.contains(user) {
			continue;
		}
		if !asked.is_empty()
			&& !(asked.contains(f.media.as_str()) || asked.contains(&*b3.hex()))
		{
			continue;
		}
		if !vecs.get_into(b3, &mut vector) {
			continue;
		}
		if let Some(p) = near::anchor_of(&vector) {
			records.push(row(&f.media, p));
		}
	}
	// A folder's hue is the mean of **the asker's own** members (Ruling
	// 6): a group belongs to any of its members' owners, so a shared
	// machine's directory is full of housemates' files, and a mean over
	// those places a slab a person is looking at by the meaning of
	// content they will never be shown — every other door here answers
	// their own corpus, and a colour is an answer like any other.
	let places: Vec<Value> = body
		.places
		.iter()
		.filter_map(|path| {
			let g = db.groups().get(path.as_str())?;
			if !g.owners.contains(user) {
				return None;
			}
			let mine = g
				.members
				.iter()
				.filter(|b3| db.get(b3).is_some_and(|f| f.owners.contains(user)));
			let p = near::anchor_of(&vecs.mean(mine)?)?;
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
	Json(json!(read_db(&db).vocabulary(&user_claims.user)))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct MarksQuery {
	/// Where the last page stopped — `"<kind>/<word>"`, straight off the
	/// previous answer's `next`.
	after: Option<String>,
	/// Words in this page. Absent is the whole answer, which is what the
	/// room asks for.
	limit: Option<usize>,
}

/// `GET /marks?after=&limit=` — the librarian's own scores in bulk,
/// word-major, plus the colours block: the snapshot the room evaluates
/// view-filters from locally (`docs/room.md` §2). `{words: [{word, kind,
/// marks: [[media id, score, told]]}], colours: [[media id, anchor,
/// purity]]}` — scoped to the asker, floored at the widest detent,
/// scores at two decimals. One read of the index and `told`, one pass
/// over the sidecar; never a model call, never the network.
///
/// ~0.7–1.5 MB raw at 10 k records and nginx compresses it 5–10×, so an
/// ask with no query is still the **whole** answer, exactly as the room
/// reads it today. The cursor is there for the corpus that outgrows one
/// reply: pass the `next` a page came back with as `after`, and the
/// colours ride the first page only ([`crate::db::DB::marks_after`]).
pub async fn marks(
	Query(query): Query<MarksQuery>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Json<resolve::Marks> {
	let db = read_db(&db);
	let vecs = db.vectors(&crate::serve::conf().db_path);
	Json(db.marks_after(
		&user_claims.user,
		&vecs,
		query.after.as_deref(),
		query.limit.unwrap_or(usize::MAX),
	))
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
	Json(json!(read_db(&db).device_profiles(&user_claims.user)))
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
	Extension(saver): Extension<Saver>,
	ip: ClientIp,
	Json(body): Json<ProfileBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let row = write_db(&db)
		.tell_profile(&user_claims.user, &body.text, get_secs())
		.map_err(|why| (StatusCode::BAD_REQUEST, why))?;
	log_actor("lanli_profile", ip.0, &user_claims.user);
	saver.mark();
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
	let rows: Vec<Value> = read_db(&db)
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
	Extension(saver): Extension<Saver>,
) -> Result<Json<Value>, (StatusCode, String)> {
	write_db(&db)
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
	saver.mark();
	Ok(Json(json!({ "id": id })))
}

#[cfg(test)]
mod tests {
	use std::{
		collections::BTreeMap,
		sync::{
			Arc, RwLock,
			atomic::{AtomicBool, AtomicUsize, Ordering},
		},
	};

	use super::*;
	use crate::db::{Facts, b3};

	fn db() -> LockedAtomic<DB> {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		new.insert(b3("aa"), Facts {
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
		let (a, b, c, d) = (b3("aa"), b3("bb"), b3("cc"), b3("dd"));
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
	/// part of what's under test. No query: the whole answer, which is
	/// what the room asks for.
	async fn ask_marks(db: &LockedAtomic<DB>, user: &str) -> Value {
		let answer = marks(
			Query(MarksQuery::default()),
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

	/// **The cursor the door's own doc promised.** `DB::marks_after` had
	/// the page and the `next` to ask for the rest with; the handler read
	/// no query at all, so a corpus that outgrew one reply had nowhere to
	/// go. An ask with no query is still the whole answer — that is the
	/// one thing wiring it must not move.
	#[tokio::test]
	async fn the_marks_door_hands_back_a_page_and_the_cursor_for_the_rest() {
		let db = marks_db();
		let page = |after: Option<&str>, limit: usize| {
			let (db, after) = (db.clone(), after.map(String::from));
			async move {
				marks(
					Query(MarksQuery {
						after,
						limit: Some(limit),
					}),
					Extension(db),
					Extension(UserClaims {
						user: "anna".into(),
						..Default::default()
					}),
				)
				.await
				.0
			}
		};
		let whole = ask_marks(&db, "anna").await;
		let words = whole["words"].as_array().unwrap();

		let first = page(None, 2).await;
		assert_eq!(first.words.len(), 2);
		assert_eq!(first.words[0].word, words[0]["word"].as_str().unwrap());
		let next = first.next.clone().expect("more to come");

		let second = page(Some(&next), 2).await;
		assert_eq!(second.words[0].word, words[2]["word"].as_str().unwrap());
		// …and the whole answer is still whole: no query, no cursor
		assert!(
			ask_marks(&db, "anna").await.get("next").is_none(),
			"an unpaged ask names no next page"
		);
	}

	fn body(text: &str, label: Option<&str>) -> CorrectBody {
		CorrectBody {
			b3s: vec![b3("aa")],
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

	// ── the caps ──────────────────────────────────────────────────────────

	/// **A body's size is the box's work.** One `/resolve` clause is a
	/// pass over everything the asker owns, so thousands of them in one
	/// body is thousands of walks under a single request — which no
	/// per-ip limit can price, because it *is* a single request. The
	/// ceiling is far above what a room ever asks for (a rail is sixty
	/// slabs, a question a handful of clauses), and past it the answer
	/// names the ceiling so a caller can shrink the ask.
	#[tokio::test]
	async fn an_over_cap_filter_body_answers_400() {
		let db = db();
		let anna = || UserClaims {
			user: "anna".into(),
			..Default::default()
		};
		let clauses = |n: usize| {
			std::iter::repeat_n(
				resolve::Filter {
					text: Some("x".into()),
					..Default::default()
				},
				n,
			)
			.collect::<Vec<_>>()
		};
		let ask = async |n: usize| {
			resolve(
				Extension(db.clone()),
				Extension(anna()),
				Json(ResolveBody {
					filters: clauses(n),
				}),
			)
			.await
		};
		assert!(
			ask(MAX_FILTERS).await.is_ok(),
			"the ceiling itself is a fine question"
		);
		let (status, why) = ask(MAX_FILTERS + 1).await.unwrap_err();
		assert_eq!(status, StatusCode::BAD_REQUEST);
		assert!(why.contains(&format!("{MAX_FILTERS} filters")), "{why}");

		// The same cap on `/resolve`'s two scored siblings, which walk the
		// corpus once per clause the same way.
		for door in ["members", "closest"] {
			let body = || {
				Json(MembersBody {
					filters: clauses(MAX_FILTERS + 1),
				})
			};
			let out = if door == "members" {
				members(Extension(db.clone()), Extension(anna()), body()).await
			} else {
				closest(Extension(db.clone()), Extension(anna()), body()).await
			};
			assert_eq!(out.unwrap_err().0, StatusCode::BAD_REQUEST, "{door}");
		}

		// …and the hash lists, where the body is the lookup count.
		let (status, why) = guesses(
			Extension(db.clone()),
			Extension(anna()),
			Json(GuessesBody {
				b3s: std::iter::repeat_n(b3("aa"), MAX_B3S + 1).collect(),
			}),
		)
		.await
		.unwrap_err();
		assert_eq!(status, StatusCode::BAD_REQUEST);
		assert!(why.contains(&format!("{MAX_B3S} hashes")), "{why}");
	}

	// ── the savefile ──────────────────────────────────────────────────────

	/// A saver whose hand is a counter, so a test can watch how many times
	/// the savefile *would* have been written.
	fn counting_saver() -> (Saver, SaveFn, Arc<AtomicUsize>) {
		let saves = Arc::new(AtomicUsize::new(0));
		let hand: SaveFn = {
			let saves = saves.clone();
			Arc::new(move || {
				saves.fetch_add(1, Ordering::SeqCst);
			})
		};
		(Saver::new(), hand, saves)
	}

	/// A brisk debounce: the tests are about coalescing, not the clock.
	const BRISK: Duration = Duration::from_millis(20);

	/// Waits until the counter reaches `n`, then answers what it holds —
	/// the write lands on a blocking thread, so "did it happen yet" is a
	/// poll and never a sleep of exactly the right length.
	async fn wrote(saves: &AtomicUsize, n: usize) -> usize {
		for _ in 0..400 {
			if saves.load(Ordering::SeqCst) >= n {
				break;
			}
			tokio::time::sleep(Duration::from_millis(5)).await;
		}
		saves.load(Ordering::SeqCst)
	}

	/// **A drop-in is one write, not twenty** (R11). Every told door used
	/// to serialize the whole savefile before it answered — tens of
	/// megabytes at the honest corpus, once per corrected file. The doors
	/// mark now, and the window coalesces the burst into a single write;
	/// the word after the window still gets its own.
	#[tokio::test]
	async fn a_burst_of_corrections_coalesces_to_one_save() {
		let (saver, hand, saves) = counting_saver();
		let (shutdown_tx, shutdown_rx) = watch::channel(());
		let task = tokio::spawn(saver_service(saver.clone(), hand, BRISK, shutdown_rx));

		for _ in 0..20 {
			saver.mark();
		}
		assert_eq!(wrote(&saves, 1).await, 1, "twenty words, one write");
		tokio::time::sleep(BRISK * 5).await;
		assert_eq!(saves.load(Ordering::SeqCst), 1, "and it stays one");

		// A window, not a lid: what is said after it gets its own write.
		saver.mark();
		assert_eq!(wrote(&saves, 2).await, 2);

		shutdown_tx.send(()).unwrap();
		task.await.unwrap();
		assert_eq!(
			saves.load(Ordering::SeqCst),
			2,
			"nothing owed on the way out, nothing written"
		);
	}

	/// **The last correction of the day is not the price of the
	/// debounce.** A saver that dropped whatever was still inside its
	/// window when the box was asked to stop would be a worse bug than
	/// the write amplification it replaced — so the way out flushes.
	#[tokio::test]
	async fn a_dirty_db_is_flushed_at_shutdown() {
		let (saver, hand, saves) = counting_saver();
		let (shutdown_tx, shutdown_rx) = watch::channel(());
		let task = tokio::spawn(saver_service(saver.clone(), hand, BRISK, shutdown_rx));

		saver.mark();
		shutdown_tx.send(()).unwrap();
		task.await.unwrap();
		assert_eq!(
			saves.load(Ordering::SeqCst),
			1,
			"what a person just said rides the shutdown out"
		);

		// And a sender that simply went away is a shutdown too — the task
		// leaves rather than spinning, and still writes what it owes.
		let (saver, hand, saves) = counting_saver();
		let (shutdown_tx, shutdown_rx) = watch::channel(());
		let task = tokio::spawn(saver_service(saver.clone(), hand, BRISK, shutdown_rx));
		saver.mark();
		drop(shutdown_tx);
		task.await.unwrap();
		assert_eq!(saves.load(Ordering::SeqCst), 1);
	}
}
