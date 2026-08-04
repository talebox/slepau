use std::{collections::VecDeque, net::SocketAddr, time::Instant};

use auth::UserClaims;
use axum::{
	extract::{ConnectInfo, WebSocketUpgrade},
	response::Response,
	Extension,
};
use common::{
	proquint::Proquint,
	socket::{handle_socket, ResourceSender, SocketMessage, SocketOpts},
	utils::LockedAtomic,
};
use log::info;
use samn_common::node::{LimbId, NodeId};
use serde_json::json;
use tokio::sync::watch;

use crate::{
	db::{NodeUiData, DB},
	views::{self, limb_history, LimbQuery},
};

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
		handle_socket(
			socket,
			user.user,
			address,
			tx_resource,
			rx_shutdown,
			SocketOpts::default(),
			move |m, _ctx| {
				let start = Instant::now();
				let resource = m.resource.clone();
				let r = dispatch(m, &db);
				// Only replies (or errors) get timed, like before
				if !matches!(r, Ok(None)) {
					info!("{}ms for {}", start.elapsed().as_millis(), resource);
				}
				r
			},
		)
	})
}

/// Resource dispatch: turns a request into a reply, or an error reason
fn dispatch(
	m: SocketMessage,
	db: &LockedAtomic<DB>,
) -> Result<Option<SocketMessage>, String> {
	let mut res = m.resource.split('/').collect::<VecDeque<_>>();
	let piece = res.pop_front();

	if piece == Some("commands") {
		return Ok(Some((&db.read().unwrap().commands()).into()));
	} else if piece == Some("edit") {
		if let Some(node_id) = res
			.pop_front()
			.and_then(|piece| Proquint::<NodeId>::from_quint(piece).ok())
		{
			if let Some(ui_data) = m
				.value
				.to_owned()
				.and_then(|v| serde_json::from_str::<NodeUiData>(&v).ok())
			{
				db.write().unwrap().set_ui_data(node_id.inner(), ui_data);
				return Ok(None);
			}
		}
	} else if piece == Some("schedule") {
		if let Some(schedule_raw) = m.value.clone() {
			db.write().unwrap().set_schedule(schedule_raw);
		}
		let raw;
		let parsed;
		{
			let db = db.read().unwrap();
			raw = db.schedule_raw.clone();
			parsed = db.schedule.clone();
		}
		return Ok(Some((&json!({"raw": raw, "parsed": parsed})).into()));
	} else if piece == Some("views") {
		if let Some(piece) = res.pop_front() {
			if piece == "nodes" {
				if let Some(node_id) = res
					.pop_front()
					.and_then(|piece| Proquint::<NodeId>::from_quint(piece).ok())
				{
					if let Some(limb_id) = res.pop_front().and_then(|v| v.parse::<LimbId>().ok()) {
						let mut query = LimbQuery {
							node_id,
							limb_id,
							..Default::default()
						};
						if let Some(period) = res.pop_front().and_then(|v| v.parse().ok()) {
							query.period = period;
						}
						if let Some(limit) = res.pop_front().and_then(|v| v.parse().ok()) {
							query.limit = limit;
						}
						// Limb history
						// views/nodes/<node_id>/<limb_id>/period?/limit?
						return Ok(Some((&limb_history(query)).into()));
					} else {
						// Node Detail
						// views/nodes/<node_id>
						return Ok(Some(
							(&views::node_previews_with_cache(&mut db.write().unwrap(), Some(node_id))
								.get(&node_id))
								.into(),
						));
					}
				} else {
					// All nodes preview
					// views/nodes
					return Ok(Some(
						(&views::node_previews_with_cache(&mut db.write().unwrap(), None)).into(),
					));
				}
			}
		}
	}

	Err(format!("Resource '{}' not recognized", m.resource))
}
