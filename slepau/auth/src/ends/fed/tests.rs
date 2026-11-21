//! The ceremony doors, through the router that serves them.
//!
//! [`super::super_routes`] is mounted here behind the same `only_supers`
//! layer `serve` puts it behind, so a route added to the ceremony set is a
//! route this gating test covers without anybody remembering to add it.

// The household's guard is a process-global lock and it is held across the
// awaits below on purpose: it is what serializes these async tests against
// each other. Dropping it before the await — what the lint asks — is what
// would let two of them race over one fixture's worth of facts.
#![allow(
	clippy::await_holding_lock,
	reason = "the fixture's process-global guard is the test isolation; holding it across the await is the point"
)]

use std::{
	collections::BTreeSet,
	fs,
	path::PathBuf,
	sync::{Arc, RwLock, RwLockReadGuard},
};

use auth::{db::invite::NodeGrant, serve::AppState, user::Role};
use axum::{Router, body::Body, http::Request};
use common::{
	federation::{BoxEntry, Doc, Fed, SignedDoc, Tier, Write},
	utils::LockRecover,
};
use hyper::StatusCode;
use pool::release::RootKey;
use serde_json::{Value, json};
use tower::ServiceExt;

use super::*;

fn tmp(test: &str) -> PathBuf {
	let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.tmp"))
		.join(format!("test_auth_ends_fed_{test}"));
	fs::remove_dir_all(&dir).ok();
	fs::create_dir_all(&dir).unwrap();
	dir
}

fn key(n: u8) -> [u8; 32] {
	let mut k = [0u8; 32];
	k[0] = n;
	k[1] = n.wrapping_mul(31).wrapping_add(7);
	k[31] = n;
	k
}

/// A founding box with a doc at epoch 1, plus an admin and a capless member
/// to knock on its doors with.
///
/// `pub(crate)` because the desk's tests knock on the same box with the same
/// two people (`crate::ends::desk::tests`). A second household would be a
/// second set of facts for one screen to disagree with.
///
/// The third element is the read half of the revocation guard
/// ([`auth::test_env::unrevoked_guard`]): every test here logs the household
/// in and expects the cookie honored, which only holds while no other test
/// is publishing a watermark for these names. Riding the return value means
/// a future test can't forget it.
pub(crate) fn household(
	test: &str,
) -> (
	LockedAtomic<DBAuth>,
	Arc<Ceremony>,
	RwLockReadGuard<'static, ()>,
) {
	household_at(test, &["http://north.example:4000"])
}

/// [`household`], founded by a box that knows its door — what first boot
/// writes when `TALEBOX_ADDR` or a bound, non-wildcard front door says so
/// (FED-11). `&[]` is a box that knows none.
pub(crate) fn household_at(
	test: &str,
	addrs: &[&str],
) -> (
	LockedAtomic<DBAuth>,
	Arc<Ceremony>,
	RwLockReadGuard<'static, ()>,
) {
	let unrevoked = auth::test_env::unrevoked_guard();
	let dir = tmp(test);
	let (secret, public) = (dir.join("root.k"), dir.join("root.pub"));
	let root = RootKey::load_or_mint(&secret, &public).unwrap();
	let node_pk = key(1);
	let fed = Fed::open(&dir, root.public()).unwrap();
	fed
		.sign(
			&root,
			&Doc::bootstrap_at(
				&Doc::node_name(&node_pk),
				node_pk,
				"north",
				addrs.iter().map(|a| a.to_string()).collect(),
			),
		)
		.unwrap();

	let mut db = DBAuth::default();
	db.new_user("john12", "john12", Role::Super).unwrap();
	db.new_user("grandma", "grandma's pass", Role::Member)
		.unwrap();

	(
		Arc::new(RwLock::new(db)),
		Arc::new(Ceremony::at(&dir, &public, &secret, node_pk)),
		unrevoked,
	)
}

/// A household whose **minting box has no address of its own**: north is the
/// root and signs, south is the one dialable box, so a mint's `addrs` comes
/// back empty — the state `NodeInviteLink.svelte`'s `share_origin()` fallback
/// exists for (a box behind NAT, whose door nobody else can reach).
///
/// `Doc::check` refuses a record whose only box has no address (FED-11), so
/// this state needs the second box; it is a real family shape, not a fixture
/// trick.
fn household_without_a_door_of_its_own(
	test: &str,
) -> (
	LockedAtomic<DBAuth>,
	Arc<Ceremony>,
	RwLockReadGuard<'static, ()>,
) {
	let unrevoked = auth::test_env::unrevoked_guard();
	let dir = tmp(test);
	let (secret, public) = (dir.join("root.k"), dir.join("root.pub"));
	let root = RootKey::load_or_mint(&secret, &public).unwrap();
	let node_pk = key(1);
	let south = key(2);
	let fed = Fed::open(&dir, root.public()).unwrap();
	let mut doc = Doc::bootstrap(&Doc::node_name(&node_pk), node_pk, "north");
	doc.boxes.insert(Doc::node_name(&south), BoxEntry {
		key: south,
		household: "south".into(),
		share: 1,
		at: vec!["http://south.example:4000".into()],
		root: false,
		blind: false,
		mobile: false,
		pin: vec![],
	});
	fed.sign(&root, &doc).unwrap();

	let mut db = DBAuth::default();
	db.new_user("john12", "john12", Role::Super).unwrap();
	db.new_user("grandma", "grandma's pass", Role::Member)
		.unwrap();

	(
		Arc::new(RwLock::new(db)),
		Arc::new(Ceremony::at(&dir, &public, &secret, node_pk)),
		unrevoked,
	)
}

fn app(db: LockedAtomic<DBAuth>, ceremony: Arc<Ceremony>) -> Router {
	Router::new()
		.merge(
			super::super_routes()
				.layer(axum::middleware::from_fn(auth::validate::flow::only_supers)),
		)
		.merge(super::member_routes().layer(axum::middleware::from_fn(
			auth::validate::flow::auth_required,
		)))
		.merge(super::public_routes())
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		.with_state(AppState {
			db,
			ceremony,
			record: Arc::new(auth::session::Record::open()),
			pair: Arc::new(auth::pair::Pairing::open()),
		})
}

pub(crate) fn build(method: &str, uri: &str) -> axum::http::request::Builder {
	Request::builder()
		.method(method)
		.uri(uri)
		.header("Host", "auth.local")
		.header("X-Real-Ip", "1.2.3.4")
		.header("content-type", "application/json")
}

async fn call(
	db: &LockedAtomic<DBAuth>,
	ceremony: &Arc<Ceremony>,
	req: Request<Body>,
) -> axum::response::Response {
	app(db.clone(), ceremony.clone())
		.oneshot(req)
		.await
		.unwrap()
}

pub(crate) async fn body_json(res: axum::response::Response) -> Value {
	let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
		.await
		.unwrap();
	serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

/// Signs in through auth's own `/login`, so the cookie under test is the
/// one a browser would actually be holding.
pub(crate) async fn login_as(
	db: &LockedAtomic<DBAuth>,
	ceremony: &Arc<Ceremony>,
	user: &str,
	pass: &str,
) -> String {
	let uri = "/login";
	let router = Router::new()
		.route("/login", axum::routing::post(crate::ends::login))
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		.with_state(AppState {
			db: db.clone(),
			ceremony: ceremony.clone(),
			record: Arc::new(auth::session::Record::open()),
			pair: Arc::new(auth::pair::Pairing::open()),
		});
	let res = router
		.oneshot(
			build("POST", uri)
				.body(Body::from(
					json!({ "user": user, "pass": pass }).to_string(),
				))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(res.status(), StatusCode::OK, "login as {user}");
	res
		.headers()
		.get(axum::http::header::SET_COOKIE)
		.unwrap()
		.to_str()
		.unwrap()
		.split(';')
		.next()
		.unwrap()
		.to_owned()
}

/// Every ceremony door, as (method, uri, body). `GET /fed` is not one: the
/// doc in force is the member tier's — see [`a_member_reads_the_doc`].
fn ceremonies() -> Vec<(&'static str, &'static str, Value)> {
	vec![
		("GET", "/fed/invites", Value::Null),
		(
			"POST",
			"/fed/invites",
			json!({"grant": {"household": "south"}}),
		),
		("DELETE", "/fed/invites/babab-babab", Value::Null),
		("GET", "/fed/joins", Value::Null),
		("GET", "/fed/wake", Value::Null),
		("DELETE", "/fed/joins/babab-babab", Value::Null),
		("POST", "/fed/joins/babab-babab/approve", Value::Null),
		(
			"POST",
			"/fed/flip",
			json!({"dataset": "chunk", "to": "lusab", "dry_run": true}),
		),
		(
			"POST",
			"/fed/address",
			json!({"at": "https://north.example:4000", "dry_run": true}),
		),
		(
			"POST",
			"/fed/root/handover",
			json!({"to": "lusab", "dry_run": true}),
		),
		(
			"PUT",
			"/fed/nodes/lusab/pins",
			json!({"pins": [], "dry_run": true}),
		),
	]
}

fn with_body(
	method: &str,
	uri: &str,
	body: &Value,
	cookie: Option<&str>,
) -> Request<Body> {
	let mut req = build(method, uri);
	if let Some(cookie) = cookie {
		req = req.header("Cookie", cookie);
	}
	req
		.body(match body {
			Value::Null => Body::empty(),
			v => Body::from(v.to_string()),
		})
		.unwrap()
}

/// **Every ceremony is the keeper's** (docs/auth_super.md, Decision 3).
///
/// The one that changed: an admin is refused here too. They enrol and place
/// *boxes* — a person never passes through them — and a shell on this
/// machine is what the whole rung is drawn from.
#[tokio::test]
async fn only_the_keeper_reaches_a_ceremony() {
	let (db, ceremony, _unrevoked) = household("gate");
	db.wlock()
		.new_user("bob", "bob's pass", Role::Admin)
		.unwrap();
	let capless = login_as(&db, &ceremony, "grandma", "grandma's pass").await;
	let admin = login_as(&db, &ceremony, "bob", "bob's pass").await;
	let keeper = login_as(&db, &ceremony, "john12", "john12").await;

	for (method, uri, body) in ceremonies() {
		let anonymous = call(&db, &ceremony, with_body(method, uri, &body, None)).await;
		assert_eq!(
			anonymous.status(),
			StatusCode::FORBIDDEN,
			"anonymous {method} {uri}"
		);

		let member = call(
			&db,
			&ceremony,
			with_body(method, uri, &body, Some(&capless)),
		)
		.await;
		assert_eq!(
			member.status(),
			StatusCode::FORBIDDEN,
			"a member without the role: {method} {uri}"
		);

		let ran_the_people =
			call(&db, &ceremony, with_body(method, uri, &body, Some(&admin))).await;
		assert_eq!(
			ran_the_people.status(),
			StatusCode::FORBIDDEN,
			"an admin runs the people, not the boxes: {method} {uri}"
		);

		// The keeper gets *past the gate*. Some of these then refuse on
		// their own merits (409, a doc that doesn't name 'lusab'), which is
		// the ceremony answering rather than the door being shut.
		let res = call(&db, &ceremony, with_body(method, uri, &body, Some(&keeper))).await;
		assert_ne!(
			res.status(),
			StatusCode::FORBIDDEN,
			"the keeper is not turned away at {method} {uri}"
		);
	}
}

/// **Which devices the box can ring — and never where they are.**
///
/// A silent phone is the thing this door exists to diagnose, so the keeper
/// gets a row per registered device; the endpoint that would let anyone ring
/// it is a capability URL and rides auth's `push.json`, never this answer
/// (`slepau/auth/src/push.rs`). The cell enrols a phone the way a login does
/// and asserts the raw body carries no address.
#[tokio::test]
async fn the_keeper_sees_who_is_registered_to_be_woken() {
	let (db, ceremony, _unrevoked) = household("wake");
	let _devices = crate::test_env::devices_guard();
	crate::device::publish(Default::default());
	crate::push::publish(Default::default());

	let phone = client::secret::DeviceKey::mint();
	// A capability URL nobody may ever read back out of this door.
	let secret = "https://up.example/PHONE-SECRET-ENDPOINT";
	db.rlock()
		.enroll_device(
			"grandma",
			phone.public(),
			Some(auth::user::Push {
				kind: "unifiedpush".into(),
				endpoint: secret.into(),
			}),
		)
		.unwrap();

	let member = login_as(&db, &ceremony, "grandma", "grandma's pass").await;
	let keeper = login_as(&db, &ceremony, "john12", "john12").await;

	// A member is refused at the DB, the same gate `get_joins` keeps
	// (docs/auth_super.md, Decision 3).
	let refused = call(
		&db,
		&ceremony,
		with_body("GET", "/fed/wake", &Value::Null, Some(&member)),
	)
	.await;
	assert_eq!(refused.status(), StatusCode::FORBIDDEN);

	let res = call(
		&db,
		&ceremony,
		with_body("GET", "/fed/wake", &Value::Null, Some(&keeper)),
	)
	.await;
	assert_eq!(res.status(), StatusCode::OK);
	// Read the bytes first: the proof is about the whole answer, not a field
	// a deserializer happened not to name.
	let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
		.await
		.unwrap();
	let text = String::from_utf8(bytes.to_vec()).unwrap();
	assert!(
		!text.contains(secret) && !text.contains("up.example"),
		"no endpoint is in the answer: {text}"
	);

	let rows: Vec<Value> = serde_json::from_str(&text).unwrap();
	assert_eq!(rows.len(), 1, "one row per registered device: {rows:?}");
	let row = &rows[0];
	assert_eq!(row["user"], "grandma");
	assert_eq!(row["role"], "member");
	assert_eq!(row["kind"], "unifiedpush");
	assert_eq!(
		row["device"],
		client::secret::device_id(phone.public()).unwrap()
	);
	assert!(row["at"].as_u64().unwrap() > 0, "first-enrolled second");
	assert!(row["seen"].as_u64().unwrap() >= row["at"].as_u64().unwrap());
	assert!(
		row.get("endpoint").is_none(),
		"the row has no endpoint field: {row:?}"
	);

	crate::device::publish(Default::default());
	crate::push::publish(Default::default());
}

/// The family line is every member's: `GET /fed` answers a plain cookie,
/// refuses the street, and keeps the queue the admin's — a member's
/// `waiting` is 0 even while a box is actually waiting, because approving
/// isn't theirs to do and the count would be a nag they can't act on.
#[tokio::test]
async fn a_member_reads_the_doc() {
	let (db, ceremony, _unrevoked) = household("member_doc");
	let member = login_as(&db, &ceremony, "grandma", "grandma's pass").await;
	let admin = login_as(&db, &ceremony, "john12", "john12").await;

	let res = call(&db, &ceremony, with_body("GET", "/fed", &Value::Null, None)).await;
	assert_eq!(
		res.status(),
		StatusCode::FORBIDDEN,
		"the family line is the house's, not the street's"
	);

	// A box books a join, so the queue has something to withhold
	let minted = body_json(
		call(
			&db,
			&ceremony,
			with_body(
				"POST",
				"/fed/invites",
				&json!({"grant": {"household": "south"}}),
				Some(&admin),
			),
		)
		.await,
	)
	.await;
	let res = call(
		&db,
		&ceremony,
		with_body(
			"POST",
			"/fed/join",
			&json!({
				"secret": minted["secret"],
				"node_pk": hex::encode(key(2)),
				"at": ["https://south.example:4000"],
			}),
			None,
		),
	)
	.await;
	assert_eq!(res.status(), StatusCode::OK, "the join books");

	let res = call(
		&db,
		&ceremony,
		with_body("GET", "/fed", &Value::Null, Some(&member)),
	)
	.await;
	assert_eq!(res.status(), StatusCode::OK, "a member reads the doc");
	let doc = body_json(res).await;
	assert_eq!(doc["federated"], true);
	assert_eq!(doc["people"], 2, "the belonging half: who shares the house");
	assert_eq!(doc["nodes"].as_array().unwrap().len(), 1);
	assert_eq!(
		doc["waiting"], 0,
		"the queue stays the admin's — a count you can't act on is a nag"
	);

	let doc = body_json(
		call(
			&db,
			&ceremony,
			with_body("GET", "/fed", &Value::Null, Some(&admin)),
		)
		.await,
	)
	.await;
	assert_eq!(doc["waiting"], 1, "…and the admin sees the knock");
}

#[tokio::test]
async fn a_claim_names_one_box_and_a_second_box_is_refused() {
	let (db, ceremony, _unrevoked) = household("single_use");
	let admin = login_as(&db, &ceremony, "john12", "john12").await;

	let minted = call(
		&db,
		&ceremony,
		with_body(
			"POST",
			"/fed/invites",
			&json!({"grant": {"tier": "blind", "household": "south"}}),
			Some(&admin),
		),
	)
	.await;
	assert_eq!(minted.status(), StatusCode::OK);
	let minted = body_json(minted).await;
	// The pasteable half: what the box needs to trust anything we say next.
	assert_eq!(minted["root"].as_str().unwrap().len(), 64, "{minted}");
	assert_eq!(minted["grant"]["tier"], json!("blind"));

	let redeem = |pk: [u8; 32]| {
		with_body(
			"POST",
			"/fed/join",
			&json!({
				"secret": minted["secret"],
				"node_pk": hex::encode(pk),
				"at": ["https://south.example:4000"],
			}),
			// Public: the box redeeming has no account here yet.
			None,
		)
	};

	let first = call(&db, &ceremony, redeem(key(2))).await;
	assert_eq!(first.status(), StatusCode::OK);
	let join = body_json(first).await;
	assert_eq!(join["name"], json!(Doc::node_name(&key(2))));
	assert_eq!(join["grant"]["tier"], json!("blind"));

	// The same box re-posting is the same claim: one join, refreshed in
	// place. Nothing was burned, so nothing has to be raced for.
	let again = call(&db, &ceremony, redeem(key(2))).await;
	assert_eq!(again.status(), StatusCode::OK, "idempotent by box key");

	// A *different* box is refused by sentence — the secret already names
	// someone, and a register does not hand the name back.
	let second = call(&db, &ceremony, redeem(key(4))).await;
	assert_eq!(
		second.status(),
		StatusCode::CONFLICT,
		"the world's state says no, never a 403 that reads as a permissions bug"
	);
	let refused = String::from_utf8_lossy(
		&axum::body::to_bytes(second.into_body(), usize::MAX)
			.await
			.unwrap(),
	)
	.to_string();
	assert!(
		refused.contains("another box"),
		"the refusal names the reason: {refused}"
	);

	// And the link is claimed even though nobody has approved anything:
	// exactly one join is waiting, and the link is still on the roster —
	// named, and off the desk's outstanding list.
	let db = db.rlock();
	assert_eq!(db.joins.len(), 1);
	assert_eq!(db.invites.len(), 1);
	assert_eq!(
		db.invites
			.values()
			.next()
			.unwrap()
			.claim
			.as_ref()
			.map(|c| c.by.clone()),
		Some(hex::encode(key(2)))
	);
	assert!(
		ceremony
			.doc()
			.unwrap()
			.node(&Doc::node_name(&key(2)))
			.is_none(),
		"redeeming enrols nothing — a human still has to sign"
	);
}

/// `GET /fed/doc` is public and serves the signed envelope — the one a
/// joining box fetches to get its first doc, because the wire it would
/// normally arrive over requires a doc on both sides and the joiner has none.
#[tokio::test]
async fn the_signed_doc_is_public_and_verifies() {
	let (db, ceremony, _unrevoked) = household("doc_public");

	// No account, no cookie — the joining box has neither yet.
	let res = call(
		&db,
		&ceremony,
		with_body("GET", "/fed/doc", &Value::Null, None),
	)
	.await;
	assert_eq!(res.status(), StatusCode::OK, "the doc door is public");

	let v = body_json(res).await;
	// The three fields of a `SignedDoc` — the TOML body, the root fingerprint,
	// and the signature over both.
	assert!(
		v["doc"].is_string(),
		"the body is the signed TOML text: {v}"
	);
	assert_eq!(
		v["root"].as_str().unwrap().len(),
		64,
		"root is 32 bytes hex"
	);
	assert_eq!(v["sig"].as_str().unwrap().len(), 128, "sig is 64 bytes hex");

	// And it verifies against the root key this box minted at setup — the
	// same root fingerprint an invite carries and a joining box pins.
	let signed: SignedDoc = serde_json::from_value(v).unwrap();
	let doc = signed.verify(&signed.root).unwrap();
	assert_eq!(doc.epoch, 1, "the household fixture signs epoch 1");
	// The doc the door served is the doc the ceremony holds — byte for byte.
	assert_eq!(
		signed.doc,
		ceremony.signed().unwrap().unwrap().doc,
		"the HTTP door serves the same envelope that's on disk"
	);
}

/// A box with no doc answers 404, not 500 or 409 — the state a joining box
/// is polling through before the admin's click has landed.
#[tokio::test]
async fn a_box_with_no_doc_answers_not_found() {
	let dir = tmp("doc_empty");
	let (secret, public) = (dir.join("root.k"), dir.join("root.pub"));
	let _root = RootKey::load_or_mint(&secret, &public).unwrap();
	// A ceremony with a root key but no doc signed — a federation of zero.
	let ceremony = Arc::new(Ceremony::at(&dir, &public, &secret, key(1)));
	let db = Arc::new(RwLock::new(DBAuth::default()));

	let res = call(
		&db,
		&ceremony,
		with_body("GET", "/fed/doc", &Value::Null, None),
	)
	.await;
	assert_eq!(res.status(), StatusCode::NOT_FOUND, "no doc yet is 404");
}

#[tokio::test]
async fn approving_through_the_door_enrols_at_the_offered_tier() {
	let (db, ceremony, _unrevoked) = household("approve");
	let admin = login_as(&db, &ceremony, "john12", "john12").await;
	let before = ceremony.doc().unwrap().epoch;

	let id = db
		.wlock()
		.new_node_invite("john12", auth::db::node::NodeInviteSet {
			grant: NodeGrant {
				tier: Tier::Blind,
				household: "south".into(),
				..Default::default()
			},
			max_age: 0,
		})
		.unwrap();
	db.wlock()
		.redeem_node_invite(auth::db::node::JoinRequest {
			secret: id.secret,
			node_pk: hex::encode(key(3)),
			household: "east".into(),
			..Default::default()
		})
		.unwrap();

	let res = call(
		&db,
		&ceremony,
		with_body(
			"POST",
			&format!("/fed/joins/{}/approve", id.id),
			&Value::Null,
			Some(&admin),
		),
	)
	.await;
	assert_eq!(res.status(), StatusCode::OK);
	let approved = body_json(res).await;
	assert_eq!(approved["epoch"], json!(before + 1));
	assert_eq!(approved["tier"], json!("blind"));
	// The seam, on the screen: the family key is not among what a blind
	// holder is promised, and nothing here claims to have delivered a key.
	let keys: Vec<String> = approved["keys"]
		.as_array()
		.unwrap()
		.iter()
		.map(|k| k["key"].as_str().unwrap().to_owned())
		.collect();
	assert_eq!(keys, vec!["root.pub"]);

	let doc = ceremony.doc().unwrap();
	let entry = doc.node(&Doc::node_name(&key(3))).unwrap();
	assert_eq!(entry.tier(), Tier::Blind);
	assert!(
		!entry.root && entry.blind,
		"a blind invite can never be written as root"
	);
	assert_eq!(
		entry.household, "east",
		"the box's own posted word is what the click signed, not the invite's \
		 suggestion"
	);
	assert_eq!(entry.at, Vec::<String>::new(), "it posted no door");
	assert_eq!(entry.share, 1, "the grant's weight is the entry's share");
	assert!(
		doc.check().is_ok(),
		"the ceremony cannot sign a record it would then refuse"
	);
	assert!(db.rlock().joins.is_empty(), "the queue is worked");
}

/// **The record's invite is three fields** — `{root, secret, at?}` — and a
/// box that pasted one has nothing else to present. The door finds the link
/// by the secret alone, and the join it books carries the link's real id for
/// the approver's screen.
#[tokio::test]
async fn a_join_redeems_by_its_secret() {
	let (db, ceremony, _unrevoked) = household("bare_secret");
	let minted = db
		.wlock()
		.new_node_invite("john12", auth::db::node::NodeInviteSet {
			grant: NodeGrant {
				tier: Tier::Member,
				household: "south".into(),
				..Default::default()
			},
			max_age: 0,
		})
		.unwrap();

	let res = call(
		&db,
		&ceremony,
		with_body(
			"POST",
			"/fed/join",
			&json!({
				"secret": minted.secret,
				"node_pk": hex::encode(key(5)),
				"at": ["https://east.example:4000"],
				"household": "east",
			}),
			None,
		),
	)
	.await;
	assert_eq!(
		res.status(),
		StatusCode::OK,
		"the three-field invite has to redeem: {res:?}"
	);
	assert_eq!(
		db.rlock().get_joins("john12").unwrap()[0].id,
		minted.id,
		"booked under the link's real id"
	);
}

/// The caps map, all the way to the record: `Tier::Root` writes `root`,
/// `Tier::Blind` writes `blind` and can never be root, and the grant's
/// `mobile` rides as itself. A blind box is also never a named writer —
/// `check` would refuse the record, so the ceremony must not build one.
#[tokio::test]
async fn caps_map_onto_the_record_booleans() {
	let (db, ceremony, _unrevoked) = household("caps_map");
	let _admin = login_as(&db, &ceremony, "john12", "john12").await;

	let join = |tier: Tier, mobile: bool, seed: u8| {
		let minted = db
			.wlock()
			.new_node_invite("john12", auth::db::node::NodeInviteSet {
				grant: NodeGrant {
					tier,
					household: "south".into(),
					mobile,
					..Default::default()
				},
				max_age: 0,
			})
			.unwrap();
		db.wlock()
			.redeem_node_invite(auth::db::node::JoinRequest {
				secret: minted.secret,
				node_pk: hex::encode(key(seed)),
				household: "east".into(),
				..Default::default()
			})
			.unwrap()
	};

	let root = join(Tier::Root, true, 21);
	ceremony.approve(&root).unwrap();
	let doc = ceremony.doc().unwrap();
	let entry = doc.node(&root.name).unwrap();
	assert!(entry.root && !entry.blind, "root is root, and never blind");
	assert!(entry.mobile, "a mobile box says so");

	let blind = join(Tier::Blind, false, 23);
	ceremony.approve(&blind).unwrap();
	let doc = ceremony.doc().unwrap();
	let entry = doc.node(&blind.name).unwrap();
	assert!(entry.blind && !entry.root, "a blind box can never be root");
	assert!(
		!matches!(&doc.dataset_defaults.write, Write::Boxes(names) if names.contains(&blind.name)),
		"and the ceremony never wrote it as a writer"
	);
	assert!(doc.check().is_ok());
}

#[tokio::test]
async fn the_flip_door_refuses_what_it_cannot_fence() {
	let (db, ceremony, _unrevoked) = household("flip");
	let admin = login_as(&db, &ceremony, "john12", "john12").await;
	let me = ceremony.me().unwrap();

	// A peer this box has no wire to.
	let peer = {
		let minted = db
			.wlock()
			.new_node_invite("john12", auth::db::node::NodeInviteSet {
				grant: NodeGrant {
					tier: Tier::Member,
					household: "south".into(),
					..Default::default()
				},
				max_age: 0,
			})
			.unwrap();
		let join = db
			.wlock()
			.redeem_node_invite(auth::db::node::JoinRequest {
				secret: minted.secret,
				node_pk: hex::encode(key(4)),
				at: vec!["https://south.example:4000".into()],
				..Default::default()
			})
			.unwrap();
		ceremony.approve(&join).unwrap();
		join.name
	};
	// One bare name, one dataset; the pen is the record's `write`, so the
	// fixture seeds it — peer owns `chunk` until the flip tries to move it,
	// which is the state the fence below is about.
	ceremony.seed_owner("chunk", &peer).unwrap();
	let dataset = "chunk";
	let epoch = ceremony.doc().unwrap().epoch;

	let flip = |dead: bool, dry_run: bool| {
		with_body(
			"POST",
			"/fed/flip",
			&json!({"dataset": dataset, "to": me, "dead": dead, "dry_run": dry_run}),
			Some(&admin),
		)
	};

	let res = call(&db, &ceremony, flip(false, false)).await;
	assert_eq!(res.status(), StatusCode::CONFLICT);
	let refused = body_json(res).await;
	assert!(
		refused["why"].as_str().unwrap().contains("no wire"),
		"{refused}"
	);
	assert_eq!(
		ceremony.doc().unwrap().epoch,
		epoch,
		"a refused flip signs nothing"
	);

	// The page's preview answers, and says why the button is dead.
	let res = call(&db, &ceremony, flip(false, true)).await;
	assert_eq!(res.status(), StatusCode::OK);
	let plan = body_json(res).await;
	assert_eq!(plan["deliverable"]["ok"], json!(false));
	assert_eq!(plan["signed"], json!(false));

	// A human attests death; now it happens, at epoch+1 and no further.
	let res = call(&db, &ceremony, flip(true, false)).await;
	assert_eq!(res.status(), StatusCode::OK);
	let plan = body_json(res).await;
	assert_eq!(plan["epoch"], json!(epoch + 1));
	assert_eq!(plan["dead"], json!(true));
	assert_eq!(ceremony.doc().unwrap().owner_of(dataset), Some(me.as_str()));
}

// ── the address card ───────────────────────────────────────────────────

/// **The address card is the keeper's, and the click is the signature.**
///
/// Every invariant on one road: a member is refused before the handler, an
/// address that isn't dialable is refused by name, the landed record carries
/// the new `at` at epoch+1, signing the same line twice signs nothing, and
/// the last dialable box cannot be signed away.
#[tokio::test]
async fn the_address_card_signs_epoch_plus_one_and_refuses_by_name() {
	let (db, ceremony, _unrevoked) = household("address");
	let keeper = login_as(&db, &ceremony, "john12", "john12").await;
	let member = login_as(&db, &ceremony, "grandma", "grandma's pass").await;
	let me = ceremony.me().unwrap();
	let epoch = ceremony.doc().unwrap().epoch;

	// The keeper's, and the keeper's only: a member is refused at the gate,
	// not handed a signature.
	let res = call(
		&db,
		&ceremony,
		with_body(
			"POST",
			"/fed/address",
			&json!({"at": "https://south.example:4000"}),
			Some(&member),
		),
	)
	.await;
	assert_eq!(res.status(), StatusCode::FORBIDDEN);
	assert_eq!(
		ceremony.doc().unwrap().epoch,
		epoch,
		"a member signs nothing"
	);

	// The preview: the record's own reader, the scheme added, and no
	// signature.
	let res = call(
		&db,
		&ceremony,
		with_body(
			"POST",
			"/fed/address",
			&json!({"at": "192.168.1.5:4000", "dry_run": true}),
			Some(&keeper),
		),
	)
	.await;
	assert_eq!(res.status(), StatusCode::OK);
	let plan = body_json(res).await;
	assert_eq!(plan["changed"], json!(true));
	assert_eq!(plan["signed"], json!(false));
	assert_eq!(plan["after"], json!(["http://192.168.1.5:4000"]));
	assert_eq!(
		ceremony.doc().unwrap().epoch,
		epoch,
		"a dry run signs nothing"
	);

	// An address that isn't dialable is refused by name.
	let res = call(
		&db,
		&ceremony,
		with_body(
			"POST",
			"/fed/address",
			&json!({"at": "ftp://north.example"}),
			Some(&keeper),
		),
	)
	.await;
	assert_eq!(res.status(), StatusCode::CONFLICT);
	assert!(
		body_json(res).await["why"]
			.as_str()
			.unwrap()
			.contains("ftp://north.example"),
		"the address that was typed is in the sentence"
	);

	// The act: the record carries the new address, at epoch+1.
	let res = call(
		&db,
		&ceremony,
		with_body(
			"POST",
			"/fed/address",
			&json!({"at": "192.168.1.5:4000"}),
			Some(&keeper),
		),
	)
	.await;
	assert_eq!(res.status(), StatusCode::OK);
	let plan = body_json(res).await;
	assert_eq!(plan["signed"], json!(true));
	assert_eq!(plan["epoch"], json!(epoch + 1));
	assert_eq!(ceremony.doc().unwrap().node(&me).unwrap().at, vec![
		"http://192.168.1.5:4000".to_string()
	]);

	// The same line again: nothing signed, no churn.
	let res = call(
		&db,
		&ceremony,
		with_body(
			"POST",
			"/fed/address",
			&json!({"at": "192.168.1.5:4000"}),
			Some(&keeper),
		),
	)
	.await;
	let plan = body_json(res).await;
	assert_eq!(plan["changed"], json!(false));
	assert_eq!(plan["signed"], json!(false));
	assert_eq!(plan["epoch"], json!(epoch + 1));
	assert_eq!(ceremony.doc().unwrap().epoch, epoch + 1);

	// The last door cannot be signed away: this box is the record's only
	// dialable one. The preview refuses too — a dry run is the same reader,
	// so it must not answer "changed: true" for a record `check` refuses.
	for dry in [true, false] {
		let res = call(
			&db,
			&ceremony,
			with_body(
				"POST",
				"/fed/address",
				&json!({"at": "", "dry_run": dry}),
				Some(&keeper),
			),
		)
		.await;
		assert_eq!(res.status(), StatusCode::CONFLICT, "dry_run={dry}");
		assert!(
			body_json(res).await["why"]
				.as_str()
				.unwrap()
				.contains("one box anyone can dial"),
			"the record's own sentence about a federation of one (dry_run={dry})"
		);
	}
	assert_eq!(ceremony.doc().unwrap().epoch, epoch + 1);
}

/// A super on a box that holds no pen: the door is theirs — no gate refusal —
/// and the ceremony refuses **by name**, without signing. Being a super is not
/// the same as holding the root.
#[tokio::test]
async fn a_super_on_a_box_without_the_pen_is_refused_by_name() {
	let _unrevoked = auth::test_env::unrevoked_guard();
	let dir = tmp("address_no_pen");
	let (secret, public) = (dir.join("root.k"), dir.join("root.pub"));
	let root = RootKey::load_or_mint(&secret, &public).unwrap();
	let node_pk = key(1);
	let fed = Fed::open(&dir, root.public()).unwrap();
	fed
		.sign(
			&root,
			&Doc::bootstrap_at(&Doc::node_name(&node_pk), node_pk, "north", vec![
				"http://north.example:4000".into(),
			]),
		)
		.unwrap();
	// The recovery-kit shape: this box verifies docs, and holds no pen.
	fs::remove_file(&secret).unwrap();
	let ceremony = Arc::new(Ceremony::at(&dir, &public, &secret, node_pk));

	let mut db = DBAuth::default();
	db.new_user("john12", "john12", Role::Super).unwrap();
	let db = Arc::new(RwLock::new(db));
	let keeper = login_as(&db, &ceremony, "john12", "john12").await;

	let res = call(
		&db,
		&ceremony,
		with_body(
			"POST",
			"/fed/address",
			&json!({"at": "https://north.example:4000", "dry_run": true}),
			Some(&keeper),
		),
	)
	.await;
	assert_eq!(
		res.status(),
		StatusCode::CONFLICT,
		"the ceremony refuses, not the gate"
	);
	let refused = body_json(res).await;
	assert!(
		refused["why"]
			.as_str()
			.unwrap()
			.contains("no family root key"),
		"{refused}"
	);
	assert!(
		refused["hint"]
			.as_str()
			.unwrap()
			.contains(&Doc::node_name(&key(1))),
		"it names the box that holds the pen: {refused}"
	);
	// The act refuses too — no window in which a missing pen signs.
	let res = call(
		&db,
		&ceremony,
		with_body(
			"POST",
			"/fed/address",
			&json!({"at": "https://north.example:4000"}),
			Some(&keeper),
		),
	)
	.await;
	assert_eq!(res.status(), StatusCode::CONFLICT);
	assert_eq!(ceremony.doc().unwrap().epoch, 1, "and signs nothing");
}

// ── the invite blob, which crosses a language boundary ────────────────
//
// `NodeInviteLink.svelte` reads this mint response and writes five of its
// fields into the blob a human pastes; `talebox`'s `first_boot::Invite` reads
// that blob back. Two files, two languages, one shape, and until now no
// assertion in either — the producer test above checked `root.len()` and
// `grant.tier` and stopped there.

/// Every field the admin screen reads off a mint, named here so removing one
/// breaks this test instead of breaking a QR code. The id is not one of them
/// since W5: the paste line carries no id, and the screen only shows the
/// link, the tier, the household and the expiry.
const READ_BY_THE_SCREEN: [&str; 5] = ["secret", "root", "grant", "expires", "addrs"];

/// The three the joining box requires, which is a *subset* on purpose: the
/// blob carries what a box cannot learn later and nothing else.
const READ_BY_THE_JOINER: [&str; 3] = ["at", "root", "secret"];

async fn mint(
	db: &LockedAtomic<DBAuth>,
	ceremony: &Arc<Ceremony>,
	admin: &str,
	tier: &str,
	household: &str,
) -> Value {
	let res = call(
		db,
		ceremony,
		with_body(
			"POST",
			"/fed/invites",
			&json!({"grant": {"tier": tier, "household": household}}),
			Some(admin),
		),
	)
	.await;
	assert_eq!(res.status(), StatusCode::OK);
	body_json(res).await
}

/// The mint carries everything the screen reads. A `#[serde(flatten)]` of two
/// structs is easy to reshape without noticing, and the screen reaches through
/// the flattening (`invite.grant.tier`) rather than at it.
#[tokio::test]
async fn a_mint_carries_every_field_the_admin_screen_reads() {
	let (db, ceremony, _unrevoked) = household("mint_shape");
	let admin = login_as(&db, &ceremony, "john12", "john12").await;
	let minted = mint(&db, &ceremony, &admin, "member", "south").await;

	for field in READ_BY_THE_SCREEN {
		assert!(
			minted.get(field).is_some(),
			"web/apps/auth/NodeInviteLink.svelte reads `invite.{field}` and the mint \
			 doesn't carry it: {minted}"
		);
	}
	// The two the screen reaches *through* the flattening — shown, never
	// pasted: the joining box learns its grant from the signed record (W5).
	assert!(
		minted["grant"]["tier"].is_string(),
		"the screen prints `invite.grant.tier` in its own sentence: {minted}"
	);
	assert!(
		minted["grant"]["household"].is_string(),
		"the screen prints the household in its own sentence: {minted}"
	);
	// Lowercase, because the Rust reader compares against `"blind"|"member"`.
	let tier = minted["grant"]["tier"].as_str().unwrap();
	assert_eq!(tier, tier.to_lowercase(), "Tier serializes lowercase");
	// 64 lowercase hex: the joiner's `decode_root` is exact-length, so 63 or 65
	// is a refusal about the wrong thing.
	let root = minted["root"].as_str().unwrap();
	assert_eq!(root.len(), 64, "{minted}");
	assert!(
		root
			.chars()
			.all(|c| c.is_ascii_hexdigit() && !c.is_uppercase()),
		"a root fingerprint is lowercase hex: {root}"
	);
}

/// A founding box that knows its door — first boot writes it into its own
/// entry at epoch 1 (FED-11) — mints an invite carrying it, so the joiner
/// dials the address the doc lists and the screen's `share_origin()` is
/// never consulted.
#[tokio::test]
async fn a_founding_box_that_knows_its_door_puts_it_in_the_invite() {
	let (db, ceremony, _unrevoked) =
		household_at("mint_addr", &["http://north.example:4000"]);
	let admin = login_as(&db, &ceremony, "john12", "john12").await;
	let minted = mint(&db, &ceremony, &admin, "member", "south").await;
	assert_eq!(
		minted["addrs"],
		json!(["http://north.example:4000"]),
		"the invite carries the address the doc lists: {minted}"
	);
}

/// **A founding box with no door is refused at signing time.** `check` now
/// requires one dialable box, so the invite the old fixture minted from an
/// address-less epoch-1 record cannot exist: the signature is refused first,
/// and the screen's `share_origin` fallback is never handed a family that
/// cannot be reached.
#[tokio::test]
async fn a_founding_box_with_no_address_is_refused_before_an_invite() {
	let dir = tmp("mint_addrs");
	let (secret, public) = (dir.join("root.k"), dir.join("root.pub"));
	let root = RootKey::load_or_mint(&secret, &public).unwrap();
	let fed = Fed::open(&dir, root.public()).unwrap();
	let node_pk = key(1);
	let name = Doc::node_name(&node_pk);
	assert!(
		fed
			.sign(&root, &Doc::bootstrap(&name, node_pk, "north"))
			.is_err(),
		"nobody can dial the founding record, so there is no invite to mint"
	);
}

/// The blob the screen builds, built here the same way, and required to be
/// exactly what `first_boot::Invite` deserializes — no more fields (a secret
/// in a QR code is one thing, a whole mint response is another) and no fewer.
#[tokio::test]
async fn the_blob_the_screen_writes_is_the_blob_the_joining_box_reads() {
	let (db, ceremony, _unrevoked) = household("blob_shape");
	let admin = login_as(&db, &ceremony, "john12", "john12").await;
	let minted = mint(&db, &ceremony, &admin, "blind", "south").await;

	// web/apps/auth/NodeInviteLink.svelte, the paste line: `{root, secret, at}`
	// with `at = invite.addrs?.[0] || share_origin()`.
	let blob = json!({
		"at": "http://north.example:4000",
		"root": minted["root"],
		"secret": minted["secret"],
	});

	let keys: BTreeSet<&str> = blob
		.as_object()
		.unwrap()
		.keys()
		.map(String::as_str)
		.collect();
	assert_eq!(
		keys,
		READ_BY_THE_JOINER.into_iter().collect::<BTreeSet<_>>(),
		"the blob is three fields (W5): what a box cannot learn later, and nothing else"
	);
	for (name, value) in blob.as_object().unwrap() {
		assert!(
			value.is_string(),
			"'{name}' has to be a string in the blob — the QR code is text and the \
			 Rust reader takes String: {value}"
		);
	}
	// The reader's `at` is optional, but the screen always has one to write:
	// the box's own address, or the door the admin is standing at.
	assert!(
		blob["at"].as_str().is_some_and(|at| !at.is_empty()),
		"the screen's at is an address or a fallback, never nothing: {blob}"
	);
}

/// The fixture `web/apps/auth/invite_blob.test.js` reads, so the JS half of
/// this contract is checked against real mint responses instead of a
/// hand-written object that drifts.
///
/// Two cases on purpose: one with an address and one without, because the
/// screen's fallback only has a branch to test if both exist. The same shape
/// `common`'s `generate_js_fixtures` writes for the diff fixtures.
#[tokio::test]
async fn generate_js_fixtures() {
	let mut cases = vec![];

	// **One household at a time, and the guard dropped between them.**
	//
	// [`household`] hands back the `unrevoked` *read* guard, and this is the
	// one test that wants two households — so it is the one place a single
	// thread could hold two. It must not: `std`'s `RwLock` is write-preferring,
	// so a `revoked_guard` that queues between the two acquisitions blocks the
	// second read *behind itself*, and the writer is waiting on the first read
	// this very thread is still holding. That is a deadlock, and it hangs the
	// whole binary — every later reader queues behind the stuck writer.
	//
	// Shadowing the binding does not drop it; a scope does.
	{
		// A founding box whose own door nobody can dial (`household_without_a_`
		// `door_of_its_own`): `addrs` empty, the screen's fallback branch.
		let (db, ceremony, _unrevoked) = household_without_a_door_of_its_own("js_fixtures");
		let admin = login_as(&db, &ceremony, "john12", "john12").await;
		cases.push(mint(&db, &ceremony, &admin, "blind", "south").await);
	}
	// …and one that does — a wildcard bind with `TALEBOX_ADDR` set, or a bound
	// door — which is what a first invite carries since FED-11.
	let (db, ceremony, _unrevoked) =
		household_at("js_fixtures_addr", &["http://north.example:4000"]);
	let admin = login_as(&db, &ceremony, "john12", "john12").await;
	cases.push(mint(&db, &ceremony, &admin, "member", "north").await);

	let path = PathBuf::from(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/../../web/tests/fixtures"
	));
	fs::create_dir_all(&path).unwrap();
	fs::write(
		path.join("invite.json"),
		serde_json::to_string_pretty(&cases).unwrap(),
	)
	.unwrap();
}
