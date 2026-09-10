//! Rhythm — mtime recency curves per subtree (`docs/kurji.md`, "The
//! device profile"): free evidence for the machine's placard, computed
//! from facts already held. No model call, no byte read — the axis no
//! listing shows, what someone actually *used*, day to day, against what
//! merely sits there.
//!
//! `Facts::mtime` already rides every probed record (the source machine's
//! own report), so this is pure aggregation: bucket a subtree's members by
//! the calendar year their bytes were last touched, and hand `describe_
//! group`'s prompt one line — "active 2014-2019" — that no by-date facet,
//! no listing, and no caption could ever say on its own.

use std::collections::BTreeMap;

use crate::{
	db::{B3, DB},
	groups::Group,
};

/// Is `id` a machine's own root — `hosts/<machine>`, not a directory
/// beneath it, and not `hosts` itself? Shape alone decides it: `groups`
/// never keys a root any deeper or shallower (`crate::groups::groups`).
pub fn is_host_root(id: &str) -> bool {
	id.strip_prefix("hosts/")
		.is_some_and(|rest| !rest.is_empty() && !rest.contains('/'))
}

/// Every hash beneath `id` — its own direct members, plus every child
/// group's, all the way down. The same walk `total_files` already sums;
/// here it collects the hashes themselves so their mtimes can be read.
pub fn subtree_members(groups: &BTreeMap<String, Group>, id: &str) -> Vec<B3> {
	let mut out = Vec::new();
	let mut stack = vec![id.to_string()];
	while let Some(id) = stack.pop() {
		let Some(g) = groups.get(&id) else { continue };
		out.extend(g.members.iter().cloned());
		stack.extend(g.children.iter().cloned());
	}
	out
}

/// A subtree's activity, by the calendar year of each member's `mtime` —
/// zero-cost: no field here wasn't already probed. Members with no mtime
/// (`0` — a drop with nothing to report) carry no evidence and are simply
/// absent, never guessed at.
pub fn active_years(db: &DB, members: &[B3]) -> BTreeMap<i64, u64> {
	let mut out = BTreeMap::new();
	for b3 in members {
		let Some(f) = db.get(b3) else { continue };
		if f.mtime == 0 {
			continue;
		}
		let (year, ..) = smuni::rules::civil_ymd(f.mtime / 1_000_000_000);
		*out.entry(year).or_insert(0u64) += 1;
	}
	out
}

/// "active 2014-2019" (a single year renders as "active 2019") — the
/// placard's one rhythm line, or `None` when nothing beneath carries an
/// mtime at all.
///
/// **These exact bytes go into the cache key.**
/// [`crate::judge::canonical_input`] embeds this string verbatim as its
/// `rhythm:` line, and the key is a hash of that whole text, so a
/// cosmetic edit here — a comma, "used" for "active", an en dash for the
/// hyphen — asks the big model the same question again for every group
/// the box holds, and asks it under a key nothing is standing at.
/// Changing the wording is changing the contract: bump
/// [`crate::judge::JUDGE_VERSION`] with it, so the old answers stand
/// while the new ones land. `rhythm_lines_render_a_span_or_a_single_
/// year_or_nothing_at_all` and `judge`'s own pin are what make that
/// deliberate rather than discovered.
pub fn rhythm_line(db: &DB, members: &[B3]) -> Option<String> {
	let years = active_years(db, members);
	let first = *years.keys().next()?;
	let last = *years.keys().next_back()?;
	Some(if first == last {
		format!("active {first}")
	} else {
		format!("active {first}-{last}")
	})
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeSet;

	use super::*;
	use crate::{db::Facts, groups::Provenance};

	/// A civil date as nanoseconds since epoch — `smuni::rules::civil_secs`
	/// (Hinnant's days-from-civil, the same algorithm `civil_ymd` inverts),
	/// dressed as the nanosecond unit `Facts::mtime` carries.
	fn ymd_mtime(y: i64, m: i64, d: i64) -> u64 {
		smuni::rules::civil_secs(y, m, d).unwrap() * 1_000_000_000
	}

	fn fact(mtime: u64) -> Facts {
		Facts {
			kind: "image".into(),
			name: "x.jpg".into(),
			media: "id_x".into(),
			owners: ["anna".to_string()].into(),
			mtime,
			..Default::default()
		}
	}

	#[test]
	fn a_host_root_is_exactly_two_segments_under_hosts() {
		assert!(is_host_root("hosts/laptop"));
		assert!(!is_host_root("hosts/laptop/old"));
		assert!(!is_host_root("hosts"));
		assert!(!is_host_root("hosts/"));
		assert!(!is_host_root("tree/laptop"));
	}

	/// The pin. These strings are cache-key bytes
	/// ([`rhythm_line`]'s own doc says why), so this test failing means
	/// the wording moved — which is a [`crate::judge::JUDGE_VERSION`]
	/// bump, never a re-blessed expectation.
	#[test]
	fn rhythm_lines_render_a_span_or_a_single_year_or_nothing_at_all() {
		let mut db = DB::default();
		let mut facts = std::collections::BTreeMap::new();
		facts.insert("aa".repeat(32), fact(ymd_mtime(2014, 3, 1)));
		facts.insert("bb".repeat(32), fact(ymd_mtime(2019, 7, 4)));
		facts.insert("cc".repeat(32), fact(0)); // no mtime at all
		db.replace_facts(facts);
		let members: Vec<B3> = ["aa", "bb", "cc"].iter().map(|s| s.repeat(32)).collect();
		assert_eq!(
			rhythm_line(&db, &members).as_deref(),
			Some("active 2014-2019")
		);

		let one_year: Vec<B3> = ["bb".repeat(32)].into();
		assert_eq!(rhythm_line(&db, &one_year).as_deref(), Some("active 2019"));

		let none: Vec<B3> = ["cc".repeat(32)].into();
		assert_eq!(rhythm_line(&db, &none), None, "no evidence, no guess");
	}

	#[test]
	fn subtree_members_walks_every_child_all_the_way_down() {
		let mut groups = std::collections::BTreeMap::new();
		let g = |id: &str, members: &[&str], children: &[&str]| Group {
			id: id.into(),
			kind: Provenance::Dir { path: id.into() },
			owners: Default::default(),
			members: members.iter().map(|s| s.repeat(32)).collect(),
			parent: None,
			children: children.iter().map(|s| s.to_string()).collect(),
			total_files: 0,
			depth: id.split('/').count() as u32,
			created: 0,
		};
		groups.insert("hosts/a".into(), g("hosts/a", &["r1"], &["hosts/a/b"]));
		groups.insert(
			"hosts/a/b".into(),
			g("hosts/a/b", &["r2"], &["hosts/a/b/c"]),
		);
		groups.insert("hosts/a/b/c".into(), g("hosts/a/b/c", &["r3"], &[]));
		let all: BTreeSet<B3> = subtree_members(&groups, "hosts/a").into_iter().collect();
		assert_eq!(
			all,
			["r1", "r2", "r3"].iter().map(|s| s.repeat(32)).collect(),
			"every level, not just the direct members"
		);
	}
}
