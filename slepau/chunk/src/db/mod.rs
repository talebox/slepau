/** Designing a new Data Structure that would allow for all queries/insertions/serializations to efficiently happen */
use std::{
	cell::Cell,
	collections::BTreeMap,
	ops::{Deref, DerefMut},
	sync::{Arc, RwLockReadGuard, RwLockWriteGuard},
};

use common::utils::{LockRecover, LockedAtomic};
use serde::Serialize;
use serde_json::Value;

use crate::socket::Notices;

pub type DBMap<K, V> = BTreeMap<K, V>;

use self::{
	cue::Cues,
	graph::Graph,
	history::History,
	mark::{Marks, Reads},
	ops::OpRing,
};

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
	/// Each member's place: how far they have read, one row per member
	/// ([`mark::Marks`]). The member's own — `since` reads it, and no
	/// other view does. It is the legacy floor now: a note with no
	/// [`reads`](Self::reads) row for it is judged against this place.
	marks: Marks,
	/// Each member's read rows: one read per (member, note), the `modified`
	/// second they saw of that note ([`mark::Reads`]). The member's own —
	/// the `unread` field and `views/mark` read it, and no other member's
	/// view does.
	reads: Reads,
	/// **The room's rows** (`docs/vidni.md` §7.1, [`cue`]): `stage/{device}`,
	/// the room's state as one act at a time, and `pose/{device}`, the one intent
	/// left on the wire — in two maps ([`cue::Cues`]). The live row is not a
	/// record — it is in no graph and no op ring, and the module doc says why a
	/// box that restarted owes nobody a replay. **Two of its fields are facts**
	/// ([`device`]): a hand's `name` and a screen's `idle` are durable, written
	/// through the spine like a member's marks and reads, so the fridge does not
	/// need naming again after a restart.
	cues: Cues,
	/// **The notices this box is holding for the fold** ([`Notices`],
	/// `crate::socket::NOTICE_FOLD`): what an applied `stage/{device}` / `stage`
	/// write put aside so a burst leaves one value frame per resource. It is not
	/// data — [`def::DBData`] never carries it (a restart owes nobody a frame it
	/// never sent: a page re-reads), and it is here because the fold is per
	/// database, not per connection: two writes inside one window may come from
	/// two of this box's sockets, and the notice has to leave through the fanout
	/// they share (`crate::socket::Notices` says why).
	notices: Notices,
	/// redb write-through (docs/persistence.md, step 3) — `None` is the
	/// unit tests' DB.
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

	/// The fold's own handle — a pointer copy, taken with the guard gone
	/// (`Notices` locks its own map and nothing here).
	pub(crate) fn notices(&self) -> Notices { self.notices.clone() }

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
///
/// The recovery itself is [`LockRecover`]'s, not a second copy of it —
/// this wrapper exists for [`write`]'s counter and for the name, and a
/// rule the whole box keeps is one the whole box spells one way.
pub fn read(db: &LockedAtomic<DB>) -> RwLockReadGuard<'_, DB> { db.rlock() }

/// The DB's write guard; see [`read`] for the poison rule.
///
/// Counts itself on this thread ([`writing`]), so a caller that builds a
/// listing after a write can prove it let go first.
pub fn write(db: &LockedAtomic<DB>) -> WriteGuard<'_> {
	let guard = db.wlock();
	WRITING.with(|w| w.set(w.get() + 1));
	WriteGuard(guard)
}

thread_local! {
	static WRITING: Cell<u32> = const { Cell::new(0) };
}

/// `true` while this thread holds the DB's write guard. This thread's own
/// count, so a writer on another task can't fool it — which is what lets
/// the socket check that an edit's echo is built after the guard, where a
/// walk over the saved note's subtree blocks nobody.
pub fn writing() -> bool { WRITING.with(|w| w.get() > 0) }

/// [`write`]'s guard: the `RwLock`'s own, counted.
pub struct WriteGuard<'a>(RwLockWriteGuard<'a, DB>);

impl Deref for WriteGuard<'_> {
	type Target = DB;
	fn deref(&self) -> &DB { &self.0 }
}
impl DerefMut for WriteGuard<'_> {
	fn deref_mut(&mut self) -> &mut DB { &mut self.0 }
}
impl Drop for WriteGuard<'_> {
	fn drop(&mut self) { WRITING.with(|w| w.set(w.get().saturating_sub(1))); }
}

pub mod chunk;
/// Conflict copies: the loser's id and value, derived from its own op so
/// every replica computes the same copy (`docs/replication.md`).
pub mod conflict;
pub mod cue;
pub mod dbchunk;
/// The on-disk shape, and the operations that keep the live one in step.
/// Public because [`def::DBData`] **is** what a pool snapshot contains, and
/// [`crate::canon`] reads one back out rather than restating its fields.
pub mod def;
/// **A device's two durable facts** (`docs/vidni.md` §7.4, §7.5): the `name` a
/// hand gave a screen and the `idle` it falls back to — the part of a
/// `stage/{device}` row that outlives a restart (`docs/persistence.md`, "The
/// room's durable facts").
pub mod device;
/// chunk's fold: a set of facts to state, with no arrival order, wall time
/// or local history in it (`docs/replication.md`, "The engine").
pub mod fold;
/// The notes and their links as one immutable snapshot — the read API.
pub mod graph;
/// Note history: the retention window behind undo and the trash.
pub mod history;
/// The member's place: how far each has read, and the `since` read over
/// it (`docs/notes.md`).
pub mod mark;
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
