//! Where chunk's tests send their vreji log records, enrol devices and
//! spool gossip — one home — and how they write a note.

use common::note::{self, Note};

use crate::db::{chunk::ChunkId, dbchunk::DBChunk};

/// Where chunk's tests log, enrol and spool: this process's own home
/// ([`common::test_env::own_home`]) — emptied once per process, `main` in
/// place, writes inline so a test can read back what it just did.
///
/// **One name, one home.** It used to be three: this log, a `DEVICES_PATH`
/// and a `POCKET_DIR` of their own. The device registry is
/// `<home>/devices.json` and the gossip spool `<home>/pocket` now, so a test
/// that calls this has whatever a previous run left nowhere in sight — the
/// promise those two fixtures existed to keep — and a test that enrols a key
/// cannot name one this run never minted. Chunk used to keep its own log
/// folder too, as did four other crates; the copies disagreed about the path
/// and about when they had to run.
pub fn own_home() { common::test_env::own_home(); }

/// **A note in the format of record** (`docs/notes.md`), built by the very
/// function the service reads it with — `common::note::build`: line 1 is the
/// title, the block at the tail names the note's own id, the body sits
/// between them.
///
/// Every fixture in this crate that writes a note's bytes writes them here.
/// The format wants a claim on every stored note (chunk refuses a write
/// without one), and hand-writing `id:` into each literal is how a suite
/// drifts away from the service it pins: the next field the format grows
/// would have to be hand-added in fifty places.
///
/// ```ignore
/// let n = note("Notes").body("tent\n").share("nina r");
/// db.set_chunk(n.chunk("john"), "john").unwrap();
/// assert_eq!(value_of(&db, n.id()), n.value());
/// ```
pub struct Fixture {
	id: ChunkId,
	note: Note,
}

/// A note with this title, under a fresh id — the id is the one the block
/// will claim, so hold the fixture and ask it rather than building two.
pub fn note(title: &str) -> Fixture {
	Fixture {
		id: ChunkId::default(),
		note: Note {
			title: title.into(),
			..Default::default()
		},
	}
}

impl Fixture {
	/// The id this note is born under: what its block claims
	pub fn id(&self) -> ChunkId { self.id }

	/// Born under this id instead of a fresh one
	pub fn under(mut self, id: ChunkId) -> Self {
		self.id = id;
		self
	}

	/// The body, as a field (the trailing newline is the caller's)
	pub fn body(mut self, body: &str) -> Self {
		self.note.body = body.into();
		self
	}

	pub fn parent(mut self, parent: ChunkId) -> Self {
		self.note.parents.push(parent.to_quint());
		self
	}

	pub fn parents(mut self, parents: &[ChunkId]) -> Self {
		self
			.note
			.parents
			.extend(parents.iter().map(|id| id.to_quint()));
		self
	}

	/// One access line's value, as written — `nina r`, `public read`
	pub fn share(mut self, line: &str) -> Self {
		self.note.access.push(line.into());
		self
	}

	pub fn prop(mut self, key: &str, value: &str) -> Self {
		self.note.props.push((key.into(), value.into()));
		self
	}

	pub fn conflict_of(mut self, original: ChunkId) -> Self {
		self.note.conflict_of = Some(original.to_quint());
		self
	}

	/// The note a store would hold, built canonically
	pub fn value(&self) -> String {
		note::build(&Note {
			id: Some(self.id.to_quint()),
			..self.note.clone()
		})
	}

	/// The record, ready for `set_chunk`: this note's bytes under this id
	pub fn chunk(&self, owner: &str) -> DBChunk {
		DBChunk::from((self.id, self.value().as_str(), owner))
	}
}
