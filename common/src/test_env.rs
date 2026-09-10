//! Where tests are allowed to put bytes — this crate's and every slepau's.
//!
//! The per-test scratch folders used to be keyed by pid and only ever
//! removed *before* being created, so every run left its own set behind —
//! and `/tmp` is tmpfs here, i.e. RAM held for the rest of the boot.
//!
//! Public because [`log_db`] has to be *one* thing: there were six copies
//! of it (auth, chunk, kurji, samn, vreji, and this crate), six folders,
//! and six chances to get the path or the ordering wrong. Five of them
//! were also wrong about `../..`, and one wrote outside the repo.

use std::{
	fs,
	path::{Path, PathBuf},
	sync::{
		Once, OnceLock,
		atomic::{AtomicU32, Ordering},
	},
};

use crate::vreji::RecordValues;

/// Where the workspace's test logs live — **one folder per test binary**,
/// under the repo's `.tmp/`.
///
/// `CARGO_MANIFEST_DIR` is *this* crate's at compile time, so the base is
/// the repo's `.tmp/` no matter which crate calls [`log_db`] — the trap
/// each copy fell into by counting `..` from its own manifest.
pub const LOG_BASE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../.tmp/test_log");

/// [`LOG_BASE`] plus this binary's own name — because [`log_db`] *empties*
/// the folder once per process, and the folder used to be shared.
///
/// chunk, auth, tavla, vreji and common all call [`log_db`], cargo runs
/// their binaries back to back but a human (or CI, or a parallel agent)
/// runs several at once, and then two processes wipe each other's records
/// mid-run. The symptom is whatever the racing binary happened to be
/// asserting — ten `vreji::ends` failures from a change that touched two
/// unrelated files, green on a re-run — which is the same shape as
/// kurji's fixture race and just as expensive to chase.
///
/// The exe's file name, not `CARGO_PKG_NAME`: that macro would expand to
/// `common` for every caller, since this code is compiled once, here.
fn log_dir() -> &'static Path {
	static DIR: OnceLock<PathBuf> = OnceLock::new();
	DIR.get_or_init(|| {
		let who = std::env::current_exe()
			.ok()
			.and_then(|exe| exe.file_name().map(|n| n.to_string_lossy().into_owned()))
			.unwrap_or_else(|| "unknown".into());
		Path::new(LOG_BASE).join(who)
	})
}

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
		let dir = log_dir();
		fs::remove_dir_all(dir).ok();
		fs::create_dir_all(dir)
			.unwrap_or_else(|err| panic!("can't make {}: {err}", dir.display()));
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("DB_PATH_LOG", dir) };
		crate::sonnerie::init();
		crate::vreji::log_inline();
	});
	log_dir()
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
///
/// The workspace's one guard (docs/dedup_2026-08-30.md 2.16), with the one
/// choice that used to justify a copy made a parameter: [`TmpDir::new`]
/// for tmpfs scratch, [`TmpDir::new_disk`] for the repo's `.tmp/` when the
/// folder holds whole nodes and a leftover should cost disk, not RAM.
pub struct TmpDir(PathBuf);

impl TmpDir {
	/// `<tmpfs>/<prefix>_<pid>_<test>_<n>`, emptied first so a leftover
	/// from a previous *failed* run can't be mistaken for this one's
	/// output. `n` counts up per process, so two guards under one tag — a
	/// test's two boxes, say — never share a folder.
	pub fn new(prefix: &str, test: &str) -> Self {
		Self::at(std::env::temp_dir(), prefix, test)
	}

	/// [`TmpDir::new`], but under the repo's gitignored `.tmp/` rather than
	/// a RAM-backed `/tmp`: for tests whose folders hold whole nodes —
	/// pools, DBs, media folders, a sonnerie log — so one kept behind for a
	/// post-mortem costs disk, not memory. `CARGO_MANIFEST_DIR` is *this*
	/// crate's at compile time, so the path is the repo's `.tmp/` no matter
	/// which crate calls — the same trick [`LOG_BASE`] uses.
	pub fn new_disk(prefix: &str, test: &str) -> Self {
		Self::at(
			PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.tmp")),
			prefix,
			test,
		)
	}

	/// The folder, for the call sites that read better named than deref'd.
	pub fn path(&self) -> &Path { &self.0 }

	fn at(base: PathBuf, prefix: &str, test: &str) -> Self {
		static NTH: AtomicU32 = AtomicU32::new(0);
		let dir = base.join(format!(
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
