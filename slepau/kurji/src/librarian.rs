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
//! And, since the store moved here (`docs/lanli_plan.md` §5.1), the doors
//! the running librarian itself speaks — all four librarian-gated, exactly
//! as the lease doors are, and the protocol frozen in the plan
//! (`lanli::db::door` is this side's client):
//!
//! - `POST /librarian/rows` — a commit's rows and its **unstamped** ops
//!   ([`rows`]); the counters are minted here, from the store's own op-log,
//!   which is why a write crosses the wire at all.
//! - `GET /librarian/state` — the store whole, in the export shape
//!   ([`state`]): what a librarian boots from and rebases onto.
//! - `GET /librarian/seq` — where the op-log ends ([`seq`]): the one cheap
//!   ask lanli's sweep makes per tick to notice the store moved.
//! - `POST /librarian/union` — the union verb's remote arm ([`union`]).
//! - `GET /about?b3=` — **the household reader** ([`about`]), for a member's
//!   own content: the derived columns and the told rows, answered straight
//!   out of [`crate::library`]'s store with no librarian process in the
//!   loop.
//!
//! And no write at all: the librarian's hand — the `lanli:file` cap,
//! `X-For`, the one scoped write on the tree doors and the record patch —
//! is **retired** (`docs/lanli.md`, seam 4). The cap is gone from
//! `config/claims.toml`, nothing sends the header, and the interim service
//! token carries `lanli:read` alone: every door in this module reads.

use auth::UserClaims;
use axum::{
	Extension, Json,
	extract::{Path, Query, Request, State},
	http::{HeaderMap, HeaderValue, header},
	middleware::Next,
	response::Response,
};
use axum_extra::{TypedHeader, headers};
use common::{
	client_ip::ClientIp,
	spine::Fact,
	utils::{DbError, LockRecover, LockedAtomic},
	vreji::log_actor_id_bytes,
};
use hyper::StatusCode;
use lanli::db::{
	B3, DB as Library, DBData,
	spine::{Op, Rows, Stamped},
};
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::{
	attic::{could_not_read, nothing, open_sized},
	db::{
		DB, blobs as store,
		facts::FactsPage,
		meta::BlobHash,
		probe::SourceKind,
		task::Task,
		version::{VersionPath, VersionReference, VersionString},
	},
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

/// Every lease opens the same way: the librarian's gate, then the blake3
/// off the URL — one sentence for a hash that isn't one. The query and
/// the answer behind it (bytes, wav, jpeg) are each door's own.
fn lease_open(
	hash: &str,
	user_claims: &UserClaims,
	headers_in: &HeaderMap,
) -> Result<BlobHash, (StatusCode, String)> {
	librarian_only(user_claims, headers_in)?;
	hash.parse().map_err(|_| {
		(
			StatusCode::BAD_REQUEST,
			"Send the file's blake3 — 64 hex characters.".into(),
		)
	})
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
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<FactsPage>, (StatusCode, String)> {
	librarian_only(&user_claims, &headers)?;
	let limit = query.limit.unwrap_or(crate::db::facts::MAX_PAGE);
	Ok(Json(db.rlock().facts_page(&query.after, limit)))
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
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Response, (StatusCode, String)> {
	let b3: BlobHash = lease_open(&hash, &user_claims, &headers_in)?;
	let path = store::path(&b3);
	let (file, file_size) = open_sized(&path, nothing).await?;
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
		let db = db.rlock();
		db.get_by_hash(&b3)
			.map(|m| m.rlock().id.inner())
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
		// An original, fetched by the name of its own bytes — the bytes
		// lanli embeds, so a rotted copy is caught on the way to a vector
		// rather than silently indexed
		Some((b3, path)),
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
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Response, (StatusCode, String)> {
	let b3: BlobHash = lease_open(&hash, &user_claims, &headers_in)?;
	let secs = query.secs.unwrap_or(HEAR_SECS).clamp(1, HEAR_CAP);

	let (media_id, kind, has_audio, mime, original) = {
		let db = db.rlock();
		let Some(media) = db.get_by_hash(&b3) else {
			return Err(nothing());
		};
		let m = media.rlock();
		let probe = m.meta.probe.as_ref();
		let kind = probe
			.map(|p| p.kind)
			.unwrap_or_else(|| SourceKind::from_mime(&m.meta._type));
		// Unprobed, a video may still have sound — ffmpeg gets to say
		let has_audio = probe.is_none_or(|p| p.has_audio || p.kind == SourceKind::Audio);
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

	let (file, file_size) = open_sized(&path, nothing).await?;
	let mut headers = HeaderMap::new();
	headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/wav"));
	// A rendered excerpt, not the original: nothing here to hold to a name
	crate::attic::stream_blob(file, file_size, None, headers, None, |bytes| {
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
	State(db): State<LockedAtomic<DB>>,
	State(task_tx): State<tokio::sync::mpsc::Sender<Task>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Response, (StatusCode, String)> {
	let b3: BlobHash = lease_open(&hash, &user_claims, &headers_in)?;
	// The record behind the content, and what kind of thing it is: the
	// probe when the sweep has been by, the mime otherwise
	let (media_id, kind, mime) = {
		let db = db.rlock();
		let Some(media) = db.get_by_hash(&b3) else {
			return Err(nothing());
		};
		let m = media.rlock();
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
	let resolved = db.rlock().version_path(_ref.clone());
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
				match db.rlock().version_path(_ref) {
					VersionPath::Ready(path) => path,
					_ => return Err(could_not()),
				}
			}
		},
	};

	let (mut file, file_size) = open_sized(&path, nothing).await?;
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
	file.rewind().await.map_err(could_not_read)?;
	let mut headers = HeaderMap::new();
	headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
	// A small-enough original stands for its own look, and then this is an
	// original read: the leased b3 names these bytes. A built artifact's
	// name hashes the request instead.
	let checked = (path == store::path(&b3)).then(|| (b3, path.clone()));
	crate::attic::stream_blob(file, file_size, None, headers, checked, |bytes| {
		log_actor_id_bytes("lanli_bytes", ip.0, LIBRARIAN, media_id.inner(), bytes)
	})
	.await
}

// ── the library's doors ──────────────────────────────────────────────────
//
// **The store moved here** (`docs/lanli_plan.md` §5.1), so its doors did:
// lanli's process keeps its `/lanli/*` views and writes every durable row
// through these. The protocol is frozen in the plan (LANLI-side spelling:
// `lanli::db::door`) and this side implements exactly it — every call
// carries lanli's service token, and the same `librarian_only` gate the
// facts feed and the leases already carry.

/// `POST /librarian/rows`'s body: a commit's rows and its **unstamped** ops.
/// The counters are minted here, from the store's own op-log
/// ([`lanli::db::DB::commit`]) — which is the whole reason a write crosses
/// the wire instead of being numbered over there.
#[derive(Deserialize)]
pub struct RowsBody {
	/// Who the counters belong to. Lanli's own commits say `lanli`.
	#[serde(default)]
	pub author: String,
	pub rows: Rows,
	#[serde(default)]
	pub ops: Vec<Op>,
}

/// `POST /librarian/rows` — one durable commit, acknowledged or refused.
/// The `sync` field the protocol carries is not read: every commit here is
/// durable (`lanli::db::DB::commit`).
///
/// **The rows land in the store *and* in this box's memory.** The writer is
/// another process (the running librarian), and this box's own answers read
/// memory — `/about` above all — so nothing but this call would ever put
/// them there (`DB::absorb_rows`).
pub async fn rows(
	headers: HeaderMap,
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(body): Json<RowsBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
	librarian_only(&user_claims, &headers)?;
	let author = match body.author.is_empty() {
		true => LIBRARIAN,
		false => body.author.as_str(),
	};
	let mut library = library.wlock();
	if library.spine().is_none() {
		return Err(no_store());
	}
	library
		.commit(body.rows.clone(), body.ops, author)
		.map_err(|why| (StatusCode::INTERNAL_SERVER_ERROR, why))?;
	library.absorb_rows(body.rows);
	Ok(Json(serde_json::json!({ "ok": true })))
}

/// `GET /librarian/state` — the store, whole, in the export shape
/// (`lanli::db::DBData`): the spine's own `export()`, which is what a
/// librarian's boot and its union rebase both read.
pub async fn state(
	headers: HeaderMap,
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<DBData>, (StatusCode, String)> {
	librarian_only(&user_claims, &headers)?;
	let spine = library.rlock().spine().ok_or_else(no_store)?;
	let data = spine
		.export()
		.map_err(|why| (StatusCode::INTERNAL_SERVER_ERROR, why))?;
	Ok(Json(data))
}

/// `GET /librarian/seq` — where the store's op-log ends: one number, the
/// ask lanli's sweep makes once per tick to notice the store moved under
/// it.
pub async fn seq(
	headers: HeaderMap,
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
	librarian_only(&user_claims, &headers)?;
	let end = library
		.rlock()
		.spine()
		.map(|spine| spine.oplog_end())
		.unwrap_or(0);
	Ok(Json(serde_json::json!({ "seq": end })))
}

/// `POST /librarian/union`'s body: a peer's cargo, parsed facts and all.
#[derive(Deserialize)]
pub struct UnionBody {
	pub facts: Vec<Fact<Stamped>>,
}

/// `POST /librarian/union` — `DB::absorb_facts`'s remote arm: adopt the
/// cargo, fold the whole log and make the rows say what the fold says, then
/// answer with how many facts were new and the state as the rows now stand.
pub async fn union(
	headers: HeaderMap,
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(body): Json<UnionBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
	librarian_only(&user_claims, &headers)?;
	let mut db = library.wlock();
	let landed = db
		.absorb_facts(&body.facts)
		.map_err(|why| (StatusCode::INTERNAL_SERVER_ERROR, why))?;
	let spine = db.spine().ok_or_else(no_store)?;
	let data = spine
		.export()
		.map_err(|why| (StatusCode::INTERNAL_SERVER_ERROR, why))?;
	Ok(Json(serde_json::json!({ "landed": landed, "data": data })))
}

/// The one answer for a box that holds no librarian's store at all — a
/// fresh `AppState::for_test`, or a box whose `boot_at` never ran. Also
/// what every door in [`crate::read`] answers, for the same reason.
pub(crate) fn no_store() -> (StatusCode, String) {
	(
		StatusCode::SERVICE_UNAVAILABLE,
		"This box holds no librarian's store.".into(),
	)
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct AboutQuery {
	b3: String,
}

/// `GET /about?b3=` — **the household reader**: one content as the library
/// sees it, for whoever owns it (`lanli::about::DB::about` — the derived
/// columns and the told rows, newest first).
///
/// No lanli process stands behind this. The store is kurji's own
/// (`AppState::library`), so the meaning filters, the caption and the
/// register answer from the box that holds the bytes — the stage's whole
/// witness (`docs/lanli_plan.md` §5.1). Not yours, or never heard of, is a
/// 404 in the same words lanli's own door used.
pub async fn about(
	Query(query): Query<AboutQuery>,
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
	// What isn't a hash is nothing this box has heard of — the same
	// answer an unknown hash gets, in the same words
	let nothing = || (StatusCode::NOT_FOUND, "Nothing there.".to_string());
	let b3: B3 = query.b3.parse().map_err(|_| nothing())?;
	library
		.rlock()
		.about(&user_claims.user, &b3)
		.map(Json)
		.ok_or_else(nothing)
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

	// The *service token* half of the read gate needs the box's PASETO keys
	// and is proven where they exist: auth's own `service` tests (only
	// lanli's name passes `from_headers`) and the talebox `lanli::` it-suite
	// (the real librarian against real doors). Here: the cap half, and the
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
				id: db.new_id().unwrap(),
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
			State(db.clone()),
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
			State(db.clone()),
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
		let temp = kurji::media_folder().join(format!("{}.part", b3.hex()));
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
			State(db.clone()),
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
		crate::test_env::own_home();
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
		let id = db.rlock().new_id().unwrap();
		let mut meta = crate::db::meta::FileMeta::from(&data.to_vec());
		meta.set_b3(b3);
		db.wlock().add(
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
			State(db.clone()),
			State(task_tx.clone()),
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
			State(db.clone()),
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
		crate::test_env::own_home();
		let dir = std::env::temp_dir().join(format!("media_hear_{}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		let tone_path = dir.join("tone.wav");
		let made = std::process::Command::new("ffmpeg")
			.args(["-y", "-nostdin", "-v", "error", "-f", "lavfi", "-i"])
			.arg("sine=frequency=440:duration=3")
			.arg(&tone_path)
			.status()
			.is_ok_and(|s| s.success());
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
		crate::test_env::own_home();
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
		assert_eq!(db.rlock().tasks_len(), 0);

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
		assert_eq!(db.rlock().tasks_len(), 0, "a cache hit schedules nothing");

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
		crate::test_env::own_home();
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
			routing::{patch, post},
		};
		let (tx, _) = tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(8);
		Router::new()
			.route("/tree/link", post(crate::canon::link))
			.route("/tree/undo", post(crate::canon::undo))
			.route("/kurji/{id}", patch(crate::ends::media_patch))
			// Who is asking stays an extension; what the doors are wired to
			// is the router's state, so a door needing more than this says
			// so at compile time.
			.layer(Extension(claims))
			.with_state(crate::serve::AppState::for_test(db.clone(), tx))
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

	/// **The hand is retired** (`docs/lanli.md`, seam 4): `X-For` is a
	/// header nothing reads. The bearer that used to make it a hand — a
	/// service-shaped one carrying `lanli:file`, which reads at a door as
	/// `public` — is refused by the door itself, and nothing is logged as
	/// the librarian's.
	#[tokio::test]
	async fn an_x_for_request_has_no_hand_behind_it() {
		crate::test_env::init();
		let since = common::test_env::own_home_since();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let b3 = kept(&db, b"a photo nobody filed for");
		// A bearer still carrying the retired cap, in the shape a service
		// token takes here: `public`.
		let stale = doors(&db, with_cap("public", "lanli:file"));
		let (status, done) = knock(
			&stale,
			"POST",
			"/tree/link",
			Some("anna"),
			serde_json::json!({"parent": "", "name": "a.jpg", "blake3": b3.hex()}),
		)
		.await;
		assert_eq!(status, StatusCode::FORBIDDEN, "{done}");
		assert!(
			common::test_env::logged_since("lanli_file", since).is_empty(),
			"nothing logs the librarian's hand: no hand exists"
		);
	}

	/// `X-For` impersonates nobody: bob's request carrying `anna` runs as
	/// bob — the journal's actor is his — and no header hands a request to
	/// someone else. (The hand that once did is retired; the cell above says
	/// what a service-shaped bearer gets.)
	#[tokio::test]
	async fn x_for_borrows_no_hand() {
		crate::test_env::init();
		let since = common::test_env::own_home_since();
		let dir = crate::test_env::TmpDir::new("x_for_no_hand", "files");
		let db: LockedAtomic<DB> = {
			let mut db = DB::default();
			let spine = crate::db::spine::Spine::open(&dir.join("spine.redb")).unwrap();
			crate::db::spine::adopt(&mut db, spine);
			Arc::new(RwLock::new(db))
		};
		let b3 = land(b"a photo anna dropped");
		let link =
			|name: &str| serde_json::json!({"parent": "", "name": name, "blake3": b3.hex()});

		let bob = doors(&db, member("bob"));
		let (status, done) =
			knock(&bob, "POST", "/tree/link", Some("anna"), link("b.jpg")).await;
		assert_eq!(status, StatusCode::OK, "{done}");
		let rows = db.rlock().spine().unwrap().oplog_since(0, usize::MAX);
		assert!(
			rows.iter().all(|e| e.actor == "bob"),
			"the request is bob's own — `X-For` names nobody: {rows:?}"
		);
		assert!(
			common::test_env::logged_since("lanli_file", since).is_empty(),
			"nothing logs the librarian's hand"
		);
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
