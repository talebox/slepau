//! Where kurji's tests are allowed to put bytes.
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
//!
//! The media and cache scratch is one folder per *test process*, keyed and
//! swept by [`common::test_env::process_dir`] — see [`init`].

use std::{path::Path, sync::Once};

static ONCE: Once = Once::new();

/// Points `MEDIA_FOLDER`/`CACHE_FOLDER` at a scratch folder.
///
/// Must run before anything dereferences either of them — they are
/// `lazy_static`s, so the *first* deref in the process decides them for
/// every test that follows. Call it first thing in any test that can reach
/// a path helper, whether or not it writes.
///
/// The folder is this process's own leaf under the repo's gitignored
/// `.tmp/test_media` ([`common::test_env::process_dir`]) rather than in
/// tmpfs: keyed by pid and start time, swept once the process that owned it
/// is gone, and emptied on the way in — so a failed run's files are still
/// there afterwards to be looked at. One per *process*, not one fixed path,
/// because `cargo nextest` gives every test its own process (docs/testing.md):
/// under a fixed `.tmp/test_media` every process's `init` emptied the folder
/// while the others were mid-test, and whatever media a racing test was
/// reading decided whether it failed.
pub fn init() {
	ONCE.call_once(|| {
		let dir = common::test_env::process_dir("test_media");
		std::fs::create_dir_all(dir.join("files")).unwrap();
		std::fs::create_dir_all(dir.join("cache")).unwrap();
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("MEDIA_FOLDER", dir.join("files")) };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("CACHE_FOLDER", dir.join("cache")) };
	});
}

/// A named pipe at `path` — the one "file" a read can't rewind and a
/// decode can't reopen, which is what makes a serve-path seek fail on
/// purpose. `mkfifo` is coreutils; open it `read(true).write(true)` from
/// the test so neither end blocks (Linux), then hand the path to the code
/// under test.
pub fn mkfifo(path: &Path) {
	std::fs::remove_file(path).ok();
	let status = std::process::Command::new("mkfifo")
		.arg(path)
		.status()
		.expect("mkfifo is coreutils");
	assert!(status.success(), "mkfifo {}", path.display());
}

/// Where kurji's tests log: the workspace's one test log,
/// [`common::test_env::log_db`] — emptied per run, `main` in place, writes
/// inline so a test can read back what it just did.
pub fn log_db() { common::test_env::log_db(); }

/// The per-test scratch guard: the workspace's one
/// ([`common::test_env::TmpDir`], docs/dedup_2026-08-30.md 2.16) — kurji's
/// copy had the same call shape and the same keep-on-panic rule, so the
/// re-export is the whole adoption.
pub use common::test_env::TmpDir;
