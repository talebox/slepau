//! A note that keeps forking gets a name.
//!
//! A concurrent edit never merges: it lands beside the original as a copy its
//! writer owns ([`crate::db::conflict`]), and every one of those forks writes a
//! `chunk_conflict` row. One fork is a race — the copy is the point — but forty
//! rows for one id say the same thing forty times: that note is not converging,
//! and somebody should look at it. Nothing else says so. The per-member inbox
//! (`crate::ends::conflicts_get`) is scoped to its caller and says nothing about
//! a note nobody has open, and `slepau/vreji/src/safety.rs::Conflicts` counts the
//! fork rows all-time, which is caretaker telemetry and not a call to action.
//!
//! So the threshold crossing is said **once**, in the log, as a node record of
//! its own — `chunk_unhealable`, the id and the count
//! (`common/src/vreji.rs`'s node-record table) — which is the shape chunk
//! already uses for a fact about its own data ([`crate::db::def::say_cut`]'s
//! `chunk_cycle_cut`).
//!
//! "Once" is the log's job and not this process's: [`common::vreji::node_said`]
//! asks the box's own rows before speaking, so a box that restarts into the
//! same fight finds its last life's row and stays quiet. A counter in RAM
//! would say it again every boot — once per life is not once.

use std::{collections::BTreeMap, sync::Mutex};

use common::{utils::MutexRecover, vreji};
use log::warn;

/// The record this speaks under (`common/src/vreji.rs`'s node-record table).
pub const UNHEALABLE: &str = "chunk_unhealable";

/// How many conflict copies one note takes before the box says so out loud.
///
/// Five: one or two is a race between two people editing the same note, which
/// is what the copy is for; five copies of one note inside one life is a client
/// or a habit that will not stop. The box this rule was written from forked one
/// id 14 times in 27 s, and its 86 refusals reached nobody.
const SAY_AFTER: u32 = 5;

/// Copies counted per note, this life — what the *last* life saw is in the log
/// ([`vreji::node_said`]), which is the one that can answer for it.
static FORKS: Mutex<BTreeMap<u64, u32>> = Mutex::new(BTreeMap::new());

/// Counts one more conflict copy of `id`, and names the note once it crosses
/// [`SAY_AFTER`].
///
/// A count of one per life is all this holds: the record carries what the box
/// had counted when it spoke, never a running total across lives, because a
/// total would mean reading the whole `chunk_conflict` key on a write path.
/// The *fact* is the row's existence, and the log keeps that honest.
pub fn forked(id: u64) {
	let count = {
		let mut forks = FORKS.mlock();
		let count = forks.entry(id).or_insert(0);
		*count += 1;
		*count
	};
	if count != SAY_AFTER {
		return;
	}
	if vreji::node_said(UNHEALABLE, id) {
		return;
	}
	warn!("'{id}' has forked {count} times; recording it as unhealable.");
	// (id, copies counted, —, —, —)
	vreji::log_node(UNHEALABLE, [id, count.into(), 0, 0, 0]);
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The rows this box has said about `id` — the log is the memory the rule
	/// is written on, so a test reads it rather than the counter.
	fn said(id: u64) -> Vec<[u64; 5]> {
		common::test_env::node_logged_since(UNHEALABLE, 0)
			.into_iter()
			.filter(|v| v[0] == id)
			.collect()
	}

	/// **One fork is a race; five is a finding.** Under the threshold the
	/// ledger's own fork rows are the whole record; at it the log gets one row
	/// carrying the id and the count, and the sixth fork — and the fiftieth —
	/// add nothing to it.
	#[test]
	fn a_note_that_keeps_forking_is_named_once() {
		let since = common::test_env::own_home_since();
		for _ in 0..(SAY_AFTER - 1) {
			forked(4242);
		}
		assert!(
			said(4242).is_empty(),
			"under the threshold: nothing to say yet"
		);

		forked(4242);
		let rows = common::test_env::node_logged_since(UNHEALABLE, since);
		assert_eq!(rows.len(), 1, "one distinct record");
		assert_eq!(rows[0][0], 4242, "the note");
		assert_eq!(
			rows[0][1],
			u64::from(SAY_AFTER),
			"and what this box counted"
		);

		for _ in 0..(SAY_AFTER * 3) {
			forked(4242);
		}
		assert_eq!(said(4242).len(), 1, "never a second row for one note");

		// Another note is its own fact, not this one's.
		for _ in 0..SAY_AFTER {
			forked(77);
		}
		assert_eq!(said(77).len(), 1);
	}

	/// **A boot that finds the log already said it says nothing.** The counter
	/// starts empty every life; the row is what makes the *fact* once, so a
	/// restart into the same fight cannot repeat it. A note whose row never
	/// landed is said again rather than swallowed.
	#[test]
	fn a_restart_does_not_say_it_twice() {
		common::test_env::own_home();
		for _ in 0..SAY_AFTER {
			forked(5150);
		}
		assert!(vreji::node_said(UNHEALABLE, 5150), "the first life said it");

		// A boot forgets the counter — clearing it here is what a restart is —
		// and the log is what answers for the life before this one.
		FORKS.mlock().clear();
		for _ in 0..SAY_AFTER {
			forked(5150);
		}
		assert_eq!(said(5150).len(), 1, "the second life adds nothing");
	}
}
