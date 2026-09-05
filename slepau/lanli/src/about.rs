//! `GET /about?b3=` — one content, as the librarian sees it, for whoever
//! owns it (`docs/lanli.md`, "The look, told facts and search"): what the
//! look saw (`caption`, `tags`, `seen_text`, `people`, `when_guess`,
//! `look_kind`) and what people told it, newest first. Every field is
//! skipped when empty, so a box with no model still answers honestly —
//! the hash, the record and whatever was told.
//!
//! Scoped like `/told`: content the asker doesn't own is "nothing there",
//! same as content the librarian hasn't heard of.

use serde_json::{Map, Value, json};

use crate::db::DB;

impl DB {
	/// The librarian's view of one content the asker owns; `None` when it
	/// isn't theirs, or isn't known at all.
	pub fn about(&self, user: &str, b3: &str) -> Option<Value> {
		let f = self.get(b3).filter(|f| f.owners.contains(user))?;
		let mut out = Map::new();
		out.insert("b3".into(), b3.into());
		out.insert("media".into(), f.media.as_str().into());
		if !f.caption.is_empty() {
			out.insert("caption".into(), f.caption.as_str().into());
		}
		if !f.tags.is_empty() {
			out.insert("tags".into(), json!(f.tags));
		}
		if !f.seen_text.is_empty() {
			out.insert("seen_text".into(), f.seen_text.as_str().into());
		}
		if !f.tagged.is_empty() {
			out.insert("tagged".into(), f.tagged.as_str().into());
		}
		if !f.heard.is_empty() {
			out.insert("heard".into(), f.heard.as_str().into());
		}
		if let Some(people) = f.people {
			out.insert("people".into(), people.into());
		}
		if !f.when_guess.is_empty() {
			out.insert("when_guess".into(), f.when_guess.as_str().into());
		}
		if !f.look_kind.is_empty() {
			out.insert("look_kind".into(), f.look_kind.as_str().into());
		}
		// `told_for` answers oldest first; a person reads the latest word first
		let told: Vec<Value> = self
			.told_for(user, b3)
			.into_iter()
			.rev()
			.map(|t| json!({ "id": t.id, "text": t.text, "by": t.by, "when": t.when }))
			.collect();
		if !told.is_empty() {
			out.insert("told".into(), Value::Array(told));
		}
		Some(Value::Object(out))
	}
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use super::*;
	use crate::db::Facts;

	#[test]
	fn about_is_scoped_and_skips_what_is_empty() {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		let (a, b) = ("aa".repeat(32), "bb".repeat(32));
		new.insert(a.clone(), Facts {
			kind: "image".into(),
			name: "IMG_0001.jpg".into(),
			media: "id_aa".into(),
			owners: ["anna".to_string()].into(),
			caption: "A paddle boat floats on a lake.".into(),
			tags: vec!["lake".into(), "boat".into()],
			people: Some(2),
			when_guess: "1990s".into(),
			look_kind: "photo".into(),
			..Default::default()
		});
		// Never looked at — only the hash and the record answer
		new.insert(b.clone(), Facts {
			kind: "image".into(),
			name: "bare.jpg".into(),
			media: "id_bb".into(),
			owners: ["anna".to_string()].into(),
			..Default::default()
		});
		db.replace_facts(new);
		db.tell("anna", &[a.clone()], "the lake", 7).unwrap();
		db.tell("anna", &[a.clone()], "grandma rowing", 9).unwrap();

		let v = db.about("anna", &a).unwrap();
		assert_eq!(v["b3"], a);
		assert_eq!(v["media"], "id_aa");
		assert_eq!(v["caption"], "A paddle boat floats on a lake.");
		assert_eq!(v["tags"], json!(["lake", "boat"]));
		assert_eq!(v["people"], 2);
		assert_eq!(v["when_guess"], "1990s");
		assert_eq!(v["look_kind"], "photo");
		assert!(v.get("seen_text").is_none(), "empty is skipped: {v}");
		let told = v["told"].as_array().unwrap();
		assert_eq!(told.len(), 2);
		assert_eq!(told[0]["text"], "grandma rowing", "newest first");
		assert_eq!(told[0]["by"], "anna");
		assert!(told[0]["id"].as_str().is_some());

		let bare = db.about("anna", &b).unwrap();
		assert_eq!(bare, json!({ "b3": b, "media": "id_bb" }));

		assert!(db.about("bob", &a).is_none(), "not bob's");
		assert!(
			db.about("anna", &"ff".repeat(32)).is_none(),
			"never heard of it"
		);
	}
}
