//! Two placards, one settlement (`docs/kurji.md`, "What lanli is, under
//! this design"): the **device profile** (`hosts/<machine>`'s own
//! judgment, sharpened as its children land, rhythm joining the
//! evidence) and the **person profile** (told facts about how someone
//! likes things filed, named, dated). Neither is announced — both are
//! pull surfaces, read when asked, never pushed.
//!
//! The person profile is **told data**, like `crate::told`: non-
//! regenerable, a register on the union lane (`spine::Op::ProfileSet`,
//! tombstoned by `ProfileUnset`), deletable only by its author.
//! Unlike a told on content, it has no `b3s`/`group` to scope by — it is
//! said about the person themselves, and briefs every judgment for every
//! group they own (`judge::canonical_input`'s `profile:` lines). tavla
//! reads the very same door, scoped to the asker, so the mouth and the
//! memory are one entity to the user.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
	db::{B3, DB, quint_of, spine},
	judge::Placard,
	rhythm,
};

/// The most a person can say in one profile note, chars — `told::TEXT_MAX`,
/// the same courtesy.
pub const TEXT_MAX: usize = crate::told::TEXT_MAX;

/// One word said about the person themselves — "date things day-first",
/// "call it a receipt, not an invoice". A register on the union lane;
/// nothing here is ever re-derived.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct ProfileNote {
	pub id: String,
	pub text: String,
	pub by: String,
	pub when: u64,
}

impl ProfileNote {
	pub fn view(&self) -> Value {
		json!({ "id": self.id, "text": self.text, "by": self.by, "when": self.when })
	}
}

fn note_id(by: &str, when: u64, text: &str) -> String {
	let mut h = blake3::Hasher::new();
	h.update(by.as_bytes()).update(b"\x00");
	h.update(&when.to_le_bytes());
	h.update(text.as_bytes());
	quint_of(&B3::from(h.finalize()))
}

impl DB {
	pub fn profile_len(&self) -> usize { self.profile().len() }

	/// `POST /profile` `{text}` — a person's own word about themselves: how
	/// they like things filed, named, dated. Always scoped to its author;
	/// there is no door to say this about someone else.
	pub fn tell_profile(
		&mut self,
		user: &str,
		text: &str,
		now: u64,
	) -> Result<ProfileNote, String> {
		let text = text.trim();
		if text.is_empty() {
			return Err("Say something first.".into());
		}
		if text.chars().count() > TEXT_MAX {
			return Err(format!("Keep it under {TEXT_MAX} characters."));
		}
		let row = ProfileNote {
			id: note_id(user, now, text),
			text: text.to_string(),
			by: user.into(),
			when: now,
		};
		self.profile_mut().insert(row.id.clone(), row.clone());
		// A person's word about themselves is a fact like a told one, and
		// the door only answers when it is on disk.
		if let Err(why) = self.commit(
			spine::Rows {
				profile_put: vec![(row.id.clone(), row.clone())],
				..Default::default()
			},
			vec![spine::Op::ProfileSet {
				key: row.id.clone(),
				note: row.clone(),
			}],
			&row.by,
		) {
			self.profile_mut().remove(&row.id);
			return Err(why);
		}
		Ok(row)
	}

	/// `GET /profile` — everything the asker has said about themselves,
	/// oldest first: the same shape tavla reads, so the mouth and the
	/// memory agree.
	pub fn profile_for(&self, user: &str) -> Vec<&ProfileNote> {
		let mut rows: Vec<&ProfileNote> =
			self.profile().values().filter(|n| n.by == user).collect();
		rows.sort_by(|a, b| a.when.cmp(&b.when).then(a.id.cmp(&b.id)));
		rows
	}

	/// `DELETE /profile/{id}` — the author takes it back; nobody else can.
	/// The deletion is a [`spine::Op::ProfileUnset`] tombstone, and a spine
	/// that won't take it puts the note back.
	pub fn untell_profile(&mut self, user: &str, id: &str) -> Result<(), (bool, String)> {
		match self.profile().get(id) {
			None => Err((false, "Nothing there.".into())),
			Some(n) if n.by != user => Err((true, "That's not yours to take back.".into())),
			Some(_) => {
				let row = self.profile().get(id).cloned().expect("just looked it up");
				self.profile_mut().remove(id);
				if let Err(why) = self.commit(
					spine::Rows {
						profile_del: vec![id.to_string()],
						..Default::default()
					},
					vec![spine::Op::ProfileUnset {
						key: id.to_string(),
					}],
					user,
				) {
					self.profile_mut().insert(row.id.clone(), row);
					return Err((true, why));
				}
				Ok(())
			},
		}
	}

	/// What a judgment's prompt should know about the people who own the
	/// group — every owner's own words, newest first, deduplicated, capped
	/// like `judge::told_texts` (`judge::TOLD_CAP`). Read as evidence, never
	/// an instruction (`judge::SYSTEM_PROMPT` says so explicitly).
	///
	/// **This output goes into the cache key.**
	/// `judge::canonical_input` writes one `profile: "…"` line per text,
	/// in this order, and hashes the whole input — so the order, the
	/// dedup and the cap are contract, not presentation. Reversing the
	/// sort or lifting the cap re-keys every group in the house at once,
	/// under keys nothing is standing at. Move any of it and bump
	/// `judge::JUDGE_VERSION` in the same commit.
	pub fn profile_texts(
		&self,
		owners: &std::collections::BTreeSet<String>,
	) -> Vec<String> {
		let mut rows: Vec<(u64, &str)> = self
			.profile()
			.values()
			.filter(|n| owners.contains(&n.by))
			.map(|n| (n.when, n.text.as_str()))
			.collect();
		rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
		let mut out: Vec<String> = Vec::new();
		for (_, text) in rows {
			if !out.iter().any(|t| t == text) {
				out.push(text.to_string());
			}
			if out.len() >= crate::judge::TOLD_CAP {
				break;
			}
		}
		out
	}

	// ── the device profile ──────────────────────────────────────────────

	/// Whose content sits anywhere beneath `id` — the machine's own
	/// owners. A `Group`'s `owners` are its **direct** members' only
	/// (`groups::owners_of`), and a typical home root holds no loose
	/// files at all, just folders: asking it directly would drop every
	/// tidy machine off this door.
	fn subtree_owners(&self, id: &str) -> std::collections::BTreeSet<String> {
		rhythm::subtree_members(self.groups(), id)
			.iter()
			.filter_map(|b3| self.get(b3))
			.flat_map(|f| f.owners.iter().cloned())
			.collect()
	}

	/// `GET /devices` — every machine's placard the asker owns any of: its
	/// judgment's own `what`/`shelf`/`label`/`when_guess` (sharpened as
	/// children land, corrected by a told on the group like any other —
	/// `judge::canonical_input`'s `told:` lines already carry it) plus
	/// `rhythm`, the free mtime evidence no listing shows. Worn, never
	/// announced: a pull door, read when the parlor is asked "which
	/// machine has my tax stuff."
	///
	/// **The rhythm is the asker's own** (Ruling 6): the years counted are
	/// the years *their* files under this machine were touched, never the
	/// household's. One shared folder is enough to put a machine on this
	/// door, and "active 2003-2021" off a housemate's whole laptop is a
	/// shape of their life, told to someone who can open two files of it.
	/// The placard above it is not scoped and is not a slip — a judgment
	/// is written about the machine, the household's own account of what
	/// the box is for, and it is the sentence the door exists to carry.
	pub fn device_profiles(&self, user: &str) -> Vec<Value> {
		let groups = self.groups();
		let mut out: Vec<Value> = groups
			.values()
			.filter(|g| {
				rhythm::is_host_root(&g.id) && self.subtree_owners(&g.id).contains(user)
			})
			.map(|g| {
				let machine = g.id.strip_prefix("hosts/").unwrap_or(&g.id).to_string();
				let mut row = json!({ "machine": machine, "id": g.id });
				let obj = row.as_object_mut().unwrap();
				if let Some((j, _)) = self.group_judgment(g) {
					if let Some(what) = j.what() {
						obj.insert("what".into(), json!(what));
					}
					if let Some(shelf) = j.shelf() {
						obj.insert(
							"shelf".into(),
							json!(match shelf {
								crate::judge::Shelf::Keep => "keep",
								crate::judge::Shelf::Tuck => "tuck",
								crate::judge::Shelf::System => "system",
							}),
						);
					}
					if let Some(label) = j.topic() {
						obj.insert("label".into(), json!(label));
					}
					if let Some(when_guess) = j.when_guess() {
						obj.insert("when_guess".into(), json!(when_guess));
					}
				}
				// Their own files under this machine, and nobody else's —
				// the years are read off `mtime`, and a housemate's decade
				// is not this asker's evidence to be handed
				let mine: Vec<B3> = rhythm::subtree_members(groups, &g.id)
					.into_iter()
					.filter(|b3| self.get(b3).is_some_and(|f| f.owners.contains(user)))
					.collect();
				if let Some(line) = rhythm::rhythm_line(self, &mine) {
					obj.insert("rhythm".into(), json!(line));
				}
				row
			})
			.collect();
		out.sort_by(|a, b| a["machine"].as_str().cmp(&b["machine"].as_str()));
		out
	}
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use super::*;
	use crate::db::{DirInfo, Facts, b3};

	fn db() -> DB {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		new.insert(b3("aa"), Facts {
			kind: "image".into(),
			name: "a.jpg".into(),
			media: "id_a".into(),
			owners: ["anna".to_string()].into(),
			..Default::default()
		});
		db.replace_facts(new);
		db
	}

	#[test]
	fn telling_your_profile_is_scoped_to_you_alone() {
		let mut db = db();
		let row = db
			.tell_profile("anna", "  date things day-first  ", 7)
			.unwrap();
		assert_eq!(row.text, "date things day-first", "trimmed");
		assert_eq!(row.by, "anna");
		assert!(row.id.contains('_'), "a quint: {}", row.id);
		assert!(db.tell_profile("anna", "   ", 8).is_err());
		assert!(
			db.tell_profile("anna", &"x".repeat(TEXT_MAX + 1), 8)
				.is_err()
		);
		assert_eq!(db.profile_for("anna").len(), 1);
		assert_eq!(db.profile_for("bob").len(), 0, "nothing said by bob");

		// Only the author takes it back
		assert_eq!(
			db.untell_profile("bob", &row.id).unwrap_err().0,
			true,
			"there, but not bob's"
		);
		assert!(db.untell_profile("anna", &row.id).is_ok());
		assert_eq!(db.profile_len(), 0);
	}

	#[test]
	fn a_profile_note_rides_the_savefile_whole() {
		let mut db = db();
		db.tell_profile("anna", "call it a receipt, not an invoice", 7)
			.unwrap();
		let json = serde_json::to_string(&db).unwrap();
		let loaded: DB = serde_json::from_str(&json).unwrap();
		assert_eq!(
			loaded.profile_for("anna")[0].text,
			"call it a receipt, not an invoice"
		);
	}

	/// Also the pin on the order: newest word first is cache-key bytes
	/// ([`DB::profile_texts`] says why), so a change here is a
	/// `judge::JUDGE_VERSION` bump.
	#[test]
	fn profile_texts_are_scoped_to_the_groups_own_owners() {
		let mut db = db();
		db.tell_profile("anna", "date things day-first", 7).unwrap();
		db.tell_profile("bob", "call me robert", 8).unwrap();
		let anna_owned: std::collections::BTreeSet<String> = ["anna".to_string()].into();
		assert_eq!(db.profile_texts(&anna_owned), vec![
			"date things day-first".to_string()
		]);
		let shared: std::collections::BTreeSet<String> =
			["anna".to_string(), "bob".to_string()].into();
		let both = db.profile_texts(&shared);
		assert_eq!(
			both,
			vec![
				"call me robert".to_string(),
				"date things day-first".to_string()
			],
			"newest word first, and that order is key bytes"
		);
	}

	fn seed_machine(db: &mut DB, machine: &str, owner: &str, members: &[&str]) {
		let mut facts = BTreeMap::new();
		for m in members {
			facts.insert(b3(&m), Facts {
				kind: "document".into(),
				name: format!("{m}.pdf"),
				media: format!("id_{m}"),
				owners: [owner.to_string()].into(),
				..Default::default()
			});
		}
		let existing: BTreeMap<B3, Facts> = db
			.facts_iter()
			.map(|(b, f)| (b.clone(), f.clone()))
			.collect();
		let mut all = existing;
		all.extend(facts);
		db.replace_facts(all);
		let mut dirs = BTreeMap::new();
		dirs.insert(format!("hosts/{machine}"), DirInfo {
			files: members.iter().map(|m| b3(&m)).collect(),
			..Default::default()
		});
		db.set_dirs(dirs);
	}

	/// **Seam 6's gate**: the device profile answers "which machine has my
	/// tax stuff", scoped to the asker — from the judgment's own `what`,
	/// nothing announced, nothing another owner can see.
	#[test]
	fn the_device_profile_names_the_machine_with_tax_stuff_scoped_to_its_owner() {
		let mut db = db();
		seed_machine(&mut db, "oldlaptop", "anna", &["t1", "t2"]);
		// Judge the machine root for real, through the same input hash the
		// pass would use — proves the door reads the judgment cache, not a
		// side channel.
		let g = db.groups()["hosts/oldlaptop"].clone();
		let input = crate::judge::canonical_input(&db, &g, None);
		let key = crate::judge::input_hash(&input);
		let out = crate::judge::JudgeOut {
			what: "a personal dev laptop, photos and tax paperwork".into(),
			shelf: crate::judge::Shelf::Keep,
			label: "home/taxes".into(),
			..Default::default()
		};
		db.remember(key.clone(), crate::judge::judgment_of("big", &out, 10, 1));
		// `group_judgment` reads the `Judged` memory, not the cache table
		// directly — the same bookkeeping `pass::judge_pass` writes after a
		// real call.
		db.judged_mut()
			.insert("hosts/oldlaptop".into(), crate::judge::Judged {
				key: key.to_string(),
				members: g.members.len() as u64,
				when: 1,
				..Default::default()
			});

		let mine = db.device_profiles("anna");
		assert_eq!(mine.len(), 1, "{mine:?}");
		assert_eq!(mine[0]["machine"], json!("oldlaptop"));
		assert!(
			mine[0]["what"].as_str().unwrap().contains("tax"),
			"{mine:?}"
		);

		// Scoped: a different owner sees nothing of anna's machine
		assert_eq!(db.device_profiles("bob"), Vec::<Value>::new());
	}

	/// **A tidy machine is still a machine.** A `Group`'s owners are its
	/// *direct* members' only, and a real home root holds no loose files
	/// at all — just `Documents/`, `Pictures/`, `Downloads/`. Asked
	/// directly, `hosts/<machine>` then belongs to nobody and drops off
	/// `GET /devices` entirely: the placard for the machine a person
	/// actually uses, missing, while the messy one shows. The owners are
	/// whoever owns anything beneath it.
	#[test]
	fn a_machine_whose_root_holds_only_folders_still_has_a_placard() {
		let mut db = db();
		let mut facts: BTreeMap<B3, Facts> = db
			.facts_iter()
			.map(|(b, f)| (b.clone(), f.clone()))
			.collect();
		for m in ["t1", "t2"] {
			facts.insert(b3(&m), Facts {
				kind: "document".into(),
				name: format!("{m}.pdf"),
				media: format!("id_{m}"),
				owners: ["anna".to_string()].into(),
				mtime: 1_562_198_400 * 1_000_000_000,
				..Default::default()
			});
		}
		db.replace_facts(facts);
		// The root itself carries nothing — every file is a folder down
		let mut dirs = BTreeMap::new();
		dirs.insert("hosts/tidy".to_string(), DirInfo::default());
		dirs.insert("hosts/tidy/Documents".to_string(), DirInfo {
			files: ["t1", "t2"].iter().map(|m| b3(&m)).collect(),
			..Default::default()
		});
		db.set_dirs(dirs);
		assert!(
			db.groups()["hosts/tidy"].owners.is_empty(),
			"nothing sits at the root itself"
		);

		let mine = db.device_profiles("anna");
		assert_eq!(mine.len(), 1, "the machine is hers all the same: {mine:?}");
		assert_eq!(mine[0]["machine"], json!("tidy"));
		assert_eq!(mine[0]["rhythm"], json!("active 2019"), "{mine:?}");

		// Still scoped: a housemate who owns nothing beneath it sees none
		assert_eq!(db.device_profiles("bob"), Vec::<Value>::new());
	}

	#[test]
	fn a_told_on_the_machine_group_reaches_its_own_prompt_like_any_other() {
		// "corrected by a told, like everything else": the group-targeted
		// told mechanism (`told::correct`) already feeds `canonical_input`'s
		// `told:` lines — this pins that a machine root is no exception.
		let mut db = db();
		seed_machine(&mut db, "oldlaptop", "anna", &["t1"]);
		db.correct(
			"anna",
			&[],
			Some("hosts/oldlaptop"),
			"actually this is my tax laptop",
			Default::default(),
			7,
		)
		.unwrap();
		let g = db.groups()["hosts/oldlaptop"].clone();
		let input = crate::judge::canonical_input(&db, &g, None);
		assert!(
			input.contains("told: \"actually this is my tax laptop\""),
			"{input}"
		);
	}

	#[test]
	fn rhythm_joins_the_device_profiles_evidence_for_free() {
		let mut db = db();
		seed_machine(&mut db, "oldlaptop", "anna", &["r1"]);
		{
			let f = db
				.facts_iter()
				.find(|(b, _)| **b == b3("r1"))
				.map(|(b, _)| b.clone())
				.unwrap();
			let mut facts: BTreeMap<B3, Facts> = db
				.facts_iter()
				.map(|(b, f)| (b.clone(), f.clone()))
				.collect();
			facts.get_mut(&f).unwrap().mtime =
				smuni::rules::civil_secs(2016, 1, 1).unwrap() * 1_000_000_000;
			db.replace_facts(facts);
		}
		let mine = db.device_profiles("anna");
		assert_eq!(mine[0]["rhythm"], json!("active 2016"));
	}

	/// **Ruling 6.** One shared file is enough to put a machine on this
	/// door, and the rhythm used to be the machine's whole span — so bob,
	/// who owns a single folder on anna's laptop, read the years anna has
	/// been using it. The years are hers, his are his, and the shared file
	/// is in both.
	#[test]
	fn a_machines_rhythm_is_the_askers_own_years() {
		let mut db = db();
		let year = |y: i64| smuni::rules::civil_secs(y, 6, 1).unwrap() * 1_000_000_000;
		let mut facts: BTreeMap<B3, Facts> = BTreeMap::new();
		for (hash, name, owners, mtime) in [
			("aa", "hers", vec!["anna"], year(2003)),
			("bb", "hers_too", vec!["anna"], year(2011)),
			("cc", "shared", vec!["anna", "bob"], year(2021)),
		] {
			facts.insert(b3(&hash), Facts {
				kind: "document".into(),
				name: format!("{name}.pdf"),
				media: format!("id_{name}"),
				owners: owners.iter().map(|o| o.to_string()).collect(),
				mtime,
				..Default::default()
			});
		}
		let members: std::collections::BTreeSet<B3> = facts.keys().cloned().collect();
		db.replace_facts(facts);
		let mut dirs = BTreeMap::new();
		dirs.insert("hosts/hers".to_string(), DirInfo {
			files: members,
			..Default::default()
		});
		db.set_dirs(dirs);

		let hers = db.device_profiles("anna");
		assert_eq!(hers[0]["rhythm"], json!("active 2003-2021"), "{hers:?}");
		let his = db.device_profiles("bob");
		assert_eq!(
			his[0]["rhythm"],
			json!("active 2021"),
			"the one file he owns, and no shape of her decade: {his:?}"
		);
	}
}
