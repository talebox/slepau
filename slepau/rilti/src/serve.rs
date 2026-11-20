//! rilti, as a library — so the `talebox` bin can mount its router.
//!
//! The listening half of the library (`docs/rilti.md`). Slice 1 is the shelf,
//! slice 2 the playing — a play is a fact (`crate::play`), kept in the box's
//! own spine ([`crate::spine`]) and folded on read.

use std::{sync::Arc, time::Duration};

use axum::{
	Router,
	extract::DefaultBodyLimit,
	middleware::from_fn,
	routing::{get, post},
};
use common::{
	conf::Conf,
	node::Slepau,
	socket::{ResourceMessage, ResourceSender},
	utils::governor,
};
use hyper::StatusCode;
use tokio::sync::{broadcast, watch};
use tower_governor::GovernorLayer;
use tower_http::timeout::TimeoutLayer;

use crate::{ends, relay, spine};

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

/// Shared handler state: the play log's spine and the fanout a landed cargo
/// pings. Boot-time singletons only — who is asking stays a request extension
/// ([`auth::UserClaims`]).
#[derive(Clone)]
pub struct AppState {
	pub spine: Arc<spine::Spine>,
	pub resources: ResourceSender,
}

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
pub fn router(state: AppState) -> Router {
	// The per-address limiter every slepau mounts, through the shared helper:
	// one request per 2 s with a burst of 5, and `RATE_LIMIT_FACTOR` honoured,
	// so the test lanes can turn it down like they do everywhere else.
	let governor_conf = governor(2, 5);

	let app = Router::new()
		.route("/shelf", post(ends::shelf))
		.route("/played", post(ends::played))
		.route("/history", get(ends::history))
		.route("/suggest", post(ends::suggest))
		.route("/playlist", post(ends::playlist))
		.route("/playlists", get(ends::playlists))
		.layer(DefaultBodyLimit::max(SHELF_BODY))
		// Every door is a member's own: the shelf is a member's library drawn
		// back at them, a play is authored by the session, and a history is
		// the asker's — so the fence is a session, and a guest is refused
		// before the body is read. **Mounted before `authenticate`** because a
		// later `.layer` is the outer one: a fence added after it would run
		// first and refuse everybody, the cookie included.
		.layer(from_fn(auth::validate::flow::auth_required))
		.layer(from_fn(auth::validate::authenticate))
		.layer(GovernorLayer::new(governor_conf))
		.layer(TimeoutLayer::with_status_code(
			StatusCode::REQUEST_TIMEOUT,
			Duration::from_secs(30),
		))
		.with_state(state);
	common::serve::shed(app, None)
}

pub async fn build(_shutdown: watch::Receiver<()>) -> Slepau {
	// The play log's spine (`docs/rilti.md` §1): redb is the truth, and every
	// play is committed durably at ack time. A fresh box imports an empty log
	// once, then receives the family's plays over the union verb below.
	let spine = spine::boot(conf());

	let (resources, _resources_rx) = broadcast::channel::<ResourceMessage>(16);

	// Where a cargo of facts that arrived from another box becomes this box's
	// log. Registered unconditionally — who may write this dataset is the
	// record's runtime answer, and the fence is what refuses what this box may
	// not take, on this path as on every other.
	if let Some(plane) = common::node::Plane::current() {
		plane.register_intake(
			SERVICE,
			Arc::new(relay::Relay::new(spine.clone(), resources.clone())),
		);
	}

	// **No seal lane, deliberately**: rilti has no row table, so a checkpoint
	// would spool an empty world in front of every play the box holds. The
	// log's durability is the family's own replication and its cut is the
	// record's `history` word — rilti trims nothing (`crate::spine`'s header).
	Slepau::bind(
		conf(),
		router(AppState { spine, resources }),
		Vec::new(),
		Box::new(|| {}),
	)
	.await
}

#[cfg(test)]
mod tests {
	//! The door the layer stack really mounts, reached with its state in hand
	//! — the cheapest class of bug (a route added without its state) caught
	//! where it would surface.

	use axum::body::Body;
	use hyper::Request;
	use tower::ServiceExt;

	use super::*;

	fn app() -> Router {
		let dir = common::test_env::TmpDir::new("rilti_serve", "router");
		router(AppState {
			spine: spine::boot_at(&dir.join("rilti.spine.redb")),
			resources: broadcast::channel::<ResourceMessage>(4).0,
		})
	}

	fn req(method: &str, uri: &str) -> Request<Body> {
		Request::builder()
			.method(method)
			.uri(uri)
			.header("x-real-ip", "127.0.0.1")
			.body(Body::empty())
			.unwrap()
	}

	/// No cookie, no session: every door answers the same refusal rather than
	/// 404ing (which would mean the route is gone) or 500ing (which would mean
	/// the state never arrived).
	#[tokio::test]
	async fn every_door_refuses_the_logged_out_world() {
		for (method, uri) in [
			("POST", "/shelf"),
			("POST", "/played"),
			("GET", "/history"),
			("POST", "/suggest"),
			("POST", "/playlist"),
			("GET", "/playlists"),
		] {
			let res = app().oneshot(req(method, uri)).await.unwrap();
			assert_eq!(res.status(), StatusCode::FORBIDDEN, "{method} {uri}");
		}
	}
}
