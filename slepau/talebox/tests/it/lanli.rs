//! **The librarian's gate** (docs/lanli.md, L0 + L1): boot a real box
//! (auth + media in the one binary) with **no lanli anywhere**, ingest a
//! fixture home dir through the real dacru pipeline — then ask kurji's
//! own doors what the attic looks like.
//!
//! There is no lanli process and no lanli
//! binary (`docs/kurji.md`): the sweep and the semantic pass are a task kurji spawns
//! (`kurji::derive::service`), their input bytes come off kurji's own
//! store, and which model answers which job is the box's own Models list.
//! Nothing here re-execs anything; the loop derives by itself.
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
//!   0 (the loop reads the bytes it needs off its own store, and the
//!   deterministic floor fetches none);
//! - facet answers are scoped at query time: a second member sees none of
//!   the ingester's leaves.
//!
//! The second gate here is **tiers 2–4 live** (docs/lanli.md, L5): the
//! same real pipeline with the household model faked — an in-process
//! OpenAI-shaped stub (canned strict-JSON labels, fixture embeddings) the
//! loop reaches through the box's own Models list ([`node::models`]: a
//! catalogue row per model, a binding per job). Every byte the model is
//! shown is read in-process off the box's store; only the model is canned.
//!
//! The third is **the look, told facts and search** (docs/lanli.md, the
//! section of that name): one real picture through the real pipeline,
//! kurji's real JPEG thumb door, the multimodal model canned — the
//! caption lands on the leaf, search finds it in the model's words and
//! then in the person's own, and the second sweep spends nothing.
//!
//! **A dropped file is not a nudge.** The loop wakes at boot, on its own
//! `kurji.derive_every` cadence, on `POST /kurji/derive` and on the
//! socket's `nudge` — not on the resource ping an ingest emits. So every
//! cell here winds `DERIVE_SECS` down to seconds: it is the shipped loop,
//! on the shipped knob.

use std::{
	fs,
	sync::{
		Arc, Mutex,
		atomic::{AtomicUsize, Ordering},
	},
	time::Duration,
};

use base64::Engine as _;
use common::utils::MutexRecover;
use serde_json::{Value, json};

use crate::{
	ingest::{dacru_at, put, set_mtime, sign_in},
	node::{self, Node, Spawn, poll, request},
	tmp::TmpDir,
};

/// How long the whole pipeline may take to settle: ingest, probe pass
/// (paced at 100ms a file), a derivation or two.
const SETTLE: Duration = Duration::from_secs(120);

/// The loop's cadence for this lane, seconds — the shipped default is five
/// minutes and every cell here is about a derivation *landing*, not about
/// waiting out a household's quiet hour.
const DERIVE: &str = "2";

// ── the box ─────────────────────────────────────────────────────────────

/// The box this lane drives: the harness's one binary with the derive
/// cadence wound down. There is no lanli process to point it at — the loop
/// is kurji's own task and its models are the box's own Models list
/// (`node::models`), so a cell that needs a model writes the list into
/// [`Spawn::dir`] before [`Spawn::start`].
fn box_deriving(test: &str) -> Spawn {
	Spawn::new("lanli", test).env("DERIVE_SECS", DERIVE)
}

// ── speaking kurji's socket, the way an app does ────────────────────────

/// One request/reply over kurji's `/stream`: connect with the member's
/// cookie, ask for `resource`, parse the reply's value. Broadcasts riding
/// the same socket are skipped, like every app's store does. The resources
/// this lane asks (`facets…`, `status`, `nudge`) were lanli's own socket
/// until the reads moved; they answer on kurji's now (`docs/kurji.md`), off
/// the store kurji holds.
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
	let box_ = box_deriving("facets").start();
	let cookie = node::super_cookie(&box_);

	// The messy home dir the doc's rules were written for
	let scratch = TmpDir::new("lanli", "facets_home");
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

	// Every ingested file judged: probes land paced, derivations debounce —
	// so the whole claim is an eventually, like everything here
	let settled = poll(SETTLE, Duration::from_millis(500), || {
		let status = ask(&rt, box_.ports.kurji, &cookie, "status").ok()?;
		let kinds = ask(&rt, box_.ports.kurji, &cookie, "facets/kind").ok()?;
		let by_kind: u64 = kinds["dirs"]
			.as_array()?
			.iter()
			.filter_map(|d| d["count"].as_u64())
			.sum();
		// …and the EXIF date must have arrived (the probe pass is paced):
		// judged-by-mtime first is legal, healed on the next ping
		let july = ask(&rt, box_.ports.kurji, &cookie, "facets/date/2019/07").ok()?;
		let exif_landed = july["files"]
			.as_array()?
			.iter()
			.any(|f| f["name"] == "shot.tif");
		(status["facts"].as_u64() == Some(uniques) && by_kind == uniques && exif_landed)
			.then_some(status)
	});
	let Some(status) = settled else {
		panic!(
			"the loop never settled on {uniques} judged contents.\n— the box said —\n{}",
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
	let july = ask(&rt, box_.ports.kurji, &cookie, "facets/date/2019/07").unwrap();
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

	let june = ask(&rt, box_.ports.kurji, &cookie, "facets/date/2021/06").unwrap();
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
		ask(&rt, box_.ports.kurji, &cookie, "facets/date/2020/05").is_err(),
		"an mtime never files anything under by-date (docs/lanli.md, refusals)"
	);

	// by-kind: the groups match, the dup is one leaf under its first name
	let kinds = ask(&rt, box_.ports.kurji, &cookie, "facets/kind").unwrap();
	assert_eq!(
		kinds["dirs"],
		json!([
			{ "name": "image", "count": 4 },
			{ "name": "text", "count": 2 },
		])
	);
	let text = ask(&rt, box_.ports.kurji, &cookie, "facets/kind/text").unwrap();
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
		ask(&rt, box_.ports.kurji, &nadia, "facets").unwrap(),
		json!([
			{ "facet": "date", "count": 0 },
			{ "facet": "kind", "count": 0 },
		])
	);
	assert_eq!(
		ask(&rt, box_.ports.kurji, &nadia, "facets/date").unwrap()["dirs"],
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
	/// `/inference` calls — the listens (the transcript's one question).
	hear_calls: AtomicUsize,
	/// A call number (1-based) the transcriber answers 500 to, once — how a
	/// cell forces a mid-walk failure and watches the listen resume.
	/// `0` is never.
	hear_fail_at: AtomicUsize,
	/// Everything the big model was ever shown, concatenated — proof that
	/// no content crosses to it (names and evidence do); and everything
	/// the small model read.
	big_saw: Mutex<String>,
	small_saw: Mutex<String>,
	/// The stub's own listener task, so a cell can take the mind away
	/// ([`Stub::stop`]) — the *model* is the only mind there is now that
	/// the loop lives in the box.
	serve: Mutex<Option<tokio::task::JoinHandle<()>>>,
	/// The port the stub answers on, so a cell can prove the mind is
	/// unreachable once it is stopped.
	port: u16,
}

impl Stub {
	/// Take the mind away: the stub's listener stops answering, so a
	/// further model call is a transport error. What "the mind
	/// unreachable" means now that the deriver is kurji's own task.
	fn stop(&self) {
		if let Some(task) = self.serve.mlock().take() {
			task.abort();
		}
	}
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

/// What the canned transcriber hears. One sentence, stable, so a test can
/// find the transcript artifact by its bytes.
const HEARD_WORDS: &str = "a receipt for three pears and one ladder";

/// The stub transcriber answers **WebVTT with cues**, like the door the
/// listen really dials: one cue per 30 seconds of the excerpt it was sent,
/// its text the canned words. The excerpt's *bytes* carry the duration —
/// the WAV's own `data` chunk — so a cell can assert how much of the
/// recording was heard by where the last cue ends.
async fn stub_transcribe(
	axum::extract::State(stub): axum::extract::State<Arc<Stub>>,
	body: axum::body::Bytes,
) -> axum::response::Response {
	use axum::response::IntoResponse as _;
	let n = stub.hear_calls.fetch_add(1, Ordering::SeqCst) + 1;
	if stub.hear_fail_at.load(Ordering::SeqCst) == n {
		// One bad span, then the door is well again: the listen must keep
		// the spans it already paid for.
		return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "no").into_response();
	}
	(
		[(axum::http::header::CONTENT_TYPE, "text/vtt")],
		vtt_for(wav_secs(&body)),
	)
		.into_response()
}

/// The seconds of audio in a WAV the stub was sent: its `data` chunk's own
/// size, 16 kHz mono 16-bit — the ratio `render_excerpt` always writes.
///
/// Searched **inside the WAV itself** (from its `RIFF` header): the
/// multipart around it carries `form-data` in every part header, whose
/// `data` would otherwise be the last one found.
fn wav_secs(body: &[u8]) -> f32 {
	let start = body
		.windows(4)
		.position(|w| w == b"RIFF")
		.expect("a WAV in the multipart");
	let wav = &body[start..];
	let pos = wav
		.windows(4)
		.position(|w| w == b"data")
		.expect("a WAV with a data chunk");
	let size = u32::from_le_bytes(wav[pos + 4..pos + 8].try_into().unwrap());
	size as f32 / 32_000.0
}

/// A WebVTT body with one cue per 30 seconds, the canned words in each —
/// what the canned model heard across `secs` of sound.
fn vtt_for(secs: f32) -> String {
	let total = secs.max(0.001);
	let mut out = String::from("WEBVTT\n\n");
	let mut t = 0.0f32;
	while t < total {
		let end = (t + 30.0).min(total);
		out.push_str(&format!("{} --> {}\n{HEARD_WORDS}\n\n", ts(t), ts(end)));
		t += 30.0;
	}
	out
}

/// `HH:MM:SS.mmm` for a stub cue line.
fn ts(secs: f32) -> String {
	let ms = (secs * 1000.0).round() as u64;
	format!(
		"{:02}:{:02}:{:02}.{:03}",
		ms / 3_600_000,
		(ms / 60_000) % 60,
		(ms / 1000) % 60,
		ms % 1000
	)
}

/// The last cue's end, seconds — where a listen's artifact ran out. `None`
/// where no cue was found.
fn last_cue(vtt: &str) -> Option<f32> {
	let mut last = None;
	for line in vtt.lines() {
		if let Some((_, rest)) = line.split_once("-->") {
			let end = rest.split_whitespace().next()?;
			let parts: Vec<&str> = end.split(':').collect();
			let (h, m, s) = match parts.as_slice() {
				[h, m, s] => (
					h.parse::<f32>().ok()?,
					m.parse::<f32>().ok()?,
					s.parse::<f32>().ok()?,
				),
				_ => return None,
			};
			last = Some(h * 3600.0 + m * 60.0 + s);
		}
	}
	last
}

/// The words of a WebVTT body, one cue a line — exactly what the txt
/// projection must be, because the projection is that canonical with the
/// timings dropped (`hear::text_of`), never a second listen.
fn words_of(vtt: &str) -> String {
	vtt
		.lines()
		.filter(|l| !l.is_empty() && !l.starts_with("WEBVTT") && !l.contains("-->"))
		.map(|l| format!("{l}\n"))
		.collect()
}

/// One OpenAI-shaped upstream on an ephemeral port — chat and embeddings,
/// the two doors lanli's semantic pass dials.
///
/// Same OpenAI-shaped stub as `slepau/kurji/src/derive/pass.rs`'s `fake_box`
/// (docs/dedup_2026-08-30.md 3.8): sharing one copy needs a `test-util`
/// feature on lanli; until the stub grows, keep the two aligned by hand.
fn stub_upstream(rt: &tokio::runtime::Runtime) -> (Arc<Stub>, String) {
	let listener = rt
		.block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
		.unwrap();
	let addr = listener.local_addr().unwrap();
	let stub = Arc::new(Stub {
		port: addr.port(),
		..Default::default()
	});
	let app = axum::Router::new()
		.route("/v1/chat/completions", axum::routing::post(stub_chat))
		.route("/v1/embeddings", axum::routing::post(stub_embeddings))
		// A ten-minute 16 kHz mono WAV is under 20 MB, and a span of a long
		// listen is a few — axum's 2 MB default would 413 the excerpt.
		.route(
			"/inference",
			axum::routing::post(stub_transcribe)
				.layer(axum::extract::DefaultBodyLimit::max(64 * 1024 * 1024)),
		)
		.with_state(stub.clone());
	let task = rt.spawn(async move { axum::serve(listener, app).await.unwrap() });
	stub.serve.mlock().replace(task);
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

	let spawn = box_deriving("judge");
	let blob_max: usize = 256 * 1024; // the loop's default lease cap, restated
	// Three rows at the one stub, named as `config/knobs.toml` used to
	// default them: the judgment's big one, the read's small one, and the
	// embedding one the vectors are keyed by — the stub tells the big one's
	// judgments from the small one's reads by name. The Models list is the
	// box's own home (`node::models`), which is where the loop reads it.
	node::models(spawn.dir(), &[
		("models.judge", "household-big", &upstream),
		("models.quick", "household-small", &upstream),
		("models.embed", "household-embed", &upstream),
	]);
	// Six groups against a budget of two: the wall has to show, and the
	// next derivations have to finish the job (`JUDGMENTS_PER_TASK` is
	// `kurji.judgments_per_task`'s shipped env spelling).
	let box_ = spawn
		.env("JUDGMENTS_PER_TASK", "2")
		// This suite's fixture files are written fresh, so their mtime is
		// "now" — the watch discipline gate (`docs/kurji.md`, seam 7) would
		// otherwise hold every judgment back for a real `SETTLE_SECS`. Zero
		// here keeps this test about the budget wall, not settling; the
		// gate itself is pinned in `slepau/kurji/src/derive/pass.rs`'s own
		// unit tests against a controlled clock.
		.env("SETTLE_SECS", "0")
		.start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "judge_home");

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
		let status = ask(&rt, box_.ports.kurji, &cookie, "status").ok()?;
		if status["last_pass"]["judge_calls"].as_u64() > Some(2) {
			passes_over_budget += 1;
		}
		let labeled =
			ask(&rt, box_.ports.kurji, &cookie, "facets/label/home/taxes").ok()?["files"]
				.as_array()?
				.len();
		let receipts = ask(
			&rt,
			box_.ports.kurji,
			&cookie,
			"facets/label/paperwork/receipts",
		)
		.ok()?["files"]
			.as_array()?
			.len();
		(labeled == 9 && receipts == 2).then_some(status)
	});
	let Some(status) = settled else {
		panic!(
			"the judgments never settled.\n— the box said —\n{}",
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

/// One authenticated call at the box's own kurji door.
fn door(
	box_: &Node,
	method: &str,
	path: &str,
	body: Option<&str>,
	cookie: &str,
) -> (u16, Value) {
	let (status, text) = request(
		box_.ports.kurji,
		method,
		&format!("/kurji{path}"),
		body,
		Some(cookie),
	);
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

	let spawn = box_deriving("look");
	// The look is the quick row's job, and this cell judges nothing: the
	// quick row is the only one bound.
	node::models(spawn.dir(), &[(
		"models.quick",
		"household-small",
		&upstream,
	)]);
	let box_ = spawn
		// A fresh fixture file's mtime is "now" — zero the watch-discipline
		// window (`docs/kurji.md`, seam 7) so this stays a test about the
		// look landing, not about settling; that gate has its own coverage
		// in `slepau/kurji/src/derive/pass.rs`'s unit tests.
		.env("SETTLE_SECS", "0")
		.start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "look_home");

	// One real picture, ingested exactly as a human would
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	put(&root, "photos/one.png", PIXEL);
	let b3 = blake3::hash(PIXEL).to_hex().to_string();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// The look lands on the leaf — an eventually: probe, thumb, a derivation
	let settled = poll(SETTLE, Duration::from_millis(500), || {
		let images = ask(&rt, box_.ports.kurji, &cookie, "facets/kind/image").ok()?;
		let leaf = images["files"]
			.as_array()?
			.iter()
			.find(|f| f["b3"] == json!(b3))?
			.clone();
		leaf["caption"].as_str()?;
		let status = ask(&rt, box_.ports.kurji, &cookie, "status").ok()?;
		Some((leaf, status))
	});
	let Some((leaf, status)) = settled else {
		let status = ask(&rt, box_.ports.kurji, &cookie, "status").unwrap_or_default();
		panic!(
			"the look never landed.\n— status —\n{status}\n— the box said —\n{}",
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
	let (code, rows) = door(&box_, "GET", "/search?q=paddle", None, &cookie);
	assert_eq!(code, 200, "{rows}");
	assert_eq!(rows[0]["b3"], json!(b3), "{rows}");
	assert_eq!(rows[0]["name"], "one.png");
	assert!(rows[0]["caption"].as_str().unwrap().contains("paddle boat"));
	let by_caption = rows[0]["score"].as_u64().unwrap();
	let (code, _) = door(&box_, "GET", "/search?q=", None, &cookie);
	assert_eq!(code, 400, "nothing asked is a refusal, not an empty list");
	let (_, rows) = door(&box_, "GET", "/search?q=grandma", None, &cookie);
	assert_eq!(rows, json!([]), "nobody has said grandma yet");

	// Tell it something, in your own words — a hash you don't own rides
	// along and is dropped quietly
	let body = json!({
		"b3s": [b3, "ff".repeat(32)],
		"text": "grandma's lake trip, the summer we all went",
	});
	let (code, told) = door(&box_, "POST", "/told", Some(&body.to_string()), &cookie);
	assert_eq!(code, 200, "{told}");
	assert_eq!(told["b3s"], json!([b3]), "only what's yours: {told}");
	assert_eq!(told["by"], "john12");
	let told_id = told["id"].as_str().unwrap().to_string();
	assert!(told_id.contains('_'), "a quint id: {told_id}");

	// …and search answers in those words, ranked above the model's
	let (_, rows) = door(&box_, "GET", "/search?q=grandma", None, &cookie);
	assert_eq!(rows[0]["b3"], json!(b3), "{rows}");
	assert!(
		rows[0]["score"].as_u64().unwrap() > by_caption,
		"your words outrank the model's: {rows}"
	);
	// The row reads back, and rides the leaf
	let (_, rows) = door(&box_, "GET", &format!("/told?b3={b3}"), None, &cookie);
	assert_eq!(rows.as_array().unwrap().len(), 1, "{rows}");
	assert_eq!(rows[0]["id"], json!(told_id));
	let images = ask(&rt, box_.ports.kurji, &cookie, "facets/kind/image").unwrap();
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
		&box_,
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
	let (_, rows) = door(&box_, "GET", "/search?q=grandma", None, &nadia);
	assert_eq!(rows, json!([]));
	let (_, rows) = door(&box_, "GET", &format!("/told?b3={b3}"), None, &nadia);
	assert_eq!(rows, json!([]));
	let (code, _) = door(&box_, "DELETE", &format!("/told/{told_id}"), None, &nadia);
	assert_eq!(code, 403, "not hers to take back");

	// A second sweep spends nothing: seen once, cached forever
	let later = poll(SETTLE, Duration::from_millis(250), || {
		let status = ask(&rt, box_.ports.kurji, &cookie, "status").ok()?;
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
	let (code, _) = door(&box_, "DELETE", &format!("/told/{told_id}"), None, &cookie);
	assert_eq!(code, 200);
	let (_, rows) = door(&box_, "GET", "/search?q=grandma", None, &cookie);
	assert_eq!(rows, json!([]));
	let (code, _) = door(&box_, "DELETE", &format!("/told/{told_id}"), None, &cookie);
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

	let spawn = box_deriving("correct");
	// The reader behind `/when` and `/correct` is the judge row's job.
	node::models(spawn.dir(), &[("models.judge", "household-big", &upstream)]);
	let box_ = spawn.start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "correct_home");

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
		let images = ask(&rt, box_.ports.kurji, &cookie, "facets/kind/image").ok()?;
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
	let (code, corrected) =
		door(&box_, "POST", "/correct", Some(&body.to_string()), &cookie);
	assert_eq!(code, 200, "{corrected}");
	assert_eq!(corrected["date"], "1999");
	assert_eq!(corrected["text"], "at the lake", "the reader's note");
	assert_eq!(
		corrected["members"],
		json!([{ "b3": b3, "media": media_id }]),
		"{corrected}"
	);
	let told_id = corrected["id"].as_str().unwrap().to_string();

	let (_, about) = door(&box_, "GET", &format!("/about?b3={b3}"), None, &cookie);
	assert_eq!(about["told"][0]["date"], "1999", "{about}");

	// /resolve — the door kurji's views ask meaning through — finds it by
	// the word, from the index alone
	let resolve = |cookie: &str| {
		door(
			&box_,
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
		&box_,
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
	let (code, _) = door(&box_, "DELETE", &format!("/told/{told_id}"), None, &cookie);
	assert_eq!(code, 200);
	let (_, about) = door(&box_, "GET", &format!("/about?b3={b3}"), None, &cookie);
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
/// /kurji/correct` resolves into a real kurji view's own membership
/// (`GET /kurji/views/{id}`, kurji's `Filter::Label`) — **in-process,
/// now (`docs/kurji.md`)**, not through `POST
/// /lanli/resolve` as it once did, and with no lanli process anywhere:
/// the door and the loop are both kurji's own. No model call rides the
/// read once the correction landed: kurji answers off the index and
/// `told` alone.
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

	let spawn = box_deriving("join");
	// The reader behind `/correct` is the judge row's job.
	node::models(spawn.dir(), &[("models.judge", "household-big", &upstream)]);
	let box_ = spawn.start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "join_home");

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
		let images = ask(&rt, box_.ports.kurji, &cookie, "facets/kind/image").ok()?;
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
	let (code, corrected) =
		door(&box_, "POST", "/correct", Some(&body.to_string()), &cookie);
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
	let (code, _) = door(&box_, "DELETE", &format!("/told/{told_id}"), None, &cookie);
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

/// **Stage 1's witness** (`docs/kurji.md`: *the derived facts
/// answer from kurji's spine*).
///
/// One real picture through the real pipeline with the look canned — the
/// derivation is kurji's own task, its model the box's own Models list —
/// and one sentence told at kurji's own `/told` door. Then **the mind is
/// taken away**: the stub's listener stops, so no further call could
/// reach a model even if the loop wanted one. The ask, `GET /about?b3=`,
/// still comes back out of the box's own store: the caption and the
/// columns the model derived, the told row the person wrote, scoped to
/// whoever owns the bytes.
///
/// **Rewritten 2026-10 (`docs/kurji.md`), and the name is
/// kept on purpose.** What it used to kill is gone — there is no lanli
/// process, so there is nothing to kill — but the assertion still means
/// something: the mind that is unreachable now is the *model*, and the
/// point survives its author, the derived row answers from the store with
/// the mind that made it out of the picture. What the cell no longer
/// proves is "kurji answers with a sibling down": there is no sibling,
/// and no second copy of the facts to be stale.
#[test]
fn the_store_answers_with_the_mind_unreachable() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (stub, upstream) = stub_upstream(&rt);

	let spawn = box_deriving("store");
	// The look is the quick row's job, and this cell judges nothing.
	node::models(spawn.dir(), &[(
		"models.quick",
		"household-small",
		&upstream,
	)]);
	let box_ = spawn
		// A fresh fixture file's mtime is "now" — zero the watch-discipline
		// window (`docs/kurji.md`, seam 7) so this stays about the look
		// landing, not about settling.
		.env("SETTLE_SECS", "0")
		.start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "store_home");

	// One real picture, ingested exactly as a human would
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	put(&root, "photos/one.png", PIXEL);
	let b3 = blake3::hash(PIXEL).to_hex().to_string();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// The look lands on the leaf — an eventually: probe, thumb, a derivation
	let settled = poll(SETTLE, Duration::from_millis(500), || {
		let images = ask(&rt, box_.ports.kurji, &cookie, "facets/kind/image").ok()?;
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
			"the look never landed.\n— the box said —\n{}",
			box_.output()
		);
	};
	assert_eq!(leaf["caption"], json!(CAPTION), "the model's words: {leaf}");

	// The person's own words, at the box's own register door — the store
	// has to hold both halves
	let said = "grandma's lake trip, the summer we all went";
	let (code, told) = door(
		&box_,
		"POST",
		"/told",
		Some(&json!({ "b3s": [b3], "text": said }).to_string()),
		&cookie,
	);
	assert_eq!(code, 200, "{told}");
	let told_id = told["id"].as_str().unwrap().to_string();
	assert_eq!(told["by"], json!("john12"));

	// …and it reached the store before the mind went: the box's own
	// `/about` already answers with both halves
	let live = poll(SETTLE, Duration::from_millis(250), || {
		let (status, text) = request(
			box_.ports.kurji,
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
			"the told row never reached the store.\n— the box said —\n{}",
			box_.output()
		);
	};
	assert_eq!(live["told"][0]["text"], json!(said), "{live}");

	// **Take the mind away.** The stub's listener stops — every further
	// model call is a transport error — and the port it answered on refuses
	// a knock. From here on the box answers out of its own store with
	// nothing behind it.
	stub.stop();
	let addr: std::net::SocketAddr = format!("127.0.0.1:{}", stub.port).parse().unwrap();
	assert!(
		node::until(Duration::from_secs(5), || {
			std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_err()
		}),
		"the model's stub still answers on {}",
		stub.port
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
	// 1. the model's words, verbatim, out of the store the model filled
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

/// **Stage 2's witness** (`docs/kurji.md`): *meaning filters,
/// search and the neighbours answer from kurji's rows, with no lanli
/// listening.*
///
/// **Rewritten 2026-10 (`docs/kurji.md`), and the name is now
/// literal.** A real box is booted with no lanli anywhere — no child, no
/// `LANLI_SOCKET`, nothing for the front door to route `/lanli/*` to, since
/// the section is gone from `config/routes.toml`. The loop that derived the
/// look and the vectors is kurji's own task; every question is asked of
/// kurji and every one is answered out of its own rows:
///
/// - a **meaning filter** (`Filter::Label`, the member of the meaning
///   quartet a view's membership can carry) resolves through `GET
///   /kurji/views/{id}` — one query, no hop;
/// - **search** answers in the model's words and the person's own;
/// - the **neighbours** answer: a `near` clause resolves off the vector
///   sidecar the loop filled, through `POST /kurji/resolve`.
///
/// A hop on the read path cannot satisfy this: with lanli gone the old ask
/// is honestly absent, the view's `count` comes back `null`, and search and
/// near answer nothing at all. (The cell once proved this by **killing** a
/// librarian; there is nothing to kill now, so the witness is the box with
/// no lanli in it at all. That the loop itself is kurji's and not a
/// sibling's is what `the_loop_derives_with_lanli_gone` pins.)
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

	let spawn = box_deriving("reads");
	node::models(spawn.dir(), &[
		("models.quick", "household-small", &upstream),
		("models.embed", "household-embed", &upstream),
		("models.judge", "household-big", &place),
	]);
	let box_ = spawn
		// A fresh fixture file's mtime is "now" — zero the watch-discipline
		// window (`docs/kurji.md`, seam 7), as every cell here does.
		.env("SETTLE_SECS", "0")
		.start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "reads_home");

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
			"the look never reached kurji's rows.\n— the box said —\n{}",
			box_.output()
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

	// A label the view's question will name — told through the box's own
	// correction door (the reader is the judge row's job)
	let (code, corrected) = door(
		&box_,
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

	// The neighbours must have a vector to answer from, so let the loop
	// fill the sidecar before the read asks — an eventually of the loop,
	// never of the read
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
		"the loop never embedded the picture.\n— the box said —\n{}",
		box_.output()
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
	assert_eq!(
		view["count"],
		json!(1),
		"the meaning filter with no librarian: {view}"
	);
	assert_eq!(view["members"], json!([media_id]), "{view}");

	// 2. Search — the model's words and the person's, out of kurji's rows
	for (q, what) in [
		("lake", "the model's words"),
		("grandma", "the person's own"),
	] {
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

// ── stage 3's witness: the loop derives with lanli gone ────────────────

/// **Stage 3's witness** (`docs/kurji.md`: *the it-suite walking
/// ingest → derivation → view, with `lanli` absent from
/// `config/routes.toml`*).
///
/// The whole walk in one cell, on a real box: a real [`Spawn`], a real
/// dacru ingest, a model call pointed at the in-process stub
/// ([`node::models`]), the loop running as kurji's own task — and the
/// derived row then answered by **a view**: `POST /kurji/views` with a
/// meaning filter, then `GET /kurji/views/{id}` whose `count` and `members`
/// include the record.
///
/// **It fails if the loop were still the librarian's.** There is no lanli
/// process to run it, no lanli binary to build one from, and no `/lanli/*`
/// route to forward to: the routing table is read here and asserted to
/// carry no lanli. The label the view filters on is one only a *judgment*
/// could have written — the deterministic floor never makes a `label/…`
/// facet — so a box that derived nothing answers `count: null`/empty. And
/// the loop's own account (`GET /kurji/librarian`, the store's `DBStats`)
/// is asserted alongside, so the record simply being there cannot pass for
/// a derivation.
#[test]
fn the_loop_derives_with_lanli_gone() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (_stub, upstream) = stub_upstream(&rt);

	// The box's own routing table carries no lanli — `docs/kurji.md`'s own
	// words for this witness. Parsed, not grepped: a commented mention is not a
	// route, and a `[slepau.lanli]` table is what a route looks like.
	let routes: toml::Table = crate::audit::read("config/routes.toml")
		.parse()
		.expect("config/routes.toml should be valid TOML");
	assert!(
		routes["slepau"]
			.as_table()
			.is_some_and(|services| !services.contains_key("lanli")),
		"config/routes.toml still routes a lanli service: {}",
		routes["slepau"]
	);

	let spawn = box_deriving("loop");
	// The judgment is the judge row's job: only a judgment writes a
	// `label/…` facet, and that label is the meaning the view below filters
	// by. The quick row is bound too, for the evidence a judgment reads.
	node::models(spawn.dir(), &[
		("models.judge", "household-big", &upstream),
		("models.quick", "household-small", &upstream),
	]);
	let box_ = spawn.env("SETTLE_SECS", "0").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "loop_home");

	// A real ingest: one ambiguous dir of rule-proof names — the kind of
	// pile only a judgment can name.
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	for i in 0..3 {
		put(
			&root,
			&format!("paperwork/letter_{i}.dat"),
			format!("a letter nobody would keep, number {i}\n").as_bytes(),
		);
	}
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// The derivation lands as an eventually: the stub names the pile
	// `home/taxes`, and only the loop can have written that label.
	let labeled = poll(SETTLE, Duration::from_millis(500), || {
		let view = ask(&rt, box_.ports.kurji, &cookie, "facets/label/home/taxes").ok()?;
		let files = view["files"].as_array()?.clone();
		(files.len() == 3).then_some(files)
	});
	let Some(files) = labeled else {
		panic!(
			"the loop never derived the label the view filters on.\n— the box said —\n{}",
			box_.output()
		);
	};
	// The record ids the derived label covers — what the view below must
	// answer with.
	let members: Vec<String> = files
		.iter()
		.filter_map(|f| f["media"].as_str().map(str::to_string))
		.collect();
	assert_eq!(
		members.len(),
		3,
		"every leaf carries its media id: {files:?}"
	);

	// The loop's own account, at its own door: the store the derivation
	// wrote to, answered by the box that wrote it.
	let (status, librarian) = request(
		box_.ports.kurji,
		"GET",
		"/kurji/librarian",
		None,
		Some(&cookie),
	);
	assert_eq!(status, 200, "the loop's own account answers: {librarian}");
	let librarian = node::json(&librarian);
	assert!(
		librarian["facts"].as_u64() >= Some(3),
		"the loop's account shows the ingested contents: {librarian}"
	);
	assert!(
		librarian["judgments"].as_u64() >= Some(1),
		"…and the judgment that named them: {librarian}"
	);

	// **The view.** A meaning filter over the label the loop derived — not
	// a told, so nothing but a derivation can make it true — asked the way
	// an app does: create, then read the whole view back.
	let (status, created) = request(
		box_.ports.kurji,
		"POST",
		"/kurji/views",
		Some(
			&json!({
				"name": "tax letters",
				"membership": {
					"all_of": [{ "type": "label", "value": "home/taxes" }],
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

	let (status, view) = request(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/views/{view_id}"),
		None,
		Some(&cookie),
	);
	assert_eq!(status, 200, "{view}");
	let view = node::json(&view);
	assert_eq!(
		view["count"],
		json!(3),
		"the view answers the derived label — count, not null: {view}"
	);
	for id in &members {
		assert!(
			view["members"]
				.as_array()
				.is_some_and(|m| m.iter().any(|v| v == &json!(id))),
			"the view's members include {id}: {view}"
		);
	}
}

// ── the artifacts are versions (`docs/lanli_plan.md` §3) ─────────────────
//
// The f16 sidecar and a recording's transcript were loose files: eviction
// could not see them, the boot sweep was at their mercy, and a delete left
// them behind. They are versions now — `VersionString::derived` keys on the
// record, files at `VersionReference::path_out()`, so the same cache that
// counts, keeps and removes a thumbnail counts, keeps and removes these.

/// A minimal 16-bit mono PCM WAV — valid, small, and enough for ffmpeg to
/// render the listen's excerpt from it.
fn wav_bytes(samples: usize) -> Vec<u8> {
	let data = (samples * 2) as u32;
	let mut out = Vec::with_capacity(44 + data as usize);
	out.extend_from_slice(b"RIFF");
	out.extend_from_slice(&(36 + data).to_le_bytes());
	out.extend_from_slice(b"WAVEfmt ");
	out.extend_from_slice(&16u32.to_le_bytes());
	out.extend_from_slice(&1u16.to_le_bytes()); // PCM
	out.extend_from_slice(&1u16.to_le_bytes()); // mono
	out.extend_from_slice(&16_000u32.to_le_bytes()); // sample rate
	out.extend_from_slice(&32_000u32.to_le_bytes()); // byte rate
	out.extend_from_slice(&2u16.to_le_bytes()); // block align
	out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
	out.extend_from_slice(b"data");
	out.extend_from_slice(&data.to_le_bytes());
	out.extend(std::iter::repeat_n(0u8, data as usize));
	out
}

/// `secs` seconds of silence as a WAV at `rate` Hz mono 16-bit — a fixture
/// whose *length* is the point: the excerpt reads it, the span walk counts
/// it, and the canned transcriber reports it back as cues.
fn silent_wav(secs: u32, rate: u32) -> Vec<u8> {
	let data = secs * rate * 2;
	let mut out = Vec::with_capacity(44 + data as usize);
	out.extend_from_slice(b"RIFF");
	out.extend_from_slice(&(36 + data).to_le_bytes());
	out.extend_from_slice(b"WAVEfmt ");
	out.extend_from_slice(&16u32.to_le_bytes());
	out.extend_from_slice(&1u16.to_le_bytes()); // PCM
	out.extend_from_slice(&1u16.to_le_bytes()); // mono
	out.extend_from_slice(&rate.to_le_bytes());
	out.extend_from_slice(&(rate * 2).to_le_bytes()); // byte rate
	out.extend_from_slice(&2u16.to_le_bytes()); // block align
	out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
	out.extend_from_slice(b"data");
	out.extend_from_slice(&data.to_le_bytes());
	out.extend(std::iter::repeat_n(0u8, data as usize));
	out
}

/// `secs` seconds of a **crescendo** as a WAV at `rate` Hz mono 16-bit: a
/// 1 kHz sine whose amplitude climbs from a whisper to full scale, so a
/// drawn waveform has something to be *right* about — every bucket carries
/// signal (a flat line of zeroes is all a silent fixture could prove), the
/// envelope rises, and 1 kHz is fast enough that even the shortest bucket
/// spans whole cycles (a bucket's peak is its amplitude, never a phase
/// accident).
fn crescendo_wav(secs: u32, rate: u32) -> Vec<u8> {
	let n = (secs * rate) as usize;
	let mut data = Vec::with_capacity(n * 2);
	for i in 0..n {
		let t = i as f32 / rate as f32;
		let amplitude = 0.05 + 0.95 * (i as f32 / n as f32);
		let sample =
			((t * 1_000.0 * std::f32::consts::TAU).sin() * amplitude * 32_767.0) as i16;
		data.extend_from_slice(&sample.to_le_bytes());
	}
	let mut out = Vec::with_capacity(44 + data.len());
	out.extend_from_slice(b"RIFF");
	out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
	out.extend_from_slice(b"WAVEfmt ");
	out.extend_from_slice(&16u32.to_le_bytes());
	out.extend_from_slice(&1u16.to_le_bytes()); // PCM
	out.extend_from_slice(&1u16.to_le_bytes()); // mono
	out.extend_from_slice(&rate.to_le_bytes());
	out.extend_from_slice(&(rate * 2).to_le_bytes()); // byte rate
	out.extend_from_slice(&2u16.to_le_bytes()); // block align
	out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
	out.extend_from_slice(b"data");
	out.extend_from_slice(&(data.len() as u32).to_le_bytes());
	out.extend_from_slice(&data);
	out
}

/// Every file kurji's *derived-artifact* cache holds right now, name and
/// bytes — where a derived version lands, so where a test looks for one.
/// (`cache/kurji` is the conversions' own cache; a derived artifact is not
/// a conversion, `docs/lanli_plan.md` §3.)
fn cache_files(box_: &Node) -> Vec<(String, Vec<u8>)> {
	let mut out = Vec::new();
	if let Ok(entries) = fs::read_dir(box_.file("cache/derived")) {
		for entry in entries.flatten() {
			if let Ok(bytes) = fs::read(entry.path()) {
				out.push((entry.file_name().to_string_lossy().into_owned(), bytes));
			}
		}
	}
	out.sort();
	out
}

/// The artifacts a listen produces, counted by shape: the canonical
/// transcript (a WebVTT body carrying the words), the built-in embedder's
/// 512-byte f16 row (256 f16 = 512 B), and the excerpt WAV (`RIFF`).
/// **`.part`s are not versions** — a half-write is named incomplete and
/// counted by nothing.
fn artifact_shapes(files: &[(String, Vec<u8>)]) -> (usize, usize, usize) {
	let versions: Vec<&(String, Vec<u8>)> = files
		.iter()
		.filter(|(n, _)| !n.ends_with(".part"))
		.collect();
	let transcript = versions
		.iter()
		.filter(|(_, b)| {
			let s = String::from_utf8_lossy(b);
			s.starts_with("WEBVTT") && s.contains(HEARD_WORDS)
		})
		.count();
	let embed = versions.iter().filter(|(_, b)| b.len() == 512).count();
	let excerpt = versions
		.iter()
		.filter(|(_, b)| b.starts_with(b"RIFF"))
		.count();
	(transcript, embed, excerpt)
}

/// The version whose bytes are a listen's canonical **WebVTT** — the one
/// carrying cues — if it landed.
fn transcript_of(files: &[(String, Vec<u8>)]) -> Option<String> {
	transcripts(files).into_iter().next()
}

/// Every canonical transcript in the cache — the automatic excerpt and the
/// whole recording are two versions, so a cell can tell them apart.
fn transcripts(files: &[(String, Vec<u8>)]) -> Vec<String> {
	let mut out: Vec<String> = files
		.iter()
		.filter(|(n, b)| !n.ends_with(".part") && b.starts_with(b"WEBVTT"))
		.map(|(_, b)| String::from_utf8_lossy(b).into_owned())
		.collect();
	out.sort_by(|a, b| {
		last_cue(a)
			.partial_cmp(&last_cue(b))
			.unwrap_or(std::cmp::Ordering::Equal)
	});
	out
}

/// The plain-text **projection** of a listen: a version carrying the words
/// with no WebVTT header. Lossy only in the timings the design names.
fn projection_of(files: &[(String, Vec<u8>)]) -> Option<String> {
	files
		.iter()
		.find(|(n, b)| {
			!n.ends_with(".part")
				&& !b.starts_with(b"WEBVTT")
				&& String::from_utf8_lossy(b).contains(HEARD_WORDS)
		})
		.map(|(_, b)| String::from_utf8_lossy(b).into_owned())
}

/// **A record delete takes its artifacts.** The privacy half: the words a
/// listen heard, the vector it made, and the excerpt they came from are all
/// versions of the recording, so `DELETE /kurji/{id}` unlinks every one —
/// which a loose file was not.
#[test]
fn a_record_delete_takes_its_artifacts() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (_stub, upstream) = stub_upstream(&rt);

	let spawn = box_deriving("artifacts_del");
	node::models(spawn.dir(), &[
		("models.embed", "household-embed", &upstream),
		(
			"models.hear",
			"household-hear",
			&format!("{upstream}/inference"),
		),
	]);
	let mut box_ = spawn.env("SETTLE_SECS", "0").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "artifacts_del_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	let sound = wav_bytes(16_000);
	put(&root, "sound/note.wav", &sound);
	let b3 = blake3::hash(&sound).to_hex().to_string();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// The listen lands the words, the box embeds them, and all three
	// artifacts are versions in the cache
	let landed = poll(SETTLE, Duration::from_millis(500), || {
		let shapes = artifact_shapes(&cache_files(&box_));
		(shapes == (1, 1, 1)).then_some(shapes)
	});
	if landed.is_none() {
		let seen: Vec<(String, usize)> = cache_files(&box_)
			.into_iter()
			.map(|(n, b)| (n, b.len()))
			.collect();
		panic!(
			"the artifacts never landed: {seen:?}\n— the box said —\n{}",
			box_.output()
		);
	}

	// The record's own id, at the door a person's app reads
	let (status, about) = request(
		box_.ports.kurji,
		"GET",
		&format!("/about?b3={b3}"),
		None,
		Some(&cookie),
	);
	assert_eq!(status, 200, "{about}");
	let media_id = node::json(&about)["media"]
		.as_str()
		.expect("the fact carries its media id")
		.to_string();

	// Delete it: the words, the vector and the excerpt go with it. A
	// `.part` a write left mid-flight is not a version — the boot sweep
	// reaps it — so the delete's own answer is about the versions.
	let (code, body) = door(&box_, "DELETE", &format!("/{media_id}"), None, &cookie);
	assert_eq!(code, 200, "the record is gone: {body}");
	assert_eq!(body["removed"], json!(true), "no owner left: {body}");
	let left: Vec<String> = cache_files(&box_)
		.into_iter()
		.map(|(n, _)| n)
		.filter(|n| !n.ends_with(".part"))
		.collect();
	assert!(
		left.is_empty(),
		"a record delete takes its artifacts — a loose file stayed: {left:?}"
	);
	box_.shut_down();
}

/// **A boot does not reap a live artifact, and still clears a `.part`.**
/// The cache dir's boot sweep removes what no version references, so a
/// *durable* artifact written there used to be deleted at every boot — and
/// a half-written one is exactly what `.part` names, so the rule keeps the
/// version and reaps the wreck.
#[test]
fn a_boot_keeps_a_live_artifact_and_clears_a_part() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (_stub, upstream) = stub_upstream(&rt);

	let spawn = box_deriving("artifacts_boot");
	node::models(spawn.dir(), &[(
		"models.embed",
		"household-embed",
		&upstream,
	)]);
	let mut box_ = spawn.env("SETTLE_SECS", "0").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "artifacts_boot_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	// A text file: no thumbnail, so the embedder's row is the only version
	put(&root, "notes/one.txt", b"a receipt for three pears\n");
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	let landed = poll(SETTLE, Duration::from_millis(500), || {
		let (_, embed, _) = artifact_shapes(&cache_files(&box_));
		(embed >= 1).then_some(())
	});
	if landed.is_none() {
		panic!(
			"the embedding artifact never landed: {}\n— the box said —\n{}",
			box_.output(),
			box_.output()
		);
	}

	// A half-write and a durable-looking stranger, beside the live version
	let cache = box_.file("cache/derived");
	fs::write(cache.join("leftover.part"), b"half a write").unwrap();
	fs::write(cache.join("nobody"), b"a durable-looking file").unwrap();
	box_.shut_down();

	// The same box, rebooted: the sweep reaps the strangers, keeps the version.
	// The boot's sweeps run on a maintenance task beside the doors, so this is
	// an eventually — the version is kept the whole time, the strangers go.
	let mut box_ = Spawn::again(&box_).start();
	let cleared = poll(Duration::from_secs(60), Duration::from_millis(250), || {
		let files = cache_files(&box_);
		let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
		let strangers =
			names.iter().any(|n| n.ends_with(".part")) || names.contains(&"nobody");
		(!strangers).then_some(files)
	});
	let Some(files) = cleared else {
		panic!(
			"the boot sweep never cleared the strangers: {:?}",
			cache_files(&box_)
		);
	};
	let (_, embed, _) = artifact_shapes(&files);
	assert_eq!(
		embed,
		1,
		"the live artifact survived the boot: {:?}",
		files
			.iter()
			.map(|(n, b)| (n.as_str(), b.len()))
			.collect::<Vec<_>>()
	);
	let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
	assert!(
		!names.iter().any(|n| n.ends_with(".part")),
		"a `.part` is nobody's version and goes: {names:?}"
	);
	assert!(
		!names.contains(&"nobody"),
		"a file no version references goes: {names:?}"
	);
	box_.shut_down();
}

/// **A recording's face is numbers now** (`slepau/kurji/src/derive/peaks.rs`):
/// the door hands out one byte per bucket and the UI draws them — instead of a
/// baked PNG that decoded the track again for every cell size. **How many
/// buckets is the recording's own length's answer** (`peaks::buckets`: one per
/// quarter second, floored at 200 and capped at 2000), never a constant. What
/// must hold:
///
/// - a **cold record queues and answers `202 + Retry-After`** rather than
///   `404` (the row *is* the queue — a recording that is simply not drawn yet
///   is not a recording that isn't there), and the artifact follows on the
///   client's next ask;
/// - the body is the contract: `v`, `buckets` the artifact's **real** count,
///   `scale`, `secs` the fixture's own length, and `peaks` decoding to exactly
///   that many bytes — 200 for the twenty-second clip (the floor) and 2000 for
///   the eight-minute one (the cap), both from `buckets(secs)` alone;
/// - a crescendo draws a **rising envelope**, not a flat line: every bucket
///   carries signal;
/// - a record nobody may read, and a record that is not a recording, answer
///   "nothing there" — never a `202` for work nobody may ask for;
/// - **a derived artifact follows its source's visibility**
///   (`ends::may_read`): a guest reads the face of a record its owner
///   published, a member reads any record's (one household, and the record
///   door has never had a per-record owner check), and every answer — bytes
///   or refusal — carries `Access-Control-Allow-Origin: *`, because the page
///   that asks is sandboxed and its fetch is cross-origin;
/// - **no anonymous builds**: a guest on a published recording whose face is
///   not drawn gets `404`, not a queue — the artifact appears the moment the
///   owner's own ask draws it, never in a guest's name;
/// - **an artifact of another length is stale, not the contract**: the count is
///   not in the bytes, so the box recomputes it from the record's probed
///   duration, and an older formula's 2000 bytes over a nine-second clip are
///   never served — the row goes back to owed and the pass redraws it at the
///   length `buckets(secs)` asks for.
#[test]
fn a_recordings_face_is_numbers_and_follows_its_records_visibility() {
	let spawn = box_deriving("peaks");
	let mut box_ = spawn.env("SETTLE_SECS", "0").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "peaks_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	// Twenty seconds of a rising tone, a picture for the kind that has no
	// waveform at all, a second recording nobody asks a face of — the
	// published-but-unbuilt one — and a long silence whose face is the cap
	let sound = crescendo_wav(20, 8_000);
	let later = crescendo_wav(9, 8_000);
	let long = silent_wav(500, 800);
	put(&root, "sound/rise.wav", &sound);
	put(&root, "sound/later.wav", &later);
	put(&root, "sound/long.wav", &long);
	put(&root, "photos/one.png", PIXEL);
	let sound_b3 = blake3::hash(&sound).to_hex().to_string();
	let later_b3 = blake3::hash(&later).to_hex().to_string();
	let long_b3 = blake3::hash(&long).to_hex().to_string();
	let picture_b3 = blake3::hash(PIXEL).to_hex().to_string();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// Both records' own ids, at the door a person's app reads them by
	let about_of = |b3: &str| -> String {
		let found = poll(SETTLE, Duration::from_millis(250), || {
			let (status, about) = request(
				box_.ports.kurji,
				"GET",
				&format!("/kurji/about?b3={b3}"),
				None,
				Some(&cookie),
			);
			(status == 200).then(|| node::json(&about))
		});
		let about = found
			.unwrap_or_else(|| panic!("`/about` never answered for {b3}:\n{}", box_.output()));
		about["media"]
			.as_str()
			.expect("the fact carries its media id")
			.to_owned()
	};
	let sound_id = about_of(&sound_b3);
	let later_id = about_of(&later_b3);
	let long_id = about_of(&long_b3);
	let picture_id = about_of(&picture_b3);
	// The count the short fixtures' faces must have, from the one function
	// that decides it: 20 s is eighty quarter-seconds, so the floor holds it
	let want = kurji::derive::peaks::buckets(20.0);
	assert_eq!(want, 200, "a short clip is the floor, not twenty sticks");

	// The first ask is the cold one: nothing has queued a waveform, and a
	// client's `building` road is the answer it expects
	let (status, first) = request(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{sound_id}/peaks"),
		None,
		Some(&cookie),
	);
	assert_eq!(
		status, 202,
		"a cold record queues rather than 404s:\n{first}"
	);
	assert!(
		first.to_ascii_lowercase().contains("retry-after:"),
		"a `202` says when to come back:\n{first}"
	);

	// …and the artifact lands: the loop is the box's own task, wound to a
	// two-second cadence here ([`DERIVE`])
	let drawn = poll(SETTLE, Duration::from_millis(250), || {
		let (status, body) = request(
			box_.ports.kurji,
			"GET",
			&format!("/kurji/{sound_id}/peaks"),
			None,
			Some(&cookie),
		);
		(status == 200).then(|| node::json(&body))
	});
	let Some(body) = drawn else {
		panic!(
			"the waveform never landed.\n— the box said —\n{}",
			box_.output()
		)
	};
	assert_eq!(body["buckets"], json!(want), "the contract: {body}");
	assert_eq!(
		body["v"],
		json!(1),
		"the recipe's version rides the body: {body}"
	);
	assert_eq!(body["scale"], json!("sqrt-peak"), "{body}");
	let secs = body["secs"].as_f64().unwrap_or_default();
	assert!(
		(secs - 20.0).abs() < 0.05,
		"the duration is the wav's own: {secs}"
	);
	let peaks = base64::engine::general_purpose::STANDARD
		.decode(body["peaks"].as_str().expect("peaks is a base64 string"))
		.expect("the peaks decode");
	assert_eq!(peaks.len(), want, "one byte per bucket, exactly");
	assert!(
		peaks.iter().all(|b| *b > 0),
		"a crescendo carries signal in every bucket: {:?}",
		&peaks[..8]
	);
	// The envelope **rises**: a mean would draw it flat, and zeroes would
	// draw nothing at all
	let (first_byte, last_byte) = (peaks[0], *peaks.last().unwrap());
	assert!(
		last_byte > first_byte + 100,
		"the envelope rises from {first_byte} to {last_byte}"
	);

	// A picture's face is itself: no waveform is owed for one, and the ask
	// answers as if it weren't there — which for a waveform it isn't
	let (status, body) = door(&box_, "GET", &format!("/{picture_id}/peaks"), None, &cookie);
	assert_eq!(status, 404, "an image has no waveform: {body}");

	// …and a member reads any record's: one household, no per-record owner
	// check for a person — the record door's own rule, which the derived doors
	// now follow (`ends::may_read`)
	node::new_member(&box_, &cookie, "nadia7", "nadia7");
	let nadia = node::login(&box_, "nadia7", "nadia7");
	let hers = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{sound_id}/peaks"),
		None,
		Some(&nadia),
	);
	assert_eq!(
		(hers.status, hers.header("access-control-allow-origin")),
		(200, Some("*")),
		"a member reads the drawing, and a sandboxed page may read the answer: {}",
		hers.text()
	);

	// A guest is the record's own visibility, so this one is not published yet:
	// the same "nothing there" as an id nobody holds, made readable
	// cross-origin so a sandboxed page's fetch resolves instead of throwing
	let refused = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{sound_id}/peaks"),
		None,
		None,
	);
	assert_eq!(
		(refused.status, refused.text().as_str()),
		(404, "Nothing there."),
		"a guest reads only what was published — not yours is not there"
	);
	assert_eq!(
		refused.header("access-control-allow-origin"),
		Some("*"),
		"even a refusal is readable cross-origin"
	);

	// The owner publishes it — the hand's own two words (on the counter, then
	// shared) — and the guest reads the very same drawing
	let (code, body) = door(
		&box_,
		"PATCH",
		&format!("/{sound_id}"),
		Some(r#"{"counted":true,"shared":true}"#),
		&cookie,
	);
	assert_eq!(code, 200, "the owner publishes the record: {body}");
	let published = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{sound_id}/peaks"),
		None,
		None,
	);
	assert_eq!(
		(
			published.status,
			published.header("access-control-allow-origin")
		),
		(200, Some("*")),
		"a published record's face is the guest's too: {}",
		published.text()
	);
	let guest_body =
		serde_json::from_str::<Value>(&published.text()).expect("the peaks answer");
	assert_eq!(guest_body["buckets"], json!(want), "{guest_body}");
	assert_eq!(guest_body["scale"], json!("sqrt-peak"), "{guest_body}");

	// **No anonymous builds.** The second recording is published with no face
	// drawn, and a guest's ask is "nothing there" — and it *stays* that way:
	// had the ask queued a row (`DB::request_peaks`), the loop would have drawn
	// it within a cadence or two and answered 200. The queue is the owner's.
	let (code, body) = door(
		&box_,
		"PATCH",
		&format!("/{later_id}"),
		Some(r#"{"counted":true,"shared":true}"#),
		&cookie,
	);
	assert_eq!(code, 200, "the second record is published: {body}");
	let unbuilt = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{later_id}/peaks"),
		None,
		None,
	);
	assert_eq!(
		(unbuilt.status, unbuilt.text().as_str()),
		(404, "Nothing there."),
		"a published face that is not drawn is nothing yet"
	);
	assert_eq!(
		unbuilt.header("access-control-allow-origin"),
		Some("*"),
		"the refusal is readable cross-origin"
	);
	// Longer than the lane's derive cadence ([`DERIVE`]): a queued build would
	// have landed by now
	std::thread::sleep(Duration::from_secs(DERIVE.parse::<u64>().unwrap() * 3));
	let still = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{later_id}/peaks"),
		None,
		None,
	);
	assert_eq!(
		still.status,
		404,
		"a guest's ask queued a build in somebody else's name: {}",
		still.text()
	);
	// The owner's ask is the queue it always was — and the guest's answer
	// improves the moment the owner's build lands
	let (status, body) = door(&box_, "GET", &format!("/{later_id}/peaks"), None, &cookie);
	assert_eq!(status, 202, "the owner's cold ask queues: {body}");
	let drawn = poll(SETTLE, Duration::from_millis(250), || {
		node::request_bytes(
			box_.ports.kurji,
			"GET",
			&format!("/kurji/{later_id}/peaks"),
			None,
			None,
		)
		.status
		.eq(&200)
		.then_some(())
	});
	assert!(
		drawn.is_some(),
		"the owner's build never landed for the guest's ask:\n{}",
		box_.output()
	);

	// **A delete takes it**: the waveform is a version of the record, so the
	// delete unlinks it exactly as it unlinks a thumbnail — which a loose
	// file in the cache would not be
	let waveforms =
		|files: &[(String, Vec<u8>)]| files.iter().filter(|(_, b)| b.len() == want).count();
	assert_eq!(
		waveforms(&cache_files(&box_)),
		2,
		"both drawn faces live in the derived cache: {:?}",
		cache_files(&box_)
			.iter()
			.map(|(n, b)| (n.as_str(), b.len()))
			.collect::<Vec<_>>()
	);
	let (code, body) = door(&box_, "DELETE", &format!("/{sound_id}"), None, &cookie);
	assert_eq!(code, 200, "the record is gone: {body}");
	assert_eq!(
		waveforms(&cache_files(&box_)),
		1,
		"a delete takes its own waveform with it — and only its own: {:?}",
		cache_files(&box_)
			.iter()
			.map(|(n, b)| (n.as_str(), b.len()))
			.collect::<Vec<_>>()
	);
	// **The count is the recording's own length's answer**, and the cap is the
	// other half of the rule: eight minutes of silence is 2000 buckets — the
	// same `buckets(secs)` the 200 above came from, with no 2000 in between
	let (status, body) = door(&box_, "GET", &format!("/{long_id}/peaks"), None, &cookie);
	assert_eq!(status, 202, "the long record's cold ask queues: {body}");
	let drawn = poll(SETTLE, Duration::from_millis(250), || {
		let (status, body) = request(
			box_.ports.kurji,
			"GET",
			&format!("/kurji/{long_id}/peaks"),
			None,
			Some(&cookie),
		);
		(status == 200).then(|| node::json(&body))
	});
	let Some(body) = drawn else {
		panic!("the long waveform never landed:\n{}", box_.output())
	};
	assert_eq!(kurji::derive::peaks::buckets(500.0), 2000, "the cap");
	assert_eq!(body["buckets"], json!(2000), "the cap, from the length: {body}");
	let long_peaks = base64::engine::general_purpose::STANDARD
		.decode(body["peaks"].as_str().expect("peaks is a base64 string"))
		.expect("the peaks decode");
	assert_eq!(
		long_peaks.len(),
		2000,
		"one byte per bucket, exactly: the cap, not a constant"
	);

	// **An artifact of another length is stale, and stale is owed.** The bucket
	// count is not carried in the bytes — the box recomputes it from the
	// record's own probed duration — so an older formula's 2000 bytes over this
	// nine-second clip must never be served as if they were its contract. (The
	// door's answers either side of the pass's own tick — `202` to the owner,
	// `404` to a member — are pinned without that race in `ends.rs`'s cells.)
	let (face, _) = cache_files(&box_)
		.into_iter()
		.find(|(n, b)| !n.ends_with(".part") && b.len() == want)
		.expect("a drawn face for the nine-second clip");
	let face_path = box_.file("cache/derived").join(&face);
	fs::write(&face_path, vec![9u8; 2000]).unwrap();
	// Whichever side of the pass's tick this lands on, the stale bytes are
	// never the answer: either the owner is told to come back, or the box has
	// already redrawn it at the right length
	let (status, body) = door(&box_, "GET", &format!("/{later_id}/peaks"), None, &cookie);
	assert!(
		status == 202 || status == 200,
		"a stale face is owed, never served as if it were the contract: {status} {body}"
	);
	let rebuilt = poll(SETTLE, Duration::from_millis(250), || {
		let (status, body) = request(
			box_.ports.kurji,
			"GET",
			&format!("/kurji/{later_id}/peaks"),
			None,
			Some(&cookie),
		);
		if status != 200 {
			return None;
		}
		let body = node::json(&body);
		// The file itself is the length `buckets(secs)` asks for again — the
		// pass redrew it in place rather than leaving the stale bytes to look
		// like an artifact
		let len = fs::metadata(&face_path).ok().map(|m| m.len());
		(len == Some(want as u64)).then_some(body)
	});
	let Some(body) = rebuilt else {
		panic!(
			"the stale face was never redrawn at {} bytes:\n{}",
			want,
			box_.output()
		)
	};
	assert_eq!(body["buckets"], json!(want), "the redrawn contract: {body}");
	box_.shut_down();
}

/// **The facts door** — one ask for what a player needs (`ends::facts`):
/// the record's own name (the owner's complaint: a note's embedded sound said
/// `ganud_navuv_nohok_fosug` where a person reads `morning_song.wav`), its
/// family, its bytes, its length, its drawn shape, its pages, its poster key,
/// whether its waveform and its words are on record, and who may read it.
///
/// What must hold here, on a real box:
///
/// - every fact off the record's own rows, and every fact that does **not**
///   apply answered `null` rather than guessed;
/// - **nothing is built**: a facts ask writes no version row, so a whole
///   derive cadence later the loop still has no waveform to draw — the proof
///   is `peaks.built` still false and an empty derived cache, not a promise;
/// - the record door's own visibility (`ends::may_read`), a refusal carrying
///   `Access-Control-Allow-Origin: *` because the page that asks is sandboxed;
/// - a record with no name answers `""`, never its id.
#[test]
fn a_records_facts_answer_a_player_in_one_ask() {
	let spawn = box_deriving("facts");
	let mut box_ = spawn.env("SETTLE_SECS", "0").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "facts_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	let sound = silent_wav(20, 8_000);
	let note = b"# the list\n\n- pears\n";
	put(&root, "sound/note.wav", &sound);
	put(&root, "photos/one.png", PIXEL);
	put(&root, "notes/list.md", note);
	let sound_b3 = blake3::hash(&sound).to_hex().to_string();
	let picture_b3 = blake3::hash(PIXEL).to_hex().to_string();
	let note_b3 = blake3::hash(note).to_hex().to_string();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// Each record's id, at the door a person's app reads it by
	let about_of = |b3: &str| -> String {
		let found = poll(SETTLE, Duration::from_millis(250), || {
			let (status, about) = request(
				box_.ports.kurji,
				"GET",
				&format!("/kurji/about?b3={b3}"),
				None,
				Some(&cookie),
			);
			(status == 200).then(|| node::json(&about))
		});
		let about = found.unwrap_or_else(|| panic!("`/about` never answered for {b3}"));
		about["media"]
			.as_str()
			.expect("the fact carries its id")
			.to_owned()
	};
	let sound_id = about_of(&sound_b3);
	let picture_id = about_of(&picture_b3);
	let note_id = about_of(&note_b3);

	// **One answer, the whole shape**, off the record's own rows
	let (status, body) = door(&box_, "GET", &format!("/{sound_id}/facts"), None, &cookie);
	assert_eq!(status, 200, "a record's facts: {body}");
	assert_eq!(
		body["id"],
		serde_json::json!(sound_id),
		"the fact names the record it is about: {body}"
	);
	assert_eq!(
		body["name"],
		serde_json::json!("note.wav"),
		"the record's own filename — the string a player shows and a save lands as: {body}"
	);
	assert_eq!(body["kind"], serde_json::json!("audio"), "{body}");
	assert!(
		body["mime"]
			.as_str()
			.is_some_and(|m| m.starts_with("audio/")),
		"the sniffed type: {body}"
	);
	assert_eq!(
		body["bytes"],
		serde_json::json!(sound.len()),
		"the record's own size: {body}"
	);
	let secs = body["duration"].as_f64().unwrap_or_default();
	assert!(
		(secs - 20.0).abs() < 0.05,
		"the probed length, seconds: {body}"
	);
	for absent in ["width", "height", "pages"] {
		assert_eq!(
			body[absent],
			serde_json::Value::Null,
			"a recording has no {absent}: {body}"
		);
	}
	assert_eq!(
		body["poster"],
		serde_json::json!("type=image/webp&max=500_2"),
		"the gallery's own rung (`media.js::poster_q`), mirrored: {body}"
	);
	assert_eq!(
		body["peaks"]["built"],
		serde_json::json!(false),
		"nothing has drawn this record's face: {body}"
	);
	assert_eq!(body["transcript"]["built"], serde_json::json!(false));
	assert_eq!(
		body["public"],
		serde_json::json!(false),
		"not published: {body}"
	);

	// **A facts ask builds nothing.** The lane's loop runs every [`DERIVE`]
	// seconds; a version row written by this door would have been drawn by
	// now — so a whole cadence later the answer is unchanged and the derived
	// cache is still empty. (The row itself is pinned in `ends.rs`'s own cells,
	// which can look at `version_meta`; this is the same fact from outside the
	// process, where a build would be a file.)
	std::thread::sleep(Duration::from_secs(DERIVE.parse::<u64>().unwrap() * 3));
	let (_, again) = door(&box_, "GET", &format!("/{sound_id}/facts"), None, &cookie);
	assert_eq!(
		again["peaks"]["built"],
		serde_json::json!(false),
		"a facts ask queued a waveform: {again}"
	);
	// The cache's other artifacts are the embed pass's own rows (512 B each,
	// every record gets one); a waveform is the peaks fold's own count for a
	// twenty-second recording (`peaks::buckets`), not a constant
	let want = kurji::derive::peaks::buckets(20.0);
	let waveforms =
		|files: &[(String, Vec<u8>)]| files.iter().filter(|(_, b)| b.len() == want).count();
	assert_eq!(
		waveforms(&cache_files(&box_)),
		0,
		"a facts ask left a waveform in the cache: {:?}",
		cache_files(&box_)
			.iter()
			.map(|(n, b)| (n.as_str(), b.len()))
			.collect::<Vec<_>>()
	);

	// A picture: the drawn shape, and no length or pages
	let (status, body) = door(&box_, "GET", &format!("/{picture_id}/facts"), None, &cookie);
	assert_eq!(status, 200, "a picture's facts: {body}");
	assert_eq!(body["kind"], serde_json::json!("raster"), "{body}");
	assert_eq!(
		body["width"],
		serde_json::json!(1),
		"the probe's own pixels: {body}"
	);
	assert_eq!(body["height"], serde_json::json!(1));
	assert_eq!(body["duration"], serde_json::Value::Null);
	assert_eq!(body["pages"], serde_json::Value::Null);

	// …and a note: the client's `unknown`, which `poster_q` answers with the
	// video's key (`ss` is stripped for every other kind, so the ask still lands
	// on a pre-warmed rung) — the mirror pinned, so the two cannot drift
	let (status, body) = door(&box_, "GET", &format!("/{note_id}/facts"), None, &cookie);
	assert_eq!(status, 200, "a note's facts: {body}");
	assert_eq!(body["kind"], serde_json::json!("unknown"), "{body}");
	assert_eq!(
		body["poster"],
		serde_json::json!("type=image/webp&max=500_2&ss=1"),
		"the client's own rule for a record it cannot inspect: {body}"
	);

	// **The record door's own visibility**, and every shape readable
	// cross-origin: a served `/page/{id}` is sandboxed, so its fetch is
	// cross-origin and a refusal must *resolve* rather than throw
	let refused = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{sound_id}/facts"),
		None,
		None,
	);
	assert_eq!(
		(refused.status, refused.text().as_str()),
		(404, "Nothing there."),
		"a guest reads only what was published — not yours is not there"
	);
	assert_eq!(
		refused.header("access-control-allow-origin"),
		Some("*"),
		"even a refusal is readable cross-origin"
	);

	// The owner publishes it, and the guest reads the very same facts
	let (code, body) = door(
		&box_,
		"PATCH",
		&format!("/{sound_id}"),
		Some(r#"{"counted":true,"shared":true}"#),
		&cookie,
	);
	assert_eq!(code, 200, "the owner publishes the record: {body}");
	let published = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{sound_id}/facts"),
		None,
		None,
	);
	assert_eq!(
		(
			published.status,
			published.header("access-control-allow-origin")
		),
		(200, Some("*")),
		"a published record's facts are the guest's too: {}",
		published.text()
	);
	let guest: Value = serde_json::from_str(&published.text()).expect("the facts answer");
	assert_eq!(guest["public"], serde_json::json!(true), "{guest}");
	assert_eq!(
		guest["name"],
		serde_json::json!("note.wav"),
		"the name a served page's pill shows: {guest}"
	);

	// A member reads any record's — one household, no per-record owner check
	node::new_member(&box_, &cookie, "nadia3", "nadia3");
	let nadia = node::login(&box_, "nadia3", "nadia3");
	let hers = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{note_id}/facts"),
		None,
		Some(&nadia),
	);
	assert_eq!(
		(hers.status, hers.header("access-control-allow-origin")),
		(200, Some("*")),
		"a member reads any record's facts: {}",
		hers.text()
	);

	// **A record with no name answers `""`** — never its id, because an id is
	// not what anybody called the file
	let (code, body) = door(
		&box_,
		"PATCH",
		&format!("/{note_id}"),
		Some(r#"{"name":""}"#),
		&cookie,
	);
	assert_eq!(code, 200, "the name is cleared: {body}");
	let (_, body) = door(&box_, "GET", &format!("/{note_id}/facts"), None, &cookie);
	assert_eq!(
		body["name"],
		serde_json::json!(""),
		"a nameless record answers nothing, not its id: {body}"
	);

	box_.shut_down();
}

/// **A recording under the cap is heard whole, into a WebVTT artifact with
/// cues.** The old listen asked for the first minute, so a 90-second
/// recording was described by its first 60; this cell reads the canonical
/// artifact and asserts the last cue reaches the end of the sound, and that
/// the plain-text projection beside it carries the same words.
#[test]
fn a_recording_under_the_cap_is_heard_whole_with_cues() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (_stub, upstream) = stub_upstream(&rt);

	let spawn = box_deriving("hear_whole");
	node::models(spawn.dir(), &[
		("models.embed", "household-embed", &upstream),
		(
			"models.hear",
			"household-hear",
			&format!("{upstream}/inference"),
		),
	]);
	let mut box_ = spawn.env("SETTLE_SECS", "0").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "hear_whole_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	let sound = silent_wav(90, 8_000);
	put(&root, "sound/hearing.wav", &sound);
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	let landed = poll(SETTLE, Duration::from_millis(500), || {
		transcript_of(&cache_files(&box_))
	});
	let Some(vtt) = landed else {
		panic!(
			"no transcript landed: {:?}\n— the box said —\n{}",
			artifact_shapes(&cache_files(&box_)),
			box_.output()
		);
	};
	let end = last_cue(&vtt).expect("the transcript has cues");
	assert!(
		(89.0..=90.5).contains(&end),
		"a 90-second recording is heard to its end, not its first minute: last cue at {end}s"
	);
	assert!(vtt.contains(HEARD_WORDS), "the cue carries the words");

	// The projection is a version of its own, saying what the canonical says
	// — lossy only in the timings the design names.
	let txt = projection_of(&cache_files(&box_)).expect("the txt projection landed");
	assert!(txt.contains(HEARD_WORDS));
	assert!(!txt.starts_with("WEBVTT"));
	box_.shut_down();
}

/// **A recording past the cap is heard ten minutes automatically, and the
/// whole of it only when a person asks.** The ask queues the same job the
/// cadence does, is idempotent (asking twice runs it once), and a record
/// already whole answers that it is.
#[test]
fn a_long_recording_is_heard_ten_minutes_and_whole_only_when_asked() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (stub, upstream) = stub_upstream(&rt);

	let spawn = box_deriving("hear_full");
	node::models(spawn.dir(), &[
		("models.embed", "household-embed", &upstream),
		(
			"models.hear",
			"household-hear",
			&format!("{upstream}/inference"),
		),
	]);
	let mut box_ = spawn.env("SETTLE_SECS", "0").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "hear_full_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	// 601 seconds: past the ten-minute cap, six 120-second spans whole.
	let sound = silent_wav(601, 8_000);
	put(&root, "sound/hearing.wav", &sound);
	let b3 = blake3::hash(&sound).to_hex().to_string();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// The automatic listen: ten minutes of the file, not the whole thing.
	let excerpt = poll(SETTLE, Duration::from_millis(500), || {
		let all = transcripts(&cache_files(&box_));
		all
			.into_iter()
			.find(|v| last_cue(v).is_some_and(|e| e > 590.0 && e <= 600.5))
	});
	let Some(excerpt) = excerpt else {
		panic!(
			"no ten-minute excerpt landed: {:?}\n— the box said —\n{}",
			transcripts(&cache_files(&box_))
				.iter()
				.map(|v| last_cue(v))
				.collect::<Vec<_>>(),
			box_.output()
		);
	};
	assert!(
		(599.0..=600.5).contains(&last_cue(&excerpt).unwrap()),
		"the automatic listen hears ten minutes"
	);
	assert_eq!(
		transcripts(&cache_files(&box_)).len(),
		1,
		"the whole recording waits for the ask"
	);
	let before = stub.hear_calls.load(Ordering::SeqCst);

	// The ask: the whole recording, by its owner.
	let (code, body) = door(
		&box_,
		"POST",
		"/derive",
		Some(&json!({ "b3": b3 }).to_string()),
		&cookie,
	);
	assert_eq!(code, 202, "the ask queues: {body}");

	let whole = poll(SETTLE, Duration::from_millis(500), || {
		transcripts(&cache_files(&box_))
			.into_iter()
			.find(|v| last_cue(v).is_some_and(|e| e > 600.5))
	});
	let Some(whole) = whole else {
		panic!(
			"the whole recording never landed: {:?}\n— the box said —\n{}",
			transcripts(&cache_files(&box_))
				.iter()
				.map(|v| last_cue(v))
				.collect::<Vec<_>>(),
			box_.output()
		);
	};
	let end = last_cue(&whole).unwrap();
	assert!(
		(600.5..=602.5).contains(&end),
		"the full listen reaches the recording's own end: {end}s"
	);
	assert!(
		whole.matches(HEARD_WORDS).count() > excerpt.matches(HEARD_WORDS).count(),
		"the whole recording carries more of the words than the excerpt"
	);
	let after_full = stub.hear_calls.load(Ordering::SeqCst);
	assert!(
		after_full > before,
		"the ask spent calls ({before} -> {after_full})"
	);

	// Asking twice runs it once: the record is already whole, and says so.
	let (code, body) = door(
		&box_,
		"POST",
		"/derive",
		Some(&json!({ "b3": b3 }).to_string()),
		&cookie,
	);
	assert_eq!(code, 200, "already whole: {body}");
	assert_eq!(body["complete"], json!(true));
	std::thread::sleep(Duration::from_secs(6));
	assert_eq!(
		stub.hear_calls.load(Ordering::SeqCst),
		after_full,
		"asking twice does not run the whole listen twice"
	);
	assert_eq!(
		transcripts(&cache_files(&box_)).len(),
		2,
		"the excerpt and the whole recording are the only two"
	);
	box_.shut_down();
}

/// **A failure at span N resumes at N.** A 601-second recording is heard in
/// six spans; the stub answers the third call with a 500, so the walk stops
/// with one span landed. The artifact the version row names holds it, and the
/// next sweep appends the rest — no span is heard twice, which the cue count
/// proves (six spans of four cues, never eight).
#[test]
fn a_failed_span_resumes_where_it_stopped() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (stub, upstream) = stub_upstream(&rt);
	// Call #1 is the automatic excerpt, #2 span 0, #3 span 1 — which fails.
	stub.hear_fail_at.store(3, Ordering::SeqCst);

	let spawn = box_deriving("hear_resume");
	node::models(spawn.dir(), &[
		("models.embed", "household-embed", &upstream),
		(
			"models.hear",
			"household-hear",
			&format!("{upstream}/inference"),
		),
	]);
	let mut box_ = spawn.env("SETTLE_SECS", "0").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "hear_resume_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	let sound = silent_wav(601, 8_000);
	put(&root, "sound/hearing.wav", &sound);
	let b3 = blake3::hash(&sound).to_hex().to_string();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// The excerpt lands first (call #1).
	let excerpt = poll(SETTLE, Duration::from_millis(500), || {
		transcripts(&cache_files(&box_))
			.into_iter()
			.find(|v| last_cue(v).is_some_and(|e| e > 590.0 && e <= 600.5))
	});
	assert!(excerpt.is_some(), "the excerpt landed: {}", box_.output());
	let before = stub.hear_calls.load(Ordering::SeqCst);

	// The ask. The walk stops at span 1's 500, one span landed.
	let (code, body) = door(
		&box_,
		"POST",
		"/derive",
		Some(&json!({ "b3": b3 }).to_string()),
		&cookie,
	);
	assert_eq!(code, 202, "the ask queues: {body}");

	let partial = poll(SETTLE, Duration::from_millis(250), || {
		transcripts(&cache_files(&box_))
			.into_iter()
			.find(|v| last_cue(v).is_some_and(|e| (119.0..=120.5).contains(&e)))
	});
	assert!(
		partial.is_some(),
		"one span landed before the failure: {:?}\n{}",
		transcripts(&cache_files(&box_))
			.iter()
			.map(|v| last_cue(v))
			.collect::<Vec<_>>(),
		box_.output()
	);
	let stopped = stub.hear_calls.load(Ordering::SeqCst);
	assert!(
		stopped > before,
		"span 0 was heard and span 1 failed ({before} -> {stopped})"
	);

	// The next sweep resumes and the whole recording lands — once.
	let whole = poll(SETTLE, Duration::from_millis(250), || {
		transcripts(&cache_files(&box_))
			.into_iter()
			.find(|v| last_cue(v).is_some_and(|e| e > 600.5))
	});
	let Some(whole) = whole else {
		panic!(
			"the resumed walk never finished: {:?}\n— the box said —\n{}",
			transcripts(&cache_files(&box_))
				.iter()
				.map(|v| last_cue(v))
				.collect::<Vec<_>>(),
			box_.output()
		);
	};
	assert!(
		(600.5..=602.5).contains(&last_cue(&whole).unwrap()),
		"the whole recording is 601s"
	);
	assert_eq!(
		whole.matches("-->").count(),
		21,
		"five 120s spans of four cues and a 1s tail — never a re-heard span"
	);
	assert_eq!(
		whole.matches("00:00:00.000 -->").count(),
		1,
		"the first span was not heard twice"
	);
	box_.shut_down();
}

/// **Both shapes download off the artifact's own URL, and a delete takes
/// every version.** The canonical's `.vtt` and the projection's `.txt`
/// under the record's own id and the version key, with the row's content
/// type and a filename; the delete then unlinks all of them.
#[test]
fn the_downloads_are_versions_and_a_delete_takes_them() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (_stub, upstream) = stub_upstream(&rt);

	let spawn = box_deriving("hear_download");
	node::models(spawn.dir(), &[
		("models.embed", "household-embed", &upstream),
		(
			"models.hear",
			"household-hear",
			&format!("{upstream}/inference"),
		),
	]);
	let mut box_ = spawn.env("SETTLE_SECS", "0").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "hear_download_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	let sound = silent_wav(20, 8_000);
	put(&root, "sound/note.wav", &sound);
	let b3 = blake3::hash(&sound).to_hex().to_string();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	let landed = poll(SETTLE, Duration::from_millis(500), || {
		transcript_of(&cache_files(&box_))
	});
	assert!(landed.is_some(), "a transcript landed: {}", box_.output());

	let (status, about) = request(
		box_.ports.kurji,
		"GET",
		&format!("/about?b3={b3}"),
		None,
		Some(&cookie),
	);
	assert_eq!(status, 200, "{about}");
	let media_id = node::json(&about)["media"].as_str().unwrap().to_string();

	// The canonical: WebVTT, a `.vtt` filename.
	let vtt = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{media_id}/artifact?key=@hear:lanli-hear-v3"),
		None,
		Some(&cookie),
	);
	assert_eq!(vtt.status, 200, "{}", vtt.text());
	assert_eq!(vtt.header("content-type"), Some("text/vtt"));
	assert!(
		vtt
			.header("content-disposition")
			.is_some_and(|d| d.contains(".vtt")),
		"named .vtt: {:?}",
		vtt.header("content-disposition")
	);
	assert!(vtt.text().starts_with("WEBVTT"));
	assert!(vtt.text().contains(HEARD_WORDS));

	// The projection: text, a `.txt` filename.
	let txt = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{media_id}/artifact?key=@hear-text:lanli-hear-v3"),
		None,
		Some(&cookie),
	);
	assert_eq!(txt.status, 200, "{}", txt.text());
	assert_eq!(txt.header("content-type"), Some("text/plain"));
	assert!(
		txt
			.header("content-disposition")
			.is_some_and(|d| d.contains(".txt")),
		"named .txt: {:?}",
		txt.header("content-disposition")
	);
	assert!(txt.text().contains(HEARD_WORDS));

	// The delete takes every version: the VTT, the projection, the excerpt,
	// the embedder's row.
	let (code, body) = door(&box_, "DELETE", &format!("/{media_id}"), None, &cookie);
	assert_eq!(code, 200, "the record is gone: {body}");
	assert_eq!(body["removed"], json!(true));
	let left: Vec<String> = cache_files(&box_)
		.into_iter()
		.map(|(n, _)| n)
		.filter(|n| !n.ends_with(".part"))
		.collect();
	assert!(
		left.is_empty(),
		"a delete takes the transcript and its projection: {left:?}"
	);
	box_.shut_down();
}

/// **The two human transcript URLs answer with the words, or with
/// nothing.** `transcript.vtt` and `transcript.txt`
/// (`slepau/kurji/src/ends.rs`) are the names a reader can spell: no key, no
/// `?full=` — the box answers with the **fullest** listen it holds. The
/// projection is the canonical's own words cue for cue, never a second
/// listen; a record nobody heard is `404` on both (never a made-up empty
/// transcript); and a record's words follow the **record's** visibility
/// (`ends::may_read`): a member reads any record's, a guest reads a
/// published one's, and a private one answers exactly what an id nobody
/// holds answers — the same "nothing", readable cross-origin because the
/// page that asks is sandboxed.
#[test]
fn the_transcript_urls_answer_the_words_or_nothing() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (_stub, upstream) = stub_upstream(&rt);

	let spawn = box_deriving("hear_urls");
	node::models(spawn.dir(), &[
		("models.embed", "household-embed", &upstream),
		(
			"models.hear",
			"household-hear",
			&format!("{upstream}/inference"),
		),
	]);
	let mut box_ = spawn.env("SETTLE_SECS", "0").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "hear_urls_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	let sound = silent_wav(20, 8_000);
	put(&root, "sound/note.wav", &sound);
	// …and a record no listen ever touches: a note has no ears to hear it,
	// so it is the "nobody heard this" the doors must answer nothing about.
	let quiet = b"# the list\n\n- pears\n";
	put(&root, "notes/list.md", quiet);
	let b3 = blake3::hash(&sound).to_hex().to_string();
	let quiet_b3 = blake3::hash(quiet).to_hex().to_string();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	let landed = poll(SETTLE, Duration::from_millis(500), || {
		transcript_of(&cache_files(&box_))
	});
	assert!(landed.is_some(), "a transcript landed: {}", box_.output());

	let id_of = |b3: &str| {
		let (status, about) = request(
			box_.ports.kurji,
			"GET",
			&format!("/about?b3={b3}"),
			None,
			Some(&cookie),
		);
		assert_eq!(status, 200, "{about}");
		node::json(&about)["media"].as_str().unwrap().to_string()
	};
	let media_id = id_of(&b3);
	let quiet_id = id_of(&quiet_b3);

	// The canonical: WebVTT, downloaded under the record's own name.
	let vtt = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{media_id}/transcript.vtt"),
		None,
		Some(&cookie),
	);
	assert_eq!(vtt.status, 200, "{}", vtt.text());
	assert_eq!(vtt.header("content-type"), Some("text/vtt"));
	assert!(
		vtt
			.header("content-disposition")
			.is_some_and(|d| d.contains("note.vtt")),
		"named after the record, not the hash: {:?}",
		vtt.header("content-disposition")
	);
	assert!(vtt.text().starts_with("WEBVTT"));
	assert!(vtt.text().contains(HEARD_WORDS));

	// The projection: the canonical's own words, one cue a line.
	let txt = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{media_id}/transcript.txt"),
		None,
		Some(&cookie),
	);
	assert_eq!(txt.status, 200, "{}", txt.text());
	assert_eq!(txt.header("content-type"), Some("text/plain"));
	assert!(
		txt
			.header("content-disposition")
			.is_some_and(|d| d.contains("note.txt")),
		"named .txt: {:?}",
		txt.header("content-disposition")
	);
	assert_eq!(
		txt.text(),
		words_of(&vtt.text()),
		"the txt is the vtt's own words — a projection, never a second listen"
	);

	// A record nobody heard: nothing on either door.
	for shape in ["vtt", "txt"] {
		let none = node::request_bytes(
			box_.ports.kurji,
			"GET",
			&format!("/kurji/{quiet_id}/transcript.{shape}"),
			None,
			Some(&cookie),
		);
		assert_eq!(none.status, 404, "an unheard .{shape}: {}", none.text());
		assert_eq!(
			none.text(),
			"Nothing there.",
			"never a made-up empty transcript"
		);
	}

	// **A member reads any record's** — the words are the record's own
	// visibility (`ends::may_read`), and one household has no per-record owner
	// check for a person. A sandboxed page may read the answer, so it carries
	// CORS.
	node::new_member(&box_, &cookie, "nadia1", "nadia1");
	let nadia = node::login(&box_, "nadia1", "nadia1");
	let hers = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{media_id}/transcript.vtt"),
		None,
		Some(&nadia),
	);
	assert_eq!(
		(hers.status, hers.header("access-control-allow-origin")),
		(200, Some("*")),
		"a member reads the words: {}",
		hers.text()
	);

	// A guest reads only what was published: this one is not, so both shapes
	// answer exactly what an id nobody holds answers — the same "nothing",
	// readable cross-origin so a sandboxed fetch resolves
	let gone = node::request_bytes(
		box_.ports.kurji,
		"GET",
		// A real id's spelling for a record nobody holds — the shape is the
		// door's, the record isn't.
		&format!(
			"/kurji/{}/transcript.vtt",
			kurji::db::MediaId::from(u64::MAX - 1).to_quint()
		),
		None,
		None,
	);
	let stranger = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{media_id}/transcript.vtt"),
		None,
		None,
	);
	assert_eq!(
		(stranger.status, stranger.text()),
		(gone.status, gone.text()),
		"not yours answers as not there"
	);
	assert_eq!(
		(
			stranger.status,
			stranger.header("access-control-allow-origin")
		),
		(404, Some("*")),
		"the refusal is readable cross-origin"
	);

	// Published, the words are the guest's too — on both shapes, named, and
	// cross-origin
	let (code, body) = door(
		&box_,
		"PATCH",
		&format!("/{media_id}"),
		Some(r#"{"counted":true,"shared":true}"#),
		&cookie,
	);
	assert_eq!(code, 200, "the owner publishes the record: {body}");
	for (shape, kind) in [("vtt", "note.vtt"), ("txt", "note.txt")] {
		let shared = node::request_bytes(
			box_.ports.kurji,
			"GET",
			&format!("/kurji/{media_id}/transcript.{shape}"),
			None,
			None,
		);
		assert_eq!(
			(shared.status, shared.header("access-control-allow-origin")),
			(200, Some("*")),
			"a published record's .{shape} is the guest's: {}",
			shared.text()
		);
		assert!(
			shared
				.header("content-disposition")
				.is_some_and(|d| d.contains(kind)),
			"still named after the record: {:?}",
			shared.header("content-disposition")
		);
	}
	box_.shut_down();
}

/// **A recording past the cap answers the excerpt, and the whole of it once
/// a person asked.** There is no `?full=` on the human doors on purpose:
/// the *box* knows which listen is fullest, and a full listen is the same
/// recording heard further, so the very same URL moves from the excerpt to
/// the whole thing — asking for it is `POST /kurji/derive`'s job.
#[test]
fn a_long_recording_answers_its_excerpt_and_then_the_whole_of_it() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (_stub, upstream) = stub_upstream(&rt);

	let spawn = box_deriving("hear_urls_full");
	node::models(spawn.dir(), &[
		("models.embed", "household-embed", &upstream),
		(
			"models.hear",
			"household-hear",
			&format!("{upstream}/inference"),
		),
	]);
	let mut box_ = spawn.env("SETTLE_SECS", "0").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "hear_urls_full_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	// 601 seconds: past the ten-minute cap, six 120-second spans whole.
	let sound = silent_wav(601, 8_000);
	put(&root, "sound/hearing.wav", &sound);
	let b3 = blake3::hash(&sound).to_hex().to_string();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	let excerpt = poll(SETTLE, Duration::from_millis(500), || {
		transcripts(&cache_files(&box_))
			.into_iter()
			.find(|v| last_cue(v).is_some_and(|e| e > 590.0 && e <= 600.5))
	});
	let Some(excerpt) = excerpt else {
		panic!(
			"no ten-minute excerpt landed: {}\n— the box said —\n{}",
			transcripts(&cache_files(&box_)).len(),
			box_.output()
		);
	};
	let (status, about) = request(
		box_.ports.kurji,
		"GET",
		&format!("/about?b3={b3}"),
		None,
		Some(&cookie),
	);
	assert_eq!(status, 200, "{about}");
	let media_id = node::json(&about)["media"].as_str().unwrap().to_string();

	// Only an excerpt heard so far: the door answers **with it** — a 200
	// carrying ten minutes of words, not a 404 and not an empty body.
	let vtt = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{media_id}/transcript.vtt"),
		None,
		Some(&cookie),
	);
	assert_eq!(vtt.status, 200, "{}", vtt.text());
	let excerpt_end = last_cue(&vtt.text()).expect("the excerpt has cues");
	assert!(
		(599.0..=600.5).contains(&excerpt_end),
		"the ten-minute excerpt, whole: last cue at {excerpt_end}s"
	);
	assert!(vtt.text().contains(HEARD_WORDS));

	// The ask: the whole recording, by its owner.
	let (code, body) = door(
		&box_,
		"POST",
		"/derive",
		Some(&json!({ "b3": b3 }).to_string()),
		&cookie,
	);
	assert_eq!(code, 202, "the ask queues: {body}");
	let whole = poll(SETTLE, Duration::from_millis(500), || {
		transcripts(&cache_files(&box_))
			.into_iter()
			.find(|v| last_cue(v).is_some_and(|e| e > 600.5))
	});
	assert!(
		whole.is_some(),
		"the whole recording never landed: {}\n— the box said —\n{}",
		transcripts(&cache_files(&box_)).len(),
		box_.output()
	);

	// The very same URL, now the whole recording — and still one canonical:
	// the txt beside it is that longer VTT's own words.
	let vtt = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{media_id}/transcript.vtt"),
		None,
		Some(&cookie),
	);
	assert_eq!(vtt.status, 200, "{}", vtt.text());
	let whole_end = last_cue(&vtt.text()).expect("the whole recording has cues");
	assert!(
		(600.5..=602.5).contains(&whole_end),
		"the whole recording, not the excerpt: last cue at {whole_end}s"
	);
	let txt = node::request_bytes(
		box_.ports.kurji,
		"GET",
		&format!("/kurji/{media_id}/transcript.txt"),
		None,
		Some(&cookie),
	);
	assert_eq!(txt.status, 200, "{}", txt.text());
	assert_eq!(
		txt.text(),
		words_of(&vtt.text()),
		"the projection follows the fullest listen too"
	);
	assert!(
		vtt.text().matches(HEARD_WORDS).count() > excerpt.matches(HEARD_WORDS).count(),
		"the whole recording carries more of the words than the excerpt"
	);
	box_.shut_down();
}

/// **A swapped transcriber re-asks.** The key names the capability and the
/// contract, never the row behind it, so the words stand under the same key
/// — but a row *another model* wrote is not this one's answer, and the same
/// recording is heard again rather than served the old words.
#[test]
fn a_swapped_transcriber_hears_the_same_recording_again() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (stub, upstream) = stub_upstream(&rt);

	let spawn = box_deriving("hear_swap");
	node::models(spawn.dir(), &[
		("models.embed", "household-embed", &upstream),
		(
			"models.hear",
			"household-hear",
			&format!("{upstream}/inference"),
		),
	]);
	let mut box_ = spawn.env("SETTLE_SECS", "0").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "hear_swap_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	let sound = silent_wav(10, 8_000);
	put(&root, "sound/note.wav", &sound);
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	let landed = poll(SETTLE, Duration::from_millis(500), || {
		transcript_of(&cache_files(&box_))
	});
	assert!(landed.is_some(), "a transcript landed: {}", box_.output());
	let first = stub.hear_calls.load(Ordering::SeqCst);
	assert!(first >= 1);

	// The keeper points the listen at another row: the same address, a new
	// name. The old words are not the new transcriber's.
	node::models(&box_.dir, &[
		("models.embed", "household-embed", &upstream),
		(
			"models.hear",
			"household-hear-2",
			&format!("{upstream}/inference"),
		),
	]);
	let (code, body) = door(&box_, "POST", "/derive", None, &cookie);
	assert_eq!(code, 202, "a nudge: {body}");

	let again = poll(SETTLE, Duration::from_millis(500), || {
		(stub.hear_calls.load(Ordering::SeqCst) > first).then_some(())
	});
	assert!(
		again.is_some(),
		"a swapped model re-asks; the box made {} calls",
		stub.hear_calls.load(Ordering::SeqCst)
	);
	box_.shut_down();
}

/// **Eviction counts a derived artifact.** A one-byte cache budget: the
/// embedding's row is the only version a text file has, and it is counted —
/// so eviction takes it. Before it was a version, nothing in the cache
/// budget's own accounting could see it, and a fresh large transcript was
/// the first victim of nothing.
#[test]
fn eviction_counts_a_derived_artifact() {
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	let (_stub, upstream) = stub_upstream(&rt);

	let spawn = box_deriving("artifacts_evict");
	node::models(spawn.dir(), &[(
		"models.embed",
		"household-embed",
		&upstream,
	)]);
	let mut box_ = spawn
		.env("SETTLE_SECS", "0")
		.env("MEDIA_CACHE_MAX_BYTES", "1")
		.start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("lanli", "artifacts_evict_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	// A text file whose bytes outweigh the lease cap (256 KiB): the lease
	// refuses it, so the recipe carries no head and does not change when
	// the lease lands — one embed, one artifact, no re-embed behind the
	// eviction.
	let big = vec![b'x'; 300 * 1024];
	put(&root, "notes/big.txt", &big);
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root.canonicalize().unwrap()).wait_out();
	assert!(ok, "the ingest finishes clean:\n{out}");

	// The box did embed it — the shared sidecar grew (this rung asks no
	// model at all, so the sidecar is the proof the derivation ran)…
	let embedded = poll(SETTLE, Duration::from_millis(500), || {
		let sidecar = box_.file("cache/lanli/potion_base_8M_f16_r1.vec");
		(std::fs::metadata(&sidecar).map(|m| m.len()).unwrap_or(0) > 0).then_some(())
	});
	if embedded.is_none() {
		panic!("the box never embedded: {}", box_.output());
	}

	// …and the budget, which now counts the row, evicted it: the artifact
	// does not stand, where a box without the thin budget keeps it (the
	// boot cell above).
	let evicted = poll(SETTLE, Duration::from_millis(250), || {
		cache_files(&box_)
			.iter()
			.all(|(n, _)| n.ends_with(".part"))
			.then_some(())
	});
	if evicted.is_none() {
		let left: Vec<(String, usize)> = cache_files(&box_)
			.into_iter()
			.map(|(n, b)| (n, b.len()))
			.collect();
		panic!(
			"a derived artifact is evictable, not invisible — over a 1-byte budget these stand: {left:?}\n— the box said —\n{}",
			box_.output()
		);
	}
	box_.shut_down();
}
