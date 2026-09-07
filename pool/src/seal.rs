//! The seal pipeline: `zstd → XChaCha20-Poly1305`, addressed by ciphertext.

use std::{fmt, fs, path::Path, str::FromStr};

use chacha20poly1305::{
	KeyInit, XChaCha20Poly1305, XNonce,
	aead::{Aead, Payload},
};

/// The AEAD over a 32-byte key. The key types *are* `[u8; 32]`, so there is
/// no "not 32 bytes" branch to carry around — here or in escrow.
pub(crate) fn cipher(key: &[u8; 32]) -> XChaCha20Poly1305 {
	XChaCha20Poly1305::new(key.into())
}
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::{PoolError, PoolResult};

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
pub struct FamilyKey([u8; 32]);

impl FamilyKey {
	pub fn from_bytes(bytes: [u8; 32]) -> Self { Self(bytes) }
	pub fn mint() -> Self { Self(rand::random()) }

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

	/// The nonce is `keyed-blake3(family_key, plaintext)` truncated to
	/// XChaCha20's 24 bytes. Deriving it from the plaintext makes the whole
	/// seal deterministic, which is the only reason dedup works at all; and
	/// keying it on the family key means a non-keyholder can't confirm a
	/// guessed plaintext by re-deriving the address.
	fn nonce(&self, plain: &[u8]) -> [u8; 24] {
		let mut nonce = [0u8; 24];
		nonce.copy_from_slice(&blake3::keyed_hash(&self.0, plain).as_bytes()[..24]);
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
