//! The client blob cache (docs/dacru.md §media room, docs/anchor.md M2):
//! a content-addressed local store the mount faults payloads into on
//! `open()`, keyed by full blake3 in the same fanout shape the node's own
//! store uses (`ab/cd/<64hex>`). `client`'s to grow, not dacru's — the app
//! wants it for offline media too.
//!
//! The two inherited rules live here:
//!
//! - **Verify-on-land.** Bytes that don't hash to their address never
//!   land ([`CacheError::Lied`]) — what's stored under a name is what the
//!   name says.
//! - **Quota pressure refuses visibly.** The cache is size-bounded;
//!   landing evicts the least-recently-used unpinned blobs, and when
//!   nothing evictable remains the caller gets [`CacheError::Full`] — the
//!   mount turns that into `ENOSPC`, the error every program already
//!   handles. Pinned content is never evicted — the promise the mount's
//!   `dacru pin` makes. Pins survive a restart: the pinned addresses are
//!   written to a `pins` sidecar beside the fanout (one line each) and
//!   [`BlobCache::open`] reads them back, so a blob the person told the
//!   mount to keep is still kept the next morning.
//!
//! And the rule those two only keep together: **the dir is the truth, not
//! this process's memory of it.** One data dir can have two caches open at
//! once — `dacru pin` opens its own over the live mount's (R4) — so the
//! sidecar is the shared record of what is pinned, read again before
//! anything is ever deleted, and never rewritten from one instance's idea
//! of the whole set. Same for the bytes: an eviction pass re-scans, so two
//! instances can't each spend the whole quota and leave the dir at twice
//! its bound.

use std::{
	collections::{BTreeSet, HashMap},
	fs,
	io::{self, Write},
	path::{Path, PathBuf},
	sync::Mutex,
};

/// A comfortable default for a laptop's read cache: 1 GiB.
pub const DEFAULT_QUOTA: u64 = 1024 * 1024 * 1024;

/// The pinned addresses, one 64-hex line each, beside the fanout dirs. Not
/// a fanout itself, so the scan skips it (it isn't a directory).
const PINS_FILE: &str = "pins";

#[derive(Debug)]
pub enum CacheError {
	/// The quota is spent and nothing evictable is left — `ENOSPC`.
	Full,
	/// The bytes don't hash to the address — nothing landed.
	Lied,
	Io(io::Error),
}
impl std::fmt::Display for CacheError {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		match self {
			Self::Full => write!(f, "The cache is full."),
			Self::Lied => write!(f, "The bytes don't match their address."),
			Self::Io(err) => write!(f, "Couldn't touch the cache: {err}"),
		}
	}
}
impl From<io::Error> for CacheError {
	fn from(err: io::Error) -> Self { Self::Io(err) }
}

#[derive(Debug, Clone, Copy)]
struct Slot {
	size: u64,
	/// Logical last-use tick — LRU without clock reads.
	last: u64,
	pinned: bool,
}

#[derive(Debug)]
pub struct BlobCache {
	dir: PathBuf,
	quota: u64,
	used: u64,
	/// Room made for payloads that are being written right now — spent
	/// against the quota until they land or are given up on.
	promised: u64,
	slots: HashMap<String, Slot>,
	tick: u64,
}

/// A place made in the cache for bytes that haven't hit the disk yet.
///
/// A landing is bookkeeping, then a file write, then more bookkeeping, and
/// only the middle part is slow. This is what the two halves hand each
/// other so the write can happen with the cache unlocked
/// ([`BlobCache::land`]): the address is settled, the room is made and
/// charged, and nothing is on the disk yet.
///
/// Whoever holds one owes the cache an answer — [`BlobCache::commit`] or
/// [`BlobCache::abandon`] — because the room it made is spent against the
/// quota until then. [`BlobCache::land`] and [`BlobCache::put`] are the
/// doors that can't forget.
#[derive(Debug)]
#[must_use = "a reservation holds room in the quota until it is committed or abandoned"]
pub struct Reserved {
	hex: String,
	size: u64,
	path: PathBuf,
	part: PathBuf,
}

impl Reserved {
	/// Where the payload lands before it has its real name.
	pub fn part(&self) -> &Path { &self.part }

	/// Where it will live once it does.
	pub fn path(&self) -> &Path { &self.path }

	/// The write itself — the half that wants no lock held.
	pub fn write(&self, bytes: &[u8]) -> io::Result<()> {
		if let Some(dir) = self.part.parent() {
			fs::create_dir_all(dir)?;
		}
		fs::write(&self.part, bytes)
	}
}

/// What [`BlobCache::reserve`] found.
#[derive(Debug)]
pub enum Spot {
	/// Already here — nothing to write, and the path is its home.
	Have(PathBuf),
	/// Room made for it.
	Room(Reserved),
}

/// `ab/cd/<hex>` under the cache dir — the node's own fanout shape.
fn fanout(dir: &Path, hex: &str) -> PathBuf {
	dir.join(&hex[0..2]).join(&hex[2..4]).join(hex)
}

/// The canonical lowercase-hex spelling, or `None` for anything that
/// isn't a blake3 address — nothing else may touch the filesystem.
fn address(hex: &str) -> Option<String> {
	blake3::Hash::from_hex(hex)
		.ok()
		.map(|h| h.to_hex().to_string())
}

/// Everything the fanout holds right now: `(address, bytes, mtime secs)`,
/// oldest first — so last-use order survives a restart roughly in shape,
/// and so a second instance's landings are visible to this one at all.
/// Anything not named like an address is not a blob and is not counted.
fn scan(dir: &Path) -> io::Result<Vec<(String, u64, u64)>> {
	let mut found: Vec<(String, u64, u64)> = Vec::new();
	for l1 in fs::read_dir(dir)?.flatten() {
		if !l1.path().is_dir() {
			continue;
		}
		for l2 in fs::read_dir(l1.path())?.flatten() {
			if !l2.path().is_dir() {
				continue;
			}
			for f in fs::read_dir(l2.path())?.flatten() {
				let name = f.file_name().to_string_lossy().into_owned();
				if address(&name).as_deref() != Some(name.as_str()) {
					continue;
				}
				let Ok(meta) = f.metadata() else { continue };
				let mtime = meta
					.modified()
					.ok()
					.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
					.map(|d| d.as_secs())
					.unwrap_or(0);
				found.push((name, meta.len(), mtime));
			}
		}
	}
	found.sort_by_key(|(_, _, mtime)| *mtime);
	Ok(found)
}

impl BlobCache {
	/// Opens (and scans) the cache at `dir`, creating it if it's new.
	/// Last-use order is seeded from file mtimes, so LRU survives a
	/// restart roughly in shape.
	pub fn open(dir: impl Into<PathBuf>, quota: u64) -> io::Result<Self> {
		let dir = dir.into();
		fs::create_dir_all(&dir)?;
		let found = scan(&dir)?;
		let used = found.iter().map(|(_, size, _)| size).sum();
		let tick = found.len() as u64;
		// What the person told the mount to keep, last time it ran
		let pinned = read_pins(&dir);
		let slots = found
			.into_iter()
			.enumerate()
			.map(|(i, (hex, size, _))| {
				let pinned = pinned.contains(&hex);
				(hex, Slot {
					size,
					last: i as u64,
					pinned,
				})
			})
			.collect();
		Ok(Self {
			dir,
			quota,
			used,
			promised: 0,
			slots,
			tick,
		})
	}

	pub fn quota(&self) -> u64 { self.quota }
	/// Bytes on hand.
	pub fn used(&self) -> u64 { self.used }
	pub fn len(&self) -> usize { self.slots.len() }
	pub fn is_empty(&self) -> bool { self.slots.is_empty() }

	pub fn contains(&self, hex: &str) -> bool {
		address(hex).is_some_and(|hex| self.slots.contains_key(&hex))
	}

	/// The blob's home, if it's here — and a touch, so having been read
	/// recently is what LRU means.
	pub fn get(&mut self, hex: &str) -> Option<PathBuf> {
		let hex = address(hex)?;
		let slot = self.slots.get_mut(&hex)?;
		self.tick += 1;
		slot.last = self.tick;
		let path = fanout(&self.dir, &hex);
		if !path.exists() {
			// Someone swept the dir under us: drop the slot, tell the truth
			let gone = self.slots.remove(&hex).map(|s| s.size).unwrap_or(0);
			self.used = self.used.saturating_sub(gone);
			return None;
		}
		Some(path)
	}

	/// Lands `bytes` as `hex`: verified, evicting LRU unpinned blobs to
	/// fit, refusing visibly when the quota can't hold it. Idempotent —
	/// content already here is a touch, not a write.
	///
	/// For a cache behind a lock, [`BlobCache::land`] is this same landing
	/// with the bytes written outside it.
	pub fn put(&mut self, hex: &str, bytes: &[u8]) -> Result<PathBuf, CacheError> {
		match self.reserve(hex, bytes)? {
			Spot::Have(path) => Ok(path),
			Spot::Room(spot) => match spot.write(bytes) {
				Ok(()) => self.commit(spot),
				Err(err) => {
					self.abandon(spot);
					Err(err.into())
				},
			},
		}
	}

	/// [`Self::put`] with the lock let go of while the payload hits the
	/// disk.
	///
	/// A file write is the slowest thing this module does, and the cache is
	/// shared: the mount's rooms all hold one, and every `contains` behind
	/// it — every `is_placeholder` a listing asks — used to queue behind
	/// whatever was being faulted in (P5). What has to be under the lock is
	/// the bookkeeping either side of the write, and that is all that is.
	///
	/// The room made for the bytes is charged against the quota while they
	/// are in the air, so two landings at once can't each believe the last
	/// of it is theirs; what they can do is both fetch the same payload,
	/// because a blob on its way is not one the cache holds yet. That trade
	/// is the point: a wasted fetch costs one request, a held lock costs
	/// every listing in the mount.
	pub fn land(
		cache: &Mutex<Self>,
		hex: &str,
		bytes: &[u8],
	) -> Result<PathBuf, CacheError> {
		let spot = match cache.lock().unwrap().reserve(hex, bytes)? {
			Spot::Have(path) => return Ok(path),
			Spot::Room(spot) => spot,
		};
		match spot.write(bytes) {
			Ok(()) => cache.lock().unwrap().commit(spot),
			Err(err) => {
				cache.lock().unwrap().abandon(spot);
				Err(err.into())
			},
		}
	}

	/// The half of a landing that happens before the bytes: the address is
	/// checked, the payload is verified against it, and room is made — by
	/// eviction if the quota needs it. `Have` means it is already here and
	/// there is nothing to write.
	pub fn reserve(&mut self, hex: &str, bytes: &[u8]) -> Result<Spot, CacheError> {
		let hex = address(hex).ok_or(CacheError::Lied)?;
		if let Some(path) = self.get(&hex) {
			return Ok(Spot::Have(path));
		}
		if blake3::hash(bytes).to_hex().to_string() != hex {
			return Err(CacheError::Lied);
		}
		let size = bytes.len() as u64;
		if size > self.quota {
			return Err(CacheError::Full);
		}
		if self.spoken_for() + size > self.quota {
			// About to delete somebody's bytes: look at the dir first, so we
			// can't evict what another instance just pinned, and can't spend a
			// quota it is already spending (R4)
			self.resync();
			// It may have landed there while we weren't looking, and it may
			// now fit without evicting anything at all
			if let Some(path) = self.get(&hex) {
				return Ok(Spot::Have(path));
			}
			while self.spoken_for() + size > self.quota {
				if !self.evict_one() {
					return Err(CacheError::Full);
				}
			}
		}
		self.promised += size;
		let path = fanout(&self.dir, &hex);
		let part = path.with_extension("part");
		Ok(Spot::Room(Reserved {
			hex,
			size,
			path,
			part,
		}))
	}

	/// The bytes are on the disk under their `.part` name: give them their
	/// real one, and take the slot.
	pub fn commit(&mut self, spot: Reserved) -> Result<PathBuf, CacheError> {
		let Reserved {
			hex,
			size,
			path,
			part,
		} = spot;
		self.promised = self.promised.saturating_sub(size);
		// A crash never leaves half a blob under a final name
		fs::rename(&part, &path)?;
		self.tick += 1;
		// Nothing here was pinned: a blob already on the disk was answered
		// by `reserve`, and one that is only in the sidecar has no slot to
		// pin
		let was = self.slots.insert(hex, Slot {
			size,
			last: self.tick,
			pinned: false,
		});
		// Twice-counted bytes are how a cache comes to believe it is fuller
		// than the disk is: replacing a slot replaces its weight, it never
		// adds to it
		self.used = self.used.saturating_sub(was.map_or(0, |s| s.size)) + size;
		Ok(path)
	}

	/// The bytes never made it: the room goes back, and the half-written
	/// file with it.
	pub fn abandon(&mut self, spot: Reserved) {
		self.promised = self.promised.saturating_sub(spot.size);
		fs::remove_file(&spot.part).ok();
	}

	/// Bytes on hand plus bytes on their way — what the quota is really
	/// spent against while a landing is in flight.
	fn spoken_for(&self) -> u64 { self.used + self.promised }

	/// **Re-reads the dir**: what is on it, what is pinned. The shared
	/// record wins over this process's memory of it — a blob another
	/// instance pinned is pinned here too, a blob it evicted stops counting
	/// against our quota, and one it landed starts counting.
	///
	/// Called before any eviction pass, which is the only moment it matters
	/// and the only moment worth the scan (a full cache faulting steadily
	/// pays one dir walk per fault; deleting a pinned blob costs more).
	/// Last-use order is ours to keep: a slot we already know keeps the tick
	/// it earned, and a blob this process has never read is colder than one
	/// it has, which is exactly what LRU means from here.
	fn resync(&mut self) {
		let Ok(found) = scan(&self.dir) else {
			return;
		};
		let pinned = read_pins(&self.dir);
		// Strangers first, in the scan's oldest-mtime-first order (`None`
		// sorts under `Some`, and the sort is stable), then the ones we know
		// in the order they earned. Re-numbered after, so the ticks say the
		// same thing they said before with the strangers folded in.
		let mut order: Vec<(String, u64, Option<u64>)> = found
			.into_iter()
			.map(|(hex, size, _)| {
				let last = self.slots.get(&hex).map(|s| s.last);
				(hex, size, last)
			})
			.collect();
		order.sort_by(|a, b| a.2.cmp(&b.2));
		self.used = order.iter().map(|(_, size, _)| size).sum();
		self.tick = order.len() as u64;
		self.slots = order
			.into_iter()
			.enumerate()
			.map(|(i, (hex, size, _))| {
				let pinned = pinned.contains(&hex);
				(hex, Slot {
					size,
					last: i as u64,
					pinned,
				})
			})
			.collect();
	}

	/// Drops the least-recently-used unpinned blob. `false` when nothing
	/// evictable is left.
	fn evict_one(&mut self) -> bool {
		let Some(hex) = self
			.slots
			.iter()
			.filter(|(_, s)| !s.pinned)
			.min_by_key(|(_, s)| s.last)
			.map(|(hex, _)| hex.clone())
		else {
			return false;
		};
		fs::remove_file(fanout(&self.dir, &hex)).ok();
		if let Some(slot) = self.slots.remove(&hex) {
			self.used = self.used.saturating_sub(slot.size);
		}
		true
	}

	/// Marks a blob never-evict (the `dacru pin` promise), across restarts
	/// and across instances. `false` when it isn't here to pin.
	pub fn pin(&mut self, hex: &str) -> bool { self.set_pin(hex, true) }
	pub fn unpin(&mut self, hex: &str) -> bool { self.set_pin(hex, false) }
	fn set_pin(&mut self, hex: &str, pinned: bool) -> bool {
		let Some(hex) = address(hex) else {
			return false;
		};
		if !self.slots.contains_key(&hex) {
			// It may be there and simply not ours: the mount faulted it in
			// after this cache opened, and `dacru pin` shouldn't answer "it
			// isn't here" about a blob that is (R4)
			self.resync();
		}
		let Some(slot) = self.slots.get_mut(&hex) else {
			return false;
		};
		slot.pinned = pinned;
		// The bit is only a promise if it outlives the process — and it is
		// written even when we already believed it, because "we already
		// believed it" says nothing about what the sidecar holds
		self.persist_pins(&hex, pinned);
		true
	}

	/// Records this one change in the `pins` sidecar: read what is pinned,
	/// add or drop this address, write the set back whole
	/// (`write_whole_with`), so a crash never leaves a half-written promise.
	///
	/// One address at a time, never the whole set from memory: the sidecar is
	/// shared with whatever other instance has this dir open, and rewriting
	/// it from our slots alone would silently forget a blob that instance
	/// pinned (R4). A best effort in the other direction too — a write the
	/// disk refuses means the pin is honoured until the next eviction pass
	/// reads the sidecar back, and not after.
	fn persist_pins(&self, hex: &str, pinned: bool) {
		let mut set: BTreeSet<String> = read_pins(&self.dir).into_iter().collect();
		if pinned {
			set.insert(hex.to_owned());
		} else {
			set.remove(hex);
		}
		let path = self.dir.join(PINS_FILE);
		if set.is_empty() {
			fs::remove_file(&path).ok();
			return;
		}
		let mut body = set.into_iter().collect::<Vec<_>>().join("\n");
		body.push('\n');
		write_whole_with(&path, |file| file.write_all(body.as_bytes())).ok();
	}
}

/// Writes `path` whole, the way the device key is written
/// (`secret.rs::write_restricted_with`, minus the owner-only mode a list of
/// hashes doesn't need): filled into a `.part` beside it, fsynced, renamed
/// over the old file, the directory fsynced after — so a crash leaves the
/// old file or the new one, never a torn line. A fill that fails leaves
/// nothing behind.
fn write_whole_with(
	path: &Path,
	fill: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
	let part = path.with_extension("part");
	let filled = fs::File::create(&part).and_then(|mut file| {
		fill(&mut file)?;
		file.sync_all()
	});
	if let Err(err) = filled {
		fs::remove_file(&part).ok();
		return Err(err);
	}
	fs::rename(&part, path)?;
	if let Some(dir) = path.parent()
		&& let Ok(dir) = fs::File::open(dir)
	{
		dir.sync_all().ok();
	}
	Ok(())
}

/// The pinned addresses the last run wrote — only well-formed ones, so a
/// mangled line can never point the cache at a path that isn't a blob.
fn read_pins(dir: &Path) -> std::collections::HashSet<String> {
	fs::read_to_string(dir.join(PINS_FILE))
		.into_iter()
		.flat_map(|body| {
			body
				.lines()
				.filter_map(|line| address(line.trim()))
				.collect::<Vec<_>>()
		})
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::test_env::TmpDir;

	fn hex_of(bytes: &[u8]) -> String { blake3::hash(bytes).to_hex().to_string() }

	#[test]
	fn lands_verified_and_reads_back() {
		let tmp = TmpDir::new("blobs", "land");
		let mut cache = BlobCache::open(tmp.join("cache"), 1024).unwrap();
		let data = b"cached bytes";
		let hex = hex_of(data);

		assert!(cache.get(&hex).is_none(), "not there yet");
		let path = cache.put(&hex, data).unwrap();
		assert!(path.ends_with(format!("{}/{}/{hex}", &hex[..2], &hex[2..4])));
		assert_eq!(fs::read(&path).unwrap(), data);
		assert_eq!(cache.used(), data.len() as u64);
		assert_eq!(cache.get(&hex), Some(path.clone()));
		// Idempotent: a second land is a touch, not a rewrite
		assert_eq!(cache.put(&hex, data).unwrap(), path);
		assert_eq!(cache.len(), 1);
	}

	#[test]
	fn a_lie_never_lands() {
		let tmp = TmpDir::new("blobs", "lie");
		let mut cache = BlobCache::open(tmp.join("cache"), 1024).unwrap();
		let promised = hex_of(b"what was promised");
		assert!(matches!(
			cache.put(&promised, b"what actually arrived"),
			Err(CacheError::Lied)
		));
		assert!(!cache.contains(&promised));
		assert_eq!(cache.used(), 0);
		// …and neither does a name that isn't an address
		assert!(matches!(
			cache.put("../escape", b"x"),
			Err(CacheError::Lied)
		));
	}

	#[test]
	fn the_bound_evicts_least_recently_used_first() {
		let tmp = TmpDir::new("blobs", "lru");
		// Room for exactly two 4-byte blobs
		let mut cache = BlobCache::open(tmp.join("cache"), 8).unwrap();
		let (a, b, c) = (b"aaaa", b"bbbb", b"cccc");
		cache.put(&hex_of(a), a).unwrap();
		cache.put(&hex_of(b), b).unwrap();
		// Touch a: b becomes the coldest
		cache.get(&hex_of(a)).unwrap();
		cache.put(&hex_of(c), c).unwrap();
		assert!(cache.contains(&hex_of(a)), "recently read survives");
		assert!(!cache.contains(&hex_of(b)), "the coldest went");
		assert!(cache.contains(&hex_of(c)));
		assert_eq!(cache.used(), 8);
	}

	#[test]
	fn pinned_survives_and_full_refuses() {
		let tmp = TmpDir::new("blobs", "pin");
		let mut cache = BlobCache::open(tmp.join("cache"), 8).unwrap();
		let (a, b) = (b"aaaa", b"bbbb");
		cache.put(&hex_of(a), a).unwrap();
		cache.put(&hex_of(b), b).unwrap();
		assert!(cache.pin(&hex_of(a)));
		assert!(cache.pin(&hex_of(b)));
		// Nothing evictable: the quota refuses visibly
		assert!(matches!(
			cache.put(&hex_of(b"cccc"), b"cccc"),
			Err(CacheError::Full)
		));
		assert!(cache.contains(&hex_of(a)) && cache.contains(&hex_of(b)));
		// Unpin one and the same land goes through
		assert!(cache.unpin(&hex_of(b)));
		cache.put(&hex_of(b"cccc"), b"cccc").unwrap();
		assert!(cache.contains(&hex_of(a)), "the pin held");
		assert!(!cache.contains(&hex_of(b)));
	}

	#[test]
	fn a_blob_bigger_than_the_quota_is_refused_outright() {
		let tmp = TmpDir::new("blobs", "big");
		let mut cache = BlobCache::open(tmp.join("cache"), 8).unwrap();
		cache.put(&hex_of(b"aaaa"), b"aaaa").unwrap();
		let big = b"nine bytes!!";
		assert!(matches!(
			cache.put(&hex_of(big), big),
			Err(CacheError::Full)
		));
		assert!(
			cache.contains(&hex_of(b"aaaa")),
			"an impossible land evicts nothing"
		);
	}

	#[test]
	fn reopening_scans_whats_there() {
		let tmp = TmpDir::new("blobs", "reopen");
		let data = b"survives a restart";
		let hex = hex_of(data);
		{
			let mut cache = BlobCache::open(tmp.join("cache"), 1024).unwrap();
			cache.put(&hex, data).unwrap();
		}
		let mut cache = BlobCache::open(tmp.join("cache"), 1024).unwrap();
		assert_eq!(cache.len(), 1);
		assert_eq!(cache.used(), data.len() as u64);
		let path = cache.get(&hex).expect("scanned back in");
		assert_eq!(fs::read(path).unwrap(), data);
	}

	/// CLIENT-5: a pin is a promise the cache keeps across a restart — the
	/// module says pinned content is never evicted, and a mount that comes
	/// back up must still know what it promised.
	#[test]
	fn a_pin_outlives_a_restart() {
		let tmp = TmpDir::new("blobs", "pin_restart");
		let dir = tmp.join("cache");
		let (a, b, c) = (b"aaaa", b"bbbb", b"cccc");
		{
			let mut cache = BlobCache::open(&dir, 8).unwrap();
			let a_path = cache.put(&hex_of(a), a).unwrap();
			cache.put(&hex_of(b), b).unwrap();
			assert!(cache.pin(&hex_of(a)));
			// The pinned one is the coldest on disk too: only the pin can
			// save it from the next land
			let earlier = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
			fs::File::options()
				.write(true)
				.open(&a_path)
				.unwrap()
				.set_modified(earlier)
				.unwrap();
		}
		let mut cache = BlobCache::open(&dir, 8).unwrap();
		cache.put(&hex_of(c), c).unwrap();
		assert!(
			cache.contains(&hex_of(a)),
			"the pin held across the restart"
		);
		assert!(!cache.contains(&hex_of(b)), "the unpinned one went instead");
		// An unpin is remembered the same way
		assert!(cache.unpin(&hex_of(a)));
		drop(cache);
		let mut cache = BlobCache::open(&dir, 8).unwrap();
		let (d, e) = (b"dddd", b"eeee");
		cache.put(&hex_of(d), d).unwrap();
		cache.put(&hex_of(e), e).unwrap();
		assert!(
			!cache.contains(&hex_of(a)),
			"unpinned, it's evictable again"
		);
	}

	/// Every blob byte the dir is actually holding, whoever put it there.
	fn bytes_in(dir: &Path) -> u64 {
		scan(dir).unwrap().iter().map(|(_, size, _)| size).sum()
	}

	/// **R4**: `dacru pin` opens a second cache over the live mount's dir, so
	/// a pin made there lives in *that* process's memory and the sidecar is
	/// the only thing the mount can see. The mount must not evict what the
	/// person just told it to keep — which is the whole promise `pin` makes.
	#[test]
	fn a_pin_another_instance_just_made_is_honoured() {
		let tmp = TmpDir::new("blobs", "pin_race");
		let dir = tmp.join("cache");
		let (a, b, c) = (b"aaaa", b"bbbb", b"cccc");
		// The mount, with both blobs faulted in and no pins to its name
		let mut mount = BlobCache::open(&dir, 8).unwrap();
		mount.put(&hex_of(a), a).unwrap();
		mount.put(&hex_of(b), b).unwrap();
		// `dacru pin`: its own cache over the same dir, pinning one
		let mut cli = BlobCache::open(&dir, 8).unwrap();
		assert!(cli.pin(&hex_of(a)));
		// …and now the mount, which never heard about it, needs room
		mount.put(&hex_of(c), c).unwrap();
		assert!(
			mount.contains(&hex_of(a)),
			"the pin the other instance made held"
		);
		assert!(
			fanout(&dir, &hex_of(a)).exists(),
			"…and the bytes are there"
		);
		assert!(!mount.contains(&hex_of(b)), "the unpinned one went instead");
		// And the CLI's unpin travels the same way back
		assert!(cli.unpin(&hex_of(a)));
		let mut mount = BlobCache::open(&dir, 8).unwrap();
		mount.put(&hex_of(b"dddd"), b"dddd").unwrap();
		mount.put(&hex_of(b"eeee"), b"eeee").unwrap();
		assert!(
			!mount.contains(&hex_of(a)),
			"unpinned over there, evictable over here"
		);
	}

	/// The same disagreement the other way round: `dacru pin` names a blob
	/// the *mount* faulted in after the CLI's cache opened. It is on the
	/// disk, so "it isn't in your cache yet" would be a lie.
	#[test]
	fn a_blob_the_other_instance_faulted_in_can_still_be_pinned() {
		let tmp = TmpDir::new("blobs", "pin_late");
		let dir = tmp.join("cache");
		let mut cli = BlobCache::open(&dir, 64).unwrap();
		let mut mount = BlobCache::open(&dir, 64).unwrap();
		let late = b"landed after the CLI looked";
		mount.put(&hex_of(late), late).unwrap();
		assert!(!cli.contains(&hex_of(late)), "the CLI hasn't heard yet");
		assert!(
			cli.pin(&hex_of(late)),
			"…and pins it anyway, because it is there"
		);
		assert_eq!(
			fs::read_to_string(dir.join(PINS_FILE)).unwrap(),
			format!("{}\n", hex_of(late))
		);
		// A name that is nowhere is still no
		assert!(!cli.pin(&hex_of(b"never landed")));
	}

	/// A pin written by one instance must not be forgotten by the next one
	/// that writes the sidecar: it is a shared record, so each write is one
	/// address changing, never one process's whole idea of the set.
	#[test]
	fn one_instances_pin_write_doesnt_forget_anothers() {
		let tmp = TmpDir::new("blobs", "pin_sidecar");
		let dir = tmp.join("cache");
		let (a, b) = (b"aaaa", b"bbbb");
		let mut first = BlobCache::open(&dir, 64).unwrap();
		first.put(&hex_of(a), a).unwrap();
		first.put(&hex_of(b), b).unwrap();
		let mut second = BlobCache::open(&dir, 64).unwrap();
		assert!(first.pin(&hex_of(a)));
		assert!(second.pin(&hex_of(b)));
		let written = fs::read_to_string(dir.join(PINS_FILE)).unwrap();
		let mut lines: Vec<&str> = written.lines().collect();
		lines.sort();
		let mut want = [hex_of(a), hex_of(b)];
		want.sort();
		assert_eq!(lines, want, "both pins are in the sidecar");
	}

	/// The other half of R4: two instances each believed the whole quota was
	/// theirs, so the dir grew past its bound with nobody counting. An
	/// eviction pass counts what is on the disk, not what this process
	/// remembers putting there.
	#[test]
	fn an_eviction_pass_counts_the_dir_not_this_process() {
		let tmp = TmpDir::new("blobs", "quota_race");
		let dir = tmp.join("cache");
		let mut mount = BlobCache::open(&dir, 8).unwrap();
		let mut cli = BlobCache::open(&dir, 8).unwrap();
		mount.put(&hex_of(b"aaaa"), b"aaaa").unwrap();
		mount.put(&hex_of(b"bbbb"), b"bbbb").unwrap();
		// Neither has felt pressure yet, so both still believe their own
		// arithmetic and the dir is over the bound
		cli.put(&hex_of(b"cccc"), b"cccc").unwrap();
		assert_eq!(bytes_in(&dir), 12);
		// The next land that needs room reads the dir and trims to the bound
		mount.put(&hex_of(b"dddd"), b"dddd").unwrap();
		assert_eq!(
			bytes_in(&dir),
			8,
			"the quota is the dir's, not one instance's"
		);
		assert_eq!(mount.used(), 8, "and it knows what it is holding");
		assert!(mount.contains(&hex_of(b"dddd")));
	}

	/// **P5**: the cache is a shared thing behind one lock, and a file write
	/// is the slowest thing it does. `land` writes the payload with the lock
	/// let go of, so the questions a listing asks — `contains`, and the
	/// `is_placeholder` built on it — don't queue behind a hundred megabytes
	/// going to disk.
	#[test]
	fn a_landing_payload_doesnt_hold_the_cache_shut() {
		let tmp = TmpDir::new("blobs", "land_unlocked");
		let cache = Mutex::new(BlobCache::open(tmp.join("cache"), 1024).unwrap());
		let data = b"a payload on its way";
		let hex = hex_of(data);

		// What `Reserved::write` does, with the lock deliberately taken from
		// the outside first: if landing held it, this would deadlock (a
		// std::sync::Mutex is not reentrant) rather than answer.
		let spot = match cache.lock().unwrap().reserve(&hex, data).unwrap() {
			Spot::Room(spot) => spot,
			Spot::Have(_) => panic!("nothing has landed yet"),
		};
		assert!(
			!cache.lock().unwrap().contains(&hex),
			"a blob on its way is not one the cache holds"
		);
		spot.write(data).unwrap();
		assert!(spot.part().exists(), "the bytes are down under a tmp name");
		assert!(!spot.path().exists(), "…and not under the real one yet");
		let path = cache.lock().unwrap().commit(spot).unwrap();
		assert_eq!(fs::read(&path).unwrap(), data);
		assert_eq!(cache.lock().unwrap().used(), data.len() as u64);
		assert_eq!(BlobCache::land(&cache, &hex, data).unwrap(), path);
		assert_eq!(cache.lock().unwrap().len(), 1, "landing twice is a touch");
	}

	/// Room held for bytes in the air is spent against the quota — two
	/// landings at once can't each believe the last of it is theirs — and it
	/// goes back the moment the write gives up.
	#[test]
	fn room_made_for_a_payload_is_charged_until_it_lands() {
		let tmp = TmpDir::new("blobs", "promised");
		let dir = tmp.join("cache");
		let mut cache = BlobCache::open(&dir, 8).unwrap();
		let (a, b) = (b"aaaa", b"bbbb");
		let spot = match cache.reserve(&hex_of(a), a).unwrap() {
			Spot::Room(spot) => spot,
			Spot::Have(_) => panic!("nothing has landed yet"),
		};
		// Four bytes of the eight are spoken for, so a second four still fit
		// and a fifth byte does not
		assert_eq!(cache.used(), 0, "nothing has landed");
		assert!(matches!(
			cache.reserve(&hex_of(b"ccccc"), b"ccccc"),
			Err(CacheError::Full)
		));
		let other = match cache.reserve(&hex_of(b), b).unwrap() {
			Spot::Room(spot) => spot,
			Spot::Have(_) => panic!("nothing has landed yet"),
		};

		// The first one's write dies: its room goes back, and nothing
		// half-written is left where a scan could count it
		cache.abandon(spot);
		assert!(!fanout(&dir, &hex_of(a)).with_extension("part").exists());
		other.write(b).unwrap();
		cache.commit(other).unwrap();
		assert_eq!(cache.used(), 4);
		// …and the room the abandoned one held is spendable again
		cache.put(&hex_of(a), a).unwrap();
		assert_eq!(cache.used(), 8);
	}

	/// The pins a person set must be there whole after a crash — the old
	/// set or the new, never a torn line. The sidecar is written the way
	/// the device key is (`secret.rs`): filled into a tmp beside it,
	/// fsynced, renamed over the old file, the directory fsynced after; a
	/// write that dies leaves the old pins and nothing half-written.
	#[test]
	fn a_pin_write_that_dies_halfway_leaves_the_old_pins_whole() {
		let tmp = TmpDir::new("blobs", "pin_torn");
		let dir = tmp.join("cache");
		let (a, b) = (b"aaaa", b"bbbb");
		let mut cache = BlobCache::open(&dir, 8).unwrap();
		cache.put(&hex_of(a), a).unwrap();
		cache.put(&hex_of(b), b).unwrap();
		assert!(cache.pin(&hex_of(a)));
		let path = dir.join(PINS_FILE);
		let before = fs::read_to_string(&path).unwrap();
		assert_eq!(before, format!("{}\n", hex_of(a)));

		let died = write_whole_with(&path, |file| {
			file.write_all(b"deadbeef")?;
			Err(io::Error::other("the power went"))
		});
		assert!(died.is_err());
		assert_eq!(
			fs::read_to_string(&path).unwrap(),
			before,
			"the old pins are still the pins"
		);
		let mut beside: Vec<String> = fs::read_dir(&dir)
			.unwrap()
			.flatten()
			.filter(|e| e.path().is_file())
			.map(|e| e.file_name().to_string_lossy().into_owned())
			.collect();
		beside.sort();
		assert_eq!(beside, [PINS_FILE], "nothing half-written stays beside it");

		drop(cache);
		let cache = BlobCache::open(&dir, 8).unwrap();
		assert!(
			cache.slots[&hex_of(a)].pinned,
			"and a reopen still knows the pin"
		);
	}
}
