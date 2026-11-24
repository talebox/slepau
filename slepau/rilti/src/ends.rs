//! rilti's doors (`docs/rilti.md`, slices 1–4).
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
//!
//! `POST /rilti/playlist` is **a playlist change becoming a fact** (slice 4):
//! one shape for create, rename, reorder and delete, authored by the session
//! and committed durably. `GET /rilti/playlists` is the fold on read: one list
//! per id, the winning change whole and newest first (LWW by `(counter,
//! author, op_id)`, Q1).

use auth::UserClaims;
use axum::{Extension, Json, extract::State, http::StatusCode};
use serde::Serialize;

use crate::{
	play::{History, Op, Play, Stamped},
	playlist::{Change, Listed},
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
) -> Result<Json<Answer>, (StatusCode, String)> {
	// **The body's own ceilings first**: albums and tracks per album size the
	// ranker's work directly, so a body past either is refused in a sentence,
	// not ranked. This is the door `paged_query` is at kurji's
	// (`slepau/kurji/src/socket.rs`), spelled for rilti's ask.
	suggest::check(&ask.albums).map_err(|why| (StatusCode::PAYLOAD_TOO_LARGE, why))?;
	let history = spine::history(&state.spine, &user.user);
	let playlists = spine::playlists(&state.spine);
	let albums = ask.albums;
	// **The rank is arithmetic over caller-sized input, so it runs off the
	// runtime worker**: a big ask cannot yield, and `TimeoutLayer` cannot
	// interrupt a blocking poll — one worker would stay pinned and every
	// other door behind it would wait.
	let answer = tokio::task::spawn_blocking(move || {
		suggest::suggest(
			ask.now,
			ask.tz_offset,
			&history,
			&playlists,
			&albums,
			ask.seed,
			ask.limit,
		)
	})
	.await
	.map_err(|_| {
		(
			StatusCode::INTERNAL_SERVER_ERROR,
			"The ranker didn't finish.".to_string(),
		)
	})?;
	Ok(Json(answer))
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

/// `POST /playlist` — one change to one playlist lands as a fact
/// (`docs/rilti.md` §1, slice 4).
///
/// The body is §1's one shape: `{id, name, tracks, at, deleted?}`. The
/// **author is the session**, never the body — the winning change's author is
/// whose hand wrote the list, and a caller can never forge another member's.
/// A create, a rename, a reorder and a delete are the same write; the verb is
/// the difference between two bodies. The commit is durable before the ack
/// (`docs/persistence.md`, "the ack is the contract").
///
/// **No ownership fence here, on purpose**: `write = "member"` is the record's
/// answer, and LWW names the hand that won. A playlist is a family list, not
/// a document behind a lock.
pub async fn playlist(
	Extension(user): Extension<UserClaims>,
	State(state): State<AppState>,
	Json(change): Json<Change>,
) -> Result<Json<Change>, (StatusCode, String)> {
	if change.id.is_empty() {
		return Err((
			StatusCode::BAD_REQUEST,
			"A playlist change needs the list it is about.".into(),
		));
	}
	if change.at == 0 {
		return Err((
			StatusCode::BAD_REQUEST,
			"A playlist change needs the second it was made — `at` is the hand's own.".into(),
		));
	}
	if change.name.trim().is_empty() && !change.deleted {
		return Err((
			StatusCode::BAD_REQUEST,
			"A playlist needs a name (only a delete may leave it empty).".into(),
		));
	}
	let op = Op::Playlist(change.clone());
	let stamped = state.spine.stamp(&user.user, vec![op], Stamped::new);
	state
		.spine
		.try_commit(Rows, stamped, &user.user, true)
		.map_err(|why| (StatusCode::SERVICE_UNAVAILABLE, why))?;
	Ok(Json(change))
}

/// The `GET /playlists` answer: the folded lists, newest first.
#[derive(Serialize)]
pub struct Lists {
	pub playlists: Vec<Listed>,
}

/// `GET /playlists` — the family's playlists, folded on read.
///
/// A fold, not a stored view: one winner per id (LWW by `(counter, author,
/// op_id)`), the loser's change gone, and the same order on every box.
/// Not scoped to the asker: a playlist is a shared list, and each row names
/// the hand whose change won.
pub async fn playlists(
	Extension(_user): Extension<UserClaims>,
	State(state): State<AppState>,
) -> Json<Lists> {
	Json(Lists {
		playlists: spine::playlists(&state.spine),
	})
}
