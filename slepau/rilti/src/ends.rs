//! rilti's one door (`docs/rilti.md`, slice 1).
//!
//! `POST /shelf` is the whole surface: the audio rows a caller read from
//! kurji in, the shelf out. It keeps nothing, asks no other service and holds
//! no state — which is why it is answered by a pure function, and why the door
//! is a body and a call.

use axum::Json;

use crate::shelf::{Album, Row};

/// `POST /shelf` — the shelf over the rows the caller handed in.
///
/// Only the grouping is here; the fold is [`crate::shelf::shelf`]. The
/// router's `auth_required` is the fence: rilti holds no corpus to scope an
/// answer against — kurji scoped the rows — so the one thing this door must
/// know is that somebody signed in asked, and a guest never reaches the body.
pub async fn shelf(Json(rows): Json<Vec<Row>>) -> Json<Vec<Album>> {
	Json(crate::shelf::shelf(rows))
}
