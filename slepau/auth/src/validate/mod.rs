use axum::{
	RequestPartsExt,
	extract::Request,
	middleware::Next,
	response::{IntoResponse, Response},
};
use axum_extra::{TypedHeader, headers::Cookie};
use common::utils::{K_PUBLIC, K_SECRET};
use hyper::StatusCode;
use lazy_static::lazy_static;
use pasetors::{
	Public,
	claims::ClaimsValidationRules,
	keys::{AsymmetricKeyPair, AsymmetricPublicKey, AsymmetricSecretKey},
	public,
	token::{TrustedToken, UntrustedToken},
	version4::V4,
};
use serde_json::Value;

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
		match resolve(&auth_cookie) {
			Ok(Some((claims, token))) => {
				user_claims = claims;
				req.extensions_mut().insert(token);
			},
			Ok(None) => {},
			// The one answer that isn't `public`: a login this box can't read is
			// told so, or the person sees "logged out" forever with no sentence
			// anywhere and logs in again into the same token.
			Err(why) => return Ok((StatusCode::UNAUTHORIZED, why).into_response()),
		}
	}

	req.extensions_mut().insert(user_claims);

	Ok(next.run(req).await)
}

/// Who a cookie says, if it says anyone.
///
/// `Ok(None)` is `public`: a token that doesn't verify, has expired, or is
/// issued at or before its holder's revocation watermark — all the same
/// fall-back, exactly as before. `Err` is a token that verifies, is not
/// revoked, and still can't be read ([`UserClaims::try_from`]), which is a
/// sentence for the holder rather than a silent `public`.
///
/// The watermark is asked *before* the shape, off the raw claims: a revoked
/// member gets `public`, never a diagnosis of a login they no longer have.
/// Every slepau links this middleware, so the revocation is honoured at
/// every door, not just auth's.
fn resolve(cookie: &str) -> Result<Option<(UserClaims, TrustedToken)>, String> {
	let mut validation_rules = ClaimsValidationRules::new();
	validation_rules.validate_issuer_with("talebox");
	// Pinned to the literal, never the host: tokens verify by key, and a
	// host-bound audience would break the first cross-node redirect.
	validation_rules.validate_audience_with("talebox");

	let Ok(token) = UntrustedToken::<Public, V4>::try_from(cookie) else {
		return Ok(None);
	};
	let Ok(token) = public::verify(&KP.public, &token, &validation_rules, None, None)
	else {
		return Ok(None);
	};
	// Always present on a token verified with rules; a missing one is nobody.
	let Some(raw) = token.payload_claims().cloned() else {
		return Ok(None);
	};

	let text = |name: &str| {
		raw
			.get_claim(name)
			.and_then(Value::as_str)
			.unwrap_or_default()
	};
	if !revoke::accepts(text("user"), text("iat")) {
		return Ok(None);
	}

	let claims = UserClaims::try_from(&raw).map_err(|why| {
		format!(
			"Your login carries a claim this box can't read: {why} An admin needs to fix it."
		)
	})?;
	Ok(Some((claims, token)))
}
