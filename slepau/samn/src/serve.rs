//! samn, as a library.
//!
//! Everything that used to live in `main.rs` between the greeting and the
//! signal handler. `main.rs` is a shim over [`build`]; the `talebox` bin
//! calls the same function behind its `samn` feature — off by default,
//! because [`crate::radio`] wants `/dev/gpiochip0` and a family node
//! doesn't have one.

use std::{
	sync::{Arc, RwLock},
	time::Duration,
};

use auth::validate::KP;
use axum::{
	Extension, Router,
	error_handling::HandleErrorLayer,
	routing::{get, post},
};
use common::{
	Cache,
	conf::Conf,
	init::{backup::backup_service, init, save_db},
	node::Slepau,
	socket::{ResourceMessage, SocketOpts},
	sonnerie::{maintenance_service, retention::Sweep},
	utils::LockRecover,
};
use hyper::StatusCode;
use tokio::sync::{broadcast, mpsc, watch};
use tower_http::timeout::TimeoutLayer;

use crate::{db, ends, radio, socket};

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

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();
	common::sonnerie::init();

	{
		// Check that keys exist
		lazy_static::initialize(&KP);
	}

	// Read cache
	let cache = Arc::new(RwLock::new(Cache::init(conf)));
	// DB Init
	let mut db = init::<db::DB>(conf).await;
	// info!("{db:?}");
	// The schedule is policy, not data: it lives in schedule.txt next to
	// the blob (and an old blob's inline copy heals into it once)
	db.load_schedule(db::schedule::schedule_file(conf));
	let db = Arc::new(RwLock::new(db));

	let (resource_tx, _resource_rx) = broadcast::channel::<ResourceMessage>(16);
	let (radio_tx, radio_rx) = mpsc::channel(30);

	// Build router
	let app = Router::new()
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
				.concurrency_limit(100)
				.layer(Extension(shutdown_rx.clone()))
				.layer(Extension(resource_tx.clone()))
				.layer(Extension(radio_tx.clone()))
				.layer(Extension(db.clone())),
		);

	// Backup service
	let backup = tokio::spawn(backup_service(
		conf,
		cache.clone(),
		db.clone(),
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
		Box::new(move || {
			save_db(conf, &db, true);
			cache.rlock().save(conf);
		}),
	)
	.await
}
