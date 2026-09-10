//! The seal pipeline: `zstd → XChaCha20-Poly1305`, addressed by ciphertext.

use std::{fmt, fs, path::Path, str::FromStr};

use chacha20poly1305::{
	KeyInit, XChaCha20Poly1305, XNonce,
	aead::{Aead, Payload},
};
use ed25519_dalek::{SigningKey, VerifyingKey};

/// The AEAD over a 32-byte key. The key types *are* `[u8; 32]`, so there is
/// no "not 32 bytes" branch to carry around — here or in escrow.
pub(crate) fn cipher(key: &[u8; 32]) -> XChaCha20Poly1305 {
	XChaCha20Poly1305::new(key.into())
}
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::{PoolError, PoolResult, head::NodeKey};

/// Sealed-blob layout version, the first byte of every blob and the AAD the
/// tag commits to. A blob from a newer pool is refused, never guessed at.
pub const SEAL_FORMAT: u8 = 1;

/// Compression level. 3 is zstd's default: the knee of the ratio/CPU curve,
/// and Pi-class hardware is the machine we care about (see [`crate::Budget`]).
const ZSTD_LEVEL: i32 = 3;

/// `[format][nonce]` — everything before the AEAD output.
const HEADER_LEN: usize = 1 + 24;

/// A blob address: `blake3` of the *sealed* bytes, lowercase hex when printed.
///
/// Addressing the ciphertext rather than the plaintext is what lets a holder
/// with no keys verify every byte it stores: it re-hashes the file it has and
/// compares. [`crate::Pool::scrub`] is that, in a loop.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Address([u8; 32]);

impl Address {
	/// The address bytes at rest have — `blake3` of them.
	pub fn of(sealed: &[u8]) -> Self { Self(blake3::hash(sealed).into()) }
	pub fn as_bytes(&self) -> &[u8; 32] { &self.0 }
	pub fn to_hex(&self) -> String { hex::encode(self.0) }
}

impl FromStr for Address {
	type Err = PoolError;
	fn from_str(v: &str) -> PoolResult<Self> {
		let mut out = [0u8; 32];
		hex::decode_to_slice(v, &mut out)
			.map_err(|_| PoolError::Format(format!("Not an address: '{v}'")))?;
		Ok(Self(out))
	}
}
impl fmt::Display for Address {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str(&self.to_hex()) }
}
impl fmt::Debug for Address {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str(&self.to_hex()) }
}
impl Serialize for Address {
	fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
		s.serialize_str(&self.to_hex())
	}
}
impl<'de> Deserialize<'de> for Address {
	fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
		let v = String::deserialize(d)?;
		v.parse().map_err(de::Error::custom)
	}
}

/// The symmetric sealing key, shared by the family's nodes and escrowed as
/// pool object #0. Everything in the pool is sealed under it; a holder
/// without it can still store and verify, never read.
///
/// It reaches a member over the wire ([`FamilyKey::seal_for`]): sealed to
/// that box's node key, from the box holding the pen, once the doc enrolls
/// it at a tier that reads.
#[derive(PartialEq, Eq)]
pub struct FamilyKey([u8; 32]);

/// Layout version of a key sealed to a node ([`FamilyKey::seal_for`]) — the
/// first byte, and what the tag commits to through the caller's AAD.
pub const KEY_SEAL_FORMAT: u8 = 1;

/// `[format][ephemeral pk][nonce]` — everything before the AEAD output.
const KEY_SEAL_HEADER_LEN: usize = 1 + 32 + 24;

/// The `derive_key` context for [`FamilyKey::seal_for`]. Its own string, so
/// the AEAD key can never coincide with anything else this repo derives.
const KEY_SEAL_CONTEXT: &str = "talebox-family-key-v1 x25519 xchacha20poly1305";

/// What [`FamilyKey::id`] hashes under.
const KEY_ID_LABEL: &[u8] = b"talebox-family-key-id-v1";

impl FamilyKey {
	pub fn from_bytes(bytes: [u8; 32]) -> Self { Self(bytes) }
	pub fn mint() -> Self { Self(rand::random()) }

	/// The raw key — for the keyring writers, never the wire.
	pub(crate) fn bytes(&self) -> &[u8; 32] { &self.0 }

	/// A fingerprint that says *which* key this is without saying the key:
	/// `keyed-blake3(key, "talebox-family-key-id-v1")`.
	///
	/// Two boxes compare these in their beacons to learn whether they hold
	/// one household's key, and the pen re-sends its key to a member whose id
	/// differs. Nobody walks it back to the key, any more than a sealed
	/// blob's nonce — the same construction over the plaintext — can be.
	pub fn id(&self) -> [u8; 32] { blake3::keyed_hash(&self.0, KEY_ID_LABEL).into() }

	/// This key, sealed so that only the box holding the node key behind
	/// `to` can open it — how the household's key reaches a member.
	///
	/// ```text
	/// [KEY_SEAL_FORMAT][ephemeral pk 32][nonce 24][XChaCha20-Poly1305(key) 32+16]
	/// ```
	///
	/// An ephemeral X25519 exchange against the recipient's Ed25519 key in
	/// Montgomery form — `to_montgomery()` on its public half, the bytes
	/// [`crate::head::NodeKey::scalar_bytes`] holds on the other side —
	/// then `blake3::derive_key` over the shared point and both public keys,
	/// then the AEAD with `aad` committed to the tag. The ephemeral key
	/// travels in Edwards form so the recipient needs nothing beyond the
	/// curve it already signs on. `aad` is the caller's binding of *who* is
	/// sending to *whom* at what epoch (`common::wire::SealedKey::aad`); the
	/// caller also signs the whole envelope with its wire key, so a receiver
	/// checks a name it can look up in the doc before it does any arithmetic
	/// on the ciphertext.
	pub fn seal_for(&self, to: &[u8; 32], aad: &[u8]) -> PoolResult<Vec<u8>> {
		let recipient = VerifyingKey::from_bytes(to).map_err(|_| {
			PoolError::Signature("Recipient node key is not a valid Ed25519 key")
		})?;
		let ephemeral = SigningKey::from_bytes(&rand::random());
		let eph_pk = ephemeral.verifying_key().to_bytes();
		let shared = recipient
			.to_montgomery()
			.mul_clamped(ephemeral.to_scalar_bytes())
			.to_bytes();
		let key = key_seal_key(&shared, &eph_pk, to)?;
		let nonce: [u8; 24] = rand::random();
		let body = cipher(&key)
			.encrypt(&XNonce::from(nonce), Payload { msg: &self.0, aad })
			.map_err(|_| PoolError::Seal("Encrypt failed"))?;
		let mut out = Vec::with_capacity(KEY_SEAL_HEADER_LEN + body.len());
		out.push(KEY_SEAL_FORMAT);
		out.extend_from_slice(&eph_pk);
		out.extend_from_slice(&nonce);
		out.extend_from_slice(&body);
		Ok(out)
	}

	/// [`FamilyKey::seal_for`]'s other end, with the node key this box holds.
	/// The same `aad`, or the tag refuses — a key re-addressed or
	/// re-attributed in flight fails here, before anything trusts it.
	pub fn unseal_for(node: &NodeKey, sealed: &[u8], aad: &[u8]) -> PoolResult<Self> {
		if sealed.len() < KEY_SEAL_HEADER_LEN {
			return Err(PoolError::Seal("Sealed family key is too short"));
		}
		if sealed[0] != KEY_SEAL_FORMAT {
			return Err(PoolError::FromTheFuture {
				what: "sealed family key",
				found: sealed[0] as u32,
				understood: KEY_SEAL_FORMAT as u32,
			});
		}
		let mut eph_pk = [0u8; 32];
		eph_pk.copy_from_slice(&sealed[1..33]);
		let mut nonce = [0u8; 24];
		nonce.copy_from_slice(&sealed[33..KEY_SEAL_HEADER_LEN]);
		let ephemeral = VerifyingKey::from_bytes(&eph_pk)
			.map_err(|_| PoolError::Signature("Ephemeral key is not a valid Ed25519 key"))?;
		let shared = ephemeral
			.to_montgomery()
			.mul_clamped(node.scalar_bytes())
			.to_bytes();
		let key = key_seal_key(&shared, &eph_pk, &node.public())?;
		let plain = cipher(&key)
			.decrypt(&XNonce::from(nonce), Payload {
				msg: &sealed[KEY_SEAL_HEADER_LEN..],
				aad,
			})
			.map_err(|_| {
				PoolError::Seal("Decrypt failed (not sealed to this node, or tampered)")
			})?;
		let bytes: [u8; 32] = plain
			.try_into()
			.map_err(|_| PoolError::Format("A sealed family key that isn't 32 bytes".into()))?;
		Ok(Self(bytes))
	}

	/// Reads the key at `path`; `None` if there isn't one yet.
	pub fn load(path: &Path) -> PoolResult<Option<Self>> {
		Ok(read_key::<32>(path)?.map(Self))
	}

	/// Reads the key at `path`, minting and persisting one if absent — pool
	/// creation is the ceremony, so a first boot needs no human. The caller
	/// decides whether absent means first boot: [`crate::Pool::open_at`]
	/// refuses to mint over a pool that already has history.
	pub fn load_or_mint(path: &Path) -> PoolResult<Self> {
		match Self::load(path)? {
			Some(key) => Ok(key),
			None => {
				let key = Self::mint();
				write_key(path, &key.0)?;
				log::info!("Minted a family key at {path:?}.");
				Ok(key)
			},
		}
	}

	/// `keyed-blake3(family_key, plaintext)` — the seal's one derivation
	/// from the plaintext, and the only thing about a plaintext this key
	/// ever computes before compressing it.
	///
	/// [`FamilyKey::nonce`] truncates it; the seal lane's
	/// plain-hash → address cache uses it whole (docs/ram.md, S3). One
	/// function, because a cache keyed on a *second* hash of the same
	/// bytes would be a second opinion about what "the same plaintext"
	/// means.
	pub(crate) fn plain_key(&self, plain: &[u8]) -> [u8; 32] {
		*blake3::keyed_hash(&self.0, plain).as_bytes()
	}

	/// The nonce is [`FamilyKey::plain_key`] truncated to XChaCha20's 24
	/// bytes. Deriving it from the plaintext makes the whole seal
	/// deterministic, which is the only reason dedup works at all; and
	/// keying it on the family key means a non-keyholder can't confirm a
	/// guessed plaintext by re-deriving the address.
	fn nonce(&self, plain: &[u8]) -> [u8; 24] {
		let mut nonce = [0u8; 24];
		nonce.copy_from_slice(&self.plain_key(plain)[..24]);
		nonce
	}

	/// `zstd → XChaCha20-Poly1305`, laid out `[format][nonce][ciphertext+tag]`.
	///
	/// Determinism note: identical plaintext under identical keys yields
	/// identical bytes, hence an identical address — but only within one zstd
	/// version. A zstd bump can re-cut the compressed stream and cost dedup
	/// against older blobs; nothing breaks, the pool just stores both.
	pub fn seal(&self, plain: &[u8]) -> PoolResult<Vec<u8>> {
		let packed = zstd::encode_all(plain, ZSTD_LEVEL)
			.map_err(|e| PoolError::Io(format!("zstd: {e}")))?;
		let nonce = self.nonce(plain);
		let body = cipher(&self.0)
			.encrypt(&XNonce::from(nonce), Payload {
				msg: &packed,
				aad: &[SEAL_FORMAT],
			})
			.map_err(|_| PoolError::Seal("Encrypt failed"))?;

		let mut out = Vec::with_capacity(HEADER_LEN + body.len());
		out.push(SEAL_FORMAT);
		out.extend_from_slice(&nonce);
		out.extend_from_slice(&body);
		Ok(out)
	}

	pub fn unseal(&self, sealed: &[u8]) -> PoolResult<Vec<u8>> {
		if sealed.len() < HEADER_LEN {
			return Err(PoolError::Seal("Sealed blob is too short"));
		}
		if sealed[0] != SEAL_FORMAT {
			return Err(PoolError::FromTheFuture {
				what: "sealed blob",
				found: sealed[0] as u32,
				understood: SEAL_FORMAT as u32,
			});
		}
		let mut nonce = [0u8; 24];
		nonce.copy_from_slice(&sealed[1..HEADER_LEN]);
		let packed = cipher(&self.0)
			.decrypt(&XNonce::from(nonce), Payload {
				msg: &sealed[HEADER_LEN..],
				aad: &[SEAL_FORMAT],
			})
			.map_err(|_| PoolError::Seal("Decrypt failed (wrong key or tampering)"))?;
		zstd::decode_all(packed.as_slice()).map_err(|e| PoolError::Io(format!("zstd: {e}")))
	}
}

/// The AEAD key for one sealed family key:
/// `derive_key(context, shared ‖ ephemeral pk ‖ recipient pk)`.
///
/// An all-zero shared point is a key of low order — nothing the doc would
/// ever enroll, and the one X25519 answer nobody needed a secret to reach —
/// so it is refused rather than fed to the KDF.
fn key_seal_key(
	shared: &[u8; 32],
	eph: &[u8; 32],
	to: &[u8; 32],
) -> PoolResult<[u8; 32]> {
	if shared.iter().all(|b| *b == 0) {
		return Err(PoolError::Signature(
			"Node key has low order; refusing to seal a family key to it",
		));
	}
	let mut material = Vec::with_capacity(96);
	material.extend_from_slice(shared);
	material.extend_from_slice(eph);
	material.extend_from_slice(to);
	Ok(blake3::derive_key(KEY_SEAL_CONTEXT, &material))
}

/// Reads exactly `N` raw key bytes, `None` if the file isn't there yet.
/// Raw bytes on disk, like auth's `keys/*.k` — one convention, one `keys/`.
///
/// Only "not there" is `None`. A permissions error (a sudo'd restore), a
/// dying disk — anything else — is an error, because every caller's other
/// branch is *mint and persist*, and a rename needs only the directory's
/// permission: the unreadable key gets replaced, the box boots green, and
/// every blob already sealed answers "Decrypt failed" months later.
pub(crate) fn read_key<const N: usize>(path: &Path) -> PoolResult<Option<[u8; N]>> {
	let bytes = match fs::read(path) {
		Ok(bytes) => bytes,
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
		Err(e) => return Err(PoolError::Io(format!("{path:?}: {e}"))),
	};
	let bytes: [u8; N] = bytes.try_into().map_err(|_| {
		PoolError::Format(format!(
			"Key at {path:?} is not {N} bytes; refusing to guess"
		))
	})?;
	Ok(Some(bytes))
}

/// The 32-byte flavour, public: `common::federation` reads the family root's
/// public half the same way every other key file is read, rather than
/// inventing a second on-disk convention for the same 32 bytes.
pub fn read_key32(path: &Path) -> PoolResult<Option<[u8; 32]>> { read_key::<32>(path) }

/// Its counterpart, `0600` like every other key this repo writes.
pub fn write_key32(path: &Path, bytes: &[u8; 32]) -> PoolResult<()> {
	write_key(path, bytes)
}

/// `0600` from the first byte — never a window where a secret sits readable
/// under the process umask — and atomic, like every other file this crate
/// writes.
pub(crate) fn write_key(path: &Path, bytes: &[u8]) -> PoolResult<()> {
	if let Some(parent) = path.parent() {
		fs::create_dir_all(parent).map_err(|e| PoolError::Io(format!("{parent:?}: {e}")))?;
	}
	crate::store::persist(&crate::store::part_of(path), path, bytes, Some(0o600))
}

#[cfg(test)]
mod tests;
