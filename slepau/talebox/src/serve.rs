//! The one binary: every carried slepau's router, in one process.
//!
//! ## What it carries, and what it doesn't
//!
//! | slepau | carried | why |
//! |---|---|---|
//! | `auth` | always | the node's front door and every other service's authority |
//! | `chunk` | always | the family's notes; the app's one connection home |
//! | `kurji` | always | the family's photos |
//! | `tavla` | always | the family's LLM chat; inference stays a configured URL, never a placement concern |
//! | `vreji` | always | the records the safety screen reads, and every service writes |
//! | `samn` | `--features samn` | talks to an nRF24/CC1101 over `/dev/gpiochip0`; a family node has no radio, and `radio_service` on a box without one is a boot-time panic waiting to happen |
//! | `zarci` | `--features zarci` | a store-management backend. Not family estate; nothing in the walkthrough touches it |
//! | `progra` | `--features progra` | the code shelf: repos as bundles in the anchor. Carried when someone pushes |
//! | `lasna` | never | not a slepau: it is the tunnel daemon, mode-driven (`LASNA_MODE`), with its own `:7000`/`:7001` listeners and its own nginx server block. Carrying it would mean carrying a second lifecycle, not a router |
//!
//! ## One process, several listeners, one door
//!
//! Each service keeps its own `SOCKET` and listens on it, exactly as it
//! does today — one `tokio::spawn` per listener, one runtime — so an
//! nginx-fronted deployment still finds chunk on `127.0.0.1:4002`. On top
//! of them the front door ([`crate::web`]) listens on `TALEBOX_WEB_SOCKET`
//! and routes the whole box itself: the dist off its own bytes, the APIs
//! and websockets over loopback. A family node needs nothing in front;
//! nginx stays a choice (TLS, subdomains), not a requirement.
//!
//! ## One env, five services
//!
//! Five services cannot share one socket, so config resolution is
//! per-service (`common::conf`): `CHUNK_SOCKET` first, `SOCKET` second.
//! Every *path* is the box's home plus a name ([`common::home`]) — one
//! reader, one answer — so the only thing left for an env to get wrong is a
//! port, and [`check_collisions`] refuses to boot on that rather than letting
//! two lanes fight over one bind: an env that is *missing* a prefix is the
//! failure mode, and it is silent unless something looks for it.
//!
//! ## A boot accounts for its lanes
//!
//! Every lane's attempt is a record *before* its port binds
//! (`common::vreji::log_boot_try`), its coming up is a record
//! (`<service>_boot`), its leaving is a record (`<service>_exit`), and a
//! build that dies is a record whose key names it (`<service>_boot_error`,
//! [`lane_error`]) — so a boot that ends with a lane missing is read off
//! the log instead of inferred from an absence. The node still refuses to
//! serve with one missing, and still exits: a half-box counted healthy
//! would never roll a bad build back (`main`'s supervisor counts the
//! start).

use std::{collections::BTreeMap, future::Future, pin::Pin, sync::Arc};

use common::{
	conf::Conf,
	federation::Fed,
	node::{Plane, Slepau},
	wire::WireHandle,
};
use log::{error, info};
use tokio::sync::watch;

use crate::{blob, fed, heal, update, web};

type Built = Pin<Box<dyn Future<Output = Slepau> + Send>>;

/// One carried slepau: its name and its library entry point — the very
/// function its own `main.rs` shim calls.
///
/// **No file names, and no dataset.** Each service's own `SERVICE` const is
/// both, through [`Conf::pool_dataset`](common::conf::Conf::pool_dataset) and
/// [`common::home`] — so a carried service cannot lack either, which is the
/// class of bug audit B1 read (#202: a service the build carries and the
/// config table forgot, booting on a fallback nobody chose). What is left
/// here is only what the node itself must know: who to build.
pub struct Carried {
	pub name: &'static str,
	pub build: fn(watch::Receiver<()>) -> Built,
}

pub fn carried() -> Vec<Carried> {
	// `mut` only when a feature adds to it
	#[allow(unused_mut)]
	let mut v = vec![
		Carried {
			name: auth::serve::SERVICE,
			build: |rx| Box::pin(auth::serve::build(rx)),
		},
		Carried {
			name: chunk::serve::SERVICE,
			build: |rx| Box::pin(chunk::serve::build(rx)),
		},
		Carried {
			name: kurji::serve::SERVICE,
			build: |rx| Box::pin(kurji::serve::build(rx)),
		},
		Carried {
			name: tavla::serve::SERVICE,
			build: |rx| Box::pin(tavla::serve::build(rx)),
		},
		Carried {
			name: vreji::serve::SERVICE,
			// vreji keeps a spine but runs no seal lane of its own
			// (`slepau/vreji/src/relay.rs`); its dataset is its name like
			// everyone else's, and no config has to say so.
			build: |rx| Box::pin(vreji::serve::build(rx)),
		},
		Carried {
			// The listening (`docs/rilti.md`, slices 1–2): the shelf keeps
			// nothing, and the play log is its own spine at
			// `<home>/rilti.spine.redb` with no state table — so there is no
			// lane to seal and no stream to push. The dataset is `rilti`, bare
			// like every other.
			name: rilti::serve::SERVICE,
			build: |rx| Box::pin(rilti::serve::build(rx)),
		},
	];
	#[cfg(feature = "samn")]
	v.push(Carried {
		name: samn::serve::SERVICE,
		build: |rx| Box::pin(samn::serve::build(rx)),
	});
	#[cfg(feature = "zarci")]
	v.push(Carried {
		name: zarci::serve::SERVICE,
		build: |rx| Box::pin(zarci::serve::build(rx)),
	});
	#[cfg(feature = "progra")]
	v.push(Carried {
		name: progra::serve::SERVICE,
		build: |rx| Box::pin(progra::serve::build(rx)),
	});
	v
}

/// Two services binding one socket is a failed boot with a config file for a
/// cause, so it is a refusal, listing the name that is missing a prefix.
///
/// **Sockets are the whole of it now.** The audit used to cover `DB_PATH`,
/// `CACHE_PATH` and `POOL_DATASET` as well — the names where two services
/// sharing a value is data loss — and those are gone: a dataset is the
/// service's own name (`Conf::pool_dataset`) and every path is the box's home
/// plus a name ([`common::home`]), so no two services *can* be pointed at one
/// file. What is left is the one per-service name that still collides
/// when an env is missing its prefix, and it is silent unless something looks
/// for it.
///
/// Returns the offending pairs; empty is a clean env.
pub fn check_collisions(services: &[Carried]) -> Vec<String> {
	let mut seen: BTreeMap<String, &str> = BTreeMap::new();
	let mut clashes = Vec::new();
	for service in services {
		let value = Conf::of(service.name).socket.to_string();
		if let Some(other) = seen.insert(value.clone(), service.name) {
			clashes.push(format!(
				"{other} and {} would both bind SOCKET='{value}' \u{2014} set \
				 {}_SOCKET (and {}_SOCKET).",
				service.name,
				other.to_uppercase(),
				service.name.to_uppercase()
			));
		}
	}
	clashes
}

/// Why a lane's build did not come back.
///
/// A `JoinError` is silent about a panic's message ("task … panicked"),
/// and that message is the one part of the failure a person can act on —
/// `Slepau::bind`'s `panic!` names the port it could not have, `Conf`'s
/// assertions name the variable. So it is taken out of the payload; a
/// build that merely stopped says what tokio says.
fn reason(err: tokio::task::JoinError) -> String {
	if !err.is_panic() {
		return err.to_string();
	}
	let payload = err.into_panic();
	payload
		.downcast_ref::<&str>()
		.map(|s| (*s).to_owned())
		.or_else(|| payload.downcast_ref::<String>().cloned())
		.unwrap_or_else(|| "the task panicked without a message".into())
}

/// A lane's build died: the row that names the lane, and the sentence to
/// log beside it.
///
/// The two halves are one function so neither can be forgotten. The row's
/// key *is* the lane's name — `<service>_boot_error` — which is the whole
/// point of the accounting: a lane that never came up must not look like
/// one that was never configured. And the reason has to come from here,
/// because a `u64` column cannot carry a panic's message.
fn lane_error(service: &'static str, port: u16, err: tokio::task::JoinError) -> String {
	let why = reason(err);
	common::vreji::log_boot_error(service, port);
	why
}

/// Boots every carried service, serves the embedded dist, and shuts the
/// lot down on one signal.
///
/// ## Shutdown fan-out
///
/// One `watch` channel, one signal handler, every service listening. On
/// SIGINT/SIGTERM each carried service independently: stops accepting →
/// joins its tasks, which is where its seal lane cuts its free
/// checkpoint and takes the **final seal** → the finish hook runs, and
/// `talebox` waits for all of them before it returns, so nothing exits
/// with a snapshot unsealed — which is the difference between a self-update
/// being safe and being a data-loss bug.
///
/// A self-update is that same shutdown with a re-exec on the end
/// ([`crate::update`]), which is why it is one signal and not two paths.
///
/// The one thing it will not do is boot an env in which two services would
/// write the same file or bind the same socket: that is an `Err` naming the
/// variable to set, printed by `main` and exited on the spot. It is a config
/// error and it reads like one — the person meeting it has just finished a
/// founding ceremony, and a panic backtrace is a lie about what happened.
pub async fn run() -> Result<(), String> {
	let services = carried();
	let clashes = check_collisions(&services);
	if !clashes.is_empty() {
		for clash in &clashes {
			error!("{clash}");
		}
		return Err(format!(
			"Refusing to boot: {} config collision(s). One process is one \
			env; see slepau/talebox/src/serve.rs.",
			clashes.len()
		));
	}

	// Where this binary lives, resolved once and **now**: after a promote,
	// `current_exe()` follows the renamed inode and answers `<binary>.prev`
	// — a re-exec resolved that late runs the build that was just replaced
	// (and did, walking a box down a `.prev.prev…` chain, one 160 MiB
	// download per poll).
	let paths = update::Paths::resolve().ok();
	// A deploy's SIGHUP nudge must never take down a node that doesn't
	// follow a channel; registering swallows the default disposition (die).
	// The update loop, when it runs, has its own listener beside this one.
	#[cfg(unix)]
	let _hup = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()).ok();
	// SIGTERM/SIGINT get the same eager treatment, for the same reason: the
	// select at the bottom is minutes of boot away from here, and every
	// listener below answers HTTP in between. A signal in that gap on the
	// default disposition kills the box with accepted writes unsaved — the
	// it-suite caught it under load. Registered now, awaited at the bottom.
	let terminate = common::utils::terminate_signal();

	let (shutdown_tx, shutdown_rx) = watch::channel(());
	let mut running = Vec::new();

	// The federation, **before the services**: a service registers its own
	// fanout channel and its fence at build time (`Slepau::with_resource`
	// reads `Plane::current()`), so a plane installed afterwards would be a
	// plane nobody joined — a cross-node ping would arrive and find no
	// channel to land on. It is also before the door, which mounts
	// `/fed/stream` and reads the doc for blob placement and `/x/`.
	//
	// `None` is a box that isn't in a federation, and every rule downstream
	// of it is skipped — which is byte-for-byte chapter 2's behaviour.
	//
	// …unless this box *was* in one. A doc that is on disk and can't be
	// verified must not collapse into "no doc" (FED-2): that would boot an
	// ex-owner as a federation of zero that owns everything, acking writes
	// into datasets it signed away. So it boots **fenced** instead — every
	// write refused with the reason — the same rule
	// `DocSource` keeps at runtime, where bad bytes never widen who may
	// write. Not fatal either: the family gets the box back by putting a
	// doc in the pool. And since the record is the session CA
	// (`auth::session`), a torn record mints and verifies nothing — the box
	// is session-less, not read-only, until the doc is readable
	// (`tests/it/fed_boot.rs` pins both halves).
	let mut closed = None;
	let node = match fed::open(shutdown_rx.clone()) {
		Ok(v) => v,
		Err(err) => {
			match common::init::pool().filter(|pool| Fed::held_a_doc(pool.root())) {
				Some(pool) => {
					let why = format!(
						"Your record can't be read ({err}). Nobody can log in until \
						 it's fixed \u{2014} copy fed/doc.json from another box in your family \
						 into the pool, then restart."
					);
					error!("[talebox] {why}");
					closed = Some(Arc::new(Fed::closed(pool.root(), why)));
				},
				// Never fatal. A node that can't open its wire still serves its own
				// family; refusing to boot over a peer plane would turn a key
				// permission problem into an outage.
				None => error!("[talebox] No federation wire: {err}"),
			}
			None
		},
	};
	if let Some(fed) = closed {
		// A plane with a doc source and no wire: every fence a service builds
		// off it refuses writes (`Fence` reads `Fed::why_closed`), and the
		// front door routes every id locally, as it does with no doc.
		Plane::install(Plane::new(WireHandle::new(), Some(fed)));
	}
	if let Some(node) = &node {
		// `reaching` is what makes shared-stage mode more than a warning: the
		// only thing in this process that knows a peer has gone quiet is the
		// wire, and `fed::Node` answers `common::stage::Reach` off its
		// down-sweep. Handed over here, before the first fence is built, so no
		// carried service ends up holding a stage that thinks everyone is up.
		let plane = Plane::install(
			Plane::new(node.wire.clone(), Some(node.fed.clone())).reaching(node.clone()),
		);
		// …and registers off pockets take the wire's own accepts (D5): a doc
		// or head a phone carried in goes through `take_doc`/`take_head`,
		// fencing, demoting and clearing journals exactly as one off a peer
		// connection does.
		plane.register_gossip(node.clone());
	}

	// The blob plane, on the same doc. **Before the services**, for the same
	// reason the wire is: the first thing a service does at build time is
	// recover from its pool head and start sealing, and a pool that learns
	// how to reach a peer only afterwards reports a shortfall on every blob
	// it wrote in between and then waits for a heal pass to notice.
	//
	// `pool::Pool::set_placer` takes `&self` and the pool is a `&'static` —
	// see its doc comment, and `pool::head::Heads::enroll`, which took `&self`
	// first and for the same reason: the wire comes up after the pool does.
	let blob = match node
		.as_ref()
		.map(|node| blob::Plane::open(node.fed.clone()))
	{
		Some(Ok(plane)) => plane,
		Some(Err(err)) => {
			// Never fatal, exactly as a missing wire isn't: a box that can't read
			// its node key still serves its own family, and turning a file
			// permission into an outage helps nobody.
			error!("[talebox] No blob plane: {err}");
			None
		},
		None => None,
	};
	if let (Some(plane), Some(pool)) = (&blob, common::init::pool()) {
		pool.set_placer(plane.clone());
		info!("[talebox] The pool can reach its peers: claims go out over HTTP.");
	}

	// Bound in order, before anything serves: a taken port is a boot
	// failure, not a service that quietly isn't there. Each build runs on a
	// task of its own, so a panic inside one — a port already taken, a
	// spine that won't open — comes back as an answer this loop can *name*,
	// instead of ending the process with the reason only on the terminal.
	// The node still refuses to serve, exactly as the panic always made it:
	// a lane that cannot come up must not be counted healthy, or the
	// crash-loop rollback `main` arms would never fire.
	let mut bound = Vec::new();
	let mut missing = Vec::new();
	for service in &services {
		info!("[talebox] building {}\u{2026}", service.name);
		match tokio::spawn((service.build)(shutdown_rx.clone())).await {
			Ok(slepau) => bound.push(slepau),
			Err(err) => {
				// The key names the lane, and the port is the one it was told
				// to bind; the reason goes on the line beside the row.
				let port = Conf::of(service.name).socket.port();
				error!(
					"[talebox] {} never came up: {}",
					service.name,
					lane_error(service.name, port, err)
				);
				missing.push(service.name);
			},
		}
	}
	if !missing.is_empty() {
		// Every lane that did bind is torn down without serving, and says
		// so: a `_boot` with no `_exit` is how the next boot reads a crash,
		// and this was not one (`common::node::Slepau::goodbye`).
		for slepau in &bound {
			slepau.goodbye();
		}
		error!(
			"[talebox] Refusing to serve: {} of {} lanes missing ({}). A boot \
			 that leaves a lane missing is a boot failure \u{2014} the supervisor counts \
			 it and the record names the lane.",
			missing.len(),
			services.len(),
			missing.join(", ")
		);
		std::process::exit(1);
	}
	// …and every lane that came up serves, on the one shutdown they share.
	for slepau in bound {
		running.push(tokio::spawn(slepau.run(shutdown_rx.clone())));
	}
	// …and the blob plane goes with it: the beacon loop's down-sweep is
	// where a stage's held writes go home (`crate::union`), and that hop is
	// signed with the very node key this plane holds.
	running.extend(fed::spawn(node.clone(), blob.clone()));
	// The directory publisher: on a box told where a directory is
	// (`TALEBOX_DIRECTORY_PUBLISH`), the record in force goes out after every
	// accepted epoch without anyone typing a command, and this box's own
	// reach card goes out on its own cadence so a peer that never heard a
	// beacon can still dial it. Spawned, never awaited — the first tick is
	// the once-at-boot round, and a directory that is down must not hold up
	// the front door. Empty when nothing is configured, which is every box by
	// default.
	running.extend(crate::directory::spawn_publisher(
		node.clone(),
		shutdown_rx.clone(),
	));
	// **The answer a fresh install finds this box by** (`docs/vidni.md` §7.9):
	// one UDP socket, one datagram in and one out, beside the beacon rather
	// than in it — a stranger on the wifi may ask, and the beacon is for the
	// family's own boxes. Spawned after the doc exists (the answer is read off
	// it per probe), never awaited, and `None` when the keeper turned
	// `network.discover` off or the port is somebody else's.
	if let Some(discovery) =
		crate::discover::spawn(node.clone(), blob.clone(), shutdown_rx.clone()).await
	{
		running.push(discovery);
	}
	// The pool's maintenance pass. After the services, because it ranks over
	// the very heads their first seal writes, and on the same shutdown as
	// everything else: a node on its way out must not open a drain, and
	// `run` below joins this handle before it returns. See [`crate::heal`]
	// for why the loop is here and not beside the seal in `common`.
	running.extend(heal::spawn(node.clone(), shutdown_rx.clone()));
	if let Some(web) = web::spawn(shutdown_rx.clone(), node.clone(), blob).await {
		running.push(web);
	}
	// Workstream E points 2-5 land in `update::poll_once`; everything
	// around it — the interval, the shutdown it shares, the restart
	// request and the re-exec below — is already wired.
	//
	// It runs *behind the wave* ([`fed::wave_gate`]): on a federated box the
	// updater doesn't start until the release's root-signed
	// `pool::release::Gate` says it is this node's turn, so the box the
	// family types into is the last one to move. With no wire, or no gate on
	// the release, this is `update::spawn` and nothing else.
	running.extend(fed::wave_gate(
		node,
		shutdown_tx.clone(),
		shutdown_rx.clone(),
	));

	info!(
		"[talebox] {} up: {}.",
		crate::VERSION,
		services
			.iter()
			.map(|v| v.name)
			.collect::<Vec<_>>()
			.join(", ")
	);

	// Healthy: this build came up, so it is not the one that crash-looped.
	// Clears the start count and, past the grace window, retires the binary
	// it replaced.
	if let Some(paths) = &paths {
		let updater = pool::release::Updater::at(&paths.dir, &paths.binary);
		updater.boot_ok(crate::VERSION).ok();
		updater.retire_previous().ok();
	}

	// A signal, or the updater asking for the very same shutdown
	let mut restart_rx = shutdown_rx.clone();
	tokio::select! {
		_ = terminate => {},
		_ = restart_rx.changed() => {},
	}
	info!("[talebox] Telling everyone to shutdown.");
	shutdown_tx.send(()).ok();
	for task in running {
		if let Err(err) = task.await {
			error!("[talebox] A service went down badly: {err}");
		}
	}
	info!("[talebox] Everything saved and sealed. Goodbye!");

	// Last, and only now: every DB is on disk and every snapshot is in the
	// pool, so replacing the process loses nothing. `exec` doesn't return.
	// `paths` is the boot-time resolve — never re-resolved here, where the
	// promote has already renamed this process's inode out from under it.
	if update::restart_pending() {
		if let Some(paths) = &paths {
			let err = update::reexec(paths);
			update::reexec_failed(&err, paths);
		}
		std::process::exit(70);
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A lane whose build died leaves **one row whose key is its name**, and
	/// the reason comes back with it. The pairing is the rule: silence here
	/// was the audit's finding — 21 boots, and nothing in the log said
	/// whether tavla had failed twenty times or was never configured.
	#[test]
	fn a_lane_that_never_came_up_is_named_by_its_own_row() {
		common::test_env::own_home();
		let since = common::test_env::own_home_since();
		let rt = tokio::runtime::Builder::new_current_thread()
			.build()
			.unwrap();
		let err = rt.block_on(async {
			tokio::spawn(async { panic!("auth couldn't bind 127.0.0.1:4001") })
				.await
				.unwrap_err()
		});

		let why = lane_error("rt_lane", 4001, err);

		assert_eq!(
			why, "auth couldn't bind 127.0.0.1:4001",
			"the panic's own sentence, not tokio's 'task panicked'"
		);
		assert_eq!(
			common::test_env::node_logged_since("rt_lane_boot_error", since),
			vec![[
				pool::release::version_number(env!("CARGO_PKG_VERSION")),
				4001,
				0,
				0,
				0
			]]
		);
	}
}
