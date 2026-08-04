use std::{
	collections::VecDeque, io::BufWriter, net::SocketAddr, sync::RwLock, time::Duration,
};

use auth::UserClaims;
use axum::{
	extract::{
		ws::{Message, WebSocket, WebSocketUpgrade},
		ConnectInfo,
	},
	response::Response,
	Extension,
};
use common::{
	socket::{MessageType, ResourceMessage, ResourceSender, SocketMessage},
	utils::LockedAtomic,
	vreji::log_ip_user_id,
};
use futures_util::{SinkExt, StreamExt};
use log::{error, info};
use serde_json::{json, Value};
use tokio::{sync::watch, time};

use crate::store::{
	defs::{ItemId, Product},
	Store,
};

pub async fn websocket_handler(
	ws: WebSocketUpgrade,
	Extension(_user): Extension<UserClaims>,
	Extension(db): Extension<LockedAtomic<Store>>,
	Extension(tx_r): Extension<ResourceSender>,
	Extension(shutdown_rx): Extension<watch::Receiver<()>>,
	ConnectInfo(address): ConnectInfo<SocketAddr>,
) -> Response {
	info!("Opening Websocket with {} on {}.", &_user.user, address);
	ws.on_upgrade(move |socket| {
		handle_socket(socket, _user, db, tx_r, shutdown_rx, address)
	})
}

async fn handle_socket(
	socket: WebSocket,
	user_claims: UserClaims,
	db: LockedAtomic<Store>,
	tx_resource: ResourceSender,
	mut shutdown_rx: watch::Receiver<()>,
	address: SocketAddr,
) {
	let user = &user_claims.user;
	// Create a new receiver for our Broadcast
	let mut rx_resource = tx_resource.subscribe();

	let (mut tx_socket, mut rx_socket) = socket.split();

	// Keep last resource id so when we're sending
	// a message in resource stream, we don't process
	// the message on the instance that sent it
	// (if it was incremented by that instance beforehand)
	let resource_id_last = RwLock::new(0);

	let handle_incoming = |m| {
		let text;
		if let Message::Text(m) = m {
			// Set the text data
			text = m;
		} else {
			return None;
		}

		let m = serde_json::from_str::<SocketMessage>(&text).ok()?;

		// let page_query = m.value.as_ref().and_then(|v| serde_json::from_str::<PageQuery>(v.as_str()).ok()).unwrap_or_default();
		let reply = |mut v: SocketMessage| {
			v.resource = m.resource.to_owned();
			v.id = m.id;
			match v.id {
				// If message has an id but not a type, then send ok
				Some(_) => {
					if v._type.is_none() {
						v._type = Some(MessageType::Ok)
					}
				},
				// There's no point in sending an OK to an unspecified id
				None => {
					if v._type == Some(MessageType::Ok) {
						v._type = None;
					};
				},
			}
			// Send message
			let text = serde_json::to_string(&v).unwrap();
			Some(Message::Text(text.into()))
		};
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
									return reply(MessageType::Ok.into());
								},
								Err(err) => {
									return reply(
										(
											MessageType::Error,
											&format!("Failed to parse product: {:?}", err),
										)
											.into(),
									);
								},
							}
						} else {
							// They want a specific product
							let product = db.read().unwrap().get_product(id);
							if let Some(product) = product {
								return reply((&product).into());
							} else {
								return reply((MessageType::Error, &"Product not found").into());
							}
						}
					},
					Err(err) => {
						return reply(
							(
								MessageType::Error,
								&format!("Id couldn't be parsed: {:?}", err),
							)
								.into(),
						)
					},
				}
			} else {
				// They want all products
				return reply((&db.read().unwrap().products()).into());
			}
		}

		None
	};

	let handle_resource = |message: ResourceMessage| -> Result<Vec<String>, ()> {
		let mut messages = vec![];
		if let Some(users) = message.close_for_users {
			if users.contains(user) {
				return Err(());
			}
		}
		{
			// Only continue if the message's id is greater than our last processed id
			let mut resource_id_last = resource_id_last.write().unwrap();
			if message.id <= *resource_id_last {
				return Ok(messages);
			}
			*resource_id_last = message.id;
		}
		// Only continue if the connected user is part of the list of users in the message
		if let Some(users) = message.users {
			if !users.contains(user) {
				return Ok(messages);
			}
		}

		info!("Triggered '{}' to '{}'", &message.message.resource, user);

		messages.push(serde_json::to_string(&message.message).unwrap());

		Ok(messages)
	};

	loop {
		tokio::select! {
			// Handles Websocket incomming
			m = rx_socket.next() => {
				if let Some(m) = m{

					if let Ok(m) = m {
						// info!("Received {m:?}");
						if let Some(m) = handle_incoming(m){
							tx_socket.send(m).await.unwrap();
						};
					}else{
						info!("Received Err from {address}, client disconnected");
						break;
					}
				}else{
					info!("Received None from {address}, client disconnected");
					break;
				}
			}
			// Handles resource incoming
			m = rx_resource.recv() => {
				if let Ok(m) = m {
					if let Ok(ms) = handle_resource(m){
						for m in ms {
							tx_socket.feed(Message::Text(m.into())).await.unwrap();
						}
						if let Err(err) = tx_socket.flush().await {
								info!("Got {err:?} while sending to {address}, assuming client disconnected");
								break;
						};
					}else{break;}

				}else{
					error!("Received Err resource {m:?} on {address}, closing connection.");
					match tx_socket.close().await{
						Ok(()) => {info!("Socket {address} closed successfully!")}
						Err(err) => {error!("Got {err:?} on {address} while closing");}
					}
					break;
				}
			}
			_ = shutdown_rx.changed() => {
				break;
			}
			// Send a ping message
			_ = time::sleep(Duration::from_secs(20u64)) => {
				tx_socket.send(Message::Ping(vec![50u8].into())).await.unwrap();
				continue;
			}
		}
	}

	info!("Closed socket with {user} on {address}");
}
