use std::collections::BTreeSet;

use auth::{
	db::{
		get::AnyFilter,
		invite::{InviteId, InviteSet},
		site::{AdminSet, SiteId, SiteSet},
		stats::DBAuthStats,
		DBAuth,
	},
	user::UserSet,
	UserClaims, CAP_STATUS_READ,
};
use axum::{
	extract::{Extension, Path, Query},
	response::IntoResponse,
	Json,
};
use common::{
	utils::{DbError, LockedAtomic},
	vreji::{log_actor, log_actor_subject},
};
use log::info;
use serde::{Deserialize, Serialize};

type ClientIp = axum_client_ip::XRealIp;

// NEW
pub async fn post_admin(
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	Json((user, pass)): Json<(String, String)>,
) -> Result<impl IntoResponse, DbError> {
	db.write().unwrap().new_admin(&user, &pass)?;
	info!("New admin {} created by {}", user, user_claims.user);
	Ok(())
}
pub async fn post_site(
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	let id = db.write().unwrap().new_site(&user_claims.user)?;
	info!("New site created by {}", user_claims.user);
	Ok(Json(id))
}
pub async fn post_user(
	Path(site_id): Path<SiteId>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	Json((user, pass)): Json<(String, String)>,
) -> Result<impl IntoResponse, DbError> {
	db.write().unwrap().new_user(&user, &pass, site_id)?;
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
	Path(site_id): Path<SiteId>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<ServiceSet>,
) -> Result<impl IntoResponse, DbError> {
	db.write().unwrap().new_service(
		&user_claims.user,
		site_id,
		&v.user,
		&v.pass,
		v.caps,
	)?;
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
	Path(site_id): Path<SiteId>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(v): Json<InviteSet>,
) -> Result<impl IntoResponse, DbError> {
	let out = db
		.write()
		.unwrap()
		.new_invite(&user_claims.user, site_id, v)?;
	info!("New invite {} created by {}", out.id, user_claims.user);
	log_actor("auth_invite_new", ip.0, &user_claims.user);
	Ok(Json(out))
}
pub async fn get_invites(
	Path(site_id): Path<SiteId>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	Ok(Json(
		db.read().unwrap().get_invites(&user_claims.user, site_id)?,
	))
}
pub async fn del_invite(
	Path((site_id, id)): Path<(SiteId, InviteId)>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, DbError> {
	db.write()
		.unwrap()
		.del_invite(&user_claims.user, site_id, id)?;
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
	Path((site_id, user_id)): Path<(SiteId, String)>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, DbError> {
	db.read()
		.unwrap()
		.revoke(&user_claims.user, &user_id, Some(site_id))?;
	info!("Sessions of {} revoked by {}", user_id, user_claims.user);
	log_actor_subject("auth_revoke", ip.0, &user_claims.user, &user_id);
	Ok(())
}
pub async fn post_revoke_admin(
	Path(user_id): Path<String>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, DbError> {
	db.read()
		.unwrap()
		.revoke(&user_claims.user, &user_id, None)?;
	info!(
		"Sessions of admin {} revoked by {}",
		user_id, user_claims.user
	);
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
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, DbError> {
	if !user_claims.can(CAP_STATUS_READ) {
		return Err(DbError::AuthError);
	}
	log_actor("auth_status", ip.0, &user_claims.user);
	Ok(Json(DBAuthStats::from(&*db.read().unwrap())))
}

#[derive(Deserialize, Default)]
pub struct FilterQuery {
	any: Option<AnyFilter>,
	after: Option<String>,
}

// GET
pub async fn get_admins(
	Query(filter): Query<FilterQuery>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	Ok(Json(
		db.read()
			.unwrap()
			.get_admins(&user_claims.user, filter.any)?,
	))
}
pub async fn get_sites(
	Query(filter): Query<FilterQuery>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	Ok(Json(
		db.read()
			.unwrap()
			.get_sites(&user_claims.user, filter.any)?,
	))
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
pub async fn get_users(
	Query(filter): Query<FilterQuery>,
	Path(site_id): Path<SiteId>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	Ok(Json(db.read().unwrap().get_users(
		&user_claims.user,
		site_id,
		filter.any,
		filter.after,
	)?))
}

// PUT
pub async fn put_admin(
	Path(user_id): Path<String>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(v): Json<AdminSet>,
) -> Result<impl IntoResponse, DbError> {
	db.write()
		.unwrap()
		.mod_admin(&user_claims.user, &user_id, v)
}
pub async fn put_site(
	Path(site_id): Path<SiteId>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(v): Json<SiteSet>,
) -> Result<impl IntoResponse, DbError> {
	db.write().unwrap().mod_site(&user_claims.user, site_id, v)
}
pub async fn put_user(
	Path((site_id, user_id)): Path<(SiteId, String)>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(v): Json<UserSet>,
) -> Result<impl IntoResponse, DbError> {
	db.write()
		.unwrap()
		.mod_user(&user_claims.user, site_id, &user_id, v)
}

// DEL
pub async fn del_admin(
	Path(user_id): Path<String>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	db.write().unwrap().del_admin(&user_claims.user, &user_id)
}
pub async fn del_site(
	Path(site_id): Path<SiteId>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	db.write().unwrap().del_site(&user_claims.user, site_id)
}
pub async fn del_user(
	Path((site_id, user_id)): Path<(SiteId, String)>,
	Extension(db): Extension<LockedAtomic<DBAuth>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	db.write()
		.unwrap()
		.del_user(&user_claims.user, site_id, &user_id)
}
