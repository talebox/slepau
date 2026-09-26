//! Blind hunt: progra's shelf and the tier wall (docs/anchor.md M0c, progra).
//!
//! Authored under the blind rule — from the doc's promises and the
//! harness API only. Cells assert what SHOULD happen; a red one is a
//! finding.
//!
//! The contract each cell quotes:
//!
//! - `docs/anchor.md`, "Open questions" (the birth semantic, settled):
//!   *"progra's bundles land as `kept` records owned by the pushing user
//!   (their attic: invisible, unpublishable, GC-safe under progra's
//!   claim). The birth is the protocol, not a doorstep."*
//! - `docs/anchor.md`, "Tiers — the counter and the attic": *"`shared` is
//!   unreachable on `kept` — type-level, not convention"*; M0c's gate:
//!   *"a `kept` record is invisible to every existing view and
//!   unpublishable by construction."*
//! - progra's public doc-comments (the crate docs are the API contract):
//!   `GET /repos/{id}/bundle` — *"the bundle back, straight from the
//!   anchor. `git clone` on the saved file round-trips"*; the doors are
//!   *"404, never 403, for everyone else"*; `set_bundle` is
//!   *"idempotent — the same bundle … is `Push::Unchanged`, never an
//!   error"*; `bundle::parse`'s *"Err carries a human sentence"*.
//! - `dacru::ingest`'s module doc (public, the seam's contract): *"a git
//!   repo with commits takes the native path when the node keeps repos: a
//!   bundle of all refs goes to progra and the receipt's git line gains
//!   `preserved=<repo-id>`"*; and without progra *"a clone with a remote
//!   is receipted (remote + commit + dirty) and its bytes stay home"*.
//!
//! progra isn't carried by the default node binary, so every cell runs it
//! the way the shelf ships today: a sidecar process (this same test
//! binary, re-exec'd) serving `progra::serve::build` against the node's
//! real media doors.

use std::{
	collections::BTreeMap,
	io::{Read, Write},
	net::{Shutdown, TcpStream},
	path::{Path, PathBuf},
	process::{Child, Command, Stdio},
	sync::{Arc, Mutex},
	time::Duration,
};

use common::utils::MutexRecover;

use crate::node::{self, Node, Spawn, free_port, poll};

// ── the sidecar ────────────────────────────────────────────────────────

/// The child half of the re-exec: serves progra until killed. A no-op
/// (instant green) when run as a normal test — the guard env is only set
/// by [`Sidecar::spawn`].
#[test]
fn progra_sidecar() {
	if std::env::var("BLIND_PROGRA_SIDECAR").is_err() {
		return;
	}
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	rt.block_on(async {
		let (tx, rx) = tokio::sync::watch::channel(());
		let slepau = progra::serve::build(rx.clone()).await;
		slepau.run(rx).await;
		drop(tx);
	});
}

/// The shelf, running beside a node: progra re-exec'd out of this binary,
/// pointed at the node's media door and sharing its PASETO pair (so the
/// node's login cookies verify here, and its service tokens verify at
/// media).
struct Sidecar {
	child: Option<Child>,
	out: Arc<Mutex<String>>,
	port: u16,
}

impl Drop for Sidecar {
	fn drop(&mut self) {
		if let Some(child) = self.child.as_mut() {
			child.kill().ok();
			child.wait().ok();
		}
	}
}

impl Sidecar {
	fn spawn(node: &Node) -> Self { Self::spawn_on(node, free_port()) }

	fn spawn_on(node: &Node, port: u16) -> Self {
		for sub in ["blind_progra_back", "blind_progra_vreji"] {
			std::fs::create_dir_all(node.file(sub)).unwrap();
		}
		let mut child = Command::new(std::env::current_exe().unwrap())
			.args([
				"anchor_blind_progra::progra_sidecar",
				"--exact",
				"--nocapture",
			])
			.env("BLIND_PROGRA_SIDECAR", "1")
			.env("LOG_LEVEL", "info")
			.env("PROGRA_SOCKET", format!("127.0.0.1:{port}"))
			.env("PROGRA_DB_PATH", node.file("blind_progra.db.json"))
			.env("PROGRA_CACHE_PATH", node.file("blind_progra.cache.json"))
			.env("PROGRA_DB_BACKUP_FOLDER", node.file("blind_progra_back"))
			.env(
				"PROGRA_KURJI_URL",
				format!("http://127.0.0.1:{}", node.ports.kurji),
			)
			.env("DB_PATH_LOG", node.file("blind_progra_vreji"))
			.env("K_PUBLIC", node.file("public.k"))
			.env("K_SECRET", node.file("secret.k"))
			// The same node-scoped keys and pool the box itself gets
			// ([`node::env_for`]): without these the sidecar inherits the
			// dev shell's shared `keys/family.k` and `.tmp/pool`, finds its DB
			// missing in a fresh test dir, and recovers a *previous run's*
			// sealed head from the shared pool — the shelf then starts with
			// repos no test pushed.
			.env("K_FAMILY", node.file("family.k"))
			.env("K_NODE", node.file("node.k"))
			// …and the record in force, so the node's box-signed cookies
			// resolve here (`auth::session`).
			.env("K_ROOT_PUB", node.file("root.pub"))
			.env("POOL_FOLDER", node.file("pool"))
			.env("RATE_LIMIT_FACTOR", "1000")
			.stdout(Stdio::piped())
			.stderr(Stdio::piped())
			.spawn()
			.expect("the progra sidecar to start");
		let out = Arc::new(Mutex::new(String::new()));
		node::drain(child.stdout.take().unwrap(), out.clone());
		node::drain(child.stderr.take().unwrap(), out.clone());
		let up = poll(Duration::from_secs(30), Duration::from_millis(100), || {
			TcpStream::connect(("127.0.0.1", port)).ok()
		});
		assert!(
			up.is_some(),
			"progra never answered on {port}:\n{}",
			out.mlock()
		);
		Self {
			child: Some(child),
			out,
			port,
		}
	}

	fn output(&self) -> String { self.out.mlock().clone() }
}

// ── raw HTTP, binary-safe ──────────────────────────────────────────────
//
// `node::request` speaks &str both ways; bundles are packfiles. Same
// wire shape (X-Real-IP, Connection: close), bytes in and bytes out,
// chunked replies de-chunked.

fn req_bytes(
	port: u16,
	method: &str,
	path: &str,
	cookie: Option<&str>,
	content: Option<(&str, &[u8])>,
) -> (u16, String, Vec<u8>) {
	let mut stream = poll(Duration::from_secs(30), Duration::from_millis(100), || {
		TcpStream::connect(("127.0.0.1", port)).ok()
	})
	.unwrap_or_else(|| panic!("nothing answered on {port} within 30s"));
	stream.set_read_timeout(Some(Duration::from_secs(30))).ok();

	let (ctype, body) = content.unwrap_or(("application/json", b""));
	let cookie = cookie
		.map(|v| format!("Cookie: {v}\r\n"))
		.unwrap_or_default();
	let head = format!(
		"{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
		X-Real-IP: 127.0.0.1\r\n{cookie}\
		Content-Type: {ctype}\r\nContent-Length: {}\r\n\r\n",
		body.len()
	);
	stream.write_all(head.as_bytes()).unwrap();
	stream.write_all(body).unwrap();
	stream.flush().unwrap();
	let mut raw = Vec::new();
	stream.read_to_end(&mut raw).ok();
	stream.shutdown(Shutdown::Both).ok();

	let cut = raw
		.windows(4)
		.position(|w| w == b"\r\n\r\n")
		.unwrap_or_else(|| panic!("{port} {path} answered garbage: {raw:?}"));
	let head = String::from_utf8_lossy(&raw[..cut]).into_owned();
	let mut body = raw[cut + 4..].to_vec();
	if head
		.to_ascii_lowercase()
		.contains("transfer-encoding: chunked")
	{
		body = dechunk(&body);
	}
	let status: u16 = head
		.split_whitespace()
		.nth(1)
		.and_then(|v| v.parse().ok())
		.unwrap_or_else(|| panic!("{port} {path} answered garbage:\n{head}"));
	(status, head, body)
}

fn dechunk(body: &[u8]) -> Vec<u8> {
	let mut out = Vec::new();
	let mut rest = body;
	while let Some(nl) = rest.windows(2).position(|w| w == b"\r\n") {
		let size = usize::from_str_radix(
			String::from_utf8_lossy(&rest[..nl])
				.trim()
				.trim_end_matches(';'),
			16,
		)
		.unwrap_or(0);
		if size == 0 {
			break;
		}
		let start = nl + 2;
		if rest.len() < start + size {
			out.extend_from_slice(&rest[start..]);
			break;
		}
		out.extend_from_slice(&rest[start..start + size]);
		rest = &rest[(start + size + 2).min(rest.len())..];
	}
	out
}

fn req_json(
	port: u16,
	method: &str,
	path: &str,
	cookie: Option<&str>,
	body: Option<&serde_json::Value>,
) -> (u16, serde_json::Value, String) {
	let owned = body.map(|v| v.to_string());
	let content = owned.as_deref().map(|v| ("application/json", v.as_bytes()));
	let (status, head, bytes) = req_bytes(port, method, path, cookie, content);
	let text = String::from_utf8_lossy(&bytes).into_owned();
	let value = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
	(status, value, format!("{head}\n{text}"))
}

/// Percent-encodes a query value.
fn enc(term: &str) -> String {
	term
		.bytes()
		.map(|b| match b {
			b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
				(b as char).to_string()
			},
			_ => format!("%{b:02X}"),
		})
		.collect()
}

// ── git, hermetic ──────────────────────────────────────────────────────

fn git(dir: &Path, args: &[&str]) -> String {
	let (ok, out) = git_may_fail(dir, args);
	assert!(ok, "git {args:?} in {dir:?} failed:\n{out}");
	out
}

fn git_may_fail(dir: &Path, args: &[&str]) -> (bool, String) {
	let out = Command::new("git")
		.args(args)
		.current_dir(dir)
		.env("GIT_AUTHOR_NAME", "blind")
		.env("GIT_AUTHOR_EMAIL", "blind@hunt")
		.env("GIT_COMMITTER_NAME", "blind")
		.env("GIT_COMMITTER_EMAIL", "blind@hunt")
		.env("GIT_CONFIG_GLOBAL", "/dev/null")
		.env("GIT_CONFIG_SYSTEM", "/dev/null")
		.env("GIT_CONFIG_NOSYSTEM", "1")
		.output()
		.expect("git to run");
	let text = format!(
		"{}{}",
		String::from_utf8_lossy(&out.stdout),
		String::from_utf8_lossy(&out.stderr)
	);
	(out.status.success(), text)
}

/// `ref → sha` off `git ls-remote`, for comparing a repo's truth with what
/// the shelf recorded and what clones back. Peeled `^{}` lines are
/// ls-remote decoration (an annotated tag's target), not refs — a bundle
/// header doesn't carry them, so neither does the truth map.
fn ls_remote(dir: &Path, what: &str) -> BTreeMap<String, String> {
	git(dir, &["ls-remote", what])
		.lines()
		.filter_map(|l| {
			let (sha, name) = l.split_once('\t')?;
			if name.ends_with("^{}") {
				return None;
			}
			Some((name.to_owned(), sha.to_owned()))
		})
		.collect()
}

/// A repo full of nasty-but-legal matter: a unicode branch, both tag
/// kinds, a 0-byte file, a unicode filename, a symlink, an exec bit and an
/// empty commit.
fn nasty_repo(work: &Path) -> PathBuf {
	let repo = work.join("nasty");
	std::fs::create_dir_all(&repo).unwrap();
	git(&repo, &["init", "-q", "-b", "main"]);
	std::fs::write(repo.join("zero.bytes"), b"").unwrap();
	std::fs::write(repo.join("día ñ.txt"), "hola ñandú\n").unwrap();
	std::fs::create_dir_all(repo.join("nested/deep")).unwrap();
	std::fs::write(repo.join("nested/deep/f.txt"), "deep\n").unwrap();
	std::fs::write(repo.join("run.sh"), "#!/bin/sh\necho hi\n").unwrap();
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		std::fs::set_permissions(repo.join("run.sh"), std::fs::Permissions::from_mode(0o755))
			.unwrap();
		std::os::unix::fs::symlink("zero.bytes", repo.join("link")).unwrap();
	}
	git(&repo, &["add", "-A"]);
	git(&repo, &["commit", "-q", "-m", "first ✨"]);
	git(&repo, &["branch", "día/λ"]);
	git(&repo, &["tag", "light"]);
	git(&repo, &["tag", "-a", "heavy", "-m", "annotated ☀"]);
	git(&repo, &["commit", "-q", "--allow-empty", "-m", "empty"]);
	repo
}

fn bundle_of(repo: &Path, name: &str) -> Vec<u8> {
	let out = repo.parent().unwrap().join(name);
	git(repo, &["bundle", "create", out.to_str().unwrap(), "--all"]);
	std::fs::read(&out).unwrap()
}

fn b3_hex(bytes: &[u8]) -> String { blake3::hash(bytes).to_hex().to_string() }

// ── the doors, as a test speaks them ───────────────────────────────────

fn push_bundle(
	shelf: &Sidecar,
	cookie: &str,
	name: &str,
	remote: Option<&str>,
	bytes: &[u8],
) -> (u16, serde_json::Value, String) {
	let remote = remote
		.map(|r| format!("&remote={}", enc(r)))
		.unwrap_or_default();
	let path = format!("/repos/bundle?name={}{remote}", enc(name));
	let (status, head, body) = req_bytes(
		shelf.port,
		"POST",
		&path,
		Some(cookie),
		Some(("application/octet-stream", bytes)),
	);
	let text = String::from_utf8_lossy(&body).into_owned();
	let value = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
	(status, value, format!("{head}\n{text}"))
}

fn bundle_back(shelf: &Sidecar, cookie: &str, id: &str) -> (u16, Vec<u8>) {
	let (status, _, body) = req_bytes(
		shelf.port,
		"GET",
		&format!("/repos/{id}/bundle"),
		Some(cookie),
		None,
	);
	(status, body)
}

/// The dedup echo (progra's own doc-comment, `progra::anchor`): POSTing
/// bytes kurji already anchors finds the existing record — "tier
/// untouched" — and answers with it. The one public door that translates
/// content into a media id.
fn media_echo(node: &Node, cookie: &str, filename: &str, bytes: &[u8]) -> String {
	let (status, head, body) = req_bytes(
		node.ports.kurji,
		"POST",
		&format!("/kurji?filename={}", enc(filename)),
		Some(cookie),
		Some(("application/octet-stream", bytes)),
	);
	let text = String::from_utf8_lossy(&body).into_owned();
	assert_eq!(
		status, 200,
		"the media door takes an upload:\n{head}\n{text}"
	);
	let v: serde_json::Value = serde_json::from_str(&text)
		.unwrap_or_else(|_| panic!("kurji's upload answer isn't json:\n{text}"));
	match &v {
		serde_json::Value::String(id) => id.clone(),
		_ => v["id"]
			.as_str()
			.unwrap_or_else(|| panic!("no id in kurji's upload answer:\n{text}"))
			.to_owned(),
	}
}

/// A node with the shelf beside it and its super signed in. Waits for the
/// doors a cell will knock on — the media door especially, or the first
/// push races the boot and reads 502.
fn shelf_node(test: &str) -> (Node, Sidecar, String) {
	let node = Spawn::new("blind_progra", test).start();
	let shelf = Sidecar::spawn(&node);
	node.waits_up();
	node::request(node.ports.kurji, "GET", "/", None, None);
	let cookie = node::super_cookie(&node);
	(node, shelf, cookie)
}

// ═══ the shelf's own promises ══════════════════════════════════════════

/// progra::ends: "GET /repos/{id}/bundle — the bundle back, straight from
/// the anchor. `git clone` on the saved file round-trips." And db::Repo:
/// "refs name → commit, straight off the bundle's header."
///
/// The bundle carries a unicode branch, both tag kinds, a 0-byte file, a
/// unicode filename, a symlink, an exec bit and an empty commit — all
/// legal, none happy-path. Every ref the repo had must come back with its
/// exact sha, and the saved file must clone.
#[test]
fn a_nasty_repos_bundle_clones_back_byte_for_byte_with_every_ref() {
	let (node, shelf, cookie) =
		shelf_node("a_nasty_repos_bundle_clones_back_byte_for_byte_with_every_ref");
	let work = node.file("work");
	std::fs::create_dir_all(&work).unwrap();
	let repo = nasty_repo(&work);
	let bytes = bundle_of(&repo, "nasty.bundle");
	let truth = ls_remote(&repo, ".");

	let (status, out, raw) = push_bundle(
		&shelf,
		&cookie,
		"nasty",
		Some("https://example.test/nasty.git"),
		&bytes,
	);
	assert_eq!(
		status,
		200,
		"pushing a legal bundle:\n{raw}\n— the shelf said —\n{}",
		shelf.output()
	);
	let id = out["id"]
		.as_str()
		.expect("a push answers its repo id")
		.to_owned();

	// Every ref the repo really has, recorded exactly (annotated tags at
	// the tag object, like git itself records them).
	let (status, view, raw) = req_json(
		shelf.port,
		"GET",
		&format!("/repos/{id}"),
		Some(&cookie),
		None,
	);
	assert_eq!(status, 200, "reading back the repo:\n{raw}");
	for (name, sha) in truth.iter().filter(|(n, _)| n.starts_with("refs/")) {
		assert_eq!(
			view["refs"][name].as_str(),
			Some(sha.as_str()),
			"the shelf's heads lost or moved {name} — the doc says refs come \
			 straight off the bundle's header:\n{view}"
		);
	}

	// The bytes, back — byte-for-byte, or the anchor's content address lied.
	let (status, got) = bundle_back(&shelf, &cookie, &id);
	assert_eq!(status, 200, "the bundle back out of the anchor");
	assert_eq!(
		got, bytes,
		"the bundle that came back is not the bundle that was pushed"
	);

	// And the promise's own words: git clone on the saved file round-trips.
	let saved = work.join("saved.bundle");
	std::fs::write(&saved, &got).unwrap();
	let clone = work.join("clone");
	git(&work, &["clone", "-q", saved.to_str().unwrap(), "clone"]);
	git(&clone, &["fsck", "--strict"]);
	let back = ls_remote(&work, saved.to_str().unwrap());
	for (name, sha) in truth.iter().filter(|(n, _)| n.starts_with("refs/")) {
		assert_eq!(
			back.get(name),
			Some(sha),
			"{name} did not survive the round trip"
		);
	}
	// The matter itself, at the tip the clone checked out.
	assert_eq!(
		std::fs::metadata(clone.join("zero.bytes")).unwrap().len(),
		0,
		"the 0-byte file grew"
	);
	assert_eq!(
		std::fs::read_to_string(clone.join("día ñ.txt")).unwrap(),
		"hola ñandú\n"
	);
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		assert!(
			std::fs::symlink_metadata(clone.join("link"))
				.unwrap()
				.file_type()
				.is_symlink(),
			"the symlink came back as something else"
		);
		assert!(
			std::fs::metadata(clone.join("run.sh"))
				.unwrap()
				.permissions()
				.mode()
				& 0o100
				!= 0,
			"the exec bit fell off"
		);
	}
}

/// progra::db::set_bundle: "Idempotent — the same bundle (same b3, media
/// already named) is Push::Unchanged, never an error." And repos_post:
/// "the same repo asked for twice is the same repo."
///
/// Re-ingesting an unchanged repo must not mint a second repo or a second
/// bundle — the receipts' whole story rests on ingest being re-runnable.
#[test]
fn the_same_bundle_pushed_twice_is_one_repo_unchanged() {
	let (node, shelf, cookie) =
		shelf_node("the_same_bundle_pushed_twice_is_one_repo_unchanged");
	let work = node.file("work");
	std::fs::create_dir_all(&work).unwrap();
	let repo = nasty_repo(&work);
	let bytes = bundle_of(&repo, "b.bundle");
	let remote = "https://example.test/same.git";

	let (s1, first, raw1) = push_bundle(&shelf, &cookie, "same", Some(remote), &bytes);
	assert_eq!(s1, 200, "first push:\n{raw1}");
	let (s2, second, raw2) = push_bundle(&shelf, &cookie, "same", Some(remote), &bytes);
	assert_eq!(
		s2, 200,
		"the same bundle again must never be an error:\n{raw2}"
	);
	assert_eq!(
		second["id"], first["id"],
		"the same repo pushed twice grew a second identity"
	);
	assert_eq!(
		second["duplicate"],
		serde_json::Value::Bool(true),
		"the second push of identical bytes should say so (Push::Unchanged):\n{second}"
	);
	assert_eq!(
		second["refs"], first["refs"],
		"unchanged bytes moved the heads"
	);

	let (status, list, raw) = req_json(shelf.port, "GET", "/repos", Some(&cookie), None);
	assert_eq!(status, 200, "listing my repos:\n{raw}");
	assert_eq!(
		list.as_array().map(|l| l.len()),
		Some(1),
		"one repo pushed twice should list once:\n{list}"
	);
}

/// Refs are heads (docs/anchor.md "The doctrine": refs are mutable
/// records; talebox_plan.md §progra: "refs are heads. Pushes serialize at
/// the owner"). A new commit moves the head; and the *old* record's bytes
/// quietly survive the move (docs/anchor.md, GC: "referenced things
/// quietly survive their referrer's deletion; true orphans wait out the
/// grace window") — the pushing user still owns yesterday's bundle.
#[test]
fn a_new_commit_moves_the_heads_and_the_old_bundles_bytes_survive() {
	let (node, shelf, cookie) =
		shelf_node("a_new_commit_moves_the_heads_and_the_old_bundles_bytes_survive");
	let work = node.file("work");
	std::fs::create_dir_all(&work).unwrap();
	let repo = nasty_repo(&work);
	let v1 = bundle_of(&repo, "v1.bundle");
	let remote = "https://example.test/drift.git";

	let (s1, first, raw) = push_bundle(&shelf, &cookie, "drift", Some(remote), &v1);
	assert_eq!(s1, 200, "first push:\n{raw}");
	let id = first["id"].as_str().unwrap().to_owned();

	std::fs::write(repo.join("new.txt"), "news\n").unwrap();
	git(&repo, &["add", "-A"]);
	git(&repo, &["commit", "-q", "-m", "v2"]);
	let tip = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
	let v2 = bundle_of(&repo, "v2.bundle");

	let (s2, second, raw) = push_bundle(&shelf, &cookie, "drift", Some(remote), &v2);
	assert_eq!(s2, 200, "second push:\n{raw}");
	assert_eq!(
		second["id"].as_str(),
		Some(id.as_str()),
		"the repo moved identity"
	);
	assert_eq!(
		second["duplicate"],
		serde_json::Value::Bool(false),
		"new bytes reported as a duplicate:\n{second}"
	);
	assert_eq!(
		second["refs"]["refs/heads/main"].as_str(),
		Some(tip.as_str()),
		"the head did not move to the new commit:\n{second}"
	);

	// The repo record points at the new bundle by content address…
	let (status, view, raw) = req_json(
		shelf.port,
		"GET",
		&format!("/repos/{id}"),
		Some(&cookie),
		None,
	);
	assert_eq!(status, 200, "{raw}");
	assert_eq!(
		view["bundle"].as_str(),
		Some(b3_hex(&v2).as_str()),
		"the repo's bundle pointer isn't the new bundle's blake3:\n{view}"
	);
	// …and clone-back serves the new tip.
	let (status, got) = bundle_back(&shelf, &cookie, &id);
	assert_eq!(status, 200);
	assert_eq!(got, v2, "clone-back after a push isn't the new bundle");

	// Yesterday's bundle: its record survives the pointer move. The dedup
	// echo translates the old bytes back into their record, and the owner
	// still reads them whole.
	let old_id = media_echo(&node, &cookie, "v1.bundle", &v1);
	let (status, _, old_bytes) = req_bytes(
		node.ports.kurji,
		"GET",
		&format!("/kurji/{old_id}"),
		Some(&cookie),
		None,
	);
	assert_eq!(
		status, 200,
		"the old bundle's record should survive the head move (grace window)"
	);
	assert_eq!(
		old_bytes, v1,
		"the old bundle's bytes changed under its record"
	);
}

/// progra::ends: "repos are somebody's, and whether one exists here is its
/// owner's business (404, never 403, for everyone else — kurji's
/// doctrine, inherited)." And the wall on listings: another user's shelf
/// must not leak even the *name*.
#[test]
fn someone_elses_repo_answers_404_never_403_and_never_lists() {
	let (node, shelf, cookie) =
		shelf_node("someone_elses_repo_answers_404_never_403_and_never_lists");
	let work = node.file("work");
	std::fs::create_dir_all(&work).unwrap();
	let repo = nasty_repo(&work);
	let bytes = bundle_of(&repo, "b.bundle");
	let (s, out, raw) = push_bundle(
		&shelf,
		&cookie,
		"secret-project",
		Some("https://example.test/secret.git"),
		&bytes,
	);
	assert_eq!(s, 200, "{raw}");
	let id = out["id"].as_str().unwrap().to_owned();

	node::new_member(&node, &cookie, "maria2", "maria2secret");
	let maria = node::login(&node, "maria2", "maria2secret");

	let (status, _, raw) = req_json(
		shelf.port,
		"GET",
		&format!("/repos/{id}"),
		Some(&maria),
		None,
	);
	assert_eq!(
		status, 404,
		"whether john's repo exists is john's business — 404, never 403:\n{raw}"
	);
	let (status, _) = bundle_back(&shelf, &maria, &id);
	assert_eq!(
		status, 404,
		"the bundle door must answer 404, never 403, to everyone else"
	);
	let (status, head, body) = req_bytes(
		shelf.port,
		"POST",
		&format!("/repos/{id}/bundle"),
		Some(&maria),
		Some(("application/octet-stream", bytes.as_slice())),
	);
	assert_eq!(
		status,
		404,
		"pushing into someone else's repo must read as 'no such repo':\n{head}\n{}",
		String::from_utf8_lossy(&body)
	);

	let (status, list, raw) = req_json(shelf.port, "GET", "/repos", Some(&maria), None);
	assert_eq!(status, 200, "{raw}");
	assert!(
		!list.to_string().contains("secret"),
		"maria's listing leaks john's repo across the wall:\n{list}"
	);
}

/// progra's crate doc: "Cookie `auth` tells me who you are" and ends:
/// "All of them are a logged-in user's." A logged-out caller gets nothing
/// — no listing, no repo, no push, and pushing minting nothing.
#[test]
fn the_shelf_refuses_the_logged_out_entirely() {
	let (node, shelf, cookie) = shelf_node("the_shelf_refuses_the_logged_out_entirely");
	let work = node.file("work");
	std::fs::create_dir_all(&work).unwrap();
	let repo = nasty_repo(&work);
	let bytes = bundle_of(&repo, "b.bundle");
	let (s, out, raw) = push_bundle(
		&shelf,
		&cookie,
		"mine",
		Some("https://example.test/mine.git"),
		&bytes,
	);
	assert_eq!(s, 200, "{raw}");
	let id = out["id"].as_str().unwrap().to_owned();

	for (method, path) in [
		("GET", "/repos".to_owned()),
		("GET", format!("/repos/{id}")),
		("GET", format!("/repos/{id}/bundle")),
	] {
		let (status, head, body) = req_bytes(shelf.port, method, &path, None, None);
		assert_ne!(
			status,
			200,
			"a logged-out {method} {path} was answered:\n{head}\n{}",
			String::from_utf8_lossy(&body)
		);
	}
	let (status, _, _) = req_bytes(
		shelf.port,
		"POST",
		"/repos/bundle?name=anon",
		None,
		Some(("application/octet-stream", bytes.as_slice())),
	);
	assert_ne!(status, 200, "a logged-out push was accepted");
	// …and it minted nothing on the owner's shelf.
	let (status, list, raw) = req_json(shelf.port, "GET", "/repos", Some(&cookie), None);
	assert_eq!(status, 200, "{raw}");
	assert_eq!(
		list.as_array().map(|l| l.len()),
		Some(1),
		"a refused push still minted a repo:\n{list}"
	);
}

/// progra::db::create_or_match: "owner + remote first (the clone's
/// upstream names it), owner + name second." The key includes the owner
/// — so two users ingesting clones of the *same* upstream (same remote,
/// byte-identical bundles) must get two repos, and neither may read or
/// move the other's. If the match ever keys on remote alone, maria's
/// ingest lands in john's repo: a cross-wall write.
#[test]
fn two_users_with_one_upstream_get_two_repos_not_one() {
	let (node, shelf, john) =
		shelf_node("two_users_with_one_upstream_get_two_repos_not_one");
	node::new_member(&node, &john, "maria2", "maria2secret");
	let maria = node::login(&node, "maria2", "maria2secret");
	let work = node.file("work");
	std::fs::create_dir_all(&work).unwrap();
	let repo = nasty_repo(&work);
	let bytes = bundle_of(&repo, "b.bundle");
	let remote = "https://example.test/shared-upstream.git";

	let (s, mine, raw) = push_bundle(&shelf, &john, "proj", Some(remote), &bytes);
	assert_eq!(s, 200, "{raw}");
	let (s, hers, raw) = push_bundle(&shelf, &maria, "proj", Some(remote), &bytes);
	assert_eq!(
		s, 200,
		"maria ingesting her own clone of the same upstream must work:\n{raw}"
	);
	assert_ne!(
		mine["id"], hers["id"],
		"two users' clones of one upstream landed in ONE repo — create-or-match \
		 matched across the owner wall:\njohn: {mine}\nmaria: {hers}"
	);

	// Each still reads exactly one repo — their own.
	for (cookie, id, who) in [
		(&john, mine["id"].as_str().unwrap(), "john"),
		(&maria, hers["id"].as_str().unwrap(), "maria"),
	] {
		let (status, list, raw) = req_json(shelf.port, "GET", "/repos", Some(cookie), None);
		assert_eq!(status, 200, "{raw}");
		let ids: Vec<&str> = list
			.as_array()
			.unwrap()
			.iter()
			.filter_map(|r| r["id"].as_str())
			.collect();
		assert_eq!(
			ids,
			vec![id],
			"{who}'s shelf lists someone else's matter:\n{list}"
		);
		// And the shared bytes still come back whole for each of them.
		let (status, got) = bundle_back(&shelf, cookie, id);
		assert_eq!(status, 200, "{who}'s bundle back");
		assert_eq!(got, bytes, "{who}'s bundle came back changed");
	}
}

/// progra::bundle::Header: "Prerequisite count. Anything above zero is a
/// partial bundle — it can't be cloned on its own." Set against
/// bundle_get's promise: "git clone on the saved file round-trips."
///
/// Both can't hold if a partial bundle is accepted as a repo's only
/// bundle: either the door refuses it (a sentence, 4xx), or the saved
/// file must still clone. Accepting it and serving a file git refuses to
/// clone breaks the shelf's one promise.
#[test]
fn a_partial_bundle_is_refused_or_the_saved_file_still_clones() {
	let (node, shelf, cookie) =
		shelf_node("a_partial_bundle_is_refused_or_the_saved_file_still_clones");
	let work = node.file("work");
	std::fs::create_dir_all(&work).unwrap();
	let repo = nasty_repo(&work);
	let out = work.join("part.bundle");
	git(&repo, &[
		"bundle",
		"create",
		out.to_str().unwrap(),
		"main~1..main",
	]);
	let bytes = std::fs::read(&out).unwrap();

	let (status, push, raw) = push_bundle(
		&shelf,
		&cookie,
		"partial",
		Some("https://example.test/partial.git"),
		&bytes,
	);
	if status == 200 {
		// Accepted — then the promise on the way back out is unconditional.
		let id = push["id"].as_str().unwrap();
		let (status, got) = bundle_back(&shelf, &cookie, id);
		assert_eq!(status, 200);
		let saved = work.join("saved.bundle");
		std::fs::write(&saved, &got).unwrap();
		let (ok, clone_out) = git_may_fail(&work, &[
			"clone",
			"-q",
			saved.to_str().unwrap(),
			"partial-clone",
		]);
		assert!(
			ok,
			"the shelf accepted a partial bundle (prerequisites > 0) and now \
			 serves a file that cannot clone — 'git clone on the saved file \
			 round-trips' is broken:\ngit said:\n{clone_out}\npush answered:\n{raw}"
		);
	} else {
		// Refused — the refusal must be the pusher's 4xx sentence, not a 500.
		assert!(
			(400..500).contains(&status),
			"a partial bundle should be the pusher's mistake (4xx), got {status}:\n{raw}"
		);
	}
}

/// progra::bundle::parse: "Err carries a human sentence — these travel to
/// whoever pushed." Garbage bytes must come back as a 4xx with words in
/// it, and the shelf must stay up.
#[test]
fn garbage_bytes_are_refused_with_a_sentence_not_a_500() {
	let (node, shelf, cookie) =
		shelf_node("garbage_bytes_are_refused_with_a_sentence_not_a_500");
	let _ = &node;
	let garbage: Vec<u8> = (0..4096u32).map(|i| (i * 31 % 251) as u8).collect();
	let (status, _, raw) = push_bundle(
		&shelf,
		&cookie,
		"garbage",
		Some("https://example.test/garbage.git"),
		&garbage,
	);
	assert!(
		(400..500).contains(&status),
		"garbage should be the pusher's 4xx, got {status}:\n{raw}\n— the shelf said —\n{}",
		shelf.output()
	);
	let body = raw.split_once("\n").map(|(_, b)| b).unwrap_or(&raw);
	assert!(
		body.trim().chars().filter(|c| c.is_alphabetic()).count() >= 3,
		"the refusal should carry a human sentence, got:\n{raw}"
	);
	// And the shelf still answers afterwards.
	let (status, _, _) = req_json(shelf.port, "GET", "/repos", Some(&cookie), None);
	assert_eq!(status, 200, "the shelf died on garbage input");
}

/// progra::bundle: "v3 adds @capability lines (e.g. @object-format=sha256)
/// … Only the header is read". A sha256 repo's bundle is a v3 bundle —
/// its refs must record exactly and its bytes must round-trip like any
/// other's.
#[test]
fn a_sha256_repos_v3_bundle_records_its_refs_and_round_trips() {
	let (node, shelf, cookie) =
		shelf_node("a_sha256_repos_v3_bundle_records_its_refs_and_round_trips");
	let work = node.file("work");
	std::fs::create_dir_all(&work).unwrap();
	let repo = work.join("s256");
	std::fs::create_dir_all(&repo).unwrap();
	git(&repo, &[
		"init",
		"-q",
		"--object-format=sha256",
		"-b",
		"main",
	]);
	std::fs::write(repo.join("f.txt"), "sha256 matter\n").unwrap();
	git(&repo, &["add", "-A"]);
	git(&repo, &["commit", "-q", "-m", "one"]);
	let bytes = bundle_of(&repo, "s256.bundle");
	assert!(
		bytes.starts_with(b"# v3 git bundle"),
		"probe: expected git to write a v3 bundle for a sha256 repo"
	);
	let truth = ls_remote(&repo, ".");

	let (status, out, raw) = push_bundle(
		&shelf,
		&cookie,
		"s256",
		Some("https://example.test/s256.git"),
		&bytes,
	);
	assert_eq!(
		status, 200,
		"a v3 bundle is documented as parseable:\n{raw}"
	);
	let id = out["id"].as_str().unwrap().to_owned();
	for (name, sha) in truth.iter().filter(|(n, _)| n.starts_with("refs/")) {
		assert_eq!(
			out["refs"][name].as_str(),
			Some(sha.as_str()),
			"a v3 header's {name} was lost or moved:\n{out}"
		);
	}
	let (status, got) = bundle_back(&shelf, &cookie, &id);
	assert_eq!(status, 200);
	assert_eq!(got, bytes, "the v3 bundle did not round-trip byte-for-byte");
	let saved = work.join("saved.bundle");
	std::fs::write(&saved, &got).unwrap();
	git(&work, &["clone", "-q", saved.to_str().unwrap(), "clone"]);
}

// ═══ the tier wall ═════════════════════════════════════════════════════

/// docs/anchor.md, the birth semantic: "progra's bundles land as `kept`
/// records owned by the pushing user (their attic: invisible,
/// unpublishable…)". And the tiers section: "`shared` is unreachable on
/// `kept` — type-level, not convention"; kurji's own Tier doc: "the one
/// bit that lets a logged-out request read a file", and "only a curated
/// record can even hold the bit".
///
/// The cell constructs what the doc calls impossible: bytes of the attic
/// observable through the public door.
#[test]
fn a_pushed_bundle_is_born_kept_invisible_and_unpublishable() {
	let (node, shelf, cookie) =
		shelf_node("a_pushed_bundle_is_born_kept_invisible_and_unpublishable");
	let work = node.file("work");
	std::fs::create_dir_all(&work).unwrap();
	let repo = nasty_repo(&work);
	let bytes = bundle_of(&repo, "b.bundle");
	let (s, _, raw) = push_bundle(
		&shelf,
		&cookie,
		"attic",
		Some("https://example.test/attic.git"),
		&bytes,
	);
	assert_eq!(s, 200, "{raw}");

	// The dedup echo finds the record the push birthed — same bytes, same
	// record, "tier untouched" (progra::anchor's doc). Twice, to pin that
	// the echo dedups rather than minting.
	let id = media_echo(&node, &cookie, "b.bundle", &bytes);
	let again = media_echo(&node, &cookie, "b.bundle", &bytes);
	assert_eq!(
		id, again,
		"identical content answered two different records — by_hash dedup broke"
	);

	// The owner reads their own attic.
	let (status, _, got) = req_bytes(
		node.ports.kurji,
		"GET",
		&format!("/kurji/{id}"),
		Some(&cookie),
		None,
	);
	assert_eq!(status, 200, "the pushing user owns the record and reads it");
	assert_eq!(got, bytes, "the owner's read isn't the pushed bytes");

	// Invisible: a logged-out request must not read the attic. (The media
	// UI's own words: "its link answers 'not found' to anyone logged out".)
	let (status, head, _) =
		req_bytes(node.ports.kurji, "GET", &format!("/kurji/{id}"), None, None);
	assert_ne!(
		status, 200,
		"THE WALL LEAKED: a logged-out request read a kept record's bytes"
	);
	assert!(
		status < 500,
		"the public door answered a server error rather than a refusal:\n{head}"
	);

	// Unpublishable: the owner flipping the share bit — the exact body the
	// media UI sends — must not make the attic publicly readable. Type-level
	// means there is no bit to flip, whatever the patch answers.
	let (patch_status, patch_out, _) = req_json(
		node.ports.kurji,
		"PATCH",
		&format!("/kurji/{id}"),
		Some(&cookie),
		Some(&serde_json::json!({ "shared": true })),
	);
	let (status, _, _) =
		req_bytes(node.ports.kurji, "GET", &format!("/kurji/{id}"), None, None);
	assert_ne!(
		status, 200,
		"THE WALL IS CLIMBABLE: PATCH shared=true on a kept record (answered \
		 {patch_status}: {patch_out}) made it publicly readable"
	);

	// Control — the same flip on a curated record must work, or the probe
	// above proved nothing. POST /kurji births curated ("today's media,
	// exactly"); shared then opens the logged-out read, and closing it
	// shuts it again.
	let control_bytes = b"a perfectly ordinary curated file\n".to_vec();
	let control = media_echo(&node, &cookie, "plain.txt", &control_bytes);
	let (status, _, _) = req_bytes(
		node.ports.kurji,
		"GET",
		&format!("/kurji/{control}"),
		None,
		None,
	);
	assert_ne!(
		status, 200,
		"an unshared curated record already leaks logged-out"
	);
	let (status, out, raw) = req_json(
		node.ports.kurji,
		"PATCH",
		&format!("/kurji/{control}"),
		Some(&cookie),
		Some(&serde_json::json!({ "shared": true })),
	);
	assert_eq!(
		status, 200,
		"the control: publishing a curated record is the supported path \
		 (the media UI's own patch shape):\n{raw}\n{out}"
	);
	let (status, _, got) = req_bytes(
		node.ports.kurji,
		"GET",
		&format!("/kurji/{control}"),
		None,
		None,
	);
	assert_eq!(
		status, 200,
		"the control failed: a shared curated record should answer logged-out — \
		 without this the kept refusals above prove nothing"
	);
	assert_eq!(got, control_bytes);
}

// ═══ the receipt seam ══════════════════════════════════════════════════

/// Where the dacru binary lives, for the login/ingest ceremonies: this
/// test binary's own profile dir, `<target>/<profile>/dacru` — the target
/// dir cargo was told to build into, a scratch `CARGO_TARGET_DIR`
/// included. Not `<workspace>/target/debug/dacru`: that reads as "green"
/// off a stale default-dir binary while the run built somewhere else.
///
/// The profile dir is the ancestor above this binary's `build/`: this
/// cargo nightly has no `deps/` and parks each fingerprint's artifacts
/// under `<target>/<profile>/build/<pkg>/<hash>/` (AGENTS.md, Gotchas), so
/// the dir is named, not counted. Built on demand when a bare
/// `cargo test -p talebox` never produced one, into that same dir by
/// spelling out the target dir rather than trusting the env to match.
fn dacru_bin() -> PathBuf {
	let exe = std::env::current_exe().expect("this test binary knows itself");
	let profile = exe
		.ancestors()
		.find(|a| a.ends_with("build"))
		.and_then(Path::parent)
		.unwrap_or_else(|| panic!("no cargo artifact dir (`build`) above {exe:?}"));
	let bin = profile.join("dacru");
	if !bin.is_file() {
		let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
		let ok = Command::new("cargo")
			.args(["build", "-p", "dacru"])
			.env(
				"CARGO_TARGET_DIR",
				profile.parent().expect("a profile dir has a parent"),
			)
			.current_dir(&workspace)
			.status()
			.map(|s| s.success())
			.unwrap_or(false);
		assert!(
			ok && bin.is_file(),
			"no dacru binary at {bin:?} and `cargo build -p dacru` did not produce one"
		);
	}
	bin
}

/// The key-first invite `--family` reads: the box's root public key (32
/// raw bytes at `root.pub`) hex-encoded, and its door, so a fresh data dir
/// with no cached record and no `TALEBOX_DIRECTORY` boots the record from
/// the box itself.
fn family_invite(node: &Node) -> String {
	let root = std::fs::read(node.file("root.pub")).expect("the box's root.pub");
	serde_json::json!({ "root": hex::encode(root), "at": node.door() }).to_string()
}

/// `dacru login <user> --family <invite> --data <dir>`, password over stdin.
fn dacru_login(node: &Node, data: &Path, user: &str, pass: &str) {
	let family = family_invite(node);
	let mut child = Command::new(dacru_bin())
		.args([
			"login",
			user,
			"--family",
			&family,
			"--data",
			data.to_str().unwrap(),
		])
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.expect("dacru login to start");
	child
		.stdin
		.take()
		.unwrap()
		.write_all(format!("{pass}\n").as_bytes())
		.unwrap();
	let out = child.wait_with_output().unwrap();
	assert!(
		out.status.success(),
		"dacru login failed:\n{}{}",
		String::from_utf8_lossy(&out.stdout),
		String::from_utf8_lossy(&out.stderr)
	);
}

fn dacru_ingest(data: &Path, dir: &Path) -> (bool, String) {
	let out = Command::new(dacru_bin())
		.args([
			"ingest",
			dir.to_str().unwrap(),
			"--data",
			data.to_str().unwrap(),
		])
		.stdin(Stdio::null())
		.output()
		.expect("dacru ingest to run");
	(
		out.status.success(),
		format!(
			"{}{}",
			String::from_utf8_lossy(&out.stdout),
			String::from_utf8_lossy(&out.stderr)
		),
	)
}

/// Every regular file under `root`, for finding the receipt without
/// assuming its name — the docs only promise "a manifest and a receipt
/// stay behind".
fn files_under(root: &Path) -> Vec<PathBuf> {
	let mut out = Vec::new();
	let Ok(read) = std::fs::read_dir(root) else {
		return out;
	};
	for entry in read.flatten() {
		let path = entry.path();
		if path.is_dir() {
			out.extend(files_under(&path));
		} else {
			out.push(path);
		}
	}
	out
}

/// The receipt's text: the file left behind whose content mentions git.
fn receipt_text(roots: &[&Path]) -> Option<(PathBuf, String)> {
	for root in roots {
		for file in files_under(root) {
			let Ok(text) = std::fs::read_to_string(&file) else {
				continue;
			};
			let name = file
				.file_name()
				.unwrap_or_default()
				.to_string_lossy()
				.to_lowercase();
			if name.contains("receipt") || (text.contains("git") && text.contains("remote")) {
				return Some((file, text));
			}
		}
	}
	None
}

/// A dir with a clone (remote + commits + one dirty file) and one plain
/// file, ready for `dacru ingest`.
fn clone_with_dirt(work: &Path) -> (PathBuf, String) {
	let origin = work.join("origin");
	std::fs::create_dir_all(&origin).unwrap();
	git(&origin, &["init", "-q", "--bare", "-b", "main"]);
	let seed = work.join("seed");
	std::fs::create_dir_all(&seed).unwrap();
	git(&seed, &["init", "-q", "-b", "main"]);
	std::fs::write(seed.join("code.rs"), "fn main() {}\n").unwrap();
	git(&seed, &["add", "-A"]);
	git(&seed, &["commit", "-q", "-m", "one"]);
	git(&seed, &[
		"remote",
		"add",
		"origin",
		origin.to_str().unwrap(),
	]);
	git(&seed, &["push", "-q", "origin", "main"]);

	let dir = work.join("home");
	std::fs::create_dir_all(&dir).unwrap();
	git(work, &[
		"clone",
		"-q",
		origin.to_str().unwrap(),
		dir.join("project").to_str().unwrap(),
	]);
	let repo = dir.join("project");
	std::fs::write(repo.join("dirty.txt"), "not committed\n").unwrap();
	std::fs::write(dir.join("notes.txt"), "a plain file beside the repo\n").unwrap();
	let tip = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
	(dir, tip)
}

/// dacru::ingest (module doc, the seam's contract): "a git repo with
/// commits takes the native path when the node keeps repos: a bundle of
/// all refs goes to progra and the receipt's git line gains
/// `preserved=<repo-id>` (the seam grew a field, not a shape). Dirty
/// files ride the regular ingest — they're not in the bundle."
///
/// The receipt's word is only worth something if the id it names answers:
/// the cell follows `preserved=` back to the shelf and clones the repo.
#[test]
fn the_ingest_receipts_preserved_repo_answers_on_the_shelf() {
	let shelf_port = free_port();
	let node = Spawn::new(
		"blind_progra",
		"the_ingest_receipts_preserved_repo_answers_on_the_shelf",
	)
	.env("PROGRA_SOCKET", format!("127.0.0.1:{shelf_port}"))
	.start();
	// The sidecar binds the very socket the node's front door proxies
	// /progra to, so dacru's one call lands where it would on a box that
	// carries the shelf.
	let shelf = Sidecar::spawn_on(&node, shelf_port);
	node.waits_up();
	node::request(node.ports.kurji, "GET", "/", None, None);
	let cookie = node::super_cookie(&node);

	// Preflight: the front door must actually route /progra to the shelf,
	// or this cell is testing nothing but a fallback. An explicit refusal
	// here reads UNTESTABLE, not broken.
	let (status, _, raw) =
		req_json(node.ports.web, "GET", "/progra/repos", Some(&cookie), None);
	assert_eq!(
		status, 200,
		"UNTESTABLE THROUGH THE FRONT DOOR: the node did not route /progra to \
		 the shelf on PROGRA_SOCKET — dacru can only reach progra through the \
		 front door, so the preserved= seam can't be exercised:\n{raw}"
	);

	let work = node.file("work");
	std::fs::create_dir_all(&work).unwrap();
	let (dir, tip) = clone_with_dirt(&work);
	let data = node.file("dacru_data");
	std::fs::create_dir_all(&data).unwrap();

	dacru_login(&node, &data, node::SUPER.0, node::SUPER.1);
	let (ok, out) = dacru_ingest(&data, &dir);
	assert!(ok, "dacru ingest failed:\n{out}");

	let (path, text) = receipt_text(&[&data, &dir]).unwrap_or_else(|| {
		panic!("no receipt stayed behind under {data:?} or {dir:?} — ingest said:\n{out}")
	});
	assert!(
		text.contains("preserved="),
		"the receipt's git line never gained preserved= (receipt at {path:?}):\n{text}\n\
		 — ingest said —\n{out}"
	);
	let id: String = text
		.split("preserved=")
		.nth(1)
		.unwrap()
		.chars()
		.take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
		.collect();
	assert!(!id.is_empty(), "preserved= names nothing:\n{text}");

	// The id answers, its head is the clone's tip, and it clones back.
	let (status, view, raw) = req_json(
		shelf.port,
		"GET",
		&format!("/repos/{id}"),
		Some(&cookie),
		None,
	);
	assert_eq!(
		status, 200,
		"the receipt names a repo the shelf doesn't answer for:\n{raw}"
	);
	assert_eq!(
		view["refs"]["refs/heads/main"].as_str(),
		Some(tip.as_str()),
		"the preserved repo's head is not the ingested clone's tip:\n{view}"
	);
	let (status, got) = bundle_back(&shelf, &cookie, &id);
	assert_eq!(status, 200, "the preserved repo's bundle back");
	let saved = work.join("preserved.bundle");
	std::fs::write(&saved, &got).unwrap();
	let clone = work.join("preserved-clone");
	git(&work, &[
		"clone",
		"-q",
		saved.to_str().unwrap(),
		"preserved-clone",
	]);
	assert_eq!(
		git(&clone, &["rev-parse", "HEAD"]).trim(),
		tip,
		"the preserved bundle clones to a different tip"
	);
	// "Dirty files … they're not in the bundle": the uncommitted file must
	// not have ridden the shelf.
	assert!(
		!clone.join("dirty.txt").exists(),
		"an uncommitted file leaked into the preserved bundle"
	);
}

/// The same seam without progra: "Without progra (it's optional) today's
/// behavior holds: a clone with a remote is receipted (remote + commit +
/// dirty) and its bytes stay home."
#[test]
fn without_progra_the_receipt_still_accounts_for_the_clone() {
	let node = Spawn::new(
		"blind_progra",
		"without_progra_the_receipt_still_accounts_for_the_clone",
	)
	.start();
	node.waits_up();
	node::request(node.ports.kurji, "GET", "/", None, None);
	node::super_cookie(&node);

	let work = node.file("work");
	std::fs::create_dir_all(&work).unwrap();
	let (dir, tip) = clone_with_dirt(&work);
	let data = node.file("dacru_data");
	std::fs::create_dir_all(&data).unwrap();

	dacru_login(&node, &data, node::SUPER.0, node::SUPER.1);
	let (ok, out) = dacru_ingest(&data, &dir);
	assert!(ok, "dacru ingest failed:\n{out}");

	let (path, text) = receipt_text(&[&data, &dir]).unwrap_or_else(|| {
		panic!("no receipt stayed behind under {data:?} or {dir:?} — ingest said:\n{out}")
	});
	assert!(
		text.contains(&tip),
		"the receipt's git line should record the clone's commit \
		 (receipt at {path:?}):\n{text}"
	);
	assert!(
		text.contains("origin") || text.contains("remote"),
		"the receipt's git line should record the clone's remote:\n{text}"
	);
	assert!(
		!text.contains("preserved="),
		"with no shelf anywhere the receipt claims a preserved repo:\n{text}"
	);
}
