//! The facet rooms — lanli's derived views, rendered as read-only
//! directories under `kurji/` (docs/anchor.md M4, "the mount":
//! *organization renders as directories without ever being
//! directories*; moved from the mount root under docs/kurji.md seam 4 —
//! the old facets aren't doors, they're views, and views live where
//! `kurji/` lives).
//!
//! `by-date/` and `by-kind/` (and `dups/`, `by-label/` once lanli holds
//! them) list straight from lanli's facet views over its socket
//! ([`client::facets`], one ask per view); file leaves are placeholders
//! carrying `b3` + size + mtime that fault in through the same shared
//! blob cache on `open()` — the crawler rule and `ENOSPC` inherited
//! verbatim from the hosts room, and so is its read: an explicit read
//! faults the payload in ([`room::read_open`] over [`room::fault_in`]).
//! Only the dock is stricter (`EBADF`), and deliberately so. Everything
//! here is **regenerable**, so everything is evictable: listings are
//! cached briefly ([`room::FRESH`]) and re-asked, never persisted.
//!
//! lanli is optional. When nobody answers the probe, the rooms just
//! don't appear under `kurji/` — one debug line, no error — and
//! [`ABSENT`] keeps the mount from re-asking a dead door on every
//! `readdir`. The wire is the [`Courier`]'s (D9): an ask the room can't
//! answer from what it holds waits bounded, and a held answer is served
//! stale and refreshed behind. The machinery under that is
//! [`crate::room`]'s, shared with the other three rooms (D1) — the mint,
//! the errand desk, the ladder, the fault-in, the errnos. What is left
//! here is what is actually the renderings': that their entries come from
//! lanli's facet paths, and that nothing may be written.
//!
//! FUSE-agnostic and in the library half like its siblings, with the wire
//! behind [`FacetWire`] so the in-crate tests drive the syscall surface
//! without a node.

use std::{
	collections::HashMap,
	sync::{Arc, Mutex},
	time::{Duration, Instant},
};

use client::{blobs::BlobCache, conn::Config, facets as wire};

pub use crate::room::{Entry, FACET_BIT, Meta};
use crate::{
	courier::{Courier, Errands, Fetch, Landed},
	room::{self, Ask, Badges, Listing, Mint, Room},
	world::Action,
};

/// When nobody answered the probe, how long the rooms stay quietly out
/// of sight before asking again — a mount root must list fast even when
/// lanli isn't carried.
const ABSENT: Duration = Duration::from_secs(60);

/// What these rooms call themselves in a log line.
const WHO: &str = "facets";

/// Is this inode the facet rooms' to answer?
pub fn in_room(ino: u64) -> bool {
	matches!(room::route_bit(ino), Some(room::Bit::Facets))
}

/// The name a facet wears under `kurji/`: `date` → `by-date`.
pub fn room_name(facet: &str) -> String {
	match facet {
		"date" => "by-date".into(),
		"kind" => "by-kind".into(),
		"label" => "by-label".into(),
		other => other.into(),
	}
}

/// The wire the rooms ride: lanli's views, kurji's blobs. A trait so the
/// in-crate tests hand the room a fake node. `wait` says whether the
/// caller has nothing to answer with and will hold (bounded) for it, or
/// is refreshing behind an answer it already has.
pub trait FacetWire: Send {
	/// Which facets exist for this user — the room probe.
	fn facets(&mut self, wait: bool) -> Ask<Vec<wire::Facet>>;
	/// One view by facet path (`date/2019/07`). `None` = nothing there.
	fn view(&mut self, path: &str, wait: bool) -> Ask<Option<wire::View>>;
	/// The bytes behind a leaf's full blake3.
	fn blob(&mut self, hex: &str) -> Ask<Option<Vec<u8>>>;

	/// What the last answer actually cost on the wire, and hasn't been
	/// counted yet. One, unless the door paged — or none at all, when the
	/// courier answered out of its own backoff without dialling anybody.
	fn asked(&mut self) -> u64 { 1 }
}

/// The real wire: lanli's views and kurji's blobs through the courier's
/// errand desk.
pub struct NodeFacets {
	errands: Errands,
	/// What the room has already been told about.
	counted: u64,
}

impl NodeFacets {
	/// A wire with a courier of its own — the `it` suite's shape; the mount
	/// shares one: [`Self::with_courier`].
	pub fn new(
		lanli: Config,
		media: Config,
		token: Option<String>,
	) -> std::io::Result<Self> {
		Ok(Self::with_courier(Courier::spawn(
			media,
			Some(lanli),
			token,
		)?))
	}

	pub fn with_courier(courier: Courier) -> Self {
		Self {
			errands: Errands::new(WHO, courier),
			counted: 0,
		}
	}
}

/// One errand's answer, narrowed to the shape the asker wanted. A wire
/// that answers the wrong thing is a wire that failed.
fn one<T>(got: Ask<Landed>, pick: impl FnOnce(Landed) -> Option<T>) -> Ask<T> {
	match got {
		Ask::Answered(landed) => match pick(landed) {
			Some(v) => Ask::Answered(v),
			None => Ask::Failed("the wire answered the wrong thing".into()),
		},
		Ask::Wait => Ask::Wait,
		Ask::Failed(why) => Ask::Failed(why),
	}
}

impl FacetWire for NodeFacets {
	fn facets(&mut self, wait: bool) -> Ask<Vec<wire::Facet>> {
		one(
			self.errands.errand(Fetch::Facets, wait),
			|landed| match landed {
				Landed::Facets(list) => Some(list),
				_ => None,
			},
		)
	}

	fn view(&mut self, path: &str, wait: bool) -> Ask<Option<wire::View>> {
		one(
			self.errands.errand(Fetch::View(path.into()), wait),
			|landed| match landed {
				Landed::View(view) => Some(view),
				_ => None,
			},
		)
	}

	fn blob(&mut self, hex: &str) -> Ask<Option<Vec<u8>>> {
		one(
			self.errands.errand(Fetch::Blob(hex.into()), true),
			|landed| match landed {
				Landed::Blob(bytes) => Some(bytes),
				_ => None,
			},
		)
	}

	fn asked(&mut self) -> u64 {
		let all = self.errands.calls();
		let new = all.saturating_sub(self.counted);
		self.counted = all;
		new
	}
}

/// What the rooms know about one entry. `path` is lanli's facet path
/// (`date/2019/07/lake.jpg`) — the session-stable key inos hang off.
struct Known {
	path: String,
	is_dir: bool,
	size: u64,
	mtime_ns: u64,
	b3: Option<String>,
	/// The media id behind a leaf — the xattr badge.
	media: Option<String>,
}

pub struct FacetRooms {
	wire: Box<dyn FacetWire>,
	/// Shared with the other rooms: one cache, one quota.
	cache: Arc<Mutex<BlobCache>>,
	/// Session-stable inos per facet path — an open fd survives a refresh.
	/// The renderings are several rooms under one bit and have no root of
	/// their own, so the mint counts from 1.
	mint: Mint,
	known: HashMap<u64, Known>,
	dirs: HashMap<u64, Listing>,
	/// The rooms under `kurji/`: `(name there, ino)`.
	rooms: Vec<(String, u64)>,
	/// When the probe last answered, and how long that answer holds —
	/// [`ABSENT`] after a silence, [`room::FRESH`] otherwise.
	rooms_fresh: Option<(Instant, Duration)>,
	/// Opened files, each held open for as long as it is (P5).
	opened: room::Opened,
	calls: u64,
}

impl FacetRooms {
	pub fn new(wire: Box<dyn FacetWire>, cache: Arc<Mutex<BlobCache>>) -> Self {
		Self {
			wire,
			cache,
			mint: Mint::from(room::Bit::Facets, 1),
			known: HashMap::new(),
			dirs: HashMap::new(),
			rooms: Vec::new(),
			rooms_fresh: None,
			opened: room::Opened::new(),
			calls: 0,
		}
	}

	/// How many requests the wire made on this room's behalf.
	pub fn wire_calls(&self) -> u64 { self.calls }

	/// What the last answer cost, folded into the room's count.
	fn counted(&mut self) { self.calls += self.wire.asked(); }

	/// The media id behind a leaf — the xattr badge.
	pub fn id_of(&self, ino: u64) -> Option<String> {
		self.known.get(&ino).and_then(|k| k.media.clone())
	}

	/// A file whose bytes haven't been faulted in yet.
	pub fn is_placeholder(&self, ino: u64) -> bool {
		self.known.get(&ino).is_some_and(|k| {
			!k.is_dir && room::is_placeholder(&self.cache, k.b3.as_deref(), false)
		})
	}

	fn meta_of(&self, ino: u64) -> Option<Meta> {
		self.known.get(&ino).map(|k| Meta {
			ino,
			is_dir: k.is_dir,
			size: k.size,
			mtime_ns: k.mtime_ns,
		})
	}

	/// Asks lanli which rooms exist, when the last answer went stale — a
	/// first probe waits (bounded), a stale one refreshes behind what's
	/// here. A silence isn't an error — the rooms just don't appear.
	fn refresh_rooms(&mut self) {
		if self.rooms_fresh.is_some_and(|(at, ttl)| at.elapsed() < ttl) {
			return;
		}
		let cold = self.rooms_fresh.is_none();
		match self.wire.facets(cold) {
			Ask::Answered(list) => {
				self.counted();
				let mut rooms = Vec::new();
				for f in &list {
					let ino = self.mint.of(&f.facet);
					self.known.insert(ino, Known {
						path: f.facet.clone(),
						is_dir: true,
						size: 0,
						mtime_ns: 0,
						b3: None,
						media: None,
					});
					rooms.push((room_name(&f.facet), ino));
				}
				self.rooms = rooms;
				self.rooms_fresh = Some((Instant::now(), room::freshness()));
			},
			// Still asking. A cold mount reads that as "no rooms for now" —
			// the root must list fast — and looks again, behind the answer,
			// once this holds; a held answer just stays
			Ask::Wait => {
				if cold {
					self.rooms_fresh = Some((Instant::now(), room::freshness()));
				}
			},
			Ask::Failed(why) => {
				self.counted();
				log::debug!("facet rooms: nobody answered ({why}) — the rooms stay out of sight");
				self.rooms = Vec::new();
				self.rooms_fresh = Some((Instant::now(), ABSENT));
			},
		}
	}

	/// The rooms under `kurji/` — empty when lanli isn't there.
	pub fn rooms(&mut self) -> Vec<Entry> {
		self.refresh_rooms();
		self
			.rooms
			.iter()
			.map(|(name, ino)| Entry {
				name: name.clone(),
				ino: *ino,
				is_dir: true,
			})
			.collect()
	}

	/// A lookup under `kurji/`'s own root: is `name` one of the rooms?
	pub fn lookup_room(&mut self, name: &str) -> Option<Meta> {
		self.refresh_rooms();
		let ino = self.rooms.iter().find(|(n, _)| n == name)?.1;
		self.meta_of(ino)
	}

	/// A view lanli just answered, folded in as `ino`'s listing.
	fn learn(&mut self, ino: u64, path: &str, view: wire::View) {
		let mut rows = Vec::new();
		for d in &view.dirs {
			let child = format!("{path}/{}", d.name);
			let ino_c = self.mint.of(&child);
			self.known.insert(ino_c, Known {
				path: child,
				is_dir: true,
				size: 0,
				mtime_ns: 0,
				b3: None,
				media: None,
			});
			rows.push((d.name.clone(), ino_c));
		}
		for f in &view.files {
			let child = format!("{path}/{}", f.name);
			let ino_c = self.mint.of(&child);
			self.known.insert(ino_c, Known {
				path: child,
				is_dir: false,
				size: f.size,
				mtime_ns: f.mtime,
				b3: Some(f.b3.clone()),
				media: (!f.media.is_empty()).then(|| f.media.clone()),
			});
			rows.push((f.name.clone(), ino_c));
		}
		self.dirs.insert(ino, Listing::of(rows));
	}

	/// The listing behind a dir ino, up the shared ladder
	/// ([`room::rung`]): fresh, or held and refreshed behind the answer,
	/// or — never held — asked for now, bounded.
	fn listing(&mut self, ino: u64) -> Result<&Listing, i32> {
		let rung = room::rung(self.dirs.get(&ino).map(|l| l.fresh), room::freshness());
		if rung != room::Rung::Serve {
			let path = {
				let k = self.known.get(&ino).ok_or(libc::ENOENT)?;
				if !k.is_dir {
					return Err(libc::ENOTDIR);
				}
				k.path.clone()
			};
			let cold = rung == room::Rung::Wait;
			match self.wire.view(&path, cold) {
				Ask::Answered(Some(view)) => {
					self.counted();
					self.learn(ino, &path, view);
				},
				Ask::Answered(None) => {
					self.counted();
					self.dirs.remove(&ino);
					return Err(libc::ENOENT);
				},
				Ask::Wait if cold => return Err(libc::EAGAIN),
				Ask::Wait => {},
				Ask::Failed(why) => {
					self.counted();
					if cold {
						return Err(room::eio(WHO, why));
					}
					log::debug!("facets: a refresh didn't land ({why}); serving what's here.");
				},
			}
		}
		self.dirs.get(&ino).ok_or(libc::EIO)
	}

	/// One page of a dir's rows as [`Entry`]s — `want` bounds it, and the
	/// whole listing is just the widest page (P3).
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

	/// `getattr` — answers what's known; entries exist once a listing or
	/// lookup met them, and the short listing TTL is the freshness story.
	pub fn attr(&mut self, ino: u64) -> Result<Meta, i32> {
		self.meta_of(ino).ok_or(libc::ENOENT)
	}

	/// `lookup`. A held listing answers (yes or no) without the wire.
	pub fn lookup(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		let ino = self.listing(parent)?.ino_of(name).ok_or(libc::ENOENT)?;
		self.meta_of(ino).ok_or(libc::ENOENT)
	}

	/// `readdir`, whole — the convenience for a one-shot consumer, which is
	/// what the talebox `it` suite is when it drives these rooms without a
	/// kernel. The kernel's own answer is [`Room::readdir`], a page at a
	/// time; this one is not on its way out.
	pub fn readdir(&mut self, ino: u64) -> Result<Vec<Entry>, i32> {
		self.page(ino, 0, usize::MAX)
	}

	/// `open` — the human gesture that moves bytes, through the shared
	/// blob cache; a hit costs nothing, a miss waits bounded (`EAGAIN`
	/// while the bytes are still coming). Writes are `EROFS` before
	/// anything else: a derived view is nobody's to edit.
	pub fn open(&mut self, ino: u64, write: bool) -> Result<(), i32> {
		if write {
			return Err(libc::EROFS);
		}
		let k = self.known.get(&ino).ok_or(libc::ENOENT)?;
		if k.is_dir {
			return Err(libc::EISDIR);
		}
		let hex = k.b3.clone().ok_or(libc::ENODATA)?;
		let Self {
			cache, wire, calls, ..
		} = self;
		let path = room::fault_in(cache, WHO, &hex, || blob(wire, calls, &hex))?;
		self.opened.insert(ino, path);
		Ok(())
	}

	/// `read`: offset + size out of the cached payload. A read on an
	/// unopened (or evicted-behind-our-back) file faults it back in — a
	/// read is an explicit gesture, the hosts room's rule. Only the dock is
	/// stricter, and on purpose ([`room::no_crawling`]).
	pub fn read(&mut self, ino: u64, offset: u64, size: u32) -> Result<Vec<u8>, i32> {
		// An open handle keeps reading even if the entry went (POSIX); the
		// hash is only what a re-fault would need
		let hex = match (
			self.known.get(&ino).and_then(|k| k.b3.clone()),
			self.opened.contains_key(&ino),
		) {
			(Some(hex), _) => Some(hex),
			(None, true) => None,
			(None, false) => return Err(libc::ENODATA),
		};
		let Self {
			cache,
			wire,
			calls,
			opened,
			..
		} = self;
		room::read_open(opened, ino, offset, size, || match &hex {
			Some(hex) => room::fault_in(cache, WHO, hex, || blob(wire, calls, hex)),
			None => Err(libc::EIO),
		})
	}

	/// `release` — the last close; the bytes stay cached.
	pub fn release(&mut self, ino: u64) { self.opened.remove(&ino); }
}

/// The bytes behind a hash, off the wire — what [`room::fault_in`] asks
/// for on a cache miss. A wait isn't an answer, so it costs nothing.
fn blob(
	wire: &mut Box<dyn FacetWire>,
	calls: &mut u64,
	hex: &str,
) -> Result<Vec<u8>, i32> {
	match wire.blob(hex) {
		Ask::Answered(Some(bytes)) => {
			*calls += wire.asked();
			Ok(bytes)
		},
		Ask::Answered(None) => {
			*calls += wire.asked();
			Err(libc::ENODATA)
		},
		Ask::Wait => Err(libc::EAGAIN),
		Ask::Failed(why) => {
			*calls += wire.asked();
			Err(room::eio(WHO, why))
		},
	}
}

impl Room for FacetRooms {
	fn attr(&mut self, ino: u64) -> Result<Meta, i32> { FacetRooms::attr(self, ino) }

	fn lookup(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		FacetRooms::lookup(self, parent, name)
	}

	fn readdir(&mut self, ino: u64, from: i64) -> Result<Vec<Entry>, i32> {
		self.page(ino, from.max(0) as usize, room::PAGE)
	}

	/// A rendering sells no writing, so `trunc` is nothing to it: a write
	/// open is `EROFS` whatever it asked for.
	fn open(&mut self, ino: u64, write: bool, _trunc: bool) -> Result<(), i32> {
		FacetRooms::open(self, ino, write)
	}

	fn read(&mut self, ino: u64, offset: u64, size: u32) -> Result<Vec<u8>, i32> {
		FacetRooms::read(self, ino, offset, size)
	}

	fn release(&mut self, ino: u64) -> Result<Option<Action>, i32> {
		FacetRooms::release(self, ino);
		Ok(None)
	}

	fn badges(&self, ino: u64) -> Badges {
		Badges {
			id: self.id_of(ino),
			// Nothing of ours is ever on its way home from a rendering
			pending: false,
			placeholder: self.is_placeholder(ino),
		}
	}
}

#[cfg(test)]
mod tests {
	use std::sync::atomic::{AtomicU64, Ordering};

	use super::*;

	/// A fake lanli + blob door: two facets, one dated leaf whose bytes
	/// exist. Counts blob asks so the cache's job is assertable.
	struct FakeNode {
		absent: bool,
		blob_asks: Arc<AtomicU64>,
	}

	const BODY: &[u8] = b"the lake, at noon";

	fn body_hex() -> String { blake3::hash(BODY).to_hex().to_string() }

	impl FacetWire for FakeNode {
		fn facets(&mut self, _wait: bool) -> Ask<Vec<wire::Facet>> {
			if self.absent {
				return Ask::Failed("nobody home".into());
			}
			Ask::Answered(
				serde_json::from_str(
					r#"[{"facet":"date","count":1},{"facet":"kind","count":1},{"facet":"dups","count":1}]"#,
				)
				.unwrap(),
			)
		}

		fn view(&mut self, path: &str, _wait: bool) -> Ask<Option<wire::View>> {
			if self.absent {
				return Ask::Failed("nobody home".into());
			}
			let json = match path {
				"date" => r#"{"dirs":[{"name":"2019","count":1}],"files":[]}"#.to_string(),
				"date/2019" => format!(
					r#"{{"dirs":[],"files":[{{"name":"lake.jpg","b3":"{}","media":"id_a","size":17,"mtime":9}}]}}"#,
					body_hex()
				),
				"kind" => r#"{"dirs":[{"name":"image","count":1}],"files":[]}"#.to_string(),
				_ => return Ask::Answered(None),
			};
			Ask::Answered(Some(serde_json::from_str(&json).unwrap()))
		}

		fn blob(&mut self, hex: &str) -> Ask<Option<Vec<u8>>> {
			self.blob_asks.fetch_add(1, Ordering::Relaxed);
			Ask::Answered((hex == body_hex()).then(|| BODY.to_vec()))
		}
	}

	fn room(absent: bool) -> (FacetRooms, Arc<AtomicU64>, std::path::PathBuf) {
		static NTH: AtomicU64 = AtomicU64::new(0);
		let dir = std::env::temp_dir().join(format!(
			"dacru_facets_{}_{}",
			std::process::id(),
			NTH.fetch_add(1, Ordering::Relaxed)
		));
		let cache = Arc::new(Mutex::new(
			BlobCache::open(&dir, 1024 * 1024).expect("a scratch cache"),
		));
		let asks = Arc::new(AtomicU64::new(0));
		let wire = FakeNode {
			absent,
			blob_asks: asks.clone(),
		};
		(FacetRooms::new(Box::new(wire), cache), asks, dir)
	}

	#[test]
	fn the_rooms_never_share_an_inode() {
		assert!(in_room(FACET_BIT | 7));
		assert!(!in_room(room::HOSTS_BIT | 7));
		assert!(!in_room(room::TREE_BIT | 7));
		assert!(
			!in_room(room::HOSTS_BIT | FACET_BIT | 7),
			"the hosts bit wins"
		);
		assert!(!crate::hosts::in_room(FACET_BIT | 7));
		assert!(!crate::canon::in_room(FACET_BIT | 7));
		// The dock's bit is its own too — the mask here used to say nothing
		// about it, and route_bit is now the one place that decides
		assert!(!in_room(room::KURJI_BIT | 7));
	}

	#[test]
	fn facet_names_wear_their_room_names() {
		assert_eq!(room_name("date"), "by-date");
		assert_eq!(room_name("kind"), "by-kind");
		assert_eq!(room_name("label"), "by-label");
		assert_eq!(room_name("dups"), "dups");
	}

	#[test]
	fn the_rooms_render_and_a_leaf_walks_down() {
		let (mut r, _, dir) = room(false);
		let rooms = r.rooms();
		assert_eq!(
			rooms.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
			vec!["by-date", "by-kind", "dups"]
		);
		assert!(rooms.iter().all(|e| e.is_dir && in_room(e.ino)));

		// Walk: by-date → 2019 → lake.jpg, sizes and mtimes carried
		let date = r.lookup_room("by-date").unwrap();
		let year = r.lookup(date.ino, "2019").unwrap();
		assert!(year.is_dir);
		let leaf = r.lookup(year.ino, "lake.jpg").unwrap();
		assert!(!leaf.is_dir);
		assert_eq!((leaf.size, leaf.mtime_ns), (17, 9));
		assert!(r.is_placeholder(leaf.ino), "no bytes moved yet");
		assert_eq!(r.id_of(leaf.ino).as_deref(), Some("id_a"));
		// The badges the mount hangs on a leaf, through the trait
		assert_eq!(Room::badges(&r, leaf.ino), Badges {
			id: Some("id_a".into()),
			pending: false,
			placeholder: true,
		});
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn open_faults_in_once_and_the_cache_answers_after() {
		let (mut r, asks, dir) = room(false);
		let date = r.lookup_room("by-date").unwrap();
		let year = r.lookup(date.ino, "2019").unwrap();
		let leaf = r.lookup(year.ino, "lake.jpg").unwrap();
		r.open(leaf.ino, false).unwrap();
		assert_eq!(r.read(leaf.ino, 0, 64).unwrap(), BODY);
		r.release(leaf.ino);
		assert!(!r.is_placeholder(leaf.ino), "the bytes are here now");
		// A second open is a cache hit — the wire stays quiet
		r.open(leaf.ino, false).unwrap();
		assert_eq!(asks.load(Ordering::Relaxed), 1);
		// And a write can't happen: derived views are nobody's to edit
		assert_eq!(r.open(leaf.ino, true), Err(libc::EROFS));
		std::fs::remove_dir_all(&dir).ok();
	}

	/// Every write verb the trait carries is `EROFS` here: a rendering is
	/// a query wearing a directory, and nothing in it is anybody's to edit.
	#[test]
	fn a_rendering_refuses_every_write() {
		let (mut r, _, dir) = room(false);
		let date = r.lookup_room("by-date").unwrap();
		assert_eq!(Room::create(&mut r, date.ino, "x"), Err(libc::EROFS));
		assert_eq!(Room::mkdir(&mut r, date.ino, "x"), Err(libc::EROFS));
		assert_eq!(Room::unlink(&mut r, date.ino, "2019"), Err(libc::EROFS));
		assert_eq!(Room::rmdir(&mut r, date.ino, "2019"), Err(libc::EROFS));
		assert_eq!(
			Room::rename(&mut r, date.ino, "2019", date.ino, "2020"),
			Err(libc::EROFS)
		);
		assert_eq!(Room::truncate(&mut r, date.ino, 0), Err(libc::EROFS));
		assert_eq!(Room::write(&mut r, date.ino, 0, b"x"), Err(libc::EROFS));
		std::fs::remove_dir_all(&dir).ok();
	}

	/// The trait `fs.rs` will dispatch through answers a *page*, not the
	/// whole listing (P3).
	#[test]
	fn the_trait_answers_one_page_at_a_time() {
		let (mut r, _, dir) = room(false);
		let date = r.lookup_room("by-date").unwrap();
		// One dir, one row: the page is the listing, and past it is the end
		let first = Room::readdir(&mut r, date.ino, 0).expect("a page");
		assert_eq!(first.len(), 1);
		assert_eq!(first[0].name, "2019");
		assert!(Room::readdir(&mut r, date.ino, 1).unwrap().is_empty());
		assert!(Room::readdir(&mut r, date.ino, 99).unwrap().is_empty());
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn an_absent_lanli_means_no_rooms_and_no_error() {
		let (mut r, _, dir) = room(true);
		assert!(r.rooms().is_empty());
		assert!(r.lookup_room("by-date").is_none());
		// The silence is cached — the next readdir doesn't re-ask
		let calls = r.wire_calls();
		assert!(r.rooms().is_empty());
		assert_eq!(r.wire_calls(), calls);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// A wire still asking (lanli slow, or stalled): a cold probe shows no
	/// rooms yet and no error, and a held listing keeps answering.
	struct SlowNode;
	impl FacetWire for SlowNode {
		fn facets(&mut self, _wait: bool) -> Ask<Vec<wire::Facet>> { Ask::Wait }
		fn view(&mut self, _path: &str, _wait: bool) -> Ask<Option<wire::View>> { Ask::Wait }
		fn blob(&mut self, _hex: &str) -> Ask<Option<Vec<u8>>> { Ask::Wait }
	}

	#[test]
	fn a_wire_still_asking_is_no_rooms_yet_and_eagain_on_a_cold_leaf() {
		let dir =
			std::env::temp_dir().join(format!("dacru_facets_slow_{}", std::process::id()));
		let cache = Arc::new(Mutex::new(
			BlobCache::open(&dir, 1024 * 1024).expect("a scratch cache"),
		));
		let mut r = FacetRooms::new(Box::new(SlowNode), cache);
		assert!(r.rooms().is_empty(), "not yet — and not an error");
		assert_eq!(r.wire_calls(), 0, "a wait isn't an answer");
		// A dir the room never held answers EAGAIN; one it holds keeps
		// answering while the refresh is on its way
		let ino = r.mint.of("date");
		r.known.insert(ino, Known {
			path: "date".into(),
			is_dir: true,
			size: 0,
			mtime_ns: 0,
			b3: None,
			media: None,
		});
		assert_eq!(r.readdir(ino), Err(libc::EAGAIN));
		r.learn(ino, "date", wire::View::default());
		r.dirs.get_mut(&ino).unwrap().fresh = room::soft_stale(room::FRESH);
		assert_eq!(r.readdir(ino), Ok(vec![]), "held: served stale");
		std::fs::remove_dir_all(&dir).ok();
	}
}
