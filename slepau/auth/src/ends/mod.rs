use std::{
	collections::{BTreeMap, BTreeSet},
	sync::Arc,
};

use auth::{
	UserClaims, caps_parse, claim_shape,
	db::{
		DBAuth,
		invite::{InviteId, InvitePeek, InviteRedeem},
	},
	token_max_age,
	user::{Push, Role, User},
};
use axum::{
	Json,
	extract::{Extension, Path, Query, State},
	http::{HeaderMap, header},
	response::IntoResponse,
};
use axum_extra::{TypedHeader, headers};
use common::{
	client_ip::ClientIp,
	utils::{DbError, LockRecover, LockedAtomic, get_secs, hostname_normalize},
	vreji::log_actor,
};
use hyper::StatusCode;
use log::{error, info};
use pasetors::claims::Claims;
use serde::Deserialize;
use serde_json::{Value, json};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::session::Record;

pub mod admin;
pub mod desk;
pub mod fed;
pub mod pair;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct AuthBody {
	user: String,
	pass: String,
	old_pass: Option<String>,
}

pub(crate) fn rfc3339(secs: u64) -> String {
	OffsetDateTime::from_unix_timestamp(secs.try_into().unwrap())
		.unwrap()
		.format(&Rfc3339)
		.unwrap()
}

/// A freshly signed token and the two instants that describe it.
pub struct Minted {
	/// The raw signed token — what a cookie dresses and what an envelope
	/// seals (`crate::refresh`).
	pub token: String,
	/// Second it was issued. The session record and the revocation
	/// watermark both compare against this.
	pub at: u64,
	pub exp: u64,
	/// What the box allowed, kept beside the token so the cookie's
	/// `Max-Age` and the token's `exp` cannot come apart.
	max_age: usize,
}

impl Minted {
	/// Ready-to-serve `Set-Cookie` value.
	fn cookie(&self, host: &str) -> String {
		session_cookie(&self.token, self.max_age, host)
	}
}

/// **The one `Set-Cookie` a session is dressed in** — a login's and a paired
/// screen's alike, so nothing downstream can tell the two apart.
///
/// `max_age` is seconds; the cookie's life is the token's own, which is what
/// keeps a screen from holding a cookie for a token that died in the box's
/// record.
pub(crate) fn session_cookie(token: &str, max_age: usize, host: &str) -> String {
	format!(
		"auth={token}; Domain={host}; Path=/; SameSite=Lax; Max-Age={max_age}; \
		 HttpOnly; "
	)
}

/// Signs a login token and dresses it as the `auth` cookie.
///
/// Every door that logs someone in goes through here — `/login` and invite
/// redemption both — so a member who arrived by link ends up holding a
/// token indistinguishable from one who typed a password.
/// `role` is passed rather than read off `user` because the two are not
/// always the same answer: a password says what you are, and the doors that
/// do *not* take one — a device's refresh ([`crate::refresh`]), a redeemed
/// link — mint a plain member session whatever the record says.
///
/// **Who signs is the box's business, not the caller's**: this asks the
/// [`Record`] the door was handed for the box's own key
/// ([`crate::session::Signer::open`]) and signs with it. A box with no
/// record in force has no key and refuses to mint — the refusal comes back
/// as the door's own [`DbError::Refused`] sentence, not an unwind, because
/// first boot signs the record before any login. See [`mint_with`] for the
/// same call with the signer pinned.
pub(crate) fn mint(
	record: &Record,
	user: &User,
	box_claims: &BTreeMap<String, Value>,
	role: Role,
	max_age: usize,
) -> Result<Minted, DbError> {
	mint_for(record, user, box_claims, role, max_age, None)
}

/// [`mint`] for a session that also **names the device it was minted for** —
/// the pairing door's (`crate::ends::pair`). A token's `device` claim is what
/// lets *Forget this screen* be one screen: `session::resolve` refuses it
/// once that key is no longer enrolled, while the member's other sessions
/// carry no key and are untouched.
pub(crate) fn mint_for(
	record: &Record,
	user: &User,
	box_claims: &BTreeMap<String, Value>,
	role: Role,
	max_age: usize,
	device: Option<&str>,
) -> Result<Minted, DbError> {
	let signer = crate::session::Signer::open(record);
	mint_with_device(user, box_claims, role, max_age, signer.as_ref(), device)
}

/// [`mint`] with the signing box pinned — what the tests and the matrix
/// cell call. `None` is a box with no record in force: it refuses with the
/// door's sentence ([`DbError::Refused`]), because a session signed by a
/// key no record names would be nobody's.
pub fn mint_with(
	user: &User,
	box_claims: &BTreeMap<String, Value>,
	role: Role,
	max_age: usize,
	signer: Option<&crate::session::Signer>,
) -> Result<Minted, DbError> {
	mint_with_device(user, box_claims, role, max_age, signer, None)
}

/// [`mint_with`] with the session's device pinned: the token carries the
/// screen's public key, which is the handle *Forget this screen* turns.
pub fn mint_with_device(
	user: &User,
	box_claims: &BTreeMap<String, Value>,
	role: Role,
	max_age: usize,
	signer: Option<&crate::session::Signer>,
	device: Option<&str>,
) -> Result<Minted, DbError> {
	// The record is the CA: without one there is no key to sign with, and a
	// session no box can verify is not a session. First boot signs the
	// record before any login, so `None` here is a box that never joined a
	// family — it refuses in the door's own voice rather than mint something
	// nothing names.
	let Some(signer) = signer else {
		return Err(DbError::Refused(
			"There is no record in force on this box, so there is nothing to \
			 sign you in with."
				.into(),
		));
	};
	// The box says how long, the cap says how long at most.
	let max_age = token_max_age(max_age);
	// Create token
	let mut claims = Claims::new().unwrap();
	// Set Audience, the literal, not the host. Tokens bind to the key.
	claims.audience("talebox").unwrap();

	// 'role' is decided by the login, never copied; 'caps' is unioned below
	// instead of the user's map silently replacing the box's, because a
	// household-wide grant and a personal one are both grants.
	fn copied(k: &str) -> bool { k != "role" && k != "caps" }

	let mut caps: BTreeSet<String> = Default::default();
	let mut add = |source: &BTreeMap<String, Value>| {
		if let Some(v) = source.get("caps") {
			caps.extend(caps_parse(v));
		}
		source.iter().filter(|(k, _)| copied(k)).for_each(|(k, v)| {
			// The edit doors refuse a value that wouldn't read back; a row older
			// than those doors, or a peer's, can still hold one. It stays out of
			// the token: carried, it is every door of every slepau refusing this
			// member — the admin included, who then can't reach the settings to
			// fix it. Logged, because somebody has to.
			if let Err(why) = claim_shape(k, v) {
				error!("{}'s '{k}' claim left out of the token: {why}", user.user);
				return;
			}
			claims.add_additional(k, v.to_owned()).ok();
		});
	};

	// Add box claims, then user claims on top
	add(box_claims);
	add(&user.claims);

	claims.add_additional("user", user.user.to_owned()).unwrap();
	if let Some(device) = device {
		claims.add_additional("device", device.to_owned()).unwrap();
	}

	// A member's standing is the absence of a claim, the same way every
	// other resting value is: the word only rides a token that means it.
	if !role.is_member() {
		claims.add_additional("role", role.name()).unwrap();
	}
	if !caps.is_empty() {
		claims.add_additional("caps", json!(caps)).unwrap();
	}

	let at = get_secs();
	let exp = at + max_age as u64;
	let iat = rfc3339(at);

	claims.not_before(&iat).unwrap();
	claims.issued_at(&iat).unwrap();
	claims.expiration(&rfc3339(exp)).unwrap();

	// Sign the claims with the box's own key, under the session domain —
	// the only signature a session ever carries.
	claims.issuer(&signer.name).unwrap();
	let pub_token = signer.sign(&claims).unwrap_or_else(|why| {
		panic!("Couldn't sign a login session as '{}': {why}", signer.name)
	});

	Ok(Minted {
		token: pub_token,
		at,
		exp,
		max_age,
	})
}

/// What the browser said it was, for the session record — how "your
/// sessions" can say "Firefox on Linux" instead of asking a person to
/// recognize an address. Capped so a weird client can't grow the DB.
fn device_of(agent: Option<TypedHeader<headers::UserAgent>>) -> String {
	agent
		.map(|TypedHeader(a)| a.as_str().chars().take(160).collect())
		.unwrap_or_default()
}

pub async fn login(
	TypedHeader(host): TypedHeader<headers::Host>,
	agent: Option<TypedHeader<headers::UserAgent>>,
	State(db): State<LockedAtomic<DBAuth>>,
	State(record): State<Arc<Record>>,
	ip: ClientIp,
	Json(body): Json<AuthBody>,
) -> Result<impl IntoResponse, DbError> {
	let db = db.rlock();
	let user = body.user;
	let pass = body.pass;
	let host = hostname_normalize(host.hostname()).to_owned();

	db.login(&user, &pass)
		.and_then(|(user, max_age)| {
			// One name, one password — the record says what you are.
			let minted = mint(&record, &user, &db.claims, user.role, max_age)?;
			// So auth's admin can list — and revoke — what we just handed out.
			db.record_session(
				&user.user,
				minted.at,
				minted.exp,
				&ip.0.to_string(),
				&device_of(agent),
			);
			auth::serve::conf().notify_saved();

			log_actor("auth_login", ip.0, &user.user);
			Ok([(header::SET_COOKIE, minted.cookie(&host))])
		})
		.inspect_err(|err| {
			error!("Failed login for '{}': {:?}.", user, err);
			log_actor("auth_login_error", ip.0, &user);
		})
}

/// **A login without a password: the device's key vouches.**
///
/// The home door's half of D7 (`crate::refresh`). A device that is online
/// all day never meets a pocket, so it asks here instead, with the same
/// signed request and the same freshness window, and gets the same
/// sealed envelope back. The token in its hand plays no part — expired or
/// not, it is the enrolled key that proves the request — which is why a
/// mount that slept through its cliff wakes up signed in rather than
/// asking for a password.
///
/// Public and rate-limited like `/login`: it *is* a login, just one that
/// a key answers for.
pub async fn refresh(
	State(db): State<LockedAtomic<DBAuth>>,
	State(record): State<Arc<Record>>,
	ip: ClientIp,
	Json(request): Json<client::envelope::MintRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
	match crate::refresh::answer(&db, &record, &request, &ip.0.to_string()) {
		Ok(envelope) => {
			log_actor("auth_refresh", ip.0, &request.user);
			Ok(Json(envelope))
		},
		Err(reason) => {
			info!(
				"Didn't renew a session for '{}' (device {}): {reason}.",
				request.user,
				client::secret::device_id(&request.device).unwrap_or_else(|| "?".into())
			);
			log_actor("auth_refresh_error", ip.0, &request.user);
			Err((StatusCode::UNAUTHORIZED, reason))
		},
	}
}

#[derive(Deserialize)]
pub struct InviteQuery {
	/// Invite record id, the proquint half of the link.
	i: InviteId,
	/// Enrollment secret, the half that isn't stored.
	s: String,
}

/// Public: what does this link let me do?
///
/// Costs the secret to read, so it tells a holder nothing they don't
/// already have — but it lets the landing page greet the invitee by the
/// name the admin picked instead of guessing.
pub async fn invite_peek(
	Query(query): Query<InviteQuery>,
	State(db): State<LockedAtomic<DBAuth>>,
	ip: ClientIp,
) -> Result<Json<InvitePeek>, DbError> {
	db.rlock()
		.peek_invite(query.i, &query.s)
		.map(Json)
		.inspect_err(|err| {
			error!("Failed invite peek '{}': {err:?}.", query.i);
			// Split from `auth_invite_error`: recon and failed signups are
			// different facts, and the watchman's "ceremonies" lens counts
			// them apart.
			log_actor("auth_invite_peek_error", ip.0, "public");
		})
}

/// Public: burn the link, create (or reset) the member, log them in.
///
/// The response is the same `Set-Cookie` `/login` writes, so nothing
/// downstream can tell the two apart — which is the whole point: joining
/// should be as light as logging in.
pub async fn invite_redeem(
	TypedHeader(host): TypedHeader<headers::Host>,
	agent: Option<TypedHeader<headers::UserAgent>>,
	State(db): State<LockedAtomic<DBAuth>>,
	State(record): State<Arc<Record>>,
	ip: ClientIp,
	Json(body): Json<InviteRedeem>,
) -> Result<impl IntoResponse, DbError> {
	let mut db = db.wlock();
	let host = hostname_normalize(host.hostname()).to_owned();

	// Its own statement: the burn needs `db` mutably, the minting below
	// only needs it shared.
	let redeemed = db.redeem_invite(body.id, &body.secret, &body.user, &body.pass);

	redeemed
		.and_then(|(user, max_age)| {
			// A member session, whichever record the link landed on: an
			// enrollment mints a member anyway, and a reset link is a link —
			// standing is a password's to say (see [`mint`]).
			let minted = mint(&record, &user, &db.claims, Role::Member, max_age)?;
			db.record_session(
				&user.user,
				minted.at,
				minted.exp,
				&ip.0.to_string(),
				&device_of(agent),
			);
			auth::serve::conf().notify_saved();

			info!("Invite '{}' redeemed by '{}'.", body.id, user.user);
			log_actor("auth_invite_redeem", ip.0, &user.user);
			Ok([(header::SET_COOKIE, minted.cookie(&host))])
		})
		.inspect_err(|err| {
			error!("Failed invite redeem '{}': {err:?}.", body.id);
			log_actor("auth_invite_redeem_error", ip.0, &body.user);
		})
}

/// One arm, and only one: **while the user map is empty**, the first call
/// claims the box and mints its super. On the talebox binary that arm is
/// unreachable — the first-boot gate has always run first — so it exists
/// for the standalone dev/e2e lanes, and costs production nothing because
/// the last-super invariant makes "empty" mean "unclaimed".
pub async fn register(
	State(db): State<LockedAtomic<DBAuth>>,
	ip: ClientIp,
	Json(body): Json<AuthBody>,
) -> Result<impl IntoResponse, DbError> {
	let mut db = db.wlock();
	let user = body.user;
	let pass = body.pass;

	if !db.users.is_empty() {
		log_actor("auth_register_error", ip.0, &user);
		return Err(DbError::Custom(
			"This box already has its people. Ask for an invite link.".into(),
		));
	}

	db.new_user(&user, &pass, Role::Super)
		.map(|_| {
			auth::serve::conf().notify_saved();
			info!("First account created '{user}' — the super.");
			log_actor("auth_register", ip.0, &user);
			"You're in — this box is yours."
		})
		.inspect_err(|err| {
			error!("Failed register for '{}': {:?}.", user, err);
			log_actor("auth_register_error", ip.0, &user);
		})
}

/// Changing your own password, old one in hand — **everyone's** door,
/// supers included: resetting *others* without the old password is the
/// admin endpoint's job (`mod_user.pass`), never this one's.
pub async fn reset(
	State(db): State<LockedAtomic<DBAuth>>,
	ip: ClientIp,
	Json(body): Json<AuthBody>,
) -> Result<impl IntoResponse, DbError> {
	let mut db = db.wlock();
	let user = body.user;
	let pass = body.pass;
	let old_pass = body.old_pass.ok_or(DbError::AuthError)?;

	db.reset(&user, &pass, Some(&old_pass))
		.map(|_| {
			auth::serve::conf().notify_saved();
			info!("User password reset '{user}'.");
			log_actor("auth_reset", ip.0, &user);
			"User pass reset."
		})
		.map_err(|err| {
			error!("Failed password reset for '{user}': {err:?}.");
			log_actor("auth_reset_error", ip.0, &user);
			err
		})
}

pub async fn user(
	State(_db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> impl IntoResponse {
	log_actor("auth_user_get", ip.0, &user_claims.user);
	Json(user_claims)
}

pub async fn user_photo(
	Path(user): Path<String>,
	State(db): State<LockedAtomic<DBAuth>>,
) -> impl IntoResponse {
	db.rlock().user_photo(&user)
}

#[derive(Deserialize)]
pub struct DeviceEnroll {
	/// The public half of this device's signing key, hex.
	pub key: String,
	/// Where to wake this device, if it wants waking
	/// (`docs/notifications.md`).
	///
	/// Left out, or sent as `null`, means no wake for it — which is the box
	/// exactly as it behaved before there was any push. Both spellings mean
	/// the same thing on purpose: a login re-enrols, so `null` is how a
	/// phone that turned notifications off says so.
	#[serde(default)]
	pub push: Option<Push>,
}

/// Enrols the device this member is holding.
///
/// Called at every login, because a login is the one moment a device is
/// certainly holding a good token; re-enrolling a key we know is a
/// heartbeat, not news.
///
/// What it grants: nothing. The key reads nothing and unseals nothing —
/// all it does is let a write say who made it without the socket it
/// arrived on having to vouch for it (`crate::device`). The endpoint it
/// may carry grants nothing either: a wake has no body, so all it can do
/// is tell this phone to come and look.
pub async fn user_device(
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(body): Json<DeviceEnroll>,
) -> Result<impl IntoResponse, DbError> {
	if let Some(push) = &body.push
		&& (push.endpoint.is_empty() || push.kind.is_empty())
	{
		return Err(DbError::InvalidUsername(
			"A wake-up address needs a kind and an endpoint.",
		));
	}
	let db = db.rlock();
	let fresh = db.enroll_device(&user_claims.user, &body.key, body.push)?;
	auth::serve::conf().notify_saved();
	if fresh {
		info!(
			"Device {} now signs for '{}'.",
			client::secret::device_id(&body.key).unwrap_or_default(),
			user_claims.user
		);
		log_actor("auth_device_new", ip.0, &user_claims.user);
	}
	Ok(())
}

/// **Your own sessions** — the member-facing half of the sessions an admin
/// can already see (docs/ui/auth.md, "Account").
///
/// Self-scoped by construction: there is no name in the path, so the token
/// presenting itself is the only thing this can be about.
pub async fn user_sessions(
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	// The claims table rides along, so a member's own room can say what they
	// are allowed — *you have 5 GB of media* — in the same words an admin's
	// screen uses, without a door of its own (docs/auth_super.md, §11).
	// Read-only there: this is a receipt.
	Ok(Json(auth::claims::WithClaims::of(
		db.rlock().user_sessions(&user_claims.user)?,
	)))
}

/// **Sign out everywhere.** Every token minted for this name up to this
/// second stops verifying — on every device, in every app, including the
/// browser that asked.
///
/// Not a logout: a logout drops one cookie, and the phone left on a train is
/// still holding a good token. This is the button for the phone.
pub async fn user_revoke(
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, DbError> {
	db.rlock().revoke_self(&user_claims.user)?;
	auth::serve::conf().notify_saved();
	info!("{} signed out everywhere", user_claims.user);
	log_actor("auth_revoke_self", ip.0, &user_claims.user);
	Ok(())
}

/// Allows users to modify certain whitelisted claims.
pub async fn user_patch(
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(patch): Json<Value>,
) -> Result<impl IntoResponse, DbError> {
	db.wlock().mod_user_self(&user_claims.user, patch)?;
	auth::serve::conf().notify_saved();
	Ok(())
}

pub async fn logout(
	TypedHeader(host): TypedHeader<headers::Host>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	headers: HeaderMap,
) -> impl IntoResponse {
	// let host_full = host.hostname();
	let host = hostname_normalize(host.hostname());
	log_actor("auth_logout", ip.0, &user_claims.user);

	let referer = safe_referer(&headers, host);
	(StatusCode::FOUND, [
		(
			header::SET_COOKIE,
			format!(
				"auth=; Domain={}; Path=/; SameSite=Strict; Max-Age=0; HttpOnly; {}",
				host,
				// Allowing unsecure cookies, depending on URL for this is problematic :\
				// if *SECURE { " Secure;" } else
				{ "" }
			),
		),
		(header::LOCATION, referer.to_string()),
	])
}

/// Only allow redirecting back to the same host, never elsewhere
fn safe_referer<'a>(headers: &'a HeaderMap, host: &str) -> &'a str {
	headers
		.get("Referer")
		.and_then(|v| v.to_str().ok())
		.filter(|r| {
			r.split("://")
				.nth(1)
				.and_then(|rest| rest.split(['/', '?', '#']).next())
				.map(|h| hostname_normalize(h) == host)
				.unwrap_or(false)
		})
		.unwrap_or("/")
}

#[cfg(test)]
mod tests {
	// The household's guard is a process-global lock and it is held across
	// the awaits below on purpose: it is what serializes these async tests
	// against each other. Dropping it before the await — what the lint asks —
	// is what would let two of them race over one fixture's worth of facts.
	#![allow(
		clippy::await_holding_lock,
		reason = "the fixture's process-global guard is the test isolation; holding it across the await is the point"
	)]
	use std::sync::{Arc, RwLock};

	use auth::{CAP_STATUS_READ, db::invite::InviteSet, user::UserSet};
	use axum::{
		Router,
		body::Body,
		http::{HeaderValue, Request},
		routing::get,
	};
	use tower::ServiceExt;

	use super::*;

	/// One process, one harness. This module used to carry its own copy
	/// (from when `ends` lived in the bin crate and ran as a separate test
	/// binary); now that `ends` is in the lib, a second `Once` writing the
	/// token pair raced [`crate::test_env::init`] over which keypair the
	/// process's `KP` would read — losing the race half-set meant tokens
	/// minted with one home's secret and verified against another's public.
	/// It is also where every login's key comes from now:
	/// [`crate::test_env`] installs the node key and the record that names
	/// it, so `ends::mint` signs and `resolve` verifies without a door.
	fn keys() { crate::test_env::init(); }

	/// The public doors plus the two gated reads, wired the way `main`
	/// wires them: `authenticate` underneath, no role middleware.
	fn app(db: LockedAtomic<DBAuth>) -> Router { app_of(auth::serve::AppState::of(db)) }

	/// The same router over a state a test shaped itself — the one door that
	/// needs a box with no record in force.
	fn app_of(state: auth::serve::AppState) -> Router {
		Router::new()
			.route("/login", axum::routing::post(login))
			.route("/invite", get(invite_peek).post(invite_redeem))
			.route("/user", get(user))
			.route("/user/device", axum::routing::post(user_device))
			.route("/refresh", axum::routing::post(refresh))
			.route("/status", get(admin::get_status))
			.layer(axum::middleware::from_fn(auth::validate::authenticate))
			.with_state(state)
	}

	/// A household with one super, a member, and a service account holding
	/// nothing but `status:read`.
	fn household() -> LockedAtomic<DBAuth> {
		keys();
		let mut db = DBAuth::default();
		db.new_user("john12", "john12", Role::Super).unwrap();
		db.new_user("grandma", "grandma's pass", Role::Member)
			.unwrap();
		db.new_service(
			"john12",
			"screen",
			"screen's pass",
			[CAP_STATUS_READ.into()].into(),
		)
		.unwrap();
		Arc::new(RwLock::new(db))
	}

	fn build(method: &str, uri: &str) -> axum::http::request::Builder {
		Request::builder()
			.method(method)
			.uri(uri)
			.header("Host", "auth.local")
			.header("X-Real-Ip", "1.2.3.4")
			.header("content-type", "application/json")
	}

	/// The `auth=<token>` part of a `Set-Cookie`, if there is one.
	fn cookie_of(res: &axum::response::Response) -> Option<String> {
		res
			.headers()
			.get(header::SET_COOKIE)?
			.to_str()
			.ok()?
			.split(';')
			.next()
			.map(|v| v.to_owned())
	}

	async fn call(
		db: &LockedAtomic<DBAuth>,
		req: Request<Body>,
	) -> axum::response::Response {
		app(db.clone()).oneshot(req).await.unwrap()
	}

	async fn login_as(db: &LockedAtomic<DBAuth>, user: &str, pass: &str) -> String {
		let res = call(
			db,
			build("POST", "/login")
				.body(Body::from(
					json!({ "user": user, "pass": pass }).to_string(),
				))
				.unwrap(),
		)
		.await;
		assert_eq!(res.status(), StatusCode::OK, "login as {user}");
		cookie_of(&res).expect("a Set-Cookie")
	}

	async fn body_json(res: axum::response::Response) -> Value {
		let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
			.await
			.unwrap();
		serde_json::from_slice(&bytes).unwrap()
	}

	/// **A box with no readable record refuses at the door, not at the
	/// unwinder.** A missing record is an environmental state, and every
	/// login path — `/login` here, invite redemption and refresh through
	/// the same `mint` — has a sentence for it.
	///
	/// The state is this router's own ([`Record::none`]), not the process's:
	/// it used to delete `<pool>/fed/doc.json` for the length of a request,
	/// and every other test's `resolve` in the same process watched the file
	/// go and answered `public` at random. A record with no source is the
	/// same fact, privately.
	#[tokio::test]
	async fn a_box_with_no_readable_record_refuses_at_the_login_door() {
		let db = household();
		let state = auth::serve::AppState {
			db: db.clone(),
			ceremony: Arc::new(crate::fed::Ceremony::unfederated()),
			record: Arc::new(Record::none()),
			pair: Arc::new(crate::pair::Pairing::open()),
		};

		let res = app_of(state)
			.oneshot(
				build("POST", "/login")
					.body(Body::from(
						json!({ "user": "grandma", "pass": "grandma's pass" }).to_string(),
					))
					.unwrap(),
			)
			.await
			.unwrap();

		assert_eq!(res.status(), StatusCode::FORBIDDEN, "no record, no session");
		let body = axum::body::to_bytes(res.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_eq!(
			String::from_utf8(body.to_vec()).unwrap(),
			"There is no record in force on this box, so there is nothing to \
			 sign you in with.",
			"the door's own sentence, not a panic"
		);
	}

	#[tokio::test]
	async fn invite_redeem_lands_the_member_logged_in() {
		// This nina's cookies must verify, so no watermark may name her.
		let _unrevoked = crate::test_env::unrevoked_guard();
		let db = household();
		let minted = db
			.wlock()
			.new_invite("john12", InviteSet {
				user: "nina".into(),
				..Default::default()
			})
			.unwrap();

		// The landing page asks what the link is for.
		let peek = call(
			&db,
			build(
				"GET",
				&format!("/invite?i={}&s={}", minted.id, minted.secret),
			)
			.body(Body::empty())
			.unwrap(),
		)
		.await;
		assert_eq!(peek.status(), StatusCode::OK);
		assert_eq!(body_json(peek).await["user"], json!("nina"));

		// The invitee picks a password.
		let redeem = || {
			build("POST", "/invite")
				.body(Body::from(
					json!({
						"id": minted.id.to_quint(),
						"secret": minted.secret,
						"pass": "nina's pass",
					})
					.to_string(),
				))
				.unwrap()
		};
		let res = call(&db, redeem()).await;
		assert_eq!(res.status(), StatusCode::OK);
		let cookie = cookie_of(&res).expect("redeeming logs you in");

		// ...and is a member from that same response on.
		let who = call(
			&db,
			build("GET", "/user")
				.header("Cookie", &cookie)
				.body(Body::empty())
				.unwrap(),
		)
		.await;
		assert_eq!(who.status(), StatusCode::OK);
		let who = body_json(who).await;
		assert_eq!(who["user"], json!("nina"));
		assert_eq!(who["admin"], Value::Null, "a member, nothing more");

		// The link names nina for good: redeeming it again is the same claim —
		// a fresh password on the one member — not a burn and not a second
		// person (W6: pending users, not bearer coupons).
		assert_eq!(
			call(&db, redeem()).await.status(),
			StatusCode::OK,
			"the same claimant redeeming again is idempotent"
		);
		login_as(&db, "nina", "nina's pass").await;

		// And the logins are visible in auth's admin: two redemptions and the
		// explicit login, all listed.
		let db = db.rlock();
		assert_eq!(
			db.users
				.get("nina")
				.unwrap()
				.rlock()
				.sessions_live(get_secs())
				.len(),
			3,
			"both redeem's tokens and the login's"
		);
	}

	/// The one door a device knocks on, and the one thing it changes: a key
	/// gets a name. It reads nothing, unseals nothing, and can only ever
	/// enrol as whoever the token in its hand already is.
	#[tokio::test]
	async fn a_device_enrols_as_whoever_holds_the_token() {
		// Grandma's cookie must verify — the read half, before the device
		// registry's lock, in the same order every writer takes them.
		let _unrevoked = crate::test_env::unrevoked_guard();
		let _devices = crate::test_env::devices_guard();
		let db = household();
		crate::device::publish(Default::default());
		let phone = client::secret::DeviceKey::mint();
		let enroll = |cookie: Option<String>| {
			let mut req = build("POST", "/user/device");
			if let Some(cookie) = cookie {
				req = req.header("Cookie", cookie);
			}
			req
				.body(Body::from(json!({ "key": phone.public() }).to_string()))
				.unwrap()
		};

		// Nobody in particular enrols nothing: there is no name to file it
		// under, and "public" is not a member.
		assert_ne!(call(&db, enroll(None)).await.status(), StatusCode::OK);
		assert_eq!(crate::device::user_of(phone.public()), None);

		let cookie = login_as(&db, "grandma", "grandma's pass").await;
		let res = call(&db, enroll(Some(cookie.clone()))).await;
		assert_eq!(res.status(), StatusCode::OK);
		assert_eq!(
			crate::device::user_of(phone.public()).as_deref(),
			Some("grandma"),
			"and every other slepau can now attribute what this phone signs"
		);

		// Every login re-enrols; saying so twice is a heartbeat, not an error
		// a member would ever see.
		assert_eq!(
			call(&db, enroll(Some(cookie))).await.status(),
			StatusCode::OK
		);
		let db_r = db.rlock();
		assert_eq!(db_r.users.get("grandma").unwrap().rlock().devices.len(), 1);
		drop(db_r);

		// Nonsense is refused rather than filed.
		let bad = call(
			&db,
			build("POST", "/user/device")
				.header("Cookie", login_as(&db, "grandma", "grandma's pass").await)
				.body(Body::from(json!({ "key": "nope" }).to_string()))
				.unwrap(),
		)
		.await;
		assert_ne!(bad.status(), StatusCode::OK);

		crate::device::publish(Default::default());
	}

	/// **A device says where to wake it, and can take it back.**
	///
	/// The endpoint rides the enrolment because a login is the one moment a
	/// device is certainly holding a good token — which also makes the
	/// enrolment the one place it can change its mind. A phone that turned
	/// notifications off sends `null` and stops being rung
	/// (`docs/notifications.md`).
	#[tokio::test]
	async fn a_device_registers_where_to_wake_it_and_can_take_it_back() {
		let _unrevoked = crate::test_env::unrevoked_guard();
		let _devices = crate::test_env::devices_guard();
		let db = household();
		crate::device::publish(Default::default());
		crate::push::publish(Default::default());
		let phone = client::secret::DeviceKey::mint();
		let cookie = login_as(&db, "grandma", "grandma's pass").await;
		let enroll = |body: Value| {
			build("POST", "/user/device")
				.header("Cookie", cookie.clone())
				.body(Body::from(body.to_string()))
				.unwrap()
		};

		// It round-trips: the endpoint the device handed us is the endpoint
		// every other slepau resolves an audience to.
		let res = call(
			&db,
			enroll(json!({
				"key": phone.public(),
				"push": { "kind": "unifiedpush", "endpoint": "https://up.example/gran" },
			})),
		)
		.await;
		assert_eq!(res.status(), StatusCode::OK);
		let rows = crate::push::published();
		assert_eq!(rows.len(), 1, "{rows:?}");
		assert_eq!(rows[0].user, "grandma");
		assert_eq!(rows[0].endpoint, "https://up.example/gran");
		assert_eq!(rows[0].kind, "unifiedpush");
		assert_eq!(rows[0].role, "member");

		// The same key with a new address moves house — a login re-enrols, so
		// a distributor that handed out a fresh URL must not leave the old one
		// behind ringing nothing.
		let res = call(
			&db,
			enroll(json!({
				"key": phone.public(),
				"push": { "kind": "unifiedpush", "endpoint": "https://ntfy.example/gran" },
			})),
		)
		.await;
		assert_eq!(res.status(), StatusCode::OK);
		let rows = crate::push::published();
		assert_eq!(rows.len(), 1, "one phone is one row, not two: {rows:?}");
		assert_eq!(rows[0].endpoint, "https://ntfy.example/gran");

		// `null` is how it withdraws...
		let res = call(&db, enroll(json!({ "key": phone.public(), "push": null }))).await;
		assert_eq!(res.status(), StatusCode::OK);
		assert!(
			crate::push::published().is_empty(),
			"a phone that turned notifications off has to stop being rung"
		);

		// ...and so is saying nothing at all, which is every client that was
		// written before any of this existed.
		call(
			&db,
			enroll(json!({
				"key": phone.public(),
				"push": { "kind": "unifiedpush", "endpoint": "https://up.example/gran" },
			})),
		)
		.await;
		assert_eq!(crate::push::published().len(), 1);
		let res = call(&db, enroll(json!({ "key": phone.public() }))).await;
		assert_eq!(res.status(), StatusCode::OK);
		assert!(crate::push::published().is_empty());

		// The key itself never moved through any of it: the enrolment is
		// still the enrolment.
		assert_eq!(
			crate::device::user_of(phone.public()).as_deref(),
			Some("grandma")
		);

		// Half an address is not an address. Refused rather than filed, so
		// nobody debugs a phone that never rings by reading a registry row
		// that looks fine.
		let bad = call(
			&db,
			enroll(json!({ "key": phone.public(), "push": { "kind": "", "endpoint": "" } })),
		)
		.await;
		assert_ne!(bad.status(), StatusCode::OK);

		crate::device::publish(Default::default());
		crate::push::publish(Default::default());
	}

	/// The home door's refresh: an enrolled device gets a fresh member
	/// session with no password and no token in hand; a stranger, a stale
	/// window and a bent proof get the door.
	#[tokio::test]
	async fn an_enrolled_device_renews_its_session_at_the_door() {
		let _unrevoked = crate::test_env::unrevoked_guard();
		let _devices = crate::test_env::devices_guard();
		let db = household();
		crate::device::publish(Default::default());
		let laptop = client::secret::DeviceKey::mint();
		let ask = |request: &client::envelope::MintRequest| {
			build("POST", "/refresh")
				.body(Body::from(serde_json::to_string(request).unwrap()))
				.unwrap()
		};
		let now = get_secs();

		// Not enrolled yet: nobody here knows this key.
		let request =
			client::envelope::MintRequest::new("grandma", "auth.local", &laptop, now, 600);
		assert_eq!(
			call(&db, ask(&request)).await.status(),
			StatusCode::UNAUTHORIZED
		);

		// Enrol it the way a login does — with a good token — then ask again
		// with nothing but the key.
		let cookie = login_as(&db, "grandma", "grandma's pass").await;
		let enrolled = call(
			&db,
			build("POST", "/user/device")
				.header("Cookie", cookie)
				.body(Body::from(json!({ "key": laptop.public() }).to_string()))
				.unwrap(),
		)
		.await;
		assert_eq!(enrolled.status(), StatusCode::OK);
		let res = call(&db, ask(&request)).await;
		assert_eq!(res.status(), StatusCode::OK);
		let envelope: client::envelope::Envelope =
			serde_json::from_value(body_json(res).await).unwrap();
		assert_eq!(envelope.id, request.id, "the answer wears the ask's name");
		let token =
			String::from_utf8(envelope.unseal(&laptop).expect("ours to open")).unwrap();
		// …and it is a real session: the token opens the member doors.
		let me = call(
			&db,
			build("GET", "/user")
				.header("Cookie", format!("auth={token}"))
				.body(Body::empty())
				.unwrap(),
		)
		.await;
		assert_eq!(me.status(), StatusCode::OK);
		assert_eq!(body_json(me).await["user"], "grandma");

		// A window that already closed, and a proof that was bent in transit.
		let stale = client::envelope::MintRequest::new(
			"grandma",
			"auth.local",
			&laptop,
			now - 9_000,
			600,
		);
		assert_eq!(
			call(&db, ask(&stale)).await.status(),
			StatusCode::UNAUTHORIZED
		);
		let mut bent = request.clone();
		bent.user = "john12".into();
		assert_eq!(
			call(&db, ask(&bent)).await.status(),
			StatusCode::UNAUTHORIZED
		);

		crate::device::publish(Default::default());
	}

	#[tokio::test]
	async fn status_is_gated_on_the_capability() {
		let _unrevoked = crate::test_env::unrevoked_guard();
		let db = household();

		let anonymous = call(&db, build("GET", "/status").body(Body::empty()).unwrap()).await;
		assert_eq!(anonymous.status(), StatusCode::FORBIDDEN);

		let capless = login_as(&db, "grandma", "grandma's pass").await;
		let res = call(
			&db,
			build("GET", "/status")
				.header("Cookie", &capless)
				.body(Body::empty())
				.unwrap(),
		)
		.await;
		assert_eq!(
			res.status(),
			StatusCode::FORBIDDEN,
			"a member without the cap is refused"
		);

		// The safety screen's account, which is neither admin nor super.
		let service = login_as(&db, "screen", "screen's pass").await;
		let res = call(
			&db,
			build("GET", "/status")
				.header("Cookie", &service)
				.body(Body::empty())
				.unwrap(),
		)
		.await;
		assert_eq!(res.status(), StatusCode::OK);
		let stats = body_json(res).await;
		assert_eq!(stats["users"], json!(3));
		assert_eq!(stats["admins"], json!(1));

		// And an admin still gets in, by short-circuit rather than by cap —
		// through the same door as everyone: the record says what you are.
		let admin = login_as(&db, "john12", "john12").await;
		let res = call(
			&db,
			build("GET", "/status")
				.header("Cookie", &admin)
				.body(Body::empty())
				.unwrap(),
		)
		.await;
		assert_eq!(res.status(), StatusCode::OK);
	}

	/// **A claim that wouldn't read back can't brick the box.**
	///
	/// The door refuses a claim that wouldn't read back
	/// (`DBAuth::mod_knobs`), but one can still land in a record past it —
	/// a peer's fact, a hand-edited row — and the token is the wrong place
	/// to carry it: every member's next login would die in every slepau's
	/// middleware, the admin's included, and nobody could reach the
	/// settings to fix it. So mint keeps it out of the token, loudly, and
	/// the login goes through.
	#[tokio::test]
	async fn a_claim_that_wouldnt_read_back_stays_out_of_the_token() {
		let _unrevoked = crate::test_env::unrevoked_guard();
		let db = household();
		// Straight into the record, past the door.
		db.wlock()
			.claims
			.insert("media_limit".into(), json!("10gb"));

		let cookie = login_as(&db, "grandma", "grandma's pass").await;
		let who = body_json(
			call(
				&db,
				build("GET", "/user")
					.header("Cookie", &cookie)
					.body(Body::empty())
					.unwrap(),
			)
			.await,
		)
		.await;
		assert_eq!(who["user"], json!("grandma"), "the login goes through");
		assert_eq!(
			who["media_limit"],
			Value::Null,
			"and the limit nobody could read is not in the token"
		);
	}

	#[test]
	fn referer_same_host_only() {
		let host = "example.com";
		let mut headers = HeaderMap::new();

		// No referer at all
		assert_eq!(safe_referer(&headers, host), "/");

		// Same host is honored
		headers.insert(
			"Referer",
			HeaderValue::from_static("https://example.com/dashboard"),
		);
		assert_eq!(
			safe_referer(&headers, host),
			"https://example.com/dashboard"
		);

		// Different host is not
		headers.insert("Referer", HeaderValue::from_static("https://evil.com/"));
		assert_eq!(safe_referer(&headers, host), "/");

		// Same-host-looking suffix on another host is not
		headers.insert(
			"Referer",
			HeaderValue::from_static("https://example.com.evil.com/"),
		);
		assert_eq!(safe_referer(&headers, host), "/");

		// Non-ASCII bytes don't panic, and aren't honored
		headers.insert("Referer", HeaderValue::from_bytes(&[0xff, 0xfe]).unwrap());
		assert_eq!(safe_referer(&headers, host), "/");
	}

	/// The audit's headline defect: `auth_revoke` used to log the revoked
	/// user as the actor, losing who did it. The v2 rule puts the admin
	/// in the actor column and the target in `subject`. This drives the
	/// real handler and reads the record back.
	///
	/// `own_home_since` is what makes that honest: the window starts before
	/// the handler runs, so only a record *this* run wrote can answer.
	#[tokio::test]
	async fn revoke_logs_admin_as_actor_and_target_as_subject() {
		let _guard = crate::test_env::revoked_guard();
		// A revocation republishes the device registry too.
		let _devices = crate::test_env::devices_guard();
		let since = common::test_env::own_home_since();
		let db = household();

		// john12 (the house's super) revokes grandma.
		let claims = auth::UserClaims {
			user: "john12".into(),
			role: Role::Super,
			..Default::default()
		};
		let ip = ClientIp(std::net::IpAddr::from([203, 0, 113, 7]));
		let res = admin::post_revoke_user(
			axum::extract::Path("grandma".to_owned()),
			State(db.clone()),
			Extension(claims),
			ip,
		)
		.await;
		assert!(res.is_ok(), "revoke should succeed");

		let records = common::test_env::logged_since("auth_revoke", since);
		let v = records
			.iter()
			.find(|r| r.subject.as_deref() == Some("grandma"))
			.expect("the revoke should have logged an auth_revoke record");
		assert_eq!(v.user.as_deref(), Some("john12"), "actor is the admin");
		assert_eq!(v.ip, "203.0.113.7");
		// The custody columns and nothing else: no resource was touched.
		assert_eq!(v.id, None);
		assert_eq!(v.bytes, None);

		// Leave the process-wide files the way we found them: another test's
		// grandma logs in without holding this guard.
		crate::revoke::publish(Default::default());
		crate::device::publish(Default::default());
	}

	/// **A back-office edit that revokes logs too.** `PUT /user/{id}` is the
	/// other door onto the watermark — a demotion, `active` off, a new
	/// password, caps shrinking — and it wrote no record while the revoke
	/// button did, so tokens could die with nothing in the box's log to
	/// explain it. Actor = the admin, subject = the person edited, the same
	/// halves `auth_revoke` keeps.
	#[tokio::test]
	async fn a_revoking_edit_logs_the_admin_and_the_person_edited() {
		let _guard = crate::test_env::revoked_guard();
		// A revocation republishes the device registry too.
		let _devices = crate::test_env::devices_guard();
		let since = common::test_env::own_home_since();
		let db = household();

		// john12 (the house's super) deactivates grandma — a demotion in the
		// one field that matters here, and one that revokes.
		let claims = auth::UserClaims {
			user: "john12".into(),
			role: Role::Super,
			..Default::default()
		};
		let ip = ClientIp(std::net::IpAddr::from([203, 0, 113, 7]));
		let res = admin::put_user(
			axum::extract::Path("grandma".to_owned()),
			State(db.clone()),
			Extension(claims),
			ip,
			Json(UserSet {
				active: Some(false),
				..Default::default()
			}),
		)
		.await;
		assert!(res.is_ok(), "deactivating a member should succeed");

		let records = common::test_env::logged_since("auth_user_mod", since);
		let v = records
			.iter()
			.find(|r| r.subject.as_deref() == Some("grandma"))
			.expect("the edit should have logged an auth_user_mod record");
		assert_eq!(v.user.as_deref(), Some("john12"), "actor is the admin");
		assert_eq!(v.ip, "203.0.113.7");

		// Leave the process-wide files the way we found them: the edit
		// revoked grandma, and another test's grandma logs in without
		// holding this guard.
		crate::revoke::publish(Default::default());
		crate::device::publish(Default::default());
	}

	/// Reconnaissance and a failed signup are different facts, so they are
	/// different keys now: peeking at a link that isn't one lands under
	/// `auth_invite_peek_error`, and nothing else.
	#[tokio::test]
	async fn a_bad_invite_peek_logs_its_own_key() {
		let since = common::test_env::own_home_since();
		let db = household();

		let peeked = invite_peek(
			Query(InviteQuery {
				i: crate::db::invite::InviteId::from(404u32),
				s: "not the secret".into(),
			}),
			State(db),
			ClientIp(std::net::IpAddr::from([203, 0, 113, 8])),
		)
		.await;
		assert!(peeked.is_err(), "a link that isn't one is refused");

		let peeks = common::test_env::logged_since("auth_invite_peek_error", since);
		assert!(
			peeks.iter().any(|r| r.ip == "203.0.113.8"),
			"the peek should log auth_invite_peek_error, got {peeks:?}"
		);
		assert!(
			common::test_env::logged_since("auth_invite_error", since).is_empty(),
			"the merged key is retired"
		);
	}
}
