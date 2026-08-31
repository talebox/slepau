//! The timeline door: `GET /media/timeline` — the caller's media by
//! capture date (the date ladder, `crate::db::taken`), newest first.
//! Authenticated and owner-scoped, both wings (the gallery and the
//! attic — this is a *view for the owner*, not a listing others see).
//!
//! - Default: dated records, `taken.ts` descending. `before` is an
//!   exclusive timestamp cursor; the reply's `next` is the timestamp to
//!   pass back, `null` at the end.
//! - `undated=true`: the image/video/audio records with no date, in
//!   stable id order. The cursor is the last id — `next` carries it and
//!   `before` takes it back (exclusive), same shape.
//! - `kind=image|video|audio` narrows either mode.
//!
//! An entry's `blake3` is the content hash the attic thumb door
//! (`GET /blob/{hash}/thumb`) takes; `on_display` says the record is
//! curated (in the gallery).

use auth::UserClaims;
use axum::{Extension, Json, extract::Query, http::StatusCode};
use common::utils::LockedAtomic;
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
	/// exclusive — the echo of the last page's `next`.
	before: Option<String>,
	undated: bool,
	kind: Option<TimelineKind>,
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
fn kind_of(media: &Media) -> Option<TimelineKind> {
	if KindFacet::Image.matches(media) {
		Some(TimelineKind::Image)
	} else if KindFacet::Video.matches(media) {
		Some(TimelineKind::Video)
	} else if KindFacet::Audio.matches(media) {
		Some(TimelineKind::Audio)
	} else {
		None
	}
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
			on_display: media.tier.is_curated(),
		}
	}
}

#[derive(Serialize)]
pub struct Timeline {
	pub entries: Vec<Entry>,
	/// Pass back as `before` for the next page; `null` is the end.
	pub next: serde_json::Value,
	/// The caller's undated image/video/audio records, total.
	pub undated_count: usize,
}

pub async fn timeline(
	Query(q): Query<TimelineQuery>,
	Extension(db): Extension<LockedAtomic<DB>>,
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
	let db = db.read().unwrap();

	// Cheap: one pass over what the caller owns
	let undated_count = db
		.owned(user)
		.iter()
		.filter(|m| {
			let m = m.read().unwrap();
			m.taken.is_none() && kind_of(&m).is_some()
		})
		.count();

	let mut entries: Vec<Entry> = vec![];
	if q.undated {
		let after = match &q.before {
			Some(s) => Some(MediaId::from_quint(s).map_err(|_| bad_cursor(s))?),
			None => None,
		};
		let mut owned = db.owned(user);
		owned.sort_by_key(|m| m.read().unwrap().id);
		for media in owned {
			let m = media.read().unwrap();
			if m.taken.is_some() || after.is_some_and(|a| m.id <= a) {
				continue;
			}
			let Some(kind) = kind_of(&m) else { continue };
			if q.kind.is_some_and(|k| k != kind) {
				continue;
			}
			entries.push(Entry::of(&m, kind));
			if entries.len() > limit {
				break;
			}
		}
	} else {
		let before = match &q.before {
			Some(s) => Some(s.parse::<i64>().map_err(|_| bad_cursor(s))?),
			None => None,
		};
		// The (owner, ts) index walks newest-first from the cursor —
		// never a scan of everything the caller owns
		for media in db.dated_desc(user, before) {
			let m = media.read().unwrap();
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
		(true, Some(last)) => serde_json::json!(last.taken.unwrap().ts),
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
		Tier,
		meta::FileMeta,
		taken::{Confidence, Taken},
	};

	fn user(name: &str) -> UserClaims {
		UserClaims {
			user: name.into(),
			..Default::default()
		}
	}

	/// A record with a chosen kind, tier and date, owned by `owner`.
	fn add(
		db: &LockedAtomic<DB>,
		id: u64,
		name: &str,
		owner: &str,
		mime: &str,
		tier: Tier,
		ts: Option<i64>,
	) -> MediaId {
		let mut meta = FileMeta::default();
		meta._type = mime.into();
		let media = Media {
			id: id.into(),
			name: name.into(),
			tier,
			meta,
			taken: ts.map(|ts| Taken {
				ts,
				confidence: Confidence::Exif,
			}),
			..Default::default()
		};
		db.write().unwrap().add(media, owner.into());
		id.into()
	}

	async fn ask(db: &LockedAtomic<DB>, as_user: &str, q: TimelineQuery) -> Value {
		let Json(t) = timeline(Query(q), Extension(db.clone()), Extension(user(as_user)))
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
		let curated = Tier::Curated { shared: false };
		add(&db, 1, "old", "john", "image/png", Tier::Kept, Some(100));
		add(&db, 2, "mid", "john", "image/png", curated, Some(200));
		add(&db, 3, "new", "john", "video/mp4", curated, Some(300));
		add(&db, 4, "undated", "john", "image/png", curated, None);
		add(&db, 5, "hers", "nina", "image/png", curated, Some(400));

		let v = ask(&db, "john", q(json!({"limit": 2}))).await;
		assert_eq!(names(&v), ["new", "mid"], "newest first, any wing");
		assert_eq!(v["next"], json!(200), "the cursor is the last ts");
		assert_eq!(v["undated_count"], json!(1));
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

	#[tokio::test]
	async fn undated_lists_in_stable_id_order_with_its_own_cursor() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let curated = Tier::Curated { shared: false };
		add(&db, 3, "c", "john", "image/png", curated, None);
		add(&db, 1, "a", "john", "image/png", curated, None);
		add(&db, 2, "b", "john", "audio/mpeg", Tier::Kept, None);
		add(&db, 4, "dated", "john", "image/png", curated, Some(100));
		// Not a media kind: a pdf isn't a memory, the timeline skips it
		add(&db, 5, "doc", "john", "application/pdf", curated, None);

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

	#[tokio::test]
	async fn kind_narrows_and_the_logged_out_are_refused() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let curated = Tier::Curated { shared: false };
		add(&db, 1, "pic", "john", "image/png", curated, Some(100));
		add(&db, 2, "clip", "john", "video/mp4", curated, Some(200));

		let v = ask(&db, "john", q(json!({"kind": "image"}))).await;
		assert_eq!(names(&v), ["pic"]);

		let err = timeline(
			Query(TimelineQuery::default()),
			Extension(db.clone()),
			Extension(user("public")),
		)
		.await
		.map(|_| ())
		.unwrap_err();
		assert_eq!(err.0, StatusCode::FORBIDDEN);

		// A cursor that isn't one is a request error, not a panic
		let err = timeline(
			Query(q(json!({"before": "not-a-ts"}))),
			Extension(db.clone()),
			Extension(user("john")),
		)
		.await
		.map(|_| ())
		.unwrap_err();
		assert_eq!(err.0, StatusCode::BAD_REQUEST);
	}
}
