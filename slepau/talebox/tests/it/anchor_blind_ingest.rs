//! Blind hunt: the ingest and the attic (docs/anchor.md M1–M7).
//!
//! Authored under the blind rule (AGENTS.md, "The blind rule") — from the
//! doc's promises and the harness API only, never from the media/dacru
//! implementations. Every cell asserts what the contract SHOULD deliver; a
//! red one is a finding, not a broken test.
//!
//! The contract read for these cells: `docs/anchor.md` (the ingest, the
//! spine, the tiers, the tree/undo doors, the attic web door), `docs/dacru.md`
//! (the loading dock), and the ingest wire I reverse-engineered black-box from
//! the shipped `dacru ingest` (POST `/kurji/ingest/have {hashes}` →
//! `{missing}`, `/kurji/ingest/tree {host,root,entries}`,
//! `/kurji/ingest/blobs`) plus the tree doors the kurji island's Attic/Filing
//! rooms document (`GET /kurji/tree/{id}` / `/list` / `/lookup`,
//! `GET /kurji/blob/{64hex}[/thumb]`, `POST /kurji/tree/{mkdir,link,mv,undo}`).
//!
//! The node is driven through [`crate::node`]; the real `dacru` binary is
//! driven as a black box (its `--help` surface only). Cells that need it call
//! [`crate::dacru::dacru_bin`], which builds this run's own binary on demand
//! when it is missing.

#![allow(dead_code)]

use std::{
	io::{Read, Write},
	net::TcpStream,
	path::{Component, Path, PathBuf},
	process::{Command, Stdio},
	time::{Duration, SystemTime},
};

use serde_json::{Value, json as jval};

use crate::node::{self, Node, json as parse_body, request};

// ── the node's media doors, as HTTP ──────────────────────────────────────

fn m_get(b: &Node, cookie: &str, path: &str) -> (u16, String) {
	request(b.ports.kurji, "GET", path, None, Some(cookie))
}

fn m_post(b: &Node, cookie: &str, path: &str, body: &Value) -> (u16, String) {
	request(
		b.ports.kurji,
		"POST",
		path,
		Some(&body.to_string()),
		Some(cookie),
	)
}

/// The raw response body of a media GET, past the headers.
fn body_of(res: &str) -> &str { res.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("") }

/// One child of a tree entry by name, or `None` on 404.
fn child(b: &Node, cookie: &str, id: &str, name: &str) -> Option<Value> {
	let (s, r) = m_get(b, cookie, &format!("/tree/{id}/lookup?name={name}"));
	(s == 200).then(|| parse_body(&r))
}

/// The listing of a tree entry.
fn list(b: &Node, cookie: &str, id: &str) -> Value {
	let (s, r) = m_get(b, cookie, &format!("/tree/{id}/list"));
	assert_eq!(s, 200, "listing {id}:\n{r}");
	parse_body(&r)
}

/// The single ingested host under `hosts/` (one machine per test).
fn host_id(b: &Node, cookie: &str) -> String {
	let hosts = child(b, cookie, "root", "hosts")
		.expect("`hosts/` must exist after an ingest — the provenance root");
	let hid = hosts["id"].as_str().unwrap();
	let listing = list(b, cookie, hid);
	listing["entries"][0]["id"]
		.as_str()
		.expect("exactly one host directory after one machine's ingest")
		.to_owned()
}

/// Walk an absolute path down the host mirror; the entry it lands on, or None.
fn under_host(b: &Node, cookie: &str, abs: &Path) -> Option<Value> {
	let mut cur = host_id(b, cookie);
	let mut last = None;
	for comp in abs.components() {
		let name = match comp {
			Component::Normal(s) => s.to_str().unwrap().to_owned(),
			Component::RootDir => continue,
			_ => continue,
		};
		let e = child(b, cookie, &cur, &name)?;
		cur = e["id"].as_str().unwrap().to_owned();
		last = Some(e);
	}
	last
}

/// The `tree/` root's id, materialized if this is its first write. The doc
/// promises `tree/` as a writable root; the door addresses it by the
/// tree-relative path (`parent: ""`), which the filing room uses.
fn tree_mkdir(b: &Node, cookie: &str, parent: &str, name: &str) -> (u16, Value) {
	let (s, r) = m_post(
		b,
		cookie,
		"/tree/mkdir",
		&jval!({ "parent": parent, "name": name }),
	);
	(s, parse_body(&r))
}

// ── the dacru binary, as a black box ─────────────────────────────────────

/// Run a dacru subcommand to completion, combined output back.
fn run_dacru(data: &Path, args: &[&str], stdin: Option<&str>) -> (bool, String) {
	let mut cmd = Command::new(crate::dacru::dacru_bin());
	cmd
		.arg("--data")
		.arg(data)
		.args(args)
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.stdin(if stdin.is_some() {
			Stdio::piped()
		} else {
			Stdio::null()
		});
	let mut child = cmd.spawn().expect("dacru should start");
	if let Some(s) = stdin {
		child.stdin.take().unwrap().write_all(s.as_bytes()).unwrap();
	}
	let out = child.wait_with_output().expect("dacru should finish");
	let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
	text.push_str(&String::from_utf8_lossy(&out.stderr));
	(out.status.success(), text)
}

/// The lookup must answer with the binary *this run* built. A scratch
/// `CARGO_TARGET_DIR` is the only cheap way to tell the two apart: the
/// default dir is shared by every run in the tree, so there is nothing to
/// pin there. A lookup that climbs the ancestors instead of reading the
/// run's own profile dir answers with the *main checkout's* binary here,
/// and every cell in this module then reads green off another run's build.
#[test]
fn the_dacru_binary_comes_from_this_runs_target_dir() {
	let Some(dir) = std::env::var_os("CARGO_TARGET_DIR") else {
		return; // no scratch dir: this run's build dir is the only one
	};
	let target = std::fs::canonicalize(&dir).expect("CARGO_TARGET_DIR resolves");
	let bin =
		std::fs::canonicalize(crate::dacru::dacru_bin()).expect("the dacru binary exists");
	assert!(
		bin.starts_with(&target),
		"the dacru this run drives must come from its own target dir \
		 {target:?}, but the lookup answered {bin:?}"
	);
}

/// …and it must answer with the binary those sources *built*: a presence
/// check (`is_file`) hands back the build of a tree that has since moved,
/// and every cell here then reads green off a client nobody has. Cargo
/// decides freshness by mtime, so a nudge with the bytes untouched is an
/// edit as far as the lookup is concerned — and the next lookup must hand
/// back a binary cargo rebuilt after that.
#[test]
fn the_dacru_binary_is_rebuilt_when_its_sources_move() {
	// `main.rs` is the bin target's own source (`lib.rs` and its modules are
	// the library this test binary links), so nudging it dirties exactly the
	// binary the suite drives — the next run's compile does not relink.
	let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dacru/src/main.rs");
	// The binary first, so the nudge lands after it: "older than the source"
	// then means stale, not missing.
	crate::dacru::dacru_bin();
	std::fs::File::options()
		.append(true)
		.open(&src)
		.expect("the dacru source is writable")
		.set_modified(SystemTime::now())
		.expect("the source takes a new mtime");
	let bin = crate::dacru::dacru_bin();
	let (bin_at, src_at) = (
		std::fs::metadata(&bin).unwrap().modified().unwrap(),
		std::fs::metadata(&src).unwrap().modified().unwrap(),
	);
	assert!(
		bin_at > src_at,
		"{bin:?} is older than {src:?}: the lookup answered with a stale \
		 build instead of asking cargo"
	);
}

/// The key-first invite `--family` reads: the box's root public key (32
/// raw bytes at `root.pub`) hex-encoded, and its door, so a fresh data dir
/// with no cached record and no `TALEBOX_DIRECTORY` boots the record from
/// the box itself.
fn family_invite(box_: &Node) -> String {
	let root = std::fs::read(box_.file("root.pub")).expect("the box's root.pub");
	serde_json::json!({ "root": hex::encode(root), "at": box_.door() }).to_string()
}

/// A dacru data dir signed in to `box_`'s front door as its super admin.
fn dacru_login(box_: &Node) -> PathBuf {
	let data = box_.file("dacru");
	std::fs::create_dir_all(&data).unwrap();
	let family = family_invite(box_);
	// The super pair, once (docs/dedup_2026-08-30.md 2.21): the name as the
	// argument, the password down the pipe.
	let (ok, out) = run_dacru(
		&data,
		&["login", node::SUPER.0, "--family", &family],
		Some(&format!("{}\n", node::SUPER.1)),
	);
	assert!(ok, "dacru login:\n{out}");
	data
}

/// Ingest `dir` through the real dacru pipeline; the combined output.
fn dacru_ingest(data: &Path, dir: &Path) -> String {
	let (ok, out) = run_dacru(data, &["ingest", dir.to_str().unwrap()], None);
	assert!(ok, "dacru ingest {}:\n{out}", dir.display());
	out
}

/// A fresh source dir under the box, canonical so its tree path is stable.
fn src_dir(box_: &Node, name: &str) -> PathBuf {
	let dir = box_.file(name);
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::canonicalize(&dir).unwrap()
}

fn b3(bytes: &[u8]) -> String { blake3::hash(bytes).to_hex().to_string() }

// ── a minimal websocket client, for the tier-gated views ─────────────────
//
// kurji's counter views ride `/stream`, not an HTTP door, and no ws client is
// a dev-dependency — so this is the same handshake+frame the harness's
// `request` is for HTTP: enough to ask one resource and read one answer.

fn ws_view(port: u16, cookie: &str, resource: &str) -> Value {
	let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect ws");
	s.set_read_timeout(Some(Duration::from_secs(10))).ok();
	let handshake = format!(
		"GET /stream HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\n\
		 Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
		 Sec-WebSocket-Version: 13\r\nX-Real-IP: 127.0.0.1\r\nCookie: {cookie}\r\n\r\n"
	);
	s.write_all(handshake.as_bytes()).unwrap();
	// Read past the 101 response headers.
	let mut buf = Vec::new();
	let mut byte = [0u8; 1];
	loop {
		if s.read(&mut byte).unwrap_or(0) == 0 {
			panic!("ws handshake closed early");
		}
		buf.push(byte[0]);
		if buf.ends_with(b"\r\n\r\n") {
			break;
		}
	}
	assert!(
		String::from_utf8_lossy(&buf).contains("101"),
		"ws upgrade refused:\n{}",
		String::from_utf8_lossy(&buf)
	);

	ws_send_text(
		&mut s,
		&jval!({ "resource": resource, "id": 1 }).to_string(),
	);

	// Read frames until the reply for our resource lands.
	for _ in 0..10 {
		let Some((opcode, payload)) = ws_read_frame(&mut s) else {
			break;
		};
		if opcode == 0x1 {
			let msg: Value = serde_json::from_slice(&payload).unwrap_or(Value::Null);
			if msg["resource"] == jval!(resource) {
				assert_eq!(msg["type"], jval!("Ok"), "the view was refused:\n{msg}");
				let inner = msg["value"].as_str().unwrap_or("null");
				return serde_json::from_str(inner).unwrap_or(Value::Null);
			}
		}
	}
	panic!("no ws reply for {resource:?}");
}

fn ws_send_text(s: &mut TcpStream, text: &str) {
	let data = text.as_bytes();
	let mask = [0x37u8, 0xfa, 0x21, 0x3d];
	let mut frame = vec![0x81u8];
	assert!(data.len() < 126, "test frames are small");
	frame.push(0x80 | data.len() as u8);
	frame.extend_from_slice(&mask);
	for (i, b) in data.iter().enumerate() {
		frame.push(b ^ mask[i % 4]);
	}
	s.write_all(&frame).unwrap();
}

fn ws_read_frame(s: &mut TcpStream) -> Option<(u8, Vec<u8>)> {
	let mut hdr = [0u8; 2];
	s.read_exact(&mut hdr).ok()?;
	let opcode = hdr[0] & 0x0f;
	let mut len = (hdr[1] & 0x7f) as usize;
	if len == 126 {
		let mut ext = [0u8; 2];
		s.read_exact(&mut ext).ok()?;
		len = u16::from_be_bytes(ext) as usize;
	} else if len == 127 {
		let mut ext = [0u8; 8];
		s.read_exact(&mut ext).ok()?;
		len = u64::from_be_bytes(ext) as usize;
	}
	let mut payload = vec![0u8; len];
	s.read_exact(&mut payload).ok()?;
	Some((opcode, payload))
}

// ═══════════════════════════════════════════════════════════════════════
// Cells
// ═══════════════════════════════════════════════════════════════════════

/// PROMISE (anchor §ingest, step 3): "POST a batch of hashes, get back the
/// missing set." The door must report exactly what it lacks — a present hash
/// absent from `missing`, an unknown one in it.
#[test]
fn have_protocol_answers_exactly_the_missing_set() {
	let box_ = node::founded("anchor_have", "have", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "have_src");
	std::fs::write(dir.join("a.txt"), b"present-bytes").unwrap();
	dacru_ingest(&data, &dir);

	let present = b3(b"present-bytes");
	let absent = "1".repeat(64);
	let (s, r) = m_post(
		&box_,
		&cookie,
		"/ingest/have",
		&jval!({ "hashes": [present, absent] }),
	);
	assert_eq!(s, 200, "have:\n{r}");
	let missing = parse_body(&r)["missing"].clone();
	assert_eq!(
		missing,
		jval!([absent]),
		"have must return exactly the hashes the node lacks — the present one \
		 must not appear, the unknown one must"
	);
}

/// PROMISE (anchor M1 gate): "ingest a real home dir twice — second run
/// near-zero wire". The second run must find every blob already present.
#[test]
fn a_second_ingest_carries_almost_nothing() {
	let box_ = node::founded("anchor_twice", "twice", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "twice_src");
	std::fs::write(dir.join("one.txt"), b"one").unwrap();
	std::fs::write(dir.join("two.txt"), b"two").unwrap();
	dacru_ingest(&data, &dir);
	dacru_ingest(&data, &dir);

	let (s, r) = m_post(
		&box_,
		&cookie,
		"/ingest/have",
		&jval!({ "hashes": [b3(b"one"), b3(b"two")] }),
	);
	assert_eq!(s, 200, "have:\n{r}");
	assert_eq!(
		parse_body(&r)["missing"],
		jval!([]),
		"after two ingests the node holds every blob — the second run's wire \
		 is near-zero because nothing is missing"
	);
}

/// PROMISE (anchor §spine, "hardlink semantics, content stored once" +
/// dedup): two files of identical content dedup to one blob, but the tree
/// keeps both names.
#[test]
fn identical_files_dedup_to_one_blob_two_names() {
	let box_ = node::founded("anchor_dedup", "dedup", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "dedup_src");
	std::fs::write(dir.join("a.txt"), b"same content").unwrap();
	std::fs::write(dir.join("b.txt"), b"same content").unwrap();
	dacru_ingest(&data, &dir);

	let a = under_host(&box_, &cookie, &dir.join("a.txt")).expect("a.txt in tree");
	let b = under_host(&box_, &cookie, &dir.join("b.txt")).expect("b.txt in tree");
	assert_eq!(
		a["blake3"], b["blake3"],
		"two identical files must reference the same content address"
	);
	assert_ne!(a["id"], b["id"], "…but they are two distinct named entries");

	let (_, r) = m_post(
		&box_,
		&cookie,
		"/ingest/have",
		&jval!({ "hashes": [b3(b"same content")] }),
	);
	assert_eq!(
		parse_body(&r)["missing"],
		jval!([]),
		"the shared content is stored once and present"
	);
}

/// PROMISE (anchor §spine): "`hosts/<host>/…` — provenance trees, one per
/// ingested machine, mirroring its real paths." The absolute path of an
/// ingested file must be walkable under `hosts/`.
#[test]
fn the_provenance_tree_mirrors_the_machine_paths() {
	let box_ = node::founded("anchor_hosts", "hosts", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "hosts_src");
	std::fs::create_dir_all(dir.join("deep/nested")).unwrap();
	std::fs::write(dir.join("deep/nested/leaf.txt"), b"leaf").unwrap();
	dacru_ingest(&data, &dir);

	let leaf = under_host(&box_, &cookie, &dir.join("deep/nested/leaf.txt"));
	let leaf = leaf.expect("the leaf must be reachable by its real path under hosts/");
	assert_eq!(leaf["kind"], jval!("file"));
	assert_eq!(leaf["blake3"], jval!(b3(b"leaf")));
}

/// PROMISE (anchor §ingest, ladder step "named-reproducible"): reproducible
/// dirs (`node_modules`, …) are "skipped with a receipt line each" — the
/// bytes never reach the node.
#[test]
fn reproducible_dirs_are_skipped_and_their_bytes_never_land() {
	let box_ = node::founded("anchor_skip", "skip", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "skip_src");
	std::fs::write(dir.join("keep.txt"), b"keep me").unwrap();
	std::fs::create_dir_all(dir.join("node_modules/pkg")).unwrap();
	let junk = b"reproducible junk that must not be uploaded";
	std::fs::write(dir.join("node_modules/pkg/index.js"), junk).unwrap();
	let out = dacru_ingest(&data, &dir);

	// The receipt names the skip.
	let receipt = std::fs::read_dir(data.join("ingest"))
		.unwrap()
		.filter_map(|e| e.ok())
		.map(|e| e.path().join("receipt.txt"))
		.find(|p| p.exists())
		.expect("a receipt is written");
	let text = std::fs::read_to_string(&receipt).unwrap();
	assert!(
		text.contains("node_modules"),
		"the receipt must account for the skipped node_modules:\n{text}\n\
		 (ingest said:\n{out})"
	);

	// The bytes never reached the node.
	let (_, r) = m_post(
		&box_,
		&cookie,
		"/ingest/have",
		&jval!({ "hashes": [b3(junk)] }),
	);
	assert_eq!(
		parse_body(&r)["missing"],
		jval!([b3(junk)]),
		"a reproducible-skipped file's bytes must be absent from the node"
	);
}

/// PROMISE (anchor §ingest, "git rule"): a clone with a remote is skipped as
/// reproducible — "record `remote + commit + dirty diff` in the receipt, skip
/// the bytes."
#[test]
fn the_git_rule_records_the_remote_and_skips_the_bytes() {
	if Command::new("git").arg("--version").output().is_err() {
		eprintln!("git not on PATH — skipping the git-rule cell");
		return;
	}
	let box_ = node::founded("anchor_git", "git", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "git_src");
	let repo = dir.join("repo");
	std::fs::create_dir_all(&repo).unwrap();
	let git = |args: &[&str]| {
		Command::new("git")
			.current_dir(&repo)
			.args(args)
			.output()
			.unwrap();
	};
	git(&["init", "-q"]);
	git(&["config", "user.email", "t@t"]);
	git(&["config", "user.name", "t"]);
	let tracked = b"committed source bytes";
	std::fs::write(repo.join("main.rs"), tracked).unwrap();
	git(&["add", "-A"]);
	git(&["commit", "-qm", "one"]);
	git(&["remote", "add", "origin", "https://example.com/repo.git"]);
	dacru_ingest(&data, &dir);

	let receipt = std::fs::read_dir(data.join("ingest"))
		.unwrap()
		.filter_map(|e| e.ok())
		.map(|e| e.path().join("receipt.txt"))
		.find(|p| p.exists())
		.expect("a receipt is written");
	let text = std::fs::read_to_string(&receipt).unwrap();
	assert!(
		text.contains("https://example.com/repo.git"),
		"the receipt must record the git remote:\n{text}"
	);
	assert!(
		text.lines().any(|l| l.starts_with("git")),
		"the receipt must carry a git line for the clone:\n{text}"
	);

	let (_, r) = m_post(
		&box_,
		&cookie,
		"/ingest/have",
		&jval!({ "hashes": [b3(tracked)] }),
	);
	assert_eq!(
		parse_body(&r)["missing"],
		jval!([b3(tracked)]),
		"the git rule skips the tracked bytes — they must not land on the node"
	);
}

/// PROMISE (anchor M1 gate): "the receipt accounts for every skipped byte."
/// The receipt's total must equal the sum of its per-skip byte sizes.
#[test]
fn the_receipt_accounts_for_every_skipped_byte() {
	let box_ = node::founded("anchor_receipt", "receipt", &[]);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "receipt_src");
	std::fs::create_dir_all(dir.join("node_modules/x")).unwrap();
	std::fs::write(dir.join("node_modules/x/a.js"), b"0123456789").unwrap();
	std::fs::create_dir_all(dir.join(".cache")).unwrap();
	std::fs::write(dir.join(".cache/b"), b"abcde").unwrap();
	std::fs::write(dir.join("real.txt"), b"real").unwrap();
	dacru_ingest(&data, &dir);

	let receipt = std::fs::read_dir(data.join("ingest"))
		.unwrap()
		.filter_map(|e| e.ok())
		.map(|e| e.path().join("receipt.txt"))
		.find(|p| p.exists())
		.expect("a receipt is written");
	let text = std::fs::read_to_string(&receipt).unwrap();

	let mut sum: u64 = 0;
	let mut total: Option<u64> = None;
	for line in text.lines() {
		let cols: Vec<&str> = line.split('\t').collect();
		match cols.first() {
			Some(&"skip") => {
				if let Some(n) = cols.last().and_then(|v| v.parse::<u64>().ok()) {
					sum += n;
				}
			},
			Some(&"git") => {
				if let Some(n) = cols.get(2).and_then(|v| v.parse::<u64>().ok()) {
					sum += n;
				}
			},
			Some(&"total") => {
				total = cols.get(1).and_then(|v| v.parse::<u64>().ok());
			},
			_ => {},
		}
	}
	let total = total.unwrap_or_else(|| panic!("a total line:\n{text}"));
	assert_eq!(
		total, sum,
		"the receipt's total skipped bytes must equal the sum of its skip \
		 lines:\n{text}"
	);
}

/// PROMISE (anchor §seam census, "Receipts are bytes"): "a receipt … an
/// immutable blob in the anchor, a tree entry under `hosts/<host>/.receipts/`
/// … browsable through the mount." After an ingest the receipt must be
/// visible in the attic under the host's `.receipts/`.
#[test]
fn receipts_converge_into_the_attic_as_tree_entries() {
	let box_ = node::founded("anchor_rcpt_tree", "rcpt_tree", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "rcpt_src");
	std::fs::create_dir_all(dir.join("node_modules")).unwrap();
	std::fs::write(dir.join("node_modules/x.js"), b"junk").unwrap();
	std::fs::write(dir.join("real.txt"), b"real").unwrap();
	dacru_ingest(&data, &dir);

	let hid = host_id(&box_, &cookie);
	let receipts = child(&box_, &cookie, &hid, ".receipts");
	assert!(
		receipts.is_some(),
		"the receipt must converge into the attic as a tree entry under \
		 hosts/<host>/.receipts/ (seam census: 'Receipts are bytes'), \
		 browsable through the mount — it was not found"
	);
}

/// PROMISE (anchor §tiers + M0c/M2b gates, `docs/kurji.md`'s seam 1):
/// ingested files land off the counter (`arrival {how: ingest}`, no hand
/// involved) — "invisible to the counter's views", and "the gallery still
/// never shows them." The counter's own question is the `added by hand`
/// starter (`Arrival(Drop) | Counted(true)`, [`DB::starter_set`]), and it
/// must answer empty even though the blobs are present. The room's floor
/// (the home view, `root`) is everything, so the same records are in its
/// answer: off the counter is not out of the box.
#[test]
fn ingested_files_stay_off_the_counter() {
	let box_ = node::founded("anchor_tier", "tier", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "tier_src");
	std::fs::write(dir.join("photo1.txt"), b"photo one bytes").unwrap();
	std::fs::write(dir.join("photo2.txt"), b"photo two bytes").unwrap();
	dacru_ingest(&data, &dir);

	// The blobs are really here…
	let (_, r) = m_post(
		&box_,
		&cookie,
		"/ingest/have",
		&jval!({ "hashes": [b3(b"photo one bytes"), b3(b"photo two bytes")] }),
	);
	assert_eq!(parse_body(&r)["missing"], jval!([]), "blobs landed");

	// …the views list names the floor and the counter's own question…
	let list = ws_view(box_.ports.kurji, &cookie, "views");
	let views = list.as_array().cloned().unwrap_or_default();
	let id_of = |wanted: &str| -> String {
		views
			.iter()
			.find(|v| v["name"] == jval!(wanted))
			.unwrap_or_else(|| panic!("no view named {wanted}: {list}"))["id"]
			.as_str()
			.unwrap()
			.to_string()
	};
	let home = views
		.iter()
		.find(|v| v["root"] == jval!(true))
		.unwrap_or_else(|| panic!("the views list names no home view: {list}"))["id"]
		.as_str()
		.unwrap()
		.to_string();

	// …and the counter's own question shows none of them.
	let counter = ws_view(
		box_.ports.kurji,
		&cookie,
		&format!("views/{}/paged", id_of("added by hand")),
	);
	let rows = counter["data"].as_array().cloned().unwrap_or_default();
	assert!(
		rows.is_empty(),
		"ingested files are off the counter and must not answer the counter's \
		 own question, but its page returned {} row(s): {counter}",
		rows.len()
	);

	// The room's floor holds them — off the counter, not out of the box.
	let floor = ws_view(box_.ports.kurji, &cookie, &format!("views/{home}/paged"));
	let rows = floor["data"].as_array().cloned().unwrap_or_default();
	let hashes: Vec<&str> = rows
		.iter()
		.filter_map(|r| r["meta"]["b3"].as_str())
		.collect();
	for bytes in [b"photo one bytes".as_slice(), b"photo two bytes"] {
		let hex = b3(bytes);
		assert!(
			hashes.contains(&hex.as_str()),
			"the home view answers every describable record, the attic \
			 included — {hex} is missing from its page: {floor}"
		);
	}
}

/// PROMISE (anchor §mount): "`hosts/` — read-only". Machine-written; a human
/// cannot mkdir/link/mv into it.
#[test]
fn the_hosts_root_is_read_only() {
	let box_ = node::founded("anchor_ro", "ro", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "ro_src");
	std::fs::write(dir.join("f.txt"), b"f").unwrap();
	dacru_ingest(&data, &dir);

	let hid = host_id(&box_, &cookie);
	let (s, r) = m_post(
		&box_,
		&cookie,
		"/tree/mkdir",
		&jval!({ "parent": hid, "name": "intruder" }),
	);
	assert_eq!(
		s, 403,
		"mkdir into hosts/ must be refused — it is machine-written, \
		 read-only to humans:\n{r}"
	);
}

/// PROMISE (anchor §spine, mv table): "`mv`/rename … the id is the route" and
/// "`EntryId` — the inode. Stable across renames." Moving and renaming a tree
/// entry must not change its id; moving a folder into itself is refused.
#[test]
fn an_entry_id_is_stable_across_mv_and_rename() {
	let box_ = node::founded("anchor_mv", "mv", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "mv_src");
	std::fs::write(dir.join("orig.txt"), b"movable").unwrap();
	dacru_ingest(&data, &dir);
	let hash = b3(b"movable");

	// Build tree/A and tree/B, put a file in A.
	let (s, a) = tree_mkdir(&box_, &cookie, "", "A");
	assert_eq!(s, 200, "mkdir tree/A:\n{a}");
	let (s, _b) = tree_mkdir(&box_, &cookie, "", "B");
	assert_eq!(s, 200, "mkdir tree/B");
	let (s, linked) = m_post(
		&box_,
		&cookie,
		"/tree/link",
		&jval!({ "parent": "A", "name": "k.txt", "blake3": hash }),
	);
	let linked = parse_body(&linked);
	assert_eq!(s, 200, "link into tree/A:\n{linked}");
	let fid = linked["id"].as_str().unwrap().to_owned();

	// Move to B, then rename in place.
	let (s, mv) = m_post(
		&box_,
		&cookie,
		"/tree/mv",
		&jval!({ "id": fid, "new_parent": "B" }),
	);
	assert_eq!(s, 200, "mv to tree/B:\n{}", parse_body(&mv));
	assert_eq!(
		parse_body(&mv)["id"].as_str(),
		Some(fid.as_str()),
		"the id must survive the move — it is the route"
	);
	let (s, rn) = m_post(
		&box_,
		&cookie,
		"/tree/mv",
		&jval!({ "id": fid, "new_parent": "B", "new_name": "renamed.txt" }),
	);
	assert_eq!(s, 200, "rename:\n{}", parse_body(&rn));
	assert_eq!(
		parse_body(&rn)["id"].as_str(),
		Some(fid.as_str()),
		"the id must survive the rename"
	);

	// A folder into itself is refused, not silently looped.
	let aid = a["id"].as_str().unwrap();
	let (s, r) = m_post(
		&box_,
		&cookie,
		"/tree/mv",
		&jval!({ "id": aid, "new_parent": "A" }),
	);
	assert_eq!(
		s,
		409,
		"moving a folder into itself must be refused:\n{}",
		parse_body(&r)
	);
}

/// PROMISE (anchor M5 + §persistence, "the op-log that lets a human undo a
/// `tree/` move"): a move undoes, and the undo is itself on the log — undoing
/// the undo redoes the move.
#[test]
fn undo_reverses_a_move_and_is_itself_undoable() {
	let box_ = node::founded("anchor_undo", "undo", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "undo_src");
	std::fs::write(dir.join("o.txt"), b"undoable").unwrap();
	dacru_ingest(&data, &dir);
	let hash = b3(b"undoable");

	let (_, a) = tree_mkdir(&box_, &cookie, "", "A");
	let aid = a["id"].as_str().unwrap().to_owned();
	tree_mkdir(&box_, &cookie, "", "B");
	let linked = parse_body(
		&m_post(
			&box_,
			&cookie,
			"/tree/link",
			&jval!({ "parent": "A", "name": "k.txt", "blake3": hash }),
		)
		.1,
	);
	let fid = linked["id"].as_str().unwrap().to_owned();

	let (_, mv) = m_post(
		&box_,
		&cookie,
		"/tree/mv",
		&jval!({ "id": fid, "new_parent": "B" }),
	);
	let mv = parse_body(&mv);
	let mv_seqs = mv["seqs"].clone();

	// After the move, A is empty and B has it.
	let a_after = list(&box_, &cookie, &aid);
	assert_eq!(
		a_after["entries"].as_array().unwrap().len(),
		0,
		"the file left A on the move"
	);

	// Undo the move.
	let (s, un) = m_post(&box_, &cookie, "/tree/undo", &jval!({ "seqs": mv_seqs }));
	let un = parse_body(&un);
	assert_eq!(s, 200, "undo the move:\n{un}");
	let a_restored = list(&box_, &cookie, &aid);
	assert_eq!(
		a_restored["entries"].as_array().unwrap().len(),
		1,
		"undo must put the file back in A:\n{a_restored}"
	);

	// The undo is itself undoable — redo the move.
	let redo_seqs = un["seqs"].clone();
	let (s, re) = m_post(&box_, &cookie, "/tree/undo", &jval!({ "seqs": redo_seqs }));
	assert_eq!(s, 200, "undo the undo:\n{}", parse_body(&re));
	let a_redone = list(&box_, &cookie, &aid);
	assert_eq!(
		a_redone["entries"].as_array().unwrap().len(),
		0,
		"undoing the undo must redo the move — A empty again:\n{a_redone}"
	);
}

/// PROMISE (anchor M5 + "undo is a lie exactly when it matters"): undo must
/// answer honestly, not silently succeed, for changes it cannot make — an
/// empty request and a seq it never wrote are both refused with a 4xx.
#[test]
fn undo_refuses_a_change_it_cannot_make() {
	let box_ = node::founded("anchor_undo_bad", "undo_bad", &[]);
	let cookie = node::login_super(&box_);

	let (s_empty, r_empty) = m_post(&box_, &cookie, "/tree/undo", &jval!({ "seqs": [] }));
	assert!(
		(400..500).contains(&s_empty),
		"an empty undo must be refused with a 4xx, not silently accepted \
		 (got {s_empty}):\n{r_empty}"
	);

	let (s_far, r_far) = m_post(
		&box_,
		&cookie,
		"/tree/undo",
		&jval!({ "seqs": [9_999_999u64] }),
	);
	assert!(
		(400..500).contains(&s_far),
		"undoing a change the log never wrote must be refused with a 4xx, \
		 not answered 200 (got {s_far}):\n{r_far}"
	);
}

/// PROMISE (anchor §spine): blobs are "content-addressed by full blake3,
/// fanout dirs (`blobs/ab/cd/<hash>`) … verified on land." A served blob must
/// hash back to its address, and land in the fanout layout.
#[test]
fn every_landed_blob_verifies_against_its_address_and_fans_out() {
	let box_ = node::founded("anchor_blob", "blob", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "blob_src");
	let content = b"content-addressed bytes for verification";
	std::fs::write(dir.join("c.txt"), content).unwrap();
	dacru_ingest(&data, &dir);
	let hash = b3(content);

	let (s, r) = m_get(&box_, &cookie, &format!("/blob/{hash}"));
	assert_eq!(s, 200, "serve the blob:\n{r}");
	assert_eq!(
		b3(body_of(&r).as_bytes()),
		hash,
		"the served bytes must hash back to the address they were fetched by"
	);

	let fan = box_.file(&format!(
		"media/blobs/{}/{}/{}",
		&hash[0..2],
		&hash[2..4],
		hash
	));
	assert!(
		fan.exists(),
		"the blob must be stored under the fanout layout blobs/ab/cd/<hash>: \
		 {}",
		fan.display()
	);
}

/// PROMISE (anchor M2b): the attic's thumb door serves "on-demand thumbnails
/// … `204` when the kind has no thumb" (media app's `attic.js` contract). A
/// plain-text blob has no thumb, so the door must 204 — not error, not a body.
#[test]
fn a_thumb_of_a_non_visual_file_is_a_204() {
	let box_ = node::founded("anchor_thumb", "thumb", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "thumb_src");
	let content = b"just text, no picture in here";
	std::fs::write(dir.join("notes.txt"), content).unwrap();
	dacru_ingest(&data, &dir);
	let hash = b3(content);

	let (s, r) = m_get(&box_, &cookie, &format!("/blob/{hash}/thumb"));
	assert_eq!(
		s, 204,
		"a text file's thumb must be a 204 (no thumb), not an error or body:\n{r}"
	);
}

/// HUNT (nasty input; anchor §spine "faithful, unjudged" mirror + the media
/// mount's `symlink` kind): a symlink found in an ingested tree should be
/// preserved by the faithful `hosts/` mirror (the attic renders a `symlink`
/// kind), not silently dropped.
#[test]
fn the_faithful_mirror_keeps_a_symlink_it_finds() {
	let box_ = node::founded("anchor_link", "link", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "link_src");
	std::fs::write(dir.join("target.txt"), b"the target").unwrap();
	std::os::unix::fs::symlink("target.txt", dir.join("alias.txt")).unwrap();
	// Should not crash on the symlink.
	dacru_ingest(&data, &dir);

	// The real file is there.
	assert!(
		under_host(&box_, &cookie, &dir.join("target.txt")).is_some(),
		"the real file must be ingested"
	);
	// The symlink is preserved by the faithful mirror.
	let alias = under_host(&box_, &cookie, &dir.join("alias.txt"));
	assert!(
		alias.is_some(),
		"a faithful, unjudged provenance mirror must keep the symlink it \
		 found (the attic even renders a 'symlink' kind) — it was dropped"
	);
}

/// PROMISE (anchor M7): "Watch adopted and registered dirs; new files flow
/// in" — but v1 is additive: a deletion on disk must never propagate. After a
/// watched file is removed locally, the node keeps its copy.
#[test]
fn watch_never_propagates_a_deletion() {
	let box_ = node::founded("anchor_watch", "watch", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "watch_src");
	std::fs::write(dir.join("keeper.txt"), b"keep this forever").unwrap();
	dacru_ingest(&data, &dir);
	let hash = b3(b"keep this forever");

	// It's on the node.
	let entry = under_host(&box_, &cookie, &dir.join("keeper.txt"));
	assert!(entry.is_some(), "the file landed");

	// Delete locally, then take one watch look.
	std::fs::remove_file(dir.join("keeper.txt")).unwrap();
	let (ok, out) = run_dacru(&data, &["watch", "--once", dir.to_str().unwrap()], None);
	assert!(ok, "watch --once:\n{out}");

	// The node still holds the bytes and the entry.
	let (s, _r) = m_get(&box_, &cookie, &format!("/blob/{hash}"));
	assert_eq!(
		s, 200,
		"a deletion on disk must not delete the node's copy — the blob is gone"
	);
	assert!(
		under_host(&box_, &cookie, &dir.join("keeper.txt")).is_some(),
		"watch v1 is additive: the tree entry must survive a local delete"
	);
}

// ── the machine is a key, not a hostname (docs/anchor.md, "The machine is
//    a key, not a hostname") ──────────────────────────────────────────────

/// A second dacru install — its own data dir, so its own device key —
/// signed in as `user`. Two data dirs on one box is the reinstall story
/// exactly: one hostname, two keys.
fn dacru_login_as(box_: &Node, tag: &str, user: &str, pass: &str) -> PathBuf {
	let data = box_.file(tag);
	std::fs::create_dir_all(&data).unwrap();
	let family = family_invite(box_);
	let (ok, out) = run_dacru(
		&data,
		&["login", user, "--family", &family],
		Some(&format!("{pass}\n")),
	);
	assert!(ok, "dacru login as {user} ({tag}):\n{out}");
	data
}

/// The machine roots under `hosts/`, as the tree doors list them.
fn machine_roots(box_: &Node, cookie: &str) -> Vec<Value> {
	let hosts = child(box_, cookie, "root", "hosts").expect("`hosts/` after an ingest");
	list(box_, cookie, hosts["id"].as_str().unwrap())["entries"]
		.as_array()
		.cloned()
		.unwrap_or_default()
}

/// One machine root by its nice name — the label the node put on it, or the
/// slot name for a tree old enough to have no label yet.
fn machine_root(box_: &Node, cookie: &str, label: &str) -> Option<Value> {
	machine_roots(box_, cookie).into_iter().find(|r| {
		r["label"].as_str() == Some(label)
			|| (r["label"].as_str().unwrap_or("").is_empty()
				&& r["name"].as_str() == Some(label))
	})
}

/// Walk an absolute path down one named machine's tree, from its root id —
/// what `under_host` does, but pinned to the machine a test means when the
/// box holds more than one.
fn under_machine(box_: &Node, cookie: &str, root: &str, abs: &Path) -> Option<Value> {
	let mut cur = root.to_owned();
	let mut last = None;
	for comp in abs.components() {
		let name = match comp {
			Component::Normal(s) => s.to_str().unwrap().to_owned(),
			Component::RootDir => continue,
			_ => continue,
		};
		let e = child(box_, cookie, &cur, &name)?;
		cur = e["id"].as_str().unwrap().to_owned();
		last = Some(e);
	}
	last
}

/// Two installs, one hostname: the second key is refused with both roads,
/// `--as` files a second tree by the user's own decision, `--adopt` moves
/// the first tree to the adopter's key (entries and all), and the revoked
/// install's next ingest is refused ("this tree was adopted").
///
/// The pre-fix door keyed trees by the client's hostname string, so the
/// second install rewrote the first's entries in place (the audit's finding
/// 11). This cell is that finding's refusal.
#[test]
fn a_second_key_refuses_and_adopt_moves_the_tree() {
	let box_ = node::founded("machine_adopt", "adopt", &[]);
	let cookie = node::login_super(&box_);
	let one = dacru_login(&box_);
	let dir_one = src_dir(&box_, "adopt_one");
	std::fs::write(dir_one.join("a.txt"), b"the first install's file").unwrap();
	dacru_ingest(&one, &dir_one);

	let roots = machine_roots(&box_, &cookie);
	assert_eq!(roots.len(), 1, "one machine after one install's ingest");
	let label = roots[0]["label"]
		.as_str()
		.expect("the nice name rides the row — the tree itself is keyed by the id")
		.to_owned();
	let first_id = roots[0]["id"].as_str().unwrap().to_owned();
	let first_slot = roots[0]["name"].as_str().unwrap().to_owned();
	assert_ne!(
		roots[0]["name"].as_str(),
		Some(label.as_str()),
		"the path never carries the hostname — the slot is the device id"
	);
	let first_leaf = under_host(&box_, &cookie, &dir_one.join("a.txt"))
		.expect("the first install's file landed");
	let first_leaf_id = first_leaf["id"].as_str().unwrap().to_owned();

	// The second install: a different key, the same hostname
	let two = dacru_login_as(&box_, "dacru_two", node::SUPER.0, node::SUPER.1);
	let dir_two = src_dir(&box_, "adopt_two");
	std::fs::write(dir_two.join("b.txt"), b"the second install's file").unwrap();
	let (ok, out) = run_dacru(&two, &["ingest", dir_two.to_str().unwrap()], None);
	assert!(
		!ok,
		"a second key must not write into an owned tree:\n{out}"
	);
	assert!(
		out.contains(&format!("`{label}` belongs to another install")),
		"the refusal names the fact:\n{out}"
	);
	assert!(
		out.contains(&format!("--adopt {label}")) && out.contains(&format!("--as {label}-2")),
		"the refusal names both roads:\n{out}"
	);
	assert_eq!(
		machine_roots(&box_, &cookie).len(),
		1,
		"the refusal moved nothing"
	);
	assert_eq!(
		under_machine(&box_, &cookie, &first_id, &dir_one.join("a.txt")).unwrap()["id"]
			.as_str(),
		Some(first_leaf_id.as_str()),
		"and nothing was clobbered"
	);

	// `--as <new name>`: the user's own decision, a second tree. Nothing
	// auto-suffixes — the suffixed name is the one the person typed.
	let (ok, out) = run_dacru(
		&two,
		&[
			"ingest",
			"--as",
			&format!("{label}-2"),
			dir_two.to_str().unwrap(),
		],
		None,
	);
	assert!(ok, "`--as` files a new machine:\n{out}");
	assert_eq!(machine_roots(&box_, &cookie).len(), 2, "two machines now");

	// A third install — the reinstall — adopts the first tree by name
	let three = dacru_login_as(&box_, "dacru_three", node::SUPER.0, node::SUPER.1);
	let dir_three = src_dir(&box_, "adopt_three");
	std::fs::write(dir_three.join("c.txt"), b"the third install's file").unwrap();
	let (ok, out) = run_dacru(&three, &["ingest", dir_three.to_str().unwrap()], None);
	assert!(!ok, "the third key meets the same refusal:\n{out}");
	let (ok, out) = run_dacru(
		&three,
		&["ingest", "--adopt", &label, dir_three.to_str().unwrap()],
		None,
	);
	assert!(ok, "the owner's explicit yes adopts:\n{out}");
	let adopted =
		machine_root(&box_, &cookie, &label).expect("the machine keeps its nice name");
	assert_eq!(
		adopted["id"].as_str(),
		Some(first_id.as_str()),
		"the adopt moves the slot, never the entry — the tree keeps its id"
	);
	assert_ne!(
		adopted["name"].as_str(),
		Some(first_slot.as_str()),
		"the slot is the adopter's device id now"
	);
	let adopted_root = adopted["id"].as_str().unwrap().to_owned();
	assert!(
		under_machine(&box_, &cookie, &adopted_root, &dir_three.join("c.txt")).is_some(),
		"the adopter's entries land in the adopted tree"
	);
	assert_eq!(
		under_machine(&box_, &cookie, &adopted_root, &dir_one.join("a.txt")).unwrap()["id"]
			.as_str(),
		Some(first_leaf_id.as_str()),
		"the tree's own entries did not move or get rewritten"
	);

	// The revoked key's next ingest is refused, and says why
	let (ok, out) = run_dacru(&one, &["ingest", dir_one.to_str().unwrap()], None);
	assert!(!ok, "the revoked install must be refused:\n{out}");
	assert!(
		out.contains("this tree was adopted"),
		"the refusal says what happened:\n{out}"
	);
}

/// A rename is a relabel: the slot stays the device id, every entry keeps
/// its id, and `dacru machines` shows the new nice name.
#[test]
fn dacru_machines_rename_relabels_without_moving_entries() {
	let box_ = node::founded("machine_rename", "rename", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);
	let dir = src_dir(&box_, "rename_src");
	std::fs::write(dir.join("a.txt"), b"a file that must not move").unwrap();
	dacru_ingest(&data, &dir);

	let before = machine_roots(&box_, &cookie);
	assert_eq!(before.len(), 1);
	// The stable entry id — what the tree's own doors address.
	let entry = before[0]["id"].as_str().unwrap().to_owned();
	// The slot: the device id the tree is keyed by.
	let device = before[0]["name"].as_str().unwrap().to_owned();
	let label = before[0]["label"].as_str().unwrap().to_owned();
	assert_ne!(device, label, "the path never carries the nice name");
	let leaf_id = under_machine(&box_, &cookie, &entry, &dir.join("a.txt")).unwrap()["id"]
		.as_str()
		.unwrap()
		.to_owned();

	// The list says the nice name, the id the tree is keyed by, and when
	// this box last heard from it
	let (ok, out) = run_dacru(&data, &["machines"], None);
	assert!(ok, "dacru machines:\n{out}");
	assert!(out.contains(&label) && out.contains(&device), "{out}");
	assert!(
		out.contains("last seen") || out.contains("never heard from"),
		"the list says when it last heard from it:\n{out}"
	);

	let renamed = format!("{label}-renamed");
	let (ok, out) = run_dacru(&data, &["machines", "rename", &label, &renamed], None);
	assert!(ok, "dacru machines rename:\n{out}");

	let after = machine_roots(&box_, &cookie);
	assert_eq!(after.len(), 1, "a rename is a relabel, not a second tree");
	assert_eq!(
		after[0]["id"].as_str(),
		Some(entry.as_str()),
		"nothing moved: the entry is the same entry"
	);
	assert_eq!(
		after[0]["label"].as_str(),
		Some(renamed.as_str()),
		"the nice name is what changed"
	);
	assert_eq!(
		after[0]["name"].as_str(),
		Some(device.as_str()),
		"the path still carries the device id, never the label"
	);
	assert_eq!(
		under_machine(&box_, &cookie, &entry, &dir.join("a.txt")).unwrap()["id"].as_str(),
		Some(leaf_id.as_str()),
		"no entry was rewritten by the rename"
	);
}

/// A pre-keying tree (`hosts/<hostname>`, no key) is claimed by its owner's
/// first keyed ingest — the entry keeps its id, the slot moves to the
/// device id — and another account can neither take it nor see it.
#[test]
fn a_legacy_tree_is_claimed_by_its_owner_and_invisible_to_others() {
	let box_ = node::founded("machine_legacy", "legacy", &[]);
	let cookie = node::login_super(&box_);
	// The pre-keying client, verbatim: `{host, root, entries}`, no identity
	let (s, r) = m_post(
		&box_,
		&cookie,
		"/ingest/tree",
		&jval!({
			"host": "old-laptop",
			"root": "/home/anna",
			"entries": [
				{ "path": "notes.txt", "kind": "file", "size": 5, "mtime": 1 }
			]
		}),
	);
	assert_eq!(s, 200, "the pre-keying call still files its tree:\n{r}");
	let legacy = machine_root(&box_, &cookie, "old-laptop").expect("hosts/old-laptop");
	let legacy_id = legacy["id"].as_str().unwrap().to_owned();
	let home =
		child(&box_, &cookie, &legacy_id, "home").expect("the legacy root is a real tree");
	let home_id = home["id"].as_str().unwrap().to_owned();

	// The owner's first keyed ingest claims it — `--as` names the tree, and
	// rule 8 needs no ceremony beyond that
	let data = dacru_login(&box_);
	let dir = src_dir(&box_, "legacy_src");
	std::fs::write(dir.join("new.txt"), b"a keyed file").unwrap();
	let (ok, out) = run_dacru(
		&data,
		&["ingest", "--as", "old-laptop", dir.to_str().unwrap()],
		None,
	);
	assert!(ok, "the owner's first keyed ingest claims it:\n{out}");
	let claimed = machine_root(&box_, &cookie, "old-laptop").expect("still labelled");
	assert_eq!(
		claimed["id"].as_str(),
		Some(legacy_id.as_str()),
		"the claim keeps the tree — same entry id"
	);
	assert_ne!(
		claimed["name"].as_str(),
		Some("old-laptop"),
		"the slot is the device id now, not the name"
	);
	let claimed_root = claimed["id"].as_str().unwrap().to_owned();
	assert_eq!(
		child(&box_, &cookie, &legacy_id, "home").unwrap()["id"].as_str(),
		Some(home_id.as_str()),
		"the legacy entries kept their ids"
	);
	assert!(
		under_machine(&box_, &cookie, &claimed_root, &dir.join("new.txt")).is_some(),
		"the keyed ingest landed in the claimed tree"
	);

	// Another account can neither take it nor see it
	node::new_member(&box_, &cookie, node::GRANDMA.0, node::GRANDMA.1);
	let grandma = dacru_login_as(&box_, "dacru_grandma", node::GRANDMA.0, node::GRANDMA.1);
	let dir_g = src_dir(&box_, "legacy_grandma");
	std::fs::write(dir_g.join("x.txt"), b"not mine to file").unwrap();
	let (ok, out) = run_dacru(
		&grandma,
		&["ingest", "--as", "old-laptop", dir_g.to_str().unwrap()],
		None,
	);
	assert!(!ok, "another account cannot take the tree:\n{out}");
	let g_cookie = node::login(&box_, node::GRANDMA.0, node::GRANDMA.1);
	assert!(
		machine_roots(&box_, &g_cookie).is_empty(),
		"`hosts/` lists your machines — another account sees none of them"
	);
	let (s, _) = m_get(&box_, &g_cookie, &format!("/tree/{legacy_id}/list"));
	assert_eq!(
		s, 404,
		"another account's machine tree is not theirs to read"
	);
	// The owner still sees it
	assert!(!machine_roots(&box_, &cookie).is_empty());
}

/// PROMISE (docs/anchor.md "Rewind is prior pointers", docs/dacru.md
/// §History): an update whose bytes differ keeps the state it displaced as
/// the entry's newest prior version, with its pointer — while a re-scan of
/// unchanged bytes adds none. Driven through the real ingest path.
#[test]
fn an_overwrite_keeps_the_version_it_displaced() {
	let box_ = node::founded("rewind_overwrite", "overwrite", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "rewind_src");
	let file = dir.join("notes.txt");
	let first = b"the first telling";
	let second = b"the second telling, longer than the first";
	std::fs::write(&file, first).unwrap();
	dacru_ingest(&data, &dir);
	let before = under_host(&box_, &cookie, &file).expect("the file is in the tree");
	let entry = before["id"].as_str().unwrap().to_owned();
	assert_eq!(before["blake3"], jval!(b3(first)));

	// Same bytes re-scanned: the entry is restated, no version is kept.
	dacru_ingest(&data, &dir);
	let (s, r) = m_get(&box_, &cookie, &format!("/tree/{entry}/versions"));
	assert_eq!(s, 200, "versions:\n{r}");
	assert_eq!(
		parse_body(&r)["versions"],
		jval!([]),
		"an unchanged re-write displaces nothing"
	);

	// The file changes; the re-scan files the new bytes in the same slot
	// and the old state becomes the newest version.
	std::fs::write(&file, second).unwrap();
	dacru_ingest(&data, &dir);
	let now = under_host(&box_, &cookie, &file).unwrap();
	assert_eq!(now["id"], jval!(entry.clone()), "updated in place");
	assert_eq!(now["blake3"], jval!(b3(second)), "…on the new bytes");

	let (s, r) = m_get(&box_, &cookie, &format!("/tree/{entry}/versions"));
	assert_eq!(s, 200, "versions:\n{r}");
	let rows = parse_body(&r)["versions"].clone();
	let rows = rows.as_array().expect("a versions array").clone();
	assert_eq!(rows.len(), 1, "one displaced state: {rows:?}");
	assert_eq!(
		rows[0]["blake3"],
		jval!(b3(first)),
		"the prior pointer is what the file held first"
	);
	assert_eq!(rows[0]["size"], jval!(first.len() as u64), "…with its size");
	assert_eq!(rows[0]["n"], jval!(0), "newest first");
	assert_eq!(rows[0]["by"], jval!(node::SUPER.0), "and who held it");
}

/// PROMISE (docs/dacru.md §History): "a restore is itself a normal write —
/// the restored value is the next version", so the state it displaces
/// becomes rewindable in its turn. POSTing the prior pointer's address
/// brings the old bytes back through the same tree doors.
#[test]
fn a_restore_brings_the_old_bytes_back_and_is_itself_a_version() {
	let box_ = node::founded("rewind_restore", "restore", &[]);
	let cookie = node::login_super(&box_);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "rewind_restore_src");
	let file = dir.join("notes.txt");
	let first = b"the first telling";
	let second = b"the second telling, longer than the first";
	std::fs::write(&file, first).unwrap();
	dacru_ingest(&data, &dir);
	let entry = under_host(&box_, &cookie, &file).unwrap()["id"]
		.as_str()
		.unwrap()
		.to_owned();
	std::fs::write(&file, second).unwrap();
	dacru_ingest(&data, &dir);

	// Put the first telling back, by the address the versions door lists
	let (s, r) = m_post(
		&box_,
		&cookie,
		"/tree/restore",
		&jval!({ "id": entry, "b3": b3(first) }),
	);
	assert_eq!(s, 200, "restore:\n{r}");
	let back = under_host(&box_, &cookie, &file).expect("still in the tree");
	assert_eq!(
		back["blake3"],
		jval!(b3(first)),
		"the old bytes are back through the same door"
	);
	assert_eq!(
		back["size"],
		jval!(first.len() as u64),
		"…with the size they had"
	);

	// The state the restore displaced is the newest version now — the
	// restore is a write like any other, so it is rewindable too.
	let (s, r) = m_get(&box_, &cookie, &format!("/tree/{entry}/versions"));
	assert_eq!(s, 200, "versions:\n{r}");
	let rows = parse_body(&r)["versions"].clone();
	let rows = rows.as_array().cloned().unwrap_or_default();
	assert_eq!(rows.len(), 1, "the picked version is current, not prior");
	assert_eq!(
		rows[0]["blake3"],
		jval!(b3(second)),
		"what the restore displaced is step 0"
	);
	assert_eq!(rows[0]["by"], jval!(node::SUPER.0));

	// …and restoring again puts the newer bytes back
	let (s, r) = m_post(
		&box_,
		&cookie,
		"/tree/restore",
		&jval!({ "id": entry, "b3": b3(second) }),
	);
	assert_eq!(s, 200, "undo of the undo:\n{r}");
	let again = under_host(&box_, &cookie, &file).unwrap();
	assert_eq!(again["blake3"], jval!(b3(second)));
}

/// PROMISE (docs/dacru.md §History): the verbs a person types.
/// `dacru versions <path>` lists the pins — the stamp first, since that is
/// what you copy — and `dacru restore <path>@<pin>` puts one back and says
/// what landed. Driven through the real binary against the real doors; the
/// entry id stands in for the mounted path a person names (a path resolves
/// by its `user.talebox.id` badge, which is `history::id_of`'s other half).
#[test]
fn the_verbs_rewind_a_file_the_way_a_person_types_it() {
	let box_ = node::founded("rewind_verbs", "verbs", &[]);
	let data = dacru_login(&box_);

	let dir = src_dir(&box_, "rewind_verbs_src");
	let file = dir.join("notes.txt");
	let first = b"the first telling";
	let second = b"the second telling, longer than the first";
	std::fs::write(&file, first).unwrap();
	dacru_ingest(&data, &dir);
	let cookie = node::login_super(&box_);
	let entry = under_host(&box_, &cookie, &file).unwrap()["id"]
		.as_str()
		.unwrap()
		.to_owned();
	std::fs::write(&file, second).unwrap();
	dacru_ingest(&data, &dir);

	// The listing: step 0's pin, and the address of what it displaced
	let (ok, listed) = run_dacru(&data, &["versions", &entry], None);
	assert!(ok, "dacru versions:\n{listed}");
	let line = listed
		.lines()
		.find(|l| l.starts_with("  0  "))
		.unwrap_or_else(|| panic!("a step 0 line in:\n{listed}"))
		.to_owned();
	let stamp = line.split_whitespace().nth(1).expect("a stamp").to_owned();
	assert_eq!(
		stamp.len(),
		15,
		"a stamp, as `dacru history` prints: {line}"
	);
	assert!(
		line.contains(&b3(first)[..12]),
		"the front of the displaced bytes: {line}"
	);
	assert!(
		listed.contains("dacru restore") && listed.contains("@<stamp|b3>"),
		"and the way back:\n{listed}"
	);

	// `restore <path>@<stamp>` — the write the listing pointed at…
	let (ok, out) = run_dacru(&data, &["restore", &format!("{entry}@{stamp}")], None);
	assert!(ok, "dacru restore @{stamp}:\n{out}");
	assert!(out.contains("is what it was"), "says what landed:\n{out}");
	let back = under_host(&box_, &cookie, &file).expect("still in the tree");
	assert_eq!(back["blake3"], jval!(b3(first)), "the old bytes are back");

	// …and it is a write: the state it displaced is step 0 now, so a restore
	// by that front is the undo of the undo.
	let (ok, listed) = run_dacru(&data, &["versions", &entry], None);
	assert!(ok, "dacru versions, again:\n{listed}");
	assert!(
		listed.contains(&b3(second)[..12]),
		"the bytes the restore displaced are listed now:\n{listed}"
	);
	let front = &b3(second)[..12];
	let (ok, out) = run_dacru(&data, &["restore", &format!("{entry}@{front}")], None);
	assert!(ok, "dacru restore @{front}:\n{out}");
	let again = under_host(&box_, &cookie, &file).unwrap();
	assert_eq!(again["blake3"], jval!(b3(second)), "the undo of the undo");

	// A pin nothing answers is said, not written
	let (ok, out) = run_dacru(&data, &["restore", &format!("{entry}@deadbeef")], None);
	assert!(
		!ok,
		"a front nothing here answers:
{out}"
	);
	assert!(out.contains("No version on"), "{out}");
	let untouched = under_host(&box_, &cookie, &file).unwrap();
	assert_eq!(untouched["blake3"], jval!(b3(second)), "nothing moved");
}
