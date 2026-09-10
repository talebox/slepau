//! `GET /about?b3=` — one content, as the librarian sees it, for whoever
//! owns it (`docs/lanli.md`, "The look, told facts and search"): what the
//! look saw (`caption`, `tags`, `seen_text`, `people`, `when_guess`,
//! `look_kind`) and what people told it, newest first. Every field is
//! skipped when empty, so a box with no model still answers honestly —
//! the hash, the record and whatever was told.
//!
//! Scoped like `/told`: content the asker doesn't own is "nothing there",
//! same as content the librarian hasn't heard of.
//!
//! **Seam 3's gate lives here.** `when_guess` is a model's guess, worn as
//! a mark — the approximate band a pile like this one renders under.
//! A told `date` (`crate::told`, direct or through the group it covers)
//! outranks it on sight: the band dissolves the instant a person's word
//! lands, with no sweep and no model call, and comes back the instant
//! `DELETE /told/{id}` takes the word back. A person's word, and not a
//! housemate's — on a shared machine a folder belongs to everyone whose
//! files are in it, and a word only reaches the members its author owns
//! (`crate::told`, Ruling 3).

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::{
	db::{B3, DB, Facts},
	told::Told,
};

/// The band a content still wears, given what was told about it: a
/// model's guess (`Facts::when_guess`) stands until a person's date
/// lands, and comes back the instant that word is taken back. The one
/// rule `/about` and `/guesses` both render by — off rows the caller
/// already has, so nobody asks the told table twice for one answer.
fn guess_standing<'a>(f: &'a Facts, told: &[&Told]) -> Option<&'a str> {
	(!f.when_guess.is_empty() && !told.iter().any(|t| t.date.is_some()))
		.then_some(f.when_guess.as_str())
}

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
		// One ask, for both the rows below and the band above: `/about`
		// used to fetch told twice, here and again inside
		// `when_guess_for`, and each fetch walked the whole told table.
		// `told_for` answers oldest first; a person reads the latest word first
		let told_rows = self.told_for(user, b3);
		// The band dissolves the instant a person's date lands — no sweep,
		// no model call — and a taken-back told brings the guess right back
		if let Some(guess) = guess_standing(f, &told_rows) {
			out.insert("when_guess".into(), guess.into());
		}
		if !f.look_kind.is_empty() {
			out.insert("look_kind".into(), f.look_kind.as_str().into());
		}
		let told: Vec<Value> = told_rows
			.into_iter()
			.rev()
			.map(|t| {
				let mut row = json!({ "id": t.id, "text": t.text, "by": t.by, "when": t.when });
				let obj = row.as_object_mut().unwrap();
				if let Some(date) = &t.date {
					obj.insert("date".into(), json!(date));
				}
				if let Some(label) = &t.label {
					obj.insert("label".into(), json!(label));
				}
				if let Some(person) = &t.person {
					obj.insert("person".into(), json!(person));
				}
				row
			})
			.collect();
		if !told.is_empty() {
			out.insert("told".into(), Value::Array(told));
		}
		Some(Value::Object(out))
	}

	/// The approximate era a content still wears, when it does: a model's
	/// guess (`Facts::when_guess`), withdrawn the instant a told date lands
	/// for the asker to see — the same rule `about()` renders by, read
	/// fresh every time so a taken-back told brings the guess right back.
	/// `None` for anything not the asker's, never guessed, or already
	/// dated by a person's word.
	fn when_guess_for(&self, user: &str, b3: &str) -> Option<&str> {
		let f = self.get(b3).filter(|f| f.owners.contains(user))?;
		// The guess first: a content no model ever guessed at has no band
		// to lose, and asks nothing of told at all.
		if f.when_guess.is_empty() {
			return None;
		}
		guess_standing(f, &self.told_for(user, b3))
	}

	/// `POST /guesses` — the bulk sibling of `/about`'s `when_guess` field
	/// (a carried finding: the web bands a whole page of thumbnails by
	/// era, and one `/about` per thumbnail would be this door misused as
	/// a list). Scoped exactly like `/about`: an unowned hash, one never
	/// heard of, or one already dated by a told word is simply absent
	/// from the reply — never an error, never a placeholder.
	///
	/// One told lookup per thumbnail that has a band to lose, off the
	/// told index — where a page of 200 thumbnails used to walk the whole
	/// told table 200 times over, asking every row whether it covered
	/// this hash and walking a targeted group's members linearly to
	/// answer. The band and `/about`'s are the same rule read the same
	/// way ([`guess_standing`]), never a second opinion.
	pub fn guesses(&self, user: &str, b3s: &[B3]) -> BTreeMap<B3, String> {
		b3s
			.iter()
			.filter_map(|b3| Some((b3.clone(), self.when_guess_for(user, b3)?.to_string())))
			.collect()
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

	/// **The seam 3 gate**: "summer 1999 at the lake" typed on the band
	/// dates 27 scans (three stand in) and the band dissolves;
	/// `DELETE /told/{id}` takes it back and the next render forgets —
	/// with no model call, no sweep, just `about()` reading `told` fresh.
	#[test]
	fn a_dated_correction_dissolves_the_when_guess_band_and_undoing_it_restores() {
		use crate::db::DirInfo;

		let mut db = DB::default();
		let mut new = BTreeMap::new();
		for id in ["s1", "s2", "s3"] {
			new.insert(id.repeat(32), Facts {
				kind: "image".into(),
				name: format!("{id}.jpg"),
				media: format!("id_{id}"),
				owners: ["anna".to_string()].into(),
				when_guess: "1990s".into(),
				..Default::default()
			});
		}
		db.replace_facts(new);
		let group = "hosts/laptop/scans".to_string();
		let mut dirs = BTreeMap::new();
		dirs.insert(group.clone(), DirInfo {
			files: ["s1", "s2", "s3"].iter().map(|s| s.repeat(32)).collect(),
			..Default::default()
		});
		db.set_dirs(dirs);

		let members: Vec<String> = ["s1", "s2", "s3"].iter().map(|s| s.repeat(32)).collect();
		for b3 in &members {
			assert_eq!(
				db.about("anna", b3).unwrap()["when_guess"],
				"1990s",
				"the band, before anyone's said a word"
			);
		}

		let row = db
			.correct(
				"anna",
				&[],
				Some(&group),
				"summer 1999 at the lake",
				Default::default(),
				9,
			)
			.unwrap();
		db.read_into("anna", &row.id, crate::when::Reading {
			date: Some("1999".into()),
			place: None,
			note: "at the lake".into(),
		})
		.unwrap();

		for b3 in &members {
			let v = db.about("anna", b3).unwrap();
			assert!(v.get("when_guess").is_none(), "{b3}: the band dissolved");
			assert_eq!(v["told"][0]["date"], "1999", "{b3}");
			assert_eq!(v["told"][0]["text"], "at the lake", "{b3}");
		}

		db.untell("anna", &row.id).unwrap();
		for b3 in &members {
			assert_eq!(
				db.about("anna", b3).unwrap()["when_guess"],
				"1990s",
				"{b3}: the next render forgets, and the guess is back"
			);
		}
	}

	/// **Ruling 3 at the door.** A band is a person's own to lose. A
	/// folder on a shared machine belongs to everyone whose files sit in
	/// it, so anna's date used to dissolve bob's band and her sentence
	/// used to render under his thumbnail; now her word reaches the
	/// members she owns, the one they share hears them both, and bob's
	/// own files keep their guess until bob says something.
	///
	/// And `/guesses` answers exactly what `/about` answers — the bulk
	/// sibling reads the one rule, off the one told lookup, never a
	/// second opinion.
	#[test]
	fn a_housemates_date_never_dissolves_your_band_and_guesses_agrees_with_about() {
		use crate::db::DirInfo;

		let mut db = DB::default();
		let mut new = BTreeMap::new();
		for (id, owners) in [
			("s1", ["anna"].as_slice()),
			("s2", ["bob"].as_slice()),
			("s3", ["anna", "bob"].as_slice()),
		] {
			new.insert(id.repeat(32), Facts {
				kind: "image".into(),
				name: format!("{id}.jpg"),
				media: format!("id_{id}"),
				owners: owners.iter().map(|o| o.to_string()).collect(),
				when_guess: "1990s".into(),
				..Default::default()
			});
		}
		db.replace_facts(new);
		let group = "hosts/shared/photos".to_string();
		let mut dirs = BTreeMap::new();
		dirs.insert(group.clone(), DirInfo {
			files: ["s1", "s2", "s3"].iter().map(|s| s.repeat(32)).collect(),
			..Default::default()
		});
		db.set_dirs(dirs);
		let all: Vec<B3> = ["s1", "s2", "s3"].iter().map(|s| s.repeat(32)).collect();

		let row = db
			.correct(
				"anna",
				&[],
				Some(&group),
				"summer 1999 at the lake",
				Default::default(),
				9,
			)
			.unwrap();
		db.read_into("anna", &row.id, crate::when::Reading {
			date: Some("1999".into()),
			place: None,
			note: "at the lake".into(),
		})
		.unwrap();

		let hers = db.about("anna", &all[0]).unwrap();
		assert!(
			hers.get("when_guess").is_none(),
			"her word, her band: {hers}"
		);
		let his = db.about("bob", &all[1]).unwrap();
		assert_eq!(his["when_guess"], "1990s", "his band stands: {his}");
		assert!(
			his.get("told").is_none(),
			"and her sentence never renders on his file: {his}"
		);
		let shared = db.about("bob", &all[2]).unwrap();
		assert!(
			shared.get("when_guess").is_none(),
			"the one they both own is dated for both: {shared}"
		);
		assert_eq!(shared["told"][0]["date"], "1999");

		// The bulk sibling agrees, for everyone who asks, on every hash —
		// including the ones that aren't theirs to be told about at all
		for user in ["anna", "bob"] {
			let bulk = db.guesses(user, &all);
			for b3 in &all {
				let one = db
					.about(user, b3)
					.and_then(|v| v["when_guess"].as_str().map(str::to_string));
				assert_eq!(bulk.get(b3).cloned(), one, "{user} {b3}");
			}
		}
		assert_eq!(
			db.guesses("bob", &all),
			[(all[1].clone(), "1990s".to_string())].into(),
			"his own, still banded"
		);
		assert!(db.guesses("anna", &all).is_empty(), "hers are all dated");

		// Taken back, every band comes back
		db.untell("anna", &row.id).unwrap();
		assert_eq!(db.guesses("anna", &all).len(), 2, "s1 and s3 are hers");
		assert_eq!(db.guesses("bob", &all).len(), 2, "s2 and s3 are his");
	}
}
