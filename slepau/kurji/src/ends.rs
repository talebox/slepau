use std::ops::Bound::{Excluded, Included, Unbounded};

use auth::UserClaims;
use axum::{
	Extension, Json,
	body::Body,
	extract::{Path, Query},
	http::{HeaderMap, HeaderValue, header},
	response::{IntoResponse, Response},
};
use axum_extra::{TypedHeader, headers};
use common::{
	client_ip::ClientIp,
	socket::ResourceSender,
	utils::{DbError, LockedAtomic},
	vreji::{log_actor, log_actor_id, log_actor_id_bytes},
};
use futures::{future::join_all, join};
use hyper::StatusCode;
use kurji::{CACHE_FOLDER, MEDIA_FOLDER, MEDIA_XACCEL};
use log::info;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio_util::io::ReaderStream;

use crate::db::{
	ClaimSource, DB, DBStats, Media, MediaId, TierKind, blobs, extract,
	meta::{BlobHash, Exif, FileMeta},
	plan, probe, taken,
	task::Task,
	version::{Version, VersionPath, VersionReference},
};

/// The header that hands a resolved file to nginx's `sendfile()`.
const X_ACCEL_REDIRECT: &str = "x-accel-redirect";

/// Rides along on a stand-in (a smaller rung served while the real one
/// builds): seconds until the build should be done, so a viewer can upgrade
/// in place instead of keeping the small rung until the next visit.
const X_UPGRADE_ETA: &str = "x-upgrade-eta";

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct MediaQuery {
	raw: Option<String>,
	#[serde(flatten)]
	version: Version,
}

pub async fn media_get(
	Path(id): Path<MediaId>,
	range: Option<TypedHeader<headers::Range>>,
	ip: ClientIp,
	request_headers: HeaderMap,
	Query(query): Query<MediaQuery>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, Response> {
	let path;
	let mut version = query.version;
	let wants_raw = query.raw.as_deref() == Some("true");
	// The public tier: a share link, a public-claim grant, or nothing. An
	// id is not a credential, so a logged-out request only reaches media
	// its owner published (`Media::shared`) — or that a publicly shared
	// referrer (a shared note) claims: `DB::public_readable`. 404 and not
	// 403: whether an id exists is itself the owner's business.
	let is_guest = user_claims.user == "public";
	if is_guest && !db.read().unwrap().public_readable(id) {
		return Err(
			(
				StatusCode::NOT_FOUND,
				"No public share for this file. Ask its owner for a link, or log in.",
			)
				.into_response(),
		);
	}

	// `type=auto`: the format is the client's to choose, from what we can
	// actually encode. Resolved *here*, before anything is keyed on it, so the
	// planner and the cache only ever see a real mime type.
	let negotiated = version._type.as_deref() == Some(extract::TYPE_AUTO);
	if negotiated {
		let accept = request_headers
			.get(header::ACCEPT)
			.and_then(|v| v.to_str().ok())
			.unwrap_or_default();
		version._type = Some(extract::negotiate_raster(accept).to_string());
	}

	let version_empty = version.is_empty();
	// Is what we're about to serve the final answer for this URL, or a
	// stand-in while a conversion runs? Decides the cache headers.
	let mut is_final = true;
	// Set when the stand-in came off the ladder with a build queued behind
	// it — becomes the `x-upgrade-eta` header.
	let mut upgrade_eta: Option<f32> = None;

	if wants_raw {
		// Return original path
		path = db.read().unwrap().original_path(id);
	} else if is_guest {
		// Originals + already built artifacts, and no planner work — the
		// whole rule, and the reason it's one call: see
		// `DB::public_version_path`. Deliberately reached before the
		// transform gate below, which only ever mattered because the public
		// path used to be able to queue at all.
		let resolved = db
			.read()
			.unwrap()
			.public_version_path(id, &(&version).into())
			.map_err(version_error)?;
		path = resolved.0;
		is_final = resolved.1;
	} else if version_empty {
		// If default_version path exists, return that path,
		// or schedule a default_version task and return a stand-in rung
		// (falling back to the original) while it builds
		let resolved = db.write().unwrap().default_version_path(id);
		path = resolved.0;
		is_final = resolved.1;
		upgrade_eta = resolved.2;
	} else {
		// Wait for task, someone wants something specific
		let _ref: VersionReference = (id, (&version).into()).into();
		// Note: bound first so the read guard drops before any await
		let resolved = db.read().unwrap().version_path(_ref);
		match resolved {
			VersionPath::Ready(_path) => path = _path,
			VersionPath::Failed(e) => return Err(version_error(e)),
			VersionPath::Queue(_ref) => {
				// Quality constraints are quantized, so the reachable artifact space
				// per media is finite and the public may trigger those builds.
				// Transforms can't be quantized (`crop=…+10+20` and `+11+20` are
				// legitimately different content), so *creating* one needs an account.
				// Serving an already-built one stays public — share links keep working,
				// because the owner built the artifact by previewing it. Versions our
				// own policy pre-warms (the `ss=1` poster) are exempt: that's our
				// request, not the caller's.
				let ours = db.read().unwrap().wants(id, &_ref.version);
				if user_claims.user == "public" && version.has_transform() && !ours {
					return Err(
						(
							StatusCode::FORBIDDEN,
							"Building a cropped/trimmed version requires an account.",
						)
							.into_response(),
					);
				}
				// The ladder's promise: a display URL never answers with nothing.
				// If any rung of the same family already exists — a smaller build,
				// or a web-safe original — serve it *now* as a stand-in and queue
				// the real build behind it. Only a genuinely cold item still gets
				// the 202-or-wait dance below.
				let standin = db.read().unwrap().standin_path(&_ref);
				let eta = db.read().unwrap().build_eta(id, &_ref.version);
				if let Some(standin) = standin {
					db.write().unwrap().queue((10, _ref).into());
					path = standin;
					is_final = false;
					upgrade_eta = Some(eta);
				} else if eta > plan::LONG_BUILD_SECS {
					// A cold build of a long video takes minutes. Holding the connection
					// toward the route's 600s timeout risks spending all of it and *still*
					// answering an error; queue the work and say when to come back instead.
					db.write().unwrap().queue((10, _ref).into());
					return Err(building_response(eta));
				} else {
					let (sender, receiver) = tokio::sync::oneshot::channel();
					let task = Task::from((10, _ref.clone(), sender));
					db.write().unwrap().queue(task);
					// Answered one way or another: the build's result, the
					// sentence a delete mid-build leaves (`DB::purge_tasks`,
					// MEDIA-5), or a loop that went away
					receiver
						.await
						.map_err(|_| {
							(
								StatusCode::SERVICE_UNAVAILABLE,
								"The conversion went away before it answered — try again.",
							)
								.into_response()
						})?
						.map_err(|e| match e {
							DbError::NotFound => (
								StatusCode::GONE,
								"That file was deleted while I was converting it.",
							)
								.into_response(),
							e => e.into_response(),
						})?;
					path = match db.read().unwrap().version_path(_ref) {
						VersionPath::Ready(_path) => _path,
						_ => {
							return Err(
								(StatusCode::NOT_FOUND, "Version missing after conversion")
									.into_response(),
							);
						},
					};
				}
			},
		}
	}

	let mut file = match tokio::fs::File::open(&path).await {
		Ok(file) => file,
		Err(err) => {
			return Err(
				(StatusCode::NOT_FOUND, format!("File not found: {}", err)).into_response(),
			);
		},
	};

	// The size, hoisted: it is the header seeking depends on (below), and it
	// is also what the record says this read *moved* — which is the whole
	// point of the bytes column, and the reason the write waits for a
	// resolved artifact instead of happening at the top of the handler. A
	// request that never served a byte is not a download.
	let file_size = match file.metadata().await {
		Ok(m) => m.len(),
		Err(err) => {
			return Err(
				(
					StatusCode::INTERNAL_SERVER_ERROR,
					format!("Stat error: {err}"),
				)
					.into_response(),
			);
		},
	};
	let log_get = |bytes: u64| {
		log_actor_id_bytes("media_get", ip.0, &user_claims.user, id.inner(), bytes)
	};

	let mut buf = [0u8; 64];
	if let Ok(_buf_size) = file.read(&mut buf).await {
		// Back to the start for the body. A seek that fails is an answer,
		// not a panic that takes the connection's task with it
		if let Err(err) = file.rewind().await {
			return Err(
				(
					StatusCode::INTERNAL_SERVER_ERROR,
					format!("Read error: {err}"),
				)
					.into_response(),
			);
		}
		let _type = infer::get(&buf);

		let mut headers = HeaderMap::new();
		headers.insert(
			header::CONTENT_TYPE,
			HeaderValue::from_str(match _type {
				Some(_type) => _type.mime_type(),
				None => "text/plain",
			})
			.unwrap_or_else(|_| HeaderValue::from_static("text/plain")),
		);
		// Version URLs are content-hashed, so a resolved artifact can be pinned
		// forever (`immutable` also skips revalidation on back/forward). A
		// fallback-while-building must not be cached at all — `no-store`,
		// since these bytes never mean this URL for long. Note the browser
		// *still* reuses a same-document image by URL regardless of any
		// cache header; the viewer works around that pin with its own
		// upgrade list (Media.svelte).
		headers.insert(
			header::CACHE_CONTROL,
			HeaderValue::from_static(if is_final {
				"public, max-age=31536000, immutable"
			} else {
				"no-store"
			}),
		);
		// A stand-in says when to look again, so a viewer can upgrade in place
		// instead of keeping the small rung until the next visit
		if let Some(eta) = upgrade_eta {
			let secs = (eta.ceil().max(1.) as u64).min(300);
			headers.insert(X_UPGRADE_ETA, HeaderValue::from(secs));
		}
		// `type=auto` is the one query whose *answer* depends on a request header,
		// so it's the one URL that isn't content-addressed by itself. Without this,
		// a shared cache would hand a webp to a client that can't read one.
		if negotiated {
			headers.insert(header::VARY, HeaderValue::from_static("accept"));
		}

		// Hand the bytes to nginx when it's configured to take them: native
		// `sendfile()` + range handling, and no Rust task babysitting a slow
		// download. Deliberately after the sniff — cache filenames are bare
		// hashes, so nginx would type every artifact `application/octet-stream`.
		//
		// Not for a negotiated response: nginx keeps `Content-Type` and
		// `Cache-Control` across an internal redirect but *drops* `Vary` (verified
		// against nginx 1.30), and a `Vary`-less negotiated response is a cache
		// poisoning waiting to happen. `auto` is thumbnails; sendfile buys nothing
		// there anyway. Nor for a ladder stand-in: the redirect would drop
		// `x-upgrade-eta` too, and a stand-in is transient by definition.
		let accel = accel_uri(&path)
			.filter(|_| !negotiated && upgrade_eta.is_none())
			// A URI we can't put in a header means we stream it, not that we fail
			.and_then(|uri| HeaderValue::from_str(&uri).ok());
		if let Some(uri) = accel {
			headers.insert(X_ACCEL_REDIRECT, uri);
			// The whole file, as far as this process can know: nginx takes the
			// range from here, and a byte count nobody can see is worse than
			// the artifact's own size.
			log_get(file_size);
			// Accept-Ranges/Content-Range are nginx's to set now; ours would
			// describe a body we aren't sending
			return Ok((StatusCode::OK, headers, Body::empty()).into_response());
		}

		headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));

		// The size is also the header seeking depends on: a chunked answer with
		// no Content-Length leaves the player guessing where the file ends — and
		// after a fallback→artifact switch under this URL, Firefox guesses the
		// *old* size and asks for bytes the new file doesn't have.
		headers.insert(header::CONTENT_LENGTH, HeaderValue::from(file_size));

		// 64 KiB reads instead of the 8 KiB default: video range requests are
		// the hot path here, and syscall churn is the whole cost
		const BUF: usize = 64 * 1024;

		let full_response = |file, headers: &HeaderMap| {
			log_get(file_size);
			// // convert the `AsyncRead` into a `Stream`
			let stream = ReaderStream::with_capacity(file, BUF);
			// // convert the `Stream` into an `axum::body::HttpBody`
			let body = Body::from_stream(stream);

			Ok((StatusCode::OK, headers.clone(), body).into_response())
		};

		if let Some(TypedHeader(range)) = range {
			let last_byte = file_size.saturating_sub(1);
			let byte_bounds = range
				.satisfiable_ranges(file_size)
				.map(|(a, b)| {
					(
						match a {
							Unbounded => 0,
							Included(v) => v,
							Excluded(v) => v.saturating_add(1),
						},
						// A last-byte-pos past the end means "through the end" (RFC 7233)
						match b {
							Unbounded => last_byte,
							Included(v) => v.min(last_byte),
							Excluded(v) => v.saturating_sub(1).min(last_byte),
						},
					)
				})
				.collect::<Vec<_>>();
			// If bounds are empty or span the whole file, return whole file
			if byte_bounds.is_empty()
				|| (byte_bounds[0].0 == 0 && byte_bounds[0].1 == last_byte)
			{
				return full_response(file, &headers);
			}

			// Only single ranges are served; multi-range would require a multipart/byteranges body
			if byte_bounds.len() > 1 {
				return Err(
					(StatusCode::RANGE_NOT_SATISFIABLE, [(
						header::CONTENT_RANGE,
						format!("bytes */{file_size}"),
					)])
						.into_response(),
				);
			}

			let (start, end) = byte_bounds[0];
			// `satisfiable_ranges` (headers 0.4) only vets *suffix* ranges
			// (`bytes=-N`); a start past the file sails through. And that request
			// really arrives: this URL serves the original as a stand-in while the
			// default version builds, so a player that buffered against the big
			// original keeps asking the smaller finished artifact for offsets it
			// doesn't have. The RFC's answer is a 416 the player can recover from;
			// the underflow's answer was a panic — a dead connection, nginx's 502.
			if start > end {
				return Err(
					(StatusCode::RANGE_NOT_SATISFIABLE, [(
						header::CONTENT_RANGE,
						format!("bytes */{file_size}"),
					)])
						.into_response(),
				);
			}

			// Seek to the range and stream only those bytes, no full-file buffering
			let len = end - start + 1;
			if let Err(err) = file.seek(std::io::SeekFrom::Start(start)).await {
				return Err(
					(
						StatusCode::INTERNAL_SERVER_ERROR,
						format!("Seek error: {err}"),
					)
						.into_response(),
				);
			}
			let body = Body::from_stream(ReaderStream::with_capacity(file.take(len), BUF));
			headers.insert(
				header::CONTENT_RANGE,
				HeaderValue::from_str(&format!("bytes {start}-{end}/{file_size}"))
					.expect("Range header is always valid ASCII"),
			);
			// A 206's length is the slice's, not the file's
			headers.insert(header::CONTENT_LENGTH, HeaderValue::from(len));

			// A range moved the slice, not the file: a video scrubbed through in
			// twenty seeks moved twenty slices, and the sum of them is the truth.
			log_get(len);
			Ok((StatusCode::PARTIAL_CONTENT, headers, body).into_response())
		} else {
			full_response(file, &headers)
		}
	} else {
		Err((StatusCode::NO_CONTENT, "Error reading file?".to_string()).into_response())
	}
}

/// The internal nginx URI for a resolved file, when `MEDIA_XACCEL` says to use
/// one.
///
/// Two roots, because originals and artifacts are two folders — and splitting
/// them across volumes (HDD originals, SSD cache) is the supported storage
/// tiering, so one `alias` could never cover both. Everything that decides *what*
/// to serve — planning, authorization, waiting on a build — still happens here;
/// only the byte-pushing moves.
fn accel_uri(path: &std::path::Path) -> Option<String> {
	accel_uri_with(MEDIA_XACCEL.as_ref()?, path)
}

/// [`accel_uri`] with the prefix passed in, so it's testable without the
/// env-decided static.
///
/// The URI carries the file's whole path *under its root* — originals live
/// in the blob store's fanout (`blobs/ab/cd/<hex>`) now, and nginx's
/// `alias` maps everything after the location prefix, subdirs included.
fn accel_uri_with(prefix: &str, path: &std::path::Path) -> Option<String> {
	let rel = if let Ok(rel) = path.strip_prefix(MEDIA_FOLDER.as_str()) {
		format!("original/{}", rel.to_str()?)
	} else if let Ok(rel) = path.strip_prefix(CACHE_FOLDER.as_str()) {
		format!("cache/{}", rel.to_str()?)
	} else {
		return None;
	};
	// Proquint ids, blake3 hex and the fanout's hex pairs, `/` only between
	// components — nothing needing percent-encoding. A path that somehow
	// isn't shaped like that falls back to streaming rather than a URI we
	// can't vouch for.
	if rel.split('/').any(|part| {
		part.is_empty()
			|| !part
				.chars()
				.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
	}) {
		return None;
	}
	Some(format!("{prefix}{rel}"))
}

/// A build we predict will take a while: queued, with an honest "come back in N".
///
/// `202` and not `503`: the request is fine, the answer just isn't ready. The
/// body is for humans; `<img>`/`<video>` see an empty-bodied non-200 and fire
/// `error`, which is why the frontend re-probes the URL to find out *why*
/// (`Media.svelte`).
fn building_response(eta: f32) -> Response {
	let secs = (eta.ceil().max(1.) as u64).min(300);
	(
		StatusCode::ACCEPTED,
		[
			(header::RETRY_AFTER, secs.to_string()),
			// Never cache a "not yet" — the URL is about to mean something else
			(header::CACHE_CONTROL, "no-store".to_string()),
		],
		format!("Building this version, about {secs}s. Retry then."),
	)
		.into_response()
}

/// An unsatisfiable version is a *request* error, not a server fault.
///
/// "No converter for 'application/pdf' on this server", "page 9 of a 1-page
/// document" and "can't turn a png into a video" are all deterministic answers
/// about the URL that was asked for — answering 500 would tell browsers,
/// proxies and monitoring that we're broken and the request is worth retrying.
fn version_error(e: DbError) -> Response {
	match e {
		DbError::Custom(msg) => (StatusCode::BAD_REQUEST, msg).into_response(),
		other => other.into_response(),
	}
}

/// A delete's answer: what happened — and, when the record survives its
/// owner, who still points at it, so "kept" arrives explained.
#[derive(Serialize)]
pub struct MediaDeleted {
	#[serde(flatten)]
	pub media: Media,
	/// The record is gone: no owner and no referrer remained. Its bytes
	/// went with it, unless a twin record from before dedup still holds
	/// them — then they are that record's now.
	pub removed: bool,
	/// The delete-safety answer: what still points here ("a note and an
	/// album still point here"), rendered by whoever asked.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub referenced_by: Vec<ClaimSource>,
	/// The names under `tree/` that came off with the bytes
	/// (`DB::unfile`) — `tree/videos/2026/06/clip.mp4`, and any folder
	/// that left empty, `tree/videos/2026/06/` — so the asker can say
	/// where it was filed. `hosts/` names stay as provenance.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub unfiled: Vec<String>,
}

/// Deletes a removed record's bytes: every cache artifact, and the
/// original — unless another record still holds those bytes (a twin from
/// before dedup checked under the lock, a legacy file that hashed to known
/// bytes, a record born since the delete), in which case the blob is
/// theirs now and stays. Answers whether the original went.
async fn remove_media_files(
	db: &LockedAtomic<DB>,
	media: &Media,
) -> Result<bool, DbError> {
	let cache = std::path::Path::new(CACHE_FOLDER.as_str());
	let removes = media
		.versions
		.iter()
		.map(|version| {
			tokio::fs::remove_file(
				cache.join(VersionReference::from((media.id, version.0.clone())).filename_out()),
			)
		})
		.collect::<Vec<_>>();

	// The original: under the guard, so the tenant check and the unlink
	// are one step (MEDIA-1b) — `DB::release_blob`. A record from before
	// the store has a flat file of its own, nobody's to share.
	let original = match media.meta.b3() {
		Some(b3) => db.read().unwrap().release_blob(&b3),
		None => std::fs::remove_file(media.original_path())
			.map(|_| true)
			.map_err(|_| DbError::from("File not found")),
	};

	join_all(removes).await;
	original
}

pub async fn media_delete(
	Path(id): Path<MediaId>,
	ip: ClientIp,
	Extension(user_claims): Extension<UserClaims>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(tx_resource): Extension<ResourceSender>,
) -> Result<impl IntoResponse, DbError> {
	let deleted = db.write().unwrap().del(id, &user_claims.user)?;
	// The row is durable already; this wakes the debounced seal
	crate::serve::conf().notify_saved();

	log_actor_id("media_del", ip.0, &user_claims.user, id.inner());

	// Notify, same as an upload would
	tx_resource
		.send(("media", [user_claims.user.to_owned()].into()).into())
		.ok();

	match deleted {
		// Others still want this media — owners, or referrers (a note, an
		// album) — so only our ownership was removed and the bytes stay.
		None => {
			let (media, referenced_by) = {
				let db = db.read().unwrap();
				let media = db.get(id).map(Media::from).ok_or(DbError::NotFound)?;
				(media, db.referenced_by(id))
			};
			Ok(Json(MediaDeleted {
				media,
				removed: false,
				referenced_by,
				unfiled: vec![],
			}))
		},
		// No owners left: remove all files, and the names the tree gave
		// them — a name pointing at nothing is the worse answer
		Some(media) => {
			let media = Media::from(media);
			let bytes_gone = remove_media_files(&db, &media).await?;
			// Names point at bytes, not records: they come off only when
			// the bytes did
			let unfiled = match media.meta.b3() {
				Some(b3) if bytes_gone => {
					let mut db = db.write().unwrap();
					let paths = db.unfile(&b3);
					if !paths.is_empty() {
						db.flush_tree(&user_claims.user);
					}
					paths
				},
				_ => vec![],
			};
			if !unfiled.is_empty() {
				tx_resource.send("tree".into()).ok();
			}
			Ok(Json(MediaDeleted {
				media,
				removed: true,
				referenced_by: vec![],
				unfiled,
			}))
		},
	}
}

/// The backlinks read: what still points at `id`. Owner-only, like every
/// other question about an unshared record.
pub async fn media_refs(
	Path(id): Path<MediaId>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(db): Extension<LockedAtomic<DB>>,
) -> Result<impl IntoResponse, DbError> {
	let db = db.read().unwrap();
	db.get(id).ok_or(DbError::NotFound)?;
	if !db.is_owner(id, &user_claims.user) {
		return Err(DbError::AuthError);
	}
	Ok(Json(db.referenced_by(id)))
}

/// How many ids one batched refs ask may carry.
const REFS_BATCH_CAP: usize = 512;

/// A batched backlinks ask: which media ids to look up.
#[derive(Deserialize)]
pub struct RefsIn {
	ids: Vec<MediaId>,
}

/// [`media_refs`], batched (`POST /kurji/refs`): answers
/// `{id: [ClaimSource, …]}` for every asked id the caller owns that
/// anything still points at. Ids that aren't theirs — or aren't known —
/// drop silently, and empty answers drop too.
pub async fn media_refs_batch(
	Extension(user_claims): Extension<UserClaims>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Json(body): Json<RefsIn>,
) -> Result<impl IntoResponse, Response> {
	if user_claims.user == "public" {
		return Err(DbError::AuthError.into_response());
	}
	if body.ids.len() > REFS_BATCH_CAP {
		return Err(
			(
				StatusCode::BAD_REQUEST,
				format!("At most {REFS_BATCH_CAP} ids per ask."),
			)
				.into_response(),
		);
	}
	let db = db.read().unwrap();
	let mut out = serde_json::Map::new();
	for id in body.ids {
		if !db.is_owner(id, &user_claims.user) {
			continue;
		}
		let refs = db.referenced_by(id);
		if refs.is_empty() {
			continue;
		}
		out.insert(id.to_quint(), serde_json::json!(refs));
	}
	Ok(Json(serde_json::Value::Object(out)))
}

/// The caretaker's numbers (`GET /kurji/breakdown`): household bytes by
/// place, person and machine. Admins only — this door sees every user.
pub async fn breakdown(
	ip: ClientIp,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	if !user_claims.is_admin() {
		return Err(DbError::AuthError);
	}
	log_actor("media_breakdown", ip.0, &user_claims.user);
	Ok(Json(db.read().unwrap().breakdown()))
}

/// One referrer's statement, from [`crate::db::DB::reconcile_claims`]'s
/// point of view: which media each of the caller's records references.
#[derive(Deserialize)]
pub struct ClaimsIn {
	/// This is everything I reference — drop what I no longer say.
	#[serde(default)]
	full: bool,
	refs: std::collections::HashMap<String, std::collections::BTreeSet<MediaId>>,
	/// The subset of my source ids whose records are publicly readable —
	/// the share closure's media half (`DB::reconcile_public`). Same
	/// semantics as `refs` + `full`: with `full: true` the set is
	/// authoritative, and absent means none are.
	#[serde(default)]
	public: Option<std::collections::BTreeSet<String>>,
}

/// The reference registry's write door: `service` states its referrers.
///
/// Proof is a service token ([`auth::service`]) — minted with the box's
/// own key, so only something on this box can speak here. A login token
/// carries the wrong audience and is refused, whoever holds it.
pub async fn claims_post(
	Path(service): Path<String>,
	ip: ClientIp,
	headers: HeaderMap,
	Extension(db): Extension<LockedAtomic<DB>>,
	Json(body): Json<ClaimsIn>,
) -> Result<impl IntoResponse, DbError> {
	if auth::service::from_headers(&headers).as_deref() != Some(service.as_str()) {
		return Err(DbError::AuthError);
	}

	let named: std::collections::BTreeSet<String> = body.refs.keys().cloned().collect();
	let removed = db
		.write()
		.unwrap()
		.reconcile_claims(&service, body.refs, body.full);
	// The grants ride the same statement: authoritative under `full`
	// (absent = none are public), incremental otherwise — and an
	// incremental call that says nothing about `public` changes nothing.
	if body.full || body.public.is_some() {
		db.write().unwrap().reconcile_public(
			&service,
			&named,
			body.public.unwrap_or_default(),
			body.full,
		);
		log_actor("media_public_set", ip.0, &service);
	}
	// A reconcile is many statements on the batch lane — one fsync here,
	// and a nudge so the debounced seal follows in seconds
	db.read().unwrap().persist_barrier();
	crate::serve::conf().notify_saved();

	// Records whose last reason to exist was a claim that just went: the
	// registry is a GC root, and this is the sweep.
	for media in &removed {
		let media = Media::from(media.clone());
		log_actor_id("media_claim_gc", ip.0, &service, media.id.inner());
		remove_media_files(&db, &media).await.ok();
	}

	Ok(Json(serde_json::json!({ "removed": removed.len() })))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct MediaPatch {
	name: Option<String>,
	/// Publish/unpublish as a share link ([`Media::shared`]) — a custody
	/// fact of its own now, settable on any record.
	///
	/// Owner-only, like every other patch here: publishing somebody
	/// else's file is not a thing.
	shared: Option<bool>,
	/// The retired wire word (`docs/kurji.md`: "curated now means: in
	/// somebody's view"): `curated` puts it on the counter, `kept` takes
	/// it back off. Kept working for an app already out there — send
	/// [`Self::counted`] instead; when a body carries both, `counted`
	/// wins and this is ignored.
	tier: Option<TierKind>,
	/// The hand's verb, its honest word: on the counter
	/// ([`DB::put_on_the_counter`], `docs/kurji.md`) — gallery-visible,
	/// quota'd, zero bytes move, warmth follows demand — or off it.
	/// `shared` no longer moves with this; it's a fact of its own. The
	/// word to send; `tier` is the compat spelling it superseded.
	counted: Option<bool>,
	/// The date ladder's hand-set rung (`crate::db::taken`): `{"ts": …}`
	/// sets when this was taken, on your word; `null` clears it and puts
	/// the record back on the ladder (capture metadata, the name, else
	/// undated). Left out, the date is untouched.
	#[serde(deserialize_with = "de_taken_set")]
	taken: Option<Option<TakenSet>>,
}

/// A told date, as the patch spells it.
#[derive(Deserialize)]
pub struct TakenSet {
	/// Seconds since epoch.
	ts: i64,
}

/// Keeps "left out" apart from `null`: serde folds a present `null` into
/// an absent `Option`, and here they mean different things.
fn de_taken_set<'de, D: serde::Deserializer<'de>>(
	d: D,
) -> Result<Option<Option<TakenSet>>, D::Error> {
	Option::<TakenSet>::deserialize(d).map(Some)
}

pub async fn media_patch(
	Path(id): Path<MediaId>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(tx_resource): Extension<ResourceSender>,
	Extension(user_claims): Extension<UserClaims>,
	for_user: Option<Extension<crate::librarian::ForUser>>,
	Json(media_patch): Json<MediaPatch>,
) -> Result<impl IntoResponse, Response> {
	// The librarian's hand (`librarian::for_user`) dates, and does nothing
	// else: a name, a share or a counted flip is a person's to set
	if for_user.is_some() {
		let dates_only = media_patch.taken.is_some()
			&& media_patch.name.is_none()
			&& media_patch.shared.is_none()
			&& media_patch.tier.is_none()
			&& media_patch.counted.is_none();
		if !dates_only {
			return Err(
				(
					StatusCode::FORBIDDEN,
					"The librarian's hand sets dates, nothing else.",
				)
					.into_response(),
			);
		}
	}
	{
		let db = db.read().unwrap();
		db.get(id).ok_or(DbError::NotFound.into_response())?;
		if !db.is_owner(id, &user_claims.user) {
			return Err(DbError::AuthError.into_response());
		}
	}
	// A date is believed within the ladder's bounds, like every rung —
	// refused before anything else lands, so a bad date changes nothing
	let taken = match media_patch.taken {
		None => None,
		Some(None) => Some(None),
		Some(Some(TakenSet { ts })) => Some(Some(taken::told(ts).ok_or_else(|| {
			(
				StatusCode::BAD_REQUEST,
				"That date's outside what I'll believe.",
			)
				.into_response()
		})?)),
	};
	// The flip first, so `{"counted": true, "shared": true}` promotes and
	// publishes in one statement. `counted` is the honest word; `tier` is
	// the compat spelling an app already out there still sends — a body
	// carrying both trusts `counted` and ignores `tier`.
	let counted = media_patch
		.counted
		.or(media_patch.tier.map(|kind| kind == TierKind::Curated));
	if let Some(counted) = counted {
		db.write()
			.unwrap()
			.put_on_the_counter(id, counted)
			.map_err(IntoResponse::into_response)?;
	}

	// The fields themselves live in `DB::patch` (M0b), so the change, its
	// row and its journal entry are one motion — the wall included
	let media = db
		.write()
		.unwrap()
		.patch(
			id,
			media_patch.name.map(|v| sanitize_filename(&v)),
			media_patch.shared,
			taken,
		)
		.map_err(IntoResponse::into_response)?;
	// The rows are durable already; this wakes the debounced seal
	crate::serve::conf().notify_saved();

	// Notify the item and the views (name is searchable, the timeline
	// pages on the date)
	let users = [user_claims.user.to_owned()].into();
	tx_resource
		.send((format!("media/{id}").as_str(), users).into())
		.ok();
	tx_resource
		.send(("media", [user_claims.user.to_owned()].into()).into())
		.ok();

	Ok(Json(media))
}

use futures::StreamExt;

/// Pull a filename out of a `Content-Disposition` header. Handles the RFC 5987
/// extended form (`filename*=UTF-8''<pct-encoded>`) and the legacy ASCII
/// `filename="..."`; the extended form wins when both are present.
fn filename_from_disposition(value: &str) -> Option<String> {
	let value = value.trim();
	if let Some(rest) = value
		.find("filename*=")
		.map(|i| &value[i + "filename*=".len()..])
	{
		// `filename*=charset'lang'value` — the value is after the second `'`
		let rest = rest.split(';').next()?.trim();
		let encoded = rest.splitn(3, '\'').nth(2)?;
		return Some(percent_decode_utf8(encoded));
	}
	if let Some(rest) = value
		.find("filename=")
		.map(|i| &value[i + "filename=".len()..])
	{
		let rest = rest.split(';').next()?.trim();
		let name = rest
			.strip_prefix('"')
			.and_then(|r| r.strip_suffix('"'))
			.unwrap_or(rest);
		return Some(name.to_string());
	}
	None
}

/// Percent-decodes UTF-8 (`%xx` → bytes, then lossy). No crate, no allocation
/// beyond the one `String`.
pub(crate) fn percent_decode_utf8(s: &str) -> String {
	fn hex(b: u8) -> Option<u8> {
		match b {
			b'0'..=b'9' => Some(b - b'0'),
			b'a'..=b'f' => Some(b - b'a' + 10),
			b'A'..=b'F' => Some(b - b'A' + 10),
			_ => None,
		}
	}
	let bytes = s.as_bytes();
	let mut out = Vec::with_capacity(bytes.len());
	let mut i = 0;
	while i < bytes.len() {
		if bytes[i] == b'%' && i + 2 < bytes.len() {
			if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
				out.push((h << 4) | l);
				i += 3;
				continue;
			}
		}
		out.push(bytes[i]);
		i += 1;
	}
	String::from_utf8_lossy(&out).into_owned()
}

/// Light cleanup for a stored filename: take the leaf (strip any path), drop
/// control chars, cap length. Keeps case, unicode and the extension — this is
/// a display label, not an identifier, so it stays legible.
pub(crate) fn sanitize_filename(name: &str) -> String {
	let leaf = name.rsplit(|c| c == '/' || c == '\\').next().unwrap_or("");
	let cleaned: String = leaf
		.trim()
		.chars()
		.filter(|c| !c.is_control())
		.take(200)
		.collect();
	cleaned.trim().to_string()
}

/// Body arrives, we write to disk and return id
///
/// Conversion happens after.
pub async fn media_post(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(tx_resource): Extension<ResourceSender>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	headers: HeaderMap,
	body: Body,
) -> Result<impl IntoResponse, impl IntoResponse> {
	let name = headers
		.get(header::CONTENT_DISPOSITION)
		.and_then(|v| v.to_str().ok())
		.and_then(filename_from_disposition)
		.map(|n| sanitize_filename(&n))
		.unwrap_or_default();
	let legacy_row = db.read().unwrap().allow_public_post;
	if user_claims.user == "public" && !kurji::guest_posts(legacy_row) {
		// body.count().await;
		return Err((
			StatusCode::FORBIDDEN,
			"Public isn't allowed to upload.".to_string(),
		));
	}

	let path = std::path::Path::new(MEDIA_FOLDER.as_str());
	if !path.exists() {
		tokio::fs::create_dir(&path).await.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Couldn't create media folder: {e}"),
			)
		})?;
		info!("Created media folder at '{}'.", path.to_string_lossy());
	}

	const MB: u64 = 1024 * 1024;
	// One number with the plane's: must match `config/routes.toml`'s
	// `max_body = "200M"` (nginx's M is MiB). On a no-nginx door (the app
	// `--bundled`, a family box) this mid-stream check is the only ceiling
	// — the raw `Body` extractor bypasses axum's `DefaultBodyLimit` — and
	// progra's bundle echo rides this door too, so bundles up to the
	// plane's cap land natively.
	const MAX_ALLOWED_MEDIA_SIZE: u64 = 200 * MB;

	let stats = db.read().unwrap().user_stats(&user_claims.user);
	// info!(
	// 	"Stats for {} are {}",
	// 	&user_claims.user,
	// 	serde_json::to_string(&stats).unwrap()
	// );

	if user_claims.media_limit > 0 && stats.size >= user_claims.media_limit {
		// body.count().await;
		log_actor("media_post_limit_error", ip.0, &user_claims.user);
		log::error!(
			"{} reached his limit of {} MB",
			user_claims.user,
			user_claims.media_limit / MB
		);
		return Err((
			StatusCode::FORBIDDEN,
			format!(
				"You've reached your limit of {} MB.
				\nContact your admin for a limit upgrade or optimize some of your media.",
				user_claims.media_limit / MB
			),
		));
	}

	let id = db.read().unwrap().new_id();
	// Written with a `.part` suffix first so a crash never leaves a file that looks complete,
	// and so the final rename is atomic
	let temp_path = path.join(format!("{}.part", id.to_quint()));

	// Streams the body to disk while hashing it, the partial file is removed on any failure
	let write_result = async {
		let mut file = tokio::fs::File::create(&temp_path).await.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Create error: {e}"),
			)
		})?;

		let mut hasher = blake3::Hasher::new();
		let mut size: u64 = 0;
		let mut body = body.into_data_stream();
		while let Some(chunk) = body.next().await {
			let mut chunk =
				chunk.map_err(|e| (StatusCode::BAD_REQUEST, format!("Body error: {e}")))?;
			// info!("write chunk {}", chunk.len());
			size += chunk.len() as u64;
			if size >= MAX_ALLOWED_MEDIA_SIZE {
				return Err((
					StatusCode::PAYLOAD_TOO_LARGE,
					format!("Body > {} MB", MAX_ALLOWED_MEDIA_SIZE / MB),
				));
			}
			hasher.update(&chunk);
			file.write_buf(&mut chunk).await.map_err(|e| {
				(
					StatusCode::INTERNAL_SERVER_ERROR,
					format!("Write error: {e}"),
				)
			})?;
		}
		// info!("write total {}", size);
		file.sync_all().await.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Sync error: {e}"),
			)
		})?;
		Ok::<_, (StatusCode, String)>((size, hasher.finalize()))
	}
	.await;

	let (size, hash) = match write_result {
		Ok(v) => v,
		Err(err) => {
			tokio::fs::remove_file(&temp_path).await.ok();
			log_actor("media_post_error", ip.0, &user_claims.user);
			return Err(err);
		},
	};
	let b3 = BlobHash::from(hash);

	// Dedup: identical content already stored? Reuse it, adding this user
	// as an owner. The look-up and the join are two guards apart, and the
	// record can leave in between — its last owner deleting it (MEDIA-1b):
	// then this upload *is* the bytes' record, and goes on below with the
	// temp it still has. Note: bound first so the read guard drops before
	// any await
	let existing = db.read().unwrap().get_by_hash(&b3);
	let joined = if let Some(existing) = existing {
		let existing_id = existing.read().unwrap().id;
		// Fill an empty name from this upload's filename — don't overwrite a
		// name an owner already set. Through `DB::patch`, so the spine and
		// the journal see it too.
		let filled_name = if !name.is_empty() && existing.read().unwrap().name.is_empty() {
			db.write()
				.unwrap()
				.patch(existing_id, Some(name.clone()), None, None)
				.is_ok()
		} else {
			false
		};
		db.write()
			.unwrap()
			.add_owner(existing_id, user_claims.user.clone())
			.map(|media| (existing_id, media, filled_name))
	} else {
		None
	};
	if let Some((existing_id, media, filled_name)) = joined {
		// The blob is that record's, and this upload co-owns it now: no
		// last-owner delete can reach it, and the temp has nothing to add
		tokio::fs::remove_file(&temp_path).await.ok();
		let media = media.read().unwrap().clone();
		db.read().unwrap().persist_barrier();
		crate::serve::conf().notify_saved();

		// Notify
		tx_resource
			.send(("media", [user_claims.user.to_owned()].into()).into())
			.ok();
		if filled_name {
			tx_resource
				.send(
					(
						format!("media/{existing_id}").as_str(),
						[user_claims.user.to_owned()].into(),
					)
						.into(),
				)
				.ok();
		}

		log_actor_id_bytes(
			"media_post",
			ip.0,
			&user_claims.user,
			existing_id.inner(),
			size,
		);

		return Ok(Json(media));
	}

	// Land in the content-addressed store: fanout dirs, write-once,
	// verified — see `db::blobs`. Blocking fs work (a rehash), so off the
	// runtime. The temp stays when the store already had the bytes; it is
	// settled under the add's guard below.
	let landed = {
		let temp_path = temp_path.clone();
		tokio::task::spawn_blocking(move || blobs::land(&temp_path, &b3))
			.await
			.map_err(|e| {
				(
					StatusCode::INTERNAL_SERVER_ERROR,
					format!("Land error: {e}"),
				)
			})?
			.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?
	};

	// Probe once, here, so every later request can be planned without IO
	// — off the copy that is this door's own, which nobody can unlink
	// under it. ffprobe blocks, keep it off the runtime.
	let own = landed.own().to_path_buf();
	let mut meta = FileMeta::from_path_parts(&own, Some(b3), Some(size));
	{
		let mime = meta._type.clone();
		let exif = meta.exif.clone();
		meta.probe = tokio::task::spawn_blocking(move || {
			// A whole-file container's EXIF isn't retained
			// (`meta::EXIF_RETAIN_MAX`) — take the transient look for this
			// one probe, dropped with it
			let exif = exif.or_else(|| Exif::transient_from_path(&own));
			probe::probe_path(&own, &mime, exif.as_ref())
		})
		.await
		.ok()
		.flatten();
	}

	// The date ladder, at the door: the fresh probe's capture date, or a
	// name pattern — never mtime (`crate::db::taken`)
	let taken = crate::db::taken::derive(&meta, &name);
	let media = {
		let mut db = db.write().unwrap();
		let media = db.add(
			Media {
				id,
				name,
				meta,
				taken,
				// What it came in with: one drag-and-drop is one batch — what
				// "came in together" means to the librarian — and, for a dropped
				// folder, where in it this file sat
				arrival: Some(
					crate::db::Arrival::dropped(crate::db::Arrival::batch_of(&headers))
						.along(crate::db::Arrival::path_of(&headers)),
				),
				..Default::default()
			},
			user_claims.user.clone(),
		);
		// The store's last word, under the same guard as the record
		// (MEDIA-1b): the kept temp steps in where the blob went, or goes
		if let Err(e) = blobs::settle(&landed) {
			log::error!("Couldn't settle the upload's temp for {}: {e}", b3.hex());
		}
		media
	};
	let media = media.read().unwrap().clone();
	// The add rode the batch lane — durable before the 200 says so
	db.read().unwrap().persist_barrier();
	crate::serve::conf().notify_saved();

	// Notify
	tx_resource
		.send(("media", [user_claims.user.to_owned()].into()).into())
		.ok();

	// The record's id, not the one minted above: an add that found its
	// bytes already on record answers with that record
	log_actor_id_bytes(
		"media_post",
		ip.0,
		&user_claims.user,
		media.id.inner(),
		size,
	);

	Ok(Json(media))
}

pub async fn stats(
	Extension(db): Extension<LockedAtomic<DB>>,
	// Extension(user_claims): Extension<UserClaims>,
) -> impl IntoResponse {
	Json(DBStats::from(&*db.read().unwrap()))
}

#[cfg(test)]
mod tests {
	use std::{
		fs,
		net::{IpAddr, Ipv4Addr},
		sync::{Arc, RwLock},
	};

	use super::*;
	use crate::db::{meta::FileMeta, version::VersionString};

	fn test_ip() -> ClientIp { ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST)) }

	fn user(name: &str) -> UserClaims {
		UserClaims {
			user: name.into(),
			..Default::default()
		}
	}

	/// A png owned by `alice`, with its original written to `MEDIA_FOLDER`
	fn seed(db: &LockedAtomic<DB>, id: u64, shared: bool) -> MediaId {
		// …which defaults to a path relative to the cwd, i.e. the source tree
		crate::test_env::init();
		// Keep test vreji logging out of the dev database
		crate::test_env::log_db();

		let data = vec![id as u8, 1, 2, 3];
		let mut meta = FileMeta::from(&data);
		meta._type = "image/png".into();
		let media = db.write().unwrap().add(
			Media {
				id: id.into(),
				shared,
				meta,
				..Default::default()
			},
			"alice".into(),
		);
		let id = media.read().unwrap().id;
		let path = db.read().unwrap().original_path(id);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(&path, &data).unwrap();
		id
	}

	async fn get(
		db: &LockedAtomic<DB>,
		id: MediaId,
		as_user: &str,
		query: MediaQuery,
	) -> Response {
		media_get(
			Path(id),
			None,
			test_ip(),
			HeaderMap::new(),
			Query(query),
			Extension(db.clone()),
			Extension(user(as_user)),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_or_else(|e| e)
	}

	fn version(v: &str) -> MediaQuery {
		MediaQuery {
			raw: None,
			version: VersionString::from(v).to_version().unwrap(),
		}
	}

	/// MEDIA-1 at the door: two records hold one blob (a journal from
	/// before the add checked under the lock replays them that way).
	/// Deleting either leaves the other's bytes readable; only the last
	/// tenant takes the file with it.
	#[tokio::test]
	async fn deleting_one_tenant_of_a_blob_keeps_the_bytes_for_the_other() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let a = seed(&db, 1, false); // alice's, bytes on disk
		let data = vec![1u8, 1, 2, 3]; // what `seed` wrote
		let mut meta = FileMeta::from(&data);
		meta._type = "image/png".into();
		let b = MediaId::from(2u64);
		db.write().unwrap().apply(&crate::db::oplog::Op::MediaAdd {
			media: Box::new(Media {
				id: b,
				meta,
				..Default::default()
			}),
			owner: "bob".into(),
		});
		let blob = db.read().unwrap().original_path(a);
		assert_eq!(
			blob,
			db.read().unwrap().original_path(b),
			"one blob, two records"
		);
		assert!(blob.exists());
		let (tx, _rx) = tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);

		let deleted = media_delete(
			Path(a),
			test_ip(),
			Extension(user("alice")),
			Extension(db.clone()),
			Extension(tx.clone()),
		)
		.await;
		assert!(deleted.is_ok(), "alice's delete is answered");
		assert!(db.read().unwrap().get(a).is_none(), "her record went");
		assert!(blob.exists(), "bob's record still holds these bytes");
		let r = get(&db, b, "bob", MediaQuery {
			raw: Some("true".into()),
			..Default::default()
		})
		.await;
		assert_eq!(r.status(), StatusCode::OK);
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_eq!(&body[..], &data[..], "readable, byte for byte");

		// The last tenant takes the bytes with it
		let deleted = media_delete(
			Path(b),
			test_ip(),
			Extension(user("bob")),
			Extension(db.clone()),
			Extension(tx),
		)
		.await;
		assert!(deleted.is_ok(), "bob's delete is answered");
		assert!(!blob.exists(), "nobody holds them now");
	}

	/// MEDIA-1b: bytes land while the store already holds them (another
	/// record's), their last tenant deletes them before the newcomer's
	/// record exists, and the newcomer's add finds no row and births a
	/// fresh record. Its bytes must still be there to serve: the door
	/// settles its kept temp under the index lock, which puts it back in
	/// the store when the blob went meanwhile.
	#[tokio::test]
	async fn a_record_born_after_its_bytes_last_tenant_left_still_serves_them() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let a = seed(&db, 71, false);
		let data = vec![71u8, 1, 2, 3]; // what `seed` wrote
		let b3 = FileMeta::from(&data).b3().unwrap();

		// B's door lands the same bytes: the store has them (A's), the temp stays
		let temp = std::path::Path::new(MEDIA_FOLDER.as_str()).join("b_door.part");
		fs::write(&temp, &data).unwrap();
		let landing = blobs::land(&temp, &b3).unwrap();

		// A's last owner deletes, through the door: record and bytes go
		let (tx, _rx) = tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);
		let deleted = media_delete(
			Path(a),
			test_ip(),
			Extension(user("alice")),
			Extension(db.clone()),
			Extension(tx),
		)
		.await;
		assert!(deleted.is_ok());
		assert!(!blobs::path(&b3).exists(), "the last tenant took the file");

		// B's door, under one guard: the record, then the store's last word
		let b = {
			let mut db = db.write().unwrap();
			let mut meta = FileMeta::from(&data);
			meta._type = "image/png".into();
			let b = db
				.add(
					Media {
						id: 72u64.into(),
						meta,
						..Default::default()
					},
					"bob".into(),
				)
				.read()
				.unwrap()
				.id;
			assert!(blobs::settle(&landing).unwrap(), "the temp stepped in");
			b
		};
		let r = get(&db, b, "bob", MediaQuery {
			raw: Some("true".into()),
			..Default::default()
		})
		.await;
		assert_eq!(r.status(), StatusCode::OK);
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_eq!(&body[..], &data[..], "readable, byte for byte");
		assert!(!temp.exists());
	}

	/// MEDIA-6's other half: a seek that fails on the serve path is an
	/// answer, not a panic that kills the connection's task. A named pipe
	/// is the one file a rewind can't do.
	#[tokio::test]
	async fn a_rewind_that_fails_is_an_answer_not_a_dead_task() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 61, false);
		let path = db.read().unwrap().original_path(id);
		crate::test_env::mkfifo(&path);
		// Both ends at once never block (Linux); a writer present lets the
		// handler's own open through, and the bytes give its sniff a read
		let mut keeper = fs::OpenOptions::new()
			.read(true)
			.write(true)
			.open(&path)
			.unwrap();
		std::io::Write::write_all(&mut keeper, b"not a seekable thing").unwrap();

		let r = get(&db, id, "alice", MediaQuery {
			raw: Some("true".into()),
			..Default::default()
		})
		.await;
		assert_eq!(r.status(), StatusCode::INTERNAL_SERVER_ERROR);
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		assert!(
			String::from_utf8_lossy(&body).contains("Read error"),
			"{body:?}"
		);
		drop(keeper);
		fs::remove_file(&path).ok();
	}

	/// An upload records the bytes it moved — the fact that un-deads the
	/// bytes column. Drives the real handler, then reads the record back.
	#[tokio::test]
	async fn upload_logs_id_and_bytes() {
		crate::test_env::init();
		let since = common::test_env::log_db_since();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let (tx_resource, _rx) =
			tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);
		let data = b"not a real png, but it has a size".to_vec();

		let posted = media_post(
			Extension(db.clone()),
			Extension(tx_resource),
			Extension(user("alice")),
			test_ip(),
			HeaderMap::new(),
			Body::from(data.clone()),
		)
		.await;
		assert!(posted.is_ok(), "the upload should be accepted");

		let records = common::test_env::logged_since("media_post", since);
		let v = records
			.iter()
			.find(|r| r.user.as_deref() == Some("alice"))
			.expect("the upload should have logged a media_post record");
		assert_eq!(v.bytes, Some(data.len() as u64), "bytes moved");
		assert!(v.id.is_some(), "the id it was stored under");
	}

	/// The other half of the bytes column: a download records what it
	/// actually handed over. Its own reader, because the test log is one
	/// folder for the whole binary and "who read it" is what tells this
	/// test's records from another's.
	#[tokio::test]
	async fn download_logs_the_bytes_it_moved() {
		crate::test_env::init();
		let since = common::test_env::log_db_since();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 45, false); // 4 bytes on disk

		let r = get(&db, id, "bytes_reader", MediaQuery {
			raw: Some("true".into()),
			..Default::default()
		})
		.await;
		assert_eq!(r.status(), StatusCode::OK);

		// …and a range moved its slice, not the file.
		let r = media_get(
			Path(id),
			Some(TypedHeader(headers::Range::bytes(1..3).unwrap())),
			test_ip(),
			HeaderMap::new(),
			Query(Default::default()),
			Extension(db.clone()),
			Extension(user("bytes_reader")),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_or_else(|e| e);
		assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);

		let bytes: Vec<_> = common::test_env::logged_since("media_get", since)
			.into_iter()
			.filter(|r| r.user.as_deref() == Some("bytes_reader"))
			.map(|r| r.bytes)
			.collect();
		assert_eq!(bytes, vec![Some(4), Some(2)], "bytes moved, in order");
	}

	/// An upload lands in the content-addressed store: fanout path, the
	/// full hash on the record, nothing flat in `MEDIA_FOLDER`.
	#[tokio::test]
	async fn upload_lands_in_the_blob_store() {
		crate::test_env::init();
		crate::test_env::log_db();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let (tx_resource, _rx) =
			tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);
		let data = b"blob store landing".to_vec();

		// A folder drop stamps the drop and the folder the file sat in
		let mut headers = HeaderMap::new();
		headers.insert("x-batch", "drop_1".parse().unwrap());
		headers.insert("x-path", "Photos%202019/june".parse().unwrap());
		let posted = media_post(
			Extension(db.clone()),
			Extension(tx_resource),
			// Not "alice": the test log is one folder for the whole binary,
			// and her upload tests count bytes by user
			Extension(user("blob_lander")),
			test_ip(),
			headers,
			Body::from(data.clone()),
		)
		.await;
		assert!(posted.is_ok(), "the upload should be accepted");
		let media = db
			.read()
			.unwrap()
			.get_all("blob_lander")
			.pop()
			.map(Media::from);
		let media = media.expect("the upload made alice a record");
		let arrival = media.arrival.as_ref().expect("a drop is stamped");
		assert_eq!(arrival.how, crate::db::Arrived::Drop);
		assert_eq!(arrival.batch, "drop_1");
		assert_eq!(arrival.path, "Photos 2019/june");

		let b3 = media.meta.b3().expect("records carry the full hash now");
		assert_eq!(b3, BlobHash::from(blake3::hash(&data)));
		let blob = blobs::path(&b3);
		assert_eq!(
			fs::read(&blob).unwrap(),
			data,
			"the bytes landed in the fanout"
		);
		assert_eq!(media.original_path(), blob);
		assert!(
			!blobs::legacy_path(media.id).exists(),
			"nothing lands flat anymore"
		);
	}

	/// X-Accel URIs carry the file's path under its root — the fanout's
	/// subdirs included — and refuse anything not shaped like our names.
	#[test]
	fn accel_uris_carry_the_fanout_subpath() {
		crate::test_env::init();
		let b3 = BlobHash::from(blake3::hash(b"accel"));
		let hex = b3.hex();
		assert_eq!(
			accel_uri_with("/_media/", &blobs::path(&b3)),
			Some(format!(
				"/_media/original/blobs/{}/{}/{hex}",
				&hex[0..2],
				&hex[2..4]
			))
		);
		// Cache artifacts stay flat under their own root
		let artifact = std::path::Path::new(CACHE_FOLDER.as_str()).join("movog_dadab");
		assert_eq!(
			accel_uri_with("/_media/", &artifact),
			Some("/_media/cache/movog_dadab".into())
		);
		// A name we can't vouch for streams instead
		let part = std::path::Path::new(MEDIA_FOLDER.as_str()).join("babab_dabab.part");
		assert_eq!(accel_uri_with("/_media/", &part), None);
		// Outside both roots: never
		assert_eq!(
			accel_uri_with("/_media/", std::path::Path::new("/etc/passwd")),
			None
		);
	}

	#[test]
	fn filename_from_disposition_reads_both_forms() {
		// RFC 5987 extended form: unicode + space
		let cd = "attachment; filename*=UTF-8''Caf%C3%A9%20Photo.jpg";
		assert_eq!(filename_from_disposition(cd), Some("Café Photo.jpg".into()));
		// Legacy ASCII form
		assert_eq!(
			filename_from_disposition("attachment; filename=\"notes.txt\""),
			Some("notes.txt".into()),
		);
		// Extended wins over legacy
		assert_eq!(
			filename_from_disposition("attachment; filename=\"x\"; filename*=UTF-8''y.txt"),
			Some("y.txt".into()),
		);
		// Nothing useful
		assert_eq!(filename_from_disposition("attachment"), None);
	}

	#[test]
	fn sanitize_strips_paths_and_controls_keeps_unicode() {
		assert_eq!(sanitize_filename("../etc/passwd"), "passwd");
		assert_eq!(sanitize_filename("a\\b\\c.txt"), "c.txt");
		// control chars dropped, unicode + extension kept
		assert_eq!(sanitize_filename("Café\tPhoto.jpg"), "CaféPhoto.jpg");
		// capped length
		let long = "a".repeat(300);
		assert_eq!(sanitize_filename(&long).len(), 200);
		// whitespace-only stays empty
		assert_eq!(sanitize_filename("   "), "");
	}

	#[tokio::test]
	async fn unshared_media_refuses_a_logged_out_request() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 40, false);

		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::NOT_FOUND,
			"an id is not a credential"
		);
		// `raw` isn't a way around it either
		assert_eq!(
			get(&db, id, "public", MediaQuery {
				raw: Some("true".into()),
				..Default::default()
			})
			.await
			.status(),
			StatusCode::NOT_FOUND
		);
		// The owner reads it exactly as before
		assert_eq!(
			get(&db, id, "alice", Default::default()).await.status(),
			StatusCode::OK
		);
	}

	#[tokio::test]
	async fn shared_media_serves_bytes_without_scheduling_work() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 41, true);
		let key = VersionString::from("type=image/webp");

		// Nothing pre-warms at upload anymore; a public read must not add
		// work either — the baseline is zero either way
		let queued = db.read().unwrap().tasks_len();

		// The original, and a version that isn't built yet: both 200, both
		// provisional, neither queued
		for query in [Default::default(), version("type=image/webp")] {
			let r = get(&db, id, "public", query).await;
			assert_eq!(r.status(), StatusCode::OK);
			assert_eq!(
				r.headers().get(header::CACHE_CONTROL).unwrap(),
				"no-store",
				"a stand-in must never be reusable — not even by the in-document memory cache"
			);
			assert_eq!(
				db.read().unwrap().tasks_len(),
				queued,
				"public traffic never schedules planner work"
			);
		}

		// Now the artifact exists: the public gets the real thing, immutably
		let _ref = VersionReference::from((id, key.clone()));
		let path = _ref.path_out();
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(&path, b"RIFF____WEBPVP8 ").unwrap();
		db.read()
			.unwrap()
			.get(id)
			.unwrap()
			.write()
			.unwrap()
			.versions
			.insert(key, <_>::default());

		let r = get(&db, id, "public", version("type=image/webp")).await;
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(
			r.headers().get(header::CACHE_CONTROL).unwrap(),
			"public, max-age=31536000, immutable"
		);
		assert_eq!(db.read().unwrap().tasks_len(), queued);

		fs::remove_file(&path).ok();
	}

	/// A transform is the request the public could never make the planner
	/// build — and now it can't make it build *anything*, so the answer is
	/// the original, not a 403 and not a queued job.
	#[tokio::test]
	async fn a_public_transform_request_builds_nothing() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 42, true);
		let queued = db.read().unwrap().tasks_len();

		let r = get(&db, id, "public", version("type=image/webp&crop=10x10+1+2")).await;
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(db.read().unwrap().tasks_len(), queued);
	}

	/// The player's resume-after-the-switch request: this URL served the big
	/// original while the default version built, then the same URL became the
	/// smaller finished artifact — so offsets past its end really arrive.
	/// `satisfiable_ranges` (headers 0.4) only vets suffix ranges, and the old
	/// mapping underflowed: a panic, a dead connection, nginx's 502.
	#[tokio::test]
	async fn a_range_past_the_end_answers_416_not_a_dead_connection() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 44, false); // 4 bytes on disk

		let get_range = |range: headers::Range| {
			let db = db.clone();
			async move {
				media_get(
					Path(id),
					Some(TypedHeader(range)),
					test_ip(),
					HeaderMap::new(),
					Query(Default::default()),
					Extension(db),
					Extension(user("alice")),
				)
				.await
				.map(IntoResponse::into_response)
				.unwrap_or_else(|e| e)
			}
		};

		// Start past the end: 416, telling the client the size to re-ask about
		let r = get_range(headers::Range::bytes(4096..).unwrap()).await;
		assert_eq!(r.status(), StatusCode::RANGE_NOT_SATISFIABLE);
		assert_eq!(r.headers().get(header::CONTENT_RANGE).unwrap(), "bytes */4");

		// An in-range request still gets its slice, sized as the slice
		let r = get_range(headers::Range::bytes(1..3).unwrap()).await;
		assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
		assert_eq!(
			r.headers().get(header::CONTENT_RANGE).unwrap(),
			"bytes 1-2/4"
		);
		assert_eq!(r.headers().get(header::CONTENT_LENGTH).unwrap(), "2");

		// A last-byte-pos past the end means "through the end", not an overflow
		let r = get_range(headers::Range::bytes(2..=100).unwrap()).await;
		assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
		assert_eq!(
			r.headers().get(header::CONTENT_RANGE).unwrap(),
			"bytes 2-3/4"
		);

		// A whole-file answer declares its size — the header seeking hangs off.
		// Without it the response goes out chunked and the player can only
		// guess where the file ends (the guess that found the panic above).
		let r = get_range(headers::Range::bytes(0..).unwrap()).await;
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(r.headers().get(header::CONTENT_LENGTH).unwrap(), "4");
	}

	/// The tier retired; the wall it drew did not. `docs/anchor.md` calls
	/// the attic "invisible, unpublishable" for a reason that outlives the
	/// caste — a machine crawl lands a whole home directory, and nothing a
	/// crawler swept in should be one PATCH away from a logged-out read.
	/// So publishing follows the hand: put it on the counter, then share
	/// it. The refusal says exactly that.
	#[tokio::test]
	async fn the_attic_is_unpublishable_until_a_hand_puts_it_out() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 46, false);
		db.read().unwrap().get(id).unwrap().write().unwrap().counted = false;
		let (tx, _rx) = tokio::sync::broadcast::channel(4);

		let patch = |p: MediaPatch| {
			media_patch(
				Path(id),
				Extension(db.clone()),
				Extension(tx.clone()),
				Extension(user("alice")),
				None,
				Json(p),
			)
		};

		let refused = patch(MediaPatch {
			shared: Some(true),
			..Default::default()
		})
		.await;
		let refused = match refused {
			Ok(_) => panic!("THE WALL IS CLIMBABLE: an attic record took the share bit"),
			Err(response) => response,
		};
		// …and it refuses like a refusal, not like a crash: the person is
		// owed the sentence that names the door that works, at a status
		// that says "no", not "we broke" (the blind hunt's third red —
		// this used to be `DbError::Custom`, the one variant that answers
		// 500 with the sentence hidden behind an empty body).
		assert_eq!(refused.status(), StatusCode::FORBIDDEN);
		let why = axum::body::to_bytes(refused.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_eq!(
			String::from_utf8_lossy(&why),
			"That one's in the attic — nobody put it out. Add it to a view first, then \
			 you can share it."
		);
		assert!(
			!db.read().unwrap().is_shared(id),
			"a refused share must not have landed anyway"
		);
		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::NOT_FOUND,
			"the attic stays invisible to a logged-out read"
		);

		// The road the refusal names: a hand puts it on the counter, and
		// then sharing is an ordinary thing to do.
		assert!(
			patch(MediaPatch {
				tier: Some(TierKind::Curated),
				..Default::default()
			})
			.await
			.is_ok()
		);
		assert!(
			patch(MediaPatch {
				shared: Some(true),
				..Default::default()
			})
			.await
			.is_ok(),
			"what a hand put out can be shared"
		);
		assert!(db.read().unwrap().is_shared(id));
		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::OK
		);
	}

	/// The honest word (`docs/kurji.md`: "curated now means: in somebody's
	/// view"): `counted` puts a record on the counter and takes it back
	/// off exactly like the retired `tier` spelling did — and when a body
	/// sends both, `counted` is the one that's trusted.
	#[tokio::test]
	async fn counted_is_the_honest_word_tier_still_works() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 48, false);
		db.read().unwrap().get(id).unwrap().write().unwrap().counted = false;
		let (tx, _rx) = tokio::sync::broadcast::channel(4);
		let patch = |p: MediaPatch| {
			media_patch(
				Path(id),
				Extension(db.clone()),
				Extension(tx.clone()),
				Extension(user("alice")),
				None,
				Json(p),
			)
		};
		let on_counter =
			|| DB::on_the_counter(&db.read().unwrap().get(id).unwrap().read().unwrap());

		assert!(!on_counter(), "seeded off the counter");
		assert!(
			patch(MediaPatch {
				counted: Some(true),
				..Default::default()
			})
			.await
			.is_ok()
		);
		assert!(on_counter(), "the honest word puts it on the counter");

		assert!(
			patch(MediaPatch {
				counted: Some(false),
				..Default::default()
			})
			.await
			.is_ok()
		);
		assert!(!on_counter(), "and takes it back off");

		// Both spellings in one body: `counted` wins, `tier` is ignored
		assert!(
			patch(MediaPatch {
				counted: Some(true),
				tier: Some(TierKind::Kept),
				..Default::default()
			})
			.await
			.is_ok()
		);
		assert!(on_counter(), "counted overrules the compat spelling");
	}

	/// `allow_public_post` can only ever birth curated records: there is
	/// no input through which an upload could ask for the attic.
	#[tokio::test]
	async fn public_posts_birth_curated_records() {
		crate::test_env::init();
		crate::test_env::log_db();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		db.write().unwrap().allow_public_post = true;
		let (tx, _rx) = tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);

		let posted = media_post(
			Extension(db.clone()),
			Extension(tx),
			Extension(user("public")),
			test_ip(),
			HeaderMap::new(),
			Body::from(b"public bytes".to_vec()),
		)
		.await;
		assert!(posted.is_ok(), "the box said the public may post");
		let media = db.read().unwrap().get_all("public").pop().map(Media::from);
		let media = media.expect("the upload made a record");
		assert!(DB::on_the_counter(&media), "an upload always stamps Drop");
		assert!(!media.shared);
	}

	#[tokio::test]
	async fn sharing_is_an_owner_only_patch() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 43, false);
		let (tx, _rx) = tokio::sync::broadcast::channel(4);

		let patch = |user: &str, shared: bool| {
			media_patch(
				Path(id),
				Extension(db.clone()),
				Extension(tx.clone()),
				Extension(super::UserClaims {
					user: user.into(),
					..Default::default()
				}),
				None,
				Json(MediaPatch {
					shared: Some(shared),
					..Default::default()
				}),
			)
		};

		assert!(patch("mallory", true).await.is_err());
		assert!(patch("public", true).await.is_err());
		assert!(!db.read().unwrap().is_shared(id));

		assert!(patch("alice", true).await.is_ok());
		assert!(db.read().unwrap().is_shared(id));
		assert!(patch("alice", false).await.is_ok());
		assert!(!db.read().unwrap().is_shared(id));
	}

	/// The hand-set rung at the door: a rename dates an undated record off
	/// its name, a told date outranks that and survives a rename, a date
	/// outside the bounds is refused before anything lands, and clearing
	/// puts the record back on the ladder — the timeline index following
	/// every step.
	#[tokio::test]
	async fn a_told_date_is_yours_to_set_and_clear() {
		use crate::db::taken::{Confidence, Taken};
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 47, false);
		let (tx, _rx) = tokio::sync::broadcast::channel(4);
		let patch = |p: MediaPatch| {
			media_patch(
				Path(id),
				Extension(db.clone()),
				Extension(tx.clone()),
				Extension(user("alice")),
				None,
				Json(p),
			)
		};
		let taken = || db.read().unwrap().get(id).unwrap().read().unwrap().taken;
		let dated = || -> Vec<i64> {
			db.read()
				.unwrap()
				.dated_desc("alice", None)
				.map(|m| m.read().unwrap().taken.unwrap().ts)
				.collect()
		};
		let named = |name: &str| MediaPatch {
			name: Some(name.into()),
			..Default::default()
		};
		let told = |ts: i64| MediaPatch {
			taken: Some(Some(TakenSet { ts })),
			..Default::default()
		};

		// Undated, then renamed onto a dated name: the name rung answers
		assert_eq!(taken(), None);
		assert!(patch(named("IMG-20190712-WA0001.jpg")).await.is_ok());
		assert_eq!(
			taken().map(|t| (t.ts, t.confidence)),
			Some((1_562_889_600, Confidence::Name))
		);
		assert_eq!(dated(), vec![1_562_889_600]);

		// A person's word outranks the name…
		assert!(patch(told(1_700_000_000)).await.is_ok());
		let by_hand = Taken {
			ts: 1_700_000_000,
			confidence: Confidence::Told,
		};
		assert_eq!(taken(), Some(by_hand));
		assert_eq!(dated(), vec![1_700_000_000]);
		// …and a rename, dated name or not, leaves it alone
		assert!(patch(named("20010101_000000.jpg")).await.is_ok());
		assert_eq!(taken(), Some(by_hand));

		// A 1970 clock is refused, with nothing moved
		let refused = patch(told(100)).await.err().map(|r| r.status());
		assert_eq!(refused, Some(StatusCode::BAD_REQUEST));
		assert_eq!(taken(), Some(by_hand));

		// Cleared: back on the ladder, which now reads the new name
		assert!(
			patch(MediaPatch {
				taken: Some(None),
				..Default::default()
			})
			.await
			.is_ok()
		);
		assert_eq!(
			taken().map(|t| (t.ts, t.confidence)),
			Some((978_307_200, Confidence::Name))
		);
		assert_eq!(dated(), vec![978_307_200]);

		// A name-dated record renamed to a plain name is undated again —
		// the evidence left with the name
		assert!(patch(named("holiday.jpg")).await.is_ok());
		assert_eq!(taken(), None);
		assert!(dated().is_empty());
	}

	/// The share closure's media half, at the door: a kept record claimed
	/// by a public source is anonymously readable — exactly the shared
	/// read, no new work — and the grant closing (either half) closes it.
	#[tokio::test]
	async fn a_public_claim_opens_a_kept_record_to_the_logged_out() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 46, false);
		db.read().unwrap().get(id).unwrap().write().unwrap().counted = false;

		// Unclaimed, off the counter: dark, raw included
		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::NOT_FOUND
		);

		// A shared note claims it: the service states the claim and the
		// public subset in one statement (`/claims/chunk` semantics)
		db.write().unwrap().reconcile_claims(
			"chunk",
			[("note1".to_string(), [id].into())].into(),
			false,
		);
		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::NOT_FOUND,
			"a claim alone is not a grant"
		);
		db.write().unwrap().reconcile_public(
			"chunk",
			&["note1".into()].into(),
			["note1".into()].into(),
			false,
		);
		let queued = db.read().unwrap().tasks_len();
		let r = get(&db, id, "public", Default::default()).await;
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(
			db.read().unwrap().tasks_len(),
			queued,
			"a grant-read never schedules planner work"
		);
		assert!(
			!db.read().unwrap().is_shared(id),
			"a grant opens the read; it never flips the owner's own share bit"
		);

		// Public flips off: closed
		db.write().unwrap().reconcile_public(
			"chunk",
			&["note1".into()].into(),
			Default::default(),
			false,
		);
		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::NOT_FOUND
		);

		// Granted again, then the claim itself goes: closed again
		db.write().unwrap().reconcile_public(
			"chunk",
			&["note1".into()].into(),
			["note1".into()].into(),
			false,
		);
		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::OK
		);
		db.write().unwrap().reconcile_claims(
			"chunk",
			[("note1".to_string(), [].into())].into(),
			false,
		);
		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::NOT_FOUND,
			"the claim going away closes the read"
		);
	}

	/// The wire shape: `public` is additive and optional on `ClaimsIn`.
	#[test]
	fn claims_in_reads_the_public_field() {
		let c: ClaimsIn =
			serde_json::from_str(r#"{"refs":{"note1":[]},"public":["note1"],"full":true}"#)
				.unwrap();
		assert!(c.full);
		assert!(c.public.unwrap().contains("note1"));
		// A statement from before the field existed parses unchanged
		let c: ClaimsIn = serde_json::from_str(r#"{"refs":{}}"#).unwrap();
		assert!(c.public.is_none());
	}

	/// The batched backlinks door: owned ids with claims answer, the rest
	/// drop silently, and the cap refuses politely.
	#[tokio::test]
	async fn batched_refs_answer_the_owners_claimed_ids_only() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let claimed = seed(&db, 47, false);
		let quiet = seed(&db, 48, false); // owned, but nothing points at it
		let hers = db
			.write()
			.unwrap()
			.add(
				Media {
					id: 49u64.into(),
					..Default::default()
				},
				"nina".into(),
			)
			.read()
			.unwrap()
			.id;
		db.write().unwrap().reconcile_claims(
			"chunk",
			[("note1".to_string(), [claimed, hers].into())].into(),
			false,
		);

		let ask = |ids: Vec<MediaId>, as_user: &str| {
			let db = db.clone();
			let user = user(as_user);
			async move {
				media_refs_batch(Extension(user), Extension(db), Json(RefsIn { ids })).await
			}
		};

		let r = ask(vec![claimed, quiet, hers, 999u64.into()], "alice")
			.await
			.unwrap()
			.into_response();
		assert_eq!(r.status(), StatusCode::OK);
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
		let map = v.as_object().unwrap();
		assert_eq!(map.len(), 1, "only the owned, claimed id answers");
		assert_eq!(
			map[&claimed.to_quint()],
			serde_json::json!([{"service": "chunk", "id": "note1"}])
		);

		// The logged-out have no backlinks to ask about
		assert!(ask(vec![claimed], "public").await.is_err());

		// The cap refuses, politely
		let too_many: Vec<MediaId> = (0..600u64).map(Into::into).collect();
		let r = ask(too_many, "alice").await.map(|_| ()).unwrap_err();
		assert_eq!(r.status(), StatusCode::BAD_REQUEST);
	}

	/// The breakdown door is the caretaker's alone.
	#[tokio::test]
	async fn the_breakdown_is_for_admins_only() {
		crate::test_env::init();
		crate::test_env::log_db();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		seed(&db, 50, false);

		let ask = |claims: UserClaims| {
			let db = db.clone();
			async move { breakdown(test_ip(), Extension(db), Extension(claims)).await }
		};
		assert!(ask(user("alice")).await.is_err(), "a member is refused");
		assert!(ask(user("public")).await.is_err());

		let mut admin = user("boss");
		admin.role = auth::user::Role::Admin;
		let r = ask(admin).await.unwrap().into_response();
		assert_eq!(r.status(), StatusCode::OK);
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(v["places"]["gallery"]["count"], serde_json::json!(1));
		assert!(v["people"].as_array().is_some());
		assert!(v["machines"].as_array().is_some());
	}
}
