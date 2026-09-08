//! The four ceremony screens' endpoints. Thin by construction: every one
//! of them reads a body, calls one [`Ceremony`] method, and logs.
//!
//! ```text
//! GET    /fed                      the doc in force, shaped for a page (any member)
//! POST   /fed/invites              mint a node invite  (super)
//! GET    /fed/invites              outstanding ones    (super)
//! DELETE /fed/invites/{id}         revoke one          (super)
//! POST   /fed/join                 PUBLIC: a box redeems its secret
//! GET    /fed/doc                  PUBLIC: the signed doc — a joiner's first
//! GET    /fed/joins/{id}           PUBLIC: is my booking still there
//! GET    /fed/joins                boxes waiting on a human   (super)
//! POST   /fed/joins/{id}/approve   the click *is* the signature (super)
//! DELETE /fed/joins/{id}           decline                     (super)
//! POST   /fed/flip                 checkout/return, or a dry run (super)
//! POST   /fed/root/handover        another box may sign         (super)
//! PUT    /fed/nodes/{name}/pins    rewrite a node's pins, or a dry run (super)
//! ```
//!
//! **The ceremonies are the keeper's** (docs/auth_super.md, Decision 3).
//! Every one of them enrols or places a *box*: a person never passes through
//! here — people arrive on `/auth/invites`, redemption lands them logged in,
//! and nothing about them is "approved". An admin runs the people; a shell
//! on this machine could do all of the above anyway, which is exactly the
//! rule that puts it on this rung.
//!
//! `/fed/join` and `/fed/doc` are the public doors, and they are public for
//! the same reason `/invite` is: the thing presenting the secret has no
//! account yet. The secret is the whole credential, it burns on use, and
//! redeeming it enrolls *nothing* — it books a request a human still has to
//! sign. `/fed/doc` serves the signed placement doc — a routing table, not a
//! secret — so a joining box can fetch its first doc over HTTP rather than
//! wait for a wire it cannot speak yet (the handshake requires a doc on both
//! sides, and the joiner has none until the admin's click lands).
//!
//! **Its caller is not in this crate.** The joining box mints its own
//! `NodeKey` at pool open and posts the invite it was handed; that is first
//! boot's `[j]oin` branch in the `talebox` bin. This is the door it knocks
//! on, and it is a plain HTTP POST on purpose — a box that isn't in the doc
//! yet cannot speak the wire, whose whole handshake is "prove you are a key
//! the doc enrols". The same box fetches the signed doc from `GET /fed/doc`
//! once the admin's click has signed it, because the wire it would normally
//! arrive over is the very thing the doc unlocks.

use std::sync::Arc;

use auth::{
	UserClaims,
	db::{
		DBAuth,
		invite::InviteId,
		node::{Join, JoinRequest, NodeInviteSecret, NodeInviteSet},
	},
	fed::{
		Approved, Ceremony, DocView, FlipPlan, FlipSet, HandoverPlan, HandoverSet,
		InviteFacts, PinPlan, PinsSet, Refused,
	},
};
use axum::{
	Json, Router,
	extract::{Extension, Path},
	response::IntoResponse,
	routing::{delete, get, post, put},
};
use common::{
	client_ip::ClientIp,
	push::{Audience, wake},
	utils::LockedAtomic,
	vreji::log_actor,
};
use hyper::StatusCode;
use log::info;
use serde::Serialize;

/// Every ceremony door, **minus the gate**.
///
/// `serve` mounts this inside auth's `only_supers` layer and the tests
/// mount it inside the same one, so "which doors are ceremonies" is written
/// down once. A route that grew here and not in the gating test would be a
/// ceremony anybody could reach.
pub fn super_routes() -> Router {
	Router::new()
		.route("/fed/invites", get(get_node_invites).post(post_node_invite))
		.route("/fed/invites/{id}", delete(del_node_invite))
		.route("/fed/joins", get(get_joins))
		.route("/fed/joins/{id}", delete(del_join))
		.route("/fed/joins/{id}/approve", post(post_join_approve))
		.route("/fed/flip", post(post_flip))
		.route("/fed/root/handover", post(post_handover))
		.route("/fed/nodes/{name}/pins", put(put_pins))
}

/// The public doors: a joining box redeeming its enrollment secret, and a
/// joining box fetching the signed doc it needs to boot. Both are public for
/// the same reason `/invite` is — the thing presenting the secret has no
/// account yet, and the doc is self-authenticating (signed by the root key
/// the joiner already pinned from the invite).
pub fn public_routes() -> Router {
	Router::new()
		.route("/fed/join", post(post_join))
		.route("/fed/doc", get(get_signed_doc))
		.route("/fed/joins/{id}", get(get_join_status))
}

/// The one member-tier door: the doc in force, for anyone with a cookie.
///
/// Re-tiered out of the admin block on purpose. The doc itself is public —
/// `GET /fed/doc` hands the signed envelope to any joining box — so the
/// admin gate here only ever protected the two DB counts, and those answer
/// per caller anyway: `waiting` is 0 for a non-admin (approving isn't
/// theirs, so neither is the queue), and how many people share the house is
/// the belonging the home island's family line narrates — to members, not
/// just to the person who can sign.
pub fn member_routes() -> Router { Router::new().route("/fed", get(get_doc)) }

/// The doc in force. Never an error: a box with no federation answers with
/// the reason, because a ceremony screen that 404s teaches nobody anything.
///
/// Carries what the doc doesn't know — the people (named, with their faces)
/// and how many boxes are waiting — so that "who is in this family" is one
/// request rather than one per member. Same promise as the rest: a count
/// this caller may not have is a zero, not a failure — which is exactly what
/// makes the member tier safe: `get_joins` refuses anyone but the keeper at
/// the DB, and the queue reads 0 here.
pub async fn get_doc(
	Extension(ceremony): Extension<Arc<Ceremony>>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Json<DocView> {
	let mut view = ceremony.view();
	let db = db.read().unwrap();
	view.people = db.people();
	view.members = db.people_list();
	view.waiting = db
		.get_joins(&user_claims.user)
		.map(|v| v.len())
		.unwrap_or(0);
	Json(view)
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
	auth::serve::conf().notify_saved();
	info!(
		"Node invite {} ({}) minted by {}",
		invite.id,
		tier.as_str(),
		user_claims.user
	);
	log_actor("auth_fed_invite", ip.0, &user_claims.user);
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
	auth::serve::conf().notify_saved();
	log_actor("auth_fed_invite_del", ip.0, &user_claims.user);
	Ok(())
}

/// **Public.** A joining box presents its secret and the node key it minted
/// for itself, and gets back a booking — not a federation.
///
/// The reply says plainly that nothing has been granted yet, because a box
/// that thinks it joined and then can't read anything will be debugged as a
/// key problem for an afternoon.
///
/// And the keepers are woken, because the other end of this is a person
/// standing at a new box watching a spinner: a booking only a screen
/// nobody has open would show is a ceremony that waits out its timeout for
/// no reason (`docs/notifications.md`, promise 16). After the commit, never
/// before — a wake that outran it would send somebody to look at a booking
/// that isn't there yet.
pub async fn post_join(
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	ip: ClientIp,
	Json(v): Json<JoinRequest>,
) -> Result<impl IntoResponse, Refused> {
	let id = v.id;
	let join = db.write().unwrap().redeem_node_invite(v)?;
	auth::serve::conf().notify_saved();
	info!(
		"Node '{}' redeemed invite {id} and is waiting for approval",
		join.name
	);
	log_actor("auth_fed_join", ip.0, "public");
	wake(Audience::Supers);
	Ok(Json(join))
}

/// **Public.** The signed placement doc — the TOML body, the root key's
/// fingerprint, and the signature over both. What the wire re-sends to a
/// stale peer; what a joining box fetches over HTTP to get its first doc.
///
/// The doc is a routing table, not a secret: every node in it is named, and
/// every address in it is the address a peer dials. Serving it over HTTP to
/// a box that proves nothing is fine because the signature is the
/// authentication — the joining box already pinned the root fingerprint from
/// its invite, so a stranger's doc is refused by `verify`, not by the door.
///
/// 404 when this box has no doc (a federation of zero, or no federation at
/// all): a joining box polling before its approval has landed gets a 404,
/// keeps polling, and takes the doc the moment the keeper's click signs it.
pub async fn get_signed_doc(
	Extension(ceremony): Extension<Arc<Ceremony>>,
) -> Result<impl IntoResponse, Refused> {
	match ceremony.signed()? {
		Some(signed) => Ok(Json(signed)),
		None => Err(
			Refused::new(
				"fetch the doc",
				String::from(
					"This box has no placement doc yet. A joining box sees this until the \
				 admin on the root box approves its join and signs epoch+1.",
				),
			)
			.status(StatusCode::NOT_FOUND),
		),
	}
}

/// **Public.** *"Is my booking still on the admin's screen?"*
///
/// The joiner's own id, and a yes/no. It exists because a decline and an
/// admin who has not clicked yet are otherwise the same event: both are a
/// 404 on `/fed/doc`, and a box that cannot tell them apart polls out its
/// timeout and blames the network.
///
/// Public for the same reason `/fed/join` is — the asker has no account.
/// Existence only: the record names a key, a tier and a household, and none
/// of that is owed to whoever guesses a quint. 404 is *"not booked"*, which
/// [`crate::fed::Ceremony`]'s side of the ceremony makes unambiguous by
/// signing the doc **before** deleting the join — so a joiner that sees this
/// 404 can ask `/fed/doc` once more and know which of the two happened.
pub async fn get_join_status(
	Path(id): Path<InviteId>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
) -> Result<Json<JoinStatus>, Refused> {
	if db.read().unwrap().join_pending(id) {
		Ok(Json(JoinStatus { pending: true }))
	} else {
		Err(
			Refused::new(
				"find that join",
				String::from(
					"No join is booked under that id. Either it was signed into the \
					 placement doc, or a human declined it — ask GET /fed/doc which.",
				),
			)
			.status(StatusCode::NOT_FOUND),
		)
	}
}

/// The whole of [`get_join_status`]'s 200. A struct rather than a bare bool
/// so the joiner reads a named field instead of a literal.
#[derive(Serialize)]
pub struct JoinStatus {
	pub pending: bool,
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
	auth::serve::conf().notify_saved();
	info!(
		"Node '{}' enrolled at {} by {} \u{2014} placement doc epoch {}",
		approved.node,
		approved.tier.as_str(),
		user_claims.user,
		approved.epoch
	);
	log_actor("auth_fed_approve", ip.0, &user_claims.user);
	Ok(Json(approved))
}

pub async fn del_join(
	Path(id): Path<InviteId>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, Refused> {
	db.write().unwrap().del_join(&user_claims.user, id)?;
	auth::serve::conf().notify_saved();
	log_actor("auth_fed_decline", ip.0, &user_claims.user);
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
	let plan = ceremony.flip(&v.dataset, &v.to, v.dead, v.dry_run).await?;
	if plan.signed {
		info!(
			"'{}' flipped {} \u{2192} {} by {}{} \u{2014} placement doc epoch {}; {}",
			plan.dataset,
			plan.from,
			plan.to,
			user_claims.user,
			if plan.dead { " (death attested)" } else { "" },
			plan.epoch,
			plan.fenced
		);
		log_actor("auth_fed_flip", ip.0, &user_claims.user);
	}
	Ok(Json(plan))
}

/// The root hand-over. `dry_run` fills in "this is what is about to happen";
/// the act itself signs a doc saying another box may sign, and sends nothing
/// — [`HandoverPlan::owed`] is the walk that follows.
pub async fn post_handover(
	Extension(ceremony): Extension<Arc<Ceremony>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<HandoverSet>,
) -> Result<Json<HandoverPlan>, Refused> {
	let plan = ceremony.handover(&v.to, v.keep_signing, v.dry_run)?;
	if plan.signed {
		info!(
			"'{}' may sign the placement doc from epoch {} on, set by {}{} \u{2014} the root \
			 secret itself was not sent",
			plan.to,
			plan.epoch,
			user_claims.user,
			if plan.stepping_down {
				format!(" ('{}' stepped down)", plan.from)
			} else {
				format!(" (a second signer: {})", plan.signers_after.join(", "))
			}
		);
		log_actor("auth_fed_handover", ip.0, &user_claims.user);
	}
	Ok(Json(plan))
}

/// A node's pins, rewritten whole. `dry_run` is what the page calls to fill
/// in "this is what is about to happen" — which datasets gain a copy here
/// and which lose one — before a click that signs an epoch.
pub async fn put_pins(
	Path(node): Path<String>,
	Extension(ceremony): Extension<Arc<Ceremony>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<PinsSet>,
) -> Result<Json<PinPlan>, Refused> {
	let count = v.pins.len();
	let plan = ceremony.set_pins(&node, v.pins, v.dry_run)?;
	if plan.signed {
		info!(
			"'{node}' now pins {count} dataset(s), set by {} \u{2014} placement doc epoch \
			 {}",
			user_claims.user, plan.epoch
		);
		log_actor("auth_fed_pin", ip.0, &user_claims.user);
	}
	Ok(Json(plan))
}

#[cfg(test)]
pub(crate) mod tests;
