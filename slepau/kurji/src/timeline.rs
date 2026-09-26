//! The timeline door: `GET /kurji/timeline` — the caller's media by
//! capture date (the date ladder, `crate::db::taken`), newest first.
//! Authenticated and owner-scoped, both wings (the gallery and the
//! attic — this is a *view for the owner*, not a listing others see).
//!
//! - Default: dated records, `taken.ts` descending. `before` is an
//!   exclusive cursor on the record's **`(ts, id)` pair**, spelled
//!   `<ts>_<id>`; a bare `<ts>` (or a `<ts>` with a blank id) is a cursor
//!   from before the pair and means "start of that second" — the whole
//!   second excluded, the contract the bare timestamp always had. The
//!   reply's `next` is the pair to pass back, `null` at the end.
//! - `undated=true`: the image/video/audio records with no date, in
//!   stable id order. The cursor is the last id — `next` carries it and
//!   `before` takes it back (exclusive), same shape.
//! - `kind=image|video|audio` narrows either mode.
//! - `undated_count` is the undated wing's own number, and `null` on a
//!   dated page — see [`Timeline::undated_count`].
//!
//! An entry's `blake3` is the content hash the attic thumb door
//! (`GET /blob/{hash}/thumb`) takes; `on_display` says the record is
//! curated (in the gallery).

use auth::UserClaims;
use axum::{
	Extension, Json,
	extract::{Query, State},
	http::StatusCode,
};
use common::utils::{LockRecover, LockedAtomic};
use serde::{Deserialize, Serialize};

use crate::db::{DB, Media, MediaId, taken::Taken, view::KindFacet};

/// The default page, and its cap.
const DEFAULT_LIMIT: usize = 200;
const MAX_LIMIT: usize = 1000;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct TimelineQuery {
	limit: Option<usize>,
	/// The cursor: a `taken.ts` (dated) or a media id (undated), both
	/// exclusive — the echo of the last page's `next`. A dated cursor is
	/// `<ts>_<id>`; a bare `<ts>`, or one with a blank id, is read as the
	/// **start of that second** (the whole second excluded), which is what
	/// every cursor handed out before the pair meant.
	before: Option<String>,
	undated: bool,
	kind: Option<TimelineKind>,
}

/// A dated cursor: `(ts, id)` from `<ts>_<id>`, the id absent for a bare
/// `<ts>` (or a blank one) — "start of that second", the whole second
/// excluded. The split is on the first `_`: a timestamp never contains
/// one, so an id's own proquint separator can't be mistaken for it.
fn parse_dated_cursor(s: &str) -> Option<(i64, Option<MediaId>)> {
	fn start(ts: &str) -> Option<(i64, Option<MediaId>)> { Some((ts.parse().ok()?, None)) }
	match s.split_once('_') {
		Some((ts, id)) if !id.is_empty() => {
			Some((ts.parse().ok()?, Some(MediaId::from_quint(id).ok()?)))
		},
		Some((ts, _)) => start(ts),
		None => start(s),
	}
}

/// The coarse kinds a timeline speaks — the words a person means, not
/// the extractors' split (a raster, a raw and a vector are all images).
#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TimelineKind {
	Image,
	Video,
	Audio,
}
impl TimelineKind {
	fn word(self) -> &'static str {
		match self {
			Self::Image => "image",
			Self::Video => "video",
			Self::Audio => "audio",
		}
	}
}

/// The coarse kind of a record, when it's one the timeline speaks —
/// documents and unknowns aren't memories, so they stay out of it.
///
/// The record's kind word is read **once** ([`KindFacet::word_of`], which
/// parses probe, mime and extension) and matched against the three the
/// timeline speaks; asking `KindFacet::matches` three times re-derived
/// the same word three times, and this runs per record on every page.
fn kind_of(media: &Media) -> Option<TimelineKind> {
	use TimelineKind::{Audio, Image, Video};
	let word = KindFacet::word_of(media);
	[Image, Video, Audio].into_iter().find(|k| k.word() == word)
}

#[derive(Serialize, Debug)]
pub struct Entry {
	pub id: MediaId,
	pub name: String,
	pub kind: &'static str,
	pub taken: Option<Taken>,
	/// Full content hash, hex — the attic thumb door's key.
	pub blake3: Option<String>,
	/// In the gallery (curated)?
	pub on_display: bool,
}
impl Entry {
	fn of(media: &Media, kind: TimelineKind) -> Self {
		Self {
			id: media.id,
			name: media.name.clone(),
			kind: kind.word(),
			taken: media.taken,
			blake3: media.meta.b3().map(|b| b.hex()),
			on_display: DB::on_the_counter(media),
		}
	}
}

#[derive(Serialize)]
pub struct Timeline {
	pub entries: Vec<Entry>,
	/// Pass back as `before` for the next page; `null` is the end.
	pub next: serde_json::Value,
	/// The caller's undated image/video/audio records, total — whole, not
	/// this page's worth, and never narrowed by `kind`.
	///
	/// `null` on a dated page. Counting is a pass over everything the
	/// caller owns; a dated page walks the (owner, ts) index and touches
	/// only its own rows, so counting would *be* the cost of the request —
	/// for a number that page doesn't render. The undated wing already
	/// makes that pass, so there the number comes free. Ask
	/// `?undated=true` for it — and read a `null` as "this page didn't
	/// count", never as "none".
	pub undated_count: Option<usize>,
}

pub async fn timeline(
	Query(q): Query<TimelineQuery>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Timeline>, (StatusCode, String)> {
	if user_claims.user == "public" {
		return Err((
			StatusCode::FORBIDDEN,
			"You need to be logged in to see your timeline.".into(),
		));
	}
	let user = user_claims.user.as_str();
	let limit = q.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
	let bad_cursor = |s: &str| {
		(
			StatusCode::BAD_REQUEST,
			format!("'{s}' isn't a cursor this page handed out."),
		)
	};
	let db = db.rlock();

	let mut entries: Vec<Entry> = vec![];
	// Only the undated wing counts, and only because it's already walking
	// what the caller owns — see [`Timeline::undated_count`]
	let mut undated_count = None;
	if q.undated {
		let after = match &q.before {
			Some(s) => Some(MediaId::from_quint(s).map_err(|_| bad_cursor(s))?),
			None => None,
		};
		// One pass, one read lock per record: the undated media records,
		// each with the kind and the sort key already in hand. The sort
		// below then takes no lock at all — it used to take one *per
		// comparison*, so a person's whole library was locked and unlocked
		// `n log n` times to order a page.
		let mut undated: Vec<(MediaId, TimelineKind, LockedAtomic<Media>)> = db
			.owned(user)
			.into_iter()
			.filter_map(|media| {
				let m = media.rlock();
				if m.taken.is_some() {
					return None;
				}
				let (id, kind) = (m.id, kind_of(&m)?);
				drop(m);
				Some((id, kind, media))
			})
			.collect();
		undated_count = Some(undated.len());
		undated.sort_by_key(|(id, ..)| *id);
		// The cursor is a binary search, never a walk to it: the vector is in
		// id order, so the page starts at the first id strictly past the
		// cursor — `O(log n)`, however deep into the list the page sits. (The
		// facts doors' cursor and the socket's view pages take the same
		// shape; a linear skip here was the last one that didn't.)
		let start = after.map_or(0, |a| undated.partition_point(|(id, ..)| *id <= a));
		for (_, kind, media) in &undated[start..] {
			if q.kind.is_some_and(|k| k != *kind) {
				continue;
			}
			entries.push(Entry::of(&media.rlock(), *kind));
			if entries.len() > limit {
				break;
			}
		}
	} else {
		let after = match &q.before {
			Some(s) => Some(parse_dated_cursor(s).ok_or_else(|| bad_cursor(s))?),
			None => None,
		};
		// The (owner, ts) index walks newest-first from the cursor —
		// never a scan of everything the caller owns
		for media in db.dated_desc(user, after) {
			let m = media.rlock();
			let Some(kind) = kind_of(&m) else { continue };
			if q.kind.is_some_and(|k| k != kind) {
				continue;
			}
			entries.push(Entry::of(&m, kind));
			if entries.len() > limit {
				break;
			}
		}
	}
	// One row past the page answers "is there more?"
	let more = entries.len() > limit;
	entries.truncate(limit);
	let next = match (more, entries.last()) {
		(true, Some(last)) if q.undated => serde_json::json!(last.id),
		// The pair, never the bare second: a run of records sharing a `ts`
		// must survive a page boundary inside it
		(true, Some(last)) if last.taken.is_some() => {
			serde_json::json!(format!("{}_{}", last.taken.unwrap().ts, last.id))
		},
		_ => serde_json::Value::Null,
	};
	Ok(Json(Timeline {
		entries,
		next,
		undated_count,
	}))
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, RwLock};

	use serde_json::{Value, json};

	use super::*;
	use crate::db::{
		meta::FileMeta,
		taken::{Confidence, Taken},
	};

	fn user(name: &str) -> UserClaims {
		UserClaims {
			user: name.into(),
			..Default::default()
		}
	}

	/// A record with a chosen kind, counter status and date, owned by
	/// `owner`.
	fn add(
		db: &LockedAtomic<DB>,
		id: u64,
		name: &str,
		owner: &str,
		mime: &str,
		counted: bool,
		ts: Option<i64>,
	) -> MediaId {
		let mut meta = FileMeta::default();
		meta._type = mime.into();
		let media = Media {
			id: id.into(),
			name: name.into(),
			counted,
			meta,
			taken: ts.map(|ts| Taken {
				ts,
				confidence: Confidence::Exif,
			}),
			..Default::default()
		};
		db.wlock().add(media, owner.into());
		id.into()
	}

	async fn ask(db: &LockedAtomic<DB>, as_user: &str, q: TimelineQuery) -> Value {
		let Json(t) = timeline(Query(q), State(db.clone()), Extension(user(as_user)))
			.await
			.unwrap();
		serde_json::to_value(&t).unwrap()
	}

	fn q(v: Value) -> TimelineQuery { serde_json::from_value(v).unwrap() }

	fn names(v: &Value) -> Vec<&str> {
		v["entries"]
			.as_array()
			.unwrap()
			.iter()
			.map(|e| e["name"].as_str().unwrap())
			.collect()
	}

	#[tokio::test]
	async fn the_timeline_pages_newest_first_with_an_exclusive_cursor() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		add(&db, 1, "old", "john", "image/png", false, Some(100));
		add(&db, 2, "mid", "john", "image/png", true, Some(200));
		add(&db, 3, "new", "john", "video/mp4", true, Some(300));
		add(&db, 4, "undated", "john", "image/png", true, None);
		add(&db, 5, "hers", "nina", "image/png", true, Some(400));

		let v = ask(&db, "john", q(json!({"limit": 2}))).await;
		assert_eq!(names(&v), ["new", "mid"], "newest first, any wing");
		assert_eq!(
			v["next"],
			json!(format!("200_{}", MediaId::from(2u64).to_quint())),
			"the cursor is the (ts, id) pair"
		);
		assert_eq!(
			v["undated_count"],
			Value::Null,
			"a dated page rides the index — it doesn't scan to count what it \
			 doesn't render (see the_dated_page_never_pays_for_the_undated_count)"
		);
		// The entry carries what the counter renders from
		let e = &v["entries"][0];
		assert_eq!(e["kind"], "video");
		assert_eq!(e["taken"], json!({"ts": 300, "confidence": "exif"}));
		assert_eq!(e["on_display"], json!(true));
		assert_eq!(e["blake3"], Value::Null);

		// `before` is exclusive: the next page starts strictly below
		let v = ask(&db, "john", q(json!({"limit": 2, "before": "200"}))).await;
		assert_eq!(names(&v), ["old"]);
		assert_eq!(v["next"], Value::Null, "the end says so");
		assert_eq!(
			v["entries"][0]["on_display"],
			json!(false),
			"the attic shows, unmasked — it's the owner looking"
		);

		// Another user sees their own timeline alone
		let v = ask(&db, "nina", q(json!({}))).await;
		assert_eq!(names(&v), ["hers"]);
	}

	/// **A page boundary inside one second loses nothing and repeats
	/// nothing.** `taken` has second resolution, and one told date or one
	/// camera burst can put a whole run of records on the same `ts`; with a
	/// bare-timestamp cursor the page after the boundary excluded the whole
	/// second and silently dropped the rest of the run. The cursor is the
	/// pair — and a bare `ts`, or a `ts` with a blank id, still means "start
	/// of that second", the old contract, to the letter.
	#[tokio::test]
	async fn a_page_boundary_inside_one_second_loses_and_repeats_nothing() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		// Five records on one second, one just below it
		for (id, name) in [(1u64, "a"), (2, "b"), (3, "c"), (4, "d"), (5, "e")] {
			add(&db, id, name, "john", "image/png", true, Some(500));
		}
		add(&db, 6, "older", "john", "image/png", true, Some(400));

		let mut walked: Vec<String> = vec![];
		let mut before: Option<String> = None;
		for _ in 0..10 {
			let mut ask_q = json!({"limit": 2});
			if let Some(b) = &before {
				ask_q["before"] = json!(b);
			}
			let v = ask(&db, "john", q(ask_q)).await;
			walked.extend(names(&v).iter().map(|n| n.to_string()));
			match v["next"].as_str() {
				Some(next) => before = Some(next.to_string()),
				None => break,
			}
		}
		let mut got = walked.clone();
		got.sort();
		let mut want = vec!["a", "b", "c", "d", "e", "older"];
		want.sort();
		assert_eq!(got, want, "no repeats and none lost: {walked:?}");

		// The page resumes *inside* the second, by the pair…
		let v = ask(&db, "john", q(json!({"limit": 2}))).await;
		assert_eq!(
			v["next"],
			json!(format!("500_{}", MediaId::from(4u64).to_quint())),
			"the cursor names the pair, not the last second"
		);
		// …and a bare ts (a caller from before the pair), or a ts with a
		// blank id, still means "start of that second": the whole second out.
		for bare in ["500", "500_"] {
			assert_eq!(
				names(&ask(&db, "john", q(json!({"before": bare}))).await),
				["older"],
				"'{bare}' is the old cursor's meaning"
			);
		}
	}

	#[tokio::test]
	async fn undated_lists_in_stable_id_order_with_its_own_cursor() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		add(&db, 3, "c", "john", "image/png", true, None);
		add(&db, 1, "a", "john", "image/png", true, None);
		add(&db, 2, "b", "john", "audio/mpeg", false, None);
		add(&db, 4, "dated", "john", "image/png", true, Some(100));
		// Not a media kind: a pdf isn't a memory, the timeline skips it
		add(&db, 5, "doc", "john", "application/pdf", true, None);

		let v = ask(&db, "john", q(json!({"undated": true, "limit": 2}))).await;
		assert_eq!(names(&v), ["a", "b"], "stable id order");
		assert_eq!(v["undated_count"], json!(3), "media kinds only");
		let cursor = v["next"].as_str().expect("an id cursor").to_string();

		let v = ask(
			&db,
			"john",
			q(json!({"undated": true, "limit": 2, "before": cursor})),
		)
		.await;
		assert_eq!(names(&v), ["c"], "resumes just past the cursor");
		assert_eq!(v["next"], Value::Null);
	}

	/// **The cursor lands between the ids, at every edge.** The undated
	/// page resumes strictly past its cursor — found by binary search on a
	/// vector already in id order, so a page deep in a big library costs
	/// its own size and a `log n`, not a walk over everything before it.
	/// The edges are the whole behaviour: a cursor *on* an id hands back
	/// what follows it and never that id again, one below everything hands
	/// back everything, and one past the end is an honest empty page, not a
	/// wrap to the top. The count is the library's throughout — a cursor
	/// pages, it never narrows.
	#[tokio::test]
	async fn an_undated_cursor_at_every_boundary_resumes_just_past_it() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		add(&db, 10, "a", "john", "image/png", true, None);
		add(&db, 20, "b", "john", "image/png", true, None);
		add(&db, 30, "c", "john", "image/png", true, None);
		let at = |id: u64| -> Value {
			let id: MediaId = id.into();
			json!({"undated": true, "before": id.to_quint()})
		};

		// On an id: what follows it, forward, and never it again
		let v = ask(&db, "john", q(at(20))).await;
		assert_eq!(names(&v), ["c"], "exclusive, and forward");
		assert_eq!(v["undated_count"], json!(3), "a cursor never narrows it");

		// On the last id: empty, not a wrap to the top
		let v = ask(&db, "john", q(at(30))).await;
		assert!(names(&v).is_empty(), "the end says so with an empty page");
		assert_eq!(v["next"], Value::Null);

		// Below every id: the whole list
		let v = ask(&db, "john", q(at(1))).await;
		assert_eq!(names(&v), ["a", "b", "c"]);

		// Past every id — one nobody holds: still empty, never everything
		let v = ask(&db, "john", q(at(99))).await;
		assert!(names(&v).is_empty());
		assert_eq!(v["next"], Value::Null);
		assert_eq!(v["undated_count"], json!(3));
	}

	/// **The count belongs to the wing that renders it.** Counting the
	/// undated is a pass over everything the caller owns; the dated page
	/// walks the (owner, ts) index and touches only its own rows, so
	/// counting there would be the entire cost of the request — for a
	/// number that page never shows. It answers `null` and stays O(page).
	/// The undated wing walks what you own anyway, so its number is whole:
	/// not the page's length, and not narrowed by `kind`.
	#[tokio::test]
	async fn the_dated_page_never_pays_for_the_undated_count() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		add(&db, 1, "dated a", "john", "image/png", true, Some(100));
		add(&db, 2, "dated b", "john", "image/png", true, Some(200));
		add(&db, 3, "loose pic", "john", "image/png", true, None);
		add(&db, 4, "loose clip", "john", "video/mp4", true, None);
		add(&db, 5, "loose song", "john", "audio/mpeg", true, None);
		// Not a memory: never counted, either wing
		add(&db, 6, "loose doc", "john", "application/pdf", true, None);
		add(&db, 7, "hers", "nina", "image/png", true, None);

		// Every shape of dated ask: no number, so no scan
		for ask_q in [
			json!({}),
			json!({"limit": 1}),
			json!({"before": "200"}),
			json!({"kind": "image"}),
		] {
			let v = ask(&db, "john", q(ask_q.clone())).await;
			assert_eq!(v["undated_count"], Value::Null, "dated ask {ask_q}");
		}

		// The undated wing carries it, whole — a one-row page still says 3
		let v = ask(&db, "john", q(json!({"undated": true, "limit": 1}))).await;
		assert_eq!(names(&v), ["loose pic"]);
		assert_eq!(v["undated_count"], json!(3), "the total, not the page");

		// …and `kind` narrows the page, never the number
		let v = ask(
			&db,
			"john",
			q(json!({"undated": true, "kind": "image", "limit": 1})),
		)
		.await;
		assert_eq!(names(&v), ["loose pic"]);
		assert_eq!(v["undated_count"], json!(3), "yours, not this kind's");

		// It's the caller's own count, like everything else here
		let v = ask(&db, "nina", q(json!({"undated": true}))).await;
		assert_eq!(v["undated_count"], json!(1));
	}

	#[tokio::test]
	async fn kind_narrows_and_the_logged_out_are_refused() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		add(&db, 1, "pic", "john", "image/png", true, Some(100));
		add(&db, 2, "clip", "john", "video/mp4", true, Some(200));

		let v = ask(&db, "john", q(json!({"kind": "image"}))).await;
		assert_eq!(names(&v), ["pic"]);

		let err = timeline(
			Query(TimelineQuery::default()),
			State(db.clone()),
			Extension(user("public")),
		)
		.await
		.map(|_| ())
		.unwrap_err();
		assert_eq!(err.0, StatusCode::FORBIDDEN);

		// A cursor that isn't one is a request error, not a panic
		let err = timeline(
			Query(q(json!({"before": "not-a-ts"}))),
			State(db.clone()),
			Extension(user("john")),
		)
		.await
		.map(|_| ())
		.unwrap_err();
		assert_eq!(err.0, StatusCode::BAD_REQUEST);
	}
}
