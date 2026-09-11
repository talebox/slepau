//! `facts` — the deterministic tier's answer, one row per unique content.
//!
//! The table every other module here joins against: a hash-keyed row that
//! transfers across machines, and the walked directory it was found in.
//! Nothing files by name and nothing files by mtime — [`DB::keys_of`] is
//! where that refusal is spelled out.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use smuni::rules::{DateSource, year_month};

use super::{B3, DB};

/// One unique content, judged by tiers 0–1.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Facts {
	/// image, video, audio, document, text, archive, code, other.
	pub kind: String,
	/// Seconds since epoch; `source` says how much to trust it.
	pub date: u64,
	pub source: DateSource,
	#[serde(skip_serializing_if = "BTreeSet::is_empty")]
	pub labels: BTreeSet<String>,
	/// The display name — one of the hash's many names, picked
	/// deterministically (smallest path wins).
	pub name: String,
	/// The tree entry behind `name`, when the content sits in a tree.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub entry: String,
	/// The media record — the route to the bytes (`/file/<id>`).
	pub media: String,
	pub size: u64,
	/// Width × height when media probed a picture — the look's "likely to
	/// matter" order: a 3890×5847 JPEG before a 48×48 icon.
	#[serde(skip_serializing_if = "is_zero")]
	pub pixels: u64,
	/// Nanoseconds since epoch, as the source machine reported it.
	pub mtime: u64,
	/// Who may see this content in a facet answer — kurji's owners,
	/// denormalized. The scoping invariant's join key.
	#[serde(skip_serializing_if = "BTreeSet::is_empty")]
	pub owners: BTreeSet<String>,
	/// Provenance: the rule names that fired.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub rules: Vec<String>,
	/// kurji's record creation, seconds — the look's "newest first".
	#[serde(skip_serializing_if = "is_zero")]
	pub created: u64,
	/// kurji's `kept` tier (the attic's bulk) — the look takes curated
	/// content first.
	#[serde(skip_serializing_if = "is_false")]
	pub kept: bool,
	/// How it arrived — `drop` (a person, by hand) or `ingest` — and the
	/// drop it came with (kurji's `X-Batch`): what "came in together"
	/// means. Empty on records from before the stamp; the clock stands in.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub arrived: String,
	#[serde(skip_serializing_if = "String::is_empty")]
	pub drop: String,
	/// The folder inside the drop, when a whole folder was dropped (kurji's
	/// `X-Path`, sanitized): a drop is a directory without a path, and this
	/// is the path it has after all.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub drop_path: String,
	/// The ingest run this arrived with (kurji's `X-Batch`, dacru's stamp,
	/// `ingest_<ts>_<rand>`) when `arrived == "ingest"` — the arrivals
	/// shelf's own unit (`crate::arrivals`, seam 7), distinct from the
	/// directory, which stays the judgment unit (`crate::groups`). Empty on
	/// records from before the stamp; the clock chain stands in for those.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub ingest: String,
	/// What the file says about itself: an audio track's tags, as one
	/// line ("Title — Artist · Album"). A fact from media, not a look.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub tagged: String,
	/// The listen (`crate::hear`): the words in the first minute, from
	/// the judgment cache like the look. Empty until a transcriber heard it.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub heard: String,
	// ── the look (`crate::look`) — filled from the judgment cache on every
	// derive, so a re-sweep rebuilds them; empty until the model has seen it
	#[serde(skip_serializing_if = "String::is_empty")]
	pub caption: String,
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub tags: Vec<String>,
	/// Readable text in the picture.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub seen_text: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub people: Option<u32>,
	/// `YYYY` or `YYYYs`, from visual cues alone — a guess, named as one.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub when_guess: String,
	/// photo, screenshot, document, scan, art, other — what the model saw.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub look_kind: String,
	/// The probe's 64-bit dHash (kurji's `FactsRow::phash`, ask #5) — the
	/// Hamming rung's whole input (`smuni::clusters`, seam 8). `None` for
	/// anything with no raster to hash, or probed before the field existed;
	/// never retried forever, same story as kurji's own `phash_read`.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub phash: Option<u64>,
}

fn is_zero(v: &u64) -> bool { *v == 0 }
fn is_false(v: &bool) -> bool { !v }

impl Facts {
	/// Fills the look fields from one look, clearing them from `None`.
	pub fn set_look(&mut self, look: Option<&crate::look::Look>) {
		let look = look.cloned().unwrap_or_default();
		self.caption = look.caption;
		self.tags = look.tags;
		self.seen_text = look.text.unwrap_or_default();
		self.people = look.people;
		self.when_guess = look.when.unwrap_or_default();
		self.look_kind = look.kind.unwrap_or_default();
	}
}

/// One child of a walked directory — tier 2's raw material: a name, a
/// size, a date. Never a byte of content.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DirEntry {
	pub name: String,
	pub size: u64,
	pub mtime_secs: u64,
	pub dir: bool,
}

/// One walked directory — derived by every sweep, never persisted.
#[derive(Clone, Debug, Default)]
pub struct DirInfo {
	/// The listing sample: first [`crate::tier2::LISTING_CAP`] children,
	/// name-sorted — what the prompt sees.
	pub entries: Vec<DirEntry>,
	pub subdirs: u64,
	pub total_files: u64,
	/// Every direct hashed child — a judged label applies to all of them,
	/// not just the sampled ones.
	pub files: BTreeSet<B3>,
}

/// Tiers 0–1 placed this content confidently: a date better than mtime,
/// or any label. What's left is what tier 2 exists for.
pub fn confident(f: &Facts) -> bool {
	f.source != DateSource::Mtime || !f.labels.is_empty()
}

impl DB {
	pub fn facts_len(&self) -> usize { self.facts.len() }

	pub fn get(&self, b3: &B3) -> Option<&Facts> { self.facts.get(b3) }

	/// Every judged content — the cluster ladder's projection.
	pub fn facts_iter(&self) -> impl Iterator<Item = (&B3, &Facts)> { self.facts.iter() }

	/// One sweep's whole answer, diffed in: rows that changed are written,
	/// rows the sweep no longer says are dropped, and the count of both is
	/// returned. Wholesale on purpose — regenerability by construction:
	/// the table always equals the last sweep's derivation, so a wiped
	/// spine and a re-sweep can't disagree.
	///
	/// **The spineless writer.** A running box lands through
	/// [`DB::land_sweep`], which commits each row's `FactSet` fact with it;
	/// this wholesale swap is the unit tests' and the savefile era's, and
	/// it never mints a fact.
	pub fn replace_facts(&mut self, new: BTreeMap<B3, Facts>) -> u64 {
		let changed = self.facts_diff(&new);
		if changed > 0 {
			self.facts = new;
			self.retain_live();
			self.rebuild_index();
			self.regroup();
		}
		changed
	}

	/// How many rows a derivation would write: the ones it says something
	/// new about, plus the ones it no longer says at all. The count both
	/// [`Self::replace_facts`] and [`DB::absorb_sweep`] answer with, in
	/// one place so the two can never disagree about what "changed" is.
	pub(super) fn facts_diff(&self, new: &BTreeMap<B3, Facts>) -> u64 {
		let mut changed = 0;
		for (b3, facts) in new {
			if self.facts.get(b3) != Some(facts) {
				changed += 1;
			}
		}
		changed += self
			.facts
			.keys()
			.filter(|b3| !new.contains_key(*b3))
			.count() as u64;
		changed
	}

	/// The facet keys one row files under. Only a person's word, EXIF, or
	/// a name dates a thing (docs/lanli.md, refusals) — an mtime files
	/// nothing under by-date.
	pub(super) fn keys_of(facts: &Facts) -> Vec<String> {
		let mut keys = vec![format!("kind/{}", facts.kind)];
		if facts.source != DateSource::Mtime {
			let (year, month) = year_month(facts.date);
			keys.push(format!("date/{year}/{month:02}"));
		}
		keys
	}
}
