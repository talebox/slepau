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
//! - `GET /librarian/hear/{hash}?secs=` — the listen ([`hear_lease`]): the
//!   first minute as a 16 kHz mono WAV, for a transcriber.
//! - `GET /librarian/thumb/{hash}?max=` — the look ([`thumb_lease`]): a
//!   **jpeg** rendition of the picture behind a full blake3 — an image,
//!   a video's poster frame, a document's first page — built on demand
//!   through the planner and cached as a version. Same gate, same log
//!   line. Jpeg on purpose, and strictly so (`strict=1` in the key): the
//!   model server's image loader can't decode webp and hallucinates over
//!   it in silence, so the planner's "lightest bytes" shortcuts are off
//!   for this door. Kinds with no picture (audio, text, archives) answer
//!   415.
//! - `/stream` — the librarian holds a client socket for resource pings
//!   (the wire's first fanout customer), beside logged-in members.
//!
//! And one write, scoped (`docs/lanli.md`, receipts; ask #4): the
//! librarian's hand, `lanli:file` ([`auth::CAP_LANLI_FILE`]). A request
//! on the tree's write doors (`/tree/{mkdir,link,mv,rm,undo}`) or the
//! record patch (`PATCH /media/{id}`) that names who it is for (`X-For:
//! <user>`) runs exactly as that member would have sent it — the claims
//! are swapped at one gate ([`for_user`]), so ownership, the journal's
//! actor, the seqs answered and the undo all see the member — and vreji
//! writes it down as the librarian's (`lanli_file`, actor `lanli`, the
//! member as subject). The patch takes `taken` alone (a date, or `null`)
//! that way; anything else is refused. A card a person accepts still runs
//! with the person's own token — this is only for what the librarian does
//! by itself and receipts.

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
	utils::{DbError, LockedAtomic, REGEX_USERNAME},
	vreji::{log_actor_id_bytes, log_actor_subject},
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
/// read, and `strict=1` so it *is* that format: without the flag a webp
/// or a gif whose jpeg came out heavier gets its own bytes handed back
/// (`Version::strict`). Video grabs the `ss=1` frame the curated poster
/// uses; a document renders its first page (`page=0`, the default —
/// poppler or mupdf, whichever the box has). `None` is "this kind has no
/// picture".
pub(crate) fn thumb_key(kind: SourceKind, max: Option<u32>) -> Option<VersionString> {
	let max = max.unwrap_or(THUMB_MAX).clamp(1, THUMB_CAP);
	match kind {
		SourceKind::Raster | SourceKind::Raw | SourceKind::Vector | SourceKind::Document => {
			Some(
				format!("max={max}_2&strict=1&type=image/jpeg")
					.as_str()
					.into(),
			)
		},
		SourceKind::Video => Some(
			format!("max={max}_2&ss=1&strict=1&type=image/jpeg")
				.as_str()
				.into(),
		),
		SourceKind::Audio | SourceKind::Unknown => None,
	}
}

/// The listen's excerpt: seconds from the top, and the most a caller may
/// ask for — a minute says what a recording is; nobody needs the whole
/// hearing to know it's one.
const HEAR_SECS: u32 = 60;
const HEAR_CAP: u32 = 180;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct HearQuery {
	/// Seconds from the top: `secs=<n>` (default 60, capped at 180).
	secs: Option<u32>,
}

/// `GET /librarian/hear/{hash}?secs=` — the listen: the first seconds of
/// what's behind a full blake3 as a 16 kHz mono WAV, the one shape every
/// transcriber takes without a converter of its own. For the librarian
/// only (the byte lease's gate). Audio, and a video's soundtrack; a kind
/// with nothing to hear answers 415, one line. Rendered by ffmpeg on the
/// first ask and kept in the version cache under its own key — not a
/// planner version (there is no channel or rate grammar there), so
/// nothing else ever serves it.
pub async fn hear_lease(
	Path(hash): Path<String>,
	Query(query): Query<HearQuery>,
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
	let nothing = || (StatusCode::NOT_FOUND, "Nothing there.".to_string());
	let secs = query.secs.unwrap_or(HEAR_SECS).clamp(1, HEAR_CAP);

	let (media_id, kind, has_audio, mime, original) = {
		let db = db.read().unwrap();
		let Some(media) = db.get_by_hash(&b3) else {
			return Err(nothing());
		};
		let m = media.read().unwrap();
		let probe = m.meta.probe.as_ref();
		let kind = probe
			.map(|p| p.kind)
			.unwrap_or_else(|| SourceKind::from_mime(&m.meta._type));
		// Unprobed, a video may still have sound — ffmpeg gets to say
		let has_audio = probe.map_or(true, |p| p.has_audio || p.kind == SourceKind::Audio);
		(
			m.id,
			kind,
			has_audio,
			m.meta._type.clone(),
			m.original_path(),
		)
	};
	let nothing_to_hear = |why: String| (StatusCode::UNSUPPORTED_MEDIA_TYPE, why);
	if !matches!(kind, SourceKind::Audio | SourceKind::Video) || !has_audio {
		return Err(nothing_to_hear(format!("Nothing to hear in {mime}.")));
	}

	let _ref = VersionReference {
		id: media_id,
		version: VersionString(format!("hear={secs}")),
	};
	let path = _ref.path_out();
	if !path.exists() {
		let (src, out) = (original, path.clone());
		let rendered = tokio::task::spawn_blocking(move || render_excerpt(&src, &out, secs))
			.await
			.unwrap_or_else(|_| Err("the render didn't finish".into()));
		if let Err(why) = rendered {
			log::warn!("Couldn't render a listen for {media_id}: {why}");
			return Err(nothing_to_hear(
				"Couldn't make an excerpt of that one.".into(),
			));
		}
	}

	let file = tokio::fs::File::open(&path).await.map_err(|_| nothing())?;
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
	let mut headers = HeaderMap::new();
	headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/wav"));
	crate::attic::stream_blob(file, file_size, None, headers, |bytes| {
		log_actor_id_bytes("lanli_bytes", ip.0, LIBRARIAN, media_id.inner(), bytes)
	})
	.await
}

/// ffmpeg, from the top: `secs` seconds, mono, 16 kHz, 16-bit PCM in a
/// WAV — into a `.part` beside the target, renamed whole.
fn render_excerpt(
	src: &std::path::Path,
	out: &std::path::Path,
	secs: u32,
) -> Result<(), String> {
	let part = out.with_extension("part");
	let mut command = crate::db::tool::niced("ffmpeg");
	command
		.args(["-y", "-nostdin", "-v", "error", "-i"])
		.arg(src)
		.args(["-t", &secs.to_string(), "-vn", "-ac", "1", "-ar", "16000"])
		.args(["-c:a", "pcm_s16le", "-f", "wav"])
		.arg(&part);
	let res = crate::db::tool::run(command, crate::db::tool::transcode(Some(secs as f32)));
	match res {
		Ok(o) if o.status.success() => std::fs::rename(&part, out).map_err(|e| e.to_string()),
		Ok(o) => {
			std::fs::remove_file(&part).ok();
			Err(
				String::from_utf8_lossy(&o.stderr)
					.chars()
					.take(300)
					.collect(),
			)
		},
		Err(e) => {
			std::fs::remove_file(&part).ok();
			Err(e)
		},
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
/// in silence, so the key asks for jpeg strictly ([`thumb_key`]) and what
/// leaves is checked at the door — jpeg, or png, the other format the
/// model reads. Kinds with no picture, and builds that couldn't make one
/// (a pdf on a box with no renderer), answer 415 — one line, no glyph to
/// fall back to.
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
			caps: [
				auth::CAP_LANLI_READ.to_string(),
				auth::CAP_LANLI_FILE.to_string(),
			]
			.into(),
			..Default::default()
		});
		return Ok(next.run(req).await);
	}
	Err(DbError::AuthError)
}

/// Who a request is for — the member named in `X-For`, once [`for_user`]
/// has let it through. Handlers that must treat the librarian's hand
/// differently from the member's own (the patch, which takes a date and
/// nothing else that way) read it as an `Option<Extension<ForUser>>`.
#[derive(Clone, Debug)]
pub struct ForUser(pub String);

/// The librarian's write hand, at one gate: a request carrying `X-For:
/// <user>` from a bearer of `lanli:file` (the cap on a token — admins
/// short-circuit, like every cap — or the lanli service token) goes on
/// with `<user>`'s claims in place of its own, so the door behind runs it
/// exactly as that member would have: ownership checks, the journal's
/// actor, the seqs answered, the undo. When the door says yes, vreji gets
/// `lanli_file` — actor `lanli`, the member as subject — beside the door's
/// own line. `X-For` from anyone else is 403; a request without it passes
/// untouched (a service token then reads as `public`, and the doors refuse
/// that themselves).
pub async fn for_user(
	ip: ClientIp,
	mut req: Request,
	next: Next,
) -> Result<Response, (StatusCode, String)> {
	let Some(raw) = req.headers().get("x-for") else {
		return Ok(next.run(req).await);
	};
	let user = raw
		.to_str()
		.ok()
		.map(str::trim)
		.filter(|u| REGEX_USERNAME.is_match(u))
		.ok_or((
			StatusCode::BAD_REQUEST,
			"X-For names a member — one username, nothing else.".to_string(),
		))?
		.to_string();
	let own = req
		.extensions()
		.get::<UserClaims>()
		.cloned()
		.unwrap_or_default();
	let hand = own.can(auth::CAP_LANLI_FILE)
		|| auth::service::from_headers(req.headers()).as_deref() == Some(LIBRARIAN);
	if !hand {
		return Err((
			StatusCode::FORBIDDEN,
			"Acting for someone is the librarian's hand.".into(),
		));
	}
	req.extensions_mut().insert(UserClaims {
		user: user.clone(),
		..Default::default()
	});
	req.extensions_mut().insert(ForUser(user.clone()));
	let res = next.run(req).await;
	if res.status().is_success() {
		log_actor_subject("lanli_file", ip.0, LIBRARIAN, &user);
	}
	Ok(res)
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
		// The cap says yes.
		let mut capped = member("watcher");
		capped.caps = [auth::CAP_LANLI_READ.to_string()].into();
		assert!(is_librarian(&capped, &HeaderMap::new()));
		// An admin is no longer an ambient librarian: reach inside a
		// person's shelves is explicit, and running the people is not
		// reading their things (docs/auth_super.md, Decision 2).
		let mut admin = member("boss");
		admin.role = auth::user::Role::Admin;
		assert!(!is_librarian(&admin, &HeaderMap::new()));
		// The keeper of the box holds every grant — a shell on the machine
		// reads the same files.
		let mut keeper = member("nina");
		keeper.role = auth::user::Role::Super;
		assert!(is_librarian(&keeper, &HeaderMap::new()));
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
				counted: false,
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
		store::settle(&store::land(&temp, &b3).unwrap()).unwrap();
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
				counted: false,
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
			crate::db::task::swept(),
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

	async fn hear(
		db: &LockedAtomic<DB>,
		claims: UserClaims,
		hash: &str,
		secs: Option<u32>,
	) -> Result<Response, (StatusCode, String)> {
		hear_lease(
			Path(hash.to_string()),
			Query(HearQuery { secs }),
			test_ip(),
			HeaderMap::new(),
			Extension(db.clone()),
			Extension(claims),
		)
		.await
	}

	/// The listen: a short mono 16 kHz WAV of an attic track, rendered on
	/// the first ask and kept for the next, for the librarian alone — and
	/// 415 for what has nothing to hear.
	#[tokio::test]
	async fn the_listen_is_a_short_wav_for_the_librarian_only() {
		crate::test_env::init();
		crate::test_env::log_db();
		let dir = std::env::temp_dir().join(format!("media_hear_{}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		let tone_path = dir.join("tone.wav");
		let made = std::process::Command::new("ffmpeg")
			.args(["-y", "-nostdin", "-v", "error", "-f", "lavfi", "-i"])
			.arg("sine=frequency=440:duration=3")
			.arg(&tone_path)
			.status()
			.map_or(false, |s| s.success());
		if !made {
			return; // no ffmpeg on this box: nothing to render with
		}
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let tone = kept(&db, &std::fs::read(&tone_path).unwrap());
		let words = kept(&db, b"a shopping list, not a song");

		let err = hear(&db, member("anna"), &tone.hex(), None)
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::FORBIDDEN);
		let mut librarian = member("lanli");
		librarian.caps = [auth::CAP_LANLI_READ.to_string()].into();

		let err = hear(&db, librarian.clone(), &words.hex(), None)
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::UNSUPPORTED_MEDIA_TYPE);

		// One second of the tone: a WAV, mono, 16 kHz, 16-bit — 32 000
		// bytes of samples and a header
		let r = hear(&db, librarian.clone(), &tone.hex(), Some(1))
			.await
			.unwrap();
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(r.headers()[header::CONTENT_TYPE], "audio/wav");
		let bytes = body_of(r).await;
		assert_eq!(&bytes[..4], b"RIFF");
		assert!(
			(32_000..33_000).contains(&bytes.len()),
			"a second of 16 kHz mono s16: {}",
			bytes.len()
		);
		// The next ask serves the same file
		let again = body_of(hear(&db, librarian, &tone.hex(), Some(1)).await.unwrap()).await;
		assert_eq!(again, bytes);
		std::fs::remove_dir_all(&dir).ok();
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

		// A tiny png whose jpeg is the heavier file: the gallery's own keys
		// would get the png handed back (the "never heavier" backstop), the
		// look asks strictly and gets the jpeg it can read — on the first
		// ask, not after a second build
		let mut bytes = std::io::Cursor::new(Vec::new());
		image::ImageBuffer::from_pixel(64, 32, image::Rgb([10u8, 200, 40]))
			.write_to(&mut bytes, image::ImageFormat::Png)
			.unwrap();
		let tiny = kept(&db, &bytes.into_inner());
		let r = look(&db, &task_tx, librarian.clone(), &tiny.hex(), None)
			.await
			.unwrap();
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(r.headers().get(header::CONTENT_TYPE).unwrap(), "image/jpeg");
		assert_eq!(&body_of(r).await[..2], &[0xFF, 0xD8]);

		// What was never here is nothing
		let ghost = BlobHash::from(blake3::hash(b"never a photo"));
		let err = look(&db, &task_tx, librarian, &ghost.hex(), None)
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::NOT_FOUND);
	}

	/// A document's look is its first page, rendered — when the box has a
	/// renderer; without one the planner says so and the door answers 415.
	#[tokio::test]
	async fn the_look_at_a_document_is_its_first_page() {
		crate::test_env::init();
		crate::test_env::log_db();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		// One 200×100pt page with a line on it — the smallest pdf poppler
		// renders (it reconstructs the missing xref)
		let pdf = concat!(
			"%PDF-1.4\n",
			"1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n",
			"2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n",
			"3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]",
			"/Contents 4 0 R/Resources<<>>>>endobj\n",
			"4 0 obj<</Length 31>>stream\n",
			"1 0 0 RG 4 w 10 10 m 190 90 l S\n",
			"endstream\nendobj\ntrailer<</Root 1 0 R>>\n"
		);
		let doc = kept(&db, pdf.as_bytes());
		let (task_tx, _shutdown) = service(&db);
		let mut librarian = member("lanli");
		librarian.caps = [auth::CAP_LANLI_READ.to_string()].into();

		let r = look(&db, &task_tx, librarian, &doc.hex(), Some(200)).await;
		let renders = crate::db::extract::supports(SourceKind::Document, "application/pdf");
		if !renders {
			assert_eq!(r.unwrap_err().0, StatusCode::UNSUPPORTED_MEDIA_TYPE);
			return;
		}
		let r = r.unwrap();
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(r.headers().get(header::CONTENT_TYPE).unwrap(), "image/jpeg");
		let body = body_of(r).await;
		let dims = image::ImageReader::new(std::io::Cursor::new(body))
			.with_guessed_format()
			.unwrap()
			.into_dimensions()
			.unwrap();
		// The 200×100pt page, 2:1 like itself, at the ladder step the bound
		// snapped up to (250) — never the gallery's webp
		assert_eq!(dims.0, 2 * dims.1, "{dims:?}");
		assert!(dims.0 >= 200, "{dims:?}");
	}

	/// The doors the hand reaches, behind the gate — the way `serve.rs`
	/// mounts them, minus `authenticate`: the claims are handed in as an
	/// extension, which is exactly what the middleware leaves behind.
	fn doors(db: &LockedAtomic<DB>, claims: UserClaims) -> axum::Router {
		use axum::{
			Router,
			handler::Handler,
			middleware::from_fn,
			routing::{patch, post},
		};
		let (tx, _) = tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(8);
		Router::new()
			.route(
				"/tree/link",
				post(crate::canon::link.layer(from_fn(for_user))),
			)
			.route(
				"/tree/undo",
				post(crate::canon::undo.layer(from_fn(for_user))),
			)
			.route(
				"/media/{id}",
				patch(crate::ends::media_patch.layer(from_fn(for_user))),
			)
			.layer(Extension(claims))
			.layer(Extension(db.clone()))
			.layer(Extension(tx))
	}

	async fn knock(
		doors: &axum::Router,
		method: &str,
		uri: &str,
		x_for: Option<&str>,
		body: serde_json::Value,
	) -> (StatusCode, serde_json::Value) {
		use tower::ServiceExt;
		let mut req = axum::http::Request::builder()
			.method(method)
			.uri(uri)
			.header("content-type", "application/json")
			// No socket behind a oneshot: the door on this box says who asked
			.header("x-real-ip", "127.0.0.1");
		if let Some(user) = x_for {
			req = req.header("x-for", user);
		}
		let res = doors
			.clone()
			.oneshot(req.body(axum::body::Body::from(body.to_string())).unwrap())
			.await
			.unwrap();
		let status = res.status();
		let body = body_of(res).await;
		(
			status,
			serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null),
		)
	}

	fn with_cap(user: &str, cap: &str) -> UserClaims {
		let mut c = member(user);
		c.caps = [cap.to_string()].into();
		c
	}

	/// The hand files under a member's tree, as the member: the journal's
	/// actor is theirs, the seqs come back, the member can undo it, and
	/// vreji says who really did it. Without `X-For` a service token is
	/// `public` and refused; a member can't borrow the header; a member
	/// without it is untouched.
	#[tokio::test]
	async fn the_librarians_hand_files_for_a_member_and_only_with_x_for() {
		crate::test_env::init();
		let since = common::test_env::log_db_since();
		let dir = crate::test_env::TmpDir::new("librarian_hand", "files");
		let db: LockedAtomic<DB> = {
			let mut db = DB::default();
			let spine = crate::db::spine::Spine::open(&dir.join("spine.redb")).unwrap();
			crate::db::spine::adopt(&mut db, spine);
			Arc::new(RwLock::new(db))
		};
		let b3 = land(b"a photo anna dropped");
		let link =
			|name: &str| serde_json::json!({"parent": "", "name": name, "blake3": b3.hex()});

		// The hand, for anna
		let hand = doors(&db, with_cap("lanli", auth::CAP_LANLI_FILE));
		let (status, done) =
			knock(&hand, "POST", "/tree/link", Some("anna"), link("a.jpg")).await;
		assert_eq!(status, StatusCode::OK, "{done}");
		let seqs: Vec<u64> = serde_json::from_value(done["seqs"].clone()).unwrap();
		assert!(
			!seqs.is_empty(),
			"the journal rows come back, like anna's own would"
		);
		{
			let db = db.read().unwrap();
			let base = db
				.tree()
				.lookup(crate::db::tree::Tree::root(), "tree")
				.unwrap();
			assert!(
				db.tree().lookup(base, "a.jpg").is_some(),
				"filed under tree/"
			);
			let rows = db.spine().unwrap().oplog_since(0, usize::MAX);
			assert!(!rows.is_empty());
			assert!(
				rows.iter().all(|e| e.actor == "anna"),
				"the journal's actor is the member: {rows:?}"
			);
		}
		let logged = common::test_env::logged_since("lanli_file", since);
		assert!(
			logged
				.iter()
				.any(|r| r.user.as_deref() == Some(LIBRARIAN)
					&& r.subject.as_deref() == Some("anna")),
			"vreji names the librarian's hand and whose tree: {logged:?}"
		);

		// …and anna can take it back herself: it was hers to make
		let anna = doors(&db, member("anna"));
		let (status, undone) = knock(
			&anna,
			"POST",
			"/tree/undo",
			None,
			serde_json::json!({"seqs": seqs}),
		)
		.await;
		assert_eq!(status, StatusCode::OK, "{undone}");

		// A service token with no X-For reads as public, and the door
		// refuses public — with the header, public has no hand either
		let public = doors(&db, member("public"));
		let (status, _) = knock(&public, "POST", "/tree/link", None, link("b.jpg")).await;
		assert_eq!(status, StatusCode::FORBIDDEN);
		let (status, _) =
			knock(&public, "POST", "/tree/link", Some("anna"), link("b.jpg")).await;
		assert_eq!(status, StatusCode::FORBIDDEN);
		// The read cap alone is not the hand
		let reader = doors(&db, with_cap("lanli", auth::CAP_LANLI_READ));
		let (status, _) =
			knock(&reader, "POST", "/tree/link", Some("anna"), link("b.jpg")).await;
		assert_eq!(status, StatusCode::FORBIDDEN);
		// A member can't borrow the header to file in someone else's tree…
		let bob = doors(&db, member("bob"));
		let (status, _) =
			knock(&bob, "POST", "/tree/link", Some("anna"), link("b.jpg")).await;
		assert_eq!(status, StatusCode::FORBIDDEN);
		// …and without it is exactly who they were
		let (status, done) = knock(&bob, "POST", "/tree/link", None, link("mine.jpg")).await;
		assert_eq!(status, StatusCode::OK, "{done}");
		// A header that isn't a username is a bad request, hand or not
		let (status, _) = knock(
			&hand,
			"POST",
			"/tree/link",
			Some("not a user!"),
			link("c.jpg"),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		// Refusals log nothing: bob was named twice and never filed for
		assert!(
			common::test_env::logged_since("lanli_file", since)
				.iter()
				.all(|r| r.subject.as_deref() != Some("bob")),
		);
	}

	/// The hand dates a member's record — a date or `null`, on the
	/// member's own ownership — and nothing else that way.
	#[tokio::test]
	async fn the_librarians_hand_sets_dates_and_nothing_else() {
		crate::test_env::init();
		crate::test_env::log_db();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let b3 = kept(&db, b"anna's undated scan");
		let id = db
			.read()
			.unwrap()
			.get_by_hash(&b3)
			.unwrap()
			.read()
			.unwrap()
			.id;
		let uri = format!("/media/{id}");
		let taken = || db.read().unwrap().get(id).unwrap().read().unwrap().taken;
		let hand = doors(&db, with_cap("lanli", auth::CAP_LANLI_FILE));

		let (status, _) = knock(
			&hand,
			"PATCH",
			&uri,
			Some("anna"),
			serde_json::json!({"taken": {"ts": 1_562_243_400}}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		assert_eq!(
			taken().map(|t| (t.ts, t.confidence)),
			Some((1_562_243_400, crate::db::taken::Confidence::Told))
		);
		// A name, a share, a counted flip (either spelling): not the
		// hand's to set, date or no date
		for body in [
			serde_json::json!({"name": "renamed.jpg"}),
			serde_json::json!({"taken": null, "name": "renamed.jpg"}),
			serde_json::json!({"taken": null, "shared": true}),
			serde_json::json!({"tier": "curated"}),
			serde_json::json!({"counted": true}),
			serde_json::json!({}),
		] {
			let (status, _) = knock(&hand, "PATCH", &uri, Some("anna"), body.clone()).await;
			assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
		}
		assert_eq!(
			db.read().unwrap().get(id).unwrap().read().unwrap().name,
			"",
			"nothing else moved"
		);
		// Ownership is the named member's: bob doesn't own it
		let (status, _) = knock(
			&hand,
			"PATCH",
			&uri,
			Some("bob"),
			serde_json::json!({"taken": {"ts": 1_562_243_400}}),
		)
		.await;
		assert_eq!(status, StatusCode::FORBIDDEN);
		// `null` is the undo of a receipt: back on the ladder
		let (status, _) = knock(
			&hand,
			"PATCH",
			&uri,
			Some("anna"),
			serde_json::json!({"taken": null}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		assert_eq!(taken(), None);
	}

	/// The keys a look rides: jpeg always and strictly, the side defaulted
	/// and capped, the poster's `ss=1` for video, a document's first page,
	/// and none for kinds with no picture.
	#[test]
	fn looks_speak_jpeg_and_bound_their_side() {
		use SourceKind::*;
		for kind in [Raster, Raw, Vector, Document] {
			assert_eq!(
				thumb_key(kind, None),
				Some("max=800_2&strict=1&type=image/jpeg".into()),
				"{kind:?} defaults to 800"
			);
		}
		assert_eq!(
			thumb_key(Raster, Some(5000)),
			Some("max=1600_2&strict=1&type=image/jpeg".into()),
			"the cap holds"
		);
		assert_eq!(
			thumb_key(Video, Some(400)),
			Some("max=400_2&ss=1&strict=1&type=image/jpeg".into()),
			"video skips the routinely-black frame 0"
		);
		for kind in [Audio, Unknown] {
			assert_eq!(thumb_key(kind, None), None, "{kind:?} has no picture");
		}
		// Strict is what keeps a webp original from answering for itself
		let key = thumb_key(Raster, None).unwrap().to_version().unwrap();
		assert!(key.strict);
	}
}
