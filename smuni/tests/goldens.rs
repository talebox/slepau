//! The goldens are the contract (`smuni/tests/fixtures/README.md`).
//!
//! **The reference wins. If smuni disagrees with a golden, smuni is
//! wrong.** These three files record what model2vec 0.9.0 — the official
//! implementation, the one the model card tells you to use — actually did
//! to 57 texts chosen to sit on every edge the tokenizer has: accents both
//! composed and decomposed, CJK, emoji with joiners, the 100-character
//! word cap at 99/100/101/300, control characters, `[CLS]`-shaped
//! literals, a script the vocabulary has never seen, and the empty string.
//!
//! Two gates, and neither has any give in it:
//!
//! - **ids, byte-equal.** Both lists: what the tokenizer alone produces
//!   over the whole text (`ids_raw`), and what the model actually looks up
//!   after the character cap, the `[UNK]` drop and the 512 cut (`ids`).
//! - **embeddings, cosine ≥ 0.999.** The goldens come from the Hub's f32
//!   weights and we compute from f16, so bit-equality is impossible; the
//!   measured headroom is cosine ≥ 0.999999975. **A failure here is logic,
//!   not precision** — widening the tolerance would only hide it.

use std::{collections::HashMap, time::Instant};

use serde::Deserialize;
use smuni::{
	embed::{DIMS, embed, token_ids},
	tokenizer::WordPiece,
	vectors::cosine,
};

const CORPUS: &str = include_str!("fixtures/corpus.json");
const TOKENS: &str = include_str!("fixtures/tokens.json");
const EMBEDDINGS: &str = include_str!("fixtures/embeddings.json");

const VOCAB: &str = include_str!("../model/potion-base-8M/vocab.tsv");

#[derive(Deserialize)]
struct Corpus {
	texts: Vec<Text>,
}

#[derive(Deserialize)]
struct Text {
	id: String,
	text: String,
	note: String,
	chars: usize,
	char_truncated: bool,
	catches_char_cap: bool,
	unk_dropped: usize,
	token_truncated: bool,
	tokens: usize,
	zero_vector: bool,
}

#[derive(Deserialize)]
struct Tokens {
	tokens: Vec<TokenRow>,
}

#[derive(Deserialize)]
struct TokenRow {
	id: String,
	ids_raw: Vec<u32>,
	tokens_raw: Vec<String>,
	ids: Vec<u32>,
}

#[derive(Deserialize)]
struct Embeddings {
	dims: usize,
	embeddings: Vec<EmbeddingRow>,
}

#[derive(Deserialize)]
struct EmbeddingRow {
	id: String,
	embedding: Vec<f32>,
}

fn corpus() -> Vec<Text> { serde_json::from_str::<Corpus>(CORPUS).unwrap().texts }

fn tokens() -> HashMap<String, TokenRow> {
	serde_json::from_str::<Tokens>(TOKENS)
		.unwrap()
		.tokens
		.into_iter()
		.map(|r| (r.id.clone(), r))
		.collect()
}

/// Seam 2's gate: the tokenizer alone, over the whole text, no special
/// tokens, no caps — byte-equal ids *and* byte-equal token strings, which
/// is the stronger claim (it catches a right id reached by a wrong split).
#[test]
fn the_tokenizer_agrees_with_the_reference() {
	let wp = WordPiece::new(VOCAB);
	let golden = tokens();
	let mut checked = 0;
	for t in corpus() {
		let row = &golden[&t.id];
		let got = wp.tokenize(&t.text);
		let ids: Vec<u32> = got.iter().map(|x| x.id).collect();
		let strs: Vec<&str> = got.iter().map(|x| x.text).collect();
		assert_eq!(ids, row.ids_raw, "{}: {} — ids", t.id, t.note);
		assert_eq!(strs, row.tokens_raw, "{}: {} — tokens", t.id, t.note);
		checked += 1;
	}
	assert_eq!(checked, 57, "the whole corpus, not part of it");
}

/// Seam 3's first gate: what the model actually looks up. Three steps the
/// tokenizer knows nothing about sit between the two lists — the 3072
/// character cut, the `[UNK]` filter, and the 512 cap — and each has a
/// fixture that catches it being skipped.
#[test]
fn the_model_looks_up_what_the_reference_looked_up() {
	let golden = tokens();
	for t in corpus() {
		let row = &golden[&t.id];
		assert_eq!(token_ids(&t.text), row.ids, "{}: {}", t.id, t.note);
	}
}

/// Seam 3's gate. Cosine, not equality: the goldens came through the Hub's
/// f32 weights and we come through f16.
#[test]
fn the_embeddings_agree_with_the_reference() {
	let golden: Embeddings = serde_json::from_str(EMBEDDINGS).unwrap();
	assert_eq!(golden.dims, DIMS);
	let by_id: HashMap<&str, &Vec<f32>> = golden
		.embeddings
		.iter()
		.map(|r| (r.id.as_str(), &r.embedding))
		.collect();
	let mut worst = (2.0f32, String::new());
	for t in corpus() {
		let want = by_id[t.id.as_str()];
		let got = embed(&t.text);
		assert_eq!(got.len(), DIMS, "{}", t.id);
		if t.zero_vector {
			assert!(
				want.iter().all(|x| *x == 0.0),
				"{}: the golden is zero",
				t.id
			);
			assert_eq!(got, vec![0f32; DIMS], "{}: {} — exactly zero", t.id, t.note);
			continue;
		}
		let cos = cosine(&got, want);
		assert!(
			cos >= 0.999,
			"{}: {} — cosine {cos} against the reference. The headroom is \
			 0.999999975; this is logic, not precision.",
			t.id,
			t.note
		);
		if cos < worst.0 {
			worst = (cos, t.id.clone());
		}
	}
	assert!(worst.0 > 0.9999, "worst was {} on {}", worst.0, worst.1);
}

/// The corpus records *why* each text is interesting — how long it is, how
/// many tokens survived, whether the character cap bit, how many `[UNK]`s
/// were dropped. Agreeing with the reference's reasons, and not only with
/// its answers, is what says we got there the same way.
#[test]
fn the_corpus_notes_describe_what_we_do() {
	let wp = WordPiece::new(VOCAB);
	let golden = tokens();
	let (mut zero, mut capped, mut caught) = (0, 0, 0);
	let (mut truncated, mut dropped) = (0, 0);
	for t in corpus() {
		let row = &golden[&t.id];
		assert_eq!(t.text.chars().count(), t.chars, "{}: characters", t.id);
		let ours = token_ids(&t.text);
		assert_eq!(ours.len(), t.tokens, "{}: tokens that survived", t.id);
		assert_eq!(ours.is_empty(), t.zero_vector, "{}: nothing to say", t.id);
		assert_eq!(
			row.ids_raw.iter().filter(|i| **i == 1).count(),
			t.unk_dropped,
			"{}: [UNK]s dropped",
			t.id
		);
		// what skipping the character cap would have given
		let naive: Vec<u32> = wp
			.tokenize(&t.text)
			.iter()
			.map(|x| x.id)
			.filter(|i| *i != 1)
			.take(512)
			.collect();
		assert_eq!(naive != ours, t.catches_char_cap, "{}: the cap", t.id);
		zero += t.zero_vector as usize;
		capped += t.char_truncated as usize;
		caught += t.catches_char_cap as usize;
		truncated += t.token_truncated as usize;
		dropped += (t.unk_dropped > 0) as usize;
	}
	assert_eq!(zero, 7, "seven of the 57 have nothing to say");
	assert_eq!(capped, 2, "two texts are cut by the character cap");
	assert_eq!(caught, 1, "only one of them notices — the rest is spaces");
	assert_eq!(truncated, 1, "one text is cut at 512 tokens");
	assert_eq!(dropped, 15, "fifteen texts drop at least one [UNK]");
}

/// Not a gate — a number for the record, and now literally so.
/// `docs/smuni.md` quotes upstream at ~8,000 texts/s single-threaded and
/// claims ours has less work to do. A wall clock is not a thing a test
/// suite can assert on: the floor was loose, and a machine building three
/// other crates at once still tripped it. So it is `#[ignore]`d — the
/// print is the whole point, and it is one command away:
///
/// ```text
/// cargo test -p smuni --test goldens -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a wall clock is a number for the record, not a gate"]
fn embedding_is_fast_enough_to_do_in_a_sweep() {
	let texts: Vec<String> = corpus().into_iter().map(|t| t.text).collect();
	// warm the vocabulary map, which is built once and then shared
	embed("warm");
	let rounds = 20;
	let start = Instant::now();
	let mut sink = 0f32;
	for _ in 0..rounds {
		for t in &texts {
			sink += embed(t)[0];
		}
	}
	let elapsed = start.elapsed();
	let n = rounds * texts.len();
	let chars = texts.iter().map(|t| t.chars().count()).sum::<usize>() * rounds;
	let per_s = n as f64 / elapsed.as_secs_f64();
	println!(
		"embed: {n} texts ({chars} characters) in {elapsed:?} — {per_s:.0} texts/s, \
		 {:.1} µs each, {:.1}M characters/s",
		elapsed.as_secs_f64() * 1e6 / n as f64,
		chars as f64 / elapsed.as_secs_f64() / 1e6
	);
	assert!(sink.is_finite(), "the work was real, not optimized away");
}
