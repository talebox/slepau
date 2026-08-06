//! # pool — sealed, content-addressed, self-verifying storage
//!
//! One primitive under everything durable. Backups, releases, escrow and the
//! exit hatch are the same blobs in different places.
//!
//! ```text
//! plaintext ──zstd──▶ XChaCha20-Poly1305 ──▶ blob, address = blake3(ciphertext)
//!    │                    nonce = keyed-blake3(family_key, plaintext)
//!    └─FastCDC──▶ chunks ──▶ manifest (sealed) ──▶ head (signed by the node key)
//! ```
//!
//! ## On disk
//!
//! ```text
//! <POOL_FOLDER>/
//!   blobs/<aa>/<bb>/<address>        sealed chunks, manifests and artifacts
//!   heads/<dataset>/<seq>.json       signed heads, zero-padded seq
//!   heads/<dataset>/high.json        the seq high-water (+ the epoch byte)
//!   heads/release_<channel>/         a release channel, like any other dataset
//! <K_FAMILY>                         32 raw bytes, the symmetric sealing key
//! <K_NODE>                           32 raw bytes, the Ed25519 node key
//! <K_RELEASE_PUB>                    32 raw bytes, the release root's public half
//! ```
//!
//! The family and node keys are minted at pool open if absent and live
//! under `keys/` by default, which is gitignored — same convention as
//! auth's `K_SECRET`. The release root is not minted at pool open: a node
//! only ever needs the public half, and the secret is the publisher's.
//!
//! ## Environment
//!
//! | Var | Default | Meaning |
//! |---|---|---|
//! | `POOL_FOLDER` | `pool` | Where blobs and heads live |
//! | `K_FAMILY` | `keys/family.k` | The symmetric sealing key |
//! | `K_NODE` | `keys/node.k` | The node's Ed25519 signing key |
//! | `K_RELEASE` | `keys/release.k` | The release root's secret — publisher only |
//! | `K_RELEASE_PUB` | `keys/release.pub` | Its public half — every node |
//! | `K_APK_KEYSTORE` | `keys/apk-release.jks` | The Android signing keystore, escrowed and never read here |
//! | `K_APK_PASS` | `keys/apk-release.pass` | Its password, same story |
//! | `POOL_HOUSEHOLD` | `home` | This node's household, for `spread` |
//!
//! ## First seal on Pi-class hardware
//!
//! Sealing a multi-GB `MEDIA_FOLDER` must never look like a hang. Two things
//! make that the caller's choice rather than the pool's problem:
//!
//! - **Resumable by construction.** [`Store::put`] skips content the pool
//!   already holds, so a snapshot interrupted anywhere costs only what is
//!   left when it is retried.
//! - **[`Budget`]** caps how much *new* work one call does and paces the
//!   seal loop. Exhausting it returns [`PoolError::BudgetExhausted`] with
//!   the stats so far — a pause, not a failure; call again to continue.
//!
//! ## The way out
//!
//! [`exit`] is the exit hatch — `export` / `import` / `verify` / `drill`.
//! An archive is a pool folder with an `index.json`, so packing is a copy
//! and importing is the same copy backwards. [`exit::verify`] takes a path
//! and nothing else: no keys, no `Pool`, no `keys/` folder on the machine.
//!
//! ## The way in
//!
//! [`release`] is the update path — `publish` / `check` / `stage` /
//! `promote` / `rollback`. A release channel is a head like any other with
//! one difference: the **root** key signs the document, not the node key.
//! Artifacts are ordinary sealed blobs, so pulling one self-verifies
//! against its address before any signature is consulted, and the update
//! state machine is a library a supervisor calls rather than a daemon.
//!
//! [`escrow`] is object #0 — the family's keys under a *generated*
//! passphrase, argon2id with hostile parameters. It is stored as an
//! ordinary snapshot (so a head keeps GC off it and it rides every export)
//! and dropped at an archive's root in the clear, because a kit you can
//! only open with the keys it carries is not a kit.

use std::{
	collections::HashSet,
	env, fmt,
	path::{Path, PathBuf},
	thread,
	time::{Duration, SystemTime, UNIX_EPOCH},
};

use lazy_static::lazy_static;
use log::info;
use serde::{Deserialize, Serialize};

pub mod chunker;
pub mod cli;
pub mod escrow;
pub mod exit;
pub mod head;
pub mod release;
pub mod scrub;
pub mod seal;
pub mod store;
pub mod tree;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_escrow;
#[cfg(test)]
mod tests_exit;
#[cfg(test)]
mod tests_release;

use crate::{
	head::{
		Head, Heads, HighWater, Manifest, NodeKey, SignedHead, HEAD_FORMAT, MANIFEST_FORMAT,
	},
	scrub::{scrub, GcResult, GcSkipped, Retention, ScrubResult},
	seal::{Address, FamilyKey},
	store::Store,
};

lazy_static! {
	/// Where sealed blobs and heads live.
	pub static ref POOL_FOLDER: String = env::var("POOL_FOLDER").unwrap_or_else(|_| "pool".into());
	/// The symmetric sealing key, minted at pool open. Escrow object #0.
	pub static ref K_FAMILY: String = env::var("K_FAMILY").unwrap_or_else(|_| "keys/family.k".into());
	/// The node's Ed25519 signing key, minted at pool open. Heads sign with
	/// this and never with the root key.
	pub static ref K_NODE: String = env::var("K_NODE").unwrap_or_else(|_| "keys/node.k".into());
	/// The release root's Ed25519 **secret**, held by the publisher alone.
	/// Signs release channel heads and nothing else, ever.
	pub static ref K_RELEASE: String = env::var("K_RELEASE").unwrap_or_else(|_| "keys/release.k".into());
	/// Its public half — what a family node verifies releases with, and the
	/// only half that belongs on one.
	pub static ref K_RELEASE_PUB: String = env::var("K_RELEASE_PUB").unwrap_or_else(|_| "keys/release.pub".into());
	/// The Android signing keystore. `pool` never reads it; it is named here
	/// so the escrow ceremony carries it, because a recovery kit that rebuilds
	/// everything except the ability to ship a phone an update is not a kit.
	pub static ref K_APK_KEYSTORE: String = env::var("K_APK_KEYSTORE").unwrap_or_else(|_| "keys/apk-release.jks".into());
	/// The keystore's password, generated by `init_apk_keystore` and stored
	/// beside it. Escrowed for the same reason and in the same breath: a
	/// keystore whose password is gone is a keystore that is gone.
	pub static ref K_APK_PASS: String = env::var("K_APK_PASS").unwrap_or_else(|_| "keys/apk-release.pass".into());
	/// This node's household, the unit `Spread::Households` counts.
	pub static ref POOL_HOUSEHOLD: String = env::var("POOL_HOUSEHOLD").unwrap_or_else(|_| "home".into());
}

/// Grace windows and retention arithmetic are all in these.
pub const SECS_IN_DAY: u64 = 24 * 60 * 60;

pub type PoolResult<T> = Result<T, PoolError>;

/// Describes a handled pool error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum PoolError {
	Io(String),
	Format(String),
	Seal(&'static str),
	Signature(&'static str),
	NotFound(String),
	Corrupt(String),
	/// A whole thing was turned away, with the reason already written out
	/// for a human — an archive that doesn't verify, a kit whose heads a
	/// pool won't take. `Corrupt` names one blob; this names a decision.
	Refused(String),
	/// A head at or below the dataset's high-water. Sharp edge #3: a stale or
	/// malicious holder can delay a dataset, never rewind it.
	StaleSeq {
		have: u64,
		got: u64,
	},
	/// Old code never loads a snapshot from the future — it says so instead.
	FromTheFuture {
		what: &'static str,
		found: u32,
		understood: u32,
	},
	/// Not a failure: the [`Budget`] ran out. Everything sealed so far is in
	/// the store, so calling again resumes for the price of what's left.
	BudgetExhausted(SealStats),
}

impl fmt::Display for PoolError {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		match self {
			Self::Io(v) => write!(f, "io: {v}"),
			Self::Format(v) => write!(f, "format: {v}"),
			Self::Seal(v) => write!(f, "seal: {v}"),
			Self::Signature(v) => write!(f, "signature: {v}"),
			// Addresses and phrases both land here ("…head for 'chunk'"), so the
			// prefix has to read in front of either
			Self::NotFound(v) => write!(f, "not found: {v}"),
			Self::Corrupt(v) => write!(f, "blob {v} does not match its address"),
			Self::Refused(v) => write!(f, "{v}"),
			Self::StaleSeq { have, got } => {
				write!(f, "head seq {got} is not above the high-water {have}")
			},
			Self::FromTheFuture {
				what,
				found,
				understood,
			} => write!(
				f,
				"this {what} is format {found}, this build understands {understood} — upgrade first"
			),
			Self::BudgetExhausted(stats) => {
				write!(f, "seal budget spent after {} new chunks", stats.new_chunks)
			},
		}
	}
}
impl std::error::Error for PoolError {}

/// How many copies, spread how widely, kept how long.
///
/// The default is deliberately unsatisfiable on one box: `copies: 2` across
/// households is the promise, a pool of one is the amber. Shortfall is a
/// reported state — see [`Durability`] — never an error.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Policy {
	pub copies: usize,
	pub spread: Spread,
	pub keep: Retention,
}

impl Default for Policy {
	fn default() -> Self {
		Self {
			copies: 2,
			spread: Spread::Households,
			keep: Retention::default(),
		}
	}
}

/// What a "copy" has to be distinct in.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Spread {
	/// Two copies in one house are one fire.
	#[default]
	Households,
	/// Distinct machines, same roof allowed.
	Nodes,
}

/// A placement candidate. Single-node the list is `[pool.self_node()]`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Node {
	#[serde(with = "hex::serde")]
	pub key: [u8; 32],
	pub household: String,
}

/// Where a blob actually ended up, and how far short of the policy that is.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Durability {
	pub address: Address,
	pub wanted: usize,
	pub copies: usize,
	pub households: usize,
	/// Hex node keys that hold it.
	pub placed: Vec<String>,
	/// `Some` renders amber. It is not an error.
	pub shortfall: Option<Shortfall>,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Shortfall {
	pub wanted: usize,
	pub have: usize,
	pub spread: Spread,
}

/// Caps and paces one seal call. `Budget::default()` is unlimited.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Budget {
	/// Stop after writing this many *new* sealed bytes.
	pub max_new_bytes: Option<u64>,
	/// Stop after writing this many *new* blobs.
	pub max_new_blobs: Option<usize>,
	/// Sleep this long after each newly written blob. Crude, but it is what
	/// keeps a Pi answering HTTP while it seals its first `MEDIA_FOLDER`.
	pub pace: Option<Duration>,
}

impl Budget {
	pub fn unlimited() -> Self { Self::default() }
	fn spent(&self, stats: &SealStats) -> bool {
		self.max_new_bytes.is_some_and(|v| stats.sealed_bytes >= v)
			|| self.max_new_blobs.is_some_and(|v| stats.new_chunks >= v)
	}
}

/// What one snapshot cost. Everything a `pool_seal` vreji record wants.
#[derive(Serialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct SealStats {
	pub chunks: usize,
	/// Chunks that weren't already in the store — the incremental cost.
	pub new_chunks: usize,
	pub plain_bytes: u64,
	/// Bytes actually written, i.e. of the new chunks only.
	pub sealed_bytes: u64,
	pub secs: u64,
}

/// The pool: a store, the family key that seals into it, and the node key
/// that signs its heads.
pub struct Pool {
	root: PathBuf,
	store: Store,
	heads: Heads,
	family: FamilyKey,
	node: NodeKey,
}

impl Pool {
	/// Opens (creating if needed) the pool at `POOL_FOLDER`, with the family
	/// and node keys at `K_FAMILY` / `K_NODE`.
	pub fn open() -> PoolResult<Self> {
		Self::open_at(
			POOL_FOLDER.as_str(),
			Path::new(K_FAMILY.as_str()),
			Path::new(K_NODE.as_str()),
		)
	}

	/// `open` with explicit paths — what tests and the CLI's `--pool` use.
	pub fn open_at(
		root: impl Into<PathBuf>,
		family: &Path,
		node: &Path,
	) -> PoolResult<Self> {
		let root = root.into();
		store::mkdir(&root)?;
		let family = FamilyKey::load_or_mint(family)?;
		let node = NodeKey::load_or_mint(node)?;
		let store = Store::new(&root)?;
		let heads = Heads::new(&root, node.public())?;
		let swept = store.sweep_partials()?;
		if swept > 0 {
			info!("Reaped {swept} partial blob(s) left by a crash.");
		}
		Ok(Self {
			root,
			store,
			heads,
			family,
			node,
		})
	}

	pub fn root(&self) -> &Path { &self.root }
	pub fn store(&self) -> &Store { &self.store }
	pub fn heads(&self) -> &Heads { &self.heads }
	pub fn node_public(&self) -> [u8; 32] { self.node.public() }

	/// This node as a placement candidate.
	pub fn self_node(&self) -> Node {
		Node {
			key: self.node_public(),
			household: POOL_HOUSEHOLD.clone(),
		}
	}

	/// Seals one plaintext into the pool and returns its address.
	pub fn put_sealed(&self, plain: &[u8]) -> PoolResult<Address> {
		self.store.put(&self.family.seal(plain)?)
	}

	/// Fetches, verifies and unseals one blob.
	pub fn get_sealed(&self, address: &Address) -> PoolResult<Vec<u8>> {
		self.family.unseal(&self.store.get(address)?)
	}

	/// The dataset's high-water — what durable-ack compares against.
	pub fn high_water(&self, dataset: &str) -> PoolResult<HighWater> {
		self.heads.high_water(dataset)
	}

	/// The highest *verified* head for a dataset, which is what recovery uses.
	pub fn latest_head(&self, dataset: &str) -> PoolResult<Option<SignedHead>> {
		self.heads.latest(dataset)
	}

	pub fn datasets(&self) -> PoolResult<Vec<String>> { self.heads.datasets() }

	/// Chunk → seal → manifest → head. The one call `backup_service` makes.
	///
	/// Chunks already in the store are counted and skipped, so a re-seal of a
	/// barely-changed dataset writes O(edit) bytes, and an interrupted seal
	/// resumes for the price of what's left.
	pub fn snapshot(
		&self,
		dataset: &str,
		plain: &[u8],
		budget: &Budget,
	) -> PoolResult<(SignedHead, SealStats)> {
		Heads::check_name(dataset)?;
		let mut stats = SealStats {
			plain_bytes: plain.len() as u64,
			secs: now_secs(),
			..Default::default()
		};
		let cuts = chunker::cut(plain);
		let total = cuts.len();
		let mut chunks = vec![];
		for (i, range) in cuts.into_iter().enumerate() {
			let sealed = self.family.seal(&plain[range])?;
			let address = Address::of(&sealed);
			stats.chunks += 1;
			if !self.store.has(&address) {
				self.store.put(&sealed)?;
				stats.new_chunks += 1;
				stats.sealed_bytes += sealed.len() as u64;
				if let Some(pace) = budget.pace {
					thread::sleep(pace);
				}
			}
			chunks.push(address);
			// Only a pause if there is anything left to pause for: a budget that
			// runs out on the very last chunk has done the whole job
			if budget.spent(&stats) && i + 1 < total {
				return Err(PoolError::BudgetExhausted(stats));
			}
		}

		let manifest = Manifest {
			format: MANIFEST_FORMAT,
			chunker: chunker::CHUNKER_VERSION,
			len: plain.len() as u64,
			chunks,
		};
		let manifest = self.put_sealed(
			&serde_json::to_vec(&manifest)
				.map_err(|e| PoolError::Format(format!("manifest: {e}")))?,
		)?;

		let seq = self.heads.high_water(dataset)?.seq + 1;
		let signed = self.node.sign(Head {
			format: HEAD_FORMAT,
			dataset: dataset.into(),
			manifest,
			seq,
			secs: now_secs(),
			epoch: 0,
		});
		self.heads.accept(&signed)?;
		Ok((signed, stats))
	}

	/// Recovery: the highest verified head for `dataset`, reassembled.
	pub fn restore(&self, dataset: &str) -> PoolResult<Vec<u8>> {
		let head = self
			.latest_head(dataset)?
			.ok_or_else(|| PoolError::NotFound(format!("head for '{dataset}'")))?;
		self.restore_head(&head)
	}

	/// Head → manifest → chunks → plaintext, verifying the signature, the
	/// formats and every byte's address along the way.
	pub fn restore_head(&self, signed: &SignedHead) -> PoolResult<Vec<u8>> {
		signed.verify(&self.node_public())?;
		let manifest = self.manifest_of(signed)?;
		let mut out = Vec::with_capacity(manifest.len as usize);
		for address in &manifest.chunks {
			out.extend_from_slice(&self.get_sealed(address)?);
		}
		if out.len() as u64 != manifest.len {
			return Err(PoolError::Corrupt(format!(
				"{} reassembled to {} bytes, manifest says {}",
				signed.head.manifest,
				out.len(),
				manifest.len
			)));
		}
		Ok(out)
	}

	/// The manifest a head points at. Export's mark-and-pack starts here.
	pub fn manifest_of(&self, signed: &SignedHead) -> PoolResult<Manifest> {
		let bytes = self.get_sealed(&signed.head.manifest)?;
		let manifest: Manifest = serde_json::from_slice(&bytes)
			.map_err(|e| PoolError::Format(format!("manifest: {e}")))?;
		if manifest.format > MANIFEST_FORMAT {
			return Err(PoolError::FromTheFuture {
				what: "manifest",
				found: manifest.format,
				understood: MANIFEST_FORMAT,
			});
		}
		Ok(manifest)
	}

	/// Every blob a head reaches: its manifest and every chunk in it. What GC
	/// marks with and what an export packs.
	///
	/// A release head reaches one thing more — the artifact blobs its
	/// document names, which are whole sealed blobs rather than chunks of it.
	/// Every other dataset answers that question with an empty list for the
	/// price of a string comparison. See [`Pool::release_artifacts`].
	pub fn blobs_of(&self, signed: &SignedHead) -> PoolResult<Vec<Address>> {
		let mut out = vec![signed.head.manifest];
		out.extend(self.manifest_of(signed)?.chunks);
		out.extend(self.release_artifacts(signed)?);
		Ok(out)
	}

	/// Claims a blob against a placement policy.
	///
	/// A dedup hit is a claim, not a shortcut: referencing content the pool
	/// already holds still comes through here, because that is what records
	/// the second reference's durability expectations.
	///
	/// Single-node, `nodes` is `[self_node()]`, `copies` comes back 1 and the
	/// shortfall is reported. Chapter 3 slots rendezvous placement into
	/// [`Self::rank`] and real replication into [`Self::place`]; this
	/// signature does not move.
	pub fn ensure_durable(
		&self,
		address: &Address,
		policy: &Policy,
		nodes: &[Node],
	) -> PoolResult<Durability> {
		let mut placed: Vec<&Node> = vec![];
		for node in self.rank(address, nodes) {
			if placed.len() >= policy.copies {
				break;
			}
			if self.place(address, node)? {
				placed.push(node);
			}
		}
		let households: HashSet<&str> = placed.iter().map(|n| n.household.as_str()).collect();
		let have = match policy.spread {
			Spread::Households => households.len(),
			Spread::Nodes => placed.len(),
		};
		Ok(Durability {
			address: *address,
			wanted: policy.copies,
			copies: placed.len(),
			households: households.len(),
			placed: placed.iter().map(|n| hex::encode(n.key)).collect(),
			shortfall: (have < policy.copies).then_some(Shortfall {
				wanted: policy.copies,
				have,
				spread: policy.spread,
			}),
		})
	}

	/// Placement order. Today: self first, then the caller's order — with one
	/// node there is nothing to choose. Chapter 3 replaces this body with
	/// rendezvous hashing (`score = blake3(address ‖ node.key)`, descending)
	/// and no caller notices.
	fn rank<'a>(&self, _address: &Address, nodes: &'a [Node]) -> Vec<&'a Node> {
		let me = self.node_public();
		let (mine, theirs): (Vec<&Node>, Vec<&Node>) =
			nodes.iter().partition(|n| n.key == me);
		mine.into_iter().chain(theirs).collect()
	}

	/// Puts one copy on one node. Remote nodes are chapter 3: there is no
	/// wire yet, so they simply don't hold it and the shortfall says so.
	fn place(&self, address: &Address, node: &Node) -> PoolResult<bool> {
		if node.key != self.node_public() {
			return Ok(false);
		}
		if !self.store.has(address) {
			return Err(PoolError::NotFound(address.to_string()));
		}
		Ok(true)
	}

	/// Re-hashes every blob. No keys needed, which is the point.
	pub fn scrub(&self) -> PoolResult<ScrubResult> { scrub(&self.store) }

	/// Retention, then mark-from-heads, then sweep — behind the freshness
	/// gate.
	///
	/// Nothing is deleted while any dataset's newest head is older than
	/// `grace_secs` ([`scrub::GC_GRACE_SECS`] is the sane default): a wedged owner
	/// must not have its history reaped while it can't speak for itself.
	/// Blobs younger than the grace window survive too, so a snapshot in
	/// flight can't be swept out from under itself.
	pub fn gc(&self, policy: &Policy, grace_secs: u64) -> PoolResult<GcResult> {
		let now = now_secs();
		let mut result = GcResult::default();
		let datasets = self.datasets()?;

		// The gate first: one stale head and this whole pass is a no-op
		let mut all: Vec<(String, Vec<SignedHead>)> = vec![];
		for dataset in datasets {
			let heads = self.heads.all(&dataset)?;
			let age = heads.last().map(|s| now.saturating_sub(s.head.secs));
			if age.is_none_or(|age| age > grace_secs) {
				result.skipped = Some(GcSkipped {
					dataset,
					head_age_secs: age,
					grace_secs,
				});
				return Ok(result);
			}
			all.push((dataset, heads));
		}

		// Retention decides which heads survive; the high-water never moves
		let mut keep: Vec<SignedHead> = vec![];
		for (dataset, heads) in all {
			let ages: Vec<(u64, u64)> =
				heads.iter().map(|s| (s.head.seq, s.head.secs)).collect();
			let kept = policy.keep.select(&ages);
			for signed in heads {
				if kept.contains(&signed.head.seq) {
					keep.push(signed);
				} else {
					self.heads.forget(&dataset, signed.head.seq)?;
					result.heads_dropped += 1;
				}
			}
		}
		result.heads_kept = keep.len();

		// Mark. A manifest we can't read means an incomplete mark set, and an
		// incomplete mark set must never authorize a sweep — so this errors.
		let mut marked: HashSet<Address> = HashSet::new();
		for signed in &keep {
			marked.extend(self.blobs_of(signed)?);
		}
		result.marked = marked.len();

		// Sweep
		for address in self.store.addresses()? {
			if marked.contains(&address) {
				continue;
			}
			let young = self
				.store
				.modified_secs(&address)
				.is_some_and(|secs| now.saturating_sub(secs) < grace_secs);
			if young {
				continue;
			}
			result.bytes_freed += self.store.size_of(&address).unwrap_or(0);
			self.store.delete(&address)?;
			result.swept += 1;
		}
		Ok(result)
	}
}

/// Seconds since the UNIX epoch. `common` has one of these too, but `pool`
/// deliberately depends on nothing of ours — `common` depends on `pool`.
pub fn now_secs() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.expect("Before UNIX_EPOCH?")
		.as_secs()
}
