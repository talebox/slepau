//! **The release lane, over HTTP** — workstream E point 5: *"Android
//! installs the family's own signed APK from the node."*
//!
//! Four routes, all thin wrappers over one answer to *"what is the newest
//! release, and where are its bytes"*, and all **public tier** on purpose:
//!
//! | route | serves |
//! |---|---|
//! | `GET /release/latest` | the [`Release`] document, as JSON. How a phone discovers the current version: compare its own `versionName` against `release.version` |
//! | `GET,HEAD /release/apk` | the family's own signed APK |
//! | `GET,HEAD /release/artifact/{kind}/{target}` | the general form — a desktop bundle, or another arch's node binary |
//! | `GET,HEAD /release/arch/{file}` | the household's pacman repo: `talebox.db` and the package it names, by the exact filenames the head carries — `Server = https://<home>/release/arch` |
//! | `GET,HEAD /release/self` | the running executable, as *this box's build* |
//!
//! A phone with no app installed cannot hold a token, so gating these
//! would make the lane unusable for the one case it exists for. That is
//! safe because **the bytes are self-verifying by address**: a channel
//! head's [`Channel::artifact_bytes`] checks `blake3` of the sealed blob
//! against the address the root key signed, and the plaintext digest
//! against the head, before a byte leaves the process; a seed's
//! [`Seed::verify_files`] does the digest half at first use. What is
//! public here is what the family shipped on purpose, and nothing else —
//! there is no listing, no other dataset, and no key involved.
//!
//! **A node carries its own release.** A box downloaded from a Run page
//! has no pool, no channel and no `release.pub` on first boot, so its own
//! Run page had nothing to hand out. A build that was seeded
//! (`docs/talebox_release.md`, "The seed") carries the release's apps
//! inside its own file; this module reads that seed back out of
//! `current_exe` and serves it until a **real published head** takes
//! over. The seed's document is labelled [`Provenance::Seed`] in the JSON
//! and is refused as a channel head by `pool` — it is *the release this
//! build shipped with*, never a forged `stable`. A seed carries no `node`
//! row (a binary cannot contain its own final digest), so the running
//! build answers for itself: [`own_row`] names `/release/self`.
//!
//! These ride the front door ([`crate::web`]), beside `/version`, so they
//! are on the one port the binary answers for that isn't a slepau's —
//! reachable directly, no proxy in the way. `TALEBOX_WEB=0` turns the
//! door off and takes the release lane with it — a deployment that does
//! this is one where nginx does all the routing itself, and it needs one
//! location block pointing `/release/` at `TALEBOX_WEB_SOCKET`. See
//! `docs/talebox_release.md`.

// The two fallible functions below answer `Result<_, Response>` — axum's own
// answer type, the shape `IntoResponse` routes are written in. Boxing it for
// a size lint would respell their signatures for a memory hint.
#![allow(
	clippy::result_large_err,
	reason = "the Err half is axum's Response, the door's answer type — boxing it respells the routes"
)]

use std::{path::Path as FsPath, str::FromStr, sync::OnceLock};

use axum::{
	Json, Router,
	body::Body,
	extract::Path,
	http::{HeaderValue, Method, StatusCode, header},
	response::{IntoResponse, Response},
	routing::get,
};
use log::{info, warn};
use pool::{
	PoolError,
	release::{
		Artifact, Channel, Kind, Release, STABLE, host_target, root_public,
		seed::{self, Seed},
	},
};

use crate::update;

/// The target an APK is published under (`--artifact apk:android:<path>`,
/// `docs/talebox_release.md`), and so the one `/release/apk` asks for.
pub const ANDROID: &str = "android";

pub fn routes() -> Router {
	Router::new()
		.route("/release/latest", get(latest))
		.route("/release/apk", get(apk))
		.route("/release/artifact/{kind}/{target}", get(artifact))
		.route("/release/arch/{file}", get(arch))
		.route("/release/self", get(self_build))
}

/// The channel these routes read. `updates.channel`, defaulting to
/// `stable` — see [`update::channel`] for why the default differs from the
/// self-update loop's.
fn name() -> String { update::channel().unwrap_or_else(|| STABLE.into()) }

/// The channel this box follows — if it has a pool and a `release.pub` to
/// read one with. A box with neither is the seed's case, not an error:
/// `None` here just means "ask the build itself".
fn channel() -> Option<Channel<'static>> {
	let Some(pool) = common::init::pool() else {
		warn!("[talebox] No pool open; release routes answer from the carried seed.");
		return None;
	};
	let root = match root_public(FsPath::new(pool::K_RELEASE_PUB.as_str())) {
		Ok(root) => root,
		Err(err) => {
			warn!("[talebox] No release channel: {err}");
			return None;
		},
	};
	match Channel::open(pool, root, &name()) {
		Ok(channel) => Some(channel),
		Err(err) => {
			warn!("[talebox] No release channel: {err}");
			None
		},
	}
}

/// The seed this build carries, parsed out of the running file once.
///
/// `from_tail` reads the container, `verify_files` `blake3`s every carried
/// artifact — the check that lets a digest-checked byte leave without a
/// key. A truncated or damaged seed is a loud `None`, never a panic: a box
/// that can't hand out its apps is a box with a bad build, not one that
/// must stop answering.
fn carried() -> Option<&'static Seed> {
	static SEED: OnceLock<Option<Seed>> = OnceLock::new();
	SEED
		.get_or_init(|| {
			let exe = match std::env::current_exe() {
				Ok(exe) => exe,
				Err(err) => {
					warn!("[talebox] No seed check: current_exe: {err}");
					return None;
				},
			};
			let seed = match seed::from_tail(&exe) {
				Ok(Some(seed)) => seed,
				Ok(None) => return None,
				Err(err) => {
					warn!("[talebox] The seed in {exe:?} won't parse: {err}");
					return None;
				},
			};
			if let Err(err) = seed.verify_files() {
				warn!("[talebox] The seed in {exe:?} is damaged: {err}");
				return None;
			}
			let release = seed.release();
			info!(
				"[talebox] This build carries a seed: {} {} \u{2014} {} artifact(s), root {}.",
				release.channel,
				release.version,
				seed.files().len(),
				hex::encode(seed.root())
			);
			Some(seed)
		})
		.as_ref()
}

/// What one request reads: a published channel head, or the seed the build
/// carries. The channel wins whenever it has a believable head, so a real
/// publish takes over from the seed with no restart and no state.
enum Source {
	Channel {
		channel: Channel<'static>,
		release: Box<Release>,
	},
	Seed(&'static Seed),
}

/// Resolves the newest release this box can hand out, or the refusal that
/// says there is none — which is the only case that is genuinely "nothing
/// here".
fn source() -> Result<Source, Response> {
	let mut nothing = None;
	if let Some(channel) = channel() {
		match channel.latest() {
			Ok(Some(signed)) => {
				return Ok(Source::Channel {
					channel,
					release: Box::new(signed.release),
				});
			},
			// The channel exists and has never moved. A seed, if there is
			// one, still answers below.
			Ok(None) => {
				nothing = Some(format!("'{}' has never been published to", channel.name()));
			},
			// Unreadable — junk at the top, a document from the future. The
			// head is not the family's word, so the seeded build answers
			// and the reason goes to the log.
			Err(err) => {
				warn!("[talebox] '{}' won't read: {err}", channel.name());
				nothing = Some(err.to_string());
			},
		}
	}
	if let Some(seed) = carried() {
		return Ok(Source::Seed(seed));
	}
	Err(nothing_here(nothing.as_deref()))
}

impl Source {
	/// The document to serve. For the seed, the carried release plus a row
	/// for the running build — the one artifact a binary cannot carry.
	fn release(&self) -> Release {
		match self {
			Source::Channel { release, .. } => (**release).clone(),
			// A seed's document *is* the release the build carries; nothing is
			// added to it. A node row is the one thing it must not gain (see
			// `self_response`).
			Source::Seed(seed) => seed.release().clone(),
		}
	}

	/// One artifact's plaintext, verified on the way out.
	fn bytes(&self, artifact: &Artifact) -> Result<Vec<u8>, Response> {
		match self {
			Source::Channel { channel, .. } => match channel.artifact_bytes(artifact) {
				Ok(bytes) => Ok(bytes),
				// The head is here and names this file, but the blob hasn't
				// arrived — which is *not* the same as "no such artifact".
				// Said out loud until a real 307 to a holder is plumbed in
				// here (the door's `crate::web::plane` owns that decision,
				// and this module has no doc to read).
				Err(err @ PoolError::NotFound(_)) => {
					warn!("[talebox] {}: {err}", artifact.name);
					Err(refused(PoolError::NotFound(format!(
						"This box holds the '{}' head but not {}\u{2019}s bytes yet: \
						 {err}. Another box in the household may already have them.",
						channel.name(),
						artifact.name
					))))
				},
				Err(err) => {
					// The address didn't match, or the store won't read. Loud:
					// this is the node failing to hand out what it promised.
					warn!("[talebox] {}: {err}", artifact.name);
					Err(refused(err))
				},
			},
			Source::Seed(seed) => match seed_bytes(seed, artifact) {
				Ok(bytes) => Ok(bytes),
				Err(err) => {
					warn!("[talebox] {}: {err}", artifact.name);
					Err(refused(err))
				},
			},
		}
	}
}

/// The carried file for one artifact the seed's document names. The `node`
/// kind never reaches here: a seed's document has no node rows, and the
/// routes answer for the running build out of its own file instead.
fn seed_bytes(seed: &Seed, artifact: &Artifact) -> Result<Vec<u8>, PoolError> {
	let file = seed.find(artifact).ok_or_else(|| {
		PoolError::NotFound(format!(
			"{} ({}/{}) is not in the seed this build carries",
			artifact.name, artifact.kind, artifact.target
		))
	})?;
	Ok(seed.bytes_of(file).to_vec())
}

/// The running build, as much of it as a response needs.
///
/// **No `address`.** A seed's document carries no `node` row on purpose — a
/// binary cannot contain its own final digest — so the running build is not
/// a pool artifact at all: it is a file, and `blake3` of it is the check. A
/// pool address would mean sealing the whole binary on the request path
/// (seconds of `zstd` on a 150 MB file) to name a blob no pool holds.
struct SelfBuild {
	name: String,
	digest: [u8; 32],
}

/// This build's own file, hashed once. Read per response, never cached: the
/// bytes are 150 MB and a `HEAD` or an ETag comparison must not hold them.
fn self_row() -> Option<&'static SelfBuild> {
	static ROW: OnceLock<Option<SelfBuild>> = OnceLock::new();
	ROW
		.get_or_init(|| {
			let exe = std::env::current_exe().ok()?;
			let name = exe.file_name()?.to_str()?.to_owned();
			let bytes = std::fs::read(&exe).ok()?;
			Some(SelfBuild {
				name,
				// `Address::of` is `blake3` of what it is given
				digest: *pool::seal::Address::of(&bytes).as_bytes(),
			})
		})
		.as_ref()
}

/// The running executable, whole.
fn own_bytes() -> Result<Vec<u8>, PoolError> {
	let exe =
		std::env::current_exe().map_err(|e| PoolError::Io(format!("current_exe: {e}")))?;
	std::fs::read(&exe).map_err(|e| PoolError::Io(format!("{exe:?}: {e}")))
}

/// `GET /release/latest` — the document. It is what the root key signed
/// (or, for a seed, the root-signed release the build carries), so a client
/// that wants to can check the digests itself. `provenance` says which of
/// the two it is looking at: `"published"` or `"seed"`.
async fn latest() -> Response {
	match source() {
		Ok(source) => Json(source.release()).into_response(),
		Err(res) => res,
	}
}

/// `GET,HEAD /release/apk` — the phone's one URL.
async fn apk(method: Method) -> Response { one(&method, Kind::Apk, ANDROID) }

/// `GET,HEAD /release/artifact/{kind}/{target}`
async fn artifact(
	method: Method,
	Path((kind, target)): Path<(String, String)>,
) -> Response {
	match Kind::from_str(&kind) {
		Ok(kind) => one(&method, kind, &target),
		// `PoolError::Format`'s sentence names the kinds there are
		Err(err) => refused(err),
	}
}

/// `GET,HEAD /release/self` — the box's own build. It is what makes a seed
/// recursive: a seeded box can hand out a node binary for the next box
/// without ever having published one.
async fn self_build(method: Method) -> Response { self_response(&method) }

/// The running build, as a download. Shared by `/release/self` and by the
/// `node` arm of `/release/artifact/…` on a seeded box — the one artifact a
/// seed's document deliberately leaves out.
fn self_response(method: &Method) -> Response {
	let Some(row) = self_row() else {
		return refused(PoolError::Io(
			"This build can't read its own file, so it can't hand itself out.".into(),
		));
	};
	match own_bytes() {
		Ok(bytes) => file_response(
			method,
			&Kind::Node,
			&row.name,
			&row.digest,
			crate::VERSION,
			bytes,
		),
		Err(err) => {
			warn!("[talebox] the running build: {err}");
			refused(err)
		},
	}
}

/// `GET,HEAD /release/arch/{file}` — the household's pacman repo, straight
/// from the channel head (or the seed). pacman asks for `talebox.db` and
/// then for the package filename the db names; both were published by
/// `release publish --desktop` and both are matched by the exact name the
/// head carries, so there is no listing and no path to traverse. Anything
/// ending in `.sig` 404s: this repo is unsigned on purpose, which is why
/// the stanza a member pastes says `SigLevel = Never` — a stanza without
/// that line inherits Arch's `Required` and breaks every upgrade over a
/// signature that was never published. The trust story is the box's TLS
/// plus the root-signed head (docs/talebox_release.md).
async fn arch(method: Method, Path(file): Path<String>) -> Response {
	let source = match source() {
		Ok(v) => v,
		Err(res) => return res,
	};
	let release = source.release();
	let Some(artifact) = repo_file(&release, &file) else {
		return refused(PoolError::Refused(format!(
			"{} {} carries no repo file named {file}; it ships {}",
			release.channel,
			release.version,
			shipped(&release)
		)));
	};
	let bytes = match source.bytes(artifact) {
		Ok(v) => v,
		Err(res) => return res,
	};
	file_response(
		&method,
		&artifact.kind,
		&artifact.name,
		&artifact.digest,
		&release.version,
		bytes,
	)
}

/// The artifact a pacman filename means: the repo metadata rides as
/// [`Kind::Arch`], the package itself as [`Kind::Desktop`] (it is the
/// desktop bundle), and both answer here by exact name.
fn repo_file<'a>(release: &'a Release, file: &str) -> Option<&'a Artifact> {
	release
		.artifacts
		.iter()
		.find(|a| matches!(a.kind, Kind::Arch | Kind::Desktop) && a.name == file)
}

fn one(method: &Method, kind: Kind, target: &str) -> Response {
	let source = match source() {
		Ok(v) => v,
		Err(res) => return res,
	};
	// The running build is the one artifact a seed's document cannot carry
	// (a binary cannot contain its own final digest), so on a seeded box the
	// node route answers for it out of the running file. A published head
	// has its own node row and is served from the pool below.
	if matches!(source, Source::Seed(_)) && kind == Kind::Node && target == host_target() {
		return self_response(method);
	}
	let release = source.release();
	let Some(artifact) = release.pick(&kind, target) else {
		return refused(PoolError::Refused(format!(
			"{} {} carries no {kind} artifact for {target}; it ships {}",
			release.channel,
			release.version,
			shipped(&release)
		)));
	};
	let bytes = match source.bytes(artifact) {
		Ok(v) => v,
		Err(res) => return res,
	};
	file_response(
		method,
		&artifact.kind,
		&artifact.name,
		&artifact.digest,
		&release.version,
		bytes,
	)
}

fn file_response(
	method: &Method,
	kind: &Kind,
	name: &str,
	digest: &[u8; 32],
	version: &str,
	bytes: Vec<u8>,
) -> Response {
	let len = bytes.len();
	// HEAD is "do I already have this?" — the same headers, no body, so a
	// phone on a metered connection can compare the ETag for free. hyper
	// drops the body for a HEAD response anyway; doing it here keeps the
	// router honest when it is called directly.
	let is_head = method == Method::HEAD;
	let mut res = Response::new(if is_head {
		Body::empty()
	} else {
		Body::from(bytes)
	});
	let headers = res.headers_mut();
	headers.insert(
		header::CONTENT_TYPE,
		HeaderValue::from_static(kind.content_type()),
	);
	headers.insert(header::CONTENT_LENGTH, HeaderValue::from(len));
	if let Ok(v) = HeaderValue::from_str(&format!(
		"attachment; filename=\"{}\"",
		filename(kind, name, version)
	)) {
		headers.insert(header::CONTENT_DISPOSITION, v);
	}
	// The plaintext digest the head carries — what `b3sum` prints, so a
	// human can check a download against `GET /release/latest`
	if let Ok(v) = HeaderValue::from_str(&format!("\"{}\"", hex::encode(digest))) {
		headers.insert(header::ETAG, v);
	}
	res
}

/// What the file is called on the way out. An APK is named for the version
/// it is, because that is what a phone's downloads folder ends up holding;
/// everything else keeps the name it was published under.
fn filename(kind: &Kind, name: &str, version: &str) -> String {
	let name = match kind {
		Kind::Apk => format!("talebox-{version}.apk"),
		_ => name.to_owned(),
	};
	// A header value the publisher named, so it is spelled out rather than
	// trusted: no quotes, no newlines, no path separators
	let safe: String = name
		.chars()
		.map(|c| match c {
			'a'..='z' | 'A'..='Z' | '0'..='9' | '.' | '_' | '-' | '+' => c,
			_ => '_',
		})
		.collect();
	if safe.is_empty() {
		"talebox".into()
	} else {
		safe
	}
}

/// `node/x86_64-unknown-linux-gnu, apk/android` — so a 404 says what the
/// release *does* have, which is the only useful thing a 404 can say here.
fn shipped(release: &Release) -> String {
	if release.artifacts.is_empty() {
		return "nothing".into();
	}
	release
		.artifacts
		.iter()
		.map(|a| format!("{}/{}", a.kind, a.target))
		.collect::<Vec<_>>()
		.join(", ")
}

/// A refusal a human can read, at the status it deserves.
///
/// "Nothing here" is a 404 — an unpublished channel, a node with no
/// `release.pub`, a kind or target nobody built. Anything else is this
/// node failing, not the request being wrong.
fn refused(err: PoolError) -> Response {
	let status = match err {
		PoolError::NotFound(_) | PoolError::Refused(_) | PoolError::Format(_) => {
			StatusCode::NOT_FOUND
		},
		_ => StatusCode::INTERNAL_SERVER_ERROR,
	};
	sentence(status, &err.to_string())
}

/// The one 404 that is neither a miss nor a breakage: this box has no
/// release at all, and the useful thing to hand a phone is where to look.
/// `why` is the channel's own reason, when there was a channel to ask.
fn nothing_here(why: Option<&str>) -> Response {
	let lead = why.unwrap_or("This box has no release to hand out");
	sentence(
		StatusCode::NOT_FOUND,
		&format!(
			"{lead}. Nothing is published or built in here yet \u{2014} open \
			 /web/talebox/run.html (the Run page) to see what this box can do."
		),
	)
}

fn sentence(status: StatusCode, text: &str) -> Response {
	(
		status,
		[(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
		format!("{text}\n"),
	)
		.into_response()
}

#[cfg(test)]
mod tests {
	use pool::seal::Address;

	use super::*;

	fn artifact(kind: Kind, name: &str) -> Artifact {
		let mode = kind.mode();
		Artifact {
			kind,
			target: ANDROID.into(),
			name: name.into(),
			address: Address::of(b"whatever"),
			bytes: 8,
			digest: [7u8; 32],
			mode,
		}
	}

	fn release() -> Release {
		Release {
			format: 1,
			channel: "stable".into(),
			seq: 1,
			version: "1.0.0".into(),
			pool_format: 1,
			built_secs: 0,
			artifacts: vec![artifact(Kind::Apk, "talebox.apk")],
			rollback: false,
			gate: None,
			notes: String::new(),
			provenance: pool::release::Provenance::Published,
		}
	}

	#[test]
	fn an_apk_is_named_for_the_version_it_is() {
		// What lands in a phone's downloads folder, twice, is two files
		assert_eq!(
			filename(&Kind::Apk, "app-release.apk", "0.4.2"),
			"talebox-0.4.2.apk"
		);
		// Everything else keeps the name the publisher gave it
		assert_eq!(filename(&Kind::Node, "talebox", "0.4.2"), "talebox");
	}

	#[test]
	fn a_publishers_filename_cannot_write_a_header_of_its_own() {
		assert_eq!(
			filename(&Kind::Node, "../../etc/passwd\"; x=\"y", "1.0.0"),
			".._.._etc_passwd___x__y"
		);
		assert_eq!(filename(&Kind::Node, "", "1.0.0"), "talebox");
	}

	#[test]
	fn a_pacman_filename_means_the_db_or_the_package_and_nothing_else() {
		let db = Artifact {
			target: "x86_64".into(),
			..artifact(Kind::Arch, "talebox.db")
		};
		let pkg = Artifact {
			target: "x86_64-unknown-linux-gnu".into(),
			..artifact(Kind::Desktop, "talebox-app-1.0.0-1-x86_64.pkg.tar.zst")
		};
		let release = Release {
			artifacts: vec![
				artifact(Kind::Apk, "talebox.apk"),
				artifact(Kind::Node, "talebox"),
				db,
				pkg,
			],
			..release()
		};
		// The two files pacman asks for, by the exact names the head carries
		assert_eq!(repo_file(&release, "talebox.db").unwrap().kind, Kind::Arch);
		assert_eq!(
			repo_file(&release, "talebox-app-1.0.0-1-x86_64.pkg.tar.zst")
				.unwrap()
				.kind,
			Kind::Desktop
		);
		// A node binary is not the repo's to hand out, even by its real name…
		assert!(repo_file(&release, "talebox").is_none());
		// …and a signature is a miss for both files, because this repo has
		// none: the stanza says `SigLevel = Never` so pacman never asks
		assert!(repo_file(&release, "talebox.db.sig").is_none());
		assert!(repo_file(&release, "talebox-app-1.0.0-1-x86_64.pkg.tar.zst.sig").is_none());
	}

	#[test]
	fn a_404_says_what_the_release_does_have() {
		let release = release();
		assert_eq!(shipped(&release), "apk/android");
		assert_eq!(
			shipped(&Release {
				artifacts: vec![],
				..release
			}),
			"nothing"
		);
	}

	#[test]
	fn nothing_here_is_a_404_and_a_broken_node_is_not() {
		assert_eq!(
			refused(PoolError::Refused("never published".into())).status(),
			StatusCode::NOT_FOUND
		);
		// The bad `{kind}` segment: `Kind::from_str`'s own sentence
		assert_eq!(
			refused(Kind::from_str("nope").unwrap_err()).status(),
			StatusCode::NOT_FOUND
		);
		assert_eq!(
			refused(PoolError::Corrupt("babab".into())).status(),
			StatusCode::INTERNAL_SERVER_ERROR
		);
	}

	#[test]
	fn an_empty_box_points_at_the_page_instead_of_bare_prose() {
		let res = nothing_here(Some("'stable' has never been published to"));
		assert_eq!(res.status(), StatusCode::NOT_FOUND);
		// The channel's own reason survives, and what to do about it is here
		assert_eq!(
			res.headers()[header::CONTENT_TYPE],
			"text/plain; charset=utf-8"
		);
	}
}
