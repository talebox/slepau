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
//! The room holds no wire of its own (D9): it answers from what it has
//! learned, and hands the [`Courier`] a [`Fetch`] for what it hasn't —
//! waiting bounded, `EAGAIN` past the patience — while a listing it
//! already holds is served stale and refreshed behind the answer.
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

use crate::courier::{Courier, Delivery, Fetch, Landed, Miss, Waiting};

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
	courier: Courier,
	waiting: Waiting,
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
	/// A room with a courier of its own — a one-shot process's shape (the
	/// `it` suite). The mount shares one courier: [`Self::with_courier`].
	pub fn new(
		cfg: Config,
		token: Option<String>,
		cache: Arc<Mutex<BlobCache>>,
	) -> std::io::Result<Self> {
		Ok(Self::with_courier(Courier::spawn(cfg, None, token)?, cache))
	}

	pub fn with_courier(courier: Courier, cache: Arc<Mutex<BlobCache>>) -> Self {
		Self {
			courier,
			waiting: Waiting::default(),
			cache,
			ino_of: HashMap::new(),
			known: HashMap::new(),
			dirs: HashMap::new(),
			opened: HashMap::new(),
			// 1 is the room's own root
			next_ino: 2,
			calls: 0,
		}
	}

	/// How many requests the wire made on this room's behalf — the honest
	/// number the 100k gate counts.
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

	// ── the courier, counted ───────────────────────────────────────────

	/// Waits (bounded) for a fetch. `EAGAIN` while it's still on its way,
	/// `EIO` when the wire failed.
	fn ask(&mut self, fetch: Fetch) -> Result<Landed, i32> {
		match self.courier.fetch(&mut self.waiting, fetch) {
			Ok(Delivery { landed, requests }) => {
				self.calls += requests;
				landed.map_err(eio)
			},
			Err(Miss::Wait) => Err(libc::EAGAIN),
			Err(Miss::Gone) => Err(libc::EIO),
		}
	}

	/// What has landed of a fetch, starting it if nobody has — no waiting.
	/// The refresh behind a stale answer.
	fn glance(&mut self, fetch: Fetch) -> Option<Landed> {
		match self.courier.poll(&mut self.waiting, fetch) {
			Ok(Delivery { landed, requests }) => {
				self.calls += requests;
				match landed {
					Ok(landed) => Some(landed),
					Err(why) => {
						log::debug!("hosts: a refresh didn't land ({why}); serving what's here.");
						None
					},
				}
			},
			Err(_) => None,
		}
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
		match self.ask(Fetch::RootId(HOSTS_NAME))? {
			Landed::RootId(Some(row)) => {
				self.known.insert(HOSTS_ROOT_INO, Known {
					id: row.id.clone(),
					parent: 0,
					is_dir: true,
					size: 0,
					mtime_ns: row.mtime,
					blake3: None,
				});
				Ok(Some(row.id))
			},
			// Nothing ingested yet — an empty room, not an error
			Landed::RootId(None) => Ok(None),
			_ => Err(libc::EIO),
		}
	}

	/// A listing the node just answered, folded in.
	fn learn(&mut self, ino: u64, landed: Landed) -> Result<(), i32> {
		let rows = match landed {
			Landed::Listing(Some(rows)) => rows,
			// A dir that vanished mid-walk answers what a vanished dir is
			Landed::Listing(None) => return Err(libc::ENOENT),
			_ => return Err(libc::EIO),
		};
		let mut listed = Vec::with_capacity(rows.len());
		for row in &rows {
			let child = self.register(ino, row);
			listed.push((row.name.clone(), child));
		}
		let by_name = listed.iter().map(|(n, i)| (n.clone(), *i)).collect();
		self.dirs.insert(ino, Listing {
			rows: listed,
			by_name,
			fresh: Instant::now(),
		});
		Ok(())
	}

	/// The listing behind a dir ino: fresh, or held and refreshed behind
	/// the answer, or — never held — fetched now, bounded.
	fn listing(&mut self, ino: u64) -> Result<&Listing, i32> {
		let held = self.dirs.get(&ino).map(|l| l.fresh.elapsed() < FRESH);
		match (held, self.id_of_dir(ino)?) {
			(Some(true), _) => {},
			// The node holds no hosts/ yet: an empty room
			(_, None) => {
				self.dirs.insert(ino, Listing {
					rows: Vec::new(),
					by_name: HashMap::new(),
					fresh: Instant::now(),
				});
			},
			(Some(false), Some(dir_id)) => {
				if let Some(landed) = self.glance(Fetch::Listing { dir_id }) {
					self.learn(ino, landed)?;
				}
			},
			(None, Some(dir_id)) => {
				let landed = self.ask(Fetch::Listing { dir_id })?;
				self.learn(ino, landed)?;
			},
		}
		self.dirs.get(&ino).ok_or(libc::EIO)
	}

	// ── the syscalls ───────────────────────────────────────────────────

	/// `getattr`. Answers what's known; a stale entry refreshes its whole
	/// sibling listing behind the answer — one call answers the next 100k
	/// stats, never one call per file, and never a wait.
	pub fn attr(&mut self, ino: u64) -> Result<Meta, i32> {
		if ino == HOSTS_ROOT_INO {
			return Ok(self.meta_of(ino).unwrap());
		}
		let parent = self.known.get(&ino).ok_or(libc::ENOENT)?.parent;
		let stale = self
			.dirs
			.get(&parent)
			.is_some_and(|l| l.fresh.elapsed() >= FRESH);
		if stale && let Ok(Some(dir_id)) = self.id_of_dir(parent) {
			if let Some(landed) = self.glance(Fetch::Listing { dir_id }) {
				self.learn(parent, landed).ok();
			}
		}
		self.meta_of(ino).ok_or(libc::ENOENT)
	}

	/// `lookup`. A held listing answers (yes or no) without the wire; a
	/// cold walk costs one call per path component.
	pub fn lookup(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		if self.dirs.contains_key(&parent) {
			let ino = self.listing(parent)?.by_name.get(name).copied();
			return match ino {
				Some(ino) => self.meta_of(ino).ok_or(libc::ENOENT),
				None => Err(libc::ENOENT),
			};
		}
		let Some(parent_id) = self.id_of_dir(parent)? else {
			return Err(libc::ENOENT);
		};
		match self.ask(Fetch::Lookup {
			parent_id,
			name: name.into(),
		})? {
			Landed::Lookup(Some(row)) => {
				let ino = self.register(parent, &row);
				self.meta_of(ino).ok_or(libc::ENOENT)
			},
			Landed::Lookup(None) => Err(libc::ENOENT),
			_ => Err(libc::EIO),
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
	/// through the blob cache (bounded: `EAGAIN` while it's still coming,
	/// and the next open finds it); a hit costs nothing. `write` is
	/// `EROFS` before anything else: the attic is read-only.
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
		let bytes = match self.ask(Fetch::Blob(hex.clone()))? {
			Landed::Blob(Some(bytes)) => bytes,
			Landed::Blob(None) => return Err(libc::ENODATA),
			_ => return Err(libc::EIO),
		};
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

#[cfg(test)]
mod tests {
	use super::*;
	use crate::door::Door;

	fn room_at(door: &Door, patience: Duration) -> (HostsRoom, common::test_env::TmpDir) {
		let dir = common::test_env::TmpDir::new("dacru_hosts", "room");
		let cache = Arc::new(Mutex::new(
			BlobCache::open(dir.join("blobs"), 1 << 20).expect("a blob cache dir"),
		));
		let courier = Courier::spawn(door.config(), None, Some("t".into()))
			.expect("a courier")
			.with_patience(patience);
		(HostsRoom::with_courier(courier, cache), dir)
	}

	/// DACRU-2: the node accepts and never answers. Every read syscall on
	/// the attic returns within the patience — `EAGAIN`, never a frozen
	/// dispatch thread — and the room is still a room after.
	#[test]
	fn every_read_returns_when_the_node_stalls() {
		let door = Door::stalled();
		let patience = Duration::from_millis(200);
		let (mut room, _dir) = room_at(&door, patience);
		let t0 = Instant::now();
		assert_eq!(room.readdir(HOSTS_ROOT_INO), Err(libc::EAGAIN));
		assert_eq!(room.lookup(HOSTS_ROOT_INO, "laptop"), Err(libc::EAGAIN));
		assert!(room.attr(HOSTS_ROOT_INO).is_ok(), "the root always stats");
		assert!(
			t0.elapsed() < Duration::from_secs(5),
			"bounded: {:?}",
			t0.elapsed()
		);
	}

	/// A held listing is served stale at once and refreshed behind the
	/// answer; a cold one is fetched, bounded. The requests are counted.
	#[test]
	fn a_held_listing_answers_at_once_and_a_cold_one_is_fetched() {
		let door = Door::open(vec![
			(200, r#"{"id":"hosts_id","kind":"dir"}"#),
			(
				200,
				r#"{"entries":[{"name":"laptop","id":"l","kind":"dir"}],"more":false}"#,
			),
		]);
		let (mut room, _dir) = room_at(&door, Duration::from_secs(5));
		let rows = room
			.readdir(HOSTS_ROOT_INO)
			.expect("a cold listing fetches");
		assert_eq!(rows.len(), 1);
		assert_eq!(room.wire_calls(), 2, "the root's id, then one page");
		// Fresh: no wire
		assert_eq!(room.lookup(HOSTS_ROOT_INO, "laptop").unwrap().is_dir, true);
		assert_eq!(room.lookup(HOSTS_ROOT_INO, "nope"), Err(libc::ENOENT));
		assert_eq!(room.wire_calls(), 2);
		// Stale: served from what's here, the refresh behind it (the door is
		// gone, so it fails quietly — the listing stands)
		room.dirs.get_mut(&HOSTS_ROOT_INO).unwrap().fresh = Instant::now() - FRESH * 2;
		let t0 = Instant::now();
		assert_eq!(room.readdir(HOSTS_ROOT_INO).unwrap().len(), 1);
		assert!(
			t0.elapsed() < Duration::from_secs(1),
			"no wait on a held listing"
		);
	}
}
