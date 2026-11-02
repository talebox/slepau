//! The run's own state, keyed by `(owner, run)`
//! (`docs/ingest_status.md` §5): the plan its caller announced, when the
//! box last heard from it, the end it announced, the receipt its tail
//! left, and the member's own word that the card was **shown** — **one
//! entry per owner and run id**, written whole on the rare write and
//! mirrored in memory for the run view's read pass. The owner is
//! the authenticated caller, never anything the id itself says: an
//! `X-Batch` is whoever sent it, so two accounts walking the same id are
//! two runs and can never stamp, re-open or end each other's.
//!
//! **Nothing here is progress.** The files, bytes and crossing a card
//! draws are derived from the records on every read ([`DB::runs_page`]);
//! the plan is the *denominator* the box can never derive, because only
//! the caller knew it. An entry is the two numbers and the wall clocks
//! they rode in on.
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
//! under (`K_INGEST_PLANS`); the entries have outgrown it. The one field
//! that must survive a crash on its own — the receipt — does not ride the
//! map at all: it gets a key of its own, written the moment it lands
//! ([`DB::note_run_receipt`], `db::spine`'s `K_RUN_RECEIPT`), and the
//! loader merges it back. The map is bounded twice over: age ([`KEEP_SECS`])
//! and count ([`MAX_RUN_STATES`]).
//!
//! **Written once, heard from every time.** A plan rides *every* call its
//! run makes (the client stamps it wherever the caller knows it), so a
//! door sees it again and again; the first sight wins, and a later
//! number — a re-stated plan, a second caller's — never moves it. The
//! same first-sight rule does not hold for the clocks: `seen` moves on
//! every call, `ended` is stamped by the end door and cleared by the
//! next call (the last word wins — a run that speaks again is live
//! again), a receipt is written when its tree leg lands, on its own
//! durable key, and `shown` is written by the card's acknowledgement and
//! never moves again ([`DB::note_run_shown`]).

use std::collections::BTreeMap;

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

/// The most runs' state the box holds at once, across every owner. The age
/// reap ([`KEEP_SECS`]) alone is not a bound: a caller can mint fresh run ids
/// as fast as it can make calls, and the entries pile up until their clock
/// ages out. So every persist that leaves more than this many evicts down to
/// it — oldest first by the same clock the reap reads (`at`, widened by
/// `seen`), equal clocks broken by `(owner, run)` ascending — so a spray of
/// fresh ids costs a bounded map and a bounded blob, and two boxes (or two
/// runs of one test) evict exactly the same entries. Age and count together
/// are the rule; this is the count half.
pub(crate) const MAX_RUN_STATES: usize = 512;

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
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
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
	/// The server clock when **this member's own screen** said the run's card
	/// was shown ([`DB::note_run_shown`]), seconds since epoch — absent until
	/// one does, and never moved after (the first word wins). The one stamp
	/// the *reader* writes: an end announces once, on every device, because
	/// this is the box's record of it and not the page's memory.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub shown: Option<u64>,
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

/// Every run's state the box holds, **keyed by its owner first and its id
/// second** — `(owner, run)`, never the id alone.
///
/// A run id is the caller's own `X-Batch`: minted by whoever sends it, and
/// nothing in the string says whose it is. Keyed by id alone, any logged-in
/// account could stamp, re-open, re-plan or end another account's run by
/// naming it — every door here only checks "logged in". Keyed by the
/// authenticated owner first, an id means something only to the person who
/// minted it: two accounts may walk the *same* id at once and never see each
/// other's entry.
///
/// **The on-disk shape is this nested map** — one `BTreeMap` under the
/// spine's `K_INGEST_PLANS` key (`db::spine`), restated whole on the rare
/// write like the views. It also **reads the legacy flat** `{run: state}`
/// shape an older box wrote: those entries land under the sentinel owner
/// `""` (the empty string — never a real account name, because every caller
/// is authenticated), where they stay readable but **unmatchable**: no
/// caller is `""`, and the run view looks up `(owner, run)`, so an old id can
/// no longer stamp anything. The normal age and count rules ([`KEEP_SECS`],
/// [`MAX_RUN_STATES`]) reap them like any other entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunStates(BTreeMap<String, BTreeMap<String, RunState>>);

impl Serialize for RunStates {
	fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
		self.0.serialize(s)
	}
}

impl<'de> Deserialize<'de> for RunStates {
	fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
		#[derive(Deserialize)]
		#[serde(untagged)]
		enum Wire {
			/// What this build writes: `{owner: {run: state}}`.
			ByOwner(BTreeMap<String, BTreeMap<String, RunState>>),
			/// What an older build wrote: `{run: state}`, unowned.
			Flat(BTreeMap<String, RunState>),
		}
		Ok(match Wire::deserialize(d)? {
			Wire::ByOwner(by_owner) => RunStates(by_owner),
			// Readable, unclaimable — see the type's own doc.
			Wire::Flat(flat) => RunStates(BTreeMap::from([(String::new(), flat)])),
		})
	}
}

impl RunStates {
	/// One owner's run, when the box holds it.
	pub fn get(&self, owner: &str, run: &str) -> Option<&RunState> {
		self.0.get(owner)?.get(run)
	}

	/// One owner's run, mutably, when the box holds it.
	pub fn get_mut(&mut self, owner: &str, run: &str) -> Option<&mut RunState> {
		self.0.get_mut(owner)?.get_mut(run)
	}

	/// One owner's run, created empty when absent — the write side's entry
	/// point (the standard `Entry` API cannot nest owners, and every caller
	/// here wants the insert).
	pub fn entry(&mut self, owner: &str, run: &str) -> &mut RunState {
		self
			.0
			.entry(owner.to_owned())
			.or_default()
			.entry(run.to_owned())
			.or_default()
	}

	/// One owner's run, written whole.
	pub fn insert(&mut self, owner: &str, run: &str, state: RunState) -> Option<RunState> {
		self
			.0
			.entry(owner.to_owned())
			.or_default()
			.insert(run.to_owned(), state)
	}

	/// Keeps the entries `keep` says yes to, dropping an owner's map with its
	/// last entry.
	pub fn retain(&mut self, mut keep: impl FnMut(&str, &str, &RunState) -> bool) {
		self.0.retain(|owner, runs| {
			runs.retain(|run, state| keep(owner, run, state));
			!runs.is_empty()
		});
	}

	/// Drops what the box may not keep — the age reap ([`KEEP_SECS`], the
	/// clock `at` widened by `seen`) and then, past `max` entries, the least
	/// recently heard-from first (equal clocks drop the lexicographically
	/// smaller `(owner, run)` first, so the same state evicts the same
	/// entries everywhere). Answers every dropped entry with its owner and
	/// id, so the caller can take its durable receipt key down with it.
	pub fn reap(&mut self, now: u64, max: usize) -> Vec<(String, String, RunState)> {
		let mut dropped: Vec<(String, String, RunState)> = Vec::new();
		self.retain(|owner, run, state| {
			if now.saturating_sub(state.at.max(state.seen)) < KEEP_SECS {
				return true;
			}
			dropped.push((owner.to_owned(), run.to_owned(), state.clone()));
			false
		});
		let overflow = self.len().saturating_sub(max);
		if overflow > 0 {
			// Least recently heard-from first, ties by key ascending — the
			// first `overflow` entries are the ones that go.
			let mut clocked: Vec<(u64, String, String)> = self
				.0
				.iter()
				.flat_map(|(owner, runs)| {
					runs.iter().map(move |(run, state)| {
						(state.at.max(state.seen), owner.clone(), run.clone())
					})
				})
				.collect();
			clocked.sort_by(|a, b| {
				a.0
					.cmp(&b.0)
					.then_with(|| a.1.cmp(&b.1))
					.then_with(|| a.2.cmp(&b.2))
			});
			for (_, owner, run) in clocked.into_iter().take(overflow) {
				let Some(state) = self.0.get_mut(&owner).and_then(|r| r.remove(&run)) else {
					continue;
				};
				if self.0.get(&owner).is_some_and(BTreeMap::is_empty) {
					self.0.remove(&owner);
				}
				dropped.push((owner, run, state));
			}
		}
		dropped
	}

	/// How many runs, across every owner.
	pub fn len(&self) -> usize { self.0.values().map(BTreeMap::len).sum() }

	pub fn is_empty(&self) -> bool { self.0.values().all(BTreeMap::is_empty) }
}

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
		owner: &str,
		run: &str,
		files: Option<u64>,
		bytes: Option<u64>,
	) {
		let now = get_secs();
		let fresh = self.run_states.get(owner, run).is_none();
		let reopened = self
			.run_states
			.get(owner, run)
			.is_some_and(|s| s.ended.is_some());
		let plan_kept = {
			let entry = self.run_states.entry(owner, run);
			if fresh {
				entry.at = now;
			}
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

	/// The member's own screen says it showed this run's card
	/// (`docs/ingest_status.md` §4): stamps `shown` with the server clock —
	/// **first word wins** — and answers it. The reader's half of the run's
	/// state, and the only write in this file a person's glance makes.
	///
	/// **It is not a call of the run.** `seen` stays where the run's own doors
	/// left it and `ended` is not cleared: looking at a card is not the run
	/// speaking, and a finished run must not be kept looking live by its own
	/// notice. The same rule has a second half — the stamp must move nothing
	/// the card's diff reads (`web/apps/kurji/ingest.js`'s `MOVED`) — or the
	/// acknowledgement would re-card the very run it quieted, on every ask,
	/// forever.
	///
	/// Idempotent, and safe to lose: a lost ack costs one more card, never a
	/// run.
	pub(crate) fn note_run_shown(&mut self, owner: &str, run: &str) -> u64 {
		let now = get_secs();
		let fresh = self.run_states.get(owner, run).is_none();
		let stamped = self
			.run_states
			.get(owner, run)
			.is_some_and(|s| s.shown.is_some());
		let shown = {
			let entry = self.run_states.entry(owner, run);
			if fresh {
				entry.at = now;
			}
			*entry.shown.get_or_insert(now)
		};
		let due = now.saturating_sub(self.run_states_flushed) >= SEEN_FLUSH_SECS;
		// Written at once when it is new: the whole point is that it survives
		// the page that said it.
		if fresh || !stamped || due {
			self.persist_run_states(now);
		}
		shown
	}

	/// The caller said the run was done: stamps `ended` with the server
	/// clock and answers it. **Idempotent** — a duplicate end is a no-op on
	/// the state (only `seen` moves, because the call is still a call). A
	/// later call of the run re-opens it ([`DB::note_run_call`]).
	pub(crate) fn note_run_end(&mut self, owner: &str, run: &str) -> u64 {
		let now = get_secs();
		let fresh = self.run_states.get(owner, run).is_none();
		let stamped = self
			.run_states
			.get(owner, run)
			.is_some_and(|s| s.ended.is_some());
		{
			let entry = self.run_states.entry(owner, run);
			if fresh {
				entry.at = now;
			}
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
	/// could say.
	///
	/// **Written at once, on its own key** ([`super::spine::receipt_key`]),
	/// never through the whole-map blob the other fields ride: a crash must
	/// not be able to outrun the one end that has to survive it, and the map
	/// blob is debounced. The write's outcome is the caller's to answer — a
	/// receipt whose key didn't land is not `done`, however durable its
	/// bytes are.
	pub(crate) fn note_run_receipt(
		&mut self,
		owner: &str,
		run: &str,
		receipt: Receipt,
	) -> Result<(), String> {
		let now = get_secs();
		let fresh = self.run_states.get(owner, run).is_none();
		{
			let entry = self.run_states.entry(owner, run);
			if fresh {
				entry.at = now;
			}
			entry.seen = now;
			entry.receipt = Some(receipt.clone());
		}
		self.reap_run_states(now);
		let Some(spine) = &self.spine else {
			return Ok(());
		};
		let stored = super::spine::StoredReceipt {
			owner: owner.to_owned(),
			run: run.to_owned(),
			receipt,
		};
		spine
			.config_put(&super::spine::receipt_key(owner, run), &stored)
			.map_err(|e| {
				log::error!("Couldn't keep the receipt for '{owner}/{run}': {e}");
				e
			})
	}

	/// Writes the map whole to the spine and forgets what has aged out or
	/// overflowed ([`RunStates::reap`]). A failure is logged and the mirror
	/// stays: a lost plan falls back to counts, a lost `seen` to the records'
	/// own clock — the absent-safe side, never a lie. The flush mark moves
	/// only on a write that landed, so a failure is retried by the next call
	/// rather than read as done.
	fn persist_run_states(&mut self, now: u64) {
		self.reap_run_states(now);
		let Some(spine) = &self.spine else { return };
		match spine.config_put(super::spine::K_INGEST_PLANS, &self.run_states) {
			Ok(()) => self.run_states_flushed = now,
			Err(e) => log::error!("Couldn't keep the runs' state on the spine: {e}"),
		}
	}

	/// [`RunStates::reap`], and every dropped entry's durable receipt key
	/// with it — a key left behind would merge its run back on the next
	/// boot, resurrecting what the box just forgot.
	fn reap_run_states(&mut self, now: u64) {
		for (owner, run, state) in self.run_states.reap(now, MAX_RUN_STATES) {
			if state.receipt.is_none() {
				continue;
			}
			let Some(spine) = &self.spine else { continue };
			if let Err(e) = spine.config_del(&[&super::spine::receipt_key(&owner, &run)]) {
				log::error!("Couldn't take the receipt of '{owner}/{run}' down with it: {e}");
			}
		}
	}

	/// The entry a run's id keys, when the box holds one — the doors' tests'
	/// window onto the map, and the shape [`verdict`] reads. `None` is a
	/// run the box has records of but never heard a call from.
	#[cfg(test)]
	pub(crate) fn run_state(&self, owner: &str, run: &str) -> Option<&RunState> {
		self.run_states.get(owner, run)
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
		db.run_states.insert("anna", "ingest_old_dead", RunState {
			files: Some(9),
			bytes: Some(90),
			at: now.saturating_sub(KEEP_SECS + 1),
			seen: now.saturating_sub(KEEP_SECS + 1),
			..Default::default()
		});
		db.run_states.insert("anna", "ingest_old_edge", RunState {
			files: Some(8),
			bytes: Some(80),
			at: now.saturating_sub(KEEP_SECS - 60),
			seen: now.saturating_sub(KEEP_SECS - 60),
			..Default::default()
		});

		db.note_run_call("anna", "ingest_t1_x9", Some(3), Some(30));
		let state = db.run_state("anna", "ingest_t1_x9").unwrap();
		assert_eq!((state.files, state.bytes), (Some(3), Some(30)));
		assert_eq!(state.seen, now, "the call moves the box's own clock");
		assert_eq!(state.ended, None);

		db.note_run_call("anna", "ingest_t1_x9", Some(99), Some(990));
		let state = db.run_state("anna", "ingest_t1_x9").unwrap();
		assert_eq!(
			(state.files, state.bytes),
			(Some(3), Some(30)),
			"written once: a later number never moves the first"
		);

		assert!(
			db.run_state("anna", "ingest_old_dead").is_none(),
			"the write pruned what aged out"
		);
		assert!(
			db.run_state("anna", "ingest_old_edge").is_some(),
			"…and kept what is still inside the window"
		);

		// Half a plan is still a plan: the number the caller could say, and
		// a call with no numbers keeps the entry alive without inventing one
		db.note_run_call("anna", "ingest_t1_y7", None, Some(4096));
		let state = db.run_state("anna", "ingest_t1_y7").unwrap();
		assert_eq!((state.files, state.bytes), (None, Some(4096)));
		db.note_run_call("anna", "ingest_t1_y7", None, None);
		let state = db.run_state("anna", "ingest_t1_y7").unwrap();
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
		db.note_run_call("anna", run, Some(3), Some(30));
		let ended = db.note_run_end("anna", run);
		assert_eq!(db.run_state("anna", run).unwrap().ended, Some(ended));
		let again = db.note_run_end("anna", run);
		assert!(
			again >= ended,
			"the second call still answers the clock it saw"
		);
		assert_eq!(
			db.run_state("anna", run).unwrap().ended,
			Some(ended),
			"a duplicate end is a no-op on the state"
		);
		assert_eq!(
			db.run_state("anna", run).unwrap().seen,
			again,
			"…but the run was heard from all the same"
		);

		// A run that speaks again is live again — and its plan stays where
		// the first sight put it
		db.note_run_call("anna", run, Some(9), Some(90));
		let state = db.run_state("anna", run).unwrap();
		assert_eq!(state.ended, None, "the later call cleared the end");
		assert_eq!((state.files, state.bytes), (Some(3), Some(30)));
	}

	/// The member's own word that the card was shown (`docs/ingest_status.md`
	/// §4): stamped once — the first sight wins, whatever a second device says
	/// later — and **not a call of the run**: the lease's clock and the end stay
	/// where the run's own doors left them, because a glance is not the run
	/// speaking (a `seen` that moved would also re-card the run it just
	/// quieted, on every ask).
	#[test]
	fn a_shown_stamp_is_written_once_and_is_not_a_call_of_the_run() {
		let mut db = DB::default();
		let run = "ingest_t1_shown01";
		db.note_run_call("anna", run, Some(3), Some(30));
		let ended = db.note_run_end("anna", run);
		let heard = db.run_state("anna", run).unwrap().seen;

		let shown = db.note_run_shown("anna", run);
		assert!(shown >= ended, "stamped on the box's own clock");
		let state = db.run_state("anna", run).unwrap().clone();
		assert_eq!(state.shown, Some(shown));
		assert_eq!(state.seen, heard, "a glance is not the run speaking");
		assert_eq!(state.ended, Some(ended), "…and it does not re-open the run");

		// The second device (or the next visit) finds the stamp and leaves it
		let again = db.note_run_shown("anna", run);
		assert!(again >= shown);
		assert_eq!(
			db.run_state("anna", run).unwrap().shown,
			Some(shown),
			"first word wins: shown once, never again"
		);

		// Per member, never per id: the same run id under another owner is
		// another person's card, and nobody has shown them anything
		db.note_run_call("bob", run, None, None);
		assert_eq!(db.run_state("bob", run).unwrap().shown, None);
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
		db.note_run_call("anna", run, Some(1240), Some(184));
		let seen = db.run_state("anna", run).unwrap().seen;
		let quiet = DEFAULT_RUN_QUIET_SECS;

		// No end ever arrived: the lease is the only clock there is
		assert_eq!(
			verdict(db.run_state("anna", run), seen + quiet, 3, seen, quiet),
			Verdict::Live,
			"still inside the window, still live"
		);
		assert_eq!(
			verdict(db.run_state("anna", run), seen + quiet + 1, 3, seen, quiet),
			Verdict::Stopped,
			"one second past it, the box stops hearing from it"
		);

		// The caller finally says it: the same counts, a word that arrived
		// late is still the right word
		db.note_run_end("anna", run);
		assert_eq!(
			verdict(db.run_state("anna", run), seen + quiet + 1, 3, seen, quiet),
			Verdict::Sent
		);

		// …and a run that speaks again is live again, at once
		db.note_run_call("anna", run, None, None);
		let back = db.run_state("anna", run).unwrap();
		assert_eq!(back.ended, None);
		assert_eq!(
			verdict(db.run_state("anna", run), back.seen, 3, seen, quiet),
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
		db.note_run_call("anna", run, Some(1078), Some(1_000_000));
		db.note_run_receipt("anna", run, Receipt {
			host: "anna-laptop".into(),
			path: "hosts/anna-laptop/.receipts/run_a.txt".into(),
			hash: "ab".repeat(32),
			size: 111,
			at: get_secs(),
		})
		.unwrap();
		let state = db.run_state("anna", run).unwrap();
		assert_eq!(state.receipt.as_ref().unwrap().size, 111);
		assert_eq!(state.seen, state.receipt.as_ref().unwrap().at);
		let quiet = DEFAULT_RUN_QUIET_SECS;
		// Whatever the clocks say, the receipt is the verdict
		assert_eq!(
			verdict(
				db.run_state("anna", run),
				state.seen + 10 * quiet,
				3,
				0,
				quiet
			),
			Verdict::Done
		);
	}

	/// **An id means something only to its owner.** `X-Batch` is the
	/// caller's own mint, and nothing in the string says whose it is — so
	/// the state must be keyed by the authenticated owner *and* the id, or
	/// any logged-in account can stamp, re-open, re-plan or end another
	/// account's run by naming it (the doors only check "logged in"; the
	/// end door's own doc says guessing one would stamp somebody else's).
	/// Two accounts walking the *same* id never see each other's entry.
	#[test]
	fn two_owners_runs_do_not_collide() {
		let mut db = DB::default();
		let run = "ingest_t1_shared01";
		let (anna, bob) = ("anna", "bob");

		db.note_run_call(anna, run, Some(9), Some(90));
		db.note_run_call(bob, run, Some(3), Some(30));
		assert_eq!(
			db.run_state(anna, run).unwrap().files,
			Some(9),
			"anna's plan is hers"
		);
		assert_eq!(
			db.run_state(bob, run).unwrap().files,
			Some(3),
			"bob's plan is his — the same id, a different run"
		);

		// The end is per owner too: anna's end does not ride bob's run, and
		// bob's next call cannot re-open anna's
		let ended = db.note_run_end(anna, run);
		db.note_run_call(bob, run, None, None);
		assert_eq!(
			db.run_state(anna, run).unwrap().ended,
			Some(ended),
			"bob's call did not re-open anna's run"
		);
		let bob_ended = db.note_run_end(bob, run);
		assert_eq!(db.run_state(bob, run).unwrap().ended, Some(bob_ended));
		assert_eq!(
			db.run_state(anna, run).unwrap().ended,
			Some(ended),
			"bob's end did not restamp anna's"
		);
	}

	/// **A receipt survives the crash its own key outruns.** The map blob is
	/// written whole on the debounce; the receipt's key is written the moment
	/// it lands, so a crash between the two leaves the map stale and the key
	/// the only record — and an entry the stale map doesn't hold at all is
	/// rebuilt from the key. The crash is simulated the only way a unit test
	/// can: the whole-map blob is taken away after the receipt landed.
	#[test]
	fn a_receipt_survives_a_crash() {
		let dir = crate::db::fixture::tmp("plans", "receipt_survives_a_crash");
		let receipt = Receipt {
			host: "anna-laptop".into(),
			path: "hosts/anna-laptop/.receipts/run_a.txt".into(),
			hash: "ab".repeat(32),
			size: 111,
			at: get_secs(),
		};
		{
			let mut db = DB::default();
			crate::db::fixture::adopt_signed(&mut db, crate::db::fixture::spine_at(&dir));
			db.note_run_call("anna", "ingest_t1_crash01", Some(3), Some(30));
			db.note_run_receipt("anna", "ingest_t1_crash01", receipt.clone())
				.expect("the receipt's own key takes the write");
			// The crash: the map blob never carried the receipt's entry.
			db.spine()
				.unwrap()
				.config_del(&[crate::db::spine::K_INGEST_PLANS])
				.unwrap();
		}
		let restarted = crate::db::spine::load(crate::db::fixture::spine_at(&dir));
		let state = restarted
			.run_state("anna", "ingest_t1_crash01")
			.expect("the receipt's key rebuilt the entry");
		assert_eq!(
			state.receipt.as_ref(),
			Some(&receipt),
			"the rich end survived the crash"
		);
	}

	/// **The map is bounded by count as well as by age.** A caller — or a
	/// buggy client minting a fresh `X-Batch` per file — can name fresh runs
	/// faster than two windows age out, and an unbounded map is a whole-map
	/// rewrite that grows with it. `MAX_RUN_STATES` is the count half; the
	/// least recently heard-from go first, equal clocks by key ascending.
	#[test]
	fn the_run_state_is_bounded() {
		let now = get_secs();
		let mut db = DB::default();
		for i in 0..MAX_RUN_STATES as u64 * 2 {
			let clock = now - (MAX_RUN_STATES as u64 * 2 - i);
			db.run_states
				.insert("anna", &format!("run_{i:05}"), RunState {
					at: clock,
					seen: clock,
					..Default::default()
				});
		}
		db.persist_run_states(now);
		assert_eq!(db.run_states.len(), MAX_RUN_STATES, "the cap holds");
		assert!(
			db.run_state("anna", "run_00000").is_none(),
			"the oldest went"
		);
		assert!(
			db.run_state("anna", "run_01023").is_some(),
			"the newest stayed"
		);

		// A spray of real calls is bounded too: every fresh id buys a write,
		// and every write reaps.
		let mut db = DB::default();
		for i in 0..MAX_RUN_STATES * 2 {
			db.note_run_call("anna", &format!("call_{i:05}"), Some(1), Some(1));
		}
		assert!(
			db.run_states.len() <= MAX_RUN_STATES,
			"fresh ids alone can't grow it past the cap"
		);
		assert!(db.run_state("anna", "call_00000").is_none());
		assert!(db.run_state("anna", "call_01023").is_some());
	}

	/// **An old id-only entry reads, but no caller can match it.** The flat
	/// `{run: state}` a build before owners wrote lands under the sentinel
	/// owner `""`: readable (nothing is dropped on the way in) and
	/// unclaimable (no authenticated caller is `""`), so an old `X-Batch`
	/// can no longer stamp, re-open or end anything. It ages out like any
	/// other entry.
	#[test]
	fn a_legacy_flat_map_reads_as_unowned() {
		let states: RunStates = serde_json::from_str(
			r#"{"ingest_old": {"files": 9, "bytes": 90, "at": 1, "seen": 2}}"#,
		)
		.expect("an owner-blind build's blob still reads");
		assert_eq!(states.get("", "ingest_old").unwrap().files, Some(9));
		assert!(
			states.get("anna", "ingest_old").is_none(),
			"the old id is nobody's"
		);
		// …and this build's nested shape reads back the same
		let back: RunStates =
			serde_json::from_str(&serde_json::to_string(&states).unwrap()).unwrap();
		assert_eq!(back.get("", "ingest_old").unwrap().files, Some(9));
	}
}
