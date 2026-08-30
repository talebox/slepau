//! The blob store: originals, content-addressed by full blake3 in fanout
//! dirs (`blobs/ab/cd/<hex>` under `MEDIA_FOLDER`), write-once, verified on
//! land (docs/anchor.md, "The spine").
//!
//! Only originals live here — cache artifacts keep their quint filenames
//! ([`super::meta::digest_to_quint`]) in `CACHE_FOLDER`, because the
//! planner rebuilds those at will and their names hash the *request*, not
//! the content.

use std::path::{Path, PathBuf};

use media::MEDIA_FOLDER;

use super::{MediaId, meta::BlobHash};

/// Where the fanout lives, under `MEDIA_FOLDER`.
pub fn dir() -> PathBuf { Path::new(MEDIA_FOLDER.as_str()).join("blobs") }

/// `blobs/ab/cd/<hex>`: two fanout levels keep any one directory small
/// (65536 leaf dirs, a handful of files each at a million blobs).
pub fn path(b3: &BlobHash) -> PathBuf {
	let hex = b3.hex();
	dir().join(&hex[0..2]).join(&hex[2..4]).join(&hex)
}

/// Where a pre-fanout original lives: flat in `MEDIA_FOLDER`, named by
/// media id. Only the migration and its 404-preserving fallbacks look here.
pub fn legacy_path(id: MediaId) -> PathBuf {
	Path::new(MEDIA_FOLDER.as_str()).join(id.to_quint())
}

/// Full blake3 of a file, streamed — no full-file buffering.
pub fn hash_file(path: &Path) -> std::io::Result<BlobHash> {
	let mut file = std::fs::File::open(path)?;
	let mut hasher = blake3::Hasher::new();
	std::io::copy(&mut file, &mut hasher)?;
	Ok(hasher.finalize().into())
}

/// Lands a finished temp file in the store as `b3` — the write-once door.
///
/// The temp is rehashed and a mismatch is refused (temp removed): the
/// stream was hashed as it arrived, but what's *stored* under a name must
/// be what the name says, and this is the one moment that's cheap to prove.
/// An already-present blob is never overwritten — identical content, first
/// writer wins, the temp is just dropped.
pub fn land(temp: &Path, b3: &BlobHash) -> Result<PathBuf, String> {
	let actual =
		hash_file(temp).map_err(|e| format!("Couldn't read back the upload: {e}"))?;
	if actual != *b3 {
		std::fs::remove_file(temp).ok();
		return Err(format!(
			"The stored bytes hash to {} instead of {} — refusing them.",
			actual.hex(),
			b3.hex()
		));
	}
	let dest = path(b3);
	if dest.exists() {
		std::fs::remove_file(temp).ok();
		return Ok(dest);
	}
	std::fs::create_dir_all(dest.parent().unwrap())
		.map_err(|e| format!("Couldn't make room in the store: {e}"))?;
	std::fs::rename(temp, &dest).map_err(|e| format!("Couldn't land the upload: {e}"))?;
	Ok(dest)
}

/// Links (or copies) an existing original into the store *without removing
/// the source* — the migration's half of [`land`]: the record flips to the
/// blob path first and the flat file goes away after, so no request ever
/// sees neither file.
pub fn stage(src: &Path, b3: &BlobHash) -> std::io::Result<PathBuf> {
	let dest = path(b3);
	if dest.exists() {
		return Ok(dest);
	}
	std::fs::create_dir_all(dest.parent().unwrap())?;
	if std::fs::hard_link(src, &dest).is_err() {
		// Cross-filesystem fallback: copy to a .part first so a crash never
		// leaves half a blob under a final name (hex names have no dots)
		let part = dest.with_extension("part");
		std::fs::copy(src, &part)?;
		std::fs::rename(&part, &dest)?;
	}
	Ok(dest)
}

#[cfg(test)]
mod test {
	use media::test_env;

	use super::*;

	fn b3_of(data: &[u8]) -> BlobHash { blake3::hash(data).into() }

	/// A temp file inside `MEDIA_FOLDER`, like an upload's `.part`
	fn temp(name: &str, data: &[u8]) -> PathBuf {
		let path = Path::new(MEDIA_FOLDER.as_str()).join(format!("{name}.part"));
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, data).unwrap();
		path
	}

	#[test]
	fn landing_fans_out_and_is_write_once() {
		test_env::init();
		let data = b"fanout landing";
		let b3 = b3_of(data);
		let temp_path = temp("land", data);

		let dest = land(&temp_path, &b3).unwrap();
		// The fanout shape: blobs/ab/cd/<hex>, all derived from the hash
		let hex = b3.hex();
		assert_eq!(dest, path(&b3));
		assert!(dest.ends_with(format!("blobs/{}/{}/{hex}", &hex[0..2], &hex[2..4])));
		assert_eq!(std::fs::read(&dest).unwrap(), data);
		assert!(!temp_path.exists(), "the temp moved, not copied");

		// Write-once: a second land of the same content leaves the first
		// blob alone and just drops its temp
		let temp_path = temp("land_again", data);
		assert_eq!(land(&temp_path, &b3).unwrap(), dest);
		assert!(!temp_path.exists());
		assert_eq!(std::fs::read(&dest).unwrap(), data);
	}

	#[test]
	fn landing_refuses_a_hash_mismatch() {
		test_env::init();
		let temp_path = temp("mismatch", b"what the disk holds");
		let promised = b3_of(b"what the caller promised");

		assert!(land(&temp_path, &promised).is_err());
		assert!(
			!path(&promised).exists(),
			"nothing lands under a lying name"
		);
		assert!(!temp_path.exists(), "the refused temp is cleaned up");
	}

	#[test]
	fn staging_keeps_the_source() {
		test_env::init();
		let data = b"stage me";
		let b3 = b3_of(data);
		let src = Path::new(MEDIA_FOLDER.as_str()).join("stage_src");
		std::fs::create_dir_all(src.parent().unwrap()).unwrap();
		std::fs::write(&src, data).unwrap();

		let dest = stage(&src, &b3).unwrap();
		assert_eq!(std::fs::read(&dest).unwrap(), data);
		assert!(
			src.exists(),
			"the caller removes the source, after the record flips"
		);
		std::fs::remove_file(&src).unwrap();
	}
}
