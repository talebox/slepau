use std::{
	path::{Path, PathBuf},
	time::Duration,
};

use log::{error, info};
use serde_json::json;
use sonnerie::Record;

use crate::utils::SECS_IN_HOUR;

pub mod retention;

/// Where this box's log lives: `$DB_PATH_LOG`, read **on every call**.
///
/// It was a `lazy_static` once, and that cache had exactly one shape of
/// bug: something logs, the path is fixed for the life of the process, and
/// whoever sets the variable *afterwards* is ignored — a test's throwaway
/// folder, `talebox status`'s `--log`. The records then land wherever the
/// dev environment points, and a test asserting on them reads a folder
/// nobody emptied, so it goes green on the *previous* run's records. That
/// happened; it hid a missing `auth_revoke` write.
///
/// Reading an environment variable costs nothing next to opening a
/// sonnerie transaction, so there is nothing to cache here.
pub fn log_dir() -> Option<PathBuf> { std::env::var_os("DB_PATH_LOG").map(PathBuf::from) }

/// [`log_dir`] for the callers that have no answer without it. Same
/// failure as the `lazy_static`'s `unwrap` before them: a box that doesn't
/// know where its log goes is misconfigured, and says so.
fn log_dir_set() -> PathBuf { log_dir().expect("DB_PATH_LOG isn't set") }

/// Creates a new sonnerie DB at [`log_dir`] if non-existent, **directory
/// included**.
///
/// The folder used to be someone else's job — an unenforced precondition that
/// four callers knew about (`dev setup`, `dev up --node`, `fed.nu`,
/// `stack.nu`) and any new one didn't. Missing it was the worst shape a
/// failure can have: this printed, boot carried on, the port bound, the
/// service announced itself up, and then every request that logged panicked a
/// worker thread for the life of the process.
///
/// So it makes its own folder, and if it cannot, it says so **here** — a box
/// that can't write its log is broken at boot, and that is when a human is
/// looking.
pub fn init() {
	let dir = log_dir_set();
	let dir = dir.as_path();
	std::fs::create_dir_all(dir)
		.unwrap_or_else(|err| panic!("Can't make the log folder at {dir:?}: {err}"));

	let main = dir.join("main");
	if main.exists() {
		return;
	}
	std::fs::OpenOptions::new()
		.create(true)
		.write(true)
		.truncate(true)
		.open(&main)
		.unwrap_or_else(|err| panic!("Can't make the log db at {main:?}: {err}"));
	println!("Created new db at {main:?}");
}

// There is no `transaction()`/`commit()` here any more. They were the raw
// path samn's radio loop wrote through — a blocking transaction per packet,
// and an `.unwrap()` on each, so a full disk killed the loop that was
// merely being logged. Every write goes through [`crate::vreji`]'s batching
// writer now, and leaving a panicking shortcut in the way would only invite
// the next one.

/// The log at `dir`, opened for reading — or the error, for the callers
/// that have somewhere to put it: a request answers 500 where a panic
/// would take the connection's task with it (VREJI-1).
pub fn open_at(dir: &Path) -> std::io::Result<sonnerie::DatabaseReader> {
	sonnerie::DatabaseReader::new(dir)
}

/// [`open_at`] the box's own log ([`log_dir`]).
pub fn open() -> std::io::Result<sonnerie::DatabaseReader> { open_at(&log_dir_set()) }

/// [`open`] for the callers that have no answer without it — the CLI,
/// the tests. A log deleted from under a running box panics here, on
/// purpose: there is nobody to say 500 to.
pub fn db() -> sonnerie::DatabaseReader { open().unwrap() }

/// One record as the JSON row samn's UI reads: the time in nanos, then
/// each column in turn.
///
/// `None` — said once in the log — for a record this reader can't read: a
/// column type it doesn't know (the fork can write `B`, bytes, which
/// nothing here does) or a payload that won't decode. Both used to be a
/// `panic!` inside a request handler; a foreign row is a skip, and its
/// neighbours under the same key are still answered (VREJI-3).
pub fn record_json(r: Record) -> Option<serde_json::Value> {
	let mut v = vec![];
	// The raw stamp: nanos (samn's UI depends on the unit), and nothing a
	// calendar conversion could refuse.
	v.push(json!(r.timestamp_nanos()));
	for (idx, c) in r.format().chars().enumerate() {
		let col = match c {
			'f' => r.get_checked::<f32>(idx).map(|v| json!(v)),
			'F' => r.get_checked::<f64>(idx).map(|v| json!(v)),
			'i' => r.get_checked::<i32>(idx).map(|v| json!(v)),
			'I' => r.get_checked::<i64>(idx).map(|v| json!(v)),
			'u' => r.get_checked::<u32>(idx).map(|v| json!(v)),
			'U' => r.get_checked::<u64>(idx).map(|v| json!(v)),
			's' => r
				.get_checked::<&str>(idx)
				.map(|s| json!(s.escape_default().to_string())),
			a => Err(std::io::Error::new(
				std::io::ErrorKind::InvalidData,
				format!("unknown format column '{a}'"),
			)),
		};
		match col {
			Ok(col) => v.push(col),
			Err(err) => {
				error!(
					"Couldn't read a '{}' record (format {:?}), skipping it: {err}",
					r.key(),
					r.format()
				);
				return None;
			},
		}
	}
	Some(json!(v))
}

#[cfg(test)]
mod tests {
	use sonnerie::{CreateTx, DatabaseReader, record};

	use super::*;
	use crate::test_env::TmpDir;

	/// A column this reader doesn't know was a `panic!` in a request
	/// handler — and the fork can write one (`B`, bytes) that nothing here
	/// reads. It is a logged skip: that record is `None`, and its
	/// neighbours under the same key still come through.
	#[test]
	fn a_foreign_column_is_skipped_not_a_panic() {
		let dir = TmpDir::new("sonnerie-test", "foreign_column");
		std::fs::write(dir.join("main"), "").unwrap();
		let at = |secs: i64| {
			chrono::DateTime::from_timestamp(secs, 0)
				.unwrap()
				.naive_utc()
		};
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record("x_log", at(1000), record(vec![1_u8, 2, 3]))
			.unwrap();
		t.add_record("x_log", at(1001), record(7_u32).add("seven"))
			.unwrap();
		t.commit().unwrap();

		let rows = DatabaseReader::new(&dir)
			.unwrap()
			.get("x_log")
			.into_iter()
			.filter_map(record_json)
			.collect::<Vec<_>>();
		assert_eq!(rows, vec![json!([1_001_000_000_000_u64, 7, "seven"])]);
	}
}

/// The log's upkeep, every 2 hours: this service's retention sweep
/// ([`retention::Sweep`], docs/persistence.md "Retention"), then a major
/// compaction — which is also what applies the sweep's delete markers to
/// `main` and drops them. Both are disk work on the blocking pool: a first
/// sweep over years of readings must not stall the runtime the door
/// answers on.
/// `sweep` is a **function**, asked at every upkeep rather than taken once.
///
/// Retention is a setting now (`storage.log_keep`, docs/auth_super.md §9),
/// and a setting the box only notices at boot is a setting a phone cannot
/// turn. Two hours is the longest it takes to land; `common::knobs` is
/// mtime-cached at a second, so asking costs a `stat` twelve times a day.
pub async fn maintenance_service(
	sweep: impl Fn() -> retention::Sweep,
	mut shutdown_rx: tokio::sync::watch::Receiver<()>,
) {
	let wait = Duration::from_secs(SECS_IN_HOUR * 2);
	loop {
		// Sleep first, work second. An immediate compact on boot races
		// with the services writing their first records (WouldBlock on the
		// file lock) and there is nothing to compact on a fresh DB anyway;
		// a box that was down doesn't need its records compacted in the
		// first second, and 2h later is when the next one would have run.
		tokio::select! {
			_ = tokio::time::sleep(wait) => {
			}
			_ = shutdown_rx.changed() => {
				 break;
			}
		}
		let sweep = sweep();
		let dir = log_dir_set();
		let upkeep = tokio::task::spawn_blocking(move || {
			match sweep.run(&dir, crate::utils::get_secs()) {
				Ok(swept) if swept.is_nothing() => {},
				Ok(swept) => info!("Retention ({:?}): {swept}.", sweep.dataset),
				Err(err) => error!("Couldn't sweep the log: {err}"),
			}
			match sonnerie::compact(&dir, true) {
				Ok(v) => info!("Compacted {} records.", v),
				Err(err) => error!("Couldn't compact {err:?}"),
			}
		});
		if let Err(err) = upkeep.await {
			error!("The log's upkeep died: {err}");
		}
		info!("Next compaction in {}h", wait.as_secs() / SECS_IN_HOUR);
	}
}
