//! The record cache — `DB`'s `media` map, bounded (docs/ram.md, K5).
//!
//! redb is the record of authority ([`super::spine`]); this holds the
//! records somebody is actually using. A miss reads the row back
//! (`spine::read_record`, ~µs against redb's warm page cache — the
//! `SPINE_CACHE_MB` 256 MiB one), hydrates it exactly as a boot would
//! ([`super::def::hydrate`]) and admits it here.
//!
//! # The write model, and why it can't fork
//!
//! **Writes go through the cache, and the cache hands out one copy of a
//! record — never two.** A mutation takes `DB::get`, writes under that
//! record's own guard, and commits its row in the same motion, exactly
//! as it did when every record was resident forever. Nothing writes to
//! redb "around" the cache and nothing invalidates a live entry.
//!
//! The failure that shape has to refuse is a record **forking**: an
//! entry evicted while a request still holds it, a second reader then
//! faulting a fresh copy off the row, and two live `Arc<RwLock<Media>>`
//! for one id writing over each other — "my edit came back", with
//! nothing failing while it happens. So:
//!
//! > **An entry is evicted only when the cache is its last holder.**
//!
//! [`Arc::strong_count`] is read under this type's own mutex, and the
//! only way to obtain a record is [`MediaCache::look`], which takes that
//! same mutex. So a count of 1 observed here means nobody else has one
//! and nobody can get one until we let go — the entry is unreachable the
//! instant we drop it, and a later fill is the *first* copy again, not a
//! second. An entry somebody is holding simply stays; the bound is soft
//! in exactly the amount that is genuinely in use.
//!
//! The alternative shape — writes go to redb and invalidate the entry —
//! was refused: half the call sites here hold a `LockedAtomic<Media>`
//! across a mutation, so "invalidate" would have to mean "and everyone
//! holding one must re-read", which is the fork with extra steps.
//!
//! # What is *not* bounded
//!
//! [`Inner::ids`] — one `u64` per record on the box, the **existence
//! oracle**. With a bounded map, "not in the map" stops meaning "not on
//! this box", and every `contains_key` existence test would silently
//! start answering "gone" for a cold record. So the id set stays whole
//! (~9 MB at a million records, against `by_hash`'s ~80 MB), and an id
//! it doesn't hold never costs a redb read.
//!
//! # The cap, and what happens under it
//!
//! `cap` is set when the spine attaches ([`DB::attach_spine`]) and is
//! `0` — no bound at all — until then: a `DB` with no spine is the
//! savefile-era shape, where this map *is* the truth and evicting from
//! it would lose a record. Every unit test runs that way.
//!
//! Eviction is by recency of use, in two generations rather than a
//! per-entry LRU list: a fill lands in `hot`, a hit in `cold` is
//! promoted back to `hot`, and every `cap/2` fills the older generation
//! is dropped. That is O(1) per access with no intrusive list and no
//! second popularity signal — the record's own `count`/`last_hit` stay
//! what they always were, the *artifact* cache's eviction key.

use std::{
	collections::{HashMap, HashSet},
	sync::{Arc, Mutex, RwLock},
};

use common::utils::{LockedAtomic, MutexRecover};

use super::{Media, MediaId};

/// What the cache knows about an id — the three answers `contains_key`
/// used to collapse into two.
pub(super) enum Slot {
	/// Resident: the one live copy of this record.
	Hot(LockedAtomic<Media>),
	/// On this box, not in memory. Read the row.
	Cold,
	/// Not on this box at all — no row to look for.
	Unknown,
}

#[derive(Debug, Default)]
pub(super) struct MediaCache(Mutex<Inner>);

#[derive(Debug, Default)]
struct Inner {
	/// Every record id the box holds. See the module doc: this is the
	/// existence oracle and it is never bounded.
	ids: HashSet<MediaId>,
	/// The residents, this generation.
	hot: HashMap<MediaId, LockedAtomic<Media>>,
	/// Last generation's, still pinned and still promotable.
	cold: HashMap<MediaId, LockedAtomic<Media>>,
	/// Admissions since the last generation flip. Counting them rather
	/// than testing `hot.len()` is what bounds the work: a rotation that
	/// frees nothing (everything still in use) can't then run again on
	/// the very next fill.
	since: usize,
	/// Residents allowed, both generations. `0` disables eviction
	/// entirely — see the module doc.
	cap: usize,
}

impl MediaCache {
	/// A boot's answer: the box holds these records, and `resident` of
	/// them are in hand.
	///
	/// The spine's load leaves `resident` **empty** — it derived its
	/// indexes from the rows and every record can be read back, so a
	/// boot's resident cost is the indexes and nothing else. The
	/// recovery ladder's load fills it, because a `DB` built from owned
	/// data has no rows to read back from until `adopt` writes them: for
	/// that DB this map *is* the truth, which is the same reason nothing
	/// bounds it until a spine attaches.
	pub(super) fn holding(
		ids: HashSet<MediaId>,
		resident: HashMap<MediaId, LockedAtomic<Media>>,
	) -> Self {
		Self(Mutex::new(Inner {
			ids,
			hot: resident,
			..Default::default()
		}))
	}

	/// The bound, from [`kurji::media_cache_records`]. Set when the spine
	/// attaches and never before: without one, this map is the truth.
	pub(super) fn bound(&self, cap: usize) { self.0.mlock().cap = cap; }

	/// What this id is (see [`Slot`]). A hit in the older generation is
	/// promoted, which is the whole of the recency signal.
	pub(super) fn look(&self, id: MediaId) -> Slot {
		let mut inner = self.0.mlock();
		if let Some(media) = inner.hot.get(&id) {
			return Slot::Hot(media.clone());
		}
		if let Some(media) = inner.cold.remove(&id) {
			inner.hot.insert(id, media.clone());
			return Slot::Hot(media);
		}
		if inner.ids.contains(&id) {
			Slot::Cold
		} else {
			Slot::Unknown
		}
	}

	/// Is this record on the box at all? Never touches redb.
	pub(super) fn contains(&self, id: MediaId) -> bool { self.0.mlock().ids.contains(&id) }

	/// How many records the box holds — residents and cold rows alike.
	/// This is what `DBStats` and the boot log mean by "media records".
	pub(super) fn count(&self) -> usize { self.0.mlock().ids.len() }

	/// How many of them are in memory right now — the bound's own number,
	/// for the tests that check it holds.
	#[cfg(test)]
	pub(super) fn resident(&self) -> usize {
		let inner = self.0.mlock();
		inner.hot.len() + inner.cold.len()
	}

	/// Every id the box holds. Allocates the whole set, so it is for the
	/// tests that genuinely want all of them — a walk wants
	/// [`super::DB::for_each_record`] instead.
	#[cfg(test)]
	pub(super) fn ids(&self) -> Vec<MediaId> {
		self.0.mlock().ids.iter().copied().collect()
	}

	/// Every *resident* record, for the one case where residency is the
	/// truth: a `DB` with no spine.
	///
	/// The handles are collected under this type's mutex and the
	/// callback runs after it is dropped. `f` takes each record's own
	/// guard, and a writer holding one of those and then asking for a
	/// record is the other order — the only place the two locks could
	/// ever meet, closed by never holding both.
	pub(super) fn for_each_resident(&self, mut f: impl FnMut(&LockedAtomic<Media>)) {
		let held: Vec<LockedAtomic<Media>> = {
			let inner = self.0.mlock();
			inner
				.hot
				.values()
				.chain(inner.cold.values())
				.cloned()
				.collect()
		};
		for media in &held {
			f(media);
		}
	}

	/// A record that has just been born — `DB::add`, the op-log's
	/// `MediaAdd`, the boot rebuild. Its id joins the existence oracle,
	/// and it starts out hot because whoever made it is about to use it.
	pub(super) fn born(&self, media: Media) -> LockedAtomic<Media> {
		let id = media.id;
		let mut inner = self.0.mlock();
		inner.ids.insert(id);
		// Already here (a replay re-stating a record, a racing add): the
		// live copy wins. Two `Arc`s for one id is the one thing this type
		// exists to refuse.
		if let Some(held) = inner.hot.get(&id).or_else(|| inner.cold.get(&id)) {
			return held.clone();
		}
		let media = Arc::new(RwLock::new(media));
		inner.admit(id, media.clone());
		media
	}

	/// A record read back off its row. Same rule as [`MediaCache::born`]
	/// — a copy that is already live wins, so a fill that raced another
	/// fill hands both callers the same record — and the id must already
	/// be known, because that is what said there was a row to read.
	pub(super) fn filled(&self, media: Media) -> LockedAtomic<Media> {
		let id = media.id;
		let mut inner = self.0.mlock();
		if let Some(held) = inner.hot.get(&id) {
			return held.clone();
		}
		if let Some(held) = inner.cold.remove(&id) {
			inner.hot.insert(id, held.clone());
			return held;
		}
		let media = Arc::new(RwLock::new(media));
		inner.admit(id, media.clone());
		media
	}

	/// A record leaves the box. Answers the live copy if there was one —
	/// the caller may still be holding it, which is fine: it is
	/// unreachable through here from now on, and nothing will ever mint a
	/// second one, because the id is off the oracle too.
	pub(super) fn gone(&self, id: MediaId) -> Option<LockedAtomic<Media>> {
		let mut inner = self.0.mlock();
		inner.ids.remove(&id);
		let media = inner.hot.remove(&id);
		let cold = inner.cold.remove(&id);
		media.or(cold)
	}

	/// Drops every resident record nothing else is holding — what the
	/// bound would eventually do, on demand. The tests use it to make a
	/// cold box without writing a million records; nothing in production
	/// calls it.
	#[cfg(test)]
	pub(super) fn evict_all(&self) {
		let mut inner = self.0.mlock();
		inner.since = 0;
		let mut keep = std::mem::take(&mut inner.hot);
		keep.extend(std::mem::take(&mut inner.cold));
		keep.retain(|_, media| Arc::strong_count(media) > 1);
		inner.hot = keep;
	}
}

impl Inner {
	/// One admission, and the generation flip that bounds them.
	fn admit(&mut self, id: MediaId, media: LockedAtomic<Media>) {
		self.hot.insert(id, media);
		if self.cap == 0 {
			return;
		}
		self.since += 1;
		if self.since * 2 >= self.cap {
			self.rotate();
		}
	}

	/// The older generation goes — except the entries somebody is still
	/// holding, which come forward instead. **That exception is the
	/// no-fork rule** (see the module doc): dropping our strong reference
	/// while a request holds its own would let the next reader fault a
	/// second live copy off the row, and the two would write over each
	/// other.
	fn rotate(&mut self) {
		self.since = 0;
		let dropped = std::mem::replace(&mut self.cold, std::mem::take(&mut self.hot));
		for (id, media) in dropped {
			if Arc::strong_count(&media) > 1 {
				self.hot.insert(id, media);
			}
		}
	}
}
