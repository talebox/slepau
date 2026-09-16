//! The seal loop, driven the way a service drives it.
//!
//! Its own test binary on purpose: `POOL_FOLDER` is a process-wide
//! `lazy_static` and a [`Conf`] resolves once, so the environment has to
//! be set before anything reads it. Two scenarios, in order, in one test:
//!
//! 1. a burst of saves produces exactly **one** seal (the debounce),
//! 1. the head that seal signs carries what the pen applied (D3), and
//! 1. M1's acceptance — the DB file and the legacy backups deleted, and
//!    the node comes back from its own pool head.

use std::{
	fs,
	sync::{Arc, RwLock},
	time::Duration,
};

use client::{
	journal::Entry,
	union::{Held, Took},
};
use common::{
	Cache,
	conf::Conf,
	init::{
		backup::{backup_service, seal_debounce},
		init, pool,
	},
	node::{Intake, Plane},
	test_env::TmpDir,
	utils::{LockRecover, LockedAtomic, get_secs},
	wire::WireHandle,
};
use serde_json::{Value, json};
use tokio::sync::watch;

/// The debounce this suite runs the loop at, and the window every
/// assertion below is written against.
const DEBOUNCE: Duration = Duration::from_millis(500);

/// Everything this test owns, in one throwaway directory — taken away
/// again when the test passes, kept when it doesn't.
fn setup() -> TmpDir {
	let dir = TmpDir::new("common_pool_backup", "seal_loop");
	fs::create_dir_all(dir.join("vreji")).unwrap();
	// sonnerie wants an (empty) main db file to exist
	fs::write(dir.join("vreji/main"), "").unwrap();

	// Prefixed, the way the one binary sets them; the unprefixed forms
	// every `config/<svc>/dev.toml` still uses are the fallback, and
	// `common::conf`'s own tests pin that half.
	// FIXME: Audit that the environment access only happens in single-threaded code.
	unsafe { std::env::set_var("CHUNK_DB_PATH", dir.join("chunk.db.json")) };
	// FIXME: Audit that the environment access only happens in single-threaded code.
	unsafe { std::env::set_var("CHUNK_DB_BACKUP_FOLDER", dir.join("chunk_back")) };
	// FIXME: Audit that the environment access only happens in single-threaded code.
	unsafe { std::env::set_var("POOL_FOLDER", dir.join("chunk_pool")) };
	// FIXME: Audit that the environment access only happens in single-threaded code.
	unsafe { std::env::set_var("K_FAMILY", dir.join("family.k")) };
	// FIXME: Audit that the environment access only happens in single-threaded code.
	unsafe { std::env::set_var("K_NODE", dir.join("node.k")) };
	// FIXME: Audit that the environment access only happens in single-threaded code.
	unsafe { std::env::set_var("DB_PATH_LOG", dir.join("vreji")) };
	// The debounce the loop under test runs on, the same shape
	// `tests/it/node/mod.rs` sets `TALEBOX_JOIN_POLL_MS` in: this suite has
	// to watch a second seal *not* arrive, and the shipped five seconds —
	// twice over, once for the burst to settle and once to be sure it
	// settled alone — was most of what it cost. Half a second keeps an
	// eight-fold margin over the 60 ms between the saves below.
	// FIXME: Audit that the environment access only happens in single-threaded code.
	unsafe {
		std::env::set_var("TALEBOX_SEAL_DEBOUNCE_MS", DEBOUNCE.as_millis().to_string())
	};
	dir
}

/// A pen with nothing but a memory: what it applied is what the next head
/// has to say, and the rest of [`Intake`] is the union verb's business and
/// has its own suite.
struct Pen;

impl Intake for Pen {
	fn seen(&self, _user: &str, _op: &str) -> bool { false }

	fn take(
		&self,
		_from: &str,
		_user: &str,
		_entry: &Entry,
	) -> Result<Took, common::error::Error> {
		Err(common::error::Error::refused(
			"nothing is carried in this test",
		))
	}

	fn applied(&self) -> Vec<Held> {
		vec![Held::new("john", "babab_dabab"), Held::new("nina", "gutuk")]
	}
}

/// Polls until the service's sealed sequence reaches `seq`, or gives up.
async fn wait_for_seal(conf: &Conf, seq: u64) {
	for _ in 0..300 {
		if conf.sealed_seq().is_some_and(|v| v >= seq) {
			return;
		}
		tokio::time::sleep(Duration::from_millis(100)).await;
	}
	panic!(
		"the node never sealed up to {seq} (it is at {:?})",
		conf.sealed_seq()
	);
}

/// Watches the seal count hold at `seq` for two whole debounces.
///
/// The claim is an *absence*: a second seal scheduled off the same burst
/// has to land inside a debounce of the first, and this is what says it
/// didn't. Polled, like [`wait_for_seal`] — and the window is [`DEBOUNCE`],
/// not a guess at the shipped five seconds.
async fn holds_still_at(conf: &Conf, seq: u64) {
	let until = std::time::Instant::now() + DEBOUNCE * 2;
	loop {
		assert_eq!(
			conf.sealed_seq(),
			Some(seq),
			"ten saves, one seal — and it stays one"
		);
		if std::time::Instant::now() >= until {
			return;
		}
		tokio::time::sleep(DEBOUNCE / 4).await;
	}
}

#[tokio::test(flavor = "multi_thread")]
async fn the_seal_loop_debounces_and_the_pool_recovers_the_db() {
	let dir = setup();
	let conf = Conf::of("chunk");
	assert_eq!(conf.pool_dataset, "chunk", "named by CHUNK_DB_PATH");
	assert_eq!(
		seal_debounce(),
		DEBOUNCE,
		"the loop is running on the knob this suite set — if the name ever \
		moves, this test silently pays the shipped five seconds again"
	);
	// The pen this box holds, as the seal loop will find it: the same seam
	// the union verb asks "have you seen this op", asked the other way round.
	Plane::install(Plane::new(WireHandle::new(), None))
		.register_intake("chunk", Arc::new(Pen));
	// `last_backup` now, so the 2-hourly tick doesn't fire at boot: what
	// is being measured here is the debounce, not the schedule
	let cache: LockedAtomic<Cache> = Arc::new(RwLock::new(Cache {
		last_backup: get_secs(),
	}));
	let db: LockedAtomic<Value> = Arc::new(RwLock::new(json!({"notes": ["one"]})));
	let (shutdown_tx, shutdown_rx) = watch::channel(());
	let loop_handle =
		tokio::spawn(backup_service(conf, cache.clone(), db.clone(), shutdown_rx));

	// The node can seal but hasn't: sequence 0, and the write landing now
	// will be covered by seal 1. That pair is the whole durable-ack seam.
	tokio::time::sleep(Duration::from_millis(300)).await;
	assert_eq!(
		conf.sealed_seq(),
		Some(0),
		"a fresh pool has sealed nothing"
	);
	assert_eq!(conf.pending_seq(), Some(1));
	assert_eq!(conf.sealed().map(|v| v.secs), Some(0), "and never sealed");
	assert_eq!(
		Conf::of("auth").sealed_seq(),
		None,
		"and it is chunk's sequence, not the process's"
	);

	// A burst of saves, the way a person typing produces them
	for i in 0..10 {
		db.wlock()["notes"] = json!([format!("edit {i}")]);
		conf.notify_saved();
		tokio::time::sleep(Duration::from_millis(60)).await;
	}
	assert_eq!(
		conf.sealed_seq(),
		Some(0),
		"nothing seals while the burst is still going"
	);

	wait_for_seal(conf, 1).await;

	// **D3.** The head that seal signed says what the pen applied, so a
	// journal on some other box clears itself off a signature instead of a
	// round trip. Read back off disk, verified, like any other holder would.
	let head = pool()
		.expect("the seal loop opened one")
		.latest_head("chunk")
		.unwrap()
		.expect("seq 1 is on disk");
	assert!(head.head.applied.has("john", "babab_dabab"));
	assert!(head.head.applied.has("nina", "gutuk"));

	// Long enough for a second debounce to have fired, had the burst
	// scheduled more than one: the count has to hold at 1 while the window
	// runs, not merely read 1 at the end of it
	holds_still_at(conf, 1).await;
	assert!(
		conf.sealed().is_some_and(|v| v.secs > 0),
		"and it says when, so a widget can say 'sealed n s ago'"
	);

	// Shutting down seals once more: the last thing a node does is make
	// the last thing it did durable
	shutdown_tx.send(()).unwrap();
	loop_handle.await.unwrap();
	assert_eq!(conf.sealed_seq(), Some(2), "a graceful shutdown seals");

	// M1's acceptance. The DB file and every legacy backup are gone; the
	// pool head is all this node has left of itself.
	fs::remove_file(dir.join("chunk.db.json")).ok();
	fs::remove_dir_all(dir.join("chunk_back")).ok();
	assert!(!dir.join("chunk.db.json").exists());

	let recovered: Value = init(conf).await;
	assert_eq!(
		recovered,
		json!({"notes": ["edit 9"]}),
		"recovered from the pool head, at the highest verified seq"
	);
}
