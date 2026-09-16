//! Where chunk's tests send their vreji log records, which device registry
//! they enrol into, and how they write a note.

use std::sync::Once;

use common::note::{self, Note};

use crate::db::{chunk::ChunkId, dbchunk::DBChunk};

static DEVICES: Once = Once::new();
static POCKET: Once = Once::new();

/// Where chunk's tests log: the workspace's one test log,
/// [`common::test_env::log_db`] — emptied per run, `main` in place, writes
/// inline so a test can read back what it just did.
///
/// Chunk used to keep its own folder, as did four other crates; the copies
/// disagreed about the path and about when they had to run.
pub fn log_db() { common::test_env::log_db(); }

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

/// Points `DEVICES_PATH` at a throwaway registry, so signing tests enrol
/// devices without naming anybody in the dev box's `keys/`.
///
/// The file is this process's own leaf under the repo's gitignored
/// `.tmp/test_chunk_devices` ([`common::test_env::process_dir`]): fresh at
/// the process's first call, so a table left from a previous run can't name
/// keys this run never minted — and, unlike the fixed file this used to be,
/// another test process can't wipe it mid-enrol. Several tests in one
/// process share it, which is why they enrol (`auth::device::enroll` merges)
/// instead of publishing.
pub fn devices() {
	DEVICES.call_once(|| {
		let dir = common::test_env::process_dir("test_chunk_devices");
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("DEVICES_PATH", dir.join("devices.json")) };
	});
}

/// Points `POCKET_DIR` at a throwaway spool, so gossip tests never write a
/// `pocket/` into the repo. This process's own leaf under the repo's
/// gitignored `.tmp/test_chunk_pocket` ([`common::test_env::process_dir`]),
/// fresh at the first call — `common::gossip::pocket()` opens it once into a
/// `OnceLock`.
pub fn pocket() {
	POCKET.call_once(|| {
		let dir = common::test_env::process_dir("test_chunk_pocket");
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("POCKET_DIR", dir) };
	});
}
