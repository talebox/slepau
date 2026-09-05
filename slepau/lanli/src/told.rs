//! Told facts — what a person said about content, in their own words
//! (`docs/lanli.md`, "The look, told facts and search"). The fourth
//! dataset beside facts, judgments and proposals, and the one thing in
//! this crate that is **not regenerable**: nobody can re-derive "that's
//! grandma's lake trip" from bytes. It rides the savefile whole.
//!
//! Scoped like everything else: a person may only tell about content they
//! own (the rest of a request's hashes are silently dropped; none left is
//! a refusal), reads answer only what the asker owns, and a row is deleted
//! only by its author.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db::{B3, DB, quint_of};

/// The most a person can say in one row, chars.
pub const TEXT_MAX: usize = 2000;

/// One thing said.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Told {
	pub id: String,
	pub b3s: Vec<B3>,
	pub text: String,
	/// Who said it.
	pub by: String,
	/// Seconds since epoch.
	pub when: u64,
}

impl Told {
	/// The row as the doors show it.
	pub fn view(&self) -> Value {
		json!({
			"id": self.id,
			"b3s": self.b3s,
			"text": self.text,
			"by": self.by,
			"when": self.when,
		})
	}

	/// The row as a facet leaf carries it — what was said, by whom, when.
	pub fn leaf(&self) -> Value {
		json!({ "text": self.text, "by": self.by, "when": self.when })
	}
}

/// A stable-enough id: a quint of blake3 over who, when, what and about
/// what — the same statement twice in one second is one row, on purpose.
fn told_id(by: &str, when: u64, text: &str, b3s: &[B3]) -> String {
	let mut h = blake3::Hasher::new();
	h.update(by.as_bytes()).update(b"\x00");
	h.update(&when.to_le_bytes());
	h.update(text.as_bytes()).update(b"\x00");
	for b3 in b3s {
		h.update(b3.as_bytes()).update(b"\x00");
	}
	quint_of(&h.finalize().to_hex())
}

impl DB {
	pub fn told_len(&self) -> usize { self.told().len() }

	/// `POST /told` — says `text` about the hashes `user` owns. Hashes the
	/// user doesn't own are dropped silently; none left is the refusal.
	pub fn tell(
		&mut self,
		user: &str,
		b3s: &[B3],
		text: &str,
		now: u64,
	) -> Result<Told, String> {
		let text = text.trim();
		if text.is_empty() {
			return Err("Say something first.".into());
		}
		if text.chars().count() > TEXT_MAX {
			return Err(format!("Keep it under {TEXT_MAX} characters."));
		}
		let mut seen = BTreeSet::new();
		let b3s: Vec<B3> = b3s
			.iter()
			.filter(|b3| self.get(b3).is_some_and(|f| f.owners.contains(user)))
			.filter(|b3| seen.insert(b3.to_string()))
			.cloned()
			.collect();
		if b3s.is_empty() {
			return Err("None of that is yours to tell about.".into());
		}
		let row = Told {
			id: told_id(user, now, text, &b3s),
			b3s,
			text: text.to_string(),
			by: user.into(),
			when: now,
		};
		self.told_mut().insert(row.id.clone(), row.clone());
		Ok(row)
	}

	/// `GET /told?b3=` — everything said about one content the asker owns,
	/// oldest first.
	pub fn told_for(&self, user: &str, b3: &str) -> Vec<&Told> {
		if !self.get(b3).is_some_and(|f| f.owners.contains(user)) {
			return Vec::new();
		}
		let mut rows: Vec<&Told> = self
			.told()
			.values()
			.filter(|t| t.b3s.iter().any(|h| h == b3))
			.collect();
		rows.sort_by(|a, b| a.when.cmp(&b.when).then(a.id.cmp(&b.id)));
		rows
	}

	/// `DELETE /told/{id}` — the author takes it back. Answers whether the
	/// row was there at all; someone else's row is "not yours".
	pub fn untell(&mut self, user: &str, id: &str) -> Result<(), (bool, String)> {
		match self.told().get(id) {
			None => Err((false, "Nothing there.".into())),
			Some(t) if t.by != user => Err((true, "That's not yours to take back.".into())),
			Some(_) => {
				self.told_mut().remove(id);
				Ok(())
			},
		}
	}
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use super::*;
	use crate::db::Facts;

	fn db() -> DB {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		for (b3, owner) in [("aa", "anna"), ("bb", "anna"), ("cc", "bob")] {
			new.insert(b3.repeat(32), Facts {
				kind: "image".into(),
				name: format!("{b3}.jpg"),
				media: format!("id_{b3}"),
				owners: [owner.to_string()].into(),
				..Default::default()
			});
		}
		db.replace_facts(new);
		db
	}

	#[test]
	fn telling_is_scoped_to_what_you_own() {
		let mut db = db();
		let (a, b, c) = ("aa".repeat(32), "bb".repeat(32), "cc".repeat(32));
		// Bob's photo and a hash nobody has are dropped silently
		let row = db
			.tell(
				"anna",
				&[a.clone(), c.clone(), "ff".repeat(32), a.clone()],
				"  grandma's lake trip  ",
				7,
			)
			.unwrap();
		assert_eq!(row.b3s, [a.clone()], "only anna's, once");
		assert_eq!(row.text, "grandma's lake trip", "trimmed");
		assert_eq!((row.by.as_str(), row.when), ("anna", 7));
		assert!(row.id.contains('_'), "a quint: {}", row.id);
		// Nothing owned is a refusal, not an empty row
		assert!(db.tell("anna", &[c.clone()], "not mine", 8).is_err());
		assert!(db.tell("anna", &[b.clone()], "   ", 8).is_err());
		assert!(
			db.tell("anna", &[b.clone()], &"x".repeat(TEXT_MAX + 1), 8)
				.is_err()
		);
		assert_eq!(db.told_len(), 1);

		// Reads are scoped the same way
		assert_eq!(db.told_for("anna", &a).len(), 1);
		assert_eq!(db.told_for("bob", &a).len(), 0, "bob doesn't own it");
		assert_eq!(db.told_for("anna", &b).len(), 0, "nothing said about b");
	}

	#[test]
	fn only_the_author_takes_it_back_and_it_rides_the_savefile() {
		let mut db = db();
		let a = "aa".repeat(32);
		let row = db.tell("anna", &[a.clone()], "the lake", 7).unwrap();
		// Through the savefile: the row is still there — it can't be
		// re-derived from anything
		let json = serde_json::to_string(&db).unwrap();
		let mut loaded: DB = serde_json::from_str(&json).unwrap();
		assert_eq!(loaded.told_for("anna", &a)[0].text, "the lake");

		assert_eq!(
			loaded.untell("bob", &row.id).unwrap_err().0,
			true,
			"there, but not bob's"
		);
		assert!(loaded.untell("anna", &row.id).is_ok());
		assert_eq!(loaded.untell("anna", &row.id).unwrap_err().0, false);
		assert_eq!(loaded.told_len(), 0);
	}
}
