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
	conf::Conf,
	init::{backup::backup_service, save_db},
	node::Slepau,
	socket::{ResourceMessage, SocketOpts},
};
use hyper::StatusCode;
use tokio::sync::{broadcast, watch};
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
	// media is configured.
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

	let short_timeout = || {
		TimeoutLayer::with_status_code(
			StatusCode::REQUEST_TIMEOUT,
			std::time::Duration::from_secs(30),
		)
	};

	// Both spellings, like media: nginx and the front door strip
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
		// The proposal doors (docs/lanli.md, "Proposals"): list, evidence,
		// and the three state flips. Accept answers ops and executes
		// nothing — the caller runs them against media with their own token.
		// Beside them, the told doors and search — the asker's own token,
		// scoped to what they own.
		.merge(user_routes(""))
		.merge(user_routes("/lanli"))
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		.layer(
			tower::ServiceBuilder::new()
				.layer(axum::error_handling::HandleErrorLayer::new(|_| async {
					StatusCode::SERVICE_UNAVAILABLE
				}))
				.concurrency_limit(100)
				.layer(Extension(shutdown_rx.clone()))
				.layer(Extension(resource_tx.clone()))
				.layer(Extension(db.clone())),
		);

	Slepau::bind(
		conf,
		app,
		vec![sweeper, watcher, backup],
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
		.route(&format!("{prefix}/proposals"), get(ends::proposals))
		.route(
			&format!("{prefix}/proposals/reply"),
			post(ends::proposals_reply),
		)
		.route(
			&format!("{prefix}/proposals/accept"),
			post(ends::proposals_accept),
		)
		.route(
			&format!("{prefix}/proposals/dismiss"),
			post(ends::proposals_dismiss),
		)
		.route(
			&format!("{prefix}/proposals/undone"),
			post(ends::proposals_undone),
		)
		.route(
			&format!("{prefix}/proposals/undo"),
			post(ends::proposals_undo),
		)
		.route(
			&format!("{prefix}/proposals/seen"),
			post(ends::proposals_seen),
		)
		.route(
			&format!("{prefix}/proposals/{{id}}"),
			get(ends::proposal_why),
		)
		.route(&format!("{prefix}/left"), get(ends::left))
		.route(
			&format!("{prefix}/told"),
			get(ends::told_get).post(ends::told_post),
		)
		.route(&format!("{prefix}/told/{{id}}"), delete(ends::told_delete))
		.route(&format!("{prefix}/about"), get(ends::about))
		.route(&format!("{prefix}/search"), get(ends::search))
		.route(&format!("{prefix}/when"), post(ends::when))
		.layer((
			from_fn(auth::validate::flow::auth_required),
			short_timeout(),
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
