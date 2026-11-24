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
				"tracks": [{ "id": "babab_dabaf", "title": "First", "duration": 211.5 }],
			},
			{
				"key": "[\"Lady Gaga\",\"The Fame\"]",
				"artist": "Lady Gaga",
				"title": "The Fame",
				"cover": "babab_dabab",
				"tracks": [
					{ "id": "babab_dabad", "title": "First", "duration": 211.5 },
					{ "id": "babab_dabab", "title": "Second", "duration": 211.5 },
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

/// **A playlist change lands and the playlists door folds it back**
/// (`docs/rilti.md` §1, slice 4). One verb shape carries create, rename,
/// reorder and delete; the read is the fold, one row per list, newest first,
/// with the hand that wrote the winning version. A guest is refused before
/// the body matters, and a body about nothing is refused rather than written.
#[tokio::test]
async fn a_playlist_lands_and_the_playlists_door_folds_it_back() {
	lanli::test_env::init();
	let cookie = lanli::test_env::token("rubend");
	let other = lanli::test_env::token("bob");
	let (_dir, app) = app("playlists");

	let change = |id: &str, name: &str, tracks: &[&str], at: u64| serde_json::json!({ "id": id, "name": name, "tracks": tracks, "at": at });

	// Create: an album's tracks in the album's order, under the member's own
	// hand.
	let (status, text) = send(
		&app,
		"POST",
		"/playlist",
		Some(&cookie),
		Some(change(
			"rubend/sunday",
			"Sunday",
			&["a", "b", "c"],
			1_700_000_000,
		)),
	)
	.await;
	assert_eq!(status, StatusCode::OK, "{text}");

	// A second member's list lives on the same box: playlists are the
	// family's, and each row says whose hand wrote the version that won.
	let (status, text) = send(
		&app,
		"POST",
		"/playlist",
		Some(&other),
		Some(change("bob/commute", "Commute", &["z"], 1_700_000_100)),
	)
	.await;
	assert_eq!(status, StatusCode::OK, "{text}");

	let (status, text) = send(&app, "GET", "/playlists", Some(&cookie), None).await;
	assert_eq!(status, StatusCode::OK, "{text}");
	assert_eq!(
		serde_json::from_str::<serde_json::Value>(&text).expect(&text),
		serde_json::json!({
			"playlists": [
				{ "id": "bob/commute", "name": "Commute", "tracks": ["z"], "at": 1_700_000_100u64, "rev": 1, "author": "bob", "creator": "bob" },
				{ "id": "rubend/sunday", "name": "Sunday", "tracks": ["a", "b", "c"], "at": 1_700_000_000u64, "rev": 1, "author": "rubend", "creator": "rubend" },
			]
		}),
		"the folded lists, newest write first"
	);

	// Reorder, then rename: the same verb, the version counted on.
	for body in [
		change("rubend/sunday", "Sunday", &["b", "a", "c"], 1_700_000_200),
		change(
			"rubend/sunday",
			"Sunday best",
			&["b", "a", "c"],
			1_700_000_300,
		),
	] {
		let (status, text) = send(&app, "POST", "/playlist", Some(&cookie), Some(body)).await;
		assert_eq!(status, StatusCode::OK, "{text}");
	}
	let (status, text) = send(&app, "GET", "/playlists", Some(&cookie), None).await;
	assert_eq!(status, StatusCode::OK, "{text}");
	let body: serde_json::Value = serde_json::from_str(&text).expect(&text);
	assert_eq!(body["playlists"][0]["name"], "Sunday best");
	assert_eq!(
		body["playlists"][0]["tracks"],
		serde_json::json!(["b", "a", "c"])
	);
	assert_eq!(body["playlists"][0]["rev"], 3);
	// **who made it** (audit row 16): the last hand is still rubend's here, and
	// the creator is the same hand because nobody else touched it; bob's list
	// is bob's.
	assert_eq!(body["playlists"][0]["author"], "rubend");
	assert_eq!(body["playlists"][0]["creator"], "rubend");
	assert_eq!(body["playlists"][1]["creator"], "bob");

	// Delete: `deleted: true`, the list gone from the fold, bob's untouched.
	let (status, text) = send(
		&app,
		"POST",
		"/playlist",
		Some(&cookie),
		Some(serde_json::json!({
			"id": "rubend/sunday", "name": "", "tracks": [], "at": 1_700_000_400u64, "deleted": true
		})),
	)
	.await;
	assert_eq!(status, StatusCode::OK, "{text}");
	let (status, text) = send(&app, "GET", "/playlists", Some(&cookie), None).await;
	assert_eq!(status, StatusCode::OK, "{text}");
	let body: serde_json::Value = serde_json::from_str(&text).expect(&text);
	assert_eq!(
		body["playlists"],
		serde_json::json!([
			{ "id": "bob/commute", "name": "Commute", "tracks": ["z"], "at": 1_700_000_100u64, "rev": 1, "author": "bob", "creator": "bob" }
		]),
		"the tombstone wins and leaves no row; a delete is never an absence"
	);

	// The ranker reads the same fold (slice 4's optional term): the album
	// holding bob's listed track is offered for the list's own name.
	let (status, text) = send(
		&app,
		"POST",
		"/suggest",
		Some(&cookie),
		Some(serde_json::json!({
			"now": 1_700_000_500u64,
			"albums": [{
				"key": "z-album", "artist": "Someone", "title": "Zed", "cover": null,
				"tracks": [{ "id": "z", "title": "Zed" }]
			}]
		})),
	)
	.await;
	assert_eq!(status, StatusCode::OK, "{text}");
	assert!(
		text.contains("it's on your Commute list"),
		"a family list is a reason the ranker can say: {text}"
	);
	// **And the door says whether it had anything to go on.** This member has
	// played nothing, so the rail's offers come from the collection's shape and
	// the screen says so above them (`suggest::Answer::cold`).
	let body: serde_json::Value = serde_json::from_str(&text).expect(&text);
	assert_eq!(body["cold"], serde_json::json!(true), "{text}");

	// A change about nothing, at no second, or with no name, is refused.
	for body in [
		change("", "Sunday", &["a"], 1_700_000_000),
		change("rubend/x", "Sunday", &["a"], 0),
		change("rubend/x", "", &["a"], 1_700_000_000),
	] {
		let (status, _) = send(&app, "POST", "/playlist", Some(&cookie), Some(body)).await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
	}

	// And a guest reads and writes nothing.
	let (status, _) = send(
		&app,
		"POST",
		"/playlist",
		None,
		Some(change("guest/x", "Nope", &[], 1_700_000_000)),
	)
	.await;
	assert_eq!(status, StatusCode::FORBIDDEN);
	let (status, _) = send(&app, "GET", "/playlists", None, None).await;
	assert_eq!(status, StatusCode::FORBIDDEN);
}

/// **What's next is the asker's own** (`docs/rilti.md` §3, slice 3): the door
/// ranks the shelf it is handed over the history the session owns, and says
/// why each album is offered. One member's plays never move another's
/// suggestions — the body carries no history at all, so it cannot.
#[tokio::test]
async fn the_suggest_door_ranks_the_askers_own_listening() {
	lanli::test_env::init();
	let cookie = lanli::test_env::token("rubend");
	let other = lanli::test_env::token("bob");
	let (_dir, app) = app("suggest");

	// One fixed hour: the ask's clock is the device's, and a test owns it.
	const NOW: u64 = 1_700_001_000;

	// The shelf, handed back exactly as `POST /shelf` answers it — that is why
	// the door takes the same shape the screen already holds. Three albums by
	// one artist, so a cold start has a shape to answer from.
	let albums = serde_json::json!([
		{
			"key": "fame",
			"artist": "Lady Gaga",
			"title": "The Fame",
			"cover": "f1",
			"tracks": [
				{ "id": "f1", "title": "First" },
				{ "id": "f2", "title": "Second" },
			],
		},
		{
			"key": "born",
			"artist": "Lady Gaga",
			"title": "Born This Way",
			"cover": null,
			"tracks": [{ "id": "b1", "title": "First" }],
		},
		{
			"key": "artpop",
			"artist": "Lady Gaga",
			"title": "Artpop",
			"cover": null,
			"tracks": [{ "id": "p1", "title": "First" }],
		},
	]);
	// No `tz_offset` on the wire: every caller that predates the field still
	// works (`Ask`'s `#[serde(default)]`), and UTC is the default.
	let ask = serde_json::json!({ "now": NOW, "albums": albums, "limit": 3 });

	// An empty history still answers: the collection's own shape, the shelf's
	// own albums, the one sentence that says so.
	let (status, text) =
		send(&app, "POST", "/suggest", Some(&cookie), Some(ask.clone())).await;
	assert_eq!(status, StatusCode::OK, "{text}");
	let body: serde_json::Value = serde_json::from_str(&text).expect(&text);
	let picks = body["picks"].as_array().expect(&text);
	assert_eq!(picks.len(), 3, "every album has the shape to be offered");
	assert_eq!(picks[0]["key"], "artpop", "a tie breaks on the id");
	assert_eq!(
		picks[0]["why"], "your library keeps 3 of Lady Gaga's albums",
		"the shape names the artist it read"
	);
	assert_eq!(
		picks[0]["artist"], "Lady Gaga",
		"the shelf's album rides whole"
	);
	assert_eq!(picks[0]["tracks"][0]["id"], "p1");
	assert_eq!(body["cold"], serde_json::json!(true), "nothing played yet");
	assert_eq!(
		body["quiet"],
		serde_json::json!(false),
		"a shape is an offer"
	);

	// Rubend hears The Fame whole and skips Born This Way after 3 s.
	let played = |id: &str, heard_ms: u64, ended: &str| serde_json::json!({ "id": id, "at": NOW - 200, "heard_ms": heard_ms, "ended": ended });
	for body in [
		played("f1", 210_000, "done"),
		played("f2", 190_000, "done"),
		played("b1", 3_000, "skip"),
	] {
		let (status, text) = send(&app, "POST", "/played", Some(&cookie), Some(body)).await;
		assert_eq!(status, StatusCode::OK, "{text}");
	}

	let (status, text) =
		send(&app, "POST", "/suggest", Some(&cookie), Some(ask.clone())).await;
	assert_eq!(status, StatusCode::OK, "{text}");
	let body: serde_json::Value = serde_json::from_str(&text).expect(&text);
	assert_eq!(
		body["picks"][0]["key"], "fame",
		"the album heard whole is first"
	);
	assert_eq!(body["picks"][0]["why"], "you finished it tonight");
	assert_eq!(
		body["cold"],
		serde_json::json!(false),
		"three plays is a history, not a thin one"
	);
	// **A brake is not an offer** (the owner, 2026-11-28): the album whose
	// only play is a skip is not on the rail at all, so its *you skipped it
	// after 3 s* is nowhere in the answer — the door never recommends the
	// least-hated record.
	assert!(
		!body["picks"]
			.as_array()
			.unwrap()
			.iter()
			.any(|pick| pick["key"] == "born"),
		"a skipped album is a brake, not a pick: {text}"
	);
	assert!(!text.contains("you skipped it after 3 s"), "{text}");

	// **A reload asks again and hears the same pick**: the same history in the
	// same hour is the same answer, and nothing about it was stored.
	let (status, again) =
		send(&app, "POST", "/suggest", Some(&cookie), Some(ask.clone())).await;
	assert_eq!(status, StatusCode::OK, "{again}");
	assert_eq!(again, text, "the first pick survives asking again");

	// Bob has played nothing, so his answer is the empty history's — the same
	// shelf, the same hour, a different member's fold.
	let (status, text) =
		send(&app, "POST", "/suggest", Some(&other), Some(ask.clone())).await;
	assert_eq!(status, StatusCode::OK, "{text}");
	let bob: serde_json::Value = serde_json::from_str(&text).expect(&text);
	assert_eq!(bob["picks"][0]["key"], "artpop");
	assert_eq!(
		bob["picks"][0]["why"],
		"your library keeps 3 of Lady Gaga's albums"
	);
	assert_eq!(bob["cold"], serde_json::json!(true));
	assert!(
		!text.contains("you finished it"),
		"rubend's plays are not bob's: {text}"
	);

	// **Cold is thinness, not emptiness** (the owner, 2026-11-28): bob's first
	// two plays still leave the shape talking, and the third is a history.
	for body in [played("f1", 210_000, "done"), played("f2", 210_000, "done")] {
		let (status, _) = send(&app, "POST", "/played", Some(&other), Some(body)).await;
		assert_eq!(status, StatusCode::OK);
	}
	let (status, text) =
		send(&app, "POST", "/suggest", Some(&other), Some(ask.clone())).await;
	assert_eq!(status, StatusCode::OK, "{text}");
	let thin: serde_json::Value = serde_json::from_str(&text).expect(&text);
	assert_eq!(
		thin["cold"],
		serde_json::json!(true),
		"two plays cannot fill a rail; the shape is still most of it"
	);
	let (status, _) = send(
		&app,
		"POST",
		"/played",
		Some(&other),
		Some(played("b1", 3_000, "skip")),
	)
	.await;
	assert_eq!(status, StatusCode::OK);
	let (status, text) =
		send(&app, "POST", "/suggest", Some(&other), Some(ask.clone())).await;
	assert_eq!(status, StatusCode::OK, "{text}");
	let warm: serde_json::Value = serde_json::from_str(&text).expect(&text);
	assert_eq!(warm["cold"], serde_json::json!(false), "the third play");

	// **Nothing stands out** is the door's own word: a shelf of one album the
	// member skipped has nothing positive to offer, and the answer says so
	// rather than handing back the brake as a pick.
	let carol = lanli::test_env::token("carol");
	let (status, _) = send(
		&app,
		"POST",
		"/played",
		Some(&carol),
		Some(
			serde_json::json!({ "id": "q1", "at": NOW - 60, "heard_ms": 30_000, "ended": "skip" }),
		),
	)
	.await;
	assert_eq!(status, StatusCode::OK);
	let one = serde_json::json!({
		"now": NOW,
		"albums": [{
			"key": "quiet",
			"artist": "Mira Vane",
			"title": "Night Ferry",
			"tracks": [{ "id": "q1", "title": "First" }],
		}],
	});
	let (status, text) = send(&app, "POST", "/suggest", Some(&carol), Some(one)).await;
	assert_eq!(status, StatusCode::OK, "{text}");
	let quiet: serde_json::Value = serde_json::from_str(&text).expect(&text);
	assert_eq!(quiet["picks"], serde_json::json!([]), "{text}");
	assert_eq!(
		quiet["quiet"],
		serde_json::json!(true),
		"the rail is empty because nothing stood out: {text}"
	);

	// A guest asks nothing at all.
	let (status, _) = send(
		&app,
		"POST",
		"/suggest",
		None,
		Some(serde_json::json!({ "now": NOW, "albums": [] })),
	)
	.await;
	assert_eq!(status, StatusCode::FORBIDDEN);
}

/// **The ask's body is capped at the door** (`POST /suggest`): every album is
/// scored against the whole pool, so an uncapped list is quadratic work in one
/// poll and nothing yields to the timeout. The refusal names the ceiling, the
/// way kurji's paged door names its own — a sentence, not a silent truncation.
#[tokio::test]
async fn an_ask_past_the_album_or_track_cap_is_refused_by_name() {
	lanli::test_env::init();
	let cookie = lanli::test_env::token("rubend");
	let (_dir, app) = app("suggest_cap");

	let album = |key: String, tracks: serde_json::Value| {
		serde_json::json!({
			"key": key,
			"artist": "Lady Gaga",
			"title": "A",
			"tracks": tracks,
		})
	};

	let too_many: Vec<serde_json::Value> = (0..=rilti::suggest::MAX_ALBUMS)
		.map(|n| album(format!("k{n}"), serde_json::json!([])))
		.collect();
	let (status, text) = send(
		&app,
		"POST",
		"/suggest",
		Some(&cookie),
		Some(serde_json::json!({ "now": 1_700_001_000, "albums": too_many })),
	)
	.await;
	assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{text}");
	assert!(
		text.contains(&rilti::suggest::MAX_ALBUMS.to_string()),
		"the refusal names the cap: {text}"
	);

	let crowded: Vec<serde_json::Value> = (0..=rilti::suggest::MAX_TRACKS)
		.map(|n| serde_json::json!({ "id": format!("t{n}"), "title": "t" }))
		.collect();
	let (status, text) = send(
		&app,
		"POST",
		"/suggest",
		Some(&cookie),
		Some(serde_json::json!({
			"now": 1_700_001_000,
			"albums": [album("k".into(), serde_json::json!(crowded))],
		})),
	)
	.await;
	assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{text}");
	assert!(
		text.contains(&rilti::suggest::MAX_TRACKS.to_string()),
		"the refusal names the cap: {text}"
	);
}
