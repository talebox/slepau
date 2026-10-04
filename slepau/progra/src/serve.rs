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
	Router,
	error_handling::HandleErrorLayer,
	extract::{DefaultBodyLimit, FromRef},
	middleware::from_fn,
	routing::{get, post},
};
use common::{
	Cache,
	conf::Conf,
	init::backup::spine_backup_service,
	node::Slepau,
	socket::ResourceMessage,
	utils::{LockRecover, LockedAtomic},
};
use hyper::StatusCode;
use log::warn;
use tokio::sync::{broadcast, watch};
use tower_http::timeout::TimeoutLayer;

use crate::{anchor::Anchor, db, ends, relay};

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

/// Shared handler state: the repo index and the anchor its bundles' bytes
/// live in (`None` on a box with no kurji, which is why every door that
/// needs it says so rather than assuming).
///
/// Boot-time singletons only. Who is asking stays a request extension
/// ([`auth::UserClaims`]) — that is what extensions are for.
#[derive(Clone)]
pub struct AppState {
	pub db: LockedAtomic<db::DB>,
	pub anchor: Option<Anchor>,
}

/// Most doors want the index and nothing else; the bundle doors want the
/// anchor too. `FromRef` lets each ask for what it uses, so a handler's
/// signature still names its own dependencies.
impl FromRef<AppState> for LockedAtomic<db::DB> {
	fn from_ref(state: &AppState) -> Self { state.db.clone() }
}
impl FromRef<AppState> for Option<Anchor> {
	fn from_ref(state: &AppState) -> Self { state.anchor.clone() }
}

/// progra's routes, with no listener behind them.
///
/// Split out of [`build`] so the layer stack that actually serves — the
/// authenticate layer in front of every door, and the two body/timeout
/// budgets that tell a 200 MB bundle from a meta call — is the one the
/// tests drive. A second router written for the tests would agree with
/// this one right up until it didn't.
pub fn router(state: AppState) -> Router {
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

	// The read/meta doors (`GET`/`POST /repos`, `GET /repos/{id}`, `GET
	// /repos/{id}/bundle`) are the integration lane's contract for now: the
	// it-suite (`slepau/talebox/tests/it/anchor_blind_progra.rs`) drives them
	// and no web app does — dacru's ingest uses the other one, `POST
	// /repos/bundle`.
	// Both spellings, like kurji: nginx and the front door strip
	// `/progra/`, a direct dev port doesn't.
	Router::new()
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
				.concurrency_limit(100),
		)
		.with_state(state)
}

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();

	let anchor = Anchor::from_env();
	if anchor.is_none() {
		warn!("No KURJI_URL/KURJI_SOCKET; bundles have nowhere to live, pushes will refuse.");
	}

	// The seal loop's tick seed. Nothing is read off disk for it: an old
	// `cache.json` — the savefile era's spelling, which nothing writes here
	// any more — is not read, and the first boot after an upgrade simply
	// seals once more than a box that had already marked its tick
	// (`common::init::backup`).
	let cache = Arc::new(RwLock::new(Cache::default()));
	// The spine (docs/persistence.md, step 2): redb is the truth once it
	// exists; the savefile imports into it exactly once. Every repo and
	// every push is committed durably at ack time — the push is a fact, so
	// there is no second write to lose it.
	let db = Arc::new(RwLock::new(db::spine::boot(conf)));

	let (resource_tx, _resource_rx) = broadcast::channel::<ResourceMessage>(16);

	// Where a cargo of facts that arrived from another box becomes this
	// box's log. Registered unconditionally — who may write this dataset is
	// the record's runtime answer, and the fence is what refuses what this
	// box may not take, on this path as on every other.
	if let Some(plane) = common::node::Plane::current() {
		plane.register_intake(
			SERVICE,
			Arc::new(relay::Relay::new(db.clone(), resource_tx.clone())),
		);
	}

	let app = router(AppState {
		db: db.clone(),
		anchor,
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
			// Nothing to do on the way out: every accepted push was already
			// committed durably, the tick's mark is a spine config row
			// (docs/ram.md, D5) and the seal loop cuts its free checkpoint
			// and seals last.
		}),
	)
	.await
}

#[cfg(test)]
mod tests {
	//! Both spellings and the logged-out answer, against the router that
	//! actually serves.
	//!
	//! progra mounts every door twice — nginx and the front door strip
	//! `/progra/`, a direct dev port doesn't — so a route added to one
	//! list and forgotten in the other is a 404 that only shows up behind
	//! one of the two doors. And every door is a signed-in person's
	//! (`ends`' own first line), which is a `logged_in(&user_claims)?`
	//! each handler repeats: one that got left out looks like every other
	//! handler until a stranger reads somebody's repos.

	use axum::body::Body;
	use hyper::Request;
	use tower::ServiceExt;

	use super::*;

	/// progra's router, off the same function [`build`] calls. No anchor:
	/// a box with no kurji is a real configuration, and every door has to
	/// answer without one.
	fn app() -> Router {
		router(AppState {
			db: Arc::new(RwLock::new(db::DB::default())),
			anchor: None,
		})
	}

	/// Nobody is signed in, so every door answers 403 — the same 403,
	/// under both spellings. A 404 would mean the route table lost a
	/// spelling; a 401/500 would mean a door skipped `logged_in` and got
	/// as far as its own work.
	#[tokio::test]
	async fn every_door_answers_the_logged_out_world_the_same_way() {
		// `repos_post` reads a `Json<RepoIn>`, and an extractor answers
		// before the handler does — a bodiless POST is 415 and says nothing
		// about the gate. So the one door that wants a body gets one.
		let body = |method, uri: &str| match (method, uri.ends_with("/repos")) {
			("POST", true) => Some(r#"{"name":"notes"}"#),
			_ => None,
		};
		// A well-formed id nobody saved: `Path<RepoId>` refuses anything
		// that isn't a proquint with a 400 of its own, which is again not
		// the answer under test.
		let id = db::RepoId::default();
		for (method, uri) in [
			("GET", "/repos".to_string()),
			("POST", "/repos".to_string()),
			("POST", "/repos/bundle?name=notes".to_string()),
			("GET", format!("/repos/{id}")),
			("GET", format!("/repos/{id}/bundle")),
			("POST", format!("/repos/{id}/bundle")),
		] {
			for prefix in ["", "/progra"] {
				let uri = format!("{prefix}{uri}");
				let req = Request::builder()
					.method(method)
					.uri(&uri)
					// `ClientIp` refuses a request it can't place, and its
					// refusal is not the 403 this is looking for.
					.header("x-real-ip", "127.0.0.1");
				let req = match body(method, uri.as_str()) {
					Some(json) => req
						.header("content-type", "application/json")
						.body(Body::from(json))
						.unwrap(),
					None => req.body(Body::empty()).unwrap(),
				};
				let res = app().oneshot(req).await.unwrap();
				assert_eq!(
					res.status(),
					StatusCode::FORBIDDEN,
					"{method} {uri} — repos are somebody's"
				);
			}
		}
	}
}
