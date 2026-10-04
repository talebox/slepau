//! The seal loop, driven the way a service drives it.
//!
//! Its own test binary on purpose: `POOL_FOLDER` is a process-wide
//! `lazy_static` and a [`Conf`] resolves once, so the environment has to
//! be set before anything reads it. One scenario, in order, in one test:
//!
//! 1. a burst of writes produces exactly **one** seal (the debounce),
//! 1. the head that seal signs carries what the pen applied (D3), and
//! 1. a write nobody notified the loop about is still sealed on the way out
//!    — the last thing a node does is make the last thing it did durable.
//!
//! What this file no longer drives is the savefile era: the recovery half
//! of M1's acceptance — delete the file, and the box comes back from its
//! own pool head — is [`common::spine::boot`]'s ladder and
//! `slepau/talebox/tests/it/recovery.rs`, and the atomic save it used to go
//! through is `common/src/init/mod.rs`'s own cells.

use std::{fs, sync::Arc, time::Duration};

use client::{
	journal::Entry,
	union::{Held, Took},
};
use common::{
	conf::Conf,
	init::{
		backup::{seal_debounce, spine_backup_service},
		pool,
	},
	node::{Intake, Plane},
	spine::{
		Spine,
		notes::{NoteOp, NoteRows, Notes, NotesData},
	},
	test_env::TmpDir,
	utils::get_secs,
	wire::WireHandle,
};
use tokio::sync::watch;

/// The debounce this suite runs the loop at, and the window every
/// assertion below is written against.
const DEBOUNCE: Duration = Duration::from_millis(500);

/// Everything this test owns, in one throwaway directory — taken away
/// again when the test passes, kept when it doesn't.
///
/// The box's home is that directory: one name, and the spine, the pool, the
/// keys and the log all land inside it. `Conf::of("chunk")` therefore
/// answers this test's spine ([`common::home::spine`]) without a second
/// name being set.
fn setup() -> TmpDir {
	let dir = TmpDir::new("common_pool_backup", "seal_loop");
	// FIXME: Audit that the environment access only happens in single-threaded code.
	unsafe { std::env::set_var("TALEBOX_DATA", dir.as_os_str()) };
	fs::create_dir_all(dir.join("vreji")).unwrap();
	// sonnerie wants an (empty) main db file to exist
	fs::write(dir.join("vreji/main"), "").unwrap();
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

/// One write, the way a door makes it: its rows and its op in one commit.
fn write(spine: &Spine<Notes>, id: u64) {
	let id = format!("note {id}");
	let words = format!("words for {id}");
	let mut rows = NoteRows::default();
	rows.put.push((id.clone(), words.clone()));
	let seqs = spine.commit(
		rows,
		vec![NoteOp {
			op: format!("op-{id}"),
			id,
			value: words,
			base: None,
		}],
		"nina",
		true,
	);
	assert_eq!(seqs.len(), 1, "one op, one seq");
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
			"ten writes, one seal — and it stays one"
		);
		if std::time::Instant::now() >= until {
			return;
		}
		tokio::time::sleep(DEBOUNCE / 4).await;
	}
}

#[tokio::test(flavor = "multi_thread")]
async fn the_seal_loop_debounces_and_the_shutdown_seals() {
	let dir = setup();
	let conf = Conf::of("chunk");
	assert_eq!(
		conf.pool_dataset, "chunk",
		"the service's own name, and no name sets it"
	);
	assert_eq!(
		conf.spine_path,
		dir.join("chunk.spine.redb"),
		"the home's spine"
	);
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

	// The spine this box seals: notes, the model schema `common::spine`
	// already carries for its own cells, on a path of this test's own.
	let spine =
		Arc::new(Spine::<Notes>::open(&dir.join("chunk.spine.redb")).expect("a spine"));
	spine.import(&NotesData::default()).unwrap();
	// The tick's row, so the 2-hourly tick doesn't fire at boot: what is
	// being measured here is the debounce, not the schedule
	spine
		.config_put("last_backup", &get_secs())
		.expect("a writable config table");

	let (shutdown_tx, shutdown_rx) = watch::channel(());
	let loop_handle = tokio::spawn(spine_backup_service(conf, spine.clone(), shutdown_rx));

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

	// A burst of writes, the way a person typing produces them
	for i in 0..10 {
		write(&spine, i);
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

	// A write nobody notified the loop about — a sweep, an import, a replay
	// off the wire — and then the signal. Nothing wakes the debounce, so
	// what covers this op is the shutdown's own seal.
	write(&spine, 99);
	shutdown_tx.send(()).unwrap();
	loop_handle.await.unwrap();
	assert_eq!(conf.sealed_seq(), Some(2), "a graceful shutdown seals");
}
