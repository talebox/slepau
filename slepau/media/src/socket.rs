use std::{collections::VecDeque, net::SocketAddr};

use auth::UserClaims;
use axum::{
	extract::{ConnectInfo, WebSocketUpgrade},
	response::Response,
	Extension,
};
use common::{
	socket::{handle_socket, ResourceSender, SocketMessage, SocketOpts},
	utils::LockedAtomic,
};
use log::info;
use serde_json::json;
use tokio::sync::watch;

use crate::db::{
	view::{Cursor, CursorQuery, MediaVec, SortType},
	MediaId, DB,
};

/// Don't let clients ask for unbounded pages
const MAX_PAGE_LIMIT: usize = 100;

pub async fn websocket_handler(
	ws: WebSocketUpgrade,
	Extension(user): Extension<UserClaims>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(tx_resource): Extension<ResourceSender>,
	Extension(rx_shutdown): Extension<watch::Receiver<()>>,
	ConnectInfo(address): ConnectInfo<SocketAddr>,
) -> Response {
	info!("Opening Websocket with {} on {}.", &user.user, address);
	ws.on_upgrade(move |socket| {
		let dispatch_user = user.user.clone();
		handle_socket(
			socket,
			user.user,
			address,
			tx_resource,
			rx_shutdown,
			SocketOpts::default(),
			move |m, _ctx| dispatch(m, &db, &dispatch_user),
		)
	})
}

/// Resource dispatch: turns a request into a reply, or an error reason
fn dispatch(
	m: SocketMessage,
	db: &LockedAtomic<DB>,
	user: &str,
) -> Result<Option<SocketMessage>, String> {
	let get_all = || {
		let mut chunks: MediaVec = db.read().unwrap().get_all(user).into();
		chunks.sort(SortType::Created);

		json!(Vec::<crate::db::Media>::from(chunks))
	};
	// Like get_all, but paged
	let get_paged = |query: CursorQuery| {
		let mut chunks: MediaVec = db.read().unwrap().get_all(user).into();
		chunks.sort(SortType::Created);
		let limit = query.limit.min(MAX_PAGE_LIMIT);
		let search = query
			.search
			.as_deref()
			.map(str::to_lowercase)
			.filter(|s| !s.is_empty());
		let items = chunks
			.0
			.iter()
			.filter(|v| {
				search.as_ref().map_or(true, |s| {
					let m = v.read().unwrap();
					m.name.to_lowercase().contains(s.as_str())
						|| m.id.to_quint().contains(s.as_str())
				})
			})
			.collect::<Vec<_>>();
		let iter = items.iter();
		let data = match query.cursor {
			Some(Cursor::Before(id)) => iter
				.rev()
				.skip_while(|v| v.read().unwrap().id != id)
				.take(limit)
				.map(|f| f.read().unwrap().clone())
				.collect::<Vec<_>>(),
			Some(Cursor::After(id)) => iter
				.skip_while(|v| v.read().unwrap().id != id)
				.take(limit)
				.map(|f| f.read().unwrap().clone())
				.collect::<Vec<_>>(),
			None => iter
				.take(limit)
				.map(|f| f.read().unwrap().clone())
				.collect::<Vec<_>>(),
		};
		json!({"query": query,"data":data})
	};

	let mut res = m.resource.split('/').collect::<VecDeque<_>>();
	let mut piece = res.pop_front();

	if piece == Some("tasks") {
		return Ok(Some((&db.read().unwrap().tasks_len()).into()));
	} else if piece == Some("media") {
		let root_id = res.pop_front().map(MediaId::from_quint);
		if let Some(Ok(id)) = root_id {
			return Ok(Some(
				(&db.read().unwrap().get(id).map(crate::db::Media::from)).into(),
			));
		}
		return Err("Media request needs a valid id".into());
	} else if piece == Some("views") {
		piece = res.pop_front();

		if piece == Some("all") {
			piece = res.pop_front();
			if piece == Some("paged") {
				let cursor_query = m
					.value
					.and_then(|value| serde_json::from_str::<CursorQuery>(&value).ok())
					.unwrap_or_default();
				return Ok(Some((&get_paged(cursor_query)).into()));
			}

			return Ok(Some((&get_all()).into()));
		}
		return Err(format!("View '{piece:?}' not recognized"));
	} else if piece == Some("user") {
		let stats = db.read().unwrap().user_stats(user);

		return Ok(Some((&stats).into()));
	}

	Err(format!("Resource '{}' not recognized", m.resource))
}
