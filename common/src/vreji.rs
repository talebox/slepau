use std::{
	net::{IpAddr, Ipv4Addr},
	sync::{
		Arc, OnceLock,
		atomic::{AtomicBool, AtomicU64, Ordering},
	},
};

use chrono::{NaiveDateTime, Utc};
use log::{error, warn};
use pool::release::version_number;
use serde::Serialize;
use sonnerie::{CreateTx, Record, RecordBuilder, WriteFailure, record};
use tokio::sync::mpsc::{self, Receiver, Sender};

use crate::proquint::Proquint;

/// The rename register: `(legacy, canonical)`, the one place a rename is
/// recorded. Append-time only — old rows keep their old key on disk,
/// sonnerie being append-only — so every reader that groups or filters by
/// key goes through [`alias_key`] / [`alias_names`], and yesterday's name
/// counts as today's without rewriting a row.
///
/// The grammar these were brought in line with is
/// `<prefix>_<object>_<verb>[_error]` (`docs/ui/vreji.md`).
const KEY_ALIASES: &[(&str, &str)] = &[
	// verb-first, the only one
	("auth_get_user", "auth_user_get"),
	// past tense, alone
	("chunk_relayed", "chunk_relay"),
	// the missing underscore
	("fed_khealth", "fed_k_health"),
];

/// Normalizes a record key against [`KEY_ALIASES`], so a rename doesn't
/// split a group's counts across the boundary.
pub fn alias_key(key: &str) -> &str {
	for (legacy, canonical) in KEY_ALIASES {
		if key == *legacy {
			return canonical;
		}
	}
	key
}

/// Every on-disk name `key` has ever had, canonical first.
///
/// Grouping canonicalizes through [`alias_key`], which unions old rows
/// under the new name — but an *exact-key* filter is a database lookup, and
/// a lookup for the new name alone would orphan the old rows. Readers with
/// an exact key union these names instead; a wildcard (`%`) needs no help —
/// every rename so far kept its prefix, so `auth_%` already matches both
/// halves.
pub fn alias_names(key: &str) -> Vec<&str> {
	let canonical = alias_key(key);
	let mut names = vec![canonical];
	for (legacy, _) in KEY_ALIASES.iter().filter(|(_, c)| *c == canonical) {
		if *legacy != canonical {
			names.push(legacy);
		}
	}
	names
}

/// Reads an id column: a proquint, or nothing at all.
///
/// `0` is *absent*, not an id — no resource in the box has id 0, and a
/// column that carries a zero is [`log_actor_subject`]'s filler (the
/// format is positional, so a subject can only be written past an id and a
/// bytes column). Centralised so v1 and v2 readers can't drift: a u32
/// proquint when it fits (the common case — blake3-derived ids are
/// 32-bit), a u64 otherwise.
pub fn id_col(v: u64) -> Option<String> {
	match v {
		0 => None,
		v if v <= u32::MAX.into() => Some(Proquint::<u32>::from(v as u32).to_quint()),
		v => Some(Proquint::<u64>::from(v).to_quint()),
	}
}

/// One ip-log record, v1 or v2, as every reader sees it.
///
/// Absent columns are `None` and are left out of the JSON — one rule for
/// all four of them, so the UI's `{#if r.id}` never has to tell a missing
/// column from a filler zero.
#[derive(Serialize, Debug, PartialEq)]
pub struct RecordValues {
	pub key: String,
	/// Seconds since UNIX_EPOCH.
	pub time: u64,
	pub ip: String,
	/// Who held the session. v1: the user column when present. v2: the
	/// actor column (always present) — the rule that fixes the inversions
	/// (`auth_revoke` keeps the admin here, not the revoked user).
	#[serde(skip_serializing_if = "Option::is_none")]
	pub user: Option<String>,
	/// The resource acted on. See [`id_col`]: a zero is absent.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub id: Option<String>,
	/// v2 only: bytes moved (a media upload's size, an export's). Zero is
	/// absent for the same reason an id's is — nobody transfers nothing,
	/// and a zero here is [`log_actor_subject`]'s filler.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub bytes: Option<u64>,
	/// v2 only: the affected *other* user — the target of a revoke, the
	/// account a service was created for. Absent in v1.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub subject: Option<String>,
}
impl RecordValues {
	/// Parses an ip-log record, v1 or v2.
	///
	/// The format is self-describing, so dispatch is on its first bytes:
	///
	/// - `u…`  — v1 legacy (`u[s[U…]]`), written until 2026-08. The ip is
	///   a u32, so anything but a v4-mapped v6 was stored as `0.0.0.0`;
	///   nothing writes that shape any more, and it is parsed forever —
	///   sonnerie is append-only, so old rows never migrate.
	/// - `ss…` — v2 (`ss[U[U[s]]]`): ip as a string (v6 solved), actor
	///   always present, then trailing-optional id / bytes / subject.
	///
	/// Returns `None` for anything else (node records `UUUUU`, samn's
	/// bare `s`, foreign schemas) rather than panicking on unexpected
	/// column types.
	pub fn parse(r: &Record) -> Option<Self> {
		let f = r.format();
		let time = r.timestamp_nanos() / 1_000_000_000; // Seconds
		if f.starts_with('u') {
			let b = f.as_bytes();
			let user = (b.get(1) == Some(&b's')).then(|| r.get::<String>(1));
			let id = (b.get(2) == Some(&b'U'))
				.then(|| r.get::<u64>(2))
				.and_then(id_col);
			Some(Self {
				key: alias_key(r.key()).into(),
				time,
				ip: Ipv4Addr::from(r.get::<u32>(0)).to_string(),
				user,
				id,
				bytes: None,
				subject: None,
			})
		} else if f.starts_with("ss") {
			let b = f.as_bytes();
			let id = (b.get(2) == Some(&b'U'))
				.then(|| r.get::<u64>(2))
				.and_then(id_col);
			// Zero is absent here too: the filler a subject is written past.
			let bytes = (b.get(3) == Some(&b'U'))
				.then(|| r.get::<u64>(3))
				.filter(|v| *v != 0);
			let subject = (b.get(4) == Some(&b's')).then(|| r.get::<String>(4));
			Some(Self {
				key: alias_key(r.key()).into(),
				time,
				ip: r.get::<String>(0),
				// v2's actor column is always present: the session holder,
				// never the subject of the action. Present but empty is
				// nobody — a refresh whose request named no user — and reads
				// as absent, not as a user called "" (the promise the v1
				// branch keeps by construction).
				user: Some(r.get::<String>(1)).filter(|u| !u.is_empty()),
				id,
				bytes,
				subject,
			})
		} else {
			None
		}
	}
}

/// A single record write, boxed so it can cross to the writer task. The
/// timestamp is an argument, not a capture, so [`order_batch`] can nudge
/// it — sonnerie refuses a same-key time that isn't strictly increasing.
type LogWrite =
	Box<dyn FnOnce(&mut CreateTx, NaiveDateTime) -> Result<(), WriteFailure> + Send>;
/// Jobs are (key, time, write); key and enqueue-time keep records
/// ordered within a batched transaction.
type LogJob = (String, NaiveDateTime, LogWrite);

/// The writer queue's depth. Bounded, because the day the disk can't
/// keep up (a big ingest) is the day an unbounded queue eats the box's
/// memory — past this, records are dropped and counted instead.
const WRITER_CAP: usize = 65_536;

static WRITER: OnceLock<Sender<LogJob>> = OnceLock::new();
static INLINE: AtomicBool = AtomicBool::new(false);
/// Records dropped on a full queue since the writer last said so.
static DROPPED: AtomicU64 = AtomicU64::new(0);

/// Makes every [`log`] write land before the call that made it returns,
/// for the rest of the process.
///
/// For tests, and set by [`crate::test_env::log_db`]: a record that is
/// still in a queue is a record a test has to poll for, and polling for it
/// is how a test ends up passing on some *other* run's record instead.
/// Nothing a running box does needs this — the queue is what keeps
/// handlers off the disk — which is why it's a switch and not the default.
pub fn log_inline() { INLINE.store(true, Ordering::Relaxed); }

/// All log writes go through a single task that batches queued records
/// into one transaction, so handlers never block on disk I/O. The queue
/// is bounded ([`WRITER_CAP`]): when the disk falls behind, [`log`]
/// drops records and counts them rather than hold them in memory.
///
/// Returns `None` when there's no tokio runtime (e.g. in tests).
fn writer() -> Option<&'static Sender<LogJob>> {
	if WRITER.get().is_none() {
		let handle = tokio::runtime::Handle::try_current().ok()?;
		let (tx, rx) = mpsc::channel::<LogJob>(WRITER_CAP);
		handle.spawn(writer_task(rx, |jobs: Vec<LogJob>| {
			write_batch(jobs.into_iter())
		}));
		// On a race the loser's task sees a closed channel and exits.
		let _ = WRITER.set(tx);
	}
	WRITER.get()
}

/// The writer: wakes on the first job, takes everything else already
/// queued, orders the batch ([`order_batch`]) and hands it to `sink` —
/// one transaction per wake-up, and one at a time, so two commits never
/// race for sonnerie's lock. `sink` is [`write_batch`] in a running box;
/// a test passes its own. Records dropped on a full queue are reported
/// here, one warm line per wake that noticed any.
///
/// The sink runs on the blocking pool: a commit is disk I/O, and a disk
/// that hangs must stall this task and nothing else on the runtime
/// (VREJI-3). A sink that panics loses its batch — said so — and the
/// writer takes the next one, rather than dying and leaving every later
/// record to an inline write on a handler's thread.
async fn writer_task<F>(mut rx: Receiver<LogJob>, sink: F)
where
	F: Fn(Vec<LogJob>) + Send + Sync + 'static,
{
	let sink = Arc::new(sink);
	loop {
		let mut jobs: Vec<LogJob> = Vec::new();
		match rx.recv().await {
			Some(job) => jobs.push(job),
			None => break, // channel closed, shutting down
		}
		// Batch whatever else is already queued
		while let Ok(job) = rx.try_recv() {
			jobs.push(job);
		}
		order_batch(&mut jobs);

		let dropped = DROPPED.swap(0, Ordering::Relaxed);
		if dropped > 0 {
			warn!("vreji fell behind: dropped {dropped} records");
		}

		let sink = sink.clone();
		if let Err(err) = tokio::task::spawn_blocking(move || sink(jobs)).await {
			error!("Couldn't write a log batch: {err:?}");
		}
	}
}

/// Orders a drained batch the way one sonnerie transaction wants it:
/// keys ascending and, per key, times *strictly* increasing — a same-key
/// `<=` is a `TimeOrderingViolation` (sonnerie `write.rs`). Threads
/// enqueue out of stamp order, and two can stamp the same nanosecond, so
/// after the (key, time) sort any remaining tie is nudged +1 ns — a log
/// record's time was never that precise, and dropping it would be worse.
fn order_batch(jobs: &mut [LogJob]) {
	jobs.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
	for i in 1..jobs.len() {
		if jobs[i].0 == jobs[i - 1].0 && jobs[i].1 <= jobs[i - 1].1 {
			jobs[i].1 = jobs[i - 1].1 + chrono::Duration::nanoseconds(1);
		}
	}
}

fn write_batch(jobs: impl Iterator<Item = LogJob>) {
	// `DB_PATH_LOG` is required config, and asking for it here rather than
	// panicking is deliberate: logging must never be the thing that kills a
	// process, and the sharpest case is `talebox`'s crash-loop rollback —
	// it writes its record before any service has read any config, and a
	// panic there would strand a node between two binaries.
	let Some(dir) = crate::sonnerie::log_dir() else {
		error!("DB_PATH_LOG isn't set; dropping log record(s).");
		return;
	};
	let mut t = match CreateTx::new(&dir) {
		Ok(t) => t,
		Err(err) => {
			error!("Couldn't create log transaction: {err:?}");
			return;
		},
	};
	let mut wrote = false;
	for (name, time, write) in jobs {
		match write(&mut t, time) {
			Ok(()) => wrote = true,
			Err(err) => error!("Couldn't add log record '{name}': {err:?}"),
		}
	}
	if wrote {
		if let Err(err) = t.commit() {
			error!("Couldn't commit log records: {err:?}");
		}
	}
}

/// One record, stamped now — at enqueue, so a backlog keeps every
/// event's real time — ready for whichever path writes it.
fn job(name: &str, values: impl RecordBuilder + Send + 'static) -> LogJob {
	let name = name.to_owned();
	let time = Utc::now().naive_utc();
	let write_name = name.clone();
	(
		name,
		time,
		Box::new(move |t: &mut CreateTx, at: NaiveDateTime| {
			t.add_record(&write_name, at, values)
		}),
	)
}

/// Writes a single record, best-effort.
///
/// Logging must never crash business logic, so failures
/// (full disk, corrupt db, ...) are logged, not propagated.
fn log(name: &str, values: impl RecordBuilder + Send + 'static) {
	let job = job(name, values);
	if INLINE.load(Ordering::Relaxed) {
		write_batch(std::iter::once(job));
		return;
	}
	match writer() {
		Some(w) => match w.try_send(job) {
			Ok(()) => {},
			// Queue full: the disk is the bottleneck, and a request path
			// never blocks on logging — drop the record and count it.
			Err(mpsc::error::TrySendError::Full(_)) => {
				DROPPED.fetch_add(1, Ordering::Relaxed);
			},
			// Writer task is gone, fall back to a blocking write
			Err(mpsc::error::TrySendError::Closed(returned)) => {
				write_batch(std::iter::once(returned));
			},
		},
		// No runtime: blocking write
		None => write_batch(std::iter::once(job)),
	}
}

// The writers — schema `ssUUs`, ip stored as a string (v6 solved), actor
// always present, trailing columns optional and contiguous. See the
// recording rulebook in `docs/ui/vreji.md`. There are no v1 writers left:
// the u32 ip column that lost every non-v4-mapped v6 address is a shape
// this module can still *read* and can no longer produce.
//
// The actor column is *always* who held the session. The subject column
// (col 4) is the affected *other* user; the format is positional, so a
// subject can only be written past an id and a bytes column, and
// `log_actor_subject` fills those with 0 — which [`id_col`] and the bytes
// column read back as absent, because neither an id nor a transfer is ever
// really zero.

/// ip + actor. The common v2 shape: a login, a read, a heartbeat.
pub fn log_actor(name: &str, ip: IpAddr, actor: &str) {
	log(name, record(ip.to_string()).add(actor.to_owned()));
}
/// ip + actor + resource id (a chunk read, a media get).
pub fn log_actor_id(name: &str, ip: IpAddr, actor: &str, id: u64) {
	log(name, record(ip.to_string()).add(actor.to_owned()).add(id));
}
/// ip + actor + resource id + bytes moved (a media get/post carrying the
/// size it moved, an export). No 4 GB cap — bytes is u64.
pub fn log_actor_id_bytes(name: &str, ip: IpAddr, actor: &str, id: u64, bytes: u64) {
	log(
		name,
		record(ip.to_string())
			.add(actor.to_owned())
			.add(id)
			.add(bytes),
	);
}
/// ip + actor + subject — a custody change where the actor and the
/// affected other differ (`auth_revoke`, `auth_service_new`). id and bytes
/// are filler 0, which reads back as absent.
pub fn log_actor_subject(name: &str, ip: IpAddr, actor: &str, subject: &str) {
	log(
		name,
		record(ip.to_string())
			.add(actor.to_owned())
			.add(0_u64)
			.add(0_u64)
			.add(subject.to_owned()),
	);
}

/// samn's shape: one string column, a radio reading's base64 postcard.
///
/// The one schema that is neither an ip-log record nor a node record — a
/// sensor has no session behind it and its payload isn't five numbers. It
/// is here, and not writing its own transaction in
/// [`crate::samn`], for the two reasons every other writer is: an
/// `.unwrap()` on a radio packet's write made logging able to kill the
/// radio loop, and one blocking commit per packet put the disk in that
/// loop. See the recording rulebook.
pub fn log_samn(name: &str, value: String) { log(name, record(value)); }

/// This process started. One record per service start, so a restart is a
/// mark on the canvas and a crash-loop is a row of them.
///
/// Columns are the build ([`version_number`]'s encoding, as
/// `release_update` uses) and the port it bound — which is what tells two
/// lanes of the same service apart in one merged log.
pub fn log_boot(service: &str, port: u16) {
	log_node(&format!("{service}_boot"), [
		version_number(env!("CARGO_PKG_VERSION")),
		port.into(),
		0,
		0,
		0,
	]);
}

/// A record the node writes about itself — no ip, no user, five u64
/// columns whose meaning is the record's name. What the pool loop, the
/// release lane and the services' own sweeps log:
///
/// | key | columns |
/// |---|---|
/// | `pool_seal` | seq, chunks, new chunks, sealed bytes, seconds |
/// | `pool_shortfall` | seq, copies wanted, copies had, copies, households |
/// | `pool_scrub` | blobs checked, bytes, corrupt, seconds, — |
/// | `pool_gc` | heads kept, heads dropped, marked, swept, bytes freed |
/// | `pool_gc_skipped` | unresolvable carrier heads, —, —, —, — |
/// | `pool_gc_frozen` | unbelievable owner heads (every deletion held), —, —, —, — |
/// | `release_update` | version from, version to, when, —, — |
/// | `release_rollback` | version from, version to, failed starts, grace window, when |
/// | `node_drill` | when, files, bytes, datasets, — (written by the bin after a restore drill) |
/// | `<service>_boot` | build, port, —, —, — |
/// | `node_disk` | free bytes, total bytes, pool bytes, —, — |
/// | `fed_fence` | who owns it now, doc epoch that moved it, writes refused, —, — |
/// | `chunk_cycle_cut` | child id, parent id, —, —, — (a persisted parent loop cut at boot) |
/// | `media_orphans` | orphaned blobs found, their bytes, swept, bytes freed, grace seconds (kurji's boot sweep of its blob store) |
/// | `media_missing` | recorded blobs checked, missing (nobody can re-materialize), seconds, —, — (kurji's boot pass over the index, the other direction) |
///
/// A column is a `u64`, so the two `release_` rows carry versions encoded
/// by `pool::release::version_number` — `major`·10⁶ + `minor`·10³ +
/// `patch`, so `0.4.2` is `4002` — and `0` for "there wasn't one".
/// `Promotion::vreji` and `Rollback::vreji` build the arrays; the
/// `talebox` bin writes them with [`log_node_now`] (`src/{update,main}.rs`),
/// because both happen immediately before an `exec`.
///
/// Deliberately not the ip-log schema: [`RecordValues::parse`] skips
/// these instead of reading a sequence number as an IPv4 address.
pub fn log_node(name: &str, values: [u64; 5]) { log(name, node_record(values)); }

/// [`log_node`], committed before this call returns.
///
/// The queued path is right for everything a *running* node logs: it keeps
/// handlers off the disk and batches a burst into one transaction. It is
/// wrong for the last record a process ever writes, because the two
/// callers of this are on either side of an `exec` — and an `exec` does
/// not unwind, run destructors, or flush anything, so the writer task and
/// its half-built transaction simply cease to exist.
///
/// `release_update` and `release_rollback` are exactly that record: the
/// node's account of why it is now running different software. Both are
/// once-in-a-release events, so the blocking write costs nothing and the
/// account survives.
pub fn log_node_now(name: &str, values: [u64; 5]) {
	write_batch(std::iter::once(job(name, node_record(values))));
}

fn node_record(values: [u64; 5]) -> impl RecordBuilder + Send + 'static {
	record(values[0])
		.add(values[1])
		.add(values[2])
		.add(values[3])
		.add(values[4])
}

#[cfg(test)]
mod tests {
	use std::{
		sync::atomic::AtomicUsize,
		time::{Duration, Instant},
	};

	use sonnerie::DatabaseReader;

	use super::*;
	use crate::test_env::{
		TmpDir, keyed_since, log_db_since, logged_since, node_logged_since,
	};

	/// The commit is disk I/O and runs off the runtime: a disk that hangs
	/// stalls the writer and nothing else. On a single-threaded runtime a
	/// sink that sleeps 300 ms must not hold a neighbour's 10 ms timer —
	/// which is exactly what it did when the batch was committed on the
	/// worker (VREJI-3).
	#[tokio::test]
	async fn a_slow_disk_never_holds_the_runtime() {
		let (tx, rx) = mpsc::channel::<LogJob>(WRITER_CAP);
		let landed = Arc::new(AtomicUsize::new(0));
		let sink = {
			let landed = landed.clone();
			move |jobs: Vec<LogJob>| {
				std::thread::sleep(Duration::from_millis(300));
				landed.fetch_add(jobs.len(), Ordering::SeqCst);
			}
		};
		let writer = tokio::spawn(writer_task(rx, sink));
		tx.try_send(job("slow_disk", record("1.2.3.4").add("bob")))
			.unwrap();

		let t0 = Instant::now();
		tokio::time::sleep(Duration::from_millis(10)).await;
		assert!(
			t0.elapsed() < Duration::from_millis(150),
			"a 10 ms timer took {:?}: the commit held the runtime's thread",
			t0.elapsed()
		);

		// The record still lands, and the writer is still there to take
		// the next one; closing the channel is what ends it.
		drop(tx);
		writer.await.unwrap();
		assert_eq!(
			landed.load(Ordering::SeqCst),
			1,
			"the batch reached the disk"
		);
	}

	/// The incident's dying gasp: same-key records enqueued from different
	/// threads out of stamp order drain into one transaction, and sonnerie
	/// refuses the batch (`TimeOrderingViolation` — same-key times must be
	/// *strictly* increasing). Ordered by (key, time) with ties nudged
	/// +1 ns, every record lands.
	#[test]
	fn a_batch_of_same_key_records_out_of_order_still_lands() {
		let dir = test_db("out_of_order");
		let at = |ns: i64| time(1_000) + chrono::Duration::nanoseconds(ns);
		let mk = |key: &str, at: NaiveDateTime| -> LogJob {
			let name = key.to_owned();
			let write_name = name.clone();
			(
				name,
				at,
				Box::new(move |t: &mut CreateTx, at| {
					t.add_record(&write_name, at, record("1.2.3.4").add("bob"))
				}),
			)
		};
		// A later stamp enqueued first (the incident's shape), an exact
		// tie, and a bystander key between them in the queue.
		let mut jobs = vec![
			mk("ingest", at(5)),
			mk("other", at(0)),
			mk("ingest", at(0)),
			mk("ingest", at(5)),
		];
		order_batch(&mut jobs);
		let mut t = CreateTx::new(&dir).unwrap();
		for (name, at, write) in jobs {
			write(&mut t, at).unwrap_or_else(|e| panic!("record '{name}' refused: {e:?}"));
		}
		t.commit().unwrap();
		assert_eq!(read_key(&dir, "ingest").len(), 3, "every record landed");
		assert_eq!(read_key(&dir, "other").len(), 1);
	}

	/// A fresh sonnerie DB in a temp dir of its own, taken away again when
	/// the test passes. The `parse` tests build records by hand — including
	/// shapes no writer produces any more — so they want their own DB
	/// rather than the shared log.
	fn test_db(test: &str) -> TmpDir {
		let dir = TmpDir::new("vreji-test", test);
		// sonnerie expects an (empty) main db file to exist
		std::fs::write(dir.join("main"), "").unwrap();
		dir
	}

	fn time(secs: i64) -> chrono::NaiveDateTime {
		chrono::DateTime::from_timestamp(secs, 0)
			.unwrap()
			.naive_utc()
	}

	fn read_key(dir: &std::path::Path, key: &str) -> Vec<Record> {
		DatabaseReader::new(dir)
			.unwrap()
			.get(key)
			.into_iter()
			.collect()
	}

	/// The first record under `key`, parsed. `None` means `parse` skipped it.
	fn parsed(dir: &std::path::Path, key: &str) -> Option<RecordValues> {
		RecordValues::parse(&read_key(dir, key)[0])
	}

	// --- v1 (`u[s[U]]`) — a shape nothing writes any more and every
	// reader still has to read, because sonnerie is append-only.

	#[test]
	fn parse_v1_ip_only() {
		let dir = test_db("ip_only");
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record(
			"a_log",
			time(1000),
			record(u32::from(Ipv4Addr::new(1, 2, 3, 4))),
		)
		.unwrap();
		t.commit().unwrap();

		let v = parsed(&dir, "a_log").unwrap();
		assert_eq!(v.key, "a_log");
		assert_eq!(v.time, 1000);
		assert_eq!(v.ip, "1.2.3.4");
		assert_eq!(v.user, None);
		assert_eq!(v.id, None);
		// v2-only columns never appear on a v1 record.
		assert_eq!(v.bytes, None);
		assert_eq!(v.subject, None);
	}

	/// `us` — the commonest shape in the years of records already on disk.
	#[test]
	fn parse_v1_ip_user() {
		let dir = test_db("ip_user");
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record(
			"a_log",
			time(1500),
			record(u32::from(Ipv4Addr::new(1, 2, 3, 4))).add("user1"),
		)
		.unwrap();
		t.commit().unwrap();

		let v = parsed(&dir, "a_log").unwrap();
		assert_eq!(v.ip, "1.2.3.4");
		assert_eq!(v.user.as_deref(), Some("user1"));
		assert_eq!(v.id, None);
	}

	#[test]
	fn parse_v1_full_record() {
		let dir = test_db("full_record");
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record(
			"b_log",
			time(2000),
			record(u32::from(Ipv4Addr::new(5, 6, 7, 8)))
				.add("user1")
				.add(42_u64),
		)
		.unwrap();
		t.commit().unwrap();

		let v = parsed(&dir, "b_log").unwrap();
		assert_eq!(v.user.as_deref(), Some("user1"));
		assert_eq!(v.id, Some(Proquint::<u32>::from(42).to_quint()));
		assert_eq!(v.bytes, None);
		assert_eq!(v.subject, None);
	}

	#[test]
	fn parse_skips_foreign_schemas() {
		let dir = test_db("foreign_schemas");
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record("c_sensor", time(3000), record(21.5_f32))
			.unwrap();
		t.commit().unwrap();

		assert!(parsed(&dir, "c_sensor").is_none());
	}

	// --- v2 (`ssUUs`) ---

	#[test]
	fn parse_v2_actor_only() {
		let dir = test_db("v2_actor");
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record("auth_login", time(4000), record("1.2.3.4").add("bob"))
			.unwrap();
		t.commit().unwrap();

		let v = parsed(&dir, "auth_login").unwrap();
		assert_eq!(v.key, "auth_login");
		assert_eq!(v.time, 4000);
		assert_eq!(v.ip, "1.2.3.4");
		assert_eq!(v.user.as_deref(), Some("bob"));
		assert_eq!(v.id, None);
		assert_eq!(v.bytes, None);
		assert_eq!(v.subject, None);
	}

	/// An empty actor is nobody — a refresh whose request named no user.
	/// It must read as absent, or vreji's `group=user` invents a person
	/// called "" (the guard the v1 branch always had).
	#[test]
	fn parse_v2_empty_actor_is_absent() {
		let dir = test_db("v2_empty_actor");
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record("auth_refresh_error", time(4500), record("1.2.3.4").add(""))
			.unwrap();
		t.commit().unwrap();

		let v = parsed(&dir, "auth_refresh_error").unwrap();
		assert_eq!(v.ip, "1.2.3.4");
		assert_eq!(v.user, None);
	}

	/// v6 stays a real address under v2 — the whole point of the schema.
	#[test]
	fn parse_v2_ipv6() {
		let dir = test_db("v2_ipv6");
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record(
			"auth_login_error",
			time(5000),
			record("2001:db8::1").add("bob"),
		)
		.unwrap();
		t.commit().unwrap();

		let v = parsed(&dir, "auth_login_error").unwrap();
		assert_eq!(v.ip, "2001:db8::1");
		assert_eq!(v.user.as_deref(), Some("bob"));
	}

	#[test]
	fn parse_v2_id_bytes() {
		let dir = test_db("v2_id_bytes");
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record(
			"media_get",
			time(6000),
			record("10.0.0.1").add("alice").add(42_u64).add(1048576_u64),
		)
		.unwrap();
		t.commit().unwrap();

		let v = parsed(&dir, "media_get").unwrap();
		assert_eq!(v.ip, "10.0.0.1");
		assert_eq!(v.user.as_deref(), Some("alice"));
		assert_eq!(v.id, Some(Proquint::<u32>::from(42).to_quint()));
		assert_eq!(v.bytes, Some(1_048_576));
		assert_eq!(v.subject, None);
	}

	/// An id past `u32::MAX` reads as a u64 proquint — the only arm where
	/// two encodings could drift apart.
	#[test]
	fn parse_v2_big_id_is_a_u64_quint() {
		let big = u64::from(u32::MAX) + 1;
		let dir = test_db("v2_big_id");
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record(
			"media_get",
			time(6100),
			record("10.0.0.1").add("alice").add(big),
		)
		.unwrap();
		t.commit().unwrap();

		let v = parsed(&dir, "media_get").unwrap();
		assert_eq!(v.id, Some(Proquint::<u64>::from(big).to_quint()));
		// …and the boundary below it is still the short form.
		assert_eq!(
			id_col(u32::MAX.into()),
			Some(Proquint::<u32>::from(u32::MAX).to_quint())
		);
	}

	/// A zero id or a zero byte count is filler (see `log_actor_subject`),
	/// never a fact: `parse` reports both as absent, so the UI can't link
	/// to a chunk called `babab`.
	#[test]
	fn parse_v2_zero_columns_are_absent() {
		let dir = test_db("v2_zeros");
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record(
			"media_post",
			time(7000),
			record("10.0.0.1").add("alice").add(0_u64).add(0_u64),
		)
		.unwrap();
		t.commit().unwrap();

		let v = parsed(&dir, "media_post").unwrap();
		assert_eq!(v.id, None);
		assert_eq!(v.bytes, None);
		assert_eq!(id_col(0), None);
	}

	#[test]
	fn parse_v2_subject_keeps_both_halves() {
		// auth_revoke: actor = the admin, subject = the revoked user, id
		// and bytes filler 0.
		let dir = test_db("v2_subject");
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record(
			"auth_revoke",
			time(8000),
			record("10.0.0.1")
				.add("admin")
				.add(0_u64)
				.add(0_u64)
				.add("bob"),
		)
		.unwrap();
		t.commit().unwrap();

		let v = parsed(&dir, "auth_revoke").unwrap();
		// The actor column holds the admin — the inversion the rule fixes.
		assert_eq!(v.user.as_deref(), Some("admin"));
		assert_eq!(v.subject.as_deref(), Some("bob"));
		assert_eq!(v.id, None);
		assert_eq!(v.bytes, None);
	}

	/// Absent columns leave the JSON entirely — one rule for all four, so
	/// vreji's feed can keep asking `{#if r.id}`.
	#[test]
	fn json_leaves_absent_columns_out() {
		let v = RecordValues {
			key: "auth_login".into(),
			time: 10,
			ip: "1.2.3.4".into(),
			user: Some("bob".into()),
			id: None,
			bytes: None,
			subject: None,
		};
		let json = serde_json::to_value(&v).unwrap();
		let mut columns: Vec<&str> = json
			.as_object()
			.unwrap()
			.keys()
			.map(String::as_str)
			.collect();
		columns.sort();
		assert_eq!(columns, ["ip", "key", "time", "user"]);
	}

	#[test]
	fn parse_skips_node_and_samn_schemas() {
		let dir = test_db("v2_skips_foreign");
		let mut t = CreateTx::new(&dir).unwrap();
		// samn bare string (key sorts before pool_seal — sonnerie wants
		// records ordered by key within a transaction).
		t.add_record("babab", time(9100), record("base64-payload"))
			.unwrap();
		// node record (UUUUU)
		t.add_record(
			"pool_seal",
			time(9000),
			record(1_u64).add(2_u64).add(3_u64).add(4_u64).add(5_u64),
		)
		.unwrap();
		t.commit().unwrap();

		assert!(parsed(&dir, "pool_seal").is_none());
		assert!(parsed(&dir, "babab").is_none());
	}

	// --- writer round-trips ---
	//
	// `parse` is tested above against hand-built records; these close the
	// other half of the loop — that each writer produces a record `parse`
	// reads back as the intended shape. They go through the real write
	// path into the shared test log (`common::test_env::log_db`), which
	// makes writes inline, and read back only what this run wrote: a
	// record from a previous run can never answer for one of these.

	#[test]
	fn log_actor_roundtrip() {
		let since = log_db_since();
		let ip: IpAddr = "2001:db8::1".parse().unwrap();
		log_actor("rt_login", ip, "bob");
		let v = &logged_since("rt_login", since)[0];
		assert_eq!(v.ip, "2001:db8::1"); // v6 stays a real address
		assert_eq!(v.user.as_deref(), Some("bob"));
		assert_eq!(v.id, None);
		assert_eq!(v.bytes, None);
		assert_eq!(v.subject, None);
	}

	#[test]
	fn log_actor_id_roundtrip() {
		let since = log_db_since();
		let ip: IpAddr = "1.2.3.4".parse().unwrap();
		log_actor_id("rt_view", ip, "alice", 42);
		let v = &logged_since("rt_view", since)[0];
		assert_eq!(v.user.as_deref(), Some("alice"));
		assert_eq!(v.id, Some(Proquint::<u32>::from(42).to_quint()));
		assert_eq!(v.bytes, None);
	}

	#[test]
	fn log_actor_id_bytes_roundtrip() {
		let since = log_db_since();
		let ip: IpAddr = "1.2.3.4".parse().unwrap();
		log_actor_id_bytes("rt_media", ip, "alice", 7, 1_048_576);
		let v = &logged_since("rt_media", since)[0];
		assert_eq!(v.id, Some(Proquint::<u32>::from(7).to_quint()));
		assert_eq!(v.bytes, Some(1_048_576));
		assert_eq!(v.subject, None);
	}

	/// The custody-change shape: the actor and the affected other, and
	/// nothing else — the two filler columns read back absent.
	#[test]
	fn log_actor_subject_roundtrip() {
		let since = log_db_since();
		let ip: IpAddr = "1.2.3.4".parse().unwrap();
		log_actor_subject("rt_revoke", ip, "admin", "bob");
		let v = &logged_since("rt_revoke", since)[0];
		assert_eq!(v.user.as_deref(), Some("admin"));
		assert_eq!(v.subject.as_deref(), Some("bob"));
		assert_eq!(v.id, None);
		assert_eq!(v.bytes, None);
	}

	/// The restart mark: one node record per service start, so a box that
	/// came up nine times overnight doesn't look like one that came up once.
	#[test]
	fn log_boot_marks_the_start() {
		let since = log_db_since();
		log_boot("rt_service", 4501);
		let v = node_logged_since("rt_service_boot", since);
		assert_eq!(v.len(), 1, "one start, one mark");
		assert_eq!(
			v[0][0],
			version_number(env!("CARGO_PKG_VERSION")),
			"the build it came up on"
		);
		assert_eq!(v[0][1], 4501, "the port it bound");
		// A boot has no session behind it, so it is not an ip record.
		assert!(logged_since("rt_service_boot", since).is_empty());
	}

	/// samn's writes are the batching writer's now — the same path every
	/// other record takes, so a radio packet can neither block on a
	/// transaction nor panic when one fails.
	#[test]
	fn log_samn_is_one_string_column() {
		let since = log_db_since();
		log_samn("rt_samn_babab_dabab_01", "AQID".into());
		assert_eq!(keyed_since("rt_samn_babab_dabab_01", since), vec![
			"AQID".to_string()
		]);
		// Neither an ip record nor a node one, and read as neither.
		assert!(logged_since("rt_samn_babab_dabab_01", since).is_empty());
		assert!(node_logged_since("rt_samn_babab_dabab_01", since).is_empty());
	}

	/// A node record is not an ip record, and the reader that would misread
	/// a sequence number as an IPv4 address skips it instead.
	#[test]
	fn log_node_is_not_an_ip_record() {
		let since = log_db_since();
		log_node("rt_pool_seal", [1, 2, 3, 4, 5]);
		assert!(logged_since("rt_pool_seal", since).is_empty());
		assert_eq!(
			crate::sonnerie::db()
				.get("rt_pool_seal")
				.into_iter()
				.count(),
			1,
			"the record is there, it just isn't an ip record"
		);
	}

	/// The rename register, both directions: grouping canonicalizes (old
	/// counts as new), an exact-key filter expands (new finds old).
	#[test]
	fn the_alias_map_unions_a_rename() {
		assert_eq!(alias_key("auth_get_user"), "auth_user_get");
		assert_eq!(alias_key("chunk_relayed"), "chunk_relay");
		assert_eq!(alias_key("fed_khealth"), "fed_k_health");
		// A key nobody renamed is its own only name.
		assert_eq!(alias_key("auth_login"), "auth_login");
		assert_eq!(alias_names("auth_login"), ["auth_login"]);
		// Asked either name, the answer is canonical first, legacy after.
		assert_eq!(alias_names("auth_user_get"), [
			"auth_user_get",
			"auth_get_user"
		]);
		assert_eq!(alias_names("auth_get_user"), [
			"auth_user_get",
			"auth_get_user"
		]);
	}
}
