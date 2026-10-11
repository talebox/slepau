//! **The doors that needed a model or the loop** (`docs/kurji.md`) — the
//! last of lanli's HTTP face, moved to the box that holds the
//! store and, from this stage, runs the loop.
//!
//! They are the ones stage 2 left behind because they are not reads over
//! rows: `/when` reads a sentence into a date and a place through the big
//! model, `/correct` writes the person's word and then lets the same
//! reader sharpen it, `/arrivals` is the drop strip, `/stats` is the
//! store's own account and `/profile` is the register's person half.
//!
//! **The reader's contract stays lanli's** ([`lanli::when`], its prompt
//! and its parse; the call itself is [`crate::derive::pass::ask_chat`]).
//! This module is only the door: who may ask, what is capped, and the one
//! voice each refusal speaks in.
//!
//! The two caps that make a body a price rather than a request
//! ([`lanli::caps`]) ride here unchanged, and the words are lanli's own —
//! a caller that knew `/lanli/when` reads the same JSON at `/kurji/when`.

use std::time::Duration;

use auth::UserClaims;
use axum::{
	Extension, Json,
	extract::{Path, State},
};
use common::{
	client_ip::ClientIp,
	utils::{LockRecover, LockedAtomic, get_secs},
	vreji::log_actor,
};
use hyper::StatusCode;
use lanli::{
	caps::{MAX_B3S, at_most},
	db::{B3, DB as Library, DBStats, read_db, write_db},
	told, when,
};
use lazy_static::lazy_static;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::db::{meta::BlobHash, probe::SourceKind};
use crate::derive::pass::{self, PassEnv};
use crate::serve::AppState;

/// `POST /derive` — **ask for a derivation now**, and be answered `202`.
///
/// The loop is a kurji task (`docs/kurji.md`): asking for one
/// joins the same queue the cadence fills, so two asks while a round runs
/// are one more round, never two in flight. The body says whether a round
/// is running, the same small answer the conversion lane's tasks give.
///
/// **A body naming a record asks for that record to be heard whole**
/// (`docs/transcription.md`): the automatic listen hears ten minutes, and
/// this is a person's own ask for all of it. It is idempotent — asking
/// twice leaves the progress standing and queues one more round, never a
/// second full listen — and a record already heard whole answers that it
/// is. The weighting is the queue's own: the ask cannot starve
/// conversions.
pub async fn derive(
	State(state): State<AppState>,
	Extension(user_claims): Extension<UserClaims>,
	body: axum::body::Bytes,
) -> (StatusCode, Json<Value>) {
	// Read the ask by hand, never through `Json`: the door has always taken
	// an empty body (a bare `POST /derive`), and `Json`'s extractor would
	// refuse one that carries a content type but no body.
	let ask: Option<DeriveBody> = (!body.is_empty())
		.then(|| serde_json::from_slice(&body).ok())
		.flatten();
	if let Some(ask) = ask
		&& let Some(b3) = &ask.b3
	{
		return full_listen(&state, &user_claims, b3).await;
	}
	let running = state.derive.running();
	if state.derive.ask().await {
		(StatusCode::ACCEPTED, Json(json!({ "running": running })))
	} else {
		(
			StatusCode::SERVICE_UNAVAILABLE,
			Json(json!({ "error": "this box's loop isn't listening" })),
		)
	}
}

/// The explicit ask: `{"b3": "…"}` — hear this recording in full.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct DeriveBody {
	/// The content to hear whole.
	b3: Option<String>,
}

/// The whole-recording ask: a named record, its owner's.
async fn full_listen(
	state: &AppState,
	user_claims: &UserClaims,
	hex: &str,
) -> (StatusCode, Json<Value>) {
	let refuse = |code: StatusCode, why: &str| (code, Json(json!({ "error": why })));
	let Ok(b3) = B3::parse(hex) else {
		return refuse(StatusCode::BAD_REQUEST, "that isn't a content hash");
	};
	let Ok(hash) = b3.hex().parse::<BlobHash>() else {
		return refuse(StatusCode::BAD_REQUEST, "that isn't a content hash");
	};
	// A record this asker owns, and one with a soundtrack to hear.
	let found = {
		let db = state.db.rlock();
		db.get_by_hash(&hash).map(|media| {
			let m = media.rlock();
			let kind = m
				.meta
				.probe
				.as_ref()
				.map(|p| p.kind)
				.unwrap_or_else(|| SourceKind::from_mime(&m.meta._type));
			let has_audio = m
				.meta
				.probe
				.as_ref()
				.is_none_or(|p| p.has_audio || p.kind == SourceKind::Audio);
			(m.id, kind, has_audio)
		})
	};
	let Some((id, kind, has_audio)) = found else {
		return refuse(StatusCode::NOT_FOUND, "Nothing there.");
	};
	if !state.db.rlock().is_owner(id, &user_claims.user) {
		return refuse(StatusCode::NOT_FOUND, "Nothing there.");
	}
	if !matches!(kind, SourceKind::Audio | SourceKind::Video) || !has_audio {
		return refuse(StatusCode::BAD_REQUEST, "there is nothing to hear in that");
	}
	let key = pass::transcript_key(true);
	let complete = state.db.wlock().request_full_listen(id, &key);
	if complete {
		return (StatusCode::OK, Json(json!({ "complete": true })));
	}
	let running = state.derive.running();
	if state.derive.ask().await {
		(
			StatusCode::ACCEPTED,
			Json(json!({ "queued": true, "running": running })),
		)
	} else {
		refuse(
			StatusCode::SERVICE_UNAVAILABLE,
			"this box's loop isn't listening",
		)
	}
}

// ── the reader (`/when`, `/correct`) ────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct WhenBody {
	text: String,
}

lazy_static! {
	/// The reader's one client, for the life of the process. Built per call
	/// it was a new connection pool, a new TLS setup and a fresh `.expect`
	/// on every `/when` and every `/correct`, which is a lot of ceremony
	/// for a request whose whole point is that a model is slow.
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
	let env = PassEnv::from_env();
	let (chat, model) = match (env.upstream.as_deref(), env.chat.as_deref()) {
		(Some(big), _) => (big, env.big_model.as_str()),
		(None, Some(small)) => (small, env.small_model.as_str()),
		(None, None) => return Err(ReadErr::NoModel),
	};
	let today = when::today_line(common::household::zone(), get_secs());
	let reply = pass::ask_chat(&READER, chat, &when::request_body(model, &today, text))
		.await
		.map_err(|err| ReadErr::Bad(format!("The model didn't answer: {err}")))?;
	pass::answer_text(&reply)
		.ok_or("the reply had no content".to_string())
		.and_then(|c| when::parse_reply(&c))
		.map_err(|why| ReadErr::Bad(format!("I couldn't read that: {why}")))
}

/// `POST /when` `{text}` — the librarian reads a when and a where out of
/// one sentence, for the page's Save when its own parser found neither.
/// Answers `{date: "YYYY[-MM[-DD]]" | null, place: "a/folder" | null,
/// note}`: suggestions for the person to confirm, never applied here. 503
/// when no model is bound, 502 when the model didn't answer the shape.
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

// ── stats ───────────────────────────────────────────────────────────────

/// `GET /stats` — the two tables' sizes and the last sweep's account.
/// Logged-in, like kurji's own `/stats`.
pub async fn stats(State(library): State<LockedAtomic<Library>>) -> Json<DBStats> {
	Json(DBStats::from(&*read_db(&library)))
}

// ── the correction (`/correct`) ─────────────────────────────────────────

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
///   into `taken`. Anything [`told::Said`] names outright is that
///   sentence.
pub(crate) async fn land_then_read<F, Fut>(
	library: &LockedAtomic<Library>,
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
	let row = write_db(library).correct(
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
		write_db(library)
			.read_into(user, &row.id, reading)
			.unwrap_or(row),
	)
}

/// `POST /correct` `{b3s | group, text, label?, person?, event?}` — a
/// told that says what it is: a date, a topic, a name, an occasion, or
/// just the words, read out of `text` by the same reader `/when` uses
/// (`docs/lanli.md`, "Corrections"). The reader is an enhancement, never
/// a requirement — the word is written before it is ever asked, and with
/// no model bound the sentence still stands as a plain told. A caller
/// that already knows the meaning says so in `label`/`person`/`event`
/// and never depends on a model to find it again. Answers the row plus
/// `members`: the b3s and media ids **of the asker's own** it covers
/// right now, so the caller knows exactly what to PATCH.
pub async fn correct(
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(body): Json<CorrectBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	if body.text.trim().is_empty() {
		return Err((StatusCode::BAD_REQUEST, "Say something first.".into()));
	}
	at_most(body.b3s.len(), MAX_B3S, "hashes")?;
	let row = land_then_read(&library, &user_claims.user, &body, |text| async move {
		let bound = Duration::from_secs(CORRECT_READ_SECS);
		match tokio::time::timeout(bound, read_sentence(&text)).await {
			Ok(reading) => reading.map_err(ReadErr::why),
			Err(_) => Err("The model took too long — the word landed anyway.".into()),
		}
	})
	.await
	.map_err(|why| (StatusCode::BAD_REQUEST, why))?;
	log_actor("lanli_correct", ip.0, &user_claims.user);
	let members: Vec<Value> = {
		let db = read_db(&library);
		db.told_members(&user_claims.user, &row)
			.iter()
			.filter_map(|b3| db.get(b3).map(|f| json!({ "b3": b3, "media": f.media })))
			.collect()
	};
	let mut view = row.view();
	view["members"] = json!(members);
	Ok(Json(view))
}

// ── arrivals ────────────────────────────────────────────────────────────

/// `GET /arrivals` — what's arrived, in the person's own words: a drop's
/// batch, an ingest run's, or one owner's day among the unstamped, most
/// recent first (`docs/lanli.md`, seam 7). The home strip's whole budget:
/// one quiet sentence for whichever just settled, then silence — nothing
/// here pushes, counts or badges, and nothing here is ever asked twice a
/// day about the same thing.
pub async fn arrivals(
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Json<Value> {
	let rows: Vec<Value> = read_db(&library)
		.arrivals(&user_claims.user, get_secs())
		.iter()
		.map(lanli::arrivals::Arrival::view)
		.collect();
	Json(json!(rows))
}

// ── the person profile ──────────────────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ProfileBody {
	text: String,
}

/// `POST /profile` `{text}` — a person's own word about themselves: how
/// they like things filed, named, dated (`docs/kurji.md`, "The person
/// profile"). Told data, like `/told`: rides the spine whole, briefs
/// every judgment for a group this person owns, and is the same door
/// tavla reads into its own context.
pub async fn profile_post(
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(body): Json<ProfileBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let row = write_db(&library)
		.tell_profile(&user_claims.user, &body.text, get_secs())
		.map_err(|why| (StatusCode::BAD_REQUEST, why))?;
	log_actor("lanli_profile", ip.0, &user_claims.user);
	Ok(Json(row.view()))
}

/// `GET /profile` — everything the asker has said about themselves,
/// oldest first: the exact door tavla reads, so the mouth and the memory
/// stay one entity to the user.
pub async fn profile_get(
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Json<Value> {
	let rows: Vec<Value> = read_db(&library)
		.profile_for(&user_claims.user)
		.iter()
		.map(|n| n.view())
		.collect();
	Json(json!(rows))
}

/// `DELETE /profile/{id}` — the author takes it back; nobody else can.
pub async fn profile_delete(
	Path(id): Path<String>,
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Value>, (StatusCode, String)> {
	write_db(&library)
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
	Ok(Json(json!({ "id": id })))
}

#[cfg(test)]
mod tests {
	use std::sync::atomic::{AtomicBool, Ordering};

	use super::*;
	use crate::test_env::b3;

	fn db() -> LockedAtomic<Library> {
		use std::collections::BTreeMap;

		use lanli::db::Facts;
		let mut db = Library::default();
		db.absorb_sweep(
			BTreeMap::from([(b3("aa"), Facts {
				kind: "image".into(),
				date: 1_562_198_400,
				source: smuni::rules::DateSource::Name,
				name: "lake.jpg".into(),
				media: "id_a".into(),
				size: 10,
				mtime: 1,
				owners: ["anna".to_string()].into(),
				..Default::default()
			})]),
			BTreeMap::new(),
		);
		std::sync::Arc::new(std::sync::RwLock::new(db))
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
			let told = read_db(&db).told_len();
			async move {
				assert_eq!(told, 1, "the word landed before the model was asked");
				Err("the model took too long".into())
			}
		})
		.await
		.unwrap();
		assert_eq!(row.text, "summer at the lake", "verbatim, unsharpened");
		assert_eq!(row.date, None, "and nothing invented");
		assert_eq!(read_db(&db).told_len(), 1);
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
		assert!(!asked.load(Ordering::SeqCst), "no reader was asked");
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
		assert_eq!(read_db(&db).told_len(), 1, "one row, sharpened");
	}
}
