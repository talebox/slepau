//! **The library's doors, end to end** — in the store's own process
//! (`docs/lanli_plan.md` §5.1).
//!
//! These cells need the household's *identity*: the one-box session fixture
//! (a box key, the record in force, and the cookie minted from them) and the
//! box's PASETO pair, both of which write into this process's home and
//! install a `Plane` for it. `docs/testing.md`'s runner gives every test its
//! own process — `cargo nextest`, one process per test — but the crate's unit
//! cells share one under a bare `cargo test`, so the tests that need a real
//! cookie live out here, in their own binary, where they can disturb nothing
//! else in the suite.
//!
//! Everything else is `pub` on purpose: a door driven from another crate is
//! a door driven on the wiring that serves.

use std::{
	collections::BTreeMap,
	sync::{Arc, RwLock},
};

use auth::UserClaims;
use axum::{
	Router,
	body::Body,
	extract::{Extension, State},
	http::{HeaderMap, Request},
};
use common::{
	fenced::Fence,
	socket::ResourceMessage,
	test_env::TmpDir,
	utils::{LockRecover, LockedAtomic},
};
use hyper::StatusCode;
use kurji::{
	db::DB,
	librarian::{self, RowsBody, UnionBody},
	serve::{self, AppState},
};
use lanli::db::{
	B3, DB as Library, DBData, Facts,
	spine::{Op, Rows, Spine, load},
};
use tokio::sync::broadcast;
use tower::ServiceExt;

/// A fixture hash from a stem — the spelling lanli's own fixtures read by
/// (`lanli::db`'s `b3`, which is `cfg(test)` in its crate). Hex-encoding a
/// stem's bytes keeps the stems' own order, which is what the fixtures sort
/// by.
fn b3(stem: &str) -> B3 {
	let mut hex = String::with_capacity(64);
	while hex.len() < 64 {
		for byte in stem.bytes() {
			hex.push_str(&format!("{byte:02x}"));
		}
	}
	hex.truncate(64);
	B3::parse(&hex).expect("a 64-character hex string is a hash")
}

fn member(user: &str) -> UserClaims {
	UserClaims {
		user: user.into(),
		..Default::default()
	}
}

/// A librarian's store on a tmp dir with a real local spine — the shape
/// `serve::build` opens (`lanli::db::spine::boot_at`), minus the box's home.
fn library_at(test: &str) -> (TmpDir, LockedAtomic<Library>) {
	let dir = TmpDir::new("kurji_library_doors", test);
	let spine = Spine::open(&dir.path().join("library.spine.redb")).unwrap();
	spine.import(&DBData::default()).unwrap();
	(dir, Arc::new(RwLock::new(load(spine))))
}

/// The `Authorization` a running librarian carries: its own service token,
/// minted the way it mints one per call.
fn service_headers() -> HeaderMap {
	let mut headers = HeaderMap::new();
	headers.insert(
		hyper::header::AUTHORIZATION,
		format!("Bearer {}", auth::service::mint("lanli"))
			.parse()
			.unwrap(),
	);
	headers
}

/// The box the doors are mounted on, with nothing running behind it but the
/// library — the kernel of `serve::build`.
fn app(library: &LockedAtomic<Library>) -> Router {
	let state = AppState {
		db: Arc::new(RwLock::new(DB::default())),
		library: library.clone(),
		resource_tx: broadcast::channel::<ResourceMessage>(8).0,
		pool: None,
		task_tx: tokio::sync::mpsc::channel(1).0,
		shutdown_rx: tokio::sync::watch::channel(()).1,
	};
	serve::router(state, Fence::solo("north", "north/media"))
}

/// One `GET` through the router with a member's cookie, the way nginx hands
/// one over, answering the status and the body as it came.
async fn ask(app: &Router, user: &str, uri: &str) -> (StatusCode, String) {
	let req = Request::builder()
		.method("GET")
		.uri(uri)
		.header("cookie", format!("auth={}", lanli::test_env::token(user)))
		.header("x-real-ip", "127.0.0.1")
		.body(Body::empty())
		.unwrap();
	let res = app.clone().oneshot(req).await.unwrap();
	let status = res.status();
	let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
		.await
		.unwrap();
	(status, String::from_utf8_lossy(&bytes).into_owned())
}

/// **The library's four doors, driven the way the router mounts them.**
///
/// A plain member is refused, and both a `lanli:read` cap and the running
/// librarian's own service token are let through — the token being what
/// `POST /librarian/rows` really sees, since that is how lanli speaks.
#[tokio::test]
async fn the_library_doors_answer_the_librarian_and_nobody_else() {
	// The service-token half needs the box's PASETO pair (`KP` panics
	// without it): lanli's fixture mints one in this process's home, the
	// same pair every door on the box verifies against.
	lanli::test_keys();
	let (_dir, library) = library_at("doors");
	let anna = member("anna");

	// A member is refused: the store is the librarian's, register and all
	let refused = librarian::state(
		HeaderMap::new(),
		State(library.clone()),
		Extension(anna.clone()),
	)
	.await;
	assert_eq!(
		refused.err().map(|(code, _)| code),
		Some(StatusCode::FORBIDDEN)
	);
	let refused = librarian::seq(
		HeaderMap::new(),
		State(library.clone()),
		Extension(anna.clone()),
	)
	.await;
	assert_eq!(
		refused.err().map(|(code, _)| code),
		Some(StatusCode::FORBIDDEN)
	);

	// The cap reads it…
	let mut capped = member("watcher");
	capped.caps = [auth::CAP_LANLI_READ.to_string()].into();
	let whole =
		librarian::state(HeaderMap::new(), State(library.clone()), Extension(capped))
			.await
			.unwrap();
	assert!(
		serde_json::to_value(&whole.0).unwrap()["facts"]
			.as_object()
			.unwrap()
			.is_empty(),
		"an empty store, honestly empty"
	);

	// …and lanli's own token does, which is what a running librarian knocks
	// with: read, and write through the rows door.
	let headers = service_headers();
	let before = librarian::seq(
		headers.clone(),
		State(library.clone()),
		Extension(member("public")),
	)
	.await
	.unwrap()
	.0["seq"]
		.as_u64()
		.unwrap();
	let told = lanli::told::Told {
		id: "t1".into(),
		text: "the lake".into(),
		by: "anna".into(),
		when: 7,
		..Default::default()
	};
	let landed = librarian::rows(
		headers.clone(),
		State(library.clone()),
		Extension(member("public")),
		axum::Json(RowsBody {
			author: "lanli".into(),
			rows: Rows {
				told_put: vec![told.clone()],
				..Default::default()
			},
			ops: vec![Op::ToldSet { told }],
		}),
	)
	.await
	.unwrap();
	assert_eq!(landed.0["ok"], true);

	// The store says what the write said — the same store a running lanli's
	// own process writes through…
	let whole = librarian::state(
		headers.clone(),
		State(library.clone()),
		Extension(member("public")),
	)
	.await
	.unwrap();
	assert_eq!(
		serde_json::to_value(&whole.0).unwrap()["told"]
			.as_object()
			.unwrap()
			.len(),
		1,
		"the row is in the store"
	);
	// …and the door minted the op's counter from that store's own log, not
	// from anything lanli carried over the wire.
	let after = librarian::seq(
		headers.clone(),
		State(library.clone()),
		Extension(member("public")),
	)
	.await
	.unwrap()
	.0["seq"]
		.as_u64()
		.unwrap();
	assert_eq!(after, before + 1, "one op, one seq");

	// …and the union door folds nothing out of an empty cargo.
	let united = librarian::union(
		headers,
		State(library.clone()),
		Extension(member("public")),
		axum::Json(UnionBody { facts: Vec::new() }),
	)
	.await
	.unwrap();
	assert_eq!(united.0["landed"], 0);
}

/// **The stage's witness, at unit level** (`docs/lanli_plan.md` §5.1): the
/// derived columns and the register answer **through kurji's own router**,
/// out of kurji's own store, with no librarian process in the test at all.
///
/// The library is built through lanli's own API — a look in the cache, a
/// sweep's facts, a tell — because kurji can call them now, and the whole
/// point of the move is that it does not need the librarian to.
#[tokio::test]
async fn the_household_reader_answers_from_kurjis_own_store() {
	// The one-box session fixture: a box key, a record in force and the
	// cookie minted from them — what a member's ask carries.
	lanli::test_env::init();
	let (_dir, library) = library_at("about");
	let id = b3("aa");
	{
		let mut db = library.wlock();
		// The look's answer, in the cache — the shape the pass leaves
		// behind, and where a caption really comes from: the sweep refills
		// every row's look fields from it (`db::cache::fill_looks`).
		db.remember(
			lanli::look::key_of("image", &id),
			lanli::look::judgment_of(
				"test-model",
				&lanli::look::Look {
					caption: "A paddle boat floats on a lake.".into(),
					tags: vec!["lake".into(), "boat".into()],
					..Default::default()
				},
				0,
				7,
			),
		);
		db.absorb_sweep(
			BTreeMap::from([(id, Facts {
				kind: "image".into(),
				name: "lake.jpg".into(),
				media: "id_a".into(),
				owners: ["anna".to_string()].into(),
				..Default::default()
			})]),
			BTreeMap::new(),
		);
		db.tell("anna", &[id], "the lake, summer 1999", 7).unwrap();
	}
	let app = app(&library);

	// The owner's ask: what the look saw and what she said about it.
	let (status, text) = ask(&app, "anna", &format!("/kurji/about?b3={}", id.hex())).await;
	assert_eq!(status, StatusCode::OK, "{text}");
	let body: serde_json::Value = serde_json::from_str(&text).expect(&text);
	assert_eq!(body["caption"], "A paddle boat floats on a lake.");
	assert_eq!(body["tags"], serde_json::json!(["lake", "boat"]));
	assert_eq!(body["told"][0]["text"], "the lake, summer 1999");
	assert_eq!(body["told"][0]["by"], "anna");

	// …and nginx's spelling answers the same, since it strips `/kurji/`.
	let (status, _) = ask(&app, "anna", &format!("/about?b3={}", id.hex())).await;
	assert_eq!(status, StatusCode::OK);

	// A stranger's ask: not theirs, so nothing there — the same 404 an
	// unknown hash gets, never a sentence about what they can't see.
	let (status, _) = ask(&app, "bob", &format!("/kurji/about?b3={}", id.hex())).await;
	assert_eq!(status, StatusCode::NOT_FOUND);
}

/// **The door and the door's other side speak one protocol.** The two halves
/// of the frozen wire (`docs/lanli_plan.md` §2) are written in two crates on
/// purpose — lanli's client (`lanli::db::door`) and kurji's doors, here — so
/// this is the cell that binds them: a real listener with kurji's own router
/// behind it, and lanli's own `Spine::connect` in front, booting from the
/// door, writing through it, and being answered back out of the box that
/// took the write.
///
/// The client is blocking, as every stage-1 write is, so it rides
/// `spawn_blocking` while the listener's task answers on the runtime.
#[tokio::test]
async fn the_door_and_its_other_side_speak_one_protocol() {
	// The session fixture too, not just the key pair: the write below is
	// read back through `/about`, which is a member's door.
	lanli::test_env::init();
	let (_dir, library) = library_at("door");
	let app = app(&library);
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let base = format!("http://{}", listener.local_addr().unwrap());
	let serving = app.clone();
	let server = tokio::spawn(async move { axum::serve(listener, serving).await.unwrap() });

	let id = b3("aa");
	let client_base = base.clone();
	let (before, told_len) = tokio::task::spawn_blocking(move || {
		// What lanli's process boots with: the door, and the state behind it
		// (`GET /librarian/state`).
		let spine = Spine::connect(&client_base).unwrap();
		let before = spine.oplog_end();
		let mut db = load(spine);
		// …and what it writes: a sweep's row and a word, every one of them
		// numbered by the door (`POST /librarian/rows`).
		db.absorb_sweep(
			BTreeMap::from([(id, Facts {
				kind: "image".into(),
				name: "lake.jpg".into(),
				media: "id_a".into(),
				owners: ["anna".to_string()].into(),
				..Default::default()
			})]),
			BTreeMap::new(),
		);
		db.tell("anna", &[id], "the lake", 7).unwrap();
		let told = db.told_len();
		(before, told)
	})
	.await
	.unwrap();

	// The store holds both rows, and its log grew by the counters the door
	// minted for another process's ops.
	{
		let held = library.rlock();
		assert_eq!(held.facts_len(), 1, "the sweep's row landed in the store");
		assert_eq!(held.told_len(), 1, "and so did the word");
		assert!(
			held.spine().unwrap().oplog_end() > before,
			"the door minted the counters from its own log"
		);
	}
	assert_eq!(told_len, 1, "and the client's own view agrees");

	// …and the box that took the write answers it: a row written by another
	// process through the door is answerable here, without that process and
	// without a restart.
	let (status, text) = ask(&app, "anna", &format!("/kurji/about?b3={}", id.hex())).await;
	assert_eq!(status, StatusCode::OK, "{text}");
	assert!(text.contains("the lake"), "{text}");

	// And a second reader's boot — the state door again — sees exactly what
	// the first one wrote.
	let (facts, told) = tokio::task::spawn_blocking(move || {
		let spine = Spine::connect(&base).unwrap();
		let db = load(spine);
		(db.facts_len(), db.told_len())
	})
	.await
	.unwrap();
	assert_eq!(
		(facts, told),
		(1, 1),
		"the store is the truth, over the door"
	);
	server.abort();
}
