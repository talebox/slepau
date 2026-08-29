use std::{sync::Arc, time::Duration};

use auth::validate::KP;
use axum::{
	Extension, Json, Router, error_handling::HandleErrorLayer, response::IntoResponse,
};
use common::{conf::Conf, node::Slepau};
use hyper::StatusCode;
use tokio::{sync::watch, task::JoinHandle};
use tower_governor::{
	GovernorLayer, governor::GovernorConfigBuilder, key_extractor::SmartIpKeyExtractor,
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

/// The status API, bound onto the shared `common::node` harness.
///
/// The raw-TCP accept loops (`:7000`/`:7001`) are bespoke — the harness
/// serves exactly one axum listener — so they arrive here as `tasks`, and
/// [`Slepau::run`] joins them once the HTTP side has drained. Nothing to
/// save, so the finish is a no-op.
pub async fn build(
	shutdown_rx: watch::Receiver<()>,
	tasks: Vec<JoinHandle<()>>,
) -> Slepau {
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
	Slepau::bind(Conf::of("lasna"), app, tasks, Box::new(|| {})).await
}
