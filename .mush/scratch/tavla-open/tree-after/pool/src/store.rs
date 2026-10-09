//! The content-addressed blob store on disk.

use std::{
	fs,
	io::Write,
	path::{Path, PathBuf},
	process,
	sync::atomic::{AtomicU64, Ordering},
	time::{SystemTime, UNIX_EPOCH},
};

use log::warn;

use crate::{PoolError, PoolResult, seal::Address};

/// Disambiguates two threads writing the same file at the same instant;
/// without it they'd race on one `.part` name and rename each other's bytes.
static PART: AtomicU64 = AtomicU64::new(0);

/// How old a `.part` file must be before [`Store::sweep_partials`] reaps it.
/// A live writer holds one for milliseconds; an hour means a second process
/// opening the same pool never reaps a seal in flight.
const PART_STALE_SECS: u64 = 60 * 60;

/// Blobs live at `<root>/blobs/<aa>/<bb>/<address>`, two bytes of fan-out.
/// 65536 leaf directories keeps any one of them small enough that a `readdir`
/// during scrub stays cheap on a spinning disk.
pub struct Store {
	root: PathBuf,
}

impl Store {
	pub fn new(root: impl Into<PathBuf>) -> PoolResult<Self> {
		let root = root.into().join("blobs");
		mkdir(&root)?;
		Ok(Self { root })
	}

	/// A read-only view over an existing `blobs/` tree: nothing is created,
	/// so it works off a write-protected disc. For readers like `verify`;
	/// calling the write half of the API through it is a caller bug.
	pub fn read_only(root: impl Into<PathBuf>) -> Self {
		Self {
			root: root.into().join("blobs"),
		}
	}

	pub fn path_of(&self, address: &Address) -> PathBuf {
		let hex = address.to_hex();
		self.root.join(&hex[0..2]).join(&hex[2..4]).join(&hex)
	}

	/// Is there a blob file at this address? A stat, and only a stat: a
	/// manifest whose chunks are gone answers `true` here and can't restore,
	/// so a caller about to rely on one asks
	/// [`Pool::can_restore`](crate::Pool::can_restore) instead.
	pub fn has(&self, address: &Address) -> bool { self.path_of(address).is_file() }

	pub fn size_of(&self, address: &Address) -> Option<u64> {
		fs::metadata(self.path_of(address)).ok().map(|m| m.len())
	}

	/// When the blob was written, as seconds since the UNIX epoch. The sweep
	/// uses it to leave a snapshot that is still in flight alone.
	pub fn modified_secs(&self, address: &Address) -> Option<u64> {
		modified_secs_of(&fs::metadata(self.path_of(address)).ok()?)
	}

	/// Writes `bytes` under `blake3(bytes)`, returning the address.
	///
	/// The bytes land in a `.part` file that is then renamed, exactly like
	/// kurji's uploads: a crash never leaves a blob that looks complete, and
	/// the rename is atomic within the leaf directory. Re-putting content the
	/// pool already holds is a no-op — which is what makes a first seal
	/// resumable for the price of what's left.
	///
	/// **One blob, its own two barriers.** The seal lane writes thousands
	/// of chunks for one manifest, so it stages them ([`Store::stage`]) and
	/// pays [`Store::barrier`] once instead.
	pub fn put(&self, bytes: &[u8]) -> PoolResult<Address> {
		let address = Address::of(bytes);
		let path = self.path_of(&address);
		if path.is_file() && self.freshen(&address)? {
			return Ok(address);
		}
		mkdir(path.parent().expect("blob path has a parent"))?;
		persist(&part_of(&path), &path, bytes, None)?;
		Ok(address)
	}

	/// [`Store::put`] with the barriers left to the caller — **the seal
	/// lane's chunk write**.
	///
	/// One seal is thousands of chunks and one manifest, and only the
	/// manifest is ordered behind them: the chunk is written and renamed
	/// with no `fsync` of its own, and [`Store::barrier`] makes the whole
	/// seal's chunks durable at once, before the manifest that names them
	/// is written (`Pool::seal_chunks`). What that costs and why it is
	/// sound is on the barrier.
	///
	/// Dedup is [`Store::put`]'s: a chunk the pool already holds is a
	/// [`Store::freshen`] and no write at all — and the seal's barrier
	/// covers it too, so a blob an interrupted earlier seal left staged is
	/// durable before this seal's manifest names it.
	pub(crate) fn stage(&self, bytes: &[u8]) -> PoolResult<Address> {
		// Outside Linux there is no `syncfs` to pay for the lot, so the
		// chunk keeps `put`'s two barriers each and [`Store::barrier`] is
		// a no-op: the lane is correct everywhere, cheap on Linux.
		#[cfg(not(target_os = "linux"))]
		return self.put(bytes);
		#[cfg(target_os = "linux")]
		{
			let address = Address::of(bytes);
			let path = self.path_of(&address);
			if path.is_file() && self.freshen(&address)? {
				return Ok(address);
			}
			mkdir(path.parent().expect("blob path has a parent"))?;
			let part = part_of(&path);
			write_part(&part, bytes, None, false)?;
			rename_part(&part, &path)?;
			#[cfg(test)]
			barriers::staged(&path);
			Ok(address)
		}
	}

	/// **One barrier for a whole seal.** When this returns, every chunk
	/// [`Store::stage`] wrote — its bytes and its name — is on the disk, so
	/// the manifest that names them can be written after it: no crash can
	/// leave a manifest, or a head over one, naming a chunk that never
	/// landed (docs/kurji.md, D3). `Pool::seal_chunks` calls it once, between
	/// the last chunk and the manifest; the lone write keeps its own pair
	/// ([`Store::put`]).
	///
	/// `syncfs` flushes the whole filesystem in one call, and that is the
	/// point: the barrier count, unlike a `fsync` per chunk, does not grow
	/// with the chunk count. Measured on this box, a 100 MB seal of 1328
	/// chunks: 21.4 s of `fsync` before, 0.55 s now. Batching the `fsync`s
	/// instead — write every chunk, then sync them in one pass — was
	/// measured too, at 10.5 s: a file's first `fsync` costs what it costs,
	/// batched or not, and only the per-directory one amortises. `syncfs`
	/// also covers chunks this seal only deduped onto, which fsyncing what
	/// *this* seal wrote would not.
	///
	/// The price is on the box's other writers: a `syncfs` during an upload
	/// waits for whatever a transcode beside it has dirty, and pushes it
	/// out earlier than writeback would have. On a busy box that is the
	/// trade a bounded barrier buys.
	pub(crate) fn barrier(&self) -> PoolResult<()> {
		// No `syncfs` outside Linux: [`Store::stage`] pays `put`'s two
		// barriers per chunk there, so there is nothing left to sync.
		#[cfg(not(target_os = "linux"))]
		return Ok(());
		#[cfg(target_os = "linux")]
		{
			let dir = fs::File::open(&self.root)
				.map_err(|e| PoolError::Io(format!("{:?}: {e}", self.root)))?;
			rustix::fs::syncfs(&dir)
				.map_err(|e| PoolError::Io(format!("{:?}: syncfs: {e}", self.root)))?;
			#[cfg(test)]
			{
				barriers::paid();
				barriers::cover();
			}
			Ok(())
		}
	}

	/// [`Store::put`]'s dedup half, on its own: touch the blob's clock and
	/// say whether it was there to touch.
	///
	/// The sweep's "young blob" gate reads mtime, and a blob a snapshot
	/// just re-referenced must not look abandoned to a gc racing that
	/// snapshot. Under the lock the sweep deletes under
	/// ([`Store::delete_if_abandoned`]), so the touch can't land between
	/// the sweep's look and its delete (POOL-8). `Ok(false)` is a sweep
	/// that got there first — the caller must write the bytes.
	///
	/// Exposed for the seal lane's plaintext cache (docs/ram.md, S3): a
	/// chunk whose address the cache already knows skips zstd+AEAD
	/// entirely, and this is the *only* thing `put` would still have done.
	pub fn freshen(&self, address: &Address) -> PoolResult<bool> {
		let path = self.path_of(address);
		let _hold = DirLock::take(&self.root)?;
		match fs::File::options().append(true).open(&path) {
			Ok(file) => {
				file
					.set_modified(SystemTime::now())
					.map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?;
				Ok(true)
			},
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
			Err(e) => Err(PoolError::Io(format!("{path:?}: {e}"))),
		}
	}

	/// Deletes `address` if it is still older than `grace_secs` at `now` —
	/// the sweep's second look, under the lock a [`Store::put`] touch takes,
	/// so a blob a snapshot re-referenced between the first look and this
	/// one is young here and stays (POOL-8). `Some(bytes)` when it went. A
	/// clock that can't be read is young, exactly as on the first look: an
	/// I/O hiccup raises the bar for deletion, never lowers it.
	pub fn delete_if_abandoned(
		&self,
		address: &Address,
		now: u64,
		grace_secs: u64,
	) -> PoolResult<Option<u64>> {
		let path = self.path_of(address);
		let _hold = DirLock::take(&self.root)?;
		let Ok(meta) = fs::metadata(&path) else {
			return Ok(None);
		};
		let young =
			modified_secs_of(&meta).is_none_or(|secs| now.saturating_sub(secs) < grace_secs);
		if young {
			return Ok(None);
		}
		remove_ok(&path)?;
		Ok(Some(meta.len()))
	}

	/// Reads a blob and re-hashes it before handing it back — a corrupt blob
	/// is an error at the door, never something a caller tries to unseal.
	pub fn get(&self, address: &Address) -> PoolResult<Vec<u8>> {
		let path = self.path_of(address);
		// Absent and unreadable are different answers: a permissions error or
		// a dying disk must not read as "not found" to a restore or a scrub.
		let bytes = fs::read(&path).map_err(|e| match e.kind() {
			std::io::ErrorKind::NotFound => PoolError::NotFound(address.to_string()),
			_ => PoolError::Io(format!("{path:?}: {e}")),
		})?;
		if Address::of(&bytes) != *address {
			return Err(PoolError::Corrupt(address.to_string()));
		}
		Ok(bytes)
	}

	pub fn delete(&self, address: &Address) -> PoolResult<()> {
		remove_ok(&self.path_of(address))
	}

	/// Whether the store holds any blob at all — the first one found is
	/// the answer, so an estate-sized pool doesn't pay for a full walk.
	pub fn has_any(&self) -> PoolResult<bool> {
		for a in read_dir(&self.root)? {
			for b in read_dir(&a)? {
				let any = read_dir(&b)?
					.iter()
					.any(|p| p.extension().is_none_or(|e| e != "part") && p.is_file());
				if any {
					return Ok(true);
				}
			}
		}
		Ok(false)
	}

	/// Every address the store holds. Names that don't parse as an address
	/// are skipped and logged rather than fatal — a pool folder is a place
	/// humans occasionally drop things.
	pub fn addresses(&self) -> PoolResult<Vec<Address>> {
		let mut out = vec![];
		for a in read_dir(&self.root)? {
			for b in read_dir(&a)? {
				for blob in read_dir(&b)? {
					let Some(name) = blob.file_name().and_then(|n| n.to_str()) else {
						continue;
					};
					if name.ends_with(".part") {
						continue;
					}
					match name.parse() {
						Ok(address) => out.push(address),
						Err(_) => warn!("Ignoring '{name}', not an address, in {b:?}"),
					}
				}
			}
		}
		Ok(out)
	}

	/// Reaps `.part` leftovers from a crash. Cheap; call it at pool open.
	pub fn sweep_partials(&self) -> PoolResult<usize> { sweep_partials_in(&self.root, 2) }
}

fn modified_secs_of(meta: &fs::Metadata) -> Option<u64> {
	meta
		.modified()
		.ok()?
		.duration_since(UNIX_EPOCH)
		.ok()
		.map(|d| d.as_secs())
}

/// Reaps stale `.part` leftovers in `dir` and `depth` levels of folders
/// below it. Every atomic write in the crate leaves one when it dies
/// mid-flight — a blob, a head, a small ledger — so the pool sweeps its
/// whole folder at open ([`crate::Pool::open_at`]); `keys/` is not the
/// pool's folder and is left alone.
///
/// Only parts old enough ([`PART_STALE_SECS`]) that no live writer can
/// still own them: a CLI opening the pool beside the running service
/// must not reap a seal in flight and error its rename.
pub(crate) fn sweep_partials_in(dir: &Path, depth: usize) -> PoolResult<usize> {
	let mut swept = 0;
	for path in read_dir(dir)? {
		if path.is_dir() {
			if depth > 0 {
				swept += sweep_partials_in(&path, depth - 1)?;
			}
		} else if path.extension().is_some_and(|e| e == "part") && is_stale(&path) {
			fs::remove_file(&path).ok();
			swept += 1;
		}
	}
	Ok(swept)
}

fn is_stale(part: &Path) -> bool {
	fs::metadata(part)
		.and_then(|m| m.modified())
		.ok()
		.and_then(|t| t.elapsed().ok())
		.is_none_or(|age| age.as_secs() > PART_STALE_SECS)
}

/// Writes `bytes` to `part`, fsyncs, renames onto `path`, then fsyncs the
/// parent directory — the rename is never durable before the bytes are, so
/// power loss can't leave a file that looks complete. The one atomic-write
/// implementation in the crate; blobs, heads, ledgers and keys all come
/// through here. The seal lane's chunk half is [`Store::stage`]: the same
/// [`write_part`] and [`rename_part`], and one [`Store::barrier`] for the
/// whole seal instead of these two per chunk.
///
/// `mode` (unix) is set at creation, so a secret is never readable under the
/// process umask, not even for the moment before a chmod.
pub(crate) fn persist(
	part: &Path,
	path: &Path,
	bytes: &[u8],
	mode: Option<u32>,
) -> PoolResult<()> {
	write_part(part, bytes, mode, true)?;
	rename_part(part, path)?;
	// The rename has to reach the disk too, or a power cut can forget the
	// file ever had its final name.
	#[cfg(unix)]
	if let Some(dir) = path.parent() {
		fs::File::open(dir)
			.and_then(|d| d.sync_all())
			.map_err(|e| PoolError::Io(format!("{dir:?}: {e}")))?;
		#[cfg(test)]
		barriers::paid();
	}
	#[cfg(test)]
	barriers::durable(path);
	Ok(())
}

/// Opens `part`, writes `bytes` into it, and — when `sync` — fsyncs it: the
/// lone write's own file barrier, which the seal lane leaves to the seal's
/// [`Store::barrier`]. A failed write takes the part with it.
///
/// `mode` (unix) is set at creation, so a secret is never readable under the
/// process umask, not even for the moment before a chmod.
fn write_part(
	part: &Path,
	bytes: &[u8],
	mode: Option<u32>,
	sync: bool,
) -> PoolResult<()> {
	// A leftover part keeps its old permissions through `create(true)`, so
	// it must not be reused when a mode matters.
	if mode.is_some() {
		fs::remove_file(part).ok();
	}
	let mut options = fs::File::options();
	options.write(true).create(true).truncate(true);
	#[cfg(unix)]
	{
		use std::os::unix::fs::OpenOptionsExt;
		if let Some(mode) = mode {
			options.mode(mode);
		}
	}
	#[cfg(not(unix))]
	let _ = mode;
	let written = options.open(part).and_then(|mut file| {
		file.write_all(bytes)?;
		if sync { file.sync_all() } else { Ok(()) }
	});
	if let Err(e) = written {
		fs::remove_file(part).ok();
		return Err(PoolError::Io(format!("{part:?}: {e}")));
	}
	#[cfg(test)]
	if sync {
		barriers::paid();
	}
	Ok(())
}

/// Renames a finished `part` onto `path`; a failed rename takes the part
/// with it.
fn rename_part(part: &Path, path: &Path) -> PoolResult<()> {
	if let Err(e) = fs::rename(part, path) {
		fs::remove_file(part).ok();
		return Err(PoolError::Io(format!("{path:?}: {e}")));
	}
	Ok(())
}

/// `.part`-then-rename beside `path`, for the small JSON files.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> PoolResult<()> {
	persist(&part_of(path), path, bytes, None)
}

/// A temp name beside `path` that no other writer — thread or process —
/// can be using: `<name>.<pid>-<n>.part`.
///
/// Two processes over one pool are a supported workflow (the CLI beside
/// the running service), and a part named after its target alone was one
/// temp file for both of them: each truncated the other's bytes, one
/// renamed a half-written file into place, and the other's rename found
/// nothing to rename. Every writer gets its own; readers skip `*.part`.
pub fn part_of(path: &Path) -> PathBuf {
	let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
	path.with_file_name(format!(
		"{name}.{}-{}.part",
		process::id(),
		PART.fetch_add(1, Ordering::Relaxed)
	))
}

/// An exclusive `flock` on a directory, held until dropped.
///
/// Advisory, and per open file description: every taker opens its own
/// descriptor, so two `Pool`s over one folder — the CLI beside the service
/// — exclude each other exactly as two processes do. It reaches across
/// processes, which is the half an in-process mutex can't; the mutex is
/// still taken first, because two threads sharing one process and one
/// folder would otherwise pay an `open` per write to find each other.
///
/// Three folders, three locks, each held for one short critical section
/// and never across a wait on another:
///
/// - the **pool root** — a head write ([`crate::head::Heads`]), the heal
///   ledger's fold ([`crate::Pool::heal`]), the enrolled record
///   ([`crate::head::ENROLLED_FILE`]);
/// - **`blobs/`** — a dedup touch in [`Store::put`] against the sweep's
///   second look ([`Store::delete_if_abandoned`]), its own lock so a seal's
///   thousands of touches never queue behind a head write;
/// - the **binary's folder** — a flip and the boot state
///   ([`crate::release::Updater`]);
/// - **`fed/`** — the record's room, by `common::federation`.
///
/// Per open file description means a second `open` in the *same* process
/// blocks too, so a locked method never calls another locked one.
pub struct DirLock {
	/// Dropping the descriptor releases the lock; nothing reads it.
	#[cfg(unix)]
	_file: fs::File,
}

impl DirLock {
	/// Waits for the lock.
	pub fn take(dir: &Path) -> PoolResult<Self> {
		Self::lock(dir, true).map(|held| held.expect("a blocking flock returns held"))
	}

	/// `None` when somebody else holds it — a repair that can wait for the
	/// next writer, rather than a write that must happen now.
	pub fn try_take(dir: &Path) -> PoolResult<Option<Self>> { Self::lock(dir, false) }

	#[cfg(unix)]
	fn lock(dir: &Path, wait: bool) -> PoolResult<Option<Self>> {
		use rustix::fs::{FlockOperation, flock};
		let file = fs::File::open(dir).map_err(|e| PoolError::Io(format!("{dir:?}: {e}")))?;
		let op = if wait {
			FlockOperation::LockExclusive
		} else {
			FlockOperation::NonBlockingLockExclusive
		};
		match flock(&file, op) {
			Ok(()) => Ok(Some(Self { _file: file })),
			Err(rustix::io::Errno::WOULDBLOCK) if !wait => Ok(None),
			Err(e) => Err(PoolError::Io(format!("{dir:?}: flock: {e}"))),
		}
	}

	#[cfg(not(unix))]
	fn lock(_dir: &Path, _wait: bool) -> PoolResult<Option<Self>> { Ok(Some(Self {})) }
}

/// `remove_file` where "already gone" is success.
pub(crate) fn remove_ok(path: &Path) -> PoolResult<()> {
	match fs::remove_file(path) {
		Ok(()) => Ok(()),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
		Err(e) => Err(PoolError::Io(format!("{path:?}: {e}"))),
	}
}

pub(crate) fn mkdir(path: &Path) -> PoolResult<()> {
	fs::create_dir_all(path).map_err(|e| PoolError::Io(format!("{path:?}: {e}")))
}

/// `read_dir` that yields paths and treats a missing directory as empty.
pub(crate) fn read_dir(path: &Path) -> PoolResult<Vec<PathBuf>> {
	let entries = match fs::read_dir(path) {
		Ok(v) => v,
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
		Err(e) => return Err(PoolError::Io(format!("{path:?}: {e}"))),
	};
	Ok(entries.flatten().map(|e| e.path()).collect())
}

/// **The barrier seam.** Every durability barrier the store pays — one
/// `fsync` of a file or a directory, one `syncfs` — is counted here, and
/// every path is stamped with the count at which its bytes and name became
/// durable. Two cells read that back, and neither is visible from outside
/// the store: that a seal pays one barrier however many chunks it has, and
/// that the manifest naming them is written after they are durable
/// (docs/kurji.md, D3).
///
/// Per thread, because a test's siblings seal in parallel in one process
/// and a counter they shared would answer for their seals too. Last in the
/// file: the items above are the store, and clippy is right that a test
/// module on top of them reads as if the rest belonged to it.
#[cfg(test)]
pub(crate) mod barriers {
	use std::{
		cell::{Cell, RefCell},
		collections::BTreeMap,
		path::{Path, PathBuf},
	};

	thread_local! {
		/// Barriers paid on this thread.
		static COUNT: Cell<u64> = const { Cell::new(0) };
		/// Paths staged (written, not yet durable), oldest first.
		static PENDING: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
		/// The barrier count each path was durable at.
		static DURABLE_AT: RefCell<BTreeMap<PathBuf, u64>> =
			const { RefCell::new(BTreeMap::new()) };
	}

	/// One more barrier: an `fsync`, a directory `fsync`, or a `syncfs`.
	pub(crate) fn paid() { COUNT.with(|c| c.set(c.get() + 1)); }

	/// Barriers paid on this thread since the process started.
	pub(crate) fn count() -> u64 { COUNT.with(Cell::get) }

	/// `path` was written without a barrier of its own: the next one covers
	/// it ([`cover`]).
	pub(crate) fn staged(path: &Path) {
		PENDING.with(|p| p.borrow_mut().push(path.to_path_buf()));
	}

	/// `path`'s bytes *and* its name are on the disk, as of now.
	pub(crate) fn durable(path: &Path) {
		let at = count();
		DURABLE_AT.with(|d| d.borrow_mut().insert(path.to_path_buf(), at));
	}

	/// Cover every path staged since the last barrier: they are durable as of
	/// now.
	pub(crate) fn cover() {
		for path in PENDING.with(|p| std::mem::take(&mut *p.borrow_mut())) {
			durable(&path);
		}
	}

	/// The barrier count when `path` became durable, `None` if it never did.
	pub(crate) fn durable_at(path: &Path) -> Option<u64> {
		DURABLE_AT.with(|d| d.borrow().get(path).copied())
	}
}
