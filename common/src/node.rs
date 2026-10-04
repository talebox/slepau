//! One slepau, wired but not yet running.
//!
//! Every service used to spell its own `main` out: greet, load keys, build
//! a router, spawn background tasks, bind [`Conf::socket`], serve with a
//! graceful shutdown, wait for a signal, join, save. Six copies of the
//! same twenty lines, which was fine while a process was a service.
//!
//! The `talebox` bin runs several services in one process, so that tail
//! had to become a function. It is this one. A service's `main.rs` is now
//! a shim over [`solo`], and `talebox` calls the same [`Slepau::run`] once
//! per carried service — there is exactly one copy of the wiring, and the
//! dev loop's binaries and the release artifact cannot drift apart.
//!
//! ## Shutdown
//!
//! [`solo`] owns the signal handler for one service; `talebox` owns one
//! for all of them and fans it out over the same `watch` channel. Either
//! way each service does the same three things, in this order:
//!
//! 1. the listener stops accepting and in-flight requests finish
//!    (axum's `with_graceful_shutdown`);
//! 1. its background tasks are joined — which is where
//!    [`crate::init::backup::spine_backup_service`] cuts its free checkpoint
//!    and takes its **final seal**, so it covers every write the server just
//!    accepted;
//! 1. [`Slepau::finish`] runs: whatever the service itself has left to land
//!    (kurji's hit counters), and nothing about the DB — every accepted write
//!    was already committed durably.
//!
//! ## The node around it
//!
//! A service also has to reach *out* of itself: onto the node's wire, so a
//! save here re-requests a view over there, and at the node's placement
//! doc, so a write it no longer owns is refused. Both hang off [`Plane`],
//! which the one binary installs before it builds anything and which is
//! simply absent in every dev binary.

use std::{
	collections::{BTreeMap, BTreeSet, HashSet},
	future::{Future, IntoFuture},
	sync::{Arc, OnceLock, RwLock},
	time::Instant,
};

use axum::{Json, Router, routing::get};
use client::{
	demote::CanonSnapshot,
	journal::{Entry, Journal},
	union::{Held, Took},
};
use env_logger::Env;
use log::{debug, error, info};
use tokio::{
	net::TcpListener,
	sync::{broadcast, watch},
	task::JoinHandle,
};

use crate::{
	conf::Conf,
	federation::{Doc, Fed},
	fenced::Fence,
	socket::{ResourceMessage, ResourceSender},
	spine::{Fact, Fold, Schema, Spine, admit_fact, cargo_json},
	stage::{Reach, Stage},
	utils::LockRecover,
	wire::{Ping, WireHandle},
};

/// Run at shutdown, after every task has stopped: whatever the service
/// itself still has to land. Boxed because each service has its own.
pub type Finish = Box<dyn FnOnce() + Send>;

/// `GET /health` — "this service is answering", and nothing else.
///
/// Grafted on in [`Slepau::bind`] so every slepau has it by construction,
/// and **merged rather than layered**: the service's own router already
/// carries its rate limiter, its authenticator and its timeouts, and a
/// liveness probe must sit outside all three. Outside the limiter
/// especially — auth allows 2 requests a second per IP, and a chrome that
/// spends that budget asking whether auth is up has made the answer no.
///
/// Deliberately says nothing a stranger could use: the service's name, and
/// that it is up. No version, no build, no counts. That is also why
/// `access-control-allow-origin: *` is safe here and nowhere else — and it
/// is needed, because in the subdomain shape the chrome asking is on
/// `talebox.…` and the box answering is on `auth.talebox.…`.
///
/// The point of the endpoint is the *absence* of an answer. A 502 from the
/// proxy, a refused connection or a timeout are all "that gear is stopped";
/// only a 200 from this route turns it.
fn health_route(conf: &'static Conf) -> Router {
	Router::new().route(
		"/health",
		get(move || async move {
			(
				[
					("access-control-allow-origin", "*"),
					("cache-control", "no-store"),
				],
				Json(serde_json::json!({ "service": conf.service, "up": true })),
			)
		}),
	)
}

/// A service with its port already bound and its tasks already spawned.
///
/// Binding in [`Slepau::bind`] rather than in [`Slepau::run`] is what lets
/// `talebox` fail on a port collision *before* any service starts serving.
pub struct Slepau {
	pub conf: &'static Conf,
	/// When the attempt to bring this lane up was made. Its `<name>_exit` row
	/// reports the difference as the seconds the lane was up, which is what
	/// tells one restart in a loop from ten.
	since: Instant,
	/// This service's resource fanout — the channel its sockets broadcast
	/// on — once [`Slepau::with_resource`] has been told about it. `None`
	/// for a service that has no socket layer, and for one that hasn't been
	/// joined to the ping plane.
	resource: Option<ResourceSender>,
	listener: TcpListener,
	router: Router,
	tasks: Vec<JoinHandle<()>>,
	finish: Finish,
}

impl Slepau {
	/// Binds [`Conf::socket`]. Panics on a taken port, as every service's
	/// `main` always has.
	pub async fn bind(
		conf: &'static Conf,
		router: Router,
		tasks: Vec<JoinHandle<()>>,
		finish: Finish,
	) -> Self {
		// The attempt, **committed before the port is bound**: the next thing
		// this call does is bind, which panics on a taken one, and a panic
		// unwinds past the writer task and its transaction. The fact it
		// returns is about the *previous* life of this lane — read here,
		// before this attempt's own row exists, so it can never be mistaken
		// for it (`common::vreji::previous_life`).
		let since = Instant::now();
		let previous = crate::vreji::log_boot_try(conf.service, conf.socket.port());
		let listener = TcpListener::bind(conf.socket).await.unwrap_or_else(|err| {
			panic!("{} couldn't bind {}: {err}", conf.service, conf.socket)
		});
		info!("[{}] Listening on '{}'.", conf.service, conf.socket);
		// The restart mark, here because this is the one place every service
		// starts — the dev binaries and the one binary alike — and because a
		// bound port is the first moment there is anything to record. A
		// crash-loop is a row of these; without them a box that has restarted
		// nine times overnight looks exactly like one that hasn't. The third
		// column is what the life before this one left behind.
		crate::vreji::log_boot(conf.service, conf.socket.port(), previous);
		// A boot also looks at the log folder's own dead weight: the `tx.*`
		// files a writer reserved and never filled. Reaped and counted here
		// (`vreji_abandoned`), rather than left for the upkeep's first
		// compaction two hours away.
		crate::sonnerie::report_abandoned_transactions();
		let router = router.merge(health_route(conf));
		info!("[{}] Public url is on '{}'.", conf.service, conf.url);
		Self {
			conf,
			since,
			resource: None,
			listener,
			router,
			tasks,
			finish,
		}
	}

	/// The lane's `<name>_exit` row: it reached its teardown.
	///
	/// [`Slepau::run`] writes it when the lane has finished — after the
	/// listener drained, the tasks joined (and their final seal taken) and
	/// the finish hook run — so the row's existence is the statement "this
	/// life said goodbye". The one binary writes it as well, for a lane it
	/// bound and then refused to *serve* because another lane never came up:
	/// a boot that dies of a missing lane must not leave every lane it did
	/// bind looking like a crash (`serve::run`).
	pub fn goodbye(&self) {
		crate::vreji::log_exit(
			self.conf.service,
			self.conf.socket.port(),
			self.since.elapsed().as_secs(),
		);
	}

	/// Joins this service's resource fanout to the node's ping plane.
	///
	/// One line in a service's `build`, beside the `Extension` that hands
	/// the same channel to its sockets — and a no-op with no [`Plane`]
	/// installed, which is every dev binary: no task, no extra receiver on
	/// the channel, nothing registered. That is the "federation of zero is
	/// chapter 2" property, and it is the absence of an install rather than
	/// a flag anyone has to remember.
	///
	/// `shutdown` is the very receiver `build` was handed: the fanout task
	/// goes into this service's task list, so [`Slepau::run`] waits for it
	/// like any other.
	pub fn with_resource(
		mut self,
		tx: ResourceSender,
		shutdown: watch::Receiver<()>,
	) -> Self {
		if let Some(plane) = Plane::current() {
			self
				.tasks
				.push(plane.join(self.conf.service, tx.clone(), shutdown));
		}
		self.resource = Some(tx);
		self
	}

	/// This service's resource fanout, for whoever carries it — the one
	/// thing `talebox` could not reach before [`Plane`] existed.
	pub fn resource(&self) -> Option<&ResourceSender> { self.resource.as_ref() }

	/// Serves until `shutdown_rx` fires, then joins, then finishes. See
	/// the module docs for the order of the teardown.
	pub async fn run(self, mut shutdown_rx: watch::Receiver<()>) {
		let since = self.since;
		let Self {
			conf,
			resource: _,
			since: _,
			listener,
			router,
			tasks,
			finish,
		} = self;
		let service = conf.service;
		let server = axum::serve(
			listener,
			router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
		)
		.with_graceful_shutdown(async move {
			if let Err(err) = shutdown_rx.changed().await {
				error!("[{service}] Error receiving shutdown {err:?}");
			} else {
				info!("[{service}] Http server shutting down gracefully");
			}
		});

		if let Err(err) = server.into_future().await {
			error!("[{service}] Server stopped: {err}");
		}
		info!("[{service}] Waiting for everyone to shutdown.");
		for task in tasks {
			if let Err(err) = task.await {
				error!("[{service}] A task went down: {err}");
			}
		}
		info!("[{service}] Everyone's shut down!");
		finish();
		// The lane's own goodbye, and the last record this process writes:
		// committed ([`crate::vreji::log_exit`]), because the very next thing
		// after this is an exit — or the `exec` of an update, which flushes
		// nothing. A lane that never gets here leaves the next boot's third
		// column saying so.
		crate::vreji::log_exit(conf.service, conf.socket.port(), since.elapsed().as_secs());
	}
}

/// One service, alone in its process — what every `run_*` script starts.
///
/// Sets up logging, prints the greeting, builds the service, serves it,
/// and shuts it down on SIGINT/SIGTERM.
pub async fn solo<F, Fut>(greeting: &str, build: F)
where
	F: FnOnce(watch::Receiver<()>) -> Fut,
	Fut: Future<Output = Slepau>,
{
	// Before anything allocates in earnest (docs/ram.md, Lane A).
	crate::alloc::tune();
	let env = Env::default()
		.filter_or("LOG_LEVEL", "info")
		.write_style_or("LOG_STYLE", "auto");
	env_logger::init_from_env(env);
	crate::utils::log_env();
	print!("{greeting}");

	let (shutdown_tx, shutdown_rx) = watch::channel(());
	// Registered before `build` binds the listener: a signal between "the
	// door answers" and "the select below runs" must shut down, not kill —
	// see `terminate_signal`.
	let terminate = crate::utils::terminate_signal();
	let slepau = build(shutdown_rx.clone()).await;
	let run = tokio::spawn(slepau.run(shutdown_rx));

	terminate.await;
	info!("Telling everyone to shutdown.");
	shutdown_tx.send(()).ok();
	run.await.ok();
}

// ── the join between the two planes ────────────────────────────────────

/// **Where a carried service meets the node carrying it.**
///
/// Two fanouts run side by side in the one binary and used not to know
/// about each other. Services broadcast on a [`ResourceSender`] — one per
/// service, the channel a websocket re-requests views off. The wire
/// broadcasts on a [`WireHandle`] — one per *node*, the connection to the
/// peers. With no join between them a chunk saved at north did not
/// re-request a view at south, because the wire's end of the ping plane
/// was a channel with nothing on it.
///
/// ```text
///  a carried service         the Plane            the peers
///  ─────────────────        ─────────          ─────────
///  tx_resource  ─join()─►  fanout          ────────►  Ping
///  tx_resource  ◄────────  deliver_ping    ◄────────  Ping
///  fence()      ◄────────  the doc in force ◄────────  Doc
/// ```
///
/// ## Installed by the one binary, absent everywhere else
///
/// [`Plane::install`] is called once by `talebox`, before it builds a
/// single service. No other process calls it — not one `run_*` dev binary
/// — so [`Plane::current`] stays `None` and nothing here runs: no task, no
/// second receiver on anyone's channel, and a [`Fence`] with no doc behind
/// it. A federation of zero is chapter 2 byte for byte, and it is that way
/// because nothing was installed, not because a flag says so.
///
/// ## One wire handle, or the loop guard never fires
///
/// [`WireHandle::deliver_ping`] and [`WireHandle::broadcast_ping_from`]
/// have to be the same handle: delivery remembers the local id it minted,
/// and the fanout task forgets it again when that broadcast comes back
/// around. Two handles and two nodes trade one ping until one of them
/// falls over. So the wire lives here, once, rather than in a field each
/// service builds for itself — which is also why [`Plane::deliver_ping`]
/// exists at all instead of callers pairing a handle with a channel and
/// hoping they picked the matching pair.
pub struct Plane {
	wire: WireHandle,
	/// The federation state this node's fences read. `None` is a box that
	/// carries services but never joined a federation.
	fed: Option<Arc<Fed>>,
	/// This box's shared-stage posture, built once at install and handed to
	/// every fence [`Plane::fence`] makes.
	///
	/// Once, not per fence, for two reasons: [`Stage::from_env`] shouts a
	/// warning when the switch is on and a box that is a stage should say so
	/// once rather than once per carried service; and the reachability behind
	/// it is the node's one wire, so building it per service would invite two
	/// answers to "is the owner up".
	stage: Stage,
	/// Every carried service's fanout, by [`Conf::service`].
	resources: RwLock<BTreeMap<&'static str, ResourceSender>>,
	/// Every carried service's stage journal, by [`Conf::service`] — empty
	/// on every box that is not a stage.
	///
	/// Here rather than in the service that opened it because the thing that
	/// learns a missing owner has come back is the node's wire, and the wire
	/// cannot name `chunk`'s types any more than `chunk` can name the wire's.
	/// Same reason [`Plane::live_peers`] is a slot rather than a channel.
	stages: RwLock<BTreeMap<&'static str, Arc<std::sync::Mutex<Journal>>>>,
	/// Every carried service's [`Intake`], by [`Conf::service`] — what turns
	/// an entry that arrived off a carrier into a write.
	///
	/// The mirror image of `stages`, and here for the mirror-image reason:
	/// the thing that *receives* a union is the node's HTTP door, and the
	/// door cannot name `chunk`'s DB any more than `chunk` can name the
	/// door's router.
	intakes: RwLock<BTreeMap<&'static str, Arc<dyn Intake>>>,
	/// Where a register off a pocket goes — the same accepts the wire
	/// runs, installed by the binary that owns them (`talebox::fed::Node`).
	/// Empty on a box with no wire, where a carried doc or head has no
	/// accept to take and is politely ignored.
	gossip: RwLock<Option<Arc<dyn crate::gossip::Gossip>>>,
	/// What answers a mint-request — registered by auth, asked by
	/// [`crate::gossip::exchange`]. Empty everywhere auth isn't carried.
	minter: RwLock<Option<Arc<dyn crate::gossip::Minter>>>,
	/// Peers whose beacon is current, last time the transport looked.
	///
	/// `None` until something publishes one, and the distinction matters: a
	/// box that has never been told is not a box every peer is dead on.
	/// [`Plane::live_peers`]'s one reader — auth's flip ceremony — treats
	/// `None` as "no liveness to go on" and falls back to the weaker test it
	/// had before, rather than refusing every flip on a box whose wire
	/// nobody drains.
	live: RwLock<Option<Arc<BTreeSet<String>>>>,
}

/// **What a carried service does with an entry that arrived off a carrier
/// instead of off its own socket.**
///
/// The owner's end of [`client::union`]. Two questions, because the verb
/// asks two: *do you already have this op* (the offer), and *take this one*
/// (the cargo). Both are the service's to answer — the dedupe ring and the
/// base-version rules live in the slepau that owns the pen, and a node that
/// re-implemented either would be a second opinion about whether a write
/// applied.
///
/// [`Intake::readable`] is the same seam turned around: what this box may
/// *hand out*, rather than what it will take in. Same reason it is here —
/// who may read `chunks/<id>/value` is chunk's arithmetic, and a second
/// opinion about it is a privacy leak rather than a sync glitch.
///
/// **Nothing here is a new door.** [`Intake::take`] is the same function a
/// journaled write goes through when it arrives on a socket, with the same
/// five rules, the same op-id dedupe and the same `auth::device::attribute`
/// in front of it. What changes is only who carried it: `from` is the
/// doc-enrolled node that handed it over, and it is there for the log line
/// and for the day an unknown device stops being a shrug — see
/// `docs/talebox_implementation.md`, "What this spends".
pub trait Intake: Send + Sync {
	/// Has this box already applied this op for this user? The pen's own
	/// dedupe question, asked once per offered entry.
	fn seen(&self, user: &str, op: &str) -> bool;

	/// Apply one relayed entry **as its author's write**, and say what
	/// happened. `Err` is a refusal: the carrier keeps the entry.
	///
	/// The refusal carries a [`Kind`](crate::error::Kind) as well as the
	/// sentence, because the two halves of "no" are different facts to a
	/// carrier. A [`Refused`](crate::error::Error::Refused) is about this
	/// box's state and could go the other way on the next round; an
	/// [`Invalid`](crate::error::Error::Invalid) — a resource this pen has
	/// no shape for — will refuse identically forever. **Nothing branches
	/// on that yet, on purpose**: the carrier still keeps every refused
	/// entry, because dropping somebody's note on the strength of one
	/// classification is the silent loss promise 2 refuses. The kind is
	/// here so the day that decision is made, it can be made on a fact
	/// rather than on a `contains("isn't a chunk's value")`.
	fn take(
		&self,
		from: &str,
		user: &str,
		entry: &Entry,
	) -> Result<Took, crate::error::Error>;

	/// **The same dedupe question, asked the other way round**: not "did this
	/// one land" but "which ones did", newest first.
	///
	/// What [`crate::init::backup`] puts on the next head
	/// (`pool::head::Applied`), so a journal on some other box learns what
	/// landed without the socket that queued it and without asking anybody —
	/// D3 in `docs/talebox_implementation.md`. Newest first because the head
	/// has room for a window and not for a ledger, so what falls off the end
	/// has to be the oldest news.
	///
	/// A service with no pen, or none of this bookkeeping, says nothing and
	/// its heads stay exactly the heads it always signed.
	fn applied(&self) -> Vec<Held> { Vec::new() }

	/// **One of this service's sealed snapshots, read as canon** — the
	/// versions a plan compares a queued write's `base` against, and the ops
	/// the pen that sealed it had already absorbed.
	///
	/// `snapshot` is the plaintext the seal lane sealed — this service's own
	/// envelope ([`crate::spine::seal`]), whose shape only the service knows.
	/// Which means turning it back into resource
	/// versions is **necessarily** the service's own arithmetic — for `chunk`
	/// a resource is `chunks/<id>/value` and its version is `fnv1a` of the raw
	/// value — and neither this crate nor `client` may learn that, the same
	/// way neither of them knows what [`Intake::take`]'s five rules are.
	///
	/// Extending this trait rather than adding a sibling one is deliberate:
	/// the seam is *per carried service*, [`Plane`] already has exactly one
	/// such registry, and a second one would be a second answer to "which
	/// slepau owns this dataset's format" — registered in a second place, and
	/// therefore forgettable in one of them. Three questions about one pen's
	/// format belong on one trait.
	///
	/// `None` is "I can't read that", and it is not a failure: the caller
	/// falls back to the empty [`CanonSnapshot`], which answers "I don't know"
	/// to everything and costs a pessimistic forecast rather than a wrong
	/// fast-forward.
	fn canon(&self, snapshot: &[u8]) -> Option<CanonSnapshot> {
		let _ = snapshot;
		None
	}

	/// **May `user` read `resource`?** — the *offering* end of the union
	/// verb, and the one question on this trait that is asked before any
	/// plaintext leaves this box.
	///
	/// Until step 5 the only thing that ever asked a stage for its entries
	/// was the doc-enrolled owner of the pen, coming to collect writes it
	/// was going to apply. From step 5 the asker can be a phone in somebody's
	/// pocket, and handing it a queue means handing it every camper's
	/// plaintext. So the Pi filtering what a phone may receive is an
	/// authorization decision, made here, per resource, per asker —
	/// `docs/talebox_implementation.md`, "What this spends": *carried
	/// plaintext follows read rights*.
	///
	/// **The answer must be the same function the service's own socket
	/// asks**, not a union-shaped copy of it. Two predicates for one question
	/// disagree eventually, and the write they disagree about is the one that
	/// got out — for `chunk` that is `DB::get_chunk(id, user)`, the very
	/// lookup a `views/*` request goes through.
	///
	/// **The default refuses.** A service that has never thought about read
	/// rights must not have its campers' writes handed to a pocket because
	/// nobody got round to implementing this — and today `chunk` is the only
	/// slepau with per-resource rights to check at all (kurji checks sharing
	/// inline per endpoint; auth, vreji and zarci are capability-gated). A
	/// permissive default would be a leak that compiles.
	///
	/// Refusing everything is not "nothing moves": the filter that asks this
	/// ([`client::journal::Journal::held_for`]) offers a camper their own
	/// entries unconditionally, so a service with no answer here still lets
	/// everyone carry their own writes home. It costs relay, never delivery.
	fn readable(&self, user: &str, resource: &str) -> bool {
		let _ = (user, resource);
		false
	}

	/// **The facts this box holds for the dataset, as union names.** The
	/// fold-lane answer to [`Intake::seen`]: on a dataset no record gives one
	/// writer, every member holds the whole log, and what it has is a spine's
	/// `held()` — not a journal's dedupe ring.
	///
	/// `None` is "I don't fold", and it is the default on purpose: a service
	/// that has not grown the facts face says so, and the beacon sweep skips
	/// it without a request. A service that has answers `Some`, empty or not —
	/// `Some(vec![])` is a real log with nothing in it yet, which is not the
	/// same fact as "I can't read this dataset".
	fn facts_held(&self) -> Option<Vec<Held>> { None }

	/// **The facts `want` names, as JSON `Fact<O>` values** — the fold lane's
	/// `Cargo` half, built the way `Spine::cargo` builds one. JSON because
	/// [`Intake::facts_held`] is generic over the fold and the node cannot
	/// name a slepau's op type; the service parses and verifies on the way
	/// back in, and the hop just carries the bytes.
	fn facts_cargo(&self, want: &[Held]) -> Option<Vec<serde_json::Value>> {
		let _ = want;
		None
	}

	/// **Parse, verify, adopt, fold, materialize** — the receiver's one call
	/// for a whole cargo. The count is how many facts were new; a cargo of
	/// nothing new is `Ok(0)`, not a refusal, because on this lane every
	/// re-delivery is a no-op by design.
	///
	/// A malformed or forged fact refuses the whole cargo — nothing lands,
	/// not even the good facts — and the refusal crosses as a sentence the
	/// carrier reads while it keeps holding every one of them.
	fn adopt_facts(
		&self,
		facts: &[serde_json::Value],
	) -> Result<usize, crate::error::Error> {
		let _ = facts;
		Err(crate::error::Error::refused(
			"This box doesn't fold that dataset.",
		))
	}
}

/// **The facts half of [`Intake`], spelled once for a spine-backed
/// service.**
///
/// lanli's and kurji's faces were the same function twice: the same offer
/// lookup, the same carriage, the same parse-verify-adopt-fold-materialize
/// loop, the same refusal of a box with no spine, and the same one ping
/// for a cargo that landed. What actually differs is a service's own
/// arithmetic — where its spine lives, how its DB takes the fold, what its
/// fanout is called, and what it is called in a sentence — so those are
/// the seam, and everything above it is here.
///
/// The seam is three calls and two names:
///
/// - [`FactsFace::spine`]: this box's log, or `None` on a box that folds
///   nothing.
/// - [`FactsFace::landed`]: adopt a parsed and admitted cargo into the DB,
///   under one guard across the transaction and the swap, and answer how
///   many facts were new.
/// - [`FactsFace::fanout`]: the channel a landed cargo pings, with
///   [`FactsFace::PING`] the word it carries.
/// - [`FactsFace::SERVICE`]: the name the one parse refusal says.
///
/// The four facts answers are named for the spine's own vocabulary
/// ([`FactsFace::has_fact`], [`FactsFace::held`], [`FactsFace::cargo`],
/// [`FactsFace::adopt`]) rather than for [`Intake`]'s spelling of them, so
/// a type may implement both traits without an ambiguous method call at a
/// use site. A crate keeps only its [`Intake::take`] sentence and forwards
/// the four:
///
/// ```ignore
/// impl Intake for Relay {
///     fn seen(&self, user: &str, op: &str) -> bool {
///         FactsFace::has_fact(self, user, op)
///     }
///     // ... held, cargo and adopt, the same way ...
/// }
/// ```
///
/// **Nothing about the wire changes with it.** The JSON shape, the
/// admission check and the ack contract are [`crate::spine`]'s, and this
/// is only the body the services were already running.
///
/// [`FactsFace::spine`] is asked once before [`FactsFace::landed`] takes
/// the DB, and the two cannot disagree: a DB's spine is attached at boot
/// and never leaves it, so the guard's own lookup would answer the same
/// thing.
pub trait FactsFace: Send + Sync {
	/// The schema whose log this face speaks for.
	type Schema: Fold;

	/// This box's spine, or `None` when it folds nothing — the one shape
	/// [`FactsFace::held`] answers `None` for.
	fn spine(&self) -> Option<Arc<Spine<Self::Schema>>>;

	/// **Adopt a parsed and admitted cargo**: fold it, materialize the
	/// rows, and swap in what the rows now say — one guard across the
	/// transaction and the swap, so a door write that slipped between them
	/// cannot be overwritten. Answers how many facts were new.
	fn landed(&self, facts: &[Fact<<Self::Schema as Schema>::Op>])
	-> Result<usize, String>;

	/// The fanout a landed cargo pings: the views that re-request off it
	/// see everything the transaction landed.
	fn fanout(&self) -> &ResourceSender;

	/// The service's own name, as the parse refusal says it.
	const SERVICE: &'static str;

	/// The word one landed cargo's ping carries.
	const PING: &'static str;

	/// The fold-lane answer to the union verb's offer question: does this
	/// log already hold `(user, op)`? The same lookup [`FactsFace::held`]
	/// answers in bulk.
	fn has_fact(&self, user: &str, op: &str) -> bool {
		self.spine().is_some_and(|spine| spine.has_fact(user, op))
	}

	/// The whole log, as union names. `None` is "this box has no spine and
	/// can't fold" — the only shape that gets one, so `Some(vec![])` stays
	/// what it means: a real log with nothing in it yet.
	fn held(&self) -> Option<Vec<Held>> { Some(self.spine()?.held()) }

	/// The facts `want` names, as JSON `Fact<O>` values — the carriage
	/// half. A fact that doesn't serialize drops the whole answer rather
	/// than riding half-formed: the caller keeps every one it already had
	/// and asks again next tick.
	fn cargo(&self, want: &[Held]) -> Option<Vec<serde_json::Value>> {
		cargo_json(self.spine()?.cargo(want))
	}

	/// **Parse, verify, adopt, fold, materialize** — the receiver's one call
	/// for a whole cargo, refused whole when anything in it is wrong.
	fn adopt(&self, facts: &[serde_json::Value]) -> Result<usize, crate::error::Error> {
		if facts.is_empty() {
			return Ok(0);
		}
		// Parse and verify the whole cargo before a single row is written: a
		// malformed or forged fact refuses the cargo, not just itself. The
		// record in force is asked once, for the whole cargo: enrollment is
		// the record's question, and only a record can answer it — a box with
		// no doc in force, or no plane at all, cannot say who may sign, and
		// guessing yes is the one answer that would take a stranger's fact.
		let doc = Plane::current().and_then(|plane| plane.doc());
		let mut cargo = Vec::with_capacity(facts.len());
		for value in facts {
			let fact: Fact<<Self::Schema as Schema>::Op> =
				serde_json::from_value(value.clone()).map_err(|err| {
					crate::error::Error::invalid(format!(
						"A fact for {}'s spine didn't parse: {err}",
						Self::SERVICE
					))
				})?;
			admit_fact(&fact, doc.as_deref())?;
			cargo.push(fact);
		}

		// The guard lives in [`FactsFace::landed`], around the transaction
		// and the state swap; the parse above needs none.
		if self.spine().is_none() {
			return Err(crate::error::Error::refused(
				"This box has no spine, so there is nowhere to fold those facts.",
			));
		}
		let landed = self.landed(&cargo).map_err(crate::error::Error::invalid)?;
		if landed == 0 {
			// A replay: nothing new to read back and nobody to tell.
			return Ok(0);
		}
		// One ping for the whole cargo: the views that re-request off it see
		// everything the transaction landed, and a replay returned above.
		let _ = self.fanout().send(ResourceMessage::from(Self::PING));
		Ok(landed)
	}
}

/// Where a peer's ping ended up. Three outcomes because two of them are
/// worth different log lines: one is a peer misbehaving, the other is this
/// node not carrying what the peer does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivered {
	/// On the named service's fanout, and going no further.
	Applied,
	/// It had already crossed a wire. A ping is terminal, so whoever sent
	/// this is fanning out when it shouldn't — log it, never pass it on.
	Forwarded,
	/// No carried service answers to [`Ping::service`]. Normal while a
	/// federation is mid-upgrade, or when the peer carries a slepau this box
	/// doesn't; dropping it is right either way, because the alternative is
	/// guessing whose clients to wake.
	Unknown,
}

static PLANE: OnceLock<Plane> = OnceLock::new();

impl Plane {
	pub fn new(wire: WireHandle, fed: Option<Arc<Fed>>) -> Self {
		Self {
			wire,
			fed,
			stage: Stage::from_env(),
			resources: Default::default(),
			stages: Default::default(),
			intakes: Default::default(),
			gossip: Default::default(),
			minter: Default::default(),
			live: Default::default(),
		}
	}

	/// **Hands the wire's knowledge of who is down to the stage.**
	///
	/// Without this a [`Stage`] answers [`crate::stage::Everyone`] — nothing
	/// is down, so it stages nothing and behaves as a plain fence. Safe, and
	/// also useless: the only thing in the process that knows a peer has gone
	/// quiet is the node's wire, and `talebox::fed::Node` is what implements
	/// [`Reach`] over it.
	///
	/// Called by `talebox::serve` on the plane it is about to install, before
	/// any service is built — a fence made from a plane that learned this
	/// afterwards would be a fence that still thinks everyone is up.
	pub fn reaching(mut self, reach: Arc<dyn Reach>) -> Self {
		self.stage = self.stage.with_reach(reach);
		self
	}

	/// Installs this process's plane, once, **before any service is built**
	/// — [`Slepau::with_resource`] reads it, so a service built first would
	/// silently join nothing.
	///
	/// A second install keeps the first and says so rather than replacing
	/// it: the echo suppression is per-[`WireHandle`], so swapping the
	/// handle out from under the services already joined to it is exactly
	/// the loop this plane is built to prevent.
	pub fn install(plane: Plane) -> &'static Plane {
		let mut mine = false;
		let current = PLANE.get_or_init(|| {
			mine = true;
			plane
		});
		if !mine {
			error!(
				"A second node plane was installed; keeping the first. Services \
				already joined hold the first one's wire, and a ping the two \
				handles don't share is a ping that loops."
			);
		}
		current
	}

	/// This process's plane, or `None` on a box that carries one service and
	/// no federation.
	pub fn current() -> Option<&'static Plane> { PLANE.get() }

	/// The node's one wire handle.
	pub fn wire(&self) -> &WireHandle { &self.wire }

	pub fn fed(&self) -> Option<&Arc<Fed>> { self.fed.as_ref() }

	/// **The record in force**, or `None` on a box that is in no
	/// federation *or* has joined one and not been handed a doc yet.
	///
	/// Both of those are one answer on purpose. A caller reaching through
	/// [`Plane::fed`] has two `Option`s to get right and only ever wants the
	/// conjunction — and the seal path is one of the callers, where forgetting
	/// the second half would mean ranking a snapshot over a doc that hasn't
	/// arrived instead of over this box alone.
	pub fn doc(&self) -> Option<Arc<Doc>> { self.fed.as_ref().and_then(|fed| fed.doc()) }

	/// A fence for the dataset `conf`'s service writes, carrying this box's
	/// shared-stage posture.
	///
	/// Cheap and clonable, and it caches no decision: see
	/// [`crate::fenced`]. The stage rides on the fence rather than beside it
	/// because it is an amendment to the same answer, off the same doc and
	/// the same node name — two objects would be two places to ask.
	///
	/// [`Fence::solo`] gets none of it, and needs none: no doc means nothing
	/// is ever fenced, so there is no refusal for a stage to soften.
	pub fn fence(&self, conf: &Conf) -> Fence {
		match &self.fed {
			Some(fed) => {
				Fence::of(fed.clone(), conf.pool_dataset).with_stage(self.stage.clone())
			},
			None => Fence::solo("", conf.pool_dataset),
		}
	}

	/// This box's shared-stage posture, for a caller that wants the switch
	/// without a fence around it.
	pub fn stage(&self) -> &Stage { &self.stage }

	/// One carried service's stage journal, so the wire can drain it when the
	/// owner it was holding writes for comes back.
	///
	/// Registered by the service that opened it (`chunk::serve::build`), for
	/// the same reason its fanout is: the service owns the file, the node
	/// owns the event that empties it.
	pub fn register_stage(
		&self,
		service: &'static str,
		journal: Arc<std::sync::Mutex<Journal>>,
	) {
		self.stages.wlock().insert(service, journal);
	}

	/// Every registered stage journal, by service. Empty on every box a human
	/// did not elect as a stage.
	pub fn stages(&self) -> Vec<(&'static str, Arc<std::sync::Mutex<Journal>>)> {
		self
			.stages
			.rlock()
			.iter()
			.map(|(service, journal)| (*service, journal.clone()))
			.collect()
	}

	/// Every registered intake, by service — the mirror of [`Plane::stages`],
	/// and what the facts sweep walks: a carried service whose intake answers
	/// [`Intake::facts_held`] is a dataset this box folds, and its
	/// [`Conf::pool_dataset`] is the name the union verb uses for it.
	pub fn intakes(&self) -> Vec<(&'static str, Arc<dyn Intake>)> {
		self
			.intakes
			.rlock()
			.iter()
			.map(|(service, intake)| (*service, intake.clone()))
			.collect()
	}

	/// One carried service's fanout — what `talebox` could not reach before
	/// this type existed.
	pub fn resource(&self, service: &str) -> Option<ResourceSender> {
		self.resources.rlock().get(service).cloned()
	}

	/// **Where a register off a pocket goes.** Registered by the node binary
	/// once its wire exists, read by [`crate::gossip::exchange`] — so a doc
	/// or head off a pocket takes exactly the path one off the wire takes.
	pub fn register_gossip(&self, gossip: Arc<dyn crate::gossip::Gossip>) {
		*self.gossip.wlock() = Some(gossip);
	}

	pub fn gossip(&self) -> Option<Arc<dyn crate::gossip::Gossip>> {
		self.gossip.rlock().clone()
	}

	/// **What answers a mint-request.** Registered by auth's `serve`, asked
	/// by the gossip exchange wherever a request comes off a pocket.
	pub fn register_minter(&self, minter: Arc<dyn crate::gossip::Minter>) {
		*self.minter.wlock() = Some(minter);
	}

	pub fn minter(&self) -> Option<Arc<dyn crate::gossip::Minter>> {
		self.minter.rlock().clone()
	}

	/// **Where a relayed entry lands.** Registered by the service that owns
	/// the pen (`chunk::serve::build`), read by the node's union endpoint.
	///
	/// Registered unconditionally, not only on a box that owns the dataset:
	/// who holds a pen is the doc's runtime answer, and a service that
	/// registered its intake based on a doc read at build time would stop
	/// accepting relayed writes the moment a flip made it the owner. The
	/// fence is what refuses a write this box may not take, on this path as
	/// on every other.
	pub fn register_intake(&self, service: &'static str, intake: Arc<dyn Intake>) {
		self.intakes.wlock().insert(service, intake);
	}

	/// One carried service's intake, or `None` for a slepau this box doesn't
	/// carry — the same shrug [`Delivered::Unknown`] is, and right for the
	/// same reason.
	pub fn intake(&self, service: &str) -> Option<Arc<dyn Intake>> {
		self.intakes.rlock().get(service).cloned()
	}

	/// **Who is actually up**, as the node's wire last counted it.
	///
	/// Published by the transport's down-sweep and read by the one ceremony
	/// that must not guess: a flip is safe because the node losing the pen
	/// *reads* the new doc, so "the doc lists an address for it" is not the
	/// question — "has it said anything lately" is. A doc address for a box
	/// that has been off for a week is exactly the flip that manufactures
	/// two pens.
	///
	/// The set travels between two things in the same process, which is why
	/// it is a slot here rather than a second channel: the transport lives
	/// in the `talebox` bin and the ceremony lives in `auth`, and neither
	/// can name the other's type.
	pub fn live_peers(&self) -> Option<Arc<BTreeSet<String>>> { self.live.rlock().clone() }

	/// The transport's end of [`Plane::live_peers`]. Called on every sweep,
	/// so a peer that went quiet stops being deliverable within one sweep
	/// rather than at the next restart.
	pub fn set_live_peers(&self, live: BTreeSet<String>) {
		*self.live.wlock() = Some(Arc::new(live));
	}

	/// Joins one carried service's fanout to this plane, both ways at once.
	///
	/// Returns the task that carries that service's local broadcasts out to
	/// the peers; the caller keeps it so shutdown joins it like any other.
	pub fn join(
		&self,
		service: &'static str,
		tx: ResourceSender,
		shutdown: watch::Receiver<()>,
	) -> JoinHandle<()> {
		let rx = tx.subscribe();
		self.resources.wlock().insert(service, tx);
		tokio::spawn(fanout(service, self.wire.clone(), rx, shutdown))
	}

	/// **Puts one message on every carried service's fanout.**
	///
	/// The primitive under every "tell all of this box's clients something"
	/// there is. A send that nobody is subscribed to is not an error and
	/// never a reason to stop: a box carrying four services with no browser
	/// open on three of them is the normal case.
	pub fn broadcast(&self, message: ResourceMessage) {
		for tx in self.resources.rlock().values() {
			tx.send(message.clone()).ok();
		}
	}

	/// Puts one message on **one** carried service's fanout, if this box
	/// carries it. `false` is a slepau this binary doesn't run — normal, and
	/// nothing to do, because it is holding none of that service's sockets.
	pub fn send_to(&self, service: &str, message: ResourceMessage) -> bool {
		match self.resource(service) {
			Some(tx) => {
				tx.send(message).ok();
				true
			},
			None => false,
		}
	}

	/// **Drops every socket these users are holding, on every carried
	/// service.** The instant half of revocation.
	///
	/// Auth can name the user it just refused, but not the connections: those
	/// live in whichever services this box carries, behind fanouts only this
	/// type can reach. So the close goes out the way any other broadcast
	/// does, scoped by name — [`crate::socket::handle_socket`] does the
	/// matching per connection, so nobody else's session is touched.
	///
	/// Every service, not one, because a token carries a username and nothing
	/// else: a revoked name is revoked at chunk, kurji and samn alike, and
	/// picking a subset here would mean guessing which app the phone in
	/// somebody's pocket has open.
	pub fn close_sessions(&self, users: HashSet<String>) {
		self.broadcast(ResourceMessage {
			close_for_users: Some(users),
			..Default::default()
		});
	}

	/// Applies a peer's ping to the fanout of the service it names.
	///
	/// **Terminal, by both rules.** [`WireHandle::deliver_ping`] refuses
	/// anything that already crossed a wire, and the [`fanout`] task that
	/// sees the result recognizes the id this call just minted and stops it
	/// going back out. There is deliberately nothing here to forward with.
	pub fn deliver_ping(&self, ping: Ping) -> Delivered {
		let Some(tx) = self.resource(&ping.service) else {
			return Delivered::Unknown;
		};
		if self.wire.deliver_ping(ping, &tx) {
			Delivered::Applied
		} else {
			Delivered::Forwarded
		}
	}
}

/// One service's local broadcasts, crossing to the peers.
///
/// Reads the very channel [`WireHandle::deliver_ping`] writes to, which is
/// what arms the echo suppression: a ping delivered from a peer reappears
/// here like any other broadcast, and [`WireHandle::broadcast_ping_from`]
/// recognizes its own id and drops it.
///
/// **Loss-tolerant on purpose.** A receiver that fell behind skips what it
/// missed and keeps going. Clients re-request views, so a dropped ping
/// costs a round trip and never a write — which is why there is no retry,
/// no queue of our own, and no ack.
async fn fanout(
	service: &'static str,
	wire: WireHandle,
	mut rx: broadcast::Receiver<ResourceMessage>,
	mut shutdown: watch::Receiver<()>,
) {
	loop {
		tokio::select! {
			_ = shutdown.changed() => return,
			message = rx.recv() => match message {
				Ok(message) => { wire.broadcast_ping_from(service, &message); },
				Err(broadcast::error::RecvError::Lagged(n)) => {
					debug!("[{service}] {n} local broadcast(s) went out un-fanned.");
				},
				Err(broadcast::error::RecvError::Closed) => return,
			},
		}
	}
}

/// This service's fence — one line in a `build`, and the same line whether
/// or not this box is part of a federation.
///
/// Without a [`Plane`] this is [`Fence::solo`]: no doc, so nothing is ever
/// refused, so a dev binary's routers behave exactly as they did before the
/// fence was mounted on them.
pub fn fence(conf: &Conf) -> Fence {
	match Plane::current() {
		Some(plane) => plane.fence(conf),
		None => Fence::solo("", conf.pool_dataset),
	}
}

/// The record this process runs on — the free-function twin of
/// [`fence`], for the callers that want the doc itself rather than one
/// dataset's decision off it.
///
/// `None` is **a federation of zero**, which is every dev binary, every unit
/// test in the tree, and every box that has not joined one. It is not an
/// error and not a refusal: whoever asks is expected to have a local answer
/// ready, and to give exactly the answer it gave before there were docs.
pub fn doc() -> Option<Arc<Doc>> { Plane::current().and_then(Plane::doc) }

/// [`Plane::close_sessions`] for a caller that has no plane to ask — which
/// is auth, whose DB cannot name the node type it is carried by.
///
/// A no-op without a plane, and that is not a hole: a split deployment's
/// sockets close on the watermark check in
/// [`crate::socket::SocketOpts::valid`], one ping tick later. This is the
/// fast path, never the only one.
pub fn close_sessions(users: HashSet<String>) {
	if let Some(plane) = Plane::current() {
		plane.close_sessions(users);
	}
}

/// The node's wire. An inert handle when there is no node: every send is an
/// uncontended lock and a push nobody receives.
pub fn wire() -> WireHandle {
	Plane::current()
		.map(|plane| plane.wire.clone())
		.unwrap_or_default()
}

#[cfg(test)]
mod tests;
