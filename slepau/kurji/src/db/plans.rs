//! The plan a run announced beside its id (`docs/ingest_status.md` §5,
//! phase 1): how many files and bytes its caller set out to send — kept
//! **with the run**, one entry per run id, written once.
//!
//! **Nothing here is progress.** The files, bytes and crossing a card
//! draws are derived from the records on every read
//! ([`DB::facts_mine_page`]); this map holds only the *denominator* the
//! box can never derive, because only the caller knew it. An entry is
//! the two numbers and the wall clock they rode in on, which is the
//! prune's clock and nothing else's.
//!
//! **The callers that can say announce it the same way.** The daemon's
//! CLI stamps every call of its run (`client/src/batch.rs`), and the
//! browser's own drop stamps every file of its batch
//! (`web/common/stores/media.ts`); both reach this map through
//! `crate::ingest::note_plan`. A mount's write-through, a single-file
//! `post` and any caller that cannot say announce nothing at all.
//!
//! **Where it lives.** The box keeps a run nowhere but `arrival.batch`
//! on its records — there is no run table, and minting one for two
//! optional numbers would be a table, a row type, an import count and a
//! migration for the smallest fact in the feature. The spine's config
//! keyspace already holds exactly this shape of small, whole-restated
//! state (`views`, `public_sources`): one key, one JSON map, rewritten
//! on the rare write and mirrored in memory for the run view's read
//! pass. Not a file, not a sidecar, not a cache — the spine is the truth
//! on disk and [`DB::run_plans`] is its hot mirror, loaded at boot like
//! the views.
//!
//! **Written once.** A plan rides *every* call its run makes (the client
//! stamps it wherever the caller knows it), so a door sees it again and
//! again; the first sight wins, and a later number — a re-stated plan, a
//! second caller's — never moves it. A caller that cannot say sends
//! nothing, and an old client's calls carry no such header at all: both
//! leave the map alone, and the run row omits its plan fields. The room
//! draws counts "so far" then, never a zero denominator.

use std::collections::HashMap;

use axum::http::HeaderMap;
use common::utils::get_secs;
use serde::{Deserialize, Serialize};

use super::{DB, facts_mine::RUN_WINDOW_SECS};

/// The two headers a plan rides on, beside [`super::Arrival::batch_of`]'s
/// `X-Batch` — spelled as the client sends them.
const X_BATCH_FILES: &str = "x-batch-files";
const X_BATCH_BYTES: &str = "x-batch-bytes";

/// How long a plan entry is kept. The run view keeps runs whose newest
/// record is younger than one window ([`RUN_WINDOW_SECS`]); the plan rode
/// in on the run's first call, so two windows cover a run that took a
/// whole one to walk and a card that stayed for it. Past that an entry is
/// forgotten by the next write — a box cannot accumulate a plan per run
/// it ever saw, and a watcher's minute-runs stay a bounded map.
const KEEP_SECS: u64 = RUN_WINDOW_SECS * 2;

/// One run's announced plan (`docs/ingest_status.md` §5's `plan_files` /
/// `plan_bytes`), each number absent when the caller could not say it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct RunPlan {
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub files: Option<u64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub bytes: Option<u64>,
	/// When the plan first rode in, seconds since epoch — [`KEEP_SECS`]'s
	/// prune clock, never a fact the run view reads.
	#[serde(default)]
	pub at: u64,
}

/// Every plan the box holds, by run id. The on-disk shape is one
/// `BTreeMap` under the spine's `K_INGEST_PLANS` key (`db::spine`), the
/// same whole-restated courtesy as the views; this hot mirror is hashed
/// like the rest of the in-memory indexes.
pub type Plans = HashMap<String, RunPlan>;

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
	/// Keeps a run's plan — **once**. The first call of a run that carries
	/// the numbers wins; every later call of the same run finds the entry
	/// and writes nothing, in memory or on the spine.
	///
	/// The prune rides the write, which is the only thing that can grow
	/// the map: entries older than [`KEEP_SECS`] go, so a box that has
	/// been ingesting for years holds a window's worth and no history.
	/// The spine write is one whole-map config row — small, rare (one per
	/// run, not one per request) and durable. A failed write is logged
	/// and the in-memory entry stays: the plan is a denominator, and a
	/// restart losing it falls back to counts, never to a lie.
	pub(crate) fn note_run_plan(
		&mut self,
		run: &str,
		files: Option<u64>,
		bytes: Option<u64>,
	) {
		if self.run_plans.contains_key(run) {
			return;
		}
		let now = get_secs();
		self
			.run_plans
			.retain(|_, plan| now.saturating_sub(plan.at) < KEEP_SECS);
		self.run_plans.insert(run.to_owned(), RunPlan {
			files,
			bytes,
			at: now,
		});
		let Some(spine) = &self.spine else { return };
		if let Err(e) = spine.config_put(super::spine::K_INGEST_PLANS, &self.run_plans) {
			log::error!("Couldn't keep {run}'s plan on the spine: {e}");
		}
	}

	/// The plan a run announced, when one did — the run view's
	/// denominator, and the doors' tests' window onto the map. `None` is a
	/// run whose caller could not say (or an old client, which never
	/// could).
	#[cfg(test)]
	pub(crate) fn run_plan(&self, run: &str) -> Option<&RunPlan> { self.run_plans.get(run) }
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
		db.run_plans.insert("ingest_old_dead".into(), RunPlan {
			files: Some(9),
			bytes: Some(90),
			at: now.saturating_sub(KEEP_SECS + 1),
		});
		db.run_plans.insert("ingest_old_edge".into(), RunPlan {
			files: Some(8),
			bytes: Some(80),
			at: now.saturating_sub(KEEP_SECS - 60),
		});

		db.note_run_plan("ingest_t1_x9", Some(3), Some(30));
		assert_eq!(
			db.run_plan("ingest_t1_x9"),
			Some(&RunPlan {
				files: Some(3),
				bytes: Some(30),
				at: now,
			})
		);
		db.note_run_plan("ingest_t1_x9", Some(99), Some(990));
		assert_eq!(
			db.run_plan("ingest_t1_x9").unwrap().files,
			Some(3),
			"written once: a later number never moves the first"
		);

		assert!(
			db.run_plan("ingest_old_dead").is_none(),
			"the write pruned what aged out"
		);
		assert!(
			db.run_plan("ingest_old_edge").is_some(),
			"…and kept what is still inside the window"
		);

		// Half a plan is still a plan: the number the caller could say
		db.note_run_plan("ingest_t1_y7", None, Some(4096));
		let plan = db.run_plan("ingest_t1_y7").unwrap();
		assert_eq!((plan.files, plan.bytes), (None, Some(4096)));
	}
}
