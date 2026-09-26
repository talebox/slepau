//! The chunk room's model: notes as the mount sees them.
//!
//! Built entirely from views the app could also render — the Edit view
//! (`chunks/<id>`: props with `title`/`ref`/`parents`, timestamps) and the
//! value (`chunks/<id>/value`). The discipline rule from `docs/dacru.md`:
//! a field missing here means the view gets richer, never a dacru-special
//! endpoint.
//!
//! It also keeps the two indexes the projection is built from — who the
//! children of a note are, and which notes no visible parent claims — kept
//! as the edges move rather than rescanned. `children_of` and
//! `has_children` used to walk every note in the map, and `World::rebuild`
//! called them once per parent on **every** mutation and every wire event:
//! a ping storm on a ten-thousand-note tree stalled every syscall behind an
//! O(notes²) scan (P1). The same bookkeeping records what moved
//! ([`Stirred`]), which is what lets the rebuild recompute the handful of
//! listings a change can reach instead of all of them.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::Deserialize;

/// A proquint `ChunkId`, opaque to this side of the wire
pub type Id = String;

/// One note, as line 1 + the record describe it
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Note {
	pub id: Id,
	/// Line 1's text, verbatim
	pub title: String,
	/// `standardize(title)` — the server's own extraction, one vocabulary
	/// for linking and for naming on disk
	pub r#ref: String,
	/// Parent ids exactly as line 1 names them; resolution against what
	/// this mount can actually see happens in [`Tree`]
	pub parents: Vec<Id>,
	pub created: u64,
	pub modified: u64,
	/// The value *is* the file
	pub value: String,
	/// The server's version of record — the `base` an edit rides under.
	/// `None` for a note born here that the owner hasn't answered yet.
	pub value_hash: Option<String>,
}

/// The Edit view, as `chunks/<id>` answers it
#[derive(Deserialize)]
struct ViewJson {
	id: Id,
	#[serde(default)]
	created: Option<u64>,
	#[serde(default)]
	modified: Option<u64>,
	#[serde(default)]
	props: Option<PropsJson>,
	#[serde(default)]
	value_hash: Option<String>,
}

#[derive(Deserialize, Default)]
struct PropsJson {
	#[serde(default)]
	title: Option<String>,
	#[serde(default)]
	r#ref: Option<String>,
	#[serde(default)]
	parents: Option<Vec<Id>>,
}

impl Note {
	/// A note from the Edit view's JSON plus its value. `None` when the
	/// JSON isn't a view at all.
	pub fn from_view(view_json: &str, value: String) -> Option<Self> {
		let view: ViewJson = serde_json::from_str(view_json).ok()?;
		let props = view.props.unwrap_or_default();
		Some(Self {
			id: view.id,
			title: props.title.unwrap_or_default(),
			r#ref: props.r#ref.unwrap_or_default(),
			parents: props.parents.unwrap_or_default(),
			created: view.created.unwrap_or_default(),
			modified: view.modified.unwrap_or_default(),
			value,
			value_hash: view.value_hash,
		})
	}
}

/// What has moved since a rebuild last looked — the notes whose row
/// changed, and whether the set of parentless ones changed with them.
/// Everything a listing can be built from is reachable from these: a note's
/// row lives in the dirs its visible parents project (or at the root), and
/// the dir a note *heads* lists exactly its children.
#[derive(Debug, Default)]
pub struct Stirred {
	/// Notes whose own row moved, or whose child set did
	pub ids: HashSet<Id>,
	/// Whether the mount root's membership changed
	pub roots: bool,
}

/// Every note this mount can see. A `BTreeMap` so every walk is
/// deterministic — incumbency and readdir order must not depend on hash
/// seeds.
#[derive(Debug, Default)]
pub struct Tree {
	notes: BTreeMap<Id, Note>,
	/// `parent id → its children`, keyed `(created, id)` so a listing comes
	/// out already in incumbency order — no re-sort, no scan. Keyed by the
	/// parent ids line 1 *names*, visible or not, which is the question
	/// `has_children` answers.
	kids: HashMap<Id, BTreeSet<(u64, Id)>>,
	/// Notes no *visible* parent claims: the mount root's own members, in id
	/// order (the order the old full scan handed them over in, which
	/// incumbency depends on).
	roots: BTreeSet<Id>,
	stirred: Stirred,
}

impl Tree {
	pub fn get(&self, id: &str) -> Option<&Note> { self.notes.get(id) }

	pub fn upsert(&mut self, note: Note) {
		let arriving = !self.notes.contains_key(&note.id);
		if let Some(old) = self.notes.remove(&note.id) {
			self.forget_edges(&old);
		}
		self.learn_edges(&note);
		let id = note.id.clone();
		self.notes.insert(id.clone(), note);
		self.stirred.ids.insert(id.clone());
		if arriving {
			// A parent that just became visible claims its children: they
			// stop surfacing at the root
			for child in self.child_ids(&id) {
				self.judge_root(&child);
			}
		}
		self.judge_root(&id);
	}

	pub fn remove(&mut self, id: &str) { self.take(id); }

	pub fn take(&mut self, id: &str) -> Option<Note> {
		let gone = self.notes.remove(id)?;
		self.forget_edges(&gone);
		self.stirred.ids.insert(gone.id.clone());
		if self.roots.remove(id) {
			self.stirred.roots = true;
		}
		// Its children have one fewer visible parent — some of them surface
		// at the root now
		for child in self.child_ids(id) {
			self.judge_root(&child);
		}
		Some(gone)
	}

	// The note count. An empty mount is not a question the kernel asks, and
	// `is_empty` would be new public API for a lint.
	#[allow(
		clippy::len_without_is_empty,
		reason = "`len` is the note count; `is_empty` would be new public API for a lint"
	)]
	pub fn len(&self) -> usize { self.notes.len() }

	pub fn ids(&self) -> impl Iterator<Item = &Id> { self.notes.keys() }

	/// What has moved since the last look, and a clean slate. The rebuild is
	/// the one caller: it turns these into the listings it recomputes.
	pub fn take_stirred(&mut self) -> Stirred { std::mem::take(&mut self.stirred) }

	/// Parents of `id` that this mount can actually see
	pub fn parents_of(&self, id: &str) -> Vec<&Id> {
		self
			.get(id)
			.map(|n| {
				n.parents
					.iter()
					.filter(|p| self.notes.contains_key(*p))
					.collect()
			})
			.unwrap_or_default()
	}

	/// The chunk room's root (`chunks/` on the mount) = parentless notes,
	/// exactly chunk's own root rule. A
	/// parent this user can't see doesn't count as one — the note still
	/// has to surface somewhere.
	pub fn roots(&self) -> Vec<&Note> {
		self
			.roots
			.iter()
			.filter_map(|id| self.notes.get(id))
			.collect()
	}

	/// The root's members by id, in the same order [`Self::roots`] walks
	pub fn root_ids(&self) -> Vec<Id> { self.roots.iter().cloned().collect() }

	/// Children of `id`, sorted `(created, id)` so incumbency is stable
	pub fn children_of(&self, id: &str) -> Vec<&Note> {
		self
			.kids
			.get(id)
			.into_iter()
			.flatten()
			.filter_map(|(_, child)| self.notes.get(child))
			.collect()
	}

	/// [`Self::children_of`] by id, in the same order
	pub fn child_ids(&self, id: &str) -> Vec<Id> {
		self
			.kids
			.get(id)
			.into_iter()
			.flatten()
			.map(|(_, child)| child.clone())
			.collect()
	}

	pub fn has_children(&self, id: &str) -> bool { self.kids.contains_key(id) }

	fn learn_edges(&mut self, n: &Note) {
		for p in &n.parents {
			self
				.kids
				.entry(p.clone())
				.or_default()
				.insert((n.created, n.id.clone()));
			self.stirred.ids.insert(p.clone());
		}
	}

	fn forget_edges(&mut self, n: &Note) {
		for p in &n.parents {
			if let Some(kids) = self.kids.get_mut(p) {
				kids.remove(&(n.created, n.id.clone()));
				// An empty set would make `has_children` lie
				if kids.is_empty() {
					self.kids.remove(p);
				}
			}
			self.stirred.ids.insert(p.clone());
		}
	}

	/// Does `id` still surface at the mount root? Called on every note whose
	/// own parents moved and on every child of a note that arrived or left.
	fn judge_root(&mut self, id: &str) {
		let root = self
			.notes
			.get(id)
			.is_some_and(|n| !n.parents.iter().any(|p| self.notes.contains_key(p)));
		let moved = if root {
			self.roots.insert(id.to_string())
		} else {
			self.roots.remove(id)
		};
		if moved {
			self.stirred.roots = true;
			self.stirred.ids.insert(id.to_string());
		}
	}
}

#[cfg(test)]
impl Tree {
	/// What [`Self::children_of`] answered before the index existed: a walk
	/// of every note in the map. The oracle the index is judged against.
	fn children_by_scan(&self, id: &str) -> Vec<&Note> {
		let mut children: Vec<&Note> = self
			.notes
			.values()
			.filter(|n| n.parents.iter().any(|p| p == id))
			.collect();
		children.sort_by_key(|n| (n.created, n.id.clone()));
		children
	}

	fn has_children_by_scan(&self, id: &str) -> bool {
		self
			.notes
			.values()
			.any(|n| n.parents.iter().any(|p| p == id))
	}

	fn roots_by_scan(&self) -> Vec<&Note> {
		self
			.notes
			.values()
			.filter(|n| self.parents_of(&n.id).is_empty())
			.collect()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	pub fn note(id: &str, title: &str, parents: &[&str]) -> Note {
		Note {
			id: id.into(),
			title: title.into(),
			r#ref: title.to_lowercase().replace([' ', '-'], "_"),
			parents: parents.iter().map(|v| v.to_string()).collect(),
			created: 1,
			modified: 2,
			// A note's text names itself and its parents (docs/notes.md)
			value: notci::note::build(&notci::note::Note {
				title: title.into(),
				id: Some(id.into()),
				parents: parents.iter().map(|v| v.to_string()).collect(),
				..Default::default()
			}),
			value_hash: None,
		}
	}

	#[test]
	fn a_view_and_a_value_make_a_note() {
		let view = r#"{
			"id": "losab_barub",
			"created": 10,
			"modified": 20,
			"props": {
				"title": "Groceries",
				"ref": "groceries",
				"parents": ["fasib_gonad"]
			},
			"value_hash": "77"
		}"#;
		let n = Note::from_view(
			view,
			"# Groceries\n\nid: losab_barub\nparents: fasib_gonad\n".into(),
		)
		.unwrap();
		assert_eq!(n.id, "losab_barub");
		assert_eq!(n.title, "Groceries");
		assert_eq!(n.r#ref, "groceries");
		assert_eq!(n.parents, vec!["fasib_gonad".to_string()]);
		assert_eq!((n.created, n.modified), (10, 20));
		assert_eq!(n.value_hash.as_deref(), Some("77"));
		assert!(Note::from_view("not json", String::new()).is_none());
	}

	#[test]
	fn roots_and_children_follow_the_parent_edges() {
		let mut t = Tree::default();
		t.upsert(note("aaaaa_aaaaa", "Groceries", &[]));
		t.upsert(note("bbbbb_bbbbb", "Trip", &["aaaaa_aaaaa"]));
		t.upsert(note("ccccc_ccccc", "Cabin", &[
			"aaaaa_aaaaa",
			"bbbbb_bbbbb",
		]));

		let roots: Vec<&str> = t.roots().iter().map(|n| n.id.as_str()).collect();
		assert_eq!(roots, ["aaaaa_aaaaa"]);
		let kids: Vec<&str> = t
			.children_of("aaaaa_aaaaa")
			.iter()
			.map(|n| n.id.as_str())
			.collect();
		assert_eq!(kids, ["bbbbb_bbbbb", "ccccc_ccccc"]);
		assert!(t.has_children("bbbbb_bbbbb"));
		assert!(!t.has_children("ccccc_ccccc"));
	}

	#[test]
	fn an_invisible_parent_doesnt_orphan_a_note_downward() {
		let mut t = Tree::default();
		// Shared with us, but its parent isn't
		t.upsert(note("bbbbb_bbbbb", "Trip", &["zzzzz_zzzzz"]));
		let roots: Vec<&str> = t.roots().iter().map(|n| n.id.as_str()).collect();
		assert_eq!(roots, ["bbbbb_bbbbb"], "it surfaces at the mount root");
		// …and it goes back down the moment that parent shows up
		t.upsert(note("zzzzz_zzzzz", "Plans", &[]));
		let roots: Vec<&str> = t.roots().iter().map(|n| n.id.as_str()).collect();
		assert_eq!(roots, ["zzzzz_zzzzz"]);
		// …and back up when it leaves again
		t.remove("zzzzz_zzzzz");
		let roots: Vec<&str> = t.roots().iter().map(|n| n.id.as_str()).collect();
		assert_eq!(roots, ["bbbbb_bbbbb"]);
	}

	/// P1: the index is only worth having if it answers exactly what the
	/// scans it replaced answered. A few thousand random edge moves, seeded
	/// so a failure reproduces, judged against those very scans.
	#[test]
	fn the_edge_index_answers_what_the_scans_answered() {
		let pool = [
			"aaaaa", "bbbbb", "ccccc", "ddddd", "eeeee", "fffff", "ggggg",
		];
		let mut t = Tree::default();
		let mut seed: u64 = 0x5eed_1234_5678_9abc;
		let mut next = || {
			seed ^= seed << 13;
			seed ^= seed >> 7;
			seed ^= seed << 17;
			seed
		};
		for step in 0..4000u32 {
			let who = pool[(next() % pool.len() as u64) as usize];
			match next() % 4 {
				0 => t.remove(who),
				_ => {
					// Any subset of the pool as parents, self-edges and
					// invisible ids included
					let bits = next();
					let parents: Vec<&str> = pool
						.iter()
						.enumerate()
						.filter(|(i, _)| bits >> i & 1 == 1)
						.map(|(_, p)| *p)
						.collect();
					let mut n = note(who, who, &parents);
					n.created = next() % 5;
					t.upsert(n);
				},
			}
			// Everything the projection asks of the tree, both ways
			let by_index: Vec<&str> = t.roots().iter().map(|n| n.id.as_str()).collect();
			let by_scan: Vec<&str> = t.roots_by_scan().iter().map(|n| n.id.as_str()).collect();
			assert_eq!(by_index, by_scan, "roots, step {step}");
			for p in pool {
				assert_eq!(
					t.has_children(p),
					t.has_children_by_scan(p),
					"has_children({p}), step {step}"
				);
				let by_index: Vec<&str> =
					t.children_of(p).iter().map(|n| n.id.as_str()).collect();
				let by_scan: Vec<&str> = t
					.children_by_scan(p)
					.iter()
					.map(|n| n.id.as_str())
					.collect();
				assert_eq!(by_index, by_scan, "children_of({p}), step {step}");
			}
		}
	}

	/// Nothing is stirred that didn't move — the rebuild's whole saving is
	/// that a quiet event costs nothing.
	#[test]
	fn an_untouched_tree_stirs_nothing() {
		let mut t = Tree::default();
		t.upsert(note("aaaaa", "Groceries", &[]));
		t.upsert(note("bbbbb", "Trip", &["aaaaa"]));
		let stirred = t.take_stirred();
		assert!(stirred.roots);
		assert_eq!(stirred.ids.len(), 2);
		let quiet = t.take_stirred();
		assert!(quiet.ids.is_empty() && !quiet.roots);

		// A retitle stirs the note and nothing else
		t.upsert(note("bbbbb", "Cabin", &["aaaaa"]));
		let stirred = t.take_stirred();
		assert!(!stirred.roots, "the root's membership didn't move");
		assert_eq!(
			stirred.ids,
			["aaaaa".to_string(), "bbbbb".to_string()].into(),
			"the note and the parent whose listing holds it"
		);
	}
}
