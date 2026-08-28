//! zarci, as a library.
//!
//! Everything that used to live in `main.rs` between the greeting and the
//! signal handler. `main.rs` is a shim over [`build`]; the `talebox` bin
//! calls the same function behind its `zarci` feature.

use std::{
	sync::{Arc, RwLock},
	time::Duration,
};

use auth::validate::KP;
use axum::{Extension, Router, error_handling::HandleErrorLayer, routing::get};
use common::{
	Cache,
	conf::Conf,
	init::{backup::backup_service, save_db},
	node::Slepau,
	socket::{ResourceMessage, SocketOpts},
};
use hyper::StatusCode;
use tokio::sync::{broadcast, watch};
use tower_governor::{
	GovernorLayer, governor::GovernorConfigBuilder, key_extractor::SmartIpKeyExtractor,
};
use tower_http::timeout::TimeoutLayer;

use crate::{socket, store};

pub const SERVICE: &str = "zarci";
pub const GREETING: &str = "\
	Hi, I'm Zarci 🛒!\n\
	A store management backend.\n\
	\n\
	I'm a rusty HTTP slepau\n\
	that aims to be self contained.\n\
	\n\
	Cookie `auth` tells me who you are 😉\n\
	\n\
	";

/// zarci's slice of the environment: `ZARCI_DB_PATH`, else `DB_PATH`, …
pub fn conf() -> &'static Conf { Conf::of(SERVICE) }

/// The socket options zarci's `/stream` runs with.
pub fn socket_opts(user: &auth::UserClaims) -> SocketOpts {
	SocketOpts {
		conf: Some(conf()),
		valid: Some(auth::revoke::still_valid(user)),
		..Default::default()
	}
}

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();

	{
		// Check that keys exist
		lazy_static::initialize(&KP);
	}

	// Read cache
	let cache = Arc::new(RwLock::new(Cache::init(conf)));
	let db = Arc::new(RwLock::new(common::init::init::<store::Store>(conf).await));

	let (resource_tx, _resource_rx) = broadcast::channel::<ResourceMessage>(16);

	let governor_conf = Arc::new(
		GovernorConfigBuilder::default()
			.key_extractor(SmartIpKeyExtractor)
			.per_second(2)
			.burst_size(5)
			.finish()
			.unwrap(),
	);

	let app = Router::new()
		.route("/stream", get(socket::websocket_handler))
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		// Request limiter
		.layer(GovernorLayer::new(governor_conf.clone()))
		// Basic layers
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
				.layer(Extension(db.clone()))
				.layer(Extension(cache.clone()))
				.layer(Extension(shutdown_rx.clone()))
				.layer(Extension(resource_tx.clone())),
		);

	// Backup service
	let backup = tokio::spawn(backup_service(
		conf,
		cache.clone(),
		db.clone(),
		shutdown_rx.clone(),
	));

	Slepau::bind(
		conf,
		app,
		vec![backup],
		Box::new(move || {
			save_db(conf, &db, true);
			cache.read().unwrap().save(conf);
		}),
	)
	.await
}
