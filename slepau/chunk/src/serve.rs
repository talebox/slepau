//! chunk, as a library.
//!
//! Everything that used to live in `main.rs` between the greeting and the
//! signal handler. `main.rs` is a shim over [`build`] and the `talebox`
//! bin calls the same function, so there is one copy of chunk's wiring.

use std::{
	sync::{Arc, RwLock},
	time::Duration,
};

use auth::validate::KP;
use axum::{
	error_handling::HandleErrorLayer,
	middleware::from_fn,
	routing::{get, post, put},
	Extension, Router,
};
use common::{
	conf::Conf,
	init::{backup::backup_service, save_db},
	node::Slepau,
	socket::ResourceMessage,
	utils::rate_limit,
	Cache,
};
use hyper::StatusCode;
use tokio::sync::{broadcast, watch};
use tower_governor::{
	governor::GovernorConfigBuilder, key_extractor::SmartIpKeyExtractor, GovernorLayer,
};
use tower_http::timeout::TimeoutLayer;

use crate::{db, ends, socket};

pub const SERVICE: &str = "chunk";
pub const GREETING: &str = "\
	Hi, I'm Chunk ⚙🔭!\n\
	I'll help you organize yourself.\n\
	\n\
	I'm a rusty HTTP slepau\n\
	that aims to be self contained.\n\
	\n\
	Cookie `auth` tells me who you are 😉\n\
	\n\
	";

/// chunk's slice of the environment: `CHUNK_DB_PATH`, else `DB_PATH`, …
pub fn conf() -> &'static Conf { Conf::of(SERVICE) }

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();

	{
		// Check that keys exist
		lazy_static::initialize(&KP);
	}

	// Read cache
	let cache = Arc::new(RwLock::new(Cache::init(conf)));
	let db = Arc::new(RwLock::new(common::init::init::<db::DB>(conf).await));

	let (resource_tx, _resource_rx) = broadcast::channel::<ResourceMessage>(128);

	let (period, burst) = rate_limit(2, 5);
	let governor_conf = Arc::new(
		GovernorConfigBuilder::default()
			.key_extractor(SmartIpKeyExtractor)
			.per_millisecond(period)
			.burst_size(burst)
			.finish()
			.unwrap(),
	);

	// Build router
	let app = Router::new()
		.route("/chunks", put(ends::chunks_put).delete(ends::chunks_del))
		.route("/search/{term}", get(ends::search_get))
		.route("/search", post(ends::search_post))
		// ONLY if NOT public ^
		.route_layer(from_fn(auth::validate::flow::auth_required))
		.route("/chunks/{id}", get(ends::chunks_get_id))
		.route("/stream", get(socket::websocket_handler))
		// // ONLY GET if public ^
		// .route_layer(from_fn(auth::validate::flow::public_only_get))
		.route("/page/{id}", get(ends::page_get_id))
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
