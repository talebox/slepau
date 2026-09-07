//! The `tree/` room — the canonical, human-owned root, writable from the
//! mount (docs/anchor.md M3). *Organize by hand with a file manager, once,
//! for every machine.*
//!
//! Reads are the hosts room's rules verbatim: placeholders with correct
//! sizes, payloads move on `open()` through the shared blob cache, never
//! sooner, `ENOSPC` when the quota's spent. What this room adds is the
//! write path, and it is journal-shaped all the way down:
//!
//! ```text
//! syscall -> local view -> journal (fsync'd) -> drain (HTTP) -> ack
//! ```
//!
//! Every mutation applies to the local view first (your `mv` is visible
//! before the wire is), lands in a [`Journal`] of its own (one [`Op`] per
//! entry, paths not ids — server ids don't exist until an op lands), and
//! drains FIFO into media's `tree/` write doors ([`client::canon`]).
//! Offline is just a slower drain; a refused op (a collision another
//! machine won) is surfaced, dropped, and the view converges back on the
//! node's truth. **Dropping a file in is a birth**: the bytes spool beside
//! the journal ([`Spool`], the shape `client::upload` proved), ride the
//! ingest blobs door ([`client::batch`]), and a `tree/link` names them.
//!
//! Freshness is the honest mechanism two machines share: a directory's
//! listing expires after [`FRESH`], and the next `readdir` asks the node
//! again — machine B sees machine A's edit within that bound. While this
//! device's own ops are still queued, its truth is here (like the chunk
//! world's dirty notes) and listings don't refetch under it.
//!
//! FUSE-agnostic and in the library half, like [`crate::hosts`], so the
//! talebox `it` suite drives the syscall surface against a real node with
//! no kernel in the loop.

use std::{
	collections::{BTreeMap, HashMap, HashSet},
	fs,
	io::{Read, Seek},
	path::{Path, PathBuf},
	sync::{Arc, Mutex},
	time::{Duration, Instant},
};

use client::{
	batch,
	blobs::{BlobCache, CacheError},
	canon as wire,
	conn::Config,
	hosts as read_wire,
	journal::{Journal, Outcome},
	proto::mint_op,
	upload::{Spool, Upload},
};
use serde::{Deserialize, Serialize};

use crate::hosts::{Entry, HOSTS_BIT, Meta};

/// The room's inode range: bit 62 set (and 63 clear — that's the hosts
/// room's). The chunk room counts upward from 1; nobody meets anybody.
pub const TREE_BIT: u64 = 1 << 62;
/// The `tree/` dir itself, at the mount root.
pub const TREE_ROOT_INO: u64 = TREE_BIT | 1;
/// Its name there.
pub const TREE_NAME: &str = "tree";

/// How long a listing keeps answering before the node is asked again —
/// the bound within which another machine's edit becomes visible here.
const FRESH: Duration = Duration::from_secs(10);

/// After the wire fails, how long syscalls stop trying it — an offline
/// mount must stay a filesystem, not a stall.
const WIRE_BACKOFF: Duration = Duration::from_secs(5);

/// Every queued op's resource starts with this; the rest is minted, so no
/// two ops ever coalesce (each one is its own promise).
pub const RESOURCE_PREFIX: &str = "media/tree/";

/// Bytes of dropped files the room holds in memory at once, across open
/// write buffers — one file may take it all. Past it a file is `EFBIG`, a
/// write that would spend it `ENOSPC`: the bound that makes `truncate -s
/// 1T` an errno instead of an allocation that takes the process — and
/// every memory-only draft with it — down (DACRU-4).
pub const HOLD: u64 = 1 << 30;

/// Is this inode the tree room's to answer?
pub fn in_room(ino: u64) -> bool { ino & TREE_BIT != 0 && ino & HOSTS_BIT == 0 }

/// One journaled write, exactly as it crosses the disk. Paths are relative
/// to `tree/` and captured at queue time — FIFO replay is what keeps them
/// meaning what they meant.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "verb", rename_all = "lowercase")]
enum Op {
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
	cfg: Config,
	token: Option<String>,
	rt: tokio::runtime::Runtime,
	/// Shared with the hosts room: one cache, one quota.
	cache: Arc<Mutex<BlobCache>>,
	/// The write path's home — every mutation lands here first, always.
	journal: Journal,
	/// Dropped files' bytes, beside the journal, until their op acks.
	spool: Spool,
	nodes: HashMap<u64, Node>,
	kids: HashMap<u64, BTreeMap<String, u64>>,
	/// Session-stable inos per server id — an open fd survives a refresh.
	ino_of: HashMap<String, u64>,
	fresh: HashMap<u64, Instant>,
	/// The server id of `tree/` itself, once learned.
	base_id: Option<String>,
	/// Which local node each queued op will name when it acks.
	queued_ino: HashMap<String, u64>,
	/// Open write buffers — a file being dropped in.
	bufs: HashMap<u64, Vec<u8>>,
	/// What the open buffers may hold together — [`HOLD`], smaller in tests.
	hold: u64,
	/// Opened (read) files → where their bytes sit in the cache.
	opened: HashMap<u64, PathBuf>,
	next_ino: u64,
	calls: u64,
	wire_down_until: Option<Instant>,
}

impl TreeRoom {
	/// A fresh session (a renewal, a re-login): the room's wire rides it
	/// from here on.
	pub fn set_token(&mut self, token: Option<String>) { self.token = token; }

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
		let rt = tokio::runtime::Builder::new_current_thread()
			.enable_all()
			.build()?;
		let mut journal = Journal::open(data.join("tree-journal"))?;
		if let Some(bytes) = quota {
			journal = journal.with_quota(bytes);
		}
		let spool = Spool::open(data.join("tree-spool"))?;
		Ok(Self {
			cfg,
			token,
			rt,
			cache,
			journal,
			spool,
			nodes: HashMap::new(),
			kids: HashMap::new(),
			ino_of: HashMap::new(),
			fresh: HashMap::new(),
			base_id: None,
			queued_ino: HashMap::new(),
			bufs: HashMap::new(),
			hold: HOLD,
			opened: HashMap::new(),
			// 1 is the room's own root
			next_ino: 2,
			calls: 0,
			wire_down_until: None,
		})
	}

	/// How many times the wire was asked anything.
	pub fn wire_calls(&self) -> u64 { self.calls }

	/// Writes still on their way home — the grey check's number.
	pub fn pending_count(&self) -> usize { self.journal.pending_count() }

	/// Bytes the (shared) cache holds.
	pub fn cached_bytes(&self) -> u64 { self.cache.lock().unwrap().used() }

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
			!n.is_dir
				&& !n
					.blake3
					.as_deref()
					.is_some_and(|hex| self.cache.lock().unwrap().contains(hex))
		})
	}

	/// Drops every listing's freshness — the nudge a resource ping gives:
	/// the next readdir asks the node again instead of waiting out
	/// [`FRESH`].
	pub fn forget(&mut self) { self.fresh.clear(); }

	// ── the wire, counted ──────────────────────────────────────────────

	fn wire_ok(&self) -> bool {
		!self
			.wire_down_until
			.is_some_and(|until| Instant::now() < until)
	}

	fn wire_failed(&mut self) {
		self.wire_down_until = Some(Instant::now() + WIRE_BACKOFF);
	}

	fn wire_lookup(
		&mut self,
		parent_id: &str,
		name: &str,
	) -> Result<Option<read_wire::Row>, String> {
		self.calls += 1;
		self.rt.block_on(read_wire::lookup(
			&self.cfg,
			self.token.as_deref(),
			parent_id,
			name,
		))
	}

	fn wire_page(
		&mut self,
		dir_id: &str,
		after: &str,
	) -> Result<Option<read_wire::Page>, String> {
		self.calls += 1;
		self.rt.block_on(read_wire::list_page(
			&self.cfg,
			self.token.as_deref(),
			dir_id,
			after,
			read_wire::PAGE,
		))
	}

	fn wire_blob(&mut self, hex: &str) -> Result<Option<Vec<u8>>, String> {
		self.calls += 1;
		self
			.rt
			.block_on(read_wire::blob(&self.cfg, self.token.as_deref(), hex))
	}

	// ── the projection ─────────────────────────────────────────────────

	fn alloc_ino(&mut self) -> u64 {
		let ino = TREE_BIT | self.next_ino;
		self.next_ino += 1;
		ino
	}

	fn ino_for_id(&mut self, id: &str) -> u64 {
		if let Some(ino) = self.ino_of.get(id) {
			return *ino;
		}
		let ino = self.alloc_ino();
		self.ino_of.insert(id.into(), ino);
		ino
	}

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
			size: self.bufs.get(&ino).map_or(n.size, |b| b.len() as u64),
			mtime_ns: n.mtime_ns,
		})
	}

	/// The server id behind a dir ino. `Ok(None)` is the honest gap: the
	/// room's root before the node holds a `tree/` at all.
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
		match self.wire_lookup(read_wire::ROOT, TREE_NAME).map_err(|e| {
			self.wire_failed();
			eio(e)
		})? {
			Some(row) => {
				self.base_id = Some(row.id.clone());
				Ok(Some(row.id))
			},
			// Nothing organized yet — an empty room, not an error
			None => Ok(None),
		}
	}

	/// Refreshes a directory's listing from the node when it's stale —
	/// and never under this device's own queued ops: while writes are
	/// pending (drain first, then check), the truth is here.
	fn listing(&mut self, ino: u64) -> Result<(), i32> {
		if self.nodes.get(&ino).is_some_and(|n| !n.is_dir) {
			return Err(libc::ENOTDIR);
		}
		if self.fresh.get(&ino).is_some_and(|t| t.elapsed() < FRESH) {
			return Ok(());
		}
		if self.journal.pending_count() > 0 {
			self.drain();
		}
		if self.journal.pending_count() > 0 || !self.wire_ok() {
			// Serve the local view; freshness returns when the queue empties
			self.kids.entry(ino).or_default();
			return Ok(());
		}
		let mut listed: Vec<read_wire::Row> = Vec::new();
		if let Some(dir_id) = self.id_of_dir(ino)? {
			let mut after = String::new();
			loop {
				let page = match self.wire_page(&dir_id, &after) {
					Ok(page) => page.ok_or(libc::ENOENT)?,
					Err(e) => {
						self.wire_failed();
						return Err(eio(e));
					},
				};
				// The next page starts past this one's last name; a page that
				// says "more" with nothing in it — or nothing *new* — is a door
				// that would page forever, and the listing ends where it is
				let next = match (page.more, page.entries.last()) {
					(true, Some(last)) if last.name > after => Some(last.name.clone()),
					_ => None,
				};
				listed.extend(page.entries);
				match next {
					Some(name) => after = name,
					None => break,
				}
			}
		}
		let mut rows = BTreeMap::new();
		for row in &listed {
			let child = self.ino_for_id(&row.id);
			self.nodes.insert(child, Node {
				parent: ino,
				name: row.name.clone(),
				id: Some(row.id.clone()),
				is_dir: row.is_dir(),
				size: row.size,
				mtime_ns: row.mtime,
				blake3: row.blake3.clone(),
			});
			rows.insert(row.name.clone(), child);
		}
		self.kids.insert(ino, rows);
		self.fresh.insert(ino, Instant::now());
		Ok(())
	}

	// ── the journal and its drain ──────────────────────────────────────

	/// Lands one op in the journal (fsync'd), remembering which local node
	/// it will name. Quota pressure refuses visibly: `ENOSPC`.
	fn journal_op(&mut self, op: &Op, ino: Option<u64>) -> Result<(), i32> {
		let resource = format!("{RESOURCE_PREFIX}{}_{}", mint_op(), mint_op());
		let value = serde_json::to_string(op).expect("an op is always serializable");
		match self.journal.push(&resource, &value, None) {
			Ok(op_id) => {
				if let Some(ino) = ino {
					self.queued_ino.insert(op_id, ino);
				}
				Ok(())
			},
			Err(err) => {
				log::warn!("tree: the queue is full: {err}");
				Err(libc::ENOSPC)
			},
		}
	}

	/// `path` split into the door's `(parent, name)` spelling.
	fn split(path: &str) -> (&str, &str) {
		match path.rsplit_once('/') {
			Some((parent, name)) => (parent, name),
			None => ("", path),
		}
	}

	/// Drains the queue FIFO into the write doors: each op lands and acks,
	/// a refusal is surfaced and dropped (the node's truth returns on the
	/// next listing), the wire failing stops the drain — offline is just a
	/// slower one. Returns how many ops left the queue.
	pub fn drain(&mut self) -> usize {
		if !self.wire_ok() {
			return 0;
		}
		let mut done = 0;
		loop {
			let Some(entry) = self.journal.next_unsent().cloned() else {
				break;
			};
			let Ok(op) = serde_json::from_str::<Op>(&entry.value) else {
				log::warn!(
					"tree: a queued op wasn't readable, letting it go ({}).",
					entry.op
				);
				self.journal.ack(&entry.op, Outcome::Dropped, None).ok();
				continue;
			};
			match self.send(&op) {
				Ok(wire::Reply::Done { id }) => {
					self.journal.ack(&entry.op, Outcome::Applied, None).ok();
					if let Some(ino) = self.queued_ino.remove(&entry.op) {
						if let Some(node) = self.nodes.get_mut(&ino) {
							node.id = Some(id.clone());
						}
						self.ino_of.insert(id, ino);
					}
					done += 1;
				},
				Ok(wire::Reply::Refused(reason)) => {
					// It leaves the queue *seen*: silently dropping someone's
					// mv is the thing this design exists to prevent
					log::warn!("tree: the node refused a write: {reason}");
					self.journal.ack(&entry.op, Outcome::Dropped, None).ok();
					self.queued_ino.remove(&entry.op);
					self.forget();
					done += 1;
				},
				Err(why) => {
					log::debug!("tree: can't reach the node ({why}); the queue waits.");
					self.wire_failed();
					break;
				},
			}
		}
		if done > 0 {
			self.sweep_spool();
		}
		done
	}

	/// One op over the wire. `Err` is "nobody answered".
	fn send(&mut self, op: &Op) -> Result<wire::Reply, String> {
		let token = self.token.clone();
		let token = token.as_deref();
		match op {
			Op::Mkdir { path } => {
				let (parent, name) = Self::split(path);
				self.calls += 1;
				self
					.rt
					.block_on(wire::mkdir(&self.cfg, token, parent, name))
			},
			Op::Mv { from, to } => {
				let (parent, name) = Self::split(to);
				self.calls += 1;
				self
					.rt
					.block_on(wire::mv(&self.cfg, token, from, parent, Some(name)))
			},
			Op::Rm { path } => {
				self.calls += 1;
				self.rt.block_on(wire::rm(&self.cfg, token, path))
			},
			Op::Link {
				path,
				blake3,
				size,
				mtime,
				spool,
				rewrite,
			} => {
				// The bytes first — the blobs door is the wire, idempotent
				// by content address, so a replay after a crash is safe. In a
				// rewrite they also go before the old entry's `rm`: a refusal
				// here leaves the old version standing.
				let missing = {
					self.calls += 1;
					self.rt.block_on(batch::have(
						&self.cfg,
						token,
						None,
						std::slice::from_ref(blake3),
					))?
				};
				if !missing.is_empty() {
					let blob = batch::Blob {
						hash: blake3.clone(),
						size: *size,
						path: self.spool.path(&Upload {
							file: spool.clone(),
							mime: String::new(),
							size: *size,
						}),
					};
					self.calls += 1;
					let reply = self
						.rt
						.block_on(batch::send_blobs(&self.cfg, token, None, &[blob]))?;
					if let Some(refusal) = reply.refused.first() {
						return Ok(wire::Reply::Refused(refusal.why.clone()));
					}
				}
				if *rewrite {
					// A refusal here is "nothing to replace" — a retry after the
					// wire died between the rm and the link — and the link goes
					// on; anything else the node holds against it (a collision,
					// something still pointing at the old bytes) refuses the
					// link next, and that's the op's answer.
					self.calls += 1;
					if let wire::Reply::Refused(why) =
						self.rt.block_on(wire::rm(&self.cfg, token, path))?
					{
						log::debug!("tree: nothing to replace at {path} ({why}); linking anyway.");
					}
				}
				let (parent, name) = Self::split(path);
				self.calls += 1;
				self
					.rt
					.block_on(wire::link(&self.cfg, token, parent, name, blake3, *mtime))
			},
		}
	}

	/// Keeps the spool to exactly the files queued `link` ops still name.
	fn sweep_spool(&self) {
		let keep: HashSet<String> = self
			.journal
			.iter()
			.filter_map(|e| serde_json::from_str::<Op>(&e.value).ok())
			.filter_map(|op| match op {
				Op::Link { spool, .. } => Some(spool),
				_ => None,
			})
			.collect();
		let Ok(entries) = fs::read_dir(self.spool.dir()) else {
			return;
		};
		for entry in entries.flatten() {
			let name = entry.file_name().to_string_lossy().into_owned();
			if !keep.contains(&name) {
				fs::remove_file(entry.path()).ok();
			}
		}
	}

	// ── the read syscalls ──────────────────────────────────────────────

	/// `getattr`.
	pub fn attr(&mut self, ino: u64) -> Result<Meta, i32> {
		if ino == TREE_ROOT_INO {
			return Ok(self.meta_of(ino).unwrap());
		}
		let parent = self.nodes.get(&ino).ok_or(libc::ENOENT)?.parent;
		if !self.fresh.get(&parent).is_some_and(|t| t.elapsed() < FRESH) {
			self.listing(parent).ok();
		}
		self.meta_of(ino).ok_or(libc::ENOENT)
	}

	/// `lookup`.
	pub fn lookup(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		self.listing(parent)?;
		let ino = self
			.kids
			.get(&parent)
			.and_then(|k| k.get(name).copied())
			.ok_or(libc::ENOENT)?;
		self.meta_of(ino).ok_or(libc::ENOENT)
	}

	/// `readdir`, whole.
	pub fn readdir(&mut self, ino: u64) -> Result<Vec<Entry>, i32> {
		if ino != TREE_ROOT_INO && !self.nodes.get(&ino).is_some_and(|n| n.is_dir) {
			return Err(if self.nodes.contains_key(&ino) {
				libc::ENOTDIR
			} else {
				libc::ENOENT
			});
		}
		self.listing(ino)?;
		Ok(
			self
				.kids
				.get(&ino)
				.map(|k| {
					k.iter()
						.map(|(name, child)| Entry {
							name: name.clone(),
							ino: *child,
							is_dir: self.nodes.get(child).is_some_and(|n| n.is_dir),
						})
						.collect()
				})
				.unwrap_or_default(),
		)
	}

	// ── the write syscalls — each one journals ─────────────────────────

	/// A name the tree can hold: nothing empty, no separators, no dots-only.
	fn check_name(name: &str) -> Result<(), i32> {
		if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\0']) {
			return Err(libc::EINVAL);
		}
		Ok(())
	}

	fn now_ns() -> u64 {
		std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.map(|d| d.as_nanos() as u64)
			.unwrap_or(0)
	}

	/// `mkdir`.
	pub fn mkdir(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		Self::check_name(name)?;
		self.listing(parent).ok(); // best effort — offline mkdir still works
		if !(parent == TREE_ROOT_INO || self.nodes.get(&parent).is_some_and(|n| n.is_dir)) {
			return Err(libc::ENOTDIR);
		}
		if self.kids.get(&parent).is_some_and(|k| k.contains_key(name)) {
			return Err(libc::EEXIST);
		}
		let ino = self.alloc_ino();
		self.nodes.insert(ino, Node {
			parent,
			name: name.into(),
			id: None,
			is_dir: true,
			size: 0,
			mtime_ns: Self::now_ns(),
			blake3: None,
		});
		let path = self.path_of(ino).ok_or(libc::EIO)?;
		if let Err(errno) = self.journal_op(&Op::Mkdir { path }, Some(ino)) {
			self.nodes.remove(&ino);
			return Err(errno);
		}
		self
			.kids
			.entry(parent)
			.or_default()
			.insert(name.into(), ino);
		self.drain();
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
		Self::check_name(new_name)?;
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
		self.journal_op(&Op::Mv { from, to }, None)?;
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
		self.drain();
		Ok(())
	}

	/// `unlink` — a demotion from views: the entry goes, the bytes don't.
	pub fn unlink(&mut self, parent: u64, name: &str) -> Result<(), i32> {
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
		self.journal_op(&Op::Rm { path }, None)?;
		if let Some(k) = self.kids.get_mut(&parent) {
			k.remove(name);
		}
		if let Some(node) = self.nodes.remove(&ino)
			&& let Some(id) = node.id
		{
			self.ino_of.remove(&id);
		}
		self.drain();
		Ok(())
	}

	/// `rmdir` — empty dirs only, like everywhere.
	pub fn rmdir(&mut self, parent: u64, name: &str) -> Result<(), i32> {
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
		self.journal_op(&Op::Rm { path }, None)?;
		if let Some(k) = self.kids.get_mut(&parent) {
			k.remove(name);
		}
		self.kids.remove(&ino);
		if let Some(node) = self.nodes.remove(&ino)
			&& let Some(id) = node.id
		{
			self.ino_of.remove(&id);
		}
		self.drain();
		Ok(())
	}

	/// `create` — the start of a birth: an empty file and an open write
	/// buffer. Over an existing file it's a rewrite (the old entry will
	/// unlink and a fresh one be born at release).
	pub fn create(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		Self::check_name(name)?;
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
				let ino = self.alloc_ino();
				self.nodes.insert(ino, Node {
					parent,
					name: name.into(),
					id: None,
					is_dir: false,
					size: 0,
					mtime_ns: Self::now_ns(),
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
		self.bufs.insert(ino, Vec::new());
		self.meta_of(ino).ok_or(libc::EIO)
	}

	/// `open`. Reads fault the payload in through the shared cache (or the
	/// open buffer); a write-open must truncate — editing anchored bytes in
	/// place isn't a thing the room sells yet (deferred, named), a rewrite
	/// is.
	pub fn open(&mut self, ino: u64, write: bool, trunc: bool) -> Result<(), i32> {
		let node = self.nodes.get(&ino).ok_or(libc::ENOENT)?;
		if node.is_dir {
			return Err(libc::EISDIR);
		}
		if write {
			if self.bufs.contains_key(&ino) {
				if trunc {
					self.bufs.insert(ino, Vec::new());
				}
				return Ok(());
			}
			if !trunc {
				return Err(libc::EPERM);
			}
			self.bufs.insert(ino, Vec::new());
			return Ok(());
		}
		if self.bufs.contains_key(&ino) {
			return Ok(());
		}
		let hex = node.blake3.clone().ok_or(libc::ENODATA)?;
		if let Some(path) = self.cache.lock().unwrap().get(&hex) {
			self.opened.insert(ino, path);
			return Ok(());
		}
		let bytes = self
			.wire_blob(&hex)
			.map_err(|e| {
				self.wire_failed();
				eio(e)
			})?
			.ok_or(libc::ENODATA)?;
		let path = self
			.cache
			.lock()
			.unwrap()
			.put(&hex, &bytes)
			.map_err(|err| match err {
				CacheError::Full => libc::ENOSPC,
				CacheError::Lied | CacheError::Io(_) => {
					log::warn!("tree: couldn't land {hex}: {err}");
					libc::EIO
				},
			})?;
		self.opened.insert(ino, path);
		Ok(())
	}

	/// A buffer may grow to `end` bytes — bounded twice: one file never past
	/// the hold (`EFBIG`), and the open buffers together never past it
	/// either (`ENOSPC`). Checked before a byte is allocated, so a wild size
	/// is an errno, never an allocation that takes the process down.
	fn room_for(&self, ino: u64, end: u64) -> Result<usize, i32> {
		if end > self.hold {
			return Err(libc::EFBIG);
		}
		let others: u64 = self
			.bufs
			.iter()
			.filter(|(k, _)| **k != ino)
			.map(|(_, b)| b.len() as u64)
			.sum();
		if others.saturating_add(end) > self.hold {
			return Err(libc::ENOSPC);
		}
		Ok(end as usize)
	}

	/// `truncate` (setattr's size) — belongs to an open write buffer;
	/// resizing anchored bytes in place isn't a thing the room sells.
	pub fn truncate(&mut self, ino: u64, size: u64) -> Result<(), i32> {
		if !self.bufs.contains_key(&ino) {
			return Err(libc::EPERM);
		}
		let size = self.room_for(ino, size)?;
		if let Some(buf) = self.bufs.get_mut(&ino) {
			buf.resize(size, 0);
		}
		Ok(())
	}

	/// `write` — into the open buffer; the wire sees nothing until release.
	pub fn write(&mut self, ino: u64, offset: u64, data: &[u8]) -> Result<u32, i32> {
		if !self.bufs.contains_key(&ino) {
			return Err(libc::EPERM);
		}
		let end = offset.checked_add(data.len() as u64).ok_or(libc::EFBIG)?;
		let end = self.room_for(ino, end)?;
		let buf = self.bufs.get_mut(&ino).ok_or(libc::EPERM)?;
		if buf.len() < end {
			buf.resize(end, 0);
		}
		buf[offset as usize..end].copy_from_slice(data);
		Ok(data.len() as u32)
	}

	/// `read`.
	pub fn read(&mut self, ino: u64, offset: u64, size: u32) -> Result<Vec<u8>, i32> {
		if let Some(buf) = self.bufs.get(&ino) {
			let start = (offset as usize).min(buf.len());
			let end = start.saturating_add(size as usize).min(buf.len());
			return Ok(buf[start..end].to_vec());
		}
		for retry in [false, true] {
			if !self.opened.contains_key(&ino) {
				self.open(ino, false, false)?;
			}
			if let Some(buf) = self.bufs.get(&ino) {
				// open() found an open buffer after all
				let start = (offset as usize).min(buf.len());
				let end = start.saturating_add(size as usize).min(buf.len());
				return Ok(buf[start..end].to_vec());
			}
			let path = self.opened.get(&ino).ok_or(libc::EIO)?;
			match read_at(path, offset, size) {
				Ok(bytes) => return Ok(bytes),
				Err(_) if !retry => {
					self.opened.remove(&ino);
				},
				Err(_) => return Err(libc::EIO),
			}
		}
		Err(libc::EIO)
	}

	/// `release` — the last close, and the commit: a closed write buffer
	/// spools, journals a birth (a rewrite is the same one line, with the
	/// old entry's `rm` folded in) and drains. Reads just drop their
	/// handle; the bytes stay cached.
	pub fn release(&mut self, ino: u64) -> Result<(), i32> {
		self.opened.remove(&ino);
		let Some(buf) = self.bufs.remove(&ino) else {
			return Ok(());
		};
		let path = self.path_of(ino).ok_or(libc::EIO)?;
		let hex = blake3::hash(&buf).to_hex().to_string();
		let mtime = Self::now_ns();
		let size = buf.len() as u64;
		let upload = self.spool.add(&buf, "").map_err(|err| {
			log::warn!("tree: couldn't spool the file: {err}");
			if err.kind() == std::io::ErrorKind::StorageFull {
				libc::ENOSPC
			} else {
				libc::EIO
			}
		})?;
		let rewrite = self.nodes.get(&ino).is_some_and(|n| n.id.is_some());
		// The journal before anything local changes: a refused line leaves
		// the old version standing, here and on the node (DACRU-5)
		if let Err(errno) = self.journal_op(
			&Op::Link {
				path,
				blake3: hex.clone(),
				size,
				mtime,
				spool: upload.file.clone(),
				rewrite,
			},
			Some(ino),
		) {
			fs::remove_file(self.spool.path(&upload)).ok();
			return Err(errno);
		}
		// A rewrite: the old id stops naming this inode; the ack brings the new
		if let Some(id) = self.nodes.get_mut(&ino).and_then(|n| n.id.take()) {
			self.ino_of.remove(&id);
		}
		if let Some(node) = self.nodes.get_mut(&ino) {
			node.size = size;
			node.mtime_ns = mtime;
			node.blake3 = Some(hex.clone());
		}
		// The bytes are ours already — a re-open reads locally, best effort
		self.cache.lock().unwrap().put(&hex, &buf).ok();
		self.drain();
		Ok(())
	}
}

fn read_at(path: &std::path::Path, offset: u64, size: u32) -> std::io::Result<Vec<u8>> {
	let mut file = std::fs::File::open(path)?;
	file.seek(std::io::SeekFrom::Start(offset))?;
	let mut out = Vec::with_capacity(size as usize);
	file.take(size as u64).read_to_end(&mut out)?;
	Ok(out)
}

/// A wire that didn't answer is an IO error the caller retries by asking
/// again — the mount stays honest instead of hanging.
fn eio(err: String) -> i32 {
	log::warn!("tree: {err}");
	libc::EIO
}

#[cfg(test)]
mod tests {
	use super::*;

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
		assert_eq!(TreeRoom::split("a"), ("", "a"));
		assert_eq!(TreeRoom::split("a/b/c"), ("a/b", "c"));
	}

	#[test]
	fn the_rooms_never_share_an_inode() {
		assert!(in_room(TREE_ROOT_INO));
		assert!(!in_room(crate::hosts::HOSTS_ROOT_INO));
		assert!(!crate::hosts::in_room(TREE_ROOT_INO));
		assert!(!in_room(1), "the chunk room's range is its own");
	}

	// ── the drain, against a door that answers a script ────────────────

	use std::{io::Write, net::TcpListener};

	use common::test_env::TmpDir;

	/// A door that answers `script` in order — one connection each, the
	/// way the room dials (`connection: close`) — and remembers what was
	/// asked. Past the script the listener is gone: a dial fails, which the
	/// room reads as "nobody answered".
	struct Door {
		port: u16,
		asked: Arc<Mutex<Vec<String>>>,
	}

	impl Door {
		fn open(script: Vec<(u16, &'static str)>) -> Self {
			Self::serve(Box::new(script.into_iter()))
		}

		/// A door that answers the same thing to every ask, forever — the
		/// hostile pager, the node that never changes its mind.
		fn forever(status: u16, body: &'static str) -> Self {
			Self::serve(Box::new(std::iter::repeat((status, body))))
		}

		fn serve(script: Box<dyn Iterator<Item = (u16, &'static str)> + Send>) -> Self {
			let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
			let port = listener.local_addr().unwrap().port();
			let asked = Arc::new(Mutex::new(Vec::new()));
			let asked_ = asked.clone();
			std::thread::spawn(move || {
				for (status, body) in script {
					let Ok((mut stream, _)) = listener.accept() else {
						break;
					};
					// The head, then exactly the body it announces — so the
					// room's write never sees a reset before its read
					let mut raw = Vec::new();
					let mut chunk = [0u8; 4096];
					let body_len = loop {
						let n = stream.read(&mut chunk).unwrap_or(0);
						if n == 0 {
							break 0;
						}
						raw.extend_from_slice(&chunk[..n]);
						if let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
							let head = String::from_utf8_lossy(&raw[..end]).into_owned();
							let want: usize = head
								.lines()
								.find_map(|l| {
									l.split_once(':')
										.filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
								})
								.and_then(|(_, v)| v.trim().parse().ok())
								.unwrap_or(0);
							let path = head
								.lines()
								.next()
								.and_then(|l| l.split_whitespace().nth(1))
								.unwrap_or("?")
								.to_string();
							asked_.lock().unwrap().push(path);
							let have = raw.len() - end - 4;
							break want.saturating_sub(have);
						}
					};
					let mut rest = vec![0u8; body_len];
					if body_len > 0 {
						std::io::Read::read_exact(&mut stream, &mut rest).ok();
					}
					let reply = format!(
						"HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
						body.len()
					);
					stream.write_all(reply.as_bytes()).ok();
					stream.flush().ok();
				}
			});
			Self { port, asked }
		}

		fn asked(&self) -> Vec<String> { self.asked.lock().unwrap().clone() }
	}

	/// A room the way `dacru mount` builds one, pointed at the door, with
	/// `tree/`'s listing already known so nothing but the write path dials.
	fn room_at(door: &Door, data: &Path, quota: Option<u64>) -> TreeRoom {
		let cache = Arc::new(Mutex::new(
			BlobCache::open(data.join("blobs"), 64 * 1024 * 1024).expect("a blob cache dir"),
		));
		let cfg = Config {
			node: format!("http://127.0.0.1:{}", door.port),
			stream: "/media/stream".into(),
			brotli: false,
			primary: false,
			pocket: None,
		};
		let mut room =
			TreeRoom::new(cfg, Some("t".into()), cache, data, quota).expect("a room");
		room.base_id = Some("tree_id".into());
		room.fresh.insert(TREE_ROOT_INO, Instant::now());
		room
	}

	/// An entry the node already holds, as a listing would have left it.
	fn seed_file(room: &mut TreeRoom, name: &str, id: &str, bytes: &[u8]) -> u64 {
		let ino = room.alloc_ino();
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
		room.ino_of.insert(id.into(), ino);
		ino
	}

	fn spooled(room: &TreeRoom) -> usize { fs::read_dir(room.spool.dir()).unwrap().count() }

	fn birth(room: &mut TreeRoom, name: &str, bytes: &[u8]) -> (u64, Result<(), i32>) {
		let ino = room.create(TREE_ROOT_INO, name).expect("create").ino;
		room.write(ino, 0, bytes).expect("write");
		(ino, room.release(ino))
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
			let mut room = room_at(&door, &dir, None);
			room.fresh.clear(); // stale: the next readdir asks the node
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
		let mut room = room_at(&door, &dir, None);
		let a = room.create(TREE_ROOT_INO, "a.bin").unwrap().ino;
		assert_eq!(room.truncate(a, 1 << 40), Err(libc::EFBIG));
		assert_eq!(room.write(a, 1 << 40, b"x"), Err(libc::EFBIG));
		assert_eq!(
			room.write(a, u64::MAX, b"x"),
			Err(libc::EFBIG),
			"no overflow"
		);
		assert_eq!(room.meta_of(a).unwrap().size, 0, "nothing landed");

		room.hold = 16;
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
		let mut room = room_at(&door, &dir, None);
		let (ino, released) = birth(&mut room, "a.txt", b"hi");
		assert_eq!(
			released,
			Ok(()),
			"the close itself is fine: the bytes are journaled"
		);
		assert_eq!(
			door.asked(),
			vec!["/media/ingest/have", "/media/tree/link"],
			"the drain ran once: have, then the name"
		);
		assert_eq!(room.pending_count(), 1, "the 401 must not drop the op");
		assert_eq!(spooled(&room), 1, "…nor sweep its bytes");
		assert_eq!(room.nodes[&ino].id, None, "nothing landed yet");
		assert!(
			!room.wire_ok(),
			"the drain backs off after a come-back-later"
		);

		// Later — the token renewed, the backoff over
		room.wire_down_until = None;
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
		let mut room = room_at(&door, &dir, Some(380));
		room.wire_down_until = Some(Instant::now() + Duration::from_secs(3600));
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
				.journal
				.iter()
				.any(|e| matches!(serde_json::from_str::<Op>(&e.value), Ok(Op::Rm { .. }))),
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
		let mut room = room_at(&door, &dir, None);
		let ino = seed_file(&mut room, "a.txt", "old_id", b"v1");
		room.open(ino, true, true).unwrap();
		room.write(ino, 0, b"v2").unwrap();
		assert_eq!(room.release(ino), Ok(()));
		assert_eq!(door.asked(), vec![
			"/media/ingest/have",
			"/media/tree/rm",
			"/media/tree/link"
		]);
		assert_eq!(room.pending_count(), 0);
		assert_eq!(room.nodes[&ino].id.as_deref(), Some("new_id"));
		assert_eq!(room.ino_of.get("new_id"), Some(&ino));
		assert!(!room.ino_of.contains_key("old_id"));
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
		let mut room = room_at(&door, &dir, None);
		let ino = seed_file(&mut room, "a.txt", "old_id", b"v1");
		room.open(ino, true, true).unwrap();
		room.write(ino, 0, b"v2").unwrap();
		assert_eq!(room.release(ino), Ok(()));
		assert_eq!(room.pending_count(), 0);
		assert_eq!(room.nodes[&ino].id.as_deref(), Some("new_id"));
	}
}
