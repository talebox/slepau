//! What people said — the tables nothing can re-derive.
//!
//! `told`, `answers` and `profile` are a person's own words; `judged` is
//! the librarian's memory of what it last asked about a group. Everything
//! else in `db/` can be thrown away and rebuilt from a sweep and a pass.
//! These cannot, which is why they ride the savefile whole and why the
//! format gate (`db::savefile`) refuses to boot rather than drop them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::DB;
use crate::{judge::Judged, told::Told};

impl DB {
	// ── told (the table; `crate::told` holds the doors' logic) ─────────

	pub(crate) fn told(&self) -> &BTreeMap<String, Told> { &self.told }

	pub(crate) fn told_mut(&mut self) -> &mut BTreeMap<String, Told> { &mut self.told }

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

	pub(crate) fn judged_mut(&mut self) -> &mut BTreeMap<String, Judged> {
		&mut self.judged
	}

	pub(crate) fn answers(&self) -> &BTreeMap<String, GroupAnswer> { &self.answers }

	pub(crate) fn answers_mut(&mut self) -> &mut BTreeMap<String, GroupAnswer> {
		&mut self.answers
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
