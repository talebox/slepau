//! The `hosts/` room — the attic's read path in the mount (docs/anchor.md
//! M2, "the union, mounted"). *Your old laptop, grep-able from your new
//! one.*
//!
//! Read-only, and placeholder-shaped: `readdir`/`lookup`/`stat` answer
//! from the tree doors with correct sizes, and **a crawler earns metadata
//! only** — payloads move on `open()`, the human gesture, faulted in
//! through the client blob cache and never sooner. Writes refuse with
//! `EROFS`; a cache that can't hold the next payload refuses with
//! `ENOSPC` (docs/dacru.md, the two inherited rules).
//!
//! FUSE-agnostic like `world.rs`, and in the library half like `ingest`,
//! for the same two reasons: the macOS/Windows doors later, and the
//! talebox `it` suite driving it directly against a real node with no
//! kernel in the loop. Everything rides the client core ([`client::hosts`]
//! for the walk, [`client::blobs`] for the bytes) — anything the core
//! can't express, this room must not do.

use std::{
	collections::HashMap,
	io::{Read, Seek},
	path::PathBuf,
	sync::{Arc, Mutex},
	time::{Duration, Instant},
};

use client::{
	blobs::{BlobCache, CacheError},
	conn::Config,
	hosts as wire,
};

/// The room's inode range: bit 63 set. The chunk room allocates small
/// counters upward from 1; the two can never meet.
pub const HOSTS_BIT: u64 = 1 << 63;
/// The `hosts/` dir itself, at the mount root.
pub const HOSTS_ROOT_INO: u64 = HOSTS_BIT | 1;
/// Its name there.
pub const HOSTS_NAME: &str = "hosts";

/// How long an answer keeps answering before the node is asked again.
/// The kernel's own TTL is 1s; this is what keeps a file manager
/// stat-ing a big listing from turning into wire chatter.
const FRESH: Duration = Duration::from_secs(10);

/// What a `stat` needs — everything but the name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Meta {
	pub ino: u64,
	pub is_dir: bool,
	pub size: u64,
	/// Nanoseconds since epoch, as the source machine reported it.
	pub mtime_ns: u64,
}

/// One row of a directory listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
	pub name: String,
	pub ino: u64,
	pub is_dir: bool,
}

/// The last thing the node said about one entry.
#[derive(Debug, Clone)]
struct Known {
	id: String,
	/// The dir ino this entry was met under — a stale stat refreshes the
	/// whole sibling listing (one call), never one entry at a time.
	parent: u64,
	is_dir: bool,
	size: u64,
	mtime_ns: u64,
	blake3: Option<String>,
	fresh: Instant,
}

/// A directory's listing: ordered for `readdir`, indexed for `lookup`.
struct Listing {
	rows: Vec<(String, u64)>,
	by_name: HashMap<String, u64>,
	fresh: Instant,
}

/// Is this inode the hosts room's to answer?
pub fn in_room(ino: u64) -> bool { ino & HOSTS_BIT != 0 }

pub struct HostsRoom {
	cfg: Config,
	token: Option<String>,
	rt: tokio::runtime::Runtime,
	/// Shared with the `tree/` room ([`crate::canon`]): one cache, one
	/// quota — the mount's payload budget is a single number.
	cache: Arc<Mutex<BlobCache>>,
	/// Session-stable inos per entry id — an open fd survives any refresh.
	ino_of: HashMap<String, u64>,
	known: HashMap<u64, Known>,
	dirs: HashMap<u64, Listing>,
	/// Opened files → where their bytes landed in the cache.
	opened: HashMap<u64, PathBuf>,
	next_ino: u64,
	calls: u64,
}

impl HostsRoom {
	/// A fresh session (a renewal, a re-login): the room's reads ride it
	/// from here on.
	pub fn set_token(&mut self, token: Option<String>) { self.token = token; }

	pub fn new(
		cfg: Config,
		token: Option<String>,
		cache: Arc<Mutex<BlobCache>>,
	) -> std::io::Result<Self> {
		let rt = tokio::runtime::Builder::new_current_thread()
			.enable_all()
			.build()?;
		Ok(Self {
			cfg,
			token,
			rt,
			cache,
			ino_of: HashMap::new(),
			known: HashMap::new(),
			dirs: HashMap::new(),
			opened: HashMap::new(),
			// 1 is the room's own root
			next_ino: 2,
			calls: 0,
		})
	}

	/// How many times the wire was asked anything — the honest number the
	/// 100k gate counts.
	pub fn wire_calls(&self) -> u64 { self.calls }

	/// Bytes the cache holds — zero until someone actually opens a file,
	/// which is the crawler rule made assertable.
	pub fn cached_bytes(&self) -> u64 { self.cache.lock().unwrap().used() }

	/// The entry id behind an inode — the xattr badge.
	pub fn id_of(&self, ino: u64) -> Option<String> {
		self.known.get(&ino).map(|k| k.id.clone())
	}

	/// A file whose bytes haven't been faulted in yet.
	pub fn is_placeholder(&self, ino: u64) -> bool {
		self.known.get(&ino).is_some_and(|k| {
			!k.is_dir
				&& !k
					.blake3
					.as_deref()
					.is_some_and(|hex| self.cache.lock().unwrap().contains(hex))
		})
	}

	// ── the wire, counted ──────────────────────────────────────────────

	fn wire_lookup(
		&mut self,
		parent_id: &str,
		name: &str,
	) -> Result<Option<wire::Row>, i32> {
		self.calls += 1;
		self
			.rt
			.block_on(wire::lookup(
				&self.cfg,
				self.token.as_deref(),
				parent_id,
				name,
			))
			.map_err(eio)
	}

	fn wire_page(&mut self, dir_id: &str, after: &str) -> Result<Option<wire::Page>, i32> {
		self.calls += 1;
		self
			.rt
			.block_on(wire::list_page(
				&self.cfg,
				self.token.as_deref(),
				dir_id,
				after,
				wire::PAGE,
			))
			.map_err(eio)
	}

	fn wire_blob(&mut self, hex: &str) -> Result<Option<Vec<u8>>, i32> {
		self.calls += 1;
		self
			.rt
			.block_on(wire::blob(&self.cfg, self.token.as_deref(), hex))
			.map_err(eio)
	}

	// ── the projection ─────────────────────────────────────────────────

	fn alloc_ino(&mut self, id: &str) -> u64 {
		if let Some(ino) = self.ino_of.get(id) {
			return *ino;
		}
		let ino = HOSTS_BIT | self.next_ino;
		self.next_ino += 1;
		self.ino_of.insert(id.into(), ino);
		ino
	}

	/// Learns (or refreshes) one entry the node just described.
	fn register(&mut self, parent: u64, row: &wire::Row) -> u64 {
		let ino = self.alloc_ino(&row.id);
		self.known.insert(ino, Known {
			id: row.id.clone(),
			parent,
			is_dir: row.is_dir(),
			size: row.size,
			mtime_ns: row.mtime,
			blake3: row.blake3.clone(),
			fresh: Instant::now(),
		});
		ino
	}

	fn meta_of(&self, ino: u64) -> Option<Meta> {
		if ino == HOSTS_ROOT_INO {
			return Some(Meta {
				ino,
				is_dir: true,
				size: 0,
				mtime_ns: 0,
			});
		}
		self.known.get(&ino).map(|k| Meta {
			ino,
			is_dir: k.is_dir,
			size: k.size,
			mtime_ns: k.mtime_ns,
		})
	}

	/// The node-side id behind a dir ino. `Ok(None)` is the one honest
	/// gap: the room's root when this node holds no `hosts/` yet.
	fn id_of_dir(&mut self, ino: u64) -> Result<Option<String>, i32> {
		if ino != HOSTS_ROOT_INO {
			let k = self.known.get(&ino).ok_or(libc::ENOENT)?;
			if !k.is_dir {
				return Err(libc::ENOTDIR);
			}
			return Ok(Some(k.id.clone()));
		}
		if let Some(k) = self.known.get(&HOSTS_ROOT_INO) {
			return Ok(Some(k.id.clone()));
		}
		// The one name the node's tree spells for us: /hosts
		match self.wire_lookup(wire::ROOT, HOSTS_NAME)? {
			Some(row) => {
				self.known.insert(HOSTS_ROOT_INO, Known {
					id: row.id.clone(),
					parent: 0,
					is_dir: true,
					size: 0,
					mtime_ns: row.mtime,
					fresh: Instant::now(),
					blake3: None,
				});
				Ok(Some(row.id))
			},
			// Nothing ingested yet — an empty room, not an error
			None => Ok(None),
		}
	}

	/// The listing behind a dir ino, fetched (in pages) when stale.
	fn listing(&mut self, ino: u64) -> Result<&Listing, i32> {
		let fresh = self
			.dirs
			.get(&ino)
			.is_some_and(|l| l.fresh.elapsed() < FRESH);
		if !fresh {
			let mut rows = Vec::new();
			if let Some(dir_id) = self.id_of_dir(ino)? {
				let mut after = String::new();
				loop {
					// A dir that vanished mid-walk answers what a vanished
					// dir is
					let page = self.wire_page(&dir_id, &after)?.ok_or(libc::ENOENT)?;
					for row in &page.entries {
						let child = self.register(ino, row);
						rows.push((row.name.clone(), child));
					}
					// "More" with nothing in it — or nothing *new* — would page
					// forever; the listing ends where it is
					match (page.more, page.entries.last()) {
						(true, Some(last)) if last.name > after => after = last.name.clone(),
						_ => break,
					}
				}
			}
			let by_name = rows.iter().map(|(n, i)| (n.clone(), *i)).collect();
			self.dirs.insert(ino, Listing {
				rows,
				by_name,
				fresh: Instant::now(),
			});
		}
		Ok(self.dirs.get(&ino).unwrap())
	}

	// ── the syscalls ───────────────────────────────────────────────────

	/// `getattr`. A stale entry refreshes its whole sibling listing — one
	/// call answers the next 100k stats, never one call per file.
	pub fn attr(&mut self, ino: u64) -> Result<Meta, i32> {
		if ino == HOSTS_ROOT_INO {
			return Ok(self.meta_of(ino).unwrap());
		}
		let (parent, fresh) = {
			let k = self.known.get(&ino).ok_or(libc::ENOENT)?;
			(k.parent, k.fresh.elapsed() < FRESH)
		};
		if !fresh && parent != 0 {
			self.listing(parent)?;
		}
		self.meta_of(ino).ok_or(libc::ENOENT)
	}

	/// `lookup`. A fresh listing answers (yes or no) without the wire; a
	/// cold walk costs one call per path component.
	pub fn lookup(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		let listed = self
			.dirs
			.get(&parent)
			.filter(|l| l.fresh.elapsed() < FRESH)
			.map(|l| l.by_name.get(name).copied());
		match listed {
			Some(Some(ino)) => return self.meta_of(ino).ok_or(libc::ENOENT),
			Some(None) => return Err(libc::ENOENT),
			None => {},
		}
		let Some(parent_id) = self.id_of_dir(parent)? else {
			return Err(libc::ENOENT);
		};
		match self.wire_lookup(&parent_id, name)? {
			Some(row) => {
				let ino = self.register(parent, &row);
				self.meta_of(ino).ok_or(libc::ENOENT)
			},
			None => Err(libc::ENOENT),
		}
	}

	/// `readdir`, whole — the kernel pages through it by offset, and the
	/// listing answers every page from one fetch.
	pub fn readdir(&mut self, ino: u64) -> Result<Vec<Entry>, i32> {
		let rows = self.listing(ino)?.rows.clone();
		Ok(
			rows
				.into_iter()
				.map(|(name, ino)| Entry {
					name,
					is_dir: self.known.get(&ino).is_some_and(|k| k.is_dir),
					ino,
				})
				.collect(),
		)
	}

	/// `open` — the human gesture that moves bytes. Faults the payload in
	/// through the blob cache; a hit costs nothing. `write` is `EROFS`
	/// before anything else: the attic is read-only.
	pub fn open(&mut self, ino: u64, write: bool) -> Result<(), i32> {
		if write {
			return Err(libc::EROFS);
		}
		let k = self.known.get(&ino).ok_or(libc::ENOENT)?;
		if k.is_dir || ino == HOSTS_ROOT_INO {
			return Err(libc::EISDIR);
		}
		// A file the ladder skipped (or whose bytes never landed) has a
		// size and no payload to give
		let hex = k.blake3.clone().ok_or(libc::ENODATA)?;
		if let Some(path) = self.cache.lock().unwrap().get(&hex) {
			self.opened.insert(ino, path);
			return Ok(());
		}
		let bytes = self.wire_blob(&hex)?.ok_or(libc::ENODATA)?;
		let path = self
			.cache
			.lock()
			.unwrap()
			.put(&hex, &bytes)
			.map_err(|err| match err {
				CacheError::Full => libc::ENOSPC,
				CacheError::Lied | CacheError::Io(_) => {
					log::warn!("hosts: couldn't land {hex}: {err}");
					libc::EIO
				},
			})?;
		self.opened.insert(ino, path);
		Ok(())
	}

	/// `read`: offset + size out of the cached payload. A read on an
	/// unopened (or evicted-behind-our-back) file faults it back in —
	/// a read is an explicit gesture, not a crawl.
	pub fn read(&mut self, ino: u64, offset: u64, size: u32) -> Result<Vec<u8>, i32> {
		for retry in [false, true] {
			if !self.opened.contains_key(&ino) {
				self.open(ino, false)?;
			}
			let path = self.opened.get(&ino).ok_or(libc::EIO)?;
			match read_at(path, offset, size) {
				Ok(bytes) => return Ok(bytes),
				Err(_) if !retry => {
					// The cache moved under us — drop the stale path and
					// fault back in, once
					self.opened.remove(&ino);
				},
				Err(_) => return Err(libc::EIO),
			}
		}
		Err(libc::EIO)
	}

	/// `release` — the last close. The bytes stay cached (that's the
	/// point); only the handle's path mapping goes.
	pub fn release(&mut self, ino: u64) { self.opened.remove(&ino); }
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
	log::warn!("hosts: {err}");
	libc::EIO
}
