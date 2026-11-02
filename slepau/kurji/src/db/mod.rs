use std::{
	collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
	path::PathBuf,
};

use axum::http::StatusCode;
use common::{
	proquint::Proquint,
	utils::{LockRecover, LockedAtomic, get_secs},
};
use lazy_static::lazy_static;
use serde::{Deserialize, Serialize};
use serde_json::json;

use self::{
	task::{TaskCriteria, TaskQuery},
	version::VersionString,
};

pub mod blobs;
mod cache;
pub mod def;
pub mod extract;
pub mod facts;
pub mod facts_mine;
#[cfg(test)]
pub(crate) mod fixture;
pub mod fold;
pub mod meta;
pub mod oplog;
#[cfg(test)]
mod parity;
pub mod plan;
pub mod plans;
pub mod probe;
pub mod spine;
pub mod taken;
pub mod task;
pub mod tiff;
pub mod tool;
pub mod tree;
pub mod union;
pub mod version;
pub mod view;
pub mod views;
pub mod wait;

/// Re-exported for `socket::prewarm_page`: the pre-warm asks the record's own
/// default through the exact lookup `DEFAULT_VERSION` uses.
pub(crate) use def::default_version_of;
pub use version::ReadResolved;

/// MediaId uses u64 for a max of 2^64 combinations for less collisions.
/// As many as the neurons of 200 million humans combined.
pub type MediaId = Proquint<u64>;

/// Which records have been served since the last flush — the LRU signal's
/// write-through, moved off the serving path (the hardening plan's P2/R5).
///
/// Every cache hit used to clone the whole `Media`, serialize it and open
/// a redb write transaction, all while the handler held the DB's read
/// guard: a process-wide single-writer convoy in the middle of the 99%
/// path. The in-memory `count`/`last_hit` bumps stay exactly where they
/// were (a per-media lock, nanoseconds); only the disk write moves here.
///
/// The mark happens **where the bump happens** — inside the resolve, under
/// the DB's read guard, into this type's own mutex (`DB::resolve_key`,
/// [`DB::standin_path`]). That is the point: a row is marked exactly when
/// its `count`/`last_hit` actually moved, so a GET that served an original
/// (no version row, nothing changed) dirties nothing for the flusher to
/// re-write. What must never happen under a DB guard is the **redb
/// write**, and that is what moved out; a `HashSet::insert` behind a
/// mutex nobody holds across a DB guard is not a convoy. (The flusher
/// drains the set *before* it touches the DB, so this mutex is never held
/// while waiting on one — the one order that could bite.)
///
/// The flusher in `crate::serve` drains the set every 5 s or 256 dirty
/// ids, whichever comes first, and once more at graceful shutdown. So the
/// durable LRU signal may lag memory by up to five seconds. That is
/// deliberate and safe: `count`/`last_hit` are hints eviction reads, a
/// lost one costs at most one artifact evicted a little early, and the
/// alternative was a write transaction per thumbnail GET.
///
/// Handed out of [`DB`] at boot the way `task_wake` is — cloned out from
/// behind the lock once, then used without ever taking it again.
#[derive(Clone, Default, Debug)]
pub struct HitLog(std::sync::Arc<std::sync::Mutex<std::collections::HashSet<MediaId>>>);

impl HitLog {
	/// This record's hit counters just moved. Costs one `HashSet` insert
	/// behind this type's own mutex, so the resolve calls it in place,
	/// beside the bump it belongs to — the DB's read guard is fine to
	/// hold across it; a redb transaction never was.
	pub fn mark(&self, id: MediaId) {
		use common::utils::MutexRecover;
		self.0.mlock().insert(id);
	}
	/// How many records are waiting to be written back — the flusher's
	/// "256 dirty ids" trigger.
	pub fn len(&self) -> usize {
		use common::utils::MutexRecover;
		self.0.mlock().len()
	}
	pub fn is_empty(&self) -> bool { self.len() == 0 }
	/// Takes the dirty set, leaving an empty one behind. The flusher does
	/// this *before* it touches the DB, so it never waits on a DB guard
	/// while holding this mutex — which is what keeps the two orders from
	/// meeting.
	pub fn drain(&self) -> std::collections::HashSet<MediaId> {
		use common::utils::MutexRecover;
		std::mem::take(&mut *self.0.mlock())
	}
}

#[derive(Serialize, Clone, Debug)]
pub struct Media {
	pub id: MediaId,
	pub name: String,
	/// Published as a share link — a genuine custody fact of its own, with
	/// nothing to do with being on the counter (`docs/kurji.md`: the old
	/// wall — "nowhere on a `kept` record to keep it" — retires with the
	/// tier). Additive: an old savefile's curated-only `shared` key lands
	/// here unchanged; a `kept` record's absent key defaults to `false`.
	/// See [`DB::public_readable`], [`DB::on_the_counter`].
	pub shared: bool,
	/// Put on the counter by a hand ([`DB::put_on_the_counter`]) — one of
	/// the two facts [`DB::on_the_counter`] checks, alongside
	/// `arrival.how == Drop`. Not a wing, not a tier: a fact about
	/// whether an album, a share or an explicit promotion touched this
	/// record. Defaults to `true` — what every record before this fact
	/// existed was, and what a freshly-constructed one with no arrival
	/// stamp still is; an ingest always states its own `false`.
	///
	/// **This is the fact a view reads.** The `added` starter is
	/// `Arrival(Drop) | Counted(true)`, so a flip
	/// here moves that view's membership through its own question — no
	/// fence entry is written and none is needed (`docs/kurji.md`'s
	/// write-semantics table). The bare, DB-free read stays this field's
	/// job: [`DB::on_the_counter`] answers without an owner or a `DB`.
	pub counted: bool,
	pub meta: meta::FileMeta,
	#[serde(serialize_with = "sorted_versions")]
	pub versions: HashMap<version::VersionString, VersionInfo>,

	/// Media record creation time (in seconds since epoch)
	///
	/// Note: this is not the image's metadata creation time
	pub created: u64,

	/// When this was captured, off the date ladder ([`taken`]): a person's word
	/// (or the maker's, at the door — `taken::from_headers`), EXIF/container
	/// metadata, or a filename pattern — never mtime, never ingest time. `None`
	/// is an honest "undated". Additive: savefiles and spines from before the
	/// ladder load as undated and backfill.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub taken: Option<taken::Taken>,
	/// How it arrived ([`Arrival`]): a person's drop, with the drop it came
	/// in with, or an ingest run. Additive: records from before the stamp
	/// have none, and the librarian falls back to the clock for those.
	///
	/// **Boxed** (docs/ram.md, K4): two `String`s and a tag, 56 B inline on
	/// every record whether or not one ever arrived with a batch.
	/// `Option<Box<T>>` is 8 B when absent and serializes exactly as
	/// `Option<T>` — no byte on disk moves.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub arrival: Option<Box<Arrival>>,
}

/// `versions`, sorted by key on the way out. The map is hashed in RAM, and
/// a fresh iteration order per export re-chunked every record in the seal
/// (`db/spine.rs`) — same state, same bytes is what the dedup lives on.
/// Same JSON shape, only ordered.
fn sorted_versions<S: serde::Serializer>(
	versions: &HashMap<VersionString, VersionInfo>,
	s: S,
) -> Result<S::Ok, S::Error> {
	let mut rows: Vec<_> = versions.iter().collect();
	rows.sort_unstable_by(|a, b| a.0.0.cmp(&b.0.0));
	s.collect_map(rows)
}

impl Default for Media {
	fn default() -> Self {
		Self {
			id: Default::default(),
			name: Default::default(),
			shared: false,
			counted: true,
			meta: Default::default(),
			versions: Default::default(),
			created: Default::default(),
			taken: None,
			arrival: None,
		}
	}
}

/// The wire shape a [`Media`] deserializes from: today's fields, plus the
/// wing this crate used to store custody in (`docs/kurji.md`'s tier),
/// folded once on load and never written back out. Mirrors the
/// `taken`/`arrival` shims beside it — additive, and a savefile from
/// before any of this loads exactly as it always rendered.
#[derive(Deserialize, Default)]
#[serde(default)]
struct MediaWire {
	id: MediaId,
	name: String,
	shared: Option<bool>,
	counted: Option<bool>,
	/// The retired wing: `curated` folds to `counted: true`, `kept` to
	/// `false` — the exact fold `docs/kurji.md` asks for. Absent (a record
	/// already on the new wire, or one from before tiers existed either)
	/// falls back to `counted`'s own default.
	tier: Option<TierKind>,
	meta: meta::FileMeta,
	versions: HashMap<version::VersionString, VersionInfo>,
	created: u64,
	taken: Option<taken::Taken>,
	arrival: Option<Box<Arrival>>,
}
impl<'de> Deserialize<'de> for Media {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		let w = MediaWire::deserialize(deserializer)?;
		let counted = w.counted.unwrap_or(match w.tier {
			Some(TierKind::Curated) => true,
			Some(TierKind::Kept) => false,
			None => true,
		});
		Ok(Media {
			id: w.id,
			name: w.name,
			shared: w.shared.unwrap_or(false),
			counted,
			meta: w.meta,
			versions: w.versions,
			created: w.created,
			taken: w.taken,
			arrival: w.arrival,
		})
	}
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

/// The retired wing's name alone (`docs/kurji.md`, "the old castes die
/// with the pen"): what a savefile's `tier` key used to spell, and what a
/// patch or [`oplog::Op`] still says to flip [`Media::counted`] — the
/// hand-fact half of [`DB::on_the_counter`]. Never a field of [`Media`]
/// itself anymore, and never a user word: UIs name the places (the
/// gallery, the attic), not this.
#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TierKind {
	#[default]
	Curated,
	Kept,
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
impl From<&Media> for MediaStats {
	fn from(v: &Media) -> Self {
		let versions = v.versions.values().fold(0, |a, v| a + v.meta.size);
		let place = PlaceStats {
			count: 1,
			size: v.meta.size,
		};
		let curated = DB::on_the_counter(v);
		Self {
			size: if curated { v.meta.size + versions } else { 0 },
			gallery: if curated { place } else { Default::default() },
			stowed: if curated { Default::default() } else { place },
			conversions: ConversionStats { size: versions },
		}
	}
}
impl FromIterator<LockedAtomic<Media>> for MediaStats {
	fn from_iter<T: IntoIterator<Item = LockedAtomic<Media>>>(iter: T) -> Self {
		iter
			.into_iter()
			.map(|m| Self::from(&*m.rlock()))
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
	/// Seconds since epoch of the last hit ([`DB::resolve_key`],
	/// [`DB::standin_path`]) — the LRU eviction's key
	/// ([`DB::evict_cache_to_budget`]). `0` for a version from before this
	/// field existed, or one never served past its own build: the oldest
	/// possible age, first in line to go.
	#[serde(default)]
	pub(crate) last_hit: u64,
	/// This row is one of its record's *own* policy versions — a default
	/// or a pre-warm rung ([`DEFAULT_VERSION`], [`INITIAL_VERSIONS`]) —
	/// and so exempt from eviction: dropping one just means rebuilding it
	/// on the very next view of that media, forever.
	///
	/// **Decided at write time, not at scan time** (the hardening plan's
	/// P1). Eviction used to re-derive this by running the planner 2–4×
	/// per record across the whole corpus, per finished conversion; now
	/// [`DB::record_version`] asks the static tables once, for the one key
	/// it is inserting, and the answer rides the row. `#[serde(default)]`,
	/// so rows from before this field load as `false` and the boot pass in
	/// `impl From<DBData> for DB` stamps them from the same tables.
	///
	/// The one behavioural difference: protection is now sticky. A key the
	/// policy resolved to when it was built keeps its exemption even if a
	/// later, better artifact takes over as the policy's answer. That is
	/// conservative in the safe direction — a few more bytes kept, never a
	/// default evicted — and it costs a re-derivation of the whole corpus
	/// to avoid.
	#[serde(default, skip_serializing_if = "is_false")]
	pub(crate) policy: bool,
	/// **A long listen's progress**: how many spans of the recording have
	/// landed in this artifact. `None` for every version that is not a
	/// span-wise listen. The artifact is the VTT; this is the one number
	/// that lets a failure at span 40 of 60 resume instead of starting
	/// over.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub(crate) spans: Option<u32>,
	/// Whether the span-wise listen above is **whole**. A row with `spans`
	/// and not this is a listen in progress; the door answers `complete`
	/// only when this is set.
	#[serde(default, skip_serializing_if = "is_false")]
	pub(crate) complete: bool,
}

/// `#[serde(skip_serializing_if)]`'s predicate for a plain `bool`.
fn is_false(b: &bool) -> bool { !*b }

impl VersionInfo {
	/// A **derived artifact's** row: the file is already written
	/// ([`version::VersionReference::path_out`]), and this is what makes
	/// it a version of the record — counted by the cache budget, kept by
	/// the boot sweep, and removed with the record. Evictable by default:
	/// unlike a default thumbnail it costs a derivation, never a person's
	/// view, and losing it is a rebuild ([`DB::record_derived`]).
	pub fn derived(size: u64, _type: &str) -> Self {
		let mut info = Self::default();
		info.meta.size = size;
		info.meta._type = _type.into();
		// **Just made.** Both eviction sorts order ascending on
		// `(count | last_hit, Reverse(size))`, so a fresh row born
		// `last_hit: 0` is the *first* victim — largest first. An 8 MB
		// excerpt or a transcript that cost a model call must be able to
		// say it was just derived.
		info.last_hit = get_secs();
		info
	}

	/// **A span-wise listen's row**: the artifact is written, and `spans`
	/// records how many spans of the recording it holds; `complete` says
	/// whether the walk reached the end. A row with this and not `complete`
	/// is the durable marker a person's ask left behind
	/// ([`DB::request_full_listen`]).
	pub fn hear_spans(size: u64, _type: &str, spans: u32, complete: bool) -> Self {
		let mut info = Self::derived(size, _type);
		info.spans = Some(spans);
		info.complete = complete;
		info
	}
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
	/// Is this record a **recording** — the one kind a waveform is drawn for?
	///
	/// A video with a soundtrack is a video: its face is a frame, and its
	/// sound is a player's business, not an envelope's. A record no probe has
	/// measured yet answers off its mime, the same fallback the listen's own
	/// ask takes (`library_ends::full_listen`).
	pub fn is_audio(&self) -> bool {
		match self.meta.probe.as_ref() {
			Some(probe) => probe.kind == probe::SourceKind::Audio,
			None => probe::SourceKind::from_mime(&self.meta._type) == probe::SourceKind::Audio,
		}
	}

	/// The original's on-disk home: the blob store, named by the record's
	/// own full hash — see [`blobs`]. A record from before the store knows
	/// no hash: its original is still flat in [`crate::media_folder`], named
	/// by id, and it names that. The savefile import rehashes and lands what it
	/// can (`crate::db::spine`), so this fallback covers the record the
	/// import couldn't heal — nothing on disk yet, or a failed stage.
	pub fn original_path(&self) -> PathBuf {
		self
			.meta
			.b3()
			.map(|b3| blobs::path(&b3))
			.unwrap_or_else(|| blobs::legacy_path(self.id))
	}

	/// **Bytes are here, the path isn't yet.** dacru sends a run's content
	/// first and its paths last (`docs/anchor.md` §ingest) — one `tree`
	/// call at the end of a root's walk. Between the two an ingested
	/// record has its bytes and nothing else: no place, and no name,
	/// because the name comes off the tree leg ([`crate::ingest::tree`]).
	/// There is nothing the box can say about such a row, so it is not a
	/// member of any view ([`DB::resolve_membership`]) — it counts in
	/// `facts/mine`'s `arriving` and the run rows' `crossing`
	/// ([`facts_mine`]) — and it joins the view the moment its leg names it.
	///
	/// A drop is never this: it carries its filename on the door. Only an
	/// ingest names its content after the fact.
	pub fn still_arriving(&self) -> bool {
		self.name.is_empty()
			&& self
				.arrival
				.as_ref()
				.is_some_and(|a| a.how == Arrived::Ingest)
	}
}

lazy_static! {
	/// What every page and every drop pre-warms, keyed by mime-prefix
	/// criteria — executed per media by the doors' own demand signal
	/// ([`crate::socket::prewarm_page`]: a page about to render, or a drop
	/// that just landed), never at birth and never at boot (`docs/kurji.md`,
	/// seam 1). The same table is what the cache's eviction pass reads for a
	/// record's protected keys ([`DB::protected_keys`]): a rung named here is
	/// exempt, because dropping one just means rebuilding it on the very next
	/// view of that media, forever.
	///
	/// Policy, not data: it lives in code and ships with the binary, because
	/// the frontend's `IMAGE_LADDER` is its compile-time mirror and a savefile
	/// copy could — and did — silently drift from it. Normalization makes
	/// pre-warm free when the upload already qualifies (a phone's h264/aac mp4
	/// collapses to the original, a mov only remuxes), so retuning this only
	/// ever costs the builds that are genuinely missing.
	pub(crate) static ref INITIAL_VERSIONS: HashMap<TaskCriteria, Vec<TaskQuery>> =
		serde_json::from_value(json!({
			// The thumb door's own small rung first (`attic::THUMB_SMALL`,
			// `max=125`): a picture the counter doesn't hold is a field cell
			// whose picture *is* `GET /blob/{b3}/thumb?max=125`
			// (`Field.svelte`'s attic wing, `Attic.svelte`'s rows, the tree's
			// minis), the hottest key in a library that grew by ingest — and
			// a page's pre-warm queues in list order, so it lands first. Then
			// the tile's own rung, because every picture's tile asks it
			// (`web/common/utils/media.js`'s `poster_q`) — without it every
			// image's first *counter* look was a cold derive, one cell at a
			// time down the scroll, with a sibling rung standing in until it
			// landed — then the middle rung a retina grid cell picks when its
			// need passes the 500 (without it the browser's only honest
			// choice was 2000², 4× the pixels, for every such cell on every
			// phone), and the stage's key, also the bare-URL default. Before
			// the 125 was a policy rung, every attic cell of a library that
			// grew by ingest paid a cold derive the first time anything
			// looked at it, and the rung it built was evictable besides.
			"image": [
				{"version": "type=image/webp&max=125_2"},
				{"version": "type=image/webp&max=500_2"},
				{"version": "type=image/webp&max=1000_2"},
				{"version": "type=image/webp&max=2000_2"}
			],
			"video": [
				// The gallery's own rung, `ss=1` because frame 0 of real-world
				// video is routinely black — this is the poster key a video's
				// tile asks (`web/common/utils/media.js`'s `poster_q`), the same
				// 500 rung every other kind's poster lives at (the planner's
				// gate strips `ss` where time is meaningless, `plan::gate`).
				// The plain `500_2` is deliberately *not* here: nothing asks
				// for it, and a black tile is not an answer.
				{"version": "type=image/webp&max=500_2&ss=1"},
				// …and the thumb door's own small rung (`attic::thumb_version`,
				// `THUMB_SMALL`): the `ss=1` frame a dense cell asks for a
				// video, the video half of the image entry's 125 above — the
				// other rung a *cell* asks, before the stage's own looks.
				{"version": "type=image/webp&max=125_2&ss=1"},
				// …and the stage's: the same frame with room for a player
				{"version": "type=image/webp&max=1000_2&ss=1"},
				{"version": "type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k"}
			],
			// Kinds with no viewing default of their own still show up in the
			// gallery, which asks every media for `type=image/webp&max=500_2` — so
			// that exact key is what gets pre-warmed: an audio waveform, and a pdf's
			// first page (browsers render the pdf itself natively, so there's
			// nothing else worth building). A picture's own tiles ask the same key;
			// its entry above carries it beside the rungs it already had. Neither
			// kind has a *thumb* — `attic::thumb_version` answers `None` for both
			// (a waveform and a first page stay glyphs in the attic), so the thumb
			// door's own 125 is deliberately absent here.
			//
			// The waveform is audio's **only** rung. A container whose default is
			// the aac/mp4 version (`DEFAULT_VERSION`'s family `audio` line) has it
			// pre-warmed too — but from the default itself, by `prewarm_page`,
			// not restated here: the playable containers' own lines say `""`, and
			// copying which is which into a second table is the drift the
			// code-not-data rule exists to prevent.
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
			// **Audio containers a browser decodes on its own serve the
			// original**: wav, flac, ogg/opus, m4a/mp4-aac and mp3 are the
			// person's own bytes, and nothing is built — so a `.wav` plays as
			// itself instead of an aac transcode of itself. This is the mp3
			// line's own precedent (mp3→aac is lossy→lossy for zero gain),
			// spelled once per container. Both spellings of the ones that
			// differ are named because a criteria matches the string the record
			// carries, and that string is whichever read the file: the tree's
			// extension table (`attic::mime_of_name`: `audio/wav`) or the magic
			// bytes (`infer`: `audio/x-wav`).
			"audio/mpeg": "",
			"audio/x-wav": "",
			"audio/wav": "",
			"audio/x-flac": "",
			"audio/flac": "",
			"audio/ogg": "",
			"audio/opus": "",
			"audio/m4a": "",
			"audio/mp4": "",
			// Everything else audio — a container no browser decodes (midi,
			// amr, ape) or one we can't vouch for — gets the web-safe aac/mp4
			// version. 256k and not 128k because re-encoding a 256k m4a down is
			// quality loss plus CPU for marginal bytes — audio is small. The
			// longest-criteria lookup below picks a container's own line over
			// this one.
			"audio": "c_a=aac&b_a=256k"
		}))
		.unwrap();
}

#[derive(Debug, Default)]
pub struct DB {
	/// Should we allow new media by `public` user?
	pub allow_public_post: bool,

	/// The records somebody is using — a **bounded cache** over the
	/// spine's `records` table, not the corpus (docs/ram.md, K5).
	/// [`cache::MediaCache`] carries the write model, the no-fork rule
	/// and the id set that keeps "absent" from meaning "gone".
	media: cache::MediaCache,
	/// `owner → their record ids, ascending` — **the** ownership index.
	/// Never persisted (the spine's `owners` table is the on-disk truth),
	/// and kept in step at every one of the places ownership moves:
	/// [`DB::add`], [`DB::add_owner`], [`DB::del`], the record
	/// collections, the op-log's replay, and the boot rebuild that
	/// derives it in the first place.
	///
	/// **It replaced a `by_owner: HashMap<String, Vec<LockedWeak<Media>>>`**
	/// (docs/ram.md, K5). Weak refs *into the record map* answered every
	/// ownership question — `owned`, `get_all`, `user_stats`,
	/// `has_user_owner`, the breakdown's people — which was fine while
	/// every record was resident forever and a silent short answer the
	/// moment the record map became a cache: a weak whose record was
	/// evicted just stops being in the list, and nothing fails. Ids
	/// can't rot. An id here whose record is gone is skipped by the one
	/// lookup that reads it, so the answers mean exactly what they did.
	///
	/// A name with no ids is not an owner: the entry goes with its last
	/// id ([`DB::owner_ids_del`]), which is also what the `owners` table
	/// says — there is no row for someone who holds nothing.
	owner_ids: HashMap<String, BTreeSet<MediaId>>,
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

	/// The views (`docs/kurji.md`'s seam 2): membership + layout + fence,
	/// one person's each. Small and per-person, so it lives in memory
	/// beside the records and rides the savefile whole — see
	/// `views.rs`'s `DB::persist_view` and `db::spine`'s `K_VIEWS`.
	views: HashMap<views::ViewId, views::View>,

	/// **The views this build can't read** (`db::spine`'s per-view
	/// salvage): id → their JSON, exactly as the blob held it.
	///
	/// They are not in `views`, and no door can render, edit or address
	/// them; they are here so that nothing can *write them away*. `K_VIEWS`
	/// is one blob holding every owner's views and every write restates the
	/// whole map, so before this a view from a newer Talebox that failed to
	/// decode was erased from the spine by the next write anywhere on the
	/// box — the salvage's log line its only trace, and a lost home view
	/// quietly re-minted by [`DB::mint_views`].
	/// [`DB::persist_view`] puts them back, verbatim, on every write.
	unread_views: BTreeMap<views::ViewId, serde_json::Value>,

	/// The runs' own state (`docs/ingest_status.md` §5): `(owner, run)` →
	/// the plan its caller announced, the server clock the box last heard
	/// from it, the end it announced and the receipt it left. Small,
	/// short-lived (two run windows, and capped — [`plans::MAX_RUN_STATES`]),
	/// and never progress — the counts come off the records themselves. The
	/// on-disk truth is one config row (`db::spine`'s `K_INGEST_PLANS`) plus
	/// one receipt row per run (`K_RUN_RECEIPT`); this map is their hot
	/// mirror, kept by [`plans::DB::note_run_call`] and its two ends and
	/// loaded at boot like the views.
	run_states: plans::RunStates,
	/// When [`DB::run_states`] was last written to the spine — `seen`'s
	/// debounce ([`plans::SEEN_FLUSH_SECS`]): every door call moves the
	/// mirror, but a whole-map commit is paid at most once a minute, and a
	/// crash losing the last minute only makes `seen` conservative (a run's
	/// records carry the floor [`plans::verdict`] falls back to).
	run_states_flushed: u64,

	task_queue: VecDeque<task::Task>,
	/// **A derivation is running** (`docs/kurji.md`): the loop's
	/// own task weighs one conversion slot while it is in flight, and the
	/// fill loop below subtracts it from the same budget it prices
	/// conversions against — so a corpus-wide pass and a family's photo
	/// conversions share one box instead of fighting for it, and neither
	/// starves the other.
	pub derive_in_flight: bool,
	/// What `task_queue` holds, by reference — the merge test, in O(1).
	/// A batch ingest queues thousands of these and every one of them used
	/// to walk the whole deque looking for its twin (the hardening plan's
	/// P11). Derived from `task_queue` and kept in step by the three places
	/// that touch it: [`DB::queue`], [`DB::purge_tasks`], and the
	/// conversion service's completion drain ([`DB::take_task`]).
	queued: std::collections::HashSet<version::VersionReference>,
	/// Rung by [`DB::queue`] whenever new work lands, so the conversion
	/// service starts it now instead of at its next poll. An `Arc` because
	/// the service clones it out from behind the DB's lock and sleeps on it.
	task_wake: std::sync::Arc<tokio::sync::Notify>,
	/// Records whose in-memory hit counters have moved since the last
	/// flush ([`HitLog`]) — the write-through the serving path no longer
	/// does inline. Handed out at boot exactly like `task_wake`.
	hits: HitLog,
	/// Every version row's `meta.size`, summed — the cache byte budget's
	/// running total, so eviction can ask "are we over?" without walking
	/// the corpus (the hardening plan's P1). Derived: summed at boot from
	/// the rows (after `def::heal` has dropped what it drops), and
	/// maintained at every place a version row is inserted or removed —
	/// [`DB::record_version`], the eviction pass, [`DB::del`]. An atomic
	/// because `record_version` runs under a *read* guard; the records
	/// themselves mutate through their own per-media locks. The eviction
	/// scan re-states it from its own walk, so any drift heals there.
	conversion_bytes: std::sync::atomic::AtomicU64,
	/// When the last budget eviction pass ran, in seconds since epoch —
	/// the debounce ([`DB::evict_cache_to_budget`]). `0` means "never",
	/// so the first pass after boot runs at once.
	evict_last: std::sync::atomic::AtomicU64,

	/// The truth on disk (M0b): every mutation writes through, the op-log
	/// rides each commit. `None` is a DB that lives in memory only — the
	/// unit tests' default, and exactly what a savefile-era DB was.
	spine: Option<std::sync::Arc<spine::Spine>>,
}
impl DB {
	pub fn tasks_len(&self) -> usize { self.task_queue.len() }
	pub fn tree(&self) -> &tree::Tree { &self.tree }
	pub fn tree_mut(&mut self) -> &mut tree::Tree { &mut self.tree }
	/// The hit log ([`HitLog`]) — cloned out from behind the lock once, at
	/// boot, the way the conversion service takes `task_wake`. The resolve
	/// marks a record here when it bumps its counters; `crate::serve`'s
	/// flusher writes the rows back. Doors don't mark: they'd mark GETs
	/// that changed no row.
	pub fn hits(&self) -> HitLog { self.hits.clone() }

	/// The one predicate every gallery-shaped read now collapses to
	/// (`docs/kurji.md`, "the tier's two jobs"): a person's own upload
	/// (`arrival.how == Drop`), or a hand put it there
	/// ([`Media::counted`], set by [`DB::put_on_the_counter`]). Replaces
	/// every old `is_curated()`/`Tier::Curated` read — the gallery listing,
	/// the quota, the timeline's `on_display`, the admin breakdown — with
	/// no change to what any of them answer.
	///
	/// Seam 2 (views) routes the arrival half through the same filter the
	/// `added` starter view is built from
	/// ([`views::Filter::Arrival`]) — one predicate, not two copies of it
	/// drifting apart.
	///
	/// **And the hand-promotion half is the same predicate's own second
	/// clause, not a fence.** The `added` question is
	/// `Arrival(Drop) | Counted(true)`, so a view, a
	/// mount or the edge line reads a hand promotion off the record's
	/// `counted` — the fact this function reads — and [`DB::put_on_the_counter`]
	/// writes nothing else. The fence is the person's hand-corrections to a
	/// question (`fence.out` subtracts; a `fence.in_` entry is the record
	/// of a told), never a membership override, so a view-based renderer
	/// and this predicate can't disagree. This function stays a bare-`Media`,
	/// DB-free read on purpose: it's exercised that way
	/// (`a_savefile_from_before_the_counter_loads_unchanged`,
	/// `MediaStats`/`Entry::of`/`breakdown`'s per-record scans, none of
	/// which carry an owner or a `DB`). Behaviour here is unchanged;
	/// nothing about its callers moves.
	pub fn on_the_counter(media: &Media) -> bool {
		views::Filter::Arrival(Arrived::Drop).matches_local(media, &views::Local::default())
			|| media.counted
	}
}

/// The caretaker's numbers (`GET /kurji/breakdown`): the household's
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
	/// **The R7 health line**: write transactions the spine couldn't land
	/// since it opened ([`common::spine::Spine::commit_failures`]). Zero on
	/// a healthy box; anything else means a door served over a disk that
	/// said no, and memory is ahead of the truth on disk until the next
	/// boot rebuilds the indexes from the rows. A box with no spine (every
	/// unit test) has no write transactions to lose and reports zero, like
	/// every number here.
	commit_failures: u64,
}
impl From<&DB> for DBStats {
	fn from(db: &DB) -> Self {
		Self {
			task_queue: db.task_queue.len(),
			media: db.media.count(),
			commit_failures: db.spine.as_ref().map_or(0, |s| s.commit_failures()),
		}
	}
}

/// A spine refusal as the pair kurji's doors answer with — the 500 whose
/// whole body is [`def::COMMIT_REFUSED`], the same bytes
/// [`common::utils::DbError::Custom`] renders, for the handlers that spell
/// their error as `(StatusCode, String)` rather than a [`DbError`].
///
/// The R7 half a door hands a person when a commit it already decided on
/// didn't land.
pub(crate) fn commit_refused() -> (StatusCode, String) {
	(
		StatusCode::INTERNAL_SERVER_ERROR,
		def::COMMIT_REFUSED.to_string(),
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// **A record's size is a decision, not an accident** (docs/ram.md,
	/// K4). Every record the box holds is one of these, resident, so a
	/// field added inline here costs `size_of` × the corpus: one
	/// `Option<u64>` that is almost always `None` is 8 MB at a million
	/// records, and `Probe` — 232 B of mostly-absent options — was 232 MB.
	///
	/// Boxing `probe`, `exif` and `arrival` took a record from **504 B to
	/// 216 B**. What is left is all load-bearing and stays inline:
	/// `meta.b3` (40 B) is the dedup key, present on every record and
	/// copied out on every ingest lookup — a `Box` there would trade 32
	/// inline bytes for a pointer *and* a 32-B allocation; `versions`
	/// (48 B) is a `HashMap` that allocates nothing while empty; `name`
	/// and `meta._type` are the two `String`s a record is about.
	///
	/// So this is not a budget with room in it. If it fails, the question
	/// isn't the number — it's whether the new field belongs inline or
	/// behind a `Box`.
	#[test]
	fn a_record_stays_small() {
		let size = std::mem::size_of::<Media>();
		assert!(
			size <= 216,
			"Media grew to {size} B — inline, or behind a Box? (docs/ram.md, K4)"
		);
	}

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
