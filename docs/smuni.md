# smuni — derivable meaning, as a crate

> **Status: designed 2026-09-08; seams 1–4 built 2026-09-09, seam 5
> (search's semantic rank) deliberately parked — swept 2026-09-26 at
> `c79826f0`.** Parent: `docs/lanli.md` (the
> librarian, whose portable half this is). This document settles two questions asked
> together: *which parts of lanli generalize beyond the household*, and
> *how a binary can embed text the moment it starts, no matter what or
> when it's launched*. The answers turned out to be one crate.

smuni (Lojban: *meaning*) is a root-level workspace member beside
`client/` and `pool/` — a library, not a slepau. It carries lanli's
deterministic core — the floor rules, the near-dup ladder, the vector
sidecar, the judgment-cache discipline — plus one new thing: a static
text embedder whose weights ride the binary itself. lanli becomes its
first consumer; nothing about lanli's behavior changes at the move,
and one parked rung (tier 3's cosine) wakes.

The founding sentence, inherited from the librarian and narrowed:

> **smuni computes meaning from facts it is handed. It holds no state,
> serves no door, calls no network, and never refuses to start.**

## What smuni is not — the refusals, up front

- **Not a service.** No axum, no socket, no savefile, no config file.
  A pure library: functions in, values out. The one impurity is the
  vector sidecar's file, and that takes a path from the caller — two
  doors onto it, and the split is the point. `Sidecar` is the writer:
  one open fd, one running offset, and a `&mut` append that makes
  "one writer" the type's business rather than a comment two files
  away. `VectorFile` is the name rule and a read-only map, kept
  because opening a `Sidecar` *creates* the file and lanli reads
  vectors on doors a person merely visits — a read must never bring a
  file into being.
- **Not a model server, and not a model client.** No whisper, no llama,
  no ONNX runtime, no HTTP. The look, the listen and the judgment stay
  in lanli, behind the household's doors (`UPSTREAM_*`, `HEAR_URL`) —
  they are big, optional, and allowed to be absent. smuni's one model
  is small enough to be *unconditional*, so it is compiled in.
- **Not a downloader.** Nothing is fetched at build, at boot, or ever.
  The weights are bytes in the binary; a build of talebox on a machine
  with no network embeds exactly as well as one with. Bigger models
  (the multilingual question, below) are somebody else's seam.
- **No new dependencies.** Every crate smuni uses is already in the
  workspace: `regex`, `lazy_static`, `serde`, `serde_json`, `blake3`,
  `memmap2`. The whole point of vendoring the embedder is that this
  line stays true.

## What moves — and what stays

From `slepau/lanli/src/`, whole and with their tests (line counts
at the move, 2026-09-08):

| module | LOC | what it is |
|---|---|---|
| `rules.rs` | ~520 | tiers 0–1: kind (probe > mime > extension), dates (EXIF > name > mtime, with provenance), the label rules, Hinnant civil-date math |
| `clusters.rs` | ~490 | the near-dup ladder: Hamming over 64-bit dHash, stem normalization, cosine + union-find in a size band — already pure, vector lookup injected as a closure |
| `vectors.rs` | ~250 | the f16 codec and the flat mmap'd sidecar |
| `judgment` (new, extracted from `db.rs`/`tier2.rs`) | ~100 | the `Judgment { model, output, tokens, when }` value, `blake3(VERSION ‖ input)` keying, the standing-versions rule (`PREVIOUS_VERSIONS`: an old answer is borrowed, never mixed), and named refusals with a TTL vs final |

What stays in lanli, because it *is* the household: `sweep`, `groups`,
`arrivals`, `told`, `resolve`, `search`, `pass` (the budgets and the
HTTP halves), `profile`/`rhythm`, and every prompt contract
(`look`/`hear`/`judge`/`when` keep their versions and their
tools — they key their caches through smuni's judgment module, that's
all). lanli's imports update at the move; no re-export shim, the crate
is workspace-internal.

## The embedder — Model2Vec, vendored

The design question this crate exists to answer: *embed text whenever
launched, no matter what.* The class of model that makes this possible
is the static embedding — Model2Vec (MinishLab, MIT) distills a
sentence transformer into one vector per vocabulary token, and
inference collapses to:

> tokenize → cut to 3072 characters first → drop every `[UNK]` →
> keep 512 ids → look up one row each → mean → normalize.

(That is the corrected version. The three-step form this document
first wrote — tokenize, look up, mean, normalize — is what the
papers say and it is not what the reference does; the two extra
steps are below, with the fixtures that catch them.)

No attention, no positions, no runtime. The official Rust crate
(`model2vec-rs`, MIT) proves the point at 503 lines — and we vendor
those semantics rather than depend on it, deliberately:

- its CLI's `clap` is a non-optional dependency of the library;
- its default tokenizer backends drag C (`onig`) or C++ (`esaxx`) into
  a build that must cross-compile to ARM cleanly (the pure-Rust path
  exists but is the non-default `wasm` feature set);
- it pins `ndarray` 0.15 and brings `half`, `safetensors`, `tokenizers`
  — five trees for what `vectors.rs` (the f16 codec is already ours)
  plus ~200 lines of WordPiece make zero.

`vectors.rs` hand-rolled f16 with the comment "25 lines beats a
dependency". This is the same call, one size up.

### The model: potion-base-8M, at f16

| | |
|---|---|
| source | `minishlab/potion-base-8M`, revision `bf8b056651a2c21b8d2565580b8569da283cab23`, MIT |
| distilled from | `BAAI/bge-base-en-v1.5` |
| shape | 29,528 tokens × 256 dims, f32 on the Hub (30.2 MB) |
| as shipped | f16, little-endian: **15,118,336 bytes** of weights + 219,690 of vocab |
| quality | MTEB ≈ 50 (all-MiniLM-L6-v2 ≈ 56; `potion-base-2M` ≈ 45) — the smallest model whose quality is actually documented |
| speed | upstream measures ~8,000 texts/s single-threaded; ours does **50,000–130,000** on the fixture corpus (release, one thread, 9–19 M characters/s) — the static path has strictly less work to do, and it shows |
| language | **English.** The multilingual sibling is 512 MB — parked, below |

f16 loses nothing a cosine cares about — the codec's own doc comment,
already true for the sidecar, now true for the weights. Measured over
all 7,559,168 of them: max absolute error 1.6e-2, mean 7.7e-4, every
value inside half an ulp, and a worst per-row cosine of
**0.999999963** across all 29,528 rows. Seven nines, not a hope. One
clause the sidecar's comment needed: *normalized output* lives in
[-1, 1], but the weight rows span [-52.47, 50.28] and 82% of the
values are outside [-1, 1] — nothing overflows (f16 tops out at
65504), and the claim survives the 50× wider range.

### The shape on disk and in the binary

`smuni/model/potion-base-8M/`, committed to git — **15,343,901 bytes,
once**; it changes only on a model swap, and a hermetic offline build is
the whole point:

- `weights.f16le` — 29,528 rows × 256 × 2 bytes, vocab order: 15,118,336
  exactly;
- `vocab.tsv` — one token per line, row order, 219,690 bytes. It is the
  Hub's own `vocab.txt` **byte for byte** (same sha256); the name says
  what the file is, not that anything was done to it. No token contains
  a tab, a newline or a CR, so no escaping is defined and the converter
  refuses to write the file if that ever stops being true;
- `MODEL.toml` — source repo, revision, license, the sha256 **and byte
  count** of all ten source files and both artifacts, the shape, the
  identity string, and the tokenizer contract read off `tokenizer.json`
  rather than retyped. The provenance a reader checks;
- `.gitattributes` — `vocab.tsv -text`, because git guesses it *is*
  text and a checkout under `core.autocrlf` would rewrite its line
  endings and break every hash above.

Both artifacts enter the library via `include_bytes!`. The conversion
is a dev-only example (`cargo run -p smuni --example convert -- <hf
dir>`): safetensors' container is 8 bytes of header length, a JSON
header, then raw little-endian tensors — `serde_json` (already a
dev-dependency of everything) reads it whole; no `safetensors` crate.

### The tokenizer — WordPiece, and the five steps a paper leaves out

bge-base's tokenizer is BERT-uncased WordPiece, and the order of
operations is most of the work. Written out, as the reference actually
runs it: cut the text to **3072 characters** — `max_length` ×
`median_token_length`, a cap on the *string*, applied before anything
is tokenized; match the five added tokens (`[PAD] [UNK] [CLS] [SEP]
[MASK]`) literally in the raw text, case-sensitively and mid-word, so
`[CLS]` in a text *is* token 2 while `[cls]` is four ordinary tokens;
clean, which **deletes** control characters and U+FFFD rather than
replacing them, joining whatever sat on either side (`before\0after`
is one word) and turning only tab, newline and carriage return into
spaces; pad each han character with spaces, kana and Hangul excluded;
decompose, drop every nonspacing mark, **then** lowercase, in that
order; split on whitespace and then split off each punctuation
character; greedy longest-match per word with `##` continuations,
`[UNK]` for a word over 100 characters or one no split covers; **drop
every `[UNK]`** — they are filtered out, not embedded, so a text of
nothing but unknown words has no tokens at all; keep the first 512 ids.

Two of those steps come from nowhere a config file will show you. The
character cap is the reference `encode()`'s default argument, not the
model: `config.json` says `seq_length: 1000000` and
`tokenizer_config.json` says `model_max_length: 1000000`, and building
from either gives no truncation at all. And `[UNK]`'s id here is **1**,
not the 100 a BERT reader expects — this vocabulary renumbers the
specials (PAD=0, UNK=1, CLS=2, SEP=3, MASK=4), and `tokenizer.json`'s
leftover post-processor still claims 101/102 for `[CLS]`/`[SEP]`:
stale, and harmless only because nothing ever adds them. A third trap
sits in `config.json` too — `"apply_zipf": true` is a *distillation*
flag, and the re-regularization is already baked into the rows;
applying it at inference applies it twice.

**The golden fixtures are the contract** (`smuni/tests/fixtures/`): 57
texts — plain, accented in both NFC and NFD, punctuated, CJK, emoji
with ZWJ and skin tones, empty, pathological — with the token ids and
the embeddings `model2vec` 0.9.0 produced for them, generated one text
at a time against the pinned revision. Where a paper, this document and
the reference disagree, **the reference wins**, and the fixture says
so. smuni's gate is byte-equal ids and cosine ≥ 0.999; the measured
headroom is ≥ 0.999999975, so a failure there is logic, not precision.
Seven of the 57 embed to the zero vector, and that is the contract, not
a gap — an empty text embeds to zero and callers read it as "nothing to
say", never an error. `goldens.py` is committed beside them: a golden
you cannot re-derive is a number somebody typed.

The honest size is ~380 lines of tokenizer plus ~580 lines of generated
character tables, not the ~150 this document first guessed. The tables
are the reason: canonical decomposition and the nonspacing-mark strip
need Unicode data, and smuni takes no new dependency for it. They were
read off the reference's own normalizer, one code point at a time, over
all 1,112,064 of them, so they cover the whole of Unicode rather than
the corner the fixtures happen to touch — and they inherit the
reference's *frozen* Unicode along with its answers: category data at
~9.0, decomposition at ~12.x, 455 nonspacing marks Unicode has added
since, and a typo in `tokenizers`' han ranges (`0x2B920` where BERT
says `0x2B820`) that leaves 256 CJK Extension D ideographs unpadded.
Matching the reference means freezing what the reference froze. That is
what the identity string is for.

Beyond the 57, the tokenizer was diffed against the live Python
reference over **20,951 adversarial texts** — every decomposable code
point, every dropped mark, both sides of all han range boundaries,
all 726 punctuation characters, the word cap in three scripts, the
character cap at 3070–3100, and 10,000 random strings. Zero mismatches
in ids, in token strings, or in looked-up ids.

### The version

The embedder's identity string — `potion-base-8M-f16` — is the cache
key's model half, exactly as lanli's sidecar-key discipline demands
(`near::SIDECAR` is the model half plus `near::RECIPE_VERSION`): swap
the model, and every vector re-derives under the new key while the old
sidecar file simply stops being read. Nothing is ever
invalidated by time.

## What wakes in lanli

Tier 3 has been parked ("no embeddings yet" — `search.rs`; "tier 3's
rung, parked" — `docs/lanli.md`) because embeddings depended on a
household box serving `/v1/embeddings`. The built-in embedder ends the
dependency, and the ladder becomes:

1. **built-in** (`smuni::embed`) — always present, never refuses,
   free;
2. **the household door** (`UPSTREAM_URL/v1/embeddings`) — an optional
   upgrade, a different model string, a different sidecar file; when
   configured it embeds *in addition*, and the rungs that want quality
   read it first.

Consequences, each honest:

- `COSINE_THRESHOLD = 0.92` is documented as MiniLM-tuned. Static
  embeddings score differently; the threshold is re-tuned against a
  fixture of true re-exports vs same-topic pairs before the rung goes
  live, under the new model string. Getting it wrong is a mislabeled
  contact sheet, not a loss — folding is a render (seam 8's gate).
- The sidecar cost at the honest-table corpus (~50k texts): 256-d f16
  = 512 bytes a vector, ~26 MB — noise beside the looks.
- Search's shape doesn't change at this seam: the door already said
  "tier 3's vectors may join the ranking later; the door's shape
  stays." Joining is its own seam, below.

## Seams — each pays alone

1. **The crate stands — built 2026-09-09.** `smuni/` joins the
   workspace beside `client/` and `pool/`: a library, six workspace
   crates deep (`serde`, `serde_json`, `regex`, `lazy_static`,
   `blake3`, `memmap2`), no new dependency and no door. `rules`,
   `clusters` and `vectors` moved whole with their 17 tests; the
   judgment module was extracted new — `Judgment` with `refused`/
   `cooling`, `refusal`, `key` = blake3(version ‖ NUL ‖ input),
   `standing_keys`, and `standing`, the borrowed-never-mixed rule, with
   the store injected as a closure the way `clusters` already injects
   its vector lookup. lanli's imports updated at every call site, no
   re-export shim: its four prompt contracts keep their versions, their
   prompts and their tools and key through smuni, and the 13 accessors
   that read lanli's own vocabulary out of a row became four traits
   beside their contracts (`db::Card`, `judge::Placard`,
   `look::Looked`, `hear::Listened`) — Rust forbids an inherent `impl`
   on a foreign type, and locality is what was worth keeping. Two
   things stayed behind deliberately: the sidecar key's own version
   and the lease's content+cap skip — a `lanli-`named contract version
   and a content+cap key, now `near::RECIPE_VERSION` and
   `pass::LEASE_TOO_BIG`, beside the byte lease that is their only
   caller (the seam-1 names `EMBED_VERSION`/`skip_hash` retired with
   seam 4, 2026-09-09). Zero behavior change — every byte of every
   cache key is what it was.
   Gate: `smuni` 22 green, `lanli` 121 green (138 before, 18 moved out,
   1 rehomed), `cargo check --workspace --all-targets` clean.
2. **The tokenizer — built 2026-09-09.** `smuni/src/tokenizer.rs`
   (~380 lines) over `smuni/src/unicode.rs`'s generated tables: a
   vocabulary in, token ids out, pure. Gate: byte-equal ids on all 57
   goldens, and zero mismatches against the live reference over 20,951
   adversarial texts.
3. **The weights ride — built 2026-09-09.** `include_bytes!` on the
   15 MB f16 matrix, decoded **one row per lookup** rather than
   unpacked at startup — an embed touches a few dozen of 29,528 rows,
   so a process does not grow 60 MB resident to embed one sentence.
   `smuni::embed::embed(&str) -> Vec<f32>` answers a unit vector, or
   the zero vector for a text with nothing to say;
   `smuni::embed::IDENTITY` is `potion-base-8M-f16`. The conversion
   example reads safetensors with `serde_json` alone and reproduces all
   three committed artifacts byte for byte. Gate: cosine ≥ 0.999 on all
   57 goldens (measured ≥ 0.999999975), and a build with the network
   cable pulled embeds on first launch.
4. **Tier 3 wakes — built 2026-09-09.** lanli's pass embeds its text
   evidence with the built-in model on every box, with no door, no
   budget and no configuration (`lanli::pass::embed_pass`): **33,498
   recipes a second** in release, so a 50,000-record library is 1.5
   seconds of one core, and a budget would buy nothing while costing a
   record that `near` then cannot find. Vectors land in a
   `potion-base-8M-f16+r1` sidecar keyed by the model **and the
   recipe** (`lanli::near::SIDECAR`), with a blake3 mark per record, so
   an unchanged corpus embeds nothing and a caption that lands on
   Tuesday re-derives exactly one vector; the old `lanli-embed-v1`
   sidecar simply stops being read. The household door survives as
   rung 2 — a different model, a different sidecar, embedding *in
   addition* — and the cluster ladder reads it first where it exists.
   The byte lease moved out from behind "is the big model awake" and
   answers to kurji alone, so a box with no `/v1/embeddings` reads its
   documents at last; the look's own read caches the same head, so
   nothing is leased twice. `COSINE_THRESHOLD`'s 0.92 stays MiniLM's
   and lanli picks its own per sidecar, **measured** against a fixture
   of true re-exports versus same-topic pairs: the gap came out
   **0.770 … 0.947** and the threshold is **0.88**
   (`near::NEAR_DUP_COSINE`), biased toward the folds' side because a
   false fold is the visible error. Gate: `cargo test -p lanli` 153
   green, `cargo test -p smuni` still green.
5. **Search learns meaning** *(still parked — the rank is not in
   `search.rs`; 4 has now run on a real library, see the 2026-09-22 note
   below)*. The semantic rank joins the weighted token match —
   embeddings re-rank, never gate: a row no token matched can surface,
   a row every token matched cannot vanish. Now that the vectors exist
   the shape is clear: one more term, `cosine(embed(q), vector_of(b3))`,
   added to `search.rs`'s weighted token score over the rows the token
   pass already found **plus** the top-N by cosine that no token
   matched — so the candidate set widens rather than merely re-weighting
   (that is the first invariant), and the term is additive, never a gate
   or a multiplier (that is the second). The plumbing is one `Vectors`
   handle, the same one `/members` opens. The real work is the weight,
   and that needs a real library and the same measured-fixture
   discipline the three thresholds above got: one test corpus will not
   tell you whether a semantic term at 0.3 helps or drowns the literal
   hits.

   **Measured 2026-09-22, for a correlation slider in kurji's view
   editor (recon, not a design).** The vectors are real on a live box:
   the owner's dev savefile (`.tmp/lanli.db.json`) holds **1,077 unique
   contents, every one with a 256-dim `potion-base-8M-f16+r1` offset and
   stamp**. Those live rows are 551,424 bytes of f16 (539 KiB); the
   append-only sidecar on disk is 1,104,384 bytes, the rest re-embedded
   rows nothing addresses, waiting for `compact_sidecar`. The built-in
   rung is unconditional — `pass::embed_pass` runs with every sweep and
   every pass, no door and no budget — so a box with no
   `/v1/embeddings` gets vectors; rung 2 queues `kind == "text"` only,
   so an all-image library never writes a household sidecar. A word's
   correlation can be had from the server today and never from the
   client alone: the weight table is 15,118,336 bytes, so a word→vector
   door is a standing 512 bytes of f16 per typed word (~1 µs to embed
   server-side). The door question itself — `/members` with
   `threshold: 0.0`, a `near` flag, or a new route — is measured in
   `docs/kurji.md`.

   **Built 2026-09-23 — the seam's first real use in the editor, and it
   is not the unparking.** kurji's view editor now draws a word's
   correlation itself: the Words strip's `bar` mode is a `near` word
   clause whose `threshold` is a draggable cut, over the landed
   `Map<id, cosine>` bucketed at 0.025 into forty cells
   (`web/apps/kurji/correlation.js`).
   It costs the one `/lanli/members` ask the editor already made — sent at
   `threshold: 0`, the widest cut — and the floor then slides locally, so
   the seam is *read* by a person and never a second question. What that
   is not: `search.rs` has gained no term, the rank is still the weighted
   token score with no semantic weight, and the candidate widening the
   item above describes (the top-N by cosine that no token matched) does
   not exist. **The item stays parked**; what it no longer has to argue is
   that the vectors are unusable in the editor — 1,077 live rows, one ask
   a word, and a bar a hand can set.

## Open questions — parked, not lost

- **Multilingual.** `potion-multilingual-128M` is 512 MB + an 18.6 MB
  tokenizer — download territory, which reopens "not a downloader".
  If a non-English household needs it, it arrives as a *household
  door* model (rung 2), not as bytes in the binary. Parked until a
  real household asks.
- **i8.** The Hub ships f32; f16 was free because the codec exists.
  Quantizing to i8 would halve the blob again (~7.6 MB) for one more
  codec and one more tolerance question. Not worth it at 15 MB.
- **dacru's ingest `RULES`.** The precedent `rules.rs` cites lives in
  dacru and stays there for now — folding the two rule tables is a
  design question about who owns ingest vocabulary, not a move.
- **Other consumers.** The app and the client core could someday embed
  on-device (search over a mount, offline). smuni is axum-free by
  construction so nothing blocks it; no promise is made.
- **Sidecar durability — closed 2026-09-09.** The file was appended to
  through a free function that took its offset from `metadata().len()`,
  which is only the row's address while exactly one appender exists —
  and nothing in that signature said so. Two of them and both answer
  the same offset, *in bounds*, so one record addresses another's
  vector and the wrong floats simply stand, forever, scoring against
  everything. `Sidecar`'s `&mut` makes that unrepresentable inside a
  process; a partial write that leaves the file longer than the running
  offset poisons the handle rather than handing out an address inside a
  torn row. Two *processes* over one savefile directory are still two
  appenders, and no lock is taken — a lock is a dependency this crate
  refuses — so "one lanli per savefile" is written on the type as the
  assumption every consumer already makes. Ordering is the caller's and
  lanli keeps it: `sync()` before the offsets reach the savefile, so
  the floats a stamp claims are on disk before the stamp is.
- **Sidecar compaction — closed 2026-09-09, in the caller.** The file
  only appends, so every re-embed leaks the row it replaced and a
  corpus that churns grew a file nothing reads. The crate keeps its
  half of the bargain — the file is append-only by contract, `reach()`
  is the honest end of it, and `Sidecar::open` continues whatever is
  there — and lanli's pass does the rewrite: live rows into a fresh
  sidecar, `sync`, rename, offsets after. Both rules the shape imposes
  are the caller's to keep and worth repeating here, because the next
  consumer will need them. **Never truncate in place:** this file is
  mapped, and shortening it under a live mapping is a SIGBUS, not an
  error. **New file durable before the offsets that name it:** a run of
  zero bytes decodes to a valid vector — "nothing to say" is an answer
  — so a map naming rows a file never got reads as real vectors, which
  is the one failure this design refuses.
