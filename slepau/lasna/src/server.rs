use std::{future::IntoFuture, net::SocketAddr, sync::Arc, time::Duration};

use auth::validate::KP;
use axum::{
	error_handling::HandleErrorLayer, response::IntoResponse, Extension, Json, Router,
};
use common::conf::Conf;
use hyper::StatusCode;
use log::{error, info};
use tower_governor::{
	governor::GovernorConfigBuilder, key_extractor::SmartIpKeyExtractor, GovernorLayer,
};
use tower_http::timeout::TimeoutLayer;

use crate::DEVICE_CONNECTIONS;

async fn get_devices() -> impl IntoResponse {
	Json(
		DEVICE_CONNECTIONS
			.read()
			.await
			.keys()
			.copied()
			.collect::<Vec<_>>(),
	)
}
// async fn get_device(Path(device_id): Path<DeviceId>) -> impl IntoResponse {
// 	Json(DEVICE_CONNECTIONS.read().await.get(&device_id).is_some())
// }

pub async fn spawn_server(mut shutdown_rx: tokio::sync::watch::Receiver<()>) {
	{
		// Check that keys exist
		lazy_static::initialize(&KP);
	}

	let governor_conf = Arc::new(
		GovernorConfigBuilder::default()
			.key_extractor(SmartIpKeyExtractor)
			.per_second(2)
			.burst_size(5)
			.finish()
			.unwrap(),
	);

	// Build router
	let app = Router::new()
		.route("/", axum::routing::get(get_devices))
		.layer(axum::middleware::from_fn(auth::validate::flow::only_supers))
		// .route("/:device_id", axum::routing::get(get_device))
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		// The request limiter :)
		.layer(GovernorLayer::new(governor_conf.clone()))
		// .fallback_service(static_routes())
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
				.layer(Extension(shutdown_rx.clone())),
		);

	// lasna is the tunnel daemon, not a slepau the `talebox` bin carries
	// (see `slepau/talebox`'s docs), but it reads its socket the same way:
	// `LASNA_SOCKET`, else `SOCKET`.
	let conf = Conf::of("lasna");
	info!("Listening on '{}'.", conf.socket);
	info!("Public url is on '{}'.", conf.url);

	// Create server
	let listener = tokio::net::TcpListener::bind(conf.socket).await.unwrap();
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

	server.into_future().await.ok();
}
