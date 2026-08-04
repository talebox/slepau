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
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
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
	pub fn new(tx_resource: ResourceSender) -> Self {
		Self {
			tx_resource,
			own_ids: Default::default(),
		}
	}
	/// Broadcast a message, skipping its echo when it comes back around
	pub fn notify(&self, m: ResourceMessage) {
		self.own_ids.write().unwrap().insert(m.id);
		self.tx_resource.send(m).ok();
	}
}

fn decode(m: Message, brotli: bool) -> Option<SocketMessage> {
	let text = match m {
		Message::Text(t) => t.to_string(),
		Message::Binary(b) if brotli => {
			let mut r = &b[..];
			let mut w = BufWriter::new(Vec::new());
			brotli::BrotliDecompress(&mut r, &mut w).ok()?;
			String::from_utf8(w.into_inner().ok()?).ok()?
		},
		_ => return None,
	};
	serde_json::from_str(&text).ok()
}

/// Echoes the request's resource/id, reconciling the Ok type with id presence
fn reply(resource: &str, id: Option<usize>, mut v: SocketMessage) -> SocketMessage {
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
}

fn encode(v: &SocketMessage, brotli: bool) -> Message {
	let text = serde_json::to_string(v).unwrap();
	if brotli {
		let mut r = text.as_bytes();
		let mut w = Vec::new();
		brotli::BrotliCompress(&mut r, &mut w, &brotli::enc::BrotliEncoderParams::default())
			.unwrap();
		Message::Binary(w.into())
	} else {
		Message::Text(text.into())
	}
}

/// Filters a broadcast for this connection's user:
/// Ok(Some) gets delivered, Ok(None) gets skipped, Err closes the connection.
/// `close_for_users` wins over everything, including echo skipping.
fn handle_resource(
	user: &str,
	ctx: &SocketCtx,
	message: ResourceMessage,
) -> Result<Option<String>, ()> {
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
	let ctx = SocketCtx::new(tx_resource);

	let (mut tx_socket, mut rx_socket) = socket.split();

	loop {
		tokio::select! {
			// Handles Websocket incoming
			m = rx_socket.next() => {
				match m {
					Some(Ok(m)) => {
						if let Some(req) = decode(m, opts.brotli) {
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
								if tx_socket.send(encode(&v, opts.brotli)).await.is_err() {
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
						match handle_resource(user, &ctx, m) {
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

#[cfg(test)]
mod tests {
	use super::*;

	fn test_ctx() -> SocketCtx { SocketCtx::new(broadcast::channel(1).0) }

	fn users(list: &[&str]) -> HashSet<String> {
		list.iter().map(|v| v.to_string()).collect()
	}

	// Wire format

	#[test]
	fn wire_format_is_pinned() {
		let m = SocketMessage {
			id: Some(3),
			_type: Some(MessageType::Error),
			resource: "chunks".into(),
			value: Some("\"bad\"".into()),
		};
		assert_eq!(
			serde_json::to_string(&m).unwrap(),
			r#"{"id":3,"type":"Err","resource":"chunks","value":"\"bad\""}"#
		);
		// Empty fields are omitted from the wire format
		assert_eq!(
			serde_json::to_string(&SocketMessage::default()).unwrap(),
			"{}"
		);
	}

	// reply()

	#[test]
	fn reply_with_id_gets_ok_type() {
		let r = reply("chunks", Some(1), SocketMessage::default());
		assert_eq!(r.id, Some(1));
		assert_eq!(r._type, Some(MessageType::Ok));
		assert_eq!(r.resource, "chunks");
	}

	#[test]
	fn reply_with_id_keeps_error_type() {
		let r = reply("chunks", Some(1), (MessageType::Error, &"bad").into());
		assert_eq!(r._type, Some(MessageType::Error));
		assert_eq!(r.value.as_deref(), Some("\"bad\""));
	}

	#[test]
	fn reply_without_id_strips_ok_type() {
		// Fire-and-forget replies must not look like request confirmations
		let r = reply("chunks", None, MessageType::Ok.into());
		assert_eq!(r.id, None);
		assert_eq!(r._type, None);
	}

	#[test]
	fn reply_without_id_keeps_error_type() {
		let r = reply("chunks", None, (MessageType::Error, &"bad").into());
		assert_eq!(r._type, Some(MessageType::Error));
	}

	// encode()/decode()

	#[test]
	fn text_roundtrip() {
		let m = SocketMessage::from(("chunks", &serde_json::json!({"a": 1})));
		let msg = encode(&m, false);
		assert!(matches!(msg, Message::Text(_)));
		assert_eq!(decode(msg, false), Some(m));
	}

	#[test]
	fn brotli_roundtrip() {
		let m = SocketMessage::from(("chunks/abc/value", &"hello world".to_string()));
		let msg = encode(&m, true);
		assert!(matches!(msg, Message::Binary(_)));
		assert_eq!(decode(msg, true), Some(m));
	}

	#[test]
	fn binary_rejected_without_brotli() {
		let m = SocketMessage {
			resource: "chunks".into(),
			..Default::default()
		};
		let msg = encode(&m, true);
		assert_eq!(decode(msg, false), None);
	}

	#[test]
	fn invalid_json_rejected() {
		assert_eq!(decode(Message::Text("not json".into()), false), None);
		assert_eq!(
			decode(Message::Text("{}".into()), false),
			Some(Default::default())
		);
	}

	// handle_resource()

	#[test]
	fn close_for_users_closes_listed_user() {
		let m = ResourceMessage {
			close_for_users: Some(users(&["anna"])),
			..ResourceMessage::from("chunks")
		};
		assert_eq!(handle_resource("anna", &test_ctx(), m), Err(()));
	}

	#[test]
	fn close_for_users_ignores_unlisted_user() {
		let m = ResourceMessage {
			close_for_users: Some(users(&["bob"])),
			..ResourceMessage::from("chunks")
		};
		assert!(matches!(
			handle_resource("anna", &test_ctx(), m),
			Ok(Some(_))
		));
	}

	#[test]
	fn close_beats_own_echo() {
		let ctx = test_ctx();
		let m = ResourceMessage {
			close_for_users: Some(users(&["anna"])),
			..ResourceMessage::from("chunks")
		};
		ctx.own_ids.write().unwrap().insert(m.id);
		assert_eq!(handle_resource("anna", &ctx, m), Err(()));
	}

	#[test]
	fn own_echo_is_skipped_once() {
		let ctx = test_ctx();
		let m = ResourceMessage::from("chunks");
		ctx.own_ids.write().unwrap().insert(m.id);
		assert_eq!(handle_resource("anna", &ctx, m.clone()), Ok(None));
		// The id is consumed: the same message again is delivered normally
		assert!(matches!(handle_resource("anna", &ctx, m), Ok(Some(_))));
	}

	#[test]
	fn scoped_users_filter() {
		let m = ResourceMessage::from(("chunks", users(&["bob"])));
		assert_eq!(handle_resource("anna", &test_ctx(), m.clone()), Ok(None));
		assert!(matches!(
			handle_resource("bob", &test_ctx(), m),
			Ok(Some(_))
		));
	}

	#[test]
	fn unscoped_broadcast_reaches_everyone() {
		assert!(matches!(
			handle_resource("anna", &test_ctx(), ResourceMessage::from("chunks")),
			Ok(Some(_))
		));
	}

	#[test]
	fn delivered_message_is_serialized() {
		let m =
			ResourceMessage::from(("chunks", users(&["anna"]), &serde_json::json!([1, 2])));
		let Ok(Some(text)) = handle_resource("anna", &test_ctx(), m) else {
			panic!("message should be delivered")
		};
		let parsed: SocketMessage = serde_json::from_str(&text).unwrap();
		assert_eq!(parsed.resource, "chunks");
		assert_eq!(parsed.value.as_deref(), Some("[1,2]"));
	}
}
