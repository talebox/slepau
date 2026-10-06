use serde::{Deserialize, Serialize};

use super::{
	DB, DBMap,
	chunk::ChunkId,
	spine::{Op, Rows},
};

/// One member's whole read row: their per-note seconds, keyed by quint.
pub type ReadRow = DBMap<String, u64>;

/// **One read per (member, note)** — what each member has opened, one row
/// per member, restated whole like `OP_RING`/`HISTORY`. The value is the
/// `modified` second that member saw of *that note*.
///
/// It replaces the old doctrine (a whole-island watermark, [`Marks`]) for
/// one reason: two notes shared in the same second cannot both be named by
/// one `u64` — opening the newer raises the place past the other, and the
/// other is missed for ever (`docs/notes.md`, "What is new for me").
///
/// The value is a second and not the id alone because a chunk note is
/// edited in place: an id-only mark cannot bold a note rewritten after the
/// member read it. Judging each note by its own id dissolves #304's
/// second-granularity fight — a note is read or not by *its* row, not by
/// where a clock happened to land.
///
/// A read only ever moves forward ([`Reads::raise`]), and only per note: a
/// second at or before the one held for that note is a no-op, so a device
/// may re-send what it rendered as often as it likes.
#[derive(Serialize, Deserialize, Default, Debug, Clone)]
#[serde(transparent)]
pub struct Reads(DBMap<String, DBMap<String, u64>>);

impl Reads {
	pub fn is_empty(&self) -> bool { self.0.is_empty() }

	/// `member`'s whole row, when they have read anything. `None` is "no
	/// rows yet", which the view layer reads through the legacy place.
	pub fn of(&self, member: &str) -> Option<&ReadRow> { self.0.get(member) }

	/// The second `member` has read `id` up to, when they have a row for
	/// *that* note — never another note's and never the legacy place.
	pub fn get(&self, member: &str, id: ChunkId) -> Option<u64> {
		self
			.0
			.get(member)
			.and_then(|row| row.get(&id.to_quint()).copied())
	}

	/// **The monotone write, per (member, note)**: a second at or before
	/// the one held for this note moves nothing and answers `false`, so a
	/// re-send costs a lookup and no fact. The rule lives here rather than
	/// in the door so the fold holds the same one
	/// ([`DB::read_note`], [`super::fold`]).
	pub fn raise(&mut self, member: &str, id: ChunkId, modified: u64) -> bool {
		let row = self.0.entry(member.to_owned()).or_default();
		match row.get(&id.to_quint()) {
			Some(&held) if held >= modified => false,
			_ => {
				row.insert(id.to_quint(), modified);
				true
			},
		}
	}

	/// Every member's whole row, for the spine's import/export.
	pub fn rows(&self) -> &DBMap<String, DBMap<String, u64>> { &self.0 }

	/// One member's whole row, back out of the spine's `reads` table.
	pub fn set_row(&mut self, member: String, row: ReadRow) { self.0.insert(member, row); }

	/// **The second `member` has read `id` up to, legacy floor included** —
	/// their own row for the note when they have one, else their old
	/// `marks` place, else 0 ("has read nothing"). A member who never
	/// reads a note again degrades exactly to the old watermark.
	pub fn floor(&self, member: &str, id: ChunkId, place: Option<u64>) -> u64 {
		self.get(member, id).or(place).unwrap_or(0)
	}

	/// A member's read state as the view layer reads it — a cheap clone of
	/// one member's row, taken once per listing and handed to every row.
	pub fn state(&self, member: &str, place: Option<u64>) -> ReadState {
		ReadState {
			reads: self.0.get(member).cloned().unwrap_or_default(),
			place,
		}
	}
}

/// **A member's read state, as the view layer reads it**: their per-note
/// seconds, and their legacy place for the notes they have no row for.
///
/// Taken once per request ([`DB::read_state`]) and passed by reference to
/// every view built from it, so one member's rows are read once and not
/// once per row of a listing.
#[derive(Default, Debug, Clone)]
pub struct ReadState {
	reads: ReadRow,
	place: Option<u64>,
}

impl ReadState {
	/// The second this member has read `id` up to: their own row for the
	/// note, else the legacy place, else 0. The rule is the legacy floor's
	/// ([`Reads::floor`]) with the member folded in.
	pub fn floor(&self, id: ChunkId) -> u64 {
		self
			.reads
			.get(&id.to_quint())
			.copied()
			.or(self.place)
			.unwrap_or(0)
	}
}

/// **Every member's place in chunk** — how far each has read, one row per
/// member: their name, and the `modified` second they have seen up to.
///
/// **This is the legacy watermark now.** The member's reads are per note
/// ([`Reads`]); `since` and `views/mark`'s `place` still read this row, and
/// a note with no `reads` row for it is judged against this place — the
/// floor the owner kept so no member's past read is rewritten
/// (`docs/notes.md`, "What is new for me"). A new read never writes here.
///
/// The mark is the member's own: written by them, for them, and never a
/// read receipt — nobody else's view reads it. It lived beside the notes
/// rather than in a device's cache so a phone and a laptop that share a
/// login share a place, and a device that lost its cache is not told the
/// whole house again; [`Reads`] keeps that promise per note.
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

	/// This member's own read rows — the `reads` half of `views/mark`.
	pub fn reads_of(&self, user: &str) -> Option<&ReadRow> { self.reads.of(user) }

	/// **This member's read state as the view layer reads it** — the rows
	/// and the legacy place, cloned once so a listing's every row shares it.
	pub fn read_state(&self, member: &str) -> ReadState {
		self.reads.state(member, self.marks.get(member))
	}

	/// **Write down that `member` has opened `chunk` at `modified`** — one
	/// read per (member, note), the verb `POST /chunk/read` calls.
	///
	/// Idempotent and monotone per note: a `modified` at or before the one
	/// already held for *this* note is a no-op that answers `false` and
	/// writes no fact ([`Reads::raise`]). It is *not* a whole-island
	/// watermark any more — opening a parent leaves every child it drew
	/// untouched (`docs/notes.md`, "What is new for me").
	///
	/// A read is a fact ([`Op::Read`]), one log entry per move, durable and
	/// carried in a backup like the rest of chunk's log; a no-op writes
	/// none. The row is restated whole, the way the ring and history rows
	/// are — a member's reads are one document, not a row per note.
	pub fn read_note(&mut self, member: &str, chunk: ChunkId, modified: u64) -> bool {
		if !self.reads.raise(member, chunk, modified) {
			return false;
		}
		let op = Op::Read {
			user: member.to_owned(),
			chunk,
			modified,
		};
		let mut rows = Rows::default();
		rows.read_put.push((
			member.to_owned(),
			self.reads.of(member).cloned().unwrap_or_default(),
		));
		self.commit(rows, vec![op], member);
		true
	}

	/// **Write down that `member` has seen chunk up to `place`** — the
	/// **legacy** watermark the next [`DB::since`] reads and the floor a note
	/// with no [`Reads`] row is judged against, and the verb
	/// `POST /chunk/mark` still calls (`docs/notes.md`, "What is new for
	/// me"). A current client writes [`DB::read_note`] instead; this row is
	/// kept, not written, by the new read path.
	///
	/// Idempotent and monotone: a place at or before the one already held
	/// is a no-op that answers `false` and writes no fact. That check reads
	/// the live [`Marks`] — already in memory, so it costs a lookup, not the
	/// whole-log fold `tavla::mark_seen` pays on every call — and the fact
	/// follows only when the mark actually moves.
	///
	/// `place` is a `modified` second on this box's clock: the compromise
	/// the old whole-island watermark made, now only the legacy floor's
	/// (`docs/notes.md`, "What is new for me"). A mark is permanent — one
	/// log entry per move, [`Op::Mark`] — so writing only on a move is the
	/// whole of the saving.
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
	/// stamped at or before P has been shown". This is the **legacy** read:
	/// a current client takes each row's `unread` (`db/view.rs::ChunkView`),
	/// not a watermark, so the box and the gear give the same answer for the
	/// same note without comparing seconds at all. `since` keeps #304's
	/// meaning for callers that still hold a place.
	///
	/// The price, pinned here and not only in prose: a note stamped in the
	/// mark's own second and landing *after* the mark was taken is **not**
	/// named, and a note stamped *before* the mark — a write on a box whose
	/// clock is behind it — will never look new. Both belong to the legacy
	/// floor now: a note judged by its own [`Reads`] row has no such hole.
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

	/// **A read is per (member, note), and one at or before the held second
	/// is a no-op** — the door's idempotence, and the whole of its no-op
	/// cost. Two notes are two rows: the old whole-island watermark could
	/// hold only one second, and the second note in that second fell under
	/// it for ever (`docs/notes.md`, "What is new for me").
	#[test]
	fn a_read_is_per_note_and_a_second_at_or_before_it_is_a_noop() {
		let mut db = DB::default();
		let a = note("A");
		let b = note("B");
		let (id_a, id_b) = (a.id(), b.id());

		assert!(db.read_note("anna", id_a, 100), "the first read lands");
		assert_eq!(
			db.reads_of("anna")
				.and_then(|r| r.get(&id_a.to_quint()).copied()),
			Some(100)
		);
		assert!(
			!db.read_note("anna", id_a, 100),
			"the second already held is a no-op"
		);
		assert!(!db.read_note("anna", id_a, 50), "a rewind is refused");
		// The other note in the same second is its own row, not a shadow.
		assert!(
			db.read_note("anna", id_b, 100),
			"the other note reads on its own row"
		);
		assert!(
			db.reads_of("anna").is_some_and(|r| r.len() == 2),
			"two notes, two rows"
		);
		// Only forward advances, and only for the note named.
		assert!(db.read_note("anna", id_a, 200));
		assert!(!db.read_note("anna", id_b, 100));
	}

	/// **The legacy floor** — a member with no `reads` row for a note keeps
	/// their old `marks` place: `reads[me][id].unwrap_or(marks_place ?? 0)`.
	/// So `milo`'s existing place still means "everything up to that second
	/// is read", and a member who never reads another note degrades exactly
	/// to the old behaviour.
	#[test]
	fn the_legacy_place_is_the_floor_of_a_note_with_no_read_row() {
		let mut reads = Reads::default();
		let id = note("A").id();
		assert_eq!(reads.floor("anna", id, None), 0, "nothing read, no place");
		assert_eq!(
			reads.floor("anna", id, Some(100)),
			100,
			"a place and no row: the old watermark is the floor"
		);
		reads.raise("anna", id, 250);
		assert_eq!(
			reads.floor("anna", id, Some(100)),
			250,
			"the row for that note wins over the place"
		);
		// A place is not another note's row.
		let other = note("B").id();
		assert_eq!(
			reads.floor("anna", other, Some(100)),
			100,
			"a place floors the notes with no row of their own"
		);
	}
}
