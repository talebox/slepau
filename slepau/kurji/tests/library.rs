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

use axum::{
	Router,
	body::Body,
	http::{Request, StatusCode},
};
use common::{
	fenced::Fence,
	socket::ResourceMessage,
	test_env::TmpDir,
	utils::{LockRecover, LockedAtomic},
};
use kurji::{
	derive,
	db::DB,
	serve::{self, AppState},
};
use lanli::db::{
	B3, DB as Library, DBData,
	spine::{Spine, load},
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

/// A librarian's store on a tmp dir with a real local spine — the shape
/// `serve::build` opens (`lanli::db::spine::boot_at`), minus the box's home.
fn library_at(test: &str) -> (TmpDir, LockedAtomic<Library>) {
	let dir = TmpDir::new("kurji_library_doors", test);
	let spine = Spine::open(&dir.path().join("library.spine.redb")).unwrap();
	spine.import(&DBData::default()).unwrap();
	(dir, Arc::new(RwLock::new(load(spine))))
}

/// The box the doors are mounted on, with nothing running behind it but the
/// library — the kernel of `serve::build`.
fn app(library: &LockedAtomic<Library>) -> Router {
	let state = AppState {
		db: Arc::new(RwLock::new(DB::default())),
		library: library.clone(),
		derive: derive::Handle::channel().0,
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
			BTreeMap::from([(id, lanli::db::Facts {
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

/// **The librarian-only doors are not mounted any more**
/// (`docs/lanli_plan.md` §5.3). They existed so a separate lanli process
/// could read this box over loopback; the loop is a kurji task and reads
/// its own store in process, so the doors — and the `lanli:read` grant
/// they were gated on — retired with the listener.
///
/// A logged-in member asking anyway gets the same 404 a typo gets: not a
/// refusal, because there is nothing there to refuse.
#[tokio::test]
async fn the_librarian_only_doors_are_not_mounted() {
	lanli::test_env::init();
	let (_dir, library) = library_at("retired");
	let app = app(&library);
	for uri in [
		"/kurji/librarian/blob/00",
		"/kurji/librarian/thumb/00",
		"/kurji/librarian/hear/00",
		"/kurji/librarian/state",
		"/kurji/librarian/seq",
	] {
		let (status, _) = ask(&app, "anna", uri).await;
		assert_eq!(status, StatusCode::NOT_FOUND, "{uri} should be gone");
	}
	// `/facts` is the one spelling a *record* door still answers for — it is
	// a path segment like any other to `/{id}` — so it is not a 404 but the
	// record door's own "that isn't an id": the feed is gone, and what is
	// there is somebody else's door.
	let (status, _) = ask(&app, "anna", "/kurji/facts").await;
	assert_eq!(status, StatusCode::BAD_REQUEST, "the feed is not there");
	// …and the reader they were built for is the one that stayed.
	let (status, _) = ask(&app, "anna", "/kurji/about?b3=00").await;
	assert_eq!(status, StatusCode::NOT_FOUND, "nothing there, said honestly");
}
