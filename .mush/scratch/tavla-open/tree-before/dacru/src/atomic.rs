//! One durability policy, for every file dacru replaces.
//!
//! Four hand-rolled copies of "write a temp file, rename it over the real
//! one" lived in this crate (D11), and **none of them fsynced** — so a
//! power cut could land the rename before the bytes and leave a
//! zero-length manifest where a whole one used to be. The dance, once:
//!
//! 1. a temp sibling, `<file_name>.tmp`, so the rename stays inside one
//!    filesystem and is therefore atomic;
//! 2. write it, then `sync_all` — the bytes are on the platter before
//!    anything points at them;
//! 3. rename over the target;
//! 4. fsync the *directory*, so the rename itself survives a crash.
//!
//! Step 4 is best-effort: a directory that won't open for sync (a fs that
//! doesn't allow it) is logged at debug and nothing more — the write has
//! already landed. An error in steps 1–3 fails the write, and the temp
//! file is taken away rather than left beside the real one.
//!
//! Permissions are *not* carried over from the file being replaced —
//! a caller that needs owner-only says [`write_mode`]. The token's own
//! writer stays in `client::secret`, where it already does all of this
//! correctly and is the one writer that must never live outside the core.

use std::{
	fs,
	io::{self, BufWriter, Write},
	path::{Path, PathBuf},
};

/// `bytes` at `path`, atomically and durably.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
	land(path, None, |out| out.write_all(bytes))
}

/// [`write`], with the bytes supplied by `fill` — for the callers whose
/// content is a stream of lines, not a `Vec` they had to build first.
///
/// `fill` writes into a buffered handle; a failure inside it fails the
/// write, and the temp file goes away with it (which is what makes this
/// testable: a closure that errors halfway must leave the old file whole).
pub fn write_with(
	path: &Path,
	fill: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
	land(path, None, fill)
}

/// [`write`], with the file created at `mode` from its first byte — never
/// a window where a secret sits readable under the process umask. `0o600`
/// is what every caller here wants.
pub fn write_mode(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
	land(path, Some(mode), |out| out.write_all(bytes))
}

fn land(
	path: &Path,
	mode: Option<u32>,
	fill: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
	let tmp = tmp_of(path);
	let filled = fresh(&tmp, mode).and_then(|file| {
		let mut out = BufWriter::new(file);
		fill(&mut out)?;
		out.flush()?;
		out.into_inner().map_err(|err| err.into_error())?.sync_all()
	});
	if let Err(err) = filled {
		// Nothing half-written stays beside the real file
		fs::remove_file(&tmp).ok();
		return Err(err);
	}
	if let Err(err) = fs::rename(&tmp, path) {
		// A rename that can't land — a folder in the way, a filesystem
		// that said no — takes its temp file with it, exactly as a failed
		// fill does: the doc above promises the file, not a scrap beside
		// it.
		fs::remove_file(&tmp).ok();
		return Err(err);
	}
	// The rename's own durability. Already-landed by the time we get here,
	// so a filesystem that won't sync a directory costs a debug line.
	let dir = match path.parent() {
		Some(dir) if dir.as_os_str().is_empty() => Path::new("."),
		Some(dir) => dir,
		None => Path::new("/"),
	};
	match fs::File::open(dir).and_then(|dir| dir.sync_all()) {
		Ok(()) => {},
		Err(err) => log::debug!("couldn't sync {}: {err}", dir.display()),
	}
	Ok(())
}

/// A brand-new temp file. A leftover from a killed write keeps its old
/// permissions through `create`, so it is removed rather than reused.
fn fresh(tmp: &Path, mode: Option<u32>) -> io::Result<fs::File> {
	match fs::remove_file(tmp) {
		Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err),
		_ => {},
	}
	let mut options = fs::File::options();
	options.write(true).create_new(true);
	#[cfg(unix)]
	if let Some(mode) = mode {
		use std::os::unix::fs::OpenOptionsExt;
		options.mode(mode);
	}
	#[cfg(not(unix))]
	let _ = mode;
	options.open(tmp)
}

/// `<name>.tmp`, a sibling so the rename never crosses a filesystem.
fn tmp_of(path: &Path) -> PathBuf {
	let mut name = path.file_name().unwrap_or_default().to_os_string();
	name.push(".tmp");
	path.with_file_name(name)
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;

	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("dacru_atomic", test) }

	#[test]
	fn a_write_lands_the_bytes_and_leaves_no_temp_behind() {
		let t = tmp_dir("lands");
		let at = t.path().join("cache.json");
		write(&at, b"{}").unwrap();
		assert_eq!(fs::read(&at).unwrap(), b"{}");
		write(&at, b"{\"a\":1}").unwrap();
		assert_eq!(fs::read(&at).unwrap(), b"{\"a\":1}");
		assert!(!t.path().join("cache.json.tmp").exists(), "no temp sibling");
	}

	/// The whole point of the dance: a write that dies halfway leaves the
	/// file that was there, whole — not a truncated one, and not a stray
	/// `.tmp` for the next reader to trip over.
	#[test]
	fn an_interrupted_write_leaves_the_old_file_intact() {
		let t = tmp_dir("interrupted");
		let at = t.path().join("manifest.jsonl");
		write(&at, b"first line\n").unwrap();

		let err = write_with(&at, |out| {
			out.write_all(b"a new line that never finishes")?;
			Err(io::Error::other("the disk went away"))
		})
		.expect_err("the failure is the caller's to see");
		assert_eq!(err.to_string(), "the disk went away");

		assert_eq!(
			fs::read(&at).unwrap(),
			b"first line\n",
			"the old bytes are still the file's bytes"
		);
		assert!(
			!t.path().join("manifest.jsonl.tmp").exists(),
			"the half-written temp file is gone"
		);
	}

	/// A leftover `.tmp` from a killed process is not reused — including
	/// its permissions, which is the trap `write_mode` exists to avoid.
	#[test]
	fn a_leftover_temp_file_is_replaced_not_reused() {
		let t = tmp_dir("leftover");
		let at = t.path().join("node");
		fs::write(t.path().join("node.tmp"), b"junk from last time").unwrap();
		write(&at, b"https://tale.example").unwrap();
		assert_eq!(fs::read(&at).unwrap(), b"https://tale.example");
		assert!(!t.path().join("node.tmp").exists());
	}

	#[cfg(unix)]
	#[test]
	fn a_secret_is_owner_only_from_its_first_byte() {
		use std::os::unix::fs::PermissionsExt;
		let t = tmp_dir("mode");
		let at = t.path().join("secret");
		write_mode(&at, b"shh", 0o600).unwrap();
		let mode = fs::metadata(&at).unwrap().permissions().mode() & 0o777;
		assert_eq!(mode, 0o600, "got {mode:o}");
	}

	#[test]
	fn a_write_into_a_missing_directory_is_an_error_not_a_panic() {
		let t = tmp_dir("nodir");
		let at = t.path().join("nope").join("file");
		assert!(write(&at, b"x").is_err(), "we don't create dirs for you");
	}

	/// A rename that can't land leaves no `.tmp` behind either — the same
	/// promise the failure above keeps, on the other half of the dance. A
	/// folder where the file goes is the way to make `rename` refuse.
	#[test]
	fn a_rename_that_cannot_land_takes_its_temp_with_it() {
		let t = tmp_dir("rename_fails");
		let at = t.path().join("taken");
		fs::create_dir_all(at.join("inside")).unwrap();
		assert!(
			write(&at, b"no").is_err(),
			"a file doesn't go over a folder"
		);
		assert!(
			!t.path().join("taken.tmp").exists(),
			"and the temp it tried through is gone"
		);
	}
}
