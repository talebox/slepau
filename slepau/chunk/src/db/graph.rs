//! The notes graph as one immutable snapshot.
//!
//! **Why there are no locks in here.** The graph used to be a lock per
//! note — `Arc<RwLock<DBChunk>>` with `Weak` parent and child pointers —
//! walked in both directions by whoever needed a view. A listing climbed
//! from a child to its parents while a save descended from a parent to its
//! children, each holding one note and wanting the next: an ABBA deadlock
//! that took the whole service with it once, was patched with a memo mutex,
//! and came back. And a save's `try_write().unwrap()` on a note some
//! reader was looking at panicked *under the DB guard*, which poisoned the
//! DB lock, which killed every handler after it — a service dead from one
//! microsecond collision. A lock-ordering rule held by discipline is the
//! thing this codebase proved it can't hold, so the rule is gone with the
//! locks (`docs/robustness_2026-09-06.md`, CHUNK-1/2/4, decided §5-D2).
//!
//! **The shape.** A [`Graph`] is plain data: the notes, each behind an
//! `Arc` so handing one out is a pointer copy, and the links between them
//! as ids. Nothing in it is ever mutated after a reader can see it:
//!
//! - A **reader** takes the DB's read guard just long enough to clone the
//!   `Arc<Graph>` ([`super::DB::snapshot`]), drops it, and builds its
//!   views, counts and sorts from that snapshot with no lock held. Every
//!   view in one listing comes from one moment, so a listing is consistent
//!   with itself by construction.
//! - A **writer** mutates under the DB's write guard through
//!   `Arc::make_mut` ([`super::DB::graph_mut`]): in place when nobody
//!   holds a snapshot, on a copy when somebody does — copy-on-write at the
//!   `Arc`, so a reader mid-listing keeps the graph it started with and the
//!   next reader gets the new one. The copy is `O(notes)` of `Arc` bumps
//!   and id sets, paid only while a listing overlaps a save; measure
//!   before caching anything about it.
//!
//! Nothing here can poison, because nothing here can panic while holding
//! a lock — there is no lock to hold. Nothing here can deadlock, because
//! there is nothing to wait on.
//!
//! **Links.** The block names parents by id (`parents: losab_barub`). A
//! name is *resolved* when the note it names is here and linking wouldn't
//! close a loop, and then it is an edge in both [`Graph::parents`] and
//! [`Graph::children`]. A name for a note that isn't here yet — a
//! client-minted id arriving out of order, a note in the trash — waits in
//! `named_by` and resolves the moment the note arrives, so a restore
//! brings its links back with it.
//!
//! **Loops.** Only a new link can make one, so only a new link is walked:
//! a save that leaves the block's parents as they were keeps its links
//! exactly as they were and is never refused for a loop it didn't make. A
//! save that changes them walks upward from every parent it names, over
//! every name a note here carries — resolved or dangling — and is refused
//! with the parent that leads back, so a loop can't be rebuilt the long
//! way round through a dangling name. A note arriving (created, restored)
//! links to the parents it names; the names already waiting on it resolve
//! one by one, and one that would close a loop stays dangling — the newer
//! block wins, and the caller says so. Data that already holds a loop —
//! two boxes merging, an imported checkpoint — boots anyway:
//! [`Graph::build`] keeps every note's words verbatim and cuts one link
//! per loop so the graph is a forest again. A dangling name resolves the
//! moment the loop it would close is gone: when the other side's parents
//! change, or at the next boot.

use std::{
	collections::{BTreeSet, HashSet},
	sync::Arc,
};

use common::utils::DbError;
use log::warn;
use serde_json::{Value, json};

use super::{
	DBMap, GraphView,
	chunk::{Chunk, ChunkId},
	dbchunk::DBChunk,
	mark::ReadState,
	user_access::UserAccess,
};

/// A `(child, parent)` name left dangling to keep the graph a forest
pub type Cut = (ChunkId, ChunkId);

/// The notes and the links between them, at one moment. See the module
/// doc for why it is plain data and how it is shared.
#[derive(Default, Clone, Debug)]
pub struct Graph {
	chunks: DBMap<ChunkId, Arc<DBChunk>>,
	/// child → the parents it names that are here and not cut
	parents: DBMap<ChunkId, BTreeSet<ChunkId>>,
	/// parent → the notes here whose line 1 names it, not cut
	children: DBMap<ChunkId, BTreeSet<ChunkId>>,
	/// child → every parent id its line 1 names, here or not, cut or not
	names: DBMap<ChunkId, BTreeSet<ChunkId>>,
	/// the inverse: named parent id, here or not → the notes naming it.
	/// Where a name waits until the note it names arrives.
	named_by: DBMap<ChunkId, BTreeSet<ChunkId>>,
}

/// What [`Graph::put`] left behind
pub(super) struct Put {
	/// The note as stored
	pub stored: Arc<DBChunk>,
	/// Names waiting on a note that just arrived and were left dangling,
	/// because resolving them would have closed a loop
	pub cut: Vec<Cut>,
}

impl Graph {
	// ── the writer's half: only ever called under the DB's write guard ──

	/// Boot: every record in, every name that has a note behind it
	/// resolved, every loop cut — the cuts handed back for the caller to
	/// say so. Never refuses, never panics: the rows are whatever they
	/// are, and the box has to come up from them.
	pub(super) fn build(records: Vec<Chunk>) -> (Self, Vec<Cut>) {
		let mut graph = Self::default();
		for record in records {
			let chunk = DBChunk::from(record);
			let id = chunk.chunk().id;
			graph.name(id, chunk.parent_ids().into_iter().collect());
			graph.chunks.insert(id, Arc::new(chunk));
		}
		let mut cut = vec![];
		let names: Vec<(ChunkId, Vec<ChunkId>)> = graph
			.named_by
			.iter()
			.filter(|(parent, _)| graph.chunks.contains_key(parent))
			.map(|(parent, children)| (*parent, children.iter().copied().collect()))
			.collect();
		for (parent, children) in names {
			for child in children {
				if child == parent {
					// A loop of one
					cut.push((child, parent));
				} else {
					graph.link(child, parent);
				}
			}
		}
		cut.extend(graph.cut_cycles());
		(graph, cut)
	}

	/// A note in: created or replaced. The module doc's loop rules, in
	/// order: a refusal happens before anything moves.
	pub(super) fn put(&mut self, chunk: DBChunk) -> Result<Put, DbError> {
		let id = chunk.chunk().id;
		let named: BTreeSet<ChunkId> = chunk.parent_ids().into_iter().collect();
		if named.contains(&id) {
			return Err(DbError::InvalidChunk("A note can't be its own parent."));
		}
		let old = self.chunks.get(&id).cloned();
		// A save that leaves line 1's parents alone made no new link: its
		// links stay exactly as they are, cut ones included, and nothing is
		// walked
		let relink = old.is_none() || self.names.get(&id) != Some(&named);
		if relink
			&& old.is_some()
			&& let Some(hit) = self.loops_from(&named, id)
		{
			warn!("Refused a save of {id}: linking it under {hit} loops back to it.");
			return Err(DbError::Custom(format!(
				"{hit} is already below this note — linking under it makes a loop."
			)));
		}

		let stored = Arc::new(chunk);
		self.chunks.insert(id, stored.clone());
		let mut cut = vec![];
		if relink {
			if let Some(old) = &old {
				self.unlink(old);
			}
			self.name(id, named.clone());
			for parent in &named {
				if self.chunks.contains_key(parent) {
					self.link(id, *parent);
				}
			}
			// The names waiting on this note resolve now — each unless it
			// would close a loop, in which case it stays dangling. News only
			// when the note is new; an edit that leaves one dangling left it
			// as it found it.
			for child in self.waiting_for(id) {
				if self.parents.get(&child).is_some_and(|p| p.contains(&id)) {
					continue;
				}
				if self.loops_from(&BTreeSet::from([id]), child).is_some() {
					if old.is_none() {
						cut.push((child, id));
					}
				} else {
					self.link(child, id);
				}
			}
		}
		Ok(Put { stored, cut })
	}

	/// A note out. Its children keep naming it — the name waits in
	/// `named_by`, so a restore under the same id relinks them.
	pub(super) fn remove(&mut self, id: ChunkId) -> Option<Arc<DBChunk>> {
		let gone = self.chunks.get(&id).cloned()?;
		self.unlink(&gone);
		if let Some(children) = self.children.remove(&id) {
			for child in children {
				if let Some(parents) = self.parents.get_mut(&child) {
					parents.remove(&id);
				}
			}
		}
		self.chunks.remove(&id);
		Some(gone)
	}

	/// Records what `id`'s line 1 names, both ways round
	fn name(&mut self, id: ChunkId, named: BTreeSet<ChunkId>) {
		for parent in &named {
			self.named_by.entry(*parent).or_default().insert(id);
		}
		if named.is_empty() {
			self.names.remove(&id);
		} else {
			self.names.insert(id, named);
		}
	}

	/// The notes here that name `id` as a parent
	fn waiting_for(&self, id: ChunkId) -> Vec<ChunkId> {
		self
			.named_by
			.get(&id)
			.into_iter()
			.flatten()
			.copied()
			.filter(|child| *child != id && self.chunks.contains_key(child))
			.collect()
	}

	/// Would linking under `from` loop back to `target`? Walks upward from
	/// each of `from` over every name a note here carries — resolved or
	/// dangling — and answers with the one whose chain reaches `target`.
	/// A visited set, so a loop already in the data can't spin it.
	fn loops_from(&self, from: &BTreeSet<ChunkId>, target: ChunkId) -> Option<ChunkId> {
		let mut seen = HashSet::new();
		for origin in from {
			let mut stack = vec![*origin];
			while let Some(id) = stack.pop() {
				if id == target {
					return Some(*origin);
				}
				if !self.chunks.contains_key(&id) || !seen.insert(id) {
					continue;
				}
				if let Some(named) = self.names.get(&id) {
					stack.extend(named.iter().copied());
				}
			}
		}
		None
	}

	fn link(&mut self, child: ChunkId, parent: ChunkId) {
		self.parents.entry(child).or_default().insert(parent);
		self.children.entry(parent).or_default().insert(child);
	}

	/// Drops `old`'s own links upward and its names — what a relink or a
	/// delete undoes before it does anything else
	fn unlink(&mut self, old: &DBChunk) {
		let id = old.chunk().id;
		if let Some(parents) = self.parents.remove(&id) {
			for parent in parents {
				if let Some(children) = self.children.get_mut(&parent) {
					children.remove(&id);
					if children.is_empty() {
						self.children.remove(&parent);
					}
				}
			}
		}
		for parent in self.names.remove(&id).into_iter().flatten() {
			if let Some(naming) = self.named_by.get_mut(&parent) {
				naming.remove(&id);
				if naming.is_empty() {
					self.named_by.remove(&parent);
				}
			}
		}
	}

	/// One link cut per loop, so the graph is a forest again. A depth-first
	/// walk upward over the resolved links, in id order so the same data
	/// cuts the same link on every boot; a back edge is a loop, and the
	/// link that closes it is the one that goes.
	fn cut_cycles(&mut self) -> Vec<Cut> {
		#[derive(Clone, Copy, PartialEq)]
		enum Mark {
			OnPath,
			Done,
		}
		let mut marks: DBMap<ChunkId, Mark> = DBMap::new();
		let mut cuts = vec![];
		let ids: Vec<ChunkId> = self.chunks.keys().copied().collect();
		for root in ids {
			if marks.contains_key(&root) {
				continue;
			}
			marks.insert(root, Mark::OnPath);
			let mut stack: Vec<(ChunkId, Vec<ChunkId>)> = vec![(root, self.parent_ids(root))];
			while let Some((node, pending)) = stack.last_mut() {
				let node = *node;
				match pending.pop() {
					Some(parent) => match marks.get(&parent) {
						Some(Mark::OnPath) => cuts.push((node, parent)),
						Some(Mark::Done) => {},
						None => {
							marks.insert(parent, Mark::OnPath);
							let above = self.parent_ids(parent);
							stack.push((parent, above));
						},
					},
					None => {
						marks.insert(node, Mark::Done);
						stack.pop();
					},
				}
			}
		}
		for (child, parent) in &cuts {
			if let Some(parents) = self.parents.get_mut(child) {
				parents.remove(parent);
			}
			if let Some(children) = self.children.get_mut(parent) {
				children.remove(child);
			}
		}
		cuts
	}

	fn parent_ids(&self, id: ChunkId) -> Vec<ChunkId> {
		self
			.parents
			.get(&id)
			.map(|parents| parents.iter().copied().collect())
			.unwrap_or_default()
	}

	// ── the reader's half: lock-free on a snapshot ──

	pub fn len(&self) -> usize { self.chunks.len() }
	pub fn is_empty(&self) -> bool { self.chunks.is_empty() }
	pub fn contains(&self, id: ChunkId) -> bool { self.chunks.contains_key(&id) }
	/// Every note, in id order — what a checkpoint writes
	pub(super) fn values(&self) -> impl Iterator<Item = &Arc<DBChunk>> {
		self.chunks.values()
	}

	/// The parents `id` links to that `ua` may see — all of them when `ua`
	/// is `None`.
	pub fn parents(&self, id: ChunkId, ua: Option<&UserAccess>) -> Vec<Arc<DBChunk>> {
		self.neighbours(self.parents.get(&id), ua)
	}
	/// The children linked to `id` that `ua` may see — all of them when
	/// `ua` is `None`.
	pub fn children(&self, id: ChunkId, ua: Option<&UserAccess>) -> Vec<Arc<DBChunk>> {
		self.neighbours(self.children.get(&id), ua)
	}
	fn neighbours(
		&self,
		ids: Option<&BTreeSet<ChunkId>>,
		ua: Option<&UserAccess>,
	) -> Vec<Arc<DBChunk>> {
		ids
			.into_iter()
			.flatten()
			.filter_map(|id| self.visible(*id, ua))
			.cloned()
			.collect()
	}
	/// The note at `id`, if it is here and `ua` may see it. A link to a
	/// note that isn't here is no link: the index is kept in step, and a
	/// stale entry is filtered rather than trusted.
	fn visible(&self, id: ChunkId, ua: Option<&UserAccess>) -> Option<&Arc<DBChunk>> {
		self
			.chunks
			.get(&id)
			.filter(|chunk| ua.is_none_or(|ua| chunk.has_access(ua)))
	}
	/// Whether any parent `id` links to is one `ua` may see — the roots of
	/// a listing are the notes with none.
	fn has_visible_parent(&self, id: ChunkId, ua: &UserAccess) -> bool {
		self
			.parents
			.get(&id)
			.is_some_and(|parents| parents.iter().any(|p| self.visible(*p, Some(ua)).is_some()))
	}

	/// The dynamic `modified`: the newest save in the note or anything
	/// below it that `ua` may see — a folder is as fresh as its freshest
	/// page. Walks down through children the user can read, once each,
	/// over the id index.
	pub fn modified_dynamic(&self, id: ChunkId, ua: &UserAccess) -> u64 {
		let Some(root) = self.chunks.get(&id) else {
			return 0;
		};
		let mut newest = root.chunk().modified;
		let mut seen = HashSet::from([id]);
		let mut stack = vec![id];
		while let Some(id) = stack.pop() {
			for child_id in self.children.get(&id).into_iter().flatten() {
				if let Some(child) = self.visible(*child_id, Some(ua))
					&& seen.insert(*child_id)
				{
					newest = newest.max(child.chunk().modified);
					stack.push(*child_id);
				}
			}
		}
		newest
	}

	/// **Whether `id`, or anything below it, is past what this member has
	/// read** — the row's own `unread` (`db/view.rs::ChunkView`).
	///
	/// The *walk* is [`modified_dynamic`](Self::modified_dynamic)'s: down
	/// through children `ua` may see, once each. The *judgement* is per
	/// note, though: each is past what the member read of **that** note
	/// ([`ReadState::floor`]), not past one number for the whole island.
	/// That is the fix the owner's ruling asks for — opening a parent
	/// leaves every child it drew untouched, because a child has its own
	/// row, and two notes in one second cannot shadow one another.
	///
	/// A row answers for itself and its descendants and nobody above it
	/// (`slepau/tavla/src/conversation/view.rs::unread`'s shape): an
	/// ancestor's read is not this row's, and a note the member may not
	/// read is filtered by `visible` and so never counted.
	pub fn unread(&self, id: ChunkId, ua: &UserAccess, reads: &ReadState) -> bool {
		let Some(root) = self.visible(id, Some(ua)) else {
			return false;
		};
		if root.chunk().modified > reads.floor(id) {
			return true;
		}
		let mut seen = HashSet::from([id]);
		let mut stack = vec![id];
		while let Some(id) = stack.pop() {
			for child_id in self.children.get(&id).into_iter().flatten() {
				if let Some(child) = self.visible(*child_id, Some(ua))
					&& seen.insert(*child_id)
				{
					if child.chunk().modified > reads.floor(*child_id) {
						return true;
					}
					stack.push(*child_id);
				}
			}
		}
		false
	}

	/// The computed props a view carries beside the extracted ones
	pub fn props_dynamic(&self, id: ChunkId, ua: &UserAccess) -> Vec<(String, Value)> {
		vec![("modified".into(), json!(self.modified_dynamic(id, ua)))]
	}

	/// Goes through tree and creates a GraphView
	///
	/// - If root=None, iter=0 --> [Value::Null ] // We pull nothing
	/// - If root=None, iter=1 --> [Value::Null, [ ["basab"] ] ] // We pull 1rst level
	/// - If root=None, iter=2 --> [Value::Null, [ ["basab", [["basorb"]] ] ] ] // We pull 2nd level
	pub fn subtree<CF, VF>(
		&self,
		root: Option<&Arc<DBChunk>>,
		ua: &UserAccess,
		// Function that modifies children, perhaps to sort them
		children_fn: &CF,
		// Function that turns Node -> View
		view_fn: &VF,
		iter: i32,
	) -> GraphView
	where
		CF: Fn(Vec<Arc<DBChunk>>) -> Vec<Arc<DBChunk>>,
		VF: Fn(&Arc<DBChunk>) -> Value,
	{
		// public assertion
		if ua.user == "public" {
			return GraphView(Value::Null, None);
		}

		match root {
			Some(chunk) => GraphView(
				view_fn(chunk),
				(iter > 0).then(|| {
					children_fn(self.children(chunk.chunk().id, Some(ua)))
						.into_iter()
						.map(|root| self.subtree(Some(&root), ua, children_fn, view_fn, iter - 1))
						.collect()
				}),
			),
			None => GraphView(
				Value::Null,
				(iter > 0).then(|| {
					// The roots: what the user may see and has no visible parent
					let roots = self
						.chunks
						.values()
						.filter(|chunk| {
							chunk.has_access(ua) && !self.has_visible_parent(chunk.chunk().id, ua)
						})
						.cloned()
						.collect();
					children_fn(roots)
						.into_iter()
						.map(|root| self.subtree(Some(&root), ua, children_fn, view_fn, iter - 1))
						.collect()
				}),
			),
		}
	}

	/// Get all chunks for a particular user
	pub fn get_chunks(&self, user: &str) -> Vec<Arc<DBChunk>> {
		// public assertion
		if user == "public" {
			return vec![];
		}
		let ua = user.into();
		self
			.chunks
			.values()
			.filter(|chunk| chunk.has_access(&ua))
			.cloned()
			.collect()
	}
	/// Only used for when _supers want access
	pub fn get_chunk_(&self, id: ChunkId) -> Option<Arc<DBChunk>> {
		self.chunks.get(&id).cloned()
	}
	/// Every chunk's value, whoever's it is — the claims reconciler
	/// (`crate::claims`) reads these for media references, and the public
	/// bit rides along so a shared note's media travels with it. A visitor
	/// rather than a `Vec` so a whole-DB scan clones nothing.
	pub fn for_each_value(&self, mut f: impl FnMut(ChunkId, &str, bool)) {
		self
			.chunks
			.iter()
			.for_each(|(id, chunk)| f(*id, chunk.chunk().value.as_str(), chunk.is_public()));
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
	/// - [`Graph::get_chunks`] and [`Graph::subtree`] return nothing for
	///   `public`, which is also what empties search (it filters
	///   `get_chunks`) and the socket's `views/*`.
	/// - [`super::DB::set_chunk`] and [`super::DB::del_chunk`] refuse
	///   `public`, which is what makes every write path — HTTP
	///   `PUT`/`DELETE`, the socket's plain edit, and a journaled write's
	///   create/fast-forward/conflict branches alike — refuse it.
	pub fn get_chunk_public(&self, id: ChunkId) -> Option<Arc<DBChunk>> {
		self
			.chunks
			.get(&id)
			.filter(|chunk| chunk.is_public())
			.cloned()
	}
	///  Gets a chunk by id
	pub fn get_chunk(&self, id: ChunkId, user: &str) -> Option<Arc<DBChunk>> {
		// public assertion: one door, spelled out above
		if user == "public" {
			return self.get_chunk_public(id);
		}
		self
			.chunks
			.get(&id)
			.filter(|chunk| chunk.is_public() || chunk.has_access(&user.into()))
			.cloned()
	}
}
