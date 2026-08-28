//! [`DocSource`] — a [`Fed`] that re-reads itself when the doc on disk
//! changes. Every long-lived doc reader wants this shape: the doc is the
//! access rule, and a reader that needs a restart to notice a new epoch
//! keeps enforcing the old one.
//!
//! Grown in lasna's `tls.rs` (where the doc is the tunnel's CA) and
//! extracted here once a second reader wanted it.

use std::{
	fmt,
	path::{Path, PathBuf},
	sync::{Arc, Mutex},
	time::SystemTime,
};

use log::{info, warn};
use pool::PoolResult;

use super::{DOC_FILE, Doc, FED_DIR, Fed};

/// `<pool>/fed/doc.json`, verified against `K_ROOT_PUB`, re-read when it
/// changes on disk.
///
/// This reads the doc the way any standalone reader does: a root-signed
/// file, verified with the public half this box was enrolled with. That
/// needs no running node, which is the point — lasna's relay, the first
/// user, must be able to decide who may connect while every node in the
/// family is asleep.
///
/// Re-reading matters more than the cost of a `stat`. A doc at epoch+1
/// that drops a node is the *only* way that node loses access, and a
/// reader that needed restarting to notice would leave the dropped box
/// trusted for as long as nobody thought to bounce the service.
pub struct DocSource {
	fed: Fed,
	path: PathBuf,
	/// Size and mtime of the bytes behind the doc in force. `Fed::accept`
	/// writes `.part`-then-rename, so a change of either means a whole new
	/// file, never a half-written one.
	stamp: Mutex<Option<(SystemTime, u64)>>,
}

impl fmt::Debug for DocSource {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("DocSource")
			.field("path", &self.path)
			.field("epoch", &self.fed.doc().map(|d| d.doc_epoch))
			.finish()
	}
}

impl DocSource {
	/// `Ok(None)` when there is no doc at all — a box that hasn't been
	/// federated is not a broken box, and the caller decides what "no doc"
	/// means for its plane.
	///
	/// A doc that *is* there and doesn't verify is an error, never a shrug:
	/// silently ignoring it would run an enrolled box with the access rules
	/// of an unenrolled one.
	pub fn open(pool_root: &Path, root_pub: &Path) -> PoolResult<Option<Self>> {
		let path = pool_root.join(FED_DIR).join(DOC_FILE);
		if !path.exists() {
			return Ok(None);
		}
		let root = Fed::root_public(root_pub)?;
		let fed = Fed::open(pool_root, root)?;
		let source = Self {
			fed,
			path,
			stamp: Mutex::new(None),
		};
		source.stamp_now();
		Ok(Some(source))
	}

	fn on_disk(&self) -> Option<(SystemTime, u64)> {
		std::fs::metadata(&self.path)
			.ok()
			.map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()))
	}

	fn stamp_now(&self) {
		if let Ok(mut slot) = self.stamp.lock() {
			*slot = self.on_disk();
		}
	}

	/// The doc in force, re-reading first if the file moved under us.
	///
	/// Meant to be called per decision rather than from a polling task: a
	/// stat per check is cheap, and deciding from the bytes that are on disk
	/// *now* is easier to reason about than deciding from whatever a timer
	/// last managed to load.
	pub fn doc(&self) -> Option<Arc<Doc>> {
		if self.stamp.lock().ok().and_then(|s| *s) != self.on_disk() {
			// Stamped before the reload, so bad bytes are complained about once
			// per change rather than once per check.
			self.stamp_now();
			match self.fed.reload() {
				Ok(Some(doc)) => info!(
					"Placement doc reloaded: epoch {}, {} nodes enrolled.",
					doc.doc_epoch,
					doc.nodes.len()
				),
				Ok(None) => warn!(
					"{:?} is gone; no placement doc is in force, so no peer can be \
					 checked against one.",
					self.path
				),
				// `Fed::reload` leaves the doc already in force alone when the new
				// bytes don't verify, which is the safe direction: a bad write
				// must never widen who may connect.
				Err(err) => warn!(
					"{:?} changed and doesn't verify ({err}); keeping the doc already in \
					 force.",
					self.path
				),
			}
		}
		self.fed.doc()
	}
}
