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

use std::{
	collections::{HashMap, HashSet},
	path::PathBuf,
	time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::{
	names::{Dir, Names},
	title,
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

/// One row of a directory listing
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
	pub name: String,
	pub ino: u64,
	pub is_dir: bool,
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
	dirs: HashMap<u64, Vec<Entry>>,
	/// file ino → note
	file_note: HashMap<u64, Id>,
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
	/// The previous rebuild's canonical names, for the grace diff
	last_names: HashMap<(Dir, String), (u64, bool)>,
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
}

fn now() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map(|d| d.as_secs())
		.unwrap_or(0)
}

/// `trip.md` and `trip/` claim the same stem
fn stem_of(name: &str) -> &str { name.strip_suffix(".md").unwrap_or(name) }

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
	/// change; inode numbers and incumbency survive it.
	pub fn rebuild(&mut self) {
		let t = now();
		self.grace.retain(|_, g| g.expires > t);

		for id in self.tree.ids().cloned().collect::<Vec<_>>() {
			self.inos_of(&id);
		}
		self.dirs.clear();
		self.file_note.clear();
		self.dir_note.clear();
		self.nlink.clear();

		// The mount root: `.by-id` + parentless notes
		let roots: Vec<Id> = self.tree.roots().iter().map(|n| n.id.clone()).collect();
		let mut root_entries = vec![Entry {
			name: BY_ID_NAME.into(),
			ino: BY_ID_INO,
			is_dir: true,
		}];
		root_entries.extend(self.project(&Dir::Root, &roots));
		self.dirs.insert(ROOT_INO, root_entries);

		// Every derived dir: children (or a local inside) made it exist
		let mut parents: HashSet<Id> = self
			.tree
			.ids()
			.filter(|id| self.tree.has_children(id))
			.cloned()
			.collect();
		for l in self.locals.values() {
			if let Dir::Note(id) = &l.dir {
				if self.tree.get(id).is_some() {
					parents.insert(id.clone());
				}
			}
		}
		for id in parents {
			let children: Vec<Id> = self
				.tree
				.children_of(&id)
				.iter()
				.map(|n| n.id.clone())
				.collect();
			let entries = self.project(&Dir::Note(id.clone()), &children);
			let (_, dir_ino) = self.inos_of(&id);
			self.dirs.insert(dir_ino, entries);
			self.dir_note.insert(dir_ino, id);
		}

		// `.by-id/`: the only place a filename is an id, and there it is
		// the whole name
		let mut by_id = Vec::with_capacity(self.tree.len());
		for id in self.tree.ids().cloned().collect::<Vec<_>>() {
			let (file_ino, _) = self.inos_of(&id);
			by_id.push(Entry {
				name: format!("{id}.md"),
				ino: file_ino,
				is_dir: false,
			});
			*self.nlink.entry(file_ino).or_default() += 1;
		}
		by_id.sort_by(|a, b| a.name.cmp(&b.name));
		self.dirs.insert(BY_ID_INO, by_id);

		self.diff_into_grace();
	}

	/// One directory's entries: `<stem>.md` always, `<stem>/` when the
	/// note has children, plus this device's locals. Counts the file
	/// links it adds.
	fn project(&mut self, dir: &Dir, members: &[Id]) -> Vec<Entry> {
		let named: Vec<(Id, String)> = members
			.iter()
			.filter_map(|id| self.tree.get(id).map(|n| (id.clone(), n.r#ref.clone())))
			.collect();

		// Names spoken for outside the listing: grace names, locals, and
		// the frozen stems of open files
		let mut reserved: HashMap<String, Id> = HashMap::new();
		for ((d, name), g) in &self.grace {
			if d == dir {
				reserved.insert(stem_of(name).to_string(), g.id.clone());
			}
		}
		for ((d, name), _) in &self.local_index {
			if d == dir {
				// A sentinel no note id can equal: locals reserve, never claim
				reserved.insert(stem_of(name).to_string(), "\0local".into());
			}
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
			self.file_note.insert(file_ino, id.clone());
			*self.nlink.entry(file_ino).or_default() += 1;
			self
				.last_stems
				.insert((dir.clone(), id.clone()), stem.clone());
			entries.push(Entry {
				name: format!("{stem}.md"),
				ino: file_ino,
				is_dir: false,
			});
			if self.tree.has_children(&id)
				|| self.locals.values().any(|l| l.dir == Dir::Note(id.clone()))
			{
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
	/// resolvable, not listed — unless an unlink said otherwise.
	fn diff_into_grace(&mut self) {
		let mut current: HashMap<(Dir, String), (u64, bool)> = HashMap::new();
		for (dir_ino, entries) in &self.dirs {
			let Some(dir) = self.dir_of_ino(*dir_ino) else {
				continue; // `.by-id` names are ids; they never move
			};
			for e in entries {
				current.insert((dir.clone(), e.name.clone()), (e.ino, e.is_dir));
			}
		}
		let t = now();
		let mut changed = false;
		for (key, (ino, is_dir)) in &self.last_names {
			if self.suppress_grace.contains(key) {
				continue;
			}
			match current.get(key) {
				Some((now_ino, _)) if now_ino == ino => {},
				// The name moved out from under an open editor's feet;
				// locals never grace — scratch is this device's business
				_ if self.locals.contains_key(ino) => {},
				_ => {
					if let Some(id) = self.ino_id.get(ino) {
						self.grace.insert(key.clone(), Grace {
							id: id.clone(),
							ino: *ino,
							is_dir: *is_dir,
							expires: t + GRACE_TTL,
						});
						changed = true;
					}
				},
			}
		}
		// A name reclaimed by its own note is simply canonical again
		let before = self.grace.len();
		self
			.grace
			.retain(|key, g| current.get(key).map(|(ino, _)| *ino) != Some(g.ino));
		changed |= self.grace.len() != before;

		self.suppress_grace.clear();
		self.last_names = current;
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
		self.dirs.get(&dir_ino).map(Vec::as_slice)
	}

	pub fn lookup(&self, dir_ino: u64, name: &str) -> Option<Entry> {
		if let Some(e) = self
			.dirs
			.get(&dir_ino)
			.and_then(|v| v.iter().find(|e| e.name == name))
		{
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
		(g.expires > now()).then(|| Entry {
			name: name.into(),
			ino: g.ino,
			is_dir: g.is_dir,
		})
	}

	/// The note behind a *file* inode, aliases included
	pub fn note_of_file(&self, ino: u64) -> Option<&Note> {
		self.tree.get(self.id_of_file_ino(ino)?)
	}

	fn id_of_file_ino(&self, ino: u64) -> Option<&Id> {
		self
			.file_note
			.get(&ino)
			.or_else(|| self.file_aliases.get(&ino))
			.or_else(|| {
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
				title::seed_value(stem_of(name), parent).into_bytes()
			},
			_ => Vec::new(),
		};
		let ino = self.alloc_ino();
		self.locals.insert(ino, Local {
			ino,
			dir: dir.clone(),
			name: name.to_string(),
			data,
			mtime: now(),
		});
		self.local_index.insert((dir, name.to_string()), ino);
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
		if let Some(l) = self.locals.get_mut(&ino) {
			return Some(&mut l.data);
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
			l.mtime = now();
		}
	}

	/// The save, on flush/fsync/close: a dirty buffer becomes a journal
	/// write, a draft whose line 1 finally parses becomes a birth.
	pub fn commit(&mut self, ino: u64) -> Vec<Action> {
		if let Some(local) = self.locals.get(&ino) {
			if local.name.ends_with(".md") {
				return self.try_birth(ino);
			}
			return vec![];
		}
		if !self.buffers.get(&ino).is_some_and(|b| b.dirty) {
			return vec![];
		}
		let value = text_of(&self.buffers[&ino].data).to_owned();
		let Some(id) = self
			.id_of_file_ino(ino)
			.cloned()
			.or_else(|| self.ino_id.get(&ino).cloned())
		else {
			return vec![];
		};
		let actions = if self.tree.get(&id).is_some() {
			vec![self.apply_local_value(&id, value)]
		} else if let Some(mut z) = self.zombies.remove(&ino) {
			// A save after `rm`: nothing is ever dropped silently — the
			// note comes back, under the same id, with the saved bytes
			z.value_hash = None;
			self.tree.upsert(z);
			vec![self.apply_local_value(&id, value)]
		} else {
			return vec![];
		};
		if let Some(b) = self.buffers.get_mut(&ino) {
			b.dirty = false;
		}
		self.rebuild();
		actions
	}

	/// Notes materialize on first parsed title: no half-notes ride the
	/// journal. Stays a draft (no actions) until line 1 parses.
	fn try_birth(&mut self, ino: u64) -> Vec<Action> {
		let Some(local) = self.locals.get(&ino) else {
			return vec![];
		};
		let text = text_of(&local.data);
		if title::parse(text).is_none() {
			return vec![];
		}
		let half_written = text.len() < local.data.len();
		let value = text.to_owned();
		// Created under a parent: the dir rides line 1
		let value = match &local.dir {
			Dir::Note(pid) => title::add_parent(&value, pid).unwrap_or(value),
			Dir::Root => value,
		};
		let l1 = title::parse(&value).expect("it parsed before the parent rode in");
		// Ids are never minted from filenames — always fresh
		let id = client::proto::mint_op();
		let local = self.locals.remove(&ino).expect("checked above");
		self
			.local_index
			.remove(&(local.dir.clone(), local.name.clone()));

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

		let t = now();
		self.tree.upsert(Note {
			id: id.clone(),
			title: l1.title.clone(),
			r#ref: title::standardize(&l1.title),
			parents: l1.parents,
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
		vec![Action::Write {
			resource: format!("chunks/{id}/value"),
			value,
			base: None,
		}]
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

	/// One optimistic value edit: the tree mirrors what chunk will
	/// extract, and the action carries the base the edit was made against.
	fn apply_local_value(&mut self, id: &str, value: String) -> Action {
		let base = self.tree.get(id).and_then(|n| n.value_hash.clone());
		if let Some(n) = self.tree.get(id) {
			let mut n = n.clone();
			match title::parse(&value) {
				Some(l1) => {
					n.r#ref = title::standardize(&l1.title);
					n.title = l1.title;
					n.parents = l1.parents;
				},
				None => {
					// Chunk extracts nothing from an unparsed line 1
					n.title = String::new();
					n.r#ref = String::new();
					n.parents = vec![];
				},
			}
			n.value = value.clone();
			n.modified = now();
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

	/// Last close: commit what's dirty, then let the frozen name flip
	pub fn release(&mut self, ino: u64) -> Vec<Action> {
		let actions = self.commit(ino);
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
			self.rebuild();
		}
		actions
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
			self.local_index.remove(&(local.dir, local.name));
			self.rebuild();
			return Ok(vec![]);
		}
		// A grace name: unlinking the leftover clears it, the note lives
		if !self
			.dirs
			.get(&dir_ino)
			.is_some_and(|v| v.iter().any(|e| e.name == name))
		{
			self.grace.remove(&key);
			self.save_grace();
			return Ok(vec![]);
		}

		let id = self
			.file_note
			.get(&entry.ino)
			.cloned()
			.ok_or(libc::ENOENT)?;
		match dir {
			// The true delete — root is where it's visibly the last name
			Dir::Root => {
				if self.handles.get(&entry.ino).copied().unwrap_or(0) > 0 {
					if let Some(n) = self.tree.get(&id) {
						self.zombies.insert(entry.ino, n.clone());
					}
				}
				self.tree.remove(&id);
				self.dirty.remove(&id);
				self.queued.remove(&id);
				self.suppress_grace.insert(key);
				self.rebuild();
				Ok(vec![Action::Delete { id }])
			},
			// Drop *this* edge: a line-1 edit, like everything else
			Dir::Note(pid) => {
				let value = self.tree.get(&id).ok_or(libc::ENOENT)?.value.clone();
				let value = title::drop_parent(&value, &pid).ok_or(libc::EIO)?;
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
		match self.dirs.get(&entry.ino) {
			Some(entries) if !entries.is_empty() => Err(libc::ENOTEMPTY),
			_ => {
				let dir = self.dir_of_ino(dir_ino).ok_or(libc::ENOTDIR)?;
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
		let id = self.file_note.get(&src.ino).cloned().ok_or(libc::ENOENT)?;
		let mut value = self.tree.get(&id).ok_or(libc::ENOENT)?.value.clone();
		// A new name is a title edit, written into the text
		if stem_of(newname) != stem_of(name) {
			let inferred = title::seed(stem_of(newname));
			value = title::set_title(&value, &inferred).ok_or(libc::EIO)?;
		}
		// A new directory is a reparent: drop the edge walked in, add the
		// one walked into
		if sdir != tdir {
			if let Dir::Note(pid) = &sdir {
				value = title::drop_parent(&value, pid).ok_or(libc::EIO)?;
			}
			if let Dir::Note(pid) = &tdir {
				value = title::add_parent(&value, pid).ok_or(libc::EIO)?;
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
				let local = self.locals.remove(&ino).ok_or(libc::ENOENT)?;
				let old_key = (local.dir, local.name);
				self.local_index.remove(&old_key);
				// Scratch never graces — the tmp name died by the user's own hand
				self.suppress_grace.insert(old_key);
				let (old_file, dir_ino) = self.inos.get(&id).copied().ok_or(libc::ENOENT)?;
				self.inos.insert(id.clone(), (ino, dir_ino));
				self.ino_id.insert(ino, id.clone());
				self.file_aliases.insert(old_file, id.clone());
				// The old inode's session state moves with the note
				if let Some(count) = self.handles.remove(&old_file) {
					*self.handles.entry(ino).or_default() += count;
				}
				self.buffers.remove(&old_file);
				self.buffers.insert(ino, Buffer {
					data: local.data,
					dirty: true,
				});
				let actions = self.commit(ino);
				if self.handles.get(&ino).copied().unwrap_or(0) == 0 {
					self.drop_buffer(ino);
				}
				return Ok(actions);
			}
			// Onto another local: replace it
			if let Some(t_local) = self.locals.remove(&t.ino) {
				self.local_index.remove(&(t_local.dir, t_local.name));
				self.handles.remove(&t.ino);
			}
		}
		let local = self.locals.get_mut(&ino).ok_or(libc::ENOENT)?;
		let old_key = (local.dir.clone(), local.name.clone());
		local.dir = tdir.clone();
		local.name = newname.to_string();
		self.local_index.remove(&old_key);
		self.local_index.insert((tdir, newname.to_string()), ino);
		self.rebuild();
		// A draft with a parsing title births on arrival — the rename *is*
		// the save gesture
		if newname.ends_with(".md") {
			return Ok(self.try_birth(ino));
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

	pub fn dirty_ids(&self) -> Vec<Id> { self.dirty.iter().cloned().collect() }

	/// A client-minted id the owner already had: the write went out again
	/// under a fresh one. Everything local follows it; children whose
	/// line 1 names the old id get corrective edits.
	pub fn remap(&mut self, old: &str, new: &str) -> Vec<Action> {
		if let Some(mut n) = self.tree.take(old) {
			n.id = new.to_string();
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
			let value = self.tree.get(&id).expect("just listed").value.clone();
			if let Some(v) =
				title::drop_parent(&value, old).and_then(|v| title::add_parent(&v, new))
			{
				actions.push(self.apply_local_value(&id, v));
			}
		}
		self.rebuild();
		actions
	}

	// ── grace persistence ─────────────────────────────────────────────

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
		if let Ok(json) = serde_json::to_string(&rows) {
			std::fs::write(path, json).ok();
		}
	}

	/// Grace survives a crash, not an unmount: loaded here, deleted by
	/// [`Self::clear_grace`] on the clean way out.
	pub fn load_grace(&mut self, path: PathBuf) {
		if let Some(rows) = std::fs::read_to_string(&path)
			.ok()
			.and_then(|v| serde_json::from_str::<Vec<GraceRow>>(&v).ok())
		{
			let t = now();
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
	use super::*;

	fn note(id: &str, r#ref: &str, parents: &[&str]) -> Note {
		let title = r#ref.to_string();
		Note {
			id: id.into(),
			title: title.clone(),
			r#ref: r#ref.into(),
			parents: parents.iter().map(|v| v.to_string()).collect(),
			created: 1,
			modified: 2,
			value: if parents.is_empty() {
				format!("# {title}\n")
			} else {
				format!("# {title} -> {}\n", parents.join(", "))
			},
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
	fn touch_seeds_line_1_and_the_close_births_the_note() {
		let mut w = world(&[]);
		let ino = w.create(ROOT_INO, "hello_4.md", false).unwrap();
		assert_eq!(w.read_bytes(ino).unwrap(), b"# Hello 4\n");
		let actions = w.release(ino);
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
		assert_eq!(value, "# Hello 4\n");
		assert_eq!(*base, None, "a create carries no base");
		// The draft's inode became the note's — the fd survives birth
		assert_eq!(w.lookup(ROOT_INO, "hello_4.md").unwrap().ino, ino);
		assert_eq!(w.note_of_file(ino).unwrap().title, "Hello 4");
	}

	#[test]
	fn a_create_in_a_derived_dir_rides_line_1_as_a_parent() {
		let mut w = world(&[
			note("aaaaa", "groceries", &[]),
			note("bbbbb", "x", &["aaaaa"]),
		]);
		let dir = w.lookup(ROOT_INO, "groceries").unwrap().ino;
		let ino = w.create(dir, "trip.md", false).unwrap();
		let actions = w.release(ino);
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# Trip -> aaaaa\n");
		assert!(w.lookup(dir, "trip.md").is_some());
	}

	#[test]
	fn an_empty_draft_stays_a_draft_until_line_1_parses() {
		let mut w = world(&[]);
		// `O_CREAT|O_TRUNC`: the editor wants it empty, no seed
		let ino = w.create(ROOT_INO, "draft.md", true).unwrap();
		assert_eq!(w.commit(ino), vec![], "no half-notes ride the journal");
		assert!(
			w.lookup(ROOT_INO, "draft.md").is_some(),
			"still visible here"
		);
		w.write(ino, 0, b"just some text\n").unwrap();
		assert_eq!(w.commit(ino), vec![], "no title, no note");
		w.truncate(ino, 0).unwrap();
		w.write(ino, 0, b"# Draft\n\nnow it counts\n").unwrap();
		let actions = w.commit(ino);
		assert_eq!(actions.len(), 1, "line 1 parsed: birth");
		assert_eq!(w.note_of_file(ino).unwrap().title, "Draft");
	}

	#[test]
	fn scratch_never_journals_and_the_atomic_save_lands_on_the_inode() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let trip = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		// The dance: write the tmp, fsync, rename over the original
		let tmp = w.create(ROOT_INO, "trip.md.tmp", true).unwrap();
		w.write(tmp, 0, b"# Trip\n\nSaved atomically\n").unwrap();
		assert_eq!(w.commit(tmp), vec![], "scratch never journals");
		assert_eq!(w.release(tmp), vec![]);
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
		assert_eq!(value, "# Trip\n\nSaved atomically\n");
		assert_eq!(base.as_deref(), Some("77"), "an edit rides its base");
		// As on a real fs: the name adopts the source's inode (the kernel's
		// dentry already points there), and an fd on the old one still
		// means the same note
		assert_eq!(w.lookup(ROOT_INO, "trip.md").unwrap().ino, tmp_ino);
		assert_eq!(w.note_of_file(trip).unwrap().id, "aaaaa");
		assert_eq!(w.note_of_file(tmp_ino).unwrap().id, "aaaaa");
		assert_eq!(
			w.read_bytes(trip).unwrap(),
			b"# Trip\n\nSaved atomically\n",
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
		assert_eq!(value, "# Cabin trip -> aaaaa\n");
		assert!(w.lookup(dir, "cabin_trip.md").is_some());
		// Reparent to the root: the note becomes parentless
		let actions = w
			.rename(dir, "cabin_trip.md", ROOT_INO, "cabin_trip.md")
			.unwrap();
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# Cabin trip\n");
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
		assert_eq!(value, "# todo -> bbbbb\n");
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
		w.release(ino);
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
		let actions = w.release(ino);
		let Action::Write { value, base, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# Trip\n\nStill here\n");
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
		w.commit(ino);
		// The queue now holds more than the quota: new writes are refused
		assert_eq!(w.write(ino, 0, b"x"), Err(libc::ENOSPC));
		// …until the owner acks and the queue drains
		w.clear_dirty(&["aaaaa".into()]);
		assert!(w.write(ino, 0, b"x").is_ok());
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
		assert_eq!(w.read_bytes(ino).unwrap(), b"# trip\n");
		assert!(
			w.write(ino, 0, b"# Trip\n").is_ok(),
			"ordinary writes still land"
		);
	}

	#[test]
	fn a_remint_remaps_the_id_and_corrects_the_children() {
		let mut w = world(&[]);
		let p = w.create(ROOT_INO, "parent.md", false).unwrap();
		w.release(p);
		let pid = w.note_of_file(p).unwrap().id.clone();
		let dir = w.lookup(ROOT_INO, "parent").map(|e| e.ino);
		assert!(dir.is_none(), "no children yet");
		// A child born under the provisional id
		let c = w.create(ROOT_INO, "child.md", true).unwrap();
		w.write(c, 0, format!("# Child -> {pid}\n").as_bytes())
			.unwrap();
		w.release(c);
		// The owner had that id: reminted
		let actions = w.remap(&pid, "zzzzz_zzzzz");
		assert_eq!(w.note_of_file(p).unwrap().id, "zzzzz_zzzzz");
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, &format!("# Child -> zzzzz_zzzzz\n"));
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
		let first = w.commit(ino);
		w.write(ino, 0, b"# Trip\nsecond save\n").unwrap();
		let second = w.commit(ino);
		let (Action::Write { base: b1, .. }, Action::Write { base: b2, .. }) =
			(&first[0], &second[0])
		else {
			panic!()
		};
		assert_eq!(b1.as_deref(), Some("77"), "the server's hash");
		assert_eq!(
			b2.as_deref(),
			Some(fnv1a("# Trip\nfirst save\n").to_string().as_str()),
			"no self-conflict: the second save rides what the first will land as"
		);
	}

	#[test]
	fn a_value_ping_moves_the_base_the_next_save_rides() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		// Another machine saved: its value rode a ping, and the owner now
		// holds that version's hash
		let theirs = "# Trip\nfrom the phone\n".to_string();
		assert!(w.apply_owner_value("aaaaa", theirs.clone()));
		assert_eq!(w.tree.get("aaaaa").unwrap().value, theirs);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
		w.truncate(ino, 0).unwrap();
		w.write(ino, 0, b"# Trip\nfrom here\n").unwrap();
		let actions = w.commit(ino);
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
		w.commit(ino);
		assert!(!w.apply_owner_value("aaaaa", "# Trip\ntheirs\n".into()));
		let n = w.tree.get("aaaaa").unwrap();
		assert_eq!(n.value, "# Trip\nmine\n", "a dirty note's truth is here");
		assert_eq!(
			n.value_hash.as_deref(),
			Some(fnv1a("# Trip\nmine\n").to_string().as_str()),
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
		let actions = w.commit(ino);
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# Trip\n€ 3\n", "intact");
		assert_eq!(w.tree.get("aaaaa").unwrap().value, "# Trip\n€ 3\n");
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
		assert_eq!(w.read_bytes(ino).unwrap(), b"# trip\n", "unchanged");
		assert_eq!(w.commit(ino), vec![], "nothing rode");
		assert_eq!(w.tree.get("aaaaa").unwrap().value, "# trip\n");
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
		assert_eq!(w.release(ino), vec![], "nothing to birth");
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
			"# café\n".as_bytes(),
			"unchanged"
		);
		// A whole char over a whole char is text
		assert_eq!(w.write(ino, 5, "ö".as_bytes()), Ok(2));
		let actions = w.commit(ino);
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# cafö\n");
	}

	/// DACRU-7: growth pads with NULs — text, unless a char half-written at
	/// the end sits before them, which the padding would cut off for good.
	/// `truncate` and a write past the end are the same splice.
	#[test]
	fn a_gap_after_a_half_written_char_cant_be_padded_over() {
		let mut w = world(&[note("aaaaa", "trip", &[])]);
		let ino = w.lookup(ROOT_INO, "trip.md").unwrap().ino;
		w.open_file(ino);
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
		let actions = w.commit(ino);
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# Trip\n", "the text so far, and nothing invented");
		assert_eq!(w.read_bytes(ino).unwrap(), &text[..cut], "the bytes wait");
		w.write(ino, cut as u64, &text[cut..]).unwrap();
		let actions = w.release(ino);
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# Trip\n€\n");

		// A draft: the birth takes the text, the fd finishes the char after
		let mut w = world(&[]);
		let ino = w.create(ROOT_INO, "euro.md", true).unwrap();
		w.open_file(ino);
		w.write(ino, 0, &text[..cut]).unwrap();
		let actions = w.commit(ino);
		let Action::Write { value, .. } = &actions[0] else {
			panic!("line 1 parsed: birth")
		};
		assert_eq!(value, "# Trip\n");
		assert_eq!(w.read_bytes(ino).unwrap(), &text[..cut], "the bytes wait");
		assert_eq!(
			w.write(ino, cut as u64, &text[cut..]),
			Ok((text.len() - cut) as u32)
		);
		let actions = w.release(ino);
		let Action::Write { value, .. } = &actions[0] else {
			panic!()
		};
		assert_eq!(value, "# Trip\n€\n");
		assert_eq!(w.note_of_file(ino).unwrap().value, "# Trip\n€\n");
	}
}
