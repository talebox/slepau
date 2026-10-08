//! **One matching rule, written once.** Two server halves grep the words a
//! person typed: chunk's `/search` over a note's title and body, and tavla's
//! conversation search over a chat's name and the messages on its visible
//! path. This module is the rule both of them ask, and
//! `web/common/utils/match.js` (`words`, `holds`) is the same rule in JS,
//! for the browser's own filtering — keep the two in step.
//!
//! It is the rule `slepau/lanli/src/search.rs` already implements
//! (`tokens`/`hits`), lifted out of that crate so the household has one
//! answer instead of three that drift.

/// The query as words: lowercased, split on every char that is not a letter
/// or a digit, empty pieces dropped, deduped preserving first appearance.
///
/// **A word is what a person would point at**, not a term: `lake_house.jpg`
/// is *lake*, *house*, *jpg* — and what a caller typed is never a pattern.
/// `(`, `[` and `\` are only more punctuation to split on, which is what
/// keeps a search box from being an injection, a crash, or a 400.
///
/// The fold is `str::to_lowercase`. **Accents are not folded**: `café` is
/// not `cafe`. Folding them would silently merge two notes into one answer,
/// and the normalization that would do it is a dependency this box does not
/// carry.
///
/// `web/common/utils/match.js::words` is this function.
pub fn words(query: &str) -> Vec<String> {
	let mut out: Vec<String> = Vec::new();
	for word in query
		.to_lowercase()
		.split(|c: char| !c.is_alphanumeric())
		.filter(|word| !word.is_empty())
	{
		if !out.iter().any(|seen| seen == word) {
			out.push(word.to_string());
		}
	}
	out
}

/// Does `field` hold `words`? Every word must be the **start of some word of
/// the lowercased field** — an AND, never a substring: `lake` finds `lakes`
/// and `lake_house.jpg`; `ake` finds nothing; `stale wrong` finds a field
/// that holds both, and one word landing twice is one word.
///
/// An empty `words` holds nothing, because nothing was asked — the caller
/// that wants a wildcard has to say so itself. It is also the caller's word
/// list, not a query: hand it [`words`]' own answer.
///
/// Case is folded — [`words`] already lowered the query side; the field is
/// folded here. Accents are not, as [`words`] says.
///
/// `web/common/utils/match.js::holds` is this function.
pub fn holds(field: &str, words: &[String]) -> bool {
	if words.is_empty() {
		return false;
	}
	let field = field.to_lowercase();
	words.iter().all(|word| {
		field
			.split(|c: char| !c.is_alphanumeric())
			.any(|f| f.starts_with(word.as_str()))
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Cut into words, deduped, in order — case and punctuation are only ever
	/// separators.
	#[test]
	fn words_are_lowercased_split_and_deduped_in_order() {
		assert_eq!(words("Lake, lake LAKE!"), ["lake"]);
		assert_eq!(words("lake house lake_house.jpg"), ["lake", "house", "jpg"]);
		assert_eq!(words("  trip  "), ["trip"], "a trim is a split's own doing");
		assert_eq!(words("..."), Vec::<String>::new(), "nothing asked");
		assert!(words("").is_empty());
	}

	/// The match is a word's own start — shorter finds longer, never the
	/// middle of one.
	#[test]
	fn a_word_matches_a_words_start() {
		assert!(holds("lakes", &words("lake")));
		assert!(holds("lake_house.jpg", &words("lake")));
		assert!(!holds("lakes", &words("ake")), "mid-word is not a word");
		assert!(!holds("lake_house.jpg", &words("ke_house")));
	}

	/// Every word has to land, or the field is not a hit.
	#[test]
	fn every_word_must_land() {
		assert!(holds("a stale and wrong turn", &words("stale wrong")));
		assert!(!holds("a stale turn", &words("stale wrong")));
		assert!(!holds("the wrong turn", &words("stale wrong")));
		assert!(
			holds("wrong, wrong", &words("wrong wrong")),
			"twice is once"
		);
	}

	/// Nothing asked holds nothing — an empty word list is an empty question,
	/// not a wildcard.
	#[test]
	fn nothing_asked_holds_nothing() {
		assert!(!holds("lake", &words("")));
		assert!(!holds("lake", &words(" , ")));
		assert!(!holds("", &Vec::<String>::new()));
		assert!(
			!holds("", &words("lake")),
			"and an empty field holds no word"
		);
	}

	/// Both sides fold; an accent is a letter, not decoration.
	#[test]
	fn case_folds_and_accents_do_not() {
		assert!(holds("The LAKE House", &words("lake")));
		assert!(holds("the lake house", &words("LAKE")));
		assert!(holds("CAFÉ ÉLAN", &words("café")));
		assert!(!holds("café", &words("cafe")), "café is not cafe");
		assert!(!holds("cafe", &words("café")));
	}

	/// Turkish's dotted capital I lowercases to `i` plus a combining dot,
	/// which is not a letter — so the word is cut in two, and the query and
	/// the field are cut the same way.
	#[test]
	fn the_dotted_capital_i_is_cut_where_it_folds() {
		assert_eq!(words("İstanbul"), ["i", "stanbul"]);
		assert!(holds("İstanbul'da", &words("İstanbul")));
		assert!(!holds("Istanbul", &words("İstanbul")), "İ is not I");
	}
}
