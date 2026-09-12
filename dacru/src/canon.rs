//! The tree room — the canonical, human-owned root, writable from the
//! mount (docs/anchor.md M3). *Organize by hand with a file manager, once,
//! for every machine.* Since docs/kurji.md seam 4 it mounts at the root
//! itself, not behind a `tree/` name: the four doors (`.by-id/`, `hosts/`,
//! `chunks/`, `kurji/`) are carved out of its namespace and everything
//! else at the root is this room, unchanged (`dacru/src/fs.rs`).
//!
//! Reads are the hosts room's rules verbatim: placeholders with correct
//! sizes, payloads move on `open()` through the shared blob cache, never
//! sooner, `ENOSPC` when the quota's spent. What this room adds is the
//! write path, and it is journal-shaped all the way down:
//!
//! ```text
//! syscall -> local view -> journal (fsync'd) -> [drain (HTTP) -> ack]
//! ```
//!
//! Every mutation applies to the local view first (your `mv` is visible
//! before the wire is) and lands in the room's [`TreeQueue`] — one
//! [`Op`] per fsync'd line, paths not ids, since server ids don't exist
//! until an op lands — and the syscall answers there: **the ack is the
//! journal**. The bracketed half is the courier's ([`crate::drain`]):
//! FIFO into kurji's `tree/` write doors, offline just a slower drain,
//! a refused op (a collision another machine won) surfaced, dropped, and
//! the view converging back on the node's truth. What the drainer
//! settles, the room folds in at its next syscall ([`Self::settle`]).
//! **Dropping a file in is a birth**: the bytes spool beside the journal
//! (the shape `client::upload` proved), ride the ingest blobs door, and
//! a `tree/link` names them.
//!
//! Reads never dial either (D9): a listing the room holds answers at once
//! — stale past [`room::FRESH`], refreshed behind the answer, which is the
//! honest mechanism two machines share: machine B sees machine A's edit
//! within that bound. A listing never held, or the bytes behind a
//! placeholder, are one bounded wait on the [`Courier`]: `EAGAIN` past
//! its patience, never a frozen mount. While this device's own ops are
//! still queued **for a directory**, that directory's truth is here (like
//! the chunk world's dirty notes) and its listing doesn't refetch under
//! them.
//!
//! The machinery under all of that is [`crate::room`]'s, shared with the
//! other three rooms (D1): the mint, the errands, the freshness ladder,
//! the write buffers, the fault-in, the errnos, the fold of what the
//! drainer settled. What's left here is the tree's own — its ops, its
//! paths, its collision rules.
//!
//! FUSE-agnostic and in the library half, like [`crate::hosts`], so the
//! talebox `it` suite drives the syscall surface against a real node with
//! no kernel in the loop.
//! raw guards: the takes below `#[cfg(test)]` are deliberate. Every
//! production lock in this crate goes through `lock_ok` (`src/lock.rs`),
//! which also clears the poison and names the caller once; in a test a
//! poisoned lock is a finding and it should be loud.

use std::{
	collections::{BTreeMap, HashMap},
	path::Path,
	sync::{Arc, Mutex},
	time::Instant,
};

use client::{blobs::BlobCache, conn::Config};
use serde::{Deserialize, Serialize};

pub use crate::room::{HOLD, TREE_BIT};
use crate::{
	clock,
	courier::{Courier, Errands, Fetch, Landed},
	drain::TreeQueue,
	lock::LockOk,
	room::{self, Badges, Entry, Fold, Freshening, Hold, Meta, Mint, Room},
	world::Action,
};

/// The room's own root — no longer named at the mount (the `tree/` door
/// retired into the root itself, docs/kurji.md seam 4); `fs.rs` still
/// gives this inode a value distinct from the FUSE root's so the two can
/// be told apart, exactly the way `CHUNKS_INO` shadows the world's root.
pub const TREE_ROOT_INO: u64 = TREE_BIT | 1;
/// The name the **wire** still asks by (`Fetch::RootId`, below) — the
/// node's own name for its canonical tree root. Unrelated to how the
/// FUSE surface presents this room now; that naming is `fs.rs`'s call.
pub const TREE_NAME: &str = "tree";

/// Every queued op's resource starts with this; the rest is minted, so no
/// two ops ever coalesce (each one is its own promise).
pub const RESOURCE_PREFIX: &str = "media/tree/";

/// What this room calls itself in a log line.
const WHO: &str = "tree";

/// Is this inode the tree room's to answer?
pub fn in_room(ino: u64) -> bool { matches!(room::route_bit(ino), Some(room::Bit::Tree)) }

/// One journaled write, exactly as it crosses the disk. Paths are relative
/// to `tree/` and captured at queue time — FIFO replay is what keeps them
/// meaning what they meant.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "verb", rename_all = "lowercase")]
pub(crate) enum Op {
	Mkdir {
		path: String,
	},
	Mv {
		from: String,
		to: String,
	},
	Rm {
		path: String,
	},
	/// The birth: content spooled locally as `spool`, sent through the
	/// blobs door, then named by `tree/link`. A `rewrite` is the same op
	/// over an entry the node already holds: the old entry is `rm`'d on the
	/// way, inside this one line — two lines would let a full queue keep
	/// the `rm` and lose the `link`, and the drain delete both versions.
	Link {
		path: String,
		blake3: String,
		size: u64,
		mtime: u64,
		spool: String,
		#[serde(default, skip_serializing_if = "is_false")]
		rewrite: bool,
	},
}

fn is_false(b: &bool) -> bool { !*b }

impl Op {
	/// `path` split into the door's `(parent, name)` spelling.
	pub fn split(path: &str) -> (&str, &str) {
		match path.rsplit_once('/') {
			Some((parent, name)) => (parent, name),
			None => ("", path),
		}
	}
}

/// What the room knows about one entry.
#[derive(Debug, Clone)]
struct Node {
	parent: u64,
	name: String,
	/// The node-side id, once the op that births it has been acked (or the
	/// entry arrived from a listing).
	id: Option<String>,
	is_dir: bool,
	size: u64,
	mtime_ns: u64,
	blake3: Option<String>,
}

pub struct TreeRoom {
	errands: Errands,
	/// Shared with the hosts room: one cache, one quota.
	cache: Arc<Mutex<BlobCache>>,
	/// The write path's home — every mutation lands here first, always;
	/// the courier's drainer carries it from there.
	queue: Arc<Mutex<TreeQueue>>,
	nodes: HashMap<u64, Node>,
	kids: HashMap<u64, BTreeMap<String, u64>>,
	/// Session-stable inos per server id — an open fd survives a refresh.
	mint: Mint,
	/// When each listing was last learned from the node. Absent = never
	/// held (or forgotten): the next ask waits for the node.
	fresh: HashMap<u64, Instant>,
	/// The server id of `tree/` itself, once learned.
	base_id: Option<String>,
	/// Which local node each queued op will name when it acks.
	queued_ino: HashMap<String, u64>,
	/// Which directories each queued op touches — and, folded the other
	/// way round, how many queued ops touch each directory. That is what
	/// makes "my truth is here" a statement about *one* directory (R11):
	/// the room-wide count answered `[]` for every directory it had never
	/// listed, so a mount that came up offline over a leftover queue read
	/// as an empty tree instead of one still on its way.
	queued_dirs: HashMap<String, Vec<u64>>,
	pending_in: HashMap<u64, usize>,
	/// Open write buffers — a file being dropped in.
	bufs: Hold,
	/// Opened (read) files, each held open for as long as it is (P5).
	opened: room::Opened,
}

impl TreeRoom {
	/// A room with a courier of its own — a one-shot process's shape (the
	/// `it` suite). The mount shares one courier: [`Self::with_courier`].
	/// `data` is dacru's data dir: the journal and spool live under it
	/// (`tree-journal/`, `tree-spool/`). `quota` bounds the queue itself —
	/// pressure refuses new writes visibly (`ENOSPC`), never trims.
	pub fn new(
		cfg: Config,
		token: Option<String>,
		cache: Arc<Mutex<BlobCache>>,
		data: &Path,
		quota: Option<u64>,
	) -> std::io::Result<Self> {
		Self::with_courier(Courier::spawn(cfg, None, token)?, cache, data, quota)
	}

	pub fn with_courier(
		courier: Courier,
		cache: Arc<Mutex<BlobCache>>,
		data: &Path,
		quota: Option<u64>,
	) -> std::io::Result<Self> {
		let queue = Arc::new(Mutex::new(TreeQueue::open(data, quota)?));
		// The drainer's from here on: what a previous mount left goes first
		courier.adopt(queue.clone());
		Ok(Self {
			errands: Errands::new(WHO, courier),
			cache,
			queue,
			nodes: HashMap::new(),
			kids: HashMap::new(),
			mint: Mint::new(room::Bit::Tree),
			fresh: HashMap::new(),
			base_id: None,
			queued_ino: HashMap::new(),
			queued_dirs: HashMap::new(),
			pending_in: HashMap::new(),
			bufs: Hold::new(HOLD),
			opened: room::Opened::new(),
		})
	}

	/// How many requests the wire made on this room's behalf.
	pub fn wire_calls(&self) -> u64 { self.errands.calls() }

	/// Writes still on their way home — the grey check's number.
	pub fn pending_count(&self) -> usize { self.queue.lock_ok().pending_count() }

	/// Bytes the (shared) cache holds.
	pub fn cached_bytes(&self) -> u64 { self.cache.lock_ok().used() }

	/// The entry id behind an inode — the xattr badge.
	pub fn id_of(&self, ino: u64) -> Option<String> {
		if ino == TREE_ROOT_INO {
			return self.base_id.clone();
		}
		self.nodes.get(&ino).and_then(|n| n.id.clone())
	}

	/// A file whose bytes haven't been faulted in yet.
	pub fn is_placeholder(&self, ino: u64) -> bool {
		self.nodes.get(&ino).is_some_and(|n| {
			!n.is_dir && room::is_placeholder(&self.cache, n.blake3.as_deref(), false)
		})
	}

	/// Drops every listing's freshness — the nudge a resource ping gives:
	/// the next ask waits for the node instead of serving what's here.
	pub fn forget(&mut self) { self.fresh.clear(); }

	// ── what the drainer settled ───────────────────────────────────────

	/// What the drainer settled since the last syscall, folded in: a
	/// landed op names its node; one that will never land takes its entry
	/// with it, and the node's truth returns on the next listing. Answers
	/// how many.
	fn settle(&mut self) -> usize {
		let (settled, requests) = self.queue.lock_ok().take_settled();
		self.errands.drainer_asked(requests);
		let n = settled.len();
		for fold in room::settle(WHO, &mut self.queued_ino, settled) {
			match fold {
				Fold::Landed { op, ino, id } => {
					self.unqueue(&op);
					if let Some(ino) = ino {
						if let Some(node) = self.nodes.get_mut(&ino) {
							node.id = Some(id.clone());
						}
						self.mint.names(&id, ino);
					}
				},
				Fold::Gone { op, ino, refused } => {
					self.unqueue(&op);
					// R7: the entry goes with the op. It used to stay, with no
					// id — and `learn` re-merges every unlanded local entry
					// into each fresh listing, so a refused folder haunted the
					// view for the rest of the mount, and no amount of
					// re-listing could make it go away.
					if let Some(ino) = ino {
						self.forget_birth(ino);
					}
					// A refusal means the node knows something this room
					// doesn't: every listing goes stale, not just this one's
					if refused.is_some() {
						self.forget();
					}
				},
			}
		}
		n
	}

	/// An op is off the queue: the directories it was holding local are
	/// one op less pending.
	fn unqueue(&mut self, op: &str) {
		for dir in self.queued_dirs.remove(op).unwrap_or_default() {
			if let Some(left) = self.pending_in.get_mut(&dir) {
				*left = left.saturating_sub(1);
				if *left == 0 {
					self.pending_in.remove(&dir);
				}
			}
		}
	}

	/// An entry whose birth will never land: out of the view, out of its
	/// parent's listing, out of the mint. Descendants of a refused folder
	/// become unreachable with it — nothing lists them, and the node's own
	/// listing is the truth from here.
	fn forget_birth(&mut self, ino: u64) {
		self.bufs.forget(ino);
		self.opened.remove(&ino);
		self.kids.remove(&ino);
		self.fresh.remove(&ino);
		if let Some(node) = self.nodes.remove(&ino) {
			if let Some(kids) = self.kids.get_mut(&node.parent) {
				kids.remove(&node.name);
			}
			if let Some(id) = node.id {
				self.mint.forget(&id);
			}
		}
	}

	/// Drains now and waits for the pass to end — the explicit verb a
	/// one-shot consumer (the `it` suite) uses; the mount never does, its
	/// syscalls answer once the line is down. Answers how many ops settled.
	pub fn drain(&mut self) -> usize {
		self.errands.courier().drain(room::DRAIN_PATIENCE);
		self.settle()
	}

	// ── the projection ─────────────────────────────────────────────────

	/// The `/`-path of an inode, relative to `tree/` (`""` is the root).
	fn path_of(&self, ino: u64) -> Option<String> {
		if ino == TREE_ROOT_INO {
			return Some(String::new());
		}
		let mut parts: Vec<&str> = Vec::new();
		let mut cur = ino;
		while cur != TREE_ROOT_INO {
			let node = self.nodes.get(&cur)?;
			parts.push(&node.name);
			cur = node.parent;
		}
		parts.reverse();
		Some(parts.join("/"))
	}

	/// Is `dir` at-or-under `ino`? The local cycle check.
	fn is_under(&self, ino: u64, dir: u64) -> bool {
		let mut cur = dir;
		loop {
			if cur == ino {
				return true;
			}
			if cur == TREE_ROOT_INO {
				return false;
			}
			match self.nodes.get(&cur) {
				Some(n) => cur = n.parent,
				None => return false,
			}
		}
	}

	fn meta_of(&self, ino: u64) -> Option<Meta> {
		if ino == TREE_ROOT_INO {
			return Some(Meta {
				ino,
				is_dir: true,
				size: 0,
				mtime_ns: 0,
			});
		}
		self.nodes.get(&ino).map(|n| Meta {
			ino,
			is_dir: n.is_dir,
			// An open write buffer is the size's truth until release commits
			// it — so a refused release leaves the entry as it was
			size: self.bufs.size(ino).unwrap_or(n.size),
			mtime_ns: n.mtime_ns,
		})
	}

	/// The server id behind a dir ino. `Ok(None)` is the honest gap: the
	/// room's root before the node holds a `tree/` at all — or a dir this
	/// device made that hasn't landed yet.
	fn id_of_dir(&mut self, ino: u64) -> Result<Option<String>, i32> {
		if ino != TREE_ROOT_INO {
			let n = self.nodes.get(&ino).ok_or(libc::ENOENT)?;
			if !n.is_dir {
				return Err(libc::ENOTDIR);
			}
			return Ok(n.id.clone());
		}
		if self.base_id.is_some() {
			return Ok(self.base_id.clone());
		}
		match self.errands.ask(Fetch::RootId(TREE_NAME))? {
			Landed::RootId(Some(row)) => {
				self.base_id = Some(row.id.clone());
				Ok(Some(row.id))
			},
			// Nothing organized yet — an empty room, not an error
			Landed::RootId(None) => Ok(None),
			_ => Err(libc::EIO),
		}
	}

	/// A listing the node just answered, folded in as `ino`'s children —
	/// merged with what this device made and hasn't landed yet, which the
	/// node can't know about.
	fn learn(&mut self, ino: u64, landed: Landed) -> Result<(), i32> {
		let rows = match landed {
			Landed::Listing(Some(rows)) => rows,
			Landed::Listing(None) => return Err(libc::ENOENT),
			_ => return Err(libc::EIO),
		};
		let mut kids = BTreeMap::new();
		for row in &rows {
			let child = self.mint.of(&row.id);
			self.nodes.insert(child, Node {
				parent: ino,
				name: row.name.clone(),
				id: Some(row.id.clone()),
				is_dir: row.is_dir(),
				size: row.size,
				mtime_ns: row.mtime,
				blake3: row.blake3.clone(),
			});
			kids.insert(row.name.clone(), child);
		}
		if let Some(local) = self.kids.get(&ino) {
			for (name, child) in local {
				let unlanded = self.nodes.get(child).is_some_and(|n| n.id.is_none());
				if unlanded && !kids.contains_key(name) {
					kids.insert(name.clone(), *child);
				}
			}
		}
		self.kids.insert(ino, kids);
		self.fresh.insert(ino, Instant::now());
		Ok(())
	}

	/// A directory's listing: the shared ladder ([`room::freshen`]) —
	/// fresh, or held and refreshed behind the answer, or, never held,
	/// waited for, bounded — wrapped in this room's own local-truth guard.
	///
	/// The guard is a directory at a time (R11). While one of this device's
	/// ops is queued *for this directory*, its truth is here: a listing
	/// would answer with the directory as it was before the op. It used to
	/// be the room-wide pending count, which meant any queued write
	/// manufactured an **empty** listing for every directory the room had
	/// never fetched — so a mount that came up offline over a leftover
	/// queue read the whole tree as `[]` instead of "still coming", and a
	/// person re-dropped files that were never lost.
	fn listing(&mut self, ino: u64) -> Result<(), i32> {
		if self.nodes.get(&ino).is_some_and(|n| !n.is_dir) {
			return Err(libc::ENOTDIR);
		}
		let since = self.fresh.get(&ino).copied();
		if room::rung(since, room::freshness()) == room::Rung::Serve {
			return Ok(());
		}
		if self.pending_in.contains_key(&ino) {
			// Serve the local view; freshness returns when this dir's ops land
			self.kids.entry(ino).or_default();
			return Ok(());
		}
		let Some(dir_id) = self.id_of_dir(ino)? else {
			// Nothing on the node to list: the local view is the whole view
			self.kids.entry(ino).or_default();
			self.fresh.insert(ino, Instant::now());
			return Ok(());
		};
		let fetch = Fetch::Listing { dir_id };
		match room::freshen(&mut self.errands, since, room::freshness(), fetch) {
			Freshening::Held | Freshening::Serve => Ok(()),
			Freshening::Learn(landed) => self.learn(ino, landed),
			// Still coming, or the wire failed: what's here answers if
			// anything is, and stays soft-stale so nobody waits again
			Freshening::Cold(errno) => match self.kids.get(&ino) {
				Some(_) => {
					self.fresh.insert(ino, room::soft_stale(room::freshness()));
					Ok(())
				},
				None => Err(errno),
			},
		}
	}

	/// Lands one op in the journal (fsync'd), remembering which local node
	/// it will name and which directories it holds local, and nudges the
	/// drainer. Quota pressure refuses visibly: `ENOSPC`; a line that won't
	/// land is `EIO`.
	fn journal_op(&mut self, op: &Op, ino: Option<u64>, dirs: &[u64]) -> Result<(), i32> {
		let pushed = self.queue.lock_ok().push(op);
		let op_id = pushed.map_err(|err| room::wont_land(WHO, "journal a write", err))?;
		self.journaled(op_id, ino, dirs);
		Ok(())
	}

	/// A line is down: remember what it names, forget what's on its way
	/// about the directories it changes, and nudge the drainer.
	fn journaled(&mut self, op_id: String, ino: Option<u64>, dirs: &[u64]) {
		if let Some(ino) = ino {
			self.queued_ino.insert(op_id.clone(), ino);
		}
		for dir in dirs {
			*self.pending_in.entry(*dir).or_insert(0) += 1;
			// A listing of this dir on its way would land it as it was before
			// the write. Only this dir's, though (P10): the tree's root id
			// and another dir's listing are still true, and dropping them all
			// meant a stream of writes kept restarting every refresh.
			if let Some(id) = self.id_known(*dir) {
				self.errands.wrote(&id);
			}
		}
		self.queued_dirs.insert(op_id, dirs.to_vec());
		self.errands.courier().nudge();
	}

	/// The node's own id for a directory, if this room knows it — never a
	/// question for the wire.
	fn id_known(&self, ino: u64) -> Option<String> {
		if ino == TREE_ROOT_INO {
			return self.base_id.clone();
		}
		self.nodes.get(&ino).and_then(|n| n.id.clone())
	}

	// ── the read syscalls ──────────────────────────────────────────────

	/// `getattr` — answers what's known, never waits; a stale parent
	/// listing refreshes behind the answer.
	pub fn attr(&mut self, ino: u64) -> Result<Meta, i32> {
		self.settle();
		if ino == TREE_ROOT_INO {
			return self.meta_of(ino).ok_or(libc::ENOENT);
		}
		let parent = self.nodes.get(&ino).ok_or(libc::ENOENT)?.parent;
		if room::rung(self.fresh.get(&parent).copied(), room::freshness())
			== room::Rung::Refresh
		{
			self.listing(parent).ok();
		}
		self.meta_of(ino).ok_or(libc::ENOENT)
	}

	/// `lookup`.
	pub fn lookup(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		self.settle();
		self.listing(parent)?;
		let ino = self
			.kids
			.get(&parent)
			.and_then(|k| k.get(name).copied())
			.ok_or(libc::ENOENT)?;
		self.meta_of(ino).ok_or(libc::ENOENT)
	}

	/// One page of a dir's rows — `want` bounds it, and the whole listing
	/// is just the widest page.
	fn page(&mut self, ino: u64, from: usize, want: usize) -> Result<Vec<Entry>, i32> {
		self.settle();
		if ino != TREE_ROOT_INO && !self.nodes.get(&ino).is_some_and(|n| n.is_dir) {
			return Err(if self.nodes.contains_key(&ino) {
				libc::ENOTDIR
			} else {
				libc::ENOENT
			});
		}
		self.listing(ino)?;
		let Some(kids) = self.kids.get(&ino) else {
			return Ok(Vec::new());
		};
		let rows: Vec<(String, u64)> = kids
			.iter()
			.skip(from)
			.take(want)
			.map(|(name, child)| (name.clone(), *child))
			.collect();
		Ok(
			rows
				.into_iter()
				.map(|(name, child)| Entry {
					name,
					ino: child,
					is_dir: self.nodes.get(&child).is_some_and(|n| n.is_dir),
				})
				.collect(),
		)
	}

	/// `readdir`, whole — the convenience for a one-shot consumer, which is
	/// what the talebox `it` suite is when it drives this room without a
	/// kernel. The kernel's own answer is [`Room::readdir`], a page at a
	/// time; this one is not on its way out.
	pub fn readdir(&mut self, ino: u64) -> Result<Vec<Entry>, i32> {
		self.page(ino, 0, usize::MAX)
	}

	// ── the write syscalls — each one journals ─────────────────────────

	/// `mkdir`.
	pub fn mkdir(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		self.settle();
		room::check_name(name)?;
		self.listing(parent).ok(); // best effort — offline mkdir still works
		if !(parent == TREE_ROOT_INO || self.nodes.get(&parent).is_some_and(|n| n.is_dir)) {
			return Err(libc::ENOTDIR);
		}
		if self.kids.get(&parent).is_some_and(|k| k.contains_key(name)) {
			return Err(libc::EEXIST);
		}
		let ino = self.mint.alloc();
		self.nodes.insert(ino, Node {
			parent,
			name: name.into(),
			id: None,
			is_dir: true,
			size: 0,
			mtime_ns: clock::now_ns(),
			blake3: None,
		});
		let path = self.path_of(ino).ok_or(libc::EIO)?;
		if let Err(errno) = self.journal_op(&Op::Mkdir { path }, Some(ino), &[parent]) {
			self.nodes.remove(&ino);
			return Err(errno);
		}
		self
			.kids
			.entry(parent)
			.or_default()
			.insert(name.into(), ino);
		self.meta_of(ino).ok_or(libc::EIO)
	}

	/// `rename` — a metadata op: instant, no bytes, one journal line.
	pub fn rename(
		&mut self,
		parent: u64,
		name: &str,
		new_parent: u64,
		new_name: &str,
	) -> Result<(), i32> {
		self.settle();
		room::check_name(new_name)?;
		self.listing(parent).ok();
		self.listing(new_parent).ok();
		let ino = self
			.kids
			.get(&parent)
			.and_then(|k| k.get(name).copied())
			.ok_or(libc::ENOENT)?;
		if !(new_parent == TREE_ROOT_INO
			|| self.nodes.get(&new_parent).is_some_and(|n| n.is_dir))
		{
			return Err(libc::ENOTDIR);
		}
		if parent == new_parent && name == new_name {
			return Ok(());
		}
		// A collision refuses — visible, never a silent clobber
		if self
			.kids
			.get(&new_parent)
			.is_some_and(|k| k.contains_key(new_name))
		{
			return Err(libc::EEXIST);
		}
		// A folder can't move into itself
		if self.nodes.get(&ino).is_some_and(|n| n.is_dir) && self.is_under(ino, new_parent) {
			return Err(libc::EINVAL);
		}
		let from = self.path_of(ino).ok_or(libc::EIO)?;
		let to = match self.path_of(new_parent).ok_or(libc::EIO)?.as_str() {
			"" => new_name.to_string(),
			dir => format!("{dir}/{new_name}"),
		};
		// The journal first — a refused queue must not half-apply
		self.journal_op(&Op::Mv { from, to }, None, &[parent, new_parent])?;
		if let Some(k) = self.kids.get_mut(&parent) {
			k.remove(name);
		}
		let node = self.nodes.get_mut(&ino).ok_or(libc::ENOENT)?;
		node.parent = new_parent;
		node.name = new_name.into();
		self
			.kids
			.entry(new_parent)
			.or_default()
			.insert(new_name.into(), ino);
		Ok(())
	}

	/// `unlink` — a demotion from views: the entry goes, the bytes don't.
	pub fn unlink(&mut self, parent: u64, name: &str) -> Result<(), i32> {
		self.settle();
		self.listing(parent).ok();
		let ino = self
			.kids
			.get(&parent)
			.and_then(|k| k.get(name).copied())
			.ok_or(libc::ENOENT)?;
		if self.nodes.get(&ino).is_some_and(|n| n.is_dir) {
			return Err(libc::EISDIR);
		}
		let path = self.path_of(ino).ok_or(libc::EIO)?;
		self.journal_op(&Op::Rm { path }, None, &[parent])?;
		if let Some(k) = self.kids.get_mut(&parent) {
			k.remove(name);
		}
		if let Some(node) = self.nodes.remove(&ino)
			&& let Some(id) = node.id
		{
			self.mint.forget(&id);
		}
		Ok(())
	}

	/// `rmdir` — empty dirs only, like everywhere.
	pub fn rmdir(&mut self, parent: u64, name: &str) -> Result<(), i32> {
		self.settle();
		self.listing(parent).ok();
		let ino = self
			.kids
			.get(&parent)
			.and_then(|k| k.get(name).copied())
			.ok_or(libc::ENOENT)?;
		if !self.nodes.get(&ino).is_some_and(|n| n.is_dir) {
			return Err(libc::ENOTDIR);
		}
		self.listing(ino).ok();
		if self.kids.get(&ino).is_some_and(|k| !k.is_empty()) {
			return Err(libc::ENOTEMPTY);
		}
		let path = self.path_of(ino).ok_or(libc::EIO)?;
		self.journal_op(&Op::Rm { path }, None, &[parent])?;
		if let Some(k) = self.kids.get_mut(&parent) {
			k.remove(name);
		}
		self.kids.remove(&ino);
		if let Some(node) = self.nodes.remove(&ino)
			&& let Some(id) = node.id
		{
			self.mint.forget(&id);
		}
		Ok(())
	}

	/// `create` — the start of a birth: an empty file and an open write
	/// buffer. Over an existing file it's a rewrite (the old entry will
	/// unlink and a fresh one be born at release).
	pub fn create(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		self.settle();
		room::check_name(name)?;
		self.listing(parent).ok();
		if !(parent == TREE_ROOT_INO || self.nodes.get(&parent).is_some_and(|n| n.is_dir)) {
			return Err(libc::ENOTDIR);
		}
		let existing = self.kids.get(&parent).and_then(|k| k.get(name).copied());
		let ino = match existing {
			Some(ino) => {
				if self.nodes.get(&ino).is_some_and(|n| n.is_dir) {
					return Err(libc::EISDIR);
				}
				ino
			},
			None => {
				let ino = self.mint.alloc();
				self.nodes.insert(ino, Node {
					parent,
					name: name.into(),
					id: None,
					is_dir: false,
					size: 0,
					mtime_ns: clock::now_ns(),
					blake3: None,
				});
				self
					.kids
					.entry(parent)
					.or_default()
					.insert(name.into(), ino);
				ino
			},
		};
		self.bufs.start(ino);
		self.meta_of(ino).ok_or(libc::EIO)
	}

	/// `open`. Reads fault the payload in through the shared cache (or the
	/// open buffer) — bounded, `EAGAIN` while the bytes are still coming; a
	/// write-open must truncate — editing anchored bytes in place isn't a
	/// thing the room sells yet (deferred, named), a rewrite is.
	pub fn open(&mut self, ino: u64, write: bool, trunc: bool) -> Result<(), i32> {
		self.settle();
		let node = self.nodes.get(&ino).ok_or(libc::ENOENT)?;
		if node.is_dir {
			return Err(libc::EISDIR);
		}
		if write {
			if self.bufs.holds(ino) {
				if trunc {
					self.bufs.start(ino);
				}
				return Ok(());
			}
			if !trunc {
				return Err(libc::EPERM);
			}
			self.bufs.start(ino);
			return Ok(());
		}
		if self.bufs.holds(ino) {
			return Ok(());
		}
		let hex = node.blake3.clone().ok_or(libc::ENODATA)?;
		let Self {
			cache,
			errands,
			opened,
			..
		} = self;
		let path = room::fault_in(cache, WHO, &hex, || blob(errands, &hex))?;
		opened.insert(ino, path);
		Ok(())
	}

	/// `truncate` (setattr's size) — belongs to an open write buffer;
	/// resizing anchored bytes in place isn't a thing the room sells.
	pub fn truncate(&mut self, ino: u64, size: u64) -> Result<(), i32> {
		self.bufs.truncate(ino, size)
	}

	/// `write` — into the open buffer; the wire sees nothing until release.
	pub fn write(&mut self, ino: u64, offset: u64, data: &[u8]) -> Result<u32, i32> {
		self.bufs.write(ino, offset, data)
	}

	/// `read` — out of the open buffer if a file is being dropped in, and
	/// otherwise out of the payload the cache holds, faulted back in once if
	/// the cache moved under an open handle.
	pub fn read(&mut self, ino: u64, offset: u64, size: u32) -> Result<Vec<u8>, i32> {
		if let Some(bytes) = self.bufs.read(ino, offset, size) {
			return Ok(bytes);
		}
		if !self.opened.contains_key(&ino) {
			// The fault-in path the crawler rule allows here: a read is an
			// explicit gesture, and it folds in whatever the drainer settled
			self.settle();
		}
		// An open handle keeps reading even if the entry went (POSIX); the
		// hash is only what a re-fault would need
		let hex = match (self.bytes_of(ino), self.opened.contains_key(&ino)) {
			(Ok(hex), _) => Some(hex),
			(Err(_), true) => None,
			(Err(errno), false) => return Err(errno),
		};
		let Self {
			cache,
			errands,
			opened,
			..
		} = self;
		room::read_open(opened, ino, offset, size, || match &hex {
			Some(hex) => room::fault_in(cache, WHO, hex, || blob(errands, hex)),
			None => Err(libc::EIO),
		})
	}

	/// The hash behind a file — what the cache and the wire both name its
	/// bytes by. A dir has none, and neither does an entry born here whose
	/// bytes never landed.
	fn bytes_of(&self, ino: u64) -> Result<String, i32> {
		let node = self.nodes.get(&ino).ok_or(libc::ENOENT)?;
		if node.is_dir {
			return Err(libc::EISDIR);
		}
		node.blake3.clone().ok_or(libc::ENODATA)
	}

	/// `release` — the last close, and the commit: a closed write buffer
	/// spools and journals a birth (a rewrite is the same one line, with
	/// the old entry's `rm` folded in); the drainer takes it from there.
	/// Reads just drop their handle; the bytes stay cached.
	pub fn release(&mut self, ino: u64) -> Result<(), i32> {
		self.settle();
		self.opened.remove(&ino);
		let Some(buf) = self.bufs.take(ino) else {
			return Ok(());
		};
		let path = self.path_of(ino).ok_or(libc::EIO)?;
		let parent = self.nodes.get(&ino).map(|n| n.parent);
		let hex = blake3::hash(&buf).to_hex().to_string();
		let mtime = clock::now_ns();
		let size = buf.len() as u64;
		let rewrite = self.nodes.get(&ino).is_some_and(|n| n.id.is_some());
		// The bytes and the line naming them, in one hold of the queue — the
		// drainer's sweep can't come between (it did, once). And the journal
		// before anything local changes: a refused line leaves the old
		// version standing, here and on the node (DACRU-5)
		let pushed = self.queue.lock_ok().push_link(&buf, |upload| Op::Link {
			path,
			blake3: hex.clone(),
			size,
			mtime,
			spool: upload.file.clone(),
			rewrite,
		});
		let (_upload, op_id) =
			pushed.map_err(|err| room::wont_land(WHO, "save the file", err))?;
		self.journaled(op_id, Some(ino), parent.as_slice());
		// A rewrite: the old id stops naming this inode; the ack brings the new
		if let Some(id) = self.nodes.get_mut(&ino).and_then(|n| n.id.take()) {
			self.mint.forget(&id);
		}
		if let Some(node) = self.nodes.get_mut(&ino) {
			node.size = size;
			node.mtime_ns = mtime;
			node.blake3 = Some(hex.clone());
		}
		// The bytes are ours already — a re-open reads locally, best effort
		self.cache.lock_ok().put(&hex, &buf).ok();
		Ok(())
	}
}

/// The bytes behind a hash, off the wire — what [`room::fault_in`] asks
/// for on a cache miss.
fn blob(errands: &mut Errands, hex: &str) -> Result<Vec<u8>, i32> {
	match errands.ask(Fetch::Blob(hex.into()))? {
		Landed::Blob(Some(bytes)) => Ok(bytes),
		Landed::Blob(None) => Err(libc::ENODATA),
		_ => Err(libc::EIO),
	}
}

impl Room for TreeRoom {
	fn attr(&mut self, ino: u64) -> Result<Meta, i32> { TreeRoom::attr(self, ino) }

	fn lookup(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		TreeRoom::lookup(self, parent, name)
	}

	fn readdir(&mut self, ino: u64, from: i64) -> Result<Vec<Entry>, i32> {
		self.page(ino, from.max(0) as usize, room::PAGE)
	}

	fn open(&mut self, ino: u64, write: bool, trunc: bool) -> Result<(), i32> {
		TreeRoom::open(self, ino, write, trunc)
	}

	fn read(&mut self, ino: u64, offset: u64, size: u32) -> Result<Vec<u8>, i32> {
		TreeRoom::read(self, ino, offset, size)
	}

	/// Nothing leaves the box because a tree file was closed — a birth
	/// here rides its own queue, not the close.
	fn release(&mut self, ino: u64) -> Result<Option<Action>, i32> {
		TreeRoom::release(self, ino).map(|()| None)
	}

	fn badges(&self, ino: u64) -> Badges {
		Badges {
			id: self.id_of(ino),
			// The tree's own badge for a write on its way is the room-wide
			// grey check, not a per-entry one: an entry with no id yet is
			// exactly one this device made and the node hasn't taken
			pending: self.nodes.get(&ino).is_some_and(|n| n.id.is_none()),
			placeholder: self.is_placeholder(ino),
		}
	}

	fn create(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		TreeRoom::create(self, parent, name)
	}

	fn mkdir(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		TreeRoom::mkdir(self, parent, name)
	}

	fn unlink(&mut self, parent: u64, name: &str) -> Result<(), i32> {
		TreeRoom::unlink(self, parent, name)
	}

	fn rmdir(&mut self, parent: u64, name: &str) -> Result<(), i32> {
		TreeRoom::rmdir(self, parent, name)
	}

	fn rename(
		&mut self,
		parent: u64,
		name: &str,
		new_parent: u64,
		new_name: &str,
	) -> Result<(), i32> {
		TreeRoom::rename(self, parent, name, new_parent, new_name)
	}

	fn truncate(&mut self, ino: u64, size: u64) -> Result<(), i32> {
		TreeRoom::truncate(self, ino, size)
	}

	fn write(&mut self, ino: u64, offset: u64, data: &[u8]) -> Result<u32, i32> {
		TreeRoom::write(self, ino, offset, data)
	}
}

#[cfg(test)]
mod tests {
	use std::time::Duration;

	use common::test_env::TmpDir;

	use super::*;
	use crate::door::Door;

	#[test]
	fn ops_ride_the_journal_as_small_json() {
		let op = Op::Mv {
			from: "a/b".into(),
			to: "c/b".into(),
		};
		let line = serde_json::to_string(&op).unwrap();
		assert_eq!(line, r#"{"verb":"mv","from":"a/b","to":"c/b"}"#);
		assert_eq!(serde_json::from_str::<Op>(&line).unwrap(), op);
		// Journal-shaped on purpose: the op-log (M0b) records these cheaply
		let link = Op::Link {
			path: "photos/img.jpg".into(),
			blake3: "aa".repeat(32),
			size: 9,
			mtime: 7,
			spool: "babab".into(),
			rewrite: false,
		};
		let line = serde_json::to_string(&link).unwrap();
		assert!(line.len() < 200, "small bodies: {line}");
		// A birth doesn't spell the flag; a line from before it read the same
		assert!(!line.contains("rewrite"), "{line}");
		assert_eq!(serde_json::from_str::<Op>(&line).unwrap(), link);
		let rewrite = serde_json::to_string(&Op::Link {
			path: "photos/img.jpg".into(),
			blake3: "aa".repeat(32),
			size: 9,
			mtime: 7,
			spool: "babab".into(),
			rewrite: true,
		})
		.unwrap();
		assert!(rewrite.contains(r#""rewrite":true"#), "{rewrite}");
	}

	#[test]
	fn split_spells_the_doors_parent_and_name() {
		assert_eq!(Op::split("a"), ("", "a"));
		assert_eq!(Op::split("a/b/c"), ("a/b", "c"));
	}

	#[test]
	fn the_rooms_never_share_an_inode() {
		assert!(in_room(TREE_ROOT_INO));
		assert!(!in_room(crate::hosts::HOSTS_ROOT_INO));
		assert!(!crate::hosts::in_room(TREE_ROOT_INO));
		assert!(!in_room(1), "the chunk room's range is its own");
	}

	// ── the room, against a door that answers a script ─────────────────

	/// A room the way `dacru mount` builds one, pointed at the door, with
	/// `tree/`'s listing already known so nothing but the write path dials.
	/// `patience` is the courier's — short, so a stalled door is a fast test.
	fn room_at(
		door: &Door,
		data: &Path,
		quota: Option<u64>,
		patience: Duration,
	) -> TreeRoom {
		let cache = Arc::new(Mutex::new(
			BlobCache::open(data.join("blobs"), 64 * 1024 * 1024).expect("a blob cache dir"),
		));
		let courier = Courier::spawn(door.config(), None, Some("t".into()))
			.expect("a courier")
			.with_patience(patience);
		let mut room = TreeRoom::with_courier(courier, cache, data, quota).expect("a room");
		room.base_id = Some("tree_id".into());
		room.fresh.insert(TREE_ROOT_INO, Instant::now());
		room
	}

	const PATIENT: Duration = Duration::from_secs(5);

	/// An entry the node already holds, as a listing would have left it.
	fn seed_file(room: &mut TreeRoom, name: &str, id: &str, bytes: &[u8]) -> u64 {
		let ino = room.mint.alloc();
		room.nodes.insert(ino, Node {
			parent: TREE_ROOT_INO,
			name: name.into(),
			id: Some(id.into()),
			is_dir: false,
			size: bytes.len() as u64,
			mtime_ns: 1,
			blake3: Some(blake3::hash(bytes).to_hex().to_string()),
		});
		room
			.kids
			.entry(TREE_ROOT_INO)
			.or_default()
			.insert(name.into(), ino);
		room.mint.names(id, ino);
		ino
	}

	fn spooled(room: &TreeRoom) -> usize { room.queue.lock().unwrap().spooled() }

	fn birth(room: &mut TreeRoom, name: &str, bytes: &[u8]) -> (u64, Result<(), i32>) {
		let ino = room.create(TREE_ROOT_INO, name).expect("create").ino;
		room.write(ino, 0, bytes).expect("write");
		(ino, room.release(ino))
	}

	/// DACRU-2: the node accepts and never answers. Every syscall on the
	/// room returns — reads within the courier's patience (`EAGAIN`,
	/// never a frozen dispatch thread), writes at once, since the ack is
	/// the journal and the wire is the drainer's problem.
	#[test]
	fn every_op_returns_when_the_node_stalls() {
		let dir = TmpDir::new("dacru_canon", "stalled");
		let door = Door::stalled();
		let patience = Duration::from_millis(200);
		let mut room = room_at(&door, &dir, None, patience);
		room.fresh.clear(); // cold: every listing wants the node

		let t0 = Instant::now();
		assert_eq!(room.readdir(TREE_ROOT_INO), Err(libc::EAGAIN));
		assert_eq!(room.lookup(TREE_ROOT_INO, "a"), Err(libc::EAGAIN));
		assert!(t0.elapsed() < Duration::from_secs(3), "{:?}", t0.elapsed());

		// Writes: the journal is the ack, the listing is best effort
		let t1 = Instant::now();
		let d = room
			.mkdir(TREE_ROOT_INO, "d")
			.expect("a mkdir needs no node");
		assert_eq!(room.pending_count(), 1);
		let (f, released) = birth(&mut room, "f.bin", b"bytes");
		assert_eq!(released, Ok(()));
		assert_eq!(room.pending_count(), 2);
		room.rename(TREE_ROOT_INO, "f.bin", d.ino, "g.bin").unwrap();
		room.unlink(d.ino, "g.bin").unwrap();
		room.rmdir(TREE_ROOT_INO, "d").unwrap();
		assert_eq!(room.pending_count(), 5);
		assert!(t1.elapsed() < Duration::from_secs(3), "{:?}", t1.elapsed());
		let _ = f;

		// A placeholder's bytes are one bounded wait too
		let p = seed_file(&mut room, "p.bin", "p_id", b"payload");
		let t2 = Instant::now();
		assert_eq!(room.open(p, false, false), Err(libc::EAGAIN));
		assert!(t2.elapsed() < Duration::from_secs(3), "{:?}", t2.elapsed());
		// …and the room is still a room: what's local answers
		assert!(room.attr(p).is_ok());
		assert_eq!(room.readdir(TREE_ROOT_INO).map(|r| r.len()), Ok(1));
	}

	/// DACRU-9: a door that answers `more: true` with an empty page forever
	/// — or the same page again and again — must not spin the listing
	/// forever. The hosts room had the guard; the tree room lost it.
	#[test]
	fn a_hostile_pager_cant_spin_the_listing_forever() {
		for (body, want) in [
			(r#"{"entries":[],"more":true}"#, 0),
			(
				r#"{"entries":[{"name":"a","id":"x","kind":"file"}],"more":true}"#,
				1,
			),
		] {
			let dir = TmpDir::new("dacru_canon", "hostile_pager");
			let door = Door::forever(200, body);
			let mut room = room_at(&door, &dir, None, PATIENT);
			room.fresh.clear(); // cold: the next readdir asks the node
			let (tx, rx) = std::sync::mpsc::channel();
			std::thread::spawn(move || {
				tx.send(room.readdir(TREE_ROOT_INO)).ok();
			});
			let listed = rx
				.recv_timeout(Duration::from_secs(10))
				.expect("the listing returns");
			assert_eq!(listed.map(|rows| rows.len()), Ok(want), "{body}");
		}
	}

	/// DACRU-4: a dropped file's buffer is bounded — `truncate -s 1T` or a
	/// write at a 1 TiB offset used to attempt the allocation and abort the
	/// process — and what the room holds in memory across open buffers is
	/// metered, `ENOSPC` when it's spent.
	#[test]
	fn a_dropped_files_buffer_is_bounded_and_metered() {
		let dir = TmpDir::new("dacru_canon", "bounded_buffer");
		let door = Door::open(vec![]);
		let mut room = room_at(&door, &dir, None, PATIENT);
		let a = room.create(TREE_ROOT_INO, "a.bin").unwrap().ino;
		assert_eq!(room.truncate(a, 1 << 40), Err(libc::EFBIG));
		assert_eq!(room.write(a, 1 << 40, b"x"), Err(libc::EFBIG));
		assert_eq!(
			room.write(a, u64::MAX, b"x"),
			Err(libc::EFBIG),
			"no overflow"
		);
		assert_eq!(room.meta_of(a).unwrap().size, 0, "nothing landed");

		room.bufs.set_hold(16);
		assert!(room.write(a, 0, &[7u8; 12]).is_ok());
		let b = room.create(TREE_ROOT_INO, "b.bin").unwrap().ino;
		assert!(room.write(b, 0, &[7u8; 4]).is_ok(), "exactly full is fine");
		assert_eq!(
			room.write(b, 4, b"x"),
			Err(libc::ENOSPC),
			"the hold is spent across open buffers"
		);
		assert_eq!(
			room.truncate(a, 17),
			Err(libc::EFBIG),
			"one file past the hold"
		);
	}

	/// DACRU-1, end to end: a birth drains into a door whose `link` answers
	/// 401 (the token expired overnight). The op must survive — journal and
	/// spool intact — and land when the door answers 200.
	#[test]
	fn a_401_mid_drain_keeps_the_birth_and_its_spool() {
		let dir = TmpDir::new("dacru_canon", "401_then_200");
		let door = Door::open(vec![
			(200, r#"{"missing":[]}"#),
			(401, ""),
			(200, r#"{"missing":[]}"#),
			(200, r#"{"id":"babab_dabab"}"#),
		]);
		let mut room = room_at(&door, &dir, None, PATIENT);
		let (ino, released) = birth(&mut room, "a.txt", b"hi");
		assert_eq!(
			released,
			Ok(()),
			"the close itself is fine: the bytes are journaled"
		);
		// The drainer's first pass, nudged by the close: have, then the name
		assert!(room.errands.courier().settle(PATIENT), "the pass ends");
		room.settle();
		assert_eq!(door.asked(), vec!["/kurji/ingest/have", "/kurji/tree/link"]);
		assert_eq!(room.pending_count(), 1, "the 401 must not drop the op");
		assert_eq!(spooled(&room), 1, "…nor sweep its bytes");
		assert_eq!(room.nodes[&ino].id, None, "nothing landed yet");

		// Later — the token renewed: the explicit drain goes again, now
		assert_eq!(room.drain(), 1);
		assert_eq!(room.pending_count(), 0);
		assert_eq!(room.nodes[&ino].id.as_deref(), Some("babab_dabab"));
		assert_eq!(spooled(&room), 0, "acked: the spool is swept");
		assert_eq!(door.asked().len(), 4);
	}

	/// DACRU-5: a rewrite whose journal line can't land (the queue is full)
	/// must leave the old version alone — never an orphaned `rm` that
	/// drains and deletes what the `link` was going to replace.
	#[test]
	fn a_rewrite_the_journal_refuses_leaves_the_old_version_alone() {
		let dir = TmpDir::new("dacru_canon", "rewrite_enospc");
		let door = Door::open(vec![]);
		// Room for one small line (an `rm` costs ~320 bytes: resource +
		// value + 256), not for a `link` (a blake3 and a spool name: 440+)
		let mut room = room_at(&door, &dir, Some(380), PATIENT);
		let v1 = blake3::hash(b"v1").to_hex().to_string();
		let ino = seed_file(&mut room, "a.txt", "old_id", b"v1");

		room
			.open(ino, true, true)
			.expect("a rewrite opens with O_TRUNC");
		room.write(ino, 0, b"v2 is longer").expect("write");
		assert_eq!(room.release(ino), Err(libc::ENOSPC), "the close says so");

		assert_eq!(room.pending_count(), 0, "nothing half-queued");
		assert!(
			!room
				.queue
				.lock()
				.unwrap()
				.ops()
				.iter()
				.any(|op| matches!(op, Op::Rm { .. })),
			"no orphaned rm may drain later"
		);
		let node = &room.nodes[&ino];
		assert_eq!(node.id.as_deref(), Some("old_id"), "the old entry stands");
		assert_eq!(node.blake3.as_deref(), Some(v1.as_str()));
		assert_eq!(node.size, 2);
		assert_eq!(spooled(&room), 0, "the bytes nobody will name don't linger");
	}

	/// The rewrite is one journal line, and drains as rm-then-link — the
	/// bytes first, so a refusal there leaves the old entry in place.
	#[test]
	fn a_rewrite_drains_as_one_op_bytes_first() {
		let dir = TmpDir::new("dacru_canon", "rewrite_drain");
		let door = Door::open(vec![
			(200, r#"{"missing":[]}"#),
			(200, r#"{"id":"old_id"}"#),
			(200, r#"{"id":"new_id"}"#),
		]);
		let mut room = room_at(&door, &dir, None, PATIENT);
		let ino = seed_file(&mut room, "a.txt", "old_id", b"v1");
		room.open(ino, true, true).unwrap();
		room.write(ino, 0, b"v2").unwrap();
		assert_eq!(room.release(ino), Ok(()));
		assert_eq!(room.drain(), 1);
		assert_eq!(door.asked(), vec![
			"/kurji/ingest/have",
			"/kurji/tree/rm",
			"/kurji/tree/link"
		]);
		assert_eq!(room.pending_count(), 0);
		assert_eq!(room.nodes[&ino].id.as_deref(), Some("new_id"));
		assert_eq!(room.mint.known("new_id"), Some(ino));
		assert_eq!(room.mint.known("old_id"), None);
	}

	/// A retry after the wire died between the rm and the link: the old
	/// entry is already gone, and that must not cost the new one.
	#[test]
	fn a_rewrite_retried_after_its_rm_landed_still_links() {
		let dir = TmpDir::new("dacru_canon", "rewrite_retry");
		let door = Door::open(vec![
			(200, r#"{"missing":[]}"#),
			(404, "nothing there"),
			(200, r#"{"id":"new_id"}"#),
		]);
		let mut room = room_at(&door, &dir, None, PATIENT);
		let ino = seed_file(&mut room, "a.txt", "old_id", b"v1");
		room.open(ino, true, true).unwrap();
		room.write(ino, 0, b"v2").unwrap();
		assert_eq!(room.release(ino), Ok(()));
		assert_eq!(room.drain(), 1);
		assert_eq!(room.pending_count(), 0);
		assert_eq!(room.nodes[&ino].id.as_deref(), Some("new_id"));
	}

	/// DACRU-2 (a race the courier's drain opened): a birth spools its bytes
	/// and then journals the line naming them, while the drainer — ending a
	/// pass on its own thread — sweeps the spool to what queued links name.
	/// A sweep between the two took the bytes of a file about to be named;
	/// the link then drained as a local refusal ("couldn't read it here"),
	/// was dropped, and `pending_count()` said 0 — the note gone, quietly.
	/// The two must be one hold of the queue: the sweep waits.
	#[test]
	fn a_sweep_between_the_spool_and_the_line_cant_take_a_birth() {
		let dir = TmpDir::new("dacru_canon", "sweep_race");
		let door = Door::open(vec![
			(200, r#"{"missing":["x"]}"#),
			(200, r#"{"landed":["x"],"refused":[]}"#),
			(200, r#"{"id":"n_id"}"#),
		]);
		let mut room = room_at(&door, &dir, None, PATIENT);
		let queue = room.queue.clone();
		room.queue.lock().unwrap().between_spool_and_line = Some(Box::new(move || {
			// The drainer, on its thread, sweeps now — and is given ample time
			let q = queue.clone();
			std::thread::spawn(move || q.lock().unwrap().sweep_spool());
			std::thread::sleep(Duration::from_millis(300));
		}));
		let (ino, released) = birth(&mut room, "n.txt", b"bytes");
		assert_eq!(released, Ok(()));
		assert_eq!(
			spooled(&room),
			1,
			"the bytes about to be named survive the sweep"
		);
		room.drain();
		assert_eq!(
			door.asked(),
			vec![
				"/kurji/ingest/have",
				"/kurji/ingest/blobs",
				"/kurji/tree/link"
			],
			"the birth lands whole"
		);
		assert_eq!(room.nodes[&ino].id.as_deref(), Some("n_id"));
		assert_eq!(room.pending_count(), 0);
	}

	/// What the last mount left in the queue goes first: a room opened
	/// over a queue with an op in it drains it without being asked.
	#[test]
	fn a_queue_from_the_last_mount_drains_on_its_own() {
		let dir = TmpDir::new("dacru_canon", "leftover");
		let door = Door::open(vec![(200, r#"{"id":"d_id"}"#)]);
		{
			let mut room = room_at(&Door::open(vec![]), &dir, None, PATIENT);
			room.mkdir(TREE_ROOT_INO, "d").unwrap();
			assert_eq!(room.pending_count(), 1);
		}
		let room = room_at(&door, &dir, None, PATIENT);
		assert!(room.errands.courier().drain(PATIENT));
		assert_eq!(room.pending_count(), 0, "carried out at the next mount");
		assert_eq!(door.asked(), vec!["/kurji/tree/mkdir"]);
	}

	/// DACRU-7 is the chunks room's rule alone: this room carries files,
	/// and a file is whatever bytes it is — at any offset, no UTF-8 asked.
	#[test]
	fn the_tree_room_takes_any_bytes() {
		let dir = TmpDir::new("dacru_canon", "any_bytes");
		let door = Door::open(vec![]);
		let mut room = room_at(&door, &dir, None, PATIENT);
		let bytes = [0xff, 0xfe, 0x80, 0xc3, b'x', 0x00, 0xf0, 0x9e];
		let ino = room.create(TREE_ROOT_INO, "raw.bin").expect("create").ino;
		assert_eq!(room.write(ino, 0, &bytes), Ok(bytes.len() as u32));
		assert_eq!(room.write(ino, 3, &[0x80, 0x80]), Ok(2), "at any offset");
		assert_eq!(room.write(ino, 12, &[0xbf]), Ok(1), "past the end too");
		let mut want = bytes.to_vec();
		want[3..5].copy_from_slice(&[0x80, 0x80]);
		want.extend_from_slice(&[0, 0, 0, 0, 0xbf]);
		assert_eq!(room.read(ino, 0, 64), Ok(want));
		assert_eq!(room.release(ino), Ok(()), "and it's born");
	}

	/// **R7** — a refused birth used to be a permanent ghost. The node says
	/// no (a name somebody else won, say); the op left the queue, but the
	/// entry stayed, with no id — and `learn` re-merges every unlanded local
	/// entry into each fresh listing, so no amount of re-listing could make
	/// it go away. It's gone now, and what the node holds is the view.
	///
	/// *An announced behaviour change: a refused write disappears from the
	/// listing instead of ghosting.*
	#[test]
	fn a_refused_birth_leaves_the_view_and_a_relist_agrees() {
		let dir = TmpDir::new("dacru_canon", "refused_birth");
		let door = Door::open(vec![
			// the birth: the bytes are already there, and the link is refused
			(200, r#"{"missing":[]}"#),
			(409, "somebody else holds that name"),
			// and then the node's own listing, which never had it
			(
				200,
				r#"{"entries":[{"name":"theirs.txt","id":"t","kind":"file"}],"more":false}"#,
			),
		]);
		let mut room = room_at(&door, &dir, None, PATIENT);
		let (ino, released) = birth(&mut room, "mine.txt", b"mine");
		assert_eq!(
			released,
			Ok(()),
			"the close is fine: the bytes are journaled"
		);
		assert_eq!(room.drain(), 1, "the node answered — with a no");
		assert_eq!(room.pending_count(), 0, "the op is off the queue");

		let listed: Vec<String> = room
			.readdir(TREE_ROOT_INO)
			.expect("the root lists")
			.into_iter()
			.map(|e| e.name)
			.collect();
		assert_eq!(listed, vec!["theirs.txt"], "the refused birth is gone");
		assert_eq!(room.attr(ino), Err(libc::ENOENT), "and stats as gone");
		assert_eq!(room.lookup(TREE_ROOT_INO, "mine.txt"), Err(libc::ENOENT));
		// A second listing agrees — this is where the ghost used to come back
		let again: Vec<String> = room
			.readdir(TREE_ROOT_INO)
			.expect("the root lists again")
			.into_iter()
			.map(|e| e.name)
			.collect();
		assert_eq!(again, vec!["theirs.txt"], "the view converged");
	}

	/// A refused `mkdir` goes the same way, and takes its own listing with
	/// it — nothing under a folder the node refused is reachable.
	#[test]
	fn a_refused_mkdir_takes_its_listing_with_it() {
		let dir = TmpDir::new("dacru_canon", "refused_mkdir");
		let door = Door::open(vec![
			(403, "not your tree"),
			(200, r#"{"entries":[],"more":false}"#),
		]);
		let mut room = room_at(&door, &dir, None, PATIENT);
		let made = room.mkdir(TREE_ROOT_INO, "notes").expect("a local mkdir");
		assert_eq!(room.drain(), 1);
		assert_eq!(room.readdir(TREE_ROOT_INO), Ok(vec![]), "not in the root");
		assert_eq!(room.readdir(made.ino), Err(libc::ENOENT), "and not a dir");
	}

	/// **R11** — a queue the last mount left is not a reason to answer `[]`.
	/// The room-wide pending count used to manufacture an empty listing for
	/// every directory it had never fetched, so a mount that came up offline
	/// over a leftover queue read the whole tree as empty — and a person
	/// re-dropped files that were never lost, making duplicate Links.
	#[test]
	fn a_leftover_queue_never_reads_as_an_empty_tree() {
		let dir = TmpDir::new("dacru_canon", "leftover_listing");
		{
			// A mount that queued an op and never carried it out
			let mut room = room_at(&Door::open(vec![]), &dir, None, PATIENT);
			room.mkdir(TREE_ROOT_INO, "d").unwrap();
			assert_eq!(room.pending_count(), 1);
		}
		let door = Door::stalled();
		let mut room = room_at(&door, &dir, None, Duration::from_millis(200));
		room.fresh.clear(); // a fresh mount holds no listing
		assert_eq!(room.pending_count(), 1, "the queue survived");
		assert_eq!(
			room.readdir(TREE_ROOT_INO),
			Err(libc::EAGAIN),
			"still coming — never an empty tree"
		);
		assert_eq!(
			room.lookup(TREE_ROOT_INO, "anything"),
			Err(libc::EAGAIN),
			"and a lookup says the same"
		);
	}

	/// …while a directory with an op of *its own* queued still serves the
	/// local view: a listing would answer with it as it was before the op.
	#[test]
	fn a_dir_this_device_just_wrote_in_serves_what_it_knows() {
		let dir = TmpDir::new("dacru_canon", "pending_dir");
		let door = Door::stalled();
		let mut room = room_at(&door, &dir, None, Duration::from_millis(200));
		let d = room.mkdir(TREE_ROOT_INO, "d").expect("a local mkdir");
		room.fresh.clear();
		let rows = room
			.readdir(TREE_ROOT_INO)
			.expect("the root has a queued op of its own");
		assert_eq!(rows.len(), 1, "the folder this device just made");
		assert_eq!(rows[0].name, "d");
		// The folder itself has no op of its own and no id on the node — the
		// honest answer is that it's empty, not that it's still coming
		assert_eq!(room.readdir(d.ino), Ok(vec![]));
	}

	/// A name no filesystem would hold is refused here, where it can still
	/// be explained — the cap the dock had and the tree room didn't.
	#[test]
	fn a_name_too_long_to_be_a_filename_is_refused() {
		let dir = TmpDir::new("dacru_canon", "long_name");
		let door = Door::open(vec![]);
		let mut room = room_at(&door, &dir, None, PATIENT);
		let long = "a".repeat(crate::naming::NAME_CAP + 1);
		assert_eq!(room.create(TREE_ROOT_INO, &long).err(), Some(libc::EINVAL));
		assert_eq!(room.mkdir(TREE_ROOT_INO, &long).err(), Some(libc::EINVAL));
		assert_eq!(room.pending_count(), 0, "nothing rode the journal");
		assert!(room.create(TREE_ROOT_INO, "fine.txt").is_ok());
	}

	/// **P10** — a write forgets what's on its way about the directory it
	/// wrote in, and nothing else. Every non-`Blob` fetch used to go, the
	/// tree's own root id and the counter's records included, so a stream of
	/// writes kept restarting refreshes that had nothing to do with them.
	#[test]
	fn a_write_only_forgets_its_own_dirs_refresh() {
		let dir = TmpDir::new("dacru_canon", "scoped_drops");
		let door = Door::stalled();
		let mut room = room_at(&door, &dir, None, Duration::from_millis(100));
		// A child the node knows, so its listing has an id to be asked by
		let kid = room.mint.alloc();
		room.nodes.insert(kid, Node {
			parent: TREE_ROOT_INO,
			name: "kid".into(),
			id: Some("kid_id".into()),
			is_dir: true,
			size: 0,
			mtime_ns: 1,
			blake3: None,
		});
		room
			.kids
			.entry(TREE_ROOT_INO)
			.or_default()
			.insert("kid".into(), kid);
		room.mint.names("kid_id", kid);
		room.fresh.clear();
		assert_eq!(room.readdir(kid), Err(libc::EAGAIN), "cold, and on its way");
		assert!(room.readdir(TREE_ROOT_INO).is_ok(), "what's here answers");
		let roots = Fetch::Listing {
			dir_id: "tree_id".into(),
		};
		let kids = Fetch::Listing {
			dir_id: "kid_id".into(),
		};
		assert!(
			room.errands.waiting_on(&roots),
			"the root's listing is coming"
		);
		assert!(room.errands.waiting_on(&kids), "and the child's");

		room.mkdir(TREE_ROOT_INO, "made").expect("a local mkdir");
		assert!(
			!room.errands.waiting_on(&roots),
			"the root's own refresh would land it as it was before the mkdir"
		);
		assert!(
			room.errands.waiting_on(&kids),
			"the child's refresh is still true — the write wasn't in it"
		);
	}

	/// The trait `fs.rs` will dispatch through answers a page at a time,
	/// out of the same sorted listing `readdir` answers whole (P3).
	#[test]
	fn the_trait_answers_one_page_at_a_time() {
		let dir = TmpDir::new("dacru_canon", "pages");
		let door = Door::open(vec![]);
		let mut room = room_at(&door, &dir, None, PATIENT);
		for n in 0..(room::PAGE + 5) {
			room
				.mkdir(TREE_ROOT_INO, &format!("d{n:05}"))
				.expect("a local mkdir");
		}
		let first = Room::readdir(&mut room, TREE_ROOT_INO, 0).expect("a page");
		assert_eq!(first.len(), room::PAGE, "a page, not the lot");
		assert_eq!(first[0].name, "d00000");
		let next = Room::readdir(&mut room, TREE_ROOT_INO, room::PAGE as i64).unwrap();
		assert_eq!(next.len(), 5, "the last page is short");
		assert_eq!(next[0].name, format!("d{:05}", room::PAGE));
		assert!(
			Room::readdir(&mut room, TREE_ROOT_INO, 99_999)
				.unwrap()
				.is_empty()
		);
		assert_eq!(
			room.readdir(TREE_ROOT_INO).unwrap().len(),
			room::PAGE + 5,
			"and the whole listing is still the whole listing"
		);
	}
}
