//! auth, as a library.
//!
//! Everything that used to live in `main.rs` between the greeting and the
//! signal handler. `main.rs` is a shim over [`build`] and the `talebox`
//! bin calls the same function, so there is one copy of auth's wiring.

use std::{
	sync::{Arc, RwLock},
	time::Duration,
};

use axum::{
	Router,
	extract::FromRef,
	routing::{delete, get, patch, post},
};
use common::{
	conf::Conf,
	init::backup::spine_backup_service,
	node::Slepau,
	utils::{LockRecover, LockedAtomic, governor},
};
use hyper::StatusCode;
use tokio::sync::watch;
use tower_governor::GovernorLayer;
use tower_http::timeout::TimeoutLayer;

use crate::{
	db, ends, fed::Ceremony, pair::Pairing, relay, session::Record, validate::KP,
};

pub const SERVICE: &str = "auth";
pub const GREETING: &str = "\
	Hi, I'm Auth 🔐!\n\
	Other slepau depend on me to tell them who you are.\n\
	I'll give you cookie `auth` if your credentials are good.\n\
	\n\
	I'm a rusty HTTP slepau\n\
	that aims to be self contained.\n\
	\n\
	";

/// auth's slice of the environment: `AUTH_SOCKET`, else `SOCKET` — the url
/// to it. The box's *paths* are its home's ([`common::home`]) and are not an
/// environment's to name.
pub fn conf() -> &'static Conf { Conf::of(SERVICE) }

/// **Every boot-time singleton auth's doors read**, in one handle.
///
/// Three of them, and each is a field rather than an `Extension` layer for
/// the reason the lane exists: a layer nobody installed is a 500 at the
/// door, found by whoever knocked; a field nobody filled in doesn't
/// compile. `FromRef` is what keeps that from costing anything at the call
/// sites — a handler that wants the DB still asks for the DB, not for the
/// state.
///
/// The record is the session path's CA ([`Record`]): the boot that opens
/// the pool builds it once and every resolve and mint takes it, so a test
/// installs its own by building state rather than racing a process-wide
/// reader.
///
/// What deliberately stays an extension: [`UserClaims`](crate::UserClaims)
/// and the `TrustedToken` beside it. Those are per-request values, which is
/// exactly what extensions are for; `authenticate` writes them on the way
/// in and every door reads them off the request, not off the box.
///
/// The shutdown receiver [`build`] also holds is the seal lane's and the
/// exit's — auth has no socket, so no handler ever asked for it.
#[derive(Clone, FromRef)]
pub struct AppState {
	pub db: LockedAtomic<db::DBAuth>,
	pub ceremony: Arc<Ceremony>,
	pub record: Arc<Record>,
	/// **The pairing door's pending map** (`crate::pair`): codes minted and not
	/// yet collected. A field rather than a process global so a test hands in
	/// a clock it can move, and a restart honestly forgets every pending code.
	pub pair: Arc<Pairing>,
}

#[cfg(test)]
impl AppState {
	/// The state a test builds when the roster is the half it cares about:
	/// this box's DB, a [`Ceremony`] with no federation behind it — which is
	/// exactly what [`Ceremony::open`] hands a box with no pool, so the doors
	/// answer a test the way they answer that box — and its own record
	/// reader, built from the paths this test process set (or none, where the
	/// process has no root key). No process-wide reader is installed or
	/// read.
	pub(crate) fn of(db: LockedAtomic<db::DBAuth>) -> Self {
		Self {
			db,
			ceremony: Arc::new(Ceremony::unfederated()),
			record: Arc::new(Record::open()),
			pair: Arc::new(Pairing::open()),
		}
	}
}

/// auth's routes, with no listener behind them.
///
/// Split out of [`build`] so the layer stack that actually serves — the
/// role ladder (super, admin, member, public), the two limiter tiers,
/// `authenticate` under all of it — is the one a test drives. A second
/// router written for the tests would agree with this one right up until
/// it didn't, and on this service what it would disagree about is which
/// door a stranger may open.
pub fn router(state: AppState) -> Router {
	// let security_limit = |n, secs| {
	// 	ServiceBuilder::new()
	// 		.layer(HandleErrorLayer::new(|_| async { StatusCode::TOO_MANY_REQUESTS }))
	// 		.buffer((n * secs + 5) as usize)
	// 		.load_shed()
	// 		.rate_limit(n, Duration::from_secs(secs))
	// };

	let governor_conf = governor(2, 5);
	let governor_conf_relaxed = governor(5, 30);
	// A paired screen asks every couple of seconds for a minute and then
	// never again: a poll's limiter, not the mint's. Still a limiter — the
	// handle is the credential, but a stranger does not get to guess it at
	// speed either.
	let governor_conf_collect = governor(1, 60);

	let app = Router::new()
		// **The box's own doors.** Everything here is a machine, a key or a
		// box-wide default — the half of the ladder a shell on this hardware
		// would open anyway (docs/auth_super.md, "The rule").
		.merge(
			Router::new()
				// A departed name, handed to its next holder: identity, and
				// identity is the box's, not the roster's.
				.route("/users/{id}/reclaim", post(ends::admin::post_reclaim))
				// The box settings — `signin.lasts` and the household's
				// default claims. Both halves are household-wide defaults
				// (Decision 5).
				.route(
					"/settings",
					get(ends::admin::get_settings).put(ends::admin::put_settings),
				)
				// The ceremonies. Thin endpoints over `crate::fed`, which is
				// thin over `common::federation` — the click that lands on any
				// of these *is* the doc signature. They enrol *boxes*; a person
				// never passes through them.
				.merge(ends::fed::super_routes())
				// Only Supers ^
				.layer(axum::middleware::from_fn(
					crate::validate::flow::only_supers,
				)),
		)
		// **The roster's doors.** Who is in the house.
		.merge(
			Router::new()
				// The one people list; role edits ride `put_user` and the DB
				// refuses what only a super may do (docs/auth_roles.md).
				.route(
					"/users",
					get(ends::admin::get_users).post(ends::admin::post_user),
				)
				.route(
					"/users/{id}",
					patch(ends::admin::put_user).delete(ends::admin::del_user),
				)
				.route("/users/{id}/revoke", post(ends::admin::post_revoke_user))
				// Service accounts, and the single-use enrollment links
				.route("/services", post(ends::admin::post_service))
				.route(
					"/invites",
					get(ends::admin::get_invites).post(ends::admin::post_invite),
				)
				.route("/invites/{id}", delete(ends::admin::del_invite))
				// The front desk: who's waiting on a human, in one request.
				// Polled, so it aggregates server-side — see `ends::desk`.
				.merge(ends::desk::admin_routes())
				// Only Admins ^
				.layer(axum::middleware::from_fn(
					crate::validate::flow::only_admins,
				)),
		)
		// The doc in force, member tier: the home island's family line is
		// every member's, not the signer's. The doc is public at this
		// router's own `/fed/doc` anyway — `/auth/fed/doc` from the box's
		// front door; the per-caller counts stay honest on their own — see
		// `ends::fed::member_routes`.
		//
		// The pairing door's hand half rides here: reading a code and signing
		// it is a member's act, and a stranger who has not joined has nothing
		// to approve a screen with.
		.merge(
			ends::fed::member_routes()
				.merge(ends::pair::member_routes())
				.layer(axum::middleware::from_fn(
					crate::validate::flow::auth_required,
				)),
		)
		// Gated on the `status:read` capability instead of a role, so the
		// safety screen's service account reaches it without being an admin.
		.route("/status", get(ends::admin::get_status))
		// User Actions V
		.merge(
			Router::new()
				.route("/reset", post(ends::reset))
				.route("/register", post(ends::register)), // .layer(security_limit(1, 10)),
		)
		.merge(
			Router::new()
				.route("/user", get(ends::user).patch(ends::user_patch))
				// One member, one door for their own devices. Authenticated like
				// the rest of this group: a device enrols as whoever is holding
				// the token, and can never enrol as anybody else.
				.route("/user/device", post(ends::user_device))
				// …and its forget: §7.9's last clause. Self-scoped for the same
				// reason — the screen is the asking member's device.
				.merge(ends::pair::self_routes())
				// …and one for their own sessions. Same rule, same reason: no
				// name in the path, so these can only ever be about the token
				// asking. Until now only an admin could see or refuse a
				// member's outstanding tokens, which left the non-admin with
				// no answer at all to "my phone is gone".
				.route("/user/sessions", get(ends::user_sessions))
				.route("/user/revoke", post(ends::user_revoke))
				.route("/logout", get(ends::logout)), // .layer(security_limit(1, 1)),
		)
		.route("/login", post(ends::login))
		// The login a device key answers for — the home door's half of D7
		// (`ends::refresh`). Public like `/login`, and limited with it.
		.route("/refresh", post(ends::refresh))
		// Public invite doors, rate limited with /login below.
		//
		// `/fed/join` is public for the same reason `/invite` is: the box
		// presenting the secret has no account yet. It claims the link (W6 —
		// pending, not burned) and enrols nothing — a human holding root still
		// has to sign.
		.route("/invite", get(ends::invite_peek).post(ends::invite_redeem))
		.merge(ends::fed::public_routes())
		// A screen with no session draws its six characters here (§7.9); the
		// mint is public and limited with the doors a stranger may knock on.
		.merge(ends::pair::public_routes())
		// The request limiter :)
		.layer(GovernorLayer::new(governor_conf.clone()))
		// A screen's poll, with a poll's bucket rather than the mint's.
		.merge(
			Router::new()
				.merge(ends::pair::collect_routes())
				.layer(GovernorLayer::new(governor_conf_collect.clone())),
		)
		.merge(
			Router::new()
				.route("/user/{user}/photo", get(ends::user_photo))
				.layer(GovernorLayer::new(governor_conf_relaxed.clone())),
		)
		.layer(axum::middleware::from_fn(crate::validate::authenticate))
		.layer(TimeoutLayer::with_status_code(
			StatusCode::REQUEST_TIMEOUT,
			Duration::from_secs(30),
		))
		.with_state(state);
	// If we're local, then allow cors
	// if URL.domain().and_then(|v| Some(v == "localhost")) == Some(true) {
	// }
	// app = app.layer(CorsLayer::permissive());
	common::serve::shed(app, None)
}

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();
	common::sonnerie::init();

	{
		// Check that the service-token pair exists. Sessions sign with the
		// record's box key and need none of this ([`crate::session`]).
		lazy_static::initialize(&KP);
	}

	// The spine (docs/persistence.md, step 1): redb is the truth once it
	// holds a world; a pool head imports into it exactly once. Every mutation
	// is committed durably at ack time — the 2-hour crash window is gone.
	let db = Arc::new(RwLock::new(db::spine::boot(conf)));

	// The record beside the pool, and the root key that can sign the
	// next one. Always present, even on a box that has never joined a
	// federation: `Ceremony::view` explains itself, so the admin screens get
	// a reason instead of a 404.
	//
	// The wire is taken from the node, not built here. In the one binary
	// `talebox::serve` installs the plane before any service is built, so this
	// is the very handle its transport drains: a signed doc reaches the peers
	// on the click that signs it, and a flip stops demanding `--dead` for a
	// peer that is plainly up. In the standalone `auth` binary there is no
	// plane, so this is the default inert handle and `wired()` stays false —
	// which is the honest answer for a box with no peers.
	let ceremony = Arc::new(Ceremony::open().with_wire(common::node::wire()));

	// This box's name in the record, read once: the pool restore, the knob
	// registers a `Box` scope filters by, and the relay's projection all name
	// the same box, and they must not each ask a different moment.
	let node = ceremony.me().unwrap_or_default();

	// **The box's own choices** (docs/auth_super.md, §9), in the one order
	// they can be done in: bring them back from the pool if this box was
	// restored and the disk has none, settle the folded family registers the
	// spine already holds into the file, then read auth's own two into the
	// fields the mint path uses.
	//
	// Before anything serves, because every other service on this box is
	// already reading `knobs.json` off the disk — and because a login that
	// landed between the restore and the read would mint against the wrong
	// household defaults.
	crate::knobs::materialize(common::init::pool(), &node);
	{
		let mut db = db.wlock();
		crate::knobs::publish(&db, &node);
		db.read_settings();
	}

	// Fold the revocation watermarks the DB knows about into `revoked.json`,
	// max per user, so a box that lost (or restored an older) file agrees
	// with itself again. A fold, never a replace: on a box that isn't auth's
	// pen the same file holds the marks gossip carried in, which this DB
	// learns of only when the head lands — replacing it at boot un-revoked
	// them until the pen signed a newer watermark (AUTH-2).
	crate::revoke::merge(db.rlock().revocations());
	// And the device registry, for the same reason: a box that restored an
	// older `devices.json` would otherwise call the family's own phones
	// strangers until each of them logged in again. The push registry is
	// the same walk of the same records, so it is republished in the same
	// breath — a stale one wakes phones that no longer exist and misses the
	// ones that do.
	crate::device::publish(db.rlock().devices());
	crate::push::publish(db.rlock().registrations());

	// **Where adopted facts land.** The node's union endpoint asks this for
	// auth's dataset (`Intake::facts_held` / facts_cargo / adopt_facts),
	// because the door cannot name this service's DB any more than this
	// service can name the door's router. Registered unconditionally, like
	// chunk's: who may fold is the record's runtime answer, and the endpoint
	// fences every caller before the pen hears of them.
	if let Some(plane) = common::node::Plane::current() {
		plane.register_intake(
			SERVICE,
			Arc::new(relay::AuthRelay::new(db.clone(), node.clone())),
		);
	}

	// Mint-requests off pockets land here — where this box holds auth's pen,
	// they come back as sessions sealed to the asking device (D7). The record
	// reader is the boot's, handed on so the minter reads the same CA the
	// doors do.
	let record = Arc::new(Record::open());
	crate::refresh::register(db.clone(), record.clone());

	let app = router(AppState {
		db: db.clone(),
		ceremony,
		record,
		pair: Arc::new(Pairing::open()),
	});

	// The seal lane: checkpoint + ops-since into the pool, debounced on
	// `notify_saved`. No plaintext dumps — the spine is write-through, so
	// there is nothing to save on a timer anymore.
	let spine = db.rlock().spine().expect("boot attached the spine");
	let backup = tokio::spawn(spine_backup_service(conf, spine, shutdown_rx));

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
	//! The role ladder, against the router that actually serves.
	//!
	//! `flow::only_supers` and its two siblings decide nothing on their own:
	//! what they gate is whichever routes were merged *inside* them, and
	//! that mounting is the one thing a second router written for the tests
	//! is free to disagree about. So these drive [`router`] — the very
	//! function [`build`] calls — and knock on every door with each rung of
	//! caller in turn.
	//!
	//! Every probe carries an empty body, so a door the caller may open dies
	//! at its own extractor (400) or answers its own refusal (`NotFound`,
	//! a ceremony's sentence). None of them mutate: the names are ones the
	//! fixture doesn't have.

	// The household's guard is a process-global lock and it is held across
	// the awaits below on purpose: it is what serializes these async tests
	// against each other. Dropping it before the await — what the lint asks —
	// is what would let two of them race over one fixture's worth of facts.
	#![allow(
		clippy::await_holding_lock,
		reason = "the fixture's process-global guard is the test isolation; holding it across the await is the point"
	)]

	use axum::{body::Body, response::Response};
	use tower::ServiceExt;

	use super::*;
	use crate::{
		ends::fed::tests::{build as request, household, login_as},
		user::Role,
	};

	/// The least standing that opens a door.
	#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
	enum Rung {
		Public,
		Member,
		Admin,
		Keeper,
	}

	/// Every door auth mounts, and the rung it is mounted on.
	///
	/// Note `/fed/joins/{id}`: public to read (a joining box asking whether
	/// its booking is still there, with no account to ask it with) and the
	/// keeper's to delete. One path, two rungs — exactly the kind of thing a
	/// test router copies wrong.
	fn doors() -> Vec<(Rung, &'static str, &'static str)> {
		vec![
			// **The box's own doors** — machines, keys, placement.
			(Rung::Keeper, "POST", "/users/ghost/reclaim"),
			(Rung::Keeper, "GET", "/settings"),
			(Rung::Keeper, "PUT", "/settings"),
			(Rung::Keeper, "GET", "/fed/invites"),
			(Rung::Keeper, "POST", "/fed/invites"),
			(Rung::Keeper, "DELETE", "/fed/invites/babab-babab"),
			(Rung::Keeper, "GET", "/fed/joins"),
			(Rung::Keeper, "DELETE", "/fed/joins/babab-babab"),
			(Rung::Keeper, "POST", "/fed/joins/babab-babab/approve"),
			(Rung::Keeper, "POST", "/fed/flip"),
			(Rung::Keeper, "POST", "/fed/root/handover"),
			(Rung::Keeper, "PUT", "/fed/nodes/lusab/pins"),
			// **The roster's doors** — who is in the house.
			(Rung::Admin, "GET", "/users"),
			(Rung::Admin, "POST", "/users"),
			(Rung::Admin, "PATCH", "/users/ghost"),
			(Rung::Admin, "DELETE", "/users/ghost"),
			(Rung::Admin, "POST", "/users/ghost/revoke"),
			(Rung::Admin, "POST", "/services"),
			(Rung::Admin, "GET", "/invites"),
			(Rung::Admin, "POST", "/invites"),
			(Rung::Admin, "DELETE", "/invites/babab-babab"),
			(Rung::Admin, "GET", "/desk"),
			// The doc in force is every member's.
			(Rung::Member, "GET", "/fed"),
			// §7.9's hand half: a code's facts and a signature over them are a
			// member's, while the mint and the screen's poll are how a stranger
			// stops being one.
			(Rung::Member, "GET", "/pair/ZZZZZZ"),
			(Rung::Member, "POST", "/pair/ZZZZZZ/approve"),
			(Rung::Public, "POST", "/pair"),
			(Rung::Public, "POST", "/pair/ZZZZZZ/collect"),
			// The doors a stranger has to reach: they are how you stop being
			// one.
			(Rung::Public, "POST", "/login"),
			(Rung::Public, "POST", "/refresh"),
			(Rung::Public, "GET", "/invite"),
			(Rung::Public, "POST", "/invite"),
			(Rung::Public, "POST", "/register"),
			(Rung::Public, "POST", "/reset"),
			(Rung::Public, "POST", "/fed/join"),
			(Rung::Public, "GET", "/fed/doc"),
			(Rung::Public, "GET", "/fed/joins/babab-babab"),
			(Rung::Public, "GET", "/user/ghost/photo"),
		]
	}

	/// **The gate's own refusal**, as a browser sees it: `flow`'s three
	/// middlewares answer `DbError::AuthError`, a 403 whose whole body is
	/// that one word. A door's own refusal never looks like this — auth's
	/// CRUD says `"NotFound"`, a ceremony says a sentence in an object —
	/// so this tells "the gate stopped you" apart from "the door did".
	async fn gated(res: Response) -> bool {
		if res.status() != StatusCode::FORBIDDEN {
			return false;
		}
		let body = axum::body::to_bytes(res.into_body(), usize::MAX)
			.await
			.unwrap();
		body.as_ref() == br#""AuthError""#
	}

	/// One knock, on a router built exactly as `build` builds it.
	///
	/// A fresh one per request on purpose: the limiter's state lives in the
	/// config this function makes, so a table of 130 knocks would otherwise
	/// answer 429 from the sixth on and every assertion below would pass for
	/// the wrong reason.
	async fn knock(
		db: &LockedAtomic<db::DBAuth>,
		ceremony: &Arc<Ceremony>,
		cookie: Option<&str>,
		method: &str,
		uri: &str,
	) -> Response {
		let mut req = request(method, uri);
		if let Some(cookie) = cookie {
			req = req.header("Cookie", cookie);
		}
		router(AppState {
			db: db.clone(),
			ceremony: ceremony.clone(),
			record: Arc::new(Record::open()),
			pair: Arc::new(Pairing::open()),
		})
		.oneshot(req.body(Body::empty()).unwrap())
		.await
		.unwrap()
	}

	/// **Every door, every rung**, through the real stack.
	///
	/// The one assertion is the ladder itself: a caller is stopped by the
	/// gate exactly when the door sits above them, and never when it
	/// doesn't. A ceremony route that grew outside `only_supers`, an admin
	/// door merged one block too low, a public door that drifted inside a
	/// gate — each is one red cell here, and none of them is visible in the
	/// route table alone.
	#[tokio::test]
	async fn the_ladder_is_mounted_the_way_it_is_written() {
		let (db, ceremony, _unrevoked) = household("serve_ladder");
		db.wlock()
			.new_user("mom", "mom's password", Role::Admin)
			.unwrap();

		let callers = [
			(Rung::Public, None),
			(
				Rung::Member,
				Some(login_as(&db, &ceremony, "grandma", "grandma's pass").await),
			),
			(
				Rung::Admin,
				Some(login_as(&db, &ceremony, "mom", "mom's password").await),
			),
			(
				Rung::Keeper,
				Some(login_as(&db, &ceremony, "john12", "john12").await),
			),
		];

		for (standing, cookie) in &callers {
			for (rung, method, uri) in doors() {
				let res = knock(&db, &ceremony, cookie.as_deref(), method, uri).await;
				assert_eq!(
					gated(res).await,
					rung > *standing,
					"{method} {uri} is the {rung:?}'s door, knocked on by a {standing:?}"
				);
			}
		}
	}

	/// **`/user` answers a stranger**, and that is not an oversight.
	///
	/// The five self-scoped doors (`/user`, its patch, `/user/device`,
	/// `/user/sessions`, `/user/revoke`, `/logout`) carry no `auth_required`
	/// layer: they are scoped by the record the token names, and for a
	/// cookieless browser that name is `public`, which owns nothing. `/user`
	/// is the one that must stay open — it is how the web app learns it is
	/// signed out, and gating it would answer that question with a 403 the
	/// login page has to guess the meaning of.
	#[tokio::test]
	async fn a_browser_with_no_cookie_learns_it_is_nobody() {
		let (db, ceremony, _unrevoked) = household("serve_nobody");

		let res = knock(&db, &ceremony, None, "GET", "/user").await;
		assert_eq!(res.status(), StatusCode::OK);
		let body = axum::body::to_bytes(res.into_body(), usize::MAX)
			.await
			.unwrap();
		let claims: serde_json::Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(claims["user"], "public");
	}
}
