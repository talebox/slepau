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
//! learned, and hands its [`Errands`] desk a [`Fetch`] for what it hasn't
//! — waiting bounded, `EAGAIN` past the patience — while a listing it
//! already holds is served stale and refreshed behind the answer. Its
//! machinery is [`crate::room`]'s, shared with the other three rooms
//! (D1): the mint, the errands, the ladder, the fault-in, the errnos.
//! What's left here is what is actually the attic's — that its entries
//! come from the tree doors, and that nothing may be written.
//!
//! FUSE-agnostic like `world.rs`, and in the library half like `ingest`,
//! for the same two reasons: the macOS/Windows doors later, and the
//! talebox `it` suite driving it directly against a real node with no
//! kernel in the loop. Everything rides the client core ([`client::hosts`]
//! for the walk, [`client::blobs`] for the bytes) — anything the core
//! can't express, this room must not do.

use std::{
	collections::HashMap,
	sync::{Arc, Mutex},
};

use client::{blobs::BlobCache, conn::Config, hosts as wire};

pub use crate::room::{Entry, HOSTS_BIT, Meta};
use crate::{
	courier::{Courier, Errands, Fetch, Landed},
	lock::LockOk,
	room::{self, Badges, Freshening, Listing, Mint, Room},
	world::Action,
};

/// The `hosts/` dir itself, at the mount root.
pub const HOSTS_ROOT_INO: u64 = HOSTS_BIT | 1;
/// Its name there.
pub const HOSTS_NAME: &str = "hosts";

/// What this room calls itself in a log line.
const WHO: &str = "hosts";

/// Is this inode the hosts room's to answer?
pub fn in_room(ino: u64) -> bool {
	matches!(room::route_bit(ino), Some(room::Bit::Hosts))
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

pub struct HostsRoom {
	errands: Errands,
	/// Shared with the `tree/` room ([`crate::canon`]): one cache, one
	/// quota — the mount's payload budget is a single number.
	cache: Arc<Mutex<BlobCache>>,
	/// Session-stable inos per entry id — an open fd survives any refresh.
	mint: Mint,
	known: HashMap<u64, Known>,
	dirs: HashMap<u64, Listing>,
	/// Opened files, each held open for as long as it is (P5).
	opened: room::Opened,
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
			errands: Errands::new(WHO, courier),
			cache,
			mint: Mint::new(room::Bit::Hosts),
			known: HashMap::new(),
			dirs: HashMap::new(),
			opened: room::Opened::new(),
		}
	}

	/// How many requests the wire made on this room's behalf — the honest
	/// number the 100k gate counts.
	pub fn wire_calls(&self) -> u64 { self.errands.calls() }

	/// Bytes the cache holds — zero until someone actually opens a file,
	/// which is the crawler rule made assertable.
	pub fn cached_bytes(&self) -> u64 { self.cache.lock_ok().used() }

	/// The entry id behind an inode — the xattr badge.
	pub fn id_of(&self, ino: u64) -> Option<String> {
		self.known.get(&ino).map(|k| k.id.clone())
	}

	/// A file whose bytes haven't been faulted in yet.
	pub fn is_placeholder(&self, ino: u64) -> bool {
		self.known.get(&ino).is_some_and(|k| {
			!k.is_dir && room::is_placeholder(&self.cache, k.blake3.as_deref(), false)
		})
	}

	// ── the projection ─────────────────────────────────────────────────

	/// Learns (or refreshes) one entry the node just described.
	fn register(&mut self, parent: u64, row: &wire::Row) -> u64 {
		let ino = self.mint.of(&row.id);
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
		match self.errands.ask(Fetch::RootId(HOSTS_NAME))? {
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
			// The node keys a machine tree by its device id and puts the nice
			// name on the row (`docs/anchor.md`); a person reads the name
			listed.push((row.present_name(), child));
		}
		self.dirs.insert(ino, Listing::of(listed));
		Ok(())
	}

	/// The listing behind a dir ino, up the shared ladder
	/// ([`room::freshen`]): fresh, or held and refreshed behind the answer,
	/// or — never held — fetched now, bounded.
	fn listing(&mut self, ino: u64) -> Result<&Listing, i32> {
		let since = self.dirs.get(&ino).map(|l| l.fresh);
		match self.id_of_dir(ino)? {
			// The node holds no hosts/ yet: an empty room
			None => {
				self.dirs.insert(ino, Listing::empty());
			},
			Some(dir_id) => {
				let fetch = Fetch::Listing { dir_id };
				match room::freshen(&mut self.errands, since, room::freshness(), fetch) {
					Freshening::Held | Freshening::Serve => {},
					Freshening::Learn(landed) => self.learn(ino, landed)?,
					Freshening::Cold(errno) => return Err(errno),
				}
			},
		}
		self.dirs.get(&ino).ok_or(libc::EIO)
	}

	/// The bytes behind a file — the hash the cache and the wire both name
	/// it by. A dir has none, and neither does a file the ladder skipped
	/// (it has a size and no payload to give).
	fn bytes_of(&self, ino: u64) -> Result<String, i32> {
		let k = self.known.get(&ino).ok_or(libc::ENOENT)?;
		if k.is_dir || ino == HOSTS_ROOT_INO {
			return Err(libc::EISDIR);
		}
		k.blake3.clone().ok_or(libc::ENODATA)
	}

	/// One page of a dir's rows as [`Entry`]s — `want` bounds it, and the
	/// whole listing is just the widest page.
	fn page(&mut self, ino: u64, from: usize, want: usize) -> Result<Vec<Entry>, i32> {
		let rows = self.listing(ino)?.page(from, want).to_vec();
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

	// ── the syscalls ───────────────────────────────────────────────────

	/// `getattr`. Answers what's known; a stale entry refreshes its whole
	/// sibling listing behind the answer — one call answers the next 100k
	/// stats, never one call per file, and never a wait.
	pub fn attr(&mut self, ino: u64) -> Result<Meta, i32> {
		if ino == HOSTS_ROOT_INO {
			return self.meta_of(ino).ok_or(libc::ENOENT);
		}
		let parent = self.known.get(&ino).ok_or(libc::ENOENT)?.parent;
		let since = self.dirs.get(&parent).map(|l| l.fresh);
		if room::rung(since, room::freshness()) == room::Rung::Refresh
			&& let Ok(Some(dir_id)) = self.id_of_dir(parent)
			&& let Some(landed) = self.errands.glance(Fetch::Listing { dir_id })
		{
			self.learn(parent, landed).ok();
		}
		self.meta_of(ino).ok_or(libc::ENOENT)
	}

	/// `lookup`. A held listing answers (yes or no) without the wire; a
	/// cold walk costs one call per path component. Under `hosts/` the
	/// listing is always the road: the entries are keyed by device id and
	/// the names a person types are the machines' labels, which only the
	/// listing carries (`client::hosts::Row::present_name`).
	pub fn lookup(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		if parent == HOSTS_ROOT_INO || self.dirs.contains_key(&parent) {
			let ino = self.listing(parent)?.ino_of(name);
			return match ino {
				Some(ino) => self.meta_of(ino).ok_or(libc::ENOENT),
				None => Err(libc::ENOENT),
			};
		}
		let Some(parent_id) = self.id_of_dir(parent)? else {
			return Err(libc::ENOENT);
		};
		match self.errands.ask(Fetch::Lookup {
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

	/// `readdir`, whole — the convenience for a one-shot consumer, which is
	/// what the talebox `it` suite is when it drives this room without a
	/// kernel. The kernel's own answer is [`Room::readdir`], a page at a
	/// time; this one is not on its way out.
	pub fn readdir(&mut self, ino: u64) -> Result<Vec<Entry>, i32> {
		self.page(ino, 0, usize::MAX)
	}

	/// `open` — the human gesture that moves bytes. Faults the payload in
	/// through the blob cache (bounded: `EAGAIN` while it's still coming,
	/// and the next open finds it); a hit costs nothing. `write` is
	/// `EROFS` before anything else: the attic is read-only.
	pub fn open(&mut self, ino: u64, write: bool) -> Result<(), i32> {
		if write {
			return Err(libc::EROFS);
		}
		let hex = self.bytes_of(ino)?;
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

	/// `read`: offset + size out of the cached payload. A read on an
	/// unopened (or evicted-behind-our-back) file faults it back in —
	/// a read is an explicit gesture, not a crawl.
	pub fn read(&mut self, ino: u64, offset: u64, size: u32) -> Result<Vec<u8>, i32> {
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

	/// `release` — the last close. The bytes stay cached (that's the
	/// point); only the handle's path mapping goes.
	pub fn release(&mut self, ino: u64) { self.opened.remove(&ino); }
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

impl Room for HostsRoom {
	fn attr(&mut self, ino: u64) -> Result<Meta, i32> { HostsRoom::attr(self, ino) }

	fn lookup(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		HostsRoom::lookup(self, parent, name)
	}

	fn readdir(&mut self, ino: u64, from: i64) -> Result<Vec<Entry>, i32> {
		self.page(ino, from.max(0) as usize, room::PAGE)
	}

	/// The attic sells no writing, so `trunc` is nothing to it: a write
	/// open is `EROFS` whatever it asked for.
	fn open(&mut self, ino: u64, write: bool, _trunc: bool) -> Result<(), i32> {
		HostsRoom::open(self, ino, write)
	}

	fn read(&mut self, ino: u64, offset: u64, size: u32) -> Result<Vec<u8>, i32> {
		HostsRoom::read(self, ino, offset, size)
	}

	fn release(&mut self, ino: u64) -> Result<Option<Action>, i32> {
		HostsRoom::release(self, ino);
		Ok(None)
	}

	fn badges(&self, ino: u64) -> Badges {
		Badges {
			id: self.id_of(ino),
			// Nothing of ours is ever on its way home from here
			pending: false,
			placeholder: self.is_placeholder(ino),
		}
	}
}

#[cfg(test)]
mod tests {
	use std::time::{Duration, Instant};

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
		assert!(room.lookup(HOSTS_ROOT_INO, "laptop").unwrap().is_dir);
		assert_eq!(room.lookup(HOSTS_ROOT_INO, "nope"), Err(libc::ENOENT));
		assert_eq!(room.wire_calls(), 2);
		// Stale: served from what's here, the refresh behind it (the door is
		// gone, so it fails quietly — the listing stands)
		room.dirs.get_mut(&HOSTS_ROOT_INO).unwrap().fresh = room::soft_stale(room::FRESH * 2);
		let t0 = Instant::now();
		assert_eq!(room.readdir(HOSTS_ROOT_INO).unwrap().len(), 1);
		assert!(
			t0.elapsed() < Duration::from_secs(1),
			"no wait on a held listing"
		);
	}

	/// The machine is keyed by its device id and displayed by its nice name
	/// (`docs/anchor.md`, "The machine is a key"): the listing presents the
	/// label, a `lookup` by the label resolves it, and the badge a mount
	/// hangs on it is still the id.
	#[test]
	fn a_machine_presents_its_nice_name_and_looks_up_by_it() {
		let door = Door::open(vec![
			(200, r#"{"id":"hosts_id","kind":"dir"}"#),
			(
				200,
				r#"{"entries":[{"name":"babab_dabab","label":"laptop","id":"m1","kind":"dir"}],"more":false}"#,
			),
		]);
		let (mut room, _dir) = room_at(&door, Duration::from_secs(5));
		let rows = room.readdir(HOSTS_ROOT_INO).expect("the listing");
		assert_eq!(
			rows[0].name, "laptop",
			"the nice name is what a person sees"
		);
		let meta = room
			.lookup(HOSTS_ROOT_INO, "laptop")
			.expect("by the nice name, from the held listing");
		assert!(meta.is_dir);
		assert_eq!(
			room.id_of(meta.ino).as_deref(),
			Some("m1"),
			"the entry stays keyed by its id — the badge says so"
		);
	}

	/// The trait `fs.rs` will dispatch through answers a *page*, not the
	/// whole listing: the kernel asks again with the next offset, and a
	/// 100k-entry dir stops being quadratic (P3).
	#[test]
	fn the_trait_answers_one_page_at_a_time() {
		let mut rows = String::new();
		for n in 0..(room::PAGE + 20) {
			if n > 0 {
				rows.push(',');
			}
			rows.push_str(&format!(
				r#"{{"name":"f{n:05}","id":"id{n}","kind":"file"}}"#
			));
		}
		let body: &'static str =
			Box::leak(format!(r#"{{"entries":[{rows}],"more":false}}"#).into_boxed_str());
		let door = Door::open(vec![
			(200, r#"{"id":"hosts_id","kind":"dir"}"#),
			(200, body),
		]);
		let (mut room, _dir) = room_at(&door, Duration::from_secs(5));
		let first = Room::readdir(&mut room, HOSTS_ROOT_INO, 0).expect("a page");
		assert_eq!(first.len(), room::PAGE, "a page, not the lot");
		assert_eq!(first[0].name, "f00000");
		let next = Room::readdir(&mut room, HOSTS_ROOT_INO, room::PAGE as i64).unwrap();
		assert_eq!(next.len(), 20, "the last page is short");
		assert_eq!(next[0].name, format!("f{:05}", room::PAGE));
		assert!(
			Room::readdir(&mut room, HOSTS_ROOT_INO, 10_000)
				.unwrap()
				.is_empty(),
			"past the end is the end"
		);
		assert_eq!(room.wire_calls(), 2, "one fetch answered every page");
	}

	/// The attic's refusals, as the trait spells them: read-only, all of
	/// it, and the badges the mount hangs on an entry.
	#[test]
	fn the_attic_refuses_every_write_and_wears_its_badges() {
		let door = Door::open(vec![
			(200, r#"{"id":"hosts_id","kind":"dir"}"#),
			(
				200,
				r#"{"entries":[{"name":"note.txt","id":"n","kind":"file","size":4,"blake3":"aa"}],"more":false}"#,
			),
		]);
		let (mut room, _dir) = room_at(&door, Duration::from_secs(5));
		let rows = room.readdir(HOSTS_ROOT_INO).expect("a listing");
		let leaf = rows[0].ino;
		assert_eq!(room.badges(leaf), Badges {
			id: Some("n".into()),
			pending: false,
			placeholder: true,
		});
		assert_eq!(
			Room::create(&mut room, HOSTS_ROOT_INO, "x"),
			Err(libc::EROFS)
		);
		assert_eq!(
			Room::mkdir(&mut room, HOSTS_ROOT_INO, "x"),
			Err(libc::EROFS)
		);
		assert_eq!(
			Room::unlink(&mut room, HOSTS_ROOT_INO, "note.txt"),
			Err(libc::EROFS)
		);
		assert_eq!(
			Room::rmdir(&mut room, HOSTS_ROOT_INO, "x"),
			Err(libc::EROFS)
		);
		assert_eq!(
			Room::rename(&mut room, HOSTS_ROOT_INO, "note.txt", HOSTS_ROOT_INO, "b"),
			Err(libc::EROFS)
		);
		assert_eq!(Room::truncate(&mut room, leaf, 0), Err(libc::EROFS));
		assert_eq!(Room::write(&mut room, leaf, 0, b"x"), Err(libc::EROFS));
		assert_eq!(Room::open(&mut room, leaf, true, true), Err(libc::EROFS));
	}
}
