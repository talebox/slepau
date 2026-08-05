use std::{
	future::IntoFuture,
	net::SocketAddr,
	sync::{Arc, RwLock},
	time::Duration,
};

use auth::validate::KPR;
use axum::{
	error_handling::HandleErrorLayer,
	middleware::from_fn,
	routing::{get, post, put},
	Extension, Router,
};
use chunk::{
	db,
	ends::{self},
	socket::{self},
};
use common::{
	init::{backup::backup_service, save_db},
	socket::ResourceMessage,
	utils::{log_env, rate_limit, SOCKET, URL},
	Cache,
};
use env_logger::Env;
use hyper::StatusCode;
use log::{error, info};
use tokio::{
	join,
	signal::unix::{signal, SignalKind},
	sync::{broadcast, watch},
};
use tower_governor::{
	governor::GovernorConfigBuilder, key_extractor::SmartIpKeyExtractor, GovernorLayer,
};
use tower_http::timeout::TimeoutLayer;

#[tokio::main]
async fn main() {
	// Enable env_logger implemenation of log.
	let env = Env::default()
		.filter_or("LOG_LEVEL", "info")
		.write_style_or("LOG_STYLE", "auto");

	env_logger::init_from_env(env);
	log_env();

	print!(
		"\
	Hi, I'm Chunk ⚙🔭!\n\
	I'll help you organize yourself.\n\
	\n\
	I'm a rusty HTTP slepau\n\
	that aims to be self contained.\n\
	\n\
	Cookie `auth` tells me who you are 😉\n\
	\n\
	"
	);

	{
		// Check that keys exist
		lazy_static::initialize(&KPR);
	}

	// Read cache
	let cache = Arc::new(RwLock::new(Cache::init()));
	let db = Arc::new(RwLock::new(common::init::init::<db::DB>().await));

	let (shutdown_tx, mut shutdown_rx) = watch::channel(());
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
		cache.clone(),
		db.clone(),
		shutdown_rx.clone(),
	));

	info!("Listening on '{}'.", SOCKET.to_string());
	info!("Public url is on '{}'.", URL.as_str());

	// Create server
	let listener = tokio::net::TcpListener::bind(*SOCKET).await.unwrap();
	let server = axum::serve(
		listener,
		app.into_make_service_with_connect_info::<SocketAddr>(),
	)
	.with_graceful_shutdown(async move {
		if let Err(err) = shutdown_rx.changed().await {
			error!("Error receiving shutdown {err:?}");
		} else {
			info!("Http server shutting down gracefully");
		}
	});

	let server = tokio::spawn(server.into_future());

	// Listen to iterrupt or terminate signal to order a shutdown if either is triggered
	let mut s0 = signal(SignalKind::interrupt()).unwrap();
	let mut s1 = signal(SignalKind::terminate()).unwrap();
	tokio::select! {
		_ = s0.recv() => {
			info!("Received Interrupt, exiting.");
		}
		_ = s1.recv() => {
			info!("Received Terminate, exiting.");
		}
	}

	info!("Telling everyone to shutdown.");
	shutdown_tx.send(()).unwrap();

	info!("Waiting for everyone to shutdown.");
	let (_server_r, _backup_r) = join!(server, backup);

	info!("Everyone's shut down!");

	save_db(&db, true);

	cache.read().unwrap().save();
}
