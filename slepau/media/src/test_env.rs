//! Where media's tests are allowed to put bytes.
//!
//! Two separate messes this module exists to prevent:
//!
//! - [`MEDIA_FOLDER`](crate::MEDIA_FOLDER) and
//!   [`CACHE_FOLDER`](crate::CACHE_FOLDER) default to paths *relative to the
//!   cwd*, and cargo runs a test binary with the crate directory as its cwd
//!   — so without [`init`] the suite drops a `media_/` and a `cache/` full
//!   of scratch files into the source tree. See [`init`].
//! - the per-test scratch folders, which used to be keyed by pid and never
//!   removed. `/tmp` is tmpfs here, i.e. RAM held for the rest of the boot.
//!   See [`TmpDir`].

use std::{
	path::{Path, PathBuf},
	sync::Once,
};

static ONCE: Once = Once::new();
static LOG_ONCE: Once = Once::new();

/// Points `MEDIA_FOLDER`/`CACHE_FOLDER` at a scratch folder.
///
/// Must run before anything dereferences either of them — they are
/// `lazy_static`s, so the *first* deref in the process decides them for
/// every test that follows. Call it first thing in any test that can reach
/// a path helper, whether or not it writes.
///
/// The folder lives in the repo's `.tmp/` (the documented scratch area,
/// gitignored) rather than in tmpfs, and its name is fixed rather than
/// keyed by pid: one folder reused by every run can't pile up the way a
/// per-run one does. It is emptied here, at the start of a run, so a failed
/// run's files are still there afterwards to be looked at.
pub fn init() {
	ONCE.call_once(|| {
		let dir = Path::new(concat!(
			env!("CARGO_MANIFEST_DIR"),
			"/../../.tmp/test_media"
		));
		std::fs::remove_dir_all(dir).ok();
		std::fs::create_dir_all(dir.join("files")).unwrap();
		std::fs::create_dir_all(dir.join("cache")).unwrap();
		std::env::set_var("MEDIA_FOLDER", dir.join("files"));
		std::env::set_var("CACHE_FOLDER", dir.join("cache"));
	});
}

/// Points `DB_PATH_LOG` at a throwaway sonnerie DB, so test logging doesn't
/// touch the dev database.
///
/// Guarded by `Once` for two reasons: cargo runs these tests in-process in
/// parallel and `DB_PATH_LOG` is read once into a `lazy_static`, and the
/// folder is *emptied* here — every logged event is a new sonnerie
/// transaction file, so appending run after run grew it without bound.
/// One run's worth stays behind, which is also what a post-mortem wants.
///
/// The folder is media's own rather than shared with chunk and vreji: a
/// wipe that can collide with another crate's suite running at the same
/// time would be a new kind of flake.
pub fn log_db() {
	LOG_ONCE.call_once(|| {
		let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.tmp/test_media_log");
		std::fs::remove_dir_all(dir).ok();
		std::fs::create_dir_all(dir).ok();
		std::env::set_var("DB_PATH_LOG", dir);
	});
}

/// A scratch folder that takes itself away again — `/tmp` here is tmpfs, so
/// anything left behind is RAM held for the rest of the boot.
///
/// A *failing* test keeps its folder: `Drop` bails out while the thread is
/// panicking, because the files on disk at the moment of the assertion are
/// exactly what a human needs for the post-mortem. That is the whole reason
/// this is a guard and not a `remove_dir_all` at the end of each test.
pub struct TmpDir(PathBuf);

impl TmpDir {
	/// `<temp>/media_<what>_<pid>_<test>`, emptied first so a leftover from
	/// a previous *failed* run can't be mistaken for this one's output.
	pub fn new(what: &str, test: &str) -> Self {
		let dir =
			std::env::temp_dir().join(format!("media_{what}_{}_{test}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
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
		std::fs::remove_dir_all(&self.0).ok();
	}
}
