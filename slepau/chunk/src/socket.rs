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
