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
use axum::{Router, error_handling::HandleErrorLayer, routing::get};
use common::{
	Cache,
	client_ip::ClientIpKey,
	conf::Conf,
	init::backup::spine_backup_service,
	node::Slepau,
	socket::{ResourceMessage, ResourceSender, SocketOpts},
	utils::{LockRecover, LockedAtomic, rate_limit},
};
use hyper::StatusCode;
use tokio::sync::{broadcast, watch};
use tower_governor::{GovernorLayer, governor::GovernorConfigBuilder};
use tower_http::timeout::TimeoutLayer;

use crate::{
	relay, socket,
	store::{self, Store},
};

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

/// Shared handler state: the store, the fanout the stream's pings ride,
/// and the shutdown the socket loop watches.
///
/// Boot-time singletons only. Who is asking stays a request extension
/// ([`auth::UserClaims`]) — that is what extensions are for, and it is the
/// one of these that differs per request.
#[derive(Clone)]
pub struct AppState {
	pub db: LockedAtomic<Store>,
	pub resource_tx: ResourceSender,
	pub shutdown_rx: watch::Receiver<()>,
}

/// zarci's routes, with no listener behind them.
///
/// Split out of [`build`] so the layer stack that actually serves — who
/// may pass and how often, in the order it is really mounted — is the one
/// the tests drive. A second router written for the tests would agree with
/// this one right up until it didn't.
pub fn router(state: AppState) -> Router {
	// The per-address limiter every slepau mounts, through the shared
	// helper: one request per 2 s with a burst of 5, and `RATE_LIMIT_FACTOR`
	// honoured, so the test lanes can turn it down like they do everywhere
	// else.
	let (period, burst) = rate_limit(2, 5);
	let governor_conf = Arc::new(
		GovernorConfigBuilder::default()
			.key_extractor(ClientIpKey)
			.per_millisecond(period)
			.burst_size(burst)
			.finish()
			.unwrap(),
	);

	Router::new()
		.route("/stream", get(socket::websocket_handler))
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		// Request limiter
		.layer(GovernorLayer::new(governor_conf))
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
				.concurrency_limit(100),
		)
		.with_state(state)
}

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();

	{
		// Check that keys exist
		lazy_static::initialize(&KP);
	}

	// The old `cache.json`, read once so the seal loop can seed its config
	// row from it on the first boot after an upgrade (docs/ram.md, D5).
	// Nothing writes it here any more.
	let cache = Arc::new(RwLock::new(Cache::init(conf)));
	// The spine (docs/persistence.md, step 2): redb is the truth once it
	// exists; a savefile (or pool head, or legacy backup) imports into it
	// exactly once. Every sale/inventory event is committed durably at ack
	// time — the 2-hour crash window is gone.
	let db = Arc::new(RwLock::new(store::spine::boot(conf)));

	let (resource_tx, _resource_rx) = broadcast::channel::<ResourceMessage>(16);

	// Where a cargo of facts that arrived from another box becomes this
	// box's log. Registered on the plane, unconditionally — who may write
	// this dataset is the record's runtime answer, and the fence is what
	// refuses what this box may not take, on this path as on every other.
	if let Some(plane) = common::node::Plane::current() {
		plane.register_intake(
			SERVICE,
			Arc::new(relay::Relay::new(db.clone(), resource_tx.clone())),
		);
	}

	let app = router(AppState {
		db: db.clone(),
		resource_tx,
		shutdown_rx: shutdown_rx.clone(),
	});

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
		Box::new(|| {
			// Nothing to do on the way out: every accepted write was already
			// committed durably, the tick's mark is a spine config row
			// (docs/ram.md, D5) and the seal loop cuts its free checkpoint
			// and seals last.
		}),
	)
	.await
}

#[cfg(test)]
mod tests {
	//! zarci's one door, against the router that actually serves.
	//!
	//! `/stream` used to take four `Extension`s. Dropping any one of the
	//! four `.layer(Extension(..))` lines that fed them compiled, booted,
	//! and answered 500 to the first person who opened the app — the
	//! cheapest class of bug, caught in the most expensive place. It is a
	//! compile error now; this pins the other half, that the door the
	//! layer stack really mounts is reached with its state in hand.

	use axum::body::Body;
	use hyper::Request;
	use tower::ServiceExt;

	use super::*;

	/// zarci's router, off the same function [`build`] calls.
	fn app() -> Router {
		let (_shutdown, shutdown_rx) = watch::channel(());
		router(AppState {
			db: Arc::new(RwLock::new(Store::default())),
			resource_tx: broadcast::channel::<ResourceMessage>(8).0,
			shutdown_rx,
		})
	}

	/// A request the way nginx hands one over. `x-real-ip` is not optional:
	/// the rate limiter's key extractor answers 500 without it, and a 500
	/// there would look exactly like the missing layer this pins against.
	fn req(uri: &str) -> Request<Body> {
		Request::builder()
			.uri(uri)
			.header("x-real-ip", "127.0.0.1")
			.body(Body::empty())
			.unwrap()
	}

	/// The socket door resolves everything it asks for and lands in the
	/// handler: 400 is `WebSocketUpgrade` refusing a plain GET, which only
	/// happens once every extractor before it has answered.
	#[tokio::test]
	async fn the_stream_door_is_reached_with_its_state() {
		let res = app().oneshot(req("/stream")).await.unwrap();
		assert_eq!(
			res.status(),
			StatusCode::BAD_REQUEST,
			"a plain GET is the upgrade's own refusal; 500 would mean a \
			 dependency never arrived"
		);
	}

	/// And the socket is the whole surface — zarci answers no REST. Said
	/// out loud because `ends.rs` is empty and stays that way: products
	/// move over `/stream`, so a route appearing here is a decision, not a
	/// tidy-up.
	#[tokio::test]
	async fn there_is_no_other_door() {
		let res = app().oneshot(req("/products")).await.unwrap();
		assert_eq!(res.status(), StatusCode::NOT_FOUND);
	}
}
