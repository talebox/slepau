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
//!
//! **Seam 3** (`docs/lanli.md`, "Corrections") adds structure: a told may
//! target a whole group instead of naming every member (the 27-scan gate
//! — "summer 1999 at the lake" dates a pile in one word, not one per
//! scan), and may carry a `date`/`label`/`person` the reader (`crate::
//! when`) pulled out of the sentence, on top of the words themselves.
//! None of it is ever applied anywhere: a date rides back to the caller
//! to PATCH into media, as the person, with the person's own token —
//! lanli holds no pen (`docs/lanli.md`'s refusals; `docs/kurji.md`'s
//! write-semantics table).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
	db::{B3, DB, quint_of},
	groups::Group,
};

/// The most a person can say in one row, chars.
pub const TEXT_MAX: usize = 2000;

/// One thing said. `b3s` is empty for a group-targeted correction — the
/// group, not the day's 27 scans one by one, is what a person names.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Told {
	pub id: String,
	pub b3s: Vec<B3>,
	/// A whole group, targeted at once — the alternative to `b3s`, never
	/// both. Resolved against the live groups at read time; never
	/// persisted membership, so a group that grows after the word still
	/// carries it.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub group: Option<String>,
	pub text: String,
	/// A date the reader found in the sentence, or a person typed
	/// directly — the caller's cue to PATCH media's `taken`, never
	/// applied here.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub date: Option<String>,
	/// A topic the reader found ("put it in finances/taxes") or a person
	/// named directly.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub label: Option<String>,
	/// A name on the record ("Rosa is in this one") — pull-only, told,
	/// never a model's guess (`docs/faces.md`).
	#[serde(skip_serializing_if = "Option::is_none")]
	pub person: Option<String>,
	/// A hand move's own path — `filed by hand → <path>`, the strongest
	/// word there is. Not written by any door yet; the shape rides ahead
	/// of the mount's own seam.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub hand: Option<String>,
	/// Who said it.
	pub by: String,
	/// Seconds since epoch.
	pub when: u64,
}

impl Told {
	/// The row as the doors show it.
	pub fn view(&self) -> Value {
		let mut v = json!({
			"id": self.id,
			"b3s": self.b3s,
			"text": self.text,
			"by": self.by,
			"when": self.when,
		});
		let obj = v.as_object_mut().unwrap();
		if let Some(group) = &self.group {
			obj.insert("group".into(), json!(group));
		}
		if let Some(date) = &self.date {
			obj.insert("date".into(), json!(date));
		}
		if let Some(label) = &self.label {
			obj.insert("label".into(), json!(label));
		}
		if let Some(person) = &self.person {
			obj.insert("person".into(), json!(person));
		}
		if let Some(hand) = &self.hand {
			obj.insert("hand".into(), json!(hand));
		}
		v
	}

	/// The row as a facet leaf carries it — what was said, by whom, when.
	pub fn leaf(&self) -> Value {
		json!({ "text": self.text, "by": self.by, "when": self.when })
	}

	/// Does this row say something about `b3` — named directly, or as a
	/// member of the group it targets (resolved live: a group grows, and
	/// the word it stands under still covers the new arrivals)?
	pub fn covers(&self, b3: &str, groups: &BTreeMap<String, Group>) -> bool {
		if self.b3s.iter().any(|h| h == b3) {
			return true;
		}
		self
			.group
			.as_deref()
			.and_then(|g| groups.get(g))
			.is_some_and(|g| g.members.iter().any(|m| m == b3))
	}
}

/// A stable-enough id: a quint of blake3 over who, when, what and about
/// what — the same statement twice in one second is one row, on purpose.
fn told_id(by: &str, when: u64, text: &str, b3s: &[B3], group: Option<&str>) -> String {
	let mut h = blake3::Hasher::new();
	h.update(by.as_bytes()).update(b"\x00");
	h.update(&when.to_le_bytes());
	h.update(text.as_bytes()).update(b"\x00");
	for b3 in b3s {
		h.update(b3.as_bytes()).update(b"\x00");
	}
	if let Some(g) = group {
		h.update(g.as_bytes()).update(b"\x00");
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
			id: told_id(user, now, text, &b3s, None),
			b3s,
			text: text.to_string(),
			by: user.into(),
			when: now,
			..Default::default()
		};
		self.told_mut().insert(row.id.clone(), row.clone());
		Ok(row)
	}

	/// `POST /correct` — a told that says what it is, on explicit hashes
	/// or a whole group at once (`b3s | group` — never both; a group wins
	/// when named). `reading` is the `/when` reader's own output, when the
	/// model had one to offer — an enhancement, never a requirement: with
	/// no reading (no model configured, or a reply that wasn't the shape),
	/// the sentence still lands as a plain told, exactly like `/told`
	/// would have kept it. Never applies a date or a label anywhere:
	/// lanli holds no pen, and the caller PATCHes media itself, as the
	/// person, when `date` comes back.
	pub fn correct(
		&mut self,
		user: &str,
		b3s: &[B3],
		group: Option<&str>,
		text: &str,
		label: Option<&str>,
		reading: Option<crate::when::Reading>,
		now: u64,
	) -> Result<Told, String> {
		let text = text.trim();
		if text.is_empty() {
			return Err("Say something first.".into());
		}
		if text.chars().count() > TEXT_MAX {
			return Err(format!("Keep it under {TEXT_MAX} characters."));
		}
		let (target_b3s, target_group): (Vec<B3>, Option<String>) = match group {
			Some(g) => {
				let owns = self
					.groups()
					.get(g)
					.ok_or_else(|| "That group's gone — try the file itself.".to_string())?
					.owners
					.contains(user);
				if !owns {
					return Err("None of that is yours to tell about.".into());
				}
				(Vec::new(), Some(g.to_string()))
			},
			None => {
				let mut seen = BTreeSet::new();
				let owned: Vec<B3> = b3s
					.iter()
					.filter(|b3| self.get(b3).is_some_and(|f| f.owners.contains(user)))
					.filter(|b3| seen.insert(b3.to_string()))
					.cloned()
					.collect();
				if owned.is_empty() {
					return Err("None of that is yours to tell about.".into());
				}
				(owned, None)
			},
		};
		let (date, read_label, note) = match reading {
			Some(r) => {
				let note = if r.note.is_empty() {
					text.to_string()
				} else {
					r.note
				};
				(r.date, r.place, note)
			},
			None => (None, None, text.to_string()),
		};
		// A label the caller named outright wins over one the reader found:
		// they know what they meant, and a box with no model configured has
		// no reader at all — which is exactly when a label a person put on
		// something must still land (`docs/kurji.md`'s "always invertible").
		let label = label
			.map(str::trim)
			.filter(|l| !l.is_empty())
			.map(str::to_string)
			.or(read_label);
		let row = Told {
			id: told_id(user, now, &note, &target_b3s, target_group.as_deref()),
			b3s: target_b3s,
			group: target_group,
			text: note,
			date,
			label,
			by: user.into(),
			when: now,
			..Default::default()
		};
		self.told_mut().insert(row.id.clone(), row.clone());
		Ok(row)
	}

	/// The b3s a told's row covers right now — its own, or (for a group
	/// target) the group's live members. What `POST /correct` hands back
	/// so the caller knows exactly what to PATCH.
	pub fn told_members(&self, t: &Told) -> Vec<B3> {
		if !t.b3s.is_empty() {
			return t.b3s.clone();
		}
		t.group
			.as_deref()
			.and_then(|g| self.groups().get(g))
			.map(|g| g.members.clone())
			.unwrap_or_default()
	}

	/// `GET /told?b3=` — everything said about one content the asker owns,
	/// oldest first.
	pub fn told_for(&self, user: &str, b3: &str) -> Vec<&Told> {
		if !self.get(b3).is_some_and(|f| f.owners.contains(user)) {
			return Vec::new();
		}
		let groups = self.groups();
		let mut rows: Vec<&Told> = self
			.told()
			.values()
			.filter(|t| t.covers(b3, groups))
			.collect();
		rows.sort_by(|a, b| a.when.cmp(&b.when).then(a.id.cmp(&b.id)));
		rows
	}

	/// `GET /told` — the table, as its author: everything *you* have said,
	/// newest first. `told_for` is the per-content lookup; this is the
	/// dataset itself, and without it nothing can show a person their own
	/// words, nor find the id `DELETE /told/{id}` wants (`docs/lanli.md`,
	/// §Memory: "the one dataset nobody can re-derive … scoped to what you
	/// own"). Author-scoped, like the delete: someone else's word about
	/// your content is theirs to take back, not yours.
	pub fn told_by(&self, user: &str) -> Vec<&Told> {
		let mut rows: Vec<&Told> = self.told().values().filter(|t| t.by == user).collect();
		rows.sort_by(|a, b| b.when.cmp(&a.when).then(a.id.cmp(&b.id)));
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

	/// `docs/lanli.md`, §Memory: told is "the one dataset nobody can
	/// re-derive … scoped to what you own", and `DELETE /told/{id}` names
	/// a row by an id. Without a listing of a person's own words there is
	/// nothing to show them what they said and no way to learn that id —
	/// so the table answers its author, newest first, and only ever their
	/// own rows.
	#[test]
	fn the_told_table_answers_its_author_their_own_words_newest_first() {
		let mut db = db();
		let (a, c) = ("aa".repeat(32), "cc".repeat(32));
		db.tell("anna", &[a.clone()], "the lake", 7).unwrap();
		db.tell("anna", &[a.clone()], "grandma's trip", 9).unwrap();
		db.tell("bob", &[c], "bob's own word", 8).unwrap();

		let mine = db.told_by("anna");
		assert_eq!(
			mine.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(),
			["grandma's trip", "the lake"],
			"my own words, newest first"
		);
		assert!(
			mine.iter().all(|t| t.by == "anna"),
			"never someone else's word, even about my own content"
		);
		assert_eq!(db.told_by("nobody").len(), 0);
		// And the id a listing hands back is the one the delete takes.
		assert!(db.untell("anna", &mine[0].id.clone()).is_ok());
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

	// ── seam 3: corrections ─────────────────────────────────────────────

	use crate::{db::DirInfo, when::Reading};

	fn reading(date: Option<&str>, place: Option<&str>, note: &str) -> Reading {
		Reading {
			date: date.map(String::from),
			place: place.map(String::from),
			note: note.into(),
		}
	}

	/// A group of 27-scans-worth (three stand in) an owner can name at
	/// once, without enumerating a single hash.
	fn db_with_group() -> (DB, String) {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		for id in ["s1", "s2", "s3"] {
			new.insert(id.repeat(32), Facts {
				kind: "image".into(),
				name: format!("{id}.jpg"),
				media: format!("id_{id}"),
				owners: ["anna".to_string()].into(),
				..Default::default()
			});
		}
		db.replace_facts(new);
		let group_id = "hosts/laptop/scans".to_string();
		let mut dirs = BTreeMap::new();
		dirs.insert(group_id.clone(), DirInfo {
			files: ["s1", "s2", "s3"].iter().map(|s| s.repeat(32)).collect(),
			..Default::default()
		});
		db.set_dirs(dirs);
		(db, group_id)
	}

	#[test]
	fn a_group_correction_dates_every_member_by_naming_none_of_them() {
		let (mut db, group) = db_with_group();
		let members: Vec<B3> = ["s1", "s2", "s3"].iter().map(|s| s.repeat(32)).collect();
		let row = db
			.correct(
				"anna",
				&[],
				Some(&group),
				"summer 1999 at the lake",
				None,
				Some(reading(Some("1999"), None, "at the lake")),
				7,
			)
			.unwrap();
		assert_eq!(row.b3s, Vec::<B3>::new(), "the group, not a listing");
		assert_eq!(row.group.as_deref(), Some(group.as_str()));
		assert_eq!(row.date.as_deref(), Some("1999"));
		assert_eq!(
			row.text, "at the lake",
			"the reader's note, not the raw sentence"
		);
		// Every one of the pile answers — the band, dated in one word
		for b3 in &members {
			let told = db.told_for("anna", b3);
			assert_eq!(told.len(), 1, "{b3}");
			assert_eq!(told[0].date.as_deref(), Some("1999"), "{b3}");
		}
		assert_eq!(db.told_members(&row), members, "what the caller PATCHes");

		// DELETE takes it back completely: the next render forgets, for
		// every member the band ever covered
		db.untell("anna", &row.id).unwrap();
		for b3 in &members {
			assert!(db.told_for("anna", b3).is_empty(), "{b3}: forgotten");
		}
	}

	#[test]
	fn correcting_with_no_reading_still_lands_as_a_told() {
		let mut db = db();
		let a = "aa".repeat(32);
		// No model configured, or a reply that wasn't the shape: the
		// sentence still rides, verbatim, with no date invented
		let row = db
			.correct(
				"anna",
				&[a.clone()],
				None,
				"  grandma's lake trip  ",
				None,
				None,
				7,
			)
			.unwrap();
		assert_eq!(row.text, "grandma's lake trip", "trimmed, verbatim");
		assert_eq!(row.date, None);
		assert_eq!(row.label, None);
		assert_eq!(row.b3s, [a]);
	}

	#[test]
	fn a_reading_with_an_empty_note_falls_back_to_the_sentence() {
		let mut db = db();
		let a = "aa".repeat(32);
		let row = db
			.correct(
				"anna",
				&[a],
				None,
				"1999",
				None,
				Some(reading(Some("1999"), None, "")),
				7,
			)
			.unwrap();
		assert_eq!(row.text, "1999", "the whole sentence, not an empty note");
		assert_eq!(row.date.as_deref(), Some("1999"));
	}

	#[test]
	fn correcting_refuses_what_isnt_yours_and_names_the_alternative() {
		let (mut db, group) = db_with_group();
		// A group nobody's heard of
		let err = db
			.correct("anna", &[], Some("hosts/nowhere"), "1999", None, None, 7)
			.unwrap_err();
		assert_eq!(err, "That group's gone — try the file itself.");
		// A group that's real, but not bob's
		let err = db
			.correct("bob", &[], Some(&group), "1999", None, None, 7)
			.unwrap_err();
		assert_eq!(err, "None of that is yours to tell about.");
		// Nothing said
		let err = db
			.correct("anna", &[], Some(&group), "   ", None, None, 7)
			.unwrap_err();
		assert_eq!(err, "Say something first.");
		// A hash that isn't anna's, with no group
		let err = db
			.correct("anna", &["cc".repeat(32)], None, "not mine", None, None, 7)
			.unwrap_err();
		assert_eq!(err, "None of that is yours to tell about.");
	}

	#[test]
	fn a_correction_survives_the_savefile_structure_and_all() {
		// A chain group (loose arrivals, close on the clock) rather than
		// an ingested dir: chain/drop groups derive from `facts` alone,
		// so the correction must cover its members the instant the
		// savefile loads — before any sweep ever walks a directory again.
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		for (i, id) in ["s1", "s2", "s3"].iter().enumerate() {
			new.insert(id.repeat(32), Facts {
				kind: "image".into(),
				name: format!("{id}.jpg"),
				media: format!("id_{id}"),
				owners: ["anna".to_string()].into(),
				created: 1000 + i as u64,
				..Default::default()
			});
		}
		db.replace_facts(new);
		let group = format!("chain/anna/{}", 1000);
		assert!(db.groups().contains_key(&group), "{:?}", db.groups().keys());

		let row = db
			.correct(
				"anna",
				&[],
				Some(&group),
				"put it in finances/taxes",
				None,
				Some(reading(None, Some("finances/taxes"), "")),
				7,
			)
			.unwrap();
		let json = serde_json::to_string(&db).unwrap();
		let loaded: DB = serde_json::from_str(&json).unwrap();
		assert!(
			loaded.groups().contains_key(&group),
			"the group re-derives from facts alone, no sweep needed"
		);
		let member = "s1".repeat(32);
		let told = loaded.told_for("anna", &member);
		assert_eq!(told[0].label.as_deref(), Some("finances/taxes"));
		assert_eq!(told[0].group.as_deref(), Some(group.as_str()));
		assert_eq!(told[0].id, row.id);
	}

	#[test]
	fn an_old_told_with_no_structure_still_loads() {
		// Format 6's `told` table before seam 3 — no group/date/label/
		// person/hand at all. serde's defaults must still read it.
		let a = "aa".repeat(32);
		let old = format!(
			r#"{{"format":6,"told":{{"tid_1":{{
				"id":"tid_1","b3s":["{a}"],
				"text":"grandma's lake trip","by":"anna","when":7
			}}}}}}"#
		);
		let mut db: DB = serde_json::from_str(&old).unwrap();
		// told_for needs the fact to exist and be owned to answer at all
		let mut facts = BTreeMap::new();
		facts.insert(a.clone(), Facts {
			kind: "image".into(),
			name: "a.jpg".into(),
			media: "id_a".into(),
			owners: ["anna".to_string()].into(),
			..Default::default()
		});
		db.replace_facts(facts);
		let told = db.told_for("anna", &a);
		assert_eq!(told.len(), 1);
		assert_eq!(told[0].text, "grandma's lake trip");
		assert_eq!(told[0].date, None, "no structure, none invented");
		assert_eq!(told[0].group, None);
	}
}
