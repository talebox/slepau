//! **The library's read doors, over kurji's own store** — the member-facing
//! half of the read path that left lanli's process (`docs/lanli_plan.md`
//! §5.2, stage 2).
//!
//! Kurji holds the librarian's store (`crate::serve::AppState::library`,
//! `<home>/library.spine.redb`), so the reads that used to be a hop to a
//! sibling now answer from a table in this process: `search`, the `told`
//! register, `members`/`resolve`/`guesses`, `vocabulary`, `devices`,
//! `marks`, `colours` and the ten anchors (`/about` was already here —
//! [`crate::librarian::about`]).
//!
//! **Every door here mirrors its lanli counterpart value for value**
//! (`slepau/lanli/src/ends.rs`), because the callers are shipped and the
//! move is meant to cost them a URL and nothing else: the same query
//! strings, the same bodies, the same JSON, the same refusals in the same
//! words, and the same ceilings ([`lanli::ends`]'s own caps). Where a door
//! needs a model it is **not** here and stays lanli's until stage 3 —
//! `/when`, `/correct`'s reader, `/profile`, `/stats` and `/arrivals` —
//! and neither is `/closest`, which nothing outside this box ever asked
//! over HTTP (the socket ranks in-process).
//!
//! **Honest-absent, said the way `/librarian/*` already says it.** A box
//! whose boot never attached the spine answers
//! `503 SERVICE_UNAVAILABLE` ([`crate::librarian::no_store`]), never an
//! empty listing that would read as "there is nothing to find".
//!
//! A note on the two shapes that look like writes: `POST /members`,
//! `/resolve`, `/guesses` and `/colours` are **reads**, which is why they
//! are mounted outside the fence (`crate::serve::reads_as_posts`) — the
//! same exception `POST /refs` has always had. `POST /told` and
//! `DELETE /told/{id}` really are writes, and are mounted with the rest
//! of a member's doors.

use auth::UserClaims;
use axum::{
	Extension, Json,
	extract::{Path, Query, State},
};
use common::{
	socket::ResourceSender,
	utils::{LockRecover, LockedAtomic, get_secs},
};
use hyper::StatusCode;
use lanli::{
	caps::{MAX_B3S, MAX_COLOUR_IDS, MAX_COLOUR_WORDS, MAX_FILTERS, at_most},
	db::{B3, DB as Library},
	near, resolve, search, told,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::librarian::no_store;

/// This box's librarian's store, or the one refusal
/// ([`crate::librarian::no_store`]) — checked before any door reads a
/// table, so a box with no store says *that* rather than answering an
/// empty listing.
fn store(library: &LockedAtomic<Library>) -> Result<(), (StatusCode, String)> {
	library
		.rlock()
		.spine()
		.is_some()
		.then_some(())
		.ok_or_else(no_store)
}

/// The sidecars a `near` clause reads, off the one path that owns them
/// ([`lanli::vectors_dir`]) — they stay lanli's folder until the
/// artifacts follow the store (`docs/lanli_plan.md` §3, stage 3).
fn vectors(db: &Library) -> near::Vectors { db.vectors(&lanli::vectors_dir()) }

/// One door's read on a blocking worker.
///
/// `members` and `resolve` score a request's `near` clauses by walking the
/// corpus — synchronous, CPU-bound work that runs for hundreds of
/// milliseconds at a full box. Run inline on the async runtime it holds
/// the worker, and with it the I/O driver: every other door on the box
/// goes deaf until the walk ends, which is a cost this box — the one
/// serving the bytes — can least afford. `spawn_blocking` moves the walk
/// to a blocking worker; **the read guard is taken inside**, where the
/// tables are read, because the scan is what holds it. A worker that died
/// is a named refusal of this door's own, never an unwrap inside a
/// request. `slepau/lanli/src/ends.rs`'s `off_the_workers`, verbatim.
async fn off_the_workers<T: Send + 'static>(
	library: LockedAtomic<Library>,
	work: impl FnOnce(&Library) -> T + Send + 'static,
) -> Result<T, (StatusCode, String)> {
	tokio::task::spawn_blocking(move || work(&library.rlock()))
		.await
		.map_err(|err| {
			log::warn!("A read door's worker didn't finish ({err}); nothing answered.");
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				"the box couldn't finish that read".to_string(),
			)
		})
}

// ── search ──────────────────────────────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct SearchQuery {
	q: String,
	limit: Option<usize>,
}

/// `GET /search?q=&limit=` — your contents in your words, best first:
/// `[ { media, b3, name, caption, score } ]`. Nothing asked is a 400.
pub async fn search(
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
	Query(query): Query<SearchQuery>,
) -> Result<Json<Vec<Value>>, (StatusCode, String)> {
	if search::tokens(&query.q).is_empty() {
		return Err((StatusCode::BAD_REQUEST, "What are you looking for?".into()));
	}
	store(&library)?;
	Ok(Json(library.rlock().search(
		&user_claims.user,
		&query.q,
		query.limit.unwrap_or(search::LIMIT),
	)))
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
	State(library): State<LockedAtomic<Library>>,
	State(tx_resource): State<ResourceSender>,
	Extension(user_claims): Extension<UserClaims>,
	Json(body): Json<TellBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	at_most(body.b3s.len(), MAX_B3S, "hashes")?;
	store(&library)?;
	let row = library
		.wlock()
		.tell(&user_claims.user, &body.b3s, &body.text, get_secs())
		.map_err(|why| (StatusCode::BAD_REQUEST, why))?;
	// The word is a fact now — [`DB::tell`](lanli::db::DB::tell) committed
	// it durably before this door answered — so there is nothing left to
	// save late. The leaves carry what was said: open views re-request off
	// this.
	tx_resource.send("facets".into()).ok();
	Ok(Json(row.view()))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ToldQuery {
	b3: Option<String>,
}

/// `GET /told?b3=` — everything said about one content you own; `GET
/// /told` with no `b3` — the table itself, your own words, newest first.
/// The bare listing is author-scoped, like `DELETE /told/{id}`: it is
/// what makes that delete discoverable at all.
pub async fn told_get(
	Query(query): Query<ToldQuery>,
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Vec<Value>>, (StatusCode, String)> {
	store(&library)?;
	let db = library.rlock();
	let rows: Vec<&told::Told> = match query.b3.as_deref().map(str::parse) {
		// What isn't a hash is nothing said, the way an unknown hash is
		Some(Ok(b3)) => db.told_for(&user_claims.user, &b3),
		Some(Err(_)) => Vec::new(),
		None => db.told_by(&user_claims.user),
	};
	Ok(Json(rows.iter().map(|t| t.view()).collect()))
}

/// `DELETE /told/{id}` — the author takes it back; nobody else can.
/// `403` is "it's there and it isn't yours", `404` is "there is no such
/// row" — the same split lanli's door answers with.
pub async fn told_delete(
	Path(id): Path<String>,
	State(library): State<LockedAtomic<Library>>,
	State(tx_resource): State<ResourceSender>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Value>, (StatusCode, String)> {
	store(&library)?;
	library
		.wlock()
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
	tx_resource.send("facets".into()).ok();
	Ok(Json(json!({ "id": id })))
}

// ── resolve, members, guesses ───────────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct FiltersBody {
	filters: Vec<resolve::Filter>,
}

/// `POST /resolve` `{filters: [{label|person|event|text|shelf: "…"}, …]}`
/// — every filter must hold (AND), answered from the index and `told`
/// alone, scoped to the asker. Never a model call. Answers `{ids: [<media
/// id>, …], near_capped: <bool>}`.
pub async fn resolve(
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(body): Json<FiltersBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	at_most(body.filters.len(), MAX_FILTERS, "filters")?;
	store(&library)?;
	let (user, filters) = (user_claims.user, body.filters);
	let (ids, near_capped) =
		off_the_workers(library, move |db| db.resolve(&user, &filters, &vectors(db))).await?;
	Ok(Json(json!({ "ids": ids, "near_capped": near_capped })))
}

/// `POST /members` `{filters: [{label|person|event|text|shelf, min?}, …]}`
/// — `/resolve`'s un-ANDed, scored sibling, and the engine behind kurji's
/// counts door (`docs/kurji.md`, item 6): every chip on a rail of sixty
/// needs its own members, and one request per chip is a rate limit waiting
/// to happen. Answers `{sets: [[[<media id>, <score>], …], …],
/// near_capped: <bool>}` — **one set per requested filter, in request
/// order, never merged**, strongest first. Scoped to the asker like
/// `/resolve`, and never a model call.
pub async fn members(
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(body): Json<FiltersBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	at_most(body.filters.len(), MAX_FILTERS, "filters")?;
	store(&library)?;
	let (user, filters) = (user_claims.user, body.filters);
	let (sets, near_capped) =
		off_the_workers(library, move |db| db.members(&user, &filters, &vectors(db))).await?;
	Ok(Json(json!({ "sets": sets, "near_capped": near_capped })))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct GuessesBody {
	b3s: Vec<B3>,
}

/// `POST /guesses` `{b3s}` — the bulk `when_guess`, scoped like `/about`:
/// the web bands a whole page of thumbnails by era, never one `/about` per
/// thumbnail. Answers `{b3: "YYYY"|"YYYYs"}` for whatever of `b3s` the
/// asker owns and still wears the mark; everything else — not yours, never
/// heard of, already dated by a told word — is simply missing from the
/// reply, never an error.
pub async fn guesses(
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(body): Json<GuessesBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	at_most(body.b3s.len(), MAX_B3S, "hashes")?;
	store(&library)?;
	Ok(Json(json!(
		library.rlock().guesses(&user_claims.user, &body.b3s)
	)))
}

// ── the corpus's own words, and the machines ────────────────────────────

/// `GET /vocabulary` — the corpus's own label/person/event vocabulary,
/// scoped to the asker, each with a real count (`docs/kurji.md`, "Where
/// views are born"): the view builder's inventory, before any filter is
/// even picked. Counted at the default floor, which is what tapping the
/// chip returns. Never a model call.
pub async fn vocabulary(
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Value>, (StatusCode, String)> {
	store(&library)?;
	Ok(Json(json!(library.rlock().vocabulary(&user_claims.user))))
}

/// `GET /devices` — every machine's placard the asker owns any of: what its
/// judgment says it is, sharpened as its children's judgments land, plus
/// `rhythm` — free mtime evidence no listing shows (`docs/kurji.md`, "The
/// device profile"). A pull surface, never announced.
pub async fn devices(
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Value>, (StatusCode, String)> {
	store(&library)?;
	Ok(Json(json!(
		library.rlock().device_profiles(&user_claims.user)
	)))
}

// ── the anchors and the colours ─────────────────────────────────────────

/// `GET /anchors` — the fixed basis, as ten `{key, phrase}` rows.
///
/// The whole point of item 10's colour rule is that this list is the same
/// on every box and never moves: a phrase embeds to the same 256 floats
/// everywhere, forever, so a legend printed once stays true. Nothing here
/// is per-corpus and nothing here is learned — and, being ten strings in
/// the source, it needs no store at all.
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
/// **Hue is the anchor, chroma is the purity, and a mixed folder comes out
/// grey rather than lying** (item 10): blending two anchor hues lands on a
/// third anchor's hue, so a renderer needs the purity number and never a
/// blend. Grey is real information about a junk drawer.
///
/// A record with no vector yet is simply absent from the answer — "not
/// swept", never "no colour". Scoped to the asker like every other door.
/// A word is **embedded, never looked up** ([`near::anchor_of_word`]), so
/// it needs no corpus and no sweep, and one request colours a whole rail.
pub async fn colours(
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(body): Json<ColoursBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
	at_most(body.words.len(), MAX_COLOUR_WORDS, "words to colour")?;
	at_most(body.ids.len(), MAX_COLOUR_IDS, "records to colour")?;
	at_most(body.places.len(), MAX_COLOUR_IDS, "folders to colour")?;
	store(&library)?;
	let db = library.rlock();
	let vecs = vectors(&db);
	let user = &user_claims.user;
	let row = |id: &str, p: near::Placement| json!([id, p.anchor, p.purity]);
	// One walk whichever way it was asked: a grid of two hundred cells must
	// not cost two hundred scans of the corpus.
	let asked: std::collections::HashSet<&str> =
		body.ids.iter().map(String::as_str).collect();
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
	// A folder's hue is the mean of **the asker's own** members (Ruling 6):
	// a group belongs to any of its members' owners, so a shared machine's
	// directory is full of housemates' files, and a mean over those places
	// a slab a person is looking at by the meaning of content they will
	// never be shown.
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
	let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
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

// ── the marks ───────────────────────────────────────────────────────────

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

/// `GET /marks?after=&limit=` — the library's own scores in bulk,
/// word-major, plus the colours block: the snapshot the room evaluates
/// view-filters from locally (`docs/room.md` §2). `{words: [{word, kind,
/// marks: [[media id, score, told]]}], colours: [[media id, anchor,
/// purity]]}` — scoped to the asker, floored at the widest detent, scores
/// at two decimals. One read of the index and `told`, one pass over the
/// sidecar; never a model call, never the network.
///
/// An ask with no query is still the **whole** answer, exactly as the room
/// reads it today; the cursor is there for the corpus that outgrows one
/// reply ([`lanli::resolve::DB::marks_after`]).
pub async fn marks(
	Query(query): Query<MarksQuery>,
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<resolve::Marks>, (StatusCode, String)> {
	store(&library)?;
	let db = library.rlock();
	Ok(Json(db.marks_after(
		&user_claims.user,
		&vectors(&db),
		query.after.as_deref(),
		query.limit.unwrap_or(usize::MAX),
	)))
}

#[cfg(test)]
mod tests {
	use std::{
		collections::BTreeMap,
		sync::{Arc, RwLock},
	};

	use lanli::db::{
		DBData, Facts,
		spine::{Spine, load},
	};

	use super::*;
	use crate::test_env::{TmpDir, b3};

	fn claims(user: &str) -> UserClaims {
		UserClaims {
			user: user.into(),
			..Default::default()
		}
	}

	/// A box that holds the store: a real (keyless) spine at a fresh scratch
	/// path, loaded, with one photo anna owns. The shape a boot builds
	/// (`crate::library`'s own fixture), minus everything these doors never
	/// touch.
	fn boxed(test: &str) -> (TmpDir, LockedAtomic<Library>) {
		let dir = TmpDir::new("kurji_read", test);
		let spine = Spine::open(&dir.join("library.spine.redb")).unwrap();
		spine.import(&DBData::default()).unwrap();
		let mut db = load(spine);
		db.absorb_sweep(
			BTreeMap::from([(b3("aa"), Facts {
				kind: "image".into(),
				name: "lake.jpg".into(),
				media: "id_a".into(),
				owners: ["anna".to_string()].into(),
				..Default::default()
			})]),
			BTreeMap::new(),
		);
		(dir, Arc::new(RwLock::new(db)))
	}

	/// A box with no store at all — `AppState::for_test`'s own library.
	fn spineless() -> LockedAtomic<Library> { Arc::new(RwLock::new(Library::default())) }

	fn pings() -> (
		ResourceSender,
		tokio::sync::broadcast::Receiver<common::socket::ResourceMessage>,
	) {
		tokio::sync::broadcast::channel(8)
	}

	/// **Honest-absent, said the way `/librarian/*` says it.** A box whose
	/// boot never attached the spine answers `503`, never an empty listing
	/// that reads as "there is nothing to find" — the rule the store's own
	/// doors keep, kept by the reads that now share the store.
	#[tokio::test]
	async fn a_box_with_no_store_says_so_rather_than_answering_empty() {
		let library = spineless();
		let (tx, _rx) = pings();
		let missing = |why: (StatusCode, String)| {
			assert_eq!(why.0, StatusCode::SERVICE_UNAVAILABLE, "{}", why.1);
			assert!(why.1.contains("no librarian's store"), "{}", why.1);
		};

		missing(
			search(
				State(library.clone()),
				Extension(claims("anna")),
				Query(SearchQuery {
					q: "lake".into(),
					limit: None,
				}),
			)
			.await
			.unwrap_err(),
		);
		missing(
			told_get(
				Query(ToldQuery::default()),
				State(library.clone()),
				Extension(claims("anna")),
			)
			.await
			.unwrap_err(),
		);
		missing(
			told_post(
				State(library.clone()),
				State(tx.clone()),
				Extension(claims("anna")),
				Json(TellBody {
					b3s: Vec::new(),
					text: "hi".into(),
				}),
			)
			.await
			.unwrap_err(),
		);
		missing(
			told_delete(
				Path("nope".into()),
				State(library.clone()),
				State(tx),
				Extension(claims("anna")),
			)
			.await
			.unwrap_err(),
		);
		missing(
			members(
				State(library.clone()),
				Extension(claims("anna")),
				Json(FiltersBody {
					filters: Vec::new(),
				}),
			)
			.await
			.unwrap_err(),
		);
		missing(
			resolve(
				State(library.clone()),
				Extension(claims("anna")),
				Json(FiltersBody {
					filters: Vec::new(),
				}),
			)
			.await
			.unwrap_err(),
		);
		missing(
			guesses(
				State(library.clone()),
				Extension(claims("anna")),
				Json(GuessesBody { b3s: Vec::new() }),
			)
			.await
			.unwrap_err(),
		);
		missing(
			vocabulary(State(library.clone()), Extension(claims("anna")))
				.await
				.unwrap_err(),
		);
		missing(
			devices(State(library.clone()), Extension(claims("anna")))
				.await
				.unwrap_err(),
		);
		missing(
			marks(
				Query(MarksQuery::default()),
				State(library.clone()),
				Extension(claims("anna")),
			)
			.await
			.unwrap_err(),
		);
		missing(
			colours(
				State(library),
				Extension(claims("anna")),
				Json(ColoursBody {
					ids: Vec::new(),
					places: Vec::new(),
					words: Vec::new(),
				}),
			)
			.await
			.unwrap_err(),
		);

		// …and the one door that needs no store at all: the basis is ten
		// strings in the source, so a box with no librarian still knows
		// where its colours come from.
		assert_eq!(anchors().await.0.as_array().unwrap().len(), 10);
	}

	/// The register, read and written here: a word lands, only its author
	/// may read it back author-scoped, and only its author may take it back.
	#[tokio::test]
	async fn the_told_register_is_readable_and_writable_here() {
		let (_dir, library) = boxed("told");
		let (tx, _rx) = pings();
		let hash = b3("aa").to_string();

		let row = told_post(
			State(library.clone()),
			State(tx.clone()),
			Extension(claims("anna")),
			Json(TellBody {
				b3s: vec![hash.parse().unwrap()],
				text: "the lake house".into(),
			}),
		)
		.await
		.unwrap()
		.0;
		assert_eq!(row["text"], "the lake house");
		assert_eq!(row["by"], "anna");
		let id = row["id"].as_str().unwrap().to_string();

		// Nothing bob owns is bob's to tell about — the door's own refusal.
		let refused = told_post(
			State(library.clone()),
			State(tx.clone()),
			Extension(claims("bob")),
			Json(TellBody {
				b3s: vec![hash.parse().unwrap()],
				text: "mine".into(),
			}),
		)
		.await
		.unwrap_err();
		assert_eq!(refused.0, StatusCode::BAD_REQUEST, "{}", refused.1);

		let asked = |b3: Option<String>, library: &LockedAtomic<Library>| {
			let library = library.clone();
			async move {
				told_get(
					Query(ToldQuery { b3 }),
					State(library),
					Extension(claims("anna")),
				)
				.await
				.unwrap()
				.0
			}
		};
		assert_eq!(asked(Some(hash.clone()), &library).await.len(), 1);
		assert_eq!(asked(None, &library).await.len(), 1, "the table itself");
		assert!(
			asked(Some("not-a-hash".into()), &library).await.is_empty(),
			"what isn't a hash is nothing said"
		);

		// Nobody else may pull it, and what isn't there is a 404.
		let theirs = told_delete(
			Path(id.clone()),
			State(library.clone()),
			State(tx.clone()),
			Extension(claims("bob")),
		)
		.await
		.unwrap_err();
		assert_eq!(theirs.0, StatusCode::FORBIDDEN, "{}", theirs.1);
		let gone = told_delete(
			Path("nope".into()),
			State(library.clone()),
			State(tx.clone()),
			Extension(claims("anna")),
		)
		.await
		.unwrap_err();
		assert_eq!(gone.0, StatusCode::NOT_FOUND, "{}", gone.1);

		let back = told_delete(
			Path(id.clone()),
			State(library.clone()),
			State(tx),
			Extension(claims("anna")),
		)
		.await
		.unwrap()
		.0;
		assert_eq!(back["id"], id, "the answer echoes the row that went");
		assert!(asked(None, &library).await.is_empty(), "taken back");
	}

	/// Search, a rail of filters and the bulk guesses — the reads that used
	/// to be a hop, answered off kurji's own rows: scoped to the asker,
	/// capped at the ceilings lanli's doors keep, and never a model call.
	#[tokio::test]
	async fn the_meaning_doors_answer_from_the_store_here() {
		let (_dir, library) = boxed("reads");
		let (tx, _rx) = pings();

		// Nothing asked is a 400, in the door's own words.
		let nothing = search(
			State(library.clone()),
			Extension(claims("anna")),
			Query(SearchQuery {
				q: "   ".into(),
				limit: None,
			}),
		)
		.await
		.unwrap_err();
		assert_eq!(nothing.0, StatusCode::BAD_REQUEST);
		assert_eq!(nothing.1, "What are you looking for?");

		let found = |user: &str, library: &LockedAtomic<Library>| {
			let library = library.clone();
			let user = user.to_string();
			async move {
				search(
					State(library),
					Extension(claims(&user)),
					Query(SearchQuery {
						q: "lake".into(),
						limit: None,
					}),
				)
				.await
				.unwrap()
				.0
			}
		};
		let hits = found("anna", &library).await;
		assert_eq!(hits.len(), 1, "{hits:?}");
		assert_eq!(hits[0]["media"], "id_a");
		assert!(
			found("bob", &library).await.is_empty(),
			"scoped to the asker"
		);

		// A word a person said reaches the record through the meaning half
		// too — the register and the index, one store.
		let said = told_post(
			State(library.clone()),
			State(tx),
			Extension(claims("anna")),
			Json(TellBody {
				b3s: vec![b3("aa").to_string().parse().unwrap()],
				text: "the lake house".into(),
			}),
		)
		.await
		.unwrap()
		.0;
		assert_eq!(said["text"], "the lake house");
		let text: resolve::Filter =
			serde_json::from_value(json!({ "text": "lake" })).unwrap();
		let rail: resolve::Filter =
			serde_json::from_value(json!({ "label": "camera" })).unwrap();

		let sets = members(
			State(library.clone()),
			Extension(claims("anna")),
			Json(FiltersBody {
				filters: vec![text.clone(), rail],
			}),
		)
		.await
		.unwrap()
		.0;
		let sets = sets["sets"].as_array().unwrap();
		assert_eq!(sets.len(), 2, "one set per filter, in request order");
		assert_eq!(sets[0][0][0], "id_a");
		assert!(sets[0][0][1].as_f64().unwrap() >= 0.6, "{sets:?}");

		let resolved = resolve(
			State(library.clone()),
			Extension(claims("anna")),
			Json(FiltersBody {
				filters: vec![text.clone()],
			}),
		)
		.await
		.unwrap()
		.0;
		assert_eq!(resolved["ids"], json!(["id_a"]));
		assert_eq!(resolved["near_capped"], json!(false));

		// The ceilings are lanli's own, spelled once in that crate.
		let too_many = resolve(
			State(library.clone()),
			Extension(claims("anna")),
			Json(FiltersBody {
				filters: vec![text; MAX_FILTERS + 1],
			}),
		)
		.await
		.unwrap_err();
		assert_eq!(too_many.0, StatusCode::BAD_REQUEST);
		assert!(too_many.1.contains("filters"), "{}", too_many.1);

		let guesses = guesses(
			State(library.clone()),
			Extension(claims("anna")),
			Json(GuessesBody {
				b3s: vec![b3("aa")],
			}),
		)
		.await
		.unwrap()
		.0;
		assert!(guesses.is_object(), "{guesses:?}");

		// The corpus's own words and the machines, off the same store.
		let words = vocabulary(State(library.clone()), Extension(claims("anna")))
			.await
			.unwrap()
			.0;
		assert!(words.is_array(), "{words:?}");
		let machines = devices(State(library.clone()), Extension(claims("anna")))
			.await
			.unwrap()
			.0;
		assert!(machines.is_array(), "{machines:?}");
		let marks = marks(
			Query(MarksQuery::default()),
			State(library.clone()),
			Extension(claims("anna")),
		)
		.await
		.unwrap()
		.0;
		let marks = serde_json::to_value(&marks).unwrap();
		assert!(marks["words"].is_array(), "{marks:?}");
		assert!(marks["colours"].is_array(), "{marks:?}");
		let coloured = colours(
			State(library),
			Extension(claims("anna")),
			Json(ColoursBody {
				ids: Vec::new(),
				places: Vec::new(),
				words: vec!["lake".into()],
			}),
		)
		.await
		.unwrap()
		.0;
		assert!(coloured["words"].is_array(), "{coloured:?}");
	}
}
