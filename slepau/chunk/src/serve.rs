//! chunk, as a library.
//!
//! Everything that used to live in `main.rs` between the greeting and the
//! signal handler. `main.rs` is a shim over [`build`] and the `talebox`
//! bin calls the same function, so there is one copy of chunk's wiring.

use std::{
	path::PathBuf,
	sync::{Arc, Mutex, RwLock},
	time::Duration,
};

use auth::validate::KP;
use axum::{
	Extension, Router,
	error_handling::HandleErrorLayer,
	extract::FromRef,
	middleware::from_fn,
	routing::{get, post, put},
};
use client::journal::Journal;
use common::{
	Cache,
	client_ip::ClientIpKey,
	conf::Conf,
	fenced::{Fence, fence_writes},
	init::backup::spine_backup_service,
	node::Slepau,
	socket::{ResourceMessage, ResourceSender},
	stage::Stage,
	utils::{LockRecover, LockedAtomic, rate_limit},
};
use hyper::StatusCode;
use tokio::sync::{broadcast, watch};
use tower_governor::{GovernorLayer, governor::GovernorConfigBuilder};
use tower_http::timeout::TimeoutLayer;

use crate::{claims, db, ends, relay, socket, socket::Staging};

pub const SERVICE: &str = "chunk";
pub const GREETING: &str = "\
	Hi, I'm Chunk ⚙🔭!\n\
	I'll help you organize yourself.\n\
	\n\
	I'm a rusty HTTP slepau\n\
	that aims to be self contained.\n\
	\n\
	Cookie `auth` tells me who you are 😉\n\
	\n\
	";

/// chunk's slice of the environment: `CHUNK_DB_PATH`, else `DB_PATH`, …
pub fn conf() -> &'static Conf { Conf::of(SERVICE) }

/// Shared handler state: the DB, the fanout the edit pings ride, the
/// shutdown the socket loop watches, the [`Fence`] both doors ask, and —
/// on the one box in a glovebox — the journal a staged write lands in.
///
/// Boot-time singletons only. Who is asking ([`auth::UserClaims`]) and
/// where from ([`common::client_ip::ClientIp`]) stay request extensions;
/// that is what extensions are for.
#[derive(Clone)]
pub struct AppState {
	pub db: LockedAtomic<db::DB>,
	pub resource_tx: ResourceSender,
	pub shutdown_rx: watch::Receiver<()>,
	pub fence: Fence,
	pub staging: Staging,
}

/// Most doors want the DB alone, three of them also want the fanout, and
/// the socket wants everything. `FromRef` lets each ask for what it uses,
/// so a handler's signature still names its own dependencies.
impl FromRef<AppState> for LockedAtomic<db::DB> {
	fn from_ref(state: &AppState) -> Self { state.db.clone() }
}
impl FromRef<AppState> for ResourceSender {
	fn from_ref(state: &AppState) -> Self { state.resource_tx.clone() }
}

/// chunk's routes, with no listener behind them.
///
/// Split out of [`build`] so the layer stack that actually serves — fence
/// included, in the order it is really mounted — can be exercised by a
/// test. A second router written for the tests would agree with this one
/// right up until it didn't.
pub fn router(state: AppState) -> Router {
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
		.route("/search/{term}", get(ends::search_get))
		.route("/search", post(ends::search_post))
		// The home island's conflicts strip: the caller's own live count, from
		// the service that owns the inbox. See `ends::conflicts_get` for the
		// vreji-record count this replaces, and the three ways it was wrong.
		.route("/conflicts", get(ends::conflicts_get))
		// The standing answer to "is delete-safety on here?" — `status:read`,
		// the same gate and the same shape as auth's own `/status`. A box
		// with no kurji keeps no reference registry, which is a legitimate
		// configuration and used to be indistinguishable from a mis-wired
		// one; see `ends::status_get`.
		.route("/status", get(ends::status_get))
		// "Download my data": promise 9's self-service half. Here rather than
		// behind an admin gate on purpose — the exit hatch is a personal right,
		// and the read scope it exports is the one this service already owns.
		.route("/export", get(ends::export))
		// Undo's window (`db::history`): a note's steps back, and the trash
		.route("/history/{id}", get(ends::history_get))
		.route("/trash", get(ends::trash_get))
		// ONLY if NOT public ^
		.route_layer(from_fn(auth::validate::flow::auth_required))
		// One step's value, and — a write, so fenced like `/chunks` — its
		// restore
		.route(
			"/history/{id}/{n}",
			get(ends::history_step_get)
				.post(ends::history_restore)
				.layer(from_fn(auth::validate::flow::auth_required))
				.layer(from_fn(fence_writes)),
		)
		// `/chunks` carries its own copy of that gate rather than joining the
		// `route_layer` above, because the fence has to sit *outside* it, and
		// the fence cannot go on the router: `/search` is a read that arrives
		// as a POST, and a fenced node's whole job is to keep serving reads.
		//
		// Outside, because a node that no longer holds the pen refuses this
		// write whoever is asking, and the refusal names where the pen went so
		// the app retries at the right door by itself — that is what makes a
		// flip's RTO the doc's propagation time. It tells an anonymous caller
		// the owner's addresses, which the front door already resolves for
		// anyone (`/x/{prefix-id}`).
		.route(
			"/chunks",
			put(ends::chunks_put)
				.delete(ends::chunks_del)
				.layer(from_fn(auth::validate::flow::auth_required))
				.layer(from_fn(fence_writes)),
		)
		.route("/chunks/{id}", get(ends::chunks_get_id))
		.route("/stream", get(socket::websocket_handler))
		// // ONLY GET if public ^
		// .route_layer(from_fn(auth::validate::flow::public_only_get))
		.route("/page/{id}", get(ends::page_get_id))
		.layer(axum::middleware::from_fn(auth::validate::authenticate))
		// Request limiter
		.layer(GovernorLayer::new(governor_conf.clone()))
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
				.concurrency_limit(100)
				// **The one extension left, and it is not chunk's to move.**
				// `fence_writes` above is `common`'s, and its signature reads
				// `Option<Extension<Fence>>` on purpose: a service not yet
				// wired into a federation has no fence and must keep working.
				// So a router that stopped handing it one would not fail — it
				// would quietly stop fencing, and a node that no longer holds
				// the pen would start taking writes. Handed from the very
				// field the socket half reads (`AppState::fence`), so the two
				// doors cannot answer out of two `Fence`s; when `common`
				// grows a state-aware twin this line goes with it.
				.layer(Extension(state.fence.clone())),
		)
		.with_state(state)
}

/// `<db dir>/stage/` — beside the DB, because the two are the same
/// campsite's state and a human moving one has to move the other.
fn stage_dir(conf: &Conf) -> PathBuf {
	PathBuf::from(&conf.db_path)
		.parent()
		.unwrap_or_else(|| std::path::Path::new("."))
		.join("stage")
}

/// Shared-stage mode, if a human elected it: the journal that makes the
/// fence's posture honest.
///
/// **The posture is not read here.** It arrives on the [`Fence`] the node's
/// plane handed over (`common::node::Plane::fence`), already carrying the
/// wire's knowledge of who is down — which is the half a service cannot
/// supply and the half that decides whether a stage stages anything at all.
/// Reading `TALEBOX_STAGE` a second time here would be a second answer to
/// "is this box a stage", and the one they disagreed about would be the
/// write that got through.
///
/// **The journal is a precondition, not a companion.** A stage whose
/// journal won't open is not a stage that stages a little less carefully;
/// it is a box accepting writes it cannot replay. So a failure here turns
/// the stage *off* — the one thing this service still gets to say about the
/// posture — and says why, and it goes back to being an ordinary fenced
/// replica: refusing foreign writes and telling clients where the pen went,
/// which is a bad week at a campsite and not a lost note.
fn staging(conf: &Conf, fence: Fence) -> (Fence, Staging) {
	if !fence.stage().enabled() {
		return (fence, None);
	}
	let dir = stage_dir(conf);
	match Journal::open(&dir) {
		Ok(journal) => {
			log::warn!(
				"[{}] Shared stage: writes for owners this box can't reach are held \
				 in '{}' and replayed on reconnect. They are acked provisional, \
				 never durable.",
				conf.service,
				dir.display()
			);
			let journal = Arc::new(Mutex::new(journal));
			// The node's wire is the only thing that learns an owner has come
			// back, and it can't name this type any more than this service can
			// name the wire's. So the journal is handed to the plane the two of
			// them share, and `talebox::fed`'s down-sweep drains it from there.
			if let Some(plane) = common::node::Plane::current() {
				plane.register_stage(conf.service, journal.clone());
			}
			(fence, Some(journal))
		},
		Err(err) => {
			log::error!(
				"[{}] Shared stage is OFF: its journal at '{}' wouldn't open ({err}). \
				 This box will refuse foreign writes rather than take writes it \
				 can't replay.",
				conf.service,
				dir.display()
			);
			(fence.with_stage(Stage::off()), None)
		},
	}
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
	// The spine is chunk's truth (docs/persistence.md, step 3): first boot
	// runs the old recovery ladder — savefile, pool head (envelope-aware),
	// legacy backups — and imports it exactly once. Every mutation is
	// committed durably at ack time, so a stale db.json can never outrank
	// a newer pool head again: the ladder only runs pre-import.
	let db = Arc::new(RwLock::new(db::spine::boot(conf)));

	let (resource_tx, _resource_rx) = broadcast::channel::<ResourceMessage>(128);

	// The pusher rides the same fanout the sockets do: a ping that names
	// users is news for people, and a phone in a pocket has no socket to
	// hear it on (`common::push`). One subscriber per service process —
	// here and not in `Slepau::with_resource`, or the one binary would
	// register a second one on this very channel and wake twice.
	common::push::subscribe(resource_tx.clone());

	// Where an entry that arrived in somebody's pocket becomes a write. Same
	// reason the stage journal is registered on the plane rather than kept
	// here: the thing that *receives* a union is the node's door, and the
	// door cannot name this service's DB any more than this service can name
	// the door's router.
	//
	// Unconditionally, not only on a box that owns the dataset — who holds a
	// pen is the doc's runtime answer, and an intake registered off a doc
	// read at build time would stop taking relayed writes the moment a flip
	// made this box the owner. The fence is what refuses a write this box may
	// not take, on this path as on every other.
	if let Some(plane) = common::node::Plane::current() {
		plane.register_intake(
			SERVICE,
			Arc::new(relay::Relay::new(db.clone(), resource_tx.clone())),
		);
	}

	// The stage rides on the fence: three answers where there were two, off
	// the same doc, the same node name and the same wire. See
	// `common::stage` and `common::node::Plane::fence`.
	let (fence, journal) = staging(conf, common::node::fence(conf));
	let app = router(AppState {
		db: db.clone(),
		resource_tx: resource_tx.clone(),
		shutdown_rx: shutdown_rx.clone(),
		fence,
		staging: journal,
	});

	// The seal lane: checkpoint + ops-since into the pool, debounced on
	// `notify_saved` — chunk notifies per write, so the household RPO is
	// the debounce, not a 2-hour timer. No plaintext dumps — the spine is
	// write-through, so there is nothing to save on a timer anymore.
	let spine = db::read(&db).spine().expect("boot attached the spine");
	let backup = tokio::spawn(spine_backup_service(
		conf,
		cache.clone(),
		spine,
		shutdown_rx.clone(),
	));

	// The claims reconciler: kurji's reference registry learns what notes
	// reference, off the same pings the apps react to. See `crate::claims`.
	let claims = tokio::spawn(claims::claims_service(
		db.clone(),
		resource_tx.subscribe(),
		shutdown_rx.clone(),
	));

	Slepau::bind(
		conf,
		app,
		vec![backup, claims],
		Box::new(|| {
			// Nothing to do on the way out: every accepted write was already
			// committed durably, the tick's mark is a spine config row
			// (docs/ram.md, D5) and the seal loop cuts its free checkpoint
			// and seals last.
		}),
	)
	.await
	// The ping plane: a chunk saved on another node re-requests a view
	// here, and one saved here re-requests one there. Inert without a
	// `common::node::Plane`, which is every dev binary.
	.with_resource(resource_tx, shutdown_rx)
}

#[cfg(test)]
mod tests {
	//! The fence, against the router that actually serves.
	//!
	//! `common::fenced` pins the decision; these pin the *mounting* — that
	//! chunk's own layer stack reaches it, that the socket half reads the
	//! same [`Fence`] the HTTP half does, and that neither of the two reads
	//! that look like writes gets caught in it.

	use std::path::{Path, PathBuf};

	use axum::body::Body;
	use common::{
		federation::{BoxEntry, DatasetEntry, Doc, Fed, Write},
		fenced::Fenced,
		socket::SocketMessage,
	};
	use hyper::Request;
	use pool::release::RootKey;
	use tower::ServiceExt;

	use super::*;

	fn root() -> RootKey { RootKey::from_bytes([7u8; 32]) }

	fn tmp(what: &str) -> PathBuf {
		let dir =
			std::env::temp_dir().join(format!("chunk_fence_{}_{what}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		dir
	}

	/// The flip, as a doc: this box is north, and `<north>/chunk` has just
	/// been handed to south. Returns the fence north is left holding.
	fn flipped(dir: &Path) -> (Fence, String) {
		let (north, south) = (Doc::node_name(&[1u8; 32]), Doc::node_name(&[2u8; 32]));
		let mut doc = Doc::bootstrap(&north, [1u8; 32], "north");
		doc.boxes.insert(south.clone(), BoxEntry {
			key: [2u8; 32],
			household: "south".into(),
			share: 1,
			at: vec!["https://south.example:4000".into()],
			root: false,
			blind: false,
			mobile: false,
			pin: vec![],
		});
		doc.datasets.insert(format!("{north}/chunk"), DatasetEntry {
			write: Some(Write::Boxes(vec![south.clone()])),
			..Default::default()
		});
		let fed = Arc::new(Fed::open(dir, root().public()).unwrap().as_node([1u8; 32]));
		fed.sign(&root(), &doc).unwrap();
		(Fence::of(fed, format!("{north}/chunk")), south)
	}

	/// chunk's router, off the same function `build` calls.
	fn app(fence: Fence) -> Router {
		crate::test_env::log_db();
		let (_shutdown, shutdown_rx) = watch::channel(());
		router(AppState {
			db: Arc::new(RwLock::new(db::DB::default())),
			resource_tx: broadcast::channel::<ResourceMessage>(8).0,
			shutdown_rx,
			fence,
			staging: None,
		})
	}

	/// A journaled write, the way the app's journal sends one over the
	/// socket. Only the `value` matters to the fence — that is the
	/// protocol's own "this sets something".
	fn socket_write() -> SocketMessage {
		SocketMessage {
			resource: "chunks/babab-babab/value".into(),
			value: Some("# Notes\n".into()),
			..Default::default()
		}
	}

	/// A request the way nginx hands one over. `x-real-ip` is not optional:
	/// the rate limiter's key extractor answers 500 without it, and a 500 is
	/// not the fence's 409 — which would make every `assert_ne!` below pass
	/// for the wrong reason.
	fn req(method: &str, uri: &str) -> Request<Body> {
		Request::builder()
			.method(method)
			.uri(uri)
			.header("x-real-ip", "127.0.0.1")
			.body(Body::empty())
			.unwrap()
	}

	async fn status_of(app: Router, method: &str, uri: &str) -> StatusCode {
		app.oneshot(req(method, uri)).await.unwrap().status()
	}

	#[tokio::test]
	async fn the_two_doors_refuse_a_fenced_write_identically() {
		let dir = tmp("doors");
		let (fence, south) = flipped(&dir);

		// The socket door — the very `Fence` the router hands
		// `websocket_handler` through its `Extension`.
		let socket = fence.check_socket(&socket_write()).unwrap_err();

		// The HTTP door, through chunk's own layer stack.
		let res = app(fence).oneshot(req("PUT", "/chunks")).await.unwrap();
		assert_eq!(res.status(), StatusCode::CONFLICT);
		let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
			.await
			.unwrap();
		let http: Fenced = serde_json::from_slice(&bytes).unwrap();

		assert_eq!(
			http, socket,
			"two guards would eventually disagree, and the one they disagreed \
			 about would be the write that got through"
		);
		assert_eq!(http.owner, south);
		assert_eq!(http.addrs, vec!["https://south.example:4000".to_string()]);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn a_fenced_node_still_serves_every_read() {
		let dir = tmp("reads");
		let (fence, _) = flipped(&dir);
		fence
			.check_socket(&SocketMessage {
				resource: "views/notes".into(),
				..Default::default()
			})
			.expect("a socket read is served");

		// `auth_required` answers these (nothing here carries a token), which
		// is the point: whatever they are, they are not the fence's 409.
		// `/search` is the one that matters — a read that arrives as a POST,
		// and the reason the fence is mounted per route rather than on the
		// whole router.
		for (method, uri) in [
			("POST", "/search"),
			("GET", "/search/notes"),
			("GET", "/chunks/babab-babab"),
			("GET", "/page/babab-babab"),
		] {
			assert_ne!(
				status_of(app(fence.clone()), method, uri).await,
				StatusCode::CONFLICT,
				"{method} {uri} is a read; refusing it would turn a routing \
				 change into an outage"
			);
		}
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn an_owner_is_refused_neither_door() {
		let dir = tmp("owner");
		let north = Doc::node_name(&[1u8; 32]);
		// A record needs one box anyone can dial; north is this family's.
		let doc = Doc::bootstrap_at(&north, [1u8; 32], "north", vec![
			"https://north.example:4000".into(),
		]);
		let fed = Arc::new(Fed::open(&dir, root().public()).unwrap().as_node([1u8; 32]));
		fed.sign(&root(), &doc).unwrap();
		let fence = Fence::of(fed, format!("{north}/chunk"));

		fence.check_socket(&socket_write()).unwrap();
		assert_ne!(
			status_of(app(fence), "PUT", "/chunks").await,
			StatusCode::CONFLICT,
			"the node that holds the pen writes"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn a_stage_takes_the_socket_write_and_the_http_door_is_unmoved() {
		let dir = tmp("stage");
		let (fence, south) = flipped(&dir);
		// The Pi in the glovebox: shared-stage mode, and south is off the air.
		let fence = fence.with_stage(Stage::on().reaching(|_| false));

		// A journaled socket write — op id and all — is taken, not refused.
		let mut journaled = socket_write();
		journaled.op = Some("babab_dabab".into());
		assert_eq!(
			fence.verdict_socket(&journaled),
			common::stage::Verdict::Staged {
				owner: south.clone()
			}
		);

		// Everything else is exactly where chapter 3 left it. In particular
		// `POST /search` is a read that arrives as a POST, which is why the
		// fence is mounted per route — a stage must not turn that into a write
		// it "helpfully" journals.
		assert_eq!(
			status_of(app(fence.clone()), "PUT", "/chunks").await,
			StatusCode::CONFLICT,
			"the HTTP door carries no op id, so it can journal nothing and \
			 stages nothing"
		);
		for (method, uri) in [("POST", "/search"), ("GET", "/search/notes")] {
			assert_ne!(
				status_of(app(fence.clone()), method, uri).await,
				StatusCode::CONFLICT
			);
		}
		fence
			.check_socket(&SocketMessage {
				resource: "views/notes".into(),
				..Default::default()
			})
			.expect("and a read is a read at a stage too");
		std::fs::remove_dir_all(&dir).ok();
	}

	#[tokio::test]
	async fn a_box_with_no_doc_is_fenced_by_nothing() {
		// A dev binary's router, byte for byte: `common::node::fence` with no
		// `Plane` installed is exactly this.
		let fence = Fence::solo("", "chunk");
		fence.check_socket(&socket_write()).unwrap();
		assert_ne!(
			status_of(app(fence), "PUT", "/chunks").await,
			StatusCode::CONFLICT
		);
	}
}
