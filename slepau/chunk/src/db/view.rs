use std::{collections::HashSet, sync::RwLockWriteGuard};

use common::utils::{fnv1a, LockedAtomic};
use serde::Serialize;
use serde_json::{Map, Value};

use super::{
	chunk,
	dbchunk::DBChunk,
	user_access::{Access, UserAccess},
};

/**
 * ChunkView is meant for specific Chunk Data
 * It turns an Rc<DBChunk> to an a specific View of it.
 * This will be customizable based on what the UI needs.
 */
#[derive(Serialize, Debug, Default)]
pub struct ChunkView {
	pub id: chunk::ChunkId,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub owner: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub value: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub created: Option<u64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub modified: Option<u64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub props: Option<Value>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub props_dynamic: Option<Value>,

	#[serde(skip_serializing_if = "Option::is_none")]
	pub parents: Option<usize>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub children: Option<usize>,

	#[serde(skip_serializing_if = "Option::is_none")]
	pub access: Option<Access>,

	/// FNV-1a of the full value, as a string (u64 doesn't survive JSON
	/// numbers). Lets clients detect a desynced editor without sending
	/// the value itself. Only set on the Edit view.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub value_hash: Option<String>,

	/// Set on a conflict copy: the original this was forked from. Lifted
	/// out of `props` so even the prop-less Notes view can mark a copy in
	/// place, instead of a conflict rotting unseen.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub conflict_of: Option<chunk::ChunkId>,

	/// **Provisional.** This node took the last write to this chunk for an
	/// owner it couldn't reach and is holding it in its stage journal
	/// (`common::stage`). It is in the local view because campers must see
	/// each other's notes; it is flagged because it has not been seen by
	/// the node that owns the dataset, and an edit a human believes is safe
	/// when it isn't is the only kind of staleness that hurts.
	///
	/// Lifted out of `props` for the same reason `conflict_of` is: even the
	/// prop-less Notes view has to be able to badge one in place.
	#[serde(skip_serializing_if = "not")]
	pub staged: bool,
}

/// `skip_serializing_if` wants a predicate over a reference; `bool`'s own
/// `Not` takes it by value.
fn not(v: &bool) -> bool { !v }

impl ChunkView {
	/// Badges this view if the stage is holding a write for it.
	///
	/// Takes the whole set rather than a bool so a caller badging a list
	/// looks the journal up once, and so the call site reads the same in
	/// every view.
	pub fn badge(mut self, staged: &HashSet<chunk::ChunkId>) -> Self {
		self.staged = staged.contains(&self.id);
		self
	}
}

/// The prop a conflict copy carries, naming the chunk it forked from
pub const CONFLICT_OF: &str = "conflict_of";

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum ViewType {
	Edit,
	Notes,
	Well,
	Graph,
	// Search,
}
impl From<(LockedAtomic<DBChunk>, &str, ViewType)> for ChunkView {
	fn from((rc, user, view_type): (LockedAtomic<DBChunk>, &str, ViewType)) -> Self {
		Self::from((&rc, user, view_type))
	}
}
impl From<(&LockedAtomic<DBChunk>, &str, ViewType)> for ChunkView {
	fn from((rc, user, view_type): (&LockedAtomic<DBChunk>, &str, ViewType)) -> Self {
		let mut db_chunk = rc.write().unwrap();
		let value_short = |db_chunk: &RwLockWriteGuard<DBChunk>| {
			let mut line = 0;
			let mut chars = 0;
			db_chunk
				.chunk()
				.value
				.chars()
				.take_while(|c| {
					if line >= 10 || chars >= 200 {
						return false;
					};
					if *c == '\n' {
						line += 1;
					};
					chars += 1;
					true
				})
				.collect::<String>()
		};
		let conflict_of = db_chunk
			.get_prop::<String>(CONFLICT_OF)
			.and_then(|v| v.trim().parse().ok());
		if user == "public" {
			Self {
				id: db_chunk.chunk().id,
				props: Some(Value::Object(Map::from_iter(db_chunk.props()))),
				value: Some(db_chunk.chunk().value.clone()),
				..Default::default()
			}
		} else {
			match view_type {
				ViewType::Well => Self {
					id: db_chunk.chunk().id,

					props: Some(Value::Object(Map::from_iter(db_chunk.props()))),
					props_dynamic: Some(Value::Object(Map::from_iter(
						db_chunk.props_dynamic(&user.into()),
					))),

					value: Some(value_short(&db_chunk)),

					owner: Some(db_chunk.chunk().owner.clone()),
					modified: Some(db_chunk.chunk().modified),
					created: Some(db_chunk.chunk().created),

					parents: Some(db_chunk.parents(Some(&user.into())).len()),
					children: Some(db_chunk.children(Some(&user.into())).len()),

					access: db_chunk.highest_access(user).and_then(|a| {
						if a == Access::Owner {
							None
						} else {
							Some(a)
						}
					}),
					value_hash: None,
					conflict_of,
					staged: false,
				},
				ViewType::Graph => Self {
					id: db_chunk.chunk().id,
					created: Some(db_chunk.chunk().created),

					props: Some(Value::Object(Map::from_iter(db_chunk.props()))),
					props_dynamic: Some(Value::Object(Map::from_iter(
						db_chunk.props_dynamic(&user.into()),
					))),

					parents: Some(db_chunk.parents(Some(&user.into())).len()),
					children: Some(db_chunk.children(Some(&user.into())).len()),
					conflict_of,
					..Default::default()
				},
				ViewType::Notes => Self {
					id: db_chunk.chunk().id,
					modified: Some(db_chunk.chunk().modified),

					// props: Some(Value::Object(Map::from_iter(db_chunk.props()))),
					// props_dynamic: Some(Value::Object(Map::from_iter(db_chunk.props_dynamic(&user.into())))),
					value: Some(value_short(&db_chunk)),

					// children: db_chunk.children(Some(&user.into())).len(),
					access: db_chunk.highest_access(user).and_then(|a| {
						if a == Access::Owner {
							None
						} else {
							Some(a)
						}
					}),
					conflict_of,
					..Default::default()
				},
				ViewType::Edit => Self {
					id: db_chunk.chunk().id,
					props: Some(Value::Object(Map::from_iter(db_chunk.props()))),
					props_dynamic: Some(Value::Object(Map::from_iter(
						db_chunk.props_dynamic(&user.into()),
					))),
					// value: Some(db_chunk.chunk().value.clone()),
					value_hash: Some(fnv1a(&db_chunk.chunk().value).to_string()),
					owner: Some(db_chunk.chunk().owner.clone()),
					parents: Some(db_chunk.parents(Some(&user.into())).len()),
					children: Some(db_chunk.children(Some(&user.into())).len()),
					modified: Some(db_chunk.chunk().modified),
					created: Some(db_chunk.chunk().created),
					// access: db_chunk
					// 	.highest_access(user)
					// 	.and_then(|a| if a == Access::Owner { None } else { Some(a) }),
					conflict_of,
					..Default::default()
				},
				// ViewType::Search => Self {
				// 	id: db_chunk.chunk().id,
				// 	value: Some(value_short(&db_chunk)),
				// 	..Default::default()
				// },
			}
		}
	}
}
impl From<(LockedAtomic<DBChunk>, &str)> for ChunkView {
	fn from((rc, user): (LockedAtomic<DBChunk>, &str)) -> Self {
		Self::from((rc, user, ViewType::Edit))
	}
}

/// **One note, on the way out of the house.** Promise 9's *"leaving is
/// trivial, forever"*, at the service door.
///
/// Not a [`ViewType`], because it is not a view an app renders: no `access`
/// badge, no parent/child counts, no `props_dynamic` — none of which mean
/// anything to a family reading a folder in five years. What it does carry is
/// the whole `value`, which every app-facing view either truncates
/// ([`ViewType::Well`], [`ViewType::Notes`]) or omits in favour of a hash
/// ([`ViewType::Edit`]), because a client is expected to ask again. An export
/// has nobody to ask.
#[derive(Serialize, Debug)]
pub struct ChunkExport {
	pub id: chunk::ChunkId,
	pub owner: String,
	pub created: u64,
	pub modified: u64,
	/// The words the family typed, in full and as text — the bar
	/// `exit_readable.rs` holds the CLI export to.
	pub value: String,
	/// The extracted statics (title, refs), so a reader has the same handles
	/// on a note that the app had.
	pub props: Value,
}

impl From<&LockedAtomic<DBChunk>> for ChunkExport {
	fn from(rc: &LockedAtomic<DBChunk>) -> Self {
		let db_chunk = rc.read().unwrap();
		let chunk = db_chunk.chunk();
		Self {
			id: chunk.id,
			owner: chunk.owner.clone(),
			created: chunk.created,
			modified: chunk.modified,
			value: chunk.value.clone(),
			props: Value::Object(Map::from_iter(db_chunk.props())),
		}
	}
}

/**
 * ChunkId is meant for Views
 * It turns an Rc<DBChunk> to an Id String
 */
#[derive(Serialize)]
pub struct ChunkId(chunk::ChunkId);
impl From<LockedAtomic<DBChunk>> for ChunkId {
	fn from(rc: LockedAtomic<DBChunk>) -> Self { Self::from(&rc) }
}
impl From<&LockedAtomic<DBChunk>> for ChunkId {
	fn from(rc: &LockedAtomic<DBChunk>) -> Self { Self(rc.read().unwrap().chunk().id) }
}
/**
 * ChunkValue
 * It turns an Rc<DBChunk> to a Value String
 */
#[derive(Serialize)]
pub struct ChunkValue(String);
impl From<LockedAtomic<DBChunk>> for ChunkValue {
	fn from(rc: LockedAtomic<DBChunk>) -> Self { Self::from(&rc) }
}
impl From<&LockedAtomic<DBChunk>> for ChunkValue {
	fn from(rc: &LockedAtomic<DBChunk>) -> Self {
		Self(rc.read().unwrap().chunk().value.clone())
	}
}
pub enum SortType {
	Modified,
	ModifiedDynamic(UserAccess),
	Created,
}
pub struct ChunkVec(pub Vec<LockedAtomic<DBChunk>>);
impl ChunkVec {
	pub fn sort(&mut self, t: SortType) {
		self.0.sort_by_cached_key(|v| {
			-(match &t {
				SortType::Created => v.read().unwrap().chunk().created,
				SortType::Modified => v.read().unwrap().chunk().modified,
				SortType::ModifiedDynamic(ua) => v
					.write()
					.unwrap()
					.get_prop_dynamic("modified", ua)
					.unwrap_or_default(),
			} as i64)
		})
	}
}
impl From<Vec<LockedAtomic<DBChunk>>> for ChunkVec {
	fn from(v: Vec<LockedAtomic<DBChunk>>) -> Self { Self(v) }
}
impl<T: From<LockedAtomic<DBChunk>>> From<ChunkVec> for Vec<T> {
	fn from(val: ChunkVec) -> Self { val.0.into_iter().map(|v| v.into()).collect() }
}
