//! The chunk room's model: notes as the mount sees them.
//!
//! Built entirely from views the app could also render — the Edit view
//! (`chunks/<id>`: props with `title`/`ref`/`parents`, timestamps) and the
//! value (`chunks/<id>/value`). The discipline rule from `docs/dacru.md`:
//! a field missing here means the view gets richer, never a dacru-special
//! endpoint.

use std::collections::BTreeMap;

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

/// Every note this mount can see. A `BTreeMap` so every walk is
/// deterministic — incumbency and readdir order must not depend on hash
/// seeds.
#[derive(Debug, Default)]
pub struct Tree {
	notes: BTreeMap<Id, Note>,
}

impl Tree {
	pub fn get(&self, id: &str) -> Option<&Note> { self.notes.get(id) }

	pub fn upsert(&mut self, note: Note) { self.notes.insert(note.id.clone(), note); }

	pub fn remove(&mut self, id: &str) { self.notes.remove(id); }

	pub fn take(&mut self, id: &str) -> Option<Note> { self.notes.remove(id) }

	pub fn len(&self) -> usize { self.notes.len() }

	pub fn ids(&self) -> impl Iterator<Item = &Id> { self.notes.keys() }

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
			.notes
			.values()
			.filter(|n| self.parents_of(&n.id).is_empty())
			.collect()
	}

	/// Children of `id`, sorted `(created, id)` so incumbency is stable
	pub fn children_of(&self, id: &str) -> Vec<&Note> {
		let mut children: Vec<&Note> = self
			.notes
			.values()
			.filter(|n| n.parents.iter().any(|p| p == id))
			.collect();
		children.sort_by_key(|n| (n.created, n.id.clone()));
		children
	}

	pub fn has_children(&self, id: &str) -> bool {
		self
			.notes
			.values()
			.any(|n| n.parents.iter().any(|p| p == id))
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
			value: format!("# {title}\n"),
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
		let n = Note::from_view(view, "# Groceries -> fasib_gonad\n".into()).unwrap();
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
	}
}
