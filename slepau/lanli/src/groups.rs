//! Groups — the unit of judgment (`docs/lanli.md`, "Groups"). Every
//! content belongs to one group by **provenance**: the drop it came in
//! with (kurji's `X-Batch` stamp, and the folder inside the drop when a
//! whole folder was dropped), the ingested directory it sits in, or — for
//! records that predate the stamp, and for one-file drops — a chain on
//! the clock. No minimum size, no kind filter: the judgment decides what
//! it is looking at; the grouping does not pre-decide.
//!
//! Identity is the provenance key, derived every sweep, never persisted;
//! a person's answers hang off it (`crate::db::DB::answers`) and survive
//! re-derivation — as long as the key still derives. A chain's key is its
//! first member's arrival, and an *older* member arriving late moves that
//! first: the chain comes back under a new id, and the `judged`/`answers`
//! rows keyed to the old one are orphans until
//! [`crate::db::DB::regroup`] migrates them onto the group now holding
//! their members. Groups nest — a directory under a directory, a folder
//! inside a drop — and a parent's judgment is context for the child's.

use std::collections::{BTreeMap, BTreeSet};

use crate::db::{B3, DB, is_tree};

/// The clock chain's gap for records from before the stamp: one owner's
/// gallery drops whose `created` sit this close chain. A drop lands in
/// seconds; a minute apart is a different drop. (`LANLI_GROUP_GAP_SECS`
/// tunes it.)
pub const GROUP_GAP_SECS: u64 = 60;

/// The chain's gap for stamped one-file drops: a phone's auto-upload lands
/// one file every few minutes, and that is one group a day, not a big
/// call each. (`LANLI_SINGLE_GAP_SECS` tunes it.)
pub const SINGLE_GAP_SECS: u64 = 6 * 3600;

/// The two gaps as configured — the constants unless the household said
/// otherwise.
pub fn gaps() -> (u64, u64) {
	let num = |name: &str, default: u64| {
		crate::var(name)
			.and_then(|v| v.parse().ok())
			.unwrap_or(default)
	};
	(
		num("GROUP_GAP_SECS", GROUP_GAP_SECS),
		num("SINGLE_GAP_SECS", SINGLE_GAP_SECS),
	)
}

/// Where a group came from — its key's shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Provenance {
	/// A person's drop, by kurji's stamp; `path` is the folder inside the
	/// drop (empty at the drop's root).
	Drop { batch: String, path: String },
	/// An ingested directory — the walked path (`hosts/<machine>/…`).
	Dir { path: String },
	/// One cohort's drops chained on the clock — the whole owner set, not
	/// one owner of it: a file two people share chains once, into a group
	/// either of them can answer. "Is this chain mine?" is
	/// `owners.contains(user)`, no id to take apart.
	Chain { owners: BTreeSet<String> },
}

/// The owner segment of a chain's id: the set, sorted, joined with `+`.
///
/// `+` is a separator no name can carry — auth allows `[a-z0-9_]{3,10}`
/// (`config/regex.toml`) — so two different cohorts can never derive the
/// same segment. `_` would be ambiguous both ways (`anna_b` + `ob` reads
/// the same as `anna` + `b_ob`) and is the house's proquint separator
/// besides; `/` would make the flat `chain/<owners>/<first>` look nested.
/// A `BTreeSet` is already sorted, so the same cohort keys the same every
/// sweep.
fn chain_key(owners: &BTreeSet<String>) -> String {
	owners
		.iter()
		.map(String::as_str)
		.collect::<Vec<_>>()
		.join("+")
}

/// One group, as [`groups`] derives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
	/// `drop/<batch>[/<path>]`, the dir path itself, or
	/// `chain/<owners>/<first created>` — [`chain_key`] joins the owners.
	pub id: String,
	pub kind: Provenance,
	/// The members' owners, united: a shared machine or an event two
	/// people dropped is one group, asked once, answerable by any of them.
	pub owners: BTreeSet<String>,
	/// The direct members, hash-sorted.
	pub members: Vec<B3>,
	pub parent: Option<String>,
	/// The child groups' ids, sorted.
	pub children: Vec<String>,
	/// Members here and beneath.
	pub total_files: u64,
	/// `hosts/<machine>` is 2; a drop's root is 0, a folder inside it 1+.
	pub depth: u32,
	/// The earliest member's arrival, seconds — the chain's key, the
	/// drop's date line. A group with no dated members of its own takes
	/// its children's earliest, so a drop whose files all sit in folders
	/// dates from its files instead of from 1970.
	pub created: u64,
}

impl Group {
	pub fn is_dir(&self) -> bool { matches!(self.kind, Provenance::Dir { .. }) }

	/// Where these came from, for a person: "dropped by hand, Sep 4 2026",
	/// "laptop · old/tmp", "one by one, Sep 4 2026".
	pub fn from_line(&self) -> String {
		let day = day_line(self.created);
		match &self.kind {
			Provenance::Drop { path, .. } if path.is_empty() => {
				format!("dropped by hand, {day}")
			},
			Provenance::Drop { path, .. } => format!("{path}/ in a drop, {day}"),
			Provenance::Chain { .. } => format!("one by one, {day}"),
			Provenance::Dir { path } => match path.strip_prefix("hosts/") {
				Some(rest) => rest.replacen('/', " · ", 1),
				None => path.clone(),
			},
		}
	}

	/// The one line the prompt and a card open with: what kind of together
	/// this is, and how big.
	pub fn label(&self) -> String {
		let n = self.total_files;
		let files = if n == 1 {
			"1 file".to_string()
		} else {
			format!("{n} files")
		};
		match &self.kind {
			Provenance::Drop { path, .. } if path.is_empty() => {
				format!("drop {} ({files})", clock_line(self.created))
			},
			Provenance::Drop { path, .. } => {
				format!(
					"folder {path}/ in a drop {} ({files})",
					clock_line(self.created)
				)
			},
			Provenance::Dir { path } => {
				let dirs = self.children.len();
				if dirs == 0 {
					format!("dir {path} ({files})")
				} else {
					format!("dir {path} ({files}, {dirs} dirs)")
				}
			},
			Provenance::Chain { .. } => {
				format!("one by one around {} ({files})", clock_line(self.created))
			},
		}
	}
}

/// `2026-08-28 12:05`, UTC.
pub fn clock_line(secs: u64) -> String {
	let (y, m, d) = smuni::rules::civil_ymd(secs);
	let rest = secs % 86_400;
	format!(
		"{y:04}-{m:02}-{d:02} {:02}:{:02}",
		rest / 3600,
		(rest % 3600) / 60
	)
}

/// "Sep 4 2026" — the day a card says its files arrived.
pub fn day_line(secs: u64) -> String {
	const MONTHS: [&str; 12] = [
		"Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
	];
	let (y, m, d) = smuni::rules::civil_ymd(secs);
	format!("{} {d} {y}", MONTHS[(m.clamp(1, 12) - 1) as usize])
}

/// The groups in the current facts and dirs, by id.
pub fn groups(db: &DB) -> BTreeMap<String, Group> {
	let mut out: BTreeMap<String, Group> = BTreeMap::new();

	// ── ingested directories: the walk's dirs, hosts/<machine> and below ──
	// Anything with a place in a walked directory — the attic's, or a name
	// under tree/ — is never loose
	let mut spotted: BTreeSet<&B3> = BTreeSet::new();
	for (path, dir) in db.dirs() {
		spotted.extend(dir.files.iter());
		if is_tree(path) || path.is_empty() {
			continue;
		}
		let depth = path.split('/').count() as u32;
		if depth < 2 {
			continue; // "hosts" itself is the machines' shelf, not a place
		}
		let members: Vec<B3> = dir.files.iter().cloned().collect();
		let parent = path
			.rsplit_once('/')
			.map(|(p, _)| p.to_string())
			.filter(|p| p.split('/').count() >= 2);
		out.insert(path.clone(), Group {
			id: path.clone(),
			kind: Provenance::Dir { path: path.clone() },
			owners: owners_of(db, &members),
			created: created_of(db, &members),
			members,
			parent,
			children: Vec::new(),
			total_files: 0,
			depth,
		});
	}

	// ── drops: the stamp, and the folder inside it ──
	let mut by_drop: BTreeMap<&str, Vec<(&str, &B3)>> = BTreeMap::new();
	// Loose arrivals per owner *set*, the stamped one-file drops apart from
	// the records that predate the stamp: each chains by its own gap. The
	// bucket is the whole set, never one owner at a time — a co-owned file
	// belongs to one chain both of them hold, not to one chain each (D4).
	// The bucket: the loose set plus whether the gap was seen, per owner-pair.
	#[allow(
		clippy::type_complexity,
		reason = "the loose-set bucket, spelled at its one use"
	)]
	let mut loose: BTreeMap<(&BTreeSet<String>, bool), Vec<(u64, &B3)>> = BTreeMap::new();
	for (b3, f) in db.facts_iter() {
		if f.owners.is_empty() || f.arrived == "ingest" || spotted.contains(b3) {
			continue;
		}
		if f.arrived == "drop" && !f.drop.is_empty() {
			by_drop
				.entry(f.drop.as_str())
				.or_default()
				.push((f.drop_path.as_str(), b3));
		} else if f.created > 0 {
			loose
				.entry((&f.owners, false))
				.or_default()
				.push((f.created, b3));
		}
	}
	for (batch, mut rows) in by_drop {
		if rows.len() == 1 && rows[0].0.is_empty() {
			// One file by hand joins its owners' chain: a phone's day, one
			// group — never a big call per photo, and never one per owner
			let b3 = rows[0].1;
			if let Some(f) = db.get(b3)
				&& f.created > 0
			{
				loose
					.entry((&f.owners, true))
					.or_default()
					.push((f.created, b3));
			}
			continue;
		}
		rows.sort();
		let root = format!("drop/{batch}");
		let mut by_path: BTreeMap<&str, Vec<B3>> = BTreeMap::new();
		for (path, b3) in rows {
			by_path.entry(path).or_default().push(*b3);
		}
		// Every folder on the way to a member exists, members or not
		let mut paths: BTreeSet<String> = BTreeSet::new();
		for path in by_path.keys().filter(|p| !p.is_empty()) {
			let mut acc = String::new();
			for seg in path.split('/') {
				acc = if acc.is_empty() {
					seg.to_string()
				} else {
					format!("{acc}/{seg}")
				};
				paths.insert(acc.clone());
			}
		}
		let members = by_path.remove("").unwrap_or_default();
		let created = created_of(db, &members);
		out.insert(root.clone(), Group {
			id: root.clone(),
			kind: Provenance::Drop {
				batch: batch.to_string(),
				path: String::new(),
			},
			owners: owners_of(db, &members),
			members,
			parent: None,
			children: Vec::new(),
			total_files: 0,
			depth: 0,
			created,
		});
		for path in paths {
			let members = by_path.remove(path.as_str()).unwrap_or_default();
			let id = format!("{root}/{path}");
			let parent = match path.rsplit_once('/') {
				Some((p, _)) => format!("{root}/{p}"),
				None => root.clone(),
			};
			let depth = path.split('/').count() as u32;
			out.insert(id.clone(), Group {
				id,
				kind: Provenance::Drop {
					batch: batch.to_string(),
					path,
				},
				owners: owners_of(db, &members),
				created: created_of(db, &members),
				members,
				parent: Some(parent),
				children: Vec::new(),
				total_files: 0,
				depth,
			});
		}
	}

	// ── chains: one cohort's loose arrivals, by the clock ──
	// `chain/<owners>/<first created>`, and `first` is a fact about the
	// corpus rather than about the group: an older record syncing in later,
	// or a member bridging two runs, moves it and the chain re-keys.
	// Nothing here follows the move — `crate::db::DB::regroup` migrates the
	// `judged`/`answers` rows whose group id vanished onto the group now
	// holding their members. That migration is load-bearing on the first
	// boot after the owner-set keys land, too: every co-owned chain
	// re-keys at once, from `chain/anna/…` to `chain/anna+bob/…`.
	let (group_gap, single_gap) = gaps();
	for ((owners, stamped), mut rows) in loose {
		rows.sort();
		let gap = if stamped { single_gap } else { group_gap };
		let key = chain_key(owners);
		let mut run: Vec<(u64, &B3)> = Vec::new();
		let close = |run: &mut Vec<(u64, &B3)>, out: &mut BTreeMap<String, Group>| {
			if run.is_empty() {
				return;
			}
			let first = run[0].0;
			let mut members: Vec<B3> = run.iter().map(|(_, b3)| *(*b3)).collect();
			members.sort();
			members.dedup();
			let id = format!("chain/{key}/{first}");
			out.insert(id.clone(), Group {
				id,
				kind: Provenance::Chain {
					owners: owners.clone(),
				},
				owners: owners.clone(),
				members,
				parent: None,
				children: Vec::new(),
				total_files: 0,
				depth: 0,
				created: first,
			});
			run.clear();
		};
		let mut last = 0u64;
		for row in rows {
			let created = row.0;
			if !run.is_empty() && created.saturating_sub(last) > gap {
				close(&mut run, &mut out);
			}
			run.push(row);
			last = created;
		}
		close(&mut run, &mut out);
	}

	// ── the tree: children, and the totals beneath ──
	let ids: Vec<String> = out.keys().cloned().collect();
	for id in &ids {
		if let Some(parent) = out[id].parent.clone()
			&& out.contains_key(&parent)
		{
			out.get_mut(&parent).unwrap().children.push(id.clone());
		}
	}
	// Deepest first, so a parent sums children already summed — and dates
	// itself from children already dated
	let mut order: Vec<String> = ids.clone();
	order.sort_by_key(|id| std::cmp::Reverse(id.matches('/').count()));
	for id in order {
		let own = out[&id].members.len() as u64;
		let beneath: u64 = out[&id]
			.children
			.iter()
			.map(|c| out.get(c).map(|g| g.total_files).unwrap_or(0))
			.sum();
		// A drop whose files all sit in folders has no member of its own to
		// date its root by, and 0 renders as Jan 1 1970. Take the children's
		// earliest instead; deepest first means an empty folder in between
		// already has its own by now, so the date climbs from wherever the
		// files actually are (R18).
		let created = out[&id].created;
		let created = if created > 0 {
			created
		} else {
			out[&id]
				.children
				.iter()
				.filter_map(|c| out.get(c))
				.map(|g| g.created)
				.filter(|c| *c > 0)
				.min()
				.unwrap_or(0)
		};
		let g = out.get_mut(&id).unwrap();
		g.children.sort();
		g.total_files = own + beneath;
		g.created = created;
	}
	out
}

fn owners_of(db: &DB, members: &[B3]) -> BTreeSet<String> {
	members
		.iter()
		.filter_map(|b3| db.get(b3))
		.flat_map(|f| f.owners.iter().cloned())
		.collect()
}

fn created_of(db: &DB, members: &[B3]) -> u64 {
	members
		.iter()
		.filter_map(|b3| db.get(b3))
		.map(|f| f.created)
		.filter(|c| *c > 0)
		.min()
		.unwrap_or(0)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::db::{DirInfo, Facts, b3};

	const T: u64 = 1_756_382_400; // 2026-08-28 12:00 UTC

	#[test]
	fn a_from_line_reads_like_a_person_says_it() {
		let g = |kind| Group {
			id: "g".into(),
			kind,
			owners: Default::default(),
			members: vec![],
			parent: None,
			children: vec![],
			total_files: 1,
			depth: 0,
			created: T,
		};
		assert_eq!(
			g(Provenance::Drop {
				batch: "b".into(),
				path: String::new()
			})
			.from_line(),
			"dropped by hand, Aug 28 2025"
		);
		assert_eq!(
			g(Provenance::Drop {
				batch: "b".into(),
				path: "scans".into()
			})
			.from_line(),
			"scans/ in a drop, Aug 28 2025"
		);
		assert_eq!(
			g(Provenance::Chain {
				owners: ["anna".to_string()].into()
			})
			.from_line(),
			"one by one, Aug 28 2025"
		);
		assert_eq!(
			g(Provenance::Dir {
				path: "hosts/laptop/old/tmp".into()
			})
			.from_line(),
			"laptop · old/tmp"
		);
		assert_eq!(
			g(Provenance::Dir {
				path: "hosts/laptop".into()
			})
			.from_line(),
			"laptop"
		);
		assert_eq!(day_line(0), "Jan 1 1970");
	}

	fn dropped(name: &str, drop: &str, path: &str, created: u64) -> Facts {
		Facts {
			kind: "image".into(),
			name: name.into(),
			media: format!("id_{name}"),
			owners: ["anna".to_string()].into(),
			created,
			arrived: "drop".into(),
			drop: drop.into(),
			drop_path: path.into(),
			..Default::default()
		}
	}

	fn old(name: &str, created: u64) -> Facts {
		Facts {
			kind: "image".into(),
			name: name.into(),
			media: format!("id_{name}"),
			owners: ["anna".to_string()].into(),
			created,
			..Default::default()
		}
	}

	/// An old record like [`old`], but shared by a cohort.
	fn shared(name: &str, owners: &[&str], created: u64) -> Facts {
		Facts {
			owners: owners.iter().map(|o| o.to_string()).collect(),
			..old(name, created)
		}
	}

	/// A one-file drop like [`dropped`], but shared by a cohort.
	fn shared_drop(name: &str, drop: &str, owners: &[&str], created: u64) -> Facts {
		Facts {
			owners: owners.iter().map(|o| o.to_string()).collect(),
			..dropped(name, drop, "", created)
		}
	}

	fn db_of(rows: Vec<(&str, Facts)>) -> DB {
		let mut db = DB::default();
		db.replace_facts(rows.into_iter().map(|(stem, f)| (b3(stem), f)).collect());
		db
	}

	#[test]
	fn a_stamped_drop_is_one_group_and_a_folder_in_it_nests() {
		let db = db_of(vec![
			("a1", dropped("a.jpg", "drop_one", "", T)),
			("a2", dropped("b.jpg", "drop_one", "", T + 1)),
			(
				"a3",
				dropped("c.jpg", "drop_one", "Photos 2019/june", T + 2),
			),
			("a4", dropped("d.jpg", "drop_one", "Photos 2019", T + 3)),
		]);
		let gs = groups(&db);
		let root = &gs["drop/drop_one"];
		assert_eq!(root.members, vec![b3("a1"), b3("a2")]);
		assert_eq!(root.children, vec!["drop/drop_one/Photos 2019".to_string()]);
		assert_eq!(root.total_files, 4);
		assert_eq!(root.depth, 0);
		let june = &gs["drop/drop_one/Photos 2019/june"];
		assert_eq!(june.parent.as_deref(), Some("drop/drop_one/Photos 2019"));
		assert_eq!(june.depth, 2);
		assert_eq!(gs["drop/drop_one/Photos 2019"].total_files, 2);
		assert_eq!(root.label(), "drop 2025-08-28 12:00 (4 files)");
	}

	#[test]
	fn old_records_chain_by_the_minute_and_one_file_drops_by_the_hours() {
		let db = db_of(vec![
			// three old drops: 11:52, 11:54, 12:05 — two minutes apart is two
			("o1", old("nrf24.png", T - 480)),
			("o2", old("Aphie.webp", T - 360)),
			("o3", old("Aphie.jpeg", T - 359)),
			("o4", old("png_1.png", T + 300)),
			("o5", old("png_2.png", T + 301)),
			// a phone's day: one file each, minutes apart, one group
			("p1", dropped("PXL_1.jpg", "drop_p1", "", T + 3600)),
			("p2", dropped("PXL_2.jpg", "drop_p2", "", T + 3600 + 900)),
			("p3", dropped("PXL_3.jpg", "drop_p3", "", T + 3600 + 1800)),
		]);
		let gs = groups(&db);
		let mut ids: Vec<&String> = gs.keys().collect();
		ids.sort();
		assert_eq!(ids, vec![
			&format!("chain/anna/{}", T - 480),
			&format!("chain/anna/{}", T - 360),
			&format!("chain/anna/{}", T + 300),
			&format!("chain/anna/{}", T + 3600),
		]);
		assert_eq!(gs[&format!("chain/anna/{}", T + 3600)].members.len(), 3);
		assert_eq!(gs[&format!("chain/anna/{}", T - 360)].members.len(), 2);
		assert_eq!(
			gs[&format!("chain/anna/{}", T - 480)].members.len(),
			1,
			"a single is a chain of one"
		);
	}

	#[test]
	fn a_file_two_people_share_chains_once_not_once_each() {
		// anna's own, bob's own, and one they both hold: three cohorts,
		// three chains, and the shared file sits in exactly one of them
		let db = db_of(vec![
			("c1", shared("anna.jpg", &["anna"], T)),
			("c2", shared("ours.jpg", &["anna", "bob"], T + 1)),
			("c3", shared("bob.jpg", &["bob"], T + 2)),
		]);
		let gs = groups(&db);
		let mut ids: Vec<&String> = gs.keys().collect();
		ids.sort();
		assert_eq!(ids, vec![
			&format!("chain/anna+bob/{}", T + 1),
			&format!("chain/anna/{}", T),
			&format!("chain/bob/{}", T + 2),
		]);
		let ours = &gs[&format!("chain/anna+bob/{}", T + 1)];
		assert_eq!(ours.members, vec![b3("c2")]);
		let both: BTreeSet<String> = ["anna".to_string(), "bob".to_string()].into();
		assert_eq!(
			ours.owners, both,
			"one group, asked once, either can answer"
		);
		assert_eq!(ours.kind, Provenance::Chain {
			owners: both.clone()
		});
		let holding: Vec<&String> = gs
			.values()
			.filter(|g| g.members.contains(&b3("c2")))
			.map(|g| &g.id)
			.collect();
		assert_eq!(
			holding.len(),
			1,
			"every content belongs to one group: {holding:?}"
		);
	}

	#[test]
	fn a_one_file_drop_two_people_share_joins_one_chain() {
		// The by-hand path falls back to the chain, and it must fall back
		// to the cohort's chain — not to one chain per owner
		let db = db_of(vec![
			("d1", shared_drop("ours.jpg", "drop_a", &["anna", "bob"], T)),
			(
				"d2",
				shared_drop("more.jpg", "drop_b", &["anna", "bob"], T + 900),
			),
			("d3", shared_drop("mine.jpg", "drop_c", &["anna"], T + 30)),
		]);
		let gs = groups(&db);
		let mut ids: Vec<&String> = gs.keys().collect();
		ids.sort();
		assert_eq!(ids, vec![
			&format!("chain/anna+bob/{T}"),
			&format!("chain/anna/{}", T + 30),
		]);
		let ours = &gs[&format!("chain/anna+bob/{T}")];
		assert_eq!(ours.members, vec![b3("d1"), b3("d2")]);
		assert_eq!(ours.owners, ["anna".to_string(), "bob".to_string()].into());
	}

	#[test]
	fn a_drop_whose_files_all_sit_in_folders_dates_from_them() {
		let db = db_of(vec![
			("f1", dropped("a.jpg", "drop_two", "trip/day one", T + 60)),
			("f2", dropped("b.jpg", "drop_two", "trip/day two", T)),
		]);
		let gs = groups(&db);
		let root = &gs["drop/drop_two"];
		assert!(root.members.is_empty(), "every file is in a folder");
		assert_eq!(root.created, T, "the earliest file beneath, not 1970");
		assert_eq!(root.label(), "drop 2025-08-28 12:00 (2 files)");
		assert_eq!(
			gs["drop/drop_two/trip"].created, T,
			"an empty folder in between climbs too"
		);
		assert_eq!(gs["drop/drop_two/trip/day one"].created, T + 60);
	}

	#[test]
	fn ingested_dirs_are_groups_from_the_machine_down_and_never_the_tree() {
		let mut db = db_of(vec![
			("i1", old("shot.jpg", T)),
			("i2", old("notes.txt", T)),
			("t1", old("filed.jpg", T)),
		]);
		let dir = |files: &[&str], subdirs: u64| DirInfo {
			files: files.iter().map(|s| b3(s)).collect(),
			subdirs,
			..Default::default()
		};
		db.set_dirs(
			[
				("".to_string(), dir(&[], 2)),
				("hosts".to_string(), dir(&[], 1)),
				("hosts/laptop".to_string(), dir(&[], 1)),
				("hosts/laptop/old".to_string(), dir(&["i1"], 1)),
				("hosts/laptop/old/notes".to_string(), dir(&["i2"], 0)),
				("tree/photos".to_string(), dir(&["t1"], 0)),
			]
			.into(),
		);
		let gs = groups(&db);
		assert!(
			!gs.contains_key("hosts")
				&& !gs.contains_key("")
				&& !gs.contains_key("tree/photos")
		);
		let laptop = &gs["hosts/laptop"];
		assert_eq!(laptop.depth, 2);
		assert_eq!(laptop.parent, None);
		assert_eq!(laptop.children, vec!["hosts/laptop/old".to_string()]);
		assert_eq!(laptop.total_files, 2);
		assert_eq!(
			gs["hosts/laptop/old/notes"].parent.as_deref(),
			Some("hosts/laptop/old")
		);
		// an ingested file never chains, a filed one neither
		assert!(
			gs.keys().all(|k| !k.starts_with("chain/")),
			"{:?}",
			gs.keys()
		);
	}
}
