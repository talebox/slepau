//! The librarian's read door (`docs/lanli.md`, ask #1).
//!
//! lanli builds its index with a read-everything account, and the skeleton
//! of that account exists today: the `lanli:read` capability
//! ([`auth::CAP_LANLI_READ`]) riding `UserClaims`, and — the interim —
//! lanli proving itself with a service token (`auth::service::mint
//! ("lanli")`), which this box's own key signed. Both spell the same
//! grant, all of it read-only:
//!
//! - `GET /facts?after=&limit=` — the facts feed ([`crate::db::facts`]).
//!   Librarian only: it carries *every* owner's records, so a plain
//!   member is refused — per-user scoping is lanli's job at query time.
//! - the tree walk (`/tree/…`, [`crate::attic`]) — the librarian reads it
//!   beside logged-in members.
//! - `/stream` — the librarian holds a client socket for resource pings
//!   (the wire's first fanout customer), beside logged-in members.
//!
//! What there is **not**: a write. lanli never touches media's DB or tree
//! — proposals, when they land (M5), are accepted by a human with the
//! human's token.

use auth::UserClaims;
use axum::{
	Extension, Json,
	extract::{Query, Request},
	http::HeaderMap,
	middleware::Next,
	response::Response,
};
use common::utils::{DbError, LockedAtomic};
use hyper::StatusCode;
use serde::Deserialize;

use crate::db::{DB, facts::FactsPage};

/// The one name the interim service token may carry.
pub const LIBRARIAN: &str = "lanli";

/// Does this request read as the librarian — a token with `lanli:read`
/// (admins short-circuit, like every cap), or the lanli service token?
pub fn is_librarian(user_claims: &UserClaims, headers: &HeaderMap) -> bool {
	user_claims.can(auth::CAP_LANLI_READ)
		|| auth::service::from_headers(headers).as_deref() == Some(LIBRARIAN)
}

/// The refusal, one voice: this door is the librarian's.
fn librarian_only(
	user_claims: &UserClaims,
	headers: &HeaderMap,
) -> Result<(), (StatusCode, String)> {
	if is_librarian(user_claims, headers) {
		return Ok(());
	}
	Err((
		StatusCode::FORBIDDEN,
		"This door is the librarian's.".into(),
	))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct FactsQuery {
	/// The last `b3` of the previous page — resume just past it.
	after: String,
	limit: Option<usize>,
}

/// `GET /facts` — one page of every record's facts, by hash.
pub async fn facts(
	Query(query): Query<FactsQuery>,
	headers: HeaderMap,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<FactsPage>, (StatusCode, String)> {
	librarian_only(&user_claims, &headers)?;
	let limit = query.limit.unwrap_or(crate::db::facts::MAX_PAGE);
	Ok(Json(db.read().unwrap().facts_page(&query.after, limit)))
}

/// `/stream`'s gate: a logged-in member (the app), or the librarian.
///
/// A service token is `public` to [`auth::validate::authenticate`] by
/// design (audience mismatch), so the librarian arrives here as `public`;
/// when its token verifies, the claims are rewritten to say who is
/// actually listening — the socket's user is `lanli`, which receives
/// unscoped pings and owns nothing.
pub async fn stream_auth(mut req: Request, next: Next) -> Result<Response, DbError> {
	let logged_in = req
		.extensions()
		.get::<UserClaims>()
		.is_some_and(|c| c.user != "public");
	if logged_in {
		return Ok(next.run(req).await);
	}
	if auth::service::from_headers(req.headers()).as_deref() == Some(LIBRARIAN) {
		req.extensions_mut().insert(UserClaims {
			user: LIBRARIAN.into(),
			caps: [auth::CAP_LANLI_READ.to_string()].into(),
			..Default::default()
		});
		return Ok(next.run(req).await);
	}
	Err(DbError::AuthError)
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, RwLock};

	use super::*;

	// The *service token* half of the gate needs the box's PASETO keys and
	// is proven where they exist: auth's own `service` tests (only lanli's
	// name passes `from_headers`) and the talebox `lanli::` it-suite (the
	// real librarian against real doors). Here: the cap half, and the
	// refusals — which never dereference a key.

	fn member(user: &str) -> UserClaims {
		UserClaims {
			user: user.into(),
			..Default::default()
		}
	}

	#[test]
	fn the_librarian_is_a_cap_and_a_stranger_is_not() {
		crate::test_env::init();
		// A plain member is not the librarian, garbage bearer or not
		assert!(!is_librarian(&member("anna"), &HeaderMap::new()));
		let mut garbage = HeaderMap::new();
		garbage.insert(
			hyper::header::AUTHORIZATION,
			"Bearer not.a.token".parse().unwrap(),
		);
		assert!(!is_librarian(&member("anna"), &garbage));
		// The cap says yes, and admins short-circuit like everywhere
		let mut capped = member("watcher");
		capped.caps = [auth::CAP_LANLI_READ.to_string()].into();
		assert!(is_librarian(&capped, &HeaderMap::new()));
		let mut admin = member("boss");
		admin.admin = true;
		assert!(is_librarian(&admin, &HeaderMap::new()));
	}

	#[tokio::test]
	async fn the_facts_door_is_librarian_only() {
		crate::test_env::init();
		let mut db = DB::default();
		let meta = crate::db::meta::FileMeta::from(&b"facts feed".to_vec());
		let hex = meta.b3().unwrap().hex();
		db.add(
			crate::db::Media {
				id: db.new_id(),
				name: "box.bin".into(),
				tier: crate::db::Tier::Kept,
				meta,
				..Default::default()
			},
			"anna".into(),
		);
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(db));

		// A member is refused: the feed carries every owner's records
		let refused = facts(
			Query(FactsQuery::default()),
			HeaderMap::new(),
			Extension(db.clone()),
			Extension(member("anna")),
		)
		.await;
		assert!(refused.is_err());

		// The cap reads everything, owners included — same grant the
		// service token spells
		let mut librarian = member("lanli");
		librarian.caps = [auth::CAP_LANLI_READ.to_string()].into();
		let page = facts(
			Query(FactsQuery::default()),
			HeaderMap::new(),
			Extension(db.clone()),
			Extension(librarian),
		)
		.await
		.unwrap();
		assert_eq!(page.0.rows.len(), 1);
		assert_eq!(page.0.rows[0].b3, hex);
		assert_eq!(page.0.rows[0].owners, ["anna".to_string()].into());
	}
}
