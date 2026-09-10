//! "Like this" — the per-record vector, the `near` filter, and the fixed
//! colour basis (`docs/kurji.md`, items 10 and 11).
//!
//! Item 10's premise was "on a box with no model the filter is simply
//! absent." That sentence was written before [`smuni::embed`]. The
//! embedder is vendored, unconditional and free, so **there is no longer
//! such a thing as a box without a model**: `near` ships everywhere, and
//! item 11's "the ask goes through the same model as the records" is
//! simply true — the same `embed` on both ends of the question.
//!
//! Three things live here, and they are three different numbers a reader
//! must not collapse:
//!
//! - **the recipe** ([`record_text`]) — what one record's vector is *of*.
//!   Item 11's first lesson: a vector over a label bag has no siblings.
//!   The play scored a record as the mean of *its labels'* vectors, so
//!   all 2,093 `camera` records were literally one point — they tie, and
//!   fall through to the recency tie-break. The recipe carries what
//!   differs between siblings (the name, the folder's own words, the
//!   kind) beside the meaning they share.
//! - **the gate and the order** — membership is min of max
//!   ([`crate::resolve::gate_scores`]); rank is the weighted mean
//!   ([`crate::resolve::rank_scores`]). Same inputs, two reducers, and
//!   only the second one may move the grid.
//! - **the anchors** — ten phrases, embedded. A basis that never moves,
//!   because a phrase embeds to the same 256 floats on every box forever;
//!   no box clusters its own corpus, no two boxes disagree, and a legend
//!   printed once stays true.

use std::{
	collections::{BTreeMap, BTreeSet, HashMap},
	sync::Arc,
};

use lazy_static::lazy_static;
use memmap2::Mmap;
use serde::Deserialize;
use smuni::{
	embed::{self, embed},
	vectors::{VectorFile, cosine},
};

use crate::{
	db::{B3, DB, Facts, VecIndex},
	groups::{Group, Provenance},
	judge::Placard,
	search, tier2,
};

/// The recipe's own version, the second half of the sidecar's key.
///
/// **Bump it whenever [`record_text`] changes what it composes.** A
/// vector means nothing except relative to the recipe that made it, so a
/// changed recipe is a changed model as far as the cache is concerned:
/// every vector re-derives under the new key while the old sidecar file
/// simply stops being read — the discipline `docs/smuni.md`'s "The
/// version" describes, applied to the half of the key that is ours.
pub const RECIPE_VERSION: &str = "r1";

/// The sidecar this crate reads and writes: the model's identity and the
/// recipe's version, together. Nothing is ever invalidated by time.
pub const SIDECAR: &str = "potion-base-8M-f16+r1";

// The key really does carry the model's own identity — a model swap has
// to re-derive, and a copied-out literal that drifted would silently
// re-use the old vectors under the new model's name.
const _: () = {
	let (id, key) = (embed::IDENTITY.as_bytes(), SIDECAR.as_bytes());
	assert!(key.len() > id.len(), "the sidecar key names the model");
	let mut i = 0;
	while i < id.len() {
		assert!(id[i] == key[i], "the sidecar key names the model");
		i += 1;
	}
	// …and the recipe's version is the rest of it
	let v = RECIPE_VERSION.as_bytes();
	assert!(
		key.len() == id.len() + 1 + v.len(),
		"…and the recipe's version"
	);
	assert!(key[id.len()] == b'+');
	let mut j = 0;
	while j < v.len() {
		assert!(v[j] == key[id.len() + 1 + j], "…and the recipe's version");
		j += 1;
	}
};

/// How much of one long field reaches the recipe, in characters.
///
/// Static embeddings mean-pool their token rows, so a field's weight in
/// the answer is its *length*: an untruncated half-hour transcript would
/// drown the file name under five hundred tokens of speech, and every
/// record in the folder would collapse back onto one point. The cap is
/// what keeps the short, discriminating fields audible.
pub const FIELD_CAP: usize = 400;

/// How much of a document's own bytes reach the recipe. Wider than
/// [`FIELD_CAP`] — the head of a document is the best single statement of
/// what it is — and still far short of [`smuni::embed::CHAR_CAP`], so the
/// fields under it are never cut off by the embedder's own truncation.
pub const LEASE_CAP: usize = 1024;

/// How many times the record's own name is written into the recipe.
///
/// The name is the one field that is *always* present and *always*
/// different between siblings, and it is four tokens against a caption's
/// forty. Twice is the smallest thumb on the scale that keeps two photos
/// in one folder apart; more, and a rename would move a record further
/// than a re-caption does.
pub const NAME_TIMES: usize = 2;

/// Splits a name into the words inside it: on every run of
/// non-alphanumerics, and at every camel-case seam, lowercased.
///
/// `quarterly_report_2024.pdf` contributes *quarterly report 2024 pdf*
/// rather than one token this vocabulary has never seen, and
/// `MyVacationPics` contributes *my vacation pics*. A digit never splits
/// from the letters beside it — `mp3` and `h264` are words, not two.
pub fn words(text: &str) -> String {
	let chars: Vec<char> = text.chars().collect();
	let mut out = String::with_capacity(text.len() + 8);
	let mut gap = true;
	for (i, c) in chars.iter().enumerate() {
		if !c.is_alphanumeric() {
			gap = true;
			continue;
		}
		let seam = i > 0 && c.is_uppercase() && {
			let p = chars[i - 1];
			// a lower-to-upper step, or the last capital of a run that
			// starts a word (`HTTPServer` is *http server*)
			(p.is_alphanumeric() && !p.is_uppercase())
				|| (p.is_uppercase() && chars.get(i + 1).is_some_and(|n| n.is_lowercase()))
		};
		if (gap || seam) && !out.is_empty() {
			out.push(' ');
		}
		gap = false;
		out.extend(c.to_lowercase());
	}
	out
}

/// The first `max` characters — code points, the way the embedder counts.
fn head(text: &str, max: usize) -> &str {
	match text.char_indices().nth(max) {
		Some((i, _)) => &text[..i],
		None => text,
	}
}

/// Everything [`record_text`] reads about one record. Borrowed, so the
/// bulk walk builds one of these per record and copies nothing it
/// doesn't have to.
#[derive(Default, Debug)]
pub struct Evidence<'a> {
	/// The record's own display name.
	pub name: &'a str,
	/// The folder it sits in, as a path — `hosts/` already stripped, so
	/// the machine's name is a word like any other.
	pub place: &'a str,
	/// One of the eight kinds.
	pub kind: &'a str,
	/// Every label the box believes at the facet floor, rules included.
	pub labels: Vec<&'a str>,
	/// Every event the box believes at the facet floor.
	pub events: Vec<&'a str>,
	/// The folder's placard — the one sentence the judgment wrote about
	/// what these are.
	pub what: &'a str,
	/// The look's caption.
	pub caption: &'a str,
	/// What the file says about itself (an audio track's tags).
	pub tagged: &'a str,
	/// What people said, in their own words.
	pub told: Vec<&'a str>,
	/// Readable text the look saw in the picture.
	pub seen_text: &'a str,
	/// The first minute, transcribed.
	pub heard: &'a str,
	/// The head of the document's own bytes, through kurji's size-capped
	/// lease.
	pub leased: &'a str,
}

impl<'a> Evidence<'a> {
	/// The half of the recipe that needs no walk — a record's name, its
	/// folder and its kind, all three already on [`Facts`]. What a seed
	/// falls back to when the sweep has not reached it yet: less
	/// evidence, the same space.
	pub fn of(f: &'a Facts, place: &'a str) -> Self {
		Self {
			name: &f.name,
			place,
			kind: &f.kind,
			..Default::default()
		}
	}
}

/// **The recipe — a version contract.** What a record's vector is made
/// of, in this order, one field per line:
///
/// 1. the record's **own name**, in words, [`NAME_TIMES`] times;
/// 2. its **folder's path**, in words;
/// 3. its **kind**;
/// 4. its **labels** and **events** (rules, judgments and told alike);
/// 5. the **folder's placard** — the sentence the judgment wrote;
/// 6. the look's **caption**, the file's own **tags**, what people
///    **told** it, the **text seen** in the picture, what was **heard**;
/// 7. the **head of the document's own bytes**, when the lease got them.
///
/// The order is load-bearing twice over. The short, discriminating fields
/// come first, so [`smuni::embed`]'s own 3072-character truncation can
/// only ever cut the long tail; and the fields most likely to differ
/// between siblings come before the ones a whole folder shares.
///
/// Change any of it — the order, a cap, the name's repeat — and bump
/// [`RECIPE_VERSION`]: the vectors on disk were made by the old one and
/// mean nothing beside the new one's.
pub fn record_text(e: &Evidence) -> String {
	let mut parts: Vec<String> = Vec::with_capacity(12);
	let mut add = |s: &str| {
		let s = s.trim();
		if !s.is_empty() {
			parts.push(s.to_string());
		}
	};
	let name = words(e.name);
	for _ in 0..NAME_TIMES {
		add(&name);
	}
	add(&words(e.place));
	add(e.kind);
	add(&e.labels.join(" "));
	add(&e.events.join(" "));
	add(head(e.what, FIELD_CAP));
	add(head(e.caption, FIELD_CAP));
	add(head(e.tagged, FIELD_CAP));
	add(head(&e.told.join(" "), FIELD_CAP));
	add(head(e.seen_text, FIELD_CAP));
	add(head(e.heard, FIELD_CAP));
	add(head(e.leased, LEASE_CAP));
	parts.join("\n")
}

/// A record's recipe as one number — the mark that says whether the
/// vector on disk is still the vector this evidence makes. First eight
/// bytes of blake3: a full hash per record per pass is the same walk the
/// judgment cache's own marks already pay for.
pub fn stamp(text: &str) -> u64 {
	let h = blake3::hash(text.as_bytes());
	u64::from_le_bytes(h.as_bytes()[..8].try_into().unwrap())
}

// ── the sidecar, ready for one question ─────────────────────────────────

/// Every vector the box holds under the current recipe, opened for one
/// question: the flat f16 file mapped once, read through the offset map
/// the savefile carries. [`Vectors::held`] is the same thing built by
/// hand — what a test uses, and what an in-memory caller passes.
#[derive(Default)]
pub struct Vectors {
	map: Option<Mmap>,
	dim: u32,
	/// A refcount of the DB's own map — `VecIndex.offsets` sits behind an
	/// `Arc` precisely so opening the sidecar for one question costs a
	/// bump rather than a copy of every offset the box holds.
	offsets: Arc<BTreeMap<B3, u64>>,
	held: BTreeMap<B3, Vec<f32>>,
}

impl Vectors {
	/// The sidecar beside a savefile. An absent file, an empty one, or a
	/// model this box has never embedded under all read the same: no
	/// vectors, which is honestly nothing rather than an error.
	pub fn open(db_path: &str, index: Option<&VecIndex>) -> Self {
		let Some(index) = index else {
			return Self::default();
		};
		Self {
			map: VectorFile::beside(db_path, SIDECAR).map(),
			dim: index.dim,
			offsets: index.offsets.clone(),
			held: BTreeMap::new(),
		}
	}

	/// Vectors held in memory rather than mapped.
	pub fn held(rows: BTreeMap<B3, Vec<f32>>) -> Self {
		Self {
			held: rows,
			..Default::default()
		}
	}

	/// One record's vector. `None` where the sweep has not reached it —
	/// which is "not yet", not "not close": a record with no vector is
	/// simply not a candidate until the next pass embeds it.
	pub fn get(&self, b3: &str) -> Option<Vec<f32>> {
		if let Some(v) = self.held.get(b3) {
			return Some(v.clone());
		}
		let (map, offset) = (self.map.as_ref()?, *self.offsets.get(b3)?);
		VectorFile::read(map, offset, self.dim)
	}

	pub fn is_empty(&self) -> bool { self.held.is_empty() && self.offsets.is_empty() }

	/// The mean of several records' vectors, re-normalized — a folder's
	/// own direction. `None` when none of them has one.
	pub fn mean<'a>(&self, b3s: impl Iterator<Item = &'a B3>) -> Option<Vec<f32>> {
		let mut sum = vec![0f32; embed::DIMS];
		let mut n = 0f32;
		for b3 in b3s {
			let Some(v) = self.get(b3) else { continue };
			if v.len() != sum.len() {
				continue;
			}
			for (s, x) in sum.iter_mut().zip(v) {
				*s += x;
			}
			n += 1.0;
		}
		if n == 0.0 {
			return None;
		}
		let norm = sum.iter().map(|x| x * x).sum::<f32>().sqrt();
		if norm == 0.0 {
			return None;
		}
		for s in sum.iter_mut() {
			*s /= norm;
		}
		Some(sum)
	}
}

// ── the filter ──────────────────────────────────────────────────────────

/// What a `near` question is asked *of*: an item, a word, or a whole
/// place (`docs/kurji.md`, item 10).
///
/// Adjacently tagged, exactly like kurji's own `Filter`, so kurji's
/// `Seed` re-serializes into a lanli request with no mapping at all:
/// `{"type": "word", "value": "invoices"}`.
#[derive(Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Seed {
	/// A media id (a b3 is taken too — the same record, named the other
	/// way).
	Item(String),
	/// A typed word. **Embedded, never looked up** (item 11's closing
	/// paragraph): resolving an ask against a frozen vocabulary is
	/// precisely the failure `near` exists to remove, because a word the
	/// corpus never wrote down — *grandma* — has no direction at all and
	/// reads as a total miss.
	Word(String),
	/// A folder, by the path that names it: the mean of its members'
	/// vectors.
	Place(String),
}

/// Item 10's filter: everything close to a seed.
#[derive(Deserialize, Clone, Debug)]
pub struct Near {
	pub seed: Seed,
	/// The cosine a record must clear to be a member. Absent means the
	/// seed's own default — see [`Near::cut`].
	#[serde(default)]
	pub threshold: Option<f32>,
}

impl Near {
	/// The cosine this question's members clear.
	///
	/// **A word and a whole record are not the same question**, and one
	/// number cannot serve both: a typed word is a single token weighed
	/// against a fifty-token recipe, where a seed record is a recipe
	/// against a recipe. Measured, the two live a factor of five apart
	/// ([`NEAR_WORD`], [`NEAR_LIKE`]), so the default follows the seed and
	/// an explicit `threshold` overrides either.
	pub fn cut(&self) -> f32 {
		self.threshold.unwrap_or(match self.seed {
			Seed::Word(_) => NEAR_WORD,
			Seed::Item(_) | Seed::Place(_) => NEAR_LIKE,
		})
	}
}

/// The cosine a record clears to be near a **typed word**, when the
/// asker names no threshold of their own.
///
/// One token against a fifty-token recipe scores low by construction —
/// mean-pooling puts the whole answer on how much of the record's mass
/// points that way. Measured over
/// `a_word_reaches_its_own_corner_of_the_corpus`: across four words with
/// no literal hit anywhere in the corpus, the strongest record that
/// should *not* answer sat at 0.088 and the weakest that should sat at
/// 0.131. This sits between them, biased low, because `near`'s whole
/// reason for existing is the thing a person can't otherwise reach —
/// and there is an order (`DB::closest`) to push a weak hit down the
/// page, where there is nothing at all to rescue a missing one.
pub const NEAR_WORD: f32 = 0.10;

/// The cosine a record clears to be near **another record, or a whole
/// place**.
///
/// A different question from [`NEAR_WORD`] and therefore a different
/// number: both sides are full recipes here, so the baseline is far
/// higher. Measured over the same fixture — every re-export pair sits at
/// 0.559 or above, every same-topic pair at 0.663 or above, and the
/// strongest pair that is *neither* (a spec and a novel chapter, both
/// English prose in a Documents folder) at 0.506. This clears that by
/// 0.044, and the tightest thing it admits — a photo whose export
/// changed both its name and its folder, so only the caption and the
/// kind survived — clears it by 0.009.
pub const NEAR_LIKE: f32 = 0.55;

/// The cosine two records fold into one near-dup group at, in this
/// model's space.
///
/// [`smuni::clusters::COSINE_THRESHOLD`] is 0.92 and is documented as
/// MiniLM-tuned; that number means something else here, so lanli picks
/// its own per sidecar rather than re-tuning a constant a household
/// door's model still reads. Measured against a fixture of true
/// re-exports (a rename, a re-encode, a copy with a different extension,
/// the same text with a header changed) versus pairs that are merely the
/// same topic (two invoices, two photos from one trip) — see
/// `re_exports_separate_from_the_same_topic`, which prints both
/// populations. **The measured gap is 0.770 to 0.947**: no same-topic
/// pair scored above 0.770, and every re-export whose *content* this box
/// had read scored 0.947 or better. 0.88 sits inside it, 0.11 clear of a
/// false fold and 0.067 clear of a true one.
///
/// It is biased toward the folds' side on purpose. Folding two different
/// documents is a mislabelled contact sheet a person can see; not folding
/// two copies is a row that was going to be there anyway.
///
/// What the number does *not* buy: a re-export that changed **both** its
/// name and its folder and carries little read content — a photo exported
/// out of a camera roll (0.559), notes renamed on the way off a phone
/// (0.657) — does not fold here, because the recipe deliberately carries
/// what differs between siblings and those two records genuinely differ
/// in most of it. The dHash rung catches the photo for free and the stem
/// rung catches a plain rename; a rename *and* a move, of text, is an
/// honest miss, and folding it would mean folding two invoices.
pub const NEAR_DUP_COSINE: f32 = 0.88;

/// What a literal hit is worth before closeness is added to it.
///
/// Item 11's third lesson: "a thing whose name carries the word *is* that
/// word" is true for the gate and fatal for the order — scoring an exact
/// match as exactly 1.0 flattens the whole top of the list into a tie.
/// So a literal hit is a **floor**, at the same number a likely label
/// answers at, and closeness lifts it from there.
pub const LITERAL_FLOOR: f32 = tier2::LABEL_FLOOR;

/// A floor with closeness on top of it: the floor is where a record
/// *starts*, never where it stops. Nothing clamps — two records that both
/// carry the word in their names still order by how close they actually
/// are.
pub fn lift(floor: f32, closeness: f32) -> f32 {
	floor + (1.0 - floor) * closeness.clamp(0.0, 1.0)
}

impl DB {
	/// The sidecar this box's recipe writes into, mapped for one question.
	pub fn vectors(&self, db_path: &str) -> Vectors {
		Vectors::open(db_path, self.vec_index(SIDECAR))
	}

	/// The folder each record sits in, as a path with `hosts/` stripped —
	/// the recipe's second line, and the one field the play room never
	/// gave a record. Built in one walk over the groups.
	pub fn places(&self) -> HashMap<&B3, String> {
		let mut out = HashMap::new();
		for g in self.groups().values() {
			let place = place_path(g);
			if place.is_empty() {
				continue;
			}
			for b3 in &g.members {
				out.insert(b3, place.clone());
			}
		}
		out
	}

	/// The query vector one seed becomes. `None` is the one honest
	/// absence here — a seed this box cannot resolve at all (an item it
	/// has never heard of), which a caller must report as "I couldn't
	/// ask" and never as an empty answer.
	pub fn seed_vector(&self, seed: &Seed, vecs: &Vectors) -> Option<Vec<f32>> {
		let zeroed = |v: Vec<f32>| Some(v).filter(|v| v.iter().any(|x| *x != 0.0));
		match seed {
			Seed::Word(w) => zeroed(embed(w)),
			Seed::Item(id) => {
				let (b3, f) = self.get(id).map(|f| (id.clone(), f)).or_else(|| {
					self
						.facts_iter()
						.find(|(_, f)| f.media == *id)
						.map(|(b3, f)| (b3.clone(), f))
				})?;
				vecs.get(&b3).or_else(|| {
					// Not swept yet: the half of its recipe that costs no
					// walk still points the same way, roughly
					let places = self.places();
					let place = places.get(&b3).map(String::as_str).unwrap_or_default();
					zeroed(embed(&record_text(&Evidence::of(f, place))))
				})
			},
			Seed::Place(path) => self
				.groups()
				.get(path.as_str())
				.and_then(|g| vecs.mean(g.members.iter()))
				// A folder nothing under it has been embedded from is
				// still a folder with a name: item 11's rule for a typed
				// word is the rule for a typed path too
				.or_else(|| zeroed(embed(&words(path)))),
		}
	}

	/// `near`'s members, scored by the cosine itself.
	///
	/// A record whose **name** carries every word of a `word` seed is a
	/// member whatever its cosine — that is the gate's half of item 11's
	/// "a thing whose name carries the word is that word" — and it scores
	/// from [`LITERAL_FLOOR`] *up*, never at it.
	///
	/// **A `near` clause reads its `threshold` and ignores the detent.**
	/// A detent is how sure the box is of a judgment; a cosine is a
	/// distance. The wire has one number and it cannot mean both — and
	/// `certain` (0.80) applied to a word seed, whose whole population
	/// lives under 0.3, would answer nothing at all and look like an
	/// empty corpus rather than a mismatched unit.
	///
	/// `loose` is the *order's* request ([`DB::closest`]): drop the cut
	/// and answer the whole tail, because the gate has already decided
	/// who is in.
	pub fn near_scored(
		&self,
		near: &Near,
		loose: bool,
		vecs: &Vectors,
	) -> BTreeMap<B3, f32> {
		let Some(q) = self.seed_vector(&near.seed, vecs) else {
			log::warn!("A `near` filter named a seed this box doesn't know; nothing answers.");
			return BTreeMap::new();
		};
		let cut = if loose { 0.0 } else { near.cut() };
		let asked: Vec<String> = match &near.seed {
			Seed::Word(w) => search::tokens(w),
			_ => Vec::new(),
		};
		let mut out = BTreeMap::new();
		for (b3, f) in self.facts_iter() {
			let close = vecs.get(b3).map_or(0.0, |v| cosine(&q, &v));
			let literal = !asked.is_empty() && asked.iter().all(|t| search::hits(&f.name, t));
			let score = if literal {
				lift(LITERAL_FLOOR, close)
			} else {
				close
			};
			if (literal || close >= cut) && score > 0.0 {
				out.insert(b3.clone(), score);
			}
		}
		out
	}
}

/// The path a group stands for, `hosts/` stripped. Empty for the two
/// provenances that have no path: a chain is a clock, and a drop's root
/// is a drop.
fn place_path(g: &Group) -> String {
	match &g.kind {
		Provenance::Dir { path } => path.strip_prefix("hosts/").unwrap_or(path).to_string(),
		Provenance::Drop { path, .. } => path.clone(),
		Provenance::Chain { .. } => String::new(),
	}
}

// ── the recipe, over the whole corpus ───────────────────────────────────

impl DB {
	/// Every record's recipe text, in one walk. What the embedding pass
	/// hashes and embeds, and the only place the corpus-wide inversions
	/// (label → members becomes member → labels, and the same for events
	/// and told words) are paid for.
	///
	/// `leased` answers the head of a document's own bytes for a hash, if
	/// the lease ever got them — [`crate::pass::leased_head`] is the one
	/// the pass passes in.
	pub fn recipes(&self, leased: impl Fn(&B3) -> Option<String>) -> BTreeMap<B3, String> {
		let places = self.places();
		// Only what the facets themselves show: a label the box half
		// believes is reachable by loosening a filter, but it has no
		// business steering the vector every other question is asked
		// against
		let mut labels = believed(self.labels());
		let mut events = believed(self.events());
		for (name, members) in self.rule_labels() {
			for b3 in members {
				labels.entry(b3).or_default().insert(name.as_str());
			}
		}
		// What people said rides wherever the pile does — a group-targeted
		// word covers the group's live members, the same rule `/search`
		// and `/resolve` read it by
		let groups = self.groups();
		let mut told: HashMap<&B3, Vec<&str>> = HashMap::new();
		for t in self.told().values() {
			let reach: Vec<&B3> = if !t.b3s.is_empty() {
				t.b3s.iter().collect()
			} else {
				t.group
					.as_deref()
					.and_then(|g| groups.get(g))
					.map(|g| g.members.iter().collect())
					.unwrap_or_default()
			};
			for b3 in reach {
				let said = told.entry(b3).or_default();
				said.push(&t.text);
				if let Some(l) = t.label.as_deref() {
					labels.entry(b3).or_default().insert(l);
				}
				if let Some(e) = t.event.as_deref() {
					events.entry(b3).or_default().insert(e);
				}
				if let Some(p) = t.person.as_deref() {
					said.push(p);
				}
			}
		}
		// The folder's own sentence, once per folder rather than once per
		// member: one judged directory may cover a thousand records
		let mut what: HashMap<&str, String> = HashMap::new();
		for (id, g) in groups {
			if let Some(w) = self.group_judgment(g).and_then(|(j, _)| j.what()) {
				what.insert(id.as_str(), w);
			}
		}
		let mut member_of: HashMap<&B3, &str> = HashMap::new();
		for (id, g) in groups {
			for b3 in &g.members {
				member_of.insert(b3, id.as_str());
			}
		}
		self
			.facts_iter()
			.map(|(b3, f)| {
				let lease = leased(b3).unwrap_or_default();
				let e = Evidence {
					name: &f.name,
					place: places.get(b3).map(String::as_str).unwrap_or_default(),
					kind: &f.kind,
					labels: labels
						.get(b3)
						.map(|s| s.iter().copied().collect())
						.unwrap_or_default(),
					events: events
						.get(b3)
						.map(|s| s.iter().copied().collect())
						.unwrap_or_default(),
					what: member_of
						.get(b3)
						.and_then(|id| what.get(id))
						.map(String::as_str)
						.unwrap_or_default(),
					caption: &f.caption,
					tagged: &f.tagged,
					told: told.get(b3).cloned().unwrap_or_default(),
					seen_text: &f.seen_text,
					heard: &f.heard,
					leased: &lease,
				};
				(b3.clone(), record_text(&e))
			})
			.collect()
	}
}

/// Member → the names it wears, at the floor the facets themselves show.
fn believed(from: &BTreeMap<String, BTreeMap<B3, f32>>) -> HashMap<&B3, BTreeSet<&str>> {
	let mut into: HashMap<&B3, BTreeSet<&str>> = HashMap::new();
	for (name, members) in from {
		for (b3, score) in members {
			if *score >= tier2::LABEL_FLOOR {
				into.entry(b3).or_default().insert(name.as_str());
			}
		}
	}
	into
}

// ── the anchors: a basis that never moves ───────────────────────────────

/// The ten anchors — a key and the phrase it *is*.
///
/// Item 10's hard constraint is that colour must come from a basis that
/// never moves, so `Music/` is the same colour on every box and a legend
/// printed once stays true. The doc assumed each box clusters its own
/// corpus and freezes the result, which is a persistence problem, a
/// migration problem and a "two boxes disagree" problem all at once.
///
/// With the model in the binary none of that is needed: `embed("music,
/// songs, albums and audio recordings")` is the same 256 floats on every
/// box, forever. The basis is ten strings in the source, embedded on
/// first use — identical everywhere by construction rather than by each
/// box clustering and hoping.
///
/// The keys are the play room's ten. The phrasings are chosen to be
/// *separated in this model's space*, which is a property of the model
/// and not of the words' meanings — see
/// `the_anchors_are_ten_and_not_one_wearing_ten_hats`, which prints the
/// pairwise matrix. Two anchors that sat at 0.9 to each other would be
/// one anchor wearing two hats.
pub const ANCHORS: [(&str, &str); 10] = [
	(
		"finances",
		"invoice receipt tax return bank statement payment due",
	),
	(
		"document",
		"letter report memo contract essay chapter manuscript",
	),
	(
		"code",
		"source code program script repository compiler function",
	),
	(
		"music",
		"song album track band lyrics guitar concert recording",
	),
	(
		"backups",
		"backup archive disk image restore snapshot old copy",
	),
	(
		"whatsapp",
		"chat message thread reply forwarded sticker voice note",
	),
	(
		"screenshots",
		"screenshot of a screen window menu button dialog cursor",
	),
	(
		"trips",
		"trip holiday flight hotel beach mountain sightseeing abroad",
	),
	(
		"camera",
		"photograph taken with a camera lens exposure shutter flash",
	),
	(
		"family",
		"family mother father grandmother children cousins birthday home",
	),
];

lazy_static! {
	/// The basis, embedded once per process. Ten embeds — microseconds,
	/// and never touched again.
	static ref BASIS: Vec<Vec<f32>> = ANCHORS.iter().map(|(_, p)| embed(p)).collect();
}

/// How sharply [`Placement::purity`] reads the gap between the best
/// anchor and the runner-up.
///
/// Part of the version contract: the cosines this model puts between a
/// record and an anchor phrase differ by hundredths, so a plain softmax
/// at temperature 1 would call every record equally mixed. At 0.05 a gap
/// of five hundredths is already a clear winner, and a record that sits
/// between two anchors comes out near zero — grey, which is real
/// information about a junk drawer.
pub const PURITY_TEMP: f32 = 0.05;

/// Which anchor a vector belongs to, and how much it belongs there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
	/// The nearest anchor's key — the renderer's hue.
	pub anchor: &'static str,
	/// The softmax gap to the runner-up, in `[0, 1]` — the renderer's
	/// chroma. **A mixed folder must come out grey rather than lying**:
	/// blending two anchor hues lands on a third anchor's hue, so what a
	/// renderer needs is this number, never a blend.
	pub purity: f32,
}

/// Where a bare **word** sits against the fixed basis — one
/// [`anchor_of`] over one [`embed`], and the only way a label slab can
/// wear a hue that means something.
///
/// A word is **embedded, never looked up** (item 11's query-side
/// lesson, the same rule [`DB::seed_vector`] follows for a word seed):
/// *grandma* has a direction whether or not this corpus ever wrote the
/// word down, which is exactly the miss a vocabulary lookup would
/// invent. A word this model has nothing for embeds to zeroes and comes
/// back `None` — absent, the way a record with no vector is absent,
/// never a colour nobody computed.
pub fn anchor_of_word(word: &str) -> Option<Placement> { anchor_of(&embed(word)) }

/// Where one vector sits against the fixed basis. `None` for a vector
/// with nothing to say — the zero vector is similar to nothing,
/// including itself, and has no colour rather than a wrong one.
pub fn anchor_of(v: &[f32]) -> Option<Placement> {
	if v.iter().all(|x| *x == 0.0) {
		return None;
	}
	let cs: Vec<f32> = BASIS.iter().map(|a| cosine(v, a)).collect();
	let top = cs.iter().copied().fold(f32::NEG_INFINITY, f32::max);
	if !top.is_finite() {
		return None;
	}
	let exps: Vec<f32> = cs.iter().map(|c| ((c - top) / PURITY_TEMP).exp()).collect();
	let sum: f32 = exps.iter().sum();
	let mut ranked: Vec<f32> = exps.iter().map(|e| e / sum).collect();
	let best = ranked
		.iter()
		.enumerate()
		.max_by(|a, b| a.1.total_cmp(b.1))
		.map(|(i, _)| i)?;
	let first = ranked[best];
	ranked[best] = f32::NEG_INFINITY;
	let second = ranked.iter().copied().fold(0f32, f32::max);
	Some(Placement {
		anchor: ANCHORS[best].0,
		purity: (first - second).clamp(0.0, 1.0),
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	/// **A word has an anchor, so a label slab can wear the basis.** One
	/// embed against the ten frozen phrases, and the five here land where
	/// a person would put them — at purities of 0.99 and up, which is the
	/// model saying it is not guessing.
	///
	/// *grandma* is the row that matters: this corpus never wrote the
	/// word down, and a vocabulary lookup would have read it as a total
	/// miss. A word is embedded, never looked up.
	#[test]
	fn a_bare_word_lands_on_the_fixed_basis() {
		for (word, anchor) in [
			("guitar", "music"),
			("invoice", "finances"),
			("grandma", "family"),
			("screenshot", "screenshots"),
			("beach", "trips"),
		] {
			let p = anchor_of_word(word).unwrap_or_else(|| panic!("{word} placed nowhere"));
			assert_eq!(p.anchor, anchor, "{word}");
			assert!((0.0..=1.0).contains(&p.purity), "{word}");
		}
		// A word the model can say nothing about is absent, not grey: the
		// same answer a record with no vector gets, and neither one is a
		// crash.
		assert_eq!(anchor_of_word(""), None, "no word is no colour");
		assert_eq!(
			anchor_of_word("\u{1f389}"),
			None,
			"and neither is a party popper"
		);
		// Nonsense a tokenizer *can* still break into pieces gets an
		// honest placement rather than an error — a rail must never take
		// the door down over one slab.
		let _ = anchor_of_word("zxqwvblorp");
	}

	#[test]
	fn a_name_becomes_the_words_inside_it() {
		assert_eq!(
			words("quarterly_report_2024.pdf"),
			"quarterly report 2024 pdf"
		);
		assert_eq!(words("MyVacationPics"), "my vacation pics");
		assert_eq!(words("HTTPServer.rs"), "http server rs");
		assert_eq!(words("IMG_20240704_HDR.jpg"), "img 20240704 hdr jpg");
		assert_eq!(words("track01.mp3"), "track01 mp3", "a digit is not a seam");
		assert_eq!(words("---"), "");
		assert_eq!(words("hosts/laptop/Documents"), "hosts laptop documents");
	}

	#[test]
	fn the_recipe_starts_with_what_differs_between_siblings() {
		let e = Evidence {
			name: "beach.jpg",
			place: "laptop/Pictures/Greece",
			kind: "image",
			heard: &"a ".repeat(4000),
			..Default::default()
		};
		let text = record_text(&e);
		assert!(text.starts_with("beach jpg\nbeach jpg\nlaptop pictures greece\nimage"));
		assert!(
			text.len() < 4000,
			"a half-hour transcript is capped, not pasted"
		);
	}

	/// Item 11's first lesson, as a test: the play scored a record as the
	/// mean of its labels' vectors, so every `camera` record was one
	/// point. Two records that share every label but differ in name and
	/// folder must not be.
	#[test]
	fn two_records_sharing_every_label_are_not_the_same_point() {
		let one = record_text(&Evidence {
			name: "IMG_2024_beach.jpg",
			place: "laptop/Pictures/Greece",
			kind: "image",
			labels: vec!["camera"],
			..Default::default()
		});
		let two = record_text(&Evidence {
			name: "receipt_scan_march.jpg",
			place: "laptop/Documents/Taxes",
			kind: "image",
			labels: vec!["camera"],
			..Default::default()
		});
		assert_ne!(one, two, "the recipes differ");
		let (a, b) = (embed(&one), embed(&two));
		let close = cosine(&a, &b);
		assert!(close < 0.95, "and so do the points: {close}");
		// …and the label they share still pulls them together at all
		assert!(close > 0.2, "not orthogonal either: {close}");
	}

	#[test]
	fn a_literal_hit_is_a_floor_and_can_rise_above_it() {
		assert_eq!(
			lift(LITERAL_FLOOR, 0.0),
			LITERAL_FLOOR,
			"the floor is the floor"
		);
		let (weak, strong) = (lift(LITERAL_FLOOR, 0.3), lift(LITERAL_FLOOR, 0.9));
		assert!(weak > LITERAL_FLOOR, "and never a ceiling: {weak}");
		assert!(
			strong > weak,
			"closeness still orders them: {strong} > {weak}"
		);
		assert!(strong <= 1.0);
		// The failure this exists to prevent: two literal hits tying at 1.0
		assert_ne!(weak, strong);
	}

	#[test]
	fn a_word_the_corpus_never_wrote_down_still_has_a_direction() {
		// Item 11's closing paragraph: the play resolved an ask against a
		// frozen vocabulary by prefix, so "grandma" — a word no file is
		// named — read as a total miss.
		let ask = embed("grandma");
		assert!(ask.iter().any(|x| *x != 0.0), "the ask embeds");
		let granny = embed(&record_text(&Evidence {
			name: "nana_and_the_kids.jpg",
			place: "phone/Pictures/Family",
			kind: "image",
			caption: "an older woman with two small children on a sofa",
			..Default::default()
		}));
		let build = embed(&record_text(&Evidence {
			name: "webpack.config.js",
			place: "laptop/src/app",
			kind: "code",
			..Default::default()
		}));
		let (hit, miss) = (cosine(&ask, &granny), cosine(&ask, &build));
		assert!(
			hit > miss,
			"the word never appears in either: {hit} vs {miss}"
		);
	}

	/// The measurement item 10 asks for, printed. Two anchors sitting at
	/// 0.9 to each other would be one anchor wearing two hats.
	#[test]
	fn the_anchors_are_ten_and_not_one_wearing_ten_hats() {
		let mut worst = (0f32, "", "");
		println!(
			"        {}",
			ANCHORS
				.iter()
				.map(|(k, _)| format!("{k:>7.7}"))
				.collect::<Vec<_>>()
				.join(" ")
		);
		for (i, (a, _)) in ANCHORS.iter().enumerate() {
			let row: Vec<String> = ANCHORS
				.iter()
				.enumerate()
				.map(|(j, _)| format!("{:>7.3}", cosine(&BASIS[i], &BASIS[j])))
				.collect();
			println!("{a:>11.11} {}", row.join(" "));
			for (j, (b, _)) in ANCHORS.iter().enumerate() {
				if i < j {
					let c = cosine(&BASIS[i], &BASIS[j]);
					if c > worst.0 {
						worst = (c, a, b);
					}
				}
			}
		}
		println!("worst pair: {} / {} at {:.3}", worst.1, worst.2, worst.0);
		assert!(
			worst.0 < 0.75,
			"{} and {} are one anchor wearing two hats ({:.3})",
			worst.1,
			worst.2,
			worst.0
		);
	}

	#[test]
	fn a_mixed_folder_comes_out_grey_rather_than_lying() {
		let pure = embed("bank statement for march, transactions and balance");
		let p = anchor_of(&pure).unwrap();
		assert_eq!(p.anchor, "finances");
		println!("pure finances: {p:?}");
		// A junk drawer: the mean of two anchors is between them, and
		// belongs to neither
		let mixed: Vec<f32> = BASIS[0]
			.iter()
			.zip(&BASIS[3])
			.map(|(a, b)| (a + b) / 2.0)
			.collect();
		let m = anchor_of(&mixed).unwrap();
		println!("half finances half music: {m:?}");
		assert!(
			m.purity < p.purity,
			"a mixed point is less pure than a pure one: {} vs {}",
			m.purity,
			p.purity
		);
		assert_eq!(anchor_of(&embed("")), None, "nothing to say has no colour");
	}
	// ── the fixtures the thresholds are measured against ────────────────

	/// One fixture record. Two rows sharing a **subject** are the same
	/// document, exported twice; two rows sharing a **topic** are
	/// siblings — different documents about the same thing. Everything
	/// else is a stranger, and the three thresholds here are exactly the
	/// three places those populations part.
	struct Row {
		what: &'static str,
		subject: &'static str,
		topic: &'static str,
		e: Evidence<'static>,
	}

	fn rec(
		name: &'static str,
		place: &'static str,
		kind: &'static str,
	) -> Evidence<'static> {
		Evidence {
			name,
			place,
			kind,
			..Default::default()
		}
	}

	fn point(e: &Evidence) -> Vec<f32> { embed(&record_text(e)) }

	/// A paragraph a document might open with — long enough that the
	/// lease's head is what dominates the vector, the way it does in a
	/// real corpus.
	const ACME: &str = "Invoice 0342. Acme Supply Co, 14 Mill Lane. Billed \
		to Rosa Ferrer. Three pallets of kraft board, delivered 4 March \
		2024. Subtotal 1,240.00. VAT at 21 percent, 260.40. Total due \
		1,500.40, payable within thirty days to account ES91 2100 0418.";
	const GLOBEX: &str = "Invoice 0917. Globex Fabrication, Unit 7 Harbour \
		Road. Billed to Rosa Ferrer. One reconditioned lathe motor and two \
		days of fitting, delivered 19 July 2024. Subtotal 3,980.00. VAT at \
		21 percent, 835.80. Total due 4,815.80, payable within sixty days.";
	const STATEMENT: &str = "Statement of account for March 2024. Opening \
		balance 2,411.09. Card payment, groceries. Standing order, rent. \
		Direct debit, electricity. Closing balance 1,088.65.";
	const SPEC_DRAFT: &str = "Draft. The sweep walks the tree once and \
		writes one row per content hash. A row is a fact about bytes and \
		never a judgment about them; the librarian derives meaning from \
		the rows and holds no pen over the files themselves.";
	const SPEC_FINAL: &str = "Final. The sweep walks the tree once and \
		writes one row per content hash. A row is a fact about bytes and \
		never a judgment about them; the librarian derives meaning from \
		the rows and holds no pen over the files themselves.";
	const MEETING: &str = "Standup, 12 March. Rosa is picking up the tree \
		walk; the settle window stays at six hours until somebody \
		complains. We agreed not to ship the counts door until one request \
		can answer a whole rail. Next up: the byte lease cap.";
	const CH1: &str = "Chapter one. The house on Calle Mayor had been empty \
		for two winters when the letter came, and my mother read it twice \
		at the kitchen table before she said anything at all to us.";
	const CH2: &str = "Chapter two. We drove down in August with the \
		windows open and the radio losing its station somewhere past \
		Teruel, and my father would not stop for lunch until we had seen \
		the roof.";
	const PARSER: &str = "pub fn parse(tokens: &[Token]) -> Result<Ast, \
		ParseError> { let mut cursor = Cursor::new(tokens); let expr = \
		expression(&mut cursor)?; cursor.expect(Token::Eof)?; Ok(expr) }";
	const LEXER: &str = "pub fn lex(src: &str) -> Vec<Token> { let mut out \
		= Vec::new(); for (i, c) in src.char_indices() { if c.is_numeric() \
		{ out.push(Token::Number(number(src, i))); } } out }";

	/// The corpus every threshold below is measured against: five
	/// documents exported twice, their same-topic siblings, and enough
	/// strangers that "not near" means something.
	fn fixture() -> Vec<Row> {
		let money = |name, place, head| Row {
			what: name,
			subject: name,
			topic: "money",
			e: Evidence {
				leased: head,
				labels: vec!["finances"],
				..rec(name, place, "document")
			},
		};
		vec![
			Row {
				what: "the acme invoice",
				subject: "acme",
				topic: "money",
				e: Evidence {
					leased: ACME,
					labels: vec!["finances"],
					..rec(
						"invoice_acme_0342.pdf",
						"laptop/Documents/Finances",
						"document",
					)
				},
			},
			Row {
				what: "the acme invoice, rescanned into Downloads",
				subject: "acme",
				topic: "money",
				e: Evidence {
					leased: ACME,
					labels: vec!["finances"],
					..rec("acme-invoice-scan.pdf", "laptop/Downloads", "document")
				},
			},
			money(
				"invoice_globex_0917.pdf",
				"laptop/Documents/Finances",
				GLOBEX,
			),
			money(
				"statement_2024_03.pdf",
				"laptop/Documents/Finances",
				STATEMENT,
			),
			Row {
				what: "the spec",
				subject: "spec",
				topic: "talebox",
				e: Evidence {
					leased: SPEC_DRAFT,
					..rec("spec_v1.txt", "laptop/Documents/talebox", "text")
				},
			},
			Row {
				what: "the spec, header gone Draft -> Final",
				subject: "spec",
				topic: "talebox",
				e: Evidence {
					leased: SPEC_FINAL,
					..rec("specification.txt", "laptop/Documents/talebox", "text")
				},
			},
			Row {
				what: "march notes",
				subject: "notes",
				topic: "talebox",
				e: Evidence {
					leased: MEETING,
					..rec("meeting_notes_march.txt", "laptop/Documents", "text")
				},
			},
			Row {
				what: "march notes, renamed off a phone",
				subject: "notes",
				topic: "talebox",
				e: Evidence {
					leased: MEETING,
					..rec("notes-2024-03.md", "phone/Download", "text")
				},
			},
			Row {
				what: "the beach photo",
				subject: "beach",
				topic: "greece",
				e: Evidence {
					caption: "a beach at sunset with two folded umbrellas",
					labels: vec!["camera"],
					..rec("IMG_4021.JPG", "phone/DCIM/Camera", "image")
				},
			},
			Row {
				what: "the beach photo, exported off the roll",
				subject: "beach",
				topic: "greece",
				e: Evidence {
					caption: "a beach at sunset with two folded umbrellas",
					labels: vec!["camera"],
					..rec(
						"greece-sunset-export.jpg",
						"laptop/Pictures/Greece",
						"image",
					)
				},
			},
			Row {
				what: "the taverna photo",
				subject: "taverna",
				topic: "greece",
				e: Evidence {
					caption: "a taverna table with plates of fish and a carafe",
					labels: vec!["camera"],
					..rec("IMG_4088.JPG", "phone/DCIM/Camera", "image")
				},
			},
			Row {
				what: "the parser",
				subject: "parser",
				topic: "lanli",
				e: Evidence {
					leased: PARSER,
					..rec("parser.rs", "laptop/src/talebox/lanli", "code")
				},
			},
			Row {
				what: "the parser, copied and shelved",
				subject: "parser",
				topic: "lanli",
				e: Evidence {
					leased: PARSER,
					..rec("parse-old.rs.bak", "laptop/Downloads", "code")
				},
			},
			Row {
				what: "the lexer",
				subject: "lexer",
				topic: "lanli",
				e: Evidence {
					leased: LEXER,
					..rec("lexer.rs", "laptop/src/talebox/lanli", "code")
				},
			},
			Row {
				what: "chapter one",
				subject: "ch1",
				topic: "novel",
				e: Evidence {
					leased: CH1,
					..rec("chapter_01.txt", "laptop/Documents/novel", "text")
				},
			},
			Row {
				what: "chapter two",
				subject: "ch2",
				topic: "novel",
				e: Evidence {
					leased: CH2,
					..rec("chapter_02.txt", "laptop/Documents/novel", "text")
				},
			},
			Row {
				what: "the first track",
				subject: "intro",
				topic: "sessions",
				e: Evidence {
					tagged: "Intro — The Long Road — Sessions",
					..rec("01 - Intro.mp3", "laptop/Music/Sessions", "audio")
				},
			},
			Row {
				what: "the second track",
				subject: "long road",
				topic: "sessions",
				e: Evidence {
					tagged: "The Long Road — The Long Road — Sessions",
					..rec("02 - The Long Road.mp3", "laptop/Music/Sessions", "audio")
				},
			},
		]
	}

	/// Every pair of the fixture, sorted into the three populations.
	fn populations() -> (Vec<(f32, String)>, Vec<(f32, String)>, Vec<(f32, String)>) {
		let rows = fixture();
		let pts: Vec<Vec<f32>> = rows.iter().map(|r| point(&r.e)).collect();
		let (mut twins, mut siblings, mut strangers) = (vec![], vec![], vec![]);
		for i in 0..rows.len() {
			for j in i + 1..rows.len() {
				let c = cosine(&pts[i], &pts[j]);
				let why = format!("{} / {}", rows[i].what, rows[j].what);
				if rows[i].subject == rows[j].subject {
					twins.push((c, why));
				} else if rows[i].topic == rows[j].topic {
					siblings.push((c, why));
				} else {
					strangers.push((c, why));
				}
			}
		}
		let by_score = |a: &(f32, String), b: &(f32, String)| b.0.total_cmp(&a.0);
		twins.sort_by(by_score);
		siblings.sort_by(by_score);
		strangers.sort_by(by_score);
		(twins, siblings, strangers)
	}

	fn show(name: &str, rows: &[(f32, String)]) {
		println!("{name}:");
		for (c, why) in rows {
			println!("  {c:.3}  {why}");
		}
	}

	/// `docs/smuni.md`, seam 4's own gate: **the threshold is measured,
	/// never guessed.** Static embeddings score differently from the
	/// MiniLM `smuni::clusters`' 0.92 was tuned against, and a number
	/// picked to make a test pass would be a mislabelled contact sheet
	/// nobody could see coming.
	#[test]
	fn re_exports_separate_from_the_same_topic() {
		let (twins, siblings, _) = populations();
		show("the same document, exported again", &twins);
		show("merely the same topic", &siblings);
		let highest_sibling = siblings[0].0;
		let folded: Vec<&(f32, String)> = twins
			.iter()
			.filter(|(c, _)| *c >= NEAR_DUP_COSINE)
			.collect();
		println!(
			"gap: {highest_sibling:.3} .. {:.3}   folds {} of {} \
			 (NEAR_DUP_COSINE = {NEAR_DUP_COSINE})",
			folded.last().map(|(c, _)| *c).unwrap_or(f32::NAN),
			folded.len(),
			twins.len()
		);
		// The failure that matters: two different documents folded into one
		// row and one look. Nothing merely on a topic may ever reach it.
		for (c, why) in &siblings {
			assert!(
				*c < NEAR_DUP_COSINE,
				"{why} would fold at {c:.3} — a mislabelled contact sheet"
			);
		}
		// And the rung is worth having: most re-exports do fold, and every
		// one that doesn't changed its name *and* its folder while carrying
		// almost no read content — the dHash rung catches the photo for
		// free, and a rename plus a move, of text, is an honest miss.
		assert!(
			folded.len() * 2 > twins.len(),
			"only {} of {} re-exports fold — the rung isn't earning its scan",
			folded.len(),
			twins.len()
		);
		let lowest_folded = folded.last().map(|(c, _)| *c).unwrap();
		assert!(
			lowest_folded > highest_sibling,
			"the populations overlap at {highest_sibling:.3} .. {lowest_folded:.3} — \
			 a finding, not a number to tune"
		);
	}

	/// [`NEAR_LIKE`]'s own measurement: an item seed reaches every
	/// re-export of itself, and stops before the strangers.
	///
	/// The siblings — different documents about the same thing — are
	/// printed rather than asserted whole, because one of them honestly
	/// does not clear: two photos of one afternoon, once one of them has
	/// been exported into a different folder under a different name,
	/// share only a kind and a label, and the recipe carries what differs
	/// between siblings by design. That is the same trade item 11 asks
	/// for, seen from the other end.
	#[test]
	fn an_item_seed_reaches_its_own_and_stops_before_the_rest() {
		let (twins, siblings, strangers) = populations();
		show("the same document", &twins);
		show("the same subject", &siblings);
		show(
			"strangers, strongest first",
			&strangers[..4.min(strangers.len())],
		);
		let reached = siblings.iter().filter(|(c, _)| *c >= NEAR_LIKE).count();
		println!(
			"gap: {:.3} .. {:.3}  ({reached} of {} siblings reached; \
			 NEAR_LIKE = {NEAR_LIKE})",
			strangers[0].0,
			twins.last().map(|(c, _)| *c).unwrap(),
			siblings.len()
		);
		for (c, why) in &twins {
			assert!(
				*c >= NEAR_LIKE,
				"{why} is only {c:.3} — a seed can't reach it"
			);
		}
		assert!(
			strangers[0].0 < NEAR_LIKE,
			"{} at {:.3} is not near anything",
			strangers[0].1,
			strangers[0].0
		);
		// A soft measure, and named as one: the seed reaches most of what
		// is about the same thing. The ones it doesn't are printed above —
		// a spec and the standup notes that discuss it are one project and
		// two very different pieces of writing, and the model is not wrong
		// to put them 0.52 apart.
		assert!(
			reached * 2 > siblings.len(),
			"only {reached} of {} siblings reached",
			siblings.len()
		);
	}

	/// [`NEAR_WORD`]'s own measurement, and item 11's closing paragraph as
	/// a property: **none of these words appears anywhere in the corpus**,
	/// and each still reaches its own corner of it. A frozen vocabulary
	/// resolved by prefix — what the play room did — answers every one of
	/// them with nothing.
	///
	/// It also records the finding that shaped [`NEAR_WORD`]: for a
	/// one-token seed the absolute cosines of four different words do
	/// **not** share a clean cut. "guitar" wants a floor above 0.170 to
	/// keep a taverna photo out; "grandma" wants one at or below 0.131 to
	/// keep a chapter in. There is no number in both. So the gate is a
	/// coarse floor that never loses a wanted record, and the *rank* is
	/// the real answer — item 11's second lesson, arrived at from the
	/// data rather than the doc.
	#[test]
	fn a_word_reaches_its_own_corner_of_the_corpus() {
		let rows = fixture();
		let pts: Vec<(&str, Vec<f32>)> = rows.iter().map(|r| (r.what, point(&r.e))).collect();
		for (word, want) in [
			("money", vec![
				"the acme invoice",
				"the acme invoice, rescanned into Downloads",
				"invoice_globex_0917.pdf",
				"statement_2024_03.pdf",
			]),
			("grandma", vec!["chapter one"]),
			("programming", vec![
				"the parser",
				"the parser, copied and shelved",
				"the lexer",
			]),
			("guitar", vec!["the first track", "the second track"]),
		] {
			assert!(
				rows
					.iter()
					.all(|r| !record_text(&r.e).to_lowercase().contains(word)),
				"the fixture leaked {word:?} into the corpus"
			);
			let q = embed(word);
			let mut ranked: Vec<(f32, &str)> =
				pts.iter().map(|(n, v)| (cosine(&q, v), *n)).collect();
			ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
			println!("near {word:?}:");
			for (c, n) in &ranked {
				println!("  {c:.3}  {n}");
			}
			let worst_wanted = ranked
				.iter()
				.filter(|(_, n)| want.contains(n))
				.map(|(c, _)| *c)
				.fold(f32::INFINITY, f32::min);
			let best_unwanted = ranked
				.iter()
				.filter(|(_, n)| !want.contains(n))
				.map(|(c, _)| *c)
				.fold(f32::NEG_INFINITY, f32::max);
			let over = ranked.iter().filter(|(c, _)| *c >= NEAR_WORD).count();
			println!(
				"  wanted down to {worst_wanted:.3}, unwanted up to \
				 {best_unwanted:.3}; {over} of {} clear NEAR_WORD = {NEAR_WORD}",
				ranked.len()
			);
			// The rank is the promise: everything the word means comes
			// before everything it doesn't.
			assert!(
				worst_wanted > best_unwanted,
				"{word:?} doesn't rank: wanted down to {worst_wanted:.3}, \
				 unwanted up to {best_unwanted:.3}"
			);
			// The gate is the weaker promise, and only one direction of it:
			// nothing a person meant is ever cut off.
			assert!(
				NEAR_WORD <= worst_wanted,
				"NEAR_WORD = {NEAR_WORD} loses a record {word:?} means \
				 ({worst_wanted:.3})"
			);
			// …and it is still a gate: most of the corpus stays out.
			assert!(
				over * 2 < ranked.len(),
				"{over} of {} answered {word:?} — that is not a filter",
				ranked.len()
			);
		}
	}

	/// What a full sweep of a corpus costs, printed rather than asserted:
	/// a wall clock is not a promise. Measured on this machine, one core,
	/// with the whole recipe (a name, a folder, labels and a 1 KiB leased
	/// head — some 1,300 characters a record, far more than a bare
	/// sentence): **33,498 a second in release, 1,992 in debug**, so a
	/// 50,000-record library embeds in about 1.5 seconds. That is the
	/// number [`embed_pass`](crate::pass) has no budget on the strength
	/// of.
	#[test]
	fn a_whole_corpus_embeds_in_one_go() {
		let n = 2_000;
		let texts: Vec<String> = (0..n)
			.map(|i| {
				record_text(&Evidence {
					leased: if i % 3 == 0 { ACME } else { CH1 },
					labels: vec!["finances"],
					name: Box::leak(format!("invoice_{i:05}_march.pdf").into_boxed_str()),
					place: "laptop/Documents/Finances",
					kind: "document",
					..Default::default()
				})
			})
			.collect();
		let start = std::time::Instant::now();
		let mut sink = 0f32;
		for t in &texts {
			sink += embed(t)[0];
		}
		let took = start.elapsed();
		let per_sec = n as f64 / took.as_secs_f64();
		println!(
			"{n} records in {took:?} — {per_sec:.0} texts/s ({}); 50,000 would take \
			 {:.1}s at this rate",
			if cfg!(debug_assertions) {
				"debug"
			} else {
				"release"
			},
			50_000.0 / per_sec
		);
		assert!(sink.is_finite());
	}

	// ── the filter, through the DB ──────────────────────────────────────

	/// The fixture as a box: one fact per row, and every vector held in
	/// memory the way the sidecar would hand them over.
	fn boxed() -> (DB, Vectors) {
		let rows = fixture();
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		for (i, r) in rows.iter().enumerate() {
			facts.insert(format!("{i:02x}").repeat(32), Facts {
				kind: r.e.kind.into(),
				name: r.e.name.into(),
				media: format!("id_{i}"),
				owners: ["anna".to_string()].into(),
				caption: r.e.caption.into(),
				..Default::default()
			});
		}
		db.replace_facts(facts);
		let held: BTreeMap<B3, Vec<f32>> = db
			.facts_iter()
			.map(|(b3, _)| b3.clone())
			.zip(rows.iter().map(|r| point(&r.e)))
			.collect();
		(db, Vectors::held(held))
	}

	fn named(db: &DB, media: &str) -> String {
		db.facts_iter()
			.find(|(_, f)| f.media == media)
			.map(|(_, f)| f.name.clone())
			.unwrap_or_default()
	}

	fn answers(db: &DB, near: &Near, vecs: &Vectors) -> Vec<(String, f32)> {
		let mut out: Vec<(String, f32)> = db
			.near_scored(near, false, vecs)
			.into_iter()
			.filter_map(|(b3, s)| db.get(&b3).map(|f| (f.name.clone(), s)))
			.collect();
		out.sort_by(|a, b| b.1.total_cmp(&a.1));
		out
	}

	/// Item 10's whole reason for existing, through the real door: a word
	/// the corpus never wrote down still finds the records it means.
	#[test]
	fn a_near_by_word_finds_a_record_whose_text_never_says_it() {
		let (db, vecs) = boxed();
		let seed = Near {
			seed: Seed::Word("money".into()),
			threshold: None,
		};
		let hits = answers(&db, &seed, &vecs);
		println!("{hits:?}");
		assert!(
			db.facts_iter()
				.all(|(_, f)| !f.name.to_lowercase().contains("money")),
			"no record is named for it"
		);
		let names: Vec<&str> = hits.iter().map(|(n, _)| n.as_str()).collect();
		assert!(names.contains(&"invoice_acme_0342.pdf"), "{names:?}");
		assert!(names.contains(&"statement_2024_03.pdf"), "{names:?}");
		assert!(!names.contains(&"01 - Intro.mp3"), "{names:?}");
	}

	#[test]
	fn a_near_by_item_finds_its_own_re_export() {
		let (db, vecs) = boxed();
		let me = db
			.facts_iter()
			.find(|(_, f)| f.name == "invoice_acme_0342.pdf")
			.map(|(_, f)| f.media.clone())
			.unwrap();
		let hits = answers(
			&db,
			&Near {
				seed: Seed::Item(me.clone()),
				threshold: None,
			},
			&vecs,
		);
		let names: Vec<&str> = hits.iter().map(|(n, _)| n.as_str()).collect();
		println!("{me} ({}) -> {names:?}", named(&db, &me));
		assert!(names.contains(&"acme-invoice-scan.pdf"), "{names:?}");
		assert!(!names.contains(&"01 - Intro.mp3"), "{names:?}");
	}

	/// Item 11's third lesson through the door: the name carries the word,
	/// so the record is in whatever its cosine — and its score still rises
	/// with how close it actually is, rather than pinning at 1.0 and
	/// flattening the top of the list into a tie.
	#[test]
	fn a_literal_hit_is_in_at_a_floor_and_still_orders() {
		let (db, vecs) = boxed();
		let hits = answers(
			&db,
			&Near {
				seed: Seed::Word("invoice".into()),
				threshold: None,
			},
			&vecs,
		);
		println!("{hits:?}");
		let literal: Vec<&(String, f32)> = hits
			.iter()
			.filter(|(n, _)| n.to_lowercase().contains("invoice"))
			.collect();
		assert_eq!(literal.len(), 3, "three records are named for it");
		for (name, score) in &literal {
			assert!(
				*score > LITERAL_FLOOR,
				"{name} sits at the floor exactly ({score})"
			);
			assert!(*score <= 1.0);
		}
		assert_ne!(
			literal[0].1, literal[2].1,
			"two literal hits must not tie — that is the observed failure"
		);
	}

	/// **No door answers 0 where the truth is "I couldn't ask."** A seed
	/// this box has never heard of answers nothing *and says so in the
	/// log*; the caller reports `complete: false`, never an empty view.
	#[test]
	fn a_seed_this_box_doesnt_know_resolves_to_nothing() {
		let (db, vecs) = boxed();
		assert_eq!(db.seed_vector(&Seed::Item("nope".into()), &vecs), None);
		assert!(
			db.near_scored(
				&Near {
					seed: Seed::Item("nope".into()),
					threshold: None
				},
				false,
				&vecs
			)
			.is_empty()
		);
		// A word with nothing to say is the same answer, honestly reached
		assert_eq!(db.seed_vector(&Seed::Word("\u{1f389}".into()), &vecs), None);
		// …but a place nothing has been embedded under still has a name
		assert!(
			db.seed_vector(&Seed::Place("laptop/Music".into()), &vecs)
				.is_some()
		);
	}

	#[test]
	fn a_stale_recipe_re_derives_and_a_fresh_one_doesnt() {
		// One row's worth of floats on disk, which is what the map below
		// claims — the queue asks the file, not just the map.
		const ROW: u64 = 512;
		let (db, _) = boxed();
		let recipes = db.recipes(|_| None);
		assert_eq!(
			db.unvectored(SIDECAR, &recipes, 0).len(),
			recipes.len(),
			"nothing embedded yet"
		);
		let mut db = db;
		let (b3, text) = recipes
			.iter()
			.next()
			.map(|(a, b)| (a.clone(), b.clone()))
			.unwrap();
		db.add_vector(SIDECAR, 256, b3.clone(), 0, Some(stamp(&text)))
			.unwrap();
		let recipes = db.recipes(|_| None);
		assert_eq!(
			db.unvectored(SIDECAR, &recipes, ROW).len(),
			recipes.len() - 1,
			"the stamped one is done"
		);
		// A leased head is new evidence, and the stamp says so
		let recipes = db.recipes(|h| (*h == b3).then(|| "a whole new paragraph".into()));
		assert_eq!(
			db.unvectored(SIDECAR, &recipes, ROW).len(),
			recipes.len(),
			"…until its evidence changes"
		);
	}

	/// **Losing the floats is a rebuild, never a loss** (`smuni::vectors`).
	/// The offset map rides the savefile; the floats are a file beside it
	/// that nothing backs up. A savefile restored without its sidecar — or
	/// a row cut short by a crash mid-append — leaves an offset addressing
	/// bytes that aren't there, and the stamp still saying the vector
	/// stands. That read as "done" and the record was never embedded
	/// again: unfindable, forever, with nothing said.
	#[test]
	fn a_sidecar_that_no_longer_reaches_is_embedded_again() {
		let (mut db, _) = boxed();
		let recipes = db.recipes(|_| None);
		for (b3, text) in &recipes {
			let offset = db
				.vec_index(SIDECAR)
				.map(|v| v.offsets.len() as u64 * 512)
				.unwrap_or(0);
			db.add_vector(SIDECAR, 256, b3.clone(), offset, Some(stamp(text)))
				.unwrap();
		}
		let whole = recipes.len() as u64 * 512;
		assert!(
			db.unvectored(SIDECAR, &recipes, whole).is_empty(),
			"every vector stands while the floats are all there"
		);
		// The last row, cut short by a crash mid-append
		assert_eq!(
			db.unvectored(SIDECAR, &recipes, whole - 1).len(),
			1,
			"the one row the file no longer holds"
		);
		// …and a sidecar that never arrived beside its savefile
		assert_eq!(
			db.unvectored(SIDECAR, &recipes, 0).len(),
			recipes.len(),
			"a savefile restored without its floats rebuilds them all"
		);
	}
}
