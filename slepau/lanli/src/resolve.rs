//! `POST /resolve` and `POST /members` — the doors kurji's views ask
//! meaning through: kurji's `Filter` enum splits membership into what
//! media resolves over facts it owns (kind, date range, arrival, batch,
//! machine) and what **lanli** resolves because it owns meaning — label,
//! person, event, free text, and the **shelf** a judgment put a pile on.
//! These doors answer that half, from the index and `told` alone, scoped
//! to the asker exactly like `/search` and `/about`. **They never call a
//! model** — on the render path, asked on every keystroke of a filter
//! edit, that would be the one unforgivable cost.
//!
//! **Every answer here is a score, not a yes** (`docs/kurji.md`, item 8).
//! A rule fired and a person's word are 1.0; a placard is worth the
//! confidence it carried, weaker the further down a tree it was
//! inherited. A clause that names no `min` floors at
//! [`judge::LABEL_FLOOR`] — exactly the gate the facets have always shown
//! — and a looser one reaches the half the index used to throw away.
//! Where two things must both hold, the answer is worth its weakest half:
//! min of max.
//!
//! Filters in one `/resolve` request combine by **AND** (every one must
//! hold) — the job a view's `all_of` group needs in one call. `/members`
//! is the same question un-ANDed: one scored set per filter, in request
//! order, never merged, so a rail of sixty chips costs one request
//! instead of sixty (`docs/kurji.md`, item 6).
//!
//! Answers **media ids**, not b3s: `Facts::media` is already the
//! denormalized route to the bytes, and kurji's own carve-out
//! (`CursorQuery::ids`, `slepau/kurji/src/socket.rs`) is keyed by media
//! id — the same shape `/search`'s existing precedent hands the web, so
//! the caller plugs the answer straight into the door it already has.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
	db::{B3, DB},
	judge::{LABEL_FLOOR, Shelf},
	near::{Near, Vectors, anchor_of},
	search,
};

/// What a person's own word is worth, and a rule's: nothing in the box is
/// more certain than either (`docs/kurji.md`, item 8's score sources).
pub const TOLD_SCORE: f32 = 1.0;

/// The widest detent's floor — `maybe`, `docs/kurji.md` item 8's table.
/// What [`DB::closest`] answers at, because the gate has already removed
/// everything below and the tail is precisely what an order is for.
pub const WIDEST: f32 = 0.01;

/// One clause. The shape lets a caller pack more than one kind of hint
/// into a single object, though the contract's own examples send one
/// key each — whatever is `Some` is ANDed in.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Filter {
	pub label: Option<String>,
	pub person: Option<String>,
	pub event: Option<String>,
	pub text: Option<String>,
	/// Where the librarian put this pile: `keep`, `tuck` or `system`
	/// (`crate::judge::Shelf`). A judgment, so it resolves here and not in
	/// kurji — "keep the build output out of this view" is the plainest
	/// thing a person asks a view, and until this there was no way to say
	/// it (`docs/kurji.md`, item 3).
	pub shelf: Option<String>,
	/// "Like this" (`docs/kurji.md`, item 10): everything close to a seed,
	/// which is an item, a word, or a whole place. The only filter type
	/// that doesn't ask a person to remember what their folders are
	/// called, and — since the embedder is vendored — the only one that
	/// needed a model and no longer does.
	pub near: Option<Near>,
	/// The weakest score this clause will answer with, in `(0.0, 1.0]`.
	/// Absent floors at [`judge::LABEL_FLOOR`] — the gate the index has
	/// always shown, so a caller that names no `min` gets exactly today's
	/// answer. kurji spells the three detents a person sees
	/// (certain · likely · maybe) and sends the floor; the number never
	/// reaches a screen.
	///
	/// **A `near` clause does not read it** — a detent is a confidence in
	/// a judgment and a cosine is a distance, and one float cannot mean
	/// both. `near` reads its own `threshold` ([`Near::cut`]).
	pub min: Option<f32>,
}

impl Filter {
	/// The floor this clause answers at.
	fn floor(&self) -> f32 {
		self
			.min
			.unwrap_or(LABEL_FLOOR)
			.clamp(f32::MIN_POSITIVE, 1.0)
	}
}

/// Keeps the strongest of two claims about the same content.
fn best(into: &mut BTreeMap<B3, f32>, b3: &B3, score: f32) {
	let slot = into.entry(*b3).or_insert(score);
	*slot = slot.max(score);
}

/// A rendered facet's members, floored, with every content a person's
/// own word puts under the same name laid over them at [`TOLD_SCORE`]:
/// a word counts before the next pass ever re-renders the index
/// (`docs/lanli.md`'s Corrections, "the next render agrees with it"), so
/// no floor cuts one. The one composition behind label, person and event
/// alike — and behind [`DB::marks`] and [`DB::vocabulary`], which ask it
/// for every word the box knows off a single inversion of the told table.
fn told_over(
	mut rendered: BTreeMap<B3, f32>,
	floor: f32,
	told: Option<&BTreeSet<B3>>,
) -> BTreeMap<B3, f32> {
	rendered.retain(|_, score| *score >= floor);
	for b3 in told.into_iter().flatten() {
		best(&mut rendered, b3, TOLD_SCORE);
	}
	rendered
}

/// **The gate.** The weaker of two answers wins where both must hold —
/// min of max (`docs/kurji.md`, item 8): within one kind of thing the
/// best score answers, across kinds the weakest link is what the whole
/// answer is worth.
///
/// This is the *membership* rule and only the membership rule. It is the
/// wrong rank — it pins the score to the coarsest signal in the question
/// and cannot tell a thing that answers three words strongly from one
/// that barely clears each (`docs/kurji.md`, item 11's second lesson).
/// [`rank_scores`] is the other number. **Same inputs, two reducers, and
/// only the second one may move the grid** — do not collapse them.
pub fn gate_scores(a: &BTreeMap<B3, f32>, b: &BTreeMap<B3, f32>) -> BTreeMap<B3, f32> {
	a.iter()
		.filter_map(|(b3, x)| b.get(b3).map(|y| (*b3, x.min(*y))))
		.collect()
}

/// **The order.** The weighted mean across signals: a record that answers
/// three clauses strongly outranks one that barely clears each, which is
/// exactly what [`gate_scores`] cannot say.
///
/// A record missing from a set contributes nothing *and still divides by
/// that signal* — answering one word out of three is worth a third of
/// answering all three. Never a gate: a rank over the union of the
/// clauses says how close things are, never which of them are in.
pub fn rank_scores(sets: &[BTreeMap<B3, f32>]) -> BTreeMap<B3, f32> {
	let n = sets.len().max(1) as f32;
	let mut out: BTreeMap<B3, f32> = BTreeMap::new();
	for set in sets {
		for (b3, score) in set {
			*out.entry(*b3).or_insert(0.0) += score / n;
		}
	}
	out
}

/// One word of `GET /marks` — everything the box believes wears `word`,
/// as `[media id, score, told]` rows, strongest first.
#[derive(Serialize, Debug)]
pub struct MarkWord {
	pub word: String,
	/// `label`, `person`, `event` or `shelf`.
	pub kind: &'static str,
	pub marks: Vec<(String, f32, bool)>,
}

/// The whole `GET /marks` answer — the librarian's half of the room's
/// snapshot (`docs/room.md` §2).
#[derive(Serialize, Debug)]
pub struct Marks {
	pub words: Vec<MarkWord>,
	/// `[media id, anchor key, purity]` for every owned record with a
	/// vector — `POST /colours`' records computation, every owned id in
	/// one pass. No vector is no row: "not swept", never "no colour".
	pub colours: Vec<(String, &'static str, f32)>,
	/// Where a page stopped, as `"<kind>/<word>"` — what the next call
	/// passes as `after` ([`DB::marks_after`]). **Absent when the answer
	/// is whole**, which is every answer the door asks for today, so the
	/// shape on the wire is the one the room already reads.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub next: Option<String>,
}

/// Every word people have named outright, and what each one reaches:
/// kind → word → contents, with each told row's target expanded through
/// the live groups exactly once.
///
/// [`DB::marks`] and [`DB::vocabulary`] ask about every word the box
/// knows, and both used to walk the whole told table per word — twice
/// per word in `/marks`, once for the scores and once for the told bit —
/// re-expanding every group-targeted row's members each time. One pass
/// answers all of them.
struct Named<'a>(BTreeMap<&'static str, BTreeMap<&'a str, BTreeSet<B3>>>);

impl<'a> Named<'a> {
	/// What one word reaches — `None` where nobody has said it.
	fn members(&self, kind: &str, name: &str) -> Option<&BTreeSet<B3>> {
		self.0.get(kind)?.get(name)
	}

	/// Every `(kind, word)` anybody named, kind-major then word — the
	/// order the doors answer in.
	fn words(&self) -> impl Iterator<Item = (&'static str, &'a str)> {
		self
			.0
			.iter()
			.flat_map(|(kind, words)| words.keys().map(move |w| (*kind, *w)))
	}
}

/// Two decimals, half away from zero — the wire's precision
/// (`docs/room.md` §2, "scores 2 dp"). The detents must survive the
/// trip: an f32 `0.6` or `0.8` re-rounds to itself, so a stored `0.6`
/// still answers `>= 0.6` on the client's side of the wire.
fn round2(score: f32) -> f32 { (score * 100.0).round() / 100.0 }

impl DB {
	/// Every media id the asker owns that matches every filter. An empty
	/// filter list answers empty — "nothing asked, nothing answered",
	/// `/search`'s own rule. The `bool` beside the ids is the request's
	/// `near` honesty: `true` when [`crate::near::near_scan_cap`] cut a
	/// walk short, which the door reports as `near_capped`.
	pub fn resolve(
		&self,
		user: &str,
		filters: &[Filter],
		vecs: &Vectors,
	) -> (Vec<String>, bool) {
		if filters.is_empty() {
			return (Vec::new(), false);
		}
		let (near, near_capped) = self.near_sets(filters, false, vecs);
		let mut acc: Option<BTreeMap<B3, f32>> = None;
		for (i, f) in filters.iter().enumerate() {
			let set = self.clause_scores(f, vecs, false, near[i].as_ref());
			acc = Some(match acc.take() {
				Some(prev) => gate_scores(&prev, &set),
				None => set,
			});
		}
		let ids = acc
			.unwrap_or_default()
			.into_keys()
			.filter_map(|b3| self.get(&b3))
			.filter(|f| f.owners.contains(user))
			.map(|f| f.media.clone())
			.collect();
		(ids, near_capped)
	}

	/// `POST /members` — one scored set per requested filter, **in request
	/// order and never merged**: the un-ANDed sibling of [`Self::resolve`]
	/// and the engine behind kurji's counts door, which needs every
	/// candidate chip's own members in one request rather than one request
	/// per chip (`docs/kurji.md`, item 6). Scoped to the asker exactly as
	/// `/resolve` is, and never a model call.
	///
	/// Each set is `[(media id, score)]`, strongest first, ties by id so
	/// the same corpus answers the same order on any box. The `bool`
	/// beside the sets is the batch's `near` honesty, exactly
	/// [`Self::resolve`]'s: `true` when [`crate::near::near_scan_cap`] cut
	/// a walk short.
	pub fn members(
		&self,
		user: &str,
		filters: &[Filter],
		vecs: &Vectors,
	) -> (Vec<Vec<(String, f32)>>, bool) {
		let (near, near_capped) = self.near_sets(filters, false, vecs);
		let sets = filters
			.iter()
			.enumerate()
			.map(|(i, f)| {
				let mut out: Vec<(String, f32)> = self
					.clause_scores(f, vecs, false, near[i].as_ref())
					.into_iter()
					.filter_map(|(b3, score)| {
						self
							.get(&b3)
							.filter(|f| f.owners.contains(user))
							.map(|f| (f.media.clone(), score))
					})
					.collect();
				out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
				out
			})
			.collect();
		(sets, near_capped)
	}

	/// A request's `near` clauses, all answered in **one pass over the
	/// rows** — see [`DB::near_scored_many`], which owns the walk. Without
	/// this, a request's clauses are scored one at a time and a structured
	/// ask with 32 `near` clauses scans every embedded record 32 times,
	/// synchronously, under the read guard.
	///
	/// Indexed by filter; `None` wherever the filter carries no `near`.
	/// Every clause keeps its own `threshold` and `loose` — the batch only
	/// shares the decode and the cosine. The `bool` beside the sets is the
	/// batch's own honesty ([`DB::near_scored_many`]'s "the cap cut a walk
	/// short"), threaded out to the doors' `near_capped`.
	fn near_sets(
		&self,
		filters: &[Filter],
		loose: bool,
		vecs: &Vectors,
	) -> (Vec<Option<BTreeMap<B3, f32>>>, bool) {
		let mut out: Vec<Option<BTreeMap<B3, f32>>> = filters.iter().map(|_| None).collect();
		let at: Vec<(usize, &Near)> = filters
			.iter()
			.enumerate()
			.filter_map(|(i, f)| f.near.as_ref().map(|n| (i, n)))
			.collect();
		if at.is_empty() {
			return (out, false);
		}
		let asks: Vec<&Near> = at.iter().map(|(_, n)| *n).collect();
		let (sets, capped) = self.near_scored_many(&asks, loose, vecs);
		for ((i, _), set) in at.into_iter().zip(sets) {
			out[i] = Some(set);
		}
		(out, capped)
	}

	/// One clause, scored and floored: whatever it names is ANDed, and the
	/// answer is worth its weakest part. Household-wide — the owner join
	/// is the caller's, the same way `facet()` scopes at query time.
	/// `loose` is [`DB::closest`]'s: every clause answers at the widest
	/// detent, because the gate has already removed everything below it
	/// and the tail is precisely what an order is for (`docs/kurji.md`,
	/// item 11's third lesson).
	///
	/// `near` is the request's own batch's answer for this clause, when the
	/// caller made one ([`Self::near_sets`]); `None` falls back to
	/// [`DB::near_scored`] and walks alone.
	fn clause_scores(
		&self,
		f: &Filter,
		vecs: &Vectors,
		loose: bool,
		near: Option<&BTreeMap<B3, f32>>,
	) -> BTreeMap<B3, f32> {
		let floor = if loose { WIDEST } else { f.floor() };
		let mut acc: Option<BTreeMap<B3, f32>> = None;
		// Text is the one filter shaped like a whole query, so it is
		// tokenized and matched once, cheaply — see `text_members`
		let mut meet = |set: &BTreeMap<B3, f32>| {
			acc = Some(match acc.take() {
				Some(prev) => gate_scores(&prev, set),
				None => set.clone(),
			});
		};
		if let Some(v) = &f.label {
			meet(&self.label_scored(v, floor));
		}
		if let Some(v) = &f.event {
			meet(&self.event_scored(v, floor));
		}
		if let Some(v) = &f.person {
			meet(&self.person_scored(v));
		}
		if let Some(v) = &f.text {
			meet(&self.text_scored(v));
		}
		if let Some(v) = &f.shelf {
			meet(&self.shelf_scored(v, floor));
		}
		// `near` reads its own floor: the clause's `min` is a detent over
		// a judgment's confidence, and a cosine is a different quantity
		// with the same name
		if let Some(v) = &f.near {
			match near {
				Some(set) => meet(set),
				None => meet(&self.near_scored(v, loose, vecs)),
			}
		}
		acc.unwrap_or_default()
	}

	/// `POST /closest` — **the order, never the gate** (`docs/kurji.md`,
	/// item 11). One score per record, the weighted mean across every
	/// clause of the question, strongest first: what kurji's `Closest`
	/// sorts a view's own membership by.
	///
	/// Two things it deliberately does *not* do. It does not AND the
	/// clauses — the gate already decided who is in, and re-applying it
	/// here would pin every survivor to the coarsest signal it holds,
	/// which is how the play room's "order by strength" came out
	/// indistinguishable from newest-first. And it **loosens every clause
	/// to the widest detent** ([`WIDEST`]), because the tail below the
	/// gate is precisely what an order is for.
	///
	/// The caller intersects with its own membership; a record this
	/// answers nothing for is simply unranked, and sorts after the ranked
	/// ones by whatever the caller's tie-break is. The `bool` beside the
	/// order is `near`'s honesty again: `true` when the scan hit its cap.
	pub fn closest(
		&self,
		user: &str,
		filters: &[Filter],
		vecs: &Vectors,
	) -> (Vec<(String, f32)>, bool) {
		let (near, near_capped) = self.near_sets(filters, true, vecs);
		let sets: Vec<BTreeMap<B3, f32>> = filters
			.iter()
			.enumerate()
			.map(|(i, f)| self.clause_scores(f, vecs, true, near[i].as_ref()))
			.collect();
		let mut out: Vec<(String, f32)> = rank_scores(&sets)
			.into_iter()
			.filter_map(|(b3, score)| {
				self
					.get(&b3)
					.filter(|f| f.owners.contains(user))
					.map(|f| (f.media.clone(), score))
			})
			.collect();
		out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
		(out, near_capped)
	}

	/// `label/<name>`'s members with their scores: the rules that fired
	/// (1.0), the pass's rendered topics at the confidence they were
	/// rendered with, and every told correction that names the same label
	/// directly (1.0 — a person's word counts before the next pass ever
	/// re-renders the index; `docs/lanli.md`'s Corrections: "the next
	/// render agrees with it"). Nothing under `floor` answers.
	pub(crate) fn label_scored(&self, name: &str, floor: f32) -> BTreeMap<B3, f32> {
		let told = self.told_members_named(|t| t.label.as_deref(), name);
		self.word_scored("label", name, floor, Some(&told))
	}

	/// `event/<name>`'s rendered members (the judgment's own facet, at its
	/// confidence) plus every told that names the same event outright — a
	/// drop-in into an event view is a person's word, and it counts the
	/// instant it lands, on a box with no model to render an event facet
	/// at all.
	pub(crate) fn event_scored(&self, name: &str, floor: f32) -> BTreeMap<B3, f32> {
		let told = self.told_members_named(|t| t.event.as_deref(), name);
		self.word_scored("event", name, floor, Some(&told))
	}

	/// A person's name, told (`docs/faces.md`'s naming, pull-only): no
	/// model ever guesses a face, so this answers exactly what has been
	/// said — a drop-in into a person view, the island's naming field —
	/// and is honestly empty until something has. Every hit is a person's
	/// own word, so every hit is 1.0 and no floor ever cuts one.
	pub(crate) fn person_scored(&self, name: &str) -> BTreeMap<B3, f32> {
		let told = self.told_members_named(|t| t.person.as_deref(), name);
		self.word_scored("person", name, WIDEST, Some(&told))
	}

	/// One word's members and their scores, with what people said under
	/// that same word already in hand: the rendered half floored, a
	/// person's own word laid over it at 1.0 ([`told_over`]), and the
	/// shelf answered off the judgments themselves.
	///
	/// The single-word doors pass one targeted set
	/// ([`Self::told_members_named`]); [`Self::marks`] and
	/// [`Self::vocabulary`], which ask about every word the box knows,
	/// pass a lookup into one inversion of the whole told table
	/// ([`Named`]) instead of walking it again per word.
	fn word_scored(
		&self,
		kind: &str,
		name: &str,
		floor: f32,
		told: Option<&BTreeSet<B3>>,
	) -> BTreeMap<B3, f32> {
		match kind {
			"label" => told_over(self.label_scores(name), floor, told),
			"event" => told_over(self.event_scores(name), floor, told),
			// Person has no rendered half at all: no model ever guesses a
			// face (`docs/faces.md`), so every hit is a person's own word
			// and no floor ever cuts one
			"person" => told_over(BTreeMap::new(), floor, told),
			_ => self.shelf_scored(name, floor),
		}
	}

	/// `shelf: keep | tuck | system` — the judgment a person actually says
	/// out loud (`docs/kurji.md`, item 3: "keep the build output out of
	/// this view"). Answered off the judgments themselves, never off the
	/// rendered label index: a `system` place renders no label at all
	/// (`crate::labels::render_labels` skips its whole subtree), and it must
	/// still be findable by name — out of the lenses, never out of search
	/// (`docs/lanli.md`, the system shelf).
	///
	/// `keep` is the **complement**, not a judgment: everything this floor
	/// does not put on another shelf, judged or not. Reading it as
	/// "judged, and judged keep" would quietly drop every record no model
	/// has ever seen, which on a box with no model is all of them.
	/// A complement is certain, so its members score 1.0 — and because
	/// both halves are cut at the same floor, the three shelves partition
	/// the corpus at every detent: loosening moves a record from `keep`
	/// into `tuck`, never into neither.
	///
	/// The shelves themselves come off [`DB::shelved`], which derives them
	/// once per stamp: three of these questions in one `/marks` are one
	/// walk of the groups, not three.
	pub(crate) fn shelf_scored(&self, shelf: &str, floor: f32) -> BTreeMap<B3, f32> {
		let Some(asked) = Shelf::parse(shelf) else {
			return BTreeMap::new();
		};
		let shelved = self.shelved();
		if asked == Shelf::Keep {
			return self
				.facts_iter()
				.filter(|(b3, _)| !shelved.get(*b3).is_some_and(|(_, score)| *score >= floor))
				.map(|(b3, _)| (*b3, TOLD_SCORE))
				.collect();
		}
		shelved
			.iter()
			.filter(|(_, (on, score))| *on == asked && *score >= floor)
			.map(|(b3, (_, score))| (*b3, *score))
			.collect()
	}

	/// The told table inverted by the words it names — one pass, each
	/// row's reach expanded exactly once. See [`Named`]; the targeted
	/// walk for a single word is [`Self::told_members_named`], and both
	/// read a row by the same rule.
	fn told_named(&self) -> Named<'_> {
		let mut out: BTreeMap<&'static str, BTreeMap<&str, BTreeSet<B3>>> = BTreeMap::new();
		for t in self.told().values() {
			let said = [
				("label", t.label.as_deref()),
				("person", t.person.as_deref()),
				("event", t.event.as_deref()),
				("shelf", t.shelf.as_deref()),
			];
			// A row that names nothing outright reaches no word, and its
			// group is not walked for one
			let mut reach: Option<BTreeSet<B3>> = None;
			for (kind, name) in said {
				let Some(name) = name else { continue };
				let reach = reach.get_or_insert_with(|| self.told_b3s(t));
				out
					.entry(kind)
					.or_default()
					.entry(name)
					.or_default()
					.extend(reach.iter().cloned());
			}
		}
		Named(out)
	}

	/// Every hash the told rows naming `name` under `field` cover —
	/// their own hashes, or their group's live members. The one walk
	/// behind label, person and event alike, for one word at a time.
	fn told_members_named(
		&self,
		field: impl Fn(&crate::told::Told) -> Option<&str>,
		name: &str,
	) -> BTreeSet<B3> {
		let mut out = BTreeSet::new();
		for t in self.told().values() {
			if field(t) == Some(name) {
				out.extend(self.told_b3s(t));
			}
		}
		out
	}

	/// What one told row covers right now: its own hashes, or — for a
	/// group-targeted correction — **the group's live members its author
	/// owns**, so a pile that grows after the word still carries it. The
	/// asker-scoped version a door hands back is [`DB::told_members`].
	/// `pub(crate)`: the shelf walk ([`DB::shelved`]) reads a person's
	/// word by the same rule, and there is only one rule.
	///
	/// **The author's own, because a group is owned by any member's
	/// owner** (Ruling 3 / S2, `docs/lanli.md` §Corrections): a shared
	/// machine's directory holds housemates' files, and a word aimed at
	/// the pile otherwise put anna's label — and her shelf, and her
	/// event — on bob's photos, which he never asked her about.
	/// [`DB::told_for`] narrows the rows it hands a reader by the same
	/// rule; this is the same fence, one door over, so what `/about` says
	/// and what `/resolve` finds cannot disagree. Hashes named outright
	/// need no narrowing: a person can only ever name what they own
	/// ([`DB::correct`]).
	pub(crate) fn told_b3s(&self, t: &crate::told::Told) -> BTreeSet<B3> {
		if !t.b3s.is_empty() {
			return t.b3s.iter().cloned().collect();
		}
		t.group
			.as_deref()
			.and_then(|g| self.groups().get(g))
			.map(|g| {
				g.members
					.iter()
					.filter(|b3| self.get(b3).is_some_and(|f| f.owners.contains(&t.by)))
					.cloned()
					.collect()
			})
			.unwrap_or_default()
	}

	/// Every content whose caption, seen text, heard words or told text
	/// (direct or through a group correction) carries every token of
	/// `q` — the write-semantics table's "caption / told words" half of
	/// search, without the name and label hits `/search` also ranks (the
	/// view contract's `Text` filter is meaning-only; `Label` is its own
	/// filter kind).
	fn text_scored(&self, q: &str) -> BTreeMap<B3, f32> {
		let tokens = search::tokens(q);
		if tokens.is_empty() {
			return BTreeMap::new();
		}
		// One inversion of the told table for the clause, the same one
		// `/search` reads — never one lookup per record
		let told = self.told_texts();
		self
			.facts_iter()
			.filter(|(b3, f)| {
				tokens.iter().all(|token| {
					search::hits(&f.caption, token)
						|| search::hits(&f.seen_text, token)
						|| search::hits(&f.heard, token)
						|| told
							.get(b3)
							.is_some_and(|texts| texts.iter().any(|t| search::hits(t, token)))
				})
			})
			.map(|(b3, _)| (*b3, TOLD_SCORE))
			.collect()
	}

	/// `GET /vocabulary` — the corpus's own label/person/event vocabulary,
	/// scoped to the asker, each with a real count: the view builder's
	/// "3 people named, 14 events guessed, 61 things that look like
	/// invoices" (`docs/kurji.md`, "Where views are born"). Answered from
	/// the index and `told` alone, exactly like `/resolve` — never a model
	/// call, safe on every keystroke. One row per `{type, value}`
	/// (`web/apps/kurji/views.js`'s `make_filter`/`filter_label` shape),
	/// empty names and zero counts never surfacing.
	///
	/// **Counted at the default floor** ([`judge::LABEL_FLOOR`]), which is
	/// what tapping the chip actually returns. A count answered at the
	/// widest detent would promise members that the filter it mints does
	/// not hold, and every number in the builder would be a small lie; a
	/// label the box only half believes is reachable by loosening the
	/// filter, and is simply not part of the inventory until then.
	pub fn vocabulary(&self, user: &str) -> Vec<Value> {
		let mut out = Vec::new();
		let mut push = |kind: &'static str, name: &str, members: &BTreeMap<B3, f32>| {
			let count = members
				.keys()
				.filter(|b3| self.get(b3).is_some_and(|f| f.owners.contains(user)))
				.count();
			if count > 0 {
				out.push(json!({
					"filter": { "type": kind, "value": name },
					"count": count,
				}));
			}
		};
		// A name a person said counts as much as one the judge rendered —
		// on a box with no model configured a told is the *only* way a
		// label or an event exists at all, and the builder's inventory has
		// to hold what a drop-in just made (`docs/kurji.md`, "Where views
		// are born"). Person is told-only either way: no model ever
		// guesses a face (`docs/faces.md`).
		let mut names: BTreeSet<(&'static str, &str)> = BTreeSet::new();
		names.extend(self.labels().keys().map(|n| ("label", n.as_str())));
		names.extend(self.events().keys().map(|n| ("event", n.as_str())));
		// …and so does a rule's own word. `camera`, `screenshot`,
		// `whatsapp` and `download` are the whole vocabulary of a box with
		// nothing configured, and the room that makes views never offered
		// them (`docs/kurji.md`, item 7).
		names.extend(self.rule_labels().keys().map(|n| ("label", n.as_str())));
		// One pass over what people said, not one per word: a shelf is
		// not part of the inventory, and an empty name never was
		let named = self.told_named();
		names.extend(
			named
				.words()
				.filter(|(kind, name)| *kind != "shelf" && !name.is_empty()),
		);
		for (kind, name) in names {
			let members = self.word_scored(kind, name, LABEL_FLOOR, named.members(kind, name));
			push(kind, name, &members);
		}
		out.sort_by(|a, b| {
			(a["filter"]["type"].as_str(), a["filter"]["value"].as_str())
				.cmp(&(b["filter"]["type"].as_str(), b["filter"]["value"].as_str()))
		});
		out
	}

	/// `GET /marks` — the librarian's marks in bulk, word-major: the
	/// snapshot half the room evaluates its view-filters from locally
	/// (`docs/room.md` §2), [`Self::vocabulary`]'s walk answering
	/// `(media id, score, told)` rows instead of counts. Scoped to the
	/// asker like every door here, and never a model call.
	///
	/// **Floored at [`WIDEST`]**, not the facet floor: the client prices
	/// all three detents (0.80 · 0.60 · 0.01) itself. `told` is a
	/// person's own word naming that record for that word — a rule's 1.0
	/// stays `told: false`. Person is told-only by construction
	/// (`docs/faces.md`); the shelf answers as three words
	/// (`keep`/`tuck`/`system`) exactly as a shelf filter resolves
	/// ([`Self::shelf_scored`] — `keep` is the complement, so every
	/// owned record not shelved elsewhere wears it at 1.0). A word with
	/// no surviving marks after scoping and the floor is omitted; words
	/// sort by (kind, word) and marks strongest first, ties by id —
	/// [`Self::members`]' convention, so the wire is stable.
	///
	/// ~0.7–1.5 MB raw at 10 k records, 5–10× smaller once nginx
	/// compresses it (`docs/room.md` §2's sizes), so the door asks for
	/// the whole thing and this answers it whole.
	/// [`Self::marks_after`] is the same walk a page at a time, for the
	/// corpus that outgrows one answer.
	pub fn marks(&self, user: &str, vecs: &Vectors) -> Marks {
		self.marks_after(user, vecs, None, usize::MAX)
	}

	/// [`Self::marks`], a page at a time: the words strictly **after**
	/// `after`, at most `limit` of them, with [`Marks::next`] carrying
	/// the cursor to ask for the rest with (and absent once there is no
	/// rest — the answer is whole).
	///
	/// The cursor is `"<kind>/<word>"`. A kind never carries a slash, so
	/// the first one splits it and a word keeps every slash it has
	/// (`label/finances/receipts` is the label `finances/receipts`); a
	/// cursor naming a kind alone starts at that kind. A limit of nothing
	/// is a limit of one — a page that cannot advance is a loop.
	///
	/// **The colours ride the first page.** They are per record, not per
	/// word: paging the words is what the cursor is for, and sending the
	/// same block again with every page would be the opposite of the
	/// point.
	///
	/// A page can come back with fewer words than the limit and still
	/// carry a `next` — words with no marks left after scoping and the
	/// floor are omitted, and only what is emitted counts.
	pub fn marks_after(
		&self,
		user: &str,
		vecs: &Vectors,
		after: Option<&str>,
		limit: usize,
	) -> Marks {
		let limit = limit.max(1);
		let cursor = after.map(|a| a.split_once('/').unwrap_or((a, "")));
		// One pass over what people said, for every word at once
		let named = self.told_named();
		let mut names: BTreeSet<(&'static str, &str)> = BTreeSet::new();
		names.extend(self.labels().keys().map(|n| ("label", n.as_str())));
		names.extend(self.rule_labels().keys().map(|n| ("label", n.as_str())));
		names.extend(self.events().keys().map(|n| ("event", n.as_str())));
		names.extend(
			named
				.words()
				.filter(|(kind, name)| *kind != "shelf" && !name.is_empty()),
		);
		names.extend([("shelf", "keep"), ("shelf", "tuck"), ("shelf", "system")]);
		let mut words = Vec::new();
		let mut next = None;
		for (kind, name) in names {
			if cursor.is_some_and(|c| (kind, name) <= c) {
				continue;
			}
			let told = named.members(kind, name);
			let scored = self.word_scored(kind, name, WIDEST, told);
			let mut marks: Vec<(String, f32, bool)> = scored
				.iter()
				.filter_map(|(b3, score)| {
					self.get(b3).filter(|f| f.owners.contains(user)).map(|f| {
						let said = told.is_some_and(|t| t.contains(b3));
						(f.media.clone(), round2(*score), said)
					})
				})
				.collect();
			if marks.is_empty() {
				continue;
			}
			marks.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
			words.push(MarkWord {
				word: name.to_string(),
				kind,
				marks,
			});
			if words.len() == limit {
				next = Some(format!("{kind}/{name}"));
				break;
			}
		}
		// One buffer for every row read, sized off the sidecar once: a
		// kilobyte of floats per record, allocated and dropped per record,
		// is the whole corpus churned to answer one question
		let mut row: Vec<f32> = Vec::with_capacity(vecs.dim());
		let mut colours: Vec<(String, &'static str, f32)> = if after.is_some() {
			Vec::new()
		} else {
			self
				.facts_iter()
				.filter(|(_, f)| f.owners.contains(user))
				.filter_map(|(b3, f)| {
					if !vecs.get_into(b3, &mut row) {
						return None;
					}
					let p = anchor_of(&row)?;
					Some((f.media.clone(), p.anchor, round2(p.purity)))
				})
				.collect()
		};
		colours.sort_by(|a, b| a.0.cmp(&b.0));
		Marks {
			words,
			colours,
			next,
		}
	}
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use smuni::judgment::Judgment;

	use super::*;
	use crate::{
		db::{Facts, b3},
		told::Said,
	};

	fn filter(f: Filter) -> Vec<Filter> { vec![f] }

	/// No sidecar. Every filter but `near` reads the index alone, so the
	/// tests that don't ask "like this" say so once, here.
	fn nil() -> Vectors { Vectors::default() }

	/// One rendered facet, the shape `set_labels` takes: a name, its
	/// members and how sure the pass was of them.
	fn rendered<const N: usize>(
		name: &str,
		members: [&B3; N],
		score: f32,
	) -> BTreeMap<String, BTreeMap<B3, f32>> {
		[(
			name.to_string(),
			members.into_iter().map(|b3| (*b3, score)).collect(),
		)]
		.into()
	}

	/// A judgment the model was `sure` of, over one whole group.
	fn judged(db: &mut DB, group: &str, output: Value, sure: f64) {
		let key = b3(&format!("k_{group}"));
		let mut output = output;
		output["confidence"] = json!(sure);
		db.remember(key, Judgment {
			model: "big".into(),
			output,
			tokens: 1,
			when: 1,
		});
		db.judged_mut()
			.insert(group.to_string(), crate::judge::Judged {
				key: key.to_string(),
				version: crate::judge::JUDGE_VERSION.into(),
				..Default::default()
			});
	}

	fn seeded() -> DB {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		new.insert(b3("aa"), Facts {
			kind: "image".into(),
			name: "wedding1.jpg".into(),
			media: "id_a".into(),
			owners: ["anna".to_string()].into(),
			caption: "Rosa dances at the wedding.".into(),
			..Default::default()
		});
		new.insert(b3("bb"), Facts {
			kind: "image".into(),
			name: "wedding2.jpg".into(),
			media: "id_b".into(),
			owners: ["anna".to_string()].into(),
			caption: "A cake.".into(),
			..Default::default()
		});
		// bob's own wedding photo — never answers anna's asks
		new.insert(b3("cc"), Facts {
			kind: "image".into(),
			name: "wedding3.jpg".into(),
			media: "id_c".into(),
			owners: ["bob".to_string()].into(),
			caption: "A wedding.".into(),
			..Default::default()
		});
		db.replace_facts(new);
		db
	}

	/// **Same inputs, two reducers, and only the second one may move the
	/// grid** (`docs/kurji.md`, item 11's second lesson). The test that
	/// stops anyone collapsing them: here they disagree about who comes
	/// second, which is the whole point — the gate pins a record to the
	/// coarsest signal in the question, and the order cannot.
	#[test]
	fn the_gate_and_the_order_are_two_different_reducers() {
		let (a, b, c) = (b3("aa"), b3("bb"), b3("cc"));
		// `a` answers both clauses; `b` answers one strongly and one
		// barely; `c` half-answers both.
		let one: BTreeMap<B3, f32> = [(a, 0.9), (b, 0.9), (c, 0.5)].into();
		let two: BTreeMap<B3, f32> = [(a, 0.9), (b, 0.2), (c, 0.5)].into();
		let gate = gate_scores(&one, &two);
		let rank = rank_scores(&[one, two]);
		assert_eq!(
			(gate[&a], gate[&b], gate[&c]),
			(0.9, 0.2, 0.5),
			"the gate is the weakest link"
		);
		assert_eq!(
			(rank[&a], rank[&b], rank[&c]),
			(0.9, 0.55, 0.5),
			"the order is the weighted mean"
		);
		assert!(gate[&b] < gate[&c], "the gate says the half-answer wins");
		assert!(rank[&b] > rank[&c], "the order says it doesn't");
	}

	/// `closest` loosens to the widest detent and never gates: the gate
	/// has already removed everything below, and the tail is precisely
	/// what an order is for (item 11's third lesson).
	#[test]
	fn closest_is_an_order_and_reaches_under_the_gate() {
		let mut db = seeded();
		// A guess the box only half believes — under the facet floor
		db.set_labels(rendered("cake", [&b3("bb")], 0.3));
		let ask = filter(Filter {
			label: Some("cake".into()),
			..Default::default()
		});
		assert!(
			db.resolve("anna", &ask, &nil()).0.is_empty(),
			"the gate doesn't hold it"
		);
		assert_eq!(
			db.closest("anna", &ask, &nil()).0,
			vec![("id_b".to_string(), 0.3)],
			"and the order still ranks it"
		);
		// …and it is a union, never an AND: a record that answers one
		// clause of two is ranked at half, not dropped
		let both = vec![
			Filter {
				label: Some("cake".into()),
				..Default::default()
			},
			Filter {
				text: Some("wedding".into()),
				..Default::default()
			},
		];
		let ranked = db.closest("anna", &both, &nil()).0;
		assert_eq!(ranked.len(), 2, "aa answers one of two, bb the other");
		assert_eq!(ranked[0].0, "id_a", "a whole clause outranks half a one");
		assert_eq!(ranked[0].1, 1.0 / 2.0, "one clause of two, answered whole");
		assert_eq!(ranked[1], ("id_b".to_string(), 0.3 / 2.0));
	}

	#[test]
	fn nothing_asked_answers_nothing() {
		assert_eq!(
			seeded().resolve("anna", &[], &nil()).0,
			Vec::<String>::new()
		);
	}

	#[test]
	fn text_matches_the_look_and_the_told_word_never_the_name_or_a_label() {
		let mut db = seeded();
		db.tell("anna", &[b3("bb")], "our wedding cake", 7).unwrap();
		let ids = db
			.resolve(
				"anna",
				&filter(Filter {
					text: Some("wedding".into()),
					..Default::default()
				}),
				&nil(),
			)
			.0;
		// "wedding" is in aa's caption and in bb's told text, not bb's
		// caption ("A cake.") and not via the shared "wedding_" filename
		assert_eq!(ids, vec!["id_a".to_string(), "id_b".to_string()]);
		assert!(!ids.contains(&"id_c".to_string()), "not anna's");
	}

	#[test]
	fn label_resolves_the_index_and_a_tolds_correction_together() {
		let mut db = seeded();
		db.set_labels(rendered("home/taxes", [&b3("aa")], 1.0));
		let row = db
			.correct(
				"anna",
				&[b3("bb")],
				None,
				"file it under home/taxes too",
				Default::default(),
				8,
			)
			.unwrap();
		db.read_into("anna", &row.id, crate::when::Reading {
			date: None,
			place: Some("home/taxes".into()),
			note: "file it under home/taxes too".into(),
		})
		.unwrap();
		let ids = db
			.resolve(
				"anna",
				&filter(Filter {
					label: Some("home/taxes".into()),
					..Default::default()
				}),
				&nil(),
			)
			.0;
		assert_eq!(ids, vec!["id_a".to_string(), "id_b".to_string()]);
	}

	/// The other half of `docs/kurji.md`'s "a label is **always
	/// invertible**": a caller that already knows the label says so, and
	/// the word lands **with no reader at all** — a box with no model
	/// configured is exactly the box where a drop-in into a label view
	/// must still be findable by that label afterwards. The `label` field
	/// used to be accepted and silently dropped, so the drop-in wrote
	/// words nothing could ever look up again.
	#[test]
	fn a_label_named_outright_lands_and_resolves_with_no_reader() {
		let mut db = seeded();
		let row = db
			.correct(
				"anna",
				&[b3("bb")],
				None,
				"This wears the wedding label.",
				Said {
					label: Some("wedding"),
					..Default::default()
				},
				8,
			)
			.unwrap();
		assert_eq!(row.label.as_deref(), Some("wedding"));
		assert_eq!(
			db.resolve(
				"anna",
				&filter(Filter {
					label: Some("wedding".into()),
					..Default::default()
				}),
				&nil()
			)
			.0,
			vec!["id_b".to_string()]
		);
	}

	/// …and the caller's own word wins over the reader's guess: they know
	/// what they meant.
	#[test]
	fn a_named_label_wins_over_the_one_the_reader_found() {
		let mut db = seeded();
		let row = db
			.correct(
				"anna",
				&[b3("bb")],
				None,
				"put it in finances",
				Said {
					label: Some("wedding"),
					..Default::default()
				},
				8,
			)
			.unwrap();
		let row = db
			.read_into("anna", &row.id, crate::when::Reading {
				date: None,
				place: Some("finances".into()),
				note: "put it in finances".into(),
			})
			.unwrap();
		assert_eq!(row.label.as_deref(), Some("wedding"));
	}

	/// The other two rows of `docs/kurji.md`'s write-semantics table —
	/// person "invertible today by name", event "always invertible". A
	/// drop-in into a person or an event view sends the name **as a
	/// field**, so what lands is meaning the whole house agrees with:
	/// `POST /resolve` finds it by that name, and the builder's inventory
	/// counts it. Before, kurji composed a sentence ("Rosa is in this
	/// one.") and the structure fell on the floor — the drop joined that
	/// one view's fence and nothing else in the house ever knew.
	#[test]
	fn a_person_and_an_event_named_outright_are_meaning_every_room_agrees_with() {
		let mut db = seeded();
		let (a, b) = (b3("aa"), b3("bb"));
		// The judge rendered an event over anna's first photo…
		db.set_events(rendered("Rosa's wedding", [&a], 1.0));

		let row = db
			.correct(
				"anna",
				&[b],
				None,
				"Rosa is in this one.",
				Said {
					person: Some("Rosa"),
					..Default::default()
				},
				8,
			)
			.unwrap();
		assert_eq!(row.person.as_deref(), Some("Rosa"));
		assert_eq!(
			db.resolve(
				"anna",
				&filter(Filter {
					person: Some("Rosa".into()),
					..Default::default()
				}),
				&nil()
			)
			.0,
			vec!["id_b".to_string()],
			"a name told is a name the house can look up"
		);

		// …and a drop-in puts the second one under the same event: the
		// facet's own members and the told word, together
		let row = db
			.correct(
				"anna",
				&[b],
				None,
				"This belongs to the Rosa's wedding event.",
				Said {
					event: Some("Rosa's wedding"),
					..Default::default()
				},
				9,
			)
			.unwrap();
		assert_eq!(row.event.as_deref(), Some("Rosa's wedding"));
		assert_eq!(
			db.resolve(
				"anna",
				&filter(Filter {
					event: Some("Rosa's wedding".into()),
					..Default::default()
				}),
				&nil()
			)
			.0,
			vec!["id_a".to_string(), "id_b".to_string()],
			"the rendered facet and the told word, one answer"
		);

		// The builder's inventory holds both, with real counts
		assert_eq!(
			json!(db.vocabulary("anna")),
			serde_json::json!([
				{ "filter": { "type": "event", "value": "Rosa's wedding" }, "count": 2 },
				{ "filter": { "type": "person", "value": "Rosa" }, "count": 1 },
			]),
		);

		// …and all of it rides the savefile, structure and all
		let json = serde_json::to_string(&db).unwrap();
		let loaded: DB = serde_json::from_str(&json).unwrap();
		assert_eq!(
			loaded
				.resolve(
					"anna",
					&filter(Filter {
						person: Some("Rosa".into()),
						..Default::default()
					}),
					&nil()
				)
				.0,
			vec!["id_b".to_string()]
		);
	}

	/// A label that exists **only** through `POST /correct {label}` — the
	/// no-model box, the exact case the field exists for — resolves, so it
	/// has to show up in the inventory the builder picks filters from
	/// (`docs/kurji.md`, "Where views are born"). Enumerating the
	/// judge-rendered labels alone made a drop-in's own label invisible to
	/// the room that creates views.
	#[test]
	fn the_inventory_holds_a_label_that_only_a_person_ever_named() {
		let mut db = seeded();
		db.correct(
			"anna",
			&[b3("bb")],
			None,
			"This wears the wedding label.",
			Said {
				label: Some("wedding"),
				..Default::default()
			},
			8,
		)
		.unwrap();
		assert!(
			db.labels().is_empty(),
			"no model here rendered anything at all"
		);
		assert_eq!(
			json!(db.vocabulary("anna")),
			serde_json::json!([
				{ "filter": { "type": "label", "value": "wedding" }, "count": 1 },
			]),
		);
		assert_eq!(db.vocabulary("bob"), Vec::<Value>::new(), "scoped, as ever");
	}

	#[test]
	fn person_answers_only_what_has_been_told_so_far() {
		let db = seeded();
		assert_eq!(
			db.resolve(
				"anna",
				&filter(Filter {
					person: Some("rosa".into()),
					..Default::default()
				}),
				&nil()
			)
			.0,
			Vec::<String>::new(),
			"honestly empty — nothing names her yet"
		);
	}

	#[test]
	fn multiple_filters_intersect() {
		let mut db = seeded();
		db.set_labels(rendered("wedding", [&b3("aa"), &b3("bb")], 1.0));
		db.tell("anna", &[b3("aa")], "rosa's toast", 7).unwrap();
		let ids = db
			.resolve(
				"anna",
				&[
					Filter {
						label: Some("wedding".into()),
						..Default::default()
					},
					Filter {
						text: Some("rosa".into()),
						..Default::default()
					},
				],
				&nil(),
			)
			.0;
		assert_eq!(ids, vec!["id_a".to_string()], "only aa answers both");
	}

	// ── the vocabulary door ──────────────────────────────────────────────

	/// **The vocabulary door's gate** (`docs/kurji.md`, "Where views are
	/// born"): the corpus's own label/person/event vocabulary, each with a
	/// real count, scoped to the asker and answered with no model call.
	#[test]
	fn vocabulary_counts_labels_events_and_told_people_scoped_to_the_asker() {
		let mut db = seeded();
		db.set_labels(rendered("wedding", [&b3("aa"), &b3("bb")], 1.0));
		db.set_events(rendered("wedding day", [&b3("aa")], 1.0));
		db.told_mut().insert("t1".into(), crate::told::Told {
			id: "t1".into(),
			b3s: vec![b3("aa")],
			text: "that's rosa".into(),
			person: Some("rosa".into()),
			by: "anna".into(),
			when: 1,
			..Default::default()
		});

		let vocab = db.vocabulary("anna");
		assert_eq!(
			json!(vocab),
			serde_json::json!([
				{ "filter": { "type": "event", "value": "wedding day" }, "count": 1 },
				{ "filter": { "type": "label", "value": "wedding" }, "count": 2 },
				{ "filter": { "type": "person", "value": "rosa" }, "count": 1 },
			]),
			"{vocab:?}"
		);

		// Scoped: bob owns none of anna's wedding photos
		assert_eq!(db.vocabulary("bob"), Vec::<Value>::new());

		// A name nobody's said yet never surfaces a zero row
		assert!(
			db.vocabulary("anna")
				.iter()
				.all(|r| r["filter"]["value"] != "grandma"),
			"never a fabricated zero row"
		);
	}

	// ── item 7: the rules' own labels ────────────────────────────────────

	/// **The model-less box's gate** (`docs/kurji.md`, item 7): `camera`,
	/// `screenshot`, `whatsapp` and `download` are the only meaning a box
	/// with nothing configured has, and they used to reach no index, no
	/// vocabulary and no filter at all — `Facts.labels` was written every
	/// sweep and read by nobody. Now they file at 1.0, the most certain
	/// thing in the house: a rule is deterministic.
	#[test]
	fn a_box_with_no_model_resolves_and_offers_the_rules_own_labels() {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		for (i, (name, rules)) in [
			("IMG_2019.jpg", vec!["camera"]),
			("Screenshot_1.png", vec!["screenshot"]),
			("invoice.pdf", vec!["download"]),
			("IMG-20190704-WA0001.jpg", vec!["whatsapp", "camera"]),
		]
		.into_iter()
		.enumerate()
		{
			new.insert(b3(&format!("{i}a")), Facts {
				kind: "image".into(),
				name: name.into(),
				media: format!("id_{i}"),
				owners: ["anna".to_string()].into(),
				labels: rules.iter().map(|r| r.to_string()).collect(),
				..Default::default()
			});
		}
		// bob's own download — never answers anna's ask
		new.insert(b3("bb"), Facts {
			kind: "document".into(),
			name: "his.pdf".into(),
			media: "id_bob".into(),
			owners: ["bob".to_string()].into(),
			labels: ["download".to_string()].into(),
			..Default::default()
		});
		db.replace_facts(new);
		assert!(
			db.labels().is_empty(),
			"no model here rendered anything at all"
		);

		assert_eq!(
			db.resolve(
				"anna",
				&filter(Filter {
					label: Some("download".into()),
					..Default::default()
				}),
				&nil()
			)
			.0,
			vec!["id_2".to_string()],
			"the rule's own label resolves, with no model and no pass"
		);
		// …scoped, like everything else
		assert_eq!(
			db.resolve(
				"bob",
				&filter(Filter {
					label: Some("download".into()),
					..Default::default()
				}),
				&nil()
			)
			.0,
			vec!["id_bob".to_string()]
		);

		// All four in the inventory the view builder picks from, with real
		// counts — `camera` twice, because the WhatsApp photo is one too
		assert_eq!(
			json!(db.vocabulary("anna")),
			json!([
				{ "filter": { "type": "label", "value": "camera" }, "count": 2 },
				{ "filter": { "type": "label", "value": "download" }, "count": 1 },
				{ "filter": { "type": "label", "value": "screenshot" }, "count": 1 },
				{ "filter": { "type": "label", "value": "whatsapp" }, "count": 1 },
			]),
		);

		// …and the facet listing agrees with both
		let facet = db.facet("anna", "label/download").unwrap();
		assert_eq!(facet["files"].as_array().unwrap().len(), 1, "{facet}");
		assert!(
			db.facets("anna")
				.as_array()
				.unwrap()
				.iter()
				.any(|f| f["facet"] == "label" && f["count"] == 4),
			"the label facet is real on a box with no model: {}",
			db.facets("anna")
		);
	}

	/// A rule and a judgment share one namespace on purpose: if the model
	/// ever guesses the topic `download`, it joins the rule's set instead
	/// of standing beside it under a name of its own (the contract's own
	/// ruling). The rule's certainty wins where they overlap.
	#[test]
	fn a_rendered_topic_merges_with_the_rule_that_shares_its_name() {
		let mut db = DB::default();
		let (a, b) = (b3("aa"), b3("bb"));
		let mut new = BTreeMap::new();
		new.insert(a, Facts {
			kind: "document".into(),
			name: "invoice.pdf".into(),
			media: "id_a".into(),
			owners: ["anna".to_string()].into(),
			labels: ["download".to_string()].into(),
			..Default::default()
		});
		new.insert(b, Facts {
			kind: "document".into(),
			name: "receipt.pdf".into(),
			media: "id_b".into(),
			owners: ["anna".to_string()].into(),
			..Default::default()
		});
		db.replace_facts(new);
		// The model half-believes both wear it; the rule is sure of one
		db.set_labels(rendered("download", [&a, &b], 0.7));
		assert_eq!(db.label_scores("download").get(&a), Some(&1.0));
		assert_eq!(db.label_scores("download").get(&b), Some(&0.7));
		assert_eq!(
			db.resolve(
				"anna",
				&filter(Filter {
					label: Some("download".into()),
					..Default::default()
				}),
				&nil()
			)
			.0,
			vec!["id_a".to_string(), "id_b".to_string()],
			"one set, one name"
		);
	}

	// ── item 8: the scores ───────────────────────────────────────────────

	/// **Item 8's teeth.** The index used to throw the sub-0.6 half away
	/// before a view could ask for it, so the widest detent had nothing to
	/// find. Now it keeps everything and the *reader's* floor decides —
	/// and a reader that names no floor gets exactly the old answer.
	#[test]
	fn a_labels_weak_half_is_kept_and_only_a_looser_ask_ever_finds_it() {
		let mut db = seeded();
		let a = b3("aa");
		db.set_labels(rendered("blurry", [&a], 0.4));

		let ask = |min: Option<f32>| {
			db.resolve(
				"anna",
				&filter(Filter {
					label: Some("blurry".into()),
					min,
					..Default::default()
				}),
				&nil(),
			)
			.0
		};
		assert_eq!(ask(None), Vec::<String>::new(), "the default is today");
		assert_eq!(ask(Some(0.6)), Vec::<String>::new(), "likely, still no");
		assert_eq!(ask(Some(0.01)), vec!["id_a".to_string()], "maybe finds it");

		// …and it never reached a facet listing or the builder's inventory,
		// which both answer at the default floor — a count that promised
		// what tapping the chip doesn't return would be a small lie
		assert!(db.facet("anna", "label/blurry").is_err());
		assert!(
			db.vocabulary("anna")
				.iter()
				.all(|r| r["filter"]["value"] != "blurry"),
			"{:?}",
			db.vocabulary("anna")
		);

		// The score itself rides out of `/members`, so kurji can tint by it
		assert_eq!(
			db.members(
				"anna",
				&[Filter {
					label: Some("blurry".into()),
					min: Some(0.01),
					..Default::default()
				}],
				&nil()
			)
			.0,
			vec![vec![("id_a".to_string(), 0.4)]],
		);
	}

	/// A person's own word is 1.0, and asking strictly never weakens it:
	/// the strongest floor there is still answers a told.
	#[test]
	fn a_told_word_answers_at_every_floor() {
		let mut db = seeded();
		db.correct(
			"anna",
			&[b3("bb")],
			None,
			"This wears the wedding label.",
			Said {
				label: Some("wedding"),
				..Default::default()
			},
			8,
		)
		.unwrap();
		assert_eq!(
			db.members(
				"anna",
				&[Filter {
					label: Some("wedding".into()),
					min: Some(1.0),
					..Default::default()
				}],
				&nil()
			)
			.0,
			vec![vec![("id_b".to_string(), 1.0)]],
		);
	}

	// ── item 6: the batch members door ───────────────────────────────────

	/// **The counts door's engine** (`docs/kurji.md`, item 6): one set per
	/// requested filter, in request order, never merged — a rail of sixty
	/// chips is one request, not sixty. Scored, and scoped to the asker
	/// exactly as `/resolve` is.
	#[test]
	fn members_answers_a_scored_set_per_filter_in_request_order() {
		let mut db = seeded();
		let (a, b) = (b3("aa"), b3("bb"));
		db.set_labels(rendered("wedding", [&a, &b], 0.9));
		db.correct(
			"anna",
			&[a],
			None,
			"Rosa is in this one.",
			Said {
				person: Some("Rosa"),
				..Default::default()
			},
			8,
		)
		.unwrap();

		let sets = db
			.members(
				"anna",
				&[
					Filter {
						label: Some("wedding".into()),
						..Default::default()
					},
					Filter {
						person: Some("Rosa".into()),
						..Default::default()
					},
					Filter {
						label: Some("nothing anyone said".into()),
						..Default::default()
					},
				],
				&nil(),
			)
			.0;
		assert_eq!(sets, vec![
			vec![("id_a".to_string(), 0.9), ("id_b".to_string(), 0.9)],
			vec![("id_a".to_string(), 1.0)],
			vec![],
		]);

		// Never merged, and never a housemate's
		assert_eq!(
			db.members(
				"bob",
				&[Filter {
					label: Some("wedding".into()),
					..Default::default()
				}],
				&nil()
			)
			.0,
			vec![Vec::<(String, f32)>::new()],
			"bob owns none of anna's wedding photos"
		);
		// Nothing asked, nothing answered
		assert_eq!(
			db.members("anna", &[], &nil()).0,
			Vec::<Vec<(String, f32)>>::new()
		);
	}

	/// Two clauses in one filter object still AND, and the answer is worth
	/// its weakest half — min of max (`docs/kurji.md`, item 8).
	#[test]
	fn a_filter_that_names_two_things_is_worth_its_weaker_half() {
		let mut db = seeded();
		let a = b3("aa");
		db.set_labels(rendered("wedding", [&a], 0.7));
		db.set_events(rendered("the toast", [&a], 0.95));
		assert_eq!(
			db.members(
				"anna",
				&[Filter {
					label: Some("wedding".into()),
					event: Some("the toast".into()),
					..Default::default()
				}],
				&nil()
			)
			.0,
			vec![vec![("id_a".to_string(), 0.7)]],
		);
	}

	// ── item 3: the shelf ────────────────────────────────────────────────

	/// A drop of two files, so the pile is a group of its own (a lone file
	/// joins its owner's chain instead).
	fn dropped(facts: &mut BTreeMap<B3, Facts>, batch: &str, path: &str, tag: &str) {
		for i in 0..2u64 {
			facts.insert(b3(&format!("{tag}{i}")), Facts {
				kind: "image".into(),
				name: format!("{tag}_{i}.jpg"),
				media: format!("id_{tag}{i}"),
				owners: ["anna".to_string()].into(),
				created: 1000 + i,
				arrived: "drop".into(),
				drop: batch.into(),
				drop_path: path.into(),
				..Default::default()
			});
		}
	}

	fn shelved_box() -> DB {
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		dropped(&mut facts, "d1", "", "sy");
		dropped(&mut facts, "d1", "inside", "in");
		dropped(&mut facts, "d2", "", "tu");
		dropped(&mut facts, "d3", "", "ke");
		db.replace_facts(facts);
		judged(
			&mut db,
			"drop/d1",
			json!({ "what": "a build tree", "shelf": "system" }),
			0.9,
		);
		judged(
			&mut db,
			"drop/d2",
			json!({ "what": "screenshots", "shelf": "tuck" }),
			0.7,
		);
		db
	}

	/// **Item 3's shelf.** `keep`/`tuck`/`system` is the judgment a person
	/// says out loud, and until now a view had no way to ask for it: `Keep`
	/// had no marker, `Tuck` folded into an ordinary `label/tucked`
	/// indistinguishable from a label somebody named "tucked", and
	/// `System`'s whole subtree was skipped before anything was filed.
	#[test]
	fn a_shelf_filter_answers_keep_tuck_and_a_system_places_whole_subtree() {
		let db = shelved_box();
		let ask = |shelf: &str| {
			db.resolve(
				"anna",
				&filter(Filter {
					shelf: Some(shelf.into()),
					..Default::default()
				}),
				&nil(),
			)
			.0
		};
		assert_eq!(
			ask("system"),
			vec![
				"id_in0".to_string(),
				"id_in1".to_string(),
				"id_sy0".to_string(),
				"id_sy1".to_string(),
			],
			"the place covers its subtree — the unit is the place, not the file"
		);
		assert_eq!(ask("tuck"), vec![
			"id_tu0".to_string(),
			"id_tu1".to_string()
		]);
		assert_eq!(
			ask("keep"),
			vec!["id_ke0".to_string(), "id_ke1".to_string()],
			"keep is everything the box shelved nowhere else — judged or not"
		);
		// The scores are the places' own confidences
		let scored = db
			.members(
				"anna",
				&[
					Filter {
						shelf: Some("system".into()),
						..Default::default()
					},
					Filter {
						shelf: Some("tuck".into()),
						..Default::default()
					},
				],
				&nil(),
			)
			.0;
		assert!(scored[0].iter().all(|(_, s)| *s == 0.9), "{scored:?}");
		assert!(scored[1].iter().all(|(_, s)| *s == 0.7), "{scored:?}");
		// A word nobody knows is nothing asked, never everything
		assert_eq!(
			db.resolve(
				"anna",
				&filter(Filter {
					shelf: Some("attic".into()),
					..Default::default()
				}),
				&nil()
			)
			.0,
			Vec::<String>::new()
		);
	}

	/// The system place renders no label at all — `render_labels` skips its
	/// whole subtree — and it is still findable by name. Out of the lenses,
	/// never out of search (`docs/lanli.md`, the system shelf).
	#[test]
	fn a_system_place_files_no_label_and_is_findable_anyway() {
		let db = shelved_box();
		let (labels, _) = crate::labels::render_labels(&db);
		let filed: Vec<&B3> = labels.values().flat_map(|m| m.keys()).collect();
		// The two left places' own members, named the way the fixture
		// spelled them — a hash has no prefix to read any more
		let left: BTreeSet<B3> = ["sy", "in"]
			.into_iter()
			.flat_map(|tag| (0..2u64).map(move |i| b3(&format!("{tag}{i}"))))
			.collect();
		assert!(
			filed.iter().all(|b3| !left.contains(b3)),
			"nothing in a left place is filed: {filed:?}"
		);
		assert_eq!(
			db.resolve(
				"anna",
				&filter(Filter {
					shelf: Some("system".into()),
					..Default::default()
				}),
				&nil()
			)
			.0
			.len(),
			4,
		);
	}

	/// An unjudged box is all `keep` — reading the shelf as "judged, and
	/// judged keep" would quietly hide every record no model has seen,
	/// which on the common box is all of them.
	#[test]
	fn keep_holds_what_nothing_has_judged() {
		let db = seeded();
		assert_eq!(
			db.resolve(
				"anna",
				&filter(Filter {
					shelf: Some("keep".into()),
					..Default::default()
				}),
				&nil()
			)
			.0,
			vec!["id_a".to_string(), "id_b".to_string()],
			"anna's two, and no judgment anywhere"
		);
	}

	/// Loosening moves a record from one shelf to the other, never into
	/// neither: both halves are cut at the same floor.
	#[test]
	fn the_shelves_partition_the_corpus_at_every_detent() {
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		dropped(&mut facts, "d1", "", "tu");
		db.replace_facts(facts);
		judged(
			&mut db,
			"drop/d1",
			json!({ "what": "maybe screenshots", "shelf": "tuck" }),
			0.3,
		);
		let ask = |shelf: &str, min: Option<f32>| {
			db.resolve(
				"anna",
				&filter(Filter {
					shelf: Some(shelf.into()),
					min,
					..Default::default()
				}),
				&nil(),
			)
			.0
		};
		assert_eq!(ask("tuck", None), Vec::<String>::new(), "a half-sure tuck");
		assert_eq!(ask("keep", None).len(), 2, "…so it is still kept");
		assert_eq!(ask("tuck", Some(0.01)).len(), 2, "loosened, it is tucked");
		assert_eq!(ask("keep", Some(0.01)), Vec::<String>::new(), "…and not");
	}

	/// A shelf is a judgment, and a judgment is tellable
	/// (`docs/kurji.md`'s write-semantics table): a person's word puts a
	/// pile on a shelf, or takes it off one, and beats the model outright.
	#[test]
	fn a_person_can_say_where_a_pile_sits() {
		let mut db = shelved_box();
		let tucked = b3("tu0");
		db.correct(
			"anna",
			&[tucked],
			None,
			"Keep these where they are.",
			Said {
				shelf: Some("keep"),
				..Default::default()
			},
			9,
		)
		.unwrap();
		let ask = |shelf: &str| {
			db.resolve(
				"anna",
				&filter(Filter {
					shelf: Some(shelf.into()),
					..Default::default()
				}),
				&nil(),
			)
			.0
		};
		assert!(
			ask("keep").contains(&"id_tu0".to_string()),
			"{:?}",
			ask("keep")
		);
		assert!(!ask("tuck").contains(&"id_tu0".to_string()));
		assert!(
			ask("tuck").contains(&"id_tu1".to_string()),
			"its pile stands"
		);
	}

	/// **The shelves are derived once per stamp.** Every shelf question
	/// used to re-walk every group, clone every shelved member and pay a
	/// canonical listing and a hash per dir standing on an older prompt —
	/// three times in one `/marks`, once more per shelf clause a view
	/// sends. What keeps the memo honest is `shelves_mark`, so the other
	/// half of this test is that a person's word still moves the answer
	/// the instant it lands.
	#[test]
	fn three_shelf_questions_are_one_walk_and_a_word_still_moves_them() {
		let mut db = shelved_box();
		let ask = |db: &DB| {
			for shelf in ["keep", "tuck", "system"] {
				db.shelf_scored(shelf, WIDEST);
			}
		};
		assert_eq!(db.shelved_derives(), 0, "nothing derives until it is asked");
		ask(&db);
		assert_eq!(db.shelved_derives(), 1, "one request, one walk");
		ask(&db);
		assert_eq!(db.shelved_derives(), 1, "and the next request, none at all");

		let tucked = b3("tu0");
		assert!(db.shelf_scored("tuck", WIDEST).contains_key(&tucked));
		db.correct(
			"anna",
			&[tucked],
			None,
			"Keep these where they are.",
			Said {
				shelf: Some("keep"),
				..Default::default()
			},
			9,
		)
		.unwrap();
		ask(&db);
		assert_eq!(db.shelved_derives(), 2, "a word said is a shelf moved");
		assert!(
			!db.shelf_scored("tuck", WIDEST).contains_key(&tucked),
			"…and the answer moved with it"
		);
	}

	/// **One pass over what people said answers what a walk per word
	/// did.** `/marks` and `/vocabulary` ask about every word the box
	/// knows, and each word used to walk the whole told table — twice
	/// over in `/marks`, once for the scores and once for the told bit —
	/// re-expanding every group-targeted row's members each time. The
	/// inversion has to answer the very same sets: a row that names two
	/// kinds in one breath, a row aimed at a whole pile, a shelf word,
	/// and a word nobody ever said.
	#[test]
	fn one_pass_over_the_told_table_answers_what_a_walk_per_word_did() {
		// The dropped box, because a word aimed at a whole pile needs a pile
		let mut db = shelved_box();
		let (a, b) = (b3("sy0"), b3("ke0"));
		db.correct(
			"anna",
			&[a],
			None,
			"Rosa at the wedding.",
			Said {
				label: Some("wedding"),
				person: Some("rosa"),
				..Default::default()
			},
			1,
		)
		.unwrap();
		let group = db
			.groups()
			.iter()
			.find(|(_, g)| g.owners.contains("anna"))
			.map(|(id, _)| id.clone())
			.expect("anna's own pile");
		db.correct(
			"anna",
			&[],
			Some(&group),
			"Tuck these away.",
			Said {
				shelf: Some("tuck"),
				event: Some("cleanup"),
				..Default::default()
			},
			2,
		)
		.unwrap();
		db.correct(
			"anna",
			&[b],
			None,
			"A cake.",
			Said {
				label: Some("cake"),
				..Default::default()
			},
			3,
		)
		.unwrap();

		let named = db.told_named();
		// The four named fields and their accessors, spelled at their one use.
		#[allow(
			clippy::type_complexity,
			reason = "the named fields and their accessors, spelled at their one use"
		)]
		let fields: [(&str, fn(&crate::told::Told) -> Option<&str>); 4] = [
			("label", |t| t.label.as_deref()),
			("person", |t| t.person.as_deref()),
			("event", |t| t.event.as_deref()),
			("shelf", |t| t.shelf.as_deref()),
		];
		for (kind, field) in fields {
			for word in [
				"wedding",
				"rosa",
				"cleanup",
				"tuck",
				"cake",
				"nobody said it",
			] {
				assert_eq!(
					named.members(kind, word).cloned().unwrap_or_default(),
					db.told_members_named(field, word),
					"{kind}/{word}"
				);
			}
		}
		assert!(
			!named.members("shelf", "tuck").unwrap().is_empty(),
			"a word aimed at a pile reaches the pile's live members"
		);
		assert_eq!(
			named.words().collect::<Vec<_>>(),
			[
				("event", "cleanup"),
				("label", "cake"),
				("label", "wedding"),
				("person", "rosa"),
				("shelf", "tuck"),
			],
			"kind-major, then the word — the order the doors answer in"
		);
	}

	/// **A word aimed at a shared pile reaches its author's own**
	/// (Ruling 3 / S2). A group is owned by *any* member's owner, so one
	/// drop off a shared machine holds housemates' files — and a
	/// correction aimed at the pile used to put anna's label, her event
	/// and her shelf on bob's photo, which `/about` would then refuse to
	/// show him the words for. Every door holds the same fence: the
	/// filter, the search, and the marks.
	#[test]
	fn a_word_aimed_at_a_shared_pile_reaches_only_its_authors_own() {
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		for (i, owner) in ["anna", "bob"].into_iter().enumerate() {
			facts.insert(b3(&format!("{owner:.2}{i}")), Facts {
				kind: "image".into(),
				name: format!("shared_{i}.jpg"),
				media: format!("id_{owner}"),
				owners: [owner.to_string()].into(),
				created: 1000 + i as u64,
				arrived: "drop".into(),
				drop: "d9".into(),
				..Default::default()
			});
		}
		db.replace_facts(facts);
		let pile = "drop/d9";
		assert!(db.groups().contains_key(pile), "{:?}", db.groups().keys());
		db.correct(
			"anna",
			&[],
			Some(pile),
			"Rosa at the wedding.",
			Said {
				label: Some("wedding"),
				person: Some("rosa"),
				..Default::default()
			},
			5,
		)
		.unwrap();

		let ask = |user: &str| {
			db.resolve(
				user,
				&filter(Filter {
					label: Some("wedding".into()),
					..Default::default()
				}),
				&nil(),
			)
			.0
		};
		assert_eq!(ask("anna"), ["id_anna".to_string()], "her own wears it");
		assert_eq!(ask("bob"), Vec::<String>::new(), "his never did");
		assert_eq!(
			db.search("anna", "rosa wedding", search::LIMIT).len(),
			1,
			"her words find her own"
		);
		assert!(
			db.search("bob", "rosa wedding", search::LIMIT).is_empty(),
			"and rank nothing of his"
		);
		let his = db.marks("bob", &nil());
		assert!(
			his.words.iter().all(|w| w.word != "wedding"),
			"{:?}",
			his.words.iter().map(|w| &w.word).collect::<Vec<_>>()
		);
	}

	// ── the marks door (`docs/room.md` §2) ───────────────────────

	/// The colours block — `/colours`' records computation for every
	/// owned record in one pass: a vector places against the fixed basis,
	/// a record with none is absent ("not swept", never "no colour"), and
	/// a housemate's record never rides along. The words half lives with
	/// the door's own tests (`slepau/kurji/src/read.rs`); this one holds
	/// the vector path, which the handler can only reach through a sidecar
	/// file.
	#[test]
	fn marks_carry_a_colour_for_every_owned_vectored_record() {
		let db = seeded();
		let (finances, music) = (crate::near::ANCHORS[0], crate::near::ANCHORS[3]);
		let vecs = Vectors::held(
			[
				// anna's — the finances anchor's own phrase, so the anchor
				// is certain by construction
				(b3("aa"), smuni::embed::embed(finances.1)),
				// bob's — never in anna's answer
				(b3("cc"), smuni::embed::embed(music.1)),
			]
			.into(),
		);
		let m = db.marks("anna", &vecs);
		assert_eq!(m.colours.len(), 1, "bb has no vector and cc isn't anna's");
		let (id, anchor, purity) = &m.colours[0];
		assert_eq!((id.as_str(), *anchor), ("id_a", "finances"));
		assert!(
			(0.9..=1.0).contains(purity),
			"the basis's own phrase is nearly pure, and rounded: {purity}"
		);
	}

	/// **The cursor the door's own doc promised.** Walked a page at a
	/// time, `/marks` lands exactly the whole answer, in exactly the same
	/// order, and stops saying `next` when there is no rest — including
	/// for a label whose own name carries slashes, which the cursor must
	/// keep whole. The colours ride the first page: they are per record,
	/// not per word, and a page of words is not the place to send them
	/// again.
	#[test]
	fn the_marks_cursor_walks_every_word_once_and_then_stops() {
		let mut db = seeded();
		let (a, b) = (b3("aa"), b3("bb"));
		db.set_labels(rendered("wedding", [&a, &b], 1.0));
		db.set_events(rendered("wedding day", [&a], 1.0));
		db.correct(
			"anna",
			&[a],
			None,
			"That's Rosa, and it's a receipt.",
			Said {
				person: Some("rosa"),
				label: Some("finances/receipts"),
				..Default::default()
			},
			1,
		)
		.unwrap();
		let vecs =
			Vectors::held([(a, smuni::embed::embed(crate::near::ANCHORS[0].1))].into());
		let whole = db.marks("anna", &vecs);
		assert!(whole.next.is_none(), "the whole answer names no next page");
		assert!(whole.words.len() > 2, "{} words", whole.words.len());
		assert!(!whole.colours.is_empty());

		// One scored word, flattened — the test's own row shape.
		#[allow(
			clippy::type_complexity,
			reason = "one scored word flattened, spelled where the test builds its rows"
		)]
		let flat = |m: &Marks| -> Vec<(&'static str, String, Vec<(String, f32, bool)>)> {
			m.words
				.iter()
				.map(|w| (w.kind, w.word.clone(), w.marks.clone()))
				.collect()
		};
		let mut walked = Vec::new();
		let mut after: Option<String> = None;
		for page in 0.. {
			assert!(page < 20, "a cursor that never advances is a loop");
			let answer = db.marks_after("anna", &vecs, after.as_deref(), 2);
			if after.is_none() {
				assert_eq!(answer.colours, whole.colours, "page one carries them");
			} else {
				assert!(answer.colours.is_empty(), "and no page after it does");
			}
			walked.extend(flat(&answer));
			match answer.next {
				Some(cursor) => after = Some(cursor),
				None => break,
			}
		}
		assert_eq!(walked, flat(&whole), "the pages are the answer, in order");
		// The label with slashes in its name comes back whole
		let cursor = format!("label/{}", "finances/receipts");
		let after = db.marks_after("anna", &vecs, Some(&cursor), 50);
		assert!(
			after
				.words
				.iter()
				.all(|w| (w.kind, w.word.as_str()) > ("label", "finances/receipts")),
			"{:?}",
			flat(&after)
		);
		// A kind alone starts at that kind
		let people = db.marks_after("anna", &vecs, Some("person"), 50);
		assert!(
			people.words.iter().all(|w| w.kind >= "person"),
			"{:?}",
			flat(&people)
		);
	}

	/// **One request's `near` clauses, through the doors.** The doors gather
	/// a request's `near` clauses and score them in one pass
	/// ([`DB::near_sets`] → `near_scored_many`); each filter's answer must
	/// still come back in request order, at its own threshold, and be the
	/// very set the clause answered alone — and the two reducers over those
	/// sets (the gate's AND and the order's weighted mean) must see the same
	/// ones.
	#[test]
	fn several_near_clauses_answer_what_each_clause_answered_alone() {
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		let mut held = BTreeMap::new();
		for (i, (name, text)) in [
			(
				"invoice_acme_0342.pdf",
				"Invoice 0342. Acme Supply Co, 14 Mill Lane. Billed to the studio.",
			),
			(
				"statement_2024_03.pdf",
				"Statement of account for March 2024. Opening balance 120.00.",
			),
			(
				"01 - Intro.mp3",
				"Chapter one. The house on Calle Mayor had been empty all winter.",
			),
		]
		.into_iter()
		.enumerate()
		{
			let b3 = b3(&format!("{i:02x}"));
			facts.insert(b3, Facts {
				kind: "document".into(),
				name: name.into(),
				media: format!("id_{i}"),
				owners: ["anna".to_string()].into(),
				..Default::default()
			});
			held.insert(b3, smuni::embed::embed(text));
		}
		db.replace_facts(facts);
		let vecs = Vectors::held(held);
		let invoice = db
			.facts_iter()
			.find(|(_, f)| f.name == "invoice_acme_0342.pdf")
			.map(|(b3, _)| *b3)
			.unwrap();
		let word = |w: &str, threshold: Option<f32>| Filter {
			near: Some(Near {
				seed: crate::near::Seed::Word(w.into()),
				threshold,
			}),
			..Default::default()
		};
		// The same word twice (one must answer exactly the other's set),
		// the same word at a floor of its own, a record, and a word nobody
		// wrote down
		let filters = vec![
			word("invoice", None),
			word("invoice", None),
			word("invoice", Some(0.2)),
			Filter {
				near: Some(Near {
					seed: crate::near::Seed::Item(invoice.to_string()),
					threshold: None,
				}),
				..Default::default()
			},
			word("money", None),
		];
		let clause = |n: &Near, loose: bool| db.near_scored(n, loose, &vecs);
		let media = |set: BTreeMap<B3, f32>, sorted: bool| -> Vec<(String, f32)> {
			let mut out: Vec<(String, f32)> = set
				.into_iter()
				.filter_map(|(b3, score)| {
					db.get(&b3)
						.filter(|f| f.owners.contains("anna"))
						.map(|f| (f.media.clone(), score))
				})
				.collect();
			if sorted {
				out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
			}
			out
		};

		// `/members`: one set per filter, in request order
		let sets = db.members("anna", &filters, &vecs).0;
		assert_eq!(sets.len(), filters.len());
		for (nth, f) in filters.iter().enumerate() {
			let want = media(clause(f.near.as_ref().unwrap(), false), true);
			assert_eq!(sets[nth], want, "filter {nth}");
		}

		// `/resolve`: the gate's AND over those sets
		let mut acc: Option<BTreeMap<B3, f32>> = None;
		for f in &filters {
			let set = clause(f.near.as_ref().unwrap(), false);
			acc = Some(match acc {
				Some(prev) => gate_scores(&prev, &set),
				None => set,
			});
		}
		assert_eq!(
			db.resolve("anna", &filters, &vecs).0,
			media(acc.unwrap_or_default(), false)
				.into_iter()
				.map(|(id, _)| id)
				.collect::<Vec<_>>()
		);

		// `/closest`: the order's rank over the same clauses at the widest
		// floor
		let loose: Vec<BTreeMap<B3, f32>> = filters
			.iter()
			.map(|f| clause(f.near.as_ref().unwrap(), true))
			.collect();
		assert_eq!(
			db.closest("anna", &filters, &vecs).0,
			media(rank_scores(&loose), true)
		);
	}
}
