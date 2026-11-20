//! rilti's doors (`docs/rilti.md`, slices 1–3).
//!
//! `POST /rilti/shelf` is the shelf: the audio rows a caller read from kurji
//! in, the albums out — a pure grouping, nothing stored.
//!
//! `POST /rilti/played` is **the playing becoming a fact**: one play, authored
//! by the person the session names, committed durably to this box's spine
//! before the door answers. `GET /rilti/history` is that log folded on read,
//! scoped to the asker — no stored view.
//!
//! `POST /rilti/suggest` is **what's next**: the shelf's albums ranked over the
//! asker's own history (`crate::rank`), each with the sentence the screen
//! prints. A read expressed as a POST because it carries the shelf's body.

use auth::UserClaims;
use axum::{Extension, Json, extract::State, http::StatusCode};

use crate::{
	play::{History, Op, Play, Stamped},
	serve::AppState,
	spine::{self, Rows},
	suggest::{self, Answer},
};

/// `POST /shelf` — the shelf over the rows the caller handed in.
///
/// Only the grouping is here; the fold is [`crate::shelf::shelf`]. The
/// router's `auth_required` is the fence: rilti holds no corpus to scope an
/// answer against — kurji scoped the rows — so the one thing this door must
/// know is that somebody signed in asked, and a guest never reaches the body.
pub async fn shelf(
	Json(rows): Json<Vec<crate::shelf::Row>>,
) -> Json<Vec<crate::shelf::Album>> {
	Json(crate::shelf::shelf(rows))
}

/// `POST /played` — a play lands as a fact (`docs/rilti.md` §1).
///
/// The body is §1's one shape: `{id, at, heard_ms, ended}`. The **author is
/// the session**, never the body — ownership is the fact's author, and a
/// member's plays can never fold into another's. The commit is durable before
/// the ack (`docs/persistence.md`, "the ack is the contract").
pub async fn played(
	Extension(user): Extension<UserClaims>,
	State(state): State<AppState>,
	Json(play): Json<Play>,
) -> Result<Json<Play>, (StatusCode, String)> {
	if play.id.is_empty() {
		return Err((
			StatusCode::BAD_REQUEST,
			"A play needs the record it is about.".into(),
		));
	}
	if play.at == 0 {
		return Err((
			StatusCode::BAD_REQUEST,
			"A play needs the second it started — `at` is the listener's own.".into(),
		));
	}
	let op = Op::Played {
		id: play.id.clone(),
		at: play.at,
		heard_ms: play.heard_ms,
		ended: play.ended,
	};
	let stamped = state.spine.stamp(&user.user, vec![op], Stamped::new);
	state
		.spine
		.try_commit(Rows, stamped, &user.user, true)
		.map_err(|why| (StatusCode::SERVICE_UNAVAILABLE, why))?;
	Ok(Json(play))
}

/// `POST /suggest` — the albums, ranked, each with its reason (`docs/rilti.md`
/// §3).
///
/// A read, not a fact: nothing is stored, and the history is **the asker's
/// own** — folded by the door from the fact's author, never handed in. The
/// body carries what only the device knows: its clock (`now`), what it is
/// playing, and how many picks it wants.
pub async fn suggest(
	Extension(user): Extension<UserClaims>,
	State(state): State<AppState>,
	Json(ask): Json<suggest::Ask>,
) -> Json<Answer> {
	let history = spine::history(&state.spine, &user.user);
	Json(suggest::suggest(
		ask.now,
		&history,
		&ask.albums,
		ask.seed,
		ask.limit,
	))
}

/// `GET /history` — the asker's own listening, folded on read.
///
/// A fold, not a stored view: the log is the state ([`crate::spine`]), so
/// every ask is a pure function of the facts and two boxes answer the same
/// plays in the same order whatever order they arrived in.
pub async fn history(
	Extension(user): Extension<UserClaims>,
	State(state): State<AppState>,
) -> Json<History> {
	Json(spine::history(&state.spine, &user.user))
}
