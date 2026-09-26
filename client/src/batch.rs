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
//! - `end` — the run's end, announced ([`END`]): one cheap `POST` with
//!   the run's `X-Batch` and an empty body. Best-effort by design — a
//!   lost end costs the box time, never truth (its own lease converges to
//!   `stopped`), and a duplicate is a no-op.
//!
//! The splitting ([`split`]) and framing ([`multipart`]) are pure and
//! tested here without a server; the senders retry on [`RetryPolicy`]'s
//! ladder — network errors, 5xx and "slow down" are weather to wait out,
//! any other 4xx is a refusal to surface — and ride the same hand-rolled
//! HTTP `conn::login` uses, one TLS stack for the whole core. That ladder
//! is the core's only one: [`crate::media`]'s doors climb it too.
//!
//! Every door takes a `run` — one [`run_id`] per ingest, stamped on each
//! call as [`X_BATCH`] — so media files a run's content under one
//! `arrival.batch` and the librarian can hold it as one group
//! (`docs/lanli.md` §Groups). `None` is a call that isn't a run: the
//! mount's write-through, a rehearsal's have.

use std::{
	collections::HashSet,
	path::PathBuf,
	time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

/// Where the doors are on a monolithic node, like `conn::MEDIA_POST`
pub const HAVE: &str = "/kurji/ingest/have";
pub const BLOBS: &str = "/kurji/ingest/blobs";
/// One blob in slices: `POST {BLOB}/<hash>?size=…&offset=…`, raw bytes
pub const BLOB: &str = "/kurji/ingest/blob";
pub const TREE: &str = "/kurji/ingest/tree";
/// The run's end, said to the box: `POST {END}` with the run's
/// [`X_BATCH`] and an empty body. The cheap accelerator that lets the box
/// call a finished run `sent` now instead of after its quiet window —
/// **safe to lose** (the box's own lease converges to `stopped`) and
/// **safe to duplicate** (a duplicate is a no-op). A receipt that landed
/// outranks it, and a later call of the run re-opens it — so an end must
/// be the run's last call.
pub const END: &str = "/kurji/ingest/end";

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

/// The plan's two numbers, beside [`X_BATCH`] on the run's calls
/// (`docs/ingest_status.md` §5, phase 1): how many files and bytes the
/// caller set out to send. The box keeps them **with the run**, once, so
/// the room can draw landed-of-planned. A caller that cannot say omits
/// both — never a zero, which the room would draw as done.
pub const X_BATCH_FILES: &str = "X-Batch-Files";
pub const X_BATCH_BYTES: &str = "X-Batch-Bytes";

/// One run's stamp for the doors: the id every call of it carries
/// ([`X_BATCH`]), and — where the caller knows them for the whole run —
/// the plan's two numbers beside it ([`X_BATCH_FILES`], [`X_BATCH_BYTES`]).
///
/// The plan is what the *caller* set out to send, off numbers it already
/// computed (the CLI's missing set after the have-protocol, dacru's
/// "Sending N files" line) — never progress: what landed is the box's to
/// derive from its records, and this is only the denominator the box
/// could never know. Both numbers ride every call of the run; the box
/// keeps the first sight, once.
///
/// `id: None` is a call that isn't a run (the mount's write-through, a
/// rehearsal's have). Absent numbers are a caller that cannot say — the
/// watcher sends one folder at a time, so no folder's count is the run's
/// plan; a receipt's convergence is not part of the plan either — and
/// they ride nothing at all. An omitted plan is what the room draws as
/// counts "so far"; a zero would draw as done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Run<'a> {
	pub id: Option<&'a str>,
	pub files: Option<u64>,
	pub bytes: Option<u64>,
}

impl<'a> Run<'a> {
	/// A run's id alone — a caller with no plan to state, or one that
	/// cannot say it for the whole run.
	pub fn of(id: &'a str) -> Self {
		Self {
			id: Some(id),
			files: None,
			bytes: None,
		}
	}

	/// A run and the whole-run plan its caller computed: `files` and
	/// `bytes` it set out to send.
	pub fn planned(id: &'a str, files: u64, bytes: u64) -> Self {
		Self {
			id: Some(id),
			files: Some(files),
			bytes: Some(bytes),
		}
	}
}

/// One run's id: `<door>_<seconds since the epoch, base 36>_<6 random
/// base-36 chars>` — the web's `drop_<ts>_<rand>` shape with the door's
/// name on it. A run is one drop: it rides [`X_BATCH`] on everything that
/// crosses under it and media keeps it as `arrival.batch`, which is what
/// "came in together" means to the librarian. Only `[0-9a-z_]`:
/// header-clean, and exactly what media keeps.
///
/// The doors that mint one: `ingest` (below), and a Takeout import, whose
/// `takeout_…` used to be a second copy of this with a weaker tail —
/// process id xor nanoseconds, which two imports started in the same
/// second by the same shell collide on (D11).
pub fn run_id_for(door: &str) -> String {
	let secs = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map(|d| d.as_secs())
		.unwrap_or(0);
	let tail: String = (0..6)
		.map(|_| BASE36[(rand::random::<u32>() % 36) as usize] as char)
		.collect();
	format!("{door}_{}_{tail}", base36(secs))
}

/// [`run_id_for`] the ingest doors: dacru mints one per `ingest`, `adopt`
/// and `watch` cycle, stamps every call of that run with it, and writes it
/// in the receipt, so a night's ingest can be matched to what the
/// librarian grouped.
pub fn run_id() -> String { run_id_for("ingest") }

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
	// A byte count, not a collection: there is no empty `Segment` to ask
	// about, and `is_empty` would be new public API for a lint.
	#[allow(
		clippy::len_without_is_empty,
		reason = "`len` is a byte count on the wire, not a collection's length"
	)]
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
	// The same byte count one layer up: a body with no segments is not a
	// state this type is asked about.
	#[allow(
		clippy::len_without_is_empty,
		reason = "`len` is the body's weight in bytes; a zero-length body is not a question here"
	)]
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

/// The machine identity an ingest presents (`docs/dacru.md`): the nice name
/// the tree is displayed under, the device key when this install has one,
/// and the name of a tree to adopt. A [`Machine::named`] one — no key — is
/// the pre-keying call: the hostname is the whole identity, and the door
/// files or updates a legacy tree.
#[derive(Clone, Default)]
pub struct Machine {
	/// The name to present — `--as <name>`, else the hostname.
	pub host: String,
	/// `--adopt <name>`: the tree to claim, when the caller asked for one.
	pub adopt: Option<String>,
	/// The device key, when this install has one to present.
	key: Option<std::sync::Arc<crate::secret::DeviceKey>>,
}

impl Machine {
	/// The pre-keying identity: a name, no key. What an install whose data
	/// dir holds no device key falls back to, and what the migration story
	/// is written around (`docs/anchor.md`).
	pub fn named(host: impl Into<String>) -> Self {
		Self {
			host: host.into(),
			..Default::default()
		}
	}

	/// This install's identity for every ingest: the device key that proves
	/// who is calling.
	pub fn of(
		host: impl Into<String>,
		key: std::sync::Arc<crate::secret::DeviceKey>,
	) -> Self {
		Self {
			host: host.into(),
			adopt: None,
			key: Some(key),
		}
	}

	/// …and the tree to adopt, when the caller asked to (`--adopt <name>`).
	pub fn adopting(mut self, name: impl Into<String>) -> Self {
		self.adopt = Some(name.into());
		self
	}

	/// The machine id the tree is keyed by — the proquint of the public
	/// half — or empty for a pre-keying identity.
	pub fn id(&self) -> String { self.key.as_ref().map(|k| k.id()).unwrap_or_default() }
}

/// **The one spelling a device proof signs and the door checks** — so the
/// two ends can never drift over a byte. The run is the `X-Batch` the same
/// call carries, which is what keeps a proof from being replayed onto
/// another run's journal.
pub fn machine_proof_body(device: &str, run: &str) -> String {
	format!("dacru-machine-v1\n{device}\n{run}")
}

/// The `tree` upsert, chunked at [`MAX_HASHES`] entries per request. A
/// keyed machine signs the run it is filing under; `run` is the same
/// `X-Batch` the call's headers carry.
pub fn tree_bodies(
	machine: &Machine,
	run: &str,
	root: &str,
	entries: &[TreeEntry],
) -> Vec<String> {
	let identity = machine.key.as_ref().map(|key| {
		let id = key.id();
		(
			id.clone(),
			key.public().to_string(),
			key.sign(machine_proof_body(&id, run).as_bytes()),
		)
	});
	entries
		.chunks(MAX_HASHES)
		.map(|c| {
			let mut body = serde_json::Map::new();
			body.insert("host".into(), machine.host.clone().into());
			if let Some(adopt) = &machine.adopt {
				body.insert("adopt".into(), adopt.clone().into());
			}
			if let Some((device, key, proof)) = &identity {
				body.insert("device".into(), device.clone().into());
				body.insert("key".into(), key.clone().into());
				body.insert("proof".into(), proof.clone().into());
			}
			body.insert("root".into(), root.into());
			body.insert("entries".into(), serde_json::json!(c));
			serde_json::Value::Object(body).to_string()
		})
		.collect()
}

/// Attempts per request. Network errors and 5xx wait and go again
/// ([`RETRY_START`], doubling); a 4xx is an answer, not a weather
/// condition, and returns at once.
const TRIES: u32 = 4;
const RETRY_START: Duration = Duration::from_secs(1);

/// The tell a node is asking us to slow down, in a person's words. Not a
/// refusal to put in a receipt — a wait to sit out.
pub const SLOW_DOWN: &str = "the node asked us to slow down";

/// How hard one request tries before the wire is called weather — the one
/// ladder every door in the core climbs, so there is one place to reason
/// about how long a bad minute costs.
///
/// [`Self::default`] is what these doors have always done — four
/// attempts, a second's wait doubling from there — plus the one thing
/// that changed with it: **being asked to slow down (429) is weather, not
/// an answer.** Per-IP limits here are real (one request per 2 s, burst 5),
/// and a single 429 used to kill a whole ingest at its first `send_blobs`
/// while a Takeout import waited the same 429 out (R13). The ladder's
/// last two waits are 2 s and 4 s, so it clears that window rather than
/// hammering it. Every other 4xx is still an answer and returns at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
	/// Attempts, the first one included
	pub tries: u32,
	/// The first wait; each one after it doubles
	pub start: Duration,
	/// Is a 429 weather to wait out, or a refusal to hand back?
	pub retry_429: bool,
}

impl Default for RetryPolicy {
	fn default() -> Self {
		Self {
			tries: TRIES,
			start: RETRY_START,
			retry_429: true,
		}
	}
}

/// **Is a status weather, or the node's own answer?** One taxonomy for
/// the whole core.
///
/// Weather is anything the node could answer differently in a minute: a
/// node that is drowning (5xx), one asking us to slow down (429), one
/// that gave up reading a request under us (408), and a session it
/// couldn't read at all (401 — a login away, never a lost photo).
/// Everything else — a 413, a 403 about the file, a 404 — is an answer
/// that won't change, and the caller hands it back.
///
/// It lives here because it was written out three times and the copies
/// drifted: `408` was weather to [`crate::counter`] and to
/// [`crate::conn::Posted`] but a refusal to [`crate::media`], so the day
/// the kurji dock moved onto `media::post_file` a request timeout stopped
/// being retried and started dropping the photo instead. Whoever adds the
/// fourth door asks this, and there is nothing to keep in step.
///
/// This is about the *final* answer, not the retry ladder: [`wire::call`]
/// still returns every 4xx at once (429 excepted, on
/// [`RetryPolicy::retry_429`]) — waiting out a 401 without renewing
/// anything, or a 408 with the same slow body, only spends somebody's
/// minute.
pub fn weather(status: u16) -> bool { status >= 500 || matches!(status, 401 | 408 | 429) }

#[cfg(feature = "conn")]
pub(crate) mod wire {
	use super::*;
	use crate::conn::{self, Config};

	/// **The ingest lane answers only after sealing.** `send_blobs` hands the
	/// door every part at once and kurji seals each into the pool before it
	/// writes the answer (S0/S1), while `have` and `tree` queue behind the
	/// same seals on the same pool — so even a small control body can wait
	/// minutes under a home ingest while moving almost nothing of its own.
	/// The door is busy, not silent. [`conn::upload_timeout`] is calibrated
	/// to the bytes the *client* carries, which is not the work this lane
	/// does, so every door on it — `have`, `tree`, the batch, the sliced
	/// lane and the run's own end — takes the larger of the two. Every other
	/// door keeps the size formula, where a stall is a stall and the retry
	/// ladder should have it.
	const INGEST_PATIENCE: Duration = Duration::from_secs(5 * 60);

	/// One request's patience, in one place: the size-scaled formula, floored
	/// for the ingest lane that seals before it answers.
	fn patience_for(endpoint: &str, len: usize) -> Duration {
		let scaled = conn::upload_timeout(len);
		if endpoint == HAVE
			|| endpoint == TREE
			|| endpoint == END
			|| endpoint.starts_with(BLOB)
		{
			scaled.max(INGEST_PATIENCE)
		} else {
			scaled
		}
	}

	/// A call that didn't land: the node's status when it answered at all —
	/// so a caller can treat one answer (a 413 on blobs) as refusals — or
	/// `None` for weather: timeouts, dial failures, a run of 5xx. `body` is
	/// the raw answer when there was one — a 409 on the sliced door carries
	/// where to pick up, and a 403 carries whether the no was about the
	/// session ([`crate::media`]).
	pub(crate) struct CallErr {
		pub(crate) status: Option<u16>,
		pub(crate) why: String,
		pub(crate) body: String,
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

	/// **One request end to end**: the verb, bounded retries on `policy`'s
	/// ladder, and the 2xx body out. The core's one HTTP retry loop — the
	/// ingest doors here and the media doors ([`crate::media`]) climb it, so
	/// "how long does a bad minute cost" has one answer (D5).
	///
	/// `body` is the streaming seam ([`conn::Body`]): bytes in hand or
	/// segments read off disk — replayable either way, so a retry re-reads
	/// the files instead of holding them. `Err` carries the refusal or the
	/// last failure.
	// The request's own shape: method, endpoint, token, headers, body,
	// policy — one argument per line the wire writes.
	#[allow(
		clippy::too_many_arguments,
		reason = "the request's own shape, one argument per line the wire writes"
	)]
	pub(crate) async fn call(
		cfg: &Config,
		method: &str,
		endpoint: &str,
		token: Option<&str>,
		headers: &[(&str, &str)],
		content_type: &str,
		body: conn::Body<'_>,
		policy: &RetryPolicy,
	) -> Result<String, CallErr> {
		let patience = patience_for(endpoint, body.len() as usize);
		let mut wait = policy.start;
		let mut last = CallErr::weather(String::new());
		for attempt in 0..policy.tries.max(1) {
			if attempt > 0 {
				tokio::time::sleep(wait).await;
				wait *= 2;
			}
			let posted = tokio::time::timeout(
				patience,
				conn::send_body(
					cfg,
					method,
					endpoint,
					token,
					content_type,
					headers,
					body,
					patience,
				),
			)
			.await;
			match posted {
				Ok(Ok((status, text))) if (200..300).contains(&status) => return Ok(text),
				// Asked to slow down: a wait to sit out, not a no to carry
				// home — the node will take this exact request in a moment
				Ok(Ok((429, text))) if policy.retry_429 => {
					last = CallErr {
						status: Some(429),
						why: SLOW_DOWN.into(),
						body: text,
					}
				},
				Ok(Ok((status, text))) => {
					if status < 500 {
						return Err(CallErr {
							status: Some(status),
							why: conn::reason(status, &text),
							body: text,
						});
					}
					last = CallErr {
						status: Some(status),
						why: conn::reason(status, ""),
						body: String::new(),
					}
				},
				Ok(Err(why)) => last = CallErr::weather(why),
				Err(_) => last = CallErr::weather("the request took too long".into()),
			}
		}
		Err(last)
	}

	pub(crate) fn garbled<E>(_: E) -> String {
		"the node's answer didn't make sense".into()
	}

	/// The run's stamp as request headers: `X-Batch: <run>` and, when the
	/// caller knows the whole run's plan, `X-Batch-Files`/`X-Batch-Bytes`
	/// beside it — nothing when there is no run, and no plan headers when
	/// the numbers are absent (omitting them is how a caller says it
	/// cannot say).
	fn stamp(run: Run<'_>) -> Vec<(&'static str, String)> {
		let Some(id) = run.id else { return Vec::new() };
		let mut headers = vec![(X_BATCH, id.to_string())];
		if let Some(files) = run.files {
			headers.push((X_BATCH_FILES, files.to_string()));
		}
		if let Some(bytes) = run.bytes {
			headers.push((X_BATCH_BYTES, bytes.to_string()));
		}
		headers
	}

	/// [`stamp`]'s owned values as the borrowed pairs a call takes. Bind
	/// the stamp first — this list borrows its strings.
	fn stamped<'a>(headers: &'a [(&'static str, String)]) -> Vec<(&'a str, &'a str)> {
		headers
			.iter()
			.map(|(name, value)| (*name, value.as_str()))
			.collect()
	}

	/// Asks the node which of `hashes` it doesn't have yet. Any number in;
	/// the asks go out ≤[`MAX_HASHES`] at a time. `run` stamps the asks
	/// (harmless here — nothing lands — but one id, and one plan, for the
	/// whole run).
	pub async fn have(
		cfg: &Config,
		token: Option<&str>,
		run: Run<'_>,
		hashes: &[String],
	) -> Result<Vec<String>, String> {
		#[derive(Deserialize)]
		struct Reply {
			missing: Vec<String>,
		}
		let stamp = stamp(run);
		let headers = stamped(&stamp);
		let mut missing = Vec::new();
		for body in have_bodies(hashes) {
			let text = call(
				cfg,
				"POST",
				HAVE,
				token,
				&headers,
				"application/json",
				conn::Body::Bytes(body.as_bytes()),
				&RetryPolicy::default(),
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
	/// on everything that lands here (`arrival.batch`) and, where the
	/// caller knows it for the whole run, the plan's two numbers beside it.
	pub async fn send_blobs(
		cfg: &Config,
		token: Option<&str>,
		run: Run<'_>,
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
		let stamp = stamp(run);
		let headers = stamped(&stamp);
		let text = match call(
			cfg,
			"POST",
			BLOBS,
			token,
			&headers,
			&m.content_type,
			body,
			&RetryPolicy::default(),
		)
		.await
		{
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
		run: Run<'_>,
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
		let stamp = stamp(run);
		let headers = stamped(&stamp);
		let policy = RetryPolicy::default();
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
				"POST",
				&endpoint,
				token,
				&headers,
				"application/octet-stream",
				conn::Body::Segments(&window),
				&policy,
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
					if stubborn >= policy.tries {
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

	/// Upserts tree entries under `hosts/<device id>/…`, ≤[`MAX_HASHES`] per
	/// call. Returns `(created, updated)` summed over the calls. `run`
	/// stamps the calls like the others' and is what a device proof signs.
	pub async fn tree(
		cfg: &Config,
		token: Option<&str>,
		run: Run<'_>,
		machine: &Machine,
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
		let stamp = stamp(run);
		let headers = stamped(&stamp);
		let run_id = run.id.unwrap_or_default();
		if !machine.id().is_empty() && run_id.is_empty() {
			return Err(
				"This install has a device key but this call names no run — \
				 a keyed ingest signs its run, so there is nothing to prove."
					.into(),
			);
		}
		let (mut created, mut updated) = (0, 0);
		for body in tree_bodies(machine, run_id, root, entries) {
			let text = call(
				cfg,
				"POST",
				TREE,
				token,
				&headers,
				"application/json",
				conn::Body::Bytes(body.as_bytes()),
				&RetryPolicy::default(),
			)
			.await
			.map_err(|e| e.why)?;
			let reply: Reply = serde_json::from_str(&text).map_err(garbled)?;
			created += reply.created;
			updated += reply.updated;
		}
		Ok((created, updated))
	}

	/// Announces the run's end: `POST /kurji/ingest/end` with the run's
	/// `X-Batch` and an empty body — the cheap accelerator that lets the box
	/// say `sent` now instead of after its quiet window. Best-effort by
	/// design: a lost end costs the box time, never truth (its own lease
	/// converges to `stopped`), a duplicate is a no-op, and a receipt that
	/// landed outranks both. `Run { id: None }` has nothing to announce and
	/// sends no request at all.
	pub async fn end(
		cfg: &Config,
		token: Option<&str>,
		run: Run<'_>,
	) -> Result<(), String> {
		let stamp = stamp(run);
		if stamp.is_empty() {
			return Ok(());
		}
		let headers = stamped(&stamp);
		call(
			cfg,
			"POST",
			END,
			token,
			&headers,
			"application/json",
			conn::Body::Bytes(b""),
			&RetryPolicy::default(),
		)
		.await
		.map_err(|e| e.why)
		.map(|_| ())
	}

	#[cfg(test)]
	mod tests {
		// The household's guard is a process-global lock and it is held
		// across the awaits below on purpose: it is what serializes these
		// async tests against each other. Dropping it before the await —
		// what the lint asks — is what would let two of them race over one
		// fixture's worth of facts.
		#![allow(
			clippy::await_holding_lock,
			reason = "the fixture's process-global guard is the test isolation; holding it across the await is the point"
		)]
		use std::{
			io::{Read, Write},
			net::TcpListener,
			sync::{Arc, Mutex},
		};

		use super::*;
		use crate::MutexRecover;

		/// The ingest lane's patience is not about the bytes it carries: every
		/// door on it shares the box's seal pool, so even a small control ask
		/// gets the seal floor. Other doors keep the size-scaled formula,
		/// where a stall is a stall and the retry ladder should have it.
		#[test]
		fn the_ingest_lane_waits_on_seals_and_the_rest_wait_on_bytes() {
			assert_eq!(patience_for("/chunk/stream", 0), Duration::from_secs(30));
			assert_eq!(patience_for(HAVE, 0), INGEST_PATIENCE);
			assert_eq!(patience_for(TREE, 0), INGEST_PATIENCE);
			assert_eq!(patience_for(END, 0), INGEST_PATIENCE);
			assert_eq!(patience_for(BLOBS, 0), INGEST_PATIENCE);
			assert_eq!(
				patience_for(&format!("{BLOB}/abc?size=1"), 0),
				INGEST_PATIENCE
			);
			assert!(INGEST_PATIENCE >= Duration::from_secs(5 * 60));
		}

		/// A scripted door: answers in order, one connection per ask, and
		/// keeps each request's path, body and head for the asserts — dacru's
		/// `Door`, shrunk to what these tests read.
		#[allow(clippy::type_complexity)]
		fn script_door(
			script: Vec<(u16, &'static str)>,
		) -> (Config, Arc<Mutex<Vec<(String, Vec<u8>, String)>>>) {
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
					let mut head = String::new();
					let (path, body_len) = loop {
						let n = stream.read(&mut chunk).unwrap_or(0);
						if n == 0 {
							break (String::new(), 0);
						}
						raw.extend_from_slice(&chunk[..n]);
						if let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
							head = String::from_utf8_lossy(&raw[..end + 2]).into_owned();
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
					asked_.mlock().push((path, raw, head));
					let reply = format!(
						"HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
						body.len()
					);
					stream.write_all(reply.as_bytes()).ok();
				}
			});
			let cfg = Config::at(
				format!("http://127.0.0.1:{port}"),
				"/kurji/stream",
				false,
				false,
			)
			.unwrap();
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
			let reply = send_blobs(&cfg, Some("tok"), Run::default(), &blobs)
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
			let why = send_blobs(&cfg, Some("tok"), Run::default(), &blobs)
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
				Run::of("ingest_t1h69s_slice0"),
				&blob,
				4,
				|_| panic!("nothing to resume on a fresh send"),
			)
			.await
			.expect("the slices land");
			assert_eq!(reply.landed, vec![blob.hash.clone()]);
			assert!(reply.refused.is_empty());
			let hash = &blob.hash;
			let asked = asked.mlock();
			assert_eq!(
				asked.iter().map(|(p, _, _)| p.clone()).collect::<Vec<_>>(),
				vec![
					format!("{BLOB}/{hash}?size=10&offset=0"),
					format!("{BLOB}/{hash}?size=10&offset=4"),
					format!("{BLOB}/{hash}?size=10&offset=8"),
				]
			);
			assert_eq!(
				asked
					.iter()
					.map(|(_, b, _)| b.as_slice())
					.collect::<Vec<_>>(),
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
			let reply = send_blob_sliced(&cfg, Some("tok"), Run::default(), &blob, 4, |at| {
				resumed.push(at)
			})
			.await
			.expect("the resync lands");
			assert_eq!(reply.landed, vec![blob.hash.clone()]);
			assert_eq!(resumed, vec![6], "the caller hears where it picked up");
			let asked = asked.mlock();
			assert_eq!(
				asked.iter().map(|(p, _, _)| p.clone()).collect::<Vec<_>>(),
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
			let reply = send_blob_sliced(&cfg, Some("tok"), Run::default(), &blob, 4, |_| {})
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
			let reply = send_blob_sliced(&cfg, Some("tok"), Run::default(), &blob, 4, |_| {})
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
			let reply = send_blobs(&cfg, Some("tok"), Run::default(), &blobs)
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
			let asked = asked.mlock();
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

		/// **R13, at the seam**: a node asking us to slow down is weather.
		/// The ladder waits and asks the same question again, and the second
		/// answer is the one the caller gets — with the request's body
		/// crossing whole both times (it re-reads, it doesn't hold).
		#[tokio::test]
		async fn a_slow_down_is_waited_out_and_the_next_answer_stands() {
			let (cfg, asked) = script_door(vec![
				(429, "slow down"),
				(429, "slow down"),
				(200, r#"{"missing":["aa"]}"#),
			]);
			// The default's ladder with the waits shrunk: the same three
			// retries, in milliseconds instead of seconds
			let quick = RetryPolicy {
				start: Duration::from_millis(5),
				..RetryPolicy::default()
			};
			let text = call(
				&cfg,
				"POST",
				HAVE,
				Some("tok"),
				&[],
				"application/json",
				conn::Body::Bytes(br#"{"hashes":["aa"]}"#),
				&quick,
			)
			.await
			.map_err(|e| e.why)
			.expect("a slow-down is a wait, not a no");
			assert_eq!(text, r#"{"missing":["aa"]}"#);
			let asked = asked.mlock();
			assert_eq!(asked.len(), 3, "it asked again, twice");
			assert!(
				asked
					.iter()
					.all(|(_, b, _)| b.ends_with(br#"{"hashes":["aa"]}"#)),
				"the same question, whole, every time"
			);
		}

		/// …and a policy that treats it as final gets the old behavior back:
		/// one 429, one refusal, no wait. This is the fork D5 found — the two
		/// copies of this loop disagreed about exactly this — kept as a knob
		/// instead of a second loop.
		#[tokio::test]
		async fn a_policy_that_wont_wait_hands_the_slow_down_back() {
			let (cfg, asked) = script_door(vec![(429, "slow down"), (200, "{}")]);
			let e = call(
				&cfg,
				"POST",
				HAVE,
				Some("tok"),
				&[],
				"application/json",
				conn::Body::Bytes(b"{}"),
				&RetryPolicy {
					retry_429: false,
					..RetryPolicy::default()
				},
			)
			.await
			.expect_err("final, by policy");
			assert_eq!(e.status, Some(429));
			assert_eq!(e.why, "429: slow down");
			assert_eq!(asked.mlock().len(), 1, "asked once, then home");
		}

		/// **R13, where it actually bit**: one 429 from a rate-limited door
		/// killed a whole `ingest` — `send_blobs` handed the run an `Err` and
		/// the run died with it. Now the blobs cross on the second ask. This
		/// one rides the production ladder, so it sits out a real second.
		#[tokio::test]
		async fn one_slow_down_no_longer_kills_an_ingest() {
			let (_dir, blobs) = two_on_disk();
			let (cfg, asked) = script_door(vec![
				(429, "slow down"),
				(
					200,
					r#"{"landed":["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"]}"#,
				),
			]);
			let reply = send_blobs(&cfg, Some("tok"), Run::of("ingest_t1h69s_aaaaaa"), &blobs)
				.await
				.expect("the run lives");
			assert_eq!(reply.landed.len(), 2);
			assert!(reply.refused.is_empty());
			assert!(unaccounted(&blobs, &reply).is_empty());
			let asked = asked.mlock();
			assert_eq!(asked.len(), 2, "it waited and sent the batch again");
			for (_, body, _) in asked.iter() {
				let body = String::from_utf8_lossy(body);
				assert!(body.contains("\r\n\r\naaa\r\n"), "the bytes rode intact");
				assert!(body.ends_with("--\r\n"), "…and the multipart closed clean");
			}
		}

		/// A run's plan rides beside `X-Batch` — both numbers, straight off
		/// the caller's own count — and a caller that cannot say sends
		/// neither. An omitted plan is how the room hears "counts so far";
		/// a zero would draw as done, so absence is the only spelling of
		/// "no denominator" (`docs/ingest_status.md` §5, phase 1).
		#[tokio::test]
		async fn a_runs_plan_rides_x_batch_or_nothing_at_all() {
			let (_dir, blobs) = two_on_disk();
			// The door's scripted answers, taken whole: the closure asks the
			// table what it was sent, in the test's own shape.
			#[allow(
				clippy::type_complexity,
				reason = "the scripted door's table, taken whole — an alias would only rename it"
			)]
			let head_of =
				|asked: &Arc<Mutex<Vec<(String, Vec<u8>, String)>>>| asked.mlock()[0].2.clone();

			// A planned run: the id and both numbers, each exactly once
			let (cfg, asked) = script_door(vec![(200, r#"{"landed":[]}"#)]);
			let _ = send_blobs(
				&cfg,
				Some("tok"),
				Run::planned("ingest_t1h69s_plan00", 2, 8),
				&blobs,
			)
			.await
			.expect("the batch lands");
			let head = head_of(&asked);
			assert!(
				head.contains("\r\nX-Batch: ingest_t1h69s_plan00\r\n"),
				"{head}"
			);
			assert!(head.contains("\r\nX-Batch-Files: 2\r\n"), "{head}");
			assert!(head.contains("\r\nX-Batch-Bytes: 8\r\n"), "{head}");
			assert_eq!(head.matches("X-Batch-Files").count(), 1, "stamped once");
			assert_eq!(head.matches("X-Batch-Bytes").count(), 1, "stamped once");

			// A run whose caller cannot say: the id alone, no plan headers
			let (cfg, asked) = script_door(vec![(200, r#"{"landed":[]}"#)]);
			let _ = send_blobs(&cfg, Some("tok"), Run::of("ingest_t1h69s_bare00"), &blobs)
				.await
				.expect("the batch lands");
			let head = head_of(&asked);
			assert!(head.contains("\r\nX-Batch: ingest_t1h69s_bare00\r\n"));
			assert!(!head.contains("X-Batch-Files"), "{head}");
			assert!(!head.contains("X-Batch-Bytes"), "{head}");

			// Not a run at all — the mount's write-through, a rehearsal —
			// carries no stamp of any kind
			let (cfg, asked) = script_door(vec![(200, r#"{"landed":[]}"#)]);
			let _ = send_blobs(&cfg, Some("tok"), Run::default(), &blobs)
				.await
				.expect("the batch lands");
			let head = head_of(&asked);
			assert!(!head.contains("X-Batch"), "{head}");
		}

		/// The run's end: one `POST /kurji/ingest/end`, the run's `X-Batch`
		/// and an empty body — no plan headers, which are the plan's and not
		/// the end's. A call that isn't a run has nothing to announce, so it
		/// sends no request at all (the door would have to answer an ask
		/// nobody made).
		#[tokio::test]
		async fn the_end_is_one_empty_post_and_a_non_run_says_nothing() {
			let (cfg, asked) = script_door(vec![(200, r#"{}"#)]);
			end(&cfg, Some("tok"), Run::of("ingest_t1h69s_theend"))
				.await
				.expect("the end is taken");
			let asked = asked.mlock();
			assert_eq!(asked.len(), 1, "exactly one request");
			let (path, body, head) = &asked[0];
			assert_eq!(path.as_str(), END);
			assert!(
				head.starts_with("POST /kurji/ingest/end HTTP/1.1\r\n"),
				"{head}"
			);
			assert!(
				head.contains("\r\nX-Batch: ingest_t1h69s_theend\r\n"),
				"{head}"
			);
			assert!(!head.contains("X-Batch-Files"), "no plan on an end: {head}");
			assert!(!head.contains("X-Batch-Bytes"), "no plan on an end: {head}");
			assert!(
				head.contains("\r\ncontent-length: 0\r\n"),
				"an empty body, announced as such: {head}"
			);
			assert!(body.is_empty(), "nothing rode: {body:?}");

			// A call that isn't a run: nothing to say, so no request at all.
			// The one scripted answer stays unanswered — a request would
			// appear in the door's record.
			let (cfg, asked) = script_door(vec![(200, r#"{}"#)]);
			end(&cfg, Some("tok"), Run::default())
				.await
				.expect("nothing to announce is not a failure");
			assert!(
				asked.mlock().is_empty(),
				"a non-run's end is no request at all"
			);
		}
	}
}

#[cfg(feature = "conn")]
pub use wire::{end, have, send_blob_sliced, send_blobs, tree};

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

	/// D11: the Takeout import's `takeout_…` was a second copy of this with
	/// a weaker tail. One mint, any door — same shape, same entropy, and
	/// two runs of the same door in the same second still differ.
	#[test]
	fn any_door_mints_the_same_shape_with_the_same_entropy() {
		let id = run_id_for("takeout");
		let parts: Vec<&str> = id.split('_').collect();
		assert_eq!(parts.len(), 3, "{id}");
		assert_eq!(parts[0], "takeout");
		u64::from_str_radix(parts[1], 36).expect("base-36 seconds");
		assert_eq!(parts[2].len(), 6, "the full tail, not a xor of two smalls");
		assert!(
			id.bytes()
				.all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'_'),
			"header-clean: {id}"
		);
		assert_ne!(
			run_id_for("takeout"),
			id,
			"two imports in one second differ"
		);
		// The ingest door is this function, so the two can't drift
		assert!(run_id().starts_with("ingest_"));
	}

	/// R13: the one thing that changed about the ladder is 429. Everything
	/// else — four attempts, a second's wait — is what these doors have
	/// always done, and a test says so out loud so a later tweak is a
	/// decision, not a drift.
	#[test]
	fn the_default_ladder_is_todays_plus_waiting_out_a_slow_down() {
		let policy = RetryPolicy::default();
		assert_eq!(policy.tries, 4);
		assert_eq!(policy.start, Duration::from_secs(1));
		assert!(policy.retry_429, "R13: a slow-down is weather, not a no");
		// 1 s, 2 s, 4 s: the last two clear the 2 s per-IP window a dev
		// lane's node holds us to
		let waits: Vec<Duration> = (0..policy.tries - 1)
			.scan(policy.start, |w, _| {
				let this = *w;
				*w *= 2;
				Some(this)
			})
			.collect();
		assert_eq!(waits, vec![
			Duration::from_secs(1),
			Duration::from_secs(2),
			Duration::from_secs(4)
		]);
	}

	/// **The one taxonomy, written down.** Three doors used to carry a copy
	/// of this each and one of them had 408 on the wrong side — which is how
	/// a photo the node timed out reading became a photo the node refused,
	/// and a queued birth became a dropped one. The table is here so the
	/// next door asks instead of copying.
	#[test]
	fn one_taxonomy_says_what_is_weather_and_what_is_an_answer() {
		// Come back later: it can all be a different answer in a minute
		for status in [401, 408, 429, 500, 502, 503, 504] {
			assert!(weather(status), "{status} is worth asking again");
		}
		// The node's own no, and asking twice only wastes a minute
		for status in [400, 403, 404, 409, 413, 415, 422] {
			assert!(!weather(status), "{status} won't be a different answer");
		}
		// 2xx never reaches here, but it is nobody's weather either
		assert!(!weather(200) && !weather(204));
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
		let bodies = tree_bodies(
			&Machine::named("anna-laptop"),
			"run-1",
			"/home/anna",
			&entries,
		);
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
		assert!(
			v.get("device").is_none(),
			"no key, no identity fields — the pre-keying call"
		);
		// A keyed call carries the whole identity, proof included
		let key = std::sync::Arc::new(crate::secret::DeviceKey::mint());
		let bodies = tree_bodies(
			&Machine::of("anna-laptop", key.clone()).adopting("anna-laptop"),
			"run-1",
			"/home/anna",
			&entries,
		);
		let v: serde_json::Value = serde_json::from_str(&bodies[0]).unwrap();
		let id = key.id();
		assert_eq!(v["device"], id.as_str());
		assert_eq!(v["key"], key.public());
		assert_eq!(v["adopt"], "anna-laptop");
		let body = machine_proof_body(&id, "run-1");
		assert!(
			crate::secret::verify(key.public(), body.as_bytes(), v["proof"].as_str().unwrap()),
			"the proof is the key's, over the run the call carries"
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
