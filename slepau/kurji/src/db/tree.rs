//! The tree — filesystem-shaped, because it is one (docs/anchor.md, "The
//! spine"). Never path strings on records:
//!
//! - `entries: EntryId → Entry` — the inode table. An [`EntryId`] is stable
//!   across renames; names live in `children`, not on the entry.
//! - `children: (parent EntryId, name) → EntryId` — one row per directory
//!   slot. `readdir` is a range scan over the parent's prefix, `mv` is
//!   delete-one-key insert-one — O(1) even for a directory of 100k files.
//!
//! Two roots, two contracts (docs/anchor.md, "The spine"):
//!
//! - `hosts/` — provenance trees, one per ingested machine, machine-written
//!   by ingest runs, read-only to humans. Re-ingesting a path is an
//!   idempotent upsert, updated in place: receipts are the history.
//! - `tree/` — the canonical tree, human-owned and writable (M3): [`Tree::mkdir`],
//!   [`Tree::mv`] (delete one key, insert one — O(1) even for a directory of
//!   100k files, because children point at the parent's id, which didn't
//!   change), [`Tree::rm`] (an unlink, never a byte operation) and
//!   [`Tree::link`] (an entry referencing already-anchored content —
//!   hardlink semantics, content stored once). Which root an op may touch
//!   is the *door's* job (`crate::canon`); the ops here are root-agnostic.
//!
//! The API is deliberately storage-shaped so M0b can swap the maps for redb
//! tables: point lookups ([`Tree::stat`], [`Tree::lookup`]), one range scan
//! ([`Tree::readdir`]), never an iteration over all entries.
//!
//! Names are `String` for now — Linux names are bytes, not unicode, and the
//! parked question (docs/anchor.md, "Open questions") leans verbatim bytes
//! in `children` keys eventually; until a non-UTF-8 name actually walks in,
//! `String` keeps the savefile readable and the code simple.

use std::collections::{BTreeMap, HashMap};

use common::{proquint::Proquint, utils::get_secs};
use serde::{Deserialize, Serialize};

use super::{meta::BlobHash, oplog::Op};

/// The inode number: stable across renames, the id is the route.
pub type EntryId = Proquint<u64>;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
	Dir,
	#[default]
	File,
	Symlink,
}

/// One inode. No name, no path — those live in the `children` table, which
/// is what makes renames O(1).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Entry {
	pub id: EntryId,
	pub kind: EntryKind,
	/// The content's address in the blob store — files only, and optional
	/// even there: the tree is provenance, not a referential-integrity
	/// gate, so an entry may name bytes this box doesn't hold (yet).
	#[serde(skip_serializing_if = "Option::is_none")]
	pub blob: Option<BlobHash>,
	pub size: u64,
	/// Modification time as the source machine reported it, in nanoseconds
	/// since epoch.
	pub mtime: u64,
	/// When this box first wrote the entry (seconds since epoch).
	pub created: u64,
	/// Who journaled it — the ingesting user, for `hosts/` entries.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub provenance: String,
}

/// What an ingest run says about one path — everything but its identity.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stat {
	pub kind: EntryKind,
	pub blob: Option<BlobHash>,
	pub size: u64,
	pub mtime: u64,
}

#[derive(Clone, Debug)]
pub struct Tree {
	entries: HashMap<EntryId, Entry>,
	children: BTreeMap<(EntryId, String), EntryId>,
	/// Reverse of `children`: which slot each entry sits in. Not persisted —
	/// rebuilt on load, like `DB::by_hash` — and what keeps [`Tree::mv`] and
	/// the ancestor walk point lookups instead of scans.
	slots: HashMap<EntryId, (EntryId, String)>,
	/// What changed since the last flush — the ops, verbatim, that
	/// `DB::flush_tree` turns into spine rows and op-log entries in one
	/// commit. A whole ingest batch is one fsync this way. Not persisted,
	/// not compared: the write-through's outbox, nothing more.
	dirt: Vec<Op>,
}

impl Default for Tree {
	fn default() -> Self {
		let root = Self::root();
		let mut entries = HashMap::new();
		// The root is where a tree starts, not something this box wrote: no
		// op carries it, so a clock stamp here would be the one entry a
		// replay of the log could never reproduce. Zero, on every box.
		entries.insert(root, Entry {
			id: root,
			kind: EntryKind::Dir,
			created: 0,
			..Default::default()
		});
		Self {
			entries,
			children: Default::default(),
			slots: Default::default(),
			dirt: Default::default(),
		}
	}
}

/// A slot's name: nothing empty, no `.`/`..`, no separators, no nulls.
fn check_name(name: &str) -> Result<(), String> {
	if name.is_empty()
		|| name == "."
		|| name == ".."
		|| name.contains('/')
		|| name.contains('\0')
	{
		return Err(format!("'{name}' isn't a name the tree can hold."));
	}
	Ok(())
}

impl Tree {
	/// The one fixed inode: `/`, parent of `hosts/` (and later `tree/`).
	/// Reserved — [`Tree::new_id`] never hands it out.
	pub fn root() -> EntryId { 0u64.into() }

	/// Nothing journaled yet — just the root sitting there. What the
	/// savefile skips.
	pub fn is_empty(&self) -> bool { self.children.is_empty() }

	fn new_id(&self) -> EntryId {
		let mut i = 0;
		loop {
			let id = EntryId::default();
			if id != Self::root() && !self.entries.contains_key(&id) {
				return id;
			}
			if i > 10 {
				panic!("EntryId clashing too much");
			}
			i += 1;
		}
	}

	/// One point lookup.
	pub fn stat(&self, id: EntryId) -> Option<&Entry> { self.entries.get(&id) }

	/// The slot an entry sits in: `(parent, name)`. One point lookup on the
	/// reverse index; `None` for the root (it sits nowhere).
	pub fn slot_of(&self, id: EntryId) -> Option<(EntryId, &str)> {
		self
			.slots
			.get(&id)
			.map(|(parent, name)| (*parent, name.as_str()))
	}

	/// Is `id` at-or-under `ancestor`? A parent-chain walk — O(depth), never
	/// a scan. What the write doors use to hold the root contract.
	pub fn is_under(&self, ancestor: EntryId, id: EntryId) -> bool {
		let mut cur = id;
		loop {
			if cur == ancestor {
				return true;
			}
			match self.slots.get(&cur) {
				Some((parent, _)) => cur = *parent,
				None => return false,
			}
		}
	}

	/// Does this directory hold anything? One range peek, not a count.
	pub fn has_children(&self, id: EntryId) -> bool {
		self
			.children
			.range((id, String::new())..)
			.next()
			.is_some_and(|((parent, _), _)| *parent == id)
	}

	/// The slash path from the root to `id` — `hosts/laptop/a.bin` — walking
	/// the slot chain up, O(depth). `None` for the root itself and for an
	/// entry that sits nowhere.
	pub fn path_of(&self, id: EntryId) -> Option<String> {
		let mut parts: Vec<&str> = Vec::new();
		let mut cur = id;
		while cur != Self::root() {
			let (parent, name) = self.slots.get(&cur)?;
			parts.push(name);
			cur = *parent;
		}
		if parts.is_empty() {
			return None;
		}
		parts.reverse();
		Some(parts.join("/"))
	}

	/// Every file entry in the tree, in no order. The `blob → entry`
	/// direction has no index (see [`Tree::named`]), so a caller that
	/// needs it for *every* record inverts it here — once, for a whole
	/// resolve, never once per record.
	pub fn files(&self) -> impl Iterator<Item = &Entry> {
		self.entries.values().filter(|e| e.kind == EntryKind::File)
	}

	/// Every file entry naming these bytes, wherever it sits. A scan of the
	/// entries — the one question the tree has no index for, asked once per
	/// record delete, never per read.
	pub fn named(&self, blob: &BlobHash) -> Vec<EntryId> {
		self
			.entries
			.values()
			.filter(|e| e.kind == EntryKind::File && e.blob.as_ref() == Some(blob))
			.map(|e| e.id)
			.collect()
	}

	/// One point lookup on the `children` table.
	pub fn lookup(&self, parent: EntryId, name: &str) -> Option<EntryId> {
		self.children.get(&(parent, name.to_string())).copied()
	}

	/// One range scan over the parent's prefix — never a walk of all
	/// entries, so it stays a range scan when the maps become redb tables.
	pub fn readdir(&self, parent: EntryId) -> impl Iterator<Item = (&str, &Entry)> {
		self
			.children
			.range((parent, String::new())..)
			.take_while(move |((p, _), _)| *p == parent)
			.filter_map(|((_, name), id)| self.entries.get(id).map(|e| (name.as_str(), e)))
	}

	/// [`Tree::readdir`], resumed just past `after` — the pagination cursor
	/// the read doors hand a mount. Still one range scan: a 100k-file dir
	/// pages in constant time per page, never a walk from the top.
	pub fn readdir_after(
		&self,
		parent: EntryId,
		after: &str,
	) -> impl Iterator<Item = (&str, &Entry)> {
		use std::ops::Bound::{Excluded, Unbounded};
		self
			.children
			.range((Excluded((parent, after.to_string())), Unbounded))
			.take_while(move |((p, _), _)| *p == parent)
			.filter_map(|((_, name), id)| self.entries.get(id).map(|e| (name.as_str(), e)))
	}

	/// The directory at `parent/name`, created if it isn't there. An entry
	/// already in the slot flips to a dir in place — the source machine's
	/// truth changed, and `hosts/` mirrors it.
	pub fn ensure_dir(
		&mut self,
		parent: EntryId,
		name: &str,
		provenance: &str,
	) -> Result<EntryId, String> {
		check_name(name)?;
		if !self.entries.contains_key(&parent) {
			return Err("That folder isn't in the tree anymore.".into());
		}
		if let Some(id) = self.lookup(parent, name) {
			let entry = self.entries.get_mut(&id).unwrap();
			if entry.kind == EntryKind::Dir && entry.blob.is_none() {
				// Already what it should be — nothing to write, nothing to log
				return Ok(id);
			}
			entry.kind = EntryKind::Dir;
			entry.blob = None;
			self.dirt.push(Op::TreeUpsert {
				entry: entry.clone(),
				parent,
				name: name.into(),
			});
			return Ok(id);
		}
		let id = self.new_id();
		let entry = Entry {
			id,
			kind: EntryKind::Dir,
			created: get_secs(),
			provenance: provenance.into(),
			..Default::default()
		};
		self.dirt.push(Op::TreeMkdir {
			entry: entry.clone(),
			parent,
			name: name.into(),
		});
		self.entries.insert(id, entry);
		self.children.insert((parent, name.into()), id);
		self.slots.insert(id, (parent, name.into()));
		Ok(id)
	}

	/// [`Tree::ensure_dir`], walked: the implicit dirs a deep path needs.
	pub fn ensure_path<'a>(
		&mut self,
		from: EntryId,
		components: impl IntoIterator<Item = &'a str>,
		provenance: &str,
	) -> Result<EntryId, String> {
		let mut cur = from;
		for name in components {
			cur = self.ensure_dir(cur, name, provenance)?;
		}
		Ok(cur)
	}

	/// The journal write: `parent/name` now looks like `stat`. Idempotent —
	/// an entry already in the slot is updated in place (same [`EntryId`],
	/// receipts are the history); a fresh slot births one. Returns the id
	/// and whether it was born by this call.
	pub fn upsert(
		&mut self,
		parent: EntryId,
		name: &str,
		stat: Stat,
		provenance: &str,
	) -> Result<(EntryId, bool), String> {
		check_name(name)?;
		if !self.entries.contains_key(&parent) {
			return Err("That folder isn't in the tree anymore.".into());
		}
		if let Some(id) = self.lookup(parent, name) {
			let entry = self.entries.get_mut(&id).unwrap();
			if entry.kind == stat.kind
				&& entry.blob == stat.blob
				&& entry.size == stat.size
				&& entry.mtime == stat.mtime
				&& entry.provenance == provenance
			{
				// A re-ingest restating the same truth — near-zero writes,
				// near-zero journal
				return Ok((id, false));
			}
			entry.kind = stat.kind;
			entry.blob = stat.blob;
			entry.size = stat.size;
			entry.mtime = stat.mtime;
			entry.provenance = provenance.into();
			self.dirt.push(Op::TreeUpsert {
				entry: entry.clone(),
				parent,
				name: name.into(),
			});
			return Ok((id, false));
		}
		let id = self.new_id();
		let entry = Entry {
			id,
			kind: stat.kind,
			blob: stat.blob,
			size: stat.size,
			mtime: stat.mtime,
			created: get_secs(),
			provenance: provenance.into(),
		};
		self.dirt.push(Op::TreeUpsert {
			entry: entry.clone(),
			parent,
			name: name.into(),
		});
		self.entries.insert(id, entry);
		self.children.insert((parent, name.into()), id);
		self.slots.insert(id, (parent, name.into()));
		Ok((id, true))
	}

	// ── the human ops — `tree/`'s verbs (M3) ──────────────────────────────

	/// A fresh directory at `parent/name`. Strict, unlike
	/// [`Tree::ensure_dir`]: a taken slot refuses instead of flipping — a
	/// human's mkdir over something is a mistake to surface, not mirror.
	pub fn mkdir(
		&mut self,
		parent: EntryId,
		name: &str,
		provenance: &str,
	) -> Result<EntryId, String> {
		check_name(name)?;
		let Some(dir) = self.entries.get(&parent) else {
			return Err("That folder isn't in the tree anymore.".into());
		};
		if dir.kind != EntryKind::Dir {
			return Err("That's a file, not a folder.".into());
		}
		if self.lookup(parent, name).is_some() {
			return Err(format!("'{name}' is already there."));
		}
		let id = self.new_id();
		let entry = Entry {
			id,
			kind: EntryKind::Dir,
			created: get_secs(),
			provenance: provenance.into(),
			..Default::default()
		};
		self.dirt.push(Op::TreeMkdir {
			entry: entry.clone(),
			parent,
			name: name.into(),
		});
		self.entries.insert(id, entry);
		self.children.insert((parent, name.into()), id);
		self.slots.insert(id, (parent, name.into()));
		Ok(id)
	}

	/// A fresh entry at `parent/name` naming already-anchored content —
	/// hardlink semantics: the entry is new, the bytes are wherever they
	/// already are. Strict like [`Tree::mkdir`]: a taken slot refuses.
	pub fn link(
		&mut self,
		parent: EntryId,
		name: &str,
		stat: Stat,
		provenance: &str,
	) -> Result<EntryId, String> {
		check_name(name)?;
		let Some(dir) = self.entries.get(&parent) else {
			return Err("That folder isn't in the tree anymore.".into());
		};
		if dir.kind != EntryKind::Dir {
			return Err("That's a file, not a folder.".into());
		}
		if self.lookup(parent, name).is_some() {
			return Err(format!("'{name}' is already there."));
		}
		let id = self.new_id();
		let entry = Entry {
			id,
			kind: stat.kind,
			blob: stat.blob,
			size: stat.size,
			mtime: stat.mtime,
			created: get_secs(),
			provenance: provenance.into(),
		};
		self.dirt.push(Op::TreeLink {
			entry: entry.clone(),
			parent,
			name: name.into(),
		});
		self.entries.insert(id, entry);
		self.children.insert((parent, name.into()), id);
		self.slots.insert(id, (parent, name.into()));
		Ok(id)
	}

	/// The O(1) rename the spine promises: delete one `children` key, insert
	/// one. The entry keeps its id, and a directory's children point at that
	/// id — none of their rows move, however many there are. `new_name`
	/// `None` keeps the current name (a pure move).
	pub fn mv(
		&mut self,
		id: EntryId,
		new_parent: EntryId,
		new_name: Option<&str>,
	) -> Result<(), String> {
		let Some((old_parent, old_name)) = self.slots.get(&id).cloned() else {
			return Err("That isn't something the tree can move.".into());
		};
		let name = new_name.unwrap_or(&old_name).to_string();
		check_name(&name)?;
		let Some(dest) = self.entries.get(&new_parent) else {
			return Err("That folder isn't in the tree anymore.".into());
		};
		if dest.kind != EntryKind::Dir {
			return Err("That's a file, not a folder.".into());
		}
		// A folder can't move into itself (or anything under itself)
		if self.is_under(id, new_parent) {
			return Err("A folder can't move into itself.".into());
		}
		if new_parent == old_parent && name == old_name {
			return Ok(());
		}
		if self.lookup(new_parent, &name).is_some() {
			return Err(format!("'{name}' is already there."));
		}
		self.dirt.push(Op::TreeMv {
			id,
			from_parent: old_parent,
			from_name: old_name.clone(),
			parent: new_parent,
			name: name.clone(),
		});
		self.children.remove(&(old_parent, old_name));
		self.children.insert((new_parent, name.clone()), id);
		self.slots.insert(id, (new_parent, name));
		Ok(())
	}

	/// The unlink: the entry leaves the views, and that is all — never a
	/// byte operation; blobs stay where they are (docs/anchor.md: GC is
	/// never a reaction to an unlink — the blob GC, `def::orphan_sweep`,
	/// is a boot sweep of *record-less* blobs past a grace window, and a
	/// tree entry doesn't touch records). A directory must be empty first,
	/// so nothing is orphaned silently. Returns the removed entry.
	pub fn rm(&mut self, id: EntryId) -> Result<Entry, String> {
		let Some((parent, name)) = self.slots.get(&id).cloned() else {
			return Err("That isn't something the tree can remove.".into());
		};
		if self.has_children(id) {
			return Err("That folder still has things in it.".into());
		}
		self.children.remove(&(parent, name.clone()));
		self.slots.remove(&id);
		let entry = self
			.entries
			.remove(&id)
			.expect("a slot always has its entry");
		// The entry rides the journal row whole, so `restore` (the undo) can
		// re-link it without guessing
		self.dirt.push(Op::TreeRm {
			id,
			parent,
			name,
			entry: Some(entry.clone()),
		});
		Ok(entry)
	}

	/// The scaffolding, taken back: from `from` upward, every folder left
	/// empty comes off, stopping short of `stop` (a room's root stays even
	/// when bare). The mirror of [`Tree::ensure_path`] — a deep path's
	/// implicit folders were nobody's decision, so their going is nobody's
	/// chore either. Each one is a [`Tree::rm`], journaled in order, so an
	/// undo (newest first) puts the outermost back first. Answers the
	/// folders' paths, innermost first, each with a trailing `/`.
	pub fn prune(&mut self, from: EntryId, stop: EntryId) -> Vec<String> {
		let mut gone = Vec::new();
		let mut cur = from;
		while cur != stop
			&& self.is_under(stop, cur)
			&& self.stat(cur).is_some_and(|e| e.kind == EntryKind::Dir)
			&& !self.has_children(cur)
		{
			let Some((parent, _)) = self.slot_of(cur) else {
				break;
			};
			let Some(path) = self.path_of(cur) else { break };
			if self.rm(cur).is_err() {
				break;
			}
			gone.push(format!("{path}/"));
			cur = parent;
		}
		gone
	}

	/// The undo's re-link: a removed entry comes back, id and all. Journaled
	/// as a [`Op::TreeLink`] carrying that id — replay uses carried ids, so
	/// the log stays one line of truth — and strict like [`Tree::link`]: a
	/// taken slot (or a reused id) refuses instead of overwriting.
	pub(crate) fn restore(
		&mut self,
		entry: Entry,
		parent: EntryId,
		name: &str,
	) -> Result<(), String> {
		check_name(name)?;
		let Some(dir) = self.entries.get(&parent) else {
			return Err("That folder isn't in the tree anymore.".into());
		};
		if dir.kind != EntryKind::Dir {
			return Err("That's a file, not a folder.".into());
		}
		if self.lookup(parent, name).is_some() {
			return Err(format!("'{name}' is already there."));
		}
		if self.entries.contains_key(&entry.id) {
			return Err("That entry came back some other way.".into());
		}
		self.dirt.push(Op::TreeLink {
			entry: entry.clone(),
			parent,
			name: name.into(),
		});
		self.children.insert((parent, name.into()), entry.id);
		self.slots.insert(entry.id, (parent, name.into()));
		self.entries.insert(entry.id, entry);
		Ok(())
	}

	// ── the write-through's seams ──────────────────────────────────────

	/// Drains the outbox — `DB::flush_tree`'s half.
	pub(crate) fn take_dirt(&mut self) -> Vec<Op> { std::mem::take(&mut self.dirt) }

	/// Replays one tree op's row effects — the op-log reader's half. Uses
	/// the op's carried id (a replay that re-rolled ids would journal a
	/// different world) and records no dirt: replay is not a new mutation.
	pub(crate) fn apply(&mut self, op: &Op) {
		match op {
			Op::TreeMkdir {
				entry,
				parent,
				name,
			}
			| Op::TreeUpsert {
				entry,
				parent,
				name,
			}
			| Op::TreeLink {
				entry,
				parent,
				name,
			} => {
				self.entries.insert(entry.id, entry.clone());
				self.children.insert((*parent, name.clone()), entry.id);
				self.slots.insert(entry.id, (*parent, name.clone()));
			},
			Op::TreeMv {
				id, parent, name, ..
			} => {
				if let Some(old) = self.slots.get(id).cloned() {
					self.children.remove(&old);
				}
				self.children.insert((*parent, name.clone()), *id);
				self.slots.insert(*id, (*parent, name.clone()));
			},
			Op::TreeRm { id, .. } => {
				if let Some(old) = self.slots.remove(id) {
					self.children.remove(&old);
				}
				self.entries.remove(id);
			},
			_ => {},
		}
	}
}

/// How the tree crosses the savefile: the two tables, verbatim — entries as
/// rows, children as `(parent, name, id)` rows — the same shape the spine
/// (`super::spine`, M0b) gives each its own redb table.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub(crate) struct TreeData {
	pub(crate) entries: Vec<Entry>,
	pub(crate) children: Vec<(EntryId, String, EntryId)>,
}

impl From<&Tree> for TreeData {
	fn from(tree: &Tree) -> Self {
		// Sorted by id: `entries` is a HashMap, and a fresh iteration order
		// per export reshuffled the section wholesale — the seal's chunker
		// (`super::spine`) dedups nothing it can't recognize. `children`
		// comes off a BTreeMap, ordered already.
		let mut entries: Vec<Entry> = tree.entries.values().cloned().collect();
		entries.sort_unstable_by_key(|e| e.id);
		Self {
			entries,
			children: tree
				.children
				.iter()
				.map(|((parent, name), id)| (*parent, name.clone(), *id))
				.collect(),
		}
	}
}
impl From<TreeData> for Tree {
	fn from(data: TreeData) -> Self {
		let children: BTreeMap<(EntryId, String), EntryId> = data
			.children
			.into_iter()
			.map(|(parent, name, id)| ((parent, name), id))
			.collect();
		let mut tree = Self {
			entries: data.entries.into_iter().map(|e| (e.id, e)).collect(),
			slots: children
				.iter()
				.map(|((parent, name), id)| (*id, (*parent, name.clone())))
				.collect(),
			children,
			dirt: Default::default(),
		};
		// A savefile from before the tree (or an emptied one) still gets a root
		// — stamped the way `Default` stamps it, see there
		tree.entries.entry(Self::root()).or_insert_with(|| Entry {
			id: Self::root(),
			kind: EntryKind::Dir,
			created: 0,
			..Default::default()
		});
		tree
	}
}
impl Serialize for Tree {
	fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		TreeData::from(self).serialize(serializer)
	}
}
impl<'de> Deserialize<'de> for Tree {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		TreeData::deserialize(deserializer).map(Self::from)
	}
}

#[cfg(test)]
mod test {
	use super::*;

	#[test]
	fn a_path_walks_up_and_named_finds_every_name_of_the_bytes() {
		let mut tree = Tree::default();
		let b3: BlobHash = blake3::hash(b"named twice").into();
		let stat = Stat {
			kind: EntryKind::File,
			blob: Some(b3.clone()),
			size: 11,
			mtime: 1,
		};
		let laptop = tree
			.ensure_path(Tree::root(), ["hosts", "laptop"], "anna")
			.unwrap();
		let videos = tree
			.ensure_path(Tree::root(), ["tree", "videos"], "anna")
			.unwrap();
		let (a, _) = tree.upsert(laptop, "a.bin", stat, "anna").unwrap();
		let (b, _) = tree.upsert(videos, "clip.mp4", stat, "anna").unwrap();
		let other: BlobHash = blake3::hash(b"other").into();
		tree
			.upsert(
				videos,
				"other.mp4",
				Stat {
					blob: Some(other),
					..stat
				},
				"anna",
			)
			.unwrap();
		assert_eq!(tree.path_of(a).as_deref(), Some("hosts/laptop/a.bin"));
		assert_eq!(tree.path_of(b).as_deref(), Some("tree/videos/clip.mp4"));
		assert_eq!(tree.path_of(Tree::root()), None);
		let named = tree.named(&b3);
		assert!(named.len() == 2 && named.contains(&a) && named.contains(&b));
		assert!(tree.named(&blake3::hash(b"nobody").into()).is_empty());
	}

	#[test]
	fn prune_takes_back_the_empty_folders_and_stops_at_the_room() {
		let mut tree = Tree::default();
		let base = tree.ensure_path(Tree::root(), ["tree"], "anna").unwrap();
		let may = tree
			.ensure_path(base, ["videos", "2026", "05"], "anna")
			.unwrap();
		let june = tree
			.ensure_path(base, ["videos", "2026", "06"], "anna")
			.unwrap();
		let (clip, _) = tree
			.upsert(may, "clip.mp4", stat_file(3, 1, None), "anna")
			.unwrap();
		let (keep, _) = tree
			.upsert(june, "keep.mp4", stat_file(3, 1, None), "anna")
			.unwrap();

		// 05 empties and goes; 2026 still holds 06, so the walk stops there
		tree.rm(clip).unwrap();
		assert_eq!(tree.prune(may, base), ["tree/videos/2026/05/"]);
		let videos = tree.lookup(base, "videos").unwrap();
		let year = tree.lookup(videos, "2026").unwrap();
		assert!(tree.lookup(year, "05").is_none());
		assert_eq!(tree.lookup(year, "06"), Some(june));

		// The last file leaves: everything up to the room comes off, the
		// room itself stays
		tree.rm(keep).unwrap();
		assert_eq!(tree.prune(june, base), [
			"tree/videos/2026/06/",
			"tree/videos/2026/",
			"tree/videos/"
		]);
		assert!(tree.lookup(base, "videos").is_none());
		assert!(tree.stat(base).is_some(), "the room itself stays");

		// Outside the room nothing is touched, bare or not
		let attic = tree
			.ensure_path(Tree::root(), ["hosts", "laptop"], "anna")
			.unwrap();
		assert!(tree.prune(attic, base).is_empty());
		assert!(tree.stat(attic).is_some());

		// The journal saw every removal in order: a file, then its folders
		// innermost first — the order an undo unwinds
		let rms: Vec<String> = tree
			.take_dirt()
			.into_iter()
			.filter_map(|op| match op {
				Op::TreeRm { name, .. } => Some(name),
				_ => None,
			})
			.collect();
		assert_eq!(rms, ["clip.mp4", "05", "keep.mp4", "06", "2026", "videos"]);
	}

	fn stat_file(size: u64, mtime: u64, blob: Option<BlobHash>) -> Stat {
		Stat {
			kind: EntryKind::File,
			blob,
			size,
			mtime,
		}
	}

	#[test]
	fn insert_and_stat() {
		let mut tree = Tree::default();
		let b3: BlobHash = blake3::hash(b"some bytes").into();
		let (id, created) = tree
			.upsert(
				Tree::root(),
				"notes.txt",
				stat_file(10, 7_000_000_000, Some(b3)),
				"alice",
			)
			.unwrap();
		assert!(created);

		let entry = tree.stat(id).expect("stat is a point lookup");
		assert_eq!(entry.kind, EntryKind::File);
		assert_eq!(entry.blob, Some(b3));
		assert_eq!(entry.size, 10);
		assert_eq!(entry.mtime, 7_000_000_000);
		assert_eq!(entry.provenance, "alice");
		assert!(entry.created > 0);
		assert_eq!(tree.lookup(Tree::root(), "notes.txt"), Some(id));
	}

	#[test]
	fn deep_paths_grow_their_dirs_implicitly() {
		let mut tree = Tree::default();
		let dir = tree
			.ensure_path(Tree::root(), ["hosts", "laptop", "home"], "alice")
			.unwrap();

		// Each level exists, is a dir, and walking again lands on the same ids
		let hosts = tree.lookup(Tree::root(), "hosts").unwrap();
		assert_eq!(tree.stat(hosts).unwrap().kind, EntryKind::Dir);
		let laptop = tree.lookup(hosts, "laptop").unwrap();
		assert_eq!(tree.lookup(laptop, "home"), Some(dir));
		assert_eq!(
			tree
				.ensure_path(Tree::root(), ["hosts", "laptop", "home"], "alice")
				.unwrap(),
			dir,
			"ensure is idempotent"
		);
	}

	#[test]
	fn readdir_scans_one_parent_only() {
		let mut tree = Tree::default();
		let a = tree.ensure_dir(Tree::root(), "a", "").unwrap();
		let b = tree.ensure_dir(Tree::root(), "b", "").unwrap();
		for name in ["x", "m", "z"] {
			tree.upsert(a, name, stat_file(1, 1, None), "").unwrap();
		}
		tree.upsert(b, "other", stat_file(1, 1, None), "").unwrap();

		let names: Vec<_> = tree.readdir(a).map(|(name, _)| name).collect();
		assert_eq!(names, ["m", "x", "z"], "sorted, and nothing of b's");
		assert_eq!(tree.readdir(b).count(), 1);
		assert_eq!(tree.readdir(Tree::root()).count(), 2);
	}

	#[test]
	fn readdir_pages_from_a_cursor() {
		let mut tree = Tree::default();
		let dir = tree.ensure_dir(Tree::root(), "wide", "").unwrap();
		for name in ["a", "b", "c", "d"] {
			tree.upsert(dir, name, stat_file(1, 1, None), "").unwrap();
		}

		// An empty cursor is the whole listing — names are never empty
		let all: Vec<_> = tree.readdir_after(dir, "").map(|(n, _)| n).collect();
		assert_eq!(all, ["a", "b", "c", "d"]);
		// Resuming past the last name of a page yields exactly the rest
		let rest: Vec<_> = tree.readdir_after(dir, "b").map(|(n, _)| n).collect();
		assert_eq!(rest, ["c", "d"]);
		assert_eq!(tree.readdir_after(dir, "d").count(), 0, "the end is empty");
		// A cursor between names (a rename mid-walk) lands on the next one
		let mid: Vec<_> = tree.readdir_after(dir, "bb").map(|(n, _)| n).collect();
		assert_eq!(mid, ["c", "d"]);
	}

	#[test]
	fn upsert_updates_in_place() {
		let mut tree = Tree::default();
		let (id, created) = tree
			.upsert(Tree::root(), "photo.jpg", stat_file(100, 5, None), "alice")
			.unwrap();
		assert!(created);

		let b3: BlobHash = blake3::hash(b"the bytes, hashed later").into();
		let (again, created) = tree
			.upsert(
				Tree::root(),
				"photo.jpg",
				stat_file(200, 9, Some(b3)),
				"alice",
			)
			.unwrap();
		assert!(!created, "a re-ingest is an update, not a new entry");
		assert_eq!(again, id, "the inode is stable");

		let entry = tree.stat(id).unwrap();
		assert_eq!((entry.size, entry.mtime, entry.blob), (200, 9, Some(b3)));
		assert_eq!(tree.readdir(Tree::root()).count(), 1, "no duplicate slot");
	}

	#[test]
	fn names_that_walk_paths_are_refused() {
		let mut tree = Tree::default();
		for bad in ["", ".", "..", "a/b", "nul\0l"] {
			assert!(
				tree
					.upsert(Tree::root(), bad, stat_file(1, 1, None), "")
					.is_err(),
				"{bad:?} should be refused"
			);
		}
	}

	#[test]
	fn a_dir_rename_moves_one_row_and_no_children() {
		let mut tree = Tree::default();
		let dir = tree.mkdir(Tree::root(), "photos", "anna").unwrap();
		for i in 0..1000 {
			tree
				.upsert(
					dir,
					&format!("img_{i:04}.jpg"),
					stat_file(1, 1, None),
					"anna",
				)
				.unwrap();
		}
		// The children's rows, verbatim, before the rename
		let rows_before: Vec<((EntryId, String), EntryId)> = tree
			.children
			.range((dir, String::new())..)
			.take_while(|((p, _), _)| *p == dir)
			.map(|(k, v)| (k.clone(), *v))
			.collect();
		assert_eq!(rows_before.len(), 1000);

		// Rename in place, then move under a fresh parent — both are one
		// children row each, and the entry keeps its id
		tree.mv(dir, Tree::root(), Some("pictures")).unwrap();
		let attic = tree.mkdir(Tree::root(), "attic", "anna").unwrap();
		tree.mv(dir, attic, None).unwrap();
		assert_eq!(tree.lookup(attic, "pictures"), Some(dir));
		assert_eq!(tree.lookup(Tree::root(), "photos"), None);

		// The O(1) claim, made assertable: the children's rows didn't
		// rewrite — they still key on the dir's id, which never changed
		let rows_after: Vec<((EntryId, String), EntryId)> = tree
			.children
			.range((dir, String::new())..)
			.take_while(|((p, _), _)| *p == dir)
			.map(|(k, v)| (k.clone(), *v))
			.collect();
		assert_eq!(rows_before, rows_after);
	}

	#[test]
	fn mv_refuses_cycles_and_collisions() {
		let mut tree = Tree::default();
		let a = tree.mkdir(Tree::root(), "a", "").unwrap();
		let b = tree.mkdir(a, "b", "").unwrap();
		let (f, _) = tree
			.upsert(Tree::root(), "f.txt", stat_file(1, 1, None), "")
			.unwrap();

		// Into itself, or under itself: refused
		assert!(tree.mv(a, a, None).is_err());
		assert!(tree.mv(a, b, None).is_err());
		// Onto a taken name: refused, nothing clobbered
		assert!(tree.mv(f, a, Some("b")).is_err());
		assert_eq!(tree.lookup(a, "b"), Some(b));
		// Into a file: refused; the root itself can't move
		assert!(tree.mv(a, f, None).is_err());
		assert!(tree.mv(Tree::root(), a, None).is_err());
		// A no-op rename is fine
		tree.mv(b, a, Some("b")).unwrap();
		// And a real one still works after all those refusals
		tree.mv(f, b, Some("g.txt")).unwrap();
		assert_eq!(tree.lookup(b, "g.txt"), Some(f));
	}

	#[test]
	fn mkdir_and_link_are_strict_rm_unlinks_empty_only() {
		let mut tree = Tree::default();
		let dir = tree.mkdir(Tree::root(), "docs", "anna").unwrap();
		assert!(tree.mkdir(Tree::root(), "docs", "anna").is_err(), "taken");

		let b3: BlobHash = blake3::hash(b"anchored once").into();
		let file = tree
			.link(dir, "lease.txt", stat_file(14, 9, Some(b3)), "anna")
			.unwrap();
		assert!(
			tree
				.link(dir, "lease.txt", stat_file(14, 9, Some(b3)), "anna")
				.is_err(),
			"a taken slot refuses — the caller mv's or rm's first"
		);
		// A second link elsewhere is a second entry over the same blob
		let twin = tree
			.link(
				Tree::root(),
				"lease-again.txt",
				stat_file(14, 9, Some(b3)),
				"anna",
			)
			.unwrap();
		assert_ne!(file, twin);
		assert_eq!(tree.stat(twin).unwrap().blob, Some(b3));

		// rm: a full dir refuses, an empty one goes; the entry leaves the
		// views and nothing else happens here (bytes are the store's)
		assert!(tree.rm(dir).is_err(), "still has things in it");
		let gone = tree.rm(file).unwrap();
		assert_eq!(gone.blob, Some(b3));
		assert_eq!(tree.lookup(dir, "lease.txt"), None);
		assert!(tree.stat(file).is_none());
		tree.rm(dir).unwrap();
		// rm-then-recreate: the name is free again, the id is fresh
		let again = tree.mkdir(Tree::root(), "docs", "anna").unwrap();
		assert_ne!(again, dir);
	}

	#[test]
	fn slots_survive_serde_and_answer_ancestry() {
		let mut tree = Tree::default();
		let hosts = tree.ensure_dir(Tree::root(), "hosts", "").unwrap();
		let deep = tree.ensure_path(hosts, ["laptop", "home"], "").unwrap();
		let base = tree.ensure_dir(Tree::root(), "tree", "").unwrap();

		let json = serde_json::to_string(&tree).unwrap();
		let loaded: Tree = serde_json::from_str(&json).unwrap();
		assert!(loaded.is_under(hosts, deep));
		assert!(!loaded.is_under(base, deep));
		assert_eq!(loaded.slot_of(base), Some((Tree::root(), "tree")));
		// …and the rebuilt index still powers mv
		let mut loaded = loaded;
		loaded.mv(deep, base, None).unwrap();
		assert!(loaded.is_under(base, deep));
	}

	#[test]
	fn the_tree_rides_serde_whole() {
		let mut tree = Tree::default();
		let dir = tree
			.ensure_path(Tree::root(), ["hosts", "pc"], "bob")
			.unwrap();
		let b3: BlobHash = blake3::hash(b"round trip").into();
		let (id, _) = tree
			.upsert(dir, "file.bin", stat_file(9, 3, Some(b3)), "bob")
			.unwrap();

		let json = serde_json::to_string(&tree).unwrap();
		let loaded: Tree = serde_json::from_str(&json).unwrap();
		assert_eq!(loaded.lookup(dir, "file.bin"), Some(id));
		let entry = loaded.stat(id).unwrap();
		assert_eq!((entry.size, entry.blob), (9, Some(b3)));
		assert_eq!(loaded.readdir(dir).count(), 1);

		// An empty tree stays out of the savefile, and one from before the
		// tree existed still has its root
		assert!(Tree::default().is_empty());
		let bare: Tree = serde_json::from_str("{}").unwrap();
		assert!(bare.stat(Tree::root()).is_some());
	}
}
