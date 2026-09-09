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
/// `crate::resolve`'s text filter is the same match, one door over.
pub(crate) fn hits(field: &str, token: &str) -> bool {
	field
		.to_lowercase()
		.split(|c: char| !c.is_alphanumeric())
		.any(|w| w.starts_with(token))
}

impl DB {
	/// `GET /search?q=` — `[ { media, b3, name, caption, score } ]`, best
	/// first. Every token must land somewhere for a row to answer at all.
	pub fn search(&self, user: &str, q: &str, limit: usize) -> Vec<Value> {
		let tokens = tokens(q);
		if tokens.is_empty() {
			return Vec::new();
		}
		let limit = limit.clamp(1, LIMIT_MAX);
		// The words people said, and the tier-2 labels, by content — built
		// once per query; both are small next to facts. A group-targeted
		// correction (seam 3's `POST /correct`) expands to its live
		// members here too — the words ride wherever the pile does.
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
		// Labels rank at the facets' own floor: a rendered label the box is
		// half sure of is real enough to *keep* (`crate::pass`), and not
		// real enough to outrank a name a person actually wrote. The
		// rules' own labels stand beside them — `screenshot` is a word to
		// search by, and on a box with no model it is the only one.
		let mut labels: HashMap<&B3, Vec<&str>> = HashMap::new();
		for (label, members) in self.labels() {
			for (b3, score) in members {
				if *score >= crate::tier2::LABEL_FLOOR {
					labels.entry(b3).or_default().push(label);
				}
			}
		}
		for (label, members) in self.rule_labels() {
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
}
