use std::collections::{HashMap, HashSet};

use common::utils::{
	REGEX_ACCESS, REGEX_PROPERTY, REGEX_TITLE, REGEX_USERNAME, standardize,
};
use log::error;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
	chunk::{Chunk, ChunkId},
	user_access::{Access, UserAccess},
};

/// One note: the record, and what line 1 and the `share:` lines extract
/// from it.
///
/// Plain data, on purpose. It carries no lock and no pointers to other
/// notes — the links live in [`super::graph::Graph`] as ids, and the
/// computed props (`modified` folded over children) are the graph's to
/// answer. A stored note sits behind an `Arc` and is never mutated; an
/// edit is a new one. See the graph's module doc for why.
#[derive(Debug, Default, Clone)]
pub struct DBChunk {
	chunk: Chunk,
	/// Statically extracted properties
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

	/// Fills props with extracted static values
	fn extract(&mut self) {
		// Clear previous
		self.props.clear();

		// Ref + Title + Parents
		if let Some(captures) = REGEX_TITLE.captures(&self.chunk.value) {
			if let Some(m) = captures.get(1) {
				self
					.props
					.insert("title".into(), json!(String::from(m.as_str())));
				self
					.props
					.insert("ref".into(), json!(standardize(m.as_str())));
			}
			if let Some(m) = captures.get(2) {
				let parents = m
					.as_str()
					.split(',')
					.filter_map(|v| {
						let v = v.trim();
						if v.is_empty() { None } else { Some(v.into()) }
					})
					.collect::<HashSet<String>>();
				self.props.insert("parents".into(), json!(parents));
			}
		}

		// Extract static properties
		for capture in REGEX_PROPERTY.captures_iter(&self.chunk.value) {
			if let Some(prop_name) = capture.get(1) {
				// Insert `<key>: <value>`, replace value with empty string if None
				self.props.insert(
					prop_name.as_str().into(),
					json!(capture.get(2).map(|m| m.as_str())),
				);
			}
		}

		// Extract static access
		let mut access: HashSet<UserAccess> = Default::default();
		extract_access(&self.chunk.value, &mut access);
		if !access.is_empty() {
			self.props.insert("access".to_string(), json!(access));
		}
	}

	/// The parents line 1 names, as ids — whether or not a note with that
	/// id exists. The graph resolves them.
	pub fn parent_ids(&self) -> Vec<ChunkId> {
		self
			.get_prop::<HashSet<String>>("parents")
			.unwrap_or_default()
			.iter()
			.filter_map(|id| id.parse().ok())
			.collect()
	}

	/// Rewrites the `access` prop and the `share:` lines behind it. Only
	/// meaningful on a note that hasn't been stored yet — a stored one is
	/// immutable, and this is how `del_chunk` builds the copy that drops a
	/// user's own access.
	pub fn r#override(&mut self, key: &str, value: Value) -> bool {
		let mut finish_up = || -> bool {
			self.props.insert(key.into(), value.clone());
			true
		};

		if key == "access" {
			if let Ok(uas) = serde_json::from_value::<HashSet<UserAccess>>(value.clone()) {
				let mut v = self.chunk.value.clone();
				v = REGEX_ACCESS.replace_all(v.as_str(), "").to_string();
				let uas = uas
					.into_iter()
					.map(|ua| format!("{} {:?}", ua.user, ua.access))
					.collect::<Vec<_>>()
					.join(", ");
				if !uas.is_empty() {
					v.push_str(format!("share: {uas}",).as_str());
				}

				self.chunk.value = v;

				return finish_up();
			}
		}
		false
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
					if self.get_prop::<HashSet<UserAccess>>("access") != other.get_prop("access") {
						print_err("access doesn't match");
						return false;
					}
					if self.get_prop::<Value>("parents") != other.get_prop("parents") {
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

pub fn extract_access(value: &str, access: &mut HashSet<UserAccess>) {
	for capture in REGEX_ACCESS.captures_iter(value) {
		if let Some(m) = capture.get(1) {
			m.as_str()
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
		let chunk = DBChunk::from((None, "# Testing\naccess:nina r", "john"));
		assert!(chunk.has_access(&"nina".into()));
		let chunk = DBChunk::from((None, "# Testing\naccess:nina w", "john"));
		assert!(chunk.has_access(&"nina".into()));
		assert!(chunk.has_access(&("nina", Access::Write).into()));
		let chunk = DBChunk::from((None, "# Testing\naccess:nina a", "john"));
		assert!(chunk.has_access(&"nina".into()));
		assert!(chunk.has_access(&("nina", Access::Write).into()));
		assert!(chunk.has_access(&("nina", Access::Admin).into()));
		assert!(chunk.has_access(&("john", Access::Owner).into()));
	}
}
