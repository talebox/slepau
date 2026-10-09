//! **Where a family's bytes live.** One directory per family, named by the
//! root public key in hex — the canonical ID; a spoken name is display-only
//! and a 32-bit fingerprint can collide, so it never names a directory.
//!
//! The layout the core, the app and dacru all share (`docs/family_client.md`,
//! "What a client stores"):
//!
//! ```text
//! <data>/device.key                        one per install (unchanged)
//! <data>/families.json                     [{root, name, last?}] — display order
//! <data>/families/<hex root>/family.json   {doc, sig, root, epoch, digest, fetched_at}
//! <data>/families/<hex root>/token         the session (owner-only)
//! <data>/families/<hex root>/journal       the queue
//! <data>/families/<hex root>/              cache.json, reach.json, pocket/, spool/,
//!                                          deletes.json, media_blobs/, notices.json,
//!                                          kurji_cache.json, tavla_cache.json,
//!                                          tavla_mirror.json
//! ```
//!
//! The device key is deliberately above `families/`: one install is one
//! device in every family it holds. Everything else is per family, so two
//! families never read each other's queue, token or cache.
//!
//! Every write here is the house dance: a sibling `.tmp`, fill, fsync, rename
//! over the old name, fsync the directory. A crash mid-write leaves the
//! previous file whole — which is what makes a torn `family.json` a re-fetch
//! and never a wrong family.
//!
//! The cache hands back a record only after [`SignedRecord::verify`] proves
//! it under the asked key; anything else (missing, torn, another family's
//! bytes, metadata that disagrees with the bytes) is `None`, exactly as if
//! nothing were cached. The next contact re-fetches.

use std::{
	fs,
	io::{self, Write},
	path::{Path, PathBuf},
};

use log::warn;
use serde::{Deserialize, Serialize};

use crate::{
	record::{Record, SignedRecord, family_name},
	secret::FileToken,
};

/// One family in `families.json`: the root, the spoken name, and when it was
/// last switched to. The list is display order; the active family is the one
/// with the newest `last`, and ties (or a list where nobody has a timestamp
/// yet) resolve to the **last** entry — where [`Store::switch`] puts the one
/// just chosen.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct IndexEntry {
	#[serde(with = "hex::serde")]
	pub root: [u8; 32],
	pub name: String,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub last: Option<u64>,
}

/// What the cache hands back once its bytes have proven themselves under the
/// asked key: the record verbatim, the projection a dialer reads, and when
/// the bytes were fetched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cached {
	pub signed: SignedRecord,
	pub record: Record,
	pub fetched_at: u64,
}

/// The per-install data directory, opened. Holds no in-memory index, so two
/// handles never disagree about what is on disk.
#[derive(Clone, Debug)]
pub struct Store {
	data: PathBuf,
}

impl Store {
	/// Opens (and creates, if needed) the data directory. Reading the index
	/// is [`Self::families`]'s job and tolerates its absence — a fresh
	/// install has no `families.json` yet.
	pub fn open(data: impl Into<PathBuf>) -> Result<Self, StoreError> {
		let data = data.into();
		fs::create_dir_all(&data).map_err(|err| StoreError::Io {
			path: data.clone(),
			err,
		})?;
		Ok(Self { data })
	}

	pub fn data(&self) -> &Path { &self.data }

	pub fn index_path(&self) -> PathBuf { self.data.join("families.json") }

	/// The device key's home — above `families/`, one identity per install.
	pub fn device_key_path(&self) -> PathBuf { self.data.join("device.key") }

	/// The index as held on disk. A missing file is an empty list; a corrupt
	/// one is an empty list and a warning, so a torn index heals on the next
	/// [`Self::switch`] rather than wedging the app.
	pub fn families(&self) -> Vec<IndexEntry> {
		let path = self.index_path();
		let text = match fs::read_to_string(&path) {
			Ok(text) => text,
			Err(err) if err.kind() == io::ErrorKind::NotFound => return Vec::new(),
			Err(err) => {
				warn!("Ignoring the family index at {}: {err}", path.display());
				return Vec::new();
			},
		};
		match serde_json::from_str(&text) {
			Ok(entries) => entries,
			Err(err) => {
				warn!("Ignoring the family index at {}: {err}", path.display());
				Vec::new()
			},
		}
	}

	/// The active family: the newest `last`, ties to the later entry.
	pub fn active(&self) -> Option<IndexEntry> {
		self
			.families()
			.into_iter()
			.enumerate()
			.max_by_key(|(at, entry)| (entry.last, *at))
			.map(|(_, entry)| entry)
	}

	/// Chooses a family: adds it if the key is new, moves it to the end of
	/// the display order, and stamps `last`. Adding a family is a key, never
	/// a server — nothing here is trusted; the record still verifies.
	pub fn switch(&self, root: &[u8; 32]) -> Result<IndexEntry, StoreError> {
		let entry = IndexEntry {
			root: *root,
			name: family_name(root),
			last: Some(now_secs()),
		};
		let mut entries = self.families();
		entries.retain(|held| held.root != *root);
		entries.push(entry.clone());
		write_json_atomic(&self.index_path(), &entries)?;
		Ok(entry)
	}

	/// `families/<hex root>`, created when a write needs it.
	pub fn family_dir(&self, root: &[u8; 32]) -> PathBuf {
		self.data.join("families").join(hex::encode(root))
	}

	pub fn record_path(&self, root: &[u8; 32]) -> PathBuf {
		self.family_dir(root).join("family.json")
	}

	pub fn token_path(&self, root: &[u8; 32]) -> PathBuf {
		self.family_dir(root).join("token")
	}

	/// The session file, owner-only, where `conn` and the app look for it.
	pub fn token(&self, root: &[u8; 32]) -> FileToken {
		FileToken::new(self.token_path(root))
	}

	pub fn journal_path(&self, root: &[u8; 32]) -> PathBuf {
		self.family_dir(root).join("journal")
	}

	pub fn cache_path(&self, root: &[u8; 32]) -> PathBuf {
		self.family_dir(root).join("cache.json")
	}

	pub fn reach_path(&self, root: &[u8; 32]) -> PathBuf {
		self.family_dir(root).join("reach.json")
	}

	pub fn pocket_dir(&self, root: &[u8; 32]) -> PathBuf {
		self.family_dir(root).join("pocket")
	}

	pub fn spool_dir(&self, root: &[u8; 32]) -> PathBuf {
		self.family_dir(root).join("spool")
	}

	pub fn deletes_path(&self, root: &[u8; 32]) -> PathBuf {
		self.family_dir(root).join("deletes.json")
	}

	pub fn media_blobs_dir(&self, root: &[u8; 32]) -> PathBuf {
		self.family_dir(root).join("media_blobs")
	}

	pub fn notices_path(&self, root: &[u8; 32]) -> PathBuf {
		self.family_dir(root).join("notices.json")
	}

	pub fn kurji_cache_path(&self, root: &[u8; 32]) -> PathBuf {
		self.family_dir(root).join("kurji_cache.json")
	}

	pub fn tavla_cache_path(&self, root: &[u8; 32]) -> PathBuf {
		self.family_dir(root).join("tavla_cache.json")
	}

	/// What this device has of each of tavla's conversations, per family —
	/// the app's mirror, not the browser-side cache beside it.
	pub fn tavla_mirror_path(&self, root: &[u8; 32]) -> PathBuf {
		self.family_dir(root).join("tavla_mirror.json")
	}

	/// The cached record, if one is held that **verifies under `root`**. A
	/// wrong, torn or another family's file is `None`, never an error and
	/// never booted: the next contact re-fetches.
	pub fn cached(&self, root: &[u8; 32]) -> Option<Cached> {
		let path = self.record_path(root);
		let text = match fs::read_to_string(&path) {
			Ok(text) => text,
			Err(err) => {
				if err.kind() != io::ErrorKind::NotFound {
					warn!("Couldn't read the record cache {}: {err}", path.display());
				}
				return None;
			},
		};
		let held: CachedRecord = match serde_json::from_str(&text) {
			Ok(held) => held,
			Err(err) => {
				warn!("Ignoring the record cache {}: {err}", path.display());
				return None;
			},
		};
		let signed = held.signed();
		let record = match signed.verify(root) {
			Ok(record) => record,
			Err(err) => {
				warn!("Ignoring the record cache {}: {err}", path.display());
				return None;
			},
		};
		if held.epoch != record.epoch || held.digest != signed.digest() {
			warn!(
				"Ignoring the record cache {}: its filed epoch or digest disagrees \
				 with its bytes.",
				path.display()
			);
			return None;
		}
		Some(Cached {
			signed,
			record,
			fetched_at: held.fetched_at,
		})
	}

	/// Writes the record down, atomically, as [`Cached`]. The epoch and
	/// digest are computed from the bytes, not supplied by the caller, so
	/// the file can never fence against numbers its own record doesn't say.
	pub fn save_record(
		&self,
		root: &[u8; 32],
		signed: &SignedRecord,
		record: &Record,
	) -> Result<Cached, StoreError> {
		let held = CachedRecord::of(signed, record, now_secs());
		write_json_atomic(&self.record_path(root), &held)?;
		Ok(Cached {
			signed: signed.clone(),
			record: record.clone(),
			fetched_at: held.fetched_at,
		})
	}
}

/// `family.json`'s on-disk shape: the signed bytes verbatim, so the record
/// can be exported, mailed or re-served later, plus what the fence needs
/// without a re-parse.
#[derive(Serialize, Deserialize)]
struct CachedRecord {
	doc: String,
	#[serde(with = "hex::serde")]
	sig: [u8; 64],
	#[serde(with = "hex::serde")]
	root: [u8; 32],
	epoch: u64,
	#[serde(with = "hex::serde")]
	digest: [u8; 32],
	fetched_at: u64,
}

impl CachedRecord {
	fn of(signed: &SignedRecord, record: &Record, fetched_at: u64) -> Self {
		Self {
			doc: signed.doc.clone(),
			sig: signed.sig,
			root: signed.root,
			epoch: record.epoch,
			digest: signed.digest(),
			fetched_at,
		}
	}

	fn signed(&self) -> SignedRecord {
		SignedRecord {
			doc: self.doc.clone(),
			root: self.root,
			sig: self.sig,
		}
	}
}

/// Why the store refused. Kinds, because the caller decides whether a store
/// failure is fatal or a log line; the `Display` is what a person reads.
#[derive(Debug)]
pub enum StoreError {
	/// A file couldn't be read, written or renamed.
	Io { path: PathBuf, err: io::Error },
	/// A file that should be JSON didn't serialize or parse.
	Json {
		path: PathBuf,
		err: serde_json::Error,
	},
}

impl std::fmt::Display for StoreError {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		match self {
			Self::Io { path, err } => {
				write!(
					f,
					"The family store couldn't use {}: {err}.",
					path.display()
				)
			},
			Self::Json { path, err } => {
				write!(
					f,
					"The family store couldn't read {}: {err}.",
					path.display()
				)
			},
		}
	}
}

/// Writes a value as compact JSON through [`write_atomic`].
pub(super) fn write_json_atomic<T: Serialize>(
	path: &Path,
	value: &T,
) -> Result<(), StoreError> {
	let text = serde_json::to_string(value).map_err(|err| StoreError::Json {
		path: path.to_path_buf(),
		err,
	})?;
	write_atomic(path, text.as_bytes())
}

/// The house write: a sibling `.tmp`, fill, fsync, rename, fsync the folder.
/// A reader ever sees the old file or the new one, never a torn one — the one
/// spelling every whole-file write in the app uses beside this crate's own
/// ([`crate::cache`], [`crate::journal`], `client::secret`).
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
	write_atomic_with(path, |file| file.write_all(bytes))
}

/// [`write_atomic`] with the bytes supplied by `fill`, so a test can make
/// the write die halfway and look at what is left.
pub(super) fn write_atomic_with(
	path: &Path,
	fill: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> Result<(), StoreError> {
	if let Some(dir) = path.parent()
		&& !dir.as_os_str().is_empty()
	{
		fs::create_dir_all(dir).map_err(|err| StoreError::Io {
			path: dir.to_path_buf(),
			err,
		})?;
	}
	let tmp = tmp_path(path);
	let filled = fs::File::create(&tmp).and_then(|mut file| {
		fill(&mut file)?;
		file.sync_all()
	});
	if let Err(err) = filled {
		// Nothing half-written stays beside the good file.
		fs::remove_file(&tmp).ok();
		return Err(StoreError::Io { path: tmp, err });
	}
	fs::rename(&tmp, path).map_err(|err| StoreError::Io {
		path: path.to_path_buf(),
		err,
	})?;
	if let Some(dir) = path.parent()
		&& let Ok(dir) = fs::File::open(dir)
	{
		dir.sync_all().ok();
	}
	Ok(())
}

/// `<name>.tmp`, a sibling so the rename stays inside one filesystem — the
/// same spelling `client::secret` and `client::cache` use.
pub(super) fn tmp_path(path: &Path) -> PathBuf {
	let mut name = path.file_name().unwrap_or_default().to_os_string();
	name.push(".tmp");
	path.with_file_name(name)
}

/// Unix seconds, or 0 for a clock before the epoch. Only ever a display
/// stamp and a tiebreak for the index; nothing fences on it.
fn now_secs() -> u64 {
	std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map(|elapsed| elapsed.as_secs())
		.unwrap_or(0)
}
