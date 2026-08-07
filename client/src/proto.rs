//! The wire protocol, shared by every slepau service and the client core.
//!
//! Pure serde + brotli, no axum: `common::socket` re-exports these types
//! and adapts the codec to axum's `Message`, so service code keeps using
//! `common::socket::SocketMessage` untouched.

use std::io::BufWriter;

use proquint::Quintable;
use serde::{Deserialize, Serialize};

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

	/// Client-minted proquint identifying a queued write, so a replay
	/// after an ambiguous failure can't apply twice. Absent for reads and
	/// for clients that don't journal (today's browser).
	#[serde(skip_serializing_if = "Option::is_none")]
	pub op: Option<String>,
	/// The `value_hash` this write was made against, i.e. the version the
	/// writer believed it was editing. Absent means "no opinion".
	#[serde(skip_serializing_if = "Option::is_none")]
	pub base: Option<String>,
}

/// The node-level resource carrying [`Sealed`]: broadcast on every seal,
/// pollable on connect (`{"resource": "sealed"}` answers with the
/// current value, or `null` from a node that doesn't seal).
pub const SEALED: &str = "sealed";

/// How far the node's pool has caught up with its DB.
///
/// A write acked with `seq <= this` is sealed — content-addressed,
/// signed and on the owner's disk. The journal's awaiting-durable tail
/// keys on exactly that; the grey check still fills at ack.
#[derive(Serialize, Deserialize, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Sealed {
	/// The highest snapshot sequence sealed for the node's dataset
	pub seq: u64,
	/// Unix seconds of that seal, so a widget can say "sealed n s ago".
	/// `0` means this node has never sealed.
	pub secs: u64,
}

/// Mints an op id: a random 32-bit proquint (`babab_dabab`).
///
/// Short on purpose — it ends up in a conflict copy's title, where a
/// human has to read it.
pub fn mint_op() -> String { rand::random::<u32>().to_quint() }

/// `chunks/<id>/value` → `chunks/<fresh id>/value`. Every id in the stack
/// is a proquint, so minting one is minting the other.
///
/// Two callers, one rule: [`conn`](crate::conn) re-mints a create whose id
/// the owner says is taken, and [`demote`](crate::demote) re-mints a
/// conflict copy the owner has nothing to fork from. Both are "put this
/// content somewhere the owner has no opinion about", and both must agree
/// on where the id lives in a resource path.
pub fn remint_resource(resource: &str) -> Option<String> {
	let mut parts: Vec<&str> = resource.split('/').collect();
	let fresh = mint_op();
	*parts.get_mut(1)? = &fresh;
	Some(parts.join("/"))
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

/// Serializes to the text wire format
pub fn to_text(v: &SocketMessage) -> String { serde_json::to_string(v).unwrap() }

/// Parses the text wire format, `None` on anything unparseable
pub fn from_text(v: &str) -> Option<SocketMessage> { serde_json::from_str(v).ok() }

/// Serializes to the brotli-compressed binary wire format (chunk's)
pub fn to_brotli(v: &SocketMessage) -> Vec<u8> {
	let text = to_text(v);
	let mut r = text.as_bytes();
	let mut w = Vec::new();
	brotli::BrotliCompress(&mut r, &mut w, &brotli::enc::BrotliEncoderParams::default())
		.unwrap();
	w
}

/// Parses the brotli-compressed binary wire format
pub fn from_brotli(v: &[u8]) -> Option<SocketMessage> {
	let mut r = v;
	let mut w = BufWriter::new(Vec::new());
	brotli::BrotliDecompress(&mut r, &mut w).ok()?;
	from_text(&String::from_utf8(w.into_inner().ok()?).ok()?)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn wire_format_is_pinned() {
		let m = SocketMessage {
			id: Some(3),
			_type: Some(MessageType::Error),
			resource: "chunks".into(),
			value: Some("\"bad\"".into()),
			op: None,
			base: None,
		};
		assert_eq!(
			to_text(&m),
			r#"{"id":3,"type":"Err","resource":"chunks","value":"\"bad\""}"#
		);
		// Empty fields are omitted from the wire format
		assert_eq!(to_text(&SocketMessage::default()), "{}");
	}

	#[test]
	fn journaled_write_wire_format_is_pinned() {
		let m = SocketMessage {
			resource: "chunks/babab_dabab/value".into(),
			value: Some("\"# Note\"".into()),
			op: Some("lusab_babad".into()),
			base: Some("1234".into()),
			..Default::default()
		};
		assert_eq!(
			to_text(&m),
			r##"{"resource":"chunks/babab_dabab/value","value":"\"# Note\"","op":"lusab_babad","base":"1234"}"##
		);
	}

	#[test]
	fn legacy_message_parses_without_op_or_base() {
		let m = from_text(r#"{"resource":"chunks","value":"1"}"#).unwrap();
		assert_eq!(m.op, None);
		assert_eq!(m.base, None);
	}

	#[test]
	fn text_roundtrip() {
		let m = SocketMessage::from(("chunks", &serde_json::json!({"a": 1})));
		assert_eq!(from_text(&to_text(&m)), Some(m));
	}

	#[test]
	fn brotli_roundtrip() {
		let m = SocketMessage::from(("chunks/abc/value", &"hello world".to_string()));
		assert_eq!(from_brotli(&to_brotli(&m)), Some(m));
	}

	#[test]
	fn invalid_input_rejected() {
		assert_eq!(from_text("not json"), None);
		assert_eq!(from_text("{}"), Some(Default::default()));
		assert_eq!(from_brotli(b"not brotli"), None);
	}

	#[test]
	fn the_sealed_resource_is_pinned() {
		let m = SocketMessage::from((SEALED, &Sealed { seq: 7, secs: 12 }));
		assert_eq!(
			to_text(&m),
			r#"{"resource":"sealed","value":"{\"seq\":7,\"secs\":12}"}"#
		);
		// A node that doesn't seal answers `null`, and an older one answers
		// with fields this build may not have
		assert_eq!(
			serde_json::from_str::<Option<Sealed>>("null").unwrap(),
			None
		);
		assert_eq!(
			serde_json::from_str::<Sealed>(r#"{"seq":3}"#).unwrap(),
			Sealed { seq: 3, secs: 0 }
		);
	}

	#[test]
	fn minted_ops_are_proquints_and_differ() {
		let op = mint_op();
		assert_eq!(op.len(), 11, "u32 proquint is 2 quints + separator");
		assert_ne!(op, mint_op());
	}
}
