//! **The release lane, over HTTP** — workstream E point 5: *"Android
//! installs the family's own signed APK from the node."*
//!
//! Three routes, all thin wrappers over `pool::release::Channel`, and all
//! **public tier** on purpose:
//!
//! | route | serves |
//! |---|---|
//! | `GET /release/latest` | the [`Release`] document, as JSON. How a phone discovers the current version: compare its own `versionName` against `release.version` |
//! | `GET,HEAD /release/apk` | the family's own signed APK |
//! | `GET,HEAD /release/artifact/{kind}/{target}` | the general form — a desktop bundle, or another arch's node binary |
//! | `GET,HEAD /release/arch/{file}` | the household's pacman repo: `talebox.db` and the package it names, by the exact filenames the head carries — `Server = https://<home>/release/arch` |
//!
//! A phone with no app installed cannot hold a token, so gating these
//! would make the lane unusable for the one case it exists for. That is
//! safe because **the bytes are self-verifying by address**:
//! [`Channel::artifact_bytes`] checks `blake3` of the sealed blob against
//! the address the root key signed, and the plaintext digest against the
//! head, before a byte leaves the process. What is public here is a build
//! the family published on purpose, and nothing else — there is no
//! listing, no other dataset, and no key involved.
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

use std::{path::Path as FsPath, str::FromStr};

use axum::{
	Json, Router,
	body::Body,
	extract::Path,
	http::{HeaderValue, Method, StatusCode, header},
	response::{IntoResponse, Response},
	routing::get,
};
use log::warn;
use pool::{
	PoolError,
	release::{Artifact, Channel, Kind, Release, STABLE, root_public},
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
}

/// The channel these routes read. `updates.channel`, defaulting to
/// `stable` — see [`update::channel`] for why the default differs from the
/// self-update loop's.
fn name() -> String { update::channel().unwrap_or_else(|| STABLE.into()) }

/// This node's channel, or the response saying why it hasn't got one.
fn channel() -> Result<Channel<'static>, Response> {
	let Some(pool) = common::init::pool() else {
		return Err(sentence(
			StatusCode::SERVICE_UNAVAILABLE,
			"This node has no pool open, so it has no releases to hand out.",
		));
	};
	let root = root_public(FsPath::new(pool::K_RELEASE_PUB.as_str())).map_err(refused)?;
	Channel::open(pool, root, &name()).map_err(refused)
}

/// What the channel points at now.
fn head(channel: &Channel) -> Result<Release, Response> {
	match channel.latest() {
		Ok(Some(signed)) => Ok(signed.release),
		Ok(None) => Err(refused(PoolError::Refused(format!(
			"'{}' has never been published to",
			channel.name()
		)))),
		Err(err) => Err(refused(err)),
	}
}

/// `GET /release/latest` — the document, verbatim. It is what the root key
/// signed, so a client that wants to can check the digests itself.
async fn latest() -> Response {
	let channel = match channel() {
		Ok(v) => v,
		Err(res) => return res,
	};
	match head(&channel) {
		Ok(release) => Json(release).into_response(),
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

/// `GET,HEAD /release/arch/{file}` — the household's pacman repo, straight
/// from the channel head. pacman asks for `talebox.db` and then for the
/// package filename the db names; both were published by `release publish
/// --desktop` and both are matched by the exact name the head carries, so
/// there is no listing and no path to traverse. Anything ending in `.sig`
/// 404s: this repo is unsigned on purpose, which is why the stanza a member
/// pastes says `SigLevel = Never` — a stanza without that line inherits
/// Arch's `Required` and breaks every upgrade over a signature that was
/// never published. The trust story is the box's TLS plus the root-signed
/// head (docs/talebox_release.md).
async fn arch(method: Method, Path(file): Path<String>) -> Response {
	let channel = match channel() {
		Ok(v) => v,
		Err(res) => return res,
	};
	let release = match head(&channel) {
		Ok(v) => v,
		Err(res) => return res,
	};
	let Some(artifact) = repo_file(&release, &file) else {
		return refused(PoolError::Refused(format!(
			"{} {} carries no repo file named {file}; it ships {}",
			channel.name(),
			release.version,
			shipped(&release)
		)));
	};
	let bytes = match channel.artifact_bytes(artifact) {
		Ok(v) => v,
		Err(err) => {
			warn!("[talebox] {} {}: {err}", channel.name(), artifact.name);
			return refused(err);
		},
	};
	file_response(&method, artifact, &release.version, bytes)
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
	let channel = match channel() {
		Ok(v) => v,
		Err(res) => return res,
	};
	let release = match head(&channel) {
		Ok(v) => v,
		Err(res) => return res,
	};
	let Some(artifact) = release.pick(&kind, target) else {
		return refused(PoolError::Refused(format!(
			"{} {} carries no {kind} artifact for {target}; it ships {}",
			channel.name(),
			release.version,
			shipped(&release)
		)));
	};
	let bytes = match channel.artifact_bytes(artifact) {
		Ok(v) => v,
		Err(err) => {
			// The address didn't match, or the blob is gone. Loud: this is
			// the node failing to hand out what its own head promises.
			warn!("[talebox] {} {}: {err}", channel.name(), artifact.name);
			return refused(err);
		},
	};
	file_response(method, artifact, &release.version, bytes)
}

fn file_response(
	method: &Method,
	artifact: &Artifact,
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
		HeaderValue::from_static(artifact.kind.content_type()),
	);
	headers.insert(header::CONTENT_LENGTH, HeaderValue::from(len));
	if let Ok(v) = HeaderValue::from_str(&format!(
		"attachment; filename=\"{}\"",
		filename(artifact, version)
	)) {
		headers.insert(header::CONTENT_DISPOSITION, v);
	}
	// The plaintext digest the head carries — what `b3sum` prints, so a
	// human can check a download against `GET /release/latest`
	if let Ok(v) = HeaderValue::from_str(&format!("\"{}\"", hex::encode(artifact.digest))) {
		headers.insert(header::ETAG, v);
	}
	res
}

/// What the file is called on the way out. An APK is named for the version
/// it is, because that is what a phone's downloads folder ends up holding;
/// everything else keeps the name it was published under.
fn filename(artifact: &Artifact, version: &str) -> String {
	let name = match artifact.kind {
		Kind::Apk => format!("talebox-{version}.apk"),
		_ => artifact.name.clone(),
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

	#[test]
	fn an_apk_is_named_for_the_version_it_is() {
		// What lands in a phone's downloads folder, twice, is two files
		assert_eq!(
			filename(&artifact(Kind::Apk, "app-release.apk"), "0.4.2"),
			"talebox-0.4.2.apk"
		);
		// Everything else keeps the name the publisher gave it
		assert_eq!(
			filename(&artifact(Kind::Node, "talebox"), "0.4.2"),
			"talebox"
		);
	}

	#[test]
	fn a_publishers_filename_cannot_write_a_header_of_its_own() {
		let mut a = artifact(Kind::Node, "../../etc/passwd\"; x=\"y");
		assert_eq!(filename(&a, "1.0.0"), ".._.._etc_passwd___x__y");
		a.name = String::new();
		assert_eq!(filename(&a, "1.0.0"), "talebox");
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
			format: 1,
			channel: "stable".into(),
			seq: 1,
			version: "1.0.0".into(),
			pool_format: 1,
			built_secs: 0,
			artifacts: vec![
				artifact(Kind::Apk, "talebox.apk"),
				artifact(Kind::Node, "talebox"),
				db,
				pkg,
			],
			rollback: false,
			gate: None,
			notes: String::new(),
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
		let release = Release {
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
		};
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
}
