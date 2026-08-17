//! The desk's one door, through the router that serves it.
//!
//! Same household as the ceremonies' tests (`crate::ends::fed::tests`), on
//! purpose: the desk is a second reading of facts those doors write, and two
//! fixtures would be two sets of facts for one screen to disagree with.

use auth::db::{
	invite::{InviteKind, InviteSet, NodeGrant},
	node::{JoinRequest, NodeInviteSet},
	site::SiteId,
};
use axum::body::Body;
use common::federation::Tier;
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
		.layer(Extension(db))
		.layer(Extension(ceremony))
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

fn a_site(db: &LockedAtomic<DBAuth>) -> SiteId {
	*db.read().unwrap().sites.keys().next().unwrap()
}

/// Mints a member link, and hands back its id.
fn member_link(db: &LockedAtomic<DBAuth>, admin: &str, user: &str, age: u64) -> String {
	let site = a_site(db);
	db.write()
		.unwrap()
		.new_invite(admin, site, InviteSet {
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
		.write()
		.unwrap()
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
	let (db, ceremony) = household("desk_gate");
	let capless = login_as(&db, &ceremony, "grandma", "grandma's pass", false).await;
	let admin = login_as(&db, &ceremony, "john12", "john12", true).await;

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
	let (db, ceremony) = household("desk_bands");
	let admin = login_as(&db, &ceremony, "john12", "john12", true).await;

	member_link(&db, "john12", "cousin", 60 * 60);
	// Two node links: one a box spends (and so becomes a join), one left
	// outstanding for the Expiring band.
	let (spent, secret) = node_link(&db, "john12", 60 * 60 * 2);
	node_link(&db, "john12", 60 * 60 * 3);
	db.write()
		.unwrap()
		.redeem_node_invite(JoinRequest {
			id: spent.parse().unwrap(),
			secret,
			node_pk: "07".repeat(32),
			addrs: vec!["10.0.0.9:4000".into()],
		})
		.unwrap();

	let (status, desk) = knock(&db, &ceremony, Some(&admin)).await;
	assert_eq!(status, StatusCode::OK);

	let joins = desk["joins"].as_array().unwrap();
	assert_eq!(joins.len(), 1, "one box is waiting on a human");
	assert_eq!(joins[0]["grant"]["household"], "south");
	assert_eq!(joins[0]["addrs"][0], "10.0.0.9:4000");

	// Both kinds, merged, and the spent one is gone: a link burns at
	// redemption, not at approval.
	let invites = desk["invites"].as_array().unwrap();
	assert_eq!(invites.len(), 2);
	assert_eq!(invites[0]["kind"], "enroll", "soonest to lapse, first");
	assert_eq!(invites[0]["user"], "cousin");
	assert_eq!(invites[0]["site_name"], "Default Site");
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
	assert_eq!(counts["sites"], 1);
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

/// **A link is a site's, and an admin sees their own sites' links.** A node
/// link is the federation's, and every admin already mints and revokes those.
#[tokio::test]
async fn an_admin_sees_the_links_of_the_sites_they_hold() {
	let (db, ceremony) = household("desk_scope");
	db.write().unwrap().new_admin("bob", "bob's pass").unwrap();

	member_link(&db, "john12", "cousin", 60 * 60);
	node_link(&db, "john12", 60 * 60 * 2);

	let bob = login_as(&db, &ceremony, "bob", "bob's pass", true).await;
	let (_, desk) = knock(&db, &ceremony, Some(&bob)).await;
	let invites = desk["invites"].as_array().unwrap();
	assert_eq!(invites.len(), 1, "bob holds no site, so no site's links");
	assert_eq!(invites[0]["kind"], "node");
	assert_eq!(desk["counts"]["sites"], 0);

	// The super who owns the site sees both — same door, same request.
	let john = login_as(&db, &ceremony, "john12", "john12", true).await;
	let (_, desk) = knock(&db, &ceremony, Some(&john)).await;
	assert_eq!(desk["invites"].as_array().unwrap().len(), 2);
	assert_eq!(desk["counts"]["sites"], 1);
	assert_eq!(desk["counts"]["people"], 3, "bob is a person too");
}
