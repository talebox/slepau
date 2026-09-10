//! progra, as a library.
//!
//! `main.rs` is a shim over [`build`] and the `talebox` bin calls the same
//! function once progra is wired in, so there is one copy of progra's
//! wiring. No static serving and no CORS here: nginx (or the node's own
//! front door) serves the web dist and terminates the doors — a slepau
//! answers its API and nothing else.

use std::{
	sync::{Arc, RwLock},
	time::Duration,
};

use axum::{
	Extension, Router,
	error_handling::HandleErrorLayer,
	extract::DefaultBodyLimit,
	middleware::from_fn,
	routing::{get, post},
};
use common::{
	Cache,
	conf::Conf,
	init::{backup::backup_service, save_db},
	node::Slepau,
	utils::LockRecover,
};
use hyper::StatusCode;
use log::warn;
use tokio::sync::watch;
use tower_http::timeout::TimeoutLayer;

use crate::{anchor::Anchor, db, ends};

pub const SERVICE: &str = "progra";
pub const GREETING: &str = "\
	Hey, I'm Progra!\n\
	I keep your repos safe: refs here, bundles in the anchor.\n\
	\n\
	I'm a rusty HTTP slepau\n\
	that aims to be self contained.\n\
	\n\
	Cookie `auth` tells me who you are 😉\n\
	\n\
	";

/// progra's slice of the environment: `PROGRA_DB_PATH`, else `DB_PATH`, …
pub fn conf() -> &'static Conf { Conf::of(SERVICE) }

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();

	let anchor = Anchor::from_env();
	if anchor.is_none() {
		warn!("No KURJI_URL/KURJI_SOCKET; bundles have nowhere to live, pushes will refuse.");
	}

	let cache = Arc::new(RwLock::new(Cache::init(conf)));
	let db = Arc::new(RwLock::new(common::init::init::<db::DB>(conf).await));

	// Bundles are big and slow like kurji's uploads; nginx caps bodies at
	// 200M and axum's own 2MB default would refuse them before us. The
	// meta doors stay short.
	let bundle_limits = || {
		(
			DefaultBodyLimit::max(200 * 1024 * 1024),
			TimeoutLayer::with_status_code(
				StatusCode::REQUEST_TIMEOUT,
				Duration::from_secs(600),
			),
		)
	};
	let short_timeout = || {
		TimeoutLayer::with_status_code(StatusCode::REQUEST_TIMEOUT, Duration::from_secs(30))
	};

	// Both spellings, like kurji: nginx and the front door strip
	// `/progra/`, a direct dev port doesn't.
	let app = Router::new()
		.route(
			"/repos",
			get(ends::repos_list)
				.post(ends::repos_post)
				.layer(short_timeout()),
		)
		.route(
			"/progra/repos",
			get(ends::repos_list)
				.post(ends::repos_post)
				.layer(short_timeout()),
		)
		// The ingest's one call: create-or-match by name/remote, then push
		.route(
			"/repos/bundle",
			post(ends::bundle_push).layer(bundle_limits()),
		)
		.route(
			"/progra/repos/bundle",
			post(ends::bundle_push).layer(bundle_limits()),
		)
		.route("/repos/{id}", get(ends::repo_get).layer(short_timeout()))
		.route(
			"/progra/repos/{id}",
			get(ends::repo_get).layer(short_timeout()),
		)
		.route(
			"/repos/{id}/bundle",
			get(ends::bundle_get)
				.post(ends::bundle_post)
				.layer(bundle_limits()),
		)
		.route(
			"/progra/repos/{id}/bundle",
			get(ends::bundle_get)
				.post(ends::bundle_post)
				.layer(bundle_limits()),
		)
		// Every route: progra has no public face — whose repos load is
		// decided by who is asking.
		.layer(from_fn(auth::validate::authenticate))
		.layer(
			tower::ServiceBuilder::new()
				.layer(HandleErrorLayer::new(|_| async {
					StatusCode::SERVICE_UNAVAILABLE
				}))
				.concurrency_limit(100)
				.layer(Extension(shutdown_rx.clone()))
				.layer(Extension(db.clone()))
				.layer(Extension(anchor)),
		);

	// Backup service
	let backup = tokio::spawn(backup_service(
		conf,
		cache.clone(),
		db.clone(),
		shutdown_rx.clone(),
	));

	Slepau::bind(
		conf,
		app,
		vec![backup],
		Box::new(move || {
			save_db(conf, &db, true);
			cache.rlock().save(conf);
		}),
	)
	.await
}
