//! The op-log — every mutation, written once (docs/anchor.md, M0b: "the
//! window and the wire are one object at two lengths").
//!
//! An append-only table beside the state tables ([`super::spine`]),
//! recording each mutation as a small, replayable entry: seq, time, actor
//! when it was cheap to know, and the op body. Two future readers are
//! named and neither exists yet — the **history window** (M5's undo) and
//! **attic replication** (the same log, replayed to another box). This
//! module is the writer plus the minimal read API those readers will
//! start from; retention is a window (`kurji::MEDIA_HISTORY_WINDOW_SECS`)
//! that blob GC's grace period must meet or exceed when GC arrives.
//!
//! What is deliberately *not* logged: derived data. Version artifacts,
//! hit counts, probes and the migration's learned hashes are recomputable
//! at cost and never precious (the doctrine's third row) — they ride the
//! state tables but would only bloat a journal whose readers replay
//! *meaning*.
//!
//! Ops carry the ids they were born with (a replay that re-rolled random
//! ids would journal a different world), and the tree ops carry the
//! entry whole — same field names dacru's tree journal speaks (`kind`,
//! `size`, `mtime`, blob hash), plus the identity the journal added.

use std::collections::BTreeSet;

use common::utils::LockRecover;
use serde::{Deserialize, Serialize};

use super::{
	ClaimSource, DB, Media, MediaId,
	taken::Taken,
	tree::{Entry, EntryId},
	views::{View, ViewId},
};

/// Serde folds a present `null` into an absent `Option`; an outcome needs
/// the two apart ("became undated" vs "untouched"), so `null` reads as
/// `Some(None)` here and only a missing key is `None` (the default).
fn de_outcome<'de, D: serde::Deserializer<'de>>(
	d: D,
) -> Result<Option<Option<Taken>>, D::Error> {
	Option::<Taken>::deserialize(d).map(Some)
}

/// One journal row: what happened, when, and who did it — the generic
/// shape ([`common::spine::OpEntry`]) carrying kurji's [`Op`] behind its
/// [`Stamped`] counter.
pub type OpEntry = common::spine::OpEntry<super::spine::Stamped>;

/// The op body. Small and replayable: [`DB::apply`] takes any sequence of
/// these into the same state the writer had.
// The wire's own ops: every service builds and matches these by name, so
// boxing the big variant would rewrite the constructors for a size hint.
#[allow(
	clippy::large_enum_variant,
	reason = "the wire's own ops, built and matched by name everywhere — boxing a variant respells the constructors"
)]
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
	/// A record is born — carried whole, its id and `created` included.
	MediaAdd { media: Box<Media>, owner: String },
	/// Dedup gave an existing record another owner.
	OwnerAdd { id: MediaId, owner: String },
	/// One owner let go; the record may live on under others (or claims).
	OwnerDel { id: MediaId, owner: String },
	/// The record itself is gone — nothing owned it, nothing claimed it.
	MediaDel { id: MediaId },
	/// The hand's fact: [`Media::counted`] set or cleared — an album, a
	/// share or an explicit promotion touched this record (or let it go).
	/// `shared` is a fact of its own and never moves with this one.
	CounterSet { id: MediaId, counted: bool },
	/// The owner-editable fields, as the patch stated them — and the date
	/// ladder's outcome when the patch moved it: absent = untouched,
	/// `null` = the record became undated, a date = what it became (a told
	/// one, or the rung a clear or a rename fell back to). Additive: rows
	/// from before the rung load as untouched.
	MediaPatch {
		id: MediaId,
		#[serde(skip_serializing_if = "Option::is_none")]
		name: Option<String>,
		#[serde(skip_serializing_if = "Option::is_none")]
		shared: Option<bool>,
		#[serde(
			default,
			skip_serializing_if = "Option::is_none",
			deserialize_with = "de_outcome"
		)]
		taken: Option<Option<Taken>>,
		/// The sealed original's manifest address, when a door learned one
		/// after the record was born. Additive: rows from before the bytes
		/// half load as untouched.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		pool: Option<pool::seal::Address>,
	},
	/// One referrer's full statement (`DB::set_claims` semantics: what it
	/// no longer says is dropped; orphans that lose their last reason to
	/// exist are logged as their own [`Op::MediaDel`] right behind).
	ClaimsSet {
		service: String,
		referrer: String,
		ids: BTreeSet<MediaId>,
	},
	/// One service's public-read grants, whole (`DB::reconcile_public`,
	/// post-merge): which of its referrers' records a logged-out request
	/// may read — the share closure's media half.
	PublicSet {
		service: String,
		sources: BTreeSet<String>,
	},
	/// A view born, edited, or its `starter` set minted — carried whole,
	/// like [`Op::MediaAdd`] (`docs/kurji.md`'s seam 2: views are small,
	/// so create and edit both restate the full record).
	ViewSet { view: View },
	/// A view deleted — a starter deletes like any other.
	ViewDel { id: ViewId },
	/// A directory born (`mkdir`, or an ingest's implicit dir).
	TreeMkdir {
		entry: Entry,
		parent: EntryId,
		name: String,
	},
	/// The journal write: `parent/name` now looks like `entry`.
	TreeUpsert {
		entry: Entry,
		parent: EntryId,
		name: String,
	},
	/// A name for already-anchored content — hardlink semantics.
	TreeLink {
		entry: Entry,
		parent: EntryId,
		name: String,
	},
	/// The O(1) rename: one slot deleted, one inserted, the id unmoved.
	TreeMv {
		id: EntryId,
		from_parent: EntryId,
		from_name: String,
		parent: EntryId,
		name: String,
	},
	/// The unlink — a demotion from views, never a byte operation. The
	/// removed entry rides along whole so the undo can re-link it
	/// mechanically; `None` on rows written before it did (those refuse to
	/// undo, politely, instead of rebuilding a guess).
	TreeRm {
		id: EntryId,
		parent: EntryId,
		name: String,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		entry: Option<Entry>,
	},
}

impl DB {
	/// Replays one op — the reader's half of the log. Applying the ops a
	/// writer journaled, in order, onto the state the writer started from
	/// reproduces the state the writer ended with; that identity is what
	/// makes the log the history window *and* the wire.
	///
	/// Deliberately tolerant: an op about an id that isn't there is a
	/// no-op, because a `ClaimsSet` replay already collects the orphans
	/// its writer logged explicit [`Op::MediaDel`]s for.
	///
	/// Never writes through — replay is not a new mutation to journal.
	pub fn apply(&mut self, op: &Op) {
		match op {
			Op::MediaAdd { media, owner } => {
				let id = media.id;
				if !self.media.contains(id) {
					if let Some(b3) = media.meta.b3() {
						self.index_hash(b3, id);
					}
					self.media.born((**media).clone());
				}
				self.apply_owner(id, owner);
			},
			Op::OwnerAdd { id, owner } => self.apply_owner(*id, owner),
			Op::OwnerDel { id, owner } => {
				let Some(media) = self.get(*id) else { return };
				self.owner_ids_del(owner, *id);
				if let Some(t) = media.rlock().taken {
					self.taken_index_del(owner, *id, t.ts);
				}
			},
			Op::MediaDel { id } => {
				self.purge_tasks(*id);
				let Some(media) = self.get(*id) else { return };
				self.media.gone(*id);
				self.owner_ids_purge(*id);
				let (b3, taken, versions) = {
					let m = media.rlock();
					(
						m.meta.b3(),
						m.taken,
						m.versions.values().map(|v| v.meta.size).sum::<u64>(),
					)
				};
				if let Some(b3) = b3 {
					self.unindex_hash(&b3, *id);
				}
				if let Some(t) = taken {
					let key = (t.ts, *id);
					for set in self.by_taken.values_mut() {
						set.remove(&key);
					}
					self.by_taken.retain(|_, set| !set.is_empty());
				}
				// The record's version rows leave the cache budget's running
				// total with it — the write path always did this, the replay
				// never did, and the two have to agree or a box that folded a
				// pool head boots believing it is over budget.
				self.conversion_add(0, versions);
			},
			Op::CounterSet { id, counted } => {
				let Some(media) = self.get(*id) else { return };
				media.wlock().counted = *counted;
			},
			Op::MediaPatch {
				id,
				name,
				shared,
				taken,
				pool,
			} => {
				let Some(media) = self.get(*id) else { return };
				let old_taken = {
					let mut m = media.wlock();
					if let Some(v) = name {
						m.name = v.clone();
					}
					if let Some(v) = shared {
						m.shared = *v;
					}
					if let Some(v) = pool {
						m.meta.set_pool(*v);
					}
					let old = m.taken;
					if let Some(new) = taken {
						m.taken = *new;
					}
					old
				};
				// The date moved: the per-owner index follows, like the writer's did
				if let Some(new) = taken
					&& *new != old_taken
				{
					for owner in self.owners_of(*id) {
						if let Some(t) = old_taken {
							self.taken_index_del(&owner, *id, t.ts);
						}
						if let Some(t) = new {
							self.taken_index_add(&owner, *id, t.ts);
						}
					}
				}
			},
			Op::ClaimsSet {
				service,
				referrer,
				ids,
			} => {
				self.set_claims_mem(
					ClaimSource {
						service: service.clone(),
						id: referrer.clone(),
					},
					ids.clone(),
				);
			},
			Op::PublicSet { service, sources } => self.set_public_mem(service, sources.clone()),
			Op::ViewSet { view } => self.apply_view_set(view),
			Op::ViewDel { id } => self.apply_view_del(*id),
			// The tree's rows are its own to move
			_ => self.tree.apply(op),
		}
	}

	/// [`Op::MediaAdd`]/[`Op::OwnerAdd`]'s shared half: the id onto the
	/// ownership index and the date onto the timeline's, once and the way
	/// [`DB::add`] does — so a boot that folds ops-since a checkpoint ends
	/// holding the same indexes a live box would.
	fn apply_owner(&mut self, id: MediaId, owner: &str) {
		let Some(media) = self.get(id) else { return };
		if self.owns(owner, id) {
			return;
		}
		self.owner_ids_add(owner, id);
		if let Some(t) = media.rlock().taken {
			self.taken_index_add(owner, id, t.ts);
		}
	}
}
