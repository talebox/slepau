//! Blind hunt: lanli's filing, cards and budgets (docs/lanli.md).
//!
//! Authored under the blind rule — from the doc's promises and the
//! harness API only. Cells assert what SHOULD happen; a red one is a
//! finding. Re-authored 2026-09-05 against the groups design (tiers are
//! gone: groups, evidence, one judgment, cards, memory, receipts); the
//! 2026-08-31 cells that encoded tiers live in git history.
//!
//! The cells, each one promise:
//!
//! | cell | promise |
//! |---|---|
//! | `by_kind_answers_with_no_model_and_the_dup_is_one_leaf` | docs/lanli.md corollary: "a lanli with no model configured is still useful"; "Facets": leaves are contents, not entries; no model means zero looks and zero judgments |
//! | `a_name_date_beats_mtime_in_by_date` | docs/lanli.md refusals: "Only a person's word, EXIF, or a name dates a thing" — never the mtime; an undated thing sits in no by-date at all ("Shelves": by-date is fed by EXIF, names, told) |
//! | `a_lost_savefile_rebuilds_identical_facets` | docs/lanli.md "Facets": "dropping the savefile and re-sweeping rebuilds identical facets" |
//! | `judgments_stop_exactly_at_the_budget` | docs/lanli.md "The shape": `JUDGE_BUDGET` per sweep — at the cap, never one past it, and the meter agrees with the wire |
//! | `a_second_identical_sweep_spends_zero_tokens` | docs/lanli.md "Judgment": cached under the input; seam 8's gate: "the same group asked twice spends zero tokens" |
//! | `the_model_sees_listings_never_contents_and_never_every_file` | docs/lanli.md "Judgment": the group's summary, sampled to `LISTING_CAP` (a knob, "The shape") — names, types, sizes, dates, evidence; never contents; groups are few where files are many |
//! | `a_dismissed_proposal_never_comes_back` | docs/lanli.md "Cards": dismiss "is remembered against the group's identity"; ends: "the same thing is never re-proposed" |
//! | `accepting_files_under_the_users_token_and_undo_is_remembered` | docs/lanli.md "Cards": accept runs the ops with the accepting person's token; undo through media's journal; an undone card is remembered |
//! | `answers_are_scoped_to_the_askers_token` | docs/lanli.md "The shape": every answer scoped at query time to what the asker's own token can read |
//! | `a_malformed_reply_is_a_refusal_never_a_label` | docs/lanli.md "The models": a call is read from the tool's arguments, never fished out of prose — a bad reply is a metered refusal, never a label, not re-asked every sweep |
//! | `the_same_content_at_two_hosts_is_one_proposal` | docs/lanli.md "Facets"/"Cards": leaves are contents, not entries — one content, one row, however many hosts hold it |
//! | `a_budget_of_zero_means_zero_calls` | docs/lanli.md "The shape": the cap is the household's word — zero must not read as unset, and zero leaves the box untouched, the awake probe included |
//! | `a_nudged_group_is_judged_first` | docs/lanli.md "The wire": the nudge "promotes a group to the front of every queue"; "Judgment": a nudge re-judges |
//! | `facet_edges_overlap_and_emptiness_answer_honestly` | docs/lanli.md "Facets": views any app could render — an empty key answers empty, one content renders in every facet its facts earn |
//! | `an_accepted_but_unfiled_proposal_stays_answered` | docs/lanli.md "Groups": answers "hang off the identity and survive re-derivation" — even while the ops are unrun |
//! | `only_the_ops_own_actor_may_undo_them` | docs/anchor.md canon: "Only the row's own actor may undo it" |
//! | `a_small_model_alone_never_judges` | config/lanli + docs/lanli.md "The models": "No UPSTREAM_URL, no judgments, ever — a small model alone never judges" |
//! | `dated_pictures_are_filed_by_the_librarian_and_one_undo_puts_them_back` | docs/lanli.md "Groups": dated members need no judgment (zero calls); seam 6's gate: dated photos land under the tree with no click, receipted, and one tap puts them back |
//! | `an_answer_with_no_date_closes_a_question` | docs/lanli.md "Cards": "An answer with no date still closes the card"; the note is told and rides into the next judgment; `when_guess` is never applied |
//! | `a_nudge_re_reads_the_group_as_it_stands_and_the_cache_prices_it` | docs/lanli.md "Judgment": "A nudge steps around the rule and re-reads the group as it stands; the cache is by input, so an unchanged group answers free" |
//! | `a_new_file_in_a_judged_directory_spends_nothing` | docs/lanli.md "Judgment": a standing judgment covers new members until membership grows by a fifth or ten files; seam 3's gate |
//! | `a_stampless_drop_a_minute_apart_is_two_groups` | docs/lanli.md "Groups": records that predate the stamp chain within `GROUP_GAP_SECS`; past the gap, a new group |
//!
//! Reconciled 2026-09-06 against the shelves design (docs/lanli.md,
//! 075f577e). `a_leave_near_a_machines_root_is_a_yes_no_card_that_covers_
//! nothing_until_yes` retired — the doc retires the root-leave guard
//! itself ("Judgment": "nothing files now, so nothing can unfile"); the
//! guard code stands until seam 2 and is gated in-crate.
//! `a_dismissed_card_is_not_re_asked_after_a_re_judgment` re-authored as
//! the nudge cell — the answers state machine dies with the card economy
//! ("Memory": "a dismissal loses its object"), answer texts fold into
//! told (pinned by `an_answer_with_no_date_closes_a_question`), and the
//! nudge promise survives verbatim. The stampless-chain cell stands as
//! written: "Groups" keeps both chain clauses word for word.
//!
//! The librarian process is the real `lanli::serve::build`, re-exec'd
//! from this very test binary (`lanli_server` below) with its whole
//! environment handed to the child — nothing here mutates the shared
//! process env (the one rule tests/it/main.rs adds). Models only ever
//! talk to [`stub_upstream`], a capturing fake — never a real endpoint.

use std::{
	collections::{BTreeMap, BTreeSet},
	io::{Read, Write},
	net::{TcpListener, TcpStream},
	path::PathBuf,
	process::{Child, Command, Stdio},
	sync::{Arc, Mutex},
	time::Duration,
};

use serde_json::{Value, json as j};

use crate::node::{self, Node, Spawn};

/// Planted in every corpus file's bytes. A judgment's input is "the
/// group's listing — never contents" (docs/lanli.md, Judgment), so this
/// string reaching the big box is a red cell. (The small box may read a
/// text's head — that is evidence, and its job.)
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
		"SMALL_MODEL",
		"LOOK_BUDGET",
		"JUDGE_MODEL",
		"JUDGE_BUDGET",
		"FILE",
		"GROUP_GAP_SECS",
		"SINGLE_GAP_SECS",
		"LISTING_CAP",
		"NEAR_DUP_BITS",
		"TRUST_RATE",
		"TRUST_MIN",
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

/// [`librarian`] on the hand path: `FILE=0` "keeps every card a person's
/// to accept" (config/lanli) — the librarian proposes, the person acts.
/// What the accept / dismiss / undone cells are about.
fn hand_librarian(box_: &Node, extra: &[(&str, String)]) -> Librarian {
	let mut pairs: Vec<(&str, String)> = vec![("FILE", "0".into())];
	pairs.extend(extra.iter().map(|(k, v)| (*k, v.clone())));
	librarian(box_, &pairs)
}

/// The big box (docs/lanli.md, "The models — two, by job"): judgments at
/// `UPSTREAM_URL`, `JUDGE_BUDGET` of them per sweep.
fn judging(stub: &Stub, budget: u32) -> Vec<(&'static str, String)> {
	vec![
		("UPSTREAM_URL", format!("http://127.0.0.1:{}", stub.port)),
		("JUDGE_MODEL", "blind-big".into()),
		("JUDGE_BUDGET", budget.to_string()),
	]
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

// ── the stub upstream — the only model any box may ever see ────────────

struct Stub {
	port: u16,
	/// Every request the "model" received: (path, body).
	calls: Arc<Mutex<Vec<(String, String)>>>,
}

impl Stub {
	fn count(&self) -> usize { self.calls.lock().unwrap().len() }

	fn snapshot(&self) -> Vec<(String, String)> { self.calls.lock().unwrap().clone() }

	/// Every judgment so far: the bodies of the `chat/completions`
	/// requests. A `GET /v1/models` is the librarian's patience probe
	/// (docs/lanli.md, "The models": a box is "probed before the next
	/// pass") — not a model call, never counted as one.
	fn chats(&self) -> Vec<String> {
		self
			.snapshot()
			.into_iter()
			.filter(|(p, _)| p.contains("chat/completions"))
			.map(|(_, b)| b)
			.collect()
	}

	/// How many judgments the box has been asked for.
	fn judged(&self) -> usize { self.chats().len() }

	/// The requests that are not patience probes: (path, body).
	fn calls(&self) -> Vec<(String, String)> {
		self
			.snapshot()
			.into_iter()
			.filter(|(p, _)| !p.contains("/models"))
			.collect()
	}
}

/// `judge_group`'s arguments (docs/lanli.md, "Judgment — one prompt, one
/// tool"): a sure `file` at a tree label.
fn file_judgment() -> &'static str {
	r#"{"what": "a pile the stub is sure about", "verdict": "file", "label": "blind/stub-label", "confidence": 0.9, "reason": "the stub is sure"}"#
}

/// `judge_group`: `ask`, with the one question and a guessed decade —
/// which prefills the card and is never applied.
fn ask_judgment() -> &'static str {
	r#"{"what": "a pile the stub cannot place", "verdict": "ask", "when_guess": "2010s", "question": {"text": "What are these, and when?", "answer": "date"}, "confidence": 0.4, "reason": "no date anywhere"}"#
}

/// The one tool a request names, if it names one.
fn tool_named(body: &str) -> Option<String> {
	let v: Value = serde_json::from_str(body).ok()?;
	v.get("tools")?
		.get(0)?
		.get("function")?
		.get("name")?
		.as_str()
		.map(str::to_string)
}

/// An OpenAI-compatible `/v1/chat/completions` fake: answers every POST
/// with `content` as the assistant message AND as the arguments of a call
/// to whatever tool the request named (docs/lanli.md, "The models": every
/// call is a tool call, read from the arguments; a box answering in
/// prose is read as content). Records every request.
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
					let tool = tool_named(&body).unwrap_or_else(|| "judge_group".into());
					log.lock().unwrap().push((path, body));
					let reply = j!({
						"choices": [{
							"index": 0,
							"message": {
								"role": "assistant",
								"content": content,
								"tool_calls": [{
									"id": "call_blind",
									"type": "function",
									"function": { "name": tool, "arguments": content }
								}]
							},
							"finish_reason": "tool_calls"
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

/// Blocks until the stub has seen no new request for two seconds — a
/// pass's dribble has landed — and answers how many judgments it holds.
/// Gives up at [`WAIT`].
fn settled(stub: &Stub) -> usize {
	let start = std::time::Instant::now();
	let mut last = stub.count();
	let mut quiet = std::time::Instant::now();
	loop {
		std::thread::sleep(Duration::from_millis(200));
		let now = stub.count();
		if now != last {
			last = now;
			quiet = std::time::Instant::now();
		}
		if quiet.elapsed() >= Duration::from_secs(2) || start.elapsed() >= WAIT {
			return stub.judged();
		}
	}
}

/// The first `n` chars of each body, for a failure message.
fn heads(bodies: &[String], n: usize) -> Vec<&str> {
	bodies.iter().map(|b| &b[..b.len().min(n)]).collect()
}

/// Which of `names` a judgment's listing carries.
fn named_in<'a>(body: &str, names: &[&'a str]) -> Vec<&'a str> {
	names.iter().copied().filter(|n| body.contains(n)).collect()
}

/// What every judgment so far was shown: the head of each request's last
/// message (the group's summary), for a failure message.
fn groups_judged(stub: &Stub) -> Vec<String> {
	stub
		.chats()
		.iter()
		.map(|b| {
			serde_json::from_str::<Value>(b)
				.ok()
				.and_then(|v| {
					v.get("messages")?
						.as_array()?
						.last()?
						.get("content")?
						.as_str()
						.map(|c| c[..c.len().min(500)].to_string())
				})
				.unwrap_or_else(|| b[..b.len().min(200)].to_string())
		})
		.collect()
}

// ── the corpus, through media's public doors ───────────────────────────

/// An 8×8 red JPEG, 287 bytes — a real picture for media to probe.
const JPEG_8X8: &[u8] = &[
	0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00,
	0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0xff, 0xdb, 0x00, 0x43, 0x00, 0x1b, 0x12, 0x14,
	0x17, 0x14, 0x11, 0x1b, 0x17, 0x16, 0x17, 0x1e, 0x1c, 0x1b, 0x20, 0x28, 0x42, 0x2b,
	0x28, 0x25, 0x25, 0x28, 0x51, 0x3a, 0x3d, 0x30, 0x42, 0x60, 0x55, 0x65, 0x64, 0x5f,
	0x55, 0x5d, 0x5b, 0x6a, 0x78, 0x99, 0x81, 0x6a, 0x71, 0x90, 0x73, 0x5b, 0x5d, 0x85,
	0xb5, 0x86, 0x90, 0x9e, 0xa3, 0xab, 0xad, 0xab, 0x67, 0x80, 0xbc, 0xc9, 0xba, 0xa6,
	0xc7, 0x99, 0xa8, 0xab, 0xa4, 0xff, 0xdb, 0x00, 0x43, 0x01, 0x1c, 0x1e, 0x1e, 0x28,
	0x23, 0x28, 0x4e, 0x2b, 0x2b, 0x4e, 0xa4, 0x6e, 0x5d, 0x6e, 0xa4, 0xa4, 0xa4, 0xa4,
	0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4,
	0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4,
	0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4, 0xa4,
	0xa4, 0xa4, 0xa4, 0xa4, 0xff, 0xc0, 0x00, 0x11, 0x08, 0x00, 0x08, 0x00, 0x08, 0x03,
	0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01, 0xff, 0xc4, 0x00, 0x15, 0x00,
	0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
	0x00, 0x00, 0x00, 0x04, 0xff, 0xc4, 0x00, 0x14, 0x10, 0x01, 0x00, 0x00, 0x00, 0x00,
	0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0xc4,
	0x00, 0x15, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
	0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x05, 0xff, 0xc4, 0x00, 0x14, 0x11, 0x01, 0x00,
	0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
	0x00, 0xff, 0xda, 0x00, 0x0c, 0x03, 0x01, 0x00, 0x02, 0x11, 0x03, 0x11, 0x00, 0x3f,
	0x00, 0x8c, 0x01, 0xd5, 0xdf, 0xff, 0xd9,
];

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

/// A real 8×8 JPEG — media states facts about bytes, and a picture is what
/// the receipt files — with `tail` after the end-of-image marker: decoders
/// ignore it, blake3 does not, so every picture is its own content and
/// still carries [`SENTINEL`].
fn picture(path: &str, tail: &str, mtime_secs: u64) -> F {
	let mut bytes = JPEG_8X8.to_vec();
	bytes.extend_from_slice(format!("{SENTINEL} {tail}").as_bytes());
	F {
		path: path.into(),
		bytes,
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

/// One file through the web's drop door — the body raw, the name in
/// `Content-Disposition` (`web/common/stores/media.ts`), stamped with
/// `X-Batch` when `batch` says so and STAMPLESS otherwise: the records
/// that "predate the stamp" (docs/lanli.md, Groups) are made exactly so.
/// Answers the content hash.
fn drop_one(
	box_: &Node,
	cookie: &str,
	name: &str,
	bytes: &[u8],
	batch: Option<&str>,
) -> String {
	let mut headers = vec![(
		"Content-Disposition".to_string(),
		format!("attachment; filename*=UTF-8''{name}"),
	)];
	if let Some(b) = batch {
		headers.push(("X-Batch".into(), b.into()));
	}
	for path in ["/media", "/media/media"] {
		let (status, res) = request_headed(
			box_.ports.media,
			"POST",
			path,
			"image/jpeg",
			&headers,
			bytes,
			cookie,
		);
		if status == 404 || status == 405 {
			continue;
		}
		assert!(
			(200..300).contains(&status),
			"dropping {name} at media's {path} (the web's post door):\n{res}"
		);
		return blake3::hash(bytes).to_hex().to_string();
	}
	panic!("no drop door answered at media's port for {name}");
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
	request_headed(port, method, path, content_type, &[], body, cookie)
}

/// [`request_raw`] plus extra headers (a drop's disposition and stamp).
fn request_headed(
	port: u16,
	method: &str,
	path: &str,
	content_type: &str,
	headers: &[(String, String)],
	body: &[u8],
	cookie: &str,
) -> (u16, String) {
	let mut stream = node::poll(WAIT, Duration::from_millis(100), || {
		TcpStream::connect(("127.0.0.1", port)).ok()
	})
	.unwrap_or_else(|| panic!("nothing answered on {port}"));
	stream.set_read_timeout(Some(WAIT)).ok();
	let extra: String = headers
		.iter()
		.map(|(k, v)| format!("{k}: {v}\r\n"))
		.collect();
	let head = format!(
		"{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
		 X-Real-IP: 127.0.0.1\r\nCookie: {cookie}\r\n{extra}\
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
/// existing shape (docs/lanli.md, "The wire — how lanli hears").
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

fn str_of(v: &Value, key: &str) -> String {
	v.get(key)
		.and_then(Value::as_str)
		.unwrap_or_default()
		.to_string()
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

/// The last pass's account (`status`'s `last_pass`), null until one ran.
fn last_pass(l: &Librarian, cookie: &str) -> Value {
	find_key(&stats(l, cookie), "last_pass")
		.cloned()
		.unwrap_or(Value::Null)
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

/// Waits until a pass has been accounted in /stats (its `judge_calls`
/// meter exists), answering the whole stats.
fn wait_pass(l: &Librarian, cookie: &str) -> Value {
	let ok = node::until(WAIT, || {
		find_key(&stats(l, cookie), "judge_calls").is_some()
	});
	assert!(
		ok,
		"waited {WAIT:?} for a pass to show in /stats (last_pass.judge_calls): {}\n— librarian said —\n{}",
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

// ── facet vocabulary ────────────────────────────────────────────────────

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

// ── cards (docs/lanli.md, "Cards — what a person sees") ────────────────

/// The asker's open cards, whatever the view's outer shape: every object
/// carrying a `group` (`batch` still works), the rows inside it left
/// where they are.
fn cards(l: &Librarian, cookie: &str) -> Vec<Value> {
	let (status, res) = lreq(l, "GET", "/proposals", None, cookie);
	assert_eq!(
		status,
		200,
		"the cards view should answer a logged-in asker:\n{res}\n— librarian said —\n{}",
		llog(l)
	);
	let mut out = Vec::new();
	fn collect(v: &Value, out: &mut Vec<Value>) {
		match v {
			Value::Object(m) => {
				if m.contains_key("group") || m.contains_key("batch") {
					out.push(v.clone());
					return;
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
	collect(&node::json(&res), &mut out);
	out
}

/// A card's group identity.
fn card_group(c: &Value) -> String {
	c.get("group")
		.or_else(|| c.get("batch"))
		.and_then(Value::as_str)
		.unwrap_or_default()
		.to_string()
}

/// A card's kind: `action | question | receipt`.
fn card_kind(c: &Value) -> String { str_of(c, "kind") }

/// The open card whose group names `needle`, if any.
fn card_for(l: &Librarian, cookie: &str, needle: &str) -> Option<Value> {
	cards(l, cookie)
		.into_iter()
		.find(|c| card_group(c).contains(needle))
}

/// A question card's answer hint: `answer.type` (or a bare string).
fn answer_type(card: &Value) -> String {
	find_key(card, "answer")
		.map(|a| {
			a.get("type")
				.and_then(Value::as_str)
				.or_else(|| a.as_str())
				.unwrap_or_default()
				.to_string()
		})
		.unwrap_or_default()
}

/// The asker's open proposals, as flat rows (objects carrying id + to),
/// wherever the view's grouping nests them — the hand path's vocabulary.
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

/// A card door that flips state (`dismiss`, `undone`, `undo`, or an
/// `accept` that answers a question): 2xx or a red cell.
fn flip(l: &Librarian, cookie: &str, door: &str, body: Value, why: &str) -> String {
	let (status, res) = lreq(
		l,
		"POST",
		&format!("/proposals/{door}"),
		Some(&body.to_string()),
		cookie,
	);
	assert!(
		(200..300).contains(&status),
		"{why} — {door} {body} answered {status}:\n{res}\n— librarian said —\n{}",
		llog(l)
	);
	res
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

/// Every content reachable under `tree/` right now, with the path it
/// sits at.
fn tree_paths(box_: &Node, cookie: &str) -> BTreeMap<String, String> {
	let mut out = BTreeMap::new();
	let Some(tree_id) = media_list(box_, cookie, "root")
		.iter()
		.find(|r| r.get("name").and_then(Value::as_str) == Some("tree"))
		.and_then(|r| r.get("id").and_then(Value::as_str).map(str::to_string))
	else {
		return out;
	};
	fn walk(
		box_: &Node,
		cookie: &str,
		id: &str,
		at: &str,
		depth: usize,
		out: &mut BTreeMap<String, String>,
	) {
		if depth == 0 {
			return;
		}
		for row in media_list(box_, cookie, id) {
			let path = format!("{at}/{}", str_of(&row, "name"));
			match row.get("blake3").and_then(Value::as_str) {
				Some(b3) => {
					out.insert(b3.to_string(), path);
				},
				None => {
					if let Some(id) = row.get("id").and_then(Value::as_str) {
						walk(box_, cookie, id, &path, depth - 1, out);
					}
				},
			}
		}
	}
	walk(box_, cookie, &tree_id, "tree", 6, &mut out);
	out
}

/// Every content hash reachable under `tree/` right now.
fn tree_b3s(box_: &Node, cookie: &str) -> BTreeSet<String> {
	tree_paths(box_, cookie).into_keys().collect()
}

// ── corpora ─────────────────────────────────────────────────────────────

/// `dirs` × `files` of rule-proof names (no dates, no camera/screenshot/
/// download shapes) — what a judgment exists for. Content carries
/// [`SENTINEL`].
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

/// Three name-dated photos (text bytes) — the name dates them, which is
/// what derives the deterministic `dates` card with no model configured.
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

/// Three name-dated PICTURES (real JPEG bytes): `taken` stands on the
/// name, so the librarian files them by date with no model in the loop
/// (docs/lanli.md, "Dated members need no judgment").
fn dated_pictures() -> Vec<F> {
	(1..=3)
		.map(|i| {
			picture(
				&format!("Photos/IMG-2019070{i}-WA000{i}.jpg"),
				&format!("picture {i}"),
				TS_2022_01_01,
			)
		})
		.collect()
}

// ═════════════════════════════════════════ the cells ════════════════════

/// docs/lanli.md, the corollary: "a lanli with no model configured is
/// still useful … `by-date/` and `by-kind/` work on a box that never
/// loaded a model" — and "Facets": "Leaves are contents, not entries (one
/// photo on three laptops is one row)". No model means no looks and no
/// judgments, and the deterministic sweep fetches zero bytes of content.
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

	// Facts come from views, never bytes.
	let s = stats(&l, &cookie);
	let sweep_bytes = find_key(&s, "last_sweep")
		.and_then(|v| v.get("blob_bytes"))
		.and_then(Value::as_u64);
	assert_eq!(
		sweep_bytes,
		Some(0),
		"the deterministic sweep has no fetch path for content (lanli never holds a byte); stats: {s}"
	);
	let pass = last_pass(&l, &cookie);
	if !pass.is_null() {
		for meter in ["judge_calls", "look_calls"] {
			assert_eq!(
				pass.get(meter).and_then(Value::as_u64),
				Some(0),
				"no model configured means zero model calls, ever ({meter}); pass: {pass}"
			);
		}
	}
}

/// docs/lanli.md, refusals: "Only a person's word, EXIF, or a name dates
/// a thing." A file named for 2019 with a 2022 mtime belongs to 2019 in
/// by-date, and 2022 must not exist as a facet dir. And a file with no
/// date of any kind sits in no by-date at all — "Shelves": by-date is
/// fed by EXIF, names and told words, never a clock a copy reset.
#[test]
fn a_name_date_beats_mtime_in_by_date() {
	let box_ = Spawn::new("blind_filing", "name_date").start();
	let cookie = node::super_cookie(&box_);
	let body = format!("{SENTINEL} a whatsapp photo");
	let b3 = blake3::hash(body.as_bytes()).to_hex().to_string();
	let undated = format!("{SENTINEL} a corpus file with no date anywhere");
	let undated_b3 = blake3::hash(undated.as_bytes()).to_hex().to_string();
	ingest(&box_, &cookie, "oldbox", &[
		file("Photos/IMG-20190704-WA0001.jpg", &body, TS_2022_01_01),
		file("Documents/corpus.dat", &undated, TS_2021_03_02),
	]);

	let l = librarian(&box_, &[]);
	wait_uniques(&l, &cookie, 2);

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
		"a name carrying 2019-07-04 dates the file 2019 (a name dates a thing, docs/lanli.md); by-date years: {years:?}\n{}",
		llog(&l)
	);
	assert!(
		!years.contains(&"2022".to_string()),
		"an mtime never dates a thing — it must not win over a name date; by-date years: {years:?}"
	);
	assert!(
		!years.contains(&"2021".to_string()),
		"a file with no EXIF and no name date is undated — its mtime year must not exist as a \
		 facet dir; by-date years: {years:?}"
	);
	let date_leaves = facet_leaf_b3s(&l, &cookie, "date");
	assert!(
		!date_leaves.contains(&undated_b3),
		"an undated thing sits in no by-date at all (docs/lanli.md, refusals; it stays findable \
		 by kind and search); date leaves: {date_leaves:?}"
	);
	assert!(
		facet_leaf_b3s(&l, &cookie, "kind").contains(&undated_b3),
		"… and 'never hides': the undated file still renders under by-kind"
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

/// docs/lanli.md, "Facets": "Regenerable and proven so: dropping the
/// savefile and re-sweeping rebuilds identical facets."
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
		"dropping the savefile and re-sweeping must rebuild IDENTICAL facets (docs/lanli.md, Facets)\n— librarian said —\n{}",
		llog(&l)
	);
}

/// docs/lanli.md, "The shape": `JUDGE_BUDGET` — judgments per sweep,
/// "the budget `status` shows" (config/lanli). Four ambiguous dirs and
/// their parents want more judgments than a budget of two allows, so
/// every pass stops AT the wall — never one past it — some pass spends
/// exactly its two, and the wire never carries more judgments than there
/// are groups.
#[test]
fn judgments_stop_exactly_at_the_budget() {
	let box_ = Spawn::new("blind_filing", "budget").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &ambiguous_corpus(4, 3));

	let stub = stub_upstream(file_judgment());
	let mut env = judging(&stub, 2);
	env.push(("SWEEP_SECS", "3".into()));
	let l = librarian(&box_, &env);
	wait_uniques(&l, &cookie, 12);
	wait_pass(&l, &cookie);

	// Watch the meter through several passes.
	let mut passes: Vec<(u64, u64, u64)> = Vec::new(); // (when, calls, hits)
	let deadline = std::time::Instant::now() + Duration::from_secs(10);
	while std::time::Instant::now() < deadline {
		let pass = last_pass(&l, &cookie);
		let row = (
			pass.get("when").and_then(Value::as_u64).unwrap_or(0),
			pass
				.get("judge_calls")
				.and_then(Value::as_u64)
				.unwrap_or(99),
			pass.get("judge_hits").and_then(Value::as_u64).unwrap_or(0),
		);
		assert_eq!(
			pass.get("judge_budget").and_then(Value::as_u64),
			Some(2),
			"the pass accounts the budget it ran under: {pass}"
		);
		if !passes.contains(&row) {
			passes.push(row);
		}
		std::thread::sleep(Duration::from_millis(50));
	}
	let over: Vec<_> = passes.iter().filter(|(_, c, _)| *c > 2).collect();
	assert!(
		over.is_empty(),
		"a pass spent past its budget of 2 — the cap is a wall (docs/lanli.md, JUDGE_BUDGET); \
		 passes (when, calls, hits): {passes:?}\n{}",
		llog(&l)
	);
	assert!(
		passes.iter().any(|(_, c, _)| *c == 2),
		"with more groups than budget, some pass spends exactly its 2 — not fewer; \
		 passes (when, calls, hits): {passes:?}\n{}",
		llog(&l)
	);

	// The wire: one request per group, never more — four dirs, their two
	// parents at most.
	let judged = settled(&stub);
	assert!(
		(4..=6).contains(&judged),
		"one request per group (docs/lanli.md, Judgment): four dirs and at most two parents; \
		 the stub saw {judged} judgments:\n{:?}",
		groups_judged(&stub)
	);

	// Only the big box is configured: every call is a judgment — the one
	// tool, `judge_group`, over chat completions.
	for (path, body) in stub.calls() {
		assert!(
			path.contains("chat/completions") && body.contains("judge_group"),
			"with only UPSTREAM_URL configured, every model call is a judge_group call; \
			 saw {path}:\n{}",
			&body[..body.len().min(400)]
		);
	}
}

/// docs/lanli.md, "Judgment": "cached under blake3(JUDGE_VERSION ‖
/// canonical input)" and "a new file alone does not [re-judge]"; seam 8's
/// gate: "the same group asked twice spends zero tokens". Identical
/// sweeps over an unchanged library spend nothing.
#[test]
fn a_second_identical_sweep_spends_zero_tokens() {
	let box_ = Spawn::new("blind_filing", "cache").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &ambiguous_corpus(3, 3));

	let stub = stub_upstream(file_judgment());
	let mut env = judging(&stub, 64);
	env.push(("SWEEP_SECS", "3".into()));
	let l = librarian(&box_, &env);
	wait_uniques(&l, &cookie, 9);

	// The first pass judges the three dirs (and whatever parents nest them).
	let ok = node::until(WAIT, || stub.judged() >= 3);
	assert!(
		ok,
		"three ambiguous dirs under a roomy budget should be judged; the stub saw {}:\n{}",
		stub.judged(),
		llog(&l)
	);
	let spent = settled(&stub);

	// Two more sweeps over identical content: zero tokens.
	wait_more_sweeps(&l, &cookie, 2);
	assert_eq!(
		stub.judged(),
		spent,
		"a second identical sweep spends ZERO tokens (docs/lanli.md, seam 8's gate); judged since:\n{:?}\n{}",
		heads(&stub.chats()[spent..], 400),
		llog(&l)
	);
}

/// docs/lanli.md, "Judgment": the input is "the group's summary, canonical
/// text, sampled deterministically to `LISTING_CAP`" — names, types,
/// sizes, dates, evidence; never contents. And "groups are few where files
/// are many": 240 files in four dirs is a handful of calls, never 240.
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

	let stub = stub_upstream(file_judgment());
	let mut env = judging(&stub, 64);
	// Below the default: the cap is a knob, the household's word
	env.push(("LISTING_CAP", "150".into()));
	let l = librarian(&box_, &env);
	wait_uniques(&l, &cookie, 240);
	wait_pass(&l, &cookie);
	settled(&stub);

	let calls = stub.calls();
	assert!(
		!calls.is_empty(),
		"four ambiguous dirs and a configured big box means at least one judgment\n{}",
		llog(&l)
	);
	assert!(
		calls.len() <= 6,
		"240 files in 4 dirs (plus the two parents that nest them) is a handful of judgments — \
		 groups are few where files are many (docs/lanli.md); the stub saw {}",
		calls.len()
	);

	for (path, body) in &calls {
		assert!(
			!body.contains(SENTINEL),
			"file CONTENTS reached the big box — a judgment's input is the listing, never contents \
			 (docs/lanli.md, Judgment); request at {path}:\n{body}"
		);
		assert!(
			path.contains("chat/completions") && body.contains("judge_group"),
			"with only UPSTREAM_URL configured, every model call is a judge_group call; saw {path}"
		);
	}

	// The 210-file dir's own listing (the one naming its members).
	let big = calls
		.iter()
		.find(|(_, b)| b.contains("f000.bin"))
		.map(|(_, b)| b.clone())
		.unwrap_or_else(|| {
			panic!(
				"the 210-file dir is a group and must be judged under a budget of 64; bodies:\n{:?}",
				calls
					.iter()
					.map(|(_, b)| &b[..b.len().min(300)])
					.collect::<Vec<_>>()
			)
		});
	assert!(
		big.contains("f005.bin"),
		"the listing samples deterministically — f005.bin belongs in it:\n{big}"
	);
	assert!(
		big.contains("f149.bin"),
		"the sample runs to the cap — the 150th name is still in:\n{big}"
	);
	assert!(
		!big.contains("f150.bin"),
		"the listing is capped at LISTING_CAP (150, set here — the knob is the household's \
		 word): entry 151 must not be in the prompt:\n{big}"
	);
}

/// docs/lanli.md, "Cards": "dismiss flips state and is remembered against
/// the group's identity"; the door: "the same thing is never re-proposed".
/// On the hand path (`FILE=0`) the deterministic `dates` card is a
/// person's to dismiss — and sweeps must not bring it back.
#[test]
fn a_dismissed_proposal_never_comes_back() {
	let box_ = Spawn::new("blind_filing", "dismiss").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &dated_corpus());

	let l = hand_librarian(&box_, &[("SWEEP_SECS", "3".into())]);
	wait_uniques(&l, &cookie, 3);

	// The deterministic date card derives with no model configured.
	let ok = node::until(WAIT, || !cards(&l, &cookie).is_empty());
	assert!(
		ok,
		"name-dated photos should derive a date card with zero model calls \
		 (docs/lanli.md: by-date never needed a model; FILE=0 keeps it a card)\n{}",
		llog(&l)
	);
	let card = cards(&l, &cookie).remove(0);
	let group = card_group(&card);
	assert!(
		card_kind(&card) != "receipt",
		"with FILE=0 nothing is filed by the librarian — every card is a person's to accept: {card}"
	);

	// The human says no to the whole idea.
	flip(
		&l,
		&cookie,
		"dismiss",
		j!({ "group": group }),
		"a card's dismiss covers every open row of it",
	);
	assert!(
		cards(&l, &cookie).is_empty(),
		"a dismissal is a state flip — the open set empties now: {:?}",
		cards(&l, &cookie)
	);

	// Sweeps keep coming; the answer must be remembered.
	wait_more_sweeps(&l, &cookie, 2);
	let back = cards(&l, &cookie);
	assert!(
		back.is_empty(),
		"re-proposing what a human said no to is a bug, not persistence (docs/lanli.md); \
		 came back: {back:?}\n{}",
		llog(&l)
	);
}

/// docs/lanli.md, "Cards": "Accept runs the ops with the accepting
/// person's token (the client acts, provenance stays honest)"; "Undo is
/// the history window" — media's journal puts them back; and an undone
/// card is remembered: never re-proposed. The hand path, `FILE=0`.
#[test]
fn accepting_files_under_the_users_token_and_undo_is_remembered() {
	let box_ = Spawn::new("blind_filing", "accept_undo").start();
	let cookie = node::super_cookie(&box_);
	let b3s: BTreeSet<String> = ingest(&box_, &cookie, "oldbox", &dated_corpus())
		.into_iter()
		.collect();

	let l = hand_librarian(&box_, &[("SWEEP_SECS", "3".into())]);
	wait_uniques(&l, &cookie, 3);
	let ok = node::until(WAIT, || !proposal_rows(&l, &cookie).is_empty());
	assert!(
		ok,
		"the date card's rows should derive; cards: {:?}\n{}",
		cards(&l, &cookie),
		llog(&l)
	);
	let rows = proposal_rows(&l, &cookie);
	let ids = row_ids(&rows);
	for row in &rows {
		let to = row.get("to").and_then(Value::as_str).unwrap_or("");
		assert!(
			!to.starts_with("hosts"),
			"hosts/ is never a write target — a row's `to` is a tree/ path: {row}"
		);
	}
	let group = cards(&l, &cookie)
		.first()
		.map(card_group)
		.unwrap_or_else(|| "dates".into());

	// Accept answers the ops; the tail is answered by ids, the sure rows
	// by their card — ask by ids first, fall back to the group.
	let mut ops = accept(&l, &cookie, j!({ "ids": ids }));
	if ops.is_empty() {
		ops = accept(&l, &cookie, j!({ "group": group }));
	}
	assert!(
		!ops.is_empty(),
		"accept flips the rows and ANSWERS THE OPS (docs/lanli.md, Cards); got none\n{}",
		llog(&l)
	);

	// The librarian moved nothing: on the hand path the client acts.
	assert!(
		tree_b3s(&box_, &cookie).is_empty(),
		"accepting alone must move NOTHING with FILE=0 — the client acts, not lanli \
		 (docs/lanli.md, Cards)"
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
		"the accepted ops file the content under tree/; placed: {placed:?}, wanted: {b3s:?}"
	);

	// Content now named under tree/ is never proposed again.
	wait_more_sweeps(&l, &cookie, 2);
	let open = row_ids(&proposal_rows(&l, &cookie));
	for id in &ids {
		assert!(
			!open.contains(id),
			"an accepted-and-filed row must not re-open ({id}); open: {open:?}"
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
	flip(
		&l,
		&cookie,
		"undone",
		j!({ "ids": ids, "group": group }),
		"the undone door flips the rows so the librarian remembers",
	);
	wait_more_sweeps(&l, &cookie, 2);
	let open = row_ids(&proposal_rows(&l, &cookie));
	for id in &ids {
		assert!(
			!open.contains(id),
			"an undone card is never re-proposed (docs/lanli.md, Cards: undo marks the card undone, \
			 which the next judgment sees); {id} re-opened: {open:?}\n{}",
			llog(&l)
		);
	}
	assert!(
		cards(&l, &cookie).is_empty(),
		"and no card for them stands open after the undo: {:?}",
		cards(&l, &cookie)
	);
}

/// docs/lanli.md, "The shape", the scoping invariant: "the index is built
/// with the read-everything account; every answer is scoped at query time
/// to what the asker's own token can read."
#[test]
fn answers_are_scoped_to_the_askers_token() {
	let box_ = Spawn::new("blind_filing", "scoping").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &dated_corpus());
	node::new_member(&box_, &cookie, "mary12", "mary12");
	let mary = node::login(&box_, "mary12", "mary12");

	let l = hand_librarian(&box_, &[("SWEEP_SECS", "3".into())]);
	wait_uniques(&l, &cookie, 3);
	let ok = node::until(WAIT, || !cards(&l, &cookie).is_empty());
	assert!(
		ok,
		"john's date card should derive (positive control)\n{}",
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
	let mary_cards = cards(&l, &mary);
	assert!(
		mary_cards.is_empty(),
		"every card is scoped to what the asker owns (docs/lanli.md); mary sees: {mary_cards:?}"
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
		 'anything less is a side channel wearing a search box'; \
		 john's 2019 to mary: {johns_year:?}, nobody's 1999 to mary: {nobodys_year:?}"
	);
}

/// docs/lanli.md, "The models": every call is "read from the arguments —
/// never fished out of prose". A box that answers prose is a NAMED,
/// metered refusal (`judge_refusals`), never a made-up label, and a bad
/// reply is not re-asked every sweep.
#[test]
fn a_malformed_reply_is_a_refusal_never_a_label() {
	let box_ = Spawn::new("blind_filing", "refusal").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &ambiguous_corpus(2, 3));

	let stub = stub_upstream("I really cannot say, sorry.");
	let mut env = judging(&stub, 64);
	env.push(("SWEEP_SECS", "3".into()));
	let l = librarian(&box_, &env);
	wait_uniques(&l, &cookie, 6);

	let ok = node::until(WAIT, || stub.judged() >= 2);
	assert!(
		ok,
		"two ambiguous dirs should each be asked once; judged {}\n{}",
		stub.judged(),
		llog(&l)
	);

	// The refusal is visible in the meter.
	let ok = node::until(WAIT, || {
		find_key(&stats(&l, &cookie), "judge_refusals").and_then(Value::as_u64) >= Some(1)
	});
	assert!(
		ok,
		"refusals are metered and visible in status (last_pass.judge_refusals); stats: {}\n{}",
		stats(&l, &cookie),
		llog(&l)
	);

	// Cached: sweeps keep coming, the same bad question is not re-asked.
	let asked = settled(&stub);
	wait_more_sweeps(&l, &cookie, 2);
	assert_eq!(
		stub.judged(),
		asked,
		"a refusal stays cached — one bad reply must not be re-asked every sweep; asked again:\n{:?}\n{}",
		heads(&stub.chats()[asked.min(stub.judged())..], 300),
		llog(&l)
	);

	// Never a made-up label: the model's prose appears in no facet and on
	// no card.
	let snapshot = facet_snapshot(&l, &cookie).to_string();
	assert!(
		!snapshot.to_ascii_lowercase().contains("cannot"),
		"a malformed reply must never become a label; facets: {snapshot}"
	);
	let open = cards(&l, &cookie);
	assert!(
		!open.iter().any(|c| c.to_string().contains("cannot say")),
		"a malformed reply must never become a card; cards: {open:?}"
	);
}

/// docs/lanli.md, "Facets": "Leaves are contents, not entries (one photo
/// on three laptops is one row)" — and the same for cards: the same
/// photo on two old laptops (different paths, same bytes, same name-date)
/// is ONE row in the date card, never two, and re-derivation diffs in
/// rather than appending. The hand path, so the card stands.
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

	let l = hand_librarian(&box_, &[("SWEEP_SECS", "3".into())]);
	wait_uniques(&l, &cookie, 1);
	let ok = node::until(WAIT, || !proposal_rows(&l, &cookie).is_empty());
	assert!(
		ok,
		"a date card should derive; cards: {:?}\n{}",
		cards(&l, &cookie),
		llog(&l)
	);

	// The rows carry id/from/to — the photo is the one whose `to` wears
	// its filename.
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
		"the photo's content ({b3}) should carry a row; rows: {:?}",
		proposal_rows(&l, &cookie)
	);
	assert_eq!(
		row_ids(&rows).len(),
		1,
		"one content, one destination — ONE row, however many hosts hold it; got {rows:?}"
	);

	// And across sweeps, it never lands twice.
	wait_more_sweeps(&l, &cookie, 2);
	let again = named(&proposal_rows(&l, &cookie));
	assert_eq!(
		row_ids(&again).len(),
		1,
		"re-derivation must diff in, not append — the same row never lands twice; rows: {again:?}"
	);
}

/// docs/lanli.md, "The shape": `JUDGE_BUDGET` is the household's word. A
/// cap of zero is a cap: zero calls, and the deterministic librarian
/// still works. (The gap being hunted: does 0 read as "unset → default"?
/// That would spend the default 8 calls the household set to none.) And
/// "the household's word whole": zero touches the box not at all — not
/// even to ask whether it's awake.
#[test]
fn a_budget_of_zero_means_zero_calls() {
	let box_ = Spawn::new("blind_filing", "budget_zero").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &ambiguous_corpus(2, 3));

	let stub = stub_upstream(file_judgment());
	let mut env = judging(&stub, 0);
	env.push(("SWEEP_SECS", "3".into()));
	let l = librarian(&box_, &env);
	wait_uniques(&l, &cookie, 6);
	wait_more_sweeps(&l, &cookie, 2);

	assert_eq!(
		stub.judged(),
		0,
		"a budget of zero is zero judgment calls — the cap is the household's word \
		 (docs/lanli.md); the stub saw:\n{:?}\n{}",
		stub
			.calls()
			.iter()
			.map(|(p, _)| p.clone())
			.collect::<Vec<_>>(),
		llog(&l)
	);
	assert_eq!(
		stub.count(),
		0,
		"zero leaves the box untouched entirely — the awake probe included (docs/lanli.md, The \
		 shape); the stub saw:\n{:?}\n{}",
		stub
			.snapshot()
			.iter()
			.map(|(p, _)| p.clone())
			.collect::<Vec<_>>(),
		llog(&l)
	);

	// …and the deterministic librarian still answers (the corollary).
	let counts = facet_counts(&l, &cookie);
	assert!(
		counts.values().any(|c| *c > 0),
		"with the model budgeted to nothing the deterministic facets still work: {counts:?}"
	);
}

/// docs/lanli.md, "The wire": the nudge "promotes a group to the front of
/// every queue … anything a person touches"; "Judgment": a nudge is one
/// of the four things that re-judge. Under a budget of 1 per pass and
/// more big dirs than the boot's passes can judge, the tiny dir a person
/// opened must be judged next — ahead of the big dirs and parents any
/// other order would pick.
#[test]
fn a_nudged_group_is_judged_first() {
	let box_ = Spawn::new("blind_filing", "nudge").start();
	let cookie = node::super_cookie(&box_);

	// Six big ambiguous dirs and one small one.
	let mut corpus = Vec::new();
	for d in [
		"big-one",
		"big-two",
		"big-three",
		"big-four",
		"big-five",
		"big-six",
	] {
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

	let stub = stub_upstream(file_judgment());
	// SWEEP_SECS long: the boot passes run, then only nudges move it.
	let l = librarian(&box_, &judging(&stub, 1));
	wait_uniques(&l, &cookie, 75);
	wait_pass(&l, &cookie);
	let before = settled(&stub);

	// tiny's OWN judgment: its members named, the big dirs' not.
	let tiny_own = |b: &str| b.contains("thing0") && !b.contains("item00");

	// Nobody touched tiny: the boot's passes spent their 1 each elsewhere.
	assert!(
		before >= 1 && before < 8,
		"budget 1 per pass and a handful of boot passes: a few judgments, not all eight groups; \
		 saw {before}:\n{:?}",
		groups_judged(&stub)
	);
	assert!(
		!stub.chats().iter().any(|b| tiny_own(b)),
		"nobody touched tiny — it is not judged before the big dirs and their parents: {:?}",
		groups_judged(&stub)
	);

	// A human opens the tiny dir: it must be judged next — the nudged
	// group goes to the FRONT of the queue. One pass may already be in
	// flight when the nudge lands (the wire dribbles pings; a pass takes
	// the nudge queue as it starts), so at most ONE judgment may slip in
	// ahead — a harness reality like the boot's two passes, not a promise.
	ws_nudge(&l, &cookie, Some(j!({ "path": "hosts/oldbox/disk/tiny" })));
	let ok = node::until(WAIT, || {
		stub.chats().iter().skip(before).any(|b| tiny_own(b))
	});
	assert!(
		ok,
		"a nudge brings a pass and the nudged group is judged — the door is fire-and-forget \
		 but not fire-and-nothing (docs/lanli.md, the nudge re-judges); judged: {:?}\n{}",
		groups_judged(&stub),
		llog(&l)
	);
	let since: Vec<String> = stub.chats().into_iter().skip(before).collect();
	let place = since.iter().position(|b| tiny_own(b)).unwrap();
	assert!(
		place <= 1,
		"the nudged group jumps the queue — judged next, ahead of the rest \
		 (docs/lanli.md, the nudge door; one in-flight pass of slack); judged since the nudge: {:?}",
		heads(&since, 400)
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

/// docs/lanli.md, "Groups": "Answers, dismissals and receipts hang off
/// the identity and survive re-derivation." The nasty edge: a card
/// accepted but whose ops were NEVER run — the content still sits only
/// under hosts/, so the derivation keeps re-deriving the same (content,
/// destination). The human's answer must hold anyway: no re-open.
#[test]
fn an_accepted_but_unfiled_proposal_stays_answered() {
	let box_ = Spawn::new("blind_filing", "accept_unfiled").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &dated_corpus());

	let l = hand_librarian(&box_, &[("SWEEP_SECS", "3".into())]);
	wait_uniques(&l, &cookie, 3);
	let ok = node::until(WAIT, || !proposal_rows(&l, &cookie).is_empty());
	assert!(
		ok,
		"the date card's rows should derive; cards: {:?}\n{}",
		cards(&l, &cookie),
		llog(&l)
	);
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
				 even while the ops are unrun (docs/lanli.md, Groups); {id} re-opened: {open:?}\n{}",
			llog(&l)
		);
	}
}

/// docs/anchor.md, canon: "Only the row's own actor may undo it." The
/// undo is what makes accept safe — so a DIFFERENT member undoing the
/// acceptor's filing must be refused, or provenance lies.
#[test]
fn only_the_ops_own_actor_may_undo_them() {
	let box_ = Spawn::new("blind_filing", "undo_actor").start();
	let cookie = node::super_cookie(&box_);
	let b3s: BTreeSet<String> = ingest(&box_, &cookie, "oldbox", &dated_corpus())
		.into_iter()
		.collect();
	node::new_member(&box_, &cookie, "mary12", "mary12");
	let mary = node::login(&box_, "mary12", "mary12");

	let l = hand_librarian(&box_, &[("SWEEP_SECS", "3".into())]);
	wait_uniques(&l, &cookie, 3);
	let ok = node::until(WAIT, || !proposal_rows(&l, &cookie).is_empty());
	assert!(
		ok,
		"the date card's rows should derive; cards: {:?}\n{}",
		cards(&l, &cookie),
		llog(&l)
	);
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

/// config/lanli's own words: "No UPSTREAM_URL, no judgments, ever — a
/// small model alone never judges" (docs/lanli.md, "The models": looks and
/// reads are the small box's only job; judgments are the big box's). A
/// judge model, a budget and a small box — the half-configured
/// household — must produce zero judgments, and nothing judgment-shaped
/// may ride the small box's url. (Replaces the tiered "tier 4 without its
/// URL never calls": the design changed, the promise moved here.)
#[test]
fn a_small_model_alone_never_judges() {
	let box_ = Spawn::new("blind_filing", "small_only").start();
	let cookie = node::super_cookie(&box_);
	let mut corpus = ambiguous_corpus(2, 3);
	corpus.push(file(
		"Documents/notes.txt",
		&format!("{SENTINEL} plain notes"),
		TS_2021_03_02,
	));
	ingest(&box_, &cookie, "oldbox", &corpus);

	let stub = stub_upstream(file_judgment());
	let l = librarian(&box_, &[
		(
			"UPSTREAM_SMALL_URL",
			format!("http://127.0.0.1:{}", stub.port),
		),
		("SMALL_MODEL", "blind-small".into()),
		// Judgment armed … except for its URL.
		("JUDGE_MODEL", "household-big".into()),
		("JUDGE_BUDGET", "8".into()),
		("SWEEP_SECS", "3".into()),
	]);
	wait_uniques(&l, &cookie, 7);
	wait_pass(&l, &cookie);
	wait_more_sweeps(&l, &cookie, 2);

	let pass = last_pass(&l, &cookie);
	assert_eq!(
		pass.get("judge_calls").and_then(Value::as_u64),
		Some(0),
		"no UPSTREAM_URL means zero judgments, ever — whatever the budget says \
		 (config/lanli, docs/lanli.md); pass: {pass}"
	);
	for (path, body) in stub.snapshot() {
		assert!(
			!body.contains("judge_group"),
			"a judgment must never ride the small box's url; a request at {path} carried the \
			 judge_group tool:\n{}",
			&body[..body.len().min(600)]
		);
	}
}

/// docs/lanli.md, "Groups": "Dated members need no judgment … A drop of
/// 500 phone photos with EXIF costs zero calls"; refusals: the librarian
/// "may do what is deterministic and undoable — file dated photos by
/// their date — and tell you, with undo one tap away"; seam 6's gate:
/// dated photos "land under by-date/ in the tree with no click, and one
/// tap puts them back". And an undone card is remembered: they never
/// return.
#[test]
fn dated_pictures_are_filed_by_the_librarian_and_one_undo_puts_them_back() {
	let box_ = Spawn::new("blind_filing", "receipt").start();
	let cookie = node::super_cookie(&box_);

	// One stamped drop of three name-dated pictures — the web's door.
	let pictures = dated_pictures();
	let b3s: BTreeSet<String> = pictures
		.iter()
		.map(|p| {
			let name = p.path.rsplit('/').next().unwrap();
			drop_one(&box_, &cookie, name, &p.bytes, Some("drop_blind_dated"))
		})
		.collect();

	let stub = stub_upstream(file_judgment());
	let mut env = judging(&stub, 8);
	env.push(("SWEEP_SECS", "3".into()));
	// FILE at its default: the librarian files.
	let l = librarian(&box_, &env);
	wait_uniques(&l, &cookie, 3);

	// Filed with no click, by the day they were taken.
	let ok = node::until(WAIT, || b3s.is_subset(&tree_b3s(&box_, &cookie)));
	assert!(
		ok,
		"dated pictures are filed by the librarian itself, no click (docs/lanli.md, seam 6); \
		 tree: {:?}, cards: {:?}\n{}",
		tree_paths(&box_, &cookie),
		cards(&l, &cookie),
		llog(&l)
	);
	let paths = tree_paths(&box_, &cookie);
	for b3 in &b3s {
		let at = &paths[b3];
		assert!(
			at.contains("2019"),
			"a receipt files by `facts.taken` alone — the 2019 pictures sit under their date: {at}"
		);
	}

	// Zero judgments: the dated group never needed the model.
	assert_eq!(
		stub.judged(),
		0,
		"a dated drop files by date with ZERO calls (docs/lanli.md, seam 3's gate); judged:\n{:?}",
		heads(&stub.chats(), 300)
	);

	// The receipt: what the librarian did alone, with undo one tap away.
	let receipt = cards(&l, &cookie)
		.into_iter()
		.find(|c| card_kind(c) == "receipt")
		.unwrap_or_else(|| {
			panic!(
				"a filing by the librarian is receipted as a card (kind: receipt); cards: {:?}",
				cards(&l, &cookie)
			)
		});
	let text = find_key(&receipt, "receipt")
		.map(|r| {
			r.get("text")
				.and_then(Value::as_str)
				.or_else(|| r.as_str())
				.unwrap_or_default()
				.to_string()
		})
		.unwrap_or_default();
	assert!(
		!text.is_empty(),
		"a receipt says what was done, in words: {receipt}"
	);
	let group = card_group(&receipt);

	// One tap puts them back.
	flip(
		&l,
		&cookie,
		"undo",
		j!({ "group": group }),
		"a receipt's undo is one tap",
	);
	let ok = node::until(WAIT, || tree_b3s(&box_, &cookie).is_disjoint(&b3s));
	assert!(
		ok,
		"undo puts the pictures back — they leave tree/; still there: {:?}\n{}",
		tree_paths(&box_, &cookie),
		llog(&l)
	);

	// And they never return: the undo is remembered against the group.
	wait_more_sweeps(&l, &cookie, 2);
	let after = tree_b3s(&box_, &cookie);
	assert!(
		after.is_disjoint(&b3s),
		"an undone receipt is never re-done (docs/lanli.md, Cards: undo marks the card undone, \
		 which the next judgment sees); re-filed: {:?}\n{}",
		tree_paths(&box_, &cookie),
		llog(&l)
	);
	let standing: Vec<Value> = cards(&l, &cookie)
		.into_iter()
		.filter(|c| {
			card_kind(c) == "receipt"
				&& !matches!(
					str_of(c, "state").as_str(),
					"undone" | "dismissed" | "answered"
				)
		})
		.collect();
	assert!(
		standing.is_empty(),
		"no receipt stands for them after the undo: {standing:?}"
	);
	assert_eq!(
		stub.judged(),
		0,
		"and still zero judgments — an undone dated group is not a question for the model:\n{:?}",
		heads(&stub.chats(), 300)
	);
}

/// docs/lanli.md, "Cards": "An answer with no date still closes the card
/// — 'random files :/' is an answer. What it says rides into the next
/// judgment of that group as `told`"; refusals: "A date the model guessed
/// is a `when_guess` on a card, never a value written anywhere" — and a
/// receipt "reads `facts.taken` alone".
#[test]
fn an_answer_with_no_date_closes_a_question() {
	let box_ = Spawn::new("blind_filing", "answer").start();
	let cookie = node::super_cookie(&box_);
	let b3s: BTreeSet<String> = ingest(&box_, &cookie, "oldbox", &ambiguous_corpus(1, 3))
		.into_iter()
		.collect();

	let stub = stub_upstream(ask_judgment());
	let mut env = judging(&stub, 64);
	env.push(("SWEEP_SECS", "3".into()));
	let l = librarian(&box_, &env);
	wait_uniques(&l, &cookie, 3);

	let ok = node::until(WAIT, || card_for(&l, &cookie, "misc-a").is_some());
	assert!(
		ok,
		"an `ask` verdict on misc-a becomes a question card; cards: {:?}\n{}",
		cards(&l, &cookie),
		llog(&l)
	);
	let card = card_for(&l, &cookie, "misc-a").unwrap();
	assert_eq!(
		card_kind(&card),
		"question",
		"an ask is a question card: {card}"
	);
	assert!(
		find_key(&card, "question").is_some(),
		"the card carries the one thing to ask: {card}"
	);
	assert_eq!(
		answer_type(&card),
		"date",
		"the answer hint the model gave shapes the field: {card}"
	);
	assert!(
		find_key(&card, "when_guess")
			.and_then(Value::as_str)
			.is_some(),
		"the guessed decade prefills the question: {card}"
	);
	let group = card_group(&card);
	let dates_before = snap(&l, &cookie, "facets/date", 1);

	// The person answers in words, with no date in them.
	flip(
		&l,
		&cookie,
		"accept",
		j!({ "group": group, "answer": { "text": "random files :/" } }),
		"an answer with no date is still an answer",
	);
	assert!(
		card_for(&l, &cookie, "misc-a").is_none(),
		"the question closes on any answer; still open: {:?}",
		cards(&l, &cookie)
	);

	// The note is told about every member …
	let b3 = b3s.iter().next().unwrap();
	let (status, res) = lreq(&l, "GET", &format!("/told?b3={b3}"), None, &cookie);
	assert_eq!(status, 200, "told answers the owner:\n{res}");
	assert!(
		res.contains("random files"),
		"the answer text is told about the members (docs/lanli.md, Cards):\n{res}"
	);

	// … and rides into the next judgment of that group.
	let ok = node::until(WAIT, || {
		stub.chats().iter().any(|b| b.contains("random files"))
	});
	assert!(
		ok,
		"an answer re-judges the group and the prompt carries it as told (docs/lanli.md, \
		 Judgment + Memory); judgments:\n{:?}\n{}",
		heads(&stub.chats(), 500),
		llog(&l)
	);

	// The librarian is told once: the same `ask` again must not re-open it.
	wait_more_sweeps(&l, &cookie, 2);
	assert!(
		card_for(&l, &cookie, "misc-a").is_none(),
		"an answered question is not asked again (docs/lanli.md, Memory: 'The librarian is told \
		 once'); re-opened: {:?}\n{}",
		cards(&l, &cookie),
		llog(&l)
	);

	// Nothing was written: the guess stayed a guess, the answer had no
	// date — by-date is as it was, and no receipt filed an undated .dat.
	let dates_after = snap(&l, &cookie, "facets/date", 1);
	assert_eq!(
		dates_before, dates_after,
		"a when_guess is never applied and a dateless answer dates nothing — by-date must not \
		 change"
	);
	assert!(
		dates_after
			.to_string()
			.to_ascii_lowercase()
			.contains("2010s")
			== false,
		"the guessed decade is nowhere in by-date: {dates_after}"
	);
	let filed: Vec<_> = tree_paths(&box_, &cookie)
		.into_iter()
		.filter(|(b3, _)| b3s.contains(b3))
		.collect();
	assert!(
		filed.is_empty(),
		"a receipt reads facts.taken alone — a person's word, EXIF or a name; an undated .dat \
		 is never filed by the librarian: {filed:?}"
	);
}

// Retired 2026-09-06: `a_leave_near_a_machines_root_is_a_yes_no_card_that_
// covers_nothing_until_yes` sat here — the shelves design retires the
// root-leave guard itself (docs/lanli.md, "Judgment": "The root-leave
// guard is retired … nothing files now, so nothing can unfile"); the
// guard code stands until seam 2 pays it down, gated in-crate
// (pass.rs, proposals.rs).

/// docs/lanli.md, "Judgment": "A nudge steps around the rule and
/// re-reads the group as it stands; the cache is by input, so an
/// unchanged group answers free." One new file is under the growth rule
/// (the standing judgment covers it, sweeps spend nothing); the nudge
/// re-reads anyway — one call, the newcomer in the listing — and a
/// second nudge with nothing changed spends nothing.
///
/// (Re-authored 2026-09-06 from `a_dismissed_card_is_not_re_asked_after_
/// a_re_judgment`: the shelves design retires the answers state machine
/// with the card economy — "a dismissal loses its object when nothing is
/// proposed"; answer texts fold into told, pinned green by
/// `an_answer_with_no_date_closes_a_question`.)
#[test]
fn a_nudge_re_reads_the_group_as_it_stands_and_the_cache_prices_it() {
	let box_ = Spawn::new("blind_filing", "nudge_rereads").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &ambiguous_corpus(1, 30));

	let stub = stub_upstream(ask_judgment());
	let mut env = judging(&stub, 64);
	env.push(("SWEEP_SECS", "3".into()));
	let l = librarian(&box_, &env);
	wait_uniques(&l, &cookie, 30);
	let ok = node::until(WAIT, || stub.chats().iter().any(|b| b.contains("aa.dat")));
	assert!(ok, "misc-a is judged (positive control)\n{}", llog(&l));
	let asked = settled(&stub);

	// One more file: under the growth rule, the standing judgment covers
	// it — sweeps spend nothing (the rule's own cell pins this too).
	ingest(&box_, &cookie, "oldbox", &[file(
		"misc-a/zz.dat",
		&format!("{SENTINEL} one more"),
		TS_2021_03_02,
	)]);
	wait_uniques(&l, &cookie, 31);
	wait_more_sweeps(&l, &cookie, 2);
	assert_eq!(
		stub.judged(),
		asked,
		"one new file is covered by the standing judgment (docs/lanli.md, Judgment); judged: {:?}\n{}",
		groups_judged(&stub),
		llog(&l)
	);

	// A person looks at it: the nudge steps around the rule and re-reads
	// the group as it stands — the changed listing costs one call.
	ws_nudge(
		&l,
		&cookie,
		Some(j!({ "path": "hosts/oldbox/disk/misc-a" })),
	);
	let ok = node::until(WAIT, || stub.judged() > asked);
	assert!(
		ok,
		"a nudge re-reads a standing group (docs/lanli.md, Judgment: 'A nudge steps around the \
		 rule and re-reads the group as it stands'); still {asked} judgments; judged: {:?}\n{}",
		groups_judged(&stub),
		llog(&l)
	);
	let rejudged: Vec<String> = stub.chats().into_iter().skip(asked).collect();
	assert!(
		rejudged.iter().any(|b| b.contains("zz.dat")),
		"the re-read sees the group as it stands — the newcomer is in the listing:\n{:?}",
		heads(&rejudged, 1200)
	);
	let spent = settled(&stub);

	// Nudged again with nothing changed: the cache is by input — free.
	ws_nudge(
		&l,
		&cookie,
		Some(j!({ "path": "hosts/oldbox/disk/misc-a" })),
	);
	wait_more_sweeps(&l, &cookie, 2);
	assert_eq!(
		stub.judged(),
		spent,
		"an unchanged group answers free — the cache is by input (docs/lanli.md, Judgment); \
		 judged since:\n{:?}\n{}",
		heads(&stub.chats()[spent.min(stub.judged())..], 400),
		llog(&l)
	);
}

/// docs/lanli.md, "Judgment": "a standing judgment covers new members …
/// until the group is nudged, its membership has grown by a fifth or ten
/// files since it was judged … a new file alone does not [re-judge]";
/// seam 3's gate: "a new file in a judged directory spends nothing".
#[test]
fn a_new_file_in_a_judged_directory_spends_nothing() {
	let box_ = Spawn::new("blind_filing", "standing").start();
	let cookie = node::super_cookie(&box_);
	ingest(&box_, &cookie, "oldbox", &ambiguous_corpus(1, 30));

	let stub = stub_upstream(file_judgment());
	let mut env = judging(&stub, 64);
	env.push(("SWEEP_SECS", "3".into()));
	let l = librarian(&box_, &env);
	wait_uniques(&l, &cookie, 30);
	let ok = node::until(WAIT, || stub.chats().iter().any(|b| b.contains("aa.dat")));
	assert!(ok, "misc-a is judged (positive control)\n{}", llog(&l));
	let spent = settled(&stub);

	// One more file: covered by the standing judgment, nothing spent.
	ingest(&box_, &cookie, "oldbox", &[file(
		"misc-a/zz.dat",
		&format!("{SENTINEL} one more"),
		TS_2021_03_02,
	)]);
	wait_uniques(&l, &cookie, 31);
	wait_more_sweeps(&l, &cookie, 2);
	assert_eq!(
		stub.judged(),
		spent,
		"a new file in a judged directory spends nothing — the standing judgment covers it \
		 (docs/lanli.md, Judgment); judged since:\n{:?}\n{}",
		heads(&stub.chats()[spent.min(stub.judged())..], 400),
		llog(&l)
	);
	let card = card_for(&l, &cookie, "misc-a").unwrap_or_else(|| {
		panic!(
			"the standing `file` judgment is a card for misc-a; cards: {:?}",
			cards(&l, &cookie)
		)
	});
	let covered = card
		.get("count")
		.and_then(Value::as_u64)
		.or_else(|| {
			find_key(&card, "rows")
				.and_then(Value::as_array)
				.map(|r| r.len() as u64)
		})
		.unwrap_or(0);
	assert!(
		covered >= 31,
		"the standing label files the newcomer too — the card covers all 31: {card}"
	);

	// Ten more: past the rule, the group is re-judged.
	let more: Vec<F> = (0..10)
		.map(|i| {
			file(
				&format!("misc-a/y{i}.dat"),
				&format!("{SENTINEL} more {i}"),
				TS_2021_03_02,
			)
		})
		.collect();
	ingest(&box_, &cookie, "oldbox", &more);
	wait_uniques(&l, &cookie, 41);
	let ok = node::until(WAIT, || stub.judged() > spent);
	assert!(
		ok,
		"ten new files since the judgment re-judge the group (docs/lanli.md, Judgment); the stub \
		 still saw {spent} judgments; judged: {:?}\n{}",
		groups_judged(&stub),
		llog(&l)
	);
}

/// docs/lanli.md, "Groups": a clock chain is "records that predate the
/// stamp: one owner's drops whose `created` sit within `GROUP_GAP_SECS`
/// (about a minute — a drop lands in seconds)". Two stampless drops
/// within the gap are one group; a third past it is another — and no
/// judgment ever sees all three as one pile.
#[test]
fn a_stampless_drop_a_minute_apart_is_two_groups() {
	let box_ = Spawn::new("blind_filing", "chain").start();
	let cookie = node::super_cookie(&box_);

	// The gap shrunk to 2 s so the minute fits a test.
	let a = picture("pic-a.jpg", "chain a", TS_2021_03_02);
	let b = picture("pic-b.jpg", "chain b", TS_2021_03_02);
	let c = picture("pic-c.jpg", "chain c", TS_2021_03_02);
	drop_one(&box_, &cookie, "pic-a.jpg", &a.bytes, None);
	drop_one(&box_, &cookie, "pic-b.jpg", &b.bytes, None);
	std::thread::sleep(Duration::from_millis(3500));
	drop_one(&box_, &cookie, "pic-c.jpg", &c.bytes, None);

	let stub = stub_upstream(file_judgment());
	let mut env = judging(&stub, 8);
	env.push(("SWEEP_SECS", "3".into()));
	env.push(("GROUP_GAP_SECS", "2".into()));
	let l = librarian(&box_, &env);
	wait_uniques(&l, &cookie, 3);
	wait_pass(&l, &cookie);

	let pics = ["pic-a.jpg", "pic-b.jpg", "pic-c.jpg"];
	let piles = |stub: &Stub| -> Vec<Vec<&str>> {
		stub.chats().iter().map(|b| named_in(b, &pics)).collect()
	};
	let ok = node::until(WAIT, || stub.judged() >= 2);
	assert!(
		ok,
		"two chains means two judgments; the stub saw {}: {:?}; judged: {:?}\n{}",
		stub.judged(),
		piles(&stub),
		groups_judged(&stub),
		llog(&l)
	);
	settled(&stub);

	let piles = piles(&stub);
	assert!(
		piles.iter().any(|p| *p == ["pic-a.jpg", "pic-b.jpg"]),
		"a and b landed within the gap — one group, judged together; piles judged: {piles:?}; \
		 groups: {:?}",
		groups_judged(&stub)
	);
	assert!(
		piles.iter().any(|p| *p == ["pic-c.jpg"]),
		"c landed past the gap — a group of its own; piles judged: {piles:?}; groups: {:?}",
		groups_judged(&stub)
	);
	assert!(
		!piles.iter().any(|p| p.len() == 3),
		"no judgment sees all three as one pile — that was the tiered librarian's mistake \
		 (docs/lanli.md, the lesson); piles judged: {piles:?}"
	);
}
