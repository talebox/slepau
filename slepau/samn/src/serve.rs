//! samn, as a library.
//!
//! Everything that used to live in `main.rs` between the greeting and the
//! signal handler. `main.rs` is a shim over [`build`]; the `talebox` bin
//! calls the same function behind its `samn` feature, which forwards this
//! crate's `radio` feature (`Cargo.toml`) — off by default, because
//! [`crate::radio`] wants `/dev/gpiochip0` and a family node doesn't have
//! one.

use std::{
	sync::{Arc, RwLock},
	time::Duration,
};

use auth::validate::KP;
use axum::{
	Router,
	error_handling::HandleErrorLayer,
	extract::FromRef,
	routing::{get, post},
};
use common::{
	Cache,
	conf::Conf,
	init::backup::spine_backup_service,
	node::Slepau,
	socket::{ResourceMessage, ResourceSender, SocketOpts},
	sonnerie::{maintenance_service, retention::Sweep},
	utils::{LockRecover, LockedAtomic},
};
use hyper::StatusCode;
use tokio::sync::{broadcast, mpsc, watch};
use tower_http::timeout::TimeoutLayer;

use crate::{db, ends, radio, radio::RadioSyncType, socket};

pub const SERVICE: &str = "samn";
pub const GREETING: &str = "\
	Hi, I'm Samn (Smart Arduino Mesh Network) !\n\
	I'm the spine for your Node limbs.\n\
	\n\
	I'm a rusty HTTP slepau\n\
	that aims to be self contained.\n\
	\n\
	";

/// samn's slice of the environment: `SAMN_DB_PATH`, else `DB_PATH`, …
pub fn conf() -> &'static Conf { Conf::of(SERVICE) }

/// The socket options samn's `/stream` runs with.
pub fn socket_opts(user: &auth::UserClaims) -> SocketOpts {
	SocketOpts {
		conf: Some(conf()),
		valid: Some(auth::revoke::still_valid(user)),
		..Default::default()
	}
}

/// Shared handler state: the mesh's DB, the queue a command rides out to
/// the radio on, the fanout the stream's pings ride, and the shutdown the
/// socket loop watches.
///
/// Boot-time singletons only. Who is asking stays a request extension
/// ([`auth::UserClaims`]) — that is what extensions are for.
#[derive(Clone)]
pub struct AppState {
	pub db: LockedAtomic<db::DB>,
	pub radio_tx: mpsc::Sender<RadioSyncType>,
	pub resource_tx: ResourceSender,
	pub shutdown_rx: watch::Receiver<()>,
}

/// The two command doors want the radio queue and nothing else, so they
/// ask for it alone rather than taking the whole state to reach one field.
impl FromRef<AppState> for mpsc::Sender<RadioSyncType> {
	fn from_ref(state: &AppState) -> Self { state.radio_tx.clone() }
}

/// samn's routes, with no listener behind them.
///
/// Split out of [`build`] so the layer stack that actually serves — and
/// in particular the `only_supers` gate that stands in front of *every*
/// one of these doors — is the one the tests drive. A second router
/// written for the tests would agree with this one right up until it
/// didn't.
pub fn router(state: AppState) -> Router {
	Router::new()
		// The test lane's doors: `GET /{key}` (a node's whole log) and `POST
		// /command/wait` (queue and wait) are driven only by this file's own
		// router test — the app uses `/command` and `/stream`
		// (`web/apps/samn/store.js`).
		.route("/{key}", get(ends::log_get))
		.route("/command", post(ends::command))
		.route("/command/wait", post(ends::command_response))
		.route("/stream", get(socket::websocket_handler))
		.layer(axum::middleware::from_fn(auth::validate::flow::only_supers))
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		.layer(TimeoutLayer::with_status_code(
			StatusCode::REQUEST_TIMEOUT,
			Duration::from_secs(30),
		))
		.layer(
			tower::ServiceBuilder::new()
				.layer(HandleErrorLayer::new(|_| async {
					StatusCode::SERVICE_UNAVAILABLE
				}))
				.concurrency_limit(100),
		)
		.with_state(state)
}

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();
	common::sonnerie::init();

	{
		// Check that keys exist
		lazy_static::initialize(&KP);
	}

	// The seal loop's tick seed. Nothing is read off disk for it: an old
	// `cache.json` — the savefile era's spelling, which nothing writes here
	// any more — is not read, and the first boot after an upgrade simply
	// seals once more than a box that had already marked its tick
	// (`common::init::backup`).
	let cache = Arc::new(RwLock::new(Cache::default()));
	// The spine (docs/family_services.md, "samn — the antenna keeps its
	// pen"): redb is the truth once it exists, and there is no savefile
	// ladder under it — first boot is empty, and nodes appear when they
	// check in. The schedule file boot restates is the fold's view.
	let db = Arc::new(RwLock::new(db::spine::boot(conf)));

	let (resource_tx, _resource_rx) = broadcast::channel::<ResourceMessage>(16);
	let (radio_tx, radio_rx) = mpsc::channel(30);

	let app = router(AppState {
		db: db.clone(),
		radio_tx,
		resource_tx: resource_tx.clone(),
		shutdown_rx: shutdown_rx.clone(),
	});

	// The seal lane: checkpoint + ops-since into the pool, debounced on
	// `notify_saved`. No two-hourly plaintext dump — the spine is
	// write-through, so the only snapshot is the writer's own sealed head.
	let spine = db.rlock().spine().expect("boot attached the spine");
	let backup = tokio::spawn(spine_backup_service(
		conf,
		cache,
		spine,
		shutdown_rx.clone(),
	));
	// The readings' retention (docs/persistence.md): a year raw, then
	// 5-minute means — swept on the same 2-hourly beat as the compaction
	let compact = tokio::spawn(maintenance_service(Sweep::samn, shutdown_rx.clone()));
	let radio = tokio::spawn(radio::radio_service(
		db.clone(),
		shutdown_rx.clone(),
		radio_rx,
		resource_tx.clone(),
	));

	Slepau::bind(
		conf,
		app,
		vec![backup, compact, radio],
		Box::new(|| {
			// Nothing to do on the way out: every accepted write was already
			// committed durably, the tick's mark is a spine config row
			// (docs/ram.md, D5) and the seal loop cuts its free checkpoint
			// and seals last.
		}),
	)
	.await
}

#[cfg(test)]
mod tests {
	//! The gate, against the router that actually serves.
	//!
	//! Every one of samn's doors is supers-only: the mesh commands because
	//! they move relays and radios in a house, `/{key}` because it is the
	//! whole readings log, `/stream` because it is both. That is one
	//! `.layer` in front of the four, and `Router::layer` only wraps the
	//! routes registered *before* it — so a fifth route added below the
	//! gate would serve the mesh to the public and compile fine. This is
	//! the test that notices.

	use axum::body::Body;
	use hyper::Request;
	use tower::ServiceExt;

	use super::*;

	/// samn's router, off the same function [`build`] calls.
	fn app() -> Router {
		let (_shutdown, shutdown_rx) = watch::channel(());
		router(AppState {
			db: Arc::new(RwLock::new(db::DB::default())),
			radio_tx: mpsc::channel(1).0,
			resource_tx: broadcast::channel::<ResourceMessage>(8).0,
			shutdown_rx,
		})
	}

	/// Nobody is signed in: `authenticate` calls that caller `public`, and
	/// `only_supers` refuses every door with a 403. 404 would mean the
	/// route table moved; anything in the 500s would mean the gate never
	/// ran, which is the failure worth a test.
	#[tokio::test]
	async fn no_door_here_opens_for_the_public() {
		for (method, uri) in [
			("GET", "/some_key"),
			("POST", "/command"),
			("POST", "/command/wait"),
			("GET", "/stream"),
		] {
			let res = app()
				.oneshot(
					Request::builder()
						.method(method)
						.uri(uri)
						.body(Body::empty())
						.unwrap(),
				)
				.await
				.unwrap();
			assert_eq!(
				res.status(),
				StatusCode::FORBIDDEN,
				"{method} {uri} is the household's radio, not the internet's"
			);
		}
	}
}
