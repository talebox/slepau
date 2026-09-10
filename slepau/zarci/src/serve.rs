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
	client_ip::ClientIpKey,
	conf::Conf,
	init::backup::spine_backup_service,
	node::Slepau,
	socket::{ResourceMessage, SocketOpts},
	utils::LockRecover,
};
use hyper::StatusCode;
use tokio::sync::{broadcast, watch};
use tower_governor::{GovernorLayer, governor::GovernorConfigBuilder};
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
	// The spine (docs/persistence.md, step 2): redb is the truth once it
	// exists; a savefile (or pool head, or legacy backup) imports into it
	// exactly once. Every sale/inventory event is committed durably at ack
	// time — the 2-hour crash window is gone.
	let db = Arc::new(RwLock::new(store::spine::boot(conf)));

	let (resource_tx, _resource_rx) = broadcast::channel::<ResourceMessage>(16);

	let governor_conf = Arc::new(
		GovernorConfigBuilder::default()
			.key_extractor(ClientIpKey)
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

	// The seal lane: checkpoint + ops-since into the pool, debounced on
	// `notify_saved`. No plaintext dumps — the spine is write-through, so
	// there is nothing to save on a timer anymore.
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
		vec![backup],
		Box::new(move || {
			// No savefile on the way out: every accepted write was already
			// committed durably. The seal loop cuts its free checkpoint and
			// seals last.
			cache.rlock().save(conf);
		}),
	)
	.await
}
