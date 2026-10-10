//! Where kurji's tests are allowed to put bytes.
//!
//! One home per *test process*, and [`common::test_env::own_home`] is what
//! makes it: it points `TALEBOX_DATA` at a fresh, emptied per-process folder,
//! and every path the crate reads or writes hangs off that home — kurji's
//! uploaded originals at `<home>/kurji`, the derived bytes at
//! `<home>/cache/kurji`, the log under `<home>/vreji`. No path variable is
//! set, because there is none left to set: the per-path environment is gone,
//! and with it the cwd-relative `media_/` and `cache/` this module used to
//! have to point elsewhere.
//!
//! The per-test scratch folders — a separate mess, and one this module still
//! owns — used to be keyed by pid and never removed. `/tmp` is tmpfs here,
//! i.e. RAM held for the rest of the boot. See [`TmpDir`].
//!
//! One home per *process*, not one fixed path, because `cargo nextest` gives
//! every test its own process (docs/testing.md): a shared folder would be
//! emptied by whichever process got there first, while the others were
//! mid-test, and whatever media a racing test was reading decided whether it
//! failed. [`common::test_env::process_dir`] keys and sweeps it.

use std::{path::Path, sync::Once};

static ONCE: Once = Once::new();

/// Takes this process's own home ([`common::test_env::own_home`], which empties
/// it) and makes the two folders under it that kurji's media paths write
/// into.
///
/// Must run before any test that can reach a path helper, whether or not it
/// writes: a test that ingests or sweeps without it would land in whatever
/// `TALEBOX_DATA` the shell exported, which is a real box's home.
///
/// The folders are made here rather than by the things that write into them
/// because a read path — a plan's artifact lookup, a `.part` sweep — may run
/// first and must find the folder it was told about, empty, rather than a
/// path that does not exist.
pub fn init() {
	ONCE.call_once(|| {
		common::test_env::own_home();
		for dir in [common::home::local("kurji"), common::home::cache("kurji")] {
			std::fs::create_dir_all(dir).unwrap();
		}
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
/// [`common::test_env::own_home`] — emptied per run, `main` in place, writes
/// inline so a test can read back what it just did.
pub fn own_home() { common::test_env::own_home(); }

/// A fixture hash from a stem — the spelling lanli's own fixtures read by
/// (`lanli::db`'s `b3`, which is `cfg(test)` in its crate). Hex-encoding a
/// stem's bytes keeps the stems' own order, which is what the fixtures sort
/// by: the hash-smallest member is who keeps the clean file name. Here in
/// the shared test fixture because the library's tests live in two modules
/// now (`crate::library` and `crate::librarian`).
pub fn b3(stem: &str) -> lanli::db::B3 {
	assert!(!stem.is_empty(), "a fixture hash needs a stem");
	let mut hex = String::with_capacity(64);
	while hex.len() < 64 {
		for byte in stem.bytes() {
			hex.push_str(&format!("{byte:02x}"));
		}
	}
	hex.truncate(64);
	lanli::db::B3::parse(&hex).expect("a 64-character hex string is a hash")
}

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
