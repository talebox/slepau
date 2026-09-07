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
//! than sharing a running mount's state. The promise survives anyway —
//! `client::blobs` writes the pinned addresses beside the fanout, and
//! every cache that opens there reads them back, so a pin outlives the
//! mount, the restart, and the morning.

use std::path::Path;

use client::{
	blobs::{BlobCache, CacheError},
	conn::Config,
	counter as wire,
	secret::{FileToken, TokenStore},
};

use crate::{history, ingest::fmt_bytes, node_url};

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
	let Some(token) = FileToken::new(data.join("token")).get() else {
		eprintln!("Sign in first: `dacru login <user>`.");
		return 1;
	};
	let cfg = media_config(node_url(data, None));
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
	let mut cache = match BlobCache::open(data.join("blobs"), client::blobs::DEFAULT_QUOTA)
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
					fmt_bytes(cache.used()),
					fmt_bytes(cache.quota())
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
		fmt_bytes(cache.used()),
		fmt_bytes(cache.quota())
	);
	0
}

/// A media-door config: the same node, media's own stream and blobs.
/// Written here rather than borrowed from the binary so the verb works
/// wherever the library is driven.
fn media_config(node: String) -> Config {
	Config {
		node,
		stream: wire::STREAM.into(),
		brotli: false,
		primary: false,
		pocket: None,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The routing decision, pinned where it lives: the counter is asked
	/// over media's own stream, not chunk's — the same door
	/// `dacru/src/main.rs` builds for the media room.
	#[test]
	fn the_verb_asks_media_not_chunk() {
		let cfg = media_config("http://tale.example".into());
		assert_eq!(cfg.stream, "/media/stream");
		assert!(!cfg.brotli, "only chunk speaks brotli replies");
		assert!(!cfg.primary, "a one-shot verb is nobody's home node");
	}
}
