use std::{
	net::IpAddr,
	sync::{
		Arc, OnceLock,
		atomic::{AtomicBool, AtomicU64, Ordering},
	},
};

use chrono::{NaiveDateTime, Utc};
use log::{error, warn};
use pool::release::version_number;
use serde::Serialize;
use sonnerie::{CreateTx, DatabaseReader, Record, RecordBuilder, WriteFailure, record};
use tokio::sync::mpsc::{self, Receiver, Sender};

use crate::proquint::Proquint;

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
	/// Parses an ip-log record.
	///
	/// The format is self-describing, so dispatch is on its first bytes:
	/// `ss…` — v2 (`ss[U[U[s]]]`): ip as a string (v6 solved), actor always
	/// present, then trailing-optional id / bytes / subject. The `u…` shape an
	/// older build wrote is **not read** (the compatibility rule,
	/// `docs/timeline.md`): a row under it is not an ip record here.
	///
	/// Returns `None` for anything else (node records `UUUUU`, samn's
	/// bare `s`, foreign schemas) rather than panicking on unexpected
	/// column types.
	pub fn parse(r: &Record) -> Option<Self> {
		let f = r.format();
		let time = r.timestamp_nanos() / 1_000_000_000; // Seconds
		if f.starts_with("ss") {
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
				key: r.key().into(),
				time,
				ip: r.get::<String>(0),
				// v2's actor column is always present: the session holder,
				// never the subject of the action. Present but empty is
				// nobody — a refresh whose request named no user — and reads
				// as absent, not as a user called "".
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

/// The node record that carries a dropped count — see [`Writer`].
const DROPPED_KEY: &str = "vreji_dropped";

/// The log's writer: the queue [`log`] sends records to, and the counter of
/// records it dropped when that queue was full.
///
/// The counter is a field and not a bare `static` so a writer task drains
/// *its own* queue's count and no other: [`log`] raises it from whatever
/// thread overflowed, and [`writer_task`] empties it when it next wakes —
/// the one moment the count can be written down ([`DROPPED_KEY`]) instead
/// of only warned and lost with the process. Two writers in one binary (two
/// tests, say) then cannot answer for each other's drops.
struct Writer {
	tx: Sender<LogJob>,
	dropped: Arc<AtomicU64>,
}

static WRITER: OnceLock<Writer> = OnceLock::new();
static INLINE: AtomicBool = AtomicBool::new(false);

/// Makes every [`log`] write land before the call that made it returns,
/// for the rest of the process.
///
/// For tests, and set by [`crate::test_env::own_home`]: a record that is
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
fn writer() -> Option<&'static Writer> {
	if WRITER.get().is_none() {
		let handle = tokio::runtime::Handle::try_current().ok()?;
		let (tx, rx) = mpsc::channel::<LogJob>(WRITER_CAP);
		let dropped = Arc::new(AtomicU64::new(0));
		handle.spawn(writer_task(rx, dropped.clone(), |jobs: Vec<LogJob>| {
			write_batch(jobs.into_iter())
		}));
		// On a race the loser's task sees a closed channel and exits.
		let _ = WRITER.set(Writer { tx, dropped });
	}
	WRITER.get()
}

/// The writer: wakes on the first job, takes everything else already
/// queued, orders the batch ([`order_batch`]) and hands it to `sink` —
/// one transaction per wake-up, and one at a time, so two commits never
/// race for sonnerie's lock. `sink` is [`write_batch`] in a running box;
/// a test passes its own. Records dropped on a full queue are written down
/// here — a `warn!` and a [`DROPPED_KEY`] node record, one per wake that
/// noticed any — so the loss outlives the process that suffered it.
///
/// The sink runs on the blocking pool: a commit is disk I/O, and a disk
/// that hangs must stall this task and nothing else on the runtime
/// (VREJI-3). A sink that panics loses its batch — said so — and the
/// writer takes the next one, rather than dying and leaving every later
/// record to an inline write on a handler's thread.
async fn writer_task<F>(mut rx: Receiver<LogJob>, dropped: Arc<AtomicU64>, sink: F)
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

		// A record lost at a full queue is a fact, not a whisper: the count
		// goes into the batch as its own node record ([`DROPPED_KEY`]), so
		// "we lost N records at 03:14" is readable afterwards, and a record
		// never attempted can be told from one that was. The `warn!` stays
		// for whoever is watching live, but it is no longer the only trace.
		let lost = dropped.swap(0, Ordering::Relaxed);
		if lost > 0 {
			warn!("vreji fell behind: dropped {lost} records");
			jobs.push(job(DROPPED_KEY, node_record([lost, 0, 0, 0, 0])));
		}
		order_batch(&mut jobs);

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
	// The log's folder is the box's home plus `vreji/`, so the only way to
	// ask and get nothing would be to panic here — and logging must never
	// be the thing that kills a process. The sharpest case is `talebox`'s
	// crash-loop rollback: it writes its record before any service has read
	// any config, and a panic there would strand a node between two
	// binaries.
	let dir = crate::sonnerie::log_dir();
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
	if wrote && let Err(err) = t.commit() {
		error!("Couldn't commit log records: {err:?}");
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
		Some(w) => match w.tx.try_send(job) {
			Ok(()) => {},
			// Queue full: the disk is the bottleneck, and a request path
			// never blocks on logging — drop the record and count it.
			Err(mpsc::error::TrySendError::Full(_)) => {
				w.dropped.fetch_add(1, Ordering::Relaxed);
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
// recording rulebook in `docs/ui/vreji.md`. There are no v1 writers, and
// no v1 readers either: the u32 ip column that lost every non-v4-mapped v6
// address is not read (the compatibility rule, `docs/timeline.md`).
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

/// This build, as a vreji column: `CARGO_PKG_VERSION` through
/// [`version_number`], the encoding every boot and release row uses.
fn build() -> u64 { version_number(env!("CARGO_PKG_VERSION")) }

// ── a lane's life, in rows ─────────────────────────────────────────────

// What the lane before this one left behind — a `log_boot` row's third
// column, written by that function off `previous_life`. The three values,
// and the rows each one is read from:
//
// | value | the rows | the sentence |
// |---|---|---|
// | `LIFE_ACCOUNTED` | a `_boot` after the newest `_boot_try`, and an `_exit` after that `_boot` | the previous life has a record of how it went |
// | `LIFE_NEVER_CAME_UP` | a `_boot_try` newer than every `_boot` | the last attempt left no came-up row |
// | `LIFE_NO_GOODBYE` | a `_boot` newer than every `_exit` | the lane came up and its life ended with no exit row |
//
// They are `pub` because a reader that wants to say "this lane crashed"
// has to read the same three sentences the writer wrote.

/// The previous life is accounted for: it came up and it said goodbye.
///
/// A lane with no history gets this too, and so does a box that cannot read
/// its log — which is why this value is a silence and not a clean bill of
/// health: the rows that would make it a fact are exactly the rows that are
/// not there.
pub const LIFE_ACCOUNTED: u64 = 0;
/// The last attempt never came up: no `_boot` row after the newest
/// `_boot_try`. The port never bound, it bound and the process died before
/// the queued row landed, or the build panicked — and
/// `<service>_boot_error` is the row that names *that* one.
pub const LIFE_NEVER_CAME_UP: u64 = 1;
/// The lane came up and its life ended with no `_exit` row: a crash, a
/// kill, or a boot that bound every lane and then refused to serve.
pub const LIFE_NO_GOODBYE: u64 = 2;

/// The lane's attempt to come up, committed **before** the port binds,
/// and what the lane's own rows say about the life before this one.
///
/// Committed, not queued ([`log_node_now`]): the very next thing
/// `Slepau::bind` does is bind a port, which panics on a taken one — and a
/// panic, like an `exec`, unwinds past the writer task and the transaction
/// it was holding. So a lane that never came up is a row on disk rather
/// than an absence: the audit of a real box could count 21 boots and not
/// tell whether tavla had failed twenty times or was never configured —
/// `tavla_boot` appeared once, and only the other nineteen lanes' rows
/// hinted at what happened.
///
/// The answer belongs in the matching [`log_boot`], and it is read *here*,
/// before this attempt writes its own row, so it is about the previous
/// attempt and can never mistake this one for it.
pub fn log_boot_try(service: &str, port: u16) -> u64 {
	let previous = previous_life(service);
	log_node_now(&format!("{service}_boot_try"), [
		build(),
		port.into(),
		0,
		0,
		0,
	]);
	previous
}

/// This lane came up: the port bound and it is serving.
///
/// Columns are the build ([`version_number`]'s encoding, as
/// `release_update` uses), the port it bound — which is what tells two
/// lanes of the same service apart in one merged log — and what the life
/// before this one left behind ([`previous_life`], handed over by
/// [`log_boot_try`]).
///
/// Queued, not committed: this is written while the process is alive and
/// healthy, which is what the batching writer is for. A process that dies
/// in the milliseconds before the batch lands leaves the try row and no
/// boot row, and the next boot says so in as many words.
pub fn log_boot(service: &str, port: u16, previous: u64) {
	log_node(&format!("{service}_boot"), [
		build(),
		port.into(),
		previous,
		0,
		0,
	]);
}

/// This lane was asked to come up and did not: its build died before it
/// bound a port.
///
/// The **key names the lane**, which is the whole point at the top of this
/// file's table — "a service that never came up must not look like one
/// that was never configured". Committed before the caller stops the
/// process ([`log_node_now`]); *why* it died is in the line beside it,
/// because a `u64` column cannot carry a panic's message.
pub fn log_boot_error(service: &str, port: u16) {
	log_node_now(&format!("{service}_boot_error"), [
		build(),
		port.into(),
		0,
		0,
		0,
	]);
}

/// This lane is done: its listener stopped accepting, its tasks were
/// joined (their final seal taken) and its finish hook ran — or, on a boot
/// that refused to serve because another lane never came up, it bound and
/// was torn down without ever serving ([`crate::node::Slepau::goodbye`],
/// called from `serve::run`).
///
/// Committed before the call returns ([`log_node_now`]): it is the last
/// record a process writes, and an exit (or the `exec` of an update) does
/// not flush the queued writer. Its *absence* after a `_boot` is what the
/// next boot's third column reads as a life that ended without saying
/// goodbye ([`previous_life`]) — so a restart loop is readable off the
/// log: a run of `_boot` rows and not one `_exit` to close them.
pub fn log_exit(service: &str, port: u16, alive_secs: u64) {
	log_node_now(&format!("{service}_exit"), [
		build(),
		port.into(),
		alive_secs,
		0,
		0,
	]);
}

/// What a lane's own rows say about the life before this one — the third
/// column of a [`log_boot`] row.
///
/// Read, never remembered: the log is the only witness a lane has, and a
/// second copy of the truth is a second thing to drift. The comparison is
/// in **nanoseconds** ([`newest_node`]) because a lane's whole life can be
/// under a second — the audit's box booted three times inside 52 s.
fn previous_life(service: &str) -> u64 {
	let boot = newest_node(&format!("{service}_boot")).map(|(at, _)| at);
	let exit = newest_node(&format!("{service}_exit")).map(|(at, _)| at);
	let tried = newest_node(&format!("{service}_boot_try")).map(|(at, _)| at);
	if let Some(tried) = tried
		&& boot.is_none_or(|boot| tried > boot)
	{
		return LIFE_NEVER_CAME_UP;
	}
	if let Some(boot) = boot
		&& exit.is_none_or(|exit| boot > exit)
	{
		return LIFE_NO_GOODBYE;
	}
	LIFE_ACCOUNTED
}

/// Nanoseconds in a second. [`node_values`] and [`newest_node_in`] fold the
/// raw stamp — a lane's whole life can be under a second
/// ([`previous_life`]'s reason); a reader that shows or compares seconds
/// divides by this.
pub const NANOS_PER_SEC: u64 = 1_000_000_000;

/// One [`log_node`] record as (nanoseconds, five columns), or `None` for a
/// row written under some other schema.
///
/// The check is the whole reason a merged multi-box log is safe: an ip-log
/// row under the same key is skipped rather than read as a sequence number,
/// exactly as [`RecordValues::parse`] skips these.
pub fn node_values(r: &Record) -> Option<(u64, [u64; 5])> {
	if r.format() != "UUUUU" {
		return None;
	}
	Some((r.timestamp_nanos(), [
		r.get::<u64>(0),
		r.get::<u64>(1),
		r.get::<u64>(2),
		r.get::<u64>(3),
		r.get::<u64>(4),
	]))
}

/// [`node_values`] in **seconds** — the unit a screen and a window query
/// use. The row reader is one; this is its seconds view.
pub fn node_value_secs(r: &Record) -> Option<(u64, [u64; 5])> {
	node_values(r).map(|(at, v)| (at / NANOS_PER_SEC, v))
}

/// The newest node record under `key`: its stamp in **nanoseconds** and its
/// five columns. `None` for a key with no row. O(1) memory over any history;
/// the later-written of two at one nanosecond wins.
///
/// **The one fold every node-record reader uses** — the screen
/// (`slepau/vreji/src/fed.rs`) and the safety and update lanes read it here
/// through [`newest_node_secs`], which is where the unit changes. `common`
/// owns it because it owns the row schema; the graph runs `common` → `vreji`,
/// so `vreji` is the side that reaches *here*.
pub fn newest_node_in(db: &DatabaseReader, key: &str) -> Option<(u64, [u64; 5])> {
	db.get(key)
		.into_iter()
		.filter_map(|r| node_values(&r))
		.fold(None, |best: Option<(u64, [u64; 5])>, r| match best {
			// Two rows at one nanosecond are the same instant; the later
			// written wins.
			Some((seen, _)) if seen > r.0 => best,
			_ => Some(r),
		})
}

/// [`newest_node_in`] in **seconds** — the unit a screen shows and the
/// staleness comparisons use. The fold is one ([`newest_node_in`]); this is
/// its seconds view, so a reader that shows seconds never divides by hand.
pub fn newest_node_secs(db: &DatabaseReader, key: &str) -> Option<(u64, [u64; 5])> {
	newest_node_in(db, key).map(|(at, v)| (at / NANOS_PER_SEC, v))
}

/// [`newest_node_in`] against the box's own log folder: (nanoseconds, five
/// columns). `None` for a key with no row, and for a box with no log to read
/// at all.
///
/// Public because a writer sometimes has to ask what the box's *last* life
/// already said: `common::init::backup::shortfall_in_log` reads the newest
/// `pool_shortfall:<dataset>` row so a restart does not re-announce a state
/// that never ended.
pub fn newest_node(key: &str) -> Option<(u64, [u64; 5])> {
	let dir = crate::sonnerie::log_dir();
	let db = DatabaseReader::new(&dir).ok()?;
	newest_node_in(&db, key)
}

/// A record the node writes about itself — no ip, no user, five u64
/// columns whose meaning is the record's name. What the pool loop, the
/// release lane and the services' own sweeps log:
///
/// A key that ends in `:<dataset>` is **per dataset**: the pool seals one
/// dataset per service ([`crate::init::backup`]), a dataset name is not a
/// number a `u64` column could carry, and a reader asking for "the box's
/// seal" must not get one lane of three chosen by sort order — so the
/// dataset rides the key, where the log can read it back
/// (`slepau/vreji/src/fed.rs::Family`).
///
/// | key | columns |
/// |---|---|
/// | `pool_seal:<dataset>` | seq, chunks, new chunks, sealed bytes, seconds |
/// | `pool_shortfall:<dataset>` | seq, copies wanted, copies had, copies, households — written when a dataset *starts* falling short and when it ends (`have >= wanted` is the end) |
/// | `pool_scrub` | blobs checked, bytes, corrupt, seconds, — |
/// | `pool_gc` | heads kept, heads dropped, marked, swept, bytes freed |
/// | `pool_gc_skipped` | unresolvable carrier heads, —, —, —, — |
/// | `pool_gc_frozen` | unbelievable owner heads (every deletion held), —, —, —, — |
/// | `release_update` | version from, version to, when, —, — |
/// | `release_rollback` | version from, version to, failed starts, grace window, when |
/// | `release_mismatch` | running build, what the newest change record names, when it was written, 1 `release_update` / 2 `release_rollback` (0 neither), what the boot state names (written by the bin at boot, `src/update.rs::reconcile`) |
/// | `vreji_dropped` | records dropped at a full writer queue since the last row, —, —, —, — |
/// | `vreji_abandoned` | empty `tx.*` files found and reaped at boot (a commit that never landed), —, —, —, — |
/// | `node_drill` | when, files, bytes, datasets, — (written by the bin after a restore drill) |
/// | `<service>_boot_try` | build, port, —, —, — (the attempt, committed before the port binds) |
/// | `<service>_boot` | build, port, what the life before this one left behind (`LIFE_*`), —, — |
/// | `<service>_boot_error` | build, port, —, —, — (the lane was asked to come up and its build died) |
/// | `<service>_exit` | build, port, seconds the lane was up, —, — |
/// | `node_disk` | free bytes, total bytes, pool bytes, —, — |
/// | `fed_fence` | who owns it now, doc epoch that moved it, writes refused, —, — |
/// | `chunk_cycle_cut` | child id, parent id, —, —, — (a persisted parent loop cut at boot) |
/// | `chunk_unhealable` | chunk id, conflict copies this box counted before saying so, —, —, — (chunk: one row per note, written when a note keeps forking — `slepau/chunk/src/unhealable.rs`) |
/// | `media_orphans` | orphaned blobs found, their bytes, swept, bytes freed, grace seconds (kurji's boot sweep of its blob store) |
/// | `media_missing` | recorded blobs checked, missing (nobody can re-materialize), seconds, —, — (kurji's boot pass over the index, the other direction — and one row per read that moved a copy which didn't answer to its own name: `1, 1, 0, 0, 0`) |
/// | `media_unaddressed` | records with no full hash (`b3`), —, —, —, — (kurji's boot state: a legacy record's original can't be addressed in the store) |
/// | `media_sweeps_aborted` | 1 when a boot pass aborted, —, —, —, — (kurji: a panic in the blocking sweep left the passes after it unrun) |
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

/// Whether this box has already said `key` about `id` — a node record
/// under `key` whose first column is `id`.
///
/// For a fact that must be written **once** about a thing rather than once
/// per occurrence (chunk's `chunk_unhealable`, `slepau/chunk/src/
/// unhealable.rs`): the log is the memory, so a process that restarts into
/// the same condition does not say it a second time, and two lanes of one
/// box cannot each say it from their own private counter.
///
/// `false` when there is no log to read — the caller then says it, which is
/// the safer of the two failures (a duplicate row is noise; a swallowed one
/// is a failure nobody hears). Said out loud, never silently: an unreadable
/// log is exactly the state an operator needs to know about.
pub fn node_said(key: &str, id: u64) -> bool {
	let dir = crate::sonnerie::log_dir();
	let db = match DatabaseReader::new(&dir) {
		Ok(db) => db,
		Err(err) => {
			warn!("Can't read the log for '{key}': {err}. Will say it again.");
			return false;
		},
	};
	db.get(key)
		.into_iter()
		.filter(|r| r.format() == "UUUUU")
		.any(|r| r.get::<u64>(0) == id)
}

/// [`log_node`], committed before this call returns.
///
/// The queued path is right for everything a *running* node logs: it keeps
/// handlers off the disk and batches a burst into one transaction. It is
/// wrong for a record that must survive the next instruction, because the
/// two shapes of that are an `exec` and a panic — and neither unwinds, runs
/// destructors, or flushes anything, so the writer task and its half-built
/// transaction simply cease to exist.
///
/// `release_update` and `release_rollback` are exactly that record: the
/// node's account of why it is now running different software. So are a
/// lane's three boundary rows ([`log_boot_try`], [`log_boot_error`],
/// [`log_exit`]), written by `common/src/node.rs::{Slepau::bind,
/// Slepau::run}`. All of them are once-per-boot events, so the blocking
/// write costs nothing and the account survives.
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
		TmpDir, keyed_since, logged_since, node_logged_since, own_home, own_home_since,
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
		// This writer's own count: no other test can drain it, and this one
		// drops nothing, so the wake carries exactly the one job.
		let dropped = Arc::new(AtomicU64::new(0));
		let writer = tokio::spawn(writer_task(rx, dropped, sink));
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

	/// **A record lost at a full queue is a fact, not a whisper.** The count
	/// only ever reached a `warn!` — gone with the process, and afterwards
	/// indistinguishable from a record that was never attempted. The writer
	/// writes it down as its own node record ([`DROPPED_KEY`]), first column
	/// the number lost.
	#[tokio::test]
	async fn a_dropped_record_is_written_down() {
		let dir = test_db("dropped_persisted");
		let (tx, rx) = mpsc::channel::<LogJob>(WRITER_CAP);
		// The sink is the production one's shape, aimed at this scratch db:
		// run every job's write, then commit the one batch.
		let sink_dir = dir.to_path_buf();
		let sink = move |jobs: Vec<LogJob>| {
			let mut t = CreateTx::new(&sink_dir).unwrap();
			for (_, at, write) in jobs {
				write(&mut t, at).expect("a log record");
			}
			t.commit().expect("the batch");
		};
		// Seven records were dropped before this wake. The `Arc` is the
		// writer's own, so the count cannot leak into another test's writer.
		let dropped = Arc::new(AtomicU64::new(7));
		let writer = tokio::spawn(writer_task(rx, dropped, sink));
		tx.try_send(job("bystander", record("1.2.3.4").add("bob")))
			.unwrap();
		drop(tx);
		writer.await.unwrap();

		let rows = read_key(&dir, DROPPED_KEY)
			.into_iter()
			.filter(|r| r.format() == "UUUUU")
			.map(|r| {
				[
					r.get::<u64>(0),
					r.get::<u64>(1),
					r.get::<u64>(2),
					r.get::<u64>(3),
					r.get::<u64>(4),
				]
			})
			.collect::<Vec<_>>();
		assert_eq!(rows, vec![[7, 0, 0, 0, 0]], "the loss is written down");
		// The bystander record rode the same batch, unharmed.
		assert_eq!(read_key(&dir, "bystander").len(), 1);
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

	/// **The `u…` shape is not read** (the compatibility rule): a row an
	/// older build wrote is not an ip record here — no ip, no user, no id.
	#[test]
	fn parse_v1_is_not_read() {
		let dir = test_db("v1_refused");
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record(
			"a_log",
			time(1000),
			record(u32::from(std::net::Ipv4Addr::new(1, 2, 3, 4))).add("user1"),
		)
		.unwrap();
		t.commit().unwrap();

		assert!(
			parsed(&dir, "a_log").is_none(),
			"the u… row is not an ip record"
		);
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
	/// called "".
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
	// path into the shared test log (`common::test_env::own_home`), which
	// makes writes inline, and read back only what this run wrote: a
	// record from a previous run can never answer for one of these.

	#[test]
	fn log_actor_roundtrip() {
		let since = own_home_since();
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
		let since = own_home_since();
		let ip: IpAddr = "1.2.3.4".parse().unwrap();
		log_actor_id("rt_view", ip, "alice", 42);
		let v = &logged_since("rt_view", since)[0];
		assert_eq!(v.user.as_deref(), Some("alice"));
		assert_eq!(v.id, Some(Proquint::<u32>::from(42).to_quint()));
		assert_eq!(v.bytes, None);
	}

	#[test]
	fn log_actor_id_bytes_roundtrip() {
		let since = own_home_since();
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
		let since = own_home_since();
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
	///
	/// The third column is the previous life, and a lane with no rows
	/// before it has none to report.
	#[test]
	fn log_boot_marks_the_start() {
		let since = own_home_since();
		let previous = log_boot_try("rt_service", 4501);
		log_boot("rt_service", 4501, previous);
		let v = node_logged_since("rt_service_boot", since);
		assert_eq!(v.len(), 1, "one start, one mark");
		assert_eq!(
			v[0][0],
			version_number(env!("CARGO_PKG_VERSION")),
			"the build it came up on"
		);
		assert_eq!(v[0][1], 4501, "the port it bound");
		assert_eq!(v[0][2], LIFE_ACCOUNTED, "nothing before it to report");
		// A boot has no session behind it, so it is not an ip record.
		assert!(logged_since("rt_service_boot", since).is_empty());
	}

	/// **The crash record is a row with no partner.** A clean stop writes
	/// `<service>_exit`; a crash, a kill and a boot that refused to serve
	/// cannot, so the *next* boot's row carries it — read off the lane's own
	/// rows and never remembered (`previous_life`). A restart loop is then
	/// readable: a run of `_boot` rows and not one `_exit` to close them.
	#[test]
	fn the_previous_life_of_a_lane_is_read_off_its_own_rows() {
		let since = own_home_since();

		// Nothing on record: a first attempt has no previous life
		assert_eq!(log_boot_try("rt_life", 4501), LIFE_ACCOUNTED);
		log_boot("rt_life", 4501, LIFE_ACCOUNTED);
		log_exit("rt_life", 4501, 3);
		assert_eq!(
			log_boot_try("rt_life", 4501),
			LIFE_ACCOUNTED,
			"came up and said goodbye"
		);

		// A try with no boot after it: the attempt never came up
		assert_eq!(log_boot_try("rt_never", 4502), LIFE_ACCOUNTED);
		assert_eq!(
			log_boot_try("rt_never", 4502),
			LIFE_NEVER_CAME_UP,
			"asked twice, and never came up"
		);

		// A boot with no exit after it: the life ended without a word
		assert_eq!(log_boot_try("rt_crashed", 4503), LIFE_ACCOUNTED);
		log_boot("rt_crashed", 4503, LIFE_ACCOUNTED);
		assert_eq!(log_boot_try("rt_crashed", 4503), LIFE_NO_GOODBYE);

		// …and a failed lane's row names the lane, committed before the
		// process that could still have served it is stopped
		log_boot_error("rt_failed", 4504);
		assert_eq!(node_logged_since("rt_failed_boot_error", since), vec![[
			version_number(env!("CARGO_PKG_VERSION")),
			4504,
			0,
			0,
			0
		]]);

		// Three rows for three moments, and the exit's own columns:
		// the build, the port, and how long the lane was up
		assert_eq!(node_logged_since("rt_life_boot_try", since).len(), 2);
		assert_eq!(node_logged_since("rt_life_exit", since), vec![[
			version_number(env!("CARGO_PKG_VERSION")),
			4501,
			3,
			0,
			0
		]]);
	}

	/// The reader that decides "did this lane come up" skips a row it cannot
	/// read: an ip record under a lane's key is not a boot, and its ip read as
	/// a port would be a wrong answer in a right answer's clothes.
	#[test]
	fn a_foreign_row_is_not_a_lane_row() {
		// The log is the home's own `vreji/` — `own_home` mints and empties the
		// home, and every name is derived from it.
		own_home();
		let dir = crate::sonnerie::log_dir();
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record("rt_foreign_boot", time(1000), record("1.2.3.4").add("bob"))
			.unwrap();
		t.commit().unwrap();
		assert_eq!(newest_node("rt_foreign_boot"), None);
	}

	/// samn's writes are the batching writer's now — the same path every
	/// other record takes, so a radio packet can neither block on a
	/// transaction nor panic when one fails.
	#[test]
	fn log_samn_is_one_string_column() {
		let since = own_home_since();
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
		let since = own_home_since();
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

	/// **A key is its own only name** (the compatibility rule): the reader
	/// reports exactly what is on disk, so a renamed spelling is a separate
	/// key and nothing folds two together.
	#[test]
	fn a_renamed_key_keeps_its_own_name() {
		let dir = test_db("renamed");
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record("auth_get_user", time(1000), record("1.2.3.4").add("bob"))
			.unwrap();
		t.commit().unwrap();

		let v = parsed(&dir, "auth_get_user").unwrap();
		assert_eq!(v.key, "auth_get_user", "the key is what was written");
	}

	/// [`node_said`] answers for the id the row carries and for nothing else:
	/// a different id is a different fact, and a key nobody wrote is silence.
	///
	/// The log is the memory, so this is the whole of "say it once" — a
	/// caller that restarts asks the same question of the same rows
	/// (chunk's `chunk_unhealable`, `slepau/chunk/src/unhealable.rs`).
	#[test]
	fn a_said_id_is_told_from_one_never_said() {
		crate::test_env::own_home();
		log_node("rt_said_thing", [7, 5, 0, 0, 0]);

		assert!(node_said("rt_said_thing", 7), "the id the row carries");
		assert!(!node_said("rt_said_thing", 8), "another id is another fact");
		assert!(
			!node_said("rt_never_said_thing", 7),
			"a key with no row says nothing"
		);
		// And an ip-log row under the same key is not a node record: its
		// column 0 is an ip, and reading one as an id is the bug the format
		// check exists for.
		log_actor_id("rt_said_thing", IpAddr::from([1, 2, 3, 4]), "bob", 7);
		assert!(node_said("rt_said_thing", 7), "still only the node row");
	}
}
