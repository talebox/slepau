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
//!
//! That door is open to anyone with a socket, so it is also the only one
//! here that guards what it hears (R13): a value it can't read, a path
//! longer than a filesystem could have handed kurji, or a `b3` that is
//! not a hash is refused and reaches no queue. What it deliberately does
//! *not* ask is who owns the path — a nudge only reorders what a pass
//! would spend anyway, and the queue's own cap (`sweep`) bounds it.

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
use serde::Deserialize;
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
		// nudge just brings the next pass sooner. A value the door can't
		// read queues nothing at all — not even the bare nudge, so a
		// client that's saying nonsense hears about it once.
		if let Some(value) = m.value.as_deref() {
			let named = read_nudge(value)?;
			if let Some(path) = &named.path {
				sweep::nudge_path(path);
			}
			if let Some(b3) = &named.b3 {
				sweep::nudge_b3(b3);
			}
		}
		sweep::nudge();
		return Ok(None);
	}
	if resource == "status" {
		return Ok(Some((&DBStats::from(&*db.read().unwrap())).into()));
	}

	Err(format!("Resource '{resource}' not recognized"))
}

/// The longest `path` a nudge may name — `PATH_MAX`, where the paths
/// kurji can have walked stop. A longer one names no directory, so it
/// could only cost one of the queue's slots and evict a name that means
/// something.
const MAX_NUDGE_PATH: usize = 4096;

/// The most a whole nudge value may weigh: a path, a hash, and the JSON
/// around them. Weighed before it is parsed — anyone with a socket can
/// send one, and a megabyte of JSON costs the same whether or not it
/// turns out to name anything.
const MAX_NUDGE_VALUE: usize = MAX_NUDGE_PATH + 256;

/// What a `nudge` may name. Both are optional — a bare `{}` is just the
/// bare nudge — and anything else in the object is ignored, so a newer
/// client's extra hint never costs it the nudge it came for.
#[derive(Deserialize)]
struct Nudge {
	path: Option<String>,
	b3: Option<String>,
}

/// The nudge door's guard (R13): weigh the value, insist on the two
/// words this door knows, and hand the queue only what could match
/// something. The queue itself is bounded and forgets the oldest
/// ([`sweep`]) — this is what keeps it full of real names.
fn read_nudge(value: &str) -> Result<Nudge, String> {
	if value.len() > MAX_NUDGE_VALUE {
		return Err("That's a lot of nudge for one path and a hash.".into());
	}
	let named: Nudge = serde_json::from_str(value)
		.map_err(|_| "A nudge names a path, a b3, or nothing at all.".to_string())?;
	// The reasons never quote what came in: they land in this box's log.
	if let Some(path) = &named.path {
		if path.len() > MAX_NUDGE_PATH {
			return Err("That path is too long to nudge.".into());
		}
	}
	if let Some(b3) = &named.b3 {
		if !is_b3(b3) {
			return Err("That's not a content hash.".into());
		}
	}
	Ok(named)
}

/// A content hash as every door in the house spells one: 64 hex
/// characters. A nudged hash is only ever matched against a record's
/// own, so one that could never be a record's can only take a slot.
fn is_b3(s: &str) -> bool { s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) }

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
			source: smuni::rules::DateSource::Name,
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

	fn nudge(value: &str) -> SocketMessage {
		SocketMessage {
			resource: "nudge".into(),
			value: Some(value.into()),
			..Default::default()
		}
	}

	/// **The nudge door only hears what could mean something (R13).**
	///
	/// Anyone with a socket can nudge, and the queue behind it is small
	/// on purpose (`sweep`'s cap) — so a name that could never match a
	/// walked directory or a record's hash must not get to take a slot
	/// from one that could. Nothing here is an ownership question: a
	/// nudge only reorders what a pass would spend anyway.
	#[test]
	fn a_nudge_the_door_cant_use_is_refused() {
		let db = test_db();
		let long = "a".repeat(MAX_NUDGE_PATH + 1);
		assert!(
			dispatch(nudge(&json!({ "path": long }).to_string()), &db, "anna").is_err(),
			"longer than any path kurji could have walked"
		);
		assert!(
			dispatch(nudge(&"x".repeat(MAX_NUDGE_VALUE + 1)), &db, "anna").is_err(),
			"weighed before it is parsed"
		);
		assert!(
			dispatch(nudge("{\"path\": 5}"), &db, "anna").is_err(),
			"a path is a string"
		);
		assert!(dispatch(nudge("not json at all"), &db, "anna").is_err());
		assert!(
			dispatch(nudge(&json!({ "b3": "nope" }).to_string()), &db, "anna").is_err(),
			"a hash is 64 hex characters"
		);

		// …and what it can use still lands, silently. The hash is the one
		// `sweep`'s own test requeues, so a queue shared by both tests
		// dedups instead of disagreeing.
		let hash = json!({ "b3": "aa".repeat(32) }).to_string();
		assert_eq!(dispatch(nudge(&hash), &db, "anna"), Ok(None));
		assert_eq!(dispatch(nudge("{}"), &db, "anna"), Ok(None), "a bare nudge");
		let extra = json!({ "b3": "aa".repeat(32), "hint": 1 }).to_string();
		assert_eq!(
			dispatch(nudge(&extra), &db, "anna"),
			Ok(None),
			"a word this door doesn't know costs nothing"
		);
	}
}
