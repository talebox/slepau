//! The view doors (`docs/kurji.md`'s seam 2; the ratified contract at
//! the phase 7 brief's `CONTRACT-views.md`): list/one/create/edit/delete
//! over [`crate::db::views`] — read-only membership resolution against
//! the asker's own corpus, gated the same way `timeline`/`breakdown` are.

use auth::UserClaims;
use axum::{
	Extension, Json,
	extract::Path,
	http::{HeaderMap, StatusCode},
	response::{IntoResponse, Response},
};
use common::utils::LockedAtomic;
use serde::{Deserialize, Serialize};

use crate::db::{
	DB, MediaId,
	views::{Layout, Membership, View, ViewId, auth_cookie, lanli_ask, lanli_tell},
};

fn refuse(status: StatusCode, msg: impl Into<String>) -> Response {
	(status, msg.into()).into_response()
}

/// Every door here needs a login — a view is one person's, and `public`
/// has none.
fn login_required(user: &UserClaims) -> Option<Response> {
	if user.user == "public" {
		Some(refuse(
			StatusCode::UNAUTHORIZED,
			"You need to be logged in to see your views.",
		))
	} else {
		None
	}
}

fn not_found(e: String) -> Response { refuse(StatusCode::NOT_FOUND, e) }

/// `GET /media/views` — the asker's views, whole (they are small). Mints
/// the starter set the first time this person is asked for.
pub async fn views_list(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user): Extension<UserClaims>,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	Ok(Json(db.write().unwrap().views_of(&user.user)))
}

#[derive(Serialize)]
pub struct ViewAnswer {
	#[serde(flatten)]
	view: View,
	/// `null` when a meaning filter needed lanli and it couldn't answer —
	/// the honest-absent line (`docs/kurji.md`), never a guessed number.
	count: Option<usize>,
}

/// `GET /media/views/{id}` — one view plus its resolved count. The count
/// is `null`, not `0`, when the meaning half of the membership couldn't
/// be resolved — `0` would read as "empty view", which is a lie.
pub async fn views_get(
	Path(id): Path<ViewId>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user): Extension<UserClaims>,
	headers: HeaderMap,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	let view = db
		.read()
		.unwrap()
		.get_view(id, &user.user)
		.ok_or_else(|| not_found("No view like that — it may have been deleted.".into()))?;
	let token = auth_cookie(&headers).unwrap_or_default();
	let ask = lanli_ask(&token);
	let count = db
		.read()
		.unwrap()
		.resolve_view(&user.user, &view, &ask)
		.ok()
		.map(|ids| ids.len());
	Ok(Json(ViewAnswer { view, count }))
}

#[derive(Deserialize)]
pub struct ViewCreate {
	name: String,
	#[serde(default)]
	membership: Membership,
	layout: Layout,
}

fn clean_name(name: &str) -> Result<String, Response> {
	let name = name.trim();
	if name.is_empty() {
		return Err(refuse(StatusCode::BAD_REQUEST, "A view needs a name."));
	}
	Ok(name.to_string())
}

/// `POST /media/views` — create; `{name, membership, layout}`.
pub async fn views_post(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user): Extension<UserClaims>,
	Json(body): Json<ViewCreate>,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	let name = clean_name(&body.name)?;
	let view = db.write().unwrap().create_view(
		user.user.clone(),
		name,
		body.membership,
		body.layout,
	);
	Ok(Json(view))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ViewEdit {
	name: Option<String>,
	membership: Option<Membership>,
	layout: Option<Layout>,
}

/// `PATCH /media/views/{id}` — edit membership/layout/name; absent
/// fields are untouched, exactly like `media_patch`.
pub async fn views_patch(
	Path(id): Path<ViewId>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user): Extension<UserClaims>,
	Json(body): Json<ViewEdit>,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	let name = match body.name {
		Some(n) => Some(clean_name(&n)?),
		None => None,
	};
	let view = db
		.write()
		.unwrap()
		.edit_view(id, &user.user, name, body.membership, body.layout)
		.map_err(not_found)?;
	Ok(Json(view))
}

/// `DELETE /media/views/{id}` — a starter deletes like any other.
pub async fn views_delete(
	Path(id): Path<ViewId>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user): Extension<UserClaims>,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	db.write()
		.unwrap()
		.delete_view(id, &user.user)
		.map_err(not_found)?;
	Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct FenceBody {
	#[serde(rename = "in")]
	in_: Vec<MediaId>,
	out: Vec<MediaId>,
}

/// `POST /media/views/{id}/fence` — the two verbs (`docs/kurji.md`'s
/// write-semantics table): drag-out always works; drop-in tells lanli
/// what would make it true, as the person, and refuses one sentence at a
/// time when nothing can. See [`DB::fence_view`] for the mechanism.
pub async fn views_fence(
	Path(id): Path<ViewId>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user): Extension<UserClaims>,
	headers: HeaderMap,
	Json(body): Json<FenceBody>,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	let token = auth_cookie(&headers).unwrap_or_default();
	let tell = lanli_tell(&token);
	let (view, result) = db
		.write()
		.unwrap()
		.fence_view(&user.user, id, &body.in_, &body.out, &tell)
		.map_err(not_found)?;
	Ok(Json(serde_json::json!({
		"view": view,
		"added": result.added,
		"refused": result.refused,
		"out": body.out,
	})))
}

/// `GET /media/views/{id}/edge` — the honesty line: `{in, close, near}`.
/// `null` fields are the same honest-absent line the view's own count
/// carries, never a guessed number (`docs/kurji.md`, "What must not
/// happen"). See [`DB::view_edge`] for the mechanism and the per-filter
/// near-miss definitions.
pub async fn views_edge(
	Path(id): Path<ViewId>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user): Extension<UserClaims>,
	headers: HeaderMap,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	let view = db
		.read()
		.unwrap()
		.get_view(id, &user.user)
		.ok_or_else(|| not_found("No view like that — it may have been deleted.".into()))?;
	let token = auth_cookie(&headers).unwrap_or_default();
	let ask = lanli_ask(&token);
	let edge = db
		.read()
		.unwrap()
		.view_edge(&user.user, &view, &ask)
		.unwrap_or_default();
	Ok(Json(edge))
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, RwLock};

	use axum::body::to_bytes;
	use serde_json::{Value, json};

	use super::*;
	use crate::db::views::{Filter, NameScheme, Shape};

	fn user(name: &str) -> UserClaims {
		UserClaims {
			user: name.into(),
			..Default::default()
		}
	}

	fn test_db() -> LockedAtomic<DB> { Arc::new(RwLock::new(DB::default())) }

	async fn body_json(r: Response) -> Value {
		let bytes = to_bytes(r.into_body(), usize::MAX).await.unwrap();
		serde_json::from_slice(&bytes).unwrap()
	}

	fn flat_layout() -> Layout {
		Layout {
			shape: Shape::Flat,
			name: NameScheme::Given,
		}
	}

	/// The list mints the starter set on first ask, and a logged-out
	/// request never sees anyone's views.
	#[tokio::test]
	async fn views_list_mints_starters_and_refuses_public() {
		let db = test_db();
		let r = views_list(Extension(db.clone()), Extension(user("john")))
			.await
			.map(IntoResponse::into_response)
			.unwrap();
		let v = body_json(r).await;
		assert_eq!(v.as_array().unwrap().len(), 3);

		let err = views_list(Extension(db), Extension(user("public")))
			.await
			.map(IntoResponse::into_response)
			.unwrap_err();
		assert_eq!(err.status(), StatusCode::UNAUTHORIZED);
	}

	/// Create, then read it back with its resolved count.
	#[tokio::test]
	async fn create_then_get_answers_the_view_and_its_count() {
		let db = test_db();
		db.write().unwrap().add(
			crate::db::Media {
				id: 1u64.into(),
				meta: crate::db::meta::FileMeta::from(&vec![1u8]),
				..Default::default()
			},
			"john".into(),
		);
		let created = views_post(
			Extension(db.clone()),
			Extension(user("john")),
			Json(ViewCreate {
				name: "  everything  ".into(),
				membership: Membership::default(),
				layout: flat_layout(),
			}),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let created = body_json(created).await;
		assert_eq!(created["name"], "everything", "trimmed");
		let id: ViewId = created["id"].as_str().unwrap().parse().unwrap();

		let got = views_get(
			Path(id),
			Extension(db),
			Extension(user("john")),
			HeaderMap::new(),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let got = body_json(got).await;
		assert_eq!(got["count"], json!(1));
	}

	/// A blank name refuses instead of minting an unnamed view.
	#[tokio::test]
	async fn a_blank_name_is_refused() {
		let db = test_db();
		let err = views_post(
			Extension(db),
			Extension(user("john")),
			Json(ViewCreate {
				name: "   ".into(),
				membership: Membership::default(),
				layout: flat_layout(),
			}),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_err();
		assert_eq!(err.status(), StatusCode::BAD_REQUEST);
	}

	/// Edit changes only what it names; delete then makes the id 404.
	#[tokio::test]
	async fn edit_touches_only_named_fields_then_delete_removes_it() {
		let db = test_db();
		let view = db.write().unwrap().create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat_layout(),
		);

		let edited = views_patch(
			Path(view.id),
			Extension(db.clone()),
			Extension(user("john")),
			Json(ViewEdit {
				membership: Some(Membership {
					all_of: vec![Filter::Kind(crate::db::view::KindFacet::Image)],
					..Default::default()
				}),
				..Default::default()
			}),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let edited = body_json(edited).await;
		assert_eq!(edited["name"], "mine", "untouched");

		let deleted = views_delete(
			Path(view.id),
			Extension(db.clone()),
			Extension(user("john")),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		assert_eq!(deleted.status(), StatusCode::NO_CONTENT);

		let err = views_get(
			Path(view.id),
			Extension(db),
			Extension(user("john")),
			HeaderMap::new(),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_err();
		assert_eq!(err.status(), StatusCode::NOT_FOUND);
	}

	/// A stranger's edit/delete never touches someone else's view.
	#[tokio::test]
	async fn strangers_cannot_edit_or_delete_someone_elses_view() {
		let db = test_db();
		let view = db.write().unwrap().create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat_layout(),
		);
		let err = views_patch(
			Path(view.id),
			Extension(db.clone()),
			Extension(user("mallory")),
			Json(ViewEdit::default()),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_err();
		assert_eq!(err.status(), StatusCode::NOT_FOUND);
		let err = views_delete(
			Path(view.id),
			Extension(db.clone()),
			Extension(user("mallory")),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_err();
		assert_eq!(err.status(), StatusCode::NOT_FOUND);
		assert!(db.read().unwrap().get_view(view.id, "john").is_some());
	}
}
