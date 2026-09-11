//! **The reach card.** A box's own word about where it is right now.
//!
//! Membership and policy are the record's word: the root signs them and
//! they change rarely. *Where a box is right now* changes whenever it
//! likes, so it must cost no epoch and no root signature — each box
//! self-signs a small card (key, addresses, relay, timestamp) under
//! [`REACH_DOMAIN`]. Beacons carry one; peers cache it under the full
//! 32-byte key; a dialer tries the record's `at` first and reaches for the
//! card only when every seed has failed. That is what makes an ISP change
//! free (`docs/family.md`, "Finding a family").
//!
//! A card is **addresses to dial, never URLs to fetch**: it says where a
//! box is, not that it is in the family — the record in force still decides
//! that, and the cache keys by the box's full key, never by its two-byte
//! name (names collide across families by construction).
//!
//! The type lives here because the app must verify a card with no server in
//! its tree; the signing half is a box's own node key under its own domain,
//! in `common::reach::CardKey`. The client never signs one.
//!
//! ## The payload
//!
//! A card signs `talebox-reach-v1 ‖ len(json) ‖ json` — the same
//! domain-and-length framing `SignedDoc` uses — so these bytes can never
//! verify as a doc, a head or a wire proof, and no two different cards can
//! produce the same bytes by concatenation.
//!
//! ## The bounds
//!
//! [`ReachCard::check`] refuses more than [`ADDRS_MAX`] addresses, an
//! address over [`ADDR_LEN_MAX`] bytes, a relay over [`RELAY_LEN_MAX`]
//! bytes, or a serialized card over [`REACH_MAX_BYTES`]. The 200s are the
//! join path's own address bound (`auth/src/db/node.rs`); a card carries at
//! most two because it rides every beacon, while the record is the seed.
//! The wire is a 4 KiB control plane and a legal card must fit a beacon
//! beside the doc digest and the heads — the refusal here, at sign and
//! accept time, is what makes that true, exactly as `SignedDoc`'s
//! `fits_the_wire` does for records.
//!
//! ## The key it names
//!
//! [`SignedReach::verify`] takes the key of the box the card is claimed to
//! come from and refuses unless the card's own `key` equals it. A card is a
//! box's word about itself; one that names another key is not that box's
//! word, however well it verifies under its own. On the wire the expected
//! key is the one the handshake proved; in the client's cache it is the
//! cache key itself.

use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

/// What a reach card actually covers, prefixed to every card so these bytes
/// can never verify as a doc, a head or a wire proof.
pub const REACH_DOMAIN: &[u8] = b"talebox-reach-v1";

/// At most two addresses on a card. The record allows four
/// (`auth/src/db/node.rs`'s `ADDRS_MAX`), but a card rides every beacon, so
/// it says less — the record stays the seed.
pub const ADDRS_MAX: usize = 2;

/// At most 200 bytes per address — the join path's bound, reached for again
/// here so a card can never say more than an invite may.
pub const ADDR_LEN_MAX: usize = 200;

/// At most 200 bytes of relay base (`LASNA_RELAY_URL`), the box's public
/// door when it has no road of its own.
pub const RELAY_LEN_MAX: usize = 200;

/// The serialized card's ceiling, in bytes. A beacon is 4 KiB and holds a
/// doc digest, heads and more; a card that fits inside 1 KiB always leaves
/// the beacon room, which is why [`ReachCard::check`] refuses at sign time
/// rather than letting `Wire::encode` discover it at the socket.
pub const REACH_MAX_BYTES: usize = 1024;

/// A box's own word about where it is right now.
///
/// `key` is the box's node key — the key the record names and the handshake
/// proves. `at` are addresses to dial (never URLs to fetch), `relay` is the
/// box's public relay base when it has no road of its own, and `secs` is
/// the card's timestamp in unix seconds. Nothing expires a card; the
/// consult rule (only when every seed fails, only for a key the record
/// names) is what bounds it (`docs/family_directory.md`, "Open questions").
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ReachCard {
	/// The Ed25519 key of the box this card is about, hex in JSON.
	#[serde(with = "hex::serde")]
	pub key: [u8; 32],
	pub at: Vec<String>,
	pub relay: String,
	pub secs: u64,
}

/// A [`ReachCard`] and the box's signature over it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SignedReach {
	pub card: ReachCard,
	#[serde(with = "hex::serde")]
	pub sig: [u8; 64],
}

impl ReachCard {
	/// The canonical JSON a card's signature covers — one producer, so
	/// signing and verifying read the same bytes.
	pub fn to_json(&self) -> Result<String, ReachError> {
		serde_json::to_string(self).map_err(ReachError::Json)
	}

	/// The bounds, in one place: checked before a signature is made
	/// (`common::reach::CardKey::sign`) and again before a card is believed
	/// ([`SignedReach::verify`]). See the module docs for why they exist.
	pub fn check(&self) -> Result<(), ReachError> {
		if self.at.len() > ADDRS_MAX {
			return Err(ReachError::TooManyAddresses(self.at.len()));
		}
		if let Some(addr) = self.at.iter().find(|a| a.len() > ADDR_LEN_MAX) {
			return Err(ReachError::AddressTooLong(addr.len()));
		}
		if self.relay.len() > RELAY_LEN_MAX {
			return Err(ReachError::RelayTooLong(self.relay.len()));
		}
		let len = self.to_json()?.len();
		if len > REACH_MAX_BYTES {
			return Err(ReachError::CardTooBig(len));
		}
		Ok(())
	}
}

impl SignedReach {
	/// `talebox-reach-v1 ‖ len(card_json) ‖ card_json`. The length is in
	/// there so no two different cards can produce the same bytes by
	/// concatenation — the framing `SignedDoc::signing_payload` uses.
	pub fn signing_payload(card_json: &str) -> Vec<u8> {
		let mut out = Vec::with_capacity(REACH_DOMAIN.len() + 4 + card_json.len());
		out.extend_from_slice(REACH_DOMAIN);
		out.extend_from_slice(&(card_json.len() as u32).to_le_bytes());
		out.extend_from_slice(card_json.as_bytes());
		out
	}

	/// The whole acceptance rule: the bounds, then the key the card names,
	/// then the signature.
	///
	/// `key` is the box the card is claimed to come from — the key a
	/// handshake proved, or the record's entry. A card whose own `key` isn't
	/// this one is refused even when it verifies under itself, because a
	/// card is a box's word about itself and this would not be that box's
	/// word (module docs, "The key it names").
	pub fn verify(&self, key: &[u8; 32]) -> Result<(), ReachError> {
		self.card.check()?;
		if self.card.key != *key {
			return Err(ReachError::WrongKey);
		}
		let json = self.card.to_json()?;
		let verifying =
			VerifyingKey::from_bytes(key).map_err(|_| ReachError::BadSignature)?;
		verifying
			.verify(
				&Self::signing_payload(&json),
				&Signature::from_bytes(&self.sig),
			)
			.map_err(|_| ReachError::BadSignature)
	}
}

/// Why a reach card was refused. Kinds, because the caller decides whether
/// a bad card is a log line or a refusal on the wire; the `Display` is what
/// a person reads.
#[derive(Debug)]
pub enum ReachError {
	/// More than [`ADDRS_MAX`] addresses.
	TooManyAddresses(usize),
	/// An address over [`ADDR_LEN_MAX`] bytes.
	AddressTooLong(usize),
	/// A relay over [`RELAY_LEN_MAX`] bytes.
	RelayTooLong(usize),
	/// A card whose serialized JSON is over [`REACH_MAX_BYTES`] — what
	/// would not fit a beacon.
	CardTooBig(usize),
	/// The card didn't read or write as JSON.
	Json(serde_json::Error),
	/// The card names a box other than the one it was verified for.
	WrongKey,
	/// The signature doesn't verify under the key the card names.
	BadSignature,
}

impl std::fmt::Display for ReachError {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		match self {
			Self::TooManyAddresses(n) => write!(
				f,
				"A reach card carries at most {ADDRS_MAX} addresses; this one has {n}."
			),
			Self::AddressTooLong(n) => write!(
				f,
				"A reach card's address is at most {ADDR_LEN_MAX} bytes; this one is {n}."
			),
			Self::RelayTooLong(n) => write!(
				f,
				"A reach card's relay is at most {RELAY_LEN_MAX} bytes; this one is {n}."
			),
			Self::CardTooBig(n) => write!(
				f,
				"A reach card is at most {REACH_MAX_BYTES} bytes serialized; this one is \
				 {n}. It rides a 4 KiB beacon, and this is what keeps every legal card \
				 inside one."
			),
			Self::Json(err) => write!(f, "A reach card didn't read as JSON: {err}"),
			Self::WrongKey => write!(
				f,
				"A reach card carries a key that isn't the box it was checked against."
			),
			Self::BadSignature => write!(
				f,
				"The reach card's signature doesn't verify under the key it names."
			),
		}
	}
}

#[cfg(test)]
mod tests {
	use ed25519_dalek::{Signer, SigningKey};

	use super::*;

	fn a_pen() -> SigningKey { SigningKey::from_bytes(&rand::random()) }

	fn a_card() -> ReachCard {
		ReachCard {
			key: [0u8; 32],
			at: vec!["north.example:4000".into(), "198.51.100.7:4000".into()],
			relay: "https://relay.example".into(),
			secs: 1_700_000_000,
		}
	}

	/// A card as `common::reach::CardKey::sign` would make it. The client
	/// never signs one; this is the test's own pen.
	fn sign(mut card: ReachCard, pen: &SigningKey) -> SignedReach {
		card.key = pen.verifying_key().to_bytes();
		let json = card.to_json().unwrap();
		SignedReach {
			card,
			sig: pen.sign(&SignedReach::signing_payload(&json)).to_bytes(),
		}
	}

	/// A card whose serialized JSON is exactly `len` bytes. Two
	/// maximum-length addresses of quotes (each quote escaping to two
	/// bytes) and a relay of plain bytes land the total exactly on the
	/// number with every field still inside its own bound — so the refusal
	/// at `len + 1` is the size bound and nothing else.
	fn card_of_json_len(len: usize) -> ReachCard {
		let mut card = ReachCard {
			key: [7u8; 32],
			at: vec!["\"".repeat(ADDR_LEN_MAX), "\"".repeat(ADDR_LEN_MAX)],
			relay: String::new(),
			secs: 0,
		};
		let base = card.to_json().unwrap().len();
		assert!(
			len >= base,
			"the two max addresses alone serialize to {base}"
		);
		card.relay = "x".repeat(len - base);
		assert!(card.relay.len() <= RELAY_LEN_MAX);
		assert_eq!(card.to_json().unwrap().len(), len);
		card
	}

	#[test]
	fn a_signed_card_round_trips_verify() {
		let pen = a_pen();
		let signed = sign(a_card(), &pen);
		signed.verify(&pen.verifying_key().to_bytes()).unwrap();
	}

	#[test]
	fn a_card_verifies_only_under_the_key_that_signed_it() {
		let pen = a_pen();
		let signed = sign(a_card(), &pen);
		let other = a_pen();
		assert!(signed.verify(&pen.verifying_key().to_bytes()).is_ok());
		assert!(matches!(
			signed.verify(&other.verifying_key().to_bytes()),
			Err(ReachError::WrongKey)
		));
	}

	#[test]
	fn a_tampered_address_does_not_verify() {
		let pen = a_pen();
		let mut signed = sign(a_card(), &pen);
		signed.card.at[0] = "evil.example:80".into();
		assert!(matches!(
			signed.verify(&pen.verifying_key().to_bytes()),
			Err(ReachError::BadSignature)
		));
	}

	#[test]
	fn a_card_at_the_size_bound_verifies_and_one_over_it_is_refused() {
		let pen = a_pen();
		let at_the_bound = sign(card_of_json_len(REACH_MAX_BYTES), &pen);
		at_the_bound
			.verify(&pen.verifying_key().to_bytes())
			.unwrap();
		assert_eq!(at_the_bound.card.to_json().unwrap().len(), REACH_MAX_BYTES);

		let over = sign(card_of_json_len(REACH_MAX_BYTES + 1), &pen);
		match over.verify(&pen.verifying_key().to_bytes()) {
			Err(ReachError::CardTooBig(n)) => assert_eq!(n, REACH_MAX_BYTES + 1),
			other => panic!("a card over the bound should be refused: {other:?}"),
		}
	}

	#[test]
	fn a_third_address_or_an_overlong_one_is_refused() {
		let mut card = a_card();
		card.at.push("third.example:4000".into());
		assert!(matches!(card.check(), Err(ReachError::TooManyAddresses(3))));

		let mut card = a_card();
		card.at = vec!["a".repeat(ADDR_LEN_MAX + 1)];
		assert!(matches!(
			card.check(),
			Err(ReachError::AddressTooLong(n)) if n == ADDR_LEN_MAX + 1
		));
	}

	#[test]
	fn an_overlong_relay_is_refused() {
		let mut card = a_card();
		card.relay = "r".repeat(RELAY_LEN_MAX + 1);
		assert!(matches!(
			card.check(),
			Err(ReachError::RelayTooLong(n)) if n == RELAY_LEN_MAX + 1
		));
	}

	#[test]
	fn a_signature_over_another_domains_bytes_is_not_a_card() {
		let pen = a_pen();
		let card = a_card();
		let json = card.to_json().unwrap();
		// The doc's framing, byte for byte — same length prefix, another
		// domain string. The domain is the only difference, and that is the
		// whole test.
		let mut payload = b"talebox-doc-v1".to_vec();
		payload.extend_from_slice(&(json.len() as u32).to_le_bytes());
		payload.extend_from_slice(json.as_bytes());
		let signed = SignedReach {
			card: ReachCard {
				key: pen.verifying_key().to_bytes(),
				..card
			},
			sig: pen.sign(&payload).to_bytes(),
		};
		assert!(matches!(
			signed.verify(&pen.verifying_key().to_bytes()),
			Err(ReachError::BadSignature)
		));
	}
}
