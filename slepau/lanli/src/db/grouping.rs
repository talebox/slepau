//! `dirs`, `groups` and the churn mark — the unit of judgment.
//!
//! A group is what the librarian judges: a walked directory, a drop, a
//! chain of files that arrived together (`crate::groups`). It is derived
//! from the facts and the dirs the moment either lands, so nothing here
//! rides the savefile; what *does* ride is keyed by group id, which is
//! why a re-key has to be migrated rather than forgotten.

use std::collections::{BTreeMap, BTreeSet};

use smuni::judgment::Judgment;

use super::{Card, Churn, DB, DirInfo};
use crate::{
	groups::{self, Group},
	judge::{Placard, Shelf, Verdict},
};

/// The places the librarian describes as out of the way (`shelf: system`,
/// current or standing) — every walked dir whose judgment says so. A
/// system place covers its whole subtree: the unit a person recognizes is
/// the place, not the file, so nothing beneath is separately judged or
/// labeled.
#[derive(Default, Debug, Clone)]
pub struct LeftPlaces {
	dirs: BTreeSet<String>,
}

impl LeftPlaces {
	pub fn insert(&mut self, path: &str) { self.dirs.insert(path.to_string()); }

	/// The topmost left place `path` sits in — itself included — if any.
	pub fn place_of(&self, path: &str) -> Option<&str> {
		let ends = path
			.char_indices()
			.filter(|(_, c)| *c == '/')
			.map(|(i, _)| i)
			.chain(std::iter::once(path.len()));
		for end in ends {
			if let Some(p) = self.dirs.get(&path[..end]) {
				return Some(p.as_str());
			}
		}
		None
	}

	pub fn covers(&self, path: &str) -> bool { self.place_of(path).is_some() }

	/// Strictly inside a left place — not the place itself, which keeps
	/// its own judgment (and is re-asked when the prompt moves on).
	pub fn beneath(&self, path: &str) -> bool {
		self.place_of(path).is_some_and(|p| p != path)
	}

	/// The units: left places with no left ancestor.
	pub fn tops(&self) -> impl Iterator<Item = &str> {
		self
			.dirs
			.iter()
			.map(String::as_str)
			.filter(|p| self.place_of(p) == Some(p))
	}

	pub fn is_empty(&self) -> bool { self.dirs.is_empty() }
}

impl DB {
	// ── churn (`crate::pass`'s watch discipline, "churn queues last") ────

	/// Marks today's churn for every current group: a cheap fingerprint of
	/// each group's own member set, compared to the last one seen. The
	/// same set again costs nothing; a changed one bumps the day's count.
	/// Meant to be called once per pass, before any candidate queue is
	/// built (`crate::pass::pass_once`) — idempotent, so more than one
	/// pass calling it in the same sweep never double-counts. Cost: one
	/// blake3 over each group's member hashes, once a pass — the same
	/// shape [`crate::judge::names_mark`] already pays per judged group,
	/// paid here for every group instead.
	pub fn mark_churn(&mut self, now: u64) {
		let day = now / 86_400;
		let ids: Vec<String> = self.groups.keys().cloned().collect();
		for id in &ids {
			let key = {
				let g = &self.groups[id];
				let mut h = blake3::Hasher::new();
				for b3 in &g.members {
					h.update(b3.as_bytes()).update(b"\x00");
				}
				let hex = h.finalize();
				u64::from_le_bytes(hex.as_bytes()[..8].try_into().expect("8 of 32"))
			};
			let mark = self.churn.entry(id.clone()).or_default();
			if mark.day != day {
				*mark = Churn { day, count: 1, key };
			} else if mark.key != key {
				mark.count += 1;
				mark.key = key;
			}
		}
		self.churn.retain(|id, _| self.groups.contains_key(id));
	}

	/// Today's churn count for a group: 0 or 1 is "not churn" (never seen,
	/// or seen once today); 2 or more means its member set has visibly
	/// changed since midnight. A group `mark_churn` has never seen reads
	/// as 0 — never observed changing is never demoted.
	pub fn churn_of(&self, group: &str) -> u64 {
		self.churn.get(group).map_or(0, |c| c.count)
	}

	// ── left places ───────────────────────────────────────────────────

	/// Every group whose judgment — current or standing — describes it as
	/// `shelf: system` (or, from a directory that stands on the old tier-2
	/// prompt, the old `leave` verdict): out of the default lenses, and its
	/// subtree not separately judged or labeled. No root guard: nothing
	/// files by itself now, so nothing needs a person's yes to cover a
	/// place (`crate::judge::describe_group`, seam 2).
	pub fn left_places(&self) -> LeftPlaces {
		let mut left = LeftPlaces::default();
		for (id, g) in &self.groups {
			let Some((j, _)) = self.group_judgment(g) else {
				continue;
			};
			if j.shelf() == Some(Shelf::System) || j.verdict() == Some(Verdict::Leave) {
				left.insert(id);
			}
		}
		left
	}

	// ── the walked directories ──────────────────────────────

	/// The sweep's other product: what the tree looked like, per dir.
	pub fn set_dirs(&mut self, dirs: BTreeMap<String, DirInfo>) {
		self.dirs = dirs;
		self.regroup();
	}

	/// Re-derives the groups from the facts and the dirs as they stand —
	/// and re-inverts the told index with them, because a word said about
	/// a pile covers whatever the pile holds now.
	pub fn regroup(&mut self) {
		#[cfg(test)]
		{
			self.regroups += 1;
		}
		self.groups = groups::groups(self);
		self.reindex_told();
	}

	/// The groups, by id — the unit of judgment.
	pub fn groups(&self) -> &BTreeMap<String, Group> { &self.groups }

	/// Every walked directory, by path — how `crate::groups` derives the
	/// grouping.
	pub(crate) fn dirs(&self) -> &BTreeMap<String, DirInfo> { &self.dirs }

	/// The judgment a group stands on: the one it was last judged under
	/// (`judged`), else — for an ingested directory — the old directory
	/// prompt's answer, still standing. `true` when borrowed from an
	/// older prompt.
	pub fn group_judgment(&self, g: &crate::groups::Group) -> Option<(&Judgment, bool)> {
		if let Some(then) = self.judged.get(&g.id)
			&& let Some(j) = self.judgments.get(&then.key)
			&& j.refused().is_none()
		{
			return Some((j, false));
		}
		if let crate::groups::Provenance::Dir { path } = &g.kind
			&& let Some(dir) = self.dirs.get(path)
		{
			return self.tier2_judgment(path, dir).map(|(j, _)| (j, true));
		}
		None
	}
}

/// Is this walked path the household's own tree (never judged, never
/// proposed into again)?
pub fn is_tree(path: &str) -> bool { path == "tree" || path.starts_with("tree/") }
