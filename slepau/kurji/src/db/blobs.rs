//! The blob store: originals, content-addressed by full blake3 in fanout
//! dirs (`blobs/ab/cd/<hex>` under `MEDIA_FOLDER`), write-once, verified on
//! land (docs/anchor.md, "The spine").
//!
//! Only originals live here — cache artifacts keep their quint filenames
//! ([`super::meta::digest_to_quint`]) in `CACHE_FOLDER`, because the
//! planner rebuilds those at will and their names hash the *request*, not
//! the content.

use std::path::{Path, PathBuf};

use kurji::MEDIA_FOLDER;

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

/// What a [`land`] answers: where the bytes sit, and whether the temp is
/// still this door's to settle.
#[derive(Debug)]
pub struct Landed {
	/// The blob's path in the store.
	pub dest: PathBuf,
	/// The temp, still on disk — only when the store already held the
	/// bytes. That copy is some other record's until this door's record is
	/// on the index, and a last-owner delete can take it in between
	/// (MEDIA-1b); [`settle`] closes that window.
	pub temp: Option<PathBuf>,
}
impl Landed {
	/// A copy nobody can unlink under this door: the temp while there is
	/// one, the blob otherwise (a fresh blob has no record yet, so no
	/// delete reaches it, and the orphan sweep leaves anything this young
	/// alone). Sniff and probe from here.
	pub fn own(&self) -> &Path { self.temp.as_deref().unwrap_or(&self.dest) }
}

/// Lands a finished temp file in the store as `b3` — the write-once door.
///
/// The temp is rehashed and a mismatch is refused (temp removed): the
/// stream was hashed as it arrived, but what's *stored* under a name must
/// be what the name says, and this is the one moment that's cheap to prove.
/// An already-present blob is never overwritten — identical content, first
/// writer wins — but the temp then *stays*, for [`settle`]: between this
/// and the door's record, the last owner of the copy in the store can
/// delete it (MEDIA-1b), and a record born after that needs its own bytes.
pub fn land(temp: &Path, b3: &BlobHash) -> Result<Landed, String> {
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
		return Ok(Landed {
			dest,
			temp: Some(temp.to_path_buf()),
		});
	}
	std::fs::create_dir_all(dest.parent().unwrap())
		.map_err(|e| format!("Couldn't make room in the store: {e}"))?;
	std::fs::rename(temp, &dest).map_err(|e| format!("Couldn't land the upload: {e}"))?;
	Ok(Landed { dest, temp: None })
}

/// The door's last step — under the DB guard, right after its record is
/// on the index: the kept temp goes *into* the store when the blob went
/// missing meanwhile (its last tenant deleted between the land and the
/// add; the index now says these bytes are held, so they had better be
/// there), and *away* when the blob is where it should be. A fresh land
/// has nothing to settle. Answers whether the temp had to step in.
///
/// Under the guard because that is what makes the order total: a
/// last-owner delete unlinks under the same guard
/// ([`super::DB::release_blob`]), so it happened either before this —
/// and the temp steps in — or after, against a record this door now
/// co-owns, which is no last owner.
pub fn settle(landed: &Landed) -> std::io::Result<bool> {
	let Some(temp) = &landed.temp else {
		return Ok(false);
	};
	if landed.dest.exists() {
		std::fs::remove_file(temp).ok();
		return Ok(false);
	}
	std::fs::create_dir_all(landed.dest.parent().unwrap())?;
	std::fs::rename(temp, &landed.dest)?;
	Ok(true)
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
	use kurji::test_env;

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

		let landed = land(&temp_path, &b3).unwrap();
		let dest = landed.dest.clone();
		// The fanout shape: blobs/ab/cd/<hex>, all derived from the hash
		let hex = b3.hex();
		assert_eq!(dest, path(&b3));
		assert!(dest.ends_with(format!("blobs/{}/{}/{hex}", &hex[0..2], &hex[2..4])));
		assert_eq!(std::fs::read(&dest).unwrap(), data);
		assert!(!temp_path.exists(), "the temp moved, not copied");
		assert!(landed.temp.is_none(), "nothing left to settle");
		assert_eq!(landed.own(), dest, "a fresh blob is the door's own");

		// Write-once: a second land of the same content leaves the first
		// blob alone — and keeps its temp for `settle` (MEDIA-1b), which
		// drops it now that the blob is still there
		let temp_path = temp("land_again", data);
		let again = land(&temp_path, &b3).unwrap();
		assert_eq!(again.dest, dest);
		assert_eq!(again.temp.as_deref(), Some(temp_path.as_path()));
		assert_eq!(again.own(), temp_path, "the door reads its own copy");
		assert!(temp_path.exists(), "kept until the record is on the index");
		assert_eq!(std::fs::read(&dest).unwrap(), data);
		assert!(
			!settle(&again).unwrap(),
			"the blob was there; the temp goes"
		);
		assert!(!temp_path.exists());
		assert_eq!(std::fs::read(&dest).unwrap(), data);
		assert!(!settle(&landed).unwrap(), "a fresh land settles as a no-op");
	}

	/// MEDIA-1b's window, at the store: the bytes landed as known (the
	/// temp kept), their last tenant deleted them before this door's
	/// record existed — the settle puts the temp in as the blob.
	#[test]
	fn settling_relands_the_temp_when_the_blob_went_meanwhile() {
		test_env::init();
		let data = b"settle: bytes that left and came back";
		let b3 = b3_of(data);
		land(&temp("settle_first", data), &b3).unwrap();
		let temp_path = temp("settle_second", data);
		let known = land(&temp_path, &b3).unwrap();
		assert!(known.temp.is_some());

		// The last tenant's delete, between the land and the add
		std::fs::remove_file(&known.dest).unwrap();

		assert!(settle(&known).unwrap(), "the temp stepped in");
		assert_eq!(std::fs::read(&known.dest).unwrap(), data);
		assert!(!temp_path.exists());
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
