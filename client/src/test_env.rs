//! Where the client's tests are allowed to put bytes.
//!
//! Every test module here writes files — journals, caches, spools, the
//! token — and each used to remove its folder with a line at the *end* of
//! the test, so anything that failed or returned early left the folder in
//! tmpfs for the rest of the boot. [`TmpDir`] moves that line to a `Drop`.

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
	/// `<temp>/<prefix>_<pid>_<test>_<n>`, emptied first so a leftover from a
	/// previous *failed* run can't be mistaken for this one's output.
	///
	/// The trailing counter is what makes this safe in one test *binary*:
	/// libtest runs the whole suite in one process on parallel threads, and
	/// two tests that both ask for `"redrain"` are two threads sharing one
	/// directory — each deleting the other's files mid-assertion. `n` is
	/// per-process, which is enough: the pid already separates one run from
	/// the next.
	pub fn new(prefix: &str, test: &str) -> Self {
		use std::sync::atomic::{AtomicU32, Ordering};
		static NTH: AtomicU32 = AtomicU32::new(0);
		let dir = std::env::temp_dir().join(format!(
			"{prefix}_{}_{test}_{}",
			std::process::id(),
			NTH.fetch_add(1, Ordering::Relaxed)
		));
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
