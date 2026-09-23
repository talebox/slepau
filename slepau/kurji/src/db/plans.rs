//! The run's own state, keyed by its id (`docs/ingest_status.md` §5): the
//! plan its caller announced, when the box last heard from it, the end it
//! announced, and the receipt its tail left — **one entry per run id**,
//! written whole on the rare write and mirrored in memory for the run
//! view's read pass.
//!
//! **Nothing here is progress.** The files, bytes and crossing a card
//! draws are derived from the records on every read
//! ([`DB::facts_mine_page`]); the plan is the *denominator* the box can
//! never derive, because only the caller knew it. An entry is the two
//! numbers and the wall clocks they rode in on.
//!
//! **A run is a lease, and the end is a cheap accelerator.** The box
//! hears from a run on every door call that carries its `X-Batch`
//! ([`DB::note_run_call`] — the four `ingest/*` doors, the drop door and
//! the end door, which is every door a run has), so `seen` alone says a
//! run is live. `ended` ([`DB::note_run_end`]) is the caller *saying* it
//! was done, and `receipt` ([`DB::note_run_receipt`]) is the rich end
//! dacru's tail leaves on the node — the only artefact that carries what
//! was skipped and why. A run whose end never arrived is not lost: its
//! lease ages past [`quiet_secs`] and [`verdict`] calls it `stopped`,
//! which is the same verdict every finished-but-silent run gets. A lost
//! end costs time, never truth.
//!
//! **The callers that can say announce it the same way.** The daemon's
//! CLI stamps every call of its run (`client/src/batch.rs`), the
//! browser's own drop stamps every file of its batch
//! (`web/common/stores/media.ts`), and both reach this map through
//! `crate::ingest::note_run`. A mount's write-through, a single-file
//! `post` and any caller that cannot say announce nothing at all.
//!
//! **Where it lives.** The box keeps a run nowhere but `arrival.batch`
//! on its records — there is no run table, and minting one for a
//! handful of optional facts would be a table, a row type, an import
//! count and a migration for the smallest feature here. The spine's
//! config keyspace already holds exactly this shape of small,
//! whole-restated state (`views`, `public_sources`): one key, one JSON
//! map, rewritten on the rare write and mirrored in memory for the run
//! view's read pass. Not a file, not a sidecar, not a cache — the spine
//! is the truth on disk and [`DB::run_states`] is its hot mirror, loaded
//! at boot like the views. The key keeps the name the plan map landed
//! under (`K_INGEST_PLANS`); the entries have outgrown it.
//!
//! **Written once, heard from every time.** A plan rides *every* call its
//! run makes (the client stamps it wherever the caller knows it), so a
//! door sees it again and again; the first sight wins, and a later
//! number — a re-stated plan, a second caller's — never moves it. The
//! same first-sight rule does not hold for the clocks: `seen` moves on
//! every call, `ended` is stamped by the end door and cleared by the
//! next call (the last word wins — a run that speaks again is live
//! again), and a receipt is written when its tree leg lands.

use std::collections::HashMap;

use axum::http::HeaderMap;
use common::utils::get_secs;
use serde::{Deserialize, Serialize};

use super::{DB, facts_mine::RUN_WINDOW_SECS};

/// The two headers a plan rides on, beside [`super::Arrival::batch_of`]'s
/// `X-Batch` — spelled as the client sends them.
const X_BATCH_FILES: &str = "x-batch-files";
const X_BATCH_BYTES: &str = "x-batch-bytes";

/// How long a run's entry is kept. The run view keeps runs whose newest
/// record is younger than one window ([`RUN_WINDOW_SECS`]); the entry
/// rides in on the run's first call, so two windows cover a run that took
/// a whole one to walk and a card that stayed for it. Past that an entry
/// is forgotten by the next write — a box cannot accumulate a run per
/// thing it ever saw, and a watcher's minute-runs stay a bounded map.
/// The clock is the entry's own last sign of life (`at`, widened by
/// `seen`), so a run cannot be forgotten while it is still crossing.
const KEEP_SECS: u64 = RUN_WINDOW_SECS * 2;

/// How stale a persisted `seen` may be. A door call updates the mirror
/// on every call, but pays for the whole-map spine write at most this
/// often: the map is small, but a big ingest makes thousands of calls,
/// and `seen` is the one field that moves on all of them. A crash losing
/// the last minute only makes `seen` conservative — the run's own
/// records' newest stamp is the floor [`verdict`] falls back to, so the
/// worst a lost minute can do is make the lease look a minute staler
/// than it was.
pub(super) const SEEN_FLUSH_SECS: u64 = 60;

/// The quiet window `W`: no door call and no end for this long, no
/// receipt and no met plan, and a run is **stopped** — the lease has run
/// out. It must cover the worst single in-flight request a run can make,
/// because a run that is quiet is not necessarily a run that is gone:
/// one 128 MiB slice-lane body plus drain and fsync is a single call that
/// can take ~17 minutes on a slow uplink.
///
/// Twenty minutes is the shipped default (the owner's ruling,
/// 2026-09-26): the study's ≈17-minute worst call sits under it with
/// room, where the old fifteen could call a live-but-slow run `stopped`
/// and then flip it back once the word arrived. Two minutes only ever
/// covered a LAN, so a box on a slower uplink should still raise it
/// (`KURJI_RUN_QUIET_SECS`, or `RUN_QUIET_SECS`). A shorter window is
/// never a lie, only an earlier `stopped`; a later call re-opens the run
/// the moment it speaks again.
pub const DEFAULT_RUN_QUIET_SECS: u64 = 20 * 60;

/// [`DEFAULT_RUN_QUIET_SECS`] as configured — the constant unless the box
/// said otherwise, read per call like lanli's settle window
/// (`slepau/lanli/src/arrivals.rs`'s `settle_secs` precedent).
pub fn quiet_secs() -> u64 {
	crate::var("RUN_QUIET_SECS")
		.and_then(|v| v.trim().parse().ok())
		.unwrap_or(DEFAULT_RUN_QUIET_SECS)
}

/// One run's announced plan (`docs/ingest_status.md` §5's `plan_files` /
/// `plan_bytes`), each number absent when the caller could not say it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct RunState {
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub files: Option<u64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub bytes: Option<u64>,
	/// When the entry was first written, seconds since epoch — the prune
	/// clock (widened by [`RunState::seen`]), never a fact the run view
	/// reads.
	#[serde(default)]
	pub at: u64,
	/// The **server** clock at the run's last door call carrying its
	/// `X-Batch`, seconds since epoch. `0` is an entry from before the
	/// stamp, and [`verdict`] falls back to the newest record's `created`.
	#[serde(default)]
	pub seen: u64,
	/// The server clock when the caller said it was done, seconds since
	/// epoch — absent until one does, and cleared by any later call of the
	/// same run (the last word wins; a run that speaks again is live again).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub ended: Option<u64>,
	/// The receipt that landed for the run, when one did
	/// ([`DB::note_run_receipt`]) — the rich end, and the reason a run can
	/// be `done` while its records are still crossing names.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub receipt: Option<Receipt>,
}

impl Default for RunState {
	fn default() -> Self {
		Self {
			files: None,
			bytes: None,
			at: 0,
			seen: 0,
			ended: None,
			receipt: None,
		}
	}
}

/// A receipt that landed under `hosts/<host>/.receipts/…`
/// (`docs/ingest_status.md` §5, phase 3): where it sits, the blake3 of its
/// bytes, its size, and when the tree leg filed it. The card's `done` row
/// carries it so the receipt stays one click away.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
	/// The machine the receipt was journaled from, as the tree leg named it.
	pub host: String,
	/// Full tree path: `hosts/<host>/<root…>/<entry…>`.
	pub path: String,
	/// Full blake3 of the receipt's bytes, lowercase hex.
	pub hash: String,
	pub size: u64,
	/// When the tree leg filed it, seconds since epoch.
	pub at: u64,
}

/// Every run's state the box holds, by run id. The on-disk shape is one
/// `BTreeMap` under the spine's `K_INGEST_PLANS` key (`db::spine`), the
/// same whole-restated courtesy as the views; this hot mirror is hashed
/// like the rest of the in-memory indexes.
pub type RunStates = HashMap<String, RunState>;

/// The box's verdict for a run, derived per read from the state above and
/// the row's own counts — never stored, so nothing can go stale.
#[derive(Serialize, Deserialize, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
	/// Heard from inside the quiet window, no end, no receipt, plan unmet.
	#[default]
	Live,
	/// The caller said it was done, or the announced plan is met: nothing
	/// more is coming that the box can see, and no receipt says otherwise.
	Sent,
	/// A receipt landed — the rich end. A `done` row with records still
	/// crossing is the normal shape of a finished ingest: dacru files the
	/// naming leg last, and a big run leaves hundreds of unnamed records.
	Done,
	/// The lease ran out: no end, no receipt, and no door call for `W`.
	Stopped,
}

/// The verdict (`docs/ingest_status.md` §5), from the state and the row:
/// `done` if a receipt landed; else `sent` if the caller said so or the
/// announced plan is met; else `stopped` once the box has not heard from
/// the run for `quiet` seconds; else `live`.
///
/// `state` is `None` for a run the box has records of but no entry for —
/// the state map was introduced late, or the run predates it — and then
/// the newest record's own `created` (`last`) is the only clock there is,
/// exactly as `seen`'s fallback is. `crossing` is deliberately not a
/// parameter: a count of unnamed records is never a gate, and a `done`
/// run with hundreds of them is a normal run, not a broken one.
pub fn verdict(
	state: Option<&RunState>,
	now: u64,
	files: u64,
	last: u64,
	quiet: u64,
) -> Verdict {
	if let Some(state) = state {
		if state.receipt.is_some() {
			return Verdict::Done;
		}
		if state.ended.is_some() {
			return Verdict::Sent;
		}
		if state.files.is_some_and(|plan| files >= plan) {
			return Verdict::Sent;
		}
		let seen = if state.seen > 0 { state.seen } else { last };
		return if now.saturating_sub(seen) > quiet {
			Verdict::Stopped
		} else {
			Verdict::Live
		};
	}
	if now.saturating_sub(last) > quiet {
		Verdict::Stopped
	} else {
		Verdict::Live
	}
}

/// What a door's plan headers said, each number `None` unless the caller
/// sent a usable one: digits only (a `+`, a sign, a fraction or padding
/// is not a number a caller meant), inside `u64`, and **non-zero** — a
/// zero plan is not a plan, and a bar with a zero denominator would draw
/// as done, the one lie this pass-through exists to avoid. Absent,
/// malformed and huge all read the same: the caller could not say, and
/// the run row omits.
pub fn plan_of(headers: &HeaderMap) -> (Option<u64>, Option<u64>) {
	(
		count_of(headers, X_BATCH_FILES),
		count_of(headers, X_BATCH_BYTES),
	)
}

/// One plan header, parsed the careful way [`plan_of`] documents.
fn count_of(headers: &HeaderMap, name: &str) -> Option<u64> {
	let raw = headers.get(name)?.to_str().ok()?;
	if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
		return None;
	}
	raw.parse::<u64>().ok().filter(|n| *n > 0)
}

impl DB {
	/// **Every door call of a run**: the box heard from it, so `seen`
	/// moves; and the plan its caller announced is kept on the first sight
	/// that carries one. A call also clears `ended` — the last word wins,
	/// and a run that speaks again is live again (a re-run re-stating a
	/// plan finds the first standing).
	///
	/// The spine write is debounced ([`SEEN_FLUSH_SECS`]); the map's own
	/// first sight, a re-opened run and the two ends below write at once.
	/// The prune rides every write, so the map can never grow with a box's
	/// history.
	pub(crate) fn note_run_call(
		&mut self,
		run: &str,
		files: Option<u64>,
		bytes: Option<u64>,
	) {
		let now = get_secs();
		let fresh = !self.run_states.contains_key(run);
		let reopened = self.run_states.get(run).is_some_and(|s| s.ended.is_some());
		let plan_kept = {
			let entry = self
				.run_states
				.entry(run.to_owned())
				.or_insert_with(|| RunState {
					at: now,
					..Default::default()
				});
			let keeps = entry.files.is_none()
				&& entry.bytes.is_none()
				&& (files.is_some() || bytes.is_some());
			if keeps {
				entry.files = files;
				entry.bytes = bytes;
			}
			entry.seen = now;
			entry.ended = None;
			keeps
		};
		let due = now.saturating_sub(self.run_states_flushed) >= SEEN_FLUSH_SECS;
		if fresh || plan_kept || reopened || due {
			self.persist_run_states(now);
		}
	}

	/// The caller said the run was done: stamps `ended` with the server
	/// clock and answers it. **Idempotent** — a duplicate end is a no-op on
	/// the state (only `seen` moves, because the call is still a call). A
	/// later call of the run re-opens it ([`DB::note_run_call`]).
	pub(crate) fn note_run_end(&mut self, run: &str) -> u64 {
		let now = get_secs();
		let fresh = !self.run_states.contains_key(run);
		let stamped = self.run_states.get(run).is_some_and(|s| s.ended.is_some());
		{
			let entry = self
				.run_states
				.entry(run.to_owned())
				.or_insert_with(|| RunState {
					at: now,
					..Default::default()
				});
			entry.seen = now;
			if !stamped {
				entry.ended = Some(now);
			}
		}
		let due = now.saturating_sub(self.run_states_flushed) >= SEEN_FLUSH_SECS;
		if fresh || !stamped || due {
			self.persist_run_states(now);
		}
		now
	}

	/// A receipt landed for the run — the `.receipts` tree leg
	/// (`crate::ingest::tree`) files it here, where the run's card can
	/// reach it. The rich end: it outranks every other word [`verdict`]
	/// could say. Written at once — a receipt is the one end that must
	/// survive a crash.
	pub(crate) fn note_run_receipt(&mut self, run: &str, receipt: Receipt) {
		let now = get_secs();
		{
			let entry = self
				.run_states
				.entry(run.to_owned())
				.or_insert_with(|| RunState {
					at: now,
					..Default::default()
				});
			entry.seen = now;
			entry.receipt = Some(receipt);
		}
		self.persist_run_states(now);
	}

	/// Writes the map whole to the spine and forgets the entries that have
	/// not been heard from for [`KEEP_SECS`]. A failure is logged and the
	/// mirror stays: a lost plan falls back to counts, a lost `seen` to the
	/// records' own clock — the absent-safe side, never a lie.
	fn persist_run_states(&mut self, now: u64) {
		self.run_states_flushed = now;
		self
			.run_states
			.retain(|_, state| now.saturating_sub(state.at.max(state.seen)) < KEEP_SECS);
		let Some(spine) = &self.spine else { return };
		if let Err(e) = spine.config_put(super::spine::K_INGEST_PLANS, &self.run_states) {
			log::error!("Couldn't keep the runs' state on the spine: {e}");
		}
	}

	/// The entry a run's id keys, when the box holds one — the doors' tests'
	/// window onto the map, and the shape [`verdict`] reads. `None` is a
	/// run the box has records of but never heard a call from.
	#[cfg(test)]
	pub(crate) fn run_state(&self, run: &str) -> Option<&RunState> {
		self.run_states.get(run)
	}
}

#[cfg(test)]
mod test {
	use super::*;

	fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
		let mut h = HeaderMap::new();
		for (k, v) in pairs {
			h.insert(*k, v.parse().unwrap());
		}
		h
	}

	/// A plan is two numbers, each present only when the caller said
	/// something a plan could be. An old client's call, the id alone, a
	/// word, a sign, a fraction, padding, a value past `u64` and an
	/// explicit zero all read the same: no denominator. A zero is the
	/// sharp one — it would draw the card's bar as done at t0.
	#[test]
	fn only_usable_numbers_are_a_plan() {
		assert_eq!(plan_of(&HeaderMap::new()), (None, None), "an old client");
		assert_eq!(
			plan_of(&headers(&[("x-batch", "ingest_t1_x9")])),
			(None, None),
			"the run's id alone is not a plan"
		);
		assert_eq!(
			plan_of(&headers(&[
				("x-batch-files", "3412"),
				("x-batch-bytes", "138412032000")
			])),
			(Some(3412), Some(138412032000))
		);
		for bad in ["", "many", "3.5", "+3", "-3", " 3", "3 ", "0x3"] {
			assert_eq!(
				plan_of(&headers(&[("x-batch-files", bad), ("x-batch-bytes", "8")])),
				(None, Some(8)),
				"{bad:?} is not a number"
			);
		}
		assert_eq!(
			plan_of(&headers(&[
				("x-batch-files", "99999999999999999999999"),
				("x-batch-bytes", "1")
			])),
			(None, Some(1)),
			"past u64 is not a number this box can hold"
		);
		assert_eq!(
			plan_of(&headers(&[("x-batch-files", "0"), ("x-batch-bytes", "0")])),
			(None, None),
			"a zero plan is not a plan"
		);
		// Each number stands alone: a caller that knew one and not the other
		// says the one
		assert_eq!(
			plan_of(&headers(&[("x-batch-bytes", "4096")])),
			(None, Some(4096))
		);
	}

	/// Kept once per run id and forgotten with the window. A second call
	/// with different numbers — the same run stating its plan again —
	/// never moves the first, and the next run's write drops what has
	/// aged out while keeping what is still within it.
	#[test]
	fn a_plan_is_kept_once_and_the_window_forgets_old_runs() {
		let now = get_secs();
		let mut db = DB::default();
		db.run_states.insert("ingest_old_dead".into(), RunState {
			files: Some(9),
			bytes: Some(90),
			at: now.saturating_sub(KEEP_SECS + 1),
			seen: now.saturating_sub(KEEP_SECS + 1),
			..Default::default()
		});
		db.run_states.insert("ingest_old_edge".into(), RunState {
			files: Some(8),
			bytes: Some(80),
			at: now.saturating_sub(KEEP_SECS - 60),
			seen: now.saturating_sub(KEEP_SECS - 60),
			..Default::default()
		});

		db.note_run_call("ingest_t1_x9", Some(3), Some(30));
		let state = db.run_state("ingest_t1_x9").unwrap();
		assert_eq!((state.files, state.bytes), (Some(3), Some(30)));
		assert_eq!(state.seen, now, "the call moves the box's own clock");
		assert_eq!(state.ended, None);

		db.note_run_call("ingest_t1_x9", Some(99), Some(990));
		let state = db.run_state("ingest_t1_x9").unwrap();
		assert_eq!(
			(state.files, state.bytes),
			(Some(3), Some(30)),
			"written once: a later number never moves the first"
		);

		assert!(
			db.run_state("ingest_old_dead").is_none(),
			"the write pruned what aged out"
		);
		assert!(
			db.run_state("ingest_old_edge").is_some(),
			"…and kept what is still inside the window"
		);

		// Half a plan is still a plan: the number the caller could say, and
		// a call with no numbers keeps the entry alive without inventing one
		db.note_run_call("ingest_t1_y7", None, Some(4096));
		let state = db.run_state("ingest_t1_y7").unwrap();
		assert_eq!((state.files, state.bytes), (None, Some(4096)));
		db.note_run_call("ingest_t1_y7", None, None);
		let state = db.run_state("ingest_t1_y7").unwrap();
		assert_eq!(
			(state.files, state.bytes),
			(None, Some(4096)),
			"a planless call leaves the plan alone"
		);
	}

	/// The end is idempotent, and the last word wins: a duplicate end does
	/// not move the stamp, and any later call of the run re-opens it
	/// (`docs/ingest_status.md` §5 — the lease and its accelerator).
	#[test]
	fn an_end_is_idempotent_and_a_later_call_reopens_the_run() {
		let mut db = DB::default();
		let run = "ingest_t1_ends01";
		db.note_run_call(run, Some(3), Some(30));
		let ended = db.note_run_end(run);
		assert_eq!(db.run_state(run).unwrap().ended, Some(ended));
		let again = db.note_run_end(run);
		assert!(
			again >= ended,
			"the second call still answers the clock it saw"
		);
		assert_eq!(
			db.run_state(run).unwrap().ended,
			Some(ended),
			"a duplicate end is a no-op on the state"
		);
		assert_eq!(
			db.run_state(run).unwrap().seen,
			again,
			"…but the run was heard from all the same"
		);

		// A run that speaks again is live again — and its plan stays where
		// the first sight put it
		db.note_run_call(run, Some(9), Some(90));
		let state = db.run_state(run).unwrap();
		assert_eq!(state.ended, None, "the later call cleared the end");
		assert_eq!((state.files, state.bytes), (Some(3), Some(30)));
	}

	/// The verdict, rule by rule: a receipt is `done` even with records
	/// still crossing; an end or a met plan is `sent`; the lease running
	/// out is `stopped`; a fresh `seen` is `live` however old the records
	/// are; and an entry from before `seen` existed falls back to the
	/// records' own newest stamp.
	#[test]
	fn the_verdict_reads_the_state_and_never_the_crossing_count() {
		let now = 1_790_120_000u64;
		let quiet = DEFAULT_RUN_QUIET_SECS;
		assert_eq!(
			quiet, 1200,
			"the shipped window: twenty minutes — the owner's ruling, 2026-09-26, \
			 over the study's ~17-minute worst call"
		);
		assert_eq!(
			DEFAULT_RUN_QUIET_SECS, 1200,
			"the default itself, pinned — the ruling, not the measurement, is why"
		);

		// The study's run A: 1078 records, 702 still crossing, a receipt
		let receipt = Receipt {
			host: "anna-laptop".into(),
			path: "hosts/anna-laptop/.receipts/1a2b3c.txt".into(),
			hash: "aa".repeat(32),
			size: 111,
			at: now - 41,
		};
		let done = RunState {
			seen: now.saturating_sub(RUN_WINDOW_SECS),
			receipt: Some(receipt),
			..Default::default()
		};
		assert_eq!(
			verdict(Some(&done), now, 1078, now - 86, quiet),
			Verdict::Done,
			"a receipt outranks the lease and the crossing count alike"
		);

		// An end, and a met plan, both say sent
		let ended = RunState {
			seen: now.saturating_sub(RUN_WINDOW_SECS),
			ended: Some(now - 10),
			..Default::default()
		};
		assert_eq!(
			verdict(Some(&ended), now, 12, now - 600, quiet),
			Verdict::Sent
		);
		let plan_met = RunState {
			files: Some(1240),
			bytes: Some(184),
			seen: now.saturating_sub(RUN_WINDOW_SECS),
			..Default::default()
		};
		assert_eq!(
			verdict(Some(&plan_met), now, 1240, now - 600, quiet),
			Verdict::Sent,
			"the announced whole landed: nothing more is coming"
		);
		assert_eq!(
			verdict(Some(&plan_met), now, 1239, now - 600, quiet),
			Verdict::Stopped,
			"…one short of it is a run whose lease ran out"
		);

		// The lease: a fresh seen is live however old the records are, and
		// the same state one second past the window is stopped
		let fresh = RunState {
			seen: now - 30,
			..Default::default()
		};
		assert_eq!(
			verdict(Some(&fresh), now, 3, now - 600, quiet),
			Verdict::Live,
			"a long slice crossing is live on the box's own clock"
		);
		let aged = RunState {
			seen: now - quiet - 1,
			..Default::default()
		};
		assert_eq!(
			verdict(Some(&aged), now, 3, now - 600, quiet),
			Verdict::Stopped
		);
		let edge = RunState {
			seen: now - quiet,
			..Default::default()
		};
		assert_eq!(
			verdict(Some(&edge), now, 3, now - 600, quiet),
			Verdict::Live,
			"the boundary itself is still inside the window"
		);

		// Pre-fix rows: no entry, and an entry with no seen, both fall back
		// to the newest record's own clock
		assert_eq!(
			verdict(None, now, 3, now - 30, quiet),
			Verdict::Live,
			"a run the box has records of but never heard a call from"
		);
		assert_eq!(
			verdict(None, now, 3, now - quiet - 1, quiet),
			Verdict::Stopped
		);
		let pre_fix = RunState::default();
		assert_eq!(
			verdict(Some(&pre_fix), now, 3, now - 30, quiet),
			Verdict::Live
		);
		assert_eq!(
			verdict(Some(&pre_fix), now, 3, now - quiet - 1, quiet),
			Verdict::Stopped
		);
	}

	/// The network-failure case, pinned: an end that never arrived costs
	/// time, never truth. The run reads `live` while its lease holds and
	/// `stopped` one second past the window — same counts, same plan — and
	/// a late word from it re-opens it.
	#[test]
	fn a_lost_end_converges_to_stopped_and_a_late_word_reopens_the_run() {
		let mut db = DB::default();
		let run = "ingest_t1_lost01";
		db.note_run_call(run, Some(1240), Some(184));
		let seen = db.run_state(run).unwrap().seen;
		let quiet = DEFAULT_RUN_QUIET_SECS;

		// No end ever arrived: the lease is the only clock there is
		assert_eq!(
			verdict(db.run_state(run), seen + quiet, 3, seen, quiet),
			Verdict::Live,
			"still inside the window, still live"
		);
		assert_eq!(
			verdict(db.run_state(run), seen + quiet + 1, 3, seen, quiet),
			Verdict::Stopped,
			"one second past it, the box stops hearing from it"
		);

		// The caller finally says it: the same counts, a word that arrived
		// late is still the right word
		db.note_run_end(run);
		assert_eq!(
			verdict(db.run_state(run), seen + quiet + 1, 3, seen, quiet),
			Verdict::Sent
		);

		// …and a run that speaks again is live again, at once
		db.note_run_call(run, None, None);
		let back = db.run_state(run).unwrap();
		assert_eq!(back.ended, None);
		assert_eq!(
			verdict(db.run_state(run), back.seen, 3, seen, quiet),
			Verdict::Live
		);
	}

	/// A receipt is written at once, keeps the run's own clocks, and is the
	/// one word `verdict` cannot outrank: the card's `done`, the study's run
	/// A, receipt and all.
	#[test]
	fn a_receipt_is_kept_whole_and_outranks_every_other_word() {
		let mut db = DB::default();
		let run = "ingest_t1_recpt1";
		db.note_run_call(run, Some(1078), Some(1_000_000));
		db.note_run_receipt(run, Receipt {
			host: "anna-laptop".into(),
			path: "hosts/anna-laptop/.receipts/run_a.txt".into(),
			hash: "ab".repeat(32),
			size: 111,
			at: get_secs(),
		});
		let state = db.run_state(run).unwrap();
		assert_eq!(state.receipt.as_ref().unwrap().size, 111);
		assert_eq!(state.seen, state.receipt.as_ref().unwrap().at);
		let quiet = DEFAULT_RUN_QUIET_SECS;
		// Whatever the clocks say, the receipt is the verdict
		assert_eq!(
			verdict(db.run_state(run), state.seen + 10 * quiet, 3, 0, quiet),
			Verdict::Done
		);
	}
}
