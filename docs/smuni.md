# smuni — derivable meaning, as a crate

> **Status: designed 2026-09-08, not built.** Parent: `docs/lanli.md` (the
> librarian, whose portable half this is) and `docs/lanli_now.md` (what
> that crate does today). This document settles two questions asked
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
  vector sidecar's mmap, and that takes a path from the caller.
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

From `slepau/lanli/src/`, whole and with their tests:

| module | LOC | what it is |
|---|---|---|
| `rules.rs` | ~520 | tiers 0–1: kind (probe > mime > extension), dates (EXIF > name > mtime, with provenance), the label rules, Hinnant civil-date math |
| `clusters.rs` | ~490 | the near-dup ladder: Hamming over 64-bit dHash, stem normalization, cosine + union-find in a size band — already pure, vector lookup injected as a closure |
| `vectors.rs` | ~250 | the f16 codec and the flat mmap'd sidecar |
| `judgment` (new, extracted from `db.rs`/`tier2.rs`) | ~100 | the `Judgment { model, output, tokens, when }` value, `blake3(VERSION ‖ input)` keying, the standing-versions rule (`PREVIOUS_VERSIONS`: an old answer is borrowed, never mixed), and named refusals with a TTL vs final |

What stays in lanli, because it *is* the household: `sweep`, `groups`,
`arrivals`, `told`, `resolve`, `search`, `pass` (the budgets and the
HTTP halves), `profile`/`rhythm`, and every prompt contract
(`look`/`hear`/`tier2`/`judge`/`when` keep their versions and their
tools — they key their caches through smuni's judgment module, that's
all). lanli's imports update at the move; no re-export shim, the crate
is workspace-internal.

## The embedder — Model2Vec, vendored

The design question this crate exists to answer: *embed text whenever
launched, no matter what.* The class of model that makes this possible
is the static embedding — Model2Vec (MinishLab, MIT) distills a
sentence transformer into one vector per vocabulary token, and
inference collapses to:

> tokenize → look up one row per token → mean → normalize.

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
| as shipped | f16, little-endian: **15.1 MB** of weights + ~220 KB of vocab |
| quality | MTEB ≈ 50 (all-MiniLM-L6-v2 ≈ 56; `potion-base-2M` ≈ 45) — the smallest model whose quality is actually documented |
| speed | upstream measures ~8,000 texts/s single-threaded; ours has strictly less work to do |
| language | **English.** The multilingual sibling is 512 MB — parked, below |

f16 loses nothing a cosine cares about — the codec's own doc comment,
already true for the sidecar, now true for the weights.

### The shape on disk and in the binary

`smuni/model/potion-base-8M/`, committed to git (~15.3 MB, once —
it changes only on a model swap, and a hermetic offline build is the
whole point):

- `weights.f16le` — 29,528 rows × 256 × 2 bytes, vocab order;
- `vocab.tsv` — one token per line, row order (the Hub's `vocab.txt`);
- `MODEL.toml` — source repo, revision, the sha256 of every source
  file and of both artifacts, license. The provenance a reader checks.

Both artifacts enter the library via `include_bytes!`. The conversion
is a dev-only example (`cargo run -p smuni --example convert -- <hf
dir>`): safetensors' container is 8 bytes of header length, a JSON
header, then raw little-endian tensors — `serde_json` (already a
dev-dependency of everything) reads it whole; no `safetensors` crate.

### The tokenizer — WordPiece, ~150 lines

bge-base's tokenizer is BERT-uncased WordPiece: lowercase, NFD accent
strip, CJK and punctuation splitting, then greedy longest-match with
`##` continuations, `[UNK]` for the rest, 100 chars per word. The cap
on tokens per text (512, truncation) is part of the version contract.

**The golden fixtures are the contract.** A committed fixture corpus
(a few dozen texts: plain, accented, punctuated, CJK, emoji, empty,
pathological) carries the token ids and the embeddings the official
implementation produces for them. smuni's gate is byte-equal token ids
and cosine ≥ 0.999 against the goldens — where a paper and this doc
disagree with the reference, the reference wins, and the fixture says
so. An empty text embeds to the zero vector; callers read that as
"nothing to say", never an error.

### The version

The embedder's identity string — `potion-base-8M-f16` — is the cache
key's model half, exactly as lanli's `EMBED_VERSION` discipline
demands: swap the model, and every vector re-derives under the new key
while the old sidecar file simply stops being read. Nothing is ever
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

1. **The crate stands.** `smuni/` joins the workspace; `rules`,
   `clusters`, `vectors` move whole, the judgment module is extracted;
   lanli's imports update. Zero behavior change. Gate: `cargo test -p
   smuni` green (the moved tests), lanli's suites green untouched.
2. **The tokenizer.** WordPiece + normalization, pure. Gate: byte-equal
   token ids against the golden fixtures.
3. **The weights ride.** The conversion example, the committed
   artifacts, `MODEL.toml`, `embed(&str) -> Vec<f32>` over
   `include_bytes!`. Gate: golden embeddings, cosine ≥ 0.999; a build
   with the network cable pulled embeds on first launch.
4. **Tier 3 wakes.** lanli's sweep embeds its text evidence (names,
   captions, seen text, the byte-leased documents) with the built-in
   model; vectors land in a `potion-base-8M-f16` sidecar; the cosine
   rung joins the ladder under the re-tuned threshold. Gate: the
   fixture corpus folds its re-exports and leaves its same-topic pairs
   alone; `cargo test -p lanli` green.
5. **Search learns meaning** *(parked until 4 has run on a real
   library)*. The semantic rank joins the weighted token match —
   embeddings re-rank, never gate: a row no token matched can surface,
   a row every token matched cannot vanish.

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
