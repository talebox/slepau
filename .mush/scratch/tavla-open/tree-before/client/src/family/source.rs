//! **Where a record can be asked for.** The boot ladder's first rung: the
//! client holds a root key and no address, so it asks the world for the
//! record that key signs.
//!
//! [`RecordSource::record`] is the one seam. Implementations:
//!
//! - [`Directory`] — `GET <base>/f/<hex root>` over the compiled default
//!   list, overridable through `TALEBOX_DIRECTORY` exactly as a DNS
//!   resolver is (`docs/family_client.md`, "Boot, key first"). The same
//!   struct also answers `cards` — `GET <base>/f/<hex root>/at`, the
//!   directory's held reach cards — which is not part of the
//!   [`RecordSource`] seam but the dialer's dead-seed repair reads it.
//! - [`File`] — a record handed around as a file: `fed/doc.json`'s own
//!   JSON. Pure; no wire.
//! - [`AtBase`] — a box that just answered, asked for its own root
//!   (`docs/family_directory.md`'s W1: every box answers `/f/<its own
//!   root>`). The first-contact repair's road.
//!
//! A source hands over **bytes, never trust**: the ladder verifies and
//! fences every answer ([`crate::family::fence`]) before anything is
//! adopted. That is why [`record`](RecordSource::record) may return a
//! record for the wrong family and the caller refuses it by name.
//!
//! # The wire seam
//!
//! `client` has no HTTP dependency — it builds for Android, and TLS lives
//! with the connection (`conn`). So the shipped fetcher, [`Plain`], speaks
//! blocking `std` HTTP/1.1 for `http://` bases (a LAN directory, a loopback
//! stub, a box behind plain http) and refuses `https://` by name. F3 injects
//! a TLS-capable [`Fetch`] from `conn` through [`Directory::with_fetch`] /
//! [`AtBase::with_fetch`] — one trait, so the source's URL building and
//! answer parsing stay in this file and can't drift from the TLS half.

use std::{
	fs,
	io::{self, Read, Write},
	net::{SocketAddr, TcpStream, ToSocketAddrs},
	path::PathBuf,
	sync::Arc,
	time::Duration,
};

use log::debug;

use crate::{reach::SignedReach, record::SignedRecord};

/// The directory the project runs, asked when the app has no override.
/// `TALEBOX_DIRECTORY` replaces the list; `0`/`off`/empty means "ask no
/// directory", the same convention the server-side `TALEBOX_DIRECTORY=0`
/// uses.
pub const DEFAULT_DIRECTORIES: &[&str] = &["https://talebox.dev"];

/// One GET's whole budget: connect, write, read. The ladder runs on boot and
/// on first contact, never in a hot loop.
const FETCH_TIMEOUT: Duration = Duration::from_secs(10);

/// The most answer the ladder will read. Records fit the 4 KiB wire when
/// they're signed (`common::wire::WIRE_MAX_BYTES`); the envelope's hex
/// doubles the signature and key, so this leaves generous room and still
/// refuses a directory that answers a disk.
const ANSWER_MAX: usize = 64 * 1024;

/// One source of placement records.
pub trait RecordSource: Send + Sync {
	/// The signed record this source holds for `root`, or why it doesn't.
	/// No verification happens here: the ladder proves every answer.
	fn record(&self, root: &[u8; 32]) -> Result<SignedRecord, SourceError>;

	/// A short name for logs and for marking a stale source *behind* in
	/// [`crate::family::Boot`]'s report — e.g. `directory https://…`.
	fn label(&self) -> String;
}

/// A directory's bases, from its `TALEBOX_DIRECTORY` value: `None` is the
/// compiled default, an off value is an empty list, anything else is a
/// comma-separated list.
pub fn bases_from(configured: Option<&str>) -> Vec<String> {
	match configured {
		None => DEFAULT_DIRECTORIES.iter().map(|b| b.to_string()).collect(),
		Some(value) if is_off(value) => Vec::new(),
		Some(value) => value
			.split(',')
			.map(str::trim)
			.filter(|base| !base.is_empty())
			.map(str::to_string)
			.collect(),
	}
}

fn is_off(value: &str) -> bool {
	matches!(
		value.trim().to_ascii_lowercase().as_str(),
		"" | "0" | "off" | "false" | "no"
	)
}

/// A list of directory bases, asked in order until one answers.
pub struct Directory {
	pub bases: Vec<String>,
	fetch: Arc<dyn Fetch>,
}

impl Directory {
	pub fn new(bases: Vec<String>) -> Self {
		Self {
			bases,
			fetch: Arc::new(Plain),
		}
	}

	/// The same, with the wire half's fetcher (TLS, deadlines) injected.
	pub fn with_fetch(bases: Vec<String>, fetch: Arc<dyn Fetch>) -> Self {
		Self { bases, fetch }
	}

	/// The compiled default list, or `TALEBOX_DIRECTORY`'s value.
	pub fn from_env() -> Self {
		let configured = std::env::var("TALEBOX_DIRECTORY").ok();
		Self::new(bases_from(configured.as_deref()))
	}

	/// **The family's reach cards, from the first base that answers.**
	/// `GET <base>/f/<hex root>/at` — the directory's other half, the road
	/// back for a box whose beacons were never heard. A base that is down,
	/// doesn't hold the family (`404`) or answers something that isn't a list
	/// is a debug line and the next base; no answer at all is an empty list,
	/// never an error, because a card is a repair and boot must not wait on
	/// one. Every card is **bytes, never trust**: the caller verifies and
	/// gates each against the record.
	pub fn cards(&self, root: &[u8; 32]) -> Vec<SignedReach> {
		for base in &self.bases {
			match get_cards(self.fetch.as_ref(), base, root) {
				Ok(cards) => return cards,
				Err(err) => debug!(
					"Directory {base} didn't answer cards for {}: {err}",
					hex::encode(root)
				),
			}
		}
		Vec::new()
	}
}

impl RecordSource for Directory {
	fn record(&self, root: &[u8; 32]) -> Result<SignedRecord, SourceError> {
		let mut last = SourceError::NoBase;
		for base in &self.bases {
			match get_record(self.fetch.as_ref(), base, root) {
				Ok(signed) => return Ok(signed),
				Err(err) => {
					debug!(
						"Directory {base} didn't answer for {}: {err}",
						hex::encode(root)
					);
					last = err;
				},
			}
		}
		Err(last)
	}

	fn label(&self) -> String {
		if self.bases.is_empty() {
			return "directory (none)".to_string();
		}
		format!("directory {}", self.bases.join(", "))
	}
}

/// The box that just answered, asked for its own record — the connect
/// prologue's repair road (`GET <base>/f/<hex root>`; W1 answers it from the
/// record in force).
pub struct AtBase {
	pub base: String,
	fetch: Arc<dyn Fetch>,
}

impl AtBase {
	pub fn new(base: impl Into<String>) -> Self {
		Self {
			base: base.into(),
			fetch: Arc::new(Plain),
		}
	}

	pub fn with_fetch(base: impl Into<String>, fetch: Arc<dyn Fetch>) -> Self {
		Self {
			base: base.into(),
			fetch,
		}
	}
}

impl RecordSource for AtBase {
	fn record(&self, root: &[u8; 32]) -> Result<SignedRecord, SourceError> {
		get_record(self.fetch.as_ref(), &self.base, root)
	}

	fn label(&self) -> String { format!("box {}", self.base) }
}

/// A record handed around as a file: the `{doc, root, sig}` JSON
/// `fed/doc.json` carries.
pub struct File {
	pub path: PathBuf,
}

impl File {
	pub fn new(path: impl Into<PathBuf>) -> Self { Self { path: path.into() } }
}

impl RecordSource for File {
	fn record(&self, _root: &[u8; 32]) -> Result<SignedRecord, SourceError> {
		let text = fs::read_to_string(&self.path).map_err(|err| SourceError::File {
			path: self.path.clone(),
			err,
		})?;
		serde_json::from_str(&text).map_err(|err| SourceError::Json {
			at: self.path.display().to_string(),
			err,
		})
	}

	fn label(&self) -> String { format!("file {}", self.path.display()) }
}

fn get_record(
	fetch: &dyn Fetch,
	base: &str,
	root: &[u8; 32],
) -> Result<SignedRecord, SourceError> {
	let url = format!("{}/f/{}", base.trim_end_matches('/'), hex::encode(root));
	let answer = fetch.get(&url)?;
	if answer.status != 200 {
		return Err(SourceError::Status {
			base: base.to_string(),
			status: answer.status,
		});
	}
	serde_json::from_str(&answer.body).map_err(|err| SourceError::Json { at: url, err })
}

/// `GET <base>/f/<hex root>/at` → the cards the directory holds. A `200`
/// body is a JSON array (a family it knows with no cards answers `[]`);
/// anything else is a [`SourceError`], so [`Directory::cards`] steps to the
/// next base.
fn get_cards(
	fetch: &dyn Fetch,
	base: &str,
	root: &[u8; 32],
) -> Result<Vec<SignedReach>, SourceError> {
	let url = format!("{}/f/{}/at", base.trim_end_matches('/'), hex::encode(root));
	let answer = fetch.get(&url)?;
	if answer.status != 200 {
		return Err(SourceError::Status {
			base: base.to_string(),
			status: answer.status,
		});
	}
	serde_json::from_str(&answer.body).map_err(|err| SourceError::Json { at: url, err })
}

/// One HTTP answer, as the source needs it: the status decides whether the
/// body is a record at all.
#[derive(Clone, Debug)]
pub struct HttpAnswer {
	pub status: u16,
	pub body: String,
}

/// How a source speaks to a base. The shipped [`Plain`] covers `http://`;
/// the wire half (`conn`) injects a TLS-capable one through
/// [`Directory::with_fetch`], so the source stays one spelling even when the
/// base is `https://`.
pub trait Fetch: Send + Sync {
	fn get(&self, url: &str) -> Result<HttpAnswer, SourceError>;
}

/// The shipped fetcher: blocking, `std`-only HTTP/1.1 with
/// `connection: close`, for `http://` bases. `https://` is refused by name —
/// the plain fetcher never dials a TLS port in the clear, and F3's injected
/// fetcher owns that road.
pub struct Plain;

impl Fetch for Plain {
	fn get(&self, url: &str) -> Result<HttpAnswer, SourceError> {
		let (host, port, path) = split_url(url)?;
		let addr = resolve(&host, port, url)?;
		let mut stream = TcpStream::connect_timeout(&addr, FETCH_TIMEOUT)
			.map_err(|err| transport(url, err))?;
		stream.set_read_timeout(Some(FETCH_TIMEOUT)).ok();
		stream.set_write_timeout(Some(FETCH_TIMEOUT)).ok();
		// `Host` and `accept` are the whole request; a record is public.
		let request = format!(
			"GET {path} HTTP/1.1\r\nhost: {host}:{port}\r\naccept: application/json\r\n\
			 connection: close\r\n\r\n"
		);
		stream
			.write_all(request.as_bytes())
			.map_err(|err| transport(url, err))?;
		let raw = read_answer(&mut stream, url)?;
		parse_answer(&raw, url)
	}
}

/// `http://host[:port]/path` → its three pieces. `https://` is [`Plain`]'s
/// documented refusal, not a transport error.
fn split_url(url: &str) -> Result<(String, u16, String), SourceError> {
	let Some(rest) = url.strip_prefix("http://") else {
		if url.starts_with("https://") {
			return Err(SourceError::NeedsTls {
				base: origin_of(url),
			});
		}
		return Err(SourceError::Transport {
			base: url.to_string(),
			detail: "not an http:// URL".to_string(),
		});
	};
	let (authority, path) = match rest.split_once('/') {
		Some((authority, path)) => (authority, format!("/{path}")),
		None => (rest, "/".to_string()),
	};
	let (host, port) = split_authority(authority, url)?;
	Ok((host, port, path))
}

fn split_authority(authority: &str, url: &str) -> Result<(String, u16), SourceError> {
	if authority.is_empty() {
		return Err(SourceError::Transport {
			base: url.to_string(),
			detail: "no host in the URL".to_string(),
		});
	}
	// [v6]:port — brackets stay in the URL, not in the address.
	if let Some(rest) = authority.strip_prefix('[') {
		let (host, tail) = rest.split_once(']').ok_or_else(|| SourceError::Transport {
			base: url.to_string(),
			detail: "an unclosed [ in the host".to_string(),
		})?;
		return match tail {
			"" => Ok((host.to_string(), 80)),
			_ => match tail.strip_prefix(':').and_then(|p| p.parse().ok()) {
				Some(port) => Ok((host.to_string(), port)),
				None => Err(SourceError::Transport {
					base: url.to_string(),
					detail: format!("'{tail}' isn't a port"),
				}),
			},
		};
	}
	// A colon must carry a numeric port, or it isn't one.
	match authority.rsplit_once(':') {
		Some((host, port)) if !host.is_empty() => match port.parse() {
			Ok(port) => Ok((host.to_string(), port)),
			Err(_) => Err(SourceError::Transport {
				base: url.to_string(),
				detail: format!("'{port}' isn't a port"),
			}),
		},
		_ => Ok((authority.to_string(), 80)),
	}
}

fn resolve(host: &str, port: u16, url: &str) -> Result<SocketAddr, SourceError> {
	let mut addrs = (host, port)
		.to_socket_addrs()
		.map_err(|err| transport(url, format!("{host} doesn't resolve: {err}")))?;
	addrs
		.next()
		.ok_or_else(|| transport(url, format!("{host} resolves to no address")))
}

fn read_answer(stream: &mut TcpStream, url: &str) -> Result<Vec<u8>, SourceError> {
	let mut raw = Vec::new();
	let mut buf = [0u8; 8192];
	loop {
		let n = stream.read(&mut buf).map_err(|err| transport(url, err))?;
		if n == 0 {
			break;
		}
		raw.extend_from_slice(&buf[..n]);
		if raw.len() > ANSWER_MAX {
			return Err(transport(
				url,
				format!("the answer is over {ANSWER_MAX} bytes"),
			));
		}
	}
	Ok(raw)
}

fn parse_answer(raw: &[u8], url: &str) -> Result<HttpAnswer, SourceError> {
	let split = raw
		.windows(4)
		.position(|window| window == b"\r\n\r\n")
		.ok_or_else(|| transport(url, "no HTTP head in the answer"))?;
	let head = std::str::from_utf8(&raw[..split])
		.map_err(|_| transport(url, "the HTTP head isn't text"))?;
	let status = head
		.lines()
		.next()
		.and_then(|line| line.split_whitespace().nth(1))
		.and_then(|code| code.parse::<u16>().ok())
		.ok_or_else(|| transport(url, "the status line doesn't read"))?;
	let body = String::from_utf8(raw[split + 4..].to_vec())
		.map_err(|_| transport(url, "the answer isn't UTF-8"))?;
	Ok(HttpAnswer { status, body })
}

fn transport(base: &str, err: impl std::fmt::Display) -> SourceError {
	SourceError::Transport {
		base: base.to_string(),
		detail: err.to_string(),
	}
}

/// `http://host:port/path` → `http://host:port`, for an error that names the
/// base and not the whole request.
fn origin_of(url: &str) -> String {
	match url.find("://").and_then(|at| {
		let rest = &url[at + 3..];
		rest
			.find('/')
			.map(|slash| url[..at + 3 + slash].to_string())
	}) {
		Some(origin) => origin,
		None => url.to_string(),
	}
}

/// Why a source couldn't answer. Kinds, because the caller decides whether a
/// failure is a log line or a refusal on screen; the `Display` is what a
/// person reads.
#[derive(Debug)]
pub enum SourceError {
	/// No base was configured to ask at all.
	NoBase,
	/// The base is `https://` and TLS lives in the wire half (`conn`).
	NeedsTls { base: String },
	/// The base couldn't be reached or didn't answer HTTP.
	Transport { base: String, detail: String },
	/// The base answered with something other than 200.
	Status { base: String, status: u16 },
	/// The answer wasn't the `{doc, root, sig}` JSON.
	Json { at: String, err: serde_json::Error },
	/// A record file couldn't be read.
	File { path: PathBuf, err: io::Error },
}

impl std::fmt::Display for SourceError {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		match self {
			Self::NoBase => write!(f, "There's no directory to ask for this family's record."),
			Self::NeedsTls { base } => write!(
				f,
				"{base} needs a secure connection, and this build's plain fetcher only \
				 speaks http://."
			),
			Self::Transport { base, detail } => write!(f, "Couldn't reach {base}: {detail}."),
			Self::Status { base, status } => {
				write!(f, "{base} answered {status} instead of a record.")
			},
			Self::Json { at, err } => write!(f, "The answer from {at} wasn't a record: {err}."),
			Self::File { path, err } => {
				write!(
					f,
					"Couldn't read the record file {}: {err}.",
					path.display()
				)
			},
		}
	}
}
