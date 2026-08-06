//! Where talebox's tests are allowed to put bytes.
//!
//! Shared by every integration binary under `tests/` — each of those is
//! its own crate, so this is one file compiled a few times rather than a
//! copy of the guard per file.

use std::{
	fs,
	path::{Path, PathBuf},
};

/// A scratch folder that takes itself away again.
///
/// Under the repo's gitignored `.tmp/` rather than a RAM-backed `/tmp`:
/// these hold whole nodes — pools, DBs, media folders, a sonnerie log — so
/// a test that leaves one behind should cost disk, not memory.
///
/// A *failing* test keeps its folder: `Drop` bails out while the thread is
/// panicking, because the node on disk at the moment of the assertion is
/// exactly what a human needs for the post-mortem. That is the whole reason
/// this is a guard and not an `fs::remove_dir_all` at the end of each test.
pub struct TmpDir(PathBuf);

impl TmpDir {
	/// `.tmp/test_talebox_<what>_<pid>_<test>`, emptied first so a leftover
	/// from a previous *failed* run can't be mistaken for this one's output.
	pub fn new(what: &str, test: &str) -> Self {
		let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.tmp"))
			.join(format!("test_talebox_{what}_{}_{test}", std::process::id()));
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
