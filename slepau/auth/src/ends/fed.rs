//! The three ceremony screens' endpoints. Thin by construction: every one
//! of them reads a body, calls one [`Ceremony`] method, and logs.
//!
//! ```text
//! GET    /fed                      the doc in force, shaped for a page
//! POST   /fed/invites              mint a node invite  (admin)
//! GET    /fed/invites              outstanding ones    (admin)
//! DELETE /fed/invites/{id}         revoke one          (admin)
//! POST   /fed/join                 PUBLIC: a box redeems its secret
//! GET    /fed/joins                boxes waiting on a human   (admin)
//! POST   /fed/joins/{id}/approve   the click *is* the signature (admin)
//! DELETE /fed/joins/{id}           decline                     (admin)
//! POST   /fed/flip                 checkout/return, or a dry run (admin)
//! PUT    /fed/nodes/{name}/pins    rewrite a node's pins       (admin)
//! ```
//!
//! `/fed/join` is the one public door, and it is public for the same reason
//! `/invite` is: the thing presenting the secret has no account yet. The
//! secret is the whole credential, it burns on use, and redeeming it enrolls
//! *nothing* — it books a request a human still has to sign.
//!
//! **Its caller is not in this crate.** The joining box mints its own
//! `NodeKey` at pool open and posts the invite it was handed; that is first
//! boot's `[j]oin` branch in the `talebox` bin. This is the door it knocks
//! on, and it is a plain HTTP POST on purpose — a box that isn't in the doc
//! yet cannot speak the wire, whose whole handshake is "prove you are a key
//! the doc enrols".

use std::sync::Arc;

use auth::{
	db::{
		invite::InviteId,
		node::{Join, JoinRequest, NodeInviteSecret, NodeInviteSet},
		DBAuth,
	},
	fed::{Approved, Ceremony, DocView, FlipPlan, FlipSet, InviteFacts, Refused},
	UserClaims,
};
use axum::{
	extract::{Extension, Path},
	response::IntoResponse,
	routing::{delete, get, post, put},
	Json, Router,
};
use common::{federation::Pin, utils::LockedAtomic, vreji::log_ip_user};
use log::info;
use serde::Serialize;

type ClientIp = axum_client_ip::XRealIp;

/// Every ceremony door, **minus the gate**.
///
/// `serve` mounts this inside auth's `only_admins` layer and the tests
/// mount it inside the same one, so "which doors are ceremonies" is written
/// down once. A route that grew here and not in the gating test would be a
/// ceremony anybody could reach.
pub fn admin_routes() -> Router {
	Router::new()
		.route("/fed", get(get_doc))
		.route("/fed/invites", get(get_node_invites).post(post_node_invite))
		.route("/fed/invites/{id}", delete(del_node_invite))
		.route("/fed/joins", get(get_joins))
		.route("/fed/joins/{id}", delete(del_join))
		.route("/fed/joins/{id}/approve", post(post_join_approve))
		.route("/fed/flip", post(post_flip))
		.route("/fed/nodes/{name}/pins", put(put_pins))
}

/// The one public door: a joining box redeeming its enrollment secret.
pub fn public_routes() -> Router { Router::new().route("/fed/join", post(post_join)) }

/// The doc in force. Never an error: a box with no federation answers with
/// the reason, because a ceremony screen that 404s teaches nobody anything.
pub async fn get_doc(Extension(ceremony): Extension<Arc<Ceremony>>) -> Json<DocView> {
	Json(ceremony.view())
}

/// A minted node invite: the DB's half (id, secret, tier) plus the box's
/// half (root fingerprint, one live address), which together are the whole
/// pasteable thing.
#[derive(Serialize)]
pub struct NodeInviteLink {
	#[serde(flatten)]
	pub invite: NodeInviteSecret,
	#[serde(flatten)]
	pub facts: InviteFacts,
}

pub async fn post_node_invite(
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(ceremony): Extension<Arc<Ceremony>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<NodeInviteSet>,
) -> Result<impl IntoResponse, Refused> {
	// The facts first: minting a link this box can't put a root fingerprint
	// on would hand somebody an invite to nothing.
	let facts = ceremony.invite_facts()?;
	let tier = v.grant.tier;
	let invite = db.write().unwrap().new_node_invite(&user_claims.user, v)?;
	info!(
		"Node invite {} ({}) minted by {}",
		invite.id,
		tier.as_str(),
		user_claims.user
	);
	log_ip_user("auth_fed_invite", ip.0, &user_claims.user);
	Ok(Json(NodeInviteLink { invite, facts }))
}

pub async fn get_node_invites(
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, Refused> {
	Ok(Json(
		db.read().unwrap().get_node_invites(&user_claims.user)?,
	))
}

pub async fn del_node_invite(
	Path(id): Path<InviteId>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, Refused> {
	db.write().unwrap().del_node_invite(&user_claims.user, id)?;
	log_ip_user("auth_fed_invite_del", ip.0, &user_claims.user);
	Ok(())
}

/// **Public.** A joining box presents its secret and the node key it minted
/// for itself, and gets back a booking — not a federation.
///
/// The reply says plainly that nothing has been granted yet, because a box
/// that thinks it joined and then can't read anything will be debugged as a
/// key problem for an afternoon.
pub async fn post_join(
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	ip: ClientIp,
	Json(v): Json<JoinRequest>,
) -> Result<impl IntoResponse, Refused> {
	let id = v.id;
	let join = db.write().unwrap().redeem_node_invite(v)?;
	info!(
		"Node '{}' redeemed invite {id} and is waiting for approval",
		join.name
	);
	log_ip_user("auth_fed_join", ip.0, "public");
	Ok(Json(join))
}

pub async fn get_joins(
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Vec<Join>>, Refused> {
	Ok(Json(db.read().unwrap().get_joins(&user_claims.user)?))
}

/// **The click is the doc signature.**
///
/// Read, sign, forget — in that order. The join record is only dropped once
/// the signature is on disk, so a failure anywhere leaves the request on the
/// screen rather than losing a box that already burned its link.
pub async fn post_join_approve(
	Path(id): Path<InviteId>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(ceremony): Extension<Arc<Ceremony>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<Json<Approved>, Refused> {
	let join = db.read().unwrap().get_join(&user_claims.user, id)?;
	let approved = ceremony.approve(&join)?;
	db.write().unwrap().del_join(&user_claims.user, id).ok();
	info!(
		"Node '{}' enrolled at {} by {} \u{2014} placement doc epoch {}",
		approved.node,
		approved.tier.as_str(),
		user_claims.user,
		approved.epoch
	);
	log_ip_user("auth_fed_approve", ip.0, &user_claims.user);
	Ok(Json(approved))
}

pub async fn del_join(
	Path(id): Path<InviteId>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, Refused> {
	db.write().unwrap().del_join(&user_claims.user, id)?;
	log_ip_user("auth_fed_decline", ip.0, &user_claims.user);
	Ok(())
}

/// Checkout/return. `dry_run` is what the page calls to fill in "this is
/// what is about to happen" — same code path, so the sentence on the button
/// and the thing behind it cannot drift.
pub async fn post_flip(
	Extension(ceremony): Extension<Arc<Ceremony>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<FlipSet>,
) -> Result<Json<FlipPlan>, Refused> {
	let plan = ceremony.flip(&v.dataset, &v.to, v.dead, v.dry_run)?;
	if plan.signed {
		info!(
			"'{}' flipped {} \u{2192} {} by {}{} \u{2014} placement doc epoch {}",
			plan.dataset,
			plan.from,
			plan.to,
			user_claims.user,
			if plan.dead { " (death attested)" } else { "" },
			plan.epoch
		);
		log_ip_user("auth_fed_flip", ip.0, &user_claims.user);
	}
	Ok(Json(plan))
}

pub async fn put_pins(
	Path(node): Path<String>,
	Extension(ceremony): Extension<Arc<Ceremony>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(pins): Json<Vec<Pin>>,
) -> Result<impl IntoResponse, Refused> {
	let count = pins.len();
	let epoch = ceremony.set_pins(&node, pins)?;
	info!(
		"'{node}' now pins {count} dataset(s), set by {} \u{2014} placement doc epoch \
		 {epoch}",
		user_claims.user
	);
	log_ip_user("auth_fed_pin", ip.0, &user_claims.user);
	Ok(Json(epoch))
}

#[cfg(test)]
mod tests;
