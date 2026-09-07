//! vreji, as a library.
//!
//! Everything that used to live in `main.rs` between the greeting and the
//! signal handler. `main.rs` is a shim over [`build`] and the `talebox`
//! bin calls the same function, so there is one copy of vreji's wiring.

use std::time::Duration;

use auth::validate::KP;
use axum::{Extension, Router, error_handling::HandleErrorLayer, routing::get};
use common::{
	conf::Conf,
	node::Slepau,
	sonnerie::{
		maintenance_service,
		retention::{Policy, Sweep},
	},
};
use hyper::StatusCode;
use tokio::sync::watch;
use tower_http::timeout::TimeoutLayer;

use crate::{ends, pulse, safety};

pub const SERVICE: &str = "vreji";
pub const GREETING: &str = "\
	Hi, I'm Vreji (record in Lojban) !\n\
	I log every activity.\n\
	\n\
	I'm a rusty HTTP slepau\n\
	that aims to be self contained.\n\
	\n\
	";

/// vreji's slice of the environment: `VREJI_SOCKET`, else `SOCKET`, …
///
/// It has no DB of its own; the records are sonnerie's, under the shared
/// `DB_PATH_LOG` — one log for the box, which is what the safety screen
/// needs it to be.
pub fn conf() -> &'static Conf { Conf::of(SERVICE) }

/// The one retention knob (docs/persistence.md, "Retention"):
/// `LOG_RETENTION_DAYS` (or `VREJI_LOG_RETENTION_DAYS`), unset or `0`
/// keeps every activity record forever — the default, because old
/// records are the ones people grep — and `N` keeps the last N days.
pub fn retention() -> Sweep {
	Sweep::vreji(Policy::window_days(Conf::var(
		SERVICE,
		"LOG_RETENTION_DAYS",
	)))
}

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();
	common::sonnerie::init();

	{
		// Check that keys exist
		lazy_static::initialize(&KP);
	}

	// Build router. Four endpoints, each pulling real weight
	// (`docs/ui/vreji.md`): `query` and `series` share the one
	// window/group/period grammar (counted vs aggregated), `records` is the
	// raw feed with its `before` cursor, `safety` the verdict.
	let app = Router::new()
		.route("/query", get(ends::query))
		.route("/series", get(ends::series))
		.route("/records", get(ends::records))
		.layer(axum::middleware::from_fn(auth::validate::flow::only_supers))
		// Deliberately outside `only_supers`: the safety screen is gated on
		// the `status:read` capability instead, so the read-only status
		// account can render the front door's one question without being an
		// admin. Admins short-circuit `can()`, so they still see it.
		.route("/safety", get(safety::safety))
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
				.layer(Extension(shutdown_rx.clone())), // .layer(Extension(resource_tx.clone())),
		);

	let compact = tokio::spawn(maintenance_service(retention(), shutdown_rx.clone()));
	// The disk trend. vreji writes no records about other people's work —
	// but this one is nobody else's: it is the box's own free space, and
	// the screen that asks "am I running out" is the only thing that reads
	// it.
	let disk = tokio::spawn(safety::disk_service(shutdown_rx.clone()));
	// The pulse. `read` answers the safety question when somebody asks;
	// this is the task that keeps asking, so a pool that turns red at three
	// in the morning is told rather than merely true (docs/notifications.md).
	let pulse = tokio::spawn(pulse::service(pulse::Clock::new(), shutdown_rx.clone()));

	Slepau::bind(conf, app, vec![compact, disk, pulse], Box::new(|| {})).await
}
