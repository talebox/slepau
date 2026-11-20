//! rilti, as a library — so the `talebox` bin can mount its router.
//!
//! The listening half of the library (`docs/rilti.md`). Slice 1 is the shelf:
//! one door, a pure grouping, and nothing stored.

use std::time::Duration;

use axum::{Router, extract::DefaultBodyLimit, routing::post};
use common::{conf::Conf, node::Slepau, utils::governor};
use hyper::StatusCode;
use tokio::sync::watch;
use tower_governor::GovernorLayer;
use tower_http::timeout::TimeoutLayer;

use crate::ends;

pub const SERVICE: &str = "rilti";

pub const GREETING: &str = "\
	Hi, I'm Rilti 🎧!\n\
	The listening half of the library.\n\
	\n\
	I'm a rusty HTTP slepau\n\
	that aims to be self contained.\n\
	\n\
	Cookie `auth` tells me who you are 😉\n\
	\n\
	";

/// rilti's slice of the environment: `RILTI_SOCKET`, else `SOCKET` — the url
/// to it. The box's *paths* are its home's ([`common::home`]) and are not an
/// environment's to name.
pub fn conf() -> &'static Conf { Conf::of(SERVICE) }

/// The most one shelf ask may weigh: a library's audio rows arrive together,
/// because a grouping cannot span two pages, so the body is the whole
/// collection's rows rather than axum's 2 MiB default. `config/routes.toml`
/// carries the same number for nginx (`max_body`), or the proxy would be the
/// one to refuse it.
const SHELF_BODY: usize = 20 * 1024 * 1024;

/// rilti's routes, with no listener behind them.
///
/// Split out of [`build`] so the layer stack that actually serves is the one
/// the tests drive — read outermost first, it is the house's: how long, how
/// often, who is asking, then who must be signed in. A second router written
/// for the tests would agree with this one right up until it didn't.
pub fn router() -> Router {
	// The per-address limiter every slepau mounts, through the shared helper:
	// one request per 2 s with a burst of 5, and `RATE_LIMIT_FACTOR` honoured,
	// so the test lanes can turn it down like they do everywhere else.
	let governor_conf = governor(2, 5);

	let app = Router::new()
		.route("/shelf", post(ends::shelf))
		.layer(DefaultBodyLimit::max(SHELF_BODY))
		// The shelf is a member's own library drawn back at them, and rilti
		// holds no corpus to scope it against — kurji scoped the rows. So the
		// door's one fence is a session, and a guest is refused before the
		// body is read. **Mounted before `authenticate`** because a later
		// `.layer` is the outer one: a fence added after it would run first and
		// refuse everybody, the cookie included.
		.layer(axum::middleware::from_fn(
			auth::validate::flow::auth_required,
		))
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		.layer(GovernorLayer::new(governor_conf))
		.layer(TimeoutLayer::with_status_code(
			StatusCode::REQUEST_TIMEOUT,
			Duration::from_secs(30),
		));
	common::serve::shed(app, None)
}

pub async fn build(_shutdown: watch::Receiver<()>) -> Slepau {
	Slepau::bind(conf(), router(), Vec::new(), Box::new(|| {})).await
}
