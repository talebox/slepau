//! **The librarian's gate** (docs/lanli.md, L0 + L1): boot a real box
//! (auth + media in the one binary), a real lanli beside it, ingest a
//! fixture home dir through the real dacru pipeline — then ask lanli's
//! socket what the attic looks like.
//!
//! What must hold:
//!
//! - every ingested file is judged (the facts table covers every unique
//!   content, dup collapsed);
//! - photos group under `by-date/` by their EXIF/path dates — the EXIF one
//!   proves the probe-only pass (media's ask #2): the file's on-disk mtime
//!   is *now*, so only the header media probed can have filed it in 2019;
//! - `by-kind/` groups match;
//! - zero blob bytes were fetched to judge — the sweep's own account says
//!   0, and media's blob door refuses the librarian by design (pinned in
//!   media's unit tests);
//! - facet answers are scoped at query time: a second member sees none of
//!   the ingester's leaves.
//!
//! lanli runs as a **real process**, [`dacru_child`](crate::ingest)'s
//! trick: this very test binary re-execed with the librarian as its whole
//! life, wearing the box's keys so its service token verifies at media.

use std::{
	fs,
	path::Path,
	process::{Child, Command, Stdio},
	sync::{Arc, Mutex},
	time::Duration,
};

use serde_json::{Value, json};

use crate::{
	ingest::{dacru_at, hostname, put, set_mtime, sign_in},
	node::{self, Node, Spawn, drain, poll},
	tmp::TmpDir,
};

/// How long the whole pipeline may take to settle: ingest, probe pass
/// (paced at 100ms a file), a sweep or two.
const SETTLE: Duration = Duration::from_secs(120);

// ── the lanli process ───────────────────────────────────────────────────

/// **Not a test** — the librarian the suite spawns. [`lanli_at`] re-execs
/// this binary filtered down to exactly this function with the env set;
/// without the env (an ordinary suite run) it passes doing nothing.
#[test]
fn lanli_child() {
	if std::env::var_os("IT_LANLI").is_none() {
		return;
	}
	tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap()
		.block_on(common::node::solo(
			lanli::serve::GREETING,
			lanli::serve::build,
		));
	std::process::exit(0);
}

/// A running librarian: a real child process pointed at `box_`'s media,
/// wearing the box's keys. Killed on drop — its savefile is derived state,
/// so a SIGKILL loses nothing a re-sweep won't rebuild.
struct Lanli {
	child: Child,
	out: Arc<Mutex<String>>,
	port: u16,
}

impl Drop for Lanli {
	fn drop(&mut self) {
		self.child.kill().ok();
		self.child.wait().ok();
	}
}

fn lanli_at(box_: &Node, dir: &Path) -> Lanli {
	let port = node::free_port();
	let exe = std::env::current_exe().expect("this test binary knows itself");
	let p = |name: &str| dir.join(name).to_string_lossy().into_owned();
	for sub in ["lanli_back", "vreji_db"] {
		fs::create_dir_all(dir.join(sub)).unwrap();
	}
	let mut child = Command::new(exe)
		.args(["lanli::lanli_child", "--exact", "--nocapture"])
		.env("IT_LANLI", "1")
		.env("LOG_LEVEL", "info")
		.env("LANLI_SOCKET", format!("127.0.0.1:{port}"))
		.env("LANLI_URL", format!("http://127.0.0.1:{port}"))
		.env("LANLI_DB_PATH", p("lanli.db.json"))
		.env("LANLI_CACHE_PATH", p("lanli.cache.json"))
		.env("LANLI_DB_BACKUP_FOLDER", p("lanli_back"))
		.env(
			"LANLI_MEDIA_URL",
			format!("http://127.0.0.1:{}", box_.ports.media),
		)
		// A brisk cadence for the test — a knob on the shipped loop, not a
		// different code path (the pings are what make it prompt anyway)
		.env("LANLI_SWEEP_SECS", "2")
		// The box's identity: same keys = same box, which is exactly what
		// lets the service token verify at media's librarian door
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
		.expect("lanli to start");
	let out = Arc::new(Mutex::new(String::new()));
	child.stdout.take().map(|pipe| drain(pipe, out.clone()));
	child.stderr.take().map(|pipe| drain(pipe, out.clone()));
	Lanli { child, out, port }
}

// ── speaking lanli's socket, the way an app does ────────────────────────

/// One request/reply over lanli's `/stream`: connect with the member's
/// cookie, ask for `resource`, parse the reply's value. Broadcasts riding
/// the same socket are skipped, like every app's store does.
fn ask(
	rt: &tokio::runtime::Runtime,
	port: u16,
	cookie: &str,
	resource: &str,
) -> Result<Value, String> {
	rt.block_on(async {
		use futures_util::{SinkExt, StreamExt};
		use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

		let mut req = format!("ws://127.0.0.1:{port}/stream")
			.into_client_request()
			.map_err(|e| e.to_string())?;
		req.headers_mut().insert(
			"Cookie",
			cookie.parse().map_err(|_| "an unheaderable cookie")?,
		);
		let (mut ws, _) = tokio::time::timeout(
			Duration::from_secs(10),
			tokio_tungstenite::connect_async(req),
		)
		.await
		.map_err(|_| "connect timeout".to_string())?
		.map_err(|e| e.to_string())?;

		ws.send(Message::Text(
			json!({ "resource": resource, "id": 1 }).to_string().into(),
		))
		.await
		.map_err(|e| e.to_string())?;

		let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
		loop {
			let m = tokio::time::timeout_at(deadline, ws.next())
				.await
				.map_err(|_| "reply timeout".to_string())?;
			let Some(Ok(m)) = m else {
				return Err("lanli closed the socket".into());
			};
			let Message::Text(text) = m else { continue };
			let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
			if v["id"] != json!(1) {
				continue; // a broadcast, not our reply
			}
			if v["type"] == json!("Err") {
				return Err(format!("lanli said: {}", v["value"]));
			}
			let value = v["value"].as_str().ok_or("a reply with no value")?;
			return serde_json::from_str(value).map_err(|e| e.to_string());
		}
	})
}

// ── the fixture ─────────────────────────────────────────────────────────

/// A minimal TIFF whose only content is an EXIF `DateTimeOriginal` — the
/// same builder media's probe tests use. No image data at all: the point
/// is that the *header* is enough to date it.
fn tiff_with_taken(date: &str) -> Vec<u8> {
	assert_eq!(date.len(), 19, "EXIF dates are 'YYYY:MM:DD HH:MM:SS'");
	let mut b = Vec::new();
	b.extend(b"II");
	b.extend(42u16.to_le_bytes());
	b.extend(8u32.to_le_bytes());
	b.extend(1u16.to_le_bytes());
	b.extend(0x8769u16.to_le_bytes());
	b.extend(4u16.to_le_bytes());
	b.extend(1u32.to_le_bytes());
	b.extend(26u32.to_le_bytes());
	b.extend(0u32.to_le_bytes());
	b.extend(1u16.to_le_bytes());
	b.extend(0x9003u16.to_le_bytes());
	b.extend(2u16.to_le_bytes());
	b.extend(20u32.to_le_bytes());
	b.extend(44u32.to_le_bytes());
	b.extend(0u32.to_le_bytes());
	b.extend(date.as_bytes());
	b.push(0);
	b
}

/// A file that sniffs as its kind without being renderable: magic bytes,
/// then junk unique to `salt`.
fn magic(magic: &[u8], salt: &str) -> Vec<u8> {
	let mut b = magic.to_vec();
	b.extend(
		format!("junk for {salt}, never decoded\n")
			.repeat(4)
			.as_bytes(),
	);
	b
}

const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0];
const PNG: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

// ── the gate ────────────────────────────────────────────────────────────

#[test]
fn the_attic_reads_organized_without_a_byte_fetched() {
	let box_ = Spawn::new("lanli", "facets").start();
	let cookie = node::super_admin(&box_, "john12", "john12");

	// The librarian, beside the box
	let scratch = TmpDir::new("lanli", "facets_home");
	let mut librarian = lanli_at(&box_, &scratch.join("librarian"));

	// The messy home dir the doc's rules were written for
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	// EXIF says 2019-07-04; the on-disk mtime says today — only the
	// probe-only pass can file this under 2019
	let tif = tiff_with_taken("2019:07:04 12:30:00");
	put(&root, "photos/shot.tif", &tif);
	// The name says 2021-06-13 and WhatsApp; the bytes say nothing
	put(
		&root,
		"phone/WhatsApp Images/IMG-20210613-WA0001.jpg",
		&magic(JPEG, "whatsapp"),
	);
	// Nothing but mtime: pinned to 2020-05-01 below
	put(
		&root,
		"phone/DCIM/Camera/IMG_1234.jpg",
		&magic(JPEG, "camera"),
	);
	// A screenshot, dated by its own name
	put(
		&root,
		"pc/Screenshots/Screenshot_2021-06-13.png",
		&magic(PNG, "screenshot"),
	);
	// Text, and a dup at two paths — one blob, one judgment, one leaf
	put(&root, "docs/notes.txt", b"the librarian's notes\n");
	let dup = b"the very same words, twice in the tree\n";
	put(&root, "docs/copy_a.txt", dup);
	put(&root, "old/copy_b.txt", dup);
	// 2020-05-01 00:00 UTC
	set_mtime(
		&root.join("phone/DCIM/Camera/IMG_1234.jpg"),
		1_588_291_200,
		0,
	);

	// Ingest it, exactly as a human would
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// 7 files, 6 unique contents (the dup collapsed)
	let uniques = 6u64;
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();

	// Every ingested file judged: probes land paced, sweeps debounce —
	// so the whole claim is an eventually, like everything here
	let settled = poll(SETTLE, Duration::from_millis(500), || {
		let status = ask(&rt, librarian.port, &cookie, "status").ok()?;
		let kinds = ask(&rt, librarian.port, &cookie, "facets/kind").ok()?;
		let by_kind: u64 = kinds["dirs"]
			.as_array()?
			.iter()
			.filter_map(|d| d["count"].as_u64())
			.sum();
		// …and the EXIF date must have arrived (the probe pass is paced):
		// judged-by-mtime first is legal, healed on the next ping
		let july = ask(&rt, librarian.port, &cookie, "facets/date/2019/07").ok()?;
		let exif_landed = july["files"]
			.as_array()?
			.iter()
			.any(|f| f["name"] == "shot.tif");
		(status["facts"].as_u64() == Some(uniques) && by_kind == uniques && exif_landed)
			.then_some(status)
	});
	let Some(status) = settled else {
		librarian.child.kill().ok();
		panic!(
			"lanli never settled on {uniques} judged contents.\n— lanli said —\n{}\n— the box said —\n{}",
			librarian.out.lock().unwrap(),
			box_.output()
		);
	};

	// The cost promise, from the sweep's own account: judged from facts
	// alone, not a content byte fetched. (media's blob door refusing the
	// librarian outright is pinned in media's unit tests.)
	assert_eq!(
		status["last_sweep"]["blob_bytes"],
		json!(0),
		"tiers 0–1 judge from facts, never bytes: {status}"
	);
	assert_eq!(status["judgments"], json!(0), "v1 spends zero model tokens");

	// by-date: EXIF > name > mtime, each proven by a file that only that
	// source can have filed there
	let host = hostname();
	let july = ask(&rt, librarian.port, &cookie, "facets/date/2019/07").unwrap();
	let files = july["files"].as_array().unwrap();
	let shot = files
		.iter()
		.find(|f| f["name"] == "shot.tif")
		.expect("the EXIF date filed the photo under 2019/07");
	assert_eq!(
		shot["b3"],
		json!(blake3::hash(&tif).to_hex().to_string()),
		"leaves are content-keyed"
	);
	assert!(
		shot["media"].as_str().is_some_and(|m| !m.is_empty()),
		"…and carry the media id, the route to the bytes: {shot}"
	);

	let june = ask(&rt, librarian.port, &cookie, "facets/date/2021/06").unwrap();
	let names: Vec<&str> = june["files"]
		.as_array()
		.unwrap()
		.iter()
		.filter_map(|f| f["name"].as_str())
		.collect();
	assert_eq!(
		names,
		["IMG-20210613-WA0001.jpg", "Screenshot_2021-06-13.png"],
		"name-dates file the phone dump and the screenshot together"
	);

	let may = ask(&rt, librarian.port, &cookie, "facets/date/2020/05").unwrap();
	assert_eq!(
		may["files"][0]["name"], "IMG_1234.jpg",
		"nothing but mtime, so mtime files it — {host}'s clock, honestly"
	);

	// by-kind: the groups match, the dup is one leaf under its first name
	let kinds = ask(&rt, librarian.port, &cookie, "facets/kind").unwrap();
	assert_eq!(
		kinds["dirs"],
		json!([
			{ "name": "image", "count": 4 },
			{ "name": "text", "count": 2 },
		])
	);
	let text = ask(&rt, librarian.port, &cookie, "facets/kind/text").unwrap();
	let text_names: Vec<&str> = text["files"]
		.as_array()
		.unwrap()
		.iter()
		.filter_map(|f| f["name"].as_str())
		.collect();
	assert_eq!(
		text_names,
		["copy_a.txt", "notes.txt"],
		"one photo on two paths is one leaf, named by its first path"
	);

	// Scoped at query time: a second member owns none of this and sees
	// none of it — one household index, per-user visibility
	node::new_member(&box_, &cookie, "nadia1", "nadia1");
	let nadia = node::login(&box_, "nadia1", "nadia1");
	assert_eq!(
		ask(&rt, librarian.port, &nadia, "facets").unwrap(),
		json!([
			{ "facet": "date", "count": 0 },
			{ "facet": "kind", "count": 0 },
		])
	);
	assert_eq!(
		ask(&rt, librarian.port, &nadia, "facets/date").unwrap()["dirs"],
		json!([])
	);
}
