use std::{
	collections::{BTreeMap, BTreeSet, HashMap, HashSet},
	path::{Path, PathBuf},
	sync::{Arc, RwLock},
	time::{Duration, SystemTime},
};

use common::{
	utils::{DbError, LockedAtomic, get_secs},
	vreji::log_node,
};
use kurji::{CACHE_FOLDER, MEDIA_FOLDER, MEDIA_HISTORY_WINDOW_SECS, MEDIA_LEGACY_OWNER};
use log::info;
use serde::{Deserialize, Serialize};

use super::{
	Arrived, Breakdown, ClaimSource, DB, DEFAULT_VERSION, INITIAL_VERSIONS, MachineUse,
	Media, MediaId, MediaStats, PersonUse, VersionInfo, blobs,
	oplog::Op,
	plan::{self, Plan, VERSIONS_CAP},
	probe::SourceKind,
	spine::Rows,
	taken::{self, Taken},
	task::Task,
	tree,
	version::{VersionPath, VersionReference, VersionString},
	views,
};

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
	pub fn new_id(&self) -> MediaId {
		let mut id;
		let mut i = 0;
		loop {
			id = Default::default();
			if !self.media.contains_key(&id) {
				break;
			}
			if i > 10 {
				panic!("ID clashing too much");
			}
			i += 1;
		}
		id
	}

	/// Resolves a version to a servable path, via the planner: the original when it
	/// already satisfies the request, an existing artifact when one fits, a queued
	/// conversion otherwise. Files that went missing (cache wipes, ...) transparently
	/// turn into a re-conversion request.
	pub fn version_path(&self, _ref: VersionReference) -> VersionPath {
		let Some(media) = self.get(_ref.id) else {
			return VersionPath::Failed(format!("Media {} not found", _ref.id).into());
		};

		// Plan under the read lock, then drop it: resolving a hit bumps the
		// artifact's count, which needs the media's own write lock
		let id;
		let plan = {
			let media = media.read().unwrap();
			id = media.id;
			let request = match _ref.version.to_version() {
				Ok(v) => v,
				Err(e) => return VersionPath::Failed(e),
			};
			plan::plan(&media.meta, &request, &media.versions)
		};
		match plan {
			Plan::ServeOriginal => VersionPath::Ready(media.read().unwrap().original_path()),
			Plan::Invalid(e) => VersionPath::Failed(e),
			Plan::ServeExisting(key) => self.resolve_key(&media, id, key),
			Plan::Remux(v) | Plan::Transcode(v) => self.resolve_key(&media, id, (&v).into()),
		}
	}

	/// Ids of media the probe sweep still owes a visit: no probe yet
	/// (legacy uploads, pre-sweep), or one from before dates, tags or the
	/// phash were read ([`probe::Probe::date_read`],
	/// [`probe::Probe::tags_read`], [`probe::Probe::phash_read`]) — tags
	/// matter to audio alone and the phash to rasters alone, so only
	/// their own kind goes back for them.
	pub fn unprobed(&self) -> Vec<MediaId> {
		self
			.media
			.values()
			.filter(|m| {
				let m = m.read().unwrap();
				m.meta.probe.as_ref().map_or(true, |p| {
					!p.date_read
						|| (!p.tags_read && p.kind == SourceKind::Audio)
						|| (!p.phash_read && p.kind == SourceKind::Raster)
				})
			})
			.map(|m| m.read().unwrap().id)
			.collect()
	}
	/// Queues default version if it hasn't been built, returning the Path to the original.
	/// Or returns the path to the default version. This is guranteed to always return a path.
	///
	/// The flag says whether that path is the *final* answer for this request.
	/// It isn't when we're falling back while the default builds — and a
	/// fallback must not be cached for a year, or the first viewer's browser
	/// pins it forever. The eta rides along as `x-upgrade-eta`, so the viewer
	/// can upgrade in place.
	pub fn default_version_path(&mut self, id: MediaId) -> (PathBuf, bool, Option<f32>) {
		let mut is_final = true;
		// Check if the media exists
		if let Some(media) = self.get(id) {
			let default_version = self.default_version_of(&media.read().unwrap());
			// Check if there's any default version for this media
			if let Some(default_version) = default_version {
				match self.version_path((id, default_version.to_owned()).into()) {
					VersionPath::Ready(path) => return (path, true, None),
					VersionPath::Queue(_ref) => {
						// The ladder's promise holds for the default too: for a
						// source whose original no element can render (an svg or a
						// camera raw — the kinds whose default *is* a render), an
						// already-built rung is an answer and the original is not.
						let standin = self.standin_path(&_ref);
						let eta = self.build_eta(id, &_ref.version);
						self.queue((0, _ref).into());
						if let Some(standin) = standin {
							return (standin, false, Some(eta));
						}
						is_final = false;
					},
					// A recorded failure is retried at next boot, so it may yet change
					VersionPath::Failed(_) => is_final = false,
				}
			}
		}

		(self.original_path(id), is_final, None)
	}

	/// Where media `id`'s original bytes live: the blob store when the
	/// record knows its full hash, the legacy flat file until the boot
	/// migration fills it in. Unknown ids resolve to the legacy path —
	/// which won't exist, so opening it stays the 404 it always was.
	pub fn original_path(&self, id: MediaId) -> PathBuf {
		self
			.get(id)
			.map(|m| m.read().unwrap().original_path())
			.unwrap_or_else(|| blobs::legacy_path(id))
	}

	/// The version an empty request resolves to for this media, if any.
	///
	/// Most specific criteria wins: with both `audio` and `audio/mpeg`
	/// present, a `find_map` over the HashMap would pick
	/// nondeterministically.
	fn default_version_of(&self, media: &Media) -> Option<VersionString> {
		DEFAULT_VERSION
			.iter()
			.filter(|(criteria, _)| criteria.matches(media))
			.max_by_key(|(criteria, _)| criteria.specificity())
			.map(|(_, version)| version.to_owned())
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
			.map(|media| media.read().unwrap().shared)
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
	/// The consequence is that the public tier's answer only ever improves:
	/// the moment the owner (or the upload's own pre-warm) builds a
	/// version, visitors get it. Nothing they do makes one exist.
	///
	/// `Err` is reserved for requests that can never be satisfied — an
	/// unknown media, an impossible version — which are deterministic
	/// answers about the URL, not "come back later".
	pub fn public_version_path(
		&self,
		id: MediaId,
		version: &VersionString,
	) -> Result<(PathBuf, bool), DbError> {
		let media = self.get(id).ok_or(DbError::NotFound)?;
		let original = media.read().unwrap().original_path();

		let wanted = if version.0.is_empty() {
			// An empty request means "whatever this media's default is";
			// with no default there is nothing but the original
			match self.default_version_of(&media.read().unwrap()) {
				Some(v) => v,
				None => return Ok((original, true)),
			}
		} else {
			version.to_owned()
		};

		match self.version_path((id, wanted).into()) {
			VersionPath::Ready(path) => Ok((path, true)),
			VersionPath::Failed(e) => Err(e),
			// The one branch that matters: not built, and we won't build it.
			// A rung that already exists still beats the heavyweight original
			VersionPath::Queue(_ref) => {
				Ok((self.standin_path(&_ref).unwrap_or(original), false))
			},
		}
	}

	/// The best already-built stand-in for a queued version, or `None` when
	/// the item is genuinely cold — see [`plan::standin`] for what qualifies.
	///
	/// `&self` on purpose: serving a stand-in must never schedule work. The
	/// caller decides whether the real build gets queued behind it.
	pub fn standin_path(&self, _ref: &VersionReference) -> Option<PathBuf> {
		let media = self.get(_ref.id)?;
		let request = _ref.version.to_version().ok()?;
		let standin = {
			let media = media.read().unwrap();
			plan::standin(&media.meta, &request, &media.versions)?
		};
		let path = match &standin {
			plan::Standin::Artifact(key) => {
				VersionReference::from((_ref.id, key.clone())).path_out()
			},
			plan::Standin::Original => media.read().unwrap().original_path(),
		};
		if !path.exists() {
			return None;
		}
		// Serving it is usage: keep the eviction ledger honest
		if let plan::Standin::Artifact(key) = &standin {
			if let Some(info) = media.write().unwrap().versions.get_mut(key) {
				info.count += 1;
				info.last_hit = get_secs();
			}
			self.persist_media(&media, false);
		}
		Some(path)
	}

	/// Roughly how long a cold build of `version` will take, for the long-build
	/// UX (`202 + Retry-After` instead of holding the connection). Media we don't
	/// have costs nothing to not build.
	pub fn build_eta(&self, id: MediaId, version: &VersionString) -> f32 {
		self.get(id).map_or(0., |media| {
			let media = media.read().unwrap();
			plan::build_eta(&media.meta, &version.to_version().unwrap_or_default())
		})
	}

	/// The deque is kept sorted by priority (descending) at all times, so
	/// enqueueing is a partition point and an insert — never a full sort
	/// under the write lock (a batch ingest queues thousands of these).
	pub fn queue(&mut self, task: Task) {
		match self.task_queue.iter().position(|v| v._ref == task._ref) {
			Some(i) => {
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
			},
			None => {
				info!("Scheduled task {}.", task._ref);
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
				self.task_queue.insert(at, task);
				// New work: ring the conversion service so it starts now, not at
				// the next poll — 5 seconds of dispatch lag on an idle box used
				// to dwarf the build itself
				self.task_wake.notify_one();
			},
		}
	}

	/// This media's own policy-driven versions ([`INITIAL_VERSIONS`]),
	/// queued at background priority if they aren't already servable.
	/// Never called at birth or at boot anymore (`docs/kurji.md`,
	/// "the scheduling job — survives, keyed by demand instead") — only
	/// [`DB::prewarm`], on a view's or a mount's say-so.
	fn _prewarm_one(&mut self, media: &LockedAtomic<Media>) {
		let id = media.read().unwrap().id;

		// Which criteria apply is decided up front, with the read guard scoped
		// to that decision: `version_path` takes the media's *write* lock to
		// bump counts, and std locks aren't reentrant.
		let wanted = {
			let m = media.read().unwrap();
			INITIAL_VERSIONS
				.iter()
				.filter(|(criteria, _)| criteria.matches(&m))
				.flat_map(|(_, queries)| queries.iter().map(|q| q.version.clone()))
				.collect::<Vec<_>>()
		};

		for version in wanted {
			// If the version isn't readily servable
			if let VersionPath::Queue(_ref) = self.version_path((id, version).into()) {
				self.queue((0, _ref).into())
			}
		}
	}
	/// The demand signal (`docs/kurji.md`'s seam 1 gate): a view's page or
	/// a mount's fault-in asks for these ids' derivables, queued at
	/// background priority — below a live viewer's own wait, above
	/// nothing. Never at add, never at boot, and never gated on
	/// [`DB::on_the_counter`]: whoever calls this already decided what's
	/// worth warming (the gallery's page, a rendered view, a mount's
	/// `open()`). An id nobody holds anymore is skipped, not an error.
	pub fn prewarm(&mut self, ids: &[MediaId]) {
		let medias: Vec<_> = ids.iter().filter_map(|id| self.get(*id)).collect();
		for m in &medias {
			self._prewarm_one(m);
		}
	}
	pub fn get(&self, id: MediaId) -> Option<LockedAtomic<Media>> {
		self.media.get(&id).map(|v| v.to_owned())
	}
	/// The gallery listing: on the counter only. The rest (`docs/kurji.md`'s
	/// backdrop) has no listing anywhere yet — its own read-only door is
	/// M2b — and every existing view goes through here, which is what
	/// keeps that true.
	pub fn get_all(&self, user: &str) -> Vec<LockedAtomic<Media>> {
		self
			.by_owner
			.get(user)
			.map(|v| {
				v.iter()
					.filter_map(|v| v.upgrade())
					.filter(|m| Self::on_the_counter(&m.read().unwrap()))
					.collect()
			})
			.unwrap_or_default()
	}
	/// The user's ledger, both wings. Quota accounting rides `size`, which
	/// stays curated-only (originals + conversions), as ever — the attic
	/// doesn't count against the gallery's quota. The gallery/stowed/
	/// conversions split covers everything they own; see [`MediaStats`].
	pub fn user_stats(&self, user: &str) -> MediaStats {
		self
			.by_owner
			.get(user)
			.map(|v| v.iter().collect())
			.unwrap_or_default()
	}

	/// Everything `user` owns, both wings — the timeline's population.
	/// The gallery listings stay [`DB::get_all`] (curated only).
	pub fn owned(&self, user: &str) -> Vec<LockedAtomic<Media>> {
		self
			.by_owner
			.get(user)
			.map(|v| v.iter().filter_map(|v| v.upgrade()).collect())
			.unwrap_or_default()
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

	/// One ownership onto the cursor index — [`DB::add`]/[`DB::add_owner`]
	/// and the op-log's replay, wherever a weak ref joins `by_owner`.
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
	pub fn add(&mut self, mut media: Media, owner: String) -> LockedAtomic<Media> {
		let _media;
		let is_new = !self.media.contains_key(&media.id);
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
			let existing_id = existing.read().unwrap().id;
			// An empty name fills from the newcomer, as the doors' fast path does
			if !media.name.is_empty() && existing.read().unwrap().name.is_empty() {
				self.patch(existing_id, Some(media.name), None, None).ok();
			}
			return self
				.add_owner(existing_id, owner)
				.expect("just found by hash");
		}
		if is_new {
			media.created = get_secs();
			let id = media.id;
			if let Some(b3) = media.meta.b3() {
				self.index_hash(b3, id);
			}
			_media = LockedAtomic::new(RwLock::new(media));
			self.media.insert(id, _media.clone());
		} else {
			_media = self.media.get(&media.id).unwrap().to_owned();
		}
		let id = _media.read().unwrap().id;

		let _media_weak = Arc::downgrade(&_media);
		let medias = self.by_owner.entry(owner.clone()).or_default();
		let owner_added = if medias.iter().any(|v| v.ptr_eq(&_media_weak)) {
			false
		} else {
			medias.push(_media_weak);
			true
		};
		// A dated record feeds this owner's timeline index
		let taken_ts = _media.read().unwrap().taken.map(|t| t.ts);
		if owner_added {
			self.owner_ids_add(&owner, id);
			if let Some(ts) = taken_ts {
				self.taken_index_add(&owner, id, ts);
			}
		}

		// The write-through: the record row (fresh only), the owner row, the
		// journal. The batch lane — an ingest lands thousands of these per
		// request and the door ends with one barrier.
		if self.spine.is_some() && (is_new || owner_added) {
			let mut rows = Rows::default();
			let mut ops = vec![];
			if is_new {
				let snapshot = _media.read().unwrap().clone();
				rows.records_put.push(snapshot.clone());
				ops.push(Op::MediaAdd {
					media: Box::new(snapshot),
					owner: owner.clone(),
				});
			} else {
				ops.push(Op::OwnerAdd {
					id,
					owner: owner.clone(),
				});
			}
			rows.owners_put.push((owner.clone(), id));
			if owner_added {
				if let Some(ts) = taken_ts {
					rows.taken_put.push((owner.clone(), ts, id));
				}
			}
			self.spine_commit(rows, ops, &owner, false);
		}

		_media
	}
	/// The hand's verb (`docs/kurji.md`: "the record was put there by a
	/// hand"): sets [`Media::counted`], one of the two facts
	/// [`DB::on_the_counter`] checks. Zero bytes move either way, and
	/// nothing here schedules a build anymore — warmth follows demand
	/// ([`DB::prewarm`]), not this flag. `shared` is a fact of its own and
	/// never moves with it.
	///
	/// **The fence's write-time half of the promotion, too** (`docs/
	/// kurji.md`'s write-semantics table): every current owner's "added by
	/// hand" starter gets `id` fenced in (or out) right alongside the flag
	/// — a hand promotion has somewhere to record itself that a
	/// view-based renderer (a mount, a view's `/edge`) can see, not only
	/// the legacy gallery predicate. `on_the_counter` itself still reads
	/// `counted` (it's exercised as a bare-`Media`, DB-free predicate
	/// elsewhere — see its own doc), so this keeps the two in step rather
	/// than retiring one; ids `owner` no longer holds are skipped, same as
	/// [`DB::resolve_view`]'s own guard.
	pub fn put_on_the_counter(
		&mut self,
		id: MediaId,
		counted: bool,
	) -> Result<(), DbError> {
		let media = self.get(id).ok_or(DbError::NotFound)?;
		{
			let mut m = media.write().unwrap();
			if m.counted == counted {
				return Ok(());
			}
			m.counted = counted;
		}
		if self.spine.is_some() {
			let mut rows = Rows::default();
			rows.records_put.push(media.read().unwrap().clone());
			self.spine_commit(rows, vec![Op::CounterSet { id, counted }], "", true);
		}
		for owner in self.owners_of(id) {
			self.ensure_starters(&owner);
			let Some(mut view) = self
				.views
				.values()
				.find(|v| v.owner == owner && v.starter && v.name == "added by hand")
				.cloned()
			else {
				continue;
			};
			let mut changed = false;
			if counted {
				if !view.fence.in_.contains(&id) {
					view.fence.in_.push(id);
					changed = true;
				}
				if view.fence.out.contains(&id) {
					view.fence.out.retain(|x| *x != id);
					changed = true;
				}
			} else {
				if view.fence.in_.contains(&id) {
					view.fence.in_.retain(|x| *x != id);
					changed = true;
				}
				if views::Filter::Arrival(Arrived::Drop)
					.matches_local(&media.read().unwrap(), &views::Local::default())
					&& !view.fence.out.contains(&id)
				{
					view.fence.out.push(id);
					changed = true;
				}
			}
			if changed {
				self.persist_view(&view);
			}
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
	pub fn patch(
		&mut self,
		id: MediaId,
		name: Option<String>,
		shared: Option<bool>,
		taken: Option<Option<Taken>>,
	) -> Result<Media, DbError> {
		self.patch_with(id, name, shared, taken, true)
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
	) -> Result<Media, DbError> {
		let media = self.get(id).ok_or(DbError::NotFound)?;
		let (snapshot, old_taken, new_taken) = {
			let mut m = media.write().unwrap();
			let renamed = name.as_ref().is_some_and(|v| *v != m.name);
			if let Some(v) = &name {
				m.name = v.clone();
			}
			if let Some(v) = shared {
				if v && !DB::on_the_counter(&m) {
					// A refusal, not a fault: `Custom` is the one variant that
					// answers 500 (`common::utils`), and a person asking to share
					// something is owed the sentence, not a server error.
					return Err(DbError::Refused(
						"That one's in the attic — nobody put it out. Add it to a \
						 view first, then you can share it."
							.into(),
					));
				}
				m.shared = v;
			}
			let old = m.taken;
			let new = match taken {
				Some(set) => set.or_else(|| taken::derive(&m.meta, &m.name)),
				None
					if renamed && !old.is_some_and(|t| t.confidence != taken::Confidence::Name) =>
				{
					taken::derive(&m.meta, &m.name)
				},
				None => old,
			};
			m.taken = new;
			(m.clone(), old, new)
		};
		// The outcome, when the date moved — what the journal carries, so a
		// replay lands the same date without re-deriving
		let taken = (new_taken != old_taken).then_some(new_taken);
		let owners = if taken.is_some() {
			let owners = self.owners_of(id);
			for owner in &owners {
				if let Some(t) = old_taken {
					self.taken_index_del(owner, id, t.ts);
				}
				if let Some(t) = new_taken {
					self.taken_index_add(owner, id, t.ts);
				}
			}
			owners
		} else {
			vec![]
		};
		if name.is_some() || shared.is_some() || taken.is_some() {
			let mut rows = Rows::default();
			rows.records_put.push(snapshot.clone());
			if taken.is_some() {
				for owner in &owners {
					if let Some(t) = old_taken {
						rows.taken_del.push((owner.clone(), t.ts, id));
					}
					if let Some(t) = new_taken {
						rows.taken_put.push((owner.clone(), t.ts, id));
					}
				}
			}
			self.spine_commit(
				rows,
				vec![Op::MediaPatch {
					id,
					name,
					shared,
					taken,
				}],
				"",
				durable,
			);
		}
		Ok(snapshot)
	}

	/// Adds `owner` as an additional owner of an existing media
	/// (used when an upload dedups to already-stored content).
	pub fn add_owner(&mut self, id: MediaId, owner: String) -> Option<LockedAtomic<Media>> {
		let media = self.get(id)?;
		let media_weak = Arc::downgrade(&media);
		let medias = self.by_owner.entry(owner.clone()).or_default();
		if medias.iter().any(|v| v.ptr_eq(&media_weak)) {
			return Some(media);
		}
		medias.push(media_weak);
		self.owner_ids_add(&owner, id);
		let taken_ts = media.read().unwrap().taken.map(|t| t.ts);
		if let Some(ts) = taken_ts {
			self.taken_index_add(&owner, id, ts);
		}
		let mut rows = Rows::default();
		rows.owners_put.push((owner.clone(), id));
		if let Some(ts) = taken_ts {
			rows.taken_put.push((owner.clone(), ts, id));
		}
		self.spine_commit(
			rows,
			vec![Op::OwnerAdd {
				id,
				owner: owner.clone(),
			}],
			&owner,
			false,
		);
		Some(media)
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
		let Some(t) = self.by_hash.get_mut(b3) else {
			return;
		};
		if t.others == 0 {
			self.by_hash.remove(b3);
			return;
		}
		t.others -= 1;
		if t.id != id {
			return;
		}
		// The row's record left: a sibling answers from now on. The scan is
		// for history's twins only — dedup never makes any
		let survivor = self.media.values().find_map(|m| {
			let m = m.read().unwrap();
			(m.id != id && m.meta.b3() == Some(*b3)).then_some(m.id)
		});
		match survivor {
			Some(next) => t.id = next,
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
	/// Unlinks a blob the index no longer holds — the delete's last step,
	/// after [`DB::del`] took the last tenant off. The check and the unlink
	/// are one critical section: call it under the guard (a read guard is
	/// enough — [`DB::add`] and [`DB::add_owner`] need the write lock, so
	/// no record for these bytes can be born, or joined, between the look
	/// and the unlink). MEDIA-1b's ledger: the door used to look under one
	/// guard and unlink after an await, and a record born in that gap
	/// pointed at nothing; now that record's door settles its temp under
	/// the same guard ([`blobs::settle`]), so the two orders are the only
	/// two. Answers whether the file went.
	pub fn release_blob(&self, b3: &super::meta::BlobHash) -> Result<bool, DbError> {
		if self.by_hash.contains_key(b3) {
			return Ok(false);
		}
		std::fs::remove_file(blobs::path(b3))
			.map(|_| true)
			.map_err(|_| DbError::from("File not found"))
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
			for callback in task.callbacks {
				callback.send(Err(DbError::NotFound)).ok();
			}
		}
	}

	// ── the date ladder's index (super::taken) ───────────────────────

	/// One owner's dated records, newest capture first; `before` is an
	/// exclusive bound on the timestamp — the timeline's cursor.
	pub fn dated_desc<'a>(
		&'a self,
		user: &str,
		before: Option<i64>,
	) -> impl Iterator<Item = LockedAtomic<Media>> + 'a {
		use std::ops::Bound::{Excluded, Unbounded};
		let upper = match before {
			Some(b) => Excluded((b, MediaId::from(u64::MIN))),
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

	/// Every owner of every record, one scan — the backfill's batch helper
	/// (a per-record scan would be quadratic).
	pub(crate) fn owners_map(&self) -> HashMap<MediaId, Vec<String>> {
		let mut map: HashMap<MediaId, Vec<String>> = Default::default();
		for (owner, medias) in &self.by_owner {
			for m in medias.iter().filter_map(|w| w.upgrade()) {
				map
					.entry(m.read().unwrap().id)
					.or_default()
					.push(owner.clone());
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
		self.by_owner.keys().cloned().collect()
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
		let old = media.read().unwrap().taken;
		if old == taken {
			return;
		}
		media.write().unwrap().taken = taken;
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
			rows.records_put.push(media.read().unwrap().clone());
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
		self.media.contains_key(&id)
			&& self.owner_ids(user).is_some_and(|ids| ids.contains(&id))
	}
	/// The version keys this media's defaults resolve to.
	///
	/// These are what every viewer lands on, so they're exempt from eviction:
	/// evicting one just means rebuilding it on the next page load, forever.
	/// Resolved through the planner rather than compared as raw strings, because
	/// a stored default (`c_v=h264&…`) and the key it actually builds (fully
	/// specified) aren't the same string.
	fn protected_keys(&self, media: &Media) -> HashSet<VersionString> {
		DEFAULT_VERSION
			.iter()
			.filter(|(criteria, _)| criteria.matches(media))
			.map(|(_, version)| version.to_owned())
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
				let media = media.read().unwrap();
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
			let mut media = media.write().unwrap();
			media.versions.insert(key.clone(), info);
			if media.versions.len() <= VERSIONS_CAP {
				None
			} else {
				let protected = self.protected_keys(&media);
				media
					.versions
					.iter()
					.filter(|(k, _)| **k != key && !protected.contains(*k))
					.min_by_key(|(_, info)| (info.count, std::cmp::Reverse(info.meta.size)))
					.map(|(k, _)| k.clone())
					.map(|victim| {
						info!("Evicting version {victim} of {id}, {} kept.", VERSIONS_CAP);
						media.versions.remove(&victim);
						VersionReference::from((id, victim)).path_out()
					})
			}
		};
		// A finished conversion is real work — its row goes durable at once.
		// Derived, so no journal entry (see `super::oplog`).
		self.persist_media(&media, true);
		let mut evicted: Vec<PathBuf> = evicted.into_iter().collect();
		evicted.extend(self.evict_cache_to_budget());
		evicted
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
	fn evict_cache_to_budget(&self) -> Vec<PathBuf> {
		self.evict_over_budget(kurji::cache_max_bytes())
	}

	/// [`DB::evict_cache_to_budget`]'s pass, taking the budget as a
	/// parameter rather than asking the knob — so the eviction order and
	/// the byte arithmetic are testable without a setting no test can vary
	/// mid-process.
	fn evict_over_budget(&self, budget: u64) -> Vec<PathBuf> {
		if budget == 0 {
			return vec![];
		}
		struct Candidate {
			id: MediaId,
			key: VersionString,
			size: u64,
			last_hit: u64,
		}
		let mut total = 0u64;
		let mut candidates = vec![];
		for (id, media) in &self.media {
			let media = media.read().unwrap();
			let protected = self.protected_keys(&media);
			for (key, info) in &media.versions {
				total += info.meta.size;
				if !protected.contains(key) {
					candidates.push(Candidate {
						id: *id,
						key: key.clone(),
						size: info.meta.size,
						last_hit: info.last_hit,
					});
				}
			}
		}
		if total <= budget {
			return vec![];
		}
		candidates.sort_by_key(|c| (c.last_hit, std::cmp::Reverse(c.size)));
		let mut evicted = vec![];
		for c in candidates {
			if total <= budget {
				break;
			}
			let Some(media) = self.get(c.id) else {
				continue;
			};
			let removed = media.write().unwrap().versions.remove(&c.key).is_some();
			if removed {
				total = total.saturating_sub(c.size);
				self.persist_media(&media, true);
				info!(
					"Evicting version {} of {} over the {budget}-byte cache budget.",
					c.key, c.id
				);
				evicted.push(VersionReference::from((c.id, c.key)).path_out());
			}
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
	fn has_user_owner(&self, media: &LockedAtomic<Media>) -> bool {
		let media_weak = Arc::downgrade(media);
		self
			.by_owner
			.values()
			.flatten()
			.any(|v| v.ptr_eq(&media_weak))
	}

	/// Removes a record nothing owns and nothing claims. `None` when it's
	/// still wanted, or was never here. The caller deletes the files.
	fn collect_orphan(&mut self, id: MediaId) -> Option<LockedAtomic<Media>> {
		let media = self.get(id)?;
		if self.claims.contains_key(&id) || self.has_user_owner(&media) {
			return None;
		}
		self.purge_tasks(id);
		let media = self.media.remove(&id)?;
		self.owner_ids_purge(id);
		if let Some(b3) = media.read().unwrap().meta.b3() {
			self.unindex_hash(&b3, id);
		}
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
		let removed = self.set_claims_mem(source.clone(), ids.clone());
		if self.spine.is_some() {
			let mut rows = Rows::default();
			for id in old.union(&ids) {
				match self.claims.get(id) {
					Some(sources) => rows
						.claims_put
						.push((*id, serde_json::to_vec(sources).unwrap_or_default())),
					None => rows.claims_del.push(*id),
				}
			}
			let mut ops = vec![Op::ClaimsSet {
				service: source.service.clone(),
				referrer: source.id.clone(),
				ids,
			}];
			for media in &removed {
				let id = media.read().unwrap().id;
				rows.records_del.push(id);
				ops.push(Op::MediaDel { id });
			}
			// The batch lane: a full reconcile is many statements, and the
			// claims door ends with one barrier
			self.spine_commit(rows, ops, &source.service, false);
		}
		removed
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
			let mut rows = Rows::default();
			rows.public_put =
				Some(serde_json::to_vec(&self.public_sources).unwrap_or_default());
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
		// Get media
		let media = self.get(id).ok_or(DbError::NotFound)?;
		// Check that media belongs to owner
		if !self.is_owner(id, user) {
			return Err(DbError::AuthError);
		}
		let media_weak = Arc::downgrade(&media);

		// Remove this user's ownership — their timeline row goes with it
		if let Some(medias) = self.by_owner.get_mut(user) {
			medias.retain(|v| !v.ptr_eq(&media_weak));
		}
		self.owner_ids_del(user, id);
		let taken_ts = media.read().unwrap().taken.map(|t| t.ts);
		if let Some(ts) = taken_ts {
			self.taken_index_del(user, id, ts);
		}
		let mut rows = Rows::default();
		rows.owners_del.push((user.into(), id));
		if let Some(ts) = taken_ts {
			rows.taken_del.push((user.into(), ts, id));
		}
		let mut ops = vec![Op::OwnerDel {
			id,
			owner: user.into(),
		}];
		let owners_left = self
			.by_owner
			.values()
			.flatten()
			.any(|v| v.ptr_eq(&media_weak));
		if owners_left || self.claims.contains_key(&id) {
			self.spine_commit(rows, ops, user, true);
			return Ok(None);
		}

		// No owners left: the media goes, and its pending work with it —
		// answered, not dropped
		self.purge_tasks(id);
		let media = self
			.media
			.remove(&id)
			.expect("Media has to exist, we just used it.");
		self.owner_ids_purge(id);
		if let Some(b3) = media.read().unwrap().meta.b3() {
			self.unindex_hash(&b3, id);
		}
		rows.records_del.push(id);
		ops.push(Op::MediaDel { id });
		self.spine_commit(rows, ops, user, true);

		Ok(Some(media))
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

	/// Serves a built version's cache file, or asks to (re)build it when missing.
	///
	/// Every artifact hit passes through here, so this is where the use count gets
	/// bumped — eviction (P4) needs real usage data more than it needs elegance.
	fn resolve_key(
		&self,
		media: &LockedAtomic<Media>,
		id: MediaId,
		key: VersionString,
	) -> VersionPath {
		let _ref = VersionReference::from((id, key));
		let path = _ref.path_out();
		if path.exists() {
			if let Some(info) = media.write().unwrap().versions.get_mut(&_ref.version) {
				info.count += 1;
				info.last_hit = get_secs();
			}
			// A count is a hint: the row rides the batch lane, made durable
			// by whichever durable commit comes next
			self.persist_media(media, false);
			VersionPath::Ready(path)
		} else {
			VersionPath::Queue(_ref)
		}
	}

	// ── the write-through (M0b) — memory mutates, the spine follows ───────

	/// Hands rows + ops to the spine, when there is one, and answers the
	/// op-log seqs it wrote. `DB`s without a spine (every unit test, exactly
	/// the savefile-era shape) skip it and answer nothing.
	pub(crate) fn spine_commit(
		&self,
		rows: Rows,
		ops: Vec<Op>,
		actor: &str,
		durable: bool,
	) -> Vec<u64> {
		if let Some(spine) = &self.spine {
			spine.commit(rows, ops, actor, durable)
		} else {
			Vec::new()
		}
	}

	/// Re-writes one record's row — for derived facts (counts, probes,
	/// learned hashes, finished versions) that ride the state table but
	/// never the op-log. `durable: false` is the hint lane.
	pub(crate) fn persist_media(&self, media: &LockedAtomic<Media>, durable: bool) {
		if self.spine.is_none() {
			return;
		}
		let mut rows = Rows::default();
		rows.records_put.push(media.read().unwrap().clone());
		self.spine_commit(rows, vec![], "", durable);
	}

	/// One durable, empty commit — a door's end-of-request fsync for the
	/// batch lane. A no-op without a spine.
	pub fn persist_barrier(&self) {
		if let Some(spine) = &self.spine {
			spine.barrier();
		}
	}

	/// Drains the tree's outbox into one commit: rows + ops, one fsync for
	/// a whole ingest batch. The doors call it on every exit path that
	/// could have mutated — un-flushed dirt isn't lost, it just waits for
	/// the next flush, under that flush's actor. Answers the op-log seqs it
	/// wrote, so a door can hand its caller the exact changes to undo.
	pub fn flush_tree(&mut self, actor: &str) -> Vec<u64> {
		let ops = self.tree.take_dirt();
		if ops.is_empty() || self.spine.is_none() {
			return Vec::new();
		}
		let mut rows = Rows::default();
		for op in &ops {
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
		self.spine_commit(rows, ops, actor, true)
	}

	/// The spine, once [`super::spine::boot`] attached it — the op-log
	/// readers' and the seal lane's handle.
	pub fn spine(&self) -> Option<std::sync::Arc<super::spine::Spine>> {
		self.spine.clone()
	}

	/// The caretaker's numbers: household bytes by place, person and
	/// machine — the admin door's answer ([`Breakdown`]). Walks the
	/// in-memory indexes (records, owners, the tree), never a file: one
	/// pass over each, live at 100k+ records.
	pub fn breakdown(&self) -> Breakdown {
		let mut out = Breakdown::default();
		// Places: by record, so a three-owner record is one record
		for m in self.media.values() {
			let m = m.read().unwrap();
			let versions: u64 = m.versions.values().map(|v| v.meta.size).sum();
			out.places.conversions.size += versions;
			let place = if Self::on_the_counter(&m) {
				&mut out.places.gallery
			} else {
				&mut out.places.stowed
			};
			place.count += 1;
			place.size += m.meta.size;
		}
		// People: by ownership — each owner holds the file
		out.people = self
			.by_owner
			.iter()
			.map(|(user, medias)| {
				let mut row = PersonUse {
					user: user.clone(),
					gallery_size: 0,
					stowed_size: 0,
				};
				for m in medias.iter().filter_map(|w| w.upgrade()) {
					let m = m.read().unwrap();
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
						} else if let Some(b3) = e.blob {
							if seen.insert(b3) {
								size += e.size;
							}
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
	pub fn trim_oplog(&self) {
		if let Some(spine) = &self.spine {
			let cutoff = get_secs().saturating_sub(*kurji::MEDIA_HISTORY_WINDOW_SECS);
			let removed = spine.oplog_trim(cutoff);
			if removed > 0 {
				info!("Trimmed {removed} op-log entries past the history window.");
			}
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

/// Reaps `*.part` leftovers from uploads that crashed mid-stream — and
/// the sliced door's `*.off` sidecars, which vouch for parts that die
/// with them — the ones written before `since`. Top level only — that's
/// where uploads stage — so it stays cheap at any blob-store size.
pub fn clean_parts(since: SystemTime) {
	clean_parts_in(Path::new(MEDIA_FOLDER.as_str()), since)
}
pub fn clean_parts_in(folder: &Path, since: SystemTime) {
	let Ok(entries) = std::fs::read_dir(folder) else {
		return;
	};
	for entry in entries.flatten() {
		let name = entry.file_name();
		if name
			.to_str()
			.is_some_and(|n| n.ends_with(".part") || n.ends_with(".off"))
			&& older_than(&entry, since)
		{
			info!(
				"Removing leftover partial upload '{}'",
				name.to_string_lossy()
			);
			std::fs::remove_file(entry.path()).ok();
		}
	}
}

/// The one-time move of pre-fanout originals into the blob store: every
/// record that doesn't know its full hash gets its flat file rehashed,
/// linked into the fanout and updated. Driven by the records — no folder
/// scan — so once everyone has moved this is a no-op and boot is instant
/// at any scale.
pub fn migrate_legacy(db: &LockedAtomic<DB>) {
	let pending: Vec<LockedAtomic<Media>> = {
		let db = db.read().unwrap();
		db.media
			.values()
			.filter(|m| m.read().unwrap().meta.b3().is_none())
			.cloned()
			.collect()
	};
	if pending.is_empty() {
		return;
	}
	let mut moved = 0usize;
	for media in pending {
		let (id, old_hash) = {
			let m = media.read().unwrap();
			(m.id, m.meta.hash())
		};
		let flat = blobs::legacy_path(id);
		// Nothing on disk to move: the record keeps answering the 404 it
		// already did, and `load_existing` stays the repair tool for strays
		let Ok(b3) = blobs::hash_file(&flat) else {
			continue;
		};
		if b3.quint() != old_hash {
			log::warn!(
				"Legacy original {id} hashes to {} — its record disagreed; the file wins.",
				b3.hex()
			);
		}
		// Into the store first, record second, flat file last — no window
		// where a request can see neither file
		if let Err(e) = blobs::stage(&flat, &b3) {
			log::warn!("Couldn't move legacy original {id} into the blob store: {e}");
			continue;
		}
		{
			// The record learns its full hash; the dedup index (keyed by it
			// since M0b, so the record wasn't in it yet) gains its row
			let mut db = db.write().unwrap();
			let mut m = media.write().unwrap();
			m.meta.set_b3(b3);
			// …possibly as a tenant: a legacy file that hashes to bytes some
			// record already holds shares that blob from here on
			db.index_hash(b3, id);
		}
		// A learned hash is derived from the bytes themselves — the row
		// updates on the batch lane, no journal entry
		db.read().unwrap().persist_media(&media, false);
		std::fs::remove_file(&flat).ok();
		moved += 1;
	}
	db.read().unwrap().persist_barrier();
	info!("Moved {moved} legacy original(s) into the blob store.");
}

/// The repair tool the boot scan demoted into (docs/anchor.md M0a): adopts
/// originals sitting flat in `MEDIA_FOLDER` that the DB doesn't know — a
/// crash that lost the savefile, a hand-copied file. Not run at boot; the
/// DB is the truth about what exists.
pub fn load_existing(db: LockedAtomic<DB>) {
	clean_parts(SystemTime::now());
	let path = std::path::Path::new(MEDIA_FOLDER.as_str());
	if let Ok(entries) = std::fs::read_dir(path) {
		for entry in entries.flatten() {
			let name = entry.file_name();
			let Some(name) = name.to_str() else { continue };
			let Ok(id) = MediaId::from_quint(name) else {
				continue;
			};
			// Known ids are `migrate_legacy`'s, below
			if db.read().unwrap().get(id).is_some() {
				continue;
			}
			let media = Media::from((id, &entry.path()));
			let Some(b3) = media.meta.b3() else { continue };
			// Same order as the migration: store, record, then the flat file
			if blobs::stage(&entry.path(), &b3).is_err() {
				continue;
			}
			{
				let mut db = db.write().unwrap();
				// Bytes already on record need no record of their own: the
				// stray file was a copy, and the store holds the one blob
				if db.get_by_hash(&b3).is_none() {
					db.add(media, MEDIA_LEGACY_OWNER.clone());
				}
			}
			std::fs::remove_file(entry.path()).ok();
		}
	}
	// Known records still pointing at flat files come along too
	migrate_legacy(&db);
	db.read().unwrap().persist_barrier();
}

/// Removes cache files that no media version references anymore
/// (orphans left by crashes, hash changes, ...) — the ones written
/// before `since`; a younger one is a conversion finishing right now.
pub fn cache_sweep(db: &DB, since: SystemTime) {
	cache_sweep_in(Path::new(CACHE_FOLDER.as_str()), db, since)
}
pub fn cache_sweep_in(cache: &Path, db: &DB, since: SystemTime) {
	let referenced: HashSet<String> = db
		.media
		.values()
		.flat_map(|m| {
			let m = m.read().unwrap();
			m.versions
				.keys()
				.map(|v| VersionReference::from((m.id, v.clone())).filename_out())
				.collect::<Vec<_>>()
		})
		.collect();

	if let Ok(entries) = std::fs::read_dir(cache) {
		for entry in entries.flatten() {
			let name = entry.file_name();
			if let Some(name) = name.to_str() {
				if !referenced.contains(name) && older_than(&entry, since) {
					info!("Removing orphaned cache file '{}'", name);
					std::fs::remove_file(entry.path()).ok();
				}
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

/// The blob GC's sweep (MEDIA-4): a blob in the fanout that `by_hash` — the
/// one index every door keys on — doesn't hold is an orphan. The way one
/// is made is a crash between a land and its add: the door's temp moved
/// into the store, the record never came, and nothing ever looked at the
/// fanout again — silent disk growth nobody could see.
///
/// An orphan is counted at once and collected only past the grace
/// window, [`MEDIA_HISTORY_WINDOW_SECS`] — docs/anchor.md's invariant,
/// GC's grace ≥ the history window, so a within-window undo never points
/// at collected bytes; and, trivially, no in-flight land (seconds old) is
/// ever raced. `hosts/` names hold no bytes (they are provenance, as the
/// delete door already says), and a `tree/` name comes with a record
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
pub fn orphan_sweep_in(
	store: &Path,
	db: &DB,
	since: SystemTime,
	cutoff: SystemTime,
) -> Orphans {
	let mut out = Orphans::default();
	// No records, blobs on disk: a spine that didn't load, not a store
	// full of leftovers. Count, say so, touch nothing.
	let collect = !db.by_hash.is_empty();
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
			if db.by_hash.contains_key(&b3) {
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
	if !collect && out.found > 0 {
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
	if let Some(probe) = &media.meta.probe {
		if !probe.kind.agrees_with(&media.meta._type) {
			media.meta.probe = None;
		}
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
 */
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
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
}

/**
 * Creates a base implementation of RAM data from what was saved
 */
impl From<DBData> for DB {
	fn from(data: DBData) -> Self {
		let media: HashMap<MediaId, LockedAtomic<Media>> = data
			.media
			.into_iter()
			.map(|mut c| {
				heal(&mut c);
				let id = c.id;
				let arc = Arc::new(RwLock::new(c));
				(id, arc)
			})
			.collect();
		let by_owner: HashMap<String, Vec<common::utils::LockedWeak<Media>>> = data
			.by_owner
			.into_iter()
			.map(|(owner, ids)| {
				(
					owner,
					ids
						.into_iter()
						.filter_map(|id| media.get(&id).map(Arc::downgrade))
						.collect(),
				)
			})
			.collect();

		// The timeline's index is derived, like `by_hash`: (ts, id) per owner
		// — and so is the cursor index, `owner_ids`: the ids themselves, in
		// order, off the same weak refs
		let mut by_taken: HashMap<String, BTreeSet<(i64, MediaId)>> = Default::default();
		let mut owner_ids: HashMap<String, BTreeSet<MediaId>> = Default::default();
		for (owner, medias) in &by_owner {
			for m in medias.iter().filter_map(|w| w.upgrade()) {
				let m = m.read().unwrap();
				owner_ids.entry(owner.clone()).or_default().insert(m.id);
				if let Some(t) = m.taken {
					by_taken
						.entry(owner.clone())
						.or_default()
						.insert((t.ts, m.id));
				}
			}
		}

		// One row per blob; twins from history count as tenants, so
		// whichever goes first knows not to take the file
		let mut by_hash: HashMap<super::meta::BlobHash, Tenancy> = Default::default();
		for m in media.values() {
			let m = m.read().unwrap();
			if let Some(b3) = m.meta.b3() {
				index_tenant(&mut by_hash, b3, m.id);
			}
		}

		// The reverse index is derived, so only `claims` is persisted
		let mut by_claim: HashMap<ClaimSource, BTreeSet<MediaId>> = Default::default();
		for (id, sources) in &data.claims {
			for source in sources {
				by_claim.entry(source.clone()).or_default().insert(*id);
			}
		}

		// No pre-warm at load anymore (`docs/kurji.md`'s seam 1: conversion
		// is demand-driven) — a boot mints zero conversions; `DB::prewarm`
		// is the only door that queues one, on a view's or a mount's say-so.
		Self {
			allow_public_post: data.allow_public_post,
			media,
			by_owner,
			owner_ids,
			by_hash,
			claims: data.claims.into_iter().collect(),
			by_claim,
			public_sources: data.public_sources,
			by_taken,
			tree: data.tree,
			views: data.views.into_iter().collect(),
			task_queue: Default::default(),
			task_wake: Default::default(),
			spine: None,
		}
	}
}
/**
 * From a reference because we're saving backups all the time, and it's easier to clone the underlying data
 */
impl From<&DB> for DBData {
	fn from(db: &DB) -> Self {
		Self {
			allow_public_post: db.allow_public_post,
			media: db
				.media
				.values()
				.map(|v| v.read().unwrap().clone())
				.collect(),
			// by_owner: db.by_owner.clone(),
			by_owner: db
				.by_owner
				.iter()
				.map(|(owner, medias)| {
					(
						owner.to_owned(),
						medias
							.iter()
							.filter_map(|v| v.upgrade().map(|v| v.read().unwrap().id))
							.collect(),
					)
				})
				.collect(),
			claims: db.claims.iter().map(|(id, s)| (*id, s.clone())).collect(),
			public_sources: db.public_sources.clone(),
			tree: db.tree.clone(),
			views: db.views.iter().map(|(id, v)| (*id, v.clone())).collect(),
		}
	}
}

impl Serialize for DB {
	fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
	where
		S: serde::Serializer,
	{
		DBData::from(self).serialize(serializer)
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

	// Every test in here can reach `MEDIA_FOLDER`/`CACHE_FOLDER`, directly or
	// through one of `DB`'s path helpers. They default to paths relative to
	// the cwd — the crate directory, under cargo — and the first deref in
	// the process decides them for all the rest, so `test_env::init()` goes
	// first in every one of them, reading or writing.

	/// A media with real content-derived metadata (hash, size), like an upload would produce
	fn test_media(id: u64, data: &Vec<u8>) -> Media {
		Media {
			id: id.into(),
			meta: FileMeta::from(data),
			..Default::default()
		}
	}

	#[test]
	fn ownership_and_delete() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![1u8, 2, 3];
		let id = db
			.add(test_media(1, &data), "alice".into())
			.read()
			.unwrap()
			.id;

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

	#[test]
	fn a_deleted_record_loses_its_tree_names_and_keeps_its_hosts_ones() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![7u8, 8, 9];
		let b3 = FileMeta::from(&data).b3().unwrap();
		db.add(test_media(1, &data), "alice".into());
		let stat = tree::Stat {
			kind: tree::EntryKind::File,
			blob: Some(b3.clone()),
			size: 3,
			mtime: 1,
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

	#[test]
	fn dedup_and_multi_owner() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![4u8, 5, 6];
		// Dedup is by the full blake3 (M0b) — the quint is a filename
		// alphabet, not an index key
		let hash = FileMeta::from(&data).b3().unwrap();

		let id = db
			.add(test_media(1, &data), "alice".into())
			.read()
			.unwrap()
			.id;

		// An upload of identical content finds the existing media
		let existing = db.get_by_hash(&hash).expect("hash should be indexed");
		assert_eq!(existing.read().unwrap().id, id);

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
		let first = db
			.add(test_media(1, &data), "alice".into())
			.read()
			.unwrap()
			.id;

		let mut twin = test_media(2, &data);
		twin.name = "sunset.jpg".into();
		let second = db.add(twin, "bob".into()).read().unwrap().id;
		assert_eq!(
			second, first,
			"the insert answers with the record that already holds these bytes"
		);
		assert!(db.get(2u64.into()).is_none(), "one blob, one record");
		assert!(db.is_owner(first, "alice"));
		assert!(db.is_owner(first, "bob"), "the joiner became an owner");
		assert_eq!(db.get_by_hash(&b3).unwrap().read().unwrap().id, first);
		// An empty name fills from the joiner, like the doors' fast path…
		assert_eq!(db.get(first).unwrap().read().unwrap().name, "sunset.jpg");
		// …and a name an owner set is never overwritten
		let mut third = test_media(3, &data);
		third.name = "IMG_0001.jpg".into();
		db.add(third, "carol".into());
		assert_eq!(db.get(first).unwrap().read().unwrap().name, "sunset.jpg");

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
		let a = db
			.add(test_media(1, &data), "alice".into())
			.read()
			.unwrap()
			.id;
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
			db.get_by_hash(&b3).map(|m| m.read().unwrap().id),
			Some(b),
			"the survivor answers for the hash"
		);
		// A third upload of the same bytes now joins the survivor
		let joined = db
			.add(test_media(3, &data), "carol".into())
			.read()
			.unwrap()
			.id;
		assert_eq!(joined, b);
		assert!(matches!(db.del(b, "carol"), Ok(None)));
		assert!(matches!(db.del(b, "bob"), Ok(Some(_))));
		assert!(
			db.get_by_hash(&b3).is_none(),
			"the last tenant took the row"
		);

		// The same through the replay door: a journaled delete of one
		// tenant leaves the other indexed
		let a = db
			.add(test_media(4, &data), "alice".into())
			.read()
			.unwrap()
			.id;
		db.apply(&Op::MediaAdd {
			media: Box::new(test_media(5, &data)),
			owner: "bob".into(),
		});
		db.apply(&Op::MediaDel { id: a });
		assert_eq!(
			db.get_by_hash(&b3).map(|m| m.read().unwrap().id),
			Some(MediaId::from(5u64))
		);
		db.apply(&Op::MediaDel { id: 5u64.into() });
		assert!(db.get_by_hash(&b3).is_none());
	}

	/// MEDIA-1b's unlink: the tenant check and the file's removal are one
	/// step under the guard. Held bytes stay whoever asks; unheld ones go.
	#[test]
	fn a_blob_is_released_only_when_no_record_holds_it() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![80u8, 81, 82];
		let b3 = FileMeta::from(&data).b3().unwrap();
		let path = blobs::path(&b3);
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, &data).unwrap();
		let id = db
			.add(test_media(1, &data), "alice".into())
			.read()
			.unwrap()
			.id;

		assert_eq!(db.release_blob(&b3), Ok(false), "held: nothing moves");
		assert!(path.exists());
		assert!(matches!(db.del(id, "alice"), Ok(Some(_))));
		assert_eq!(db.release_blob(&b3), Ok(true), "the last tenant left");
		assert!(!path.exists());
		assert!(
			db.release_blob(&b3).is_err(),
			"nothing there to release is said, not hidden"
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
		let id = db
			.add(test_media(1, &data), "alice".into())
			.read()
			.unwrap()
			.id;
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
		let since = common::test_env::log_db_since();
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
		let id = db
			.add(test_media(1, &data), "alice".into())
			.read()
			.unwrap()
			.id;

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
		let id = db
			.add(test_media(1, &data), "alice".into())
			.read()
			.unwrap()
			.id;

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
		let id = db
			.add(test_media(1, &data), "alice".into())
			.read()
			.unwrap()
			.id;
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

	#[test]
	fn the_registry_rides_the_savefile() {
		test_env::init();
		let mut db = DB::default();
		let data = vec![19u8, 20, 21];
		let id = db
			.add(test_media(1, &data), "alice".into())
			.read()
			.unwrap()
			.id;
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

	/// M0a's one-time migration: a record from before the blob store (flat
	/// file named by id, no full hash) gets rehashed, moved into the fanout
	/// and taught its full hash — once; the next boot has nothing to do.
	#[test]
	fn legacy_originals_move_into_the_blob_store_once() {
		test_env::init();
		let data = b"legacy bytes".to_vec();
		// A record as an old savefile would hold it: quint hash only, no `b3`
		let media: Media = serde_json::from_value(serde_json::json!({
			"id": MediaId::from(77u64).to_quint(),
			"meta": {
				"hash": hash_stable(&data).to_quint(),
				"size": data.len(),
				"type": "image/png",
			},
		}))
		.unwrap();
		let id = media.id;
		assert!(media.meta.b3().is_none(), "the savefile predates the store");

		let db = Arc::new(RwLock::new(DB::default()));
		db.write().unwrap().add(media, "alice".into());
		// …with its original sitting flat in `MEDIA_FOLDER`, named by id
		let flat = blobs::legacy_path(id);
		std::fs::create_dir_all(flat.parent().unwrap()).unwrap();
		std::fs::write(&flat, &data).unwrap();
		assert_eq!(
			db.read().unwrap().original_path(id),
			flat,
			"until the migration runs, the record points at the flat file"
		);

		migrate_legacy(&db);

		let b3 = {
			let media = db.read().unwrap().get(id).unwrap();
			let b3 = media.read().unwrap().meta.b3();
			b3.expect("the record learned its full hash")
		};
		assert_eq!(b3, BlobHash::from(blake3::hash(&data)));
		let blob = blobs::path(&b3);
		assert_eq!(std::fs::read(&blob).unwrap(), data);
		assert!(!flat.exists(), "the flat file moved, not copied");
		assert_eq!(db.read().unwrap().original_path(id), blob);
		// A record that predates the store is dedup-invisible until the
		// migration teaches it its full hash — then the index knows it
		assert!(db.read().unwrap().get_by_hash(&b3).is_some());

		// A second run is the no-op that makes boot instant
		migrate_legacy(&db);
		assert_eq!(std::fs::read(&blob).unwrap(), data);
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
			db.add(media, "alice".into()).read().unwrap().id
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
			let mut media = media.write().unwrap();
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
			let mut media = media.write().unwrap();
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
			.read()
			.unwrap()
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
		meta.probe = Some(crate::db::probe::Probe {
			kind: crate::db::probe::SourceKind::Vector,
			..Default::default()
		});
		let id = db
			.add(
				Media {
					id: 3u64.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.read()
			.unwrap()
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
			.read()
			.unwrap()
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
		meta.probe = Some(Probe {
			width: Some(4000),
			height: Some(4000),
			kind: SourceKind::Raster,
			..Default::default()
		});
		let id = db
			.add(
				Media {
					id: 5u64.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.read()
			.unwrap()
			.id;

		let rung = VersionString::from("max=500_2&type=image/webp");
		let rung_ref = VersionReference::from((id, rung.clone()));
		{
			let media = db.get(id).unwrap();
			let mut media = media.write().unwrap();
			let info = media.versions.entry(rung.clone()).or_default();
			info.meta._type = "image/webp".into();
			info.meta.probe = Some(Probe {
				width: Some(500),
				height: Some(500),
				kind: SourceKind::Raster,
				..Default::default()
			});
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
		assert_eq!(db.standin_path(&want), Some(path.clone()));
		let count = db
			.get(id)
			.unwrap()
			.read()
			.unwrap()
			.versions
			.get(&rung)
			.unwrap()
			.count;
		assert_eq!(count, 1, "serving a stand-in is usage too");

		// A rung whose file is gone isn't a stand-in (and the original isn't
		// on disk in this test either)
		std::fs::remove_file(&path).ok();
		assert_eq!(db.standin_path(&want), None);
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
			.read()
			.unwrap()
			.id;

		let key = VersionString::from("type=image/webp");
		let _ref = VersionReference::from((id, key.clone()));
		{
			let media = db.get(id).unwrap();
			media
				.write()
				.unwrap()
				.versions
				.insert(key.clone(), <_>::default());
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
			.read()
			.unwrap()
			.versions
			.get(&key)
			.unwrap()
			.count;
		assert_eq!(count, 2, "every hit counts, eviction needs real usage data");

		// Only the artifact this test made. The folder is `CACHE_FOLDER`,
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
		// Every rung the image pre-warm asks for, already on disk
		let paths = ["max=2000_2&type=image/webp", "max=1000_2&type=image/webp"].map(|key| {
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
		media.meta.probe = Some(Probe::default());
		let mut failed = VersionInfo::default();
		failed.error = Some("disk full".into());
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
			media
				.versions
				.get(&VersionString::from("max=100x100"))
				.is_none()
		);
		assert!(
			media
				.versions
				.get(&VersionString::from("max=200x200"))
				.is_some()
		);

		// An svg sniffed as Vector while its mime says text/plain isn't a
		// contradiction — from_mime knows nothing there
		let mut media = Media {
			id: 2u64.into(),
			..Default::default()
		};
		media.meta._type = "text/plain".into();
		media.meta.probe = Some(Probe {
			kind: SourceKind::Vector,
			..Default::default()
		});
		heal(&mut media);
		assert!(media.meta.probe.is_some());

		// Nor is a camera raw hiding inside `image/tiff` — that one would otherwise
		// be re-probed to the same answer on every single boot
		let mut media = Media {
			id: 3u64.into(),
			..Default::default()
		};
		media.meta._type = "image/tiff".into();
		media.meta.probe = Some(Probe {
			kind: SourceKind::Raw,
			..Default::default()
		});
		heal(&mut media);
		assert!(media.meta.probe.is_some());
	}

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
			.read()
			.unwrap()
			.id
		};
		let mp3 = add(20, "audio/mpeg");
		let flac = add(21, "audio/flac");
		// Both already have their waveform poster pre-warmed by `_tick`, so what
		// this test cares about is what *else* the default asks for
		let queued = db.tasks_len();

		// Both `audio` and `audio/mpeg` match an mp3; the specific one wins, and
		// it says "serve the original" — mp3→aac is lossy→lossy for zero gain
		let (path, is_final, _) = db.default_version_path(mp3);
		assert_eq!(path, db.original_path(mp3));
		assert!(is_final, "an mp3 *is* its own default, nothing is building");
		assert_eq!(db.tasks_len(), queued, "and nothing new was queued");

		// flac only matches `audio`, so it gets a web-safe version built
		let (path, is_final, _) = db.default_version_path(flac);
		assert_eq!(path, db.original_path(flac));
		assert!(!is_final, "the original is standing in while aac builds");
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
			.read()
			.unwrap()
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
		meta.probe = Some(crate::db::probe::Probe {
			width: Some(4000),
			height: Some(4000),
			kind: SourceKind::Raster,
			..Default::default()
		});
		let id = db
			.add(
				Media {
					id: 30u64.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.read()
			.unwrap()
			.id;

		// The default this media pre-warms is protected from eviction
		let protected = VersionString::from("max=2000_2&type=image/webp");
		// Every entry is a distinct crop, i.e. the one request space that can't
		// be quantized — which is what the cap is a backstop for
		let crop = |i: usize| VersionString::from(&format!("crop=100x100+{i}+0")[..]);

		let entry = |count: usize, size: u64| {
			let mut info = VersionInfo::default();
			info.count = count;
			info.meta.size = size;
			info
		};
		let versions = |db: &DB| {
			db.get(id)
				.unwrap()
				.read()
				.unwrap()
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
		let mut entry = |size: u64, last_hit: u64| {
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
				.read()
				.unwrap()
				.versions
				.contains_key(&default_key),
			"defaults are never evicted"
		);
		assert!(
			!db
				.get(a)
				.unwrap()
				.read()
				.unwrap()
				.versions
				.contains_key(&key(0))
		);
		assert!(
			db.get(b)
				.unwrap()
				.read()
				.unwrap()
				.versions
				.contains_key(&key(0)),
			"the newer hit survives — eviction stops once under budget"
		);

		// Comfortably under budget: nothing left to evict
		assert!(db.evict_over_budget(1_000_000).is_empty());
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
		.read()
		.unwrap()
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
			.read()
			.unwrap()
			.id;
		assert_eq!(db.tasks_len(), 0, "nothing pre-warms off the counter");

		// On demand still answers: a specific request may queue its build
		assert!(matches!(
			db.version_path((id, VersionString::from("type=image/webp")).into()),
			VersionPath::Queue(_)
		));

		let original = db.original_path(id);
		db.put_on_the_counter(id, true).unwrap();
		assert_eq!(db.tasks_len(), 0, "promotion doesn't schedule either");
		assert!(DB::on_the_counter(&db.get(id).unwrap().read().unwrap()));
		assert_eq!(db.original_path(id), original, "zero bytes moved");

		// Taking it back off the counter doesn't touch `shared` — they're
		// independent facts now
		db.get(id).unwrap().write().unwrap().shared = true;
		db.put_on_the_counter(id, false).unwrap();
		assert!(!DB::on_the_counter(&db.get(id).unwrap().read().unwrap()));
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

		db.get(id).unwrap().write().unwrap().shared = true;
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
		assert_eq!(
			db.public_version_path(id, &VersionString::default())
				.unwrap(),
			(original.clone(), false)
		);
		assert_eq!(db.tasks_len(), queued, "public traffic queues nothing");

		// A specific version that isn't built: the original, same rule
		let key = VersionString::from("type=image/webp");
		assert_eq!(
			db.public_version_path(id, &key).unwrap(),
			(original.clone(), false)
		);
		assert_eq!(db.tasks_len(), queued);

		// Once the artifact exists (the owner previewed it, or the upload
		// pre-warmed it), the public gets the real thing
		let _ref = VersionReference::from((id, key.clone()));
		let path = _ref.path_out();
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, b"artifact").unwrap();
		db.get(id)
			.unwrap()
			.write()
			.unwrap()
			.versions
			.insert(key.clone(), <_>::default());

		assert_eq!(
			db.public_version_path(id, &key).unwrap(),
			(path.clone(), true),
			"an already-cached conversion is served, and is the final answer"
		);
		assert_eq!(db.tasks_len(), queued);

		// `raw`-equivalent: the original itself is always servable, from the
		// content-addressed store
		let b3 = db.get(id).unwrap().read().unwrap().meta.b3().unwrap();
		assert_eq!(original, blobs::path(&b3));

		// An unknown media is a deterministic refusal, not a queued build
		assert!(matches!(
			db.public_version_path(999u64.into(), &key),
			Err(DbError::NotFound)
		));
		assert_eq!(db.tasks_len(), queued);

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
			let mut media = media.write().unwrap();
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
		kept.write().unwrap().counted = false;
		// A conversion on each wing
		let artifact = |size: u64| {
			let mut info = VersionInfo::default();
			info.meta.size = size;
			info
		};
		gallery
			.write()
			.unwrap()
			.versions
			.insert(VersionString::from("max=2000_2"), artifact(5));
		kept
			.write()
			.unwrap()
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
		kept.write().unwrap().counted = false;
		let mut info = VersionInfo::default();
		info.meta.size = 3;
		a.write()
			.unwrap()
			.versions
			.insert(VersionString::from("max=2000_2"), info);

		// Two machines, one blob shared between them — dedup is per machine
		let b3 = BlobHash::from(blake3::hash(&shared_bytes));
		let stat = |size: u64| crate::db::tree::Stat {
			kind: crate::db::tree::EntryKind::File,
			blob: Some(b3),
			size,
			mtime: 0,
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
		db.get(id).unwrap().write().unwrap().counted = false;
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
		let json = serde_json::to_string(&db).unwrap();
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
}
