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
//! verbatim from the hosts room. Everything here is **regenerable**, so
//! everything is evictable: listings are cached briefly ([`FRESH`], the
//! hosts TTL pattern) and re-asked, never persisted.
//!
//! lanli is optional. When nobody answers the probe, the rooms just
//! don't appear under `kurji/` — one debug line, no error — and
//! [`ABSENT`] keeps the mount from re-asking a dead door on every
//! `readdir`. The wire is the [`Courier`]'s (D9): an ask the room can't
//! answer from what it holds waits bounded, and a held answer is served
//! stale and refreshed behind. FUSE-agnostic and in the library half
//! like its siblings, with the wire behind [`FacetWire`] so the in-crate
//! tests drive the syscall surface without a node.

use std::{
	collections::HashMap,
	path::PathBuf,
	sync::{Arc, Mutex},
	time::{Duration, Instant},
};

use client::{
	blobs::{BlobCache, CacheError},
	conn::Config,
	facets as wire,
};

use crate::{
	canon::TREE_BIT,
	courier::{Courier, Delivery, Fetch, Landed, Miss, Waiting},
	hosts::{Entry, HOSTS_BIT, Meta},
};

/// The rooms' inode range: bit 61 set (63 is the hosts room's, 62 the
/// tree room's; the chunk room counts upward from 1 — nobody meets
/// anybody).
pub const FACET_BIT: u64 = 1 << 61;

/// How long a listing (and the room probe) keeps answering before lanli
/// is asked again — the hosts room's TTL pattern.
const FRESH: Duration = Duration::from_secs(10);

/// When nobody answered the probe, how long the rooms stay quietly out
/// of sight before asking again — a mount root must list fast even when
/// lanli isn't carried.
const ABSENT: Duration = Duration::from_secs(60);

/// Is this inode the facet rooms' to answer?
pub fn in_room(ino: u64) -> bool {
	ino & FACET_BIT != 0 && ino & (HOSTS_BIT | TREE_BIT) == 0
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

/// What the wire said to one ask.
#[derive(Debug)]
pub enum Ask<T> {
	Answered(T),
	/// Still on its way — ask again (the caller decides whether to wait).
	Wait,
	/// Nobody answered, or the wire is down: the reason.
	Failed(String),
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
}

/// The real wire: lanli's views and kurji's blobs through the courier.
pub struct NodeFacets {
	courier: Courier,
	waiting: Waiting,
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
			courier,
			waiting: Waiting::default(),
		}
	}

	fn ask(&mut self, fetch: Fetch, wait: bool) -> Ask<Landed> {
		let got = if wait {
			self.courier.fetch(&mut self.waiting, fetch)
		} else {
			self.courier.poll(&mut self.waiting, fetch)
		};
		match got {
			Ok(Delivery {
				landed: Ok(landed), ..
			}) => Ask::Answered(landed),
			Ok(Delivery {
				landed: Err(why), ..
			}) => Ask::Failed(why),
			Err(Miss::Wait) => Ask::Wait,
			Err(Miss::Gone) => Ask::Failed("the wire half is gone".into()),
		}
	}
}

impl FacetWire for NodeFacets {
	fn facets(&mut self, wait: bool) -> Ask<Vec<wire::Facet>> {
		match self.ask(Fetch::Facets, wait) {
			Ask::Answered(Landed::Facets(list)) => Ask::Answered(list),
			Ask::Answered(_) => Ask::Failed("the wire answered the wrong thing".into()),
			Ask::Wait => Ask::Wait,
			Ask::Failed(why) => Ask::Failed(why),
		}
	}

	fn view(&mut self, path: &str, wait: bool) -> Ask<Option<wire::View>> {
		match self.ask(Fetch::View(path.into()), wait) {
			Ask::Answered(Landed::View(view)) => Ask::Answered(view),
			Ask::Answered(_) => Ask::Failed("the wire answered the wrong thing".into()),
			Ask::Wait => Ask::Wait,
			Ask::Failed(why) => Ask::Failed(why),
		}
	}

	fn blob(&mut self, hex: &str) -> Ask<Option<Vec<u8>>> {
		match self.ask(Fetch::Blob(hex.into()), true) {
			Ask::Answered(Landed::Blob(bytes)) => Ask::Answered(bytes),
			Ask::Answered(_) => Ask::Failed("the wire answered the wrong thing".into()),
			Ask::Wait => Ask::Wait,
			Ask::Failed(why) => Ask::Failed(why),
		}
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

/// A view's listing: ordered for `readdir`, indexed for `lookup`.
struct Listing {
	rows: Vec<(String, u64)>,
	by_name: HashMap<String, u64>,
	fresh: Instant,
}

pub struct FacetRooms {
	wire: Box<dyn FacetWire>,
	/// Shared with the other rooms: one cache, one quota.
	cache: Arc<Mutex<BlobCache>>,
	/// Session-stable inos per facet path — an open fd survives a refresh.
	ino_of: HashMap<String, u64>,
	known: HashMap<u64, Known>,
	dirs: HashMap<u64, Listing>,
	/// The rooms under `kurji/`: `(name there, ino)`.
	rooms: Vec<(String, u64)>,
	/// When the probe last answered, and how long that answer holds —
	/// [`ABSENT`] after a silence, [`FRESH`] otherwise.
	rooms_fresh: Option<(Instant, Duration)>,
	/// Opened files → where their bytes landed in the cache.
	opened: HashMap<u64, PathBuf>,
	next_ino: u64,
	calls: u64,
}

impl FacetRooms {
	pub fn new(wire: Box<dyn FacetWire>, cache: Arc<Mutex<BlobCache>>) -> Self {
		Self {
			wire,
			cache,
			ino_of: HashMap::new(),
			known: HashMap::new(),
			dirs: HashMap::new(),
			rooms: Vec::new(),
			rooms_fresh: None,
			opened: HashMap::new(),
			next_ino: 1,
			calls: 0,
		}
	}

	/// How many times the wire answered anything (a wait isn't an answer).
	pub fn wire_calls(&self) -> u64 { self.calls }

	/// The media id behind a leaf — the xattr badge.
	pub fn id_of(&self, ino: u64) -> Option<String> {
		self.known.get(&ino).and_then(|k| k.media.clone())
	}

	/// A file whose bytes haven't been faulted in yet.
	pub fn is_placeholder(&self, ino: u64) -> bool {
		self.known.get(&ino).is_some_and(|k| {
			!k.is_dir
				&& !k
					.b3
					.as_deref()
					.is_some_and(|hex| self.cache.lock().unwrap().contains(hex))
		})
	}

	fn alloc_ino(&mut self, path: &str) -> u64 {
		if let Some(ino) = self.ino_of.get(path) {
			return *ino;
		}
		let ino = FACET_BIT | self.next_ino;
		self.next_ino += 1;
		self.ino_of.insert(path.into(), ino);
		ino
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
				self.calls += 1;
				let mut rooms = Vec::new();
				for f in &list {
					let ino = self.alloc_ino(&f.facet);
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
				self.rooms_fresh = Some((Instant::now(), FRESH));
			},
			// Still asking. A cold mount reads that as "no rooms for now" —
			// the root must list fast — and looks again, behind the answer,
			// once this holds; a held answer just stays
			Ask::Wait => {
				if cold {
					self.rooms_fresh = Some((Instant::now(), FRESH));
				}
			},
			Ask::Failed(why) => {
				self.calls += 1;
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
			let ino_c = self.alloc_ino(&child);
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
			let ino_c = self.alloc_ino(&child);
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
		let by_name = rows.iter().map(|(n, i)| (n.clone(), *i)).collect();
		self.dirs.insert(ino, Listing {
			rows,
			by_name,
			fresh: Instant::now(),
		});
	}

	/// The listing behind a dir ino: fresh, or held and refreshed behind
	/// the answer, or — never held — asked for now, bounded.
	fn listing(&mut self, ino: u64) -> Result<&Listing, i32> {
		let held = self.dirs.get(&ino).map(|l| l.fresh.elapsed() < FRESH);
		if held != Some(true) {
			let path = {
				let k = self.known.get(&ino).ok_or(libc::ENOENT)?;
				if !k.is_dir {
					return Err(libc::ENOTDIR);
				}
				k.path.clone()
			};
			let cold = held.is_none();
			match self.wire.view(&path, cold) {
				Ask::Answered(Some(view)) => {
					self.calls += 1;
					self.learn(ino, &path, view);
				},
				Ask::Answered(None) => {
					self.calls += 1;
					self.dirs.remove(&ino);
					return Err(libc::ENOENT);
				},
				Ask::Wait if cold => return Err(libc::EAGAIN),
				Ask::Wait => {},
				Ask::Failed(why) => {
					self.calls += 1;
					if cold {
						return Err(eio(why));
					}
					log::debug!("facets: a refresh didn't land ({why}); serving what's here.");
				},
			}
		}
		self.dirs.get(&ino).ok_or(libc::EIO)
	}

	// ── the syscalls ───────────────────────────────────────────────────

	/// `getattr` — answers what's known; entries exist once a listing or
	/// lookup met them, and the short listing TTL is the freshness story.
	pub fn attr(&mut self, ino: u64) -> Result<Meta, i32> {
		self.meta_of(ino).ok_or(libc::ENOENT)
	}

	/// `lookup`. A held listing answers (yes or no) without the wire.
	pub fn lookup(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		let ino = self
			.listing(parent)?
			.by_name
			.get(name)
			.copied()
			.ok_or(libc::ENOENT)?;
		self.meta_of(ino).ok_or(libc::ENOENT)
	}

	/// `readdir`, whole — the kernel pages through it by offset.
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
		if let Some(path) = self.cache.lock().unwrap().get(&hex) {
			self.opened.insert(ino, path);
			return Ok(());
		}
		let bytes = match self.wire.blob(&hex) {
			Ask::Answered(Some(bytes)) => {
				self.calls += 1;
				bytes
			},
			Ask::Answered(None) => {
				self.calls += 1;
				return Err(libc::ENODATA);
			},
			Ask::Wait => return Err(libc::EAGAIN),
			Ask::Failed(why) => {
				self.calls += 1;
				return Err(eio(why));
			},
		};
		let path = self
			.cache
			.lock()
			.unwrap()
			.put(&hex, &bytes)
			.map_err(|err| match err {
				CacheError::Full => libc::ENOSPC,
				CacheError::Lied | CacheError::Io(_) => {
					log::warn!("facets: couldn't land {hex}: {err}");
					libc::EIO
				},
			})?;
		self.opened.insert(ino, path);
		Ok(())
	}

	/// `read`: offset + size out of the cached payload, faulting back in
	/// once if the cache moved under us — the hosts room's rule.
	pub fn read(&mut self, ino: u64, offset: u64, size: u32) -> Result<Vec<u8>, i32> {
		for retry in [false, true] {
			if !self.opened.contains_key(&ino) {
				self.open(ino, false)?;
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

	/// `release` — the last close; the bytes stay cached.
	pub fn release(&mut self, ino: u64) { self.opened.remove(&ino); }
}

fn read_at(path: &std::path::Path, offset: u64, size: u32) -> std::io::Result<Vec<u8>> {
	use std::io::{Read, Seek};
	let mut file = std::fs::File::open(path)?;
	file.seek(std::io::SeekFrom::Start(offset))?;
	let mut out = Vec::with_capacity(size as usize);
	file.take(size as u64).read_to_end(&mut out)?;
	Ok(out)
}

fn eio(err: String) -> i32 {
	log::warn!("facets: {err}");
	libc::EIO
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
		assert!(!in_room(HOSTS_BIT | 7));
		assert!(!in_room(TREE_BIT | 7));
		assert!(!in_room(HOSTS_BIT | FACET_BIT | 7), "the hosts bit wins");
		assert!(!crate::hosts::in_room(FACET_BIT | 7));
		assert!(!crate::canon::in_room(FACET_BIT | 7));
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
		let ino = r.alloc_ino("date");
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
		r.dirs.get_mut(&ino).unwrap().fresh = Instant::now() - FRESH * 2;
		assert_eq!(r.readdir(ino), Ok(vec![]), "held: served stale");
		std::fs::remove_dir_all(&dir).ok();
	}
}
