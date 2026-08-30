use std::{
	collections::{BTreeSet, HashMap, VecDeque},
	path::PathBuf,
};

use common::{
	proquint::Proquint,
	utils::{LockedAtomic, LockedWeak},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use self::{
	task::{TaskCriteria, TaskQuery},
	version::VersionString,
};

pub mod blobs;
pub mod def;
pub mod extract;
pub mod facts;
pub mod meta;
pub mod oplog;
pub mod plan;
pub mod probe;
pub mod spine;
pub mod task;
pub mod tool;
pub mod tree;
pub mod version;
pub mod view;

/// MediaId uses u64 for a max of 2^64 combinations for less collisions.
/// As many as the neurons of 200 million humans combined.
pub type MediaId = Proquint<u64>;

#[derive(Serialize, Default, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Media {
	pub id: MediaId,
	pub name: String,
	/// Which wing of the house this record lives in — and, for the
	/// gallery's records, whether it's published. See [`Tier`].
	#[serde(flatten)]
	pub tier: Tier,
	pub meta: meta::FileMeta,
	pub versions: HashMap<version::VersionString, VersionInfo>,

	/// Media record creation time (in seconds since epoch)
	///
	/// Note: this is not the image's metadata creation time
	pub created: u64,
}

/// Where a record lives (docs/anchor.md, "Tiers"): the gallery
/// ([`Tier::Curated`]) or the attic ([`Tier::Kept`]).
///
/// - `Curated` — today's media, exactly: ticked (pre-warmed by the
///   planner), gallery-visible, shareable, quota'd.
/// - `Kept` — the attic: never ticked, derivables on demand only,
///   invisible to every listing and to the quota.
///
/// `shared` lives *inside* `Curated` because the wall between the public
/// tier and the attic must be type-level, not convention: a `Kept` record
/// has no `shared` bit to flip, so the most private wing can never leak a
/// share link by accident. Promotion (`kept → curated`) is a bit flip —
/// zero bytes move; the planner warms it and `shared` becomes possible.
///
/// These are **never user words**: UIs name the places (the gallery, the
/// attic), not the tiers.
///
/// On `shared` itself — the one bit that lets a logged-out request read a
/// file: media is otherwise an account's, and an id is not a credential.
/// What "public" then *gets* is deliberately narrower than what an account
/// gets; see [`DB::public_version_path`]. One consequence of `by_hash`
/// dedup: a media can have several owners, and the bit belongs to the
/// file, not to an owner — any of them publishing publishes *the bytes*,
/// which each of them already holds and could have published by
/// re-uploading. Per-owner shares would mean per-owner copies, i.e.
/// undoing the dedup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
	Curated { shared: bool },
	Kept,
}
impl Default for Tier {
	/// Curated and unshared — what every record from before tiers existed
	/// was, and the only thing an upload can birth.
	fn default() -> Self { Self::Curated { shared: false } }
}
impl Tier {
	pub fn is_curated(&self) -> bool { matches!(self, Self::Curated { .. }) }
	pub fn is_shared(&self) -> bool { matches!(self, Self::Curated { shared: true }) }
}

/// The tier's name alone — what a patch says, and the shim's tag.
#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TierKind {
	#[default]
	Curated,
	Kept,
}

/// How [`Tier`] crosses serde — flattened into [`Media`] as `tier` (plus
/// `shared`, for curated), so a savefile from before tiers (flat
/// `shared: bool`, no `tier` key) loads as a shared/unshared curated
/// record. A `kept` entry carrying a stray `shared` key drops it: there is
/// nowhere to put it, which is the wall doing its job on the wire too.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct TierData {
	tier: TierKind,
	#[serde(skip_serializing_if = "Option::is_none")]
	shared: Option<bool>,
}
impl Serialize for Tier {
	fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		let data = match self {
			Self::Curated { shared } => TierData {
				tier: TierKind::Curated,
				shared: Some(*shared),
			},
			Self::Kept => TierData {
				tier: TierKind::Kept,
				shared: None,
			},
		};
		data.serialize(serializer)
	}
}
impl<'de> Deserialize<'de> for Tier {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		let data = TierData::deserialize(deserializer)?;
		Ok(match data.tier {
			TierKind::Curated => Self::Curated {
				shared: data.shared.unwrap_or(false),
			},
			TierKind::Kept => Self::Kept,
		})
	}
}
#[derive(Default, Serialize)]
pub struct MediaStats {
	/// The size, in bytes
	pub size: u64,
}
impl std::ops::Add<Self> for MediaStats {
	type Output = Self;
	fn add(self, rhs: Self) -> Self::Output {
		Self {
			size: self.size + rhs.size,
		}
	}
}
impl From<&LockedWeak<Media>> for MediaStats {
	fn from(value: &LockedWeak<Media>) -> Self {
		value
			.upgrade()
			.map(|v| {
				let v = v.read().unwrap();
				Self {
					size: v.meta.size + v.versions.values().fold(0, |a, v| a + v.meta.size),
				}
			})
			.unwrap_or_default()
	}
}
impl<'a> FromIterator<&'a LockedWeak<Media>> for MediaStats {
	fn from_iter<T: IntoIterator<Item = &'a LockedWeak<Media>>>(iter: T) -> Self {
		iter
			.into_iter()
			.map(Self::from)
			.fold(Default::default(), |a, v| a + v)
	}
}

/// One referrer's claim on a media record — the reference registry's row
/// (`docs/anchor.md` §the reference registry, M0d).
///
/// `service` is the slepau holding the record that references this media
/// (`"chunk"` today); `id` is that record's own id in that service's
/// namespace — a chunk id, for chunk. A claim is *not* ownership: it never
/// shows in a gallery, never counts against a quota, grants no patch — it
/// only keeps bytes alive and answers "who points here".
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ClaimSource {
	pub service: String,
	pub id: String,
}

#[derive(Default, Serialize, Deserialize, Clone, Debug)]
pub struct VersionInfo {
	/// How long (in seconds) it took to process this version
	time: f32,
	/// The metadata of output.
	meta: meta::FileMeta,
	/// How many times has this been accessed.
	count: usize,
	/// Did an error occour, and what was it.
	error: Option<String>,
}

impl From<(MediaId, &PathBuf)> for Media {
	fn from((id, path): (MediaId, &PathBuf)) -> Self {
		Self {
			id,
			meta: meta::FileMeta::from_path(path),
			..Default::default()
		}
	}
}

impl Media {
	/// The original's on-disk home: the blob store when the record knows
	/// its full hash, the legacy flat file until the boot migration fills
	/// it in — see [`blobs`].
	pub fn original_path(&self) -> PathBuf {
		self
			.meta
			.b3()
			.map(|b3| blobs::path(&b3))
			.unwrap_or_else(|| blobs::legacy_path(self.id))
	}
}

#[derive(Debug)]
pub struct DB {
	/// Should we allow new media by `public` user?
	pub allow_public_post: bool,
	/// Key is matcher, gets applied to whoever's mime type begins with this.
	///
	/// Makes sure entry has X version/s.
	/// Executed when doing a _tick on the media.
	/// tick_all() ticks all media.
	initial_versions: HashMap<TaskCriteria, Vec<TaskQuery>>,
	/// Key is matcher, gets applied to whoever's mime type begins with this.
	///
	/// On empty query, provide X version.
	default_version: HashMap<TaskCriteria, VersionString>,

	media: HashMap<MediaId, LockedAtomic<Media>>,
	by_owner: HashMap<String, Vec<LockedWeak<Media>>>,
	/// Full content hash ([`meta::BlobHash`], blake3) -> media id, for
	/// upload deduplication. Rebuilt from `media` on load, not persisted —
	/// every record carries its `b3`, so the index is derived. Widened from
	/// the 64-bit quint at M0b (the M0a deferral); the quint stays a
	/// filename alphabet only ([`version::VersionReference::filename_out`]).
	by_hash: HashMap<meta::BlobHash, MediaId>,

	/// The reference registry: who points at each media ([`ClaimSource`]).
	///
	/// A claim outlives its media being unknown — a note can reference an
	/// id this box no longer holds, and the row sits inert until the id
	/// exists again — and a claimed record outlives its last owner's
	/// delete, which is the delete-safety promise.
	claims: HashMap<MediaId, BTreeSet<ClaimSource>>,
	/// Reverse of `claims`, rebuilt on load: what each referrer points at,
	/// so a reconcile drops exactly the stale half of an edit.
	by_claim: HashMap<ClaimSource, BTreeSet<MediaId>>,

	/// The tree (docs/anchor.md, "The spine"): `hosts/` provenance trees
	/// this wave, `tree/` (the canonical, human-owned one) in M3.
	tree: tree::Tree,

	task_queue: VecDeque<task::Task>,

	/// The truth on disk (M0b): every mutation writes through, the op-log
	/// rides each commit. `None` is a DB that lives in memory only — the
	/// unit tests' default, and exactly what a savefile-era DB was.
	spine: Option<std::sync::Arc<spine::Spine>>,
}
impl DB {
	pub fn tasks_len(&self) -> usize { self.task_queue.len() }
	pub fn tree(&self) -> &tree::Tree { &self.tree }
	pub fn tree_mut(&mut self) -> &mut tree::Tree { &mut self.tree }
}
impl Default for DB {
	fn default() -> Self {
		Self {
			allow_public_post: false,
			// Defaults are pre-warmed at upload. Normalization makes them free
			// when the source already qualifies (e.g. a phone's h264/aac mp4
			// collapses to the original, a mov only remuxes).
			initial_versions: serde_json::from_value(json!({
				"image": [{"version": "type=image/webp&max=2000_2"}],
				"video": [
					// ss=1: frame 0 of real-world video is routinely black
					{"version": "type=image/webp&max=1000_2&ss=1"},
					{"version": "type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k"}
				],
				// Kinds with no viewing default of their own still show up in the
				// gallery, which asks every media for `type=image/webp&max=500_2` — so
				// that exact key is what gets pre-warmed: an audio waveform, and a pdf's
				// first page (browsers render the pdf itself natively, so there's
				// nothing else worth building)
				"audio": [{"version": "type=image/webp&max=500_2"}],
				"application/pdf": [{"version": "type=image/webp&max=500_2"}]
			}))
			.unwrap(),
			// Picked to match what people actually upload, so the common case
			// collapses to ServeOriginal/Remux instead of transcoding. Keys name
			// codec *families* (`h264`, not `libx264`) — the executor picks the
			// encoder.
			default_version: serde_json::from_value(json!({
				"video": "type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k",
				"image": "type=image/webp&max=2000_2",
				// flac/wav/ogg get a web-safe version; aac ≤256k collapses to the
				// original. 256k and not 128k because re-encoding a 256k m4a down is
				// quality loss plus CPU for marginal bytes — audio is small.
				"audio": "c_a=aac&b_a=256k",
				// mp3 plays everywhere; mp3→aac is lossy→lossy for zero gain.
				// Relies on longest-criteria matching to beat the "audio" entry.
				"audio/mpeg": ""
			}))
			.unwrap(),
			media: Default::default(),
			by_owner: Default::default(),
			by_hash: Default::default(),
			claims: Default::default(),
			by_claim: Default::default(),
			tree: Default::default(),
			task_queue: Default::default(),
			spine: None,
		}
	}
}

#[derive(Serialize)]
pub struct DBStats {
	task_queue: usize,
	// conversion_current: usize,
	media: usize,
}
impl From<&DB> for DBStats {
	fn from(db: &DB) -> Self {
		Self {
			task_queue: db.task_queue.len(),
			media: db.media.len(),
		}
	}
}
