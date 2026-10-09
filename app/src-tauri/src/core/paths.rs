//! **Where a family's bytes live** — the app's side of the layout
//! `client::family::store` owns (`docs/family_client.md`, "What a client
//! stores").
//!
//! Every leaf here is per family: one journal, one cache, one token, one
//! delete queue, one media LRU, one told-set. The device key alone is
//! device-wide, and [`Store::device_key_path`] is its one spelling. `None`
//! is the no-family leaf — the screen before first run, which holds nothing
//! and is never read by a family. The spelling of each leaf comes from the
//! store wherever the store names it, so the two can't drift.

use std::{
	collections::HashMap,
	path::{Path, PathBuf},
};

use client::{
	cache::Cache,
	family::store::{Store, write_atomic},
};
use log::warn;
use serde::de::DeserializeOwned;

use super::{Outgoing, SECONDARY_STREAMS, service_of};

/// The family's directory, or the data dir itself before one is chosen.
fn family_dir(store: &Store, root: Option<&[u8; 32]>) -> PathBuf {
	match root {
		Some(root) => store.family_dir(root),
		None => store.data().to_path_buf(),
	}
}

/// The queue: writes local first, unchanged.
pub(crate) fn journal_path(store: &Store, root: Option<&[u8; 32]>) -> PathBuf {
	match root {
		Some(root) => store.journal_path(root),
		None => family_dir(store, None).join("journal"),
	}
}

/// Last-known values per resource, with the journal laid over them.
pub(crate) fn cache_path(store: &Store, root: Option<&[u8; 32]>) -> PathBuf {
	match root {
		Some(root) => store.cache_path(root),
		None => family_dir(store, None).join("cache.json"),
	}
}

/// The session (`client::secret::FileToken`, owner-only), under the family.
pub(crate) fn token_path(store: &Store, root: Option<&[u8; 32]>) -> PathBuf {
	match root {
		Some(root) => store.token_path(root),
		None => family_dir(store, None).join("token"),
	}
}

/// Queued photos: bytes beside the journal that names them.
pub(crate) fn spool_path(store: &Store, root: Option<&[u8; 32]>) -> PathBuf {
	match root {
		Some(root) => store.spool_dir(root),
		None => family_dir(store, None).join("spool"),
	}
}

/// The pocket rides beside the journal, per family: registers and envelopes
/// from one family never hand themselves to another's door (D5–D7).
pub(crate) fn pocket_dir(store: &Store, root: Option<&[u8; 32]>) -> PathBuf {
	match root {
		Some(root) => store.pocket_dir(root),
		None => family_dir(store, None).join("pocket"),
	}
}

/// Viewed media bytes, for offline viewing.
pub(crate) fn blobs_dir(store: &Store, root: Option<&[u8; 32]>) -> PathBuf {
	match root {
		Some(root) => store.media_blobs_dir(root),
		None => family_dir(store, None).join("media_blobs"),
	}
}

/// What this device has already said about this family's notes — the told-set
/// ([`crate::notify::Told`]): the informational rows, and the chat row's own
/// memory of the rooms it has announced.
pub(crate) fn notices_path(store: &Store, root: Option<&[u8; 32]>) -> PathBuf {
	match root {
		Some(root) => store.notices_path(root),
		None => family_dir(store, None).join("notices.json"),
	}
}

/// Notes deleted offline, waiting for the box that answered.
pub(crate) fn deletes_path(store: &Store, root: Option<&[u8; 32]>) -> PathBuf {
	match root {
		Some(root) => store.deletes_path(root),
		None => family_dir(store, None).join("deletes.json"),
	}
}

/// **Replies a bubble typed**, waiting for the box that answers — one leaf per
/// family, the no-family one under the data dir, exactly as the delete queue
/// keeps its own. The device's own act, drained over HTTP
/// ([`crate::http::drain_outbox`]).
pub(crate) fn outbox_path(store: &Store, root: Option<&[u8; 32]>) -> PathBuf {
	family_dir(store, root).join("outbox.json")
}

/// A secondary connection needs a journal to be handed; it never gets a
/// write (`kurji.journal`, `tavla.journal`).
pub(crate) fn secondary_journal_path(
	store: &Store,
	root: Option<&[u8; 32]>,
	stream: &str,
) -> PathBuf {
	family_dir(store, root).join(format!("{}.journal", service_of(stream)))
}

/// A secondary stream's last-known answers — its own namespace, beside
/// chunk's (`kurji_cache.json`, `tavla_cache.json`).
pub(crate) fn secondary_cache_path(
	store: &Store,
	root: Option<&[u8; 32]>,
	stream: &str,
) -> PathBuf {
	let Some(root) = root else {
		return family_dir(store, None).join(format!("{}_cache.json", service_of(stream)));
	};
	match service_of(stream) {
		"kurji" => store.kurji_cache_path(root),
		"tavla" => store.tavla_cache_path(root),
		other => store.family_dir(root).join(format!("{other}_cache.json")),
	}
}

/// tavla's per-family mirror of what this device holds of each conversation
/// — the app's own, beside the stream cache. A whole file per family, so a
/// switch can never read one family's rooms under another's key.
pub(crate) fn tavla_mirror_path(store: &Store, root: Option<&[u8; 32]>) -> PathBuf {
	match root {
		Some(root) => store.tavla_mirror_path(root),
		None => family_dir(store, None).join("tavla_mirror.json"),
	}
}

/// One cache per secondary stream. All or nothing: a family whose caches
/// can't open is a family we don't switch to.
pub(crate) fn open_caches(
	store: &Store,
	root: Option<&[u8; 32]>,
) -> Result<HashMap<String, Cache>, String> {
	SECONDARY_STREAMS
		.iter()
		.map(|stream| {
			Cache::open(secondary_cache_path(store, root, stream))
				.map(|cache| (stream.to_string(), cache))
				.map_err(|err| err.to_string())
		})
		.collect()
}

/// Reads one whole-file JSON leaf of this device's own state — the queue of
/// words, the queue of deletes.
///
/// **A leaf that is not there is a fresh device**, and silence is the honest
/// answer. One that is there and won't parse is a torn write or a shape this
/// build doesn't know: it is *named*, never read as an empty queue — an empty
/// outbox is the member's words gone with nobody told (`client::cache::read`
/// is the same rule). Since [`write_outbox`] and [`write_deletes`] go through
/// the house write (a `tmp` + rename), a torn file cannot be one of ours.
///
/// **One entry the shape left behind must not cost the rest**: what parses is
/// kept, and what doesn't is counted in the warning.
fn read_leaf<T: DeserializeOwned>(path: &Path) -> Vec<T> {
	let raw = match std::fs::read_to_string(path) {
		Ok(raw) => raw,
		Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
			warn!("{} is unreadable ({err}); nothing kept.", path.display());
			return Vec::new();
		},
		Err(_) => return Vec::new(),
	};
	let rows: Vec<serde_json::Value> = match serde_json::from_str(&raw) {
		Ok(rows) => rows,
		Err(err) => {
			warn!("{} won't parse ({err}); nothing kept.", path.display());
			return Vec::new();
		},
	};
	let total = rows.len();
	let kept: Vec<T> = rows
		.into_iter()
		.filter_map(|row| serde_json::from_value(row).ok())
		.collect();
	if kept.len() < total {
		warn!(
			"{}: {} of {total} entries did not match the shape.",
			path.display(),
			total - kept.len()
		);
	}
	kept
}

pub(crate) fn read_deletes(store: &Store, root: Option<&[u8; 32]>) -> Vec<String> {
	read_leaf(&deletes_path(store, root))
}

/// Persists the delete queue; an empty queue leaves no file behind.
pub(crate) fn write_deletes(store: &Store, root: Option<&[u8; 32]>, ids: &[String]) {
	let path = deletes_path(store, root);
	if ids.is_empty() {
		std::fs::remove_file(&path).ok();
		return;
	}
	let text = serde_json::to_string(ids).unwrap_or_default();
	if let Err(err) = write_atomic(&path, text.as_bytes()) {
		warn!("Couldn't keep the delete queue: {err}");
	}
}

pub(crate) fn read_outbox(store: &Store, root: Option<&[u8; 32]>) -> Vec<Outgoing> {
	read_leaf(&outbox_path(store, root))
}

/// Persists the reply outbox; an empty outbox leaves no file behind. The same
/// house write the delete queue keeps — the member's words are not lost to a
/// kill mid-write. **`Err` is the disk refusing to keep them**, which
/// [`crate::core::Shell::queue_reply`] hands to the member rather than promising
/// a queue that isn't there.
pub(crate) fn write_outbox(
	store: &Store,
	root: Option<&[u8; 32]>,
	out: &[Outgoing],
) -> Result<(), String> {
	let path = outbox_path(store, root);
	if out.is_empty() {
		std::fs::remove_file(&path).ok();
		return Ok(());
	}
	let text = serde_json::to_string(out).map_err(|err| err.to_string())?;
	write_atomic(&path, text.as_bytes()).map_err(|err| err.to_string())
}
