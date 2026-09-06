//! The librarian's datasets — hash first, id second (`docs/lanli.md`).
//!
//! - **`facts`** — the deterministic tier's output, one row per unique
//!   content, keyed by the full blake3 (lowercase hex, the same address
//!   media's blob store uses). Dedup already matched the second machine's
//!   files to content the first machine judged, so a hash-keyed row
//!   transfers across machines, hosts trees and renames for free.
//!   `name`/`entry`/`media` are denormalized from media's tree at
//!   derivation time and healed on the next sweep.
//! - **`judgments`** — the model-output cache, keyed by the input's hash:
//!   tier 2 rows under blake3(prompt-version ‖ canonical listing), tier
//!   3's skip rows under blake3(embed-version ‖ cap ‖ content hash). Same
//!   input, same judgment, zero tokens, on any machine. Refusals are rows
//!   too — named, so a malformed reply is never re-asked every sweep and
//!   never a made-up label.
//! - **`vectors`** — the offset maps only. The floats live in the flat
//!   f16 sidecars (`crate::vectors`), never in the savefile.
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

use crate::{
	groups::{self, Group},
	hear,
	judge::{self, Judged, Verdict},
	look::{self, Look},
	proposals::{Proposal, State},
	rules::{DateSource, year_month},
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
	/// Who may see this content in a facet answer — media's owners,
	/// denormalized. The scoping invariant's join key.
	#[serde(skip_serializing_if = "BTreeSet::is_empty")]
	pub owners: BTreeSet<String>,
	/// Provenance: the rule names that fired.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub rules: Vec<String>,
	/// media's record creation, seconds — the look's "newest first".
	#[serde(skip_serializing_if = "is_zero")]
	pub created: u64,
	/// media's `kept` tier (the attic's bulk) — the look takes curated
	/// content first.
	#[serde(skip_serializing_if = "is_false")]
	pub kept: bool,
	/// How it arrived — `drop` (a person, by hand) or `ingest` — and the
	/// drop it came with (media's `X-Batch`): what "came in together"
	/// means. Empty on records from before the stamp; the clock stands in.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub arrived: String,
	#[serde(skip_serializing_if = "String::is_empty")]
	pub drop: String,
	/// The folder inside the drop, when a whole folder was dropped (media's
	/// `X-Path`, sanitized): a drop is a directory without a path, and this
	/// is the path it has after all.
	#[serde(skip_serializing_if = "String::is_empty")]
	pub drop_path: String,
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

/// One model-output cache row — the doc's shape. `output` is either the
/// parsed reply (`{verdict, label?, confidence, reason, date_range?}`) or
/// a named refusal (`{refused}`), never raw model text.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Judgment {
	pub model: String,
	pub output: Value,
	pub tokens: u64,
	pub when: u64,
}

impl Judgment {
	/// The named reason this input was refused, when it was.
	pub fn refused(&self) -> Option<&str> {
		self.output.get("refused").and_then(|v| v.as_str())
	}

	/// The verdict, when this row is a judgment at all (a look or a
	/// refusal has no verdict). A row from before verdicts existed carries
	/// a label and nothing else: a filing.
	pub fn verdict(&self) -> Option<Verdict> {
		if self.refused().is_some() {
			return None;
		}
		match self.output.get("verdict").and_then(Value::as_str) {
			Some(v) => Verdict::parse(v),
			None if self.output.get("label").is_some() => Some(Verdict::File),
			None => None,
		}
	}

	/// The label and its confidence, when the judgment places something.
	/// A leave is never a place.
	pub fn label(&self) -> Option<(&str, f64)> {
		if self.verdict()? != Verdict::File {
			return None;
		}
		Some((self.output.get("label")?.as_str()?, self.confidence()?))
	}

	pub fn confidence(&self) -> Option<f64> {
		self.output.get("confidence").and_then(Value::as_f64)
	}

	/// The one sentence a person reads, when the model gave one.
	pub fn reason(&self) -> Option<&str> {
		self
			.output
			.get("reason")
			.and_then(Value::as_str)
			.filter(|r| !r.is_empty())
	}
}

/// The places the librarian said to leave where they are — every walked
/// dir whose tier-2 verdict (current or standing) is a leave. A leave
/// covers its whole subtree: the unit a person recognizes is the place,
/// not the file, so nothing beneath is asked about or proposed.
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
/// The floats themselves live beside it (`crate::vectors::VectorFile`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct VecIndex {
	pub dim: u32,
	/// Content hash → byte offset in the flat file.
	pub offsets: BTreeMap<B3, u64>,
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
	/// Members the receipt pass filed by date this pass.
	pub filed: u64,
	/// Contents embedded this pass.
	pub embedded: u64,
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
	/// Proposals emitted (fresh rows) by this pass's derivation.
	pub proposals: u64,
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
	/// media answered 403 to the librarian's own filing: no `lanli:file`
	/// there, the cards stay a person's until a restart.
	pub no_file: bool,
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
	/// What each open card says beyond its rows (`crate::proposals::
	/// CardMeta`), by group id — derived with the rows, never persisted.
	cards: BTreeMap<String, crate::proposals::CardMeta>,
	/// Tier 2's rendered output: label → members. Derived every pass from
	/// the judgment cache × the current dirs; never persisted.
	labels: BTreeMap<String, BTreeSet<B3>>,
	/// Tier 3's rendered output: cluster name → members. Derived; never
	/// persisted.
	clusters: BTreeMap<String, BTreeSet<B3>>,
	/// Vector offset maps, per model — these do ride the savefile.
	vectors: BTreeMap<String, VecIndex>,
	/// The M5 seam (`crate::proposals` holds the logic): proposed moves
	/// into `tree/`, by stable id. Rides the savefile — the *open* set is
	/// re-derived every pass, but a human's answers (accepted, dismissed,
	/// undone) are the one thing here that isn't derivable.
	proposals: BTreeMap<String, Proposal>,
	/// What people said (`crate::told`), by id. Rides the savefile — the
	/// one table here nothing could ever re-derive.
	told: BTreeMap<String, Told>,
	/// What each group was judged on, last time (`crate::judge::Judged`),
	/// by group id — the re-judgment rule's memory. Rides the savefile.
	judged: BTreeMap<String, Judged>,
	/// A person's answer per group (`GroupAnswer`): answered, confirmed,
	/// dismissed, done with its undo. Rides the savefile — not derivable.
	answers: BTreeMap<String, GroupAnswer>,
	pub last_sweep: Option<SweepStats>,
	pub last_pass: Option<PassStats>,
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
	/// A refusal never stands: it was no answer.
	pub fn judgment_standing(
		&self,
		key: &str,
		older: &[String],
	) -> Option<(&Judgment, bool)> {
		if let Some(j) = self.judgments.get(key) {
			return Some((j, false));
		}
		older
			.iter()
			.find_map(|k| self.judgments.get(k))
			.filter(|j| j.refused().is_none())
			.map(|j| (j, true))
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

	// ── left places ───────────────────────────────────────────────────

	/// Every group the librarian said to leave, current or standing — and,
	/// where the leave sits near a machine's root, only once a person said
	/// yes (`crate::judge::leave_needs_a_person`).
	pub fn left_places(&self) -> LeftPlaces {
		let mut left = LeftPlaces::default();
		for (id, g) in &self.groups {
			let Some((j, _)) = self.group_judgment(g) else {
				continue;
			};
			if j.verdict() != Some(Verdict::Leave) {
				continue;
			}
			let confirmed = self
				.answers
				.get(id)
				.is_some_and(|a| a.state == AnswerState::Confirmed);
			if !judge::leave_needs_a_person(g) || confirmed {
				left.insert(id);
			}
		}
		left
	}

	/// Contents that sit nowhere but inside left places — one copy in a
	/// group that isn't left and the content is still somebody's.
	pub fn left_files(&self, left: &LeftPlaces) -> BTreeSet<B3> {
		if left.is_empty() {
			return BTreeSet::new();
		}
		let mut inside: BTreeSet<B3> = BTreeSet::new();
		let mut outside: BTreeSet<&B3> = BTreeSet::new();
		for (id, g) in &self.groups {
			if left.covers(id) {
				inside.extend(g.members.iter().cloned());
			} else {
				outside.extend(g.members.iter());
			}
		}
		for (path, dir) in &self.dirs {
			if is_tree(path) {
				outside.extend(dir.files.iter());
			}
		}
		inside.retain(|b3| !outside.contains(b3));
		inside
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

	/// What the derivation said about each card, beyond its rows.
	pub(crate) fn cards(&self) -> &BTreeMap<String, crate::proposals::CardMeta> {
		&self.cards
	}

	pub fn set_cards(&mut self, cards: BTreeMap<String, crate::proposals::CardMeta>) {
		self.cards = cards;
	}

	/// What the proposal derivation walks (`crate::proposals::derive`).
	pub(crate) fn dirs(&self) -> &BTreeMap<String, DirInfo> { &self.dirs }

	// ── proposals (the table; `crate::proposals` holds the machinery) ───

	pub(crate) fn proposals(&self) -> &BTreeMap<String, Proposal> { &self.proposals }

	pub(crate) fn proposals_mut(&mut self) -> &mut BTreeMap<String, Proposal> {
		&mut self.proposals
	}

	pub fn proposals_len(&self) -> usize { self.proposals.len() }

	// ── told (the table; `crate::told` holds the doors' logic) ─────────

	pub(crate) fn told(&self) -> &BTreeMap<String, Told> { &self.told }

	pub(crate) fn told_mut(&mut self) -> &mut BTreeMap<String, Told> { &mut self.told }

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

	/// Tier 2's rendered labels, label → members (`crate::search` reads them).
	pub(crate) fn labels(&self) -> &BTreeMap<String, BTreeSet<B3>> { &self.labels }

	// ── the look ───────────────────────────────────────────────────

	/// The cached look for one content, when the model has seen it — under
	/// the current prompt, else the one still standing from an older one.
	pub fn look_of(&self, kind: &str, b3: &str) -> Option<Look> {
		if kind == "audio" {
			// The sound read has one version and no standing older one
			return self.judgment(&look::key_of(kind, b3))?.look();
		}
		self
			.judgment_standing(&look::input_hash(b3), &look::standing_hashes(b3))?
			.0
			.look()
	}

	/// Is this picture's caption borrowed from an older look?
	fn look_standing(&self, b3: &str) -> bool {
		self
			.judgment_standing(&look::input_hash(b3), &look::standing_hashes(b3))
			.is_some_and(|(j, standing)| standing && j.look().is_some())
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
	/// `created` first, hash as the tie. Cloned on purpose: the caller
	/// looks over the network and must not sit on the lock.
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

	/// Open rows — the inbox's badge count, before scoping.
	pub fn proposals_open(&self) -> usize {
		self
			.proposals
			.values()
			.filter(|p| p.state == State::Open)
			.count()
	}

	// ── tier 2/3 output → facets ────────────────────────────────

	/// Replaces tier 2's rendered labels wholesale (the pass re-derives
	/// them from the cache × the current dirs — regenerable by
	/// construction). Answers whether facets moved.
	pub fn set_labels(&mut self, labels: BTreeMap<String, BTreeSet<B3>>) -> bool {
		if labels == self.labels {
			return false;
		}
		self.labels = labels;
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
				.map(|f| crate::clusters::norm_stem(&f.name).replace('/', "-"))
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
		index.offsets.insert(b3, offset);
		Ok(())
	}

	/// Tier 3's queue: text contents with no vector yet, in hash order
	/// (deterministic; the nudge reorders, the cap bounds).
	pub fn text_candidates(&self, model: &str) -> Vec<B3> {
		let have = self.vectors.get(model);
		self
			.facts
			.iter()
			.filter(|(b3, f)| {
				f.kind == "text" && have.is_none_or(|v| !v.offsets.contains_key(*b3))
			})
			.map(|(b3, _)| b3.clone())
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

	/// Regenerates the index from `facts`, `labels` and `clusters` —
	/// called after a load and after every accepted derivation.
	/// Idempotent, and cheap at facts' scale.
	pub fn rebuild_index(&mut self) {
		self.index.clear();
		for (b3, facts) in &self.facts {
			for key in Self::keys_of(facts) {
				self.index.entry(key).or_default().insert(b3.clone());
			}
		}
		for (prefix, map) in [("label", &self.labels), ("dups", &self.clusters)] {
			for (key, members) in map {
				self
					.index
					.entry(format!("{prefix}/{key}"))
					.or_default()
					.extend(members.iter().cloned());
			}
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
	/// semantic facets (`label`, `dups`) list themselves only once they
	/// hold something the asker owns — a box with no model configured
	/// serves the deterministic two and nothing pretend.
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
		let owned = |map: &BTreeMap<String, BTreeSet<B3>>| {
			map
				.values()
				.flatten()
				.filter(|b3| self.facts.get(*b3).is_some_and(|f| f.owners.contains(user)))
				.collect::<BTreeSet<_>>()
				.len()
		};
		let mut out = vec![
			json!({ "facet": "date", "count": dated }),
			json!({ "facet": "kind", "count": mine }),
		];
		let labeled = owned(&self.labels);
		if labeled > 0 {
			out.push(json!({ "facet": "label", "count": labeled }));
		}
		let dups = owned(&self.clusters);
		if dups > 0 {
			out.push(json!({ "facet": "dups", "count": dups }));
		}
		Value::Array(out)
	}

	/// `facets/<path>` — dirs at the prefix, files at full depth. Every
	/// answer is scoped at query time: the index is household-wide, the
	/// listing joins back to what the asker owns before anything leaves.
	pub fn facet(&self, user: &str, path: &str) -> Result<Value, String> {
		let facet = path.split('/').next().unwrap_or_default();
		if !matches!(facet, "date" | "kind" | "label" | "dups") {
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
	/// Open proposals, household-wide — the honest count; the per-user
	/// inbox scopes its own.
	proposals_open: usize,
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
			proposals_open: db.proposals_open(),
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
	/// A receipt's undo: media's journal seqs, and the ops that clear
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
/// offset maps ride; the floats stay in the flat sidecars. Proposals ride
/// whole: the open set is re-derived anyway, but the human's answers are
/// non-derivable. So is everything people told it.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct DBData {
	format: u32,
	facts: BTreeMap<B3, Facts>,
	judgments: BTreeMap<B3, Judgment>,
	vectors: BTreeMap<String, VecIndex>,
	proposals: BTreeMap<String, Proposal>,
	told: BTreeMap<String, Told>,
	judged: BTreeMap<String, Judged>,
	answers: BTreeMap<String, GroupAnswer>,
}
impl From<DBData> for DB {
	fn from(data: DBData) -> Self {
		let mut db = Self {
			facts: data.facts,
			judgments: data.judgments,
			vectors: data.vectors,
			proposals: data.proposals,
			told: data.told,
			judged: data.judged,
			answers: data.answers,
			..Default::default()
		};
		db.rebuild_index();
		db
	}
}
impl From<&DB> for DBData {
	fn from(db: &DB) -> Self {
		Self {
			format: 5,
			facts: db.facts.clone(),
			judgments: db.judgments.clone(),
			vectors: db.vectors.clone(),
			proposals: db.proposals.clone(),
			told: db.told.clone(),
			judged: db.judged.clone(),
			answers: db.answers.clone(),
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
}
