/** Designing a new Data Structure that would allow for all queries/insertions/serializations to efficiently happen */
use std::{
	collections::BTreeMap,
	ops::Deref,
	sync::{Arc, PoisonError, RwLockReadGuard, RwLockWriteGuard},
};

use common::utils::LockedAtomic;
use serde::Serialize;
use serde_json::Value;

pub type DBMap<K, V> = BTreeMap<K, V>;

use self::{graph::Graph, history::History, ops::OpRing};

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

/// The notes service's state: the graph at this moment, the ledgers
/// beside it, and the spine underneath.
///
/// **The one lock.** A `DB` lives behind one `RwLock` (`LockedAtomic<DB>`,
/// taken through [`read`] and [`write`]), and that is the only lock in
/// the service's data. Every mutation happens under the write guard and
/// leaves a new immutable [`Graph`] behind; a reader takes the read guard
/// for the length of [`DB::snapshot`] and builds everything else from the
/// snapshot with no lock held. The graph's module doc says why.
///
/// `Deref`s to its graph so the read API is written once, on [`Graph`],
/// and reads the same whether it is asked of a guard or of a snapshot.
#[derive(Default)]
pub struct DB {
	graph: Arc<Graph>,
	/// Ops we've already applied, so a replay can't double-apply
	ops: OpRing,
	/// The steps back each note keeps — undo's window, and the trash
	history: History,
	/// redb write-through (docs/persistence.md, step 3) — `None` is the
	/// unit tests' DB, and exactly what a savefile-era DB was.
	spine: Option<Arc<spine::Spine>>,
}

impl Deref for DB {
	type Target = Graph;
	fn deref(&self) -> &Graph { &self.graph }
}

impl DB {
	/// The spine, once [`spine::boot`] attached it — what the seal lane
	/// rides.
	pub fn spine(&self) -> Option<Arc<spine::Spine>> { self.spine.clone() }

	/// The graph at this moment, to build views from after the guard is
	/// gone. A pointer copy; the next write leaves this one untouched.
	pub fn snapshot(&self) -> Arc<Graph> { self.graph.clone() }

	/// The graph to mutate: in place when no snapshot is out, a copy when
	/// one is — copy-on-write at the `Arc`, so nobody mid-listing sees the
	/// change.
	fn graph_mut(&mut self) -> &mut Graph { Arc::make_mut(&mut self.graph) }
}

/// The DB's read guard.
///
/// A poisoned lock is recovered here rather than propagated: a panic
/// under the guard is a bug in one request, and turning it into every
/// later request panicking too was how one collision used to take the
/// service down. The graph's reads tolerate a torn index (a link to a
/// note that isn't there is filtered, not trusted), so what a recovered
/// guard shows is at worst one write's links missing until that note is
/// saved again.
pub fn read(db: &LockedAtomic<DB>) -> RwLockReadGuard<'_, DB> {
	db.read().unwrap_or_else(PoisonError::into_inner)
}

/// The DB's write guard; see [`read`] for the poison rule.
pub fn write(db: &LockedAtomic<DB>) -> RwLockWriteGuard<'_, DB> {
	db.write().unwrap_or_else(PoisonError::into_inner)
}

pub mod chunk;
pub mod dbchunk;
/// The on-disk shape, and the operations that keep the live one in step.
/// Public because [`def::DBData`] **is** what a pool snapshot contains, and
/// [`crate::canon`] reads one back out rather than restating its fields.
pub mod def;
/// The notes and their links as one immutable snapshot — the read API.
pub mod graph;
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
