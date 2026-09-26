//! The one HTTP stack: hand-rolled requests over the same TLS the websocket
//! dials with.
//!
//! One TLS stack for the whole core keeps the app's dependency tree (and
//! its Android build) honest, and the `auth` cookie has to be handled
//! exactly, not approximately. Every answer is read through
//! [`read_answer`]'s idle deadline, so a door that accepts and never
//! answers is an error the caller can act on (DACRU-2, P7).
//!
//! **One-shots obey the dial plan.** Every one-shot helper here tries the
//! connection's current target first and steps to the next box on a
//! *transport* failure only — an HTTP answer, 2xx or 500, is the box's word
//! and never causes a hop. Uploads are the exception by design: the drain
//! hands [`Uploader::post`] the box it is standing on, so a photo goes
//! exactly where the session is. [`post_raw_at`] is the renewal walk's
//! one-box ask: the walk does its own stepping — a refusal included
//! (`docs/family_client.md`, "Sessions") — so the helper itself never hops.

use std::{future::Future, path::PathBuf, pin::Pin, time::Duration};

use log::debug;
use serde::Deserialize;
use tokio::{
	io::{AsyncReadExt, AsyncWriteExt},
	time,
};

use super::{
	Config, Posted, Target, Uploader,
	dial::{Stream, open},
};
use crate::{batch::Segment, upload::Upload};

/// How long an HTTP answer may go quiet before the request is given up
/// on. Idle, not total: a 2 GB blob on a slow link must be allowed to take
/// its time, but a door that accepted and never answers — or went silent
/// halfway — used to hold the caller forever, and under dacru's
/// single-threaded FUSE dispatch that froze the whole mount (DACRU-2, P7).
/// Every hand-rolled helper below reads its answer through [`read_answer`].
const READ_IDLE: Duration = Duration::from_secs(30);

/// Reads a `connection: close` answer to EOF — the way every helper here
/// does, no content-length or chunked parsing to get wrong — giving up
/// once the wire stays quiet for `idle`. A stalled peer is an error the
/// caller can act on, never a wait it can't.
pub(super) async fn read_answer(
	stream: &mut Stream,
	raw: &mut Vec<u8>,
	host: &str,
	idle: Duration,
) -> Result<(), String> {
	let mut chunk = [0u8; 16 * 1024];
	loop {
		let n = match time::timeout(idle, stream.read(&mut chunk)).await {
			Ok(Ok(0)) => return Ok(()),
			Ok(Ok(n)) => n,
			Ok(Err(err)) => return Err(format!("Couldn't read {host}'s answer: {err}")),
			Err(_) => {
				return Err(format!(
					"{host} went quiet for {}s without finishing its answer",
					idle.as_secs()
				));
			},
		};
		raw.extend_from_slice(&chunk[..n]);
	}
}

/// Logs in over HTTPS and returns the `auth` token.
///
/// Deliberately a hand-rolled request: one TLS stack for the whole core
/// keeps the app's dependency tree (and its Android build) honest, and
/// the cookie has to be handled exactly, not approximately. The current
/// target is asked first; a wire that doesn't answer steps to the next box,
/// while an HTTP refusal — a wrong password is the box's word — comes
/// straight back.
pub async fn login(cfg: &Config, user: &str, pass: &str) -> Result<String, String> {
	let body = serde_json::json!({"user": user, "pass": pass}).to_string();
	let targets = cfg.targets(&[]);
	let mut last = None;
	for (i, target) in targets.iter().enumerate() {
		match login_at(target, &body).await {
			Ok((head, body)) => {
				let status = status_of(&head, target)?;
				if status != 200 {
					let reason = body.trim();
					return Err(if reason.is_empty() {
						format!("Login failed ({status})")
					} else {
						format!("Login failed ({status}): {reason}")
					});
				}
				return auth_cookie(&head).ok_or_else(|| "Login gave us no token".to_owned());
			},
			Err(reason) => {
				last = Some(reason);
				if i + 1 < targets.len() {
					debug!("{} didn't answer; trying the next box.", target.base);
				}
			},
		}
	}
	Err(last.unwrap_or_else(|| "There's no box in this family to ask.".into()))
}

/// One login attempt, at one target. `Err` is a transport failure only —
/// the status line comes back to the caller as an answer.
async fn login_at(target: &Target, body: &str) -> Result<(String, String), String> {
	let host = target.authority();
	let mut stream = open(target).await?;
	let req = format!(
		"POST /login HTTP/1.1\r\nHost: {host}\r\ncontent-type: application/json\r\n\
		 content-length: {}\r\nconnection: close\r\n\r\n{body}",
		body.len()
	);
	stream
		.write_all(req.as_bytes())
		.await
		.map_err(|err| format!("Couldn't ask {host} to log us in: {err}"))?;
	stream.flush().await.ok();

	// `connection: close` means read to EOF: no content-length or chunked
	// parsing to get wrong
	let mut raw = Vec::new();
	read_answer(&mut stream, &mut raw, &host, READ_IDLE).await?;
	let text = String::from_utf8_lossy(&raw);
	let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
	Ok((head.to_string(), body.to_string()))
}

/// The status line of one answer, or why it wasn't one.
fn status_of(head: &str, target: &Target) -> Result<u16, String> {
	head
		.lines()
		.next()
		.and_then(|l| l.split_whitespace().nth(1))
		.and_then(|c| c.parse::<u16>().ok())
		.ok_or_else(|| format!("{} didn't answer with HTTP", target.authority()))
}

/// One DELETE with a JSON body, hand-rolled the way [`login`] is and for
/// the same reason: one TLS stack for the whole core. dacru's true delete
/// (`rm` at the mount root) rides here — the one write the journal
/// doesn't express, sent the same way the app would send it. A transport
/// failure steps to the next box; the answering box's status is the answer.
pub async fn delete_json(
	cfg: &Config,
	endpoint: &str,
	token: Option<&str>,
	body: &str,
) -> Result<(u16, String), String> {
	let mut last = None;
	for target in cfg.targets(&[]) {
		match delete_at(&target, endpoint, token, body).await {
			Ok(answer) => return Ok(answer),
			Err(reason) => last = Some(reason),
		}
	}
	Err(last.unwrap_or_else(|| "There's no box in this family to ask.".into()))
}

async fn delete_at(
	target: &Target,
	endpoint: &str,
	token: Option<&str>,
	body: &str,
) -> Result<(u16, String), String> {
	let host = target.authority();
	let mut stream = open(target).await?;
	let mut head = format!(
		"DELETE {endpoint} HTTP/1.1\r\nHost: {host}\r\ncontent-type: application/json\r\n\
		 content-length: {}\r\nconnection: close\r\n",
		body.len()
	);
	if let Some(token) = token {
		head.push_str(&format!("cookie: auth={token}\r\n"));
	}
	head.push_str("\r\n");
	stream
		.write_all(head.as_bytes())
		.await
		.map_err(|err| format!("Couldn't ask {host} to delete: {err}"))?;
	stream
		.write_all(body.as_bytes())
		.await
		.map_err(|err| format!("The request to {host} stopped partway: {err}"))?;
	stream.flush().await.ok();

	// `connection: close` means read to EOF, as login does
	let mut raw = Vec::new();
	read_answer(&mut stream, &mut raw, &host, READ_IDLE).await?;
	let text = String::from_utf8_lossy(&raw);
	let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
	let status = status_of(head, target)?;
	Ok((status, body.trim().to_string()))
}

/// **A refusal in the node's own words**: what it said, with the status in
/// front of it — and just the status when it said nothing. Every door in
/// this crate hands its `Err` back through here, so a person sees one
/// shape whichever one they knocked on.
pub fn reason(status: u16, body: &str) -> String {
	let body = body.trim();
	if body.is_empty() {
		format!("the node answered {status}")
	} else {
		format!("{status}: {body}")
	}
}

/// One GET whose answer is JSON: 2xx parses as `T`, a not-found is `None`,
/// anything else is the node's [`reason`].
///
/// Two shapes of not-found, because a node has two ways of not having
/// something for you: its own 404, and chunk's `403 NotFound` — an id that
/// exists but that this session has no window on. Neither is an error to
/// carry up; both mean "not here for you".
pub async fn get_json<T: for<'de> Deserialize<'de>>(
	cfg: &Config,
	endpoint: &str,
	token: Option<&str>,
) -> Result<Option<T>, String> {
	let (status, body) = get_raw(cfg, endpoint, token).await?;
	let text = String::from_utf8_lossy(&body);
	if status == 404 || (status == 403 && text.contains("NotFound")) {
		return Ok(None);
	}
	if !(200..300).contains(&status) {
		return Err(reason(status, &text));
	}
	serde_json::from_str(&text)
		.map(Some)
		.map_err(|_| "the node's answer didn't make sense".into())
}

/// One POST with nothing to say — the doors that *do* something rather
/// than take something. 2xx is done; anything else is the node's
/// [`reason`].
pub async fn post_empty(
	cfg: &Config,
	endpoint: &str,
	token: Option<&str>,
) -> Result<(), String> {
	let (status, body) = post_raw(cfg, endpoint, token, "application/json", b"").await?;
	if (200..300).contains(&status) {
		return Ok(());
	}
	Err(reason(status, &body))
}

/// Pulls `auth=<token>` out of the response's Set-Cookie lines
pub(super) fn auth_cookie(head: &str) -> Option<String> {
	head
		.lines()
		.filter_map(|l| l.split_once(':'))
		.filter(|(k, _)| k.trim().eq_ignore_ascii_case("set-cookie"))
		.filter_map(|(_, v)| v.trim().strip_prefix("auth=").map(|v| v.to_owned()))
		.map(|v| v.split(';').next().unwrap_or_default().trim().to_owned())
		.find(|v| !v.is_empty())
}

/// Where media takes an upload on a monolithic node
pub const MEDIA_POST: &str = "/kurji/kurji";

/// Posts spooled uploads to the node over the same hand-rolled HTTP
/// [`login`] uses, and for the same reason: one TLS stack for the whole
/// core, and no HTTP client in a crate that has to build for a phone.
///
/// The app does **not** use this — it already owns the bridge's transport
/// (cookie capture, node resolution, its own timeouts) and hands the core
/// an [`Uploader`] built on that. This exists so the headless core is
/// whole, which is what `test_e2e` drives.
pub struct NodeUploader {
	/// The upload endpoint, e.g. [`MEDIA_POST`]
	path: String,
}

impl NodeUploader {
	pub fn new(path: impl Into<String>) -> Self { Self { path: path.into() } }
}

impl Uploader for NodeUploader {
	fn post(
		&self,
		token: Option<String>,
		target: Target,
		upload: Upload,
		path: PathBuf,
		op: String,
	) -> Pin<Box<dyn Future<Output = Posted> + Send>> {
		let endpoint = self.path.clone();
		Box::pin(async move {
			// The recorded size becomes the content-length the wire promises,
			// so it's held against the file first: one that changed since it
			// was queued is refused whole, never sent torn. (A recorded 0 is
			// an entry from before sizes were kept — nothing to hold it to.)
			let len = match std::fs::metadata(&path) {
				Ok(m) => m.len(),
				Err(err) => {
					return Posted::Refused(format!("Couldn't read the spooled file: {err}"));
				},
			};
			if upload.size > 0 && len != upload.size {
				return Posted::Refused(format!(
					"The file changed size while it waited ({} bytes when queued, {len} now).",
					upload.size
				));
			}
			let mime = if upload.mime.is_empty() {
				"application/octet-stream".into()
			} else {
				upload.mime
			};
			// Streamed off disk — a spooled photo or dacru's repo bundle is
			// never whole in memory. `x-talebox-op` carries the journal's op
			// id, so a retry is one request end to end in the box's log;
			// media dedups on content, not on this.
			let file = [Segment::File {
				path,
				offset: 0,
				len,
			}];
			let patience = upload_timeout(len as usize);
			match time::timeout(
				patience,
				send_body_at(
					&target,
					"POST",
					&endpoint,
					token.as_deref(),
					&mime,
					&[("x-talebox-op", &op)],
					Body::Segments(&file),
					patience,
				),
			)
			.await
			{
				Ok(Ok((status, body))) => Posted::from_http(status, &body),
				Ok(Err(reason)) => Posted::Unreachable(reason),
				// A freeze mid-POST leaves the read blocked forever otherwise,
				// and the photo queue behind it
				Err(_) => Posted::Unreachable("The upload took too long; will retry.".into()),
			}
		})
	}
}

/// How long a POST of `len` bytes gets before it's called unreachable:
/// a floor for the handshake plus time at a rate any live uplink beats
/// (a second per 32 KiB). `batch` paces its requests by the same clock.
pub fn upload_timeout(len: usize) -> Duration {
	Duration::from_secs(30 + (len / (32 * 1024)) as u64)
}

/// One POST with a caller-supplied content-type, hand-rolled the way
/// [`login`] is and for the same reason: one TLS stack for the whole core,
/// and no HTTP client in a crate that has to build for a phone. The ingest
/// doors (`crate::batch`) ride here.
pub async fn post_raw(
	cfg: &Config,
	endpoint: &str,
	token: Option<&str>,
	content_type: &str,
	body: &[u8],
) -> Result<(u16, String), String> {
	post_raw_with(cfg, endpoint, token, content_type, &[], body).await
}

/// [`post_raw`] with extra request headers — the ingest doors' run stamp
/// (`crate::batch::X_BATCH`) rides here. Names and values go on the wire
/// as given, so they must be header-clean: no CR or LF.
pub async fn post_raw_with(
	cfg: &Config,
	endpoint: &str,
	token: Option<&str>,
	content_type: &str,
	headers: &[(&str, &str)],
	body: &[u8],
) -> Result<(u16, String), String> {
	send_raw(cfg, "POST", endpoint, token, content_type, headers, body).await
}

/// **[`post_raw`] at one named target**: one request, one door, no plan.
/// The renewal's walk asks each box in turn, and the signed request it
/// carries must name the box it actually reaches — a helper that hopped on
/// its own would put one box's host on another box's wire.
pub(super) async fn post_raw_at(
	target: &Target,
	endpoint: &str,
	token: Option<&str>,
	content_type: &str,
	body: &[u8],
) -> Result<(u16, String), String> {
	send_body_at(
		target,
		"POST",
		endpoint,
		token,
		content_type,
		&[],
		Body::Bytes(body),
		upload_timeout(body.len()),
	)
	.await
}

/// [`post_raw_with`] with the verb spelled out. Everything the ingest side
/// asks for is a POST but one: kurji's record patch (`PATCH /kurji/<id>`,
/// the date ladder's hand-set rung, which the Takeout import writes). A
/// second hand-rolled request would be a second place to get HTTP wrong.
pub async fn send_raw(
	cfg: &Config,
	method: &str,
	endpoint: &str,
	token: Option<&str>,
	content_type: &str,
	headers: &[(&str, &str)],
	body: &[u8],
) -> Result<(u16, String), String> {
	// The read's idle follows the same clock the caller's patience does: a
	// request that was given the time to carry `len` bytes is given that
	// time to be answered, not [`READ_IDLE`]'s floor ([`upload_timeout`]).
	send_body(
		cfg,
		method,
		endpoint,
		token,
		content_type,
		headers,
		Body::Bytes(body),
		upload_timeout(body.len()),
	)
	.await
}

/// What one request can put on the wire: bytes in hand, or [`Segment`]s —
/// framing in hand, file ranges copied off disk through a bounded buffer
/// ([`STREAM_BUF`]) — so a body is never whole in memory. Both are borrows
/// a retry can replay: the files are re-read each attempt, not held.
#[derive(Clone, Copy)]
pub(crate) enum Body<'a> {
	Bytes(&'a [u8]),
	Segments(&'a [Segment]),
}

impl Body<'_> {
	/// The exact content-length, known before any file is read — segment
	/// lengths answer from the plan, not the disk
	pub(crate) fn len(&self) -> u64 {
		match self {
			Body::Bytes(b) => b.len() as u64,
			Body::Segments(s) => s.iter().map(Segment::len).sum(),
		}
	}
}

/// The streamed lanes' buffer: file bytes cross in steps this size, so a
/// 128 MiB batch costs 256 KiB of RAM instead of two copies of itself.
const STREAM_BUF: usize = 256 * 1024;

/// The one request writer under [`send_raw`] and [`NodeUploader`]: the
/// head with an exact content-length, then the body — in hand, or copied
/// off disk in [`STREAM_BUF`] steps. Before the head goes out, every file
/// range is checked to still cover its plan: a stale plan refuses cleanly
/// here rather than tearing a request the box has already started
/// reading. (A file that shrinks *mid-copy* still tears one — its length
/// was already promised — and the next attempt's check answers that.)
///
/// The plan is walked the way [`login`] walks it: a transport failure
/// steps to the next box, an HTTP answer never does.
// The request's own shape, one argument per line the wire writes.
#[allow(
	clippy::too_many_arguments,
	reason = "the request's own shape, one argument per line the wire writes"
)]
pub(crate) async fn send_body(
	cfg: &Config,
	method: &str,
	endpoint: &str,
	token: Option<&str>,
	content_type: &str,
	headers: &[(&str, &str)],
	body: Body<'_>,
	idle: Duration,
) -> Result<(u16, String), String> {
	let targets = cfg.targets(&[]);
	let mut last = None;
	for (i, target) in targets.iter().enumerate() {
		match send_body_at(
			target,
			method,
			endpoint,
			token,
			content_type,
			headers,
			body,
			idle,
		)
		.await
		{
			Ok(answer) => return Ok(answer),
			Err(reason) => {
				last = Some(reason);
				if i + 1 < targets.len() {
					debug!("{} didn't answer; trying the next box.", target.base);
				}
			},
		}
	}
	Err(last.unwrap_or_else(|| "There's no box in this family to ask.".into()))
}

/// One request, at one target. `Err` is a transport failure only.
///
/// `idle` is how long the answer may go quiet before it is given up on: the
/// caller's own patience, not the floor — [`send_raw`] and `crate::batch`
/// both size it to the work they asked for ([`upload_timeout`]), because a
/// door that is sealing a batch is busy, not silent.
#[allow(
	clippy::too_many_arguments,
	reason = "the request's own shape, one argument per line the wire writes"
)]
async fn send_body_at(
	target: &Target,
	method: &str,
	endpoint: &str,
	token: Option<&str>,
	content_type: &str,
	headers: &[(&str, &str)],
	body: Body<'_>,
	idle: Duration,
) -> Result<(u16, String), String> {
	let host = target.authority();
	if let Body::Segments(segments) = body {
		for seg in segments {
			if let Segment::File { path, offset, len } = seg {
				let have = std::fs::metadata(path)
					.map_err(|err| format!("Couldn't read {}: {err}", path.display()))?
					.len();
				if offset + len > have {
					return Err(format!(
						"{} changed size since it was hashed",
						path.display()
					));
				}
			}
		}
	}
	let mut stream = open(target).await?;
	let mut head = format!(
		"{method} {endpoint} HTTP/1.1\r\nHost: {host}\r\ncontent-type: {content_type}\r\n\
		 content-length: {}\r\nconnection: close\r\n",
		body.len()
	);
	if let Some(token) = token {
		head.push_str(&format!("cookie: auth={token}\r\n"));
	}
	for (name, value) in headers {
		head.push_str(&format!("{name}: {value}\r\n"));
	}
	head.push_str("\r\n");
	stream
		.write_all(head.as_bytes())
		.await
		.map_err(|err| format!("Couldn't ask {host} to take the request: {err}"))?;
	let stopped = |err| format!("The request to {host} stopped partway: {err}");
	match body {
		Body::Bytes(bytes) => stream.write_all(bytes).await.map_err(stopped)?,
		Body::Segments(segments) => {
			let mut buf = vec![0u8; STREAM_BUF];
			for seg in segments {
				match seg {
					Segment::Bytes(bytes) => stream.write_all(bytes).await.map_err(stopped)?,
					Segment::File { path, offset, len } => {
						use std::io::{Read, Seek, SeekFrom};
						let cant = |err| format!("Couldn't read {}: {err}", path.display());
						let mut file = std::fs::File::open(path).map_err(cant)?;
						file.seek(SeekFrom::Start(*offset)).map_err(cant)?;
						let mut left = *len;
						while left > 0 {
							let want = left.min(STREAM_BUF as u64) as usize;
							let n = file.read(&mut buf[..want]).map_err(cant)?;
							if n == 0 {
								return Err(format!("{} shrank while it was being sent", path.display()));
							}
							stream.write_all(&buf[..n]).await.map_err(stopped)?;
							left -= n as u64;
						}
					},
				}
			}
		},
	}
	stream.flush().await.ok();

	// `connection: close` means read to EOF, as login does — on the
	// caller's clock, not the floor.
	let mut raw = Vec::new();
	read_answer(&mut stream, &mut raw, &host, idle).await?;
	let text = String::from_utf8_lossy(&raw);
	let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
	let status = status_of(head, target)?;
	Ok((status, body.to_owned()))
}

/// One GET, hand-rolled the way [`login`] is and for the same reason: one
/// TLS stack for the whole core. **Binary-safe** — the blob door answers
/// raw bytes, and a lossy string round-trip would corrupt them — which is
/// why this returns `Vec<u8>` where [`post_raw`] returns text. The mount's
/// read doors (`crate::hosts`) ride here. A transport failure steps to the
/// next box; any HTTP answer is the answer.
pub async fn get_raw(
	cfg: &Config,
	endpoint: &str,
	token: Option<&str>,
) -> Result<(u16, Vec<u8>), String> {
	let targets = cfg.targets(&[]);
	let mut last = None;
	for (i, target) in targets.iter().enumerate() {
		match get_at(target, endpoint, token).await {
			Ok(answer) => return Ok(answer),
			Err(reason) => {
				last = Some(reason);
				if i + 1 < targets.len() {
					debug!("{} didn't answer; trying the next box.", target.base);
				}
			},
		}
	}
	Err(last.unwrap_or_else(|| "There's no box in this family to ask.".into()))
}

async fn get_at(
	target: &Target,
	endpoint: &str,
	token: Option<&str>,
) -> Result<(u16, Vec<u8>), String> {
	let host = target.authority();
	let mut stream = open(target).await?;
	let mut head =
		format!("GET {endpoint} HTTP/1.1\r\nHost: {host}\r\nconnection: close\r\n");
	if let Some(token) = token {
		head.push_str(&format!("cookie: auth={token}\r\n"));
	}
	head.push_str("\r\n");
	stream
		.write_all(head.as_bytes())
		.await
		.map_err(|err| format!("Couldn't ask {host}: {err}"))?;
	stream.flush().await.ok();

	// `connection: close` means read to EOF, as login does
	let mut raw = Vec::new();
	read_answer(&mut stream, &mut raw, &host, READ_IDLE).await?;
	let at = raw
		.windows(4)
		.position(|w| w == b"\r\n\r\n")
		.ok_or_else(|| format!("{host} didn't answer with HTTP"))?;
	let head = String::from_utf8_lossy(&raw[..at]);
	let status = status_of(&head, target)?;
	let body = &raw[at + 4..];
	// A proxy in front (the box's own door) may re-frame the body chunked;
	// the framing is not the bytes
	let chunked = head.lines().any(|l| {
		l.split_once(':').is_some_and(|(k, v)| {
			k.trim().eq_ignore_ascii_case("transfer-encoding")
				&& v.trim().eq_ignore_ascii_case("chunked")
		})
	});
	let body = if chunked {
		unchunk(body).ok_or_else(|| format!("{host}'s answer didn't make sense"))?
	} else {
		body.to_vec()
	};
	Ok((status, body))
}

/// Undoes `transfer-encoding: chunked` framing: `<hex len>\r\n<bytes>\r\n`
/// until a zero-length chunk. `None` when the framing lies.
fn unchunk(mut body: &[u8]) -> Option<Vec<u8>> {
	let mut out = Vec::new();
	loop {
		let line_end = body.windows(2).position(|w| w == b"\r\n")?;
		let size_line = std::str::from_utf8(&body[..line_end]).ok()?;
		// Chunk extensions (`;…`) are legal and ignorable
		let size = usize::from_str_radix(size_line.split(';').next()?.trim(), 16).ok()?;
		body = &body[line_end + 2..];
		if size == 0 {
			return Some(out);
		}
		if body.len() < size + 2 {
			return None;
		}
		out.extend_from_slice(&body[..size]);
		body = &body[size + 2..];
	}
}

impl Posted {
	/// What an upload's HTTP answer means for the entry that produced it.
	///
	/// The split that matters is "retry" vs "don't": anything the node
	/// could answer differently later leaves the photo queued, because a
	/// queued photo is visible and a dropped one is not. Shared by both
	/// uploaders — the node's answer means the same thing whichever HTTP
	/// client carried it.
	pub fn from_http(status: u16, body: &str) -> Self {
		if (200..300).contains(&status) {
			return Self::Landed {
				id: media_id(body),
				// media answers a `by_hash` hit exactly as it answers a store;
				// `start_upload` is what knows this was a second attempt
				duplicate: false,
				seq: None,
			};
		}
		let reason = body.trim();
		let reason = if reason.is_empty() {
			format!("the node answered {status}")
		} else {
			format!("{status}: {reason}")
		};
		// The core's one taxonomy ([`crate::batch::weather`]): a stale token
		// is a login away, not a lost photo, and so is a bad minute
		if crate::batch::weather(status) {
			Self::Unreachable(reason)
		} else {
			Self::Refused(reason)
		}
	}
}

/// The `id` out of the `Media` json media answers an upload with
fn media_id(body: &str) -> Option<String> {
	serde_json::from_str::<serde_json::Value>(body)
		.ok()?
		.get("id")?
		.as_str()
		.map(str::to_owned)
}
