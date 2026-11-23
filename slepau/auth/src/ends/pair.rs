//! **The pairing door** (`docs/vidni.md` §7.9): a code on a wall, a hand's
//! signature, and a session collected exactly once.
//!
//! Four doors, and each is the smallest shape that can carry its fact:
//!
//! ```text
//! POST /pair                  mint a code + a private handle   PUBLIC, limited
//! GET  /pair/{code}           what a hand is about to approve  (member)
//! POST /pair/{code}/approve   the hand's signature lands it    (member)
//! POST /pair/{code}/collect   the screen's one poll            PUBLIC, held
//! POST /user/device/forget    "Forget this screen"             (member)
//! ```
//!
//! **Why the mint is public and the approval is not.** The screen that mints
//! has no session — that is the whole problem — so the door it knocks on is
//! public, rate-limited like `/login` and every other way into the house.
//! The approval is the opposite: only a hand already holding a session may
//! sign it, and the signature must come from a device the roster has
//! enrolled to that same member. Reading a code off a television therefore
//! buys nothing: the reader can approve only as themselves, and only their
//! own device's key signs.
//!
//! **The binding is the row's `device_pub`.** The approval's payload is
//! built from the pending row, never from the request: the hand signs the
//! key the screen minted, and the box enrols exactly that key under the
//! approving member. A stolen code cannot be replayed onto another device,
//! because the signature would name a different key than the row holds.
//!
//! **Forget this screen** is the device registry's own road: the row's
//! token carries the screen's key (`device` claim), and `session::resolve`
//! refuses a token whose device is no longer enrolled. Removing the key
//! from the member's record is therefore a real, immediate revocation for
//! that one screen — the hand that presses it is not signed out with it.

use std::sync::Arc;

use auth::{
	UserClaims,
	db::DBAuth,
	pair::{Facts, Held, Pairing, Poll},
	serve::AppState,
	session::Record,
	user::Role,
};
use axum::{
	Json, Router,
	extract::{Extension, Path, State},
	http::header,
	response::{IntoResponse, Response},
	routing::{get, post},
};
use common::{
	client_ip::ClientIp,
	utils::{DbError, LockRecover, LockedAtomic, hostname_normalize},
	vreji::log_actor,
};
use hyper::StatusCode;
use log::info;
use serde::{Deserialize, Serialize};

/// Every pairing door a stranger reaches, **minus the limiter**. `serve`
/// mounts this inside its own governor, so the mint is limited exactly as a
/// login is.
pub fn public_routes() -> Router<AppState> {
	Router::new().route("/pair", post(post_mint))
}

/// The hand's half: look at the row, then sign it. Both are member doors —
/// someone who has not joined the family has nothing to approve it with.
pub fn member_routes() -> Router<AppState> {
	Router::new()
		.route("/pair/{code}", get(get_facts))
		.route("/pair/{code}/approve", post(post_approve))
}

/// The screen's poll. Its own route set so `serve` can give it a poll's
/// limiter rather than the mint's: a screen asks every few seconds for a
/// minute, and the mint's bucket would answer `429` halfway through.
pub fn collect_routes() -> Router<AppState> {
	Router::new().route("/pair/{code}/collect", post(post_collect))
}

/// **Forget this screen.** Self-scoped like `/user/device`, for the same
/// reason: the device belongs to the member whose token is asking.
pub fn self_routes() -> Router<AppState> {
	Router::new().route("/user/device/forget", post(post_forget))
}

/// What a screen posts to draw a code: its own public key, and a name it
/// would like the hand to see (it has no input, so the name is a suggestion,
/// never a setting — §7.4's name is the stage row's).
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct MintSet {
	pub device_pub: String,
	pub name: String,
}

/// **Public.** A device with no session draws its six characters.
///
/// The key is checked here, at the door, because a row bound to nothing is a
/// row that could be approved onto anything. The name is clipped: the hand
/// reads it, and a screen that posted a paragraph is a screen that would put
/// a paragraph in a picker.
pub async fn post_mint(
	State(pair): State<Arc<Pairing>>,
	ip: ClientIp,
	Json(v): Json<MintSet>,
) -> Result<Json<auth::pair::Mint>, DbError> {
	if !auth::device::is_key(v.device_pub.trim()) {
		return Err(DbError::Refused(
			"That isn't a device key. The screen should try again.".into(),
		));
	}
	let name: String = v.name.trim().chars().take(80).collect();
	let minted = pair
		.mint(v.device_pub.trim(), name.trim())
		.map_err(DbError::Refused)?;
	info!(
		"A screen drew pairing code {} (expires {}), from {}",
		minted.code, minted.expires, ip.0
	);
	log_actor("auth_pair_mint", ip.0, "public");
	Ok(Json(minted))
}

/// **Member.** What the hand is signing: the screen's key and suggested name.
pub async fn get_facts(
	Path(code): Path<String>,
	State(pair): State<Arc<Pairing>>,
) -> Result<Json<Facts>, DbError> {
	pair.peek(&code).map(Json).map_err(DbError::Refused)
}

/// What a hand posts once it has read the code and signed the row's facts.
#[derive(Deserialize)]
pub struct ApproveSet {
	/// The moment the hand signed, epoch milliseconds. Part of the payload,
	/// and checked against the door's clock so a signature is not a standing
	/// order.
	pub at: u64,
	/// The hand device's public key, hex — enrolled to the member asking.
	pub by: String,
	/// Hex Ed25519 over [`auth::pair::payload`].
	pub sig: String,
}

/// What an approval answers — no token: the screen collects that, and only
/// the holder of the handle can.
#[derive(Serialize)]
pub struct Approved {
	pub code: String,
	pub user: String,
	pub name: String,
}

/// **Member.** The click that enrols the screen.
///
/// The order is the safety: the row's facts are read first (so the payload
/// is the code's, not the request's), the signature is checked against the
/// hand device, that device is checked against the member asking, and only
/// then does the screen's key enter the roster. A refusal anywhere leaves
/// the row pending; nothing was enrolled.
pub async fn post_approve(
	Path(code): Path<String>,
	State(db): State<LockedAtomic<DBAuth>>,
	State(pair): State<Arc<Pairing>>,
	State(record): State<Arc<Record>>,
	Extension(claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<ApproveSet>,
) -> Result<Json<Approved>, DbError> {
	let facts = pair.peek(&code).map_err(DbError::Refused)?;

	// The signature is over the row's facts and the hand's own moment.
	let now = pair.now();
	if now.abs_diff(v.at) > auth::pair::PAIR_TTL_MS {
		return Err(DbError::Refused(
			"That approval is stale. Approve the code while it is on the screen.".into(),
		));
	}
	let signed = auth::pair::payload(&facts.device_pub, &facts.name, v.at);
	if !client::secret::verify(&v.by, signed.as_bytes(), &v.sig) {
		return Err(DbError::Refused(
			"That approval isn't signed by the phone that sent it. Nothing was \
			 enrolled."
				.into(),
		));
	}
	// The signer must be a device the roster already knows is this member's.
	// A good signature under a stranger's key is a stranger.
	if auth::device::user_of(&v.by).as_deref() != Some(claims.user.as_str()) {
		return Err(DbError::Refused(format!(
			"{}'s phone isn't enrolled here as theirs. Sign in on it again, then \
			 approve the screen.",
			claims.user
		)));
	}

	// The member the screen will belong to, and the record the session signs
	// under.
	let (user, box_claims, max_age) = {
		let db = db.rlock();
		let user = db
			.users
			.get(&claims.user)
			.ok_or_else(|| {
				DbError::Refused(
					"That member isn't in this family any more. Nothing was \
					 enrolled."
						.into(),
				)
			})?
			.rlock()
			.clone();
		(user, db.claims.clone(), db.max_age)
	};
	if !user.active {
		return Err(DbError::Refused(
			"That member is deactivated here. Nothing was enrolled.".into(),
		));
	}

	// **The claim on the code comes first** (§7.9, and this file's own promise):
	// the row's expiry and its single use are the race this door has to lose
	// cleanly, so `hold` runs before anything is enrolled or recorded — a refusal
	// here leaves the row pending, the roster untouched and no session written.
	let minted = crate::ends::mint_for(
		&record,
		&user,
		&box_claims,
		Role::Member,
		max_age,
		Some(&facts.device_pub),
	)?;
	let screen = client::secret::device_id(&facts.device_pub).unwrap_or_else(|| "?".into());
	pair
		.hold(&code, Held {
			token: minted.token,
			user: user.user.clone(),
			at: minted.at,
			exp: minted.exp,
		})
		.map_err(DbError::Refused)?;

	db.rlock()
		.enroll_device(&claims.user, &facts.device_pub, None)?;
	db.rlock().record_session(
		&user.user,
		minted.at,
		minted.exp,
		&ip.0.to_string(),
		&format!("paired screen {screen}"),
	);

	auth::serve::conf().notify_saved();
	info!(
		"Screen {screen} approved by {} with code {} — waiting for it to collect.",
		user.user, facts.code
	);
	log_actor("auth_pair_approve", ip.0, &user.user);
	Ok(Json(Approved {
		code: facts.code,
		user: user.user,
		name: facts.name,
	}))
}

/// What a screen posts to collect: its private handle. The code is in the
/// path so a stale screen cannot collect a row that has been re-drawn.
#[derive(Deserialize)]
pub struct CollectSet {
	pub handle: String,
}

/// A poll's answer. `pending` is the 202; the 200 is [`Collected`].
#[derive(Serialize)]
pub struct Polling {
	pub pending: bool,
}

/// What a screen gets exactly once: the token, who it is, and the code it
/// collected with (the screen checks that the code is the one it is drawing
/// after a re-mint raced the approval).
#[derive(Serialize)]
pub struct Collected {
	pub token: String,
	pub user: String,
	pub code: String,
}

/// **Public.** The screen's one question, every few seconds for a minute.
///
/// `202` while nobody has approved; `200` with the token exactly once; a
/// sentence for a handle this box doesn't hold. The `Set-Cookie` is a
/// login's own — the token is dressed the same way, so a browser screen
/// lands signed in with the page's next load and an app screen takes the
/// token from the body.
pub async fn post_collect(
	Path(code): Path<String>,
	axum_extra::TypedHeader(host): axum_extra::TypedHeader<axum_extra::headers::Host>,
	State(pair): State<Arc<Pairing>>,
	ip: ClientIp,
	Json(v): Json<CollectSet>,
) -> Result<Response, DbError> {
	let held = match pair.collect(&code, &v.handle).map_err(DbError::Refused)? {
		Poll::Pending => {
			return Ok((StatusCode::ACCEPTED, Json(Polling { pending: true })).into_response());
		},
		Poll::Ready(held) => held,
	};
	let host = hostname_normalize(host.hostname()).to_owned();
	let max_age = held.exp.saturating_sub(held.at) as usize;
	let cookie = crate::ends::session_cookie(&held.token, max_age, &host);
	info!(
		"Screen collected its session as '{}' with code {}.",
		held.user, code
	);
	log_actor("auth_pair_collect", ip.0, &held.user);
	Ok(
		(
			[(header::SET_COOKIE, cookie)],
			Json(Collected {
				token: held.token,
				user: held.user,
				code,
			}),
		)
			.into_response(),
	)
}

/// What a hand posts to forget a screen: the device id the picker shows (the
/// proquint), or the full key when the caller has it.
#[derive(Deserialize)]
pub struct ForgetSet {
	pub device: String,
}

#[derive(Serialize)]
pub struct Forgotten {
	pub user: String,
	pub device: String,
}

/// **Forget this screen** (§7.9, §7.10 item 3).
///
/// Resolves the name the picker knows — a device's proquint — to the key in
/// the roster, then removes that key. The screen's session token names the
/// key, and `session::resolve` refuses it the moment the key is gone, so the
/// screen's next request is nobody's and it drops back to pairing. The
/// member's other devices are untouched: this is a screen, not a sign-out.
pub async fn post_forget(
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<ForgetSet>,
) -> Result<Json<Forgotten>, DbError> {
	let wanted = v.device.trim();
	if wanted.is_empty() {
		return Err(DbError::Refused(
			"Name the screen to forget — the picker shows its id.".into(),
		));
	}
	let key = {
		let db = db.rlock();
		let table = db.devices();
		if table.contains_key(wanted) {
			wanted.to_owned()
		} else {
			let found: Vec<String> = table
				.keys()
				.filter(|key| client::secret::device_id(key).as_deref() == Some(wanted))
				.cloned()
				.collect();
			match found.len() {
				1 => found.into_iter().next().unwrap(),
				0 => {
					return Err(DbError::Refused(
						"That device isn't enrolled here — it may already be forgotten.".into(),
					));
				},
				_ => {
					return Err(DbError::Refused(format!(
						"More than one enrolled device is called '{wanted}'. Use the \
						 full key from the roster."
					)));
				},
			}
		}
	};
	let owner = db.rlock().forget_device(&claims.user, &key)?;
	auth::serve::conf().notify_saved();
	info!(
		"Screen {wanted} forgotten by {} (it was {owner}'s).",
		claims.user
	);
	log_actor("auth_pair_forget", ip.0, &claims.user);
	Ok(Json(Forgotten {
		user: owner,
		device: key,
	}))
}

#[cfg(test)]
mod tests;
