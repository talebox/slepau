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
//!
//! The second gate here is **tiers 2–4 live** (docs/lanli.md, L5): the
//! same real pipeline with the household model faked — an in-process
//! OpenAI-shaped stub (canned strict-JSON labels, fixture embeddings) the
//! env points `LANLI_UPSTREAM_SMALL_URL`/`LANLI_UPSTREAM_URL` at. The
//! byte lease is media's real door; only the model is canned.
//!
//! The third is **the look, told facts and search** (docs/lanli.md, the
//! section of that name): one real picture through the real pipeline,
//! media's real JPEG thumb door, the multimodal model canned — the
//! caption lands on the leaf, search finds it in the model's words and
//! then in the person's own, and the second sweep spends nothing.

use std::{
	fs,
	path::Path,
	process::{Child, Stdio},
	sync::{
		Arc, Mutex,
		atomic::{AtomicUsize, Ordering},
	},
	time::Duration,
};

use serde_json::{Value, json};

use crate::{
	ingest::{dacru_at, put, set_mtime, sign_in},
	node::{self, Node, Spawn, drain, poll, request},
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
/// so a SIGKILL loses nothing a re-sweep won't rebuild. Shared with
/// `filing` and `mount_facets`, which stand their gates on a real lanli.
pub(crate) struct Lanli {
	pub(crate) child: Child,
	pub(crate) out: Arc<Mutex<String>>,
	pub(crate) port: u16,
}

impl Drop for Lanli {
	fn drop(&mut self) {
		self.child.kill().ok();
		self.child.wait().ok();
	}
}

/// `port` comes from the caller: a suite that wants the box's front door
/// to route `/lanli/*` here hands the same number to `Spawn::env
/// ("LANLI_SOCKET", …)`. `extra` is per-suite env — the tiers gate points
/// the upstreams at its stub through it.
pub(crate) fn lanli_at(
	box_: &Node,
	dir: &Path,
	port: u16,
	extra: &[(&str, String)],
) -> Lanli {
	let p = |name: &str| dir.join(name).to_string_lossy().into_owned();
	for sub in ["lanli_back", "vreji_db"] {
		fs::create_dir_all(dir.join(sub)).unwrap();
	}
	// The re-exec, via the harness (docs/dedup_2026-08-30.md 2.19).
	let mut child = node::sidecar("lanli::lanli_child", &[("IT_LANLI", "1".into())])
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
		.envs(extra.iter().map(|(k, v)| (k.to_string(), v.clone())))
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
pub(crate) fn ask(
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
pub(crate) fn tiff_with_taken(date: &str) -> Vec<u8> {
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
pub(crate) fn magic(magic: &[u8], salt: &str) -> Vec<u8> {
	let mut b = magic.to_vec();
	b.extend(
		format!("junk for {salt}, never decoded\n")
			.repeat(4)
			.as_bytes(),
	);
	b
}

pub(crate) const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0];
// The one copy of the PNG magic (docs/dedup_2026-08-30.md 2.21):
// `exit_readable`'s known-format list reads it too — only its fixture needs
// a *whole* 1×1 PNG, and that stays with the fixture.
pub(crate) const PNG: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

/// One whole one-pixel PNG — a picture media can actually render a thumb
/// of, which is what the look needs (`magic` junk decodes to nothing).
/// `exit_readable` keeps the same bytes for its own gate; here they are
/// the *input*, there they are what must come back out.
const PIXEL: &[u8] = &[
	0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
	0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
	0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
	0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
	0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// What the canned multimodal model says about any picture — a real reply
/// from the household's small model, verbatim (docs/lanli.md).
const LOOKED: &str = r#"{"caption": "A paddle boat floats on a lake in front of a bridge in a park.", "tags": ["lake","bridge","paddle boat","park","trees","people","water","nature"], "people": 30, "text": null, "when": "1990s", "kind": "photo"}"#;

// ── the gate ────────────────────────────────────────────────────────────

#[test]
fn the_attic_reads_organized_without_a_byte_fetched() {
	let box_ = Spawn::new("lanli", "facets").start();
	let cookie = node::super_cookie(&box_);

	// The librarian, beside the box
	let scratch = TmpDir::new("lanli", "facets_home");
	let mut librarian = lanli_at(&box_, &scratch.join("librarian"), node::free_port(), &[]);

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
	// Nothing but mtime: pinned to 2020-05-01 below — which must date
	// nothing (only a person's word, EXIF, or a name dates a thing)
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

	// by-date: EXIF and names file, each proven by a file that only that
	// source can have filed there — and an mtime files nothing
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

	// Flipped 2026-09-06 with the shelves design: this leg used to pin the
	// mtime fallback ("mtime files it"), and the doc says the opposite —
	// by-date is fed by EXIF, names and told words, never a clock a copy
	// reset. The undated camera shot sits in no by-date at all.
	assert!(
		ask(&rt, librarian.port, &cookie, "facets/date/2020/05").is_err(),
		"an mtime never files anything under by-date (docs/lanli.md, refusals)"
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

// ── the household model, canned ──────────────────────────────────

/// What the fake upstream counts and remembers — the wire, observable
/// from the test's side of it. In-process, so the assertions read atomics
/// instead of scraping logs.
#[derive(Default)]
struct Stub {
	/// `/v1/chat/completions` calls, split by the model named in the body
	/// — the reads ask the small one, the judgments the big one — and the
	/// look's, which carry a picture and are counted apart.
	small_calls: AtomicUsize,
	big_calls: AtomicUsize,
	look_calls: AtomicUsize,
	/// The biggest single `/v1/embeddings` input, bytes — the byte lease's
	/// cap, observed from the model's side of the wire.
	embed_calls: AtomicUsize,
	embed_max: AtomicUsize,
	/// Everything the big model was ever shown, concatenated — proof that
	/// no content crosses to it (names and evidence do); and everything
	/// the small model read.
	big_saw: Mutex<String>,
	small_saw: Mutex<String>,
}

const ASKED: &str = r#"{"what": "a pile of scans with no date", "verdict": "ask", "when_guess": "1990s", "question": {"text": "When were these taken?", "answer": "date"}, "confidence": 0.8, "reason": "No date anywhere."}"#;

const READ: &str =
	r#"{"caption": "A till receipt.", "tags": ["receipt"], "kind": "document"}"#;

async fn stub_chat(
	axum::extract::State(stub): axum::extract::State<Arc<Stub>>,
	axum::Json(body): axum::Json<Value>,
) -> axum::Json<Value> {
	let user = body["messages"][1]["content"].as_str().unwrap_or_default();
	let content = if body["messages"][1]["content"].is_array() {
		// A picture rides as a content part: the look. It must be a JPEG or
		// PNG data URL — the formats the real model reads honestly.
		let url = body["messages"][1]["content"][1]["image_url"]["url"]
			.as_str()
			.unwrap_or_default();
		assert!(
			url.starts_with("data:image/jpeg;base64,")
				|| url.starts_with("data:image/png;base64,"),
			"the look sends JPEG or PNG, never anything else: {url:.40}"
		);
		assert_eq!(
			body["tools"][0]["function"]["name"],
			json!("record_look"),
			"the look hands the model its one tool"
		);
		stub.look_calls.fetch_add(1, Ordering::SeqCst);
		LOOKED
	} else if body["model"] == json!("household-big") {
		// The judgment: one group at a time, by what the listing shows
		assert_eq!(
			body["tools"][0]["function"]["name"],
			json!("judge_group"),
			"the judgment hands the model its one tool"
		);
		stub.big_calls.fetch_add(1, Ordering::SeqCst);
		stub.big_saw.lock().unwrap().push_str(user);
		if user.contains("Tax-Letter") {
			r#"{"what": "a scanned tax letter", "verdict": "file", "label": "home/taxes", "confidence": 0.9, "reason": "A letter from the tax office."}"#
		} else if user.contains("Scan-R1") {
			ASKED
		} else if user.contains("main.go") || user.contains("one by one") {
			// (The paste has no name of its own — its group reads "one by
			// one", a chain of one — and no content ever reaches this model.)
			r#"{"what": "a source file nobody files", "verdict": "leave", "confidence": 0.9, "reason": "Code, not a keepsake."}"#
		} else if user.contains("/solo") {
			r#"{"what": "a till receipt and an export", "verdict": "file", "label": "paperwork/receipts", "confidence": 0.8, "reason": "Reads like a till receipt."}"#
		} else {
			r#"{"what": "scans of tax letters", "verdict": "file", "label": "home/taxes", "confidence": 0.9, "reason": "Scans of tax letters."}"#
		}
	} else {
		// The read: a text's head, to the small model
		stub.small_calls.fetch_add(1, Ordering::SeqCst);
		stub.small_saw.lock().unwrap().push_str(user);
		READ
	};
	// The typed way: the box answers the tool it was handed, arguments as
	// the JSON string the OpenAI shape carries — never prose
	let tool = body["tools"][0]["function"]["name"].clone();
	axum::Json(json!({
		"choices": [ { "message": {
			"content": null,
			"tool_calls": [ { "id": "call_1", "type": "function",
				"function": { "name": tool, "arguments": content } } ],
		} } ],
		"usage": { "total_tokens": 42 },
	}))
}

async fn stub_embeddings(
	axum::extract::State(stub): axum::extract::State<Arc<Stub>>,
	axum::Json(body): axum::Json<Value>,
) -> axum::Json<Value> {
	let text = body["input"].as_str().unwrap_or_default();
	stub.embed_calls.fetch_add(1, Ordering::SeqCst);
	stub.embed_max.fetch_max(text.len(), Ordering::SeqCst);
	axum::Json(json!({ "data": [ { "embedding": [1.0, 0.0, 0.0], "index": 0 } ] }))
}

/// One OpenAI-shaped upstream on an ephemeral port — chat and embeddings,
/// the two doors lanli's semantic pass dials.
///
/// Same OpenAI-shaped stub as `lanli/src/pass.rs`'s `fake_box`
/// (docs/dedup_2026-08-30.md 3.8): sharing one copy needs a `test-util`
/// feature on lanli; until the stub grows, keep the two aligned by hand.
fn stub_upstream(rt: &tokio::runtime::Runtime) -> (Arc<Stub>, String) {
	let stub = Arc::new(Stub::default());
	let app = axum::Router::new()
		.route("/v1/chat/completions", axum::routing::post(stub_chat))
		.route("/v1/embeddings", axum::routing::post(stub_embeddings))
		.with_state(stub.clone());
	let listener = rt
		.block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
		.unwrap();
	let addr = listener.local_addr().unwrap();
	rt.spawn(async move { axum::serve(listener, app).await.unwrap() });
	(stub, format!("http://{addr}"))
}

// ── the judgments, live ─────────────────────────────────────────

/// The one judgment's live half: the real pipeline — dacru → media →
/// lanli — with the household models stubbed at the env seam. What must
/// hold (docs/lanli.md, "Judgment"):
///
/// - every group is judged once — three piles, a residue dir, a source
///   dir and a gallery paste: six calls ever, cached forever after — and
///   the budget is a wall *per sweep*;
/// - a `file` verdict's label lands as a `label/…` facet over every
///   member, and as one card per group;
/// - the reads see a text's head through media's real byte lease, and
///   the lease's cap holds: over-cap content is a named skip, its bytes
///   never seen by any upstream; the big model never sees content at all;
/// - a `leave` is no card, and `/left` lists it as a unit.
#[test]
fn groups_are_judged_live_within_the_budget() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (stub, upstream) = stub_upstream(&rt);

	let box_ = Spawn::new("lanli", "judge").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "judge_home");
	let blob_max: usize = 256 * 1024; // lanli's default lease cap, restated
	let mut librarian = lanli_at(&box_, &scratch.join("librarian"), node::free_port(), &[
		("LANLI_UPSTREAM_SMALL_URL", upstream.clone()),
		("LANLI_UPSTREAM_URL", upstream.clone()),
		// Six groups against a budget of two: the wall has to show, and
		// the next sweeps have to finish the job
		("LANLI_JUDGE_BUDGET", "2".into()),
	]);

	// The fixture: three undated photo piles, a residue dir holding one
	// readable text and one over-cap one, and a source dir nobody files
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	for pile in ["pile_a", "pile_b", "pile_c"] {
		for i in 0..3 {
			put(
				&root,
				&format!("{pile}/scan_{i}.jpg"),
				&magic(JPEG, &format!("{pile}_{i}")),
			);
		}
	}
	let receipt_text = b"one receipt: 3 pears, 1 ladder, paid cash\n";
	put(&root, "solo/one_receipt.txt", receipt_text);
	let over_cap = format!("NEVER_LEASED {}\n", "x".repeat(80)).repeat(4096);
	assert!(
		over_cap.len() > blob_max,
		"the big file overflows the lease"
	);
	put(&root, "solo/big_export.txt", over_cap.as_bytes());
	put(
		&root,
		"src/main.go",
		b"package main // NOBODYS_KEEPSAKE\nfunc main() {}\n",
	);

	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// …and a text dragged straight into the gallery: a group of one
	let (status, res) = request(
		box_.ports.media,
		"POST",
		"/media",
		Some("NOWHERE_TO_REASON_FROM: pasted words, no place\n"),
		Some(&cookie),
	);
	assert_eq!(status, 200, "the gallery takes the paste:\n{res}");

	// Everything the pipeline owes, as one eventually — and every pass
	// observed on the way must respect the budget wall
	let mut passes_over_budget = 0u32;
	let settled = poll(SETTLE, Duration::from_millis(250), || {
		let status = ask(&rt, librarian.port, &cookie, "status").ok()?;
		if status["last_pass"]["judge_calls"].as_u64() > Some(2) {
			passes_over_budget += 1;
		}
		let labeled =
			ask(&rt, librarian.port, &cookie, "facets/label/home/taxes").ok()?["files"]
				.as_array()?
				.len();
		let cards = ask(&rt, librarian.port, &cookie, "proposals").ok()?;
		let solo_carded = cards.as_array()?.iter().any(|g| {
			g["group"].as_str().is_some_and(|k| k.ends_with("/solo"))
				&& g["to"] == json!("tree/paperwork/receipts")
				&& g["count"] == json!(2)
		});
		let (_, left) = door(&librarian, "GET", "/left", None, &cookie);
		let left_two = left.as_array().is_some_and(|l| l.len() == 2);
		(labeled == 9 && solo_carded && left_two).then_some(status)
	});
	let Some(status) = settled else {
		librarian.child.kill().ok();
		panic!(
			"the judgments never settled.\n— lanli said —\n{}\n— the box said —\n{}",
			librarian.out.lock().unwrap(),
			box_.output()
		);
	};
	assert_eq!(passes_over_budget, 0, "no pass ever spent past its budget");

	// Six groups, budget two — so at least three sweeps spent them, and
	// the cache means exactly six calls ever
	assert_eq!(
		stub.big_calls.load(Ordering::SeqCst),
		6,
		"every group asked exactly once, cached forever after"
	);
	assert_eq!(
		status["last_pass"]["judge_budget"],
		json!(2),
		"…and status shows the wall it ran under: {status}"
	);

	// The read: the receipt's head crossed the lease to the small model;
	// the big model saw names and evidence, never a byte of content
	assert!(
		stub.small_saw.lock().unwrap().contains("3 pears, 1 ladder"),
		"the read saw the residue's bytes — the lease served them"
	);
	for secret in [
		"3 pears",
		"NEVER_LEASED",
		"NOBODYS_KEEPSAKE",
		"NOWHERE_TO_REASON_FROM",
	] {
		assert!(
			!stub.big_saw.lock().unwrap().contains(secret),
			"content never reaches the big model: {secret}"
		);
	}
	// The cap: the over-cap file was never leased whole to anybody — not
	// read, not embedded — and the skip is named, not silent
	assert!(
		!stub.small_saw.lock().unwrap().contains("NEVER_LEASED"),
		"the over-cap bytes never crossed"
	);
	assert!(
		stub.embed_max.load(Ordering::SeqCst) <= blob_max,
		"nothing over the lease's cap ever reached an upstream"
	);
	assert!(
		status["judgments"].as_u64() >= Some(6),
		"every question and every refusal is a cached row: {status}"
	);

	// What was left: the source dir and the paste, as units, and neither
	// is a card
	let (code, left) = door(&librarian, "GET", "/left", None, &cookie);
	assert_eq!(code, 200, "{left}");
	let left_paths: Vec<&str> = left
		.as_array()
		.unwrap()
		.iter()
		.map(|r| r["path"].as_str().unwrap())
		.collect();
	assert!(
		left_paths.iter().any(|p| p.ends_with("/src"))
			&& left_paths.iter().any(|p| p.starts_with("chain/")),
		"{left}"
	);
	let (_, cards) = door(&librarian, "GET", "/proposals", None, &cookie);
	let groups: Vec<&str> = cards
		.as_array()
		.unwrap()
		.iter()
		.map(|g| g["group"].as_str().unwrap())
		.collect();
	assert_eq!(groups.len(), 4, "three piles and the residue: {cards}");
	assert!(
		groups
			.iter()
			.all(|g| !g.ends_with("/src") && !g.starts_with("chain/"))
	);
	assert_eq!(
		status["proposals_open"],
		json!(11),
		"nine labeled scans + the residue's two: {status}"
	);
}

// ── the look, told facts and search ───────────────────────────────

/// One authenticated call at the librarian's own door.
fn door(
	librarian: &Lanli,
	method: &str,
	path: &str,
	body: Option<&str>,
	cookie: &str,
) -> (u16, Value) {
	let (status, text) = request(librarian.port, method, path, body, Some(cookie));
	(status, node::json(&text))
}

/// The librarian's eyes and memory, live (docs/lanli.md, "The look, told
/// facts and search"): one real picture through the real pipeline — dacru
/// → media → lanli — media's real JPEG thumb door, the small model canned.
/// What must hold:
///
/// - the look lands: the facet leaf carries the model's caption;
/// - search answers in the model's words (`paddle`), then — after `POST
///   /told` — in the person's own (`grandma`), and the person's words
///   outrank the model's;
/// - told rows read back, scope to their owner, and only the author takes
///   one back;
/// - a second sweep spends nothing: seen once, cached forever.
#[test]
fn the_look_remembers_and_answers_in_your_words() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (stub, upstream) = stub_upstream(&rt);

	let box_ = Spawn::new("lanli", "look").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "look_home");
	let mut librarian =
		lanli_at(&box_, &scratch.join("librarian"), node::free_port(), &[(
			"LANLI_UPSTREAM_SMALL_URL",
			upstream.clone(),
		)]);

	// One real picture, ingested exactly as a human would
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	put(&root, "photos/one.png", PIXEL);
	let b3 = blake3::hash(PIXEL).to_hex().to_string();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// The look lands on the leaf — an eventually: probe, thumb, a sweep
	let settled = poll(SETTLE, Duration::from_millis(500), || {
		let images = ask(&rt, librarian.port, &cookie, "facets/kind/image").ok()?;
		let leaf = images["files"]
			.as_array()?
			.iter()
			.find(|f| f["b3"] == json!(b3))?
			.clone();
		leaf["caption"].as_str()?;
		let status = ask(&rt, librarian.port, &cookie, "status").ok()?;
		Some((leaf, status))
	});
	let Some((leaf, status)) = settled else {
		let status = ask(&rt, librarian.port, &cookie, "status").unwrap_or_default();
		librarian.child.kill().ok();
		panic!(
			"the look never landed (is media's /librarian/thumb door there?).\n— status —\n{status}\n— lanli said —\n{}\n— the box said —\n{}",
			librarian.out.lock().unwrap(),
			box_.output()
		);
	};
	assert_eq!(
		leaf["caption"],
		json!("A paddle boat floats on a lake in front of a bridge in a park."),
		"the model's words, verbatim, on the leaf: {leaf}"
	);
	assert_eq!(
		stub.look_calls.load(Ordering::SeqCst),
		1,
		"one picture, one look"
	);
	assert_eq!(
		status["last_pass"]["look_budget"],
		json!(64),
		"…under the default cap"
	);
	let seen_at = status["last_pass"]["when"].as_u64().unwrap();

	// Search, in the model's words
	let (code, rows) = door(&librarian, "GET", "/search?q=paddle", None, &cookie);
	assert_eq!(code, 200, "{rows}");
	assert_eq!(rows[0]["b3"], json!(b3), "{rows}");
	assert_eq!(rows[0]["name"], "one.png");
	assert!(rows[0]["caption"].as_str().unwrap().contains("paddle boat"));
	let by_caption = rows[0]["score"].as_u64().unwrap();
	let (code, _) = door(&librarian, "GET", "/search?q=", None, &cookie);
	assert_eq!(code, 400, "nothing asked is a refusal, not an empty list");
	let (_, rows) = door(&librarian, "GET", "/search?q=grandma", None, &cookie);
	assert_eq!(rows, json!([]), "nobody has said grandma yet");

	// Tell it something, in your own words — a hash you don't own rides
	// along and is dropped quietly
	let body = json!({
		"b3s": [b3, "ff".repeat(32)],
		"text": "grandma's lake trip, the summer we all went",
	});
	let (code, told) = door(
		&librarian,
		"POST",
		"/told",
		Some(&body.to_string()),
		&cookie,
	);
	assert_eq!(code, 200, "{told}");
	assert_eq!(told["b3s"], json!([b3]), "only what's yours: {told}");
	assert_eq!(told["by"], "john12");
	let told_id = told["id"].as_str().unwrap().to_string();
	assert!(told_id.contains('_'), "a quint id: {told_id}");

	// …and search answers in those words, ranked above the model's
	let (_, rows) = door(&librarian, "GET", "/search?q=grandma", None, &cookie);
	assert_eq!(rows[0]["b3"], json!(b3), "{rows}");
	assert!(
		rows[0]["score"].as_u64().unwrap() > by_caption,
		"your words outrank the model's: {rows}"
	);
	// The row reads back, and rides the leaf
	let (_, rows) = door(&librarian, "GET", &format!("/told?b3={b3}"), None, &cookie);
	assert_eq!(rows.as_array().unwrap().len(), 1, "{rows}");
	assert_eq!(rows[0]["id"], json!(told_id));
	let images = ask(&rt, librarian.port, &cookie, "facets/kind/image").unwrap();
	let leaf = images["files"]
		.as_array()
		.unwrap()
		.iter()
		.find(|f| f["b3"] == json!(b3))
		.unwrap();
	assert_eq!(
		leaf["told"][0]["text"],
		"grandma's lake trip, the summer we all went"
	);
	// Nothing you don't own can be told about
	let (code, why) = door(
		&librarian,
		"POST",
		"/told",
		Some(&json!({ "b3s": ["ff".repeat(32)], "text": "nope" }).to_string()),
		&cookie,
	);
	assert_eq!(code, 400, "{why}");

	// Scoped: a second member sees none of it — not the leaf, not the
	// search hit, not the told row — and can't take it back
	node::new_member(&box_, &cookie, "nadia1", "nadia1");
	let nadia = node::login(&box_, "nadia1", "nadia1");
	let (_, rows) = door(&librarian, "GET", "/search?q=grandma", None, &nadia);
	assert_eq!(rows, json!([]));
	let (_, rows) = door(&librarian, "GET", &format!("/told?b3={b3}"), None, &nadia);
	assert_eq!(rows, json!([]));
	let (code, _) = door(
		&librarian,
		"DELETE",
		&format!("/told/{told_id}"),
		None,
		&nadia,
	);
	assert_eq!(code, 403, "not hers to take back");

	// A second sweep spends nothing: seen once, cached forever
	let later = poll(SETTLE, Duration::from_millis(250), || {
		let status = ask(&rt, librarian.port, &cookie, "status").ok()?;
		(status["last_pass"]["when"].as_u64()? >= seen_at + 3).then_some(status)
	})
	.expect("another sweep");
	assert_eq!(later["last_pass"]["look_calls"], json!(0), "{later}");
	assert_eq!(
		stub.look_calls.load(Ordering::SeqCst),
		1,
		"never looked twice"
	);
	assert_eq!(later["told"], json!(1), "what was said is still there");

	// The author takes it back; the words are gone from search
	let (code, _) = door(
		&librarian,
		"DELETE",
		&format!("/told/{told_id}"),
		None,
		&cookie,
	);
	assert_eq!(code, 200);
	let (_, rows) = door(&librarian, "GET", "/search?q=grandma", None, &cookie);
	assert_eq!(rows, json!([]));
	let (code, _) = door(
		&librarian,
		"DELETE",
		&format!("/told/{told_id}"),
		None,
		&cookie,
	);
	assert_eq!(code, 404, "gone is gone");
}

// ── batches — the librarian asks ────────────────────────────────────

/// A drop of undated scans is ONE question (docs/lanli.md, "Batches — the
/// librarian asks"): three pictures with no EXIF and no date in the name,
/// ingested together, through the real pipeline. What must hold:
///
/// - the librarian asks once: one `batch/…` group, `kind: "question"`,
///   `count: 3`, an answer shape — and never a date on the timeline by
///   itself (the rows move nothing);
/// - an accept without a date is refused in plain words; with one, the
///   reply is `taken` ops (plus their undo) and, for the text, a told row;
/// - the ops run against media with the user's own token land the date at
///   `told` confidence, and the words are searchable;
/// - the next sweep sees the dates: the batch is gone, and the date facet
///   files the three under the year the person said.
/// A drop of undated scans is one group and one question (docs/lanli.md,
/// "Cards"): the judgment asks, the card carries the question and the
/// guess, an answer dates the members through the person's own token and
/// tells the librarian what they said — and, dated, the librarian files
/// them by day on its own and hands back a receipt with undo.
#[test]
fn a_drop_of_undated_scans_is_one_question() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (stub, upstream) = stub_upstream(&rt);
	let box_ = Spawn::new("lanli", "drop").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "drop_home");
	let mut librarian =
		lanli_at(&box_, &scratch.join("librarian"), node::free_port(), &[(
			"LANLI_UPSTREAM_URL",
			upstream.clone(),
		)]);

	// Three scans by hand into the gallery, seconds apart: no header, no
	// date in the name, no stamp (a bare POST) — the clock chains them
	let names = ["Scan-R1-026.jpg", "Scan-R1-027.jpg", "Scan-R1-028.jpg"];
	let mut b3s: Vec<String> = Vec::new();
	for name in names {
		let bytes = magic(JPEG, name);
		b3s.push(blake3::hash(&bytes).to_hex().to_string());
		let res = node::request_bytes(
			box_.ports.media,
			"POST",
			&format!("/media?filename={name}"),
			Some(&bytes),
			Some(&cookie),
		);
		assert_eq!(
			res.status,
			200,
			"the drop lands: {}",
			String::from_utf8_lossy(&res.body)
		);
		let body = String::from_utf8_lossy(&res.body).into_owned();
		let id = serde_json::from_str::<serde_json::Value>(&body).unwrap_or_default()["id"]
			.as_str()
			.unwrap_or_else(|| panic!("the drop's reply names no id: {body}"))
			.to_string();
		let (code, _) = node::request(
			box_.ports.media,
			"PATCH",
			&format!("/media/{id}"),
			Some(&json!({ "name": name }).to_string()),
			Some(&cookie),
		);
		assert_eq!(code, 200, "the drop takes its name");
	}

	// The question derives — an eventually: a sweep, a judgment
	let settled = poll(SETTLE, Duration::from_millis(500), || {
		let (code, cards) = door(&librarian, "GET", "/proposals", None, &cookie);
		if code != 200 {
			return None;
		}
		cards
			.as_array()?
			.iter()
			.find(|g| {
				g["group"].as_str().is_some_and(|b| b.starts_with("chain/"))
					&& g["count"] == json!(3)
			})
			.cloned()
	});
	let Some(card) = settled else {
		librarian.child.kill().ok();
		panic!(
			"the question never derived.\n— lanli said —\n{}\n— the box said —\n{}",
			librarian.out.lock().unwrap(),
			box_.output()
		);
	};
	let group = card["group"].as_str().unwrap().to_string();
	assert_eq!(card["kind"], "question", "{card}");
	assert_eq!(card["question"], "When were these taken?");
	assert_eq!(card["answer"], json!({ "type": "date" }));
	assert_eq!(card["what"], "a pile of scans with no date", "{card}");
	assert_eq!(
		card["when_guess"], "1990s",
		"a guess rides the card: {card}"
	);
	// One group, one question — and a call per time the sweep caught the
	// drop mid-landing (media pings on every upload, so the chain may have
	// been judged at one, two and three members): never more than that
	let calls = stub.big_calls.load(Ordering::SeqCst);
	assert!(
		(1..=3).contains(&calls),
		"one group, at most a call per landing: {calls}"
	);
	let rows = card["rows"].as_array().unwrap();
	assert_eq!(rows.len(), 3);
	let mut row_names: Vec<&str> =
		rows.iter().map(|r| r["name"].as_str().unwrap()).collect();
	row_names.sort();
	assert_eq!(row_names, names);
	assert!(
		rows
			.iter()
			.all(|r| r["to"] == json!("") && r["kind"] == json!("image")),
		"a question moves nothing: {rows:?}"
	);
	// Nothing dated by itself: no dates card, and the guess never landed
	let (_, cards) = door(&librarian, "GET", "/proposals", None, &cookie);
	assert!(
		cards
			.as_array()
			.unwrap()
			.iter()
			.all(|g| g["group"] != json!("dates")),
		"no date to file by yet: {cards}"
	);

	// A word back, first: the rows come down, the librarian reads the
	// words and thinks again — and the question comes back wearing them
	let (code, replied) = door(
		&librarian,
		"POST",
		"/proposals/reply",
		Some(&json!({ "group": group, "text": "polaroids from the lake" }).to_string()),
		&cookie,
	);
	assert_eq!(code, 200, "{replied}");
	assert_eq!(replied["count"], 3, "{replied}");
	let back = poll(SETTLE, Duration::from_millis(500), || {
		let (code, cards) = door(&librarian, "GET", "/proposals", None, &cookie);
		if code != 200 {
			return None;
		}
		cards
			.as_array()?
			.iter()
			.find(|g| {
				g["group"] == json!(group) && g["said"] == json!("polaroids from the lake")
			})
			.cloned()
	});
	let Some(back) = back else {
		librarian.child.kill().ok();
		panic!(
			"the question never came back after a reply.\n— lanli said —\n{}",
			librarian.out.lock().unwrap()
		);
	};
	assert_eq!(back["kind"], "question", "{back}");
	assert_eq!(back["count"], json!(3), "{back}");
	assert!(
		stub
			.big_saw
			.lock()
			.unwrap()
			.contains("told: \"polaroids from the lake\""),
		"the words reached the model"
	);
	assert!(
		back["from"]
			.as_str()
			.is_some_and(|f| f.starts_with("one by one, ")),
		"a card says where its files came from: {back}"
	);

	// No answer at all: a refusal in plain words, nothing flipped
	let (code, why) = request(
		librarian.port,
		"POST",
		"/proposals/accept",
		Some(&json!({ "group": group }).to_string()),
		Some(&cookie),
	);
	assert_eq!(code, 400, "{why}");
	assert!(why.contains("Say something"), "{why}");
	let (code, _) = door(
		&librarian,
		"POST",
		"/proposals/accept",
		Some(&json!({ "group": group, "answer": { "date": "soon" } }).to_string()),
		&cookie,
	);
	assert_eq!(code, 400);

	// The answer: a month, and a few words
	let (code, accepted) = door(
		&librarian,
		"POST",
		"/proposals/accept",
		Some(
			&json!({
				"group": group,
				"answer": { "date": "1999-07", "text": "the lake trip" },
			})
			.to_string(),
		),
		&cookie,
	);
	assert_eq!(code, 200, "{accepted}");
	assert_eq!(accepted["count"], 3);
	let ops = accepted["ops"].as_array().unwrap();
	assert_eq!(ops.len(), 3, "{accepted}");
	// 1999-07-01, noon UTC
	let ts = 930_787_200 + 12 * 3600;
	assert!(
		ops
			.iter()
			.all(|op| op["door"] == json!("taken")
				&& op["body"] == json!({ "taken": { "ts": ts } })),
		"{ops:?}"
	);
	let undo = accepted["undo_ops"].as_array().unwrap();
	assert_eq!(undo.len(), 3);
	let told = &accepted["told"];
	assert_eq!(told["text"], "the lake trip", "{accepted}");
	assert_eq!(told["by"], "john12");
	let mut told_b3s: Vec<&str> = told["b3s"]
		.as_array()
		.unwrap()
		.iter()
		.map(|v| v.as_str().unwrap())
		.collect();
	told_b3s.sort();
	let mut want = b3s.clone();
	want.sort();
	assert_eq!(told_b3s, want, "told about every member");
	let (_, cards) = door(&librarian, "GET", "/proposals", None, &cookie);
	assert_eq!(cards, json!([]), "asked and answered");

	// The client runs the ops — the user's own token, media's record door.
	// lanli never did: the records are still undated until now
	for op in ops {
		let id = op["media"].as_str().unwrap();
		let (code, res) = request(
			box_.ports.media,
			"PATCH",
			&format!("/{id}"),
			Some(&op["body"].to_string()),
			Some(&cookie),
		);
		assert_eq!(code, 200, "media takes the date:\n{res}");
		let record = node::json(&res);
		assert_eq!(record["taken"]["confidence"], "told", "{record}");
		assert_eq!(record["taken"]["ts"], json!(ts));
	}

	// The words are searchable, over every member
	let (code, hits) = door(&librarian, "GET", "/search?q=lake", None, &cookie);
	assert_eq!(code, 200, "{hits}");
	let mut hit_b3s: Vec<&str> = hits
		.as_array()
		.unwrap()
		.iter()
		.map(|h| h["b3"].as_str().unwrap())
		.collect();
	hit_b3s.sort();
	assert_eq!(hit_b3s, want, "{hits}");

	// The next sweep sees the dates: the three file under the year the
	// person said, and — dated now — the librarian files them by day on
	// its own: a receipt, with undo
	let july = poll(SETTLE, Duration::from_millis(500), || {
		let july = ask(&rt, librarian.port, &cookie, "facets/date/1999/07").ok()?;
		(july["files"].as_array()?.len() == 3).then_some(july)
	})
	.expect("the told dates reach the librarian");
	let mut filed: Vec<&str> = july["files"]
		.as_array()
		.unwrap()
		.iter()
		.map(|f| f["name"].as_str().unwrap())
		.collect();
	filed.sort();
	assert_eq!(filed, names);
	let receipt = poll(SETTLE, Duration::from_millis(500), || {
		let (_, cards) = door(&librarian, "GET", "/proposals", None, &cookie);
		cards
			.as_array()?
			.iter()
			.find(|g| g["group"] == json!("dates") && g["kind"] == json!("receipt"))
			.cloned()
	})
	.expect("the librarian files dated pictures by itself");
	assert_eq!(receipt["count"], 3, "{receipt}");
	assert!(
		receipt["receipt"]["text"]
			.as_str()
			.unwrap()
			.starts_with("Filed 3 by the day"),
		"{receipt}"
	);
	assert_eq!(receipt["receipt"]["undo"], true);
	assert!(
		receipt["rows"][0]["to"]
			.as_str()
			.unwrap()
			.starts_with("tree/photos/1999/07/"),
		"{receipt}"
	);
	// One tap puts it back: the librarian's own undo, and the card is gone
	let (code, undone) = door(
		&librarian,
		"POST",
		"/proposals/undo",
		Some(&json!({ "group": "dates" }).to_string()),
		&cookie,
	);
	assert_eq!(code, 200, "{undone}");
	assert_eq!(undone["count"], 3);
	let (_, cards) = door(&librarian, "GET", "/proposals", None, &cookie);
	assert!(
		cards
			.as_array()
			.unwrap()
			.iter()
			.all(|g| g["group"] != json!("dates")),
		"undone, and it remembers: {cards}"
	);
}

/// A place of your own: the librarian wanted `home/taxes`, the person says
/// `letters/2019` — accept with `answer.to` files the card there instead,
/// under `home/`, and the librarian remembers where this person files
/// such things.
#[test]
fn a_place_of_your_own_files_the_card_there() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (_stub, upstream) = stub_upstream(&rt);
	let box_ = Spawn::new("lanli", "place").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "place_home");
	let mut librarian =
		lanli_at(&box_, &scratch.join("librarian"), node::free_port(), &[(
			"LANLI_UPSTREAM_URL",
			upstream.clone(),
		)]);

	let name = "Tax-Letter-1.jpg";
	let bytes = magic(JPEG, name);
	let b3 = blake3::hash(&bytes).to_hex().to_string();
	let res = node::request_bytes(
		box_.ports.media,
		"POST",
		&format!("/media?filename={name}"),
		Some(&bytes),
		Some(&cookie),
	);
	assert_eq!(res.status, 200, "{}", String::from_utf8_lossy(&res.body));
	let body = String::from_utf8_lossy(&res.body).into_owned();
	let id = serde_json::from_str::<serde_json::Value>(&body).unwrap_or_default()["id"]
		.as_str()
		.unwrap_or_else(|| panic!("the drop's reply names no id: {body}"))
		.to_string();
	let (code, _) = node::request(
		box_.ports.media,
		"PATCH",
		&format!("/media/{id}"),
		Some(&json!({ "name": name }).to_string()),
		Some(&cookie),
	);
	assert_eq!(code, 200);

	// The librarian's own place: a card for home/taxes
	let card = poll(SETTLE, Duration::from_millis(500), || {
		let (code, cards) = door(&librarian, "GET", "/proposals", None, &cookie);
		if code != 200 {
			return None;
		}
		cards
			.as_array()?
			.iter()
			.find(|g| g["to"] == json!("tree/home/taxes") && g["count"] == json!(1))
			.cloned()
	});
	let Some(card) = card else {
		librarian.child.kill().ok();
		panic!(
			"the card never derived.\n— lanli said —\n{}",
			librarian.out.lock().unwrap()
		);
	};
	let group = card["group"].as_str().unwrap().to_string();

	// Nowhere is a 400; somewhere files it there, as the person
	let (code, why) = request(
		librarian.port,
		"POST",
		"/proposals/accept",
		Some(&json!({ "group": group, "answer": { "to": "/" } }).to_string()),
		Some(&cookie),
	);
	assert_eq!(code, 400, "{why}");
	let (code, accepted) = door(
		&librarian,
		"POST",
		"/proposals/accept",
		Some(&json!({ "group": group, "answer": { "to": "letters/2019" } }).to_string()),
		&cookie,
	);
	assert_eq!(code, 200, "{accepted}");
	assert_eq!(accepted["count"], 1, "{accepted}");
	let ops = accepted["ops"].as_array().unwrap();
	let dirs: Vec<String> = ops
		.iter()
		.filter(|op| op["door"] == json!("mkdir"))
		.map(|op| {
			let b = &op["body"];
			format!(
				"{}/{}",
				b["parent"].as_str().unwrap(),
				b["name"].as_str().unwrap()
			)
			.trim_start_matches('/')
			.to_string()
		})
		.collect();
	assert_eq!(
		dirs,
		["home", "home/letters", "home/letters/2019"],
		"{ops:?}"
	);
	let link = ops
		.iter()
		.find(|op| op["door"] == json!("link"))
		.unwrap_or_else(|| panic!("no link op: {ops:?}"));
	assert_eq!(link["body"]["parent"], "home/letters/2019", "{link}");
	assert_eq!(link["body"]["name"], name, "{link}");
	assert_eq!(link["body"]["blake3"], b3, "{link}");

	// Gone from the cards; remembered against the file
	let (_, cards) = door(&librarian, "GET", "/proposals", None, &cookie);
	assert!(
		cards
			.as_array()
			.unwrap()
			.iter()
			.all(|g| g["group"] != json!(group)),
		"{cards}"
	);
	let (code, about) = door(&librarian, "GET", &format!("/about?b3={b3}"), None, &cookie);
	assert_eq!(code, 200, "{about}");
	assert!(
		about["told"]
			.as_array()
			.into_iter()
			.flatten()
			.any(|t| t["text"] == json!("→ home/letters/2019")),
		"the place is told: {about}"
	);
	librarian.child.kill().ok();
}
