//! The embedder: text in, 256 floats out, with the model in the binary
//! (`docs/smuni.md`, "The embedder"). potion-base-8M, a Model2Vec static
//! embedding — one row per vocabulary token, distilled from
//! `BAAI/bge-base-en-v1.5`, English. There is no attention, no runtime and
//! no download: the weights are 15 MB of `.rodata`, so a binary built on a
//! machine with the cable pulled embeds exactly as well as one without.
//!
//! Inference is the whole of it:
//!
//! > tokenize → **cut to 3072 characters first** → **drop every `[UNK]`**
//! > → keep 512 ids → look up one row each → mean → normalize.
//!
//! The two steps in bold are the ones a careful reading of the model's own
//! config files does not give you. The character cap comes from the
//! reference's `encode()` default (`max_length` × `median_token_length`),
//! not from `config.json`, whose `seq_length` of a million would mean no
//! truncation at all. And `[UNK]`s are filtered before any row is touched,
//! so a text of nothing but unknown words has nothing to average and
//! embeds to the zero vector.
//!
//! Two more things `config.json` will tell you that are false here:
//! `apply_zipf` is a distillation-time flag whose re-regularization is
//! already baked into these rows — apply it again and every vector is
//! wrong — and there are no per-token weights to apply it with. The
//! safetensors carried exactly one tensor. **Mean, then normalize, and
//! nothing else.**
//!
//! `smuni/model/potion-base-8M/MODEL.toml` carries the provenance: the
//! revision, the sha256 of every file it was made from, and what half
//! precision cost (worst row cosine 0.999999963).

use lazy_static::lazy_static;

use crate::{tokenizer::WordPiece, vectors::f16_to_f32};

/// The model's identity, and the model half of every cache key derived
/// from it. Swap the model and every vector re-derives under a new key,
/// while the old sidecar file simply stops being read — nothing is ever
/// invalidated by time.
pub const IDENTITY: &str = "potion-base-8M-f16";

/// How many floats a vector has.
pub const DIMS: usize = 256;

/// How many rows the weight matrix has — one per vocabulary token.
pub const ROWS: usize = 29528;

/// The most tokens one text contributes. Ids past it are dropped, after
/// the `[UNK]`s are.
pub const MAX_TOKENS: usize = 512;

/// The reference's own median token length, and the only reason the
/// character cap is 3072. It is not a property of the text.
pub const MEDIAN_TOKEN_LENGTH: usize = 6;

/// The text is cut to this many characters — code points, not bytes —
/// *before* it is tokenized. Invisible on ordinary English, where 3072
/// characters carry well over 512 tokens either way; decisive on anything
/// with long runs of whitespace or punctuation.
pub const CHAR_CAP: usize = MAX_TOKENS * MEDIAN_TOKEN_LENGTH;

/// The weight matrix: `ROWS × DIMS` f16, little-endian, vocabulary order.
static WEIGHTS: &[u8] = include_bytes!("../model/potion-base-8M/weights.f16le");

/// The vocabulary, one token per line, row order. The Hub's own
/// `vocab.txt`, byte for byte.
static VOCAB: &str = include_str!("../model/potion-base-8M/vocab.tsv");

const _: () = assert!(
	WEIGHTS.len() == ROWS * DIMS * 2,
	"weights.f16le is misshapen"
);

lazy_static! {
	/// The vocabulary map, built once. An embed touches a few dozen of the
	/// 29,528 rows, so the weights are never unpacked — only this map is.
	static ref MODEL: WordPiece<'static> = WordPiece::new(VOCAB);
}

/// One text's ids, exactly as the model looks them up: the character cap,
/// then the tokenizer, then every `[UNK]` dropped, then the first 512.
///
/// An empty answer is ordinary — an empty text, whitespace, emoji, a word
/// in a script this English vocabulary has never seen. It means the text
/// had nothing this model can say anything about.
pub fn token_ids(text: &str) -> Vec<u32> {
	let mut ids: Vec<u32> = MODEL
		.tokenize(cut(text, CHAR_CAP))
		.iter()
		.filter(|t| t.id != crate::tokenizer::UNK_ID)
		.map(|t| t.id)
		.collect();
	ids.truncate(MAX_TOKENS);
	ids
}

/// One row of the weight matrix, decoded from half precision on the way
/// past. Rows are decoded per lookup and never cached: an embed touches a
/// few dozen of 29,528, and unpacking the matrix would cost 60 MB of
/// resident f32 in every process for no gain.
fn row(id: u32) -> impl Iterator<Item = f32> {
	let start = id as usize * DIMS * 2;
	WEIGHTS[start..start + DIMS * 2]
		.as_chunks::<2>()
		.0
		.iter()
		.map(|b| f16_to_f32(u16::from_le_bytes([b[0], b[1]])))
}

/// Embeds one text: a unit vector of [`DIMS`] floats, whose cosine against
/// another is how close the two texts mean.
///
/// **A text with nothing to say embeds to the zero vector** — the empty
/// string, whitespace, emoji alone, a script this model has never seen.
/// That is the answer, never an error, and [`crate::vectors::cosine`]
/// reads a zero vector as similar to nothing, including itself.
///
/// ```
/// # use smuni::{embed::embed, vectors::cosine};
/// let a = embed("the cat sat on the mat");
/// let b = embed("a cat was sitting on a mat");
/// assert!(cosine(&a, &b) > 0.8, "the same thing, said twice");
/// assert_eq!(embed(""), vec![0.0; 256], "nothing to say");
/// ```
pub fn embed(text: &str) -> Vec<f32> {
	let ids = token_ids(text);
	let mut sum = vec![0f32; DIMS];
	for id in &ids {
		for (s, w) in sum.iter_mut().zip(row(*id)) {
			*s += w;
		}
	}
	if ids.is_empty() {
		return sum;
	}
	let n = ids.len() as f32;
	let mut norm = 0f32;
	for s in sum.iter_mut() {
		*s /= n;
		norm += *s * *s;
	}
	// the reference's own guard: a vector of all zeros divides by 1e-32,
	// not by nothing
	let norm = norm.sqrt() + 1e-32;
	for s in sum.iter_mut() {
		*s /= norm;
	}
	sum
}

/// The first `max` characters — code points, as the reference counts them.
fn cut(text: &str, max: usize) -> &str {
	match text.char_indices().nth(max) {
		Some((i, _)) => &text[..i],
		None => text,
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::vectors::cosine;

	#[test]
	fn the_artifacts_agree_with_the_shape_they_claim() {
		assert_eq!(WEIGHTS.len(), 15_118_336, "MODEL.toml's byte count");
		assert_eq!(VOCAB.lines().count(), ROWS, "one vocabulary line per row");
		assert_eq!(MODEL.rows(), ROWS, "and the tokenizer counted them");
		let distinct: std::collections::HashSet<&str> = VOCAB.lines().collect();
		assert_eq!(distinct.len(), ROWS, "no two rows share a token");
		assert!(VOCAB.ends_with('\n'), "one token per line, trailing LF");
		for (i, t) in crate::tokenizer::ADDED_TOKENS.iter().enumerate() {
			assert_eq!(MODEL.id(t), Some(i as u32), "{t} is row {i}");
		}
	}

	#[test]
	fn the_character_cap_cuts_by_code_point() {
		assert_eq!(cut("héllo", 3), "hél", "not by byte");
		assert_eq!(cut("hi", 9), "hi", "shorter than the cap is untouched");
		assert_eq!(cut("", 3), "");
		// alpha, four thousand spaces, omega: the reference never sees
		// omega, and neither do we
		let gap = format!("alpha{}omega", " ".repeat(4000));
		assert_eq!(token_ids(&gap).len(), 1, "only alpha survives the cap");
	}

	#[test]
	fn nothing_to_say_is_the_zero_vector() {
		for text in ["", " ", "\u{0}", "\u{1f389}\u{1f38a}\u{2728}", "ᏣᎳᎩ"] {
			assert!(token_ids(text).is_empty(), "{text:?} has no ids");
			assert_eq!(embed(text), vec![0f32; DIMS], "{text:?} is the zero vector");
		}
		assert_eq!(cosine(&embed(""), &embed("")), 0.0, "similar to nothing");
	}

	#[test]
	fn the_unks_are_dropped_not_embedded() {
		// a literal [UNK] is the unknown token, and goes the same way
		assert_eq!(token_ids("[UNK] [MASK] [PAD]"), vec![4, 0]);
		let with = embed("hello ᏣᎳᎩ world");
		let without = embed("hello world");
		assert!(
			cosine(&with, &without) > 0.999,
			"the unknown word added nothing"
		);
	}

	#[test]
	fn the_token_cap_holds() {
		let long = "the librarian keeps no state it did not derive. ".repeat(200);
		assert_eq!(token_ids(&long).len(), MAX_TOKENS);
	}

	#[test]
	fn a_vector_is_a_unit_vector() {
		let v = embed("Talebox is a household box.");
		let norm: f32 = v.iter().map(|x| x * x).sum::<f32>().sqrt();
		assert!((norm - 1.0).abs() < 1e-5, "norm {norm}");
		assert!((cosine(&v, &v) - 1.0).abs() < 1e-5, "a text is itself");
	}

	#[test]
	fn meaning_survives_the_ride() {
		let cat = embed("the cat sat on the mat");
		let cat2 = embed("a cat was sitting on a mat");
		let tax = embed("quarterly corporation tax filing deadline");
		assert!(cosine(&cat, &cat2) > cosine(&cat, &tax), "near beats far");
		// the same row five times is still that row
		assert!(cosine(&embed("test"), &embed("test test test")) > 0.9999);
	}

	#[test]
	fn the_identity_is_the_one_in_the_model_file() {
		let model_toml = include_str!("../model/potion-base-8M/MODEL.toml");
		assert!(
			model_toml.contains(&format!("identity = \"{IDENTITY}\"")),
			"MODEL.toml and the const must name the same model"
		);
	}
}
