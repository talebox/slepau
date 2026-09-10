//! Naming: the (dir, name) → id half of the path map.
//!
//! Line 1 is canon; the filename is a derived view — `standardize(title)`,
//! the `ref` the server already extracts. This module owns the clash rule
//! from `docs/dacru.md`:
//!
//! - scope is per directory (and the namespace includes derived dirs — one
//!   *stem* claim covers `trip.md` and `trip/`);
//! - **the incumbent keeps the clean name**, judged per device-view: the
//!   name this mount was already resolving keeps resolving to the same
//!   note here, the arriving note wears the `<name>_<id>` suffix locally;
//! - empty ref degrades to the same rule with an empty name: `<id>`;
//! - stems truncate at 200 bytes, and truncation-manufactured clashes are
//!   covered by the same suffix rule.
//!
//! FUSE never appears here; grace names (M2) will live here too, as a
//! flag on the claims this module already keeps.

use std::collections::HashMap;

use crate::{naming, tree::Id};

/// Longest stem, in bytes. Filesystems cap names at 255; a suffixed clash
/// still has to fit after this. The cap itself lives in
/// [`dacru::naming`](naming), which owns the clash rule for every room.
pub const MAX_STEM_BYTES: usize = naming::NAME_CAP;

/// A directory, as the claims table keys it
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Dir {
	Root,
	Note(Id),
}

/// The per-device incumbency table: who holds each clean stem, per dir.
/// In-memory for the mount session; M2 persists it beside the grace names.
#[derive(Debug, Default)]
pub struct Names {
	claims: HashMap<(Dir, String), Id>,
}

impl Names {
	/// Assigns stems to one directory's members.
	///
	/// `members` are `(id, ref)` in a deterministic order (the tree hands
	/// them over sorted by `(created, id)`); the claims table, not that
	/// order, is what keeps a name meaning the same note across rebuilds.
	///
	/// `reserved` maps stems that are spoken for outside this listing —
	/// grace names, local drafts, frozen open files. A member whose base is
	/// reserved by someone else wears the suffix; the reserver itself (a
	/// note reclaiming its own grace name) keeps the clean stem.
	///
	/// Returns `(id, stem)` — callers append `.md` / nothing themselves.
	pub fn assign(
		&mut self,
		dir: &Dir,
		members: &[(Id, String)],
		reserved: &HashMap<String, Id>,
	) -> Vec<(Id, String)> {
		// Group members by their (truncated) base name, keeping order
		let mut groups: Vec<(String, Vec<Id>)> = Vec::new();
		for (id, r#ref) in members {
			let base = truncate(r#ref, MAX_STEM_BYTES);
			if base.is_empty() {
				// Unnameable: the id is the whole name, and ids don't clash
				continue;
			}
			match groups.iter_mut().find(|(b, _)| b == base) {
				Some((_, ids)) => ids.push(id.clone()),
				None => groups.push((base.to_string(), vec![id.clone()])),
			}
		}

		let mut out = Vec::with_capacity(members.len());
		for (base, ids) in groups {
			let key = (dir.clone(), base.clone());
			// A reserved base belongs to its reserver, or to nobody here; an
			// unreserved one goes to the incumbent — a claim held by a note
			// that left this dir (or lost this base) is up for grabs
			//
			// A holder that *is* in this dir under a different base (its title
			// moved, its grace name kept the old one) reserves this base for
			// nobody: `ids` is what claims *this* base, so the arrivals all
			// wear suffixes and the clean stem stays parked on the grace name
			// that still resolves. That is right — but it is also the input
			// that made the old full rebuild oscillate, one name flipping
			// between rebuilds, so it is the first thing to reach for when a
			// name won't hold still (P1's incremental projection).
			let owner: Option<Id> = match reserved.get(&base) {
				Some(holder) => ids.contains(holder).then(|| {
					self.claims.insert(key, holder.clone());
					holder.clone()
				}),
				None => match self.claims.get(&key) {
					Some(held) if ids.contains(held) => Some(held.clone()),
					_ => {
						let first = ids[0].clone();
						self.claims.insert(key, first.clone());
						Some(first)
					},
				},
			};
			for id in ids {
				let stem = if Some(&id) == owner.as_ref() {
					base.clone()
				} else {
					suffixed(&base, &id)
				};
				out.push((id, stem));
			}
		}
		// Empty refs, in members order
		for (id, r#ref) in members {
			if truncate(r#ref, MAX_STEM_BYTES).is_empty() {
				out.push((id.clone(), id.clone()));
			}
		}
		out
	}
}

/// `<base>_<id>`, with the base cut so the whole stem stays under the cap.
///
/// [`naming::suffixed`]'s appending mode — a note's stem takes its `.md`
/// above this module, so there is no extension here to suffix *before*
/// (which is the dock's shape, and the other half of the same function).
fn suffixed(base: &str, id: &str) -> String { naming::suffixed(base, id, false) }

/// Longest prefix of `v` that fits in `max` bytes, on a char boundary
fn truncate(v: &str, max: usize) -> &str { naming::truncate_bytes(v, max) }

#[cfg(test)]
mod tests {
	use super::*;

	fn m(pairs: &[(&str, &str)]) -> Vec<(Id, String)> {
		pairs
			.iter()
			.map(|(id, r)| (id.to_string(), r.to_string()))
			.collect()
	}

	fn stems(assigned: &[(Id, String)]) -> HashMap<String, String> {
		assigned
			.iter()
			.map(|(id, stem)| (id.clone(), stem.clone()))
			.collect()
	}

	fn free() -> HashMap<String, Id> { HashMap::new() }

	#[test]
	fn distinct_refs_keep_their_own_names() {
		let mut n = Names::default();
		let a = stems(&n.assign(
			&Dir::Root,
			&m(&[("aaaaa", "trip"), ("bbbbb", "cabin")]),
			&free(),
		));
		assert_eq!(a["aaaaa"], "trip");
		assert_eq!(a["bbbbb"], "cabin");
	}

	#[test]
	fn the_incumbent_keeps_the_clean_name() {
		let mut n = Names::default();
		// First build: only aaaaa holds "trip"
		n.assign(&Dir::Root, &m(&[("aaaaa", "trip")]), &free());
		// A second "Trip" arrives — and sorts *before* the incumbent
		let a = stems(&n.assign(
			&Dir::Root,
			&m(&[("bbbbb", "trip"), ("aaaaa", "trip")]),
			&free(),
		));
		assert_eq!(a["aaaaa"], "trip", "the name keeps meaning the same note");
		assert_eq!(a["bbbbb"], "trip_bbbbb", "the arrival wears the suffix");
		// And it stays that way on every rebuild
		let a = stems(&n.assign(
			&Dir::Root,
			&m(&[("bbbbb", "trip"), ("aaaaa", "trip")]),
			&free(),
		));
		assert_eq!(
			(a["aaaaa"].as_str(), a["bbbbb"].as_str()),
			("trip", "trip_bbbbb")
		);
	}

	#[test]
	fn a_departed_incumbent_frees_the_name() {
		let mut n = Names::default();
		n.assign(
			&Dir::Root,
			&m(&[("aaaaa", "trip"), ("bbbbb", "trip")]),
			&free(),
		);
		// aaaaa is gone (deleted, reparented, retitled), and nothing reserves
		// the name — grace does that, one layer up
		let a = stems(&n.assign(&Dir::Root, &m(&[("bbbbb", "trip")]), &free()));
		assert_eq!(a["bbbbb"], "trip");
	}

	#[test]
	fn a_reserved_name_suffixes_everyone_but_its_reserver() {
		let mut n = Names::default();
		// A grace name held by a note not in this listing: nobody here may
		// take the clean stem — the case where a fresh note takes the name
		// and an editor's next O_TRUNC destroys someone else's content
		let reserved: HashMap<String, Id> =
			[("trip".to_string(), "zzzzz".to_string())].into();
		let a = stems(&n.assign(&Dir::Root, &m(&[("bbbbb", "trip")]), &reserved));
		assert_eq!(a["bbbbb"], "trip_bbbbb");
		// The reserver itself keeps the clean name (its own grace name)
		let a = stems(&n.assign(
			&Dir::Root,
			&m(&[("bbbbb", "trip"), ("zzzzz", "trip")]),
			&reserved,
		));
		assert_eq!(a["zzzzz"], "trip");
		assert_eq!(a["bbbbb"], "trip_bbbbb");
	}

	#[test]
	fn clash_scope_is_per_directory() {
		let mut n = Names::default();
		n.assign(&Dir::Root, &m(&[("aaaaa", "trip")]), &free());
		let a = stems(&n.assign(
			&Dir::Note("ppppp".into()),
			&m(&[("bbbbb", "trip")]),
			&free(),
		));
		assert_eq!(a["bbbbb"], "trip", "another dir is another namespace");
	}

	#[test]
	fn empty_refs_degrade_to_the_id() {
		let mut n = Names::default();
		let a = stems(&n.assign(&Dir::Root, &m(&[("aaaaa", ""), ("bbbbb", "")]), &free()));
		assert_eq!(a["aaaaa"], "aaaaa");
		assert_eq!(a["bbbbb"], "bbbbb");
	}

	#[test]
	fn truncation_manufactures_clashes_and_the_suffix_covers_them() {
		let long_a = "a".repeat(300);
		let long_b = format!("{}b", "a".repeat(299));
		let mut n = Names::default();
		let a = stems(&n.assign(
			&Dir::Root,
			&m(&[("aaaaa", &long_a), ("bbbbb", &long_b)]),
			&free(),
		));
		assert_eq!(a["aaaaa"], "a".repeat(MAX_STEM_BYTES));
		assert_eq!(
			a["bbbbb"],
			format!("{}_bbbbb", "a".repeat(MAX_STEM_BYTES - "_bbbbb".len()))
		);
		assert!(a["bbbbb"].len() <= MAX_STEM_BYTES);
	}

	#[test]
	fn truncation_lands_on_char_boundaries() {
		// Multibyte char straddling the cap
		let v = format!("{}é", "x".repeat(MAX_STEM_BYTES - 1));
		assert_eq!(truncate(&v, MAX_STEM_BYTES), "x".repeat(MAX_STEM_BYTES - 1));
	}
}
