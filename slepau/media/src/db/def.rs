use std::{
	collections::{HashMap, HashSet},
	path::PathBuf,
	sync::{Arc, RwLock},
};

use common::{
	proquint::Proquint,
	utils::{get_secs, DbError, LockedAtomic, CACHE_FOLDER},
};
use log::info;
use media::{MEDIA_FOLDER, MEDIA_LEGACY_OWNER};
use serde::{Deserialize, Serialize};

use super::{
	plan::{self, Plan, VERSIONS_CAP},
	probe::SourceKind,
	task::{Task, TaskCriteria, TaskQuery},
	version::{VersionPath, VersionReference, VersionString},
	Media, MediaId, MediaStats, VersionInfo, DB,
};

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
			Plan::ServeOriginal => VersionPath::Ready(VersionReference::to_path_in(id)),
			Plan::Invalid(e) => VersionPath::Failed(e),
			Plan::ServeExisting(key) => resolve_key(&media, id, key),
			Plan::Remux(v) | Plan::Transcode(v) => resolve_key(&media, id, (&v).into()),
		}
	}

	/// Ids of media that have no probe data yet (legacy uploads, pre-sweep)
	pub fn unprobed(&self) -> Vec<MediaId> {
		self
			.media
			.values()
			.filter(|m| m.read().unwrap().meta.probe.is_none())
			.map(|m| m.read().unwrap().id)
			.collect()
	}
	/// Queues default version if it hasn't been built, returning the Path to the original.
	/// Or returns the path to the default version. This is guranteed to always return a path.
	///
	/// The flag says whether that path is the *final* answer for this request.
	/// It isn't when we're falling back to the original while its default
	/// version builds — and a fallback must not be cached for a year, or the
	/// first viewer's browser pins the heavyweight original forever.
	pub fn default_version_path(&mut self, id: MediaId) -> (PathBuf, bool) {
		let mut is_final = true;
		// Check if the media exists
		if let Some(media) = self.get(id) {
			let default_version;
			{
				let media = media.read().unwrap();
				// Most specific criteria wins: with both `audio` and `audio/mpeg`
				// present, a `find_map` over the HashMap would pick nondeterministically
				default_version = self
					.default_version
					.iter()
					.filter(|(criteria, _)| criteria.matches(&media))
					.max_by_key(|(criteria, _)| criteria.specificity())
					.map(|(_, version)| version.to_owned());
			}
			// Check if there's any default version for this media
			if let Some(default_version) = default_version {
				match self.version_path((id, default_version.to_owned()).into()) {
					VersionPath::Ready(path) => return (path, true),
					VersionPath::Queue(_ref) => {
						self.queue((0, _ref).into());
						is_final = false;
					},
					// A recorded failure is retried at next boot, so it may yet change
					VersionPath::Failed(_) => is_final = false,
				}
			}
		}

		(VersionReference::to_path_in(id), is_final)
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

	pub fn queue(&mut self, task: Task) {
		// if cfg!(debug_assertions) {
		// 	info!("Trying to queue {}", task._ref);
		// }
		let sort = |db: &mut Self| {
			db.task_queue
				.make_contiguous()
				.sort_by_key(|t| -(t.priority as isize));
		};
		// If you can't find a task with that version reference
		match self.task_queue.iter_mut().find(|v| v._ref == task._ref) {
			Some(_task) => {
				info!("Merged task {}.", task._ref);
				_task.priority = std::cmp::max(_task.priority, task.priority);
				_task.callbacks.extend(task.callbacks);
			},
			None => {
				info!("Scheduled task {}.", task._ref);
				// Schedule a task for it
				if task.priority > 0 {
					self.task_queue.push_front(task);
				} else {
					self.task_queue.push_back(task);
				}
			},
		}
		// Priority may have changed on merge, keep the queue ordered
		sort(self);
	}

	fn _tick(&mut self, media: &LockedAtomic<Media>) {
		let id = media.read().unwrap().id;
		let initial_versions = self.initial_versions.clone();

		// Which criteria apply is decided up front, with the read guard scoped
		// to that decision: `version_path` takes the media's *write* lock to
		// bump counts, and std locks aren't reentrant.
		let wanted = {
			let m = media.read().unwrap();
			initial_versions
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
	pub fn tick_all(&mut self) {
		self.task_queue.clear();
		let all = self.media.values().cloned().collect::<Vec<_>>();
		all.iter().for_each(|m| self._tick(m));
	}
	pub fn get(&self, id: MediaId) -> Option<LockedAtomic<Media>> {
		self.media.get(&id).map(|v| v.to_owned())
	}
	pub fn get_all(&self, user: &str) -> Vec<LockedAtomic<Media>> {
		self
			.by_owner
			.get(user)
			.map(|v| v.iter().filter_map(|v| v.upgrade()).collect())
			.unwrap_or_default()
	}
	pub fn user_stats(&self, user: &str) -> MediaStats {
		self
			.by_owner
			.get(user)
			.map(MediaStats::from_iter)
			.unwrap_or_default()
	}
	pub fn add(&mut self, mut media: Media, owner: String) -> LockedAtomic<Media> {
		let _media;
		if let Some(media) = self.media.get(&media.id) {
			_media = media.to_owned()
		} else {
			media.created = get_secs();
			let id = media.id;
			if media.meta.hash() != Proquint::default() {
				self.by_hash.insert(media.meta.hash(), id);
			}
			_media = LockedAtomic::new(RwLock::new(media));
			self.media.insert(id, _media.clone());
			self._tick(&_media);
		}

		let _media_weak = Arc::downgrade(&_media);
		self
			.by_owner
			.entry(owner)
			.and_modify(|medias| {
				if !medias.iter().any(|v| v.ptr_eq(&_media_weak)) {
					medias.push(_media_weak.clone());
				}
			})
			.or_insert([_media_weak].into());

		_media
	}
	/// Adds `owner` as an additional owner of an existing media
	/// (used when an upload dedups to already-stored content).
	pub fn add_owner(&mut self, id: MediaId, owner: String) -> Option<LockedAtomic<Media>> {
		let media = self.get(id)?;
		let media_weak = Arc::downgrade(&media);
		let medias = self.by_owner.entry(owner).or_default();
		if !medias.iter().any(|v| v.ptr_eq(&media_weak)) {
			medias.push(media_weak);
		}
		Some(media)
	}
	/// Finds media by its content hash, for upload deduplication.
	pub fn get_by_hash(&self, hash: &Proquint<u64>) -> Option<LockedAtomic<Media>> {
		self.by_hash.get(hash).and_then(|id| self.get(*id))
	}
	/// Checks that media `id` exists and belongs to `user`.
	pub fn is_owner(&self, id: MediaId, user: &str) -> bool {
		match self.media.get(&id) {
			Some(media) => {
				let media_weak = Arc::downgrade(media);
				self
					.by_owner
					.get(user)
					.map(|u| u.iter().any(|v| v.ptr_eq(&media_weak)))
					.unwrap_or(false)
			},
			None => false,
		}
	}
	/// The version keys this media's defaults resolve to.
	///
	/// These are what every viewer lands on, so they're exempt from eviction:
	/// evicting one just means rebuilding it on the next page load, forever.
	/// Resolved through the planner rather than compared as raw strings, because
	/// a stored default (`c_v=h264&…`) and the key it actually builds (fully
	/// specified) aren't the same string.
	fn protected_keys(&self, media: &Media) -> HashSet<VersionString> {
		self
			.default_version
			.iter()
			.filter(|(criteria, _)| criteria.matches(media))
			.map(|(_, version)| version.to_owned())
			.chain(
				self
					.initial_versions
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
	/// per-media cap is hit.
	///
	/// The cap is a backstop for the one request space that *can't* be quantized:
	/// transforms. Least useful means lowest hit `count`, tie broken by largest
	/// file (frees the most disk); never a default and never the entry we just
	/// inserted. Returns the evicted artifact's cache file, for the caller to
	/// delete off the runtime.
	pub fn record_version(
		&self,
		id: MediaId,
		key: VersionString,
		info: VersionInfo,
	) -> Option<PathBuf> {
		let media = self.get(id)?;
		let mut media = media.write().unwrap();
		media.versions.insert(key.clone(), info);
		if media.versions.len() <= VERSIONS_CAP {
			return None;
		}
		let protected = self.protected_keys(&media);
		let victim = media
			.versions
			.iter()
			.filter(|(k, _)| **k != key && !protected.contains(*k))
			.min_by_key(|(_, info)| (info.count, std::cmp::Reverse(info.meta.size)))
			.map(|(k, _)| k.clone())?;
		info!("Evicting version {victim} of {id}, {} kept.", VERSIONS_CAP);
		media.versions.remove(&victim);
		Some(VersionReference::from((id, victim)).path_out())
	}

	/// Removes `user`'s ownership of media `id`.
	///
	/// Returns `Ok(Some(media))` when no owners remain and the media was fully removed
	/// (its files should be deleted), `Ok(None)` when other owners remain.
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

		// Remove this user's ownership
		if let Some(medias) = self.by_owner.get_mut(user) {
			medias.retain(|v| !v.ptr_eq(&media_weak));
		}
		let owners_left = self
			.by_owner
			.values()
			.flatten()
			.any(|v| v.ptr_eq(&media_weak));
		if owners_left {
			return Ok(None);
		}

		// No owners left: remove pending tasks and the media itself
		self.task_queue.retain(|task| task._ref.id != id);
		let media = self
			.media
			.remove(&id)
			.expect("Media has to exist, we just used it.");
		self.by_hash.remove(&media.read().unwrap().meta.hash());

		Ok(Some(media))
	}
}

/// Serves a built version's cache file, or asks to (re)build it when missing.
///
/// Every artifact hit passes through here, so this is where the use count gets
/// bumped — eviction (P4) needs real usage data more than it needs elegance.
fn resolve_key(
	media: &LockedAtomic<Media>,
	id: MediaId,
	key: VersionString,
) -> VersionPath {
	let _ref = VersionReference::from((id, key));
	let path = _ref.path_out();
	if path.exists() {
		if let Some(info) = media.write().unwrap().versions.get_mut(&_ref.version) {
			info.count += 1;
		}
		VersionPath::Ready(path)
	} else {
		VersionPath::Queue(_ref)
	}
}

pub fn load_existing(db: LockedAtomic<DB>) {
	let path = std::path::Path::new(MEDIA_FOLDER.as_str());
	if let Ok(entries) = std::fs::read_dir(path) {
		for entry in entries.flatten() {
			let name = entry.file_name();
			let Some(name) = name.to_str() else { continue };
			// Leftover from an upload that crashed mid-stream
			if name.ends_with(".part") {
				info!("Removing leftover partial upload '{}'", name);
				std::fs::remove_file(entry.path()).ok();
				continue;
			}
			let Ok(id) = MediaId::from_quint(name) else {
				continue;
			};
			// Only add if we can't find it in the DB;
			if db.read().unwrap().get(id).is_none() {
				db.write()
					.unwrap()
					.add((id, &entry.path()).into(), MEDIA_LEGACY_OWNER.clone());
			}
		}
	}
}

/// Removes cache files that no media version references anymore
/// (orphans left by crashes, hash changes, ...).
pub fn cache_sweep(db: &DB) {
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

	let cache = std::path::Path::new(CACHE_FOLDER.as_str());
	if let Ok(entries) = std::fs::read_dir(cache) {
		for entry in entries.flatten() {
			let name = entry.file_name();
			if let Some(name) = name.to_str() {
				if !referenced.contains(name) {
					info!("Removing orphaned cache file '{}'", name);
					std::fs::remove_file(entry.path()).ok();
				}
			}
		}
	}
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
		if !probe
			.kind
			.agrees_with(SourceKind::from_mime(&media.meta._type))
		{
			media.meta.probe = None;
		}
	}
}

/**
 * DB data that will acutally get stored on disk
 */
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DBData {
	allow_public_post: bool,
	initial_versions: HashMap<TaskCriteria, Vec<TaskQuery>>,
	default_version: HashMap<TaskCriteria, VersionString>,
	media: Vec<Media>,
	by_owner: HashMap<String, HashSet<MediaId>>,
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
		let by_owner = data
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

		let by_hash = media
			.values()
			.filter_map(|m| {
				let m = m.read().unwrap();
				(m.meta.hash() != Proquint::default()).then_some((m.meta.hash(), m.id))
			})
			.collect();

		let mut db = Self {
			allow_public_post: data.allow_public_post,
			initial_versions: data.initial_versions,
			default_version: data.default_version,
			media,
			by_owner,
			by_hash,
			task_queue: Default::default(),
		};
		db.tick_all();
		db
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
			initial_versions: db.initial_versions.clone(),
			default_version: db.default_version.clone(),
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
	use super::*;
	use crate::db::{meta::FileMeta, task::Task, VersionInfo};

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
	fn dedup_and_multi_owner() {
		let mut db = DB::default();
		let data = vec![4u8, 5, 6];
		let hash = FileMeta::from(&data).hash();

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
	}

	#[test]
	fn queue_merges_by_reference() {
		let mut db = DB::default();
		let _ref = VersionReference::from((1u64.into(), VersionString::from("max=100x100")));

		db.queue((0, _ref.clone()).into());
		db.queue((5, _ref.clone()).into());

		assert_eq!(db.tasks_len(), 1, "same version reference should merge");
		assert_eq!(db.task_queue[0].priority, 5, "merge keeps max priority");
	}

	#[test]
	fn version_path_resolution() {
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

		let (path, is_final) = db.default_version_path(id);
		assert_eq!(path, VersionReference::to_path_in(id));
		assert!(
			!is_final,
			"an original served while its default builds must not be cached forever"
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
	fn resolved_artifact_bumps_count() {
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

		std::fs::remove_file(&path).ok();
		std::fs::remove_dir(path.parent().unwrap()).ok();
	}

	/// Boot resolves every media's initial versions, so this path runs for
	/// every already-built artifact on startup: if bumping the count re-entered
	/// a lock still held by the tick, media would deadlock on load.
	#[test]
	fn tick_resolves_built_artifacts() {
		let key = VersionString::from("max=2000_2&type=image/webp");
		let _ref = VersionReference::from((4u64.into(), key));
		let path = _ref.path_out();
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, b"artifact").unwrap();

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

		std::fs::remove_file(&path).ok();
		std::fs::remove_dir(path.parent().unwrap()).ok();
	}

	#[test]
	fn boot_heals_failures_and_bad_probes() {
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
		assert!(media
			.versions
			.get(&VersionString::from("max=100x100"))
			.is_none());
		assert!(media
			.versions
			.get(&VersionString::from("max=200x200"))
			.is_some());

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
		let (path, is_final) = db.default_version_path(mp3);
		assert_eq!(path, VersionReference::to_path_in(mp3));
		assert!(is_final, "an mp3 *is* its own default, nothing is building");
		assert_eq!(db.tasks_len(), queued, "and nothing new was queued");

		// flac only matches `audio`, so it gets a web-safe version built
		let (path, is_final) = db.default_version_path(flac);
		assert_eq!(path, VersionReference::to_path_in(flac));
		assert!(!is_final, "the original is standing in while aac builds");
		assert_eq!(db.tasks_len(), queued + 1);
	}

	/// The transform gate would otherwise 403 anonymous viewers on the video
	/// poster (`ss=1` is a transform) whenever they arrive before the pre-warm
	/// finished — which is worse than making them wait.
	#[test]
	fn policy_versions_are_exempt_from_the_transform_gate() {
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
		assert!(db
			.record_version(id, protected.clone(), entry(1, 9))
			.is_none());
		for i in 0..VERSIONS_CAP - 1 {
			let info = match i {
				0 => entry(10, 10),
				1 => entry(10, 1_000_000),
				_ => entry(10 + i, 10),
			};
			assert!(
				db.record_version(id, crop(i), info).is_none(),
				"nothing is evicted below the cap"
			);
		}
		assert_eq!(versions(&db).len(), VERSIONS_CAP);

		// One past the cap: the tie is broken by freeing the most disk. The
		// default has the lowest count of all but is exempt — evicting it just
		// means rebuilding it on the next page load, forever.
		assert_eq!(
			db.record_version(id, crop(999), entry(0, 10)),
			Some(VersionReference::from((id, crop(1))).path_out())
		);
		let kept = versions(&db);
		assert_eq!(kept.len(), VERSIONS_CAP, "the cap holds");
		assert!(kept.contains(&protected), "defaults are never evicted");
		assert!(kept.contains(&crop(0)), "smaller of the tie survives");
		assert!(!kept.contains(&crop(1)));
		assert!(kept.contains(&crop(999)), "nor is the fresh entry");

		// The freshest entry is exempt, but only until the *next* insert
		assert_eq!(
			db.record_version(id, crop(1000), entry(50, 10)),
			Some(VersionReference::from((id, crop(999))).path_out())
		);
	}

	#[test]
	fn task_from_priority_and_ref() {
		let _ref = VersionReference::from((1u64.into(), VersionString::from("max=100x100")));
		let task = Task::from((3, _ref.clone()));
		assert_eq!(task.priority, 3);
		assert_eq!(task._ref, _ref);
		assert!(task.callbacks.is_empty());
	}
}
