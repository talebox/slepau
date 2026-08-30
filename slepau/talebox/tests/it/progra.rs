//! **The code shelf's gate** (docs/anchor.md, the git rule's native path;
//! docs/talebox_plan.md "progra"): a real progra beside a real box, a
//! fixture repo — commits, **no remote**, the clone that dies with the
//! laptop — through the real `dacru ingest`. What must hold:
//!
//! - the receipt's git line grows `preserved=<repo-id>` — an added field,
//!   never a reshaped line — and the dirty file rides the regular ingest;
//! - the bundle lands in media as a `kept` record the pushing user owns
//!   (the birth semantic: their attic — invisible, unpublishable), held
//!   alive by progra's claim in the reference registry;
//! - the refs ride progra's dataset, and the bundle fetched back through
//!   progra's door `git clone`s with its history intact;
//! - a re-ingest is a cheerful no-op: same repo, same bundle, no new
//!   record, no new claim.
//!
//! progra runs as a **real process**, the `lanli`/`dacru` re-exec trick,
//! wearing the box's keys — and dacru reaches it through the **front
//! door**, which is this wave's routing decision proven on the wire.

use std::{
	fs,
	io::{Read, Write},
	net::TcpStream,
	path::Path,
	process::{Child, Command, Stdio},
	sync::{Arc, Mutex},
	time::Duration,
};

use serde_json::Value;

use crate::{
	ingest::{dacru_at, media_db, put, sh_git, sign_in},
	node::{self, Node, Spawn, drain, json, poll, request},
	tmp::TmpDir,
};

// ── the progra process ──────────────────────────────────────────────────

/// **Not a test** — the code shelf the suite spawns. [`progra_at`]
/// re-execs this binary filtered down to exactly this function with the
/// env set; without the env (an ordinary suite run) it passes doing
/// nothing.
#[test]
fn progra_child() {
	if std::env::var_os("IT_PROGRA").is_none() {
		return;
	}
	tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap()
		.block_on(common::node::solo(
			progra::serve::GREETING,
			progra::serve::build,
		));
	std::process::exit(0);
}

/// A running code shelf: a real child process anchoring into `box_`'s
/// media, wearing the box's keys — same keys, same box, which is what
/// lets its service token state claims at media's registry.
struct Progra {
	child: Child,
	out: Arc<Mutex<String>>,
}

impl Drop for Progra {
	fn drop(&mut self) {
		self.child.kill().ok();
		self.child.wait().ok();
	}
}

fn progra_at(box_: &Node, dir: &Path, port: u16) -> Progra {
	let exe = std::env::current_exe().expect("this test binary knows itself");
	let p = |name: &str| dir.join(name).to_string_lossy().into_owned();
	for sub in ["progra_back", "vreji_db"] {
		fs::create_dir_all(dir.join(sub)).unwrap();
	}
	let mut child = Command::new(exe)
		.args(["progra::progra_child", "--exact", "--nocapture"])
		.env("IT_PROGRA", "1")
		.env("LOG_LEVEL", "info")
		.env("PROGRA_SOCKET", format!("127.0.0.1:{port}"))
		.env("PROGRA_URL", format!("http://127.0.0.1:{port}"))
		.env("PROGRA_DB_PATH", p("progra.db.json"))
		.env("PROGRA_CACHE_PATH", p("progra.cache.json"))
		.env("PROGRA_DB_BACKUP_FOLDER", p("progra_back"))
		.env(
			"PROGRA_MEDIA_URL",
			format!("http://127.0.0.1:{}", box_.ports.media),
		)
		// The box's identity: same keys = same box — the user's cookie
		// verifies here, and progra's own claim verifies at media
		.env("K_PUBLIC", box_.dir.join("public.k"))
		.env("K_SECRET", box_.dir.join("secret.k"))
		.env("REVOKED_PATH", box_.dir.join("revoked.json"))
		// A pool and a log of its own, so nothing collides with the box's
		.env("POOL_FOLDER", p("pool"))
		.env("K_FAMILY", p("family.k"))
		.env("K_NODE", p("node.k"))
		.env("DB_PATH_LOG", p("vreji_db"))
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.expect("progra to start");
	let out = Arc::new(Mutex::new(String::new()));
	child.stdout.take().map(|pipe| drain(pipe, out.clone()));
	child.stderr.take().map(|pipe| drain(pipe, out.clone()));
	Progra { child, out }
}

/// [`node::request`], but the body comes back as bytes — a bundle is a
/// packfile, and `from_utf8_lossy` would quietly corrupt it.
fn request_bytes(port: u16, path: &str, cookie: &str) -> (u16, Vec<u8>) {
	let mut stream = poll(Duration::from_secs(30), Duration::from_millis(100), || {
		TcpStream::connect(("127.0.0.1", port)).ok()
	})
	.unwrap_or_else(|| panic!("nothing answered on {port} within 30s"));
	stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
	let req = format!(
		"GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
		X-Real-IP: 127.0.0.1\r\nCookie: {cookie}\r\n\r\n"
	);
	stream.write_all(req.as_bytes()).unwrap();
	let mut out = Vec::new();
	stream.read_to_end(&mut out).ok();
	let split = out
		.windows(4)
		.position(|w| w == b"\r\n\r\n")
		.expect("a whole response");
	let head = String::from_utf8_lossy(&out[..split]).into_owned();
	let status: u16 = head
		.split_whitespace()
		.nth(1)
		.and_then(|v| v.parse().ok())
		.unwrap_or_else(|| panic!("{path} answered garbage: {head:?}"));
	let mut body = out[split + 4..].to_vec();
	// `Connection: close` still answers chunked when the length is a
	// stream's (progra proxies media's bytes): unframe it.
	if head
		.to_ascii_lowercase()
		.contains("transfer-encoding: chunked")
	{
		let mut plain = Vec::new();
		let mut rest = body.as_slice();
		loop {
			let line_end = rest
				.windows(2)
				.position(|w| w == b"\r\n")
				.expect("a chunk size line");
			let size =
				usize::from_str_radix(String::from_utf8_lossy(&rest[..line_end]).trim(), 16)
					.expect("a hex chunk size");
			rest = &rest[line_end + 2..];
			if size == 0 {
				break;
			}
			plain.extend_from_slice(&rest[..size]);
			rest = &rest[size + 2..];
		}
		body = plain;
	}
	(status, body)
}

/// The repo's own git line off the receipt, split into fields.
fn git_line(data: &Path) -> Vec<String> {
	let run = {
		let mut dirs: Vec<_> = fs::read_dir(data.join("ingest"))
			.expect("dacru kept a manifest")
			.flatten()
			.map(|e| e.path())
			.collect();
		assert_eq!(dirs.len(), 1, "one root, one run dir: {dirs:?}");
		dirs.pop().unwrap()
	};
	let receipt = fs::read_to_string(run.join("receipt.txt")).unwrap();
	receipt
		.lines()
		.find(|l| l.starts_with("git\t"))
		.unwrap_or_else(|| panic!("no git line in the receipt:\n{receipt}"))
		.split('\t')
		.map(str::to_owned)
		.collect()
}

// ── the gate ────────────────────────────────────────────────────────────

#[test]
fn a_repo_without_a_remote_is_preserved_and_clones_back_whole() {
	let progra_port = node::free_port();
	let mut box_ = Spawn::new("progra", "roundtrip")
		.env("PROGRA_SOCKET", format!("127.0.0.1:{progra_port}"))
		.start();
	let cookie = node::super_admin(&box_, "john12", "john12");
	let scratch = TmpDir::new("progra", "roundtrip_home");
	let shelf = progra_at(&box_, &scratch.join("progra"), progra_port);
	// The shelf turns itself off for the whole run on the first refusal, so
	// the walk must not race progra's own bind: wait for the door to answer
	poll(Duration::from_secs(30), Duration::from_millis(100), || {
		let (status, _) =
			request(box_.ports.web, "GET", "/progra/repos", None, Some(&cookie));
		(status == 200).then_some(())
	})
	.expect("progra answers through the front door");

	// The fixture: a plain file, and the repo the rule was written for —
	// two commits, no remote, one dirty file
	let root = scratch.join("home");
	put(&root, "notes.txt", b"kept beside the repo\n");
	let proj = root.join("proj");
	put(&root, "proj/readme.md", b"# proj\n");
	sh_git(&proj, &["init"]);
	sh_git(&proj, &["add", "-A"]);
	sh_git(&proj, &["commit", "-m", "first"]);
	put(&root, "proj/main.rs", b"fn main() {}\n");
	sh_git(&proj, &["add", "-A"]);
	sh_git(&proj, &["commit", "-m", "second"]);
	let commit = sh_git(&proj, &["rev-parse", "HEAD"]);
	fs::write(proj.join("main.rs"), b"fn main() { /* dirty */ }\n").unwrap();
	let root = root.canonicalize().unwrap();

	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");
	assert!(
		out.contains("Kept 1 repos safe on your node."),
		"the shelf says what it kept:\n{out}\n— progra said —\n{}",
		shelf.out.lock().unwrap()
	);

	// The receipt: the same git line shape, plus the one added field
	let line = git_line(&data);
	assert_eq!(&line[..2], &["git".to_string(), "proj".to_string()]);
	assert_eq!(line[3], "", "no remote — that's the repo the rule saves");
	assert_eq!(line[4], commit);
	assert_eq!(line[5], "dirty=1");
	let repo_id = line[6]
		.strip_prefix("preserved=")
		.unwrap_or_else(|| panic!("the git line names its repo: {line:?}"))
		.to_owned();

	// The refs rode progra's dataset — read through the front door, as a
	// browser would
	let repo_of = |box_: &Node| -> Value {
		let (status, res) = request(
			box_.ports.web,
			"GET",
			&format!("/progra/repos/{repo_id}"),
			None,
			Some(&cookie),
		);
		assert_eq!(status, 200, "the repo answers its owner:\n{res}");
		json(&res)
	};
	let repo = repo_of(&box_);
	assert_eq!(repo["name"], "proj");
	assert_eq!(
		repo["refs"]["refs/heads/main"].as_str(),
		Some(commit.as_str()),
		"the refs are the bundle header's: {repo}"
	);
	let bundle_b3 = repo["bundle"]
		.as_str()
		.expect("the repo names its bundle")
		.to_owned();

	// The bundle back through progra's door, and the history intact:
	// `git clone` on the saved file round-trips
	let (status, bytes) = request_bytes(
		box_.ports.web,
		&format!("/progra/repos/{repo_id}/bundle"),
		&cookie,
	);
	assert_eq!(status, 200, "the bundle streams back");
	assert_eq!(
		blake3::hash(&bytes).to_hex().to_string(),
		bundle_b3,
		"byte for byte the bundle the shelf pushed"
	);
	let saved = scratch.join("proj.bundle");
	fs::write(&saved, &bytes).unwrap();
	let cloned = scratch.join("cloned");
	sh_git(&scratch, &[
		"clone",
		&saved.to_string_lossy(),
		&cloned.to_string_lossy(),
	]);
	assert_eq!(
		sh_git(&cloned, &["rev-parse", "HEAD"]),
		commit,
		"the clone lands on the very commit the laptop held"
	);
	assert_eq!(
		sh_git(&cloned, &["rev-list", "--count", "HEAD"]),
		"2",
		"…with the whole history behind it"
	);
	assert_eq!(
		fs::read(cloned.join("main.rs")).unwrap(),
		b"fn main() {}\n",
		"the committed content, not the dirty edit"
	);

	// Re-ingest: idempotent end to end — same repo, same bundle, nothing
	// re-created
	let (ok, out) = dacru_at(&data, &root).wait_out();
	assert!(ok, "the second ingest finishes clean:\n{out}");
	let line = git_line(&data);
	assert_eq!(
		line[6],
		format!("preserved={repo_id}"),
		"the same repo answers the same walk"
	);
	let again = repo_of(&box_);
	assert_eq!(again["bundle"], repo["bundle"], "no second bundle");
	assert_eq!(
		again["updated"], repo["updated"],
		"a duplicate push moves nothing"
	);
	let (status, res) =
		request(box_.ports.web, "GET", "/progra/repos", None, Some(&cookie));
	assert_eq!(status, 200);
	assert_eq!(
		json(&res).as_array().map(Vec::len),
		Some(1),
		"one repo, however many ingests:\n{res}"
	);

	// The anchor's half, off the spine: the bundle is ONE kept record the
	// pushing user owns, held by progra's one claim
	box_.shut_down();
	let db = media_db(&box_);
	let bundles: Vec<&Value> = db["media"]
		.as_array()
		.unwrap()
		.iter()
		.filter(|r| r["meta"]["b3"] == serde_json::json!(bundle_b3))
		.collect();
	assert_eq!(bundles.len(), 1, "one record per bundle, ever");
	let record = bundles[0];
	assert_eq!(
		record["tier"], "kept",
		"the bundle lives in the pusher's attic: {record}"
	);
	assert_eq!(record["name"], "proj.bundle");
	let record_id = record["id"].as_str().unwrap();
	assert!(
		db["by_owner"]["john12"]
			.as_array()
			.unwrap()
			.iter()
			.any(|v| v == record_id),
		"the pushing user owns their bundle"
	);
	let claims = db["claims"].as_object().expect("the registry rode along");
	assert_eq!(
		claims.len(),
		1,
		"one claim, however many ingests: {claims:?}"
	);
	let sources = claims[record_id]
		.as_array()
		.unwrap_or_else(|| panic!("the claim points at the bundle's record: {claims:?}"));
	assert_eq!(sources.len(), 1);
	assert_eq!(sources[0]["service"], "progra");
	assert_eq!(
		sources[0]["id"].as_str(),
		Some(repo_id.as_str()),
		"…and names the repo that holds it"
	);
}
