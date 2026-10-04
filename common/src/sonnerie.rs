use std::{
	path::{Path, PathBuf},
	time::Duration,
};

use log::{error, info, warn};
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

/// The node record a boot writes when it reaps an abandoned commit
/// placeholder — see [`report_abandoned_transactions`].
const ABANDONED_KEY: &str = "vreji_abandoned";

/// Removes the log folder's abandoned transaction placeholders and returns
/// how many it removed.
///
/// An empty `tx.*` is a writer's **reservation that outlived its commit**:
/// [`sonnerie::CreateTx::commit`] names its file with a 0-byte `create_new`
/// placeholder, then renames the data — written to a separate `.tmp` — over
/// it, so a process that dies in between leaves the placeholder behind. The
/// release flip's own write window is the one an audit of a real box caught:
/// 6 of 10 `tx.*` files were 0 bytes, their timestamps right beside the
/// `release_update` rows. Nothing was ever written into such a file, so
/// reaping loses nothing; a reader skips it as empty and
/// `transaction_paths()` never lists it, so the crate's own compaction would
/// never remove it — which is how it accumulates for ever, unseen.
///
/// `main` is a transaction too, and an empty one is a fresh DB rather than
/// an abandonment, so it is never touched.
///
/// Run by the upkeep beside the compaction ([`maintenance_service`]) and
/// once at boot ([`report_abandoned_transactions`]).
pub fn reap_abandoned_transactions(dir: &Path) -> std::io::Result<u64> {
	let reader = sonnerie::DatabaseReader::new(dir)?;
	let mut reaped = 0;
	for path in reader.empty_transaction_files() {
		if path.file_name().is_some_and(|name| name == "main") {
			continue;
		}
		match std::fs::remove_file(path) {
			Ok(()) => reaped += 1,
			// A concurrent boot reaped it first — nothing to report.
			Err(err) if err.kind() == std::io::ErrorKind::NotFound => {},
			Err(err) => return Err(err),
		}
	}
	Ok(reaped)
}

/// A boot's account of those placeholders: reaps them and, when it found
/// any, warns and writes [`ABANDONED_KEY`] so the count also survives the
/// process that saw it.
///
/// Called beside every service's boot mark ([`crate::node::Slepau::bind`]).
/// Reaping here as well as in the upkeep is what keeps the record one per
/// node and not one per service: the first service up clears the folder and
/// counts what was there, and its neighbours find nothing. The upkeep's
/// first pass is two hours away, so a node that keeps crash-looping before
/// it would otherwise keep the dead files.
pub fn report_abandoned_transactions() {
	// A service that logs nowhere has no folder to check and nowhere to put
	// the fact — not an error, and never a panic at boot (`write_batch` set
	// that rule for logging already).
	let Some(dir) = log_dir() else { return };
	match reap_abandoned_transactions(&dir) {
		Ok(0) => {},
		Ok(n) => {
			warn!(
				"Found and reaped {n} abandoned log transaction(s): a writer reserved each file and its commit never landed."
			);
			crate::vreji::log_node(ABANDONED_KEY, [n, 0, 0, 0, 0]);
		},
		Err(err) => error!("Couldn't reap abandoned log transactions: {err}"),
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
			// The abandoned placeholders a compaction cannot see (it lists
			// only real transactions): reaped, and said so — a failed commit
			// is a fact about the box, not a file to leave lying.
			match reap_abandoned_transactions(&dir) {
				Ok(0) => {},
				Ok(n) => warn!(
					"Reaped {n} abandoned log transaction(s): a writer's commit never landed."
				),
				Err(err) => error!("Couldn't reap abandoned log transactions: {err}"),
			}
		});
		if let Err(err) = upkeep.await {
			error!("The log's upkeep died: {err}");
		}
		info!("Next compaction in {}h", wait.as_secs() / SECS_IN_HOUR);
	}
}

#[cfg(test)]
mod tests {
	use sonnerie::{CreateTx, DatabaseReader, record};

	use super::*;
	use crate::test_env::{TmpDir, log_db_since, node_logged_since};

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

	/// **A placeholder whose commit never landed is reaped; a committed
	/// transaction is not.** Six of the ten `tx.*` files an audit of a real
	/// box found were zero bytes — each a `CreateTx` placeholder
	/// (`create_new`) whose `commit_to` never renamed data over it. A reader
	/// skips an empty file and `transaction_paths()` never lists it, so
	/// compaction alone leaves it for ever. Reaping it loses nothing (no
	/// record was ever written into it); the non-empty `tx.*` beside it is a
	/// real, readable commit and stays.
	#[test]
	fn an_abandoned_placeholder_is_reaped_and_a_commit_kept() {
		let dir = TmpDir::new("sonnerie-test", "reap_abandoned");
		std::fs::write(dir.join("main"), "").unwrap();
		let at = |secs: i64| {
			chrono::DateTime::from_timestamp(secs, 0)
				.unwrap()
				.naive_utc()
		};
		// The first commit lands in `main` (it is empty); with `main`
		// non-empty the next one is a real `tx.*` file — the shape the four
		// readable files in that directory had.
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record("x_log", at(1000), record(1_u32)).unwrap();
		t.commit().unwrap();
		let mut t = CreateTx::new(&dir).unwrap();
		t.add_record("x_log", at(1001), record(2_u32)).unwrap();
		t.commit().unwrap();
		let committed = std::fs::read_dir(&dir)
			.unwrap()
			.filter_map(|e| e.ok())
			.map(|e| e.file_name().into_string().unwrap())
			.filter(|n| n.starts_with("tx."))
			.collect::<Vec<_>>();
		assert_eq!(
			committed.len(),
			1,
			"one real transaction file: {committed:?}"
		);
		assert_ne!(
			std::fs::metadata(dir.join(&committed[0])).unwrap().len(),
			0,
			"a commit is not empty"
		);

		// Two placeholders a dead writer left: reserved, never written.
		std::fs::write(dir.join("tx.0000000000000001"), "").unwrap();
		std::fs::write(dir.join("tx.0000000000000002"), "").unwrap();

		assert_eq!(reap_abandoned_transactions(&dir).unwrap(), 2);
		assert!(!dir.join("tx.0000000000000001").exists());
		assert!(!dir.join("tx.0000000000000002").exists());
		assert!(dir.join(&committed[0]).exists(), "the commit is kept");
		assert_eq!(
			DatabaseReader::new(&dir)
				.unwrap()
				.get("x_log")
				.into_iter()
				.count(),
			2,
			"both records still read"
		);
	}

	/// A boot says how many it found — a `vreji_abandoned` node record — and
	/// clears them, so the row is one per boot and the dead file is not left
	/// for the next reader to wonder at. The count is `>= 1` rather than
	/// exactly one because this is the shared test log: a neighbour may have
	/// left a placeholder of its own.
	#[test]
	fn a_boot_reports_the_placeholders_it_reaps() {
		let since = log_db_since();
		let dir = log_dir().expect("log_db set DB_PATH_LOG");
		std::fs::write(dir.join("tx.00000000000000dd"), "").unwrap();
		report_abandoned_transactions();
		assert!(!dir.join("tx.00000000000000dd").exists());
		let rows = node_logged_since(ABANDONED_KEY, since);
		assert_eq!(rows.len(), 1, "one boot, one count");
		assert!(rows[0][0] >= 1, "the placeholder was found: {rows:?}");
	}
}
