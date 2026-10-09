//! **Addressed envelopes, and the mint-requests they answer** (D7).
//!
//! Bearer secrets were the one data class with no hop-safety property: a
//! token in a pocket is a token the pocket can spend. A value sealed to a
//! device's public key *gives* it one — carriers hold ciphertext they
//! cannot open — so the last class joins the mesh and rides pockets like
//! any fact (`docs/talebox_implementation.md`, "The transport rule").
//!
//! Two types, one flow:
//!
//! - [`MintRequest`] — "mint me a fresh session", signed by the device
//!   that asks, carrying a **freshness window**: a request that arrives
//!   nine days later must expire, not apply.
//! - [`Envelope`] — the answer, sealed to that device's key. First
//!   customer: asynchronous token refresh, which is what closes the
//!   cabin's token cliff — sessions renew because somebody bought
//!   groceries.
//!
//! ## One key on disk, two curves in memory
//!
//! The device's Ed25519 identity key ([`crate::secret::DeviceKey`], D1)
//! doubles as the sealing target: an Ed25519 point maps onto X25519
//! (`to_montgomery`), so sealing needs no second key, no second
//! enrolment, and no second registry — auth's device table (D1) already
//! names every addressable recipient. The custody line holds: this key
//! still opens *family* data never; what it can now unseal is only what
//! was addressed to it.
//!
//! ## The construction
//!
//! Sealed-box shape: an ephemeral Ed25519 key per envelope, X25519
//! agreement against the recipient, `blake3::derive_key` over the shared
//! secret and both public keys, XChaCha20-Poly1305 over the payload with
//! the envelope's name and expiry as associated data — so a ciphertext
//! lifted onto another envelope's fields opens for nobody.

use base64::prelude::{BASE64_STANDARD, Engine};
use chacha20poly1305::{
	KeyInit, XChaCha20Poly1305, XNonce,
	aead::{Aead, Payload},
};
use curve25519_dalek::MontgomeryPoint;
use ed25519_dalek::{SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::secret::{self, DeviceKey};

/// What a mint-request signature covers — domain-prefixed like every other
/// signature in the tree, so these bytes can never verify as an entry, a
/// head, or a doc.
pub const REQUEST_DOMAIN: &[u8] = b"talebox-mint-v1";

/// The KDF context an envelope's key is derived under.
pub const ENVELOPE_DOMAIN: &str = "talebox-envelope-v1";

/// The longest freshness window a request may ask for, in seconds. A
/// request is a credential-shaped fact; two weeks is the longest anyone's
/// Saturday-in-town cadence needs, and anything longer is a standing
/// order, which this is not.
pub const WINDOW_MAX_SECS: u64 = 14 * 24 * 3600;

/// **"Mint me a fresh session."** A journalable fact: signed, idempotent
/// by id, expiring by its own window.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct MintRequest {
	/// Client-minted, proquint — the envelope that answers this carries the
	/// same id, which is what makes a re-carried request a no-op.
	pub id: String,
	/// Who the session is for. The minter checks this against auth's device
	/// registry, never against the pocket that carried it.
	pub user: String,
	/// The device asking — the signature's key *and* the envelope's address.
	pub device: String,
	/// The door the session is for, e.g. `talebox.example.com` — what auth
	/// resolves to a site, exactly as a login's `Host` header does.
	pub host: String,
	/// The freshness window: mint only while `from_secs ≤ now ≤ until_secs`.
	pub from_secs: u64,
	pub until_secs: u64,
	/// Over [`MintRequest::signing_payload`], by `device`, hex.
	pub sig: String,
}

impl MintRequest {
	/// A signed request for `user`'s session at `host`, fresh for
	/// `window_secs` from now (capped at [`WINDOW_MAX_SECS`]).
	pub fn new(
		user: &str,
		host: &str,
		key: &DeviceKey,
		now: u64,
		window_secs: u64,
	) -> Self {
		let mut request = Self {
			id: crate::proto::mint_op(),
			user: user.into(),
			device: key.public().into(),
			host: host.into(),
			from_secs: now,
			until_secs: now + window_secs.min(WINDOW_MAX_SECS),
			sig: String::new(),
		};
		request.sig = key.sign(&request.signing_payload());
		request
	}

	/// `talebox-mint-v1 ‖ id ‖ user ‖ device ‖ host ‖ from ‖ until`, each
	/// string length-prefixed. The device is in the payload for the same
	/// reason it is in an entry's: a signature must not lift onto another
	/// name.
	pub fn signing_payload(&self) -> Vec<u8> {
		let mut out = Vec::with_capacity(REQUEST_DOMAIN.len() + 128);
		out.extend_from_slice(REQUEST_DOMAIN);
		for v in [&self.id, &self.user, &self.device, &self.host] {
			out.extend_from_slice(&(v.len() as u32).to_le_bytes());
			out.extend_from_slice(v.as_bytes());
		}
		out.extend_from_slice(&self.from_secs.to_le_bytes());
		out.extend_from_slice(&self.until_secs.to_le_bytes());
		out
	}

	/// Does this request prove itself? Same contract as
	/// [`crate::journal::Entry::signed_by`]: malformed and unverifying are
	/// one `false`, never a third answer. Whose device it is stays auth's
	/// question.
	pub fn verified(&self) -> bool {
		secret::verify(&self.device, &self.signing_payload(), &self.sig)
			&& self.until_secs > self.from_secs
			&& self.until_secs - self.from_secs <= WINDOW_MAX_SECS
	}

	/// Inside the window right now? The minter's freshness check — a
	/// password change journaled at the cabin and arriving nine days later
	/// must expire, not apply.
	pub fn fresh_at(&self, now: u64) -> bool {
		(self.from_secs..=self.until_secs).contains(&now)
	}
}

/// **A value sealed to one device.** Every pocket may carry it; exactly
/// one key can open it; the id ties it to the request it answers, so a
/// receipt for it clears both.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Envelope {
	/// The [`MintRequest::id`] this answers.
	pub id: String,
	/// The recipient device's public key, hex — the address.
	pub to: String,
	/// What the plaintext is, e.g. `token`. In the associated data, so it
	/// cannot be re-labelled in transit.
	pub kind: String,
	/// The ephemeral public key (Ed25519, hex) this envelope was sealed
	/// under.
	pub eph: String,
	/// XChaCha20-Poly1305 nonce, hex.
	pub nonce: String,
	/// The ciphertext, base64.
	pub ct: String,
	/// When carriers may drop this unopened — the request's window end, so
	/// expiry needs no second clock.
	pub until_secs: u64,
}

impl Envelope {
	/// Seals `plain` to the device whose public key is `to` (hex).
	///
	/// `None` if `to` isn't a usable key — a minter answering a request
	/// whose device key doesn't parse has nothing to address.
	pub fn seal(
		id: &str,
		to: &str,
		kind: &str,
		plain: &[u8],
		until_secs: u64,
	) -> Option<Self> {
		let recipient = verifying_key(to)?;
		let eph = SigningKey::from_bytes(&rand::random());
		let eph_pub = hex::encode(eph.verifying_key().to_bytes());
		let shared = recipient.to_montgomery().mul_clamped(eph.to_scalar_bytes());
		let nonce: [u8; 24] = rand::random();
		let mut sealed = Self {
			id: id.into(),
			to: to.into(),
			kind: kind.into(),
			eph: eph_pub,
			nonce: hex::encode(nonce),
			ct: String::new(),
			until_secs,
		};
		let ct = XChaCha20Poly1305::new(&sealed.key(&shared))
			.encrypt(&XNonce::from(nonce), Payload {
				msg: plain,
				aad: &sealed.aad(),
			})
			.ok()?;
		sealed.ct = BASE64_STANDARD.encode(ct);
		Some(sealed)
	}

	/// Opens this envelope as `key`'s device. `None` for the wrong device,
	/// a tampered field, or bytes that were never a valid envelope — one
	/// answer, like every verifier here.
	pub fn unseal(&self, key: &DeviceKey) -> Option<Vec<u8>> {
		if key.public() != self.to {
			return None;
		}
		let eph = verifying_key(&self.eph)?;
		let shared = key.agree(&eph.to_montgomery());
		let nonce: [u8; 24] = hex::decode(&self.nonce).ok()?.try_into().ok()?;
		let ct = BASE64_STANDARD.decode(&self.ct).ok()?;
		XChaCha20Poly1305::new(&self.key(&shared))
			.decrypt(&XNonce::from(nonce), Payload {
				msg: &ct,
				aad: &self.aad(),
			})
			.ok()
	}

	/// May a carrier drop this unopened?
	pub fn expired(&self, now: u64) -> bool { now > self.until_secs }

	/// The one key both ends derive: shared secret and both public keys
	/// through blake3, under [`ENVELOPE_DOMAIN`] — so no other protocol's
	/// agreement over the same curve can ever produce these bytes.
	fn key(&self, shared: &MontgomeryPoint) -> chacha20poly1305::Key {
		let mut material = Vec::with_capacity(32 + 128);
		material.extend_from_slice(shared.as_bytes());
		material.extend_from_slice(self.eph.as_bytes());
		material.extend_from_slice(self.to.as_bytes());
		blake3::derive_key(ENVELOPE_DOMAIN, &material).into()
	}

	/// What the AEAD binds besides the plaintext: the envelope's name, its
	/// label and its expiry. Length-prefixed like every payload here.
	fn aad(&self) -> Vec<u8> {
		let mut out = Vec::with_capacity(64);
		for v in [&self.id, &self.kind] {
			out.extend_from_slice(&(v.len() as u32).to_le_bytes());
			out.extend_from_slice(v.as_bytes());
		}
		out.extend_from_slice(&self.until_secs.to_le_bytes());
		out
	}
}

fn verifying_key(public: &str) -> Option<VerifyingKey> {
	let bytes: [u8; 32] = hex::decode(public).ok()?.try_into().ok()?;
	VerifyingKey::from_bytes(&bytes).ok()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn an_envelope_opens_only_for_its_address() {
		let anna = DeviceKey::mint();
		let john = DeviceKey::mint();
		let sealed =
			Envelope::seal("kajad", anna.public(), "token", b"v4.public.fresh", 100).unwrap();
		assert_eq!(
			sealed.unseal(&anna).as_deref(),
			Some(&b"v4.public.fresh"[..])
		);
		// The carrier: holds it, cannot spend it.
		assert_eq!(sealed.unseal(&john), None);
	}

	#[test]
	fn a_lifted_or_relabelled_ciphertext_opens_for_nobody() {
		let anna = DeviceKey::mint();
		let sealed = Envelope::seal("kajad", anna.public(), "token", b"secret", 100).unwrap();
		for mangle in [
			|e: &mut Envelope| e.id = "other".into(),
			|e: &mut Envelope| e.kind = "invite".into(),
			|e: &mut Envelope| e.until_secs = 999,
			|e: &mut Envelope| e.nonce = hex::encode([0u8; 24]),
		] {
			let mut bent = sealed.clone();
			mangle(&mut bent);
			assert_eq!(bent.unseal(&anna), None);
		}
		// Re-addressing: the `to` is in the KDF, so even the "new" recipient
		// gets nothing.
		let john = DeviceKey::mint();
		let mut bent = sealed.clone();
		bent.to = john.public().into();
		assert_eq!(bent.unseal(&john), None);
	}

	#[test]
	fn expiry_is_the_envelopes_own_field() {
		let sealed =
			Envelope::seal("kajad", DeviceKey::mint().public(), "token", b"x", 100).unwrap();
		assert!(!sealed.expired(100));
		assert!(sealed.expired(101));
	}

	#[test]
	fn a_request_proves_itself_and_expires_by_its_window() {
		let key = DeviceKey::mint();
		let request = MintRequest::new("anna", "tale.box", &key, 1_000, 3_600);
		assert!(request.verified());
		assert!(request.fresh_at(1_000));
		assert!(request.fresh_at(4_600));
		// Nine days later: expire, not apply.
		assert!(!request.fresh_at(4_601));
		assert!(!request.fresh_at(999));
	}

	#[test]
	fn a_bent_request_verifies_as_nothing() {
		let key = DeviceKey::mint();
		let good = MintRequest::new("anna", "tale.box", &key, 1_000, 3_600);
		for mangle in [
			|r: &mut MintRequest| r.user = "john".into(),
			|r: &mut MintRequest| r.host = "evil.example".into(),
			|r: &mut MintRequest| r.until_secs += 1,
			|r: &mut MintRequest| r.device = DeviceKey::mint().public().into(),
			|r: &mut MintRequest| r.sig = String::new(),
		] {
			let mut bent = good.clone();
			mangle(&mut bent);
			assert!(!bent.verified());
		}
		// A window wider than the cap is refused even correctly signed: the
		// signer's own build enforced the cap, so this one's didn't.
		let mut wide = good.clone();
		wide.until_secs = wide.from_secs + WINDOW_MAX_SECS + 1;
		wide.sig = key.sign(&wide.signing_payload());
		assert!(!wide.verified());
	}

	#[test]
	fn the_window_cap_is_applied_at_mint() {
		let key = DeviceKey::mint();
		let request = MintRequest::new("anna", "tale.box", &key, 1_000, u64::MAX);
		assert_eq!(request.until_secs, 1_000 + WINDOW_MAX_SECS);
		assert!(request.verified());
	}
}
