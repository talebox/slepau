//! Axum endpoints: generated image/chart serving and upstream passthrough.

use axum::{
	body::Body,
	extract::{Path, Request, State},
	http::{HeaderMap, StatusCode, header},
	response::{IntoResponse, Response},
};
use tokio_util::io::ReaderStream;

use crate::{config::data_dir, serve::AppState};

/// Serve a generated file from a data subdir, content type by extension.
async fn serve_data_file(dir: &str, id: String, missing: &'static str) -> Response {
	if id.contains('/') || id.contains('\\') || id.contains("..") {
		return (StatusCode::BAD_REQUEST, "Invalid id").into_response();
	}
	let path = data_dir().join(dir).join(&id);
	let Ok(file) = tokio::fs::File::open(&path).await else {
		return (StatusCode::NOT_FOUND, missing).into_response();
	};
	let content_type = match path.extension().and_then(|e| e.to_str()) {
		Some("png") => "image/png",
		Some("svg") => "image/svg+xml",
		Some("jpg") | Some("jpeg") => "image/jpeg",
		Some("webp") => "image/webp",
		Some("gif") => "image/gif",
		_ => "application/octet-stream",
	};
	(
		[(header::CONTENT_TYPE, content_type)],
		Body::from_stream(ReaderStream::new(file)),
	)
		.into_response()
}

pub async fn serve_image(Path(image_id): Path<String>) -> Response {
	serve_data_file("images", image_id, "Image not found").await
}

pub async fn serve_chart(Path(chart_id): Path<String>) -> Response {
	serve_data_file("charts", chart_id, "Chart not found").await
}

/// Forward the request upstream unchanged (OpenAI API + llama.cpp extras).
pub async fn forward(State(state): State<AppState>, req: Request) -> Response {
	let path = req
		.uri()
		.path_and_query()
		.map(|pq| pq.as_str())
		.unwrap_or("");
	let upstream = format!("{}{}", state.config.upstream.url, path);
	let method = req.method().clone();

	// Prepare headers: drop host and content-length (reqwest recomputes them)
	let mut headers = HeaderMap::new();
	for (k, v) in req.headers() {
		if k != header::HOST && k != header::CONTENT_LENGTH {
			headers.insert(k.clone(), v.clone());
		}
	}

	let body = match axum::body::to_bytes(req.into_body(), usize::MAX).await {
		Ok(b) => b,
		Err(e) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
	};

	match state
		.client
		.request(method, &upstream)
		.headers(headers)
		.body(body)
		.send()
		.await
	{
		Ok(resp) => {
			let mut response = Response::builder().status(resp.status());
			for (k, v) in resp.headers() {
				if k != header::CONTENT_LENGTH && k != header::TRANSFER_ENCODING {
					response = response.header(k, v);
				}
			}
			response
				.body(Body::from_stream(resp.bytes_stream()))
				.unwrap_or_else(|e| {
					(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response()
				})
		},
		Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
	}
}
