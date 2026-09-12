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
/// The file is this process's own leaf under the repo's gitignored
/// `.tmp/test_chunk_devices` ([`common::test_env::process_dir`]): fresh at
/// the process's first call, so a table left from a previous run can't name
/// keys this run never minted — and, unlike the fixed file this used to be,
/// another test process can't wipe it mid-enrol. Several tests in one
/// process share it, which is why they enrol (`auth::device::enroll` merges)
/// instead of publishing.
pub fn devices() {
	DEVICES.call_once(|| {
		let dir = common::test_env::process_dir("test_chunk_devices");
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("DEVICES_PATH", dir.join("devices.json")) };
	});
}

/// Points `POCKET_DIR` at a throwaway spool, so gossip tests never write a
/// `pocket/` into the repo. This process's own leaf under the repo's
/// gitignored `.tmp/test_chunk_pocket` ([`common::test_env::process_dir`]),
/// fresh at the first call — `common::gossip::pocket()` opens it once into a
/// `OnceLock`.
pub fn pocket() {
	POCKET.call_once(|| {
		let dir = common::test_env::process_dir("test_chunk_pocket");
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("POCKET_DIR", dir) };
	});
}
