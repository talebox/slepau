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
//! - `GET /librarian/blob/{hash}?max=` — the byte lease ([`blob_lease`],
//!   docs/lanli.md tier 3): bytes for the librarian, size-capped by the
//!   caller's own `max` (over it, a polite 413), trivial single ranges
//!   honored. The user-facing `/blob/{hash}` stays owners-only — this is
//!   a separate, service-gated door, and every byte it moves is logged
//!   (`lanli_bytes`).
//! - `/stream` — the librarian holds a client socket for resource pings
//!   (the wire's first fanout customer), beside logged-in members.
//!
//! What there is **not**: a write. lanli never touches media's DB or tree
//! — proposals, when they land (M5), are accepted by a human with the
//! human's token.

use auth::UserClaims;
use axum::{
	Extension, Json,
	extract::{Path, Query, Request},
	http::{HeaderMap, HeaderValue, header},
	middleware::Next,
	response::Response,
};
use axum_extra::{TypedHeader, headers};
use common::{
	client_ip::ClientIp,
	utils::{DbError, LockedAtomic},
	vreji::log_actor_id_bytes,
};
use hyper::StatusCode;
use serde::Deserialize;

use crate::db::{DB, blobs as store, facts::FactsPage, meta::BlobHash};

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

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct LeaseQuery {
	/// The most bytes the caller will take whole — anything bigger is a
	/// polite 413, so lanli's budget is enforced here, not hoped for.
	max: Option<u64>,
}

/// `GET /librarian/blob/{hash}?max=` — the byte lease (docs/lanli.md,
/// tier 3): the bytes behind a full blake3, for the librarian only.
///
/// Separate from the user-facing `/blob/{hash}` on purpose — that one
/// stays owners-only; this one answers the service token holding
/// `lanli:read` (the same gate the facts feed admits) and refuses everyone
/// else, user tokens included. Size-capped by `max`, trivial single ranges
/// honored, every byte logged to vreji as `lanli_bytes`.
pub async fn blob_lease(
	Path(hash): Path<String>,
	Query(query): Query<LeaseQuery>,
	range: Option<TypedHeader<headers::Range>>,
	ip: ClientIp,
	headers_in: HeaderMap,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Response, (StatusCode, String)> {
	librarian_only(&user_claims, &headers_in)?;
	let b3: BlobHash = hash.parse().map_err(|_| {
		(
			StatusCode::BAD_REQUEST,
			"Send the file's blake3 — 64 hex characters.".into(),
		)
	})?;
	let file = tokio::fs::File::open(store::path(&b3))
		.await
		.map_err(|_| (StatusCode::NOT_FOUND, "Nothing there.".to_string()))?;
	let file_size = file
		.metadata()
		.await
		.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Couldn't read the file: {e}"),
			)
		})?
		.len();
	if let Some(max) = query.max
		&& file_size > max
	{
		return Err((
			StatusCode::PAYLOAD_TOO_LARGE,
			format!(
				"That's {file_size} bytes — more than your {max}. Ask for a slice, or raise the cap."
			),
		));
	}

	// The record behind the content, when there is one — for the log line
	let media_id = {
		let db = db.read().unwrap();
		db.get_by_hash(&b3.quint())
			.filter(|m| m.read().unwrap().meta.b3() == Some(b3))
			.map(|m| m.read().unwrap().id.inner())
			.unwrap_or(0)
	};

	let mut headers = HeaderMap::new();
	headers.insert(
		header::CONTENT_TYPE,
		HeaderValue::from_static("application/octet-stream"),
	);
	crate::attic::stream_blob(
		file,
		file_size,
		range.map(|TypedHeader(r)| r),
		headers,
		|bytes| log_actor_id_bytes("lanli_bytes", ip.0, LIBRARIAN, media_id, bytes),
	)
	.await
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

	fn test_ip() -> ClientIp {
		ClientIp(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST))
	}

	/// Lands `data` in the blob store directly, like a finished ingest.
	fn land(data: &[u8]) -> BlobHash {
		let b3 = BlobHash::from(blake3::hash(data));
		let temp = std::path::Path::new(media::MEDIA_FOLDER.as_str())
			.join(format!("{}.part", b3.hex()));
		std::fs::create_dir_all(temp.parent().unwrap()).unwrap();
		std::fs::write(&temp, data).unwrap();
		store::land(&temp, &b3).unwrap();
		b3
	}

	async fn lease(
		db: &LockedAtomic<DB>,
		claims: UserClaims,
		hash: &str,
		max: Option<u64>,
		range: Option<headers::Range>,
	) -> Result<Response, (StatusCode, String)> {
		blob_lease(
			Path(hash.to_string()),
			Query(LeaseQuery { max }),
			range.map(TypedHeader),
			test_ip(),
			HeaderMap::new(),
			Extension(db.clone()),
			Extension(claims),
		)
		.await
	}

	async fn body_of(r: Response) -> Vec<u8> {
		axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap()
			.to_vec()
	}

	#[tokio::test]
	async fn the_byte_lease_is_service_gated_and_capped() {
		crate::test_env::init();
		crate::test_env::log_db();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let data = b"the librarian reads, budgeted";
		let b3 = land(data);

		// A user token — even a logged-in member's — is refused: this door
		// is the librarian's, and the user-facing /blob stays owners-only
		let err = lease(&db, member("anna"), &b3.hex(), None, None)
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::FORBIDDEN);

		let mut librarian = member("lanli");
		librarian.caps = [auth::CAP_LANLI_READ.to_string()].into();

		// Over the cap: a polite 413, nothing moves
		let err = lease(&db, librarian.clone(), &b3.hex(), Some(8), None)
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::PAYLOAD_TOO_LARGE);

		// Under it: the bytes, whole
		let r = lease(&db, librarian.clone(), &b3.hex(), Some(1024), None)
			.await
			.unwrap();
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(body_of(r).await, data.to_vec());

		// A trivial range moves a slice
		let r = lease(
			&db,
			librarian.clone(),
			&b3.hex(),
			None,
			Some(headers::Range::bytes(4..13).unwrap()),
		)
		.await
		.unwrap();
		assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
		assert_eq!(body_of(r).await, data[4..13].to_vec());

		// Content that was never anchored is nothing, not an error dump
		let ghost = BlobHash::from(blake3::hash(b"never here"));
		let err = lease(&db, librarian, &ghost.hex(), None, None)
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::NOT_FOUND);
	}
}
