//! `dirs`, `groups` and the churn mark — the unit of judgment.
//!
//! A group is what the librarian judges: a walked directory, a drop, a
//! chain of files that arrived together (`crate::groups`). It is derived
//! from the facts and the dirs the moment either lands, so nothing here
//! is persisted; what *is* keyed (a `Judged` row, a told row's group
//! target) rides by group id, which is why a re-key has to be migrated
//! rather than forgotten — box-locally for the memory, and as a fact for
//! the words ([`DB::rekey_told`], a [`crate::told::Told`]'s own register).

use std::{
	collections::{BTreeMap, BTreeSet},
	sync::{Arc, MutexGuard},
};

use common::models;
use smuni::judgment::Judgment;

use super::{B3, Card, Churn, DB, DirInfo, Told, spine};
use crate::{
	groups::{self, Group},
	judge::{Placard, Shelf},
};

/// The places the librarian describes as out of the way (`shelf: system`) —
/// every walked dir whose judgment says so. A system place covers its
/// whole subtree: the unit a person recognizes is the place, not the
/// file, so nothing beneath is separately judged or labeled.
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

	/// Every group whose judgment describes it as `shelf: system`: out of
	/// the default lenses, and its subtree not separately judged or
	/// labeled. No root guard: nothing files by itself now, so nothing
	/// needs a person's yes to cover a place (`crate::judge::describe_group`,
	/// seam 2).
	pub fn left_places(&self) -> LeftPlaces {
		let mut left = LeftPlaces::default();
		for (id, g) in &self.groups {
			let Some(j) = self.group_judgment(g) else {
				continue;
			};
			if j.shelf() == Some(Shelf::System) {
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
		let was = std::mem::take(&mut self.groups);
		self.groups = groups::groups(self);
		self.follow_regrouping(&was);
		self.reindex_told();
		self.shelves_moved();
	}

	/// Follows what the ids did: a group whose id no longer derives takes
	/// its re-judgment memory — and every word a person said about it —
	/// with it, onto the group now holding a **plurality of its members**.
	///
	/// Ids here are derived, not assigned — `chain/<owners>/<first
	/// created>` re-keys the moment an older member syncs in late, and
	/// D4's owner-set bucketing re-keys every multi-owner chain on the
	/// first boot after it lands. Nothing followed that: `judged` stayed
	/// under an id that no longer derives, so the re-judgment rule forgot
	/// what it had asked (and paid to ask again) — and a told row's
	/// `group` stayed there too, so a person's correction went silent
	/// everywhere at once (every reader resolves that target live:
	/// `told`/`resolve`/`human`/`search`/`judge`). Deliberately blind to
	/// what an id *looks* like — only the members decide, so the next id
	/// shape costs nothing here.
	///
	/// Four things it will not do:
	/// - **Touch a row whose old group it never saw.** After a load the
	///   groups are empty and every id is "gone"; a row nothing can be
	///   reasoned about is left exactly where it is.
	/// - **Overwrite.** A group with a memory of its own keeps it — an
	///   orphan is the weaker claim. (A word has no such guard: its
	///   target is a name, and only the rows that pointed at the gone
	///   group move.)
	/// - **Prune anything still there.** A `judged` row is dropped only
	///   when every member of the group it was about has left the facts. A
	///   pile that scattered without landing anywhere may well come back
	///   next sweep, and what it was judged on is not ours to throw away
	///   on a guess.
	/// - **Drop a word.** A told row is never removed, not even when every
	///   member has left the facts: nothing here can re-derive it, and a
	///   pile that comes back derives its id again with the word still
	///   standing under it. Only the target moves — the text, the author
	///   and the when are the person's.
	///
	/// **A moved word is written down** ([`Self::rekey_told`]): a `judged`
	/// row is box-local, but a told row is a fact, and a move only memory
	/// holds is undone by the next boot — on load the groups are empty, so
	/// no migration runs and the word sits under an id nothing derives.
	fn follow_regrouping(&mut self, was: &BTreeMap<String, Group>) {
		if was.is_empty() {
			return;
		}
		// Only rows that have something to lose, and only where the group
		// they were about is one this very call watched disappear. Two
		// tables point at groups: the re-judgment memory and every told
		// row's target.
		let orphans: Vec<&String> = self
			.judged
			.keys()
			.chain(self.told.values().filter_map(|t| t.group.as_ref()))
			.filter(|id| !self.groups.contains_key(*id) && was.contains_key(*id))
			.collect::<BTreeSet<_>>()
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
		let mut moved = false;
		let mut renamed: BTreeMap<String, String> = BTreeMap::new();
		for (from, onto) in moves {
			let judged = self.judged.remove(&from);
			moved |= judged.is_some();
			let Some(onto) = onto else { continue };
			if let Some(row) = judged
				&& !self.judged.contains_key(&onto)
			{
				self.judged.insert(onto.clone(), row);
			}
			renamed.insert(from, onto);
		}
		// The word follows the members exactly as the memory does: every
		// reader resolves a told row's `group` against the live groups, so
		// a row left under an id nothing derives answers nothing anywhere.
		// Only the target moves; the text, the author and the minute the
		// person said it are theirs.
		let mut rekeyed: Vec<Told> = Vec::new();
		for t in self.told.values_mut() {
			let Some(onto) = t.group.as_deref().and_then(|g| renamed.get(g)) else {
				continue;
			};
			t.group = Some(onto.clone());
			rekeyed.push(t.clone());
		}
		self.rekey_told(rekeyed);
		// A row taken out or put back is the re-judgment memory moving
		// (`db::LocalMoved`)
		if moved {
			self.local_moved.judged = true;
		}
	}

	/// [`Self::follow_regrouping`]'s durable half: each re-keyed word is
	/// committed again as the register move it is — [`spine::Op::ToldSet`]
	/// carrying the row with its new `group`, one transaction per author —
	/// so a boot reads the word under the group its members are in, and a
	/// peer's fold lands it there too.
	///
	/// **Minted in the word's own stream**, never the box's: the counter is
	/// the author's own ordinal ([`DB::commit`] numbers from
	/// `Spine::next_counter`), so the move sorts above the word it re-keys
	/// and above everything else that author has said — where a
	/// service-authored [`spine::Op::ToldSet`] under the sweep's counter
	/// would be out-sorted by the person's own facts and leave the old
	/// target standing on every fold. That is the class of bug kurji's
	/// collected tombstone closed: a rewrite in the wrong stream compares
	/// two clocks (`docs/family_services.md`, "Authorship is the clock").
	///
	/// Swallowing, like the sweep's rows it rides beside
	/// ([`DB::commit_soon`]): a disk that says no keeps the box serving
	/// under the group its members are in, and the spine logs and counts
	/// the failure with every other.
	fn rekey_told(&mut self, rows: Vec<Told>) {
		if rows.is_empty() {
			return;
		}
		let mut by_author: BTreeMap<String, Vec<Told>> = BTreeMap::new();
		for row in rows {
			by_author.entry(row.by.clone()).or_default().push(row);
		}
		for (author, rows) in by_author {
			let ops: Vec<spine::Op> = rows
				.iter()
				.cloned()
				.map(|told| spine::Op::ToldSet { told })
				.collect();
			self.commit_soon(
				spine::Rows {
					told_put: rows,
					..Default::default()
				},
				ops,
				&author,
			);
		}
	}

	/// The groups, by id — the unit of judgment.
	pub fn groups(&self) -> &BTreeMap<String, Group> { &self.groups }

	/// Every walked directory, by path — how `crate::groups` derives the
	/// grouping.
	pub(crate) fn dirs(&self) -> &BTreeMap<String, DirInfo> { &self.dirs }

	/// The judgment a group stands on: the one it was last judged under
	/// (`judged`), when that row was written under the current
	/// [`crate::judge::JUDGE_VERSION`] — a row another contract wrote (or
	/// none) is not memory — **and by the model now in force**: another
	/// judge's words are not this box's answer either (`DB::answer`), and
	/// such a group has no standing answer until the pass asks again.
	/// `None` until a fresh description lands — the old directory prompt's
	/// answer no longer stands, because the prompt is retired and no box
	/// under the clean-install rule holds a row under its keys.
	pub fn group_judgment(&self, g: &crate::groups::Group) -> Option<&Judgment> {
		let then = self.judged.get(&g.id).filter(|then| then.current())?;
		let j = then
			.answered()
			.and_then(|key| self.answer(models::JUDGE, &key))?;
		j.refused().is_none().then_some(j)
	}

	/// Something a shelf verdict is derived from moved — the stamp every
	/// memo of `crate::resolve`'s `shelved` has to check itself against.
	///
	/// **The hooks, and they are all of them**: [`DB::remember`] (a fresh
	/// judgment), [`DB::regroup`] (the piles moved, and `set_dirs` and
	/// `absorb_sweep` come through it), the told writes (`ToldWrite` —
	/// a person's own word wins over any verdict), and asking for write
	/// access to `judged`. The last bumps on the *ask*,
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
	/// every group again and clone every shelved member again.
	/// [`Self::shelves_mark`] names every write a verdict rests on, so the
	/// answer stands until one of them moves — and it marks on the *ask*
	/// for a write handle, which leaves this wrong only in the direction
	/// of deriving once more.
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
		// A place's own confidence, once per place: one system tree may
		// cover a thousand groups, and each would otherwise read the same
		// judgment again
		let mut places: BTreeMap<&str, f32> = BTreeMap::new();
		for (id, g) in self.groups() {
			if let Some(place) = left.place_of(id) {
				// The place that said it is the one whose confidence this is
				let score = *places.entry(place).or_insert_with(|| {
					self
						.groups()
						.get(place)
						.and_then(|p| self.group_judgment(p))
						.map_or(0.0, sure)
				});
				for b3 in &g.members {
					out.insert(*b3, (Shelf::System, score));
				}
				continue;
			}
			let Some(j) = self.group_judgment(g) else {
				continue;
			};
			if j.shelf() == Some(Shelf::Tuck) {
				for b3 in &g.members {
					out.insert(*b3, (Shelf::Tuck, sure(j)));
				}
				continue;
			}
			let parts = j.parts();
			if parts.iter().any(|p| p.shelf == Shelf::Tuck) {
				for part in parts.iter().filter(|p| p.shelf == Shelf::Tuck) {
					for b3 in crate::judge::claimed(g, part) {
						out.insert(b3, (Shelf::Tuck, sure(j)));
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

#[cfg(test)]
mod tests {
	use std::sync::Arc;

	use common::test_env::TmpDir;

	use super::*;
	use crate::{
		db::{
			DBData, Facts, InForce, b3,
			fold::fold_lanli,
			spine::{self, Spine, load},
		},
		told::Said,
	};

	/// A loose arrival — no walked dir, no drop stamp, a clock: what
	/// `crate::groups` chains by, and what re-keys when an older one
	/// lands.
	fn loose(name: &str, created: u64, owner: &str) -> Facts {
		Facts {
			kind: "image".into(),
			name: name.into(),
			media: format!("id_{name}"),
			owners: [owner.to_string()].into(),
			created,
			..Default::default()
		}
	}

	fn one_group(db: &DB) -> String {
		let ids: Vec<&String> = db.groups().keys().collect();
		assert_eq!(ids.len(), 1, "{ids:?}");
		ids[0].clone()
	}

	/// **A group another judge answered is not a standing answer.** The key
	/// names the capability and never the row behind it, so a group judged by
	/// a model the box no longer asks has a `Judged` memory pointing at a row
	/// that has stopped being one: `group_judgment` says so, and the pass asks
	/// the question again rather than showing the old words.
	#[test]
	fn a_group_judgment_another_model_answered_is_not_read() {
		let mut db = DB::default();
		db.replace_facts([(b3("aa"), loose("a.jpg", 1_700_000_000, "anna"))].into());
		let id = one_group(&db);
		let g = db.groups()[&id].clone();
		let key = crate::judge::input_hash("group: a lake trip\n");
		db.remember(
			key,
			crate::judge::judgment_of(
				"big-a",
				&crate::judge::JudgeOut {
					what: "a lake trip".into(),
					..Default::default()
				},
				1,
				7,
			),
		);
		db.judged_mut().insert(id.clone(), crate::judge::Judged {
			key: key.to_string(),
			version: crate::judge::JUDGE_VERSION.into(),
			..Default::default()
		});

		// Nothing in force: the standing answer stands.
		assert!(db.group_judgment(&g).is_some());
		db.set_in_force(InForce {
			judge: "big-a".into(),
			..Default::default()
		});
		assert!(
			db.group_judgment(&g).is_some(),
			"its own judge's words are the answer"
		);
		db.set_in_force(InForce {
			judge: "big-b".into(),
			..Default::default()
		});
		assert!(
			db.group_judgment(&g).is_none(),
			"another judge's words are not an answer"
		);
		db.set_in_force(InForce {
			judge: "big-a".into(),
			..Default::default()
		});
		assert!(
			db.group_judgment(&g).is_some(),
			"bound back, the very same row stands again"
		);
	}
	/// **D5's told half.** The re-key migration followed `judged` and left
	/// every told row's `group` behind under an id nothing derives — and
	/// every reader resolves that target live, so a correction aimed at a
	/// pile (the 27-scan gate) went permanently silent the moment the
	/// pile's id moved: the date stopped dissolving, the shelf stopped
	/// covering. The row follows the members now, like the memory, and
	/// only its target moves.
	#[test]
	fn a_chain_that_re_keys_carries_the_words_said_about_it() {
		let t = 1_700_000_000;
		let (a, b, early) = (b3("aa"), b3("bb"), b3("11"));
		let mut db = DB::default();
		db.replace_facts(
			[
				(a, loose("a.jpg", t, "anna")),
				(b, loose("b.jpg", t + 30, "anna")),
			]
			.into(),
		);
		let old_id = one_group(&db);
		assert!(old_id.starts_with("chain/"), "{old_id}");

		// The gate: one word aimed at the whole pile, naming none of it
		let row = db
			.correct(
				"anna",
				&[],
				Some(&old_id),
				"summer 1999 at the lake",
				Said::default(),
				7,
			)
			.expect("the pile is anna's to tell about");
		for b3 in [&a, &b] {
			assert_eq!(
				db.told_for("anna", b3).len(),
				1,
				"{b3}: the word reaches it"
			);
		}

		// An older record syncs in, and the chain re-keys off it
		db.replace_facts(
			[
				(a, loose("a.jpg", t, "anna")),
				(b, loose("b.jpg", t + 30, "anna")),
				(early, loose("early.jpg", t - 30, "anna")),
			]
			.into(),
		);
		let new_id = one_group(&db);
		assert_ne!(new_id, old_id, "the id really did move");

		let moved = &db.told()[&row.id];
		assert_eq!(
			moved.group.as_deref(),
			Some(new_id.as_str()),
			"the target followed"
		);
		assert_eq!(moved.text, row.text, "the sentence is the person's");
		assert_eq!(moved.by, row.by, "so is the author");
		assert_eq!(moved.when, row.when, "and the minute");
		// …and it reaches every member of the group it now names,
		// including the late arrival that re-keyed it
		for b3 in [&a, &b, &early] {
			assert_eq!(db.told_for("anna", b3).len(), 1, "{b3}: still heard");
		}
	}

	/// A word is never pruned. A `judged` row is let go only when nothing
	/// it was about is left; a told row is the one table no sweep can
	/// re-derive, so it stays exactly where it is — if the pile ever
	/// derives its id again, the word is still standing under it.
	#[test]
	fn a_word_about_a_pile_that_scattered_is_not_thrown_away() {
		let t = 1_700_000_000;
		let (a, b) = (b3("aa"), b3("bb"));
		let mut db = DB::default();
		db.replace_facts(
			[
				(a, loose("a.jpg", t, "anna")),
				(b, loose("b.jpg", t + 30, "anna")),
			]
			.into(),
		);
		let id = one_group(&db);
		db.correct("anna", &[], Some(&id), "at the lake", Said::default(), 7)
			.unwrap();

		// The content itself leaves: there is nothing left to cover
		db.replace_facts([(b3("cc"), loose("c.jpg", t, "bob"))].into());
		assert_eq!(db.told_len(), 1, "a person's word stays on the record");
		assert!(
			db.told()
				.values()
				.all(|t| t.group.as_deref() == Some(id.as_str())),
			"under the pile it was said about"
		);
		assert!(
			db.told_for("anna", &b3("cc")).is_empty(),
			"and covers nothing of bob's"
		);
	}

	/// **The move is a fact, so a boot and a peer read it back.** A re-key
	/// that only memory holds is undone by the next boot: the groups load
	/// from the facts, so the id it left behind derives no more — and the
	/// boot's own regroup cannot repair it, because after a load `was` is
	/// empty and the migration has nothing to reason about. The move is
	/// committed in the **word's own stream** ([`DB::rekey_told`]), and the
	/// counters below are arranged so a box-authored `ToldSet` under the
	/// sweep's counter would be out-sorted by anna's own facts and leave the
	/// old target standing on every fold.
	#[test]
	fn a_re_key_is_a_fact_the_next_boot_and_a_peer_read_back() {
		let t = 1_700_000_000;
		let (a, b, early) = (b3("aa"), b3("bb"), b3("11"));
		let dir = TmpDir::new("lanli_grouping", "rekey_durable");
		let spine = Spine::open(&dir.join("lanli.spine.redb")).unwrap();
		spine.import(&DBData::default()).unwrap();
		let mut db = DB::from(DBData::default());
		db.spine = Some(Arc::new(spine));
		db.absorb_sweep(
			[
				(a, loose("a.jpg", t, "anna")),
				(b, loose("b.jpg", t + 30, "anna")),
			]
			.into(),
			BTreeMap::new(),
		);
		let old_id = one_group(&db);
		assert!(old_id.starts_with("chain/"), "{old_id}");

		// Four words first, so anna's stream runs ahead of the sweep's
		// before the one aimed at the pile (her fifth fact).
		for (nth, b3) in [&a, &b, &a, &b].into_iter().enumerate() {
			db.tell("anna", std::slice::from_ref(b3), "a word", nth as u64 + 1)
				.unwrap();
		}
		let row = db
			.correct(
				"anna",
				&[],
				Some(&old_id),
				"at the lake",
				Said::default(),
				5,
			)
			.unwrap();

		// An older record syncs in, and the chain re-keys off it
		db.absorb_sweep(
			[
				(a, loose("a.jpg", t, "anna")),
				(b, loose("b.jpg", t + 30, "anna")),
				(early, loose("early.jpg", t - 30, "anna")),
			]
			.into(),
			BTreeMap::new(),
		);
		let new_id = one_group(&db);
		assert_ne!(new_id, old_id, "the id really did move");
		assert_eq!(db.told()[&row.id].group.as_deref(), Some(new_id.as_str()));

		// The move is a fact, in the word's own stream and above every word
		// of hers — where the counter the box would have minted is below
		// hers, which is the whole reason it is not the box's to mint.
		let facts = db.spine().unwrap().facts();
		let newest = facts
			.iter()
			.filter(|f| matches!(&f.op.op, spine::Op::ToldSet { told } if told.id == row.id))
			.max_by_key(|f| f.op.counter)
			.expect("the word is a fact");
		assert_eq!(newest.author, "anna", "minted in the word's own stream");
		assert!(matches!(&newest.op.op, spine::Op::ToldSet { told }
			if told.group.as_deref() == Some(new_id.as_str())));
		assert!(
			db.spine().unwrap().next_counter("lanli") < newest.op.counter,
			"the box's own counter really was behind the word's"
		);
		drop(db);

		// A boot reads the move back from the spine's rows…
		let again = load(Spine::open(&dir.join("lanli.spine.redb")).unwrap());
		assert_eq!(
			again.told()[&row.id].group.as_deref(),
			Some(new_id.as_str()),
			"the word came back under the group its members are in"
		);
		assert_eq!(
			again.told_for("anna", &early).len(),
			1,
			"…still reaching the late arrival"
		);
		// …and so does a peer's fold, which is the only thing that can carry
		// the move onto a box that never watched the old id leave.
		let folded = fold_lanli(&again.spine().unwrap().facts());
		assert_eq!(
			folded.told[&row.id].group.as_deref(),
			Some(new_id.as_str()),
			"a peer's fold lands the move"
		);
	}

	/// **Once, and no loop.** The move lands as one fact and the row now
	/// names a live group, so the next regroup finds no orphan to follow:
	/// nothing is written again, nothing re-keys again, and the word keeps
	/// the one target the members are in.
	#[test]
	fn a_re_key_lands_once_and_the_next_regroup_finds_nothing() {
		let t = 1_700_000_000;
		let (a, b, early) = (b3("aa"), b3("bb"), b3("11"));
		let dir = TmpDir::new("lanli_grouping", "rekey_once");
		let spine = Spine::open(&dir.join("lanli.spine.redb")).unwrap();
		spine.import(&DBData::default()).unwrap();
		let mut db = DB::from(DBData::default());
		db.spine = Some(Arc::new(spine));
		db.absorb_sweep(
			[
				(a, loose("a.jpg", t, "anna")),
				(b, loose("b.jpg", t + 30, "anna")),
			]
			.into(),
			BTreeMap::new(),
		);
		let old_id = one_group(&db);
		let row = db
			.correct(
				"anna",
				&[],
				Some(&old_id),
				"at the lake",
				Said::default(),
				7,
			)
			.unwrap();
		db.absorb_sweep(
			[
				(a, loose("a.jpg", t, "anna")),
				(b, loose("b.jpg", t + 30, "anna")),
				(early, loose("early.jpg", t - 30, "anna")),
			]
			.into(),
			BTreeMap::new(),
		);
		let new_id = one_group(&db);
		assert_ne!(new_id, old_id, "the id really did move");

		let moves = |db: &DB| -> usize {
			db.spine()
				.unwrap()
				.facts()
				.iter()
				.filter(|f| matches!(&f.op.op, spine::Op::ToldSet { told } if told.id == row.id))
				.count()
		};
		assert_eq!(moves(&db), 2, "the word, and its one move");
		db.regroup();
		db.regroup();
		assert_eq!(moves(&db), 2, "a second regroup mints nothing");
		assert_eq!(
			db.told()[&row.id].group.as_deref(),
			Some(new_id.as_str()),
			"and does not re-key again"
		);
		assert_eq!(one_group(&db), new_id, "the groups stand");
	}
}
