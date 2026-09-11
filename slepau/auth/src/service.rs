//! Inter-service tokens — how one slepau proves to another that a request
//! came from inside the box.
//!
//! The reference registry's transport half (`docs/anchor.md`, M0d): chunk
//! telling kurji "this note references these files". The shared PASETO pair
//! ([`KP`] holds both halves, because `K_SECRET` lives beside `K_PUBLIC` in
//! the same `keys/` folder) is held by every process on the box, so
//! possession of the signing key is what "inside the box" already means —
//! minting here grants nothing a service didn't hold. Sessions are a
//! different path entirely ([`crate::session`]).
//!
//! Deliberately not a user. A service token carries its own audience
//! ([`AUDIENCE`]), so [`crate::validate::authenticate`] reads one as
//! `public` (audience mismatch) and [`verify`] refuses every login token
//! the same way. A service can never pose as a member, and no member —
//! whatever they named themselves — can pose as a service.

use pasetors::{
	Public,
	claims::{Claims, ClaimsValidationRules},
	public,
	token::UntrustedToken,
	version4::V4,
};

use crate::validate::KP;

/// What separates these from login tokens, whose audience is `talebox`.
pub const AUDIENCE: &str = "talebox:service";

/// Short-lived on purpose: minting is free and local, and there is nothing
/// to refresh — a caller mints per batch.
const MAX_AGE: core::time::Duration = core::time::Duration::from_secs(5 * 60);

/// A token naming `service`, signed with the box's own key.
pub fn mint(service: &str) -> String {
	let mut claims = Claims::new_expires_in(&MAX_AGE).unwrap();
	claims.issuer("talebox").unwrap();
	claims.audience(AUDIENCE).unwrap();
	claims.add_additional("svc", service).unwrap();
	public::sign(&KP.secret, &claims, None, None).unwrap()
}

/// The service a token names, if it verifies as one.
pub fn verify(token: &str) -> Option<String> {
	let mut rules = ClaimsValidationRules::new();
	rules.validate_issuer_with("talebox");
	rules.validate_audience_with(AUDIENCE);
	let token = UntrustedToken::<Public, V4>::try_from(token).ok()?;
	let token = public::verify(&KP.public, &token, &rules, None, None).ok()?;
	token
		.payload_claims()?
		.get_claim("svc")?
		.as_str()
		.map(|v| v.to_owned())
}

/// [`verify`], read off a request's `Authorization: Bearer …` header.
pub fn from_headers(headers: &hyper::HeaderMap) -> Option<String> {
	verify(
		headers
			.get(hyper::header::AUTHORIZATION)?
			.to_str()
			.ok()?
			.strip_prefix("Bearer ")?,
	)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::test_env;

	#[test]
	fn a_service_token_names_its_service_and_nothing_else_passes() {
		test_env::init();
		let token = mint("chunk");
		assert_eq!(verify(&token).as_deref(), Some("chunk"));

		// A garbled token is nothing
		assert_eq!(verify("v4.public.garbage"), None);

		// A *login* token — right key, right issuer, wrong audience — is
		// refused: a member can never pose as a service
		let mut claims = Claims::new().unwrap();
		claims.issuer("talebox").unwrap();
		claims.audience("talebox").unwrap();
		claims.add_additional("svc", "chunk").unwrap();
		let login_shaped = public::sign(&KP.secret, &claims, None, None).unwrap();
		assert_eq!(verify(&login_shaped), None);
	}

	#[tokio::test]
	async fn a_service_token_is_public_to_the_login_door() {
		test_env::init();
		// …and the mirror image: `authenticate` must not read a service
		// token as a member. Resolved through the middleware itself.
		use axum::{
			Extension, Json, Router, body::Body, http::Request, middleware, routing::get,
		};
		use tower::ServiceExt;

		use crate::UserClaims;
		let app = Router::new()
			.route(
				"/",
				get(|Extension(claims): Extension<UserClaims>| async move { Json(claims) }),
			)
			.layer(middleware::from_fn(crate::validate::authenticate));
		let res = app
			.oneshot(
				Request::builder()
					.uri("/")
					.header("Cookie", format!("auth={}", mint("chunk")))
					.body(Body::empty())
					.unwrap(),
			)
			.await
			.unwrap();
		let body = axum::body::to_bytes(res.into_body(), usize::MAX)
			.await
			.unwrap();
		let claims: UserClaims = serde_json::from_slice(&body).unwrap();
		assert_eq!(claims.user, "public");
	}
}
