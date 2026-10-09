//! The doors. All of them are a logged-in user's — repos are somebody's,
//! and whether one exists here is its owner's business (404, never 403,
//! for everyone else — kurji's doctrine, inherited).

use std::collections::BTreeMap;

use auth::UserClaims;
use axum::{
	Extension, Json,
	body::{Body, Bytes},
	extract::{Path, Query, State},
	http::{HeaderMap, header},
	response::{IntoResponse, Response},
};
use common::{
	client_ip::ClientIp,
	utils::{LockRecover, LockedAtomic},
	vreji::{log_actor_id, log_actor_id_bytes},
};
use hyper::StatusCode;
use log::warn;
use serde::{Deserialize, Serialize};

use crate::{
	anchor::Anchor,
	bundle,
	db::{DB, LostPush, Repo, RepoId},
};

type Reply<T> = Result<T, (StatusCode, String)>;

/// The doors are for people, not for the logged-out world.
fn logged_in(user_claims: &UserClaims) -> Reply<()> {
	if user_claims.user == "public" {
		return Err((
			StatusCode::FORBIDDEN,
			"You need to be logged in to keep repos here.".into(),
		));
	}
	Ok(())
}

fn nothing() -> (StatusCode, String) { (StatusCode::NOT_FOUND, "No repo here.".into()) }

/// The auth cookie's value off a request's headers — the user's own token,
/// forwarded when progra acts *for* them (the bundle's trip into media).
fn auth_cookie(headers: &HeaderMap) -> Option<String> {
	headers
		.get(header::COOKIE)?
		.to_str()
		.ok()?
		.split(';')
		.filter_map(|kv| kv.trim().split_once('='))
		.find(|(k, _)| *k == "auth")
		.map(|(_, v)| v.to_string())
}

/// A repo, as its owner reads it
#[derive(Serialize)]
pub struct RepoView {
	pub id: RepoId,
	pub name: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub remote: Option<String>,
	pub refs: BTreeMap<String, String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub bundle: Option<String>,
	pub updated: u64,
	/// Pushes that stood on a bundle somebody else had moved: the winner is
	/// what the repo says, and these are the words that didn't land, named
	/// so a person can pull and re-push (`docs/family_services.md`, progra).
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub lost: Vec<LostPush>,
}

impl From<(RepoId, &Repo)> for RepoView {
	fn from((id, r): (RepoId, &Repo)) -> Self {
		Self {
			id,
			name: r.name.clone(),
			remote: r.remote.clone(),
			refs: r.refs.clone(),
			bundle: r.bundle.clone(),
			updated: r.updated,
			lost: r.lost.clone(),
		}
	}
}

#[derive(Deserialize)]
pub struct RepoIn {
	name: String,
	#[serde(default)]
	remote: Option<String>,
}

/// The record's (and the download's) filename — the repo's name, tamed
fn bundle_filename(name: &str) -> String {
	format!(
		"{}.bundle",
		name
			.chars()
			.map(|c| {
				if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
					c
				} else {
					'_'
				}
			})
			.collect::<String>()
	)
}

fn checked_name(name: &str) -> Reply<String> {
	let name = name.trim();
	if name.is_empty() || name.len() > 200 {
		return Err((
			StatusCode::BAD_REQUEST,
			"Give your repo a name — up to 200 characters.".into(),
		));
	}
	Ok(name.to_string())
}

/// Create-or-match: the same repo asked for twice is the same repo.
pub async fn repos_post(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(body): Json<RepoIn>,
) -> Reply<Json<RepoView>> {
	logged_in(&user_claims)?;
	let name = checked_name(&body.name)?;
	let mut db = db.wlock();
	let (id, created) = db
		.create_or_match(&user_claims.user, &name, body.remote.as_deref())
		.map_err(|why| (StatusCode::INTERNAL_SERVER_ERROR, why))?;
	if created {
		log_actor_id("progra_repo", ip.0, &user_claims.user, id.inner());
	}
	Ok(Json((id, db.get(id).expect("just created")).into()))
}

pub async fn repos_list(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Reply<Json<Vec<RepoView>>> {
	logged_in(&user_claims)?;
	Ok(Json(
		db.rlock()
			.list(&user_claims.user)
			.iter()
			.map(|(id, r)| (*id, r).into())
			.collect(),
	))
}

pub async fn repo_get(
	Path(id): Path<RepoId>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Reply<Json<RepoView>> {
	logged_in(&user_claims)?;
	let db = db.rlock();
	let repo = db.get(id).filter(|r| r.owner == user_claims.user);
	repo.map(|r| Json((id, r).into())).ok_or_else(nothing)
}

/// What a push answers. `id` first — the client core's `Posted` reads it.
#[derive(Serialize)]
pub struct PushOut {
	pub id: RepoId,
	pub duplicate: bool,
	pub refs: BTreeMap<String, String>,
}

/// `POST /repos/{id}/bundle` — a bundle for a repo you already named.
pub async fn bundle_post(
	Path(id): Path<RepoId>,
	State(db): State<LockedAtomic<DB>>,
	State(anchor): State<Option<Anchor>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	headers: HeaderMap,
	bytes: Bytes,
) -> Reply<Json<PushOut>> {
	logged_in(&user_claims)?;
	{
		let db = db.rlock();
		db.get(id)
			.filter(|r| r.owner == user_claims.user)
			.ok_or_else(nothing)?;
	}
	push(&db, &anchor, &user_claims, ip, &headers, id, bytes).await
}

/// `POST /repos/bundle?name=…&remote=…` — create-or-match, then the same
/// push. The ingest's one call: dacru names the folder and the remote, and
/// the bundle lands wherever that repo already lives.
pub async fn bundle_push(
	Query(query): Query<RepoIn>,
	State(db): State<LockedAtomic<DB>>,
	State(anchor): State<Option<Anchor>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	headers: HeaderMap,
	bytes: Bytes,
) -> Reply<Json<PushOut>> {
	logged_in(&user_claims)?;
	let name = checked_name(&query.name)?;
	let (id, created) = db
		.wlock()
		.create_or_match(
			&user_claims.user,
			&name,
			query.remote.as_deref().filter(|r| !r.is_empty()),
		)
		.map_err(|why| (StatusCode::INTERNAL_SERVER_ERROR, why))?;
	if created {
		log_actor_id("progra_repo", ip.0, &user_claims.user, id.inner());
	}
	push(&db, &anchor, &user_claims, ip, &headers, id, bytes).await
}

/// The push itself: parse the header, anchor the bytes, state the claim,
/// move the refs. Idempotent end to end — the same bundle twice is a
/// cheerful no-op.
async fn push(
	db: &LockedAtomic<DB>,
	anchor: &Option<Anchor>,
	user_claims: &UserClaims,
	ip: ClientIp,
	headers: &HeaderMap,
	id: RepoId,
	bytes: Bytes,
) -> Reply<Json<PushOut>> {
	let header = bundle::parse(&bytes).map_err(|why| (StatusCode::BAD_REQUEST, why))?;
	if header.prerequisites > 0 {
		return Err((
			StatusCode::BAD_REQUEST,
			"That bundle leans on history it doesn't carry — send a full one \
			 (`git bundle create <file> --all`)."
				.into(),
		));
	}
	let b3_hex = blake3::hash(&bytes).to_hex().to_string();

	// The no-op: same bytes, already anchored, already claimed
	let (name, unchanged) = {
		let db = db.rlock();
		let repo = db.get(id).ok_or_else(nothing)?;
		(
			repo.name.clone(),
			repo.bundle.as_deref() == Some(&b3_hex) && repo.media.is_some(),
		)
	};
	if unchanged {
		return Ok(Json(PushOut {
			id,
			duplicate: true,
			refs: header.refs,
		}));
	}

	let Some(anchor) = anchor else {
		return Err((
			StatusCode::SERVICE_UNAVAILABLE,
			"Your box has no kurji — bundles have nowhere to live.".into(),
		));
	};
	let Some(token) = auth_cookie(headers) else {
		return Err((
			StatusCode::UNAUTHORIZED,
			"No session to own the bundle.".into(),
		));
	};
	let filename = bundle_filename(&name);
	// The handle moves into `keep` (both its trips share the one buffer);
	// the len is all the log needs after.
	let size = bytes.len() as u64;
	let media_id = anchor
		.keep(&token, &filename, bytes, &b3_hex)
		.await
		.map_err(|why| {
			(
				StatusCode::BAD_GATEWAY,
				format!("Couldn't put the bundle away — {why}."),
			)
		})?;
	// The claim keeps the bytes past their owner's tidying; a miss here is
	// survivable (the user still owns the record) and heals on the next
	// push, so it never fails one.
	if let Err(why) = anchor.claim(&id.to_quint(), &media_id).await {
		warn!("Couldn't claim {media_id} for repo {id}: {why}");
	}

	let refs = header.refs.clone();
	match db
		.wlock()
		.set_bundle(id, header.refs, &b3_hex, &media_id, &user_claims.user)
	{
		Ok(Some(_)) => {},
		Ok(None) => return Err(nothing()),
		Err(why) => {
			return Err((
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Couldn't write the push down — {why}."),
			));
		},
	}
	log_actor_id_bytes("progra_bundle", ip.0, &user_claims.user, id.inner(), size);
	Ok(Json(PushOut {
		id,
		duplicate: false,
		refs,
	}))
}

/// `GET /repos/{id}/bundle` — the bundle back, straight from the anchor.
/// `git clone` on the saved file round-trips.
pub async fn bundle_get(
	Path(id): Path<RepoId>,
	State(db): State<LockedAtomic<DB>>,
	State(anchor): State<Option<Anchor>>,
	Extension(user_claims): Extension<UserClaims>,
	headers: HeaderMap,
) -> Reply<Response> {
	logged_in(&user_claims)?;
	let (name, b3_hex) = {
		let db = db.rlock();
		let repo = db
			.get(id)
			.filter(|r| r.owner == user_claims.user)
			.ok_or_else(nothing)?;
		(
			repo.name.clone(),
			repo.bundle.clone().ok_or((
				StatusCode::NOT_FOUND,
				"No bundle here yet — push one first.".to_string(),
			))?,
		)
	};
	let Some(anchor) = anchor else {
		return Err((
			StatusCode::SERVICE_UNAVAILABLE,
			"Your box has no kurji — the bundle's bytes live there.".into(),
		));
	};
	let Some(token) = auth_cookie(&headers) else {
		return Err((
			StatusCode::UNAUTHORIZED,
			"No session to read the bundle with.".into(),
		));
	};
	let upstream = anchor.fetch(&token, &b3_hex).await.map_err(|why| {
		(
			StatusCode::BAD_GATEWAY,
			format!("Couldn't fetch the bundle — {why}."),
		)
	})?;
	let mut response = Response::builder()
		.status(StatusCode::OK)
		.header(header::CONTENT_TYPE, "application/octet-stream")
		.header(
			header::CONTENT_DISPOSITION,
			format!("attachment; filename=\"{}\"", bundle_filename(&name)),
		);
	if let Some(len) = upstream.content_length() {
		response = response.header(header::CONTENT_LENGTH, len);
	}
	response
		.body(Body::from_stream(upstream.bytes_stream()))
		.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Couldn't stream the bundle: {e}"),
			)
		})
		.map(IntoResponse::into_response)
}
