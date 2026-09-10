//! The notes door's one write the journal has no verb for.
//!
//! Everything a note *is* — its value, its title, its parents — moves
//! through [`crate::journal`]: a write lands on disk first and drains when
//! there is a wire, which is the whole shape of this client. Deleting a
//! note is the exception. There is no journal verb for it, so it leaves
//! over HTTP the way the app's own delete button does, against the same
//! door.
//!
//! It lives here because of the law the rest of this crate is built on:
//! **anything that speaks a wire shape lives in `client/`.** The mount's
//! syncer used to hold the endpoint, the body and the reading of what came
//! back — the last place outside this crate that spelled a request. When
//! the core grows a journal verb for a delete, this module is the one
//! place that changes.

use crate::{
	batch::weather,
	conn::{Config, delete_json},
};

/// Where the true delete lands — the same door the app's own delete
/// button knocks on.
const CHUNKS: &str = "/chunk/chunks";

/// What the node did with a delete.
#[derive(Debug, PartialEq, Eq)]
pub enum Deleted {
	/// They're gone.
	Gone,
	/// Nobody answered, or nobody could yet — the same carve-out every
	/// other write gets. The caller keeps the delete and asks again later.
	Later(String),
	/// The node's final no, in its own words: the notes stand, and a
	/// resync is what shows that.
	Kept(String),
}

/// **Deletes notes by id.** `dacru rm` at the mount root is what asks.
pub async fn delete_notes(cfg: &Config, token: Option<&str>, ids: &[&str]) -> Deleted {
	let body = serde_json::to_string(ids).unwrap_or_default();
	match delete_json(cfg, CHUNKS, token, &body).await {
		Ok((status, reason)) => read_delete(status, reason),
		Err(reason) => Deleted::Later(reason),
	}
}

/// What a status means for a delete: 2xx is done, [`weather`] keeps it,
/// and anything else is an answer that won't change on a retry.
fn read_delete(status: u16, reason: String) -> Deleted {
	match status {
		200..300 => Deleted::Gone,
		s if weather(s) => Deleted::Later(reason),
		_ => Deleted::Kept(reason),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The delete reads a status the way every other write does — one
	/// taxonomy, [`weather`]'s, so "nobody answered" keeps the delete and a
	/// final no lets it go. It was the fourth hand-written copy of that
	/// carve-out; the three before it had already drifted.
	#[test]
	fn a_delete_reads_a_status_the_way_every_other_write_does() {
		let why = || "because".to_string();
		assert_eq!(read_delete(200, why()), Deleted::Gone);
		assert_eq!(read_delete(204, why()), Deleted::Gone);
		for waits in [401, 408, 429, 500, 502, 503] {
			assert_eq!(
				read_delete(waits, why()),
				Deleted::Later("because".into()),
				"{waits} is weather"
			);
		}
		for final_no in [400, 403, 404, 409, 413] {
			assert_eq!(
				read_delete(final_no, why()),
				Deleted::Kept("because".into()),
				"{final_no} won't change on a retry"
			);
		}
	}
}
