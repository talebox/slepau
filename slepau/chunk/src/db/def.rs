use std::{
	collections::HashSet,
	sync::{Arc, RwLock},
};

use common::utils::{DbError, LockedAtomic, LockedWeak, diff_calc, fnv1a, get_secs};
/**
 * A DB without a reference (normalized title) implementation and actual dynamic memory pointers instead of repetitive lookups.
 * Should be orders of magnitud simpler and faster.
 */
use log::error;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
	DB, DBMap, GraphView,
	chunk::{Chunk, ChunkId},
	dbchunk::DBChunk,
	history::{History, Step, StepView},
	ops::OpRing,
	spine::{Op, Rows},
	user_access::{Access, UserAccess},
};

/**
 * DB data that will acutally get stored on disk
 */
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DBData {
	pub chunks: Vec<Chunk>,
	/// Omitted while empty, so a db.json from before op ids existed
	/// round-trips unchanged
	#[serde(skip_serializing_if = "OpRing::is_empty")]
	pub ops: OpRing,
	/// The steps back each note keeps (`super::history`). Omitted while
	/// empty for the same reason.
	#[serde(skip_serializing_if = "History::is_empty")]
	pub history: History,
}

// impl From<DBData> for DB {
// 	fn from(value: DBData) -> Self {
// 		let chunks = value
// 			.chunks
// 			.into_iter()
// 			.map(|chunk| (chunk.id.clone(), (chunk.clone(), ChunkMeta::from(&chunk.value))))
// 			.collect::<HashMap<String, ChunkAndMeta>>();
// 		// Ref->id on conversion
// 		let mut ref_id = HashMap::<String, Vec<String>>::default();
// 		chunks.iter().for_each(|(id, (_, meta))| {
// 			ref_id
// 				.entry(meta._ref.to_owned())
// 				.and_modify(|v| v.push(id.to_owned()))
// 				.or_insert(vec![id.to_owned()]);
// 		});

// 		DB {
// 			chunks,
// 			users: value.users.into_iter().map(|user| (user.user.clone(), user)).collect(),
// 			ref_id,
// 		}
// 	}
// }

type ChunkUpdate = (HashSet<String>, Vec<String>, LockedAtomic<DBChunk>);

impl DB {
	/// Goes through tree and creates a GraphView
	///
	/// - If root=None, iter=0 --> [Value::Null ] // We pull nothing
	/// - If root=None, iter=1 --> [Value::Null, [ ["basab"] ] ] // We pull 1rst level
	/// - If root=None, iter=2 --> [Value::Null, [ ["basab", [["basorb"]] ] ] ] // We pull 2nd level
	pub fn subtree<CF, VF>(
		&self,
		root: Option<&LockedAtomic<DBChunk>>,
		ua: &UserAccess,
		// Function that modifies children, perhaps to sort them
		children_fn: &CF,
		// Function that turns Node -> View
		view_fn: &VF,
		iter: i32,
	) -> GraphView
	where
		CF: Fn(Vec<LockedAtomic<DBChunk>>) -> Vec<LockedAtomic<DBChunk>>,
		VF: Fn(&LockedAtomic<DBChunk>) -> Value,
	{
		// public assertion
		if ua.user == "public" {
			return GraphView(Value::Null, None);
		}

		if let Some(chunk) = root {
			GraphView(
				view_fn(chunk),
				if iter > 0 {
					let c = chunk.read().unwrap().children(Some(ua));
					Some(
						children_fn(c)
							.into_iter()
							.map(|root| self.subtree(Some(&root), ua, children_fn, view_fn, iter - 1))
							.collect(),
					)
				} else {
					None
				},
			)
		} else {
			GraphView(
				Value::Null,
				if iter > 0 {
					Some(
						children_fn(
							self
								.chunks
								.values()
								.filter_map(|v| {
									let mut g = false;
									{
										if let Ok(chunk) = v.read() {
											if chunk.has_access(ua) && chunk.parents(Some(ua)).is_empty() {
												g = true;
											}
										}
									}
									if g { Some(v.to_owned()) } else { None }
								})
								.collect(),
						)
						.into_iter()
						.map(|root| self.subtree(Some(&root), ua, children_fn, view_fn, iter - 1))
						.collect(),
					)
				} else {
					None
				},
			)
		}
	}
	/// Get all chunks for a particular user
	pub fn get_chunks(&self, user: &str) -> Vec<LockedAtomic<DBChunk>> {
		// public assertion
		if user == "public" {
			return vec![];
		}

		self
			.chunks
			.values()
			.filter_map(|v| {
				if let Ok(chunk) = v.read() {
					if chunk.has_access(&user.into()) {
						return Some(v.clone());
					}
				}
				None
			})
			.collect()
	}
	/// Only used for when _supers want access
	pub fn get_chunk_(&self, id: ChunkId) -> Option<LockedAtomic<DBChunk>> {
		self.chunks.get(&id).cloned()
	}
	/// Every chunk's value, whoever's it is — the claims reconciler
	/// (`crate::claims`) reads these for media references, and the public
	/// bit rides along so a shared note's media travels with it. A visitor
	/// rather than a `Vec` so a whole-DB scan clones nothing.
	pub fn for_each_value(&self, mut f: impl FnMut(ChunkId, &str, bool)) {
		self.chunks.iter().for_each(|(id, chunk)| {
			let chunk = chunk.read().unwrap();
			f(*id, chunk.chunk().value.as_str(), chunk.is_public())
		});
	}
	/// **The public read tier, in one function.**
	///
	/// A logged-out reader may read a chunk whose `share:` names `public`
	/// — *by id, and only by id*. There is deliberately no listing: you
	/// get what you were handed the link to, and nothing you weren't.
	///
	/// The complement is enforced where the operation lives, so no caller
	/// can reach one half without the other:
	///
	/// - [`DB::get_chunks`] and [`DB::subtree`] return nothing for
	///   `public`, which is also what empties search (it filters
	///   `get_chunks`) and the socket's `views/*`.
	/// - [`DB::set_chunk`] and [`DB::del_chunk`] refuse `public`, which is
	///   what makes every write path — HTTP `PUT`/`DELETE`, the socket's
	///   plain edit, and a journaled write's create/fast-forward/conflict
	///   branches alike — refuse it.
	pub fn get_chunk_public(&self, id: ChunkId) -> Option<LockedAtomic<DBChunk>> {
		self
			.chunks
			.get(&id)
			.filter(|chunk| chunk.read().unwrap().is_public())
			.cloned()
	}
	///  Gets a chunk by id
	pub fn get_chunk(&self, id: ChunkId, user: &str) -> Option<LockedAtomic<DBChunk>> {
		// public assertion: one door, spelled out above
		if user == "public" {
			return self.get_chunk_public(id);
		}
		self.chunks.get(&id).and_then(|chunk_ref| {
			let chunk = chunk_ref.read().unwrap();
			if chunk.is_public() || chunk.has_access(&user.into()) {
				Some(chunk_ref.clone())
			} else {
				None
			}
		})
	}

	/// Deletes a chunk by id, returns list of users for which access changed
	pub fn del_chunk(
		&mut self,
		ids: HashSet<ChunkId>,
		user: &str,
	) -> Result<HashSet<String>, DbError> {
		// public assertion
		if user == "public" {
			error!("Public tried to delete {:?}", &ids);
			return Err(DbError::AuthError);
		}

		let mut changed = HashSet::<String>::default();
		// The records going: the owner rides the spine's `ChunkDel` for
		// audit, the whole record goes into history as the trash entry
		let mut to_remove = Vec::<Chunk>::default();

		for id in ids {
			// Temporary variables for update
			let mut chunk_to_replace = None;
			if let Some(chunk_ref) = self.chunks.get(&id) {
				let chunk = chunk_ref.write().unwrap();
				if chunk.has_access(&(user.to_owned(), Access::Admin).into()) {
					to_remove.push(chunk.chunk().clone());
					changed.extend(chunk.access_diff(None));
				} else if chunk.has_access(&user.into()) {
					// Have to think about this a bit more, specially when concerning groups
					// If a user has read access and he/she is part of a group there has to be a way for them to exit out...
					let mut chunk = DBChunk::from((
						id,
						chunk.chunk().value.as_str(),
						chunk.chunk().owner.as_str(),
					));
					let mut access = chunk
						.get_prop::<HashSet<UserAccess>>("access")
						.expect("If user has read access, access has to be valid here");
					access.retain(|ua| ua.user != user); // Remove all of this users's access
					if !chunk.r#override("access", json!(access)) {
						error!("Couldn't do shit here");
						return Err(DbError::AuthError);
					};
					chunk_to_replace = Some(chunk);
				} else {
					return Err(DbError::AuthError);
				}
			} else {
				return Err(DbError::NotFound);
			}
			// Perform the update
			if let Some(chunk_to_replace) = chunk_to_replace {
				let owner = chunk_to_replace.chunk().owner.clone();
				self.set_chunk(chunk_to_replace, owner.as_str()).unwrap();

				changed.insert(user.into());
			}
		}

		// Delete all them chunks which have to be deleted
		to_remove.iter().for_each(|record| {
			{
				// Invalidate all parents
				self
					.chunks
					.get(&record.id)
					.unwrap()
					.write()
					.unwrap()
					.invalidate(&vec![], true)
			}
			self.chunks.remove(&record.id);
		});

		// Write-through (the self-removal branch above committed via its
		// `set_chunk`): the deletions, rows + ops, in one durable commit.
		// Each record goes into history on its way out — the trash entry —
		// and a delete is when the trash grows, so it is also when the
		// window is swept.
		if !to_remove.is_empty() {
			let at = get_secs();
			let mut rows = Rows {
				chunks_del: to_remove.iter().map(|record| record.id).collect(),
				..Default::default()
			};
			let ops = to_remove
				.iter()
				.map(|record| Op::ChunkDel {
					id: record.id,
					owner: record.owner.clone(),
					at,
				})
				.collect();
			let mut touched: Vec<ChunkId> = to_remove.iter().map(|record| record.id).collect();
			for record in to_remove {
				self.history.delete(record, at, user);
			}
			touched.extend(self.history.sweep(at));
			self.restate_history(&mut rows, touched);
			self.commit(rows, ops, user);
		}

		Ok(changed)
	}

	/// The row-level half of a history change: every touched id restated
	/// whole, or dropped when its ring emptied.
	pub(crate) fn restate_history(&self, rows: &mut Rows, touched: Vec<ChunkId>) {
		let mut seen = HashSet::new();
		for id in touched {
			if !seen.insert(id) {
				continue;
			}
			match self.history.row(id) {
				Some(row) => rows.history_put.push((id, row.clone())),
				None => rows.history_del.push(id),
			}
		}
	}
	/// Receives a Chunk which it validates & links, returns the list of users for which access changed
	///
	pub fn set_chunk(
		&mut self,
		mut chunk: DBChunk,
		user: &str,
	) -> Result<HashSet<String>, DbError> {
		// public assertion
		if user == "public" {
			error!("Public can't set/modify a chunk.");
			return Err(DbError::AuthError);
		}

		let diff_users;
		// The record being replaced, whole — history's step back
		let was;
		// let diff_props;
		match self.chunks.get(&chunk.chunk().id).cloned() {
			Some(chunk_old) => {
				// Updating
				let chunk_old = chunk_old.write().unwrap();

				// Perform update check
				if !chunk_old.try_clone_to(&mut chunk, user) {
					return Err(DbError::AuthError);
				}

				// Find diff, link and insert
				diff_users = chunk_old.access_diff(Some(&chunk));
				was = Some(chunk_old.chunk().clone());
				// diff_props = chunk_old.props_diff(Some(&chunk));
			},
			_ => {
				// Creating
				// If creating a chunk, user has to be same as Chunk owner
				chunk.set_owner(user.to_owned());

				// Find diff, link and insert
				diff_users = chunk.access_diff(None);
				was = None;
				// diff_props = chunk.props_diff(None);
			},
		}

		let id = chunk.chunk().id;
		let chunk = Arc::new(RwLock::new(chunk));
		self.link_chunk(&chunk, None)?;
		{
			let mut chunk = chunk.write().unwrap();
			chunk.invalidate(&vec!["modified"], true);
		}

		self.chunks.insert(id, chunk);

		// The stored post-state (owner set, `modified` stamped), whole
		let stored = self
			.chunks
			.get(&id)
			.unwrap()
			.read()
			.unwrap()
			.chunk()
			.clone();
		let mut rows = Rows {
			chunks_put: vec![stored.clone()],
			..Default::default()
		};
		// A replaced value is a step back, in the same commit as the value
		// that replaced it — the two never disagree on disk
		if was.is_some_and(|was| self.history.supersede(was, &stored, user)) {
			self.restate_history(&mut rows, vec![id]);
		}

		// Write-through: the row, and a `ChunkSet` carried whole so a
		// replay is an upsert (and folds the same history step)
		if self.spine.is_some() {
			self.commit(
				rows,
				vec![Op::ChunkSet {
					chunk: Box::new(stored),
				}],
				user,
			);
		}

		Ok(diff_users)
	}

	/// **The steps back a user may take on a note, newest first.**
	///
	/// A live note answers to whoever can read it. A deleted one — the
	/// trash — answers to whoever could read the record the delete took,
	/// which is the only access it has left. `NotFound` is a note with no
	/// history in the window, or none at all; the two are deliberately
	/// indistinguishable, because to the asker they are.
	pub fn history(&self, id: ChunkId, user: &str) -> Result<Vec<&Step>, DbError> {
		// public assertion: the door is by id and by value, never by history
		if user == "public" {
			return Err(DbError::AuthError);
		}
		let steps: Vec<&Step> = self.history.steps(id).collect();
		let Some(newest) = steps.first() else {
			return Err(DbError::NotFound);
		};
		let allowed = match self.chunks.get(&id) {
			Some(live) => live.read().unwrap().has_access(&user.into()),
			None => DBChunk::from(newest.was.clone()).has_access(&user.into()),
		};
		if !allowed {
			return Err(DbError::AuthError);
		}
		Ok(steps)
	}

	/// The listing shape of [`DB::history`].
	pub fn history_views(&self, id: ChunkId, user: &str) -> Result<Vec<StepView>, DbError> {
		Ok(
			self
				.history(id, user)?
				.into_iter()
				.enumerate()
				.map(|(n, step)| StepView::new(n, step))
				.collect(),
		)
	}

	/// **The trash: notes that were deleted and are still within the
	/// window, newest delete first** — one row each, the step `restore`
	/// brings back. Only the user's own: a deleted note has no `share:`
	/// line anyone can still edit, so its owner is who gets to say.
	pub fn trash(&self, user: &str) -> Vec<StepView> {
		if user == "public" {
			return vec![];
		}
		let mut rows: Vec<StepView> = self
			.history
			.ids()
			.filter(|id| !self.chunks.contains_key(id))
			.filter_map(|id| self.history.steps(id).next())
			.filter(|step| step.was.owner == user)
			.map(|step| StepView::new(0, step))
			.collect();
		rows.sort_by_key(|row| std::cmp::Reverse(row.at));
		rows
	}

	/// **Restore is a new version, never a rewrite of history.** Step `n`
	/// (`0` = the newest, what `undo` means) becomes the note's value
	/// through the same door every edit takes, so the value it replaces is
	/// itself the next step back — undo an undo and you are where you were.
	///
	/// A live note restores for anyone who may write it. A deleted note
	/// comes back for its owner only, with its id, owner and `created`
	/// intact, so every link to it works again.
	pub fn restore_chunk(
		&mut self,
		id: ChunkId,
		n: usize,
		user: &str,
	) -> Result<ChunkUpdate, DbError> {
		let was = self
			.history(id, user)?
			.get(n)
			.map(|step| step.was.clone())
			.ok_or(DbError::NotFound)?;
		if self.chunks.contains_key(&id) {
			// The value the write would replace is what `update_chunk` diffs
			// against; the write itself checks the caller may make it
			return self.update_chunk(DBChunk::from((id, was.value.as_str())), user);
		}
		if was.owner != user {
			return Err(DbError::AuthError);
		}
		let value = was.value.clone();
		let back = DBChunk::from(Chunk {
			modified: get_secs(),
			..was
		});
		let users_to_notify = self.set_chunk(back, user)?;
		let db_chunk = self.get_chunk(id, user).ok_or(DbError::NotFound)?;
		Ok((users_to_notify, diff_calc("", &value), db_chunk))
	}

	/// Chunk update called by socket, adds `diff` information to returned Result
	pub fn update_chunk(
		&mut self,
		chunk: DBChunk,
		user: &str,
	) -> Result<ChunkUpdate, DbError> {
		if let Some(last_value) = self
			.get_chunk(chunk.chunk().id, user)
			.map(|v| v.read().unwrap().chunk().value.to_owned())
		{
			let value = chunk.chunk().value.clone();
			let id = chunk.chunk().id;
			let users_to_notify = self.set_chunk(chunk, user)?;
			let diff = diff_calc(&last_value, &value);
			let db_chunk = self.get_chunk(id, user).unwrap();
			return Ok((users_to_notify, diff, db_chunk));
		}
		Err(DbError::NotFound)
	}

	/// A journaled write's fast-forward: [`DB::update_chunk`], but only if
	/// `base` — the `value_hash` the writer last saw — is still the current
	/// value's. `Ok(None)` is a stale base: nothing was touched, and the
	/// caller takes the conflict path.
	///
	/// The check lives here, in the same `&mut self` as the apply, on
	/// purpose. Checked under a read lock and applied under a later write
	/// lock, a write landing in the gap was overwritten with no copy to show
	/// for it — the loser survived only in the history ring.
	pub fn fast_forward(
		&mut self,
		chunk: DBChunk,
		user: &str,
		base: &str,
	) -> Result<Option<ChunkUpdate>, DbError> {
		let current = self
			.get_chunk(chunk.chunk().id, user)
			.map(|v| v.read().unwrap().chunk().value.clone())
			.ok_or(DbError::NotFound)?;
		if base != fnv1a(&current).to_string() {
			return Ok(None);
		}
		self.update_chunk(chunk, user).map(Some)
	}
	pub fn link_all(&mut self) -> Result<(), DbError> {
		let chunks = self.chunks.values().cloned().collect::<Vec<_>>();
		for chunk in chunks {
			self.link_chunk(&chunk, None)?;
		}
		Ok(())
	}

	/// Processes a chunk within the tree. Making sure there are no circular references.
	/// Recursively calls itself for every parent found
	///
	/// Description.
	///
	/// * `chunk` - The chunk that's currently being linked
	/// * `child` - If None, `chunk` is the original, Some if its a recursive iteration and we're checking for circulars.
	fn link_chunk(
		&mut self,
		chunk: &LockedAtomic<DBChunk>,
		child: Option<&LockedAtomic<DBChunk>>,
	) -> Result<(), DbError> {
		// Detect circular reference
		if let Some(child) = child {
			// If child was Some, means this is a recursive iteration
			if Arc::ptr_eq(chunk, child) {
				// println!("Circular reference detected!");
				return Err(DbError::InvalidChunk("Circular reference not allowed!"));
			}
		}

		// Link parents and tell parents about us if we haven't already
		{
			let mut chunk_lock = chunk.try_write().unwrap();
			if !chunk_lock.linked {
				// Link parents by matching ids to existing chunks
				if let Some(parent_ids) = chunk_lock.get_prop::<Vec<ChunkId>>("parents") {
					if parent_ids.contains(&chunk_lock.chunk().id) {
						// error!("Circular reference detected!; Links to itself");
						return Err(DbError::InvalidChunk("Links to itself not allowed!"));
					}

					let parent_weaks = parent_ids
						.iter()
						.filter_map(|id| self.chunks.get(id).map(Arc::downgrade));

					chunk_lock.parents.extend(parent_weaks);
				}
				// Tell those parents that this is one of their children
				chunk_lock.parents(None).iter().for_each(|v| {
					if let Ok(mut v) = v.write() {
						v.link_child(chunk);
					}
				});
				// Tell those children that this is one of their parents
				chunk_lock.children(None).iter().for_each(|v| {
					if let Ok(mut v) = v.write() {
						v.link_parent(chunk);
					}
				});

				chunk_lock.linked = true;
			}
		}

		// Keep detecting any circular reference, by recursing all parents
		{
			let parents = chunk.read().unwrap().parents(None);
			for parent in parents {
				// Iterate through all parents, linking + checking for circularity
				let child = child.unwrap_or(chunk);
				// println!("Iterate chunk {} child {:?}", parent.read().unwrap().chunk().id, Arc::as_ptr(child));
				self.link_chunk(&parent, Some(child))?;
			}
		}

		Ok(())
	}
}

/**
 * Creates a base implementation of RAM data from what was saved
 */
impl From<DBData> for DB {
	fn from(data: DBData) -> Self {
		let mut by_owner: DBMap<String, Vec<LockedWeak<DBChunk>>> = Default::default();
		let chunks: DBMap<ChunkId, LockedAtomic<DBChunk>> = data
			.chunks
			.into_iter()
			.map(|c| {
				let c = DBChunk::from(c);
				let users = c.access_users();
				let id = c.chunk().id;
				let arc = Arc::new(RwLock::new(c));
				let weak = Arc::downgrade(&arc);
				users.iter().for_each(|u| {
					by_owner
						.entry(u.to_owned())
						.and_modify(|v| {
							if !v.iter().any(|v| v.ptr_eq(&weak)) {
								v.push(weak.clone());
							};
						})
						.or_insert_with(|| vec![weak.clone()]);
				});

				(id, arc)
			})
			.collect();

		let mut db = Self {
			chunks,
			ops: data.ops,
			history: data.history,
			spine: None,
		};
		db.link_all().unwrap();
		db
	}
}
/**
 * From a reference because we're saving backups all the time, and it's easier to clone the underlying data
 */
impl From<&DB> for DBData {
	fn from(db: &DB) -> Self {
		DBData {
			chunks: db
				.chunks
				.values()
				.map(|v| v.read().unwrap().chunk().clone())
				.collect(),
			ops: db.ops.clone(),
			history: db.history.clone(),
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
