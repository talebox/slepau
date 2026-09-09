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
//!   tier 2 rows under blake3(prompt-version ‖ canonical listing), tier
//!   3's skip rows under blake3(embed-version ‖ cap ‖ content hash). Same
//!   input, same judgment, zero tokens, on any machine. Refusals are rows
//!   too — named, so a malformed reply is never re-asked every sweep and
//!   never a made-up label.
//! - **`vectors`** — the offset maps only. The floats live in the flat
//!   f16 sidecars (`smuni::vectors`), never in the savefile.
//! - **`told`** — what people said about content, in their words
//!   (`crate::told`). The one dataset here that is NOT regenerable; it
//!   rides the savefile whole.
//! - **the facet index, dirs, labels and clusters** — derived, never
//!   persisted: dropping the savefile and re-sweeping (plus one semantic
//!   pass over the cache) rebuilds identical facets from views alone.
//!
//! Node-prefixed resource ids (the plan's second key, for content-less
//! things like chunks) wait for their first customer; the hash column is
//! the whole of v1.

use std::collections::{BTreeMap, BTreeSet};

use common::proquint::Proquint;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use smuni::{
	judgment::{self, Judgment},
	rules::{DateSource, year_month},
};

use crate::{
	groups::{self, Group},
	hear::{self, Listened},
	judge::{Judged, Placard, Shelf, Verdict},
	look::{self, Look, Looked},
	tier2,
	told::Told,
};

/// A full blake3, lowercase hex.
pub type B3 = String;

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

/// The card fields every judged reply carries, whichever tier wrote it:
/// the verdict an old directory judgment named, how sure the model was,
/// and the one sentence a person reads. The row itself is
/// [`smuni::judgment::Judgment`] — the cache's discipline is smuni's, the
/// contract's vocabulary is lanli's.
pub trait Card {
	/// The verdict, when this row is a judgment at all (a look or a
	/// refusal has no verdict). A row from before verdicts existed carries
	/// a label and nothing else: a filing.
	fn verdict(&self) -> Option<Verdict>;
	/// How sure the model said it was, 0 to 1.
	fn confidence(&self) -> Option<f64>;
	/// The one sentence a person reads, when the model gave one.
	fn reason(&self) -> Option<&str>;
}

impl Card for Judgment {
	fn verdict(&self) -> Option<Verdict> {
		if self.refused().is_some() {
			return None;
		}
		match self.output.get("verdict").and_then(Value::as_str) {
			Some(v) => Verdict::parse(v),
			None if self.output.get("label").is_some() => Some(Verdict::File),
			None => None,
		}
	}

	fn confidence(&self) -> Option<f64> {
		self.output.get("confidence").and_then(Value::as_f64)
	}

	fn reason(&self) -> Option<&str> {
		self
			.output
			.get("reason")
			.and_then(Value::as_str)
			.filter(|r| !r.is_empty())
	}
}

/// The places the librarian describes as out of the way (`shelf: system`,
/// current or standing) — every walked dir whose judgment says so. A
/// system place covers its whole subtree: the unit a person recognizes is
/// the place, not the file, so nothing beneath is separately judged or
/// labeled.
#[derive(Default, Debug, Clone)]
pub struct LeftPlaces {
	dirs: BTreeSet<String>,
}

impl LeftPlaces {
	pub fn insert(&mut self, path: &str) { self.dirs.insert(path.to_string()); }

	/// The topmost left place `path` sits in — itself included — if any.
	pub fn place_of(&self, path: &str) -> Option<&str> {
		let ends = path
			.char_indices()
			.filter(|(_, c)| *c == '/')
			.map(|(i, _)| i)
			.chain(std::iter::once(path.len()));
		for end in ends {
			if let Some(p) = self.dirs.get(&path[..end]) {
				return Some(p.as_str());
			}
		}
		None
	}

	pub fn covers(&self, path: &str) -> bool { self.place_of(path).is_some() }

	/// Strictly inside a left place — not the place itself, which keeps
	/// its own judgment (and is re-asked when the prompt moves on).
	pub fn beneath(&self, path: &str) -> bool {
		self.place_of(path).is_some_and(|p| p != path)
	}

	/// The units: left places with no left ancestor.
	pub fn tops(&self) -> impl Iterator<Item = &str> {
		self
			.dirs
			.iter()
			.map(String::as_str)
			.filter(|p| self.place_of(p) == Some(p))
	}

	pub fn is_empty(&self) -> bool { self.dirs.is_empty() }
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

/// The vector sidecar's offset map — the half that rides the savefile.
/// The floats themselves live beside it (`smuni::vectors::VectorFile`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct VecIndex {
	pub dim: u32,
	/// Content hash → byte offset in the flat file.
	pub offsets: BTreeMap<B3, u64>,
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
	/// Judgments currently borrowed from an older prompt version — the
	/// answers that keep standing until the fresh ones land.
	pub standing: u64,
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

#[derive(Default, Debug)]
pub struct DB {
	/// The big model's mood — see [`Patience`]. Derived, never persisted.
	pub patience: Patience,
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
	/// What the standing clusters were derived from besides the facts —
	/// the ladder's model, its threshold and how far that sidecar's floats
	/// reached (`crate::pass`'s recluster). Runtime-only like [`Patience`]:
	/// a restart forgets it, so the first sweep after a load always
	/// re-derives the folds — clusters never ride the savefile.
	pub(crate) clusters_from: Option<(String, f32, u64)>,
	/// Vector offset maps, per model — these do ride the savefile.
	vectors: BTreeMap<String, VecIndex>,
	/// What the byte lease answered, by content hash. Rides the savefile:
	/// re-derivable, but only by asking kurji for every text file again.
	leases: BTreeMap<B3, Lease>,
	/// What people said (`crate::told`), by id. Rides the savefile — the
	/// one table here nothing could ever re-derive.
	told: BTreeMap<String, Told>,
	/// What each group was judged on, last time (`crate::judge::Judged`),
	/// by group id — the re-judgment rule's memory. Rides the savefile.
	judged: BTreeMap<String, Judged>,
	/// A person's word on a group (`GroupAnswer`), by group id — no door
	/// writes here since the inbox retired (seam 4); it rides the savefile
	/// as memory `judge::answer_mark`/`canonical_input` still read into
	/// the next judgment's prompt, and it is where a correction (seam 3,
	/// not yet built) would land its own words.
	answers: BTreeMap<String, GroupAnswer>,
	/// What a person said about *themselves* — how they like things filed,
	/// named, dated (`crate::profile`). Told data like `told`, and like it,
	/// non-regenerable: rides the savefile whole, deletable only by its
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
	pub fn facts_len(&self) -> usize { self.facts.len() }

	pub fn get(&self, b3: &str) -> Option<&Facts> { self.facts.get(b3) }

	/// Every judged content — the cluster ladder's projection.
	pub fn facts_iter(&self) -> impl Iterator<Item = (&B3, &Facts)> { self.facts.iter() }

	// ── the judgment cache ──────────────────────────────────────

	pub fn judgments_len(&self) -> usize { self.judgments.len() }

	pub fn judgment(&self, key: &str) -> Option<&Judgment> { self.judgments.get(key) }

	/// The cache under the current key — else the answer still standing
	/// under an older version's (`older`, newest first), flagged `true`.
	/// A refusal never stands: it was no answer
	/// ([`smuni::judgment::standing`] holds the rule; this dataset is the
	/// store it reads).
	pub fn judgment_standing(
		&self,
		key: &str,
		older: &[String],
	) -> Option<(&Judgment, bool)> {
		judgment::standing(key, older, |k| self.judgments.get(k))
	}

	/// Tier 2's answer for one walked dir, current or standing.
	pub fn tier2_judgment(&self, path: &str, dir: &DirInfo) -> Option<(&Judgment, bool)> {
		let listing = tier2::canonical_listing(path, dir);
		self.judgment_standing(
			&tier2::input_hash(&listing),
			&tier2::standing_hashes(&listing),
		)
	}

	/// Caches one judgment (or refusal) under its input hash.
	pub fn remember(&mut self, key: B3, judgment: Judgment) {
		self.judgments.insert(key, judgment);
	}

	/// How many answers are borrowed from an older prompt version right
	/// now — the groups standing on the old directory prompt, the look's
	/// pictures.
	pub fn standing_count(&self) -> u64 {
		let groups = self
			.groups
			.values()
			.filter(|g| self.group_judgment(g).is_some_and(|(_, s)| s))
			.count();
		let looks = self
			.facts
			.iter()
			.filter(|(b3, f)| look::looks_at(&f.kind) && self.look_standing(b3))
			.count();
		(groups + looks) as u64
	}

	// ── churn (`crate::pass`'s watch discipline, "churn queues last") ────

	/// Marks today's churn for every current group: a cheap fingerprint of
	/// each group's own member set, compared to the last one seen. The
	/// same set again costs nothing; a changed one bumps the day's count.
	/// Meant to be called once per pass, before any candidate queue is
	/// built (`crate::pass::pass_once`) — idempotent, so more than one
	/// pass calling it in the same sweep never double-counts. Cost: one
	/// blake3 over each group's member hashes, once a pass — the same
	/// shape [`crate::judge::names_mark`] already pays per judged group,
	/// paid here for every group instead.
	pub fn mark_churn(&mut self, now: u64) {
		let day = now / 86_400;
		let ids: Vec<String> = self.groups.keys().cloned().collect();
		for id in &ids {
			let key = {
				let g = &self.groups[id];
				let mut h = blake3::Hasher::new();
				for b3 in &g.members {
					h.update(b3.as_bytes()).update(b"\x00");
				}
				let hex = h.finalize();
				u64::from_le_bytes(hex.as_bytes()[..8].try_into().expect("8 of 32"))
			};
			let mark = self.churn.entry(id.clone()).or_default();
			if mark.day != day {
				*mark = Churn { day, count: 1, key };
			} else if mark.key != key {
				mark.count += 1;
				mark.key = key;
			}
		}
		self.churn.retain(|id, _| self.groups.contains_key(id));
	}

	/// Today's churn count for a group: 0 or 1 is "not churn" (never seen,
	/// or seen once today); 2 or more means its member set has visibly
	/// changed since midnight. A group `mark_churn` has never seen reads
	/// as 0 — never observed changing is never demoted.
	pub fn churn_of(&self, group: &str) -> u64 {
		self.churn.get(group).map_or(0, |c| c.count)
	}

	// ── left places ───────────────────────────────────────────────────

	/// Every group whose judgment — current or standing — describes it as
	/// `shelf: system` (or, from a directory that stands on the old tier-2
	/// prompt, the old `leave` verdict): out of the default lenses, and its
	/// subtree not separately judged or labeled. No root guard: nothing
	/// files by itself now, so nothing needs a person's yes to cover a
	/// place (`crate::judge::describe_group`, seam 2).
	pub fn left_places(&self) -> LeftPlaces {
		let mut left = LeftPlaces::default();
		for (id, g) in &self.groups {
			let Some((j, _)) = self.group_judgment(g) else {
				continue;
			};
			if j.shelf() == Some(Shelf::System) || j.verdict() == Some(Verdict::Leave) {
				left.insert(id);
			}
		}
		left
	}

	// ── the walked directories ──────────────────────────────

	/// The sweep's other product: what the tree looked like, per dir.
	pub fn set_dirs(&mut self, dirs: BTreeMap<String, DirInfo>) {
		self.dirs = dirs;
		self.regroup();
	}

	/// Re-derives the groups from the facts and the dirs as they stand.
	pub fn regroup(&mut self) { self.groups = groups::groups(self); }

	/// The groups, by id — the unit of judgment.
	pub fn groups(&self) -> &BTreeMap<String, Group> { &self.groups }

	/// Every walked directory, by path — how `crate::groups` derives the
	/// grouping.
	pub(crate) fn dirs(&self) -> &BTreeMap<String, DirInfo> { &self.dirs }

	// ── told (the table; `crate::told` holds the doors' logic) ─────────

	pub(crate) fn told(&self) -> &BTreeMap<String, Told> { &self.told }

	pub(crate) fn told_mut(&mut self) -> &mut BTreeMap<String, Told> { &mut self.told }

	// ── the person profile (`crate::profile`) — told data, non-regenerable ──

	pub(crate) fn profile(&self) -> &BTreeMap<String, crate::profile::ProfileNote> {
		&self.profile
	}

	pub(crate) fn profile_mut(
		&mut self,
	) -> &mut BTreeMap<String, crate::profile::ProfileNote> {
		&mut self.profile
	}

	// ── groups: what was judged, what was answered ─────────────────────

	pub(crate) fn judged(&self) -> &BTreeMap<String, Judged> { &self.judged }

	pub(crate) fn judged_mut(&mut self) -> &mut BTreeMap<String, Judged> {
		&mut self.judged
	}

	pub(crate) fn answers(&self) -> &BTreeMap<String, GroupAnswer> { &self.answers }

	pub(crate) fn answers_mut(&mut self) -> &mut BTreeMap<String, GroupAnswer> {
		&mut self.answers
	}

	/// The judgment a group stands on: the one it was last judged under
	/// (`judged`), else — for an ingested directory — the old directory
	/// prompt's answer, still standing. `true` when borrowed from an
	/// older prompt.
	pub fn group_judgment(&self, g: &crate::groups::Group) -> Option<(&Judgment, bool)> {
		if let Some(then) = self.judged.get(&g.id)
			&& let Some(j) = self.judgments.get(&then.key)
			&& j.refused().is_none()
		{
			return Some((j, false));
		}
		if let crate::groups::Provenance::Dir { path } = &g.kind
			&& let Some(dir) = self.dirs.get(path)
		{
			return self.tier2_judgment(path, dir).map(|(j, _)| (j, true));
		}
		None
	}

	/// Tier 2's rendered labels, label → member → score (`crate::search`
	/// reads them).
	pub(crate) fn labels(&self) -> &BTreeMap<String, BTreeMap<B3, f32>> { &self.labels }

	/// The judgment cache's rendered event names, event → member → score —
	/// the vocabulary door's other half (`crate::resolve::vocabulary`).
	pub(crate) fn events(&self) -> &BTreeMap<String, BTreeMap<B3, f32>> { &self.events }

	/// The floor's own labels, label → members — every rule that fired
	/// (`smuni::rules`), gathered off the facts. Deterministic, so every
	/// member of one scores 1.0.
	pub(crate) fn rule_labels(&self) -> &BTreeMap<String, BTreeSet<B3>> {
		&self.rule_labels
	}

	/// Everything the box believes wears `label`, with a score each: the
	/// rules that fired (1.0 — a rule is the most certain thing here) and
	/// the pass's rendered topics, at whatever confidence they were
	/// rendered with. The best score wins where both say it.
	///
	/// Household-wide and unscoped, and **unfloored** — the caller's `min`
	/// is what decides ([`crate::resolve`]); told words join it there.
	pub(crate) fn label_scores(&self, name: &str) -> BTreeMap<B3, f32> {
		let mut out: BTreeMap<B3, f32> = self
			.rule_labels
			.get(name)
			.into_iter()
			.flatten()
			.map(|b3| (b3.clone(), 1.0))
			.collect();
		for (b3, score) in self.labels.get(name).into_iter().flatten() {
			let slot = out.entry(b3.clone()).or_insert(*score);
			*slot = slot.max(*score);
		}
		out
	}

	/// Everything the box believes belongs to the event `name`, scored —
	/// [`Self::label_scores`]'s twin, with no rule tier behind it: no
	/// deterministic rule ever names an occasion.
	pub(crate) fn event_scores(&self, name: &str) -> BTreeMap<B3, f32> {
		self.events.get(name).cloned().unwrap_or_default()
	}

	// ── the look ───────────────────────────────────────────────────

	/// The cached look for one content, when the model has seen it — under
	/// the current prompt, else the one still standing from an older one,
	/// else — pictures only — borrowed from its near-dup cluster's own
	/// representative: twelve near-identical shots cost one look, never
	/// twelve (`smuni::clusters`, seam 8). Borrowing never touches the
	/// cache itself, so a fresh look on any single member, or the
	/// representative changing hands on a re-cluster, starts clean.
	pub fn look_of(&self, kind: &str, b3: &str) -> Option<Look> {
		if kind == "audio" {
			// The sound read has one version and no standing older one
			return self.judgment(&look::key_of(kind, b3))?.look();
		}
		if let Some((j, _)) =
			self.judgment_standing(&look::input_hash(b3), &look::standing_hashes(b3))
			&& let Some(look) = j.look()
		{
			return Some(look);
		}
		if kind != "image" {
			return None;
		}
		let (_, members) = self.dup_of(b3)?;
		let rep = members.iter().next()?;
		if rep == b3 {
			return None;
		}
		self
			.judgment_standing(&look::input_hash(rep), &look::standing_hashes(rep))?
			.0
			.look()
	}

	/// Is this picture's caption borrowed from an older look?
	fn look_standing(&self, b3: &str) -> bool {
		self
			.judgment_standing(&look::input_hash(b3), &look::standing_hashes(b3))
			.is_some_and(|(j, standing)| standing && j.look().is_some())
	}

	/// The near-dup cluster `b3` sits in, when it does — its name and
	/// every member, whole (`smuni::clusters`, seam 8). `None` outside any
	/// cluster: no phash, nothing close enough, or no company at all.
	fn dup_of(&self, b3: &str) -> Option<(&str, &BTreeSet<B3>)> {
		self
			.clusters
			.iter()
			.find(|(_, members)| members.contains(b3))
			.map(|(name, members)| (name.as_str(), members))
	}

	/// Does a fresh look never pay for `b3`? True for a near-dup cluster's
	/// non-representative member once the representative already answers —
	/// [`Self::look_of`] already stands in for it forever, so a candidate
	/// queue asking for one anyway would spend the budget this rung exists
	/// to save.
	fn borrows_a_look(&self, b3: &str) -> bool {
		let Some((_, members)) = self.dup_of(b3) else {
			return false;
		};
		let Some(rep) = members.iter().next() else {
			return false;
		};
		rep != b3
			&& self
				.judgment_standing(&look::input_hash(rep), &look::standing_hashes(rep))
				.is_some_and(|(j, _)| j.look().is_some())
	}

	/// The words a transcriber heard in this content, from the cache.
	pub fn heard_of(&self, b3: &str) -> Option<String> {
		self
			.judgments
			.get(&hear::input_hash(b3))
			.and_then(|j| j.heard())
			.map(|h| h.text)
	}

	/// Fills a derivation's look and listen fields from the cache —
	/// called on every sweep before the diff, so a re-sweep rebuilds
	/// captions from the cache and an unchanged corpus stays unchanged.
	pub fn fill_looks(&self, facts: &mut BTreeMap<B3, Facts>) {
		for (b3, f) in facts.iter_mut() {
			if look::refills(&f.kind) {
				f.set_look(self.look_of(&f.kind, b3).as_ref());
			}
			if hear::hears(&f.kind) {
				f.heard = self.heard_of(b3).unwrap_or_default();
			}
		}
	}

	/// Re-fills every image's look fields from the cache — the pass calls
	/// it after new looks land, so captions show without waiting for the
	/// next sweep. Answers whether any row changed.
	pub fn adopt_looks(&mut self) -> bool {
		let mut changed = false;
		let looks: Vec<(B3, Option<Look>)> = self
			.facts
			.iter()
			.filter(|(_, f)| look::refills(&f.kind))
			.map(|(b3, f)| (b3.clone(), self.look_of(&f.kind, b3)))
			.collect();
		for (b3, look) in looks {
			let Some(f) = self.facts.get_mut(&b3) else {
				continue;
			};
			let mut next = f.clone();
			next.set_look(look.as_ref());
			if next != *f {
				*f = next;
				changed = true;
			}
		}
		let heards: Vec<(B3, String)> = self
			.facts
			.iter()
			.filter(|(_, f)| hear::hears(&f.kind))
			.map(|(b3, _)| (b3.clone(), self.heard_of(b3).unwrap_or_default()))
			.collect();
		for (b3, heard) in heards {
			if let Some(f) = self.facts.get_mut(&b3) {
				if f.heard != heard {
					f.heard = heard;
					changed = true;
				}
			}
		}
		changed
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
		out.into_iter().map(|(b3, _)| b3.clone()).collect()
	}

	/// The look's queue: images the current prompt hasn't seen — the ones
	/// standing on an older look first (the caption a person sees stays
	/// while the fresh one comes), then curated before kept, newest
	/// `created` first, hash as the tie. A near-dup cluster's
	/// non-representative members drop out the moment the representative
	/// has a look — [`Self::look_of`] already answers for them, so nothing
	/// here is ever a look worth asking for (seam 8's budget saving).
	/// Cloned on purpose: the caller looks over the network and must not
	/// sit on the lock.
	pub fn look_candidates(&self) -> Vec<B3> {
		let told: BTreeSet<&B3> = self.told.values().flat_map(|t| t.b3s.iter()).collect();
		let mut out: Vec<(&B3, &Facts, bool)> = self
			.facts
			.iter()
			.filter(|(b3, f)| {
				(look::looks_at(&f.kind) || look::reads_sound(&f.kind, &f.heard))
					&& !f.owners.is_empty()
					&& self
						.judgments
						.get(&look::key_of(&f.kind, b3))
						.and_then(|j| j.look())
						.is_none()
					&& !self.borrows_a_look(b3)
			})
			.map(|(b3, f)| (b3, f, self.look_standing(b3)))
			.collect();
		// Standing first (a caption someone saw, refreshed), then what a
		// person spoke about, the gallery before the attic, the biggest
		// pictures before the icons, newest first — an order for *when*;
		// nothing is left out
		out.sort_by(|a, b| {
			b.2
				.cmp(&a.2)
				.then(told.contains(b.0).cmp(&told.contains(a.0)))
				.then(a.1.kept.cmp(&b.1.kept))
				.then(b.1.pixels.cmp(&a.1.pixels))
				.then(b.1.created.cmp(&a.1.created))
				.then(a.0.cmp(b.0))
		});
		out.into_iter().map(|(b3, ..)| b3.clone()).collect()
	}

	// ── tier 2/3 output → facets ────────────────────────────────

	/// Replaces the rendered topic labels wholesale (the pass re-derives
	/// them from the judgment cache — regenerable by construction).
	/// Answers whether facets moved. Scores ride in with the members:
	/// everything the pass rendered is kept, and the floor is a reader's
	/// question, not a writer's.
	pub fn set_labels(&mut self, labels: BTreeMap<String, BTreeMap<B3, f32>>) -> bool {
		if labels == self.labels {
			return false;
		}
		self.labels = labels;
		self.rebuild_index();
		true
	}

	/// Replaces the rendered event names wholesale — same lifecycle as
	/// [`Self::set_labels`], one placard field over.
	pub fn set_events(&mut self, events: BTreeMap<String, BTreeMap<B3, f32>>) -> bool {
		if events == self.events {
			return false;
		}
		self.events = events;
		self.rebuild_index();
		true
	}

	/// Replaces the near-dup clusters wholesale, naming each group
	/// `<stem>_<quint>` off its hash-smallest member — deterministic, so
	/// the same corpus names the same clusters on any machine.
	pub fn set_clusters(&mut self, groups: Vec<BTreeSet<B3>>) -> bool {
		let mut named = BTreeMap::new();
		for group in groups {
			let Some(first) = group.first() else { continue };
			let stem = self
				.facts
				.get(first)
				.map(|f| smuni::clusters::norm_stem(&f.name).replace('/', "-"))
				.filter(|s| !s.is_empty())
				.unwrap_or_else(|| "dup".into());
			named.insert(format!("{stem}_{}", quint_of(first)), group);
		}
		if named == self.clusters {
			return false;
		}
		self.clusters = named;
		self.rebuild_index();
		true
	}

	// ── vectors (the offset half — floats live in the sidecar) ─────────

	pub fn vec_index(&self, model: &str) -> Option<&VecIndex> { self.vectors.get(model) }

	// ── the byte lease's answers ───────────────────────────────────────

	/// What the lease said about this content **at this cap**. A row taken
	/// at a different cap is not an answer to this question.
	pub fn lease(&self, b3: &str, max: u64) -> Option<&Lease> {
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
		index.offsets.insert(b3.clone(), offset);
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

	/// One sweep's whole answer, diffed in: rows that changed are written,
	/// rows the sweep no longer says are dropped, and the count of both is
	/// returned. Wholesale on purpose — regenerability by construction:
	/// the table always equals the last sweep's derivation, so a deleted
	/// savefile and a re-sweep can't disagree.
	pub fn replace_facts(&mut self, new: BTreeMap<B3, Facts>) -> u64 {
		let mut changed = 0;
		for (b3, facts) in &new {
			if self.facts.get(b3) != Some(facts) {
				changed += 1;
			}
		}
		changed += self
			.facts
			.keys()
			.filter(|b3| !new.contains_key(*b3))
			.count() as u64;
		if changed > 0 {
			self.facts = new;
			self.rebuild_index();
			self.regroup();
		}
		changed
	}

	/// The facet keys one row files under. Only a person's word, EXIF, or
	/// a name dates a thing (docs/lanli.md, refusals) — an mtime files
	/// nothing under by-date.
	fn keys_of(facts: &Facts) -> Vec<String> {
		let mut keys = vec![format!("kind/{}", facts.kind)];
		if facts.source != DateSource::Mtime {
			let (year, month) = year_month(facts.date);
			keys.push(format!("date/{year}/{month:02}"));
		}
		keys
	}

	/// Regenerates the index from `facts`, `labels`, `events` and
	/// `clusters` — called after a load and after every accepted
	/// derivation. Idempotent, and cheap at facts' scale.
	///
	/// The floor's own labels come with it: every rule that fired
	/// (`camera`, `screenshot`, `whatsapp`, `download`) files a
	/// `label/<rule>` key here, off `facts` alone. They cost no model and
	/// wait for no pass, which is the point — on a box with nothing
	/// configured they are the whole of what the box means, and until this
	/// they reached no facet, no vocabulary and no filter.
	///
	/// A near-dup cluster (`smuni::clusters`, seam 8) folds to one row on
	/// the timeline: every member but the hash-smallest — the same one
	/// [`Self::set_clusters`] names the cluster off — sits out of `date/…`
	/// so a burst of twelve reads as one row there. Folding is a render,
	/// never a hiding: every member still answers its own `kind/…`, its
	/// own `dups/<cluster>/` listing, and `/about?b3=` regardless.
	///
	/// And a member only ever folds into a row that actually stands **in
	/// its own place**: the representative has to sit in the very same
	/// `date/<year>/<month>` cell, and its owners have to cover the
	/// member's. Otherwise the fold is a hiding after all — two
	/// `IMG_1234.jpg` years apart would empty one month to fill another,
	/// an undated representative would take its whole cluster off the
	/// timeline, and a housemate's photo would stand in for one they
	/// can't see.
	pub fn rebuild_index(&mut self) {
		self.index.clear();
		self.rule_labels.clear();
		// The floor's own labels, gathered off the facts: a rule fired, so
		// there is nothing to be unsure about and nothing to gate
		for (b3, facts) in &self.facts {
			for label in &facts.labels {
				self
					.rule_labels
					.entry(label.clone())
					.or_default()
					.insert(b3.clone());
			}
		}
		// b3 → the cluster representative it folds under, if any
		let folded: BTreeMap<&B3, &B3> = self
			.clusters
			.values()
			.filter(|members| members.len() > 1)
			.flat_map(|members| {
				let rep = members.first().expect("len > 1");
				members.iter().skip(1).map(move |b3| (b3, rep))
			})
			.collect();
		for (b3, facts) in &self.facts {
			for key in Self::keys_of(facts) {
				if key.starts_with("date/")
					&& folded.get(b3).is_some_and(|rep| {
						self.facts.get(*rep).is_some_and(|r| {
							Self::keys_of(r).contains(&key) && facts.owners.is_subset(&r.owners)
						})
					}) {
					continue;
				}
				self.index.entry(key).or_default().insert(b3.clone());
			}
		}
		// The index is the *default* question's answer: a scored facet
		// files here at or above `tier2::LABEL_FLOOR`, which is the gate
		// the facets have always shown. What falls below still lives in
		// `labels`/`events` whole, and a filter that asks lower finds it
		// (`crate::resolve`) — kept, not shown.
		for (prefix, map) in [("label", &self.labels), ("event", &self.events)] {
			for (key, members) in map {
				let above = members
					.iter()
					.filter(|(_, score)| **score >= crate::tier2::LABEL_FLOOR)
					.map(|(b3, _)| b3.clone());
				let entry = self.index.entry(format!("{prefix}/{key}")).or_default();
				entry.extend(above);
				if entry.is_empty() {
					self.index.remove(&format!("{prefix}/{key}"));
				}
			}
		}
		for (key, members) in &self.rule_labels {
			self
				.index
				.entry(format!("label/{key}"))
				.or_default()
				.extend(members.iter().cloned());
		}
		for (key, members) in &self.clusters {
			self
				.index
				.entry(format!("dups/{key}"))
				.or_default()
				.extend(members.iter().cloned());
		}
	}

	fn visible<'a>(&'a self, user: &str, key: &str) -> Vec<(&'a B3, &'a Facts)> {
		self
			.index
			.get(key)
			.into_iter()
			.flatten()
			.filter_map(|b3| self.facts.get(b3).map(|f| (b3, f)))
			.filter(|(_, f)| f.owners.contains(user))
			.collect()
	}

	/// `facets` — every facet and how much of it the asker may see. The
	/// semantic facets (`label`, `event`, `dups`) list themselves only
	/// once they hold something the asker owns — nothing pretend. On a box
	/// with no model configured `label` is real all the same, and holds
	/// exactly the rules' own words (`camera`, `screenshot`, `whatsapp`,
	/// `download`): deterministic, free, and the whole of what that box
	/// means.
	pub fn facets(&self, user: &str) -> Value {
		let mine = self
			.facts
			.values()
			.filter(|f| f.owners.contains(user))
			.count();
		// by-date holds what has a real date — mtime dates nothing
		let dated = self
			.facts
			.values()
			.filter(|f| f.owners.contains(user) && f.source != DateSource::Mtime)
			.count();
		let mut out = vec![
			json!({ "facet": "date", "count": dated }),
			json!({ "facet": "kind", "count": mine }),
		];
		for facet in ["label", "event", "dups"] {
			let count = self.owned_under(user, facet);
			if count > 0 {
				out.push(json!({ "facet": facet, "count": count }));
			}
		}
		Value::Array(out)
	}

	/// How much of one facet the asker owns — counted off the index, so a
	/// facet's headline is exactly what its listing adds up to (a scored
	/// label below [`crate::tier2::LABEL_FLOOR`] is in neither).
	fn owned_under(&self, user: &str, facet: &str) -> usize {
		let prefix = format!("{facet}/");
		self
			.index
			.range(prefix.clone()..)
			.take_while(|(k, _)| k.starts_with(&prefix))
			.flat_map(|(_, members)| members)
			.filter(|b3| self.facts.get(*b3).is_some_and(|f| f.owners.contains(user)))
			.collect::<BTreeSet<_>>()
			.len()
	}

	/// `facets/<path>` — dirs at the prefix, files at full depth. Every
	/// answer is scoped at query time: the index is household-wide, the
	/// listing joins back to what the asker owns before anything leaves.
	pub fn facet(&self, user: &str, path: &str) -> Result<Value, String> {
		let facet = path.split('/').next().unwrap_or_default();
		if !matches!(facet, "date" | "kind" | "label" | "event" | "dups") {
			return Err(format!("There's no '{facet}' facet."));
		}
		// Full-depth key: a file listing
		if self.index.contains_key(path) {
			return Ok(json!({ "dirs": [], "files": self.leaves(user, path) }));
		}
		// A prefix: derive the next level by range scan, counting only
		// what the asker may see
		let prefix = format!("{path}/");
		let mut dirs: BTreeMap<&str, usize> = BTreeMap::new();
		for key in self
			.index
			.range(prefix.clone()..)
			.take_while(|(k, _)| k.starts_with(&prefix))
			.map(|(k, _)| k)
		{
			let rest = &key[prefix.len()..];
			let name = rest.split('/').next().unwrap_or(rest);
			let count = self.visible(user, key).len();
			if count > 0 {
				*dirs.entry(name).or_default() += count;
			}
		}
		if dirs.is_empty() && facet != path {
			return Err("Nothing there.".into());
		}
		let dirs: Vec<Value> = dirs
			.into_iter()
			.map(|(name, count)| json!({ "name": name, "count": count }))
			.collect();
		Ok(json!({ "dirs": dirs, "files": [] }))
	}

	/// One key's members as facet leaves: contents, not entries — one
	/// photo on three old laptops is one row. Name clashes take the
	/// `_<quint>` suffix (dacru's convention) off the content hash; the
	/// hash-smallest member keeps the clean name, deterministically.
	fn leaves(&self, user: &str, key: &str) -> Vec<Value> {
		let members = self.visible(user, key);
		let mut by_name: BTreeMap<&str, Vec<(&B3, &Facts)>> = BTreeMap::new();
		for (b3, f) in members {
			by_name.entry(f.name.as_str()).or_default().push((b3, f));
		}
		let mut out = Vec::new();
		for (name, group) in by_name {
			for (i, (b3, f)) in group.iter().enumerate() {
				let name = if i == 0 {
					name.to_string()
				} else {
					quint_suffixed(name, b3)
				};
				let mut leaf = json!({
					"name": name,
					"b3": b3,
					"media": f.media,
					"size": f.size,
					"mtime": f.mtime,
				});
				// What the look saw and what people said ride the leaf
				if !f.caption.is_empty() {
					leaf["caption"] = json!(f.caption);
				}
				let told: Vec<Value> = self.told_for(user, b3).iter().map(|t| t.leaf()).collect();
				if !told.is_empty() {
					leaf["told"] = Value::Array(told);
				}
				// A near-dup cluster's own name and size — how a client finds
				// the eleven a `date/…` row folded away (`dups/<cluster>/`,
				// or `/about` on any one of them): folding is a render, never
				// a hiding (seam 8's gate, the second half).
				if let Some((cluster, members)) = self.dup_of(b3)
					&& members.len() > 1
				{
					leaf["dup_cluster"] = json!(cluster);
					leaf["dup_count"] = json!(members.len());
				}
				out.push(leaf);
			}
		}
		out.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
		out
	}
}

/// Is this walked path the household's own tree (never judged, never
/// proposed into again)?
pub fn is_tree(path: &str) -> bool { path == "tree" || path.starts_with("tree/") }

/// `photo.jpg` + `<hash>` → `photo_<quint>.jpg` — the u64 short-hash's one
/// honest job, again (`digest_to_quint`'s twin over the hex spelling).
pub fn quint_suffixed(name: &str, b3: &str) -> String {
	let quint = quint_of(b3);
	match name.rsplit_once('.') {
		Some((stem, ext)) if !stem.is_empty() => format!("{stem}_{quint}.{ext}"),
		_ => format!("{name}_{quint}"),
	}
}

/// The first 8 bytes of a blake3's hex, as one u64 quint.
pub fn quint_of(b3: &str) -> String {
	let mut bytes = [0u8; 8];
	for (i, byte) in bytes.iter_mut().enumerate() {
		*byte = b3
			.get(i * 2..i * 2 + 2)
			.and_then(|h| u8::from_str_radix(h, 16).ok())
			.unwrap_or_default();
	}
	Proquint::from(u64::from_le_bytes(bytes)).to_quint()
}

#[derive(Serialize)]
pub struct DBStats {
	facts: usize,
	judgments: usize,
	vectors: usize,
	clusters: usize,
	labels: usize,
	/// Things people told the librarian, household-wide.
	told: usize,
	last_sweep: Option<SweepStats>,
	/// The budget and the meter — the semantic pass's honesty row.
	last_pass: Option<PassStats>,
}
impl From<&DB> for DBStats {
	fn from(db: &DB) -> Self {
		Self {
			facts: db.facts.len(),
			judgments: db.judgments.len(),
			vectors: db.vectors_len(),
			clusters: db.clusters.len(),
			labels: db.labels.len(),
			told: db.told.len(),
			last_sweep: db.last_sweep,
			last_pass: db.last_pass,
		}
	}
}

/// Where a group's card stands with its people — the state a card
/// carries, and the memory the next judgment reads.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
#[serde(rename_all = "lowercase")]
pub enum AnswerState {
	/// A question answered — dated, named, or just told about.
	#[default]
	Answered,
	/// A yes to a guarded leave: the place is left alone from here down.
	Confirmed,
	/// The person said no to the whole idea.
	Dismissed,
	/// The librarian did it alone (a receipt), with `seqs` as the undo.
	Done,
	/// A receipt put back: the librarian remembers it was wrong.
	Undone,
	/// A receipt read and put away: off the list, its undo folded with it.
	Seen,
}

impl AnswerState {
	pub fn word(self) -> &'static str {
		match self {
			Self::Answered => "answered",
			Self::Confirmed => "left alone",
			Self::Dismissed => "dismissed",
			Self::Done => "done",
			Self::Undone => "undone",
			Self::Seen => "seen",
		}
	}
}

/// A person's (or the librarian's own) answer to one group, by group id.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct GroupAnswer {
	pub state: AnswerState,
	/// What they said, when they said something.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub text: String,
	pub by: String,
	pub when: u64,
	/// A receipt's undo: kurji's journal seqs, and the ops that clear
	/// what else it set.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub seqs: Vec<u64>,
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub undo_ops: Vec<Value>,
	/// What the receipt says it did — "Filed 50 by the day they were taken".
	#[serde(skip_serializing_if = "String::is_empty")]
	pub receipt: String,
	/// The rows a receipt covers — exactly what it filed, what it lists,
	/// and what its undo puts back. Empty on receipts older than the field,
	/// which cover every done row of their batch.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub ids: Vec<String>,
	/// The group whose judgment the card stood on (a part's parent) — so
	/// the answer reaches that judgment's prompt even after the parts move.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub judged: String,
	/// What the card said these were, at the time — the prompt's handle.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub about: String,
}

/// How the DB crosses the savefile: the tables and a format mark, nothing
/// derived. The index, dirs, labels and clusters never ride — they are
/// rebuilt on load and by the next sweep + pass. Of the vectors, only the
/// offset maps ride; the floats stay in the flat sidecars. `answers` and
/// everything people told it are non-derivable, so they ride whole.
/// Format 6 drops `proposals` (the inbox retired, seam 4): an older
/// savefile's `proposals` key is simply unread — serde ignores an unknown
/// field by default — and nothing re-derives it, because nothing renders
/// cards any more. Format 7 adds `profile` — the person profile
/// (`crate::profile`), told data like `told`: additive, so an older
/// savefile with no such key simply has nobody's profile yet, and
/// `leases` — what kurji's byte lease answered — the same way: an older
/// savefile simply re-leases what it needs on the next pass.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct DBData {
	format: u32,
	facts: BTreeMap<B3, Facts>,
	judgments: BTreeMap<B3, Judgment>,
	vectors: BTreeMap<String, VecIndex>,
	leases: BTreeMap<B3, Lease>,
	told: BTreeMap<String, Told>,
	judged: BTreeMap<String, Judged>,
	answers: BTreeMap<String, GroupAnswer>,
	profile: BTreeMap<String, crate::profile::ProfileNote>,
}
impl From<DBData> for DB {
	fn from(data: DBData) -> Self {
		let mut db = Self {
			facts: data.facts,
			judgments: data.judgments,
			vectors: data.vectors,
			leases: data.leases,
			told: data.told,
			judged: data.judged,
			answers: data.answers,
			profile: data.profile,
			..Default::default()
		};
		db.rebuild_index();
		// Drop and chain groups are derivable from `facts` alone — no
		// walk needed — so a group-targeted told (seam 3) covers its
		// members again the instant the savefile loads, not only after
		// the next sweep populates `dirs` and re-groups anyway. Ingested
		// directories still wait for that walk, same as before.
		db.regroup();
		db
	}
}
impl From<&DB> for DBData {
	fn from(db: &DB) -> Self {
		Self {
			format: 7,
			facts: db.facts.clone(),
			judgments: db.judgments.clone(),
			vectors: db.vectors.clone(),
			leases: db.leases.clone(),
			told: db.told.clone(),
			judged: db.judged.clone(),
			answers: db.answers.clone(),
			profile: db.profile.clone(),
		}
	}
}
impl Serialize for DB {
	fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		DBData::from(self).serialize(serializer)
	}
}
impl<'de> Deserialize<'de> for DB {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		DBData::deserialize(deserializer).map(Self::from)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn row(kind: &str, date: u64, name: &str, media: &str, owner: &str) -> Facts {
		Facts {
			kind: kind.into(),
			date,
			// A dated row carries a real source — an mtime dates nothing,
			// so a Default (Mtime) row would file under no by-date at all
			source: DateSource::Name,
			name: name.into(),
			media: media.into(),
			size: 10,
			mtime: date * 1_000_000_000,
			owners: [owner.to_string()].into(),
			..Default::default()
		}
	}

	const JULY4: u64 = 1_562_198_400; // 2019-07-04
	const JUNE13: u64 = 1_623_542_400; // 2021-06-13

	fn seeded() -> DB {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		new.insert(
			"aa".repeat(32),
			row("image", JULY4, "lake.jpg", "id_a", "anna"),
		);
		new.insert(
			"bb".repeat(32),
			row("image", JULY4, "lake.jpg", "id_b", "anna"),
		);
		new.insert(
			"cc".repeat(32),
			row("text", JUNE13, "notes.txt", "id_c", "anna"),
		);
		new.insert(
			"dd".repeat(32),
			row("image", JUNE13, "cat.png", "id_d", "bob"),
		);
		db.replace_facts(new);
		db
	}

	#[test]
	fn same_hash_in_twice_is_one_judgment() {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		// The same content judged from two machines' sweeps is one row
		new.insert(
			"aa".repeat(32),
			row("image", JULY4, "lake.jpg", "id_a", "anna"),
		);
		assert_eq!(db.replace_facts(new.clone()), 1);
		assert_eq!(db.replace_facts(new.clone()), 0, "unchanged writes nothing");
		assert_eq!(db.facts_len(), 1);
		// A healed name is one changed row, not a second judgment
		new.get_mut(&"aa".repeat(32)).unwrap().name = "lake (1).jpg".into();
		assert_eq!(db.replace_facts(new), 1);
		assert_eq!(db.facts_len(), 1);
	}

	#[test]
	fn facets_serve_the_docs_shapes_scoped_to_the_asker() {
		let db = seeded();
		// The root: every facet, counted for the asker
		assert_eq!(
			db.facets("anna"),
			serde_json::json!([
				{ "facet": "date", "count": 3 },
				{ "facet": "kind", "count": 3 },
			])
		);
		// Years, then months, then leaves
		let years = db.facet("anna", "date").unwrap();
		assert_eq!(
			years["dirs"],
			serde_json::json!([
				{ "name": "2019", "count": 2 },
				{ "name": "2021", "count": 1 },
			])
		);
		let months = db.facet("anna", "date/2019").unwrap();
		assert_eq!(
			months["dirs"],
			serde_json::json!([{ "name": "07", "count": 2 }])
		);
		// Kind mirrors the same shape
		let kinds = db.facet("anna", "kind").unwrap();
		assert_eq!(
			kinds["dirs"],
			serde_json::json!([
				{ "name": "image", "count": 2 },
				{ "name": "text", "count": 1 },
			])
		);
		// Scoping is per-asker: bob sees his cat and nothing of anna's
		let bob = db.facet("bob", "date").unwrap();
		assert_eq!(
			bob["dirs"],
			serde_json::json!([{ "name": "2021", "count": 1 }])
		);
		let empty = db.facet("nadie", "date").unwrap();
		assert_eq!(empty["dirs"], serde_json::json!([]));
		// Nonsense is a refusal, not an empty answer
		assert!(db.facet("anna", "topic").is_err());
		assert!(db.facet("anna", "date/1999/01").is_err());
	}

	#[test]
	fn leaves_are_contents_and_clashes_wear_the_quint_suffix() {
		let db = seeded();
		let july = db.facet("anna", "date/2019/07").unwrap();
		let names: Vec<&str> = july["files"]
			.as_array()
			.unwrap()
			.iter()
			.map(|f| f["name"].as_str().unwrap())
			.collect();
		// Two different contents named lake.jpg: the hash-smallest keeps
		// the clean name, the other wears its quint before the extension
		assert_eq!(names.len(), 2);
		assert_eq!(names[0], "lake.jpg");
		let suffixed = quint_suffixed("lake.jpg", &"bb".repeat(32));
		assert_eq!(names[1], suffixed);
		assert!(suffixed.starts_with("lake_") && suffixed.ends_with(".jpg"));
		// Leaves carry the route to the bytes: b3 + media id
		let leaf = &july["files"][0];
		assert_eq!(leaf["b3"], serde_json::json!("aa".repeat(32)));
		assert_eq!(leaf["media"], "id_a");
	}

	#[test]
	fn regeneration_is_idempotent_savefile_or_not() {
		let db = seeded();
		// Through the savefile: identical facets
		let json = serde_json::to_string(&db).unwrap();
		let loaded: DB = serde_json::from_str(&json).unwrap();
		for path in ["date", "date/2019/07", "kind", "kind/image"] {
			assert_eq!(
				db.facet("anna", path).unwrap(),
				loaded.facet("anna", path).unwrap(),
				"{path}"
			);
		}
		// Dropping the savefile is a re-sweep: the same derivation into an
		// empty DB answers the same views (regenerability, L0's gate)
		let mut fresh = DB::default();
		let mut new = BTreeMap::new();
		new.insert(
			"aa".repeat(32),
			row("image", JULY4, "lake.jpg", "id_a", "anna"),
		);
		new.insert(
			"bb".repeat(32),
			row("image", JULY4, "lake.jpg", "id_b", "anna"),
		);
		new.insert(
			"cc".repeat(32),
			row("text", JUNE13, "notes.txt", "id_c", "anna"),
		);
		new.insert(
			"dd".repeat(32),
			row("image", JUNE13, "cat.png", "id_d", "bob"),
		);
		fresh.replace_facts(new);
		assert_eq!(
			db.facet("anna", "date/2019/07").unwrap(),
			fresh.facet("anna", "date/2019/07").unwrap()
		);
	}

	#[test]
	fn the_quint_suffix_is_stable_and_extension_aware() {
		let b3 = "aa".repeat(32);
		assert_eq!(quint_of(&b3), quint_of(&b3));
		assert_ne!(quint_of(&b3), quint_of(&"bb".repeat(32)));
		assert!(quint_suffixed("noext", &b3).starts_with("noext_"));
		let s = quint_suffixed(".hidden", &b3);
		assert!(s.starts_with(".hidden_"), "{s}: a dotfile has no extension");
	}

	// ── seam 8: near-dup folding ─────────────────────────────────────────

	fn photo(name: &str, media: &str, owner: &str) -> Facts {
		Facts {
			kind: "image".into(),
			date: JULY4,
			source: DateSource::Name,
			name: name.into(),
			media: media.into(),
			size: 10,
			owners: [owner.to_string()].into(),
			..Default::default()
		}
	}

	/// **Seam 8's gate, both halves.** A burst of twelve near-identical
	/// shots is one row on the timeline — the budget saving — and every
	/// one of the twelve still answers on its own hash: folding is a
	/// render, `facts` never loses a row.
	#[test]
	fn a_burst_of_twelve_is_one_row_on_the_timeline_and_all_twelve_still_answer() {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		for i in 0..12 {
			let b3 = format!("{i:02}").repeat(32);
			new.insert(
				b3.clone(),
				photo(&format!("IMG_{i:04}.jpg"), &format!("id_{i}"), "anna"),
			);
		}
		db.replace_facts(new);
		let members: BTreeSet<B3> = (0..12).map(|i| format!("{i:02}").repeat(32)).collect();
		assert!(db.set_clusters(vec![members.clone()]));

		// One row on the timeline…
		let july = db.facet("anna", "date/2019/07").unwrap();
		assert_eq!(july["files"].as_array().unwrap().len(), 1, "{july}");
		let leaf = &july["files"][0];
		assert_eq!(leaf["dup_count"], 12);

		// …but by-kind still lists every unique content, and every one of
		// the twelve still answers `about()` on its own hash — folding
		// never hides
		let kind = db.facet("anna", "kind/image").unwrap();
		assert_eq!(kind["files"].as_array().unwrap().len(), 12, "{kind}");
		for b3 in &members {
			assert!(db.get(b3).is_some(), "{b3}: still a row in facts");
		}
	}

	/// `docs/lanli.md`, seam 8: **"folding is a render, never a hiding"**.
	/// A member only folds into a row that stands *in its own place* — the
	/// same `date/…` cell, under a representative its owner can actually
	/// see. Two cameras both emit `IMG_1234.jpg`; the stem rung used to
	/// union the two people's photos into one cluster, and the
	/// hash-smaller one then took the other's photo off their timeline
	/// with no row left to find it by.
	#[test]
	fn a_fold_never_takes_a_photo_off_its_own_owners_timeline() {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		let (hers, his) = ("aa".repeat(32), "bb".repeat(32));
		new.insert(hers.clone(), photo("IMG_1234.jpg", "id_a", "anna"));
		new.insert(his.clone(), photo("IMG_1234.jpg", "id_b", "bob"));
		db.replace_facts(new);
		assert!(db.set_clusters(vec![[hers, his].into()]));

		for (owner, media) in [("anna", "id_a"), ("bob", "id_b")] {
			let july = db.facet(owner, "date/2019/07").unwrap();
			assert_eq!(
				july["files"].as_array().unwrap().len(),
				1,
				"{owner} kept their own July: {july}"
			);
			assert_eq!(july["files"][0]["media"], media, "{owner}");
		}
	}

	/// Two different `IMG_1234.jpg` a month apart are one cluster by name
	/// alone — and each month keeps its own row. A fold is one row where
	/// twelve stood, never one month emptied to fill another.
	#[test]
	fn a_fold_never_empties_one_month_to_fill_another() {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		let (july, august) = ("aa".repeat(32), "bb".repeat(32));
		new.insert(july.clone(), photo("IMG_1234.jpg", "id_a", "anna"));
		let mut later = photo("IMG_1234.jpg", "id_b", "anna");
		later.date = JULY4 + 40 * 24 * 3600;
		new.insert(august.clone(), later);
		db.replace_facts(new);
		assert!(db.set_clusters(vec![[july, august].into()]));

		for key in ["date/2019/07", "date/2019/08"] {
			let cell = db.facet("anna", key).unwrap();
			assert_eq!(cell["files"].as_array().unwrap().len(), 1, "{key}: {cell}");
		}
	}

	/// An mtime dates nothing (`keys_of`), so a representative dated only
	/// by one sits in no `date/…` cell at all — folding into it would be
	/// folding into nothing, and the whole cluster would leave the
	/// timeline together.
	#[test]
	fn an_undated_representative_never_takes_its_cluster_off_the_timeline() {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		let (rep, dated) = ("aa".repeat(32), "bb".repeat(32));
		let mut undated = photo("IMG_1234.jpg", "id_a", "anna");
		undated.source = DateSource::Mtime;
		new.insert(rep.clone(), undated);
		new.insert(dated.clone(), photo("IMG_1234.jpg", "id_b", "anna"));
		db.replace_facts(new);
		assert!(db.set_clusters(vec![[rep, dated].into()]));

		let july = db.facet("anna", "date/2019/07").unwrap();
		assert_eq!(july["files"].as_array().unwrap().len(), 1, "{july}");
		assert_eq!(july["files"][0]["media"], "id_b");
	}

	/// A cluster of one member (nothing near it after all) folds nothing —
	/// the fold only applies once there is company to fold into.
	#[test]
	fn a_cluster_of_one_folds_nothing() {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		new.insert("aa".repeat(32), photo("a.jpg", "id_a", "anna"));
		db.replace_facts(new);
		let solo: BTreeSet<B3> = ["aa".repeat(32)].into();
		db.set_clusters(vec![solo]);
		let july = db.facet("anna", "date/2019/07").unwrap();
		assert_eq!(july["files"].as_array().unwrap().len(), 1);
		assert!(july["files"][0].get("dup_count").is_none());
	}

	/// A photo with no look of its own borrows its cluster representative's
	/// caption — the look pass never has to spend a call on it, and the
	/// candidate queue agrees there is nothing left to ask for.
	#[test]
	fn a_near_dup_borrows_its_representatives_look_and_never_queues_for_its_own() {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		let (rep, other) = ("aa".repeat(32), "bb".repeat(32));
		new.insert(rep.clone(), photo("a.jpg", "id_a", "anna"));
		new.insert(other.clone(), photo("b.jpg", "id_b", "anna"));
		db.replace_facts(new);
		let cluster: BTreeSet<B3> = [rep.clone(), other.clone()].into();
		db.set_clusters(vec![cluster]);

		// Nobody has a look yet: both still queue
		let queue = db.look_candidates();
		assert!(queue.contains(&rep) && queue.contains(&other));
		assert!(db.look_of("image", &other).is_none());

		// The representative gets looked at…
		db.remember(
			crate::look::input_hash(&rep),
			crate::look::judgment_of(
				"m",
				&crate::look::Look {
					caption: "a lake".into(),
					..Default::default()
				},
				0,
				1,
			),
		);

		// …and the other member's look is answered for free, and never
		// queued again — the budget saving the seam exists for
		assert_eq!(db.look_of("image", &other).unwrap().caption, "a lake");
		let queue = db.look_candidates();
		assert!(!queue.contains(&other), "{queue:?}");
		assert!(
			!queue.contains(&rep),
			"the representative has its own look now too"
		);
	}

	/// A format-6 savefile predates `phash` and `ingest` — both new,
	/// additive fields must default cleanly, never poison the load.
	#[test]
	fn an_old_savefile_with_no_phash_or_ingest_still_loads() {
		let a = "aa".repeat(32);
		let old = format!(
			r#"{{"format":6,"facts":{{"{a}":{{
				"kind":"image","name":"a.jpg","media":"id_a",
				"owners":["anna"]
			}}}}}}"#
		);
		let db: DB = serde_json::from_str(&old).unwrap();
		let f = db.get(&a).unwrap();
		assert_eq!(f.phash, None);
		assert_eq!(f.ingest, "");
		assert_eq!(f.name, "a.jpg");
	}

	/// Format 6 predates the person profile (`crate::profile`, kurji seam
	/// 6) — no `profile` key at all. Additive, like `phash`/`ingest`: an
	/// old savefile simply has nobody's profile yet, never a poisoned load.
	#[test]
	fn a_format_6_savefile_with_no_profile_key_still_loads() {
		let a = "aa".repeat(32);
		let old = format!(
			r#"{{"format":6,"facts":{{"{a}":{{
				"kind":"image","name":"a.jpg","media":"id_a",
				"owners":["anna"]
			}}}}}}"#
		);
		let db: DB = serde_json::from_str(&old).unwrap();
		assert_eq!(db.profile_len(), 0);
		assert_eq!(db.profile_for("anna").len(), 0);
	}
}
