use std::collections::BTreeSet;

use auth::{
	CAP_STATUS_READ, UserClaims,
	db::{
		DBAuth,
		get::AnyFilter,
		invite::{InviteId, InviteSet},
		stats::DBAuthStats,
	},
	user::UserSet,
};
use axum::{
	Json,
	extract::{Extension, Path, Query, State},
	response::IntoResponse,
};
use common::{
	client_ip::ClientIp,
	utils::{DbError, LockRecover, LockedAtomic},
	vreji::{log_actor, log_actor_subject},
};
use log::info;
use serde::{Deserialize, Serialize};

// NEW
pub async fn post_user(
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	Json((user, pass)): Json<(String, String)>,
) -> Result<impl IntoResponse, DbError> {
	{
		let db = db.rlock();
		db.assert_admin(&user_claims.user)?;
	}
	db.wlock().new_user(&user, &pass, Default::default())?;
	auth::serve::conf().notify_saved();
	info!("New user {} created by {}", user, user_claims.user);
	Ok(())
}

/// A service account is *just a user with caps*.
///
/// There is deliberately no second user type: it logs in with a password
/// like anyone else and carries no session semantics of its own. The only
/// thing that makes it a service is that a human never types its password
/// and it is granted capabilities instead of a face.
///
/// The one that ships today is the safety screen's status reader, holding
/// [`CAP_STATUS_READ`] and nothing else.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ServiceSet {
	pub user: String,
	pub pass: String,
	pub caps: BTreeSet<String>,
}
pub async fn post_service(
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<ServiceSet>,
) -> Result<impl IntoResponse, DbError> {
	db.wlock()
		.new_service(&user_claims.user, &v.user, &v.pass, v.caps)?;
	auth::serve::conf().notify_saved();
	info!(
		"New service account {} created by {}",
		v.user, user_claims.user
	);
	log_actor_subject("auth_service_new", ip.0, &user_claims.user, &v.user);
	Ok(())
}

// INVITES
/// Mints a single-use enrollment link. The secret comes back once, here,
/// and is never readable again.
pub async fn post_invite(
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<InviteSet>,
) -> Result<impl IntoResponse, DbError> {
	let out = db.wlock().new_invite(&user_claims.user, v)?;
	auth::serve::conf().notify_saved();
	info!("New invite {} created by {}", out.id, user_claims.user);
	log_actor("auth_invite_new", ip.0, &user_claims.user);
	Ok(Json(out))
}
use auth::claims::WithClaims;

pub async fn get_invites(
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	Ok(Json(WithClaims::of(
		db.rlock().get_invites(&user_claims.user)?,
	)))
}
pub async fn del_invite(
	Path(id): Path<InviteId>,
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, DbError> {
	db.wlock().del_invite(&user_claims.user, id)?;
	auth::serve::conf().notify_saved();
	log_actor("auth_invite_del", ip.0, &user_claims.user);
	Ok(())
}

// REVOKE
/// Refuses every token already issued to this member.
///
/// Not a logout: the cookie stays in whatever browser holds it, and stops
/// being accepted the next time it is presented — everywhere, since every
/// slepau reads the same watermark.
pub async fn post_revoke_user(
	Path(user_id): Path<String>,
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, DbError> {
	db.rlock().revoke(&user_claims.user, &user_id)?;
	auth::serve::conf().notify_saved();
	info!("Sessions of {} revoked by {}", user_id, user_claims.user);
	log_actor_subject("auth_revoke", ip.0, &user_claims.user, &user_id);
	Ok(())
}

/// Read-only status, gated on [`CAP_STATUS_READ`].
///
/// The first real consumer of `caps` in the repo. It sits outside the
/// `only_admins` layer on purpose: the safety screen's service account is
/// neither admin nor super, it just holds one capability. Admins and
/// supers still pass, because [`UserClaims::can`] short-circuits for them.
pub async fn get_status(
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, DbError> {
	if !user_claims.can(CAP_STATUS_READ) {
		return Err(DbError::AuthError);
	}
	log_actor("auth_status", ip.0, &user_claims.user);
	Ok(Json(DBAuthStats::from(&*db.rlock())))
}

#[derive(Deserialize, Default)]
pub struct FilterQuery {
	any: Option<AnyFilter>,
	after: Option<String>,
}

// GET
pub async fn get_users(
	Query(filter): Query<FilterQuery>,
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	Ok(Json(WithClaims::of(db.rlock().get_users(
		&user_claims.user,
		filter.any,
		filter.after,
	)?)))
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "lowercase")]
pub enum Cursor {
	Before(String),
	After(String),
}
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct CursorQuery {
	pub cursor: Option<Cursor>,
	pub limit: usize,
}
impl Default for CursorQuery {
	fn default() -> Self {
		Self {
			cursor: None,
			limit: 10,
		}
	}
}

// PUT
/// **The one door that edits a person — and the other place a revocation
/// happens.** A demotion, `active` off, a new password or caps shrinking
/// publishes this box's watermark ([`DBAuth::mod_user`]), exactly as the
/// revoke button does.
///
/// It logs for that reason: `revoked.json`'s register counter moves for a
/// back-office edit just as it does for `POST /revoke`, and until this
/// wrote a record the only account of who turned somebody off — and why
/// their tokens stopped — was auth's own op-log, never the box's log. Actor
/// = the admin, subject = the person edited, the same halves `auth_revoke`
/// keeps.
pub async fn put_user(
	Path(user_id): Path<String>,
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<UserSet>,
) -> Result<impl IntoResponse, DbError> {
	db.wlock().mod_user(&user_claims.user, &user_id, v)?;
	auth::serve::conf().notify_saved();
	log_actor_subject("auth_user_mod", ip.0, &user_claims.user, &user_id);
	Ok(())
}

/// **The box settings** — the whole page in one answer: the schema, what is
/// in force, where each value came from, and what each address said last
/// time somebody dialled it (docs/auth_super.md, §9).
///
/// The keeper's, all of it (Decision 5): the route is in the super block and
/// the DB says so too, so a token that got past the router is refused here.
/// One request because the page is one page — and because auth answers 2/s
/// per IP, so a screen that asked a door per band would 429 on a slow phone.
pub async fn get_settings(
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	db.rlock().assert_super(&user_claims.user)?;
	Ok(Json(WithClaims::of(auth::knobs::view())))
}

/// **One group at a time.** A phone saving the models must not clobber the
/// sign-ins somebody set on the kitchen tablet a minute ago, and a page that
/// posted the whole table would make every save a last-writer-wins.
///
/// A `null` is *back to default*: the row goes and whatever the installer's
/// env said is what is underneath again (law 4 — a knob is a row only while
/// it is turned).
pub async fn put_settings(
	State(db): State<LockedAtomic<DBAuth>>,
	State(ceremony): State<std::sync::Arc<auth::fed::Ceremony>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<auth::knobs::GroupSet>,
) -> Result<impl IntoResponse, DbError> {
	let node = ceremony.me().unwrap_or_default();
	let mut db = db.wlock();
	db.mod_knobs(&user_claims.user, &node, &v)?;
	auth::serve::conf().notify_saved();
	log_actor("auth_settings", ip.0, &user_claims.user);
	Ok(())
}

// DEL
pub async fn del_user(
	Path(user_id): Path<String>,
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, DbError> {
	db.wlock().del_user(&user_claims.user, &user_id)?;
	auth::serve::conf().notify_saved();
	info!("{} deleted by {}", user_id, user_claims.user);
	// Actor = the admin, subject = the departed — like `auth_revoke`.
	log_actor_subject("auth_user_del", ip.0, &user_claims.user, &user_id);
	Ok(())
}

/// Hands a departed name to its next holder — super only, deliberate, and
/// named what it is: the new holder inherits the old one's tale.
pub async fn post_reclaim(
	Path(user_id): Path<String>,
	State(db): State<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(pass): Json<String>,
) -> Result<impl IntoResponse, DbError> {
	db.wlock()
		.reclaim_name(&user_claims.user, &user_id, &pass)?;
	auth::serve::conf().notify_saved();
	info!("{} reclaimed by {}", user_id, user_claims.user);
	log_actor_subject("auth_user_reclaim", ip.0, &user_claims.user, &user_id);
	Ok(())
}
