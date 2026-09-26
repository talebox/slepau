//! The mount's whole state, FUSE-agnostic: the [`Tree`], the naming
//! table, and the projection the syscalls read — directory listings,
//! inode ↔ note maps, hard-link counts — plus, since M2, the write side:
//! dirty buffers, local scratch, grace names and the action queue.
//!
//! Layout is `docs/dacru.md`'s option (b): a note is **always** a file
//! (`groceries.md`); a note with children additionally projects a sibling
//! derived dir (`groceries/`) that appears and vanishes with them.
//! Multi-parent notes appear under each parent as hard links — same
//! inode, `st_nlink` counts the edges. `.by-id/` at the mount root
//! hardlinks every note as `<id>.md` — the path that never moves.
//!
//! Writes never leave here as bytes: every mutation becomes an
//! [`Action`] — a journal-bound value edit or the one HTTP delete — and
//! the sync side is the only thing that touches the wire.
//! raw guards: the takes below `#[cfg(test)]` are deliberate. Every
//! production lock in this crate goes through `lock_ok` (`src/lock.rs`),
//! which also clears the poison and names the caller once; in a test a
//! poisoned lock is a finding and it should be loud.

use std::{
	collections::{HashMap, HashSet},
	path::PathBuf,
};

// The note's text: the one implementation, shared with the services and the
// client core (docs/notes.md) — the twins are gone.
use notci::note;
use serde::{Deserialize, Serialize};

use crate::{
	atomic, clock,
	names::{Dir, Names},
	tree::{Id, Note, Tree},
};

pub const ROOT_INO: u64 = 1;
pub const BY_ID_INO: u64 = 2;
pub const BY_ID_NAME: &str = ".by-id";

/// How long a grace name outlives its canonical entry: editor sessions,
/// not posterity — that's `.by-id/`'s job.
const GRACE_TTL: u64 = 24 * 60 * 60;

/// How many queued-but-unacked bytes the mount will hold before `write`
/// starts answering `ENOSPC`. Never evict unacked writes; refuse new
/// ones visibly, with the error every program already handles.
pub const DEFAULT_QUOTA: usize = 64 * 1024 * 1024;

/// The most one note's buffer may grow to. A note is text; nothing this
/// size is one, and past it `truncate`/`write` answer `EFBIG` instead of
/// attempting an allocation that would take the process — and every
/// memory-only draft — down (DACRU-4).
pub const MAX_NOTE: usize = 16 * 1024 * 1024;

/// What a syscall did, for the sync side to carry out. The World applies
/// every effect locally (optimistically) before handing these out — and
/// they cross the `crate::outbox` journal on the way, so they serialize.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "verb", rename_all = "lowercase")]
pub enum Action {
	/// A journal-bound write: `chunks/<id>/value`, the raw markdown, and
	/// the `value_hash` it was made against (`None` = a create)
	Write {
		resource: String,
		value: String,
		base: Option<String>,
	},
	/// The true delete — root is where it's visibly the last name
	Delete { id: Id },
}

impl Action {
	/// Which note this is about. The one thing every reader of a queued
	/// action wants, and it was being spelled out of `resource` by hand
	/// wherever it was wanted.
	pub fn about(&self) -> Option<&str> {
		match self {
			Self::Write { resource, .. } => resource.split('/').nth(1),
			Self::Delete { id } => Some(id),
		}
	}
}

/// One row of a directory listing
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
	pub name: String,
	pub ino: u64,
	pub is_dir: bool,
}

/// One directory, as both syscalls that ask about it want it: the rows
/// `readdir` serves in name order, and the name → row map `lookup` needs.
///
/// `lookup` used to scan the rows (P4), which is O(dir) per path component
/// — and `.by-id/` is one row per note, so every open by id walked the whole
/// tree. The map costs a second copy of each name; a path walk stops
/// costing the directory's length.
#[derive(Debug, Default, Clone)]
struct Listing {
	rows: Vec<Entry>,
	by_name: HashMap<String, Entry>,
}

impl Listing {
	/// `rows` in the order `readdir` will serve them — already sorted by
	/// whoever built them, since that order is the projection's business.
	fn new(rows: Vec<Entry>) -> Self {
		let by_name = rows.iter().map(|e| (e.name.clone(), e.clone())).collect();
		Self { rows, by_name }
	}

	fn get(&self, name: &str) -> Option<&Entry> { self.by_name.get(name) }

	fn is_empty(&self) -> bool { self.rows.is_empty() }

	/// One row in or out, keeping name order — `.by-id/`'s way of growing by
	/// a note instead of being rebuilt and re-sorted per event.
	fn put(&mut self, entry: Entry) {
		match self.rows.binary_search_by(|e| e.name.cmp(&entry.name)) {
			Ok(at) => self.rows[at] = entry.clone(),
			Err(at) => self.rows.insert(at, entry.clone()),
		}
		self.by_name.insert(entry.name.clone(), entry);
	}

	fn pull(&mut self, name: &str) -> Option<Entry> {
		let gone = self.by_name.remove(name)?;
		if let Ok(at) = self.rows.binary_search_by(|e| e.name.as_str().cmp(name)) {
			self.rows.remove(at);
		}
		Some(gone)
	}
}

/// A dirty write buffer over a note (or a zombie). Its bytes are text —
/// valid UTF-8 up to, at most, a char half-written at the very end — and
/// every splice keeps them so ([`stays_text`], D7).
#[derive(Debug, Default)]
struct Buffer {
	data: Vec<u8>,
	dirty: bool,
}

/// A local-only file: scratch (`.swp`, `foo.md.tmp`) or an unborn draft
/// (`.md` whose line 1 doesn't parse yet). Per-device, never journaled,
/// invisible to other devices.
#[derive(Debug)]
struct Local {
	ino: u64,
	dir: Dir,
	name: String,
	data: Vec<u8>,
	mtime: u64,
}

/// A name that used to be canonical: resolvable, not listed
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Grace {
	id: Id,
	#[serde(skip)]
	ino: u64,
	is_dir: bool,
	expires: u64,
}

/// The grace file's shape: `(dir-id-or-empty, name, grace)` rows
#[derive(Serialize, Deserialize)]
struct GraceRow(String, String, Grace);

#[derive(Default)]
pub struct World {
	pub tree: Tree,
	names: Names,
	/// `(file ino, derived-dir ino)` per note — stable for the session,
	/// never reused, so an open fd survives any rebuild
	inos: HashMap<Id, (u64, u64)>,
	/// The reverse: any note ino (file or dir) → its note
	ino_id: HashMap<u64, Id>,
	next_ino: u64,
	/// ino → listing, for the root, `.by-id`, and every derived dir
	dirs: HashMap<u64, Listing>,
	/// derived-dir ino → note
	dir_note: HashMap<u64, Id>,
	/// file ino → how many directory entries reference it
	nlink: HashMap<u64, u32>,
	/// Notes a journal entry still covers (`user.talebox.pending`)
	pub pending: HashSet<Id>,
	/// Since when the node has stopped knowing us (`user.talebox.signed_out`
	/// on the root), if it has. The mount serves on; this is the badge.
	pub signed_out: Option<u64>,

	// ── the write side ────────────────────────────────────────────────
	locals: HashMap<u64, Local>,
	local_index: HashMap<(Dir, String), u64>,
	buffers: HashMap<u64, Buffer>,
	/// file ino → open handle count; a nonzero count freezes the name
	/// (rename-on-quiescence: the canonical rename applies on last close)
	handles: HashMap<u64, u32>,
	/// Unlinked-but-open notes: the fd keeps reading, a save resurrects
	zombies: HashMap<u64, Note>,
	/// Former file inos of a note (each atomic save retires one — the
	/// target adopts the scratch inode, as a real rename would). Open fds
	/// and cached kernel dentries keep resolving through here.
	file_aliases: HashMap<u64, Id>,
	grace: HashMap<(Dir, String), Grace>,
	grace_dirs: HashSet<u64>,
	/// The previous rebuild's stem per member, for the freeze
	last_stems: HashMap<(Dir, Id), String>,
	/// Names explicitly unlinked since the last rebuild: no grace for them
	suppress_grace: HashSet<(Dir, String)>,
	/// Locally written, not yet acked — wire refreshes must wait
	dirty: HashSet<Id>,
	/// Bytes queued per note, for the quota
	queued: HashMap<Id, usize>,
	pub quota: usize,
	/// Where grace persists between sessions; `None` in tests
	pub grace_path: Option<PathBuf>,

	// ── what the next rebuild has to look at ──────────────────────────
	/// Listings a change since the last rebuild can have moved. Everything
	/// else keeps the rows it already has: the projection is the same
	/// function of the same inputs, so recomputing an untouched directory
	/// can only produce what is already there (P1).
	stale: HashSet<Dir>,
	/// Notes whose `.by-id/` row has to be looked at again
	stale_rows: HashSet<Id>,
	/// Whether [`Self::rebuild`] recomputes every listing instead of the
	/// stale ones — the shape it had before P1, kept as the oracle the
	/// incremental one is judged against.
	#[cfg(test)]
	oracle: bool,
}

/// `trip.md` and `trip/` claim the same stem
fn stem_of(name: &str) -> &str { name.strip_suffix(".md").unwrap_or(name) }

/// The claim, as it will leave: the note's own id written in — over a missing
/// line, and over a line that is no id at all (`id: hello`), which no reader
/// would take for a claim. The door owns that line the way it owns the name,
/// and the invariant is that every stored note's text names itself
/// (`docs/notes.md` §Identity). A value naming a *different* **proquint** is
/// not this function's business: the save door refuses those
/// ([`World::commit`]), and a birth believes or declines them
/// ([`World::try_birth`]).
fn stamp(id: &str, value: String) -> String {
	let Some(text) = note::extract(&value) else {
		return value; // no line 1: no line here for the door to own
	};
	let unclaimed = match text.id.as_deref() {
		Some(claim) => !note::is_proquint(claim),
		None => true,
	};
	if !unclaimed {
		return value;
	}
	note::set_prop(&value, "id", id).unwrap_or(value)
}

/// `common::utils::fnv1a`'s twin (pinned by a test): chunk's
/// `value_hash` is fnv1a of the raw value, so a second save can chain
/// its base off the first without waiting for the ack — the journal
/// drains in order, and a coalesced entry keeps its oldest base.
fn fnv1a(v: &str) -> u64 {
	let mut h: u64 = 0xcbf29ce484222325;
	for b in v.as_bytes() {
		h ^= *b as u64;
		h = h.wrapping_mul(0x100000001b3);
	}
	h
}

/// D7 — the chunks room speaks UTF-8. Whether `buf` with `data` written
/// at `offset` (NUL-padded up to it, past the end) is still text: valid
/// UTF-8 up to, at most, a char left half-written at the very end, which
/// the next `write()` may finish. Only the bytes the splice can change are
/// walked — from the char before it (the one a previous write may have
/// left half-written) to the continuation bytes after it — so `cp` of a
/// big note stays linear.
fn stays_text(buf: &[u8], offset: usize, data: &[u8]) -> bool {
	let len = buf.len();
	let start = offset.min(len);
	let end = offset + data.len();
	let padded = offset > len;
	let merged_len = len.max(end);
	// A byte of the merged buffer: the note's, the padding's, or the write's
	let at = |i: usize| {
		if i < start {
			buf[i]
		} else if i < offset {
			0
		} else if i < end {
			data[i - offset]
		} else {
			buf[i]
		}
	};
	let is_cont = |b: u8| b & 0xC0 == 0x80;
	let mut lo = start;
	while lo > 0 && start - lo < 3 && is_cont(at(lo - 1)) {
		lo -= 1;
	}
	lo = lo.saturating_sub(1);
	let mut hi = end;
	while hi < merged_len && hi - end < 3 && is_cont(at(hi)) {
		hi += 1;
	}
	let mut window = Vec::with_capacity(data.len() + 8);
	window.extend_from_slice(&buf[lo..start]);
	if padded {
		// A run of NULs is text; one stands for all of them
		window.push(0);
	}
	window.extend_from_slice(data);
	if end < len {
		window.extend_from_slice(&buf[end..hi]);
	}
	match std::str::from_utf8(&window) {
		Ok(_) => true,
		// A char half-written is fine at the very end and nowhere else
		Err(e) => e.error_len().is_none() && hi == merged_len,
	}
}

/// The text a buffer holds. Every splice kept it valid UTF-8 up to, at
/// most, a char half-written at the very end (D7): that one isn't text
/// yet, so it doesn't ride — it waits in the buffer for the write that
/// finishes it. An error anywhere else is the path no write lets through.
fn text_of(data: &[u8]) -> &str {
	match std::str::from_utf8(data) {
		Ok(s) => s,
		Err(e) => {
			debug_assert!(e.error_len().is_none(), "bytes no write() lets in: {e}");
			if e.error_len().is_some() {
				log::error!(
					"a note's buffer holds bytes no write() lets in ({e}); saving the text before them"
				);
			}
			std::str::from_utf8(&data[..e.valid_up_to()]).unwrap_or_default()
		},
	}
}

impl World {
	pub fn new() -> Self {
		Self {
			quota: DEFAULT_QUOTA,
			..Default::default()
		}
	}

	/// Recomputes the projection from the tree. Called after every tree
	/// change and after every wire event; inode numbers and incumbency
	/// survive it.
	///
	/// Only the listings a change can have moved are recomputed (P1). What
	/// stirred them is either the tree's own bookkeeping ([`Tree::take_stirred`]
	/// — the notes whose row or whose child set moved) or one of this side's
	/// own mutations, each of which says so through [`Self::stir`] /
	/// [`Self::stale_dir`]. A ping that changes nothing therefore costs the
	/// grace sweep and nothing else, where it used to walk every note twice
	/// and re-scan the whole map once per parent.
	pub fn rebuild(&mut self) {
		#[cfg(test)]
		if self.oracle {
			return self.rebuild_all();
		}
		let t = clock::now_secs();
		self.expire_grace(t);

		let stirred = self.tree.take_stirred();
		for id in &stirred.ids {
			self.stir(id);
		}
		if stirred.roots {
			self.stale.insert(Dir::Root);
		}
		self.mint_inos(&stirred.ids);
		self.refresh_rows();
		// The mount root always has a listing, even an empty one: it is the
		// one directory that exists before any note does
		if !self.dirs.contains_key(&ROOT_INO) {
			self.stale.insert(Dir::Root);
		}

		let stale = self.take_stale();
		let mut graced = false;
		for dir in stale {
			graced |= self.reproject(&dir, t);
		}
		self.settle_grace(graced);
	}

	/// Every listing, from scratch — the shape [`Self::rebuild`] had before
	/// P1. Kept as the oracle the incremental one is judged against: the two
	/// must leave the world in the same state after any sequence of ops.
	///
	/// Every dir goes through [`Self::settle_dir`], the same one the
	/// incremental rebuild calls only for the dirs it was told moved, so the
	/// oracle differs from it in *which* dirs it visits, never in what one
	/// visit does.
	#[cfg(test)]
	fn rebuild_all(&mut self) {
		let t = clock::now_secs();
		self.grace.retain(|_, g| g.expires > t);
		for id in self.tree.ids().cloned().collect::<Vec<_>>() {
			self.inos_of(&id);
		}
		self.tree.take_stirred();
		self.stale.clear();
		self.stale_rows.clear();

		// Yesterday, for every dir — the one base each settle below diffs
		// against. Taken here and never overwritten: a settle that projects
		// again must still be diffing against the listing the person saw.
		let was = std::mem::take(&mut self.dirs);
		self.dir_note.clear();
		self.nlink.clear();
		let scratched = self.scratched_dirs();
		let mut graced = false;
		let mut settled: HashSet<u64> = HashSet::from([ROOT_INO, BY_ID_INO]);

		// The mount root: `.by-id` + parentless notes
		let roots = self.tree.root_ids();
		graced |= self.settle_dir(
			&Dir::Root,
			ROOT_INO,
			&roots,
			&scratched,
			true,
			was.get(&ROOT_INO),
			t,
		);

		// Every derived dir: children (or a local inside) made it exist
		let mut parents: HashSet<Id> = self
			.tree
			.ids()
			.filter(|id| self.tree.has_children(id))
			.cloned()
			.collect();
		parents.extend(
			scratched
				.iter()
				.filter(|id| self.tree.get(id).is_some())
				.cloned(),
		);
		for id in parents {
			let children = self.tree.child_ids(&id);
			let (_, dir_ino) = self.inos_of(&id);
			settled.insert(dir_ino);
			graced |= self.settle_dir(
				&Dir::Note(id.clone()),
				dir_ino,
				&children,
				&scratched,
				true,
				was.get(&dir_ino),
				t,
			);
		}

		// `.by-id/`: the only place a filename is an id, and there it is
		// the whole name
		let mut rows = Vec::with_capacity(self.tree.len());
		for id in self.tree.ids().cloned().collect::<Vec<_>>() {
			let (file_ino, _) = self.inos_of(&id);
			rows.push(Entry {
				name: format!("{id}.md"),
				ino: file_ino,
				is_dir: false,
			});
			*self.nlink.entry(file_ino).or_default() += 1;
		}
		rows.sort_by(|a, b| a.name.cmp(&b.name));
		self.dirs.insert(BY_ID_INO, Listing::new(rows));

		// Dirs yesterday had and today doesn't: every name in them is a
		// leftover, exactly as if the last member had left one listing
		for (ino, listing) in &was {
			if settled.contains(ino) {
				continue;
			}
			let Some(dir) = self.dir_of_ino(*ino) else {
				continue; // `.by-id` names are ids; they never move
			};
			graced |= self.settle_dir(&dir, *ino, &[], &scratched, false, Some(listing), t);
		}
		self.settle_grace(graced);
	}

	/// A grace name outlives its entry by a day, not by posterity. An expiry
	/// frees a stem, so the listing that was reserving it is projected again.
	fn expire_grace(&mut self, t: u64) {
		let spent: Vec<(Dir, String)> = self
			.grace
			.iter()
			.filter(|(_, g)| g.expires <= t)
			.map(|(key, _)| key.clone())
			.collect();
		for key in spent {
			self.grace.remove(&key);
			self.stale.insert(key.0);
		}
	}

	/// Everything a change to `id` can move: the listing it heads, the
	/// listings its own row appears in, and its `.by-id/` row.
	fn stir(&mut self, id: &Id) {
		self.stale.insert(Dir::Note(id.clone()));
		self.stale_rows.insert(id.clone());
		if self.tree.get(id).is_none() {
			// It left; the parents it left behind were stirred with it
			return;
		}
		let parents: Vec<Id> = self.tree.parents_of(id).into_iter().cloned().collect();
		if parents.is_empty() {
			self.stale.insert(Dir::Root);
		}
		for p in parents {
			self.stale.insert(Dir::Note(p));
		}
	}

	/// One listing moved — and, when it is a note's derived dir, so did the
	/// note's own row, which wears a `<stem>/` only while the dir exists.
	fn stale_dir(&mut self, dir: &Dir) {
		match dir {
			Dir::Root => {
				self.stale.insert(Dir::Root);
			},
			Dir::Note(id) => self.stir(&id.clone()),
		}
	}

	/// The stale set, in a deterministic order — the projection doesn't care,
	/// but a reproducible failure does.
	fn take_stale(&mut self) -> Vec<Dir> {
		let mut stale: Vec<Dir> = self.stale.drain().collect();
		stale.sort_by(|a, b| match (a, b) {
			(Dir::Root, Dir::Root) => std::cmp::Ordering::Equal,
			(Dir::Root, _) => std::cmp::Ordering::Less,
			(_, Dir::Root) => std::cmp::Ordering::Greater,
			(Dir::Note(a), Dir::Note(b)) => a.cmp(b),
		});
		stale
	}

	/// Inodes for the notes that just arrived, in id order — the order the
	/// full walk minted them in, so a note's numbers don't depend on which
	/// event first mentioned it.
	fn mint_inos(&mut self, stirred: &HashSet<Id>) {
		let mut arriving: Vec<Id> = stirred
			.iter()
			.filter(|id| !self.inos.contains_key(*id) && self.tree.get(id).is_some())
			.cloned()
			.collect();
		arriving.sort();
		for id in arriving {
			self.inos_of(&id);
		}
	}

	/// Dirs this device has scratch or a draft inside — enough to make a
	/// derived dir exist, and to reserve a stem in it.
	fn scratched_dirs(&self) -> HashSet<Id> {
		self
			.locals
			.values()
			.filter_map(|l| match &l.dir {
				Dir::Note(id) => Some(id.clone()),
				Dir::Root => None,
			})
			.collect()
	}

	fn by_id_row() -> Entry {
		Entry {
			name: BY_ID_NAME.into(),
			ino: BY_ID_INO,
			is_dir: true,
		}
	}

	/// `.by-id/`'s rows for the notes that moved: one row per note, named by
	/// its id, so the row only ever appears, disappear or re-point at a new
	/// file inode. The listing is never rebuilt and re-sorted per event.
	fn refresh_rows(&mut self) {
		let mut rows: Vec<Id> = self.stale_rows.drain().collect();
		// In name order, so a first mount's thousands of rows land at the end
		// of the vector instead of being shifted into the middle of it
		rows.sort();
		for id in rows {
			let name = format!("{id}.md");
			let want = self
				.tree
				.get(&id)
				.and(self.inos.get(&id))
				.map(|(file_ino, _)| *file_ino);
			let held = self
				.dirs
				.get(&BY_ID_INO)
				.and_then(|l| l.get(&name))
				.map(|e| e.ino);
			if want == held {
				continue;
			}
			if held.is_some()
				&& let Some(gone) = self.dirs.get_mut(&BY_ID_INO).and_then(|l| l.pull(&name))
			{
				self.uncount(gone.ino);
			}
			if let Some(file_ino) = want {
				self.dirs.entry(BY_ID_INO).or_default().put(Entry {
					name,
					ino: file_ino,
					is_dir: false,
				});
				*self.nlink.entry(file_ino).or_default() += 1;
			}
		}
		// The root's own `.by-id` row exists from the first rebuild on
		self.dirs.entry(BY_ID_INO).or_default();
	}

	/// One directory a change can have moved: out with the rows it had, in
	/// with the rows it has, and yesterday's names settled into grace
	/// ([`Self::settle_dir`]). Whether any grace name moved.
	fn reproject(&mut self, dir: &Dir, t: u64) -> bool {
		let scratched = self.scratched_dirs();
		let (dir_ino, members, lives) = match dir {
			Dir::Root => (ROOT_INO, self.tree.root_ids(), true),
			Dir::Note(id) => {
				let Some((_, dir_ino)) = self.inos.get(id).copied() else {
					return false; // a note this mount never projected
				};
				let children = self.tree.child_ids(id);
				// A derived dir appears with its first child (or this
				// device's first local inside) and vanishes with the last
				let lives =
					self.tree.get(id).is_some() && (!children.is_empty() || scratched.contains(id));
				(dir_ino, children, lives)
			},
		};

		let was = self.dirs.remove(&dir_ino);
		for e in was.iter().flat_map(|l| &l.rows) {
			if !e.is_dir {
				self.uncount(e.ino);
			}
		}
		if !lives {
			self.dir_note.remove(&dir_ino);
		}
		self.settle_dir(dir, dir_ino, &members, &scratched, lives, was.as_ref(), t)
	}

	/// One dir's grace rows, canonically — what [`Self::settle_dir`] compares
	/// between passes to tell whether a diff really moved the table. Keyed by
	/// name and holder; `expires` is left out, since a refresh is not a move.
	fn grace_snapshot(&self, dir: &Dir) -> Vec<(String, Id, u64, bool)> {
		let mut out: Vec<(String, Id, u64, bool)> = self
			.grace
			.iter()
			.filter(|((d, _), _)| d == dir)
			.map(|((_, name), g)| (name.clone(), g.id.clone(), g.ino, g.is_dir))
			.collect();
		out.sort();
		out
	}

	/// One directory settled: projected, yesterday's names diffed into grace,
	/// and projected again while that diff moves a reservation the listing
	/// reads. Whether any grace name really moved.
	///
	/// A grace entry is input to [`Self::project`], and
	/// [`Self::diff_into_grace`] derives entries from the rows a rebuild just
	/// published, so one pass can hand out a stem the table it is writing has
	/// already reserved — and the *next* rebuild, diffing against that
	/// half-settled listing, hands it back: one name flipping on every quiet
	/// rebuild (P1's residual, 2026-09-23). The loop is that correction taken
	/// now, in the rebuild that caused it: every pass diffs against the
	/// listing the person last saw (`was`), never against the transient rows
	/// of the pass before, so a name only enters grace for the note that
	/// really held it.
	// One argument per fact the settle pass walks with; the rebuild is its
	// one caller.
	#[allow(
		clippy::too_many_arguments,
		reason = "one argument per fact the settle pass walks with — the rebuild is its one caller"
	)]
	fn settle_dir(
		&mut self,
		dir: &Dir,
		dir_ino: u64,
		members: &[Id],
		scratched: &HashSet<Id>,
		lives: bool,
		was: Option<&Listing>,
		t: u64,
	) -> bool {
		let before = self.grace_snapshot(dir);
		// A pass repeats only because a reservation moved, and the moves are
		// keyed by names — the ones `was` published plus the leftovers the
		// table already holds. More passes than that is the wheel turning
		// twice on one name: a regression should stop and say so, not hang
		// the mount.
		let mut budget = was.map(|l| l.rows.len()).unwrap_or(0) + before.len() + 2;
		let mut settled = true;
		loop {
			if lives {
				let mut rows = match dir {
					Dir::Root => vec![Self::by_id_row()],
					Dir::Note(_) => vec![],
				};
				rows.extend(self.project(dir, members, scratched));
				self.dirs.insert(dir_ino, Listing::new(rows));
				if let Dir::Note(id) = dir {
					self.dir_note.insert(dir_ino, id.clone());
				}
			}
			let pass = self.grace_snapshot(dir);
			self.diff_into_grace(dir, dir_ino, was, t);
			if pass == self.grace_snapshot(dir) {
				break;
			}
			// The table moved, so the rows just published were built off the
			// one before it: take them down and project again
			if let Some(old) = self.dirs.remove(&dir_ino) {
				for e in old.rows.iter().filter(|e| !e.is_dir) {
					self.uncount(e.ino);
				}
			}
			budget -= 1;
			if budget == 0 {
				log::error!(
					"the grace table under {dir:?} never settles; a name may flip until the next event"
				);
				settled = false;
				break;
			}
		}
		if settled {
			// The loop just did what the diff's stale marks asked for
			self.stale.remove(dir);
		}
		self.grace_snapshot(dir) != before
	}

	/// One fewer directory entry pointing at a file inode. The count is the
	/// `st_nlink` a `stat` answers, so it has to be gone, not zero, when the
	/// last name is.
	fn uncount(&mut self, ino: u64) {
		if let Some(links) = self.nlink.get_mut(&ino) {
			*links = links.saturating_sub(1);
			if *links == 0 {
				self.nlink.remove(&ino);
			}
		}
	}

	/// One directory's entries: `<stem>.md` always, `<stem>/` when the
	/// note has children, plus this device's locals. Counts the file
	/// links it adds.
	fn project(
		&mut self,
		dir: &Dir,
		members: &[Id],
		scratched: &HashSet<Id>,
	) -> Vec<Entry> {
		let named: Vec<(Id, String)> = members
			.iter()
			.filter_map(|id| self.tree.get(id).map(|n| (id.clone(), n.r#ref.clone())))
			.collect();

		// Names spoken for outside the listing: grace names, locals, and
		// the frozen stems of open files.
		//
		// `trip` and `trip.md` are one stem claim, so two reserved names can
		// land on the same key — and these come out of hash maps, whose walk
		// order is seeded per map. Taken in name order instead: a note always
		// has its `<stem>.md`, and only sometimes the derived dir beside it,
		// so the file name is the honest holder — and a mount doesn't resolve
		// a clash differently because a map rehashed.
		let mut reserved: HashMap<String, Id> = HashMap::new();
		let mut spoken: Vec<(&String, &Id)> = self
			.grace
			.iter()
			.filter(|((d, _), _)| d == dir)
			.map(|((_, name), g)| (name, &g.id))
			.collect();
		spoken.sort();
		for (name, id) in spoken {
			reserved.insert(stem_of(name).to_string(), id.clone());
		}
		// A sentinel no note id can equal: locals reserve, never claim
		let mut scratch: Vec<&String> = self
			.local_index
			.keys()
			.filter(|(d, _)| d == dir)
			.map(|(_, name)| name)
			.collect();
		scratch.sort();
		for name in scratch {
			reserved.insert(stem_of(name).to_string(), "\0local".into());
		}
		let mut frozen: Vec<(Id, String)> = Vec::new();
		let mut free: Vec<(Id, String)> = Vec::new();
		for (id, r#ref) in named {
			let (file_ino, _) = self.inos_of(&id);
			let held = self.handles.get(&file_ino).copied().unwrap_or(0) > 0;
			match (held, self.last_stems.get(&(dir.clone(), id.clone()))) {
				// A save session never races its own rename
				(true, Some(stem)) => {
					reserved.insert(stem.clone(), id.clone());
					frozen.push((id, stem.clone()));
				},
				_ => free.push((id, r#ref)),
			}
		}

		let mut assigned = self.names.assign(dir, &free, &reserved);
		assigned.extend(frozen);

		let mut entries = Vec::with_capacity(assigned.len() * 2);
		for (id, stem) in assigned {
			let (file_ino, dir_ino) = self.inos_of(&id);
			*self.nlink.entry(file_ino).or_default() += 1;
			self
				.last_stems
				.insert((dir.clone(), id.clone()), stem.clone());
			entries.push(Entry {
				name: format!("{stem}.md"),
				ino: file_ino,
				is_dir: false,
			});
			if self.tree.has_children(&id) || scratched.contains(&id) {
				entries.push(Entry {
					name: stem,
					ino: dir_ino,
					is_dir: true,
				});
			}
		}
		for l in self.locals.values() {
			if &l.dir == dir {
				entries.push(Entry {
					name: l.name.clone(),
					ino: l.ino,
					is_dir: false,
				});
				self.nlink.insert(l.ino, 1);
			}
		}
		entries.sort_by(|a, b| a.name.cmp(&b.name));
		entries
	}

	/// Yesterday's names that today's listing dropped become grace names —
	/// resolvable, not listed — unless an unlink said otherwise. Whether any
	/// of them moved.
	///
	/// The table this writes is input to the listing [`Self::project`] built
	/// a moment ago, so a reservation that really moves marks the dir stale:
	/// [`Self::settle_dir`] projects the dir again right there, and only a dir
	/// that never settles leaves the mark for a rebuild to retry. Without
	/// that, a listing computed off the old table would stay — and a stale
	/// reservation is a name handed out twice, or a suffix that never lifts.
	fn diff_into_grace(
		&mut self,
		dir: &Dir,
		dir_ino: u64,
		was: Option<&Listing>,
		t: u64,
	) -> bool {
		let mut changed = false;
		let yesterday: Vec<Entry> = was.map(|l| l.rows.clone()).unwrap_or_default();
		for e in &yesterday {
			let key = (dir.clone(), e.name.clone());
			if self.suppress_grace.contains(&key) {
				continue;
			}
			match self.dirs.get(&dir_ino).and_then(|l| l.get(&e.name)) {
				// A name today's listing still has is not a leftover — not even
				// when it means somebody else now. `lookup` reads the listing
				// first, so a grace name under a listed one could never resolve;
				// all it did was reserve the stem, which suffixed the note
				// holding it on the *next* rebuild, which graced the name back
				// to the first note, which un-suffixed it… a full rebuild that
				// never reached a fixed point, and a stem that flipped on every
				// wire event. Found by P1's equivalence test.
				Some(_) => {},
				// The name moved out from under an open editor's feet;
				// locals never grace — scratch is this device's business
				None if self.locals.contains_key(&e.ino) => {},
				None => {
					if let Some(id) = self.ino_id.get(&e.ino) {
						let fresh = Grace {
							id: id.clone(),
							ino: e.ino,
							is_dir: e.is_dir,
							expires: t + GRACE_TTL,
						};
						// A reservation that appears, re-points at another note or
						// (below) goes away is input to the listing `project` built a
						// moment ago, against the table as it stood then: the settle
						// loop has to hear about it, or a listing would go out
						// handing out a stem the table now reserves.
						if self.grace.get(&key).is_none_or(|old| {
							old.id != fresh.id || old.ino != fresh.ino || old.is_dir != fresh.is_dir
						}) {
							self.stale.insert(dir.clone());
						}
						self.grace.insert(key, fresh);
						changed = true;
					}
				},
			}
		}
		// A name reclaimed by its own note is simply canonical again. Asked of
		// today's rows rather than of every grace name there is: a resync
		// makes many listings stale at once, and grace outlives a day of them.
		let reclaimed: Vec<(Dir, String)> = self
			.dirs
			.get(&dir_ino)
			.map(|l| l.rows.as_slice())
			.unwrap_or_default()
			.iter()
			.filter(|e| {
				self
					.grace
					.get(&(dir.clone(), e.name.clone()))
					.is_some_and(|g| g.ino == e.ino)
			})
			.map(|e| (dir.clone(), e.name.clone()))
			.collect();
		for key in reclaimed {
			self.grace.remove(&key);
			// A freed stem is listing input too: the member that wore the
			// suffix may take the clean name back — the settle loop projects
			// the dir again with it gone
			self.stale.insert(dir.clone());
			changed = true;
		}
		changed
	}

	/// What every rebuild ends with: the unlinks it consumed are spent, the
	/// grace dirs are whatever grace holds, and a grace name that moved is
	/// written down.
	fn settle_grace(&mut self, changed: bool) {
		self.suppress_grace.clear();
		self.grace_dirs = self
			.grace
			.values()
			.filter(|g| g.is_dir)
			.map(|g| g.ino)
			.collect();
		if changed {
			self.save_grace();
		}
	}

	fn inos_of(&mut self, id: &str) -> (u64, u64) {
		if let Some(pair) = self.inos.get(id) {
			return *pair;
		}
		if self.next_ino < 3 {
			self.next_ino = 3;
		}
		let pair = (self.next_ino, self.next_ino + 1);
		self.next_ino += 2;
		self.inos.insert(id.to_string(), pair);
		self.ino_id.insert(pair.0, id.to_string());
		self.ino_id.insert(pair.1, id.to_string());
		pair
	}

	fn alloc_ino(&mut self) -> u64 {
		if self.next_ino < 3 {
			self.next_ino = 3;
		}
		let ino = self.next_ino;
		self.next_ino += 1;
		ino
	}

	/// The [`Dir`] a directory inode names, `None` for `.by-id` and
	/// non-directories
	fn dir_of_ino(&self, ino: u64) -> Option<Dir> {
		if ino == ROOT_INO {
			return Some(Dir::Root);
		}
		if ino == BY_ID_INO {
			return None;
		}
		if let Some(id) = self.dir_note.get(&ino) {
			return Some(Dir::Note(id.clone()));
		}
		// A grace dir: still a path component while it has grace children
		let id = self.ino_id.get(&ino)?;
		(self.inos.get(id)?.1 == ino).then(|| Dir::Note(id.clone()))
	}

	// ── what the syscalls ask ──────────────────────────────────────────

	pub fn entries(&self, dir_ino: u64) -> Option<&[Entry]> {
		self.dirs.get(&dir_ino).map(|l| l.rows.as_slice())
	}

	pub fn lookup(&self, dir_ino: u64, name: &str) -> Option<Entry> {
		// By name, not by walking the listing: `.by-id/` is one row per note
		// and a path walk asks per component (P4)
		if let Some(e) = self.dirs.get(&dir_ino).and_then(|l| l.get(name)) {
			return Some(e.clone());
		}
		let dir = self.dir_of_ino(dir_ino)?;
		let key = (dir, name.to_string());
		if let Some(ino) = self.local_index.get(&key) {
			return Some(Entry {
				name: name.into(),
				ino: *ino,
				is_dir: false,
			});
		}
		let g = self.grace.get(&key)?;
		(g.expires > clock::now_secs()).then(|| Entry {
			name: name.into(),
			ino: g.ino,
			is_dir: g.is_dir,
		})
	}

	/// The note behind a *file* inode, aliases included
	pub fn note_of_file(&self, ino: u64) -> Option<&Note> {
		self.tree.get(self.id_of_file_ino(ino)?)
	}

	/// A `file ino → note` map used to be kept beside this, rebuilt from the
	/// listings on every event. It said nothing the two maps below don't: an
	/// inode a listing shows as a note file is that note's *current* file
	/// inode, which is exactly what the reverse map plus the pair says — and
	/// it said it *later*, since a remap re-points `ino_id` at once and the
	/// listing map only caught up on the next rebuild.
	fn id_of_file_ino(&self, ino: u64) -> Option<&Id> {
		self.file_aliases.get(&ino).or_else(|| {
			// Grace-resolved or freshly unlisted: the reverse map still knows
			let id = self.ino_id.get(&ino)?;
			(self.inos.get(id)?.0 == ino).then_some(id)
		})
	}

	/// The note behind a *derived dir* inode
	pub fn note_of_dir(&self, ino: u64) -> Option<&Note> {
		self.tree.get(self.dir_note.get(&ino)?)
	}

	pub fn nlink_of(&self, ino: u64) -> u32 { self.nlink.get(&ino).copied().unwrap_or(1) }

	pub fn is_dir(&self, ino: u64) -> bool {
		ino == ROOT_INO
			|| ino == BY_ID_INO
			|| self.dir_note.contains_key(&ino)
			|| self.grace_dirs.contains(&ino)
	}

	/// The bytes a `read` serves: the dirty buffer first, then locals,
	/// then the zombie, then the note itself.
	pub fn read_bytes(&self, ino: u64) -> Option<&[u8]> {
		if let Some(b) = self.buffers.get(&ino) {
			return Some(&b.data);
		}
		if let Some(l) = self.locals.get(&ino) {
			return Some(&l.data);
		}
		if let Some(z) = self.zombies.get(&ino) {
			return Some(z.value.as_bytes());
		}
		Some(self.note_of_file(ino)?.value.as_bytes())
	}

	/// `(size, created, modified)` for a file inode, whatever holds it
	pub fn file_meta(&self, ino: u64) -> Option<(u64, u64, u64)> {
		if let Some(l) = self.locals.get(&ino) {
			return Some((l.data.len() as u64, l.mtime, l.mtime));
		}
		let size = self.buffers.get(&ino).map(|b| b.data.len() as u64);
		if let Some(n) = self.note_of_file(ino).or_else(|| self.zombies.get(&ino)) {
			return Some((size.unwrap_or(n.value.len() as u64), n.created, n.modified));
		}
		// A buffer over something already gone entirely
		size.map(|s| (s, 0, 0))
	}

	pub fn is_file(&self, ino: u64) -> bool {
		self.locals.contains_key(&ino)
			|| self.zombies.contains_key(&ino)
			|| self.buffers.contains_key(&ino)
			|| self.note_of_file(ino).is_some()
	}

	// ── the write side ─────────────────────────────────────────────────

	/// Bytes this mount holds that aren't home yet: queued and unacked,
	/// plus what's dirty in open buffers and every draft — `cp big-file
	/// chunks/x.md` is held here long before it commits, and the quota
	/// meters it from the first write (DACRU-4).
	fn held(&self) -> usize {
		let queued: usize = self.queued.values().sum();
		let dirty: usize = self
			.buffers
			.values()
			.filter(|b| b.dirty)
			.map(|b| b.data.len())
			.sum();
		let drafts: usize = self.locals.values().map(|l| l.data.len()).sum();
		queued + dirty + drafts
	}

	/// `ENOSPC` before the buffer, not after: while the mount holds more
	/// than `quota` bytes that aren't home, new writes are refused visibly.
	/// Unacked writes are never evicted — the queue drains only by being
	/// answered.
	fn ensure_room(&self) -> Result<(), i32> {
		if self.held() > self.quota {
			return Err(libc::ENOSPC);
		}
		Ok(())
	}

	/// A buffer may grow to `end` bytes: never past [`MAX_NOTE`] (a note is
	/// text — `EFBIG`, and the process lives), and only while the mount
	/// isn't already holding more than it may (`ENOSPC`, before the buffer
	/// as ever). Checked before a byte is allocated.
	fn room_for(&self, end: u64) -> Result<usize, i32> {
		let end = usize::try_from(end)
			.ok()
			.filter(|end| *end <= MAX_NOTE)
			.ok_or(libc::EFBIG)?;
		self.ensure_room()?;
		Ok(end)
	}

	/// `open(O_CREAT)` on a name that doesn't exist. `.md` names are
	/// drafts seeded from the filename (inference happens exactly once,
	/// at birth); everything else is scratch.
	pub fn create(&mut self, dir_ino: u64, name: &str, trunc: bool) -> Result<u64, i32> {
		if dir_ino == BY_ID_INO {
			return Err(libc::EPERM);
		}
		let dir = self.dir_of_ino(dir_ino).ok_or(libc::ENOTDIR)?;
		if self.lookup(dir_ino, name).is_some() {
			return Err(libc::EEXIST);
		}
		self.ensure_room()?;
		let data = match (name.ends_with(".md"), trunc) {
			(true, false) => {
				let parent = match &dir {
					Dir::Note(id) => Some(id.as_str()),
					Dir::Root => None,
				};
				note::seed_value(stem_of(name), parent).into_bytes()
			},
			_ => Vec::new(),
		};
		let ino = self.alloc_ino();
		self.locals.insert(ino, Local {
			ino,
			dir: dir.clone(),
			name: name.to_string(),
			data,
			mtime: clock::now_secs(),
		});
		self
			.local_index
			.insert((dir.clone(), name.to_string()), ino);
		self.stale_dir(&dir);
		self.rebuild();
		Ok(ino)
	}

	pub fn open_file(&mut self, ino: u64) { *self.handles.entry(ino).or_default() += 1; }

	/// Splices bytes in at `offset`, growing the buffer as needed — when
	/// the result is still text (D7). `EINVAL` otherwise, and nothing moves.
	pub fn write(&mut self, ino: u64, offset: u64, data: &[u8]) -> Result<u32, i32> {
		let end = offset.checked_add(data.len() as u64).ok_or(libc::EFBIG)?;
		let end = self.room_for(end)?;
		// `end` fit, so the offset does
		let offset = offset as usize;
		let bytes = self.read_bytes(ino).ok_or(libc::ENOENT)?;
		if !stays_text(bytes, offset, data) {
			return Err(libc::EINVAL);
		}
		let buf = self.buffer_of(ino).ok_or(libc::ENOENT)?;
		if buf.len() < end {
			buf.resize(end, 0);
		}
		buf[offset..end].copy_from_slice(data);
		self.mark_written(ino);
		Ok(data.len() as u32)
	}

	pub fn truncate(&mut self, ino: u64, size: u64) -> Result<(), i32> {
		// A shrink always has room — `O_TRUNC` over a full queue must still
		// open; only growth asks the quota. And only growth pads — with
		// NULs, which are text unless they'd cut off a char left
		// half-written at the end (D7)
		let bytes = self.read_bytes(ino).ok_or(libc::ENOENT)?;
		let size = if (bytes.len() as u64) < size {
			let size = self.room_for(size)?;
			if !stays_text(bytes, size, &[]) {
				return Err(libc::EINVAL);
			}
			size
		} else {
			usize::try_from(size).map_err(|_| libc::EFBIG)?
		};
		let buf = self.buffer_of(ino).ok_or(libc::ENOENT)?;
		buf.resize(size, 0);
		self.mark_written(ino);
		Ok(())
	}

	/// The mutable bytes behind an inode, snapshotting a note's value
	/// into a buffer on first touch
	fn buffer_of(&mut self, ino: u64) -> Option<&mut Vec<u8>> {
		// `contains_key` then `get_mut`, and not one `if let`: the early
		// return out of a `get_mut` borrows `self.locals` for the whole
		// function, so `note_of_file` below can't take its shared borrow.
		// NLL problem case #3 — the pinned nightly accepts it, stable does
		// not, and the block underneath already spells it this way.
		if self.locals.contains_key(&ino) {
			return Some(&mut self.locals.get_mut(&ino)?.data);
		}
		if !self.buffers.contains_key(&ino) {
			let value = self
				.note_of_file(ino)
				.or_else(|| self.zombies.get(&ino))?
				.value
				.clone();
			self.buffers.insert(ino, Buffer {
				data: value.into_bytes(),
				dirty: false,
			});
		}
		Some(&mut self.buffers.get_mut(&ino)?.data)
	}

	fn mark_written(&mut self, ino: u64) {
		if let Some(b) = self.buffers.get_mut(&ino) {
			b.dirty = true;
		}
		if let Some(l) = self.locals.get_mut(&ino) {
			l.mtime = clock::now_secs();
		}
	}

	/// The save, on flush/fsync/close: a dirty buffer becomes a journal
	/// write, a draft whose line 1 finally parses becomes a birth.
	///
	/// The door owns the claim line here (`docs/notes.md` §Identity). A save
	/// that names no id is stamped with the note's own before it leaves — a
	/// desktop user who deletes the line gets it back, like any other field
	/// the door owns. A save claiming a *different* id is the alias attempt
	/// the format refuses: `EPERM` at the save, a sentence in the log, never
	/// sent, never silently rewritten.
	pub fn commit(&mut self, ino: u64) -> Result<Vec<Action>, i32> {
		if let Some(local) = self.locals.get(&ino) {
			if local.name.ends_with(".md") {
				return self.try_birth(ino);
			}
			return Ok(vec![]);
		}
		if !self.buffers.get(&ino).is_some_and(|b| b.dirty) {
			return Ok(vec![]);
		}
		let value = text_of(&self.buffers[&ino].data).to_owned();
		let Some(id) = self
			.id_of_file_ino(ino)
			.cloned()
			.or_else(|| self.ino_id.get(&ino).cloned())
		else {
			return Ok(vec![]);
		};
		let value = self.claimed(&id, value)?;
		let actions = if self.tree.get(&id).is_some() {
			vec![self.apply_local_value(&id, value)]
		} else if let Some(mut z) = self.zombies.remove(&ino) {
			// A save after `rm`: nothing is ever dropped silently — the
			// note comes back, under the same id, with the saved bytes
			z.value_hash = None;
			self.tree.upsert(z);
			vec![self.apply_local_value(&id, value)]
		} else {
			return Ok(vec![]);
		};
		if let Some(b) = self.buffers.get_mut(&ino) {
			b.dirty = false;
		}
		self.rebuild();
		Ok(actions)
	}

	/// The door's reading of a save's claim: the value as it will leave, or
	/// `EPERM` when it says it is some other note.
	///
	/// "Some other" is a whole proquint that is not this note's id — that is
	/// an alias attempt, and it fails here. A line that is no id at all
	/// (`id: hello`, `id: trip`) is not a claim: the door writes its own line
	/// in, exactly as it does a missing one ([`stamp`]).
	fn claimed(&self, id: &str, value: String) -> Result<String, i32> {
		let Some(note) = note::extract(&value) else {
			// No line 1 at all: there is no line here for the door to own,
			// and what a value with no title is, the owner gets to say.
			return Ok(value);
		};
		match note.id {
			Some(claim) if claim != id && note::is_proquint(&claim) => {
				log::warn!(
					"This file says id: {claim}, but the note here is {id} — nothing \
					 was saved; that line is the note's own."
				);
				Err(libc::EPERM)
			},
			_ => Ok(stamp(id, value)),
		}
	}

	/// Notes materialize on first parsed title: no half-notes ride the
	/// journal. Stays a draft (no actions) until line 1 parses.
	///
	/// A claim is believed here and nowhere else (`docs/notes.md` §Identity).
	/// A value naming a free id is born as it — a copy back in is *the same
	/// note*. Naming one this mount holds is not a birth at all: the same
	/// bytes (modulo the parent edge the directory implies, which is what
	/// [`note::add_parent`] adds) mean the file simply *is* that note, and
	/// different bytes are a save of it, riding the ordinary base machinery
	/// the owner's conflict rule sits behind. No claim mints fresh, as ever.
	fn try_birth(&mut self, ino: u64) -> Result<Vec<Action>, i32> {
		let Some(local) = self.locals.get(&ino) else {
			return Ok(vec![]);
		};
		let text = text_of(&local.data);
		if note::extract(text).is_none() {
			return Ok(vec![]);
		}
		let half_written = text.len() < local.data.len();
		let mut value = text.to_owned();
		// Created under a parent: the dir rides the block (idempotent, so a
		// seed that said it already has). An id the format can't name — a
		// node answer that isn't a proquint — leaves the draft parentless
		// instead of taking the mount down with it: this was the one way the
		// parse below could fail, and it failed on the FUSE thread, where a
		// panic strands the kernel's mount.
		if let Dir::Note(pid) = &local.dir
			&& let Some(parented) = note::add_parent(&value, pid)
		{
			value = parented;
		}
		let Some(parsed) = note::extract(&value) else {
			debug_assert!(false, "it parsed before the parent rode in");
			log::error!("a draft that parsed stopped parsing; it stays a draft");
			return Ok(vec![]);
		};
		// A claim this mount can already see: the file is that note, not a
		// stranger wearing its id
		if let Some(claim) = parsed.id.clone().filter(|id| note::is_proquint(id))
			&& let Some(existing) = self.tree.get(&claim)
		{
			if existing.value == value {
				return Ok(self.already_here(ino, &claim));
			}
			return Ok(self.land_on(ino, &claim, value));
		}
		// Ids are never minted from filenames — always fresh. A claim the
		// format can't take is no claim: the door writes its own line.
		let id = match parsed.id {
			Some(id) if note::is_proquint(&id) => id,
			_ => {
				let id = client::proto::mint_op();
				// Every stored note names itself, and the write below is
				// already on its way to one (unreachable `EIO`: the value just
				// laid out as a note)
				value = note::set_prop(&value, "id", &id).ok_or(libc::EIO)?;
				id
			},
		};
		let Some(local) = self.locals.remove(&ino) else {
			debug_assert!(false, "the draft was there a line ago");
			return Ok(vec![]);
		};
		self
			.local_index
			.remove(&(local.dir.clone(), local.name.clone()));
		self.stale_dir(&local.dir);

		// The draft's inode becomes the note's file inode: the fd survives
		let dir_ino = self.alloc_ino();
		self.inos.insert(id.clone(), (ino, dir_ino));
		self.ino_id.insert(ino, id.clone());
		self.ino_id.insert(dir_ino, id.clone());
		// …and its name holds while the editor holds the file open
		self.last_stems.insert(
			(local.dir.clone(), id.clone()),
			stem_of(&local.name).to_string(),
		);

		let t = clock::now_secs();
		self.tree.upsert(Note {
			id: id.clone(),
			title: parsed.title.clone(),
			r#ref: note::standardize(&parsed.title),
			parents: parsed.parents,
			created: t,
			modified: t,
			value: value.clone(),
			// Once the create lands, this is the version of record — the
			// next save's base, without waiting for the ack
			value_hash: Some(fnv1a(&value).to_string()),
		});
		self.dirty.insert(id.clone());
		self.queued.insert(id.clone(), value.len());
		if half_written {
			// The char's first bytes wait over the note's inode (the draft's
			// own), so the fd's next write finds them where it left them
			self.buffers.insert(ino, Buffer {
				data: local.data,
				dirty: false,
			});
		}
		self.rebuild();
		Ok(vec![Action::Write {
			resource: format!("chunks/{id}/value"),
			value,
			base: None,
		}])
	}

	/// The bytes the user dropped are the note's own, down to the parent edge
	/// the directory implies: no note is born, nothing is dropped silently —
	/// the log says which note the file already was — and the draft's inode
	/// becomes the note's, so the fd the kernel holds reads it.
	fn already_here(&mut self, ino: u64, id: &str) -> Vec<Action> {
		let name = self
			.locals
			.get(&ino)
			.map(|local| local.name.clone())
			.unwrap_or_default();
		self.remove_local(ino, id);
		self.drop_buffer(ino);
		log::info!("{name}: that is already {id} — nothing to save.");
		self.rebuild();
		vec![]
	}

	/// The claimed id is taken by a note this mount holds, with different
	/// bytes: this is a *save* of that note, not a birth — the ordinary value
	/// edit, riding the note's own base, which is what the owner's conflict
	/// rule sits behind (the visible conflict copy, when the base is stale).
	/// The file the user dropped becomes the note, and the write is the
	/// buffer it reads until its last close.
	fn land_on(&mut self, ino: u64, id: &str, value: String) -> Vec<Action> {
		self.remove_local(ino, id);
		self.buffers.insert(ino, Buffer {
			data: value.clone().into_bytes(),
			dirty: false,
		});
		let action = self.apply_local_value(id, value);
		self.rebuild();
		vec![action]
	}

	/// The draft is the note's now: its `(dir, name)` row goes, its inode
	/// takes over the note's identity (the kernel's dentry already points
	/// there), the old one stays good for open fds, and the handles the note
	/// had move to the inode the user actually holds. The local comes back
	/// for the caller that needs to say something about its name.
	fn remove_local(&mut self, ino: u64, id: &str) -> Option<Local> {
		let local = self.locals.remove(&ino)?;
		self
			.local_index
			.remove(&(local.dir.clone(), local.name.clone()));
		self.stale_dir(&local.dir);
		if let Some((old_file, dir_ino)) = self.inos.get(id).copied() {
			self.inos.insert(id.to_string(), (ino, dir_ino));
			self.ino_id.insert(ino, id.to_string());
			self.file_aliases.insert(old_file, id.to_string());
			if let Some(count) = self.handles.remove(&old_file) {
				*self.handles.entry(ino).or_default() += count;
			}
			self.buffers.remove(&old_file);
		}
		Some(local)
	}

	/// A buffer's last use. A char left half-written at its end waited
	/// for a write that never came — it never rode, and the log says so.
	fn drop_buffer(&mut self, ino: u64) {
		if let Some(b) = self.buffers.remove(&ino)
			&& text_of(&b.data).len() < b.data.len()
		{
			let id = self.id_of_file_ino(ino).cloned().unwrap_or_default();
			log::warn!("{id}: a char left half-written at the end never made it into the note");
		}
	}

	/// One optimistic value edit: the tree mirrors what chunk will extract,
	/// and the action carries the base the edit was made against.
	///
	/// A value that names no id is stamped with this note's ([`stamp`]) — the
	/// door owns that line, and every writer here derives its bytes from the
	/// tree, which already names the note. A value naming a *different* id
	/// never arrives: the save door refuses it ([`Self::commit`]).
	fn apply_local_value(&mut self, id: &str, value: String) -> Action {
		let base = self.tree.get(id).and_then(|n| n.value_hash.clone());
		let value = stamp(id, value);
		if let Some(n) = self.tree.get(id) {
			let mut n = n.clone();
			match note::extract(&value) {
				Some(text) => {
					n.r#ref = note::standardize(&text.title);
					n.title = text.title;
					n.parents = text.parents;
				},
				None => {
					// Chunk extracts nothing from a value with no line 1
					n.title = String::new();
					n.r#ref = String::new();
					n.parents = vec![];
				},
			}
			n.value = value.clone();
			n.modified = clock::now_secs();
			// Chain the base: when this write lands, fnv1a(value) is what
			// the owner will hold, and what the *next* save is made against
			n.value_hash = Some(fnv1a(&value).to_string());
			self.tree.upsert(n);
		}
		self.dirty.insert(id.to_string());
		self.queued.insert(id.to_string(), value.len());
		Action::Write {
			resource: format!("chunks/{id}/value"),
			value,
			base,
		}
	}

	/// The owner's version of a value, as a ping carried it: the tree
	/// takes it, hash and all — fnv1a(value) is what the owner holds now,
	/// so the next save is made against *this* version, not the one
	/// before it. Never over a locally dirty note, whose truth is here
	/// until the owner answers. Whether it was taken.
	pub fn apply_owner_value(&mut self, id: &str, value: String) -> bool {
		if self.is_dirty(id) {
			return false;
		}
		let Some(n) = self.tree.get(id) else {
			return false;
		};
		let mut n = n.clone();
		n.value_hash = Some(fnv1a(&value).to_string());
		n.value = value;
		self.tree.upsert(n);
		true
	}

	/// The owner's whole note, as a view answered it. Whether it was taken.
	///
	/// The check and the take are **one** operation, and that is the whole
	/// point of the method existing (R9). The syncer used to ask `is_dirty`,
	/// make two awaited round trips, and upsert what came back: a save
	/// committed inside that window had its note overwritten with the
	/// owner's older version, and the *next* save then rode the restored
	/// older hash as its base — which the owner answers by keeping both, so
	/// a save that was never in danger came back as a conflict fork. The
	/// value-ping path ([`Self::apply_owner_value`]) always re-checked under
	/// the one lock; this is that shape, for the caller that couldn't.
	pub fn apply_owner_note(&mut self, note: Note) -> bool {
		if self.is_dirty(&note.id) {
			return false;
		}
		self.tree.upsert(note);
		true
	}

	/// Last close: commit what's dirty, then let the frozen name flip
	pub fn release(&mut self, ino: u64) -> Result<Vec<Action>, i32> {
		let actions = self.commit(ino)?;
		let open = self.handles.get_mut(&ino);
		let last = match open {
			Some(count) => {
				*count = count.saturating_sub(1);
				*count == 0
			},
			None => true,
		};
		if last {
			self.handles.remove(&ino);
			self.zombies.remove(&ino);
			self.drop_buffer(ino);
			// The freeze is off: a name a wire retitle moved while the editor
			// held the file can flip now, so the listings it sits in move
			if let Some(id) = self.id_of_file_ino(ino).cloned() {
				self.stir(&id);
			}
			self.rebuild();
		}
		Ok(actions)
	}

	pub fn unlink(&mut self, dir_ino: u64, name: &str) -> Result<Vec<Action>, i32> {
		if dir_ino == BY_ID_INO {
			return Err(libc::EPERM);
		}
		let entry = self.lookup(dir_ino, name).ok_or(libc::ENOENT)?;
		if entry.is_dir {
			return Err(libc::EISDIR);
		}
		let dir = self.dir_of_ino(dir_ino).ok_or(libc::ENOTDIR)?;
		let key = (dir.clone(), name.to_string());

		// Scratch and drafts die quietly — nothing ever rode the journal
		if let Some(local) = self.locals.remove(&entry.ino) {
			self.local_index.remove(&(local.dir.clone(), local.name));
			self.stale_dir(&local.dir);
			self.rebuild();
			return Ok(vec![]);
		}
		// A grace name: unlinking the leftover clears it, the note lives
		if !self
			.dirs
			.get(&dir_ino)
			.is_some_and(|l| l.get(name).is_some())
		{
			self.grace.remove(&key);
			// Freeing the stem moves the listing that was reserving it
			self.stale.insert(dir.clone());
			self.save_grace();
			return Ok(vec![]);
		}

		let id = self
			.id_of_file_ino(entry.ino)
			.cloned()
			.ok_or(libc::ENOENT)?;
		match dir {
			// The true delete — root is where it's visibly the last name
			Dir::Root => {
				if self.handles.get(&entry.ino).copied().unwrap_or(0) > 0
					&& let Some(n) = self.tree.get(&id)
				{
					self.zombies.insert(entry.ino, n.clone());
				}
				self.tree.remove(&id);
				self.dirty.remove(&id);
				self.queued.remove(&id);
				self.suppress_grace.insert(key);
				self.rebuild();
				Ok(vec![Action::Delete { id }])
			},
			// Drop *this* edge: a block edit, like everything else
			Dir::Note(pid) => {
				let value = self.tree.get(&id).ok_or(libc::ENOENT)?.value.clone();
				let value = note::drop_parent(&value, &pid).ok_or(libc::EIO)?;
				let action = self.apply_local_value(&id, value);
				self.suppress_grace.insert(key);
				self.rebuild();
				Ok(vec![action])
			},
		}
	}

	/// `rmdir` succeeds only on what's already spent: a grace dir, or a
	/// dir the child unlinks just emptied. Derived dirs are never managed.
	pub fn rmdir(&mut self, dir_ino: u64, name: &str) -> Result<(), i32> {
		let entry = self.lookup(dir_ino, name).ok_or(libc::ENOENT)?;
		if !entry.is_dir {
			return Err(libc::ENOTDIR);
		}
		if entry.ino == BY_ID_INO || entry.ino == ROOT_INO {
			return Err(libc::EPERM);
		}
		// Spent means nothing inside resolves — grace children included. A
		// grace dir isn't listed at all, so looking only at the listing said
		// "empty" and left its children resolvable through a directory the
		// kernel had been told was gone. Unlink them (or wait out the day)
		// and the rmdir goes through.
		let inside = self.dir_of_ino(entry.ino);
		let holds = self.dirs.get(&entry.ino).is_some_and(|l| !l.is_empty())
			|| inside.is_some_and(|d| self.grace.keys().any(|(gd, _)| *gd == d));
		match holds {
			true => Err(libc::ENOTEMPTY),
			false => {
				let dir = self.dir_of_ino(dir_ino).ok_or(libc::ENOTDIR)?;
				// Freeing the stem moves the listing that was reserving it
				self.stale.insert(dir.clone());
				self.grace.remove(&(dir, name.to_string()));
				self.save_grace();
				Ok(())
			},
		}
	}

	pub fn rename(
		&mut self,
		pdir_ino: u64,
		name: &str,
		ndir_ino: u64,
		newname: &str,
	) -> Result<Vec<Action>, i32> {
		if pdir_ino == BY_ID_INO || ndir_ino == BY_ID_INO {
			return Err(libc::EPERM);
		}
		let src = self.lookup(pdir_ino, name).ok_or(libc::ENOENT)?;
		if src.is_dir {
			// Derived, never managed: rename the file, the dir follows
			return Err(libc::EPERM);
		}
		let sdir = self.dir_of_ino(pdir_ino).ok_or(libc::ENOTDIR)?;
		let tdir = self.dir_of_ino(ndir_ino).ok_or(libc::ENOTDIR)?;
		let target = self.lookup(ndir_ino, newname);

		if self.locals.contains_key(&src.ino) {
			return self.rename_local(src.ino, tdir, newname, target);
		}

		// A note file. It may only land as a note file.
		if !newname.ends_with(".md") {
			return Err(libc::EPERM);
		}
		match &target {
			Some(t) if t.ino == src.ino => {},
			Some(_) => return Err(libc::EPERM),
			None => {},
		}
		let id = self.id_of_file_ino(src.ino).cloned().ok_or(libc::ENOENT)?;
		let mut value = self.tree.get(&id).ok_or(libc::ENOENT)?.value.clone();
		// A new name is a title edit, written into line 1
		if stem_of(newname) != stem_of(name) {
			let inferred = note::seed(stem_of(newname));
			value = note::set_title(&value, &inferred).ok_or(libc::EIO)?;
		}
		// A new directory is a reparent: drop the edge walked in, add the
		// one walked into
		if sdir != tdir {
			if let Dir::Note(pid) = &sdir {
				value = note::drop_parent(&value, pid).ok_or(libc::EIO)?;
			}
			if let Dir::Note(pid) = &tdir {
				value = note::add_parent(&value, pid).ok_or(libc::EIO)?;
			}
		}
		// The rename gesture moves the name *now*, even while open — the
		// freeze covers wire-driven renames, not the user's own hand
		self.last_stems.remove(&(sdir, id.clone()));
		self
			.last_stems
			.insert((tdir, id.clone()), stem_of(newname).to_string());
		let action = self.apply_local_value(&id, value);
		self.rebuild();
		Ok(vec![action])
	}

	/// A local on the move. Rename scratch → existing `.md` = content
	/// write to that inode (the atomic-save dance); scratch → new `.md` =
	/// birth; anything else just changes the local's name.
	fn rename_local(
		&mut self,
		ino: u64,
		tdir: Dir,
		newname: &str,
		target: Option<Entry>,
	) -> Result<Vec<Action>, i32> {
		// Onto an existing note file: the save, landing. As on a real fs,
		// the name adopts the *source's* inode — the kernel's dentry already
		// points there — and the note's old inode stays good for open fds.
		if let Some(t) = &target {
			if newname.ends_with(".md") && !self.locals.contains_key(&t.ino) {
				if t.is_dir {
					return Err(libc::EISDIR);
				}
				let id = self.id_of_file_ino(t.ino).cloned().ok_or(libc::ENOENT)?;
				// The save's guard runs before anything moves: a scratch that
				// says it is some other note fails with the scratch file still
				// where it was, under its own name.
				let (value, half) = {
					let local = self.locals.get(&ino).ok_or(libc::ENOENT)?;
					let text = text_of(&local.data);
					(text.to_owned(), local.data[text.len()..].to_vec())
				};
				let value = self.claimed(&id, value)?;
				let local = self.remove_local(ino, &id).ok_or(libc::ENOENT)?;
				// Scratch never graces — the tmp name died by the user's own hand
				self.suppress_grace.insert((local.dir, local.name));
				// A char left half-written at the end of the scratch waits for the
				// write that finishes it, over the inode it now wears (D7)
				let mut data = value.into_bytes();
				data.extend_from_slice(&half);
				self.buffers.insert(ino, Buffer { data, dirty: true });
				let actions = self.commit(ino)?;
				if self.handles.get(&ino).copied().unwrap_or(0) == 0 {
					self.drop_buffer(ino);
				}
				return Ok(actions);
			}
			// Onto another local: replace it
			if let Some(t_local) = self.locals.remove(&t.ino) {
				self
					.local_index
					.remove(&(t_local.dir.clone(), t_local.name));
				self.stale_dir(&t_local.dir);
				self.handles.remove(&t.ino);
			}
		}
		let local = self.locals.get_mut(&ino).ok_or(libc::ENOENT)?;
		let old_key = (local.dir.clone(), local.name.clone());
		local.dir = tdir.clone();
		local.name = newname.to_string();
		self.local_index.remove(&old_key);
		self
			.local_index
			.insert((tdir.clone(), newname.to_string()), ino);
		self.stale_dir(&old_key.0);
		self.stale_dir(&tdir);
		self.rebuild();
		// A draft with a parsing title births on arrival — the rename *is*
		// the save gesture
		if newname.ends_with(".md") {
			return self.try_birth(ino);
		}
		Ok(vec![])
	}

	// ── what the sync side asks ────────────────────────────────────────

	pub fn is_dirty(&self, id: &str) -> bool { self.dirty.contains(id) }

	/// The owner answered: these notes' local values are no longer ahead
	/// of the wire. The caller re-requests them for the authoritative view.
	pub fn clear_dirty(&mut self, ids: &[Id]) {
		for id in ids {
			self.dirty.remove(id);
			self.queued.remove(id);
		}
	}

	/// The queue refused these: the syscall heard so, and nothing will ever
	/// carry them out — so the marks they left come back off.
	///
	/// `dirty` says two things at once: the owner is behind, *and* something
	/// queued will fix that. A refused push makes the second half false, and
	/// nothing afterwards makes it true again — what clears the mark is the
	/// **edge** in the core's pending list ([`crate::sync`]'s `answered`),
	/// and a write the core was never handed is never named there, so it is
	/// never un-named either. The note would stay dirty for the life of the
	/// mount: its file still reads, `dacru status` still counts it as
	/// waiting, and every one of the owner's updates is turned away at
	/// [`Self::apply_owner_note`]. Quiet, and permanent.
	///
	/// A save over a note the owner already holds rolls all the way back —
	/// the mark, the bytes against the quota, and the base, which is the
	/// version the owner really does hold, so the next save is made against
	/// the truth instead of one that never left the box. The local text
	/// stays where it is; the next answer from the owner overwrites it,
	/// which is exactly what "your save didn't happen" means.
	///
	/// A **birth** keeps its mark, deliberately: none of it is on the wire,
	/// so no owner update can be blocked by it, and the mark is the one
	/// thing keeping the resync's dead sweep from taking a note the node has
	/// never heard of. A delete left no mark to take back.
	pub fn never_left(&mut self, actions: &[Action]) {
		for action in actions {
			let Action::Write {
				base: Some(base), ..
			} = action
			else {
				continue;
			};
			let Some(id) = action.about() else {
				continue;
			};
			self.dirty.remove(id);
			self.queued.remove(id);
			if let Some(n) = self.tree.get(id) {
				let mut n = n.clone();
				n.value_hash = Some(base.clone());
				self.tree.upsert(n);
			}
		}
	}

	pub fn dirty_ids(&self) -> Vec<Id> { self.dirty.iter().cloned().collect() }

	/// A client-minted id the owner already had: the write went out again
	/// under a fresh one. Everything local follows it; the note's own text
	/// names it now, and children whose block names the old id get corrective
	/// edits.
	pub fn remap(&mut self, old: &str, new: &str) -> Vec<Action> {
		if let Some(mut n) = self.tree.take(old) {
			n.id = new.to_string();
			// The claim is the note's own line, and it moves in the same breath
			n.value = note::set_prop(&n.value, "id", new).unwrap_or(n.value);
			n.value_hash = Some(fnv1a(&n.value).to_string());
			self.tree.upsert(n);
		}
		if let Some(pair) = self.inos.remove(old) {
			self.inos.insert(new.to_string(), pair);
			self.ino_id.insert(pair.0, new.to_string());
			self.ino_id.insert(pair.1, new.to_string());
		}
		if self.dirty.remove(old) {
			self.dirty.insert(new.to_string());
		}
		if let Some(q) = self.queued.remove(old) {
			self.queued.insert(new.to_string(), q);
		}
		if self.pending.remove(old) {
			self.pending.insert(new.to_string());
		}

		let stale: Vec<Id> = self
			.tree
			.ids()
			.filter(|id| {
				self
					.tree
					.get(id)
					.is_some_and(|n| n.parents.iter().any(|p| p == old))
			})
			.cloned()
			.collect();
		let mut actions = Vec::new();
		for id in stale {
			let Some(value) = self.tree.get(&id).map(|n| n.value.clone()) else {
				debug_assert!(false, "the note was in the listing a line ago");
				continue;
			};
			let value = note::drop_parent(&value, old).and_then(|v| note::add_parent(&v, new));
			if let Some(value) = value {
				actions.push(self.apply_local_value(&id, value));
			}
		}
		self.rebuild();
		actions
	}

	// ── grace persistence ─────────────────────────────────────────────

	/// Every grace name, written down whole. Through [`atomic::write`] (R24):
	/// this was a plain `fs::write`, so a crash mid-write left the one file
	/// that is supposed to survive a crash torn — and a torn one parses as
	/// nothing, which is every open editor's name gone at once.
	fn save_grace(&self) {
		let Some(path) = &self.grace_path else {
			return;
		};
		let rows: Vec<GraceRow> = self
			.grace
			.iter()
			.map(|((dir, name), g)| {
				let dir = match dir {
					Dir::Root => String::new(),
					Dir::Note(id) => id.clone(),
				};
				GraceRow(dir, name.clone(), g.clone())
			})
			.collect();
		if let Ok(json) = serde_json::to_string(&rows)
			&& let Err(err) = atomic::write(path, json.as_bytes())
		{
			log::warn!("Couldn't write the leftover names down ({err}).");
		}
	}

	/// Grace survives a crash, not an unmount: loaded here, deleted by
	/// [`Self::clear_grace`] on the clean way out.
	pub fn load_grace(&mut self, path: PathBuf) {
		if let Some(rows) = std::fs::read_to_string(&path)
			.ok()
			.and_then(|v| serde_json::from_str::<Vec<GraceRow>>(&v).ok())
		{
			let t = clock::now_secs();
			for GraceRow(dir, name, mut g) in rows {
				if g.expires <= t {
					continue;
				}
				let dir = if dir.is_empty() {
					Dir::Root
				} else {
					Dir::Note(dir)
				};
				let (file_ino, dir_ino) = self.inos_of(&g.id);
				g.ino = if g.is_dir { dir_ino } else { file_ino };
				// A loaded name reserves a stem, so its listing is projected
				// again before anything is served from it
				self.stale.insert(dir.clone());
				self.grace.insert((dir, name), g);
			}
			self.grace_dirs = self
				.grace
				.values()
				.filter(|g| g.is_dir)
				.map(|g| g.ino)
				.collect();
		}
		self.grace_path = Some(path);
	}

	pub fn clear_grace(&mut self) {
		self.grace.clear();
		if let Some(path) = &self.grace_path {
			std::fs::remove_file(path).ok();
		}
	}
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, Mutex};

	use super::*;

	/// One note, as the record and its text describe it. The value carries its
	/// own claim and its parents in the block, the way every stored note does
	/// (`docs/notes.md` §Identity).
	fn note(id: &str, r#ref: &str, parents: &[&str]) -> Note {
		let title = r#ref.to_string();
		Note {
			id: id.into(),
			title: title.clone(),
			r#ref: r#ref.into(),
			parents: parents.iter().map(|v| v.to_string()).collect(),
			created: 1,
			modified: 2,
			value: note::build(&note::Note {
				title,
				id: Some(id.into()),
				parents: parents.iter().map(|v| v.to_string()).collect(),
				..Default::default()
			}),
			value_hash: Some("77".into()),
		}
	}

	fn world(notes: &[Note]) -> World {
		let mut w = World::new();
		for n in notes {
			w.tree.upsert(n.clone());
		}
		w.rebuild();
		w
	}

	fn names(w: &World, ino: u64) -> Vec<&str> {
		w.entries(ino)
			.unwrap()
			.iter()
			.map(|e| e.name.as_str())
			.collect()
	}

	#[test]
	fn a_note_is_always_a_file_and_a_parent_also_projects_a_dir() {
		let w = world(&[
			note("aaaaa", "groceries", &[]),
			note("bbbbb", "trip", &["aaaaa"]),
		]);
		assert_eq!(names(&w, ROOT_INO), [".by-id", "groceries", "groceries.md"]);
		let dir = w.lookup(ROOT_INO, "groceries").unwrap();
		assert!(dir.is_dir);
		assert_eq!(names(&w, dir.ino), ["trip.md"]);
		// The file and its derived dir are the same note, different inodes
		let file = w.lookup(ROOT_INO, "groceries.md").unwrap();
		assert_ne!(file.ino, dir.ino);
		assert_eq!(w.note_of_file(file.ino).unwrap().id, "aaaaa");
		assert_eq!(w.note_of_dir(dir.ino).unwrap().id, "aaaaa");
	}

	#[test]
	fn a_multi_parent_note_is_the_same_inode_under_each_parent() {
		let w = world(&[
			note("aaaaa", "home", &[]),
			note("bbbbb", "work", &[]),
			note("ccccc", "todo", &["aaaaa", "bbbbb"]),
		]);
		let under_home = w
			.lookup(w.lookup(ROOT_INO, "home").unwrap().ino, "todo.md")
			.unwrap()
			.ino;
		let under_work = w
			.lookup(w.lookup(ROOT_INO, "work").unwrap().ino, "todo.md")
			.unwrap()
			.ino;
		assert_eq!(under_home, under_work, "hard links, not copies");
		// nlink counts the edges, plus the `.by-id` entry
		assert_eq!(w.nlink_of(under_home), 3);
		// A root note: its root entry + `.by-id`
		let home = w.lookup(ROOT_INO, "home.md").unwrap().ino;
		assert_eq!(w.nlink_of(home), 2);
	}

	#[test]
	fn by_id_hardlinks_every_note_under_its_id() {
		let w = world(&[note("aaaaa", "trip", &[]), note("bbbbb", "x", &["aaaaa"])]);
		assert_eq!(names(&w, BY_ID_INO), ["aaaaa.md", "bbbbb.md"]);
		let by_id = w.lookup(BY_ID_INO, "aaaaa.md").unwrap().ino;
		let by_name = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		assert_eq!(by_id, by_name, "the path that never moves, same inode");
	}

	#[test]
	fn clashes_wear_the_suffix_and_cover_the_derived_dir_too() {
		let mut w = World::new();
		w.tree.upsert(note("aaaaa", "trip", &[]));
		w.rebuild();
		// A second "Trip" arrives, with children of its own
		w.tree.upsert(note("bbbbb", "trip", &[]));
		w.tree.upsert(note("ccccc", "packing", &["bbbbb"]));
		w.rebuild();
		assert_eq!(
			names(&w, ROOT_INO),
			[".by-id", "trip.md", "trip_bbbbb", "trip_bbbbb.md"],
			"the incumbent keeps the clean name; file and dir share the stem"
		);
	}

	#[test]
	fn inodes_survive_a_rebuild() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.tree.upsert(note("bbbbb", "cabin", &[]));
		w.rebuild();
		assert_eq!(
			w.lookup(ROOT_INO, "trip.md").unwrap().ino,
			ino,
			"an open fd survives any rebuild"
		);
	}

	#[test]
	fn an_empty_ref_degrades_to_the_id() {
		let w = world(&[note("aaaaa", "", &[])]);
		assert_eq!(names(&w, ROOT_INO), [".by-id", "aaaaa.md"]);
	}

	#[test]
	fn a_note_whose_children_leave_loses_its_derived_dir() {
		let mut w = world(&[note("aaaaa", "trip", &[]), note("bbbbb", "x", &["aaaaa"])]);
		assert!(w.lookup(ROOT_INO, "trip").is_some());
		w.tree.remove("bbbbb");
		w.rebuild();
		assert_eq!(
			names(&w, ROOT_INO),
			[".by-id", "trip.md"],
			"derived, never managed"
		);
	}

	// ── M2: the write side ─────────────────────────────────────────────

	#[test]
	fn touch_seeds_the_title_and_the_close_births_the_note() {
		let mut w = world(&[]);
		let ino = w.create(ROOT_INO, "hello_4.md", false).unwrap();
		assert_eq!(w.read_bytes(ino).unwrap(), b"# Hello 4\n");
		let actions = w.release(ino).unwrap();
		assert_eq!(actions.len(), 1);
		let Action::Write {
			resource,
			value,
			base,
		} = &actions[0]
		else {
			panic!("a birth is a write");
		};
		assert!(resource.starts_with("chunks/") && resource.ends_with("/value"));
		// The birth mints a fresh id and writes it into the note's own text
		let id = resource.split('/').nth(1).unwrap();
		assert_eq!(value, &format!("# Hello 4\n\nid: {id}\n"));
		assert_eq!(*base, None, "a create carries no base");
		// The draft's inode became the note's — the fd survives birth
		assert_eq!(w.lookup(ROOT_INO, "hello_4.md").unwrap().ino, ino);
		assert_eq!(w.note_of_file(ino).unwrap().title, "Hello 4");
		assert_eq!(w.note_of_file(ino).unwrap().id, id);
	}

	#[test]
	fn a_create_in_a_derived_dir_rides_the_block_as_a_parent() {
		let mut w = world(&[
			note("aaaaa", "groceries", &[]),
			note("bbbbb", "x", &["aaaaa"]),
		]);
		let dir = w.lookup(ROOT_INO, "groceries").unwrap().ino;
		let ino = w.create(dir, "trip.md", false).unwrap();
		assert_eq!(
			w.read_bytes(ino).unwrap(),
			b"# Trip\n\nparents: aaaaa\n",
			"the seed names the parent the dir implies"
		);
		let actions = w.release(ino).unwrap();
		let Action::Write {
			value, resource, ..
		} = &actions[0]
		else {
			panic!()
		};
		let id = resource.split('/').nth(1).unwrap();
		assert_eq!(value, &format!("# Trip\n\nparents: aaaaa\nid: {id}\n"));
		assert_eq!(
			w.note_of_file(ino).unwrap().parents,
			["aaaaa"],
			"the edge rode the birth"
		);
		assert!(w.lookup(dir, "trip.md").is_some());
	}

	#[test]
	fn an_empty_draft_stays_a_draft_until_line_1_parses() {
		let mut w = world(&[]);
		// `O_CREAT|O_TRUNC`: the editor wants it empty, no seed
		let ino = w.create(ROOT_INO, "draft.md", true).unwrap();
		assert_eq!(
			w.commit(ino).unwrap(),
			vec![],
			"no half-notes ride the journal"
		);
		assert!(
			w.lookup(ROOT_INO, "draft.md").is_some(),
			"still visible here"
		);
		w.write(ino, 0, b"just some text\n").unwrap();
		assert_eq!(w.commit(ino).unwrap(), vec![], "no title, no note");
		w.truncate(ino, 0).unwrap();
		w.write(ino, 0, b"# Draft\n\nnow it counts\n").unwrap();
		let actions = w.commit(ino).unwrap();
		assert_eq!(actions.len(), 1, "line 1 parsed: birth");
		let Action::Write {
			value, resource, ..
		} = &actions[0]
		else {
			panic!()
		};
		let id = resource.split('/').nth(1).unwrap();
		assert_eq!(value, &format!("# Draft\n\nnow it counts\n\nid: {id}\n"));
		assert_eq!(w.note_of_file(ino).unwrap().title, "Draft");
	}

	#[test]
	fn scratch_never_journals_and_the_atomic_save_lands_on_the_inode() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let trip = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		// The dance: write the tmp, fsync, rename over the original
		let tmp = w.create(ROOT_INO, "trip.md.tmp", true).unwrap();
		w.write(tmp, 0, b"# Trip\n\nSaved atomically\n").unwrap();
		assert_eq!(w.commit(tmp).unwrap(), vec![], "scratch never journals");
		assert_eq!(w.release(tmp).unwrap(), vec![]);
		let tmp_ino = w.lookup(ROOT_INO, "trip.md.tmp").unwrap().ino;
		let actions = w
			.rename(ROOT_INO, "trip.md.tmp", ROOT_INO, "trip.md")
			.unwrap();
		let Action::Write {
			resource,
			value,
			base,
		} = &actions[0]
		else {
			panic!()
		};
		assert_eq!(resource, "chunks/aaaaa/value");
		assert_eq!(
			value, "# Trip\n\nSaved atomically\n\nid: aaaaa\n",
			"the door stamps the claim a save went out without"
		);
		assert_eq!(base.as_deref(), Some("77"), "an edit rides its base");
		// As on a real fs: the name adopts the source's inode (the kernel's
		// dentry already points there), and an fd on the old one still
		// means the same note
		assert_eq!(w.lookup(ROOT_INO, "trip.md").unwrap().ino, tmp_ino);
		assert_eq!(w.note_of_file(trip).unwrap().id, "aaaaa");
		assert_eq!(w.note_of_file(tmp_ino).unwrap().id, "aaaaa");
		assert_eq!(
			w.read_bytes(trip).unwrap(),
			b"# Trip\n\nSaved atomically\n\nid: aaaaa\n",
			"the old fd reads the landed save"
		);
		assert!(w.lookup(ROOT_INO, "trip.md.tmp").is_none());
	}

	#[test]
	fn a_rename_is_a_title_edit_and_a_mv_is_a_reparent() {
		let mut w = world(&[
			note("aaaaa", "groceries", &[]),
			note("bbbbb", "trip", &["aaaaa"]),
			note("ccccc", "misc", &[]),
		]);
		let dir = w.lookup(ROOT_INO, "groceries").unwrap().ino;
		// Retitle in place
		let actions = w.rename(dir, "trip.md", dir, "cabin_trip.md").unwrap();
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# Cabin trip\n\nid: bbbbb\nparents: aaaaa\n");
		assert!(w.lookup(dir, "cabin_trip.md").is_some());
		// Reparent to the root: the note becomes parentless
		let actions = w
			.rename(dir, "cabin_trip.md", ROOT_INO, "cabin_trip.md")
			.unwrap();
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# Cabin trip\n\nid: bbbbb\n");
		assert!(w.lookup(ROOT_INO, "cabin_trip.md").is_some());
		// And into another parent
		let misc = w.lookup(ROOT_INO, "misc").map(|e| e.ino);
		assert!(misc.is_none(), "misc has no children yet, so no dir");
		let actions = w
			.rename(ROOT_INO, "cabin_trip.md", ROOT_INO, "cabin_trip.md")
			.unwrap();
		assert!(actions.is_empty() || matches!(&actions[0], Action::Write { .. }));
	}

	#[test]
	fn root_rm_is_the_true_delete_and_dir_rm_drops_the_edge() {
		let mut w = world(&[
			note("aaaaa", "home", &[]),
			note("bbbbb", "work", &[]),
			note("ccccc", "todo", &["aaaaa", "bbbbb"]),
		]);
		let home = w.lookup(ROOT_INO, "home").unwrap().ino;
		// rm home/todo.md: the edge dies, the note lives under work
		let actions = w.unlink(home, "todo.md").unwrap();
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# todo\n\nid: ccccc\nparents: bbbbb\n");
		assert!(w.lookup(home, "todo.md").is_none());
		let work = w.lookup(ROOT_INO, "work").unwrap().ino;
		assert!(w.lookup(work, "todo.md").is_some());
		// rm work/todo.md: last edge — the note surfaces at the root
		w.unlink(work, "todo.md").unwrap();
		assert!(w.lookup(ROOT_INO, "todo.md").is_some(), "orphaned upward");
		// rm at the root: the true delete
		let actions = w.unlink(ROOT_INO, "todo.md").unwrap();
		assert_eq!(actions, vec![Action::Delete { id: "ccccc".into() }]);
		assert!(w.lookup(ROOT_INO, "todo.md").is_none());
		assert!(
			w.lookup(ROOT_INO, "todo.md").is_none(),
			"no grace for the explicitly deleted"
		);
	}

	#[test]
	fn a_wire_retitle_leaves_a_grace_name_resolvable_but_unlisted() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		// The wire retitles it (another device's edit)
		w.tree.upsert(note("aaaaa", "cabin", &[]));
		w.rebuild();
		assert_eq!(
			names(&w, ROOT_INO),
			[".by-id", "cabin.md"],
			"only the truth"
		);
		let grace = w.lookup(ROOT_INO, "trip.md").unwrap();
		assert_eq!(grace.ino, ino, "the editor's next save finds the same note");
		// And the name is reserved: a new "Trip" wears the suffix
		w.tree.upsert(note("ddddd", "trip", &[]));
		w.rebuild();
		assert_eq!(
			names(&w, ROOT_INO),
			[".by-id", "cabin.md", "trip_ddddd.md"],
			"a fresh note can't take a grace name and feed an O_TRUNC"
		);
	}

	#[test]
	fn an_open_file_freezes_its_name_until_last_close() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		// A wire retitle mid-session: the name holds
		w.tree.upsert(note("aaaaa", "cabin", &[]));
		w.rebuild();
		assert_eq!(
			names(&w, ROOT_INO),
			[".by-id", "trip.md"],
			"rename-on-quiescence: not while the editor holds it"
		);
		// Last close: the canonical rename applies, the old name is grace
		w.release(ino).unwrap();
		assert_eq!(names(&w, ROOT_INO), [".by-id", "cabin.md"]);
		assert_eq!(w.lookup(ROOT_INO, "trip.md").unwrap().ino, ino);
	}

	#[test]
	fn a_deleted_parents_dir_lingers_for_its_grace_children() {
		let mut w = world(&[
			note("aaaaa", "groceries", &[]),
			note("bbbbb", "trip", &["aaaaa"]),
		]);
		let dir = w.lookup(ROOT_INO, "groceries").unwrap().ino;
		let child = w.lookup(dir, "trip.md").unwrap().ino;
		// The parent dies remotely; the child is reparented nowhere
		w.tree.remove("aaaaa");
		w.tree.upsert(note("bbbbb", "trip", &[]));
		w.rebuild();
		assert_eq!(names(&w, ROOT_INO), [".by-id", "trip.md"]);
		// The old path still resolves, both components
		let gdir = w.lookup(ROOT_INO, "groceries").unwrap();
		assert_eq!(gdir.ino, dir);
		assert!(gdir.is_dir);
		assert_eq!(w.lookup(dir, "trip.md").unwrap().ino, child);
	}

	#[test]
	fn a_save_after_rm_resurrects_rather_than_drops() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		w.unlink(ROOT_INO, "trip.md").unwrap();
		assert!(w.note_of_file(ino).is_none(), "gone from the tree");
		assert!(w.read_bytes(ino).is_some(), "but the fd keeps reading");
		w.write(ino, 0, b"# Trip\n\nStill here\n").unwrap();
		let actions = w.release(ino).unwrap();
		let Action::Write { value, base, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# Trip\n\nStill here\n\nid: aaaaa\n");
		assert_eq!(*base, None, "a resurrection is a create");
		assert_eq!(
			w.note_of_file(ino).unwrap().id,
			"aaaaa",
			"same id, same note"
		);
	}

	#[test]
	fn the_quota_is_enospc_before_the_buffer() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		w.quota = 8;
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		w.write(ino, 0, b"# Trip\nabc\n").unwrap();
		w.commit(ino).unwrap();
		// The queue now holds more than the quota: new writes are refused
		assert_eq!(w.write(ino, 0, b"x"), Err(libc::ENOSPC));
		// …until the owner acks and the queue drains
		w.clear_dirty(&["aaaaa".into()]);
		assert!(w.write(ino, 0, b"x").is_ok());
	}

	/// A save the outbox refuses never leaves the box, and nothing else
	/// will ever clear its mark: what clears a mark is the edge in the
	/// core's pending list, and a write the core was never handed is never
	/// named there. So the note would be dirty for the life of the mount —
	/// still readable, still counted as waiting, and refusing every one of
	/// the owner's updates. The refusal takes its own marks back off.
	#[test]
	fn a_save_the_queue_refused_stops_claiming_it_is_on_its_way() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		w.write(ino, 0, b"# trip\nmine\n").unwrap();
		let actions = w.commit(ino).unwrap();
		assert!(w.is_dirty("aaaaa"), "a save is ahead of the wire");
		assert!(w.held() > 0, "…and its bytes are against the quota");

		w.never_left(&actions);
		assert!(!w.is_dirty("aaaaa"), "nothing is going to send it");
		assert_eq!(w.held(), 0, "and its bytes are off the quota");
		assert_eq!(
			w.note_of_file(ino).unwrap().value_hash.as_deref(),
			Some("77"),
			"the next save is made against the version the owner really holds"
		);
		// …so the owner's own version lands again, which is what "your save
		// didn't happen" has to mean
		let mut theirs = note("aaaaa", "trip", &[]);
		theirs.value = "# trip\ntheirs\n".into();
		assert!(w.apply_owner_note(theirs));
	}

	/// …but a **birth** keeps its mark. Nothing of it is on the wire, so no
	/// owner update can be blocked by it, and the mark is the one thing
	/// keeping the resync's dead sweep from taking a note the node has
	/// never heard of.
	#[test]
	fn a_birth_the_queue_refused_stays_in_the_tree() {
		let mut w = world(&[]);
		let draft = w.create(ROOT_INO, "trip.md", true).unwrap();
		w.open_file(draft);
		w.write(draft, 0, b"# Trip\n").unwrap();
		let actions = w.commit(draft).unwrap();
		let Some(Action::Write { resource, .. }) = actions.first() else {
			panic!("a parseable line 1 is a birth");
		};
		let id = resource.split('/').nth(1).unwrap().to_string();

		w.never_left(&actions);
		assert!(w.is_dirty(&id), "the sweep must not take it");
		assert!(w.tree.get(&id).is_some(), "and the file is still there");
	}

	/// DACRU-4: the quota meters what's dirty, not only what's committed —
	/// `cp big-file chunks/x.md` used to hold it all in RAM unmetered, and
	/// the refusal is the one every program handles.
	#[test]
	fn dirty_bytes_count_against_the_quota_before_they_commit() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		w.quota = 8;
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		// The first write fills the buffer past the quota; nothing committed
		assert!(w.write(ino, 0, b"# Trip\nabcdefghij\n").is_ok());
		assert_eq!(
			w.write(ino, 20, b"x"),
			Err(libc::ENOSPC),
			"the dirty buffer is metered"
		);
		// A draft is dirty by definition too
		let mut w = world(&[]);
		w.quota = 8;
		let draft = w.create(ROOT_INO, "big.md", true).unwrap();
		assert!(w.write(draft, 0, b"0123456789").is_ok());
		assert_eq!(w.write(draft, 10, b"x"), Err(libc::ENOSPC));
	}

	/// DACRU-4: `truncate -s 1T` and a write at a 1 TiB offset used to
	/// attempt the allocation — abort, the whole process, every draft with
	/// it. A note is text: past the quota is `EFBIG`, and the process lives.
	#[test]
	fn an_absurd_size_is_efbig_not_an_abort() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		assert_eq!(w.truncate(ino, 1 << 40), Err(libc::EFBIG));
		assert_eq!(w.write(ino, 1 << 40, b"x"), Err(libc::EFBIG));
		assert_eq!(
			w.write(ino, u64::MAX, b"x"),
			Err(libc::EFBIG),
			"no overflow"
		);
		// …and the note is untouched by any of it
		assert_eq!(w.read_bytes(ino).unwrap(), b"# trip\n\nid: aaaaa\n");
		assert!(
			w.write(ino, 0, b"# Trip\n").is_ok(),
			"ordinary writes still land"
		);
	}

	#[test]
	fn a_remint_remaps_the_id_and_corrects_the_children() {
		let mut w = world(&[]);
		let p = w.create(ROOT_INO, "parent.md", false).unwrap();
		w.release(p).unwrap();
		let pid = w.note_of_file(p).unwrap().id.clone();
		let dir = w.lookup(ROOT_INO, "parent").map(|e| e.ino);
		assert!(dir.is_none(), "no children yet");
		// A child born under the provisional id
		let c = w.create(ROOT_INO, "child.md", true).unwrap();
		w.write(c, 0, format!("# Child\n\nparents: {pid}\n").as_bytes())
			.unwrap();
		w.release(c).unwrap();
		// The owner had that id: reminted
		let actions = w.remap(&pid, "zzzzz_zzzzz");
		assert_eq!(w.note_of_file(p).unwrap().id, "zzzzz_zzzzz");
		// The note's own text names the new id in the same breath
		let renamed = w.note_of_file(p).unwrap().value.clone();
		assert!(
			renamed.contains("id: zzzzz_zzzzz"),
			"the claim moved with the record: {renamed:?}"
		);
		assert!(!renamed.contains(&format!("id: {pid}")));
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		let child = w.note_of_file(c).unwrap();
		assert_eq!(child.parents, ["zzzzz_zzzzz"]);
		assert_eq!(
			value,
			&format!("# Child\n\nid: {}\nparents: zzzzz_zzzzz\n", child.id)
		);
	}

	#[test]
	fn fnv1a_matches_the_servers_value_hash() {
		for v in ["", "a", "# Notes\nshare: nina r", "café 日記"] {
			assert_eq!(
				fnv1a(v),
				common::utils::fnv1a(v),
				"the twins drifted on {v:?}"
			);
		}
	}

	#[test]
	fn a_second_save_chains_its_base_off_the_first() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		w.write(ino, 0, b"# Trip\nfirst save\n").unwrap();
		let first = w.commit(ino).unwrap();
		w.write(ino, 0, b"# Trip\nsecond save\n").unwrap();
		let second = w.commit(ino).unwrap();
		let (Action::Write { base: b1, .. }, Action::Write { base: b2, .. }) =
			(&first[0], &second[0])
		else {
			panic!()
		};
		assert_eq!(b1.as_deref(), Some("77"), "the server's hash");
		let landed = "# Trip\nfirst save\n\nid: aaaaa\n";
		assert_eq!(
			b2.as_deref(),
			Some(fnv1a(landed).to_string().as_str()),
			"no self-conflict: the second save rides what the first will land as"
		);
	}

	#[test]
	fn a_value_ping_moves_the_base_the_next_save_rides() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		// Another machine saved: its value rode a ping, and the owner now
		// holds that version's hash
		let theirs = "# Trip\nfrom the phone\n\nid: aaaaa\n".to_string();
		assert!(w.apply_owner_value("aaaaa", theirs.clone()));
		assert_eq!(w.tree.get("aaaaa").unwrap().value, theirs);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		w.truncate(ino, 0).unwrap();
		w.write(ino, 0, b"# Trip\nfrom here\n").unwrap();
		let actions = w.commit(ino).unwrap();
		let Action::Write { base, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(
			base.as_deref(),
			Some(fnv1a(&theirs).to_string().as_str()),
			"the save is made against the pinged version, not the one before it"
		);
	}

	#[test]
	fn a_value_ping_never_lands_over_a_dirty_note() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		w.truncate(ino, 0).unwrap();
		w.write(ino, 0, b"# Trip\nmine\n").unwrap();
		w.commit(ino).unwrap();
		assert!(!w.apply_owner_value("aaaaa", "# Trip\ntheirs\n".into()));
		let n = w.tree.get("aaaaa").unwrap();
		assert_eq!(
			n.value, "# Trip\nmine\n\nid: aaaaa\n",
			"a dirty note's truth is here"
		);
		assert_eq!(
			n.value_hash.as_deref(),
			Some(fnv1a("# Trip\nmine\n\nid: aaaaa\n").to_string().as_str()),
			"and so is the base its next save chains off"
		);
	}

	#[test]
	fn mkdir_is_never_how_children_are_made() {
		// (mkdir itself answers EPERM in fs.rs; here: the namespace agrees)
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		assert_eq!(
			w.create(BY_ID_INO, "x.md", false),
			Err(libc::EPERM),
			".by-id takes no births"
		);
	}

	// ── the claim: believed once, enforced always (docs/notes.md) ───────

	/// A copy back in is *the same note*: a file arriving with a free `id:`
	/// is born as it, and its bytes leave exactly as they came — no fresh id
	/// stamped over the human's line.
	#[test]
	fn a_birth_believes_a_free_claim() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.create(ROOT_INO, "copied.md", true).unwrap();
		w.write(ino, 0, b"# Copied\n\nid: zzzzz_zzzzz\n").unwrap();
		let actions = w.release(ino).unwrap();
		let Action::Write {
			resource,
			value,
			base,
		} = &actions[0]
		else {
			panic!("a birth is a write")
		};
		assert_eq!(
			resource, "chunks/zzzzz_zzzzz/value",
			"born as the claim says"
		);
		assert_eq!(value, "# Copied\n\nid: zzzzz_zzzzz\n", "as it came");
		assert_eq!(*base, None, "a birth is still a create");
		// The draft's inode is the note's, so the fd survives the adoption too
		assert_eq!(w.lookup(ROOT_INO, "copied.md").unwrap().ino, ino);
		assert_eq!(w.note_of_file(ino).unwrap().id, "zzzzz_zzzzz");
		assert_eq!(names(&w, BY_ID_INO), ["aaaaa.md", "zzzzz_zzzzz.md"]);
	}

	/// A line that is no id at all is not a claim: the door mints fresh, as
	/// ever, and writes its own line over what was there.
	#[test]
	fn a_claim_that_is_no_id_is_not_believed() {
		let mut w = world(&[]);
		let ino = w.create(ROOT_INO, "trip.md", true).unwrap();
		w.write(ino, 0, b"# Trip\n\nid: hello\n").unwrap();
		let actions = w.release(ino).unwrap();
		let Action::Write {
			resource, value, ..
		} = &actions[0]
		else {
			panic!("a birth is a write")
		};
		let id = resource.split('/').nth(1).unwrap();
		assert_ne!(id, "hello", "ids are proquints");
		assert!(note::is_proquint(id));
		assert_eq!(value, &format!("# Trip\n\nid: {id}\n"));
	}

	/// Taken, and byte-identical modulo the parent edge the destination
	/// directory implies ([`note::add_parent`] is idempotent): no note is
	/// born, nothing is dropped — the path simply *is* that note, and the fd
	/// the kernel holds reads it.
	#[test]
	fn a_birth_of_bytes_the_note_already_has_is_no_birth() {
		let mut w = world(&[
			note("aaaaa", "groceries", &[]),
			note("bbbbb", "trip", &["aaaaa"]),
		]);
		let dir = w.lookup(ROOT_INO, "groceries").unwrap().ino;
		// The copy lacks the edge the dir implies — the same note all the same
		let ino = w.create(dir, "trip_again.md", true).unwrap();
		w.write(ino, 0, b"# trip\n\nid: bbbbb\n").unwrap();
		assert_eq!(w.release(ino).unwrap(), vec![], "no note, and nothing sent");
		assert_eq!(w.tree.len(), 2, "no third note");
		assert_eq!(
			w.lookup(dir, "trip.md").unwrap().ino,
			ino,
			"the path is the note"
		);
		// The name it arrived under still resolves to the same note — a
		// leftover name, like any the wire moves out from under an editor
		assert_eq!(w.lookup(dir, "trip_again.md").unwrap().ino, ino);
		assert_eq!(
			w.read_bytes(ino).unwrap(),
			b"# trip\n\nid: bbbbb\nparents: aaaaa\n",
			"the note's own bytes, not the copy's"
		);

		// …and the same without the difference at all: still no note
		let again = w.create(dir, "trip_third.md", true).unwrap();
		w.write(again, 0, b"# trip\n\nid: bbbbb\nparents: aaaaa\n")
			.unwrap();
		assert_eq!(w.release(again).unwrap(), vec![]);
		assert_eq!(w.tree.len(), 2);
		assert_eq!(w.lookup(dir, "trip.md").unwrap().ino, again);
	}

	/// Taken, and different: this is a *save* of that note — the ordinary
	/// value edit, riding the note's own base, which is what the owner's
	/// conflict rule sits behind. Never a new note wearing the same
	/// contents (an alias), and never a write outside the machinery that
	/// keeps both versions.
	#[test]
	fn a_birth_of_different_bytes_is_a_save_of_the_note() {
		let mut w = world(&[
			note("aaaaa", "groceries", &[]),
			note("bbbbb", "trip", &["aaaaa"]),
		]);
		let dir = w.lookup(ROOT_INO, "groceries").unwrap().ino;
		let ino = w.create(dir, "copy.md", true).unwrap();
		w.write(ino, 0, b"# Trip\n\nEdits from the laptop\n\nid: bbbbb\n")
			.unwrap();
		let actions = w.release(ino).unwrap();
		let Action::Write {
			resource,
			value,
			base,
		} = &actions[0]
		else {
			panic!("a taken claim is a save")
		};
		assert_eq!(resource, "chunks/bbbbb/value", "the note the claim names");
		assert_eq!(base.as_deref(), Some("77"), "riding the note's own base");
		assert_eq!(
			value,
			"# Trip\n\nEdits from the laptop\n\nid: bbbbb\nparents: aaaaa\n"
		);
		assert!(w.is_dirty("bbbbb"), "it is a save, and it is on its way");
		assert_eq!(w.tree.len(), 2, "no third note");
		assert_eq!(w.note_of_file(ino).unwrap().id, "bbbbb");
	}

	/// The door owns the claim line on the way out, the way it owns the name:
	/// a save that dropped it gets it back, and one whose id line is garbage
	/// is written over.
	#[test]
	fn a_save_without_a_claim_is_stamped_with_the_notes_id() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		w.truncate(ino, 0).unwrap();
		w.write(ino, 0, b"# Trip\n\nno claim here\n").unwrap();
		let actions = w.commit(ino).unwrap();
		let Action::Write { value, .. } = &actions[0] else {
			panic!("a save is a write")
		};
		assert_eq!(value, "# Trip\n\nno claim here\n\nid: aaaaa\n");
		assert_eq!(w.note_of_file(ino).unwrap().value, *value);

		// A line that is no id is no claim either: overwritten, not obeyed
		w.truncate(ino, 0).unwrap();
		w.write(ino, 0, b"# Trip\n\nid: hello\n").unwrap();
		let actions = w.commit(ino).unwrap();
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# Trip\n\nid: aaaaa\n");
	}

	/// A save claiming a *different* id is the alias attempt the format
	/// refuses: `EPERM` at the save, the sentence in the log, nothing sent,
	/// and the bytes never rewritten to match.
	#[test]
	fn a_save_claiming_another_id_is_refused_and_nothing_moves() {
		let mut w = world(&[note("aaaaa", "trip", &[]), note("bbbbb", "cabin", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		w.truncate(ino, 0).unwrap();
		w.write(ino, 0, b"# Trip\n\nan alias attempt\n\nid: bbbbb\n")
			.unwrap();
		assert_eq!(w.commit(ino), Err(libc::EPERM), "refused at the save");
		assert_eq!(
			w.note_of_file(ino).unwrap().value,
			"# trip\n\nid: aaaaa\n",
			"never sent, never silently rewritten"
		);
		assert!(!w.is_dirty("aaaaa"), "and nothing is queued");
		assert_eq!(w.release(ino), Err(libc::EPERM), "the close says so too");

		// The atomic save's door refuses before anything moves: the scratch
		// stays where it was, and the note keeps its identity
		let tmp = w.create(ROOT_INO, "trip.md.tmp", true).unwrap();
		w.write(tmp, 0, b"# Trip\n\nstolen\n\nid: bbbbb\n").unwrap();
		assert_eq!(
			w.rename(ROOT_INO, "trip.md.tmp", ROOT_INO, "trip.md"),
			Err(libc::EPERM)
		);
		assert!(w.lookup(ROOT_INO, "trip.md.tmp").is_some(), "still the tmp");
		let landed = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		assert_eq!(w.note_of_file(landed).unwrap().id, "aaaaa");
		assert_eq!(
			w.note_of_file(landed).unwrap().value,
			"# trip\n\nid: aaaaa\n"
		);
	}

	// ── D7: the chunks room speaks UTF-8 ───────────────────────────────

	/// DACRU-7: a multi-byte char may straddle two `write()`s — the first
	/// leaves it half-written at the end, the next finishes it — and the
	/// note commits it intact. No U+FFFD, ever.
	#[test]
	fn a_char_split_across_two_writes_lands_whole() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		w.truncate(ino, 0).unwrap();
		// "€" is E2 82 AC: cut after its second byte
		let text = "# Trip\n€ 3\n".as_bytes();
		let cut = "# Trip\n".len() + 2;
		assert_eq!(
			w.write(ino, 0, &text[..cut]),
			Ok(cut as u32),
			"a char half-written at the end may still be finished"
		);
		assert_eq!(
			w.write(ino, cut as u64, &text[cut..]),
			Ok((text.len() - cut) as u32)
		);
		let actions = w.commit(ino).unwrap();
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# Trip\n€ 3\n\nid: aaaaa\n", "intact and named");
		assert_eq!(
			w.tree.get("aaaaa").unwrap().value,
			"# Trip\n€ 3\n\nid: aaaaa\n"
		);
	}

	/// DACRU-7: bytes that can never become text — a lone continuation
	/// byte, an impossible lead, a lead followed by anything but a
	/// continuation — answer `EINVAL` at the `write()`, and the note stands.
	#[test]
	fn bytes_that_can_never_be_text_answer_einval_and_the_note_stands() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		for bad in [&[0x80u8][..], &[0xFF], &[0xC3, b'x'], &[0xE2, 0x82, b'x']] {
			assert_eq!(w.write(ino, 7, bad), Err(libc::EINVAL), "{bad:02x?}");
		}
		assert_eq!(
			w.read_bytes(ino).unwrap(),
			b"# trip\n\nid: aaaaa\n",
			"unchanged"
		);
		assert_eq!(w.commit(ino).unwrap(), vec![], "nothing rode");
		assert_eq!(w.tree.get("aaaaa").unwrap().value, "# trip\n\nid: aaaaa\n");
	}

	/// DACRU-7: `cp photo.jpg chunks/photo.md` — the whole `write()` that
	/// carries the first byte no text has is refused, not a prefix of it,
	/// so the draft stays empty and nothing is born. Binaries don't belong
	/// among the notes; failing early and honestly is the feature.
	#[test]
	fn a_binary_copied_into_chunks_fails_at_the_first_bad_write_and_births_nothing() {
		let mut w = world(&[]);
		// cp: open(O_CREAT|O_TRUNC), write in blocks, close
		let ino = w.create(ROOT_INO, "photo.md", true).unwrap();
		w.open_file(ino);
		// ASCII for a while (a header), then bytes no text has
		let mut block = b"\x7fELF\x02\x01\x01\x00\x00\x00\x00\x00\x03\x00\x3e\x00".to_vec();
		block.extend_from_slice(&[0xf0, 0x9e, 0x40, 0x00, 0x00, 0x00]);
		assert_eq!(w.write(ino, 0, &block), Err(libc::EINVAL));
		assert_eq!(w.read_bytes(ino).unwrap(), b"", "none of the block landed");
		assert_eq!(w.release(ino).unwrap(), vec![], "nothing to birth");
		assert!(w.tree.ids().next().is_none(), "no note");
		// cp leaves its destination behind: an empty draft, never a note
		assert!(w.note_of_file(ino).is_none());
		assert!(w.lookup(ROOT_INO, "photo.md").is_some());
	}

	/// DACRU-7: writes land at any offset, so the merged buffer is what's
	/// judged — the bytes before and after the write count, not just the
	/// write's own.
	#[test]
	fn an_overwrite_that_splits_a_char_is_judged_on_the_merged_buffer() {
		let mut w = world(&[note("aaaaa", "café", &[])]);
		// "# café\n": the é is C3 A9 at 5..7
		let ino = w.lookup(BY_ID_INO, "aaaaa.md").unwrap().ino;
		w.open_file(ino);
		assert_eq!(
			w.write(ino, 6, b"x"),
			Err(libc::EINVAL),
			"the byte before the write is left with no continuation"
		);
		assert_eq!(
			w.write(ino, 5, b"e"),
			Err(libc::EINVAL),
			"the byte after the write is a continuation with no lead"
		);
		assert_eq!(
			w.write(ino, 6, "é".as_bytes()),
			Err(libc::EINVAL),
			"C3 C3 A9: a lead followed by a lead"
		);
		assert_eq!(
			w.read_bytes(ino).unwrap(),
			"# café\n\nid: aaaaa\n".as_bytes(),
			"unchanged"
		);
		// A whole char over a whole char is text
		assert_eq!(w.write(ino, 5, "ö".as_bytes()), Ok(2));
		let actions = w.commit(ino).unwrap();
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# cafö\n\nid: aaaaa\n");
	}

	/// DACRU-7: growth pads with NULs — text, unless a char half-written at
	/// the end sits before them, which the padding would cut off for good.
	/// `truncate` and a write past the end are the same splice.
	#[test]
	fn a_gap_after_a_half_written_char_cant_be_padded_over() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		w.truncate(ino, 0).unwrap();
		w.write(ino, 0, b"# trip\n").unwrap();
		let euro = "€".as_bytes();
		assert_eq!(w.write(ino, 7, &euro[..2]), Ok(2), "half a €, at the end");
		assert_eq!(w.truncate(ino, 20), Err(libc::EINVAL));
		assert_eq!(w.write(ino, 12, b"x"), Err(libc::EINVAL));
		assert_eq!(w.read_bytes(ino).unwrap().len(), 9, "unchanged");
		assert_eq!(w.write(ino, 9, &euro[2..]), Ok(1), "…until it's finished");
		assert!(w.truncate(ino, 20).is_ok());
		assert!(w.write(ino, 24, b"x").is_ok());
	}

	/// DACRU-7: the save takes the text it has. A char still half-written
	/// at an fsync isn't text yet: it doesn't ride (no U+FFFD), and it
	/// waits in the buffer for the write that finishes it — over a note and
	/// over a draft alike, so the fd's next write lands where it expects.
	#[test]
	fn a_save_takes_the_text_it_has_and_a_half_written_char_waits_for_its_end() {
		let text = "# Trip\n€\n".as_bytes();
		let cut = "# Trip\n".len() + 2;
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		w.truncate(ino, 0).unwrap();
		w.write(ino, 0, &text[..cut]).unwrap();
		// fsync, mid-char
		let actions = w.commit(ino).unwrap();
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(
			value, "# Trip\n\nid: aaaaa\n",
			"the text so far, and the claim the door put back"
		);
		assert_eq!(w.read_bytes(ino).unwrap(), &text[..cut], "the bytes wait");
		w.write(ino, cut as u64, &text[cut..]).unwrap();
		let actions = w.release(ino).unwrap();
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# Trip\n€\n\nid: aaaaa\n");

		// A draft: the birth takes the text, the fd finishes the char after
		let mut w = world(&[]);
		let ino = w.create(ROOT_INO, "euro.md", true).unwrap();
		w.open_file(ino);
		w.write(ino, 0, &text[..cut]).unwrap();
		let actions = w.commit(ino).unwrap();
		let Action::Write {
			value, resource, ..
		} = &actions[0]
		else {
			panic!("line 1 parsed: birth")
		};
		let id = resource.split('/').nth(1).unwrap();
		assert_eq!(value, &format!("# Trip\n\nid: {id}\n"));
		assert_eq!(w.read_bytes(ino).unwrap(), &text[..cut], "the bytes wait");
		assert_eq!(
			w.write(ino, cut as u64, &text[cut..]),
			Ok((text.len() - cut) as u32)
		);
		let actions = w.release(ino).unwrap();
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, &format!("# Trip\n€\n\nid: {id}\n"));
		assert_eq!(
			w.note_of_file(ino).unwrap().value,
			format!("# Trip\n€\n\nid: {id}\n")
		);
	}

	// ── R9: the syncer's window ────────────────────────────────────────

	/// R9: `refresh` looked at `is_dirty`, made **two awaited round trips**,
	/// and upserted what came back. A save committed inside that window got
	/// its note replaced with the owner's older version — and the *next* save
	/// then rode the restored older hash as its base, which the owner answers
	/// by keeping both: a conflict fork out of nothing.
	///
	/// The interleave, driven for real: the syncer thread looks (nothing is
	/// dirty), its asks go out, the save lands, and only then does the answer
	/// come back.
	#[test]
	fn a_save_committed_mid_refresh_isnt_clobbered_by_the_answer() {
		use std::sync::mpsc::sync_channel;

		let w = Arc::new(Mutex::new(world(&[note("aaaaa", "trip", &[])])));
		let ino = w.lock().unwrap().lookup(ROOT_INO, "trip.md").unwrap().ino;
		let (asked, hear_asked) = sync_channel::<()>(0);
		let (saved, hear_saved) = sync_channel::<()>(0);

		let syncer = {
			let w = Arc::clone(&w);
			std::thread::spawn(move || {
				// The look R9 trusted for the rest of the round trip
				assert!(!w.lock().unwrap().is_dirty("aaaaa"));
				asked.send(()).unwrap();
				// …the two round trips, with the save landing inside them
				hear_saved.recv().unwrap();
				let mut older = note("aaaaa", "trip", &[]);
				older.value = "# trip\n\nthe owner's older text\n".into();
				w.lock().unwrap().apply_owner_note(older)
			})
		};

		hear_asked.recv().unwrap();
		let mine = "# trip\n\nthe save that raced it\n\nid: aaaaa\n";
		{
			let mut w = w.lock().unwrap();
			w.open_file(ino);
			w.write(ino, 0, mine.as_bytes()).unwrap();
			assert_eq!(w.commit(ino).unwrap().len(), 1, "the save is queued");
		}
		saved.send(()).unwrap();
		assert!(!syncer.join().unwrap(), "the answer it raced must not land");

		let w = w.lock().unwrap();
		let note = w.note_of_file(ino).unwrap();
		assert_eq!(note.value, mine, "the save stands");
		assert_eq!(
			note.value_hash.as_deref(),
			Some(fnv1a(mine).to_string().as_str()),
			"and the next save's base is its own hash, not a restored older one"
		);
	}

	/// The other half of the same promise: an owner view *does* land once the
	/// save has been answered for.
	#[test]
	fn an_owner_view_lands_the_moment_nothing_local_is_ahead() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.write(ino, 0, b"# trip\n\nmine\n").unwrap();
		w.commit(ino).unwrap();

		let mut theirs = note("aaaaa", "cabin", &[]);
		theirs.value = "# cabin\n\ntheirs\n\nid: aaaaa\n".into();
		assert!(!w.apply_owner_note(theirs.clone()), "not while it's dirty");
		w.clear_dirty(&["aaaaa".to_string()]);
		assert!(w.apply_owner_note(theirs), "the owner answered");
		w.rebuild();
		assert_eq!(names(&w, ROOT_INO), [".by-id", "cabin.md"]);
		assert_eq!(
			w.note_of_file(ino).unwrap().value,
			"# cabin\n\ntheirs\n\nid: aaaaa\n"
		);
	}

	// ── the low findings, pinned ───────────────────────────────────────

	/// `rmdir` on a grace dir looked only at the listing — and a grace dir
	/// isn't listed, so it always read "empty" and left its grace children
	/// resolvable through a directory the kernel had been told was gone.
	#[test]
	fn rmdir_sees_the_grace_children_a_listing_doesnt_show() {
		let mut w = world(&[
			note("aaaaa", "groceries", &[]),
			note("bbbbb", "trip", &["aaaaa"]),
		]);
		let dir = w.lookup(ROOT_INO, "groceries").unwrap().ino;
		// The parent dies remotely; the child is reparented nowhere
		w.tree.remove("aaaaa");
		w.tree.upsert(note("bbbbb", "trip", &[]));
		w.rebuild();
		assert!(w.lookup(dir, "trip.md").is_some(), "still inside");
		assert_eq!(
			w.rmdir(ROOT_INO, "groceries"),
			Err(libc::ENOTEMPTY),
			"something in it still resolves"
		);
		// Empty it the way a program would, and it goes
		w.unlink(dir, "trip.md").unwrap();
		assert!(w.lookup(dir, "trip.md").is_none());
		assert_eq!(w.rmdir(ROOT_INO, "groceries"), Ok(()));
		assert!(w.lookup(ROOT_INO, "groceries").is_none());
	}

	/// A note id the format can't name — a hostile or broken node answer — used
	/// to take the mount down: the parented value stopped parsing and the
	/// birth's `expect` fired on the FUSE thread, which strands the kernel's
	/// mount. The draft is born parentless now.
	#[test]
	fn a_birth_under_an_id_the_format_cant_name_still_births() {
		let mut w = World::new();
		w.tree.upsert(note("not a proquint!", "hostile", &[]));
		w.tree.upsert(note("bbbbb", "kid", &["not a proquint!"]));
		w.rebuild();
		let dir = w.lookup(ROOT_INO, "hostile").unwrap();
		assert!(dir.is_dir);

		let ino = w.create(dir.ino, "hello.md", false).unwrap();
		w.write(ino, 0, b"# Hello\n").unwrap();
		let actions = w.commit(ino).unwrap();
		assert_eq!(actions.len(), 1, "it was born, not panicked over");
		let Action::Write {
			value, resource, ..
		} = &actions[0]
		else {
			panic!("a birth is a write")
		};
		let id = resource.split('/').nth(1).unwrap();
		assert_eq!(
			value,
			&format!("# Hello\n\nid: {id}\n"),
			"no unnameable parent rode the block"
		);
		assert!(
			names(&w, ROOT_INO).contains(&"hello.md"),
			"and it surfaces at the root instead"
		);
	}

	/// D7's one uncovered splice: a **shrink** never asks `stays_text` —
	/// `O_TRUNC` over a full queue must still open — so it is the one that
	/// can cut a char in half. That leaves exactly the state the invariant
	/// allows: the save takes the text before it, and the write that finishes
	/// the char lands it whole.
	#[test]
	fn a_shrink_that_cuts_a_char_in_half_still_saves() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		w.truncate(ino, 0).unwrap();
		let whole = "# trip\n\né".as_bytes();
		w.write(ino, 0, whole).unwrap();
		// One byte off the end: é is two bytes, so this halves it
		w.truncate(ino, whole.len() as u64 - 1).unwrap();
		assert_eq!(w.read_bytes(ino).unwrap(), &whole[..whole.len() - 1]);

		let actions = w.commit(ino).unwrap();
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(
			value, "# trip\n\nid: aaaaa\n",
			"the text before the half-written char"
		);
		// …and the write that finishes it is let through
		assert_eq!(
			w.write(ino, whole.len() as u64 - 1, &whole[whole.len() - 1..]),
			Ok(1)
		);
		let actions = w.commit(ino).unwrap();
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# trip\n\né\n\nid: aaaaa\n");
	}

	// ── P1: the incremental rebuild against the full one ───────────────

	/// Every note this device holds a draft or scratch file for
	fn locals_dump(w: &World) -> Vec<String> {
		let mut out: Vec<String> = w
			.locals
			.values()
			.map(|l| format!("{:?} {} {} {}", l.dir, l.name, l.ino, l.data.len()))
			.collect();
		out.sort();
		out
	}

	/// The whole projection, canonically — what a rebuild is *for*. Grace
	/// `expires` is left out: the two worlds ask the clock a moment apart.
	fn projection(w: &World) -> String {
		let mut out = String::new();
		let mut dirs: Vec<u64> = w.dirs.keys().copied().collect();
		dirs.sort();
		for ino in dirs {
			let l = &w.dirs[&ino];
			out += &format!("dir {ino}\n");
			for e in &l.rows {
				out += &format!("  {} {} {}\n", e.name, e.ino, e.is_dir);
			}
			// The name map and the rows are the same listing, twice
			assert_eq!(l.by_name.len(), l.rows.len(), "dir {ino}: rows vs by_name");
			for e in &l.rows {
				assert_eq!(l.get(&e.name), Some(e), "dir {ino}: {} by name", e.name);
			}
		}
		let mut links: Vec<(u64, u32)> = w.nlink.iter().map(|(k, v)| (*k, *v)).collect();
		links.sort();
		out += &format!("nlink {links:?}\n");
		let mut dir_note: Vec<(u64, &Id)> = w.dir_note.iter().map(|(k, v)| (*k, v)).collect();
		dir_note.sort();
		out += &format!("dir_note {dir_note:?}\n");
		let mut grace: Vec<String> = w
			.grace
			.iter()
			.map(|((d, n), g)| format!("{d:?}/{n} -> {} {} {}", g.id, g.ino, g.is_dir))
			.collect();
		grace.sort();
		out += &format!("grace {grace:?}\n");
		let mut gdirs: Vec<u64> = w.grace_dirs.iter().copied().collect();
		gdirs.sort();
		out += &format!("grace_dirs {gdirs:?}\n");
		let mut stems: Vec<String> = w
			.last_stems
			.iter()
			.map(|((d, id), s)| format!("{d:?}/{id} -> {s}"))
			.collect();
		stems.sort();
		out += &format!("last_stems {stems:?}\n");
		let mut inos: Vec<(&Id, (u64, u64))> = w.inos.iter().map(|(k, v)| (k, *v)).collect();
		inos.sort();
		out += &format!("inos {inos:?}\nnext_ino {}\n", w.next_ino);
		out += &format!("locals {:?}\n", locals_dump(w));
		let mut dirty: Vec<&Id> = w.dirty.iter().collect();
		dirty.sort();
		out += &format!("dirty {dirty:?}\n");
		out
	}

	/// A world that recomputes every listing on every rebuild — the shape
	/// before P1, and the oracle for the shape after it.
	fn oracle_world() -> World {
		let mut w = World::new();
		w.oracle = true;
		w
	}

	/// P1: `rebuild` recomputes only the listings a change can have moved.
	/// The bug that would live here is a listing left stale — invisible until
	/// somebody's file is missing — so the incremental rebuild is judged
	/// against the full one it replaced, op for op, over a few thousand
	/// random ops. Seeded, so a failure reproduces. Every step is also
	/// rebuilt a second time with nothing between, and neither world may
	/// move: a rebuild is a fixed point, and the two must agree on that too.
	#[test]
	fn the_incremental_rebuild_lands_where_the_full_one_does() {
		let ids = ["aaaaa", "bbbbb", "ccccc", "ddddd", "eeeee"];
		let refs = ["trip", "trip", "groceries", "", "cabin"];
		let mut fast = World::new();
		let mut whole = oracle_world();
		let mut seed: u64 = 0x1234_5678_9abc_def0;
		let mut next = || {
			seed ^= seed << 13;
			seed ^= seed >> 7;
			seed ^= seed << 17;
			seed
		};
		let mut done = 0;
		// What each step did, so a failure names the sequence that caused it
		let mut log: Vec<String> = Vec::new();
		for step in 0..3000u32 {
			let pick = (next() % ids.len() as u64) as usize;
			let id = ids[pick];
			match next() % 13 {
				// A note arrives (or is retitled, or reparented) on the wire
				0..=3 => {
					let bits = next();
					let parents: Vec<&str> = ids
						.iter()
						.enumerate()
						.filter(|(i, _)| *i != pick && bits >> i & 1 == 1)
						.map(|(_, p)| *p)
						.collect();
					let r#ref = refs[(next() % refs.len() as u64) as usize];
					let mut n = note(id, r#ref, &parents);
					n.created = next() % 3;
					log.push(format!(
						"{step} upsert {id} ref={:?} parents={parents:?} created={}",
						n.r#ref, n.created
					));
					fast.tree.upsert(n.clone());
					whole.tree.upsert(n);
				},
				// …or leaves it
				4 => {
					log.push(format!("{step} remove {id}"));
					fast.tree.remove(id);
					whole.tree.remove(id);
				},
				// A ping that changes nothing at all
				5 => {},
				// A draft or a scratch file appears somewhere
				6 | 7 => {
					let mut dirs: Vec<u64> = fast.dirs.keys().copied().collect();
					// Sorted: a map's walk order is seeded per map, and this run
					// has to be the same run every time
					dirs.sort();
					let at = dirs[(next() % dirs.len() as u64) as usize];
					let name = match next() % 3 {
						0 => format!("draft{}.md", next() % 3),
						1 => format!(".swp{}", next() % 3),
						_ => format!("{}.md.tmp", refs[pick]),
					};
					let trunc = next() % 2 == 0;
					log.push(format!("{step} create {at}/{name} trunc={trunc}"));
					let a = fast.create(at, &name, trunc);
					let b = whole.create(at, &name, trunc);
					assert_eq!(a.is_ok(), b.is_ok(), "create, step {step}");
				},
				// A name goes away by hand
				8 => {
					let mut dirs: Vec<u64> = fast.dirs.keys().copied().collect();
					// Sorted: a map's walk order is seeded per map, and this run
					// has to be the same run every time
					dirs.sort();
					let at = dirs[(next() % dirs.len() as u64) as usize];
					let rows: Vec<String> = fast
						.entries(at)
						.unwrap_or_default()
						.iter()
						.map(|e| e.name.clone())
						.collect();
					if let Some(name) = rows.get((next() % rows.len().max(1) as u64) as usize) {
						log.push(format!("{step} unlink {at}/{name}"));
						let a = fast.unlink(at, name);
						let b = whole.unlink(at, name);
						assert_eq!(a.is_ok(), b.is_ok(), "unlink {name}, step {step}");
					}
				},
				// A file is opened, written, saved, closed
				9 | 10 => {
					let Some(e) = fast.lookup(ROOT_INO, ".by-id") else {
						continue;
					};
					let rows: Vec<u64> = fast
						.entries(e.ino)
						.unwrap_or_default()
						.iter()
						.map(|e| e.ino)
						.collect();
					if rows.is_empty() {
						continue;
					}
					let ino = rows[(next() % rows.len() as u64) as usize];
					log.push(format!("{step} save ino={ino}"));
					fast.open_file(ino);
					whole.open_file(ino);
					let text = format!("# {} \n\nstep {step}\n", refs[pick]);
					let a = fast.write(ino, 0, text.as_bytes());
					let b = whole.write(ino, 0, text.as_bytes());
					assert_eq!(a, b, "write, step {step}");
					assert_eq!(
						fast.commit(ino).unwrap().len(),
						whole.commit(ino).unwrap().len(),
						"commit, step {step}"
					);
					fast.release(ino).unwrap();
					whole.release(ino).unwrap();
				},
				// A file is renamed (a title edit) or moved (a reparent)
				11 => {
					let mut dirs: Vec<u64> = fast.dirs.keys().copied().collect();
					// Sorted: a map's walk order is seeded per map, and this run
					// has to be the same run every time
					dirs.sort();
					let from = dirs[(next() % dirs.len() as u64) as usize];
					let to = dirs[(next() % dirs.len() as u64) as usize];
					// Note files only: a draft renamed onto a fresh `.md` births,
					// and a birth mints a *random* id, which the two worlds would
					// draw differently. Births have their own tests.
					let rows: Vec<String> = fast
						.entries(from)
						.unwrap_or_default()
						.iter()
						.filter(|e| !e.is_dir && fast.note_of_file(e.ino).is_some())
						.map(|e| e.name.clone())
						.collect();
					if let Some(name) = rows.get((next() % rows.len().max(1) as u64) as usize) {
						let newname = format!("{}.md", refs[(next() % refs.len() as u64) as usize]);
						log.push(format!("{step} rename {from}/{name} -> {to}/{newname}"));
						let a = fast.rename(from, name, to, &newname);
						let b = whole.rename(from, name, to, &newname);
						assert_eq!(a.is_ok(), b.is_ok(), "rename {name}, step {step}");
					}
				},
				// The owner answered
				_ => {
					log.push(format!("{step} cleared {id}"));
					fast.clear_dirty(&[id.to_string()]);
					whole.clear_dirty(&[id.to_string()]);
				},
			}
			fast.rebuild();
			whole.rebuild();
			done += 1;
			let (a, b) = (projection(&fast), projection(&whole));
			// And P1's own fixed point, checked the same way: a rebuild with
			// nothing to rebuild must move neither world — the residual this
			// closed flipped a stem here on every other rebuild, on both
			// sides at once
			fast.rebuild();
			whole.rebuild();
			assert_eq!(
				projection(&fast),
				a,
				"step {step}: a quiet rebuild moved the incremental world"
			);
			assert_eq!(
				projection(&whole),
				b,
				"step {step}: a quiet rebuild moved the oracle"
			);
			if a != b {
				let tail: Vec<&String> = log.iter().rev().take(10).collect();
				for (line, (x, y)) in a.lines().zip(b.lines()).enumerate() {
					assert_eq!(
						x, y,
						"line {line} at step {step}, last ops (newest first): {tail:#?}"
					);
				}
				panic!(
					"step {step}: {} lines vs {}, last ops: {tail:#?}",
					a.lines().count(),
					b.lines().count()
				);
			}
		}
		assert!(done > 2900, "only {done} steps compared");
		assert!(log.len() > 2000, "only {} ops ran", log.len());
		assert!(fast.tree.len() >= 1, "the run left a tree to compare");
	}

	/// The one stale-listing shape P1's equivalence sweep actually found
	/// (2026-09-23): `diff_into_grace` writes the grace table *after*
	/// `project` read it, so a rebuild could reserve a stem a listing had
	/// already handed out, or hand one out it had just reserved — and
	/// nothing restirred the dir, so the stale row sat until somebody's
	/// file was missing. Five ops reproduce it, driven through both worlds
	/// by hand:
	///
	/// `ddddd` sits at `eeeee`'s `trip`, with `bbbbb` arrived beside it as
	/// `trip_bbbbb`; then `ddddd` is retitled `groceries` and leaves the
	/// dir. That rebuild's projection is built off the grace table as it
	/// stood, and the diff that follows graces `trip` back to `ddddd` — so
	/// the world must land where the full rebuild does: `bbbbb` wears
	/// `trip_bbbbb`, and `trip` stays resolvable for whoever held `ddddd`
	/// open.
	///
	/// The fix that closed the red was a stale mark, and it left a residual:
	/// the correction landed on the *next* rebuild, and that rebuild diffed
	/// against the half-settled listing — so a quiet rebuild flipped one
	/// stem (`trip.md`/`trip_bbbbb.md`), on both sides, forever.
	/// [`World::settle_dir`] now projects until the listing stops moving, so
	/// the retitle's own rebuild publishes the settled listing and the quiet
	/// rebuilds below have nothing to do.
	#[test]
	fn a_grace_that_moves_restales_the_listing_it_reserved() {
		let mut fast = World::new();
		let mut whole = oracle_world();
		let step = |fast: &mut World, whole: &mut World, n: Note| {
			fast.tree.upsert(n.clone());
			whole.tree.upsert(n.clone());
			fast.rebuild();
			whole.rebuild();
			assert_eq!(
				projection(fast),
				projection(whole),
				"incremental vs full after {}",
				n.id
			);
		};
		let at = |id: &str, r#ref: &str, parents: &[&str], created: u64| {
			let mut n = note(id, r#ref, parents);
			n.created = created;
			n
		};
		step(&mut fast, &mut whole, at("eeeee", "cabin", &[], 1));
		step(
			&mut fast,
			&mut whole,
			at("ddddd", "trip", &["aaaaa", "eeeee"], 2),
		);
		step(
			&mut fast,
			&mut whole,
			at("bbbbb", "trip", &["aaaaa", "ccccc", "ddddd", "eeeee"], 1),
		);
		// The retitle that drops `trip` out of the child dir and the arrival
		// that claims it are one rebuild apart: the diff of the first is what
		// the second's projection was missing
		step(
			&mut fast,
			&mut whole,
			at("ddddd", "groceries", &["aaaaa"], 0),
		);
		fast.clear_dirty(&["aaaaa".to_string()]);
		whole.clear_dirty(&["aaaaa".to_string()]);
		fast.rebuild();
		whole.rebuild();
		assert_eq!(projection(&fast), projection(&whole), "after the clear");

		// The person-visible shape: the reserved stem is not handed out
		// twice, and the name an open editor holds still resolves
		let dir = fast.lookup(ROOT_INO, "cabin").expect("the parent's dir");
		assert!(dir.is_dir);
		assert_eq!(
			names(&fast, dir.ino),
			["trip_bbbbb.md"],
			"the arrival wears the suffix; the clean stem is the leftover's"
		);
		let leftover = fast
			.lookup(dir.ino, "trip")
			.expect("the graced name still resolves");
		assert!(leftover.is_dir);
		assert_eq!(
			leftover.ino, fast.inos["ddddd"].1,
			"the leftover name is still the note it always was"
		);

		// …and the fixed point the red was closed against: a rebuild with
		// nothing to rebuild moves nothing, in either world
		assert_quiet_rebuilds_hold(&mut fast, &mut whole);
	}

	/// The residual `a_grace_that_moves_restales_the_listing_it_reserved`
	/// left behind (2026-09-23): once the dir had settled, an extra quiet
	/// rebuild flipped `bbbbb` between
	/// `trip_bbbbb.md` and `trip.md` — and the full rebuild flipped with it,
	/// so it was the grace/claim machinery, not the incremental projection.
	///
	/// This is the same shape through the wire's own ops, with none of the
	/// fixture's hand-built corners: every op is `tree.upsert` + `rebuild`
	/// (the way `a_wire_retitle_leaves_a_grace_name_resolvable_but_unlisted`
	/// drives another device's edit), `created` is the mint's, the retitle
	/// keeps `ddddd`'s parents, and nothing unlinks a leftover. Two notes
	/// share a title — `bbbbb` is `ddddd`'s own child, so `ddddd` has a
	/// derived dir to leave behind too — and the wire retitles `ddddd`
	/// away from it. A person's listing must come out of that rebuild
	/// settled: `bbbbb` keeps the suffix, and both of the names `ddddd`
	/// left behind still resolve to it.
	#[test]
	fn a_freed_stem_holds_still_across_quiet_rebuilds() {
		let mut fast = World::new();
		let mut whole = oracle_world();
		let step = |fast: &mut World, whole: &mut World, n: Note| {
			fast.tree.upsert(n.clone());
			whole.tree.upsert(n.clone());
			fast.rebuild();
			whole.rebuild();
			assert_eq!(projection(fast), projection(whole), "after {}", n.id);
		};
		step(&mut fast, &mut whole, note("eeeee", "cabin", &[]));
		step(&mut fast, &mut whole, note("ddddd", "trip", &["eeeee"]));
		step(
			&mut fast,
			&mut whole,
			note("bbbbb", "trip", &["ddddd", "eeeee"]),
		);
		// The wire retitles `ddddd` in place: same parents, same created
		step(
			&mut fast,
			&mut whole,
			note("ddddd", "groceries", &["eeeee"]),
		);

		// The retitle's own rebuild already published the settled listing —
		// no transient name for the next event to undo
		let dir = fast.lookup(ROOT_INO, "cabin").expect("the parent's dir");
		let held: Vec<String> = fast
			.entries(dir.ino)
			.unwrap()
			.iter()
			.map(|e| e.name.clone())
			.collect();
		assert_eq!(held, ["groceries", "groceries.md", "trip_bbbbb.md"]);

		// …and the quiet rebuilds leave it exactly there, in both worlds
		assert_quiet_rebuilds_hold(&mut fast, &mut whole);

		// The names the retitle took away still resolve to `ddddd` — the
		// promise the grace name is for, file and derived dir both
		for (name, is_dir) in [("trip", true), ("trip.md", false)] {
			let leftover = fast
				.lookup(dir.ino, name)
				.expect("the leftover name still resolves");
			assert_eq!(leftover.is_dir, is_dir, "{name}");
			let (file_ino, dir_ino) = fast.inos["ddddd"];
			assert_eq!(
				leftover.ino,
				if is_dir { dir_ino } else { file_ino },
				"{name}"
			);
		}
	}

	/// Every quiet rebuild leaves both worlds exactly where the last op's
	/// rebuild did: a rebuild is a fixed point. The projection is compared in
	/// full, so a moved stem, a re-stirred dir or a rewritten grace row all
	/// count.
	fn assert_quiet_rebuilds_hold(fast: &mut World, whole: &mut World) {
		let (a, b) = (projection(fast), projection(whole));
		assert_eq!(a, b, "the worlds start equal");
		for round in 0..3 {
			fast.rebuild();
			whole.rebuild();
			assert_eq!(
				projection(fast),
				a,
				"quiet rebuild {round} moved the incremental world"
			);
			assert_eq!(
				projection(whole),
				b,
				"quiet rebuild {round} moved the oracle"
			);
		}
	}

	/// The other half of P1: a quiet event really is quiet. A ping that
	/// changes nothing must not re-project a single listing — that is the
	/// whole saving, and it is what a ping storm on a big tree costs.
	#[test]
	fn a_ping_that_changes_nothing_reprojects_nothing() {
		let mut w = world(&[
			note("aaaaa", "groceries", &[]),
			note("bbbbb", "trip", &["aaaaa"]),
			note("ccccc", "cabin", &["aaaaa"]),
		]);
		assert!(w.stale.is_empty() && w.stale_rows.is_empty());
		w.rebuild();
		assert!(w.stale.is_empty(), "nothing was even queued");

		// A value ping over an unchanged note stirs its listings and no more
		w.apply_owner_value("bbbbb", "# trip\n\nnew body\n".into());
		let stirred = w.tree.take_stirred();
		assert_eq!(
			stirred.ids,
			["bbbbb".to_string(), "aaaaa".to_string()].into(),
			"the note and the parent whose listing holds it"
		);
		assert!(!stirred.roots, "the root's membership didn't move");
	}

	/// A remint moves a note's whole identity — tree row, inodes, `.by-id/`
	/// row, and every child's line 1 — which is the one op that can leave the
	/// incremental rebuild pointing at an id nothing holds. Both rebuilds,
	/// side by side.
	#[test]
	fn a_remint_lands_the_same_way_in_both_rebuilds() {
		let notes = [
			note("aaaaa", "groceries", &[]),
			note("bbbbb", "trip", &["aaaaa"]),
			note("ccccc", "cabin", &["aaaaa", "bbbbb"]),
		];
		let mut fast = World::new();
		let mut whole = oracle_world();
		for w in [&mut fast, &mut whole] {
			for n in &notes {
				w.tree.upsert(n.clone());
			}
			w.rebuild();
		}
		assert_eq!(projection(&fast), projection(&whole), "the same start");

		let fast_actions = fast.remap("aaaaa", "zzzzz");
		let whole_actions = whole.remap("aaaaa", "zzzzz");
		assert_eq!(fast_actions.len(), whole_actions.len());
		assert_eq!(projection(&fast), projection(&whole), "after the remint");
		// …and the note is reachable under the new id, by both
		for w in [&fast, &whole] {
			let by_id = w.lookup(ROOT_INO, ".by-id").unwrap().ino;
			assert!(w.lookup(by_id, "zzzzz.md").is_some(), "the new id");
			assert!(w.lookup(by_id, "aaaaa.md").is_none(), "and not the old");
			assert_eq!(
				w.note_of_file(w.lookup(by_id, "zzzzz.md").unwrap().ino)
					.unwrap()
					.id,
				"zzzzz"
			);
		}
	}
}
