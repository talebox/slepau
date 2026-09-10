//! `dacru pin` — fetching ahead, on purpose (docs/dacru.md §The media
//! room).
//!
//! The other human gesture. `open()` moves a payload because somebody
//! opened it; `pin` moves one because somebody said to keep it — the
//! photos that must be there on the plane. It lands the bytes in the same
//! cache the mount reads and marks them never-evict, and `--off` lets one
//! go again.
//!
//! A one-shot process, like the verbs in [`crate::history`], and for the
//! same reason: it talks to the counter and the blob door directly rather
//! than sharing a running mount's state. **That used to be a race** (R4):
//! a second `BlobCache` over the live directory kept its pins in its own
//! memory and read the sidecar only at open, so the mount could evict a
//! blob this verb had just pinned — each instance also believing it had
//! the whole quota to itself. The core keeps that promise honestly now:
//! `client::blobs` re-reads the pins sidecar *before* it evicts anything,
//! so a pin set here holds over there, and an unpin travels the same way
//! back. What this file has to get right is the other half — opening the
//! *same* directory the mount does, which is [`crate::paths::blobs`]'s
//! answer and nobody else's.

use std::path::Path;

use client::{
	blobs::{BlobCache, CacheError},
	counter as wire,
	secret::{FileToken, TokenStore},
};

use crate::{fmt, history, node_url, paths, session};

/// `dacru pin <path>`, and `dacru pin --off <path>`. A path is resolved
/// by the mount's own `user.talebox.id` badge, like the history verbs;
/// an id typed as-is passes through.
pub fn pin(data: &Path, what: &Path, off: bool) -> i32 {
	let id = match history::id_of(what) {
		Ok(id) => id,
		Err(reason) => {
			eprintln!("{reason}");
			return 1;
		},
	};
	let Some(token) = FileToken::new(paths::token(data)).get() else {
		eprintln!("{}", fmt::sign_in_line());
		return 1;
	};
	let cfg = session::media_config(node_url(data, None));
	let rt = tokio::runtime::Runtime::new().expect("a tokio runtime");
	let record = match rt.block_on(wire::record(&cfg, Some(&token), &id)) {
		Ok(Some(record)) => record,
		Ok(None) => {
			eprintln!("{} isn't on your counter.", what.display());
			return 1;
		},
		Err(reason) => {
			eprintln!("Couldn't ask your node: {reason}");
			return 1;
		},
	};
	let name = if record.name.is_empty() {
		id.clone()
	} else {
		record.name.clone()
	};
	let Some(hex) = record.meta.b3.clone() else {
		eprintln!("{name} has no bytes on your node yet.");
		return 1;
	};
	// The mount's own cache, not a second one beside it
	let mut cache = match BlobCache::open(paths::blobs(data), client::blobs::DEFAULT_QUOTA)
	{
		Ok(cache) => cache,
		Err(err) => {
			eprintln!("Couldn't open your cache at {}: {err}", data.display());
			return 1;
		},
	};
	if off {
		return if cache.unpin(&hex) {
			println!("Unpinned {name}. It can go when the cache needs room.");
			0
		} else {
			println!("{name} wasn't pinned.");
			0
		};
	}
	if !cache.contains(&hex) {
		let bytes = match rt.block_on(client::hosts::blob(&cfg, Some(&token), &hex)) {
			Ok(Some(bytes)) => bytes,
			Ok(None) => {
				eprintln!("Your node doesn't hold {name}'s bytes.");
				return 1;
			},
			Err(reason) => {
				eprintln!("Couldn't fetch {name}: {reason}");
				return 1;
			},
		};
		if let Err(err) = cache.put(&hex, &bytes) {
			match err {
				CacheError::Full => eprintln!(
					"No room for {name} — your cache holds {} of {}. Let something go with \
					 `dacru pin --off <path>`.",
					fmt::bytes(cache.used()),
					fmt::bytes(cache.quota())
				),
				err => eprintln!("Couldn't keep {name}: {err}"),
			}
			return 1;
		}
	}
	if !cache.pin(&hex) {
		eprintln!("Couldn't pin {name}.");
		return 1;
	}
	println!(
		"Pinned {name} — {} of {} kept.",
		fmt::bytes(cache.used()),
		fmt::bytes(cache.quota())
	);
	0
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;

	/// The routing decision, pinned where it lives: the counter is asked
	/// over kurji's own stream, not chunk's — the same door
	/// `dacru/src/main.rs` builds for the media room.
	#[test]
	fn the_verb_asks_media_not_chunk() {
		let cfg = session::media_config("http://tale.example".into());
		assert_eq!(cfg.stream, "/kurji/stream");
		assert!(!cfg.brotli, "only chunk speaks brotli replies");
		assert!(!cfg.primary, "a one-shot verb is nobody's home node");
	}

	/// **R4's other half.** The core keeps a pin across processes by
	/// re-reading the sidecar before it evicts — but only for two caches
	/// over the *same* directory. This verb and the mount must therefore
	/// name that directory the same way, and there is exactly one place
	/// that says what it is.
	#[test]
	fn the_verb_pins_in_the_mounts_own_cache() {
		let t = TmpDir::new("dacru_pin", "same_dir");
		let data = t.path();
		// What `pin` opens…
		let mine = BlobCache::open(paths::blobs(data), 1 << 20).expect("a cache");
		drop(mine);
		// …is what the mount opens (`main.rs`: `paths::blobs(data)`), and a
		// pin set through one instance is honoured by the next
		let a = b"the lake, at noon";
		let hex = blake3::hash(a).to_hex().to_string();
		let mut cli = BlobCache::open(paths::blobs(data), a.len() as u64).expect("a cache");
		cli.put(&hex, a).expect("it fits");
		assert!(cli.pin(&hex), "the CLI pins it");
		let mut mount = BlobCache::open(paths::blobs(data), a.len() as u64).expect("a cache");
		let other = b"the cabin, at dusk!!";
		assert!(
			matches!(
				mount.put(&blake3::hash(other).to_hex().to_string(), other),
				Err(CacheError::Full)
			),
			"the mount refuses rather than evicting what the CLI pinned"
		);
		assert!(mount.contains(&hex), "and the pinned bytes are still there");
	}
}
