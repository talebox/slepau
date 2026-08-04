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
	vreji::log_ip_user_id,
};
use futures::{future::join_all, join};
use hyper::StatusCode;
use log::info;
use media::MEDIA_FOLDER;
use serde::Deserialize;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio_util::io::ReaderStream;
type ClientIp = XRealIp;

use crate::db::{
	task::Task,
	version::{Version, VersionReference},
	DBStats, Media, MediaId, DB,
};

#[derive(Deserialize)]
pub struct Options {
	raw: String,
}
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Any {
	Options(Options),
	Version(Version),
}

pub async fn media_get(
	Path(id): Path<MediaId>,
	range: Option<TypedHeader<headers::Range>>,
	ip: ClientIp,
	Query(any): Query<Any>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, Response> {
	let path;
	let mut version = Default::default();
	let mut wants_raw = false;
	match any {
		Any::Options(opts) => wants_raw = opts.raw == "true",
		Any::Version(_version) => version = _version,
	};
	let version_empty = json!(version).as_object().unwrap().is_empty();

	log_ip_user_id("media_get", ip.0, &user_claims.user, id.inner());

	if wants_raw {
		// Return original path
		path = VersionReference::to_path_in(id);
	} else if version_empty {
		// If default_version path exists, return that path,
		// or schedule a default_version task and return original path
		path = db.write().unwrap().default_version_path(id);
	} else {
		// Wait for task, someone wants something specific
		let _ref: VersionReference = (id, (&version).into()).into();
		let _path = db.read().unwrap().version_path(_ref);
		match _path {
			Ok(_path) => {
				path = _path;
			},
			Err(_ref) => {
				let _ref = _ref.map_err(|e| e.into_response())?;
				let (sender, receiver) = tokio::sync::oneshot::channel();
				let task = Task::from((10, _ref.clone(), sender));
				db.write().unwrap().queue(task);
				receiver
					.await
					.map_err(|_| "Receiver error".into())
					.flatten()
					.map_err(|e| e.into_response())?;
				path = db.read().unwrap().version_path(_ref).unwrap();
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
		// Makes browser cache for a year
		headers.insert(
			header::CACHE_CONTROL,
			HeaderValue::from_static("max-age=31536000"),
		);
		headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));

		let full_response = |file, headers: &HeaderMap| {
			// // convert the `AsyncRead` into a `Stream`
			let stream = ReaderStream::new(file);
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
			let body = Body::from_stream(ReaderStream::new(file.take(len)));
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

pub async fn media_delete(
	Path(id): Path<MediaId>,
	ip: ClientIp,
	Extension(user_claims): Extension<UserClaims>,
	Extension(db): Extension<LockedAtomic<DB>>,
) -> Result<impl IntoResponse, DbError> {
	let media = Media::from(db.write().unwrap().del(id, &user_claims.user)?);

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

	let removes = join_all(removes);

	let path = std::path::Path::new(MEDIA_FOLDER.as_str()).join(media.id.to_quint());
	let original = tokio::fs::remove_file(path);

	let (_removes, original) = join!(removes, original);

	original.map_err(|_| DbError::from("File not found"))?;

	log_ip_user_id("media_del", ip.0, &user_claims.user, id.inner());

	Ok(Json(media))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct MediaPatch {
	name: Option<String>,
}

pub async fn media_patch(
	Path(id): Path<MediaId>,
	Extension(db): Extension<LockedAtomic<DB>>,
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
		log_ip_user_id("media_post_error", ip.0, &user_claims.user, 0);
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
	let path = path.join(id.to_quint());

	// Streams the body to disk, the partial file is removed on any failure
	let write_result = async {
		let mut file = tokio::fs::File::create(&path).await.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Create error: {e}"),
			)
		})?;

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
		Ok::<_, (StatusCode, String)>(size)
	}
	.await;

	if let Err(err) = write_result {
		tokio::fs::remove_file(&path).await.ok();
		log_ip_user_id("media_post_error", ip.0, &user_claims.user, 1);
		return Err(err);
	}

	let media = db
		.write()
		.unwrap()
		.add((id, &path).into(), user_claims.user.clone());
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
