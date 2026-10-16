//! **The wire.** One authenticated connection per peer pair, carrying five
//! messages and nothing else.
//!
//! ```text
//! Doc     a newer record      → verify, persist, fence
//! Beacon  epoch + build + liveness   → peer-down, safety screen, release gate
//! Head    a dataset head update      → the same high-water refusals as local
//! Ping    a ResourceMessage fanout   → applied locally, never re-forwarded
//! Key     the family key, sealed     → opened by the one box it names, once
//! ```
//!
//! ## This is a control plane
//!
//! [`WIRE_MAX_BYTES`] is small on purpose. Blobs never ride this — a holder
//! pulls them over HTTP, by address, and verifies every byte on arrival, so
//! terabytes never flow through a middleman. A message that wants to grow
//! past a doc, a head, a beacon or a ping is a message in the wrong plane,
//! and [`Wire::encode`] says so rather than letting the connection that
//! carries every node's liveness be the thing that stalls behind a photo.
//!
//! ## What lives here and what doesn't
//!
//! This module is the *message layer*: the types, the handshake arithmetic,
//! the pure decisions, and [`WireHandle`] — the cheap clonable thing
//! services consume, mirroring [`ResourceSender`]. The **transport** — the
//! axum `/fed/stream` endpoint, the dial-out task, the reconnect loop — is
//! a node-level task in the `talebox` bin, because a solo dev service has
//! no peers and must not grow a websocket client to learn that. Everything
//! here is therefore synchronous and testable without a socket.
//!
//! ## The doc is the CA
//!
//! There is no WebPKI on this plane. Each side sends a [`Hello`] carrying a
//! random challenge and answers the other's with a [`Proof`] signed by its
//! node key; [`verify_proof`] refuses any key the record doesn't
//! enroll. The challenge is domain-separated ([`WIRE_DOMAIN`]) exactly as
//! [`pool::head::Head::signing_payload`] and
//! [`crate::federation::SignedDoc::signing_payload`] are, so a signature
//! harvested from one plane can never be spent on another.
//!
//! ## Fencing by delivery
//!
//! A peer that announces a lower doc epoch is not argued with — it is sent
//! the newer doc ([`fence_by_delivery`]). That is the whole propagation
//! mechanism: no gossip protocol, no anti-entropy round, just "you are
//! behind, here it is".

use std::{
	collections::{BTreeMap, HashSet, VecDeque},
	path::Path,
	sync::{Arc, RwLock},
	time::Duration,
};

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use pool::{
	Installed, Pool, PoolError, PoolResult, head::SignedHead, scrub::ScrubResult,
	seal::read_key32,
};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::{
	federation::{Doc, SignedDoc, Tier},
	reach::SignedReach,
	socket::{ResourceMessage, ResourceSender, SocketMessage},
	utils::LockRecover,
};

/// The ceiling on one encoded message.
///
/// Four kibibytes holds a record for a family-sized federation, a
/// signed head, a beacon, or a ping, with room to spare — and holds nothing
/// else, which is the point. See the module docs.
pub const WIRE_MAX_BYTES: usize = 4096;

/// What a handshake signature actually covers, prefixed to the challenge so
/// these bytes can never verify as a head, a doc, or a release.
pub const WIRE_DOMAIN: &[u8] = b"talebox-wire-v1";

/// How many messages a slow transport may fall behind before the broadcast
/// drops the oldest. Losing a ping is survivable by design (clients
/// re-request views); losing a doc or a head is repaired by the next beacon
/// comparison, which is why this is a number and not a bounded `mpsc` that
/// would let one wedged peer block every other.
pub const WIRE_QUEUE: usize = 256;

// ── the four messages ──────────────────────────────────────────────────

/// Everything that crosses a peer connection.
///
/// JSON, adjacently tagged as `{"type": …, "value": …}` — the same shape
/// [`SocketMessage`] already has, so a human tailing either plane reads one
/// format. Adjacent rather than internal tagging because the payloads are
/// signed envelopes with hex fields, and an adjacent tag deserializes them
/// straight through instead of buffering them into a generic value first.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", content = "value")]
pub enum Wire {
	Doc(SignedDoc),
	Beacon(Beacon),
	Head(SignedHead),
	Ping(Ping),
	/// The household's family key, sealed to one node and signed by the
	/// pen. The one message that carries a secret — see [`SealedKey`] for
	/// the two wrappings and who may send it.
	Key(SealedKey),
}

impl Wire {
	/// The word that goes in a log line or a vreji `fed/*` record.
	pub fn kind(&self) -> &'static str {
		match self {
			Self::Doc(_) => "doc",
			Self::Beacon(_) => "beacon",
			Self::Head(_) => "head",
			Self::Ping(_) => "ping",
			Self::Key(_) => "key",
		}
	}

	/// Encodes, refusing anything over [`WIRE_MAX_BYTES`].
	///
	/// The refusal is here rather than at the socket so it fires in tests
	/// and in the sender's own logs, where the thing that grew is still on
	/// the stack — a peer discovering the size limit for us would only ever
	/// report a dropped connection.
	pub fn encode(&self) -> PoolResult<String> {
		let text = serde_json::to_string(self)
			.map_err(|e| PoolError::Format(format!("wire {}: {e}", self.kind())))?;
		if text.len() > WIRE_MAX_BYTES {
			return Err(PoolError::Refused(format!(
				"A {} of {} bytes doesn't belong on the wire (max {WIRE_MAX_BYTES}). \
				 This is a control plane: blobs are pulled over HTTP by address, and \
				 anything that wants to grow past a doc or a head is in the wrong one.",
				self.kind(),
				text.len()
			)));
		}
		Ok(text)
	}

	/// The same ceiling on the way in: a peer must not be able to make us
	/// parse a hundred megabytes by claiming it is a beacon.
	pub fn decode(text: &str) -> PoolResult<Self> {
		if text.len() > WIRE_MAX_BYTES {
			return Err(PoolError::Refused(format!(
				"A peer sent {} bytes on the wire (max {WIRE_MAX_BYTES})",
				text.len()
			)));
		}
		serde_json::from_str(text).map_err(|e| PoolError::Format(format!("wire: {e}")))
	}
}

/// Epoch, build, liveness and what this node can see of its own storage.
///
/// Periodic, on the socket layer's existing 20s cadence. Observability
/// ships with the first replica rather than after it: operating a replica
/// blind is how families lose data silently, so peer-down detection, the
/// safety screen's columns and the release gate's reader count all read
/// these fields and nothing more.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Beacon {
	/// The sender's name in the doc — one quint.
	pub node: String,
	/// The doc epoch it is operating under. The one field that makes a
	/// stale peer visible without anybody asking: see [`fence_by_delivery`].
	pub epoch: u64,
	/// The running build's version. Build skew is a safety-screen column,
	/// and the release wave will not promote an owner past a holder that
	/// hasn't beaconed the new one.
	pub build: String,
	/// Unix seconds at send, so a receiver can age a beacon it kept.
	pub secs: u64,
	/// Seconds since this node started — a peer that keeps reappearing with
	/// a small uptime is crash-looping, which no liveness bit would say.
	pub uptime: u64,
	/// A digest of the signed doc in force ([`SignedDoc::digest`]) — all
	/// zeros when the box holds none (or didn't say). Two beacons at the
	/// same epoch with different digests are a *fork*, which the epoch
	/// alone can never show; [`fence_by_delivery`] resolves it — the lower
	/// digest wins, on every box.
	#[serde(with = "hex::serde")]
	pub doc_digest: [u8; 32],
	/// dataset → high-water sequence. This is what a reconnect compares
	/// against instead of replaying anything: see [`datasets_behind`].
	pub heads: BTreeMap<String, u64>,
	/// The last scrub pass, summarized.
	pub scrub: ScrubSummary,
	/// Free bytes where the pool lives. `0` means "didn't ask", never
	/// "full" — a node with no room is a node that will silently stop
	/// holding replicas, so this is worth a column.
	pub free_bytes: u64,
	/// Which family key this box seals under — [`pool::seal::FamilyKey::id`]
	/// as hex, a fingerprint nobody can walk back to the key. Empty is
	/// "didn't say": a box with no pool.
	///
	/// This is the whole of key delivery's retry. The box holding the pen
	/// compares it with its own and answers a member- or root-tier peer
	/// whose id differs with the household's key, sealed to it
	/// ([`SealedKey`]) — once per beacon it hears, until they agree.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub family_key: String,
	/// The sender's own reach card: where it is *right now*, signed by the
	/// very key this connection proved. A peer caches it by the full 32-byte
	/// key and reaches for it only when the record's `at` has failed — an
	/// address change costs no epoch and no root signature
	/// (`docs/family.md`, "Reach cards"; `docs/family_directory.md`, W4).
	///
	/// Additive like every field here, and skipped when absent, so an older
	/// build's beacon reads exactly as it always did. The 1 KiB
	/// [`crate::reach::REACH_MAX_BYTES`] bound keeps a legal card inside the
	/// 4 KiB ceiling beside the doc digest and the heads.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub reach: Option<SignedReach>,
}

impl Beacon {
	/// A beacon as of now, with the fields only the caller can know left
	/// at their defaults.
	///
	/// `build` is this crate's version, which is the workspace version, so
	/// every service in the one binary reports the same string — which is
	/// the truth, since they ship as one artifact.
	pub fn now(node: impl Into<String>, epoch: u64, started_secs: u64) -> Self {
		let secs = pool::now_secs();
		Self {
			node: node.into(),
			epoch,
			build: env!("CARGO_PKG_VERSION").to_string(),
			secs,
			uptime: secs.saturating_sub(started_secs),
			..Default::default()
		}
	}
}

/// What a scrub pass found, small enough to repeat every twenty seconds.
///
/// Counts rather than [`ScrubResult`]'s addresses: a peer needs to know
/// *that* a neighbour found corruption within a beacon, and the addresses
/// are already a `fed/*` record on the node that found them.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct ScrubSummary {
	pub checked: u64,
	pub corrupt: u64,
	/// Unix seconds of that pass. `0` means this node has never scrubbed,
	/// which is itself worth seeing.
	pub secs: u64,
}

impl From<&ScrubResult> for ScrubSummary {
	fn from(v: &ScrubResult) -> Self {
		Self {
			checked: v.checked as u64,
			corrupt: v.corrupt.len() as u64,
			secs: v.started_secs,
		}
	}
}

/// A [`ResourceMessage`] crossing to another node, and the hop count that
/// keeps it from crossing a second one.
///
/// Not [`ResourceMessage`] itself: that type's `id` is a process-local
/// counter with no meaning on the far side, and re-using it would make two
/// nodes' echo-suppression collide by accident. The fields that *do* travel
/// are the ones a client reacts to — the resource, its scoping,
/// `close_for_users`, which an ownership flip uses verbatim to drop client
/// sockets so apps reconnect to the new owner, and `wake`, which says whether
/// the far box's pusher may ring a phone at all. (`author` and `caught_up` do
/// **not** travel: a peer box resolves its own wake audience, and an addressed
/// ping that reached it names everyone it carried.)
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Ping {
	/// Wires crossed. Sent at `0`, accepted only at `0`, and counted up on
	/// delivery: the local [`ResourceMessage`] a delivered ping becomes
	/// carries `hops: 1`, and [`WireHandle::broadcast_ping_from`] refuses
	/// to put such a message back on the wire — whichever handle sees it.
	/// See [`WireHandle::deliver_ping`] for why one hop is the whole rule.
	pub hops: u8,
	/// Whose fanout this came off, and whose it lands on — one of
	/// [`crate::conf::SERVICES`].
	///
	/// A resource name is service-local (`chunks` is chunk's, `media` is
	/// kurji's) and one node carries several services, so the name alone
	/// does not say which channel to put a ping on. Guessing would wake the
	/// wrong app's clients and leave the right one's asking nothing.
	///
	/// Empty means untagged, which reaches no service: see
	/// [`crate::node::Plane::deliver_ping`].
	#[serde(skip_serializing_if = "String::is_empty")]
	pub service: String,
	pub message: SocketMessage,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub users: Option<HashSet<String>>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub close_for_users: Option<HashSet<String>>,
	/// **Whether this ping may arm a wake** (`ResourceMessage::wake`), sent
	/// **only when it may not**: `None` — the field absent from the wire — means
	/// "may wake", which is every ordinary ping and exactly what a peer on the
	/// older build already assumes. A **turn in flight** sends `Some(false)`:
	/// the members it names are told to refetch, and the far box's pusher rings
	/// nobody (`conversation::save_conversation_quiet`,
	/// `common::push::news`). The skip is load-bearing, not tidiness: an
	/// ordinary ping's bytes are unchanged by this field, so a fleet
	/// mid-upgrade sees the wire it saw yesterday and no behaviour moves until
	/// both ends carry it.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub wake: Option<bool>,
}

impl From<&ResourceMessage> for Ping {
	fn from(m: &ResourceMessage) -> Self {
		Self {
			// Carried, not reset: a message that crossed once must say so on
			// the way out, so the far side refuses it even if the handle that
			// built this ping never saw it delivered.
			hops: m.hops,
			service: String::new(),
			message: m.message.clone(),
			users: m.users.clone(),
			close_for_users: m.close_for_users.clone(),
			// Sent **only** when the wake is suppressed: `None` is "may wake",
			// today's shape, so an ordinary ping's bytes never move
			// (`common/src/wire/tests.rs::a_suppressed_wake_crosses_and_an_ordinary_ping_pays_no_bytes`).
			wake: (!m.wake).then_some(false),
		}
	}
}

impl Ping {
	/// The same ping, tagged with the service whose fanout it came off.
	pub fn of(service: impl Into<String>, m: &ResourceMessage) -> Self {
		Self {
			service: service.into(),
			..Self::from(m)
		}
	}
}

impl From<Ping> for ResourceMessage {
	/// A fresh local `id`: this message is new *here*, and the local
	/// echo-suppression in [`crate::socket::SocketCtx`] keys on ids this
	/// process minted. The hop count is one more than the ping's: this is
	/// the increment, and there is exactly one, at delivery.
	fn from(p: Ping) -> Self {
		Self {
			users: p.users,
			close_for_users: p.close_for_users,
			message: p.message,
			hops: p.hops.saturating_add(1),
			// Absent means "may wake" — the shape every peer sent before this
			// field existed, and every ordinary ping still sends.
			wake: p.wake.unwrap_or(true),
			..Default::default()
		}
	}
}

// ── the handshake ──────────────────────────────────────────────────────

/// `talebox-wire-v1 ‖ len(nonce) ‖ nonce ‖ prover`.
///
/// The prover's own key is inside the signed bytes so a proof is bound to
/// the node that made it: without it, a relay could hold two connections
/// open and pass one peer's answer off as the other's.
pub fn challenge_payload(nonce: &[u8; 32], prover: &[u8; 32]) -> Vec<u8> {
	let mut out = Vec::with_capacity(WIRE_DOMAIN.len() + 4 + 64);
	out.extend_from_slice(WIRE_DOMAIN);
	out.extend_from_slice(&(nonce.len() as u32).to_le_bytes());
	out.extend_from_slice(nonce);
	out.extend_from_slice(prover);
	out
}

/// "Here is who I am, what epoch I hold, and a challenge for you."
///
/// Both sides send one; each answers the other's with a [`Proof`]. The
/// epoch rides along so the very first exchange already fences a stale
/// peer, before it can act on an old doc.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hello {
	#[serde(with = "hex::serde")]
	pub node_pk: [u8; 32],
	pub doc_epoch: u64,
	/// Fresh per connection. A reused one turns a captured proof into a
	/// permanent credential.
	#[serde(with = "hex::serde")]
	pub nonce: [u8; 32],
}

impl Hello {
	pub fn new(node_pk: [u8; 32], doc_epoch: u64) -> Self {
		Self {
			node_pk,
			doc_epoch,
			nonce: rand::random(),
		}
	}
}

/// The answer to somebody else's [`Hello`].
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Proof {
	#[serde(with = "hex::serde")]
	pub node_pk: [u8; 32],
	#[serde(with = "hex::serde")]
	pub sig: [u8; 64],
}

/// Who a verified peer turned out to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
	/// Its name in the doc — one quint, and the prefix of every ID it mints.
	pub name: String,
	pub node_pk: [u8; 32],
	pub tier: Tier,
}

/// This node's wire identity — the same Ed25519 secret that signs its heads.
///
/// Kept apart from [`pool::head::NodeKey`] deliberately: that type signs
/// heads and only heads, and widening it so the wire could borrow it would
/// put a handshake and a durability record one typo apart. Same bytes on
/// disk (`<home>/node.k`), different domain string, no shared method.
pub struct WireKey(SigningKey);

impl WireKey {
	pub fn from_bytes(secret: [u8; 32]) -> Self { Self(SigningKey::from_bytes(&secret)) }

	/// Reads `<home>/node.k` (`common::home::file`). Absent is an error
	/// here rather than a mint: the wire is not the thing that should be
	/// inventing this node's identity.
	pub fn load(path: &Path) -> PoolResult<Self> {
		let bytes = read_key32(path)?.ok_or_else(|| {
			PoolError::NotFound(format!(
				"{path:?} \u{2014} no node key, so this box can't prove who it is to a \
				 peer. It is minted at pool open."
			))
		})?;
		Ok(Self::from_bytes(bytes))
	}

	pub fn public(&self) -> [u8; 32] { self.0.verifying_key().to_bytes() }

	/// Answers a peer's challenge.
	pub fn prove(&self, theirs: &Hello) -> Proof {
		let node_pk = self.public();
		Proof {
			node_pk,
			sig: self
				.0
				.sign(&challenge_payload(&theirs.nonce, &node_pk))
				.to_bytes(),
		}
	}
}

/// Checks a peer's answer to the challenge in `ours`, against the doc.
///
/// The doc is the CA and this is where that sentence becomes code: an
/// Ed25519 signature that verifies is still refused unless the key it
/// verified under is enrolled. There is no fallback to a certificate
/// authority, a hostname, or a shared secret — enrollment is the only way
/// onto this plane, which is what makes a doc flip the whole access story.
pub fn verify_proof(ours: &Hello, proof: &Proof, doc: &Doc) -> PoolResult<Peer> {
	// A peer proving *our* key is a mirror holding our own hello back at us.
	// It can only ever succeed against a reflected connection, and there is
	// no legitimate case for it, so it never gets as far as the signature.
	if proof.node_pk == ours.node_pk {
		return Err(PoolError::Signature(
			"A peer answered our challenge with our own node key",
		));
	}
	let Some((name, entry)) = doc.node_by_key(&proof.node_pk) else {
		return Err(PoolError::Refused(format!(
			"Node key {} isn't enrolled in this federation's record, so there \
			 is nothing to check its proof against. Run the join ceremony and sign a \
			 doc that has it.",
			hex::encode(proof.node_pk)
		)));
	};
	let key = VerifyingKey::from_bytes(&proof.node_pk)
		.map_err(|_| PoolError::Signature("Node key is not a valid Ed25519 key"))?;
	key
		.verify(
			&challenge_payload(&ours.nonce, &proof.node_pk),
			&Signature::from_bytes(&proof.sig),
		)
		.map_err(|_| PoolError::Signature("Wire proof does not verify"))?;
	Ok(Peer {
		name: name.to_string(),
		node_pk: proof.node_pk,
		tier: entry.tier(),
	})
}

// ── the family key, sealed ─────────────────────────────────────────────

/// What a sealed family key's signature covers, prefixed to the envelope
/// so these bytes can never verify as a wire proof, a head or a doc.
pub const KEY_DOMAIN: &[u8] = b"talebox-family-key-v1";

/// The household's family key, sealed to one node and signed by the pen.
///
/// The one message on this plane that carries a secret, so it is wrapped
/// twice. [`pool::seal::FamilyKey::seal_for`] — an ephemeral X25519
/// exchange against the recipient's node key, then XChaCha20-Poly1305 with
/// [`SealedKey::aad`] under the tag — is what keeps the key from everyone
/// but `to`. The Ed25519 signature over the whole envelope is what tells
/// `to` who sent it: the tag alone would let anybody write "north" into the
/// AAD. A receiver checks the signature against the key the doc records for
/// `from`, and that the doc makes `from` root tier, before it does any
/// arithmetic on the ciphertext ([`SealedKey::verify`]).
///
/// Sent by the box holding the pen and nobody else: once at approval, and
/// again in answer to any beacon from a member- or root-tier peer whose
/// [`Beacon::family_key`] is not the household's. A blind holder never gets
/// one — the tier the *signed doc* records gates the send, so no message is
/// ever built for it. Under a kilobyte: nowhere near [`WIRE_MAX_BYTES`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SealedKey {
	/// The sender's name in the doc.
	pub from: String,
	/// The doc epoch the sender held when it sealed this.
	pub epoch: u64,
	/// The node key the family key is sealed to — the recipient.
	#[serde(with = "hex::serde")]
	pub to: [u8; 32],
	/// [`pool::seal::FamilyKey::seal_for`]'s bytes.
	#[serde(with = "hex::serde")]
	pub sealed: Vec<u8>,
	#[serde(with = "hex::serde")]
	pub sig: [u8; 64],
}

impl SealedKey {
	/// `talebox-family-key-v1 ‖ len(from) ‖ from ‖ epoch ‖ to` — what the
	/// AEAD tag commits to, so a key re-addressed or re-attributed in flight
	/// fails to open before it fails to verify.
	pub fn aad(from: &str, epoch: u64, to: &[u8; 32]) -> Vec<u8> {
		let mut out = Vec::with_capacity(KEY_DOMAIN.len() + 4 + from.len() + 8 + 32);
		out.extend_from_slice(KEY_DOMAIN);
		out.extend_from_slice(&(from.len() as u32).to_le_bytes());
		out.extend_from_slice(from.as_bytes());
		out.extend_from_slice(&epoch.to_le_bytes());
		out.extend_from_slice(to);
		out
	}

	/// The AAD, then the sealed bytes — everything the signature covers.
	pub fn signing_payload(&self) -> Vec<u8> {
		let mut out = Self::aad(&self.from, self.epoch, &self.to);
		out.extend_from_slice(&(self.sealed.len() as u32).to_le_bytes());
		out.extend_from_slice(&self.sealed);
		out
	}

	/// Seals `pool`'s family key to `to` and signs the envelope as `from`.
	pub fn seal(
		signer: &WireKey,
		from: &str,
		epoch: u64,
		to: [u8; 32],
		pool: &Pool,
	) -> PoolResult<Self> {
		let sealed = pool.family_key_for(&to, &Self::aad(from, epoch, &to))?;
		let mut out = Self {
			from: from.to_owned(),
			epoch,
			to,
			sealed,
			sig: [0u8; 64],
		};
		out.sig = signer.0.sign(&out.signing_payload()).to_bytes();
		Ok(out)
	}

	/// Is this for `me`, and did `sender` sign it? `sender` is the key the
	/// doc records for `from` — never one the message could name itself.
	pub fn verify(&self, sender: &[u8; 32], me: &[u8; 32]) -> PoolResult<()> {
		if self.to != *me {
			return Err(PoolError::Refused(format!(
				"A family key sealed to {} arrived at {} \u{2014} not ours to open",
				hex::encode(self.to),
				hex::encode(me)
			)));
		}
		let key = VerifyingKey::from_bytes(sender).map_err(|_| {
			PoolError::Signature("Sender's node key is not a valid Ed25519 key")
		})?;
		key
			.verify(&self.signing_payload(), &Signature::from_bytes(&self.sig))
			.map_err(|_| PoolError::Signature("Sealed family key's signature does not verify"))
	}

	/// Opens it into `pool` — [`Pool::take_family_key`], under the same AAD
	/// the sender bound. Verify first; this trusts nothing about `from`.
	pub fn open(&self, pool: &Pool) -> PoolResult<Installed> {
		pool.take_family_key(&self.sealed, &Self::aad(&self.from, self.epoch, &self.to))
	}
}

// ── the pure decisions ─────────────────────────────────────────────────

/// What to answer a peer that told us its epoch: the doc, or nothing.
///
/// This *is* doc propagation. A node signs a new doc and every peer that
/// beacons an older epoch is handed it on sight, so the fleet converges
/// without a gossip round, an anti-entropy pass or anybody keeping a list
/// of who has what. Pure over `(their beacon, our envelope)` so the
/// decision is a test rather than a socket.
///
/// **Equal epochs with different digests are a fork**, and it resolves
/// itself: the lower digest wins, deterministically the same on every box,
/// so exactly one side sends its doc and [`Fed::accept`] on the other takes
/// the replacement (`crate::federation::Fed::accept`). A zero digest is a
/// peer that didn't say, and is left alone.
pub fn fence_by_delivery(
	their_epoch: u64,
	their_digest: [u8; 32],
	ours: Option<&SignedDoc>,
) -> Option<Wire> {
	let ours = ours?;
	// Parsed rather than trusted from a cached number: what we send has to
	// be the epoch of the bytes we are actually sending.
	let mine = ours.parse().ok()?.epoch;
	if their_epoch < mine {
		return Some(Wire::Doc(ours.clone()));
	}
	let digest = ours.digest();
	(their_epoch == mine
		&& their_digest != [0u8; 32]
		&& their_digest != digest
		&& digest < their_digest)
		.then(|| Wire::Doc(ours.clone()))
}

/// Which datasets a peer is ahead of us on, given its beacon.
///
/// The answer to "the wire dropped, what did I miss": a reconnect compares
/// high-waters and asks for exactly the datasets that moved. Not a replay —
/// a replay costs the whole history to learn that nothing changed, and it
/// is the reason heads carry a sequence at all.
pub fn datasets_behind(mine: &BTreeMap<String, u64>, peer: &Beacon) -> Vec<String> {
	peer
		.heads
		.iter()
		.filter(|(dataset, theirs)| **theirs > mine.get(*dataset).copied().unwrap_or(0))
		.map(|(dataset, _)| dataset.clone())
		.collect()
}

/// Exponential backoff with jitter, for a wire that dropped.
///
/// Jittered because the interesting failure is not one peer restarting, it
/// is a household's uplink coming back: every node in the federation
/// noticed the same second, and an un-jittered doubling has them all dial
/// in the same second too, forever. The window halves rather than adds, so
/// the delay is always inside `[d/2, d]` and never exceeds [`Backoff::max`].
#[derive(Clone, Copy, Debug)]
pub struct Backoff {
	pub base: Duration,
	pub max: Duration,
	attempt: u32,
}

impl Default for Backoff {
	fn default() -> Self { Self::new(Duration::from_secs(1), Duration::from_secs(60)) }
}

impl Backoff {
	pub fn new(base: Duration, max: Duration) -> Self {
		Self {
			base,
			max,
			attempt: 0,
		}
	}

	/// Consecutive failures so far.
	pub fn attempts(&self) -> u32 { self.attempt }

	/// The un-jittered ceiling for the next wait — what a log line should
	/// print, and what a test can assert on.
	pub fn window(&self) -> Duration {
		let factor = 1u64.checked_shl(self.attempt.min(63)).unwrap_or(u64::MAX);
		self
			.base
			.saturating_mul(factor.min(u32::MAX as u64) as u32)
			.min(self.max)
	}

	/// The next wait, in `[window/2, window]`, and counts the attempt.
	///
	/// Not `next` — this is not an iterator, and a `for` loop over a
	/// reconnect policy is not a thing anybody should be able to write.
	pub fn next_wait(&mut self) -> Duration {
		let window = self.window();
		self.attempt = self.attempt.saturating_add(1);
		let half = window / 2;
		half + half.mul_f64(rand::random::<f64>())
	}

	/// Call on a connection that came up. Not on one that came up and
	/// immediately died — that is still the same outage, and resetting on
	/// it turns backoff into a tight loop.
	pub fn reset(&mut self) { self.attempt = 0; }
}

// ── the handle services consume ────────────────────────────────────────

/// Ids of pings this handle injected locally, bounded.
///
/// Bounded because the echo we are waiting for arrives on a channel that is
/// allowed to drop messages: an id whose echo never comes must age out
/// rather than accumulate for the life of the process.
const RECENT_IDS: usize = 1024;

#[derive(Default)]
struct Recent {
	set: HashSet<usize>,
	order: VecDeque<usize>,
}

impl Recent {
	fn remember(&mut self, id: usize) {
		if self.set.insert(id) {
			self.order.push_back(id);
		}
		while self.order.len() > RECENT_IDS {
			if let Some(old) = self.order.pop_front() {
				self.set.remove(&old);
			}
		}
	}

	fn forget(&mut self, id: usize) -> bool {
		if !self.set.remove(&id) {
			return false;
		}
		self.order.retain(|v| *v != id);
		true
	}
}

/// The wire, as a service sees it: cheap, clonable, and a no-op when
/// nothing is listening.
///
/// Mirrors [`ResourceSender`] on purpose. [`crate::node::Plane`] holds the
/// node's one handle and drains each carried service's fanout onto it, so a
/// service neither knows nor cares whether a transport is attached — a solo
/// dev service simply has no peers, and every send is an uncontended lock
/// and a `broadcast` push nobody receives. The transport (in the `talebox`
/// bin) calls [`WireHandle::subscribe`] once per peer connection and drains
/// it.
///
/// **One handle per node, not per service.** [`WireHandle::deliver_ping`]
/// remembers the local id it minted and
/// [`WireHandle::broadcast_ping_from`] forgets it again when that broadcast
/// comes back around; split across two handles the echo suppression never
/// fires and two nodes trade one ping until one of them falls over.
#[derive(Clone, Default)]
pub struct WireHandle(Arc<Inner>);

struct Inner {
	tx: broadcast::Sender<Wire>,
	/// The local ids of pings we delivered from a peer. See
	/// [`WireHandle::broadcast_ping_from`].
	delivered: RwLock<Recent>,
}

impl Default for Inner {
	fn default() -> Self {
		Self {
			tx: broadcast::channel(WIRE_QUEUE).0,
			delivered: Default::default(),
		}
	}
}

impl WireHandle {
	pub fn new() -> Self { Self::default() }

	/// The transport's end. Every subscriber sees every message, so a node
	/// with three peers has three receivers and one handle.
	pub fn subscribe(&self) -> broadcast::Receiver<Wire> { self.0.tx.subscribe() }

	/// Is anything draining this? `false` on every service that isn't part
	/// of a federation, which is the common case and must stay free.
	pub fn is_wired(&self) -> bool { self.0.tx.receiver_count() > 0 }

	/// Hands a message to the transport. `false` means nobody was
	/// listening — a fact, not a failure.
	pub fn send(&self, message: Wire) -> bool { self.0.tx.send(message).is_ok() }

	pub fn push_doc(&self, doc: SignedDoc) -> bool { self.send(Wire::Doc(doc)) }
	pub fn announce_head(&self, head: SignedHead) -> bool { self.send(Wire::Head(head)) }
	pub fn beacon(&self, beacon: Beacon) -> bool { self.send(Wire::Beacon(beacon)) }

	/// [`WireHandle::broadcast_ping_from`] with no service tag — a ping that
	/// crosses but lands nowhere. Only a caller that has no service to name
	/// wants this; a carried service's fanout goes through
	/// [`crate::node::Plane`].
	pub fn broadcast_ping(&self, m: &ResourceMessage) -> bool {
		self.broadcast_ping_from("", m)
	}

	/// Sends a local resource broadcast to the peers — **unless it is one
	/// we just delivered from a peer**, in which case it stops here.
	///
	/// That clause is the whole loop prevention. The transport drains the
	/// local [`ResourceSender`] to decide what to fan out, and a delivered
	/// ping appears on that channel like any other broadcast; without this,
	/// two nodes would trade the same ping until one of them fell over.
	/// [`ResourceMessage::hops`] is the belt to this pair of braces: the
	/// braces live on *this* handle's delivered-id set, the belt on the
	/// message itself, so an echo that reaches a handle that never saw the
	/// delivery — the two-handle mistake — is still refused. The ceiling is
	/// one: a message is born at `0`, delivered at `1`, and never sent at
	/// `1`.
	///
	/// `service` rides along so the far side knows which fanout to apply it
	/// to; see [`Ping::service`].
	pub fn broadcast_ping_from(&self, service: &str, m: &ResourceMessage) -> bool {
		// The braces first, so the remembered id is spent either way.
		let echo = self.0.delivered.wlock().forget(m.id);
		if echo || m.hops > 0 {
			return false;
		}
		self.send(Wire::Ping(Ping::of(service, m)))
	}

	/// Applies a peer's ping to the local fanout. Terminal, by both rules.
	///
	/// Returns whether it was applied: `false` is a ping that already
	/// crossed a wire, which is a peer forwarding when it shouldn't, and
	/// the caller should log it rather than pass it on. There is
	/// deliberately no `forward` here — the type gives you nothing to
	/// re-send with.
	pub fn deliver_ping(&self, ping: Ping, tx: &ResourceSender) -> bool {
		if ping.hops > 0 {
			return false;
		}
		let m = ResourceMessage::from(ping);
		self.0.delivered.wlock().remember(m.id);
		tx.send(m).ok();
		true
	}
}

#[cfg(test)]
mod tests;
