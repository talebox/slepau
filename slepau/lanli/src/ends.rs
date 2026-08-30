//! lanli's HTTP endpoints — almost none, on purpose: the views live on
//! the socket (`crate::socket`), and lanli serves listings, never bytes.

use axum::{Extension, Json, response::IntoResponse};
use common::utils::LockedAtomic;

use crate::db::{DB, DBStats};

/// `GET /stats` — the two tables' sizes and the last sweep's account.
/// Logged-in, like media's.
pub async fn stats(Extension(db): Extension<LockedAtomic<DB>>) -> impl IntoResponse {
	Json(DBStats::from(&*db.read().unwrap()))
}
