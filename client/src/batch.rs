//! Batched uploads for the ingest doors (`docs/anchor.md` §ingest, M1).
//!
//! The core grows batching as a core feature — 300k HTTP roundtrips is
//! not a plan. Four doors, all under the logged-in token:
//!
//! - `have` — hashes in, the missing set out, ≤[`MAX_HASHES`] per ask.
//! - `send_blobs` — the missing content, coalesced into multipart
//!   requests bounded by [`MAX_BYTES`] and [`MAX_PARTS`]; a blob the node
//!   already has comes back `landed` (idempotent by content address), and
//!   a request the door caps whole (413) comes back all-`refused`
//!   ([`TOO_BIG`]) — an answer to keep going past, never a dead run.
//! - `send_blob_sliced` — one blob too big for a batch, crossed through
//!   its own door ([`BLOB`]) in bounded slices; a kill resumes at the
//!   node's acked offset (a 409 answers where to pick up).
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
/// One blob in slices: `POST {BLOB}/<hash>?size=…&offset=…`, raw bytes
pub const BLOB: &str = "/kurji/ingest/blob";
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

/// The `why` every blob aboard gets when the node's door caps the whole
/// request (HTTP 413). User-facing — it rides receipts — and the tell
/// dacru's send gate matches on to keep a capped blob home instead of
/// re-reading it every pass.
pub const TOO_BIG: &str = "too big to send in one piece — it stayed home";

/// The `why` a blob gets when its file's size on disk no longer matches
/// the manifest's. The size was hashed into the plan — and promised as
/// the request's content-length — so sending what's there now could only
/// land a lie or tear the request. It stays home, before any of its bytes
/// go out; a later pass hashes what's actually there.
pub const CHANGED: &str = "changed size since it was hashed — it stayed home";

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
/// ≤[`MAX_BYTES`] of content. Feed it what [`plan`] calls small — a blob
/// bigger than the bound would get a request of its own here, which is
/// exactly the request the door caps.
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

/// The send's whole shape, one partition ahead of the wire.
pub struct Plan {
	/// Multipart batches, [`split`]'s bounds — the coalescing lane
	pub batches: Vec<Vec<Blob>>,
	/// Everything bigger than one request's worth — the sliced door's list
	pub big: Vec<Blob>,
}

/// Partitions blobs by `cap` — one request's worth, [`MAX_BYTES`] in
/// production — then batches the small side. The big side crosses through
/// [`send_blob_sliced`]: a blob the multipart door could only cap whole
/// (413) lands fine as slices, so nothing rides alone into a wall anymore.
pub fn plan(blobs: impl IntoIterator<Item = Blob>, cap: u64) -> Plan {
	let (big, small): (Vec<Blob>, Vec<Blob>) =
		blobs.into_iter().partition(|b| b.size > cap);
	Plan {
		batches: split(small),
		big,
	}
}

/// One stretch of a request body: bytes already in hand, or a file range
/// left on disk until the wire copies it out through a bounded buffer
/// (`conn`'s body writer). This is what lets a batch cross without ever
/// being whole in memory — and lets its length be promised up front.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
	/// In hand: framing, or a harness's synthetic part
	Bytes(Vec<u8>),
	/// `len` bytes of `path`, starting at `offset`
	File {
		path: PathBuf,
		offset: u64,
		len: u64,
	},
}

impl Segment {
	/// Exactly what this puts on the wire — a file range answers from the
	/// plan, not the disk
	pub fn len(&self) -> u64 {
		match self {
			Segment::Bytes(b) => b.len() as u64,
			Segment::File { len, .. } => *len,
		}
	}
}

/// One multipart request, ready to POST: the framing in hand, the blob
/// bytes as file ranges — so the content-length is knowable unread and no
/// blob is ever whole in memory.
pub struct Multipart {
	/// `multipart/form-data; boundary=…`
	pub content_type: String,
	/// The body, in wire order
	pub segments: Vec<Segment>,
}

impl Multipart {
	/// The body's exact weight — the content-length, before any file is read
	pub fn len(&self) -> u64 { self.segments.iter().map(Segment::len).sum() }

	/// The whole body in hand — reads every file range back. For the golden
	/// test and a harness's small synthetic batch; the sending lane streams
	/// [`Self::segments`] and never holds this.
	pub fn bytes(&self) -> std::io::Result<Vec<u8>> {
		use std::io::{Read, Seek, SeekFrom};
		let mut out = Vec::with_capacity(self.len() as usize);
		for seg in &self.segments {
			match seg {
				Segment::Bytes(b) => out.extend_from_slice(b),
				Segment::File { path, offset, len } => {
					let mut file = std::fs::File::open(path)?;
					file.seek(SeekFrom::Start(*offset))?;
					file.take(*len).read_to_end(&mut out)?;
				},
			}
		}
		Ok(out)
	}
}

/// Frames parts as `multipart/form-data`: each part's name is the 64-hex
/// blake3, its body the raw bytes, `application/octet-stream`. Hand-rolled
/// and dependency-free, like the rest of the core's HTTP. This one takes
/// bytes in hand — the test harness's lane; [`multipart_blobs`] is the
/// sending lane, which leaves them on disk.
pub fn multipart<'a>(parts: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Multipart {
	frame(
		parts
			.into_iter()
			.map(|(name, bytes)| (name, Segment::Bytes(bytes.to_vec()))),
	)
}

/// [`multipart`] with every part's bytes left on disk as a file range the
/// wire streams. Same framer, so the wire bytes can't drift from the
/// in-hand lane's (the golden test holds them together). Sizes come from
/// the manifest — the caller vouches the files still match them
/// ([`send_blobs`] refuses the ones that don't before building this).
pub fn multipart_blobs<'a>(blobs: impl IntoIterator<Item = &'a Blob>) -> Multipart {
	frame(blobs.into_iter().map(|b| {
		(b.hash.as_str(), Segment::File {
			path: b.path.clone(),
			offset: 0,
			len: b.size,
		})
	}))
}

/// The one framer under both builders. Framing coalesces into the
/// neighboring in-hand bytes, so an all-bytes body is a single segment —
/// exactly the one `Vec<u8>` the old builder made.
fn frame<'a>(parts: impl IntoIterator<Item = (&'a str, Segment)>) -> Multipart {
	// Long and random: no content can plausibly contain it
	let boundary = format!("talebox-{:032x}", rand::random::<u128>());
	let mut segments = Vec::new();
	let mut pending = Vec::new();
	for (name, content) in parts {
		pending.extend_from_slice(
			format!(
				"--{boundary}\r\ncontent-disposition: form-data; name=\"{name}\"\r\n\
				 content-type: application/octet-stream\r\n\r\n"
			)
			.as_bytes(),
		);
		match content {
			Segment::Bytes(bytes) => pending.extend_from_slice(&bytes),
			file => {
				segments.push(Segment::Bytes(std::mem::take(&mut pending)));
				segments.push(file);
			},
		}
		pending.extend_from_slice(b"\r\n");
	}
	pending.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
	segments.push(Segment::Bytes(pending));
	Multipart {
		content_type: format!("multipart/form-data; boundary={boundary}"),
		segments,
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

	/// A call that didn't land: the node's status when it answered at all —
	/// so a caller can treat one answer (a 413 on blobs) as refusals — or
	/// `None` for weather: timeouts, dial failures, a run of 5xx. `body` is
	/// the raw answer when there was one — a 409 on the sliced door carries
	/// where to pick up.
	struct CallErr {
		status: Option<u16>,
		why: String,
		body: String,
	}

	impl CallErr {
		fn weather(why: String) -> Self {
			Self {
				status: None,
				why,
				body: String::new(),
			}
		}
	}

	/// One request end to end: POST, bounded retries with backoff, and the
	/// 2xx body out. `body` is the streaming seam ([`conn::Body`]): bytes in
	/// hand or segments read off disk — replayable either way, so a retry
	/// re-reads the files instead of holding them. `Err` carries the refusal
	/// or the last failure.
	async fn call(
		cfg: &Config,
		endpoint: &str,
		token: Option<&str>,
		headers: &[(&str, &str)],
		content_type: &str,
		body: conn::Body<'_>,
	) -> Result<String, CallErr> {
		let patience = conn::upload_timeout(body.len() as usize);
		let mut wait = RETRY_START;
		let mut last = CallErr::weather(String::new());
		for attempt in 0..TRIES {
			if attempt > 0 {
				tokio::time::sleep(wait).await;
				wait *= 2;
			}
			let posted = tokio::time::timeout(
				patience,
				conn::send_body(cfg, "POST", endpoint, token, content_type, headers, body),
			)
			.await;
			match posted {
				Ok(Ok((status, text))) if (200..300).contains(&status) => return Ok(text),
				Ok(Ok((status, text))) if status < 500 => {
					let reason = text.trim();
					let why = if reason.is_empty() {
						format!("the node answered {status}")
					} else {
						format!("{status}: {reason}")
					};
					return Err(CallErr {
						status: Some(status),
						why,
						body: text,
					});
				},
				Ok(Ok((status, _))) => {
					last = CallErr {
						status: Some(status),
						why: format!("the node answered {status}"),
						body: String::new(),
					}
				},
				Ok(Err(why)) => last = CallErr::weather(why),
				Err(_) => last = CallErr::weather("the request took too long".into()),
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
				conn::Body::Bytes(body.as_bytes()),
			)
			.await
			.map_err(|e| e.why)?;
			let reply: Reply = serde_json::from_str(&text).map_err(garbled)?;
			missing.extend(reply.missing);
		}
		Ok(missing)
	}

	/// Sends one batch (a [`split`] output) as one multipart request, the
	/// blob bytes streamed off disk ([`multipart_blobs`]) — a full batch
	/// costs a bounded buffer on the wire, never a copy of itself in
	/// memory. The manifest's sizes become the request's content-length, so
	/// every file is held against them first: one that turned unreadable —
	/// or whose size changed since it was hashed ([`CHANGED`]) — becomes a
	/// local refusal before any of its bytes go out, rather than sinking
	/// the run or tearing the request. A request the door caps whole (413)
	/// comes back with every blob aboard refused ([`TOO_BIG`]) — the caller
	/// keeps going and the tree still files. `run` is the stamp media keeps
	/// on everything that lands here (`arrival.batch`).
	pub async fn send_blobs(
		cfg: &Config,
		token: Option<&str>,
		run: Option<&str>,
		batch: &[Blob],
	) -> Result<BlobsReply, String> {
		let mut reply = BlobsReply::default();
		let mut sound: Vec<&Blob> = Vec::with_capacity(batch.len());
		for blob in batch {
			// Open + stat: exactly the failures that must stay local
			// refusals. The wire re-opens the file to stream it, but by
			// then a failure could only be weather or a torn request.
			match std::fs::File::open(&blob.path).and_then(|f| f.metadata()) {
				Ok(m) if m.len() == blob.size => sound.push(blob),
				Ok(_) => reply.refused.push(Refusal {
					hash: blob.hash.clone(),
					why: CHANGED.into(),
				}),
				Err(err) => reply.refused.push(Refusal {
					hash: blob.hash.clone(),
					why: format!("couldn't read it here: {err}"),
				}),
			}
		}
		if sound.is_empty() {
			return Ok(reply);
		}
		let m = multipart_blobs(sound.iter().copied());
		let body = conn::Body::Segments(&m.segments);
		let text = match call(cfg, BLOBS, token, &stamp(run), &m.content_type, body).await {
			Ok(text) => text,
			// The door capped the whole request: an answer about size, not
			// weather. Every blob aboard stays home, named, and the run
			// keeps going.
			Err(e) if e.status == Some(413) => {
				reply.refused.extend(sound.iter().map(|b| Refusal {
					hash: b.hash.clone(),
					why: TOO_BIG.into(),
				}));
				return Ok(reply);
			},
			Err(e) => return Err(e.why),
		};
		let server: BlobsReply = serde_json::from_str(&text).map_err(garbled)?;
		reply.landed = server.landed;
		reply.refused.extend(server.refused);
		Ok(reply)
	}

	/// Sends one blob through the sliced door ([`BLOB`]): raw slices of
	/// ≤`slice` bytes each, streamed off disk a bounded buffer at a time,
	/// `offset` naming where the bytes go. The node's answer is the truth
	/// about progress — an append comes back with the new acked offset, a
	/// 409 with the offset
	/// to pick up at (ask-by-sending: a resumed file's first slice at 0
	/// learns where it left off and seeks there), `landed` ends it, and a
	/// `refused` (the finished bytes didn't answer to their name) becomes a
	/// [`Refusal`] so the caller starts the blob over clean. A slice the
	/// door caps (413) is refused [`TOO_BIG`] like a capped batch — slices
	/// are cut under every cap, so it shouldn't happen, but the answer
	/// exists. `on_resume` hears the offset when the node already held part
	/// of this blob — the caller's one warm line.
	pub async fn send_blob_sliced(
		cfg: &Config,
		token: Option<&str>,
		run: Option<&str>,
		blob: &Blob,
		slice: u64,
		mut on_resume: impl FnMut(u64),
	) -> Result<BlobsReply, String> {
		#[derive(Default, Deserialize)]
		#[serde(default)]
		struct Reply {
			landed: bool,
			offset: u64,
			refused: Option<String>,
		}
		let refusal = |why: String| BlobsReply {
			landed: Vec::new(),
			refused: vec![Refusal {
				hash: blob.hash.clone(),
				why,
			}],
		};
		let slice = slice.max(1);
		let headers = stamp(run);
		let mut offset = 0u64;
		let mut appended = false;
		// Consecutive 409s without an append land somewhere: a node that
		// keeps moving the mark is answering nonsense, not resuming
		let mut stubborn = 0u32;
		loop {
			// The slice rides off disk now ([`Segment::File`]), so the checks
			// whose failure must stay a local refusal — readable, still the
			// manifest's size — run before each slice, like [`send_blobs`]'s
			// guard; on the wire the same failure could only tear the request
			match std::fs::File::open(&blob.path).and_then(|f| f.metadata()) {
				Ok(m) if m.len() == blob.size => {},
				Ok(_) => return Ok(refusal(CHANGED.into())),
				Err(err) => return Ok(refusal(format!("couldn't read it here: {err}"))),
			}
			let len = slice.min(blob.size - offset);
			let window = [Segment::File {
				path: blob.path.clone(),
				offset,
				len,
			}];
			let endpoint = format!("{BLOB}/{}?size={}&offset={offset}", blob.hash, blob.size);
			let posted = call(
				cfg,
				&endpoint,
				token,
				&headers,
				"application/octet-stream",
				conn::Body::Segments(&window),
			)
			.await;
			match posted {
				Ok(text) => {
					let reply: Reply = serde_json::from_str(&text).map_err(garbled)?;
					if let Some(why) = reply.refused {
						return Ok(refusal(why));
					}
					if reply.landed {
						return Ok(BlobsReply {
							landed: vec![blob.hash.clone()],
							refused: Vec::new(),
						});
					}
					if reply.offset > blob.size {
						return Err(garbled(()));
					}
					stubborn = 0;
					appended = true;
					offset = reply.offset;
				},
				// The door capped one slice — an answer about size, like the
				// batch door's, and just as final for this blob
				Err(e) if e.status == Some(413) => return Ok(refusal(TOO_BIG.into())),
				// Not where the node is: the answer says where to pick up —
				// the whole resume/discovery story
				Err(e) if e.status == Some(409) => {
					let reply: Reply = serde_json::from_str(&e.body).map_err(garbled)?;
					if reply.offset > blob.size {
						return Err(garbled(()));
					}
					stubborn += 1;
					if stubborn >= TRIES {
						return Err("the node kept disagreeing about where we were".into());
					}
					if !appended && offset == 0 && reply.offset > 0 {
						on_resume(reply.offset);
					}
					offset = reply.offset;
				},
				Err(e) => return Err(e.why),
			}
		}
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
				conn::Body::Bytes(body.as_bytes()),
			)
			.await
			.map_err(|e| e.why)?;
			let reply: Reply = serde_json::from_str(&text).map_err(garbled)?;
			created += reply.created;
			updated += reply.updated;
		}
		Ok((created, updated))
	}

	#[cfg(test)]
	mod tests {
		use std::{
			io::{Read, Write},
			net::TcpListener,
			sync::{Arc, Mutex},
		};

		use super::*;

		/// A scripted door: answers in order, one connection per ask, and
		/// keeps each request's path and body for the asserts — dacru's
		/// `Door`, shrunk to what these tests read.
		#[allow(clippy::type_complexity)]
		fn script_door(
			script: Vec<(u16, &'static str)>,
		) -> (Config, Arc<Mutex<Vec<(String, Vec<u8>)>>>) {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let port = listener.local_addr().unwrap().port();
			let asked = Arc::new(Mutex::new(Vec::new()));
			let asked_ = asked.clone();
			std::thread::spawn(move || {
				for (status, body) in script {
					let Ok((mut stream, _)) = listener.accept() else {
						return;
					};
					// The head, then exactly the body it announces, so the
					// client's write never sees a reset before its read
					let mut raw = Vec::new();
					let mut chunk = [0u8; 4096];
					let (path, body_len) = loop {
						let n = stream.read(&mut chunk).unwrap_or(0);
						if n == 0 {
							break (String::new(), 0);
						}
						raw.extend_from_slice(&chunk[..n]);
						if let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
							let head = String::from_utf8_lossy(&raw[..end]).into_owned();
							let want: usize = head
								.lines()
								.find_map(|l| {
									l.split_once(':')
										.filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
								})
								.and_then(|(_, v)| v.trim().parse().ok())
								.unwrap_or(0);
							let path = head
								.lines()
								.next()
								.and_then(|l| l.split_whitespace().nth(1))
								.unwrap_or("?")
								.to_string();
							raw.drain(..end + 4);
							break (path, want.saturating_sub(raw.len()));
						}
					};
					let mut rest = vec![0u8; body_len];
					if body_len > 0 {
						stream.read_exact(&mut rest).ok();
					}
					raw.extend_from_slice(&rest);
					asked_.lock().unwrap().push((path, raw));
					let reply = format!(
						"HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
						body.len()
					);
					stream.write_all(reply.as_bytes()).ok();
				}
			});
			let cfg = Config {
				node: format!("http://127.0.0.1:{port}"),
				stream: "/kurji/stream".into(),
				brotli: false,
				primary: false,
				pocket: None,
				connector: None,
			};
			(cfg, asked)
		}

		/// A one-answer door: reads a whole request, answers `status` and
		/// `body`, and goes away — enough wire for one POST.
		fn door(status: u16, body: &'static str) -> Config {
			script_door(vec![(status, body)]).0
		}

		fn two_on_disk() -> (crate::test_env::TmpDir, Vec<Blob>) {
			let dir = crate::test_env::TmpDir::new("client_batch", "cap");
			std::fs::write(dir.join("a"), b"aaa").unwrap();
			std::fs::write(dir.join("b"), b"bbbbb").unwrap();
			let blobs = vec![
				Blob {
					hash: "aa".repeat(32),
					size: 3,
					path: dir.join("a"),
				},
				Blob {
					hash: "bb".repeat(32),
					size: 5,
					path: dir.join("b"),
				},
			];
			(dir, blobs)
		}

		/// The production failure (a 1.8 GB rider vs nginx's body cap): the
		/// door's 413 is an answer, not weather — every blob aboard comes
		/// back refused with the one user-facing why, and the run lives.
		#[tokio::test]
		async fn a_capped_request_refuses_every_blob_aboard_not_the_run() {
			let (_dir, blobs) = two_on_disk();
			let cfg = door(413, "<html>entity too large</html>");
			let reply = send_blobs(&cfg, Some("tok"), None, &blobs)
				.await
				.expect("a cap is an answer, not a failure");
			assert!(reply.landed.is_empty());
			assert_eq!(
				reply
					.refused
					.iter()
					.map(|r| (r.hash.as_str(), r.why.as_str()))
					.collect::<Vec<_>>(),
				vec![
					(blobs[0].hash.as_str(), TOO_BIG),
					(blobs[1].hash.as_str(), TOO_BIG)
				],
				"every blob aboard, named, no HTTP jargon in the why"
			);
			assert!(unaccounted(&blobs, &reply).is_empty());
		}

		/// Only the cap gets the refusal treatment: any other 4xx is still
		/// the caller's error to surface (401s, 429s — later cells).
		#[tokio::test]
		async fn another_4xx_on_blobs_is_still_an_error() {
			let (_dir, blobs) = two_on_disk();
			let cfg = door(401, "no key");
			let why = send_blobs(&cfg, Some("tok"), None, &blobs)
				.await
				.expect_err("a 401 is not a per-blob refusal");
			assert_eq!(why, "401: no key");
		}

		fn ten_on_disk() -> (crate::test_env::TmpDir, Blob) {
			let dir = crate::test_env::TmpDir::new("client_batch", "sliced");
			std::fs::write(dir.join("f"), b"0123456789").unwrap();
			let blob = Blob {
				hash: "ab".repeat(32),
				size: 10,
				path: dir.join("f"),
			};
			(dir, blob)
		}

		/// The slicing math on the wire: exact boundaries, the short last
		/// slice, every byte riding exactly once — read off the door's own
		/// record of what was asked and what each ask carried.
		#[tokio::test]
		async fn slices_cross_in_order_and_the_last_is_short() {
			let (_dir, blob) = ten_on_disk();
			let (cfg, asked) = script_door(vec![
				(200, r#"{"landed":false,"offset":4}"#),
				(200, r#"{"landed":false,"offset":8}"#),
				(200, r#"{"landed":true,"offset":10}"#),
			]);
			let reply = send_blob_sliced(
				&cfg,
				Some("tok"),
				Some("ingest_t1h69s_slice0"),
				&blob,
				4,
				|_| panic!("nothing to resume on a fresh send"),
			)
			.await
			.expect("the slices land");
			assert_eq!(reply.landed, vec![blob.hash.clone()]);
			assert!(reply.refused.is_empty());
			let hash = &blob.hash;
			let asked = asked.lock().unwrap();
			assert_eq!(
				asked.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>(),
				vec![
					format!("{BLOB}/{hash}?size=10&offset=0"),
					format!("{BLOB}/{hash}?size=10&offset=4"),
					format!("{BLOB}/{hash}?size=10&offset=8"),
				]
			);
			assert_eq!(
				asked.iter().map(|(_, b)| b.as_slice()).collect::<Vec<_>>(),
				vec![b"0123".as_slice(), b"4567", b"89"],
				"every byte rides once, in order"
			);
		}

		/// The resume story: the first slice asks by sending at 0, the 409
		/// answers where to pick up, and the send seeks there and carries on
		/// — with the one callback for the caller's warm line.
		#[tokio::test]
		async fn a_409_teaches_where_to_pick_up() {
			let (_dir, blob) = ten_on_disk();
			let (cfg, asked) = script_door(vec![
				(409, r#"{"offset":6}"#),
				(200, r#"{"landed":true,"offset":10}"#),
			]);
			let mut resumed = Vec::new();
			let reply =
				send_blob_sliced(&cfg, Some("tok"), None, &blob, 4, |at| resumed.push(at))
					.await
					.expect("the resync lands");
			assert_eq!(reply.landed, vec![blob.hash.clone()]);
			assert_eq!(resumed, vec![6], "the caller hears where it picked up");
			let asked = asked.lock().unwrap();
			assert_eq!(
				asked.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>(),
				vec![
					format!("{BLOB}/{}?size=10&offset=0", blob.hash),
					format!("{BLOB}/{}?size=10&offset=6", blob.hash),
				]
			);
			assert_eq!(
				asked[1].1, b"6789",
				"the second ask carries the bytes from the acked offset on"
			);
		}

		/// The door's start-over answer — the finished bytes didn't answer to
		/// their name — is a refusal for the caller's receipt, not an error.
		#[tokio::test]
		async fn a_refused_landing_is_a_refusal_not_an_error() {
			let (_dir, blob) = ten_on_disk();
			let (cfg, _) = script_door(vec![(
				200,
				r#"{"refused":"the stored bytes don't answer to that name"}"#,
			)]);
			let reply = send_blob_sliced(&cfg, Some("tok"), None, &blob, 4, |_| {})
				.await
				.expect("a refusal is an answer");
			assert!(reply.landed.is_empty());
			assert_eq!(
				reply
					.refused
					.iter()
					.map(|r| (r.hash.as_str(), r.why.as_str()))
					.collect::<Vec<_>>(),
				vec![(
					blob.hash.as_str(),
					"the stored bytes don't answer to that name"
				)]
			);
		}

		/// Slices are cut under every cap, so a 413 here shouldn't happen —
		/// but if a door answers one anyway, the blob stays home the same way
		/// a capped batch does: a named refusal, never a dead run.
		#[tokio::test]
		async fn a_capped_slice_is_the_same_old_refusal() {
			let (_dir, blob) = ten_on_disk();
			let (cfg, _) = script_door(vec![(413, "<html>entity too large</html>")]);
			let reply = send_blob_sliced(&cfg, Some("tok"), None, &blob, 4, |_| {})
				.await
				.expect("a cap is an answer");
			assert_eq!(
				reply
					.refused
					.iter()
					.map(|r| (r.hash.as_str(), r.why.as_str()))
					.collect::<Vec<_>>(),
				vec![(blob.hash.as_str(), TOO_BIG)]
			);
		}

		/// The manifest's size is the wire's promise — it becomes the
		/// request's content-length before a byte rides. A file that shrank
		/// between hashing and sending stays home as a named local refusal,
		/// and the healthy blobs still cross as one whole request.
		#[tokio::test]
		async fn a_shrunk_file_stays_home_and_the_healthy_still_cross() {
			let (_dir, blobs) = two_on_disk();
			// "b" was hashed at 5 bytes and is 2 now
			std::fs::write(&blobs[1].path, b"bb").unwrap();
			let (cfg, asked) = script_door(vec![(
				200,
				r#"{"landed":["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"]}"#,
			)]);
			let reply = send_blobs(&cfg, Some("tok"), None, &blobs)
				.await
				.expect("the healthy one still crosses");
			assert_eq!(reply.landed, vec![blobs[0].hash.clone()]);
			assert_eq!(
				reply
					.refused
					.iter()
					.map(|r| (r.hash.as_str(), r.why.as_str()))
					.collect::<Vec<_>>(),
				vec![(blobs[1].hash.as_str(), CHANGED)],
				"named, with the user-facing why"
			);
			assert!(unaccounted(&blobs, &reply).is_empty());
			// The one request carried the healthy blob whole and not a byte
			// of the shrunk one — and closed clean at its announced length
			// (the door read exactly content-length bytes to answer at all)
			let asked = asked.lock().unwrap();
			assert_eq!(asked.len(), 1, "one request, refused-at-home rides none");
			let body = String::from_utf8_lossy(&asked[0].1);
			assert!(body.contains(&blobs[0].hash), "{body}");
			assert!(body.contains("\r\n\r\naaa\r\n"), "the bytes rode intact");
			assert!(
				!body.contains(&blobs[1].hash),
				"not a byte of the shrunk one"
			);
			assert!(body.ends_with("--\r\n"), "the multipart closed clean");
		}
	}
}

#[cfg(feature = "conn")]
pub use wire::{have, send_blob_sliced, send_blobs, tree};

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

	/// Nothing rides alone into a wall anymore: the plan sends anything
	/// bigger than one request's worth to the sliced door, and the smalls
	/// still coalesce under the same bounds as ever.
	#[test]
	fn the_plan_sends_the_big_ones_to_the_sliced_door() {
		const MB: u64 = 1024 * 1024;
		let p = plan(
			vec![
				blob("aa", 100 * MB),
				blob("big", MAX_BYTES + 1),
				blob("bb", 10 * MB),
			],
			MAX_BYTES,
		);
		let names: Vec<Vec<&str>> = p
			.batches
			.iter()
			.map(|b| b.iter().map(|x| x.hash.as_str()).collect())
			.collect();
		assert_eq!(
			names,
			vec![vec!["aa", "bb"]],
			"smalls coalesce, no lone rider"
		);
		assert_eq!(
			p.big.iter().map(|b| b.hash.as_str()).collect::<Vec<_>>(),
			vec!["big"]
		);
		// Exactly one request's worth still rides the batch lane — the door
		// takes it whole — and the part bound holds through the plan too
		let p = plan(
			(0..2500)
				.map(|i| blob(&format!("{i:064x}"), 1))
				.chain([blob("edge", MAX_BYTES)]),
			MAX_BYTES,
		);
		assert!(p.big.is_empty(), "at the bound is not over it");
		assert_eq!(
			p.batches.iter().map(|b| b.len()).collect::<Vec<_>>(),
			vec![1000, 1000, 500, 1],
			"the byte bound pushed the edge rider into its own batch"
		);
	}

	/// A strict little parser: asserts the framing while it reads, and
	/// hands back `(name, bytes)` for the fidelity check.
	fn parts_of(m: &Multipart) -> Vec<(String, Vec<u8>)> {
		let body = m.bytes().expect("the segments materialize");
		let boundary = m
			.content_type
			.strip_prefix("multipart/form-data; boundary=")
			.expect("the content-type names its boundary");
		let mut chunks = split_on(&body, format!("--{boundary}").as_bytes());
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

	/// The golden case: the wire bytes must be exactly what the old in-RAM
	/// builder framed — `golden` *is* that builder, kept verbatim as the
	/// reference — while the blobs themselves stay on disk until the wire
	/// asks for them. Both lanes are held to it.
	#[test]
	fn the_streamed_multipart_is_byte_identical_to_the_old_builder() {
		fn golden(boundary: &str, parts: &[(&str, &[u8])]) -> Vec<u8> {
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
			body
		}
		fn boundary_of(m: &Multipart) -> &str {
			m.content_type
				.strip_prefix("multipart/form-data; boundary=")
				.expect("the content-type names its boundary")
		}

		let dir = crate::test_env::TmpDir::new("client_batch", "golden");
		let a: &[u8] = b"line\r\n--tricky\r\nmore\"bytes\"";
		let b: &[u8] = &[0, 255, 13, 10, 13, 10, 7];
		std::fs::write(dir.join("a"), a).unwrap();
		std::fs::write(dir.join("b"), b).unwrap();
		let blobs = vec![
			Blob {
				hash: "a".repeat(64),
				size: a.len() as u64,
				path: dir.join("a"),
			},
			Blob {
				hash: "b".repeat(64),
				size: b.len() as u64,
				path: dir.join("b"),
			},
		];
		let parts: Vec<(&str, &[u8])> =
			vec![(blobs[0].hash.as_str(), a), (blobs[1].hash.as_str(), b)];

		let m = multipart_blobs(&blobs);
		assert!(
			m.segments.iter().any(|s| matches!(s, Segment::File { .. })),
			"the blob bytes stayed on disk"
		);
		let want = golden(boundary_of(&m), &parts);
		assert_eq!(m.len(), want.len() as u64, "the weight was known unread");
		assert_eq!(m.bytes().unwrap(), want, "the sending lane, byte for byte");

		// The in-hand lane (the harness's) frames identically too
		let m = multipart(parts.iter().copied());
		assert_eq!(
			m.bytes().unwrap(),
			golden(boundary_of(&m), &parts),
			"the in-hand lane, byte for byte"
		);
		assert_eq!(m.segments.len(), 1, "all-bytes coalesces to one segment");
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
