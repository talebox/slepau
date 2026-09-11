//! What people said — the tables nothing can re-derive.
//!
//! `told`, `answers` and `profile` are a person's own words; `judged` is
//! the librarian's memory of what it last asked about a group. Everything
//! else in `db/` can be thrown away and rebuilt from a sweep and a pass.
//! These cannot, which is why they are facts on the union lane (the
//! person's own words) or box-local rows the spine carries whole — and
//! why the cut that deletes the format-7 savefile names their loss
//! (`db::spine::boot`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{B3, DB};
use crate::{judge::Judged, told::Told};

impl DB {
	// ── told (the table; `crate::told` holds the doors' logic) ─────────

	pub(crate) fn told(&self) -> &BTreeMap<String, Told> { &self.told }

	/// The told table, open for writing. Every write goes through
	/// [`ToldWrite`] rather than a plain `&mut`, so the index that
	/// inverts the table can never drift from it — there is no bare
	/// handle on the map to be had.
	pub(crate) fn told_mut(&mut self) -> ToldWrite<'_> { ToldWrite { db: self } }

	/// Everything said about one content, oldest first — the rows that
	/// name it outright and the rows that cover the group it sits in,
	/// already expanded. Household-wide and **unscoped**: the asker's own
	/// ownership joins back in at the door ([`DB::told_for`]), and that
	/// join has not moved.
	///
	/// One lookup, where every caller used to walk the whole told table
	/// asking each row `covers()` — which itself walked the targeted
	/// group's members linearly, per row, per content asked about.
	pub(crate) fn told_reaching(&self, b3: &B3) -> Vec<&Told> {
		let mut rows: Vec<&Told> = self
			.told_index
			.rows(b3)
			.filter_map(|id| self.told.get(id))
			.collect();
		rows.sort_by(|a, b| a.when.cmp(&b.when).then(a.id.cmp(&b.id)));
		rows
	}

	/// Rebuilds [`ToldIndex`] — b3 → the rows that reach it, with every
	/// group target expanded through the groups **as they stand**.
	///
	/// The hooks, and there are only two: [`ToldWrite`], which is the one
	/// way the table moves, and [`DB::regroup`], because a word said
	/// about a pile covers whatever the pile holds now. A person's
	/// correction re-inverts a table of a few thousand rows — next to the
	/// whole-DB clone and serialize that already follows every told
	/// write, that is nothing.
	pub(super) fn reindex_told(&mut self) {
		let mut index: BTreeMap<B3, BTreeSet<String>> = BTreeMap::new();
		for (id, told) in &self.told {
			for b3 in &told.b3s {
				index.entry(b3.clone()).or_default().insert(id.clone());
			}
			let members = told
				.group
				.as_deref()
				.and_then(|g| self.groups.get(g))
				.map(|g| g.members.as_slice())
				.unwrap_or_default();
			for b3 in members {
				index.entry(b3.clone()).or_default().insert(id.clone());
			}
		}
		self.told_index = ToldIndex(index);
	}

	// ── the person profile (`crate::profile`) — told data, non-regenerable ──

	pub(crate) fn profile(&self) -> &BTreeMap<String, crate::profile::ProfileNote> {
		&self.profile
	}

	pub(crate) fn profile_mut(
		&mut self,
	) -> &mut BTreeMap<String, crate::profile::ProfileNote> {
		&mut self.profile
	}

	// ── groups: what was judged, what was answered ─────────────────────

	pub(crate) fn judged(&self) -> &BTreeMap<String, Judged> { &self.judged }

	/// The re-judgment memory, open for writing. Marks the shelf verdicts
	/// moved on the *ask*, not on the write: a handle out is a write as
	/// far as anything memoizing off [`DB::shelves_mark`] is concerned,
	/// and over-invalidating is the only honest side to be wrong on.
	pub(crate) fn judged_mut(&mut self) -> &mut BTreeMap<String, Judged> {
		self.shelves_mark += 1;
		&mut self.judged
	}

	pub(crate) fn answers(&self) -> &BTreeMap<String, GroupAnswer> { &self.answers }

	/// A person's word on a group, open for writing — marked like
	/// [`Self::judged_mut`], on the ask.
	///
	/// Tests only: the production path writes an answer through the door
	/// that took it, never by reaching in here. Kept because seeding one
	/// straight into the map is how the re-judgment rule and the regroup
	/// migration are exercised without a socket.
	#[cfg(test)]
	pub(crate) fn answers_mut(&mut self) -> &mut BTreeMap<String, GroupAnswer> {
		self.shelves_mark += 1;
		&mut self.answers
	}
}

/// b3 → the told row ids that reach it. A told targets contents or a
/// group, and the group targets are expanded through the live groups
/// when this is built — so "what was said about this content" is one
/// lookup, not a scan of the whole table with a linear walk of a group's
/// members per row.
///
/// Derived, never persisted: [`DB::reindex_told`] rebuilds it from
/// `told` × `groups`, and names the two hooks that keep it honest.
#[derive(Default, Debug)]
pub struct ToldIndex(BTreeMap<B3, BTreeSet<String>>);

impl ToldIndex {
	/// The ids of the rows reaching one content — in id order, which is
	/// not the order a reader wants; [`DB::told_reaching`] sorts.
	pub fn rows(&self, b3: &B3) -> impl Iterator<Item = &String> {
		self.0.get(b3).into_iter().flatten()
	}

	/// How many contents anybody has said anything about.
	pub fn len(&self) -> usize { self.0.len() }

	pub fn is_empty(&self) -> bool { self.0.is_empty() }
}

/// The told table, open for writing — and the index that inverts it,
/// kept in step by construction. Each method takes the handle by value,
/// so one call is one write and the re-inversion cannot be forgotten.
pub(crate) struct ToldWrite<'a> {
	db: &'a mut DB,
}

impl<'a> ToldWrite<'a> {
	/// Lands a row — or replaces the one already under that id — and
	/// re-inverts. Answers what was there, like the map it wraps.
	pub(crate) fn insert(self, id: String, row: Told) -> Option<Told> {
		let old = self.db.told.insert(id, row);
		self.db.reindex_told();
		self.db.shelves_moved();
		old
	}

	/// Takes a row back and re-inverts.
	pub(crate) fn remove(self, id: &str) -> Option<Told> {
		let old = self.db.told.remove(id);
		self.db.reindex_told();
		self.db.shelves_moved();
		old
	}

	/// One row, to sharpen in place. Deliberately does **not** re-invert:
	/// the reader's second pass (`crate::told`'s `read_into`) writes a
	/// date, a topic and a tidier sentence, and the index is made of
	/// `b3s` and `group` alone. Anything that ever moves *those* must
	/// land through [`Self::insert`] instead.
	pub(crate) fn get_mut(self, id: &str) -> Option<&'a mut Told> {
		self.db.told.get_mut(id)
	}
}

/// Where a group's card stands with its people — the state a card
/// carries, and the memory the next judgment reads.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
#[serde(rename_all = "lowercase")]
pub enum AnswerState {
	/// A question answered — dated, named, or just told about.
	#[default]
	Answered,
	/// A yes to a guarded leave: the place is left alone from here down.
	Confirmed,
	/// The person said no to the whole idea.
	Dismissed,
	/// The librarian did it alone (a receipt), with `seqs` as the undo.
	Done,
	/// A receipt put back: the librarian remembers it was wrong.
	Undone,
	/// A receipt read and put away: off the list, its undo folded with it.
	Seen,
}

impl AnswerState {
	pub fn word(self) -> &'static str {
		match self {
			Self::Answered => "answered",
			Self::Confirmed => "left alone",
			Self::Dismissed => "dismissed",
			Self::Done => "done",
			Self::Undone => "undone",
			Self::Seen => "seen",
		}
	}
}

/// A person's (or the librarian's own) answer to one group, by group id.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct GroupAnswer {
	pub state: AnswerState,
	/// What they said, when they said something.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub text: String,
	pub by: String,
	pub when: u64,
	/// A receipt's undo: kurji's journal seqs, and the ops that clear
	/// what else it set.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub seqs: Vec<u64>,
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub undo_ops: Vec<Value>,
	/// What the receipt says it did — "Filed 50 by the day they were taken".
	#[serde(skip_serializing_if = "String::is_empty")]
	pub receipt: String,
	/// The rows a receipt covers — exactly what it filed, what it lists,
	/// and what its undo puts back. Empty on receipts older than the field,
	/// which cover every done row of their batch.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub ids: Vec<String>,
	/// The group whose judgment the card stood on (a part's parent) — so
	/// the answer reaches that judgment's prompt even after the parts move.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub judged: String,
	/// What the card said these were, at the time — the prompt's handle.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub about: String,
}
