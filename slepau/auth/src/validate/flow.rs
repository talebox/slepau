use axum::{
	extract::Request,
	middleware::Next,
	response::{IntoResponse, Response},
};
use common::utils::DbError;
use hyper::Method;
use pasetors::token::TrustedToken;

use crate::UserClaims;

/// **The box's own doors** — federation, keys, placement, its settings, its
/// log (docs/auth_super.md: super has the box).
pub async fn only_supers(
	req: Request,
	next: Next,
) -> Result<Response, impl IntoResponse> {
	if !req
		.extensions()
		.get::<UserClaims>()
		.map(UserClaims::is_super)
		.unwrap_or(false)
	{
		Err(DbError::AuthError)
	} else {
		Ok(next.run(req).await)
	}
}

/// **The roster's doors** — who is in the house (docs/auth_super.md: admin
/// runs the people). A super passes too; the ladder is ordered.
pub async fn only_admins(
	req: Request,
	next: Next,
) -> Result<Response, impl IntoResponse> {
	if !req
		.extensions()
		.get::<UserClaims>()
		.map(UserClaims::is_admin)
		.unwrap_or(false)
	{
		Err(DbError::AuthError)
	} else {
		Ok(next.run(req).await)
	}
}

/// Checks if a user is logged in, else throw AuthError
pub async fn auth_required(
	req: Request,
	next: Next,
) -> Result<Response, impl IntoResponse> {
	if req.extensions().get::<TrustedToken>().is_none() {
		Err(DbError::AuthError)
	} else {
		Ok(next.run(req).await)
	}
}

/// Only allow public (non-logged) users to use GET requests, else throw AuthError
pub async fn public_only_get(
	req: Request,
	next: Next,
) -> Result<Response, impl IntoResponse> {
	if req.extensions().get::<TrustedToken>().is_none() && *req.method() != Method::GET {
		Err(DbError::AuthError)
	} else {
		Ok(next.run(req).await)
	}
}
