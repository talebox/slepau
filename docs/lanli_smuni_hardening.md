# lanli × smuni — solid and fast: the hardening plan

> **Status: BUILT 2026-09-10, all six phases landed.** Every finding below
> is implemented, gated and committed except where the ledger at the end of
> this document says otherwise (C5 landed in two halves; P12's guard-drop is
> open with numbers; N3 is a new finding left deliberately unfixed).
> Baseline at the start was `lanli` 164 / `smuni` 55; the tree now stands at
> `lanli` **243** (+1 ignored measurement) and `smuni` **65 + 4 (+1) + 2**,
> with `agent check`, `agent fmt`, the door suites and the whole workspace
> green. Parents:
> `docs/lanli.md` (the librarian's design), `docs/smuni.md` (the portable
> core). Swept 2026-09-26 at `c79826f0`: the compaction's crash window is
> closed (below), N1 now names the day-validity seam, and the
> judgment-cache GC, the tier-2 read and the plaintext savefile have all
> since retired — `docs/lanli.md` owns what replaced them.
> This document is the product of one full read of both crates
> (~20,400 lines) against four questions asked together: *does the
> dedup keep its promises*, *what breaks under load or malice*, *where
> does the time go at the honest scale*, and *how does a large reshape
> land in phases whose write sets never collide*. Every finding below
> carries a file:line (as of the 2026-09-09 tree — lines drift, names
> don't), evidence, and a fix sketch, so no phase has to re-derive the
> analysis. Baseline at the time of writing: `cargo test -p lanli`
> **164 green** (10.3 s), `cargo test -p smuni` **55 green** (1.9 s),
> `cargo test -p talebox --test it lanli::` gates the door.

The one-sentence verdict, honest in both directions: **the semantics
are right and the constants are wrong.** The cache discipline holds
(keys are NUL-separated, refusals never stand, budgets count what they
say), no lock guard is ever held across an `.await`, the savefile
writes atomically, folds have four hiding-guards and four tests — and
almost every hot path multiplies a full-corpus walk by a linear scan
that a map would make a lookup, three model doors can be poisoned by
one bad file forever, and the near-dup ladder is quadratic twice at
exactly the scale the honest table promises. The reshape below is
mostly *data structures and policy*, not redesign.

## The scale model — the numbers every estimate uses

The honest table's corpus (`docs/lanli.md`, "Cost and scale"), refined:

| symbol | value | what |
|---|---|---|
| F | ~300k | `facts` rows after dedup (1 TB, 2M files) |
| I | ~150k | images, phash-bearing — **one owner can hold all of them** |
| X | ~50k | text documents (rung 3's candidates) |
| C | 10k–30k | near-dup clusters ("tens of thousands", seam 8) |
| G | 3–5k | groups (dirs + drops + chains) |
| T | ~5k | told rows |
| V | F | vectors in the `+r1` sidecar (every kind embeds), 512 B each |

Locking: `LockedAtomic<DB>` = `Arc<std::sync::RwLock<DB>>`. On Linux
futex rwlocks a queued writer blocks new readers, so **any long guard —
read or write — makes every door deaf**. That is the unit the
performance findings are priced in.

## Findings — the catalog

IDs are stable; phases reference them. Severity: **P0** = correctness,
security, crash, or a multi-second all-doors stall at the scale model;
**P1** = major debt; **P2** = minor. Fix sketches are the plan of
record — a phase that deviates should say why in its commit.

### D — deduplication correctness

**D1 [P0] `db.rs:802` — `dup_of` is a linear scan over all clusters,
and four hot paths call it per row.**
`self.clusters.iter().find(|(_, members)| members.contains(b3))` is
O(C·log m) per call. Callers: `look_of` (L781, every image cache-miss),
`borrows_a_look` (L816, per unlooked image in `look_candidates`),
`leaves` (L1360, per leaf per facet request), `fill_looks` → `look_of`
(**under the sweep's write lock**, sweep.rs:513–522). Cold cache — first
boot, dropped savefile, `LOOK_VERSION` bump, i.e. exactly the advertised
"re-sweep rebuilds" scenarios — is I × C ≈ 4.5e9 probes: **minutes under
the write lock**; a 5k-photo month cell is 10–25 s inside a read lock
per facet request.
*Fix:* maintain `dup_index: BTreeMap<B3, String>` (member → cluster
key) beside `clusters`, written in `set_clusters`; `dup_of` becomes two
O(log n) lookups. ~10 lines, no API change. Fixes D1 everywhere at once.

**D2 [P0→ruling] `smuni/src/clusters.rs:144–190,222` — the owner gate is
pairwise but union-find is transitive: two members with no shared owner
can fold across a co-owned bridge.**
Photo B owned by `{anna, bob}` (a shared album), A `{anna}`, C `{bob}`,
all within 10 Hamming bits: anna's bucket unions A–B, bob's unions B–C —
the output cluster `{A,B,C}` folds A under a representative C's owner
can't see, or vice versa. The same leak exists through rung 2 (stem
keyed per owner, bridge inserted under both) and rung 3 (`is_disjoint`
is pairwise). The module doc promises "two members only ever fold when
they share an owner" — violated as stated. Downstream, `rebuild_index`'s
fold guard (`facts.owners.is_subset(&r.owners)`, db.rs:1184) stops the
*timeline* hiding, but the borrowed look (D3) and `dup_count` (S1) still
cross.
*Fix (Ruling 1):* post-split every union-find component into
owner-closed subgroups (a multi-owner member may appear in each owner's
group), or run the ladder per owner and dedupe identical sets. Land with
P1's rewrite of the same file.

**D3 [P1] `db.rs:767–790` — a borrowed look crosses owners inside a
cluster.**
`look_of` borrows the hash-smallest member's caption for any clustered
image; the rep may be another owner's near-identical file (0.88 cosine
admits crops and overlays). The date-fold guard checks
`owners.is_subset`; the borrow does not — bob's caption surfaces on
anna's `/about` and in her search ranking.
*Fix:* borrow only when `rep.owners ⊇ member.owners` — the fold's own
rule, applied to the borrow. (Phase 5, one condition + one test.)

**D4 [P1] `groups.rs:195–228` — a multi-owner loose file lands in one
chain per owner: judged twice, doctrine broken.**
`for owner in &f.owners { loose.entry((owner, false))… }` — a 2-owner
loose fact is a member of `chain/anna/…` *and* `chain/bob/…`: two
groups, two big-model spends, and an answer on one never covers the
other. The module doc promises "every content belongs to one group".
*Fix (Ruling 2):* bucket loose rows by the whole owner set
(`chain/<owners-joined>/<first>`), uniting owners on one group — the
grouping already supports multi-owner groups (L65–66).

**D5 [P1] `groups.rs:304` — chain ids re-key when an earlier member
arrives late; `judged` and `answers` orphan under the dead id.**
`chain/<owner>/<first created>` — an old record synced in later, or a
member bridging two runs, changes `first` and re-keys the chain. The
re-judgment memory (`judged`) and a person's words (`answers`) stay
keyed under the id that no longer derives; nothing prunes or migrates
them (only `churn` has a retain, db.rs:613).
*Fix:* on `regroup`, migrate `judged`/`answers` rows whose group id
vanished onto the group now holding a plurality of their members; prune
what migrates nowhere. Generic over id shapes, so it also covers D4's
id change.

**D6 [P2] `db.rs:985–996` — cluster keys embed the representative's
display name; a hash-smaller path renames `dups/<stem>_<quint>`
between sweeps.** Nothing persistent references cluster names
(verified) — cosmetic facet-URL churn. Fold into S1's rename.

**D7 [P2] `smuni/src/clusters.rs` + `pass.rs:1632` — the ladder re-runs
whole-corpus per cycle with no incrementality, twice per cycle.**
`derive_free` (sweep tail) and `pass_once`'s tail both call `recluster`;
the skip (`clusters_from`, pass.rs:460–465) only fires when settled
*and* nothing vectored — during ingest, never. Combined with P1/P2 this
is the dominant steady-state CPU. *Fix:* after P1 the re-run is cheap
enough; leave one recluster per cycle (skip the sweep-side run when a
pass will follow) and revisit incrementality only if measurements still
hurt.

### P — performance (hot paths, big-O, allocation)

**P1 [P0] `smuni/src/clusters.rs:153–168` — rung 0 (Hamming) is O(n²) per
owner: ~45–70 s of one core at I=150k, re-paid every recluster.**
C(150k,2) ≈ 1.1e10 pairs × (2 finds + XOR/popcount) ≈ 4–6 ns each. It
runs inside `spawn_blocking` (doors stay up) but stalls the sweep loop
by a minute per round during ingest.
*Fix:* multi-index hashing per owner bucket: split the 64-bit dHash
into **6 blocks** (11/11/11/11/10/10 bits); distance ≤ 10 pigeonholes
≤ 1 bit-error into some block, so probe each block's exact value plus
its ≤ 11 one-bit flips (~72 probes/photo) against
`HashMap<(block, bits), Vec<idx>>`, verify candidates with the real
popcount. ~1.1e7 probes + ~7e7 verifies ≈ **< 1 s**. Keying buckets by
`(owner, block, bits)` preserves the owner gate exactly. (Do *not* use
11 blocks of 6 bits — 2⁶ buckets collide into 1.9e9 candidates.)
Gate with a property test: MIH ≡ the quadratic reference on random
corpora (sizes 0–2k, random owner overlap), plus the existing tests.

**P2 [P0] `smuni/src/clusters.rs:210–231` — rung 3's size band degenerates
to O(k²) on uniform sizes: ~100–190 s at X=50k same-band notes.**
The sorted window only helps when sizes spread; 50k small notes within
2× of each other is C(50k,2) = 1.25e9 pairs, each paying finds +
`is_disjoint` + (non-disjoint) a 256-dim dot over heap `Vec`s.
*Fix:* bucket rung 3 by owner first (mirrors rung 0; also shrinks D2's
surface), then cap the per-member candidate window (e.g. 200
size-nearest, a documented recall trade) — or prefilter with a 64-bit
hyperplane sketch reusing P1's machinery. Seconds at scale.

**P3 [P0] `pass.rs:505–624` — `judge_pass` builds the full
`canonical_input` for every candidate group before the rule early-out,
under one read guard, every pass — even at `judge_budget == 0`.**
Per group: `rhythm::subtree_members` clones every subtree B3
(Σ ≈ F × depth ≈ 1.5M String clones), told/answers/profile scans, a
member table with 2 map-gets per row, blake3 over 10–60 KB — then
L556–577 throws most of it away on the standing rule. 0.5–2 s+ guard
hold in steady state.
*Fix:* compute the cheap marks (`members`, `evidence`, `told`,
`answer`, `names`) first, early-out on the rule, build `input`/`key`
only for survivors. Order of the queue is unchanged.

**P4 [P0] `pass.rs:769–773` + `db.rs:962–1003` — the render tail takes
a write guard across up to two full `rebuild_index` calls; the full
cycle runs it up to five times.**
`set_labels` and `set_events` each rebuild; `set_clusters` rebuilds
(×2 per cycle: sweep-tail and pass-tail recluster); `replace_facts`
rebuilds. Each rebuild is F × `format!` keys + F clones + per-folded
`keys_of(rep)` re-derivation (db.rs:1182–1185) — est. 300–800 ms each,
**2–4 s of write-lock per cycle**.
*Fix:* one `set_labels_events()` (one rebuild); precompute rep→keys
once per cluster before the facts loop; `absorb_sweep` (P6) makes the
sweep side exactly one rebuild + one regroup; D7 drops one recluster.

**P5 [P0] `search.rs:50` — `hits()` allocates a lowercased copy of
every field it tests, inside full-corpus scans.**
`field.to_lowercase()` per field per token per fact — ~5M transient
allocations per `GET /search` at F=300k (including re-lowercasing whole
`seen_text` OCR blobs), under the read guard. `hits` is also the match
primitive for `/resolve`'s text filter and `near`'s literal floor, so
the cost triples.
*Fix:* char-wise case-folded matching (no allocation), or precompute a
lowercase token set per `Facts` at derive time. The real fix at scale
is an inverted token index maintained in `rebuild_index`; start with
the allocation-free `hits`.

**P6 [P1] `sweep.rs:503–556` + `db.rs:1097–1115,648–654` — one write
guard covers `fill_looks` + `replace_facts` (rebuild+regroup) +
`set_dirs` (regroup again); groups derive twice, once against stale
dirs.**
The intermediate grouping is unobservable (same guard) — pure waste:
2 × `groups::groups` (~600k map gets) + 1 × rebuild + `fill_looks`
(D1's scan when cold). Warm ≈ 1–2.5 s all-doors stall per sweep;
cold, see D1.
*Fix:* one `DB::absorb_sweep(facts, dirs) -> u64` that fills looks,
swaps both tables, then rebuilds + regroups exactly once. This is also
the seam that shrinks sweep.rs's coupling to DB internals (see the
decomposition, Phase 2).

**P7 [P1] `near.rs:272–282` — `Vectors::open` clones the whole offset
map per question.**
`offsets: index.offsets.clone()` — ~300k `String→u64` nodes, 40–60 MB
churn and tens of ms, on **every** `/resolve`, `/members`, `/closest`,
`/colours`, `/marks` (ends.rs ×5), before any scoring.
*Fix:* wrap `VecIndex.offsets` in `Arc` (db.rs, Phase 2) so `Vectors`
clones a refcount; long-term the Sidecar handle (R6) owns this shape.

**P8 [P1] `near.rs:536–565` + `near.rs:471–483` — `near_scored` walks
all facts (not just vectored rows) allocating a 1 KB `Vec<f32>` per
row; an `Item` seed by media id is a full-scan fallback; `places()`
builds a corpus-wide map to resolve one seed.**
300k × (decode + alloc + cosine) ≈ 150–300 ms + churn per clause; the
media-id fallback (`facts_iter().find(|f| f.media == *id)`,
near.rs:494–499) is another full scan; `seed_vector` calls
`self.places()` (a String per member, F allocations) for one record's
folder.
*Fix:* iterate `offsets` (only vectored rows), cosine straight off the
mapped f16 row into a reused buffer (`get_into`, R6); a `media → b3`
map maintained in `rebuild_index`; resolve one record's place from its
group membership without materializing all places.

**P9 [P1] `resolve.rs:418,641` — `shelved()` re-derives every group's
judgment (string-build + blake3 per unjudged dir) per request; `/marks`
runs it three times plus a full told scan per word.**
`left_places()` + a second full group walk, each falling to
`tier2_judgment` = `canonical_listing` (sort + ~10 KB string) + 1–3
blake3 per group, per call. `/marks` also walks all facts for `keep`
and reads a fresh 1 KB vector per owned record. The doc-comment's own
`after` cursor (resolve.rs:640) is unimplemented.
*Fix:* memoize a `BTreeMap<B3,(Shelf,f32)>` on DB, invalidated when
`judged`/`dirs`/`judgments` or a shelf-bearing told changes; memoize the
tier2 listing fallback per dir path (invalidate on `set_dirs`);
implement the `(kind, word)` cursor; one told inversion per request
(P11).

**P10 [P1] `db.rs:1543–1561` — every save deep-clones the entire DB
before serializing; three consumers do it.**
`DBData::from(&DB)` clones facts/judgments/vectors/leases/told/judged/
answers/profile under the read lock, then JSON-stringifies. Consumers:
`save_db` after any spending pass, the pool seal 5 s later, the
2-hourly backup — plus `write_down` after **every** told/correct/untell
(ends.rs:329–336), so N rapid corrections = N full clones+serializes.
*Fix:* a borrowing `DBDataRef<'a>` (same serde names, `&BTreeMap`
fields) for `impl Serialize for DB`; keep owned `DBData` for
Deserialize only. Plus a dirty-flag debounced saver for the told doors
(R11). ~20 lines each.

**P11 [P1] told inversion — four sites re-derive `b3 → told` with
linear group scans.**
`told_for` scans the whole table per call with `covers()` walking
`g.members` linearly (told.rs:133–142); callers: `db.leaves` per leaf,
`/about` twice per request (about.rs:51,95), `/guesses` per thumbnail
(about.rs:105), search per query (search.rs:71–82), resolve per word
(resolve.rs:481–493,522), recipes once per pass (near.rs:607–631).
*Fix:* one `ToldIndex` (b3 → row ids, group targets expanded through
live groups) maintained on told writes and on `regroup`; every caller
becomes a lookup. Lives beside the told table (Phase 2).

**P12 [P1] `pass.rs:1466–1473` + `near.rs:590–677` — `recipes()`
composes the whole corpus's recipe text under one read guard, every
pass.**
F × (~1–2 KB String) ≈ 300–450 MB transient, plus the corpus-wide
inversions (labels, events, told, places, member_of maps), to find the
handful of stale stamps. The walk is the design ("one string build and
one blake3 per record") — the guard hold and the allocation spike are
not.
*Fix:* stage it — snapshot the (cheap) inputs under the guard, compose
and hash outside it; then split "who is stale" (stamp check needs the
text — so compose in streaming fashion, dropping each non-stale text
immediately instead of collecting the full map). Only stale rows keep
their text for embedding.

**P13 [P1] `pass.rs:1040–1150,1256–1298` — refusal-producing fetches
are unbudgeted: worst case the whole queue of kurji GETs per pass.**
`look_budget` gates model calls only; thumb/blob fetches that end in
415/404/too-big don't count. A fresh box where thumbs are still
rendering 404s the whole queue — up to I sequential GETs and I refusal
rows per pass, all expiring after the 1 h TTL and repeating.
*Fix:* cap fetches per pass (e.g. `look_budget × 4`), leaving the
queue order to bring the rest next pass.

**P14 [P2] assorted per-pass allocation waste.**
`group_of_map` built twice per pass cloning every member+id
(pass.rs:127–132,976,1212); `nudges.b3s` is a `Vec` probed by
`contains` inside sort comparators (pass.rs:990–996,1224,1394 — make it
a `HashSet` once per pass); `Nudges::covers` allocates two `format!`
per comparison (L324–330); `standing_count` (pass.rs:425) rebuilds
tier2 listings per unjudged dir (memoize with P9); `adopt_looks` clones
every image's `Facts` row to diff (db.rs:854–888); `mark_churn` clones
all group ids (db.rs:594); arrivals clones a B3 per fact per owner and
re-reads `LANLI_SETTLE_SECS` from the environment per cohort row
(arrivals.rs:108–189 — hoist it; env access takes a process lock).

**P15 [P2] `smuni/src/unicode.rs:47` — `is_punctuation` binary-searches the
Unicode table for every ASCII letter.**
`words()` calls it per char; recipes are ~95 % ASCII. *Fix:*
`if c.is_ascii() { return c.is_ascii_punctuation(); }` — ~5–15 % off
tokenize time.

**P16 [P2] `smuni/src/vectors.rs:131–139` — `append` opens the file and
stats it per call.** V appends × 4 syscalls ≈ 1.2M syscalls (~2–6 s) on
a first pass. Subsumed by R6's Sidecar handle (owned fd, running
offset).

**P17 [P2] root `Cargo.toml` — debug-profile embedding is 17× slower
(1,992/s vs 33,498/s), which drags every dev-lane test that embeds.**
*Fix:* `[profile.dev.package.smuni] opt-level = 3` — the crate is pure
and stable; keep the goldens' >500 texts/s floor from flaking on
loaded machines by moving the wall-clock assert behind `#[ignore]`
(goldens.rs:214–237) with the print kept.

**P18 [P2] `db.rs:1272–1312` — `facets`/`facet` count by building
per-key Vecs and BTreeSets per request.** Tens of ms at scale; fine
until the guard stalls above are gone, then worth a cached per-facet
owner count. Note the root `date` headline counts folded members while
the cells hide them — headline ≠ Σ leaves for `date` (decide and
document, S6).

### R — robustness

**R1 [P0] `pass.rs:690–695` — a per-input 4xx from the big model is
treated as "model down": permanent judgment stall.**
No refusal is cached, `judged` isn't touched, `give_room` doubles to
the 4 h cap — and the queue sorts the *biggest* group first, which is
exactly the one that overflows a household model's context (llama.cpp
answers 400). One oversized group poisons all judgments indefinitely.
*Fix:* 4xx ⇒ named cooling refusal for *that input* (413/400 final),
`continue`; reserve backoff/`upstream_down` for 5xx, transport,
timeout.

**R2 [P0] `pass.rs:1153–1164` — one image the small model 4xxes on
permanently blocks the look pipeline.** Status error aborts the pass,
caches nothing, burns a budget unit; the deterministic queue order
migrates the poisoned image to the front and it blocks everything
behind it, every pass, forever. *Fix:* same as R1 — on an answered
status error, `refuse(&err)` and `continue`; only silence returns.

**R3 [P0] `pass.rs:1330–1336` — one WAV the transcriber 500s on
permanently blocks all listening.** Same head-of-line shape as R2,
`hear_candidates`'s order is deterministic too. Same fix. (R1–R3 are
one policy landed three times — or once, if the spend loops unify;
see Phase 3.)

**R4 [P1] `pass.rs:696,936,1337` — unbounded response bodies from
every model door.** `res.json::<Value>()` / `res.text()` buffer
whatever the upstream streams, bounded only by the 300 s timeout. The
landlord clause lets these URLs point anywhere. *Fix:* check
`Content-Length` when present, read via `bytes_stream()` with a hard
cap (a few MB); over-cap ⇒ named refusal. Also enforce the thumb cap
before buffering (pass.rs:1141–1147,1292–1298), and cap accepted-reply
arrays (`parts` ≤ 32, `worth_a_look` ≤ 16, tier2 `reason` — judge.rs:
526–565, tier2.rs:221).

**R5 [P1] savefile format is written (7) but never read: a downgrade
silently loses tables, then overwrites the file.** `From<DBData>`
ignores `data.format` (db.rs:1510,1520–1541); serde drops unknown
fields — including non-regenerable `told`/`answers`/`profile` on a
format-8 → format-7 boot. *Fix:* `if data.format > FORMAT { refuse to
boot }` — the posture pool's `refuse_the_future` already takes.

**R6 [P1] `smuni/src/vectors.rs:131–139` — `append`'s offset comes from
`metadata().len()`: single-writer only, and nothing enforces or names
that.** Two concurrent appenders both read len X, O_APPEND lands X and
X+row, both record X — one record silently addresses the other's
vector, in-bounds, so `wants()`'s reach check never heals it. **Traced:
not reachable today** — `sweep_service` is one task and `derive_free`/
`tier3_pass`/`embed_pass` are strictly sequential awaits — but the
guarantee is a convention two files away from the API, and a second
lanli process on one savefile dir would corrupt silently (no file
lock). Also: no fsync — on a power cut a data=writeback fs can persist
length but zero the pages: a zero row is a *valid* vector ("nothing to
say"), undetectable after the fact.
*Fix:* a `Sidecar` handle in smuni: `open(db_path, model)`, owned fd,
`append(&mut self, …) -> u64` (single-writer by `&mut`), internal
running offset, `reach()`, `get_into(offset, &mut [f32])`, `sync()`.
lanli calls `sync()` before every savefile write, so offsets are never
durable ahead of their floats. Land additively; migrate callers in
Phase 3; drop the old free-function file API in Phase 6.

**R7 [P1] nothing is ever pruned: `vectors` offsets+stamps, `leases`,
`judgments`, `judged`/`answers` grow monotonically; the sidecar file
only ever appends.**
`add_vector` only inserts; `replace_facts` drops facts but never the
offsets/stamps/leases keyed by departed b3s (~48 MB of JSON at F alone,
likely already past the "~40 MB savefile" estimate); every re-embed
appends 512 B and leaks the old row; a recipe bump orphans the whole
old file "simply unread".
*Fix:* retain `vectors[*].offsets/stamps` and `leases` against the new
key set inside `replace_facts`/`absorb_sweep`; migrate/prune
`judged`/`answers` on group-id vanish (D5); a judgments GC that
recomputes the live key set (look/hear keys from live b3s; judge/tier2
keys from live groups' canonical inputs under current+standing
versions) and retains — run at pass end, cheap against the maps it
already walks. Sidecar compaction: rewrite live offsets to a fresh
file, atomically swap, unlink non-current `*.vec.*` models (Phase 6;
the offsets map is the compaction plan).

**R8 [P1] `serve.rs:118–128` — no rate limit on any lanli door; `/when`
and `/correct` fan out to the big model unmetered; `/search`,`/marks`
are CPU amplifiers.** The stack is 503-handler + `concurrency_limit
(100)` + 30 s timeout; chunk and auth carry `common::utils::rate_limit`,
lanli has none. One user can pin 100 concurrent 30 s model reads.
*Fix:* the same per-IP tiers — strict on `/when`/`/correct`, relaxed on
GET views. Also: `read_sentence` builds a fresh reqwest client per call
with the crate's one per-request `.expect` (ends.rs:53) — share a lazy
client; return `enum ReadErr { NoModel, Bad }` instead of matching the
error *prose* to pick 503 vs 502 (ends.rs:85).

**R9 [P1] lock poisoning bricks every door until restart.** Every
handler does `.read().unwrap()`/`.write().unwrap()`; one panic while a
writer holds the guard (e.g. any `expect` in the sweep path) poisons
it: every request panics thereafter, and `save_db` refuses a poisoned
DB except at shutdown, so the periodic save stops too.
*Fix:* crate-local `read_db()`/`write_db()` that recover via
`unwrap_or_else(|e| e.into_inner())` — told writes are already
persisted eagerly and facts are regenerable, so recovery is honest.

**R10 [P1] request-shaped CPU with no caps: `filters`, `guesses.b3s`,
`colours.ids/places` are unbounded.** A 2 MB body of `near`/`text`
clauses = thousands of full-corpus walks under one request
(ends.rs:437,459,531–533; only `/colours` words are capped).
*Fix:* 400 past `filters ≤ 32`, `b3s ≤ 4096`, `ids/places ≤ 1024` —
one line per door, mirroring `MAX_COLOUR_WORDS`.

**R11 [P1] `ends.rs:329–336` — every told write serializes the whole DB
(`write_down`), errors swallowed.** With P10's clone this is the
biggest write-amplifier in the crate; `.ok()` drops save failures on
the floor ("on disk now" can silently be false).
*Fix:* dirty-flag + one debounced saver task (coalesce to ≤ 1 save per
~2 s), log failures loudly; the pool seal already debounces behind it.

**R12 [P1] `sweep.rs:272–292,383–390` — pagination has empty-page
guards but no progress guard; one failed page aborts the whole sweep;
retry is a flat 5 s redo-everything.** A kurji answering `more=true`
with a repeating page loops forever; a box flaky at dir #4000 re-walks
4000 dirs every 5 s (thousands of sequential GETs each round, fresh
PASETO per GET). *Fix:* break-as-error when `after` doesn't advance;
per-page retry with small backoff inside `walk_tree`/`fetch_facts`;
cap total pages.

**R13 [P1] `sweep.rs:44–75` — the nudge queue is unbounded, O(n)
dedup, and drops what a pass couldn't afford.** Any logged-in user
grows `NUDGED` without bound via the socket (no path-length cap, no
ownership check); `take_nudges` empties it and nothing re-queues the
unserved — the "stays nudged for the next" comment is false.
*Fix:* BTreeSets with a size cap (drop-oldest), cap `path` length at
the socket, have the passes push unserved nudges back. (Ownership
gating on nudge paths: Ruling 5.)

**R14 [P2] `smuni/src/rules.rs:332–343` — `civil_secs` accepts Feb 30/31
and answers a *wrong* date, not none.** `2019-02-31` maps to ~Mar 3 —
against the floor's "never wrong, only quiet" doctrine. Also
`name_date` (L314–328) takes only the first regex match:
`20991231_20190704.jpg` finds 2099, fails the window, and never tries
the plausible second. *Fix:* round-trip filter
(`civil_ymd(secs) == (y,m,d)`); `captures_iter`. Both change dates on
real corpora — note in the phase gate.

**R15 [P2] `smuni/src/judgment.rs:107–120` — a refusal under the newest
previous version shadows an older standing answer.**
`older.iter().find_map(|k| get(k)).filter(!refused)` stops at the first
version with *any* row; with `previous = [v1, v0]`, a v1 refusal hides
a good v0 answer — "an old answer is borrowed" says the v0 answer
should stand. *Fix:* move the filter inside the `find_map`.

**R16 [P2] told hygiene.** `told_id` hashes label/person/event/shelf
values without field tags — `label:"Rosa"` vs `person:"Rosa"` in the
same second collide and the second silently overwrites (told.rs:188);
`read_into` lets unbounded model text replace the person's ≤ 2000-char
sentence (told.rs:331). *Fix:* domain-tag each field in the hash (new
rows only — stored ids keep); cap notes at `TEXT_MAX`.

**R17 [P2] `smuni/src/clusters.rs:114–120` — recursive `find` with no depth
bound.** Min-index union + continuous compression bounds observed depth
(no practical overflow constructed), but blocking-thread stacks are
2 MB and the proof is subtle. *Fix:* iterative two-pass find — five
lines, removes the reasoning burden.

**R18 [P2] misc, each ≤ 10 lines.** `tags.dedup()` only removes
adjacent duplicates (look.rs:274 — seen-set); a text blob's 404 is
refused as `NO_THUMB` (pass.rs:1081 — add a `NO_BYTES` reason);
lease_pass never caches a refusal for persistent non-413 failures, so
256 wedged blobs starve the queue (pass.rs:1423 — cooling `Lease{why}`
after repeated failures); a drop whose files all sit in folders dates
its root "Jan 1 1970" (groups.rs:249–264 — min over children);
mid-pass transport errors skip `adopt_looks`, so landed captions wait a
pass (pass.rs:1163,1186 — adopt before early returns).

### C — cache discipline

**C1 [P1] `pass.rs:547` + `judge.rs:769` — told evidence is compared as
a capped *count*, so a changed told can never trigger re-judgment once
the cap is full.** `told_texts(…).len()` with `TOLD_CAP = 5`: the 6th
word, or a delete+add in one window, changes `canonical_input` but not
the count — the rule skips before the cache is consulted and the
person's words are ignored indefinitely. *Fix:* a `told_mark` = blake3
of the capped texts, same shape as `names_mark` (savefile-compatible:
`Judged` is `#[serde(default)]`).

**C2 [P1] `tier2.rs:126–142` — `canonical_listing` doesn't sanitize
entry names: a filename with `\n`/`\t` forges listing rows, and two
different dirs can collide onto one cache key** (borrowing each other's
judgment through the standing fallback). judge.rs sanitizes (L294);
tier2 must match. This changes listings ⇒ **bump `PROMPT_VERSION`**
with the old one standing.

**C3 [P1] `pass.rs:723–742` — a parse-refusal repoints `judged` at the
refusal key, un-rendering the standing description until a good reply
lands.** `group_judgment` requires `refused().is_none()`, so the old
description (still cached under its old key) vanishes from the facets
for ≥ 1 h + budget. Breaks "what a person already saw stays". *Fix:*
keep the standing key in `Judged`; track the refusal in sibling fields
(`refused_key`/`refused_when`) so the TTL rule works without evicting
the render.

**C4 [P1] `judge.rs:761–779` — `wants_rejudge` never fires on
shrinkage.** `grown = members.saturating_sub(then.members)` — a group
that *lost* members (dedup cleanup, deletions) keeps its stale
description forever unless something else moves. *Fix:* symmetric
threshold on `members != then.members`, or a member-set mark.

**C5 [P2] `look.rs:97–103,223–235` — the read/heard prompts include
name/tags/transcript but the key is `version‖b3`; and one `LOOK_VERSION`
covers pictures *and* text/doc/video reads.** A rename never re-reads
(only true for pictures, where the input *is* the picture); bumping the
picture prompt re-reads every text head. `READ_HEAD_BYTES` affects the
input and no version covers it. *Fix:* a separate `READ_VERSION` (and
`HEARD_READ` under it); fold name/tags into those keys or document the
omission beside the constant.

**C6 [P2] contract-format coupling, unnamed.** `rhythm_line` and
`profile_texts` output is embedded verbatim in `canonical_input` — a
cosmetic tweak re-keys the whole corpus with nothing standing (standing
is per-version of the same input). The model name is deliberately not
part of any key ("same question, same answer on any machine") but that
choice is written nowhere. *Fix:* doc comments on both ("format is part
of `JUDGE_VERSION`; bump it if you touch this") + a pinned-string test;
one sentence in judge.rs naming the model-key omission as a choice.

**C7 [P2] queue-order vs doctrine.** The judge queue sorts
nudged > churn > standing > *then* depth (pass.rs:636–645): a churny
parent sorts behind its quiet children, so a `system` cover can land
after the children were spent, and "parent's description is the child's
context *this very pass*" is cross-pass by construction (the child's
input snapshots last pass's parent). *Fix:* partition nudged/non-nudged
and sort each depth-first (or pre-skip children of queued parents); fix
the doc sentence. Also `render_labels` files the group event on all
members *before* `parts` populate `named`, so part-named members get
both events — the label loop filters, the event loop doesn't
(pass.rs:840–871).

### S — scoping (each needs a ruling or a one-line doc exception)

**S1 [P1] `db.rs:1360–1365` — `dup_count` and the cluster name leak
housemates' data.** The leaf carries the household-wide member count
and a cluster id derived from the hash-smallest member's *filename* —
possibly another owner's. Anna learns bob holds 11 copies and sees a
fragment of his name; her `dups/<cluster>` listing then shows only her
own, so the count and the listing disagree. *Fix:* count asker-visible
members; name clusters from the quint (or the asker's own smallest
member at render time). Subsumes D6.

**S2 [P2] `told.rs:265` + `about.rs:90–95` — a group-targeted
correction covers housemates' members: anna's sentence renders on bob's
files, and her date dissolves bob's `when_guess`.** The gate is "any
group owner"; the reach is all live members. Contradicts told.rs's own
header. *Ruling 3:* reach = members the author owns (filter in
`covers`/`told_b3s` by author ∈ owners), or bless the current behavior
in the doc ("a shared pile is one pile").

**S3 [P2] `arrivals.rs:129` — co-owned unstamped files produce
duplicate arrival rows and leak the co-owner's username in the id.**
Answer only `Chain(asker)` cohorts at query time (Ruling 4).

**S4 [P2] `profile.rs:140–196` (`/devices`) — one shared file exposes a
machine's placard sentence and whole-machine rhythm years; `/colours`
places mean housemates' vectors into a shared folder's hue
(ends.rs:598).** Compute rhythm/mean over asker-owned members, or
document the aggregate as intended.

**S5 [P2] `/stats` + socket `status` answer household-wide totals to
any logged-in user.** Deliberate ("logged-in, like kurji's") — write
the exception into `docs/lanli.md` or scope the counts.

**S6 [P2] `date` facet headline counts folded members while its cells
hide them** (db.rs:1250–1257 vs 1179–1190): headline ≠ Σ leaves.
Decide (count folded out of `dated`, or document) — cosmetic either
way.

### Verified sound — do not re-analyze

- **No lock guard is held across an `.await` anywhere in the pass or
  door paths** — every snapshot is block-confined; writes are
  single-statement temporaries. The problem is guard *duration*, never
  guard *misuse*.
- **The savefile write was atomic** (tmp + fsync + rename + dir-fsync,
  `common/src/init/mod.rs:262–267`); `#[serde(default)]` coverage was
  complete. The plaintext savefile itself has since folded away
  (2026-09-11, `docs/lanli.md`) into the redb spine — the old file is
  deleted, not read — and R5's gate retired with its `format` field.
- **smuni's tokenizer is not quadratic** — the greedy backoff is
  bounded by the longest vocab entry (18 bytes), ~5–8 allocations per
  call; `unicode.rs` lookups are **binary search** with sortedness
  test-enforced; the `[`-scan is byte-safe.
- **The f16 codec rounds ties-up (not RNE), and it doesn't matter** —
  the weights were produced by this same codec (`convert.rs` is the
  only sanctioned producer — regenerating with numpy would move a
  handful of tie values), MODEL.toml's error numbers were measured
  through it, goldens hold with 0.999999975 headroom.
- **`give_room` backoff is a correct capped exponential** (600 s → 4 h,
  reset on any parsed answer); **budgets count calls honestly**; a
  nudge bypasses the rule, never the budget; refusal TTLs are honored
  at all call sites with named-final reasons distinguished.
- **`cluster()` output is deterministic** despite HashMap iteration
  (min-index roots, order-free predicates, sorted output);
  rung 3 checking `uf.find` equality before the owner gate only elides
  redundant work, never creates a fold.
- **The fold's four hiding-guards hold and are each tested**
  (db.rs:1170–1191; tests L1811–1886): dead rep ⇒ no fold, same date
  cell, owners-subset, cluster-of-one folds nothing.
- **`walk_tree` uses an explicit stack** (no recursion risk); the
  `.receipts` dark-subtree logic is correct and tested; the sweep
  debounce/shutdown races are tested.
- **`render_labels` is idempotent** (equality-gated `moved`, pure
  `UP_DECAY`, BTreeMap order gives parents-first); scores may
  legitimately drop on a lower-confidence rejudge.
- **The vectors append race is unreachable today** (one sweep task;
  strictly sequential awaits traced through sweep.rs:532/616/647 and
  pass.rs:391/405–413) — R6 makes it unrepresentable instead of
  unreachable.
- **judge.rs's canonical input framing is collision-safe** (`cap()`
  collapses interior newlines; member names sanitized).

## Rulings needed — the product decisions, named

Each is one paragraph with the user before its phase lands; defaults
proposed:

1. **Owner-closed clusters (D2).** Default: post-split components into
   owner-closed groups; a multi-owner member may appear in each owner's
   group. (Phase 1.)
2. **Multi-owner loose chains (D4).** Default: bucket by owner set,
   one group, united owners. (Phase 2.)
3. **Told group reach (S2).** Default: a correction reaches the members
   its author owns. (Phase 4.)
4. **Arrivals for co-owned unstamped files (S3).** Default: answer only
   the asker's own chain. (Phase 4.)
5. **Nudge ownership (R13).** Default: cap + validate only; ownership
   gating deferred (a nudge only reorders spend). (Phase 3.)
6. **Household-wide aggregates (S4/S5/S6).** Default: scope `/devices`
   rhythm and `/colours` means to the asker; document `/stats` as the
   named exception; count folded members out of `dated`. (Phase 5.)

## Contracts that must not move

The reshape is large; these are the fixed points every phase inherits:

- **The golden fixtures are the tokenizer/embedder contract** —
  byte-equal ids on all 57, cosine ≥ 0.999, the 7 zero-vector texts
  stay zero. `IDENTITY = "potion-base-8M-f16"` is frozen.
- **Cache-key bytes are sacred**: any change to `canonical_input`, a
  prompt, `record_text`, or a head cap is a version bump
  (`JUDGE/LOOK/READ/RECIPE_VERSION`) with the old version standing via
  `PREVIOUS_VERSIONS` — never a silent re-key. (`canonical_listing` and
  `PROMPT_VERSION` retired with the tier-2 directory prompt,
  2026-09-25.)
- **`SIDECAR = "potion-base-8M-f16+r1"`** naming discipline + the
  compile-time model-prefix assert (near.rs:64–84).
- **Thresholds are measured, not tuned by eye**: `NEAR_DUP_COSINE`
  0.88 inside the 0.770–0.947 gap; `NEAR_LIKE` 0.55; `NEAR_WORD` 0.10;
  anchors pairwise < 0.75; `lift` floor/monotonicity. The near.rs
  fixture tests pin all of them — a refactor that moves one has changed
  the model, not the code.
- **`cluster()`'s signature and output contract**:
  `Vec<BTreeSet<String>>` (`smuni/src/clusters.rs::cluster`; lanli
  converts to its `B3`), ≥ 2 members, deterministic order. MIH and
  banding change freely behind it.
- **Savefile: additive-only** plus R5's future-refusal gate — both
  retired with the plaintext savefile, which is deleted, not read
  (`docs/lanli.md`, 2026-09-11); persistence is the redb spine. The old
  shapes still parse (`slepau/lanli/src/db/tests.rs:an_old_shape_with_its_format_field_still_reads`),
  and the file itself goes
  (`slepau/lanli/src/db/spine.rs:the_old_savefile_is_deleted_not_opened`).
- **Door shapes** — `tests/it/lanli.rs` and `mount_facets.rs` pin the
  HTTP/socket contracts; scoping fixes may *narrow* answers, never
  reshape them.
- **Zero vector = "nothing to say", never an error** — end to end.

## The phases — each pays alone, write sets disjoint

Rules of engagement: phases are sequential seams; the tracks inside a
phase have **disjoint file write sets** and can run as one parallel
wave. Commit per seam. Any cross-track integration (named below) is a
separate tiny commit at phase close, after both tracks merge. House
style throughout: hard tabs, `rustfmt.toml`, doc comments in the
crate's voice, tests named as sentences, no new dependencies
(`docs/smuni.md`'s refusal stands — MIH is std HashMaps, not a crate).

### Phase 1 — smuni stands faster (all inside `smuni/` + root `Cargo.toml`)

Three parallel tracks; nothing in lanli changes; lanli's tests must
stay green untouched (the API is stable, additions are additive).

**Track 1A — `smuni/src/clusters.rs`.**
- P1: rung 0 → per-owner multi-index hashing (6 blocks, 1-bit-flip
  probing, popcount verify). Keep `HAMMING_BITS = 10`.
- P2: rung 3 → owner-bucketed candidates + per-member window cap
  (200 size-nearest, constant documented like the others), or the
  sketch prefilter if the cap measurably costs recall on the fixture.
- D2 (Ruling 1): owner-closed post-split of components.
- R17: iterative `find`; keep min-index union (it is the determinism
  device).
- Stem clone → compute-once (`Vec<String>` keyed by index).
- New tests: MIH ≡ quadratic-reference property test (random corpora,
  sizes 0–2k, random owner overlap, random phash noise ≤ and > 10
  bits); an owner-closure test built on D2's bridge construction; the
  existing 11 tests untouched.

**Track 1B — `smuni/src/vectors.rs`.**
- R6: add `Sidecar` (owned fd, `&mut` append, running offset,
  `reach()`, `get_into`, `sync()`), **additive** — `VectorFile` stays
  until Phase 6 removes it. Document the single-writer rule where the
  type enforces it.
- P16 rides in for free (no per-append open/stat).
- `decode`-into-buffer variant for P8's door path.

**Track 1C — `smuni/src/rules.rs`, `smuni/src/judgment.rs`,
`smuni/src/unicode.rs`, root `Cargo.toml`.**
- R14: `civil_secs` round-trip validation; `name_date` `captures_iter`
  (first *plausible* match wins).
- R15: `standing`'s refusal-shadow fix (filter inside the `find_map`).
- P15: ASCII bail in `is_punctuation`.
- P17: `[profile.dev.package.smuni] opt-level = 3`; goldens'
  wall-clock floor behind `#[ignore]`.

Gate: `cargo test -p smuni` green (goldens byte-identical);
`cargo test -p lanli` and `cargo test -p kurji` green **unchanged**
(kurji shares `kind_of_parts`/`name_date_plausible`; R14 can move dates
on synthetic names — if a lanli/kurji test moves, the *test* said
Feb 30 was a date, fix the fixture, and say so in the commit).

### Phase 2 — the db core (the foundation everything else waits on)

Two parallel tracks. This is the biggest phase; commit in seams
(mechanical move first, then fixes, one per commit).

**Track 2A — `slepau/lanli/src/db.rs` → `slepau/lanli/src/db/`.**
The decomposition (state ownership per module, methods follow their
state):

| module | owned state | key methods |
|---|---|---|
| `db/facts.rs` | `facts` | `get/facts_len/facts_iter`, raw swap+diff, `keys_of`, `confident` |
| `db/cache.rs` | `judgments`, `patience` | `remember/judgment*/tier2_judgment`, `look_of/heard_of/look_standing/borrows_a_look`, `fill_looks/adopt_looks`, `standing_count` |
| `db/render.rs` | `index`, `rule_labels`, `labels`, `events`, `clusters`, `clusters_from`, **new `dup_index`**, **new `media_index`** | `rebuild_index`, `set_labels_events/set_clusters`, `facets/facet/leaves/visible/owned_under`, `label/event_scores`, `dup_of` |
| `db/grouping.rs` | `dirs`, `groups`, `churn` | `set_dirs/regroup/groups/dirs`, `mark_churn/churn_of`, `left_places`, `group_judgment`, **new** judged/answers migration on regroup (D5) |
| `db/vectors.rs` | `vectors` (VecIndex, offsets behind `Arc`), `leases` | `vec_index/add_vector/vectors_len`, `text_candidates/unvectored`, `lease/remember_lease` |
| `db/human.rs` | `told`, `judged`, `answers`, `profile`, **new `ToldIndex`** | the accessors, `GroupAnswer`/`AnswerState` |
| `db/savefile.rs` | — | `DBData` + **new `DBDataRef`**, Serialize/Deserialize, `DBStats`, **format gate** |
| `db/mod.rs` | `last_sweep/last_pass`, the facade | **new `absorb_sweep(facts, dirs) -> u64`**, candidate queues (`look/hear_candidates`) |

Fixes landing during the move, each its own commit:
- D1: `dup_index` in `set_clusters`; `dup_of` = lookup. (The single
  highest-leverage change in the plan.)
- P4: `set_labels_events` (one rebuild); rep→keys precomputed per
  cluster in `rebuild_index`.
- P6: `absorb_sweep` — fill looks → swap facts+dirs → one rebuild +
  one regroup. sweep.rs adopts it in Phase 3 (until then it calls the
  old trio; both live for one phase).
- P7: `VecIndex.offsets: Arc<BTreeMap<B3, u64>>` (serde via
  `#[serde(with)]` or a wrapper — savefile bytes unchanged; writers
  mutate through `Arc::make_mut`, which copies only while a door
  briefly holds a clone).
- P8 (map half): `media_index: BTreeMap<MediaId, B3>` in
  `rebuild_index`.
- P9 (state half): the `shelved` memo and the tier2-listing memo, with
  their invalidation hooks (`set_dirs`, `remember`, judged/told
  writes).
- P11: `ToldIndex` (b3 → row ids, group targets expanded), maintained
  on told writes and `regroup`.
- P10: `DBDataRef` zero-copy serialize.
- R5: `format > FORMAT` boot refusal + test.
- R7 (map half): retain offsets/stamps/leases against live b3s in
  `absorb_sweep`; D5's migration in `regroup`.
- R9: `read_db()/write_db()` poison-recovery helpers (in `db/mod.rs`;
  callers adopt in Phases 3–4).

**Track 2B — `slepau/lanli/src/groups.rs`.**
- D4 (Ruling 2): loose files bucket by owner set.
- R18: drop-root `created` falls back to min over children.
- Chain-id doc comment updated to tell the truth about re-keying
  (the migration itself is 2A's, in `regroup` — generic over id
  shapes, so the tracks stay disjoint).

Gate: `cargo test -p lanli` green; new tests: dup_index ≡ scan on a
seeded corpus; absorb_sweep ≡ old trio (same index, same groups, one
rebuild — assert via a rebuild counter in tests); format-8 refusal;
ToldIndex ≡ told_for on seeded data; chain re-key migration keeps an
answer; owner-set chains are one group. `cargo test -p talebox --test
it lanli::` green.

### Phase 3 — the engine (three parallel tracks)

**Track 3A — `slepau/lanli/src/pass.rs`** (split into `pass/` if the
diff wants it: `pass/mod.rs` engine, `pass/spend.rs` the loop,
`pass/render.rs` the label tail — same write set either way).
- R1+R2+R3 as **one policy**: unify the three spend loops behind a
  small `Contract` trait (key, standing keys, request, parse, finality)
  — judge/look/hear are already uniform modules — then land "4xx ⇒
  named cooling refusal + continue; 5xx/transport ⇒ backoff + abort"
  once. If unification fights the diff, land the policy three times
  first and unify as the following commit; the trait is wanted either
  way by Phase 6's compaction driver.
- R4: bounded bodies (stream + cap), thumb cap before buffering,
  parser array caps.
- P3: cheap-marks-first candidate build; C1's `told_mark` rides the
  same `Judged` touch.
- C3: refusal keeps the standing render (sibling fields on `Judged`).
- C7: queue partition (nudged first, then depth within each), event/
  named fix in `render_labels`; adopt `set_labels_events`.
- P13: fetch cap per look/hear pass; R18's lease-failure cooling row
  and `NO_BYTES` reason; adopt_looks before early returns.
- P14: `group_of_map` once per pass; `Nudges` as sets; requeue unserved
  nudges (R13's pass half).
- R6 adoption: `embed_pass`/`tier3_pass`/`recluster` on `Sidecar`;
  `sync()` before every `save_db`; D7's one-recluster-per-cycle.
- P12 (call half): consume 2A's staged recipes API.

**Track 3B — `slepau/lanli/src/sweep.rs`.**
- P6 adoption: `sweep_once` calls `absorb_sweep`.
- R12: cursor progress guards, per-page retry with backoff, page cap.
- R13 (queue half): bounded nudge sets, drop-oldest.
- Watcher: reconnect backoff curve instead of flat 5 s.

**Track 3C — `slepau/lanli/src/near.rs`.**
- P12 (compose half): `recipes` staged — snapshot under the guard,
  compose/hash outside, stream-drop non-stale texts. Signature of the
  existing `recipes` stays; the staged variant is additive until 3A
  wires it (integration commit at phase close).
- P8: `near_scored` iterates offsets, `get_into` + dot over a reused
  buffer; `seed_vector` resolves one place from group membership;
  media-id seeds via 2A's `media_index`.
- `Vectors::open` clones the `Arc` (P7's consumption).

Gate: `cargo test -p lanli` + `-p smuni` green; new tests: a 400 from
the big box refuses one group and judges the next (R1); a 415 image
refuses and the look continues (R2); a 500 WAV likewise (R3); a 6th
told re-judges (C1); a refusal keeps the standing placard rendered
(C3); the nudge queue caps and requeues; a non-advancing cursor errors
instead of looping. `tests/it/lanli.rs` green.

### Phase 4 — the doors (four parallel tracks)

**Track 4A — `slepau/lanli/src/resolve.rs` + `search.rs`.**
- P5: allocation-free `hits`; pre-filter label names by token before
  expanding members.
- P9: `/marks` on the memoized shelved + the `(kind, word)` cursor;
  `/vocabulary` single told pass; both consume `ToldIndex`.
- P8 consumption on the `near` clause path.

**Track 4B — `slepau/lanli/src/told.rs` + `about.rs`.**
- R16: told_id field tags; `read_into` cap.
- S2 (Ruling 3): author-owned reach.
- P11 consumption: `/about` fetches told once; `/guesses` single pass.

**Track 4C — `slepau/lanli/src/ends.rs` + `serve.rs` + `lib.rs`.**
- R10: body caps (filters/b3s/ids/places).
- R8: per-IP rate limit tiers; shared lazy reqwest client; `ReadErr`
  enum → status mapping.
- R11: debounced saver (dirty flag; told doors mark, one task writes),
  failures logged loudly.
- R9 adoption: `read_db()/write_db()` at every handler.

**Track 4D — `slepau/lanli/src/socket.rs` + `arrivals.rs`.**
- R13 (door half): path length/shape validation on `nudge`.
- S3 (Ruling 4): chain cohorts answer the asker's own.
- P14 (arrivals): borrow b3s, hoist `settle_secs()`, single member
  pass.

Gate: `cargo test -p lanli` green; `tests/it/lanli.rs` +
`mount_facets` green (door shapes unchanged, answers only narrow);
new tests: a burst of corrections coalesces to one save; an over-cap
filter body answers 400; a second member's `/guesses` and arrivals stay
theirs.

### Phase 5 — dedup render + scoping rulings (one track)

Write set: `slepau/lanli/src/db/render.rs` + `db/cache.rs` +
`profile.rs` + `ends.rs` (colours only) + `docs/lanli.md` (the
doctrine notes).
- D3: the borrow wears the fold's owner rule.
- S1: asker-scoped `dup_count`, quint-based (or asker-visible-stem)
  cluster names — D6 rides along.
- S4/S5/S6 per Ruling 6, each either scoped or documented as the named
  exception.

Gate: `cargo test -p lanli` + it-suite; new tests: a housemate's
caption never surfaces on a photo they can't see; `dup_count` equals
the asker's own `dups/` listing length.

### Phase 6 — compaction, GC, cleanup, docs (two tracks)

**Track 6A — `slepau/lanli/src/pass.rs` + `db/vectors.rs`,
`db/cache.rs`.**
- R7 (files half): sidecar compaction at pass end when dead bytes
  exceed a threshold (rewrite live offsets via `Sidecar` to a fresh
  file, `sync`, atomic rename, savefile write after — the crash
  ordering is: new file durable, then offsets); unlink `*.vec.*` files
  of models no `VecIndex` names.
- R7 (judgments half): the live-key GC (look/hear keys from live b3s;
  judge/tier2 keys from live groups under current+standing versions).

**Track 6B — smuni deprecation + docs.**
- Remove `VectorFile`'s superseded free-function paths once nothing
  calls them (`smuni/src/vectors.rs`).
- C5/C6's version splits and doc-comment contracts
  (`look.rs`/`judge.rs`/`rhythm.rs`/`profile.rs` one-liners +
  pinned-string tests) — deferred here because each is a version bump
  and Phase 3 already bumped what it touched; batch the rest.
- Docs: `docs/smuni.md` + `docs/lanli.md` open-questions updated
  (compaction and fsync close; chain re-keying closes; the scoping
  rulings recorded), and this document's
  status line flipped per phase as they land.

Gate: `cargo test --workspace` + `agent fmt` + `agent check`; the
it-suite; a before/after table appended to this doc (see below).

## Validation — cost-ordered, per the house rule

Stop at the cheapest thing that can fail (`AGENTS.md`):

| when | what |
|---|---|
| every commit | `cargo test -p smuni` and/or `-p lanli` for the crate touched; `agent fmt` |
| phase close | both crates + `cargo test -p talebox --test it lanli::` (and `mount_facets::` when facet shapes were near) |
| Phase 6 close | `cargo test --workspace`; `agent check`; `agent nginx` only if routes moved (they don't) |
| never | the fed lanes — nothing here touches federation, placement or the wire |

**Numbers to capture at Phase 6** (append here; the claims above are
arithmetic, these make them measured): recluster wall time at I=150k
synthetic phashes before/after P1; `GET /search` and a facet leaf
listing at F=300k seeded rows before/after P5/D1; sweep write-guard
hold before/after P6/P4 (a `SweepStats.lock_ms` field is cheap and
honest); savefile bytes before/after R7's pruning; sidecar bytes
before/after 6A's compaction. A seeded-corpus generator already half
exists in the test fixtures (`near.rs::fixture`, `db.rs::seeded`) —
grow it, don't duplicate it.

## What this plan refuses

- **No new dependencies.** MIH, sketches, the Sidecar, the indexes —
  all std. `docs/smuni.md`'s refusal outranks convenience.
- **No redesign of the pass/sweep architecture.** The reconciler shape,
  the budgets, the standing rule, the recipe, the thresholds — all
  stay. This plan makes the existing design true at its own advertised
  scale.
- **No speculative caching layers.** Every cache added here (dup_index,
  ToldIndex, media_index, shelved memo, tier2 memo) replaces a measured
  linear scan and has a named invalidation hook. Anything else waits
  for the Phase 6 numbers.
- **No threshold retuning.** The measured fixtures own the constants;
  a rung that gets faster answers the same folds, and the property
  tests prove it.

---

## What was measured (Phase 6 close, 2026-09-10)

Every claim in this document above was arithmetic. These are the numbers
a run produced. Debug builds on one machine and synthetic corpora, so
**the ratios are the honest part, not the absolute times.**

| what | before | after | finding |
|---|---|---|---|
| rung 0, 20k rasters (1 owner, 2500 scenes) | 1.08–1.30 s | **115–129 ms** | P1 — MIH; ~10×, and the ratio grows with n |
| rung 0 extrapolated to I = 150k | ~60–75 s | **~1 s** | P1 — matches this document's estimate |
| embedding, dev profile | 7,609 texts/s | **110,939 texts/s** | P17 — 14.6× (estimated 17×) |
| …of which the ASCII punctuation path | 104,959 texts/s | 110,939 texts/s | P15 — +5.7 % alone |
| `cargo test -p lanli` wall | 1.72 s | **0.42 s** | P17's knock-on |
| sweep write-guard hold, F = 60k, rows moved | 830 ms | **650 ms** | P6 — one `regroup` saved (−22 %) |
| sweep write-guard hold, nothing moved | 502 ms | 499 ms | P6 — unchanged by design |
| `hits()` full scan, release, 50k × 3 fields | 31.6 ms | **28.4 ms** | P5 — and zero allocations on the ASCII road |
| `/marks`' three shelf questions | 204 ms | **129 ms cold, 61 ms warm** | P9 — the derivation itself 198 ms → 1.9 µs |
| savefile, 60k held / 20k still there | 48,400,528 B | **16,104,552 B** | R7 — −66.7 % |
| sidecar, same corpus | 30,720,000 B | **10,240,000 B** | R7 — −66.7 % |
| `compact_sidecar` | — | 54 ms | R7 |
| `forget_judgments` (write guard) | — | 74 ms | R7 — dropped as dead 2026-09-25 |

Reproduce the savefile, sidecar and `compact_sidecar` rows with
`cargo test -p lanli --lib the_tidying_measured -- --ignored --nocapture`
(it also prints P12's guard hold and `make_mut`; the GC row's machinery
was dropped as dead on 2026-09-25 and the test no longer prints it).

### P5's fix sketch was wrong, and the number says so

This document prescribed "char-wise case-folded matching". It was built,
measured, and **is 5× slower than what it replaces** (1.05 s vs 0.21 s,
release, 50k rows × 3 fields × 3 tokens): `str::to_lowercase` converts
ASCII in bulk and is not a per-char fold. What shipped is a byte path
with an exact `to_lowercase()` fallback for anything non-ASCII, proved
equal on a table of tricky inputs (Turkish dotted/dotless I, ß/ẞ, final
sigma, CJK, an empty needle).

**The honest read: the premise was half right.** The allocation churn was
real and is gone; the CPU win is 10–30 %, not an order of magnitude.

### P12's guard-drop did not land, and the refusal is measured

P12's *streaming* half landed (`stale_recipes` composes, marks and drops
each non-stale text as it goes), which removes the 300–450 MB spike
outright. **"Compose and hash outside the guard" did not land**, and the
reason is both structural and numeric:

- **Structural.** `facts` behind an `Arc` does not free the guard.
  `stale_recipes` also reads `groups`, `labels`, `events`, `rule_labels`,
  `told_index` and `vectors`; a *consistent* snapshot needs all seven.
  Landing the sketch means Arc-ing six more fields across four db modules
  — and two of them (`facts` via `adopt_looks`, `told_index` via the told
  writes) are mutated **in place on the hot path**, so both would take a
  copy there.
- **Numeric** (release, F = 60k): the hold is **58 ms of READ guard**,
  once per pass, and passes are minutes apart — doors keep answering
  through a read guard; only a writer waits. One contended
  `Arc::make_mut` is **36 ms**, 63 % of what it saves, and `adopt_looks`
  runs every pass. For scale, `absorb_sweep` holds the **write** guard
  longer than 58 ms on every sweep.

**This is a measured no, and it stands.** The honest alternative, if it
is ever revisited, is chunked reads under repeated guards — which needs
an owned b3→facts snapshot per chunk and is a design change, not a
cleanup.

*(An earlier draft of this table read the debug-build pair 358 ms / 42 ms
as pointing the other way. The release numbers above and the structural
argument settle it; the debug figures were measuring a different build
and only one of the seven fields.)*

### The compaction's crash window, closed

Not in the original findings, and **flagged rather than built** at the
time: between `compact_sidecar`'s rename and the offsets' durable write,
the box-local row still held the OLD offsets, which now addressed the
NEW, shorter file. Offsets past its end re-embedded correctly;
**offsets that still landed inside it named the wrong row.**

**Closed 2026-09-25, swept 2026-09-26 at `c79826f0`.** The `reach`
generation this section asked for was built as `VecIndex::generation` —
the sidecar file's own identity (`ino`) and length. `compact_sidecar`
writes the old file's generation down *before* the rename, then the new
offsets and generation together after it, both through the spine's
durable local row; every read door asks `VecIndex::generation_stands`
first (`near::Vectors::open`), and `DB::reconcile_sidecar` drops and
re-embeds what a boot finds pointing at a file that is not the one the
row names. A crash between the two writes now reads as "no vector",
never as a wrong one.

## Ledger — what landed, what did not, and what is new

**Landed in full:** D1, D2, D3, D4, D5, D6 (leak half), D7, P1, P2, P3,
P4, P5, P6, P7, P8, P9, P10, P11, P13, P14, P15, P16, P17, P18's premise,
R1, R2, R3, R4, R5, R6, R7, R8, R9, R10, R11, R12, R13, R14, R15, R16,
R17, R18, C1, C2, C3, C4, C6, C7, S1, S2, S3, S4, S5, S6, and all six
rulings at their proposed defaults.

**Landed partly, deliberately, with the reason recorded:**

- **P12** — streaming yes; the guard-drop is a measured refusal (above).
- **C5** — landed in two halves: `READ_VERSION` was split out and the
  omission documented first, then the read path was actually keyed by it.
  The first half alone did not fix the finding, because `look_of` read a
  non-audio look back through a kind-less `input_hash`; that is what the
  second commit repaired.
- **D6** — the *leak* half is closed (no housemate's filename can appear
  in your `dups/` URL). The *churn* half is deliberately not: a cut is
  named `<stem>_<quint>` off its own hash-smallest member, so the name
  still moves when a hash-smaller file of that cut's **own owner**
  arrives. Ratified as accepted and documented in `docs/lanli.md`: the
  plan rates D6 P2/cosmetic and nothing persistent references cluster
  names (re-verified), so the churn costs a facet URL its stability and
  nothing else, while `dup_<quint>` would cost every person a readable
  name forever.

**New findings, discovered while building:**

- **N3 [P1, UNFIXED] — stamped and unstamped chains share one id
  namespace.** `groups.rs` buckets `loose` by `(owners, stamped)` but
  formats **both** as `chain/<owners>/<first>`. A stamped one-file drop
  and an unstamped old record with the same owner set and the same
  `created` second collide, and the second `insert` silently wins — one
  group's members vanish. **Pre-existing, not caused by D4.** Left alone
  deliberately: fixing it re-keys chain ids a second time in the same
  release as D4's re-key, doubling the migration surface for no extra
  safety. The fix is to put the stamped flag in the id and let D5's
  migration (generic over id shapes, precisely for this) carry the rows.
- **N5 [P0, FIXED] — the head-of-line stall survived on a 200 with a
  garbage body.** The R1/R2/R3 policy is status-shaped, so a door
  answering 200-with-unparseable-content to one input stalled its queue
  forever — R1 wearing a different hat. Closed with the same per-input
  stumble counter, mutation-checked.
- **N1 [out of scope] — kurji still disagrees with smuni about what a
  date is, in the day alone.** R14 made `smuni::rules::civil_secs`
  round-trip-validate and `name_date` take the first *plausible* match.
  kurji's name rung now shares the window
  (`smuni::rules::name_date_plausible`, `slepau/kurji/src/db/taken.rs`)
  and its `the_name_rung_agrees_with_smuni_about_what_is_a_date` sweeps
  `19750304.dat` and `20991231.dat` against `smuni::rules::name_date` —
  but `db/probe.rs`'s own `civil_secs` still takes day 31 in any month,
  so `2019-02-31.jpg` is undated by smuni and dated 2019-03-03 by kurji,
  and a Feb-30/31 shape is not in the test's list. A hole in the test,
  not agreement. Belongs in `docs/kurji.md` §Hardening.

**Rulings taken beyond the six:** a per-input failure counter above the
status table (R1–R3 + N5), and Ruling 3 applied everywhere a told is read
back rather than at one door.

**Three things a later pass should know:**

- **The GC is gone, and its namespace coupling with it.** The live-key
  GC (`DB::doomed_judgments` naming, `DB::forget_judgments` dropping)
  could only ever run on a spineless DB, and a running box is always
  spined, so it was dropped as dead on 2026-09-25 (`c2ed3b55`). A spined
  box's `judgments` rows are the log's rows: no namespace is deleted for
  being unnameable any more.
- **C5's re-key has a one-off spend.** Every text head with a cached read
  is re-read once under `READ_VERSION`, at the small model's price —
  budgeted, standing-first, and the caption stays on screen throughout. A
  test asserts exactly that rather than hiding it. A copy-forward on a
  standing look hit would avoid it but would change the look's
  version-bump policy in general, so it was not taken unilaterally.
- **A pre-existing flake, now likelier.**
  `a_stumble_with_an_answer_after_it_is_forgotten` drives the
  process-global `STUMBLES` ledger with synthetic `now` values, and
  `stumbled`'s TTL retain is relative to whatever `now` it is handed — so
  a test calling `stumbled` with the real clock at the wrong moment wipes
  its counter. The 5xx tests already did this; N5's two add more callers.
  Never observed to fail across ~15 full runs. Fixing it means changing
  an existing test's inputs.
