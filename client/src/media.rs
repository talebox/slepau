//! The media doors, one file at a time (`docs/dacru.md`'s `takeout` verb):
//! the drop door the web's drag-and-drop posts to, and the record patch
//! that stamps a told date.
//!
//! This is the wire half of a bulk import. A reader — dacru's Takeout
//! walk — decides *what* crosses and *under what name*; everything about
//! *how* it crosses lives here, because the design doc's rule is that
//! write paths are the client core's, full stop. Three rules it exists to
//! keep, each of which the import lane got wrong on its own:
//!
//! - **A file is never whole in memory.** The body is a file range
//!   ([`body_of`]) the wire copies out in bounded steps, so a 1 GiB video
//!   costs a buffer instead of a copy of itself — and a retry re-reads the
//!   file rather than holding it across four attempts (R12).
//! - **A session that ran out ends the run.** The node's no about the
//!   *session* is told apart from its no about the *file*
//!   ([`Nope::SignedOut`]): the token is renewed at the home door and the
//!   request tried once more, and if that doesn't take, the caller stops —
//!   instead of carrying every remaining file across just to collect
//!   refusals (R12).
//! - **What landed is known per file.** [`post_file`] answers with the
//!   record, so a caller writes each id down as it lands instead of
//!   holding a run's worth of them until the end and losing the lot to one
//!   bad minute (C1).
//!
//! Serial on purpose: a bulk import is the one client that could bury a
//! node, and nothing here is in a hurry. The retry ladder underneath is
//! [`crate::batch`]'s — one loop for the whole core (D5).

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{
	batch::{self, RetryPolicy, Segment},
	conn::{self, Config},
	hosts::query_escape,
	journal::now_secs,
};

/// The header the folder a drop came in under rides on — media keeps it as
/// `arrival.path`. Its twin is [`batch::X_BATCH`], the run's own id.
pub const X_PATH: &str = "X-Path";

/// kurji's record patch, where a told date lands. The POST door has a name
/// of its own ([`conn::MEDIA_POST`]); this one takes an id.
pub fn patch(id: &str) -> String { format!("/kurji/{id}") }

/// One file arriving at the drop door — everything the record's `arrival`
/// is made of, and nothing about why the caller chose it.
pub struct Arrival<'a> {
	/// Where the bytes are. They stay there: only a range of this file goes
	/// on the wire.
	pub path: &'a Path,
	/// What media stores as the record's name — the disposition's filename.
	pub name: &'a str,
	/// The folder it came in under ([`X_PATH`]); empty rides no header.
	pub album: &'a str,
	/// Its weight as the plan measured it. This becomes the request's
	/// content-length, so the file is held against it before a byte moves.
	pub size: u64,
	/// The content type a polite client sends. media sniffs the bytes
	/// anyway, so `application/octet-stream` is always an honest answer —
	/// and it is what an empty one becomes, like `conn`'s other upload lane.
	pub mime: &'a str,
}

/// The record media answered with. Everything else on it is the gallery's
/// business, not ours.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Record {
	pub id: String,
	#[serde(default)]
	pub taken: Option<Taken>,
}

impl Record {
	/// The capture date the record carries, if it carries one.
	pub fn taken_ts(&self) -> Option<i64> { self.taken.as_ref().map(|t| t.ts) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Taken {
	pub ts: i64,
}

/// A no, and how much of the run it costs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Nope {
	/// The node said no about *this* file — or we did, before sending it.
	/// One receipt line; the run goes on.
	Refused(String),
	/// **Nobody is signed in here any more.** The token was renewed at the
	/// door and the node said no again, or there was no way to renew it. The
	/// next file would answer the same, so the run stops here.
	SignedOut(String),
	/// **Nobody answered** — no answer at all, or one of the answers the
	/// core calls weather ([`batch::weather`]): a run of 5xx and slow-downs
	/// the ladder waited out to the end, or a request the node gave up
	/// reading (408). A node that is drowning hasn't taken the next file
	/// either, so this ends the run too; but it says nothing about the
	/// session, and it says nothing about the *file* — which stays queued,
	/// and the same run picks up later where it stopped.
	Wire(String),
}

impl std::fmt::Display for Nope {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		match self {
			Self::Refused(why) | Self::SignedOut(why) | Self::Wire(why) => f.write_str(why),
		}
	}
}

/// The session a run sends under, and its one way to get a fresh one.
///
/// A bulk import outlives its token: an overnight run starts with a
/// session that runs out at 3am, and every request after that is refused.
/// So the token isn't a `&str` passed down the call chain — it's this,
/// which the node can talk the caller out of and into again
/// ([`conn::renew_saved`], one renewal per request).
pub struct Auth {
	token: String,
	/// The data dir the token and this device's key live in. `None` is a
	/// caller that holds a token and renews it somewhere else — the app,
	/// whose own socket does this (`conn`'s `Renewal`).
	data: Option<PathBuf>,
	/// How many times the door minted a fresh session for this run. Only
	/// ever a line for the person; the run doesn't branch on it.
	renewals: u32,
}

impl Auth {
	/// A run under `token`, renewable from the keys in `data`.
	pub fn new(token: impl Into<String>, data: Option<PathBuf>) -> Self {
		Self {
			token: token.into(),
			data,
			renewals: 0,
		}
	}

	/// The token to send with right now.
	pub fn token(&self) -> &str { &self.token }

	/// How many fresh sessions this run has been through.
	pub fn renewals(&self) -> u32 { self.renewals }

	/// Asks the home door for a fresh session and sends with it from here
	/// on. `Err` is the reason, in a person's words — including the plain
	/// case of a caller who has no keys to renew with.
	async fn renew(&mut self, cfg: &Config) -> Result<(), String> {
		let data = self
			.data
			.as_deref()
			.ok_or("there are no keys here to renew a session with")?;
		self.token = conn::renew_saved(cfg, data).await?;
		self.renewals += 1;
		Ok(())
	}
}

/// The request body for one arrival: the file left where it is, as the one
/// range the wire copies out in bounded steps — never a copy of the file
/// in memory, and re-read (not held) if the request goes again.
///
/// The plan's size becomes the request's content-length, so a file that
/// changed since it was planned stays home as a named refusal here rather
/// than tearing a request the node has already started reading —
/// `batch::send_blobs`' rule, for one file.
pub fn body_of(file: &Arrival<'_>) -> Result<Vec<Segment>, String> {
	match std::fs::File::open(file.path).and_then(|f| f.metadata()) {
		Ok(m) if m.len() == file.size => Ok(vec![Segment::File {
			path: file.path.to_path_buf(),
			offset: 0,
			len: file.size,
		}]),
		Ok(_) => Err(batch::CHANGED.into()),
		Err(err) => Err(format!("couldn't read it here: {err}")),
	}
}

/// **One file through the drop door** — the same one the web's
/// drag-and-drop uses: the filename in the disposition, the run in
/// `X-Batch`, the folder in [`X_PATH`]. The answer is the record, which —
/// when the node already held these bytes — is the record it already had
/// (`by_hash`), so a re-run of an interrupted import is cheap and safe.
pub async fn post_file(
	cfg: &Config,
	auth: &mut Auth,
	run: Option<&str>,
	file: &Arrival<'_>,
	policy: &RetryPolicy,
) -> Result<Record, Nope> {
	let body = body_of(file).map_err(Nope::Refused)?;
	let disposition = format!("attachment; filename*=UTF-8''{}", query_escape(file.name));
	let album = query_escape(file.album);
	let mut headers: Vec<(&str, &str)> = Vec::with_capacity(3);
	if let Some(run) = run {
		headers.push((batch::X_BATCH, run));
	}
	headers.push(("content-disposition", disposition.as_str()));
	if !file.album.is_empty() {
		headers.push((X_PATH, album.as_str()));
	}
	let mime = if file.mime.is_empty() {
		"application/octet-stream"
	} else {
		file.mime
	};
	let text = send(
		cfg,
		auth,
		"POST",
		conn::MEDIA_POST,
		mime,
		&headers,
		conn::Body::Segments(&body),
		policy,
	)
	.await?;
	serde_json::from_str(&text).map_err(|e| Nope::Wire(batch::wire::garbled(e)))
}

/// **The date ladder's hand-set rung** (`PATCH /kurji/<id>`): a date
/// somebody told us, which is the one rung a later probe can't quietly
/// correct. Answers with the date the record ended up carrying — the
/// node's word for it, not ours.
pub async fn set_taken(
	cfg: &Config,
	auth: &mut Auth,
	id: &str,
	ts: i64,
	policy: &RetryPolicy,
) -> Result<i64, Nope> {
	let body = format!("{{\"taken\":{{\"ts\":{ts}}}}}");
	let text = send(
		cfg,
		auth,
		"PATCH",
		&patch(id),
		"application/json",
		&[],
		conn::Body::Bytes(body.as_bytes()),
		policy,
	)
	.await?;
	let record: Record =
		serde_json::from_str(&text).map_err(|e| Nope::Wire(batch::wire::garbled(e)))?;
	Ok(record.taken_ts().unwrap_or(ts))
}

/// One request, with the session's one second chance: [`batch`]'s ladder
/// underneath — so weather and slow-downs are waited out there — and, when
/// the node's no turns out to be about the session rather than the file,
/// one renewal at the home door and one more go.
#[allow(clippy::too_many_arguments)]
async fn send(
	cfg: &Config,
	auth: &mut Auth,
	method: &str,
	endpoint: &str,
	content_type: &str,
	headers: &[(&str, &str)],
	body: conn::Body<'_>,
	policy: &RetryPolicy,
) -> Result<String, Nope> {
	let mut may_renew = true;
	loop {
		let e = match batch::wire::call(
			cfg,
			method,
			endpoint,
			Some(auth.token()),
			headers,
			content_type,
			body,
			policy,
		)
		.await
		{
			Ok(text) => return Ok(text),
			Err(e) => e,
		};
		// Nobody answered at all: weather, and not this file's fault.
		let Some(status) = e.status else {
			return Err(Nope::Wire(e.why));
		};
		// The session's no comes first, because it is the only one worth a
		// renewal — and the only 401 that isn't just weather to wait out.
		if !about_the_session(status, &e.body, auth.token()) {
			// Everything else the core calls weather ends this run without
			// blaming the file: a node drowning in 5xx, one asking us to slow
			// down, one that gave up reading the request (408). It hasn't
			// taken the next file either, and this one is still on disk.
			return Err(match batch::weather(status) {
				true => Nope::Wire(e.why),
				false => Nope::Refused(e.why),
			});
		}
		if !may_renew || auth.renew(cfg).await.is_err() {
			return Err(Nope::SignedOut(e.why));
		}
		may_renew = false;
	}
}

/// Is this no about the session, or about the file?
///
/// A 401 is always the session: the node couldn't read the token at all.
/// A 403 is where the real one lives, and it is ambiguous — a session that
/// simply *ran out* reads at the door as nobody, and nobody gets a 403:
/// kurji's drop door in its own words ("public isn't allowed to upload"),
/// every other door as auth's `AuthError`. So a 403 counts when the answer
/// names the session, and when the token in hand has run out already —
/// whatever the node then chose to say about it.
///
/// Anything else is this file's own no and the run carries on, which is
/// also where a wrong guess lands us: exactly today's behavior.
fn about_the_session(status: u16, body: &str, token: &str) -> bool {
	match status {
		401 => true,
		403 => {
			body.contains("AuthError")
				|| body.contains("isn't allowed to upload")
				|| crate::secret::claims(token).is_some_and(|c| c.expired_at(now_secs()))
		},
		_ => false,
	}
}

#[cfg(test)]
mod tests {
	// The household's guard is a process-global lock and it is held across
	// the awaits below on purpose: it is what serializes these async tests
	// against each other. Dropping it before the await — what the lint asks —
	// is what would let two of them race over one fixture's worth of facts.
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
	use crate::{MutexRecover, secret::DeviceKey, test_env::TmpDir};

	/// One request as the door read it — enough to hold the wire to its
	/// promises without keeping a big body in the test's RAM either.
	#[derive(Debug, Default, Clone)]
	struct Asked {
		line: String,
		head: String,
		/// The first 4 KiB of the body, for the asserts about what rode
		start: Vec<u8>,
		/// …and how much of it arrived in total
		bytes: u64,
	}

	impl Asked {
		/// One header's value, case-insensitively — `None` when it wasn't sent
		fn header(&self, name: &str) -> Option<&str> {
			self.head.lines().skip(1).find_map(|l| {
				l.split_once(':')
					.filter(|(k, _)| k.trim().eq_ignore_ascii_case(name))
					.map(|(_, v)| v.trim())
			})
		}
		fn method(&self) -> &str { self.line.split_whitespace().next().unwrap_or("?") }
		fn path(&self) -> &str { self.line.split_whitespace().nth(1).unwrap_or("?") }
	}

	/// A scripted loopback door: answers in order, one connection per ask
	/// (`connection: close`, the way this crate's wire dials), and remembers
	/// what each request said. `batch`'s script door, grown a header table
	/// and a body it counts instead of keeps — the idiom, copied, so the
	/// core's tests never reach into dacru's.
	#[allow(clippy::type_complexity)]
	fn door(script: Vec<(u16, &str)>) -> (Config, Arc<Mutex<Vec<Asked>>>) {
		let script: Vec<(u16, String)> = script
			.into_iter()
			.map(|(status, body)| (status, body.to_owned()))
			.collect();
		let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
		let port = listener.local_addr().unwrap().port();
		let asked = Arc::new(Mutex::new(Vec::new()));
		let asked_ = asked.clone();
		std::thread::spawn(move || {
			for (status, body) in script {
				let Ok((mut stream, _)) = listener.accept() else {
					return;
				};
				// The head, then exactly the body it announces — so the
				// client's write never sees a reset before its read
				let mut raw = Vec::new();
				let mut chunk = vec![0u8; 64 * 1024];
				let mut got = Asked::default();
				let mut want = 0usize;
				loop {
					let n = stream.read(&mut chunk).unwrap_or(0);
					if n == 0 {
						break;
					}
					raw.extend_from_slice(&chunk[..n]);
					if let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
						got.head = String::from_utf8_lossy(&raw[..end]).into_owned();
						got.line = got.head.lines().next().unwrap_or_default().to_owned();
						want = got
							.header("content-length")
							.and_then(|v| v.parse().ok())
							.unwrap_or(0);
						raw.drain(..end + 4);
						break;
					}
				}
				got.bytes = raw.len() as u64;
				got.start = raw[..raw.len().min(4096)].to_vec();
				// Counted, not kept: a body that doesn't fit in RAM must not
				// need to fit in the test's either
				while (got.bytes as usize) < want {
					let n = stream.read(&mut chunk).unwrap_or(0);
					if n == 0 {
						break;
					}
					if got.start.len() < 4096 {
						let room = 4096 - got.start.len();
						got.start.extend_from_slice(&chunk[..n.min(room)]);
					}
					got.bytes += n as u64;
				}
				asked_.mlock().push(got);
				let reply = format!(
					"HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
					body.len()
				);
				stream.write_all(reply.as_bytes()).ok();
				stream.flush().ok();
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

	/// The waits shrunk to milliseconds — the same ladder, without a test
	/// sitting out production's seconds.
	fn quick() -> RetryPolicy {
		RetryPolicy {
			start: std::time::Duration::from_millis(5),
			..RetryPolicy::default()
		}
	}

	/// A token that says who it belongs to and when it runs out, read (never
	/// verified) by `secret::claims` — the shape auth mints.
	fn token_for(user: &str, exp: u64) -> String {
		use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine};
		let claims = serde_json::json!({
			"user": user,
			"exp": rfc3339_of(exp),
		})
		.to_string();
		let mut bytes = claims.into_bytes();
		// The signature the node checks and we don't
		bytes.extend_from_slice(&[0u8; 64]);
		format!("v4.public.{}", BASE64_URL_SAFE_NO_PAD.encode(bytes))
	}

	/// RFC3339, UTC, the way auth writes it — days since the epoch by hand,
	/// because this crate carries no date library.
	fn rfc3339_of(secs: u64) -> String {
		let days = secs / 86_400;
		let (mut y, mut rest) = (1970u64, days);
		let leap =
			|y: u64| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
		loop {
			let len = if leap(y) { 366 } else { 365 };
			if rest < len {
				break;
			}
			rest -= len;
			y += 1;
		}
		let months = [
			31,
			if leap(y) { 29 } else { 28 },
			31,
			30,
			31,
			30,
			31,
			31,
			30,
			31,
			30,
			31,
		];
		let mut m = 0;
		while rest >= months[m] {
			rest -= months[m];
			m += 1;
		}
		let day = secs % 86_400;
		format!(
			"{y:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
			m + 1,
			rest + 1,
			day / 3600,
			(day % 3600) / 60,
			day % 60
		)
	}

	fn a_photo(dir: &TmpDir, name: &str, bytes: &[u8]) -> PathBuf {
		let path = dir.join(name);
		std::fs::write(&path, bytes).unwrap();
		path
	}

	/// The one-byte jpeg the session tests post — the file is not what those
	/// are about.
	fn a_jpg(path: &Path) -> Arrival<'_> {
		Arrival {
			path,
			name: "a.jpg",
			album: "",
			size: 1,
			mime: "image/jpeg",
		}
	}

	/// The drop door's whole request, read off the door: the endpoint, the
	/// disposition media takes the name from, the run's stamp, the album's
	/// header — and the bytes, whole.
	#[tokio::test]
	async fn a_file_rides_with_its_name_its_run_and_its_folder() {
		let dir = TmpDir::new("client_media", "post");
		let path = a_photo(&dir, "IMG 0001.jpg", b"jpeg bytes");
		let (cfg, asked) = door(vec![(200, r#"{"id":"konud_gabov","taken":{"ts":42}}"#)]);
		let mut auth = Auth::new("tok", None);
		let record = post_file(
			&cfg,
			&mut auth,
			Some("takeout_t1h69s_ab12cd"),
			&Arrival {
				path: &path,
				name: "IMG 0001.jpg",
				album: "Trip to Bilbao",
				size: 10,
				mime: "image/jpeg",
			},
			&quick(),
		)
		.await
		.expect("the door took it");
		assert_eq!(record.id, "konud_gabov");
		assert_eq!(record.taken_ts(), Some(42));

		let asked = asked.mlock();
		assert_eq!(asked.len(), 1, "one file, one request");
		let got = &asked[0];
		assert_eq!(got.method(), "POST");
		assert_eq!(got.path(), conn::MEDIA_POST);
		assert_eq!(got.header("content-type"), Some("image/jpeg"));
		assert_eq!(
			got.header("content-disposition"),
			Some("attachment; filename*=UTF-8''IMG%200001.jpg"),
			"the name rides escaped — a space may not go raw on a header"
		);
		assert_eq!(got.header(batch::X_BATCH), Some("takeout_t1h69s_ab12cd"));
		assert_eq!(
			got.header(X_PATH),
			Some("Trip%20to%20Bilbao"),
			"the folder media keeps as arrival.path"
		);
		assert_eq!(got.header("content-length"), Some("10"));
		assert_eq!(got.start, b"jpeg bytes");
		assert_eq!(got.bytes, 10);
	}

	/// No folder, no header: a photo Google never filed anywhere must not
	/// arrive claiming to be in an album called "".
	#[tokio::test]
	async fn a_file_with_no_folder_sends_no_folder_header() {
		let dir = TmpDir::new("client_media", "no_album");
		let path = a_photo(&dir, "a.jpg", b"x");
		let (cfg, asked) = door(vec![(200, r#"{"id":"konud_gabov"}"#)]);
		let mut auth = Auth::new("tok", None);
		post_file(&cfg, &mut auth, None, &a_jpg(&path), &quick())
			.await
			.unwrap();
		let asked = asked.mlock();
		assert_eq!(asked[0].header(X_PATH), None);
		assert_eq!(asked[0].header(batch::X_BATCH), None, "no run, no stamp");
		// …and a caller with no idea what it is sending says so honestly
		let (cfg, asked) = door(vec![(200, r#"{"id":"konud_gabov"}"#)]);
		let mut nameless = a_jpg(&path);
		nameless.mime = "";
		post_file(&cfg, &mut auth, None, &nameless, &quick())
			.await
			.unwrap();
		assert_eq!(
			asked.mlock()[0].header("content-type"),
			Some("application/octet-stream")
		);
	}

	/// **The body is a range of the file, not a copy of it** (R12). This is
	/// the structural half: what `post_file` hands the wire is one
	/// [`Segment::File`], which `conn` copies out in 256 KiB steps — so a
	/// 1 GiB video's request costs a buffer, and four attempts cost the same
	/// buffer four times instead of four copies of the video.
	#[test]
	fn the_body_is_the_file_left_on_disk() {
		let dir = TmpDir::new("client_media", "streams");
		let path = a_photo(&dir, "big.mp4", b"0123456789");
		let body = body_of(&Arrival {
			path: &path,
			name: "big.mp4",
			album: "",
			size: 10,
			mime: "video/mp4",
		})
		.expect("a file that is what the plan says");
		assert_eq!(
			body,
			vec![Segment::File {
				path: path.clone(),
				offset: 0,
				len: 10,
			}],
			"a range, never Segment::Bytes of the whole file"
		);
		// And the plan's size is the promise: a file that changed since it
		// was planned stays home, named, before a byte moves
		std::fs::write(&path, b"012").unwrap();
		assert_eq!(
			body_of(&Arrival {
				path: &path,
				name: "big.mp4",
				album: "",
				size: 10,
				mime: "video/mp4",
			}),
			Err(batch::CHANGED.into())
		);
		assert!(
			body_of(&Arrival {
				path: &dir.join("nope.mp4"),
				name: "nope.mp4",
				album: "",
				size: 1,
				mime: "video/mp4",
			})
			.is_err_and(|why| why.starts_with("couldn't read it here")),
			"and an unreadable one is a refusal, not a run-ender"
		);
	}

	/// …and the same thing on the wire: a body past `conn`'s buffer crosses
	/// in steps and arrives whole, with the length promised up front.
	#[tokio::test]
	async fn a_body_past_the_wires_buffer_still_arrives_whole() {
		let dir = TmpDir::new("client_media", "big_body");
		// 700 KiB — over two 256 KiB steps, so the copy loop runs more than
		// once and the door still reads exactly what was promised
		let bytes: Vec<u8> = (0..700 * 1024).map(|i| (i % 251) as u8).collect();
		let path = a_photo(&dir, "big.mp4", &bytes);
		let (cfg, asked) = door(vec![(200, r#"{"id":"konud_gabov"}"#)]);
		let mut auth = Auth::new("tok", None);
		post_file(
			&cfg,
			&mut auth,
			None,
			&Arrival {
				path: &path,
				name: "big.mp4",
				album: "",
				size: bytes.len() as u64,
				mime: "video/mp4",
			},
			&quick(),
		)
		.await
		.expect("it crossed");
		let asked = asked.mlock();
		assert_eq!(
			asked[0].header("content-length").map(str::to_owned),
			Some(bytes.len().to_string()),
			"the length was known before any of it was read"
		);
		assert_eq!(asked[0].bytes, bytes.len() as u64, "every byte arrived");
		assert_eq!(asked[0].start, bytes[..4096], "in order, from the top");
	}

	/// **R12's other half**: a 401 mid-run is not this file's problem. With
	/// no keys to renew from, it comes back as a refusal about the *session*
	/// — the one answer a caller must stop a run for — and never as a
	/// per-file `Refused` that would keep carrying files across for nothing.
	#[tokio::test]
	async fn a_401_is_the_session_not_the_file() {
		let dir = TmpDir::new("client_media", "401");
		let path = a_photo(&dir, "a.jpg", b"x");
		let (cfg, asked) = door(vec![(401, "your session ran out")]);
		let mut auth = Auth::new("tok", None);
		let nope = post_file(&cfg, &mut auth, None, &a_jpg(&path), &quick())
			.await
			.expect_err("nobody is signed in");
		assert!(
			matches!(nope, Nope::SignedOut(_)),
			"a caller must be able to tell this from a file's own no: {nope:?}"
		);
		assert_eq!(nope.to_string(), "401: your session ran out");
		assert_eq!(
			asked.mlock().len(),
			1,
			"and it didn't climb the ladder for it: a 401 is an answer"
		);
	}

	/// The node's word for a session that simply ran out is a **403**, not a
	/// 401 — a token past its cliff resolves to nobody, and kurji's drop
	/// door answers nobody in its own words. Both of the tells count, and so
	/// does a token that says it has expired.
	#[tokio::test]
	async fn a_403_about_the_session_counts_too() {
		let dir = TmpDir::new("client_media", "403");
		let path = a_photo(&dir, "a.jpg", b"x");
		let good = token_for("anna", now_secs() + 30 * 24 * 3600);
		let ran_out = token_for("anna", now_secs().saturating_sub(3600));
		for (body, token) in [
			("Public isn't allowed to upload.", &good),
			("\"AuthError\"", &good),
			// Nothing in the answer names the session, but the token in hand
			// ran out last night: that is what the node is refusing
			("no", &ran_out),
		] {
			let (cfg, _) = door(vec![(403, body)]);
			let mut auth = Auth::new(token.clone(), None);
			let nope = post_file(&cfg, &mut auth, None, &a_jpg(&path), &quick())
				.await
				.expect_err("the session, not the file");
			assert!(matches!(nope, Nope::SignedOut(_)), "{body}: {nope:?}");
		}
		// …while a 403 about the file itself, under a token with life left,
		// is one receipt line and the run goes on
		let (cfg, _) = door(vec![(403, "that isn't an image")]);
		let mut auth = Auth::new(good, None);
		let nope = post_file(&cfg, &mut auth, None, &a_jpg(&path), &quick())
			.await
			.expect_err("this file's no");
		assert!(matches!(nope, Nope::Refused(_)), "{nope:?}");
	}

	/// A 5xx run is weather, not the session: the ladder waits it out, and
	/// what comes back ends the run without telling anyone they're signed
	/// out.
	#[tokio::test]
	async fn a_node_that_stopped_answering_is_weather() {
		let dir = TmpDir::new("client_media", "weather");
		let path = a_photo(&dir, "a.jpg", b"x");
		let (cfg, asked) = door(vec![(503, ""), (503, ""), (503, ""), (503, "")]);
		let mut auth = Auth::new("tok", None);
		let nope = post_file(&cfg, &mut auth, None, &a_jpg(&path), &quick())
			.await
			.expect_err("nobody answered");
		assert!(matches!(nope, Nope::Wire(_)), "{nope:?}");
		assert_eq!(asked.mlock().len(), 4, "it climbed the whole ladder first");
	}

	/// **A 408 keeps the photo.** The node gave up reading the request —
	/// a phone on a train, a big video, a proxy with a short fuse — which
	/// says nothing about the file and everything about the minute. It was
	/// weather to every other door in the core and a *refusal* here, so
	/// when the kurji dock moved onto `post_file` a slow upload started
	/// coming back as "the node won't have it" and the birth was dropped
	/// from the queue. A dropped photo is the one thing this design exists
	/// to prevent.
	#[tokio::test]
	async fn a_request_the_node_gave_up_reading_is_weather_not_a_refusal() {
		let dir = TmpDir::new("client_media", "408");
		let path = a_photo(&dir, "a.jpg", b"x");
		let (cfg, _) = door(vec![(408, "took too long")]);
		let mut auth = Auth::new("tok", None);
		let nope = post_file(&cfg, &mut auth, None, &a_jpg(&path), &quick())
			.await
			.expect_err("nobody took it");
		assert!(
			matches!(nope, Nope::Wire(_)),
			"a 408 must keep the photo queued, not throw it away: {nope:?}"
		);
		// …while the node's real no about this file still ends it, once
		let (cfg, asked) = door(vec![(413, "Body > 100 MB")]);
		let nope = post_file(&cfg, &mut auth, None, &a_jpg(&path), &quick())
			.await
			.expect_err("too big is too big");
		assert!(matches!(nope, Nope::Refused(_)), "{nope:?}");
		assert_eq!(asked.mlock().len(), 1, "and it asked once");
	}

	/// The renewal, end to end: the drop door says the session is done, the
	/// home door mints a fresh one for this device, and the *same file*
	/// crosses on the retry — one renewal per request, and the new token
	/// saved where the next verb will find it.
	#[tokio::test]
	async fn a_dead_session_is_renewed_at_the_door_and_the_file_still_crosses() {
		use crate::secret::TokenStore;
		let dir = TmpDir::new("client_media", "renew");
		let data = dir.join("data");
		std::fs::create_dir_all(&data).unwrap();
		let key = DeviceKey::open(data.join(conn::DEVICE_KEY_FILE)).unwrap();
		let store = crate::secret::FileToken::new(data.join(conn::TOKEN_FILE));
		let stale = token_for("anna", now_secs().saturating_sub(3600));
		store.set(&stale).unwrap();
		let fresh = token_for("anna", now_secs() + 30 * 24 * 3600);
		let path = a_photo(&dir, "a.jpg", b"x");

		// One door for both: the drop door refuses the stale session, the
		// home door hands out `fresh`, then the drop door takes the file
		let (cfg, asked) = refresh_and_drop(&key, &fresh);
		let mut auth = Auth::new(stale.clone(), Some(data.clone()));
		let record = post_file(&cfg, &mut auth, None, &a_jpg(&path), &quick())
			.await
			.expect("the fresh session took it");
		assert_eq!(record.id, "konud_gabov");
		assert_eq!(auth.renewals(), 1, "renewed once, not per attempt");
		assert_eq!(auth.token(), fresh, "and sends with the fresh one now");
		assert_eq!(
			store.get().as_deref(),
			Some(fresh.as_str()),
			"saved, so the next verb doesn't ask again"
		);
		let asked = asked.mlock();
		assert_eq!(asked.len(), 3, "refused, renewed, taken");
		assert_eq!(asked[0].header("cookie"), Some(&*format!("auth={stale}")));
		assert_eq!(asked[1].path(), "/auth/refresh");
		assert_eq!(asked[2].header("cookie"), Some(&*format!("auth={fresh}")));
		assert_eq!(asked[2].bytes, 1, "the file's bytes crossed once, and once");
	}

	/// A door that refuses the session *again* after a fresh one: the run
	/// stops. Renewing forever against a node that has made up its mind is
	/// exactly the flood R12 is about.
	#[tokio::test]
	async fn a_session_the_door_wont_take_even_fresh_ends_the_run() {
		use crate::secret::TokenStore;
		let dir = TmpDir::new("client_media", "renew_twice");
		let data = dir.join("data");
		std::fs::create_dir_all(&data).unwrap();
		let key = DeviceKey::open(data.join(conn::DEVICE_KEY_FILE)).unwrap();
		let store = crate::secret::FileToken::new(data.join(conn::TOKEN_FILE));
		let stale = token_for("anna", now_secs().saturating_sub(3600));
		store.set(&stale).unwrap();
		let path = a_photo(&dir, "a.jpg", b"x");
		let (cfg, asked) = refresh_and_drop_refusing(&key, &token_for("anna", 0));
		let mut auth = Auth::new(stale, Some(data));
		let nope = post_file(&cfg, &mut auth, None, &a_jpg(&path), &quick())
			.await
			.expect_err("the door means it");
		assert!(matches!(nope, Nope::SignedOut(_)), "{nope:?}");
		assert_eq!(auth.renewals(), 1);
		assert_eq!(
			asked.mlock().len(),
			3,
			"refused, renewed, refused — and stopped"
		);
	}

	/// The date patch: the verb is a PATCH, the endpoint carries the id, and
	/// the answer is the date the *record* ended up with, not the one asked
	/// for.
	#[tokio::test]
	async fn a_told_date_is_patched_onto_the_record() {
		let (cfg, asked) = door(vec![(200, r#"{"id":"konud_gabov","taken":{"ts":1700}}"#)]);
		let mut auth = Auth::new("tok", None);
		let landed = set_taken(&cfg, &mut auth, "konud_gabov", 1699, &quick())
			.await
			.expect("the date took");
		assert_eq!(landed, 1700, "the node's word for it, not ours");
		let asked = asked.mlock();
		assert_eq!(asked[0].method(), "PATCH");
		assert_eq!(asked[0].path(), "/kurji/konud_gabov");
		assert_eq!(asked[0].header("content-type"), Some("application/json"));
		assert_eq!(asked[0].start, br#"{"taken":{"ts":1699}}"#);
		// A record that came back without a date keeps the asked-for one
		let (cfg, _) = door(vec![(200, r#"{"id":"konud_gabov"}"#)]);
		assert_eq!(
			set_taken(&cfg, &mut auth, "konud_gabov", 1699, &quick())
				.await
				.unwrap(),
			1699
		);
	}

	// ── the doors these tests dial ─────────────────────────────────────────

	/// A node whose drop door refuses the first ask as nobody, whose home
	/// door then hands out `fresh`, and whose drop door takes the second.
	#[allow(clippy::type_complexity)]
	fn refresh_and_drop(key: &DeviceKey, fresh: &str) -> (Config, Arc<Mutex<Vec<Asked>>>) {
		let sealed = seal_to(key, fresh);
		door(vec![
			(403, "Public isn't allowed to upload."),
			(200, &sealed),
			(200, r#"{"id":"konud_gabov"}"#),
		])
	}

	/// …and one that refuses the fresh session too.
	#[allow(clippy::type_complexity)]
	fn refresh_and_drop_refusing(
		key: &DeviceKey,
		fresh: &str,
	) -> (Config, Arc<Mutex<Vec<Asked>>>) {
		let sealed = seal_to(key, fresh);
		door(vec![
			(403, "\"AuthError\""),
			(200, &sealed),
			(403, "\"AuthError\""),
		])
	}

	/// The home door's answer: a session sealed to this device, the way
	/// `conn::refresh` expects to read it.
	fn seal_to(key: &DeviceKey, token: &str) -> String {
		let envelope = crate::envelope::Envelope::seal(
			"kajad_dabab",
			key.public(),
			"token",
			token.as_bytes(),
			now_secs() + 300,
		)
		.expect("a device key to seal to");
		serde_json::to_string(&envelope).unwrap()
	}
}
