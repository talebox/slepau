//! Backups: the pool seals, and nothing is dumped in the clear.
//!
//! The 2-hourly trigger is the one this module always had. What changed
//! is what it does with it:
//!
//! - **The pool seals.** `DB → serde_json → a spool file →
//!   pool.snapshot_reader(dataset)`, content-defined-chunked and deduped,
//!   on the 2-hourly tick *and* on a debounced [`super::notify_saved`].
//!   [`SEAL_DEBOUNCE_SECS`] after a burst of saves settles, one snapshot
//!   covers all of them: the RPO against the local disk is seconds, not
//!   hours. The spool is there because the corpus may not be in RAM
//!   (docs/ram.md, S2) — see [`Spool`].
//! - **The first seal is budgeted.** `POOL_SEAL_MAX_BYTES` of *new*
//!   sealed bytes per pass; `BudgetExhausted` is a pause, logged as
//!   progress and resumed [`SEAL_RESUME_SECS`] later. First boot after an
//!   upgrade on Pi-class hardware must not look like a hang.
//! - **Scrub and GC run on a schedule** and every pass writes a vreji
//!   record (`pool_seal:<dataset>`, `pool_scrub`, `pool_gc`,
//!   `pool_gc_skipped`, `pool_gc_frozen`, `pool_shortfall:<dataset>`).
//!   The two per-dataset keys carry the dataset in the key: a node
//!   record's five columns are all `u64`, and one lane of three is not
//!   "the box's seal" ([`dataset_key`]). The shortfall is written on the
//!   **transition** — the state, not a row per seal.
//!   Operating even one pool blind is how data dies silently.
//! - **The sealed sequence is published** ([`sealed_seq`],
//!   [`pending_seq`], [`sealed_seq_watch`]) — the seam durable-ack hangs
//!   from. `chunk` hands `pending_seq` back with every write's outcome;
//!   `common::socket` broadcasts the `sealed` resource off the watch.
//!
//! [`scrub_every`] is a knob (`common::knobs`) and this loop asks it
//! **every pass**: turn it from a phone and the box has it by the next
//! wake, with no restart.
//!
//! ## The spine lane ([`spine_backup_service`])
//!
//! [`backup_service`]'s successor for services on `common::spine`
//! (docs/persistence.md): the same debounced pool lane, but what seals is
//! **checkpoint + ops-since** (`common::spine::seal`) instead of a whole
//! snapshot per seal — and the 2-hourly plaintext dump is gone for every
//! service. The savefile is a service's own truth, never a rotation, and
//! plaintext survives only as the CLI's explicit `export`. The savefile
//! loop stays beside it for services without a spine.

use std::{
	collections::{BTreeMap, BTreeSet},
	fs,
	io::{self, Write},
	path::PathBuf,
	sync::{Mutex, OnceLock},
	time::{Duration, Instant},
};

pub use client::proto::Sealed;
use log::{error, info, warn};
use pool::{
	Budget, Node, Policy, Pool, PoolError, Width,
	head::{Applied, Marks, SignedHead},
	scrub::{GC_GRACE_SECS, GcResult},
	seal::Address,
};
use serde::Serialize;
use tokio::{sync::watch, time};

use crate::{
	Cache,
	conf::Conf,
	federation::Doc,
	knobs,
	utils::{LockRecover, LockedAtomic, MutexRecover, SECS_IN_DAY, SECS_IN_HOUR, get_secs},
	vreji::log_node,
};

/// The 2-hourly trigger this module always had.
const BACKUP_EVERY_SECS: u64 = SECS_IN_HOUR * 2;
/// How long a burst of saves settles before it becomes one seal. Five
/// seconds: long enough that a typist's stream of edits collapses into a
/// single snapshot, short enough that "the write is sealed" arrives while
/// the person who made it is still looking at the screen.
pub const SEAL_DEBOUNCE_SECS: u64 = 5;

/// The debounce the loop actually runs on.
///
/// **A test knob, and nothing else.** `TALEBOX_SEAL_DEBOUNCE_MS` moves it:
/// a suite that watches a burst of saves collapse into one seal shortens it
/// rather than sit out the shipped five seconds to prove it — and twice
/// over, since what it is watching for is a second seal *not* arriving.
/// Unset, this is [`SEAL_DEBOUNCE_SECS`], which is every box that ships: no
/// config may name it (`slepau/talebox/tests/it/config_audit.rs`) and
/// `docs/testing.md`'s rule is that a cadence lives on the shipped loop,
/// never on a second one. Read where the deadline is set, not cached in a
/// static, so a test that sets it in-process is running on it.
pub fn seal_debounce() -> Duration {
	std::env::var("TALEBOX_SEAL_DEBOUNCE_MS")
		.ok()
		.and_then(|v| v.parse::<u64>().ok())
		.filter(|ms| *ms > 0)
		.map(Duration::from_millis)
		.unwrap_or(Duration::from_secs(SEAL_DEBOUNCE_SECS))
}

/// How soon a budget-paused seal picks up again. The pause exists to keep
/// the box answering HTTP, not to slow the work down.
const SEAL_RESUME_SECS: u64 = 5;
/// Retention, mark-from-heads, then the freshness-gated sweep. Daily, and
/// deliberately not more often: a sweep that runs constantly is a sweep
/// nobody reads the records of.
const GC_EVERY_SECS: u64 = SECS_IN_DAY;

// ── the setting this loop asks about, every pass ────────────────────────
//
// Asked at the moment of use and never pinned into a static: the whole
// point of a knob is that a keeper turns it from a phone and the box
// notices, without a restart. Each read is `knobs`' mtime cache, so a
// loop that wakes every few seconds costs one `stat`.

/// Re-hash every blob this often. Daily: cheap on a family-sized pool, and
/// a day is the longest anybody should be storing a corrupt blob without
/// knowing. Never at boot either way, see below.
///
/// `0` is a bad answer rather than a resting one — it would re-hash the
/// whole pool on every wake — so it falls back to the day.
fn scrub_every() -> u64 { every(knobs::secs("storage.scrub_every")) }

/// [`scrub_every`]'s rule over a number somebody else read, so the guard
/// is testable without a setting no test can vary mid-process.
fn every(said: u64) -> u64 {
	match said {
		0 => SECS_IN_DAY,
		secs => secs,
	}
}

/// What one seal pass of `service`'s dataset may spend.
///
/// - `POOL_SEAL_MAX_BYTES`: new sealed bytes before pausing. 64 MiB keeps a
///   Pi answering while it works through a first big seal; `0` uncaps it.
/// - `POOL_SEAL_PACE_MS`: milliseconds to rest after each newly written
///   blob. Off by default; a loaded Pi is the machine that wants it.
///
/// Per-service ([`Conf::var`]), not a pair of process-wide statics: on the
/// one binary the gallery's first seal and auth's are the same loop with
/// two very different appetites, and a budget that could only be set for
/// all five was a budget set for the biggest. Bare `POOL_SEAL_MAX_BYTES`
/// still moves them all, which is what `config/prod.toml` means today.
fn budget(service: &str) -> Budget {
	// `0` is "no cap", and it has to survive the parse: an unset name means
	// the default, a `0` means uncapped, and collapsing the two would put a
	// 64 MiB ceiling back on a box that deliberately took it off.
	let said = |name| Conf::var(service, name).and_then(|v| v.parse::<u64>().ok());
	Budget {
		max_new_bytes: Some(said("POOL_SEAL_MAX_BYTES").unwrap_or(64 * 1024 * 1024))
			.filter(|v| *v > 0),
		max_new_blobs: None,
		pace: said("POOL_SEAL_PACE_MS")
			.filter(|v| *v > 0)
			.map(Duration::from_millis),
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
	publish_high_water(conf, pool, &dataset);

	// Neither of these runs at boot: a scrub of a big pool the moment the
	// service comes up is the "looks like a hang" failure again. `last_scrub`
	// and not `next_scrub`, because the interval is asked for again every
	// pass — a keeper who shortens it shouldn't wait out the old one first.
	let mut last_scrub = get_secs();
	let mut next_gc = get_secs() + GC_EVERY_SECS;
	// A seal that is owed but not yet due: the debounce, and the resume
	// after a budget ran out. An `Instant`, where the schedule above is
	// whole seconds, because the debounce is a knob a test sets in
	// milliseconds ([`seal_debounce`]) — the one deadline of the four
	// that has to survive a sub-second clock.
	let mut seal_at: Option<Instant> = None;

	// **S1's skip is the spine lane's, not this one's** (docs/ram.md).
	// `spine_backup_service` can prove a seal has nothing to say —
	// `(checkpoint_seq, oplog_end)` is a ledger, and an envelope built from
	// two identical readings is the head already in the pool, byte for
	// byte. This lane has no such fact. `notify_saved` is a hint a writer
	// chooses to raise, so "nobody notified" is not "nothing changed", and
	// the seal here reads the **live DB**, not the file — skipping on a
	// hint would silently narrow "the last thing a node does is make the
	// last thing it did durable" into "…if someone remembered to say so".
	// The measurement agrees it would buy nothing: lanli, the one savefile
	// service whose corpus is big, was watched to confirmation on
	// 2026-09-10 and *none* of its seals were no-ops — its ratchet is the
	// transient shape (L2/L3) and arena retention (A2), which this loop
	// already trims after every seal.
	loop {
		let now = get_secs();
		let next_backup = cache.rlock().last_backup + BACKUP_EVERY_SECS;

		if now >= next_backup {
			cache.wlock().last_backup = now;
			// The loop's own save must not schedule another seal, or the
			// two would chase each other every five seconds forever
			super::save_db_quiet(conf, &db, false);
			seal_at = Some(Instant::now());
		}
		if seal_at.is_some_and(|at| at <= Instant::now()) {
			seal_at = match seal(conf, pool, &dataset, &db).await {
				// The budget ran out: pick up where we left off, soon
				Some(Paused) => Some(Instant::now() + Duration::from_secs(SEAL_RESUME_SECS)),
				_ => None,
			};
		}
		if now >= last_scrub + scrub_every() {
			scrub(pool).await;
			last_scrub = get_secs();
		}
		if now >= next_gc {
			gc(pool).await;
			next_gc = get_secs() + GC_EVERY_SECS;
		}

		let wake = [next_backup, last_scrub + scrub_every(), next_gc]
			.into_iter()
			.min()
			.unwrap_or(next_backup);
		// The seal's deadline joins the wait here rather than in `wake`: the
		// three above are whole seconds off the wall clock, and it is not
		let wait = Duration::from_secs(wake.saturating_sub(get_secs()));
		let wait = match seal_at {
			Some(at) => wait.min(at.saturating_duration_since(Instant::now())),
			None => wait,
		};
		tokio::select! {
			_ = time::sleep(wait) => {},
			// The debounce. Every save pushes the seal out again, so a
			// burst is one snapshot; the 2-hourly tick is what bounds a
			// stream of saves that never settles.
			_ = conf.saved() => {
				seal_at = Some(Instant::now() + seal_debounce());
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

/// The spine services' lane — see the module docs. Same debounce, same
/// scrub/GC schedule, same final seal; what's gone is every plaintext
/// write, and what's new is the checkpoint bookkeeping: the 2-hourly tick
/// survives only as a floor (it bounds a stream of saves that never
/// settles, and a quiet day still gets the seal where the 24 h checkpoint
/// policy runs), and a clean shutdown cuts one free checkpoint so the
/// next boot starts from a fresh base.
pub async fn spine_backup_service<S: crate::spine::Fold>(
	conf: &'static Conf,
	_cache: LockedAtomic<Cache>,
	spine: std::sync::Arc<crate::spine::Spine<S>>,
	mut shutdown_rx: watch::Receiver<()>,
) where
	S::Data: Default,
{
	let dataset = conf.pool_dataset.clone();
	let pool = super::pool();
	publish_high_water(conf, pool, &dataset);

	// **The tick's mark is a spine config row** (docs/ram.md, D5), not
	// `cache.json`. A file, an atomic write and a `LockedAtomic<Cache>`
	// threaded through every `serve.rs` — to persist one `u64` — beside a
	// store that was already keeping this service's durable bookkeeping
	// three feet away. `Cache` stays for the savefile services, which have
	// no spine to put it in; the `_cache` a spine service still passes is
	// not read (the compatibility rule).
	let config = spine.clone();
	let mut last_backup = backup_tick(&config);

	let mut sealer = crate::spine::seal::Sealer::new(spine);
	// See [`backup_service`]: the interval is a knob, asked every pass.
	let mut last_scrub = get_secs();
	let mut next_gc = get_secs() + GC_EVERY_SECS;
	let mut seal_at: Option<Instant> = None;

	loop {
		let now = get_secs();
		let next_tick = last_backup + BACKUP_EVERY_SECS;

		if now >= next_tick {
			last_backup = now;
			note_backup(&config, now);
			seal_at = Some(Instant::now());
		}
		// **A due fold schedules a seal** (docs/ram.md, S4), instead of
		// waiting out the 2-hourly tick. The debounce covers everything a
		// door writes, because a door that writes says so; what this
		// catches is the writer that doesn't — a sweep, an import, a
		// replay off the wire — piling ops past the budget with nobody
		// notifying, so the next boot would replay a log that outgrew its
		// own checkpoint.
		if seal_at.is_none() && sealer.checkpoint_due(now) {
			seal_at = Some(Instant::now());
		}
		if seal_at.is_some_and(|at| at <= Instant::now()) {
			seal_at = match seal_spine(conf, pool, &dataset, &mut sealer).await {
				// The budget ran out: pick up where we left off, soon
				Some(Paused) => Some(Instant::now() + Duration::from_secs(SEAL_RESUME_SECS)),
				_ => None,
			};
		}
		if now >= last_scrub + scrub_every() {
			scrub(pool).await;
			last_scrub = get_secs();
		}
		if now >= next_gc {
			gc(pool).await;
			next_gc = get_secs() + GC_EVERY_SECS;
		}

		let wake = [next_tick, last_scrub + scrub_every(), next_gc]
			.into_iter()
			.min()
			.unwrap_or(next_tick);
		// See [`backup_service`]: the seal's deadline is not whole seconds
		let wait = Duration::from_secs(wake.saturating_sub(get_secs()));
		let wait = match seal_at {
			Some(at) => wait.min(at.saturating_duration_since(Instant::now())),
			None => wait,
		};
		tokio::select! {
			_ = time::sleep(wait) => {},
			// The debounce: every save pushes the seal out again, so a burst
			// is one seal; the tick above bounds a stream that never settles.
			_ = conf.saved() => {
				seal_at = Some(Instant::now() + seal_debounce());
			},
			_ = shutdown_rx.changed() => break,
		}
	}

	// The free checkpoint: a clean shutdown folds the ops into a fresh
	// base, so the next boot's first seal costs nothing extra… — with the
	// live floor any seal would use, so the trim behind it is gated the
	// same way.
	if let Some(pool) = pool {
		sealer.set_floor(live_floor(pool, &dataset));
	}
	match sealer.checkpoint_if_dirty(get_secs()) {
		Ok(Some(cp)) => info!("Checkpointed '{dataset}' at seq {} on the way out.", cp.seq),
		Ok(None) => {},
		Err(e) => error!("Couldn't checkpoint '{dataset}' on the way out: {e}"),
	}
	// …and the last thing a node does is make the last thing it did durable.
	seal_spine(conf, pool, &dataset, &mut sealer).await;
}

/// Where the 2-hourly tick keeps its mark, in the spine's config table.
///
/// The row is the only place the tick lives. A `last_backup` in a
/// `cache.json` beside it is **not read** (the compatibility rule,
/// `docs/timeline.md`): a box that never wrote the row starts at zero and
/// pays one extra 2-hourly seal.
const K_LAST_BACKUP: &str = "last_backup";

/// Writes the tick's mark, durably, on its own transaction.
///
/// Best-effort on purpose: a box that cannot write this still has to keep
/// sealing, and the cost of the loss is one extra seal after a restart.
fn note_backup<S: crate::spine::Schema>(spine: &crate::spine::Spine<S>, secs: u64) {
	if let Err(err) = spine.config_put(K_LAST_BACKUP, &secs) {
		warn!("Couldn't note the backup tick: {err}");
	}
}

/// Where this box's tick stands: the spine's own row, or zero on a box
/// that has never sealed.
fn backup_tick<S: crate::spine::Schema>(spine: &crate::spine::Spine<S>) -> u64 {
	spine.config_get(K_LAST_BACKUP).unwrap_or(0)
}

/// Where the last run left off, before anyone can ask.
fn publish_high_water(conf: &Conf, pool: Option<&'static Pool>, dataset: &str) {
	let Some(pool) = pool else { return };
	match pool.high_water(dataset) {
		Ok(high) => {
			let secs = pool
				.latest_head(dataset)
				.ok()
				.flatten()
				.map(|v| v.head.secs)
				.unwrap_or(0);
			info!("Pool dataset '{dataset}' is at seq {}.", high.seq);
			conf.publish_sealed(high.seq, secs);
		},
		Err(err) => error!("Couldn't read '{dataset}'s high-water: {err}"),
	}
}

/// A seal that stopped on its budget rather than finishing.
struct Paused;

/// A corpus-sized scratch file that takes itself away again.
///
/// The savefile lane's plaintext has to exist *somewhere* while the pool
/// chunks it, and the one place it must not exist is RAM — that `to_vec`
/// was 150 MB per debounced seal on lanli (docs/ram.md, S-h). So it is
/// written beside the savefile, on the disk that already holds the same
/// plaintext under the same permissions, and streamed from there.
///
/// `Drop` removes it, which is the whole reason this is a guard: the
/// budget-paused path and every error path leave by a different door, and
/// a leaked spool is a corpus of plaintext nobody remembers writing.
struct Spool(PathBuf);

impl Spool {
	/// `<db path>.seal` — deliberately not `.json`, so it can never be
	/// mistaken for a backup by anything scanning for dumps.
	fn beside(db_path: &str) -> Self { Self(PathBuf::from(format!("{db_path}.seal"))) }

	/// Writes the spool through a `BufWriter`. **No fsync and no
	/// temp-then-rename**, and that is load-bearing rather than lazy.
	///
	/// Nothing ever reads a spool a *later* process wrote, so its
	/// durability is worth exactly nothing — and this write happens with
	/// the DB's read guard held, which is what makes the bytes one
	/// consistent reading. An fsync here would hold every writer out for
	/// a corpus-sized flush to the platter. Unsynced, the guard covers a
	/// serialization plus a memcpy into the page cache, which is the same
	/// order of work the `to_vec` it replaced did under the same guard.
	fn write<F>(&self, write: F) -> io::Result<()>
	where
		F: FnOnce(&mut dyn io::Write) -> io::Result<()>,
	{
		let mut out = io::BufWriter::new(fs::File::create(&self.0)?);
		write(&mut out)?;
		out.flush()
	}

	fn open(&self) -> io::Result<fs::File> { fs::File::open(&self.0) }
}

impl Drop for Spool {
	fn drop(&mut self) { fs::remove_file(&self.0).ok(); }
}

/// One snapshot. `None` when there's no pool to seal into.
async fn seal<T: Serialize>(
	conf: &Conf,
	pool: Option<&'static Pool>,
	dataset: &str,
	db: &LockedAtomic<T>,
) -> Option<Paused> {
	let pool = pool?;
	// **Before the bytes, and that order is the promise.** Every op named
	// here has to be *in* the snapshot this head points at, because the head
	// clears it out of somebody's journal for good — read the ring second and
	// a write that landed in the gap would be acked by a snapshot that never
	// held it, which is silent loss with a signature on it. Reading it first
	// can only under-report, and an op that misses this head rides the next.
	let applied = applied(conf);
	let spool = Spool::beside(&conf.db_path);
	// **The bytes are cut while the read guard is held**, which is the
	// whole reason that ordering survives the move to a stream: the head
	// covers one consistent reading of the DB, exactly as the `to_vec`
	// under this same guard used to, and only the *chunking* of those
	// bytes happens afterwards.
	let cut = {
		let Ok(db) = db.read() else {
			error!("DB is poisoned; not sealing a snapshot we can't trust.");
			return None;
		};
		spool.write(|out| serde_json::to_writer(out, &*db).map_err(io::Error::other))
	};
	if let Err(err) = cut {
		error!("Couldn't serialize the DB to seal it: {err}");
		return None;
	}
	let plain = match spool.open() {
		Ok(file) => file,
		Err(err) => {
			error!("Couldn't read the DB back to seal it: {err}");
			return None;
		},
	};
	seal_bytes(conf, pool, dataset, applied, plain).await
}

/// **The seal lane's floor** — what a checkpoint's trim may drop to,
/// read off the heads live peers advertise right now (`docs/replication.md`,
/// "Author marks"; `docs/persistence.md`, "Checkpoints, deltas, trim").
///
/// Live names are mapped through the record in force
/// ([`crate::node::doc`]) and the node's own liveness
/// ([`crate::node::Plane::live_peers`]); this box's key is left out.
/// The two are read here and handed to [`live_floor_with`], which carries
/// the whole decision — so the rule is testable without a wire or a plane.
///
/// **Silence withholds.** Only a box with no record in force may let the
/// checkpoint gate apply alone (`None`). A member box (`Some(doc)`) whose
/// floor cannot be proven — no liveness published at all, every live name
/// filtering down to this box, a live peer with no believable head, or
/// heads that won't read — gets an **empty** floor instead: withhold every
/// author, drop nothing. The union of the marks live heads advertise is
/// the oldest fact anyone still needs; zero live heads is not a claim of
/// zero (`docs/replication.md`, "Author marks").
fn live_floor(pool: &Pool, dataset: &str) -> Option<Marks> {
	let doc = crate::node::doc();
	let live = crate::node::Plane::current().and_then(|plane| plane.live_peers());
	live_floor_with(doc.as_deref(), live.as_deref(), pool, dataset)
}

/// [`live_floor`]'s decision, with the record and the live set handed in.
///
/// - `doc: None` — no record in force, a federation of zero: `None`, the
///   checkpoint gate alone.
/// - `doc: Some` — a member box. No live set, no live name the record maps
///   to another box, or an incomplete/unreadable [`pool::head::Heads::live_marks`]
///   answer all land on `Some(Marks::default())`, which withholds every
///   author: nothing may be dropped for a peer that hasn't sealed yet.
fn live_floor_with(
	doc: Option<&Doc>,
	live: Option<&BTreeSet<String>>,
	pool: &Pool,
	dataset: &str,
) -> Option<Marks> {
	let doc = doc?;
	let mine = pool.node_public();
	let keys: Vec<[u8; 32]> = live
		.into_iter()
		.flatten()
		.filter_map(|name| doc.node(name).map(|entry| entry.key))
		.filter(|key| key != &mine)
		.collect();
	if keys.is_empty() {
		// No live peer this record names — and nothing published at all is
		// the same fact. Silence is not a claim of zero: withhold every
		// author rather than let the checkpoint gate drop what a peer may
		// still be owed.
		return Some(Marks::default());
	}
	match pool.heads().live_marks(dataset, &keys) {
		Ok(marks) if marks.complete => Some(marks.floor),
		Ok(_) => {
			warn!(
				"A live peer has no believable head for '{dataset}'; keeping every \
				 fact behind the checkpoint."
			);
			Some(Marks::default())
		},
		Err(e) => {
			warn!(
				"Couldn't read the heads for '{dataset}': {e}; keeping every fact \
				 behind the checkpoint."
			);
			Some(Marks::default())
		},
	}
}

/// [`seal`]'s spine-shaped twin: the bytes are checkpoint + ops-since
/// ([`crate::spine::seal::Sealer::envelope_reader`]) instead of the whole
/// DB.
async fn seal_spine<S: crate::spine::Fold>(
	conf: &Conf,
	pool: Option<&'static Pool>,
	dataset: &str,
	sealer: &mut crate::spine::seal::Sealer<S>,
) -> Option<Paused>
where
	S::Data: Default,
{
	let pool = pool?;
	// A seal with nothing to say costs nothing (docs/ram.md, S1). Asked
	// before the envelope, because building it is the expensive half.
	if sealer.nothing_to_seal(get_secs()) {
		return None;
	}
	// Before the bytes — the same promise `seal` keeps, spelled out there.
	// A streamed envelope only strengthens it: the bytes are read *after*
	// this, so the head can cover more than `applied` names, never less.
	// The marks are read *before* the envelope too: `envelope_reader` may
	// cut a checkpoint and trim the log behind it, and the head has to name
	// every fact the fold held when the bytes were cut.
	let applied = applied(conf).with_marks(sealer.marks());
	sealer.set_floor(live_floor(pool, dataset));
	let plain = match sealer.envelope_reader(get_secs()) {
		Ok(v) => v,
		Err(e) => {
			error!("Couldn't build '{dataset}'s seal envelope: {e}");
			return None;
		},
	};
	let paused = seal_bytes(conf, pool, dataset, applied, plain).await;
	if paused.is_none() {
		// Only a seal that finished: a paused one covered part of the
		// bytes and its resume must not be skipped.
		sealer.note_sealed();
	}
	paused
}

/// The shared tail of both lanes: the bytes, whoever shaped them, into
/// the pool off the runtime — then the bookkeeping (vreji, the published
/// sequence, the durability claim).
///
/// A `Read` and not a `Vec<u8>` since S2: a spool file for the savefile
/// lane, a chained checkpoint+ops reader for the spine lane, and never a
/// corpus in RAM on either. [`Pool::snapshot_reader_with`] cuts the same
/// chunks the buffered call did, so the heads are byte-identical and old
/// and new deployments dedup against each other.
async fn seal_bytes<R: io::Read + Send + 'static>(
	conf: &Conf,
	pool: &'static Pool,
	dataset: &str,
	applied: Applied,
	plain: R,
) -> Option<Paused> {
	let name = dataset.to_owned();
	let budget = budget(conf.service);
	// zstd + AEAD over the whole DB is not something to do on the runtime
	let done = tokio::task::spawn_blocking(move || {
		let out = pool.snapshot_reader_with(&name, plain, &budget, applied);
		// The seal's transients are the biggest thing this process
		// allocates; hand the arena's pages back before the next one
		// (docs/ram.md, A2). On the blocking pool, off the hot path.
		crate::alloc::trim();
		out
	})
	.await;

	match done {
		Ok(Ok((head, stats))) => {
			let secs = get_secs().saturating_sub(stats.started_secs);
			// Sealed bytes are post-zstd; the plain size is what shows the
			// envelope itself growing, which an incident wants to see directly.
			info!(
				"Sealed '{dataset}' at seq {}: {} chunks ({} new, {} bytes of {} plain) in {secs}s.",
				head.head.seq,
				stats.chunks,
				stats.new_chunks,
				stats.sealed_bytes,
				stats.plain_bytes
			);
			// (seq, chunks, new chunks, sealed bytes, seconds)
			log_node(&dataset_key("pool_seal", dataset), [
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

/// **What this pen applied lately, for the head to carry** (D3).
///
/// Asked of the service's own [`crate::node::Intake`] — the thing that
/// already answers "have you seen this op" for the union verb — because the
/// dedupe ring belongs to the slepau that holds the pen, and a second copy
/// of it here would be a second opinion about what landed. A box with no
/// node plane, a service that registered no intake, and a pen with nothing
/// to say all give the same answer, and it is the same head they always
/// signed.
///
/// **Nobody has to be the owner for this to be safe.** A head is only news
/// where the doc says its signer holds the pen (`talebox::union::heard`),
/// so a holder's own snapshot of somebody else's dataset clears nothing
/// anywhere — the check is on the reading end, once, where the doc is.
fn applied(conf: &Conf) -> Applied {
	crate::node::Plane::current()
		.and_then(|plane| plane.intake(conf.service))
		.map(|intake| {
			intake
				.applied()
				.into_iter()
				.map(|held| (held.user, held.op))
				.collect()
		})
		.unwrap_or_default()
}

/// **Where a dataset's bytes may live, and how many households may hold
/// them.**
///
/// One answer with two callers — this module's [`durability`] claim at seal
/// time, and the node's heal pass (`talebox::heal`) afterwards. They have to
/// rank over the same set or the seal places a copy the heal pass then reads
/// as an extra, and the pool argues with itself about what K is.
///
/// - **With a doc**: [`placement_set`] — the record's
///   [`Doc::placement_nodes`], which leaves out `mobile` boxes (**pins hold,
///   never count**: a pool that believes a blob is safe and then watches it
///   leave in a rucksack is worse than one that admits a shortfall) and
///   drained ones (`share = 0` takes nothing new, and is counted nowhere).
///   The policy is [`crate::federation::Doc::policy_for`], so a dataset the
///   family gave its own `blobs` gets that one rather than the table's
///   default.
/// - **Without one**: `[self_node()]` and [`Policy::default`]. Not a
///   fallback in the apologetic sense — *a box with no doc is not an error
///   and not a refusal, it is a federation of zero*. It is chapter 2's box,
///   it is nearly every test in this tree, and this branch is deliberately
///   the same two values that used to be written inline at the one call
///   site.
pub fn placement(pool: &Pool, dataset: &str) -> (Policy, Vec<Node>) {
	match crate::node::doc() {
		Some(doc) => (doc.policy_for(dataset).pool(), placement_set(&doc, dataset)),
		None => (Policy::default(), vec![pool.self_node()]),
	}
}

/// The candidates a dataset's placement may rank over, off the record.
///
/// [`Doc::placement_nodes`] is the eligible set: enrolled, sharing, not
/// driving away. A `blobs = "writer"` dataset narrows it to its one named
/// writer, and only while that writer is eligible itself — the promise is
/// *that box*, never whichever box rendezvous would draw, and a drained or
/// mobile writer is no candidate at all (so the shortfall stays honest
/// amber). `check` guarantees a `writer` width names exactly one writer.
///
/// Nothing else narrows, and a `pin` narrows nothing at all: a pin is a
/// box's own extra, not a placement, so it can never add a counted copy to
/// this set.
fn placement_set(doc: &Doc, dataset: &str) -> Vec<Node> {
	let policy = doc.policy_for(dataset);
	let candidates = doc.placement_nodes();
	if !matches!(policy.blobs, Width::Writer) {
		return candidates;
	}
	let writer = match &policy.write {
		crate::federation::Write::Boxes(names) => match names.as_slice() {
			[writer] => writer,
			_ => return vec![],
		},
		_ => return vec![],
	};
	candidates
		.into_iter()
		.filter(|node| {
			doc
				.node_by_key(&node.key)
				.is_some_and(|(name, _)| name == writer)
		})
		.collect()
}

/// The key a per-dataset node record is written under: `<record>:<dataset>`.
///
/// The dataset rides the key and not a column because a node record's five
/// columns are all `u64` ([`crate::vreji::log_node`]) and a dataset name is
/// not a number — and because the readers must be able to ask for the
/// *family*: `pool_seal` alone was three services' lanes interleaved, and
/// `slepau/vreji/src/safety.rs` read the newest of them as the box's seal,
/// which is one lane chosen by sort order. The spelling is pinned by
/// `common/src/vreji.rs`'s node-record table.
fn dataset_key(record: &str, dataset: &str) -> String { format!("{record}:{dataset}") }

/// What this box's log already says about a dataset's copies, or `None` when
/// it has never said.
///
/// The same rule the safety screen reads the rows with
/// (`slepau/vreji/src/safety.rs::read`: `have < wanted` is short, and the row
/// with `have >= wanted` is the seal that ended it) — two impls of one rule,
/// two crates apart, each citing the other.
///
/// The log is asked exactly once per process per dataset ([`shortfall_turn`]),
/// because a process's memory is not the box's: a restart is not a transition,
/// and re-stating a state that never ended is the row-per-seal problem one
/// boot at a time.
fn shortfall_in_log(dataset: &str) -> Option<bool> {
	crate::vreji::newest_node(&dataset_key("pool_shortfall", dataset))
		.map(|(_, v)| v[2] < v[1])
}

/// What the last claim on each dataset said — `true` while its copies are
/// short. Seeded from the log at a life's first claim, kept by the loop after
/// that; one entry per dataset this process seals.
static SHORT: OnceLock<Mutex<BTreeMap<String, bool>>> = OnceLock::new();

/// Whether this claim **turns** the shortfall, and what it turned from.
///
/// `None` is "nothing moved", which is the common case and the whole point:
/// a pool of one is short at every seal, and 1,523 identical rows are a record
/// nobody reads. `Some(was_short)` is a transition — `was_short == false` is
/// the row that says the state started, `true` the row that says it ended (the
/// reader's `have >= wanted`). Both are worth a row: without the second, a
/// screen reading the newest row could never go back to green.
fn shortfall_turn(dataset: &str, short: bool) -> Option<bool> {
	let mut seen = SHORT.get_or_init(Default::default).mlock();
	let was = seen
		.get(dataset)
		.copied()
		.unwrap_or_else(|| shortfall_in_log(dataset).unwrap_or(false));
	seen.insert(dataset.to_owned(), short);
	(was != short).then_some(was)
}

/// Claims the new head's manifest against the placement policy.
///
/// A pool of one is always short of `blobs: 2` across households. That
/// is a **state**, not an error — it is the amber the safety screen reads
/// — so it is logged at info and recorded, never raised. And it is recorded
/// on the **transition** ([`shortfall_turn`]): the state is news once, and the
/// 2-hourly tick that finds it unchanged has nothing to say.
///
/// With a doc naming a second household this is also the call that *moves
/// the bytes*: [`Pool::ensure_durable`] ranks the manifest over the
/// placement set by rendezvous and asks the pool's `Placer` for the copies
/// it is missing. A blob sealed at north appears at south from here, and the
/// heal pass exists for the ones that didn't answer.
fn durability(pool: &Pool, head: &SignedHead) {
	let manifest: Address = head.head.manifest;
	let (policy, nodes) = placement(pool, &head.head.dataset);
	let roofs: BTreeSet<&str> = nodes.iter().map(|n| n.household.as_str()).collect();
	match pool.ensure_durable(&manifest, &policy, &nodes) {
		Ok(d) => {
			if shortfall_turn(&head.head.dataset, d.shortfall.is_some()).is_none() {
				return;
			}
			let key = dataset_key("pool_shortfall", &head.head.dataset);
			match &d.shortfall {
				Some(short) => {
					info!(
						"'{}' seq {} has {} of {} copies across {} household(s) — {}",
						head.head.dataset,
						head.head.seq,
						short.have,
						short.wanted,
						d.households,
						why_short(roofs.len(), short.wanted)
					);
					// (seq, wanted, have, copies, households)
					log_node(&key, [
						head.head.seq,
						short.wanted as u64,
						short.have as u64,
						d.copies as u64,
						d.households as u64,
					]);
				},
				// The state ended — one row says so, and its own numbers are
				// what says it: `have` is at or past `wanted`, which is the
				// rule the screen reads the family with
				// (`slepau/vreji/src/safety.rs::read`).
				None => {
					info!(
						"'{}' seq {} is back at {} of {} copies across {} household(s).",
						head.head.dataset, head.head.seq, d.households, d.wanted, d.households
					);
					log_node(&key, [
						head.head.seq,
						d.wanted as u64,
						d.households as u64,
						d.copies as u64,
						d.households as u64,
					]);
				},
			}
		},
		Err(err) => error!("Couldn't claim {manifest}: {err}"),
	}
}

/// The tail of the shortfall line: **why** this one is short, in the one
/// sentence a family reads.
///
/// "A pool of one is amber, not broken" was true of every box that ever ran
/// this code and stops being true the moment a second household is enrolled.
/// Saying it anyway would tell somebody staring at a shortfall that the box
/// they plugged in at their sister's is imaginary — so the sentence is
/// chosen from what the doc actually names, and the one-household wording is
/// kept verbatim because on a federation of zero the log line must not move
/// at all.
fn why_short(roofs: usize, wanted: usize) -> String {
	if roofs <= 1 {
		return "a pool of one is amber, not broken.".into();
	}
	if roofs < wanted {
		return format!(
			"the doc names {roofs} household(s) and the policy asks for {wanted} — \
			amber until another one joins, not broken."
		);
	}
	"a household the doc does name didn't take its copy; the heal pass \
	will keep trying."
		.into()
}

async fn scrub(pool: Option<&'static Pool>) {
	let Some(pool) = pool else { return };
	match tokio::task::spawn_blocking(move || pool.scrub()).await {
		Ok(Ok(r)) => {
			if r.is_clean() {
				info!(
					"Scrub: {} blob(s), {} bytes, all verified and accounted for.",
					r.checked, r.bytes
				);
			} else {
				error!(
					"Scrub: of {} blob(s), {} do not match their address {:?} and {} \
					 are referenced but gone {:?} ({} head(s) unreadable).",
					r.checked,
					r.corrupt.len(),
					r.corrupt,
					r.missing.len(),
					r.missing,
					r.unreadable_heads
				);
			}
			// (checked, bytes, corrupt, seconds, missing)
			log_node("pool_scrub", [
				r.checked as u64,
				r.bytes,
				r.corrupt.len() as u64,
				get_secs().saturating_sub(r.started_secs),
				r.missing.len() as u64,
			]);
		},
		Ok(Err(err)) => error!("Couldn't scrub the pool: {err}"),
		Err(err) => error!("The scrub task went down: {err}"),
	}
}

/// **The retention a sweep keeps.** With a record in force it is the
/// record's own `history` (the defaults — a sweep walks every dataset in
/// the pool at once, so per-dataset retention waits for a later wave);
/// with no record it is today's default, exactly as before there were
/// records.
fn gc_policy(doc: Option<&Doc>) -> Policy {
	doc
		.map(|doc| doc.dataset_defaults.pool())
		.unwrap_or_default()
}

async fn gc(pool: Option<&'static Pool>) {
	let Some(pool) = pool else { return };
	let policy = gc_policy(crate::node::doc().as_deref());
	let done = tokio::task::spawn_blocking(move || pool.gc(&policy, GC_GRACE_SECS)).await;
	match done {
		Ok(Ok(r)) => report_gc(&r),
		Ok(Err(err)) => error!("Couldn't GC the pool: {err}"),
		Err(err) => error!("The GC task went down: {err}"),
	}
}

/// A GC pass, said out loud and written down. A plain function of the
/// result, so the records it writes can be pinned without a pool.
fn report_gc(r: &GcResult) {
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
	// A carrier head the mark couldn't follow is junk, or a release whose
	// blobs haven't arrived. The pool skips it rather than freezing on it
	// (POOL-2), and a skip is worth a row of its own: a warn in a log nobody
	// tails is how the freeze went unseen.
	if r.unresolvable > 0 {
		warn!(
			"GC skipped {} carrier head(s) it couldn't follow \u{2014} junk, or a release \
			 whose blobs haven't arrived yet. One that stays that way is forgotten after \
			 the grace window.",
			r.unresolvable
		);
		// (unresolvable carrier heads, —, —, —, —)
		log_node("pool_gc_skipped", [r.unresolvable as u64, 0, 0, 0, 0]);
	}
	// An owner head on disk this box can't believe holds every deletion
	// (POOL-5) — a freeze, not a skip, so its own row: the disk stops
	// coming back until a human reads this, and a warn alone is the log
	// nobody tails.
	if r.unbelievable > 0 {
		warn!(
			"GC is frozen: {} owner head(s) on disk can't be believed, so nothing is \
			 deleted until they're put right or taken away. The log above names each one.",
			r.unbelievable
		);
		// (unbelievable owner heads, —, —, —, —)
		log_node("pool_gc_frozen", [r.unbelievable as u64, 0, 0, 0, 0]);
	}
}

#[cfg(test)]
mod tests {
	use std::sync::Arc;

	use super::*;
	use crate::{
		federation::{BoxEntry, DatasetEntry},
		spine::{
			Spine,
			seal::Sealer,
			toy::{Toy, ToyData, ToyOp, ToyRows},
		},
		test_env::TmpDir,
	};

	/// A directory of our own, taken away again when the test passes.
	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("common_backup", test) }

	/// The one setting this loop asks about, at rest. Nobody has turned
	/// anything on a test box, so it must answer exactly what the code said
	/// before it was a setting — that is the whole promise of the lift.
	#[test]
	fn an_unturned_box_still_scrubs_daily() {
		assert_eq!(scrub_every(), SECS_IN_DAY, "the pool is read back daily");
	}

	/// **A shortfall is said on the turn and not again.** A pool of one is
	/// short at every seal; the state is news once, and the 2-hourly tick
	/// that finds it unchanged has nothing to say — which is what turns
	/// 1,523 rows on one box into one row per state.
	#[test]
	fn a_shortfall_is_said_on_the_turn_and_not_again() {
		// A log with nothing said about this dataset: the first short claim
		// is the start, and every claim after it that agrees is silence.
		crate::test_env::log_db();
		assert_eq!(
			shortfall_turn("rt_turn", true),
			Some(false),
			"the state starts"
		);
		assert_eq!(
			shortfall_turn("rt_turn", true),
			None,
			"still short is not news"
		);
		assert_eq!(
			shortfall_turn("rt_turn", true),
			None,
			"…however many seals say so"
		);
		assert_eq!(
			shortfall_turn("rt_turn", false),
			Some(true),
			"the state ends"
		);
		assert_eq!(
			shortfall_turn("rt_turn", false),
			None,
			"still fine is not news"
		);
		assert_eq!(
			shortfall_turn("rt_turn", true),
			Some(false),
			"and a lost household starts it again"
		);
	}

	/// **A boot is not a transition.** The log is the memory: a box that comes
	/// up short again, whose log already holds the start row, says nothing —
	/// one row for a state that never ended, however many boots find it. And
	/// a row that says `have >= wanted` is an ended state, so the short claim
	/// after it *is* a start.
	#[test]
	fn a_boot_that_finds_the_log_already_short_says_nothing() {
		crate::test_env::log_db();
		// (seq, wanted, have, copies, households)
		log_node("pool_shortfall:rt_reseed", [12, 2, 1, 1, 1]);
		assert_eq!(
			shortfall_turn("rt_reseed", true),
			None,
			"the log already holds the start row"
		);

		log_node("pool_shortfall:rt_ended", [12, 2, 2, 2, 2]);
		assert_eq!(
			shortfall_turn("rt_ended", true),
			Some(false),
			"a cleared row is history, not state"
		);
	}

	/// **A `cache.json` tick is not read** (the compatibility rule). The mark
	/// moved to the spine (docs/ram.md, D5); a file left beside the spine by
	/// a savefile-era box says nothing — the box starts at zero and pays one
	/// extra seal, and the row is the only place the tick lives.
	#[test]
	fn a_cache_json_tick_is_not_read() {
		let dir = tmp_dir("last_backup_row");
		let cache_path = dir.join("cache.json").to_string_lossy().into_owned();
		let conf = crate::conf::Conf::resolve_from("kurji", |name| {
			(name == "CACHE_PATH").then(|| cache_path.clone())
		});
		let spine =
			crate::spine::Spine::<crate::spine::toy::Toy>::open(&dir.join("toy.redb"))
				.expect("a spine");

		Cache {
			last_backup: 1_700_000_000,
		}
		.save(&conf);
		assert_eq!(
			backup_tick(&spine),
			0,
			"the file's old tick is not the box's tick"
		);
		note_backup(&spine, 1_700_007_200);
		assert_eq!(
			backup_tick(&spine),
			1_700_007_200,
			"the row is the only place the tick lives"
		);
	}

	/// A number that would make the loop re-hash the pool on every wake is
	/// not an interval. It falls back rather than doing the destructive
	/// thing.
	#[test]
	fn a_nonsense_answer_falls_back_instead_of_biting() {
		assert_eq!(every(0), SECS_IN_DAY);
		assert_eq!(every(3), 3, "a test lane may still ask for three seconds");
	}

	/// **The federation of zero, pinned.** No `Plane` is ever installed in
	/// this binary, so [`placement`] must answer exactly the two values that
	/// used to be written inline at the seal: this box, and the default
	/// policy. Dozens of tests in this tree seal against a pool of one, and
	/// every one of them is downstream of this assertion.
	#[test]
	fn a_box_with_no_doc_ranks_over_itself_and_nothing_else() {
		let dir = tmp_dir("placement");
		let pool = Pool::open_at(
			dir.join("pool"),
			&dir.join("keys/family.k"),
			&dir.join("keys/node.k"),
		)
		.unwrap();

		// The dataset is read off the doc, so with no doc it must not matter
		// which one is asked about.
		for dataset in ["chunk", "media", "tank", ""] {
			let (policy, nodes) = placement(&pool, dataset);
			assert_eq!(policy, Policy::default());
			assert_eq!(nodes, vec![pool.self_node()]);
		}
	}

	/// **A writer width ranks over its writer and nobody else** — and only
	/// while that writer is placement-eligible. Without the narrowing the pool
	/// would hand the copy to whichever box rendezvous drew, while every other
	/// reading of the record (`holders_of`, a 307) says the writer holds it.
	#[test]
	fn a_writer_width_ranks_over_its_one_writer() {
		let north = Doc::node_name(&[1u8; 32]);
		let south = Doc::node_name(&[2u8; 32]);
		let mut doc = Doc::bootstrap_at(&north, [1u8; 32], "north", vec![
			"http://north.example:4000".into(),
		]);
		doc.boxes.insert(south.clone(), BoxEntry {
			key: [2u8; 32],
			household: "south".into(),
			share: 1,
			..Default::default()
		});
		doc.datasets.insert("samn".into(), DatasetEntry {
			blobs: Some(Width::Writer),
			write: Some(crate::federation::Write::Boxes(vec![south.clone()])),
			..Default::default()
		});

		let nodes = placement_set(&doc, "samn");
		assert_eq!(nodes.len(), 1);
		assert_eq!(nodes[0].key, [2u8; 32], "the named writer, not the draw");
		assert_eq!(
			placement_set(&doc, "chunk").len(),
			2,
			"the defaults still rank over everyone eligible"
		);

		// A drained writer takes nothing new: still in the record, no longer a
		// candidate — the shortfall is honest rather than placed elsewhere.
		doc.boxes.get_mut(&south).unwrap().share = 0;
		assert!(placement_set(&doc, "samn").is_empty());
	}

	/// **A pin is not a placement.** Pinning adds a box's own extra copy
	/// beyond the arithmetic; it must never add a candidate or satisfy a
	/// width. The rucksack — pinned and `mobile` — leaves the placement set
	/// like any mobile box, and the copy it carries leaves with it.
	#[test]
	fn a_pin_never_adds_a_counted_copy() {
		let north = Doc::node_name(&[1u8; 32]);
		let rover = Doc::node_name(&[2u8; 32]);
		let addr = Address::of(b"a pinned copy");
		let mut doc = Doc::bootstrap_at(&north, [1u8; 32], "north", vec![
			"http://north.example:4000".into(),
		]);
		doc.boxes.insert(rover.clone(), BoxEntry {
			key: [2u8; 32],
			household: "rucksack".into(),
			share: 1,
			pin: vec!["chunk".into()],
			..Default::default()
		});
		// Stationary and pinned: the candidates are exactly the boxes the
		// arithmetic already names — a pin neither adds nor removes one.
		assert_eq!(placement_set(&doc, "chunk").len(), 2);
		doc.boxes.get_mut(&rover).unwrap().pin.clear();
		assert_eq!(placement_set(&doc, "chunk").len(), 2);
		assert_eq!(
			doc.holders_of(&addr, "chunk").len(),
			2,
			"pinning moves nobody's placement"
		);

		// Driving away: not counted, pin or no pin.
		doc.boxes.get_mut(&rover).unwrap().mobile = true;
		assert_eq!(placement_set(&doc, "chunk").len(), 1);
	}

	/// **A box that says nothing is a household of its own**, so two boxes
	/// that both say nothing are two fires — never deduped into one because
	/// the word was missing. `check` refuses an explicitly empty household;
	/// the reader fills an absent one with the box's name.
	#[test]
	fn two_boxes_that_say_nothing_are_two_households() {
		let north = Doc::node_name(&[1u8; 32]);
		let south = Doc::node_name(&[2u8; 32]);
		let doc = Doc::from_toml(&format!(
			"format = 1\nepoch = 1\nroot = \"ed25519:{root}\"\n\n\
			 [boxes.{north}]\nkey = \"ed25519:{nk}\"\nroot = true\n\
			 at = [\"http://north.example:4000\"]\n\n\
			 [boxes.{south}]\nkey = \"ed25519:{sk}\"\n",
			root = hex::encode([1u8; 32]),
			nk = hex::encode([1u8; 32]),
			sk = hex::encode([2u8; 32]),
		))
		.unwrap();
		assert_eq!(doc.node(&north).unwrap().household, north);
		assert_eq!(doc.node(&south).unwrap().household, south);

		let nodes = placement_set(&doc, "chunk");
		assert_eq!(nodes.len(), 2);
		assert_ne!(
			nodes[0].household, nodes[1].household,
			"one fire each, never one fire for the missing word"
		);
		let holders = doc.holders_of(&Address::of(b"households"), "chunk");
		assert_eq!(holders.len(), 2, "blobs: 2 counts two households");
	}

	/// **`history` is the record's word, not a separate knob.** A sweep on a
	/// box with a record keeps the record's defaults; per-dataset retention
	/// waits for a later wave. A box with no record gets exactly the default
	/// it always had.
	#[test]
	fn gc_keeps_what_the_record_says() {
		assert_eq!(gc_policy(None), Policy::default(), "a box with no record");
		let north = Doc::node_name(&[1u8; 32]);
		let mut doc = Doc::bootstrap_at(&north, [1u8; 32], "north", vec![]);
		doc.dataset_defaults.history = "30d,6m".parse().unwrap();
		let policy = gc_policy(Some(&doc));
		assert_eq!(policy.history, "30d,6m".parse().unwrap());
		assert_eq!(
			policy.blobs,
			Width::Count(2),
			"a sweep reads history; the bytes' width rides along untouched"
		);
	}

	/// The log line a family reads, and the one word of it that used to lie.
	#[test]
	fn the_shortfall_sentence_says_which_situation_it_is_in() {
		// A federation of zero: byte for byte what it always said.
		assert_eq!(why_short(1, 2), "a pool of one is amber, not broken.");
		assert_eq!(why_short(0, 2), "a pool of one is amber, not broken.");
		// Two households, three copies wanted: still amber, and now it says
		// what would fix it instead of denying the second house exists.
		assert!(why_short(2, 3).contains("names 2 household(s)"));
		assert!(!why_short(2, 3).contains("pool of one"));
		// Enough households enrolled, so this shortfall is a peer that didn't
		// answer — which is the heal pass's job, not the doc's.
		assert!(why_short(2, 2).contains("heal pass"));
		assert!(why_short(3, 2).contains("heal pass"));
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

	/// POOL-2's loud half: a carrier head the mark couldn't follow is a
	/// node record, not a warn in a log nobody tails — and a clean pass
	/// writes none, so the row means something when it is there. POOL-5's
	/// rides the same window: an owner head the box can't believe froze
	/// the sweep, and a freeze is its own row, not a skip. One test, because
	/// every `report_gc` writes a `pool_gc` row and the window is shared.
	#[test]
	fn a_skipped_carrier_head_is_a_record() {
		use crate::test_env::{log_db_since, node_logged_since};
		let since = log_db_since();
		report_gc(&GcResult {
			heads_kept: 3,
			unresolvable: 2,
			..GcResult::default()
		});
		assert_eq!(node_logged_since("pool_gc_skipped", since), vec![[
			2, 0, 0, 0, 0
		]]);
		assert_eq!(node_logged_since("pool_gc", since), vec![[3, 0, 0, 0, 0]]);

		// The same second, so the window is the same: the count is what
		// tells the two passes apart.
		report_gc(&GcResult::default());
		assert_eq!(node_logged_since("pool_gc_skipped", since).len(), 1);
		assert_eq!(node_logged_since("pool_gc", since).len(), 2);

		// The freeze: how many heads hold it, on a row of its own.
		report_gc(&GcResult {
			unbelievable: 2,
			skipped: Some(pool::scrub::GcSkipped::UnbelievableHead {
				dataset: "chunk".into(),
				seq: 7,
				why: "bad signature".into(),
			}),
			..GcResult::default()
		});
		assert_eq!(node_logged_since("pool_gc_frozen", since), vec![[
			2, 0, 0, 0, 0
		]]);
		assert_eq!(
			node_logged_since("pool_gc_skipped", since).len(),
			1,
			"a freeze is not a skip"
		);
		assert_eq!(node_logged_since("pool_gc", since).len(), 3);
	}

	/// One fact for `actor`, durable — the shape a founder's roster and a
	/// later box's claim land in.
	fn commit(spine: &Spine<Toy>, actor: &str, id: u64, text: &str) {
		let mut rows = ToyRows::default();
		rows.put.push((id, text.into()));
		let seqs = spine.commit(
			rows,
			vec![ToyOp::Put {
				id,
				text: text.into(),
			}],
			actor,
			true,
		);
		assert_eq!(seqs.len(), 1, "one op, one seq");
	}

	/// **Silence withholds** (`docs/replication.md`, "Author marks"): a
	/// member box may never read no live peer as a claim of zero. `None`
	/// (or an empty live set, the same fact) means the floor's proof is
	/// absent, so the answer is an **empty** floor that withholds every
	/// author — not `None`, which would let the checkpoint gate drop the
	/// founder's own facts at the very first seal.
	///
	/// The failure this pins: with `None` the founder's first seal trimmed
	/// its roster facts, the union lane had nothing left to hand a joiner,
	/// and the next fold rebuilt a blank founder (403 on the admin cookie).
	#[test]
	fn a_member_with_no_live_floor_keeps_its_facts() {
		let dir = tmp_dir("member_no_live_floor");
		let pool = Pool::open_at(
			dir.join("pool"),
			&dir.join("keys/family.k"),
			&dir.join("keys/node.k"),
		)
		.unwrap();
		let spine = Arc::new(Spine::<Toy>::open(&dir.join("toy.redb")).expect("a spine"));
		spine.import(&ToyData::default()).unwrap();
		// A founder's two facts and a later box's one, under two authors.
		commit(&spine, "north", 1, "roster");
		commit(&spine, "north", 2, "invite");
		commit(&spine, "south", 3, "claim");

		let north = Doc::node_name(&[1u8; 32]);
		let doc = Doc::bootstrap_at(&north, [1u8; 32], "north", vec![]);
		let nobody = BTreeSet::new();
		for live in [None, Some(&nobody)] {
			let floor = live_floor_with(Some(&doc), live, &pool, "toy")
				.expect("a member box always gets a floor");
			assert!(
				floor.is_empty(),
				"no live peer is not a claim of zero: silence withholds"
			);
		}

		// The behavior, not just the Option: the seal lane's checkpoint
		// with this floor drops nothing and names every author withheld.
		let floor = live_floor_with(Some(&doc), None, &pool, "toy").unwrap();
		let mut sealer = Sealer::new(spine.clone());
		sealer.set_floor(Some(floor.clone()));
		let cp = sealer.checkpoint(get_secs()).expect("a checkpoint");
		assert_eq!(
			spine.oplog_since(0, usize::MAX).len(),
			3,
			"a member box's first seal keeps the founder's facts"
		);
		let trimmed = spine.oplog_trim_marks(cp.seq, Some(&floor));
		assert_eq!(trimmed.dropped, 0, "an empty floor drops nothing");
		let mut withheld: Vec<&str> =
			trimmed.withheld.iter().map(|(a, _)| a.as_str()).collect();
		withheld.sort_unstable();
		assert_eq!(
			withheld,
			vec!["north", "south"],
			"every author is withheld: a peer's silence covers nobody"
		);
		assert_eq!(spine.marks().get("north"), 2, "the facts are still counted");
		assert_eq!(spine.marks().get("south"), 1);
	}

	/// **A box with no record in force still trims to the checkpoint.**
	/// There is no family whose peers could be owed anything, so `None`
	/// applies exactly as it always did — the design change is only about
	/// member boxes, and the federation of zero keeps its cheap log.
	#[test]
	fn no_record_still_trims_to_the_checkpoint() {
		let dir = tmp_dir("no_record_trim");
		let pool = Pool::open_at(
			dir.join("pool"),
			&dir.join("keys/family.k"),
			&dir.join("keys/node.k"),
		)
		.unwrap();
		let spine = Spine::<Toy>::open(&dir.join("toy.redb")).expect("a spine");
		spine.import(&ToyData::default()).unwrap();
		commit(&spine, "north", 1, "a");
		commit(&spine, "north", 2, "b");

		assert_eq!(
			live_floor_with(None, None, &pool, "toy"),
			None,
			"no record, no floor to prove: the checkpoint gate alone"
		);
		// The seal lane installs the checkpoint's base before its trim; a
		// drop outside a base is not safe, whatever the gate is asked.
		spine
			.install_base(spine.oplog_end(), &spine.fold())
			.unwrap();
		let trimmed = spine.oplog_trim_marks(spine.oplog_end(), None);
		assert_eq!(
			trimmed.dropped, 2,
			"the checkpoint alone drops what it covers"
		);
		assert!(trimmed.withheld.is_empty());
		assert!(spine.oplog_since(0, usize::MAX).is_empty());
		assert_eq!(
			spine.marks().get("north"),
			2,
			"the marks ledger remembers what the trim dropped"
		);
	}
}
