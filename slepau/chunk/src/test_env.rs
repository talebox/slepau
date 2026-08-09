//! Where chunk's tests send their vreji log records, and which device
//! registry they enrol into.

use std::sync::Once;

static ONCE: Once = Once::new();
static DEVICES: Once = Once::new();
static POCKET: Once = Once::new();

/// Points `DB_PATH_LOG` at a throwaway sonnerie DB, so test logging neither
/// touches the dev database nor panics on a missing folder.
///
/// Guarded by `Once` for two reasons: cargo runs these tests in-process in
/// parallel and `DB_PATH_LOG` is read once into a `lazy_static`, and the
/// folder is *emptied* here — every logged event is a new sonnerie
/// transaction file, so appending run after run grew it without bound.
/// One run's worth stays behind, which is also what a post-mortem wants.
///
/// The folder is chunk's own rather than shared with media and vreji: a
/// wipe that can collide with another crate's suite running at the same
/// time would be a new kind of flake.
pub fn log_db() {
	ONCE.call_once(|| {
		let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.tmp/test_chunk_log");
		std::fs::remove_dir_all(dir).ok();
		std::fs::create_dir_all(dir).ok();
		std::env::set_var("DB_PATH_LOG", dir);
	});
}

/// Points `DEVICES_PATH` at a throwaway registry, so signing tests enrol
/// devices without naming anybody in the dev box's `keys/`.
///
/// `Once` for the same reason as [`log_db`], plus one of its own: the file
/// is *removed* first, and a table left from a previous run would name
/// keys this run never minted — while several tests in this run share it,
/// which is why they enrol (`auth::device::enroll` merges) instead of
/// publishing.
pub fn devices() {
	DEVICES.call_once(|| {
		let path = concat!(
			env!("CARGO_MANIFEST_DIR"),
			"/../../.tmp/test_chunk_devices.json"
		);
		std::fs::remove_file(path).ok();
		std::env::set_var("DEVICES_PATH", path);
	});
}

/// Points `POCKET_DIR` at a throwaway spool, so gossip tests never write a
/// `pocket/` into the repo. Wiped once per run, same reasoning as the two
/// above — `common::gossip::pocket()` opens it once into a `OnceLock`.
pub fn pocket() {
	POCKET.call_once(|| {
		let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.tmp/test_chunk_pocket");
		std::fs::remove_dir_all(dir).ok();
		std::env::set_var("POCKET_DIR", dir);
	});
}
