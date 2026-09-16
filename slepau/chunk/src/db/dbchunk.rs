use std::collections::{HashMap, HashSet};

use common::{
	note::{self, Note},
	utils::{REGEX_USERNAME, standardize},
};
use log::error;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
	chunk::{Chunk, ChunkId},
	user_access::{Access, UserAccess},
	view::CONFLICT_OF,
};

/// One note: the record, and what its text says it is.
///
/// Plain data, on purpose. It carries no lock and no pointers to other
/// notes — the links live in [`super::graph::Graph`] as ids, and the
/// computed props (`modified` folded over children) are the graph's to
/// answer. A stored note sits behind an `Arc` and is never mutated; an
/// edit is a new one. See the graph's module doc for why.
#[derive(Debug, Default, Clone)]
pub struct DBChunk {
	chunk: Chunk,
	/// The fields [`common::note`] reads out of the text — line 1's title,
	/// the body, and the block's typed lines. `None` for a value that is no
	/// note (a draft has no fields to read).
	note: Option<Note>,
	/// The same fields as JSON, which is what a view carries: the derived
	/// `title`/`ref`, the parent ids, the access set, and every ordinary
	/// prop — the block's, and only the block's. A prop-shaped line in the
	/// body is the human's prose (`docs/notes.md`: the whole-value scan
	/// went away in v2, because a typed `title:` used to shadow the
	/// heading's and a typed `parents:` silently emptied the graph).
	props: HashMap<String, Value>,
}

impl<T: Into<Chunk>> From<T> for DBChunk {
	fn from(chunk: T) -> Self {
		let mut v = Self {
			chunk: chunk.into(),
			..Default::default()
		};
		v.extract();
		v
	}
}

impl DBChunk {
	pub fn chunk(&self) -> &Chunk { &self.chunk }
	pub fn set_owner(&mut self, owner: String) { self.chunk.owner = owner; }

	/// The note as its text has it, when it is one.
	pub fn note(&self) -> Option<&Note> { self.note.as_ref() }

	/// The body: the note with line 1 and the block taken off — what a
	/// field client edits and what the tidier renders, so neither ever
	/// holds the block (`docs/notes.md`, "Views carry the fields").
	pub fn body(&self) -> String {
		self
			.note
			.as_ref()
			.map(|note| note.body.clone())
			.unwrap_or_default()
	}

	/// The `id:` the text claims, as written. Never validated here:
	/// believing a claim is the door's business ([`claim_error`]).
	pub fn claim(&self) -> Option<&str> {
		self.note.as_ref().and_then(|note| note.id.as_deref())
	}

	/// Fills props with the fields the note's text carries
	fn extract(&mut self) {
		// Clear previous
		self.props.clear();
		self.note = None;

		let Some(note) = note::extract(&self.chunk.value) else {
			return; // no line 1, no fields: a draft
		};

		// Ordinary props, from the block and nowhere else. A derived key in
		// there is text that happens to look like a prop — `Note::prop` has
		// no answer for it, and neither does this map.
		for (key, value) in &note.props {
			if note::DERIVED.contains(&key.as_str()) {
				continue;
			}
			self.props.insert(key.clone(), json!(value));
		}

		// Title and ref, from line 1 and never from text
		self
			.props
			.insert("title".into(), json!(note.title.as_str()));
		self
			.props
			.insert("ref".into(), json!(standardize(&note.title)));

		// The reserved lines a client reads as fields, typed: the marker the
		// conflicts inbox keys off, and the parent ids. (`id` is not one — a
		// claim is the door's business and nothing renders it.)
		if let Some(original) = &note.conflict_of {
			self.props.insert(CONFLICT_OF.into(), json!(original));
		}
		if !note.parents.is_empty() {
			self.props.insert("parents".into(), json!(note.parents));
		}

		// The access lines, typed: `share: nina w` is a field, not prose
		let mut access: HashSet<UserAccess> = Default::default();
		extract_access(&note.access, &mut access);
		if !access.is_empty() {
			self.props.insert("access".to_string(), json!(access));
		}

		self.note = Some(note);
	}

	/// The parents the block names, as ids — whether or not a note with that
	/// id exists. The graph resolves them.
	pub fn parent_ids(&self) -> Vec<ChunkId> {
		self
			.note
			.as_ref()
			.map(|note| {
				note
					.parents
					.iter()
					.filter_map(|id| id.parse().ok())
					.collect()
			})
			.unwrap_or_default()
	}

	/// Rewrites the access prop and the `share:` lines behind it. Only
	/// meaningful on a note that hasn't been stored yet — a stored one is
	/// immutable, and this is how `del_chunk` builds the copy that drops a
	/// user's own access.
	///
	/// The lines are *splices* into the block: everything the write didn't
	/// come for — the claim, the parents, the other props — is copied
	/// byte for byte, and the block never round-trips through a map.
	pub fn r#override(&mut self, key: &str, value: Value) -> bool {
		if key != "access" {
			return false;
		}
		let Ok(users) = serde_json::from_value::<HashSet<UserAccess>>(value) else {
			return false;
		};
		let Some(value) = shares(&self.chunk.value, &users) else {
			return false;
		};
		self.chunk.value = value;
		self.extract();
		true
	}

	/// Gets users with access to this note, including the owner
	pub fn access_users(&self) -> HashSet<String> {
		self.access().into_iter().map(|ua| ua.user).collect()
	}
	fn access(&self) -> HashSet<UserAccess> {
		let mut access = self
			.get_prop::<HashSet<UserAccess>>("access")
			.unwrap_or_default();
		access.insert((self.chunk.owner.clone(), Access::Owner).into());
		access
	}
	/// Used to find out who has to be notified that access was changed for them
	///
	/// Calculates the difference in users with access between this/other chunk.
	///
	/// Other could be None if deletion/creation is happening
	pub fn access_diff(&self, other: Option<&Self>) -> HashSet<String> {
		let access = self.access();
		let access_other = other.map(|v| v.access()).unwrap_or_default();

		access
			.symmetric_difference(&access_other)
			.map(|v| v.user.clone())
			.collect()
	}
	/// Gets a static property.
	pub fn get_prop<T: for<'de> Deserialize<'de>>(&self, v: &str) -> Option<T> {
		self
			.props
			.get(v)
			.and_then(|v| serde_json::from_value(v.clone()).ok())
	}
	pub fn props(&self) -> Vec<(String, Value)> {
		self
			.props
			.iter()
			.map(|(k, v)| (k.clone(), v.clone()))
			.collect()
	}

	/// Checks if user has X access. Always returns true if user is the owner.
	pub fn has_access(&self, ua: &UserAccess) -> bool {
		if self.chunk.owner == ua.user {
			return true;
		}
		if let Some(access) = self.get_prop::<HashSet<UserAccess>>("access")
		// For when groups/inheritance is implemented
		{
			access.contains(ua)
		} else {
			false
		}
	}
	pub fn is_public(&self) -> bool {
		self
			.get_prop::<HashSet<UserAccess>>("access")
			.map(|access| access.contains(&"public".into()))
			.unwrap_or(false)
	}
	///
	/// Returns highest access user is allowed for this chunk
	///
	pub fn highest_access(&self, user: &str) -> Option<Access> {
		if self.chunk.owner == user {
			return Some(Access::Owner);
		}
		self
			.get_prop::<HashSet<UserAccess>>("access")
			.and_then(|access| {
				let mut access: Vec<Access> = access
					.into_iter()
					.filter_map(|ua| {
						if ua.user == user {
							Some(ua.access)
						} else {
							None
						}
					})
					.collect();
				access.sort();
				access.reverse(); // To get highest access
				access.first().cloned()
			})
	}
	///
	/// Enforces security rules when updating a DBChunk
	///
	pub fn try_clone_to(&self, other: &mut Self, user: &str) -> bool {
		let print_err = |s| {
			error!("Cant clone {}, {}", self.chunk().id, s);
		};

		{
			// Copy things
			other.chunk.created = self.chunk.created;
			other.chunk.owner = self.chunk.owner.clone();
			if self.chunk != other.chunk {
				print_err("changing chunk's immutable data not allowed");
				return false;
			}
		}

		{
			// Perform security checks
			if self.chunk.owner == user {
				return true;
			}
			if let Some(access) = self.get_prop::<HashSet<UserAccess>>("access") {
				if access.contains(&(user.to_string(), Access::Admin).into()) {
					// Admins can change anything too
					// Not quite, they still have to be admins, to prevent them removing their own access by mistake
					return other.has_access(&(user.to_string(), Access::Admin).into());
				} else if access.contains(&(user.to_string(), Access::Write).into()) {
					// Write users can change anything... but access and parents.
					//
					// Not the title. A title is the words on line 1 — the note's
					// own first sentence, and the thing you fix a typo in. It used
					// to be locked with the two below it because it shares their
					// line, and the cost was not a refusal anybody could see: the
					// editor is a whole-value write, so retyping a heading in a
					// note shared to you failed with a bare AuthError while the
					// screen said "Saved". Access is permission and parents is
					// where the note lives in somebody else's tree; both stay. The
					// heading is just writing, which is what `w` grants.
					//
					// Both of them live in the block now, and both are *extracted
					// from it*: under v1 this read a whole-value scan, where a
					// typed `parents:` line anywhere in the prose emptied the set
					// and let a `w` writer move the note for free; and v1's
					// parents prop was a `HashSet` that reached JSON in whatever
					// order it iterated, so the same set could compare unequal to
					// itself. Two sets, compared as sets, read out of the block.
					if self.get_prop::<HashSet<UserAccess>>("access")
						!= other.get_prop::<HashSet<UserAccess>>("access")
					{
						print_err("access doesn't match");
						return false;
					}
					if self.get_prop::<HashSet<String>>("parents")
						!= other.get_prop::<HashSet<String>>("parents")
					{
						print_err("parents dont match");
						return false;
					}
					return true;
				}
			}
		}

		false
	}
}

/// **A field-shaped write** — the fields a client changed, and the base it
/// changed them from (`docs/notes.md`, "Writes are field-shaped").
///
/// The web and the app never assemble a note: they send this, and the server
/// splices it into the note the value already is, so `id:`, `conflict_of:`,
/// the shares and every prop nobody edited survive a save the client never
/// held. What a patch cannot do is what a whole-value write could: lose a
/// field by not sending it.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Patch {
	/// Line 1's words, minus the `# `
	pub title: Option<String>,
	/// The body, whole — the region between line 1 and the block
	pub body: Option<String>,
	/// The parent ids, exactly as they should stand
	pub parents: Option<Vec<String>>,
	/// The `value_hash` these fields were edited from. Absent is a create;
	/// a patch of a note that exists without one is refused, because an
	/// edit that names no version is an overwrite.
	pub base: Option<String>,
}

impl Patch {
	/// The value these fields make of `id`, out of the note standing there
	/// (or out of nothing at all, for a birth).
	///
	/// A title or a parents list is a *splice* into the text: line 1 or the
	/// one block line changes and every other byte — body, claim, the
	/// props the editor was never shown — is copied. A body is the region
	/// between line 1 and the block, so replacing it rebuilds the note from
	/// its fields ([`common::note::build`]), and that is the one edit that
	/// can move a block line: canonical order, no byte lost.
	pub fn apply(&self, id: ChunkId, current: Option<&str>) -> Result<String, String> {
		for parent in self.parents.iter().flatten() {
			if parent.parse::<ChunkId>().is_err() {
				return Err(format!(
					"'{parent}' is not a note id, so it can't be a parent. Nothing \
					 was changed."
				));
			}
		}
		let Some(current) = current else {
			// A birth. The path named the id and the note says so, which is
			// the whole of what a claim is.
			let Some(title) = &self.title else {
				return Err(
					"A new note needs a title, and this patch doesn't name one. \
					 Nothing was changed."
						.into(),
				);
			};
			return Ok(note::build(&Note {
				title: title.clone(),
				body: self.body.clone().unwrap_or_default(),
				id: Some(id.to_quint()),
				parents: self.parents.clone().unwrap_or_default(),
				..Default::default()
			}));
		};
		let unreadable = || {
			format!(
				"{id}'s text isn't a note, so there are no fields to patch. \
				 Nothing was changed."
			)
		};
		match &self.body {
			Some(body) => {
				let mut note = note::extract(current).ok_or_else(unreadable)?;
				note.body = body.clone();
				if let Some(title) = &self.title {
					note.title = title.clone();
				}
				if let Some(parents) = &self.parents {
					note.parents = parents.clone();
				}
				Ok(note::build(&note))
			},
			None => {
				let mut value = current.to_string();
				if let Some(title) = &self.title {
					value = note::set_title(&value, title).ok_or_else(unreadable)?;
				}
				if let Some(parents) = &self.parents {
					value = note::set_parents(&value, parents).ok_or_else(unreadable)?;
				}
				Ok(value)
			},
		}
	}
}

/// **Every stored note's text names its own id** (`docs/notes.md`,
/// "Identity"), and this is the sentence a write that doesn't earns.
///
/// `None` means the claim is there and agrees with the record. Anything else
/// is a refusal, in the house's own voice, at every door a value comes
/// through — a claim-less value is a bug and not a legacy caller, because
/// there is no old data to be lenient about.
pub fn claim_error(value: &str, id: ChunkId) -> Option<String> {
	let id = id.to_quint();
	match note::extract(value).and_then(|note| note.id) {
		Some(claim) if claim == id => None,
		Some(claim) => Some(format!(
			"This note says it is '{claim}', but it's being written as '{id}'. A \
			 note's id is its own, and a copy keeps the id it was born with. \
			 Nothing was changed."
		)),
		None => Some(format!(
			"This note doesn't say which note it is. Every note's block carries \
			 its own id — add 'id: {id}' to the block at the end. Nothing was \
			 changed."
		)),
	}
}

/// The `id:` a value claims, as written — `None` for a value that is no note.
pub fn claim_of(value: &str) -> Option<String> {
	note::extract(value).and_then(|note| note.id)
}

/// Writes the block's access lines to say exactly `users`: every `share:`/
/// `access:` line goes, and one line takes their place. An empty set leaves
/// none at all.
///
/// Sorted before it is written, and that is not cosmetic: the same set put in
/// two orders is two different values, and these bytes feed `fnv1a` bases,
/// `Edit.value_hash` and `conflict_id` — a `HashSet`'s iteration order differs
/// between two boxes, so one user's order would be two replicas' two values.
fn shares(value: &str, users: &HashSet<UserAccess>) -> Option<String> {
	let mut out = value.to_string();
	for key in ["share", "access"] {
		out = note::remove_prop(&out, key)?;
	}
	if users.is_empty() {
		return Some(out);
	}
	let mut users = users.iter().collect::<Vec<_>>();
	users.sort();
	let list = users
		.iter()
		.map(|ua| format!("{} {:?}", ua.user, ua.access))
		.collect::<Vec<_>>()
		.join(", ");
	note::set_prop(&out, "share", &list)
}

/// **The block's access lines, typed.** One entry per line, as written —
/// `nina w, poca a` — and this is where the words become rights: `r`/`w`/`a`
/// or the long spellings, a write or an admin implying the read beneath it.
/// Anything else is refused with a log line, not a guess.
///
/// The entries come from [`common::note::Note::access`], so a `share:` line is
/// only ever read out of the block: prose in the body that happens to look
/// like one is prose (`docs/notes.md`).
pub fn extract_access(entries: &[String], access: &mut HashSet<UserAccess>) {
	for entry in entries {
		entry
			.to_lowercase()
			.split(',')
			.filter_map(|ua| {
				let user_access = ua
					.trim()
					.split(' ')
					.filter_map(|v| {
						let o = v.trim();
						if o.is_empty() { None } else { Some(o) }
					})
					.map(|v| v.trim())
					.collect::<Vec<_>>();
				if user_access.len() < 2 {
					error!("user_access piece '{}' was parsed to length < 2?", ua);
					return None;
				}
				if !REGEX_USERNAME.is_match(user_access[0]) {
					error!(
						"user_access user '{}' doesn't match user regex?",
						user_access[0]
					);
					return None;
				}
				let (user, access) = (user_access[0], user_access[1]);
				Some(UserAccess::from((
					user,
					if access == "r" || access == "read" {
						Access::Read
					} else if access == "w" || access == "write" {
						Access::Write
					} else if access == "a" || access == "admin" {
						Access::Admin
					} else {
						error!("access was {access}, but should only be r/w/a/read/write/admin");
						return None;
					},
				)))
			})
			.for_each(|ua| {
				access.insert(ua.clone());
				// Duplicating accesses
				if ua.access == Access::Write || ua.access == Access::Admin {
					access.insert((ua.user.clone(), Access::Read).into());
				}
				if ua.access == Access::Admin {
					access.insert((ua.user, Access::Write).into());
				}
			});
	}
}

#[cfg(test)]
mod tests {

	use super::DBChunk;
	use crate::db::user_access::Access;

	#[test]
	fn test() {
		let chunk = DBChunk::from((None, "# Testing\n", "john"));
		assert!(chunk.has_access(&"john".into()));
		assert!(!chunk.has_access(&"nina".into()));
		let chunk = DBChunk::from((None, "# Testing\n\nshare: nina r\n", "john"));
		assert!(chunk.has_access(&"nina".into()));
		let chunk = DBChunk::from((None, "# Testing\n\nshare: nina w\n", "john"));
		assert!(chunk.has_access(&"nina".into()));
		assert!(chunk.has_access(&("nina", Access::Write).into()));
		let chunk = DBChunk::from((None, "# Testing\n\nshare: nina a\n", "john"));
		assert!(chunk.has_access(&"nina".into()));
		assert!(chunk.has_access(&("nina", Access::Write).into()));
		assert!(chunk.has_access(&("nina", Access::Admin).into()));
		assert!(chunk.has_access(&("john", Access::Owner).into()));
	}
}
