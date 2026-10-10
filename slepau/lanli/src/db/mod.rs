//! The librarian's datasets — hash first, id second (`docs/lanli.md`).
//!
//! - **`facts`** — the deterministic tier's output, one row per unique
//!   content, keyed by the full blake3 (lowercase hex, the same address
//!   kurji's blob store uses). Dedup already matched the second machine's
//!   files to content the first machine judged, so a hash-keyed row
//!   transfers across machines, hosts trees and renames for free.
//!   `name`/`entry`/`media` are denormalized from kurji's tree at
//!   derivation time and healed on the next sweep.
//! - **`judgments`** — the model-output cache, keyed by the input's hash:
//!   a group's description under [`crate::judge::input_hash`], a look
//!   under [`crate::look::key_of`], a listen under
//!   [`crate::hear::input_hash`], the byte lease's cooling refusals under
//!   `crate::pass::lease_key`. Same input, same judgment, zero tokens, on
//!   any machine. Refusals are rows too — named, so a malformed reply is
//!   never re-asked every sweep and never a made-up label.
//! - **`vectors`** — the offset maps only. The floats live in the flat
//!   f16 sidecars (`smuni::vectors`), never in a row.
//! - **`told`** — what people said about content, in their words
//!   (`crate::told`). The one dataset here that is NOT regenerable; it
//!   rides the spine whole (`db::spine`), and every write is a fact.
//! - **the facet index, dirs, labels and clusters** — derived, never
//!   persisted: dropping the spine's rows and re-sweeping (plus one
//!   semantic pass over the cache) rebuilds identical facets from views
//!   alone.
//!
//! Node-prefixed resource ids (the plan's second key, for content-less
//! things like chunks) wait for their first customer; the hash column is
//! the whole of v1.
//!
//! ## The shape
//!
//! [`DB`] itself stays whole here — one struct, private fields — and the
//! submodules carry its methods, each next to the state it writes:
//! [`facts`] the derivation's rows, [`cache`] the model-output cache and
//! the look, [`render`] the facet index and everything derived for a
//! reader, [`grouping`] the dirs and the groups judgment happens on,
//! [`vectors`] the sidecar's offset maps, [`human`] the tables nobody can
//! re-derive, [`data`] the shape the spine imports and exports, [`spine`]
//! the crossing. The columns are an ownership *convention*, not a Rust
//! boundary: a private field is visible to every descendant of this
//! module, which is what lets each submodule read the whole struct while
//! only one of them writes any given field.

use std::{
	collections::{BTreeMap, BTreeSet},
	sync::{Mutex, RwLockReadGuard, RwLockWriteGuard},
};

use common::{
	models,
	utils::{LockRecover, LockedAtomic},
};
use serde::{Deserialize, Serialize};
use smuni::judgment::Judgment;
use spine::Rows;

use crate::{
	groups::Group,
	hear,
	judge::Judged,
	look::{self, Looked},
	told::Told,
};

mod b3;
mod cache;
mod data;
/// **The door** (`docs/lanli_plan.md` §5.1): the four calls a box that does
/// not hold the store makes into the box that does. Public because
/// [`spine::Spine::remote`] answers one, and the sweep and the union arm
/// both speak through it.
pub mod door;
mod facts;
mod fold;
mod grouping;
mod human;
mod render;
pub mod spine;
#[cfg(test)]
mod tests;
pub mod union;
mod vectors;

#[cfg(test)]
pub(crate) use b3::b3;
pub use b3::{B3, Hex};
pub use cache::Card;
pub use data::{DBData, DBStats};
pub use facts::{DirInfo, Facts, confident};
pub use grouping::{LeftPlaces, is_tree};
pub use human::ToldIndex;
pub use render::{quint_of, quint_suffixed};
pub(crate) use vectors::Gen;
pub use vectors::{Lease, VecIndex};

/// What one sweep did — the honesty row. `blob_bytes` is the cost promise
/// made countable: the deterministic sweep has no fetch path for content,
/// so a sweep that judged everything with this at zero judged it from
/// facts alone. (Tier 3's size-capped byte lease is accounted separately,
/// on [`PassStats`].)
#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug)]
#[serde(default)]
pub struct SweepStats {
	/// Tree files seen this pass.
	pub files: u64,
	/// Facts rows after the pass — unique judged content.
	pub uniques: u64,
	/// Rows written (added, updated or dropped) this pass.
	pub changed: u64,
	/// Bytes of file *content* fetched to judge. Always 0 in tiers 0–1.
	pub blob_bytes: u64,
	pub ms: u64,
	/// How long the landing held the write guard ([`DB::absorb_sweep`])
	/// — the part of `ms` every door on the box waited through. The rest
	/// of a sweep is spent reading kurji, where nothing is blocked.
	pub lock_ms: u64,
	/// Seconds since epoch.
	pub when: u64,
}

/// What one semantic pass did — the budget and the meter, visible in
/// `status` beside the sweep's account.
#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug)]
#[serde(default)]
pub struct PassStats {
	/// The judgments — groups shown to the big model: the per-sweep call
	/// cap this pass ran under, the calls actually made, the groups that
	/// stood on what they were judged (zero tokens each), the malformed
	/// replies refused (and cached, briefly).
	pub judge_budget: u64,
	pub judge_calls: u64,
	pub judge_hits: u64,
	pub judge_refusals: u64,
	/// Contents embedded by the **household door** this pass (tier 3's
	/// optional rung 2).
	pub embedded: u64,
	/// Contents embedded by the **built-in model** this pass (rung 1) —
	/// free of tokens and of network, so it carries no budget and no
	/// meter, only this count.
	pub vectored: u64,
	/// Contents whose bytes came through the size-capped lease this pass.
	pub leased: u64,
	/// Contents skipped with a named reason (the lease said too big).
	pub embed_skipped: u64,
	/// Bytes of content fetched through the size-capped lease.
	pub blob_bytes: u64,
	/// Near-dup groups after the pass.
	pub clusters: u64,
	/// The look — pictures and text heads shown to the small model: the
	/// per-sweep cap, the calls made, the cache's free answers, the named
	/// refusals.
	pub look_budget: u64,
	pub look_calls: u64,
	pub look_hits: u64,
	pub look_refusals: u64,
	pub hear_budget: u64,
	pub hear_calls: u64,
	pub hear_hits: u64,
	pub hear_refusals: u64,
	pub ms: u64,
	/// Seconds since epoch.
	pub when: u64,
}

/// The big model's mood, remembered across passes and never persisted:
/// a box that answered 404 to embeddings doesn't embed, and one that
/// timed out or was busy gets room — a doubling wait before the next try,
/// so the librarian never queues behind a person's own question every
/// sweep (`pass::give_room`).
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Patience {
	/// `/v1/embeddings` answered 404: tier 3 is off until a restart.
	pub no_embeddings: bool,
	/// The current wait, seconds — 0 until the first silence.
	pub big_backoff_secs: u64,
	/// Don't ask the big model before this, epoch seconds.
	pub big_until: u64,
}

/// **The models in force**, by capability — the `models.*` knobs as
/// [`common::models::chosen`] reads them, resolved where the loop already
/// resolves them (once per sweep, once at boot) so that no *read* of the
/// cache has to ask the knobs again: `chosen` clones the whole knob map off
/// an mtime cache, and a read happens a row at a time.
///
/// The capability is the knob's **spelling** and never the bound row's name
/// — a name is a mutable binding, and the key names the capability for
/// exactly that reason (`smuni::judgment::key_for`). Which row is in force
/// is this struct's question, and the read-side answer is
/// [`smuni::judgment::in_force`]: a row another model wrote is not an
/// answer, so a swapped model re-asks rather than inherits.
///
/// **Empty is *nothing in force*** — no binding and no fallback row — and
/// then the guard does not bite: a box with no mind for a capability is not
/// inheriting anything.
///
/// `models.embed` is deliberately absent: the vector sidecar is keyed by the
/// **embedded model's own identity**, the opposite rule on purpose
/// (`db::vectors`, `smuni::vectors`) — a vector *is* one model's own, so
/// nothing may be handed over in another's name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InForce {
	/// `models.quick` — the looks and the reads.
	pub quick: String,
	/// `models.hear` — the listens.
	pub hear: String,
	/// `models.judge` — the group judgments.
	pub judge: String,
}

impl InForce {
	/// The knobs as the box reads them, right now — the loop's own
	/// resolution, once per sweep.
	pub fn of_env() -> Self {
		Self {
			quick: models::chosen(models::QUICK),
			hear: models::chosen(models::HEAR),
			judge: models::chosen(models::JUDGE),
		}
	}

	/// The model in force for one capability, named by its knob — empty for
	/// a knob that is not one of the three ([`Self::of_env`]'s set).
	pub fn of(&self, knob: &str) -> &str {
		match knob {
			models::QUICK => &self.quick,
			models::HEAR => &self.hear,
			models::JUDGE => &self.judge,
			_ => "",
		}
	}
}

#[derive(Default, Debug)]
pub struct DB {
	/// The big model's mood — see [`Patience`]. Derived, never persisted.
	pub patience: Patience,
	/// **The models in force**, by capability, as the loop last resolved them
	/// ([`InForce::of_env`]) — what every read of a cached derivation
	/// consults to decide whether the row is *this box's* answer
	/// (`smuni::judgment::in_force`, `DB::answer`). Runtime-only like
	/// [`Patience`]: never persisted, and empty until something resolves it,
	/// which is every unit test — a DB with nothing in force reads back the
	/// rows it wrote under whatever model it named.
	pub(crate) in_force: InForce,
	/// The spine, once [`spine::boot_at`] or [`spine::boot`] attached it: redb
	/// is the truth (in this process, or behind the door), the tables below
	/// are its cache, and every write commits through it. The unit tests
	/// build spined and spineless DBs alike; `None` is exactly what a
	/// savefile-era DB was.
	pub(crate) spine: Option<std::sync::Arc<spine::Spine>>,
	facts: BTreeMap<B3, Facts>,
	judgments: BTreeMap<B3, Judgment>,
	/// Facet key (`date/2019/07`, `kind/image`, `label/home/taxes`,
	/// `dups/resume_babab…`) → members. Keys exist at full depth only;
	/// intermediate dirs are derived by range scan.
	index: BTreeMap<String, BTreeSet<B3>>,
	/// The walked directories — derived by every sweep, never persisted.
	dirs: BTreeMap<String, DirInfo>,
	/// The groups (`crate::groups`) — derived from the facts and the dirs
	/// whenever either lands, never persisted.
	groups: BTreeMap<String, Group>,
	/// The judgment cache's rendered topic labels: label → member → score.
	/// Derived every pass from the judgment cache × the current dirs;
	/// never persisted — the placard field survives, kurji's views are
	/// the ones that filter by it.
	///
	/// The score is how sure the box is that this content wears this
	/// label (`docs/kurji.md`'s item 8): a judgment's own confidence, and
	/// weaker the further down a tree it was inherited
	/// (`crate::pass::UP_DECAY`). Everything the pass renders is kept,
	/// whatever the score; a filter's `min` decides what it answers with
	/// ([`crate::resolve`]).
	labels: BTreeMap<String, BTreeMap<B3, f32>>,
	/// The judgment cache's rendered event names: event → member → score.
	/// Same shape and lifecycle as `labels`, one placard field over.
	events: BTreeMap<String, BTreeMap<B3, f32>>,
	/// The floor's own labels — `camera`, `screenshot`, `whatsapp`,
	/// `download` (`smuni::rules`) — as an index: label → members.
	/// Derived from `facts` by [`Self::rebuild_index`], never persisted.
	/// A rule is deterministic, so every member here scores 1.0: on a box
	/// with no model configured these four are the only meaning there is,
	/// and until they joined the index they reached no facet, no
	/// vocabulary and no filter at all.
	rule_labels: BTreeMap<String, BTreeSet<B3>>,
	/// Tier 3's rendered output: cluster name → members. Derived; never
	/// persisted.
	clusters: BTreeMap<String, BTreeSet<B3>>,
	/// Member → every cluster key it sits in — the map [`DB::dup_of`] was
	/// a linear scan over. Four hot paths ask it per row (the look's
	/// cache-miss, the look queue, every facet leaf, and the sweep's own
	/// refill under the write lock), and a cold cache multiplied that scan
	/// by every image the box holds: minutes of write lock on exactly the
	/// "drop the spine and re-sweep" story this crate advertises.
	///
	/// **A set, not a key.** A component cuts into one owner-closed group
	/// per owner (`smuni::clusters`, D2's ruling), so a co-owned photo
	/// sits in one cut per person. Rebuilt with `clusters`, in
	/// [`DB::set_clusters`] — the only place either moves.
	dup_index: BTreeMap<B3, BTreeSet<String>>,
	/// kurji media id → content hash. A question can name a record by the
	/// route to its bytes (`/file/<id>`) rather than by its hash, and
	/// answering that used to be a walk of every fact looking for one
	/// `media` field. Rebuilt with the index, in [`DB::rebuild_index`];
	/// the hash-smallest row wins where two ever share an id, which is
	/// what the walk it replaces already answered.
	media_index: BTreeMap<String, B3>,
	/// b3 → the told rows that reach it, group targets already expanded
	/// through the live groups ([`ToldIndex`]). Six read paths asked "what
	/// was said about this?" by scanning the whole table with a linear
	/// walk of each targeted group's members per row — per facet leaf,
	/// per thumbnail, per word. Maintained on every told write and on
	/// [`DB::regroup`]; derived, never persisted.
	told_index: ToldIndex,
	/// Bumped whenever anything a shelf verdict is derived from moves —
	/// see [`DB::shelves_mark`], which names every hook.
	shelves_mark: u64,
	/// What shelf every content sits on, derived once per stamp — see
	/// [`DB::shelved`], which owns the derivation and the invalidation
	/// alike. Behind a `Mutex` because filling a memo is a write and the
	/// ask is a read: every door here holds the DB's *read* guard, so a
	/// `&mut self` memo could only be filled by making every reader a
	/// writer. Derived, never persisted.
	shelved: Mutex<grouping::ShelvedMemo>,
	/// What the standing clusters were derived from besides the facts —
	/// the ladder's model, its threshold and how far that sidecar's floats
	/// reached (`crate::pass`'s recluster). Runtime-only like [`Patience`]:
	/// a restart forgets it, so the first sweep after a load always
	/// re-derives the folds — clusters are derived, never persisted.
	pub(crate) clusters_from: Option<(String, f32, u64)>,
	/// Vector offset maps, per model — box-local rows, never facts: a
	/// replica re-embeds or reads numbers (`db::fold`).
	vectors: BTreeMap<String, VecIndex>,
	/// Which of the box-local three have moved since the last durable
	/// write. [`DB::persist_local`] reads it, and the list of writers is
	/// on [`LocalMoved`].
	local_moved: LocalMoved,
	/// How many times the box-local rows were written to the spine. The
	/// mark's own meter, so "an untouched cycle writes nothing" is a
	/// promise with a witness — `cfg(test)` like [`Self::rebuilds`].
	#[cfg(test)]
	local_writes: u64,
	/// What the byte lease answered, by content hash. A box-local row:
	/// re-derivable, but only by asking kurji for every text file again.
	leases: BTreeMap<B3, Lease>,
	/// What people said (`crate::told`), by id. A fact now — the one table
	/// here nothing could ever re-derive, so it crosses the union lane.
	told: BTreeMap<String, Told>,
	/// What each group was judged on, last time (`crate::judge::Judged`),
	/// by group id — the re-judgment rule's memory. A box-local row.
	judged: BTreeMap<String, Judged>,
	/// What a person said about *themselves* — how they like things filed,
	/// named, dated (`crate::profile`). Told data like `told`, and like it,
	/// non-regenerable: a register on the fact lane, deletable only by its
	/// author.
	profile: BTreeMap<String, crate::profile::ProfileNote>,
	pub last_sweep: Option<SweepStats>,
	pub last_pass: Option<PassStats>,
	/// Today's churn per group (`crate::pass`'s watch discipline, "churn
	/// queues last") — a member-set fingerprint and how many times it's
	/// changed since midnight UTC. Derived, and runtime-only like
	/// [`Patience`]: a restart forgets today's count, which only ever
	/// costs a churny place its demotion for the little while it takes to
	/// change once more.
	churn: BTreeMap<String, Churn>,
	/// How many times the index has been rebuilt, and how many times the
	/// groups have been re-derived. Both are whole passes over the corpus
	/// under the write guard, and "how many of these does one cycle do"
	/// is a promise with no other way to check it — so the meter exists
	/// only under `cfg(test)`, where [`Self::rebuilds`] and
	/// [`Self::regroups`] read it.
	#[cfg(test)]
	rebuilds: u64,
	#[cfg(test)]
	regroups: u64,
	/// The rows a door test's corpus wears ([`crate::near::Vectors::held`]).
	/// The ends cells drive the real handlers, and a real handler reads its
	/// floats out of the box's home (`<home>/cache/lanli`) — so
	/// [`DB::vectors`] answers these rows when a box was handed any, and
	/// `cfg(test)` keeps the field out of a running box entirely.
	#[cfg(test)]
	held_vectors: BTreeMap<B3, Vec<f32>>,
}

impl DB {
	/// Lays down the models in force for every read below — the loop's own
	/// resolution ([`InForce::of_env`]), once per sweep and once at boot.
	///
	/// **Moves the shelf memo's stamp when it changes**: a shelf verdict is
	/// read off the group judgments, and which of those still stand is
	/// exactly what this decides.
	pub fn set_in_force(&mut self, in_force: InForce) {
		if self.in_force != in_force {
			self.in_force = in_force;
			self.shelves_moved();
		}
	}
}

#[cfg(test)]
impl DB {
	/// Index rebuilds so far — the write lock's meter (see the fields).
	pub(crate) fn rebuilds(&self) -> u64 { self.rebuilds }

	/// Group re-derivations so far.
	pub(crate) fn regroups(&self) -> u64 { self.regroups }

	/// Durable writes of the box-local rows so far — [`LocalMoved`]'s
	/// meter: a cycle that changed nothing must not appear here.
	pub(crate) fn local_writes(&self) -> u64 { self.local_writes }

	/// The held rows this box was handed, if any — see the field. `None`
	/// is a box with a real sidecar (or none), the production shape.
	pub(crate) fn held_vectors(&self) -> Option<&BTreeMap<B3, Vec<f32>>> {
		(!self.held_vectors.is_empty()).then_some(&self.held_vectors)
	}

	/// Hand a box a corpus with no sidecar behind it — the door cells'
	/// fixture ([`DB::vectors`] answers it while it stands).
	pub(crate) fn hold_vectors(&mut self, rows: BTreeMap<B3, Vec<f32>>) {
		self.held_vectors = rows;
	}
}

/// Which of the box-local three — `judged`, `leases`, `vectors` — has
/// moved since the last durable write.
///
/// The three are written *whole*, and until this mark existed a pass and
/// every sweep that landed a fact cloned, serialized and committed all of
/// them whether or not anything in them had moved — at a full corpus tens
/// of megabytes of JSON per cycle, under the write guard every door on
/// the box queues behind. [`DB::persist_local`] reads the mark and
/// writes only what it names. The rows themselves are unchanged: same
/// three keys, same JSON.
///
/// **Every writer of the three raises it, and they are all here:**
///
/// - `judged`: [`DB::judged_mut`] — raised on the *ask*, because a `&mut`
///   handed out cannot be watched, and over-marking is the only honest
///   side to be wrong on — and `DB::retire_orphans`' row moves
///   (`db/grouping.rs`);
/// - `leases`: [`DB::remember_lease`] and [`DB::retain_live`]'s prune;
/// - `vectors`: [`DB::add_vector`], [`DB::set_offsets`], [`DB::set_gen`],
///   [`DB::reconcile_sidecar`]'s drop and [`DB::retain_live`]'s prune.
///
/// A missed mark is a row lost at the next boot, so a new writer belongs
/// on that list. The prunes raise it only where they actually dropped
/// something: a sweep that found nothing new must not mark them. A *load*
/// (`DB::from`, `spine::load`, `spine::adopt`) seeds the mark clean:
/// memory there is exactly the row on disk.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
struct LocalMoved {
	judged: bool,
	leases: bool,
	vectors: bool,
}

impl LocalMoved {
	/// Nothing moved: the row on disk is the row in memory.
	fn clean(&self) -> bool { !(self.judged || self.leases || self.vectors) }
}

/// One group's churn mark — see [`DB::mark_churn`].
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
struct Churn {
	/// The calendar day (UTC, `secs / 86_400`) this count is for.
	day: u64,
	/// Distinct member-set states seen today, including the first — 1
	/// means "seen once today," which is not churn; only 2 or more is.
	count: u64,
	/// A cheap fingerprint (first 8 bytes of blake3 over the sorted
	/// member hashes) of the last member-set seen.
	key: u64,
}

impl DB {
	/// Everything a finished sweep lands, in one write: fills the new
	/// rows' borrowed looks from the cache, swaps facts and dirs together,
	/// then rebuilds the index and re-derives the groups exactly once.
	/// Answers how many rows changed, like [`Self::replace_facts`].
	///
	/// The three calls this replaces already ran under one write guard —
	/// `fill_looks`, then `replace_facts` (rebuild + regroup), then
	/// `set_dirs` (regroup again). The grouping in the middle was derived
	/// against the *previous* sweep's dirs and thrown away before any door
	/// could read it: a second walk of every group's members, paid for
	/// nothing, with every reader on the box waiting behind it.
	///
	/// The index still only rebuilds when the facts actually moved — it
	/// derives from facts, labels, events and clusters, and a sweep that
	/// found nothing new moved none of them. The groups always re-derive:
	/// the dirs landed.
	pub fn absorb_sweep(
		&mut self,
		facts: BTreeMap<B3, Facts>,
		dirs: BTreeMap<String, DirInfo>,
	) -> u64 {
		let seen = facts.keys().copied().collect();
		self.land_sweep(facts, seen, dirs)
	}

	/// [`Self::absorb_sweep`] for a sweep that already did the diffing:
	/// `derived` holds only the rows it says something new about, `seen`
	/// every key it derived at all. The landing is the same landing — the
	/// rows go in, the keys nothing said land in go out, and the index and
	/// the groups are re-derived exactly once each.
	///
	/// Splitting it is what lets a sweep stop building a whole replacement
	/// `facts` map before it can land anything (docs/ram.md, L-b/L2): the
	/// derivation streams past a short read guard a page at a time and
	/// arrives here holding only what moved. Everything a reader can
	/// observe is unchanged, including how long this holds the write guard
	/// — that is `SweepStats::lock_ms`, and it is measured, not claimed.
	///
	/// **A spined DB never drops a fact row.** The log is the membership
	/// now, and no fact can say "gone" — there is no `FactUnset` in the
	/// vocabulary (`db::fold`) — so a content kurji no longer carries keeps
	/// its row and its dangling media id, which every reader tolerates as a
	/// skipped row (`docs/family_services.md`, hazard 7). A spineless DB —
	/// the unit tests' shape, the savefile-era one — still drops, so the
	/// table equals the last derivation.
	pub fn land_sweep(
		&mut self,
		mut derived: BTreeMap<B3, Facts>,
		seen: BTreeSet<B3>,
		dirs: BTreeMap<String, DirInfo>,
	) -> u64 {
		// What the model saw rides the facts, refilled from the cache on
		// every derive — a wiped spine and a re-sweep rebuild the captions.
		// Filled *here*, under the one write guard, so a caption that
		// landed while the sweep was walking still rides the row it belongs
		// to; and the equality is asked again after it, so the count is
		// what it always was.
		self.fill_looks(&mut derived);
		derived.retain(|b3, f| self.facts.get(b3) != Some(f));
		let dropped: Vec<B3> = if self.spine.is_some() {
			Vec::new()
		} else {
			self
				.facts
				.keys()
				.filter(|b3| !seen.contains(*b3))
				.copied()
				.collect()
		};
		let changed = (derived.len() + dropped.len()) as u64;
		let mut landed: Vec<(B3, Facts)> = Vec::new();
		if changed > 0 {
			for b3 in dropped {
				self.facts.remove(&b3);
			}
			landed = derived.iter().map(|(b3, f)| (*b3, f.clone())).collect();
			self.facts.extend(derived);
			self.retain_live();
			self.rebuild_index();
			self.persist_local();
		}
		self.dirs = dirs;
		self.regroup();
		// The facts land **after** the regroup, so the words a re-key moved
		// (`db::grouping`'s `rekey_told`) are on disk first: a crash between
		// the two writes leaves a word under a group the next sweep derives
		// again, where the other order would leave it under an id nothing
		// can ever derive again. A fact row is re-derivable either way.
		self.facts_landed(landed);
		changed
	}

	/// **Rows another process landed in this store, into this box's
	/// memory** — the librarian's rows door (`docs/lanli_plan.md` §5.1).
	///
	/// On a `Local` handle the caller applies its own rows before it commits:
	/// a sweep extends `facts` and regroups, `tell` lands its row through
	/// `told_mut`. The door's writes arrive from a *different* process, so
	/// nothing here would ever see them — and the box that holds the store is
	/// the one answering `/about`, off memory and not off disk. Applying what
	/// landed is what keeps the two ends of the wire saying one thing.
	///
	/// It applies rows, never fold decisions: the writer had already made
	/// them (`DB::commit`'s rows are the fold's cache, written as given),
	/// and the box-local three are the writing process's own working memory,
	/// taken whole. The row *marks* ([`LocalMoved`]) stay untouched for the
	/// same reason — this handle has no unpersisted change of its own to
	/// declare.
	pub fn absorb_rows(&mut self, rows: Rows) {
		// The destructuring pattern is the point, and it has no `..`: a row
		// kind added to [`Rows`] stops this compiling until it is answered
		// for here too (the same discipline [`Rows::is_empty`] keeps).
		let Rows {
			facts_put,
			facts_del,
			judgments_put,
			judgments_del,
			told_put,
			told_del,
			profile_put,
			profile_del,
			local,
		} = rows;
		let facts_moved = !facts_put.is_empty() || !facts_del.is_empty();
		let told_moved = !told_put.is_empty() || !told_del.is_empty();
		let judged_moved = !judgments_put.is_empty() || !judgments_del.is_empty();

		for b3 in facts_del {
			self.facts.remove(&b3);
		}
		for (b3, row) in facts_put {
			self.facts.insert(b3, row);
		}
		for key in judgments_del {
			self.judgments.remove(&key);
		}
		for (key, row) in judgments_put {
			self.judgments.insert(key, row);
		}
		for id in told_del {
			self.told.remove(&id);
		}
		for row in told_put {
			self.told.insert(row.id.clone(), row);
		}
		for key in profile_del {
			self.profile.remove(&key);
		}
		for (key, note) in profile_put {
			self.profile.insert(key, note);
		}
		if let Some(local) = local {
			if let Some(judged) = local.judged {
				self.judged = judged;
			}
			if let Some(leases) = local.leases {
				self.leases = leases;
			}
			if let Some(vectors) = local.vectors {
				self.vectors = vectors;
			}
		}

		if facts_moved {
			self.retain_live();
			self.rebuild_index();
		}
		if facts_moved || told_moved {
			// Groups derive from the facts *and* the dirs, and a word said
			// about a pile covers whatever the pile holds now — `regroup`'s own
			// two hooks. It re-inverts the told table and bumps the shelf mark
			// itself, so the whole batch pays one pass rather than one per row.
			self.regroup();
		} else if judged_moved {
			// A judgment moves no table a group derives from; the shelf memo
			// rests on it, though (`remember`'s own hook).
			self.shelves_moved();
		}
	}

	/// The sweep's rows and the facts they are the cache of, in one
	/// swallowing commit — a disk that says no must not stop the librarian,
	/// and the next sweep re-derives what this one failed to land.
	fn facts_landed(&mut self, landed: Vec<(B3, Facts)>) {
		if self.spine.is_none() || landed.is_empty() {
			return;
		}
		let ops: Vec<spine::Op> = landed
			.iter()
			.map(|(b3, facts)| spine::Op::FactSet {
				b3: *b3,
				facts: facts.clone(),
			})
			.collect();
		self.commit_soon(
			spine::Rows {
				facts_put: landed,
				..Default::default()
			},
			ops,
			SWEEP_AUTHOR,
		);
	}

	/// Sound nobody has listened to yet, in the order it's worth hearing:
	/// what a person spoke about first, the gallery before the attic,
	/// newest first. Refusals still cooling off are the pass's to skip.
	pub fn hear_candidates(&self) -> Vec<B3> {
		let told: BTreeSet<&B3> = self.told.values().flat_map(|t| t.b3s.iter()).collect();
		let mut out: Vec<(&B3, &Facts)> = self
			.facts
			.iter()
			.filter(|(b3, f)| {
				hear::hears(&f.kind) && !f.owners.is_empty() && self.heard_of(b3).is_none()
			})
			.collect();
		out.sort_by(|a, b| {
			told
				.contains(b.0)
				.cmp(&told.contains(a.0))
				.then(a.1.kept.cmp(&b.1.kept))
				.then(b.1.created.cmp(&a.1.created))
				.then(a.0.cmp(b.0))
		});
		out.into_iter().map(|(b3, _)| *b3).collect()
	}

	/// The look's queue: images the current contract hasn't seen — curated
	/// before kept, newest `created` first, hash as the tie. A near-dup
	/// cluster's non-representative members drop out the moment the
	/// representative has a look — [`Self::look_of`] already answers for
	/// them, so nothing here is ever a look worth asking for (seam 8's
	/// budget saving). Cloned on purpose: the caller looks over the
	/// network and must not sit on the lock.
	///
	/// **And the model now in force is part of "hasn't seen"**: the key names
	/// the capability and never the row behind it, so a look another model
	/// wrote is no look ([`Self::answer`]) — the picture goes back in the
	/// queue and is looked at again.
	pub fn look_candidates(&self) -> Vec<B3> {
		let told: BTreeSet<&B3> = self.told.values().flat_map(|t| t.b3s.iter()).collect();
		let mut out: Vec<(&B3, &Facts)> = self
			.facts
			.iter()
			.filter(|(b3, f)| {
				(look::looks_at(&f.kind) || look::reads_sound(&f.kind, &f.heard))
					&& !f.owners.is_empty()
					&& self
						.answer(models::QUICK, &look::key_of(&f.kind, b3))
						.and_then(|j| j.look())
						.is_none()
					&& !self.borrows_a_look(b3)
			})
			.collect();
		// What a person spoke about first, then the gallery before the
		// attic, the biggest pictures before the icons, newest first — an
		// order for *when*; nothing is left out
		out.sort_by(|a, b| {
			told
				.contains(b.0)
				.cmp(&told.contains(a.0))
				.then(a.1.kept.cmp(&b.1.kept))
				.then(b.1.pixels.cmp(&a.1.pixels))
				.then(b.1.created.cmp(&a.1.created))
				.then(a.0.cmp(b.0))
		});
		out.into_iter().map(|(b3, ..)| *b3).collect()
	}
}

/// The read guard, taken so one panic can't shut the box's doors.
///
/// An unwrapped `.read()` is a promise that nothing ever panics while a
/// writer holds the lock — and the sweep path is full of places that
/// could. One of them poisons the lock and then **every** request after
/// it panics too, and the periodic save gives up as well, until somebody
/// restarts the process. A poisoned DB is not a corrupt one: what people
/// said is written down eagerly and everything else is derived from a
/// sweep, so carrying on is the honest answer and going deaf is not.
///
/// The recovery itself is [`LockRecover`]'s, not a fifth copy of it —
/// this pair exists for the names lanli's call sites read by, and a rule
/// the whole box keeps is one the whole box spells one way.
pub fn read_db(db: &LockedAtomic<DB>) -> RwLockReadGuard<'_, DB> { db.rlock() }

/// The write guard, recovered the same way — see [`read_db`].
pub fn write_db(db: &LockedAtomic<DB>) -> RwLockWriteGuard<'_, DB> { db.wlock() }

/// The author a sweep's facts are minted under: the librarian itself,
/// never a person. The proof on each fact is the box's node key
/// (`docs/family_services.md`, lanli: "the sweep is the box's").
pub(crate) const SWEEP_AUTHOR: &str = "lanli";
