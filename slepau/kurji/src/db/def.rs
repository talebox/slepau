use std::{
	collections::{BTreeMap, BTreeSet, HashMap, HashSet},
	path::{Path, PathBuf},
	sync::{Arc, RwLock},
	time::{Duration, SystemTime},
};

use common::{
	proquint::Proquint,
	utils::{DbError, LockRecover, LockedAtomic, get_secs},
	vreji::log_node,
};
use kurji::{MEDIA_HISTORY_WINDOW_SECS, cache_folder, media_folder};
use log::info;
use pool::{Pool, head::Marks, seal::Address};
use serde::{Deserialize, Serialize};

use super::{
	Breakdown, ClaimSource, DB, DEFAULT_VERSION, INITIAL_VERSIONS, MachineUse, Media,
	MediaId, MediaStats, PersonUse, VersionInfo, blobs, cache,
	oplog::Op,
	plan::{self, Plan, VERSIONS_CAP},
	probe::SourceKind,
	spine::{Rows, Stamped, UnreadViews},
	taken::{self, Taken},
	task::Task,
	tree,
	version::{ReadResolved, VersionPath, VersionReference, VersionString},
	views,
};

/// One recording a person asked to hear whole, as the media store knows it:
/// the content hash the door fetches by, the duration the probe measured,
/// and how many spans have already landed ([`DB::full_hear_requests`]).
pub(crate) struct FullListen {
	pub id: MediaId,
	pub hash: super::meta::BlobHash,
	pub duration: Option<f32>,
	pub done: u32,
}

/// One recording a waveform is owed for, as the media store knows it: where
/// its own bytes are, and the duration the probe measured — the number the
/// fold's bucket edges are cut from ([`DB::peaks_owed`]).
///
/// `secs` is `None` for a record no probe has measured; the pass leaves that
/// one owed rather than drawing against an invented length.
pub(crate) struct PeaksOwed {
	pub id: MediaId,
	pub path: PathBuf,
	pub secs: Option<f32>,
}

/// **Is the waveform on disk the one this recording's length asks for?**
///
/// The bucket count is not written into the artifact's bytes, so both sides
/// recompute it from the record's own probed duration — the same number the
/// fold cut its edges from ([`crate::derive::peaks::sized_for`]). A missing
/// file, an unmeasurable record, or a length that disagrees is **not fresh**:
/// stale is owed, never served as if it were the contract.
fn peaks_fresh(id: MediaId, key: &VersionString, secs: Option<f32>) -> bool {
	let Some(secs) = secs else { return false };
	let path = VersionReference::from((id, key.clone())).path_out();
	std::fs::metadata(&path)
		.map(|meta| crate::derive::peaks::sized_for(meta.len() as usize, secs))
		.unwrap_or(false)
}

/// What a door says when the write it already decided on didn't reach the
/// disk (the hardening plan's R7).
///
/// The spine logs and counts the failure itself; this is the half the
/// person gets. "Nothing was lost" is the literal truth: the transaction
/// was all-or-nothing, so the thing they asked to change is exactly as it
/// was, and asking again is the whole fix.
pub const COMMIT_REFUSED: &str =
	"Couldn't make that stick — nothing was lost, try again.";

/// How often the cache budget's eviction pass may run, in seconds.
///
/// It walks every version row, so running it per finished conversion
/// during an import was the whole of the hardening plan's P1. A box over
/// budget stays over for at most this long — the per-record
/// [`plan::VERSIONS_CAP`] is still enforced inline — and a box under
/// budget never runs it at all.
const EVICT_DEBOUNCE_SECS: u64 = 30;

/// Instruments the hardening plan's acceptance tests read — **`cfg(test)`
/// only**, so a release binary carries neither the cells nor the
/// increments. They count things a unit test can't otherwise see: how
/// often the eviction pass actually ran, whether it asked the planner,
/// how many transactions and barriers a batch cost.
///
/// **Per thread, not per process.** The suite runs dozens of tests at
/// once and most of them commit something; a shared counter would measure
/// the whole suite instead of the span under test. Every one of these
/// paths is synchronous, so "this thread" is exactly the operation the
/// caller is asking about.
#[cfg(test)]
pub(crate) mod test_counters {
	use std::cell::Cell;

	thread_local! {
		/// Every call to [`super::DB::persist_barrier`], spine or no spine.
		pub(crate) static BARRIERS: Cell<usize> = const { Cell::new(0) };
		/// Every call to [`super::DB::spine_commit`], spine or no spine.
		pub(crate) static COMMITS: Cell<usize> = const { Cell::new(0) };
		/// Every [`super::DB::persist_media`] with `durable: true`.
		pub(crate) static DURABLE_ROWS: Cell<usize> = const { Cell::new(0) };
		/// Budget eviction passes that got past the debounce and the
		/// short-circuits — the scan itself.
		pub(crate) static EVICTIONS: Cell<usize> = const { Cell::new(0) };
		/// Planner runs ([`super::policy_keys`]) — the per-record
		/// `plan::plan` round trips the old eviction paid across the whole
		/// corpus, per finished conversion.
		pub(crate) static PLANNER: Cell<usize> = const { Cell::new(0) };
		/// Planner runs that happened *inside* an eviction pass. The plan's
		/// P1 gate: this must stay zero.
		pub(crate) static PLANNER_IN_EVICTION: Cell<usize> = const { Cell::new(0) };
		/// Every [`super::stamp`] that minted a counter — i.e. every commit
		/// that carried an op and asked the spine for
		/// [`common::spine::Spine::next_counter`]. The rows-only commits (the
		/// hit flusher's every five seconds, the boot backfill) must not move
		/// it.
		pub(crate) static COUNTERS: Cell<usize> = const { Cell::new(0) };
		/// **The commit-failure seam**: while set, the next row write a
		/// commit asks this schema for is refused, which is the failure a
		/// full disk gives the spine — same transaction, same abort, same
		/// [`common::spine::Spine::commit_failures`] bump, same `error!`.
		/// It is how the R7 door tests watch a door refuse instead of
		/// acking; one-shot, so a test can't leak a refusal into the next
		/// commit.
		pub(crate) static REFUSE_ROWS: Cell<bool> = const { Cell::new(false) };
	}

	pub(crate) fn get(c: &'static std::thread::LocalKey<Cell<usize>>) -> usize {
		c.with(|c| c.get())
	}
	pub(crate) fn add(c: &'static std::thread::LocalKey<Cell<usize>>, n: usize) {
		c.with(|c| c.set(c.get() + n));
	}
	pub(crate) fn bump(c: &'static std::thread::LocalKey<Cell<usize>>) { add(c, 1) }
	/// Arms [`REFUSE_ROWS`] on this thread — the test's half of the seam.
	pub(crate) fn refuse_rows() { REFUSE_ROWS.with(|c| c.set(true)) }
	/// Takes the armed refusal, if any: what the schema asks before it
	/// writes its rows.
	pub(crate) fn rows_refused() -> bool { REFUSE_ROWS.with(|c| c.replace(false)) }
}

/// One blob's row in the dedup index: the record a hash lookup answers
/// with, and how many more records hold the same bytes. Dedup keeps
/// `others` at zero — known bytes join their record as an owner
/// ([`DB::add`]) — so a count is history: records from before the add
/// checked under the lock, or a legacy original that hashed to bytes
/// already on record. A delete reads it before unlinking the blob.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tenancy {
	pub id: MediaId,
	pub others: u32,
}

/// What a record birth or join does when the spine can't land its write.
///
/// [`DB::add`]/[`DB::own`] swallow: the spine logged and counted it, and
/// memory stays ahead of disk, which is the write-through's own rule for
/// a write nobody's request is waiting on. [`DB::add_with`],
/// [`DB::add_owner_with`] and the doors they serve refuse: the caller
/// gets the failure back and memory goes back to what disk says (the
/// hardening plan's R7). Two spellings of one body, so the dedup join and
/// the birth can't drift apart.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Commit {
	Swallow,
	Acked,
}

/// One more record for `b3`: the row's record when the blob is new to
/// the index, one more tenant otherwise.
fn index_tenant(
	by_hash: &mut HashMap<super::meta::BlobHash, Tenancy>,
	b3: super::meta::BlobHash,
	id: MediaId,
) {
	match by_hash.entry(b3) {
		std::collections::hash_map::Entry::Vacant(v) => {
			v.insert(Tenancy { id, others: 0 });
		},
		std::collections::hash_map::Entry::Occupied(mut o) => {
			if o.get().id != id {
				o.get_mut().others += 1;
			}
		},
	}
}

impl DB {
	/// A free [`MediaId`]. Refuses rather than panics: every caller holds
	/// the db's guard, and a panic there poisons the lock for every door
	/// (see the hardening plan's R1). The error is the sentence a door
	/// hands the person.
	///
	/// **Not what a new record's id is** (`docs/family_services.md`,
	/// kurji): a random draw cannot promise that two boxes uploading the
	/// same bytes mint one record. Births go through [`DB::id_for_hash`];
	/// this stays for the callers that need a name for something that is not
	/// a record — an upload's temp spool, a test fixture.
	pub fn new_id(&self) -> Result<MediaId, String> {
		for _ in 0..12 {
			let id = MediaId::default();
			if !self.media.contains(id) {
				return Ok(id);
			}
		}
		log::error!("new_id found no free id in 12 tries — the id space is crowded");
		Err("Couldn't file that one — try again.".into())
	}

	/// **The id a record for these bytes is born with** — the first 8 bytes
	/// of the blake3 as a proquint, as `docs/family_services.md` decides,
	/// so two boxes that uploaded the same bytes derive one [`MediaId`] and
	/// the fold sees one record. A collision with an id already on the box
	/// re-derives with a salt (the address and the salt hashed, first 8
	/// bytes), deterministically.
	///
	/// **The salt is a local repair, not a cross-box promise.** A box that
	/// holds the colliding record derives the salted id while a box that
	/// never saw it derives the unsalted one, so that pair *can* fork — and
	/// the plan's "the fold dedupes by hash first" is the merge half that
	/// would close it. This fold keys by id and does not remap a collision,
	/// which is the honest trade for a 2^-64 event: named, not hidden.
	pub fn id_for_hash(&self, b3: &super::meta::BlobHash) -> Result<MediaId, String> {
		let base = b3.quint();
		if !self.media.contains(base) {
			return Ok(base);
		}
		for salt in 1u32..12 {
			let mut hasher = blake3::Hasher::new();
			hasher.update(b3.hex().as_bytes());
			hasher.update(&salt.to_le_bytes());
			let id = super::meta::digest_to_quint(&hasher.finalize());
			if !self.media.contains(id) {
				return Ok(id);
			}
		}
		log::error!("id_for_hash found no free id in 12 tries — the id space is crowded");
		Err("Couldn't file that one — try again.".into())
	}

	/// Resolves a version to a servable path, via the planner: the original when it
	/// already satisfies the request, an existing artifact when one fits, a queued
	/// conversion otherwise. Files that went missing (cache wipes, ...) transparently
	/// turn into a re-conversion request.
	///
	/// The old shape, kept for the callers that only ever wanted a path
	/// (`attic`, `librarian`). Everything that serves a person goes through
	/// [`DB::resolve_version_read`], which says the same things with the
	/// stand-in and the eta already in hand.
	pub fn version_path(&self, _ref: VersionReference) -> VersionPath {
		match self.resolve(&_ref) {
			ReadResolved::Serve(path, _) => VersionPath::Ready(path),
			ReadResolved::Failed(e) => VersionPath::Failed(e),
			// `resolve` never stands in for a build, so both "not on disk"
			// answers are the same queue to this shape.
			ReadResolved::NeedsBuild(_ref) | ReadResolved::StandIn(_, _, _ref) => {
				VersionPath::Queue(_ref)
			},
		}
	}

	/// The planner's answer for one request, **read-only**: no redb
	/// transaction, no queueing, nothing but the DB's read guard and the
	/// record's own lock (the hardening plan's P2/P3/R5). The shared core
	/// of [`DB::version_path`] and [`DB::resolve_version_read`], answering
	/// in the latter's own shape: it never stands in for a build — that
	/// half is [`DB::build_or_standin`], and it is the caller's to ask.
	fn resolve(&self, _ref: &VersionReference) -> ReadResolved {
		let Some(media) = self.get(_ref.id) else {
			return ReadResolved::Failed(format!("Media {} not found", _ref.id).into());
		};

		// Plan under the read lock, then drop it: resolving a hit bumps the
		// artifact's count, which needs the media's own write lock
		let id;
		let plan = {
			let media = media.rlock();
			id = media.id;
			let request = match _ref.version.to_version() {
				Ok(v) => v,
				Err(e) => return ReadResolved::Failed(e),
			};
			plan::plan(&media.meta, &request, &media.versions)
		};
		match plan {
			Plan::ServeOriginal => {
				let m = media.rlock();
				ReadResolved::Serve(m.original_path(), m.meta.clone())
			},
			Plan::Invalid(e) => ReadResolved::Failed(e),
			Plan::ServeExisting(key) => self.resolve_key(&media, id, key),
			Plan::Remux(v) | Plan::Transcode(v) => self.resolve_key(&media, id, (&v).into()),
		}
	}

	/// One explicit version, resolved for serving and nothing else — the
	/// pinned read-only contract (`ReadResolved`). Takes `&self`, never
	/// mutates the DB, never opens a transaction: a `NeedsBuild` is the
	/// caller's cue to take the write guard once and call
	/// [`DB::queue_build`].
	///
	/// **A definite key is only ever its own artifact.** It names content —
	/// the caller spelled a version — so a build that hasn't happened yet is
	/// a hold or a `202 + Retry-After`, never another file's bytes. Answering
	/// it with a sibling rung (or the original) is the ladder's trick for the
	/// *bare* URL, whose viewer carries the `x-upgrade-eta` latch that swaps
	/// the stand-in in place; a `<source>`/`<img>` on a version URL has no
	/// such latch, and a body (or its length) that changes under it is a
	/// media element's `NET_PARTIAL_TRANSFER`. So the stand-in is
	/// [`DB::default_read`]'s alone ([`DB::build_or_standin`]).
	pub fn resolve_version_read(&self, _ref: &VersionReference) -> ReadResolved {
		self.resolve(_ref)
	}

	/// A build that hasn't happened yet, answered the ladder's way: an
	/// already-built rung of the same family stands in *now* (never a
	/// final answer, so nothing caches it for a year), otherwise the
	/// caller is told to queue the real thing.
	///
	/// **The bare/default door's alone** ([`DB::default_read`],
	/// [`DB::resolve_default_read`]): a URL with no version names *a look at
	/// this record*, its viewer holds the `x-upgrade-eta` latch, and a rung
	/// standing in beats a blank stage. A definite key
	/// ([`DB::resolve_version_read`]) names content and never stands in.
	///
	/// `key` is the planner's normalized reference — what gets queued and
	/// priced. `ask` is the request as it arrived, and the stand-in is chosen
	/// against *it*: `normalize` drops a same-format `type` from the key, so
	/// only the ask still knows a strict request wants its own format.
	fn build_or_standin(
		&self,
		key: VersionReference,
		ask: &VersionReference,
	) -> ReadResolved {
		// The row rides along everywhere but here: a stand-in served from
		// this door always carries an `x-upgrade-eta`, and nginx drops that
		// header across an internal redirect — so `ends.rs` never offloads
		// one, and the type it would have saved an open on is a type it
		// reads off the bytes it is streaming anyway.
		match self.standin_path(ask) {
			Some((path, _meta)) => {
				let eta = self.build_eta(key.id, &key.version);
				// The reference rides along: serving a rung is only half the
				// answer, and the caller can't rebuild this key from its own
				// request — it is the planner's normalized one (amendment 1).
				ReadResolved::StandIn(path, eta.max(0.).ceil() as u64, key)
			},
			None => ReadResolved::NeedsBuild(key),
		}
	}

	/// [`DB::resolve_default_read`]'s answer plus the one thing the enum
	/// can't carry: whether falling back to the original is the *final*
	/// word. Media we don't have is a final answer (there is nothing else
	/// coming); a default whose plan is broken is retried at the next
	/// boot, so its fallback stays provisional.
	fn default_read(&self, id: MediaId) -> (ReadResolved, bool) {
		let Some(media) = self.get(id) else {
			return (ReadResolved::Failed(DbError::NotFound), true);
		};
		// Nothing to build for this kind: the original *is* the answer
		let Some(default) = default_version_of(&media.rlock()) else {
			let m = media.rlock();
			return (ReadResolved::Serve(m.original_path(), m.meta.clone()), true);
		};
		match self.resolve(&(id, default).into()) {
			ReadResolved::Serve(path, meta) => (ReadResolved::Serve(path, meta), true),
			// A recorded failure is retried at next boot, so it may yet change
			ReadResolved::Failed(e) => (ReadResolved::Failed(e), false),
			// The ladder's promise holds for the default too: for a source
			// whose original no element can render (an svg or a camera raw —
			// the kinds whose default *is* a render), an already-built rung is
			// an answer and the original is not.
			ReadResolved::NeedsBuild(_ref) => {
				(self.build_or_standin(_ref.clone(), &_ref), false)
			},
			// `resolve` never stands in for anything; were one to arrive its
			// rung would be no more final than a queued build.
			answer @ ReadResolved::StandIn(..) => (answer, false),
		}
	}

	/// What a bare `/kurji/{id}` resolves to, read-only — the stage's
	/// default and the busiest URL kurji serves. The pinned contract's
	/// other half; see [`DB::resolve_version_read`].
	pub fn resolve_default_read(&self, id: MediaId) -> ReadResolved {
		self.default_read(id).0
	}

	/// The one write escalation a serving path makes: queue this build.
	/// Wraps [`DB::queue`], so a door takes the write guard once, queues
	/// everything it needs, and drops it (the hardening plan's P3).
	///
	/// **The priority is the caller's to say, and it is not a detail.**
	/// [`DB::queue`] files anything above `0` *ahead of its equals* — "a
	/// viewer is holding a connection open for this" — and a `0` at the
	/// very back — "nobody is watching; warm it when there's room". So:
	///
	/// - `10` when someone is waiting on this exact answer (a version URL
	///   that will hold, or a stand-in the viewer is looking at right now),
	/// - `0` for pre-warm and for the bare display URL, which never holds
	///   the connection and falls back to the original meanwhile.
	///
	/// Merging is by reference, so queueing an already-queued build is a
	/// no-op and no caller needs to check first.
	pub fn queue_build(&mut self, priority: usize, _ref: VersionReference) {
		self.queue((priority, _ref).into())
	}

	/// Ids of media the probe sweep still owes a visit: no probe yet
	/// (legacy uploads, pre-sweep), or one from before dates, tags or the
	/// phash were read ([`probe::Probe::date_read`],
	/// [`probe::Probe::tags_read`], [`probe::Probe::phash_read`]) — tags
	/// matter to audio alone and the phash to rasters alone, so only
	/// their own kind goes back for them. **A half a failed visit never
	/// settled stays owed**: the sweep marks one done only when the look
	/// produced it (`probe`'s join rule), so a file that was unreadable at
	/// its turn is asked again rather than blanked.
	pub fn unprobed(&self) -> Vec<MediaId> {
		let mut out = vec![];
		self.for_each_record_lossy(|m| {
			let owed = m.meta.probe.as_ref().is_none_or(|p| {
				!p.date_read
					|| (!p.tags_read && p.kind == SourceKind::Audio)
					|| (!p.phash_read && p.kind == SourceKind::Raster)
			});
			if owed {
				out.push(m.id);
			}
		});
		out
	}
	/// Queues default version if it hasn't been built, returning the Path to the original.
	/// Or returns the path to the default version. This is guranteed to always return a path.
	///
	/// The flag says whether that path is the *final* answer for this request.
	/// It isn't when we're falling back while the default builds — and a
	/// fallback must not be cached for a year, or the first viewer's browser
	/// pins it forever. The eta rides along as `x-upgrade-eta`, so the viewer
	/// can upgrade in place.
	/// [`DB::resolve_default_read`] and the queueing behind it, in one
	/// `&mut self` call — what a caller that has no use for the split
	/// still gets. The serving door takes the read-only half instead: it
	/// holds the write guard only when the answer is `NeedsBuild`.
	pub fn default_version_path(&mut self, id: MediaId) -> (PathBuf, bool, Option<f32>) {
		let (resolved, is_final) = self.default_read(id);
		match resolved {
			ReadResolved::Serve(path, _) => (path, is_final, None),
			ReadResolved::StandIn(path, _, _ref) => {
				// The eta at full precision — the read-only shape rounds it to
				// whole seconds for the header, this one predates that
				let eta = self.build_eta(id, &_ref.version);
				self.queue((0, _ref).into());
				(path, false, Some(eta))
			},
			ReadResolved::NeedsBuild(_ref) => {
				self.queue((0, _ref).into());
				(self.original_path(id), false, None)
			},
			ReadResolved::Failed(_) => (self.original_path(id), is_final, None),
		}
	}

	/// Where media `id`'s original bytes live: the blob store, named by the
	/// record's own full hash; a record from before the store names its flat
	/// file instead ([`Media::original_path`], and `db::spine`'s landing
	/// moves what it can into the store). An id the box doesn't hold
	/// resolves to an empty path, and opening that stays the 404 it always
	/// was.
	pub fn original_path(&self, id: MediaId) -> PathBuf {
		self
			.get(id)
			.map(|m| m.rlock().original_path())
			.unwrap_or_default()
	}

	/// Is this media published as a share link?
	///
	/// `shared` is a custody fact of its own now (`docs/kurji.md`): any
	/// record can hold it, on the counter or not — the old wall, where
	/// only a curated record could even hold the bit, retired with the
	/// tier it lived in.
	pub fn is_shared(&self, id: MediaId) -> bool {
		self
			.get(id)
			.map(|media| media.rlock().shared)
			.unwrap_or(false)
	}

	/// What a logged-out request may be served — **originals and already
	/// built artifacts, never a conversion**.
	///
	/// The hotlinking decision, made once and enforced by the signature:
	/// this takes `&self`, so there is no queue to push to from here. A
	/// public GET that could schedule planner work turns every crafted URL
	/// on a shared file into CPU somebody else pays for; the reachable
	/// artifact space per media is finite but far from free. So a planner
	/// `Queue` degrades to the original instead of being enqueued, and the
	/// `false` flag says the answer is provisional so no cache pins it for
	/// a year.
	///
	/// **The refusal is the *other* half, and it is the bare query's own.**
	/// A URL with no version is "this record, at its default" — one body, the
	/// original, and forever, which is what keeps a share link's audio stable.
	/// A **definite key** names content: this tier answers its own built
	/// artifact if it exists, and otherwise a plain `NotFound` rather than the
	/// original standing in. The old fallback was an existence-shaped lie — a
	/// body (and its `Content-Length`) that changed under one URL as builds
	/// landed, which is a media element's `NET_PARTIAL_TRANSFER`, and it made
	/// a guest URL a *version* URL the tier can never honour. A door renders
	/// the `NotFound` as the honest `404` (see `ends::media_get`). The
	/// consequence is that the public tier's answer only ever improves: the
	/// moment the owner (or the upload's own pre-warm) builds a version,
	/// visitors get it. Nothing they do makes one exist.
	///
	/// `Err` is reserved for requests that can never be satisfied — an
	/// unknown media, an impossible version, an unbuilt definite key — which
	/// are deterministic answers about the URL, not "come back later".
	///
	/// The [`FileMeta`](super::meta::FileMeta) is the row's own, exactly as
	/// [`ReadResolved::Serve`] carries it for the logged-in door: the type
	/// the encoder (or the upload's probe) wrote down, so an X-Accel
	/// offload never has to open the file and sniff its first bytes (the
	/// plan's P15). Every answer this door gives carries one now — an
	/// *artifact* stand-in included, since [`DB::standin_path`] hands back
	/// the row it read the count off ([`Option`] because the caller's field
	/// is one; a row from before types were kept still types as nothing,
	/// and nothing is what the door sniffs on).
	pub fn public_version_path(
		&self,
		id: MediaId,
		version: &VersionString,
	) -> Result<(PathBuf, bool, Option<super::meta::FileMeta>), DbError> {
		let media = self.get(id).ok_or(DbError::NotFound)?;
		let (original, original_meta) = {
			let m = media.rlock();
			(m.original_path(), m.meta.clone())
		};

		// Is this the bare URL ("whatever this record's default is") or a
		// definite key? The one decides whether a rung may stand in.
		let bare = version.0.is_empty();
		let wanted = if bare {
			// With no default there is nothing but the original
			match default_version_of(&media.rlock()) {
				Some(v) => v,
				None => return Ok((original, true, Some(original_meta))),
			}
		} else {
			version.to_owned()
		};

		let ask: VersionReference = (id, wanted).into();
		match self.resolve(&ask) {
			ReadResolved::Serve(path, meta) => Ok((path, true, Some(meta))),
			ReadResolved::Failed(e) => Err(e),
			// Only the **bare** query stands in: a rung that already exists
			// beats a blank stage, and its own row types it, so the X-Accel
			// offload never reopens the file to sniff (the plan's P15). A
			// definite key that isn't built is refused, below.
			ReadResolved::NeedsBuild(_) | ReadResolved::StandIn(..) if bare => {
				Ok(match self.standin_path(&ask) {
					Some((path, meta)) => (path, false, Some(meta)),
					None => (original, false, Some(original_meta)),
				})
			},
			// **A definite key answers only its own artifact.** Nothing stands
			// in for it — not a sibling rung, not the original. The visitor
			// may come back once somebody who *can* build (the owner's own
			// pre-warm does, at upload) has.
			ReadResolved::NeedsBuild(_) | ReadResolved::StandIn(..) => Err(DbError::NotFound),
		}
	}

	/// The best already-built stand-in for a queued version, or `None` when
	/// the item is genuinely cold — see [`plan::standin`] for what qualifies.
	///
	/// `_ref` is the **ask**, not the planner's normalized key: the stand-in is
	/// chosen against the request that arrived, so a strict same-format ask
	/// still gets its own format even though `normalize` dropped the `type`
	/// (and `strict`) from the key. Callers that hold a normalized key (the
	/// build queue) must hand the ask down beside it — see
	/// [`DB::build_or_standin`].
	///
	/// **The path comes with the row that answered for it**, the way
	/// [`DB::resolve_key`] hands one back: the stand-in's own
	/// [`meta::FileMeta`] for an artifact, the record's for the original,
	/// so a door that offloads to nginx never opens the file to guess its
	/// type (the hardening plan's P15). A key whose row went missing —
	/// a file in the cache dir nothing has a row for — types as
	/// `FileMeta::default()`, whose empty mime is the caller's cue to
	/// sniff, exactly as `resolve_key` does with the same case.
	///
	/// `&self` on purpose: serving a stand-in must never schedule work. The
	/// caller decides whether the real build gets queued behind it.
	pub fn standin_path(
		&self,
		_ref: &VersionReference,
	) -> Option<(PathBuf, super::meta::FileMeta)> {
		let media = self.get(_ref.id)?;
		let request = _ref.version.to_version().ok()?;
		let standin = {
			let media = media.rlock();
			plan::standin(&media.meta, &request, &media.versions)?
		};
		let path = match &standin {
			plan::Standin::Artifact(key) => {
				VersionReference::from((_ref.id, key.clone())).path_out()
			},
			plan::Standin::Original => media.rlock().original_path(),
		};
		if !path.exists() {
			return None;
		}
		// Serving it is usage: keep the eviction ledger honest. In memory
		// only — the row's write-through rides the [`HitLog`] flusher now,
		// so a hit never opens a redb transaction under the DB's read guard
		// (the hardening plan's P2/R5). The row's type is read here, in the
		// same guard as the bump, since it is the same row.
		let meta = match &standin {
			plan::Standin::Artifact(key) => {
				let meta = match media.wlock().versions.get_mut(key) {
					Some(info) => {
						info.count += 1;
						info.last_hit = get_secs();
						info.meta.clone()
					},
					None => Default::default(),
				};
				self.hits.mark(_ref.id);
				meta
			},
			plan::Standin::Original => media.rlock().meta.clone(),
		};
		Some((path, meta))
	}

	/// Roughly how long a cold build of `version` will take, for the long-build
	/// UX (`202 + Retry-After` instead of holding the connection). Media we don't
	/// have costs nothing to not build.
	pub fn build_eta(&self, id: MediaId, version: &VersionString) -> f32 {
		self.get(id).map_or(0., |media| {
			let media = media.rlock();
			plan::build_eta(&media.meta, &version.to_version().unwrap_or_default())
		})
	}

	/// The deque is kept sorted by priority (descending) at all times, so
	/// enqueueing is a partition point and an insert — never a full sort
	/// under the write lock (a batch ingest queues thousands of these).
	///
	/// The merge test rides `queued`, a set beside the deque: a batch
	/// ingest enqueues thousands of these and every one of them used to
	/// walk the whole backlog looking for its twin (the hardening plan's
	/// P11). The walk that remains is the *insert*, which a `VecDeque`
	/// needs anyway, and it only happens for work that is genuinely new.
	pub fn queue(&mut self, mut task: Task) {
		// Priced once, at enqueue, off the record as it is now — `pick_task`
		// re-weighed every candidate on every fill loop, taking a per-media
		// lock and a serde round trip each time (P11)
		task.price(self);
		if !self.queued.contains(&task._ref) {
			info!("Scheduled task {}.", task._ref);
			// The starvation warning's clock starts here, not at the
			// caller's construction: a task that waited for the queue is the
			// queue's wait.
			task.queued_at = Some(std::time::Instant::now());
			// Ahead of its equals for urgent work (a viewer is waiting),
			// behind them for background pre-warm — what push_front/push_back
			// did before the sort this replaces
			let at = if task.priority > 0 {
				self
					.task_queue
					.partition_point(|t| t.priority > task.priority)
			} else {
				self.task_queue.len()
			};
			self.queued.insert(task._ref.clone());
			self.task_queue.insert(at, task);
			// New work: ring the conversion service so it starts now, not at
			// the next poll — 5 seconds of dispatch lag on an idle box used
			// to dwarf the build itself
			self.task_wake.notify_one();
			return;
		}
		self.merge(task);
	}

	/// A task the queue already holds: fold the newcomer's waiters in, and
	/// re-place it if it just got more urgent.
	fn merge(&mut self, task: Task) {
		let Some(i) = self.task_queue.iter().position(|v| v._ref == task._ref) else {
			// `queued` said it was here and it isn't: the set drifted from
			// the deque. The records are the truth — take the work rather
			// than drop it, and let the set heal.
			log::error!("Task {} was queued but isn't in the deque.", task._ref);
			self.queued.remove(&task._ref);
			self.queue(task);
			return;
		};
		info!("Merged task {}.", task._ref);
		self.task_queue[i].callbacks.extend(task.callbacks);
		// Promotion is the one merge that can break the order: pull it
		// out and re-insert at its new place, after its new equals —
		// exactly where the old stable sort would have left it
		if task.priority > self.task_queue[i].priority {
			let mut promoted = self.task_queue.remove(i).unwrap();
			promoted.priority = task.priority;
			let at = self
				.task_queue
				.partition_point(|t| t.priority >= promoted.priority);
			self.task_queue.insert(at, promoted);
		}
		// No wake: the service already knows about this task, and a merge
		// never changes whether anything fits the budget, only the order
	}

	/// Takes one task off the queue by reference — the completion path's
	/// half of `queued`'s bookkeeping.
	pub(crate) fn take_task(&mut self, _ref: &VersionReference) -> Option<Task> {
		self.queued.remove(_ref);
		let i = self.task_queue.iter().position(|v| v._ref == *_ref)?;
		self.task_queue.remove(i)
	}

	/// Marks a queued task as started, and says whether it was there to
	/// mark — the conversion service's fill loop.
	pub(crate) fn start_task(&mut self, _ref: &VersionReference) {
		if let Some(task) = self.task_queue.iter_mut().find(|t| t._ref == *_ref) {
			task.started = Some(std::time::Instant::now());
		}
	}

	/// Whether the fill loop has started this queued build — what a waiting
	/// door reads to tell "the box is working on it" from "no slot fits it".
	/// A build that has finished is gone from the queue and answers `false`,
	/// which is honest: it is no longer waiting on anything.
	pub(crate) fn started(&self, _ref: &VersionReference) -> bool {
		self
			.task_queue
			.iter()
			.any(|t| t._ref == *_ref && t.started.is_some())
	}

	/// One record, resident or not — the read every door goes through.
	///
	/// A miss falls through to the row (docs/ram.md, K5). A **redb error
	/// answers `None`**, which is the same thing this signature has
	/// always said and the honest answer for a read: the record can't be
	/// served either way. It is not the same thing as gone, and nothing
	/// treats it that way — the cache's id set, not this, is what says
	/// whether a record exists, so a failed read leaves every index and
	/// every ownership exactly where it was. It is logged at `error!`,
	/// loudly, because a spine that can't read a row it has is a broken
	/// box, not a missing record.
	pub fn get(&self, id: MediaId) -> Option<LockedAtomic<Media>> {
		match self.media.look(id) {
			cache::Slot::Hot(media) => Some(media),
			cache::Slot::Unknown => None,
			// Cold with no spine can't happen: nothing sets a bound until
			// one attaches, so a spine-less DB never lets a record go.
			cache::Slot::Cold => {
				let spine = self.spine.as_ref()?;
				match super::spine::read_record(spine, id) {
					Ok(Some(mut media)) => {
						hydrate(&mut media);
						Some(self.media.filled(media))
					},
					Ok(None) => {
						log::error!("{id} is on the box but has no row — the spine lost it.");
						None
					},
					Err(e) => {
						log::error!("Couldn't read {id} back: {e}");
						None
					},
				}
			},
		}
	}
	/// [`DB::get`] for a run of ids, skipping the ones that aren't here —
	/// what every "everything this person owns" answer goes through.
	/// One call so the record cache can fill a whole page's misses under
	/// a single read transaction instead of opening one per record.
	pub(crate) fn get_many(
		&self,
		ids: impl IntoIterator<Item = MediaId>,
	) -> Vec<LockedAtomic<Media>> {
		let ids: Vec<MediaId> = ids.into_iter().collect();
		let mut slots: Vec<Option<LockedAtomic<Media>>> = Vec::with_capacity(ids.len());
		let mut cold: Vec<MediaId> = vec![];
		for &id in &ids {
			match self.media.look(id) {
				cache::Slot::Hot(media) => slots.push(Some(media)),
				cache::Slot::Cold => {
					cold.push(id);
					slots.push(None);
				},
				cache::Slot::Unknown => slots.push(None),
			}
		}
		// The misses, all of them, under one read transaction — this is
		// the difference between a page costing a redb open and a page
		// costing one per record.
		if !cold.is_empty()
			&& let Some(spine) = &self.spine
		{
			match super::spine::read_records(spine, cold) {
				Ok(rows) => {
					let mut filled: HashMap<MediaId, LockedAtomic<Media>> = rows
						.into_iter()
						.map(|mut media| {
							hydrate(&mut media);
							(media.id, self.media.filled(media))
						})
						.collect();
					for (slot, id) in slots.iter_mut().zip(&ids) {
						if slot.is_none() {
							*slot = filled.remove(id);
						}
					}
				},
				Err(e) => log::error!("Couldn't read a page of records back: {e}"),
			}
		}
		slots.into_iter().flatten().collect()
	}

	/// Every record the box holds, one at a time — **the** door for a
	/// whole-corpus walk (docs/ram.md, K5).
	///
	/// With a spine this is a range scan of the `records` table, not a
	/// walk of the record map: the map is a bounded cache over those
	/// rows, so walking it would answer for the hot records and say
	/// nothing about the rest — a short answer with nothing failing,
	/// which is the exact failure mode this whole lane exists to avoid.
	/// A row's bytes are parsed only when its record isn't resident; a
	/// resident one is read through its own guard, so a walk and an
	/// editor never disagree about a record somebody is holding.
	///
	/// A row it can't read stops the walk and says so. Every caller that
	/// **deletes** on the strength of a walk — the cache sweep, the
	/// budget eviction — must refuse a partial one. The ones that only
	/// count may log and keep what they got; a short breakdown is a
	/// wrong number, a short sweep is a deleted file.
	pub(crate) fn for_each_record(&self, mut f: impl FnMut(&Media)) -> Result<(), String> {
		let Some(spine) = &self.spine else {
			self.media.for_each_resident(|media| f(&media.rlock()));
			return Ok(());
		};
		super::spine::scan_records(spine, |id, parse| {
			// A resident record is read through its own guard: the row is
			// what it was at the last commit, the record is what it is.
			match self.media.look(id) {
				cache::Slot::Hot(media) => f(&media.rlock()),
				_ => {
					let mut media = parse()?;
					hydrate(&mut media);
					f(&media);
				},
			}
			Ok(())
		})
	}

	/// [`DB::for_each_record`] for a caller that has nothing to undo — it
	/// logs a broken walk and answers what it saw. Never for a caller
	/// that removes something.
	pub(crate) fn for_each_record_lossy(&self, f: impl FnMut(&Media)) {
		if let Err(e) = self.for_each_record(f) {
			log::error!("Couldn't read every record ({e}) — this answer is short.");
		}
	}
	/// The records `user` holds that are on the counter
	/// ([`DB::on_the_counter`]), read whole. **No listing rides this any
	/// more** — a listing is a view's own answer ([`DB::resolve_view`], the
	/// socket's `views/{id}/paged`), and the home view holds the attic too
	/// — but the counter's own set is a fact, not a door, and the suites
	/// that want it read it here.
	pub fn get_all(&self, user: &str) -> Vec<LockedAtomic<Media>> {
		self
			.owned(user)
			.into_iter()
			.filter(|m| Self::on_the_counter(&m.rlock()))
			.collect()
	}
	/// The user's ledger, both wings. Quota accounting rides `size`, which
	/// stays curated-only (originals + conversions), as ever — the attic
	/// doesn't count against the gallery's quota. The gallery/stowed/
	/// conversions split covers everything they own; see [`MediaStats`].
	pub fn user_stats(&self, user: &str) -> MediaStats {
		self.owned(user).into_iter().collect()
	}

	/// Everything `user` owns, both wings — the timeline's population.
	/// Nothing lists through this either: the views resolve their own
	/// membership ([`DB::resolve_view`]).
	///
	/// Off the cursor index ([`DB::owner_ids`]), one [`DB::get`] each —
	/// `by_owner`'s weak refs are gone (docs/ram.md, K5). This is the one
	/// read path that is O(what one person owns) rather than O(a page),
	/// which is why the record cache's fill is batched: a person browsing
	/// after a boot faults their own corpus in under **one** read
	/// transaction, not one per record.
	pub fn owned(&self, user: &str) -> Vec<LockedAtomic<Media>> {
		let Some(ids) = self.owner_ids.get(user) else {
			return Vec::new();
		};
		self.get_many(ids.iter().copied())
	}

	/// The ids `owner` holds, ascending — the cursor index (`owner_ids`),
	/// read-only. `None` for someone who owns nothing, so a caller can tell
	/// "nobody by that name" from "an empty set".
	pub(crate) fn owner_ids(&self, owner: &str) -> Option<&BTreeSet<MediaId>> {
		self.owner_ids.get(owner)
	}

	/// [`DB::owner_ids`], resumed strictly past `after` — the snapshot
	/// doors' page (`super::facts_mine`). One range scan on the set, so a
	/// page costs its own size and nothing more, however much the person
	/// owns.
	pub(crate) fn owner_ids_after(
		&self,
		owner: &str,
		after: Option<MediaId>,
	) -> impl Iterator<Item = MediaId> + '_ {
		use std::ops::Bound::{Excluded, Unbounded};
		let low = after.map_or(Unbounded, Excluded);
		self
			.owner_ids(owner)
			.into_iter()
			.flat_map(move |ids| ids.range((low, Unbounded)))
			.copied()
	}

	/// Does `owner` hold `id`? The index's own question, with nothing said
	/// about whether the record is still here — [`DB::is_owner`] is the
	/// one that asks both, and the write paths already know the record is.
	pub(crate) fn owns(&self, owner: &str, id: MediaId) -> bool {
		self
			.owner_ids
			.get(owner)
			.is_some_and(|ids| ids.contains(&id))
	}

	/// One ownership onto the cursor index — [`DB::add`]/[`DB::add_owner`]
	/// and the op-log's replay, wherever an ownership is born.
	pub(crate) fn owner_ids_add(&mut self, owner: &str, id: MediaId) {
		self
			.owner_ids
			.entry(owner.to_owned())
			.or_default()
			.insert(id);
	}

	/// One ownership off it. The row goes with the owner's last id — an
	/// empty set would be a household name nobody holds anything under.
	pub(crate) fn owner_ids_del(&mut self, owner: &str, id: MediaId) {
		if let Some(ids) = self.owner_ids.get_mut(owner) {
			ids.remove(&id);
			if ids.is_empty() {
				self.owner_ids.remove(owner);
			}
		}
	}

	/// A record off *everybody's* index — what a record leaving `media`
	/// means, since the id itself is gone. Cheap: one pass over the
	/// household's names, never over their records.
	pub(crate) fn owner_ids_purge(&mut self, id: MediaId) {
		self.owner_ids.retain(|_, ids| {
			ids.remove(&id);
			!ids.is_empty()
		});
	}
	/// A record onto the box, under `owner` — the upload/ingest door's
	/// verb, and the one that decides what the mutation *is*.
	///
	/// **The mutation itself is [`DB::apply`]'s** (docs/ram.md, D3): this
	/// states the op and hands it over, so the seven derived indexes are
	/// maintained in one place rather than here and again in the replay.
	/// What stays here is what a replay must never do — mint a `created`
	/// stamp, decide the dedup join, write rows, journal.
	///
	/// **This is the swallowing spelling.** A commit the spine can't land
	/// is logged and counted ([`common::spine::Spine::commit_failures`])
	/// and memory stays ahead of disk, which is the right trade for a
	/// corpus builder nobody's request is waiting on: the tests' fixtures
	/// and any future in-process builder. Every door that acknowledges a
	/// record takes [`DB::add_with`], whose refusal a person reads (the
	/// hardening plan's R7).
	pub fn add(&mut self, media: Media, owner: String) -> LockedAtomic<Media> {
		self
			.add_inner(media, owner, Commit::Swallow, false)
			.expect("a swallowing add never refuses")
	}

	/// [`DB::add`] with the spine's refusal handed back instead of
	/// swallowed — the acknowledged spelling, for a record a door is
	/// about to tell a client is done (the hardening plan's R7). On `Err`
	/// memory is put back the way disk has it — the record, its hash row
	/// and its ownership arc all gone — so the person's next read doesn't
	/// show a record that only ever lived in RAM until the next reboot
	/// silently undid it.
	///
	/// `durable` is the lane's own flag, like [`DB::patch_with`]'s: the
	/// hand's upload ends its own request and fsyncs (`true`); a batch
	/// door recording thousands of parts rides the batch lane (`false`)
	/// and ends with [`DB::try_persist_barrier`], which is where its ack
	/// waits.
	pub(crate) fn add_with(
		&mut self,
		media: Media,
		owner: String,
		durable: bool,
	) -> Result<LockedAtomic<Media>, DbError> {
		self.add_inner(media, owner, Commit::Acked, durable)
	}

	/// The one body behind [`DB::add`] and [`DB::add_with`]: `commit`
	/// names what happens when the spine can't land the write (see
	/// [`Commit`]).
	fn add_inner(
		&mut self,
		mut media: Media,
		owner: String,
		commit: Commit,
		durable: bool,
	) -> Result<LockedAtomic<Media>, DbError> {
		let is_new = !self.media.contains(media.id);
		// The insert is the check (MEDIA-1): the doors look the hash up
		// under a read guard, then land and probe across awaits before they
		// get here, so two of them can carry the same bytes in. Under the
		// write lock, bytes already on record make the newcomer an owner of
		// that record — never a second record for one blob, whose delete
		// would take the survivor's file.
		if is_new
			&& let Some(b3) = media.meta.b3()
			&& let Some(existing) = self.get_by_hash(&b3)
		{
			let existing_id = existing.rlock().id;
			// An empty name fills from the newcomer, as the doors' fast
			// path does. Best effort on purpose: the fill is a field write
			// the upload stated, and a refusal here would refuse an upload
			// whose bytes and record are both fine — the retry re-states
			// the name, and the door's own fast path does too.
			if !media.name.is_empty() && existing.rlock().name.is_empty() {
				self
					.patch(existing_id, Some(media.name), None, None, &owner)
					.ok();
			}
			return self.own_inner(existing, owner, commit, durable);
		}
		if !is_new {
			let Some(held) = self.get(media.id) else {
				// The id is on the box and its row won't read — `get` has
				// already said so at `error!`. Handing back a second live
				// copy of a record that exists is the one thing that must
				// not happen here, so this one goes back unindexed and the
				// door's own error path takes it.
				return Ok(LockedAtomic::new(RwLock::new(media)));
			};
			return self.own_inner(held, owner, commit, durable);
		}

		media.created = get_secs();
		let id = media.id;
		let taken_ts = media.taken.map(|t| t.ts);
		let op = Op::MediaAdd {
			media: Box::new(media),
			owner: owner.clone(),
		};
		self.apply(&op);
		let _media = self.get(id).expect("apply just put it there");

		// The write-through: the record row, the owner row, the journal.
		// The batch lane — an ingest lands thousands of these per request
		// and the door ends with one barrier.
		if self.spine.is_some() {
			let mut rows = Rows::default();
			rows.records_put.push(_media.rlock().clone());
			rows.owners_put.push((owner.clone(), id));
			if let Some(ts) = taken_ts {
				rows.taken_put.push((owner.clone(), ts, id));
			}
			self.commit_added(rows, vec![op], &owner, commit, durable, Op::MediaDel { id })?;
		}

		Ok(_media)
	}

	/// The commit step [`DB::add_inner`] and [`DB::own_inner`] share:
	/// [`DB::spine_commit`]'s swallow, or the fallible twin with memory put
	/// back the way disk has it. `undo` is the op that takes the in-memory
	/// mutation off again — [`Op::MediaDel`] for a birth,
	/// [`Op::OwnerDel`] for a join.
	fn commit_added(
		&mut self,
		rows: Rows,
		ops: Vec<Op>,
		actor: &str,
		commit: Commit,
		durable: bool,
		undo: Op,
	) -> Result<(), DbError> {
		match commit {
			Commit::Swallow => {
				self.spine_commit(rows, ops, actor, durable);
				Ok(())
			},
			Commit::Acked => match self.commit_acked_with(rows, ops, actor, durable) {
				Ok(_) => Ok(()),
				Err(e) => {
					self.apply(&undo);
					Err(e)
				},
			},
		}
	}
	/// The hand's verb (`docs/kurji.md`: "the record was put there by a
	/// hand"): sets [`Media::counted`], one of the two facts
	/// [`DB::on_the_counter`] checks. Zero bytes move either way, and
	/// nothing here schedules a build anymore — warmth follows demand
	/// ([`crate::socket::prewarm_page`]), not this flag. `shared` is a fact
	/// of its own and never moves with it.
	///
	/// **Nothing else moves, and deliberately no fence.** A view's
	/// question reads the record's own `counted` — the `added` starter is
	/// `Arrival(Drop) | Counted(true)` — so the flip
	/// is visible to every view-based renderer through the question itself.
	/// Writing an entry into that starter's `fence.in_` used to stand in
	/// for this, and it was a second, silent membership claim: a record
	/// whose owner's question didn't answer for it kept showing up. The
	/// fence is the person's hand-corrections to a question; the counter
	/// flag is the record's, and it is the flag a view reads.
	///
	/// `actor` is the person whose hand flips it: `CounterSet` is a field
	/// write like a rename, and a field write is authored by the person it
	/// belongs to (see [`super::fold`] — one counter stream per record is
	/// what makes the fold's `write.order > exist` comparison the person's
	/// own order).
	pub fn put_on_the_counter(
		&mut self,
		id: MediaId,
		counted: bool,
		actor: &str,
	) -> Result<(), DbError> {
		let media = self.get(id).ok_or(DbError::NotFound)?;
		if media.rlock().counted == counted {
			return Ok(());
		}
		let op = Op::CounterSet { id, counted };
		self.apply(&op);
		if self.spine.is_some() {
			let mut rows = Rows::default();
			rows.records_put.push(media.rlock().clone());
			self.spine_commit(rows, vec![op], actor, true);
		}
		Ok(())
	}

	/// The owner-editable fields — moved here from the door (M0b) so the
	/// change, its row and its journal entry are one motion. `name` arrives
	/// already sanitized.
	///
	/// `shared` is a custody fact of its own (`docs/kurji.md`), but it is
	/// **only reachable on a record that is on the counter**. The tier that
	/// used to draw that wall is gone; the wall is not, because it was never
	/// really about the tier. `docs/anchor.md` calls the attic "invisible,
	/// unpublishable" for a safety reason that outlives the caste: a machine
	/// crawl lands a whole home directory, and nothing a crawler swept in
	/// should ever be one PATCH away from a logged-out read. Worth lives in
	/// what a person made visible, so publishing follows the same hand — put
	/// it on the counter (a view's drop-in), then share it.
	///
	/// `taken` is the date ladder's hand-set rung (`super::taken`):
	/// `Some(Some(date))` sets a told date, `Some(None)` clears it and
	/// puts the record back on the ladder (capture metadata, the name,
	/// else undated). A rename alone re-runs the name rung on a record
	/// that is undated or name-dated — never over an EXIF or told date.
	///
	/// `actor` is the person whose patch it is — the uploader, the namer,
	/// the hand that set the date — and is the fact's author. A field write
	/// belongs to the person it is about (see [`super::fold`]): authored
	/// under them, the patch and the record's birth share one counter
	/// stream, and the fold's per-field race means what it says.
	pub fn patch(
		&mut self,
		id: MediaId,
		name: Option<String>,
		shared: Option<bool>,
		taken: Option<Option<Taken>>,
		actor: &str,
	) -> Result<Media, DbError> {
		self.patch_with(id, name, shared, taken, true, actor)
	}

	/// [`DB::patch`] with the durability named — the batch lane's spelling,
	/// like [`DB::set_taken_with`] and [`DB::persist_media`].
	///
	/// A person renaming one file is a rare, precious commit and fsyncs. A
	/// door naming ten thousand records in one call must not: that is ten
	/// thousand fsyncs under the write lock, with every reader parked behind
	/// them. Such a door passes `false` and ends with one barrier of its
	/// own, exactly as the claims door does.
	pub(crate) fn patch_with(
		&mut self,
		id: MediaId,
		name: Option<String>,
		shared: Option<bool>,
		taken: Option<Option<Taken>>,
		durable: bool,
		actor: &str,
	) -> Result<Media, DbError> {
		let media = self.get(id).ok_or(DbError::NotFound)?;
		// **The whole outcome is decided before anything moves** (docs/
		// ram.md, D3). The mutation itself is [`DB::apply`]'s, so the
		// record and its date index are maintained in one place rather
		// than here and again in the replay — and a refusal now leaves
		// the record exactly as it was. It didn't: the rename went in
		// before the `shared` check ran, so refusing a share on an attic
		// record left the new name in memory, on no row and in no
		// journal, until a reboot quietly undid it.
		let (op, undo, old_taken, new_taken) = {
			let m = media.rlock();
			if shared == Some(true) && !DB::on_the_counter(&m) {
				// A refusal, not a fault: `Custom` is the one variant that
				// answers 500 (`common::utils`), and a person asking to share
				// something is owed the sentence, not a server error.
				return Err(DbError::Refused(
					"That one's in the attic — nobody put it out. Add it to a \
					 view first, then you can share it."
						.into(),
				));
			}
			let renamed = name.as_ref().is_some_and(|v| *v != m.name);
			// The date ladder falls back off the name the patch *lands*,
			// which is the new one when there is one
			let landed = name.clone().unwrap_or_else(|| m.name.clone());
			let old = m.taken;
			let new = match taken {
				Some(set) => set.or_else(|| taken::derive(&m.meta, &landed)),
				None
					if renamed && !old.is_some_and(|t| t.confidence != taken::Confidence::Name) =>
				{
					taken::derive(&m.meta, &landed)
				},
				None => old,
			};
			// What disk still says, as an op — the rollback for a write
			// that doesn't stick (the hardening plan's R7). Only the three
			// fields a patch can move, so a version count bumped meanwhile
			// isn't clobbered on the way back.
			let undo = Op::MediaPatch {
				id,
				name: Some(m.name.clone()),
				shared: Some(m.shared),
				taken: Some(old),
				pool: None,
			};
			let op = Op::MediaPatch {
				id,
				name: name.clone(),
				shared,
				// The outcome, when the date moved — what the journal
				// carries, so a replay lands the same date without
				// re-deriving
				taken: (new != old).then_some(new),
				pool: None,
			};
			(op, undo, old, new)
		};
		let moved = new_taken != old_taken;
		if name.is_none() && shared.is_none() && !moved {
			return Ok(media.rlock().clone());
		}
		self.apply(&op);
		let snapshot = media.rlock().clone();

		let mut rows = Rows::default();
		rows.records_put.push(snapshot.clone());
		let owners = if moved { self.owners_of(id) } else { vec![] };
		for owner in &owners {
			if let Some(t) = old_taken {
				rows.taken_del.push((owner.clone(), t.ts, id));
			}
			if let Some(t) = new_taken {
				rows.taken_put.push((owner.clone(), t.ts, id));
			}
		}
		// The durable spelling is the one a door acknowledges to a
		// person, so it has to stick or say so (the hardening plan's
		// R7); the batch spelling belongs to a bulk caller that ends
		// with its own barrier, and its failure is that barrier's to
		// report.
		//
		// On a refusal memory goes back to what disk still says — the
		// record and its date index both — so the person's next read
		// shows the old name rather than a rename that only ever
		// existed in RAM until the next reboot silently undid it.
		if durable {
			if let Err(e) = self.commit_acked(rows, vec![op], actor) {
				self.apply(&undo);
				return Err(e);
			}
		} else {
			self.spine_commit(rows, vec![op], actor, false);
		}
		Ok(snapshot)
	}

	/// Adds `owner` as an additional owner of an existing media
	/// (used when an upload dedups to already-stored content).
	pub fn add_owner(&mut self, id: MediaId, owner: String) -> Option<LockedAtomic<Media>> {
		let media = self.get(id)?;
		Some(self.own(media, owner))
	}

	/// [`DB::add_owner`] with the spine's refusal handed back — the join
	/// half of [`DB::add_with`], for a door's dedup join. `Ok(None)` is a
	/// record `add_owner` wouldn't have found either; `Err` is a join disk
	/// never heard of, and memory goes back the way disk has it (nobody is
	/// an owner memory alone says they are).
	pub(crate) fn add_owner_with(
		&mut self,
		id: MediaId,
		owner: String,
		durable: bool,
	) -> Result<Option<LockedAtomic<Media>>, DbError> {
		match self.get(id) {
			Some(media) => Ok(Some(self.own_inner(
				media,
				owner,
				Commit::Acked,
				durable,
			)?)),
			None => Ok(None),
		}
	}

	/// [`DB::add_owner`] with the record already in hand — the half that
	/// never looks anything up. [`DB::add`]'s dedup join found the record by
	/// hash and calls straight through, so there is no second lookup to
	/// miss and nothing to assert about (the hardening plan's R1).
	///
	/// The swallowing spelling, like [`DB::add`]; a door that acknowledges
	/// the join takes [`DB::add_owner_with`].
	fn own(&mut self, media: LockedAtomic<Media>, owner: String) -> LockedAtomic<Media> {
		self
			.own_inner(media, owner, Commit::Swallow, false)
			.expect("a swallowing own never refuses")
	}

	/// The one body behind [`DB::own`] and [`DB::add_owner_with`].
	fn own_inner(
		&mut self,
		media: LockedAtomic<Media>,
		owner: String,
		commit: Commit,
		durable: bool,
	) -> Result<LockedAtomic<Media>, DbError> {
		let id = media.rlock().id;
		if self.owns(&owner, id) {
			return Ok(media);
		}
		let taken_ts = media.rlock().taken.map(|t| t.ts);
		let op = Op::OwnerAdd {
			id,
			owner: owner.clone(),
		};
		self.apply(&op);
		let mut rows = Rows::default();
		rows.owners_put.push((owner.clone(), id));
		if let Some(ts) = taken_ts {
			rows.taken_put.push((owner.clone(), ts, id));
		}
		self.commit_added(rows, vec![op], &owner, commit, durable, Op::OwnerDel {
			id,
			owner: owner.clone(),
		})?;
		Ok(media)
	}
	/// Finds media by its full content hash, for upload deduplication.
	/// Exact by construction since M0b — the key is the whole blake3, so a
	/// hit needs no post-check against the record.
	pub fn get_by_hash(&self, hash: &super::meta::BlobHash) -> Option<LockedAtomic<Media>> {
		self.by_hash.get(hash).and_then(|t| self.get(t.id))
	}
	/// Puts `id` on the index for its bytes. Every path that births a
	/// record with a `b3` comes through here — `add`, the journal's replay,
	/// the legacy migration — so the tenant count is whole.
	pub(crate) fn index_hash(&mut self, b3: super::meta::BlobHash, id: MediaId) {
		index_tenant(&mut self.by_hash, b3, id);
	}
	/// Takes `id` off the index for its bytes. The row goes only with the
	/// last tenant; otherwise a sibling steps up as the row's record, so a
	/// hash never stops answering while a record still holds its bytes.
	/// `id` is already out of `media` when this runs.
	pub(crate) fn unindex_hash(&mut self, b3: &super::meta::BlobHash, id: MediaId) {
		match self.by_hash.get_mut(b3) {
			None => return,
			Some(t) if t.others == 0 => {
				self.by_hash.remove(b3);
				return;
			},
			Some(t) => {
				t.others -= 1;
				if t.id != id {
					return;
				}
			},
		}
		// The row's record left: a sibling answers from now on. The scan is
		// for history's twins only — dedup never makes any. A walk that
		// broke mid-way is not proof there is no sibling, so it leaves the
		// row pointing where it did and says so; the next boot rebuilds
		// this index from the rows anyway.
		// `contains` and not just the row: a batch that orphans several
		// records at once (`set_claims`) takes them out of the cache one
		// at a time and writes all their `records_del` in one commit at
		// the end, so the rows of the ones already gone are still there.
		// A twin about to be deleted is not a survivor.
		let mut survivor = None;
		if let Err(e) = self.for_each_record(|m| {
			if survivor.is_none()
				&& m.id != id
				&& m.meta.b3() == Some(*b3)
				&& self.media.contains(m.id)
			{
				survivor = Some(m.id);
			}
		}) {
			log::error!(
				"Couldn't look for the other holders of {} ({e}) — leaving its row.",
				b3.hex()
			);
			return;
		}
		match survivor {
			Some(next) => {
				if let Some(t) = self.by_hash.get_mut(b3) {
					t.id = next;
				}
			},
			// The count drifted from the records; the records are the truth
			None => {
				self.by_hash.remove(b3);
			},
		}
	}
	/// The record holding these exact bytes, if any — the attic listing's
	/// bridge from a tree entry to its media record.
	pub fn id_by_hash(&self, hash: &super::meta::BlobHash) -> Option<MediaId> {
		self.by_hash.get(hash).map(|t| t.id)
	}
	/// Every blob the index holds, plus — for a record whose own `b3`
	/// never landed — its original, found in the fanout by the legacy short
	/// hash that record still carries ([`blobs::find_by_quint`]). What a
	/// pass that asks the store about them walks ([`super::blobs::verify`],
	/// at boot).
	///
	/// The fallback is why a `b3`-less record is never invisible to this
	/// direction: its original sits in the store under a full name the
	/// record never learned, and the short hash is enough to find it. A box
	/// where every record carries its `b3` (every box that took the fanout
	/// cut) pays nothing — the walk runs only when [`DB::unaddressed`] is
	/// non-zero.
	pub fn hashes(&self) -> impl Iterator<Item = super::meta::BlobHash> {
		let mut found = Vec::new();
		if self.unaddressed() > 0
			&& let Err(e) = self.for_each_record(|m| {
				if m.meta.b3().is_none()
					&& let Some(b3) = blobs::find_by_quint(m.meta.hash())
				{
					found.push(b3);
				}
			}) {
			log::error!(
				"Couldn't read every record ({e}) — some `b3`-less originals \
				 won't be checked this pass."
			);
		}
		self.by_hash.keys().copied().chain(found)
	}
	/// Unlinks a blob the index no longer holds, or one every holder can
	/// re-materialize from the pool — the delete's last step, after
	/// [`DB::del`] took the last tenant off. The check and the unlink are
	/// one critical section: call it under the guard (a read guard is
	/// enough — [`DB::add`] and [`DB::add_owner`] need the write lock, so no
	/// record for these bytes can be born, or joined, between the look and
	/// the unlink). MEDIA-1b's ledger: the door used to look under one guard
	/// and unlink after an await, and a record born in that gap pointed at
	/// nothing; now that record's door settles its temp under the same guard
	/// ([`blobs::settle`]), so the two orders are the only two. Answers
	/// whether the file went.
	///
	/// **S3 made the second lane:** bytes a live record still names are no
	/// longer automatically the store's to keep. When the index holds them
	/// but [`DB::evictable`] says the pool can restore every holder's
	/// manifest whole, the fanout copy is a cache entry and this takes it —
	/// a read re-materializes it ([`blobs::materialize`]), and
	/// [`blobs::verify`] won't call the absence a loss. A pool-less box is
	/// exactly what it always was.
	///
	/// **Cost, and it is per call:** one pass over every record for this one
	/// hash, and asking restorability rather than a stat opens and parses
	/// each holder's manifest and stats the chunks it names. A delete of a
	/// shared blob is therefore O(records × chunks); [`blobs::verify`]'s
	/// boot pass still pays the walk once for the whole missing set.
	pub fn release_blob(
		&self,
		b3: &super::meta::BlobHash,
		pool: Option<&Pool>,
	) -> Result<bool, DbError> {
		if self.by_hash.contains_key(b3)
			&& !self.evictable(std::slice::from_ref(b3), pool).contains(b3)
		{
			return Ok(false);
		}
		match std::fs::remove_file(blobs::path(b3)) {
			Ok(()) => Ok(true),
			// Already gone is the outcome asked for, not a fault: S3's
			// eviction and the boot verify both leave the store without a
			// copy a record still names ([`blobs::verify`]), and
			// `docs/family_services.md` calls that state "a cache miss,
			// not a loss".
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
			Err(e) => Err(DbError::from(format!("Couldn't release the blob: {e}"))),
		}
	}

	/// May the store's copies of `b3s` go? Answers the subset whose bytes
	/// **every** record names a sealed manifest this box's pool can restore
	/// **whole** ([`Pool::can_restore`]: the manifest opens and every chunk
	/// it names is in the store): each of them can re-materialize it
	/// ([`blobs::materialize`]), so the fanout's copy is a cache entry —
	/// evictable — and its absence is not a loss ([`blobs::verify`]). A
	/// hash no record names is never in the answer: nothing here is the
	/// store's to judge.
	///
	/// One walk over the records, whichever way the batch is asked, so the
	/// boot verify after a wipe pays for one pass and not one per hash; one
	/// holder's answer is not a stat but the manifest's open, parse and
	/// chunk stats ([`Pool::can_restore`]). Every holder, not the index's
	/// one row: history's twins each carry their own address, and a twin
	/// that can't answer makes this copy its durable home. A pool-less box
	/// never evicts, and a walk that can't read every record answers `none`
	/// — the same rule [`blobs::verify`] walks under — so a partial read
	/// never authorizes a deletion.
	pub fn evictable(
		&self,
		b3s: &[super::meta::BlobHash],
		pool: Option<&Pool>,
	) -> HashSet<super::meta::BlobHash> {
		let Some(pool) = pool else {
			return Default::default();
		};
		let candidates: HashSet<super::meta::BlobHash> = b3s.iter().copied().collect();
		if candidates.is_empty() {
			return candidates;
		}
		let mut seen: HashSet<super::meta::BlobHash> = Default::default();
		let mut condemned: HashSet<super::meta::BlobHash> = Default::default();
		if let Err(e) = self.for_each_record(|media| {
			let Some(b3) = media.meta.b3().filter(|b3| candidates.contains(b3)) else {
				return;
			};
			seen.insert(b3);
			let address = media.meta.pool();
			if !address.is_some_and(|a| pool.can_restore(blobs::POOL_DATASET, &a)) {
				condemned.insert(b3);
			}
		}) {
			log::error!(
				"Couldn't look for the holders of the candidate blobs ({e}) — the store's \
				 copies stay."
			);
			return Default::default();
		}
		seen.difference(&condemned).copied().collect()
	}
	/// Takes a record's pending conversions off the queue — with an answer
	/// for anyone waiting on one (MEDIA-5): the door turns it into a 410,
	/// where a dropped sender was a "Receiver error" 500. A build already
	/// running finishes into nothing; the task loop removes what it made.
	pub(crate) fn purge_tasks(&mut self, id: MediaId) {
		let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.task_queue)
			.into_iter()
			.partition(|task| task._ref.id == id);
		self.task_queue = kept.into();
		for task in gone {
			self.queued.remove(&task._ref);
			for callback in task.callbacks {
				callback.send(Err(DbError::NotFound)).ok();
			}
		}
	}

	// ── the date ladder's index (super::taken) ───────────────────────

	/// One owner's dated records, newest capture first; `before` is an
	/// exclusive bound on the `(ts, id)` pair — the timeline's cursor. A
	/// missing id is the **start of that second**: every id above it at
	/// that `ts` is excluded, which is what a bare-timestamp cursor has
	/// always meant.
	pub fn dated_desc<'a>(
		&'a self,
		user: &str,
		before: Option<(i64, Option<MediaId>)>,
	) -> impl Iterator<Item = LockedAtomic<Media>> + 'a {
		use std::ops::Bound::{Excluded, Unbounded};
		let upper = match before {
			Some((ts, id)) => Excluded((ts, id.unwrap_or(MediaId::from(u64::MIN)))),
			None => Unbounded,
		};
		self.by_taken.get(user).into_iter().flat_map(move |set| {
			set
				.range((Unbounded, upper))
				.rev()
				.filter_map(|(_, id)| self.get(*id))
		})
	}

	pub(crate) fn taken_index_add(&mut self, owner: &str, id: MediaId, ts: i64) {
		self
			.by_taken
			.entry(owner.into())
			.or_default()
			.insert((ts, id));
	}
	pub(crate) fn taken_index_del(&mut self, owner: &str, id: MediaId, ts: i64) {
		if let Some(set) = self.by_taken.get_mut(owner) {
			set.remove(&(ts, id));
			if set.is_empty() {
				self.by_taken.remove(owner);
			}
		}
	}

	/// Every owner of every record, one pass — the backfill's batch helper
	/// (a per-record scan would be quadratic).
	///
	/// The ownership index turned inside out ([`DB::owner_ids`]): this
	/// used to upgrade a weak ref and take a record's read lock for every
	/// (owner, record) pair on the box, to learn ids the index already
	/// had. The locks were the cheap half of
	/// the argument — the real one is that a scan which can disagree with
	/// an index is a race waiting for a reader. An id whose record is gone
	/// stays out, so the answer means exactly what it always did.
	pub(crate) fn owners_map(&self) -> HashMap<MediaId, Vec<String>> {
		let mut map: HashMap<MediaId, Vec<String>> = Default::default();
		for (owner, ids) in &self.owner_ids {
			for id in ids.iter().filter(|id| self.media.contains(**id)) {
				map.entry(*id).or_default().push(owner.clone());
			}
		}
		map
	}

	/// Everyone who owns `id` — [`DB::owners_map`]'s single-record spelling.
	/// One `log n` lookup per household name, off the cursor index, rather
	/// than a scan of everything each of them owns.
	pub(crate) fn owners_of(&self, id: MediaId) -> Vec<String> {
		if self.get(id).is_none() {
			return vec![];
		}
		self
			.owner_ids
			.iter()
			.filter(|(_, ids)| ids.contains(&id))
			.map(|(owner, _)| owner.clone())
			.collect()
	}

	/// Every household name that owns at least one record — the best
	/// available answer to "who could already see `tree/`", since that
	/// room is one shared space, not partitioned per user
	/// (`docs/lanli.md`, media ask #7). An anonymous share-link viewer
	/// never appears here.
	pub(crate) fn known_users(&self) -> std::collections::HashSet<String> {
		self.owner_ids.keys().cloned().collect()
	}

	/// Sets a record's capture date: the record, the per-owner index and
	/// the spine's rows move together. A date is derived from the bytes or
	/// the name, so it rides the batch lane with no journal entry (like
	/// probes — see `super::oplog`).
	pub fn set_taken(&mut self, id: MediaId, taken: Option<Taken>) {
		let owners = self.owners_of(id);
		self.set_taken_with(id, taken, &owners);
	}

	/// [`DB::set_taken`] with the owners already known — the backfill's lane.
	pub(crate) fn set_taken_with(
		&mut self,
		id: MediaId,
		taken: Option<Taken>,
		owners: &[String],
	) {
		let Some(media) = self.get(id) else { return };
		let old = media.rlock().taken;
		if old == taken {
			return;
		}
		media.wlock().taken = taken;
		for owner in owners {
			if let Some(t) = old {
				self.taken_index_del(owner, id, t.ts);
			}
			if let Some(t) = taken {
				self.taken_index_add(owner, id, t.ts);
			}
		}
		if self.spine.is_some() {
			let mut rows = Rows::default();
			rows.records_put.push(media.rlock().clone());
			for owner in owners {
				if let Some(t) = old {
					rows.taken_del.push((owner.clone(), t.ts, id));
				}
				if let Some(t) = taken {
					rows.taken_put.push((owner.clone(), t.ts, id));
				}
			}
			self.spine_commit(rows, vec![], "", false);
		}
	}
	/// Checks that media `id` exists and belongs to `user`. One `log n`
	/// lookup on the cursor index (`owner_ids`) — this is asked once per
	/// attic request and once per record on a snapshot page, and it used to
	/// be a `ptr_eq` scan of everything the person owns.
	pub fn is_owner(&self, id: MediaId, user: &str) -> bool {
		self.media.contains(id) && self.owns(user, id)
	}
	/// The version keys this media's defaults resolve to.
	///
	/// These are what every viewer lands on, so they're exempt from eviction:
	/// evicting one just means rebuilding it on the next page load, forever.
	/// Resolved through the planner rather than compared as raw strings, because
	/// a stored default (`c_v=h264&…`) and the key it actually builds (fully
	/// specified) aren't the same string.
	fn protected_keys(&self, media: &Media) -> HashSet<VersionString> { policy_keys(media) }

	/// Does this media's own policy (defaults + pre-warm) want this version?
	///
	/// Used to exempt policy-driven keys from the transform gate: the video
	/// poster is `ss=1`, i.e. a transform, but it's *our* request, not the
	/// caller's — an anonymous viewer arriving before the pre-warm finished
	/// should wait for it, not get a 403.
	pub fn wants(&self, id: MediaId, key: &VersionString) -> bool {
		self
			.get(id)
			.map(|media| {
				let media = media.rlock();
				self.protected_keys(&media).contains(key)
			})
			.unwrap_or(false)
	}

	/// Records a finished conversion, evicting the least useful artifact when the
	/// per-media cap is hit, then checking the cache dir's own byte budget
	/// ([`DB::evict_cache_to_budget`]) — the scheduling job's other half
	/// (`docs/kurji.md`: "the cache dir evicts by LRU").
	///
	/// The cap is a backstop for the one request space that *can't* be quantized:
	/// transforms. Least useful means lowest hit `count`, tie broken by largest
	/// file (frees the most disk); never a default and never the entry we just
	/// inserted. Returns every evicted artifact's cache file, for the caller to
	/// delete off the runtime.
	pub fn record_version(
		&self,
		id: MediaId,
		key: VersionString,
		info: VersionInfo,
	) -> Vec<PathBuf> {
		let Some(media) = self.get(id) else {
			return vec![];
		};
		let evicted = {
			let mut media = media.wlock();
			let freed = media
				.versions
				.insert(key.clone(), info)
				.map(|old| old.meta.size)
				.unwrap_or(0);
			// Protection decided once, here, off the static policy tables —
			// never again by re-planning the whole corpus at eviction time
			// (the hardening plan's P1)
			let policy = self.protected_keys(&media).contains(&key);
			let added = match media.versions.get_mut(&key) {
				Some(row) => {
					row.policy = policy;
					row.meta.size
				},
				None => 0,
			};
			self.conversion_add(added, freed);
			if media.versions.len() <= VERSIONS_CAP {
				None
			} else {
				media
					.versions
					.iter()
					.filter(|(k, v)| **k != key && !v.policy)
					.min_by_key(|(_, info)| (info.count, std::cmp::Reverse(info.meta.size)))
					.map(|(k, _)| k.clone())
					.map(|victim| {
						info!("Evicting version {victim} of {id}, {} kept.", VERSIONS_CAP);
						let gone = media.versions.remove(&victim);
						self.conversion_add(0, gone.map(|v| v.meta.size).unwrap_or(0));
						VersionReference::from((id, victim)).path_out()
					})
			}
		};
		// A finished conversion is real work, but it no longer buys its own
		// fsync: completions arrive in batches and the conversion service
		// ends each drained batch with one barrier (the hardening plan's
		// P4). Derived, so no journal entry (see `super::oplog`).
		self.persist_media(&media, false);
		let mut evicted: Vec<PathBuf> = evicted.into_iter().collect();
		evicted.extend(self.evict_cache_to_budget());
		evicted
	}

	/// Lands a **derived artifact** as a version of `id`: the file is
	/// already written at [`VersionReference::path_out`], and this records
	/// the row that makes the cache count it, keep it across a boot, and
	/// remove it with the record.
	///
	/// `size` is the artifact's own byte length (what the budget evicts
	/// against) and `_type` the mime it holds. The row is evictable — a
	/// derived artifact costs a derivation, never a person's view — so the
	/// per-media cap and the cache budget can take it, exactly as they take
	/// a thumbnail. Answers the paths evicted to make room, for the caller
	/// to unlink.
	pub fn record_derived(
		&self,
		id: MediaId,
		key: VersionString,
		size: u64,
		_type: &str,
	) -> Vec<PathBuf> {
		self.record_version(id, key, VersionInfo::derived(size, _type))
	}

	/// **A span of a whole-recording listen landed.** The artifact at
	/// [`VersionReference::path_out`] is written whole by the caller; this
	/// records how many spans of the recording it now holds, and whether the
	/// walk reached the end. This number *is* the progress marker: a failure
	/// at span 40 of 60 resumes here instead of starting over.
	pub(crate) fn record_hear_span(
		&self,
		id: MediaId,
		key: VersionString,
		size: u64,
		spans: u32,
		complete: bool,
	) -> Vec<PathBuf> {
		self.record_version(
			id,
			key,
			VersionInfo::hear_spans(size, "text/vtt", spans, complete),
		)
	}

	/// **A person asked for the whole recording.** The durable mark is the
	/// version row itself — `spans = 0`, not complete — created here if it
	/// isn't there. Idempotent: an ask against a row already standing leaves
	/// its progress alone. Answers whether the listen was already whole, so
	/// the door can say "it is" rather than queue again.
	pub(crate) fn request_full_listen(&self, id: MediaId, key: &VersionString) -> bool {
		let Some(media) = self.get(id) else {
			return false;
		};
		if let Some(row) = media.rlock().versions.get(key) {
			return row.complete;
		}
		self.record_version(
			id,
			key.clone(),
			VersionInfo::hear_spans(0, "text/vtt", 0, false),
		);
		false
	}

	/// **The recordings a whole listen is owed for**: rows under `key` that
	/// are not yet complete, each with the content hash the door fetches by,
	/// the duration the probe measured, and the spans already landed. Walked
	/// in record order — the queue's weighting is the pass's, not this
	/// walk's.
	pub(crate) fn full_hear_requests(&self, key: &VersionString) -> Vec<FullListen> {
		let mut out = Vec::new();
		let _ = self.for_each_record(|media| {
			let Some(row) = media.versions.get(key) else {
				return;
			};
			if row.complete {
				return;
			}
			let Some(hash) = media.meta.b3() else { return };
			out.push(FullListen {
				id: media.id,
				hash,
				duration: media.meta.probe.as_ref().and_then(|p| p.duration),
				done: row.spans.unwrap_or(0),
			});
		});
		out
	}

	/// **A waveform's numbers are owed for this recording**, and the durable
	/// mark is the version row itself: the artifact is not written yet, so the
	/// row carries no bytes ([`DB::record_derived`] with `size = 0`). The same
	/// road a person's whole-listen ask takes
	/// ([`DB::request_full_listen`]); the pass draws every row that still has
	/// none ([`DB::peaks_owed`]).
	///
	/// **Idempotent**: a row already standing over a **fresh** artifact is left
	/// alone, and so is a row already owed — a client polling every few seconds
	/// must not buy a derivation round a second. A row standing over a *stale*
	/// artifact (a length that disagrees with the record's own duration, or a
	/// file gone from under it: [`peaks_fresh`]) is as owed as one that never
	/// landed, and is re-queued **once**: it is put back to zero bytes here, so
	/// the row *is* the queue again and the pass redraws it. Answers whether
	/// *this* ask queued (or re-queued) it, which is when a door owes the loop a
	/// nudge.
	pub(crate) fn request_peaks(&self, id: MediaId, key: &VersionString) -> bool {
		let Some(media) = self.get(id) else {
			return false;
		};
		let secs = media
			.rlock()
			.meta
			.probe
			.as_ref()
			.and_then(|p| p.duration);
		let Some(row) = self.version_meta(id, key) else {
			self.record_derived(id, key.clone(), 0, "application/json");
			return true;
		};
		// No bytes on record: already owed, and the pass finds it on its own
		// cadence ([`DB::peaks_owed`]) — a poll is not a nudge.
		if row.size == 0 || peaks_fresh(id, key, secs) {
			return false;
		}
		self.record_derived(id, key.clone(), 0, "application/json");
		true
	}

	/// **The recordings a waveform is owed for**: a row under `key` whose
	/// artifact has no bytes yet — or whose file went missing under a row that
	/// claims some — **or whose file is not the length this record's own
	/// duration asks for** (an older formula's artifact, or a record whose
	/// length changed since it was drawn: [`peaks_fresh`]), with the record's
	/// own bytes and the probed duration.
	///
	/// Walked the whole-listen queue's own way ([`DB::for_each_record`]), so
	/// the cost is the corpus' row count and one stat apiece; only the owed
	/// ones are ever decoded.
	pub(crate) fn peaks_owed(&self, key: &VersionString) -> Vec<PeaksOwed> {
		let mut out = Vec::new();
		let _ = self.for_each_record(|media| {
			let Some(row) = media.versions.get(key) else {
				return;
			};
			let secs = media.meta.probe.as_ref().and_then(|p| p.duration);
			if row.meta.size > 0 && peaks_fresh(media.id, key, secs) {
				return;
			}
			out.push(PeaksOwed {
				id: media.id,
				path: media.original_path(),
				secs,
			});
		});
		out
	}

	/// One version's own metadata — the mime a serving door answers with,
	/// and what the planner's resolve would hand back. `None` for a key the
	/// record doesn't carry.
	pub(crate) fn version_meta(
		&self,
		id: MediaId,
		key: &VersionString,
	) -> Option<super::meta::FileMeta> {
		let media = self.get(id)?;
		let media = media.rlock();
		media.versions.get(key).map(|row| row.meta.clone())
	}

	/// The row's own **span-wise progress** ([`VersionInfo::complete`]) — the
	/// one thing [`Self::version_meta`] can't say, and the thing a serving
	/// door needs before it hands a long listen over as the whole recording:
	/// `request_full_listen` writes the row the moment a person asks, so the
	/// row is not the words. `None` for a key the record doesn't carry.
	pub(crate) fn version_complete(
		&self,
		id: MediaId,
		key: &VersionString,
	) -> Option<bool> {
		let media = self.get(id)?;
		let media = media.rlock();
		media.versions.get(key).map(|row| row.complete)
	}

	/// The running conversion-byte total, moved by `added - freed`.
	/// Saturating both ways: a drifted total must never wrap into
	/// "eighteen exabytes over budget" and start evicting the world.
	pub(super) fn conversion_add(&self, added: u64, freed: u64) {
		use std::sync::atomic::Ordering;
		if added >= freed {
			self
				.conversion_bytes
				.fetch_add(added - freed, Ordering::Relaxed);
		} else {
			let d = freed - added;
			// `try_update` rather than `fetch_sub`: the total is derived and
			// can drift below what a caller thinks it removed
			self
				.conversion_bytes
				.try_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
					Some(v.saturating_sub(d))
				})
				.ok();
		}
	}

	/// Every version row's bytes, summed — what the cache budget is
	/// measured against, kept as a running total instead of re-counted
	/// (the hardening plan's P1).
	pub(crate) fn conversion_bytes(&self) -> u64 {
		self
			.conversion_bytes
			.load(std::sync::atomic::Ordering::Relaxed)
	}

	/// The same number, counted the slow way — the invariant's check.
	/// Tests only: it walks every record.
	#[cfg(test)]
	pub(crate) fn conversion_bytes_recount(&self) -> u64 {
		let mut total = 0;
		self
			.for_each_record(|m| total += m.versions.values().map(|v| v.meta.size).sum::<u64>())
			.expect("the records read back");
		total
	}

	/// The cache dir's byte budget, enforced (`docs/kurji.md`'s seam 1:
	/// "the cache dir evicts by LRU"). A budget of `0` — [`kurji::cache_max_bytes`]'s
	/// resting value — disables this pass entirely: the per-record
	/// [`plan::VERSIONS_CAP`] and the orphan sweep are the only backstops,
	/// same as before this knob existed.
	///
	/// Least-recently-hit first, across every record — not per media, the
	/// per-media cap already does that — tie broken toward the bigger file
	/// (frees the most disk fastest). Never a record's own protected keys
	/// ([`DB::protected_keys`]): evicting a default just means rebuilding
	/// it on the very next view of that media, forever.
	/// Debounced, and only when the running total says we're actually over
	/// (the hardening plan's P1). This is called from inside the
	/// conversion loop, once per completion; the pass it guards used to be
	/// O(corpus × planner) with a durable fsync per evicted row, so a busy
	/// import paid seconds of CPU per finished thumbnail. Now a completion
	/// that isn't over budget costs two atomic loads, and a box that *is*
	/// over runs the scan at most once every [`EVICT_DEBOUNCE_SECS`].
	fn evict_cache_to_budget(&self) -> Vec<PathBuf> {
		self.evict_debounced(kurji::cache_max_bytes())
	}

	/// [`DB::evict_cache_to_budget`]'s pass, taking the budget as a
	/// parameter rather than asking the knob — same reason
	/// [`DB::evict_over_budget`] does: the debounce and the
	/// short-circuits are testable without a setting no test can vary
	/// mid-process.
	fn evict_debounced(&self, budget: u64) -> Vec<PathBuf> {
		use std::sync::atomic::Ordering;
		if budget == 0 || self.conversion_bytes() <= budget {
			return vec![];
		}
		let now = get_secs();
		let last = self.evict_last.load(Ordering::Relaxed);
		if now.saturating_sub(last) < EVICT_DEBOUNCE_SECS {
			return vec![];
		}
		// One winner per window: whoever moves the stamp runs the pass
		if self
			.evict_last
			.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
			.is_err()
		{
			return vec![];
		}
		self.evict_over_budget(budget)
	}

	/// [`DB::evict_cache_to_budget`]'s pass, taking the budget as a
	/// parameter rather than asking the knob — so the eviction order and
	/// the byte arithmetic are testable without a setting no test can vary
	/// mid-process.
	fn evict_over_budget(&self, budget: u64) -> Vec<PathBuf> {
		if budget == 0 {
			return vec![];
		}
		#[cfg(test)]
		let planner_before = test_counters::get(&test_counters::PLANNER);
		#[cfg(test)]
		test_counters::bump(&test_counters::EVICTIONS);
		let out = self.evict_scan(budget);
		#[cfg(test)]
		test_counters::add(
			&test_counters::PLANNER_IN_EVICTION,
			test_counters::get(&test_counters::PLANNER) - planner_before,
		);
		out
	}

	/// The scan itself: **no planner, no serde, one pass over the version
	/// rows**. Protection is read off the row (`VersionInfo::policy`,
	/// stamped when the row was written), which is what took the planner
	/// out of the inner loop.
	fn evict_scan(&self, budget: u64) -> Vec<PathBuf> {
		struct Candidate {
			id: MediaId,
			key: VersionString,
			size: u64,
			last_hit: u64,
		}
		let mut total = 0u64;
		let mut candidates = vec![];
		// A partial walk would both under-count the total and hide
		// candidates, so an eviction pass never runs on one: this deletes
		// files, and the debounce brings it back in a minute.
		if let Err(e) = self.for_each_record(|media| {
			for (key, info) in &media.versions {
				total += info.meta.size;
				if !info.policy {
					candidates.push(Candidate {
						id: media.id,
						key: key.clone(),
						size: info.meta.size,
						last_hit: info.last_hit,
					});
				}
			}
		}) {
			log::error!("Couldn't read every record ({e}) — not evicting on a partial count.");
			return vec![];
		}
		// The walk just counted the truth: take the drift, whatever caused it
		self
			.conversion_bytes
			.store(total, std::sync::atomic::Ordering::Relaxed);
		if total <= budget {
			return vec![];
		}
		candidates.sort_by_key(|c| (c.last_hit, std::cmp::Reverse(c.size)));
		let mut evicted = vec![];
		// Every touched row in one batch-lane transaction, one barrier at
		// the end — where this used to fsync once per evicted row, with the
		// DB's guard held across the lot (the hardening plan's P1)
		let mut touched: BTreeSet<MediaId> = Default::default();
		for c in candidates {
			if total <= budget {
				break;
			}
			let Some(media) = self.get(c.id) else {
				continue;
			};
			if media.wlock().versions.remove(&c.key).is_some() {
				touched.insert(c.id);
				total = total.saturating_sub(c.size);
				self.conversion_add(0, c.size);
				info!(
					"Evicting version {} of {} over the {budget}-byte cache budget.",
					c.key, c.id
				);
				evicted.push(VersionReference::from((c.id, c.key)).path_out());
			}
		}
		if !touched.is_empty() {
			let rows: Vec<Media> = touched
				.iter()
				.filter_map(|id| self.get(*id))
				.map(|m| m.rlock().clone())
				.collect();
			self.persist_records(rows);
			self.persist_barrier();
		}
		evicted
	}

	/// Everything still pointing at `id` — the delete-safety answer, and
	/// the backlinks query ("which notes use this image?").
	pub fn referenced_by(&self, id: MediaId) -> Vec<ClaimSource> {
		self
			.claims
			.get(&id)
			.map(|v| v.iter().cloned().collect())
			.unwrap_or_default()
	}

	/// Does any *user* own this media? Claims deliberately don't count —
	/// they keep bytes alive but grant nothing.
	fn has_user_owner(&self, id: MediaId) -> bool {
		self.owner_ids.values().any(|ids| ids.contains(&id))
	}

	/// Removes a record nothing owns and nothing claims. `None` when it's
	/// still wanted, or was never here. The caller deletes the files.
	fn collect_orphan(&mut self, id: MediaId) -> Option<LockedAtomic<Media>> {
		let media = self.get(id)?;
		if self.claims.contains_key(&id) || self.has_user_owner(id) {
			return None;
		}
		// One op, the same one the replay of this delete will apply
		// (docs/ram.md, D3). This used to state it by hand and forget the
		// timeline index, so a record collected here left `by_taken`
		// pointing at an id the box no longer had.
		self.apply(&Op::MediaDel { id });
		Some(media)
	}

	/// Sets `source`'s claims to exactly `ids` — the idempotent half of the
	/// registry. A referrer re-states what it references; this diffs.
	///
	/// Returns records that lost their last reason to exist (no owner, no
	/// claim left) and were removed; the caller deletes their files.
	pub fn set_claims(
		&mut self,
		source: ClaimSource,
		ids: BTreeSet<MediaId>,
	) -> Vec<LockedAtomic<Media>> {
		let old = self.by_claim.get(&source).cloned().unwrap_or_default();
		// **A statement that says what the registry already says writes nothing.**
		// A referrer re-states its whole set on a clock (chunk's sweep, every
		// 300 s), so without this an idle box committed a `ClaimsSet` op every
		// tick, the backup sealed the spine every tick, and the log grew a row
		// for nothing — the same early return `reconcile_public` makes.
		if old == ids {
			return Vec::new();
		}
		let removed = self.set_claims_mem(source.clone(), ids.clone());
		if self.spine.is_some() {
			let mut claims = Rows::default();
			for id in old.union(&ids) {
				match self.claims.get(id) {
					Some(sources) => claims
						.claims_put
						.push((*id, serde_json::to_vec(sources).unwrap_or_default())),
					None => claims.claims_del.push(*id),
				}
			}
			// **A collected orphan's tombstone is authored by the stream that
			// owns the record** — its newest `MediaAdd`'s author — so it lands
			// above the birth it undoes. A `MediaDel` under the service's own
			// counter stream compares two unrelated clocks: a birth at a
			// higher counter out-sorts it, and every later fold or union
			// resurrects the record owner-less
			// (`docs/family_services.md`, "Authorship is the clock"). A row
			// no add can speak for keeps the service, the only stream left.
			// The spine mints one actor's counters per batch, so the
			// tombstones group by author and the claims statement, the
			// service's own, rides its own commit — tombstones first, so a
			// half-landed batch leaves an over-deleted record (repaired by
			// the next fold), never a resurrected one.
			let collected: Vec<MediaId> = removed.iter().map(|m| m.rlock().id).collect();
			let authors = self.tombstone_authors(&collected);
			let mut tombstones: BTreeMap<String, (Rows, Vec<Op>)> = BTreeMap::new();
			for id in collected {
				let author = authors
					.get(&id)
					.cloned()
					.unwrap_or_else(|| source.service.clone());
				let (rows, ops) = tombstones.entry(author).or_default();
				rows.records_del.push(id);
				ops.push(Op::MediaDel { id });
			}
			for (actor, (rows, ops)) in tombstones {
				self.spine_commit(rows, ops, &actor, false);
			}
			// The batch lane: a full reconcile is many statements, and the
			// claims door ends with one barrier
			self.spine_commit(
				claims,
				vec![Op::ClaimsSet {
					service: source.service.clone(),
					referrer: source.id.clone(),
					ids,
				}],
				&source.service,
				false,
			);
		}
		removed
	}

	/// The author each collected orphan's `MediaDel` is minted under: the
	/// newest `MediaAdd` of the record, from the log first and from an
	/// installed checkpoint's witness next — a trim can put the add behind
	/// the base while the record still lives. Ids with no add anywhere are
	/// absent, and [`DB::set_claims`] falls back to the collecting service.
	fn tombstone_authors(&self, ids: &[MediaId]) -> BTreeMap<MediaId, String> {
		let mut authors = BTreeMap::new();
		let Some(spine) = &self.spine else {
			return authors;
		};
		let facts = spine.facts();
		let mut base: Option<Option<DBData>> = None;
		for id in ids {
			if let Some(author) = super::fold::newest_add_author(&facts, *id) {
				authors.insert(*id, author);
				continue;
			}
			let base = base.get_or_insert_with(|| spine.base().ok().flatten().map(|(_, d)| d));
			if let Some(author) = base.as_ref().and_then(|d| d.witness.add_author_of(*id)) {
				authors.insert(*id, author);
			}
		}
		authors
	}

	/// [`DB::set_claims`]'s memory half — also the replay path
	/// ([`Op::ClaimsSet`]), which is why it must not write through.
	pub(crate) fn set_claims_mem(
		&mut self,
		source: ClaimSource,
		ids: BTreeSet<MediaId>,
	) -> Vec<LockedAtomic<Media>> {
		let mut removed = vec![];
		let old = self.by_claim.get(&source).cloned().unwrap_or_default();
		for id in old.difference(&ids) {
			if let Some(claims) = self.claims.get_mut(id) {
				claims.remove(&source);
				if claims.is_empty() {
					self.claims.remove(id);
					removed.extend(self.collect_orphan(*id));
				}
			}
		}
		for id in ids.iter() {
			self.claims.entry(*id).or_default().insert(source.clone());
		}
		if ids.is_empty() {
			self.by_claim.remove(&source);
		} else {
			self.by_claim.insert(source, ids);
		}
		removed
	}

	/// One service's statement of its referrers, applied.
	///
	/// `full` means `refs` is *everything* `service` references — claims of
	/// that service for referrers not named are dropped, which is what lets
	/// a referrer that lost its own memory (fresh boot, restored DB) heal
	/// the registry by re-stating the world. Incremental (`full: false`)
	/// touches only the referrers named.
	pub fn reconcile_claims(
		&mut self,
		service: &str,
		refs: HashMap<String, BTreeSet<MediaId>>,
		full: bool,
	) -> Vec<LockedAtomic<Media>> {
		let mut removed = vec![];
		if full {
			let stale: Vec<ClaimSource> = self
				.by_claim
				.keys()
				.filter(|k| k.service == service && !refs.contains_key(&k.id))
				.cloned()
				.collect();
			for source in stale {
				removed.extend(self.set_claims(source, Default::default()));
			}
		}
		for (id, ids) in refs {
			removed.extend(self.set_claims(
				ClaimSource {
					service: service.into(),
					id,
				},
				ids,
			));
		}
		removed
	}

	// ── the share closure's media half: public-claim read grants ────────

	/// May a logged-out request read this record? Two doors, and they are
	/// deliberately separate.
	///
	/// The owner's own share bit ([`Media::shared`]), which [`DB::patch`]
	/// will only set on a record that is **on the counter** — the attic is
	/// unpublishable until a hand puts something out, because a crawl
	/// lands a whole home directory and none of it should be one PATCH
	/// from the open web.
	///
	/// Or a grant: the record is claimed by a source its service declared
	/// public — a shared note embedding this image. A grant is *not* the
	/// bit, and it deliberately does **not** ask the counter: embedding a
	/// picture in a note and then sharing that note is itself the hand act
	/// the counter stands for, and it can only ever reach what a person
	/// actually reached for. (It predates the tier by two features and was
	/// never covered by the type-level wall either — audited 2026-09-08,
	/// pinned by `ends::tests::a_public_claim_opens_a_kept_record_to_the_logged_out`.)
	///
	/// Either way the read it opens is exactly the shared read — originals
	/// and already-built artifacts, never new work
	/// ([`DB::public_version_path`]).
	pub fn public_readable(&self, id: MediaId) -> bool {
		if self.is_shared(id) {
			return true;
		}
		self
			.claims
			.get(&id)
			.is_some_and(|sources| sources.iter().any(|s| self.public_sources.contains(s)))
	}

	/// One service's statement of which of its sources are public.
	/// Mirrors [`DB::reconcile_claims`]: `full` makes the set
	/// authoritative (a source not named falls out), incremental touches
	/// only the referrers `named` in the same statement. Either way a
	/// source that no longer claims anything drops — a grant dies with its
	/// claim.
	pub fn reconcile_public(
		&mut self,
		service: &str,
		named: &BTreeSet<String>,
		public: BTreeSet<String>,
		full: bool,
	) {
		let current: BTreeSet<String> = self
			.public_sources
			.iter()
			.filter(|s| s.service == service)
			.map(|s| s.id.clone())
			.collect();
		let mut next: BTreeSet<String> = if full {
			public
		} else {
			current
				.iter()
				.filter(|id| !named.contains(*id))
				.cloned()
				.chain(public)
				.collect()
		};
		next.retain(|id| {
			self.by_claim.contains_key(&ClaimSource {
				service: service.into(),
				id: id.clone(),
			})
		});
		if next == current {
			return;
		}
		self.set_public_mem(service, next.clone());
		if self.spine.is_some() {
			let rows = Rows {
				public_put: Some(serde_json::to_vec(&self.public_sources).unwrap_or_default()),
				..Default::default()
			};
			self.spine_commit(
				rows,
				vec![Op::PublicSet {
					service: service.into(),
					sources: next,
				}],
				service,
				false,
			);
		}
	}

	/// [`DB::reconcile_public`]'s memory half — also the replay path
	/// ([`Op::PublicSet`]), which is why it must not write through.
	pub(crate) fn set_public_mem(&mut self, service: &str, sources: BTreeSet<String>) {
		self.public_sources.retain(|s| s.service != service);
		for id in sources {
			self.public_sources.insert(ClaimSource {
				service: service.into(),
				id,
			});
		}
	}

	/// Removes `user`'s ownership of media `id`.
	///
	/// Returns `Ok(Some(media))` when no owners remain and the media was fully removed
	/// (its files should be deleted), `Ok(None)` when other owners remain —
	/// including when what remains is not an owner but a claim: referenced
	/// things quietly survive their referrer's deletion, and the endpoint
	/// answers with [`DB::referenced_by`] so the survival is explained.
	pub fn del(
		&mut self,
		id: MediaId,
		user: &str,
	) -> Result<Option<LockedAtomic<Media>>, DbError> {
		self.del_named(id, user).map(|(media, _)| media)
	}

	/// [`DB::del`] with the `tree/` names it took off (D8).
	///
	/// The unfiling used to run in the door, *after* the delete's durable
	/// commit and outside it: a crash in between stranded names pointing
	/// at bytes nobody holds, and no pass ever reconciled them. It happens
	/// here now, inside the same guarded mutation, and its tree ops ride
	/// the same commit as the record's removal — so the names and the
	/// record go together or neither does. Boot sweeps up anything a
	/// pre-fix crash left ([`reconcile_tree`]).
	///
	/// The names come off exactly when the *bytes* do: a blob another
	/// record still holds keeps its names, same as before.
	pub fn del_named(
		&mut self,
		id: MediaId,
		user: &str,
	) -> Result<(Option<LockedAtomic<Media>>, Vec<String>), DbError> {
		// Get media
		let media = self.get(id).ok_or(DbError::NotFound)?;
		// Check that media belongs to owner
		if !self.is_owner(id, user) {
			return Err(DbError::AuthError);
		}
		// Remove this user's ownership — their timeline row goes with it.
		// The mutation is [`DB::apply`]'s (docs/ram.md, D3); the rows and
		// the journal are this path's.
		let taken_ts = media.rlock().taken.map(|t| t.ts);
		let owner_del = Op::OwnerDel {
			id,
			owner: user.into(),
		};
		self.apply(&owner_del);
		let mut rows = Rows::default();
		rows.owners_del.push((user.into(), id));
		if let Some(ts) = taken_ts {
			rows.taken_del.push((user.into(), ts, id));
		}
		let mut ops = vec![owner_del];
		let owners_left = self.has_user_owner(id);
		if owners_left || self.claims.contains_key(&id) {
			// Acknowledged the moment this returns, so the write has to
			// stick. Nothing is rolled back on failure: memory has already
			// dropped the ownership and the caller answers a refusal, so the
			// next boot — which rebuilds the indexes from the rows — puts the
			// ownership back. Memory ⊆ disk is restored by re-reading disk,
			// which is the honest direction for a delete.
			self.commit_acked(rows, ops, user)?;
			return Ok((None, Vec::new()));
		}

		// No owners left: the media goes, and its pending work with it —
		// answered, not dropped. Everything in-memory that means is one
		// op: the record out of the cache, off every index, its version
		// bytes off the cache budget, its tasks answered.
		let b3 = media.rlock().meta.b3();
		let media_del = Op::MediaDel { id };
		self.apply(&media_del);
		// The names point at bytes, not records: they come off only when no
		// record holds those bytes anymore. That is the tenant test, not
		// `release_blob`'s store-eviction half: a pool-backed copy may
		// leave the store under a live record, but a tree name is the
		// record's and follows it.
		let unfiled = match b3 {
			Some(b3) if !self.by_hash.contains_key(&b3) => self.unfile(&b3),
			_ => Vec::new(),
		};
		// …and the tree ops ride this commit, not a second one
		if !unfiled.is_empty() {
			let dirt = self.tree.take_dirt();
			tree_rows(&dirt, &mut rows);
			ops.extend(dirt);
		}
		rows.records_del.push(id);
		ops.push(media_del);
		self.commit_acked(rows, ops, user)?;

		Ok((Some(media), unfiled))
	}

	/// One durable commit for a mutation the door is about to acknowledge
	/// (the hardening plan's R7). The spine's failure is already logged
	/// and counted; what this adds is the refusal, in the sentence the
	/// door hands the person.
	fn commit_acked(
		&self,
		rows: Rows,
		ops: Vec<Op>,
		actor: &str,
	) -> Result<Vec<u64>, DbError> {
		self.commit_acked_with(rows, ops, actor, true)
	}

	/// [`DB::commit_acked`] on either lane: `durable` names whether this is
	/// the commit the door's ack waits on (the hand's upload fsyncs here) or
	/// the batch lane's, whose ack waits on [`DB::try_persist_barrier`].
	/// The refusal is the same sentence either way.
	fn commit_acked_with(
		&self,
		rows: Rows,
		ops: Vec<Op>,
		actor: &str,
		durable: bool,
	) -> Result<Vec<u64>, DbError> {
		// `Custom` on purpose: this is a 500, not a refusal — we broke, the
		// person did nothing wrong, and the sentence is what they read
		// (`DbError::into_response` sends `Custom`'s string as the body).
		self
			.try_spine_commit(rows, ops, actor, durable)
			.map_err(|_| DbError::Custom(COMMIT_REFUSED.into()))
	}

	/// The names a record's bytes have under `tree/` come off when the
	/// record goes: a person deleting a file here means it, and a name in
	/// the tree pointing at nothing would be the worse answer. `hosts/`
	/// names stay — they are provenance, what a machine's disk held, not a
	/// claim this box still has the bytes. A folder the unfiling leaves
	/// empty goes too, up to `tree/` itself ([`tree::Tree::prune`]): a
	/// filing makes its folders implicitly, so its unmaking takes them
	/// back the same way. Journaled as tree removals, so the tree's undo
	/// puts them back with the bytes' return. Answers the paths that came
	/// off, folders with a trailing `/`; the door flushes.
	pub fn unfile(&mut self, b3: &super::meta::BlobHash) -> Vec<String> {
		let Some(canonical) = self.tree.lookup(tree::Tree::root(), "tree") else {
			return Vec::new();
		};
		let mut paths = Vec::new();
		for id in self.tree.named(b3) {
			if !self.tree.is_under(canonical, id) {
				continue;
			}
			let Some(path) = self.tree.path_of(id) else {
				continue;
			};
			let Some((parent, _)) = self.tree.slot_of(id) else {
				continue;
			};
			if self.tree.rm(id).is_ok() {
				paths.push(path);
				paths.extend(self.tree.prune(parent, canonical));
			}
		}
		paths
	}

	/// The stragglers a pre-fix crashed delete left behind (D8): names
	/// under `tree/` for bytes no record holds and the store doesn't have.
	///
	/// [`DB::del_named`] unfiles inside its own commit now, so nothing new
	/// gets stranded; this is the one-pass reconcile for what already was.
	/// Deliberately narrower than "no record holds it": a name whose bytes
	/// are still in the store is a name that still points at something —
	/// only a name pointing at *nothing* comes off. Journaled like any
	/// other unfiling, so the tree's undo can put it back with the bytes.
	/// Answers how many names it took off.
	pub fn reconcile_tree(&mut self) -> usize {
		let Some(canonical) = self.tree.lookup(tree::Tree::root(), "tree") else {
			return 0;
		};
		// The blobs named under `tree/` that no record holds — one pass over
		// the tree's file entries, then a stat for the (normally zero) few
		// that got this far
		let mut orphans: HashSet<super::meta::BlobHash> = Default::default();
		for entry in self.tree.files() {
			if let Some(b3) = entry.blob
				&& !self.by_hash.contains_key(&b3)
				&& self.tree.is_under(canonical, entry.id)
			{
				orphans.insert(b3);
			}
		}
		let stranded: Vec<super::meta::BlobHash> = orphans
			.into_iter()
			.filter(|b3| !blobs::path(b3).exists())
			.collect();
		let mut off = 0;
		for b3 in stranded {
			off += self
				.unfile(&b3)
				.iter()
				.filter(|p| !p.ends_with('/'))
				.count();
		}
		if off > 0 {
			log::info!("Took {off} tree name(s) off bytes no record holds anymore.");
		}
		off
	}

	/// Serves a built version's cache file, or asks to (re)build it when missing.
	///
	/// Every artifact hit passes through here, so this is where the use count gets
	/// bumped — eviction needs real usage data more than it needs elegance.
	///
	/// The bump is **memory only**. This runs under the DB's read guard on
	/// the busiest path kurji has, and it used to clone the whole record,
	/// serialize it and open a redb write transaction right there — a
	/// process-wide single-writer convoy per thumbnail GET (the hardening
	/// plan's P2/R5). The record is marked in the [`HitLog`] instead, and
	/// `crate::serve`'s flusher writes every dirty row back in one batched
	/// transaction every 5 s. The durable LRU signal therefore lags memory
	/// by up to five seconds; a crash in that window costs a few counts,
	/// which are hints.
	fn resolve_key(
		&self,
		media: &LockedAtomic<Media>,
		id: MediaId,
		key: VersionString,
	) -> ReadResolved {
		let _ref = VersionReference::from((id, key));
		let path = _ref.path_out();
		if !path.exists() {
			return ReadResolved::NeedsBuild(_ref);
		}
		let meta = {
			let mut media = media.wlock();
			match media.versions.get_mut(&_ref.version) {
				Some(info) => {
					info.count += 1;
					info.last_hit = get_secs();
					info.meta.clone()
				},
				// The planner named a key the record doesn't carry — a file in
				// the cache dir the row for went away. Serve it; the sweep
				// takes it when nothing references it.
				None => Default::default(),
			}
		};
		self.hits.mark(id);
		ReadResolved::Serve(path, meta)
	}

	// ── the write-through (M0b) — memory mutates, the spine follows ───────

	/// Hands rows + ops to the spine, when there is one, and answers the
	/// op-log seqs it wrote. `DB`s without a spine (every unit test, exactly
	/// the savefile-era shape) skip it and answer nothing.
	///
	/// **Every op is stamped with the author's next counter here** — the one
	/// place a fact is minted, so no caller has to remember to
	/// (`docs/family_services.md`, kurji). The counter is the spine's own
	/// ([`common::spine::Spine::next_counter`]: one above every fact of that
	/// author this log holds); facts adopted from a peer carry the counter
	/// their author gave them ([`DB::absorb_facts`]), and this only numbers
	/// what *this* box writes. A `DB` with no spine writes nothing, stamped
	/// or otherwise.
	pub(crate) fn spine_commit(
		&self,
		rows: Rows,
		ops: Vec<Op>,
		actor: &str,
		durable: bool,
	) -> Vec<u64> {
		#[cfg(test)]
		test_counters::bump(&test_counters::COMMITS);
		match &self.spine {
			Some(spine) => spine.commit(rows, stamp(spine, actor, ops), actor, durable),
			None => Vec::new(),
		}
	}

	/// [`DB::spine_commit`] with the failure handed back instead of
	/// swallowed — for the mutations a door has already acknowledged
	/// (the hardening plan's R7). A `DB` with no spine (every unit test)
	/// wrote nothing and says `Ok`, so a spine-less box never refuses.
	pub(crate) fn try_spine_commit(
		&self,
		rows: Rows,
		ops: Vec<Op>,
		actor: &str,
		durable: bool,
	) -> Result<Vec<u64>, String> {
		#[cfg(test)]
		test_counters::bump(&test_counters::COMMITS);
		match &self.spine {
			Some(spine) => spine.try_commit(rows, stamp(spine, actor, ops), actor, durable),
			None => Ok(Vec::new()),
		}
	}

	/// Re-writes one record's row — for derived facts (counts, probes,
	/// learned hashes, finished versions) that ride the state table but
	/// never the op-log. `durable: false` is the hint lane.
	pub(crate) fn persist_media(&self, media: &LockedAtomic<Media>, durable: bool) {
		#[cfg(test)]
		if durable {
			test_counters::bump(&test_counters::DURABLE_ROWS);
		}
		if self.spine.is_none() {
			return;
		}
		let mut rows = Rows::default();
		rows.records_put.push(media.rlock().clone());
		self.spine_commit(rows, vec![], "", durable);
	}

	/// One durable, empty commit — a door's end-of-request fsync for the
	/// batch lane. A no-op without a spine.
	///
	/// **The swallowing spelling**, for the callers that are not a door's
	/// ack: the shutdown save and the budget's own bookkeeping, where a
	/// lost sync costs a hint and nothing a person was told. A door that
	/// answers somebody after its barrier wants
	/// [`DB::try_persist_barrier`].
	pub fn persist_barrier(&self) { let _ = self.try_persist_barrier(); }

	/// [`DB::persist_barrier`] with the failure handed back — for the doors
	/// whose batch lane ends in this one fsync (the ingest doors' thousands
	/// of parts, a claims statement): a refusal here means nothing the lane
	/// wrote is guaranteed on disk, so the door refuses instead of acking
	/// over it (the hardening plan's R7).
	pub(crate) fn try_persist_barrier(&self) -> Result<(), DbError> {
		#[cfg(test)]
		test_counters::bump(&test_counters::BARRIERS);
		match &self.spine {
			Some(spine) => spine
				.try_barrier()
				.map_err(|_| DbError::Custom(COMMIT_REFUSED.into())),
			None => Ok(()),
		}
	}

	/// Writes back every record the [`HitLog`] collected since the last
	/// flush — the serving path's write-through, batched (the hardening
	/// plan's P2/R5).
	///
	/// One redb transaction for all of them, on the batch lane
	/// (`Durability::None`, no barrier): counts and hit times are hints
	/// the eviction reads, so they ride whichever durable commit comes
	/// next rather than paying an fsync of their own. Answers how many
	/// rows it wrote.
	///
	/// The set is drained *before* the DB guard is taken, so nothing ever
	/// holds the hit log's mutex and a DB guard at the same time.
	///
	/// A record that fell out of the cache between its bump and this
	/// flush is skipped rather than read back: the bump only ever lived
	/// in memory, so the row already says everything there is to say,
	/// and faulting the record in to write it unchanged would be work
	/// for nothing. That is the loss this field's doc already accounts
	/// for — a count is a hint eviction reads, not a fact.
	pub fn flush_hits(&self) -> usize {
		let dirty = self.hits.drain();
		if dirty.is_empty() {
			return 0;
		}
		let rows: Vec<Media> = dirty
			.iter()
			.filter_map(|id| self.get_resident(*id))
			.map(|m| m.rlock().clone())
			.collect();
		let n = rows.len();
		self.persist_records(rows);
		n
	}

	/// Drains the tree's outbox into one commit: rows + ops, one fsync for
	/// a whole ingest batch. The doors call it on every exit path that
	/// could have mutated — un-flushed dirt isn't lost, it just waits for
	/// the next flush, under that flush's actor. Answers the op-log seqs it
	/// wrote, so a door can hand its caller the exact changes to undo.
	pub fn flush_tree(&mut self, actor: &str) -> Vec<u64> {
		// The box's bound on rewind rides the tree's own barrier (docs/
		// anchor.md, "Rewind is prior pointers") — no timer of its own, and
		// an empty flush pays one comparison.
		self
			.tree
			.trim_history(*kurji::REWIND_KEEP, *kurji::REWIND_BUDGET_BYTES);
		let ops = self.tree.take_dirt();
		if ops.is_empty() || self.spine.is_none() {
			return Vec::new();
		}
		let mut rows = Rows::default();
		tree_rows(&ops, &mut rows);
		self.spine_commit(rows, ops, actor, true)
	}

	/// The spine, once [`super::spine::boot`] attached it — the op-log
	/// readers' and the seal lane's handle.
	pub fn spine(&self) -> Option<std::sync::Arc<super::spine::Spine>> {
		self.spine.clone()
	}

	/// The sealed manifests every entry's *prior* versions name — the
	/// pool's reachability half for rewind ([`crate::serve::Originals`], a
	/// `pool::MarkSource`): while one of these rows stands, GC leaves the
	/// bytes it keeps, and the box's trim is what finally releases them.
	pub fn tree_seals(&self) -> Vec<Address> { self.tree.seals().collect() }

	/// **The box's rewind bound**, at the boot housekeeping (docs/anchor.md,
	/// "Rewind is prior pointers"): [`Tree::trim_history`] with the box's
	/// own knobs, and a journaled flush when it cut something, so a boot
	/// sweep leaves the spine agreeing with memory. [`DB::flush_tree`] runs
	/// the same bound on every write barrier — this is the road a budget or
	/// cap that moved since the rows landed takes. Answers how many versions
	/// went.
	pub fn trim_rewind(&mut self) -> usize {
		let dropped = self
			.tree
			.trim_history(*kurji::REWIND_KEEP, *kurji::REWIND_BUDGET_BYTES);
		if dropped > 0 {
			self.flush_tree("");
		}
		dropped
	}

	/// redb becomes the record of authority — the one place that happens
	/// (`super::spine`'s `load` and `adopt`).
	///
	/// The record cache's bound is set **here and only here**, because
	/// this is the moment a record can be dropped and read back. Before
	/// it, the map is the truth (the savefile-era shape, and every unit
	/// test), and a cap on it would be a way to lose records.
	pub(crate) fn attach_spine(&mut self, spine: super::spine::Spine) {
		self.attach_spine_arc(Arc::new(spine));
	}

	/// [`DB::attach_spine`] for a spine already behind its `Arc` — the
	/// union receiver's reload, which must not drop the handle the relay
	/// and the seal lane are holding.
	pub(crate) fn attach_spine_arc(&mut self, spine: Arc<super::spine::Spine>) {
		self.media.bound(*kurji::MEDIA_CACHE_RECORDS);
		self.spine = Some(spine);
	}

	/// How many records this box holds — cold rows included.
	pub fn record_count(&self) -> usize { self.media.count() }

	/// How many records the box holds that cannot be named by a full hash:
	/// a legacy record whose `b3` never landed (a savefile import whose flat
	/// original was gone, an interrupted migration). **A state, not a
	/// loss** — there is no address to stat — and it rides as
	/// `media_unaddressed` so the count is seen ([`blobs::verify`]).
	///
	/// Counted without a walk: the tenant rows' total is the hashed side, so
	/// the difference is exact however large the corpus.
	pub fn unaddressed(&self) -> usize {
		self.record_count().saturating_sub(
			self
				.by_hash
				.values()
				.map(|t| t.others as usize + 1)
				.sum::<usize>(),
		)
	}

	/// Every record id the box holds, in no order — the tests. A walk
	/// wants [`DB::for_each_record`].
	#[cfg(test)]
	pub(crate) fn media_ids(&self) -> Vec<MediaId> { self.media.ids() }

	/// Drops every resident record nothing else holds, so the next read
	/// of each has to go to its row. Tests only — it is how "cold" is
	/// spelled without writing a quarter of a million records.
	#[cfg(test)]
	pub(crate) fn evict_everything_for_test(&self) { self.media.evict_all(); }

	/// The cache's bound, without the knob — tests only, for the same
	/// reason: a bound a test can reach in a dozen records.
	#[cfg(test)]
	pub(crate) fn bound_for_test(&mut self, cap: usize) { self.media.bound(cap); }

	/// How many records are in memory right now — the bound's own number.
	#[cfg(test)]
	pub(crate) fn resident_count(&self) -> usize { self.media.resident() }

	/// [`DB::get`] without the fallthrough: the live copy if there is
	/// one, nothing if the record has fallen out of memory. For the one
	/// caller whose whole subject is what memory holds — the hit log's
	/// flusher.
	fn get_resident(&self, id: MediaId) -> Option<LockedAtomic<Media>> {
		match self.media.look(id) {
			cache::Slot::Hot(media) => Some(media),
			_ => None,
		}
	}

	/// The caretaker's numbers: household bytes by place, person and
	/// machine — the admin door's answer ([`Breakdown`]). Walks the
	/// in-memory indexes (records, owners, the tree), never a file: one
	/// pass over each, live at 100k+ records.
	pub fn breakdown(&self) -> Breakdown {
		let mut out = Breakdown::default();
		// Places: by record, so a three-owner record is one record
		self.for_each_record_lossy(|m| {
			let versions: u64 = m.versions.values().map(|v| v.meta.size).sum();
			out.places.conversions.size += versions;
			let place = if Self::on_the_counter(m) {
				&mut out.places.gallery
			} else {
				&mut out.places.stowed
			};
			place.count += 1;
			place.size += m.meta.size;
		});
		// People: by ownership — each owner holds the file
		out.people = self
			.owner_ids
			.iter()
			.map(|(user, ids)| {
				let mut row = PersonUse {
					user: user.clone(),
					gallery_size: 0,
					stowed_size: 0,
				};
				for m in self.get_many(ids.iter().copied()) {
					let m = m.rlock();
					if Self::on_the_counter(&m) {
						row.gallery_size += m.meta.size;
					} else {
						row.stowed_size += m.meta.size;
					}
				}
				row
			})
			.collect();
		out.people.sort_by(|a, b| {
			(b.gallery_size + b.stowed_size)
				.cmp(&(a.gallery_size + a.stowed_size))
				.then_with(|| a.user.cmp(&b.user))
		});
		// Machines: per hosts/ root, blob bytes deduped within the machine
		if let Some(hosts) = self.tree.lookup(tree::Tree::root(), "hosts") {
			for (name, root) in self.tree.readdir(hosts) {
				let mut seen: HashSet<super::meta::BlobHash> = Default::default();
				let mut size = 0u64;
				let mut stack = vec![root.id];
				while let Some(dir) = stack.pop() {
					for (_, e) in self.tree.readdir(dir) {
						if e.kind == tree::EntryKind::Dir {
							stack.push(e.id);
						} else if let Some(b3) = e.blob
							&& seen.insert(b3)
						{
							size += e.size;
						}
					}
				}
				out.machines.push(MachineUse {
					host: name.into(),
					size,
				});
			}
		}
		out
			.machines
			.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.host.cmp(&b.host)));
		out
	}

	/// Retention: drops op-log entries past the history window
	/// (`kurji::MEDIA_HISTORY_WINDOW_SECS`). Run at boot.
	///
	/// The window is a time, the gate is a seq, so the boundary comes from
	/// [`common::spine::Spine::oplog_keep_from`]; the drop itself goes
	/// through the one trim gate (`Spine::oplog_trim_marks`). But the gate's
	/// other half is the **live floor** — the oldest fact every live peer's
	/// seal still covers (`docs/replication.md`, "Author marks";
	/// `docs/persistence.md`, "Checkpoints, deltas, trim") — and this call is
	/// the boot sweep. Kurji is on the wire: its facts face is registered
	/// unconditionally ([`common::node::Plane::register_intake`], from
	/// `serve::build`) and [`super::union`] adopts what arrives, so a peer that
	/// is off, behind, or simply not yet published — the plane's liveness is
	/// fresh at boot — would read as "nobody needs these facts" at exactly
	/// the moment it is owed them. Common's member doctrine is **silence
	/// withholds**: `common::init::backup`'s `live_floor_with` answers an
	/// **empty** floor — drop nothing — for a member box whose liveness can't
	/// be proven, and the seal lane hands that to its own checkpoint trim
	/// (`spine_backup_service`'s `sealer.set_floor(live_floor(…))`).
	///
	/// **This boot trim withholds the same way.** A box with a record in
	/// force gets [`DB::boot_floor_with`]'s empty floor: the gate drops
	/// nothing and names every author it kept, and the seal lane's own
	/// checkpoint trim — which does read the live floor — is where a member
	/// box's log is bounded. Only a box with **no record in force** (a
	/// federation of zero, where `live_floor_with` itself answers `None`) may
	/// let the checkpoint gate alone apply. Deliberately the conservative
	/// half of that doctrine: nothing here tries to raise the floor toward a
	/// provable one, so a peer's un-adopted facts can never be dropped for
	/// good (`docs/family_services.md`, kurji).
	///
	/// **A drop needs a base** — the checkpoint's fold, which the seal lane
	/// installs now that kurji's schema answers [`common::spine::Fold::fold_over`]
	/// (`db::fold`, its ordering witness). Without one the gate withholds
	/// every fact: a visible disk cost, never silent loss.
	pub fn trim_oplog(&self) {
		let cutoff = get_secs().saturating_sub(*kurji::MEDIA_HISTORY_WINDOW_SECS);
		self.trim_oplog_floor(cutoff, DB::boot_floor_with(common::node::doc().as_deref()));
	}

	/// **The window entered at its boundary, with no floor — the tests'
	/// road.** [`DB::trim_oplog`] is the boot's 90-day rule; a test cannot age
	/// a log that far, so this is the same road with the boundary in hand —
	/// and it is the boundary the window *is* once every entry is older than
	/// it ([`common::spine::Spine::oplog_keep_from`] answers the log's end
	/// then). The floor is `None` here — the federation-of-zero road, where
	/// the checkpoint gate alone applies — so a test drives the gate itself;
	/// the boot's member half goes through [`DB::trim_oplog_floor`] with
	/// [`DB::boot_floor_with`]'s floor. Nothing else differs: the gate and the
	/// base that makes a drop safe are all [`DB::trim_oplog`]'s. `#[cfg(test)]`
	/// because that is the only caller left: production reaches the same walk
	/// through [`DB::trim_oplog`].
	#[cfg(test)]
	pub(crate) fn trim_oplog_at(&self, cutoff: u64) { self.trim_oplog_floor(cutoff, None); }

	/// The one place the trim gate is called, with the floor handed in: the
	/// boot's `None`-or-withholding floor and the tests' own go through the
	/// same walk. A withheld author is not an error — the seal lane logs the
	/// same lines (`common::spine::seal::Sealer::trim`) — so this stays an
	/// `info!` and the facts stay.
	pub(crate) fn trim_oplog_floor(&self, cutoff: u64, floor: Option<Marks>) {
		if let Some(spine) = &self.spine {
			let trimmed = spine.oplog_trim_marks(spine.oplog_keep_from(cutoff), floor.as_ref());
			if trimmed.dropped > 0 {
				info!(
					"Trimmed {} op-log entries past the history window.",
					trimmed.dropped
				);
			}
		}
	}

	/// [`DB::trim_oplog`]'s floor, with the record in force handed in —
	/// `common::init::backup`'s `live_floor_with` member half, stated where a
	/// test can pin it without a plane. A record in force is a member box
	/// whose peers may still be owed every fact behind this box's checkpoint,
	/// and at boot the liveness that would prove otherwise is not in yet:
	/// silence withholds, so the floor is **empty** and the gate drops
	/// nothing. No record in force is a federation of zero, whose floor is
	/// `None` by the same doctrine — there the checkpoint gate alone applies.
	pub(crate) fn boot_floor_with(doc: Option<&common::federation::Doc>) -> Option<Marks> {
		doc.is_some().then(Marks::default)
	}

	/// **The names the fold drops, restated as the person's own** — the
	/// one-time repair for the accidentally two-streamed naming lane
	/// (2026-09-23; [`DB::patch`] and `docs/family_services.md`, kurji,
	/// "one counter stream per record").
	///
	/// Before the fix a name patch was committed under the service (`""`),
	/// whose counter stream is not the record's: the fold's per-field race
	/// (`write.order > exist`, [`super::fold`]) dropped names that arrived
	/// *after* the birth but sort below it. The rows are written on arrival
	/// and still show the name, so nothing is lost today — but a refold, an
	/// export or a union materializes the fold and would erase it.
	///
	/// This walks the fold and the rows once: where the fold names a record
	/// differently from its row, the row is what the person saw, so the
	/// row's name is restated as a new `MediaPatch` under an owner whose
	/// stream out-sorts both the record's existence fact and the standing
	/// name write — the person's own stream, which is what the fold's
	/// comparison means. The patch carries the row's date too, when it has
	/// one: the naming lane's own patch stated the name rung's date beside
	/// the name, and a refold that dropped one would drop the other. The
	/// restated facts never touch `shared` or `counted`; those rows stay
	/// exactly as they are.
	///
	/// **Idempotent**: the new fact is above everything that raced it, so
	/// the next fold names the record as the row does, and the next run of
	/// this finds nothing to restate. A name no owner's stream can lift —
	/// an old service write longer than every owner's run — is left to the
	/// fold's answer and named in one warning: minting a fact that loses
	/// would grow the log on every boot. **Gated on the service author**:
	/// no fact authored `""` (the surviving log and the trim's dropped
	/// marks both count) means no name can have been dropped by the
	/// two-stream comparison, so a box born after the fix never folds here.
	/// Answers how many names were restated.
	pub fn repair_dropped_names(&mut self) -> usize {
		let Some(spine) = self.spine.clone() else {
			return 0;
		};
		let marks = spine.marks();
		// The service author is the bug's signature: only a fact authored
		// `""` could have raced a person's birth across streams. `marks`
		// carries the trimmed authors too, so a trimmed prefix still counts.
		if marks.get("") == 0 {
			return 0;
		}
		let data = spine.fold();
		// One commit per author, its ops numbered consecutively from the
		// author's next counter — so a record's place in the batch is the
		// counter its fact will get. Order by the ceiling that fact has to
		// clear: the standing name write and the existence fact.
		// The per-author batch: rows keyed by the ceiling their fact must clear.
		#[allow(
			clippy::type_complexity,
			reason = "the per-author batch's rows, spelled where the batch is built"
		)]
		let mut by_actor: BTreeMap<String, Vec<(u64, MediaId, String, Option<Taken>)>> =
			BTreeMap::new();
		for folded in &data.media {
			let Some(live) = self.get(folded.id) else {
				continue;
			};
			let (live_name, live_taken) = {
				let m = live.rlock();
				(m.name.clone(), m.taken)
			};
			if live_name.is_empty() || live_name == folded.name {
				continue;
			}
			let Some((exist_counter, exist_author)) = data
				.witness
				.exist_of(folded.id)
				.map(|(counter, author)| (counter, author.to_owned()))
			else {
				continue;
			};
			let name_counter = data
				.witness
				.name_of(folded.id)
				.map(|(counter, _)| counter)
				.unwrap_or(0);
			let owners = self.owners_of(folded.id);
			// The person the record's existence fact is authored by, when
			// they still own it — the birth's own stream, guaranteed above
			// the birth. Otherwise the owner whose stream is longest, which
			// is the closest this repair can come to the same thing.
			let actor = if owners.iter().any(|owner| owner == &exist_author) {
				exist_author.clone()
			} else {
				let Some(actor) = owners
					.iter()
					.max_by_key(|owner| (marks.get(owner), (*owner).clone()))
				else {
					continue;
				};
				actor.clone()
			};
			by_actor.entry(actor).or_default().push((
				exist_counter.max(name_counter),
				folded.id,
				live_name,
				live_taken,
			));
		}
		let mut restated = 0;
		let mut left = 0usize;
		let mut left_first: Option<MediaId> = None;
		for (actor, mut names) in by_actor {
			names.sort_by_key(|(ceiling, id, _, _)| (*ceiling, *id));
			let total = names.len();
			let mut counter = marks.get(&actor);
			let mut ops: Vec<Op> = Vec::new();
			for (done, (ceiling, id, name, taken)) in names.into_iter().enumerate() {
				let next = counter + 1;
				if next <= ceiling {
					// Sorted ascending: every later ceiling is at least this
					// one, so nothing left can be lifted either.
					left += total - done;
					left_first.get_or_insert(id);
					break;
				}
				counter = next;
				ops.push(Op::MediaPatch {
					id,
					name: Some(name),
					shared: None,
					// The naming lane's patch stated the name rung's date
					// beside the name; leaving it behind would let the same
					// refold drop the timeline's dates. `None` for a row with
					// no date says nothing, and never clears one.
					taken: taken.map(Some),
					pool: None,
				});
			}
			if ops.is_empty() {
				continue;
			}
			restated += ops.len();
			// Rows stay as they are: the rows already say this, and it is
			// the log that has to catch up.
			self.spine_commit(Rows::default(), ops, &actor, true);
		}
		if restated > 0 {
			info!("Re-stated {restated} name(s) the old naming lane would have folded away.");
		}
		if let Some(first) = left_first {
			log::warn!(
				"{left} name(s) the fold drops are left alone — no owner's stream can out-sort \
				 them (first: {first})."
			);
		}
		restated
	}
}

/// One commit's ops, each with the author's next counter beside its body —
/// the one place a fact is minted (`docs/family_services.md`, kurji, the
/// `Stamped` pattern). The first is one above the highest fact of that
/// author the log already holds; a batch numbers its ops consecutively, so
/// a commit's order inside itself is the order it was made.
fn stamp(spine: &super::spine::Spine, actor: &str, ops: Vec<Op>) -> Vec<Stamped> {
	// **An empty batch mints nothing** — no op, no counter, and no walk of the
	// op-log for a counter nobody reads (the shared
	// [`common::spine::Spine::stamp`] answers it without one). This guard is
	// what keeps the rows-only commit's counter unmoved, the hit flusher's
	// every five seconds.
	if ops.is_empty() {
		return Vec::new();
	}
	#[cfg(test)]
	test_counters::bump(&test_counters::COUNTERS);
	spine.stamp(actor, ops, Stamped::new)
}

/// The state rows one batch of tree ops implies, appended to `rows` —
/// [`DB::flush_tree`]'s half, shared with [`DB::del_named`] so an
/// unfiling can ride the delete's own commit instead of a second one.
fn tree_rows(ops: &[Op], rows: &mut Rows) {
	for op in ops {
		match op {
			Op::TreeMkdir {
				entry,
				parent,
				name,
			}
			| Op::TreeUpsert {
				entry,
				parent,
				name,
			}
			| Op::TreeLink {
				entry,
				parent,
				name,
			} => {
				rows.entries_put.push(entry.clone());
				rows.children_put.push((*parent, name.clone(), entry.id));
			},
			Op::TreeMv {
				id,
				from_parent,
				from_name,
				parent,
				name,
			} => {
				rows.children_del.push((*from_parent, from_name.clone()));
				rows.children_put.push((*parent, name.clone(), *id));
			},
			Op::TreeRm {
				id, parent, name, ..
			} => {
				rows.entries_del.push(*id);
				rows.children_del.push((*parent, name.clone()));
			},
			_ => {},
		}
	}
}

/// Written before `since` — the line between a leftover and live work
/// (MEDIA-2). The sweeps run with the doors open, so a file younger than
/// the sweep's start is an upload or a conversion in flight, whatever the
/// record index says about it. One whose time can't be read is gone
/// already (a `.part` renamed into place between the listing and the
/// look) and is left alone.
fn older_than(entry: &std::fs::DirEntry, since: SystemTime) -> bool {
	entry
		.metadata()
		.and_then(|m| m.modified())
		.is_ok_and(|at| at < since)
}

/// The sliced door's resume state, by name: `ingest_<64 hex>.part` and
/// its `.off` sidecar (`super::super::ingest`'s `slice_part`/`slice_off`).
///
/// The batch door's spools are `ingest_<hash>_<id>.part` — two segments,
/// so they don't match — and the web door's are a bare `<hash>.part`.
/// Only the resumable pair is spared by the boot reaper, and only it: a
/// name that isn't exactly this shape is a leftover.
fn is_resumable_slice(name: &str) -> bool {
	let Some(rest) = name.strip_prefix("ingest_") else {
		return false;
	};
	let Some(hex) = rest
		.strip_suffix(".part")
		.or_else(|| rest.strip_suffix(".off"))
	else {
		return false;
	};
	hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Reaps `*.part` leftovers from uploads that crashed mid-stream — and
/// the sliced door's `*.off` sidecars, which vouch for parts that die
/// with them — the ones written before `since`. Top level only — that's
/// where uploads stage — so it stays cheap at any blob-store size.
///
/// **The sliced door's own resume state is spared** (the hardening plan's
/// R9). Its `ingest_<hex>.part`/`.off` pair *is* the resume point of a
/// multi-gigabyte upload that a person expects to pick up where it left
/// off; reaping it at boot silently restarted them from zero. It is swept
/// only once it is older than the history window
/// ([`kurji::MEDIA_HISTORY_WINDOW_SECS`]) — long past any upload anybody
/// is still coming back to, and the same grace the blob GC keeps.
pub fn clean_parts(since: SystemTime) { clean_parts_in(&media_folder(), since) }
pub fn clean_parts_in(folder: &Path, since: SystemTime) {
	let Ok(entries) = std::fs::read_dir(folder) else {
		return;
	};
	let stale = since
		.checked_sub(Duration::from_secs(*kurji::MEDIA_HISTORY_WINDOW_SECS))
		.unwrap_or(SystemTime::UNIX_EPOCH);
	for entry in entries.flatten() {
		let name = entry.file_name();
		let Some(n) = name.to_str() else { continue };
		if !(n.ends_with(".part") || n.ends_with(".off")) {
			continue;
		}
		let cutoff = if is_resumable_slice(n) { stale } else { since };
		if !older_than(&entry, cutoff) {
			continue;
		}
		info!(
			"Removing leftover partial upload '{}'",
			name.to_string_lossy()
		);
		std::fs::remove_file(entry.path()).ok();
	}
}

/// Removes cache files that no media version references anymore
/// (orphans left by crashes, hash changes, ...) — the ones written
/// before `since`; a younger one is a conversion finishing right now.
///
/// **Both caches**: the conversions under [`cache_folder`] and the derived
/// artifacts under [`derived_folder`] (a record's f16 row, its transcript,
/// its listen excerpt). A loose file there is at this sweep's mercy by
/// design — a `.part` a crash left is nobody's version — so every durable
/// artifact must be *a version of its record*, which is what keeps it.
pub fn cache_sweep(db: &DB, since: SystemTime) {
	cache_sweep_in(&cache_folder(), db, since);
	cache_sweep_in(&kurji::derived_folder(), db, since);
}
pub fn cache_sweep_in(cache: &Path, db: &DB, since: SystemTime) {
	// Every filename any record still points at. A walk that broke
	// mid-way would leave live artifacts looking orphaned, and this
	// deletes files — so a partial one sweeps nothing.
	let mut referenced: HashSet<String> = HashSet::new();
	if let Err(e) = db.for_each_record(|m| {
		referenced.extend(
			m.versions
				.keys()
				.map(|v| VersionReference::from((m.id, v.clone())).filename_out()),
		);
	}) {
		log::error!("Couldn't read every record ({e}) — skipping the cache sweep.");
		return;
	}

	if let Ok(entries) = std::fs::read_dir(cache) {
		for entry in entries.flatten() {
			let name = entry.file_name();
			if let Some(name) = name.to_str()
				&& !referenced.contains(name)
				&& older_than(&entry, since)
			{
				info!("Removing orphaned cache file '{}'", name);
				std::fs::remove_file(entry.path()).ok();
			}
		}
	}
}

/// What the orphan sweep found: blobs in the store no record holds.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Orphans {
	pub found: u64,
	pub bytes: u64,
	pub swept: u64,
	pub swept_bytes: u64,
}

/// The blob GC's sweep (MEDIA-4): a blob in the fanout no record answers
/// for — not by its full `b3` in `by_hash`, and not by the legacy short
/// hash a `b3`-less record still carries ([`orphan_sweep_in`]) — is an
/// orphan. The way one
/// is made is a crash between a land and its add: the door's temp moved
/// into the store, the record never came, and nothing ever looked at the
/// fanout again — silent disk growth nobody could see.
///
/// An orphan is counted at once and collected only past the grace
/// window, [`MEDIA_HISTORY_WINDOW_SECS`] — docs/anchor.md's invariant,
/// GC's grace ≥ the history window, so *this sweep* never takes bytes a
/// within-window undo could still want; and, trivially, no in-flight
/// land (seconds old) is ever raced. Not the whole guard: a last-owner
/// delete releases bytes immediately, and what refuses an undo that would
/// name bytes nobody can answer for is `canon::undo`'s reachability
/// check (`blobs::fare`). `hosts/` names hold no bytes (they are provenance,
/// as the delete door already says), and a `tree/` name comes with a record
/// (`ingest::have` asks for bytes again until one exists). An empty index
/// is not a sweep, it's a lost spine: everything is counted, nothing is
/// removed. Leaf `.part`s (a `stage` copy that crashed) go with this
/// boot's sweep, like the top-level ones. The counts ride a vreji row,
/// `media_orphans` — found, bytes, swept, bytes freed, grace — so the
/// growth is seen.
pub fn orphan_sweep(db: &DB, since: SystemTime) -> Orphans {
	let grace = Duration::from_secs(*MEDIA_HISTORY_WINDOW_SECS);
	let cutoff = since.checked_sub(grace).unwrap_or(SystemTime::UNIX_EPOCH);
	let found = orphan_sweep_in(&blobs::dir(), db, since, cutoff);
	log_node("media_orphans", [
		found.found,
		found.bytes,
		found.swept,
		found.swept_bytes,
		grace.as_secs(),
	]);
	if found.found > 0 {
		info!(
			"{} orphaned blob(s) ({} bytes) in the store, {} past the grace window removed.",
			found.found, found.bytes, found.swept
		);
	}
	found
}
/// [`orphan_sweep`] over `store`: `.part`s from before `since` go, orphans
/// from before `cutoff` go — when the index holds anything at all.
///
/// **The quint fallback (Finding A).** A blob whose full name `by_hash`
/// doesn't hold is kept when some record still names its bytes by the
/// legacy short hash — a record whose own `b3` never landed. The blob's
/// name begins with that hash's eight bytes
/// ([`super::meta::digest_to_quint`]), so the match is exact: an original
/// is never swept as an orphan of a store that merely couldn't see its
/// record's full hash.
///
/// The walk that gathers those hashes removes files, so a partial one
/// sweeps no blob — the same rule [`cache_sweep_in`] follows.
pub fn orphan_sweep_in(
	store: &Path,
	db: &DB,
	since: SystemTime,
	cutoff: SystemTime,
) -> Orphans {
	let mut out = Orphans::default();
	let mut claimed: HashSet<Proquint<u64>> = HashSet::new();
	let mut whole = true;
	if db.unaddressed() > 0
		&& let Err(e) = db.for_each_record(|m| {
			if m.meta.b3().is_none() {
				claimed.insert(m.meta.hash());
			}
		}) {
		log::error!(
			"Couldn't read every record ({e}) — the orphan sweep will remove nothing."
		);
		whole = false;
	}
	// No records, blobs on disk: a spine that didn't load, not a store
	// full of leftovers. Count, say so, touch nothing. A record with no
	// `b3` still counts as a record — the spine is there.
	let collect = whole && db.record_count() > 0;
	let dirs = |path: &Path| {
		std::fs::read_dir(path)
			.into_iter()
			.flatten()
			.flatten()
			.filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
	};
	for leaf in dirs(store).flat_map(|d| dirs(&d.path())) {
		let Ok(entries) = std::fs::read_dir(leaf.path()) else {
			continue;
		};
		for entry in entries.flatten() {
			let name = entry.file_name();
			let Some(name) = name.to_str() else { continue };
			if name.ends_with(".part") {
				if older_than(&entry, since) {
					info!("Removing leftover partial blob '{name}'");
					std::fs::remove_file(entry.path()).ok();
				}
				continue;
			}
			// Anything that isn't a blob's name isn't this sweep's to judge
			let Ok(b3) = name.parse::<super::meta::BlobHash>() else {
				continue;
			};
			if db.by_hash.contains_key(&b3) || claimed.contains(&b3.quint()) {
				continue;
			}
			let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
			out.found += 1;
			out.bytes += size;
			if collect && older_than(&entry, cutoff) {
				info!("Removing orphaned blob '{name}' ({size} bytes)");
				if std::fs::remove_file(entry.path()).is_ok() {
					out.swept += 1;
					out.swept_bytes += size;
				}
			}
		}
	}
	if db.record_count() == 0 && out.found > 0 {
		log::error!(
			"{} blob(s) in the store and no records at all — is the spine where it should be? Nothing removed.",
			out.found
		);
	}
	out
}

/// Undoes yesterday's transient failures at load time. Both fixes cost at most
/// one retry per broken file per boot — bounded, and the alternative is
/// permanent poison.
fn heal(media: &mut Media) {
	// A disk-full or an OOM must not poison a version forever. A failed entry
	// has no file anyway, so dropping it re-plans the request from scratch.
	media.versions.retain(|_, info| info.error.is_none());

	// A failed probe is recorded as an empty one (kind Unknown), which
	// normalizes every constraint away — i.e. a transient ffprobe hiccup would
	// permanently downgrade a video to "serve the original raw". When the
	// recorded kind contradicts the mime type, forget it: the boot sweep
	// re-probes anything without a probe.
	if let Some(probe) = &media.meta.probe
		&& !probe.kind.agrees_with(&media.meta._type)
	{
		media.meta.probe = None;
	}

	// A camera raw measured by its preview — a DNG's IFD0, which the raster
	// reader took for the picture — or a raw never measured at all (a CR2
	// from before the tiff walk). Forgetting the probe sends it back to the
	// sweep, which measures the picture; and what was built from the
	// preview comes down, so thumbs and looks rebuild from the picture.
	if super::extract::is_camera_raw(&media.meta._type)
		&& let Some(probe) = &media.meta.probe
		&& (probe.kind == SourceKind::Raster
			|| (probe.kind == SourceKind::Raw && probe.dims().is_none()))
		&& let Some(m) = super::tiff::measure(&media.original_path())
		&& (m.raw() || probe.kind == SourceKind::Raw)
	{
		let preview_built = probe.kind == SourceKind::Raster;
		media.meta.probe = None;
		if preview_built {
			for key in media.versions.keys() {
				std::fs::remove_file(VersionReference::from((media.id, key.clone())).path_out())
					.ok();
			}
			media.versions.clear();
			info!(
				"{}: a raw measured by its preview — re-measuring, its versions dropped.",
				media.id
			);
		}
	}
}

/**
 * DB data that will acutally get stored on disk
 *
 * BTree containers on purpose: this is the export shape, and two exports
 * of the same state must be the same bytes — the seal's chunker
 * (`super::spine`) dedups on that. Same JSON, stable order; the hot
 * in-memory maps stay hashed.
 *
 * **`views` is read one entry at a time, and that is the whole reason
 * the read is spelled out by hand** ([`DBDataWire`]): a view this build
 * can't decode — a value shape no catch-all covers, not an unknown
 * filter type, which `Filter::Unknown` reads whole — is kept **verbatim**
 * in `unread_views` while every readable view stays in `views`, instead
 * of failing the whole parse. Where that parse bites is the boot road
 * (`serve`'s `db::spine::boot` → `common::spine::boot`'s recovery
 * ladder): a sealed pool head goes through this shape in
 * `seal::fold_pool_head`, where a decode error refuses the boot outright
 * — rather than falling through to the empty world, and rather than the
 * whole-box loss the deleted savefile rung used to risk on one bad view.
 * `adopt` writes what this read produced; it never re-parses it.
 * [`spine::views_bytes`]'s per-view salvage is the same rule at the store
 * blob.
 */
#[derive(Serialize, Default)]
pub struct DBData {
	pub(crate) allow_public_post: bool,
	pub(crate) media: Vec<Media>,
	pub(crate) by_owner: BTreeMap<String, BTreeSet<MediaId>>,
	/// Omitted while empty, so a db.json from before the registry existed
	/// round-trips unchanged.
	#[serde(skip_serializing_if = "BTreeMap::is_empty")]
	pub(crate) claims: BTreeMap<MediaId, BTreeSet<ClaimSource>>,
	/// The public-claim grants (`DB::public_sources`) — same courtesy.
	#[serde(skip_serializing_if = "BTreeSet::is_empty")]
	pub(crate) public_sources: BTreeSet<ClaimSource>,
	/// Same courtesy for the tree: nothing journaled, nothing written.
	#[serde(skip_serializing_if = "tree::Tree::is_empty")]
	pub(crate) tree: tree::Tree,
	/// The views (`docs/kurji.md`'s seam 2) — small and per-person, so
	/// they ride the savefile whole, same courtesy as `claims`.
	#[serde(skip_serializing_if = "BTreeMap::is_empty")]
	pub(crate) views: BTreeMap<super::views::ViewId, super::views::View>,
	/// The views this build couldn't read (`db::spine`'s per-view
	/// salvage) — id → their JSON, exactly as the blob held it. Carried
	/// whole, and carried *here*, because every road this shape travels
	/// ends in a whole-map blob write: an export, a checkpoint, a repair,
	/// a recovery-ladder import. A hole in any of them is a newer box's
	/// view erased by this one.
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub(crate) unread_views: BTreeMap<super::views::ViewId, serde_json::Value>,
	/// The runs' own state (`docs/ingest_status.md` §5) — `(owner, run)` →
	/// the plan its caller announced, the clocks the box heard from it, the
	/// end it announced and the receipt it left. Small and short-lived (two
	/// run windows, at most [`super::plans::MAX_RUN_STATES`] entries), so it
	/// rides the savefile whole, same courtesy as `views`. The wire field
	/// keeps the name the plan map landed under, and the type also reads the
	/// legacy flat `{run: state}` shape (`db::plans::RunStates`).
	#[serde(
		default,
		rename = "run_plans",
		skip_serializing_if = "super::plans::RunStates::is_empty"
	)]
	pub(crate) run_states: super::plans::RunStates,
	/// **The fold's ordering keys** — [`super::fold::Witness`], carried by a
	/// base so a tail can fold onto it ([`common::spine::Fold::fold_over`]).
	/// The fold's own output carries it; a savefile export and every row
	/// path leave it empty, so their spelling is unchanged, and a base
	/// written before this field existed reads as an empty one (which
	/// `fold_over` refuses rather than folds wrongly).
	#[serde(default, skip_serializing_if = "super::fold::Witness::is_empty")]
	pub(crate) witness: super::fold::Witness,
}

/// [`DBData`]'s wire — **one field per field of it, all ten spelled out**
/// (`FilterWire`/`ShapeWire`'s mirror, one shape up), and the read is by
/// hand for exactly one reason: `views` holds raw JSON values, so a view
/// this build can't decode is a value to salvage rather than an error
/// that costs the whole savefile ([`From<DBDataWire> for DBData`]).
///
/// **Nothing here may be omitted.** A mirror that forgets a field
/// silently drops that field's state on every load — this is the shape
/// the savefile, a checkpoint and a repair all travel — so the list is
/// written out in full on purpose, and an unknown *future* field is
/// ignored exactly as the derived read ignored it.
///
/// `#[serde(default)]` is [`DBData`]'s own courtesy, moved here with the
/// read: every field absent means `Default`, so `"{}"` still parses as
/// an empty world. The `rename` keeps a decode error naming `DBData`,
/// which is the name the ladder's log line has always carried.
#[derive(Deserialize, Default)]
#[serde(default, rename = "DBData")]
struct DBDataWire {
	allow_public_post: bool,
	media: Vec<Media>,
	by_owner: BTreeMap<String, BTreeSet<MediaId>>,
	claims: BTreeMap<MediaId, BTreeSet<ClaimSource>>,
	public_sources: BTreeSet<ClaimSource>,
	tree: tree::Tree,
	/// The one field whose type differs from [`DBData`]'s: raw JSON, so
	/// an undecodable view is a value this build keeps rather than a
	/// parse error that costs every other view too.
	views: BTreeMap<views::ViewId, serde_json::Value>,
	unread_views: BTreeMap<views::ViewId, serde_json::Value>,
	#[serde(rename = "run_plans")]
	run_states: super::plans::RunStates,
	witness: super::fold::Witness,
}

/// The salvage, per view — [`spine::views_from_bytes`]'s rule at the
/// savefile's own shape. Readable views into `views`; undecodable ones
/// **verbatim**, by id, into `unread_views`; a duplicated id settles the
/// way [`spine::views_bytes`] says (a readable view wins). The `error!`
/// names every id and its decode error, the same breath
/// `views_from_bytes` uses.
impl From<DBDataWire> for DBData {
	fn from(wire: DBDataWire) -> Self {
		let mut views = BTreeMap::new();
		let mut unread_views = wire.unread_views;
		let mut lost: Vec<String> = Vec::new();
		for (id, value) in wire.views {
			match serde_json::from_value::<views::View>(value.clone()) {
				Ok(view) => {
					// A view that reads wins for a duplicated id, wherever
					// the payload said it belonged.
					unread_views.remove(&id);
					views.insert(id, view);
				},
				Err(why) => {
					lost.push(format!("{id}: {why}"));
					unread_views.entry(id).or_insert(value);
				},
			}
		}
		if !lost.is_empty() {
			log::error!(
				"{} view(s) in the savefile didn't decode: {}. Kept them **verbatim**, \
				 by id — every road that restates this DBData puts them back.",
				lost.len(),
				lost.join("; ")
			);
		}
		DBData {
			allow_public_post: wire.allow_public_post,
			media: wire.media,
			by_owner: wire.by_owner,
			claims: wire.claims,
			public_sources: wire.public_sources,
			tree: wire.tree,
			views,
			unread_views,
			run_states: wire.run_states,
			witness: wire.witness,
		}
	}
}

impl<'de> Deserialize<'de> for DBData {
	fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
		Ok(DBDataWire::deserialize(d)?.into())
	}
}

/// A [`DB`] under construction, fed one row at a time (docs/ram.md, K3).
///
/// **The one place a load derives an index.** Boot used to go
/// `spine.export()` → [`DBData`] → `From<DBData>`, which held the whole
/// corpus twice — once as a `Vec<Media>` nobody kept and once as the map
/// that survives. `db::spine::load` now feeds redb's rows straight in
/// here, and `From<DBData>` (the recovery ladder, `adopt`, the tests —
/// paths that start from owned data anyway) feeds the same methods. Two
/// callers, one derivation: the boot path and the savefile path can't
/// drift apart, because there is nothing to drift.
///
/// `a_streamed_load_is_the_buffered_one` is the pin.
///
/// **A load no longer keeps the records** (docs/ram.md, K5). What comes
/// out of here is the box's indexes and its id set; the records
/// themselves are read back on demand ([`DB::get`]) and held in the
/// bounded cache. So a boot's resident cost is the indexes, not the
/// corpus — which is the whole of the rule this lane is named for — and
/// the work that used to happen for everybody at boot happens for one
/// person's records the first time somebody looks at them.
///
/// **Order matters in exactly one place:** every [`DBBuild::record`]
/// comes before any [`DBBuild::own`]. An ownership needs its record's
/// date for the timeline index and its existence for the ownership
/// index, so an id whose record hasn't landed yet is dropped — which is
/// also what a savefile naming a record it doesn't carry deserves. Both
/// callers scan records first.
#[derive(Default)]
pub(super) struct DBBuild {
	/// Keep the records themselves, or only their ids?
	///
	/// **`false` for the spine's load**, where every record can be read
	/// back off its row and a boot has no reason to hold the corpus.
	/// **`true` for `From<DBData>`**, where there are no rows yet: the
	/// recovery ladder's DB *is* the truth until `adopt` writes it into
	/// a fresh spine, so dropping a record there would lose it.
	retain: bool,
	media: HashMap<MediaId, LockedAtomic<Media>>,
	ids: std::collections::HashSet<MediaId>,
	/// `id → its capture time`, for the dated records only — the one
	/// fact the owners scan needs back from a record it no longer holds.
	/// Transient: it dies with the build.
	dated: HashMap<MediaId, i64>,
	owner_ids: HashMap<String, BTreeSet<MediaId>>,
	by_hash: HashMap<super::meta::BlobHash, Tenancy>,
	claims: HashMap<MediaId, BTreeSet<ClaimSource>>,
	by_claim: HashMap<ClaimSource, BTreeSet<MediaId>>,
	by_taken: HashMap<String, BTreeSet<(i64, MediaId)>>,
	conversion_bytes: u64,
}

impl DBBuild {
	/// One record, healed and indexed, then **dropped**. The cache
	/// budget's running total and the one-shot stamp of
	/// `VersionInfo::policy` for rows written before the field existed
	/// (the hardening plan's P1) both happen through [`hydrate`], the
	/// same door a later fill goes through — so every load computes them
	/// the same way, and so does every record read back afterwards.
	pub(super) fn record(&mut self, mut media: Media) {
		self.conversion_bytes += hydrate(&mut media);
		// One row per blob; twins from history count as tenants, so
		// whichever goes first knows not to take the file. Fed in row
		// order rather than off a `HashMap` walk, so which record a
		// shared blob answers with is the same on every boot — the same
		// trap K2 took out of the export, one index over.
		if let Some(b3) = media.meta.b3() {
			index_tenant(&mut self.by_hash, b3, media.id);
		}
		if let Some(t) = media.taken {
			self.dated.insert(media.id, t.ts);
		}
		self.ids.insert(media.id);
		if self.retain {
			self.media.insert(media.id, Arc::new(RwLock::new(media)));
		}
	}

	/// One ownership row. The timeline's index rides the same fact, so
	/// it's stated here rather than walked back out afterwards.
	///
	/// An id whose record didn't land is dropped — the savefile named a
	/// record it doesn't carry, and an ownership of nothing is not an
	/// ownership. A *name* with no surviving id therefore doesn't appear
	/// at all, which is what the spine's `owners` table says too: there
	/// is no row for someone who holds nothing.
	pub(super) fn own(&mut self, owner: &str, id: MediaId) {
		if !self.ids.contains(&id) {
			return;
		}
		self
			.owner_ids
			.entry(owner.to_owned())
			.or_default()
			.insert(id);
		if let Some(ts) = self.dated.get(&id) {
			self
				.by_taken
				.entry(owner.to_owned())
				.or_default()
				.insert((*ts, id));
		}
	}

	/// One claim row. The reverse index is derived, so only `claims` is
	/// persisted.
	pub(super) fn claim(&mut self, id: MediaId, sources: BTreeSet<ClaimSource>) {
		for source in &sources {
			self.by_claim.entry(source.clone()).or_default().insert(id);
		}
		self.claims.insert(id, sources);
	}

	/// The rows are in; the rest is what the caller read whole.
	///
	/// No pre-warm at load (`docs/kurji.md`'s seam 1: conversion is
	/// demand-driven) — a boot mints zero conversions;
	/// `socket::prewarm_page` is the only door that queues one, on a
	/// view's or a mount's say-so.
	pub(super) fn finish(
		self,
		allow_public_post: bool,
		public_sources: BTreeSet<ClaimSource>,
		tree: tree::Tree,
		views: HashMap<views::ViewId, views::View>,
		unread_views: UnreadViews,
		run_states: super::plans::RunStates,
	) -> DB {
		DB {
			allow_public_post,
			media: cache::MediaCache::holding(self.ids, self.media),
			owner_ids: self.owner_ids,
			by_hash: self.by_hash,
			claims: self.claims,
			by_claim: self.by_claim,
			public_sources,
			by_taken: self.by_taken,
			tree,
			views,
			unread_views,
			run_states,
			run_states_flushed: 0,
			task_queue: Default::default(),
			derive_in_flight: false,
			queued: Default::default(),
			task_wake: Default::default(),
			hits: Default::default(),
			conversion_bytes: self.conversion_bytes.into(),
			evict_last: Default::default(),
			spine: None,
		}
	}
}

/**
 * Creates a base implementation of RAM data from what was saved
 *
 * The recovery ladder's shape: owned data in, a DB out. It reaches the
 * final maps through [`DBBuild`], the same door `db::spine::load` feeds
 * a row at a time — so "the savefile path and the boot path build the
 * same DB" is true by construction rather than by inspection.
 */
impl From<DBData> for DB {
	fn from(data: DBData) -> Self {
		// Owned data with no spine behind it: the records stay, because
		// there is nothing to read them back from (see `DBBuild::retain`).
		let mut build = DBBuild {
			retain: true,
			..Default::default()
		};
		for media in data.media {
			build.record(media);
		}
		for (owner, ids) in data.by_owner {
			for id in ids {
				build.own(&owner, id);
			}
		}
		for (id, sources) in data.claims {
			build.claim(id, sources);
		}
		build.finish(
			data.allow_public_post,
			data.public_sources,
			data.tree,
			data.views.into_iter().collect(),
			data.unread_views,
			data.run_states,
		)
	}
}

/// The version an empty request resolves to for this media, if any —
/// [`DEFAULT_VERSION`]'s own longest-criteria lookup.
///
/// Most specific criteria wins: with both the family `audio` and a
/// container's own line present, a `find_map` over the HashMap would pick
/// nondeterministically. A free function, not a `DB` method, because the
/// pure policy helpers ([`policy_keys`], `socket::prewarm_page`) ask it
/// without a door's worth of state behind them.
pub(crate) fn default_version_of(media: &Media) -> Option<VersionString> {
	DEFAULT_VERSION
		.iter()
		.filter(|(criteria, _)| criteria.matches(media))
		.max_by_key(|(criteria, _)| criteria.specificity())
		.map(|(_, version)| version.to_owned())
}

/// The version keys this media's *own* policy resolves to — its default
/// and its pre-warm rungs ([`DEFAULT_VERSION`], [`INITIAL_VERSIONS`]),
/// run through the planner because a stored default (`c_v=h264&…`) and
/// the key it actually builds (fully specified) aren't the same string.
///
/// The default is the *longest-criteria* one ([`default_version_of`]), not
/// every matching family row: an mp3's `""` beats the family `audio`
/// transcode it would otherwise protect — a build that record's own policy
/// never serves, and would keep alive against eviction for nothing.
///
/// The 2–4 `plan::plan` round trips in here are the ones the hardening
/// plan's P1 took out of eviction's inner loop: this is asked **once per
/// written row** now ([`DB::record_version`]) and once per record at boot
/// ([`stamp_policy`]), never per record per completed conversion.
fn policy_keys(media: &Media) -> HashSet<VersionString> {
	#[cfg(test)]
	test_counters::bump(&test_counters::PLANNER);
	default_version_of(media)
		.into_iter()
		.chain(
			INITIAL_VERSIONS
				.iter()
				.filter(|(criteria, _)| criteria.matches(media))
				.flat_map(|(_, queries)| queries.iter().map(|q| q.version.clone())),
		)
		.filter_map(|raw| {
			let request = raw.to_version().ok()?;
			match plan::plan(&media.meta, &request, &media.versions) {
				Plan::ServeExisting(key) => Some(key),
				Plan::Remux(v) | Plan::Transcode(v) => Some((&v).into()),
				Plan::ServeOriginal | Plan::Invalid(_) => None,
			}
		})
		.collect()
}

/// A row, turned into the record a load would have held: [`heal`]'s
/// repairs and the one-shot stamp of [`VersionInfo::policy`] for rows
/// written before the field existed (the hardening plan's P1). Answers
/// this record's version bytes, the cache budget's running total.
///
/// **The one place a stored row becomes a live record** (docs/ram.md,
/// K5). It used to happen only at boot, inside [`DBBuild::record`];
/// with the record map a bounded cache, a row also becomes a record on
/// a miss and on a whole-corpus walk, and all three have to mean the
/// same thing — a row that heals one way at boot and another way on a
/// fill is a record that changes when it falls out of memory.
///
/// Idempotent, and free for a record with no versions.
fn hydrate(media: &mut Media) -> u64 {
	heal(media);
	if media.versions.is_empty() {
		return 0;
	}
	stamp_policy(media);
	media.versions.values().map(|v| v.meta.size).sum()
}

/// Stamps [`VersionInfo::policy`] on every one of this record's own
/// policy keys — the boot pass behind the field's `#[serde(default)]`
/// (the hardening plan's P1).
///
/// Same static tables the write-time stamp reads
/// ([`DB::protected_keys`]), so a row loaded from before the field lands
/// exactly where a row written after it would. Idempotent, and free for a
/// record with no versions — the caller skips those.
fn stamp_policy(media: &mut Media) {
	for key in policy_keys(media) {
		if let Some(info) = media.versions.get_mut(&key) {
			info.policy = true;
		}
	}
}
/**
 * The owned conversion — `adopt`'s first-boot import and the tests.
 *
 * **The one thing that still turns a `DB` into `DBData`** (docs/ram.md,
 * D2). `Serialize for DB` and its borrowing mirror `DBDataRef` are gone:
 * after K1 the production byte-producer is `KurjiSchema::export_writer`
 * alone, which writes those bytes straight off the rows, and a second
 * implementation of a **pool address** is exactly the kind of thing that
 * drifts without anything failing. What is left reads the rows too.
 *
 * `adopt` keeps it because it genuinely wants ownership: it is handed a
 * spine-less DB the ladder just built and has to write every row of it
 * into a fresh spine in one transaction. The tests keep it for the same
 * reason — they hold a DB and want its state as a value.
 *
 * **`media` is in id order** (docs/ram.md, K2, and now for free): the
 * rows are, and this walks them. It used to be a `HashMap` walk, so two
 * exports of one state disagreed on record order — bytes that reorder
 * re-address every CDC chunk after the first difference, which is dedup
 * silently going to zero. Everything else here already collects into a
 * `BTree*`, which sorts for free.
 */
impl From<&DB> for DBData {
	fn from(db: &DB) -> Self {
		let mut media: Vec<Media> = vec![];
		db.for_each_record_lossy(|m| media.push(m.clone()));
		media.sort_unstable_by_key(|m| m.id);
		Self {
			allow_public_post: db.allow_public_post,
			media,
			by_owner: db
				.owner_ids
				.iter()
				.map(|(owner, ids)| (owner.to_owned(), ids.clone()))
				.collect(),
			claims: db.claims.iter().map(|(id, s)| (*id, s.clone())).collect(),
			public_sources: db.public_sources.clone(),
			tree: db.tree.clone(),
			views: db.views.iter().map(|(id, v)| (*id, v.clone())).collect(),
			unread_views: db.unread_views.clone(),
			run_states: db.run_states.clone(),
			// A live `DB`'s state is rows, not a fold: no ordering keys.
			witness: Default::default(),
		}
	}
}

impl<'de> Deserialize<'de> for DB {
	fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
	where
		D: serde::Deserializer<'de>,
	{
		DBData::deserialize(deserializer).map(Self::from)
	}
}

#[cfg(test)]
mod test {
	use kurji::test_env;

	use super::*;
	use crate::db::{
		VersionInfo,
		meta::{BlobHash, FileMeta, hash_stable},
		probe::SourceKind,
		task::Task,
	};

	// Every test in here can reach [`crate::media_folder`] or
	// [`crate::cache_folder`], directly or through one of `DB`'s path
	// helpers. Both are the box's home plus a name, and a test's home is its
	// own process's (`common::test_env::own_home`), so `test_env::init()` goes
	// first in every one of them, reading or writing — a cell that skipped it
	// would be writing into whatever home the shell exported.

	/// A media with real content-derived metadata (hash, size), like an upload would produce
	fn test_media(id: u64, data: &Vec<u8>) -> Media {
		Media {
			id: id.into(),
			meta: FileMeta::from(data),
			..Default::default()
		}
	}

	/// A record from before the blob store: only the legacy short hash, no
	/// `b3` — the shape a savefile import whose flat original was gone
	/// leaves behind.
	fn legacy_media(id: u64, data: &[u8]) -> Media {
		serde_json::from_value(serde_json::json!({
			"id": MediaId::from(id).to_quint(),
			"meta": { "hash": hash_stable(data).to_quint(), "size": data.len() },
		}))
		.unwrap()
	}

	#[test]
	fn ownership_and_delete() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![1u8, 2, 3];
		let id = db.add(test_media(1, &data), "alice".into()).rlock().id;

		assert!(db.is_owner(id, "alice"));
		assert!(!db.is_owner(id, "mallory"));
		assert!(!db.is_owner(id, ""));

		// Non-owner can't delete
		assert!(matches!(db.del(id, "mallory"), Err(DbError::AuthError)));
		assert!(db.get(id).is_some());

		// Unknown media is NotFound
		assert!(matches!(
			db.del(2u64.into(), "alice"),
			Err(DbError::NotFound)
		));

		// Owner deletes: sole owner, so media is fully removed
		assert!(matches!(db.del(id, "alice"), Ok(Some(_))));
		assert!(db.get(id).is_none());
		assert!(db.get_all("alice").is_empty());
	}

	/// **A refusal leaves the record where it was** (docs/ram.md, D3).
	///
	/// `patch` used to write the new name into memory and *then* check
	/// whether the record was allowed to be shared. Refusing after that
	/// left the rename in RAM on no row and in no journal, so the person
	/// saw a name their box had never agreed to, until a reboot quietly
	/// took it back. The whole outcome is decided before anything moves
	/// now, so there is nothing to undo.
	#[test]
	fn a_refused_share_doesnt_rename_the_record_anyway() {
		test_env::init();
		let mut db = DB::default();
		let mut media = test_media(1, &vec![4u8, 5, 6]);
		media.name = "before.png".into();
		// In the attic: no hand put it out, so it can't be shared
		media.counted = false;
		let id = db.add(media, "alice".into()).rlock().id;

		let refused = db.patch(id, Some("after.png".into()), Some(true), None, "alice");
		assert!(
			matches!(refused, Err(DbError::Refused(_))),
			"sharing an attic record is refused"
		);
		let held = db.get(id).unwrap();
		assert_eq!(
			held.rlock().name,
			"before.png",
			"the refused patch renamed the record anyway"
		);
		assert!(!held.rlock().shared);
	}

	/// **A derived artifact is a version like any other**: the cache
	/// counts its bytes and its budget can take it. This is the half that
	/// made a fresh large transcript the first victim of nothing — nothing
	/// in the accounting could see a loose file.
	#[test]
	fn a_derived_artifact_is_counted_and_evicted() {
		test_env::init();
		let mut db = DB::default();
		let id = db
			.add(test_media(7, &vec![7u8, 7, 7]), "alice".into())
			.rlock()
			.id;
		let key = VersionString::derived("embed", "a-model");
		assert!(
			db.record_derived(id, key.clone(), 512, "application/octet-stream")
				.is_empty(),
			"adding one row evicts nothing"
		);
		assert_eq!(db.conversion_bytes(), 512, "the artifact's bytes count");
		assert_eq!(
			db.get(id).unwrap().rlock().versions.len(),
			1,
			"the row is a version of the record"
		);

		// A one-byte budget cannot keep it: the row goes and the caller is
		// handed its file to unlink.
		let evicted = db.evict_over_budget(1);
		assert_eq!(
			evicted,
			vec![VersionReference::from((id, key.clone())).path_out()],
			"the artifact is the eviction's own answer"
		);
		assert!(
			!db.get(id).unwrap().rlock().versions.contains_key(&key),
			"the row is gone"
		);
		assert_eq!(db.conversion_bytes(), 0, "and so are its bytes");
		assert_eq!(db.conversion_bytes(), db.conversion_bytes_recount());
	}

	/// **An orphan takes everything it accounted for with it** (docs/
	/// ram.md, D3).
	///
	/// There were three spellings of "this record is gone": `del_named`,
	/// `set_claims`'s orphan collection, and the op-log's `MediaDel`
	/// replaying either of them. Each maintained a different subset —
	/// the orphan collection never took the record's artifacts off the
	/// cache budget's running total, and the replay never did either, so
	/// a box that folded a pool head booted believing it was closer to
	/// its budget than it was and evicted thumbnails for nothing.
	///
	/// One implementation now: all three are `apply(Op::MediaDel)`.
	#[test]
	fn a_collected_orphan_leaves_nothing_of_itself_behind() {
		test_env::init();
		let mut db = DB::default();
		let mut media = test_media(1, &vec![9u8, 9, 9]);
		media.taken = Some(taken::Taken {
			ts: 1_700_000_000,
			confidence: taken::Confidence::Told,
		});
		let id = db.add(media, "alice".into()).rlock().id;
		let mut artifact = VersionInfo::default();
		artifact.meta.size = 4096;
		db.record_version(id, "type=image/webp".into(), artifact);
		db.set_claims(claim("note1"), [id].into());
		assert_eq!(db.conversion_bytes(), 4096);
		assert_eq!(db.dated_desc("alice", None).count(), 1);

		// alice lets go; the claim is the only reason it still exists
		db.del(id, "alice").unwrap();
		assert!(db.get(id).is_some(), "the claim keeps it alive");

		// …and now the claim does too: nothing is left, so the record goes
		let removed = db.set_claims(claim("note1"), Default::default());
		assert_eq!(removed.len(), 1, "the orphan was collected");
		assert!(db.get(id).is_none());
		assert_eq!(
			db.conversion_bytes(),
			0,
			"its artifacts still count against the cache budget"
		);
		assert_eq!(db.conversion_bytes(), db.conversion_bytes_recount());
		assert_eq!(
			db.dated_desc("alice", None).count(),
			0,
			"…and nothing else is left pointing at it either"
		);
	}

	#[test]
	fn a_deleted_record_loses_its_tree_names_and_keeps_its_hosts_ones() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![7u8, 8, 9];
		let b3 = FileMeta::from(&data).b3().unwrap();
		db.add(test_media(1, &data), "alice".into());
		let stat = tree::Stat {
			kind: tree::EntryKind::File,
			blob: Some(b3),
			size: 3,
			mtime: 1,
			pool: None,
		};
		{
			let tree = db.tree_mut();
			let laptop = tree
				.ensure_path(tree::Tree::root(), ["hosts", "laptop"], "alice")
				.unwrap();
			let videos = tree
				.ensure_path(tree::Tree::root(), ["tree", "videos"], "alice")
				.unwrap();
			let year = tree.ensure_path(videos, ["2026"], "alice").unwrap();
			tree.upsert(laptop, "clip.mp4", stat, "alice").unwrap();
			tree.upsert(year, "clip.mp4", stat, "alice").unwrap();
			tree.upsert(year, "copy.mp4", stat, "alice").unwrap();
			// Something else keeps videos/ alive
			let other = FileMeta::from(&vec![1u8]).b3().unwrap();
			tree
				.upsert(
					videos,
					"keep.mp4",
					tree::Stat {
						blob: Some(other),
						..stat
					},
					"alice",
				)
				.unwrap();
		}
		let mut gone = db.unfile(&b3);
		gone.sort();
		assert_eq!(gone, [
			"tree/videos/2026/",
			"tree/videos/2026/clip.mp4",
			"tree/videos/2026/copy.mp4"
		]);
		let tree = db.tree();
		let root = tree::Tree::root();
		let hosts = tree.lookup(root, "hosts").unwrap();
		let laptop = tree.lookup(hosts, "laptop").unwrap();
		assert!(
			tree.lookup(laptop, "clip.mp4").is_some(),
			"provenance stays"
		);
		let canonical = tree.lookup(root, "tree").unwrap();
		let videos = tree.lookup(canonical, "videos").unwrap();
		assert!(
			tree.lookup(videos, "2026").is_none(),
			"the emptied folder went with its last file"
		);
		assert!(
			tree.lookup(videos, "keep.mp4").is_some(),
			"a folder still holding something stays"
		);
		assert!(db.unfile(&b3).is_empty(), "nothing left to unfile");
	}

	/// D8: the unfiling happens **inside** the delete, not after it in the
	/// door. A record's last owner deleting it takes its `tree/` names
	/// with it, in the same guarded mutation that removes the record —
	/// and the names stay when another record still holds the bytes.
	#[test]
	fn a_delete_takes_the_tree_names_with_it() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![41u8, 42, 43];
		let b3 = FileMeta::from(&data).b3().unwrap();
		db.add(test_media(41, &data), "alice".into());
		db.add_owner(41u64.into(), "bob".into());
		let stat = tree::Stat {
			kind: tree::EntryKind::File,
			blob: Some(b3),
			size: 3,
			mtime: 1,
			pool: None,
		};
		{
			let tree = db.tree_mut();
			let laptop = tree
				.ensure_path(tree::Tree::root(), ["hosts", "laptop"], "alice")
				.unwrap();
			let year = tree
				.ensure_path(tree::Tree::root(), ["tree", "2026"], "alice")
				.unwrap();
			tree.upsert(laptop, "clip.mp4", stat, "alice").unwrap();
			tree.upsert(year, "clip.mp4", stat, "alice").unwrap();
		}

		// One of two owners leaves: the bytes stay, so the names do
		let (media, unfiled) = db.del_named(41u64.into(), "alice").unwrap();
		assert!(media.is_none(), "bob still owns it");
		assert!(
			unfiled.is_empty(),
			"names point at bytes, and the bytes stay"
		);
		let canonical = db.tree().lookup(tree::Tree::root(), "tree").unwrap();
		assert!(db.tree().lookup(canonical, "2026").is_some());

		// The last owner leaves: the bytes go, and the names with them
		let (media, mut unfiled) = db.del_named(41u64.into(), "bob").unwrap();
		assert!(media.is_some(), "the record went");
		unfiled.sort();
		assert_eq!(unfiled, ["tree/2026/", "tree/2026/clip.mp4"]);
		assert!(
			db.tree().lookup(canonical, "2026").is_none(),
			"the emptied folder went with its last file"
		);
		let hosts = db.tree().lookup(tree::Tree::root(), "hosts").unwrap();
		let laptop = db.tree().lookup(hosts, "laptop").unwrap();
		assert!(
			db.tree().lookup(laptop, "clip.mp4").is_some(),
			"provenance stays"
		);
		assert!(
			db.tree_mut().take_dirt().is_empty(),
			"the tree ops rode the delete's own commit"
		);
	}

	/// D8's boot half: a delete that crashed between its commit and the
	/// door's unfiling left a `tree/` name pointing at nothing. One pass
	/// takes those off — and leaves alone any name whose bytes are still
	/// in the store, whatever the records say.
	#[test]
	fn boot_reconciles_tree_names_that_point_at_nothing() {
		test_env::init();
		let mut db = DB::default();
		let gone = FileMeta::from(&vec![51u8, 52]).b3().unwrap();
		let here = FileMeta::from(&vec![53u8, 54]).b3().unwrap();
		let kept = blobs::path(&here);
		std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
		std::fs::write(&kept, [53u8, 54]).unwrap();
		let stat = |b3| tree::Stat {
			kind: tree::EntryKind::File,
			blob: Some(b3),
			size: 2,
			mtime: 1,
			pool: None,
		};
		{
			let tree = db.tree_mut();
			let canonical = tree
				.ensure_path(tree::Tree::root(), ["tree", "old"], "alice")
				.unwrap();
			let laptop = tree
				.ensure_path(tree::Tree::root(), ["hosts", "laptop"], "alice")
				.unwrap();
			tree
				.upsert(canonical, "stranded.bin", stat(gone), "alice")
				.unwrap();
			tree
				.upsert(canonical, "still_here.bin", stat(here), "alice")
				.unwrap();
			tree
				.upsert(laptop, "stranded.bin", stat(gone), "alice")
				.unwrap();
		}
		db.tree_mut().take_dirt();

		assert_eq!(db.reconcile_tree(), 1, "one name pointed at nothing");
		let canonical = db.tree().lookup(tree::Tree::root(), "tree").unwrap();
		let old = db.tree().lookup(canonical, "old").unwrap();
		assert!(db.tree().lookup(old, "stranded.bin").is_none());
		assert!(
			db.tree().lookup(old, "still_here.bin").is_some(),
			"bytes in the store keep their name, record or no record"
		);
		let hosts = db.tree().lookup(tree::Tree::root(), "hosts").unwrap();
		let laptop = db.tree().lookup(hosts, "laptop").unwrap();
		assert!(
			db.tree().lookup(laptop, "stranded.bin").is_some(),
			"provenance is not a claim that the bytes are here"
		);
		assert!(
			!db.tree_mut().take_dirt().is_empty(),
			"journaled, so the tree's undo can put it back with the bytes"
		);
		assert_eq!(db.reconcile_tree(), 0, "nothing left to reconcile");
	}

	#[test]
	fn dedup_and_multi_owner() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![4u8, 5, 6];
		// Dedup is by the full blake3 (M0b) — the quint is a filename
		// alphabet, not an index key
		let hash = FileMeta::from(&data).b3().unwrap();

		let id = db.add(test_media(1, &data), "alice".into()).rlock().id;

		// An upload of identical content finds the existing media
		let existing = db.get_by_hash(&hash).expect("hash should be indexed");
		assert_eq!(existing.rlock().id, id);

		// The second uploader becomes an additional owner of the same media
		db.add_owner(id, "bob".into());
		assert!(db.is_owner(id, "bob"));

		// Adding the same owner twice doesn't duplicate the entry
		db.add_owner(id, "bob".into());
		assert_eq!(db.get_all("bob").len(), 1);

		// One owner deleting keeps the media alive for the other
		assert!(matches!(db.del(id, "alice"), Ok(None)));
		assert!(db.get(id).is_some());
		assert!(db.get_by_hash(&hash).is_some());
		assert!(!db.is_owner(id, "alice"));

		// Last owner deleting removes the media and its hash index
		assert!(matches!(db.del(id, "bob"), Ok(Some(_))));
		assert!(db.get(id).is_none());
		assert!(db.get_by_hash(&hash).is_none());

		// A record that predates the store (no `b3`) is dedup-invisible
		// until the boot migration teaches it its full hash — it must never
		// squat in the index under a default key
		let legacy: Media = serde_json::from_value(serde_json::json!({
			"id": MediaId::from(9u64).to_quint(),
			"meta": { "hash": hash_stable(&data).to_quint(), "size": data.len() },
		}))
		.unwrap();
		assert!(legacy.meta.b3().is_none());
		db.add(legacy, "alice".into());
		assert!(
			db.get_by_hash(&hash).is_none(),
			"no full hash, no index row"
		);
	}

	/// MEDIA-1's first half: two doors miss the same `get_by_hash` (the
	/// check is under a read guard, the add seconds of awaits later) and
	/// both reach `add` with a fresh id for one blob. The add under the
	/// write lock is the check — the second joins the first as an owner.
	#[test]
	fn a_second_record_for_known_bytes_joins_the_first() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![10u8, 20, 30];
		let b3 = FileMeta::from(&data).b3().unwrap();
		let first = db.add(test_media(1, &data), "alice".into()).rlock().id;

		let mut twin = test_media(2, &data);
		twin.name = "sunset.jpg".into();
		let second = db.add(twin, "bob".into()).rlock().id;
		assert_eq!(
			second, first,
			"the insert answers with the record that already holds these bytes"
		);
		assert!(db.get(2u64.into()).is_none(), "one blob, one record");
		assert!(db.is_owner(first, "alice"));
		assert!(db.is_owner(first, "bob"), "the joiner became an owner");
		assert_eq!(db.get_by_hash(&b3).unwrap().rlock().id, first);
		// An empty name fills from the joiner, like the doors' fast path…
		assert_eq!(db.get(first).unwrap().rlock().name, "sunset.jpg");
		// …and a name an owner set is never overwritten
		let mut third = test_media(3, &data);
		third.name = "IMG_0001.jpg".into();
		db.add(third, "carol".into());
		assert_eq!(db.get(first).unwrap().rlock().name, "sunset.jpg");

		// One owner leaving keeps the record; the last takes it
		assert!(matches!(db.del(first, "bob"), Ok(None)));
		assert!(matches!(db.del(first, "carol"), Ok(None)));
		assert!(matches!(db.del(first, "alice"), Ok(Some(_))));
		assert!(db.get_by_hash(&b3).is_none());
	}

	/// MEDIA-1's second half: two records for one blob can still exist —
	/// a journal from before the add checked under the lock, a legacy
	/// original that hashed to bytes already on record — and the index
	/// must count them, so a delete never forgets the survivor.
	#[test]
	fn deleting_one_tenant_of_a_shared_blob_keeps_the_index_for_the_other() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![40u8, 50, 60];
		let b3 = FileMeta::from(&data).b3().unwrap();
		let a = db.add(test_media(1, &data), "alice".into()).rlock().id;
		// The twin arrives the way history does: replayed, not added
		db.apply(&Op::MediaAdd {
			media: Box::new(test_media(2, &data)),
			owner: "bob".into(),
		});
		let b = MediaId::from(2u64);
		assert!(db.get(b).is_some(), "replay reproduces the writer's state");

		// Whichever tenant goes first, the bytes still have a record
		assert!(matches!(db.del(a, "alice"), Ok(Some(_))));
		assert_eq!(
			db.get_by_hash(&b3).map(|m| m.rlock().id),
			Some(b),
			"the survivor answers for the hash"
		);
		// A third upload of the same bytes now joins the survivor
		let joined = db.add(test_media(3, &data), "carol".into()).rlock().id;
		assert_eq!(joined, b);
		assert!(matches!(db.del(b, "carol"), Ok(None)));
		assert!(matches!(db.del(b, "bob"), Ok(Some(_))));
		assert!(
			db.get_by_hash(&b3).is_none(),
			"the last tenant took the row"
		);

		// The same through the replay door: a journaled delete of one
		// tenant leaves the other indexed
		let a = db.add(test_media(4, &data), "alice".into()).rlock().id;
		db.apply(&Op::MediaAdd {
			media: Box::new(test_media(5, &data)),
			owner: "bob".into(),
		});
		db.apply(&Op::MediaDel { id: a });
		assert_eq!(
			db.get_by_hash(&b3).map(|m| m.rlock().id),
			Some(MediaId::from(5u64))
		);
		db.apply(&Op::MediaDel { id: 5u64.into() });
		assert!(db.get_by_hash(&b3).is_none());
	}

	/// MEDIA-1b's unlink: the tenant check and the file's removal are one
	/// step under the guard. Held bytes stay whoever asks; unheld ones go.
	/// This is the pool-less lane; a held blob every holder can
	/// re-materialize is the cache lane below (S3).
	#[test]
	fn a_blob_is_released_only_when_no_record_holds_it() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![80u8, 81, 82];
		let b3 = FileMeta::from(&data).b3().unwrap();
		let path = blobs::path(&b3);
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, &data).unwrap();
		let id = db.add(test_media(1, &data), "alice".into()).rlock().id;

		assert_eq!(db.release_blob(&b3, None), Ok(false), "held: nothing moves");
		assert!(path.exists());
		assert!(matches!(db.del(id, "alice"), Ok(Some(_))));
		assert_eq!(db.release_blob(&b3, None), Ok(true), "the last tenant left");
		assert!(!path.exists());
		assert_eq!(
			db.release_blob(&b3, None),
			Ok(true),
			"already gone is the outcome asked for, not a fault"
		);
	}

	/// **S3's eviction.** A blob every holder can re-materialize — each
	/// record naming a sealed address the pool still has — may leave the
	/// store while a live record names it, because that record can bring it
	/// back ([`blobs::materialize`]). One twin that can't name an address
	/// keeps the store's copy: it is that record's durable home. The
	/// verifying pass reads the deliberate absence as a cache miss, not a
	/// loss.
	#[test]
	fn a_pool_backed_blob_can_be_evicted_while_a_live_record_names_it() {
		test_env::init();
		let mut db = DB::default();
		let dir = test_env::TmpDir::new("kurji", "evict");
		let pool = Pool::open_at(
			dir.join("pool"),
			&dir.join("keys/family.k"),
			&dir.join("keys/node.k"),
		)
		.unwrap();
		let data = vec![97u8, 98, 99];
		let b3 = FileMeta::from(&data).b3().unwrap();
		// A real seal, so the pool question is answered by the same store
		// check `fare` asks before a restore.
		let spool = dir.join("spool.part");
		std::fs::write(&spool, &data).unwrap();
		let (address, _) = blobs::seal_spool(&pool, &spool).unwrap();
		let store_path = blobs::path(&b3);
		std::fs::create_dir_all(store_path.parent().unwrap()).unwrap();
		std::fs::write(&store_path, &data).unwrap();

		// The first record sealed its bytes; the second is history's twin,
		// replayed, and hasn't learned the address yet.
		let mut first = test_media(1, &data);
		first.meta.set_pool(address);
		let a = db.add(first, "alice".into()).rlock().id;
		db.apply(&Op::MediaAdd {
			media: Box::new(test_media(2, &data)),
			owner: "bob".into(),
		});
		let b = MediaId::from(2u64);

		assert!(
			db.evictable(std::slice::from_ref(&b3), Some(&pool))
				.is_empty(),
			"one pool-less twin makes the store's copy its durable home"
		);
		assert_eq!(
			db.release_blob(&b3, Some(&pool)),
			Ok(false),
			"held: nothing moves while a holder can't answer for the bytes"
		);
		assert!(store_path.exists());

		// The deleting owner's record goes; the twin still names the bytes,
		// and it is the one the store now answers for.
		assert!(matches!(db.del(a, "alice"), Ok(Some(_))));
		assert!(
			db.get_by_hash(&b3).map(|m| m.rlock().id) == Some(b),
			"the twin holds the bytes now"
		);

		// The twin learns the address the way the wire can teach one
		// (`MediaPatch.pool`), and now the pool answers for every holder.
		db.apply(&Op::MediaPatch {
			id: b,
			name: None,
			shared: None,
			taken: None,
			pool: Some(address),
		});
		assert!(
			db.evictable(std::slice::from_ref(&b3), Some(&pool))
				.contains(&b3)
		);
		assert_eq!(
			db.release_blob(&b3, Some(&pool)),
			Ok(true),
			"every holder can re-materialize: the cache copy may go"
		);
		assert!(!store_path.exists());
		assert!(
			db.get_by_hash(&b3).map(|m| m.rlock().id) == Some(b),
			"the live record stayed — this is a cache, not a delete"
		);
		assert!(
			blobs::verify(db.hashes(), db.unaddressed(), |missing| db
				.evictable(missing, Some(&pool)))
			.is_empty(),
			"the verifying pass doesn't call the deliberate absence lost"
		);
		assert!(
			db.evictable(std::slice::from_ref(&b3), None).is_empty(),
			"a pool-less box never calls the store's copy evictable"
		);
	}

	/// **F9's red cell.** The manifest is on disk and one of its chunks is
	/// not — a torn import, or a rotted chunk. `evictable` used to ask
	/// whether the manifest's file existed, so a delete took the store's
	/// only copy and the next read failed in [`blobs::materialize`]. The
	/// delete keeps it, the read serves it, and with the store copy gone a
	/// torn manifest is not promised as a [`blobs::Fare::Restore`].
	#[test]
	fn a_torn_manifest_does_not_authorize_eviction() {
		test_env::init();
		let mut db = DB::default();
		let dir = test_env::TmpDir::new("kurji", "evict_torn");
		let pool = Pool::open_at(
			dir.join("pool"),
			&dir.join("keys/family.k"),
			&dir.join("keys/node.k"),
		)
		.unwrap();
		// Past `CHUNK_MAX`, so the cut is two chunks at the very least —
		// there is always one to tear away.
		let data: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
		let b3 = FileMeta::from(&data).b3().unwrap();
		let spool = dir.join("spool.part");
		std::fs::write(&spool, &data).unwrap();
		let (address, _) = blobs::seal_spool(&pool, &spool).unwrap();
		// The store copy, the only one left once a chunk is torn away.
		let store_path = blobs::path(&b3);
		std::fs::create_dir_all(store_path.parent().unwrap()).unwrap();
		std::fs::write(&store_path, &data).unwrap();
		let mut media = test_media(1, &data);
		media.meta.set_pool(address);
		let id = db.add(media, "alice".into()).rlock().id;

		let chunk = pool
			.store()
			.addresses()
			.unwrap()
			.into_iter()
			.find(|a| a != &address)
			.expect("a chunked original has a chunk");
		std::fs::remove_file(pool.store().path_of(&chunk)).unwrap();

		assert!(
			db.evictable(std::slice::from_ref(&b3), Some(&pool))
				.is_empty(),
			"a manifest whose chunks are gone is not a restore"
		);
		assert_eq!(
			db.release_blob(&b3, Some(&pool)),
			Ok(false),
			"the store's copy is the last one; a stat must not condemn it"
		);
		assert!(
			store_path.exists(),
			"the bytes the read needs are still here"
		);

		fn ask<'a>(
			local: &'a Path,
			b3: &'a BlobHash,
			address: pool::seal::Address,
			pool: &'a Pool,
			id: MediaId,
		) -> blobs::Ask<'a> {
			blobs::Ask {
				local,
				b3: Some(b3),
				address: Some(address),
				pool: Some(pool),
				doc: None,
				me: None,
				down: None,
				id,
				query: None,
			}
		}

		// The read still serves from the copy the delete kept…
		assert_eq!(
			blobs::fare(&ask(&store_path, &b3, address, &pool, id)),
			blobs::Fare::Here(store_path.clone())
		);
		// …and with it gone, a torn pool is an honest absence, not
		// `Restore`: a read that promised it would fail in `materialize`.
		std::fs::remove_file(&store_path).unwrap();
		assert_eq!(
			blobs::fare(&ask(&store_path, &b3, address, &pool, id)),
			blobs::Fare::Missing
		);
	}

	/// MEDIA-5: a delete purges the record's pending conversions — and
	/// answers whoever was waiting on them. A dropped sender was a
	/// "Receiver error" 500 at the door; an answer is a sentence.
	#[test]
	fn deleting_a_record_answers_its_conversions_waiters() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![70u8, 71, 72];
		let id = db.add(test_media(1, &data), "alice".into()).rlock().id;
		let (tx, mut rx) = tokio::sync::oneshot::channel();
		let _ref =
			VersionReference::from((id, VersionString::from("type=image/webp&max=500_2")));
		db.queue(Task::from((10, _ref, tx)));
		let queued = db.tasks_len();

		assert!(matches!(db.del(id, "alice"), Ok(Some(_))));
		assert_eq!(db.tasks_len(), queued - 1, "the work went with the record");
		assert!(
			matches!(rx.try_recv(), Ok(Err(DbError::NotFound))),
			"the waiter is told, not dropped"
		);
	}

	/// A blob at `store/ab/cd/<hex>`, the way a land leaves one; answers its
	/// path.
	fn blob_in(store: &Path, data: &[u8]) -> PathBuf {
		let hex = BlobHash::from(blake3::hash(data)).hex();
		let path = store.join(&hex[0..2]).join(&hex[2..4]).join(&hex);
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, data).unwrap();
		path
	}

	/// Ages a file past the grace window.
	fn age(path: &Path, by: Duration) {
		std::fs::File::open(path)
			.unwrap()
			.set_modified(SystemTime::now() - by)
			.unwrap();
	}

	/// MEDIA-4: a blob with no record is an orphan — counted at once,
	/// collected only past the grace window; a blob a record holds never
	/// is, however old. The counts are logged so the growth is seen.
	#[test]
	fn an_orphaned_blob_is_counted_then_swept_past_the_grace_window() {
		test_env::init();
		let since = common::test_env::own_home_since();
		let dir = test_env::TmpDir::new("orphan_sweep", "grace");
		let store = dir.join("blobs");
		let grace = Duration::from_secs(*MEDIA_HISTORY_WINDOW_SECS);
		let mut db = DB::default();
		let held_data = vec![90u8, 91, 92];
		db.add(test_media(1, &held_data), "alice".into());
		let held = blob_in(&store, &held_data);
		let orphan = blob_in(&store, b"nobody's bytes");
		let now = SystemTime::now();
		let cutoff = now - grace;

		// Young: seen, left alone — an in-flight land is never raced
		let found = orphan_sweep_in(&store, &db, now, cutoff);
		assert_eq!(found, Orphans {
			found: 1,
			bytes: 14,
			swept: 0,
			swept_bytes: 0
		});
		assert!(orphan.exists());

		// Past the window: collected. The held one is older still, and stays.
		age(&orphan, grace + Duration::from_secs(86_400));
		age(&held, grace * 2);
		let found = orphan_sweep_in(&store, &db, now, cutoff);
		assert_eq!(found, Orphans {
			found: 1,
			bytes: 14,
			swept: 1,
			swept_bytes: 14
		});
		assert!(!orphan.exists(), "collected");
		assert!(held.exists(), "a referenced blob never is");
		assert_eq!(
			orphan_sweep_in(&store, &db, now, cutoff),
			Orphans::default(),
			"nothing left to find"
		);

		// The real entry point reads the window from the config and logs
		// the counts; here it sees nothing (the store it sweeps is the
		// test's shared one)
		orphan_sweep(&db, now);
		let rows = common::test_env::node_logged_since("media_orphans", since);
		assert!(
			rows.iter().any(|r| r[4] == grace.as_secs()),
			"the sweep's row names its grace: {rows:?}"
		);
	}

	/// **Finding A's red cell, the sweep.** A record whose own `b3` never
	/// landed still names its bytes by the legacy short hash, and a blob the
	/// fanout holds under the matching full name is that record's original —
	/// not an orphan the store may take. The full-hash index can't see it;
	/// the quint fallback can.
	#[test]
	fn a_b3_less_record_keeps_its_original_from_the_sweep() {
		test_env::init();
		let dir = test_env::TmpDir::new("orphan_sweep", "unhashed");
		let store = dir.join("blobs");
		let grace = Duration::from_secs(*MEDIA_HISTORY_WINDOW_SECS);
		let mut db = DB::default();
		let data = vec![80u8, 81, 82];
		let id = db.add(legacy_media(1, &data), "alice".into()).rlock().id;
		assert!(
			db.get(id).unwrap().rlock().meta.b3().is_none(),
			"a record from before the store"
		);
		assert_eq!(db.unaddressed(), 1, "the record carries no full hash");
		let kept = blob_in(&store, &data); // named by the full hash
		let orphan = blob_in(&store, b"nobody's bytes");
		let now = SystemTime::now();
		let cutoff = now - grace;
		age(&kept, grace * 2);
		age(&orphan, grace * 2);

		let found = orphan_sweep_in(&store, &db, now, cutoff);
		assert_eq!(
			found,
			Orphans {
				found: 1,
				bytes: 14,
				swept: 1,
				swept_bytes: 14
			},
			"only the unowned blob is an orphan"
		);
		assert!(kept.exists(), "the `b3`-less record's original stays");
		assert!(!orphan.exists());
	}

	/// **Finding A, the other direction.** `hashes()` finds a `b3`-less
	/// record's original in the fanout by its short hash, so the boot pass
	/// checks it — and a record the index can't name is logged as the state
	/// `media_unaddressed`, never counted among the missing.
	#[test]
	fn hashes_resolves_a_b3_less_record_by_its_short_hash() {
		test_env::init();
		crate::test_env::own_home();
		let since = common::test_env::own_home_since();
		let mut db = DB::default();
		let data = vec![83u8, 84, 85];
		db.add(legacy_media(1, &data), "alice".into());
		let b3 = BlobHash::from(blake3::hash(&data));
		// The original landed under the full name the record never learned
		let at = blobs::path(&b3);
		std::fs::create_dir_all(at.parent().unwrap()).unwrap();
		std::fs::write(&at, &data).unwrap();

		assert!(
			db.hashes().any(|h| h == b3),
			"the short hash found the full name"
		);
		assert!(
			blobs::verify(db.hashes(), db.unaddressed(), |_| Default::default()).is_empty(),
			"the original is where it should be"
		);

		// Wiped: a record with no `b3` can't name its lost bytes, so the pass
		// can't call it missing — but it is never nothing: the state is
		// counted, every pass.
		std::fs::remove_file(&at).unwrap();
		assert!(
			!db.hashes().any(|h| h == b3),
			"nothing names the bytes once the fanout copy is gone"
		);
		let rows = common::test_env::node_logged_since("media_unaddressed", since);
		assert!(
			rows.iter().any(|r| r[0] == 1),
			"a `b3`-less record is a counted state, not nothing: {rows:?}"
		);
	}

	/// A store full of blobs and an index with nothing in it is a spine
	/// that didn't load, not a store full of orphans: the sweep counts and
	/// removes nothing.
	#[test]
	fn a_sweep_against_an_empty_index_removes_nothing() {
		test_env::init();
		let dir = test_env::TmpDir::new("orphan_sweep", "empty_index");
		let store = dir.join("blobs");
		let grace = Duration::from_secs(*MEDIA_HISTORY_WINDOW_SECS);
		let old = blob_in(&store, b"old and unowned");
		age(&old, grace * 2);
		let now = SystemTime::now();

		let found = orphan_sweep_in(&store, &DB::default(), now, now - grace);
		assert_eq!(found.found, 1);
		assert_eq!(found.swept, 0);
		assert!(old.exists(), "counted, kept");
	}

	fn claim(id: &str) -> ClaimSource {
		ClaimSource {
			service: "chunk".into(),
			id: id.into(),
		}
	}

	#[test]
	fn a_claim_keeps_bytes_alive_and_names_its_referrer() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![10u8, 11, 12];
		let hash = FileMeta::from(&data).b3().unwrap();
		let id = db.add(test_media(1, &data), "alice".into()).rlock().id;

		// A note states its references
		let removed = db.reconcile_claims(
			"chunk",
			[("babab_dabab".to_string(), [id].into())].into(),
			false,
		);
		assert!(removed.is_empty());

		// alice deletes: her ownership goes, the bytes stay — the note still
		// points here, and the answer names it
		assert!(matches!(db.del(id, "alice"), Ok(None)));
		assert!(db.get(id).is_some());
		assert!(!db.is_owner(id, "alice"));
		assert_eq!(db.referenced_by(id), vec![claim("babab_dabab")]);

		// Re-stating the same references is a no-op, not a duplicate
		let removed = db.reconcile_claims(
			"chunk",
			[("babab_dabab".to_string(), [id].into())].into(),
			false,
		);
		assert!(removed.is_empty());
		assert_eq!(db.referenced_by(id).len(), 1);

		// The note lets go: last claim, no owner — collected, hash index too
		let removed = db.reconcile_claims(
			"chunk",
			[("babab_dabab".to_string(), Default::default())].into(),
			false,
		);
		assert_eq!(removed.len(), 1);
		assert!(db.get(id).is_none());
		assert!(db.get_by_hash(&hash).is_none());
	}

	#[test]
	fn a_full_statement_drops_what_it_no_longer_says() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![13u8, 14, 15];
		let id = db.add(test_media(1, &data), "alice".into()).rlock().id;

		db.reconcile_claims(
			"chunk",
			[
				("note1".to_string(), [id].into()),
				("note2".to_string(), [id].into()),
			]
			.into(),
			false,
		);
		assert_eq!(db.referenced_by(id).len(), 2);

		// A full statement naming only note1 releases note2's claim — and an
		// *owned* media survives the release, nothing is removed
		let removed =
			db.reconcile_claims("chunk", [("note1".to_string(), [id].into())].into(), true);
		assert!(removed.is_empty());
		assert_eq!(db.referenced_by(id), vec![claim("note1")]);
		assert!(db.get(id).is_some());

		// Another service's claims are not chunk's to drop
		db.reconcile_claims("tavla", [("conv1".to_string(), [id].into())].into(), false);
		db.reconcile_claims("chunk", Default::default(), true);
		assert_eq!(db.referenced_by(id), vec![ClaimSource {
			service: "tavla".into(),
			id: "conv1".into()
		}]);
	}

	#[test]
	fn a_claim_is_not_ownership() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![16u8, 17, 18];
		let id = db.add(test_media(1, &data), "alice".into()).rlock().id;
		db.reconcile_claims("chunk", [("note1".to_string(), [id].into())].into(), false);

		// No gallery, no quota, no rights — a claim only keeps bytes alive
		assert!(!db.is_owner(id, "chunk"));
		assert!(db.get_all("chunk").is_empty());
		assert_eq!(db.user_stats("chunk").size, 0);
		assert!(matches!(db.del(id, "chunk"), Err(DbError::AuthError)));
	}

	#[test]
	fn a_claim_on_an_unknown_id_waits_quietly() {
		test_env::init();
		let mut db = DB::default();

		// A note referencing an id this box doesn't hold: the row sits inert
		let ghost: MediaId = 999u64.into();
		let removed = db.reconcile_claims(
			"chunk",
			[("note1".to_string(), [ghost].into())].into(),
			false,
		);
		assert!(removed.is_empty());
		assert_eq!(db.referenced_by(ghost), vec![claim("note1")]);

		// …and releases as quietly
		let removed = db.reconcile_claims(
			"chunk",
			[("note1".to_string(), Default::default())].into(),
			false,
		);
		assert!(removed.is_empty());
		assert!(db.referenced_by(ghost).is_empty());
	}

	/// **Same state, same bytes** (docs/ram.md, K2). Two exports of one DB
	/// must be byte-identical, and the borrowing serializer must agree
	/// with the owned one to the byte — these bytes are a pool address,
	/// and a reordering export re-addresses every CDC chunk after the
	/// first difference. Nothing fails while dedup goes to zero, which is
	/// why this is a test and not a review note.
	#[test]
	fn two_serializations_of_one_state_are_the_same_bytes() {
		test_env::init();
		let mut db = DB::default();
		// Enough records that a HashMap walk would not accidentally agree
		for id in 1..=64u64 {
			db.add(test_media(id, &vec![id as u8, 7, 9]), "alice".into());
		}
		for id in 65..=80u64 {
			db.add(test_media(id, &vec![id as u8, 3]), "bob".into());
		}
		db.reconcile_claims(
			"chunk",
			[("note1".to_string(), [MediaId::from(3u64)].into())].into(),
			false,
		);

		let once = serde_json::to_vec(&DBData::from(&db)).unwrap();
		let twice = serde_json::to_vec(&DBData::from(&db)).unwrap();
		assert_eq!(once, twice, "two exports of one state disagreed");

		// The order is *ids ascending*, not whatever the map felt like
		let back: DBData = serde_json::from_slice(&once).unwrap();
		let ids: Vec<MediaId> = back.media.iter().map(|m| m.id).collect();
		let mut sorted = ids.clone();
		sorted.sort_unstable();
		assert_eq!(ids, sorted, "records are exported in id order");
	}

	#[test]
	fn the_registry_rides_the_savefile() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![19u8, 20, 21];
		let id = db.add(test_media(1, &data), "alice".into()).rlock().id;
		db.reconcile_claims("chunk", [("note1".to_string(), [id].into())].into(), false);

		// Through the savefile and back: the claim survives, and so does the
		// reverse index (a full statement still knows what to drop)
		let json = serde_json::to_string(&DBData::from(&db)).unwrap();
		let mut db: DB = serde_json::from_str::<DBData>(&json).unwrap().into();
		assert_eq!(db.referenced_by(id), vec![claim("note1")]);
		db.reconcile_claims("chunk", Default::default(), true);
		assert!(db.referenced_by(id).is_empty());
		assert!(db.get(id).is_some(), "alice still owns it");

		// A savefile from before the registry existed still loads
		let legacy: DBData = serde_json::from_str("{}").unwrap();
		let db = DB::from(legacy);
		assert!(db.claims.is_empty());
	}

	/// **One bad view costs one view, never the whole savefile.**
	/// `DBData`'s `views` map is read entry by entry: a view this build
	/// genuinely can't decode — a `membership` that isn't a query, not an
	/// unknown filter type (which `Filter::Unknown` reads whole) — lands
	/// **verbatim** in `unread_views` while every readable view stays in
	/// `views`. Re-serializing emits both, so no road that restates a
	/// `DBData` (export, checkpoint, repair, import) can drop it. The
	/// whole-parse failure this replaces was the ladder's deleted savefile
	/// rung: one bad view in `media.db.json` discarded the box's whole
	/// savefile and fell through to the pool head or an empty world. A pool
	/// head today goes through this same shape in `seal::fold_pool_head`, and
	/// a decode error there refuses the boot rather than falling through.
	#[test]
	fn one_undecodable_view_does_not_cost_the_savefile() {
		test_env::init();
		let good: views::View = serde_json::from_value(serde_json::json!({
			"id": views::ViewId::from(1u64),
			"name": "ours",
			"owner": "anna",
			"membership": {"all_of": [{"type": "kind", "value": "image"}]},
			"layout": {"shape": "flat", "name": "given"},
			"created": 1,
		}))
		.unwrap();
		let bad_id = views::ViewId::from(2u64);
		// A newer box's view this build can't decode *at all*. An unknown
		// filter type is a different case — `Filter::Unknown` reads it — so
		// the failure sits in the membership itself.
		let bad = serde_json::json!({
			"id": bad_id,
			"name": "theirs",
			"owner": "bob",
			"membership": 7,
			"layout": {"shape": "flat", "name": "given"},
			"created": 1,
		});

		let mut wire = serde_json::Map::new();
		wire.insert(good.id.to_string(), serde_json::to_value(&good).unwrap());
		wire.insert(bad_id.to_string(), bad.clone());
		let text = serde_json::to_string(&serde_json::json!({ "views": wire })).unwrap();
		let data: DBData = serde_json::from_str(&text)
			.expect("one undecodable view must not cost the whole savefile");

		assert_eq!(data.views.len(), 1, "the readable view is kept");
		assert_eq!(data.views[&good.id], good);
		assert_eq!(data.unread_views.len(), 1, "and the unreadable one too");
		assert_eq!(
			data.unread_views[&bad_id], bad,
			"kept verbatim, by id — not a stub, not a hole"
		);

		// Nothing is lost on the way back out.
		let back = serde_json::to_value(&data).unwrap();
		assert_eq!(
			back["views"][good.id.to_string()],
			serde_json::to_value(&good).unwrap()
		);
		assert_eq!(back["unread_views"][bad_id.to_string()], bad);

		// A readable view wins for a duplicated id — `views_bytes`' own
		// rule, so a payload that says both never loses the one that reads.
		let mut unread = serde_json::Map::new();
		unread.insert(good.id.to_string(), bad.clone());
		let mut readable = serde_json::Map::new();
		readable.insert(good.id.to_string(), serde_json::to_value(&good).unwrap());
		let data: DBData = serde_json::from_value(serde_json::json!({
			"views": readable,
			"unread_views": unread,
		}))
		.unwrap();
		assert_eq!(data.views.len(), 1);
		assert!(
			data.unread_views.is_empty(),
			"the view that reads is the one kept, whatever the payload said"
		);
	}

	/// MEDIA-2: a sweep reaps what an earlier life left behind, never what
	/// this one is writing right now. The line is the sweep's own start —
	/// a `.part` or an artifact younger than it is a conversion or an
	/// upload in flight, whatever the record index says.
	#[test]
	fn a_sweep_leaves_files_younger_than_its_start_alone() {
		test_env::init();
		let dir = test_env::TmpDir::new("media_sweep", "young");
		let old = dir.join("old_artifact");
		let old_part = dir.join("old.part");
		let old_off = dir.join("old.off");
		std::fs::write(&old, b"stale").unwrap();
		std::fs::write(&old_part, b"stale").unwrap();
		std::fs::write(&old_off, b"3 9").unwrap();
		// mtimes come off the kernel's coarse clock: a comfortable gap on
		// both sides of the line, so old is old and young is young
		std::thread::sleep(std::time::Duration::from_millis(50));
		let since = SystemTime::now();
		std::thread::sleep(std::time::Duration::from_millis(50));
		let young = dir.join("young_artifact");
		let young_part = dir.join("young.part");
		let young_off = dir.join("young.off");
		std::fs::write(&young, b"live").unwrap();
		std::fs::write(&young_part, b"live").unwrap();
		std::fs::write(&young_off, b"3 9").unwrap();

		// The upload staging sweep: parts and their sidecars only, by age
		clean_parts_in(&dir, since);
		assert!(
			!old_part.exists() && !old_off.exists(),
			"a leftover from before the sweep began is reaped, sidecar too"
		);
		assert!(
			young_part.exists() && young_off.exists(),
			"a part written since is someone's live upload"
		);
		assert!(old.exists() && young.exists(), "parts only");

		// The cache sweep: nothing here is referenced, age is the only line
		let db = DB::default();
		cache_sweep_in(&dir, &db, since);
		assert!(
			!old.exists(),
			"an unreferenced artifact from before is an orphan"
		);
		assert!(
			young.exists(),
			"one written since is a conversion finishing"
		);
		assert!(young_part.exists(), "…and its part is one mid-write");
	}

	#[test]
	fn queue_merges_by_reference() {
		test_env::init();
		let mut db = DB::default();
		let _ref = VersionReference::from((1u64.into(), VersionString::from("max=100x100")));

		db.queue((0, _ref.clone()).into());
		db.queue((5, _ref.clone()).into());

		assert_eq!(db.tasks_len(), 1, "same version reference should merge");
		assert_eq!(db.task_queue[0].priority, 5, "merge keeps max priority");
	}

	/// The deque's invariant, without a sort: priority descending, urgent
	/// tasks ahead of their equals (newest ask first — a viewer is looking
	/// at it now), background pre-warm behind theirs (FIFO), and a
	/// promotion re-files a task where a fresh urgent enqueue would land.
	#[test]
	fn queue_keeps_priority_order_on_insert_and_promotion() {
		test_env::init();
		let mut db = DB::default();
		let _ref =
			|i: u64| VersionReference::from((i.into(), VersionString::from("max=100x100")));

		db.queue((0, _ref(1)).into());
		db.queue((10, _ref(2)).into());
		db.queue((0, _ref(3)).into());
		db.queue((10, _ref(4)).into());

		let order = |db: &DB| {
			db.task_queue
				.iter()
				.map(|t| (t._ref.id.inner(), t.priority))
				.collect::<Vec<_>>()
		};
		assert_eq!(
			order(&db),
			vec![(4, 10), (2, 10), (1, 0), (3, 0)],
			"urgent LIFO among equals, background FIFO, never interleaved"
		);

		// A promotion moves the task ahead of every background one — and
		// keeps the callbacks accumulated across both asks
		let (sender, _receiver) = tokio::sync::oneshot::channel();
		db.queue(Task::from((10, _ref(3), sender)));
		assert_eq!(order(&db), vec![(4, 10), (2, 10), (3, 10), (1, 0)]);
		assert_eq!(
			db.task_queue[2].callbacks.len(),
			1,
			"merge kept the callback"
		);
		assert_eq!(db.tasks_len(), 4, "promotion is a move, not a duplicate");
	}

	/// The wake: a fresh enqueue rings the conversion service's bell, so a
	/// queued build starts now instead of at the service's next poll — the
	/// difference between a ~100ms thumb and a 5s wait on an idle box.
	#[tokio::test]
	async fn queue_rings_the_wake_for_new_work_only() {
		test_env::init();
		let mut db = DB::default();
		let wake = db.task_wake.clone();
		let rang = |wake: std::sync::Arc<tokio::sync::Notify>| async move {
			tokio::time::timeout(std::time::Duration::from_millis(20), wake.notified()).await
		};

		let _ref = VersionReference::from((1u64.into(), VersionString::from("max=100x100")));
		db.queue((0, _ref.clone()).into());
		rang(wake.clone()).await.expect("new work rings");

		// A merge changes order at most, never whether anything fits the
		// budget — no ring, the service already knows about this task
		db.queue((10, _ref).into());
		assert!(rang(wake).await.is_err(), "a merge doesn't ring");
	}

	#[test]
	fn version_path_resolution() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![7u8, 8, 9];
		let mut meta = FileMeta::from(&data);
		meta._type = "image/png".into();
		let id = {
			let media = Media {
				id: 1u64.into(),
				meta,
				..Default::default()
			};
			db.add(media, "alice".into()).rlock().id
		};

		// Empty version resolves to the original file
		assert!(matches!(
			db.version_path((id, VersionString::default()).into()),
			VersionPath::Ready(_)
		));

		// A version matching the original's type normalizes away to the original file
		assert!(matches!(
			db.version_path((id, VersionString::from("type=image/png")).into()),
			VersionPath::Ready(_)
		));

		// An unbuilt version asks to be queued
		let _ref = VersionReference::from((id, VersionString::from("type=image/webp")));
		assert!(matches!(
			db.version_path(_ref.clone()),
			VersionPath::Queue(_)
		));

		// A version recorded with an error reports the failure
		{
			let media = db.get(id).unwrap();
			let mut media = media.wlock();
			let info = media
				.versions
				.entry(VersionString::from("type=image/webp"))
				.or_default();
			info.error = Some("boom".into());
		}
		assert!(matches!(
			db.version_path(_ref.clone()),
			VersionPath::Failed(_)
		));

		// A built version whose cache file is missing self-heals into a re-conversion
		{
			let media = db.get(id).unwrap();
			let mut media = media.wlock();
			let info = media
				.versions
				.get_mut(&VersionString::from("type=image/webp"))
				.unwrap();
			info.error = None;
		}
		assert!(
			matches!(db.version_path(_ref.clone()), VersionPath::Queue(_)),
			"missing cache file should request re-conversion"
		);

		// Unknown media fails
		assert!(matches!(
			db.version_path((2u64.into(), VersionString::default()).into()),
			VersionPath::Failed(_)
		));
	}

	#[test]
	fn default_version_path_marks_fallbacks() {
		test_env::init();
		let mut db = DB::default();
		let mut meta = FileMeta::from(&vec![10u8, 11, 12]);
		meta._type = "image/png".into();
		let id = db
			.add(
				Media {
					id: 1u64.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.rlock()
			.id;

		let (path, is_final, _eta) = db.default_version_path(id);
		assert_eq!(path, db.original_path(id));
		assert!(
			!is_final,
			"an original served while its default builds must not be cached forever"
		);

		// A mime that says nothing (an uploader that sent none): the probe's
		// kind still names the family, so the image default applies — raw svg
		// bytes sniff as text/plain, which no <img> can render
		let mut meta = FileMeta::from(&vec![60u8, 61]);
		meta._type = "".into();
		meta.probe = Some(Box::new(crate::db::probe::Probe {
			kind: crate::db::probe::SourceKind::Vector,
			..Default::default()
		}));
		let id = db
			.add(
				Media {
					id: 3u64.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.rlock()
			.id;
		let (_, is_final, _) = db.default_version_path(id);
		assert!(
			!is_final,
			"a probed vector with an empty mime still resolves the image default"
		);

		// Nothing to build for this kind, so the original *is* the final answer
		let mut meta = FileMeta::from(&vec![13u8]);
		meta._type = "application/pdf".into();
		let id = db
			.add(
				Media {
					id: 2u64.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.rlock()
			.id;
		assert!(db.default_version_path(id).1);
	}

	#[test]
	fn standin_path_serves_smaller_rung_and_counts_it() {
		test_env::init();
		use crate::db::probe::Probe;
		let mut db = DB::default();
		let mut meta = FileMeta::from(&vec![21u8, 22]);
		meta._type = "image/png".into();
		meta.probe = Some(Box::new(Probe {
			width: Some(4000),
			height: Some(4000),
			kind: SourceKind::Raster,
			..Default::default()
		}));
		let id = db
			.add(
				Media {
					id: 5u64.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.rlock()
			.id;

		let rung = VersionString::from("max=500_2&type=image/webp");
		let rung_ref = VersionReference::from((id, rung.clone()));
		{
			let media = db.get(id).unwrap();
			let mut media = media.wlock();
			let info = media.versions.entry(rung.clone()).or_default();
			info.meta._type = "image/webp".into();
			info.meta.probe = Some(Box::new(Probe {
				width: Some(500),
				height: Some(500),
				kind: SourceKind::Raster,
				..Default::default()
			}));
		}
		let path = rung_ref.path_out();
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, b"rung").unwrap();

		let want =
			VersionReference::from((id, VersionString::from("max=2000_2&type=image/webp")));
		assert!(
			matches!(db.version_path(want.clone()), VersionPath::Queue(_)),
			"the 2000 must still be a real build — stand-ins are not answers"
		);
		let (served, meta) = db.standin_path(&want).expect("the built rung stands in");
		assert_eq!(served, path);
		assert_eq!(
			meta._type.as_ref(),
			"image/webp",
			"the rung's own row types it, so no door has to open the file"
		);
		let count = db
			.get(id)
			.unwrap()
			.rlock()
			.versions
			.get(&rung)
			.unwrap()
			.count;
		assert_eq!(count, 1, "serving a stand-in is usage too");

		// A rung whose file is gone isn't a stand-in (and the original isn't
		// on disk in this test either)
		std::fs::remove_file(&path).ok();
		assert!(db.standin_path(&want).is_none());
	}

	/// A jpeg record asked for jpeg strictly must never be answered with the
	/// box's webp rung — that is the `image/webp` note a model was handed.
	/// The planner keys the ask away (a same-format `type` is dropped, and
	/// `strict` with it), so [`DB::standin_path`] is handed the *ask* to pick
	/// the stand-in by; what it hands back is the jpeg rung or the jpeg
	/// original, never webp. **And a stand-in is the bare door's alone**: a
	/// definite key is never served one ([`DB::resolve_version_read`]) — it
	/// holds for its own build rather than being handed the original's bytes
	/// under its own URL.
	#[test]
	fn a_strict_ask_never_gets_the_webp_rung_at_the_door() {
		test_env::init();
		use crate::db::probe::Probe;
		let mut db = DB::default();
		let bytes = vec![0xFFu8, 0xD8, 0xFF, 0xE0];
		let mut meta = FileMeta::from(&bytes);
		meta._type = "image/jpeg".into();
		meta.probe = Some(Box::new(Probe {
			width: Some(2000),
			height: Some(1000),
			kind: SourceKind::Raster,
			..Default::default()
		}));
		let id = db
			.add(
				Media {
					id: 9u64.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.rlock()
			.id;

		// The webp rung the policy pre-warms (`db::INITIAL_VERSIONS`), typed
		// webp on its own row, file and all
		let webp_key = VersionString::from("type=image/webp&max=1000_2");
		let webp_ref = VersionReference::from((id, webp_key.clone()));
		{
			let media = db.get(id).unwrap();
			let mut media = media.wlock();
			let info = media.versions.entry(webp_key.clone()).or_default();
			info.meta._type = "image/webp".into();
			info.meta.probe = Some(Box::new(Probe {
				width: Some(1000),
				height: Some(500),
				kind: SourceKind::Raster,
				..Default::default()
			}));
		}
		let webp_path = webp_ref.path_out();
		std::fs::create_dir_all(webp_path.parent().unwrap()).unwrap();
		std::fs::write(&webp_path, b"webp").unwrap();

		let ask = VersionReference::from((
			id,
			VersionString::from("max=1000_2&type=image/jpeg&strict=1"),
		));
		// The jpeg original stands in, typed jpeg — the webp rung is no answer
		let original = {
			let media = db.get(id).unwrap();
			let media = media.rlock();
			let path = media.original_path();
			std::fs::create_dir_all(path.parent().unwrap()).unwrap();
			std::fs::write(&path, &bytes).unwrap();
			path
		};
		let (served, served_meta) = db.standin_path(&ask).expect("the original stands in");
		assert_eq!(served, original);
		assert_eq!(served_meta._type.as_ref(), "image/jpeg");
		assert_ne!(served, webp_path, "never the webp rung");
		// …but the definite door serves nothing in: the strict ask holds for
		// its own jpeg build rather than being handed the original's bytes
		// under a URL that names a version.
		assert!(
			matches!(db.resolve_version_read(&ask), ReadResolved::NeedsBuild(_)),
			"a definite key is only ever its own artifact"
		);

		// …and a jpeg rung of the same transform is preferred, still jpeg
		let jpeg_key = VersionString::from("type=image/jpeg&max=500_2");
		let jpeg_ref = VersionReference::from((id, jpeg_key.clone()));
		{
			let media = db.get(id).unwrap();
			let mut media = media.wlock();
			let info = media.versions.entry(jpeg_key.clone()).or_default();
			info.meta._type = "image/jpeg".into();
			info.meta.probe = Some(Box::new(Probe {
				width: Some(500),
				height: Some(250),
				kind: SourceKind::Raster,
				..Default::default()
			}));
		}
		let jpeg_path = jpeg_ref.path_out();
		std::fs::create_dir_all(jpeg_path.parent().unwrap()).unwrap();
		std::fs::write(&jpeg_path, b"jpeg").unwrap();
		let (served, served_meta) = db.standin_path(&ask).expect("the jpeg rung stands in");
		assert_eq!(served, jpeg_path);
		assert_eq!(served_meta._type.as_ref(), "image/jpeg");
		assert_ne!(served, webp_path);
		// The definite door still answers with the rung's *own* build: the
		// jpeg rung is more than one ladder step under the bound, so `plan`
		// won't call it the answer, and a definite key queues rather than
		// serving another file.
		assert!(
			matches!(db.resolve_version_read(&ask), ReadResolved::NeedsBuild(_)),
			"the jpeg rung is a build, not a stand-in, on a definite key"
		);
	}

	/// **A definite key is only ever its own artifact.** A version URL names
	/// content: a `<source>` or an `<img>` on it has no `x-upgrade-eta` latch,
	/// so a body (or its `Content-Length`) that changes under it while a build
	/// lands is the media element's `NET_PARTIAL_TRANSFER`. The stand-in is
	/// the *bare* URL's trick; here the ask must hold for its own build, or
	/// `202` — never another container's rung, and never the original.
	///
	/// The poison this pins: a wav's `?type=audio/mp4&c_a=aac&b_a=256k` used to
	/// be answered with any already-built audio rung of the same transform
	/// (a version key carries no codec, so an ogg artifact qualified), and a
	/// definite raster ask was answered with the original itself.
	#[test]
	fn a_definite_key_is_never_answered_with_another_file() {
		test_env::init();
		use crate::db::probe::Probe;
		let mut db = DB::default();

		// A wav, with an ogg/opus rung already built: the aac/mp4 ask must
		// not be served the ogg bytes.
		let mut meta = FileMeta::from(&vec![1u8, 2, 3]);
		meta._type = "audio/x-wav".into();
		meta.probe = Some(Box::new(Probe {
			kind: SourceKind::Audio,
			duration: Some(5.0),
			has_audio: true,
			..Default::default()
		}));
		let id = db
			.add(
				Media {
					id: 7u64.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.rlock()
			.id;
		let ogg = VersionString::from("type=audio/ogg&c_a=opus");
		let ogg_ref = VersionReference::from((id, ogg.clone()));
		{
			let media = db.get(id).unwrap();
			let mut media = media.wlock();
			let info = media.versions.entry(ogg.clone()).or_default();
			info.meta._type = "audio/ogg".into();
			info.meta.probe = Some(Box::new(Probe {
				kind: SourceKind::Audio,
				has_audio: true,
				..Default::default()
			}));
		}
		let ogg_path = ogg_ref.path_out();
		std::fs::create_dir_all(ogg_path.parent().unwrap()).unwrap();
		std::fs::write(&ogg_path, b"ogg").unwrap();

		let ask = VersionReference::from((
			id,
			VersionString::from("type=audio/mp4&c_a=aac&b_a=256k"),
		));
		// The stand-in machinery *would* hand back the ogg rung for this ask
		// (same audio family, same — empty — transform)…
		let (served, served_meta) = db.standin_path(&ask).expect("the ogg rung qualifies");
		assert_eq!(served, ogg_path);
		assert_eq!(served_meta._type.as_ref(), "audio/ogg");
		// …but the door that serves a definite key does not.
		assert!(
			matches!(db.resolve_version_read(&ask), ReadResolved::NeedsBuild(_)),
			"a definite key holds or 202s; never another container's bytes"
		);

		// A raster with nothing built: the original must not stand in for a
		// definite webp ask either — a webp key answered with jpeg bytes is
		// the other half of the poison.
		let bytes = vec![0xFFu8, 0xD8, 0xFF, 0xE0];
		let mut meta = FileMeta::from(&bytes);
		meta._type = "image/jpeg".into();
		meta.probe = Some(Box::new(Probe {
			width: Some(2000),
			height: Some(1000),
			kind: SourceKind::Raster,
			..Default::default()
		}));
		let id = db
			.add(
				Media {
					id: 8u64.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.rlock()
			.id;
		let original = {
			let media = db.get(id).unwrap();
			let media = media.rlock();
			let path = media.original_path();
			std::fs::create_dir_all(path.parent().unwrap()).unwrap();
			std::fs::write(&path, &bytes).unwrap();
			path
		};
		let ask =
			VersionReference::from((id, VersionString::from("type=image/webp&max=2000_2")));
		let (served, _) = db.standin_path(&ask).expect("the original qualifies");
		assert_eq!(served, original);
		assert!(
			matches!(db.resolve_version_read(&ask), ReadResolved::NeedsBuild(_)),
			"a definite key is only ever its own artifact, never the original"
		);
	}

	#[test]
	fn resolved_artifact_bumps_count() {
		test_env::init();
		let mut db = DB::default();
		let mut meta = FileMeta::from(&vec![14u8, 15]);
		meta._type = "image/png".into();
		let id = db
			.add(
				Media {
					id: 3u64.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.rlock()
			.id;

		let key = VersionString::from("type=image/webp");
		let _ref = VersionReference::from((id, key.clone()));
		{
			let media = db.get(id).unwrap();
			media.wlock().versions.insert(key.clone(), <_>::default());
		}
		// Stand in for a built artifact
		let path = _ref.path_out();
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, b"artifact").unwrap();

		assert!(matches!(
			db.version_path(_ref.clone()),
			VersionPath::Ready(_)
		));
		db.version_path(_ref);
		let count = db
			.get(id)
			.unwrap()
			.rlock()
			.versions
			.get(&key)
			.unwrap()
			.count;
		assert_eq!(count, 2, "every hit counts, eviction needs real usage data");

		// Only the artifact this test made. The folder is [`crate::cache_folder`],
		// shared with every other test in the process — removing it when it
		// happens to be empty pulls it out from under whoever is writing into
		// it right now. `test_env::init` empties it once per run instead.
		std::fs::remove_file(&path).ok();
	}

	/// Boot resolves every media's initial versions, so this path runs for
	/// every already-built artifact on startup: if bumping the count re-entered
	/// a lock still held by the tick, media would deadlock on load.
	#[test]
	fn tick_resolves_built_artifacts() {
		test_env::init();
		// Every rung the image pre-warm asks for, already on disk — the thumb
		// door's own 125 among them
		let paths = [
			"max=125_2&type=image/webp",
			"max=500_2&type=image/webp",
			"max=1000_2&type=image/webp",
			"max=2000_2&type=image/webp",
		]
		.map(|key| {
			VersionReference::from((4u64.into(), VersionString::from(key))).path_out()
		});
		for path in &paths {
			std::fs::create_dir_all(path.parent().unwrap()).unwrap();
			std::fs::write(path, b"artifact").unwrap();
		}

		let mut db = DB::default();
		let mut meta = FileMeta::from(&vec![16u8, 17]);
		meta._type = "image/png".into();
		db.add(
			Media {
				id: 4u64.into(),
				meta,
				..Default::default()
			},
			"alice".into(),
		);
		assert_eq!(db.tasks_len(), 0, "a built initial version isn't queued");

		// Not the folder: see `resolved_artifact_bumps_count`
		for path in &paths {
			std::fs::remove_file(path).ok();
		}
	}

	#[test]
	fn boot_heals_failures_and_bad_probes() {
		test_env::init();
		use crate::db::probe::Probe;

		let mut media = Media {
			id: 1u64.into(),
			..Default::default()
		};
		media.meta._type = "video/mp4".into();
		// A transient ffprobe failure records an empty probe
		media.meta.probe = Some(Box::new(Probe::default()));
		let failed = VersionInfo {
			error: Some("disk full".into()),
			..Default::default()
		};
		media
			.versions
			.insert(VersionString::from("max=100x100"), failed);
		media
			.versions
			.insert(VersionString::from("max=200x200"), <_>::default());

		heal(&mut media);

		assert!(
			media.meta.probe.is_none(),
			"contradictory probe is forgotten"
		);
		assert!(
			!media
				.versions
				.contains_key(&VersionString::from("max=100x100"))
		);
		assert!(
			media
				.versions
				.contains_key(&VersionString::from("max=200x200"))
		);

		// An svg sniffed as Vector while its mime says text/plain isn't a
		// contradiction — from_mime knows nothing there
		let mut media = Media {
			id: 2u64.into(),
			..Default::default()
		};
		media.meta._type = "text/plain".into();
		media.meta.probe = Some(Box::new(Probe {
			kind: SourceKind::Vector,
			..Default::default()
		}));
		heal(&mut media);
		assert!(media.meta.probe.is_some());

		// Nor is a camera raw hiding inside `image/tiff` — that one would otherwise
		// be re-probed to the same answer on every single boot
		let mut media = Media {
			id: 3u64.into(),
			..Default::default()
		};
		media.meta._type = "image/tiff".into();
		media.meta.probe = Some(Box::new(Probe {
			kind: SourceKind::Raw,
			..Default::default()
		}));
		heal(&mut media);
		assert!(media.meta.probe.is_some());
	}

	/// The default lookup: the **longest matching criteria** wins, so an audio
	/// container whose own line says `""` serves the original — its line
	/// beating the family `c_a=aac&b_a=256k` — while a container with no line
	/// of its own keeps the web-safe version.
	#[test]
	fn longest_criteria_wins_for_defaults() {
		test_env::init();
		let mut db = DB::default();
		let mut add = |id: u64, mime: &str| {
			let mut meta = FileMeta::from(&vec![id as u8]);
			meta._type = mime.into();
			db.add(
				Media {
					id: id.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.rlock()
			.id
		};
		let mp3 = add(20, "audio/mpeg");
		// A flac wears the sniffer's spelling on a real upload (`infer`:
		// `audio/x-flac`) and the tree's on a named one; both are lines of
		// their own, so both must beat the family default.
		let flac = add(21, "audio/x-flac");
		let named_flac = add(22, "audio/flac");
		let midi = add(23, "audio/midi");
		let queued = db.tasks_len();

		// mp3 and flac each match the family `audio` line as well as their
		// own; the specific one wins and says "the original is the default",
		// so nothing is built.
		for (id, name) in [
			(mp3, "mp3"),
			(flac, "sniffed flac"),
			(named_flac, "named flac"),
		] {
			let (path, is_final, _) = db.default_version_path(id);
			assert_eq!(path, db.original_path(id), "{name} serves its original");
			assert!(is_final, "{name} *is* its own default, nothing is building");
		}
		assert_eq!(db.tasks_len(), queued, "and nothing new was queued");

		// A container no browser decodes (midi) has no line of its own, so it
		// falls to the family default — the web-safe version, built.
		let (path, is_final, _) = db.default_version_path(midi);
		assert_eq!(path, db.original_path(midi));
		assert!(!is_final, "the original stands in while the aac builds");
		assert_eq!(db.tasks_len(), queued + 1);
	}

	/// The transform gate would otherwise 403 anonymous viewers on the video
	/// poster (`ss=1` is a transform) whenever they arrive before the pre-warm
	/// finished — which is worse than making them wait.
	#[test]
	fn policy_versions_are_exempt_from_the_transform_gate() {
		test_env::init();
		let mut db = DB::default();
		let mut meta = FileMeta::from(&vec![40u8]);
		meta._type = "video/mp4".into();
		let id = db
			.add(
				Media {
					id: 40u64.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.rlock()
			.id;

		assert!(db.wants(id, &VersionString::from("max=1000_2&ss=1&type=image/webp")));
		// An arbitrary crop is the caller's idea, not ours
		assert!(!db.wants(id, &VersionString::from("crop=10x10+0+0&type=image/webp")));
		assert!(!db.wants(2u64.into(), &VersionString::default()));
	}

	#[test]
	fn versions_are_capped_and_the_least_used_is_evicted() {
		test_env::init();
		let mut db = DB::default();
		let mut meta = FileMeta::from(&vec![30u8]);
		meta._type = "image/png".into();
		meta.probe = Some(Box::new(crate::db::probe::Probe {
			width: Some(4000),
			height: Some(4000),
			kind: SourceKind::Raster,
			..Default::default()
		}));
		let id = db
			.add(
				Media {
					id: 30u64.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.rlock()
			.id;

		// The default this media pre-warms is protected from eviction
		let protected = VersionString::from("max=2000_2&type=image/webp");
		// Every entry is a distinct crop, i.e. the one request space that can't
		// be quantized — which is what the cap is a backstop for
		let crop = |i: usize| VersionString::from(&format!("crop=100x100+{i}+0")[..]);

		// The closure fills two fields of one entry; the literal clippy wants
		// nests a `super::meta::FileMeta` default for the second of them.
		#[allow(
			clippy::field_reassign_with_default,
			reason = "two fields of a deep struct, filled here — the literal nests a `FileMeta` default for one"
		)]
		let entry = |count: usize, size: u64| {
			let mut info = VersionInfo::default();
			info.count = count;
			info.meta.size = size;
			info
		};
		let versions = |db: &DB| {
			db.get(id)
				.unwrap()
				.rlock()
				.versions
				.keys()
				.cloned()
				.collect::<HashSet<_>>()
		};

		// Fill to exactly the cap: the default plus cap-1 crops. crop(0) and
		// crop(1) tie for least-used; the rest are busier.
		assert!(
			db.record_version(id, protected.clone(), entry(1, 9))
				.is_empty()
		);
		for i in 0..VERSIONS_CAP - 1 {
			let info = match i {
				0 => entry(10, 10),
				1 => entry(10, 1_000_000),
				_ => entry(10 + i, 10),
			};
			assert!(
				db.record_version(id, crop(i), info).is_empty(),
				"nothing is evicted below the cap"
			);
		}
		assert_eq!(versions(&db).len(), VERSIONS_CAP);

		// One past the cap: the tie is broken by freeing the most disk. The
		// default has the lowest count of all but is exempt — evicting it just
		// means rebuilding it on the next page load, forever.
		assert_eq!(db.record_version(id, crop(999), entry(0, 10)), vec![
			VersionReference::from((id, crop(1))).path_out()
		]);
		let kept = versions(&db);
		assert_eq!(kept.len(), VERSIONS_CAP, "the cap holds");
		assert!(kept.contains(&protected), "defaults are never evicted");
		assert!(kept.contains(&crop(0)), "smaller of the tie survives");
		assert!(!kept.contains(&crop(1)));
		assert!(kept.contains(&crop(999)), "nor is the fresh entry");

		// The freshest entry is exempt, but only until the *next* insert
		assert_eq!(db.record_version(id, crop(1000), entry(50, 10)), vec![
			VersionReference::from((id, crop(999))).path_out()
		]);
	}

	/// `docs/kurji.md`'s seam 1: "the cache dir evicts by LRU" — across
	/// every record, not per media (that's the cap above), oldest hit
	/// first, a record's own default never touched. `0` (the knob's
	/// default) disables the whole pass — the parameter form is what makes
	/// that provable without a process-wide `lazy_static` in the way.
	#[test]
	fn the_cache_budget_evicts_the_least_recently_hit_first() {
		let mut db = DB::default();
		let a = png(&mut db, 60);
		let b = png(&mut db, 61);
		let default_key = VersionString::from("max=2000_2&type=image/webp");
		let key = |i: usize| VersionString::from(&format!("crop=1x1+{i}+0")[..]);
		let entry = |size: u64, last_hit: u64| {
			let mut info = VersionInfo::default();
			info.meta.size = size;
			info.last_hit = last_hit;
			info
		};

		// A protected default on each record, plus one evictable version
		// each, at different ages
		assert!(
			db.record_version(a, default_key.clone(), entry(9, 1))
				.is_empty()
		);
		assert!(
			db.record_version(b, default_key.clone(), entry(9, 1))
				.is_empty()
		);
		assert!(
			db.record_version(a, key(0), entry(100, 10)).is_empty(),
			"no budget yet"
		);
		assert!(db.record_version(b, key(0), entry(100, 20)).is_empty());

		// Disabled at 0: nothing moves regardless of how far over some
		// hypothetical budget the dir is
		assert!(db.evict_over_budget(0).is_empty());

		// Over a real budget: the older hit (a's) goes first, the default
		// on either record is never touched, and eviction stops the moment
		// it's back under budget — b's crop survives
		let evicted = db.evict_over_budget(9 + 9 + 100);
		assert_eq!(evicted, vec![
			VersionReference::from((a, key(0))).path_out()
		]);
		assert!(
			db.get(a)
				.unwrap()
				.rlock()
				.versions
				.contains_key(&default_key),
			"defaults are never evicted"
		);
		assert!(!db.get(a).unwrap().rlock().versions.contains_key(&key(0)));
		assert!(
			db.get(b).unwrap().rlock().versions.contains_key(&key(0)),
			"the newer hit survives — eviction stops once under budget"
		);

		// Comfortably under budget: nothing left to evict
		assert!(db.evict_over_budget(1_000_000).is_empty());
	}

	/// The hardening plan's P1: eviction runs at most once per debounce
	/// window however many conversions land, and the pass it runs asks the
	/// planner **nothing** — protection rides the row now, stamped when
	/// the row was written.
	#[test]
	fn eviction_is_debounced_and_never_asks_the_planner() {
		test_env::init();
		let mut db = DB::default();
		let key = |i: usize| VersionString::from(&format!("crop=1x1+{i}+0")[..]);
		let entry = |size: u64, last_hit: u64| {
			let mut info = VersionInfo::default();
			info.meta.size = size;
			info.last_hit = last_hit;
			info
		};
		// Twenty records, one evictable artifact each, oldest hit first
		let ids: Vec<MediaId> = (100..120u64).map(|i| png(&mut db, i)).collect();
		for (n, id) in ids.iter().enumerate() {
			db.record_version(*id, key(n), entry(100, n as u64 + 1));
		}
		assert_eq!(
			db.conversion_bytes(),
			db.conversion_bytes_recount(),
			"the running total agrees with a full recount"
		);

		// A budget half of what's there, and one "conversion finished" per
		// record — the loop the old pass ran its whole-corpus planner scan
		// inside, once each
		let budget = db.conversion_bytes() / 2;
		let passes = test_counters::get(&test_counters::EVICTIONS);
		let asked = test_counters::get(&test_counters::PLANNER_IN_EVICTION);
		let mut evicted = 0;
		for _ in &ids {
			evicted += db.evict_debounced(budget).len();
		}
		assert_eq!(
			test_counters::get(&test_counters::EVICTIONS) - passes,
			1,
			"twenty completions, one pass"
		);
		assert_eq!(
			test_counters::get(&test_counters::PLANNER_IN_EVICTION) - asked,
			0,
			"and the pass never asks the planner"
		);
		assert_eq!(evicted, 10, "half the artifacts, oldest hit first");
		assert!(db.conversion_bytes() <= budget, "back under budget");
		assert_eq!(db.conversion_bytes(), db.conversion_bytes_recount());
		// The oldest went, the newest stayed
		assert!(
			!db
				.get(ids[0])
				.unwrap()
				.rlock()
				.versions
				.contains_key(&key(0))
		);
		assert!(
			db.get(ids[19])
				.unwrap()
				.rlock()
				.versions
				.contains_key(&key(19))
		);

		// Still over? Doesn't matter — the window hasn't passed
		let passes = test_counters::get(&test_counters::EVICTIONS);
		assert!(db.evict_debounced(1).is_empty(), "debounced");
		assert_eq!(test_counters::get(&test_counters::EVICTIONS), passes);
		// …and a box under budget never runs it at all
		let mut fresh = DB::default();
		let id = png(&mut fresh, 200);
		fresh.record_version(id, key(0), entry(10, 1));
		let passes = test_counters::get(&test_counters::EVICTIONS);
		assert!(fresh.evict_debounced(1_000_000).is_empty());
		assert!(fresh.evict_debounced(0).is_empty(), "0 is still no budget");
		assert_eq!(
			test_counters::get(&test_counters::EVICTIONS),
			passes,
			"under budget, or no budget: no scan"
		);
	}

	/// A record's own policy versions are exempt from the byte budget, and
	/// the exemption is decided when the row is written — including for
	/// rows written before the field existed, which the boot pass stamps.
	#[test]
	fn a_policy_version_is_stamped_at_write_and_at_boot() {
		test_env::init();
		let mut db = DB::default();
		let id = png(&mut db, 210);
		let default_key = VersionString::from("max=2000_2&type=image/webp");
		let crop = VersionString::from("crop=1x1+0+0");
		db.record_version(id, default_key.clone(), VersionInfo::default());
		db.record_version(id, crop.clone(), VersionInfo::default());
		{
			let m = db.get(id).unwrap();
			let m = m.rlock();
			assert!(m.versions[&default_key].policy, "a default is policy");
			assert!(!m.versions[&crop].policy, "an arbitrary crop is not");
		}

		// A savefile from before the field: `policy` defaults to false, and
		// the load stamps it back from the same static tables
		let mut data = DBData::from(&db);
		for m in &mut data.media {
			for info in m.versions.values_mut() {
				info.policy = false;
			}
		}
		let loaded = DB::from(data);
		let m = loaded.get(id).unwrap();
		let m = m.rlock();
		assert!(m.versions[&default_key].policy, "the boot pass stamps it");
		assert!(!m.versions[&crop].policy);
	}

	/// The hardening plan's R9: an interrupted resumable upload is state,
	/// not litter. Boot's reaper takes every other `.part` and leaves the
	/// sliced door's pair alone — until it's older than the history
	/// window, which is nobody's upload anymore.
	#[test]
	fn a_resumable_slice_survives_a_reboot() {
		test_env::init();
		let dir = kurji::test_env::TmpDir::new("def", "resumable");
		let hex = "a".repeat(64);
		let write = |name: &str| {
			let p = dir.path().join(name);
			std::fs::write(&p, b"bytes").unwrap();
			p
		};
		let slice = write(&format!("ingest_{hex}.part"));
		let sidecar = write(&format!("ingest_{hex}.off"));
		let batch = write(&format!("ingest_{hex}_babab_babab.part"));
		let web = write(&format!("{hex}.part"));

		// A boot right now: everything on disk predates it
		clean_parts_in(dir.path(), SystemTime::now());
		assert!(slice.exists(), "the resume point stays");
		assert!(sidecar.exists(), "…and what it's acked, with it");
		assert!(!batch.exists(), "a batch door's spool is a leftover");
		assert!(!web.exists(), "so is the web door's");

		// Past the history window it's litter like the rest
		age(
			&slice,
			Duration::from_secs(*kurji::MEDIA_HISTORY_WINDOW_SECS + 60),
		);
		age(
			&sidecar,
			Duration::from_secs(*kurji::MEDIA_HISTORY_WINDOW_SECS + 60),
		);
		clean_parts_in(dir.path(), SystemTime::now());
		assert!(
			!slice.exists(),
			"nobody is coming back for a 90-day-old upload"
		);
		assert!(!sidecar.exists());
	}

	#[test]
	fn task_from_priority_and_ref() {
		test_env::init();
		let _ref = VersionReference::from((1u64.into(), VersionString::from("max=100x100")));
		let task = Task::from((3, _ref.clone()));
		assert_eq!(task.priority, 3);
		assert_eq!(task._ref, _ref);
		assert!(task.callbacks.is_empty());
	}

	/// An image media owned by `alice`, unshared
	fn png(db: &mut DB, id: u64) -> MediaId {
		test_env::init();
		let mut meta = FileMeta::from(&vec![id as u8, 20, 21]);
		meta._type = "image/png".into();
		db.add(
			Media {
				id: id.into(),
				meta,
				..Default::default()
			},
			"alice".into(),
		)
		.rlock()
		.id
	}

	/// The tier's serde migration (`docs/kurji.md`): a record from before
	/// tiers existed (a flat `shared` bool, no `tier` key) loads on the
	/// counter, shared as it said; a plain record with neither key loads
	/// on the counter too — what every record before this fact existed
	/// was. An old `tier: "kept"` folds to off the counter, and a stray
	/// `shared` on it survives (the old wall — "nowhere to land it" —
	/// retired with the tier that drew it).
	#[test]
	fn a_savefile_from_before_the_counter_loads_unchanged() {
		test_env::init();
		let old: Media = serde_json::from_value(serde_json::json!({
			"id": MediaId::from(1u64).to_quint(),
			"shared": true,
		}))
		.unwrap();
		assert!(DB::on_the_counter(&old));
		assert!(old.shared);

		let plain: Media = serde_json::from_value(serde_json::json!({
			"id": MediaId::from(2u64).to_quint(),
		}))
		.unwrap();
		assert!(DB::on_the_counter(&plain));
		assert!(!plain.shared);

		let kept: Media = serde_json::from_value(serde_json::json!({
			"id": MediaId::from(3u64).to_quint(),
			"tier": "kept",
			"shared": true,
		}))
		.unwrap();
		assert!(!DB::on_the_counter(&kept), "kept folds to off the counter");
		assert!(kept.shared, "the wall retired — the bit survives");

		// Serializing either emits the new wire, never the old `tier` key
		let v = serde_json::to_value(&kept).unwrap();
		assert!(v.get("tier").is_none());
		assert_eq!(v["counted"], false);
		assert_eq!(v["shared"], true);

		let v = serde_json::to_value(&old).unwrap();
		assert_eq!(v["counted"], true);
		assert_eq!(v["shared"], true);
	}

	/// Nothing pre-warms at birth or at boot anymore, on the counter or
	/// off it (`docs/kurji.md`'s seam 1: conversion is demand-driven) —
	/// and putting a record on the counter (or taking it back off) is a
	/// bit flip, zero bytes moving, that no longer schedules anything
	/// either. On-demand building still answers regardless.
	#[test]
	fn nothing_pre_warms_at_birth_boot_or_promotion() {
		test_env::init();
		let mut db = DB::default();
		let mut meta = FileMeta::from(&vec![50u8, 51]);
		meta._type = "image/png".into();
		let id = db
			.add(
				Media {
					id: 50u64.into(),
					meta,
					counted: false,
					..Default::default()
				},
				"alice".into(),
			)
			.rlock()
			.id;
		assert_eq!(db.tasks_len(), 0, "nothing pre-warms off the counter");

		// On demand still answers: a specific request may queue its build
		assert!(matches!(
			db.version_path((id, VersionString::from("type=image/webp")).into()),
			VersionPath::Queue(_)
		));

		let original = db.original_path(id);
		db.put_on_the_counter(id, true, "alice").unwrap();
		assert_eq!(db.tasks_len(), 0, "promotion doesn't schedule either");
		assert!(DB::on_the_counter(&db.get(id).unwrap().rlock()));
		assert_eq!(db.original_path(id), original, "zero bytes moved");

		// Taking it back off the counter doesn't touch `shared` — they're
		// independent facts now
		db.get(id).unwrap().wlock().shared = true;
		db.put_on_the_counter(id, false, "alice").unwrap();
		assert!(!DB::on_the_counter(&db.get(id).unwrap().rlock()));
		assert!(
			db.is_shared(id),
			"the counter and the share bit don't move together"
		);
	}

	#[test]
	fn sharing_is_off_until_the_owner_says_so() {
		test_env::init();
		let mut db = DB::default();
		let id = png(&mut db, 30);

		assert!(!db.is_shared(id), "an id is not a credential");
		assert!(!db.is_shared(999u64.into()), "nor is a made-up one");

		db.get(id).unwrap().wlock().shared = true;
		assert!(db.is_shared(id));
	}

	/// The public tier's whole rule: originals + built artifacts, and the
	/// planner is never touched.
	#[test]
	fn public_reads_never_schedule_a_conversion() {
		test_env::init();
		let mut db = DB::default();
		let id = png(&mut db, 31);
		let original = db.original_path(id);
		// The upload's own pre-warm is already queued; what must not move is
		// this number
		let queued = db.tasks_len();

		// An empty request whose default isn't built: the original, marked
		// provisional — and *not* queued, where `default_version_path` would
		// have queued it
		let (path, is_final, meta) = db
			.public_version_path(id, &VersionString::default())
			.unwrap();
		assert_eq!((path, is_final), (original.clone(), false));
		// …and the original's own row rides along, so the X-Accel offload
		// never opens the file to guess its type (P15)
		assert_eq!(meta.map(|m| m._type), Some("image/png".into()));
		assert_eq!(db.tasks_len(), queued, "public traffic queues nothing");

		// A **definite** key that isn't built: refused, not stood in for —
		// the original's bytes must never answer a URL that named a version,
		// or the body (and its length) changes under that URL as builds land
		let key = VersionString::from("type=image/webp");
		assert!(matches!(
			db.public_version_path(id, &key),
			Err(DbError::NotFound)
		));
		assert_eq!(db.tasks_len(), queued, "and nothing queued");

		// Once the artifact exists (the owner previewed it, or the upload
		// pre-warmed it), the public gets the real thing
		let _ref = VersionReference::from((id, key.clone()));
		let path = _ref.path_out();
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, b"artifact").unwrap();
		db.get(id)
			.unwrap()
			.wlock()
			.versions
			.insert(key.clone(), <_>::default());

		let served = db.public_version_path(id, &key).unwrap();
		assert_eq!(
			(served.0, served.1),
			(path.clone(), true),
			"an already-cached conversion is served, and is the final answer"
		);
		assert!(
			served.2.is_some(),
			"the artifact's row answers for it, so the door never has to sniff"
		);
		assert_eq!(db.tasks_len(), queued);

		// `raw`-equivalent: the original itself is always servable, from the
		// content-addressed store
		let b3 = db.get(id).unwrap().rlock().meta.b3().unwrap();
		assert_eq!(original, blobs::path(&b3));

		// An unknown media is a deterministic refusal, not a queued build
		assert!(matches!(
			db.public_version_path(999u64.into(), &key),
			Err(DbError::NotFound)
		));
		assert_eq!(db.tasks_len(), queued);

		std::fs::remove_file(&path).ok();
	}

	/// The share-link tier is exactly the traffic the X-Accel offload
	/// exists for, and a *stand-in* is the case that used to slip through
	/// it: the ladder answers with some other key's file, so the row this
	/// call already read is the wrong one and the door reopened the file
	/// to sniff it. The rung answers for itself now (the plan's P15).
	///
	/// The stand-in is the **bare** query's alone — a definite key is
	/// answered with its own artifact or refused
	/// ([`DB::public_version_path`]). The empty query resolves to the
	/// record's own default, which is the ask the rung stands in for.
	#[test]
	fn a_public_stand_in_carries_the_row_that_answered_for_it() {
		test_env::init();
		use crate::db::probe::Probe;
		let mut db = DB::default();
		let mut meta = FileMeta::from(&vec![41u8, 42]);
		meta._type = "image/png".into();
		meta.probe = Some(Box::new(Probe {
			width: Some(4000),
			height: Some(4000),
			kind: SourceKind::Raster,
			..Default::default()
		}));
		let id = db
			.add(
				Media {
					id: 41u64.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.rlock()
			.id;

		// The small rung exists; the big one the visitor asks for doesn't
		let rung = VersionString::from("max=500_2&type=image/webp");
		{
			let media = db.get(id).unwrap();
			let mut media = media.wlock();
			let info = media.versions.entry(rung.clone()).or_default();
			info.meta._type = "image/webp".into();
			info.meta.probe = Some(Box::new(Probe {
				width: Some(500),
				height: Some(500),
				kind: SourceKind::Raster,
				..Default::default()
			}));
		}
		let path = VersionReference::from((id, rung.clone())).path_out();
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, b"rung").unwrap();

		let asked = VersionString::default();
		let (served, is_final, meta) = db.public_version_path(id, &asked).unwrap();
		assert_eq!(served, path, "the built rung stands in for the default ask");
		assert!(!is_final, "a stand-in is never the last word");
		assert_eq!(
			meta.map(|m| m._type),
			Some("image/webp".into()),
			"the rung's own row types it — no reopen, no sniff"
		);

		std::fs::remove_file(&path).ok();
	}

	/// A version recorded as failed is an answer about the URL, and stays
	/// one for the public — it must not fall back to handing out the
	/// original for a request that can never mean the original.
	#[test]
	fn a_failed_version_still_refuses_for_public() {
		test_env::init();
		let mut db = DB::default();
		let id = png(&mut db, 32);
		let queued = db.tasks_len();
		let key = VersionString::from("type=image/webp");
		{
			let media = db.get(id).unwrap();
			let mut media = media.wlock();
			media.versions.entry(key.clone()).or_default().error = Some("boom".into());
		}
		assert!(db.public_version_path(id, &key).is_err());
		assert_eq!(db.tasks_len(), queued);
	}

	/// The ledger's split: `size` keeps meaning what it always has (the
	/// gallery's originals + conversions — the quota's number), while
	/// gallery/stowed/conversions cover both wings.
	#[test]
	fn stats_split_the_gallery_the_attic_and_the_conversions() {
		let mut db = DB::default();
		let gallery = db.add(test_media(1, &vec![0u8; 10]), "john".into());
		let kept = db.add(test_media(2, &vec![0u8; 20]), "john".into());
		kept.wlock().counted = false;
		// A conversion on each wing
		let artifact = |size: u64| {
			let mut info = VersionInfo::default();
			info.meta.size = size;
			info
		};
		gallery
			.wlock()
			.versions
			.insert(VersionString::from("max=2000_2"), artifact(5));
		kept
			.wlock()
			.versions
			.insert(VersionString::from("max=2000_2"), artifact(7));

		let stats = db.user_stats("john");
		assert_eq!(stats.size, 15, "the quota's number: curated only, as ever");
		assert_eq!((stats.gallery.count, stats.gallery.size), (1, 10));
		assert_eq!((stats.stowed.count, stats.stowed.size), (1, 20));
		assert_eq!(stats.conversions.size, 12, "derived bytes, both wings");
	}

	/// The caretaker's numbers add up from the indexes alone: places by
	/// record, people by ownership, machines by deduped blob bytes.
	#[test]
	fn the_breakdown_adds_up_places_people_and_machines() {
		let mut db = DB::default();
		let shared_bytes = vec![1u8; 8];
		let a = db.add(test_media(1, &shared_bytes), "john".into());
		db.add_owner(1u64.into(), "nina".into()); // dedup: one record, two owners
		let kept = db.add(test_media(2, &vec![2u8; 4]), "nina".into());
		kept.wlock().counted = false;
		let mut info = VersionInfo::default();
		info.meta.size = 3;
		a.wlock()
			.versions
			.insert(VersionString::from("max=2000_2"), info);

		// Two machines, one blob shared between them — dedup is per machine
		let b3 = BlobHash::from(blake3::hash(&shared_bytes));
		let stat = |size: u64| crate::db::tree::Stat {
			kind: crate::db::tree::EntryKind::File,
			blob: Some(b3),
			size,
			mtime: 0,
			pool: None,
		};
		let tree = db.tree_mut();
		let root = crate::db::tree::Tree::root();
		let laptop = tree
			.ensure_path(root, ["hosts", "laptop", "pics"], "john")
			.unwrap();
		tree.upsert(laptop, "a.jpg", stat(8), "john").unwrap();
		// The same bytes under two names on one machine count once
		tree.upsert(laptop, "copy.jpg", stat(8), "john").unwrap();
		let pc = tree.ensure_path(root, ["hosts", "pc"], "nina").unwrap();
		tree.upsert(pc, "b.jpg", stat(8), "nina").unwrap();

		let b = db.breakdown();
		assert_eq!((b.places.gallery.count, b.places.gallery.size), (1, 8));
		assert_eq!((b.places.stowed.count, b.places.stowed.size), (1, 4));
		assert_eq!(b.places.conversions.size, 3);
		let person = |user: &str| {
			b.people
				.iter()
				.find(|p| p.user == user)
				.map(|p| (p.gallery_size, p.stowed_size))
				.unwrap()
		};
		assert_eq!(person("john"), (8, 0));
		assert_eq!(person("nina"), (8, 4), "each owner holds the file");
		let machine = |host: &str| b.machines.iter().find(|m| m.host == host).unwrap().size;
		assert_eq!(machine("laptop"), 8, "deduped within the machine");
		assert_eq!(machine("pc"), 8);
	}

	/// The share closure's media half: a claim by a public source opens
	/// the read, the grant dies with the claim (or the statement), and
	/// the whole thing rides the savefile and the replay.
	#[test]
	fn public_claims_grant_reads_and_die_with_their_claims() {
		let mut db = DB::default();
		let id: MediaId = 1u64.into();
		db.add(test_media(1, &vec![1u8, 2]), "john".into());
		db.get(id).unwrap().wlock().counted = false;
		assert!(
			!db.public_readable(id),
			"off the counter and unclaimed: dark"
		);

		// A claim alone grants nothing
		db.set_claims(claim("note1"), [id].into());
		assert!(!db.public_readable(id));

		// The service says note1 is public: the read opens — and the
		// record's own `shared` bit never moved (a grant is a separate fact)
		db.reconcile_public(
			"chunk",
			&["note1".into()].into(),
			["note1".into()].into(),
			false,
		);
		assert!(db.public_readable(id));
		assert!(!db.is_shared(id), "a grant is not the bit");

		// The savefile carries it
		let json = serde_json::to_string(&DBData::from(&db)).unwrap();
		let reloaded: DB = serde_json::from_str(&json).unwrap();
		assert!(reloaded.public_readable(id));

		// …and the replay path speaks it too
		let mut fresh: DB = serde_json::from_str(&json).unwrap();
		fresh.apply(&Op::PublicSet {
			service: "chunk".into(),
			sources: Default::default(),
		});
		assert!(!fresh.public_readable(id));

		// Flipping public off closes it
		db.reconcile_public("chunk", &["note1".into()].into(), Default::default(), false);
		assert!(!db.public_readable(id));

		// A full statement is authoritative: absent = no longer public
		db.reconcile_public("chunk", &Default::default(), ["note1".into()].into(), true);
		assert!(db.public_readable(id));
		db.reconcile_public("chunk", &Default::default(), Default::default(), true);
		assert!(!db.public_readable(id));

		// The claim going away closes it even while the statement stands
		db.reconcile_public("chunk", &Default::default(), ["note1".into()].into(), true);
		assert!(db.public_readable(id));
		db.set_claims(claim("note1"), Default::default());
		assert!(!db.public_readable(id), "a grant dies with its claim");
	}

	/// **A rows-only commit mints no counter** — and so never walks the
	/// op-log for one. The hit flusher's write every five seconds and the
	/// boot backfill are rows alone; `stamp` must not ask the spine for a
	/// counter it has no op to spend it on (the fix that took the full-log
	/// parse out of that path).
	#[test]
	fn a_rows_only_commit_mints_no_counter() {
		test_env::init();
		let dir = crate::db::fixture::tmp("def", "rows_only");
		let db = crate::db::fixture::adopted(&dir);

		let held = LockedAtomic::new(RwLock::new(test_media(9, &vec![1u8, 2, 3])));
		let commits = test_counters::get(&test_counters::COMMITS);
		let counters = test_counters::get(&test_counters::COUNTERS);
		db.persist_media(&held, false);
		assert_eq!(
			test_counters::get(&test_counters::COMMITS),
			commits + 1,
			"the rows did commit"
		);
		assert_eq!(
			test_counters::get(&test_counters::COUNTERS),
			counters,
			"…but nothing was stamped, so no counter was minted"
		);

		// A commit that carries an op does mint one — the seam counts real
		// work, not a call that never happens
		db.spine_commit(
			Rows::default(),
			vec![Op::MediaDel { id: 9u64.into() }],
			"anna",
			true,
		);
		assert_eq!(
			test_counters::get(&test_counters::COUNTERS),
			counters + 1,
			"one op, one counter"
		);
	}
}
