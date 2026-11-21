//! The desk's one door, through the router that serves it.
//!
//! Same household as the ceremonies' tests (`crate::ends::fed::tests`), on
//! purpose: the desk is a second reading of facts those doors write, and two
//! fixtures would be two sets of facts for one screen to disagree with.

// The household's guard is a process-global lock and it is held across the
// awaits below on purpose: it is what serializes these async tests against
// each other. Dropping it before the await — what the lint asks — is what
// would let two of them race over one fixture's worth of facts.
#![allow(
	clippy::await_holding_lock,
	reason = "the fixture's process-global guard is the test isolation; holding it across the await is the point"
)]

use auth::{
	db::{
		invite::{InviteKind, InviteSet, NodeGrant},
		node::{JoinRequest, NodeInviteSet},
	},
	serve::AppState,
	user::Role,
};
use axum::body::Body;
use common::{federation::Tier, utils::LockRecover};
use hyper::StatusCode;
use serde_json::Value;
use tower::ServiceExt;

use super::*;
use crate::ends::fed::tests::{body_json, build, household, login_as};

fn app(db: LockedAtomic<DBAuth>, ceremony: Arc<Ceremony>) -> Router {
	Router::new()
		.merge(
			super::admin_routes()
				.layer(axum::middleware::from_fn(auth::validate::flow::only_admins)),
		)
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		.with_state(AppState {
			db,
			ceremony,
			record: Arc::new(auth::session::Record::open()),
			pair: Arc::new(auth::pair::Pairing::open()),
		})
}

async fn knock(
	db: &LockedAtomic<DBAuth>,
	ceremony: &Arc<Ceremony>,
	cookie: Option<&str>,
) -> (StatusCode, Value) {
	let mut req = build("GET", "/desk");
	if let Some(cookie) = cookie {
		req = req.header("Cookie", cookie);
	}
	let res = app(db.clone(), ceremony.clone())
		.oneshot(req.body(Body::empty()).unwrap())
		.await
		.unwrap();
	let status = res.status();
	(status, body_json(res).await)
}

/// Mints a member link, and hands back its id.
fn member_link(db: &LockedAtomic<DBAuth>, admin: &str, user: &str, age: u64) -> String {
	db.wlock()
		.new_invite(admin, InviteSet {
			user: user.into(),
			kind: InviteKind::Enroll,
			max_age: age,
			..Default::default()
		})
		.unwrap()
		.id
		.to_string()
}

/// Mints a node link, and hands back (id, secret) so a box can spend it.
fn node_link(db: &LockedAtomic<DBAuth>, admin: &str, age: u64) -> (String, String) {
	let minted = db
		.wlock()
		.new_node_invite(admin, NodeInviteSet {
			grant: NodeGrant {
				tier: Tier::Blind,
				household: "south".into(),
				weight: 1,
				mobile: false,
			},
			max_age: age,
		})
		.unwrap();
	(minted.id.to_string(), minted.secret)
}

#[tokio::test]
async fn only_an_admin_reaches_the_desk() {
	let (db, ceremony, _unrevoked) = household("desk_gate");
	let capless = login_as(&db, &ceremony, "grandma", "grandma's pass").await;
	let admin = login_as(&db, &ceremony, "john12", "john12").await;

	assert_eq!(knock(&db, &ceremony, None).await.0, StatusCode::FORBIDDEN);
	assert_eq!(
		knock(&db, &ceremony, Some(&capless)).await.0,
		StatusCode::FORBIDDEN,
		"a member without the role"
	);
	assert_eq!(knock(&db, &ceremony, Some(&admin)).await.0, StatusCode::OK);
}

/// **One request, three bands.** The queue, the links, and the house line —
/// which is the whole reason this door exists instead of a screen asking
/// three of them.
#[tokio::test]
async fn the_desk_answers_the_queue_the_links_and_the_house() {
	let (db, ceremony, _unrevoked) = household("desk_bands");
	let admin = login_as(&db, &ceremony, "john12", "john12").await;

	member_link(&db, "john12", "cousin", 60 * 60);
	// Two node links: one a box spends (and so becomes a join), one left
	// outstanding for the Expiring band.
	let (spent, secret) = node_link(&db, "john12", 60 * 60 * 2);
	node_link(&db, "john12", 60 * 60 * 3);
	db.wlock()
		.redeem_node_invite(JoinRequest {
			secret,
			node_pk: "07".repeat(32),
			at: vec!["10.0.0.9:4000".into()],
			..Default::default()
		})
		.unwrap();

	let (status, desk) = knock(&db, &ceremony, Some(&admin)).await;
	assert_eq!(status, StatusCode::OK);

	let joins = desk["joins"].as_array().unwrap();
	assert_eq!(joins.len(), 1, "one box is waiting on a human");
	assert_eq!(joins[0]["grant"]["household"], "south");
	assert_eq!(joins[0]["addrs"][0], "10.0.0.9:4000");

	// Both kinds, merged, and the spent one is gone: a link is claimed at
	// redemption, not at approval, and the desk's Expiring band lists only
	// what nobody has named.
	let invites = desk["invites"].as_array().unwrap();
	assert_eq!(invites.len(), 2);
	assert_eq!(invites[0]["kind"], "enroll", "soonest to lapse, first");
	assert_eq!(invites[0]["user"], "cousin");
	assert!(
		invites[0].get("grant").is_none(),
		"a member link offers no tier"
	);
	assert_eq!(invites[1]["kind"], "node");
	assert_eq!(invites[1]["grant"]["tier"], "blind");
	assert!(
		invites
			.iter()
			.all(|i| i["id"] != Value::String(spent.clone())),
		"a link burns at redemption, not at approval"
	);

	let counts = &desk["counts"];
	assert_eq!(
		counts["people"], 2,
		"an admin is a person, and so is grandma"
	);
	assert_eq!(counts["boxes"], 1);
	assert_eq!(counts["waiting"], 1);
	assert_eq!(counts["epoch"], 1);
	assert_eq!(counts["federated"], true);
	assert_eq!(
		counts["holds_root"], true,
		"the founding box can sign the approval this queue links to"
	);
	assert_eq!(counts["signers"][0], ceremony.me().unwrap());
}

/// **The household has one list of people-links**, and every admin sees all
/// of it — a promise burning down is the desk's business, whoever minted it.
///
/// The other half is the rule underneath the whole screen: **admins see
/// nothing they cannot act on** (docs/auth_super.md, Decision 3). A node
/// invite is revoked on a door an admin is refused at, so it is not in
/// their list; the joins band and its `waiting` count are the keeper's for
/// the same reason. Neither is hidden by the screen — the door does not
/// hand them over.
#[tokio::test]
async fn every_admin_sees_the_houses_links_and_none_of_the_boxes() {
	let (db, ceremony, _unrevoked) = household("desk_scope");
	db.wlock()
		.new_user("bob", "bob's pass", Role::Admin)
		.unwrap();

	member_link(&db, "john12", "cousin", 60 * 60);
	node_link(&db, "john12", 60 * 60 * 2);
	// A box knocking, so the queue is not empty for reasons of its own —
	// otherwise "an admin sees no joins" would pass on an empty house.
	let (_spent, secret) = node_link(&db, "john12", 60 * 60 * 3);
	db.wlock()
		.redeem_node_invite(JoinRequest {
			secret,
			node_pk: "09".repeat(32),
			at: vec!["10.0.0.11:4000".into()],
			..Default::default()
		})
		.unwrap();

	let bob = login_as(&db, &ceremony, "bob", "bob's pass").await;
	let (status, desk) = knock(&db, &ceremony, Some(&bob)).await;
	assert_eq!(
		status,
		StatusCode::OK,
		"the desk is the admin's landing: {desk}"
	);
	let bobs: Vec<&str> = desk["invites"]
		.as_array()
		.unwrap()
		.iter()
		.map(|i| i["kind"].as_str().unwrap())
		.collect();
	assert_eq!(bobs, ["enroll"], "the cousin's link, and not the box's");
	assert_eq!(desk["counts"]["people"], 3, "bob is a person too");
	assert_eq!(
		desk["joins"].as_array().unwrap().len(),
		0,
		"an admin cannot approve a box, so no box is waiting on them"
	);
	assert_eq!(desk["counts"]["waiting"], 0);
	assert_eq!(
		desk["counts"]["boxes"], 1,
		"the house line is a fact, not a door"
	);

	// The keeper sees the whole desk — same door, same request.
	let john = login_as(&db, &ceremony, "john12", "john12").await;
	let (_, desk) = knock(&db, &ceremony, Some(&john)).await;
	assert_eq!(desk["invites"].as_array().unwrap().len(), 2);
	assert_eq!(desk["joins"].as_array().unwrap().len(), 1);
	assert_eq!(desk["counts"]["waiting"], 1);
}
