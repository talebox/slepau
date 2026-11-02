//! kurji, as a library.
//!
//! Everything that used to live in `main.rs` between the greeting and the
//! signal handler. `main.rs` is a shim over [`build`] and the `talebox`
//! bin calls the same function, so there is one copy of kurji's wiring.

use std::{
	sync::{Arc, RwLock},
	time::{Duration, SystemTime},
};

use axum::{
	Extension, Router,
	extract::{DefaultBodyLimit, FromRef},
	middleware::from_fn,
	routing::{delete, get, post},
};
use common::{
	conf::Conf,
	fenced::{Fence, fence_writes},
	init::backup::spine_backup_service,
	node::Slepau,
	socket::{ResourceMessage, ResourceSender, SocketOpts},
	utils::{LockRecover, LockedAtomic},
	vreji::log_node,
};
use hyper::StatusCode;
use pool::{MarkSource, Pool, PoolError, PoolResult, seal::Address};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tower_http::timeout::TimeoutLayer;

use crate::{
	attic, canon, db, derive, ends, ingest, librarian, library, library_ends, read, relay,
	socket, views,
};

pub const SERVICE: &str = "kurji";
pub const GREETING: &str = "\
	Hey, I'm Kurji!\n\
	I hold all your files in a nice format.\n\
	\n\
	I'm a rusty HTTP slepau\n\
	that aims to be self contained.\n\
	\n\
	Cookie `auth` tells me who you are 😉\n\
	\n\
	";

/// kurji's slice of the environment: `KURJI_<NAME>`, else `<NAME>` —
/// [`common::conf::Conf`]'s rule, for the knobs above and nothing
/// path-shaped. Every path kurji reads or writes is the box's home plus a
/// name ([`common::home`], [`crate::media_folder`], [`crate::cache_folder`]).
pub fn conf() -> &'static Conf { Conf::of(SERVICE) }

/// Every boot-time singleton kurji's doors reach for, in one place.
///
/// The doors took these as `Extension`s — 58 params off four layers, and
/// a missing layer a 500 found by whoever opened that door. As the
/// router's state they are part of its type: forget one and the crate
/// doesn't build. Each field derives [`FromRef`], so a door that wants
/// the DB asks for the DB rather than for everything.
///
/// **Per-request values stay extensions**, which is what extensions are
/// for: `auth::UserClaims` (who is asking) arrives per request and belongs
/// nowhere near here.
/// So does the [`Fence`], for a different reason — `common::fenced::
/// fence_writes` is shared middleware, and shared middleware can only
/// reach a request extension.
#[derive(Clone, FromRef)]
pub struct AppState {
	/// The corpus, and every index derived from it.
	pub db: LockedAtomic<db::DB>,
	/// **The librarian's store** (`docs/kurji.md`): the register
	/// (told, profiles), the derived columns and the judgments — kurji's own
	/// `<home>/library.spine.redb`, named for what it holds rather than for
	/// the crate that used to hold it. The library's own doors write and
	/// read it, and `/about` answers a person's own content straight out of
	/// it. Nothing is carried over from lanli's old file: an empty store
	/// refills itself by re-deriving.
	pub library: LockedAtomic<lanli::db::DB>,
	/// The fanout a door's ping rides out on (`common::socket`).
	pub resource_tx: ResourceSender,
	/// The pool this node seals into, when it has one. A door that seals a
	/// finished upload ([`crate::db::blobs::seal_spool`]) asks for it here;
	/// `None` is a box that serves but does not seal — kurji's bytes half
	/// is additive, and an upload still lands in its own store.
	pub pool: Option<&'static Pool>,
	/// Where a door asks for the conversion it needs right now;
	/// [`db::task::conversion_service`] drains the other end.
	pub task_tx: mpsc::Sender<db::task::Task>,
	/// **Where a door asks for a derivation** (`docs/kurji.md`):
	/// the loop is a kurji task now, and asking for one is a `202`.
	pub derive: crate::derive::Handle,
	/// So an open socket lets go when the box stops.
	pub shutdown_rx: watch::Receiver<()>,
}

impl AppState {
	/// The state a test's router runs on: a DB and a fanout that are real,
	/// and nothing behind the other two.
	///
	/// A dropped task receiver and a dropped shutdown sender are exactly
	/// what a unit test wants — a door that reaches for either is a door
	/// that needs the conversion service or the socket loop, and it will
	/// say so rather than quietly passing.
	#[cfg(test)]
	pub fn for_test(db: LockedAtomic<db::DB>, resource_tx: ResourceSender) -> Self {
		Self {
			db,
			// An empty library with no spine: a door that reaches for the
			// store is a door whose test should hand it one (see
			// `librarian`'s own cells).
			library: Arc::new(RwLock::new(lanli::db::DB::default())),
			resource_tx,
			pool: None,
			task_tx: mpsc::channel(1).0,
			derive: crate::derive::Handle::channel().0,
			shutdown_rx: watch::channel(()).1,
		}
	}
}

/// kurji's routes, with no listener behind them.
///
/// Split out of [`build`] so the layer stack that actually serves — the
/// fence, the login, the librarian's hand, in the order they are really
/// mounted — is the one a test drives. A second router written for the
/// tests would agree with this one right up until it didn't: the wiring
/// was exercised only by the it-suite spawning a real binary, which is
/// the most expensive place to catch the cheapest class of bug.
pub fn router(state: AppState, fence: Fence) -> Router {
	// Everything the fence guards, which is every unsafe method it carries
	// and not one route at a time: kurji has no write that arrives as a
	// safe one, so a per-route mount would be a dozen places to forget one.
	// What the blanket costs is the exception it can't express — the reads
	// that arrive as POST, lifted out below by hand.
	//
	// HTTP only, and deliberately. kurji's socket dispatch writes nothing —
	// but a view's paged ask carries its query in `value`, and
	// `Fence::check_socket` reads a `value` as a write, so guarding the
	// socket too would refuse a *read* on a fenced node. Reads are always
	// served; see `common::fenced`.
	let fenced = Router::new()
		.route(
			"/stream",
			// Members only, like every other read: the librarian that used to
			// hold a client socket here for pings retired with the listener
			// (`docs/kurji.md`), so a service token opens nothing.
			get(socket::websocket_handler)
				.layer::<_, std::convert::Infallible>(from_fn(
					auth::validate::flow::auth_required,
				))
				.layer(short_timeout()),
		)
		// The test lane's probe: the it-suite and `web/e2e` read the box's raw
		// counts here (`ends::stats`); no web app does — the room works from
		// the snapshot doors.
		.route(
			"/stats",
			get(ends::stats)
				.layer::<_, std::convert::Infallible>(from_fn(
					auth::validate::flow::auth_required,
				))
				.layer(short_timeout()),
		)
		// The reference registry's write door (docs/anchor.md M0d): a sibling
		// service states which media its records reference. Gated on a
		// service token (auth::service), not a login.
		.route(
			"/claims/{service}",
			post(ends::claims_post).layer(short_timeout()),
		)
		// Every other door, once per spelling — see [`user_routes`].
		.merge(user_routes(""))
		.merge(user_routes("/kurji"))
		.layer(from_fn(fence_writes));

	let app = Router::new()
		.merge(fenced)
		// …and outside it, the reads that only look like writes.
		.merge(reads_as_posts(""))
		.merge(reads_as_posts("/kurji"))
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		.with_state(state);
	// The fence `fence_writes` reads — shared middleware can only reach a
	// request extension, so it rides in the shed as one.
	common::serve::shed(app, Some(Extension(fence)))
}

/// **The records' addresses and the tree's rewind pointers, as the pool's
/// marks.** Every sealed original an ingest recorded — a [`pool::MarkSource`],
/// so GC keeps those bytes and an export carries them — **plus the sealed
/// manifest of every prior version an entry still keeps** ([`Tree::seals`]):
/// a skipped version is a pointer, and a pointer no record names anymore
/// must still hold its bytes in the pool (`docs/anchor.md`, "Rewind is prior
/// pointers"; `docs/persistence.md`). Kurji's records and its tree live in
/// the DB, the manifests live in the pool, and this is the one place they
/// meet.
///
/// A walk that can't read every record is an `Err`, never a short answer:
/// the pool freezes the sweep on one, because an incomplete mark set must
/// never authorize a deletion.
pub(crate) struct Originals(pub(crate) LockedAtomic<db::DB>);

impl MarkSource for Originals {
	fn marks(&self) -> PoolResult<Vec<Address>> {
		let db = self.0.rlock();
		let mut out = std::collections::BTreeSet::new();
		db.for_each_record(|media| {
			if let Some(address) = media.meta.pool() {
				out.insert(address);
			}
		})
		.map_err(|e| PoolError::Format(format!("kurji's records: {e}")))?;
		out.extend(db.tree_seals());
		Ok(out.into_iter().collect())
	}
}

/// A boot pass that aborted. [`build`]'s blocking sweep block used to be
/// ended with `.await.ok()`, so a panic anywhere in it vanished: the
/// sibling passes wrote no row and the log simply stopped (Finding B).
/// This is the one place that silence is broken — an `error!` and the
/// node's own `media_sweeps_aborted` row, so a sweep that didn't finish
/// is a state a keeper can see.
fn record_sweep_abort(why: &str) {
	log::error!("A boot sweep aborted: {why} — the passes after it didn't run.");
	log_node("media_sweeps_aborted", [1, 0, 0, 0, 0]);
}

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();
	// Which converters this box has decides which source kinds are convertible at
	// all; probe once here so the planner only ever reads memory
	db::extract::probe_capabilities();

	// What kurji has changed, mainly used to inform the UI
	// let (media_tx, media_rx) = broadcast::channel(5);
	// Immediate tasks being requested from the task service. Sized for a
	// burst (a browsed dir's thumbs all ask at once); the service drains
	// it greedily, so senders shouldn't stall on capacity.
	let (task_tx, task_rx) = mpsc::channel(64);
	// 256 and not 16 (the hardening plan's P13): a wave of finished
	// conversions — a page of thumbs, an import's backlog draining — used
	// to overrun a 16-slot ring, and a lagged socket *skips* the pings it
	// missed (`common::socket`), so a viewer sat on stand-ins until they
	// asked for something again. The ring is pointers; the insurance is
	// cheap. Lagged-skip stays the backstop.
	let (resource_tx, _resource_rx) = broadcast::channel::<ResourceMessage>(256);

	// The pusher rides the same fanout the sockets do — one subscriber per
	// service process, beside the socket loop rather than in
	// `Slepau::with_resource`, so the one binary wakes once (`common::push`).
	common::push::subscribe(resource_tx.clone());

	// The spine (docs/anchor.md M0b): redb is the truth once it exists; a
	// savefile (or pool head, or legacy backup) imports into it exactly once
	let db = db::spine::boot(conf);
	let db = Arc::new(RwLock::new(db));

	// **The librarian's store, now kurji's** (`docs/kurji.md`):
	// a fresh `<home>/library.spine.redb`, named for what it holds rather
	// than for the crate that used to hold it. **Nothing is carried over.**
	// lanli's old `<home>/lanli.spine.redb` is not read, not fallen back to
	// and not backfilled from — and since stage 3 there is no lanli process
	// left to read it either: a box that ports over starts with an empty
	// librarian store and rebuilds it by re-deriving.
	//
	// What that costs is a box's warmth, never its knowledge: every derived
	// column comes back from a sweep (the free rungs at once, the model's
	// own by asking again), and the one register nobody can speak again is
	// what people *said* to the librarian — `told` and profiles.
	let library = Arc::new(RwLock::new(lanli::db::spine::boot_at(
		&common::home::spine("library"),
	)));

	// Where a cargo of facts that arrived from another box becomes this
	// box's log. Registered on the plane, unconditionally — who may write
	// this dataset is the record's runtime answer, and the fence is what
	// refuses what this box may not take, on this path as on every other.
	if let Some(plane) = common::node::Plane::current() {
		plane.register_intake(
			SERVICE,
			Arc::new(relay::Relay::new(db.clone(), resource_tx.clone())),
		);
		// …and the library's facts face, under lanli's own service name:
		// whoever holds the fact log holds the face (`crate::library`, and
		// the reason it moved here with the store).
		plane.register_intake(
			lanli::SERVICE,
			Arc::new(library::Relay::new(library.clone(), resource_tx.clone())),
		);
	}
	// The live originals no head reaches: GC and export must know about
	// them ([`Originals`]). Registered once, beside the relay, and only on
	// a box that has a pool at all.
	if let Some(pool) = common::init::pool() {
		pool.set_mark_source(Arc::new(Originals(db.clone())));
	}
	// Handed out once, the way the conversion service takes `task_wake`:
	// the serving doors mark a record here after their guards drop, and
	// nothing on that path opens a transaction (the hardening plan's P2).
	let hits = db.rlock().hits();
	// The sweeps' all-clear: the conversion service queues but starts
	// nothing until this fires (MEDIA-2). The load fills the queue before
	// the folders have been looked at, and a conversion racing the sweeps
	// had its `.part` reaped as an orphan or its legacy input moved away
	// — failed tasks and 404s on exactly the boot after a big import.
	let (swept_tx, swept_rx) = oneshot::channel();
	let maintenance_handle;
	{
		let db = db.clone();
		let mut shutdown_rx = shutdown_rx.clone();
		let resource_tx = resource_tx.clone();
		maintenance_handle = tokio::spawn(async move {
			let scan_db = db.clone();
			let swept = tokio::task::spawn_blocking(move || {
				// The DB is the truth about what exists — no folder scan at
				// boot. What's left is cheap at any scale: crashed uploads'
				// leftovers, cache and blob orphans. Anything written from here
				// on is live work — the doors are open — and the sweeps
				// leave it.
				let since = SystemTime::now();
				db::def::clean_parts(since);
				// The date ladder's backfill: records already carrying the
				// facts (a stored probe date, a dated name) get their `taken`
				// without re-reading a byte; the rest wait for the probe sweep
				db::taken::backfill(&scan_db);
				// D8's reconcile: names under `tree/` for bytes no record
				// holds and the store doesn't have — what a delete that
				// crashed between its commit and the door's unfiling left
				// behind, before `DB::del` absorbed that step. One pass,
				// journaled like any other unfiling.
				let unfiled = scan_db.wlock().reconcile_tree();
				if unfiled > 0 {
					scan_db.wlock().flush_tree("");
				}
				// The box's rewind bound, run where the box already does
				// housekeeping (docs/anchor.md, "Rewind is prior pointers"):
				// a budget or cap that moved since the rows landed applies
				// here, and a trim that cut something journals itself.
				let rewound = scan_db.wlock().trim_rewind();
				if rewound > 0 {
					log::info!("Trimmed {rewound} prior version(s) past the box's rewind bound.");
				}
				// The names the fold drops (2026-09-23): the pre-fix naming
				// lane authored its patches under the service, whose counter
				// stream is not the record's, so names that arrived after a
				// birth can sort below it and fold away. The rows still show
				// them; this restates each (its date rung too) as a fact under
				// an owner, above the record's existence fact and the standing
				// name write. Idempotent — a second run finds the log and the
				// rows agreeing and writes nothing.
				scan_db.wlock().repair_dropped_names();
				db::def::cache_sweep(&scan_db.rlock(), since);
				// The blob store's half (MEDIA-4): blobs no record holds are
				// counted, and collected past the history window
				db::def::orphan_sweep(&scan_db.rlock(), since);
				// The other direction (the plan's D2): blobs the records hold
				// that the store has lost. The records stay — a re-upload
				// heals them, and the pass names each one so a person can
				// tell whether the bytes are gone or just moved. A copy
				// every holder can re-materialize is deliberately absent
				// (S3's eviction): a cache miss, not a loss.
				{
					let db = scan_db.rlock();
					let pool = common::init::pool();
					db::blobs::verify(db.hashes(), db.unaddressed(), |missing| {
						db.evictable(missing, pool)
					});
				}
				// The op-log keeps its window (MEDIA_HISTORY_WINDOW_SECS)
				scan_db.rlock().trim_oplog();
			})
			.await;
			if let Err(e) = swept {
				// A panic anywhere in the passes above used to vanish here —
				// the `.await.ok()` swallowed it, and the passes after it
				// simply never ran, so the log showed one row and then
				// nothing (Finding B). The box keeps serving; the abort is
				// recorded, never silent.
				record_sweep_abort(&e.to_string());
			}
			// Sent even when a sweep panicked: a conversion service that
			// never starts would be the worse outcome
			swept_tx.send(()).ok();
			// Legacy media get probed at boot; the same pass then stays
			// parked for the attic's ingests (the probe-only pass —
			// docs/lanli.md, ask #2), so their future requests can be
			// planned instead of blindly transcoded and the librarian has
			// facts without a pre-warm
			db::probe::probe_sweep(db, resource_tx, &mut shutdown_rx).await;
		});
	}

	// **The loop, as a kurji task** (`docs/kurji.md`): lanli's
	// sweep and pass, running where the store and the bytes are. Its input
	// bytes come off this box's own store ([`derive::bytes::Store`]) — the
	// librarian-only doors that used to hand them over retired with it.
	let (derive, derive_rx) = derive::Handle::channel();
	let source: Arc<dyn derive::bytes::Media> = Arc::new(derive::bytes::Store {
		media: db.clone(),
		task_tx: task_tx.clone(),
	});
	let derive_service = tokio::spawn(derive::service(
		library.clone(),
		db.clone(),
		source,
		resource_tx.clone(),
		shutdown_rx.clone(),
		derive.clone(),
		derive_rx,
	));

	let app = router(
		AppState {
			db: db.clone(),
			library: library.clone(),
			resource_tx: resource_tx.clone(),
			pool: common::init::pool(),
			task_tx,
			derive: derive.clone(),
			shutdown_rx: shutdown_rx.clone(),
		},
		common::node::fence(conf),
	);

	let conversion_service = tokio::spawn(db::task::conversion_service(
		db.clone(),
		shutdown_rx.clone(),
		resource_tx.clone(),
		task_rx,
		swept_rx,
	));

	// The serving path's write-through, batched (the hardening plan's
	// P2/R5): every cache hit marks its record here, and this writes the
	// dirty rows back in one transaction — instead of a redb write per
	// thumbnail GET, under the DB's read guard.
	let hit_flusher =
		tokio::spawn(hit_flusher(db.clone(), hits.clone(), shutdown_rx.clone()));

	// The seal lane: checkpoint + ops-since into the pool, debounced on
	// `notify_saved` — the doors notify at their barriers, so the household
	// RPO is the debounce, not a 2-hour timer. No plaintext dumps — the
	// spine is write-through, so there is nothing to save on a timer
	// anymore (`talebox spine kurji export` is the break-glass).
	let spine = db.rlock().spine().expect("boot attached the spine");
	let backup = tokio::spawn(spine_backup_service(conf, spine, shutdown_rx.clone()));

	// …and the librarian's seal lane, moved with its store: one more
	// `spine_backup_service` over the library's spine, under lanli's own
	// conf and dataset name — exactly the loop lanli ran in its own process.
	// The store is a local handle here (`boot_at`), which is the only shape
	// that has a spine to seal.
	let library_spine = library
		.rlock()
		.spine()
		.and_then(|spine| spine.direct())
		.expect("boot_at attached the librarian's spine");
	let library_backup = tokio::spawn(spine_backup_service(
		Conf::of(lanli::SERVICE),
		library_spine,
		shutdown_rx.clone(),
	));

	Slepau::bind(
		conf,
		app,
		vec![
			conversion_service,
			derive_service,
			maintenance_handle,
			backup,
			hit_flusher,
			library_backup,
		],
		Box::new(move || {
			// No savefile on the way out (M0b): every accepted write is
			// already committed to the spine — one durable barrier makes
			// the batch lane's tail crash-proof too. The seal loop cuts
			// its free checkpoint and seals last. The hit log drains first,
			// so the LRU signal the flusher was holding rides that barrier
			// instead of being lost.
			db.rlock().flush_hits();
			db.rlock().persist_barrier();
			// And nothing to write for the seal loop's mark: the backup tick
			// is a spine config row (docs/ram.md, D5), set when it turns.
		}),
	)
	.await
	// The ping plane: a conversion finishing on another node re-requests a
	// view here. Inert without a `common::node::Plane`, which is every dev
	// binary.
	.with_resource(resource_tx, shutdown_rx)
}

/// Writes the serving path's hit counters back, in batches.
///
/// Every cache hit used to be a redb write transaction — a full record
/// clone, a JSON serialize and a process-wide single-writer commit —
/// taken while the handler held the DB's read guard, on the busiest URL
/// kurji has (the hardening plan's P2/R5). The bump stayed in memory; the
/// write moved here.
///
/// It drains every [`FLUSH_EVERY`] **or** as soon as
/// [`FLUSH_DIRTY`] records are waiting, whichever comes first, and once
/// more on the way out (`Slepau::bind`'s exit hook, which also barriers).
/// So the LRU signal on disk may lag memory by up to five seconds. That
/// is the trade this exists to make: `count`/`last_hit` are hints the
/// eviction reads, losing a few costs at most one artifact evicted a
/// little early, and the alternative was an fsync-lane convoy per
/// thumbnail.
///
/// **There is deliberately no drain before a seal or a checkpoint**, and
/// the reason is worth writing down so nobody re-derives it:
///
/// - What lags is the hint and only the hint. The set is marked exactly
///   where `count`/`last_hit` move ([`db::HitLog`], `DB::resolve_key` and
///   `DB::standin_path` — the only two markers there are), so a checkpoint
///   that runs mid-window is never missing a record's content or its
///   existence; every other write already went down its own durable path.
/// - A checkpoint that misses up to five seconds of hint bumps costs a
///   slightly stale eviction order after a restore — a warm artifact
///   looking a little colder than it was — and nothing else.
/// - Wiring it would mean handing `common::init::backup`'s
///   `spine_backup_service` a kurji DB handle it has no other use for,
///   which couples a service every slepau shares to one slepau's cache
///   bookkeeping. Too much rope for a hint.
async fn hit_flusher(
	db: Arc<RwLock<db::DB>>,
	hits: db::HitLog,
	mut shutdown_rx: watch::Receiver<()>,
) {
	/// How long a hit may sit in memory before its row is written.
	const FLUSH_EVERY: Duration = Duration::from_secs(5);
	/// …or how many records may pile up first, whichever comes first.
	const FLUSH_DIRTY: usize = 256;
	/// How often the pile is looked at, when it isn't full yet.
	const POLL: Duration = Duration::from_millis(200);

	let mut last = std::time::Instant::now();
	loop {
		tokio::select! {
			_ = shutdown_rx.changed() => break,
			_ = tokio::time::sleep(POLL) => {},
		}
		let due = last.elapsed() >= FLUSH_EVERY || hits.len() >= FLUSH_DIRTY;
		if !due {
			continue;
		}
		last = std::time::Instant::now();
		let db = db.clone();
		// The drain and the commit are blocking work (a redb transaction);
		// off the async loop, like every other write kurji makes
		tokio::task::spawn_blocking(move || db.rlock().flush_hits())
			.await
			.ok();
	}
	// Whatever is left goes now, so a graceful stop doesn't drop it
	tokio::task::spawn_blocking(move || db.rlock().flush_hits())
		.await
		.ok();
}

/// What every door but the media ones runs under.
fn short_timeout() -> TimeoutLayer {
	TimeoutLayer::with_status_code(StatusCode::REQUEST_TIMEOUT, Duration::from_secs(30))
}

/// Media routes get a generous one: uploads can be big and slow, and
/// version-specific GETs wait on conversions (video can take minutes).
fn media_timeout() -> TimeoutLayer {
	TimeoutLayer::with_status_code(StatusCode::REQUEST_TIMEOUT, Duration::from_secs(600))
}

/// The read that arrives as POST, mounted **outside** the fence.
///
/// `docs/talebox_plan.md` §Write plane: *"serve reads, refuse writes"*
/// (`Err(Fenced)`). It reads and nothing else — it is a POST because its
/// question doesn't fit a query string, not because it changes anything —
/// so a 409 here turns a pen move into a broken page on a box holding
/// every byte the answer needs: the gallery draws no backlinks strip.
/// (`POST /kurji/views/counts` rode here too until its retirement,
/// 2026-09-26 — it had no caller, and it priced the membership alone.)
///
/// `ingest/have` reads too and is deliberately **not** here: it is the
/// first step of a write flow, and its refusal carries the owner's
/// addresses — so a client learns where the pen went before it ships a
/// batch of bytes, not after.
fn reads_as_posts(prefix: &str) -> Router<AppState> {
	Router::new()
		// The backlinks read, batched: `{ids: […]}` → `{id: [claims]}`,
		// owned ids only.
		.route(
			&format!("{prefix}/refs"),
			post(ends::media_refs_batch).layer(short_timeout()),
		)
		// …and the library's own reads that arrive as POSTs
		// (`docs/kurji.md`): a filter question carries a list of
		// clauses, a guesses ask a list of hashes and a colours ask three
		// lists — none of them writes a byte, and `fence_writes` reads a
		// POST as a write, so they sit here beside `/refs` rather than
		// under the fence. [`read_routes`] holds the GETs of the same
		// family.
		//
		// **`/when` and `/derive` ride here for the same reason**
		// (`docs/kurji.md`): the reader answers a suggestion and
		// applies nothing, and asking for a derivation queues work and
		// writes nothing a caller can name.
		.route(
			&format!("{prefix}/when"),
			post(library_ends::when).layer((
				from_fn(auth::validate::flow::auth_required),
				short_timeout(),
			)),
		)
		.route(
			&format!("{prefix}/derive"),
			post(library_ends::derive).layer((
				from_fn(auth::validate::flow::auth_required),
				short_timeout(),
			)),
		)
		.route(
			&format!("{prefix}/resolve"),
			post(read::resolve).layer((
				from_fn(auth::validate::flow::auth_required),
				short_timeout(),
			)),
		)
		.route(
			&format!("{prefix}/members"),
			post(read::members).layer((
				from_fn(auth::validate::flow::auth_required),
				short_timeout(),
			)),
		)
		.route(
			&format!("{prefix}/guesses"),
			post(read::guesses).layer((
				from_fn(auth::validate::flow::auth_required),
				short_timeout(),
			)),
		)
		.route(
			&format!("{prefix}/colours"),
			post(read::colours).layer((
				from_fn(auth::validate::flow::auth_required),
				short_timeout(),
			)),
		)
}

/// **The library's read doors** (`docs/kurji.md`) — the ones
/// that answer a plain GET, plus the two `told` doors that really do
/// write: `search`, the register, the corpus's own vocabulary and
/// machines, the anchors and the marks snapshot.
///
/// One login gate over all of them, the way [`view_routes`] keeps its
/// own: a person's own corpus is the whole scope of every answer, and
/// `public` owns nothing. Merged into [`user_routes`], so they answer
/// under both spellings.
fn read_routes(prefix: &str) -> Router<AppState> {
	Router::new()
		.route(
			&format!("{prefix}/search"),
			get(read::search).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/told"),
			get(read::told_get)
				.post(read::told_post)
				.layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/told/{{id}}"),
			delete(read::told_delete).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/vocabulary"),
			get(read::vocabulary).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/devices"),
			get(read::devices).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/marks"),
			get(read::marks).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/anchors"),
			get(read::anchors).layer(short_timeout()),
		)
		.layer(from_fn(auth::validate::flow::auth_required))
}

/// The view doors and the snapshot doors beside them: every one of them
/// is a logged-in person's, so they hang off one router and
/// [`views::login_required`] is mounted once, as a layer, instead of
/// being carried by each handler.
///
/// The doors: list/one/create/edit/delete over membership + layout
/// (`docs/kurji.md`'s seam 2 — read-only resolution against the asker's
/// own corpus), the fence and the edge (seam 3), the asker's own facts
/// and places (`docs/room.md` §2), and the runs' small door beside them
/// (`docs/ingest_status.md` §6).
fn view_routes(prefix: &str) -> Router<AppState> {
	Router::new()
		.route(
			&format!("{prefix}/views"),
			get(views::views_list)
				.post(views::views_post)
				.layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/views/{{id}}"),
			get(views::views_get)
				.patch(views::views_patch)
				.delete(views::views_delete)
				.layer(short_timeout()),
		)
		// The fence (seam 3): the two verbs, and the honesty line —
		// `docs/kurji.md`'s write-semantics table.
		.route(
			&format!("{prefix}/views/{{id}}/fence"),
			post(views::views_fence).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/views/{{id}}/edge"),
			get(views::views_edge).layer(short_timeout()),
		)
		// The snapshot doors (`docs/room.md` §2): the asker's own facts and
		// places, paged by id — ordinary logins, like the views; the
		// librarian's whole-box `/facts` keeps its own service gate.
		.route(
			&format!("{prefix}/facts/mine"),
			get(views::facts_mine).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/facts/places"),
			get(views::facts_places).layer(short_timeout()),
		)
		// …and the runs' own small door beside them (`docs/ingest_status.md`
		// §6): the asker's runs, one walk, no facts pages and no places walk
		// — what a room watching an ingest asks on the lane's pings instead
		// of re-pulling the whole snapshot for a card. A GET, so a pen move
		// never costs the card its numbers (reads answer, writes 409).
		.route(
			&format!("{prefix}/ingest/runs"),
			get(views::ingest_runs).layer(short_timeout()),
		)
		// The one gate for all of them — a view is one person's, and
		// `public` has none — outside each door's timeout, so a
		// logged-out ask is refused without waiting for one.
		.layer(from_fn(views::login_required))
}

/// Every door but `/stream`, `/stats`, `/claims/{service}` and
/// [`reads_as_posts`], once per spelling: nginx and the front door strip
/// `/kurji/`, a direct dev port doesn't. lanli's shape, for lanli's reason.
fn user_routes(prefix: &str) -> Router<AppState> {
	// The hand that used to run a tree write as the member named in an
	// `X-For` header (`librarian::for_user`) was retired at seam 4
	// (`docs/lanli.md`): no per-handler layer here, and the GET and DELETE
	// sharing a route never saw one anyway.

	// The upload door. `/` unprefixed, and the bare prefix otherwise: axum
	// keeps `/kurji` and `/kurji/` apart, and the callers post to the first.
	let root = if prefix.is_empty() { "/" } else { prefix };

	Router::new()
		.route(
			&format!("{prefix}/{{id}}"),
			get(ends::media_get)
				.patch(ends::media_patch)
				.delete(ends::media_delete)
				.layer(media_timeout()),
		)
		.route(root, post(ends::media_post).layer(media_timeout()))
		// The backlinks read: what still points at a record
		.route(
			&format!("{prefix}/{{id}}/refs"),
			get(ends::media_refs).layer(short_timeout()),
		)
		// A derived artifact's own immutable URL (`docs/transcription.md`):
		// the transcript's VTT, its text projection, by version key.
		.route(
			&format!("{prefix}/{{id}}/artifact"),
			get(ends::artifact).layer(short_timeout()),
		)
		// …and the two a person actually bookmarks (`docs/transcription.md`
		// §"Both shapes download"): the same bytes at a name anyone can
		// spell, answering the **fullest** listen the box holds rather than
		// making a reader choose a key. Asking for more than that is
		// `POST /derive`'s job, so there is no `?full=` here.
		.route(
			&format!("{prefix}/{{id}}/transcript.vtt"),
			get(ends::transcript_vtt).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/{{id}}/transcript.txt"),
			get(ends::transcript_txt).layer(short_timeout()),
		)
		// Where a record's bytes sit in your machines' trees — the
		// lightbox's provenance line. Owner-scoped inside, like the refs read.
		.route(
			&format!("{prefix}/{{id}}/spots"),
			get(attic::spots).layer(short_timeout()),
		)
		// A recording's waveform, as numbers (`derive::peaks`): one byte per
		// bucket (as many as the recording's own length asks for) behind its own
		// small door. Additive to
		// the baked PNG the gallery's poster rung still asks — the PNG stays
		// for the no-JS page and `mediaSession` artwork.
		.route(
			&format!("{prefix}/{{id}}/peaks"),
			get(ends::peaks).layer(short_timeout()),
		)
		// **The facts door**: one ask for what a player needs to show a record —
		// its name, family, bytes, length, shape, pages, poster key, whether its
		// waveform and words are on record, and who may read it. Every fact off
		// the box's own rows, never a build (see `ends::facts`), and the same
		// `may_read` rule and CORS header as `/peaks` beside it — the served
		// page that asks is sandboxed, so its fetch is cross-origin.
		.route(
			&format!("{prefix}/{{id}}/facts"),
			get(ends::facts).layer(short_timeout()),
		)
		// The caretaker's numbers: household bytes by place, person and
		// machine. Admin-gated inside.
		.route(
			&format!("{prefix}/breakdown"),
			get(ends::breakdown).layer(short_timeout()),
		)
		// The view doors and the snapshot doors beside them: one login gate
		// over all of them, in [`view_routes`].
		.merge(view_routes(prefix))
		// …and the library's own read doors (`docs/kurji.md`):
		// search, the told register, the vocabulary, the machines, the
		// anchors and the marks snapshot — the reads that used to be a hop
		// to a sibling, answered from the store this box already holds.
		.merge(read_routes(prefix))
		// **The doors that needed a model or the loop**
		// (`docs/kurji.md`): the reader behind the page's Save,
		// the correction that writes a person's word and lets the reader
		// sharpen it, the drop strip, the store's own account and the
		// person profile. They were lanli's while lanli had a process; the
		// process is a library now, so they answer here, at the same paths
		// under kurji's prefix and with the same JSON.
		.route(
			&format!("{prefix}/librarian"),
			get(library_ends::stats).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/arrivals"),
			get(library_ends::arrivals).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/correct"),
			post(library_ends::correct).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/profile"),
			get(library_ends::profile_get)
				.post(library_ends::profile_post)
				.layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/profile/{{id}}"),
			delete(library_ends::profile_delete).layer(short_timeout()),
		)
		// The ingest doors (docs/anchor.md M1): the have-protocol, batched
		// blob landing, the hosts/ tree journal. Logged-in users, like the
		// uploads — dacru speaks them with its owner's token.
		.route(
			&format!("{prefix}/ingest/have"),
			post(ingest::have).layer(short_timeout()),
		)
		// Big and slow like uploads — plus room for the batch itself:
		// clients bound a batch to 128MB, nginx caps bodies at the
		// `max_body` config/routes.toml sets (200M today), and axum's own
		// 2MB default would refuse the multipart before us.
		.route(
			&format!("{prefix}/ingest/blobs"),
			post(ingest::blobs)
				.layer((DefaultBodyLimit::max(200 * 1024 * 1024), media_timeout())),
		)
		// …and one blob in slices — the resumable lane for what outgrows a
		// batch. A slice is one batch's worth at most (clients cut at
		// 128MB), plus headroom — still far under nginx's cap, which is the
		// point: every slice fits the doors we already have.
		.route(
			&format!("{prefix}/ingest/blob/{{hash}}"),
			post(ingest::blob_slice)
				.layer((DefaultBodyLimit::max(129 * 1024 * 1024), media_timeout())),
		)
		.route(
			&format!("{prefix}/ingest/tree"),
			post(ingest::tree).layer(short_timeout()),
		)
		// Your machines, and the relabel that moves nothing
		// (`docs/kurji.md`, the mount contract): `dacru machines`' two
		// doors, asker-scoped inside.
		.route(
			&format!("{prefix}/machines"),
			get(ingest::machines).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/machines/rename"),
			post(ingest::machine_rename).layer(short_timeout()),
		)
		// The run's end (`docs/ingest_status.md` §5): one empty authenticated
		// request with the run's `X-Batch`. A lease's accelerator — small,
		// idempotent, and safe to lose.
		.route(
			&format!("{prefix}/ingest/end"),
			post(ingest::end).layer(short_timeout()),
		)
		// The card's own word (`docs/ingest_status.md` §4b): *I have been shown
		// this run* — kept per member and per run, so an end announces once
		// across reloads and devices. Not a call of the run; idempotent.
		.route(
			&format!("{prefix}/ingest/shown"),
			post(ingest::shown).layer(short_timeout()),
		)
		// The tree/ write doors (docs/anchor.md M3): the canonical,
		// human-owned root, organized by hand from a mount. Logged-in,
		// short — every op is one or two B-tree rows.
		.route(
			&format!("{prefix}/tree/mkdir"),
			post(canon::mkdir).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/tree/mv"),
			post(canon::mv).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/tree/rm"),
			post(canon::rm).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/tree/link"),
			post(canon::link).layer(short_timeout()),
		)
		// The rewind (docs/dacru.md §History): a prior version put back —
		// a normal write, so it is a tree door like the four above.
		.route(
			&format!("{prefix}/tree/restore"),
			post(canon::restore).layer(short_timeout()),
		)
		// The history window, cashed in (docs/anchor.md M5): invert op-log
		// rows — what makes accepting a librarian proposal safe. Logged-in,
		// and gated inside on the row's own actor. No web app calls it yet —
		// the test lane is its only caller (`anchor_blind_ingest.rs`, and
		// `canon`'s own tests); kept as the contract it is.
		.route(
			&format!("{prefix}/tree/undo"),
			post(canon::undo).layer(short_timeout()),
		)
		// The mount's read doors (docs/anchor.md M2): the tree walk dacru's
		// hosts/ room readdirs and stats through, and the blob fetch its
		// open() faults bytes in with. Logged-in, like the ingest doors.
		.route(
			&format!("{prefix}/tree/{{id}}"),
			get(attic::stat).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/tree/{{id}}/list"),
			get(attic::list).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/tree/{{id}}/lookup"),
			get(attic::lookup).layer(short_timeout()),
		)
		// …and the versions behind one entry's bytes: the pointers `dacru
		// versions` lists (docs/dacru.md §History).
		.route(
			&format!("{prefix}/tree/{{id}}/versions"),
			get(attic::versions).layer(short_timeout()),
		)
		// Big and slow like downloads: a blob can be a video
		.route(
			&format!("{prefix}/blob/{{hash}}"),
			get(attic::blob).layer(media_timeout()),
		)
		// A thumbnail by content hash — the attic's on-demand lane (M2b).
		// Generous like media_get's: a cold ask may wait behind a burst.
		.route(
			&format!("{prefix}/blob/{{hash}}/thumb"),
			get(attic::thumb).layer(media_timeout()),
		)
		// The librarian's facts feed retired with the listener: nothing but
		// the loop read it, and the loop is a kurji task now
		// (`docs/kurji.md`), reading `DB::facts_page` in process.
		// …and `/about`: one content's derived columns and told rows, for
		// whoever owns it — an ordinary member's door, answered straight out
		// of the store with no librarian process in the loop. A static
		// segment, so it cannot collide with `/{id}` (like `/stats`).
		.route(
			&format!("{prefix}/about"),
			get(librarian::about).layer((
				from_fn(auth::validate::flow::auth_required),
				short_timeout(),
			)),
		)
}
/// The socket options kurji's `/stream` runs with — plain text, and this
/// service's own durability.
pub fn socket_opts(user: &auth::UserClaims) -> SocketOpts {
	SocketOpts::authenticated(Some(conf()), auth::revoke::still_valid(user))
}

#[cfg(test)]
mod test {
	//! kurji's real layer stack, driven by `oneshot`.
	//!
	//! What these pin is the *mounting*, not the decisions: that the fence
	//! is reached at all, that it sits outside the login so a logged-out
	//! write meets the pen move rather than a 401, and that every door
	//! answers under both spellings. Before [`router`] existed, the only
	//! place any of that was exercised was the it-suite spawning a real
	//! binary — the most expensive place to catch the cheapest bug.

	use axum::body::Body;
	use common::{federation::Fed, fenced::Fenced};
	use hyper::Request;
	use tower::ServiceExt;

	use super::*;

	/// The router `build` mounts, with nothing running behind it.
	///
	/// The DB is empty and the task receiver is dropped on the spot: every
	/// door below answers before it needs either, and a door that stopped
	/// doing so would say so loudly rather than quietly passing.
	fn app(fence: Fence) -> Router {
		crate::test_env::own_home();
		router(
			AppState::for_test(
				Arc::new(RwLock::new(db::DB::default())),
				broadcast::channel::<ResourceMessage>(8).0,
			),
			fence,
		)
	}

	/// A box that held a record and can't read one now
	/// ([`Fed::closed`]): it refuses every write and serves every read.
	///
	/// The other fenced posture — the pen moved to a peer — needs a signed
	/// doc and a root key to set up, and reaches [`fence_writes`] through
	/// the very same [`Fence::check`]. What differs is the sentence in
	/// [`Fenced`], and the sentence is not what is mounted here.
	fn fenced() -> Fence {
		let dir = std::env::temp_dir().join("kurji_fence_unread");
		Fence::new(
			Some(Arc::new(Fed::closed(&dir, WHY))),
			"north",
			"north/media",
		)
	}
	const WHY: &str = "Your record won't read.";

	/// A request the way nginx hands one over — `x-real-ip` included, so a
	/// door that reads the caller's address answers rather than 500ing,
	/// which would make every `assert_ne!` below pass for the wrong reason.
	fn req(method: &str, uri: &str, body: &'static str) -> Request<Body> {
		Request::builder()
			.method(method)
			.uri(uri)
			.header("x-real-ip", "127.0.0.1")
			.header("content-type", "application/json")
			.body(Body::from(body))
			.unwrap()
	}

	async fn status_of(
		fence: Fence,
		method: &str,
		uri: &str,
		body: &'static str,
	) -> StatusCode {
		app(fence)
			.oneshot(req(method, uri, body))
			.await
			.unwrap()
			.status()
	}

	/// **Finding B's red cell.** A panic in the boot sweep block used to be
	/// swallowed by `.await.ok()`: the sibling passes wrote no row and the
	/// log simply stopped. The abort is now an `error!` and its own row, so a
	/// keeper can see a sweep that didn't finish.
	#[test]
	fn an_aborted_boot_sweep_is_recorded() {
		crate::test_env::own_home();
		let since = common::test_env::own_home_since();
		record_sweep_abort("task panicked: a boot pass");
		let rows = common::test_env::node_logged_since("media_sweeps_aborted", since);
		assert!(
			rows.iter().any(|r| r[0] == 1),
			"the abort is a state, never silent: {rows:?}"
		);
	}

	/// The pen moved, so a write is refused — and refused *before* the
	/// login, which is the whole point of where the layer sits: a client
	/// with a stale cookie must learn the pen moved, not that it is
	/// logged out.
	#[tokio::test]
	async fn a_fenced_write_is_refused_before_anyone_asks_who_is_writing() {
		let res = app(fenced())
			.oneshot(req("POST", "/kurji/views", r#"{"name":"mine"}"#))
			.await
			.unwrap();
		assert_eq!(res.status(), StatusCode::CONFLICT);
		let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
			.await
			.unwrap();
		let refused: Fenced = serde_json::from_slice(&bytes).unwrap();
		assert_eq!(
			refused.why, WHY,
			"the refusal is the fence's, carried to the caller intact"
		);
	}

	/// …and a solo box — every dev binary, every box that never joined a
	/// federation — is refused nothing. Without this the test above would
	/// pass just as well against a router that 409s everybody.
	#[tokio::test]
	async fn a_solo_box_is_refused_nothing() {
		assert_ne!(
			status_of(
				Fence::solo("north", "north/media"),
				"POST",
				"/kurji/views",
				r#"{"name":"mine"}"#
			)
			.await,
			StatusCode::CONFLICT,
		);
	}

	/// `docs/talebox_plan.md` §Write plane: *"serve reads, refuse writes"*
	/// (`Err(Fenced)`) — so a pen move must never cost the
	/// gallery a page it could still draw.
	///
	/// The POST read is the one that matters, and the reason
	/// [`reads_as_posts`] exists: it was inside the blanket
	/// `fence_writes` and answered 409 on a fenced box, which is this
	/// promise broken by the one thing that can't tell a read from a write
	/// — the method.
	#[tokio::test]
	async fn a_fenced_node_still_serves_every_read() {
		for (method, uri, body) in [
			("GET", "/kurji/machines", ""),
			("GET", "/kurji/facts/mine", ""),
			("GET", "/kurji/ingest/runs", ""),
			("GET", "/kurji/views", ""),
			("POST", "/kurji/refs", r#"{"ids":[]}"#),
		] {
			assert_ne!(
				status_of(fenced(), method, uri, body).await,
				StatusCode::CONFLICT,
				"{method} {uri} is a read; refusing it turns a pen move into an \
				 outage"
			);
		}
	}

	/// The view doors' gate is the router's ([`views::login_required`],
	/// mounted once in [`view_routes`]): a logged-out ask is refused with
	/// the one sentence, before any handler runs — in both spellings.
	#[tokio::test]
	async fn a_logged_out_view_ask_is_refused_at_the_router() {
		for uri in [
			"/views",
			"/views/babab_babab",
			"/views/babab_babab/edge",
			"/facts/mine",
			"/facts/places",
			"/ingest/runs",
		] {
			for uri in [uri.to_string(), format!("/kurji{uri}")] {
				let res = app(Fence::solo("north", "north/media"))
					.oneshot(req("GET", &uri, ""))
					.await
					.unwrap();
				assert_eq!(
					res.status(),
					StatusCode::UNAUTHORIZED,
					"{uri} is a view door; the gate is the router's"
				);
			}
		}

		// …and it is the same refusal sentence the doors always gave
		let res = app(Fence::solo("north", "north/media"))
			.oneshot(req("GET", "/kurji/views", ""))
			.await
			.unwrap();
		let refused = axum::body::to_bytes(res.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_eq!(
			std::str::from_utf8(&refused).unwrap(),
			"You need to be logged in to see your views."
		);
	}

	/// Every door, in both spellings, through the stack that serves them:
	/// nginx and the front door strip `/kurji/`, a direct dev port doesn't.
	///
	/// Building the router at all is half the value — a route that collides
	/// with another panics at insert time, on a real box, at boot. Driving
	/// it is the other half: a door mounted under one spelling only builds
	/// perfectly well.
	#[tokio::test]
	async fn every_door_answers_in_both_spellings() {
		for (method, uri, body) in [
			("GET", "/tree/babab_babab/list", ""),
			("GET", "/views", ""),
			("GET", "/facts/mine", ""),
			("GET", "/facts/places", ""),
			("GET", "/ingest/runs", ""),
			("GET", "/breakdown", ""),
			("POST", "/refs", r#"{"ids":[]}"#),
			("POST", "/ingest/have", r#"{"hashes":[]}"#),
			("POST", "/ingest/shown", ""),
			("GET", "/tree/babab_babab", ""),
			("GET", "/tree/babab_babab/versions", ""),
			("POST", "/tree/restore", r#"{"id":"babab_babab"}"#),
			("GET", "/blob/00", ""),
			// The household reader over the library's store
			// (`docs/kurji.md`) — the librarian-only doors above it
			// retired with the listener
			("GET", "/about?b3=00", ""),
			// …and the library's **read doors** (`docs/kurji.md`): one line
			// per door, so a forgotten mount is a failing
			// test rather than a 404 the first client finds. The four
			// POSTs among them are reads, mounted outside the fence
			// (`reads_as_posts`); the two `told` doors really write.
			("GET", "/search?q=lake", ""),
			("GET", "/told", ""),
			("POST", "/told", r#"{"b3s":[],"text":"the lake"}"#),
			("DELETE", "/told/nope", ""),
			("GET", "/vocabulary", ""),
			("GET", "/devices", ""),
			("GET", "/marks", ""),
			("GET", "/anchors", ""),
			("POST", "/resolve", r#"{"filters":[]}"#),
			("POST", "/members", r#"{"filters":[]}"#),
			("POST", "/guesses", r#"{"b3s":[]}"#),
			("POST", "/colours", r#"{"ids":[],"places":[],"words":[]}"#),
		] {
			for uri in [uri.to_string(), format!("/kurji{uri}")] {
				let got =
					status_of(Fence::solo("north", "north/media"), method, &uri, body).await;
				assert_ne!(got, StatusCode::NOT_FOUND, "{method} {uri} isn't mounted");
				// …and mounted for *this* method: a path that matched a
				// route taking another method would answer 405 and pass the
				// check above.
				assert_ne!(
					got,
					StatusCode::METHOD_NOT_ALLOWED,
					"{method} {uri} matched a route that doesn't take it"
				);
			}
		}
		// The upload door is the one that isn't `{prefix}{path}`: axum keeps
		// `/kurji` and `/kurji/` apart, and the callers post to the first.
		for uri in ["/", "/kurji"] {
			assert_ne!(
				status_of(Fence::solo("north", "north/media"), "POST", uri, "").await,
				StatusCode::NOT_FOUND,
				"POST {uri} isn't mounted"
			);
		}
	}
}
