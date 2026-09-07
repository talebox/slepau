use std::{
	path::{Path, PathBuf},
	time::Duration,
};

use log::info;
use serde_json::json;
use sonnerie::Record;

use crate::utils::SECS_IN_HOUR;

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

pub fn record_json(r: Record) -> serde_json::Value {
	let mut v = vec![];
	// Nanos (samn's UI depends on this), 0 on out-of-range dates
	// instead of a `null` that would slip into consumers.
	v.push(json!(
		r.time().and_utc().timestamp_nanos_opt().unwrap_or_default()
	));
	for (idx, c) in r.format().chars().enumerate() {
		v.push(match c {
			'f' => json!(r.get::<f32>(idx)),
			'F' => json!(r.get::<f64>(idx)),
			'i' => json!(r.get::<i32>(idx)),
			'I' => json!(r.get::<i64>(idx)),
			'u' => json!(r.get::<u32>(idx)),
			'U' => json!(r.get::<u64>(idx)),
			's' => json!(r.get::<&str>(idx).escape_default().to_string()),
			a => panic!("unknown format column '{a}'"),
		});
	}
	json!(v)
}

pub async fn compact_service(mut shutdown_rx: tokio::sync::watch::Receiver<()>) {
	let wait = Duration::from_secs(SECS_IN_HOUR * 2);
	loop {
		// Sleep first, compact second. An immediate compact on boot races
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
		match sonnerie::compact(log_dir_set().as_path(), true) {
			Ok(v) => info!("Compacted {} records.", v),
			Err(err) => log::error!("Couldn't compact {err:?}"),
		}
		info!("Next compaction in {}h", wait.as_secs() / SECS_IN_HOUR);
	}
}
