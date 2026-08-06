//! Manifests, signed heads, and the per-dataset sequence high-water.

use std::{
	fs,
	path::{Path, PathBuf},
};

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use log::warn;
use serde::{Deserialize, Serialize};

use crate::{
	seal::{read_key, write_key, Address},
	store::{mkdir, read_dir},
	PoolError, PoolResult,
};

/// Manifest layout version. A manifest from a newer pool is refused.
pub const MANIFEST_FORMAT: u32 = 1;
/// Head layout version — "format versions ride heads" from the first release,
/// so old code never loads a snapshot from the future.
pub const HEAD_FORMAT: u32 = 1;

/// The ordered chunk list a snapshot reassembles from. Sealed like any other
/// blob, so a keyless holder learns nothing from it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
	pub format: u32,
	/// [`crate::chunker::CHUNKER_VERSION`] at the time of the cut. Restore
	/// doesn't need it (the chunk list is explicit) — it exists so a
	/// parameter change is visible instead of silently re-splitting the world.
	pub chunker: u32,
	/// Plaintext length, checked on reassembly.
	pub len: u64,
	pub chunks: Vec<Address>,
}

/// The tiny record everything durable hangs from: which manifest, at which
/// sequence, for which dataset.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Head {
	pub format: u32,
	pub dataset: String,
	pub manifest: Address,
	pub seq: u64,
	/// Seconds since the UNIX epoch; the freshness gate reads this.
	pub secs: u64,
	/// Chapter 3's epoch byte, kept here (and in [`HighWater`]) so the
	/// re-keying story is a value change rather than a format change.
	/// Always 0 today; a non-zero epoch is refused until it means something.
	#[serde(default)]
	pub epoch: u8,
}

impl Head {
	/// What the node key actually signs.
	///
	/// A byte concatenation rather than the head's JSON: serde field order
	/// and formatting are not a wire format, and a signature that depends on
	/// them breaks the day somebody adds `skip_serializing_if`. The domain
	/// string keeps these bytes from ever verifying as anything else.
	pub fn signing_payload(&self) -> Vec<u8> {
		let mut out = Vec::with_capacity(96 + self.dataset.len());
		out.extend_from_slice(b"talebox-head-v1");
		out.extend_from_slice(&self.format.to_le_bytes());
		out.extend_from_slice(&(self.dataset.len() as u32).to_le_bytes());
		out.extend_from_slice(self.dataset.as_bytes());
		out.extend_from_slice(self.manifest.as_bytes());
		out.extend_from_slice(&self.seq.to_le_bytes());
		out.extend_from_slice(&self.secs.to_le_bytes());
		out.push(self.epoch);
		out
	}
}

/// A [`Head`] plus the node key that vouches for it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SignedHead {
	pub head: Head,
	/// The signing node's Ed25519 public key.
	#[serde(with = "hex::serde")]
	pub node: [u8; 32],
	#[serde(with = "hex::serde")]
	pub sig: [u8; 64],
}

impl SignedHead {
	/// Checks the signature against `node` — the key the *caller* trusts, not
	/// the one the head carries. A head is only ever as good as the key you
	/// already had a reason to believe.
	pub fn verify(&self, node: &[u8; 32]) -> PoolResult<()> {
		if self.node != *node {
			return Err(PoolError::Signature("Head signed by an unknown node"));
		}
		if self.head.format > HEAD_FORMAT {
			return Err(PoolError::FromTheFuture {
				what: "head",
				found: self.head.format,
				understood: HEAD_FORMAT,
			});
		}
		if self.head.epoch != 0 {
			return Err(PoolError::FromTheFuture {
				what: "head epoch",
				found: self.head.epoch as u32,
				understood: 0,
			});
		}
		let key = VerifyingKey::from_bytes(node)
			.map_err(|_| PoolError::Signature("Node key is not a valid Ed25519 key"))?;
		key
			.verify(
				&self.head.signing_payload(),
				&Signature::from_bytes(&self.sig),
			)
			.map_err(|_| PoolError::Signature("Head signature does not verify"))
	}
}

/// The node's Ed25519 identity, minted at pool init.
///
/// Deliberately *not* the root key: heads are signed by the owner node, and
/// chapter 3's join ceremony then adds node keys to a doc instead of
/// redesigning signatures. The root key signs only the release channel and
/// the escrow object.
///
/// On `ed25519-dalek` over the `ed25519-compact` that `pasetors` already
/// drags in: that one is pasetors' implementation detail, and coupling head
/// signatures to a token library's private dependency would turn a pasetors
/// bump into a format question. `pool` has no business knowing `auth` exists.
pub struct NodeKey(SigningKey);

impl NodeKey {
	pub fn mint() -> Self { Self(SigningKey::from_bytes(&rand::random())) }

	/// Reads the node key at `path`, minting and persisting one if absent.
	pub fn load_or_mint(path: &Path) -> PoolResult<Self> {
		match read_key::<32>(path)? {
			Some(bytes) => Ok(Self(SigningKey::from_bytes(&bytes))),
			None => {
				let key = Self::mint();
				write_key(path, &key.0.to_bytes())?;
				log::info!("Minted a node key at {path:?}.");
				Ok(key)
			},
		}
	}

	pub fn public(&self) -> [u8; 32] { self.0.verifying_key().to_bytes() }

	pub fn sign(&self, head: Head) -> SignedHead {
		let sig = self.0.sign(&head.signing_payload()).to_bytes();
		SignedHead {
			head,
			node: self.public(),
			sig,
		}
	}
}

/// The refusal line: a stale or malicious holder can delay a dataset, never
/// rewind it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct HighWater {
	pub seq: u64,
	/// Chapter 3's epoch byte, in the file it already writes. Always 0 today.
	pub epoch: u8,
}

/// `<pool>/heads/<dataset>/` — one file per retained head plus `high.json`.
///
/// `node` is the key every head here is verified against. Single-node that is
/// the pool's own; chapter 3 replaces it with the enrolled set from the doc
/// without moving anything else.
pub struct Heads {
	root: PathBuf,
	node: [u8; 32],
}

impl Heads {
	pub fn new(root: impl Into<PathBuf>, node: [u8; 32]) -> PoolResult<Self> {
		let root = root.into().join("heads");
		mkdir(&root)?;
		Ok(Self { root, node })
	}

	/// Dataset names are directory names, so they're kept boring on purpose:
	/// a bad name is an error, never a silent normalization that merges two
	/// datasets into one folder.
	pub fn check_name(dataset: &str) -> PoolResult<()> {
		let ok = (1..=32).contains(&dataset.len())
			&& dataset
				.bytes()
				.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
		if ok {
			Ok(())
		} else {
			Err(PoolError::Format(format!(
				"Dataset '{dataset}' isn't 1-32 chars of [a-z0-9_]"
			)))
		}
	}

	fn dir(&self, dataset: &str) -> PathBuf { self.root.join(dataset) }
	fn path_of(&self, dataset: &str, seq: u64) -> PathBuf {
		// Zero-padded so a lexicographic readdir is already in sequence order
		self.dir(dataset).join(format!("{seq:020}.json"))
	}
	fn high_path(&self, dataset: &str) -> PathBuf { self.dir(dataset).join("high.json") }

	pub fn datasets(&self) -> PoolResult<Vec<String>> {
		let mut out: Vec<String> = read_dir(&self.root)?
			.into_iter()
			.filter(|p| p.is_dir())
			.filter_map(|p| p.file_name()?.to_str().map(String::from))
			.collect();
		out.sort();
		Ok(out)
	}

	pub fn high_water(&self, dataset: &str) -> PoolResult<HighWater> {
		let path = self.high_path(dataset);
		let Ok(text) = fs::read_to_string(&path) else {
			return Ok(HighWater::default());
		};
		serde_json::from_str(&text).map_err(|e| PoolError::Format(format!("{path:?}: {e}")))
	}

	/// Every *verified* head for a dataset, ascending by sequence. Heads that
	/// fail verification are dropped with a warning rather than poisoning the
	/// list — recovery wants the highest head it can actually believe.
	pub fn all(&self, dataset: &str) -> PoolResult<Vec<SignedHead>> {
		let mut out = vec![];
		for path in read_dir(&self.dir(dataset))? {
			if path.file_name().is_some_and(|n| n == "high.json") {
				continue;
			}
			let Ok(text) = fs::read_to_string(&path) else {
				continue;
			};
			match serde_json::from_str::<SignedHead>(&text) {
				Ok(signed) => match signed.verify(&self.node) {
					Ok(()) => out.push(signed),
					Err(e) => warn!("Ignoring head {path:?}: {e}"),
				},
				Err(e) => warn!("Ignoring head {path:?}: {e}"),
			}
		}
		out.sort_by_key(|s| s.head.seq);
		Ok(out)
	}

	pub fn latest(&self, dataset: &str) -> PoolResult<Option<SignedHead>> {
		Ok(self.all(dataset)?.pop())
	}

	/// Verifies, refuses anything at or below the high-water, then persists.
	///
	/// The head file lands before the high-water file: a crash between them
	/// leaves a head that is simply re-acceptable, never a high-water
	/// pointing at a head that isn't there.
	pub fn accept(&self, signed: &SignedHead) -> PoolResult<()> {
		let dataset = &signed.head.dataset;
		Self::check_name(dataset)?;
		signed.verify(&self.node)?;
		let high = self.high_water(dataset)?;
		// Sequences are 1-based, so a fresh dataset's high-water of 0 refuses
		// nothing real and a head at 0 is refused as the nonsense it is.
		if signed.head.seq <= high.seq || signed.head.seq == 0 {
			return Err(PoolError::StaleSeq {
				have: high.seq,
				got: signed.head.seq,
			});
		}
		mkdir(&self.dir(dataset))?;
		write_json(&self.path_of(dataset, signed.head.seq), signed)?;
		write_json(&self.high_path(dataset), &HighWater {
			seq: signed.head.seq,
			epoch: signed.head.epoch,
		})
	}

	/// Drops a head the retention policy no longer keeps. The high-water
	/// never moves down with it — that's the whole point of a high-water.
	pub fn forget(&self, dataset: &str, seq: u64) -> PoolResult<()> {
		let path = self.path_of(dataset, seq);
		match fs::remove_file(&path) {
			Ok(()) => Ok(()),
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
			Err(e) => Err(PoolError::Io(format!("{path:?}: {e}"))),
		}
	}
}

/// `.part`-then-rename for the small JSON files too: heads are the one thing
/// a torn write would make unreadable.
fn write_json<T: Serialize>(path: &Path, value: &T) -> PoolResult<()> {
	let text = serde_json::to_string(value)
		.map_err(|e| PoolError::Format(format!("{path:?}: {e}")))?;
	let part = path.with_extension("part");
	fs::write(&part, text).map_err(|e| PoolError::Io(format!("{part:?}: {e}")))?;
	fs::rename(&part, path).map_err(|e| PoolError::Io(format!("{path:?}: {e}")))
}
