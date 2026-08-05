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
	plan::{self, Plan},
	task::{Task, TaskCriteria, TaskQuery},
	version::{VersionPath, VersionReference, VersionString},
	Media, MediaId, MediaStats, DB,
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

		let media = media.read().unwrap();

		let request = match _ref.version.to_version() {
			Ok(v) => v,
			Err(e) => return VersionPath::Failed(e),
		};
		match plan::plan(&media.meta, &request, &media.versions) {
			Plan::ServeOriginal => VersionPath::Ready(VersionReference::to_path_in(media.id)),
			Plan::Invalid(e) => VersionPath::Failed(e),
			Plan::ServeExisting(key) => resolve_key(media.id, key),
			Plan::Remux(v) | Plan::Transcode(v) => resolve_key(media.id, (&v).into()),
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
	pub fn default_version_path(&mut self, id: MediaId) -> PathBuf {
		// Check if the media exists
		if let Some(media) = self.get(id) {
			let default_version;
			{
				let media = media.read().unwrap();
				default_version = self.default_version.iter().find_map(|(criteria, version)| {
					if criteria.matches(&media) {
						Some(version.to_owned())
					} else {
						None
					}
				})
			}
			// Check if there's any default version for this media
			if let Some(default_version) = default_version {
				match self.version_path((id, default_version.to_owned()).into()) {
					VersionPath::Ready(path) => return path,
					VersionPath::Queue(_ref) => self.queue((0, _ref).into()),
					VersionPath::Failed(_) => {},
				}
			}
		}

		VersionReference::to_path_in(id)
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

		initial_versions.iter().for_each(|(criteria, queries)| {
			if criteria.matches(&media.read().unwrap()) {
				queries.iter().for_each(|query| {
					// If the version isn't readily servable
					if let VersionPath::Queue(_ref) =
						self.version_path((id, query.version.clone()).into())
					{
						self.queue((0, _ref).into())
					}
				})
			}
		})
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

/// Serves a built version's cache file, or asks to (re)build it when missing
fn resolve_key(id: MediaId, key: VersionString) -> VersionPath {
	let _ref = VersionReference::from((id, key));
	let path = _ref.path_out();
	if path.exists() {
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
			.map(|c| {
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
	use crate::db::{meta::FileMeta, task::Task};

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
	fn task_from_priority_and_ref() {
		let _ref = VersionReference::from((1u64.into(), VersionString::from("max=100x100")));
		let task = Task::from((3, _ref.clone()));
		assert_eq!(task.priority, 3);
		assert_eq!(task._ref, _ref);
		assert!(task.callbacks.is_empty());
	}
}
