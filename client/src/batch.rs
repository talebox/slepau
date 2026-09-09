//! Batched uploads for the ingest doors (`docs/anchor.md` §ingest, M1).
//!
//! The core grows batching as a core feature — 300k HTTP roundtrips is
//! not a plan. Three doors, all under the logged-in token:
//!
//! - `have` — hashes in, the missing set out, ≤[`MAX_HASHES`] per ask.
//! - `send_blobs` — the missing content, coalesced into multipart
//!   requests bounded by [`MAX_BYTES`] and [`MAX_PARTS`]; a blob the node
//!   already has comes back `landed` (idempotent by content address).
//! - `tree` — the manifest's entries upserted under `hosts/<host>/…`,
//!   ≤[`MAX_HASHES`] per call.
//!
//! The splitting ([`split`]) and framing ([`multipart`]) are pure and
//! tested here without a server; the senders retry with backoff on
//! network errors and 5xx (a 4xx is a refusal to surface, never to retry)
//! and ride the same hand-rolled HTTP `conn::login` uses — one TLS stack
//! for the whole core.
//!
//! Every door takes a `run` — one [`run_id`] per ingest, stamped on each
//! call as [`X_BATCH`] — so media files a run's content under one
//! `arrival.batch` and the librarian can hold it as one group
//! (`docs/lanli.md` §Groups). `None` is a call that isn't a run: the
//! mount's write-through, a rehearsal's have.

use std::{
	collections::HashSet,
	path::PathBuf,
	time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

/// Where the doors are on a monolithic node, like `conn::MEDIA_POST`
pub const HAVE: &str = "/kurji/ingest/have";
pub const BLOBS: &str = "/kurji/ingest/blobs";
pub const TREE: &str = "/kurji/ingest/tree";

/// Blob bytes per request. Parts add ~150 bytes of framing each, so even
/// a full request stays well under nginx's 200M body cap.
pub const MAX_BYTES: u64 = 128 * 1024 * 1024;
/// Parts per blobs request
pub const MAX_PARTS: usize = 1_000;
/// Hashes per `have` ask, and entries per `tree` call
pub const MAX_HASHES: usize = 10_000;

/// The header a run's id rides on — the same one the web's drop id takes
/// on `POST /kurji/kurji`, so media keeps both as `arrival.batch`.
pub const X_BATCH: &str = "X-Batch";

/// One ingest run's id: `ingest_<seconds since the epoch, base 36>_<6
/// random base-36 chars>` — the web's `drop_<ts>_<rand>` shape with the
/// door's name on it. dacru mints one per `ingest`, `adopt` and `watch`
/// cycle, stamps every call of that run with it, and writes it in the
/// receipt, so a night's ingest can be matched to what the librarian
/// grouped. Only `[0-9a-z_]`: header-clean, and exactly what media keeps.
pub fn run_id() -> String {
	let secs = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map(|d| d.as_secs())
		.unwrap_or(0);
	let tail: String = (0..6)
		.map(|_| BASE36[(rand::random::<u32>() % 36) as usize] as char)
		.collect();
	format!("ingest_{}_{tail}", base36(secs))
}

const BASE36: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

/// `n` in base 36, lowercase — what JavaScript's `toString(36)` prints
fn base36(mut n: u64) -> String {
	if n == 0 {
		return "0".into();
	}
	let mut out = Vec::new();
	while n > 0 {
		out.push(BASE36[(n % 36) as usize]);
		n /= 36;
	}
	out.reverse();
	String::from_utf8(out).expect("base-36 digits are ascii")
}

/// One piece of content to send: its address, its weight, where its bytes
/// live. Two equal files are one blob — dedup happens before this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blob {
	/// Full blake3 of the contents, 64 lowercase hex chars
	pub hash: String,
	pub size: u64,
	pub path: PathBuf,
}

/// A blob the node said no to, and why
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Refusal {
	pub hash: String,
	pub why: String,
}

/// What a blobs request came back with. Every hash sent must show up in
/// one of the two lists — [`unaccounted`] finds any that didn't.
#[derive(Debug, Default, Deserialize)]
pub struct BlobsReply {
	#[serde(default)]
	pub landed: Vec<String>,
	#[serde(default)]
	pub refused: Vec<Refusal>,
}

/// One tree line as the wire carries it — the manifest's shape, with the
/// hash optional (a directory has none).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TreeEntry {
	/// Relative to the ingest root, `/`-separated
	pub path: String,
	pub kind: String,
	pub size: u64,
	/// Nanoseconds since the epoch
	pub mtime: u64,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub blake3: Option<String>,
}

/// Splits blobs into requests: each batch holds ≤[`MAX_PARTS`] parts and
/// ≤[`MAX_BYTES`] of content — except a single blob bigger than the bound,
/// which gets a request of its own.
pub fn split(blobs: impl IntoIterator<Item = Blob>) -> Vec<Vec<Blob>> {
	let mut out: Vec<Vec<Blob>> = Vec::new();
	let mut batch: Vec<Blob> = Vec::new();
	let mut bytes: u64 = 0;
	for blob in blobs {
		if !batch.is_empty() && (batch.len() >= MAX_PARTS || bytes + blob.size > MAX_BYTES) {
			out.push(std::mem::take(&mut batch));
			bytes = 0;
		}
		bytes += blob.size;
		batch.push(blob);
	}
	if !batch.is_empty() {
		out.push(batch);
	}
	out
}

/// One multipart request, ready to POST
pub struct Multipart {
	/// `multipart/form-data; boundary=…`
	pub content_type: String,
	pub body: Vec<u8>,
}

/// Frames parts as `multipart/form-data`: each part's name is the 64-hex
/// blake3, its body the raw bytes, `application/octet-stream`. Hand-rolled
/// and dependency-free, like the rest of the core's HTTP.
pub fn multipart<'a>(parts: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Multipart {
	// Long and random: no content can plausibly contain it
	let boundary = format!("talebox-{:032x}", rand::random::<u128>());
	let mut body = Vec::new();
	for (name, bytes) in parts {
		body.extend_from_slice(
			format!(
				"--{boundary}\r\ncontent-disposition: form-data; name=\"{name}\"\r\n\
				 content-type: application/octet-stream\r\n\r\n"
			)
			.as_bytes(),
		);
		body.extend_from_slice(bytes);
		body.extend_from_slice(b"\r\n");
	}
	body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
	Multipart {
		content_type: format!("multipart/form-data; boundary={boundary}"),
		body,
	}
}

/// The hashes a reply forgot to answer for. The contract says every part
/// either lands or is refused; anything else must surface, not vanish.
pub fn unaccounted(sent: &[Blob], reply: &BlobsReply) -> Vec<String> {
	let answered: HashSet<&str> = reply
		.landed
		.iter()
		.map(String::as_str)
		.chain(reply.refused.iter().map(|r| r.hash.as_str()))
		.collect();
	sent
		.iter()
		.filter(|b| !answered.contains(b.hash.as_str()))
		.map(|b| b.hash.clone())
		.collect()
}

/// The `have` ask, chunked at [`MAX_HASHES`] — one JSON body per request
pub fn have_bodies(hashes: &[String]) -> Vec<String> {
	hashes
		.chunks(MAX_HASHES)
		.map(|c| serde_json::json!({ "hashes": c }).to_string())
		.collect()
}

/// The `tree` upsert, chunked at [`MAX_HASHES`] entries per request
pub fn tree_bodies(host: &str, root: &str, entries: &[TreeEntry]) -> Vec<String> {
	entries
		.chunks(MAX_HASHES)
		.map(|c| serde_json::json!({ "host": host, "root": root, "entries": c }).to_string())
		.collect()
}

#[cfg(feature = "conn")]
mod wire {
	use std::time::Duration;

	use super::*;
	use crate::conn::{self, Config};

	/// Attempts per request. Network errors and 5xx wait and go again
	/// ([`RETRY_START`], doubling); a 4xx is an answer, not a weather
	/// condition, and returns at once.
	const TRIES: u32 = 4;
	const RETRY_START: Duration = Duration::from_secs(1);

	/// One request end to end: POST, bounded retries with backoff, and the
	/// 2xx body out. `Err` carries the refusal or the last failure.
	async fn call(
		cfg: &Config,
		endpoint: &str,
		token: Option<&str>,
		headers: &[(&str, &str)],
		content_type: &str,
		body: Vec<u8>,
	) -> Result<String, String> {
		let patience = conn::upload_timeout(body.len());
		let mut wait = RETRY_START;
		let mut last = String::new();
		for attempt in 0..TRIES {
			if attempt > 0 {
				tokio::time::sleep(wait).await;
				wait *= 2;
			}
			let posted = tokio::time::timeout(
				patience,
				conn::post_raw_with(cfg, endpoint, token, content_type, headers, &body),
			)
			.await;
			match posted {
				Ok(Ok((status, text))) if (200..300).contains(&status) => return Ok(text),
				Ok(Ok((status, text))) if status < 500 => {
					let reason = text.trim();
					return Err(if reason.is_empty() {
						format!("the node answered {status}")
					} else {
						format!("{status}: {reason}")
					});
				},
				Ok(Ok((status, _))) => last = format!("the node answered {status}"),
				Ok(Err(why)) => last = why,
				Err(_) => last = "the request took too long".into(),
			}
		}
		Err(last)
	}

	fn garbled<E>(_: E) -> String { "the node's answer didn't make sense".into() }

	/// The run's stamp as request headers: `X-Batch: <run>`, or nothing
	fn stamp(run: Option<&str>) -> Vec<(&'static str, &str)> {
		run.map(|r| vec![(X_BATCH, r)]).unwrap_or_default()
	}

	/// Asks the node which of `hashes` it doesn't have yet. Any number in;
	/// the asks go out ≤[`MAX_HASHES`] at a time. `run` stamps the asks
	/// (harmless here — nothing lands — but one id for the whole run).
	pub async fn have(
		cfg: &Config,
		token: Option<&str>,
		run: Option<&str>,
		hashes: &[String],
	) -> Result<Vec<String>, String> {
		#[derive(Deserialize)]
		struct Reply {
			missing: Vec<String>,
		}
		let headers = stamp(run);
		let mut missing = Vec::new();
		for body in have_bodies(hashes) {
			let text = call(
				cfg,
				HAVE,
				token,
				&headers,
				"application/json",
				body.into_bytes(),
			)
			.await?;
			let reply: Reply = serde_json::from_str(&text).map_err(garbled)?;
			missing.extend(reply.missing);
		}
		Ok(missing)
	}

	/// Sends one batch (a [`split`] output) as one multipart request. A
	/// file that turned unreadable since it was hashed becomes a local
	/// refusal rather than sinking the run. `run` is the stamp media keeps
	/// on everything that lands here (`arrival.batch`).
	pub async fn send_blobs(
		cfg: &Config,
		token: Option<&str>,
		run: Option<&str>,
		batch: &[Blob],
	) -> Result<BlobsReply, String> {
		let mut reply = BlobsReply::default();
		let mut parts: Vec<(String, Vec<u8>)> = Vec::with_capacity(batch.len());
		for blob in batch {
			match std::fs::read(&blob.path) {
				Ok(bytes) => parts.push((blob.hash.clone(), bytes)),
				Err(err) => reply.refused.push(Refusal {
					hash: blob.hash.clone(),
					why: format!("couldn't read it here: {err}"),
				}),
			}
		}
		if parts.is_empty() {
			return Ok(reply);
		}
		let m = multipart(parts.iter().map(|(n, b)| (n.as_str(), b.as_slice())));
		let text = call(cfg, BLOBS, token, &stamp(run), &m.content_type, m.body).await?;
		let server: BlobsReply = serde_json::from_str(&text).map_err(garbled)?;
		reply.landed = server.landed;
		reply.refused.extend(server.refused);
		Ok(reply)
	}

	/// Upserts tree entries under `hosts/<host>/…`, ≤[`MAX_HASHES`] per
	/// call. Returns `(created, updated)` summed over the calls. `run`
	/// stamps the calls like the others'.
	pub async fn tree(
		cfg: &Config,
		token: Option<&str>,
		run: Option<&str>,
		host: &str,
		root: &str,
		entries: &[TreeEntry],
	) -> Result<(u64, u64), String> {
		#[derive(Deserialize)]
		struct Reply {
			#[serde(default)]
			created: u64,
			#[serde(default)]
			updated: u64,
		}
		let headers = stamp(run);
		let (mut created, mut updated) = (0, 0);
		for body in tree_bodies(host, root, entries) {
			let text = call(
				cfg,
				TREE,
				token,
				&headers,
				"application/json",
				body.into_bytes(),
			)
			.await?;
			let reply: Reply = serde_json::from_str(&text).map_err(garbled)?;
			created += reply.created;
			updated += reply.updated;
		}
		Ok((created, updated))
	}
}

#[cfg(feature = "conn")]
pub use wire::{have, send_blobs, tree};

#[cfg(test)]
mod tests {
	use super::*;

	fn blob(hash: &str, size: u64) -> Blob {
		Blob {
			hash: hash.into(),
			size,
			path: PathBuf::from(hash),
		}
	}

	#[test]
	fn a_run_id_is_the_drop_shape_with_the_door_on_it() {
		let id = run_id();
		let mut parts = id.split('_');
		assert_eq!(parts.next(), Some("ingest"), "{id}");
		let ts = parts.next().expect("a timestamp");
		let secs = u64::from_str_radix(ts, 36).expect("base-36 seconds");
		let now = SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.unwrap()
			.as_secs();
		assert!(now.abs_diff(secs) < 60, "minted just now: {id}");
		let tail = parts.next().expect("a random tail");
		assert_eq!(tail.len(), 6, "{id}");
		assert_eq!(parts.next(), None, "three parts and no more: {id}");
		assert!(
			id.bytes()
				.all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'_'),
			"header-clean, and exactly what media keeps: {id}"
		);
		assert_ne!(run_id(), id, "two mints differ");
	}

	#[test]
	fn base36_prints_what_javascript_prints() {
		// `(1756000000).toString(36)` in node
		assert_eq!(base36(1_756_000_000), "t1h69s");
		assert_eq!(base36(0), "0");
		assert_eq!(base36(35), "z");
		assert_eq!(base36(36), "10");
		for n in [1u64, 1295, 1296, u64::MAX] {
			assert_eq!(u64::from_str_radix(&base36(n), 36), Ok(n));
		}
	}

	#[test]
	fn small_files_coalesce_and_the_part_bound_holds() {
		let blobs: Vec<Blob> = (0..2500).map(|i| blob(&format!("{i:064x}"), 1)).collect();
		let batches = split(blobs);
		assert_eq!(
			batches.iter().map(|b| b.len()).collect::<Vec<_>>(),
			vec![1000, 1000, 500],
			"1000 parts per request, nothing dropped"
		);
	}

	#[test]
	fn the_byte_bound_splits_where_it_must() {
		const MB: u64 = 1024 * 1024;
		let batches = split(vec![
			blob("aa", 50 * MB),
			blob("bb", 50 * MB),
			blob("cc", 28 * MB),
			blob("dd", 50 * MB),
		]);
		let names: Vec<Vec<&str>> = batches
			.iter()
			.map(|b| b.iter().map(|x| x.hash.as_str()).collect())
			.collect();
		// 50+50+28 = 128MB exactly fits; the next 50 starts a new request
		assert_eq!(names, vec![vec!["aa", "bb", "cc"], vec!["dd"]]);
	}

	#[test]
	fn an_oversize_file_rides_alone() {
		const MB: u64 = 1024 * 1024;
		let batches = split(vec![
			blob("aa", 100 * MB),
			blob("big", MAX_BYTES + 1),
			blob("bb", 10 * MB),
		]);
		let names: Vec<Vec<&str>> = batches
			.iter()
			.map(|b| b.iter().map(|x| x.hash.as_str()).collect())
			.collect();
		assert_eq!(names, vec![vec!["aa"], vec!["big"], vec!["bb"]]);
	}

	/// A strict little parser: asserts the framing while it reads, and
	/// hands back `(name, bytes)` for the fidelity check.
	fn parts_of(m: &Multipart) -> Vec<(String, Vec<u8>)> {
		let boundary = m
			.content_type
			.strip_prefix("multipart/form-data; boundary=")
			.expect("the content-type names its boundary");
		let mut chunks = split_on(&m.body, format!("--{boundary}").as_bytes());
		assert_eq!(chunks.remove(0), b"", "the body starts at the boundary");
		let tail = chunks.pop().expect("a closing boundary");
		assert_eq!(tail, b"--\r\n", "and ends closed");
		chunks
			.into_iter()
			.map(|c| {
				let c = c.strip_prefix(b"\r\n").expect("CRLF after the boundary");
				let c = c.strip_suffix(b"\r\n").expect("CRLF after the bytes");
				let at = find(c, b"\r\n\r\n").expect("a blank line after the headers");
				let head = String::from_utf8(c[..at].to_vec()).unwrap();
				assert!(head.contains("content-type: application/octet-stream"));
				let name = head
					.split_once("name=\"")
					.expect("a form-data name")
					.1
					.split_once('"')
					.unwrap()
					.0;
				(name.to_owned(), c[at + 4..].to_vec())
			})
			.collect()
	}

	fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
		hay.windows(needle.len()).position(|w| w == needle)
	}

	fn split_on<'a>(hay: &'a [u8], sep: &[u8]) -> Vec<&'a [u8]> {
		let mut out = Vec::new();
		let mut rest = hay;
		while let Some(at) = find(rest, sep) {
			out.push(&rest[..at]);
			rest = &rest[at + sep.len()..];
		}
		out.push(rest);
		out
	}

	#[test]
	fn a_multipart_body_reads_back_byte_for_byte() {
		let a = (
			"a".repeat(64),
			b"line\r\n--tricky\r\nmore\"bytes\"".to_vec(),
		);
		let b = ("b".repeat(64), vec![0u8, 255, 13, 10, 13, 10, 7]);
		let m = multipart([
			(a.0.as_str(), a.1.as_slice()),
			(b.0.as_str(), b.1.as_slice()),
		]);
		assert_eq!(parts_of(&m), vec![a, b]);
	}

	#[test]
	fn the_have_asks_in_bounded_chunks() {
		let hashes: Vec<String> = (0..(MAX_HASHES * 2 + 1))
			.map(|i| format!("{i:064x}"))
			.collect();
		let bodies = have_bodies(&hashes);
		let sizes: Vec<usize> = bodies
			.iter()
			.map(|b| {
				let v: serde_json::Value = serde_json::from_str(b).unwrap();
				v["hashes"].as_array().unwrap().len()
			})
			.collect();
		assert_eq!(sizes, vec![MAX_HASHES, MAX_HASHES, 1]);
		let first: serde_json::Value = serde_json::from_str(&bodies[0]).unwrap();
		assert_eq!(first["hashes"][0], hashes[0], "hashes ride unchanged");
	}

	#[test]
	fn a_tree_post_names_host_and_root_and_skips_an_absent_hash() {
		let entries = vec![
			TreeEntry {
				path: "a.txt".into(),
				kind: "file".into(),
				size: 3,
				mtime: 9,
				blake3: Some("aa".into()),
			},
			TreeEntry {
				path: "b".into(),
				kind: "dir".into(),
				size: 0,
				mtime: 9,
				blake3: None,
			},
		];
		let bodies = tree_bodies("anna-laptop", "/home/anna", &entries);
		assert_eq!(bodies.len(), 1);
		let v: serde_json::Value = serde_json::from_str(&bodies[0]).unwrap();
		assert_eq!(v["host"], "anna-laptop");
		assert_eq!(v["root"], "/home/anna");
		assert_eq!(v["entries"].as_array().unwrap().len(), 2);
		assert_eq!(v["entries"][0]["blake3"], "aa");
		assert!(
			v["entries"][1].get("blake3").is_none(),
			"an absent hash is absent, not null"
		);
	}

	#[test]
	fn every_sent_hash_must_be_answered_for() {
		let sent = vec![blob("aa", 1), blob("bb", 1), blob("cc", 1)];
		let reply = BlobsReply {
			landed: vec!["aa".into()],
			refused: vec![Refusal {
				hash: "bb".into(),
				why: "too weird".into(),
			}],
		};
		assert_eq!(unaccounted(&sent, &reply), vec!["cc".to_string()]);
		let full = BlobsReply {
			landed: vec!["aa".into(), "cc".into()],
			refused: vec![Refusal {
				hash: "bb".into(),
				why: "too weird".into(),
			}],
		};
		assert!(unaccounted(&sent, &full).is_empty());
	}
}
