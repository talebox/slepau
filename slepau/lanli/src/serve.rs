//! lanli, as a library.
//!
//! `main.rs` is a shim over [`build`] and the `talebox` bin will call the
//! same function when the librarian is wired in, so there is one copy of
//! lanli's wiring. No static serving and no CORS: a slepau answers its
//! API and nothing else.

use std::sync::{Arc, RwLock};

use axum::{
	Extension, Router,
	middleware::from_fn,
	routing::{delete, get, post},
};
use common::{
	Cache,
	client_ip::ClientIpKey,
	conf::Conf,
	init::{backup::backup_service, save_db},
	node::Slepau,
	socket::{ResourceMessage, SocketOpts},
	utils::rate_limit,
};
use hyper::StatusCode;
use tokio::sync::{broadcast, watch};
use tower_governor::{GovernorLayer, governor::GovernorConfigBuilder};
use tower_http::timeout::TimeoutLayer;

use crate::{db, ends, socket, sweep};

pub const SERVICE: &str = "lanli";
pub const GREETING: &str = "\
	Hey, I'm Lanli!\n\
	I keep the attic feeling organized:\n\
	I read facts, never bytes, and answer with views.\n\
	\n\
	I'm a rusty HTTP slepau\n\
	that aims to be self contained.\n\
	\n\
	Cookie `auth` tells me who you are 😉\n\
	\n\
	";

/// lanli's slice of the environment: `LANLI_DB_PATH`, else `DB_PATH`, …
pub fn conf() -> &'static Conf { Conf::of(SERVICE) }

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();
	let (resource_tx, _resource_rx) = broadcast::channel::<ResourceMessage>(16);

	let cache = Arc::new(RwLock::new(Cache::init(conf)));
	let db = common::init::init::<db::DB>(conf).await;
	let db = Arc::new(RwLock::new(db));

	// The librarian's two loops (docs/lanli.md, "The wire"): the sweep
	// derives, the watcher makes it prompt. Both idle politely when no
	// kurji is configured.
	let sweeper = tokio::spawn(sweep::sweep_service(
		db.clone(),
		resource_tx.clone(),
		shutdown_rx.clone(),
	));
	let watcher = tokio::spawn(sweep::watch_service(shutdown_rx.clone()));

	// Backup service — the savefile pattern carries v1 (~40 MB at the
	// plausible corpus), and losing it is a re-sweep, never a loss.
	let backup = tokio::spawn(backup_service(
		conf,
		cache.clone(),
		db.clone(),
		shutdown_rx.clone(),
	));

	// The savefile's one hand (R11): the told doors mark, this writes.
	// `clear_poison` because [`crate::db::read_db`] carries on through a
	// poisoned lock — recovering the guard and then refusing to save would
	// keep the doors open and quietly stop writing down what people say.
	let saver = ends::Saver::new();
	let saving = tokio::spawn(ends::saver_service(
		saver.clone(),
		{
			let db = db.clone();
			Arc::new(move || save_db(conf, &db, true))
		},
		ends::SAVE_DEBOUNCE,
		shutdown_rx.clone(),
	));

	let short_timeout = || {
		TimeoutLayer::with_status_code(
			StatusCode::REQUEST_TIMEOUT,
			std::time::Duration::from_secs(30),
		)
	};

	// **The per-ip limiter** (R8), the same one chunk and auth carry. lanli
	// had none, behind a stack that was only a 503 handler, a concurrency
	// limit of 100 and a 30 s timeout — so one caller could hold a hundred
	// 30-second model reads at once, and `/search` and `/marks` amplify a
	// request into a walk of the corpus.
	//
	// Two tiers, auth's numbers: **strict** on the two doors that fan out
	// to the household model, which is the scarcest thing on the box and
	// the one a person spends one sentence at a time; **relaxed** on the
	// views, where a room legitimately asks several questions to paint one
	// screen. `RATE_LIMIT_FACTOR` lifts both for the test lanes.
	let (period, burst) = rate_limit(2, 5);
	let strict = Arc::new(
		GovernorConfigBuilder::default()
			.key_extractor(ClientIpKey)
			.per_millisecond(period)
			.burst_size(burst)
			.finish()
			.unwrap(),
	);
	let (period, burst) = rate_limit(5, 30);
	let relaxed = Arc::new(
		GovernorConfigBuilder::default()
			.key_extractor(ClientIpKey)
			.per_millisecond(period)
			.burst_size(burst)
			.finish()
			.unwrap(),
	);

	// Both spellings, like kurji: nginx and the front door strip
	// `/lanli/`, a direct dev port doesn't.
	let app = Router::new()
		.route(
			"/stream",
			get(socket::websocket_handler)
				.layer::<_, std::convert::Infallible>(from_fn(
					auth::validate::flow::auth_required,
				))
				.layer(short_timeout()),
		)
		.route(
			"/lanli/stream",
			get(socket::websocket_handler)
				.layer::<_, std::convert::Infallible>(from_fn(
					auth::validate::flow::auth_required,
				))
				.layer(short_timeout()),
		)
		.route(
			"/stats",
			get(ends::stats)
				.layer::<_, std::convert::Infallible>(from_fn(
					auth::validate::flow::auth_required,
				))
				.layer(short_timeout()),
		)
		.route(
			"/lanli/stats",
			get(ends::stats)
				.layer::<_, std::convert::Infallible>(from_fn(
					auth::validate::flow::auth_required,
				))
				.layer(short_timeout()),
		)
		// The told doors and search — the asker's own token, scoped to what
		// they own. The librarian never asks and never writes: no inbox
		// door lives here (docs/lanli.md, seam 4).
		.merge(user_routes(""))
		.merge(user_routes("/lanli"))
		.layer(GovernorLayer::new(relaxed))
		// The two that reach the model, on the strict tier.
		.merge(
			Router::new()
				.merge(model_routes(""))
				.merge(model_routes("/lanli"))
				.layer(GovernorLayer::new(strict)),
		)
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		.layer(
			tower::ServiceBuilder::new()
				.layer(axum::error_handling::HandleErrorLayer::new(|_| async {
					StatusCode::SERVICE_UNAVAILABLE
				}))
				.concurrency_limit(100)
				.layer(Extension(shutdown_rx.clone()))
				.layer(Extension(resource_tx.clone()))
				.layer(Extension(saver))
				.layer(Extension(db.clone())),
		);

	Slepau::bind(
		conf,
		app,
		vec![sweeper, watcher, backup, saving],
		Box::new(move || {
			save_db(conf, &db, true);
			cache.read().unwrap().save(conf);
		}),
	)
	.await
	// The ping plane: judged facets re-request views wherever they render.
	// Inert without a `common::node::Plane`, which is every dev binary.
	.with_resource(resource_tx, shutdown_rx)
}

/// The logged-in doors — proposals, told, about, search — once per spelling:
/// nginx and the front door strip `/lanli/`, a direct dev port doesn't.
/// All short.
fn user_routes(prefix: &str) -> Router {
	let short_timeout = || {
		TimeoutLayer::with_status_code(
			StatusCode::REQUEST_TIMEOUT,
			std::time::Duration::from_secs(30),
		)
	};
	Router::new()
		.route(
			&format!("{prefix}/told"),
			get(ends::told_get).post(ends::told_post),
		)
		.route(&format!("{prefix}/told/{{id}}"), delete(ends::told_delete))
		.route(&format!("{prefix}/about"), get(ends::about))
		.route(&format!("{prefix}/guesses"), post(ends::guesses))
		.route(&format!("{prefix}/arrivals"), get(ends::arrivals))
		.route(&format!("{prefix}/search"), get(ends::search))
		.route(&format!("{prefix}/resolve"), post(ends::resolve))
		.route(&format!("{prefix}/members"), post(ends::members))
		.route(&format!("{prefix}/closest"), post(ends::closest))
		.route(&format!("{prefix}/anchors"), get(ends::anchors))
		.route(&format!("{prefix}/colours"), post(ends::colours))
		.route(&format!("{prefix}/vocabulary"), get(ends::vocabulary))
		.route(&format!("{prefix}/marks"), get(ends::marks))
		.route(&format!("{prefix}/devices"), get(ends::devices))
		.route(
			&format!("{prefix}/profile"),
			get(ends::profile_get).post(ends::profile_post),
		)
		.route(
			&format!("{prefix}/profile/{{id}}"),
			delete(ends::profile_delete),
		)
		.layer((
			from_fn(auth::validate::flow::auth_required),
			short_timeout(),
		))
}

/// The two doors that fan out to the household model — `/when` reads a
/// sentence, `/correct` writes the word and then reads it. Split out of
/// [`user_routes`] for one reason: they are the only doors here whose
/// cost is somebody else's machine, so they carry the strict tier while
/// the views carry the relaxed one.
fn model_routes(prefix: &str) -> Router {
	Router::new()
		.route(&format!("{prefix}/when"), post(ends::when))
		.route(&format!("{prefix}/correct"), post(ends::correct))
		.layer((
			from_fn(auth::validate::flow::auth_required),
			TimeoutLayer::with_status_code(
				StatusCode::REQUEST_TIMEOUT,
				std::time::Duration::from_secs(30),
			),
		))
}

/// The socket options lanli's `/stream` runs with — plain text, and this
/// service's own durability.
pub fn socket_opts(user: &auth::UserClaims) -> SocketOpts {
	SocketOpts {
		conf: Some(conf()),
		valid: Some(auth::revoke::still_valid(user)),
		..Default::default()
	}
}
