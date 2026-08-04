use std::{collections::VecDeque, net::SocketAddr};

use auth::UserClaims;
use axum::{
	extract::{ConnectInfo, WebSocketUpgrade},
	response::Response,
	Extension,
};
use common::{
	socket::{handle_socket, MessageType, ResourceSender, SocketMessage, SocketOpts},
	utils::LockedAtomic,
};
use log::info;
use tokio::sync::watch;

use crate::store::{
	defs::{ItemId, Product},
	Store,
};

pub async fn websocket_handler(
	ws: WebSocketUpgrade,
	Extension(user): Extension<UserClaims>,
	Extension(db): Extension<LockedAtomic<Store>>,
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
			move |m, _ctx| dispatch(m, &db),
		)
	})
}

/// Resource dispatch: turns a request into a reply, or an error reason
fn dispatch(
	m: SocketMessage,
	db: &LockedAtomic<Store>,
) -> Result<Option<SocketMessage>, String> {
	let mut res = m.resource.split('/').collect::<VecDeque<_>>();
	let piece = res.pop_front();

	if piece == Some("products") {
		if let Some(id) = res.pop_front() {
			match id.parse::<ItemId>() {
				Ok(id) => {
					if let Some(value) = m.value {
						// They want to insert a product
						match toml::from_str::<Product>(&value) {
							Ok(product) => {
								db.write().unwrap().set_product(product);
								return Ok(Some(MessageType::Ok.into()));
							},
							Err(err) => {
								return Ok(Some(
									(
										MessageType::Error,
										&format!("Failed to parse product: {:?}", err),
									)
										.into(),
								));
							},
						}
					} else {
						// They want a specific product
						let product = db.read().unwrap().get_product(id);
						if let Some(product) = product {
							return Ok(Some((&product).into()));
						} else {
							return Ok(Some((MessageType::Error, &"Product not found").into()));
						}
					}
				},
				Err(err) => {
					return Ok(Some(
						(
							MessageType::Error,
							&format!("Id couldn't be parsed: {:?}", err),
						)
							.into(),
					))
				},
			}
		} else {
			// They want all products
			return Ok(Some((&db.read().unwrap().products()).into()));
		}
	}

	Err(format!("Resource '{}' not recognized", m.resource))
}
