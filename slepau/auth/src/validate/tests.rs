use axum::{body::Body, http::Request, middleware, routing::get, Router};
use hyper::StatusCode;
use tower::ServiceExt;

use super::authenticate;

fn app() -> Router {
	Router::new()
		.route("/", get(|| async { "ok" }))
		.layer(middleware::from_fn(authenticate))
}

#[tokio::test]
async fn missing_host_header_is_bad_request() {
	let res = app()
		.oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
		.await
		.unwrap();

	assert_eq!(
		res.status(),
		StatusCode::BAD_REQUEST,
		"A missing Host header returns 400 instead of panicking"
	);
}

#[tokio::test]
async fn host_header_passes_through() {
	let res = app()
		.oneshot(
			Request::builder()
				.uri("/")
				.header("Host", "example.com")
				.body(Body::empty())
				.unwrap(),
		)
		.await
		.unwrap();

	assert_eq!(res.status(), StatusCode::OK);
}
