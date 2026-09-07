use std::{
	collections::{BTreeSet, HashMap, VecDeque},
	path::PathBuf,
};

use common::{
	proquint::Proquint,
	utils::{LockedAtomic, LockedWeak},
};
use lazy_static::lazy_static;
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
pub mod taken;
pub mod task;
pub mod tiff;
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

	/// When this was captured, off the date ladder ([`taken`]): EXIF/
	/// container metadata, or a filename pattern — never mtime, never
	/// ingest time. `None` is an honest "undated". Additive: savefiles
	/// and spines from before the ladder load as undated and backfill.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub taken: Option<taken::Taken>,
	/// How it arrived ([`Arrival`]): a person's drop, with the drop it came
	/// in with, or an ingest run. Additive: records from before the stamp
	/// have none, and the librarian falls back to the clock for those.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub arrival: Option<Arrival>,
}

/// How a record arrived, and with what. One drag-and-drop is one `batch`
/// (the client's id for the drop, `X-Batch` on the door); an ingest is a
/// run. This is what "came in together" means — a fact from the door, so
/// the librarian never has to guess it off the clock.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Arrival {
	pub how: Arrived,
	/// The drop or run it came with; empty when the caller sent none.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub batch: String,
	/// The folder a drop came with, relative to the drop's root — `X-Path`
	/// on the door, sent when someone drops a whole folder (`Photos
	/// 2019/june`): the group's structure, for the librarian. Tidied by
	/// [`Arrival::path_of`]; empty when the caller sent none. Ingests leave
	/// it empty — their path is the spot in `hosts/`.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub path: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Arrived {
	/// A person, by hand — the gallery's uploads, and a program acting for
	/// one (Lyra's pictures, the shelf).
	Drop,
	/// dacru's ingest or adopt: a machine's folder, wholesale.
	Ingest,
}

impl Arrival {
	pub fn dropped(batch: impl Into<String>) -> Self {
		Self {
			how: Arrived::Drop,
			batch: batch.into(),
			path: String::new(),
		}
	}
	pub fn ingested(batch: impl Into<String>) -> Self {
		Self {
			how: Arrived::Ingest,
			batch: batch.into(),
			path: String::new(),
		}
	}
	/// …with the folder it came in ([`Arrival::path_of`]).
	pub fn along(mut self, path: String) -> Self {
		self.path = path;
		self
	}
	/// The `X-Path` header, tidied to a path a key can carry: percent-encoded
	/// UTF-8 decoded, split on `/`, empty and `.` segments dropped, a `..`
	/// walking back one segment (never above the root — with nothing to
	/// walk back it's dropped), each segment cleaned like a filename
	/// ([`crate::ends::sanitize_filename`]), rejoined with `/` — no leading
	/// or trailing slash, at most 512 characters. Empty when absent.
	pub fn path_of(headers: &axum::http::HeaderMap) -> String {
		headers
			.get("x-path")
			.and_then(|v| v.to_str().ok())
			.map(tidy_path)
			.unwrap_or_default()
	}
	/// The `X-Batch` header, tidied to something a key can carry.
	pub fn batch_of(headers: &axum::http::HeaderMap) -> String {
		headers
			.get("x-batch")
			.and_then(|v| v.to_str().ok())
			.map(|v| {
				v.chars()
					.filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
					.take(64)
					.collect()
			})
			.unwrap_or_default()
	}
}

/// [`Arrival::path_of`]'s cleaning, on the raw header value.
fn tidy_path(raw: &str) -> String {
	let decoded = crate::ends::percent_decode_utf8(raw);
	let mut segments: Vec<String> = Vec::new();
	for segment in decoded.split('/') {
		match segment {
			"" | "." => {},
			".." => {
				segments.pop();
			},
			s => {
				let clean = crate::ends::sanitize_filename(s);
				if !clean.is_empty() {
					segments.push(clean);
				}
			},
		}
	}
	let joined = segments.join("/");
	if joined.chars().count() <= 512 {
		return joined;
	}
	joined
		.chars()
		.take(512)
		.collect::<String>()
		.trim_end_matches('/')
		.to_string()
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
	/// The wing alone, without the share bit.
	pub fn kind(&self) -> TierKind {
		match self {
			Self::Curated { .. } => TierKind::Curated,
			Self::Kept => TierKind::Kept,
		}
	}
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
/// One place's share of the ledger: how many records, how many original
/// bytes.
#[derive(Default, Serialize, Clone, Copy)]
pub struct PlaceStats {
	pub count: u64,
	pub size: u64,
}
/// Derived bytes — rebuildable, so counted apart.
#[derive(Default, Serialize, Clone, Copy)]
pub struct ConversionStats {
	pub size: u64,
}

#[derive(Default, Serialize)]
pub struct MediaStats {
	/// The quota's number, kept meaning exactly what it always has: the
	/// gallery's originals plus their conversions. The attic never counts
	/// here — back-compat for every existing consumer.
	pub size: u64,
	/// The gallery: curated records, original bytes.
	pub gallery: PlaceStats,
	/// The attic: kept records, original bytes.
	pub stowed: PlaceStats,
	/// Cache/derived bytes across all this user's records.
	pub conversions: ConversionStats,
}
impl std::ops::Add<Self> for MediaStats {
	type Output = Self;
	fn add(self, rhs: Self) -> Self::Output {
		Self {
			size: self.size + rhs.size,
			gallery: PlaceStats {
				count: self.gallery.count + rhs.gallery.count,
				size: self.gallery.size + rhs.gallery.size,
			},
			stowed: PlaceStats {
				count: self.stowed.count + rhs.stowed.count,
				size: self.stowed.size + rhs.stowed.size,
			},
			conversions: ConversionStats {
				size: self.conversions.size + rhs.conversions.size,
			},
		}
	}
}
impl From<&LockedWeak<Media>> for MediaStats {
	fn from(value: &LockedWeak<Media>) -> Self {
		value
			.upgrade()
			.map(|v| {
				let v = v.read().unwrap();
				let versions = v.versions.values().fold(0, |a, v| a + v.meta.size);
				let place = PlaceStats {
					count: 1,
					size: v.meta.size,
				};
				let curated = v.tier.is_curated();
				Self {
					size: if curated { v.meta.size + versions } else { 0 },
					gallery: if curated { place } else { Default::default() },
					stowed: if curated { Default::default() } else { place },
					conversions: ConversionStats { size: versions },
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

lazy_static! {
	/// What every upload pre-warms, keyed by mime-prefix criteria — executed
	/// per media by `_tick`; `tick_all()` ticks all media at every load.
	///
	/// Policy, not data: it lives in code and ships with the binary, because
	/// the frontend's `IMAGE_LADDER` is its compile-time mirror and a savefile
	/// copy could — and did — silently drift from it. Normalization makes
	/// pre-warm free when the upload already qualifies (a phone's h264/aac mp4
	/// collapses to the original, a mov only remuxes), so retuning this only
	/// ever costs the builds that are genuinely missing.
	pub(crate) static ref INITIAL_VERSIONS: HashMap<TaskCriteria, Vec<TaskQuery>> =
		serde_json::from_value(json!({
			// The stage's key (also the bare-URL default), plus the middle
			// rung a retina grid cell actually picks from the srcset —
			// without it the browser's only honest choice was 2000², 4× the
			// pixels, for every cell on every phone
			"image": [
				{"version": "type=image/webp&max=2000_2"},
				{"version": "type=image/webp&max=1000_2"}
			],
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
		.unwrap();
	/// What an empty query resolves to, keyed by mime-prefix criteria — same
	/// code-not-data rule as [`INITIAL_VERSIONS`].
	///
	/// Picked to match what people actually upload, so the common case
	/// collapses to ServeOriginal/Remux instead of transcoding. Keys name
	/// codec *families* (`h264`, not `libx264`) — the executor picks the
	/// encoder.
	pub(crate) static ref DEFAULT_VERSION: HashMap<TaskCriteria, VersionString> =
		serde_json::from_value(json!({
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
		.unwrap();
}

#[derive(Debug, Default)]
pub struct DB {
	/// Should we allow new media by `public` user?
	pub allow_public_post: bool,

	media: HashMap<MediaId, LockedAtomic<Media>>,
	by_owner: HashMap<String, Vec<LockedWeak<Media>>>,
	/// Full content hash ([`meta::BlobHash`], blake3) -> the record holding
	/// those bytes, for upload deduplication. Rebuilt from `media` on load,
	/// not persisted — every record carries its `b3`, so the index is
	/// derived. Widened from the 64-bit quint at M0b (the M0a deferral); the
	/// quint stays a filename alphabet only
	/// ([`version::VersionReference::filename_out`]).
	///
	/// One row per blob, and the row counts its tenants ([`def::Tenancy`]):
	/// only a blob's last record may take the file with it when it goes.
	by_hash: HashMap<meta::BlobHash, def::Tenancy>,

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
	/// Claim sources whose records are publicly readable — the share
	/// closure's media half. A grant, not the `shared` bit (see
	/// [`DB::public_readable`]); persisted and journaled like claims.
	public_sources: BTreeSet<ClaimSource>,

	/// `(ts, id)` per owner — the timeline's index, dated records only.
	/// Derived from the records at load (like `by_hash`); its on-disk
	/// mirror is the spine's `taken` table.
	by_taken: HashMap<String, BTreeSet<(i64, MediaId)>>,

	/// The tree (docs/anchor.md, "The spine"): `hosts/` provenance trees
	/// this wave, `tree/` (the canonical, human-owned one) in M3.
	tree: tree::Tree,

	task_queue: VecDeque<task::Task>,
	/// Rung by [`DB::queue`] whenever new work lands, so the conversion
	/// service starts it now instead of at its next poll. An `Arc` because
	/// the service clones it out from behind the DB's lock and sleeps on it.
	task_wake: std::sync::Arc<tokio::sync::Notify>,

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

/// The caretaker's numbers (`GET /media/breakdown`): the household's
/// bytes by place, person and machine. Computed from the in-memory
/// indexes — no file is visited.
#[derive(Default, Serialize)]
pub struct Breakdown {
	pub places: Places,
	pub people: Vec<PersonUse>,
	pub machines: Vec<MachineUse>,
}
/// Household-wide, deduped by record (a record with three owners is one
/// record here).
#[derive(Default, Serialize)]
pub struct Places {
	pub gallery: PlaceStats,
	pub stowed: PlaceStats,
	pub conversions: ConversionStats,
}
/// One member's original bytes, by wing. Dedup'd records count for each
/// of their owners — each of them holds the file.
#[derive(Serialize)]
pub struct PersonUse {
	pub user: String,
	pub gallery_size: u64,
	pub stowed_size: u64,
}
/// One `hosts/` root: the deduped blob bytes reachable under it.
#[derive(Serialize)]
pub struct MachineUse {
	pub host: String,
	pub size: u64,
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

#[cfg(test)]
mod tests {
	use super::*;

	fn with_path(raw: &str) -> String {
		let mut h = axum::http::HeaderMap::new();
		h.insert("x-path", raw.parse().unwrap());
		Arrival::path_of(&h)
	}

	/// The folder a drop came with is a fact, not a path to walk: nothing
	/// in it can climb, nothing in it is a control character, and it reads
	/// the way the person named it.
	#[test]
	fn a_drops_folder_is_tidied_never_walked() {
		assert_eq!(with_path("a/../b"), "b");
		assert_eq!(
			with_path("../../etc/passwd"),
			"etc/passwd",
			"no root to climb past"
		);
		assert_eq!(with_path("/Photos 2019//june/"), "Photos 2019/june");
		assert_eq!(with_path("./."), "");
		// Percent-encoded UTF-8 comes back as the name it was
		assert_eq!(with_path("Caf%C3%A9/f%C3%AAte%202019"), "Café/fête 2019");
		// A segment's filename cleaning: controls out, a backslash path is
		// its leaf
		assert_eq!(with_path("tabs\there/x\\y"), "tabshere/y");
		// Long is cut, never left dangling on a slash: 8 chars a segment
		// puts a slash exactly 512th, and it goes with the tail
		let long = ["abcdefg"; 80].join("/");
		let cut = with_path(&long);
		assert_eq!(cut.chars().count(), 511, "{cut}");
		assert!(!cut.ends_with('/'));
		// Absent is empty, and an ingest never carries one
		assert_eq!(Arrival::path_of(&axum::http::HeaderMap::new()), "");
		assert_eq!(Arrival::ingested("run").path, "");
		let dropped = Arrival::dropped("drop_1").along(with_path("a/b"));
		assert_eq!(dropped.path, "a/b");
		let json = serde_json::to_value(&dropped).unwrap();
		assert_eq!(json["path"], "a/b");
		assert!(
			serde_json::to_value(Arrival::dropped("drop_1"))
				.unwrap()
				.get("path")
				.is_none(),
			"empty is skipped on the wire"
		);
	}
}
