use axum::{
	RequestPartsExt,
	extract::Request,
	middleware::Next,
	response::{IntoResponse, Response},
};
use axum_extra::{TypedHeader, headers::Cookie};
use hyper::StatusCode;
use lazy_static::lazy_static;
use pasetors::{
	keys::{AsymmetricKeyPair, AsymmetricPublicKey, AsymmetricSecretKey},
	version4::V4,
};

use crate::{UserClaims, keys};

lazy_static! {
	/// The shared PASETO pair, now **service tokens only** ([`crate::service`]):
	/// a service token carries `iss = talebox` and signs with `KP.secret`,
	/// verified with `KP.public`. Sessions never touch it — they are signed by
	/// the box's own node key and verified against the record in force
	/// ([`crate::session`]), so this pair's remaining job is inside-the-box
	/// proof and nothing a member holds.
	pub static ref KP: AsymmetricKeyPair::<V4> = public_key();
}

pub mod flow;

#[cfg(test)]
mod tests;

fn public_key() -> AsymmetricKeyPair<V4> {
	let (public_file, secret_file) = (keys::public(), keys::secret());
	let kp;
	match (
		std::fs::read(&public_file)
			.ok()
			.and_then(|b| AsymmetricPublicKey::from(b.as_slice()).ok()),
		std::fs::read(&secret_file)
			.ok()
			.and_then(|b| AsymmetricSecretKey::from(b.as_slice()).ok()),
	) {
		(Some(public), Some(secret)) => {
			kp = AsymmetricKeyPair::<V4> { public, secret };
			println!(
				"Using keys at '{}', and '{}'.",
				public_file.display(),
				secret_file.display()
			)
		},
		_ => {
			panic!(
				"\
			Keys not found at '{}', and '{}'.\n\
			Check they exist or generate them with 'gen_key' otherwise.\n\
			",
				public_file.display(),
				secret_file.display()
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
/// The key half is [`crate::session::resolve`]'s: the untrusted `iss` picks
/// the box key the record names for it, and this is where "the record in
/// force" is fetched from — the plane's `Fed` in the one binary, the
/// `root.pub`-verified file on disk otherwise. A box with no record in
/// force resolves nobody's session.
///
/// The watermark is asked *before* the shape, off the raw claims: a revoked
/// member gets `public`, never a diagnosis of a login they no longer have.
/// Every slepau links this middleware, so the revocation is honoured at
/// every door, not just auth's.
fn resolve(
	cookie: &str,
) -> Result<Option<(UserClaims, pasetors::token::TrustedToken)>, String> {
	crate::session::resolve(cookie, crate::session::doc_in_force().as_deref())
}
