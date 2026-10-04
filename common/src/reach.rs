//! **The reach card, on the box's side.** `client::reach` holds the type,
//! its bounds and its verify — the app must check a card with no server in
//! its tree. This module re-exports those and adds the one thing only a box
//! does: sign.
//!
//! [`CardKey`] is the same Ed25519 secret in `<home>/node.k` that proves the
//! wire ([`crate::wire::WireKey`]) and authorizes the blob plane
//! ([`crate::blob::BlobKey`]), under its own domain string. Same bytes on
//! disk, one type per domain, no shared method: a reach card signature must
//! never be spendable as a handshake or a `Node` authorization, and
//! widening one type so another could borrow its `sign` would put two
//! planes' signatures one typo apart — the arrangement those types exist to
//! prevent.
//!
//! The record is still the CA here: a card says where a box is, but it is
//! only ever spent on a key the record names and only after the record's
//! seed has failed (`docs/family.md`, "Finding a family").

use std::path::Path;

pub use client::reach::{
	ADDR_LEN_MAX, ADDRS_MAX, REACH_DOMAIN, REACH_MAX_BYTES, RELAY_LEN_MAX, ReachCard,
	ReachError, SignedReach,
};
use ed25519_dalek::{Signer, SigningKey};
use pool::{PoolError, PoolResult, seal::read_key32};

/// This node's reach-card identity — the same Ed25519 secret in
/// `<home>/node.k` that signs its heads and proves it on the wire, under its
/// own domain string. See the module docs for why it isn't a method on
/// [`crate::wire::WireKey`].
pub struct CardKey(SigningKey);

impl CardKey {
	pub fn from_bytes(secret: [u8; 32]) -> Self { Self(SigningKey::from_bytes(&secret)) }

	/// Reads `<home>/node.k` (`common::home::file`), the file it is given.
	/// Absent is an error rather than a mint, exactly as it is for the
	/// wire: a card is not the thing that should be inventing this box's
	/// identity.
	pub fn load(path: &Path) -> PoolResult<Self> {
		let bytes = read_key32(path)?.ok_or_else(|| {
			PoolError::NotFound(format!(
				"{path:?} \u{2014} no node key, so this box can't sign a reach card. It is \
				 minted at pool open."
			))
		})?;
		Ok(Self::from_bytes(bytes))
	}

	pub fn public(&self) -> [u8; 32] { self.0.verifying_key().to_bytes() }

	/// Signs a card, stamping it with this box's key first.
	///
	/// Stamped before the check and the signature, never after: a card this
	/// box signs must name this box, and a caller that built one with a
	/// zero or stale key would otherwise hand out a card nobody can verify.
	/// The bounds are checked here, before any signature exists over the
	/// card — that refusal is what makes a legal card fit a beacon
	/// ([`ReachCard::check`] repeats it at accept time, where the box
	/// hearing the card is the one that must not swallow what it can't
	/// hold).
	pub fn sign(&self, card: &ReachCard) -> PoolResult<SignedReach> {
		let mut card = card.clone();
		card.key = self.public();
		card
			.check()
			.map_err(|err| PoolError::Refused(err.to_string()))?;
		let json = card
			.to_json()
			.map_err(|err| PoolError::Format(err.to_string()))?;
		Ok(SignedReach {
			card,
			sig: self.0.sign(&SignedReach::signing_payload(&json)).to_bytes(),
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::wire::{Hello, WireKey};

	fn a_card() -> ReachCard {
		ReachCard {
			key: [0u8; 32],
			at: vec!["north.example:4000".into(), "198.51.100.7:4000".into()],
			relay: "https://relay.example".into(),
			secs: 1_700_000_000,
		}
	}

	#[test]
	fn the_card_key_stamps_the_key_that_signed_it() {
		let card_key = CardKey::from_bytes(rand::random());
		let signed = card_key.sign(&a_card()).unwrap();
		assert_eq!(signed.card.key, card_key.public());
		signed.verify(&card_key.public()).unwrap();
	}

	#[test]
	fn a_card_over_the_bound_is_refused_before_it_is_signed() {
		let card_key = CardKey::from_bytes(rand::random());
		let mut card = a_card();
		card.at = vec!["a".repeat(ADDR_LEN_MAX + 1)];
		assert!(card_key.sign(&card).is_err());
	}

	#[test]
	fn the_card_key_signs_and_a_wire_proof_does_not_verify_as_a_card() {
		let secret: [u8; 32] = rand::random();
		let card_key = CardKey::from_bytes(secret);
		let signed = card_key.sign(&a_card()).unwrap();
		signed.verify(&card_key.public()).unwrap();

		// The same key in its handshake domain: a wire proof must not be
		// spendable as a card, which is what the domain string buys.
		let wire = WireKey::from_bytes(secret);
		let proof = wire.prove(&Hello::new(wire.public(), 0));
		let impostor = SignedReach {
			card: signed.card.clone(),
			sig: proof.sig,
		};
		assert!(matches!(
			impostor.verify(&card_key.public()),
			Err(ReachError::BadSignature)
		));
	}
}
