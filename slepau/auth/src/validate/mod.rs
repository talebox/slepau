use axum::{RequestPartsExt, extract::Request, middleware::Next, response::Response};
use axum_extra::{TypedHeader, headers::Cookie};
use common::utils::{K_PUBLIC, K_SECRET};
use hyper::StatusCode;
use lazy_static::lazy_static;
use pasetors::{
	Public,
	claims::ClaimsValidationRules,
	keys::{AsymmetricKeyPair, AsymmetricPublicKey, AsymmetricSecretKey},
	public,
	token::UntrustedToken,
	version4::V4,
};

lazy_static! {
	/// Tokens are signed with `KP.secret` and verified with `KP.public`, so a
	/// box needs only `K_PUBLIC` to verify — the shape blind holders need.
	/// The old symmetric `K_PRIVATE` is out of the token path entirely.
	pub static ref KP: AsymmetricKeyPair::<V4> = public_key();
}

use crate::{UserClaims, revoke};

pub mod flow;

#[cfg(test)]
mod tests;

fn public_key() -> AsymmetricKeyPair<V4> {
	let kp;
	match (
		std::fs::read(K_PUBLIC.as_str())
			.ok()
			.and_then(|b| AsymmetricPublicKey::from(b.as_slice()).ok()),
		std::fs::read(K_SECRET.as_str())
			.ok()
			.and_then(|b| AsymmetricSecretKey::from(b.as_slice()).ok()),
	) {
		(Some(public), Some(secret)) => {
			kp = AsymmetricKeyPair::<V4> { public, secret };
			println!(
				"Using keys at K_PUBLIC:'{}', and K_SECRET:'{}'.",
				K_PUBLIC.as_str(),
				K_SECRET.as_str()
			)
		},
		_ => {
			panic!(
				"\
			Keys not found at K_PUBLIC:'{}', and K_SECRET:'{}'.\n\
			Check they exist or generate them with 'gen_key' otherwise.\n\
			",
				K_PUBLIC.as_str(),
				K_SECRET.as_str()
			)
		},
	}
	kp
}

/// Function used to authenticate.
pub async fn authenticate(req: Request, next: Next) -> Result<Response, StatusCode> {
	let mut user_claims = UserClaims {
		user: "public".into(),
		..Default::default()
	};

	let (mut parts, body) = req.into_parts();
	let cookies = parts.extract::<TypedHeader<Cookie>>().await;
	let mut req = Request::from_parts(parts, body);

	if let Some(auth_cookie) = cookies
		.ok()
		.and_then(|cookies| cookies.get("auth").map(|v| v.to_owned()))
	{
		let mut validation_rules = ClaimsValidationRules::new();
		validation_rules.validate_issuer_with("talebox");
		// Pinned to the literal, never the host: tokens verify by key, and a
		// host-bound audience would break the first cross-node redirect.
		validation_rules.validate_audience_with("talebox");

		if let Ok(token) = UntrustedToken::<Public, V4>::try_from(&auth_cookie) {
			if let Ok(token) = public::verify(&KP.public, &token, &validation_rules, None, None)
			{
				let claims = UserClaims::from(&token.payload_claims().unwrap().clone());
				// A token issued at or before the holder's revocation watermark
				// is refused, and the holder falls back to `public` exactly as an
				// expired one does. Every slepau links this middleware, so the
				// revocation is honoured at every door, not just auth's.
				if revoke::accepts(&claims.user, &claims.iat) {
					user_claims = claims;
					req.extensions_mut().insert(token);
				}
			}
		}
	}

	req.extensions_mut().insert(user_claims);

	Ok(next.run(req).await)
}
