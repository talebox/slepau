//! **The front desk** — the whole landing screen, in one request.
//!
//! ```text
//! GET /auth/desk    who's waiting on me    (admin)
//! ```
//!
//! Nobody browses auth for fun. Everything an admin does here is *for*
//! somebody — a box staring at "Waiting for approval…", a cousin holding a
//! link that is quietly burning down — so the landing sorts by exactly that
//! question and this endpoint answers it in the same three bands the screen
//! draws (docs/ui/auth.md, "The desk"):
//!
//! - `joins` — boxes waiting on a human, oldest first: the order a queue is
//!   worked, and the one thing that must not be missable. **The keeper's
//!   band**: a join enrols a box, and an admin cannot approve one, so for
//!   them it is empty and `waiting` is 0 (docs/auth_super.md, Decision 3) —
//!   the same "a count this caller may not have is a zero" `get_doc`
//!   already applies. Admins see nothing they cannot act on.
//! - `invites` — every live link this admin may see, soonest to lapse
//!   first. A minted invite is a promise with a fuse on it. Node invites are
//!   in the list only for a super, for the same reason.
//! - `counts` — the house line beneath the work, plus the two facts that
//!   decide whether the ceremony a row links to can happen here at all.
//!
//! **Why a door of its own** rather than a fatter `GET /fed`. That one is
//! the ceremony doc — the placement view — and this is a different question
//! asked at a different rhythm: the desk polls, gently, while the tab is
//! visible. The rate limit is the design constraint that makes the
//! aggregation server-side: 2/s per IP, so a screen that asked three doors
//! for one sentence would answer the third with a 429 on a slow phone. The
//! desk asks once.
//!
//! **What it deliberately doesn't do:** approve. The signature keeps its
//! map, its attestation and its aftermath, all of which live on
//! `/fed/invites`; the desk's job is that you cannot miss the knock.
//! Revoking a link *is* desk work — it signs nothing — and rides the
//! existing per-kind doors.

use std::sync::Arc;

use auth::{
	UserClaims,
	db::{DBAuth, invite::DeskInvite, node::Join},
	fed::Ceremony,
	serve::AppState,
};
use axum::{
	Json, Router,
	extract::{Extension, State},
	routing::get,
};
use common::utils::{DbError, LockRecover, LockedAtomic};
use serde::Serialize;

/// The desk's door. One route, and a function anyway: the tests mount what
/// `serve` mounts, so a door that grows here is gated in both places.
pub fn admin_routes() -> Router<AppState> { Router::new().route("/desk", get(get_desk)) }

/// The whole desk, in the order a person reads it.
#[derive(Serialize)]
pub struct DeskView {
	pub joins: Vec<Join>,
	pub invites: Vec<DeskInvite>,
	pub counts: DeskCounts,
}

/// The house line, and the two facts a queue row needs to be honest.
#[derive(Serialize)]
pub struct DeskCounts {
	pub people: usize,
	pub boxes: usize,
	pub waiting: usize,
	pub epoch: u64,
	/// A box on its own, which is chapter 2 and works fine. The house line
	/// says so instead of printing "0 boxes".
	pub federated: bool,
	/// **Can the signature happen here?** Approving a join signs the doc, so
	/// on a box without the root secret every approve button on the ceremony
	/// page refuses. The queue says which box to do it on rather than
	/// letting an admin walk into a room that can't sign.
	pub holds_root: bool,
	pub signers: Vec<String>,
}

pub async fn get_desk(
	State(db): State<LockedAtomic<DBAuth>>,
	State(ceremony): State<Arc<Ceremony>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<DeskView>, DbError> {
	let db = db.rlock();
	// A queue this caller may not work is empty, not a refusal: the desk is
	// the admin's landing screen and it has to render for them.
	let joins = db.get_joins(&user_claims.user).unwrap_or_default();
	let invites = db.get_all_invites(&user_claims.user)?;
	// The doc's half. Read once: `nodes` and `doc_epoch` are two questions
	// about one file, and asking twice is how a screen prints an epoch that
	// belongs to a different set of boxes.
	let doc = ceremony.doc();

	Ok(Json(DeskView {
		counts: DeskCounts {
			people: db.people(),
			boxes: doc.as_ref().map(|d| d.nodes.len()).unwrap_or(0),
			waiting: joins.len(),
			epoch: doc.as_ref().map(|d| d.doc_epoch).unwrap_or(0),
			federated: doc.is_some(),
			holds_root: ceremony.holds_root(),
			signers: ceremony.signers(),
		},
		joins,
		invites,
	}))
}

#[cfg(test)]
mod tests;
