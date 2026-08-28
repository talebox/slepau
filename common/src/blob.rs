//! **The blob plane.** One signed HTTP header, checked against the doc.
//!
//! Blobs never ride the wire ([`crate::wire`] is a 4 KiB control plane and
//! says so out loud). They move over HTTP, holder-to-source, and this
//! module is the arithmetic that decides whether the box on the other end
//! is allowed to ask: an `Authorization: Node …` value carrying an Ed25519
//! signature over the method, the path, a timestamp and a nonce.
//!
//! ```text
//! Authorization: Node <node_pk>.<secs>.<nonce>.<sig>
//!                     └32 hex┘  └dec┘ └16 hex┘ └64 hex┘
//! ```
//!
//! Dot-separated lowercase hex, one line, no base64 and no JSON: the value
//! ends up in access logs and in `curl` invocations during a family's worst
//! evening, and every other 32-byte field in this tree
//! ([`crate::federation::NodeEntry::node_pk`], [`pool::head::SignedHead`])
//! is already hex. `secs` is decimal seconds since the UNIX epoch because a
//! human reading a refusal should be able to tell at a glance that a clock
//! is wrong.
//!
//! ## The doc is the CA, here too
//!
//! [`verify`] refuses a key the placement doc doesn't enroll, exactly as
//! [`crate::wire::verify_proof`] does — there is no WebPKI on this plane
//! either. The signature is domain-separated with [`BLOB_DOMAIN`], so these
//! bytes can never verify as a head, a doc, a release or a wire handshake;
//! the framing is [`crate::wire::challenge_payload`]'s, length-prefixed
//! field by field so no two different requests can produce the same bytes
//! by running one field into the next.
//!
//! ## Why a key of its own
//!
//! [`crate::wire::WireKey`] wraps the same secret and deliberately exposes
//! only `prove()`, so a handshake signature can never be spent as a
//! durability record. Widening it with a `sign_blob` would put two planes'
//! signatures one typo apart on one type, which is the arrangement that
//! comment exists to prevent — so [`BlobKey`] is its own newtype over the
//! same `K_NODE` bytes, loaded the same way. Same secret on disk, three
//! types, three domain strings, no shared method.
//!
//! ## What the timestamp buys, and what it doesn't
//!
//! A signature more than [`BLOB_SKEW_SECS`] away from the verifier's clock
//! — in *either* direction — is refused. That bounds replay to a five
//! minute window; it is **not** a substitute for TLS. Nothing here
//! remembers nonces, so a header captured off a plaintext hop can be
//! replayed verbatim inside that window, for the very same method and path.
//! What it cannot do is be spent on a different path, a different method,
//! or tomorrow. Blob bodies are ciphertext addressed by `blake3` of
//! themselves, so a hop that leaks them leaks nothing readable; the header
//! is the part worth protecting, and TLS is what protects it.
//!
//! Clock skew is a federation-wide concern (`docs/talebox_federation.md`,
//! "Risks and open questions"): a box whose clock is off by an hour cannot
//! pull a blob, and the refusal says the number of seconds it was out by
//! rather than "forbidden", because that is the only form of the message
//! anybody can act on.

use std::path::Path;

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use pool::{PoolError, PoolResult, seal::read_key32};

use crate::federation::{Doc, NodeEntry};

/// What a blob signature actually covers, prefixed to every payload so
/// these bytes can never verify as a head, a doc, a release or a wire
/// handshake.
pub const BLOB_DOMAIN: &[u8] = b"talebox-blob-v1";

/// The `Authorization` scheme. Not `Bearer`: nothing here is a bearer
/// token, and calling it one would invite a proxy to cache it.
pub const BLOB_SCHEME: &str = "Node";

/// How far a signature's timestamp may sit from the verifier's clock,
/// either way. Five minutes is the usual NTP-less drift on a Pi that has
/// been up a while; anything larger stops being a replay bound and starts
/// being a formality.
pub const BLOB_SKEW_SECS: u64 = 300;

/// The bytes a node signs: the domain, then the method, the path, the
/// timestamp and the nonce, each length-prefixed.
///
/// Length prefixes rather than separators because a separator is a
/// character somebody can put *inside* a field: without them a signature
/// over `GET` + `/pool/blob/ab` and one over `GE` + `T/pool/blob/ab` are
/// the same bytes, and one of those requests is not the other. Same
/// framing as [`crate::wire::challenge_payload`], for the same reason.
///
/// The method is in there so a signature harvested from a `GET` cannot be
/// spent on a `POST` — the claim endpoint writes to disk and the blob
/// endpoint does not, and that difference must not come down to a verb the
/// signature never saw.
///
/// The signer's own key is *not* inside, unlike the wire's challenge. There
/// it is load-bearing: a relay holding two connections could otherwise pass
/// one peer's answer off as the other's. Here the header carries the key,
/// the verifier checks the signature under it, and every enrolled peer
/// could make the identical request under its own key anyway — so binding
/// it would buy nothing and cost a field.
pub fn blob_payload(method: &str, path: &str, secs: u64, nonce: &[u8; 16]) -> Vec<u8> {
	let mut out = Vec::with_capacity(BLOB_DOMAIN.len() + method.len() + path.len() + 40);
	out.extend_from_slice(BLOB_DOMAIN);
	for field in [method.as_bytes(), path.as_bytes(), nonce.as_slice()] {
		out.extend_from_slice(&(field.len() as u32).to_le_bytes());
		out.extend_from_slice(field);
	}
	out.extend_from_slice(&secs.to_le_bytes());
	out
}

/// This node's blob-plane identity — the same Ed25519 secret in `K_NODE`
/// that signs its heads and proves it on the wire, under a third domain
/// string. See the module docs for why it isn't a method on
/// [`crate::wire::WireKey`].
pub struct BlobKey(SigningKey);

impl BlobKey {
	pub fn from_bytes(secret: [u8; 32]) -> Self { Self(SigningKey::from_bytes(&secret)) }

	/// Reads `K_NODE`. Absent is an error rather than a mint, exactly as it
	/// is for the wire: the blob plane is not the thing that should be
	/// inventing this node's identity.
	pub fn load(path: &Path) -> PoolResult<Self> {
		let bytes = read_key32(path)?.ok_or_else(|| {
			PoolError::NotFound(format!(
				"{path:?} \u{2014} no node key, so this box can't ask a peer for a \
				 blob or prove it may answer for one. It is minted at pool open."
			))
		})?;
		Ok(Self::from_bytes(bytes))
	}

	pub fn public(&self) -> [u8; 32] { self.0.verifying_key().to_bytes() }

	/// Signs one request. `secs` is the caller's clock, passed in rather
	/// than read here so a test can pin a stale header without sleeping.
	pub fn authorize(&self, method: &str, path: &str, secs: u64) -> BlobAuth {
		let nonce: [u8; 16] = rand::random();
		BlobAuth {
			node_pk: self.public(),
			secs,
			nonce,
			sig: self
				.0
				.sign(&blob_payload(method, path, secs, &nonce))
				.to_bytes(),
		}
	}
}

/// One `Authorization: Node …` value, parsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlobAuth {
	pub node_pk: [u8; 32],
	pub secs: u64,
	/// Fresh per request. It does not stop replay on its own (nothing
	/// remembers it) — it stops two requests in the same second from being
	/// byte-identical, which is what would otherwise make a captured header
	/// indistinguishable from a legitimate retry in a log.
	pub nonce: [u8; 16],
	pub sig: [u8; 64],
}

impl BlobAuth {
	/// The whole header value, scheme included, ready to hand to a client.
	pub fn header(&self) -> String {
		format!(
			"{BLOB_SCHEME} {}.{}.{}.{}",
			hex::encode(self.node_pk),
			self.secs,
			hex::encode(self.nonce),
			hex::encode(self.sig)
		)
	}

	/// The reverse. Every failure names the field, because the only person
	/// who ever reads this message is somebody holding a header that didn't
	/// work and no idea which quarter of it is wrong.
	pub fn parse(value: &str) -> PoolResult<Self> {
		let rest = value
			.strip_prefix(BLOB_SCHEME)
			.and_then(|v| v.strip_prefix(' '))
			.ok_or_else(|| {
				PoolError::Format(format!(
					"An Authorization on the blob plane starts with '{BLOB_SCHEME} ', \
					 not '{}'",
					value.chars().take(16).collect::<String>()
				))
			})?;
		let mut parts = rest.trim().split('.');
		let mut next = |what: &'static str| -> PoolResult<&str> {
			parts.next().ok_or(PoolError::Format(format!(
				"The blob authorization is <node_pk>.<secs>.<nonce>.<sig> and this \
				 one stops before its {what}"
			)))
		};
		let node_pk = unhex::<32>(next("node key")?, "node key")?;
		let secs: u64 = next("timestamp")?.parse().map_err(|_| {
			PoolError::Format("The blob authorization's timestamp is not a number".into())
		})?;
		let nonce = unhex::<16>(next("nonce")?, "nonce")?;
		let sig = unhex::<64>(next("signature")?, "signature")?;
		if parts.next().is_some() {
			return Err(PoolError::Format(
				"The blob authorization has more than its four fields".into(),
			));
		}
		Ok(Self {
			node_pk,
			secs,
			nonce,
			sig,
		})
	}
}

fn unhex<const N: usize>(value: &str, what: &'static str) -> PoolResult<[u8; N]> {
	let mut out = [0u8; N];
	hex::decode_to_slice(value, &mut out).map_err(|_| {
		PoolError::Format(format!(
			"The blob authorization's {what} should be {} hex characters, not '{}'",
			N * 2,
			value.chars().take(8).collect::<String>()
		))
	})?;
	Ok(out)
}

/// **The whole authorization decision**: is this header a live signature by
/// a node the doc enrolls, over this exact request?
///
/// Returns the caller's name in the doc — one quint, the prefix of every ID
/// it mints — and its entry, so the endpoint can read its tier without
/// looking it up a second time and risking a different answer.
///
/// Three refusals, in the order that gives the most useful message: a
/// header that isn't one, a key that isn't enrolled, a clock that is wrong.
/// The signature is checked last, because a valid signature from an
/// unenrolled key is still a refusal ([`crate::wire::verify_proof`] makes
/// the same choice for the same reason) and checking it first would report
/// "signature ok" about a box that may not be here at all.
pub fn verify<'a>(
	value: &str,
	method: &str,
	path: &str,
	now: u64,
	doc: &'a Doc,
) -> PoolResult<(&'a str, &'a NodeEntry)> {
	let auth = BlobAuth::parse(value)?;
	let Some((name, entry)) = doc.node_by_key(&auth.node_pk) else {
		return Err(PoolError::Refused(format!(
			"Node key {} isn't enrolled in this federation's placement doc, so it \
			 may not ask this box for a blob. Run the join ceremony and sign a doc \
			 that has it.",
			hex::encode(auth.node_pk)
		)));
	};
	let skew = auth.secs.abs_diff(now);
	if skew > BLOB_SKEW_SECS {
		return Err(PoolError::Refused(format!(
			"{name}'s blob request is stamped {skew}s from this box's clock (the \
			 window is {BLOB_SKEW_SECS}s). One of the two clocks is wrong; the \
			 window is a bound on replay, not a way to tolerate drift."
		)));
	}
	let key = VerifyingKey::from_bytes(&auth.node_pk)
		.map_err(|_| PoolError::Signature("Node key is not a valid Ed25519 key"))?;
	key
		.verify(
			&blob_payload(method, path, auth.secs, &auth.nonce),
			&Signature::from_bytes(&auth.sig),
		)
		.map_err(|_| {
			PoolError::Signature(
				"The blob authorization does not verify for this method and path",
			)
		})?;
	Ok((name, entry))
}

#[cfg(test)]
mod tests;
