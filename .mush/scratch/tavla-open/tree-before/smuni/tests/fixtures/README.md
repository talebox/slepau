# The goldens — smuni's contract

**The reference wins. If smuni disagrees with a golden, smuni is wrong.**

Not the paper, not `docs/smuni.md`, not what a careful reading of
`tokenizer.json` suggests. These files record what the official
implementation actually did to 57 texts, and smuni's job is to agree with
them. A cell that goes red is a finding, never an assertion to soften.

## What produced them

`model2vec`, the Python reference (MinishLab, MIT) — `StaticModel`, the
same class the model card tells you to use — reading the pinned revision
of `minishlab/potion-base-8M` straight off the Hub.

| | |
|---|---|
| model | `minishlab/potion-base-8M` |
| revision | `bf8b056651a2c21b8d2565580b8569da283cab23` |
| model2vec | 0.9.0 |
| tokenizers | 0.23.2 |
| numpy | 2.5.3 |
| python | 3.12.13 |
| produced | 2026-09-09 (UTC) |

```sh
uv venv --python 3.12 venv
uv pip install model2vec numpy tokenizers          # 0.9.0 / 2.5.3 / 0.23.2
rev=bf8b056651a2c21b8d2565580b8569da283cab23
base=https://huggingface.co/minishlab/potion-base-8M/resolve/$rev
mkdir hf && cd hf && for f in model.safetensors tokenizer.json config.json; do
  curl -L -O "$base/$f"
done
cd .. && ./venv/bin/python goldens.py hf            # rewrites the three files
```

`goldens.py` is committed beside them, corpus and all, because a golden
you cannot re-derive is just a number somebody typed. Run it against a
fresh download and the three files must come back byte for byte; if they
don't, either the Hub moved or the reference did, and the fixture header
says which versions these came from. What it does, per text:
`tokenizer.encode(text, add_special_tokens=False)` for `ids_raw`,
`model.tokenize([text], max_length=512)` for `ids`, and
`model.encode([text], max_length=512)` for the vector.

Python is fine here and only here: this is the *reference*, and the
reference is the Python package. Nothing in the crate runs it.

**One text at a time, deliberately.** The reference builds a batch's
answer with `np.stack`, and a text with no tokens contributes
`np.zeros(dim)` — a float64 array. That promotes the whole batch, so every
*other* row in a batch that happens to contain an empty string is
normalized in float64 instead of float32 and lands ~1.5e-8 away (cosine
0.9999999999999998 — nothing, but not nothing enough to hash). Per-text
is the answer that doesn't depend on a fixture's neighbours.

## The files

- **`corpus.json`** — the 57 texts, each with a note saying which edge it
  probes and what the reference did with it: how many characters, how many
  tokens survived, whether the character cap bit, whether any `[UNK]` was
  dropped, whether it truncated at 512, whether it came out the zero
  vector.
- **`tokens.json`** — per text: `ids_raw` and `tokens_raw` (the tokenizer
  alone, over the whole text, no special tokens — **seam 2's gate**), and
  `ids` (what the reference actually looks up, after the character cap,
  the `[UNK]` drop and the 512 cut — **seam 3's gate**).
- **`embeddings.json`** — per text: 256 f32, as JSON numbers. Written at
  full round-trip precision, so parsing to f64 and narrowing to f32 gives
  back the exact float. **Seam 3's gate: cosine ≥ 0.999.**
- **`goldens.py`** — what wrote the other three, and the corpus itself.

## What the reference does that the doc doesn't say

Five things here are not what `docs/smuni.md` describes. Each was found by
running the reference, and each has a fixture that catches it.

1. **A character cap comes before the token cap.** The reference cuts the
   text to `max_length × median_token_length` = `512 × 6` = **3072
   characters** (code points, not bytes) *before* tokenizing. For ordinary
   English it is invisible — 3072 characters carry well over 512 tokens
   either way — so only `char_cap_gap` catches it: `"alpha"`, four
   thousand spaces, `"omega"`. The reference never sees `omega`.
   `corpus.json`'s `catches_char_cap` flags exactly the texts where
   skipping this step changes the answer.
2. **`[UNK]` is dropped, not embedded.** `StaticModel.tokenize` filters
   every unknown id out of the list before any lookup happens. So the mean
   is over the tokens it *knew*, and a text of nothing but unknown words
   has no tokens at all and embeds to the zero vector — `emoji_only`,
   `rare_script_only`, `long_word_101`, `long_word_300`. The doc's "`[UNK]`
   for the rest" describes the tokenizer, and stops one step early.
3. **The unknown token's id is 1, not 100.** This vocab renumbers the
   specials: `[PAD]`=0, `[UNK]`=1, `[CLS]`=2, `[SEP]`=3, `[MASK]`=4. (The
   leftover `post_processor` in `tokenizer.json` still claims `[CLS]`=101
   and `[SEP]`=102 — stale, and harmless only because the reference passes
   `add_special_tokens=False` and never runs it.)
4. **Added tokens match the raw text, case-sensitively, mid-word.**
   Before any normalizing: `[CLS]` in a text *is* token 2, `[cls]` is
   `[`,`cl`,`##s`,`]`, and `x[SEP]` is two tokens. A tokenizer that
   lowercases first and then does WordPiece gets all three wrong —
   `cls_literal`, `cls_lowercase`, `special_midword`, `unk_literal`.
5. **`clean_text` deletes; it does not replace.** Control characters and
   `U+FFFD` are removed outright, which *joins* whatever was on either
   side: ``"before\0after"`` is one word, `before ##af ##ter`. Only tab,
   newline and carriage return become spaces. Zero-width space, joiner and
   non-joiner are format characters, so they vanish the same way —
   `null_byte`, `control_chars`, `zero_width`, `replacement_char`.

And two more the doc gets right but is easy to get wrong from the config:

- **Accents are stripped**, even though `strip_accents` is `null` in
  `tokenizer.json`. Null means "follow `lowercase`", and lowercase is on.
  NFD and NFC forms of the same word give identical ids — `accent_nfc`
  and `accent_nfd` are that assertion. The strip runs *before* the
  lowercase, and it also decomposes Hangul syllables into jamo, which is
  why `cjk_korean` looks the way it does.
- **There is no per-token weighting at inference.** `config.json` carries
  `apply_zipf = true`, but that is a distillation-time flag — the SIF/zipf
  re-regularization is already baked into these rows. The safetensors
  holds one tensor, `embeddings`; there is no `weights` and no `mapping`.
  Mean, then normalize, and nothing else.

## What the corpus is made of

Plain English and paragraphs; NFC and NFD of the same accented line;
uppercase accents; stacked combining marks; punctuation runs and
punctuation-only; apostrophes and hyphens inside words; smart quotes;
maths and currency symbols; Chinese, Japanese, Korean and a Latin/han
mix; emoji plain, ZWJ-family and skin-tone; zero-width characters; the
100-character word cap at 99, 100, 101 and 300; whitespace leading,
trailing, interior and alone; control characters and a NUL; dates, money,
a URL, a POSIX path, a Windows path, a proquint; `[CLS]`-shaped literals;
a Cherokee line the vocab has never seen; five scripts on one line; a text
long enough to truncate; and the empty string.

Seven of the 57 embed to the zero vector. That is the contract, not a
gap: **an empty text embeds to the zero vector, and a caller reads that as
"nothing to say", never an error.**

## Headroom

The goldens come from the Hub's f32 weights. smuni computes from the f16
weights in `smuni/model/potion-base-8M/`, so the two can never be
bit-equal — the gate is cosine ≥ 0.999. Taking the same ids through the
committed f16 rows gives **cosine ≥ 0.999999975** against every golden
here, worst case. Seven nines of headroom: if a cell fails, it failed on
logic, not on precision.
