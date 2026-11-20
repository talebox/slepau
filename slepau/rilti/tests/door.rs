//! **rilti's one door, against the router that serves** (`docs/rilti.md`,
//! slice 1).
//!
//! The shelf keeps nothing, so there is no state to build and no library to
//! seed: the rows below are the shape kurji's `views/{id}/paged` answers —
//! `Media`'s `id` and `name`, and `meta.probe`'s three tags and `has_cover` —
//! and the door's job is to answer them as the shape the plan names.
//!
//! The session is the house's one-box fixture (`lanli::test_env`): a box key
//! and the record that names it, so `authenticate` can verify the same cookie
//! a member's browser carries. Auth's own fixture is `pub(crate)`; kurji's
//! door tests use this one.

use axum::{
	Router,
	body::Body,
	http::{Request, StatusCode},
};
use rilti::serve;
use tower::ServiceExt;

fn app() -> Router { serve::router() }

async fn post(app: &Router, cookie: Option<&str>, body: String) -> (StatusCode, String) {
	let mut req = Request::builder()
		.method("POST")
		.uri("/shelf")
		.header("content-type", "application/json")
		.header("x-real-ip", "127.0.0.1");
	if let Some(cookie) = cookie {
		req = req.header("cookie", format!("auth={cookie}"));
	}
	let req = req.body(Body::from(body)).unwrap();
	let res = app.clone().oneshot(req).await.unwrap();
	let status = res.status();
	let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
		.await
		.unwrap();
	(status, String::from_utf8_lossy(&bytes).into_owned())
}

/// One audio row as kurji's listing answers it: the two fields the shelf reads
/// (`id`, `name`) and the probe's tags. Every other key a `Media` carries is
/// extra, and the door must ignore it — that is what lets kurji grow a row
/// without moving rilti.
fn row(
	id: &str,
	name: &str,
	title: &str,
	artist: &str,
	album: &str,
	has_cover: bool,
) -> serde_json::Value {
	serde_json::json!({
		"id": id,
		"name": name,
		"shared": false,
		"counted": true,
		"created": 1_700_000_000u64,
		"meta": {
			"type": "audio/flac",
			"size": 1234,
			"probe": {
				"kind": "audio",
				"duration": 211.5,
				"has_audio": true,
				"has_cover": has_cover,
				"title": title,
				"artist": artist,
				"album": album,
			},
		},
	})
}

/// **The door's answer is the shape the plan names** — one album per tag pair,
/// its tracks in filename order, its cover the first track that has a picture
/// — and a guest without a session is refused before the body matters.
#[tokio::test]
async fn the_door_answers_the_shelf_the_plan_names() {
	lanli::test_env::init();
	let cookie = lanli::test_env::token("rubend");
	let rows = vec![
		row(
			"babab_dabab",
			"02. Second.flac",
			"Second",
			"Lady Gaga",
			"The Fame",
			true,
		),
		row(
			"babab_dabad",
			"01. First.flac",
			"First",
			"Lady Gaga",
			"The Fame",
			false,
		),
		row(
			"babab_dabaf",
			"01. First.flac",
			"First",
			"Lady Gaga",
			"Born This Way",
			false,
		),
	];
	let (status, text) =
		post(&app(), Some(&cookie), serde_json::to_string(&rows).unwrap()).await;
	assert_eq!(status, StatusCode::OK, "{text}");
	let body: serde_json::Value = serde_json::from_str(&text).expect(&text);
	assert_eq!(
		body,
		serde_json::json!([
			{
				"key": "[\"Lady Gaga\",\"Born This Way\"]",
				"artist": "Lady Gaga",
				"title": "Born This Way",
				"cover": null,
				"tracks": [{ "id": "babab_dabaf", "title": "First" }],
			},
			{
				"key": "[\"Lady Gaga\",\"The Fame\"]",
				"artist": "Lady Gaga",
				"title": "The Fame",
				"cover": "babab_dabab",
				"tracks": [
					{ "id": "babab_dabad", "title": "First" },
					{ "id": "babab_dabab", "title": "Second" },
				],
			},
		])
	);

	// No cookie is the `public` user, and `auth_required` refuses it: the
	// shelf is a member's library, not a grouping service for strangers.
	let (status, text) = post(&app(), None, "[]".into()).await;
	assert_eq!(status, StatusCode::FORBIDDEN, "{text}");
}
