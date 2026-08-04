use std::{
	collections::HashSet,
	io::BufWriter,
	net::SocketAddr,
	sync::{
		atomic::{AtomicUsize, Ordering},
		Arc, RwLock,
	},
	time::Duration,
};

use axum::extract::ws::{Message, WebSocket};
use futures::{SinkExt, StreamExt};
use log::{error, info};
use serde::{Deserialize, Serialize};
use tokio::{
	sync::{broadcast, watch},
	time,
};

/// A SocketMessage Type, either an Error, or Ok
///
/// (explicit confirmation, or explicit error)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum MessageType {
	// Id + Ok + Value?
	Ok,
	// Id + Err + Value?
	#[serde(rename = "Err")]
	Error,
}

/// A transactional type for WebSocket messages
///
/// A simpler HTTP I guess...
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct SocketMessage {
	#[serde(skip_serializing_if = "Option::is_none")]
	pub id: Option<usize>,
	// Is this OK, or Error
	#[serde(rename = "type", skip_serializing_if = "Option::is_none")]
	pub _type: Option<MessageType>,
	/// What resource are we sending/receiving
	#[serde(skip_serializing_if = "String::is_empty")]
	pub resource: String,
	/// What value are we sending/receiving
	#[serde(skip_serializing_if = "Option::is_none")]
	pub value: Option<String>,
}
/**
 * (Value)
 */
impl<T: Serialize> From<&T> for SocketMessage {
	fn from(value: &T) -> Self {
		Self {
			value: serde_json::to_string(value).ok(),
			..Default::default()
		}
	}
}

/**
 * (Resource, Value)
 */
impl<T: Serialize> From<(&str, &T)> for SocketMessage {
	fn from((resource, value): (&str, &T)) -> Self {
		Self {
			resource: resource.into(),
			value: serde_json::to_string(value).ok(),
			..Default::default()
		}
	}
}

/**
 * (Type, Value)
 */
impl<T: Serialize> From<(MessageType, &T)> for SocketMessage {
	fn from((_type, value): (MessageType, &T)) -> Self {
		Self {
			_type: Some(_type),
			value: serde_json::to_string(value).ok(),
			..Default::default()
		}
	}
}
/**
 * (Type)
 */
impl From<MessageType> for SocketMessage {
	fn from(_type: MessageType) -> Self {
		Self {
			_type: Some(_type),
			..Default::default()
		}
	}
}

pub type ResourceSender = broadcast::Sender<ResourceMessage>;

#[derive(Clone, Debug)]
pub struct ResourceMessage {
	pub id: usize,
	pub users: Option<HashSet<String>>,
	/// If this is Some, sockets that have contained users will close.
	pub close_for_users: Option<HashSet<String>>,

	pub message: SocketMessage,
}
impl Default for ResourceMessage {
	fn default() -> Self {
		Self {
			id: resource_id_next(),
			users: Default::default(),
			message: Default::default(),
			close_for_users: Default::default(),
		}
	}
}
/**
 * (Message)
 */
impl From<SocketMessage> for ResourceMessage {
	fn from(message: SocketMessage) -> Self {
		Self {
			message,
			..Default::default()
		}
	}
}
/**
 * (Message, Users)
 */
impl From<(SocketMessage, HashSet<String>)> for ResourceMessage {
	fn from((message, users): (SocketMessage, HashSet<String>)) -> Self {
		Self {
			message,
			users: Some(users),
			..Default::default()
		}
	}
}

/**
 * Resource
 */
impl From<&str> for ResourceMessage {
	fn from(value: &str) -> Self {
		Self {
			message: SocketMessage {
				resource: value.into(),
				..Default::default()
			},
			..Default::default()
		}
	}
}

/**
 * (Resource, Users)
 */
impl From<(&str, HashSet<String>)> for ResourceMessage {
	fn from((resource, users): (&str, HashSet<String>)) -> Self {
		Self {
			message: SocketMessage {
				resource: resource.into(),
				..Default::default()
			},
			users: Some(users),
			..Default::default()
		}
	}
}
/**
 * (Resource, Users, Value)
 */
impl<T: Serialize> From<(&str, HashSet<String>, &T)> for ResourceMessage {
	fn from((resource, users, value): (&str, HashSet<String>, &T)) -> Self {
		Self {
			message: SocketMessage::from((resource, value)),
			users: Some(users),
			..Default::default()
		}
	}
}

static RESOURCE_ID: AtomicUsize = AtomicUsize::new(0);
fn resource_id_next() -> usize { RESOURCE_ID.fetch_add(1, Ordering::Relaxed) }

/// Options for [`handle_socket`]
#[derive(Default)]
pub struct SocketOpts {
	/// Accept brotli-compressed binary requests and send brotli-compressed
	/// binary replies (chunk's wire format). Broadcasts stay plain text.
	pub brotli: bool,
}

/// Per-connection context handed to the resource handler
pub struct SocketCtx {
	pub tx_resource: ResourceSender,
	/// Broadcast ids this connection sent itself, whose echoes get skipped
	own_ids: Arc<RwLock<HashSet<usize>>>,
}
impl SocketCtx {
	/// Broadcast a message, skipping its echo when it comes back around
	pub fn notify(&self, m: ResourceMessage) {
		self.own_ids.write().unwrap().insert(m.id);
		self.tx_resource.send(m).ok();
	}
}

/**
 * The shared websocket loop: decoding, reply bookkeeping, broadcast
 * filtering, ping and shutdown handling. Services only supply the
 * resource dispatch via `handler`.
 *
 * The handler answers `Ok(Some(reply))` to reply, `Ok(None)` to stay
 * silent, or `Err(reason)` to log it and reply `Err(reason)`.
 */
pub async fn handle_socket<F>(
	socket: WebSocket,
	user: String,
	address: SocketAddr,
	tx_resource: ResourceSender,
	mut rx_shutdown: watch::Receiver<()>,
	opts: SocketOpts,
	handler: F,
) where
	F: Fn(SocketMessage, &SocketCtx) -> Result<Option<SocketMessage>, String>,
{
	let user = user.as_str();
	// Create a new receiver for our Broadcast
	let mut rx_resource = tx_resource.subscribe();
	let ctx = SocketCtx {
		tx_resource,
		own_ids: Default::default(),
	};

	let (mut tx_socket, mut rx_socket) = socket.split();

	let decode = |m: Message| -> Option<SocketMessage> {
		let text = match m {
			Message::Text(t) => t.to_string(),
			Message::Binary(b) if opts.brotli => {
				let mut r = &b[..];
				let mut w = BufWriter::new(Vec::new());
				brotli::BrotliDecompress(&mut r, &mut w).ok()?;
				String::from_utf8(w.into_inner().ok()?).ok()?
			},
			_ => return None,
		};
		serde_json::from_str(&text).ok()
	};

	// Echoes the request's resource/id, reconciling the Ok type with id presence
	let reply =
		|resource: &str, id: Option<usize>, mut v: SocketMessage| -> SocketMessage {
			v.resource = resource.to_owned();
			v.id = id;
			match v.id {
				Some(_) => {
					if v._type.is_none() {
						v._type = Some(MessageType::Ok)
					}
				},
				None => {
					if v._type == Some(MessageType::Ok) {
						v._type = None;
					};
				},
			}
			v
		};

	let encode = |v: &SocketMessage| -> Message {
		let text = serde_json::to_string(v).unwrap();
		if opts.brotli {
			let mut r = text.as_bytes();
			let mut w = Vec::new();
			brotli::BrotliCompress(
				&mut r,
				&mut w,
				&brotli::enc::BrotliEncoderParams::default(),
			)
			.unwrap();
			Message::Binary(w.into())
		} else {
			Message::Text(text.into())
		}
	};

	// Ok(Some) gets delivered, Ok(None) gets skipped, Err closes the connection
	let handle_resource = |message: ResourceMessage| -> Result<Option<String>, ()> {
		if let Some(users) = &message.close_for_users {
			if users.contains(user) {
				return Err(());
			}
		}
		// Skip echoes of messages this socket sent itself
		if ctx.own_ids.write().unwrap().remove(&message.id) {
			return Ok(None);
		}
		// Only continue if the connected user is part of the list of users in the message
		if let Some(users) = &message.users {
			if !users.contains(user) {
				return Ok(None);
			}
		}
		Ok(Some(serde_json::to_string(&message.message).unwrap()))
	};

	loop {
		tokio::select! {
			// Handles Websocket incoming
			m = rx_socket.next() => {
				match m {
					Some(Ok(m)) => {
						if let Some(req) = decode(m) {
							let req_resource = req.resource.clone();
							let req_id = req.id;
							let out = match handler(req, &ctx) {
								Ok(Some(v)) => Some(reply(&req_resource, req_id, v)),
								Ok(None) => None,
								Err(err) => {
									error!("{err}");
									Some(reply(&req_resource, req_id, (MessageType::Error, &err).into()))
								},
							};
							if let Some(v) = out {
								if tx_socket.send(encode(&v)).await.is_err() {
									info!("Failed sending to {address}, client disconnected");
									break;
								};
							}
						}
					},
					Some(Err(err)) => {
						info!("Received {err:?} from {address}, client disconnected");
						break;
					},
					None => {
						info!("Received None from {address}, client disconnected");
						break;
					},
				}
			}
			// Handles resource incoming
			m = rx_resource.recv() => {
				match m {
					Ok(m) => {
						match handle_resource(m) {
							Ok(Some(m)) => {
								if tx_socket.feed(Message::Text(m.into())).await.is_err() {
									info!("Failed sending to {address}, client disconnected");
									break;
								}
								if let Err(err) = tx_socket.flush().await {
									info!("Got {err:?} while sending to {address}, assuming client disconnected");
									break;
								};
							},
							Ok(None) => {},
							Err(()) => break,
						}
					},
					// Receiver fell behind the broadcast channel; skip the missed
					// messages, closing the connection here is too drastic.
					Err(broadcast::error::RecvError::Lagged(n)) => {
						error!("Socket {address} lagged behind by {n} resource messages, skipping them.");
						continue;
					},
					Err(err) => {
						error!("Received Err resource {err:?} on {address}, closing connection.");
						match tx_socket.close().await {
							Ok(()) => info!("Socket {address} closed successfully!"),
							Err(err) => error!("Got {err:?} on {address} while closing"),
						}
						break;
					},
				}
			}
			_ = rx_shutdown.changed() => {
				break;
			}
			// Send a ping message
			_ = time::sleep(Duration::from_secs(20u64)) => {
				if tx_socket.send(Message::Ping(vec![50u8].into())).await.is_err() {
					info!("Failed pinging {address}, client disconnected");
					break;
				};
				continue;
			}
		}
	}

	info!("Closed socket with {user} on {address}");
}
