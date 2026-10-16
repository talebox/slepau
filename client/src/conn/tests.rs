//! The connection core's cells, moved with the code they pin: the dial's
//! connector seam, the HTTP helpers' deadlines, the session's responders,
//! the pocket legs, and the fake node over an in-memory wire.

use std::{
	collections::HashMap,
	future::Future,
	path::{Path, PathBuf},
	pin::Pin,
	sync::Arc,
	time::Duration,
};

use ed25519_dalek::{Signer, SigningKey};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::{
	io::{AsyncReadExt, AsyncWriteExt},
	sync::{mpsc, oneshot},
	time::{self, Instant},
};
use tokio_tungstenite::{WebSocketStream, tungstenite::Message};

use super::{
	dial::open,
	http::{auth_cookie, read_answer},
	pocket::{
		UNION_CARGO, UNION_OFFER, UNION_PICKUP, blobs_taken, delivered, offered, picked_up,
		registered, registers_handout,
	},
	renew::Renewal,
	session::{
		OutcomeReply, PING_EVERY, Pending, WIRE_SILENT, next_upload, next_wire, on_message,
		on_posted, on_sealed, start_upload, timed_out, unquote,
	},
	*,
};
use crate::{
	MutexRecover,
	envelope::MintRequest,
	family::{Boot, BootOrigin, FamilyCell, store::Store},
	journal::{Entry, Journal, Outcome, now_secs},
	pocket::{Bundle, Pocket},
	proto::{self, MessageType, SocketMessage, remint_resource},
	record::SignedRecord,
	secret,
	test_env::TmpDir,
	union::{Cargo, Landings, Offer},
	upload::{self, Spool, Upload},
};

fn cfg(node: &str) -> Config { Config::at(node, "/chunk/stream", true, true).unwrap() }

/// A target nothing needs to answer: the upload lanes take one from the
/// drain, and these fixtures only care that it travels.
fn a_target() -> Target { Target::parse("http://127.0.0.1:1").unwrap() }

#[test]
fn node_addresses() {
	let parse = |node: &str| Target::parse(node).map(|t| (t.tls, t.host, t.port));
	assert_eq!(
		parse("https://chunk.talebox.dev"),
		Ok((true, "chunk.talebox.dev".into(), 443))
	);
	// A WireGuard address, typed once on first run
	assert_eq!(
		parse("http://10.0.0.2:8080/"),
		Ok((false, "10.0.0.2".into(), 8080))
	);
	assert_eq!(parse("https://[::1]"), Ok((true, "::1".into(), 443)));
	assert!(parse("chunk.talebox.dev").is_err(), "no scheme");
	assert!(parse("https://host:nope").is_err(), "bad port");
	assert!(parse("https://").is_err(), "no host");
}

#[test]
fn the_auth_cookie_is_read_the_way_auth_sets_it() {
	let head = "HTTP/1.1 200 OK\r\nset-cookie: other=1; Path=/\r\n\
		Set-Cookie: auth=v4.local.abc; Domain=talebox.dev; Path=/; HttpOnly\r\n";
	assert_eq!(auth_cookie(head).as_deref(), Some("v4.local.abc"));
	assert_eq!(auth_cookie("HTTP/1.1 403 Forbidden\r\n"), None);
	// An expired cookie is no cookie
	assert_eq!(auth_cookie("Set-Cookie: auth=; Max-Age=0\r\n"), None);
}

#[test]
fn reminting_only_replaces_the_id() {
	let to = remint_resource("chunks/babab_dabab/value").unwrap();
	assert!(to.starts_with("chunks/"));
	assert!(to.ends_with("/value"));
	assert_ne!(to, "chunks/babab_dabab/value");
	assert_eq!(remint_resource("chunks"), None);
}

/// **The IdTaken re-mint carries the new id into the note's text.** The
/// owner refused `chunks/<old>/value` because the id was taken; the entry
/// goes again under a fresh one, and the value that goes with it names the
/// note it is now — never the id that was refused (`docs/notes.md`
/// §Identity: "a re-mint rewrites the text in the same breath"). A stale
/// claim is refused by the owner every time it is sent, so the write would
/// sit in the queue looking like one that is on its way.
#[test]
fn a_taken_id_re_queues_the_value_claiming_the_new_one() {
	let dir = TmpDir::new("client_conn", "remint_claim");
	let mut journal = Journal::open(&*dir).unwrap();
	let resource = "chunks/babab_dabab/value";
	let op = journal
		.push(
			resource,
			"# Trip\n\nferry at six\n\nid: babab_dabab\n",
			None,
		)
		.unwrap();
	let mut inflight = HashMap::new();
	inflight.insert(
		1,
		(
			Pending::Op {
				op: op.clone(),
				resource: resource.into(),
			},
			Instant::now(),
		),
	);
	let (mut signed_out, mut probing, mut draining) = (false, false, true);
	let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
	let refused = SocketMessage {
		id: Some(1),
		_type: Some(MessageType::Error),
		resource: resource.into(),
		value: Some(r#""IdTaken""#.into()),
		..Default::default()
	};
	assert!(
		on_message(
			refused,
			&mut journal,
			&mut inflight,
			&mut signed_out,
			&mut probing,
			&mut draining,
			&ev_tx,
		)
		.is_none(),
		"a taken id is not the end of the session"
	);
	assert!(
		matches!(ev_rx.try_recv(), Ok(Event::Reminted { .. })),
		"the app hears where the note went"
	);

	// The refused op is gone and the re-mint is what is queued now
	let queued: Vec<&Entry> = journal.iter().collect();
	assert_eq!(queued.len(), 1, "one write, re-homed: {queued:?}");
	let (to, value) = (&queued[0].resource, &queued[0].value);
	assert!(
		journal.iter().all(|e| e.op != op),
		"the refused op left the queue; the re-mint is a different write"
	);
	assert_eq!(queued[0].base, None, "a fresh id is a create");
	let id = to.split('/').nth(1).expect("an id to land under");
	assert_eq!(to, &format!("chunks/{id}/value"));
	assert_ne!(id, "babab_dabab", "a re-mint must actually change the id");
	assert_eq!(
		value,
		&format!("# Trip\n\nferry at six\n\nid: {id}\n"),
		"the value has to name the note it is being written as"
	);
	assert!(draining, "the fresh create has to actually go");
}

#[test]
fn error_values_read_as_human_text() {
	assert_eq!(unquote(r#""IdTaken""#), "IdTaken");
	assert_eq!(unquote("IdTaken"), "IdTaken");
}

#[test]
fn an_outcome_reply_parses() {
	let r: OutcomeReply =
		serde_json::from_str(r#"{"outcome":"conflict","id":"a","conflict_id":"b","seq":4}"#)
			.unwrap();
	assert_eq!(r.outcome, Outcome::Conflict);
	assert_eq!(r.conflict_id.as_deref(), Some("b"));
	assert_eq!(r.seq, Some(4));
	// The other three carry no copy, and a node that doesn't seal (or
	// predates the field) sends no sequence
	let r: OutcomeReply =
		serde_json::from_str(r#"{"outcome":"applied","id":"a"}"#).unwrap();
	assert_eq!(r.outcome, Outcome::Applied);
	assert_eq!(r.conflict_id, None);
	assert_eq!(r.seq, None);
}

/// The drain waits for the whoami answer: somebody starts it, nobody
/// signs the session out and keeps the queue at home.
#[test]
fn the_whoami_answer_decides_whether_the_queue_drains() {
	let dir = TmpDir::new("client_conn", "whoami_gate");
	let (ev_tx, _ev_rx) = mpsc::unbounded_channel();
	// -> (signed_out, probing, draining), from a probing, not-yet-draining
	// session hearing `value` as the probe's answer
	let answer = |value: &str| {
		let mut journal = Journal::open(&*dir).unwrap();
		let mut inflight = HashMap::new();
		inflight.insert(1, (Pending::Whoami, Instant::now()));
		let m = SocketMessage {
			id: Some(1),
			value: Some(value.into()),
			..Default::default()
		};
		let (mut signed_out, mut probing, mut draining) = (false, true, false);
		on_message(
			m,
			&mut journal,
			&mut inflight,
			&mut signed_out,
			&mut probing,
			&mut draining,
			&ev_tx,
		);
		(signed_out, probing, draining)
	};
	assert_eq!(answer(r#"{"user":"john"}"#), (false, false, true));
	assert_eq!(answer(r#"{"user":"public"}"#), (true, false, false));
}

/// A silent whoami is the one timeout that ends the session — the
/// drain is gated on it, so waiting longer would hold the queue forever.
#[test]
fn a_timed_out_whoami_ends_the_session() {
	let dir = TmpDir::new("client_conn", "timeouts");
	let mut j = Journal::open(&*dir).unwrap();
	let mut draining = false;
	assert!(timed_out(Pending::Whoami, &mut j, &mut draining));
	assert!(!timed_out(Pending::SealedSeq, &mut j, &mut draining));
	// …and a read still hears that its reply is never coming
	let (tx, mut rx) = oneshot::channel();
	assert!(!timed_out(Pending::Read(tx), &mut j, &mut draining));
	assert_eq!(rx.try_recv().unwrap(), Err("Request timed out".into()));
	assert!(!draining, "none of those touch the drain");
}

/// The weather lane's finding, at the mechanism: a sent op whose reply
/// dies must not wait for a reconnect that may never come.
#[test]
fn a_timed_out_op_is_eligible_again() {
	let dir = TmpDir::new("client_conn", "op_timeout");
	let mut j = Journal::open(&*dir).unwrap();
	let op = j.push("chunks/a/value", "1", None).unwrap();
	j.mark_sent(&op);
	assert_eq!(next_wire(&j), None, "in flight, so the drain moved on");

	let mut draining = false;
	assert!(!timed_out(
		Pending::Op {
			op: op.clone(),
			resource: "chunks/a/value".into(),
		},
		&mut j,
		&mut draining,
	));
	assert!(draining, "the drain re-arms");
	assert_eq!(next_wire(&j).unwrap().op, op, "and the op goes again");
}

/// Pins the formula: a 30s floor for the handshake, plus a second per
/// 32 KiB — a rate any live uplink beats.
#[test]
fn an_upload_gets_time_scaled_to_its_size() {
	// Small files sit on the floor
	assert_eq!(upload_timeout(0), Duration::from_secs(30));
	assert_eq!(upload_timeout(32 * 1024 - 1), Duration::from_secs(30));
	// A 10 MB photo gets ~5.5 minutes: over five, nowhere near forever
	let photo = upload_timeout(10 * 1024 * 1024);
	assert_eq!(photo, Duration::from_secs(30 + 320));
	assert!(photo > Duration::from_secs(5 * 60));
	assert!(photo < Duration::from_secs(10 * 60));
}

/// The node pings every 20s; the silence threshold must outlast two of
/// them plus slack, or a healthy wire would be cut between pings.
#[test]
fn wire_silence_outlasts_two_node_pings() {
	assert!(WIRE_SILENT > Duration::from_secs(2 * 20));
}

/// A node that stores content once and recognizes it forever after —
/// kurji's `by_hash`, in a struct — and that can be told to lose the
/// answer to a POST it has already applied. That lost answer is the
/// ambiguous failure acceptance item 8 is about.
#[derive(Default)]
struct FakeMedia {
	/// Every POST it received, in order: (op, bytes)
	posts: std::sync::Mutex<Vec<(String, Vec<u8>)>>,
	/// What it holds: content -> media id
	stored: std::sync::Mutex<std::collections::HashMap<Vec<u8>, String>>,
	/// How many more answers to drop on the way back
	lose: std::sync::Mutex<usize>,
}

impl FakeMedia {
	fn photos(&self) -> usize { self.stored.mlock().len() }
	fn ops(&self) -> Vec<String> {
		self
			.posts
			.mlock()
			.iter()
			.map(|(op, _)| op.clone())
			.collect()
	}
}

impl Uploader for Arc<FakeMedia> {
	fn post(
		&self,
		_token: Option<String>,
		_target: Target,
		_upload: Upload,
		path: PathBuf,
		op: String,
	) -> Pin<Box<dyn Future<Output = Posted> + Send>> {
		let me = self.clone();
		Box::pin(async move {
			let bytes = std::fs::read(&path).expect("the spooled file");
			me.posts.mlock().push((op, bytes.clone()));
			let mut stored = me.stored.mlock();
			let duplicate = stored.contains_key(&bytes);
			let id = stored
				.entry(bytes)
				.or_insert_with(|| format!("babab_{}", proto::mint_op()))
				.clone();
			drop(stored);
			// Applied either way; only the answer is lost
			let mut lose = me.lose.mlock();
			if *lose > 0 {
				*lose -= 1;
				return Posted::Unreachable("the answer never came back".into());
			}
			Posted::Landed {
				id: Some(id),
				duplicate,
				seq: None,
			}
		})
	}
}

fn upload_dir(test: &str) -> TmpDir { TmpDir::new("client_conn_upload", test) }

fn uploads_at(dir: &std::path::Path, node: &Arc<FakeMedia>) -> Uploads {
	Uploads::new(
		Spool::open(dir.join("spool")).unwrap(),
		Arc::new(node.clone()),
	)
}

#[test]
fn an_upload_is_the_only_entry_the_socket_skips() {
	let dir = upload_dir("routing");
	let node = Arc::new(FakeMedia::default());
	let uploads = uploads_at(&dir, &node);
	let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
	let (tx, _rx) = mpsc::unbounded_channel();

	let note = j.push("chunks/a/value", "1", None).unwrap();
	let photo =
		queue_upload(&mut j, Some(&uploads), b"jpeg bytes", "image/jpeg", &tx).unwrap();
	assert!(photo.starts_with(upload::PREFIX));

	// Both are pending — one queue, one count, the same grey check
	assert_eq!(j.pending_count(), 2);
	assert_eq!(j.pending_resources(), vec![
		"chunks/a/value".to_string(),
		photo.clone()
	]);

	// …and each leaves by its own door
	assert_eq!(next_wire(&j).unwrap().op, note);
	assert_eq!(next_upload(&j).unwrap().resource, photo);
	j.mark_sent(&note);
	assert_eq!(next_wire(&j), None, "nothing else belongs on the socket");
}

#[tokio::test]
async fn a_photo_drains_over_http_and_its_bytes_leave_with_the_entry() {
	let dir = upload_dir("drain");
	let node = Arc::new(FakeMedia::default());
	let uploads = uploads_at(&dir, &node);
	let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
	let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
	let (up_tx, mut up_rx) = mpsc::unbounded_channel();

	let photo =
		queue_upload(&mut j, Some(&uploads), b"a photo", "image/jpeg", &ev_tx).unwrap();
	let entry = next_upload(&j).unwrap();
	let spooled = uploads.spool.path(&Upload::of(&entry).unwrap());
	assert!(
		spooled.exists(),
		"the bytes are on disk, not in the journal"
	);

	j.mark_sent(&entry.op);
	start_upload(&entry, Some(&uploads), Some("tok"), a_target(), &up_tx).unwrap();
	let (op, resource, posted) = up_rx.recv().await.unwrap();
	assert_eq!(
		(op.as_str(), resource.as_str()),
		(entry.op.as_str(), photo.as_str())
	);
	on_posted(op, resource, posted, &mut j, Some(&uploads), &ev_tx);

	// It landed once, under the journal's op id, and left the queue
	assert_eq!(node.photos(), 1);
	assert_eq!(node.ops(), vec![entry.op.clone()]);
	assert!(j.is_empty() && j.awaiting_count() == 0);
	assert!(!spooled.exists(), "and its bytes went with it");

	let acked = std::iter::from_fn(|| ev_rx.try_recv().ok())
		.find(|e| matches!(e, Event::Acked { .. }))
		.expect("an ack");
	assert!(matches!(acked, Event::Acked {
		outcome: Outcome::Created,
		id: Some(_),
		..
	}));
}

#[tokio::test]
async fn an_ambiguous_failure_retries_and_leaves_one_photo() {
	// Acceptance item 8's second half: the request went out, the answer
	// was lost, the phone died. The retry must not make a second photo.
	let dir = upload_dir("ambiguous");
	let node = Arc::new(FakeMedia::default());
	*node.lose.mlock() = 1;
	let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
	let (up_tx, mut up_rx) = mpsc::unbounded_channel();

	let (op, spooled) = {
		let uploads = uploads_at(&dir, &node);
		let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
		queue_upload(&mut j, Some(&uploads), b"a photo", "image/jpeg", &ev_tx).unwrap();
		let entry = next_upload(&j).unwrap();
		j.mark_sent(&entry.op);
		start_upload(&entry, Some(&uploads), None, a_target(), &up_tx).unwrap();
		let (op, resource, posted) = up_rx.recv().await.unwrap();
		assert!(
			matches!(posted, Posted::Unreachable(_)),
			"the answer was lost"
		);
		on_posted(op, resource, posted, &mut j, Some(&uploads), &ev_tx);
		// The node applied it; we have no way of knowing that
		assert_eq!(node.photos(), 1);
		assert_eq!(j.pending_count(), 1, "so it stays queued, and stays grey");
		let spooled = uploads.spool.path(&Upload::of(&entry).unwrap());
		assert!(spooled.exists(), "the bytes are still needed");
		(entry.op, spooled)
	};

	// kill -9, then a restart: the journal and the spool are real files
	let uploads = uploads_at(&dir, &node);
	let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
	let entry = next_upload(&j).expect("the photo re-drains from disk");
	assert_eq!(entry.op, op, "under the same op id");

	j.mark_sent(&entry.op);
	start_upload(&entry, Some(&uploads), None, a_target(), &up_tx).unwrap();
	let (op, resource, posted) = up_rx.recv().await.unwrap();
	on_posted(op, resource, posted, &mut j, Some(&uploads), &ev_tx);

	// Two POSTs, one photo: `by_hash` is what makes the retry free
	assert_eq!(node.ops(), vec![entry.op.clone(), entry.op.clone()]);
	assert_eq!(node.photos(), 1, "no duplicate");
	assert!(j.is_empty(), "and the queue is finally empty");
	assert!(!spooled.exists(), "the spool follows the entry out");

	// And the app is told the honest thing: this one was a duplicate
	let acked = std::iter::from_fn(|| ev_rx.try_recv().ok())
		.filter_map(|e| match e {
			Event::Acked { outcome, .. } => Some(outcome),
			_ => None,
		})
		.collect::<Vec<_>>();
	assert_eq!(
		acked,
		vec![Outcome::Duplicate],
		"acked once, as a duplicate"
	);
}

#[tokio::test]
async fn the_bytes_outlive_the_ack_when_a_seal_is_still_owed() {
	// A node that pools acks under a sequence, so the entry leaves the
	// queue for the awaiting-durable tail. It hasn't finished leaving,
	// so neither have its bytes.
	let dir = upload_dir("sealed");
	let node = Arc::new(FakeMedia::default());
	let uploads = uploads_at(&dir, &node);
	let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
	let (ev_tx, _ev_rx) = mpsc::unbounded_channel();

	queue_upload(&mut j, Some(&uploads), b"a photo", "image/jpeg", &ev_tx).unwrap();
	let entry = next_upload(&j).unwrap();
	let spooled = uploads.spool.path(&Upload::of(&entry).unwrap());
	j.mark_sent(&entry.op);
	on_posted(
		entry.op.clone(),
		entry.resource.clone(),
		Posted::Landed {
			id: Some("babab_dabab".into()),
			duplicate: false,
			seq: Some(9),
		},
		&mut j,
		Some(&uploads),
		&ev_tx,
	);
	assert!(j.is_empty(), "the grey check filled at ack, as always");
	assert_eq!(j.awaiting_count(), 1);
	assert!(spooled.exists(), "but the tail could still re-drain it");

	// The seal that covers it is what finally frees the bytes
	j.sealed(9).unwrap();
	sweep(&j, Some(&uploads));
	assert!(!spooled.exists());
}

#[test]
fn an_upload_with_no_uploader_is_refused_out_loud() {
	let dir = upload_dir("refused");
	let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
	let (tx, _rx) = mpsc::unbounded_channel();
	assert!(queue_upload(&mut j, None, b"x", "image/png", &tx).is_err());
	assert!(j.is_empty(), "nothing queued that nobody could ever send");

	// And an entry whose bytes went missing says so rather than looping
	let node = Arc::new(FakeMedia::default());
	let uploads = uploads_at(&dir, &node);
	queue_upload(&mut j, Some(&uploads), b"x", "image/png", &tx).unwrap();
	let entry = next_upload(&j).unwrap();
	std::fs::remove_file(uploads.spool.path(&Upload::of(&entry).unwrap())).unwrap();
	let (up_tx, _up_rx) = mpsc::unbounded_channel();
	let err = start_upload(&entry, Some(&uploads), None, a_target(), &up_tx).unwrap_err();
	assert!(err.contains("is gone"), "{err}");
}

#[test]
fn an_uploads_http_answer_decides_whether_it_waits() {
	// Anything the node could answer differently later leaves the photo
	// queued: a queued photo is visible, a dropped one is not
	assert!(matches!(
		Posted::from_http(200, r#"{"id":"babab_dabab","name":""}"#),
		Posted::Landed { id: Some(id), duplicate: false, seq: None } if id == "babab_dabab"
	));
	// A 200 we can't read still landed; we just can't name where
	assert!(matches!(
		Posted::from_http(200, "not json"),
		Posted::Landed { id: None, .. }
	));
	for status in [401, 408, 429, 500, 502] {
		assert!(
			matches!(Posted::from_http(status, ""), Posted::Unreachable(_)),
			"{status} is worth asking again"
		);
	}
	assert!(matches!(
		Posted::from_http(413, "Body > 100 MB"),
		Posted::Refused(r) if r.contains("100 MB")
	));
	assert!(matches!(Posted::from_http(403, ""), Posted::Refused(_)));
	// And it is the core's taxonomy, not a copy of it that can drift
	for status in [400, 401, 403, 404, 408, 409, 413, 429, 500, 503] {
		assert_eq!(
			matches!(Posted::from_http(status, ""), Posted::Unreachable(_)),
			crate::batch::weather(status),
			"{status} must mean the same thing here as everywhere else"
		);
	}
}

/// A one-answer media door on a real port: reads one whole POST — the
/// head, then exactly the body it announces — keeps both for the
/// asserts, and answers. `batch`'s script door, shrunk to one request.
#[allow(clippy::type_complexity)]
fn media_door(
	status: u16,
	reply: &'static str,
) -> (Config, Arc<std::sync::Mutex<(String, Vec<u8>)>>) {
	use std::io::{Read, Write};
	let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
	let port = listener.local_addr().unwrap().port();
	let got = Arc::new(std::sync::Mutex::new((String::new(), Vec::new())));
	let got_ = got.clone();
	std::thread::spawn(move || {
		let Ok((mut stream, _)) = listener.accept() else {
			return;
		};
		let mut raw = Vec::new();
		let mut chunk = [0u8; 4096];
		let (head, mut body) = loop {
			let n = stream.read(&mut chunk).unwrap_or(0);
			if n == 0 {
				break (String::new(), Vec::new());
			}
			raw.extend_from_slice(&chunk[..n]);
			if let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
				let body = raw.split_off(end + 4);
				break (String::from_utf8_lossy(&raw[..end]).into_owned(), body);
			}
		};
		let want: usize = head
			.lines()
			.find_map(|l| {
				l.split_once(':')
					.filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
			})
			.and_then(|(_, v)| v.trim().parse().ok())
			.unwrap_or(0);
		while body.len() < want {
			let n = stream.read(&mut chunk).unwrap_or(0);
			if n == 0 {
				break;
			}
			body.extend_from_slice(&chunk[..n]);
		}
		*got_.mlock() = (head, body);
		let answer = format!(
			"HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
			reply.len()
		);
		stream.write_all(answer.as_bytes()).ok();
	});
	(cfg(&format!("http://127.0.0.1:{port}")), got)
}

/// The spool's drain streams off disk now — so the door must still see
/// exactly the file: the length announced before any read, and every
/// byte in order, across several buffer's worths.
#[tokio::test]
async fn a_spooled_file_streams_out_whole_and_byte_for_byte() {
	let dir = upload_dir("streams");
	// A few buffer fills plus a ragged tail, patterned so any dropped or
	// reordered stretch would show
	let bytes: Vec<u8> = (0..600 * 1024 + 7).map(|i| (i * 31 % 251) as u8).collect();
	let path = dir.join("spooled");
	std::fs::write(&path, &bytes).unwrap();
	let (cfg, got) = media_door(200, r#"{"id":"babab_dabab"}"#);
	let target = cfg.target.clone();
	let posted = NodeUploader::new(MEDIA_POST)
		.post(
			Some("tok".into()),
			target,
			Upload {
				file: "spooled".into(),
				mime: "image/jpeg".into(),
				size: bytes.len() as u64,
			},
			path,
			"lusab_babad".into(),
		)
		.await;
	assert!(
		matches!(posted, Posted::Landed { id: Some(id), .. } if id == "babab_dabab"),
		"the answer reads as a landing"
	);
	let got = got.mlock();
	let (head, body) = (&got.0, &got.1);
	assert!(
		head.contains(&format!("content-length: {}", bytes.len())),
		"the length was known before any read:\n{head}"
	);
	assert!(head.contains("content-type: image/jpeg"), "{head}");
	assert!(head.contains("x-talebox-op: lusab_babad"), "{head}");
	assert!(head.contains("cookie: auth=tok"), "{head}");
	assert_eq!(body, &bytes, "every byte, in order, exactly once");
}

/// The recorded size is the content-length the wire would promise — a
/// file that changed since it was queued is refused whole, before
/// anything is dialed, never sent torn.
#[tokio::test]
async fn a_file_that_changed_size_since_queueing_stays_home() {
	let dir = upload_dir("changed");
	let path = dir.join("spooled");
	std::fs::write(&path, b"short now").unwrap();
	// Nothing listens here: a refusal must not even dial
	let posted = NodeUploader::new(MEDIA_POST)
		.post(
			None,
			a_target(),
			Upload {
				file: "spooled".into(),
				mime: String::new(),
				size: 1024,
			},
			path,
			"lusab_babad".into(),
		)
		.await;
	let Posted::Refused(why) = posted else {
		panic!("a changed file is refused, not retried or sent");
	};
	assert!(why.contains("changed size"), "{why}");
}

#[test]
fn a_seal_retires_the_tail_it_covers() {
	let dir = TmpDir::new("client_conn", "seal");
	let mut j = Journal::open(dir.join("j.jsonl")).unwrap();
	let op = j.push("chunks/a/value", "1", None).unwrap();
	j.ack(&op, Outcome::Created, Some(3)).unwrap();
	assert_eq!(j.awaiting_count(), 1);

	let (tx, _rx) = mpsc::unbounded_channel();
	// Whatever the node says it can't seal, the tail keeps waiting
	on_sealed("null", &mut j, &tx);
	on_sealed("not json", &mut j, &tx);
	on_sealed(r#"{"seq":2,"secs":10}"#, &mut j, &tx);
	assert_eq!(j.awaiting_count(), 1);
	// And the seal that covers it clears it
	on_sealed(r#"{"seq":3,"secs":11}"#, &mut j, &tx);
	assert_eq!(j.awaiting_count(), 0);
}

// ── the pocket, against a fake node ────────────────────────────────────

use std::collections::HashSet;

use crate::{
	secret::DeviceKey,
	union::{Carried, Held, Landing, Took, wanted},
};

/// The node half of the campsite exchange, as closures over `union`'s
/// pure functions — no socket, which is the whole reason the legs are
/// shaped as journal-transitions-over-answers.
#[derive(Default)]
struct FakeHome {
	/// What pickup hands out (what the campsite held for us)
	hands_out: Vec<Carried<Entry>>,
	/// Ops the pen already applied: `chunk`'s dedupe ring, as a set
	seen: HashSet<Held>,
	/// Ops the pen refuses outright
	refuses: HashSet<Held>,
	/// Everything the pen took
	taken: Vec<Carried<Entry>>,
	/// When set, every resource answers `Err` with this sentence — the
	/// box we are talking to does not hold the pen
	fenced: Option<String>,
}

impl FakeHome {
	/// A reply as the session sees one: `(failed, value)`.
	fn answer(&mut self, resource: &str, value: &str) -> (bool, String) {
		if let Some(sentence) = &self.fenced {
			return (true, sentence.clone());
		}
		match resource {
			UNION_PICKUP => {
				let cargo = Cargo {
					dataset: "home/chunk".into(),
					entries: std::mem::take(&mut self.hands_out),
				};
				(false, serde_json::to_string(&cargo).unwrap())
			},
			UNION_OFFER => {
				let offer: Offer = serde_json::from_str(value).unwrap();
				let want = wanted(&offer, |held| self.seen.contains(held));
				(false, serde_json::to_string(&want).unwrap())
			},
			UNION_CARGO => {
				let cargo: Cargo<Entry> = serde_json::from_str(value).unwrap();
				let landings = cargo
					.entries
					.iter()
					.map(|carried| {
						let held = Held::new(&carried.user, &carried.entry.op);
						if self.refuses.contains(&held) {
							Landing::refused(&held, "not a chunk id")
						} else {
							self.taken.push(carried.clone());
							Landing::landed(&held, Took::new(Outcome::Applied, None))
						}
					})
					.collect();
				(
					false,
					serde_json::to_string(&Landings { landings }).unwrap(),
				)
			},
			_ => panic!("the exchange only asks three resources"),
		}
	}
}

/// The session's three legs, run against any answerer in the session's
/// own order: pickup, then offer, then cargo. An empty pickup still
/// offers, because the answer is what clears a journal.
fn pocket_round(journal: &mut Journal, home: &mut FakeHome) {
	let mut dataset = String::new();
	let offer = Offer {
		dataset: String::new(),
		held: journal.held(),
	};
	let (failed, value) =
		home.answer(UNION_PICKUP, &serde_json::to_string(&offer).unwrap());
	picked_up(failed, &value, journal, &mut dataset);
	let offer = Offer {
		dataset: dataset.clone(),
		held: journal.held(),
	};
	let (failed, value) = home.answer(UNION_OFFER, &serde_json::to_string(&offer).unwrap());
	if let Some(cargo) = offered(failed, &value, journal, &dataset) {
		let (failed, value) =
			home.answer(UNION_CARGO, &serde_json::to_string(&cargo).unwrap());
		delivered(failed, &value, journal);
	}
}

/// One of Anna's writes, signed as her own device — the thing John's
/// pocket is about to carry.
fn annas_entry() -> (TmpDir, Entry) {
	let dir = TmpDir::new("client_conn_union", "anna");
	let mut anna = Journal::open(&*dir)
		.unwrap()
		.signed_by(Arc::new(DeviceKey::mint()))
		.as_user("anna");
	anna
		.push("chunks/babab_dabab/value", "# Packing list\n", None)
		.unwrap();
	let entry = anna.iter().next().unwrap().clone();
	assert!(
		entry.signed_by().is_some(),
		"self-verifying before it rides"
	);
	(dir, entry)
}

#[test]
fn annas_write_rides_johns_pocket_home() {
	// Anna wrote at the campsite Pi. John's phone picks the write up,
	// offers it at home, delivers it, and clears it.
	let (_anna_dir, entry) = annas_entry();
	let dir = TmpDir::new("client_conn_union", "pocket");
	let mut john = Journal::open(&*dir).unwrap().as_user("john");
	let mut home = FakeHome {
		hands_out: vec![Carried {
			user: "anna".into(),
			entry,
		}],
		..Default::default()
	};

	// Pickup: her write comes aboard, counted apart and never his.
	assert_eq!(john.carried_count(), 0);
	let mut dataset = String::new();
	let offer = Offer {
		dataset: String::new(),
		held: john.held(),
	};
	let (failed, value) =
		home.answer(UNION_PICKUP, &serde_json::to_string(&offer).unwrap());
	picked_up(failed, &value, &mut john, &mut dataset);
	assert_eq!(john.carried_count(), 1);
	assert_eq!(john.pending_count(), 0, "her write is not John's promise");
	assert!(
		john.tail("anna")[0].signed_by().is_some(),
		"and the proof rode verbatim"
	);

	// Deliver: the pen lacks it, takes it, and the pocket empties.
	let offer = Offer {
		dataset: dataset.clone(),
		held: john.held(),
	};
	let (failed, value) = home.answer(UNION_OFFER, &serde_json::to_string(&offer).unwrap());
	let cargo = offered(failed, &value, &mut john, &dataset).expect("the pen lacks it");
	let (failed, value) = home.answer(UNION_CARGO, &serde_json::to_string(&cargo).unwrap());
	delivered(failed, &value, &mut john);
	assert_eq!(john.carried_count(), 0);
	assert_eq!(home.taken.len(), 1);
	assert!(
		home.taken[0].entry.signed_by().is_some(),
		"the pen got the proof, not the pocket's word"
	);
}

#[test]
fn a_refused_landing_clears_nothing_and_survives_a_reopen() {
	let (_anna_dir, entry) = annas_entry();
	let held = Held::new("anna", &entry.op);
	let dir = TmpDir::new("client_conn_union", "refused");
	let mut john = Journal::open(&*dir).unwrap().as_user("john");
	john.accept("anna", &entry).unwrap();
	let mut home = FakeHome {
		refuses: [held].into_iter().collect(),
		..Default::default()
	};

	pocket_round(&mut john, &mut home);
	assert!(home.taken.is_empty());
	assert_eq!(john.carried_count(), 1, "a refusal clears nothing");

	// kill -9, then a restart: the journal is a real file
	drop(john);
	let john = Journal::open(&*dir).unwrap();
	assert_eq!(john.carried_count(), 1, "and the wedge is still visible");
}

#[test]
fn what_the_owner_already_applied_clears_without_the_entry_crossing() {
	// Anna came home through her own door; John's pocket still holds its
	// copy. The pen answers `known`, and the entry clears on its id alone.
	let (_anna_dir, entry) = annas_entry();
	let dir = TmpDir::new("client_conn_union", "known");
	let mut john = Journal::open(&*dir).unwrap().as_user("john");
	john.accept("anna", &entry).unwrap();
	let mut home = FakeHome {
		seen: [Held::new("anna", &entry.op)].into_iter().collect(),
		..Default::default()
	};

	pocket_round(&mut john, &mut home);
	assert_eq!(john.carried_count(), 0, "cleared for free");
	assert!(home.taken.is_empty(), "nothing but the id crossed");
}

#[test]
fn a_fenced_box_leaves_the_pocket_untouched() {
	let (_anna_dir, entry) = annas_entry();
	let dir = TmpDir::new("client_conn_union", "fenced");
	let mut john = Journal::open(&*dir).unwrap().as_user("john");
	john.accept("anna", &entry).unwrap();
	let mut home = FakeHome {
		fenced: Some("The pen for 'home/chunk' lives elsewhere; ask there.".into()),
		..Default::default()
	};

	pocket_round(&mut john, &mut home);
	assert_eq!(john.carried_count(), 1, "nothing moved, nothing was lost");
}

#[test]
fn a_carried_write_never_moves_the_pending_count() {
	let (_anna_dir, entry) = annas_entry();
	let dir = TmpDir::new("client_conn_union", "pending");
	let mut john = Journal::open(&*dir).unwrap().as_user("john");
	john.push("chunks/zulab_babad/value", "mine", None).unwrap();
	john.accept("anna", &entry).unwrap();

	let (tx, mut rx) = mpsc::unbounded_channel();
	publish_pending(&john, &tx);
	match rx.try_recv() {
		Ok(Event::Pending { count, .. }) => {
			assert_eq!(count, 1, "his own, and only his own")
		},
		other => panic!("expected a Pending event, got {other:?}"),
	}
}

// ── the freshness exchange (D5–D7), against canned answers ──────────

use crate::envelope::Envelope;

#[test]
fn a_carried_head_clears_the_journal_and_seals_the_tail() {
	let dir = TmpDir::new("client_conn_union", "registers_head");
	let mut john = Journal::open(dir.join("j")).unwrap().as_user("john");
	let mut pocket = Pocket::open(dir.join("pocket")).unwrap();
	let cleared = john.push("chunks/a/value", "1", None).unwrap();
	let sealed = john.push("chunks/b/value", "2", None).unwrap();
	john.ack(&sealed, Outcome::Created, Some(4)).unwrap();
	assert_eq!((john.pending_count(), john.awaiting_count()), (1, 1));

	let bundle = serde_json::json!({
		"node": "home",
		"heads": [{
			"head": {"dataset": "home/chunk", "seq": 5,
							 "applied": {"ops": {"john": [cleared]}}},
			"node": "aa", "sig": "bb",
		}],
	});
	let news = registered(
		false,
		&bundle.to_string(),
		&mut john,
		Some(&mut pocket),
		"home/chunk",
	);
	assert!(news.token.is_none() && news.blobs.is_none());
	// The applied-set cleared the queue; the sequence retired the tail.
	assert_eq!((john.pending_count(), john.awaiting_count()), (0, 0));
	// …and the head rides on in the pocket, for the next box.
	assert_eq!(pocket.heads().len(), 1);
}

#[test]
fn a_token_envelope_opens_and_receipts_ride_on() {
	let dir = TmpDir::new("client_conn_union", "registers_token");
	let key = Arc::new(DeviceKey::mint());
	let mut john = Journal::open(dir.join("j"))
		.unwrap()
		.as_user("john")
		.signed_by(key.clone());
	let mut pocket = Pocket::open(dir.join("pocket")).unwrap();
	let until = now_secs() + 1000;
	let sealed =
		Envelope::seal("kajad", key.public(), "token", b"v4.public.fresh", until).unwrap();
	let bundle = serde_json::json!({"node": "home", "envelopes": [sealed]});
	let news = registered(
		false,
		&bundle.to_string(),
		&mut john,
		Some(&mut pocket),
		"home/chunk",
	);
	assert_eq!(news.token.as_deref(), Some("v4.public.fresh"));
	// The receipt is what clears every other carrier's copy.
	assert_eq!(pocket.handout(now_secs()).received, vec![
		"kajad".to_string()
	]);
}

#[test]
fn the_blobs_leg_moves_only_what_was_wanted_and_stops_carrying_what_landed() {
	let dir = TmpDir::new("client_conn_union", "registers_blobs");
	let mut john = Journal::open(dir.join("j")).unwrap().as_user("john");
	let mut pocket = Pocket::open(dir.join("pocket")).unwrap();
	let addr = |fill: u8| hex::encode([fill; 32]);
	let blob = |fill: u8| crate::pocket::Blob {
		address: addr(fill),
		b64: {
			use base64::prelude::{BASE64_STANDARD, Engine};
			BASE64_STANDARD.encode(vec![fill; 64])
		},
	};
	// Carrying two blobs, picked up somewhere better stocked.
	pocket
		.absorb(
			&Bundle {
				blobs: vec![blob(1), blob(2)],
				..Default::default()
			},
			now_secs(),
		)
		.unwrap();
	// The node wants one of them.
	let bundle = serde_json::json!({"node": "pi", "wants": [addr(1)]});
	let news = registered(
		false,
		&bundle.to_string(),
		&mut john,
		Some(&mut pocket),
		"home/chunk",
	);
	let leg = news.blobs.expect("one wanted blob rides");
	assert_eq!(leg.blobs.len(), 1);
	assert_eq!(leg.blobs[0].address, addr(1));
	// The node answers `taken`, and the pocket stops carrying it.
	let answer = serde_json::json!({"taken": [addr(1)]});
	blobs_taken(false, &answer.to_string(), Some(&mut pocket));
	let carrying = pocket.handout(now_secs()).carrying;
	assert_eq!(carrying, vec![addr(2)]);
}

#[test]
fn an_expiring_token_asks_once_and_a_fresh_one_never_asks() {
	use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine};
	let dir = TmpDir::new("client_conn_union", "registers_ask");
	let key = Arc::new(DeviceKey::mint());
	let john = Journal::open(dir.join("j"))
		.unwrap()
		.as_user("john")
		.signed_by(key.clone());
	let mut pocket = Pocket::open(dir.join("pocket")).unwrap();
	let token_until = |secs: u64| {
		let claims = serde_json::json!({"exp": rfc3339_of(secs)}).to_string();
		let mut bytes = claims.into_bytes();
		bytes.extend_from_slice(&[0u8; 64]);
		format!("v4.public.{}", BASE64_URL_SAFE_NO_PAD.encode(bytes))
	};
	// Plenty of life left: no request rides.
	let fresh = token_until(now_secs() + 30 * 24 * 3600);
	let out = registers_handout(&mut pocket, &john, Some(&fresh), "tale.box");
	assert!(out.requests.is_empty());
	// Near the cliff: exactly one request, signed by this device, and a
	// second handout doesn't stack another.
	let dying = token_until(now_secs() + 3600);
	let out = registers_handout(&mut pocket, &john, Some(&dying), "tale.box");
	assert_eq!(out.requests.len(), 1);
	assert_eq!(out.requests[0].user, "john");
	assert_eq!(out.requests[0].host, "tale.box");
	assert!(out.requests[0].verified());
	let again = registers_handout(&mut pocket, &john, Some(&dying), "tale.box");
	assert_eq!(again.requests.len(), 1, "asked once, not per connect");
}

/// The home door's clock: a day-long session asks at noon, a week-long
/// one two days out, and one past its cliff is the most due of all.
#[test]
fn a_session_asks_at_half_life_and_never_later_than_two_days_out() {
	use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine};
	let day = 24 * 3600;
	assert_eq!(refresh_ahead(Some(day)), 12 * 3600);
	assert_eq!(refresh_ahead(Some(7 * day)), 2 * day);
	assert_eq!(refresh_ahead(None), 2 * day);
	let token = |iat: u64, exp: u64| {
		let claims = serde_json::json!({
			"user": "john", "iat": rfc3339_of(iat), "exp": rfc3339_of(exp),
		})
		.to_string();
		let mut bytes = claims.into_bytes();
		bytes.extend_from_slice(&[0u8; 64]);
		format!("v4.public.{}", BASE64_URL_SAFE_NO_PAD.encode(bytes))
	};
	let minted = 1_786_276_800;
	let daily = token(minted, minted + day);
	assert!(!due(&daily, minted + 11 * 3600), "morning: plenty left");
	assert!(due(&daily, minted + 13 * 3600), "afternoon: ask");
	assert!(due(&daily, minted + 2 * day), "yesterday's: most of all");
	let weekly = token(minted, minted + 7 * day);
	assert!(!due(&weekly, minted + 4 * day));
	assert!(due(&weekly, minted + 6 * day));
	assert!(!due("not a token", minted));

	// Who asks: the journal's name once whoami said it, the token's
	// before — and nobody without a key to sign with.
	let dir = TmpDir::new("client_conn", "asker");
	let nameless = Journal::open(dir.join("a")).unwrap();
	assert!(Renewal::asker(&nameless, Some(&daily)).is_none());
	let key = Arc::new(DeviceKey::mint());
	let keyed = Journal::open(dir.join("b")).unwrap().signed_by(key.clone());
	assert_eq!(
		Renewal::asker(&keyed, Some(&daily))
			.map(|(_, u)| u)
			.as_deref(),
		Some("john")
	);
	assert!(Renewal::asker(&keyed, None).is_none());
	let named = keyed.as_user("anna");
	assert_eq!(
		Renewal::asker(&named, None).map(|(_, u)| u).as_deref(),
		Some("anna")
	);
}

/// RFC3339 the way auth writes it, for the parser test.
fn rfc3339_of(secs: u64) -> String {
	// Round-trip through our own parser's arithmetic, verified against a
	// couple of known instants in `the_token_clock_reads_rfc3339`.
	let days = secs / 86_400;
	let (mut y, mut rest) = (1970u64, days);
	loop {
		let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
		let len = if leap { 366 } else { 365 };
		if rest < len {
			break;
		}
		rest -= len;
		y += 1;
	}
	let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
	let months = [
		31,
		if leap { 29 } else { 28 },
		31,
		30,
		31,
		30,
		31,
		31,
		30,
		31,
		30,
		31,
	];
	let mut m = 0;
	while rest >= months[m] {
		rest -= months[m];
		m += 1;
	}
	format!(
		"{y:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
		m + 1,
		rest + 1,
		secs % 86_400 / 3_600,
		secs % 3_600 / 60,
		secs % 60
	)
}

#[test]
fn the_token_clock_reads_rfc3339() {
	assert_eq!(secret::rfc3339_secs("1970-01-01T00:00:00Z"), Some(0));
	assert_eq!(
		secret::rfc3339_secs("2026-08-09T12:00:00Z"),
		Some(1_786_276_800)
	);
	assert_eq!(
		secret::rfc3339_secs("2026-08-09T12:00:00.123456Z"),
		Some(1_786_276_800),
		"fractional seconds are noise here"
	);
	assert_eq!(
		secret::rfc3339_secs("2026-08-09T12:00:00+00:00"),
		Some(1_786_276_800)
	);
	assert_eq!(secret::rfc3339_secs("not a date"), None);
	// And our test-side formatter agrees with the parser.
	assert_eq!(rfc3339_of(1_786_276_800), "2026-08-09T12:00:00Z");
}

// ── the whole loop, against a fake node over an in-memory wire ───────
//
// docs/net_testing.md's second catch, pinned at the cheap layer: the
// connector seam ([`Config::connector`]) hands `run` a websocket over a
// duplex pipe, the far half plays the node, and paused time makes the
// 30 s reply timeout free. The lane's twin scenarios are
// web/e2e/shell_weather.test.js's "the sky clears" and "flapping door".

use std::sync::atomic::{AtomicUsize, Ordering};

use tokio_tungstenite::tungstenite::protocol::Role;

/// What the fake node's weather does with one incoming write
enum Answer {
	/// Applied and answered, the ordinary way
	Now,
	/// Applied, but the answer is lost in a silence for this long
	After(Duration),
	/// The frame itself died on the wire: never applied, never answered
	Dropped,
}

/// A node that applies each op id exactly once — chunk's dedupe, in two
/// Vecs — and pings every 20 s, so the wire never reads as *silent*:
/// these silences are stalls, and must not lean on the reconnect path.
#[derive(Default)]
struct FakeNode {
	/// Every journaled write that reached it, in order
	received: std::sync::Mutex<Vec<String>>,
	/// First receipts only: what actually landed
	applied: std::sync::Mutex<Vec<String>>,
}

impl FakeNode {
	fn ops_received(&self) -> Vec<String> { self.received.mlock().clone() }
	fn ops_applied(&self) -> Vec<String> { self.applied.mlock().clone() }
}

/// Plays the node's half of one session: answers journaled writes per
/// `weather`, dedupes on the op id, pings on the node's cadence.
async fn serve(
	node: Arc<FakeNode>,
	ws: WebSocketStream<tokio::io::DuplexStream>,
	mut weather: impl FnMut(&str) -> Answer,
) {
	let (mut tx, mut rx) = ws.split();
	let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Message>();
	let mut ping = time::interval(PING_EVERY);
	loop {
		tokio::select! {
			m = rx.next() => {
				let Some(Ok(m)) = m else { break };
				let Message::Text(t) = m else { continue };
				let Some(m) = proto::from_text(&t) else { continue };
				let Some(op) = m.op.clone() else { continue };
				node.received.mlock().push(op.clone());
				let answer = weather(&op);
				if matches!(answer, Answer::Dropped) {
					continue;
				}
				let mut applied = node.applied.mlock();
				let duplicate = applied.contains(&op);
				if !duplicate {
					applied.push(op.clone());
				}
				drop(applied);
				let outcome = if duplicate {
					Outcome::Duplicate
				} else {
					Outcome::Created
				};
				let reply = SocketMessage {
					id: m.id,
					_type: Some(MessageType::Ok),
					resource: m.resource.clone(),
					value: Some(
						serde_json::json!({
							"outcome": outcome,
							"id": m.resource.split('/').nth(1),
						})
						.to_string(),
					),
					..Default::default()
				};
				let frame = Message::Text(proto::to_text(&reply).into());
				match answer {
					Answer::Now => { out_tx.send(frame).ok(); },
					Answer::After(wait) => {
						let out_tx = out_tx.clone();
						tokio::spawn(async move {
							time::sleep(wait).await;
							out_tx.send(frame).ok();
						});
					},
					Answer::Dropped => unreachable!("handled above"),
				}
			},
			_ = ping.tick() => {
				if tx.send(Message::Ping(vec![].into())).await.is_err() {
					break;
				}
			},
			Some(frame) = out_rx.recv() => {
				if tx.send(frame).await.is_err() {
					break;
				}
			},
		}
	}
}

/// A connector answering every dial with a websocket over an in-memory
/// pipe; the node's half arrives on `doors`, and `dials` counts how many
/// times the wire was re-dialed — these pins recover *without* one.
fn pipe_door(
	doors: mpsc::UnboundedSender<WebSocketStream<tokio::io::DuplexStream>>,
	dials: Arc<AtomicUsize>,
) -> TestConnector {
	pipe_door_with(doors, move |_token| {
		dials.fetch_add(1, Ordering::SeqCst);
	})
}

/// [`pipe_door`], telling `on_dial` the token each dial rode in on —
/// the way to see which session a fresh cookie reached.
fn pipe_door_with(
	doors: mpsc::UnboundedSender<WebSocketStream<tokio::io::DuplexStream>>,
	on_dial: impl Fn(Option<String>) + Send + Sync + 'static,
) -> TestConnector {
	pipe_door_sized(doors, on_dial, 1 << 20)
}

/// [`pipe_door`] over a wire that holds only `bytes` each way before
/// the other side must read — a real socket once the node has stopped
/// reading, scaled down so a few hundred frames are enough to fill it.
fn narrow_pipe_door(
	doors: mpsc::UnboundedSender<WebSocketStream<tokio::io::DuplexStream>>,
	dials: Arc<AtomicUsize>,
	bytes: usize,
) -> TestConnector {
	pipe_door_sized(
		doors,
		move |_token| {
			dials.fetch_add(1, Ordering::SeqCst);
		},
		bytes,
	)
}

/// The pipe behind every door above: `bytes` of buffer per direction.
fn pipe_door_sized(
	doors: mpsc::UnboundedSender<WebSocketStream<tokio::io::DuplexStream>>,
	on_dial: impl Fn(Option<String>) + Send + Sync + 'static,
	bytes: usize,
) -> TestConnector {
	TestConnector(Arc::new(move |token| {
		let doors = doors.clone();
		on_dial(token);
		Box::pin(async move {
			let (ours, theirs) = tokio::io::duplex(bytes);
			let ours =
				WebSocketStream::from_raw_socket(Stream::Test(ours), Role::Client, None).await;
			let theirs = WebSocketStream::from_raw_socket(theirs, Role::Server, None).await;
			doors
				.send(theirs)
				.map_err(|_| "the test hung up".to_string())?;
			Ok(ours)
		})
	}))
}

/// One core against the pipe: text frames, no whoami/seal/union legs (a
/// secondary connection), so the fake only ever speaks the op resource.
fn pipe_cfg(connector: TestConnector) -> Config {
	Config {
		brotli: false,
		primary: false,
		connector: Some(connector),
		..cfg("http://home.test")
	}
}

/// **A read that races the dial is answered `Offline`** — the window a
/// phone's resume road lands in, and the reason the page needs an edge for
/// the wire actually coming back.
///
/// The shell resumes the webview and, in the same breath, pokes a wire a
/// freeze left silent and dials again (`app/src-tauri/src/lib.rs`'s mobile
/// `Resumed` arm → `Handle::poke` → this session's `WIRE_SILENT` arm). The
/// page's resume edge fires then, so the read it sends — every open read, its
/// own value and all (`web/common/stores/socket.ts::refresh`) — is answered
/// *here*: there is no wire yet, and waiting out a handshake would blow the
/// UI's budget for something the cache can answer at once.
///
/// What the app does with that answer is `app/src-tauri/src/commands.rs::read`
/// (`Offline` is in its `unreachable` list, so the core's last-known view is
/// served), and a view from before the freeze re-held as the truth is a chat
/// frozen mid-answer. So the page asks again when the wire's own state leaves
/// `offline` (`web/common/stores/wire_back.test.js`, `docs/tavla_sync.md`
/// rule 3) — and this is the client's half of that road: a dial that never
/// answers is the extreme of the race, and the one a test can stand still in.
#[tokio::test]
async fn a_read_racing_the_dial_is_answered_offline() {
	let dir = TmpDir::new("client_conn", "dial_race");
	let journal = Journal::open(&*dir).unwrap();
	// A door that never opens: this whole cell is inside the dial.
	let out = TestConnector(Arc::new(|_token| {
		Box::pin(std::future::pending::<
			Result<WebSocketStream<Stream>, String>,
		>())
	}));
	let (handle, _events) = spawn(pipe_cfg(out), Some("tok".into()), journal);

	let answer = handle
		.request("conversations/deep_mokur", Some("{\"limit\":40}"))
		.await;
	assert_eq!(
		answer,
		Err("Offline".into()),
		"a read with no wire is the cache's moment, not a hang"
	);
}

/// The lane's "the sky clears": a write whose frame dies in a *short*
/// silence — pings still flowing, so `WIRE_SILENT` never fires and no
/// reconnect ever comes — goes again after `REPLY_TIMEOUT` and lands,
/// on the same wire.
#[tokio::test(start_paused = true)]
async fn a_write_lost_in_a_short_silence_goes_again_and_lands() {
	let dir = TmpDir::new("client_conn", "stall");
	let mut journal = Journal::open(&*dir).unwrap();
	let op = journal
		.push("chunks/babab_dabab/value", "\"# Note\"", None)
		.unwrap();

	let node = Arc::new(FakeNode::default());
	let (doors_tx, mut doors) = mpsc::unbounded_channel();
	let dials = Arc::new(AtomicUsize::new(0));
	let (_handle, mut ev_rx) = spawn(
		pipe_cfg(pipe_door(doors_tx, dials.clone())),
		Some("tok".into()),
		journal,
	);
	let door = doors.recv().await.expect("one dial");
	{
		// The silence: the first frame dies on the wire, everything after
		// is answered — and the pings never stop
		let mut first = true;
		tokio::spawn(serve(node.clone(), door, move |_op| {
			if std::mem::take(&mut first) {
				Answer::Dropped
			} else {
				Answer::Now
			}
		}));
	}

	let acked = time::timeout(Duration::from_secs(600), async {
		loop {
			if let Event::Acked { op, outcome, .. } =
				ev_rx.recv().await.expect("the core is alive")
			{
				break (op, outcome);
			}
		}
	})
	.await
	.expect("the op landed without a reconnect");
	assert_eq!(acked, (op.clone(), Outcome::Created));
	assert_eq!(
		node.ops_received(),
		vec![op.clone(), op],
		"sent, then sent again"
	);
	assert_eq!(dials.load(Ordering::SeqCst), 1, "the same wire, no redial");
}

/// The lane's "flapping door": a burst whose middle answer is lost and
/// only wanders in late must end acked once each and applied once each
/// — the client-minted op id is what folds the re-send and the late
/// reply into one landing.
#[tokio::test(start_paused = true)]
async fn a_flapped_burst_lands_exactly_once_each() {
	let dir = TmpDir::new("client_conn", "flap");
	let mut journal = Journal::open(&*dir).unwrap();
	let ops: Vec<String> = (0..3)
		.map(|i| {
			journal
				.push(
					&format!("chunks/{}/value", proto::mint_op()),
					&format!("\"{i}\""),
					None,
				)
				.unwrap()
		})
		.collect();

	let node = Arc::new(FakeNode::default());
	let (doors_tx, mut doors) = mpsc::unbounded_channel();
	let dials = Arc::new(AtomicUsize::new(0));
	let (_handle, mut ev_rx) = spawn(
		pipe_cfg(pipe_door(doors_tx, dials.clone())),
		Some("tok".into()),
		journal,
	);
	let door = doors.recv().await.expect("one dial");
	{
		// The flap: the middle write is applied, but its answer is lost
		// in a silent half and only wanders in 40 s later — after the
		// client has given up on it and sent the op again
		let silent = ops[1].clone();
		let mut lost_once = false;
		tokio::spawn(serve(node.clone(), door, move |op| {
			if op == silent && !std::mem::replace(&mut lost_once, true) {
				Answer::After(Duration::from_secs(40))
			} else {
				Answer::Now
			}
		}));
	}

	// Every op acks…
	let mut acked: Vec<(String, Outcome)> = Vec::new();
	time::timeout(Duration::from_secs(600), async {
		while acked.len() < ops.len() {
			if let Event::Acked { op, outcome, .. } =
				ev_rx.recv().await.expect("the core is alive")
			{
				acked.push((op, outcome));
			}
		}
	})
	.await
	.unwrap_or_else(|_| panic!("only {acked:?} landed"));
	// …exactly once: give the late reply time to wander in, then look
	// for a second ack that must never come
	time::sleep(Duration::from_secs(60)).await;
	while let Ok(e) = ev_rx.try_recv() {
		assert!(!matches!(e, Event::Acked { .. }), "a second ack: {e:?}");
	}
	for op in &ops {
		assert_eq!(
			acked.iter().filter(|(o, _)| o == op).count(),
			1,
			"{acked:?}"
		);
	}

	// The middle one went twice and landed once; the dedupe answered
	// the re-send honestly
	assert_eq!(node.ops_applied(), ops, "each applied exactly once");
	assert_eq!(
		node.ops_received().iter().filter(|o| **o == ops[1]).count(),
		2,
		"the lost answer's op went again: {:?}",
		node.ops_received()
	);
	assert_eq!(
		acked.iter().find(|(o, _)| o == &ops[1]).unwrap().1,
		Outcome::Duplicate
	);
	assert_eq!(dials.load(Ordering::SeqCst), 1, "the same wire, no redial");
}

/// CLIENT-2 (P8): a reunion's queue meets a node that answers each
/// frame before it reads the next (`common::socket`'s loop; `serve`
/// above has the same shape). A drain that fires the whole queue
/// without reading fills the node's send buffer with replies nobody
/// takes; the node blocks on one and stops reading; the client blocks
/// on its own next send — write against write, forever, on a wire that
/// is not silent, so nothing times out. The pipe here holds 8 KiB each
/// way, so three hundred notes are plenty to show it; a real socket
/// buffer is bigger, and a stage's accumulated carry is too.
#[tokio::test(start_paused = true)]
async fn a_reunion_of_a_few_hundred_notes_drains_through_a_narrow_wire() {
	let dir = TmpDir::new("client_conn", "narrow");
	let mut journal = Journal::open(&*dir).unwrap();
	let ops: Vec<String> = (0..300)
		.map(|i| {
			journal
				.push(
					&format!("chunks/{}/value", proto::mint_op()),
					&format!("\"# Note {i}\""),
					None,
				)
				.unwrap()
		})
		.collect();

	let node = Arc::new(FakeNode::default());
	let (doors_tx, mut doors) = mpsc::unbounded_channel();
	let dials = Arc::new(AtomicUsize::new(0));
	let (_handle, mut ev_rx) = spawn(
		pipe_cfg(narrow_pipe_door(doors_tx, dials.clone(), 8 << 10)),
		Some("tok".into()),
		journal,
	);
	let door = doors.recv().await.expect("one dial");
	tokio::spawn(serve(node.clone(), door, |_op| Answer::Now));

	let mut acked = 0;
	time::timeout(Duration::from_secs(600), async {
		while acked < ops.len() {
			if let Event::Acked { .. } = ev_rx.recv().await.expect("the core is alive") {
				acked += 1;
			}
		}
	})
	.await
	.unwrap_or_else(|_| panic!("the drain wedged: {acked} of {} acked", ops.len()));
	assert_eq!(
		node.ops_applied(),
		ops,
		"each landed exactly once, in order"
	);
	assert_eq!(dials.load(Ordering::SeqCst), 1, "the same wire, no redial");
}

/// DACRU-2a (P7): a door that accepts and never answers must not hold
/// the caller forever — under dacru's single-threaded FUSE dispatch that
/// was the whole mount frozen. The answer is read through one idle
/// deadline, so a stalled peer is an error within it.
#[tokio::test]
async fn a_door_that_accepts_and_never_answers_errors_within_the_deadline() {
	let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
	let port = listener.local_addr().unwrap().port();
	// Accepts, then sits on the connection until the test is over
	let (keep_tx, keep_rx) = std::sync::mpsc::channel::<()>();
	std::thread::spawn(move || {
		let held = listener.accept().ok();
		keep_rx.recv().ok();
		drop(held);
	});
	let c = cfg(&format!("http://127.0.0.1:{port}"));
	let mut stream = open(&c.target).await.expect("the dial itself is fine");
	stream.write_all(b"GET /x HTTP/1.1\r\n\r\n").await.unwrap();
	let idle = Duration::from_millis(300);
	let t0 = std::time::Instant::now();
	let mut raw = Vec::new();
	let err = read_answer(&mut stream, &mut raw, "127.0.0.1", idle)
		.await
		.expect_err("nobody answered: say so");
	assert!(err.contains("went quiet"), "{err}");
	assert!(
		t0.elapsed() < idle * 4,
		"the deadline is the bound: {:?}",
		t0.elapsed()
	);
	drop(keep_tx);
}

/// The class, not the instance: every hand-rolled helper reads its
/// answer through [`read_answer`] — a bare `read_to_end` anywhere in
/// this file would be a deadline-free wait creeping back in.
#[test]
fn every_http_helper_reads_through_the_idle_deadline() {
	let src = include_str!("http.rs");
	// Spelled in two halves so this line doesn't count itself
	let call = concat!("read_to_", "end(");
	let bare = src
		.lines()
		.filter(|l| l.contains(call) && !l.trim_start().starts_with("//"))
		.count();
	assert_eq!(bare, 0, "a read_to_end without a deadline");
	// The call shape, not the constant: `send_body_at` sizes its deadline to the
	// work it asked for (`upload_timeout`), and says so at its own doc — what
	// must not vary is that the read goes through `read_answer` at all.
	let through = "read_answer(&mut stream, &mut raw, &host, ";
	assert_eq!(
		src.matches(through).count(),
		4,
		"login, delete_json, send_body, get_raw"
	);
}

/// The home door's `/auth/refresh` on a real port: reads the signed
/// request, holds its answer until the test says `go`, then seals
/// `token` to the device that asked. `asks` counts what reached it.
async fn refresh_door(
	listener: tokio::net::TcpListener,
	token: &'static str,
	asks: Arc<AtomicUsize>,
	mut go: mpsc::UnboundedReceiver<()>,
) {
	while let Ok((mut stream, _)) = listener.accept().await {
		asks.fetch_add(1, Ordering::SeqCst);
		// The head, then exactly content-length bytes of body
		let mut raw = Vec::new();
		let mut chunk = [0u8; 4096];
		let body = loop {
			let n = stream.read(&mut chunk).await.unwrap();
			if n == 0 {
				break None;
			}
			raw.extend_from_slice(&chunk[..n]);
			let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
				continue;
			};
			let head = String::from_utf8_lossy(&raw[..at]).to_ascii_lowercase();
			let len: usize = head
				.lines()
				.find_map(|l| l.strip_prefix("content-length:"))
				.and_then(|v| v.trim().parse().ok())
				.unwrap_or(0);
			while raw.len() < at + 4 + len {
				let n = stream.read(&mut chunk).await.unwrap();
				if n == 0 {
					break;
				}
				raw.extend_from_slice(&chunk[..n]);
			}
			break Some(raw[at + 4..at + 4 + len].to_vec());
		};
		let request: MintRequest =
			serde_json::from_slice(&body.expect("a request body")).unwrap();
		assert!(request.verified(), "the ask is signed by the device");
		if go.recv().await.is_none() {
			break;
		}
		let envelope = Envelope::seal(
			&request.id,
			&request.device,
			"token",
			token.as_bytes(),
			request.until_secs,
		)
		.expect("a device key to seal to");
		let json = serde_json::to_string(&envelope).unwrap();
		let reply = format!(
			"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
			 connection: close\r\n\r\n{json}",
			json.len()
		);
		stream.write_all(reply.as_bytes()).await.unwrap();
		stream.shutdown().await.ok();
	}
}

/// A node that downgraded the cookie: answers the whoami probe as
/// `public`, pings on its cadence, ignores the rest — and hangs up when
/// the test says so, the socket dying under the session.
async fn serve_as_nobody(
	ws: WebSocketStream<tokio::io::DuplexStream>,
	hangup: oneshot::Receiver<()>,
) {
	let (mut tx, mut rx) = ws.split();
	let mut ping = time::interval(PING_EVERY);
	tokio::pin!(hangup);
	loop {
		tokio::select! {
			m = rx.next() => {
				let Some(Ok(m)) = m else { break };
				let Message::Text(t) = m else { continue };
				let Some(m) = proto::from_text(&t) else { continue };
				if m.resource != "user" {
					continue;
				}
				let reply = SocketMessage {
					id: m.id,
					_type: Some(MessageType::Ok),
					resource: m.resource,
					value: Some(r#"{"user":"public"}"#.into()),
					..Default::default()
				};
				if tx.send(Message::Text(proto::to_text(&reply).into())).await.is_err() {
					break;
				}
			},
			_ = ping.tick() => {
				if tx.send(Message::Ping(vec![].into())).await.is_err() {
					break;
				}
			},
			_ = &mut hangup => break,
		}
	}
}

/// CLIENT-4: the socket dies between the ask at the home door and its
/// answer. The answer is the renewal's, not the session's: the next
/// session uses it — one ask, nothing said about being signed out
/// while it's on its way, and no `REFRESH_RETRY` sat out for a token
/// that already arrived.
#[tokio::test]
async fn a_renewal_answered_after_its_session_died_is_the_next_sessions() {
	use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine};
	let dir = TmpDir::new("client_conn", "renewal_outlives_session");
	let key = Arc::new(DeviceKey::mint());
	let journal = Journal::open(&*dir).unwrap().signed_by(key.clone());
	// The home door's refresh, on a real port; its answer waits for `go`
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let port = listener.local_addr().unwrap().port();
	let asks = Arc::new(AtomicUsize::new(0));
	let (go, go_rx) = mpsc::unbounded_channel();
	tokio::spawn(refresh_door(listener, "fresh.token", asks.clone(), go_rx));
	// The node's socket over the pipe, as the primary: the whoami probe runs
	let (doors_tx, mut doors) = mpsc::unbounded_channel();
	let rode = Arc::new(std::sync::Mutex::new(Vec::<Option<String>>::new()));
	let seen = rode.clone();
	let cfg = Config {
		brotli: false,
		primary: true,
		connector: Some(pipe_door_with(doors_tx, move |token| {
			seen.mlock().push(token);
		})),
		..cfg(&format!("http://127.0.0.1:{port}"))
	};
	// John's cookie, run out overnight: the node downgrades it to nobody
	let stale = {
		let claims =
			serde_json::json!({"user": "john", "exp": rfc3339_of(now_secs() - 3600)})
				.to_string();
		let mut bytes = claims.into_bytes();
		bytes.extend_from_slice(&[0u8; 64]);
		format!("v4.public.{}", BASE64_URL_SAFE_NO_PAD.encode(bytes))
	};
	let (handle, mut ev_rx) = spawn(cfg, Some(stale), journal);
	let within = Duration::from_secs(5);
	let mut said = Vec::new();

	// Session one: nobody, so the core asks the door — then the socket
	// dies under it
	let door = doors.recv().await.expect("the first dial");
	let (hangup, hangup_rx) = oneshot::channel();
	tokio::spawn(serve_as_nobody(door, hangup_rx));
	time::timeout(within, async {
		while asks.load(Ordering::SeqCst) == 0 {
			time::sleep(Duration::from_millis(5)).await;
		}
	})
	.await
	.expect("the door was asked");
	hangup.send(()).unwrap();
	time::timeout(within, async {
		loop {
			let ev = ev_rx.recv().await.expect("the core is alive");
			let lost = matches!(&ev, Event::Status(Status::Offline(why)) if why.starts_with("Connection lost"));
			said.push(ev);
			if lost {
				break;
			}
		}
	})
	.await
	.expect("the session ended");
	// The backoff, skipped: the app came to the foreground
	handle.poke();

	// Session two, same stale cookie, same answer from the node — and
	// now the door answers the ask the first session made
	let door = doors.recv().await.expect("the second dial");
	let (_keep, hangup_rx) = oneshot::channel();
	tokio::spawn(serve_as_nobody(door, hangup_rx));
	go.send(()).unwrap();
	let fresh = time::timeout(within, async {
		loop {
			match ev_rx.recv().await.expect("the core is alive") {
				Event::Token(fresh) => break fresh,
				ev => said.push(ev),
			}
		}
	})
	.await
	.expect("a token that already arrived is used, not sat out");
	assert_eq!(fresh, "fresh.token");
	assert_eq!(
		asks.load(Ordering::SeqCst),
		1,
		"asked once, not per session"
	);
	assert!(
		!said
			.iter()
			.any(|ev| matches!(ev, Event::Status(Status::SignedOut))),
		"nothing to tell anyone while the answer is on its way: {said:?}"
	);
	// …and the next dial rides it
	let _door = doors.recv().await.expect("the third dial");
	assert_eq!(rode.mlock()[2].as_deref(), Some("fresh.token"));
	handle.shutdown();
}

// ── the one-shot verbs' renewal (D10) ────────────────────────────────

/// A saved session for `user`, running out at `exp`.
fn saved_token(data: &Path, user: &str, exp: u64) -> String {
	use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine};
	use secret::TokenStore;
	let claims = serde_json::json!({"user": user, "exp": rfc3339_of(exp)}).to_string();
	let mut bytes = claims.into_bytes();
	bytes.extend_from_slice(&[0u8; 64]);
	let token = format!("v4.public.{}", BASE64_URL_SAFE_NO_PAD.encode(bytes));
	secret::FileToken::new(data.join(TOKEN_FILE))
		.set(&token)
		.unwrap();
	token
}

/// **A session with life left is not renewed** — and not even dialled
/// for. A verb that runs every minute must not ask the door every minute.
#[tokio::test]
async fn a_session_with_life_left_is_the_one_you_send_with() {
	let dir = TmpDir::new("client_conn", "keep_fresh_held");
	let token = saved_token(&dir, "anna", now_secs() + 30 * 24 * 3600);
	// A port nobody is listening on: dialling it at all would fail
	let cfg = cfg("http://127.0.0.1:1");
	assert_eq!(keep_fresh(&cfg, &dir).await.as_deref(), Some(&*token));
	// …and no token at all is no session, not an error
	let empty = TmpDir::new("client_conn", "keep_fresh_none");
	assert_eq!(keep_fresh(&cfg, &empty).await, None);
}

/// **A session at its cliff is renewed at the home door and saved** —
/// the one renewal story a mount, `watch` and every one-shot verb share,
/// so the next verb finds a fresh token instead of asking again.
#[tokio::test]
async fn a_due_session_is_renewed_at_the_door_and_written_down() {
	use secret::TokenStore;
	let dir = TmpDir::new("client_conn", "keep_fresh_renew");
	saved_token(&dir, "john", now_secs().saturating_sub(3600));
	DeviceKey::open(dir.join(DEVICE_KEY_FILE)).unwrap();
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let port = listener.local_addr().unwrap().port();
	let asks = Arc::new(AtomicUsize::new(0));
	let (go, go_rx) = mpsc::unbounded_channel();
	tokio::spawn(refresh_door(listener, "fresh.token", asks.clone(), go_rx));
	go.send(()).unwrap();
	let cfg = cfg(&format!("http://127.0.0.1:{port}"));
	assert_eq!(keep_fresh(&cfg, &dir).await.as_deref(), Some("fresh.token"));
	assert_eq!(asks.load(Ordering::SeqCst), 1, "asked once");
	assert_eq!(
		secret::FileToken::new(dir.join(TOKEN_FILE))
			.get()
			.as_deref(),
		Some("fresh.token"),
		"saved where the next verb looks"
	);
}

/// A renewal the door won't give: the old token rides on — the node is
/// the one who gets to judge it — and the caller hears who and why, once,
/// for its one warm line.
#[tokio::test]
async fn a_renewal_the_door_refuses_leaves_the_old_session_and_says_so() {
	let dir = TmpDir::new("client_conn", "keep_fresh_refused");
	let old = saved_token(&dir, "john", now_secs().saturating_sub(3600));
	DeviceKey::open(dir.join(DEVICE_KEY_FILE)).unwrap();
	let (cfg, _) = media_door(403, "this device isn't enrolled here");
	let mut heard = Vec::new();
	let token = keep_fresh_with(&cfg, &dir, |user, why| {
		heard.push((user.to_owned(), why.to_owned()))
	})
	.await;
	assert_eq!(token.as_deref(), Some(&*old), "the node judges it, not us");
	assert_eq!(heard.len(), 1, "said once: {heard:?}");
	assert_eq!(heard[0].0, "john", "who to sign in as, if it comes to that");
	assert!(
		heard[0].1.contains("isn't enrolled"),
		"the door's own reason: {}",
		heard[0].1
	);
}

// ── the renewal's walk (F4) ───────────────────────────────────────────

/// The sentence a box without auth's pen answers with — `common::fenced`'s
/// `Display`, naming the family's single auth writer. A record whose `auth`
/// names one writer makes every other box refuse to mint, and this is the
/// refusal `auth::refresh` hands back verbatim.
const FENCED: &str =
	"'auth' is owned by 'anna' now; this node serves reads of it and refuses writes";

/// One loopback `/auth/refresh` door: parses each posted [`MintRequest`]
/// (a real box would verify it), keeps them for the asserts, and answers
/// what `reply` says. `None` from `reply` is a wire that never answered.
async fn renew_door(
	reply: impl Fn(&MintRequest) -> Option<(u16, String)> + Send + 'static,
) -> (String, Arc<std::sync::Mutex<Vec<MintRequest>>>) {
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let at = format!("http://{}", listener.local_addr().unwrap());
	let asks = Arc::new(std::sync::Mutex::new(Vec::new()));
	let seen = asks.clone();
	tokio::spawn(async move {
		while let Ok((mut stream, _)) = listener.accept().await {
			let Some(body) = posted(&mut stream).await else {
				continue;
			};
			let Ok(request) = serde_json::from_slice::<MintRequest>(&body) else {
				continue;
			};
			seen.mlock().push(request.clone());
			let Some((status, body)) = reply(&request) else {
				continue;
			};
			let answer = format!(
				"HTTP/1.1 {status} X\r\ncontent-type: application/json\r\n\
				 content-length: {}\r\nconnection: close\r\n\r\n{body}",
				body.len()
			);
			stream.write_all(answer.as_bytes()).await.ok();
			stream.shutdown().await.ok();
		}
	});
	(at, asks)
}

/// The body of one POST, once its head and its whole content-length have
/// arrived; `None` for a connection that hung up first.
async fn posted(stream: &mut tokio::net::TcpStream) -> Option<Vec<u8>> {
	let mut raw = Vec::new();
	let mut chunk = [0u8; 4096];
	loop {
		if let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
			let head = String::from_utf8_lossy(&raw[..at]).to_ascii_lowercase();
			let len: usize = head
				.lines()
				.find_map(|l| l.strip_prefix("content-length:"))
				.and_then(|v| v.trim().parse().ok())?;
			if raw.len() >= at + 4 + len {
				return Some(raw[at + 4..at + 4 + len].to_vec());
			}
		}
		let n = stream.read(&mut chunk).await.ok()?;
		if n == 0 {
			return None;
		}
		raw.extend_from_slice(&chunk[..n]);
	}
}

/// A door that mints: seals `token` to the asking device, the way
/// `auth`'s refresh answers.
fn mints(
	token: &'static str,
) -> impl Fn(&MintRequest) -> Option<(u16, String)> + Send + 'static {
	move |request| {
		let envelope = Envelope::seal(
			&request.id,
			&request.device,
			"token",
			token.as_bytes(),
			request.until_secs,
		)
		.expect("a device key to seal to");
		Some((200, serde_json::to_string(&envelope).unwrap()))
	}
}

/// A client family cell whose record names `boxes` — `(name, at)` pairs,
/// in the BTreeMap order the plan walks — signed for real, the way F3's
/// dial cells build theirs.
fn two_box_cell(tmp: &TmpDir, boxes: &[(&str, &str)]) -> Arc<FamilyCell> {
	fn pen() -> SigningKey { SigningKey::from_bytes(&rand::random()) }
	fn key_of(pen: &SigningKey) -> [u8; 32] { pen.verifying_key().to_bytes() }
	let root = pen();
	let keys: Vec<SigningKey> = boxes.iter().map(|_| pen()).collect();
	let mut body = format!(
		"format = 1\nepoch = 1\nroot = \"ed25519:{}\"\n",
		hex::encode(key_of(&root))
	);
	for ((name, at), key) in boxes.iter().zip(&keys) {
		body.push_str(&format!(
			"\n[boxes.{name}]\nkey = \"ed25519:{}\"\nat = [\"{at}\"]\nroot = false\n\
			 blind = false\nmobile = false\n",
			hex::encode(key_of(key))
		));
	}
	let mut payload = b"talebox-doc-v1".to_vec();
	payload.extend_from_slice(&(body.len() as u32).to_le_bytes());
	payload.extend_from_slice(body.as_bytes());
	let signed = SignedRecord {
		doc: body,
		root: key_of(&root),
		sig: root.sign(&payload).to_bytes(),
	};
	let record = signed.verify(&key_of(&root)).unwrap();
	let store = Store::open(&**tmp).unwrap();
	FamilyCell::from_boot(store, Boot {
		signed,
		record,
		origin: BootOrigin::Source("test".into()),
		behind: Vec::new(),
	})
}

/// A config over `family` standing on `target` — the answering box, first
/// in the plan wherever the memory would have put it.
fn family_cfg(family: Arc<FamilyCell>, target: Target) -> Config {
	Config {
		target,
		stream: "/chunk/stream".into(),
		brotli: false,
		primary: true,
		pocket: None,
		family: Some(family),
		connector: None,
	}
}

/// **The renewal asks the answering box and steps past a refusal** — the
/// single-writer family: the box in hand serves `auth` reads and refuses
/// to mint, naming the writer; the walk lands on the writer and mints
/// there, each box asked exactly once. `last_good` says the writer, and it
/// is still asked second: the box in hand is what gets asked, never a
/// remembered address. The request each door sees names that door.
#[tokio::test]
async fn a_fenced_renewal_steps_to_the_writer_without_spinning() {
	let dir = TmpDir::new("client_conn", "renew_writer");
	let (mint_at, mint_asks) = renew_door(mints("fresh.token")).await;
	let (fenced_at, fenced_asks) = renew_door(|_| Some((401, FENCED.to_string()))).await;
	let family = two_box_cell(&dir, &[("anna", &mint_at), ("zoe", &fenced_at)]);
	let (anna, zoe) = (
		Target::parse(&mint_at).unwrap(),
		Target::parse(&fenced_at).unwrap(),
	);
	family.answered(&anna);
	let cfg = family_cfg(family, zoe.clone());
	let key = DeviceKey::mint();

	assert_eq!(
		refresh(&cfg, &key, "john").await.as_deref(),
		Ok("fresh.token"),
		"the writer minted it"
	);
	let fenced = fenced_asks.mlock();
	let minted = mint_asks.mlock();
	assert_eq!(fenced.len(), 1, "the answering box asked once; no spin");
	assert_eq!(minted.len(), 1, "the writer asked once");
	assert_eq!(
		fenced[0].host, zoe.host,
		"the request named the box it reached"
	);
	assert_eq!(minted[0].host, anna.host, "…and the next its own");
	assert!(fenced[0].verified() && minted[0].verified());
}

/// **No box can mint: the walk ends.** The box in hand is a dead wire — a
/// hop like any other — and the next door refuses by name; each target is
/// tried once, and the last door's sentence is the reason that comes back.
#[tokio::test]
async fn a_renewal_no_box_answers_ends_with_the_last_doors_reason() {
	let dir = TmpDir::new("client_conn", "renew_all_refused");
	let (fenced_at, fenced_asks) = renew_door(|_| Some((401, FENCED.to_string()))).await;
	let dead = Target::parse("http://127.0.0.1:1").unwrap();
	let family = two_box_cell(&dir, &[("anna", &fenced_at), ("zoe", "http://127.0.0.1:1")]);
	let cfg = family_cfg(family, dead);
	let key = DeviceKey::mint();

	let err = refresh(&cfg, &key, "john").await.unwrap_err();
	assert!(err.contains("owned by 'anna' now"), "{err}");
	assert_eq!(fenced_asks.mlock().len(), 1, "asked once; no spin");
}

/// The JSON GET's two shapes of not-here: the node's own 404, and
/// chunk's `403 NotFound` for an id this session has no window on.
/// Neither is an error to carry up — a refusal that *is* one comes back
/// in the node's own words, which is what [`reason`] is for.
#[tokio::test]
async fn a_json_get_reads_not_here_two_ways_and_a_no_in_words() {
	#[derive(Deserialize, Debug, PartialEq)]
	struct Step {
		n: u64,
	}
	let (cfg, asked) = media_door(200, r#"{"n":3}"#);
	assert_eq!(
		get_json::<Step>(&cfg, "/chunk/history/konud_gabov", Some("tok")).await,
		Ok(Some(Step { n: 3 }))
	);
	assert!(
		asked
			.mlock()
			.0
			.starts_with("GET /chunk/history/konud_gabov"),
		"a GET, at the endpoint it was given"
	);
	let (cfg, _) = media_door(404, "");
	assert_eq!(get_json::<Step>(&cfg, "/x", None).await, Ok(None));
	let (cfg, _) = media_door(403, r#""NotFound""#);
	assert_eq!(get_json::<Step>(&cfg, "/x", None).await, Ok(None));
	let (cfg, _) = media_door(403, r#""AuthError""#);
	assert_eq!(
		get_json::<Step>(&cfg, "/x", None).await,
		Err(r#"403: "AuthError""#.into())
	);
	let (cfg, _) = media_door(200, "not json");
	assert!(get_json::<Step>(&cfg, "/x", None).await.is_err());
	// …and the empty POST, for the doors that do something rather than
	// take something
	let (cfg, asked) = media_door(200, "");
	assert_eq!(
		post_empty(&cfg, "/chunk/rebuild", Some("tok")).await,
		Ok(())
	);
	assert!(asked.mlock().0.starts_with("POST /chunk/rebuild"));
	let (cfg, _) = media_door(500, "");
	assert_eq!(
		post_empty(&cfg, "/x", None).await,
		Err("the node answered 500".into())
	);
}
