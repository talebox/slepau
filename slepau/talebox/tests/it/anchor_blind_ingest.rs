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
//! [`dacru_bin`], which locates the built binary — run `cargo build -p dacru`
//! first if a cell reports it missing.

#![allow(dead_code)]

use std::{
	io::{Read, Write},
	net::TcpStream,
	path::{Component, Path, PathBuf},
	process::{Command, Stdio},
	time::Duration,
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

/// Locate the built `dacru` binary. It is a dev-dependency *library* of this
/// crate (re-exec'd by the `ingest` suite), so its binary is not auto-built by
/// `cargo test -p talebox` — `cargo build -p dacru` puts it beside the others.
fn dacru_bin() -> PathBuf {
	if let Some(p) = option_env!("CARGO_BIN_EXE_dacru") {
		let pb = PathBuf::from(p);
		if pb.exists() {
			return pb;
		}
	}
	// Walk up from the test binary, checking each ancestor for a real,
	// executable `dacru` — as a sibling and under `target/{debug,release}`.
	// `is_file` matters: the workspace root has a `dacru/` *source* directory
	// that would otherwise be picked up and fail to exec.
	let exe = std::env::current_exe().expect("current exe");
	for a in exe.ancestors() {
		for cand in [
			a.join("dacru"),
			a.join("target/debug/dacru"),
			a.join("target/release/dacru"),
		] {
			if cand.is_file() {
				return cand;
			}
		}
	}
	panic!(
		"the `dacru` binary was not found next to the test binary — run \
		 `cargo build -p dacru` and re-run this module"
	);
}

/// Run a dacru subcommand to completion, combined output back.
fn run_dacru(data: &Path, args: &[&str], stdin: Option<&str>) -> (bool, String) {
	let mut cmd = Command::new(dacru_bin());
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
/// never shows them." The gallery's paged view must be empty even though
/// the blobs are present.
#[test]
fn ingested_files_stay_out_of_the_gallery_counter() {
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

	// …and the gallery counter shows none of them.
	let view = ws_view(box_.ports.kurji, &cookie, "views/all/paged");
	let data_rows = view["data"].as_array().cloned().unwrap_or_default();
	assert!(
		data_rows.is_empty(),
		"ingested files are off the counter and must be invisible to the \
		 gallery, but the paged view returned {} row(s): {view}",
		data_rows.len()
	);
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
