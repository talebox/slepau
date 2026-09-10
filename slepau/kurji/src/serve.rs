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
	error_handling::HandleErrorLayer,
	extract::DefaultBodyLimit,
	handler::Handler,
	middleware::from_fn,
	routing::{get, post},
};
use common::{
	Cache,
	conf::Conf,
	fenced::fence_writes,
	init::backup::spine_backup_service,
	node::Slepau,
	socket::{ResourceMessage, SocketOpts},
	utils::LockRecover,
};
use hyper::StatusCode;
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tower_http::timeout::TimeoutLayer;

use crate::{attic, canon, db, ends, ingest, librarian, socket, timeline, views};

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

/// kurji's slice of the environment: `KURJI_DB_PATH`, else `DB_PATH`, …
///
/// `MEDIA_FOLDER` and [`crate::CACHE_FOLDER`] resolve the same way, in
/// this crate: kurji is their only reader, so they were never a collision
/// — but they are per-service names all the same.
pub fn conf() -> &'static Conf { Conf::of(SERVICE) }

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

	let cache = Arc::new(RwLock::new(Cache::init(conf)));
	// The spine (docs/anchor.md M0b): redb is the truth once it exists; a
	// savefile (or pool head, or legacy backup) imports into it exactly once
	let db = db::spine::boot(conf);
	let db = Arc::new(RwLock::new(db));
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
			tokio::task::spawn_blocking(move || {
				// The DB is the truth about what exists — no folder scan at
				// boot (`load_existing` demoted to a repair tool). What's
				// left is cheap at any scale: crashed uploads' leftovers,
				// the one-time move of pre-fanout originals into the blob
				// store, cache and blob orphans. Anything written from here
				// on is live work — the doors are open — and the sweeps
				// leave it.
				let since = SystemTime::now();
				db::def::clean_parts(since);
				db::def::migrate_legacy(&scan_db);
				// The date ladder's backfill: records already carrying the
				// facts (a stored probe date, a dated name) get their `taken`
				// without re-reading a byte; the rest wait for the probe sweep
				db::taken::backfill(&scan_db);
				// The counted bridge's migration (`docs/kurji.md`'s
				// write-semantics table, seam 3): a hand promotion from
				// before the fence existed folds into "added by hand" now,
				// additively and idempotently, so an old box's view-based
				// renderers agree with its gallery from this boot on
				scan_db.wlock().migrate_hand_promotions();
				// The rolling window's migration (`docs/kurji.md`, item 1):
				// a "recent arrivals" starter frozen at `now - 30 days` on
				// the day it was minted starts rolling. Starters only — a
				// person's own absolute range is their question
				scan_db.wlock().migrate_rolling_starters();
				// D8's reconcile: names under `tree/` for bytes no record
				// holds and the store doesn't have — what a delete that
				// crashed between its commit and the door's unfiling left
				// behind, before `DB::del` absorbed that step. One pass,
				// journaled like any other unfiling.
				let unfiled = scan_db.wlock().reconcile_tree();
				if unfiled > 0 {
					scan_db.wlock().flush_tree("");
				}
				db::def::cache_sweep(&scan_db.rlock(), since);
				// The blob store's half (MEDIA-4): blobs no record holds are
				// counted, and collected past the history window
				db::def::orphan_sweep(&scan_db.rlock(), since);
				// The other direction (the plan's D2): blobs the records hold
				// that the store has lost. The records stay — a re-upload
				// heals them, and the pass names each one so a person can
				// tell whether the bytes are gone or just moved.
				db::blobs::verify(scan_db.rlock().hashes());
				// The op-log keeps its window (MEDIA_HISTORY_WINDOW_SECS)
				scan_db.rlock().trim_oplog();
			})
			.await
			.ok();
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

	let short_timeout = || {
		TimeoutLayer::with_status_code(StatusCode::REQUEST_TIMEOUT, Duration::from_secs(30))
	};

	// Build router
	let app = Router::new()
		.route(
			"/stream",
			// Members, and the librarian listening for pings — see
			// `librarian::stream_auth` for why it isn't `auth_required`
			get(socket::websocket_handler)
				.layer::<_, std::convert::Infallible>(from_fn(librarian::stream_auth))
				.layer(short_timeout()),
		)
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
		// Every route, unlike chunk's: kurji has no read that arrives as an
		// unsafe method, so "unsafe method = write" is exactly right here and
		// a per-route mount would only be four places to forget one.
		//
		// HTTP only, and deliberately. kurji's socket dispatch writes
		// nothing — but `views/all/paged` carries its query in `value`, and
		// `Fence::check_socket` reads a `value` as a write, so guarding the
		// socket too would refuse a *read* on a fenced node. Reads are always
		// served; see `common::fenced`.
		.layer(from_fn(fence_writes))
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		.layer(
			tower::ServiceBuilder::new()
				.layer(HandleErrorLayer::new(|_| async {
					StatusCode::SERVICE_UNAVAILABLE
				}))
				.concurrency_limit(100)
				.layer(Extension(shutdown_rx.clone()))
				.layer(Extension(resource_tx.clone()))
				.layer(Extension(task_tx.clone()))
				.layer(Extension(hits.clone()))
				.layer(Extension(db.clone()))
				.layer(Extension(common::node::fence(conf))),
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
	let backup = tokio::spawn(spine_backup_service(
		conf,
		cache.clone(),
		spine,
		shutdown_rx.clone(),
	));

	Slepau::bind(
		conf,
		app,
		vec![conversion_service, maintenance_handle, backup, hit_flusher],
		Box::new(move || {
			// No savefile on the way out (M0b): every accepted write is
			// already committed to the spine — one durable barrier makes
			// the batch lane's tail crash-proof too. The seal loop cuts
			// its free checkpoint and seals last. The hit log drains first,
			// so the LRU signal the flusher was holding rides that barrier
			// instead of being lost.
			db.rlock().flush_hits();
			db.rlock().persist_barrier();
			cache.rlock().save(conf);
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

/// Every door but `/stream`, `/stats` and `/claims/{service}`, once per
/// spelling: nginx and the front door strip `/kurji/`, a direct dev port
/// doesn't. lanli's shape, for lanli's reason.
fn user_routes(prefix: &str) -> Router {
	// Media routes get a generous timeout: uploads can be big and slow,
	// and version-specific GETs wait on conversions (video can take minutes)
	let media_timeout = || {
		TimeoutLayer::with_status_code(StatusCode::REQUEST_TIMEOUT, Duration::from_secs(600))
	};
	let short_timeout = || {
		TimeoutLayer::with_status_code(StatusCode::REQUEST_TIMEOUT, Duration::from_secs(30))
	};

	// The librarian's hand (`librarian::for_user`): on the tree's write
	// doors and the record patch — those and nothing else — a request
	// naming who it's for (`X-For`) runs as that member. A per-handler
	// layer, so the GET and DELETE sharing a route never see it.
	let hand = || from_fn(librarian::for_user);

	// The upload door. `/` unprefixed, and the bare prefix otherwise: axum
	// keeps `/kurji` and `/kurji/` apart, and the callers post to the first.
	let root = if prefix.is_empty() { "/" } else { prefix };

	Router::new()
		.route(
			&format!("{prefix}/{{id}}"),
			get(ends::media_get)
				.patch(ends::media_patch.layer(hand()))
				.delete(ends::media_delete)
				.layer(media_timeout()),
		)
		.route(root, post(ends::media_post).layer(media_timeout()))
		// The backlinks read: what still points at a record
		.route(
			&format!("{prefix}/{{id}}/refs"),
			get(ends::media_refs).layer(short_timeout()),
		)
		// Where a record's bytes sit in your machines' trees — the
		// lightbox's provenance line. Owner-scoped inside, like the refs read.
		.route(
			&format!("{prefix}/{{id}}/spots"),
			get(attic::spots).layer(short_timeout()),
		)
		// …and batched: `{ids: […]}` → `{id: [claims]}`, owned ids only
		.route(
			&format!("{prefix}/refs"),
			post(ends::media_refs_batch).layer(short_timeout()),
		)
		// The timeline: the caller's media by capture date (the date
		// ladder), plus its undated shelf — see `crate::timeline`
		.route(
			&format!("{prefix}/timeline"),
			get(timeline::timeline).layer(short_timeout()),
		)
		// The caretaker's numbers: household bytes by place, person and
		// machine. Admin-gated inside.
		.route(
			&format!("{prefix}/breakdown"),
			get(ends::breakdown).layer(short_timeout()),
		)
		// The view doors (`docs/kurji.md`'s seam 2): list/one/create/edit/
		// delete over membership + layout — read-only resolution against
		// the asker's own corpus, logged-in like the timeline.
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
		// Live counts, one door (`docs/kurji.md`, item 6): every candidate
		// filter's count given the rest of the question, in one pass. Reads
		// only — the builder used to PATCH a real view once per chip.
		.route(
			&format!("{prefix}/views/counts"),
			post(views::views_counts).layer(short_timeout()),
		)
		// The snapshot doors (`docs/room.md` §2): the asker's own facts and
		// places, paged by id — ordinary logins, like the views; the
		// librarian's whole-box `/facts` below keeps its own gate.
		.route(
			&format!("{prefix}/facts/mine"),
			get(views::facts_mine).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/facts/places"),
			get(views::facts_places).layer(short_timeout()),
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
		// The tree/ write doors (docs/anchor.md M3): the canonical,
		// human-owned root, organized by hand from a mount. Logged-in,
		// short — every op is one or two B-tree rows.
		.route(
			&format!("{prefix}/tree/mkdir"),
			post(canon::mkdir.layer(hand())).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/tree/mv"),
			post(canon::mv.layer(hand())).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/tree/rm"),
			post(canon::rm.layer(hand())).layer(short_timeout()),
		)
		.route(
			&format!("{prefix}/tree/link"),
			post(canon::link.layer(hand())).layer(short_timeout()),
		)
		// The history window, cashed in (docs/anchor.md M5): invert op-log
		// rows — what makes accepting a librarian proposal safe. Logged-in,
		// and gated inside on the row's own actor.
		.route(
			&format!("{prefix}/tree/undo"),
			post(canon::undo.layer(hand())).layer(short_timeout()),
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
		// The librarian's facts feed (docs/lanli.md, ask #1): every record's
		// meta, by hash — gated inside on `lanli:read`, never a plain login
		.route(
			&format!("{prefix}/facts"),
			get(librarian::facts).layer(short_timeout()),
		)
		// The librarian's byte lease (docs/lanli.md, tier 3): same gate as
		// the facts feed, size-capped by the caller — the user-facing
		// /blob stays owners-only. Big like a download can be.
		.route(
			&format!("{prefix}/librarian/blob/{{hash}}"),
			get(librarian::blob_lease).layer(media_timeout()),
		)
		// …and its look: a jpeg rendition the model can read, built on
		// demand through the planner like the attic's thumbs. Generous like
		// media_get's — a cold ask may wait behind a burst.
		// …and its listen: the first minute as a WAV a transcriber takes,
		// rendered on the first ask
		.route(
			&format!("{prefix}/librarian/hear/{{hash}}"),
			get(librarian::hear_lease).layer(media_timeout()),
		)
		.route(
			&format!("{prefix}/librarian/thumb/{{hash}}"),
			get(librarian::thumb_lease).layer(media_timeout()),
		)
}
/// The socket options kurji's `/stream` runs with — plain text, and this
/// service's own durability.
pub fn socket_opts(user: &auth::UserClaims) -> SocketOpts {
	SocketOpts {
		conf: Some(conf()),
		valid: Some(auth::revoke::still_valid(user)),
		..Default::default()
	}
}

#[cfg(test)]
mod test {
	use super::*;

	/// The router builds, in both spellings. Cheap, and it is the only
	/// place a route that collides with another (`views/counts` against
	/// `views/{id}`, say) would ever be caught — the collision is a panic
	/// at insert time, at boot, on a real box.
	#[test]
	fn every_door_mounts_in_both_spellings() {
		let _ = user_routes("");
		let _ = user_routes("/kurji");
	}
}
