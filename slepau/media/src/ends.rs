use std::ops::Bound::{Excluded, Included, Unbounded};

use auth::UserClaims;
use axum::{
	body::Body,
	extract::{Path, Query},
	http::{header, HeaderMap, HeaderValue},
	response::{IntoResponse, Response},
	Extension, Json,
};
use axum_client_ip::XRealIp;
use axum_extra::{headers, TypedHeader};
use common::{
	socket::ResourceSender,
	utils::{DbError, LockedAtomic, CACHE_FOLDER},
	vreji::{log_ip_user, log_ip_user_id},
};
use futures::{future::join_all, join};
use hyper::StatusCode;
use log::info;
use media::{MEDIA_FOLDER, MEDIA_XACCEL};
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio_util::io::ReaderStream;
type ClientIp = XRealIp;

use crate::db::{
	extract,
	meta::{digest_to_quint, FileMeta},
	plan, probe,
	task::Task,
	version::{Version, VersionPath, VersionReference},
	DBStats, Media, MediaId, DB,
};

/// The header that hands a resolved file to nginx's `sendfile()`.
const X_ACCEL_REDIRECT: &str = "x-accel-redirect";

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

	log_ip_user_id("media_get", ip.0, &user_claims.user, id.inner());

	if wants_raw {
		// Return original path
		path = VersionReference::to_path_in(id);
	} else if version_empty {
		// If default_version path exists, return that path,
		// or schedule a default_version task and return original path
		let resolved = db.write().unwrap().default_version_path(id);
		path = resolved.0;
		is_final = resolved.1;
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
				// A cold build of a long video takes minutes. Holding the connection
				// toward the route's 600s timeout risks spending all of it and *still*
				// answering an error; queue the work and say when to come back instead.
				let eta = db.read().unwrap().build_eta(id, &_ref.version);
				if eta > plan::LONG_BUILD_SECS {
					db.write().unwrap().queue((10, _ref).into());
					return Err(building_response(eta));
				}
				let (sender, receiver) = tokio::sync::oneshot::channel();
				let task = Task::from((10, _ref.clone(), sender));
				db.write().unwrap().queue(task);
				receiver
					.await
					.map_err(|_| "Receiver error".into())
					.flatten()
					.map_err(|e| e.into_response())?;
				path = match db.read().unwrap().version_path(_ref) {
					VersionPath::Ready(_path) => _path,
					_ => {
						return Err(
							(StatusCode::NOT_FOUND, "Version missing after conversion").into_response(),
						)
					},
				};
			},
		}
	}

	let mut file = match tokio::fs::File::open(&path).await {
		Ok(file) => file,
		Err(err) => {
			return Err(
				(StatusCode::NOT_FOUND, format!("File not found: {}", err)).into_response(),
			)
		},
	};

	let mut buf = [0u8; 64];
	if let Ok(_buf_size) = file.read(&mut buf).await {
		file.rewind().await.unwrap(); // Reset the counter to start of file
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
		// fallback-while-building must not be: the browser would keep the
		// heavyweight original for a year and never fetch the built version.
		headers.insert(
			header::CACHE_CONTROL,
			HeaderValue::from_static(if is_final {
				"public, max-age=31536000, immutable"
			} else {
				"no-cache"
			}),
		);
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
		// there anyway.
		let accel = accel_uri(&path)
			.filter(|_| !negotiated)
			// A URI we can't put in a header means we stream it, not that we fail
			.and_then(|uri| HeaderValue::from_str(&uri).ok());
		if let Some(uri) = accel {
			headers.insert(X_ACCEL_REDIRECT, uri);
			// Accept-Ranges/Content-Range are nginx's to set now; ours would
			// describe a body we aren't sending
			return Ok((StatusCode::OK, headers, Body::empty()).into_response());
		}

		headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));

		// 64 KiB reads instead of the 8 KiB default: video range requests are
		// the hot path here, and syscall churn is the whole cost
		const BUF: usize = 64 * 1024;

		let full_response = |file, headers: &HeaderMap| {
			// // convert the `AsyncRead` into a `Stream`
			let stream = ReaderStream::with_capacity(file, BUF);
			// // convert the `Stream` into an `axum::body::HttpBody`
			let body = Body::from_stream(stream);

			Ok((StatusCode::OK, headers.clone(), body).into_response())
		};

		if let Some(TypedHeader(range)) = range {
			let file_size = file.metadata().await.unwrap().len();
			let byte_bounds = range
				.satisfiable_ranges(file_size)
				.map(|(a, b)| {
					(
						match a {
							Unbounded => 0,
							Included(v) => v,
							Excluded(v) => v.saturating_add(1),
						},
						match b {
							Unbounded => file_size.saturating_sub(1),
							Included(v) => v,
							Excluded(v) => v.saturating_sub(1),
						},
					)
				})
				.collect::<Vec<_>>();
			// If bounds are empty or span the whole file, return whole file
			if byte_bounds.is_empty()
				|| (byte_bounds[0].0 == 0 && byte_bounds[0].1 == file_size - 1)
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

			// Seek to the range and stream only those bytes, no full-file buffering
			let (start, end) = byte_bounds[0];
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
	let prefix = MEDIA_XACCEL.as_ref()?;
	// Proquint ids and blake3 quints (`movog_dadab_gukod_narup`), so no
	// percent-encoding is needed — and a name that somehow isn't one falls back to
	// streaming rather than building a URI we can't vouch for
	let name = path.file_name()?.to_str()?;
	if !name
		.chars()
		.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
	{
		return None;
	}
	let root = if path.starts_with(MEDIA_FOLDER.as_str()) {
		"original"
	} else if path.starts_with(CACHE_FOLDER.as_str()) {
		"cache"
	} else {
		return None;
	};
	Some(format!("{prefix}{root}/{name}"))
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

pub async fn media_delete(
	Path(id): Path<MediaId>,
	ip: ClientIp,
	Extension(user_claims): Extension<UserClaims>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(tx_resource): Extension<ResourceSender>,
) -> Result<impl IntoResponse, DbError> {
	let deleted = db.write().unwrap().del(id, &user_claims.user)?;

	log_ip_user_id("media_del", ip.0, &user_claims.user, id.inner());

	// Notify, same as an upload would
	tx_resource
		.send(("media", [user_claims.user.to_owned()].into()).into())
		.ok();

	match deleted {
		// Other owners still reference this media, only our ownership was removed
		None => {
			let media = db
				.read()
				.unwrap()
				.get(id)
				.map(Media::from)
				.ok_or(DbError::NotFound)?;
			Ok(Json(media))
		},
		// No owners left, remove all files
		Some(media) => {
			let media = Media::from(media);

			let cache = std::path::Path::new(CACHE_FOLDER.as_str());
			let removes = media
				.versions
				.iter()
				.map(|version| {
					tokio::fs::remove_file(
						cache
							.join(VersionReference::from((media.id, version.0.clone())).filename_out()),
					)
				})
				.collect::<Vec<_>>();

			let removes = join_all(removes);

			let path = std::path::Path::new(MEDIA_FOLDER.as_str()).join(media.id.to_quint());
			let original = tokio::fs::remove_file(path);

			let (_removes, original) = join!(removes, original);

			original.map_err(|_| DbError::from("File not found"))?;

			Ok(Json(media))
		},
	}
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct MediaPatch {
	name: Option<String>,
}

pub async fn media_patch(
	Path(id): Path<MediaId>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(tx_resource): Extension<ResourceSender>,
	Extension(user_claims): Extension<UserClaims>,
	Json(media_patch): Json<MediaPatch>,
) -> Result<impl IntoResponse, DbError> {
	let db = db.read().unwrap();
	let media = db.get(id).ok_or(DbError::NotFound)?;
	if !db.is_owner(id, &user_claims.user) {
		return Err(DbError::AuthError);
	}
	let mut media = media.write().unwrap();

	if let Some(v) = media_patch.name {
		media.name = v
	}

	// Notify the item and the views (name is searchable)
	let users = [user_claims.user.to_owned()].into();
	tx_resource
		.send((format!("media/{id}").as_str(), users).into())
		.ok();
	tx_resource
		.send(("media", [user_claims.user.to_owned()].into()).into())
		.ok();

	Ok(Json(media.clone()))
}

use futures::StreamExt;

/// Body arrives, we write to disk and return id
///
/// Conversion happens after.
pub async fn media_post(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(tx_resource): Extension<ResourceSender>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	body: Body,
) -> Result<impl IntoResponse, impl IntoResponse> {
	if user_claims.user == "public" && !db.read().unwrap().allow_public_post {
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
	const MAX_ALLOWED_MEDIA_SIZE: u64 = 100 * MB;

	let stats = db.read().unwrap().user_stats(&user_claims.user);
	// info!(
	// 	"Stats for {} are {}",
	// 	&user_claims.user,
	// 	serde_json::to_string(&stats).unwrap()
	// );

	if user_claims.media_limit > 0 && stats.size >= user_claims.media_limit {
		// body.count().await;
		log_ip_user("media_post_limit_error", ip.0, &user_claims.user);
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
			log_ip_user("media_post_error", ip.0, &user_claims.user);
			return Err(err);
		},
	};
	let hash = digest_to_quint(&hash);

	// Dedup: identical content already stored? Reuse it, adding this user as an owner
	// Note: bound first so the read guard drops before any await
	let existing = db.read().unwrap().get_by_hash(&hash);
	if let Some(existing) = existing {
		tokio::fs::remove_file(&temp_path).await.ok();
		let existing_id = existing.read().unwrap().id;
		let media = db
			.write()
			.unwrap()
			.add_owner(existing_id, user_claims.user.clone())
			.expect("Media was just found by hash");
		let media = media.read().unwrap().clone();

		// Notify
		tx_resource
			.send(("media", [user_claims.user.to_owned()].into()).into())
			.ok();

		log_ip_user_id("media_post", ip.0, &user_claims.user, existing_id.inner());

		return Ok(Json(media));
	}

	let path = path.join(id.to_quint());
	tokio::fs::rename(&temp_path, &path).await.map_err(|e| {
		(
			StatusCode::INTERNAL_SERVER_ERROR,
			format!("Rename error: {e}"),
		)
	})?;

	// Probe once, here, so every later request can be planned without IO.
	// ffprobe blocks, keep it off the runtime.
	let mut meta = FileMeta::from_path_parts(&path, Some(hash), Some(size));
	{
		let path = path.clone();
		let mime = meta._type.clone();
		let exif = meta.exif.clone();
		meta.probe =
			tokio::task::spawn_blocking(move || probe::probe_path(&path, &mime, exif.as_ref()))
				.await
				.ok()
				.flatten();
	}

	let media = db.write().unwrap().add(
		Media {
			id,
			meta,
			..Default::default()
		},
		user_claims.user.clone(),
	);
	let media = media.read().unwrap().clone();

	// Notify
	tx_resource
		.send(("media", [user_claims.user.to_owned()].into()).into())
		.ok();

	log_ip_user_id("media_post", ip.0, &user_claims.user, id.inner());

	Ok(Json(media))
}

pub async fn stats(
	Extension(db): Extension<LockedAtomic<DB>>,
	// Extension(user_claims): Extension<UserClaims>,
) -> impl IntoResponse {
	Json(DBStats::from(&*db.read().unwrap()))
}
