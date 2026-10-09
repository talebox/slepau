//! potion-base-8M, from the Hub's f32 safetensors to the two files smuni
//! ships (`docs/smuni.md`, "The shape on disk and in the binary").
//!
//! Dev-only, and deliberately checkable: download the pinned revision
//! yourself, run this, and compare what it prints against `MODEL.toml`.
//! If the sha256s match, the bytes in git are the bytes the Hub served.
//!
//! ```sh
//! rev=bf8b056651a2c21b8d2565580b8569da283cab23
//! base=https://huggingface.co/minishlab/potion-base-8M/resolve/$rev
//! mkdir hf && cd hf
//! for f in model.safetensors tokenizer.json config.json vocab.txt README.md; do
//!   curl -L -O "$base/$f"
//! done
//! cargo run -p smuni --example convert -- hf
//! ```
//!
//! Nothing here needs a `safetensors` crate: the container is 8 bytes of
//! little-endian header length, a JSON header, then the raw tensors, and
//! `serde_json` reads the middle. Nor a `half` crate — the f16 codec is
//! [`smuni::vectors`], the same one the sidecar has always used, so the
//! weights and the vectors round-trip through identical arithmetic.
//! sha256 is 60 lines below, for the same reason.

use std::{
	error::Error,
	fs,
	path::{Path, PathBuf},
	time::{SystemTime, UNIX_EPOCH},
};

use serde_json::Value;
use smuni::{
	rules::civil_ymd,
	vectors::{f16_to_f32, f32_to_f16},
};

/// The revision these bytes came from. Pinned, never `main` — a moving
/// ref would make every sha256 below a lie the next time someone looks.
const REPO: &str = "minishlab/potion-base-8M";
const REVISION: &str = "bf8b056651a2c21b8d2565580b8569da283cab23";
const IDENTITY: &str = "potion-base-8M-f16";
/// The token cap the reference's `encode` applies by default. Part of the
/// version contract: change it and every vector is a different question.
const MAX_LENGTH: usize = 512;

fn main() -> Result<(), Box<dyn Error>> {
	let mut args = std::env::args().skip(1);
	let hf = PathBuf::from(
		args
			.next()
			.ok_or("usage: cargo run -p smuni --example convert -- <hf dir> [out dir]")?,
	);
	let out = args.next().map(PathBuf::from).unwrap_or_else(|| {
		Path::new(env!("CARGO_MANIFEST_DIR")).join("model/potion-base-8M")
	});

	let (rows, dims, floats) = read_embeddings(&hf.join("model.safetensors"))?;
	println!("safetensors says {rows} rows x {dims} dims, f32");
	let tok = Tokenizer::read(&hf.join("tokenizer.json"))?;
	if tok.vocab.len() != rows {
		return Err(
			format!(
				"{} tokens but {rows} rows — not the same model",
				tok.vocab.len()
			)
			.into(),
		);
	}

	fs::create_dir_all(&out)?;
	let weights: Vec<u8> = floats
		.iter()
		.flat_map(|x| f32_to_f16(*x).to_le_bytes())
		.collect();
	let vocab = tok.vocab.join("\n") + "\n";
	fs::write(out.join("weights.f16le"), &weights)?;
	fs::write(out.join("vocab.tsv"), vocab.as_bytes())?;

	// The claim `docs/smuni.md` makes — "f16 loses nothing a cosine cares
	// about" — with a number under it, over every row.
	let back: Vec<f32> = weights
		.as_chunks::<2>()
		.0
		.iter()
		.map(|b| f16_to_f32(u16::from_le_bytes([b[0], b[1]])))
		.collect();
	let (max_err, mean_err, min_cos) = drift(&floats, &back, dims);

	let sources = hashed_sources(&hf)?;
	let w_sha = sha256(&weights);
	let v_sha = sha256(vocab.as_bytes());
	let model_toml = provenance(
		rows,
		dims,
		&tok,
		&sources,
		&w_sha,
		weights.len(),
		&v_sha,
		vocab.len(),
		max_err,
		min_cos,
	);
	fs::write(out.join("MODEL.toml"), model_toml.as_bytes())?;

	println!("\nsource files, as downloaded:");
	for (name, sha, len) in &sources {
		println!("  {sha}  {len:>9}  {name}");
	}
	println!("\nwrote {}:", out.display());
	println!("  {w_sha}  {:>9}  weights.f16le", weights.len());
	println!("  {v_sha}  {:>9}  vocab.tsv", vocab.len());
	println!("  {:>64}  {:>9}  MODEL.toml", "(prose)", model_toml.len());
	println!(
		"\nf16 round trip: max abs err {max_err:.3e}, mean {mean_err:.3e}, \
		 worst per-row cosine {min_cos:.9}"
	);
	Ok(())
}

// ── the safetensors container ──────────────────────────────────────────

/// 8 bytes of little-endian header length, that many bytes of JSON, then
/// the raw little-endian tensors at the offsets the header names.
fn read_embeddings(path: &Path) -> Result<(usize, usize, Vec<f32>), Box<dyn Error>> {
	let raw = fs::read(path)?;
	let len = u64::from_le_bytes(raw.get(..8).ok_or("not a safetensors file")?.try_into()?)
		as usize;
	let body = 8 + len;
	let header: Value = serde_json::from_slice(
		raw
			.get(8..body)
			.ok_or("header runs past the end of the file")?,
	)?;
	let t = header.get("embeddings").ok_or("no `embeddings` tensor")?;
	match t["dtype"].as_str() {
		Some("F32") => {},
		other => return Err(format!("embeddings are {other:?}, expected F32").into()),
	}
	let shape: Vec<usize> = t["shape"]
		.as_array()
		.ok_or("no shape")?
		.iter()
		.map(|v| v.as_u64().unwrap_or(0) as usize)
		.collect();
	let [rows, dims] = shape[..] else {
		return Err(format!("embeddings are {shape:?}, expected two dimensions").into());
	};
	let off = &t["data_offsets"];
	let (lo, hi) = (
		off[0].as_u64().ok_or("no data_offsets")? as usize,
		off[1].as_u64().ok_or("no data_offsets")? as usize,
	);
	if hi - lo != rows * dims * 4 {
		return Err("data_offsets disagree with the shape".into());
	}
	let bytes = raw
		.get(body + lo..body + hi)
		.ok_or("the tensor runs past the end of the file")?;
	let floats = bytes
		.as_chunks::<4>()
		.0
		.iter()
		.map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
		.collect();
	Ok((rows, dims, floats))
}

// ── tokenizer.json, for the vocab and the contract MODEL.toml records ──

struct Tokenizer {
	/// Tokens in row order — `tokenizer.json`'s id map, inverted.
	vocab: Vec<String>,
	unk_id: usize,
	prefix: String,
	max_chars_per_word: usize,
	lowercase: bool,
	strip_accents: String,
	clean_text: bool,
	chinese_chars: bool,
	/// The median token length in *characters*, which is what the
	/// reference multiplies by `MAX_LENGTH` to pre-truncate a text.
	median_len: usize,
}

impl Tokenizer {
	fn read(path: &Path) -> Result<Self, Box<dyn Error>> {
		let j: Value = serde_json::from_slice(&fs::read(path)?)?;
		let m = &j["model"];
		let map = m["vocab"].as_object().ok_or("no vocab in tokenizer.json")?;
		let mut vocab = vec![String::new(); map.len()];
		let mut seen = vec![false; map.len()];
		for (token, id) in map {
			let id = id.as_u64().ok_or("a vocab id is not a number")? as usize;
			if id >= vocab.len() || seen[id] {
				return Err(format!("vocab id {id} is out of range or repeated").into());
			}
			// A tab or a newline in a token would make vocab.tsv ambiguous.
			// There are none in a BERT vocab; refuse rather than guess.
			if token.contains(['\t', '\n', '\r']) {
				return Err(format!("token {token:?} carries a tab or a newline").into());
			}
			vocab[id] = token.clone();
			seen[id] = true;
		}
		let unk = m["unk_token"].as_str().unwrap_or("[UNK]");
		let unk_id = vocab
			.iter()
			.position(|t| t == unk)
			.ok_or("the vocab has no unknown token")?;
		let n = &j["normalizer"];
		let mut lens: Vec<usize> = vocab.iter().map(|t| t.chars().count()).collect();
		lens.sort_unstable();
		// The reference takes numpy's median (the mean of the two middle
		// values when the count is even) and truncates it to an int.
		let mid = (lens[lens.len() / 2 - 1] + lens[lens.len() / 2]) as f64 / 2.0;
		Ok(Self {
			unk_id,
			prefix: m["continuing_subword_prefix"].as_str().unwrap_or("").into(),
			max_chars_per_word: m["max_input_chars_per_word"].as_u64().unwrap_or(0) as usize,
			lowercase: n["lowercase"].as_bool().unwrap_or(false),
			strip_accents: match n["strip_accents"].as_bool() {
				Some(b) => b.to_string(),
				// null means "follow lowercase" — BERT's own rule
				None => format!("null (follows lowercase, so {})", n["lowercase"]),
			},
			clean_text: n["clean_text"].as_bool().unwrap_or(false),
			chinese_chars: n["handle_chinese_chars"].as_bool().unwrap_or(false),
			median_len: mid as usize,
			vocab,
		})
	}
}

// ── what f16 costs ─────────────────────────────────────────────────────

/// Max and mean absolute error, and the worst cosine between a row in f32
/// and the same row after the round trip. The cosine is the number that
/// matters: an embedding is only ever compared by angle.
fn drift(a: &[f32], b: &[f32], dims: usize) -> (f64, f64, f64) {
	let (mut max, mut sum) = (0.0f64, 0.0f64);
	for (x, y) in a.iter().zip(b) {
		let e = (*x as f64 - *y as f64).abs();
		max = max.max(e);
		sum += e;
	}
	let mut min_cos = 1.0f64;
	for (ra, rb) in a.chunks_exact(dims).zip(b.chunks_exact(dims)) {
		let (mut dot, mut na, mut nb) = (0.0f64, 0.0f64, 0.0f64);
		for (x, y) in ra.iter().zip(rb) {
			dot += *x as f64 * *y as f64;
			na += (*x as f64).powi(2);
			nb += (*y as f64).powi(2);
		}
		if na > 0.0 && nb > 0.0 {
			min_cos = min_cos.min(dot / (na.sqrt() * nb.sqrt()));
		}
	}
	(max, sum / a.len() as f64, min_cos)
}

// ── provenance ─────────────────────────────────────────────────────────

/// Every file in the download, hashed, so `MODEL.toml` names sources a
/// stranger can re-fetch and re-check.
// The provenance row — (path, hash, size) — is the example's own shape.
#[allow(
	clippy::type_complexity,
	reason = "the provenance rows, spelled where the example builds them"
)]
fn hashed_sources(dir: &Path) -> Result<Vec<(String, String, u64)>, Box<dyn Error>> {
	let mut out = Vec::new();
	let mut stack = vec![dir.to_path_buf()];
	while let Some(d) = stack.pop() {
		for e in fs::read_dir(&d)? {
			let p = e?.path();
			if p.is_dir() {
				stack.push(p);
				continue;
			}
			let bytes = fs::read(&p)?;
			let name = p
				.strip_prefix(dir)
				.unwrap_or(&p)
				.to_string_lossy()
				.replace('\\', "/");
			out.push((name, sha256(&bytes), bytes.len() as u64));
		}
	}
	out.sort();
	Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn provenance(
	rows: usize,
	dims: usize,
	tok: &Tokenizer,
	sources: &[(String, String, u64)],
	w_sha: &str,
	w_len: usize,
	v_sha: &str,
	v_len: usize,
	max_err: f64,
	min_cos: f64,
) -> String {
	let secs = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map(|d| d.as_secs())
		.unwrap_or(0);
	let (y, m, d) = civil_ymd(secs);
	let mut s = String::new();
	s.push_str(&format!(
		"# potion-base-8M, as smuni ships it.\n\
		 #\n\
		 # Written by `cargo run -p smuni --example convert -- <hf dir>`. Every\n\
		 # number below is computed from the files it read — re-run it against a\n\
		 # fresh download of the revision and the sha256s must come back the same.\n\
		 # Only `converted` moves, and it records the UTC day the committed bytes\n\
		 # were made, not the day you checked them.\n\
		 \n\
		 [source]\n\
		 repo = \"{REPO}\"\n\
		 revision = \"{REVISION}\"\n\
		 url = \"https://huggingface.co/{REPO}/tree/{REVISION}\"\n\
		 license = \"MIT\"\n\
		 distilled_from = \"BAAI/bge-base-en-v1.5\"\n\
		 converted = \"{y:04}-{m:02}-{d:02}\"\n\
		 \n\
		 # The identity string. It is the cache key's model half: swap the model\n\
		 # and every vector re-derives under a new key, while the old sidecar file\n\
		 # simply stops being read. Nothing is ever invalidated by time.\n\
		 [model]\n\
		 identity = \"{IDENTITY}\"\n\
		 rows = {rows}\n\
		 dims = {dims}\n\
		 source_dtype = \"f32\"\n\
		 dtype = \"f16\"\n\
		 endianness = \"little\"\n\
		 row_bytes = {}\n\
		 language = \"English\"\n\
		 \n",
		dims * 2
	));
	s.push_str(&format!(
		"# What half precision costs, measured over all {rows} rows at\n\
		 # conversion. `docs/smuni.md` claims f16 loses nothing a cosine cares\n\
		 # about; this is the number under that claim.\n\
		 [drift]\n\
		 max_abs_error = {max_err:.3e}\n\
		 worst_row_cosine = {min_cos:.9}\n\
		 \n\
		 [artifacts]\n\
		 \"weights.f16le\" = {{ bytes = {w_len}, sha256 = \"{w_sha}\" }}\n\
		 \"vocab.tsv\" = {{ bytes = {v_len}, sha256 = \"{v_sha}\" }}\n\
		 \n\
		 # vocab.tsv is one token per line, row order, LF, and a trailing LF.\n\
		 # No token contains a tab, a newline or a carriage return — verified at\n\
		 # conversion, which refuses to write the file otherwise — so no escaping\n\
		 # is defined and none is needed. It is the Hub's own vocab.txt, byte for\n\
		 # byte; the name says what the file is, not that it was transformed.\n\
		 \n"
	));
	s.push_str(
		"# The tokenizer contract, read off tokenizer.json rather than retyped.\n\
		 # These are the knobs; the order of operations they imply is in\n\
		 # [tokenizer.steps] below.\n\
		 [tokenizer]\n",
	);
	s.push_str(&format!(
		"kind = \"BERT WordPiece, uncased\"\n\
		 lowercase = {}\n\
		 strip_accents = \"{}\"\n\
		 clean_text = {}\n\
		 handle_chinese_chars = {}\n\
		 continuing_subword_prefix = \"{}\"\n\
		 max_input_chars_per_word = {}\n\
		 unk_token = \"[UNK]\"\n\
		 unk_token_id = {}\n\
		 max_length = {MAX_LENGTH}\n\
		 median_token_length = {}\n\
		 char_pre_truncation = {}\n\
		 add_special_tokens = false\n\
		 \n",
		tok.lowercase,
		tok.strip_accents,
		tok.clean_text,
		tok.chinese_chars,
		tok.prefix,
		tok.max_chars_per_word,
		tok.unk_id,
		tok.median_len,
		MAX_LENGTH * tok.median_len,
	));
	s.push_str(&format!(
		"# The reference is model2vec's StaticModel. Where it and a paper (or\n\
		 # docs/smuni.md) disagree, it wins — smuni/tests/fixtures carries the\n\
		 # ids and the vectors it produced, and they are the gate. Four of these\n\
		 # steps are not what a naive reading of the doc would give you; they are\n\
		 # marked.\n\
		 [tokenizer.steps]\n\
		 order = [\n\
		 \x20 \"1. cut the text to {} characters — max_length x median_token_length \
		 (SURPRISE: a character cap, applied before tokenizing, by code point)\",\n\
		 \x20 \"2. match the added tokens ([PAD] [UNK] [CLS] [SEP] [MASK]) in the \
		 raw text, case-sensitively and mid-word (SURPRISE: this happens before \
		 lowercasing, so [CLS] matches and [cls] does not)\",\n\
		 \x20 \"3. clean: DELETE control characters and U+FFFD outright, turn tab, \
		 newline and carriage return into spaces (SURPRISE: deleting joins the \
		 halves of a word — 'before\\\\u0000after' is one word)\",\n\
		 \x20 \"4. pad every CJK character with spaces, so each becomes its own \
		 word (kana and Hangul are outside the ranges)\",\n\
		 \x20 \"5. NFD and drop every nonspacing mark, THEN lowercase — in that \
		 order (this also decomposes Hangul syllables into jamo)\",\n\
		 \x20 \"6. split on whitespace, then split off each punctuation character\",\n\
		 \x20 \"7. per word: over {} characters becomes [UNK]; otherwise greedy \
		 longest-match WordPiece with '{}' continuations, and [UNK] if no split \
		 covers it\",\n\
		 \x20 \"8. drop every [UNK] (SURPRISE: they are removed, not embedded — a \
		 text of nothing but unknown words has no tokens at all)\",\n\
		 \x20 \"9. keep the first {MAX_LENGTH} ids\",\n\
		 ]\n\
		 \n\
		 [embed]\n\
		 steps = \"look up one row per id, take the mean over ids, divide by the \
		 L2 norm plus 1e-32\"\n\
		 empty = \"no ids means the zero vector — callers read that as 'nothing to \
		 say', never an error\"\n\
		 per_token_weights = \"none — the safetensors carries one tensor, and \
		 config.json's apply_zipf is a distillation-time flag, already baked into \
		 these rows\"\n\
		 \n",
		MAX_LENGTH * tok.median_len,
		tok.max_chars_per_word,
		tok.prefix,
	));
	s.push_str("# Every file of the revision, as downloaded.\n[sources]\n");
	for (name, sha, len) in sources {
		s.push_str(&format!(
			"\"{name}\" = {{ bytes = {len}, sha256 = \"{sha}\" }}\n"
		));
	}
	s
}

// ── sha256 ─────────────────────────────────────────────────────────────
// FIPS 180-4, 60 lines, no dependency. The same call vectors.rs made for
// f16: a codec this small is cheaper to own than to import.

const K: [u32; 64] = [
	0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
	0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
	0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
	0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
	0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
	0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
	0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
	0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
	0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
	0xc67178f2,
];

fn sha256(data: &[u8]) -> String {
	let mut h: [u32; 8] = [
		0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
		0x5be0cd19,
	];
	let whole = data.len() - data.len() % 64;
	for block in data[..whole].as_chunks::<64>().0 {
		compress(&mut h, block);
	}
	// The tail: the rest, a 1 bit, zeros, and the length in bits.
	let mut tail = data[whole..].to_vec();
	tail.push(0x80);
	while tail.len() % 64 != 56 {
		tail.push(0);
	}
	tail.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());
	for block in tail.as_chunks::<64>().0 {
		compress(&mut h, block);
	}
	h.iter().map(|w| format!("{w:08x}")).collect()
}

fn compress(h: &mut [u32; 8], block: &[u8]) {
	let mut w = [0u32; 64];
	for (i, c) in block.as_chunks::<4>().0.iter().enumerate() {
		w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
	}
	for i in 16..64 {
		let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
		let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
		w[i] = w[i - 16]
			.wrapping_add(s0)
			.wrapping_add(w[i - 7])
			.wrapping_add(s1);
	}
	let mut v = *h;
	for i in 0..64 {
		let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
		let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
		let t1 = v[7]
			.wrapping_add(s1)
			.wrapping_add(ch)
			.wrapping_add(K[i])
			.wrapping_add(w[i]);
		let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
		let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
		let t2 = s0.wrapping_add(maj);
		v = [
			t1.wrapping_add(t2),
			v[0],
			v[1],
			v[2],
			v[3].wrapping_add(t1),
			v[4],
			v[5],
			v[6],
		];
	}
	for (a, b) in h.iter_mut().zip(v) {
		*a = a.wrapping_add(b);
	}
}
