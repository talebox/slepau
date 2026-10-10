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
//!   proves the probe-only pass (kurji's ask #2): the file's on-disk mtime
//!   is *now*, so only the header media probed can have filed it in 2019;
//! - `by-kind/` groups match;
//! - zero blob bytes were fetched to judge — the sweep's own account says
//!   0, and kurji's blob door refuses the librarian by design (pinned in
//!   kurji's unit tests);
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
//! librarian reaches through the box's own Models list ([`node::models`]:
//! a catalogue row per model, a binding per job). The byte lease is kurji's
//! real door; only the model is canned.
//!
//! The third is **the look, told facts and search** (docs/lanli.md, the
//! section of that name): one real picture through the real pipeline,
//! kurji's real JPEG thumb door, the multimodal model canned — the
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

use common::utils::MutexRecover;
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
/// ("LANLI_SOCKET", …)`. `extra` is per-suite env — budgets, cadences and
/// the like. **Which model answers which job is not env**
/// (`common::models::ask`): it is the `knobs.json` beside this process's
/// pool, so `dir` is the librarian's home (its `TALEBOX_DATA`) and a
/// suite points the models at its stub with [`node::models`] before
/// calling here.
pub(crate) fn lanli_at(
	box_: &Node,
	dir: &Path,
	port: u16,
	extra: &[(&str, String)],
) -> Lanli {
	// The re-exec, via the harness (docs/dedup_2026-08-30.md 2.19).
	let mut cmd = node::sidecar("lanli::lanli_child", &[("IT_LANLI", "1".into())]);
	cmd
		.env("LOG_LEVEL", "info")
		// The librarian's own home: its pool, its log, its vector sidecars
		// and its savefile all come off this one name (`common::home`), so
		// nothing here can leave a path behind in the box's own folder.
		.env("TALEBOX_DATA", dir)
		.env("LANLI_SOCKET", format!("127.0.0.1:{port}"))
		.env("LANLI_URL", format!("http://127.0.0.1:{port}"))
		.env(
			"LANLI_KURJI_URL",
			format!("http://127.0.0.1:{}", box_.ports.kurji),
		)
		// A brisk cadence for the test — a knob on the shipped loop, not a
		// different code path (the pings are what make it prompt anyway)
		.env("LANLI_SWEEP_SECS", "2")
		// lanli's doors carry the same per-ip limiter chunk and auth do
		// (`lanli::serve`, R8), and this suite drives them far harder than
		// a household ever will: three socket asks every 250 ms while it
		// waits for a sweep to settle. Same lift `node::env` gives the box
		// and `scripts/stack.nu` gives the stack — the limit is real
		// everywhere else, including dev.
		.env("RATE_LIMIT_FACTOR", "1000")
		.envs(extra.iter().map(|(k, v)| (k.to_string(), v.clone())));
	// The box's identity — its PASETO pair, its watermark and the record in
	// force — linked into the librarian's home, so the box's cookies verify
	// here and this service's token verifies at kurji's librarian door.
	node::share_the_box_with(&mut cmd, box_, dir);
	let mut child = cmd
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
/// same builder kurji's probe tests use. No image data at all: the point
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
			librarian.out.mlock(),
			box_.output()
		);
	};

	// The cost promise, from the sweep's own account: judged from facts
	// alone, not a content byte fetched. (kurji's blob door refusing the
	// librarian outright is pinned in kurji's unit tests.)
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
			json!("describe_group"),
			"the judgment hands the model its one tool"
		);
		stub.big_calls.fetch_add(1, Ordering::SeqCst);
		stub.big_saw.mlock().push_str(user);
		if user.contains("main.go") || user.contains("one by one") {
			// (The paste has no name of its own — its group reads "one by
			// one", a chain of one — and no content ever reaches this model.)
			r#"{"what": "a source file nobody keeps", "shelf": "system", "confidence": 0.9, "reason": "Code, not a keepsake."}"#
		} else if user.contains("/solo") {
			r#"{"what": "a till receipt and an export", "shelf": "keep", "label": "paperwork/receipts", "confidence": 0.8, "reason": "Reads like a till receipt."}"#
		} else {
			r#"{"what": "scans of tax letters", "shelf": "keep", "label": "home/taxes", "confidence": 0.9, "reason": "Scans of tax letters."}"#
		}
	} else {
		// The read: a text's head, to the small model
		stub.small_calls.fetch_add(1, Ordering::SeqCst);
		stub.small_saw.mlock().push_str(user);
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
/// lanli — with the household models stubbed at the Models list. What must
/// hold (docs/lanli.md, "Judgment", seam 2's `describe_group`):
///
/// - every group is judged once — three piles, a residue dir, a source
///   dir and a gallery paste: six calls ever, cached forever after — and
///   the budget is a wall *per sweep*;
/// - a topic label lands as a `label/…` facet over every member it
///   covers — never a move, never a card;
/// - the reads see a text's head through kurji's real byte lease, and
///   the lease's cap holds: over-cap content is a named skip, its bytes
///   never seen by any upstream; the big model never sees content at all;
/// - a `shelf: system` description earns no topic label, but is never
///   hidden either — it still counts in the facts table, findable by
///   kind like everything else the librarian ever saw.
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
	let home = scratch.join("librarian");
	let blob_max: usize = 256 * 1024; // lanli's default lease cap, restated
	// Three rows at the one stub, named as `config/knobs.toml` used to
	// default them: the judgment's big one, the read's small one, and the
	// embedding one the vectors are keyed by — the stub tells the big one's
	// judgments from the small one's reads by name.
	node::models(&home, &[
		("models.judge", "household-big", &upstream),
		("models.quick", "household-small", &upstream),
		("models.embed", "household-embed", &upstream),
	]);
	let mut librarian = lanli_at(&box_, &home, node::free_port(), &[
		// Six groups against a budget of two: the wall has to show, and
		// the next sweeps have to finish the job
		("LANLI_JUDGE_BUDGET", "2".into()),
		// This suite's fixture files are written fresh, so their mtime is
		// "now" — the watch discipline gate (`docs/kurji.md`, seam 7) would
		// otherwise hold every judgment back for a real `SETTLE_SECS`. Zero
		// here keeps this test about the budget wall, not settling; the
		// gate itself is pinned in `pass.rs`'s own unit tests against a
		// controlled clock.
		("LANLI_SETTLE_SECS", "0".into()),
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
		box_.ports.kurji,
		"POST",
		"/kurji",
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
		let receipts = ask(
			&rt,
			librarian.port,
			&cookie,
			"facets/label/paperwork/receipts",
		)
		.ok()?["files"]
			.as_array()?
			.len();
		(labeled == 9 && receipts == 2).then_some(status)
	});
	let Some(status) = settled else {
		librarian.child.kill().ok();
		panic!(
			"the judgments never settled.\n— lanli said —\n{}\n— the box said —\n{}",
			librarian.out.mlock(),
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
		stub.small_saw.mlock().contains("3 pears, 1 ladder"),
		"the read saw the residue's bytes — the lease served them"
	);
	for secret in [
		"3 pears",
		"NEVER_LEASED",
		"NOBODYS_KEEPSAKE",
		"NOWHERE_TO_REASON_FROM",
	] {
		assert!(
			!stub.big_saw.mlock().contains(secret),
			"content never reaches the big model: {secret}"
		);
	}
	// The cap: the over-cap file was never leased whole to anybody — not
	// read, not embedded — and the skip is named, not silent
	assert!(
		!stub.small_saw.mlock().contains("NEVER_LEASED"),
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

	// The source dir and the gallery paste were described `shelf: system`
	// — they earn no topic label (the two facets above are exact: 9 and
	// 2, with nothing spilling over) — but the librarian never hides what
	// it saw: both still count in the facts table, findable by kind like
	// everything else.
	assert_eq!(
		status["facts"].as_u64(),
		Some(13),
		"nine scans + the residue's two + the source file + the paste — \
		 a system shelf is never a hidden one: {status}"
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
/// → media → lanli — kurji's real JPEG thumb door, the small model canned.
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
	let home = scratch.join("librarian");
	// The look is the quick row's job, and this cell judges nothing: the
	// quick row is the only one bound.
	node::models(&home, &[("models.quick", "household-small", &upstream)]);
	let mut librarian = lanli_at(&box_, &home, node::free_port(), &[
		// A fresh fixture file's mtime is "now" — zero the watch-discipline
		// window (`docs/kurji.md`, seam 7) so this stays a test about the
		// look landing, not about settling; that gate has its own coverage
		// in `pass.rs`'s unit tests.
		("LANLI_SETTLE_SECS", "0".into()),
	]);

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
			"the look never landed (is kurji's /librarian/thumb door there?).\n— status —\n{status}\n— lanli said —\n{}\n— the box said —\n{}",
			librarian.out.mlock(),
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

// ── seam 3: corrections land in place ────────────────────────────────

/// One canned answer to whatever `POST /correct` (through `/when`'s own
/// reader) asks: a date, no place, and the sentence's rest — enough to
/// prove the reader sits behind the door without re-implementing it.
async fn stub_when(axum::Json(_body): axum::Json<Value>) -> axum::Json<Value> {
	axum::Json(json!({
		"choices": [ { "message": {
			"content": null,
			"tool_calls": [ { "id": "call_1", "type": "function",
				"function": {
					"name": "read_when",
					"arguments": r#"{"date": "1999", "place": null, "note": "at the lake"}"#,
				} } ],
		} } ],
		"usage": { "total_tokens": 12 },
	}))
}

fn stub_when_upstream(rt: &tokio::runtime::Runtime) -> String {
	let app =
		axum::Router::new().route("/v1/chat/completions", axum::routing::post(stub_when));
	let listener = rt
		.block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
		.unwrap();
	let addr = listener.local_addr().unwrap();
	rt.spawn(async move { axum::serve(listener, app).await.unwrap() });
	format!("http://{addr}")
}

/// **The seam 3 gate** (docs/lanli.md, "Corrections"): "summer 1999 at
/// the lake" typed through `POST /correct` reads a date out of the
/// sentence with the same reader `/when` uses, hands the caller exactly
/// what to PATCH (lanli never applies it — no model is even asked to
/// probe media, the correction only remembers the word), and `/resolve`
/// — the door kurji's views ask meaning through — finds the photo by
/// that word with no model call at all. `DELETE /told/{id}` takes it all
/// back: the next `/about` and the next `/resolve` both forget.
#[test]
fn correcting_reads_a_date_and_taking_it_back_forgets_it_everywhere() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let upstream = stub_when_upstream(&rt);

	let box_ = Spawn::new("lanli", "correct").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "correct_home");
	let home = scratch.join("librarian");
	// The reader behind `/when` and `/correct` is the judge row's job.
	node::models(&home, &[("models.judge", "household-big", &upstream)]);
	let librarian = lanli_at(&box_, &home, node::free_port(), &[]);

	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	put(&root, "photos/one.png", PIXEL);
	let b3 = blake3::hash(PIXEL).to_hex().to_string();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// The floor lands with no model call at all
	let media_id = poll(SETTLE, Duration::from_millis(250), || {
		let images = ask(&rt, librarian.port, &cookie, "facets/kind/image").ok()?;
		images["files"]
			.as_array()?
			.iter()
			.find(|f| f["b3"] == json!(b3))?
			.get("media")?
			.as_str()
			.map(String::from)
	})
	.expect("the floor never needs a model");

	// The correction: one sentence, read into a date and the rest — the
	// caller learns exactly what to PATCH (kurji/kurji/{id}'s `taken`,
	// as the person), never applied here
	let body = json!({ "b3s": [b3], "text": "summer 1999 at the lake" });
	let (code, corrected) = door(
		&librarian,
		"POST",
		"/correct",
		Some(&body.to_string()),
		&cookie,
	);
	assert_eq!(code, 200, "{corrected}");
	assert_eq!(corrected["date"], "1999");
	assert_eq!(corrected["text"], "at the lake", "the reader's note");
	assert_eq!(
		corrected["members"],
		json!([{ "b3": b3, "media": media_id }]),
		"{corrected}"
	);
	let told_id = corrected["id"].as_str().unwrap().to_string();

	let (_, about) = door(&librarian, "GET", &format!("/about?b3={b3}"), None, &cookie);
	assert_eq!(about["told"][0]["date"], "1999", "{about}");

	// /resolve — the door kurji's views ask meaning through — finds it by
	// the word, from the index alone
	let resolve = |cookie: &str| {
		door(
			&librarian,
			"POST",
			"/resolve",
			Some(&json!({ "filters": [{ "text": "lake" }] }).to_string()),
			cookie,
		)
	};
	let (_, resolved) = resolve(&cookie);
	assert_eq!(resolved["ids"], json!([media_id]), "{resolved}");

	// Nothing you don't own can be corrected
	let (code, why) = door(
		&librarian,
		"POST",
		"/correct",
		Some(&json!({ "b3s": ["ff".repeat(32)], "text": "nope" }).to_string()),
		&cookie,
	);
	assert_eq!(code, 400, "{why}");

	// Scoped: a second member finds nothing through /resolve either
	node::new_member(&box_, &cookie, "nadia2", "nadia2");
	let nadia = node::login(&box_, "nadia2", "nadia2");
	let (_, resolved) = resolve(&nadia);
	assert_eq!(resolved["ids"], json!([]));

	// DELETE takes it back completely — the next render forgets, both in
	// /about and in /resolve
	let (code, _) = door(
		&librarian,
		"DELETE",
		&format!("/told/{told_id}"),
		None,
		&cookie,
	);
	assert_eq!(code, 200);
	let (_, about) = door(&librarian, "GET", &format!("/about?b3={b3}"), None, &cookie);
	assert!(about.get("told").is_none(), "{about}");
	let (_, resolved) = resolve(&cookie);
	assert_eq!(resolved["ids"], json!([]), "forgotten: {resolved}");
}

// ── the new join: a told label reaching a kurji view ───────────────────

/// What this test's canned reader always answers `POST /correct`'s
/// sentence with: no date, a place (the reader's cue for `Told.label`),
/// the sentence as the note — enough to prove the join without needing
/// the reader to actually parse English (`stub_when` above already pins
/// that it sits behind the door; this one exists only to hand back a
/// `place`, which `stub_when` never does).
async fn stub_when_place(axum::Json(_body): axum::Json<Value>) -> axum::Json<Value> {
	axum::Json(json!({
		"choices": [ { "message": {
			"content": null,
			"tool_calls": [ { "id": "call_1", "type": "function",
				"function": {
					"name": "read_when",
					"arguments": r#"{"date": null, "place": "wedding", "note": "put it in wedding"}"#,
				} } ],
		} } ],
		"usage": { "total_tokens": 12 },
	}))
}

fn stub_when_place_upstream(rt: &tokio::runtime::Runtime) -> String {
	let app = axum::Router::new()
		.route("/v1/chat/completions", axum::routing::post(stub_when_place));
	let listener = rt
		.block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
		.unwrap();
	let addr = listener.local_addr().unwrap();
	rt.spawn(async move { axum::serve(listener, app).await.unwrap() });
	format!("http://{addr}")
}

/// **The new join** (`docs/kurji.md`: "lanli writes the placards; the
/// user's hands do all the placing" — and the placard still has to
/// *reach* a view somehow): a label a person told through `POST
/// /lanli/correct` resolves into a real kurji view's own membership
/// (`GET /kurji/views/{id}`, kurji's `Filter::Label`) — **in-process,
/// since `docs/lanli_plan.md` §5.2**, not through `POST /lanli/resolve`
/// as it once did. Media needs its own `LANLI_SOCKET` only for the
/// `/lanli/correct` that writes the placard — the box carries it exactly
/// the way `mount_facets.rs`'s rooms already prove works — and no model
/// call rides the path once the correction landed: kurji answers off the
/// index and `told` alone.
///
/// This cell was written red and left red on purpose: the first time a
/// meaning filter actually reached lanli over the wire, `GET
/// /kurji/views/{id}` answered nothing at all. Two agents found it the
/// same afternoon from opposite directions — this one writing the join,
/// and a blind hunt that had never read the source — and the cause was a
/// blocking `reqwest` client used inside an async handler with a DB read
/// lock in hand. Fixed 2026-09-08: meaning filters are asked over an
/// async client *before* any lock is taken. Green since.
#[test]
fn a_told_label_reaches_a_kurji_views_membership_through_resolve() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let upstream = stub_when_place_upstream(&rt);

	let lanli_port = node::free_port();
	let box_ = Spawn::new("lanli", "join")
		.env("LANLI_SOCKET", format!("127.0.0.1:{lanli_port}"))
		.start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "join_home");
	let home = scratch.join("librarian");
	// The reader behind `/correct` is the judge row's job.
	node::models(&home, &[("models.judge", "household-big", &upstream)]);
	let librarian = lanli_at(&box_, &home, lanli_port, &[]);

	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	put(&root, "photos/one.png", PIXEL);
	let b3 = blake3::hash(PIXEL).to_hex().to_string();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// The floor lands with no model call at all
	let media_id = poll(SETTLE, Duration::from_millis(250), || {
		let images = ask(&rt, librarian.port, &cookie, "facets/kind/image").ok()?;
		images["files"]
			.as_array()?
			.iter()
			.find(|f| f["b3"] == json!(b3))?
			.get("media")?
			.as_str()
			.map(String::from)
	})
	.expect("the floor never needs a model");

	// "put it in wedding" — read into a label, the same door seam 3 gates
	let body = json!({ "b3s": [b3], "text": "put it in wedding" });
	let (code, corrected) = door(
		&librarian,
		"POST",
		"/correct",
		Some(&body.to_string()),
		&cookie,
	);
	assert_eq!(code, 200, "{corrected}");
	assert_eq!(corrected["label"], "wedding", "{corrected}");
	let told_id = corrected["id"].as_str().unwrap().to_string();

	// A real kurji view, membership naming the same word — kurji's own
	// door, kurji's own `Filter::Label`, resolved through lanli
	let make_view = |cookie: &str| {
		request(
			box_.ports.kurji,
			"POST",
			"/views",
			Some(
				&json!({
					"name": "wedding photos",
					"membership": {
						"all_of": [{ "type": "label", "value": "wedding" }],
						"any_of": [], "none_of": [], "folders": [],
					},
					"layout": { "shape": "flat", "name": "given" },
				})
				.to_string(),
			),
			Some(cookie),
		)
	};
	let (status, created) = make_view(&cookie);
	assert_eq!(status, 200, "the view is created: {created}");
	let view_id = node::json(&created)["id"].as_str().unwrap().to_string();

	// The join itself: the view's own count and members answer through
	// what the person told the librarian, no re-save, no model call
	let get_view = |id: &str, cookie: &str| {
		request(
			box_.ports.kurji,
			"GET",
			&format!("/views/{id}"),
			None,
			Some(cookie),
		)
	};
	let settled = poll(SETTLE, Duration::from_millis(250), || {
		let (_, v) = get_view(&view_id, &cookie);
		let v = node::json(&v);
		(v["count"] == json!(1)).then_some(v)
	});
	let Some(view) = settled else {
		panic!("the view never picked up the told label through lanli's /resolve");
	};
	assert_eq!(view["members"], json!([media_id]), "{view}");

	// Scoped: a second member's own view, same word, sees nothing of it —
	// the meaning filter is resolved through lanli, and lanli's own
	// scoping invariant holds all the way through
	node::new_member(&box_, &cookie, "nadia4", "nadia4");
	let nadia = node::login(&box_, "nadia4", "nadia4");
	let (status, created2) = make_view(&nadia);
	assert_eq!(status, 200, "{created2}");
	let their_view_id = node::json(&created2)["id"].as_str().unwrap().to_string();
	let (_, their_view) = get_view(&their_view_id, &nadia);
	assert_eq!(
		node::json(&their_view)["count"],
		json!(0),
		"nothing of the first member's word: {their_view}"
	);

	// Taking the word back forgets it retroactively — the view's own
	// membership, never re-saved, answers empty on the very next ask
	let (code, _) = door(
		&librarian,
		"DELETE",
		&format!("/told/{told_id}"),
		None,
		&cookie,
	);
	assert_eq!(code, 200);
	let (_, after) = get_view(&view_id, &cookie);
	assert_eq!(
		node::json(&after)["count"],
		json!(0),
		"the view forgets the moment lanli does: {after}"
	);
}

// ── stage 1's witness: the store answers with the mind gone ─────────────

/// The canned look's caption, verbatim — the derived column this gate
/// reads back out of kurji's own store ([`stub_chat`]'s `LOOKED`).
const CAPTION: &str = "A paddle boat floats on a lake in front of a bridge in a park.";

/// **Stage 1's witness** (`docs/lanli_plan.md` §5.1: *the derived facts
/// answer from kurji's spine with the mind's URL pointed at nothing*).
///
/// One real picture through the real pipeline with the look canned, one
/// sentence told at the librarian's own door — and then **the librarian
/// process is killed before the question is asked**. Its socket refuses a
/// knock; only kurji answers. `GET /about?b3=` comes back out of the box's
/// own store: the caption and the columns the model derived, the told row
/// the person wrote, scoped to whoever owns the bytes.
///
/// Why this is the stage's witness: the hop and the second spine are
/// exactly what stage 1 removes. The ask that used to need a librarian
/// process standing behind it — and a second copy of every fact it knew —
/// is answered here with that process gone, by the box that already holds
/// the bytes.
#[test]
fn the_store_answers_with_the_mind_unreachable() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (_stub, upstream) = stub_upstream(&rt);

	let box_ = Spawn::new("lanli", "store").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "store_home");
	let home = scratch.join("librarian");
	// The look is the quick row's job, and this cell judges nothing
	node::models(&home, &[("models.quick", "household-small", &upstream)]);
	let mut librarian = lanli_at(&box_, &home, node::free_port(), &[(
		"LANLI_SETTLE_SECS",
		"0".into(),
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
		Some(leaf)
	});
	let Some(leaf) = settled else {
		panic!(
			"the look never landed.\n— lanli said —\n{}",
			librarian.out.mlock()
		);
	};
	assert_eq!(leaf["caption"], json!(CAPTION), "the model's words: {leaf}");

	// The person's own words, at the librarian's own door — the register
	// the store has to hold too
	let said = "grandma's lake trip, the summer we all went";
	let (code, told) = door(
		&librarian,
		"POST",
		"/told",
		Some(&json!({ "b3s": [b3], "text": said }).to_string()),
		&cookie,
	);
	assert_eq!(code, 200, "{told}");
	let told_id = told["id"].as_str().unwrap().to_string();
	assert_eq!(told["by"], json!("john12"));

	// …and it reached the store before the mind died: the librarian's own
	// `/about` already answers with both halves
	let live = poll(SETTLE, Duration::from_millis(250), || {
		let (status, text) = request(
			librarian.port,
			"GET",
			&format!("/about?b3={b3}"),
			None,
			Some(&cookie),
		);
		let about = node::json(&text);
		(status == 200
			&& about["caption"] == json!(CAPTION)
			&& about["told"][0]["id"] == json!(told_id))
		.then_some(about)
	});
	let Some(live) = live else {
		panic!(
			"the told row never reached the store.\n— lanli said —\n{}",
			librarian.out.mlock()
		);
	};
	assert_eq!(live["told"][0]["text"], json!(said), "{live}");

	// Kill the mind. From here on, only kurji answers.
	librarian.child.kill().expect("killing the librarian");
	librarian.child.wait().expect("reaping the librarian");
	let addr: std::net::SocketAddr =
		format!("127.0.0.1:{}", librarian.port).parse().unwrap();
	assert!(
		std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_err(),
		"the librarian's socket still answers on {}",
		librarian.port
	);

	// The ask, of the box that holds the store — nothing behind it
	let (status, text) = request(
		box_.ports.kurji,
		"GET",
		&format!("/about?b3={b3}"),
		None,
		Some(&cookie),
	);
	assert_eq!(status, 200, "{text}");
	let about = node::json(&text);
	// 1. the model's words, verbatim, out of a process that is gone
	assert_eq!(about["caption"], json!(CAPTION), "{about}");
	// 2. the columns the canned look carried — and no `seen_text`: the
	//    reply's `text` was null, and an empty column is skipped
	assert_eq!(
		about["tags"],
		json!([
			"lake",
			"bridge",
			"paddle boat",
			"park",
			"trees",
			"people",
			"water",
			"nature"
		]),
		"{about}"
	);
	assert_eq!(about["people"], json!(30), "{about}");
	assert_eq!(about["when_guess"], json!("1990s"), "{about}");
	assert_eq!(about["look_kind"], json!("photo"), "{about}");
	assert!(about.get("seen_text").is_none(), "{about}");
	// 3. the register: the person's sentence, and who said it
	assert_eq!(about["told"][0]["id"], json!(told_id), "{about}");
	assert_eq!(about["told"][0]["text"], json!(said), "{about}");
	assert_eq!(about["told"][0]["by"], json!("john12"), "{about}");

	// 4. a derived fact is as visible as the bytes it came from: a second
	//    member, who owns none of them, gets nothing
	node::new_member(&box_, &cookie, "nadia1", "nadia1");
	let nadia = node::login(&box_, "nadia1", "nadia1");
	let (status, _) = request(
		box_.ports.kurji,
		"GET",
		&format!("/about?b3={b3}"),
		None,
		Some(&nadia),
	);
	assert_eq!(status, 404, "nadia owns none of those bytes");

	// 5. and what this box never heard of is nothing there, too — a hash
	//    nobody derived, and an ask with no hash at all
	let unknown = "ff".repeat(32);
	let (status, _) = request(
		box_.ports.kurji,
		"GET",
		&format!("/about?b3={unknown}"),
		None,
		Some(&cookie),
	);
	assert_eq!(status, 404, "a b3 this box never derived");
	let (status, _) = request(box_.ports.kurji, "GET", "/about", None, Some(&cookie));
	assert_eq!(status, 404, "an ask with no b3 at all");
}

// ── stage 2's witness: the read half answers with lanli gone ────────────

/// **Stage 2's witness** (`docs/lanli_plan.md` §5.2): *meaning filters,
/// search and the neighbours answer from kurji's rows, with no lanli
/// listening.*
///
/// A real box is booted knowing a lanli's address (`LANLI_SOCKET`, the
/// front door's own route) and a real librarian runs the pipeline once —
/// the look, the embeddings, the register — so kurji's store holds the
/// facts. Then the librarian is **killed**: its socket refuses a knock.
/// Every question after that is asked of kurji, and every one is answered
/// out of its own rows:
///
/// - a **meaning filter** (`Filter::Label`, the member of the meaning
///   quartet a view's membership can carry) resolves through `GET
///   /kurji/views/{id}` — one query, no hop;
/// - **search** answers in the model's words and the person's own;
/// - the **neighbours** answer: a `near` clause resolves off the vector
///   sidecar the sweep filled, through `POST /kurji/resolve`.
///
/// A hop on the read path cannot satisfy this: with the librarian dead the
/// old ask is honestly absent, the view's `count` comes back `null`, and
/// search and near answer nothing at all.
#[test]
fn the_read_half_answers_with_lanli_gone() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	// The look, the judgment and the embeddings, one stub; the reader
	// behind `/correct` a second, because handing a `place` back is the
	// label the view's question names.
	let (_stub, upstream) = stub_upstream(&rt);
	let place = stub_when_place_upstream(&rt);

	let lanli_port = node::free_port();
	let box_ = Spawn::new("lanli", "reads")
		.env("LANLI_SOCKET", format!("127.0.0.1:{lanli_port}"))
		.start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "reads_home");
	let home = scratch.join("librarian");
	// **One folder the two processes must agree on.** A real box has one
	// home, so kurji and lanli both see `<home>/cache/lanli` and the vector
	// sidecar is read where it is written. This suite gives the librarian
	// its own home for isolation (`docs/lanli_plan.md` §3: the artifact
	// files follow the rows in stage 3), so link the one folder the reads
	// need into the box's cache — exactly the production layout, for the
	// one path that matters here.
	fs::create_dir_all(home.join("cache")).unwrap();
	fs::create_dir_all(box_.dir.join("cache/lanli")).unwrap();
	std::os::unix::fs::symlink(box_.dir.join("cache/lanli"), home.join("cache/lanli"))
		.expect("the vector sidecar's folder, shared as a real box's home shares it");
	node::models(&home, &[
		("models.quick", "household-small", &upstream),
		("models.embed", "household-embed", &upstream),
		("models.judge", "household-big", &place),
	]);
	let mut librarian = lanli_at(&box_, &home, lanli_port, &[("LANLI_SETTLE_SECS", "0".into())]);

	// One real picture, ingested exactly as a human would
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	put(&root, "photos/one.png", PIXEL);
	let b3 = blake3::hash(PIXEL).to_hex().to_string();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// The look lands **on kurji's own rows** — the derived columns are
	// stage 1's store, read back at kurji's own door
	let media_id = poll(SETTLE, Duration::from_millis(500), || {
		let (status, text) = request(
			box_.ports.kurji,
			"GET",
			&format!("/about?b3={b3}"),
			None,
			Some(&cookie),
		);
		let about = node::json(&text);
		(status == 200 && about["caption"] == json!(CAPTION))
			.then(|| about["media"].as_str().unwrap_or_default().to_string())
	});
	let Some(media_id) = media_id else {
		panic!(
			"the look never reached kurji's rows.\n— lanli said —\n{}",
			librarian.out.mlock()
		);
	};

	// The person's own words, at **kurji's** own door — the register stage
	// 1 moved here
	let said = "grandma's lake trip, the summer we all went";
	let (code, told) = request(
		box_.ports.kurji,
		"POST",
		"/told",
		Some(&json!({ "b3s": [b3], "text": said }).to_string()),
		Some(&cookie),
	);
	assert_eq!(code, 200, "{told}");

	// A label the view's question will name — told through the librarian's
	// own correction door while it still runs (the reader is its job)
	let (code, corrected) = door(
		&librarian,
		"POST",
		"/correct",
		Some(&json!({ "b3s": [b3], "text": "put it in wedding" }).to_string()),
		&cookie,
	);
	assert_eq!(code, 200, "{corrected}");
	assert_eq!(corrected["label"], json!("wedding"), "{corrected}");

	// A real kurji view whose membership is a meaning filter
	let (status, created) = request(
		box_.ports.kurji,
		"POST",
		"/views",
		Some(
			&json!({
				"name": "wedding photos",
				"membership": {
					"all_of": [{ "type": "label", "value": "wedding" }],
					"any_of": [], "none_of": [], "folders": [],
				},
				"layout": { "shape": "flat", "name": "given" },
			})
			.to_string(),
		),
		Some(&cookie),
	);
	assert_eq!(status, 200, "the view is created: {created}");
	let view_id = node::json(&created)["id"].as_str().unwrap().to_string();

	// The neighbours must have a vector to answer from, so let the sweep
	// fill the sidecar *before* the mind is killed — an eventually of the
	// loop (stage 3), never of the read
	let near_ask = format!(
		"{{\"filters\":[{{\"near\":{{\"seed\":{{\"type\":\"item\",\"value\":\"{media_id}\"}}}}}}]}}"
	);
	let embedded = poll(SETTLE, Duration::from_millis(500), || {
		let (status, ids) = request(
			box_.ports.kurji,
			"POST",
			"/resolve",
			Some(&near_ask),
			Some(&cookie),
		);
		let ids = node::json(&ids);
		(status == 200
			&& ids["ids"]
				.as_array()
				.is_some_and(|a| a.iter().any(|id| id == &json!(media_id))))
		.then_some(())
	});
	assert!(
		embedded.is_some(),
		"the sweep never embedded the picture.\n— lanli said —\n{}",
		librarian.out.mlock()
	);

	// Kill the mind. From here on, only kurji answers.
	librarian.child.kill().expect("killing the librarian");
	librarian.child.wait().expect("reaping the librarian");
	let addr: std::net::SocketAddr = format!("127.0.0.1:{lanli_port}").parse().unwrap();
	assert!(
		std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_err(),
		"the librarian's socket still answers on {lanli_port}"
	);

	// 1. A meaning filter, resolved in-process: the view's own count and
	//    members — `null` if the read still needed a librarian
	let get_view = || {
		let (_, v) = request(
			box_.ports.kurji,
			"GET",
			&format!("/views/{view_id}"),
			None,
			Some(&cookie),
		);
		node::json(&v)
	};
	let view = get_view();
	assert_eq!(view["count"], json!(1), "the meaning filter with no librarian: {view}");
	assert_eq!(view["members"], json!([media_id]), "{view}");

	// 2. Search — the model's words and the person's, out of kurji's rows
	for (q, what) in [("lake", "the model's words"), ("grandma", "the person's own")] {
		let (status, rows) = request(
			box_.ports.kurji,
			"GET",
			&format!("/search?q={q}&limit=20"),
			None,
			Some(&cookie),
		);
		assert_eq!(status, 200, "{what}: {rows}");
		let rows = node::json(&rows);
		assert!(
			rows
				.as_array()
				.is_some_and(|r| r.iter().any(|row| row["b3"] == json!(b3))),
			"search in {what} with no librarian: {rows}"
		);
	}

	// 3. The neighbours — a `near` clause off the vector sidecar, answered
	//    with no librarian in the loop
	let (status, ids) = request(
		box_.ports.kurji,
		"POST",
		"/resolve",
		Some(&near_ask),
		Some(&cookie),
	);
	assert_eq!(status, 200, "{ids}");
	let ids = node::json(&ids);
	assert!(
		ids["ids"]
			.as_array()
			.is_some_and(|a| a.iter().any(|id| id == &json!(media_id))),
		"the neighbours with no librarian: {ids}"
	);

	// 4. `/about` — the derived columns and the register, still kurji's
	let (status, about) = request(
		box_.ports.kurji,
		"GET",
		&format!("/about?b3={b3}"),
		None,
		Some(&cookie),
	);
	assert_eq!(status, 200, "{about}");
	let about = node::json(&about);
	assert_eq!(about["caption"], json!(CAPTION), "{about}");
	assert!(
		about["told"]
			.as_array()
			.is_some_and(|t| t.iter().any(|r| r["text"] == json!(said))),
		"the person's own words, out of the register: {about}"
	);

	// 5. Scoped as ever: a second member owns none of it
	node::new_member(&box_, &cookie, "nadia5", "nadia5");
	let nadia = node::login(&box_, "nadia5", "nadia5");
	let (status, _) = request(
		box_.ports.kurji,
		"GET",
		&format!("/about?b3={b3}"),
		None,
		Some(&nadia),
	);
	assert_eq!(status, 404, "nadia owns none of those bytes");
}
