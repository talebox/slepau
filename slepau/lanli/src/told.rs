//! Told facts — what a person said about content, in their own words
//! (`docs/lanli.md`, "The look, told facts and search"). The fourth
//! dataset beside facts, judgments and proposals, and the one thing in
//! this crate that is **not regenerable**: nobody can re-derive "that's
//! `grandma's lake trip` from bytes. It is a fact on the union lane now —
//! every write mints a `ToldSet` under its author, and `untell` a
//! `ToldUnset` tombstone (`db::fold`, `db::spine`).
//!
//! Scoped like everything else: a person may only tell about content they
//! own (the rest of a request's hashes are silently dropped; none left is
//! a refusal), reads answer only what the asker owns, and a row is deleted
//! only by its author. A word's **reach** is scoped the same way: it
//! covers the members its author owns, so a folder on a shared machine
//! never lets one housemate's sentence land on another's files (Ruling 3
//! — the join lives in [`DB::told_for`], since whose content this is
//! lives in `facts`, not on the row).
//!
//! **Seam 3** (`docs/lanli.md`, "Corrections") adds structure: a told may
//! target a whole group instead of naming every member (the 27-scan gate
//! — "summer 1999 at the lake" dates a pile in one word, not one per
//! scan), and may carry a `label`/`person`/`event`/`shelf` the caller
//! named outright ([`Said`] — a drop-in into a view already knows the
//! meaning)
//! plus a `date`/`label` the reader (`crate::when`) pulled out of the
//! sentence afterwards ([`DB::read_into`]), on top of the words
//! themselves. The order is the promise: the word lands first, and the
//! reader only ever sharpens a row already on the record.
//! None of it is ever applied anywhere: a date rides back to the caller
//! to PATCH into media, as the person, with the person's own token —
//! lanli holds no pen (`docs/lanli.md`'s refusals; `docs/kurji.md`'s
//! write-semantics table).

#[cfg(test)]
use std::collections::BTreeMap;
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db::{B3, DB, quint_of, spine};
#[cfg(test)]
use crate::groups::Group;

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
	/// directly — the caller's cue to PATCH kurji's `taken`, never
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
	/// The occasion a person put it under ("Rosa's wedding") — named
	/// outright, like `label`, so `POST /resolve {event}` finds it on a
	/// box that has no model to render an event facet at all.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub event: Option<String>,
	/// Where a person put this pile: `keep`, `tuck` or `system`
	/// (`crate::judge::Shelf`). A shelf is a judgment, and a judgment is
	/// tellable (`docs/kurji.md`'s write-semantics table) — so a drop-in
	/// into a shelf view lands here and `POST /resolve {shelf}` finds it
	/// again, on a box with no model to have shelved anything at all.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub shelf: Option<String>,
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
		if let Some(event) = &self.event {
			obj.insert("event".into(), json!(event));
		}
		if let Some(shelf) = &self.shelf {
			obj.insert("shelf".into(), json!(shelf));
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

	// The index's proof in `db::tests` is the only caller now — the
	// predicate's own reasoning lives beside it there.
	#[cfg(test)]
	pub fn covers(&self, b3: &B3, groups: &BTreeMap<String, Group>) -> bool {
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

/// What a correction names **outright**, beside the words: the meaning a
/// caller already holds. kurji's drop-in into a label, person or event
/// view sends these as fields rather than composing a sentence for a
/// reader to find them in again (`docs/kurji.md`'s write-semantics
/// table: "always invertible") — a box with no model configured has no
/// reader at all, and that is exactly the box where a drop-in must still
/// be findable by the thing it was dropped into.
#[derive(Clone, Copy, Default, Debug)]
pub struct Said<'a> {
	pub label: Option<&'a str>,
	pub person: Option<&'a str>,
	pub event: Option<&'a str>,
	/// `keep`, `tuck` or `system` — a drop-in into a shelf view. Anything
	/// else is nothing said.
	pub shelf: Option<&'a str>,
}

impl<'a> Said<'a> {
	/// Whatever was actually said — blanks are nothing said.
	fn trimmed(v: Option<&'a str>) -> Option<&'a str> {
		v.map(str::trim).filter(|s| !s.is_empty())
	}

	/// Did the caller name any of it? True means the sentence beside it
	/// is machine-composed ("This wears the wedding label.") — the door
	/// hands that to no reader.
	pub fn named(&self) -> bool {
		Self::trimmed(self.label).is_some()
			|| Self::trimmed(self.person).is_some()
			|| Self::trimmed(self.event).is_some()
			|| self.shelf().is_some()
	}

	/// The shelf, when the caller named one this crate knows.
	fn shelf(&self) -> Option<&'a str> {
		Self::trimmed(self.shelf).filter(|s| crate::judge::Shelf::parse(s).is_some())
	}
}

/// One field into the hash, under its own name: `<field> NUL <value> NUL`.
/// The name is what makes the value unambiguous — see [`told_id`].
fn hash_field(h: &mut blake3::Hasher, field: &str, value: &str) {
	h.update(field.as_bytes()).update(b"\x00");
	h.update(value.as_bytes()).update(b"\x00");
}

/// A stable-enough id: a quint of blake3 over who, when, what and about
/// what — the same statement twice in one second is one row, on purpose.
/// The named meaning rides it too, so two drop-ins in the same second
/// ("Rosa" here, "Ana" there) are two rows, not one overwriting the other.
///
/// **Every field goes in under its own name.** A bare list of values made
/// `label: "Rosa"` and `person: "Rosa"` the same bytes, so a drop-in into
/// a label view and one into a person view, in the same second, were one
/// row and the second silently replaced the first. A field left unsaid
/// left no trace at all, which collided the same way — `person` alone
/// against `label` alone. Naming each one costs nothing and takes the
/// whole question away.
///
/// Only rows written from here on are keyed this way. An id is data the
/// moment it lands, never re-derived: everything already on the record
/// keeps the id it was told under, and the doors that name a row by id —
/// the reader's second pass, `DELETE /told/{id}` — go on finding it.
fn told_id(
	by: &str,
	when: u64,
	text: &str,
	b3s: &[B3],
	group: Option<&str>,
	said: &Said,
) -> String {
	let mut h = blake3::Hasher::new();
	hash_field(&mut h, "by", by);
	h.update(b"when\x00").update(&when.to_le_bytes());
	hash_field(&mut h, "text", text);
	for b3 in b3s {
		hash_field(&mut h, "b3", &b3.hex());
	}
	if let Some(g) = group {
		hash_field(&mut h, "group", g);
	}
	for (field, named) in [
		("label", said.label),
		("person", said.person),
		("event", said.event),
		("shelf", said.shelf),
	] {
		if let Some(value) = named {
			hash_field(&mut h, field, value);
		}
	}
	quint_of(&B3::from(h.finalize()))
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
			id: told_id(user, now, text, &b3s, None, &Said::default()),
			b3s,
			text: text.to_string(),
			by: user.into(),
			when: now,
			..Default::default()
		};
		self.told_mut().insert(row.id.clone(), row.clone());
		// The word is a fact, and the door only answers when it is on disk
		// (docs/family_services.md, lanli: told is people's, proven by the
		// session). A spine that says no takes the row back out with it.
		if let Err(why) = self.commit(
			spine::Rows {
				told_put: vec![row.clone()],
				..Default::default()
			},
			vec![spine::Op::ToldSet { told: row.clone() }],
			&row.by,
		) {
			self.told_mut().remove(&row.id);
			return Err(why);
		}
		Ok(row)
	}

	/// `POST /correct` — a told that says what it is, on explicit hashes
	/// or a whole group at once (`b3s | group` — never both; a group wins
	/// when named). Whatever [`Said`] carries is the caller's own word and
	/// lands as structure, no model in the loop; the sentence lands
	/// verbatim beside it. The reader is a **second** step
	/// ([`Self::read_into`]) precisely so a model that dawdles can never
	/// cost a person their correction. Never applies a date or a label
	/// anywhere: lanli holds no pen, and the caller PATCHes media itself,
	/// as the person, when `date` comes back.
	pub fn correct(
		&mut self,
		user: &str,
		b3s: &[B3],
		group: Option<&str>,
		text: &str,
		said: Said,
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
		let row = Told {
			id: told_id(user, now, text, &target_b3s, target_group.as_deref(), &said),
			b3s: target_b3s,
			group: target_group,
			text: text.to_string(),
			label: Said::trimmed(said.label).map(str::to_string),
			person: Said::trimmed(said.person).map(str::to_string),
			event: Said::trimmed(said.event).map(str::to_string),
			shelf: said.shelf().map(str::to_string),
			by: user.into(),
			when: now,
			..Default::default()
		};
		self.told_mut().insert(row.id.clone(), row.clone());
		// One fact, one transaction: the correction a person just made is
		// durable before the door answers, or it is rolled back and refused.
		if let Err(why) = self.commit(
			spine::Rows {
				told_put: vec![row.clone()],
				..Default::default()
			},
			vec![spine::Op::ToldSet { told: row.clone() }],
			&row.by,
		) {
			self.told_mut().remove(&row.id);
			return Err(why);
		}
		Ok(row)
	}

	/// The reader's word, applied to a row already on the record — the
	/// second half of `POST /correct`. The sentence lands first and this
	/// only ever sharpens it: a date to hand back, a topic when the caller
	/// named none (their own word always wins — they know what they
	/// meant), and the reader's tidier note in place of the raw sentence.
	/// The author's own row only, and `None` when there is no such row.
	pub fn read_into(
		&mut self,
		user: &str,
		id: &str,
		reading: crate::when::Reading,
	) -> Option<Told> {
		// `get_mut` and not `insert`: a reading only ever writes `date`,
		// `label` and `text`, and the told index is made of `b3s` and
		// `group` — nothing here moves what a row reaches.
		let row = self.told_mut().get_mut(id).filter(|t| t.by == user)?;
		row.date = row.date.take().or(reading.date);
		row.label = row.label.take().or(reading.place);
		let note = reading.note.trim();
		// The note stands in place of a person's own sentence, so it
		// wears the person's own cap: a model that runs away — or a
		// reply crafted to make it — writes nothing at all, and the
		// sentence that actually landed stands.
		if !note.is_empty() && note.chars().count() <= TEXT_MAX {
			row.text = note.to_string();
		}
		let row = row.clone();
		// The reader's sharpening is a fact like the person's own word: the
		// same row re-read mints the same op id, so a re-read is not a new
		// fact. Swallowed on purpose — the sentence that landed already
		// stands, and this call has no error channel to refuse through.
		self.commit_soon(
			spine::Rows {
				told_put: vec![row.clone()],
				..Default::default()
			},
			vec![spine::Op::ToldSet { told: row.clone() }],
			&row.by,
		);
		Some(row)
	}

	/// The b3s a told's row covers right now, **of the asker's own** — its
	/// own hashes, or (for a group target) the group's live members. What
	/// `POST /correct` hands back so the caller knows exactly what to
	/// PATCH, and the PATCH goes out as the person: a group is owned by
	/// any of its members' owners (`groups::owners_of`), so a shared
	/// machine's directory holds housemates' content this asker may
	/// neither see nor write. Scoped like every other read here.
	///
	/// Asker-scoped, not author-scoped: `POST /correct` is the one door
	/// that asks, and it asks as the author of the row it just wrote —
	/// where the two are the same set, and Ruling 3's reach with them.
	pub fn told_members(&self, user: &str, t: &Told) -> Vec<B3> {
		let all = if !t.b3s.is_empty() {
			t.b3s.clone()
		} else {
			t.group
				.as_deref()
				.and_then(|g| self.groups().get(g))
				.map(|g| g.members.clone())
				.unwrap_or_default()
		};
		all
			.into_iter()
			.filter(|b3| self.get(b3).is_some_and(|f| f.owners.contains(user)))
			.collect()
	}

	/// `GET /told?b3=` — everything said about one content the asker owns,
	/// oldest first.
	///
	/// **A word reaches the members its author owns** (Ruling 3). A group
	/// belongs to any of its members' owners (`groups::owners_of`), so a
	/// folder on a shared machine used to carry anna's word onto bob's
	/// photos: her sentence rendered under his thumbnail and her date
	/// dissolved his band. Content they genuinely share still hears both
	/// of them — a shared file is a file they both own.
	///
	/// Two lookups, where this used to walk the whole told table asking
	/// every row whether it covered this hash, with `covers()` walking a
	/// targeted group's members linearly to answer. The index
	/// ([`DB::told_reaching`]) stays **author-agnostic** on purpose: it
	/// inverts `told` × `groups`, one shape for the whole household, and
	/// the author-owned join happens here, on the handful of rows that
	/// come back. Keep it that way — an index that knew about owners
	/// would need rebuilding every time a file changed hands.
	pub fn told_for(&self, user: &str, b3: &B3) -> Vec<&Told> {
		let Some(f) = self.get(b3).filter(|f| f.owners.contains(user)) else {
			return Vec::new();
		};
		self.told_owned(f, b3)
	}

	/// Ruling 3's fence alone: everything said about one content **by the
	/// people who own it**, oldest first — [`Self::told_for`] without the
	/// asker join in front of it, for the paths that have already made it
	/// (a facet leaf, where `visible` joined every member against the
	/// asker a moment ago) or have no asker to make it with (the evidence
	/// a vector is composed from, `crate::near`).
	///
	/// Takes the [`Facts`](crate::db::Facts) rather than looking them up:
	/// every caller is holding the row already, and this runs per leaf and
	/// per record.
	pub(crate) fn told_owned<'a>(&'a self, f: &crate::db::Facts, b3: &B3) -> Vec<&'a Told> {
		// Already `(when, id)`-sorted — oldest first, as the doors read it
		self
			.told_reaching(b3)
			.into_iter()
			.filter(|t| f.owners.contains(&t.by))
			.collect()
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
	/// row was there at all; someone else's row is "not yours". The deletion
	/// is a [`spine::Op::ToldUnset`] fact — a tombstone, not an absence —
	/// and a spine that won't take it puts the row back.
	pub fn untell(&mut self, user: &str, id: &str) -> Result<(), (bool, String)> {
		match self.told().get(id) {
			None => Err((false, "Nothing there.".into())),
			Some(t) if t.by != user => Err((true, "That's not yours to take back.".into())),
			Some(_) => {
				let row = self.told().get(id).cloned().expect("just looked it up");
				self.told_mut().remove(id);
				if let Err(why) = self.commit(
					spine::Rows {
						told_del: vec![id.to_string()],
						..Default::default()
					},
					vec![spine::Op::ToldUnset { id: id.to_string() }],
					user,
				) {
					self.told_mut().insert(row.id.clone(), row);
					return Err((true, why));
				}
				Ok(())
			},
		}
	}
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use super::*;
	use crate::db::{Facts, b3};

	fn db() -> DB {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		for (stem, owner) in [("aa", "anna"), ("bb", "anna"), ("cc", "bob")] {
			new.insert(b3(stem), Facts {
				kind: "image".into(),
				name: format!("{stem}.jpg"),
				media: format!("id_{stem}"),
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
		let (a, b, c) = (b3("aa"), b3("bb"), b3("cc"));
		// Bob's photo and a hash nobody has are dropped silently
		let row = db
			.tell(
				"anna",
				&[a.clone(), c.clone(), b3("ff"), a.clone()],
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
		let (a, c) = (b3("aa"), b3("cc"));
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
		let a = b3("aa");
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
			new.insert(b3(&id), Facts {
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
			files: ["s1", "s2", "s3"].iter().map(|s| b3(&s)).collect(),
			..Default::default()
		});
		db.set_dirs(dirs);
		(db, group_id)
	}

	#[test]
	fn a_group_correction_dates_every_member_by_naming_none_of_them() {
		let (mut db, group) = db_with_group();
		let members: Vec<B3> = ["s1", "s2", "s3"].iter().map(|s| b3(&s)).collect();
		let row = db
			.correct(
				"anna",
				&[],
				Some(&group),
				"summer 1999 at the lake",
				Said::default(),
				7,
			)
			.unwrap();
		let row = db
			.read_into("anna", &row.id, reading(Some("1999"), None, "at the lake"))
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
		assert_eq!(
			db.told_members("anna", &row),
			members,
			"what the caller PATCHes"
		);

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
		let a = b3("aa");
		// No model configured, or a reply that wasn't the shape: the
		// sentence still rides, verbatim, with no date invented
		let row = db
			.correct(
				"anna",
				&[a.clone()],
				None,
				"  grandma's lake trip  ",
				Said::default(),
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
		let a = b3("aa");
		let row = db
			.correct("anna", &[a], None, "1999", Said::default(), 7)
			.unwrap();
		let row = db
			.read_into("anna", &row.id, reading(Some("1999"), None, ""))
			.unwrap();
		assert_eq!(row.text, "1999", "the whole sentence, not an empty note");
		assert_eq!(row.date.as_deref(), Some("1999"));
	}

	/// A group is owned by **any** of its members' owners
	/// (`groups::owners_of`) — a shared machine's folder holds a
	/// housemate's photos too. What `/correct` hands back is exactly what
	/// the caller then PATCHes, as the person and with the person's own
	/// token: a hash that isn't theirs is neither theirs to see in the
	/// answer nor theirs to write.
	#[test]
	fn a_group_corrections_answer_never_names_a_housemates_content() {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		for (id, owner) in [("s1", "anna"), ("s2", "anna"), ("s3", "bob")] {
			new.insert(b3(&id), Facts {
				kind: "image".into(),
				name: format!("{id}.jpg"),
				media: format!("id_{id}"),
				owners: [owner.to_string()].into(),
				..Default::default()
			});
		}
		db.replace_facts(new);
		let group = "hosts/shared/photos".to_string();
		let mut dirs = BTreeMap::new();
		dirs.insert(group.clone(), DirInfo {
			files: ["s1", "s2", "s3"].iter().map(|s| b3(&s)).collect(),
			..Default::default()
		});
		db.set_dirs(dirs);
		assert_eq!(
			db.groups()[&group].owners,
			["anna".to_string(), "bob".to_string()].into(),
			"the folder is both of theirs"
		);

		let row = db
			.correct(
				"anna",
				&[],
				Some(&group),
				"summer 1999 at the lake",
				Said::default(),
				7,
			)
			.unwrap();
		assert_eq!(
			db.told_members("anna", &row),
			[b3("s1"), b3("s2")],
			"anna's own, and only anna's"
		);
		assert_eq!(
			db.told_members("bob", &row),
			[b3("s3")],
			"and bob's answer is his own"
		);
	}

	/// **The word lands before any model is asked.** The reader is "an
	/// enhancement, never a requirement" (`docs/lanli.md`, "Corrections"),
	/// so it cannot stand in front of the thing it enhances: `/correct`
	/// writes the told, then lets a reading sharpen that very row — the
	/// same id, never a second one — and a reader that never answers costs
	/// nothing but the sharpening.
	#[test]
	fn a_correction_lands_first_and_a_reading_only_sharpens_it_after() {
		let mut db = db();
		let a = b3("aa");
		let row = db
			.correct(
				"anna",
				&[a.clone()],
				None,
				"summer 1999 at the lake",
				Said::default(),
				7,
			)
			.unwrap();
		assert_eq!(db.told_len(), 1, "on the record with no model in sight");
		assert_eq!(row.date, None, "and nothing invented");

		let sharpened = db
			.read_into("anna", &row.id, reading(Some("1999"), None, "at the lake"))
			.unwrap();
		assert_eq!(sharpened.id, row.id, "the same row, sharpened");
		assert_eq!(db.told_len(), 1, "never a second row");
		assert_eq!(sharpened.date.as_deref(), Some("1999"));
		assert_eq!(db.told_for("anna", &a)[0].text, "at the lake");

		// Someone else's word is not theirs to reread, and a row that
		// never landed can't be sharpened into being
		assert!(
			db.read_into("bob", &row.id, reading(None, None, ""))
				.is_none()
		);
		assert!(
			db.read_into("anna", "nope", reading(None, None, ""))
				.is_none()
		);
	}

	/// A caller's own word always wins over the reader's guess — they know
	/// what they meant — and a drop-in's named meaning is never overwritten
	/// by something found in the sentence the drop-in itself composed.
	#[test]
	fn a_reading_never_overwrites_what_the_caller_named() {
		let mut db = db();
		let row = db
			.correct(
				"anna",
				&[b3("aa")],
				None,
				"This wears the wedding label.",
				Said {
					label: Some("wedding"),
					person: Some("Rosa"),
					event: Some("Rosa's wedding"),
					..Default::default()
				},
				7,
			)
			.unwrap();
		let row = db
			.read_into("anna", &row.id, reading(None, Some("finances"), ""))
			.unwrap();
		assert_eq!(row.label.as_deref(), Some("wedding"));
		assert_eq!(row.person.as_deref(), Some("Rosa"));
		assert_eq!(row.event.as_deref(), Some("Rosa's wedding"));
	}

	#[test]
	fn correcting_refuses_what_isnt_yours_and_names_the_alternative() {
		let (mut db, group) = db_with_group();
		// A group nobody's heard of
		let err = db
			.correct(
				"anna",
				&[],
				Some("hosts/nowhere"),
				"1999",
				Said::default(),
				7,
			)
			.unwrap_err();
		assert_eq!(err, "That group's gone — try the file itself.");
		// A group that's real, but not bob's
		let err = db
			.correct("bob", &[], Some(&group), "1999", Said::default(), 7)
			.unwrap_err();
		assert_eq!(err, "None of that is yours to tell about.");
		// Nothing said
		let err = db
			.correct("anna", &[], Some(&group), "   ", Said::default(), 7)
			.unwrap_err();
		assert_eq!(err, "Say something first.");
		// A hash that isn't anna's, with no group
		let err = db
			.correct("anna", &[b3("cc")], None, "not mine", Said::default(), 7)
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
			new.insert(b3(&id), Facts {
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
				Said::default(),
				7,
			)
			.unwrap();
		db.read_into("anna", &row.id, reading(None, Some("finances/taxes"), ""))
			.unwrap();
		let json = serde_json::to_string(&db).unwrap();
		let loaded: DB = serde_json::from_str(&json).unwrap();
		assert!(
			loaded.groups().contains_key(&group),
			"the group re-derives from facts alone, no sweep needed"
		);
		let member = b3("s1");
		let told = loaded.told_for("anna", &member);
		assert_eq!(told[0].label.as_deref(), Some("finances/taxes"));
		assert_eq!(told[0].group.as_deref(), Some(group.as_str()));
		assert_eq!(told[0].id, row.id);
	}

	/// The clean cut's floor, pinned from this build's own output
	/// (`docs/timeline.md`, "the clean-install rule"): a field the reader
	/// fills in later stays optional — a row missing it still reads, that
	/// field `None` and the words whole.
	#[test]
	fn a_told_row_missing_one_field_still_reads() {
		let mut db = db();
		let a = b3("aa");
		let row = db
			.correct(
				"anna",
				&[a.clone()],
				None,
				"summer at the lake",
				Said {
					label: Some("finances/taxes"),
					..Default::default()
				},
				7,
			)
			.unwrap();
		// The reader sharpens the row first, so `date` is in the shape this
		// build writes — an empty note, so the words themselves stand.
		db.read_into("anna", &row.id, reading(Some("1999"), None, ""))
			.unwrap();

		let mut json = serde_json::to_value(&db).unwrap();
		let told = json["told"].as_object_mut().unwrap();
		let row_json = told.get_mut(&row.id).unwrap().as_object_mut().unwrap();
		assert_eq!(row_json.remove("date"), Some(json!("1999")));

		let loaded: DB = serde_json::from_value(json).unwrap();
		let told = loaded.told_for("anna", &a);
		assert_eq!(told.len(), 1);
		let t = &told[0];
		assert_eq!(t.id, row.id, "the id is data, not re-derived");
		assert_eq!(t.date, None, "a missing field is its default");
		assert_eq!(t.text, "summer at the lake");
		assert_eq!(t.label.as_deref(), Some("finances/taxes"));
		assert_eq!(t.b3s, vec![a.clone()]);
		assert_eq!(t.by, "anna");
		assert_eq!(t.when, 7);
	}

	// ── R16: told hygiene ───────────────────────────────────────────────

	/// **R16.** Two drop-ins in the same second, into two different views,
	/// carrying the same word: `label: "Rosa"` and `person: "Rosa"` are
	/// two different things said, and the id has to know it. Hashed as
	/// bare values they were the same bytes, and the second row silently
	/// replaced the first — a person dropped a photo into Rosa's face and
	/// lost the label they had just put on it.
	#[test]
	fn the_same_word_under_two_different_fields_is_two_rows() {
		let mut db = db();
		let a = b3("aa");
		let drop_in = |db: &mut DB, said| {
			db.correct("anna", &[a.clone()], None, "Rosa", said, 7)
				.unwrap()
				.id
		};
		let label = drop_in(&mut db, Said {
			label: Some("Rosa"),
			..Default::default()
		});
		let person = drop_in(&mut db, Said {
			person: Some("Rosa"),
			..Default::default()
		});
		let event = drop_in(&mut db, Said {
			event: Some("Rosa"),
			..Default::default()
		});
		assert_ne!(label, person, "a label is not a name on the record");
		assert_ne!(person, event, "nor a name an occasion");
		assert_ne!(label, event);
		assert_eq!(db.told_len(), 3, "none of them overwrote another");

		// And the promise that made this a hash in the first place still
		// stands: the same statement twice in one second is one row
		let again = drop_in(&mut db, Said {
			label: Some("Rosa"),
			..Default::default()
		});
		assert_eq!(again, label, "the same word twice in a second");
		assert_eq!(db.told_len(), 3);
	}

	/// **R16's other half.** An id is data the moment it lands, never
	/// re-derived — so a row written before the hash learned its field
	/// names keeps the id it was told under, and every door that names a
	/// row by id goes on finding it: the reader's second pass and the
	/// author's delete alike.
	#[test]
	fn an_id_written_under_the_old_hash_still_answers() {
		let a = b3("aa");
		let old = format!(
			r#"{{"format":7,"told":{{"lusab_ludab":{{
				"id":"lusab_ludab","b3s":["{a}"],"person":"Rosa",
				"text":"Rosa is in this one","by":"anna","when":7
			}}}}}}"#
		);
		let mut db: DB = serde_json::from_str(&old).unwrap();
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
		assert_eq!(told[0].id, "lusab_ludab", "the id it landed with");
		assert_eq!(told[0].person.as_deref(), Some("Rosa"));
		// The reader still sharpens that very row, by that very id
		let sharpened = db
			.read_into(
				"anna",
				"lusab_ludab",
				reading(Some("1999"), None, "at the lake"),
			)
			.unwrap();
		assert_eq!(sharpened.date.as_deref(), Some("1999"));
		assert_eq!(db.told_len(), 1, "never a second row");
		// And the author still takes it back by it
		assert!(db.untell("anna", "lusab_ludab").is_ok());
		assert_eq!(db.told_len(), 0);
	}

	/// A reader's note stands **in place of** a person's own sentence, so
	/// it wears the person's own cap: a model that runs away — or a reply
	/// crafted to make it — writes nothing at all, and the word that
	/// actually landed stands. The rest of the reading still lands; a
	/// long note is not a bad date.
	#[test]
	fn a_readers_runaway_note_never_replaces_the_sentence() {
		let mut db = db();
		let a = b3("aa");
		let row = db
			.correct(
				"anna",
				&[a.clone()],
				None,
				"summer at the lake",
				Said::default(),
				7,
			)
			.unwrap();
		let runaway = "x".repeat(TEXT_MAX + 1);
		let row = db
			.read_into("anna", &row.id, reading(Some("1999"), None, &runaway))
			.unwrap();
		assert_eq!(
			row.text, "summer at the lake",
			"the person's own word stands"
		);
		assert_eq!(
			row.date.as_deref(),
			Some("1999"),
			"the reading still landed"
		);
		// Right at the cap it is a note like any other
		let fits = "y".repeat(TEXT_MAX);
		let row = db
			.read_into("anna", &row.id, reading(None, None, &fits))
			.unwrap();
		assert_eq!(row.text, fits);
	}

	// ── S2 (Ruling 3): a word reaches its author's own ──────────────────

	/// Who said each of these, in the order they answer.
	fn authors(rows: Vec<&Told>) -> Vec<&str> {
		rows.iter().map(|t| t.by.as_str()).collect()
	}

	/// A shared machine's folder, holding anna's files, bob's, and one
	/// they both own.
	fn db_with_shared_folder() -> (DB, String) {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		for (id, owners) in [
			("s1", ["anna"].as_slice()),
			("s2", ["bob"].as_slice()),
			("s3", ["anna", "bob"].as_slice()),
		] {
			new.insert(b3(&id), Facts {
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
			files: ["s1", "s2", "s3"].iter().map(|s| b3(&s)).collect(),
			..Default::default()
		});
		db.set_dirs(dirs);
		(db, group)
	}

	/// **Ruling 3.** A folder on a shared machine belongs to everyone
	/// whose files sit in it (`groups::owners_of`), and a word said about
	/// the pile used to reach every live member of it — anna's sentence
	/// rendered under bob's thumbnail. A word reaches the members its
	/// author owns: bob's files stay his, and the one they share hears
	/// them both.
	#[test]
	fn a_correction_reaches_only_the_members_its_author_owns() {
		let (mut db, group) = db_with_shared_folder();
		let (s1, s2, s3) = (b3("s1"), b3("s2"), b3("s3"));
		let hers = db
			.correct(
				"anna",
				&[],
				Some(&group),
				"summer 1999 at the lake",
				Said::default(),
				7,
			)
			.unwrap();
		assert_eq!(db.told_for("anna", &s1).len(), 1, "her own file");
		assert!(
			db.told_for("bob", &s2).is_empty(),
			"bob's file — her word never reached it"
		);
		assert_eq!(
			db.told_for("bob", &s3)[0].id,
			hers.id,
			"the one they share is a file they both own"
		);

		// Bob's own word about the same pile is the mirror image
		db.correct(
			"bob",
			&[],
			Some(&group),
			"the shared folder",
			Said::default(),
			8,
		)
		.unwrap();
		assert_eq!(
			authors(db.told_for("anna", &s1)),
			["anna"],
			"a housemate's word never lands on her files"
		);
		assert_eq!(authors(db.told_for("bob", &s2)), ["bob"], "nor hers on his");
		assert_eq!(
			authors(db.told_for("bob", &s3)),
			["anna", "bob"],
			"and the shared one hears both, oldest first"
		);
	}

	/// **Ruling 3 is a rule about a word's reach, not a quirk of one
	/// door.** `/about` was only the first place a sentence is read back:
	/// a facet leaf renders the same rows under a thumbnail, and the
	/// recipe a record's vector is composed from embeds them as evidence.
	/// A vector carrying anna's sentence steers bob's search by words
	/// `/about` will never show him — the reach is the same either way.
	#[test]
	fn a_housemates_word_reaches_neither_his_leaf_nor_his_vector() {
		let (mut db, group) = db_with_shared_folder();
		let (s2, s3) = (b3("s2"), b3("s3"));
		db.correct(
			"anna",
			&[],
			Some(&group),
			"summer 1999 at the lake",
			Said::default(),
			7,
		)
		.unwrap();

		let images = db.facet("bob", "kind/image").unwrap();
		let leaf = |b3: &B3| {
			images["files"]
				.as_array()
				.unwrap()
				.iter()
				.find(|f| f["b3"] == b3.to_string())
				.unwrap_or_else(|| panic!("{b3}: bob's own listing"))
				.clone()
		};
		assert!(
			leaf(&s2).get("told").is_none(),
			"his file hears nothing of hers: {images}"
		);
		assert_eq!(
			leaf(&s3)["told"][0]["text"],
			"summer 1999 at the lake",
			"the one they share hears her"
		);

		// …and the same fence on the evidence a vector is made of
		let recipes = db.recipes(|_| None);
		assert!(
			!recipes[&s2].contains("lake"),
			"his vector is made of his own: {}",
			recipes[&s2]
		);
		assert!(
			recipes[&s3].contains("lake"),
			"the shared one carries it: {}",
			recipes[&s3]
		);
	}
}
