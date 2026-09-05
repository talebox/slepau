//! The librarian's read door (`docs/lanli.md`, ask #1).
//!
//! lanli builds its index with a read-everything account, and the skeleton
//! of that account exists today: the `lanli:read` capability
//! ([`auth::CAP_LANLI_READ`]) riding `UserClaims`, and — the interim —
//! lanli proving itself with a service token (`auth::service::mint
//! ("lanli")`), which this box's own key signed. Both spell the same
//! grant, all of it read-only:
//!
//! - `GET /facts?after=&limit=` — the facts feed ([`crate::db::facts`]).
//!   Librarian only: it carries *every* owner's records, so a plain
//!   member is refused — per-user scoping is lanli's job at query time.
//! - the tree walk (`/tree/…`, [`crate::attic`]) — the librarian reads it
//!   beside logged-in members.
//! - `GET /librarian/blob/{hash}?max=` — the byte lease ([`blob_lease`],
//!   docs/lanli.md tier 3): bytes for the librarian, size-capped by the
//!   caller's own `max` (over it, a polite 413), trivial single ranges
//!   honored. The user-facing `/blob/{hash}` stays owners-only — this is
//!   a separate, service-gated door, and every byte it moves is logged
//!   (`lanli_bytes`).
//! - `GET /librarian/thumb/{hash}?max=` — the look ([`thumb_lease`]): a
//!   **jpeg** rendition of the image behind a full blake3, built on
//!   demand through the planner and cached as a version. Same gate, same
//!   log line. Jpeg on purpose — the model server's image loader can't
//!   decode webp and hallucinates over it in silence. Kinds with no
//!   picture (audio, documents) answer 415.
//! - `/stream` — the librarian holds a client socket for resource pings
//!   (the wire's first fanout customer), beside logged-in members.
//!
//! What there is **not**: a write. lanli never touches media's DB or tree
//! — proposals, when they land (M5), are accepted by a human with the
//! human's token.

use auth::UserClaims;
use axum::{
	Extension, Json,
	extract::{Path, Query, Request},
	http::{HeaderMap, HeaderValue, header},
	middleware::Next,
	response::Response,
};
use axum_extra::{TypedHeader, headers};
use common::{
	client_ip::ClientIp,
	utils::{DbError, LockedAtomic},
	vreji::log_actor_id_bytes,
};
use hyper::StatusCode;
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::db::{
	DB, blobs as store,
	facts::FactsPage,
	meta::BlobHash,
	probe::SourceKind,
	task::Task,
	version::{VersionPath, VersionReference, VersionString},
};

/// The one name the interim service token may carry.
pub const LIBRARIAN: &str = "lanli";

/// Does this request read as the librarian — a token with `lanli:read`
/// (admins short-circuit, like every cap), or the lanli service token?
pub fn is_librarian(user_claims: &UserClaims, headers: &HeaderMap) -> bool {
	user_claims.can(auth::CAP_LANLI_READ)
		|| auth::service::from_headers(headers).as_deref() == Some(LIBRARIAN)
}

/// The refusal, one voice: this door is the librarian's.
fn librarian_only(
	user_claims: &UserClaims,
	headers: &HeaderMap,
) -> Result<(), (StatusCode, String)> {
	if is_librarian(user_claims, headers) {
		return Ok(());
	}
	Err((
		StatusCode::FORBIDDEN,
		"This door is the librarian's.".into(),
	))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct FactsQuery {
	/// The last `b3` of the previous page — resume just past it.
	after: String,
	limit: Option<usize>,
}

/// `GET /facts` — one page of every record's facts, by hash.
pub async fn facts(
	Query(query): Query<FactsQuery>,
	headers: HeaderMap,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<FactsPage>, (StatusCode, String)> {
	librarian_only(&user_claims, &headers)?;
	let limit = query.limit.unwrap_or(crate::db::facts::MAX_PAGE);
	Ok(Json(db.read().unwrap().facts_page(&query.after, limit)))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct LeaseQuery {
	/// The most bytes the caller will take whole — anything bigger is a
	/// polite 413, so lanli's budget is enforced here, not hoped for.
	max: Option<u64>,
}

/// `GET /librarian/blob/{hash}?max=` — the byte lease (docs/lanli.md,
/// tier 3): the bytes behind a full blake3, for the librarian only.
///
/// Separate from the user-facing `/blob/{hash}` on purpose — that one
/// stays owners-only; this one answers the service token holding
/// `lanli:read` (the same gate the facts feed admits) and refuses everyone
/// else, user tokens included. Size-capped by `max`, trivial single ranges
/// honored, every byte logged to vreji as `lanli_bytes`.
pub async fn blob_lease(
	Path(hash): Path<String>,
	Query(query): Query<LeaseQuery>,
	range: Option<TypedHeader<headers::Range>>,
	ip: ClientIp,
	headers_in: HeaderMap,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Response, (StatusCode, String)> {
	librarian_only(&user_claims, &headers_in)?;
	let b3: BlobHash = hash.parse().map_err(|_| {
		(
			StatusCode::BAD_REQUEST,
			"Send the file's blake3 — 64 hex characters.".into(),
		)
	})?;
	let file = tokio::fs::File::open(store::path(&b3))
		.await
		.map_err(|_| (StatusCode::NOT_FOUND, "Nothing there.".to_string()))?;
	let file_size = file
		.metadata()
		.await
		.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Couldn't read the file: {e}"),
			)
		})?
		.len();
	if let Some(max) = query.max
		&& file_size > max
	{
		return Err((
			StatusCode::PAYLOAD_TOO_LARGE,
			format!(
				"That's {file_size} bytes — more than your {max}. Ask for a slice, or raise the cap."
			),
		));
	}

	// The record behind the content, when there is one — for the log line
	let media_id = {
		let db = db.read().unwrap();
		db.get_by_hash(&b3)
			.map(|m| m.read().unwrap().id.inner())
			.unwrap_or(0)
	};

	let mut headers = HeaderMap::new();
	headers.insert(
		header::CONTENT_TYPE,
		HeaderValue::from_static("application/octet-stream"),
	);
	crate::attic::stream_blob(
		file,
		file_size,
		range.map(|TypedHeader(r)| r),
		headers,
		|bytes| log_actor_id_bytes("lanli_bytes", ip.0, LIBRARIAN, media_id, bytes),
	)
	.await
}

/// The look's default side, and the most it will ever be.
const THUMB_MAX: u32 = 800;
const THUMB_CAP: u32 = 1600;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ThumbQuery {
	/// The longest side, in pixels: `max=<px>` (default 800, capped at
	/// 1600). Bounds the area like the gallery's own keys do.
	max: Option<u32>,
}

/// The version key behind a look: a jpeg, bounded by `max`² pixels — the
/// gallery's own grammar (`max=500_2`), in the one format the model can
/// read. Video grabs the `ss=1` frame the curated poster uses. `None` is
/// "this kind has no picture".
pub(crate) fn thumb_key(kind: SourceKind, max: Option<u32>) -> Option<VersionString> {
	let max = max.unwrap_or(THUMB_MAX).clamp(1, THUMB_CAP);
	match kind {
		SourceKind::Raster | SourceKind::Raw | SourceKind::Vector => {
			Some(format!("max={max}_2&type=image/jpeg").as_str().into())
		},
		SourceKind::Video => {
			Some(format!("max={max}_2&ss=1&type=image/jpeg").as_str().into())
		},
		_ => None,
	}
}

/// `GET /librarian/thumb/{hash}?max=` — the look: a jpeg of the image
/// behind a full blake3, for the librarian only (the byte lease's gate).
///
/// Built through the planner like the attic's thumbs ([`crate::attic::
/// thumb`]) — on demand, at a viewer's priority, cached as a version under
/// the record's own cap — so a `kept` record answers as readily as a
/// curated one: the librarian may look at the attic. Never webp: the
/// model server's image loader can't decode it and hallucinates over it
/// in silence, so what leaves here is jpeg (or the png a build settled
/// on), checked at the door. Kinds with no picture, and builds that
/// couldn't make one, answer 415 — one line, no glyph to fall back to.
pub async fn thumb_lease(
	Path(hash): Path<String>,
	Query(query): Query<ThumbQuery>,
	ip: ClientIp,
	headers_in: HeaderMap,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(task_tx): Extension<tokio::sync::mpsc::Sender<Task>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Response, (StatusCode, String)> {
	librarian_only(&user_claims, &headers_in)?;
	let b3: BlobHash = hash.parse().map_err(|_| {
		(
			StatusCode::BAD_REQUEST,
			"Send the file's blake3 — 64 hex characters.".into(),
		)
	})?;
	let nothing = || (StatusCode::NOT_FOUND, "Nothing there.".to_string());

	// The record behind the content, and what kind of thing it is: the
	// probe when the sweep has been by, the mime otherwise
	let (media_id, kind, mime) = {
		let db = db.read().unwrap();
		let Some(media) = db.get_by_hash(&b3) else {
			return Err(nothing());
		};
		let m = media.read().unwrap();
		let kind = m
			.meta
			.probe
			.as_ref()
			.map(|p| p.kind)
			.unwrap_or_else(|| SourceKind::from_mime(&m.meta._type));
		(m.id, kind, m.meta._type.clone())
	};
	let no_picture = |why: String| (StatusCode::UNSUPPORTED_MEDIA_TYPE, why);
	let Some(version) = thumb_key(kind, query.max) else {
		return Err(no_picture(format!("No picture to make of {mime}.")));
	};

	let _ref = VersionReference::from((media_id, version));
	let could_not = || no_picture("Couldn't make a picture of that one.".into());
	// Bound first so the read guard drops before any await (media_get's rule)
	let resolved = db.read().unwrap().version_path(_ref.clone());
	let path = match resolved {
		VersionPath::Ready(path) => path,
		VersionPath::Failed(_) => return Err(could_not()),
		VersionPath::Queue(_ref) => {
			let (sender, receiver) = tokio::sync::oneshot::channel();
			let queued = task_tx
				.send(Task::from((10, _ref.clone(), sender)))
				.await
				.is_ok();
			if !queued || !matches!(receiver.await, Ok(Ok(()))) {
				return Err(could_not());
			}
			// The file the build just wrote is the answer. Asked again, the
			// planner may now call it something else — a record probed on
			// its first build re-plans against measured dims, and a tiny
			// source whose jpeg came out heavier was handed its own bytes
			// back — and a re-plan can queue a second, redundant build.
			let built = _ref.path_out();
			if built.exists() {
				built
			} else {
				match db.read().unwrap().version_path(_ref) {
					VersionPath::Ready(path) => path,
					_ => return Err(could_not()),
				}
			}
		},
	};

	let mut file = tokio::fs::File::open(&path).await.map_err(|_| nothing())?;
	let file_size = file
		.metadata()
		.await
		.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Couldn't read the file: {e}"),
			)
		})?
		.len();
	// Artifacts are bare hashes on disk, and a small jpeg original stands
	// for its own look — sniff what's really there, and hold the promise:
	// jpeg or png leave, nothing else does
	let mut buf = [0u8; 64];
	let sniffed = file
		.read(&mut buf)
		.await
		.ok()
		.and_then(|_| infer::get(&buf))
		.map(|t| t.mime_type())
		.filter(|t| matches!(*t, "image/jpeg" | "image/png"));
	let Some(content_type) = sniffed else {
		return Err(no_picture(
			"Couldn't make a picture the model can read of that one.".into(),
		));
	};
	file.rewind().await.map_err(|e| {
		(
			StatusCode::INTERNAL_SERVER_ERROR,
			format!("Couldn't read the file: {e}"),
		)
	})?;
	let mut headers = HeaderMap::new();
	headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
	crate::attic::stream_blob(file, file_size, None, headers, |bytes| {
		log_actor_id_bytes("lanli_bytes", ip.0, LIBRARIAN, media_id.inner(), bytes)
	})
	.await
}

/// `/stream`'s gate: a logged-in member (the app), or the librarian.
///
/// A service token is `public` to [`auth::validate::authenticate`] by
/// design (audience mismatch), so the librarian arrives here as `public`;
/// when its token verifies, the claims are rewritten to say who is
/// actually listening — the socket's user is `lanli`, which receives
/// unscoped pings and owns nothing.
pub async fn stream_auth(mut req: Request, next: Next) -> Result<Response, DbError> {
	let logged_in = req
		.extensions()
		.get::<UserClaims>()
		.is_some_and(|c| c.user != "public");
	if logged_in {
		return Ok(next.run(req).await);
	}
	if auth::service::from_headers(req.headers()).as_deref() == Some(LIBRARIAN) {
		req.extensions_mut().insert(UserClaims {
			user: LIBRARIAN.into(),
			caps: [auth::CAP_LANLI_READ.to_string()].into(),
			..Default::default()
		});
		return Ok(next.run(req).await);
	}
	Err(DbError::AuthError)
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, RwLock};

	use super::*;

	// The *service token* half of the gate needs the box's PASETO keys and
	// is proven where they exist: auth's own `service` tests (only lanli's
	// name passes `from_headers`) and the talebox `lanli::` it-suite (the
	// real librarian against real doors). Here: the cap half, and the
	// refusals — which never dereference a key.

	fn member(user: &str) -> UserClaims {
		UserClaims {
			user: user.into(),
			..Default::default()
		}
	}

	#[test]
	fn the_librarian_is_a_cap_and_a_stranger_is_not() {
		crate::test_env::init();
		// A plain member is not the librarian, garbage bearer or not
		assert!(!is_librarian(&member("anna"), &HeaderMap::new()));
		let mut garbage = HeaderMap::new();
		garbage.insert(
			hyper::header::AUTHORIZATION,
			"Bearer not.a.token".parse().unwrap(),
		);
		assert!(!is_librarian(&member("anna"), &garbage));
		// The cap says yes, and admins short-circuit like everywhere
		let mut capped = member("watcher");
		capped.caps = [auth::CAP_LANLI_READ.to_string()].into();
		assert!(is_librarian(&capped, &HeaderMap::new()));
		let mut admin = member("boss");
		admin.admin = true;
		assert!(is_librarian(&admin, &HeaderMap::new()));
	}

	#[tokio::test]
	async fn the_facts_door_is_librarian_only() {
		crate::test_env::init();
		let mut db = DB::default();
		let meta = crate::db::meta::FileMeta::from(&b"facts feed".to_vec());
		let hex = meta.b3().unwrap().hex();
		db.add(
			crate::db::Media {
				id: db.new_id(),
				name: "box.bin".into(),
				tier: crate::db::Tier::Kept,
				meta,
				..Default::default()
			},
			"anna".into(),
		);
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(db));

		// A member is refused: the feed carries every owner's records
		let refused = facts(
			Query(FactsQuery::default()),
			HeaderMap::new(),
			Extension(db.clone()),
			Extension(member("anna")),
		)
		.await;
		assert!(refused.is_err());

		// The cap reads everything, owners included — same grant the
		// service token spells
		let mut librarian = member("lanli");
		librarian.caps = [auth::CAP_LANLI_READ.to_string()].into();
		let page = facts(
			Query(FactsQuery::default()),
			HeaderMap::new(),
			Extension(db.clone()),
			Extension(librarian),
		)
		.await
		.unwrap();
		assert_eq!(page.0.rows.len(), 1);
		assert_eq!(page.0.rows[0].b3, hex);
		assert_eq!(page.0.rows[0].owners, ["anna".to_string()].into());
	}

	fn test_ip() -> ClientIp {
		ClientIp(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST))
	}

	/// Lands `data` in the blob store directly, like a finished ingest.
	fn land(data: &[u8]) -> BlobHash {
		let b3 = BlobHash::from(blake3::hash(data));
		let temp = std::path::Path::new(media::MEDIA_FOLDER.as_str())
			.join(format!("{}.part", b3.hex()));
		std::fs::create_dir_all(temp.parent().unwrap()).unwrap();
		std::fs::write(&temp, data).unwrap();
		store::land(&temp, &b3).unwrap();
		b3
	}

	async fn lease(
		db: &LockedAtomic<DB>,
		claims: UserClaims,
		hash: &str,
		max: Option<u64>,
		range: Option<headers::Range>,
	) -> Result<Response, (StatusCode, String)> {
		blob_lease(
			Path(hash.to_string()),
			Query(LeaseQuery { max }),
			range.map(TypedHeader),
			test_ip(),
			HeaderMap::new(),
			Extension(db.clone()),
			Extension(claims),
		)
		.await
	}

	async fn body_of(r: Response) -> Vec<u8> {
		axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap()
			.to_vec()
	}

	#[tokio::test]
	async fn the_byte_lease_is_service_gated_and_capped() {
		crate::test_env::init();
		crate::test_env::log_db();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let data = b"the librarian reads, budgeted";
		let b3 = land(data);

		// A user token — even a logged-in member's — is refused: this door
		// is the librarian's, and the user-facing /blob stays owners-only
		let err = lease(&db, member("anna"), &b3.hex(), None, None)
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::FORBIDDEN);

		let mut librarian = member("lanli");
		librarian.caps = [auth::CAP_LANLI_READ.to_string()].into();

		// Over the cap: a polite 413, nothing moves
		let err = lease(&db, librarian.clone(), &b3.hex(), Some(8), None)
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::PAYLOAD_TOO_LARGE);

		// Under it: the bytes, whole
		let r = lease(&db, librarian.clone(), &b3.hex(), Some(1024), None)
			.await
			.unwrap();
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(body_of(r).await, data.to_vec());

		// A trivial range moves a slice
		let r = lease(
			&db,
			librarian.clone(),
			&b3.hex(),
			None,
			Some(headers::Range::bytes(4..13).unwrap()),
		)
		.await
		.unwrap();
		assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
		assert_eq!(body_of(r).await, data[4..13].to_vec());

		// Content that was never anchored is nothing, not an error dump
		let ghost = BlobHash::from(blake3::hash(b"never here"));
		let err = lease(&db, librarian, &ghost.hex(), None, None)
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::NOT_FOUND);
	}

	/// Lands `data` and gives it a `kept` record — an attic file, the way
	/// an ingest leaves one.
	fn kept(db: &LockedAtomic<DB>, data: &[u8]) -> BlobHash {
		let b3 = land(data);
		let id = db.read().unwrap().new_id();
		let mut meta = crate::db::meta::FileMeta::from(&data.to_vec());
		meta.set_b3(b3);
		db.write().unwrap().add(
			crate::db::Media {
				id,
				tier: crate::db::Tier::Kept,
				meta,
				..Default::default()
			},
			"anna".into(),
		);
		b3
	}

	/// A real png of noise — big enough that a jpeg of it is the smaller
	/// file, so the converter's "never heavier than the source" backstop
	/// doesn't hand the original back and the look is a real re-encode.
	fn png_bytes() -> Vec<u8> {
		let mut seed = 0x2545_F491u32;
		let mut noise = || {
			seed ^= seed << 13;
			seed ^= seed >> 17;
			seed ^= seed << 5;
			seed as u8
		};
		let img = image::ImageBuffer::from_fn(256, 256, |_, _| {
			image::Rgb([noise(), noise(), noise()])
		});
		let mut bytes = std::io::Cursor::new(Vec::new());
		img.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
		bytes.into_inner()
	}

	/// A conversion service on this db — the look's build runs there.
	fn service(
		db: &LockedAtomic<DB>,
	) -> (
		tokio::sync::mpsc::Sender<Task>,
		tokio::sync::watch::Sender<()>,
	) {
		let (task_tx, task_rx) = tokio::sync::mpsc::channel(64);
		let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(());
		let (resource_tx, _) = tokio::sync::broadcast::channel(16);
		tokio::spawn(crate::db::task::conversion_service(
			db.clone(),
			shutdown_rx,
			resource_tx,
			task_rx,
		));
		(task_tx, shutdown_tx)
	}

	async fn look(
		db: &LockedAtomic<DB>,
		task_tx: &tokio::sync::mpsc::Sender<Task>,
		claims: UserClaims,
		hash: &str,
		max: Option<u32>,
	) -> Result<Response, (StatusCode, String)> {
		thumb_lease(
			Path(hash.to_string()),
			Query(ThumbQuery { max }),
			test_ip(),
			HeaderMap::new(),
			Extension(db.clone()),
			Extension(task_tx.clone()),
			Extension(claims),
		)
		.await
	}

	/// The look: a jpeg of an attic image, built on the first ask and
	/// cached for the next, for the librarian alone — and 415 for what has
	/// no picture, 404 for what was never here.
	#[tokio::test]
	async fn the_look_is_a_jpeg_for_the_librarian_only() {
		crate::test_env::init();
		crate::test_env::log_db();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let photo = kept(&db, &png_bytes());
		let words = kept(&db, b"a shopping list, not a photo");
		let (task_tx, _shutdown) = service(&db);

		// A member — the record's own owner, even — is refused: this door
		// is the librarian's
		let err = look(&db, &task_tx, member("anna"), &photo.hex(), None)
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::FORBIDDEN);

		let mut librarian = member("lanli");
		librarian.caps = [auth::CAP_LANLI_READ.to_string()].into();

		// Words have no picture: one line, and nothing queued
		let err = look(&db, &task_tx, librarian.clone(), &words.hex(), None)
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::UNSUPPORTED_MEDIA_TYPE);
		assert_eq!(db.read().unwrap().tasks_len(), 0);

		// A kept png: built on demand, and what leaves is a jpeg — never
		// the webp the gallery's own thumbs are
		let r = look(&db, &task_tx, librarian.clone(), &photo.hex(), Some(200))
			.await
			.unwrap();
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(r.headers().get(header::CONTENT_TYPE).unwrap(), "image/jpeg");
		let body = body_of(r).await;
		assert_eq!(&body[..2], &[0xFF, 0xD8], "a jpeg starts with its marker");

		// Cached: the second ask is a plain read
		let r = look(&db, &task_tx, librarian.clone(), &photo.hex(), Some(200))
			.await
			.unwrap();
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(
			db.read().unwrap().tasks_len(),
			0,
			"a cache hit schedules nothing"
		);

		// A tiny png whose jpeg would be the heavier file: the converter
		// hands its own bytes back, and png is a picture the model reads —
		// answered on the first ask, not after a second build
		let mut bytes = std::io::Cursor::new(Vec::new());
		image::ImageBuffer::from_pixel(64, 32, image::Rgb([10u8, 200, 40]))
			.write_to(&mut bytes, image::ImageFormat::Png)
			.unwrap();
		let tiny = kept(&db, &bytes.into_inner());
		let r = look(&db, &task_tx, librarian.clone(), &tiny.hex(), None)
			.await
			.unwrap();
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(r.headers().get(header::CONTENT_TYPE).unwrap(), "image/png");

		// What was never here is nothing
		let ghost = BlobHash::from(blake3::hash(b"never a photo"));
		let err = look(&db, &task_tx, librarian, &ghost.hex(), None)
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::NOT_FOUND);
	}

	/// The keys a look rides: jpeg always, the side defaulted and capped,
	/// the poster's `ss=1` for video, and none for kinds with no picture.
	#[test]
	fn looks_speak_jpeg_and_bound_their_side() {
		use SourceKind::*;
		for kind in [Raster, Raw, Vector] {
			assert_eq!(
				thumb_key(kind, None),
				Some("max=800_2&type=image/jpeg".into()),
				"{kind:?} defaults to 800"
			);
		}
		assert_eq!(
			thumb_key(Raster, Some(5000)),
			Some("max=1600_2&type=image/jpeg".into()),
			"the cap holds"
		);
		assert_eq!(
			thumb_key(Video, Some(400)),
			Some("max=400_2&ss=1&type=image/jpeg".into()),
			"video skips the routinely-black frame 0"
		);
		for kind in [Audio, Document, Unknown] {
			assert_eq!(thumb_key(kind, None), None, "{kind:?} has no picture");
		}
	}
}
