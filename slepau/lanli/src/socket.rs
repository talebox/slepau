//! lanli's `/stream`: resource dispatch only — the loop, reply
//! bookkeeping, ping and broadcast filtering come from `common::socket`.
//!
//! The views (`docs/lanli.md`, "Facets"):
//!
//! - `facets` → `[ { facet, count } ]`
//! - `facets/date` → `{ dirs: [ { name: "2019", count } ], files: [] }`
//! - `facets/date/2019/07` → `{ dirs: [], files: [ { name, b3, media,
//!   size, mtime } ] }` — leaves are contents, not entries; bytes come
//!   from media by the leaf's `media` id.
//! - `facets/kind/image` → same shape.
//! - `status` → the two tables' sizes and the last sweep's account.
//!
//! And the one door that isn't a view: `nudge`, fire-and-forget (no `id`),
//! "judge this next". A bare nudge brings the whole sweep sooner; a value
//! naming a `path` puts that subtree at tier 2's front, a `b3` embeds
//! first — the attic feels organized long before the corpus is fully
//! judged, because the parts someone looks at are judged first.

use std::net::SocketAddr;

use auth::UserClaims;
use axum::{
	Extension,
	extract::{ConnectInfo, WebSocketUpgrade},
	response::Response,
};
use common::{
	socket::{ResourceSender, SocketMessage, upgrade_socket},
	utils::LockedAtomic,
};
use tokio::sync::watch;

use crate::{
	db::{DB, DBStats},
	serve::socket_opts,
	sweep,
};

pub async fn websocket_handler(
	ws: WebSocketUpgrade,
	Extension(user): Extension<UserClaims>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(tx_resource): Extension<ResourceSender>,
	Extension(rx_shutdown): Extension<watch::Receiver<()>>,
	ConnectInfo(address): ConnectInfo<SocketAddr>,
) -> Response {
	let opts = socket_opts(&user);
	let dispatch_user = user.user.clone();
	upgrade_socket(
		ws,
		user.user,
		address,
		tx_resource,
		rx_shutdown,
		opts,
		move |m, _ctx| dispatch(m, &db, &dispatch_user),
	)
}

/// Resource dispatch: turns a request into a reply, or an error reason.
/// Every facet answer is scoped to `user` inside the DB — see
/// `db::DB::facet`.
fn dispatch(
	m: SocketMessage,
	db: &LockedAtomic<DB>,
	user: &str,
) -> Result<Option<SocketMessage>, String> {
	let resource = m.resource.as_str();

	if resource == "facets" {
		return Ok(Some((&db.read().unwrap().facets(user)).into()));
	}
	if let Some(path) = resource.strip_prefix("facets/") {
		let view = db.read().unwrap().facet(user, path)?;
		return Ok(Some((&view).into()));
	}
	if resource == "nudge" {
		// Fire-and-forget. A named path or hash jumps the queue; a bare
		// nudge just brings the next pass sooner.
		if let Some(v) = m
			.value
			.as_deref()
			.and_then(|v| serde_json::from_str::<serde_json::Value>(v).ok())
		{
			if let Some(path) = v["path"].as_str() {
				sweep::nudge_path(path);
			}
			if let Some(b3) = v["b3"].as_str() {
				sweep::nudge_b3(b3);
			}
		}
		sweep::nudge();
		return Ok(None);
	}
	if resource == "proposals" {
		// The inbox's view — same shape as `GET /proposals`, scoped to the
		// asker; the "proposals" ping tells it when to re-request. The
		// state flips stay HTTP doors (`crate::ends`).
		return Ok(Some((&db.read().unwrap().proposal_groups(user)).into()));
	}
	if resource == "status" {
		return Ok(Some((&DBStats::from(&*db.read().unwrap())).into()));
	}

	Err(format!("Resource '{resource}' not recognized"))
}

#[cfg(test)]
mod tests {
	use std::{
		collections::BTreeMap,
		sync::{Arc, RwLock},
	};

	use serde_json::{Value, json};

	use super::*;
	use crate::db::Facts;

	fn msg(resource: &str) -> SocketMessage {
		SocketMessage {
			resource: resource.into(),
			..Default::default()
		}
	}

	fn value_json(r: &SocketMessage) -> Value {
		serde_json::from_str(r.value.as_deref().unwrap()).unwrap()
	}

	fn test_db() -> LockedAtomic<DB> {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		new.insert("aa".repeat(32), Facts {
			kind: "image".into(),
			date: 1_562_198_400, // 2019-07-04
			// A real source — an mtime dates nothing, so a Default (Mtime)
			// row would sit in no by-date at all
			source: crate::rules::DateSource::Name,
			name: "lake.jpg".into(),
			media: "id_a".into(),
			size: 10,
			mtime: 1,
			owners: ["anna".to_string()].into(),
			..Default::default()
		});
		db.replace_facts(new);
		Arc::new(RwLock::new(db))
	}

	#[test]
	fn the_views_answer_and_scope_by_asker() {
		let db = test_db();
		let r = dispatch(msg("facets"), &db, "anna").unwrap().unwrap();
		assert_eq!(
			value_json(&r),
			json!([
				{ "facet": "date", "count": 1 },
				{ "facet": "kind", "count": 1 },
			])
		);
		let r = dispatch(msg("facets/date/2019/07"), &db, "anna")
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r)["files"][0]["name"], "lake.jpg");
		// Somebody else sees an empty facet, never anna's leaves
		let r = dispatch(msg("facets/date"), &db, "bob").unwrap().unwrap();
		assert_eq!(value_json(&r)["dirs"], json!([]));

		let r = dispatch(msg("status"), &db, "anna").unwrap().unwrap();
		assert_eq!(value_json(&r)["facts"], 1);
		assert_eq!(
			value_json(&r)["judgments"],
			0,
			"no model was asked, so nothing is cached"
		);
		assert_eq!(value_json(&r)["vectors"], 0);
		assert_eq!(value_json(&r)["clusters"], 0);
	}

	#[test]
	fn nudge_is_fire_and_forget_and_nonsense_errors() {
		let db = test_db();
		assert_eq!(dispatch(msg("nudge"), &db, "anna"), Ok(None));
		// A named nudge is just as silent — and lands in the queue
		let named = SocketMessage {
			resource: "nudge".into(),
			value: Some(r#"{"path": "hosts/anna/Documents"}"#.into()),
			..Default::default()
		};
		assert_eq!(dispatch(named, &db, "anna"), Ok(None));
		assert!(dispatch(msg("facets/topic"), &db, "anna").is_err());
		assert!(dispatch(msg("nope"), &db, "anna").is_err());
	}
}
