/** Designing a new Data Structure that would allow for all queries/insertions/serializations to efficiently happen */
use std::{collections::BTreeMap, sync::Arc};

use common::utils::LockedAtomic;
use serde::Serialize;
use serde_json::Value;

pub type DBMap<K, V> = BTreeMap<K, V>;

use self::{chunk::ChunkId, history::History, ops::OpRing};

/// Graphview allows for a tree structure to be represented
/// - If there's a GraphView, there's a value
/// - If children is Some, then children was queried and will be included
/// - If children is None, then children wasn't meant to to be included
///
/// Meant to be declarative about what was queried or wasn't, as to reduce ambiguity.
#[derive(Serialize, Debug, PartialEq)]
pub struct GraphView(
	Value,
	#[serde(skip_serializing_if = "Option::is_none")] Option<Vec<GraphView>>,
);

/// An improved 2.0, reference counted version,
/// Very much an improvement over the
/// last RAM DB representation that used lookups for everything.
#[derive(Default)]
pub struct DB {
	chunks: DBMap<ChunkId, LockedAtomic<dbchunk::DBChunk>>,
	// by_owner: DBMap<String, Vec<LockedWeak<dbchunk::DBChunk>>>,
	/// Ops we've already applied, so a replay can't double-apply
	ops: OpRing,
	/// The steps back each note keeps — undo's window, and the trash
	history: History,
	/// redb write-through (docs/persistence.md, step 3) — `None` is the
	/// unit tests' DB, and exactly what a savefile-era DB was.
	spine: Option<Arc<spine::Spine>>,
}

impl DB {
	/// The spine, once [`spine::boot`] attached it — what the seal lane
	/// rides.
	pub fn spine(&self) -> Option<Arc<spine::Spine>> { self.spine.clone() }
}

pub mod chunk;
pub mod dbchunk;
/// The on-disk shape, and the operations that keep the live one in step.
/// Public because [`def::DBData`] **is** what a pool snapshot contains, and
/// [`crate::canon`] reads one back out rather than restating its fields.
pub mod def;
/// Note history: the retention window behind undo and the trash.
pub mod history;
pub mod ops;
/// The spine (docs/persistence.md, step 3): redb as chunk's truth on
/// disk, behind the same [`DB`] API — the schema, the boot ladder, the
/// write-through commits.
pub mod spine;
pub mod user_access;
pub mod view;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_graph;
