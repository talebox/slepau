//! lanli's HTTP endpoints — few, on purpose: the views live on the socket
//! (`crate::socket`), and lanli serves listings, never bytes.
//!
//! The proposal doors are HTTP because their callers are: the inbox (a
//! fetch from the chrome) and tavla's review tool. The contract they all
//! share (`docs/lanli.md`, "Proposals"): **lanli never executes** —
//! accept flips state and answers the op list, and the *caller* runs
//! those ops against media's `tree/` doors with the accepting user's own
//! token, then (if it undoes) tells the undone door. Every answer and
//! every flip is scoped to what the asker owns.

use auth::UserClaims;
use axum::{Extension, Json, extract::Path, response::IntoResponse};
use common::{socket::ResourceSender, utils::LockedAtomic, vreji::log_node};
use hyper::StatusCode;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
	db::{DB, DBStats},
	proposals::{State, ops_for},
};

/// `GET /stats` — the two tables' sizes and the last sweep's account.
/// Logged-in, like media's.
pub async fn stats(Extension(db): Extension<LockedAtomic<DB>>) -> impl IntoResponse {
	Json(DBStats::from(&*db.read().unwrap()))
}

/// `GET /proposals` — the asker's open proposals, grouped by cause: sure
/// rows as a count (plus a sample), the unsure tail whole.
pub async fn proposals(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> impl IntoResponse {
	Json(db.read().unwrap().proposal_groups(&user_claims.user))
}

/// `GET /proposals/{id}` — one row's evidence, one tap away.
pub async fn proposal_why(
	Path(id): Path<String>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Value>, (StatusCode, String)> {
	db.read()
		.unwrap()
		.proposal_why(&user_claims.user, &id)
		.map(Json)
		.ok_or((StatusCode::NOT_FOUND, "Nothing there.".into()))
}

/// Which rows a door means: named ids exactly, else a whole batch.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ProposalAction {
	batch: Option<String>,
	ids: Vec<String>,
}

/// `POST /proposals/accept` `{batch}` or `{ids}` — flips the rows and
/// answers the ops. A batch accept takes the sure rows only (the tail is
/// answered one by one); the CALLER runs the ops against media with the
/// user's own token — a `mkdir` answering 409 ("already there") is fine
/// to skip, and the seqs media answers are the undo's handle.
pub async fn proposals_accept(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	Json(body): Json<ProposalAction>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let rows = db.write().unwrap().proposal_flip(
		&user_claims.user,
		body.batch.as_deref(),
		&body.ids,
		State::Open,
		State::Accepted,
		true,
	);
	if rows.is_empty() {
		return Err((StatusCode::NOT_FOUND, "Nothing open matches that.".into()));
	}
	log_node("lanli_proposals", [0, rows.len() as u64, 0, 0, 0]);
	tx_resource.send("proposals".into()).ok();
	Ok(Json(json!({
		"ids": rows.iter().map(|p| p.id.clone()).collect::<Vec<_>>(),
		"count": rows.len(),
		"ops": ops_for(&rows),
	})))
}

/// `POST /proposals/dismiss` — a state flip, nothing else. The judgment
/// stays cached; the same thing is never re-proposed. A batch dismiss
/// covers every open row of the cause, tail included — the human said no
/// to the whole idea.
pub async fn proposals_dismiss(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	Json(body): Json<ProposalAction>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let rows = db.write().unwrap().proposal_flip(
		&user_claims.user,
		body.batch.as_deref(),
		&body.ids,
		State::Open,
		State::Dismissed,
		false,
	);
	if rows.is_empty() {
		return Err((StatusCode::NOT_FOUND, "Nothing open matches that.".into()));
	}
	log_node("lanli_proposals", [0, 0, rows.len() as u64, 0, 0]);
	tx_resource.send("proposals".into()).ok();
	Ok(Json(json!({ "count": rows.len() })))
}

/// `POST /proposals/undone` — the caller ran media's undo and the files
/// are back; the rows flip so the librarian remembers it was wrong and
/// never re-proposes it.
pub async fn proposals_undone(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	Json(body): Json<ProposalAction>,
) -> Result<Json<Value>, (StatusCode, String)> {
	let rows = db.write().unwrap().proposal_flip(
		&user_claims.user,
		body.batch.as_deref(),
		&body.ids,
		State::Accepted,
		State::Undone,
		false,
	);
	if rows.is_empty() {
		return Err((
			StatusCode::NOT_FOUND,
			"Nothing accepted matches that.".into(),
		));
	}
	log_node("lanli_proposals", [0, 0, 0, rows.len() as u64, 0]);
	tx_resource.send("proposals".into()).ok();
	Ok(Json(json!({ "count": rows.len() })))
}
