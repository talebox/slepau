//! Where chunk's tests send their vreji log records.

use std::sync::Once;

static ONCE: Once = Once::new();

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
