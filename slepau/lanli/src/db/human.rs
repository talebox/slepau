//! What people said — the tables nothing can re-derive.
//!
//! `told` and `profile` are a person's own words; `judged` is the
//! librarian's memory of what it last asked about a group. Everything
//! else in `db/` can be thrown away and rebuilt from a sweep and a pass.
//! These cannot, which is why they are facts on the union lane (the
//! person's own words) or box-local rows the spine carries whole — and
//! why the cut that deletes the format-7 savefile names their loss
//! (`db::spine::boot`).

use std::collections::{BTreeMap, BTreeSet};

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

	// ── groups: what was judged ───────────────────────────────────────

	pub(crate) fn judged(&self) -> &BTreeMap<String, Judged> { &self.judged }

	/// The re-judgment memory, open for writing. Marks the shelf verdicts
	/// moved on the *ask*, not on the write: a handle out is a write as
	/// far as anything memoizing off [`DB::shelves_mark`] is concerned,
	/// and over-invalidating is the only honest side to be wrong on. The
	/// same ask raises the box-local table's mark ([`LocalMoved`]), for
	/// the same reason: a `&mut` out cannot be watched, and a row written
	/// without the mark is a row lost at the next boot.
	pub(crate) fn judged_mut(&mut self) -> &mut BTreeMap<String, Judged> {
		self.shelves_mark += 1;
		self.local_moved.judged = true;
		&mut self.judged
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
