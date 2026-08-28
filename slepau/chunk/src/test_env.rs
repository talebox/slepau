//! Where chunk's tests send their vreji log records, and which device
//! registry they enrol into.

use std::sync::Once;

static DEVICES: Once = Once::new();
static POCKET: Once = Once::new();

/// Where chunk's tests log: the workspace's one test log,
/// [`common::test_env::log_db`] — emptied per run, `main` in place, writes
/// inline so a test can read back what it just did.
///
/// Chunk used to keep its own folder, as did four other crates; the copies
/// disagreed about the path and about when they had to run.
pub fn log_db() { common::test_env::log_db(); }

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
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("DEVICES_PATH", path) };
	});
}

/// Points `POCKET_DIR` at a throwaway spool, so gossip tests never write a
/// `pocket/` into the repo. Wiped once per run, same reasoning as the two
/// above — `common::gossip::pocket()` opens it once into a `OnceLock`.
pub fn pocket() {
	POCKET.call_once(|| {
		let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.tmp/test_chunk_pocket");
		std::fs::remove_dir_all(dir).ok();
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("POCKET_DIR", dir) };
	});
}
