//! The data dir, as code — every file dacru keeps, named once.
//!
//! These names used to be string literals scattered over eight files, so a
//! renamed directory vanished silently from `status` and nothing noticed
//! (D14). The rule here: **the function is named after the file**, so a
//! reader can map a `paths::` call to a line of `ls` without leaving this
//! module. Pure joins, no IO, no `create_dir_all` — a caller that wants
//! the directory to exist says so itself.
//!
//! Callers move onto these when their file is open for another reason;
//! nobody sweeps the crate for the sake of sweeping it.

use std::path::{Path, PathBuf};

// ── secrets and the session ────────────────────────────────────────────

/// The one token, `0600` — written by login, the syncer and watch's
/// refresh, all through `client::secret`'s own restricted writer.
pub fn token(data: &Path) -> PathBuf { data.join("token") }

/// The node this device signed in to. Written by login only, and only
/// through [`crate::atomic::write`] — a torn one used to be a garbage URL
/// every verb dialled (R19).
pub fn node(data: &Path) -> PathBuf { data.join("node") }

/// This device's own name — 32 bytes, `0600`, minted on first use.
pub fn device_key(data: &Path) -> PathBuf { data.join("device.key") }

/// The marker the syncer drops while the node says "not you" — unix
/// seconds, so `status` can say how long you've been signed out.
pub fn signed_out(data: &Path) -> PathBuf { data.join("signed_out") }

// ── what the mount keeps ───────────────────────────────────────────────

/// The read-through cache of everything the node has told us.
pub fn cache(data: &Path) -> PathBuf { data.join("cache.json") }

/// The notes journal: this device's edits, on disk before the syscall
/// answers.
pub fn journal(data: &Path) -> PathBuf { data.join("journal") }

/// The saves the mount hadn't handed the wire half yet (DACRU-3).
pub fn outbox(data: &Path) -> PathBuf { data.join("outbox") }

/// The tree room's ops, and the bytes those ops carry.
pub fn tree_journal(data: &Path) -> PathBuf { data.join("tree-journal") }
/// See [`tree_journal`].
pub fn tree_spool(data: &Path) -> PathBuf { data.join("tree-spool") }

/// The dock's births, and the photos those births carry.
pub fn dock_journal(data: &Path) -> PathBuf { data.join("dock-journal") }
/// See [`dock_journal`].
pub fn dock_spool(data: &Path) -> PathBuf { data.join("dock-spool") }

/// The shared payload cache: content-addressed, quota'd, `pins` beside it.
pub fn blobs(data: &Path) -> PathBuf { data.join("blobs") }

/// Grace names, so a name keeps meaning the same note across a remount.
pub fn grace(data: &Path) -> PathBuf { data.join("grace.json") }

/// Where the window is, while a mount is really up — the other verbs read
/// it to know which folder to walk around.
pub fn mountpoint(data: &Path) -> PathBuf { data.join("mountpoint") }

// ── the ceremonies ─────────────────────────────────────────────────────

/// Where `adopt` puts the originals it swapped for a window.
pub fn trash(data: &Path) -> PathBuf { data.join("trash") }

/// What `adopt` has adopted — one record per folder.
pub fn adopted(data: &Path) -> PathBuf { data.join("adopted.json") }

/// The folders `watch` remembers between runs.
pub fn watch_registry(data: &Path) -> PathBuf { data.join("watch.json") }
/// Every pass's lines, appended.
pub fn watch_receipt(data: &Path) -> PathBuf { data.join("watch-receipt.txt") }
/// One pass's summary, for `status` and the app to read over its shoulder.
pub fn watch_status(data: &Path) -> PathBuf { data.join("watch-status.json") }

// ── per-root working dirs ──────────────────────────────────────────────

/// `ingest/<out_key>` — one walked folder's manifest, receipt and marks.
/// `out_key` is `manifest::out_key(root)`: the folder's name for humans,
/// a hash of its path for uniqueness.
pub fn ingest_dir(data: &Path, out_key: &str) -> PathBuf {
	data.join("ingest").join(out_key)
}

/// `takeout/<out_key>` — the same, for a Google Takeout.
pub fn takeout_dir(data: &Path, out_key: &str) -> PathBuf {
	data.join("takeout").join(out_key)
}

/// Every file the walk saw, one JSON row each.
pub fn ingest_manifest(data: &Path, out_key: &str) -> PathBuf {
	ingest_dir(data, out_key).join(MANIFEST)
}
/// What happened to each of them, in words.
pub fn ingest_receipt(data: &Path, out_key: &str) -> PathBuf {
	ingest_dir(data, out_key).join(RECEIPT)
}
/// See [`ingest_manifest`].
pub fn takeout_manifest(data: &Path, out_key: &str) -> PathBuf {
	takeout_dir(data, out_key).join(MANIFEST)
}
/// See [`ingest_receipt`].
pub fn takeout_receipt(data: &Path, out_key: &str) -> PathBuf {
	takeout_dir(data, out_key).join(RECEIPT)
}

/// The mark beside a root's manifest: hashes this device has already sent,
/// so a second pass sends nothing twice. It lives in the *ingest* dir —
/// `watch` walks the same roots `ingest` does and shares its bookkeeping.
pub fn watch_sent(data: &Path, out_key: &str) -> PathBuf {
	ingest_dir(data, out_key).join("sent.txt")
}

const MANIFEST: &str = "manifest.jsonl";
const RECEIPT: &str = "receipt.txt";

// ── the labelled list `status` replays ─────────────────────────────────

/// Every journal under the data dir, with the name it wears on disk.
///
/// `status` sums their pending counts to answer "what's waiting"; it used
/// to hold its own copy of this list, so a renamed directory silently
/// stopped counting (D14). The label is the directory name on purpose — a
/// caller that prints it prints the truth.
pub fn journal_dirs(data: &Path) -> Vec<(&'static str, PathBuf)> {
	vec![
		("journal", journal(data)),
		("tree-journal", tree_journal(data)),
		("dock-journal", dock_journal(data)),
		// `outbox::DIR`'s value. That module is still binary-side; when it
		// moves into the library, `DIR` becomes a re-export of this name.
		("outbox", outbox(data)),
	]
}

#[cfg(test)]
mod tests {
	use super::*;

	/// D14: the four journals `status` replays, by the names they wear on
	/// disk. A rename that doesn't come through here is a directory that
	/// stops being counted, silently — which is the bug this pins.
	#[test]
	fn the_journal_list_names_every_journal_on_disk() {
		let data = Path::new("/d");
		let dirs = journal_dirs(data);
		let names: Vec<&str> = dirs.iter().map(|(name, _)| *name).collect();
		assert_eq!(names, ["journal", "tree-journal", "dock-journal", "outbox"]);
		// The label really is the last path component — not a pretty name
		// that could drift away from the directory it describes
		for (name, path) in &dirs {
			assert_eq!(path.file_name().unwrap(), *name, "{path:?} is not `{name}`");
			assert_eq!(path.parent().unwrap(), data);
		}
	}

	/// The names are the on-disk spelling, and nothing here invents a
	/// directory: every one of these is a literal that lives in the crate
	/// today.
	#[test]
	fn the_data_dir_table_spells_what_is_really_there() {
		let d = Path::new("/d");
		for (got, want) in [
			(token(d), "/d/token"),
			(node(d), "/d/node"),
			(device_key(d), "/d/device.key"),
			(signed_out(d), "/d/signed_out"),
			(cache(d), "/d/cache.json"),
			(journal(d), "/d/journal"),
			(outbox(d), "/d/outbox"),
			(tree_journal(d), "/d/tree-journal"),
			(tree_spool(d), "/d/tree-spool"),
			(dock_journal(d), "/d/dock-journal"),
			(dock_spool(d), "/d/dock-spool"),
			(blobs(d), "/d/blobs"),
			(grace(d), "/d/grace.json"),
			(mountpoint(d), "/d/mountpoint"),
			(trash(d), "/d/trash"),
			(adopted(d), "/d/adopted.json"),
			(watch_registry(d), "/d/watch.json"),
			(watch_receipt(d), "/d/watch-receipt.txt"),
			(watch_status(d), "/d/watch-status.json"),
			(ingest_dir(d, "notes_abcd1234"), "/d/ingest/notes_abcd1234"),
			(takeout_dir(d, "shot_abcd1234"), "/d/takeout/shot_abcd1234"),
			(
				ingest_manifest(d, "notes_abcd1234"),
				"/d/ingest/notes_abcd1234/manifest.jsonl",
			),
			(
				ingest_receipt(d, "notes_abcd1234"),
				"/d/ingest/notes_abcd1234/receipt.txt",
			),
			(
				takeout_manifest(d, "shot_abcd1234"),
				"/d/takeout/shot_abcd1234/manifest.jsonl",
			),
			(
				takeout_receipt(d, "shot_abcd1234"),
				"/d/takeout/shot_abcd1234/receipt.txt",
			),
			(
				watch_sent(d, "notes_abcd1234"),
				"/d/ingest/notes_abcd1234/sent.txt",
			),
		] {
			assert_eq!(got, Path::new(want));
		}
	}
}
