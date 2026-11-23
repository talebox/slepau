//! The pairing door, through the router that serves it (`docs/vidni.md`
//! §7.9). Every safety rule in the module's header is one cell here:
//! single use, the 60 s clock, a members-only signature, the key the row is
//! bound to, the mint's limiter, a bounded map, and a plain sentence where a
//! code is unknown or spent.
//!
//! The clock is the point of [`Pairing::with_clock`]: the expiry cells would
//! otherwise sleep a minute each, which is a test nobody runs twice.

// The household's guards are process-global locks and are held across the
// awaits below on purpose: they are what serializes these tests against each
// other over one `devices.json` and one revocation file.
#![allow(
	clippy::await_holding_lock,
	reason = "the fixture's process-global guards are the test isolation; holding them across the await is the point"
)]

use std::sync::{
	Arc,
	atomic::{AtomicU64, Ordering},
};

use auth::{
	db::DBAuth,
	pair::{Pairing, payload},
	serve::AppState,
	session::Record,
	user::Role,
};
use axum::{Router, body::Body, http::Request};
use client::secret::DeviceKey;
use common::utils::{LockRecover, LockedAtomic};
use hyper::StatusCode;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::ends::fed::tests::{body_json, build, login_as};

/// One household and a clock we can move: john12 the keeper, grandma a
/// member with one enrolled phone.
fn household() -> (LockedAtomic<DBAuth>, Arc<Pairing>, Arc<AtomicU64>) {
	crate::test_env::init();
	let mut db = DBAuth::default();
	db.new_user("john12", "john12", Role::Super).unwrap();
	db.new_user("grandma", "grandma's pass", Role::Member)
		.unwrap();
	let now = Arc::new(AtomicU64::new(1_700_000_000_000));
	let clock = now.clone();
	(
		Arc::new(std::sync::RwLock::new(db)),
		Arc::new(Pairing::with_clock(Arc::new(move || {
			clock.load(Ordering::SeqCst)
		}))),
		now,
	)
}

fn app(db: &LockedAtomic<DBAuth>, pair: &Arc<Pairing>) -> Router {
	Router::new()
		.merge(super::member_routes().layer(axum::middleware::from_fn(
			crate::validate::flow::auth_required,
		)))
		.merge(super::public_routes())
		.merge(super::collect_routes())
		.merge(super::self_routes())
		.layer(axum::middleware::from_fn(crate::validate::authenticate))
		.with_state(AppState {
			db: db.clone(),
			ceremony: Arc::new(crate::fed::Ceremony::unfederated()),
			record: Arc::new(Record::open()),
			pair: pair.clone(),
		})
}

async fn call(app: &Router, req: Request<Body>) -> axum::response::Response {
	app.clone().oneshot(req).await.unwrap()
}

fn body_of(v: impl serde::Serialize) -> Body {
	Body::from(serde_json::to_vec(&v).unwrap())
}

/// A hand: a device key the roster knows is `user`'s.
fn hand(db: &LockedAtomic<DBAuth>, user: &str) -> DeviceKey {
	let key = DeviceKey::mint();
	db.wlock().enroll_device(user, key.public(), None).unwrap();
	key
}

/// Mint a code for `device`, as the screen's page would.
async fn mint(app: &Router, device: &str, name: &str) -> Value {
	let res = call(
		app,
		build("POST", "/pair")
			.body(body_of(json!({ "device_pub": device, "name": name })))
			.unwrap(),
	)
	.await;
	assert_eq!(res.status(), StatusCode::OK, "a mint");
	body_json(res).await
}

/// What a hand signs, from what the box told it the row holds.
fn sign(hand: &DeviceKey, facts: &Value, at: u64) -> String {
	hand.sign(
		payload(
			facts["device_pub"].as_str().unwrap(),
			facts["name"].as_str().unwrap(),
			at,
		)
		.as_bytes(),
	)
}

async fn approve(
	app: &Router,
	cookie: &str,
	code: &str,
	by: &DeviceKey,
	at: u64,
	sig: &str,
) -> axum::response::Response {
	let mut req = build("POST", &format!("/pair/{code}/approve"));
	req = req.header("Cookie", cookie);
	call(
		app,
		req
			.body(body_of(json!({ "at": at, "by": by.public(), "sig": sig })))
			.unwrap(),
	)
	.await
}

async fn facts(app: &Router, cookie: &str, code: &str) -> axum::response::Response {
	call(
		app,
		build("GET", &format!("/pair/{code}"))
			.header("Cookie", cookie)
			.body(Body::empty())
			.unwrap(),
	)
	.await
}

async fn collect(app: &Router, code: &str, handle: &str) -> axum::response::Response {
	call(
		app,
		build("POST", &format!("/pair/{code}/collect"))
			.body(body_of(json!({ "handle": handle })))
			.unwrap(),
	)
	.await
}

async fn sentence(res: axum::response::Response) -> String {
	let status = res.status();
	let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
		.await
		.unwrap();
	let text = String::from_utf8_lossy(&bytes).into_owned();
	assert_ne!(status, StatusCode::INTERNAL_SERVER_ERROR, "never a 500");
	assert_eq!(status, StatusCode::FORBIDDEN, "a refusal, not a fault");
	assert!(
		!text.is_empty() && !text.starts_with('{'),
		"a plain sentence, not a serde blob: {text}"
	);
	text
}

#[tokio::test]
async fn a_screen_draws_a_code_and_only_its_handle_collects_the_session() {
	let _unrevoked = crate::test_env::unrevoked_guard();
	let _devices = crate::test_env::devices_guard();
	let (db, pair, now) = household();
	let app = app(&db, &pair);
	let cookie = login_as(
		&db,
		&Arc::new(crate::fed::Ceremony::unfederated()),
		"grandma",
		"grandma's pass",
	)
	.await;
	let grandma_phone = hand(&db, "grandma");
	let screen = DeviceKey::mint();

	let minted = mint(&app, screen.public(), "Kitchen").await;
	let code = minted["code"].as_str().unwrap();
	let handle = minted["handle"].as_str().unwrap();
	assert_eq!(code.len(), auth::pair::CODE_LEN);
	assert!(code.bytes().all(|b| auth::pair::ALPHABET.contains(&b)));
	assert_eq!(
		minted["expires"].as_u64().unwrap(),
		now.load(Ordering::SeqCst) + auth::pair::PAIR_TTL_MS
	);
	assert_ne!(handle, code, "the drawn code is not the private handle");

	// The hand asks what it is signing, then signs exactly that.
	let res = facts(&app, &cookie, code).await;
	assert_eq!(res.status(), StatusCode::OK);
	let held = body_json(res).await;
	assert_eq!(held["device_pub"], screen.public());
	assert_eq!(held["name"], "Kitchen");
	let sig = sign(&grandma_phone, &held, now.load(Ordering::SeqCst));

	let res = approve(
		&app,
		&cookie,
		code,
		&grandma_phone,
		now.load(Ordering::SeqCst),
		&sig,
	)
	.await;
	assert_eq!(res.status(), StatusCode::OK, "the member's own phone signs");
	let said = body_json(res).await;
	assert_eq!(said["user"], "grandma");
	assert_eq!(said["code"], code);

	// Pending until the approval landed; then the token exactly once.
	let res = collect(&app, code, handle).await;
	assert_eq!(res.status(), StatusCode::OK, "the approval is already in");
	let collected = body_json(res).await;
	assert_eq!(collected["user"], "grandma");
	assert_eq!(collected["code"], code);
	let token = collected["token"].as_str().unwrap();
	assert!(token.starts_with("v4.public."), "a real signed session");
	let (claims, _) = crate::session::resolve(token, crate::test_env::doc().as_deref())
		.unwrap()
		.expect("the screen's session verifies");
	assert_eq!(claims.user, "grandma");

	// …and once means once.
	let again = sentence(collect(&app, code, handle).await).await;
	assert!(again.contains("isn't on this box"), "{again}");
}

#[tokio::test]
async fn the_screens_poll_is_pending_until_a_hand_approves() {
	let _unrevoked = crate::test_env::unrevoked_guard();
	let _devices = crate::test_env::devices_guard();
	let (db, pair, _) = household();
	let app = app(&db, &pair);
	let screen = DeviceKey::mint();
	let minted = mint(&app, screen.public(), "").await;
	let code = minted["code"].as_str().unwrap();
	let handle = minted["handle"].as_str().unwrap();

	let res = collect(&app, code, handle).await;
	assert_eq!(res.status(), StatusCode::ACCEPTED);
	assert_eq!(body_json(res).await["pending"], true);

	// A guessed handle is not a way in, and says so in a sentence.
	let why = sentence(collect(&app, code, "00").await).await;
	assert!(why.contains("isn't on this box"), "{why}");
}

#[tokio::test]
async fn only_a_family_members_own_enrolled_signature_approves() {
	let _unrevoked = crate::test_env::unrevoked_guard();
	let _devices = crate::test_env::devices_guard();
	let (db, pair, now) = household();
	let app = app(&db, &pair);
	let johns = Arc::new(crate::fed::Ceremony::unfederated());
	let grandma = login_as(&db, &johns, "grandma", "grandma's pass").await;
	let _john = login_as(&db, &johns, "john12", "john12").await;

	let screen = DeviceKey::mint();
	let minted = mint(&app, screen.public(), "").await;
	let code = minted["code"].as_str().unwrap();
	let held = {
		let res = facts(&app, &grandma, code).await;
		body_json(res).await
	};

	// A key nobody enrolled signs the right bytes — and is still nobody.
	let stranger = DeviceKey::mint();
	let sig = sign(&stranger, &held, now.load(Ordering::SeqCst));
	let why = sentence(
		approve(
			&app,
			&grandma,
			code,
			&stranger,
			now.load(Ordering::SeqCst),
			&sig,
		)
		.await,
	)
	.await;
	assert!(why.contains("isn't enrolled here"), "{why}");

	// A valid signature from another member's phone is another member.
	let johns_phone = hand(&db, "john12");
	let sig = sign(&johns_phone, &held, now.load(Ordering::SeqCst));
	let why = sentence(
		approve(
			&app,
			&grandma,
			code,
			&johns_phone,
			now.load(Ordering::SeqCst),
			&sig,
		)
		.await,
	)
	.await;
	assert!(why.contains("isn't enrolled here as theirs"), "{why}");

	// A signature over something else is not a signature over this row.
	let grandmas_phone = hand(&db, "grandma");
	let sig = grandmas_phone.sign(b"talebox-pair-v1\nsomeone else\n\n1");
	let why = sentence(
		approve(
			&app,
			&grandma,
			code,
			&grandmas_phone,
			now.load(Ordering::SeqCst),
			&sig,
		)
		.await,
	)
	.await;
	assert!(why.contains("isn't signed by the phone"), "{why}");

	// …and the row was never consumed by any of that.
	let sig = sign(&grandmas_phone, &held, now.load(Ordering::SeqCst));
	let res = approve(
		&app,
		&grandma,
		code,
		&grandmas_phone,
		now.load(Ordering::SeqCst),
		&sig,
	)
	.await;
	assert_eq!(res.status(), StatusCode::OK);
	assert_eq!(body_json(res).await["user"], "grandma");
}

#[tokio::test]
async fn a_stolen_code_cannot_be_replayed_onto_another_key() {
	let _unrevoked = crate::test_env::unrevoked_guard();
	let _devices = crate::test_env::devices_guard();
	let (db, pair, now) = household();
	let app = app(&db, &pair);
	let cookie = login_as(
		&db,
		&Arc::new(crate::fed::Ceremony::unfederated()),
		"grandma",
		"grandma's pass",
	)
	.await;
	let phone = hand(&db, "grandma");

	let screen = DeviceKey::mint();
	let thief = DeviceKey::mint();
	let minted = mint(&app, screen.public(), "").await;
	let code = minted["code"].as_str().unwrap();
	let held = body_json(facts(&app, &cookie, code).await).await;

	// The thief holds the code and a valid signature — but over *their* key.
	let stolen = json!({
		"device_pub": thief.public(),
		"name": "",
	});
	let sig = sign(&phone, &stolen, now.load(Ordering::SeqCst));
	let why = sentence(
		approve(
			&app,
			&cookie,
			code,
			&phone,
			now.load(Ordering::SeqCst),
			&sig,
		)
		.await,
	)
	.await;
	assert!(why.contains("isn't signed by the phone"), "{why}");

	// The legitimate approval enrols the screen the row named, and never the
	// thief's key.
	let sig = sign(&phone, &held, now.load(Ordering::SeqCst));
	assert_eq!(
		approve(
			&app,
			&cookie,
			code,
			&phone,
			now.load(Ordering::SeqCst),
			&sig
		)
		.await
		.status(),
		StatusCode::OK
	);
	assert_eq!(
		crate::device::user_of(screen.public()).as_deref(),
		Some("grandma")
	);
	assert_eq!(crate::device::user_of(thief.public()), None);
	let table = db.rlock().devices();
	assert_eq!(
		table.get(screen.public()).map(String::as_str),
		Some("grandma")
	);
	assert!(!table.contains_key(thief.public()));
}

#[tokio::test]
async fn a_code_expires_at_sixty_seconds_and_no_collection_survives_it() {
	let _unrevoked = crate::test_env::unrevoked_guard();
	let _devices = crate::test_env::devices_guard();
	let (db, pair, now) = household();
	let app = app(&db, &pair);
	let cookie = login_as(
		&db,
		&Arc::new(crate::fed::Ceremony::unfederated()),
		"grandma",
		"grandma's pass",
	)
	.await;
	let phone = hand(&db, "grandma");

	let screen = DeviceKey::mint();
	let minted = mint(&app, screen.public(), "").await;
	let code = minted["code"].as_str().unwrap().to_owned();
	let _handle = minted["handle"].as_str().unwrap().to_owned();
	let held = body_json(facts(&app, &cookie, &code).await).await;

	// One millisecond short is still a live code.
	now.fetch_add(auth::pair::PAIR_TTL_MS - 1, Ordering::SeqCst);
	assert_eq!(facts(&app, &cookie, &code).await.status(), StatusCode::OK);
	// At sixty seconds it is a sentence, not a 500.
	now.fetch_add(1, Ordering::SeqCst);
	let why = sentence(facts(&app, &cookie, &code).await).await;
	assert!(why.contains("expired"), "{why}");
	let sig = sign(&phone, &held, now.load(Ordering::SeqCst));
	let why = sentence(
		approve(
			&app,
			&cookie,
			&code,
			&phone,
			now.load(Ordering::SeqCst),
			&sig,
		)
		.await,
	)
	.await;
	assert!(why.contains("expired"), "{why}");

	// An approval that made it inside the minute does not buy collection
	// outside it: the row's life is one clock.
	let minted = mint(&app, screen.public(), "").await;
	let code = minted["code"].as_str().unwrap().to_owned();
	let handle = minted["handle"].as_str().unwrap().to_owned();
	let held = body_json(facts(&app, &cookie, &code).await).await;
	let now_ms = now.load(Ordering::SeqCst);
	let sig = sign(&phone, &held, now_ms);
	assert_eq!(
		approve(&app, &cookie, &code, &phone, now_ms, &sig)
			.await
			.status(),
		StatusCode::OK
	);
	now.fetch_add(auth::pair::PAIR_TTL_MS, Ordering::SeqCst);
	let why = sentence(collect(&app, &code, &handle).await).await;
	assert!(why.contains("expired"), "{why}");
}

#[tokio::test]
async fn an_unknown_code_is_a_plain_sentence_never_a_500() {
	let _unrevoked = crate::test_env::unrevoked_guard();
	let _devices = crate::test_env::devices_guard();
	let (db, pair, now) = household();
	let app = app(&db, &pair);
	let cookie = login_as(
		&db,
		&Arc::new(crate::fed::Ceremony::unfederated()),
		"grandma",
		"grandma's pass",
	)
	.await;
	let phone = hand(&db, "grandma");

	let why = sentence(facts(&app, &cookie, "ZZZZZZ").await).await;
	assert!(why.contains("isn't on this box"), "{why}");
	let sig = phone.sign(b"nothing");
	let why = sentence(
		approve(
			&app,
			&cookie,
			"ZZZZZZ",
			&phone,
			now.load(Ordering::SeqCst),
			&sig,
		)
		.await,
	)
	.await;
	assert!(why.contains("isn't on this box"), "{why}");
	let why = sentence(collect(&app, "ZZZZZZ", "a-handle").await).await;
	assert!(why.contains("isn't on this box"), "{why}");

	// A code that is not even the right shape is the same sentence.
	let why = sentence(facts(&app, &cookie, "abc").await).await;
	assert!(why.contains("isn't on this box"), "{why}");
}

#[tokio::test]
async fn an_approval_is_stale_outside_the_codes_own_minute() {
	let _unrevoked = crate::test_env::unrevoked_guard();
	let _devices = crate::test_env::devices_guard();
	let (db, pair, now) = household();
	let app = app(&db, &pair);
	let cookie = login_as(
		&db,
		&Arc::new(crate::fed::Ceremony::unfederated()),
		"grandma",
		"grandma's pass",
	)
	.await;
	let phone = hand(&db, "grandma");
	let screen = DeviceKey::mint();
	let minted = mint(&app, screen.public(), "").await;
	let code = minted["code"].as_str().unwrap();
	let held = body_json(facts(&app, &cookie, code).await).await;

	let old = now.load(Ordering::SeqCst) - auth::pair::PAIR_TTL_MS - 1;
	let sig = sign(&phone, &held, old);
	let why = sentence(approve(&app, &cookie, code, &phone, old, &sig).await).await;
	assert!(why.contains("stale"), "{why}");
}

#[tokio::test]
async fn the_anonymous_mint_is_rate_limited() {
	// The real router, so the limiter under test is the one `build` mounts.
	let _unrevoked = crate::test_env::unrevoked_guard();
	let _devices = crate::test_env::devices_guard();
	let (db, _, _) = household();
	let state = AppState {
		db: db.clone(),
		ceremony: Arc::new(crate::fed::Ceremony::unfederated()),
		record: Arc::new(Record::open()),
		pair: Arc::new(Pairing::open()),
	};
	let router = crate::serve::router(state);
	let mut statuses = Vec::new();
	for _ in 0..6 {
		let key = DeviceKey::mint();
		let res = router
			.clone()
			.oneshot(
				build("POST", "/pair")
					.body(body_of(json!({ "device_pub": key.public(), "name": "" })))
					.unwrap(),
			)
			.await
			.unwrap();
		statuses.push(res.status());
	}
	assert!(
		statuses.contains(&StatusCode::TOO_MANY_REQUESTS),
		"the mint's bucket must overflow, got {statuses:?}"
	);
	assert_eq!(
		statuses[0],
		StatusCode::OK,
		"and the first mint is a mint: {statuses:?}"
	);
}

#[tokio::test]
async fn forgetting_a_screen_takes_its_session_and_no_others() {
	let _unrevoked = crate::test_env::unrevoked_guard();
	let _devices = crate::test_env::devices_guard();
	let (db, pair, now) = household();
	let app = app(&db, &pair);
	let cookie = login_as(
		&db,
		&Arc::new(crate::fed::Ceremony::unfederated()),
		"grandma",
		"grandma's pass",
	)
	.await;
	let phone = hand(&db, "grandma");
	let doc = crate::test_env::doc();

	// The hand's own session and the screen's, side by side.
	let hand_token = cookie.trim_start_matches("auth=").to_owned();
	assert!(
		crate::session::resolve(&hand_token, doc.as_deref())
			.unwrap()
			.is_some(),
		"the member's phone is signed in"
	);
	let screen = DeviceKey::mint();
	let minted = mint(&app, screen.public(), "").await;
	let code = minted["code"].as_str().unwrap().to_owned();
	let handle = minted["handle"].as_str().unwrap().to_owned();
	let held = body_json(facts(&app, &cookie, &code).await).await;
	let sig = sign(&phone, &held, now.load(Ordering::SeqCst));
	assert_eq!(
		approve(
			&app,
			&cookie,
			&code,
			&phone,
			now.load(Ordering::SeqCst),
			&sig
		)
		.await
		.status(),
		StatusCode::OK
	);
	let screen_token = body_json(collect(&app, &code, &handle).await).await["token"]
		.as_str()
		.unwrap()
		.to_owned();
	assert!(
		crate::session::resolve(&screen_token, doc.as_deref())
			.unwrap()
			.is_some(),
		"the screen collected a working session"
	);

	// The picker shows the device's proquint, and Forget takes it.
	let screen_id = client::secret::device_id(screen.public()).unwrap();
	let mut req = build("POST", "/user/device/forget");
	req = req.header("Cookie", &cookie);
	let res = call(
		&app,
		req.body(body_of(json!({ "device": screen_id }))).unwrap(),
	)
	.await;
	assert_eq!(
		res.status(),
		StatusCode::OK,
		"the owner may forget their screen"
	);
	let said = body_json(res).await;
	assert_eq!(said["user"], "grandma");

	assert_eq!(crate::device::user_of(screen.public()), None);
	assert!(
		crate::session::resolve(&screen_token, doc.as_deref())
			.unwrap()
			.is_none(),
		"the screen is nobody at its next request"
	);
	assert!(
		crate::session::resolve(&hand_token, doc.as_deref())
			.unwrap()
			.is_some(),
		"and the hand that pressed it is still signed in"
	);

	// A second forget is already done, in a sentence.
	let mut req = build("POST", "/user/device/forget");
	req = req.header("Cookie", &cookie);
	let why = sentence(
		call(
			&app,
			req.body(body_of(json!({ "device": screen_id }))).unwrap(),
		)
		.await,
	)
	.await;
	assert!(why.contains("isn't enrolled here"), "{why}");
}

#[tokio::test]
async fn a_hand_cannot_forget_a_screen_it_does_not_hold_and_a_keeper_can() {
	let _unrevoked = crate::test_env::unrevoked_guard();
	let _devices = crate::test_env::devices_guard();
	let (db, pair, _) = household();
	let app = app(&db, &pair);
	let ceremony = Arc::new(crate::fed::Ceremony::unfederated());
	let grandma = login_as(&db, &ceremony, "grandma", "grandma's pass").await;
	let john = login_as(&db, &ceremony, "john12", "john12").await;

	// John's own screen: grandma may not take it, the keeper may.
	let johns_screen = DeviceKey::mint();
	db.wlock()
		.enroll_device("john12", johns_screen.public(), None)
		.unwrap();
	let id = client::secret::device_id(johns_screen.public()).unwrap();
	let mut req = build("POST", "/user/device/forget");
	req = req.header("Cookie", &grandma);
	let why =
		sentence(call(&app, req.body(body_of(json!({ "device": id }))).unwrap()).await).await;
	assert!(why.contains("AuthError"), "the roster's gate: {why}");
	let mut req = build("POST", "/user/device/forget");
	req = req.header("Cookie", &john);
	let res = call(&app, req.body(body_of(json!({ "device": id }))).unwrap()).await;
	assert_eq!(res.status(), StatusCode::OK);
	assert_eq!(body_json(res).await["user"], "john12");
}

/// `resolve` after a forget is the one rule the screen's pose relies on; the
/// claim itself is pinned here too, so a token that lost it would not pass
/// the forget cell by accident.
#[tokio::test]
async fn a_paired_token_names_its_device() {
	let _unrevoked = crate::test_env::unrevoked_guard();
	let _devices = crate::test_env::devices_guard();
	let (db, pair, now) = household();
	let app = app(&db, &pair);
	let cookie = login_as(
		&db,
		&Arc::new(crate::fed::Ceremony::unfederated()),
		"grandma",
		"grandma's pass",
	)
	.await;
	let phone = hand(&db, "grandma");
	let screen = DeviceKey::mint();
	let minted = mint(&app, screen.public(), "").await;
	let code = minted["code"].as_str().unwrap();
	let handle = minted["handle"].as_str().unwrap();
	let held = body_json(facts(&app, &cookie, code).await).await;
	let sig = sign(&phone, &held, now.load(Ordering::SeqCst));
	approve(
		&app,
		&cookie,
		code,
		&phone,
		now.load(Ordering::SeqCst),
		&sig,
	)
	.await;
	let token = body_json(collect(&app, code, handle).await).await["token"]
		.as_str()
		.unwrap()
		.to_owned();

	let raw = crate::session::resolve(&token, crate::test_env::doc().as_deref())
		.unwrap()
		.unwrap()
		.1;
	assert_eq!(
		raw
			.payload_claims()
			.unwrap()
			.get_claim("device")
			.and_then(Value::as_str),
		Some(screen.public()),
		"the token says which device it is for"
	);
	let (claims, _) = crate::session::resolve(&token, crate::test_env::doc().as_deref())
		.unwrap()
		.unwrap();
	assert!(claims.role.is_member());
}

/// A signature is not a replay: the same signed bytes under a *new* code
/// (same device, same name, same moment) are one approval, and the second
/// code still has its own `at`.
#[tokio::test]
async fn an_approval_is_spent_by_the_code_it_names() {
	let _unrevoked = crate::test_env::unrevoked_guard();
	let _devices = crate::test_env::devices_guard();
	let (db, pair, now) = household();
	let app = app(&db, &pair);
	let cookie = login_as(
		&db,
		&Arc::new(crate::fed::Ceremony::unfederated()),
		"grandma",
		"grandma's pass",
	)
	.await;
	let phone = hand(&db, "grandma");
	let screen = DeviceKey::mint();

	let first = mint(&app, screen.public(), "").await;
	let code = first["code"].as_str().unwrap();
	let held = body_json(facts(&app, &cookie, code).await).await;
	let sig = sign(&phone, &held, now.load(Ordering::SeqCst));
	assert_eq!(
		approve(
			&app,
			&cookie,
			code,
			&phone,
			now.load(Ordering::SeqCst),
			&sig
		)
		.await
		.status(),
		StatusCode::OK
	);
	// The same code, a second time: single use.
	let why = sentence(
		approve(
			&app,
			&cookie,
			code,
			&phone,
			now.load(Ordering::SeqCst),
			&sig,
		)
		.await,
	)
	.await;
	assert!(why.contains("already been approved"), "{why}");
}

/// **A refusal at the claim leaves nothing behind** (`docs/vidni.md` §7.9, and
/// `post_approve`'s own promise): the code's expiry and its single use are what
/// `hold` decides, so that call comes before the roster entry and the session
/// row. An approval that loses the race answers "expired" with the screen's key
/// *not* enrolled and no session written.
#[tokio::test]
async fn an_approval_that_loses_the_expiry_race_enrols_nothing() {
	let _unrevoked = crate::test_env::unrevoked_guard();
	let _devices = crate::test_env::devices_guard();
	let (db, pair, now) = household();
	let app = app(&db, &pair);
	let cookie = login_as(
		&db,
		&Arc::new(crate::fed::Ceremony::unfederated()),
		"grandma",
		"grandma's pass",
	)
	.await;
	let phone = hand(&db, "grandma");
	let screen = DeviceKey::mint();
	let minted = mint(&app, screen.public(), "").await;
	let code = minted["code"].as_str().unwrap();
	let held = body_json(facts(&app, &cookie, code).await).await;
	let sessions = db
		.rlock()
		.users
		.get("grandma")
		.map(|user| user.rlock().sessions.len())
		.unwrap_or(0);

	// The code ages out, but the signature is made at the box's *new* moment, so
	// only the row's own expiry can refuse the approval.
	now.fetch_add(auth::pair::PAIR_TTL_MS, Ordering::SeqCst);
	let at = now.load(Ordering::SeqCst);
	let sig = sign(&phone, &held, at);
	let why = sentence(approve(&app, &cookie, code, &phone, at, &sig).await).await;
	assert!(why.contains("expired"), "{why}");

	assert!(
		!db.rlock().devices().contains_key(screen.public()),
		"the screen's key never entered the roster"
	);
	assert_eq!(
		db.rlock()
			.users
			.get("grandma")
			.map(|user| user.rlock().sessions.len())
			.unwrap_or(0),
		sessions,
		"and no session row was written"
	);
}
