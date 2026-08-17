//! vreji, as a library.
//!
//! Everything that used to live in `main.rs` between the greeting and the
//! signal handler. `main.rs` is a shim over [`build`] and the `talebox`
//! bin calls the same function, so there is one copy of vreji's wiring.

use std::time::Duration;

use auth::validate::KP;
use axum::{error_handling::HandleErrorLayer, routing::get, Extension, Router};
use common::{conf::Conf, node::Slepau, sonnerie::compact_service};
use hyper::StatusCode;
use tokio::sync::watch;
use tower_http::timeout::TimeoutLayer;

use crate::{ends, safety};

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

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();
	common::sonnerie::init();

	{
		// Check that keys exist
		lazy_static::initialize(&KP);
	}

	// Build router
	let app = Router::new()
		.route("/{key}", get(ends::log_get))
		.route("/anything", get(ends::by_anything))
		.route("/ips", get(ends::by_ip))
		.route("/by_user", get(ends::by_user))
		.route("/keys", get(ends::keys))
		.route("/stats", get(ends::stats))
		// The new grammar (`docs/ui/vreji.md`, step 2). `query` and `series`
		// share window/group/period; `records` is the raw feed with a cursor.
		// The old endpoints above stay until step 4 retires them.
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

	let compact = tokio::spawn(compact_service(shutdown_rx.clone()));
	// The disk trend. vreji writes no records about other people's work —
	// but this one is nobody else's: it is the box's own free space, and
	// the screen that asks "am I running out" is the only thing that reads
	// it.
	let disk = tokio::spawn(safety::disk_service(shutdown_rx.clone()));

	Slepau::bind(conf, app, vec![compact, disk], Box::new(|| {})).await
}
