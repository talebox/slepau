//! The vector sidecar's offset maps, and what the byte lease answered.
//!
//! The floats never live here — they sit in the flat f16 sidecars
//! (`smuni::vectors`), and this is the half the box keeps: a content hash
//! → the byte offset its row starts at, plus the mark of the evidence
//! that row was made from. Box-local, never a fact — but it rides the
//! spine's `local` row so a restart doesn't re-embed what it already
//! knows. Losing either half is a rebuild at inference cost, never a
//! loss, and [`VecIndex::wants`] is what makes that true.

use std::{collections::BTreeMap, sync::Arc};

use serde::{Deserialize, Serialize};

use super::{B3, DB};

/// The vector sidecar's offset map — the half the box keeps. The floats
/// themselves live beside it (`smuni::vectors::VectorFile`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct VecIndex {
	pub dim: u32,
	/// Content hash → byte offset in the flat file.
	///
	/// Behind an [`Arc`] because every question opens the sidecar
	/// (`crate::near::Vectors::open`) and used to take a copy of the whole
	/// map with it: at a full corpus that is hundreds of thousands of
	/// nodes and tens of megabytes churned on `/resolve`, `/members`,
	/// `/closest`, `/colours` and `/marks` alike, before a single cosine.
	/// A reader clones a refcount; the one writer goes through
	/// [`Arc::make_mut`], which copies only in the moment a door happens
	/// to be holding the old one.
	///
	/// It crosses the savefile as the bare map it always was — see
	/// [`arc_map`].
	#[serde(with = "arc_map")]
	pub offsets: Arc<BTreeMap<B3, u64>>,
	/// Content hash → the mark of the evidence the vector was made from
	/// ([`crate::near::stamp`]). A vector is only ever true of the recipe
	/// that made it, and the recipe reads a look, a told word and a
	/// leased head — all of which land *after* the first pass. Without
	/// this a caption that arrived on Tuesday would never reach the
	/// vector; with it the record re-embeds on the next pass, and the
	/// sidecar grows by its 512 bytes.
	///
	/// Empty for the household door's own sidecar, whose input lanli does
	/// not compose.
	pub stamps: BTreeMap<B3, u64>,
}

/// The offset map on the wire is the bare map, refcount or not — the
/// savefile's bytes must not move for an in-memory shape. serde can do
/// this itself with its `rc` feature, and the workspace does not carry
/// it; one field is not the reason to turn `Arc` serialization on for
/// every crate here.
mod arc_map {
	use std::{collections::BTreeMap, sync::Arc};

	use serde::{Deserialize, Deserializer, Serialize, Serializer};

	use super::B3;

	pub fn serialize<S: Serializer>(
		map: &Arc<BTreeMap<B3, u64>>,
		s: S,
	) -> Result<S::Ok, S::Error> {
		(**map).serialize(s)
	}

	pub fn deserialize<'de, D: Deserializer<'de>>(
		d: D,
	) -> Result<Arc<BTreeMap<B3, u64>>, D::Error> {
		BTreeMap::deserialize(d).map(Arc::new)
	}
}

impl VecIndex {
	/// Whether this content still needs embedding against a sidecar that
	/// reaches `reach` bytes.
	///
	/// The map and the floats are two files written separately, and the
	/// sidecar is the half nothing backs up: a savefile restored beside a
	/// sidecar that was never copied, or a row cut short by a crash
	/// mid-append, leaves an offset pointing past the end. The read side
	/// already answers that honestly — a short row is no vector, never a
	/// panic — but without this the offset alone read as "there is one",
	/// and the record was never embedded again: silently unfindable
	/// forever, where the sidecar's own promise is that "losing either
	/// half is a rebuild at inference cost, never a loss"
	/// (`smuni::vectors`).
	pub fn wants(&self, b3: &B3, reach: u64) -> bool {
		self
			.offsets
			.get(b3)
			.is_none_or(|o| o + smuni::vectors::row_bytes(self.dim) as u64 > reach)
	}
}

/// What kurji's size-capped byte lease answered for one content, at one
/// cap (`crate::pass::lease_pass`). Content can't change under its hash,
/// so an answer here is final until the cap is raised — and a raised cap
/// is a new question, which is why `max` rides the row.
///
/// It is deliberately **not** a judgment: no model saw it, it costs no
/// tokens, and a `status` line that counted it among the judgments would
/// be reporting reads as thinking. The look's own read caches its head
/// here too, so the two never lease the same bytes twice.
///
/// Raising [`crate::pass::LEASE_HEAD`] does **not** re-ask: an older row
/// simply carries a shorter head, and the recipe embeds a little less of
/// that document. Re-leasing a whole library to gain a few hundred
/// characters apiece is not a trade worth making.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Lease {
	/// The cap it was asked at.
	pub max: u64,
	/// The head of the bytes, capped at [`crate::pass::LEASE_HEAD`].
	#[serde(skip_serializing_if = "String::is_empty")]
	pub head: String,
	/// Why there is no head — a named skip, never a silent hole.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub why: String,
}

impl DB {
	// ── vectors (the offset half — floats live in the sidecar) ─────────

	pub fn vec_index(&self, model: &str) -> Option<&VecIndex> { self.vectors.get(model) }

	/// Every model this box holds offsets for — the flat files that are
	/// still addressed, and so the ones the pass's tidying must not unlink
	/// (`crate::pass::forget_stale_sidecars`).
	///
	/// **An index with no offsets in it names nothing.** The row stays —
	/// it remembers the model's dimension, which is what refuses a
	/// mismatched sidecar if that model ever comes back — but the floats
	/// it used to address left with the facts, and the file they sit in
	/// is nobody's.
	pub(crate) fn vector_models(&self) -> impl Iterator<Item = String> + '_ {
		self
			.vectors
			.iter()
			.filter(|(_, index)| !index.offsets.is_empty())
			.map(|(model, _)| model.clone())
	}

	/// Drops what left with the facts: the offset and the stamp of a
	/// vector for content the sweep no longer says anything about, and
	/// the lease that read its head.
	///
	/// **The hook is a facts swap** — [`DB::replace_facts`] and
	/// [`DB::absorb_sweep`]. Nothing pruned these before, so they only
	/// ever grew: at a full corpus that is tens of megabytes of savefile
	/// describing content nobody can ask about any more, re-read and
	/// re-written on every save. The floats themselves stay in the
	/// sidecar until it is compacted — an offset nothing points at is
	/// simply unread, which is the sidecar's own promise.
	pub(super) fn retain_live(&mut self) {
		let facts = &self.facts;
		self.leases.retain(|b3, _| facts.contains_key(b3));
		for index in self.vectors.values_mut() {
			if index.offsets.keys().any(|b3| !facts.contains_key(b3)) {
				Arc::make_mut(&mut index.offsets).retain(|b3, _| facts.contains_key(b3));
			}
			index.stamps.retain(|b3, _| facts.contains_key(b3));
		}
	}

	/// Lands a compaction: one model's offsets, wholesale, for a sidecar
	/// that has just been rewritten without the rows nothing pointed at
	/// (`crate::pass::compact_sidecar`).
	///
	/// The stamps follow the offsets down. A row the old file could not
	/// hand back does not reach the new one, and a stamp left behind for
	/// it would say "the vector on disk is still true of this evidence"
	/// about a vector that is no longer anywhere —
	/// [`VecIndex::wants`] would catch it on the offset alone, but a mark
	/// standing for nothing is a lie the next reader has to disprove.
	///
	/// **Called under the same write guard as the file's own rename**, so
	/// no reader can map the new file and address it with the old file's
	/// offsets: `crate::near::Vectors::open` takes the map and the
	/// offsets together, and the two must be one generation.
	pub(crate) fn set_offsets(&mut self, model: &str, offsets: BTreeMap<B3, u64>) {
		let Some(index) = self.vectors.get_mut(model) else {
			return;
		};
		index.stamps.retain(|b3, _| offsets.contains_key(b3));
		index.offsets = Arc::new(offsets);
	}

	// ── the byte lease's answers ───────────────────────────────────────

	/// What the lease said about this content **at this cap**. A row taken
	/// at a different cap is not an answer to this question.
	pub fn lease(&self, b3: &B3, max: u64) -> Option<&Lease> {
		self.leases.get(b3).filter(|l| l.max == max)
	}

	pub fn remember_lease(&mut self, b3: B3, lease: Lease) {
		self.leases.insert(b3, lease);
	}

	pub fn leases_len(&self) -> usize { self.leases.len() }

	pub fn vectors_len(&self) -> usize {
		self.vectors.values().map(|v| v.offsets.len()).sum()
	}

	/// Records one appended vector. The first vector fixes the model's
	/// dimension; a mismatch is refused — mixed dims in one flat file
	/// would corrupt every read after the seam.
	pub fn add_vector(
		&mut self,
		model: &str,
		dim: u32,
		b3: B3,
		offset: u64,
		stamp: Option<u64>,
	) -> Result<(), String> {
		let index = self.vectors.entry(model.to_string()).or_default();
		if index.dim == 0 {
			index.dim = dim;
		} else if index.dim != dim {
			return Err(format!(
				"'{model}' answered {dim} dims where the sidecar holds {}",
				index.dim
			));
		}
		Arc::make_mut(&mut index.offsets).insert(b3.clone(), offset);
		match stamp {
			Some(mark) => index.stamps.insert(b3, mark),
			None => index.stamps.remove(&b3),
		};
		Ok(())
	}

	/// Tier 3's queue: text contents with no vector the sidecar can answer
	/// ([`VecIndex::wants`]), in hash order (deterministic; the nudge
	/// reorders, the cap bounds).
	pub fn text_candidates(&self, model: &str, reach: u64) -> Vec<B3> {
		let have = self.vectors.get(model);
		self
			.facts
			.iter()
			.filter(|(b3, f)| f.kind == "text" && have.is_none_or(|v| v.wants(b3, reach)))
			.map(|(b3, _)| b3.clone())
			.collect()
	}

	/// The built-in embedder's queue: every record whose vector is missing,
	/// was made from evidence that has since changed, or sits past the end
	/// of the floats the sidecar actually holds ([`VecIndex::wants`]). Unlike
	/// [`Self::text_candidates`] this covers **every kind** — a photo's
	/// name, its folder and its caption are text, and a picture nobody can
	/// ask "like this" about is the whole complaint `docs/kurji.md`'s item
	/// 10 opens with.
	///
	/// **A test oracle**, like the whole-corpus [`DB::recipes`] it filters:
	/// `stale_recipes` composes and drops each text in one walk and *is*
	/// the queue, so the pass no longer builds a map to filter (P12). The
	/// pair is kept so the staged walk stays proved against the plain one.
	#[cfg(test)]
	pub fn unvectored<'a>(
		&'a self,
		model: &str,
		recipes: &'a BTreeMap<B3, String>,
		reach: u64,
	) -> Vec<(&'a B3, &'a str, u64)> {
		let have = self.vectors.get(model);
		recipes
			.iter()
			.filter(|(b3, _)| self.facts.contains_key(*b3))
			.map(|(b3, text)| (b3, text.as_str(), crate::near::stamp(text)))
			.filter(|(b3, _, mark)| {
				have.is_none_or(|v| v.stamps.get(*b3) != Some(mark) || v.wants(b3, reach))
			})
			.collect()
	}
}
