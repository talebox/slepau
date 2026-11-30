use std::{collections::HashSet, sync::Arc};

use common::{
	utils::{DbError, diff_calc, fnv1a, get_secs},
	vreji::log_node,
};
/**
 * A DB without a reference (normalized title) implementation and actual dynamic memory pointers instead of repetitive lookups.
 * Should be orders of magnitud simpler and faster.
 */
use log::{error, warn};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{
	DB,
	chunk::{Chunk, ChunkId},
	cue::Cues,
	dbchunk::DBChunk,
	device::Devices,
	graph::{Cut, Graph},
	history::{History, Step, StepView},
	mark::{Marks, Reads},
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
	/// Omitted while empty: a box with no ring writes none
	#[serde(skip_serializing_if = "OpRing::is_empty")]
	pub ops: OpRing,
	/// The steps back each note keeps (`super::history`). Omitted while
	/// empty, the same way.
	#[serde(skip_serializing_if = "History::is_empty")]
	pub history: History,
	/// Each member's place (`super::mark`). Omitted while empty, the same
	/// way — a box where nobody has read yet writes none.
	#[serde(skip_serializing_if = "Marks::is_empty")]
	pub marks: Marks,
	/// Each member's read rows, one per note (`super::mark`). Omitted while
	/// empty, the same way.
	#[serde(skip_serializing_if = "Reads::is_empty")]
	pub reads: Reads,
	/// **A device's two durable facts** (`super::device`): the `name` a hand
	/// gave a screen and the `idle` it falls back to — the only part of a
	/// `stage/{device}` row that outlives a restart (`docs/persistence.md`,
	/// "The room's durable facts"). Omitted while empty, the same way.
	#[serde(skip_serializing_if = "Devices::is_empty")]
	pub devices: Devices,
}

/// What a write left behind, for whoever has to tell people about it.
///
/// The graph rides along on purpose: the view that echoes the edit to
/// everyone else is built from the state *this* write produced, after the
/// guard is gone, with no lock held — not from whatever the DB holds by
/// the time the broadcast runs.
pub struct Landed {
	/// Whose access changed with this write
	pub users_to_notify: HashSet<String>,
	/// The line diff from the value it replaced
	pub diff: Vec<String>,
	/// The note as stored
	pub chunk: Arc<DBChunk>,
	/// The graph as this write left it
	pub graph: Arc<Graph>,
}

impl DB {
	/// Deletes a chunk by id, returns list of users for which access changed
	pub fn del_chunk(
		&mut self,
		ids: HashSet<ChunkId>,
		user: &str,
	) -> Result<HashSet<String>, DbError> {
		// public assertion
		if user == "public" {
			error!("Public tried to delete {:?}", ids);
			return Err(DbError::AuthError);
		}

		let mut changed = HashSet::<String>::default();
		// What each id gets: the record goes (the owner rides the spine's
		// `ChunkDel` for audit, the whole record goes into history as the
		// trash entry), or the user's own access comes off it
		// A local plan for one delete call: both arms are records built here
		// and consumed here. Boxing would add an allocation per id to shrink a
		// vector that lives for one request.
		#[allow(
			clippy::large_enum_variant,
			reason = "a local two-arm plan for one call — boxing adds an allocation per id for a size nothing keeps"
		)]
		enum Plan {
			Remove(Chunk),
			Replace(DBChunk),
		}
		// Every id is checked before any is touched: a bad id in the set
		// answers with its error and the rest are exactly as they were,
		// whichever order the set iterates in
		let mut plans = Vec::with_capacity(ids.len());
		for id in ids {
			let chunk = self.get_chunk_(id).ok_or(DbError::NotFound)?;
			if chunk.has_access(&(user.to_owned(), Access::Admin).into()) {
				changed.extend(chunk.access_diff(None));
				plans.push(Plan::Remove(chunk.chunk().clone()));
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
					.unwrap_or_default();
				access.retain(|ua| ua.user != user); // Remove all of this users's access
				if !chunk.r#override("access", json!(access)) {
					error!("Couldn't do shit here");
					return Err(DbError::AuthError);
				};
				plans.push(Plan::Replace(chunk));
			} else {
				return Err(DbError::AuthError);
			}
		}

		let mut to_remove = Vec::<Chunk>::default();
		for plan in plans {
			match plan {
				Plan::Remove(record) => {
					self.graph_mut().remove(record.id);
					to_remove.push(record);
				},
				Plan::Replace(chunk) => {
					let owner = chunk.chunk().owner.clone();
					self.set_chunk(chunk, owner.as_str())?;
					changed.insert(user.into());
				},
			}
		}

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
			// Each tombstone is a fact of its own: the author's op (this box
			// mints it — deletes are never journaled by a client) and the
			// words it took, so a fold places it against the right version.
			let ops = to_remove
				.iter()
				.map(|record| Op::ChunkDel {
					id: record.id,
					owner: record.owner.clone(),
					at,
					op_id: common::socket::mint_op(),
					base: fnv1a(&record.value).to_string(),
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
		chunk: DBChunk,
		user: &str,
	) -> Result<HashSet<String>, DbError> {
		self.put_chunk(chunk, user, Journal::Auto)
	}

	/// **The losing half of a race.** The copy row goes in through the
	/// ordinary graph door; the fact the log carries is the write that lost
	/// — the fold and every replay derive the copy from it, so all replicas
	/// name the same one ([`super::conflict`]). Nothing on the main line
	/// moves.
	pub(crate) fn land_conflict(
		&mut self,
		loser: &Chunk,
		copy: DBChunk,
		base: &str,
		op: &str,
		user: &str,
	) -> Result<HashSet<String>, DbError> {
		self.put_chunk(
			copy,
			user,
			Journal::Fact(Op::ChunkSet {
				chunk: Box::new(loser.clone()),
				op_id: op.to_owned(),
				base: Some(base.to_owned()),
			}),
		)
	}

	fn put_chunk(
		&mut self,
		mut chunk: DBChunk,
		user: &str,
		journal: Journal,
	) -> Result<HashSet<String>, DbError> {
		// public assertion
		if user == "public" {
			error!("Public can't set/modify a chunk.");
			return Err(DbError::AuthError);
		}

		// The record being replaced, whole — history's step back

		let (diff_users, was) = match self.get_chunk_(chunk.chunk().id) {
			Some(chunk_old) => {
				// Updating

				// Perform update check
				if !chunk_old.try_clone_to(&mut chunk, user) {
					return Err(DbError::AuthError);
				}

				(
					chunk_old.access_diff(Some(&chunk)),
					Some(chunk_old.chunk().clone()),
				)
			},
			_ => {
				// Creating
				// If creating a chunk, user has to be same as Chunk owner
				chunk.set_owner(user.to_owned());

				(chunk.access_diff(None), None)
			},
		};

		// The value hash this write was made against: what the fold checks a
		// later `base` against, and what a conflict copy derives from. `was`
		// is about to move into history, so it is read first.
		let base = was.as_ref().map(|was| fnv1a(&was.value).to_string());

		// Into the graph: links resolved, a loop refused before anything
		// moves. The stored post-state (owner set, `modified` stamped) comes
		// back whole — and so does any name this note's arrival left
		// dangling to keep the graph a forest.
		let put = self.graph_mut().put(chunk)?;
		put.cut.iter().for_each(say_cut);
		let stored = put.stored.chunk().clone();
		let id = stored.id;
		let mut rows = Rows {
			chunks_put: vec![stored.clone()],
			..Default::default()
		};
		// A replaced value is a step back, in the same commit as the value
		// that replaced it — the two never disagree on disk
		if was.is_some_and(|was| self.history.supersede(was, &stored, user)) {
			self.restate_history(&mut rows, vec![id]);
		}

		// Write-through: the row, and the fact it leaves — a `ChunkSet`
		// carried whole so a replay is an upsert (and folds the same history
		// step). A journaled write leaves the author's op; the rest mint one.
		if self.spine.is_some() {
			let fact = match journal {
				Journal::Auto => Op::ChunkSet {
					chunk: Box::new(stored),
					op_id: common::socket::mint_op(),
					base,
				},
				Journal::Named(op_id) => Op::ChunkSet {
					chunk: Box::new(stored),
					op_id,
					base,
				},
				Journal::Fact(fact) => fact,
			};
			self.commit(rows, vec![fact], user);
		}

		Ok(diff_users)
	}

	/// A note under the id the client minted — or `Ok(None)` when that id
	/// is already taken, by anyone's note. The insert is the check, under
	/// the one `&mut self`: looked up a moment earlier under a read guard,
	/// an id landing in the gap turned the create into an update — the
	/// same user's note silently overwritten, or `AuthError` where the
	/// answer was "taken".
	pub fn create(
		&mut self,
		chunk: DBChunk,
		user: &str,
	) -> Result<Option<HashSet<String>>, DbError> {
		self.create_with(chunk, user, None)
	}

	/// [`DB::create`] for a journaled write: the fact carries the author's
	/// own op id.
	pub(crate) fn create_journaled(
		&mut self,
		chunk: DBChunk,
		user: &str,
		op: &str,
	) -> Result<Option<HashSet<String>>, DbError> {
		self.create_with(chunk, user, Some(op.to_owned()))
	}

	fn create_with(
		&mut self,
		chunk: DBChunk,
		user: &str,
		op: Option<String>,
	) -> Result<Option<HashSet<String>>, DbError> {
		if user == "public" {
			return Err(DbError::AuthError);
		}
		if self.contains(chunk.chunk().id) {
			return Ok(None);
		}
		let journal = op.map_or(Journal::Auto, Journal::Named);
		self.put_chunk(chunk, user, journal).map(Some)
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
		let allowed = match self.get_chunk_(id) {
			Some(live) => live.has_access(&user.into()),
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
			.filter(|id| !self.contains(*id))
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
	) -> Result<Landed, DbError> {
		let was = self
			.history(id, user)?
			.get(n)
			.map(|step| step.was.clone())
			.ok_or(DbError::NotFound)?;
		if self.contains(id) {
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
		let chunk = self.get_chunk(id, user).ok_or(DbError::NotFound)?;
		Ok(Landed {
			users_to_notify,
			diff: diff_calc("", &value),
			chunk,
			graph: self.snapshot(),
		})
	}

	/// Chunk update called by socket, adds `diff` information to returned Result
	pub fn update_chunk(&mut self, chunk: DBChunk, user: &str) -> Result<Landed, DbError> {
		self.update_chunk_with(chunk, user, None)
	}

	fn update_chunk_with(
		&mut self,
		chunk: DBChunk,
		user: &str,
		op: Option<String>,
	) -> Result<Landed, DbError> {
		let id = chunk.chunk().id;
		let last_value = self
			.get_chunk(id, user)
			.map(|v| v.chunk().value.clone())
			.ok_or(DbError::NotFound)?;
		let value = chunk.chunk().value.clone();
		let journal = op.map_or(Journal::Auto, Journal::Named);
		let users_to_notify = self.put_chunk(chunk, user, journal)?;
		let chunk = self.get_chunk(id, user).ok_or(DbError::NotFound)?;
		Ok(Landed {
			users_to_notify,
			diff: diff_calc(&last_value, &value),
			chunk,
			graph: self.snapshot(),
		})
	}

	/// A journaled write's fast-forward: [`DB::update_chunk`], but only if
	/// `base` — the `value_hash` the writer last saw — is still the current
	/// value's. `Ok(None)` is a stale base: nothing was touched, and the
	/// caller takes the conflict path.
	///
	/// One stale base is not a conflict: the one carrying the words already
	/// there. An acked edit a phone sends again after a crash arrives with
	/// the base it was made against — stale precisely *because* it landed —
	/// and, after enough other writes, with an op the ring has let go
	/// (`ops::RING_SIZE`), so the replay door doesn't catch it. Nothing to
	/// apply and nothing to copy: it lands as itself, untouched, no step
	/// back. Not a merge — promise 6 stands. A writer's right is still
	/// checked: a reader holding the current words gets what a reader gets.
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
	) -> Result<Option<Landed>, DbError> {
		self.fast_forward_with(chunk, user, base, None)
	}

	/// [`DB::fast_forward`] for a journaled write: the fact carries the
	/// author's own op id.
	pub(crate) fn fast_forward_journaled(
		&mut self,
		chunk: DBChunk,
		user: &str,
		base: &str,
		op: &str,
	) -> Result<Option<Landed>, DbError> {
		self.fast_forward_with(chunk, user, base, Some(op.to_owned()))
	}

	fn fast_forward_with(
		&mut self,
		chunk: DBChunk,
		user: &str,
		base: &str,
		op: Option<String>,
	) -> Result<Option<Landed>, DbError> {
		let id = chunk.chunk().id;
		let stored = self.get_chunk(id, user).ok_or(DbError::NotFound)?;
		let current = stored.chunk().value.clone();
		if base != fnv1a(&current).to_string() {
			if chunk.chunk().value != current {
				return Ok(None);
			}
			if !stored.has_access(&(user.to_owned(), Access::Write).into()) {
				return Err(DbError::AuthError);
			}
			return Ok(Some(Landed {
				users_to_notify: HashSet::new(),
				diff: Vec::new(),
				chunk: stored,
				graph: self.snapshot(),
			}));
		}
		self.update_chunk_with(chunk, user, op).map(Some)
	}
}

/// What a write-through commit journals beside its rows: the fact builder
/// for [`DB::put_chunk`].
///
/// [`Journal::Auto`] mints a fresh op id — the plain doors (HTTP, the
/// un-journaled socket path, restores, internal rewrites) have no author's
/// op to carry. [`Journal::Named`] is one that arrived off a client
/// journal. [`Journal::Fact`] is the losing half of a race: the rows are a
/// conflict copy's, the fact is the write that lost.
enum Journal {
	Auto,
	Named(String),
	Fact(Op),
}

/**
 * Creates a base implementation of RAM data from what was saved
 */
impl From<DBData> for DB {
	fn from(data: DBData) -> Self {
		// A loop in the data is not a reason to refuse to boot: the words
		// are all here, one link per loop is dangling, and the box says so
		let (graph, cut) = Graph::build(data.chunks);
		cut.iter().for_each(say_cut);
		Self {
			graph: Arc::new(graph),
			ops: data.ops,
			history: data.history,
			marks: data.marks,
			reads: data.reads,
			// The room's rows: `stage/{device}` is live and `pose/{device}` is an
			// intent, so neither has a field here; a screen re-echoes its row on boot.
			// **The device facts are the exception** (`docs/persistence.md`, "The
			// room's durable facts"): a hand's `name` and a screen's `idle` are words
			// about the device, so they ride the backup and come back at boot — with
			// no live row beside them until the screen echoes again.
			cues: Cues::with_devices(data.devices),
			// The fold's held frames are not data: a restart owes nobody a notice
			// it never sent (`crate::socket::Notices`).
			notices: Default::default(),
			spine: None,
		}
	}
}
/// A name left dangling to keep the graph a forest, said twice: in the
/// log, and in vreji as `chunk_cycle_cut` (child, parent).
fn say_cut((child, parent): &Cut) {
	warn!(
		"Note {child} names {parent} as a parent, which loops back to it — kept both, left \
		 that link dangling."
	);
	log_node("chunk_cycle_cut", [
		child.inner().into(),
		parent.inner().into(),
		0,
		0,
		0,
	]);
}

/**
 * From a reference because we're saving backups all the time, and it's easier to clone the underlying data
 */
impl From<&DB> for DBData {
	fn from(db: &DB) -> Self {
		DBData {
			chunks: db.values().map(|v| v.chunk().clone()).collect(),
			ops: db.ops.clone(),
			history: db.history.clone(),
			marks: db.marks.clone(),
			reads: db.reads.clone(),
			devices: db.cues.devices().clone(),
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
