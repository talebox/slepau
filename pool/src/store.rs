//! The content-addressed blob store on disk.

use std::{
	fs,
	io::Write,
	path::{Path, PathBuf},
	process,
	sync::atomic::{AtomicU64, Ordering},
	time::SystemTime,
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

	pub fn has(&self, address: &Address) -> bool { self.path_of(address).is_file() }

	pub fn size_of(&self, address: &Address) -> Option<u64> {
		fs::metadata(self.path_of(address)).ok().map(|m| m.len())
	}

	/// When the blob was written, as seconds since the UNIX epoch. The sweep
	/// uses it to leave a snapshot that is still in flight alone.
	pub fn modified_secs(&self, address: &Address) -> Option<u64> {
		fs::metadata(self.path_of(address))
			.ok()?
			.modified()
			.ok()?
			.duration_since(std::time::UNIX_EPOCH)
			.ok()
			.map(|d| d.as_secs())
	}

	/// Writes `bytes` under `blake3(bytes)`, returning the address.
	///
	/// The bytes land in a `.part` file that is then renamed, exactly like
	/// media's uploads: a crash never leaves a blob that looks complete, and
	/// the rename is atomic within the leaf directory. Re-putting content the
	/// pool already holds is a no-op — which is what makes a first seal
	/// resumable for the price of what's left.
	pub fn put(&self, bytes: &[u8]) -> PoolResult<Address> {
		let address = Address::of(bytes);
		let path = self.path_of(&address);
		if path.is_file() {
			// A dedup hit still refreshes the clock: the sweep's "young blob"
			// gate reads mtime, and a blob a snapshot just re-referenced must
			// not look abandoned to a gc racing that snapshot.
			fs::File::options()
				.append(true)
				.open(&path)
				.and_then(|f| f.set_modified(SystemTime::now()))
				.map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?;
			return Ok(address);
		}
		mkdir(path.parent().expect("blob path has a parent"))?;
		persist(&part_of(&path), &path, bytes, None)?;
		Ok(address)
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
	///
	/// Only parts old enough ([`PART_STALE_SECS`]) that no live writer can
	/// still own them: a CLI opening the pool beside the running service
	/// must not reap a seal in flight and error its rename.
	pub fn sweep_partials(&self) -> PoolResult<usize> {
		let mut swept = 0;
		for a in read_dir(&self.root)? {
			for b in read_dir(&a)? {
				for blob in read_dir(&b)? {
					if blob.extension().is_some_and(|e| e == "part") && is_stale(&blob) {
						fs::remove_file(&blob).ok();
						swept += 1;
					}
				}
			}
		}
		Ok(swept)
	}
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
/// through here.
///
/// `mode` (unix) is set at creation, so a secret is never readable under the
/// process umask, not even for the moment before a chmod.
pub(crate) fn persist(
	part: &Path,
	path: &Path,
	bytes: &[u8],
	mode: Option<u32>,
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
		file.sync_all()
	});
	if let Err(e) = written {
		fs::remove_file(part).ok();
		return Err(PoolError::Io(format!("{part:?}: {e}")));
	}
	if let Err(e) = fs::rename(part, path) {
		fs::remove_file(part).ok();
		return Err(PoolError::Io(format!("{path:?}: {e}")));
	}
	// The rename has to reach the disk too, or a power cut can forget the
	// file ever had its final name.
	#[cfg(unix)]
	if let Some(dir) = path.parent() {
		fs::File::open(dir)
			.and_then(|d| d.sync_all())
			.map_err(|e| PoolError::Io(format!("{dir:?}: {e}")))?;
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
pub(crate) fn part_of(path: &Path) -> PathBuf {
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
pub(crate) struct DirLock {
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
