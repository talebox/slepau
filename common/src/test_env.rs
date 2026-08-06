//! Where common's tests are allowed to put bytes.
//!
//! The per-test scratch folders used to be keyed by pid and only ever
//! removed *before* being created, so every run left its own set behind —
//! and `/tmp` is tmpfs here, i.e. RAM held for the rest of the boot.
//!
//! `tests/pool_backup.rs` is its own crate, so it pulls this file in with
//! a `#[path]` rather than growing a second copy of [`TmpDir`].

use std::{
	fs,
	path::{Path, PathBuf},
};

/// A scratch folder that takes itself away again — `/tmp` here is tmpfs,
/// so anything left behind is RAM held for the rest of the boot.
///
/// A *failing* test keeps its folder: `Drop` bails out while the thread is
/// panicking, because the files on disk at the moment of the assertion are
/// exactly what a human needs for the post-mortem. That is the whole reason
/// this is a guard and not an `fs::remove_dir_all` at the end of each test.
pub struct TmpDir(PathBuf);

impl TmpDir {
	/// `<temp>/<prefix>_<pid>_<test>`, emptied first so a leftover from a
	/// previous *failed* run can't be mistaken for this one's output.
	pub fn new(prefix: &str, test: &str) -> Self {
		let dir =
			std::env::temp_dir().join(format!("{prefix}_{}_{test}", std::process::id()));
		fs::remove_dir_all(&dir).ok();
		fs::create_dir_all(&dir).unwrap();
		Self(dir)
	}
}

impl std::ops::Deref for TmpDir {
	type Target = Path;
	fn deref(&self) -> &Path { &self.0 }
}

impl AsRef<Path> for TmpDir {
	fn as_ref(&self) -> &Path { &self.0 }
}

impl Drop for TmpDir {
	fn drop(&mut self) {
		if std::thread::panicking() {
			eprintln!(
				"test failed, keeping {} for the post-mortem",
				self.0.display()
			);
			return;
		}
		fs::remove_dir_all(&self.0).ok();
	}
}
