//! The four ceremony screens' endpoints. Thin by construction: every one
//! of them reads a body, calls one [`Ceremony`] method, and logs.
//!
//! ```text
//! GET    /fed                      the doc in force, shaped for a page (any member)
//! POST   /fed/invites              mint a box invite   (super)
//! GET    /fed/invites              outstanding ones    (super)
//! DELETE /fed/invites/{id}         revoke one          (super)
//! POST   /fed/join                 PUBLIC: a box redeems its secret
//! GET    /fed/doc                  PUBLIC: the signed doc — a joiner's first
//! GET    /fed/joins/{key}           PUBLIC: is my booking still there
//! GET    /fed/joins                boxes waiting on a human   (super)
//! GET    /fed/wake                 devices registered to be woken (super)
//! POST   /fed/joins/{id}/approve   the click *is* the signature (super)
//! DELETE /fed/joins/{id}           decline                     (super)
//! POST   /fed/flip                 checkout/return, or a dry run (super)
//! POST   /fed/address              where peers dial this box (super)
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
//! sign. `/fed/doc` serves the signed record — a routing table, not a
//! secret — so a joining box can fetch its first record over HTTP rather than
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
		WakeRow,
		invite::InviteId,
		node::{Join, JoinRequest, NodeInviteSecret, NodeInviteSet},
	},
	fed::{
		AddressPlan, AddressSet, Approved, Ceremony, DocView, FlipPlan, FlipSet,
		HandoverPlan, HandoverSet, InviteFacts, PinPlan, PinsSet, Refused,
	},
	serve::AppState,
};
use axum::{
	Json, Router,
	extract::{Extension, Path, State},
	response::IntoResponse,
	routing::{delete, get, post, put},
};
use common::{
	client_ip::ClientIp,
	push::{Audience, wake},
	utils::{LockRecover, LockedAtomic},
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
pub fn super_routes() -> Router<AppState> {
	Router::new()
		.route("/fed/invites", get(get_node_invites).post(post_node_invite))
		.route("/fed/invites/{id}", delete(del_node_invite))
		.route("/fed/joins", get(get_joins))
		.route("/fed/wake", get(get_wake))
		.route("/fed/joins/{id}", delete(del_join))
		.route("/fed/joins/{id}/approve", post(post_join_approve))
		.route("/fed/flip", post(post_flip))
		.route("/fed/address", post(post_address))
		.route("/fed/root/handover", post(post_handover))
		.route("/fed/nodes/{name}/pins", put(put_pins))
}

/// The public doors: a joining box redeeming its enrollment secret, asking
/// whether its booking still stands, and fetching the signed doc it needs to
/// boot. All are public for the same reason `/invite` is — the thing
/// presenting the secret has no account yet, and the doc is
/// self-authenticating (signed by the root key the joiner already pinned
/// from the invite).
pub fn public_routes() -> Router<AppState> {
	Router::new()
		.route("/fed/join", post(post_join))
		.route("/fed/doc", get(get_signed_doc))
		.route("/fed/joins/{id}", get(get_claim_status))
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
pub fn member_routes() -> Router<AppState> { Router::new().route("/fed", get(get_doc)) }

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
	State(ceremony): State<Arc<Ceremony>>,
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Json<DocView> {
	let mut view = ceremony.view();
	let db = db.rlock();
	view.people = db.people();
	view.members = db.people_list();
	view.waiting = db
		.get_joins(&user_claims.user)
		.map(|v| v.len())
		.unwrap_or(0);
	Json(view)
}

/// A minted box invite: the DB's half (id, secret, tier) plus the box's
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
	State(db): State<LockedAtomic<DBAuth>>,
	State(ceremony): State<Arc<Ceremony>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<NodeInviteSet>,
) -> Result<impl IntoResponse, Refused> {
	// The facts first: minting a link this box can't put a root fingerprint
	// on would hand somebody an invite to nothing.
	let facts = ceremony.invite_facts()?;
	let tier = v.grant.tier;
	let invite = db.wlock().new_node_invite(&user_claims.user, v)?;
	auth::serve::conf().notify_saved();
	info!(
		"Box invite {} ({}) minted by {}",
		invite.id,
		tier.as_str(),
		user_claims.user
	);
	log_actor("auth_fed_invite", ip.0, &user_claims.user);
	Ok(Json(NodeInviteLink { invite, facts }))
}

pub async fn get_node_invites(
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, Refused> {
	Ok(Json(db.rlock().get_node_invites(&user_claims.user)?))
}

pub async fn del_node_invite(
	Path(id): Path<InviteId>,
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, Refused> {
	db.wlock().del_node_invite(&user_claims.user, id)?;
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
	State(db): State<LockedAtomic<DBAuth>>,
	ip: ClientIp,
	Json(v): Json<JoinRequest>,
) -> Result<impl IntoResponse, Refused> {
	let join = db.wlock().redeem_node_invite(v)?;
	auth::serve::conf().notify_saved();
	info!(
		"Box '{}' redeemed invite {} and is waiting for approval",
		join.name, join.id
	);
	log_actor("auth_fed_join", ip.0, "public");
	wake(Audience::Supers);
	Ok(Json(join))
}

/// **Public.** The signed record — the TOML body, the root key's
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
	State(ceremony): State<Arc<Ceremony>>,
) -> Result<impl IntoResponse, Refused> {
	match ceremony.signed()? {
		Some(signed) => Ok(Json(signed)),
		None => Err(
			Refused::new(
				"fetch the doc",
				String::from(
					"This box has no record yet. A joining box sees this until the \
					 admin on the root box approves its join and signs epoch+1.",
				),
			)
			.status(StatusCode::NOT_FOUND),
		),
	}
}

/// **Public.** *"Is my booking still on the approver's screen?"*
///
/// The joiner's own **box key**, and a yes/no. It exists because a decline
/// and an admin who has not clicked yet are otherwise the same event: both
/// are a 404 on `/fed/doc`, and a box that cannot tell them apart polls out
/// its timeout and blames the network. Keyed by the key rather than the
/// link's id (W6): the paste carries no id, and a reboot that lost the
/// join reply still holds its own key.
///
/// Public for the same reason `/fed/join` is — the asker has no account.
/// Existence only: the record names a key, a tier and a household, and none
/// of that is owed to whoever guesses a key. 404 is *"not booked"*, which
/// [`crate::fed::Ceremony`]'s side of the ceremony makes unambiguous by
/// signing the doc **before** closing the join — so a joiner that sees this
/// 404 can ask `/fed/doc` once more and know which of the two happened.
pub async fn get_claim_status(
	Path(node_pk): Path<String>,
	State(db): State<LockedAtomic<DBAuth>>,
) -> Result<Json<JoinStatus>, Refused> {
	if db.rlock().claim_pending(node_pk.trim()) {
		Ok(Json(JoinStatus { pending: true }))
	} else {
		Err(
			Refused::new(
				"find that join",
				String::from(
					"No join is booked for that box. Either it was signed into the \
					 record, or a human declined it — ask GET /fed/doc which.",
				),
			)
			.status(StatusCode::NOT_FOUND),
		)
	}
}

/// The whole of [`get_claim_status`]'s 200. A struct rather than a bare bool
/// so the joiner reads a named field instead of a literal.
#[derive(Serialize)]
pub struct JoinStatus {
	pub pending: bool,
}

pub async fn get_joins(
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Vec<Join>>, Refused> {
	Ok(Json(db.rlock().get_joins(&user_claims.user)?))
}

/// **Which phones this box can ring** — the wake registry the family page
/// shows, answered from auth's DB.
///
/// The keeper's, exactly as [`get_joins`] is: the same `assert_super` at the
/// DB, so the refusal shape is one gate and not two.
///
/// **No endpoint ever leaves here.** A row carries who, their role, the
/// device's short name and its two seconds — [`WakeRow`] has no field for the
/// capability URL, so the address is dropped at the source rather than
/// hidden on the way out (`slepau/auth/src/push.rs`,
/// `docs/notifications.md`).
///
/// The truth is the DB, not `push.json`: that file is a projection the
/// pusher reads, while this reads the devices themselves — so a phone
/// registered but not yet published, or a registry file somebody deleted, is
/// still an honest answer here.
pub async fn get_wake(
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Vec<WakeRow>>, Refused> {
	Ok(Json(db.rlock().wake(&user_claims.user)?))
}

/// **The click is the doc signature.**
///
/// Read, sign, forget — in that order. The join record is only dropped once
/// the signature is on disk, so a failure anywhere leaves the request on the
/// screen rather than losing a box that already burned its link.
pub async fn post_join_approve(
	Path(id): Path<InviteId>,
	State(db): State<LockedAtomic<DBAuth>>,
	State(ceremony): State<Arc<Ceremony>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<Json<Approved>, Refused> {
	let join = db.rlock().get_join(&user_claims.user, id)?;
	let approved = ceremony.approve(&join)?;
	db.wlock().del_join(&user_claims.user, id).ok();
	auth::serve::conf().notify_saved();
	info!(
		"Box '{}' enrolled at {} by {} \u{2014} record epoch {}",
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
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, Refused> {
	db.wlock().del_join(&user_claims.user, id)?;
	auth::serve::conf().notify_saved();
	log_actor("auth_fed_decline", ip.0, &user_claims.user);
	Ok(())
}

/// Checkout/return. `dry_run` is what the page calls to fill in "this is
/// what is about to happen" — same code path, so the sentence on the button
/// and the thing behind it cannot drift.
pub async fn post_flip(
	State(ceremony): State<Arc<Ceremony>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<FlipSet>,
) -> Result<Json<FlipPlan>, Refused> {
	let plan = ceremony.flip(&v.dataset, &v.to, v.dead, v.dry_run).await?;
	if plan.signed {
		info!(
			"'{}' flipped {} \u{2192} {} by {}{} \u{2014} record epoch {}; {}",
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

/// **The click is the record signature.** This box's own `at` rewritten to
/// the addresses a keeper typed; epoch+1, this box, and nothing else moved.
/// A `dry_run` fills in "this is what is about to happen" — the addresses as
/// the record would keep them, and the refusals as they would land.
///
/// The endpoint is on the ceremony rung because the click *is* the signature:
/// every peer learns where this box is from this line, and a signature that
/// moves it is the same act as a join or a flip, one doc at a time.
pub async fn post_address(
	State(ceremony): State<Arc<Ceremony>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<AddressSet>,
) -> Result<Json<AddressPlan>, Refused> {
	let plan = ceremony.set_address(&v.at, v.dry_run)?;
	if plan.signed {
		info!(
			"'{}' now answers at {} (set by {}) \u{2014} record epoch {}",
			plan.node,
			plan.after.join(", "),
			user_claims.user,
			plan.epoch
		);
		log_actor("auth_fed_address", ip.0, &user_claims.user);
	}
	Ok(Json(plan))
}

/// The root hand-over. `dry_run` fills in "this is what is about to happen";
/// the act itself signs a doc saying another box may sign, and sends nothing
/// — [`HandoverPlan::owed`] is the walk that follows.
pub async fn post_handover(
	State(ceremony): State<Arc<Ceremony>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<HandoverSet>,
) -> Result<Json<HandoverPlan>, Refused> {
	let plan = ceremony.handover(&v.to, v.keep_signing, v.dry_run)?;
	if plan.signed {
		info!(
			"'{}' may sign the record from epoch {} on, set by {}{} \u{2014} the root \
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
	State(ceremony): State<Arc<Ceremony>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<PinsSet>,
) -> Result<Json<PinPlan>, Refused> {
	let count = v.pins.len();
	let plan = ceremony.set_pins(&node, v.pins, v.dry_run)?;
	if plan.signed {
		info!(
			"'{node}' now pins {count} dataset(s), set by {} \u{2014} record epoch \
			 {}",
			user_claims.user, plan.epoch
		);
		log_actor("auth_fed_pin", ip.0, &user_claims.user);
	}
	Ok(Json(plan))
}

#[cfg(test)]
pub(crate) mod tests;
