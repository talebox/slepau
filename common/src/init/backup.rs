//! Backups: the pool seals, the plaintext dumps are on their way out.
//!
//! The 2-hourly trigger is the one this module always had. What changed
//! is what it does with it:
//!
//! - **The pool seals.** `DB → serde_json → pool.snapshot(dataset)`,
//!   content-defined-chunked and deduped, on the 2-hourly tick *and* on a
//!   debounced [`super::notify_saved`]. [`SEAL_DEBOUNCE_SECS`] after a
//!   burst of saves settles, one snapshot covers all of them: the RPO
//!   against the local disk is seconds, not hours.
//! - **The first seal is budgeted.** [`POOL_SEAL_MAX_BYTES`] of *new*
//!   sealed bytes per pass; `BudgetExhausted` is a pause, logged as
//!   progress and resumed [`SEAL_RESUME_SECS`] later. First boot after an
//!   upgrade on Pi-class hardware must not look like a hang.
//! - **Scrub and GC run on a schedule** and every pass writes a vreji
//!   record (`pool_seal`, `pool_scrub`, `pool_gc`, `pool_shortfall`).
//!   Operating even one pool blind is how data dies silently.
//! - **The sealed sequence is published** ([`sealed_seq`],
//!   [`pending_seq`], [`sealed_seq_watch`]) — the seam durable-ack hangs
//!   from. `chunk` hands `pending_seq` back with every write's outcome;
//!   `common::socket` broadcasts the `sealed` resource off the watch.
//!
//! ## The legacy plaintext backups — decided here, per the plan
//!
//! They stay, and they stop accumulating. `DB_BACKUP_FOLDER` keeps its
//! 2-hourly plaintext JSON dump and [`super::init`] still reads them, so
//! the pool is an addition and never a one-way door. What is new is that
//! the same retention the pool prunes heads with (`DB_BACKUP_KEEP`,
//! default `90d,12m`) now prunes them, so plaintext beside an encrypted
//! pool is bounded instead of forever. An operator who has come to trust
//! the pool sets `DB_BACKUP_LEGACY=0` and they stop appearing; nothing
//! deletes them for anybody automatically, because the honest moment to
//! earn that is M2's exit hatch, not a flag flip.

use std::{fs, path::Path, time::Duration};

pub use client::proto::Sealed;
use log::{error, info, warn};
use pool::{
	head::SignedHead, scrub::GC_GRACE_SECS, seal::Address, Budget, Policy, Pool, PoolError,
};
use serde::Serialize;
use tokio::{sync::watch, time};

use crate::{
	conf::Conf,
	utils::{
		get_secs, LockedAtomic, DB_BACKUP_KEEP, DB_BACKUP_LEGACY, SECS_IN_DAY, SECS_IN_HOUR,
		SECS_START_OF_TALEBOX,
	},
	vreji::log_node,
	Cache,
};

/// The 2-hourly trigger this module always had.
const BACKUP_EVERY_SECS: u64 = SECS_IN_HOUR * 2;
/// How long a burst of saves settles before it becomes one seal. Five
/// seconds: long enough that a typist's stream of edits collapses into a
/// single snapshot, short enough that "the write is sealed" arrives while
/// the person who made it is still looking at the screen.
pub const SEAL_DEBOUNCE_SECS: u64 = 5;
/// How soon a budget-paused seal picks up again. The pause exists to keep
/// the box answering HTTP, not to slow the work down.
const SEAL_RESUME_SECS: u64 = 5;
/// Re-hash every blob daily. Cheap on a family-sized pool, and a day is
/// the longest anybody should be storing a corrupt blob without knowing.
const SCRUB_EVERY_SECS: u64 = SECS_IN_DAY;
/// Retention, mark-from-heads, then the freshness-gated sweep. Daily, and
/// deliberately not more often: a sweep that runs constantly is a sweep
/// nobody reads the records of.
const GC_EVERY_SECS: u64 = SECS_IN_DAY;

lazy_static::lazy_static! {
	/// New sealed bytes one pass may write before pausing. 64 MiB keeps a
	/// Pi answering while it works through a first big seal; `0` uncaps it.
	pub static ref POOL_SEAL_MAX_BYTES: u64 = std::env::var("POOL_SEAL_MAX_BYTES")
		.ok()
		.and_then(|v| v.parse().ok())
		.unwrap_or(64 * 1024 * 1024);
	/// Milliseconds to rest after each newly written blob. Off by default;
	/// a loaded Pi is the machine that wants it.
	pub static ref POOL_SEAL_PACE_MS: u64 = std::env::var("POOL_SEAL_PACE_MS")
		.ok()
		.and_then(|v| v.parse().ok())
		.unwrap_or(0);
}

fn budget() -> Budget {
	Budget {
		max_new_bytes: (*POOL_SEAL_MAX_BYTES > 0).then_some(*POOL_SEAL_MAX_BYTES),
		max_new_blobs: None,
		pace: (*POOL_SEAL_PACE_MS > 0).then(|| Duration::from_millis(*POOL_SEAL_PACE_MS)),
	}
}

// The durable-ack seam lives on [`Conf`]: `conf.sealed()`,
// `conf.sealed_seq()`, `conf.pending_seq()`, `conf.sealed_watch()`. It was
// a process-global static until the one binary put five services in one
// process, where "what has this node sealed" has five different answers.

pub async fn backup_service<T: Serialize>(
	conf: &'static Conf,
	cache: LockedAtomic<Cache>,
	db: LockedAtomic<T>,
	mut shutdown_rx: watch::Receiver<()>,
) {
	let dataset = conf.pool_dataset.clone();
	let pool = super::pool();
	if let Some(pool) = pool {
		// Where the last run left off, before anyone can ask
		match pool.high_water(&dataset) {
			Ok(high) => {
				let secs = pool
					.latest_head(&dataset)
					.ok()
					.flatten()
					.map(|v| v.head.secs)
					.unwrap_or(0);
				info!("Pool dataset '{dataset}' is at seq {}.", high.seq);
				conf.publish_sealed(high.seq, secs);
			},
			Err(err) => error!("Couldn't read '{dataset}''s high-water: {err}"),
		}
	}

	let backup_folder = Path::new(conf.db_backup_folder.as_str());
	if *DB_BACKUP_LEGACY && !backup_folder.is_dir() {
		match fs::create_dir_all(backup_folder) {
			Ok(()) => info!("Created {backup_folder:?}."),
			Err(err) => error!("Couldn't create {backup_folder:?}: {err}"),
		}
	}

	// Neither of these runs at boot: a scrub of a big pool the moment the
	// service comes up is the "looks like a hang" failure again
	let mut next_scrub = get_secs() + SCRUB_EVERY_SECS;
	let mut next_gc = get_secs() + GC_EVERY_SECS;
	// A seal that is owed but not yet due: the debounce, and the resume
	// after a budget ran out
	let mut seal_at: Option<u64> = None;

	loop {
		let now = get_secs();
		let next_backup = cache.read().unwrap().last_backup + BACKUP_EVERY_SECS;

		if now >= next_backup {
			cache.write().unwrap().last_backup = now;
			legacy_backup(&db, backup_folder, now);
			// The loop's own save must not schedule another seal, or the
			// two would chase each other every five seconds forever
			super::save_db_quiet(conf, &db, false);
			seal_at = Some(now);
		}
		if seal_at.is_some_and(|at| now >= at) {
			seal_at = match seal(conf, pool, &dataset, &db).await {
				// The budget ran out: pick up where we left off, soon
				Some(Paused) => Some(get_secs() + SEAL_RESUME_SECS),
				_ => None,
			};
		}
		if now >= next_scrub {
			scrub(pool).await;
			next_scrub = get_secs() + SCRUB_EVERY_SECS;
		}
		if now >= next_gc {
			gc(pool).await;
			next_gc = get_secs() + GC_EVERY_SECS;
		}

		let wake = [next_backup, next_scrub, next_gc]
			.into_iter()
			.chain(seal_at)
			.min()
			.unwrap_or(next_backup);
		let wait = Duration::from_secs(wake.saturating_sub(get_secs()));
		tokio::select! {
			_ = time::sleep(wait) => {},
			// The debounce. Every save pushes the seal out again, so a
			// burst is one snapshot; the 2-hourly tick is what bounds a
			// stream of saves that never settles.
			_ = conf.saved() => {
				seal_at = Some(get_secs() + SEAL_DEBOUNCE_SECS);
			},
			_ = shutdown_rx.changed() => break,
		}
	}

	// The last thing a node does is make the last thing it did durable.
	// It seals the *live* DB, not the file, so it covers every write the
	// server accepted before the listener stopped — which is why
	// `common::node::Slepau::run` saves only after this has returned.
	seal(conf, pool, &dataset, &db).await;
}

/// A seal that stopped on its budget rather than finishing.
struct Paused;

/// One snapshot. `None` when there's no pool to seal into.
async fn seal<T: Serialize>(
	conf: &Conf,
	pool: Option<&'static Pool>,
	dataset: &str,
	db: &LockedAtomic<T>,
) -> Option<Paused> {
	let pool = pool?;
	let plain = {
		let Ok(db) = db.read() else {
			error!("DB is poisoned; not sealing a snapshot we can't trust.");
			return None;
		};
		match serde_json::to_vec(&*db) {
			Ok(v) => v,
			Err(err) => {
				error!("Couldn't serialize the DB to seal it: {err}");
				return None;
			},
		}
	};

	let name = dataset.to_owned();
	let budget = budget();
	// zstd + AEAD over the whole DB is not something to do on the runtime
	let done =
		tokio::task::spawn_blocking(move || pool.snapshot(&name, &plain, &budget)).await;

	match done {
		Ok(Ok((head, stats))) => {
			let secs = get_secs().saturating_sub(stats.secs);
			info!(
				"Sealed '{dataset}' at seq {}: {} chunks ({} new, {} bytes) in {secs}s.",
				head.head.seq, stats.chunks, stats.new_chunks, stats.sealed_bytes
			);
			// (seq, chunks, new chunks, sealed bytes, seconds)
			log_node("pool_seal", [
				head.head.seq,
				stats.chunks as u64,
				stats.new_chunks as u64,
				stats.sealed_bytes,
				secs,
			]);
			conf.publish_sealed(head.head.seq, head.head.secs);
			durability(pool, &head);
			None
		},
		// Not a failure: a pause. Everything sealed so far is in the store,
		// so the next pass costs only what's left.
		Ok(Err(PoolError::BudgetExhausted(stats))) => {
			info!(
				"Sealing '{dataset}' paused after {} new chunks ({} bytes); \
				resuming in {SEAL_RESUME_SECS}s.",
				stats.new_chunks, stats.sealed_bytes
			);
			Some(Paused)
		},
		Ok(Err(err)) => {
			error!("Couldn't seal '{dataset}': {err}");
			None
		},
		Err(err) => {
			error!("The seal task went down: {err}");
			None
		},
	}
}

/// Claims the new head's manifest against the placement policy.
///
/// A pool of one is always short of `copies: 2` across households. That
/// is a **state**, not an error — it is the amber the safety screen reads
/// — so it is logged at info and recorded, never raised.
fn durability(pool: &Pool, head: &SignedHead) {
	let manifest: Address = head.head.manifest;
	match pool.ensure_durable(&manifest, &Policy::default(), &[pool.self_node()]) {
		Ok(d) => {
			let Some(short) = &d.shortfall else { return };
			info!(
				"'{}' seq {} has {} of {} copies across {} household(s) — \
				a pool of one is amber, not broken.",
				head.head.dataset, head.head.seq, short.have, short.wanted, d.households
			);
			// (seq, wanted, have, copies, households)
			log_node("pool_shortfall", [
				head.head.seq,
				short.wanted as u64,
				short.have as u64,
				d.copies as u64,
				d.households as u64,
			]);
		},
		Err(err) => error!("Couldn't claim {manifest}: {err}"),
	}
}

async fn scrub(pool: Option<&'static Pool>) {
	let Some(pool) = pool else { return };
	match tokio::task::spawn_blocking(move || pool.scrub()).await {
		Ok(Ok(r)) => {
			if r.is_clean() {
				info!(
					"Scrub: {} blob(s), {} bytes, all verified.",
					r.checked, r.bytes
				);
			} else {
				error!(
					"Scrub: {} of {} blob(s) do not match their address: {:?}",
					r.corrupt.len(),
					r.checked,
					r.corrupt
				);
			}
			// (checked, bytes, corrupt, seconds, -)
			log_node("pool_scrub", [
				r.checked as u64,
				r.bytes,
				r.corrupt.len() as u64,
				get_secs().saturating_sub(r.secs),
				0,
			]);
		},
		Ok(Err(err)) => error!("Couldn't scrub the pool: {err}"),
		Err(err) => error!("The scrub task went down: {err}"),
	}
}

async fn gc(pool: Option<&'static Pool>) {
	let Some(pool) = pool else { return };
	let done =
		tokio::task::spawn_blocking(move || pool.gc(&Policy::default(), GC_GRACE_SECS)).await;
	match done {
		Ok(Ok(r)) => {
			match &r.skipped {
				// The freshness gate: nothing was deleted, and it says why
				Some(why) => info!("GC {why}"),
				None => info!(
					"GC: {} head(s) kept, {} dropped, {} blob(s) marked, {} swept ({} bytes).",
					r.heads_kept, r.heads_dropped, r.marked, r.swept, r.bytes_freed
				),
			}
			// (heads kept, heads dropped, marked, swept, bytes freed)
			log_node("pool_gc", [
				r.heads_kept as u64,
				r.heads_dropped as u64,
				r.marked as u64,
				r.swept as u64,
				r.bytes_freed,
			]);
		},
		Ok(Err(err)) => error!("Couldn't GC the pool: {err}"),
		Err(err) => error!("The GC task went down: {err}"),
	}
}

/// The 2-hourly plaintext dump, and the retention that now bounds it.
fn legacy_backup<T: Serialize>(db: &LockedAtomic<T>, folder: &Path, now: u64) {
	if !*DB_BACKUP_LEGACY {
		return;
	}
	let file = folder.join(format!(
		"{}.json",
		(now - SECS_START_OF_TALEBOX) / SECS_IN_DAY /*Closest number to days since EPOCH to lower that to something more readable */
	));
	let Ok(guard) = db.read() else {
		warn!("DB is poisoned; skipping the legacy backup.");
		return;
	};
	let data = serde_json::to_string(&*guard).unwrap();
	drop(guard);

	if let Err(err) = fs::write(&file, data) {
		error!("Couldn't backup to: {err:?}");
		return;
	}
	info!("Backed up to {file:?}.");
	prune_backups(folder);
}

/// Applies `DB_BACKUP_KEEP` to the plaintext dumps, with the pool's own
/// retention arithmetic — one policy read in two places.
///
/// Their file names are days-since-talebox, which is a sequence and a
/// timestamp at once, so they drop straight into `Retention::select`.
fn prune_backups(folder: &Path) {
	let Ok(dir) = fs::read_dir(folder) else {
		return;
	};
	let files: Vec<(u64, std::path::PathBuf)> = dir
		.filter_map(|e| e.ok())
		.filter_map(|e| {
			let name = e.file_name().into_string().ok()?;
			let days: u64 = name.strip_suffix(".json")?.parse().ok()?;
			Some((days, e.path()))
		})
		.collect();
	let ages: Vec<(u64, u64)> = files
		.iter()
		.map(|(days, _)| (*days, SECS_START_OF_TALEBOX + days * SECS_IN_DAY))
		.collect();
	let keep = DB_BACKUP_KEEP.select(&ages);
	for (days, path) in files {
		if keep.contains(&days) {
			continue;
		}
		match fs::remove_file(&path) {
			Ok(()) => info!("Retention ({}) dropped {path:?}.", *DB_BACKUP_KEEP),
			Err(err) => error!("Couldn't drop {path:?}: {err}"),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::test_env::TmpDir;

	/// A directory of our own, taken away again when the test passes.
	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("common_backup", test) }

	/// Days-since-talebox for a timestamp, i.e. a backup's file name.
	fn day(secs: u64) -> u64 { (secs - SECS_START_OF_TALEBOX) / SECS_IN_DAY }

	#[test]
	fn retention_bounds_the_plaintext_dumps() {
		let dir = tmp_dir("prune");
		let today = day(get_secs());
		// Two years of daily dumps, exactly as the loop would have written
		for d in (today - 730)..=today {
			fs::write(dir.join(format!("{d}.json")), "{}").unwrap();
		}
		fs::write(dir.join("not-a-backup.txt"), "leave me").unwrap();

		prune_backups(&dir);

		let left: Vec<u64> = fs::read_dir(&dir)
			.unwrap()
			.filter_map(|e| e.ok())
			.filter_map(|e| {
				e.file_name()
					.into_string()
					.ok()?
					.strip_suffix(".json")?
					.parse()
					.ok()
			})
			.collect();
		assert!(
			left.len() < 731,
			"the default 90d,12m keeps less than everything, got {}",
			left.len()
		);
		assert!(left.contains(&today), "today's dump survives");
		assert!(left.contains(&(today - 1)), "so does yesterday's");
		assert!(
			!left.contains(&(today - 400)),
			"a dump from last year doesn't"
		);
		assert!(
			dir.join("not-a-backup.txt").is_file(),
			"a backup folder is a place humans drop things"
		);
	}

	#[test]
	fn a_node_without_a_pool_promises_nothing() {
		// Starts empty, and `chunk` reads exactly this to decide whether a
		// write's outcome carries a sequence at all. `zarci` because no
		// other test in this binary seals under it.
		let conf = crate::conf::Conf::of("zarci");
		assert_eq!(conf.sealed_seq(), None);
		assert_eq!(conf.pending_seq(), None);
	}
}
