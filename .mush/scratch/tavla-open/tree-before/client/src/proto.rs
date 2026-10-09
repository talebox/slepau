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

	/// The three fields that make a write **self-verifying**: when they are
	/// all here, the owner can check who wrote it without taking the
	/// socket's word for it (`client::journal::Entry::signed_by`).
	///
	/// `at` is the author's `queued_at` — part of what the signature covers,
	/// so it has to travel with it. All three are absent for a client that
	/// doesn't journal (today's browser) and for a device that has no key
	/// yet, and a door that gets none of them behaves exactly as it did
	/// before there were any: the token is still what says who you are.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub device: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub sig: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub at: Option<u64>,
}

impl SocketMessage {
	/// A queued write, on its way out. Everything the owner needs to answer
	/// it, and everything it needs to know who wrote it.
	///
	/// Not a `From` impl: this module already blanket-converts every
	/// `Serialize` into a value message, and an entry is one.
	pub fn write(entry: &crate::journal::Entry) -> Self {
		Self {
			resource: entry.resource.clone(),
			value: Some(entry.value.clone()),
			op: Some(entry.op.clone()),
			base: entry.base.clone(),
			device: entry.device.clone(),
			sig: entry.sig.clone(),
			// Only where it means something: an unsigned entry's clock is
			// nobody's business but its own journal's.
			at: entry.sig.is_some().then_some(entry.queued_at),
			..Default::default()
		}
	}

	/// The write this message carries, as the journal entry it was.
	///
	/// The round trip that makes provenance possible: an author's journal
	/// signs an [`Entry`](crate::journal::Entry), the fields ride here, and
	/// the owner rebuilds the same entry to ask it who signed it. Missing
	/// `op` means this isn't a journaled write at all.
	pub fn entry(&self) -> Option<crate::journal::Entry> {
		Some(crate::journal::Entry {
			op: self.op.clone()?,
			resource: self.resource.clone(),
			value: self.value.clone().unwrap_or_default(),
			base: self.base.clone(),
			queued_at: self.at.unwrap_or_default(),
			device: self.device.clone(),
			sig: self.sig.clone(),
		})
	}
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
/// This is the path half only — [`remint`] is the whole move, and the one
/// the callers want: every stored note's text names its own id, so a path
/// that moved alone would carry a claim the owner refuses (`docs/notes.md`
/// §Identity).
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

/// A re-mint, both halves in one breath: the resource under a freshly
/// minted id, and the value with that id written into its own `id:` line.
///
/// They have to travel together. Every stored note's text names its own id
/// and the owner refuses a claim that disagrees with the resource it is
/// written as — so a re-minted op whose value still said `id: <the id the
/// owner just refused>` would come back refused, every time, forever, while
/// sitting in the queue looking like a write that is on its way. That is
/// the whole reason this returns the pair rather than the resource.
///
/// `None` when the resource has no id in it: a resource with no id has no
/// claim to move either.
pub fn remint(resource: &str, value: &str) -> Option<(String, String)> {
	let fresh = remint_resource(resource)?;
	let id = fresh.split('/').nth(1)?.to_owned();
	Some((fresh, set_claim(value, &id)))
}

/// Writes `id: <id>` into a value's props block — the claim, replaced where
/// it stands or added at the end of the value.
///
/// The splice itself is [`notci::note::set_claim`] now: the note's text is
/// one implementation shared by the services, the mount and this crate
/// (`docs/notes.md` §"One grammar, Rust once, and nothing in JS"). It used
/// to be spelled out here because this was the one
/// crate that could not reach `common`: `common` depends on *these* wire
/// types, so a re-mint could only use its `note` by going in a circle —
/// and this crate's grain is a client that builds for Android.
///
/// What the callers need is unchanged: a create nobody has vouched for yet
/// still gets its claim moved off the id the owner just refused, title or
/// no title.
pub fn set_claim(value: &str, id: &str) -> String { notci::note::set_claim(value, id) }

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

	/// The block rules the splice has to keep, so what a re-mint re-queues is
	/// still the note it was. `notci::note` asserts the corpus
	/// (`config/note_vectors.json`) and its own door in full; these are the
	/// shapes the two callers send, pinned end to end through this path.
	#[test]
	fn a_claim_is_written_where_the_block_is() {
		let claimed = |value: &str| set_claim(value, "tikat_furim");
		// A note with a block and no claim: the line joins the block, and
		// nothing above it moves
		assert_eq!(
			claimed("# Trip\n\nferry at six\n\nparents: lusab_babad\n"),
			"# Trip\n\nferry at six\n\nparents: lusab_babad\nid: tikat_furim\n"
		);
		// A claim already there is rewritten where it stands, every byte
		// around it copied
		assert_eq!(
			claimed("# Trip\n\nferry at six\n\nid: babab_dabab\nparents: lusab_babad\n"),
			"# Trip\n\nferry at six\n\nid: tikat_furim\nparents: lusab_babad\n"
		);
		// No block at all: the blank line is what makes the line props, and
		// not the tail of somebody's prose
		assert_eq!(
			claimed("# Trip\n\nferry at six\n"),
			"# Trip\n\nferry at six\n\nid: tikat_furim\n"
		);
		// …and a body that already ends blank needs no second one
		assert_eq!(
			claimed("# Trip\n\nferry at six\n\n"),
			"# Trip\n\nferry at six\n\nid: tikat_furim\n"
		);
		// A prop-shaped line with no blank line above it is prose, and the
		// claim cannot land inside it
		assert_eq!(
			claimed("# Trip\n\nbody\ndeadline: friday\n"),
			"# Trip\n\nbody\ndeadline: friday\n\nid: tikat_furim\n"
		);
		// Nor is an `id:` line in the prose a claim
		assert_eq!(
			claimed("# Trip\n\nid: hello\n\nbody\n"),
			"# Trip\n\nid: hello\n\nbody\n\nid: tikat_furim\n"
		);
		// Nothing to write on
		assert_eq!(claimed(""), "");
	}

	/// A re-mint answers the pair, and the pair agrees: the value names the
	/// id the resource carries. (The bug this closes: a path that moved while
	/// the text didn't, which the owner refuses every time it is sent.)
	#[test]
	fn a_remint_moves_the_claim_with_the_resource() {
		let (to, value) =
			remint("chunks/babab_dabab/value", "# Trip\n\nid: babab_dabab\n").unwrap();
		let id = to.split('/').nth(1).unwrap();
		assert_eq!(to, format!("chunks/{id}/value"));
		assert_ne!(id, "babab_dabab");
		assert_eq!(value, format!("# Trip\n\nid: {id}\n"));
		// A resource with no id in it has no claim to move either
		assert_eq!(remint("chunks", "# Trip\n"), None);
	}

	#[test]
	fn wire_format_is_pinned() {
		let m = SocketMessage {
			id: Some(3),
			_type: Some(MessageType::Error),
			resource: "chunks".into(),
			value: Some("\"bad\"".into()),
			..Default::default()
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

	/// A browser's plain message — no journal fields at all — parses: `op`,
	/// `base`, `device`, `sig` and `at` are absent for a client that doesn't
	/// journal, which is a live shape, not an old one.
	#[test]
	fn a_plain_message_without_op_or_base_parses() {
		let m = from_text(r#"{"resource":"chunks","value":"1"}"#).unwrap();
		assert_eq!(m.op, None);
		assert_eq!(m.base, None);
		assert_eq!(m.device, None);
		assert_eq!(m.sig, None);
		assert_eq!(m.at, None);
	}

	#[test]
	fn a_signed_write_carries_its_own_proof() {
		use crate::{journal::Entry, secret::DeviceKey};
		let key = DeviceKey::mint();
		let mut entry = Entry {
			op: "lusab_babad".into(),
			resource: "chunks/babab_dabab/value".into(),
			value: "\"# Note\"".into(),
			base: Some("1234".into()),
			queued_at: 1_700_000_000,
			..Default::default()
		};
		entry.sign(&key);

		let m = SocketMessage::write(&entry);
		// Everything the signature covers rides with it, so the owner can
		// rebuild the entry byte for byte and ask it who wrote it
		let back = from_text(&to_text(&m)).unwrap().entry().unwrap();
		assert_eq!(back, entry);
		assert_eq!(back.signed_by(), Some(key.public()));

		// An unsigned write says nothing about its clock: same bytes as before
		// any of this existed
		entry.unsign();
		assert_eq!(
			to_text(&SocketMessage::write(&entry)),
			r##"{"resource":"chunks/babab_dabab/value","value":"\"# Note\"","op":"lusab_babad","base":"1234"}"##
		);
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
