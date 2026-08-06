use std::{
	net::{IpAddr, Ipv4Addr},
	sync::OnceLock,
};

use chrono::Utc;
use log::error;
use serde::Serialize;
use sonnerie::{record, CreateTx, Record, RecordBuilder, WriteFailure};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

use crate::{proquint::Proquint, sonnerie::DB_PATH_LOG};

pub fn ip_to_u32(ip: IpAddr) -> u32 {
	match ip {
		IpAddr::V4(v4) => v4.into(),
		// v4-mapped v6 addresses (::ffff:1.2.3.4) unwrap to their v4.
		// Any other v6 still aggregates into 0.0.0.0 until the
		// record schema grows a v6 column.
		IpAddr::V6(v6) => v6.to_ipv4_mapped().map(u32::from).unwrap_or(0),
	}
}

#[derive(Serialize)]
pub struct RecordValues {
	pub key: String,
	/// Seconds since UNIX_EPOCH.
	pub time: u64,
	pub ip: String,
	pub user: Option<String>,
	pub id: Option<String>,
}
impl RecordValues {
	/// Parses an ip-log record (format `u[s[U...]]`).
	///
	/// Returns `None` for records logged with any other schema,
	/// instead of panicking on unexpected column types.
	pub fn parse(r: &Record) -> Option<Self> {
		let f = r.format();
		if !f.starts_with('u') {
			return None;
		}
		let user = (f.as_bytes().get(1) == Some(&b's')).then(|| r.get::<String>(1));
		let id = (f.as_bytes().get(2) == Some(&b'U')).then(|| {
			let v = r.get::<u64>(2);
			if v <= u32::MAX.into() {
				Proquint::<u32>::from(v as u32).to_quint()
			} else {
				Proquint::<u64>::from(v).to_quint()
			}
		});
		Some(Self {
			key: r.key().into(),
			time: r.timestamp_nanos() / 1_000_000_000, // Seconds
			ip: Ipv4Addr::from(r.get::<u32>(0)).to_string(),
			user,
			id,
		})
	}
}

/// A single record write, boxed so it can cross to the writer task.
type LogWrite = Box<dyn FnOnce(&mut CreateTx) -> Result<(), WriteFailure> + Send>;
/// Jobs are (key, write); the key is needed to keep records
/// ordered within a batched transaction.
type LogJob = (String, LogWrite);

static WRITER: OnceLock<UnboundedSender<LogJob>> = OnceLock::new();

/// All log writes go through a single task that batches queued records
/// into one transaction, so handlers never block on disk I/O.
///
/// Returns `None` when there's no tokio runtime (e.g. in tests).
fn writer() -> Option<&'static UnboundedSender<LogJob>> {
	if WRITER.get().is_none() {
		let handle = tokio::runtime::Handle::try_current().ok()?;
		let (tx, rx) = mpsc::unbounded_channel::<LogJob>();
		handle.spawn(writer_task(rx));
		// On a race the loser's task sees a closed channel and exits.
		let _ = WRITER.set(tx);
	}
	WRITER.get()
}

async fn writer_task(mut rx: UnboundedReceiver<LogJob>) {
	let mut jobs: Vec<LogJob> = Vec::new();
	loop {
		jobs.clear();
		match rx.recv().await {
			Some(job) => jobs.push(job),
			None => break, // channel closed, shutting down
		}
		// Batch whatever else is already queued
		while let Ok(job) = rx.try_recv() {
			jobs.push(job);
		}
		// Records must be ordered by key within a transaction
		jobs.sort_by(|a, b| a.0.cmp(&b.0));

		write_batch(jobs.drain(..));
	}
}

fn write_batch(jobs: impl Iterator<Item = LogJob>) {
	// `DB_PATH_LOG` is required config and `common::sonnerie`'s static
	// panics without it. Logging must never be the thing that kills a
	// process, and the sharpest case is `talebox`'s crash-loop rollback:
	// it writes its record before any service has read any config, and a
	// panic there would strand a node between two binaries.
	if std::env::var_os("DB_PATH_LOG").is_none() {
		error!("DB_PATH_LOG isn't set; dropping log record(s).");
		return;
	}
	let mut t = match CreateTx::new(DB_PATH_LOG.as_path()) {
		Ok(t) => t,
		Err(err) => {
			error!("Couldn't create log transaction: {err:?}");
			return;
		},
	};
	let mut wrote = false;
	for (name, write) in jobs {
		match write(&mut t) {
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

/// One record, stamped now, ready for whichever path writes it.
fn job(name: &str, values: impl RecordBuilder + Send + 'static) -> LogJob {
	let name = name.to_owned();
	let time = Utc::now().naive_utc();
	let write_name = name.clone();
	(
		name,
		Box::new(move |t: &mut CreateTx| t.add_record(&write_name, time, values)),
	)
}

/// Writes a single record, best-effort.
///
/// Logging must never crash business logic, so failures
/// (full disk, corrupt db, ...) are logged, not propagated.
fn log(name: &str, values: impl RecordBuilder + Send + 'static) {
	let job = job(name, values);
	match writer() {
		Some(w) => {
			if let Err(returned) = w.send(job) {
				// Writer task is gone, fall back to a blocking write
				write_batch(std::iter::once(returned.0));
			}
		},
		// No runtime: blocking write
		None => write_batch(std::iter::once(job)),
	}
}

pub fn log_ip(name: &str, ip: IpAddr) { log(name, record(ip_to_u32(ip))); }
pub fn log_ip_user(name: &str, ip: IpAddr, user: &str) {
	log(name, record(ip_to_u32(ip)).add(user.to_owned()));
}
pub fn log_ip_user_id(name: &str, ip: IpAddr, user: &str, id: u64) {
	log(name, record(ip_to_u32(ip)).add(user.to_owned()).add(id));
}
pub fn log_ip_user_id_bytes(name: &str, ip: IpAddr, user: &str, id: u64, size: u32) {
	log(
		name,
		record(ip_to_u32(ip)).add(user.to_owned()).add(id).add(size),
	);
}

/// A record the node writes about itself — no ip, no user, five u64
/// columns whose meaning is the record's name. What the pool loop and the
/// release lane log:
///
/// | key | columns |
/// |---|---|
/// | `pool_seal` | seq, chunks, new chunks, sealed bytes, seconds |
/// | `pool_shortfall` | seq, copies wanted, copies had, copies, households |
/// | `pool_scrub` | blobs checked, bytes, corrupt, seconds, — |
/// | `pool_gc` | heads kept, heads dropped, marked, swept, bytes freed |
/// | `release_update` | version from, version to, when, —, — |
/// | `release_rollback` | version from, version to, failed starts, grace window, when |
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
	use sonnerie::DatabaseReader;

	use super::*;
	use crate::test_env::TmpDir;

	/// A fresh sonnerie DB in a temp dir of its own, taken away again when
	/// the test passes.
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

	#[test]
	fn parse_ip_only() {
		let dir = test_db("ip_only");
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record(
			"a_log",
			time(1000),
			record(u32::from(Ipv4Addr::new(1, 2, 3, 4))),
		)
		.unwrap();
		t.commit().unwrap();

		let records = read_key(&dir, "a_log");
		let v = RecordValues::parse(&records[0]).unwrap();
		assert_eq!(v.key, "a_log");
		assert_eq!(v.time, 1000);
		assert_eq!(v.ip, "1.2.3.4");
		assert_eq!(v.user, None);
		assert_eq!(v.id, None);
	}

	#[test]
	fn parse_full_record() {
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

		let records = read_key(&dir, "b_log");
		let v = RecordValues::parse(&records[0]).unwrap();
		assert_eq!(v.user.as_deref(), Some("user1"));
		assert_eq!(v.id, Some(Proquint::<u32>::from(42).to_quint()));
	}

	#[test]
	fn parse_skips_foreign_schemas() {
		let dir = test_db("foreign_schemas");
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record("c_sensor", time(3000), record(21.5_f32))
			.unwrap();
		t.commit().unwrap();

		let records = read_key(&dir, "c_sensor");
		assert!(RecordValues::parse(&records[0]).is_none());
	}

	#[test]
	fn v4_mapped_v6_unwraps() {
		let mapped: IpAddr = "::ffff:1.2.3.4".parse().unwrap();
		assert_eq!(ip_to_u32(mapped), u32::from(Ipv4Addr::new(1, 2, 3, 4)));

		let v6: IpAddr = "2001:db8::1".parse().unwrap();
		assert_eq!(ip_to_u32(v6), 0);
	}
}
