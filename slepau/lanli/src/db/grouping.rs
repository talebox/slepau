//! `dirs`, `groups` and the churn mark — the unit of judgment.
//!
//! A group is what the librarian judges: a walked directory, a drop, a
//! chain of files that arrived together (`crate::groups`). It is derived
//! from the facts and the dirs the moment either lands, so nothing here
//! is persisted; what *is* keyed (a `Judged` row, an answer) rides by
//! group id, which is why a re-key has to be migrated rather than
//! forgotten.

use std::{
	collections::{BTreeMap, BTreeSet},
	sync::{Arc, MutexGuard},
};

use smuni::judgment::Judgment;

use super::{B3, Card, Churn, DB, DirInfo};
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
		self.reindex_tier2();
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
		let was = std::mem::take(&mut self.groups);
		self.groups = groups::groups(self);
		self.follow_regrouping(&was);
		self.reindex_told();
		self.shelves_moved();
	}

	/// Follows what the ids did: a group whose id no longer derives takes
	/// its re-judgment memory and a person's answer with it, onto the
	/// group now holding a **plurality of its members**.
	///
	/// Ids here are derived, not assigned — `chain/<owners>/<first
	/// created>` re-keys the moment an older member syncs in late, and
	/// D4's owner-set bucketing re-keys every multi-owner chain on the
	/// first boot after it lands. Nothing followed that: `judged` and
	/// `answers` stayed under an id that no longer derives, so the
	/// re-judgment rule forgot what it had asked (and paid to ask again)
	/// and a person's own words went quiet. Deliberately blind to what an
	/// id *looks* like — only the members decide, so the next id shape
	/// costs nothing here.
	///
	/// Three things it will not do:
	/// - **Touch a row whose old group it never saw.** After a load the
	///   groups are empty and every id is "gone"; a row nothing can be
	///   reasoned about is left exactly where it is.
	/// - **Overwrite.** A group with a memory of its own keeps it — an
	///   orphan is the weaker claim.
	/// - **Prune anything still there.** A row is dropped only when every
	///   member of the group it was about has left the facts. A pile that
	///   scattered without landing anywhere may well come back next sweep,
	///   and a person's words are not ours to tidy away on a guess.
	fn follow_regrouping(&mut self, was: &BTreeMap<String, Group>) {
		if was.is_empty() {
			return;
		}
		// Only rows that have something to lose, and only where the group
		// they were about is one this very call watched disappear
		let orphans: Vec<&String> = self
			.judged
			.keys()
			.chain(self.answers.keys())
			.filter(|id| !self.groups.contains_key(*id) && was.contains_key(*id))
			.collect::<std::collections::BTreeSet<_>>()
			.into_iter()
			.collect();
		if orphans.is_empty() {
			return;
		}
		// Member → the live groups holding it, once for all the orphans
		let mut holders: BTreeMap<&B3, Vec<&String>> = BTreeMap::new();
		for (id, g) in &self.groups {
			for b3 in &g.members {
				holders.entry(b3).or_default().push(id);
			}
		}
		let mut moves: Vec<(String, Option<String>)> = Vec::new();
		for id in orphans {
			let members = &was[id].members;
			if members.is_empty() {
				continue;
			}
			if members.iter().all(|b3| !self.facts.contains_key(b3)) {
				// Nothing it was ever about is here any more
				moves.push((id.clone(), None));
				continue;
			}
			let mut votes: BTreeMap<&String, usize> = BTreeMap::new();
			for b3 in members {
				for holder in holders.get(b3).into_iter().flatten() {
					*votes.entry(holder).or_default() += 1;
				}
			}
			// The plurality, ties to the smallest id — deterministic, so
			// two boxes that saw the same corpus land the same way
			let winner = votes
				.into_iter()
				.max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)))
				.map(|(id, _)| id.clone());
			if let Some(onto) = winner {
				moves.push((id.clone(), Some(onto)));
			}
		}
		for (from, onto) in moves {
			let judged = self.judged.remove(&from);
			let answer = self.answers.remove(&from);
			let Some(onto) = onto else { continue };
			if let Some(row) = judged
				&& !self.judged.contains_key(&onto)
			{
				self.judged.insert(onto.clone(), row);
			}
			if let Some(row) = answer
				&& !self.answers.contains_key(&onto)
			{
				self.answers.insert(onto, row);
			}
		}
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
			&& let Some(j) = then.answered().and_then(|key| self.judgments.get(&key))
			&& j.refused().is_none()
		{
			return Some((j, false));
		}
		if let crate::groups::Provenance::Dir { path } = &g.kind {
			return self.tier2_standing(path).map(|(j, _)| (j, true));
		}
		None
	}

	/// Something a shelf verdict is derived from moved — the stamp every
	/// memo of `crate::resolve`'s `shelved` has to check itself against.
	///
	/// **The hooks, and they are all of them**: [`DB::remember`] (a fresh
	/// judgment), [`DB::regroup`] (the piles moved, and `set_dirs` and
	/// `absorb_sweep` come through it), the told writes (`ToldWrite` —
	/// a person's own word wins over any verdict), and asking for write
	/// access to `judged` or `answers`. The last two bump on the *ask*,
	/// not on the write: a handle out is a write as far as anything
	/// memoizing off this is concerned, and over-invalidating is the only
	/// honest side to be wrong on.
	///
	/// [`Self::shelved`] is what stands on it, and it lives here beside
	/// these hooks for exactly that reason: a memo and the writes that
	/// invalidate it cannot live in different files and stay honest.
	pub fn shelves_mark(&self) -> u64 { self.shelves_mark }

	/// Bumps [`Self::shelves_mark`]. Private on purpose: a hook belongs
	/// beside the write it stands for, never in a caller's hands.
	pub(super) fn shelves_moved(&mut self) { self.shelves_mark += 1; }

	// ── the shelves ───────────────────────────────────────────────────

	/// Every content the librarian put somewhere other than the default
	/// shelf, and how sure it is: a `system` place covers its whole
	/// subtree at the place's own confidence — the unit a person
	/// recognizes is the place, not the file, so the cover is that one
	/// statement and not a guess that weakens on the way down — and a
	/// `tuck` covers the pile that was tucked, parts included.
	///
	/// A person's own word wins over all of it, at 1.0: telling the box a
	/// pile is `keep` takes it off the tucked shelf outright
	/// (`docs/lanli.md`, "Memory — the floor nothing falls through").
	///
	/// **Derived once per stamp.** One `/marks` asks three shelf
	/// questions and a view sends one per shelf clause; each used to walk
	/// every group again, clone every shelved member again, and pay a
	/// canonical listing and a hash again for every dir standing on an
	/// older prompt. [`Self::shelves_mark`] names every write a verdict
	/// rests on, so the answer stands until one of them moves — and it
	/// marks on the *ask* for a write handle, which leaves this wrong
	/// only in the direction of deriving once more.
	///
	/// The rows come back behind an `Arc`: a reader carries a refcount
	/// out, not a copy of the map. Two readers on a cold memo both derive
	/// and both store — nothing can write the DB while either holds the
	/// read guard, so what they store is the stamp they derived under.
	pub(crate) fn shelved(&self) -> Arc<BTreeMap<B3, (Shelf, f32)>> {
		let mark = self.shelves_mark;
		if let Some(rows) = self.shelved_memo().rows(mark) {
			return rows;
		}
		let rows = Arc::new(self.derive_shelved());
		self.shelved_memo().fill(mark, &rows);
		rows
	}

	/// The memo's own guard, recovered rather than believed — the same
	/// reasoning as the DB's ([`crate::db::read_db`]), and cheaper here:
	/// a poisoned memo is a derivation that panicked, and this one
	/// derives from nothing but tables that are still there.
	fn shelved_memo(&self) -> MutexGuard<'_, ShelvedMemo> {
		self.shelved.lock().unwrap_or_else(|p| p.into_inner())
	}

	/// [`Self::shelved`]'s walk — the shelf policy itself, in one place.
	fn derive_shelved(&self) -> BTreeMap<B3, (Shelf, f32)> {
		let left = self.left_places();
		let mut out: BTreeMap<B3, (Shelf, f32)> = BTreeMap::new();
		let sure = |j: &Judgment| (j.confidence().unwrap_or(0.0) as f32).clamp(0.0, 1.0);
		// A place's own confidence, once per place: a directory judgment
		// standing on the old prompt costs a canonical listing and a hash
		// to look up, and one system tree may cover a thousand groups
		let mut places: BTreeMap<&str, f32> = BTreeMap::new();
		for (id, g) in self.groups() {
			if let Some(place) = left.place_of(id) {
				// The place that said it is the one whose confidence this is
				let score = *places.entry(place).or_insert_with(|| {
					self
						.groups()
						.get(place)
						.and_then(|p| self.group_judgment(p))
						.map_or(0.0, |(j, _)| sure(j))
				});
				for b3 in &g.members {
					out.insert(b3.clone(), (Shelf::System, score));
				}
				continue;
			}
			let Some((j, _)) = self.group_judgment(g) else {
				continue;
			};
			if j.shelf() == Some(Shelf::Tuck) {
				for b3 in &g.members {
					out.insert(b3.clone(), (Shelf::Tuck, sure(j)));
				}
				continue;
			}
			let parts = j.parts();
			if parts.iter().any(|p| p.shelf == Shelf::Tuck) {
				let by_name = crate::pass::names_of(self, g);
				for part in parts.iter().filter(|p| p.shelf == Shelf::Tuck) {
					for b3 in part.names.iter().filter_map(|n| by_name.get(n)).flatten() {
						out.insert(b3.clone(), (Shelf::Tuck, sure(j)));
					}
				}
			}
		}
		// Newest word last, so the newest word wins
		let mut said: Vec<&crate::told::Told> = self.told().values().collect();
		said.sort_by_key(|t| (t.when, t.id.clone()));
		for t in said {
			let Some(on) = t.shelf.as_deref().and_then(Shelf::parse) else {
				continue;
			};
			for b3 in self.told_b3s(t) {
				if on == Shelf::Keep {
					out.remove(&b3);
				} else {
					out.insert(b3, (on, crate::resolve::TOLD_SCORE));
				}
			}
		}
		out
	}
}

/// [`DB::shelved`]'s memo: the rows, and the stamp they were derived
/// under. Empty until the first ask, stale the moment
/// [`DB::shelves_mark`] moves past `at`.
#[derive(Default, Debug)]
pub(super) struct ShelvedMemo {
	at: Option<u64>,
	rows: Arc<BTreeMap<B3, (Shelf, f32)>>,
	/// How many times the derivation actually ran. "Three shelf questions
	/// cost one walk" is a promise with no other way to check it, so the
	/// meter lives where the write-lock meters do — under `cfg(test)`
	/// (see [`DB::rebuilds`]).
	#[cfg(test)]
	derives: u64,
}

impl ShelvedMemo {
	/// The rows, when they were derived under `mark` and not before it.
	fn rows(&self, mark: u64) -> Option<Arc<BTreeMap<B3, (Shelf, f32)>>> {
		(self.at == Some(mark)).then(|| self.rows.clone())
	}

	fn fill(&mut self, mark: u64, rows: &Arc<BTreeMap<B3, (Shelf, f32)>>) {
		self.at = Some(mark);
		self.rows = rows.clone();
		#[cfg(test)]
		{
			self.derives += 1;
		}
	}
}

#[cfg(test)]
impl DB {
	/// Shelf derivations so far — the memo's meter (see [`ShelvedMemo`]).
	pub(crate) fn shelved_derives(&self) -> u64 { self.shelved_memo().derives }
}

/// Is this walked path the household's own tree (never judged, never
/// proposed into again)?
pub fn is_tree(path: &str) -> bool { path == "tree" || path.starts_with("tree/") }
