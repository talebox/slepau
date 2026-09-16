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
//! surfaces in place. Under v2 (`docs/notes.md`) the copy also **names
//! itself**: the loser's claim is rewritten to the copy's own derived id, so
//! the copy is a note and not an alias of the note it forked from.
//!
//! Everything here is a *function of bytes*: the loser's text, two ids and
//! the op. No map, no map order, no clock — which is what lets the live
//! path, the relay, `DBData::apply` and `fold_chunks` derive one value and
//! not four (`docs/notes.md`, "The primitive").

use common::{
	note::{self, Note},
	utils::fnv1a,
};

use super::{
	chunk::{Chunk, ChunkId},
	view::CONFLICT_OF,
};

/// Builds a conflict copy's value out of the write that lost the race:
/// the writer's text, its title suffixed with the op so a human can tell the
/// two apart, its claim moved to the copy's own id, the original added as a
/// parent (so the copy surfaces in place, under what it forked from), and
/// the marker the inbox keys off in the block.
///
/// Three splices and one line 1 ([`common::note`]): the body is copied byte
/// for byte — a body is somebody's prose — and the block keeps every line the
/// edit didn't come for. Two boxes deriving this from the same fact derive
/// the same bytes.
pub fn conflict_value(value: &str, original: ChunkId, id: ChunkId, op: &str) -> String {
	let original = original.to_quint();
	let Some(note) = note::extract(value) else {
		// No line 1 to hang any of it off: the copy gets a title, and the
		// loser's words are its body. Under enforcement a stored value is a
		// note (a claim needs a block, and a block needs line 1), so this is
		// the shape a fact from somewhere unenforced lands in.
		return note::build(&Note {
			title: format!("Conflict ({op})"),
			body: value.to_string(),
			id: Some(id.to_quint()),
			parents: vec![original.clone()],
			conflict_of: Some(original),
			..Default::default()
		});
	};
	let title = format!("{} ({op})", note.title);
	let mut out = note::set_title(value, &title).expect("a note has a line 1 to rename");
	out = note::add_parent(&out, &original).expect("'original' is a ChunkId, so it parses");
	out = note::set_prop(&out, CONFLICT_OF, &original)
		.expect("'conflict_of' is a writable key");
	note::set_prop(&out, "id", &id.to_quint()).expect("'id' is a writable key")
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
	copy.value = conflict_value(&loser.value, loser.id, copy.id, op);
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
	/// ride, the words are wrapped, the parent is the original, and the
	/// claim is the copy's own.
	#[test]
	fn a_copy_carries_the_losers_record_under_the_derived_id() {
		let loser = record(&crate::test_env::note("Notes").body("tent\n").value());
		let copy = copy_of(&loser, "john", "babab_dabab");
		let id = conflict_id(loser.id, "john", "babab_dabab");
		assert_eq!(copy.id, id);
		assert_eq!(copy.owner, "john");
		assert_eq!(copy.created, 7);
		assert_eq!(copy.modified, 9);
		assert_eq!(
			copy.value,
			crate::test_env::note("Notes (babab_dabab)")
				.body("tent\n")
				.parent(loser.id)
				.conflict_of(loser.id)
				.under(id)
				.value()
		);
	}

	/// **The copy names itself.** A copy carrying the loser's claim would be
	/// an alias of the note it forked from — two notes, one identity, and the
	/// next write lands on whichever the box looked at first.
	#[test]
	fn a_copy_claims_its_own_id_and_not_the_originals() {
		let loser = record(&crate::test_env::note("Notes").value());
		let copy = copy_of(&loser, "john", "babab_dabab");
		assert_eq!(
			crate::db::dbchunk::claim_of(&copy.value).as_deref(),
			Some(copy.id.to_quint().as_str()),
			"the copy's block says the copy's id"
		);
		assert_ne!(copy.id, loser.id);
	}

	/// **The body is never reflowed and no field is lost**: a copy is a
	/// splice of the loser's text, so an unknown prop, a share line and the
	/// body's own bytes come through the fork unchanged.
	#[test]
	fn a_copy_keeps_every_line_it_did_not_come_for() {
		let loser = record(
			&crate::test_env::note("Notes")
				.body("one\n\ntwo\n")
				.share("nina r")
				.prop("album", "v1")
				.value(),
		);
		let copy = copy_of(&loser, "john", "babab_dabab");
		assert!(copy.value.contains("one\n\ntwo\n"), "{}", copy.value);
		assert!(copy.value.contains("share: nina r\n"), "{}", copy.value);
		assert!(copy.value.contains("album: v1\n"), "{}", copy.value);
		assert!(copy.value.contains("parents: "), "{}", copy.value);
	}

	/// **A value that is no note still forks.** The copy gets a title, the
	/// loser's words as its body, and the same block every other copy has.
	#[test]
	fn a_copy_of_a_draft_still_names_itself_and_its_origin() {
		let loser = record("just text");
		let copy = copy_of(&loser, "john", "babab_dabab");
		assert_eq!(
			copy.value,
			format!(
				"# Conflict (babab_dabab)\n\njust text\n\nid: {}\nparents: lusab_babad\n\
			 conflict_of: lusab_babad\n",
				copy.id.to_quint()
			)
		);
	}
}
