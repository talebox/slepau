//! Where tests are allowed to put bytes — this crate's and every slepau's.
//!
//! The per-test scratch folders used to be keyed by pid and only ever
//! removed *before* being created, so every run left its own set behind —
//! and `/tmp` is tmpfs here, i.e. RAM held for the rest of the boot.
//!
//! Public because [`log_db`] has to be *one* thing: there were six copies
//! of it (auth, chunk, media, samn, vreji, and this crate), six folders,
//! and six chances to get the path or the ordering wrong. Five of them
//! were also wrong about `../..`, and one wrote outside the repo.

use std::{
	fs,
	path::{Path, PathBuf},
	sync::Once,
};

use crate::vreji::RecordValues;

/// The one folder every test in the workspace logs into.
///
/// `CARGO_MANIFEST_DIR` is *this* crate's at compile time, so the path is
/// the repo's `.tmp/` no matter which crate calls [`log_db`] — the trap
/// each copy fell into by counting `..` from its own manifest.
pub const LOG_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../.tmp/test_log");

static LOG: Once = Once::new();

/// Points `DB_PATH_LOG` at [`LOG_DIR`], empty, with the `main` file
/// sonnerie insists on, and makes log writes land *before the call that
/// made them returns*.
///
/// Three properties, each one a bug that happened:
///
/// - **Emptied, once per process.** Every logged event is a new sonnerie
///   transaction file; appending run after run grew the folder without
///   bound, and — worse — let a test pass on a record its own run never
///   wrote.
/// - **`main` exists.** Without it `CreateTx` fails and
///   [`crate::vreji`] drops the record, so a whole test binary's logging
///   went silently nowhere.
/// - **Inline writes.** A running box queues records onto a writer task;
///   a test asserting on one would have to poll for it, and a `#[test]`
///   with no runtime writes inline anyway. [`crate::vreji::log_inline`]
///   makes both cases the same deterministic one.
///
/// Call it from the crate's test bootstrap, *before* anything logs:
/// records written earlier go wherever the dev environment points.
pub fn log_db() -> &'static Path {
	LOG.call_once(|| {
		fs::remove_dir_all(LOG_DIR).ok();
		fs::create_dir_all(LOG_DIR)
			.unwrap_or_else(|err| panic!("can't make {LOG_DIR}: {err}"));
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("DB_PATH_LOG", LOG_DIR) };
		crate::sonnerie::init();
		crate::vreji::log_inline();
	});
	Path::new(LOG_DIR)
}

/// [`log_db`], plus the stamp to hand [`logged_since`]: take it *before*
/// the thing under test acts.
pub fn log_db_since() -> u64 {
	log_db();
	crate::utils::get_secs()
}

/// The records logged under `key` since `since` (seconds, from
/// [`log_db_since`]).
///
/// The window is what keeps an assertion honest: the folder is shared by
/// every test in the binary, and if some straggler ever logs before
/// [`log_db`] runs, the reader is looking at the dev database instead —
/// where a record from an earlier run would otherwise answer for this one.
pub fn logged_since(key: &str, since: u64) -> Vec<RecordValues> {
	crate::sonnerie::db()
		.get(key)
		.into_iter()
		.filter_map(|r| RecordValues::parse(&r))
		.filter(|r| r.time >= since)
		.collect()
}

/// [`logged_since`] for the node records ([`crate::vreji::log_node`]):
/// five `u64` columns, no ip and no user.
///
/// Anything else under the same key is somebody else's schema and is
/// skipped rather than read as a number it isn't — the same rule
/// [`RecordValues::parse`] applies from the other side.
pub fn node_logged_since(key: &str, since: u64) -> Vec<[u64; 5]> {
	crate::sonnerie::db()
		.get(key)
		.into_iter()
		.filter(|r| r.format() == "UUUUU")
		.filter(|r| r.timestamp_nanos() / 1_000_000_000 >= since)
		.map(|r| {
			[
				r.get::<u64>(0),
				r.get::<u64>(1),
				r.get::<u64>(2),
				r.get::<u64>(3),
				r.get::<u64>(4),
			]
		})
		.collect()
}

/// [`logged_since`] for the one-string-column records
/// ([`crate::vreji::log_samn`]) — a radio reading's base64 postcard.
pub fn keyed_since(key: &str, since: u64) -> Vec<String> {
	crate::sonnerie::db()
		.get(key)
		.into_iter()
		.filter(|r| r.format() == "s")
		.filter(|r| r.timestamp_nanos() / 1_000_000_000 >= since)
		.map(|r| r.get::<String>(0))
		.collect()
}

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
