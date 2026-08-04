use std::{collections::VecDeque, net::SocketAddr};

use auth::UserClaims;
use axum::{
	extract::{ConnectInfo, WebSocketUpgrade},
	response::Response,
	Extension,
};
use axum_client_ip::XRealIp;
use common::{
	socket::{
		handle_socket, MessageType, ResourceMessage, ResourceSender, SocketCtx,
		SocketMessage, SocketOpts,
	},
	utils::LockedAtomic,
	vreji::log_ip_user_id,
};
use log::info;
use serde_json::{json, Value};
use tokio::sync::watch;

use crate::db::{
	chunk::ChunkId,
	dbchunk::DBChunk,
	view::{ChunkValue, ChunkVec, ChunkView, SortType, ViewType},
	DB,
};
type ClientIp = XRealIp;

pub async fn websocket_handler(
	ws: WebSocketUpgrade,
	Extension(user): Extension<UserClaims>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(tx_resource): Extension<ResourceSender>,
	Extension(rx_shutdown): Extension<watch::Receiver<()>>,
	ip: ClientIp,
	ConnectInfo(address): ConnectInfo<SocketAddr>,
) -> Response {
	info!("Opening Websocket with {} on {}.", &user.user, address);
	ws.on_upgrade(move |socket| {
		handle_socket(
			socket,
			user.user.clone(),
			address,
			tx_resource,
			rx_shutdown,
			SocketOpts { brotli: true },
			move |m, ctx| dispatch(m, ctx, &db, &user, ip),
		)
	})
}

/// Resource dispatch: turns a request into a reply, or an error reason
fn dispatch(
	m: SocketMessage,
	ctx: &SocketCtx,
	db: &LockedAtomic<DB>,
	user_claims: &UserClaims,
	ip: ClientIp,
) -> Result<Option<SocketMessage>, String> {
	let user = &user_claims.user;
	let get_notes = || {
		let mut chunks: ChunkVec = db.read().unwrap().get_chunks(user).into();
		chunks.sort(SortType::Modified);
		let chunks = chunks.0;
		let chunks = chunks
			.into_iter()
			.map(|v| ChunkView::from((v, user.as_str(), ViewType::Notes)))
			.collect::<Vec<_>>();
		json!(chunks)
	};

	// [[parent,parent], [child,child]]
	let get_subtree = |root: Option<ChunkId>, view_type: ViewType| {
		let root = root.and_then(|id| db.try_read().unwrap().get_chunk(id, user));
		let subtree = db.try_read().unwrap().subtree(
			root.as_ref(),
			&user.as_str().into(),
			&|v| {
				let mut vec = ChunkVec::from(v);
				vec.sort(SortType::ModifiedDynamic(user.as_str().into()));
				vec.into()
			},
			&|v| json!(ChunkView::from((v, user.as_str(), view_type))),
			1,
		);
		json!(subtree)
	};

	let mut res = m.resource.split('/').collect::<VecDeque<_>>();
	let mut piece = res.pop_front();

	if piece == Some("chunks") {
		if let Some(id_str) = res.pop_front() {
			let Ok(id) = id_str.parse::<ChunkId>() else {
				return Err(format!("'{id_str}' is not a ChunkId"));
			};
			piece = res.pop_front();

			if piece == Some("value") {
				if let Some(value) = m.value {
					// User wants to change a value
					let db_chunk: DBChunk = (id, value.as_str()).into();
					match db.write().unwrap().update_chunk(db_chunk, user) {
						Ok((users_to_notify, diff, db_chunk)) => {
							let users = db_chunk.read().unwrap().access_users();
							// The diff's echo gets skipped (we already have the value),
							// the full view does come back around to refresh everything else
							ctx.notify(
								(
									format!("chunks/{}/value/diff", id).as_str(),
									users.clone(),
									&diff,
								)
									.into(),
							);
							ctx
								.tx_resource
								.send(ResourceMessage::from((
									format!("chunks/{}", id).as_str(),
									users,
									&ChunkView::from((db_chunk, user.as_str(), ViewType::Edit)),
								)))
								.ok();

							if !users_to_notify.is_empty() {
								ctx
									.tx_resource
									.send(ResourceMessage::from(("chunks", users_to_notify)))
									.ok();
							}

							log_ip_user_id("chunk_edit", ip.0, user, id.inner().into());
							return Ok(Some(MessageType::Ok.into()));
						},
						Err(err) => {
							log_ip_user_id("chunk_edit_error", ip.0, user, id.inner().into());
							return Ok(Some((MessageType::Error, &format!("{err:?}")).into()));
						},
					}
				} else {
					// Request for "chunks/<id>/value"
					if let Some(v) = db.read().unwrap().get_chunk(id, user) {
						return Ok(Some((&ChunkValue::from(v)).into()));
					}
				}
			} else if piece.is_none() {
				if let Some(v) = db.read().unwrap().get_chunk(id, user) {
					return Ok(Some(
						(&ChunkView::from((v, user.as_str(), ViewType::Edit))).into(),
					));
				}
			}

			return Ok(Some((MessageType::Error, &"NotFound".to_string()).into()));
		}
		// Request for "chunks" isn't served
		return Ok(None);
	} else if piece == Some("views") {
		piece = res.pop_front();
		let root_id = match res.pop_front() {
			Some(id_str) => Some(
				id_str
					.parse::<ChunkId>()
					.map_err(|_| format!("'{id_str}' is not a ChunkId"))?,
			),
			None => None,
		};
		if piece == Some("notes") {
			return Ok(Some((&get_notes()).into()));
		} else if piece == Some("well") {
			return Ok(Some((&get_subtree(root_id, ViewType::Well)).into()));
		} else if piece == Some("graph") {
			return Ok(Some((&get_subtree(root_id, ViewType::Graph)).into()));
		}
		return Err("View needs a name".into());
	} else if piece == Some("user") {
		let mut user = json!(user_claims);
		if let Value::Object(mut user_o) = user {
			let db = db.read().unwrap();
			let chunks = db.get_chunks(&user_claims.user);
			user_o.insert("notes_visible".into(), chunks.len().into());
			user_o.insert(
				"notes_owned".into(),
				chunks
					.iter()
					.filter(|chunk| chunk.read().unwrap().chunk().owner == user_claims.user)
					.count()
					.into(),
			);
			user_o.insert(
				"notes_owned_public".into(),
				chunks
					.iter()
					.filter(|chunk| {
						let chunk = chunk.read().unwrap();
						chunk.chunk().owner == user_claims.user && chunk.has_access(&"public".into())
					})
					.count()
					.into(),
			);
			user = json!(user_o);
		}
		return Ok(Some((&user).into()));
	}

	Err(format!("Resource '{}' not recognized", m.resource))
}

#[cfg(test)]
mod tests {
	use std::{
		collections::HashSet,
		fs,
		net::{IpAddr, Ipv4Addr},
		sync::{Arc, RwLock},
	};

	use tokio::sync::broadcast;

	use super::*;

	fn test_ip() -> XRealIp { XRealIp(IpAddr::V4(Ipv4Addr::LOCALHOST)) }

	/// DB with one chunk owned by john, readable by nina, invisible to poca
	fn test_setup() -> (
		LockedAtomic<DB>,
		SocketCtx,
		broadcast::Receiver<ResourceMessage>,
	) {
		// Keep test vreji logging out of the dev database
		let log_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.tmp/test_vreji_db");
		fs::create_dir_all(log_dir).ok();
		std::env::set_var("DB_PATH_LOG", log_dir);

		let (tx_resource, rx_resource) = broadcast::channel(16);
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		db.write()
			.unwrap()
			.set_chunk("# Notes\nshare: nina r".into(), "john")
			.unwrap();
		(db, SocketCtx::new(tx_resource), rx_resource)
	}

	fn user(name: &str) -> UserClaims {
		UserClaims {
			user: name.into(),
			..Default::default()
		}
	}

	fn msg(resource: &str) -> SocketMessage {
		SocketMessage {
			resource: resource.into(),
			..Default::default()
		}
	}

	/// The id of the one seeded chunk
	fn seed_id(db: &LockedAtomic<DB>) -> ChunkId {
		db.read()
			.unwrap()
			.get_chunks("john")
			.first()
			.unwrap()
			.read()
			.unwrap()
			.chunk()
			.id
	}

	/// Parses a reply's value as JSON
	fn value_json(r: &SocketMessage) -> Value {
		serde_json::from_str(r.value.as_deref().unwrap()).unwrap()
	}

	#[test]
	fn unknown_resource_errors() {
		let (db, ctx, _rx) = test_setup();
		assert_eq!(
			dispatch(msg("nope"), &ctx, &db, &user("john"), test_ip()),
			Err("Resource 'nope' not recognized".into())
		);
	}

	#[test]
	fn bare_chunks_is_not_served() {
		let (db, ctx, _rx) = test_setup();
		assert_eq!(
			dispatch(msg("chunks"), &ctx, &db, &user("john"), test_ip()),
			Ok(None)
		);
	}

	#[test]
	fn invalid_chunk_id_errors() {
		let (db, ctx, _rx) = test_setup();
		assert_eq!(
			dispatch(
				msg("chunks/nope/value"),
				&ctx,
				&db,
				&user("john"),
				test_ip()
			),
			Err("'nope' is not a ChunkId".into())
		);
	}

	#[test]
	fn get_chunk_view() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let r = dispatch(
			msg(&format!("chunks/{id}")),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		assert_eq!(v["owner"], "john");
		// The Edit view doesn't include the value itself, just its hash
		assert!(v.get("value").is_none());
		assert_eq!(
			v["value_hash"],
			json!(common::utils::fnv1a("# Notes\nshare: nina r").to_string())
		);
	}

	#[test]
	fn get_chunk_value() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		for (who, expected) in [("john", true), ("nina", true), ("poca", false)] {
			let r = dispatch(
				msg(&format!("chunks/{id}/value")),
				&ctx,
				&db,
				&user(who),
				test_ip(),
			)
			.unwrap()
			.unwrap();
			if expected {
				assert_eq!(
					serde_json::from_str::<String>(r.value.as_deref().unwrap()).unwrap(),
					"# Notes\nshare: nina r",
					"{who} should read the value"
				);
			} else {
				// No access looks exactly like a missing chunk
				assert_eq!(r._type, Some(MessageType::Error));
				assert_eq!(r.value.as_deref(), Some("\"NotFound\""));
			}
		}
	}

	#[test]
	fn edit_broadcasts_diff_and_view() {
		let (db, ctx, mut rx) = test_setup();
		let id = seed_id(&db);
		let everyone = Some(HashSet::from(["john".to_string(), "nina".to_string()]));

		let m = SocketMessage {
			resource: format!("chunks/{id}/value"),
			value: Some("# Notes\nHello :)\nshare: nina r".into()),
			..Default::default()
		};
		let r = dispatch(m, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(r._type, Some(MessageType::Ok));

		// DB was updated
		assert_eq!(
			db.read()
				.unwrap()
				.get_chunk(id, "john")
				.unwrap()
				.read()
				.unwrap()
				.chunk()
				.value,
			"# Notes\nHello :)\nshare: nina r"
		);

		// First broadcast: the diff, scoped to users with access
		let diff = rx.try_recv().unwrap();
		assert_eq!(diff.message.resource, format!("chunks/{id}/value/diff"));
		assert_eq!(diff.users, everyone);
		assert_eq!(
			serde_json::from_str::<Vec<String>>(&diff.message.value.unwrap()).unwrap(),
			vec!["K1", "AHello :)", "K1"]
		);

		// Second broadcast: the full view, same scoping, with the new value's hash
		let view = rx.try_recv().unwrap();
		assert_eq!(view.message.resource, format!("chunks/{id}"));
		assert_eq!(view.users, everyone);
		let v: Value = serde_json::from_str(&view.message.value.unwrap()).unwrap();
		assert_eq!(
			v["value_hash"],
			json!(common::utils::fnv1a("# Notes\nHello :)\nshare: nina r").to_string())
		);

		// Access didn't change, so no "chunks" list ping
		assert!(rx.try_recv().is_err());
	}

	#[test]
	fn edit_without_access_errors() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let m = SocketMessage {
			resource: format!("chunks/{id}/value"),
			value: Some("# Hacked".into()),
			..Default::default()
		};
		let r = dispatch(m, &ctx, &db, &user("poca"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
		// And the value is untouched
		assert_eq!(
			db.read()
				.unwrap()
				.get_chunk(id, "john")
				.unwrap()
				.read()
				.unwrap()
				.chunk()
				.value,
			"# Notes\nshare: nina r"
		);
	}

	#[test]
	fn views_notes() {
		let (db, ctx, _rx) = test_setup();
		let r = dispatch(msg("views/notes"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r).as_array().unwrap().len(), 1);

		let r = dispatch(msg("views/notes"), &ctx, &db, &user("poca"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r).as_array().unwrap().len(), 0);
	}

	#[test]
	fn views_well() {
		let (db, ctx, _rx) = test_setup();
		let r = dispatch(msg("views/well"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		// GraphView serializes as [value, children?]
		assert_eq!(value_json(&r)[1].as_array().unwrap().len(), 1);
	}

	#[test]
	fn views_needs_a_name() {
		let (db, ctx, _rx) = test_setup();
		assert_eq!(
			dispatch(msg("views"), &ctx, &db, &user("john"), test_ip()),
			Err("View needs a name".into())
		);
	}

	#[test]
	fn user_resource_has_note_stats() {
		let (db, ctx, _rx) = test_setup();
		let r = dispatch(msg("user"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v["user"], "john");
		assert_eq!(v["notes_visible"], 1);
		assert_eq!(v["notes_owned"], 1);
		assert_eq!(v["notes_owned_public"], 0);
	}
}
