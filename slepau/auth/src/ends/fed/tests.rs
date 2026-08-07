//! The ceremony doors, through the router that serves them.
//!
//! [`super::admin_routes`] is mounted here behind the same `only_admins`
//! layer `serve` puts it behind, so a route added to the ceremony set is a
//! route this gating test covers without anybody remembering to add it.

use std::{
	fs,
	path::PathBuf,
	sync::{Arc, RwLock},
};

use auth::db::{invite::NodeGrant, site::SiteSet};
use axum::{body::Body, http::Request, Router};
use common::federation::{Doc, Fed, Tier};
use hyper::StatusCode;
use pool::release::RootKey;
use serde_json::{json, Value};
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
fn household(test: &str) -> (LockedAtomic<DBAuth>, Arc<Ceremony>) {
	auth::test_env::init();
	let dir = tmp(test);
	let (secret, public) = (dir.join("root.k"), dir.join("root.pub"));
	let root = RootKey::load_or_mint(&secret, &public).unwrap();
	let node_pk = key(1);
	let fed = Fed::open(&dir, root.public()).unwrap();
	fed
		.sign(
			&root,
			&Doc::bootstrap(&Doc::node_name(&node_pk), node_pk, "north"),
		)
		.unwrap();

	let mut db = DBAuth::default();
	db.new_admin("john12", "john12").unwrap();
	let site_id = db.new_site("john12").unwrap();
	db.mod_site("john12", site_id, SiteSet {
		name: "Default Site".into(),
		hosts: vec!["any".into()],
		max_age: 60 * 60 * 24,
		claims: Default::default(),
	})
	.unwrap();
	db.new_user("grandma", "grandma's pass", site_id).unwrap();

	(
		Arc::new(RwLock::new(db)),
		Arc::new(Ceremony::at(&dir, &public, &secret, node_pk)),
	)
}

fn app(db: LockedAtomic<DBAuth>, ceremony: Arc<Ceremony>) -> Router {
	Router::new()
		.merge(
			super::admin_routes()
				.layer(axum::middleware::from_fn(auth::validate::flow::only_admins)),
		)
		.merge(super::public_routes())
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		.layer(Extension(db))
		.layer(Extension(ceremony))
}

fn build(method: &str, uri: &str) -> axum::http::request::Builder {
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

async fn body_json(res: axum::response::Response) -> Value {
	let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
		.await
		.unwrap();
	serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

/// Signs in through auth's own `/login`, so the cookie under test is the
/// one a browser would actually be holding.
async fn login_as(
	db: &LockedAtomic<DBAuth>,
	ceremony: &Arc<Ceremony>,
	user: &str,
	pass: &str,
	admin: bool,
) -> String {
	let uri = if admin { "/login?admin=true" } else { "/login" };
	let router = Router::new()
		.route("/login", axum::routing::post(crate::ends::login))
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		.layer(Extension(db.clone()))
		.layer(Extension(ceremony.clone()));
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

/// Every ceremony door, as (method, uri, body).
fn ceremonies() -> Vec<(&'static str, &'static str, Value)> {
	vec![
		("GET", "/fed", Value::Null),
		("GET", "/fed/invites", Value::Null),
		(
			"POST",
			"/fed/invites",
			json!({"grant": {"household": "south"}}),
		),
		("DELETE", "/fed/invites/babab-babab", Value::Null),
		("GET", "/fed/joins", Value::Null),
		("DELETE", "/fed/joins/babab-babab", Value::Null),
		("POST", "/fed/joins/babab-babab/approve", Value::Null),
		(
			"POST",
			"/fed/flip",
			json!({"dataset": "lusab/chunk", "to": "lusab", "dry_run": true}),
		),
		("PUT", "/fed/nodes/lusab/pins", json!([])),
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

#[tokio::test]
async fn only_an_admin_reaches_a_ceremony() {
	let (db, ceremony) = household("gate");
	let capless = login_as(&db, &ceremony, "grandma", "grandma's pass", false).await;
	let admin = login_as(&db, &ceremony, "john12", "john12", true).await;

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

		// The admin gets *past the gate*. Some of these then refuse on
		// their own merits (409, a doc that doesn't name 'lusab'), which is
		// the ceremony answering rather than the door being shut.
		let res = call(&db, &ceremony, with_body(method, uri, &body, Some(&admin))).await;
		assert_ne!(
			res.status(),
			StatusCode::FORBIDDEN,
			"an admin is not turned away at {method} {uri}"
		);
	}
}

#[tokio::test]
async fn an_enrollment_secret_is_single_use() {
	let (db, ceremony) = household("single_use");
	let admin = login_as(&db, &ceremony, "john12", "john12", true).await;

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

	let redeem = || {
		with_body(
			"POST",
			"/fed/join",
			&json!({
				"id": minted["id"],
				"secret": minted["secret"],
				"node_pk": hex::encode(key(2)),
				"addrs": ["https://south.example:4000"],
			}),
			// Public: the box redeeming has no account here yet.
			None,
		)
	};

	let first = call(&db, &ceremony, redeem()).await;
	assert_eq!(first.status(), StatusCode::OK);
	let join = body_json(first).await;
	assert_eq!(join["name"], json!(Doc::node_name(&key(2))));
	assert_eq!(join["grant"]["tier"], json!("blind"));

	let second = call(&db, &ceremony, redeem()).await;
	assert_eq!(
		second.status(),
		StatusCode::NOT_FOUND,
		"the link is burned by presenting it, not by approving it \u{2014} and gone \
		 is 404, never 403, so nobody goes looking at their permissions"
	);

	// And it is burned even though nobody has approved anything: exactly
	// one join is waiting, and no invite is.
	let db = db.read().unwrap();
	assert_eq!(db.joins.len(), 1);
	assert!(db.invites.is_empty());
	assert!(
		ceremony
			.doc()
			.unwrap()
			.node(&Doc::node_name(&key(2)))
			.is_none(),
		"redeeming enrols nothing \u{2014} a human still has to sign"
	);
}

#[tokio::test]
async fn approving_through_the_door_enrols_at_the_offered_tier() {
	let (db, ceremony) = household("approve");
	let admin = login_as(&db, &ceremony, "john12", "john12", true).await;
	let before = ceremony.doc().unwrap().doc_epoch;

	let id = db
		.write()
		.unwrap()
		.new_node_invite("john12", auth::db::node::NodeInviteSet {
			grant: NodeGrant {
				tier: Tier::Blind,
				household: "south".into(),
				..Default::default()
			},
			max_age: 0,
		})
		.unwrap();
	db.write()
		.unwrap()
		.redeem_node_invite(auth::db::node::JoinRequest {
			id: id.id,
			secret: id.secret,
			node_pk: hex::encode(key(3)),
			addrs: vec![],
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
	assert!(db.read().unwrap().joins.is_empty(), "the queue is worked");
}

#[tokio::test]
async fn the_flip_door_refuses_what_it_cannot_fence() {
	let (db, ceremony) = household("flip");
	let admin = login_as(&db, &ceremony, "john12", "john12", true).await;
	let me = ceremony.me().unwrap();

	// A peer this box has no wire to.
	let peer = {
		let minted = db
			.write()
			.unwrap()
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
			.write()
			.unwrap()
			.redeem_node_invite(auth::db::node::JoinRequest {
				id: minted.id,
				secret: minted.secret,
				node_pk: hex::encode(key(4)),
				addrs: vec!["https://south.example:4000".into()],
			})
			.unwrap();
		ceremony.approve(&join).unwrap();
		join.name
	};
	let dataset = format!("{peer}/chunk");
	let epoch = ceremony.doc().unwrap().doc_epoch;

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
		ceremony.doc().unwrap().doc_epoch,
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
	assert_eq!(
		ceremony.doc().unwrap().owner_of(&dataset),
		Some(me.as_str())
	);
}
