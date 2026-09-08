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
	Extension, Router,
	error_handling::HandleErrorLayer,
	routing::{delete, get, patch, post},
};
use common::{
	Cache, client_ip::ClientIpKey, conf::Conf, http::static_routes,
	init::backup::spine_backup_service, node::Slepau, utils::rate_limit,
};
use hyper::StatusCode;
use tokio::sync::watch;
use tower_governor::{GovernorLayer, governor::GovernorConfigBuilder};
use tower_http::timeout::TimeoutLayer;

use crate::{db, ends, fed::Ceremony, validate::KP};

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

/// auth's slice of the environment: `AUTH_DB_PATH`, else `DB_PATH`, …
pub fn conf() -> &'static Conf { Conf::of(SERVICE) }

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();
	common::sonnerie::init();

	{
		// Check that keys exist. Minting needs K_SECRET, verifying needs
		// K_PUBLIC; the old symmetric K_PRIVATE isn't in the token path anymore.
		lazy_static::initialize(&KP);
	}

	// Read cache
	let cache = Arc::new(RwLock::new(Cache::init(conf)));
	// The spine (docs/persistence.md, step 1): redb is the truth once it
	// exists; a savefile (or pool head, or legacy backup) imports into it
	// exactly once. Every mutation is committed durably at ack time — the
	// 2-hour crash window is gone.
	let db = Arc::new(RwLock::new(db::spine::boot(conf)));

	// The placement doc beside the pool, and the root key that can sign the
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

	// **The box's own choices** (docs/auth_super.md, §9), in the one order
	// they can be done in: bring them back from the pool if this box was
	// restored and the disk has none, carry an upgrading box's `max_age` and
	// household claims out of the spine's config rows into the one store,
	// then read auth's own two into the fields the mint path uses.
	//
	// Before anything serves, because every other service on this box is
	// already reading `knobs.json` off the disk — and because a login that
	// landed between the restore and the read would mint against the wrong
	// household defaults.
	{
		crate::knobs::materialize(common::init::pool(), &ceremony.me().unwrap_or_default());
		let mut db = db.write().unwrap();
		db.lift_settings();
		db.read_settings();
	}

	// Fold the revocation watermarks the DB knows about into `revoked.json`,
	// max per user, so a box that lost (or restored an older) file agrees
	// with itself again. A fold, never a replace: on a box that isn't auth's
	// pen the same file holds the marks gossip carried in, which this DB
	// learns of only when the head lands — replacing it at boot un-revoked
	// them until the pen signed a newer watermark (AUTH-2).
	crate::revoke::merge(db.read().unwrap().revocations());
	// And the device registry, for the same reason: a box that restored an
	// older `devices.json` would otherwise call the family's own phones
	// strangers until each of them logged in again. The push registry is
	// the same walk of the same records, so it is republished in the same
	// breath — a stale one wakes phones that no longer exist and misses the
	// ones that do.
	crate::device::publish(db.read().unwrap().devices());
	crate::push::publish(db.read().unwrap().registrations());

	// Mint-requests off pockets land here — where this box holds auth's pen,
	// they come back as sessions sealed to the asking device (D7).
	crate::refresh::register(db.clone());

	// let security_limit = |n, secs| {
	// 	ServiceBuilder::new()
	// 		.layer(HandleErrorLayer::new(|_| async { StatusCode::TOO_MANY_REQUESTS }))
	// 		.buffer((n * secs + 5) as usize)
	// 		.load_shed()
	// 		.rate_limit(n, Duration::from_secs(secs))
	// };

	let (period, burst) = rate_limit(2, 5);
	let governor_conf = Arc::new(
		GovernorConfigBuilder::default()
			.key_extractor(ClientIpKey)
			.per_millisecond(period)
			.burst_size(burst)
			.finish()
			.unwrap(),
	);
	let (period, burst) = rate_limit(5, 30);
	let governor_conf_relaxed = Arc::new(
		GovernorConfigBuilder::default()
			.key_extractor(ClientIpKey)
			.per_millisecond(period)
			.burst_size(burst)
			.finish()
			.unwrap(),
	);

	// Build router
	let app = Router::new()
		// **The box's own doors.** Everything here is a machine, a key or a
		// box-wide default — the half of the ladder a shell on this hardware
		// would open anyway (docs/auth_super.md, "The rule").
		.merge(
			Router::new()
				// A departed name, handed to its next holder: identity, and
				// identity is the box's, not the roster's.
				.route("/users/{id}/reclaim", post(ends::admin::post_reclaim))
				// The box settings — what the old site's max_age/claims became.
				// Both halves are household-wide defaults (Decision 5).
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
		// every member's, not the signer's. The doc is public at /fed/doc
		// anyway; the per-caller counts stay honest on their own — see
		// `ends::fed::member_routes`.
		.merge(ends::fed::member_routes().layer(axum::middleware::from_fn(
			crate::validate::flow::auth_required,
		)))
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
		// presenting the secret has no account yet. It burns the secret and
		// enrols nothing — a human holding root still has to sign.
		.route("/invite", get(ends::invite_peek).post(ends::invite_redeem))
		.merge(ends::fed::public_routes())
		// The request limiter :)
		.layer(GovernorLayer::new(governor_conf.clone()))
		.merge(
			Router::new()
				.route("/user/{user}/photo", get(ends::user_photo))
				.layer(GovernorLayer::new(governor_conf_relaxed.clone())),
		)
		.layer(axum::middleware::from_fn(crate::validate::authenticate))
		// Serves static assets
		.fallback_service(static_routes())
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
				.layer(Extension(db.clone()))
				.layer(Extension(ceremony))
				.layer(Extension(cache.clone()))
				.layer(Extension(shutdown_rx.clone())), // .layer(Extension(resource_tx.clone())),
		);
	// If we're local, then allow cors
	// if URL.domain().and_then(|v| Some(v == "localhost")) == Some(true) {
	// }
	// app = app.layer(CorsLayer::permissive());

	// The seal lane: checkpoint + ops-since into the pool, debounced on
	// `notify_saved`. No plaintext dumps — the spine is write-through, so
	// there is nothing to save on a timer anymore.
	let spine = db.read().unwrap().spine().expect("boot attached the spine");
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
		Box::new(move || {
			// No savefile on the way out: every accepted write was already
			// committed durably. The seal loop cuts its free checkpoint and
			// seals last.
			cache.read().unwrap().save(conf);
		}),
	)
	.await
}
