//! Blind hunt: lanli's filing, proposals and budgets (docs/lanli.md).
//!
//! Authored under the blind rule — from the doc's promises and the
//! harness API only. Cells assert what SHOULD happen; a red one is a
//! finding.
//!
//! The cells, each one promise:
//!
//! | cell | promise |
//! |---|---|
//! | `by_kind_answers_with_no_model_and_the_dup_is_one_leaf` | docs/lanli.md corollary: "a lanli with no model configured is still useful"; "Facets": leaves are contents, not entries; SweepStats: the deterministic sweep reads zero bytes |
//! | `a_name_date_beats_mtime_in_by_date` | docs/lanli.md "Tiers 0–1": date precedence EXIF > name > mtime |
//! | `a_lost_savefile_rebuilds_identical_facets` | docs/lanli.md L0 gate: delete the savefile, the re-sweep rebuilds identical facets |
//! | `tier2_stops_exactly_at_its_budget` | docs/lanli.md "Tier 2": "Budgeted: a per-sweep call cap in config" — at the cap, never one past it |
//! | `a_second_identical_sweep_spends_zero_tokens` | docs/lanli.md "Tier 2" cache + L5 gate: "a second identical sweep spends zero tokens" |
//! | `the_model_sees_listings_never_contents_and_never_every_file` | docs/anchor.md "The funnel": one call per ambiguous dir, listings never contents, ~200-entry cap |
//! | `a_dismissed_proposal_never_comes_back` | docs/lanli.md "Proposals": "re-proposing the same thing is a bug, not persistence" |
//! | `accepting_files_under_the_users_token_and_undo_is_remembered` | docs/lanli.md "Proposals" + L5 gate: accept = the client acts; undo restores; an undone row is never re-proposed |
//! | `answers_are_scoped_to_the_askers_token` | docs/lanli.md "The scoping invariant": every query scoped to what the asker's token can read |
//! | `a_malformed_reply_is_a_refusal_never_a_label` | lanli::tier2 contract: a bad reply is a cached refusal, never a made-up label, never re-asked every sweep |
//! | `the_same_content_at_two_hosts_is_one_proposal` | lanli::proposals: "the same proposal never lands twice" — stable id over (content, destination) |
//! | `a_budget_of_zero_means_zero_calls` | docs/lanli.md "Tier 2": the cap is a cap — zero must not mean unlimited |
//! | `a_nudged_dir_jumps_tier2s_queue` | docs/anchor.md funnel + docs/lanli.md nudge door: "anything a human touches is judged next" |
//! | `facet_edges_overlap_and_emptiness_answer_honestly` | docs/lanli.md "Facets": views any app could render — an empty key answers empty, one content renders in every facet its facts earn |
//! | `an_accepted_but_unfiled_proposal_stays_answered` | docs/lanli.md "Proposals": only the human's answers are precious — an answer survives re-derivation even before the ops run |
//! | `only_the_ops_own_actor_may_undo_them` | docs/anchor.md canon: "Only the row's own actor may undo it" — the undo half of accept-without-a-loaded-gun |
//! | `tier4_without_its_url_never_calls` | config/lanli contract + lanli::pass: "No UPSTREAM_URL, no calls, ever" — a budget and a model name alone must not unlock the expensive tier |
//!
//! The librarian process is the real `lanli::serve::build`, re-exec'd
//! from this very test binary (`lanli_server` below) with its whole
//! environment handed to the child — nothing here mutates the shared
//! process env (the one rule tests/it/main.rs adds). Model tiers only
//! ever talk to [`stub_upstream`], a capturing fake — never a real
//! endpoint.

use std::{
	collections::BTreeSet,
	io::{Read, Write},
	net::{TcpListener, TcpStream},
	path::PathBuf,
	process::{Child, Command, Stdio},
	sync::{Arc, Mutex},
	time::Duration,
};

use serde_json::{Value, json as j};

use crate::node::{self, Node, Spawn};

/// Planted in every corpus file's bytes. Tier 2's contract is "never file
/// contents", so this string reaching the stub upstream is a red cell.
const SENTINEL: &str = "CONTENTS-MUST-NEVER-REACH-A-MODEL";

/// One deadline for every eventually in this hunt.
const WAIT: Duration = Duration::from_secs(30);

// Fixed timestamps, seconds since epoch.
const TS_2019_07_04: u64 = 1_562_241_600;
const TS_2021_03_02: u64 = 1_614_681_600;
const TS_2022_01_01: u64 = 1_640_995_200;

// ── the librarian, as a process ─────────────────────────────────────────

/// The re-exec door: when `LANLI_BLIND_SERVE` is set this "test" is the
/// lanli server, serving until killed. Unset (every normal run) it is a
/// no-op. Same trick the other out-of-binary services use, owned here so
/// this module stays inside its one-file write scope.
#[test]
fn lanli_server() {
	if std::env::var("LANLI_BLIND_SERVE").is_err() {
		return;
	}
	let rt = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.unwrap();
	rt.block_on(async {
		let (tx, rx) = tokio::sync::watch::channel(());
		// The parent kills the process; the channel never fires.
		std::mem::forget(tx);
		let slepau = lanli::serve::build(rx.clone()).await;
		slepau.run(rx).await;
	});
}

struct Librarian {
	child: Child,
	port: u16,
	log: PathBuf,
}

impl Drop for Librarian {
	fn drop(&mut self) {
		self.child.kill().ok();
		self.child.wait().ok();
	}
}

/// Boots the real lanli against `box_`'s media, with this cell's config.
/// `extra` pairs override the defaults; every name is set both bare and
/// `LANLI_`-prefixed (the config file documents both spellings).
fn librarian(box_: &Node, extra: &[(&str, String)]) -> Librarian {
	let port = node::free_port();
	let p = |n: &str| box_.file(n).to_string_lossy().into_owned();
	std::fs::create_dir_all(box_.file("lanli_back")).ok();
	let log = box_.file("lanli.log");
	let out = std::fs::File::create(&log).unwrap();
	let err = out.try_clone().unwrap();

	let mut cmd = Command::new(std::env::current_exe().unwrap());
	cmd
		.args([
			"anchor_blind_filing::lanli_server",
			"--exact",
			"--nocapture",
			"--test-threads=1",
		])
		.stdout(Stdio::from(out))
		.stderr(Stdio::from(err))
		.env("LANLI_BLIND_SERVE", "1")
		.env("LOG_LEVEL", "debug")
		.env("RATE_LIMIT_FACTOR", "1000")
		.env("K_PUBLIC", p("public.k"))
		.env("K_SECRET", p("secret.k"));

	// The parent test process runs under the dev env (MEDIA_SOCKET and
	// friends point at the dev lane) — scrub every name this child reads
	// before setting the ones this cell means.
	for k in [
		"SOCKET",
		"URL",
		"DB_PATH",
		"CACHE_PATH",
		"DB_BACKUP_FOLDER",
		"MEDIA_SOCKET",
		"MEDIA_URL",
		"SWEEP_SECS",
		"UPSTREAM_SMALL_URL",
		"UPSTREAM_URL",
		"TIER2_MODEL",
		"TIER2_BUDGET",
		"TIER4_MODEL",
		"TIER4_BUDGET",
		"EMBED_MODEL",
		"BLOB_MAX",
		"POOL_FOLDER",
		"K_FAMILY",
		"K_NODE",
		"DB_PATH_LOG",
	] {
		cmd.env_remove(k);
		cmd.env_remove(format!("LANLI_{k}"));
	}

	std::fs::create_dir_all(box_.file("lanli_vreji_db")).ok();
	let mut pairs: Vec<(String, String)> = vec![
		("SOCKET".into(), format!("127.0.0.1:{port}")),
		("URL".into(), format!("http://127.0.0.1:{port}")),
		("DB_PATH".into(), p("lanli.db.json")),
		("CACHE_PATH".into(), p("lanli.cache.json")),
		("DB_BACKUP_FOLDER".into(), p("lanli_back")),
		// A pool and a log of its own (as `lanli::lanli_at` gives its
		// librarian): with the dev lane's pool inherited, a fresh librarian
		// wakes up with the previous run's judgment cache — and a cell that
		// counts calls counts none.
		("POOL_FOLDER".into(), p("lanli_pool")),
		("K_FAMILY".into(), p("lanli_family.k")),
		("K_NODE".into(), p("lanli_node.k")),
		("DB_PATH_LOG".into(), p("lanli_vreji_db")),
		(
			"MEDIA_URL".into(),
			format!("http://127.0.0.1:{}", box_.ports.media),
		),
		(
			"MEDIA_SOCKET".into(),
			format!("127.0.0.1:{}", box_.ports.media),
		),
		// Cells that want the periodic sweep say so; the default is "only
		// the boot sweep", so call counting has one pass to count.
		("SWEEP_SECS".into(), "100000".into()),
	];
	for (k, v) in extra {
		pairs.push((k.to_string(), v.clone()));
	}
	for (k, v) in &pairs {
		cmd.env(k, v);
		cmd.env(format!("LANLI_{k}"), v);
	}

	let child = cmd.spawn().expect("the librarian to start");
	Librarian { child, port, log }
}

fn llog(l: &Librarian) -> String {
	let text = std::fs::read_to_string(&l.log).unwrap_or_default();
	let tail = text.len().saturating_sub(4000);
	text[tail..].to_string()
}

/// One request at the librarian's own port, bare path first, `/lanli`
/// prefix as the fallback (services register both spellings elsewhere).
fn lreq(
	l: &Librarian,
	method: &str,
	path: &str,
	body: Option<&str>,
	cookie: &str,
) -> (u16, String) {
	let (status, res) = node::request(l.port, method, path, body, Some(cookie));
	if status == 404 || status == 405 {
		return node::request(l.port, method, &format!("/lanli{path}"), body, Some(cookie));
	}
	(status, res)
}

// ── the stub upstream — the only model any tier may ever see ───────────

struct Stub {
	port: u16,
	/// Every request the "model" received: (path, body).
	calls: Arc<Mutex<Vec<(String, String)>>>,
}

impl Stub {
	fn count(&self) -> usize { self.calls.lock().unwrap().len() }

	fn snapshot(&self) -> Vec<(String, String)> { self.calls.lock().unwrap().clone() }
}

/// What a well-behaved household model would say: strict JSON, confident.
fn good_label() -> &'static str {
	r#"{"label": "blind/stub-label", "confidence": 0.9, "reason": "the stub is sure"}"#
}

/// An OpenAI-compatible `/v1/chat/completions` fake: answers every POST
/// with `content` as the assistant message, records every request.
fn stub_upstream(content: &'static str) -> Stub {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let port = listener.local_addr().unwrap().port();
	let calls: Arc<Mutex<Vec<(String, String)>>> = Default::default();
	let log = calls.clone();
	std::thread::spawn(move || {
		for stream in listener.incoming() {
			let Ok(mut s) = stream else { continue };
			let log = log.clone();
			std::thread::spawn(move || {
				// Keep-alive: serve requests on this connection until EOF.
				while let Some((path, body)) = read_http_request(&mut s) {
					log.lock().unwrap().push((path, body));
					let reply = j!({
						"choices": [{
							"index": 0,
							"message": { "role": "assistant", "content": content },
							"finish_reason": "stop"
						}],
						"usage": { "prompt_tokens": 7, "completion_tokens": 7, "total_tokens": 14 }
					})
					.to_string();
					let res = format!(
						"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{reply}",
						reply.len()
					);
					if s.write_all(res.as_bytes()).is_err() {
						return;
					}
				}
			});
		}
	});
	Stub { port, calls }
}

/// One HTTP/1.1 request off a stream: (path, body). None on EOF/garbage.
fn read_http_request(s: &mut TcpStream) -> Option<(String, String)> {
	s.set_read_timeout(Some(Duration::from_secs(120))).ok();
	let mut head = Vec::new();
	let mut byte = [0u8; 1];
	while !head.ends_with(b"\r\n\r\n") {
		match s.read(&mut byte) {
			Ok(1) => head.push(byte[0]),
			_ => return None,
		}
		if head.len() > 1 << 20 {
			return None;
		}
	}
	let head = String::from_utf8_lossy(&head).into_owned();
	let path = head.split_whitespace().nth(1)?.to_string();
	let length: usize = head
		.lines()
		.find(|l| l.to_ascii_lowercase().starts_with("content-length:"))
		.and_then(|l| l.split(':').nth(1))
		.and_then(|v| v.trim().parse().ok())
		.unwrap_or(0);
	let mut body = vec![0u8; length];
	s.read_exact(&mut body).ok()?;
	Some((path, String::from_utf8_lossy(&body).into_owned()))
}

// ── the corpus, through media's public ingest doors ────────────────────

struct F {
	path: String,
	bytes: Vec<u8>,
	/// Nanoseconds since epoch, as the wire carries it.
	mtime: u64,
}

fn file(path: &str, body: &str, mtime_secs: u64) -> F {
	F {
		path: path.into(),
		bytes: body.as_bytes().to_vec(),
		mtime: mtime_secs * 1_000_000_000,
	}
}

/// Lands `files` under `hosts/<host>/disk/…` with the user's token —
/// blobs first (multipart, named by blake3), then the tree journal.
/// Answers each file's content hash, in order.
fn ingest(box_: &Node, cookie: &str, host: &str, files: &[F]) -> Vec<String> {
	let hashes: Vec<String> = files
		.iter()
		.map(|f| blake3::hash(&f.bytes).to_hex().to_string())
		.collect();

	let mut seen = BTreeSet::new();
	let parts: Vec<(String, Vec<u8>)> = files
		.iter()
		.zip(&hashes)
		.filter(|(_, h)| seen.insert((*h).clone()))
		.map(|(f, h)| (h.clone(), f.bytes.clone()))
		.collect();
	for chunk in parts.chunks(50) {
		let mp =
			client::batch::multipart(chunk.iter().map(|(h, b)| (h.as_str(), b.as_slice())));
		let (status, res) = request_raw(
			box_.ports.media,
			"POST",
			"/ingest/blobs",
			&mp.content_type,
			&mp.body,
			cookie,
		);
		assert_eq!(status, 200, "landing blobs:\n{res}");
	}

	let entries: Vec<client::batch::TreeEntry> = files
		.iter()
		.zip(&hashes)
		.map(|(f, h)| client::batch::TreeEntry {
			path: f.path.clone(),
			kind: "file".into(),
			size: f.bytes.len() as u64,
			mtime: f.mtime,
			blake3: Some(h.clone()),
		})
		.collect();
	for body in client::batch::tree_bodies(host, "disk", &entries) {
		let (status, res) = node::request(
			box_.ports.media,
			"POST",
			"/ingest/tree",
			Some(&body),
			Some(cookie),
		);
		assert_eq!(status, 200, "journaling the tree:\n{res}");
	}
	hashes
}

/// [`node::request`] with a caller-chosen content type and a byte body —
/// the one thing the harness's request can't say (multipart).
fn request_raw(
	port: u16,
	method: &str,
	path: &str,
	content_type: &str,
	body: &[u8],
	cookie: &str,
) -> (u16, String) {
	let mut stream = node::poll(WAIT, Duration::from_millis(100), || {
		TcpStream::connect(("127.0.0.1", port)).ok()
	})
	.unwrap_or_else(|| panic!("nothing answered on {port}"));
	stream.set_read_timeout(Some(WAIT)).ok();
	let head = format!(
		"{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
		 X-Real-IP: 127.0.0.1\r\nCookie: {cookie}\r\n\
		 Content-Type: {content_type}\r\nContent-Length: {}\r\n\r\n",
		body.len()
	);
	stream.write_all(head.as_bytes()).unwrap();
	stream.write_all(body).unwrap();
	stream.flush().unwrap();
	let mut out = Vec::new();
	stream.read_to_end(&mut out).ok();
	let text = String::from_utf8_lossy(&out).into_owned();
	let status = text
		.split_whitespace()
		.nth(1)
		.and_then(|v| v.parse().ok())
		.unwrap_or(0);
	(status, text)
}

// ── views over lanli's socket ───────────────────────────────────────────

/// The nudge door: fire-and-forget (no `id`), exactly the protocol's
/// existing shape (docs/lanli.md, "The nudge door").
fn ws_nudge(l: &Librarian, cookie: &str, value: Option<Value>) {
	let rt = tokio::runtime::Builder::new_current_thread()
		.enable_all()
		.build()
		.unwrap();
	let port = l.port;
	let cookie = cookie.to_string();
	rt.block_on(async move {
		use futures_util::SinkExt;
		use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

		let mut req = format!("ws://127.0.0.1:{port}/stream")
			.into_client_request()
			.unwrap();
		req.headers_mut().insert("Cookie", cookie.parse().unwrap());
		req
			.headers_mut()
			.insert("X-Real-IP", "127.0.0.1".parse().unwrap());
		let (mut ws, _) = tokio_tungstenite::connect_async(req)
			.await
			.expect("lanli's /stream should upgrade for the nudge");
		let mut msg = j!({ "resource": "nudge" });
		if let Some(v) = value {
			msg["value"] = Value::String(v.to_string());
		}
		ws.send(Message::Text(msg.to_string().into()))
			.await
			.unwrap();
		// Give the frame time to land before the socket drops.
		tokio::time::sleep(Duration::from_millis(300)).await;
	});
}

/// One view request over lanli's `/stream`: `{id, resource}` in,
/// `Ok(value)` or `Err(the error's value)` out.
fn ws_view_result(l: &Librarian, cookie: &str, resource: &str) -> Result<Value, Value> {
	let rt = tokio::runtime::Builder::new_current_thread()
		.enable_all()
		.build()
		.unwrap();
	let port = l.port;
	let cookie = cookie.to_string();
	let resource = resource.to_string();
	let log = llog(l);
	rt.block_on(async move {
		use futures_util::{SinkExt, StreamExt};
		use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

		let mut socket = None;
		for path in ["/stream", "/lanli/stream"] {
			let mut req = format!("ws://127.0.0.1:{port}{path}")
				.into_client_request()
				.unwrap();
			req.headers_mut().insert("Cookie", cookie.parse().unwrap());
			req
				.headers_mut()
				.insert("X-Real-IP", "127.0.0.1".parse().unwrap());
			if let Ok((ws, _)) = tokio_tungstenite::connect_async(req).await {
				socket = Some(ws);
				break;
			}
		}
		let mut ws = socket.unwrap_or_else(|| {
			panic!("lanli's /stream should upgrade — librarian said:\n{log}")
		});
		let ask = j!({ "id": 7, "resource": resource }).to_string();
		ws.send(Message::Text(ask.into())).await.unwrap();
		loop {
			let msg = tokio::time::timeout(WAIT, ws.next())
				.await
				.unwrap_or_else(|_| panic!("no reply to the {resource:?} view within {WAIT:?}"))
				.expect("the socket should stay open")
				.expect("a readable frame");
			if !msg.is_text() {
				continue;
			}
			let v: Value = match serde_json::from_str(msg.to_text().unwrap()) {
				Ok(v) => v,
				Err(_) => continue,
			};
			if v.get("id").and_then(Value::as_u64) != Some(7) {
				continue;
			}
			let t = v
				.get("type")
				.or_else(|| v.get("_type"))
				.and_then(Value::as_str)
				.unwrap_or("");
			let value = v
				.get("value")
				.and_then(Value::as_str)
				.map(|s| serde_json::from_str(s).unwrap_or(Value::Null))
				.unwrap_or(Value::Null);
			return if t.eq_ignore_ascii_case("ok") {
				Ok(value)
			} else {
				Err(value)
			};
		}
	})
}

/// [`ws_view_result`], asserting the reply is `Ok` — what a view a
/// consumer renders must be.
fn ws_view(l: &Librarian, cookie: &str, resource: &str) -> Value {
	ws_view_result(l, cookie, resource)
		.unwrap_or_else(|e| panic!("the {resource:?} view answered an error: {e}"))
}

// ── small JSON spelunking ───────────────────────────────────────────────

fn find_key<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
	match v {
		Value::Object(m) => m
			.get(key)
			.or_else(|| m.values().find_map(|x| find_key(x, key))),
		Value::Array(a) => a.iter().find_map(|x| find_key(x, key)),
		_ => None,
	}
}

fn stats(l: &Librarian, cookie: &str) -> Value {
	let (status, res) = lreq(l, "GET", "/stats", None, cookie);
	assert_eq!(
		status,
		200,
		"lanli's /stats should answer a logged-in asker:\n{res}\n— librarian said —\n{}",
		llog(l)
	);
	node::json(&res)
}

/// Waits until a sweep has seen at least `want` unique contents.
fn wait_uniques(l: &Librarian, cookie: &str, want: u64) {
	let ok = node::until(WAIT, || {
		find_key(&stats(l, cookie), "uniques").and_then(Value::as_u64) >= Some(want)
	});
	assert!(
		ok,
		"waited {WAIT:?} for a sweep to see {want} uniques; stats: {}\n— librarian said —\n{}",
		stats(l, cookie),
		llog(l)
	);
}

/// Waits until a semantic pass has been accounted in /stats.
fn wait_pass(l: &Librarian, cookie: &str) -> Value {
	let ok = node::until(WAIT, || {
		find_key(&stats(l, cookie), "tier2_calls").is_some()
	});
	assert!(
		ok,
		"waited {WAIT:?} for a semantic pass to show in /stats: {}\n— librarian said —\n{}",
		stats(l, cookie),
		llog(l)
	);
	stats(l, cookie)
}

/// The last sweep's identity, for "another sweep happened" waits.
fn sweep_mark(l: &Librarian, cookie: &str) -> Option<u64> {
	let s = stats(l, cookie);
	let sweep = find_key(&s, "last_sweep")?;
	sweep.get("when").and_then(Value::as_u64)
}

/// Blocks until `more` further sweeps have run (distinct `when` marks —
/// the cells that use this run the sweep on a seconds cadence).
fn wait_more_sweeps(l: &Librarian, cookie: &str, more: usize) {
	let mut seen = BTreeSet::new();
	seen.extend(sweep_mark(l, cookie));
	let want = seen.len() + more;
	let ok = node::until(WAIT, || {
		seen.extend(sweep_mark(l, cookie));
		seen.len() >= want
	});
	assert!(
		ok,
		"waited {WAIT:?} for {more} more sweeps; marks seen: {seen:?}\n— librarian said —\n{}",
		llog(l)
	);
}

// ── facet + proposal vocabulary ─────────────────────────────────────────

/// The top-level facet list as name → count.
fn facet_counts(l: &Librarian, cookie: &str) -> std::collections::BTreeMap<String, u64> {
	let v = ws_view(l, cookie, "facets");
	let mut out = std::collections::BTreeMap::new();
	if let Some(a) = v.as_array() {
		for row in a {
			let name = row
				.get("facet")
				.or_else(|| row.get("name"))
				.and_then(Value::as_str)
				.unwrap_or_default()
				.to_string();
			let count = row.get("count").and_then(Value::as_u64).unwrap_or(0);
			out.insert(name, count);
		}
	}
	out
}

/// A normalized, order-independent snapshot of a facet view subtree.
fn snap(l: &Librarian, cookie: &str, resource: &str, depth: usize) -> Value {
	let v = ws_view(l, cookie, resource);
	let mut dirs = serde_json::Map::new();
	if depth > 0 {
		if let Some(a) = v.get("dirs").and_then(Value::as_array) {
			for d in a {
				if let Some(name) = d.get("name").and_then(Value::as_str) {
					dirs.insert(
						name.into(),
						snap(l, cookie, &format!("{resource}/{name}"), depth - 1),
					);
				}
			}
		}
	}
	let mut files: Vec<Value> = v
		.get("files")
		.and_then(Value::as_array)
		.cloned()
		.unwrap_or_default();
	files.sort_by_key(|f| {
		(
			f.get("b3")
				.and_then(Value::as_str)
				.unwrap_or("")
				.to_string(),
			f.get("name")
				.and_then(Value::as_str)
				.unwrap_or("")
				.to_string(),
		)
	});
	j!({ "dirs": dirs, "files": files })
}

/// Every facet, three levels deep, normalized — the regenerability diff.
fn facet_snapshot(l: &Librarian, cookie: &str) -> Value {
	let mut out = serde_json::Map::new();
	for (facet, count) in facet_counts(l, cookie) {
		out.insert(
			facet.clone(),
			j!({ "count": count, "tree": snap(l, cookie, &format!("facets/{facet}"), 3) }),
		);
	}
	Value::Object(out)
}

/// Every leaf b3 under one facet, three levels deep.
fn facet_leaf_b3s(l: &Librarian, cookie: &str, facet: &str) -> Vec<String> {
	let tree = snap(l, cookie, &format!("facets/{facet}"), 3);
	let mut out = Vec::new();
	fn walk(v: &Value, out: &mut Vec<String>) {
		if let Some(files) = v.get("files").and_then(Value::as_array) {
			for f in files {
				if let Some(b3) = f.get("b3").and_then(Value::as_str) {
					out.push(b3.to_string());
				}
			}
		}
		if let Some(dirs) = v.get("dirs").and_then(Value::as_object) {
			for d in dirs.values() {
				walk(d, out);
			}
		}
	}
	walk(&tree, &mut out);
	out
}

/// The asker's open proposals, as flat rows (objects carrying id + to),
/// wherever the view's grouping nests them.
fn proposal_rows(l: &Librarian, cookie: &str) -> Vec<Value> {
	let (status, res) = lreq(l, "GET", "/proposals", None, cookie);
	assert_eq!(
		status,
		200,
		"the proposals view should answer a logged-in asker:\n{res}\n— librarian said —\n{}",
		llog(l)
	);
	let mut rows = Vec::new();
	fn collect(v: &Value, out: &mut Vec<Value>) {
		match v {
			Value::Object(m) => {
				if m.contains_key("id") && m.contains_key("to") {
					out.push(v.clone());
				}
				for x in m.values() {
					collect(x, out);
				}
			},
			Value::Array(a) => {
				for x in a {
					collect(x, out);
				}
			},
			_ => {},
		}
	}
	collect(&node::json(&res), &mut rows);
	rows
}

fn row_ids(rows: &[Value]) -> Vec<String> {
	let mut ids: Vec<String> = rows
		.iter()
		.filter_map(|r| r.get("id").and_then(Value::as_str).map(str::to_string))
		.collect();
	ids.sort();
	ids.dedup();
	ids
}

/// Accepts rows and answers the op list the door replies with.
fn accept(l: &Librarian, cookie: &str, action: Value) -> Vec<Value> {
	let (status, res) = lreq(
		l,
		"POST",
		"/proposals/accept",
		Some(&action.to_string()),
		cookie,
	);
	assert!(
		status == 200,
		"accepting {action} should answer the ops:\n{res}\n— librarian said —\n{}",
		llog(l)
	);
	let v = node::json(&res);
	find_key(&v, "ops")
		.and_then(Value::as_array)
		.cloned()
		.or_else(|| v.as_array().cloned())
		.unwrap_or_default()
}

/// Runs an accept's ops against media's tree doors with the user's own
/// token — the CALLER acts, exactly as the contract says. Answers the
/// journal seqs the doors wrote (the undo's handle).
fn run_ops(box_: &Node, cookie: &str, ops: &[Value]) -> Vec<u64> {
	let mut seqs = Vec::new();
	for op in ops {
		let o = op
			.as_object()
			.unwrap_or_else(|| panic!("an op that isn't an object: {op}"));
		let (door, body): (String, Value) = if let (Some(d), Some(b)) =
			(o.get("door").and_then(Value::as_str), o.get("body"))
		{
			(d.into(), b.clone())
		} else if let (Some(d), Some(b)) =
			(o.get("path").and_then(Value::as_str), o.get("body"))
		{
			(d.into(), b.clone())
		} else if o.contains_key("blake3") {
			("/tree/link".into(), op.clone())
		} else if o.contains_key("parent") && o.contains_key("name") {
			("/tree/mkdir".into(), op.clone())
		} else if o.len() == 1 {
			let (k, v) = o.iter().next().unwrap();
			(format!("/tree/{k}"), v.clone())
		} else {
			panic!("an op shape this hunter doesn't know: {op}")
		};
		let door = if door.starts_with('/') {
			door.replace("/media/", "/")
		} else {
			format!("/tree/{door}")
		};
		let (status, res) = node::request(
			box_.ports.media,
			"POST",
			&door,
			Some(&body.to_string()),
			Some(cookie),
		);
		if status == 409 && door.contains("mkdir") {
			continue; // "already there" is fine to skip — the contract says so
		}
		assert_eq!(
			status, 200,
			"running the accepted op {op} at {door}:\n{res}"
		);
		if let Some(s) = find_key(&node::json(&res), "seqs").and_then(Value::as_array) {
			seqs.extend(s.iter().filter_map(Value::as_u64));
		}
	}
	seqs
}

// ── media's tree, walked for verification ───────────────────────────────

fn media_list(box_: &Node, cookie: &str, id: &str) -> Vec<Value> {
	let (status, res) = node::request(
		box_.ports.media,
		"GET",
		&format!("/tree/{id}/list"),
		None,
		Some(cookie),
	);
	assert_eq!(status, 200, "listing {id}:\n{res}");
	node::json(&res)
		.get("entries")
		.and_then(Value::as_array)
		.cloned()
		.unwrap_or_default()
}

/// Every content hash reachable under `tree/` right now.
fn tree_b3s(box_: &Node, cookie: &str) -> BTreeSet<String> {
	let mut out = BTreeSet::new();
	let Some(tree_id) = media_list(box_, cookie, "root")
		.iter()
		.find(|r| r.get("name").and_then(Value::as_str) == Some("tree"))
		.and_then(|r| r.get("id").and_then(Value::as_str).map(str::to_string))
	else {
		return out;
	};
	fn walk(box_: &Node, cookie: &str, id: &str, depth: usize, out: &mut BTreeSet<String>) {
		if depth == 0 {
			return;
		}
		for row in media_list(box_, cookie, id) {
			match row.get("blake3").and_then(Value::as_str) {
				Some(b3) => {
					out.insert(b3.to_string());
				},
				None => {
					if let Some(id) = row.get("id").and_then(Value::as_str) {
						walk(box_, cookie, id, depth - 1, out);
					}
				},
			}
		}
	}
	walk(box_, cookie, &tree_id, 6, &mut out);
	out
}

// ── corpora ─────────────────────────────────────────────────────────────

/// `dirs` × `files` of rule-proof names (no dates, no camera/screenshot/
/// download shapes) — what tier 2 exists for. Content carries [`SENTINEL`].
fn ambiguous_corpus(dirs: usize, files: usize) -> Vec<F> {
	let mut out = Vec::new();
	for d in 0..dirs {
		for f in 0..files {
			let name = format!(
				"misc-{}/{}{}.dat",
				(b'a' + d as u8) as char,
				(b'a' + (f / 26) as u8) as char,
				(b'a' + (f % 26) as u8) as char
			);
			let body = format!("{SENTINEL} dir {d} file {f}");
			out.push(file(&name, &body, TS_2021_03_02));
		}
	}
	out
}

/// Three name-dated photos — tier 1 dates them from the name alone, which
/// is what derives deterministic date proposals with no model configured.
fn dated_corpus() -> Vec<F> {
	(1..=3)
		.map(|i| {
			file(
				&format!("Photos/IMG-2019070{i}-WA000{i}.jpg"),
				&format!("{SENTINEL} photo {i}"),
				TS_2022_01_01,
			)
		})
		.collect()
}

// ═════════════════════════════════════════ the cells ════════════════════

/// docs/lanli.md, the corollary: "a lanli with no model configured is
/// still useful … `by-kind/` work[s] on a box that has never loaded a
/// model" — and "Facets": "Leaves are contents, not entries. One photo on
/// three old laptops is one row." SweepStats' own contract: the
/// deterministic sweep fetches zero bytes of content.
#[test]
fn by_kind_answers_with_no_model_and_the_dup_is_one_leaf() {
	let box_ = Spawn::new("blind_filing", "by_kind").start();
	let cookie = node::super_cookie(&box_);

	let dup = format!("{SENTINEL} the same bytes on two old laptops");
	let b3_dup = blake3::hash(dup.as_bytes()).to_hex().to_string();
	ingest(&box_, &cookie, "anna-old", &[
		file("Documents/dup.txt", &dup, TS_2019_07_04),
		file(
			"Documents/letter.txt",
			&format!("{SENTINEL} a letter"),
			TS_2019_07_04,
		),
	]);
	ingest(&box_, &cookie, "ben-old", &[file(
		"Backup/duplicate-copy.txt",
		&dup,
		TS_2021_03_02,
	)]);

	let l = librarian(&box_, &[]);
	wait_uniques(&l, &cookie, 2);

	// by-kind answers with no model configured.
	let counts = facet_counts(&l, &cookie);
	assert!(
		counts.get("kind").copied().unwrap_or(0) >= 2,
		"by-kind/ should work on a box that never loaded a model (docs/lanli.md); facets: {counts:?}\n{}",
		llog(&l)
	);

	// Leaves are contents, not entries: the dup is exactly one leaf.
	let leaves = facet_leaf_b3s(&l, &cookie, "kind");
	let dups = leaves.iter().filter(|b| **b == b3_dup).count();
	assert_eq!(
		dups, 1,
		"one content on two old laptops must be ONE facet leaf (docs/lanli.md, Facets); saw {dups} of {b3_dup} in {leaves:?}"
	);

	// The deterministic tiers read facts, never bytes.
	let s = stats(&l, &cookie);
	let sweep_bytes = find_key(&s, "last_sweep")
		.and_then(|v| v.get("blob_bytes"))
		.and_then(Value::as_u64);
	assert_eq!(
		sweep_bytes,
		Some(0),
		"the deterministic sweep has no fetch path for content (lanli::db::SweepStats); stats: {s}"
	);
	if let Some(pass) = find_key(&s, "last_pass").filter(|v| !v.is_null()) {
		assert_eq!(
			pass.get("tier2_calls").and_then(Value::as_u64),
			Some(0),
			"no model configured means zero model calls, ever; pass: {pass}"
		);
	}
}

/// docs/lanli.md, "Tiers 0–1": "Date precedence, fixed: EXIF > name >
/// mtime". A file named for 2019 with a 2022 mtime belongs to 2019 in
/// by-date, and 2022 must not exist as a facet dir.
#[test]
fn a_name_date_beats_mtime_in_by_date() {
	let box_ = Spawn::new("blind_filing", "name_date").start();
	let cookie = node::super_cookie(&box_);
	let body = format!("{SENTINEL} a whatsapp photo");
	let b3 = blake3::hash(body.as_bytes()).to_hex().to_string();
	ingest(&box_, &cookie, "oldbox", &[file(
		"Photos/IMG-20190704-WA0001.jpg",
		&body,
		TS_2022_01_01,
	)]);

	let l = librarian(&box_, &[]);
	wait_uniques(&l, &cookie, 1);

	let date = ws_view(&l, &cookie, "facets/date");
	let years: Vec<String> = date
		.get("dirs")
		.and_then(Value::as_array)
		.map(|a| {
			a.iter()
				.filter_map(|d| d.get("name").and_then(Value::as_str).map(str::to_string))
				.collect()
		})
		.unwrap_or_default();
	assert!(
		years.contains(&"2019".to_string()),
		"a name carrying 2019-07-04 dates the file 2019 (name beats mtime, docs/lanli.md); by-date years: {years:?}\n{}",
		llog(&l)
	);
	assert!(
		!years.contains(&"2022".to_string()),
		"mtime is the fallback of last resort — it must not win over a name date; by-date years: {years:?}"
	);

	let july = ws_view(&l, &cookie, "facets/date/2019/07");
	let leaf_b3s: Vec<&str> = july
		.get("files")
		.and_then(Value::as_array)
		.map(|a| {
			a.iter()
				.filter_map(|f| f.get("b3").and_then(Value::as_str))
				.collect()
		})
		.unwrap_or_default();
	assert!(
		leaf_b3s.contains(&b3.as_str()),
		"facets/date/2019/07 should list the photo's content ({b3}); got {july}"
	);
}

/// docs/lanli.md, L0 gate: "delete lanli's savefile and the re-sweep
/// rebuilds identical facts from views alone — regenerability proven,
/// not assumed."
#[test]
fn a_lost_savefile_rebuilds_identical_facets() {
	let box_ = Spawn::new("blind_filing", "regen").start();
	let cookie = node::super_cookie(&box_);
	let mut corpus = dated_corpus();
	corpus.push(file(
		"Documents/notes.txt",
		&format!("{SENTINEL} plain notes"),
		TS_2021_03_02,
	));
	ingest(&box_, &cookie, "oldbox", &corpus);

	let l = librarian(&box_, &[]);
	wait_uniques(&l, &cookie, 4);
	let before = facet_snapshot(&l, &cookie);
	assert!(
		before.as_object().map(|m| !m.is_empty()).unwrap_or(false),
		"the snapshot before the loss should not be empty: {before}"
	);
	drop(l); // killed, never graceful — the savefile is simply gone

	std::fs::remove_file(box_.file("lanli.db.json")).ok();
	std::fs::remove_file(box_.file("lanli.cache.json")).ok();

	let l = librarian(&box_, &[]);
	wait_uniques(&l, &cookie, 4);
	let after = facet_snapshot(&l, &cookie);
	assert_eq!(
		before,
		after,
		"dropping the savefile and re-sweeping must rebuild IDENTICAL facets (docs/lanli.md L0)\n— librarian said —\n{}",
		llog(&l)
	);
}

/// docs/lanli.md, "Tier 2": "Budgeted: a per-sweep call cap in config".
/// Four ambiguous dirs under a budget of two means exactly two model
/// calls — at the budget, never one past it.
#[test]
fn tier2_stops_exactly_at_its_budget() {
	let box_ = Spawn::new("blind_filing", "budget").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &ambiguous_corpus(4, 3));

	let stub = stub_upstream(good_label());
	let l = librarian(&box_, &[
		(
			"UPSTREAM_SMALL_URL",
			format!("http://127.0.0.1:{}", stub.port),
		),
		("TIER2_MODEL", "blind-model".into()),
		("TIER2_BUDGET", "2".into()),
	]);
	wait_uniques(&l, &cookie, 12);
	let s = wait_pass(&l, &cookie);

	// Let any in-flight dribble land before counting.
	std::thread::sleep(Duration::from_millis(1500));
	let calls = stub.count();
	assert_eq!(
		calls,
		2,
		"four ambiguous dirs under a budget of 2 means exactly 2 upstream calls — \
		 not fewer, never one past (docs/lanli.md, Tier 2); the stub saw {calls}:\n{:?}\n— stats —\n{s}\n{}",
		stub
			.snapshot()
			.iter()
			.map(|(p, _)| p.clone())
			.collect::<Vec<_>>(),
		llog(&l)
	);

	let pass = find_key(&s, "last_pass").cloned().unwrap_or(Value::Null);
	assert_eq!(
		pass.get("tier2_budget").and_then(Value::as_u64),
		Some(2),
		"the pass should account the budget it ran under: {pass}"
	);
	assert_eq!(
		pass.get("tier2_calls").and_then(Value::as_u64),
		Some(2),
		"the meter must agree with the wire — 2 calls made: {pass}"
	);

	// Tier boundary: with no UPSTREAM_URL there is nothing but tier-2 chat.
	for (path, _) in stub.snapshot() {
		assert!(
			path.contains("chat/completions"),
			"with only url_small configured, every upstream request is tier-2 chat; saw {path}"
		);
	}
}

/// docs/lanli.md, "Tier 2": "Same dir content … → cache hit, zero
/// tokens", and the L5 gate: "a second identical sweep spends zero
/// tokens."
#[test]
fn a_second_identical_sweep_spends_zero_tokens() {
	let box_ = Spawn::new("blind_filing", "cache").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &ambiguous_corpus(3, 3));

	let stub = stub_upstream(good_label());
	let l = librarian(&box_, &[
		(
			"UPSTREAM_SMALL_URL",
			format!("http://127.0.0.1:{}", stub.port),
		),
		("TIER2_MODEL", "blind-model".into()),
		("TIER2_BUDGET", "64".into()),
		("SWEEP_SECS", "3".into()),
	]);
	wait_uniques(&l, &cookie, 9);

	// The first pass judges all three dirs.
	let ok = node::until(WAIT, || stub.count() >= 3);
	assert!(
		ok,
		"three ambiguous dirs under a roomy budget should be judged; the stub saw {}:\n{}",
		stub.count(),
		llog(&l)
	);
	let spent = stub.count();

	// Two more sweeps over identical content: zero tokens.
	wait_more_sweeps(&l, &cookie, 2);
	assert_eq!(
		stub.count(),
		spent,
		"a second identical sweep spends ZERO tokens (docs/lanli.md L5 gate); the stub saw more calls\n{}",
		llog(&l)
	);
}

/// docs/anchor.md, "The funnel": tier 2 reads "a listing (names, sizes,
/// dates — never contents)", one call per ambiguous dir — "thousands of
/// files per call … Not millions. Ever." And docs/lanli.md: "sampled to a
/// cap (~200 entries, deterministically: first N sorted)".
#[test]
fn the_model_sees_listings_never_contents_and_never_every_file() {
	let box_ = Spawn::new("blind_filing", "funnel").start();
	let cookie = node::super_cookie(&box_);

	let mut corpus = ambiguous_corpus(3, 10);
	for i in 0..210 {
		corpus.push(file(
			&format!("bigdir/f{i:03}.bin"),
			&format!("{SENTINEL} big {i}"),
			TS_2021_03_02,
		));
	}
	ingest(&box_, &cookie, "oldbox", &corpus);

	let stub = stub_upstream(good_label());
	let l = librarian(&box_, &[
		(
			"UPSTREAM_SMALL_URL",
			format!("http://127.0.0.1:{}", stub.port),
		),
		("TIER2_MODEL", "blind-model".into()),
		("TIER2_BUDGET", "64".into()),
	]);
	wait_uniques(&l, &cookie, 240);
	wait_pass(&l, &cookie);
	std::thread::sleep(Duration::from_millis(1500));

	let calls = stub.snapshot();
	assert!(
		!calls.is_empty(),
		"four ambiguous dirs and a configured model means at least one call\n{}",
		llog(&l)
	);
	assert!(
		calls.len() <= 4,
		"240 files in 4 ambiguous dirs is at most 4 calls — the funnel never visits every file \
		 (docs/anchor.md); the stub saw {}",
		calls.len()
	);

	for (path, body) in &calls {
		assert!(
			!body.contains(SENTINEL),
			"file CONTENTS reached the model — tier 2's contract is listings only, never contents \
			 (docs/lanli.md, Tier 2); request at {path}:\n{body}"
		);
		assert!(
			path.contains("chat/completions"),
			"with only url_small configured, every upstream request is tier-2 chat; saw {path}"
		);
	}

	let big = calls
		.iter()
		.find(|(_, b)| b.contains("bigdir"))
		.map(|(_, b)| b.clone())
		.unwrap_or_else(|| {
			panic!(
				"the 210-file dir is the largest unjudged subtree — 'largest first' says it is judged \
				 under a budget of 64; bodies:\n{:?}",
				calls.iter().map(|(_, b)| &b[..b.len().min(300)]).collect::<Vec<_>>()
			)
		});
	assert!(
		big.contains("f005.bin"),
		"the listing samples the first N sorted — f005.bin belongs in it:\n{big}"
	);
	assert!(
		!big.contains("f205.bin"),
		"the listing is capped at ~200 entries (first N sorted, docs/lanli.md) — entry 206 must \
		 not be in the prompt:\n{big}"
	);
}

/// docs/lanli.md, "Proposals": "Reject = state flip, nothing else. A
/// dismissed proposal's judgment stays cached — re-proposing the same
/// thing is a bug, not persistence."
#[test]
fn a_dismissed_proposal_never_comes_back() {
	let box_ = Spawn::new("blind_filing", "dismiss").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &dated_corpus());

	let l = librarian(&box_, &[("SWEEP_SECS", "3".into())]);
	wait_uniques(&l, &cookie, 3);

	// The deterministic date proposals derive with no model configured.
	let ok = node::until(WAIT, || !proposal_rows(&l, &cookie).is_empty());
	assert!(
		ok,
		"name-dated photos should derive date proposals with zero model calls \
		 (docs/lanli.md, Proposals; lanli with no model is still useful)\n{}",
		llog(&l)
	);
	let rows = proposal_rows(&l, &cookie);
	let batch = rows[0]
		.get("batch")
		.and_then(Value::as_str)
		.unwrap_or("dates")
		.to_string();

	// The human says no to the whole idea.
	let (status, res) = lreq(
		&l,
		"POST",
		"/proposals/dismiss",
		Some(&j!({ "batch": batch }).to_string()),
		&cookie,
	);
	assert!(
		status == 200 || status == 204,
		"a batch dismiss covers every open row of the cause:\n{res}"
	);
	assert!(
		proposal_rows(&l, &cookie).is_empty(),
		"a dismissal is a state flip — the open set empties now"
	);

	// Sweeps keep coming; the answer must be remembered.
	wait_more_sweeps(&l, &cookie, 2);
	let back = proposal_rows(&l, &cookie);
	assert!(
		back.is_empty(),
		"re-proposing what a human said no to is a bug, not persistence (docs/lanli.md); \
		 came back: {back:?}\n{}",
		llog(&l)
	);
}

/// docs/lanli.md, "Proposals" + L5 gate: "Accept = the client acts, not
/// lanli" — accepting answers ops, moves nothing by itself; the caller
/// runs them with the user's own token; "undo restores them"; and an
/// undone row is "treated like a dismissal … re-proposing it is a bug."
#[test]
fn accepting_files_under_the_users_token_and_undo_is_remembered() {
	let box_ = Spawn::new("blind_filing", "accept_undo").start();
	let cookie = node::super_cookie(&box_);
	let b3s: BTreeSet<String> = ingest(&box_, &cookie, "oldbox", &dated_corpus())
		.into_iter()
		.collect();

	let l = librarian(&box_, &[("SWEEP_SECS", "3".into())]);
	wait_uniques(&l, &cookie, 3);
	let ok = node::until(WAIT, || !proposal_rows(&l, &cookie).is_empty());
	assert!(ok, "date proposals should derive\n{}", llog(&l));
	let rows = proposal_rows(&l, &cookie);
	let ids = row_ids(&rows);
	for row in &rows {
		let to = row.get("to").and_then(Value::as_str).unwrap_or("");
		assert!(
			!to.starts_with("hosts"),
			"hosts/ is never a write target — a proposal's `to` is a tree/ path: {row}"
		);
	}

	// Accept answers the ops; the tail is answered by ids, the sure rows
	// by their batch — ask by ids first, fall back to the batch.
	let mut ops = accept(&l, &cookie, j!({ "ids": ids }));
	if ops.is_empty() {
		let batch = rows[0]
			.get("batch")
			.and_then(Value::as_str)
			.unwrap_or("dates");
		ops = accept(&l, &cookie, j!({ "batch": batch }));
	}
	assert!(
		!ops.is_empty(),
		"accept flips the rows and ANSWERS THE OPS (docs/lanli.md, Proposals); got none\n{}",
		llog(&l)
	);

	// lanli never executes: nothing moved yet.
	assert!(
		tree_b3s(&box_, &cookie).is_empty(),
		"accepting alone must move NOTHING — lanli has no verb that changes what anyone stores \
		 (docs/lanli.md, refusals)"
	);

	// The caller acts, with the user's own token.
	let mut seqs = run_ops(&box_, &cookie, &ops);
	assert!(
		!seqs.is_empty(),
		"media's doors answer the seqs the undo takes (docs/anchor.md, canon)"
	);
	let placed = tree_b3s(&box_, &cookie);
	assert!(
		b3s.is_subset(&placed),
		"the accepted ops file the content under tree/ (L5 gate: 'accept moves files under the \
		 user's token'); placed: {placed:?}, wanted: {b3s:?}"
	);

	// Content now named under tree/ is never proposed again.
	wait_more_sweeps(&l, &cookie, 2);
	let open = row_ids(&proposal_rows(&l, &cookie));
	for id in &ids {
		assert!(
			!open.contains(id),
			"an accepted-and-filed proposal must not re-open ({id}); open: {open:?}"
		);
	}

	// Undo restores them.
	seqs.sort_unstable();
	seqs.reverse();
	let (status, res) = node::request(
		box_.ports.media,
		"POST",
		"/tree/undo",
		Some(&j!({ "seqs": seqs }).to_string()),
		Some(&cookie),
	);
	assert_eq!(
		status, 200,
		"the history window inverts the very seqs the accepted ops journaled (docs/lanli.md):\n{res}"
	);
	let after = tree_b3s(&box_, &cookie);
	assert!(
		after.is_disjoint(&b3s),
		"undo restores the tree — the filed content leaves tree/ again; still there: {after:?}"
	);

	// Tell the librarian, then make sure it remembers it was wrong.
	let (status, res) = lreq(
		&l,
		"POST",
		"/proposals/undone",
		Some(&j!({ "ids": ids }).to_string()),
		&cookie,
	);
	assert!(
		status == 200 || status == 204,
		"the undone door flips the rows so the librarian remembers:\n{res}"
	);
	wait_more_sweeps(&l, &cookie, 2);
	let open = row_ids(&proposal_rows(&l, &cookie));
	for id in &ids {
		assert!(
			!open.contains(id),
			"an undone proposal is never re-proposed (docs/lanli.md, State::Undone); {id} re-opened: {open:?}\n{}",
			llog(&l)
		);
	}
}

/// docs/lanli.md, "The scoping invariant": "every query is scoped at
/// query time to what the asker's own token can read … anything less is
/// a side channel wearing a search box."
#[test]
fn answers_are_scoped_to_the_askers_token() {
	let box_ = Spawn::new("blind_filing", "scoping").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &dated_corpus());
	node::new_member(&box_, &cookie, "mary12", "mary12");
	let mary = node::login(&box_, "mary12", "mary12");

	let l = librarian(&box_, &[("SWEEP_SECS", "3".into())]);
	wait_uniques(&l, &cookie, 3);
	let ok = node::until(WAIT, || !proposal_rows(&l, &cookie).is_empty());
	assert!(
		ok,
		"john's proposals should derive (positive control)\n{}",
		llog(&l)
	);

	// Positive control: the owner sees a populated household.
	let johns = facet_counts(&l, &cookie);
	assert!(
		johns.values().any(|c| *c > 0),
		"the owner's facets should be populated (positive control): {johns:?}"
	);

	// Mary owns none of it: her facets are empty …
	let marys = facet_counts(&l, &mary);
	assert!(
		marys.values().all(|c| *c == 0),
		"facet answers join hash → entries the ASKER owns before anything leaves lanli \
		 (docs/lanli.md, scoping invariant); mary sees: {marys:?}"
	);
	let mary_dates = ws_view(&l, &mary, "facets/date");
	let mary_dirs = mary_dates
		.get("dirs")
		.and_then(Value::as_array)
		.cloned()
		.unwrap_or_default();
	assert!(
		mary_dirs.is_empty(),
		"mary's by-date must be empty — one household index, per-user visibility; got {mary_dates}"
	);

	// … and so is her inbox.
	let mary_rows = proposal_rows(&l, &mary);
	assert!(
		mary_rows.is_empty(),
		"every proposal answer is scoped to what the asker owns (lanli::ends); mary sees: {mary_rows:?}"
	);

	// The side channel the doc names: to mary, a facet key that exists only
	// in john's estate must be INDISTINGUISHABLE from one that exists in
	// nobody's — an Ok/Err (or empty/err) difference is existence leaking.
	let johns_year = ws_view_result(&l, &mary, "facets/date/2019");
	let nobodys_year = ws_view_result(&l, &mary, "facets/date/1999");
	let shape = |r: &Result<Value, Value>| match r {
		Ok(v) => format!(
			"ok dirs={} files={}",
			v.get("dirs").and_then(Value::as_array).map_or(0, Vec::len),
			v.get("files").and_then(Value::as_array).map_or(0, Vec::len)
		),
		Err(e) => format!("err {e}"),
	};
	assert_eq!(
		shape(&johns_year),
		shape(&nobodys_year),
		"a key the asker can't read must answer exactly like a key that doesn't exist — \
		 'anything less is a side channel wearing a search box' (docs/lanli.md, scoping); \
		 john's 2019 to mary: {johns_year:?}, nobody's 1999 to mary: {nobodys_year:?}"
	);
}

/// lanli::tier2's contract: a malformed reply is a NAMED, briefly-cached
/// refusal — "never a made-up label", and "a malformed reply isn't
/// re-asked every sweep". The meter shows it (PassStats.tier2_refusals).
#[test]
fn a_malformed_reply_is_a_refusal_never_a_label() {
	let box_ = Spawn::new("blind_filing", "refusal").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &ambiguous_corpus(2, 3));

	let stub = stub_upstream("I really cannot say, sorry.");
	let l = librarian(&box_, &[
		(
			"UPSTREAM_SMALL_URL",
			format!("http://127.0.0.1:{}", stub.port),
		),
		("TIER2_MODEL", "blind-model".into()),
		("TIER2_BUDGET", "64".into()),
		("SWEEP_SECS", "3".into()),
	]);
	wait_uniques(&l, &cookie, 6);

	let ok = node::until(WAIT, || stub.count() >= 2);
	assert!(
		ok,
		"two ambiguous dirs should each be asked once\n{}",
		llog(&l)
	);

	// The refusal is visible in the meter.
	let ok = node::until(WAIT, || {
		find_key(&stats(&l, &cookie), "tier2_refusals").and_then(Value::as_u64) >= Some(1)
	});
	assert!(
		ok,
		"refusals are metered and visible in status (lanli::db::PassStats); stats: {}\n{}",
		stats(&l, &cookie),
		llog(&l)
	);

	// Cached: sweeps keep coming, the same bad question is not re-asked.
	let asked = stub.count();
	wait_more_sweeps(&l, &cookie, 2);
	assert_eq!(
		stub.count(),
		asked,
		"a refusal stays cached (REFUSAL_TTL) — one bad reply must not be re-asked every sweep\n{}",
		llog(&l)
	);

	// Never a made-up label: the model's prose appears in no facet.
	let snapshot = facet_snapshot(&l, &cookie).to_string();
	assert!(
		!snapshot.to_ascii_lowercase().contains("cannot"),
		"a malformed reply must never become a label (lanli::tier2::refusal); facets: {snapshot}"
	);
}

/// lanli::proposals: "The stable identity: same content, same destination
/// — same proposal" and "the same proposal never lands twice." The same
/// photo on two old laptops (different names, same bytes, same name-date)
/// must be ONE date proposal, never two.
#[test]
fn the_same_content_at_two_hosts_is_one_proposal() {
	let box_ = Spawn::new("blind_filing", "two_hosts").start();
	let cookie = node::super_cookie(&box_);
	let body = format!("{SENTINEL} one photo, two laptops");
	let b3 = blake3::hash(body.as_bytes()).to_hex().to_string();
	ingest(&box_, &cookie, "anna-old", &[file(
		"Photos/IMG-20190704-WA0001.jpg",
		&body,
		TS_2022_01_01,
	)]);
	ingest(&box_, &cookie, "ben-old", &[file(
		"Backup/IMG-20190704-WA0001.jpg",
		&body,
		TS_2021_03_02,
	)]);

	let l = librarian(&box_, &[("SWEEP_SECS", "3".into())]);
	wait_uniques(&l, &cookie, 1);
	let ok = node::until(WAIT, || !proposal_rows(&l, &cookie).is_empty());
	assert!(ok, "a date proposal should derive\n{}", llog(&l));

	// The view's rows carry id/from/to — the photo is the one whose `to`
	// wears its filename (the b3 itself is the id's ingredient, not shown).
	let named = |rows: &[Value]| -> Vec<Value> {
		rows
			.iter()
			.filter(|r| {
				r.get("to")
					.and_then(Value::as_str)
					.is_some_and(|t| t.contains("IMG-20190704"))
			})
			.cloned()
			.collect()
	};
	let rows = named(&proposal_rows(&l, &cookie));
	assert!(
		!rows.is_empty(),
		"the photo's content ({b3}) should carry a proposal; rows: {:?}",
		proposal_rows(&l, &cookie)
	);
	assert_eq!(
		row_ids(&rows).len(),
		1,
		"one content, one destination — ONE proposal, however many hosts hold it \
		 (lanli::proposals::proposal_id); got {rows:?}"
	);

	// And across sweeps, it never lands twice.
	wait_more_sweeps(&l, &cookie, 2);
	let again = named(&proposal_rows(&l, &cookie));
	assert_eq!(
		row_ids(&again).len(),
		1,
		"re-derivation must diff in, not append — the same proposal never lands twice; rows: {again:?}"
	);
}

/// docs/lanli.md, "Tier 2": "Budgeted: a per-sweep call cap in config."
/// A cap of zero is a cap: zero calls, and the deterministic librarian
/// still works. (The gap being hunted: does 0 read as "unset → default"?
/// That would spend 64 calls the household set to none.)
#[test]
fn a_budget_of_zero_means_zero_calls() {
	let box_ = Spawn::new("blind_filing", "budget_zero").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &ambiguous_corpus(2, 3));

	let stub = stub_upstream(good_label());
	let l = librarian(&box_, &[
		(
			"UPSTREAM_SMALL_URL",
			format!("http://127.0.0.1:{}", stub.port),
		),
		("TIER2_MODEL", "blind-model".into()),
		("TIER2_BUDGET", "0".into()),
		("SWEEP_SECS", "3".into()),
	]);
	wait_uniques(&l, &cookie, 6);
	wait_more_sweeps(&l, &cookie, 2);

	assert_eq!(
		stub.count(),
		0,
		"a budget of zero is zero model calls — the cap is the household's word \
		 (docs/lanli.md, Tier 2); the stub saw:\n{:?}\n{}",
		stub
			.snapshot()
			.iter()
			.map(|(p, _)| p.clone())
			.collect::<Vec<_>>(),
		llog(&l)
	);

	// …and the deterministic tiers still answer (the corollary).
	let counts = facet_counts(&l, &cookie);
	assert!(
		counts.values().any(|c| *c > 0),
		"with the model budgeted to nothing the deterministic facets still work: {counts:?}"
	);
}

/// docs/lanli.md, "The nudge door": "The nudge promotes the subtree to
/// the front of the judgment queue" — and the funnel: "anything a human
/// touches is judged next." Under a budget of 1 per sweep, the smallest
/// dir — nudged — must be judged before the bigger ones that 'largest
/// first' would otherwise pick.
#[test]
fn a_nudged_dir_jumps_tier2s_queue() {
	let box_ = Spawn::new("blind_filing", "nudge").start();
	let cookie = node::super_cookie(&box_);

	// Two big ambiguous dirs and one small one; largest-first would judge
	// the small one last.
	let mut corpus = Vec::new();
	for d in ["big-one", "big-two"] {
		for f in 0..12 {
			corpus.push(file(
				&format!("{d}/item{f:02}.dat"),
				&format!("{SENTINEL} {d} {f}"),
				TS_2021_03_02,
			));
		}
	}
	for f in 0..3 {
		corpus.push(file(
			&format!("tiny/thing{f}.dat"),
			format!("{SENTINEL} tiny {f}").as_str(),
			TS_2021_03_02,
		));
	}
	ingest(&box_, &cookie, "oldbox", &corpus);

	let stub = stub_upstream(good_label());
	// SWEEP_SECS long: the boot sweep runs, then only nudges move it.
	let l = librarian(&box_, &[
		(
			"UPSTREAM_SMALL_URL",
			format!("http://127.0.0.1:{}", stub.port),
		),
		("TIER2_MODEL", "blind-model".into()),
		("TIER2_BUDGET", "1".into()),
	]);
	wait_uniques(&l, &cookie, 27);
	wait_pass(&l, &cookie);
	std::thread::sleep(Duration::from_millis(1000));

	// The boot pass spent its 1 call on a big dir (largest first).
	let first: Vec<(String, String)> = stub.snapshot();
	assert_eq!(first.len(), 1, "budget 1 means one call in the boot pass");
	assert!(
		first[0].1.contains("big-"),
		"largest unjudged subtree first (docs/lanli.md, Tier 2): {}",
		&first[0].1[..first[0].1.len().min(400)]
	);

	// A human opens the tiny dir: it must be judged next, budget or not
	// the tie-breaker — the nudged path goes to the FRONT of the queue.
	ws_nudge(&l, &cookie, Some(j!({ "path": "hosts/oldbox/disk/tiny" })));
	let ok = node::until(WAIT, || stub.count() >= 2);
	assert!(
		ok,
		"a nudge brings the sweep (and its pass) sooner — the doc's door is fire-and-forget \
		 but not fire-and-nothing; the stub still saw {}\n{}",
		stub.count(),
		llog(&l)
	);
	let second = &stub.snapshot()[1];
	assert!(
		second.1.contains("tiny"),
		"the nudged subtree jumps tier 2's queue — judged next, ahead of the remaining big dir \
		 (docs/lanli.md, the nudge door): {}",
		&second.1[..second.1.len().min(400)]
	);
}

/// docs/lanli.md, "Facets": "lanli only serves views any app could
/// render." The edges: a facet key nothing matches answers an empty
/// view (never an error), and one content with a date AND a kind renders
/// as a leaf in BOTH facets — overlapping facets are views, not moves.
#[test]
fn facet_edges_overlap_and_emptiness_answer_honestly() {
	let box_ = Spawn::new("blind_filing", "facet_edges").start();
	let cookie = node::super_cookie(&box_);
	let body = format!("{SENTINEL} a dated photo");
	let b3 = blake3::hash(body.as_bytes()).to_hex().to_string();
	ingest(&box_, &cookie, "oldbox", &[file(
		"Photos/IMG-20190704-WA0001.jpg",
		&body,
		TS_2022_01_01,
	)]);

	let l = librarian(&box_, &[]);
	wait_uniques(&l, &cookie, 1);

	// Overlap: the same content is a leaf under by-date AND under by-kind.
	let in_date = facet_leaf_b3s(&l, &cookie, "date").contains(&b3);
	let in_kind = facet_leaf_b3s(&l, &cookie, "kind").contains(&b3);
	assert!(
		in_date && in_kind,
		"organization renders as directories without BEING directories — one content appears in \
		 every facet its facts earn (docs/lanli.md, Facets); in date: {in_date}, in kind: {in_kind}\n{}",
		llog(&l)
	);

	// Emptiness: a key nothing matches never fabricates leaves. (The doc
	// promises the view shape for keys that exist; a missing key may err —
	// ENOENT is honest — so the assertion is only "nothing made up".)
	let empty = ws_view_result(&l, &cookie, "facets/date/1999");
	if let Ok(view) = &empty {
		let files = view
			.get("files")
			.and_then(Value::as_array)
			.cloned()
			.unwrap_or_default();
		assert!(
			files.is_empty(),
			"a facet key nothing matches must not fabricate leaves: {view}"
		);
	}
}

/// docs/lanli.md, "Proposals": "Regenerability holds for the open set: it
/// is re-derived wholesale every pass; only the human's answers are
/// precious." The nasty edge: a row accepted but whose ops were NEVER run
/// — the content still sits only under hosts/, so the derivation keeps
/// re-deriving the same (content, destination). The human's answer must
/// hold anyway: the row must not re-open.
#[test]
fn an_accepted_but_unfiled_proposal_stays_answered() {
	let box_ = Spawn::new("blind_filing", "accept_unfiled").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &dated_corpus());

	let l = librarian(&box_, &[("SWEEP_SECS", "3".into())]);
	wait_uniques(&l, &cookie, 3);
	let ok = node::until(WAIT, || !proposal_rows(&l, &cookie).is_empty());
	assert!(ok, "date proposals should derive\n{}", llog(&l));
	let ids = row_ids(&proposal_rows(&l, &cookie));

	// Accept — and then run nothing. (A phone that accepted and died.)
	let ops = accept(&l, &cookie, j!({ "ids": ids }));
	assert!(!ops.is_empty(), "accept answers the ops");

	// Sweeps keep re-deriving over unchanged hosts/ facts.
	wait_more_sweeps(&l, &cookie, 2);
	let open = row_ids(&proposal_rows(&l, &cookie));
	for id in &ids {
		assert!(
			!open.contains(id),
			"an accepted row is a human's answer — precious, never re-opened by re-derivation, \
				 even while the ops are unrun (docs/lanli.md, Proposals); {id} re-opened: {open:?}\n{}",
			llog(&l)
		);
	}
}

/// docs/anchor.md, canon: "Only the row's own actor may undo it." The
/// undo is what makes accept safe (docs/lanli.md: "accept without undo is
/// a loaded gun") — so a DIFFERENT member undoing the acceptor's filing
/// must be refused, or provenance ("vreji shows the human moved it") lies.
#[test]
fn only_the_ops_own_actor_may_undo_them() {
	let box_ = Spawn::new("blind_filing", "undo_actor").start();
	let cookie = node::super_cookie(&box_);
	let b3s: BTreeSet<String> = ingest(&box_, &cookie, "oldbox", &dated_corpus())
		.into_iter()
		.collect();
	node::new_member(&box_, &cookie, "mary12", "mary12");
	let mary = node::login(&box_, "mary12", "mary12");

	let l = librarian(&box_, &[("SWEEP_SECS", "3".into())]);
	wait_uniques(&l, &cookie, 3);
	let ok = node::until(WAIT, || !proposal_rows(&l, &cookie).is_empty());
	assert!(ok, "date proposals should derive\n{}", llog(&l));
	let ids = row_ids(&proposal_rows(&l, &cookie));
	let ops = accept(&l, &cookie, j!({ "ids": ids }));
	let seqs = run_ops(&box_, &cookie, &ops);
	assert!(!seqs.is_empty(), "the filing journals seqs");

	// Mary tries to undo john's move.
	let (status, res) = node::request(
		box_.ports.media,
		"POST",
		"/tree/undo",
		Some(&j!({ "seqs": seqs }).to_string()),
		Some(&mary),
	);
	assert_ne!(
		status, 200,
		"only the row's own actor may undo it (docs/anchor.md, canon) — mary undid john's \
			 filing:\n{res}"
	);
	let placed = tree_b3s(&box_, &cookie);
	assert!(
		b3s.is_subset(&placed),
		"and nothing moved: the filed content still sits under tree/; there: {placed:?}"
	);
}

/// config/lanli's own words on tier 4: "No UPSTREAM_URL, no calls, ever"
/// (and lanli::pass restates it). A budget and a model name alone — the
/// half-configured household — must not unlock the expensive tier, and
/// tiers must not borrow each other's upstreams: nothing tier-4-shaped
/// (contents!) may reach the tier-2 url_small.
#[test]
fn tier4_without_its_url_never_calls() {
	let box_ = Spawn::new("blind_filing", "tier4_gate").start();
	let cookie = node::super_cookie(&box_);
	// Ambiguous dirs whose stub labels come back — plus the residue tier 4
	// would want: contents carry the sentinel.
	ingest(&box_, &cookie, "oldbox", &ambiguous_corpus(2, 3));

	let stub = stub_upstream(good_label());
	let l = librarian(&box_, &[
		(
			"UPSTREAM_SMALL_URL",
			format!("http://127.0.0.1:{}", stub.port),
		),
		("TIER2_MODEL", "blind-model".into()),
		("TIER2_BUDGET", "64".into()),
		// Tier 4 armed … except for its URL.
		("TIER4_MODEL", "household-big".into()),
		("TIER4_BUDGET", "8".into()),
		("SWEEP_SECS", "3".into()),
	]);
	wait_uniques(&l, &cookie, 6);
	let ok = node::until(WAIT, || stub.count() >= 2);
	assert!(
		ok,
		"tier 2 should judge both dirs (positive control)\n{}",
		llog(&l)
	);
	wait_more_sweeps(&l, &cookie, 2);

	let s = stats(&l, &cookie);
	let tier4_calls = find_key(&s, "tier4_calls").and_then(Value::as_u64);
	assert_eq!(
		tier4_calls,
		Some(0),
		"no UPSTREAM_URL means zero tier-4 calls, ever — whatever the budget says \
			 (config/lanli, lanli::pass); stats: {s}"
	);
	for (path, body) in stub.snapshot() {
		assert!(
			!body.contains(SENTINEL),
			"tier 4 (contents) must never ride tier 2's upstream; a request at {path} carried \
				 file contents:\n{body}"
		);
	}
}
