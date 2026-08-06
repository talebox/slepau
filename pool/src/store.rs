//! The content-addressed blob store on disk.

use std::{
	fs,
	path::{Path, PathBuf},
	process,
	sync::atomic::{AtomicU64, Ordering},
};

use log::warn;

use crate::{seal::Address, PoolError, PoolResult};

/// Disambiguates two threads writing the same address at the same instant;
/// without it they'd race on one `.part` name and rename each other's bytes.
static PART: AtomicU64 = AtomicU64::new(0);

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
			return Ok(address);
		}
		let dir = path.parent().expect("blob path has a parent");
		mkdir(dir)?;
		let part = dir.join(format!(
			"{address}.{}-{}.part",
			process::id(),
			PART.fetch_add(1, Ordering::Relaxed)
		));
		fs::write(&part, bytes).map_err(|e| PoolError::Io(format!("{part:?}: {e}")))?;
		if let Err(e) = fs::rename(&part, &path) {
			fs::remove_file(&part).ok();
			return Err(PoolError::Io(format!("{path:?}: {e}")));
		}
		Ok(address)
	}

	/// Reads a blob and re-hashes it before handing it back — a corrupt blob
	/// is an error at the door, never something a caller tries to unseal.
	pub fn get(&self, address: &Address) -> PoolResult<Vec<u8>> {
		let path = self.path_of(address);
		let bytes = fs::read(&path).map_err(|_| PoolError::NotFound(address.to_string()))?;
		if Address::of(&bytes) != *address {
			return Err(PoolError::Corrupt(address.to_string()));
		}
		Ok(bytes)
	}

	pub fn delete(&self, address: &Address) -> PoolResult<()> {
		let path = self.path_of(address);
		match fs::remove_file(&path) {
			Ok(()) => Ok(()),
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
			Err(e) => Err(PoolError::Io(format!("{path:?}: {e}"))),
		}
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
	pub fn sweep_partials(&self) -> PoolResult<usize> {
		let mut swept = 0;
		for a in read_dir(&self.root)? {
			for b in read_dir(&a)? {
				for blob in read_dir(&b)? {
					if blob.extension().is_some_and(|e| e == "part") {
						fs::remove_file(&blob).ok();
						swept += 1;
					}
				}
			}
		}
		Ok(swept)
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
