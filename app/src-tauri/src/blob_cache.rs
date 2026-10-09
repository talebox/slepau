//! A capped disk cache for media bytes.
//!
//! Media content is the ideal thing to cache: it is content-addressed
//! (media dedups uploads by blake3) and a version's bytes never change
//! under their URL. So the answer to "can I see that photo offline?" is a
//! plain LRU: viewed bytes go in, oldest-viewed go out when the cap is
//! reached, and an unreachable node answers from here.
//!
//! Two files per entry — `<key-hash>.meta` (JSON: the key and its
//! content-type) and `<key-hash>.bin` (the bytes) — with the `.bin`'s mtime
//! as the recency the eviction reads. Losing any of it costs a round trip,
//! never data, exactly like `client::cache`.

use std::{fs, path::PathBuf, time::SystemTime};

use log::{debug, warn};
use serde::{Deserialize, Serialize};

/// How much media the app keeps for offline viewing.
const CAP: u64 = 256 * 1024 * 1024;
/// Bigger than this is a video or an original, and one of them would evict
/// half the cache for a single view.
pub const ENTRY_MAX: usize = 32 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Meta {
	key: String,
	content_type: String,
}

pub struct BlobCache {
	dir: PathBuf,
}

impl BlobCache {
	/// A cache under `dir`. Nothing is created until the first `put`.
	pub fn new(dir: PathBuf) -> Self { Self { dir } }

	fn paths(&self, key: &str) -> (PathBuf, PathBuf) {
		let name = format!("{:016x}", crate::core::fnv1a(key));
		(
			self.dir.join(format!("{name}.meta")),
			self.dir.join(format!("{name}.bin")),
		)
	}

	/// The bytes and their content-type, if we hold them. Reading is a use,
	/// so it refreshes the entry's place in the eviction order.
	pub fn get(&self, key: &str) -> Option<(String, Vec<u8>)> {
		let (meta_path, bin_path) = self.paths(key);
		let meta: Meta = serde_json::from_str(&fs::read_to_string(meta_path).ok()?).ok()?;
		// A hash collision must not hand back somebody else's photo
		if meta.key != key {
			return None;
		}
		let bytes = fs::read(&bin_path).ok()?;
		if let Ok(file) = fs::File::open(&bin_path) {
			file.set_modified(SystemTime::now()).ok();
		}
		Some((meta.content_type, bytes))
	}

	/// The local file holding `key`'s bytes, if we have them — and only if the
	/// `.bin` is really there: a `.meta` pointing at nothing reads as a miss,
	/// the same as [`Self::get`]. What a notification's picture points at.
	pub fn path(&self, key: &str) -> Option<PathBuf> {
		let (meta_path, bin_path) = self.paths(key);
		let meta: Meta = serde_json::from_str(&fs::read_to_string(meta_path).ok()?).ok()?;
		(meta.key == key && bin_path.exists()).then_some(bin_path)
	}

	/// Stores the bytes, then evicts oldest-first past [`CAP`].
	pub fn put(&self, key: &str, content_type: &str, bytes: &[u8]) {
		if bytes.len() > ENTRY_MAX {
			return;
		}
		if let Err(err) = fs::create_dir_all(&self.dir) {
			warn!("No media cache at {}: {err}", self.dir.display());
			return;
		}
		let (meta_path, bin_path) = self.paths(key);
		let meta = Meta {
			key: key.into(),
			content_type: content_type.into(),
		};
		// Bytes first: a `.meta` pointing at nothing reads as a miss, the
		// other way round would answer with an empty photo.
		if fs::write(&bin_path, bytes)
			.and_then(|_| {
				fs::write(&meta_path, serde_json::to_string(&meta).unwrap_or_default())
			})
			.is_err()
		{
			fs::remove_file(&bin_path).ok();
			fs::remove_file(&meta_path).ok();
			return;
		}
		debug!("Kept {} bytes of {key} for offline.", bytes.len());
		self.evict();
	}

	/// Drops oldest entries until the cache fits the cap again.
	fn evict(&self) {
		let Ok(dir) = fs::read_dir(&self.dir) else {
			return;
		};
		// (mtime, size, bin path) per entry, oldest first
		let mut entries: Vec<(SystemTime, u64, PathBuf)> = dir
			.flatten()
			.filter(|e| e.path().extension().is_some_and(|x| x == "bin"))
			.filter_map(|e| {
				let meta = e.metadata().ok()?;
				Some((meta.modified().ok()?, meta.len(), e.path()))
			})
			.collect();
		let mut total: u64 = entries.iter().map(|(_, len, _)| len).sum();
		if total <= CAP {
			return;
		}
		entries.sort_by_key(|(mtime, ..)| *mtime);
		for (_, len, bin) in entries {
			if total <= CAP {
				break;
			}
			fs::remove_file(&bin).ok();
			fs::remove_file(bin.with_extension("meta")).ok();
			total = total.saturating_sub(len);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn tmp() -> PathBuf {
		let dir = std::env::temp_dir().join(format!(
			"talebox_blob_cache_{}_{}",
			std::process::id(),
			std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.unwrap()
				.as_nanos()
		));
		fs::create_dir_all(&dir).unwrap();
		dir
	}

	#[test]
	fn a_stored_blob_answers_with_its_type() {
		let cache = BlobCache::new(tmp());
		cache.put("/kurji/kurji/babab_dabab?max=500", "image/webp", b"bytes");
		let (mime, bytes) = cache.get("/kurji/kurji/babab_dabab?max=500").unwrap();
		assert_eq!(
			(mime.as_str(), bytes.as_slice()),
			("image/webp", &b"bytes"[..])
		);
		// A different query is a different version, and a miss
		assert!(cache.get("/kurji/kurji/babab_dabab?max=900").is_none());
	}

	/// **The held bytes have a path a notification can point at**
	/// (`notify::picture`): a key we hold answers with its file, a key we don't
	/// is a miss, and the path is the bytes themselves.
	#[test]
	fn a_held_blob_answers_with_the_file_its_bytes_are_in() {
		let cache = BlobCache::new(tmp());
		assert!(
			cache.path("/kurji/kurji/babab_dabab").is_none(),
			"nothing held is no path",
		);
		cache.put("/kurji/kurji/babab_dabab", "image/webp", b"bytes");
		let path = cache.path("/kurji/kurji/babab_dabab").expect("held");
		assert_eq!(
			path.extension().and_then(std::ffi::OsStr::to_str),
			Some("bin")
		);
		assert_eq!(fs::read(&path).unwrap(), b"bytes");
		assert!(cache.path("/kurji/kurji/dabad_babab").is_none());
	}

	#[test]
	fn an_oversized_body_is_not_worth_half_the_cache() {
		let cache = BlobCache::new(tmp());
		cache.put("/kurji/kurji/kajad_dokot", "video/mp4", &vec![
			0u8;
			ENTRY_MAX + 1
		]);
		assert!(cache.get("/kurji/kurji/kajad_dokot").is_none());
	}
}
