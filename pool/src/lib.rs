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
//!   heal.json                        blobs seen short, and since when
//!   enrolled.json                    every node a record ever enrolled here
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
//! | `K_FAMILY` | `keys/family.k` | The symmetric sealing key — everything but `release_*`, which is sealed under a public dataset-derived key ([`release::release_sealer`]) |
//! | `K_NODE` | `keys/node.k` | The node's Ed25519 signing key |
//! | `K_RELEASE` | `keys/release.k` | The release root's secret — publisher only |
//! | `K_RELEASE_PUB` | `keys/release.pub` | Its public half — every node |
//! | `K_APK_KEYSTORE` | `keys/apk-release.jks` | The Android signing keystore, escrowed and never read here |
//! | `K_APK_PASS` | `keys/apk-release.pass` | Its password, same story |
//! | `POOL_HOUSEHOLD` | `home` | This node's household, for placement and `facts` |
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
//! - **The crypto is asked for last.** A chunk this process has sealed
//!   before is at an address it can name without compressing anything
//!   ([`SealCache`]), so a re-seal of a barely-changed dataset costs a CDC
//!   scan and one keyed hash per chunk instead of zstd+AEAD over all of it.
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
	collections::{BTreeMap, BTreeSet, HashSet},
	env, fmt,
	io::{self, Read},
	path::{Path, PathBuf},
	sync::{
		Arc, OnceLock, RwLock, RwLockReadGuard,
		atomic::{AtomicBool, AtomicU64, Ordering},
	},
	thread,
	time::{Duration, SystemTime, UNIX_EPOCH},
};

use lazy_static::lazy_static;
use log::{info, warn};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

pub mod canon;
pub mod chunker;
pub mod cli;
pub mod escrow;
pub mod exit;
pub mod head;
pub mod prompt;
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
mod tests_place;
#[cfg(test)]
mod tests_release;

use crate::{
	head::{
		Applied, HEAD_FORMAT, Head, HeadFiles, Heads, HighWater, MANIFEST_FORMAT, Manifest,
		NodeKey, SignedHead,
	},
	scrub::{
		GcResult, GcSkipped, HEAL_FILE, HealLedger, HealOpts, HealResult, Retention,
		ScrubResult, scrub,
	},
	seal::{Address, FamilyKey},
	store::{DirLock, Store},
};

lazy_static! {
	/// Where sealed blobs and heads live.
	pub static ref POOL_FOLDER: String =
		env::var("POOL_FOLDER").unwrap_or_else(|_| default_pool_folder());
	/// The symmetric sealing key, minted at pool open. Escrow object #0.
	pub static ref K_FAMILY: String = env::var("K_FAMILY").unwrap_or_else(|_| "keys/family.k".into());
	/// The node's Ed25519 signing key, minted at pool open. Heads sign with
	/// this and never with the root key.
	pub static ref K_NODE: String = env::var("K_NODE").unwrap_or_else(|_| "keys/node.k".into());
	/// The **family root's** Ed25519 secret — what signs the record
	/// (`common::federation`). Minted at first boot on the founding node and
	/// escrowed with everything else; it never travels, and a node that
	/// doesn't hold it simply can't sign a doc, which is the whole point.
	///
	/// Distinct from [`K_RELEASE`], which is the *publisher's*: one says
	/// "this is our federation", the other says "this is a Talebox release".
	pub static ref K_ROOT: String = env::var("K_ROOT").unwrap_or_else(|_| "keys/root.k".into());
	/// Its public half — what every node verifies the doc with, and the only
	/// half that belongs on a node that isn't root-tier.
	pub static ref K_ROOT_PUB: String = env::var("K_ROOT_PUB").unwrap_or_else(|_| "keys/root.pub".into());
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
	/// The keystore's password, generated by `app keystore` (`scripts/app.nu`)
	/// and stored beside it. Escrowed for the same reason and in the same
	/// breath: a keystore whose password is gone is a keystore that is gone.
	pub static ref K_APK_PASS: String = env::var("K_APK_PASS").unwrap_or_else(|_| "keys/apk-release.pass".into());
	/// This node's household — the unit a width counts. Two copies in one
	/// house are one fire.
	pub static ref POOL_HOUSEHOLD: String = env::var("POOL_HOUSEHOLD").unwrap_or_else(|_| "home".into());
}

/// Where a pool lands when `POOL_FOLDER` is unset: the bare folder, beside
/// whoever started the process. This crate's own answer — it is used by tools
/// that have no box to sit beside.
///
/// **`common::utils`'s default is deliberately the other one** (beside the
/// unscoped `DB_PATH`, `.tmp/chunk_pool` rather than a bare `pool` in whatever
/// directory a `run_*` script started from). One env name with two defaults is
/// a name with two answers, so both are pinned together in
/// `common::utils::tests::a_pool_lands_beside_the_db_it_seals`.
pub fn default_pool_folder() -> String { "pool".into() }

/// The family's standard keyring — what `escrow seal` carries when nobody
/// names secrets, and what first boot escrows. One list, one place, because
/// a kit that rebuilds the estate but not the ability to ship the family a
/// new binary is half a kit; auth's pair (`K_SECRET`, `K_PUBLIC`) comes
/// from the environment both ends already share.
///
/// `(name, path)` pairs; the name is the filename the kit stores it under.
/// Paths that don't exist are still listed — the caller decides whether
/// absent is skippable (a kit takes what's there) or fatal (a ceremony).
///
/// A kit is held by the publisher, so it carries the publisher's half,
/// `K_RELEASE` — but a family node holds only `release.pub`
/// (`docs/talebox_recovery.md`: the secret "does not belong on a family
/// node"). The two are listed here because the *ceremony* decides, not this
/// list.
pub fn default_keyring(family: &Path, node: &Path) -> Vec<(String, PathBuf)> {
	let paths: Vec<PathBuf> = vec![
		env::var("K_SECRET")
			.unwrap_or_else(|_| "keys/secret.k".into())
			.into(),
		env::var("K_PUBLIC")
			.unwrap_or_else(|_| "keys/public.k".into())
			.into(),
		family.into(),
		node.into(),
		K_ROOT.as_str().into(),
		K_ROOT_PUB.as_str().into(),
		K_RELEASE.as_str().into(),
		K_RELEASE_PUB.as_str().into(),
		K_APK_KEYSTORE.as_str().into(),
		K_APK_PASS.as_str().into(),
	];
	paths
		.into_iter()
		.filter_map(|path| {
			let name = path.file_name()?.to_str()?.to_string();
			Some((name, path))
		})
		.collect()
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

impl PoolError {
	/// Rides a [`std::io`] boundary without flattening into a string — the
	/// streaming paths ([`RestoreReader`], [`tree::TreeReader`]) speak
	/// [`io::Read`], and their callers want the [`PoolError`] back.
	pub fn into_io(self) -> io::Error { io::Error::other(self) }

	/// The way back: the [`PoolError`] that [`Self::into_io`] wrapped, or a
	/// genuine I/O error as [`PoolError::Io`].
	pub fn from_io(err: io::Error) -> Self {
		match err.downcast::<PoolError>() {
			Ok(e) => e,
			Err(err) => PoolError::Io(err.to_string()),
		}
	}
}

/// How widely facts replicate or blobs are placed, counted in households.
///
/// `Count(n)` is at least n distinct households; `Everywhere` is every
/// household the candidate list names; `Writer` is the one box the dataset's
/// `write` names. A count is always households, never machines — see
/// [`crate::rendezvous`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
	/// Every distinct household among the candidates.
	Everywhere,
	/// The one box named by the dataset's `write`.
	Writer,
	/// At least this many distinct households.
	Count(usize),
}

impl Default for Width {
	/// Two households is the promise, so a pool of one is the amber.
	fn default() -> Self { Self::Count(2) }
}

impl Width {
	/// How many distinct households this asks for, over these candidates.
	pub fn wanted(&self, nodes: &[Node]) -> usize {
		match self {
			Self::Count(n) => *n,
			Self::Writer => 1,
			Self::Everywhere => nodes
				.iter()
				.map(|n| n.household.as_str())
				.collect::<BTreeSet<_>>()
				.len(),
		}
	}
}

impl Serialize for Width {
	fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
		match self {
			Self::Everywhere => s.serialize_str("everywhere"),
			Self::Writer => s.serialize_str("writer"),
			Self::Count(n) => s.serialize_u64(*n as u64),
		}
	}
}

impl<'de> Deserialize<'de> for Width {
	/// Hand-rolled rather than an untagged enum: TOML must emit `blobs = 2`
	/// and `blobs = "everywhere"`, and an untagged enum round-trips through
	/// `toml` badly enough that the integer case is a coin flip.
	fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
		struct V;
		impl de::Visitor<'_> for V {
			type Value = Width;
			fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
				f.write_str("a household count, \"everywhere\" or \"writer\"")
			}
			fn visit_u64<E: de::Error>(self, n: u64) -> Result<Width, E> {
				Ok(Width::Count(n as usize))
			}
			fn visit_i64<E: de::Error>(self, n: i64) -> Result<Width, E> {
				if n < 0 {
					return Err(E::custom("a household count cannot be negative"));
				}
				Ok(Width::Count(n as usize))
			}
			fn visit_str<E: de::Error>(self, v: &str) -> Result<Width, E> {
				match v {
					"everywhere" => Ok(Width::Everywhere),
					"writer" => Ok(Width::Writer),
					_ => Err(E::custom(format!(
						"'{v}' is not a width \u{2014} \"everywhere\", \"writer\" or a count"
					))),
				}
			}
			fn visit_string<E: de::Error>(self, v: String) -> Result<Width, E> {
				self.visit_str(&v)
			}
		}
		d.deserialize_any(V)
	}
}

/// How widely bytes are placed, and how long seals are kept.
///
/// The default `blobs` is deliberately unsatisfiable on one box: two
/// households is the promise, a pool of one is the amber. Shortfall is a
/// reported state — see [`Durability`] — never an error.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
#[derive(Default)]
pub struct Policy {
	pub blobs: Width,
	pub history: Retention,
}

/// A placement candidate. Single-node the list is `[pool.self_node()]`;
/// federated it is `Doc::placement_nodes()`, which is where mobile boxes
/// get left out (pins hold, never count).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Node {
	#[serde(with = "hex::serde")]
	pub key: [u8; 32],
	pub household: String,
	/// Relative share of the address space, for weighted rendezvous. A box
	/// with twice the disk carries twice the blobs; `0` opts out of new
	/// placement entirely without leaving the doc (a box being drained).
	#[serde(default = "one")]
	pub share: u32,
}

fn one() -> u32 { 1 }

impl Node {
	/// The plain, unweighted candidate — what single-node callers and tests
	/// build.
	pub fn new(key: [u8; 32], household: impl Into<String>) -> Self {
		Self {
			key,
			household: household.into(),
			share: 1,
		}
	}
}

/// Weighted rendezvous (highest-random-weight) hashing over a node list.
///
/// `score = blake3("talebox-place-v1" ‖ address ‖ node.key)` read as a
/// fraction in (0,1), then `-weight / ln(fraction)` — the standard weighted
/// HRW draw. Every node computes the same order for the same address with
/// no coordinator, and adding or removing one node from a doc of `N` moves
/// only ~1/N of the addresses. That last property is the entire reason this
/// is rendezvous and not "sort by hash of the node": a doc edit must not
/// re-place the world.
///
/// Ties (identical scores, which floats make possible) break on the key, so
/// the order is total and reproducible across machines.
pub fn rendezvous<'a>(address: &Address, nodes: &'a [Node]) -> Vec<&'a Node> {
	let mut scored: Vec<(f64, &Node)> = nodes
		.iter()
		.filter(|n| n.share > 0)
		.map(|n| (draw(address, n), n))
		.collect();
	scored.sort_by(|a, b| {
		b.0
			.partial_cmp(&a.0)
			.unwrap_or(std::cmp::Ordering::Equal)
			.then_with(|| a.1.key.cmp(&b.1.key))
	});
	scored.into_iter().map(|(_, n)| n).collect()
}

/// One node's draw for one address. Split out so the fixture test can pin
/// the arithmetic rather than only the resulting order.
fn draw(address: &Address, node: &Node) -> f64 {
	let mut hasher = blake3::Hasher::new();
	hasher.update(b"talebox-place-v1");
	hasher.update(address.as_bytes());
	hasher.update(&node.key);
	let mut bytes = [0u8; 8];
	bytes.copy_from_slice(&hasher.finalize().as_bytes()[..8]);
	// Map into (0,1): never 0 (ln(0) is -inf). At f64 precision the top
	// ~2^11 hash values still round to 1.0 and score -inf — deterministic on
	// every machine (the order stays total, the node just sorts last for
	// ~2⁻⁵³ of addresses), so it's a wrinkle, not a bug. Changing the
	// arithmetic now would migrate every pinned placement; not worth it.
	let fraction = (u64::from_le_bytes(bytes) as f64 + 1.0) / (u64::MAX as f64 + 2.0);
	-(node.share as f64) / fraction.ln()
}

/// How a copy reaches a node that isn't this one.
///
/// The pool decides *where* a blob belongs ([`rendezvous`]) and *whether* it
/// is there ([`Pool::heal`]); it deliberately has no idea what a wire is. A
/// federated build hands it one of these; a solo node never does, and gets
/// [`NoWire`] — which is byte-for-byte the behaviour a pool of one had
/// before this trait existed.
///
/// **Blobs never ride the control plane.** An implementation is expected to
/// send the holder a *claim* — "you are a holder of this address" — and let
/// the holder pull the bytes over HTTP from a node that has them. That is
/// not a performance choice: the address is `blake3` of the ciphertext, so a
/// holder verifies every byte it stores against the name it was given, which
/// is exactly what lets a keyless blind holder be trusted with content it
/// cannot read. A blob pushed down a signalling channel arrives vouched for
/// by the sender instead of by itself, and that is the property worth
/// keeping.
pub trait Placer: Send + Sync {
	/// Ask `node` to hold `address`. `Ok(true)` means it does now.
	fn place(&self, address: &Address, node: &Node) -> PoolResult<bool>;
	/// Does `node` already hold it? Used by scrub/heal to count copies
	/// without asking for a copy.
	fn holds(&self, address: &Address, node: &Node) -> PoolResult<bool>;
	/// The same census, many addresses to one node in one call. Heal is a
	/// round trip per (blob, node) through [`Placer::holds`], and its cost
	/// scales with the pool — a wire that can answer a list should override
	/// this before the one-at-a-time shape calcifies into a protocol. The
	/// default loops the scalar: same answers, same order, so overriding it
	/// is a performance decision and never a behaviour one.
	fn holds_batch(&self, addresses: &[Address], node: &Node) -> PoolResult<Vec<bool>> {
		addresses
			.iter()
			.map(|address| self.holds(address, node))
			.collect()
	}
}

/// The placer a pool has until something gives it a real one: every foreign
/// node answers "no", to both questions.
///
/// Answering `false` rather than pretending is the whole contract. A pool of
/// one that claimed a cousin's box held a copy would report green and lose
/// the album; reporting short is the amber the shortfall exists to raise.
pub struct NoWire;

impl Placer for NoWire {
	fn place(&self, _address: &Address, _node: &Node) -> PoolResult<bool> { Ok(false) }
	fn holds(&self, _address: &Address, _node: &Node) -> PoolResult<bool> { Ok(false) }
}

/// Blobs a caller keeps alive that no head reaches.
///
/// A pool's marks come from heads: every manifest a signed head names, and
/// every chunk in it. A service can hold live originals outside that
/// shape — kurji seals each upload with [`Pool::seal_file`] and names the
/// manifest on its own record, with no head anywhere — and without a
/// source those bytes look unreachable to [`Pool::gc`] and absent to
/// [`exit::export`]. This is the seam that says "mine; keep them".
///
/// A mark is a **sealed manifest's address**, and expansion is the pool's
/// ([`Pool::expand_marks`]): the manifest and every chunk it names. An
/// error is a *partial* mark set, and no caller may delete on one —
/// [`Pool::gc`] freezes the sweep exactly as it does for an owner
/// manifest that won't read.
///
/// One per pool ([`Pool::set_mark_source`]), beside the wire: two sources
/// over one store is two answers to "what must not be swept", and the
/// pool cannot union opinions it was never taught to weigh.
pub trait MarkSource: Send + Sync {
	/// Every sealed manifest this source holds. Called from the sweep and
	/// from export, never from the request path.
	fn marks(&self) -> PoolResult<Vec<Address>>;
}

/// Where a blob actually ended up, and how far short of the policy that is.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Durability {
	pub address: Address,
	/// Households the policy asked for.
	pub wanted: usize,
	/// Machines that took a copy.
	pub copies: usize,
	/// Distinct households among them.
	pub households: usize,
	/// Hex box keys that hold it.
	pub placed: Vec<String>,
	/// `Some` renders amber. It is not an error.
	pub shortfall: Option<Shortfall>,
}

/// How short, counted in households — the unit a width asks in.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Shortfall {
	pub wanted: usize,
	pub have: usize,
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
	/// When the pass began — a timestamp, not a duration.
	pub started_secs: u64,
}

/// How many plaintext chunks [`SealCache`] remembers before it forgets
/// all of them. At 64 B a row that is ~70 MB in the worst case and a
/// corpus of 64 GB to get there — a family pool reaches a few thousand.
/// Clearing wholesale rather than evicting the oldest is deliberate: an
/// LRU here is bookkeeping on the hot path to defend a bound nobody has
/// ever approached, and a cleared cache costs one seal's crypto to
/// re-warm.
const SEAL_CACHE_MAX: usize = 1_000_000;

/// **Ask before encrypting** (docs/ram.md, S3): the addresses this
/// process has already seen the sealer produce, by plaintext.
///
/// `snapshot_chunks` used to run zstd+AEAD over every chunk *before*
/// asking the store whether it already had the blob — 12 s of CPU to
/// write 0 bytes on a re-seal that changed one record. The crypto makes
/// the shortcut sound rather than clever: the nonce is
/// `keyed-blake3(family_key, plaintext)` ([`FamilyKey::plain_key`]), so
/// the ciphertext, and therefore the address, is a pure function of
/// (key, plaintext, zstd version). A plaintext this process has sealed
/// before lands on the same address it landed on before.
///
/// **In-process only, never persisted.** A restart re-warms on the first
/// seal, which is also what makes a zstd bump harmless: a version that
/// re-cuts the compressed stream cannot survive a restart into a lie
/// about an address it no longer produces.
#[derive(Default)]
struct SealCache {
	/// Which family key the rows below were sealed under. A pool that
	/// takes its household's key ([`Pool::take_family_key`]) is a
	/// different world with different addresses, and these rows go.
	key_id: [u8; 32],
	seen: std::collections::HashMap<[u8; 32], Address>,
}

/// The pool: a store, the family key that seals into it, and the node key
/// that signs its heads.
pub struct Pool {
	root: PathBuf,
	store: Store,
	heads: Heads,
	/// The plaintext → address shortcut, and the count of chunks that
	/// missed it. See [`SealCache`]; the count is what
	/// `a_re_seal_only_encrypts_what_changed` reads.
	seal_cache: RwLock<SealCache>,
	chunks_encrypted: AtomicU64,
	/// The key everything is sealed under. Behind a lock because it changes
	/// exactly once in a pool's life: a joiner boots on a key it minted and
	/// takes the household's off the wire ([`Pool::take_family_key`]). A
	/// read per seal, never contended.
	family: RwLock<FamilyKey>,
	/// Where `family` lives on disk — [`Pool::take_family_key`] writes there.
	family_path: PathBuf,
	/// The key this pool sealed under before it took the household's, kept
	/// for unsealing only ([`retired_key_path`]). Nothing is sealed under it
	/// again.
	retired: RwLock<Vec<FamilyKey>>,
	node: NodeKey,
	/// How a copy reaches a node that isn't this one. Unset is [`NoWire`]:
	/// a pool that was never handed a wire behaves exactly as it did before
	/// there was one to hand.
	///
	/// A [`OnceLock`] rather than a plain field because the pool is handed
	/// out as `&'static Pool` (`common::init::pool`), so there is never a
	/// `&mut` to set it through — the wire comes up after the pool does, and
	/// requiring `&mut` here would mean either a lock around the whole pool
	/// or a second `Pool` over the same folder. [`head::Heads::enroll`] took
	/// `&self` for exactly this reason and is the precedent followed here.
	/// Write-once: two wires over one pool is two answers to "who holds a
	/// copy", and a second `set_placer` is a caller bug, not a hand-over.
	placer: OnceLock<Arc<dyn Placer>>,
	/// The live blobs no head reaches ([`MarkSource`]). Unset is exactly
	/// the world before the trait existed: heads are the only marks. A
	/// [`OnceLock`] beside `placer`, for the same reason and with the same
	/// write-once rule — one service registers the records it holds, and a
	/// second registration is a caller bug, not a hand-over.
	mark_source: OnceLock<Arc<dyn MarkSource>>,
	/// Whether a record has been applied to this handle — any
	/// [`Pool::enroll`] since open. The boot-order fence [`Pool::gc`] reads:
	/// see there for why a doc on disk that nobody applied gates the sweep.
	placement_applied: AtomicBool,
	/// A hand between the sweep's first look at a blob and its delete —
	/// where the other process's `put` lands in the TOCTOU test.
	// The seam a test installs: a boxed callback, spelled on the field.
	#[allow(
		clippy::type_complexity,
		reason = "the TOCTOU seam's boxed callback, spelled on the field a test hands it through"
	)]
	#[cfg(test)]
	sweep_seam: Option<Box<dyn Fn(&Address) + Send + Sync>>,
}

/// The record's filename under [`Pool::fed_dir`]. The doc is
/// `common::federation`'s to write and parse (`DOC_FILE` there is this
/// constant's twin — keep them equal); the pool knows only that its
/// existence means "somebody must [`Pool::enroll`] before gc may delete".
pub const FED_DOC_FILE: &str = "doc.json";

/// What [`Pool::take_family_key`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
	/// The key that arrived is the one already in force.
	Held,
	/// The household's key is in force; the one this box minted is retired.
	Replaced,
}

/// `<family.k>.retired` — where [`Pool::take_family_key`] keeps the key it
/// stopped sealing under. A retired key that isn't the one in force is
/// what makes a second swap a refusal.
pub fn retired_key_path(family: &Path) -> PathBuf {
	let name = family
		.file_name()
		.and_then(|n| n.to_str())
		.unwrap_or("family.k");
	family.with_file_name(format!("{name}.retired"))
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
	///
	/// A missing key is a first boot only while the pool is empty. A pool
	/// with blobs or heads and no key is a restore that forgot its keyring,
	/// and minting there is how an estate dies quietly: new blobs sealed
	/// under a key nothing else has, beside blobs nothing can read any more
	/// — or a fresh node key that can't believe the heads the old one
	/// signed, whose blobs gc then sweeps. Refused, so a human hears.
	pub fn open_at(
		root: impl Into<PathBuf>,
		family: &Path,
		node: &Path,
	) -> PoolResult<Self> {
		let root = root.into();
		store::mkdir(&root)?;
		let store = Store::new(&root)?;
		let family_path = family.to_path_buf();
		let retired = FamilyKey::load(&retired_key_path(family))?
			.into_iter()
			.collect();
		let family = match FamilyKey::load(family)? {
			Some(key) => key,
			None => {
				Self::first_boot_or_refuse(&root, &store, family)?;
				FamilyKey::load_or_mint(family)?
			},
		};
		let node = match NodeKey::load(node)? {
			Some(key) => key,
			None => {
				Self::first_boot_or_refuse(&root, &store, node)?;
				NodeKey::load_or_mint(node)?
			},
		};
		let heads = Heads::new(&root, node.public())?;
		// Blobs, heads and the small ledgers at the root: every atomic write
		// leaves a `.part` when it dies mid-flight
		let swept = store.sweep_partials()?
			+ Heads::sweep_partials(&root)?
			+ store::sweep_partials_in(&root, 0)?;
		if swept > 0 {
			info!("Reaped {swept} partial file(s) left by a crash.");
		}
		Ok(Self {
			root,
			store,
			heads,
			seal_cache: RwLock::new(SealCache {
				key_id: family.id(),
				..Default::default()
			}),
			chunks_encrypted: AtomicU64::new(0),
			family: RwLock::new(family),
			family_path,
			retired: RwLock::new(retired),
			node,
			placer: OnceLock::new(),
			mark_source: OnceLock::new(),
			placement_applied: AtomicBool::new(false),
			#[cfg(test)]
			sweep_seam: None,
		})
	}

	/// A handle whose sweep calls `seam` with each blob it is about to
	/// delete, after its look at the clock — the gap a `put` in the other
	/// process can land in.
	#[cfg(test)]
	pub(crate) fn with_sweep_seam(
		mut self,
		seam: impl Fn(&Address) + Send + Sync + 'static,
	) -> Self {
		self.sweep_seam = Some(Box::new(seam));
		self
	}

	/// `Ok` while the pool has no history yet; see [`Pool::open_at`].
	fn first_boot_or_refuse(root: &Path, store: &Store, key: &Path) -> PoolResult<()> {
		if !store.has_any()? && !Heads::any_on_disk(root)? {
			return Ok(());
		}
		Err(PoolError::Refused(format!(
			"{key:?} is missing, but the pool at {root:?} already has history. A new key \
			 would lose everything sealed under the old one \u{2014} put your keyring back \
			 first, or open your recovery kit."
		)))
	}

	/// Gives the pool a wire, at open time. See [`Placer`].
	pub fn with_placer(self, placer: Arc<dyn Placer>) -> Self {
		self.set_placer(placer);
		self
	}

	/// The same, later: the wire comes up after the pool does (the doc has
	/// to be read before there is anyone to dial), and a pool that refused
	/// to learn about it afterwards would force the whole node to be built
	/// in the wrong order.
	///
	/// `&self` and not `&mut self`: see the field's own comment. Setting it
	/// twice is ignored and logged rather than silently swapped, because the
	/// second wire would be a second answer to "who holds a copy".
	pub fn set_placer(&self, placer: Arc<dyn Placer>) {
		if self.placer.set(placer).is_err() {
			log::warn!(
				"This pool already has a placer; keeping the first. Two wires over \
				 one pool is two answers to who holds a copy."
			);
		}
	}

	/// Gives the pool its [`MarkSource`], at boot time — the records a
	/// service holds whose bytes no head reaches. See the trait for why
	/// write-once and `&self`.
	pub fn set_mark_source(&self, source: Arc<dyn MarkSource>) {
		if self.mark_source.set(source).is_err() {
			log::warn!(
				"This pool already has a mark source; keeping the first. Two sources \
				 over one store is two answers to what must not be swept."
			);
		}
	}

	pub fn root(&self) -> &Path { &self.root }
	pub fn store(&self) -> &Store { &self.store }
	pub fn heads(&self) -> &Heads { &self.heads }
	pub fn node_public(&self) -> [u8; 32] { self.node.public() }

	/// This node as a placement candidate.
	pub fn self_node(&self) -> Node {
		Node::new(self.node_public(), POOL_HOUSEHOLD.clone())
	}

	/// Trusts exactly these node keys' heads (plus this box's own) — the
	/// doc's enrolled set, applied on every doc delivery, replacing what any
	/// earlier doc said ([`Heads::enroll_exactly`]). Idempotent, and `&self`
	/// on purpose: a doc arrives long after every service took its shared
	/// handle on the pool.
	pub fn enroll(&self, keys: impl IntoIterator<Item = [u8; 32]>) {
		self.heads.enroll_exactly(keys);
		// A doc has been applied to this handle; [`Pool::gc`]'s boot-order
		// fence lifts.
		self.placement_applied.store(true, Ordering::Relaxed);
	}

	/// The doc's ownership facts, handed down as plain data — see
	/// [`Heads::bind_owners`]. Applied beside [`Pool::enroll`] on every doc
	/// delivery.
	pub fn bind_owners(
		&self,
		keys: BTreeMap<String, [u8; 32]>,
		overrides: BTreeMap<String, String>,
	) {
		self.heads.bind_owners(keys, overrides);
	}

	/// `<pool>/fed/` — where the record and the doc-epoch fence live,
	/// beside the high-waters they are the control-plane twin of. The
	/// directory is `pool`'s to name and `common::federation`'s to fill:
	/// `pool` has no business parsing a doc, and the doc has no business
	/// guessing where a pool keeps things.
	pub fn fed_dir(&self) -> PathBuf { self.root.join("fed") }

	/// `<pool>/heal.json` — the hysteresis ledger. See [`scrub::HEAL_FILE`].
	pub fn heal_ledger_path(&self) -> PathBuf { self.root.join(HEAL_FILE) }

	/// Seals one plaintext into the pool and returns its address.
	pub fn put_sealed(&self, plain: &[u8]) -> PoolResult<Address> {
		self.store.put(&self.family().seal(plain)?)
	}

	/// Fetches, verifies and unseals one blob.
	pub fn get_sealed(&self, address: &Address) -> PoolResult<Vec<u8>> {
		self.unseal_any(&self.store.get(address)?)
	}

	/// The dataset's sealer: the family key, except `release_*`, which is
	/// sealed under a public dataset-derived key so a kit lands on any box.
	/// See [`release::release_sealer`].
	pub(crate) fn seal_for(&self, dataset: &str, plain: &[u8]) -> PoolResult<Vec<u8>> {
		if crate::release::is_channel_dataset(dataset) {
			crate::release::release_sealer(dataset).seal(plain)
		} else {
			self.family().seal(plain)
		}
	}

	/// How many chunks this pool has actually compressed and encrypted
	/// since it opened — what [`SealCache`] exists to keep near zero on a
	/// re-seal. Manifests aren't counted: they are one blob per snapshot
	/// and they always pay.
	pub fn chunks_encrypted(&self) -> u64 { self.chunks_encrypted.load(Ordering::Relaxed) }

	/// **The address this chunk is already at, if this process knows it**
	/// (docs/ram.md, S3) — and the blob's clock touched on the way past,
	/// which is the only other thing the full path would have done.
	///
	/// `None` is "seal it properly", and it covers three cases that must
	/// not be told apart by a caller: a plaintext never seen, a family key
	/// that has moved since the row was written, and — the one worth
	/// spelling out — a remembered address whose blob **gc already swept**.
	/// [`Store::freshen`] answering `Ok(false)` is that last one: a cache
	/// hit whose bytes are gone is not a hit, and treating it as one would
	/// put an address in a manifest with nothing behind it.
	///
	/// Release datasets never come here at all: they seal under a
	/// dataset-derived key ([`Pool::seal_for`]), so the family key this
	/// cache is keyed by says nothing about their addresses.
	fn cached_address(&self, dataset: &str, plain: &[u8]) -> PoolResult<Option<Address>> {
		if crate::release::is_channel_dataset(dataset) {
			return Ok(None);
		}
		let key = self.family().plain_key(plain);
		let Some(address) = self
			.seal_cache
			.read()
			.unwrap_or_else(|e| e.into_inner())
			.seen
			.get(&key)
			.copied()
		else {
			return Ok(None);
		};
		if self.store.freshen(&address)? {
			return Ok(Some(address));
		}
		// Swept out from under us. Forget the row rather than asking the
		// filesystem about it again on every chunk of every future seal.
		self
			.seal_cache
			.write()
			.unwrap_or_else(|e| e.into_inner())
			.seen
			.remove(&key);
		Ok(None)
	}

	/// Remembers what a plaintext sealed to, so the next seal can skip the
	/// crypto. Cheap enough to do on every miss; see [`SEAL_CACHE_MAX`]
	/// for what happens when it fills.
	fn remember_address(&self, dataset: &str, plain: &[u8], address: Address) {
		if crate::release::is_channel_dataset(dataset) {
			return;
		}
		let key_id = self.family_key_id();
		let key = self.family().plain_key(plain);
		let mut cache = self.seal_cache.write().unwrap_or_else(|e| e.into_inner());
		if cache.key_id != key_id {
			cache.seen.clear();
			cache.key_id = key_id;
		}
		if cache.seen.len() >= SEAL_CACHE_MAX {
			cache.seen.clear();
		}
		cache.seen.insert(key, address);
	}

	/// Drops every remembered address — what a family-key change owes,
	/// since the rows predict ciphertext under a key this pool no longer
	/// seals with.
	fn forget_addresses(&self, key_id: [u8; 32]) {
		let mut cache = self.seal_cache.write().unwrap_or_else(|e| e.into_inner());
		cache.seen.clear();
		cache.key_id = key_id;
	}

	fn unseal_for(&self, dataset: &str, sealed: &[u8]) -> PoolResult<Vec<u8>> {
		if crate::release::is_channel_dataset(dataset) {
			crate::release::release_sealer(dataset).unseal(sealed)
		} else {
			self.unseal_any(sealed)
		}
	}

	/// The key in force, for a seal. Poison-tolerant: a `FamilyKey` is 32
	/// bytes swapped whole, so a panic elsewhere cannot leave it half
	/// written, and a pool that stopped sealing over somebody else's panic
	/// would be an outage with no cause.
	fn family(&self) -> RwLockReadGuard<'_, FamilyKey> {
		self.family.read().unwrap_or_else(|e| e.into_inner())
	}

	/// Unseals under the key in force, then under the key this pool retired
	/// — a blob sealed in the minute before the household's key arrived
	/// stays readable, so a head from that minute is still one to recover
	/// from.
	fn unseal_any(&self, sealed: &[u8]) -> PoolResult<Vec<u8>> {
		match self.family().unseal(sealed) {
			Err(PoolError::Seal(_)) => {
				let retired = self.retired.read().unwrap_or_else(|e| e.into_inner());
				for key in retired.iter() {
					if let Ok(plain) = key.unseal(sealed) {
						return Ok(plain);
					}
				}
				Err(PoolError::Seal("Decrypt failed (wrong key or tampering)"))
			},
			other => other,
		}
	}

	/// Which family key this pool seals under, as a fingerprint — what a
	/// beacon carries ([`FamilyKey::id`]).
	pub fn family_key_id(&self) -> [u8; 32] { self.family().id() }

	/// The family key sealed to `to`'s node key — what the pen hands a
	/// member over the wire. See [`FamilyKey::seal_for`]; `aad` is the
	/// wire's binding of sender, epoch and recipient.
	pub fn family_key_for(&self, to: &[u8; 32], aad: &[u8]) -> PoolResult<Vec<u8>> {
		self.family().seal_for(to, aad)
	}

	/// Takes the household's family key off the wire and seals under it
	/// from now on.
	///
	/// A joiner boots on a key it minted — [`Pool::open_at`] has to; there
	/// is nothing else to seal its first empty snapshots under — and the pen
	/// hands it the household's once the doc enrolls it. The minted key is
	/// **retired, not deleted** (`family.k.retired`, `0600`, beside the new
	/// one): the pool goes on unsealing under it, so a head signed in the
	/// minute before the key landed is still a head somebody can recover
	/// from. Both writes are `.part`-then-rename, the retired one first, so
	/// a crash between them leaves both keys on disk.
	///
	/// Once is the rule. A pool that already retired a key has *been* in a
	/// household and sealed real data under that household's key; a second,
	/// different key is a re-key nothing here asked for, and it is refused
	/// out loud rather than quietly rotating a family's estate under a key
	/// that arrived on a socket. The refusal says what to do. "Retired" is
	/// a retired key that *isn't* the one in force: a retired file holding
	/// the very key still in force is a swap that died between its two
	/// writes, and the next offer finishes it.
	pub fn take_family_key(&self, sealed: &[u8], aad: &[u8]) -> PoolResult<Installed> {
		let key = FamilyKey::unseal_for(&self.node, sealed, aad)?;
		let mut family = self.family.write().unwrap_or_else(|e| e.into_inner());
		if *family == key {
			return Ok(Installed::Held);
		}
		let retired_path = retired_key_path(&self.family_path);
		let swapped_before = self
			.retired
			.read()
			.unwrap_or_else(|e| e.into_inner())
			.iter()
			.any(|k| *k != *family);
		if swapped_before {
			return Err(PoolError::Refused(format!(
				"This box already took a household's family key once (the key it minted \
				 is at {retired_path:?}) and has been sealing under it since. A different \
				 one just arrived over the wire, and swapping now would put this box's data \
				 under a key its family doesn't hold \u{2014} not swapping. If this box \
				 should be in a different household, start it fresh and join again; if the \
				 household's key really changed, put it at {:?} by hand.",
				self.family_path
			)));
		}
		seal::write_key(&retired_path, family.bytes())?;
		seal::write_key(&self.family_path, key.bytes())?;
		// Everything the seal cache remembers was an address under the key
		// being replaced (docs/ram.md, S3) — a different world, and one a
		// stale row would predict wrong addresses in.
		self.forget_addresses(key.id());
		let minted = std::mem::replace(&mut *family, key);
		let mut retired = self.retired.write().unwrap_or_else(|e| e.into_inner());
		if !retired.contains(&minted) {
			retired.push(minted);
		}
		Ok(Installed::Replaced)
	}

	/// [`Pool::get_sealed`], under the key the dataset actually uses.
	pub fn get_sealed_in(&self, dataset: &str, address: &Address) -> PoolResult<Vec<u8>> {
		self.unseal_for(dataset, &self.store.get(address)?)
	}

	/// The dataset's high-water — what durable-ack compares against.
	pub fn high_water(&self, dataset: &str) -> PoolResult<HighWater> {
		self.heads.high_water(dataset)
	}

	/// The highest *verified* head for a dataset, which is what recovery uses.
	pub fn latest_head(&self, dataset: &str) -> PoolResult<Option<SignedHead>> {
		self.heads.latest(dataset)
	}

	/// …and the highest one **`node` signed**, for a reader that needs one
	/// box's word rather than the newest word here. See [`Heads::latest_by`].
	pub fn latest_head_by(
		&self,
		dataset: &str,
		node: &[u8; 32],
	) -> PoolResult<Option<SignedHead>> {
		self.heads.latest_by(dataset, node)
	}

	pub fn datasets(&self) -> PoolResult<Vec<String>> { self.heads.datasets() }

	/// Chunk → seal → manifest → head, with no news for anybody's journal.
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
		self.snapshot_full(dataset, plain, budget, Applied::default(), None)
	}

	/// The same seal, with the ops this pen applied riding the head (D3).
	///
	/// The one call `backup_service` makes. A dataset whose service has no
	/// pen — or nothing to report — hands over an empty [`Applied`] and gets
	/// chapter 2's head back, byte for byte.
	pub fn snapshot_with(
		&self,
		dataset: &str,
		plain: &[u8],
		budget: &Budget,
		applied: Applied,
	) -> PoolResult<(SignedHead, SealStats)> {
		self.snapshot_full(dataset, plain, budget, applied, None)
	}

	/// [`Pool::snapshot_with`] pinned to a sequence: refused with
	/// [`PoolError::StaleSeq`] — before any head lands — if the dataset's
	/// next sequence isn't `seq`. For callers whose document signs its own
	/// sequence (a release), so "the dataset moved under me" is a clean
	/// refusal instead of a durably accepted head that can never verify.
	pub(crate) fn snapshot_at(
		&self,
		dataset: &str,
		plain: &[u8],
		budget: &Budget,
		seq: u64,
	) -> PoolResult<(SignedHead, SealStats)> {
		self.snapshot_full(dataset, plain, budget, Applied::default(), Some(seq))
	}

	/// [`Pool::snapshot`], from a stream: one chunk in memory at a time
	/// instead of the whole dataset.
	///
	/// Same cuts, same chunks, same manifest — [`chunker::cut_stream`] finds
	/// the boundaries [`chunker::cut`] finds and the seal loop below is
	/// shared — so the two paths dedup against each other and a caller may
	/// switch between them freely. What changes is only the bill: a multi-GB
	/// `MEDIA_FOLDER` (packed by [`tree::pack_dir_reader`]) seals in
	/// [`chunker::CHUNK_MAX`]-sized bites rather than ~2× its size in RAM.
	pub fn snapshot_reader(
		&self,
		dataset: &str,
		reader: impl Read,
		budget: &Budget,
	) -> PoolResult<(SignedHead, SealStats)> {
		self.snapshot_reader_with(dataset, reader, budget, Applied::default())
	}

	/// [`Pool::snapshot_reader`] with the ops this pen applied riding the
	/// head — [`Pool::snapshot_with`]'s streaming twin, and what the two
	/// backup lanes call once their bytes became a spool file
	/// (docs/ram.md, S2). The head is byte-identical to the buffered
	/// path's for the same plaintext and the same [`Applied`].
	pub fn snapshot_reader_with(
		&self,
		dataset: &str,
		reader: impl Read,
		budget: &Budget,
		applied: Applied,
	) -> PoolResult<(SignedHead, SealStats)> {
		self.snapshot_chunks(dataset, chunker::cut_stream(reader), budget, applied, None)
	}

	fn snapshot_full(
		&self,
		dataset: &str,
		plain: &[u8],
		budget: &Budget,
		applied: Applied,
		want_seq: Option<u64>,
	) -> PoolResult<(SignedHead, SealStats)> {
		self.snapshot_chunks(
			dataset,
			chunker::cut(plain)
				.into_iter()
				.map(|range| Ok(&plain[range])),
			budget,
			applied,
			want_seq,
		)
	}

	/// One original, sealed: the same cut → seal → manifest path every
	/// snapshot takes, answering the manifest's address instead of a head.
	///
	/// **For bytes a service holds outside the head shape.** Kurji seals
	/// every upload here — the manifest address then rides its record — so
	/// there is no signed head to name the file and no sequence to take.
	/// The address is the family key's, not the b3's: a re-delivery of the
	/// same plaintext lands on the same manifest and writes no new chunks,
	/// so ingest keeps its hash idempotence and the pool's dedup at once.
	pub fn seal_file(
		&self,
		dataset: &str,
		reader: impl Read,
		budget: &Budget,
	) -> PoolResult<(Address, SealStats)> {
		self.seal_chunks(dataset, chunker::cut_stream(reader), budget)
	}

	/// The one seal loop, fed by either path: borrowed slices from
	/// [`chunker::cut`] or owned chunks off [`chunker::cut_stream`], never
	/// more than one of the latter in memory at a time. Answers the sealed
	/// manifest's address; [`Pool::snapshot_chunks`] wraps a head around it
	/// and [`Pool::seal_file`] hands it straight out.
	fn seal_chunks<C: AsRef<[u8]>>(
		&self,
		dataset: &str,
		chunks: impl Iterator<Item = PoolResult<C>>,
		budget: &Budget,
	) -> PoolResult<(Address, SealStats)> {
		Heads::check_name(dataset)?;
		let mut stats = SealStats {
			started_secs: now_secs(),
			..Default::default()
		};
		// Peekable, so "is there anything left" costs one buffered chunk
		// rather than knowing the total up front — a stream doesn't.
		let mut chunks = chunks.peekable();
		let mut addresses = vec![];
		while let Some(chunk) = chunks.next() {
			let chunk = chunk?;
			let plain = chunk.as_ref();
			stats.plain_bytes += plain.len() as u64;
			stats.chunks += 1;
			// **Ask before encrypting** (docs/ram.md, S3). A chunk this
			// process has sealed before is at an address it can name without
			// compressing anything, and `cached_address` has already touched
			// the blob's clock — which is the whole of what `put` would have
			// done on its dedup path. It is a dedup hit, not a new chunk, so
			// nothing here moves `new_chunks`, `sealed_bytes` or the budget.
			let address = match self.cached_address(dataset, plain)? {
				Some(address) => address,
				None => {
					let sealed = self.seal_for(dataset, plain)?;
					self.chunks_encrypted.fetch_add(1, Ordering::Relaxed);
					let address = Address::of(&sealed);
					let fresh = !self.store.has(&address);
					// Every chunk goes through `put`: a miss writes it, a dedup
					// hit touches its clock, so gc's "young blob" gate keeps a
					// blob this snapshot just re-referenced.
					self.store.put(&sealed)?;
					if fresh {
						stats.new_chunks += 1;
						stats.sealed_bytes += sealed.len() as u64;
						if let Some(pace) = budget.pace {
							thread::sleep(pace);
						}
					}
					self.remember_address(dataset, plain, address);
					address
				},
			};
			addresses.push(address);
			// Only a pause if there is anything left to pause for: a budget that
			// runs out on the very last chunk has done the whole job
			if budget.spent(&stats) && chunks.peek().is_some() {
				return Err(PoolError::BudgetExhausted(stats));
			}
		}

		let manifest = Manifest {
			format: MANIFEST_FORMAT,
			chunker: chunker::CHUNKER_VERSION,
			len: stats.plain_bytes,
			chunks: addresses,
		};
		let manifest = self.store.put(
			&self.seal_for(
				dataset,
				&serde_json::to_vec(&manifest)
					.map_err(|e| PoolError::Format(format!("manifest: {e}")))?,
			)?,
		)?;
		Ok((manifest, stats))
	}

	/// The same seal, wrapped in a signed head — the snapshot path's half,
	/// on top of [`Pool::seal_chunks`]. Everything slow happens first; the
	/// sequence is taken, the head signed and accepted inside one critical
	/// section, so a concurrent writer can never sign the same seq and
	/// silently replace this head.
	fn snapshot_chunks<C: AsRef<[u8]>>(
		&self,
		dataset: &str,
		chunks: impl Iterator<Item = PoolResult<C>>,
		budget: &Budget,
		applied: Applied,
		want_seq: Option<u64>,
	) -> PoolResult<(SignedHead, SealStats)> {
		let (manifest, stats) = self.seal_chunks(dataset, chunks, budget)?;
		let signed = self.heads.accept_next(dataset, want_seq, |seq| {
			self.node.sign(Head {
				format: HEAD_FORMAT,
				dataset: dataset.into(),
				manifest,
				seq,
				secs: now_secs(),
				key_epoch: 0,
				applied,
			})
		})?;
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
	///
	/// Against **this** node's key, which is what recovery wants: a box coming
	/// back from its own pool is reading its own history.
	pub fn restore_head(&self, signed: &SignedHead) -> PoolResult<Vec<u8>> {
		self.restore_head_by(signed, &self.node_public())
	}

	/// The same reassembly, against a key the caller names.
	///
	/// One path and two trust anchors, rather than two paths: the reassembly
	/// is where the format checks and every byte's address check live, and a
	/// second copy of it would be a second, quieter answer to "are these the
	/// bytes the head points at". The only thing that moves is *whose*
	/// signature has to cover the head — which for canon is the node the
	/// record says holds the pen, and never this box. Release heads
	/// are the exception: carrier-verified, because their authority is the
	/// root-signed document inside.
	pub fn restore_head_by(
		&self,
		signed: &SignedHead,
		node: &[u8; 32],
	) -> PoolResult<Vec<u8>> {
		let mut reader = self.restore_head_reader_by(signed, node)?;
		// Pre-size from the manifest's claim, capped: the claim is unverified
		// input until the chunks actually arrive, and must not be able to
		// abort the process by asking for the moon.
		let mut out = Vec::with_capacity((reader.len() as usize).min(16 << 20));
		reader.read_to_end(&mut out).map_err(PoolError::from_io)?;
		Ok(out)
	}

	/// [`Pool::restore_head`], as a stream: the same signature, format and
	/// per-byte address checks, holding one chunk in memory at a time. What
	/// a restore of a folder dataset feeds [`tree::unpack_reader`], so a
	/// multi-GB album lands file by file and never whole in RAM.
	pub fn restore_head_reader(
		&self,
		signed: &SignedHead,
	) -> PoolResult<RestoreReader<'_>> {
		self.restore_head_reader_by(signed, &self.node_public())
	}

	/// The stream, against a key the caller names — the trust anchors live
	/// here, and [`Pool::restore_head_by`] is this reader drained into a
	/// `Vec`, so there is still exactly one reassembly.
	pub fn restore_head_reader_by(
		&self,
		signed: &SignedHead,
		node: &[u8; 32],
	) -> PoolResult<RestoreReader<'_>> {
		if crate::release::is_channel_dataset(&signed.head.dataset) {
			signed.verify_carrier()?;
		} else {
			signed.verify(node)?;
		}
		self.restore_file_reader(&signed.head.dataset, &signed.head.manifest)
	}

	/// A sealed file's bytes, named by its manifest's address — what a
	/// caller holds when there is no head to verify (kurji's originals,
	/// [`Pool::seal_file`]'s other end). [`Pool::restore_head_reader_by`] is
	/// this after the signature check, so a head's bytes and a file's go
	/// through exactly one reassembly, format checks and all.
	pub fn restore_file_reader(
		&self,
		dataset: &str,
		manifest: &Address,
	) -> PoolResult<RestoreReader<'_>> {
		let parsed = self.manifest_at(dataset, manifest)?;
		Ok(RestoreReader {
			pool: self,
			dataset: dataset.to_string(),
			manifest: *manifest,
			len: parsed.len,
			chunks: parsed.chunks.into_iter(),
			buf: vec![],
			at: 0,
			total: 0,
		})
	}

	/// The manifest a head points at. Export's mark-and-pack starts here.
	pub fn manifest_of(&self, signed: &SignedHead) -> PoolResult<Manifest> {
		self.manifest_at(&signed.head.dataset, &signed.head.manifest)
	}

	/// Can [`Pool::restore_file_reader`] answer for this `(dataset,
	/// manifest)` **now**? The manifest opens and parses and every chunk it
	/// names is in the store — the walk `expand_marks` makes for marks, asked
	/// as the restore's own promise.
	///
	/// A caller about to delete the only other copy of the bytes needs this
	/// and not [`Store::has`]: a stat of the manifest says nothing about the
	/// chunks behind it, so a torn import or a rotted chunk is a green stat
	/// over a read that cannot finish. Chunks are statted, not re-hashed —
	/// corruption *under* an address is scrub's to find; what this rules out
	/// is the manifest with holes behind it.
	pub fn can_restore(&self, dataset: &str, manifest: &Address) -> bool {
		match self.manifest_at(dataset, manifest) {
			Ok(parsed) => parsed.chunks.iter().all(|chunk| self.store.has(chunk)),
			Err(_) => false,
		}
	}

	/// The manifest a `(dataset, address)` names, sealed under that
	/// dataset's key ([`Pool::seal_for`]), parsed and checked against
	/// [`MANIFEST_FORMAT`].
	fn manifest_at(&self, dataset: &str, manifest: &Address) -> PoolResult<Manifest> {
		let bytes = self.get_sealed_in(dataset, manifest)?;
		Manifest::parse(&bytes)
	}

	/// Everything a registered [`MarkSource`] names, expanded: each mark's
	/// manifest and every chunk in it, deduped and sorted.
	///
	/// A mark is a family-key-sealed manifest exactly like a snapshot's
	/// ([`Pool::seal_file`] writes them), so the retired keys are tried
	/// too and a mark from before a key swap still expands. An address that
	/// isn't a manifest is an error, not an empty answer: this set decides
	/// what may be deleted, and a partial one must never do that.
	fn expand_marks(&self, addrs: Vec<Address>) -> PoolResult<Vec<Address>> {
		let mut out: BTreeSet<Address> = BTreeSet::new();
		for address in addrs {
			let manifest = Manifest::parse(&self.get_sealed(&address)?)?;
			out.insert(address);
			out.extend(manifest.chunks);
		}
		Ok(out.into_iter().collect())
	}

	/// [`Pool::expand_marks`] over the registered [`MarkSource`].
	/// `Ok(None)` when no source is registered — which is exactly the pool
	/// as it was before the trait existed. An `Err` is a partial mark set,
	/// and no caller may delete on one.
	fn marked_blobs(&self) -> PoolResult<Option<Vec<Address>>> {
		let Some(source) = self.mark_source.get() else {
			return Ok(None);
		};
		self.expand_marks(source.marks()?).map(Some)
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

	/// [`Pool::blobs_of`] for a carrier-signed channel head, which may
	/// answer "can't": `Ok(None)` is a head this box can't follow — its
	/// manifest or a chunk isn't here, the document doesn't parse, hides
	/// its artifact list, or is from a newer build than this one.
	///
	/// Nothing about a channel head is authentic until the root-signed
	/// document inside verifies, so every one of those is anyone's word
	/// — a stranger's, as often as not — and none of them may freeze
	/// deletion the way an owner head's unreadable manifest must: one junk
	/// head that fails every `gc()` before the sweep is a disk that fills
	/// for months (POOL-2). Logged and skipped instead. A disk that won't
	/// answer is not the head's word, and stays fatal.
	fn resolve_carried(&self, signed: &SignedHead) -> PoolResult<Option<Vec<Address>>> {
		match self.blobs_of(signed) {
			Ok(blobs) => Ok(Some(blobs)),
			Err(PoolError::Io(e)) => Err(PoolError::Io(e)),
			Err(err) => {
				warn!(
					"Skipping {} seq {} in the mark: {err}. A carrier head nothing here \
					 resolves is not a wedge.",
					signed.head.dataset, signed.head.seq
				);
				Ok(None)
			},
		}
	}

	/// Claims a blob against a placement policy.
	///
	/// A dedup hit is a claim, not a shortcut: referencing content the pool
	/// already holds still comes through here, because that is what records
	/// the second reference's durability expectations.
	///
	/// Single-node, `nodes` is `[self_node()]`, one household comes back and
	/// the shortfall is reported. Placement order is weighted [`rendezvous`]:
	/// every box independently computes the same top-K holders for the same
	/// address, with no coordinator and no gossip.
	pub fn ensure_durable(
		&self,
		address: &Address,
		policy: &Policy,
		nodes: &[Node],
	) -> PoolResult<Durability> {
		let wanted = policy.blobs.wanted(nodes);
		let mut placed: Vec<&Node> = vec![];
		let mut used: HashSet<&str> = HashSet::new();
		for node in rendezvous(address, nodes) {
			if placed.len() >= wanted {
				break;
			}
			// A placement rule, not just a report: two copies in one house are
			// one fire, so a second candidate under the same roof is skipped
			// rather than counted and then apologized for. Always — a count is
			// households, now.
			if used.contains(node.household.as_str()) {
				continue;
			}
			if self.place(address, node)? {
				used.insert(node.household.as_str());
				placed.push(node);
			}
		}
		let households: HashSet<&str> = placed.iter().map(|n| n.household.as_str()).collect();
		let have = households.len();
		Ok(Durability {
			address: *address,
			wanted,
			copies: placed.len(),
			households: have,
			placed: placed.iter().map(|n| hex::encode(n.key)).collect(),
			shortfall: (have < wanted).then_some(Shortfall { wanted, have }),
		})
	}

	/// Puts one copy on one node.
	///
	/// This node is a file test and nothing more — claiming a blob the store
	/// doesn't hold is a caller bug, not a shortfall, so it is an error.
	/// Every other node is the [`Placer`]'s business, and a pool without one
	/// answers `false`: no wire, no copy, and the shortfall says so rather
	/// than the pool inventing a holder.
	fn place(&self, address: &Address, node: &Node) -> PoolResult<bool> {
		if node.key != self.node_public() {
			return match self.placer.get() {
				Some(placer) => placer.place(address, node),
				None => Ok(false),
			};
		}
		if !self.store.has(address) {
			return Err(PoolError::NotFound(address.to_string()));
		}
		Ok(true)
	}

	/// Does `node` hold `address` already? The census half of [`Self::heal`]:
	/// counting copies must never be done by asking for one.
	fn holds(&self, address: &Address, node: &Node) -> PoolResult<bool> {
		if node.key == self.node_public() {
			return Ok(self.store.has(address));
		}
		match self.placer.get() {
			Some(placer) => placer.holds(address, node),
			None => Ok(false),
		}
	}

	/// Re-hashes every blob — no keys needed — then checks the other
	/// direction too: "every byte on disk is intact" is not "everything my
	/// heads need is here", because a *lost* blob re-hashes as nothing.
	/// `missing` is reachable-minus-present, so `is_clean()` means
	/// restorable, not merely intact.
	pub fn scrub(&self) -> PoolResult<ScrubResult> {
		let mut result = scrub(&self.store)?;
		let (reachable, unreadable_heads) = self.reachable_lenient()?;
		result.unreadable_heads = unreadable_heads;
		result.missing = reachable
			.into_iter()
			.filter(|address| !self.store.has(address))
			.collect();
		Ok(result)
	}

	/// Every blob reachable from every head this box can currently read and
	/// believe, sorted, plus how many heads it had to skip to say so.
	///
	/// Sorted rather than in readdir order so that two passes visit the same
	/// blobs in the same sequence: a heal that stops on a spent budget then
	/// resumes over a stable list, instead of re-rolling the dice and
	/// starving the tail of the pool.
	///
	/// Lenient on purpose — heal and scrub only ever *add* copies or report,
	/// so one unreadable manifest or unbelievable head must not stop them
	/// tending everything else; each is counted, never hidden. The strict
	/// twin is [`Pool::gc`], which deletes and must hold instead.
	fn reachable_lenient(&self) -> PoolResult<(Vec<Address>, usize)> {
		let mut seen: HashSet<Address> = HashSet::new();
		let mut skipped = 0usize;
		for dataset in self.datasets()? {
			let heads = match self.heads.all_checked(&dataset) {
				Ok(HeadFiles {
					believed,
					unbelievable,
				}) => {
					skipped += unbelievable.len();
					believed
				},
				Err(e) => {
					warn!("Skipping '{dataset}', its heads can't be read: {e}");
					skipped += 1;
					continue;
				},
			};
			for signed in heads {
				match self.blobs_of(&signed) {
					Ok(blobs) => seen.extend(blobs),
					Err(e) => {
						warn!(
							"Skipping a head of '{dataset}' (seq {}): {e}",
							signed.head.seq
						);
						skipped += 1;
					},
				}
			}
		}
		// The registered [`MarkSource`]'s live blobs ride the reachable set
		// too, or scrub would call every original "missing" and heal would
		// never carry one's chunks. Lenient like the heads above: a source
		// that won't read is counted and named, never a wedge.
		match self.marked_blobs() {
			Ok(Some(addrs)) => seen.extend(addrs),
			Ok(None) => {},
			Err(e) => {
				warn!("Skipping the registered mark source: {e}");
				skipped += 1;
			},
		}
		let mut out: Vec<Address> = seen.into_iter().collect();
		out.sort();
		Ok((out, skipped))
	}

	/// The other half of scrub: enumerate what the heads reach, count who
	/// holds each blob, and copy until the policy is met.
	///
	/// Three refusals hold this pass together, and each of them is a bill
	/// somebody would otherwise pay:
	///
	/// - **Hysteresis.** A blob has to have been *seen* short for
	///   `opts.missing_for_secs` before a byte moves, and the sightings live
	///   on disk ([`HealLedger`]). A node that reboots finds its peers
	///   briefly unreachable; without the window that is indistinguishable
	///   from data loss, and the cure is re-replicating the whole pool over
	///   somebody's uplink to fix nothing.
	/// - **A [`Budget`].** Onboarding a new node is a deliberate, paced
	///   drain, not a stampede. Exhausting it returns a partial result with
	///   `budget_exhausted` set — a pause, like a spent seal, so the caller
	///   schedules the next pass instead of handling a failure.
	/// - **Explicitness.** Heal is a pass a caller runs. Repairing lazily on
	///   read would make durability depend on what somebody happened to
	///   look at, which is the same as not having any.
	pub fn heal(
		&self,
		policy: &Policy,
		nodes: &[Node],
		opts: &HealOpts,
	) -> PoolResult<HealResult> {
		let wanted = policy.blobs.wanted(nodes);
		let now = now_secs();
		let mut result = HealResult {
			started_secs: now,
			..Default::default()
		};
		let path = self.heal_ledger_path();
		let started = HealLedger::read(&path);
		let mut ledger = started.clone();
		let (reachable, unreadable_heads) = self.reachable_lenient()?;
		result.unreadable_heads = unreadable_heads;
		// The budget counts copies the way a seal counts new chunks, because
		// to the uplink and the disk they are the same bytes
		let mut spent = SealStats::default();
		// `None` until a blob has actually been counted, so "nothing checked"
		// and "a blob nobody holds" don't both come out as a confident zero
		let mut worst: Option<usize> = None;

		for address in &reachable {
			// Checked at the top, so a budget that runs out on the last blob
			// has finished the job rather than announcing a pause into an
			// empty room
			if opts.budget.spent(&spent) {
				result.budget_exhausted = true;
				break;
			}
			result.checked += 1;

			// The census, once: asking a remote twice per blob is a round trip
			// per blob per pass, and this loop runs over the whole pool
			let ranked = rendezvous(address, nodes);
			let mut held = Vec::with_capacity(ranked.len());
			for node in &ranked {
				held.push(self.holds(address, node)?);
			}
			let mut used: HashSet<&str> = HashSet::new();
			let mut have = 0usize;
			for (node, held) in ranked.iter().zip(&held) {
				if !held {
					continue;
				}
				// Two copies in one house are one fire: the second doesn't count
				let fresh = used.insert(node.household.as_str());
				if fresh {
					have += 1;
				}
			}

			// A labelled block rather than three `continue`s, so that the one
			// line below it — the census that the safety screen reads — cannot be
			// skipped by a blob that took an early exit.
			'blob: {
				if have >= wanted {
					ledger.since.remove(address);
					break 'blob;
				}
				result.short += 1;
				let since = *ledger.since.entry(*address).or_insert(now);
				if now.saturating_sub(since) < opts.missing_for_secs {
					result.deferred += 1;
					break 'blob;
				}

				for (node, held) in ranked.iter().zip(&held) {
					if have >= wanted {
						break;
					}
					if *held {
						continue;
					}
					if used.contains(node.household.as_str()) {
						continue;
					}
					// Heal pushes claims outward; it cannot conjure a local copy of
					// content this node never had. Ranked here, missing here, left
					// short and reported as short.
					if node.key == self.node_public() {
						continue;
					}
					if !self.place(address, node)? {
						continue;
					}
					used.insert(node.household.as_str());
					have += 1;
					result.repaired += 1;
					let bytes = self.store.size_of(address).unwrap_or(0);
					result.bytes_copied += bytes;
					spent.new_chunks += 1;
					spent.sealed_bytes += bytes;
					if let Some(pace) = opts.budget.pace {
						thread::sleep(pace);
					}
				}
				if have >= wanted {
					ledger.since.remove(address);
				}
			}
			// After the repairs, not before: the number worth recording is where
			// the pool actually stands when the pass ends, and a blob this pass
			// topped back up is not one anybody should be woken about.
			worst = Some(worst.map_or(have, |w: usize| w.min(have)));
		}
		result.worst_copies = worst.unwrap_or(0);

		// The blobs this pass actually looked at: its verdict on those is
		// the newest word there is; on everything else the disk's is
		let checked: HashSet<Address> = reachable[..result.checked].iter().copied().collect();
		self.fold_heal_ledger(&path, &started, ledger, &checked, !result.budget_exhausted)?;
		Ok(result)
	}

	/// Writes the ledger back, folding in what another pass wrote since this
	/// one read it: for the blobs this pass `checked`, its own verdict (the
	/// earlier of two first-sightings wins); for everything else, the word
	/// on disk. Whole-file last-writer-wins let the CLI's pass beside the
	/// daemon's — or a budgeted pass beside a full one — write its older
	/// view over the other's sighting (POOL-7).
	///
	/// Under the pool lock for the fold and nothing else: a heal pass is
	/// minutes of round trips and paced copies, and a snapshot must never
	/// queue behind one.
	fn fold_heal_ledger(
		&self,
		path: &Path,
		started: &HealLedger,
		mut mine: HealLedger,
		checked: &HashSet<Address>,
		complete: bool,
	) -> PoolResult<()> {
		let _hold = DirLock::take(&self.root)?;
		let latest = HealLedger::read(path).since;
		mine
			.since
			.retain(|address, _| checked.contains(address) || latest.contains_key(address));
		for (address, since) in &latest {
			if checked.contains(address) {
				if let Some(seen) = mine.since.get_mut(address) {
					*seen = (*seen).min(*since);
				}
			} else {
				mine.since.insert(*address, *since);
			}
		}
		// Only a completed pass may prune — it looked at every reachable
		// blob, so a sighting it started with and didn't confirm is a blob
		// no head reaches any more. What another pass added meanwhile is a
		// newer view of the world than this one's, and stays.
		if complete {
			mine.since.retain(|address, _| {
				checked.contains(address) || !started.since.contains_key(address)
			});
		}
		mine.write(path)
	}

	/// Retention, then mark-from-heads, then sweep — behind the freshness
	/// gate.
	///
	/// Nothing is *deleted* while any dataset's newest head lags the pool's
	/// reference clock by more than `grace_secs` ([`scrub::GC_GRACE_SECS`] is
	/// the sane default): a wedged owner must not have its history reaped
	/// while it can't speak for itself, and a partition is exactly what that
	/// looks like from here. Blobs younger than the grace window survive
	/// too, so a snapshot in flight can't be swept out from under itself.
	///
	/// **A partition pauses the sweep, never the marking.** A skipped pass
	/// still walks the heads and reports `marked`, because the whole reason
	/// to look is to know what is reachable — and because a pass that
	/// reports nothing is indistinguishable from a pass that never ran.
	/// Retention is deletion too, so it waits with the sweep.
	///
	/// The reference clock is the *later* of `now` and the newest head this
	/// pool can see, not `now` alone. A node whose clock is behind (a Pi
	/// with no RTC, a laptop that slept through a timezone) would otherwise
	/// read a peer's perfectly fresh head as being from the future,
	/// `saturating_sub` it to an age of zero, and sweep in the middle of a
	/// partition — which is the one thing this gate exists to prevent. Skew
	/// the other way still refuses, and deliberately: a wrong clock should
	/// fail towards keeping data.
	pub fn gc(&self, policy: &Policy, grace_secs: u64) -> PoolResult<GcResult> {
		let now = now_secs();
		let mut result = GcResult::default();

		// The boot-order fence. Marking believes heads against the keys in
		// force plus every key ever enrolled here ([`head::ENROLLED_FILE`]);
		// before that record existed the set reset to `[own key]` at boot,
		// and a sweep before the record was applied read every peer's
		// head as a stranger's and reaped what those heads still reach. Such
		// a head holds every deletion today (POOL-5), so this fence is belt
		// and braces — a pool whose record was lost still deletes nothing,
		// and says why, until a doc says who's who. A doc on disk that
		// nobody has applied to this handle ([`Pool::enroll`]) gates every
		// deletion; "apply the doc before the first gc" is enforced here
		// rather than trusted to boot ordering.
		if !self.placement_applied.load(Ordering::Relaxed)
			&& self.fed_dir().join(FED_DOC_FILE).exists()
		{
			result.skipped = Some(GcSkipped::DocUnapplied);
		}

		// An owner head on disk this box can't believe — bad bytes, a bad
		// signature, a key nothing ever enrolled — is a snapshot whose blobs
		// the mark can't reach. It used to be read as no head at all, and
		// its blobs were swept while the file stayed (POOL-5); now it holds
		// every deletion, named, until a human puts it right or takes it
		// away. Channel heads keep their tolerance: anyone's word, never a
		// wedge (POOL-2).
		let mut all: Vec<(String, Vec<SignedHead>)> = vec![];
		for dataset in self.datasets()? {
			let HeadFiles {
				believed,
				unbelievable,
			} = self.heads.all_checked(&dataset)?;
			if !crate::release::is_channel_dataset(&dataset) {
				for (seq, why) in unbelievable {
					warn!(
						"GC won't delete anything while heads/{dataset}/{seq:020}.json can't be \
						 believed ({why}). Put it right, or take it away."
					);
					result.unbelievable += 1;
					if result.skipped.is_none() {
						result.skipped = Some(GcSkipped::UnbelievableHead {
							dataset: dataset.clone(),
							seq,
							why,
						});
					}
				}
			}
			all.push((dataset, believed));
		}
		// The reference clock and the gate read *owner* heads only. A channel
		// head is carrier-signed — anyone's word, not an owner speaking for
		// its history — so its `secs` may move neither: a far-future one
		// would age every owner past any grace and switch deletion off for
		// good, and a channel nobody has published to in a year is not an
		// owner that has gone quiet (POOL-2).
		let owned = |dataset: &str| !crate::release::is_channel_dataset(dataset);
		let newest = all
			.iter()
			.filter(|(dataset, _)| owned(dataset))
			.filter_map(|(_, heads)| heads.last().map(|s| s.head.secs))
			.max();
		let reference = newest.map_or(now, |secs| secs.max(now));

		// The gate: one lagging head and every deletion in this pass is off
		for (dataset, heads) in &all {
			if result.skipped.is_some() {
				break;
			}
			if !owned(dataset) {
				continue;
			}
			let age = heads.last().map(|s| reference.saturating_sub(s.head.secs));
			if age.is_none_or(|age| age > grace_secs) {
				result.skipped = Some(GcSkipped::StaleHead {
					dataset: dataset.clone(),
					head_age_secs: age,
					grace_secs,
				});
				break;
			}
		}
		let gated = result.skipped.is_some();

		// Retention decides which heads survive; the high-water never moves.
		// A channel's heads are sorted first into the ones this box can
		// follow to their blobs — carried along for the mark — and the ones
		// it can't ([`Pool::resolve_carried`]), which retention never sees.
		let mut keep: Vec<(SignedHead, Option<Vec<Address>>)> = vec![];
		for (dataset, heads) in all {
			let mut believed: Vec<(SignedHead, Option<Vec<Address>>)> =
				Vec::with_capacity(heads.len());
			for signed in heads {
				if owned(&dataset) {
					believed.push((signed, None));
					continue;
				}
				match self.resolve_carried(&signed)? {
					Some(blobs) => believed.push((signed, Some(blobs))),
					None => {
						result.unresolvable += 1;
						// A head that has sat unresolvable for a whole grace
						// window is forgotten: junk ages out on its own, and a
						// release whose blobs are still on their way comes back
						// with the next carrier. Measured on the file, which the
						// signer can't forge; a file whose clock can't be read is
						// young. Not under a gate — a partition pauses every
						// deletion.
						let landed = self.heads.landed_secs(&dataset, signed.head.seq);
						let young = landed.is_none_or(|secs| now.saturating_sub(secs) < grace_secs);
						if gated || young {
							result.heads_kept += 1;
						} else {
							warn!(
								"Forgetting {dataset} seq {}: a carrier head nothing here \
								 resolves, on the shelf for {}s",
								signed.head.seq,
								now.saturating_sub(landed.unwrap_or(now))
							);
							self.heads.forget(&dataset, signed.head.seq)?;
							result.heads_dropped += 1;
						}
					},
				}
			}
			if gated {
				keep.extend(believed);
				continue;
			}
			let ages: Vec<(u64, u64)> = believed
				.iter()
				.map(|(s, _)| (s.head.seq, s.head.secs))
				.collect();
			let kept = policy.history.select(&ages);
			for entry in believed {
				if kept.contains(&entry.0.head.seq) {
					keep.push(entry);
				} else {
					self.heads.forget(&dataset, entry.0.head.seq)?;
					result.heads_dropped += 1;
				}
			}
		}
		result.heads_kept += keep.len();

		// Mark. A manifest an *owner* head names that we can't read means an
		// incomplete mark set, and an incomplete mark set must never
		// authorize a sweep — so this errors. A channel head was followed
		// above, or skipped: it is anyone's word, and never a freeze
		// (POOL-2).
		let mut marked: HashSet<Address> = HashSet::new();
		for (signed, blobs) in keep {
			match blobs {
				Some(blobs) => marked.extend(blobs),
				None => marked.extend(self.blobs_of(&signed)?),
			}
		}
		// A registered [`MarkSource`]'s blobs are live originals no head
		// reaches, and they are marks like any other. A source that won't
		// read is a partial mark set and must never authorize a sweep — the
		// same rule as an owner manifest that won't read, said as a skip so
		// the report can name it.
		match self.marked_blobs() {
			Ok(Some(addrs)) => marked.extend(addrs),
			Ok(None) => {},
			Err(why) => {
				if result.skipped.is_none() {
					result.skipped = Some(GcSkipped::Marks {
						why: why.to_string(),
					});
				}
			},
		}
		result.marked = marked.len();
		if gated || result.skipped.is_some() {
			return Ok(result);
		}

		// Sweep
		for address in self.store.addresses()? {
			if marked.contains(&address) {
				continue;
			}
			// A blob whose clock can't be read is young: the one place where
			// an I/O hiccup must raise the bar for deletion, not lower it
			let young = self
				.store
				.modified_secs(&address)
				.is_none_or(|secs| now.saturating_sub(secs) < grace_secs);
			if young {
				continue;
			}
			#[cfg(test)]
			if let Some(seam) = &self.sweep_seam {
				seam(&address);
			}
			// The second look, under the lock a `put` touches under: a blob a
			// snapshot re-referenced since the first look is young now and
			// stays (POOL-8)
			if let Some(bytes) = self.store.delete_if_abandoned(&address, now, grace_secs)? {
				result.bytes_freed += bytes;
				result.swept += 1;
			}
		}
		Ok(result)
	}
}

/// [`Pool::restore_head`] as a stream. Chunks are fetched, verified against
/// their address and unsealed one at a time; at the end of the stream the
/// total is checked against the manifest's claimed length, exactly as the
/// buffered path always did. Errors cross the [`io::Read`] boundary via
/// [`PoolError::into_io`], so [`PoolError::from_io`] gets them back whole.
pub struct RestoreReader<'a> {
	pool: &'a Pool,
	dataset: String,
	/// The head's manifest address — the name the length-mismatch error
	/// wears.
	manifest: Address,
	/// What the manifest claims the whole comes to.
	len: u64,
	chunks: std::vec::IntoIter<Address>,
	buf: Vec<u8>,
	at: usize,
	total: u64,
}

impl RestoreReader<'_> {
	/// The manifest's claimed length. A claim until the stream ends — use it
	/// to pre-size, capped, never to trust.
	pub fn len(&self) -> u64 { self.len }
	pub fn is_empty(&self) -> bool { self.len == 0 }
}

impl Read for RestoreReader<'_> {
	fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
		if out.is_empty() {
			return Ok(0);
		}
		while self.at >= self.buf.len() {
			match self.chunks.next() {
				Some(address) => {
					self.buf = self
						.pool
						.get_sealed_in(&self.dataset, &address)
						.map_err(PoolError::into_io)?;
					self.at = 0;
					self.total += self.buf.len() as u64;
				},
				None => {
					if self.total != self.len {
						return Err(
							PoolError::Corrupt(format!(
								"{} reassembled to {} bytes, manifest says {}",
								self.manifest, self.total, self.len
							))
							.into_io(),
						);
					}
					return Ok(0);
				},
			}
		}
		let n = (self.buf.len() - self.at).min(out.len());
		out[..n].copy_from_slice(&self.buf[self.at..self.at + n]);
		self.at += n;
		Ok(n)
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
