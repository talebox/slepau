//! What every room shares: the trait `fs.rs` dispatches, the one
//! `Meta`/`Entry`, the inode mint, the errand desk, the byte buffers and
//! the freshness ladder.
//!
//! **Why (D1).** Four rooms — the attic ([`crate::hosts`]), the tree
//! ([`crate::canon`]), the dock ([`crate::kurji`]) and the facet
//! renderings ([`crate::facets`]) — had each grown their own copy of one
//! room's machinery, about seven hundred lines of it. Not similar code:
//! *the same* code, in places byte-for-byte, in others the same idea in
//! two idioms. Every copy is a place a fix lands three times or once, and
//! the audit found exactly that — a refused write forgotten in one room
//! and ghosting forever in another (R7), a name-length cap in one and not
//! the other, an inode mask with a hole in it.
//!
//! So: one implementation of the machinery, and the rooms keep only what
//! is genuinely theirs — what their doors are called, what their entries
//! mean, which verbs they sell. Where two copies differed, the merge
//! adopts the better behaviour **deliberately** and the doc comment says
//! which one and why.
//!
//! Nothing here dials (D9): a room hands the [`Errands`] desk a
//! [`Fetch`] and it is the courier's problem. Nothing here knows about
//! FUSE either — [`Entry`] carries `is_dir`, not a `fuser::FileType`, so
//! the rooms stay drivable by the talebox `it` suite with no kernel in
//! the loop, and the one translation lives at `fs.rs`'s seam.

pub mod queue;

use std::{
	collections::HashMap,
	fs::File,
	os::unix::fs::FileExt,
	path::PathBuf,
	sync::Mutex,
	time::{Duration, Instant},
};

use client::blobs::{BlobCache, CacheError};

pub use crate::courier::{Ask, Errands, eio};
use crate::{
	courier::{Fetch, Landed},
	drain::Settled,
	lock::LockOk,
	naming::NAME_CAP,
	world::Action,
};

// ── the inode namespace ──────────────────────────────────────────────

/// Which room an inode belongs to.
///
/// One registry, replacing five hand-maintained exclusion masks (`bit 59
/// ∧ ¬(63|62|61)`, and so on). Each room used to spell out which *other*
/// rooms' bits disqualify an inode from being its own, so adding a room
/// was an edit in every room, with a silent collision for a failure mode
/// — and one of the five already had a hole in it: the dock's mask forgot
/// the chunk door's bit 60, harmless only because nothing ever set both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bit {
	/// The attic: `hosts/`.
	Hosts,
	/// The canonical tree — the mount root itself.
	Tree,
	/// lanli's renderings under `kurji/`: `by-date/`, `by-kind/`, …
	Facets,
	/// The chunk door, `chunks/` — one inode, the world's root behind it.
	Chunks,
	/// The dock: `kurji/` and the views tier.
	Kurji,
	/// The chunk world's own notes, which count upward from 1 and wear no
	/// bit at all.
	World,
}

/// The attic's bit.
pub const HOSTS_BIT: u64 = 1 << 63;
/// The canonical tree's bit.
pub const TREE_BIT: u64 = 1 << 62;
/// The facet renderings' bit.
pub const FACET_BIT: u64 = 1 << 61;
/// The chunk door's bit.
pub const CHUNKS_BIT: u64 = 1 << 60;
/// The dock's bit.
pub const KURJI_BIT: u64 = 1 << 59;

impl Bit {
	/// The bit itself — what a [`Mint`] tags its counter with. The world
	/// wears none.
	pub const fn mask(self) -> u64 {
		match self {
			Bit::Hosts => HOSTS_BIT,
			Bit::Tree => TREE_BIT,
			Bit::Facets => FACET_BIT,
			Bit::Chunks => CHUNKS_BIT,
			Bit::Kurji => KURJI_BIT,
			Bit::World => 0,
		}
	}
}

/// Whose inode is this? The highest room bit set wins, which is exactly
/// what the five masks spelled out one room at a time. Nothing but 0 is
/// nobody's.
pub fn route_bit(ino: u64) -> Option<Bit> {
	if ino == 0 {
		return None;
	}
	Some(if ino & HOSTS_BIT != 0 {
		Bit::Hosts
	} else if ino & TREE_BIT != 0 {
		Bit::Tree
	} else if ino & FACET_BIT != 0 {
		Bit::Facets
	} else if ino & CHUNKS_BIT != 0 {
		Bit::Chunks
	} else if ino & KURJI_BIT != 0 {
		Bit::Kurji
	} else {
		Bit::World
	})
}

/// A room's inode allocator: a counter, tagged with the room's bit, and
/// the session-stable mapping from whatever the room names entries by
/// (a server id; a facet path) to the inode it minted for it — so an open
/// fd survives every refresh.
pub struct Mint {
	bit: u64,
	next: u64,
	of: HashMap<String, u64>,
}

impl Mint {
	/// A mint for one room. Counting starts at 2: every room's `bit|1` is
	/// its own root, which the mint must never hand out again.
	pub fn new(bit: Bit) -> Self { Self::from(bit, 2) }

	/// A mint that starts counting somewhere else — the facet renderings
	/// are several rooms under one bit and have no root of their own, so
	/// theirs starts at 1.
	pub fn from(bit: Bit, first: u64) -> Self {
		Self {
			bit: bit.mask(),
			next: first,
			of: HashMap::new(),
		}
	}

	/// A fresh inode nobody has had.
	///
	/// The assert is the collision this design otherwise fails silently:
	/// a counter that ran past its own bit would start setting another
	/// room's, and two rooms would answer for one inode. No `alloc_ino`
	/// had it before; at one inode per entry the trip takes longer than
	/// the universe, and an assert is still what the invariant deserves.
	pub fn alloc(&mut self) -> u64 {
		assert!(
			self.next < self.bit,
			"a room minted more inodes than its own bit holds"
		);
		let ino = self.bit | self.next;
		self.next += 1;
		ino
	}

	/// The inode for `key`, minted the first time it's asked for and the
	/// same one every time after.
	pub fn of(&mut self, key: &str) -> u64 {
		if let Some(ino) = self.of.get(key) {
			return *ino;
		}
		let ino = self.alloc();
		self.of.insert(key.into(), ino);
		ino
	}

	/// The inode `key` already has, if it has one.
	pub fn known(&self, key: &str) -> Option<u64> { self.of.get(key).copied() }

	/// `key` names this inode from now on — a birth whose ack finally told
	/// the room what the node calls it.
	pub fn names(&mut self, key: &str, ino: u64) { self.of.insert(key.into(), ino); }

	/// `key` names nothing here any more: the entry is gone, or a rewrite
	/// retired its old id.
	pub fn forget(&mut self, key: &str) { self.of.remove(key); }
}

// ── what a stat, a listing row and a badge are ───────────────────────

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

/// What an entry wears in its xattrs: the node's own name for it, whether
/// a write of ours is still on its way home, and whether the bytes are
/// still on the node.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Badges {
	pub id: Option<String>,
	pub pending: bool,
	pub placeholder: bool,
}

/// A directory's listing as the read-only rooms keep it: ordered for
/// `readdir`, indexed for `lookup`, stamped for the freshness ladder.
///
/// The writable room keeps a sorted map instead — it inserts and removes
/// under the user's hand, and a `BTreeMap` is the right shape for that.
pub struct Listing {
	pub rows: Vec<(String, u64)>,
	pub by_name: HashMap<String, u64>,
	pub fresh: Instant,
}

impl Listing {
	/// These rows, learned now.
	pub fn of(rows: Vec<(String, u64)>) -> Self {
		let by_name = rows.iter().map(|(n, i)| (n.clone(), *i)).collect();
		Self {
			rows,
			by_name,
			fresh: Instant::now(),
		}
	}

	/// The empty listing — what a room the node holds nothing for answers.
	pub fn empty() -> Self { Self::of(Vec::new()) }

	/// One page: at most `want` rows, starting at the `from`th.
	///
	/// The kernel pages a big directory by offset, and every room used to
	/// clone its whole listing per page — which is what made an `ls` of
	/// 100k entries quadratic (P3).
	pub fn page(&self, from: usize, want: usize) -> &[(String, u64)] {
		let from = from.min(self.rows.len());
		let to = from.saturating_add(want).min(self.rows.len());
		&self.rows[from..to]
	}

	pub fn ino_of(&self, name: &str) -> Option<u64> { self.by_name.get(name).copied() }
}

// ── the freshness ladder ─────────────────────────────────────────────

/// How long an answer keeps answering before the node is asked again —
/// the bound within which another machine's edit becomes visible here.
/// The kernel's own attribute TTL is a second; this is what keeps a file
/// manager stat-ing a big listing from turning into wire chatter.
pub const FRESH: Duration = Duration::from_secs(10);

/// The freshness bound in force: [`FRESH`], unless `DACRU_FRESH_MS` names a
/// positive count of milliseconds. That env var is a test's knob, never a
/// mount's setting — a suite that needs to wait out the bound shouldn't wait
/// out the shipped ten seconds. Read per call, so setting it before a room is
/// built is what takes effect.
pub fn freshness() -> Duration {
	std::env::var("DACRU_FRESH_MS")
		.ok()
		.and_then(|v| v.parse().ok())
		.filter(|ms| *ms > 0)
		.map_or(FRESH, Duration::from_millis)
}

/// Bytes of dropped files a room holds in memory at once, across open
/// write buffers — one file may take it all. Past it a file is `EFBIG`, a
/// write that would spend it `ENOSPC`: the bound that makes `truncate -s
/// 1T` an errno instead of an allocation that takes the process — and
/// every memory-only draft with it — down (DACRU-4).
pub const HOLD: u64 = 1 << 30;

/// How long an explicit `drain` waits for the pass to end — a one-shot
/// consumer's wait, never a syscall's.
pub const DRAIN_PATIENCE: Duration = Duration::from_secs(60);

/// Where a held answer stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rung {
	/// Held and fresh: serve it, no wire.
	Serve,
	/// Held and stale: serve it, and refresh behind the answer.
	Refresh,
	/// Never held: this one has to wait for the node, bounded.
	Wait,
}

/// Which rung of the ladder an answer last learned `since` is on.
pub fn rung(since: Option<Instant>, fresh: Duration) -> Rung {
	match since {
		None => Rung::Wait,
		Some(at) if at.elapsed() < fresh => Rung::Serve,
		Some(_) => Rung::Refresh,
	}
}

/// A stamp that reads as "just went stale" — what a room marks a listing
/// with when the wire failed but it has something to serve: the answer
/// stands, and the next ask refreshes behind it instead of waiting again.
///
/// Checked, because a monotonic clock starts at boot: subtracting ten
/// seconds from `now` on a machine that has been up for five is a panic,
/// and a room must not have one of those anywhere.
pub fn soft_stale(fresh: Duration) -> Instant {
	Instant::now()
		.checked_sub(fresh)
		.unwrap_or_else(Instant::now)
}

/// What the ladder says to do with what came back.
pub enum Freshening {
	/// What the room holds is fresh enough. Nothing was asked.
	Held,
	/// The node answered: fold this in and stamp it fresh.
	Learn(Landed),
	/// Nothing landed — a refresh still on its way, or one that failed.
	/// Serve what's here.
	Serve,
	/// A cold ask didn't answer: this errno, unless the room has something
	/// to serve after all (then [`soft_stale`] it and serve).
	Cold(i32),
}

/// The freshness ladder, once: fresh → serve; stale → refresh behind the
/// answer; never held → one bounded wait.
///
/// Seven copies of this lived across the four rooms, each with its own
/// spelling of the same three rungs. The room keeps what is actually its
/// own — where the answer is stored and what "fold it in" means — and the
/// policy lives here.
pub fn freshen(
	errands: &mut Errands,
	since: Option<Instant>,
	fresh: Duration,
	fetch: Fetch,
) -> Freshening {
	match rung(since, fresh) {
		Rung::Serve => Freshening::Held,
		Rung::Refresh => match errands.glance(fetch) {
			Some(landed) => Freshening::Learn(landed),
			None => Freshening::Serve,
		},
		Rung::Wait => match errands.ask(fetch) {
			Ok(landed) => Freshening::Learn(landed),
			Err(errno) => Freshening::Cold(errno),
		},
	}
}

// ── the bytes ────────────────────────────────────────────────────────

/// Lands bytes in the shared cache, as errno. The quota being spent is
/// `ENOSPC` — the error every program already handles — and what somebody
/// pinned is never what goes to make room.
///
/// The cache is unlocked while the payload is written ([`BlobCache::land`]):
/// four rooms share one, and a listing asking `is_placeholder` about fifty
/// entries has no business queueing behind a hundred megabytes going to
/// disk (P5).
pub fn land(
	cache: &Mutex<BlobCache>,
	who: &str,
	hex: &str,
	bytes: &[u8],
) -> Result<PathBuf, i32> {
	BlobCache::land(cache, hex, bytes).map_err(|err| match err {
		CacheError::Full => libc::ENOSPC,
		CacheError::Lied | CacheError::Io(_) => {
			log::warn!("{who}: couldn't land {hex}: {err}");
			libc::EIO
		},
	})
}

/// The payload behind a placeholder, on its way to the cache: a hit costs
/// nothing, a miss is `ask`'s to fetch (bounded — `EAGAIN` while the bytes
/// are still coming, and the next open finds them).
///
/// This is the human gesture the crawler rule exists for: `open()` moves
/// bytes, a `stat` never does.
pub fn fault_in(
	cache: &Mutex<BlobCache>,
	who: &str,
	hex: &str,
	ask: impl FnOnce() -> Result<Vec<u8>, i32>,
) -> Result<PathBuf, i32> {
	if let Some(path) = cache.lock_ok().get(hex) {
		return Ok(path);
	}
	let bytes = ask()?;
	land(cache, who, hex, &bytes)
}

/// `offset` + `size` out of bytes the room holds itself — an open write
/// buffer, or a generated file.
pub fn slice(bytes: &[u8], offset: u64, size: u32) -> Vec<u8> {
	let start = (offset as usize).min(bytes.len());
	let end = start.saturating_add(size as usize).min(bytes.len());
	bytes[start..end].to_vec()
}

/// The files a room has open, one handle each.
///
/// This was a `HashMap<u64, PathBuf>`, and the path was re-opened for
/// **every** read: the kernel hands a room its reads 128 KiB at a time, so
/// a gigabyte off the attic cost some eight thousand `open`/`close` pairs
/// on a file the room already had a name for (P5). Holding the handle is
/// also what POSIX says an open file is — the bytes stay readable through
/// it after an eviction unlinks the cache entry, where the re-open path
/// had to fault the whole payload back in to serve the next 128 KiB.
///
/// The surface is the map's it replaces, so a room's own code reads the
/// same: [`insert`](Self::insert), [`remove`](Self::remove),
/// [`contains_key`](Self::contains_key).
/// How much of a read is asked for at a time — the kernel's own read size,
/// so its reads take one syscall each.
const STEP: usize = 128 * 1024;

#[derive(Default)]
pub struct Opened {
	files: HashMap<u64, File>,
	/// How many times a handle was really opened — the honest way to ask
	/// "did that read re-open the file?", which is the whole point.
	#[cfg(test)]
	opens: u64,
}

impl Opened {
	pub fn new() -> Self { Self::default() }

	/// The room opened this inode and the cache holds its bytes here.
	///
	/// A file that won't open leaves nothing behind: the read that follows
	/// finds no handle, and [`read_open`]'s one retry faults the payload
	/// back in — the same recovery the stale-path case always had.
	pub fn insert(&mut self, ino: u64, path: PathBuf) {
		match File::open(&path) {
			Ok(file) => {
				self.files.insert(ino, file);
				#[cfg(test)]
				{
					self.opens += 1;
				}
			},
			Err(err) => log::debug!("couldn't hold {} open: {err}", path.display()),
		}
	}

	/// The last close — the handle goes with it.
	pub fn remove(&mut self, ino: &u64) { self.files.remove(ino); }

	pub fn contains_key(&self, ino: &u64) -> bool { self.files.contains_key(ino) }

	/// `offset` + `size` out of the handle, without moving it: a `read` at
	/// a position is one syscall and no shared cursor, so two readers of
	/// one open file can't take each other's bytes.
	///
	/// The buffer grows a [`STEP`] at a time rather than being sized to the
	/// ask: the kernel's reads are small, but nothing stops a caller asking
	/// for more than the file holds, and reserving that up front is real
	/// memory for bytes that were never there.
	fn read_at(&self, ino: u64, offset: u64, size: u32) -> std::io::Result<Vec<u8>> {
		let file = self
			.files
			.get(&ino)
			.ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?;
		let want = size as usize;
		let mut out: Vec<u8> = Vec::new();
		while out.len() < want {
			let got = out.len();
			out.resize(got + (want - got).min(STEP), 0);
			match file.read_at(&mut out[got..], offset + got as u64) {
				// The end of the file
				Ok(0) => {
					out.truncate(got);
					break;
				},
				Ok(n) => out.truncate(got + n),
				Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {
					out.truncate(got);
				},
				Err(err) => return Err(err),
			}
		}
		Ok(out)
	}

	/// Handles held open right now.
	#[cfg(test)]
	fn len(&self) -> usize { self.files.len() }

	/// How many `open`s it took to serve everything so far.
	#[cfg(test)]
	fn opens(&self) -> u64 { self.opens }
}

/// A read of an open file's cached bytes, with the one re-fault the cache
/// makes necessary: eviction can move the file out from under an open
/// handle, so a failed read drops it and asks `fault` for the payload
/// again, **once**.
///
/// `fault` is where the two rooms' policies part, and the fork is
/// deliberate: for the attic, the tree and the renderings a read is an
/// explicit gesture, so an unopened one faults the payload in
/// ([`fault_in`]); for the dock it is [`no_crawling`] — `EBADF`, because
/// the want list comes from a human and not from a crawler.
pub fn read_open(
	opened: &mut Opened,
	ino: u64,
	offset: u64,
	size: u32,
	mut fault: impl FnMut() -> Result<PathBuf, i32>,
) -> Result<Vec<u8>, i32> {
	for retry in [false, true] {
		if !opened.contains_key(&ino) {
			let path = fault()?;
			opened.insert(ino, path);
		}
		match opened.read_at(ino, offset, size) {
			Ok(bytes) => return Ok(bytes),
			// The cache moved under us — drop the handle and fault back in,
			// once
			Err(_) if !retry => opened.remove(&ino),
			Err(_) => return Err(libc::EIO),
		}
	}
	Err(libc::EIO)
}

/// The dock's read policy as a `fault`: a read on a placeholder nobody
/// opened is `EBADF` (`docs/dacru.md`'s crawler rule — the bytes move on
/// the human gesture, and a `read` without an `open` isn't one).
pub fn no_crawling() -> Result<PathBuf, i32> { Err(libc::EBADF) }

/// A file whose bytes aren't here yet: it names a hash and the cache
/// doesn't hold it. `mine` is bytes the room is holding itself (an open
/// write buffer) — those are here by definition.
pub fn is_placeholder(cache: &Mutex<BlobCache>, hex: Option<&str>, mine: bool) -> bool {
	!mine && !hex.is_some_and(|hex| cache.lock_ok().contains(hex))
}

/// The open write buffers of a room that takes dropped files, and the
/// bound on what they may hold together.
pub struct Hold {
	bufs: HashMap<u64, Vec<u8>>,
	hold: u64,
}

impl Hold {
	pub fn new(hold: u64) -> Self {
		Self {
			bufs: HashMap::new(),
			hold,
		}
	}

	/// A smaller hold — the tests', so the bound is assertable without a
	/// gigabyte.
	pub fn set_hold(&mut self, hold: u64) { self.hold = hold; }

	/// Is a file being dropped in at this inode?
	pub fn holds(&self, ino: u64) -> bool { self.bufs.contains_key(&ino) }

	/// Starts (or empties) the buffer at `ino` — a `create`, or a write
	/// `open` with `O_TRUNC`.
	pub fn start(&mut self, ino: u64) { self.bufs.insert(ino, Vec::new()); }

	/// The buffer, closed: what `release` commits.
	pub fn take(&mut self, ino: u64) -> Option<Vec<u8>> { self.bufs.remove(&ino) }

	/// Drops the buffer without committing it — a birth nobody will name.
	pub fn forget(&mut self, ino: u64) { self.bufs.remove(&ino); }

	/// How big the file is *right now*: an open buffer is the size's truth
	/// until release commits it, so a refused release leaves the entry as
	/// it was.
	pub fn size(&self, ino: u64) -> Option<u64> {
		self.bufs.get(&ino).map(|b| b.len() as u64)
	}

	/// A read out of the open buffer, if there is one.
	pub fn read(&self, ino: u64, offset: u64, size: u32) -> Option<Vec<u8>> {
		self.bufs.get(&ino).map(|buf| slice(buf, offset, size))
	}

	/// A buffer may grow to `end` bytes — bounded twice: one file never
	/// past the hold (`EFBIG`), and the open buffers together never past it
	/// either (`ENOSPC`). Checked before a byte is allocated, so a wild
	/// size is an errno and never an allocation that takes the process
	/// down.
	fn room_for(&self, ino: u64, end: u64) -> Result<usize, i32> {
		if end > self.hold {
			return Err(libc::EFBIG);
		}
		let others: u64 = self
			.bufs
			.iter()
			.filter(|(at, _)| **at != ino)
			.map(|(_, buf)| buf.len() as u64)
			.sum();
		if others.saturating_add(end) > self.hold {
			return Err(libc::ENOSPC);
		}
		Ok(end as usize)
	}

	/// `truncate` (setattr's size) — belongs to an open write buffer;
	/// resizing anchored bytes in place isn't a thing a room sells.
	pub fn truncate(&mut self, ino: u64, size: u64) -> Result<(), i32> {
		if !self.holds(ino) {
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
		if !self.holds(ino) {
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
}

// ── what the drainer settled ─────────────────────────────────────────

/// What one settled op means to the room's view.
pub enum Fold {
	/// It landed, and `id` is the node's own name for what it made. `ino`
	/// is the local entry it names — a `mv` or an `rm` names none.
	Landed {
		op: String,
		ino: Option<u64>,
		id: String,
	},
	/// It will never land: the node refused it (`refused` says why), or its
	/// line wasn't readable here. **The entry goes with it** — that is R7,
	/// and it is the deliberate half of this merge. The tree room used to
	/// drop only the op and leave the entry standing with no id, and since
	/// every unlanded local entry is re-merged into each fresh listing, a
	/// refused folder haunted the view until the mount ended. The dock got
	/// it right; the node's truth returns on the next listing.
	Gone {
		op: String,
		ino: Option<u64>,
		refused: Option<String>,
	},
}

/// The fold of what the drainer settled: each op translated through the
/// map of which local entry it will name, and a refusal said out loud
/// once, here, instead of once per room.
pub fn settle(
	who: &str,
	queued: &mut HashMap<String, u64>,
	settled: Vec<Settled>,
) -> Vec<Fold> {
	settled
		.into_iter()
		.map(|one| match one {
			Settled::Landed { op, id } => Fold::Landed {
				ino: queued.remove(&op),
				op,
				id,
			},
			Settled::Refused { op, why } => {
				log::warn!("{who}: the node refused a write ({why}).");
				Fold::Gone {
					ino: queued.remove(&op),
					op,
					refused: Some(why),
				}
			},
			Settled::Unreadable { op } => Fold::Gone {
				ino: queued.remove(&op),
				op,
				refused: None,
			},
		})
		.collect()
}

// ── the small refusals ───────────────────────────────────────────────

/// A line (or the bytes it names) that won't land on disk, as errno.
/// "No room" — a full disk, or a journal refusing its own quota — is
/// `ENOSPC`, which every program already handles. Anything else is
/// `EIO`.
///
/// Both refusals say `StorageFull` now. The quota's used to arrive as a
/// bare `Other`, so this had to read *every* `Other` as "no room" — and
/// an ordinary IO error from anywhere in the crate reached the kernel as
/// "your disk is full", which is a lie a person acts on.
pub fn wont_land(who: &str, what: &str, err: std::io::Error) -> i32 {
	log::warn!("{who}: couldn't {what}: {err}");
	match err.kind() {
		std::io::ErrorKind::StorageFull => libc::ENOSPC,
		_ => libc::EIO,
	}
}

/// A name a room can hold: nothing empty, no separators, no dots-only,
/// and short enough to be a filename.
///
/// The cap is the deliberate half of this merge: the dock capped at
/// [`NAME_CAP`] and the tree room capped at nothing, so a 4 KiB name went
/// into the tree's journal, onto the wire and (on most filesystems) into
/// a refusal much further along, where nothing could explain it.
pub fn check_name(name: &str) -> Result<(), i32> {
	if name.is_empty()
		|| name == "."
		|| name == ".."
		|| name.contains(['/', '\0'])
		|| name.len() > NAME_CAP
	{
		return Err(libc::EINVAL);
	}
	Ok(())
}

// ── the syscall surface ──────────────────────────────────────────────

/// The most rows a room answers one `readdir` with. The kernel asks again
/// with the next offset when its buffer is full, so a page is plenty and
/// a whole listing is a copy nobody needed (P3).
pub const PAGE: usize = 256;

/// What `fs.rs` dispatches — the syscalls a room answers, and the ones it
/// refuses.
///
/// Read-only is the default: a room that sells no writing says nothing
/// about them and gets `EROFS`. A room that *is* writable but not by this
/// verb (the dock takes new photos and no folders) overrides with its own
/// refusal, which is `EPERM` — "not that gesture", as against "not here".
///
/// The dispatcher keeps two things of its own: the `FileAttr` a `Meta`
/// becomes, and the `.`/`..` at the head of every listing.
pub trait Room {
	fn attr(&mut self, ino: u64) -> Result<Meta, i32>;

	fn lookup(&mut self, parent: u64, name: &str) -> Result<Meta, i32>;

	/// One page of a directory: at most [`PAGE`] of the room's own rows,
	/// starting at the `from`th. `.` and `..` are the dispatcher's, so
	/// `from` is the kernel's offset less the ones it added itself.
	fn readdir(&mut self, ino: u64, from: i64) -> Result<Vec<Entry>, i32>;

	fn open(&mut self, ino: u64, write: bool, trunc: bool) -> Result<(), i32>;

	fn read(&mut self, ino: u64, offset: u64, size: u32) -> Result<Vec<u8>, i32>;

	/// The last close, and what the mount must do about it.
	///
	/// The four read-mostly rooms let go of a handle and answer `None`:
	/// nothing leaves the box because a file was closed. The chunk world
	/// is the one that has something to say — a close is when an editor's
	/// save becomes a write on the wire, or a `rm` becomes a delete — so
	/// the answer is an [`Action`], and the dispatcher hands it to the
	/// outbox. That is the shape the world will slot into the day it is a
	/// `Room` like the rest; until then this is the room side of the same
	/// sentence, said once.
	fn release(&mut self, ino: u64) -> Result<Option<Action>, i32>;

	/// What the entry wears in its xattrs.
	fn badges(&self, ino: u64) -> Badges;

	/// The kernel is done with this inode: it has dropped every reference
	/// it had, and nothing outside the room can name it again until a
	/// fresh `lookup` mints it back.
	///
	/// The dispatcher counts those references (one per answered `lookup`,
	/// the kernel's own `nlookup` back per FUSE `forget`) and calls this
	/// only at zero — but *what* is safe to let go of is the room's, not
	/// the dispatcher's: an open write buffer, a queued birth's inode, a
	/// listing another entry is keyed by. Which is why the default is to
	/// keep everything. A room that grows a session map worth pruning
	/// (`nodes`/`kids`/`fresh`, `file_aliases`, `dot_ino_of` — P14)
	/// overrides this and drops exactly what it knows nobody needs; a
	/// forget that took an inode a room still wanted would be a
	/// correctness bug, not a leak.
	fn forget(&mut self, _ino: u64) {}

	// ── the write verbs ────────────────────────────────────────────────

	fn create(&mut self, _parent: u64, _name: &str) -> Result<Meta, i32> {
		Err(libc::EROFS)
	}

	fn mkdir(&mut self, _parent: u64, _name: &str) -> Result<Meta, i32> { Err(libc::EROFS) }

	fn unlink(&mut self, _parent: u64, _name: &str) -> Result<(), i32> { Err(libc::EROFS) }

	fn rmdir(&mut self, _parent: u64, _name: &str) -> Result<(), i32> { Err(libc::EROFS) }

	fn rename(
		&mut self,
		_parent: u64,
		_name: &str,
		_new_parent: u64,
		_new_name: &str,
	) -> Result<(), i32> {
		Err(libc::EROFS)
	}

	fn truncate(&mut self, _ino: u64, _size: u64) -> Result<(), i32> { Err(libc::EROFS) }

	fn write(&mut self, _ino: u64, _offset: u64, _data: &[u8]) -> Result<u32, i32> {
		Err(libc::EROFS)
	}
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;

	/// The registry's whole point: every inode belongs to exactly one
	/// room, including the combinations the five hand-written masks
	/// disagreed about.
	#[test]
	fn every_inode_belongs_to_exactly_one_room() {
		let rooms = [
			(HOSTS_BIT, Bit::Hosts),
			(TREE_BIT, Bit::Tree),
			(FACET_BIT, Bit::Facets),
			(CHUNKS_BIT, Bit::Chunks),
			(KURJI_BIT, Bit::Kurji),
		];
		for (bit, whose) in rooms {
			assert_eq!(route_bit(bit | 7), Some(whose), "{bit:#x}");
			assert_eq!(Bit::mask(whose), bit);
		}
		// The world's notes wear no bit at all
		for ino in [1u64, 2, 3, 1_000_000] {
			assert_eq!(route_bit(ino), Some(Bit::World));
		}
		assert_eq!(route_bit(0), None, "inode 0 is nobody's");
		// Two bits at once: the higher room owns it, and every room agrees
		// — the dock's own mask used to answer "mine" for bit 60 | bit 59
		assert_eq!(route_bit(HOSTS_BIT | TREE_BIT | 9), Some(Bit::Hosts));
		assert_eq!(route_bit(TREE_BIT | FACET_BIT | 9), Some(Bit::Tree));
		assert_eq!(route_bit(CHUNKS_BIT | KURJI_BIT | 9), Some(Bit::Chunks));
	}

	/// The mint tags every inode with its room's bit, hands the room's own
	/// root out to nobody, and keeps a key's inode stable.
	#[test]
	fn the_mint_tags_and_remembers() {
		let mut mint = Mint::new(Bit::Tree);
		let first = mint.alloc();
		assert_eq!(first, TREE_BIT | 2, "1 is the room's own root");
		assert_eq!(route_bit(first), Some(Bit::Tree));
		let by_id = mint.of("babab_dabab");
		assert_eq!(mint.of("babab_dabab"), by_id, "session-stable");
		assert_eq!(mint.known("babab_dabab"), Some(by_id));
		mint.forget("babab_dabab");
		assert_eq!(mint.known("babab_dabab"), None);
		assert_ne!(mint.of("babab_dabab"), by_id, "a new id, a new inode");
		// The renderings have no root of their own
		assert_eq!(Mint::from(Bit::Facets, 1).alloc(), FACET_BIT | 1);
		// And a key can be told which inode it names, when an ack says so
		let mut mint = Mint::new(Bit::Kurji);
		let ino = mint.alloc();
		mint.names("later_id", ino);
		assert_eq!(mint.known("later_id"), Some(ino));
	}

	/// A counter that ran into the room above it would give two rooms one
	/// inode — silently, today. It asserts instead.
	#[test]
	#[should_panic(expected = "more inodes than its own bit holds")]
	fn a_mint_that_runs_out_says_so() {
		let mut mint = Mint::from(Bit::Kurji, KURJI_BIT - 1);
		mint.alloc(); // the last one that fits
		mint.alloc();
	}

	#[test]
	fn the_ladder_has_three_rungs() {
		assert_eq!(rung(None, FRESH), Rung::Wait, "never held");
		assert_eq!(rung(Some(Instant::now()), FRESH), Rung::Serve);
		assert_eq!(rung(Some(soft_stale(FRESH)), FRESH), Rung::Refresh);
	}

	/// The shipped freshness is what an unset env gives — the knob is a test's,
	/// not a mount's, and this pins the ten seconds a room really serves for
	/// when nobody dialed it down.
	#[test]
	fn the_shipped_freshness_is_what_an_unset_env_gives() {
		assert!(std::env::var("DACRU_FRESH_MS").is_err());
		assert_eq!(freshness(), FRESH);
	}

	/// A page is a slice of what's held, and the last page is short — no
	/// panics at the end, no clone of the whole listing.
	#[test]
	fn a_listing_pages_without_copying_itself() {
		let rows: Vec<(String, u64)> =
			(0..10).map(|n| (format!("f{n}"), TREE_BIT | n)).collect();
		let listing = Listing::of(rows);
		assert_eq!(listing.page(0, 4).len(), 4);
		assert_eq!(listing.page(8, 4).len(), 2, "the last page is short");
		assert!(listing.page(10, 4).is_empty(), "past the end is empty");
		assert!(listing.page(99, 4).is_empty());
		assert_eq!(listing.page(0, usize::MAX).len(), 10, "no overflow");
		assert_eq!(listing.ino_of("f3"), Some(TREE_BIT | 3));
		assert_eq!(listing.ino_of("nope"), None);
		assert!(Listing::empty().rows.is_empty());
	}

	/// The name rule, with the cap the tree room didn't have (R-low, D1).
	#[test]
	fn a_name_is_a_leaf_and_short_enough_to_be_one() {
		assert!(check_name("photo.jpg").is_ok());
		for bad in ["", ".", "..", "a/b", "a\0b"] {
			assert_eq!(check_name(bad), Err(libc::EINVAL), "{bad:?}");
		}
		assert!(check_name(&"a".repeat(NAME_CAP)).is_ok());
		assert_eq!(
			check_name(&"a".repeat(NAME_CAP + 1)),
			Err(libc::EINVAL),
			"a name no filesystem will hold is refused here, where it can \
			 still be explained"
		);
	}

	/// The bound on dropped files, whichever room takes them (DACRU-4).
	#[test]
	fn the_hold_bounds_one_file_and_all_of_them() {
		let mut hold = Hold::new(16);
		assert_eq!(hold.write(1, 0, b"x"), Err(libc::EPERM), "no buffer open");
		assert_eq!(hold.truncate(1, 4), Err(libc::EPERM));
		hold.start(1);
		assert!(hold.holds(1));
		assert_eq!(hold.write(1, 0, &[7u8; 12]), Ok(12));
		assert_eq!(hold.size(1), Some(12));
		hold.start(2);
		assert_eq!(hold.write(2, 0, &[7u8; 4]), Ok(4), "exactly full is fine");
		assert_eq!(
			hold.write(2, 4, b"x"),
			Err(libc::ENOSPC),
			"the hold is spent across open buffers"
		);
		assert_eq!(hold.truncate(1, 17), Err(libc::EFBIG), "one file past it");
		assert_eq!(
			hold.write(1, u64::MAX, b"x"),
			Err(libc::EFBIG),
			"no overflow"
		);
		assert_eq!(hold.read(1, 0, 3), Some(vec![7, 7, 7]));
		assert_eq!(hold.read(9, 0, 3), None);
		assert_eq!(hold.take(1).map(|b| b.len()), Some(12));
		assert!(!hold.holds(1));
		hold.forget(2);
		assert!(!hold.holds(2));
	}

	/// **P5**: an open file is opened *once*.
	///
	/// The kernel reads a file 128 KiB at a time, and the room used to hold
	/// a path per handle — so a gigabyte off the attic was some eight
	/// thousand `open`s of a file it already had open. The handle answers
	/// every read now, and the last close is what closes it.
	#[test]
	fn an_open_file_is_opened_once_however_many_reads_it_takes() {
		let dir = TmpDir::new("dacru_room", "opened");
		let at = dir.path().join("payload");
		std::fs::write(&at, b"one two three four").unwrap();

		let mut opened = Opened::new();
		let mut faults = 0;
		let read = |opened: &mut Opened, faults: &mut usize, from: u64, size: u32| {
			read_open(opened, 7, from, size, || {
				*faults += 1;
				Ok(at.clone())
			})
		};
		assert_eq!(read(&mut opened, &mut faults, 0, 3).unwrap(), b"one");
		assert_eq!(read(&mut opened, &mut faults, 4, 3).unwrap(), b"two");
		assert_eq!(read(&mut opened, &mut faults, 8, 5).unwrap(), b"three");
		assert_eq!(faults, 1, "the cache was asked once");
		assert_eq!(opened.opens(), 1, "and the file was opened once");
		// A read past the end is what a read past the end is
		assert_eq!(read(&mut opened, &mut faults, 14, 99).unwrap(), b"four");
		assert_eq!(read(&mut opened, &mut faults, 99, 4).unwrap(), b"");

		// The last close lets the handle go
		opened.remove(&7);
		assert!(!opened.contains_key(&7));
		assert_eq!(opened.len(), 0, "nothing is still open");
		// …and the next read opens it again, once
		assert_eq!(read(&mut opened, &mut faults, 0, 3).unwrap(), b"one");
		assert_eq!((faults, opened.opens()), (2, 2));
	}

	/// An eviction can take the file out from under an open handle. The
	/// bytes stay readable through the handle we hold — which is what an
	/// open file *is* — and a handle we no longer hold faults the payload
	/// back in, once, before giving up.
	#[test]
	fn an_evicted_payload_is_faulted_back_in_once() {
		let dir = TmpDir::new("dacru_room", "evicted");
		let at = dir.path().join("payload");
		std::fs::write(&at, b"bytes").unwrap();
		let mut opened = Opened::new();

		// Nothing there and nothing to fault in with: the read gives up
		// after the one retry
		let mut tries = 0;
		let gone = read_open(&mut opened, 7, 0, 5, || {
			tries += 1;
			Ok(dir.path().join("never-landed"))
		});
		assert_eq!(gone, Err(libc::EIO));
		assert_eq!(tries, 2, "one fault, one retry, then EIO");
		assert!(!opened.contains_key(&7), "and nothing is left held");

		// A handle held across an eviction keeps answering
		opened.insert(7, at.clone());
		std::fs::remove_file(&at).unwrap();
		assert_eq!(
			read_open(&mut opened, 7, 0, 5, || panic!("no re-fault needed")).unwrap(),
			b"bytes"
		);
	}

	#[test]
	fn a_slice_of_held_bytes_never_runs_off_the_end() {
		assert_eq!(slice(b"hello", 0, 5), b"hello");
		assert_eq!(slice(b"hello", 3, 99), b"lo");
		assert_eq!(slice(b"hello", 99, 5), b"");
		assert_eq!(slice(b"hello", u64::MAX, u32::MAX), b"");
	}

	/// R7 in one place: a refused op is `Gone`, and it names the entry the
	/// room must forget.
	#[test]
	fn a_settled_pass_folds_into_what_the_room_must_do() {
		let mut queued = HashMap::from([
			("op_landed".to_string(), 11),
			("op_refused".to_string(), 22),
			("op_torn".to_string(), 33),
		]);
		let folds = settle("tree", &mut queued, vec![
			Settled::Landed {
				op: "op_landed".into(),
				id: "babab_dabab".into(),
			},
			Settled::Refused {
				op: "op_refused".into(),
				why: "somebody else holds that name".into(),
			},
			Settled::Unreadable {
				op: "op_torn".into(),
			},
			// An op that named no entry of its own — a mv, an rm
			Settled::Landed {
				op: "op_mv".into(),
				id: "other_id".into(),
			},
		]);
		assert_eq!(folds.len(), 4);
		assert!(queued.is_empty(), "every settled op leaves the map");
		match &folds[0] {
			Fold::Landed { ino, id, .. } => {
				assert_eq!((*ino, id.as_str()), (Some(11), "babab_dabab"))
			},
			_ => panic!("the first one landed"),
		}
		match &folds[1] {
			Fold::Gone { ino, refused, .. } => {
				assert_eq!(*ino, Some(22));
				assert!(refused.is_some(), "a refusal says why");
			},
			_ => panic!("a refused op is gone"),
		}
		match &folds[2] {
			Fold::Gone { ino, refused, .. } => {
				assert_eq!((*ino, refused.is_none()), (Some(33), true));
			},
			_ => panic!("an unreadable line is gone too"),
		}
		match &folds[3] {
			Fold::Landed { ino, .. } => assert_eq!(*ino, None, "a mv names no entry"),
			_ => panic!("the mv landed"),
		}
	}

	/// The errno taxonomy both journaled rooms share.
	#[test]
	fn a_line_that_wont_land_is_enospc_or_eio() {
		use std::io::{Error, ErrorKind};
		// The journal's own quota, and a disk with nothing left: both are
		// "no room", and both say so in the same word
		assert_eq!(
			wont_land(
				"tree",
				"journal a write",
				Error::new(ErrorKind::StorageFull, "the queue is full")
			),
			libc::ENOSPC
		);
		assert_eq!(
			wont_land("tree", "save the file", Error::from(ErrorKind::StorageFull)),
			libc::ENOSPC
		);
		assert_eq!(
			wont_land("dock", "save the photo", Error::from(ErrorKind::NotFound)),
			libc::EIO
		);
		// An IO error that is not about room is not `ENOSPC` — telling a
		// person their disk is full when it isn't is a lie they act on
		assert_eq!(
			wont_land("dock", "save the photo", Error::other("the drive said no")),
			libc::EIO
		);
	}
}
