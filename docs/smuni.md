# smuni — derivable meaning, as a crate

> **Status: designed 2026-09-08; seams 1–4 built 2026-09-09, seam 5
> (search's semantic rank) deliberately parked — swept 2026-09-26 at
> `c79826f0`.** Parent: `docs/lanli.md` (the library, whose portable half
> this is). It settles two questions asked together: *which parts of lanli
> generalize beyond the household*, and *how a binary can embed text the moment
> it starts, no matter what or when it's launched*.

smuni (Lojban: *meaning*) is a root-level workspace member beside `client/` and
`pool/` — a library, not a slepau. It carries lanli's deterministic core — the
floor rules, the near-dup ladder, the vector sidecar, the judgment-cache
discipline — plus one new thing: a static text embedder whose weights ride the
binary itself. lanli is its first consumer.

> **smuni computes meaning from facts it is handed. It holds no state, serves no
> door, calls no network, and never refuses to start.**

## What smuni is not — the refusals, up front

- **Not a service.** No axum, no socket, no savefile, no config file. The one
  impurity is the vector sidecar's file, and that takes a path from the caller —
  two doors onto it, and the split is the point. `Sidecar` is the writer (one
  open fd, one running offset, a `&mut` append that makes "one writer" the
  type's business); `VectorFile` is the name rule and a read-only map, because
  opening a `Sidecar` *creates* the file and a read must never bring a file into
  being.
- **Not a model server, and not a model client.** No whisper, no llama, no ONNX
  runtime, no HTTP. The look, the listen and the judgment stay in the
  **library** (`slepau/lanli/`, the contracts), and the loop that runs them is
  kurji's task — behind
  the household's own model rows (`common::models::ask`) — big, optional,
  allowed to be absent. smuni's one model is small enough to be *unconditional*,
  so it is compiled in.
- **Not a downloader, and no new dependencies.** Nothing is fetched at build, at
  boot, or ever — the weights are bytes in the binary, and a build on a machine
  with no network embeds as well as one with. `regex`, `lazy_static`, `serde`,
  `serde_json`, `blake3`, `memmap2` are all already in the workspace; MIH is std
  HashMaps, not a crate.

## What moves — and what stays

Out of the librarian's crate, whole and with their tests: `rules.rs` (tiers 0–1:
kind, dates with provenance, the label rules, Hinnant civil-date math),
`clusters.rs` (the near-dup ladder: Hamming over 64-bit dHash, stem
normalization, cosine + union-find in a size band), `vectors.rs` (the f16 codec
and the flat mmap'd sidecar), and the extracted judgment module (`Judgment {
model, output, tokens, when }`, `blake3(VERSION ‖ input)` keying, the
standing-versions rule — an old answer is borrowed, never mixed — and named
refusals with a TTL vs final).

What stays in the library, because it *is* the household: `groups`,
`arrivals`, `told`, `resolve`, `search`, `profile`/`rhythm`, the store's tables
and walks, and every prompt contract — those key their caches through smuni's
judgment module, nothing more. The loop that drives them (`sweep`, `pass`, the
budgets and the HTTP halves) is kurji's task (`slepau/kurji/src/derive/`).

## The embedder — Model2Vec, vendored

*Embed text whenever launched, no matter what* is the design question this crate
exists to answer. The class of model that makes it possible is the static
embedding — Model2Vec (MinishLab, MIT) distills a sentence transformer into one
vector per vocabulary token, and inference collapses to:

> tokenize → cut to 3072 characters first → drop every `[UNK]` → keep 512 ids →
> look up one row each → mean → normalize.

No attention, no positions, no runtime. The official Rust crate
(`model2vec-rs`, MIT) proves the point at 503 lines — and we vendor its
semantics rather than depend on it: its CLI's `clap` is a non-optional
dependency of the library, its default tokenizer backends drag C (`onig`) or C++
(`esaxx`) into a build that must cross-compile to ARM, and it pins `ndarray`
0.15 plus `half`, `safetensors`, `tokenizers` — five trees for what `vectors.rs`
(the f16 codec is already ours) plus ~200 lines of WordPiece make zero.

### The model: potion-base-8M, at f16

| | |
|---|---|
| source | `minishlab/potion-base-8M`, revision `bf8b056651a2c21b8d2565580b8569da283cab23`, MIT |
| distilled from | `BAAI/bge-base-en-v1.5` |
| shape | 29,528 tokens × 256 dims, f32 on the Hub (30.2 MB) |
| as shipped | f16, little-endian: **15,118,336 bytes** of weights + 219,690 of vocab |
| quality | MTEB ≈ 50 (all-MiniLM-L6-v2 ≈ 56; `potion-base-2M` ≈ 45) |
| speed | ours does **50,000–130,000** texts/s on the fixture corpus (release, one thread) |
| language | **English.** The multilingual sibling is 512 MB — parked below |

f16 loses nothing a cosine cares about: measured over all 7,559,168 values, max
absolute error 1.6e-2, mean 7.7e-4, every value inside half an ulp, and a worst
per-row cosine of **0.999999963** across all 29,528 rows. The weight rows span
[-52.47, 50.28] and 82 % of the values sit outside [-1, 1] — nothing overflows;
f16 tops out at 65504.

### The shape on disk and in the binary

`smuni/model/potion-base-8M/` is committed to git — **15,343,901 bytes, once**;
it changes only on a model swap, and a hermetic offline build is the whole
point. `weights.f16le` (29,528 rows × 256 × 2, vocab order), `vocab.tsv` (the
Hub's own `vocab.txt` byte for byte, one token per line, row order),
`MODEL.toml` (source repo, revision, license, the sha256 **and byte count** of
every source file and artifact, the shape, the identity string, and the
tokenizer contract read off `tokenizer.json` rather than retyped), and
`.gitattributes` (`vocab.tsv -text` — git guesses it *is* text, and a checkout
under `core.autocrlf` would rewrite its line endings and break every hash
above). Both artifacts enter via `include_bytes!`, **one row per lookup** rather
than unpacked at startup — an embed touches a few dozen of 29,528 rows, so a
process does not grow 60 MB resident to embed one sentence. The conversion is a
dev-only example (`cargo run -p smuni --example convert -- <hf dir>`):
safetensors is 8 bytes of header length, a JSON header, then raw little-endian
tensors, and `serde_json` reads it whole.

### The tokenizer — WordPiece, and the steps a paper leaves out

bge-base's tokenizer is BERT-uncased WordPiece, and the order of operations is
most of the work (`smuni/src/tokenizer.rs`): cut the text to **3072
characters** before anything is tokenized, match the five added tokens
literally, clean (which **deletes** control characters and U+FFFD rather than
replacing them), pad each han character, decompose and drop nonspacing marks
**then** lowercase, split off punctuation, greedy longest-match with `##`
continuations, and **drop every `[UNK]`** before keeping the first 512 ids.

Three traps live beside the steps, none visible in a config file: the character
cap is the reference `encode()`'s default argument (`config.json` says
`seq_length: 1000000`, and building from it gives no truncation at all);
`[UNK]`'s id is **1**, not the 100 a BERT reader expects — this vocabulary
renumbers the specials, and `tokenizer.json`'s leftover post-processor still
claims 101/102 for `[CLS]`/`[SEP]`, stale and harmless only because nothing ever
adds them; and `"apply_zipf": true` is a *distillation* flag, already baked into
the rows — applying it at inference applies it twice.

**The golden fixtures are the contract** (`smuni/tests/fixtures/`): 57 texts —
plain, accented in both NFC and NFD, punctuated, CJK, emoji with ZWJ and skin
tones, empty, pathological — with the token ids and the embeddings `model2vec`
0.9.0 produced against the pinned revision. Where a paper, this document and the
reference disagree, **the reference wins**. smuni's gate is byte-equal ids and
cosine ≥ 0.999 (measured headroom ≥ 0.999999975); seven of the 57 embed to the
zero vector, and that is the contract — an empty text embeds to zero and callers
read it as "nothing to say", never an error. `goldens.py` is committed beside
them: a golden you cannot re-derive is a number somebody typed. The tokenizer
was diffed against the live Python reference over **20,951 adversarial texts**
(every decomposable code point, every dropped mark, both sides of all han range
boundaries, all 726 punctuation characters, the word cap in three scripts, the
character cap at 3070–3100, 10,000 random strings): zero mismatches. It is ~380
lines plus ~580 lines of generated character tables, read off the reference's
normalizer over all 1,112,064 code points — and they inherit the reference's
*frozen* Unicode, which is what the identity string is for.

### The version

`potion-base-8M-f16` is the cache key's model half, exactly as lanli's
sidecar-key discipline demands (`near::SIDECAR` is the model half plus
`near::RECIPE_VERSION`): swap the model, and every vector re-derives under the
new key while the old sidecar file stops being read. Nothing is ever invalidated
by time. `IDENTITY` is frozen.

## What wakes in the library

Tier 3 was parked ("no embeddings yet") because embeddings depended on a
household box serving `/v1/embeddings`. The built-in embedder ends the
dependency, and the ladder becomes: **built-in** (`smuni::embed`) — always
present, never refuses, free; then **the household door**
(the embedding row's address, `/v1/embeddings`) — an optional upgrade, a
different model string,
a different sidecar file, embedding *in addition*, and the rungs that want
quality read it first.

`COSINE_THRESHOLD = 0.92` was MiniLM-tuned; lanli picks its own per sidecar,
**measured** against a fixture of true re-exports versus same-topic pairs: the
gap came out **0.770 … 0.947** and the threshold is **0.88**
(`near::NEAR_DUP_COSINE`), biased toward the folds' side because a false fold is
the visible error. Search's shape does not change: the door already said "tier
3's vectors may join the ranking later" — joining is seam 5.

## What must not move

- **The golden fixtures are the tokenizer/embedder contract** — byte-equal ids on
  all 57, cosine ≥ 0.999, the seven zero-vector texts stay zero,
  `IDENTITY = "potion-base-8M-f16"` frozen.
- **Cache-key bytes are sacred**: any change to `canonical_input`, a prompt,
  `record_text` or a head cap is a version bump, and the old key is not read —
  never a silent re-key.
- **`SIDECAR = "potion-base-8M-f16+r1"`** naming discipline plus the compile-time
  model-prefix assert.
- **Thresholds are measured, not tuned by eye**: `NEAR_DUP_COSINE` 0.88 inside
  the 0.770–0.947 gap; `NEAR_LIKE` 0.55; `NEAR_WORD` 0.10; anchors pairwise
  < 0.75. The `near.rs` fixture tests pin all of them — a refactor that moves one
  has changed the model, not the code.
- **`cluster()`'s signature and output**: `Vec<BTreeSet<String>>` (lanli converts
  to its `B3`), ≥ 2 members, deterministic order. MIH and banding change freely
  behind it.
- **Zero vector = "nothing to say", never an error**, end to end.

## Seams — each pays alone

1. **The crate stands — built 2026-09-09.** `smuni/` joins the workspace as a
   library six workspace crates deep, no new dependency and no door;
   `rules`/`clusters`/`vectors` moved whole with their 17 tests, the judgment
   module was extracted new, and lanli's imports updated at every call site, no
   re-export shim. Two things stayed behind deliberately: the sidecar key's own
   version (`near::RECIPE_VERSION`) and the lease's content+cap skip
   (`derive::pass::LEASE_TOO_BIG`). Zero behavior change — every byte of every cache key
   is what it was.
2. **The tokenizer — built 2026-09-09.** `smuni/src/tokenizer.rs` over
   `smuni/src/unicode.rs`'s generated tables. Gate: the 57 goldens and the
   20,951-text diff.
3. **The weights ride — built 2026-09-09.** `smuni::embed::embed(&str) ->
   Vec<f32>` answers a unit vector, or zero for a text with nothing to say; the
   conversion example reproduces all three committed artifacts byte for byte.
   Gate: cosine ≥ 0.999 on all 57, and a build with the network cable pulled
   embeds on first launch.
4. **Tier 3 wakes — built 2026-09-09.** the loop embeds its text evidence
   with the built-in model on every box, no door, no budget, no configuration
   (`kurji::derive::pass::embed_pass`): **33,498 recipes a second** in release, so a
   50,000-record library is 1.5 seconds of one core — a budget would buy nothing
   while costing a record `near` then cannot find. Vectors land in a
   `potion-base-8M-f16+r1` sidecar keyed by model **and recipe**, with a blake3
   mark per record, so an unchanged corpus embeds nothing and a caption that
   lands on Tuesday re-derives exactly one vector. The byte lease moved out from
   behind "is the big model awake" and answers to kurji alone, so a box with no
   `/v1/embeddings` reads its documents at last.
5. **Search learns meaning — still parked.** The semantic rank joins the weighted
   token match — embeddings re-rank, never gate: a row no token matched can
   surface, a row every token matched cannot vanish. The shape: one more term,
   `cosine(embed(q), vector_of(b3))`, added to `search.rs`'s weighted token score
   over the rows the token pass already found **plus** the top-N by cosine that no
   token matched — the candidate set widens rather than merely re-weighting, and
   the term is additive, never a gate or a multiplier. The plumbing is one
   `Vectors` handle, the same one `/members` opens; the real work is the weight,
   which needs a real library and the same measured-fixture discipline the
   thresholds got. Measured 2026-09-22 on a live box (recon, not a design):
   **1,077 unique contents, every one with a 256-dim offset and stamp**; rung 2
   queues `kind == "text"` only, so an all-image library never writes a household
   sidecar. Built 2026-09-23, and it is **not** the unparking: kurji's view editor
   draws a word's correlation itself — the Words strip's `bar` mode is a `near`
   word clause whose `threshold` is a draggable cut
   (`web/apps/kurji/correlation.js`), one `/kurji/members` ask at `threshold: 0`.
   `search.rs` still has no semantic term and the candidate widening does not
   exist.

## Open questions — parked, not lost

- **Multilingual.** `potion-multilingual-128M` is 512 MB + an 18.6 MB tokenizer —
  download territory, which reopens "not a downloader". If a non-English household
  needs it, it arrives as a *household door* model (rung 2), not as bytes in the
  binary. **i8** would halve the blob again (~7.6 MB) for one more codec and one
  more tolerance question; not worth it at 15 MB.
- **dacru's ingest `RULES`.** The precedent `rules.rs` cites lives in dacru and
  stays there for now — folding the two rule tables is a design question about who
  owns ingest vocabulary, not a move.
- **Other consumers.** The app and the client core could someday embed on-device
  (search over a mount, offline). smuni is axum-free by construction so nothing
  blocks it; no promise is made.
- **Sidecar durability — closed 2026-09-09, and the contract stands.** `Sidecar`'s
  `&mut` makes two appenders in one process unrepresentable; a partial write
  poisons the handle rather than handing out an address inside a torn row. Two
  *processes* over one savefile directory are still two appenders and no lock is
  taken — a lock is a dependency this crate refuses — so "one lanli per savefile"
  is the assumption every consumer already makes, written on the type. Ordering is
  the caller's and lanli keeps it: `sync()` before the offsets reach the savefile.
- **Sidecar compaction — closed 2026-09-09, in the caller.** The file is
  append-only by contract; lanli's pass rewrites live rows into a fresh sidecar,
  `sync`, rename, offsets after. Two rules the next consumer will need: **never
  truncate in place** (the file is mapped — shortening it under a live mapping is a
  SIGBUS), and **the new file is durable before the offsets that name it** (a run
  of zero bytes decodes to a valid vector, so a map naming rows a file never got
  would read as real vectors).
