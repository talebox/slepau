//! **Conflict copies, named by the losing op** (`docs/replication.md`,
//! "Conflict copies, not merges"; `docs/family_implementation.md`, Wave 3a).
//!
//! A concurrent edit never merges — promise 6 — it lands beside the
//! original as a copy a human empties from the inbox. What replication adds
//! is that every replica computes the *same* copy: the id is a function of
//! the write that lost, not of the box that happened to notice first, so
//! two boxes that hold the same facts name the same copy.
//!
//! Three callers share this one arithmetic: the live stale-write path
//! (`socket::write_journaled`), [`super::def::DBData::apply`] replaying a
//! fact, and [`super::fold`] folding the whole set. A second derivation
//! anywhere would be a second id on the day it mattered.
//!
//! The naming conventions are chunk's own and do not move: the copy carries
//! the [`CONFLICT_OF`] prop naming the original, its line-1 title gets the
//! op in parentheses, and the original is added as a parent so the copy
//! surfaces in place. Copies already on disk — random ids and all — keep
//! reading: nothing here reinterprets them, the fold places them as the
//! ordinary notes their facts say they are.

use common::utils::{REGEX_TITLE, fnv1a};

use super::{
	chunk::{Chunk, ChunkId},
	view::CONFLICT_OF,
};

/// Builds a conflict copy's value out of the write that lost the race:
/// the writer's text verbatim, its title suffixed with the op so a human
/// can tell the two apart, the original added as a parent (so the copy
/// surfaces in place, under what it forked from), and the marker the
/// inbox keys off.
pub fn conflict_value(value: &str, original: ChunkId, op: &str) -> String {
	let original = original.to_quint();
	let mut out = match REGEX_TITLE.captures(value) {
		Some(c) => {
			let title = c.get(1).map(|m| m.as_str().trim()).unwrap_or("Conflict");
			let mut parents = c
				.get(2)
				.map(|m| {
					m.as_str()
						.split(',')
						.map(|v| v.trim().to_owned())
						.filter(|v| !v.is_empty())
						.collect::<Vec<_>>()
				})
				.unwrap_or_default();
			if !parents.contains(&original) {
				parents.push(original.clone());
			}
			let rest = &value[c.get(0).unwrap().end()..];
			format!("# {title} ({op}) -> {}\n{rest}", parents.join(", "))
		},
		// No title line to hang the parent off: give the copy one
		None => format!("# Conflict ({op}) -> {original}\n{value}"),
	};
	if !out.ends_with('\n') {
		out.push('\n');
	}
	out.push_str(&format!("{CONFLICT_OF}: {original}\n"));
	out
}

/// **The copy's id, derived from the losing op.** Deterministic across
/// replicas by construction: the same `(original, author, op)` gives the
/// same `u32` on every box, and nothing about the local box enters.
///
/// The u32 is the id space chunk has always had (`ChunkId` is a
/// `Proquint<u32>`), and the hash is this workspace's own [`fnv1a`] — no
/// new dependency, and a collision only means two copies of one note share
/// a name on every replica alike, never that two replicas disagree.
pub fn conflict_id(original: ChunkId, author: &str, op: &str) -> ChunkId {
	let seed = format!(
		"talebox-chunk-conflict-v1\0{}\0{author}\0{op}",
		original.inner()
	);
	let h = fnv1a(&seed);
	ChunkId::from((h ^ (h >> 32)) as u32)
}

/// The whole copy: the loser's record, its words wrapped by
/// [`conflict_value`], under the id [`conflict_id`] names.
pub fn copy_of(loser: &Chunk, author: &str, op: &str) -> Chunk {
	let mut copy = loser.clone();
	copy.id = conflict_id(loser.id, author, op);
	copy.value = conflict_value(&loser.value, loser.id, op);
	copy
}

#[cfg(test)]
mod tests {
	use super::*;

	fn record(value: &str) -> Chunk {
		Chunk {
			id: "lusab_babad".parse().unwrap(),
			value: value.into(),
			owner: "john".into(),
			created: 7,
			modified: 9,
		}
	}

	/// **The id is a function of the losing op and nothing else.** Same
	/// coordinates, same id — order of derivation, box, and clock do not
	/// exist here.
	#[test]
	fn the_copy_id_is_the_losing_op_and_nothing_local() {
		let id: ChunkId = "lusab_babad".parse().unwrap();
		assert_eq!(
			conflict_id(id, "john", "babab_dabab"),
			conflict_id(id, "john", "babab_dabab")
		);
		assert_ne!(
			conflict_id(id, "john", "babab_dabab"),
			conflict_id(id, "john", "lusab_babad"),
			"another op, another copy"
		);
		assert_ne!(
			conflict_id(id, "john", "babab_dabab"),
			conflict_id(id, "anna", "babab_dabab"),
			"another author, another write"
		);
		assert_ne!(
			conflict_id(id, "john", "babab_dabab"),
			conflict_id("dabab_babab".parse().unwrap(), "john", "babab_dabab"),
			"another note, another copy"
		);
	}

	/// The copy is the record it came from, repositioned: owner and stamps
	/// ride, the words are wrapped, the parent is the original.
	#[test]
	fn a_copy_carries_the_losers_record_under_the_derived_id() {
		let loser = record("# Notes\ntent");
		let copy = copy_of(&loser, "john", "babab_dabab");
		assert_eq!(copy.id, conflict_id(loser.id, "john", "babab_dabab"));
		assert_eq!(copy.owner, "john");
		assert_eq!(copy.created, 7);
		assert_eq!(copy.modified, 9);
		assert_eq!(
			copy.value,
			"# Notes (babab_dabab) -> lusab_babad\ntent\nconflict_of: lusab_babad\n"
		);
	}
}
