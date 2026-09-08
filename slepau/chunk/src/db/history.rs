//! Note history — the retention window behind undo (docs/dacru.md,
//! "History — the log holds the move").
//!
//! Every version of a value passes through one door, [`DB::set_chunk`],
//! and the op-log already carries each post-state whole. What the log
//! can't promise is *reach*: it trims behind checkpoints, so a note edited
//! once a season would have no yesterday. This is the window that does
//! promise it — per note, the last [`KEEP`] records it used to be, none
//! older than [`WINDOW_SECS`]. A delete is one more superseding: the
//! record it took goes in as the newest step, which is what makes a
//! deleted note a trash entry rather than a hole.
//!
//! [`KEEP`] counts **sittings, not saves**. The editor autosaves every
//! half second of typing, and a step per save would spend a note's whole
//! month on one paragraph — so one person's run of writes folds into the
//! step it started from ([`History::supersede`], [`FOLD_SECS`]). Reach is
//! the point of this file, and reach is what counting keystrokes cost.
//!
//! Bounded on purpose — a log that grows forever is a box lying about its
//! size. Both knobs trim on the way in, so a ring is never wider than the
//! last write left it, and [`History::sweep`] walks the whole map at boot
//! and on every delete, which is the only time the trash grows.
//!
//! Persisted as one row per note in the spine's `history` table and inside
//! [`DBData`] at checkpoint time; the op-log carries no history ops of its
//! own, because history is a fold of the ops already there —
//! [`DBData::apply`] runs the same [`History::supersede`]/[`History::delete`]
//! the writer ran, so a pool head folds back to the writer's history too.
//!
//! [`DBData`]: super::def::DBData
//! [`DBData::apply`]: super::def::DBData::apply

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use super::{
	DBMap,
	chunk::{Chunk, ChunkId},
	dbchunk::DBChunk,
};

/// Steps back kept per note.
pub const KEEP: usize = 32;
/// How far back a step may reach: thirty days.
pub const WINDOW_SECS: u64 = 30 * 24 * 3600;
/// How long one person's saves keep counting as the same sitting. Five
/// minutes: long enough that thinking mid-note doesn't split a step,
/// short enough that coming back after lunch starts a new one.
pub const FOLD_SECS: u64 = 5 * 60;

/// One step back: the record a write replaced, and the write that did it.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Step {
	/// When it was replaced — the superseding record's `modified`, or the
	/// delete's clock.
	pub at: u64,
	/// Who replaced it.
	pub by: String,
	/// The record as it was, whole — the value to restore, and the owner and
	/// `created` a restore keeps.
	pub was: Chunk,
}

/// One note's ring, oldest first. Also the spine's `history` row shape.
pub type HistoryRow = VecDeque<Step>;

/// What a listing says about one step — the socket's `chunks/<id>/history`
/// and `views/trash`, and HTTP's `/history/<id>` and `/trash`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct StepView {
	pub id: ChunkId,
	/// Steps back from now: `0` is the newest — what `undo` restores.
	pub n: usize,
	pub at: u64,
	pub by: String,
	/// When this version was written.
	pub modified: u64,
	/// Its line-1 title, when it had one.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub title: Option<String>,
	pub bytes: usize,
}

impl StepView {
	pub fn new(n: usize, step: &Step) -> Self {
		Self {
			id: step.was.id,
			n,
			at: step.at,
			by: step.by.clone(),
			modified: step.was.modified,
			title: DBChunk::from(step.was.clone()).get_prop("title"),
			bytes: step.was.value.len(),
		}
	}
}

/// Last [`KEEP`] steps per note, none older than [`WINDOW_SECS`].
#[derive(Serialize, Deserialize, Default, Debug, Clone)]
#[serde(transparent)]
pub struct History(DBMap<ChunkId, HistoryRow>);

impl History {
	pub fn is_empty(&self) -> bool { self.0.is_empty() }

	/// A write replaced `was` with `now`. A save that changed nothing is not
	/// a step — there is nothing to walk back to. `true` when the row moved.
	///
	/// **A run of saves by one person is one step, not one per save.** The
	/// editor autosaves every half second of typing, so a paragraph is a
	/// dozen writes; counted one apiece they would fill [`KEEP`] in half a
	/// minute and push a note's whole month off the back of the ring. What
	/// a human means by a step back is the version before they started, so
	/// a save that lands within [`FOLD_SECS`] of the same person's last one
	/// folds into it: the step keeps the value the run began from and only
	/// its `at` — when the run last touched it — moves.
	///
	/// Somebody else's write is never folded into: `by` is a name on the
	/// step, and two people's edits are two acts however close together.
	///
	/// Neither is a **return** — a write that puts back a version this note
	/// already keeps a step for, which is what [`DB::restore_chunk`] does.
	/// A return has to be its own step or you could never leave it again:
	/// folded, an undo would swallow itself into the run it was undoing and
	/// there would be no way back to what you undid. Deciding it off the
	/// ring rather than off a flag is what keeps a replay honest — the same
	/// folds happen when a pool head is walked back into a db, because
	/// nothing about them is known only to the writer.
	///
	/// [`DB::restore_chunk`]: super::DB::restore_chunk
	pub(crate) fn supersede(&mut self, was: Chunk, now: &Chunk, by: &str) -> bool {
		if was.value == now.value {
			return false;
		}
		let at = now.modified;
		if let Some(ring) = self.0.get_mut(&was.id)
			&& ring
				.back()
				.is_some_and(|s| s.by == by && at.saturating_sub(s.at) <= FOLD_SECS)
			&& !ring.iter().any(|s| s.was.value == now.value)
		{
			// The step already holds the version this run started from; only
			// when the run last touched it moves.
			ring.back_mut().expect("checked just above").at = at;
			trim(ring, at);
			return true;
		}
		self.push(was, at, by);
		true
	}

	/// A delete took `was`: the newest step of a note that no longer exists,
	/// which is what a trash entry is.
	pub(crate) fn delete(&mut self, was: Chunk, at: u64, by: &str) {
		self.push(was, at, by);
	}

	fn push(&mut self, was: Chunk, at: u64, by: &str) {
		let ring = self.0.entry(was.id).or_default();
		ring.push_back(Step {
			at,
			by: by.to_owned(),
			was,
		});
		trim(ring, at);
	}

	/// One note's steps, newest first.
	pub fn steps(&self, id: ChunkId) -> impl Iterator<Item = &Step> {
		self
			.0
			.get(&id)
			.into_iter()
			.flat_map(|ring| ring.iter().rev())
	}

	/// Every note with a ring, for the trash walk.
	pub(crate) fn ids(&self) -> impl Iterator<Item = ChunkId> + '_ {
		self.0.keys().copied()
	}

	/// One note's row, post-state — what a write-through commit restates.
	pub(crate) fn row(&self, id: ChunkId) -> Option<&HistoryRow> { self.0.get(&id) }
	/// Every row, for the spine's import/export.
	pub(crate) fn rows(&self) -> &DBMap<ChunkId, HistoryRow> { &self.0 }
	/// One row, whole, back out of the spine's `history` table.
	pub(crate) fn set_row(&mut self, id: ChunkId, row: HistoryRow) {
		if row.is_empty() {
			self.0.remove(&id);
		} else {
			self.0.insert(id, row);
		}
	}

	/// Drops what the window no longer covers, everywhere. Returns the ids
	/// whose rows changed, so the caller can restate (or drop) them.
	pub(crate) fn sweep(&mut self, now: u64) -> Vec<ChunkId> {
		let mut touched = vec![];
		self.0.retain(|id, ring| {
			let before = ring.len();
			trim(ring, now);
			if ring.len() != before {
				touched.push(*id);
			}
			!ring.is_empty()
		});
		touched
	}
}

/// The two knobs, applied: never more than [`KEEP`], never older than the
/// window behind `now`.
fn trim(ring: &mut HistoryRow, now: u64) {
	let floor = now.saturating_sub(WINDOW_SECS);
	while ring.len() > KEEP || ring.front().is_some_and(|s| s.at < floor) {
		ring.pop_front();
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn record(id: &str, value: &str, modified: u64) -> Chunk {
		Chunk {
			id: id.parse().unwrap(),
			value: value.into(),
			owner: "john".into(),
			created: 1,
			modified,
		}
	}

	#[test]
	fn a_changed_value_is_a_step_and_an_unchanged_one_is_not() {
		let mut h = History::default();
		let v1 = record("lusab_babad", "# Notes\none", 10);
		let v2 = record("lusab_babad", "# Notes\ntwo", 20);
		assert!(h.supersede(v1.clone(), &v2, "john"));
		// The same text saved again: nothing to walk back to
		assert!(!h.supersede(
			v2.clone(),
			&record("lusab_babad", "# Notes\ntwo", 30),
			"john"
		));
		let steps: Vec<_> = h.steps(v1.id).collect();
		assert_eq!(steps.len(), 1);
		assert_eq!(steps[0].was.value, "# Notes\none");
		assert_eq!(
			steps[0].at, 20,
			"stamped with the superseding write's clock"
		);
		assert_eq!(steps[0].by, "john");
	}

	/// Sittings, not saves — so each write here is its own, a good hour
	/// after the last (see the fold below for what a run does instead).
	#[test]
	fn steps_come_newest_first_and_the_ring_forgets_the_oldest() {
		let mut h = History::default();
		let id: ChunkId = "lusab_babad".parse().unwrap();
		let sitting = |i: u64| (i + 1) * (FOLD_SECS + 1);
		for i in 0..(KEEP as u64 + 3) {
			let was = record("lusab_babad", &format!("v{i}"), sitting(i));
			let now = record("lusab_babad", &format!("v{}", i + 1), sitting(i + 1));
			h.supersede(was, &now, "john");
		}
		let steps: Vec<_> = h.steps(id).map(|s| s.was.value.clone()).collect();
		assert_eq!(steps.len(), KEEP);
		assert_eq!(steps[0], format!("v{}", KEEP + 2), "newest first");
		assert_eq!(steps[KEEP - 1], "v3", "v0..v2 fell off the back");
	}

	/// **The one that pays for the whole file.** A minute of typing used to
	/// be a minute of steps, which at [`KEEP`] meant a note's month of
	/// history went off the back of the ring in half a minute of one
	/// paragraph. A run is one step now, and it is the version the run
	/// started from — what "undo" means to the person who typed it.
	#[test]
	fn a_run_of_saves_is_one_step_back_to_where_it_started() {
		let mut h = History::default();
		let id: ChunkId = "lusab_babad".parse().unwrap();
		let mut value = "# Notes\nbefore the sitting".to_string();
		// Sixty saves, a second apart — the editor's autosave, roughly.
		for i in 1..=60u64 {
			let next = format!("# Notes\ntyping {i}");
			assert!(h.supersede(
				record("lusab_babad", &value, i - 1),
				&record("lusab_babad", &next, i),
				"john"
			));
			value = next;
		}
		let steps: Vec<_> = h.steps(id).collect();
		assert_eq!(steps.len(), 1, "one sitting, one step");
		assert_eq!(steps[0].was.value, "# Notes\nbefore the sitting");
		assert_eq!(steps[0].at, 60, "stamped when the run last touched it");
	}

	#[test]
	fn a_new_sitting_and_another_persons_write_are_their_own_steps() {
		let mut h = History::default();
		let id: ChunkId = "lusab_babad".parse().unwrap();
		h.supersede(
			record("lusab_babad", "one", 0),
			&record("lusab_babad", "two", 1),
			"john",
		);
		// Nina, a second later: a different name is a different act
		h.supersede(
			record("lusab_babad", "two", 1),
			&record("lusab_babad", "three", 2),
			"nina",
		);
		// John again, past the window: a new sitting
		h.supersede(
			record("lusab_babad", "three", 2),
			&record("lusab_babad", "four", FOLD_SECS + 3),
			"john",
		);
		let steps: Vec<_> = h
			.steps(id)
			.map(|s| (s.was.value.clone(), s.by.clone()))
			.collect();
		assert_eq!(steps, vec![
			("three".to_string(), "john".to_string()),
			("two".to_string(), "nina".to_string()),
			("one".to_string(), "john".to_string()),
		]);
	}

	/// The fold must never swallow an undo: a write that puts back a version
	/// the ring already holds is a return, and a return is its own step, so
	/// there is always a way back out of it.
	#[test]
	fn a_return_to_a_kept_version_is_its_own_step_so_undo_can_be_undone() {
		let mut h = History::default();
		let id: ChunkId = "lusab_babad".parse().unwrap();
		// A sitting: two saves a second apart, folded into one step back
		h.supersede(
			record("lusab_babad", "one", 0),
			&record("lusab_babad", "two", 1),
			"john",
		);
		h.supersede(
			record("lusab_babad", "two", 1),
			&record("lusab_babad", "three", 2),
			"john",
		);
		assert_eq!(h.steps(id).count(), 1, "the sitting is one step");

		// Undo, in the same breath: back to "one", and the step it leaves is
		// "three" — the thing to come back to
		assert!(h.supersede(
			record("lusab_babad", "three", 2),
			&record("lusab_babad", "one", 3),
			"john"
		));
		let steps: Vec<_> = h.steps(id).map(|s| s.was.value.clone()).collect();
		assert_eq!(steps, vec!["three".to_string(), "one".to_string()]);

		// …and undoing the undo lands back where we were
		assert!(h.supersede(
			record("lusab_babad", "one", 3),
			&record("lusab_babad", "three", 4),
			"john"
		));
		assert_eq!(
			h.steps(id).next().map(|s| s.was.value.clone()),
			Some("one".to_string()),
			"the newest step is the version the redo left"
		);
	}

	/// A delete is always its own step, however close it lands to the
	/// typing before it — that step is the trash entry.
	#[test]
	fn a_delete_is_never_folded_into_the_typing_before_it() {
		let mut h = History::default();
		let id: ChunkId = "lusab_babad".parse().unwrap();
		h.supersede(
			record("lusab_babad", "one", 0),
			&record("lusab_babad", "two", 1),
			"john",
		);
		h.delete(record("lusab_babad", "two", 1), 2, "john");
		assert_eq!(h.steps(id).count(), 2);
	}

	#[test]
	fn the_window_is_thirty_days_and_a_sweep_says_what_it_touched() {
		let mut h = History::default();
		let old = record("lusab_babad", "old", 1);
		h.supersede(old, &record("lusab_babad", "newer", 100), "john");
		let gone = record("dabab_babab", "gone", 1);
		h.delete(gone, 200, "nina");
		// Well inside the window: nothing moves
		assert!(h.sweep(WINDOW_SECS).is_empty());
		// One second past the edit's window: only that ring goes, and the
		// sweep names it
		let touched = h.sweep(100 + WINDOW_SECS + 1);
		assert_eq!(touched, vec!["lusab_babad".parse().unwrap()]);
		assert_eq!(h.steps("lusab_babad".parse().unwrap()).count(), 0);
		assert_eq!(
			h.steps("dabab_babab".parse().unwrap()).count(),
			1,
			"the trash entry stays"
		);
		// Past the delete's window too: the trash lets go
		let touched = h.sweep(200 + WINDOW_SECS + 1);
		assert_eq!(touched, vec!["dabab_babab".parse().unwrap()]);
		assert!(h.is_empty(), "an emptied ring leaves no row behind");
	}

	#[test]
	fn a_step_view_reads_the_title_off_the_old_value() {
		let step = Step {
			at: 5,
			by: "john".into(),
			was: record("lusab_babad", "# Packing list\ntent", 3),
		};
		let view = StepView::new(0, &step);
		assert_eq!(view.title.as_deref(), Some("Packing list"));
		assert_eq!(view.bytes, "# Packing list\ntent".len());
		assert_eq!(view.modified, 3);
		assert_eq!(view.at, 5);
	}
}
