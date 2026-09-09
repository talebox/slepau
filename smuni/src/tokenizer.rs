//! WordPiece, BERT-uncased, as the reference runs it (`docs/smuni.md`,
//! "The tokenizer"; the contract is `smuni/tests/fixtures/README.md`).
//! Pure: a vocabulary in, token ids out. No file, no model, no state.
//!
//! The order of operations, which is most of the work:
//!
//! 1. **Added tokens first, against the raw text.** `[PAD] [UNK] [CLS]
//!    [SEP] [MASK]` are matched before anything is cleaned or lowercased,
//!    case-sensitively, and mid-word — so `[CLS]` in a text *is* token 2,
//!    `[cls]` is four ordinary tokens, and `x[SEP]y` is three pieces. Each
//!    piece between them is normalized on its own, so a match also stops a
//!    word from joining across it.
//! 2. **Clean.** Control characters and U+FFFD are *deleted*, not
//!    replaced, which joins whatever sat on either side: `before\0after`
//!    is one word. Only tab, newline and carriage return become spaces.
//! 3. **Pad han with spaces**, so each ideograph is its own word. Kana and
//!    Hangul are not han and are not padded.
//! 4. **Decompose, drop the nonspacing marks, then lowercase** — in that
//!    order, which is why `İ` is `i` and not `i̇`, and why Hangul comes
//!    apart into jamo.
//! 5. **Split on whitespace, then split off every punctuation character.**
//! 6. **Greedy longest-match** per word, `##` on every piece after the
//!    first; a word over 100 characters, or one no split covers, is
//!    `[UNK]`.
//!
//! No `[CLS]`/`[SEP]` is ever added: the reference tokenizes with
//! `add_special_tokens=False`, and this tokenizer has no other mode.
//! Dropping the `[UNK]`s and cutting to 512 ids belong to the model, not
//! to the tokenizer — see [`crate::embed`].

use std::collections::HashMap;

use crate::unicode::{decompose_stripped, is_cjk, is_control, is_punctuation};

/// The tokens matched literally in the raw text, before any normalizing.
/// They are the vocabulary's first five rows, in row order.
pub const ADDED_TOKENS: [&str; 5] = ["[PAD]", "[UNK]", "[CLS]", "[SEP]", "[MASK]"];

/// What every piece after the first carries. `playing` is `play` `##ing`.
pub const CONTINUING_SUBWORD_PREFIX: &str = "##";

/// A word longer than this is `[UNK]` whole — it is never split, however
/// well the vocabulary would have covered it. Counted in characters.
pub const MAX_INPUT_CHARS_PER_WORD: usize = 100;

/// The unknown token's id in *this* vocabulary, which renumbers the
/// specials: `[PAD]`=0, `[UNK]`=1, `[CLS]`=2, `[SEP]`=3, `[MASK]`=4. The
/// 100 a BERT reader expects belongs to a different vocabulary, and
/// `tokenizer.json`'s leftover post-processor still claims 101/102 for
/// `[CLS]`/`[SEP]` — stale, and never reached.
pub const UNK_ID: u32 = 1;

/// One token: the row it looked up, and the vocabulary entry it matched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token<'v> {
	/// The row in the vocabulary — the embedding's index.
	pub id: u32,
	/// The vocabulary entry, `##` and all. `[UNK]` for what didn't match.
	pub text: &'v str,
}

/// A WordPiece vocabulary, ready to tokenize against.
///
/// Built from the vocabulary file's text: one token per line, in row
/// order, so a token's line number is its id. Duplicate lines keep the
/// first id, which is what a lookup would have found anyway.
pub struct WordPiece<'v> {
	vocab: HashMap<&'v str, u32>,
	unk: Token<'v>,
	rows: usize,
	/// The longest entry, in bytes, so the greedy match starts from the
	/// longest end that could match rather than from the end of the word.
	longest: usize,
}

impl<'v> WordPiece<'v> {
	/// Reads a vocabulary: one token per line, row order. Blank lines
	/// count as rows — the file's line numbering is the contract, so
	/// nothing is skipped and nothing is trimmed.
	pub fn new(vocab: &'v str) -> Self {
		let mut map: HashMap<&'v str, u32> = HashMap::with_capacity(32 * 1024);
		let (mut rows, mut longest) = (0, 0);
		for (i, line) in vocab.lines().enumerate() {
			map.entry(line).or_insert(i as u32);
			longest = longest.max(line.len());
			rows = i + 1;
		}
		let unk = Token {
			id: map.get("[UNK]").copied().unwrap_or(UNK_ID),
			text: "[UNK]",
		};
		Self {
			vocab: map,
			unk,
			rows,
			longest,
		}
	}

	/// How many rows the vocabulary has — lines, not distinct tokens. It
	/// is also how many rows the weight matrix must have.
	pub fn rows(&self) -> usize { self.rows }

	/// One token's row, if the vocabulary has it.
	pub fn id(&self, token: &str) -> Option<u32> { self.vocab.get(token).copied() }

	/// The whole text, tokenized. This is the tokenizer alone: every token
	/// the text produced, `[UNK]`s included, however many there are.
	///
	/// ```
	/// # use smuni::tokenizer::WordPiece;
	/// let wp = WordPiece::new("[PAD]\n[UNK]\n[CLS]\n[SEP]\n[MASK]\nplay\n##ing\n.\n");
	/// let ids: Vec<u32> = wp.tokenize("Playing.").iter().map(|t| t.id).collect();
	/// assert_eq!(ids, vec![5, 6, 7]);
	/// ```
	pub fn tokenize(&self, text: &str) -> Vec<Token<'v>> {
		let mut out = Vec::new();
		let mut buf = String::new();
		let mut piece = String::with_capacity(self.longest);
		for part in split_added_tokens(text) {
			match part {
				Piece::Added(t) => out.push(Token {
					id: self.id(t).unwrap_or(self.unk.id),
					text: self
						.vocab
						.get_key_value(t)
						.map_or(self.unk.text, |(k, _)| k),
				}),
				Piece::Raw(s) => {
					buf.clear();
					normalize(s, &mut buf);
					for word in words(&buf) {
						self.word_piece(word, &mut piece, &mut out);
					}
				},
			}
		}
		out
	}

	/// Greedy longest-match over one word, `##` on every piece but the
	/// first. All or nothing: if any tail of the word has no entry, the
	/// whole word is `[UNK]` — the pieces already matched are thrown away.
	fn word_piece(&self, word: &str, piece: &mut String, out: &mut Vec<Token<'v>>) {
		if word.chars().count() > MAX_INPUT_CHARS_PER_WORD {
			out.push(self.unk);
			return;
		}
		let mark = out.len();
		let mut start = 0;
		while start < word.len() {
			// no entry is longer than the longest one, so start there and
			// not at the end of the word
			let mut end = word.len().min(start + self.longest.max(1));
			while !word.is_char_boundary(end) {
				end -= 1;
			}
			piece.clear();
			if start > 0 {
				piece.push_str(CONTINUING_SUBWORD_PREFIX);
			}
			let base = piece.len();
			piece.push_str(&word[start..end]);
			let found = loop {
				if let Some((k, id)) = self.vocab.get_key_value(piece.as_str()) {
					break Some((*k, *id, end));
				}
				if end == start {
					break None;
				}
				// back off one character, never one byte — and a shorter
				// candidate is a prefix of this one, so truncate it
				end -= 1;
				while !word.is_char_boundary(end) {
					end -= 1;
				}
				piece.truncate(base + (end - start));
			};
			match found {
				Some((text, id, e)) => {
					out.push(Token { id, text });
					start = e;
				},
				None => {
					out.truncate(mark);
					out.push(self.unk);
					return;
				},
			}
		}
	}
}

/// A slice of the raw text: either one of the five added tokens, matched
/// literally, or everything between two of them.
enum Piece<'t> {
	Added(&'t str),
	Raw(&'t str),
}

/// Splits the raw text on the added tokens, before anything touches it.
/// Case-sensitive, and no word boundary is required. A `[` that starts no
/// added token is ordinary text and does not break the run.
fn split_added_tokens(text: &str) -> Vec<Piece<'_>> {
	let mut out = Vec::new();
	let (mut run, mut i) = (0usize, 0usize);
	while i < text.len() {
		// safe to scan bytes: `[` cannot appear inside a multi-byte char
		if text.as_bytes()[i] == b'[' {
			if let Some(tok) = ADDED_TOKENS.iter().find(|t| text[i..].starts_with(**t)) {
				if i > run {
					out.push(Piece::Raw(&text[run..i]));
				}
				out.push(Piece::Added(tok));
				i += tok.len();
				run = i;
				continue;
			}
		}
		i += 1;
	}
	if run < text.len() {
		out.push(Piece::Raw(&text[run..]));
	}
	out
}

/// Clean, pad han, decompose, drop marks, lowercase — one pass, because
/// each step is a function of one character and the next never undoes the
/// last.
fn normalize(text: &str, out: &mut String) {
	let mut decomposed = String::with_capacity(4);
	for c in text.chars() {
		// ASCII is most text, and carries no mark and no decomposition
		if c.is_ascii() {
			match c {
				'\t' | '\n' | '\r' | ' ' => out.push(' '),
				c if c.is_ascii_control() => {},
				c => out.push(c.to_ascii_lowercase()),
			}
			continue;
		}
		if is_control(c) {
			continue;
		}
		if c.is_whitespace() {
			out.push(' ');
			continue;
		}
		let han = is_cjk(c);
		if han {
			out.push(' ');
		}
		decomposed.clear();
		decompose_stripped(c, &mut decomposed);
		for d in decomposed.chars() {
			out.extend(d.to_lowercase());
		}
		if han {
			out.push(' ');
		}
	}
}

/// The pre-tokenizer: whitespace splits and is dropped, punctuation splits
/// and is kept as a word of its own.
fn words(text: &str) -> Vec<&str> {
	let mut out = Vec::new();
	let mut start = None;
	for (i, c) in text.char_indices() {
		if c.is_whitespace() || is_punctuation(c) {
			if let Some(s) = start.take() {
				out.push(&text[s..i]);
			}
			if is_punctuation(c) {
				out.push(&text[i..i + c.len_utf8()]);
			}
		} else if start.is_none() {
			start = Some(i);
		}
	}
	if let Some(s) = start {
		out.push(&text[s..]);
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A vocabulary small enough to reason about, in the real one's row
	/// order: the five added tokens first, then whatever a test needs.
	fn vocab() -> &'static str {
		"[PAD]\n[UNK]\n[CLS]\n[SEP]\n[MASK]\n!\n[\n]\n.\nx\ny\na\nb\nc\ncl\n##s\n\
		 play\n##ing\n##ed\ned\nbefore\n##af\n##ter\nafter\ncafe\nzero\n##width\n\
		 ##joiner\nthe\ntest\n"
	}

	fn ids(text: &str) -> Vec<u32> {
		WordPiece::new(vocab())
			.tokenize(text)
			.iter()
			.map(|t| t.id)
			.collect()
	}

	fn toks(text: &str) -> Vec<&'static str> {
		WordPiece::new(vocab())
			.tokenize(text)
			.iter()
			.map(|t| t.text)
			.collect()
	}

	#[test]
	fn greedy_longest_match_walks_the_word() {
		assert_eq!(toks("playing"), ["play", "##ing"]);
		assert_eq!(toks("Playing"), ["play", "##ing"], "lowercased first");
		assert_eq!(toks("play ing"), ["play", "[UNK]"], "##ing needs a stem");
	}

	#[test]
	fn a_word_no_split_covers_is_unk_whole() {
		// `play` matches, but `zz` never will — the matched piece is
		// thrown away with the rest
		assert_eq!(toks("playzz"), ["[UNK]"]);
	}

	#[test]
	fn the_hundred_character_cap_is_the_whole_word() {
		assert_eq!(toks(&"a".repeat(100)), ["[UNK]"], "at the cap, still tried");
		assert_eq!(toks(&"a".repeat(101)), ["[UNK]"], "over it, not even tried");
		// and it counts characters, not bytes
		assert_eq!(toks(&"é".repeat(101)), ["[UNK]"]);
	}

	#[test]
	fn added_tokens_match_the_raw_text_before_anything_else() {
		assert_eq!(ids("[CLS]"), [2], "matched literally");
		assert_eq!(toks("[cls]"), ["[", "cl", "##s", "]"], "case-sensitive");
		assert_eq!(toks("x[SEP]y"), ["x", "[SEP]", "y"], "mid-word");
		// the piece after an added token starts a fresh word, so `ed`
		// and not `##ed` — the reference does this too (`special_midword`)
		assert_eq!(toks("[MASK]ed"), ["[MASK]", "ed"]);
	}

	#[test]
	fn clean_text_deletes_and_so_joins_a_word() {
		assert_eq!(toks("before\u{0}after"), ["before", "##af", "##ter"]);
		assert_eq!(toks("zero\u{200b}width"), ["zero", "##width"], "zero width");
		assert_eq!(
			toks("before after"),
			["before", "after"],
			"a space does not"
		);
		assert_eq!(toks("before\tafter"), ["before", "after"], "nor a tab");
	}

	#[test]
	fn accents_come_off_and_punctuation_splits() {
		assert_eq!(toks("café"), ["cafe"]);
		assert_eq!(toks("cafe\u{301}"), ["cafe"], "decomposed too");
		assert_eq!(toks("a.b"), ["a", ".", "b"]);
		assert_eq!(toks("!!"), ["!", "!"], "each one on its own");
	}

	#[test]
	fn nothing_in_makes_nothing_out() {
		assert!(ids("").is_empty());
		assert!(ids("   ").is_empty());
		assert!(ids("\u{0}\u{7}").is_empty(), "controls leave no word");
	}

	#[test]
	fn a_bracket_that_starts_nothing_does_not_split_a_word() {
		// `[` is punctuation, so it splits anyway — but the halves must
		// still be normalized as one piece, which this proves by the
		// continuation
		assert_eq!(toks("be[fore"), ["[UNK]", "[", "[UNK]"]);
		assert_eq!(toks("[UNK[MASK]"), ["[", "[UNK]", "[MASK]"], "backtrack");
	}
}
