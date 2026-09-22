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

/// The cold-derive profile's corpus ([`crate::db::task::convert`]'s
/// `profile_a_cold_derive`, [`crate::ends`]'s `profile_a_fresh_drop`):
/// `PROFILE_PHOTO` when the caller names a real photo, else one drawn here.
///
/// The drawn one is deterministic — a two-axis wash plus a hash dither,
/// quality-92 JPEG — and `PROFILE_MP` megapixels (12 by default, the
/// phone's own shape), so the *shape* of the numbers reproduces on any
/// box. The docs' own evidence corpus is named there (real photos, and
/// their exact commands): a drawn one is a stand-in, not the measurement.
pub fn profile_photo(dir: &Path) -> std::path::PathBuf {
	if let Ok(named) = std::env::var("PROFILE_PHOTO") {
		let path = std::path::PathBuf::from(named);
		assert!(
			path.is_file(),
			"PROFILE_PHOTO names no file: {}",
			path.display()
		);
		return path;
	}
	let mp: u32 = std::env::var("PROFILE_MP")
		.ok()
		.and_then(|v| v.parse().ok())
		.unwrap_or(12);
	let w = ((mp as f64 * 1_000_000. * 4. / 3.).sqrt()).round() as u32;
	let h = w * 3 / 4;
	let img = image::RgbImage::from_fn(w, h, |x, y| {
		let n = (x as u64)
			.wrapping_mul(2_654_435_761)
			.wrapping_add((y as u64).wrapping_mul(40_503))
			.wrapping_mul(6_364_136_223_846_793_005)
			>> 33;
		let base =
			((x as u64 * 255 / w.max(1) as u64) + (y as u64 * 255 / h.max(1) as u64)) / 2;
		image::Rgb([
			(base.wrapping_add(n & 0x3f)) as u8,
			(base.wrapping_add((n >> 6) & 0x3f)) as u8,
			(base.wrapping_add((n >> 12) & 0x3f)) as u8,
		])
	});
	let path = dir.join(format!("profile-{mp}mp.jpg"));
	let mut file = std::fs::File::create(&path).unwrap();
	let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 92);
	encoder.encode_image(&img).unwrap();
	path
}

/// The per-test scratch guard: the workspace's one
/// ([`common::test_env::TmpDir`], docs/dedup_2026-08-30.md 2.16) — kurji's
/// copy had the same call shape and the same keep-on-panic rule, so the
/// re-export is the whole adoption.
pub use common::test_env::TmpDir;
