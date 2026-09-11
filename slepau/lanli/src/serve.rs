//! lanli, as a library.
//!
//! `main.rs` is a shim over [`build`] and the `talebox` bin will call the
//! same function when the librarian is wired in, so there is one copy of
//! lanli's wiring. No static serving and no CORS: a slepau answers its
//! API and nothing else.

use std::sync::{Arc, RwLock};

use axum::{
	Router,
	extract::FromRef,
	middleware::from_fn,
	routing::{delete, get, post},
};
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

use crate::{db, ends, relay, socket, sweep};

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

/// The boot-time singletons the doors reach for, handed to [`router`] as
/// one value instead of four layers.
///
/// The difference is *when you find out*: an `Extension` some refactor
/// stopped mounting is a 500 at whichever door a person opened first,
/// and a missing field here is a compile error. Only the singletons move
/// — `UserClaims` and the client's address are per-request values and
/// stay extractors, which is what extensions are for (`docs/ram.md`,
/// Part II's pins).
#[derive(Clone)]
pub struct AppState {
	/// Everything lanli derived and everything it was told, behind one
	/// lock — taken through [`crate::db::read_db`]/[`crate::db::write_db`],
	/// never a raw guard.
	pub db: LockedAtomic<db::DB>,
	/// The ping plane: a word landing re-requests the views that show it.
	pub resource_tx: ResourceSender,
	/// The leave signal a socket selects on, so a shutdown doesn't wait
	/// for whoever is still connected.
	pub shutdown_rx: watch::Receiver<()>,
}

/// **The table alone**, for the fourteen read doors that want nothing
/// else: a handler asking one thing shouldn't have to name four.
impl FromRef<AppState> for LockedAtomic<db::DB> {
	fn from_ref(state: &AppState) -> Self { state.db.clone() }
}

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();
	let (resource_tx, _resource_rx) = broadcast::channel::<ResourceMessage>(16);

	let cache = Arc::new(RwLock::new(Cache::init(conf)));
	// The spine is lanli's truth (`docs/family_services.md`, lanli): the old
	// format-7 savefile is deleted at boot, not read, and every write below
	// commits through redb before its door answers.
	let db = Arc::new(RwLock::new(db::spine::boot(conf)));

	// The librarian's two loops (docs/lanli.md, "The wire"): the sweep
	// derives, the watcher makes it prompt. Both idle politely when no
	// kurji is configured.
	let sweeper = tokio::spawn(sweep::sweep_service(
		db.clone(),
		resource_tx.clone(),
		shutdown_rx.clone(),
	));
	let watcher = tokio::spawn(sweep::watch_service(shutdown_rx.clone()));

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

	// The facts face (`docs/family_cutover.md` §3): the union lane finds
	// lanli's spine here and lands cargoes through it. Unconditionally, not
	// only on a box that owns the dataset — the record's answer is the
	// runtime lane's, and an intake registered off a doc read at build time
	// would stop folding the moment a flip made this box a member.
	if let Some(plane) = common::node::Plane::current() {
		plane.register_intake(
			SERVICE,
			Arc::new(relay::Relay::new(db.clone(), resource_tx.clone())),
		);
	}

	let app = router(AppState {
		db: db.clone(),
		resource_tx: resource_tx.clone(),
		shutdown_rx: shutdown_rx.clone(),
	});

	Slepau::bind(
		conf,
		app,
		vec![sweeper, watcher, backup],
		Box::new(move || {
			// Nothing to do on the way out: every accepted write was already
			// committed durably, the tick's mark is a spine config row
			// (docs/ram.md, D5) and the seal loop cuts its free checkpoint
			// and seals last.
		}),
	)
	.await
	// The ping plane: judged facets re-request views wherever they render.
	// Inert without a `common::node::Plane`, which is every dev binary.
	.with_resource(resource_tx, shutdown_rx)
}

/// lanli's routes, with no listener behind them.
///
/// Split out of [`build`] so the layer stack that actually serves — who
/// may pass, on which tier, under which timeout — is the one a test
/// drives. A second router written for the tests would agree with this
/// one right up until it didn't, and what it would disagree about is
/// whether a door is behind the gate.
pub fn router(state: AppState) -> Router {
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
	Router::new()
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
				.concurrency_limit(100),
		)
		.with_state(state)
}

/// The logged-in doors — proposals, told, about, search — once per spelling:
/// nginx and the front door strip `/lanli/`, a direct dev port doesn't.
/// All short.
fn user_routes(prefix: &str) -> Router<AppState> {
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
fn model_routes(prefix: &str) -> Router<AppState> {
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

#[cfg(test)]
mod tests {
	//! **The gate, against the router that actually serves.**
	//!
	//! Every answer lanli gives is scoped to what the asker owns
	//! (`docs/lanli.md`, seam 4), and that scoping holds only while every
	//! door sits behind `auth_required`. Nothing about the router enforces
	//! it: the doors are merged from three sub-routers in two spellings,
	//! each carrying its own gate, so a route hung on the outer chain
	//! instead of [`user_routes`] would still be authenticated — as
	//! `public` — and then answered. Until this, the only thing that could
	//! have caught that was the it-suite spawning the binary.

	use std::{
		collections::BTreeMap,
		net::SocketAddr,
		sync::{Arc, RwLock},
	};

	use axum::{body::Body, extract::ConnectInfo};
	use hyper::{Request, Response};
	use tower::ServiceExt;

	use super::*;
	use crate::db::{DB, Facts, b3};

	/// Every door lanli mounts, as `(method, path, body)` under a spelling.
	///
	/// `{b3}`, `{told}` and `{profile}` are filled in from the fixture: the
	/// three doors that name something have to name something real, or the
	/// handler's own "Nothing there." would be indistinguishable from a
	/// route that was never mounted. Everything else is asked in the shape
	/// that costs nothing — no model, no vreji record, no walk — because
	/// what is under test is the stack in front of the handler, not the
	/// handler.
	const DOORS: &[(&str, &str, &str)] = &[
		("GET", "/stream", ""),
		("GET", "/stats", ""),
		("GET", "/told", ""),
		("POST", "/told", "{}"),
		("DELETE", "/told/{told}", ""),
		("GET", "/about?b3={b3}", ""),
		("POST", "/guesses", "{}"),
		("GET", "/arrivals", ""),
		("GET", "/search", ""),
		("POST", "/resolve", "{}"),
		("POST", "/members", "{}"),
		("POST", "/closest", "{}"),
		("GET", "/anchors", ""),
		("POST", "/colours", "{}"),
		("GET", "/vocabulary", ""),
		("GET", "/marks", ""),
		("GET", "/devices", ""),
		("GET", "/profile", ""),
		("POST", "/profile", "{}"),
		("DELETE", "/profile/{profile}", ""),
		("POST", "/when", "{}"),
		("POST", "/correct", "{}"),
	];

	/// The two spellings every door answers on: nginx and the front door
	/// strip `/lanli/`, a direct dev port doesn't. Each is driven from the
	/// one list above, so a door that reaches only one of them is a fail
	/// rather than a page that works everywhere except behind nginx.
	const SPELLINGS: [&str; 2] = ["", "/lanli"];

	/// anna's one picture, one thing she said about it and one word about
	/// herself — per spelling, because the two `DELETE`s below really do
	/// take a row back and the second spelling must find its own.
	fn fixture() -> (LockedAtomic<DB>, [String; 2], [String; 2]) {
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert(b3("aa"), Facts {
			kind: "image".into(),
			name: "lake.jpg".into(),
			media: "id_a".into(),
			owners: ["anna".to_string()].into(),
			..Default::default()
		});
		db.replace_facts(facts);
		let told = [0, 1].map(|n| {
			db.tell("anna", &[b3("aa")], &format!("summer {n}"), 7 + n)
				.unwrap()
				.id
		});
		let profile = [0, 1].map(|n| {
			db.tell_profile("anna", &format!("I file by year {n}"), 7 + n)
				.unwrap()
				.id
		});
		(Arc::new(RwLock::new(db)), told, profile)
	}

	/// A member's own cookie — the session a login would set: box-signed
	/// under `talebox-session-v1` by the key [`crate::test_env`] installs,
	/// and verified against the record in force, exactly as
	/// `auth::session::resolve` reads it.
	fn cookie(user: &str) -> String { format!("auth={}", crate::test_env::token(user)) }

	/// One request, the way nginx hands one over.
	///
	/// A loopback `ConnectInfo` plus a distinct `x-real-ip` per call is not
	/// decoration: [`common::client_ip::ClientIpKey`] is what the limiter
	/// keys on and answers 500 without, and the whole door list is more
	/// requests than the relaxed tier's burst — one address for all of them
	/// would measure the token bucket instead of the gate.
	async fn ask(
		app: &Router,
		nth: usize,
		door: (&str, &str, &str),
		who: Option<&str>,
	) -> Response<Body> {
		let (method, path, body) = door;
		let mut req = Request::builder()
			.method(method)
			.uri(path)
			.header("content-type", "application/json")
			.header("x-real-ip", format!("10.{}.{}.1", nth / 250, nth % 250))
			.extension(ConnectInfo("127.0.0.1:9999".parse::<SocketAddr>().unwrap()));
		if let Some(cookie) = who {
			req = req.header("cookie", cookie);
		}
		app
			.clone()
			.oneshot(req.body(Body::from(body.to_string())).unwrap())
			.await
			.unwrap()
	}

	/// The door list against one live fixture, with `{…}` filled in.
	fn doors(
		spelling: &str,
		told: &str,
		profile: &str,
	) -> Vec<(&'static str, String, &'static str)> {
		DOORS
			.iter()
			.map(|(method, path, body)| {
				let path = path
					.replace("{b3}", b3("aa").hex().as_ref())
					.replace("{told}", told)
					.replace("{profile}", profile);
				(*method, format!("{spelling}{path}"), *body)
			})
			.collect()
	}

	/// **No door answers a stranger, in either spelling.**
	///
	/// The refusal is `auth_required`'s own 403, not a 404: a door that
	/// isn't mounted and a door that refuses look the same to a caller and
	/// must not look the same to this test, or a renamed route would pass
	/// it forever.
	#[tokio::test]
	async fn a_stranger_gets_no_door_in_either_spelling() {
		let (db, told, profile) = fixture();
		let (_shutdown, shutdown_rx) = watch::channel(());
		let app = router(AppState {
			db,
			resource_tx: broadcast::channel::<ResourceMessage>(8).0,
			shutdown_rx,
		});

		let mut nth = 0;
		for (i, spelling) in SPELLINGS.iter().enumerate() {
			for (method, path, body) in doors(spelling, &told[i], &profile[i]) {
				nth += 1;
				let status = ask(&app, nth, (method, &path, body), None).await.status();
				assert_eq!(
					status,
					StatusCode::FORBIDDEN,
					"{method} {path} answered a stranger"
				);
			}
		}
	}

	/// **…and every one of them opens for a member.**
	///
	/// The other half of the same claim, and the one that keeps the list
	/// above honest: a `404` here is a route this router doesn't mount, a
	/// `403` is a gate that refuses its own members, and a `500` is a
	/// dependency the layer stack forgot to hand the handler — which is
	/// the failure the whole typed-state lane exists to turn into a
	/// compile error.
	#[tokio::test]
	async fn a_member_reaches_every_door_in_either_spelling() {
		let (db, told, profile) = fixture();
		let (_shutdown, shutdown_rx) = watch::channel(());
		let app = router(AppState {
			db,
			resource_tx: broadcast::channel::<ResourceMessage>(8).0,
			shutdown_rx,
		});
		let anna = cookie("anna");

		let mut nth = 500;
		for (i, spelling) in SPELLINGS.iter().enumerate() {
			for (method, path, body) in doors(spelling, &told[i], &profile[i]) {
				nth += 1;
				let status = ask(&app, nth, (method, &path, body), Some(&anna))
					.await
					.status();
				assert!(
					!matches!(
						status,
						StatusCode::NOT_FOUND
							| StatusCode::FORBIDDEN
							| StatusCode::INTERNAL_SERVER_ERROR
					),
					"{method} {path} answered {status}"
				);
			}
		}
	}
}
