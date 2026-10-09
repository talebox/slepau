//! The release channel — publish, check, stage, promote, roll back.
//!
//! A release is a head like any other, with one difference that is the
//! whole point: **the root key signs the document, not the node key.**
//!
//! | Key | Says | Held by |
//! |---|---|---|
//! | `node.k` | "this document is in my pool at this sequence" | every node |
//! | `release.k` | "this is a release" | the publisher, and nobody else |
//! | `release.pub` | (verifies the above) | every node |
//!
//! The node signature is what carries a release through the head machinery
//! every dataset already uses — GC marks from it, an export packs it — for
//! free. The ordering itself is the root's: anyone can carry a channel
//! head, so a sequence only counts when the document inside signs it. The
//! root signature is what a node checks before it writes a byte of
//! somebody's binary beside its own. The two are not interchangeable: the
//! payloads carry different domain strings (`talebox-head-v1`,
//! `talebox-release-v1`), so one key wearing both hats still cannot swap
//! its own signatures.
//!
//! **A family node holds only `release.pub`.** Everything except
//! [`Channel::publish`] and [`Channel::roll_the_head_back`] works with
//! nothing else — check, stage, promote, crash-loop rollback, handing a
//! phone the family's own APK. Release blobs are sealed under a *public*
//! key derived from the dataset name ([`release_sealer`]), and release
//! heads are carrier-verified ([`SignedHead::verify_carrier`]) — the
//! publisher's node key never has to be trusted here, so a kit lands on
//! any box that holds `release.pub`, publisher or not.
//!
//! ```text
//! heads/release_stable/<seq>.json   node-signed, one per seq ─┐
//!   └── manifest ── chunks ── SignedRelease (root-signed)     │ one publish
//!         └── artifacts: whole sealed blobs, by address      ─┘
//! ```
//!
//! Artifacts are **whole sealed blobs**, not chunks of the document:
//! the address is `blake3` of the ciphertext, so pulling one self-verifies
//! for free, with no key and before any signature is consulted.
//! [`Pool::release_artifacts`] is what keeps GC from sweeping them and what
//! puts them in an export — the same trick escrow object #0 uses.
//!
//! ## Two format numbers, two jobs
//!
//! - [`Release::format`] is the document's own layout. A release from the
//!   future can't be authenticated by this build, so the walk skips it and
//!   serves the newest one that verifies — and when *nothing* does, it says
//!   [`PoolError::FromTheFuture`] plainly, never a panic: a node that
//!   bricks itself on an update it cannot read is worse than a node that
//!   stays on the version it has.
//! - [`Release::pool_format`] is the head format the *shipped build*
//!   writes. It rides the head from the first release so a node can see,
//!   before installing anything, whether rolling back off that build would
//!   leave snapshots the older binary refuses to load.
//!
//! ## The supervisor's contract
//!
//! ```text
//! <dir>/talebox               the binary the supervisor execs
//! <dir>/talebox.next          staged, verified, executable
//! <dir>/talebox.next.json     what stage verified: version, digest, length
//! <dir>/talebox.prev          the rollback target, kept
//! <dir>/talebox.boots.json    boot attempts, healthy mark, poisoned versions
//! <dir>/talebox.flip.json     a promote or rollback in progress, until it is confirmed
//! ```
//!
//! [`Updater::mark_started`] at boot, [`Updater::boot_ok`] once the node is
//! actually serving, [`Updater::should_roll_back`] and [`Updater::roll_back`]
//! before anything else. Everything returns plain data — [`Rollback`],
//! [`Promotion`], [`Staged`], [`Check`] — because `pool` does not know vreji
//! exists; the caller writes the record. The `exec` is the caller's too:
//! this module goes up to and including putting the binary in place.
//!
//! **A flip is journaled** (`flip.json`: intent → keep → rename → confirm),
//! so a crash or a power cut anywhere inside a promote or a rollback is
//! finished by the next process to look — [`Updater::heal`], which
//! `mark_started` runs first thing at boot. The kept build is *linked*
//! beside the current one rather than renamed away from under it, so there
//! is a binary in front at every instant of the flip, and the supervisor
//! always has something to exec.

use std::{
	cmp::Ordering,
	fmt, fs,
	path::{Path, PathBuf},
	str::FromStr,
};

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use log::warn;
use serde::{Deserialize, Serialize};

use crate::{
	Budget, Pool, PoolError, PoolResult,
	exit::{human_bytes, stamp},
	head::{HEAD_FORMAT, Heads, SignedHead},
	now_secs,
	seal::{Address, FamilyKey, read_key, write_key},
	store::{DirLock, mkdir, persist, remove_ok, write_atomic},
};

pub mod seed;

/// Release-document layout version. A document from a newer publisher is
/// refused, never guessed at.
pub const RELEASE_FORMAT: u32 = 1;

/// The channel every node follows unless it was told otherwise.
pub const STABLE: &str = "stable";
/// The one that goes first.
pub const CANARY: &str = "canary";

/// `release_<channel>` — a channel is a dataset, so heads, retention, GC and
/// export all already work on it. **It keeps no high-water**: anyone can
/// carrier-sign a channel head, so a monotonic mark would let a stranger
/// wedge the channel. The ordering is the root-signed document's `seq`
/// ([`Channel::read`]), and a sequence is first-writer-wins (`head.rs`'s
/// channel arm in `accept_locked`).
pub const CHANNEL_PREFIX: &str = "release_";

/// The sealer for everything in a `release_*` dataset — derived from the
/// dataset name, publicly.
///
/// Releases have no confidentiality: the APK is served to any phone that
/// asks. Sealing them anyway keeps the store's one invariant — every blob
/// is sealed, address = blake3(ciphertext) — and, because the key is the
/// same on every box, keeps the addresses convergent: a kit imports
/// anywhere and a re-publish dedupes fleet-wide. Authenticity never came
/// from the seal; it is the root signature over the artifact digests.
pub fn release_sealer(dataset: &str) -> FamilyKey {
	FamilyKey::from_bytes(blake3::derive_key(
		"slepau pool release seal v1",
		dataset.as_bytes(),
	))
}

/// Failed starts inside [`BOOT_GRACE_SECS`] that make a crash-loop. Two
/// starts are a bad day; three is a pattern.
pub const BOOT_TRIES: u32 = 3;

/// The grace window, in seconds. Ten minutes: long enough that three real
/// boot attempts fit inside it, short enough that three failures a week
/// apart are three bad days rather than a loop.
pub const BOOT_GRACE_SECS: u64 = 10 * 60;

/// How many crash-looped versions the boot state remembers. Bounded because
/// this file is written on every boot and read on every stage.
const POISON_KEPT: usize = 16;

/// How many times a publish re-signs at the next free sequence before it
/// gives up — the channel would have to move underneath it this many times
/// inside one publish.
const PUT_TRIES: usize = 32;

// ── the publisher's key ────────────────────────────────────────────────

/// A root Ed25519 identity — the deliberate exception to "heads are signed
/// by the node".
///
/// Two live in this tree, same shape, different custody:
///
/// | Key | Signs | Held by |
/// |---|---|---|
/// | `K_RELEASE` | release channel heads (`talebox-release-v1`) | the publisher |
/// | `root.k` | the family's record (`talebox-doc-v1`) | the family's root node |
///
/// The domain strings keep them apart even if a box somehow held both: a
/// release signature can never verify as a doc. A family node needs only
/// the public halves ([`root_public`], `root.pub`), which is the same
/// custody shape as `public.k`.
pub struct RootKey(SigningKey);

impl RootKey {
	pub fn mint() -> Self { Self(SigningKey::from_bytes(&rand::random())) }
	pub fn from_bytes(bytes: [u8; 32]) -> Self { Self(SigningKey::from_bytes(&bytes)) }
	pub fn public(&self) -> [u8; 32] { self.0.verifying_key().to_bytes() }

	/// Reads the secret at `secret`, minting the pair if this is the first
	/// publish. The public half is written beside it whenever the secret is
	/// loaded, so the file a node needs can never quietly go stale.
	pub fn load_or_mint(secret: &Path, public: &Path) -> PoolResult<Self> {
		let key = match read_key::<32>(secret)? {
			Some(bytes) => Self::from_bytes(bytes),
			None => {
				// A public half with no secret is a verifier, not the publisher.
				// Minting here would quietly replace the family's release.pub and
				// detach every node that trusts it.
				if read_key::<32>(public)?.is_some() {
					return Err(PoolError::Refused(format!(
						"{public:?} exists but the secret half doesn't \u{2014} this box \
						 verifies releases, it doesn't sign them. Copy the publisher's \
						 release.k here if signing is what you mean."
					)));
				}
				let key = Self::mint();
				write_key(secret, &key.0.to_bytes())?;
				log::info!(
					"Minted a release root key at {secret:?}. It signs releases and \
					 nothing else; escrow it today (docs/talebox_recovery.md)."
				);
				key
			},
		};
		if read_key::<32>(public)? != Some(key.public()) {
			write_key(public, &key.public())?;
		}
		Ok(key)
	}

	/// Loads the secret half without minting one. `None` means this box
	/// isn't the one that signs — which is the normal case for every node
	/// that isn't root-tier.
	pub fn load(secret: &Path) -> PoolResult<Option<Self>> {
		Ok(read_key::<32>(secret)?.map(Self::from_bytes))
	}

	/// Signs an arbitrary domain-separated payload. The record is the
	/// second thing a root key signs; `common::federation` builds the bytes,
	/// this puts a signature on them, and neither knows the other's format.
	pub fn sign_bytes(&self, payload: &[u8]) -> [u8; 64] { self.0.sign(payload).to_bytes() }

	pub fn sign(&self, release: Release) -> SignedRelease {
		let sig = self.0.sign(&release.signing_payload()).to_bytes();
		SignedRelease {
			release,
			root: self.public(),
			sig,
		}
	}
}

/// Verifies a raw root signature over arbitrary bytes — the reader of
/// [`RootKey::sign_bytes`], for a payload that is not a [`Release`] (the
/// seed's document-and-table, `release::seed`). `false`, not an error: the
/// caller owns what the bytes were.
pub fn verify_bytes(root: &[u8; 32], payload: &[u8], sig: &[u8; 64]) -> bool {
	VerifyingKey::from_bytes(root)
		.map(|key| key.verify(payload, &Signature::from_bytes(sig)).is_ok())
		.unwrap_or(false)
}

/// The 32 public bytes a node verifies releases with.
///
/// A node with no `release.pub` is told where to get one rather than left
/// to guess: it is in the escrow object, which is in every export.
pub fn root_public(path: &Path) -> PoolResult<[u8; 32]> {
	let bytes = read_key::<32>(path)?.ok_or_else(|| {
		PoolError::NotFound(format!(
			"{path:?} \u{2014} this node has no release root key, so it can't tell a \
			 release from a stranger's binary. Copy release.pub from the publisher, or \
			 `escrow open` the recovery kit, which carries it."
		))
	})?;
	VerifyingKey::from_bytes(&bytes)
		.map_err(|_| PoolError::Signature("Release root key is not a valid Ed25519 key"))?;
	Ok(bytes)
}

// ── the document ───────────────────────────────────────────────────────

/// What a built file is for. The mode rides the kind: a node binary is
/// executed, an APK is installed.
///
/// **Open on purpose.** A release document is signed once and read by every
/// node in the field, including ones built before the kind they are reading
/// existed. A closed enum turns that into a refusal of the whole document —
/// the node stops seeing releases at all, over an artifact it was never
/// going to install. (This is not hypothetical: adding `dacru` and `arch`
/// did exactly that to every node still on 0.7.8.) So an unknown name
/// parses to [`Kind::Other`] and keeps its bytes verbatim, which is what
/// lets the signature still verify — the preimage spells the kind, so
/// round-tripping the name exactly is the difference between skipping one
/// artifact and refusing the release that carries it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Kind {
	/// The node binary, one per arch. What self-update replaces.
	#[default]
	Node,
	/// The filesystem door (`dacru/`), one per arch. A client binary like
	/// the node: downloaded, `chmod +x`, run — never staged by self-update.
	Dacru,
	/// A desktop app bundle (a pacman package, dmg, msi …).
	Desktop,
	/// The family's own signed Android package, installed from the node.
	Apk,
	/// A file of the household's pacman repo (`/release/arch/`): the
	/// `repo-add` metadata beside the package. The package itself rides as
	/// [`Kind::Desktop`] — one bundle per triple — so this kind carries only
	/// what pacman reads to find it.
	Arch,
	/// A kind some newer build publishes and this one has no name for.
	/// Carried, shown, and skipped — never staged, never executable.
	Other(String),
}

impl Kind {
	/// The wire name. Borrowed, not `'static`: an unknown kind's name lives
	/// in the value, and spelling it back exactly is what keeps the
	/// signature verifiable.
	pub fn as_str(&self) -> &str {
		match self {
			Self::Node => "node",
			Self::Dacru => "dacru",
			Self::Desktop => "desktop",
			Self::Apk => "apk",
			Self::Arch => "arch",
			Self::Other(name) => name,
		}
	}

	/// True when this build has no idea what the artifact is for.
	pub fn is_unknown(&self) -> bool { matches!(self, Self::Other(_)) }

	/// A kind name read off a signed document. Unknown is a *value* here,
	/// not an error — see the type's own note. A known name never becomes
	/// [`Self::Other`], so no two values can ever spell the same kind.
	fn from_wire(v: &str) -> Self {
		v.parse().unwrap_or_else(|_| Self::Other(v.to_owned()))
	}

	/// The permission bits a staged artifact gets.
	pub fn mode(&self) -> u32 {
		match self {
			Self::Node | Self::Dacru => 0o755,
			// An unknown kind never gets the executable bit. This build cannot
			// know what the file is, and nothing here will run it.
			Self::Desktop | Self::Apk | Self::Arch | Self::Other(_) => 0o644,
		}
	}

	/// What a browser or a phone should be told this is.
	pub fn content_type(&self) -> &'static str {
		match self {
			Self::Apk => "application/vnd.android.package-archive",
			_ => "application/octet-stream",
		}
	}
}

// A hand-written codec rather than a derive, and the asymmetry is the
// point: what a *publisher* types is checked, what a signed *document*
// says is preserved. See [`Kind::Other`] and [`Kind::from_str`].
impl Serialize for Kind {
	fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
		s.serialize_str(self.as_str())
	}
}

impl<'de> Deserialize<'de> for Kind {
	fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
		Ok(Self::from_wire(&String::deserialize(d)?))
	}
}

impl FromStr for Kind {
	type Err = PoolError;
	/// Strict, and deliberately so: this is what a maintainer types at
	/// `--artifact` and what a `{kind}` URL segment carries. A typo there is
	/// a mistake to refuse, not a kind to invent. Leniency belongs only
	/// where a signed document from a newer build is speaking.
	fn from_str(v: &str) -> PoolResult<Self> {
		match v {
			"node" => Ok(Self::Node),
			"dacru" => Ok(Self::Dacru),
			"desktop" => Ok(Self::Desktop),
			"apk" => Ok(Self::Apk),
			"arch" => Ok(Self::Arch),
			_ => Err(PoolError::Format(format!(
				"'{v}' is not an artifact kind; want node, dacru, desktop, apk or arch"
			))),
		}
	}
}

impl fmt::Display for Kind {
	// `pad`, not `write_str`: the artifact table gives this a width, and a
	// Display that ignores one silently un-aligns every column after it.
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.pad(self.as_str()) }
}

/// One built file, in the pool.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Artifact {
	pub kind: Kind,
	/// A Rust triple for a binary, the platform for a bundle.
	pub target: String,
	/// The filename it is written as.
	pub name: String,
	/// `blake3` of the *sealed* bytes — the pool address, which is what
	/// makes a pull self-verifying with no key at all.
	pub address: Address,
	/// Plaintext length.
	pub bytes: u64,
	/// `blake3` of the *plaintext* — what `b3sum` prints, so a human can
	/// check a file they downloaded against the head.
	#[serde(with = "hex::serde")]
	pub digest: [u8; 32],
	pub mode: u32,
}

/// **The readers-first wave**, root-signed so the publisher decides it and
/// no node can talk itself into going first.
///
/// "Install me only once this many readers have beaconed the previous
/// version healthy." The field was reserved and refused in chapter 2 so
/// that turning the wave on would be a *value* in a field that already
/// exists rather than a format change; chapter 3 spends that reserve.
///
/// `pool` does not know what a beacon is — counting them is the wire's job
/// ([`Gate::satisfied`] takes the count). What lives here is the rule the
/// publisher signed, so a node cannot rewrite its own release order.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Gate {
	/// Which beacon decides — the build string a reader must be reporting
	/// before it counts as having survived this release.
	pub beacon: String,
	/// How many healthy readers the wave waits for.
	pub readers: u32,
	/// Seconds after which the wave proceeds anyway.
	///
	/// **A dead peer must not pin the fleet.** Without this, one box under a
	/// bed keeps a security fix off every other box in the family forever,
	/// which is a worse failure than an unwitnessed update. `0` means "no
	/// grace", which is the one setting a publisher should have to type out.
	#[serde(default = "default_grace")]
	pub grace_secs: u64,
	/// Whether the node that *owns* a dataset goes last. It should: an owner
	/// that breaks takes writes down with it, a reader that breaks takes
	/// only itself.
	#[serde(default = "yes")]
	pub owner_last: bool,
}

fn default_grace() -> u64 { 6 * 60 * 60 }
fn yes() -> bool { true }

impl Gate {
	/// May this node install now?
	///
	/// `healthy_readers` is how many *other* nodes have beaconed
	/// [`Gate::beacon`]; `waited_secs` is how long this node has been
	/// waiting. `i_own_something` is what makes the owner go last.
	///
	/// Deliberately a pure function over counts: the wire counts beacons,
	/// `pool` decides, and neither has to know how the other works. That is
	/// also what makes the ordering testable without a network.
	pub fn satisfied(
		&self,
		healthy_readers: u32,
		waited_secs: u64,
		i_own_something: bool,
	) -> bool {
		// The grace window is the escape hatch, and it is checked first so a
		// fleet with a corpse in it still converges.
		if self.grace_secs > 0 && waited_secs >= self.grace_secs {
			return true;
		}
		// A node that owns nothing updates on sight of the head: it is the
		// reader whose survival everyone else is waiting to see.
		if !i_own_something {
			return true;
		}
		if !self.owner_last {
			return true;
		}
		healthy_readers >= self.readers
	}
}

/// Where a release document comes from. Root-signed, because it is the one
/// thing that keeps a seed's document from passing as a channel head: the
/// seed is a real root-signed release minus its node rows, and it rides in
/// every distributed binary, so its bytes are public. Without this, anyone
/// could lift a seed's document out of a build and carrier-sign a head at
/// the very sequence the next publish means to take — first-writer-wins
/// would wedge the channel with a node-less release. [`SignedRelease::check`]
/// refuses a [`Provenance::Seed`] document for that reason.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Provenance {
	/// A channel head a publisher signed and landed. The default, and the
	/// only value a channel head may carry.
	#[default]
	Published,
	/// The release a node binary carries in its seed, served from the build
	/// itself until a published head takes over
	/// (`slepau/talebox/src/release.rs`).
	Seed,
}

/// What a channel points at.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Release {
	/// First field on purpose: the version is the first thing a reader from
	/// the future needs.
	pub format: u32,
	pub channel: String,
	/// The channel sequence. This is what cannot go backwards, and it is
	/// checked against the head this document rode in on.
	pub seq: u64,
	pub version: String,
	/// The head format the shipped build writes.
	pub pool_format: u32,
	pub built_secs: u64,
	pub artifacts: Vec<Artifact>,
	/// A deliberate downgrade: an older version, published forward.
	#[serde(default)]
	pub rollback: bool,
	/// The wave's rule, if the publisher set one. See [`Gate`].
	#[serde(default)]
	pub gate: Option<Gate>,
	pub notes: String,
	/// See [`Provenance`]. Serialized, so a client reading `/release/latest`
	/// from a seeded box can say which of the two it is looking at; signed,
	/// so it cannot be relabelled in flight.
	#[serde(default)]
	pub provenance: Provenance,
}

impl Release {
	/// The artifact for one kind and target, if this release carries one.
	pub fn pick(&self, kind: &Kind, target: &str) -> Option<&Artifact> {
		self
			.artifacts
			.iter()
			.find(|a| &a.kind == kind && a.target == target)
	}

	/// What the root key actually signs.
	///
	/// A byte concatenation rather than the document's JSON, for the same
	/// reason [`crate::head::Head::signing_payload`] is: serde field order
	/// is not a wire format. The domain string keeps these bytes from ever
	/// verifying as a head, and a head's from ever verifying as a release.
	pub fn signing_payload(&self) -> Vec<u8> {
		// Length prefixes are u32 by design; `publish` refuses anything close,
		// so a truncating cast here is a caller bug, not a wire state.
		debug_assert!(self.artifacts.len() as u64 <= u32::MAX as u64);
		let mut out = Vec::with_capacity(128 + 128 * self.artifacts.len());
		out.extend_from_slice(b"talebox-release-v1");
		out.extend_from_slice(&self.format.to_le_bytes());
		push_str(&mut out, &self.channel);
		out.extend_from_slice(&self.seq.to_le_bytes());
		push_str(&mut out, &self.version);
		out.extend_from_slice(&self.pool_format.to_le_bytes());
		out.extend_from_slice(&self.built_secs.to_le_bytes());
		out.extend_from_slice(&(self.artifacts.len() as u32).to_le_bytes());
		for artifact in &self.artifacts {
			push_str(&mut out, artifact.kind.as_str());
			push_str(&mut out, &artifact.target);
			push_str(&mut out, &artifact.name);
			out.extend_from_slice(artifact.address.as_bytes());
			out.extend_from_slice(&artifact.bytes.to_le_bytes());
			out.extend_from_slice(&artifact.digest);
			out.extend_from_slice(&artifact.mode.to_le_bytes());
		}
		out.push(self.rollback as u8);
		// The `None` branch is byte-identical to chapter 2's, so every
		// signature published before the wave existed still verifies. The
		// `Some` branch grew two fields, which costs nothing: a gate was
		// refused outright until now, so no signed release in the world
		// carries one.
		match &self.gate {
			None => out.push(0),
			Some(gate) => {
				out.push(1);
				push_str(&mut out, &gate.beacon);
				out.extend_from_slice(&gate.readers.to_le_bytes());
				out.extend_from_slice(&gate.grace_secs.to_le_bytes());
				out.push(gate.owner_last as u8);
			},
		}
		push_str(&mut out, &self.notes);
		// Provenance rides last, and only when it is not `Published`: a
		// published document's payload is byte-for-byte the one every
		// release already in the world was signed over, so no old signature
		// is disturbed. A seed's payload grows one byte, which is what makes
		// the label as unforgeable as the rest of the document.
		if self.provenance == Provenance::Seed {
			out.push(1);
		}
		out
	}
}

fn push_str(out: &mut Vec<u8>, value: &str) {
	debug_assert!(
		value.len() as u64 <= u32::MAX as u64,
		"signing-payload strings are u32-prefixed"
	);
	out.extend_from_slice(&(value.len() as u32).to_le_bytes());
	out.extend_from_slice(value.as_bytes());
}

/// A [`Release`] plus the root key that vouches for it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SignedRelease {
	pub release: Release,
	/// The release root's Ed25519 public key.
	#[serde(with = "hex::serde")]
	pub root: [u8; 32],
	#[serde(with = "hex::serde")]
	pub sig: [u8; 64],
}

/// Just enough of a document to read its format, for a document this build
/// may not be able to parse at all.
#[derive(Deserialize)]
struct FormatPeek {
	release: FormatOnly,
}
#[derive(Deserialize)]
struct FormatOnly {
	#[serde(default)]
	format: u32,
}

impl SignedRelease {
	/// Checks the signature against `root` — the key the *caller* trusts,
	/// not the one the document carries.
	pub fn verify(&self, root: &[u8; 32]) -> PoolResult<()> {
		if self.root != *root {
			return Err(PoolError::Signature(
				"Release signed by a key that is not the family's release root",
			));
		}
		if self.release.format > RELEASE_FORMAT {
			return Err(PoolError::FromTheFuture {
				what: "release",
				found: self.release.format,
				understood: RELEASE_FORMAT,
			});
		}
		let key = VerifyingKey::from_bytes(root)
			.map_err(|_| PoolError::Signature("Release root key is not a valid Ed25519 key"))?;
		key
			.verify(
				&self.release.signing_payload(),
				&Signature::from_bytes(&self.sig),
			)
			.map_err(|_| PoolError::Signature("Release signature does not verify"))
	}

	/// The root signature, the ordering and the channel name — everything that
	/// makes a document the release a given head claims, once a root is
	/// trusted. [`Channel::read`] checks against the box's `release.pub`;
	/// offline `verify` has no keyring to name a root with, so it checks the
	/// root the document itself carries and says so (`crate::exit::check_channel_document`).
	pub fn check(
		&self,
		root: &[u8; 32],
		channel: &str,
		head: &SignedHead,
	) -> PoolResult<()> {
		self.verify(root)?;
		// A seed's document is genuine — root-signed, same channel, same
		// sequence — and rides in every distributed binary. It is refused
		// here, at the one door a channel head comes through, so it can
		// never be carrier-signed into the sequence the next publish means
		// to take (`Provenance`).
		if self.release.provenance == Provenance::Seed {
			return Err(PoolError::Refused(
				"This is the release a build carries in its seed, not a channel head \
				 \u{2014} a seed never lands in a channel (docs/talebox_release.md, 'The \
				 seed')"
					.into(),
			));
		}
		if self.release.seq != head.head.seq {
			return Err(PoolError::Refused(format!(
				"Release {} of '{}' says seq {}, but rode in on head seq {} \u{2014} the \
				 root signs the ordering, so this one is refused",
				self.release.version, channel, self.release.seq, head.head.seq
			)));
		}
		if self.release.channel != channel {
			return Err(PoolError::Refused(format!(
				"Release {} says channel '{}', but it is in '{}'",
				self.release.version, self.release.channel, channel
			)));
		}
		Ok(())
	}

	/// The format is read before the document is parsed, so a release this
	/// build is too old to understand says exactly that instead of "missing
	/// field `channel` at line 1 column 37".
	pub fn from_json(bytes: &[u8]) -> PoolResult<Self> {
		if let Ok(peek) = serde_json::from_slice::<FormatPeek>(bytes)
			&& peek.release.format > RELEASE_FORMAT
		{
			return Err(PoolError::FromTheFuture {
				what: "release",
				found: peek.release.format,
				understood: RELEASE_FORMAT,
			});
		}
		serde_json::from_slice(bytes)
			.map_err(|e| PoolError::Format(format!("release document: {e}")))
	}

	pub fn to_json(&self) -> PoolResult<Vec<u8>> {
		serde_json::to_vec_pretty(self)
			.map_err(|e| PoolError::Format(format!("release document: {e}")))
	}
}

// ── naming ─────────────────────────────────────────────────────────────

/// Channel names are dataset names with a prefix, so they're kept boring:
/// 24 chars leaves `release_` room inside a 32-char dataset name.
pub fn check_channel(channel: &str) -> PoolResult<()> {
	let ok = (1..=24).contains(&channel.len())
		&& channel
			.bytes()
			.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
	if ok {
		Ok(())
	} else {
		Err(PoolError::Format(format!(
			"Channel '{channel}' isn't 1-24 chars of [a-z0-9_]"
		)))
	}
}

pub fn channel_dataset(channel: &str) -> String { format!("{CHANNEL_PREFIX}{channel}") }

/// Whether a dataset is a release channel. One string comparison, which is
/// what lets [`Pool::blobs_of`] ask every head about artifacts for free.
pub fn is_channel_dataset(dataset: &str) -> bool { dataset.starts_with(CHANNEL_PREFIX) }

/// This machine's Rust target triple.
///
/// Composed from `cfg!` rather than read from a build script: the triple is
/// a label matched against what a publisher typed, so being wrong is a
/// "no artifact for this target" error, never a mis-installed binary.
pub fn host_target() -> String {
	const SUFFIX: &str = if cfg!(target_os = "android") {
		"linux-android"
	} else if cfg!(target_os = "linux") {
		if cfg!(target_env = "musl") {
			"unknown-linux-musl"
		} else {
			"unknown-linux-gnu"
		}
	} else if cfg!(target_os = "macos") {
		"apple-darwin"
	} else if cfg!(target_os = "ios") {
		"apple-ios"
	} else if cfg!(target_os = "windows") {
		if cfg!(target_env = "gnu") {
			"pc-windows-gnu"
		} else {
			"pc-windows-msvc"
		}
	} else {
		"unknown-unknown"
	};
	format!("{}-{SUFFIX}", std::env::consts::ARCH)
}

/// Compares two version strings by their numeric parts, left to right.
///
/// Not semver: `0.4.2-rc1` sorts *after* `0.4.2` because its digits do.
/// Deliberate — the alternative is a semver dependency for one comparison,
/// and a channel that only ever ships plain `x.y.z` never notices.
pub fn version_cmp(a: &str, b: &str) -> Ordering {
	let (x, y) = (version_parts(a), version_parts(b));
	for i in 0..x.len().max(y.len()) {
		let ord = x
			.get(i)
			.copied()
			.unwrap_or(0)
			.cmp(&y.get(i).copied().unwrap_or(0));
		if ord != Ordering::Equal {
			return ord;
		}
	}
	a.cmp(b)
}

fn version_parts(version: &str) -> Vec<u64> {
	version
		.split(|c: char| !c.is_ascii_digit())
		.filter(|part| !part.is_empty())
		.filter_map(|part| part.parse().ok())
		.collect()
}

/// The refusal a version that is not newer than the head gets, in one
/// place because two callers word it: [`Channel::publish`] and `gate`
/// (`pool/src/cli.rs`), which exists to give the *same* refusal before
/// anything is built.
///
/// The two cases want opposite advice, and one sentence for both was the
/// bug: an *older* version is `--rollback` doing its job, while the version
/// already at the head wants a bumped Cargo.toml. Telling that maintainer to
/// publish with `--rollback` was worse than unhelpful — it is allowed, and
/// it signs the identical build as a rollback, which every node behind the
/// head then takes as an update to the build it is already running.
pub fn not_newer(channel: &str, shipped: &str, asked: &str) -> PoolError {
	match version_cmp(asked, shipped) {
		Ordering::Equal => PoolError::Refused(format!(
			"'{channel}' already ships {shipped} — that is the version at the head, not \
			 one behind it, and a release needs a new one. Bump the version in Cargo.toml \
			 *and* app/Cargo.toml (the head builds from the first, the APK's versionCode \
			 and the shell's own version from the second) and publish again. \
			 `release rollback` is what moves a channel back."
		)),
		_ => PoolError::Refused(format!(
			"'{channel}' already ships {shipped}, and {asked} is not newer. Publish it with \
			 --rollback if a rollback is what you mean; otherwise --version is a typo."
		)),
	}
}

/// A version as one number, for a vreji column: `0.4.2` \u{2192} 4002.
///
/// vreji records are five `u64`s, so "rolled back from 0.2.0 to 0.1.0" has
/// to be numbers or it isn't in the record at all.
pub fn version_number(version: &str) -> u64 {
	version_parts(version)
		.into_iter()
		.take(3)
		.chain([0, 0, 0])
		.take(3)
		.fold(0u64, |acc, part| acc * 1000 + part.min(999))
}

// ── publishing ─────────────────────────────────────────────────────────

/// A built file on the maintainer's disk, on its way into the pool.
#[derive(Clone, Debug)]
pub struct NewArtifact {
	pub kind: Kind,
	pub target: String,
	pub path: PathBuf,
	/// What it is installed as. Defaults to the file's own name.
	pub name: Option<String>,
}

impl NewArtifact {
	/// `<kind>:<target>:<path>` — the `--artifact` spelling.
	pub fn parse(spec: &str) -> PoolResult<Self> {
		let bad = || {
			PoolError::Format(format!(
				"'{spec}' isn't <kind>:<target>:<path>, e.g. \
				 node:x86_64-unknown-linux-gnu:target/release/talebox"
			))
		};
		let mut parts = spec.splitn(3, ':');
		let (kind, target, path) = (
			parts.next().ok_or_else(bad)?,
			parts.next().ok_or_else(bad)?,
			parts.next().ok_or_else(bad)?,
		);
		if target.is_empty() || path.is_empty() {
			return Err(bad());
		}
		Ok(Self {
			kind: kind.parse()?,
			target: target.into(),
			path: path.into(),
			name: None,
		})
	}
}

/// `release publish` in struct form.
#[derive(Clone, Debug)]
pub struct PublishOptions {
	pub version: String,
	pub artifacts: Vec<NewArtifact>,
	pub notes: String,
	/// Publish a version that isn't newer, on purpose.
	pub rollback: bool,
	/// The head format the shipped build writes. Defaults to this build's.
	pub pool_format: u32,
	/// The readers-first wave, if the publisher sets one. See [`Gate`].
	pub gate: Option<Gate>,
}

impl Default for PublishOptions {
	fn default() -> Self {
		Self {
			version: String::new(),
			artifacts: vec![],
			notes: String::new(),
			rollback: false,
			pool_format: HEAD_FORMAT,
			gate: None,
		}
	}
}

/// What one publish did. Everything a `release_publish` vreji record wants.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Published {
	pub channel: String,
	pub version: String,
	pub seq: u64,
	pub rollback: bool,
	/// The version this one replaces, if the channel had ever moved.
	pub replaced: Option<String>,
	pub artifacts: Vec<Artifact>,
	pub bytes: u64,
	/// Artifacts the pool didn't already hold — a re-publish of the same
	/// build costs nothing.
	pub new_blobs: usize,
	/// `kind/target` pairs the replaced release carried and this one doesn't.
	/// Publishing fewer artifacts is legal — and usually a forgotten flag: a
	/// phone mid-update finds the new version with no APK behind it. Said out
	/// loud, never refused.
	pub dropped: Vec<String>,
	pub secs: u64,
}

// ── the channel ────────────────────────────────────────────────────────

/// One channel of one pool, verified against one root key.
pub struct Channel<'a> {
	pool: &'a Pool,
	root: [u8; 32],
	name: String,
	dataset: String,
}

impl<'a> Channel<'a> {
	pub fn open(pool: &'a Pool, root: [u8; 32], name: &str) -> PoolResult<Self> {
		check_channel(name)?;
		let dataset = channel_dataset(name);
		Heads::check_name(&dataset)?;
		Ok(Self {
			pool,
			root,
			name: name.into(),
			dataset,
		})
	}

	pub fn name(&self) -> &str { &self.name }
	pub fn dataset(&self) -> &str { &self.dataset }
	pub fn root(&self) -> [u8; 32] { self.root }
	pub fn pool(&self) -> &Pool { self.pool }

	/// The document one head carries, fully checked.
	///
	/// The root signature is checked against the key this channel was
	/// opened with, and the document's own sequence against the head's: the
	/// root signs the ordering, the node only carries it, so a genuine
	/// release replayed at a sequence its publisher never signed for is
	/// refused.
	pub fn read(&self, head: &SignedHead) -> PoolResult<SignedRelease> {
		let signed = SignedRelease::from_json(&self.pool.restore_head(head)?)?;
		signed.check(&self.root, &self.name, head)?;
		Ok(signed)
	}

	/// Judges a channel head that arrived from somewhere else — the wire, a
	/// pocket — *before* it lands (POOL-2's accept-time half).
	///
	/// Anyone can carrier-sign a channel head, and nothing about one is
	/// authentic until the root-signed document inside verifies. So the
	/// verdict is [`Channel::read`]'s, sorted by what a refusal means: a
	/// document that is here and wrong is junk that must not land; a
	/// document that isn't here yet is not a verdict at all. Heads travel
	/// ahead of their blobs (`common::gossip::wants`: "a manifest that never
	/// arrived is itself the want"), so a legitimate release and junk with a
	/// made-up manifest look identical for a while — only [`Pool::gc`] can
	/// tell them apart, by waiting.
	pub fn vet(&self, head: &SignedHead) -> Carried {
		match self.read(head) {
			Ok(signed) => Carried::Release(signed),
			// Blobs not here, a disk that won't answer, a format this build
			// can't read: none of them is the head's fault, and every one is
			// a question a later pass can answer
			Err(
				err @ (PoolError::NotFound(_)
				| PoolError::Io(_)
				| PoolError::FromTheFuture { .. }),
			) => Carried::Pending(err),
			Err(err) => Carried::Junk(err),
		}
	}

	/// What the channel points at now: the newest head whose document parses,
	/// root-verifies, and rides at the sequence it signed.
	///
	/// Anyone can carrier-sign a channel head, so junk above the real release
	/// — a stranger's head at a huge sequence, a torn document, a replayed
	/// seq — is skipped with a warning, never an error: "stop serving
	/// updates" must not be something a stranger can write into the heads
	/// folder. When *nothing* believes, the newest refusal is returned, so a
	/// family on a future format hears "upgrade first", not "never
	/// published".
	pub fn latest(&self) -> PoolResult<Option<SignedRelease>> {
		match self.read_down(|_| true)? {
			(Some(signed), _) => Ok(Some(signed)),
			(None, Some(refusal)) => Err(refusal),
			(None, None) => Ok(None),
		}
	}

	/// The walk under [`Channel::latest`], [`Channel::publish`] and
	/// [`Channel::roll_the_head_back`]: heads newest-first, [`Channel::read`]
	/// each, skip what doesn't hold with a warning, and return the first
	/// believable document `want` takes — plus the newest refusal, for
	/// callers that need to say why nothing was believable.
	fn read_down(
		&self,
		mut want: impl FnMut(&SignedRelease) -> bool,
	) -> PoolResult<(Option<SignedRelease>, Option<PoolError>)> {
		let mut refusal = None;
		for head in self.pool.heads().all(&self.dataset)?.iter().rev() {
			match self.read(head) {
				Ok(signed) if want(&signed) => return Ok((Some(signed), refusal)),
				Ok(_) => {},
				Err(e) => {
					warn!("Skipping {} seq {}: {e}", self.dataset, head.head.seq);
					refusal.get_or_insert(e);
				},
			}
		}
		Ok((None, refusal))
	}

	/// Every retained release, oldest first. Lenient, because this is the
	/// history a human reads and one bad document must not hide the rest.
	pub fn all(&self) -> PoolResult<Vec<SignedRelease>> {
		let mut out = vec![];
		for head in self.pool.heads().all(&self.dataset)? {
			match self.read(&head) {
				Ok(signed) => out.push(signed),
				Err(e) => warn!("Ignoring {} seq {}: {e}", self.dataset, head.head.seq),
			}
		}
		Ok(out)
	}

	/// The sequence the next publish on this channel lands at: one past the
	/// highest head **file**, believable or not.
	///
	/// A channel's sequences are first-writer-wins, and a head file occupies
	/// its number even when no release can be read out of it — a stranger's
	/// carrier head, a torn document. [`Pool::snapshot_at`] hands out
	/// exactly `max_seq_on_disk + 1` for a channel (`Heads::accept_next`),
	/// so a publish climbs over spam instead of taking the seat below it.
	/// [`Channel::publish`] and [`seed::build`] both sign at this number, so
	/// a seed and the publish that follows agree on the sequence even with
	/// junk in the channel.
	///
	/// The top of the space is the one refusal: nothing can land above
	/// `u64::MAX`, and only deleting the head file that sits there fixes it.
	pub fn next_seq(&self) -> PoolResult<u64> {
		let heads = self.pool.heads().all_checked(&self.dataset)?;
		let highest = heads
			.believed
			.iter()
			.map(|signed| signed.head.seq)
			.chain(heads.unbelievable.iter().map(|(seq, _)| *seq))
			.max()
			.unwrap_or(0);
		highest.checked_add(1).ok_or_else(|| self.at_the_top())
	}

	/// The channel is at the top of the sequence space, so there is no next
	/// free seat. Only a human deleting the head file there fixes it.
	fn at_the_top(&self) -> PoolError {
		PoolError::Refused(format!(
			"'{}' has a head at sequence {}, the last one there is \u{2014} nothing can \
			 be published above it. Delete that head file and publish again.",
			self.name,
			u64::MAX
		))
	}

	/// Seals the built files into the pool and root-signs a channel head.
	pub fn publish(&self, key: &RootKey, opts: &PublishOptions) -> PoolResult<Published> {
		self.needs_root(key)?;
		if opts.version.trim().is_empty() {
			return Err(PoolError::Format("A release needs a --version".into()));
		}
		if opts.artifacts.is_empty() {
			return Err(PoolError::Refused(
				"A release with no artifacts is not a release".into(),
			));
		}
		// The signing payload length-prefixes both of these with a u32
		if opts.notes.len() as u64 > u32::MAX as u64
			|| opts.artifacts.len() as u64 > u32::MAX as u64
		{
			return Err(PoolError::Refused(
				"Notes and artifact lists are u32-prefixed in the signing payload; this \
				 release would not round-trip"
					.into(),
			));
		}
		// Junk in the walk is tolerated here on purpose: a spammed channel
		// must still be publishable, or the spam wins.
		let (current, _) = self.read_down(|_| true)?;
		if let Some(cur) = &current {
			let asked = &opts.version;
			let shipped = &cur.release.version;
			// `Equal` is refused whatever the flags say: a `--rollback` publish of
			// the version already at the head is not a rollback, it is a second
			// head at the next sequence carrying the *same* build, labelled a
			// rollback (`Release::rollback`, which `release show` prints) and read
			// as an update by every node behind the head.
			if version_cmp(asked, shipped) == Ordering::Equal {
				return Err(not_newer(&self.name, shipped, asked));
			}
			if !opts.rollback && version_cmp(asked, shipped) == Ordering::Less {
				return Err(not_newer(&self.name, shipped, asked));
			}
		}
		// The sequence this publish lands at, walked and refused up front:
		// sealing is the expensive half of a publish, and a full channel
		// must not spend it only to be turned away.
		let seq = self.next_seq()?;

		let mut artifacts = vec![];
		let mut new_blobs = 0usize;
		for new in &opts.artifacts {
			let (artifact, fresh) = self.seal_artifact(new)?;
			new_blobs += usize::from(fresh);
			artifacts.push(artifact);
		}

		// What the previous release shipped that this one doesn't. A rollback
		// reuses an older artifact set on purpose, so it isn't asked.
		let dropped = if opts.rollback {
			vec![]
		} else {
			current
				.iter()
				.flat_map(|c| &c.release.artifacts)
				.filter(|prev| {
					!artifacts
						.iter()
						.any(|a| a.kind == prev.kind && a.target == prev.target)
				})
				.map(|prev| format!("{}/{}", prev.kind.as_str(), prev.target))
				.collect()
		};

		let replaced = current.map(|c| c.release.version);
		self.sign_and_put(key, seq, replaced, new_blobs, dropped, |seq| Release {
			format: RELEASE_FORMAT,
			channel: self.name.clone(),
			seq,
			version: opts.version.clone(),
			pool_format: opts.pool_format,
			built_secs: now_secs(),
			artifacts: artifacts.clone(),
			rollback: opts.rollback,
			gate: opts.gate.clone(),
			notes: opts.notes.clone(),
			provenance: Provenance::Published,
		})
	}

	/// *"Fleet-wide rollback = point the head back."*
	///
	/// A rewind is somebody replaying an old head, and a channel's taken
	/// sequences refuse it. Pointing back moves the sequence **forward** to a
	/// new, root-signed head carrying the build before this one, verbatim —
	/// so every node takes it at its next check, and doing it twice puts you
	/// back where you started. A `git revert`, not a stack.
	pub fn roll_the_head_back(&self, key: &RootKey) -> PoolResult<Published> {
		self.needs_root(key)?;
		// One walk, stopping at the first build behind the current one — not
		// `all()`, which would restore the whole retained history.
		let mut newest: Option<SignedRelease> = None;
		let (target, _) = self.read_down(|signed| match &newest {
			None => {
				newest = Some(signed.clone());
				false
			},
			Some(cur) => signed.release.version != cur.release.version,
		})?;
		let current = newest
			.ok_or_else(|| {
				PoolError::Refused(format!("'{}' has never been published to", self.name))
			})?
			.release;
		let target = target
			.ok_or_else(|| {
				PoolError::Refused(format!(
					"'{}' has only ever shipped {} \u{2014} there is nothing behind it",
					self.name, current.version
				))
			})?
			.release;

		// A head that stages into a NotFound is worse than a refusal here
		for artifact in &target.artifacts {
			if !self.pool.store().has(&artifact.address) {
				return Err(PoolError::Refused(format!(
					"{} is the build before {}, but its {} artifact is no longer in the \
					 pool \u{2014} publish that build again instead",
					target.version, current.version, artifact.name
				)));
			}
		}

		self.sign_and_put(
			key,
			self.next_seq()?,
			Some(current.version.clone()),
			// Nothing is sealed: a rollback re-signs the artifacts a past
			// release already put in the pool, byte for byte
			0,
			vec![],
			|seq| Release {
				format: RELEASE_FORMAT,
				channel: self.name.clone(),
				seq,
				version: target.version.clone(),
				pool_format: target.pool_format,
				built_secs: now_secs(),
				artifacts: target.artifacts.clone(),
				rollback: true,
				gate: None,
				notes: format!(
					"rollback: {} replaced {} at seq {}",
					current.version, target.version, current.seq
				),
				provenance: Provenance::Published,
			},
		)
	}

	/// The shared spine of [`Channel::publish`] and
	/// [`Channel::roll_the_head_back`]: sign the document at a sequence, seal
	/// it, and land the head at exactly that sequence — or re-sign at the
	/// next free one and try again, bounded.
	///
	/// `seq` is the first sequence to try, straight from
	/// [`Channel::next_seq`]. [`Pool::snapshot_at`] refuses before anything
	/// lands, so a race — a concurrent publish, carrier spam — can never
	/// leave a durable head whose document signs a different sequence.
	fn sign_and_put(
		&self,
		key: &RootKey,
		seq: u64,
		replaced: Option<String>,
		new_blobs: usize,
		dropped: Vec<String>,
		make: impl Fn(u64) -> Release,
	) -> PoolResult<Published> {
		self.needs_root(key)?;
		let full = || self.at_the_top();
		let mut seq = seq;
		for _ in 0..PUT_TRIES {
			let signed = key.sign(make(seq));
			let plain = signed.to_json()?;
			match self
				.pool
				.snapshot_at(&self.dataset, &plain, &Budget::unlimited(), seq)
			{
				Ok(_) => {
					let release = signed.release;
					return Ok(Published {
						channel: self.name.clone(),
						version: release.version,
						seq: release.seq,
						rollback: release.rollback,
						replaced,
						bytes: release.artifacts.iter().map(|a| a.bytes).sum(),
						artifacts: release.artifacts,
						new_blobs,
						dropped,
						secs: now_secs(),
					});
				},
				// Somebody took the seat between the walk and the seal — sign
				// the next free one and try again
				Err(PoolError::StaleSeq { have, .. }) => {
					seq = have.checked_add(1).ok_or_else(full)?;
				},
				Err(e) => return Err(e),
			}
		}
		Err(PoolError::Refused(format!(
			"'{}' kept moving underneath this publish; gave up after {PUT_TRIES} tries",
			self.name
		)))
	}

	/// Publishing in any form needs the channel's own release root key.
	fn needs_root(&self, key: &RootKey) -> PoolResult<()> {
		if key.public() != self.root {
			return Err(PoolError::Signature(
				"Publishing needs this channel's own release root key",
			));
		}
		Ok(())
	}

	/// Is there anything here that this node should be running?
	///
	/// Never fails: a channel it cannot read is [`Verdict::Refused`] with
	/// the reason, and the node carries on with the build it has.
	pub fn check(&self, running: &str, boots: Option<&Boots>) -> Check {
		let mut check = Check {
			channel: self.name.clone(),
			running: running.into(),
			verdict: Verdict::Unpublished,
			head: None,
		};
		let release = match self.latest() {
			Err(e) => {
				check.verdict = Verdict::Refused(e.to_string());
				return check;
			},
			Ok(None) => return check,
			Ok(Some(signed)) => signed.release,
		};

		check.verdict = if boots.is_some_and(|b| b.is_poisoned(&release.version)) {
			Verdict::Poisoned(release.version.clone())
		} else if release.version == running {
			Verdict::UpToDate
		} else if release.rollback
			|| version_cmp(&release.version, running) == Ordering::Greater
		{
			Verdict::Update {
				version: release.version.clone(),
				rollback: release.rollback,
			}
		} else {
			Verdict::Ahead(release.version.clone())
		};
		check.head = Some(release);
		check
	}

	/// Pull the artifact, check its address, check the root signature, and
	/// write it beside the current binary. Nothing is executed.
	///
	/// The pull is verified *before* the staging area is touched, so a failed
	/// stage never costs the binary a previous one verified. The write is
	/// `.part`-then-rename with an fsync, so a torn stage — power loss
	/// included — never leaves anything that looks complete enough to exec,
	/// and what was staged is recorded beside it for [`Updater::promote`] to
	/// re-check.
	pub fn stage(&self, updater: &Updater, want: &Want) -> PoolResult<Staged> {
		if want.kind != Kind::Node {
			return Err(PoolError::Refused(format!(
				"Staging puts the node binary in place; a {} is fetched \
				 (`release fetch`), not staged",
				want.kind
			)));
		}
		let release = self
			.latest()?
			.ok_or_else(|| {
				PoolError::Refused(format!("'{}' has never been published to", self.name))
			})?
			.release;

		if !want.force && updater.read_boots()?.is_poisoned(&release.version) {
			return Err(PoolError::Refused(format!(
				"{} is poisoned on this node: it crash-looped here and was rolled back. \
				 Stage it with --force if the machine was the problem, or publish a fix.",
				release.version
			)));
		}
		let target = want.target.clone().unwrap_or_else(host_target);
		let artifact = release
			.pick(&want.kind, &target)
			.ok_or_else(|| {
				PoolError::Refused(format!(
					"{} {} carries no {} artifact for {target}",
					self.name, release.version, want.kind
				))
			})?
			.clone();

		let bytes = self.artifact_bytes(&artifact)?;
		let path = updater.write_next(&bytes, artifact.mode, &release.version)?;
		Ok(Staged {
			channel: self.name.clone(),
			version: release.version,
			rollback: release.rollback,
			pool_format: release.pool_format,
			kind: artifact.kind,
			target: artifact.target,
			path,
			address: artifact.address,
			bytes: artifact.bytes,
			mode: artifact.mode,
		})
	}

	/// One artifact's plaintext, address-verified on the way out.
	///
	/// This is also the whole of "the node serves the family's APK": the
	/// address check needs no key and consults no signature, because the
	/// address *is* `blake3` of the bytes at rest.
	pub fn artifact_bytes(&self, artifact: &Artifact) -> PoolResult<Vec<u8>> {
		let plain = self.pool.get_sealed_in(&self.dataset, &artifact.address)?;
		if plain.len() as u64 != artifact.bytes
			|| blake3::hash(&plain).as_bytes() != &artifact.digest
		{
			return Err(PoolError::Corrupt(artifact.address.to_string()));
		}
		Ok(plain)
	}

	/// One file, sealed whole: the document's row for it and whether the pool
	/// hadn't seen that blob before. [`Channel::publish`] counts the fresh
	/// ones; [`Channel::seal_artifacts`] is the list, and [`seed::build`]
	/// uses it.
	pub fn seal_artifact(&self, new: &NewArtifact) -> PoolResult<(Artifact, bool)> {
		let plain =
			fs::read(&new.path).map_err(|e| PoolError::Io(format!("{:?}: {e}", new.path)))?;
		if plain.is_empty() {
			return Err(PoolError::Refused(format!(
				"{:?} is empty \u{2014} that is a build that didn't happen",
				new.path
			)));
		}
		let name = new
			.name
			.clone()
			.or_else(|| {
				new
					.path
					.file_name()
					.and_then(|n| n.to_str())
					.map(String::from)
			})
			.ok_or_else(|| {
				PoolError::Format(format!("{:?} has no usable filename", new.path))
			})?;
		let (address, fresh) = self.pool.put_artifact(&self.dataset, &plain)?;
		Ok((
			Artifact {
				kind: new.kind.clone(),
				target: new.target.clone(),
				name,
				address,
				bytes: plain.len() as u64,
				digest: *blake3::hash(&plain).as_bytes(),
				mode: new.kind.mode(),
			},
			fresh,
		))
	}

	/// The whole list, every file sealed the way [`Channel::publish`] seals
	/// it — one spelling, [`Channel::seal_artifact`] per file — for a caller
	/// that doesn't need the fresh-blob count ([`seed::build`]).
	pub fn seal_artifacts(&self, opts: &[NewArtifact]) -> PoolResult<Vec<Artifact>> {
		let mut artifacts = Vec::with_capacity(opts.len());
		for new in opts {
			artifacts.push(self.seal_artifact(new)?.0);
		}
		Ok(artifacts)
	}
}

/// Which artifact a node wants.
#[derive(Clone, Debug, Default)]
pub struct Want {
	pub kind: Kind,
	/// `None` is this machine's triple.
	pub target: Option<String>,
	/// Stage a version that crash-looped here before.
	pub force: bool,
}

/// What a check concluded.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
	/// The channel exists but has never moved.
	Unpublished,
	UpToDate,
	/// The channel is *behind* what is running. Not an error and not an
	/// action: a node that got ahead of its channel stays where it is.
	Ahead(String),
	Update {
		version: String,
		rollback: bool,
	},
	/// This exact version crash-looped here and was rolled back.
	Poisoned(String),
	/// Unreadable — from the future, unsigned, corrupt. The node carries on.
	Refused(String),
}

/// What a channel head off the wire is, before it lands — [`Channel::vet`].
// Each arm is a document in hand; boxing one would respell every caller's
// construction and its match for a size hint nothing measures.
#[allow(
	clippy::large_enum_variant,
	reason = "each arm is a document in hand — boxing one respells every construction for a size hint"
)]
#[derive(Debug)]
pub enum Carried {
	/// The document inside reads and root-verifies at the sequence it rode
	/// in on: a release, from anyone's hands.
	Release(SignedRelease),
	/// Can't be judged yet — its manifest or a chunk isn't here, the disk
	/// didn't answer, or the document is from a newer publisher than this
	/// build. Lands, so the want can go out; GC keeps or forgets it.
	Pending(PoolError),
	/// Resolvable and wrong: not a document, not root-signed, the wrong
	/// sequence or channel. Nothing a stranger carries gets to land.
	Junk(PoolError),
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Check {
	pub channel: String,
	pub running: String,
	pub verdict: Verdict,
	/// The release the channel points at, when it could be read.
	pub head: Option<Release>,
}

impl Check {
	/// Whether there is something for a supervisor to do.
	pub fn actionable(&self) -> bool { matches!(self.verdict, Verdict::Update { .. }) }

	/// The version to move to, if any.
	pub fn version(&self) -> Option<&str> {
		match &self.verdict {
			Verdict::Update { version, .. } => Some(version),
			_ => None,
		}
	}
}

/// A verified binary, in place beside the running one but not yet in front
/// of it.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Staged {
	pub channel: String,
	pub version: String,
	pub rollback: bool,
	/// The head format the staged build writes. A number higher than this
	/// build's is the warning that rolling back off it will refuse to load
	/// what it wrote.
	pub pool_format: u32,
	pub kind: Kind,
	pub target: String,
	pub path: PathBuf,
	pub address: Address,
	pub bytes: u64,
	pub mode: u32,
}

// ── the supervisor's side ──────────────────────────────────────────────

/// When a run of bad starts is a crash-loop.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BootPolicy {
	pub tries: u32,
	pub grace_secs: u64,
}

impl Default for BootPolicy {
	fn default() -> Self {
		Self {
			tries: BOOT_TRIES,
			grace_secs: BOOT_GRACE_SECS,
		}
	}
}

/// The boot bookkeeping, beside the binary it is about.
///
/// Small on purpose: which version is in place, when it was installed, how
/// many times it has started without reaching healthy, and which versions
/// have already proved they can't run here.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Boots {
	/// What the binary in place is believed to be.
	pub version: String,
	/// What `<binary>.prev` is — where a rollback lands.
	pub previous: Option<String>,
	/// UNIX seconds of each start that has not reported healthy.
	pub attempts: Vec<u64>,
	/// Versions that crash-looped here. Not staged again without `--force`.
	pub poisoned: Vec<String>,
	pub installed_secs: Option<u64>,
	pub healthy_secs: Option<u64>,
	pub last_rollback: Option<Rollback>,
}

impl Boots {
	pub fn fresh() -> Self { Self::default() }

	/// Reads the state; a fresh one only when there is no file yet.
	///
	/// A file that is there and can't be read is an error, said out loud
	/// and never reset: this is the file that remembers a build crash-looped
	/// here, and reading a torn one as fresh let that build be staged again
	/// without `--force` (POOL-7). The bytes stay for a human to decide from
	/// — the same discipline as a key that won't read (POOL-1).
	pub fn read(path: &Path) -> PoolResult<Self> {
		let bytes = match fs::read(path) {
			Ok(bytes) => bytes,
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::fresh()),
			Err(e) => return Err(PoolError::Io(format!("{path:?}: {e}"))),
		};
		serde_json::from_slice(&bytes).map_err(|e| {
			let why = format!(
				"{path:?}: {e}. Boot state nobody can read is left as it is \u{2014} it may say \
				 a build crash-looped here. Fix it, or delete it once you know which build is \
				 in front and what was poisoned."
			);
			log::error!("{why}");
			PoolError::Format(why)
		})
	}

	pub fn write(&self, path: &Path) -> PoolResult<()> {
		if let Some(parent) = path.parent() {
			mkdir(parent)?;
		}
		let text = serde_json::to_vec_pretty(self)
			.map_err(|e| PoolError::Format(format!("{path:?}: {e}")))?;
		write_atomic(path, &text)
	}

	/// Starts inside the grace window ending at `now`.
	pub fn recent(&self, grace_secs: u64, now: u64) -> usize {
		self
			.attempts
			.iter()
			.filter(|secs| now.saturating_sub(**secs) < grace_secs)
			.count()
	}

	pub fn is_poisoned(&self, version: &str) -> bool {
		self.poisoned.iter().any(|v| v == version)
	}
}

/// A crash-loop, as the supervisor sees it before acting.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Looping {
	pub version: String,
	pub attempts: usize,
	pub grace_secs: u64,
	/// The version a rollback would land on.
	pub to: Option<String>,
	/// Whether there is actually a kept binary to go back to.
	pub can_roll_back: bool,
}

/// A rollback that happened. The caller writes the vreji record off this.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Rollback {
	pub from: String,
	pub to: Option<String>,
	pub attempts: usize,
	pub grace_secs: u64,
	pub secs: u64,
}

impl Rollback {
	/// The five `u64` columns of a `release_rollback` record:
	/// from, to, failed starts, the window, when.
	pub fn vreji(&self) -> [u64; 5] {
		[
			version_number(&self.from),
			self.to.as_deref().map(version_number).unwrap_or(0),
			self.attempts as u64,
			self.grace_secs,
			self.secs,
		]
	}
}

/// A staged binary put in front of the running one.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Promotion {
	/// What was running, when the boot state knew.
	pub from: Option<String>,
	pub to: String,
	pub path: PathBuf,
	/// Where the build being replaced was kept.
	pub previous: PathBuf,
	pub secs: u64,
}

impl Promotion {
	/// `release_update`: from, to, when, 0, 0.
	pub fn vreji(&self) -> [u64; 5] {
		[
			self.from.as_deref().map(version_number).unwrap_or(0),
			version_number(&self.to),
			self.secs,
			0,
			0,
		]
	}
}

/// The binary, the ones beside it, and the boot state.
///
/// Every path is derived from one folder and one filename, so a node that
/// was installed somewhere unusual needs no configuration beyond
/// [`Updater::beside`].
pub struct Updater {
	dir: PathBuf,
	binary: String,
	policy: BootPolicy,
	/// The in-process crash seam: the flip step after which this handle
	/// stops with an error, leaving the disk exactly as a crash there
	/// would. See [`Updater::crash_point`].
	#[cfg(test)]
	interrupt_after: Option<&'static str>,
}

impl Updater {
	pub fn at(dir: impl Into<PathBuf>, binary: &str) -> Self {
		Self {
			dir: dir.into(),
			binary: binary.into(),
			policy: BootPolicy::default(),
			#[cfg(test)]
			interrupt_after: None,
		}
	}

	/// A handle whose next flip dies right after `step` — `intent`, `keep`,
	/// `rename` or `confirm` — by returning an error with the disk left as
	/// is, which is what a crash there leaves. A fresh handle over the same
	/// folder is then "the next boot".
	#[cfg(test)]
	pub(crate) fn interrupted_after(mut self, step: &'static str) -> Self {
		self.interrupt_after = Some(step);
		self
	}

	/// The crash seams a flip passes through, one per step. Two ways to
	/// die here, both leaving the disk exactly as a power cut would:
	///
	/// - `POOL_FLIP_CRASH_AFTER=<step>` in the environment aborts the
	///   process — no destructors, no flushing. What the `talebox` crash
	///   tests set on a real node.
	/// - a handle built with [`Updater::interrupted_after`] returns an
	///   error instead, for a test that re-enters in the same process.
	///
	/// One `getenv` per step, and nothing else on a real box.
	fn crash_point(&self, step: &str) -> PoolResult<()> {
		#[cfg(test)]
		if self.interrupt_after == Some(step) {
			return Err(PoolError::Io(format!(
				"the process died right after `{step}`, as the test asked"
			)));
		}
		if std::env::var("POOL_FLIP_CRASH_AFTER").is_ok_and(|want| want == step) {
			eprintln!("[pool] POOL_FLIP_CRASH_AFTER={step}: aborting mid-flip, as asked.");
			std::process::abort();
		}
		Ok(())
	}

	/// From `std::env::current_exe()` — what the running node calls.
	pub fn beside(exe: &Path) -> PoolResult<Self> {
		let dir = exe
			.parent()
			.ok_or_else(|| PoolError::Format(format!("{exe:?} is not in a folder")))?;
		let binary = exe
			.file_name()
			.and_then(|n| n.to_str())
			.ok_or_else(|| PoolError::Format(format!("{exe:?} has no usable filename")))?;
		Ok(Self::at(dir, binary))
	}

	pub fn with_policy(mut self, policy: BootPolicy) -> Self {
		self.policy = policy;
		self
	}

	pub fn policy(&self) -> BootPolicy { self.policy }
	pub fn dir(&self) -> &Path { &self.dir }
	pub fn binary(&self) -> &str { &self.binary }

	/// The binary a supervisor execs.
	pub fn current(&self) -> PathBuf { self.dir.join(&self.binary) }
	/// Staged, verified, executable, not yet in front.
	pub fn next(&self) -> PathBuf { self.beside_named("next") }
	/// The rollback target, kept until the grace window retires it.
	pub fn previous(&self) -> PathBuf { self.beside_named("prev") }
	pub fn boots_path(&self) -> PathBuf { self.beside_named("boots.json") }
	fn part(&self) -> PathBuf { self.beside_named("next.part") }
	fn beside_named(&self, suffix: &str) -> PathBuf {
		self.dir.join(format!("{}.{suffix}", self.binary))
	}

	/// The boot state — see [`Boots::read`]. There is no lenient view: a
	/// file that won't read is an error to every caller, so nobody decides,
	/// reports or re-execs on a state that was never there.
	pub fn read_boots(&self) -> PoolResult<Boots> { Boots::read(&self.boots_path()) }

	/// The folder's lock, for one flip or one boot-state write at a time —
	/// the CLI beside the running node, or a supervisor beside its update
	/// tick. Two promotes used to both "finish" the same journal and both
	/// report success (POOL-7). Public entry points take it; the `*_locked`
	/// and `finish_*` steps run under it and never take it again.
	fn hold(&self) -> PoolResult<DirLock> {
		mkdir(&self.dir)?;
		DirLock::take(&self.dir)
	}

	/// Call at boot, the moment the process is alive.
	///
	/// The first thing it does is finish a flip the last process left
	/// half-done ([`Updater::heal`]). When that put a *different* build in
	/// front, this process is the old one — a lame duck that should hand
	/// over — and its start is no attempt of the build that is in front:
	/// the boot state comes back as the heal left it, unmarked.
	pub fn mark_started(&self, version: &str) -> PoolResult<Boots> {
		let _hold = self.hold()?;
		let healed = self.heal_locked()?;
		let now = now_secs();
		let mut boots = self.read_boots()?;
		if let Some(healed) = healed
			&& boots.version != version
		{
			warn!(
				"{version} is running, but {} is what's in front now ({healed}). Restart \
					 to run it.",
				boots.version
			);
			return Ok(boots);
		}
		// A binary nobody told us about is a clean slate, not somebody
		// else's failures
		if boots.version != version {
			boots.version = version.into();
			boots.attempts.clear();
			boots.healthy_secs = None;
		}
		boots
			.attempts
			.retain(|secs| now.saturating_sub(*secs) < self.policy.grace_secs);
		boots.attempts.push(now);
		boots.write(&self.boots_path())?;
		Ok(boots)
	}

	/// Call once the node is actually serving. Clears the attempt count — a
	/// node that boots slowly three times in a row has not failed at
	/// anything.
	pub fn mark_healthy(&self, version: &str) -> PoolResult<Boots> {
		let _hold = self.hold()?;
		let mut boots = self.read_boots()?;
		boots.version = version.into();
		boots.attempts.clear();
		boots.healthy_secs = Some(now_secs());
		boots.write(&self.boots_path())?;
		Ok(boots)
	}

	/// [`Self::mark_healthy`] under the name the supervisor contract uses.
	pub fn boot_ok(&self, version: &str) -> PoolResult<Boots> { self.mark_healthy(version) }

	/// Whether the starts on record are a crash-loop rather than a bad day.
	pub fn should_roll_back(&self) -> Option<Looping> {
		// A boot state that can't be read is no evidence of a loop, and the
		// read said so out loud; rolling back on a guess would be worse
		let Ok(boots) = self.read_boots() else {
			return None;
		};
		let attempts = boots.recent(self.policy.grace_secs, now_secs());
		if attempts < self.policy.tries as usize {
			return None;
		}
		Some(Looping {
			version: boots.version.clone(),
			attempts,
			grace_secs: self.policy.grace_secs,
			can_roll_back: boots.previous.is_some() && self.previous().is_file(),
			to: boots.previous,
		})
	}

	/// Puts the kept binary back and poisons the one that wouldn't run.
	///
	/// One journaled flip ([`Flip::RollBack`]): the record is written down
	/// first, then the one rename, then the boot state — so the supervisor
	/// steers by a state that is never ahead of the disk, and a crash at
	/// any point is finished by [`Updater::heal`] at the next start. The
	/// rename replaces the poisoned binary in one step: there is a binary
	/// in front before it and after it, never nothing.
	pub fn roll_back(&self) -> PoolResult<Rollback> {
		let _hold = self.hold()?;
		// A rollback an earlier process left half-done *is* the rollback
		if let Some(Healed::RolledBack(record)) = self.heal_locked()? {
			return Ok(record);
		}
		let previous = self.previous();
		if !previous.is_file() {
			return Err(PoolError::NotFound(format!(
				"{previous:?} \u{2014} nothing was kept to roll back to"
			)));
		}
		let boots = self.read_boots()?;
		// A kept file the boot state can't name would roll back into a blank
		// version — refused, because "running who knows what" is not a state
		let Some(to) = boots.previous.clone() else {
			return Err(PoolError::Refused(format!(
				"{previous:?} is here, but the boot state doesn't know what it is. \
				 Promote it on purpose, or delete it."
			)));
		};
		let record = Rollback {
			from: boots.version.clone(),
			to: Some(to),
			attempts: boots.recent(self.policy.grace_secs, now_secs()),
			grace_secs: self.policy.grace_secs,
			secs: now_secs(),
		};
		self.write_flip(&Flip::RollBack {
			record: record.clone(),
		})?;
		self.crash_point("intent")?;
		self.finish_roll_back(&record)
	}

	/// Steps two and three of a rollback — the rename, then the boot state
	/// — from the journal. Re-enterable: a rename that already happened is
	/// a `.prev` that is no longer there.
	fn finish_roll_back(&self, record: &Rollback) -> PoolResult<Rollback> {
		let (current, previous) = (self.current(), self.previous());
		if previous.is_file() {
			fs::rename(&previous, &current)
				.map_err(|e| PoolError::Io(format!("{current:?}: {e}")))?;
		}
		self.crash_point("rename")?;

		let mut boots = self.read_boots()?;
		if !record.from.is_empty() && !boots.is_poisoned(&record.from) {
			boots.poisoned.push(record.from.clone());
			if boots.poisoned.len() > POISON_KEPT {
				boots.poisoned.remove(0);
			}
		}
		boots.version = record.to.clone().unwrap_or_default();
		boots.previous = None;
		boots.attempts.clear();
		boots.healthy_secs = None;
		boots.installed_secs = Some(record.secs);
		boots.last_rollback = Some(record.clone());
		boots.write(&self.boots_path())?;
		self.crash_point("confirm")?;
		remove_ok(&self.flip_path())?;
		Ok(record.clone())
	}

	/// Puts the staged binary in place, keeping the current one.
	///
	/// What gets renamed is re-checked against what [`Channel::stage`]
	/// recorded — the version asked for, the digest, the length — because a
	/// rename is not a verification, and the gap between staging and
	/// promoting can hold a power loss.
	///
	/// One journaled flip ([`Flip::Promote`]): intent, then the current
	/// build *linked* beside itself as `.prev`, then the staged one renamed
	/// into place, then the boot state. Linked rather than renamed away, so
	/// there is a binary in front at every instant — a crash between the
	/// two steps used to leave nothing for the supervisor to exec. Any
	/// crash inside is finished by [`Updater::heal`] at the next start.
	///
	/// The supervisor re-execs; this does not. Renaming over the running
	/// binary is fine on unix — the running process keeps its inode.
	pub fn promote(&self, version: &str) -> PoolResult<Promotion> {
		let _hold = self.hold()?;
		// Finish what an earlier process left half-done before starting
		// anything of our own
		self.heal_locked()?;
		let (current, next) = (self.current(), self.next());
		if !next.is_file() {
			return Err(PoolError::NotFound(format!(
				"{next:?} \u{2014} stage a release before promoting one"
			)));
		}
		let Some(record) = self.staged_next() else {
			return Err(PoolError::Refused(format!(
				"{next:?} has no record of being staged \u{2014} stage a release before \
				 promoting one"
			)));
		};
		if record.version != version {
			return Err(PoolError::Refused(format!(
				"{} is what's staged, not {version} \u{2014} stage the release you mean \
				 to promote",
				record.version
			)));
		}
		if !matches(&next, &record.digest, record.bytes)? {
			return Err(PoolError::Refused(format!(
				"{next:?} is not the binary stage verified \u{2014} torn or tampered \
				 with; stage it again"
			)));
		}
		// Promoting the bytes already in front would keep them beside
		// themselves and call *that* the rollback target — a process that
		// finished somebody else's flip at boot and kept running is what asks
		// this. The bytes, not the label: a healed half-swap wears the label
		// of the build it lost.
		if matches(&current, &record.digest, record.bytes)? {
			return Err(PoolError::Refused(format!(
				"{version} is already in front. Restart to run it."
			)));
		}
		let boots = self.read_boots()?;
		let from = (!boots.version.is_empty()).then(|| boots.version.clone());
		self.write_flip(&Flip::Promote {
			to: version.into(),
			from,
			// A first install has nothing to keep, and must not claim it does
			keep: current.is_file(),
			digest: record.digest,
			bytes: record.bytes,
			secs: now_secs(),
		})?;
		self.crash_point("intent")?;
		self.finish_promote()?.ok_or_else(|| {
			PoolError::Refused(format!(
				"{next:?} changed under the promote of {version}; stage it again"
			))
		})
	}

	/// Steps two to four of a promote — keep, rename, confirm — from the
	/// journal. Re-enterable from any point: the binary in front already
	/// being the promoted one means the rename happened, the staged one
	/// still being what was verified means it hasn't, and neither means
	/// the flip was overtaken (a re-stage of something else) and is
	/// dropped, with the boot state untouched.
	fn finish_promote(&self) -> PoolResult<Option<Promotion>> {
		let Some(Flip::Promote {
			to,
			from,
			keep,
			digest,
			bytes,
			secs,
		}) = self.read_flip()?
		else {
			return Ok(None);
		};
		let (current, previous, next) = (self.current(), self.previous(), self.next());
		if !matches(&current, &digest, bytes)? {
			if !matches(&next, &digest, bytes)? {
				warn!(
					"Dropping the promote of {to}: neither {next:?} nor {current:?} is the \
					 build it verified."
				);
				remove_ok(&self.flip_path())?;
				return Ok(None);
			}
			// Keep: the current build gets a second name beside itself. Redone
			// whole on re-entry — a `.prev` that is already this build, or an
			// older one, is replaced either way.
			if keep && current.is_file() {
				remove_ok(&previous)?;
				keep_beside(&current, &previous)?;
			}
			self.crash_point("keep")?;
			fs::rename(&next, &current)
				.map_err(|e| PoolError::Io(format!("{current:?}: {e}")))?;
			self.crash_point("rename")?;
		}

		let mut boots = self.read_boots()?;
		boots.previous = if keep { from.clone() } else { None };
		boots.version = to.clone();
		boots.attempts.clear();
		boots.healthy_secs = None;
		boots.installed_secs = Some(secs);
		// Promoting a version on purpose is a human saying the machine was
		// the problem; the poison served its purpose
		boots.poisoned.retain(|v| *v != to);
		boots.write(&self.boots_path())?;
		self.crash_point("confirm")?;
		remove_ok(&self.record_path())?;
		remove_ok(&self.flip_path())?;
		Ok(Some(Promotion {
			from,
			to,
			path: current,
			previous,
			secs,
		}))
	}

	/// Finishes a flip an earlier process left half-done — a promote or a
	/// rollback cut short by a crash or a power cut between its steps.
	///
	/// Idempotent, and cheap when there is nothing to do: no journal, no
	/// work. [`Updater::mark_started`] runs it first thing at boot, before
	/// anything reads the boot state; [`Updater::promote`] and
	/// [`Updater::roll_back`] run it before starting a flip of their own.
	///
	/// `Some` means the binary in front changed under the caller — which is
	/// then running the *old* one, and should write the record and hand over
	/// (re-exec), exactly as it would after a [`Updater::roll_back`] of its
	/// own.
	pub fn heal(&self) -> PoolResult<Option<Healed>> {
		let _hold = self.hold()?;
		self.heal_locked()
	}

	/// [`Updater::heal`] under a lock the caller already holds.
	fn heal_locked(&self) -> PoolResult<Option<Healed>> {
		let Some(flip) = self.read_flip()? else {
			// Before the journal, a promote renamed the running binary away
			// and *then* the staged one into place; a crash between the two
			// left nothing in front. Still put right, for a box that crashed
			// on the build before this one.
			let (current, previous) = (self.current(), self.previous());
			if !current.is_file() && previous.is_file() {
				fs::rename(&previous, &current)
					.map_err(|e| PoolError::Io(format!("{current:?}: {e}")))?;
			}
			return Ok(None);
		};
		warn!("Finishing a flip a crash cut short: {flip}.");
		match flip {
			Flip::Promote { .. } => Ok(self.finish_promote()?.map(Healed::Promoted)),
			Flip::RollBack { record } => {
				Ok(Some(Healed::RolledBack(self.finish_roll_back(&record)?)))
			},
		}
	}

	/// The flip journal — see [`Flip`].
	fn flip_path(&self) -> PathBuf { self.beside_named("flip.json") }

	fn write_flip(&self, flip: &Flip) -> PoolResult<()> {
		mkdir(&self.dir)?;
		write_atomic(
			&self.flip_path(),
			&serde_json::to_vec_pretty(flip)
				.map_err(|e| PoolError::Format(format!("flip journal: {e}")))?,
		)
	}

	/// `Ok(None)` when there is no flip in progress. A journal that is
	/// there and can't be read is an error, not "nothing in progress": it
	/// is written whole, so an unreadable one is a disk telling us
	/// something, and guessing which binary is in front is not an answer.
	fn read_flip(&self) -> PoolResult<Option<Flip>> {
		let path = self.flip_path();
		let bytes = match fs::read(&path) {
			Ok(bytes) => bytes,
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
			Err(e) => return Err(PoolError::Io(format!("{path:?}: {e}"))),
		};
		serde_json::from_slice(&bytes).map(Some).map_err(|e| {
			PoolError::Format(format!(
				"{path:?}: {e}. A flip was in progress and its journal can't be read; \
				 delete it once you know which build is in front."
			))
		})
	}

	/// Drops the kept binary once the running one has been healthy for
	/// longer than the grace window.
	///
	/// After that window the rollback target is no longer the answer to
	/// anything — a build that dies an hour in doesn't crash-loop, and
	/// pointing the head back is the fleet-wide remedy for it.
	pub fn retire_previous(&self) -> PoolResult<Option<String>> {
		let _hold = self.hold()?;
		let mut boots = self.read_boots()?;
		let Some(healthy) = boots.healthy_secs else {
			return Ok(None);
		};
		if now_secs().saturating_sub(healthy) < self.policy.grace_secs {
			return Ok(None);
		}
		let previous = self.previous();
		if !previous.is_file() && boots.previous.is_none() {
			return Ok(None);
		}
		if previous.is_file() {
			fs::remove_file(&previous)
				.map_err(|e| PoolError::Io(format!("{previous:?}: {e}")))?;
		}
		let retired = boots.previous.take();
		boots.write(&self.boots_path())?;
		Ok(retired)
	}

	/// Clears a staged binary, its record, and anything a torn stage left.
	pub fn clear_staged(&self) -> PoolResult<()> {
		let _hold = self.hold()?;
		for path in [self.next(), self.part(), self.record_path()] {
			remove_ok(&path)?;
		}
		Ok(())
	}

	/// Where [`Channel::stage`] records what it verified.
	fn record_path(&self) -> PathBuf { self.beside_named("next.json") }

	/// The stage record, if one is readable. Anything else — missing, torn —
	/// reads as "nothing was staged", which `promote` refuses.
	fn staged_next(&self) -> Option<StagedNext> {
		serde_json::from_slice(&fs::read(self.record_path()).ok()?).ok()
	}

	/// The staged binary and its record, both `.part`-then-rename with an
	/// fsync (see [`crate::store::persist`]): a torn stage never leaves
	/// anything that looks complete enough to exec, power loss included. The
	/// mode is set at creation, so nothing is ever visible and
	/// not-yet-runnable. A previously staged binary is only replaced by the
	/// rename — atomically, and after the new one is whole.
	fn write_next(&self, bytes: &[u8], mode: u32, version: &str) -> PoolResult<PathBuf> {
		let _hold = self.hold()?;
		let next = self.next();
		persist(&self.part(), &next, bytes, Some(mode))?;
		let record = StagedNext {
			version: version.into(),
			digest: *blake3::hash(bytes).as_bytes(),
			bytes: bytes.len() as u64,
		};
		write_atomic(
			&self.record_path(),
			&serde_json::to_vec_pretty(&record)
				.map_err(|e| PoolError::Format(format!("stage record: {e}")))?,
		)?;
		Ok(next)
	}
}

/// What `stage` verified, kept beside the staged binary for `promote` to
/// re-check before any rename.
#[derive(Serialize, Deserialize)]
struct StagedNext {
	version: String,
	/// `blake3` of the staged bytes — the artifact's plaintext digest.
	#[serde(with = "hex::serde")]
	digest: [u8; 32],
	bytes: u64,
}

/// The flip journal — `<binary>.flip.json`.
///
/// Written before the first step of a promote or a rollback touches a
/// binary and removed after the boot state is confirmed, so a crash
/// anywhere between leaves a note that [`Updater::heal`] finishes from.
/// Every step is idempotent, every step can tell whether it already
/// happened from the disk alone, and the binary in front is never missing.
/// The earlier machinery wrote the boot state *first* and hoped the retry
/// would sort itself out — it couldn't: the state said "rolled back",
/// `previous` was already `None`, and the retry was refused (POOL-4).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Flip {
	Promote {
		to: String,
		/// What was running, when the boot state knew.
		from: Option<String>,
		/// Whether there was a binary in front to keep as `.prev`.
		keep: bool,
		/// What stage verified — what `next` must still be, and what the
		/// binary in front *is* once the rename happened.
		#[serde(with = "hex::serde")]
		digest: [u8; 32],
		bytes: u64,
		secs: u64,
	},
	RollBack {
		record: Rollback,
	},
}

impl fmt::Display for Flip {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		match self {
			Self::Promote { to, from, .. } => match from {
				Some(from) => write!(f, "promoting {to} over {from}"),
				None => write!(f, "promoting {to}"),
			},
			Self::RollBack { record } => write!(
				f,
				"rolling back from {} to {}",
				record.from,
				record.to.as_deref().unwrap_or("the kept build")
			),
		}
	}
}

/// What [`Updater::heal`] finished. The caller writes the record and
/// re-execs, as it would have had the flip completed the first time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Healed {
	Promoted(Promotion),
	RolledBack(Rollback),
}

impl fmt::Display for Healed {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		match self {
			Self::Promoted(p) => write!(f, "finished promoting {}", p.to),
			Self::RolledBack(r) => write!(f, "finished a rollback: {r}"),
		}
	}
}

/// Whether the file at `path` is exactly the bytes stage verified. Not a
/// file — nothing to compare — is `false`; the length is checked before a
/// byte is read, so asking about a binary that plainly isn't it costs a
/// `stat`.
fn matches(path: &Path, digest: &[u8; 32], bytes: u64) -> PoolResult<bool> {
	let Ok(meta) = fs::metadata(path) else {
		return Ok(false);
	};
	if !meta.is_file() || meta.len() != bytes {
		return Ok(false);
	}
	let got = fs::read(path).map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?;
	Ok(blake3::hash(&got).as_bytes() == digest)
}

/// Gives the build at `current` a second name at `previous` without ever
/// taking the first one away: a hard link, or a copy where the filesystem
/// has none. What makes "a binary in front at every instant" true.
fn keep_beside(current: &Path, previous: &Path) -> PoolResult<()> {
	if fs::hard_link(current, previous).is_ok() {
		return Ok(());
	}
	fs::copy(current, previous).map_err(|e| PoolError::Io(format!("{previous:?}: {e}")))?;
	fs::File::open(previous)
		.and_then(|f| f.sync_all())
		.map_err(|e| PoolError::Io(format!("{previous:?}: {e}")))
}

// ── what GC and export see ─────────────────────────────────────────────

/// Just the addresses, from a document this build may not fully understand.
#[derive(Deserialize)]
struct MarkPeek {
	release: MarkArtifacts,
}
#[derive(Deserialize)]
struct MarkArtifacts {
	/// `Option` on purpose: an absent (or renamed) list is a layout this
	/// build doesn't know, and gc must refuse to sweep rather than read it
	/// as "nothing to keep".
	artifacts: Option<Vec<MarkAddress>>,
}
#[derive(Deserialize)]
struct MarkAddress {
	address: Address,
}

impl Pool {
	/// The artifact blobs a release head names — empty for every other
	/// dataset, for the price of a string comparison.
	///
	/// Parsed permissively about *extra* fields, so a release from the future
	/// still has its artifacts marked — but the list itself must be present:
	/// a layout that hides it errors rather than answering "nothing to
	/// keep". What gc does with the error is the head's business: a channel
	/// head is carrier-signed, so the mark skips it and says so
	/// ([`Pool::gc`], POOL-2) — a box that can't read a release can't
	/// install it either, and the publisher still has it.
	pub fn release_artifacts(&self, signed: &SignedHead) -> PoolResult<Vec<Address>> {
		if !is_channel_dataset(&signed.head.dataset) {
			return Ok(vec![]);
		}
		let bytes = self.restore_head(signed)?;
		let peek: MarkPeek = serde_json::from_slice(&bytes).map_err(|e| {
			PoolError::Format(format!(
				"release head {} seq {}: {e}",
				signed.head.dataset, signed.head.seq
			))
		})?;
		let artifacts = peek.release.artifacts.ok_or_else(|| {
			PoolError::Format(format!(
				"release head {} seq {} has no artifact list this build can see \u{2014} \
				 refusing to mark it as empty",
				signed.head.dataset, signed.head.seq
			))
		})?;
		Ok(artifacts.into_iter().map(|a| a.address).collect())
	}

	/// Seals one whole plaintext as one blob, saying whether it was new.
	///
	/// Artifacts are not chunked: a binary is fetched whole, so one address
	/// over the whole thing is what makes the fetch self-verifying.
	pub fn put_artifact(&self, dataset: &str, plain: &[u8]) -> PoolResult<(Address, bool)> {
		let sealed = self.seal_for(dataset, plain)?;
		let address = Address::of(&sealed);
		let fresh = !self.store.has(&address);
		self.store.put(&sealed)?;
		Ok((address, fresh))
	}
}

// ── what a human sees ──────────────────────────────────────────────────

impl fmt::Display for Release {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		writeln!(
			f,
			"{} {}{}, seq {}, built {}",
			self.channel,
			self.version,
			if self.rollback { " (rollback)" } else { "" },
			self.seq,
			stamp(self.built_secs)
		)?;
		if !self.notes.is_empty() {
			writeln!(f, "  notes    {}", self.notes)?;
		}
		writeln!(
			f,
			"  formats  release {}, pool {}",
			self.format, self.pool_format
		)?;
		for artifact in &self.artifacts {
			writeln!(f, "  {artifact}")?;
		}
		write!(f, "  {} artifact(s)", self.artifacts.len())
	}
}

impl fmt::Display for Artifact {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		write!(
			f,
			"{:<8} {:<28} {:<16} {:>10}  b3:{}",
			self.kind,
			self.target,
			self.name,
			human_bytes(self.bytes),
			&hex::encode(self.digest)[..12]
		)
	}
}

impl fmt::Display for Published {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		writeln!(
			f,
			"published {} to '{}' at seq {}{}",
			self.version,
			self.channel,
			self.seq,
			if self.rollback { " (rollback)" } else { "" }
		)?;
		for artifact in &self.artifacts {
			writeln!(f, "  {artifact}")?;
		}
		if let Some(replaced) = &self.replaced {
			writeln!(f, "  replaces {replaced}")?;
		}
		for gone in &self.dropped {
			writeln!(
				f,
				"  ⚠ carries no {gone} — {} shipped one. A forgotten flag?",
				self.replaced.as_deref().unwrap_or("the last release")
			)?;
		}
		if self.rollback {
			write!(
				f,
				"  reuses   {} in {} artifact(s) the pool already holds",
				human_bytes(self.bytes),
				self.artifacts.len()
			)
		} else {
			write!(
				f,
				"  sealed   {} in {} artifact(s), {} new to the pool",
				human_bytes(self.bytes),
				self.artifacts.len(),
				self.new_blobs
			)
		}
	}
}

impl fmt::Display for Check {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		write!(f, "'{}', running {}: ", self.channel, self.running)?;
		match &self.verdict {
			Verdict::Unpublished => write!(f, "never published to."),
			Verdict::UpToDate => write!(f, "up to date."),
			Verdict::Ahead(version) => write!(
				f,
				"the channel is behind this node ({version}); staying put."
			),
			Verdict::Poisoned(version) => write!(
				f,
				"{version} crash-looped here and was rolled back. Publish a fix, or \
				 `release stage --force` if the machine was the problem."
			),
			Verdict::Refused(why) => write!(f, "{why}\n  Staying on {}.", self.running),
			Verdict::Update { version, rollback } => write!(
				f,
				"{} to {version}.\n  `release stage --into . --channel {}`, then promote and \
				 restart \u{2014} or run the node with TALEBOX_UPDATE={} and it does this itself.",
				// A published *rollback* can still be newer than what runs here
				// (this node skipped the bad build); moving to it is an update,
				// and saying "roll back" would be a lie
				if *rollback && version_cmp(version, &self.running) != Ordering::Greater {
					"roll back"
				} else {
					"update"
				},
				self.channel,
				self.channel
			),
		}
	}
}

impl fmt::Display for Staged {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		writeln!(
			f,
			"staged {} {} for {} \u{2192} {:?}",
			self.version, self.kind, self.target, self.path
		)?;
		writeln!(
			f,
			"  {}, mode {:o}, address verified against the head",
			human_bytes(self.bytes),
			self.mode
		)?;
		if self.pool_format > HEAD_FORMAT {
			writeln!(
				f,
				"  note: it writes pool format {} and this build reads {} \u{2014} \
				 rolling back off it will refuse what it wrote.",
				self.pool_format, HEAD_FORMAT
			)?;
		}
		write!(
			f,
			"  nothing has been executed; `release promote` puts it in place."
		)
	}
}

impl fmt::Display for Promotion {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		writeln!(
			f,
			"promoted {}{} \u{2192} {:?}",
			self.to,
			match &self.from {
				Some(from) => format!(" over {from}"),
				None => String::new(),
			},
			self.path
		)?;
		write!(
			f,
			"  kept the previous build at {:?}. Restart to run it.",
			self.previous
		)
	}
}

impl fmt::Display for Looping {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		write!(
			f,
			"{} has started {} time(s) in {}s without coming up",
			self.version, self.attempts, self.grace_secs
		)?;
		match (&self.to, self.can_roll_back) {
			(Some(to), true) => write!(f, " \u{2014} rolling back to {to}."),
			_ => write!(
				f,
				" \u{2014} and nothing was kept to roll back to. Restore from an export."
			),
		}
	}
}

impl fmt::Display for Rollback {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		write!(
			f,
			"rolled back from {} to {} after {} failed start(s) inside {}s",
			self.from,
			self.to.as_deref().unwrap_or("the kept build"),
			self.attempts,
			self.grace_secs
		)
	}
}
