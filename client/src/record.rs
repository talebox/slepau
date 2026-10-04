//! **The record a client can hold.** The signed placement record — the root
//! key's word about which boxes are in the family and where to dial them —
//! as the app, dacru and the headless core read it.
//!
//! The crate's walls shape this: `client` depends on neither `common` nor
//! `pool` (`pool::tests::the_pool_never_reaches_the_app`), so
//! `common::federation::{Doc, SignedDoc}` cannot be imported here. The
//! answer is a **projection, not a second record**: [`Record`] reads only
//! what a client dials with — the boxes, their keys and roads, the root, the
//! format — and the test in `common` (`federation::tests`) builds a real
//! `Doc`, signs it, and asserts this projection agrees on every dialed
//! field. That test is what keeps a projection from becoming a second
//! spelling.
//!
//! The envelope is the JSON `fed/doc.json` and every box's `GET /f/<root>`
//! carry: `{doc, root, sig}` — the exact TOML body, the root public key in
//! bare hex, and the Ed25519 signature over `talebox-doc-v1 ‖ len ‖ doc`.
//! [`SignedRecord::verify`] believes none of it until it checks the
//! envelope's key against the one the caller asked about, the signature
//! under that key, the body's own root, and the body's format.
//!
//! [`family_name`] is the family's spoken name: two quints, display-only,
//! over bytes `docs/family_directory.md` ratified. One producer — the
//! directory prints what it returns and never re-derives it.

use std::collections::BTreeMap;

use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use proquint::Quintable;
use serde::{Deserialize, Serialize};

/// What the root key signs, prefixed to the TOML bytes so these bytes can
/// never verify as a head, a release, a wire proof or a reach card — the
/// same domain `common::federation::DOC_DOMAIN` spells. `common`'s
/// projection test pins the two spellings together.
const RECORD_DOMAIN: &[u8] = b"talebox-doc-v1";

/// The body format this reader understands. A body from the future is
/// refused by name, never guessed at; it has to equal
/// `common::federation::DOC_FORMAT`, which the projection test in `common`
/// asserts.
pub const RECORD_FORMAT: u32 = 1;

/// The bytes a family's spoken name hashes — ratified by
/// `docs/family_directory.md`, never re-spelled.
const FAMILY_NAME_DOMAIN: &[u8] = b"talebox-family-name-v1";

/// The record as it travels: the exact TOML body, the root key that vouches
/// for it, and the signature over the domain and the text. Byte-identical
/// to `common::federation::SignedDoc`'s JSON, which is what `fed/doc.json`
/// and every box's `GET /f/<root>` serve.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SignedRecord {
	/// The TOML body, byte for byte — what the root signed is what the
	/// client verifies, comments and ordering included.
	pub doc: String,
	#[serde(with = "hex::serde")]
	pub root: [u8; 32],
	#[serde(with = "hex::serde")]
	pub sig: [u8; 64],
}

/// The dialed half of the record, as [`SignedRecord::verify`] hands it back.
///
/// A **view**, never a record: it is parsed from a signed body and must
/// never be written back out or signed — the body it came from is the only
/// record, and `verify` is the only door, so a projection of unverified
/// bytes can never become a decision.
#[derive(Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Record {
	/// The body's format. The projection reads it as written; `verify`
	/// refuses one from the future.
	pub format: u32,
	/// The fence. Monotone: a lower one is refused before this view exists.
	pub epoch: u64,
	/// The root public key, in the body as well as on the envelope, so a
	/// record that travels as a file says which family it is.
	#[serde(with = "ed25519_hex")]
	pub root: [u8; 32],
	/// Box name (a proquint) → what that box is.
	pub boxes: BTreeMap<String, BoxView>,
}

/// One box, as a dialer needs it: the key that proves it on the wire, the
/// roads to try in order, and the three flags that decide whether it is
/// dialed at all.
#[derive(Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct BoxView {
	/// The Ed25519 key the record names and the handshake proves.
	#[serde(with = "ed25519_hex")]
	pub key: [u8; 32],
	/// Where to dial it. Tried in order; a household behind NAT lists its
	/// lasna address, exactly like a client.
	pub at: Vec<String>,
	/// Holds the family root key `root.k`.
	pub root: bool,
	/// Ciphertext only: never dialed for a browser's plaintext.
	pub blind: bool,
	/// Drives away; a mobile box is skipped by the dial plan.
	pub mobile: bool,
}

impl SignedRecord {
	/// `talebox-doc-v1 ‖ len(text) ‖ text`. The length is there so no two
	/// different texts can ever produce the same bytes by concatenation —
	/// the framing `common::federation::SignedDoc::signing_payload` uses,
	/// pinned equal by `common`'s projection test. Private: [`Self::digest`]
	/// is the client's only use, and the client never signs.
	fn signing_payload(text: &str) -> Vec<u8> {
		let mut out = Vec::with_capacity(RECORD_DOMAIN.len() + 4 + text.len());
		out.extend_from_slice(RECORD_DOMAIN);
		out.extend_from_slice(&(text.len() as u32).to_le_bytes());
		out.extend_from_slice(text.as_bytes());
		out
	}

	/// The whole acceptance rule, in order: the envelope's root is the key
	/// the caller asked about, the signature verifies under that key, the
	/// body parses, its own root names the same key (a body with no root is
	/// pre-`family.md` — refused, never migrated), and its format is not
	/// from the future.
	///
	/// `root` is the key the caller already had a reason to believe — typed,
	/// scanned, cached or embedded. A record is only ever as good as that
	/// key; believing the envelope's own root is how a stranger's record
	/// becomes your family.
	pub fn verify(&self, root: &[u8; 32]) -> Result<Record, RecordError> {
		if self.root != *root {
			return Err(RecordError::WrongRoot);
		}
		let key = VerifyingKey::from_bytes(root).map_err(|_| RecordError::BadRoot)?;
		key
			.verify(
				&Self::signing_payload(&self.doc),
				&Signature::from_bytes(&self.sig),
			)
			.map_err(|_| RecordError::BadSignature)?;
		let record = Record::from_toml(&self.doc)?;
		if record.root == [0u8; 32] {
			return Err(RecordError::NoRoot);
		}
		if record.root != *root {
			return Err(RecordError::BodyRoot);
		}
		if record.format > RECORD_FORMAT {
			return Err(RecordError::FromTheFuture {
				found: record.format,
			});
		}
		Ok(record)
	}

	/// A fingerprint of the signed body — blake3 over the signing payload, so
	/// the same text is the same digest everywhere. What `family.json` caches
	/// beside the record, and the same 32 bytes
	/// `common::federation::SignedDoc::digest` returns — the projection test
	/// compares them.
	pub fn digest(&self) -> [u8; 32] {
		blake3::hash(&Self::signing_payload(&self.doc)).into()
	}

	/// The epoch of *these bytes*, without a parse — see [`body_epoch`].
	pub fn epoch(&self) -> Result<u64, RecordError> { body_epoch(&self.doc) }
}

/// The epoch of a signed TOML body's bytes, without a parse — the fence
/// compares epochs on every candidate, and a TOML parse per comparison is a
/// lot of work to read one integer. A body whose epoch can't be found is
/// refused, never treated as epoch 0 and quietly accepted.
///
/// Free rather than a [`SignedRecord`] method because [`crate::pocket`]
/// reads a carried doc out of JSON it must not trust and has no envelope to
/// build — it walks these same lines, never a second way.
pub(crate) fn body_epoch(text: &str) -> Result<u64, RecordError> {
	text
		.lines()
		.filter_map(|line| line.split_once('='))
		.find(|(key, _)| key.trim() == "epoch")
		.and_then(|(_, value)| value.trim().parse().ok())
		.ok_or(RecordError::NoEpoch)
}

impl Record {
	/// Parses the signed body into the projection. Private on purpose:
	/// [`SignedRecord::verify`] is the one door, so unverified bytes can
	/// never become a decision.
	fn from_toml(text: &str) -> Result<Self, RecordError> {
		toml::from_str(text).map_err(RecordError::Body)
	}
}

/// The family's spoken name: **two quints**, a 32-bit fingerprint of the
/// root key, for display and the directory's listing.
///
/// The bytes are ratified by `docs/family_directory.md`:
/// `blake3("talebox-family-name-v1" ‖ root)[..4]`, read big-endian into a
/// `u32` — the way `Doc::node_name` reads a box key — and rendered as two
/// quints, `losab_badub`. It collides by design: the key is the full hex
/// root, and this is only ever a name on a screen. One producer, consumed
/// by display and the directory; nothing re-derives it.
pub fn family_name(root: &[u8; 32]) -> String {
	let mut hasher = blake3::Hasher::new();
	hasher.update(FAMILY_NAME_DOMAIN);
	hasher.update(root);
	let hash = hasher.finalize();
	let mut head = [0u8; 4];
	head.copy_from_slice(&hash.as_bytes()[..4]);
	u32::from_be_bytes(head).to_quint()
}

/// Why a record was refused. Kinds, because the caller decides whether a bad
/// record is a log line or a refusal on screen; the `Display` is what a
/// person reads.
#[derive(Debug)]
pub enum RecordError {
	/// The envelope names a family other than the one asked about.
	WrongRoot,
	/// The body names a root other than the one that signed it.
	BodyRoot,
	/// The body carries no root at all — pre-`family.md`.
	NoRoot,
	/// The asked key isn't a valid Ed25519 key.
	BadRoot,
	/// The signature doesn't verify under the asked key.
	BadSignature,
	/// The body didn't read as TOML.
	Body(toml::de::Error),
	/// The body's format is newer than this reader.
	FromTheFuture { found: u32 },
	/// The body carries no top-level `epoch`.
	NoEpoch,
}

impl std::fmt::Display for RecordError {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		match self {
			Self::WrongRoot => write!(
				f,
				"This record is signed by another family's root, not the key you asked \
				 about."
			),
			Self::BodyRoot => write!(
				f,
				"This record's body names a root that isn't the key that signed it."
			),
			Self::NoRoot => write!(
				f,
				"This record names no root key, so it's older than this app can read. \
				 Ask a box for a fresh record."
			),
			Self::BadRoot => write!(f, "That root key isn't a valid Ed25519 key."),
			Self::BadSignature => write!(
				f,
				"This record's signature doesn't verify under the key you asked about."
			),
			Self::Body(err) => write!(f, "This record's body didn't read: {err}"),
			Self::FromTheFuture { found } => write!(
				f,
				"This record is format {found}; this app reads up to {RECORD_FORMAT}. It \
				 was made by a newer Talebox."
			),
			Self::NoEpoch => write!(
				f,
				"This record carries no epoch, so it can't be compared with what we hold."
			),
		}
	}
}

/// A key in the body: `"ed25519:"` and 64 hex digits, the spelling the spec
/// writes (the envelope's `root` is bare hex). `common::federation` has its
/// own copy of these fifteen lines because the two crates can't share them;
/// `common`'s projection test is what keeps the spellings one.
mod ed25519_hex {
	use serde::{Deserialize, Deserializer, de};

	pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 32], D::Error> {
		let text = String::deserialize(d)?;
		let hex = text
			.strip_prefix("ed25519:")
			.ok_or_else(|| de::Error::custom("a key is 'ed25519:' and 64 hex digits"))?;
		let bytes = hex::decode(hex).map_err(de::Error::custom)?;
		bytes
			.try_into()
			.map_err(|_| de::Error::custom("a key is 32 bytes of hex"))
	}
}

#[cfg(test)]
mod tests;
