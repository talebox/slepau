//! **rilti's doors, against the router that serves** (`docs/rilti.md`,
//! slices 1–2).
//!
//! The shelf keeps nothing, so there is no state to seed for it: the rows
//! below are the shape kurji's `views/{id}/paged` answers — `Media`'s `id` and
//! `name`, and `meta.probe`'s three tags and `has_cover` — and the door's job
//! is to answer them as the shape the plan names. The playing keeps its log in
//! the box's spine, so the second half drives the real one: a play posted, a
//! history folded back, and a guest refused before the body matters.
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
use rilti::{serve, spine};
use tokio::sync::broadcast;
use tower::ServiceExt;

/// One box's router over one scratch spine — the same function [`serve::build`]
/// calls, with its path spelled out so a test owns the log it folds. The
/// [`TmpDir`](common::test_env::TmpDir) guard is handed back beside the
/// router: dropping it would take the spine's bytes with it.
fn app(test: &str) -> (common::test_env::TmpDir, Router) {
	let dir = common::test_env::TmpDir::new("rilti_door", test);
	let spine = spine::boot_at(&dir.join("rilti.spine.redb"));
	let (resources, _rx) = broadcast::channel(4);
	let state = serve::AppState { spine, resources };
	(dir, serve::router(state))
}

async fn send(
	app: &Router,
	method: &str,
	uri: &str,
	cookie: Option<&str>,
	body: Option<serde_json::Value>,
) -> (StatusCode, String) {
	// One address per call: the per-ip governor is real on this router, and a
	// test that fired seven asks from one address would be measuring the
	// token bucket instead of the doors.
	static NTH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
	let ip = format!(
		"127.0.0.{}",
		NTH.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 250 + 1
	);
	let mut req = Request::builder()
		.method(method)
		.uri(uri)
		.header("x-real-ip", ip);
	if cookie.is_some() {
		req = req.header("content-type", "application/json");
	}
	if let Some(cookie) = cookie {
		req = req.header("cookie", format!("auth={cookie}"));
	}
	let req = match body {
		Some(json) => req.body(Body::from(json.to_string())).unwrap(),
		None => req.body(Body::empty()).unwrap(),
	};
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
	let (_dir, app) = app("shelf");
	let (status, text) = send(
		&app,
		"POST",
		"/shelf",
		Some(&cookie),
		Some(serde_json::json!(rows)),
	)
	.await;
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
	let (status, text) =
		send(&app, "POST", "/shelf", None, Some(serde_json::json!([]))).await;
	assert_eq!(status, StatusCode::FORBIDDEN, "{text}");
}

/// **A play posted is a play folded back** — the door answers the shape the
/// app needs: the asker's plays, in the order they were heard, a skip carrying
/// the position it was left at, and nothing of anybody else's.
#[tokio::test]
async fn a_play_lands_and_the_history_folds_it_back() {
	lanli::test_env::init();
	let cookie = lanli::test_env::token("rubend");
	let other = lanli::test_env::token("bob");
	let (_dir, app) = app("played");

	let played = |id: &str, at: u64, heard_ms: u64, ended: &str| serde_json::json!({ "id": id, "at": at, "heard_ms": heard_ms, "ended": ended });

	// A track heard whole, then a skip on the next one.
	for body in [
		played("babab_dabad", 1_700_000_000, 213_000, "done"),
		played("babab_dabab", 1_700_000_300, 20_000, "skip"),
	] {
		let (status, text) = send(&app, "POST", "/played", Some(&cookie), Some(body)).await;
		assert_eq!(status, StatusCode::OK, "{text}");
	}

	// Somebody else's play is their own — the fold keys every read by the
	// fact's author.
	let (status, _) = send(
		&app,
		"POST",
		"/played",
		Some(&other),
		Some(played("babab_dabaf", 1_700_000_100, 1000, "stop")),
	)
	.await;
	assert_eq!(status, StatusCode::OK, "bob's play lands on the same box");

	let (status, text) = send(&app, "GET", "/history", Some(&cookie), None).await;
	assert_eq!(status, StatusCode::OK, "{text}");
	assert_eq!(
		serde_json::from_str::<serde_json::Value>(&text).expect(&text),
		serde_json::json!({
			"plays": [
				{ "id": "babab_dabad", "at": 1_700_000_000u64, "heard_ms": 213000, "ended": "done" },
				{ "id": "babab_dabab", "at": 1_700_000_300u64, "heard_ms": 20000, "ended": "skip" },
			]
		}),
		"the asker's own plays, in the order they were heard"
	);

	// A play with no record, and a play with no second, are refused rather
	// than written as facts about nothing.
	let (status, _) = send(
		&app,
		"POST",
		"/played",
		Some(&cookie),
		Some(played("", 1_700_000_000, 1, "done")),
	)
	.await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	let (status, _) = send(
		&app,
		"POST",
		"/played",
		Some(&cookie),
		Some(played("babab_dabad", 0, 1, "done")),
	)
	.await;
	assert_eq!(status, StatusCode::BAD_REQUEST);

	// And a guest reads no history at all.
	let (status, _) = send(&app, "GET", "/history", None, None).await;
	assert_eq!(status, StatusCode::FORBIDDEN);
}
