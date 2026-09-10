//! Search — `GET /search?q=` (`docs/lanli.md`, "The look, told facts and
//! search"): the asker's contents ranked by plain case-insensitive token
//! match over everything the librarian knows in words — the name, the
//! look's caption, tags and readable text, what people told it, and the
//! labels. A hit in someone's own words (told) or the caption outranks a
//! hit in the file name. No embeddings yet — tier 3's vectors may join the
//! ranking later; the door's shape stays.
//!
//! Scoped at query time like every view: one household index, per-user
//! visibility.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::db::{B3, DB};

/// The default and the ceiling on rows answered.
pub const LIMIT: usize = 50;
pub const LIMIT_MAX: usize = 500;

/// The weights — what a token hit in each field is worth. A told text and
/// the caption outrank the name on purpose: the name is what the machine
/// said; those are what the picture *is*.
const W_TOLD: u32 = 5;
const W_CAPTION: u32 = 4;
const W_TAG: u32 = 3;
const W_SEEN_TEXT: u32 = 2;
const W_LABEL: u32 = 2;
const W_NAME: u32 = 1;

/// Lowercase words, deduped, in order — what both sides are cut into.
pub fn tokens(q: &str) -> Vec<String> {
	let mut out: Vec<String> = Vec::new();
	for t in q
		.to_lowercase()
		.split(|c: char| !c.is_alphanumeric())
		.filter(|t| !t.is_empty())
	{
		if !out.iter().any(|o| o == t) {
			out.push(t.to_string());
		}
	}
	out
}

/// Does any word of `field` start with `token`? (`lake` finds `lakes`,
/// `paddle` finds `paddle boat`; `ake` finds nothing.) `pub(crate)`:
/// `crate::resolve`'s text filter is the same match, one door over, and
/// `crate::near`'s literal floor is a third.
///
/// **It allocates nothing, and it has to stay that way.** This is the
/// match primitive under three full-corpus walks, and it used to lower a
/// *copy* of every field it was handed — the name, the caption, the
/// tags, and whole OCR blobs — once per token per record. At a corpus
/// worth talking about that is millions of transient strings per
/// question, built and thrown away under the read guard while every
/// other door waits. The fold happens a char at a time here instead,
/// against a `token` the caller has already lowered ([`tokens`]).
///
/// It answers exactly what lowering the copy answered, with one
/// deliberate exception: `str::to_lowercase` folds a final `Σ` to `ς` by
/// reading the letters around it, which no per-char fold can see. A
/// field carrying one takes the old allocating path — rare enough to
/// cost nothing, and the alternative would be to quietly answer
/// something new.
pub(crate) fn hits(field: &str, token: &str) -> bool {
	// `"".split(…)` yields one empty piece and every piece starts with
	// the empty needle: nothing asked has always matched everything.
	if token.is_empty() {
		return true;
	}
	// What is left of the token in the word being read; `None` once this
	// word has disagreed, a fresh token again at every boundary.
	let mut rest = Some(token.chars());
	for c in field.chars() {
		if c == 'Σ' {
			return lowered_hits(&field.to_lowercase(), token);
		}
		for folded in c.to_lowercase() {
			if !folded.is_alphanumeric() {
				rest = Some(token.chars());
				continue;
			}
			let Some(r) = rest.as_mut() else { continue };
			match r.next() {
				// Every char of the token landed, in order, from a word's
				// own start — which is what `starts_with` said
				Some(want) if want == folded => {
					if r.as_str().is_empty() {
						return true;
					}
				},
				_ => rest = None,
			}
		}
	}
	false
}

/// [`hits`] over an already-lowered field — the definition, kept for the
/// one field the fast path hands back (see its `Σ` note).
fn lowered_hits(lowered: &str, token: &str) -> bool {
	lowered
		.split(|c: char| !c.is_alphanumeric())
		.any(|w| w.starts_with(token))
}

impl DB {
	/// Every word people said, by the content it reaches — one pass over
	/// the told table, each group-targeted row expanded through the live
	/// groups exactly once, because the words ride wherever the pile
	/// does. `crate::resolve`'s text clause asks the same question, so it
	/// reads the same inversion rather than building a second one.
	pub(crate) fn told_texts(&self) -> HashMap<&B3, Vec<&str>> {
		let groups = self.groups();
		let mut told: HashMap<&B3, Vec<&str>> = HashMap::new();
		for t in self.told().values() {
			if !t.b3s.is_empty() {
				for b3 in &t.b3s {
					told.entry(b3).or_default().push(&t.text);
				}
			} else if let Some(g) = t.group.as_deref().and_then(|g| groups.get(g)) {
				for b3 in &g.members {
					told.entry(b3).or_default().push(&t.text);
				}
			}
		}
		told
	}

	/// `GET /search?q=` — `[ { media, b3, name, caption, score } ]`, best
	/// first. Every token must land somewhere for a row to answer at all.
	pub fn search(&self, user: &str, q: &str, limit: usize) -> Vec<Value> {
		let tokens = tokens(q);
		if tokens.is_empty() {
			return Vec::new();
		}
		let limit = limit.clamp(1, LIMIT_MAX);
		// The words people said, and the tier-2 labels, by content — built
		// once per query; both are small next to facts.
		let told = self.told_texts();
		// Labels rank at the facets' own floor: a rendered label the box is
		// half sure of is real enough to *keep* (`crate::pass`), and not
		// real enough to outrank a name a person actually wrote. The
		// rules' own labels stand beside them — `screenshot` is a word to
		// search by, and on a box with no model it is the only one.
		//
		// **Only a label the question could match ever expands.** A label
		// no token touches answers nothing for any record, so inverting
		// its whole membership was a walk of the entire label index per
		// query to find the handful of names that mattered.
		let mut labels: HashMap<&B3, Vec<&str>> = HashMap::new();
		for (label, members) in self.labels() {
			if !tokens.iter().any(|t| hits(label, t)) {
				continue;
			}
			for (b3, score) in members {
				if *score >= crate::tier2::LABEL_FLOOR {
					labels.entry(b3).or_default().push(label);
				}
			}
		}
		for (label, members) in self.rule_labels() {
			if !tokens.iter().any(|t| hits(label, t)) {
				continue;
			}
			for b3 in members {
				labels.entry(b3).or_default().push(label);
			}
		}

		let mut scored: Vec<(u32, &B3, &crate::db::Facts)> = Vec::new();
		for (b3, f) in self.facts_iter() {
			if !f.owners.contains(user) {
				continue;
			}
			let mut score = 0u32;
			for token in &tokens {
				let mut best = 0;
				if told
					.get(b3)
					.is_some_and(|texts| texts.iter().any(|t| hits(t, token)))
				{
					best = best.max(W_TOLD);
				}
				if hits(&f.caption, token) || hits(&f.tagged, token) {
					best = best.max(W_CAPTION);
				}
				if f.tags.iter().any(|t| hits(t, token)) {
					best = best.max(W_TAG);
				}
				if hits(&f.seen_text, token) || hits(&f.heard, token) {
					best = best.max(W_SEEN_TEXT);
				}
				if f.labels.iter().any(|l| hits(l, token))
					|| labels
						.get(b3)
						.is_some_and(|ls| ls.iter().any(|l| hits(l, token)))
				{
					best = best.max(W_LABEL);
				}
				if hits(&f.name, token) {
					best = best.max(W_NAME);
				}
				if best == 0 {
					score = 0;
					break;
				}
				score += best;
			}
			if score > 0 {
				scored.push((score, b3, f));
			}
		}
		scored.sort_by(|a, b| {
			b.0
				.cmp(&a.0)
				.then(a.2.name.cmp(&b.2.name))
				.then(a.1.cmp(b.1))
		});
		scored
			.into_iter()
			.take(limit)
			.map(|(score, b3, f)| {
				json!({
					"media": f.media,
					"b3": b3,
					"name": f.name,
					"caption": f.caption,
					"score": score,
				})
			})
			.collect()
	}
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use super::*;
	use crate::db::Facts;

	fn fact(name: &str, owner: &str, caption: &str, tags: &[&str]) -> Facts {
		Facts {
			kind: "image".into(),
			name: name.into(),
			media: format!("id_{name}"),
			owners: [owner.to_string()].into(),
			caption: caption.into(),
			tags: tags.iter().map(|t| t.to_string()).collect(),
			..Default::default()
		}
	}

	#[test]
	fn words_outrank_names_and_scope_holds() {
		let mut db = DB::default();
		let mut new = BTreeMap::new();
		// A photo whose NAME says lake…
		new.insert(
			"aa".repeat(32),
			fact("lake_house.jpg", "anna", "A red barn in a field.", &[
				"barn",
			]),
		);
		// …one whose CAPTION says lake…
		new.insert(
			"bb".repeat(32),
			fact(
				"IMG_0001.jpg",
				"anna",
				"A paddle boat floats on a lake.",
				&["lake", "boat"],
			),
		);
		// …and bob's, which mentions lakes everywhere
		new.insert(
			"cc".repeat(32),
			fact("lake.jpg", "bob", "A lake.", &["lake"]),
		);
		db.replace_facts(new);
		// …and one anna TOLD about
		db.tell("anna", &["aa".repeat(32)], "grandma's lake trip", 7)
			.unwrap();

		let rows = db.search("anna", "Lake", LIMIT);
		let names: Vec<&str> = rows.iter().map(|r| r["name"].as_str().unwrap()).collect();
		assert_eq!(
			names,
			["lake_house.jpg", "IMG_0001.jpg"],
			"told beats caption beats name; bob's never shows: {rows:?}"
		);
		assert!(rows[0]["score"].as_u64() > rows[1]["score"].as_u64());
		assert_eq!(rows[1]["caption"], "A paddle boat floats on a lake.");
		assert!(rows[1]["media"].as_str().is_some());

		// Every token must land: "paddle grandma" is nowhere together
		assert!(db.search("anna", "paddle grandma", LIMIT).is_empty());
		// A word prefix finds; a mid-word fragment doesn't
		assert_eq!(db.search("anna", "padd", LIMIT).len(), 1);
		assert!(db.search("anna", "addle", LIMIT).is_empty());
		// Nothing asked, nothing answered
		assert!(db.search("anna", " , ", LIMIT).is_empty());
		assert_eq!(db.search("anna", "lake", 1).len(), 1, "the limit holds");
		assert_eq!(db.search("nadie", "lake", LIMIT).len(), 0);
	}

	/// What [`hits`] was before it stopped allocating: lower the whole
	/// field, split it, `starts_with`. The definition the fast path has
	/// to keep answering — a fold is only correct against something.
	fn lowercased_hits(field: &str, token: &str) -> bool {
		field
			.to_lowercase()
			.split(|c: char| !c.is_alphanumeric())
			.any(|w| w.starts_with(token))
	}

	/// **The fold answers what the copy answered.** [`hits`] no longer
	/// lowers a copy of every field it tests, and a search that finds
	/// something new is a bug however much faster it got. The table is
	/// the strings that make case folding interesting: ASCII, accents,
	/// Turkish's two I's, German's ß, CJK, the ligatures that fold to two
	/// letters, Greek's context-folded final sigma — and an empty needle,
	/// which has always matched everything.
	#[test]
	fn the_char_fold_answers_what_the_lowercased_copy_answered() {
		let fields = [
			"",
			" ",
			"lake_house.jpg",
			"A paddle boat floats on a lake.",
			"CAFÉ Élan",
			"café",
			"İstanbul ISTANBUL ıspanak IŞIK",
			"Straße STRASSE GROẞ",
			"日本語 東京タワー 写真",
			"ΟΔΟΣ Σίσυφος ΣΣ ΑΣ",
			"ǅungla ǄUNGLA ǆungla",
			"  ,,,  ",
			"ÅNGSTRÖM Ångström",
			"🙂 smile.png",
		];
		// One string, because a list of thirty needles is a page of them
		let needles = "lake paddle padd cafe café caf élan elan istanbul i ı \
			işik isik ispanak strasse straße gross groß 日本語 日 東京 写真 οδος \
			οδοσ ας ǆungla ångström ångstro smile png zzz";
		for field in fields {
			// The empty needle first (a split never yields it), then the
			// field's own tokens, which is the shape every door asks in
			let own = tokens(field);
			let asked = std::iter::once("")
				.chain(needles.split_whitespace())
				.chain(own.iter().map(String::as_str));
			for token in asked {
				assert_eq!(
					hits(field, token),
					lowercased_hits(field, token),
					"{field:?} × {token:?}"
				);
			}
		}
		// …and the answers themselves, so the table can never drift into
		// agreeing about the wrong thing
		assert!(hits("A paddle boat", "padd"), "a word's own start finds it");
		assert!(
			!hits("A paddle boat", "addle"),
			"a fragment mid-word does not"
		);
		assert!(hits("CAFÉ Élan", "café"), "the accent folds");
		assert!(
			hits("lake", ""),
			"nothing asked has always matched everything"
		);
		assert!(hits("", ""), "…including of nothing");
		let greek = tokens("ΟΔΟΣ");
		assert!(hits("ΟΔΟΣ", &greek[0]), "the final sigma the copy folds");
	}
}
