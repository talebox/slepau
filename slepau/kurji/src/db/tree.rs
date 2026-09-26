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
//! - `hosts/` — provenance trees, one per ingested machine, keyed by the
//!   device id (a proquint of the device's public key,
//!   `client::secret::device_id`): the hostname is the **label** on the
//!   machine root entry, display metadata, never a path. The account that
//!   first ingested a tree owns it ([`Entry::provenance`]); an `--adopt`
//!   moves the key and journals the claim ([`Adoption`]) on the entry, so
//!   a rename is a relabel and a new hostname never mints a second tree.
//!   Machine-written by ingest runs, read-only to humans. Re-ingesting a
//!   path is an idempotent upsert, updated in place: receipts are the
//!   history.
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
//! Two indexes are derived rather than stored — rebuilt from the entries on
//! load, exactly like `DB`'s own: `slots` ([`Tree::slot_of`]), which keeps
//! the ancestor walk and [`Tree::mv`] point lookups, and `by_blob`
//! ([`Tree::entries_of`]), which answers "where do these bytes sit" without
//! a walk. Both are maintained by the write methods below, which is why
//! every field is private: an entry written around them would make an index
//! lie.
//!
//! Names are `String` for now — Linux names are bytes, not unicode, and the
//! parked question (docs/anchor.md, "Open questions") leans verbatim bytes
//! in `children` keys eventually; until a non-UTF-8 name actually walks in,
//! `String` keeps the savefile readable and the code simple.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use common::{proquint::Proquint, utils::get_secs};
use pool::seal::Address;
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
	/// The device public key this machine root is keyed by, hex — the
	/// tree's slot is the id [`client::secret::device_id`] derives from
	/// it (`hosts/<device id>`). Empty on anything that isn't a machine
	/// root: a legacy `hosts/<hostname>` tree, or a row under one.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub machine: String,
	/// The nice name — the hostname this machine presents, display
	/// metadata on the root entry and never a path. Empty means none, and
	/// display falls back to the slot name ([`Tree::machine_label`]).
	#[serde(skip_serializing_if = "String::is_empty")]
	pub label: String,
	/// Seconds since epoch: the last time the box journaled for this
	/// machine. Zero on everything that isn't a machine root.
	#[serde(skip_serializing_if = "is_zero")]
	pub seen: u64,
	/// The claims of this tree, oldest first ([`Adoption`]) — the
	/// provenance event an `--adopt` (or a legacy tree's first keyed
	/// ingest) journals, visible in the entry itself.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub adoptions: Vec<Adoption>,
	/// The states a write displaced, newest first ([`Version`]) — pointers,
	/// never bytes: what `dacru versions` lists and a restore picks from.
	/// Bounded by the box, not the file ([`Tree::trim_history`]).
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub history: Vec<Version>,
	/// The sealed manifest the entry's current bytes are held under, when a
	/// writing door learned one (the ingest and link doors ask the record).
	/// On the next write that replaces the bytes it moves into the newest
	/// [`Version`], so a rewind pointer can outlive the record that named
	/// the manifest — that reachability is the whole point
	/// (`serve::Originals`).
	#[serde(skip_serializing_if = "Option::is_none")]
	pub pool: Option<Address>,
}

/// One prior state of an entry — the row [`Entry::history`] keeps.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Version {
	/// The bytes that state held.
	pub blob: BlobHash,
	#[serde(default)]
	pub size: u64,
	/// Modification time as the source machine reported it, nanoseconds.
	#[serde(default)]
	pub mtime: u64,
	/// Who held that state when it was displaced.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub by: String,
	/// When the write that displaced it landed, seconds since epoch.
	#[serde(default)]
	pub at: u64,
	/// The sealed manifest those bytes were held under, when the box knew
	/// one — what keeps them reachable in the pool while this row stands
	/// (`serve::Originals`, a `pool::MarkSource`). Absent on a version whose
	/// bytes were never sealed here, or one written before the pointer was
	/// kept: then the bytes' record is their only keeper.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub pool: Option<Address>,
}

/// Which version a restore means (docs/dacru.md §History): the newest,
/// one counted back, by the bytes' address (or the front of it), or by
/// when the state was current.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Pick {
	/// The newest — what a restore with no step named means.
	#[default]
	Newest,
	/// Counted back from now: `0` is the newest.
	Back(usize),
	/// The first version whose bytes' hex address starts with this prefix.
	/// Unambiguous or refused — a prefix naming two rows is a question the
	/// door can't answer for the asker.
	B3(String),
	/// The newest version displaced at or before this time (seconds): the
	/// state that was current then.
	When(u64),
}

impl Pick {
	/// Resolve against one entry's history, newest first. Deterministic: a
	/// prefix must name exactly one row, and a tie in `at` answers the
	/// newest (the lowest `n`).
	pub fn resolve(&self, versions: &[Version]) -> Result<usize, String> {
		let none = || "That file has no versions — nothing's replaced it lately.".to_string();
		match self {
			Pick::Newest => (!versions.is_empty()).then_some(0).ok_or_else(none),
			Pick::Back(n) => (*n < versions.len()).then_some(*n).ok_or_else(none),
			Pick::B3(prefix) => {
				let prefix = prefix.trim().to_ascii_lowercase();
				let found: Vec<usize> = versions
					.iter()
					.enumerate()
					.filter(|(_, v)| v.blob.hex().starts_with(&prefix))
					.map(|(n, _)| n)
					.collect();
				match found.as_slice() {
					[n] => Ok(*n),
					[] => Err(format!("No version here starts with '{prefix}'.")),
					_ => Err(format!(
						"More than one version here starts with '{prefix}' — say more of it."
					)),
				}
			},
			Pick::When(when) => versions
				.iter()
				.enumerate()
				.filter(|(_, v)| v.at <= *when)
				.min_by_key(|(n, v)| (std::cmp::Reverse(v.at), *n))
				.map(|(n, _)| n)
				.ok_or_else(|| {
					format!("Nothing was displaced by {when} — that's older than everything here.")
				}),
		}
	}
}

/// One claim of a machine tree — who took it over, when, and whose key it
/// was taken from. It rides inside the machine root entry, in the
/// `OpTree*` op the write already journals, so a claim is durable and
/// visible with no `Op` of its own; a mistaken adopt is visible in the
/// record and re-adoptable.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Adoption {
	/// When the claim was journaled, seconds since epoch.
	pub at: u64,
	/// The account that claimed the tree.
	pub by: String,
	/// The slot the tree sat in before the claim: the old device id, or
	/// the hostname for a pre-keying tree.
	pub from_id: String,
	/// The device key the tree was taken from — empty when the tree was
	/// unkeyed (a legacy claim revokes nobody's key).
	pub from_key: String,
}

/// [`Entry::seen`]'s skip-when-empty: zero is "not a machine root".
fn is_zero(n: &u64) -> bool { *n == 0 }

/// What an ingest run says about one path — everything but its identity.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stat {
	pub kind: EntryKind,
	pub blob: Option<BlobHash>,
	pub size: u64,
	pub mtime: u64,
	/// The sealed manifest those bytes are held under, when the writing door
	/// knows one (the ingest and link doors ask the record). The entry
	/// keeps it so the *next* write can move it into a [`Version`].
	pub pool: Option<Address>,
}

#[derive(Clone, Debug)]
pub struct Tree {
	entries: HashMap<EntryId, Entry>,
	children: BTreeMap<(EntryId, String), EntryId>,
	/// Reverse of `children`: which slot each entry sits in. Not persisted —
	/// rebuilt on load, like `DB::by_hash` — and what keeps [`Tree::mv`] and
	/// the ancestor walk point lookups instead of scans.
	slots: HashMap<EntryId, (EntryId, String)>,
	/// Reverse of `Entry::blob`, file entries only: which entries name each
	/// blob. Not persisted — rebuilt on load like `slots` — and maintained
	/// by every method that writes an entry ([`Tree::ensure_dir`],
	/// [`Tree::upsert`], [`Tree::link`], [`Tree::rm`], [`Tree::restore`],
	/// [`Tree::apply`]; [`Tree::mkdir`] births no blob and [`Tree::mv`]
	/// moves a slot, never bytes). Every field here is private precisely so
	/// those are the only ways in: an entry written around them would make
	/// this index lie, and the whole point of it is that it doesn't.
	///
	/// [`Tree::entries_of`] is what reads it — the `blob → entry` direction
	/// a page of records asks for, one point lookup per record instead of a
	/// walk of every entry the box holds.
	by_blob: HashMap<BlobHash, BTreeSet<EntryId>>,
	/// What changed since the last flush — the ops, verbatim, that
	/// `DB::flush_tree` turns into spine rows and op-log entries in one
	/// commit. A whole ingest batch is one fsync this way. Not persisted,
	/// not compared: the write-through's outbox, nothing more.
	dirt: Vec<Op>,
	/// The bytes every entry's [`Entry::history`] holds — the running total
	/// `Tree::trim_history`'s budget reads. Not persisted: derived from the
	/// entries on load, like `slots` and `by_blob`.
	history_bytes: u64,
	/// The longest history any one entry holds — the count cap's fast-path
	/// check. A **hint**: raised as rows are pushed and recomputed exactly
	/// by every trim, so a stale-high one costs a walk, never a bound.
	history_max: usize,
}

impl Default for Tree {
	fn default() -> Self {
		let root = Self::root();
		let mut entries = HashMap::new();
		// The root is where a tree starts, not something this box wrote
		// ([`Tree::root_entry`])
		entries.insert(root, Self::root_entry());
		Self {
			entries,
			children: Default::default(),
			slots: Default::default(),
			by_blob: Default::default(),
			dirt: Default::default(),
			history_bytes: 0,
			history_max: 0,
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

/// A machine's whole identity, as the door hands it to
/// [`Tree::note_machine`]: what the tree is keyed by (`device`), what it
/// is proved by (`key`), the nice name it is shown by (`label`), whose
/// it is (`owner`) and when the box heard (the entry's `seen`). One
/// value because the five always travel together — the door resolves
/// them all before it writes a row.
#[derive(Clone, Copy, Debug)]
pub struct MachineSpec<'a> {
	/// The device id — a proquint of the public half, and the slot.
	pub device: &'a str,
	/// The device's public half, lowercase hex.
	pub key: &'a str,
	/// The nice name (the hostname, or `--as`).
	pub label: &'a str,
	/// The owning account: whoever first ingested the tree.
	pub owner: &'a str,
	/// Seconds since epoch, for the machine root's `seen`.
	pub now: u64,
}

impl<'a> MachineSpec<'a> {
	/// The five together, in the order they are read aloud.
	pub fn new(
		device: &'a str,
		key: &'a str,
		label: &'a str,
		owner: &'a str,
		now: u64,
	) -> Self {
		Self {
			device,
			key,
			label,
			owner,
			now,
		}
	}
}

impl Tree {
	/// The one fixed inode: `/`, parent of `hosts/` (and later `tree/`).
	/// Reserved — [`Tree::new_id`] never hands it out.
	pub fn root() -> EntryId { 0u64.into() }

	/// The root row itself. Not something this box wrote: no op carries
	/// it, so a clock stamp here would be the one entry a replay of the
	/// log could never reproduce. Zero, on every box.
	///
	/// One function because three paths mint it — [`Tree::default`], the
	/// [`TreeData`] load, and the spine's streaming export
	/// (`db::spine::export_writer`, docs/ram.md K1), which has to emit the
	/// same bytes the load's root would have serialized to. A field added
	/// here in two places out of three is an export that stops matching.
	pub(crate) fn root_entry() -> Entry {
		Entry {
			id: Self::root(),
			kind: EntryKind::Dir,
			created: 0,
			..Default::default()
		}
	}

	/// Nothing journaled yet — just the root sitting there. What the
	/// savefile skips.
	pub fn is_empty(&self) -> bool { self.children.is_empty() }

	/// **The id a fresh entry at a slot is born with** — blake3 of
	/// `(parent, name)`, first 8 bytes, so two boxes that ingest the same
	/// path mint the same entry and the fold makes one entry of it
	/// (`docs/family_services.md`, kurji). A collision with an id already in
	/// the tree re-derives with a salt, deterministically: a third box that
	/// saw the same collision derives the same salted id.
	///
	/// Refuses rather than panics: this runs under the db's write guard,
	/// and a panic there poisons the lock for every door (see the hardening
	/// plan's R1).
	fn slot_id(&self, parent: EntryId, name: &str) -> Result<EntryId, String> {
		for salt in 0u32..12 {
			let id = Self::derive_id(parent, name, salt);
			if id != Self::root() && !self.entries.contains_key(&id) {
				return Ok(id);
			}
		}
		log::error!("tree: slot_id found no free id in 12 tries — the id space is crowded");
		Err("Couldn't file that one — try again.".into())
	}

	/// One derivation of [`Tree::slot_id`]: a domain tag so these bytes can
	/// never be mistaken for a record id, then the slot and the salt.
	fn derive_id(parent: EntryId, name: &str, salt: u32) -> EntryId {
		let mut hasher = blake3::Hasher::new();
		hasher.update(b"talebox-tree-entry-v1");
		hasher.update(&parent.inner().to_le_bytes());
		hasher.update(name.as_bytes());
		hasher.update(&salt.to_le_bytes());
		let hash = hasher.finalize();
		EntryId::from(u64::from_le_bytes(
			hash.as_bytes()[..8].try_into().expect("8 of 32"),
		))
	}

	/// The entry a slot points at. A miss means `children` and `entries`
	/// disagree, which the tree's own writes never do — so it is logged as
	/// the invariant break it is, and refused instead of panicking under
	/// the write guard.
	fn entry_mut(&mut self, id: EntryId) -> Result<&mut Entry, String> {
		self.entries.get_mut(&id).ok_or_else(|| {
			log::error!("tree: slot names entry {id}, which isn't in the tree");
			String::from("Couldn't file that one — try again.")
		})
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

	/// Every file entry in the tree, in no order — the whole-box question
	/// (the `mtime` filter's map, say). A caller that only wants *these
	/// records'* entries asks [`Tree::entries_of`] instead: that one is a
	/// point lookup per record, this one is a walk of everything.
	pub fn files(&self) -> impl Iterator<Item = &Entry> {
		self.entries.values().filter(|e| e.kind == EntryKind::File)
	}

	/// Every file entry naming these bytes, wherever it sits, ascending by
	/// id — one point lookup on `by_blob`, never a walk. The `blob → entry`
	/// direction a page of records asks for.
	pub fn entries_of(&self, b3: &BlobHash) -> impl Iterator<Item = EntryId> + '_ {
		self.by_blob.get(b3).into_iter().flatten().copied()
	}

	/// [`Tree::entries_of`], collected — what a caller that mutates the
	/// tree as it goes (an unfiling) needs, since it can't hold a borrow.
	pub fn named(&self, blob: &BlobHash) -> Vec<EntryId> { self.entries_of(blob).collect() }

	/// The `by_blob` key an entry answers to: file entries with bytes, and
	/// nothing else — the same population [`Tree::files`] walks.
	fn blob_key(entry: &Entry) -> Option<BlobHash> {
		(entry.kind == EntryKind::File)
			.then_some(entry.blob)
			.flatten()
	}

	/// Puts an entry on the blob index (nothing, for a dir or a bare name).
	fn index_blob(&mut self, id: EntryId, blob: Option<BlobHash>) {
		if let Some(b3) = blob {
			self.by_blob.entry(b3).or_default().insert(id);
		}
	}

	/// Takes an entry off it, and the row with the last entry — an empty
	/// set would be a blob this tree no longer names, kept forever.
	fn unindex_blob(&mut self, id: EntryId, blob: Option<BlobHash>) {
		if let Some(b3) = blob
			&& let Some(set) = self.by_blob.get_mut(&b3)
		{
			set.remove(&id);
			if set.is_empty() {
				self.by_blob.remove(&b3);
			}
		}
	}

	/// One entry's row on the index, moved from whatever it named before to
	/// whatever it names now — the shared half of every in-place write.
	fn reindex_blob(&mut self, id: EntryId, was: Option<BlobHash>, now: Option<BlobHash>) {
		if was == now {
			return;
		}
		self.unindex_blob(id, was);
		self.index_blob(id, now);
	}

	/// Charges one entry's history onto the running totals the trim gate
	/// reads. [`Tree::history_max`] is a hint raised here, never lowered:
	/// every trim recomputes it exactly.
	fn charge_history(&mut self, entry: &Entry) {
		self.history_bytes += entry.history.iter().map(|v| v.size).sum::<u64>();
		self.history_max = self.history_max.max(entry.history.len());
	}

	/// …and back off, when an entry (or its history) leaves the tree.
	fn discharge_history(&mut self, entry: &Entry) {
		self.history_bytes = self
			.history_bytes
			.saturating_sub(entry.history.iter().map(|v| v.size).sum::<u64>());
	}

	/// One entry's history restated as one `TreeUpsert` under the slot it
	/// already holds — the write the trim's evictions journal, so the spine
	/// agrees with memory. Silent for an entry with no slot (the root, which
	/// never holds versions).
	fn restate_history(&mut self, id: EntryId) {
		let Some((parent, name)) = self.slot_of(id).map(|(p, n)| (p, n.to_string())) else {
			return;
		};
		let Ok(entry) = self.entry_mut(id).map(|e| e.clone()) else {
			return;
		};
		self.dirt.push(Op::TreeUpsert {
			entry,
			parent,
			name,
		});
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
			let entry = self.entry_mut(id)?;
			if entry.kind == EntryKind::Dir && entry.blob.is_none() {
				// Already what it should be — nothing to write, nothing to log
				return Ok(id);
			}
			let was = Self::blob_key(entry);
			entry.kind = EntryKind::Dir;
			entry.blob = None;
			let dirt = Op::TreeUpsert {
				entry: entry.clone(),
				parent,
				name: name.into(),
			};
			// A file flipping to a folder stops naming its bytes
			self.reindex_blob(id, was, None);
			self.dirt.push(dirt);
			return Ok(id);
		}
		let id = self.slot_id(parent, name)?;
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
			let entry = self.entry_mut(id)?;
			if entry.kind == stat.kind
				&& entry.blob == stat.blob
				&& entry.size == stat.size
				&& entry.mtime == stat.mtime
				&& entry.provenance == provenance
				&& entry.pool == stat.pool
			{
				// A re-ingest restating the same truth — near-zero writes,
				// near-zero journal
				return Ok((id, false));
			}
			let was = Self::blob_key(entry);
			// **The write displaces bytes**: the state they held becomes the
			// newest version (docs/anchor.md, "Rewind is prior pointers").
			// Same blob and it only moves — mtime, provenance — and adds no
			// row. The seal it was held under moves with it, so the pool
			// keeps the bytes while the pointer stands.
			let mut pushed = (0u64, 0usize);
			if let Some(old) = was.filter(|old| stat.blob != Some(*old)) {
				entry.history.insert(0, Version {
					blob: old,
					size: entry.size,
					mtime: entry.mtime,
					by: entry.provenance.clone(),
					at: get_secs(),
					pool: entry.pool,
				});
				pushed = (entry.size, entry.history.len());
			}
			entry.kind = stat.kind;
			entry.blob = stat.blob;
			entry.size = stat.size;
			entry.mtime = stat.mtime;
			entry.provenance = provenance.into();
			entry.pool = stat.pool;
			let now = Self::blob_key(entry);
			let dirt = Op::TreeUpsert {
				entry: entry.clone(),
				parent,
				name: name.into(),
			};
			// The same slot, other bytes: the index follows the entry
			self.reindex_blob(id, was, now);
			self.dirt.push(dirt);
			self.history_bytes += pushed.0;
			self.history_max = self.history_max.max(pushed.1);
			return Ok((id, false));
		}
		let id = self.slot_id(parent, name)?;
		let entry = Entry {
			id,
			kind: stat.kind,
			blob: stat.blob,
			size: stat.size,
			mtime: stat.mtime,
			created: get_secs(),
			provenance: provenance.into(),
			pool: stat.pool,
			..Default::default()
		};
		self.dirt.push(Op::TreeUpsert {
			entry: entry.clone(),
			parent,
			name: name.into(),
		});
		let blob = Self::blob_key(&entry);
		self.entries.insert(id, entry);
		self.children.insert((parent, name.into()), id);
		self.slots.insert(id, (parent, name.into()));
		self.index_blob(id, blob);
		Ok((id, true))
	}

	// ── the machines: `hosts/` keyed by device id ─────────────────────────

	/// The `hosts/` room's id, if a machine ever landed.
	pub fn hosts(&self) -> Option<EntryId> { self.lookup(Self::root(), "hosts") }

	/// The `hosts/` child a device id slots into — one point lookup. A
	/// machine id is a proquint of the device's public key
	/// ([`client::secret::device_id`]), so this is the tree's whole notion
	/// of which machine a row belongs to.
	pub fn machine_of(&self, id: &str) -> Option<EntryId> { self.lookup(self.hosts()?, id) }

	/// The machine a *name* names: a root entry whose [`Entry::label`] is
	/// `label`, or a pre-keying tree (`machine` empty — a legacy
	/// `hosts/<hostname>` slot) whose slot is. A range scan of `hosts/`
	/// children — one row per ingested machine, never a walk of the tree.
	pub fn machine_by_label(&self, label: &str) -> Option<EntryId> {
		let hosts = self.hosts()?;
		self.readdir(hosts).find_map(|(slot, entry)| {
			(entry.label == label || (entry.machine.is_empty() && slot == label))
				.then_some(entry.id)
		})
	}

	/// A machine root's nice name: its [`Entry::label`], or the slot it sits
	/// in when the label is empty (a legacy tree, whose slot is its
	/// hostname). `None` for anything that isn't in the tree.
	pub fn machine_label(&self, id: EntryId) -> Option<String> {
		let entry = self.stat(id)?;
		if !entry.label.is_empty() {
			return Some(entry.label.clone());
		}
		Some(self.slot_of(id)?.1.to_string())
	}

	/// **A machine root born or claimed.** `existing` is the tree this
	/// ingest takes over: `None` births a fresh dir at `hosts/<device>`;
	/// `Some` moves the old slot to `(hosts, device)` — one O(1)
	/// [`Tree::mv`], so every row below keeps its id and none of them is
	/// rewritten — then restates the root: the device key, the label, the
	/// owner and the last-seen stamp, with the [`Adoption`] pushed when a
	/// claim is being journaled.
	pub fn note_machine(
		&mut self,
		existing: Option<EntryId>,
		machine: MachineSpec<'_>,
		adoption: Option<Adoption>,
	) -> Result<EntryId, String> {
		check_name(machine.device)?;
		check_name(machine.label)?;
		let hosts = self.ensure_dir(Self::root(), "hosts", machine.owner)?;
		let id = match existing {
			Some(id) => {
				self.mv(id, hosts, Some(machine.device))?;
				id
			},
			None => self.ensure_dir(hosts, machine.device, machine.owner)?,
		};
		self.restate_machine(id, |entry| {
			entry.machine = machine.key.into();
			entry.label = machine.label.into();
			entry.provenance = machine.owner.into();
			entry.seen = machine.now;
			if let Some(adoption) = adoption {
				entry.adoptions.push(adoption);
			}
		})?;
		Ok(id)
	}

	/// A machine root heard from again: relabel and restamp it in place.
	/// Nothing changed is nothing written — the [`Tree::upsert`] no-change
	/// idiom — so a re-ingest that says the same thing adds no journal row.
	pub fn touch_machine(&mut self, id: EntryId, label: &str, now: u64) {
		if self
			.stat(id)
			.is_some_and(|e| e.label == label && e.seen == now)
		{
			return;
		}
		if let Err(e) = self.restate_machine(id, |entry| {
			entry.label = label.into();
			entry.seen = now;
		}) {
			log::error!("tree: touch_machine on {id}: {e}");
		}
	}

	/// One machine root restated in place — the write [`Tree::note_machine`]
	/// and [`Tree::touch_machine`] share. Journaled as one
	/// [`Op::TreeUpsert`] under the slot it already sits in, so a replay
	/// rebuilds the same entry; nothing else about the tree moves.
	fn restate_machine(
		&mut self,
		id: EntryId,
		edit: impl FnOnce(&mut Entry),
	) -> Result<(), String> {
		let Some((parent, name)) = self.slot_of(id).map(|(p, n)| (p, n.to_string())) else {
			return Err("That machine isn't in the tree anymore.".into());
		};
		let op = {
			let entry = self.entry_mut(id)?;
			edit(entry);
			Op::TreeUpsert {
				entry: entry.clone(),
				parent,
				name,
			}
		};
		self.dirt.push(op);
		Ok(())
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
		let id = self.slot_id(parent, name)?;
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
		let id = self.slot_id(parent, name)?;
		let entry = Entry {
			id,
			kind: stat.kind,
			blob: stat.blob,
			size: stat.size,
			mtime: stat.mtime,
			created: get_secs(),
			provenance: provenance.into(),
			pool: stat.pool,
			..Default::default()
		};
		self.dirt.push(Op::TreeLink {
			entry: entry.clone(),
			parent,
			name: name.into(),
		});
		let blob = Self::blob_key(&entry);
		self.entries.insert(id, entry);
		self.children.insert((parent, name.into()), id);
		self.slots.insert(id, (parent, name.into()));
		self.index_blob(id, blob);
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
		// The entry comes off first: a slot with no entry is an invariant
		// break, and refusing before any of the indexes move leaves the tree
		// exactly as it was.
		let entry = self.entries.remove(&id).ok_or_else(|| {
			log::error!("tree: slot names entry {id}, which isn't in the tree");
			String::from("Couldn't remove that one — try again.")
		})?;
		self.discharge_history(&entry);
		self.children.remove(&(parent, name.clone()));
		self.slots.remove(&id);
		self.unindex_blob(id, Self::blob_key(&entry));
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
		let (id, blob) = (entry.id, Self::blob_key(&entry));
		self.children.insert((parent, name.into()), entry.id);
		self.slots.insert(entry.id, (parent, name.into()));
		self.charge_history(&entry);
		self.entries.insert(entry.id, entry);
		self.index_blob(id, blob);
		Ok(())
	}

	// ── rewind: prior versions, and the box's bound on them ────────────

	/// Every sealed manifest a *prior* version names — the pool's
	/// reachability half for rewind (`serve::Originals`, a
	/// `pool::MarkSource`): while a row stands the pool leaves those bytes,
	/// and the trim is what finally releases them. The live entry's own
	/// manifest is deliberately absent — the record carries that claim, the
	/// same as it always did, and `hosts/` names never held bytes.
	pub fn seals(&self) -> impl Iterator<Item = Address> + '_ {
		self
			.entries
			.values()
			.flat_map(|e| e.history.iter().filter_map(|v| v.pool))
	}

	/// **A restore, which is a normal write** (docs/dacru.md §History): the
	/// picked version's state becomes the entry's, the state it displaces
	/// becomes the newest version, and the write is the restorer's — so an
	/// undo of an undo is where you were. One journaled [`Op::TreeUpsert`]
	/// under the slot the entry already holds; the row it consumed stops
	/// being prior, because it is current now. Answers which `n` was picked.
	pub fn restore_version(
		&mut self,
		id: EntryId,
		pick: &Pick,
		by: &str,
		now: u64,
	) -> Result<usize, String> {
		let Some((parent, name)) = self.slot_of(id).map(|(p, n)| (p, n.to_string())) else {
			return Err("That isn't something the tree can restore.".into());
		};
		let entry = self.entry_mut(id)?;
		let n = pick.resolve(&entry.history)?;
		let mut chosen = entry.history.remove(n);
		let mut pushed = (0u64, 0usize);
		if let Some(blob) = entry.blob.filter(|b| *b != chosen.blob) {
			let displaced = Version {
				blob,
				size: entry.size,
				mtime: entry.mtime,
				by: entry.provenance.clone(),
				at: now,
				pool: entry.pool,
			};
			entry.history.insert(0, displaced);
			pushed = (entry.history[0].size, entry.history.len());
		}
		let was = Self::blob_key(entry);
		entry.blob = Some(chosen.blob);
		entry.size = chosen.size;
		entry.mtime = chosen.mtime;
		entry.provenance = by.into();
		entry.pool = chosen.pool.take();
		let now_b = Self::blob_key(entry);
		let dirt = Op::TreeUpsert {
			entry: entry.clone(),
			parent,
			name,
		};
		self.reindex_blob(id, was, now_b);
		self.dirt.push(dirt);
		self.history_bytes += pushed.0;
		self.history_max = self.history_max.max(pushed.1);
		Ok(n)
	}

	/// **The box's bound on rewind** (docs/anchor.md, "Rewind is prior
	/// pointers"): every entry keeps at most `keep` versions and the box at
	/// most `budget` bytes of them, evicted oldest-first — a tie by the
	/// entry's id, then by how deep the row sits in that entry's list
	/// (deeper is older). Every entry the trim touched is restated as one
	/// [`Op::TreeUpsert`], so the spine agrees with memory. Answers how many
	/// rows went. Called from the tree's own flush barrier and the boot
	/// housekeeping — no timer of its own.
	pub fn trim_history(&mut self, keep: usize, budget: u64) -> usize {
		if self.history_bytes <= budget && self.history_max <= keep {
			return 0;
		}
		// What is over the per-entry cap goes first, whatever the budget —
		// those rows are not candidates for the box-wide walk, they are gone.
		let mut doomed: BTreeMap<EntryId, BTreeSet<usize>> = BTreeMap::new();
		let mut total = 0u64;
		for (id, entry) in &self.entries {
			for (n, version) in entry.history.iter().enumerate() {
				// History is newest first, so the deepest rows are the oldest
				if n < keep {
					total += version.size;
				} else {
					doomed.entry(*id).or_default().insert(n);
				}
			}
		}
		// …then the oldest across the box, until the budget fits. Sorted by
		// the stated rule, so two boxes trim the same rows from one state.
		if total > budget {
			let mut rows: Vec<(u64, EntryId, usize, u64)> = Vec::new();
			for (id, entry) in &self.entries {
				for (n, version) in entry.history.iter().enumerate() {
					if !doomed.get(id).is_some_and(|set| set.contains(&n)) {
						rows.push((version.at, *id, n, version.size));
					}
				}
			}
			rows.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(b.2.cmp(&a.2)));
			for (_, id, n, size) in rows {
				if total <= budget {
					break;
				}
				total -= size;
				doomed.entry(id).or_default().insert(n);
			}
		}
		let mut dropped = 0;
		for (id, positions) in &doomed {
			let Ok(entry) = self.entry_mut(*id) else {
				continue;
			};
			// Deepest first, so the indices below stay right
			for n in positions.iter().rev() {
				entry.history.remove(*n);
				dropped += 1;
			}
			self.restate_history(*id);
		}
		// The totals, exact again — and the max with them, so a hint that
		// outlived its rows costs one walk, never a bound.
		self.history_bytes = self
			.entries
			.values()
			.flat_map(|e| &e.history)
			.map(|v| v.size)
			.sum();
		self.history_max = self
			.entries
			.values()
			.map(|e| e.history.len())
			.max()
			.unwrap_or(0);
		dropped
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
				let was = self.entries.get(&entry.id).and_then(Self::blob_key);
				let now = Self::blob_key(entry);
				if let Some(old) = self.entries.remove(&entry.id) {
					self.discharge_history(&old);
				}
				self.entries.insert(entry.id, entry.clone());
				self.children.insert((*parent, name.clone()), entry.id);
				self.slots.insert(entry.id, (*parent, name.clone()));
				self.reindex_blob(entry.id, was, now);
				self.charge_history(entry);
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
				if let Some(entry) = self.entries.remove(id) {
					self.unindex_blob(*id, Self::blob_key(&entry));
					self.discharge_history(&entry);
				}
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
impl Tree {
	/// The two persisted tables, already in their map shapes, plus the
	/// two indexes that fall out of them — the load, without a `Vec` of
	/// every entry standing between the rows and the map (docs/ram.md,
	/// K3). [`From<TreeData>`] and `db::spine::load` both land here, so a
	/// derived index can't be built one way from a savefile and another
	/// way from redb.
	pub(crate) fn from_maps(
		entries: HashMap<EntryId, Entry>,
		children: BTreeMap<(EntryId, String), EntryId>,
	) -> Self {
		// Derived, like `slots`: the savefile carries the entries, and the
		// `blob → entry` direction falls out of them
		let mut by_blob: HashMap<BlobHash, BTreeSet<EntryId>> = HashMap::new();
		for entry in entries.values() {
			if let Some(b3) = Self::blob_key(entry) {
				by_blob.entry(b3).or_default().insert(entry.id);
			}
		}
		// The rewind totals, derived the same way
		let history_bytes: u64 = entries
			.values()
			.flat_map(|e| &e.history)
			.map(|v| v.size)
			.sum();
		let history_max = entries.values().map(|e| e.history.len()).max().unwrap_or(0);
		let mut tree = Self {
			entries,
			slots: children
				.iter()
				.map(|((parent, name), id)| (*id, (*parent, name.clone())))
				.collect(),
			children,
			by_blob,
			dirt: Default::default(),
			history_bytes,
			history_max,
		};
		// A savefile from before the tree (or an emptied one) still gets a root
		// — stamped the way `Default` stamps it ([`Tree::root_entry`])
		tree
			.entries
			.entry(Self::root())
			.or_insert_with(Self::root_entry);
		tree
	}
}

impl From<TreeData> for Tree {
	fn from(data: TreeData) -> Self {
		Self::from_maps(
			data.entries.into_iter().map(|e| (e.id, e)).collect(),
			data
				.children
				.into_iter()
				.map(|(parent, name, id)| ((parent, name), id))
				.collect(),
		)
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
			blob: Some(b3),
			size: 11,
			mtime: 1,
			pool: None,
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
			pool: None,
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
		// rm-then-recreate: the name is free again, and the id is the slot's
		// again — ids derive from `(parent, name)`, not a draw, so a path
		// that comes back is the same entry id (the rm's tombstone and the
		// new mkdir are ordered by the fold)
		let again = tree.mkdir(Tree::root(), "docs", "anna").unwrap();
		assert_eq!(again, dir);
	}

	/// The blob index is derived state, and derived state that can disagree
	/// with the entries is worse than no index at all — every read of
	/// "where do these bytes sit" would be a quiet lie. So: interleave the
	/// write verbs, and after each one compare [`Tree::entries_of`] against
	/// a brute-force walk of every entry; then round-trip the savefile and
	/// compare again, because the index is rebuilt on load, not stored.
	#[test]
	fn the_blob_index_agrees_with_a_full_walk_after_upsert_mv_rm_and_reload() {
		let blobs: Vec<BlobHash> = (0..4u8)
			.map(|i| blake3::hash(&[i]).into())
			.collect::<Vec<_>>();
		// Every blob the walk could possibly answer for, plus one nothing
		// names, so an index row that outlived its entry shows up too
		let agrees = |tree: &Tree, when: &str| {
			for b3 in blobs.iter() {
				let mut walked: Vec<EntryId> = tree
					.entries
					.values()
					.filter(|e| e.kind == EntryKind::File && e.blob.as_ref() == Some(b3))
					.map(|e| e.id)
					.collect();
				walked.sort();
				let indexed: Vec<EntryId> = tree.entries_of(b3).collect();
				assert_eq!(indexed, walked, "{when}: the index disagrees on {b3:?}");
			}
			// …and no row survives its last entry
			for (b3, ids) in &tree.by_blob {
				assert!(!ids.is_empty(), "{when}: an empty row for {b3:?}");
			}
		};

		let mut tree = Tree::default();
		let a = tree
			.ensure_path(Tree::root(), ["hosts", "pc"], "anna")
			.unwrap();
		let b = tree
			.ensure_path(Tree::root(), ["tree", "keep"], "anna")
			.unwrap();
		agrees(&tree, "an empty tree");

		// Born: two names over one blob, one over another
		let (one, _) = tree
			.upsert(a, "one.bin", stat_file(1, 5, Some(blobs[0])), "anna")
			.unwrap();
		let (two, _) = tree
			.upsert(b, "two.bin", stat_file(1, 5, Some(blobs[0])), "anna")
			.unwrap();
		let (three, _) = tree
			.upsert(a, "three.bin", stat_file(1, 5, Some(blobs[1])), "anna")
			.unwrap();
		agrees(&tree, "after three upserts");
		assert_eq!(tree.entries_of(&blobs[0]).count(), 2, "one blob, two names");

		// Re-ingested with other bytes: the row moves, it doesn't fork
		tree
			.upsert(a, "one.bin", stat_file(2, 6, Some(blobs[2])), "anna")
			.unwrap();
		agrees(&tree, "after an upsert onto other bytes");
		assert!(!tree.entries_of(&blobs[0]).any(|id| id == one));

		// A rename moves a slot, never bytes
		tree.mv(three, b, Some("renamed.bin")).unwrap();
		agrees(&tree, "after a mv");
		assert!(tree.entries_of(&blobs[1]).any(|id| id == three));

		// A hardlink is a second entry over bytes already there
		let linked = tree
			.link(b, "linked.bin", stat_file(1, 5, Some(blobs[1])), "anna")
			.unwrap();
		agrees(&tree, "after a link");
		assert_eq!(tree.entries_of(&blobs[1]).count(), 2);

		// An unlink takes its row with it, and the last one takes the blob's
		tree.rm(two).unwrap();
		tree.rm(three).unwrap();
		tree.rm(linked).unwrap();
		agrees(&tree, "after three rms");
		assert_eq!(
			tree.entries_of(&blobs[1]).count(),
			0,
			"nothing names it now"
		);
		assert!(!tree.by_blob.contains_key(&blobs[1]), "and no row for it");

		// A file flipping to a folder stops naming its bytes
		let (flip, _) = tree
			.upsert(a, "flip", stat_file(1, 5, Some(blobs[3])), "anna")
			.unwrap();
		assert_eq!(tree.entries_of(&blobs[3]).next(), Some(flip));
		tree.ensure_dir(a, "flip", "anna").unwrap();
		agrees(&tree, "after a file became a folder");
		assert_eq!(tree.entries_of(&blobs[3]).count(), 0);

		// Rebuilt on load, not stored: the same answers come back
		let json = serde_json::to_string(&tree).unwrap();
		let mut loaded: Tree = serde_json::from_str(&json).unwrap();
		agrees(&loaded, "after a savefile round trip");
		assert_eq!(loaded.entries_of(&blobs[2]).next(), Some(one));
		// …and the rebuilt index still keeps up with a write
		loaded
			.upsert(b, "after.bin", stat_file(1, 5, Some(blobs[0])), "anna")
			.unwrap();
		loaded.rm(one).unwrap();
		agrees(&loaded, "after writing to a loaded tree");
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

	/// A legacy tree (`hosts/laptop`, no key) claimed by a keyed ingest: the
	/// slot moves to the device id in one O(1) rename, every row below keeps
	/// its id, and the claim rides the entry's `adoptions` with `from_key`
	/// empty — nobody's key was revoked.
	#[test]
	fn a_claim_moves_the_slot_and_keeps_every_child() {
		let mut tree = Tree::default();
		let laptop = tree
			.ensure_path(Tree::root(), ["hosts", "laptop"], "anna")
			.unwrap();
		let (photo, _) = tree
			.upsert(laptop, "photo.jpg", stat_file(3, 1, None), "anna")
			.unwrap();
		let deep = tree.ensure_path(laptop, ["pics", "2026"], "anna").unwrap();

		let id = tree
			.note_machine(
				Some(laptop),
				MachineSpec::new("babab_dabab", "aabb", "laptop", "anna", 7),
				Some(Adoption {
					at: 7,
					by: "anna".into(),
					from_id: "laptop".into(),
					from_key: String::new(),
				}),
			)
			.unwrap();
		assert_eq!(id, laptop, "the tree keeps its entry id");
		assert_eq!(tree.path_of(id).as_deref(), Some("hosts/babab_dabab"));
		assert!(tree.machine_of("laptop").is_none(), "the old slot is gone");
		assert_eq!(tree.machine_of("babab_dabab"), Some(id));
		assert_eq!(tree.machine_by_label("laptop"), Some(id));
		assert_eq!(tree.machine_label(id).as_deref(), Some("laptop"));
		// Every row below the root is untouched
		assert_eq!(tree.lookup(id, "photo.jpg"), Some(photo));
		assert_eq!(tree.stat(photo).unwrap().size, 3);
		assert!(tree.is_under(id, deep));
		let entry = tree.stat(id).unwrap();
		assert_eq!(entry.machine, "aabb");
		assert_eq!(entry.seen, 7);
		assert_eq!(entry.provenance, "anna");
		assert_eq!(entry.adoptions.len(), 1);
		assert_eq!(entry.adoptions[0].from_key, "");
	}

	/// A born machine root: `hosts/<device id>`, keyed, labelled, seen — and
	/// a touch where nothing changed writes nothing (the upsert idiom).
	#[test]
	fn a_born_machine_is_keyed_labelled_and_a_no_op_touch_is_no_write() {
		let mut tree = Tree::default();
		let id = tree
			.note_machine(
				None,
				MachineSpec::new("babab_dabab", "aabb", "laptop", "anna", 7),
				None,
			)
			.unwrap();
		assert_eq!(tree.path_of(id).as_deref(), Some("hosts/babab_dabab"));
		assert_eq!(tree.stat(id).unwrap().machine, "aabb");
		assert_eq!(tree.stat(id).unwrap().label, "laptop");
		assert_eq!(tree.take_dirt().len(), 3, "hosts/, the slot, the restate");
		tree.touch_machine(id, "laptop", 7);
		assert!(
			tree.take_dirt().is_empty(),
			"nothing changed, nothing written"
		);
		tree.touch_machine(id, "laptop-2", 9);
		assert_eq!(tree.take_dirt().len(), 1, "one row for the relabel");
		assert_eq!(tree.stat(id).unwrap().label, "laptop-2");
		assert_eq!(tree.stat(id).unwrap().seen, 9);
		assert_eq!(tree.machine_by_label("laptop-2"), Some(id));
	}

	/// An old savefile is unchanged by the new fields: absent = empty, and
	/// skip-when-empty keeps them out of what this box writes too.
	#[test]
	fn machine_fields_default_for_old_entries_and_ride_serde() {
		let old = Entry {
			id: 1u64.into(),
			kind: EntryKind::Dir,
			created: 3,
			..Default::default()
		};
		let json = serde_json::to_string(&old).unwrap();
		assert!(
			!json.contains("machine") && !json.contains("adoptions"),
			"{json}"
		);
		let back: Entry = serde_json::from_str(&json).unwrap();
		assert_eq!(back.id, old.id);
		assert!(back.machine.is_empty() && back.label.is_empty() && back.seen == 0);
		assert!(back.adoptions.is_empty());

		let mut tree = Tree::default();
		let id = tree
			.note_machine(
				None,
				MachineSpec::new("babab_dabab", "aabb", "laptop", "anna", 7),
				Some(Adoption {
					at: 7,
					by: "anna".into(),
					from_id: "laptop".into(),
					from_key: "ccdd".into(),
				}),
			)
			.unwrap();
		let json = serde_json::to_string(&tree).unwrap();
		let loaded: Tree = serde_json::from_str(&json).unwrap();
		let entry = loaded.stat(id).unwrap();
		assert_eq!(entry.machine, "aabb");
		assert_eq!(entry.label, "laptop");
		assert_eq!(entry.seen, 7);
		assert_eq!(entry.adoptions[0].from_key, "ccdd");
	}

	/// **Rewind is prior pointers** (docs/anchor.md): an update whose bytes
	/// differ pushes the state it displaced — newest first — and a write that
	/// says the same thing adds nothing (same blob, no row, whatever else
	/// moved).
	#[test]
	fn an_overwrite_keeps_the_prior_pointer_and_same_bytes_adds_none() {
		let mut tree = Tree::default();
		let first: BlobHash = blake3::hash(b"the first telling").into();
		let second: BlobHash = blake3::hash(b"the second telling").into();
		let third: BlobHash = blake3::hash(b"the third telling").into();
		let dir = tree
			.ensure_path(Tree::root(), ["tree", "docs"], "anna")
			.unwrap();
		let (id, born) = tree
			.upsert(dir, "notes.txt", stat_file(17, 1, Some(first)), "anna")
			.unwrap();
		assert!(born);
		assert!(
			tree.stat(id).unwrap().history.is_empty(),
			"a birth displaces nothing"
		);

		// Same bytes, a new mtime: the entry moves, the history does not
		tree
			.upsert(dir, "notes.txt", stat_file(17, 2, Some(first)), "anna")
			.unwrap();
		assert!(
			tree.stat(id).unwrap().history.is_empty(),
			"same blob ⇒ no version"
		);

		// Other bytes: the displaced state is the newest version
		tree
			.upsert(dir, "notes.txt", stat_file(19, 3, Some(second)), "bob")
			.unwrap();
		let entry = tree.stat(id).unwrap();
		assert_eq!(entry.blob, Some(second));
		assert_eq!(entry.history.len(), 1);
		assert_eq!(entry.blob, Some(second), "the live entry is the new write");
		assert_eq!(entry.history[0].blob, first, "the prior pointer");
		assert_eq!(entry.history[0].size, 17, "…with its size");
		assert_eq!(entry.history[0].mtime, 2, "…and the mtime it held");
		assert_eq!(entry.history[0].by, "anna", "who held it");
		assert!(entry.history[0].at > 0, "when it was displaced");

		// A third telling stacks newest first
		tree
			.upsert(dir, "notes.txt", stat_file(18, 4, Some(third)), "anna")
			.unwrap();
		let entry = tree.stat(id).unwrap();
		assert_eq!(
			entry.history.iter().map(|v| v.blob).collect::<Vec<_>>(),
			[second, first],
			"newest first"
		);
	}

	/// **The sealed manifest a version was held under rides the row**: the
	/// entry learns it from the write that knows one, it moves into the
	/// version on the next overwrite, and [`Tree::seals`] is what the pool's
	/// mark source reads while the row stands.
	#[test]
	fn a_versions_seal_rides_the_entry_into_the_history_and_the_marks() {
		let mut tree = Tree::default();
		let (first, second): (BlobHash, BlobHash) = (
			blake3::hash(b"sealed one").into(),
			blake3::hash(b"sealed two").into(),
		);
		let (seal_a, seal_b) = (
			Address::of(b"the first manifest"),
			Address::of(b"the second manifest"),
		);
		let dir = tree
			.ensure_path(Tree::root(), ["hosts", "laptop"], "anna")
			.unwrap();
		let (id, _) = tree
			.upsert(
				dir,
				"a.bin",
				Stat {
					pool: Some(seal_a),
					..stat_file(9, 1, Some(first))
				},
				"anna",
			)
			.unwrap();
		assert_eq!(tree.stat(id).unwrap().pool, Some(seal_a));
		assert!(tree.seals().next().is_none(), "nothing displaced yet");

		tree
			.upsert(
				dir,
				"a.bin",
				Stat {
					pool: Some(seal_b),
					..stat_file(9, 2, Some(second))
				},
				"anna",
			)
			.unwrap();
		let entry = tree.stat(id).unwrap();
		assert_eq!(
			entry.pool,
			Some(seal_b),
			"the live entry holds the new seal"
		);
		assert_eq!(
			entry.history[0].pool,
			Some(seal_a),
			"the displaced version kept the manifest its bytes were held under"
		);
		assert_eq!(tree.seals().collect::<Vec<_>>(), [seal_a]);

		let once: BlobHash = blake3::hash(b"sealed three").into();
		tree
			.upsert(dir, "a.bin", stat_file(9, 3, Some(once)), "anna")
			.unwrap();
		assert_eq!(
			tree.seals().collect::<Vec<_>>(),
			[seal_b, seal_a],
			"both prior pointers keep their manifests"
		);
	}

	/// **The bound is the box's, not the file's** (docs/anchor.md): the byte
	/// budget evicts oldest-first, and the count cap holds each entry down.
	#[test]
	fn the_boxs_budget_evicts_the_oldest_version_first() {
		let mut tree = Tree::default();
		let blob =
			|n: usize| -> BlobHash { blake3::hash(format!("tell {n}").as_bytes()).into() };
		let dir = tree
			.ensure_path(Tree::root(), ["hosts", "laptop"], "anna")
			.unwrap();
		let (id, _) = tree
			.upsert(dir, "a.bin", stat_file(10, 1, Some(blob(0))), "anna")
			.unwrap();
		for n in 1..=3 {
			tree
				.upsert(
					dir,
					"a.bin",
					stat_file(10, n as u64 + 1, Some(blob(n))),
					"anna",
				)
				.unwrap();
		}
		let entry = tree.stat(id).unwrap();
		assert_eq!(
			entry.history.iter().map(|v| v.blob).collect::<Vec<_>>(),
			[blob(2), blob(1), blob(0)],
			"newest first"
		);

		// Room for the two newest rows (20 of the 30 bytes).
		assert_eq!(tree.trim_history(8, 20), 1, "one row past the budget");
		assert_eq!(
			tree
				.stat(id)
				.unwrap()
				.history
				.iter()
				.map(|v| v.blob)
				.collect::<Vec<_>>(),
			[blob(2), blob(1)],
			"the oldest went"
		);

		// The count cap, on a budget that would keep everything.
		assert_eq!(tree.trim_history(1, u64::MAX), 1);
		assert_eq!(
			tree
				.stat(id)
				.unwrap()
				.history
				.iter()
				.map(|v| v.blob)
				.collect::<Vec<_>>(),
			[blob(2)]
		);
		assert_eq!(
			tree.trim_history(1, u64::MAX),
			0,
			"nothing over, nothing written"
		);
	}

	/// A tie at one `at` goes to the smaller entry id, then to the deeper
	/// row — the stated rule, so two boxes trim the same version.
	#[test]
	fn a_tie_goes_to_the_smaller_entry_id() {
		let mut tree = Tree::default();
		let dir = tree
			.ensure_path(Tree::root(), ["hosts", "laptop"], "anna")
			.unwrap();
		let held: BlobHash = blake3::hash(b"held").into();
		let mut ids = Vec::new();
		for name in ["a.bin", "b.bin"] {
			let (id, _) = tree
				.upsert(dir, name, stat_file(10, 1, Some(held)), "anna")
				.unwrap();
			let mut entry = tree.stat(id).unwrap().clone();
			entry.history = vec![Version {
				blob: held,
				size: 10,
				mtime: 1,
				by: "anna".into(),
				at: 500,
				pool: None,
			}];
			// The replay path carries an entry whole — the one way a test
			// states a displacement time instead of living with `now`
			tree.apply(&Op::TreeUpsert {
				entry,
				parent: dir,
				name: name.into(),
			});
			ids.push(id);
		}
		ids.sort();
		// Room for one of the two rows.
		assert_eq!(tree.trim_history(8, 10), 1);
		assert!(
			tree.stat(ids[0]).unwrap().history.is_empty(),
			"the smaller id went"
		);
		assert_eq!(
			tree.stat(ids[1]).unwrap().history.len(),
			1,
			"the larger stays"
		);
	}

	/// **A version bigger than the whole budget is simply not kept** — and
	/// the live entry is untouched (docs/anchor.md).
	#[test]
	fn a_version_bigger_than_the_whole_budget_is_not_kept() {
		let mut tree = Tree::default();
		let live: BlobHash = blake3::hash(b"the live copy").into();
		let dir = tree
			.ensure_path(Tree::root(), ["hosts", "laptop"], "anna")
			.unwrap();
		let (id, _) = tree
			.upsert(
				dir,
				"big.bin",
				stat_file(100, 1, Some(blake3::hash(b"was 100 bytes").into())),
				"anna",
			)
			.unwrap();
		tree
			.upsert(dir, "big.bin", stat_file(100, 2, Some(live)), "anna")
			.unwrap();
		assert_eq!(
			tree.stat(id).unwrap().history.len(),
			1,
			"the row was pushed"
		);

		assert_eq!(tree.trim_history(8, 50), 1, "the budget took it back");
		let entry = tree.stat(id).unwrap();
		assert!(
			entry.history.is_empty(),
			"a version bigger than the budget is not kept"
		);
		assert_eq!(entry.blob, Some(live), "the live copy is untouched");
		assert_eq!((entry.size, entry.mtime), (100, 2));
	}

	/// **A restore is a normal write** (docs/dacru.md §History): the picked
	/// version becomes the entry's state, what it displaced becomes the
	/// newest version, the write is the restorer's, and the picked row is
	/// consumed — an undo of an undo is where you were.
	#[test]
	fn a_restore_is_a_write_and_the_displaced_state_becomes_a_version() {
		let mut tree = Tree::default();
		let one: BlobHash = blake3::hash(b"one").into();
		let two: BlobHash = blake3::hash(b"two").into();
		let three: BlobHash = blake3::hash(b"three").into();
		let dir = tree
			.ensure_path(Tree::root(), ["tree", "docs"], "anna")
			.unwrap();
		let (id, _) = tree
			.upsert(dir, "notes.txt", stat_file(7, 1, Some(one)), "anna")
			.unwrap();
		tree
			.upsert(dir, "notes.txt", stat_file(7, 2, Some(two)), "anna")
			.unwrap();
		tree
			.upsert(dir, "notes.txt", stat_file(9, 3, Some(three)), "anna")
			.unwrap();
		let _ = tree.take_dirt();

		// One step back: the first telling is current again
		assert_eq!(
			tree
				.restore_version(id, &Pick::Back(1), "bob", 9_000)
				.unwrap(),
			1
		);
		let entry = tree.stat(id).unwrap();
		assert_eq!(entry.blob, Some(one), "the version is current");
		assert_eq!(
			(entry.size, entry.mtime),
			(7, 1),
			"…with its size and mtime"
		);
		assert_eq!(entry.provenance, "bob", "the write is the restorer's");
		assert_eq!(
			entry.history.iter().map(|v| v.blob).collect::<Vec<_>>(),
			[three, two],
			"what it displaced is step 0; the picked row is current, not prior"
		);
		assert_eq!(entry.history[0].by, "anna", "held by whoever held it");
		assert_eq!(entry.history[0].at, 9_000, "stamped the way the write was");
		assert_eq!(entry.history[0].size, 9);

		// The restore itself is a journaled upsert under the same slot, and
		// the bytes index followed it
		let op = tree.take_dirt().into_iter().find_map(|op| match op {
			Op::TreeUpsert { entry, .. } => Some(entry),
			_ => None,
		});
		let op = op.expect("a restore journals one upsert");
		assert_eq!(op.id, id);
		assert_eq!(op.blob, Some(one));
		assert!(
			tree.named(&one).contains(&id),
			"the index follows the restore"
		);
		assert!(
			!tree.named(&three).contains(&id),
			"…off the bytes it displaced"
		);

		// A pin by the bytes' front resolves the same way
		let prefix = three.hex()[..12].to_string();
		assert_eq!(
			Pick::B3(prefix)
				.resolve(&tree.stat(id).unwrap().history)
				.unwrap(),
			0
		);
	}

	/// A pick resolves deterministically: the newest, one counted back, a
	/// bytes prefix (which must be unambiguous), or the state current at a
	/// time — the newest row displaced at or before it.
	#[test]
	fn a_pick_resolves_deterministically() {
		let blob =
			|n: usize| -> BlobHash { blake3::hash(format!("pick {n}").as_bytes()).into() };
		let version = |n: usize, at: u64| Version {
			blob: blob(n),
			size: n as u64,
			mtime: at,
			by: "anna".into(),
			at,
			pool: None,
		};
		let versions = vec![version(3, 300), version(2, 200), version(1, 100)];
		assert_eq!(Pick::Newest.resolve(&versions).unwrap(), 0);
		assert_eq!(Pick::Back(2).resolve(&versions).unwrap(), 2);
		assert!(Pick::Back(3).resolve(&versions).is_err(), "past the oldest");
		assert_eq!(
			Pick::When(250).resolve(&versions).unwrap(),
			1,
			"current at 250"
		);
		assert_eq!(Pick::When(300).resolve(&versions).unwrap(), 0);
		assert!(
			Pick::When(50).resolve(&versions).is_err(),
			"older than every row"
		);
		let front = blob(2).hex()[..8].to_string();
		assert_eq!(Pick::B3(front).resolve(&versions).unwrap(), 1);
		assert!(
			Pick::B3("zzzz".into()).resolve(&versions).is_err(),
			"no such bytes"
		);

		// Two rows over one address: a prefix that names both refuses
		let twins = vec![version(1, 300), version(1, 200)];
		let err = Pick::B3(blob(1).hex()[..8].to_string())
			.resolve(&twins)
			.unwrap_err();
		assert!(err.contains("More than one"), "{err}");
		assert!(Pick::Newest.resolve(&[]).is_err(), "nothing's replaced it");
	}

	/// **The same slot derives the same id on two boxes** — the point of
	/// deriving entry ids from `(parent, name)` rather than drawing them:
	/// two ingests of one path fold to one entry
	/// (`docs/family_services.md`, kurji).
	#[test]
	fn the_same_slot_derives_the_same_id_on_two_boxes() {
		let (mut a, mut b) = (Tree::default(), Tree::default());
		let stat = stat_file(3, 1, None);
		let (left, _) = a.upsert(Tree::root(), "shared.txt", stat, "anna").unwrap();
		let (right, _) = b.upsert(Tree::root(), "shared.txt", stat, "bob").unwrap();
		assert_eq!(left, right, "one path, one id, whichever box");

		// A different slot is a different id.
		let (other, _) = a.upsert(Tree::root(), "other.txt", stat, "anna").unwrap();
		assert_ne!(other, left);
	}
}
