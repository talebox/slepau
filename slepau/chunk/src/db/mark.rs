use serde::{Deserialize, Serialize};

use super::{
	DB, DBMap,
	chunk::ChunkId,
	spine::{Op, Rows},
};

/// **Every member's place in chunk** — how far each has read, one row per
/// member: their name, and the `modified` second they have seen up to.
///
/// The mark is the member's own (`docs/notes.md`, "What is new for me"):
/// written by them, for them, and never a read receipt — nobody else's
/// view reads it. It lives beside the notes rather than in a device's
/// cache on purpose, so a phone and a laptop that share a login share a
/// place, and a device that lost its cache is not told the whole house
/// again.
///
/// A mark only ever moves forward ([`Marks::raise`]): a place at or before
/// the held one is a no-op, so a device may send the place it rendered as
/// often as it likes.
#[derive(Serialize, Deserialize, Default, Debug, Clone)]
#[serde(transparent)]
pub struct Marks(DBMap<String, u64>);

impl Marks {
	pub fn is_empty(&self) -> bool { self.0.is_empty() }

	/// `user`'s place, when they have one. `None` is "has read nothing
	/// here", which [`DB::since`] reads as everything new.
	pub fn get(&self, user: &str) -> Option<u64> { self.0.get(user).copied() }

	/// **The monotone write**, and the door's whole no-op check: `place`
	/// at or before the held one moves nothing and answers `false`, so a
	/// re-send costs a lookup and no fact. A rewind is refused here rather
	/// than in the door, because the fold must hold the same rule a replay
	/// walks through ([`DB::mark`]).
	pub fn raise(&mut self, user: &str, place: u64) -> bool {
		match self.0.get(user) {
			Some(&held) if held >= place => false,
			_ => {
				self.0.insert(user.to_owned(), place);
				true
			},
		}
	}

	/// Every row, for the spine's import/export.
	pub fn rows(&self) -> &DBMap<String, u64> { &self.0 }

	/// One row, whole, back out of the spine's `marks` table.
	pub fn set_row(&mut self, user: String, place: u64) { self.0.insert(user, place); }
}

/// **The box's answer to "what is new for me"** — the place it now stands
/// at, and the notes that moved past the member's mark.
///
/// `place` is what the member stores as their next mark; `ids` is what
/// they render. Both come out of one permission-filtered listing
/// ([`DB::since`]), so a note the member may not read is never named here
/// and never moves `place`.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct Since {
	/// The newest `modified` this member can see, never below their held
	/// mark. The whole second the reader has reached.
	pub place: u64,
	/// The ids past the mark, newest first — the listing's own order.
	pub ids: Vec<ChunkId>,
}

impl DB {
	/// The member's mark, when they have one — what the door answers back.
	pub fn marked(&self, user: &str) -> Option<u64> { self.marks.get(user) }

	/// **Write down that `member` has seen chunk up to `place`** — the mark
	/// the next [`DB::since`] reads, and the verb `POST /chunk/mark` calls.
	///
	/// Idempotent and monotone: a place at or before the one already held
	/// is a no-op that answers `false` and writes no fact. That check reads
	/// the live [`Marks`] — already in memory, so it costs a lookup, not the
	/// whole-log fold `tavla::mark_seen` pays on every call — and the fact
	/// follows only when the mark actually moves.
	///
	/// `place` is a `modified` second on this box's clock (`docs/notes.md`,
	/// "What is new for me"): the compromise that comment owns. A mark is
	/// permanent — one log entry per move, [`Op::Mark`] — so writing only on
	/// a move is the whole of the saving.
	pub fn mark(&mut self, member: &str, place: u64) -> bool {
		if !self.marks.raise(member, place) {
			return false;
		}
		let op = Op::Mark {
			user: member.to_owned(),
			place,
		};
		let mut rows = Rows::default();
		rows.mark_put.push((member.to_owned(), place));
		self.commit(rows, vec![op], member);
		true
	}

	/// **What moved past `member`'s mark, inside the read authority** — a
	/// filter over the listing, never a walk of the op-log.
	///
	/// [`Graph::get_chunks`](super::graph::Graph::get_chunks) already
	/// answers the member's readable set; a note it will not hand over is
	/// not named here and does not move `place`. The op-log is deliberately
	/// not consulted: a delete lives there and it is not permission-filtered,
	/// so a `since` built on it would name notes a member may not read — and
	/// it would still not report a deletion, since no listing exposes one
	/// (`docs/notes.md`).
	///
	/// A note counts as past the mark when its `modified` is **strictly
	/// after** it: the place is an exclusive upper bound — "everything
	/// stamped at or before P has been shown" — the meaning the writer keeps
	/// and the meaning the client already reads
	/// (`web/common/utils/news.js::any_unread`). One number, one meaning: the
	/// box and the gear give the same answer for the same note at the same
	/// second, where an at-or-after `since` would bold the newest note's gear
	/// for ever.
	///
	/// The price, pinned here and not only in prose: a note stamped in the
	/// mark's own second and landing *after* the mark was taken is **not**
	/// named. That is the mirror of the inclusive rule's failure, which never
	/// converges — a permanently bold gear is no gear at all. A note stamped
	/// *before* the mark is the other documented hole: a write on a box whose
	/// clock is behind a member's mark will never look new.
	pub fn since(&self, member: &str) -> Since {
		let held = self.marks.get(member);
		let mut place = held.unwrap_or(0);
		let mut seen: Vec<(u64, ChunkId)> = Vec::new();
		for chunk in self.get_chunks(member) {
			let modified = chunk.chunk().modified;
			if held.is_none_or(|held| modified > held) {
				seen.push((modified, chunk.chunk().id));
			}
			place = place.max(modified);
		}
		// Newest first, the listing's own order.
		seen.sort_by(|a, b| b.cmp(a));
		Since {
			place,
			ids: seen.into_iter().map(|(_, id)| id).collect(),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		db::{chunk::Chunk, dbchunk::DBChunk},
		test_env::{Fixture, note},
	};

	/// A note stamped at one `modified` second exactly — the clock a test
	/// drives by hand, since [`Chunk::default`] reads it once at birth.
	fn at(note: &Fixture, owner: &str, modified: u64) -> DBChunk {
		DBChunk::from(Chunk {
			id: note.id(),
			value: note.value(),
			owner: owner.to_owned(),
			created: modified,
			modified,
		})
	}

	fn put(db: &mut DB, note: &Fixture, owner: &str, modified: u64) -> ChunkId {
		let id = note.id();
		db.set_chunk(at(note, owner, modified), owner).unwrap();
		id
	}

	/// **A mark moves forward, and one at or before the held place does
	/// nothing** — the door's idempotence, and the whole of its no-op cost.
	#[test]
	fn a_mark_moves_forward_and_one_at_or_before_it_is_a_noop() {
		let mut db = DB::default();
		assert!(db.mark("anna", 100), "the first mark lands");
		assert_eq!(db.marked("anna"), Some(100));
		assert!(!db.mark("anna", 100), "the place already held is a no-op");
		assert!(!db.mark("anna", 50), "a rewind is refused");
		assert_eq!(db.marked("anna"), Some(100), "and the mark did not move");
		assert!(db.mark("anna", 200), "only forward advances");
		assert_eq!(db.marked("anna"), Some(200));
	}

	/// **The place is an exclusive upper bound** — everything stamped at or
	/// before it has been shown — so a note at the mark's own second is behind
	/// it and only a note strictly past is named. One fixture set
	/// (`before`/`boundary`/`after`/`behind`), one rule; the client's own
	/// reader keeps the same rule (`web/common/utils/news.js::any_unread`, the
	/// JS cell "the boundary is one rule, box and client alike"), so a change
	/// to either cannot pass unnoticed in the other.
	///
	/// The price is pinned here rather than papered over: a note stamped in
	/// the mark's own second and landing *after* the mark was taken does not
	/// look new. The inclusive reading is its mirror and the worse failure —
	/// it never converges, bolding the newest note for ever.
	#[test]
	fn a_note_at_the_mark_is_not_past_it() {
		let mut db = DB::default();
		let before = note("Before");
		let boundary = note("At the mark");
		let after = note("After");
		let behind = note("Behind");
		let before_id = put(&mut db, &before, "anna", 99);
		let boundary_id = put(&mut db, &boundary, "anna", 100);
		let after_id = put(&mut db, &after, "anna", 101);
		let behind_id = put(&mut db, &behind, "anna", 50);

		// The member has read up to second 100.
		assert!(db.mark("anna", 100));
		let seen = db.since("anna");

		assert!(
			!seen.ids.contains(&boundary_id),
			"a note stamped at the mark's second is behind it, not past it"
		);
		assert!(seen.ids.contains(&after_id), "and only a note after it");
		assert_eq!(seen.place, 101, "the box's place is the newest it can see");
		assert!(
			!seen.ids.contains(&before_id),
			"a note stamped before the mark is behind it"
		);
		assert!(
			!seen.ids.contains(&behind_id),
			"a clock behind the mark cannot look new — the pinned hole"
		);
	}

	/// **A note the member may not read is never named** — `since` is a
	/// filter over the existing listing, so it inherits `get_chunks`'s
	/// permission filter, and an unreadable note does not move `place`.
	#[test]
	fn since_never_names_a_note_the_member_cannot_read() {
		let mut db = DB::default();
		let mine = note("Mine");
		let theirs = note("Theirs");
		let mine_id = put(&mut db, &mine, "john", 100);
		// Anna's note, shared with nobody: john may not read it.
		let _theirs_id = put(&mut db, &theirs, "anna", 999);

		let seen = db.since("john");
		assert_eq!(seen.ids, vec![mine_id], "only john's own note is named");
		assert_eq!(
			seen.place, 100,
			"an unreadable note does not move the place john can answer at"
		);
	}

	/// **The place never moves backwards** — a later mark is held against a
	/// lower one, and a note stamped before the mark cannot pull `place`
	/// down.
	#[test]
	fn the_place_never_moves_backwards() {
		let mut db = DB::default();
		assert!(db.mark("anna", 200));
		assert!(!db.mark("anna", 100), "a lower mark is a no-op");
		assert_eq!(db.marked("anna"), Some(200));
		// An old note arrives under the mark.
		let early = note("Early");
		put(&mut db, &early, "anna", 50);
		assert_eq!(
			db.since("anna").place,
			200,
			"neither a rewind nor an old write lowers the place"
		);
	}

	/// **A member's mark is only theirs** — one member's place never moves
	/// another's.
	#[test]
	fn a_members_mark_is_only_theirs() {
		let mut db = DB::default();
		let mine = note("Mine");
		put(&mut db, &mine, "john", 100);
		assert!(db.mark("anna", 500));
		assert_eq!(
			db.marked("john"),
			None,
			"another member's mark is theirs alone"
		);
		assert_eq!(
			db.since("john").ids,
			vec![mine.id()],
			"anna's place does not hide john's own new note"
		);
		assert!(db.since("john").place >= 100);
	}
}
