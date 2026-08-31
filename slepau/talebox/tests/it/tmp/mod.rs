//! Where talebox's tests are allowed to put bytes.
//!
//! Shared by every integration binary under `tests/` — each of those is
//! its own crate, so this is one file compiled a few times rather than a
//! copy of the guard per file.

use std::path::Path;

/// A scratch folder that takes itself away again.
///
/// Under the repo's gitignored `.tmp/` rather than a RAM-backed `/tmp`:
/// these hold whole nodes — pools, DBs, media folders, a sonnerie log — so
/// a test that leaves one behind should cost disk, not memory.
///
/// The guard itself is the workspace's one, `common::test_env::TmpDir`
/// (docs/dedup_2026-08-30.md 2.16) — keep-on-panic, path announced. This
/// stays only as the thin repo-`.tmp` wrapper that pins the policy above
/// and the `test_talebox_` prefix, via [`TmpDir::new_disk`].
///
/// [`TmpDir::new_disk`]: common::test_env::TmpDir::new_disk
pub struct TmpDir(common::test_env::TmpDir);

impl TmpDir {
	/// `.tmp/test_talebox_<what>_<pid>_<test>_<n>`, emptied first so a
	/// leftover from a previous *failed* run can't be mistaken for this
	/// one's output.
	pub fn new(what: &str, test: &str) -> Self {
		Self(common::test_env::TmpDir::new_disk(
			&format!("test_talebox_{what}"),
			test,
		))
	}
}

impl std::ops::Deref for TmpDir {
	type Target = Path;
	fn deref(&self) -> &Path { &self.0 }
}

impl AsRef<Path> for TmpDir {
	fn as_ref(&self) -> &Path { &self.0 }
}
