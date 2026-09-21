# RAM at scale — kurji, lanli, and the seal lane

The complaint, measured on the dev box (15 GiB, no swap, 273,961 media
records / 278,145 facts rows): kurji at 3.2 GB and one core pegged while
"idle", lanli at 4.33 GB when first measured and **7.25 GB (47%) 45 min
later** — and both have been killed mid-ingest, which is what a 502 on
`/kurji/ingest/have` was. chunk sits at 25 MB on the same box. The target is **millions of records on both**, on
Pi-class hardware, without any of this.

This document is the design for getting there. It is written from a fresh
reading of the code, not from the incident notes alone; every claim below
carries its file. The one-line diagnosis first:

> Neither service's *live* data justifies its RSS. Both build
> **corpus-sized transients** — whole-DB serializations, full replacement
> maps, a checkpoint held in RAM and re-parsed per seal — over and over,
> and glibc's arenas keep the peak. The fix is not a tuning pass; it is a
> rule: **corpus-sized bytes may only exist as a stream.**

Two parts now. **Part I** (lanes S, L, K, A) is that fire. **Part II**
(lanes T, G, P, D, E, N, C, W) is the debt underneath it, found by the
2026-09-10 systemic audit — four independent passes: state plumbing,
persistence, build-vs-buy, cross-cutting. Its one-line diagnosis sits at
the top of Part II; the short form is that every hard-won fix in this
repo stopped at the border of the service that learned it. Done, for
this doc, means both parts hold — and enforce themselves (the compiler,
the type system, a gate that runs), not by being remembered.

## The rule

A slepau's resident set is `O(working set + compact indexes)`, never
`O(corpus bytes)`. Concretely:

1. **The truth lives on disk** (redb spine, savefile, sidecar); RAM holds
   compact indexes and hot records.
2. **No allocation scales with the corpus** on any periodic path (seal,
   save, sweep, boot). Streams with bounded buffers (≤ `CHUNK_MAX`,
   256 KiB) or spool files instead.
3. **Work per cycle is proportional to what changed**, not what exists. A
   seal with nothing new does nothing; a sweep that found nothing new
   allocates (almost) nothing.
4. **Hashes are `[u8; 32]`, ids are `u64`** in memory. Hex and proquint are
   door formats — the wire, the savefile, the UI — rendered at the edge.
5. **Determinism is load-bearing.** Same state, same bytes, or the pool
   grows without bound. Any change to an export path ships with a
   byte-identity assertion.
6. **Retention is real.** The allocator keeps what transients peak at, so
   the budget below is stated in RSS, measured with `rss_watch`, not in
   live-bytes reasoned about.

### The budget

| | today @274k | after this plan @274k | @1M (projected) |
|---|---|---|---|
| kurji RSS | 3.0–3.6 GB, ratcheting | ≤ 450 MB steady | ≤ 900 MB (M1), ≤ 350 MB (M2) |
| lanli RSS | 4.3→7.25 GB, +~370 MB/cycle unbounded | ≤ 700 MB steady | ≤ 1.2 GB |
| seal-lane transient | ~600 MB/cycle | ≤ 8 MB/cycle | ≤ 8 MB/cycle |
| no-op seal cost | 12 s CPU, 1938 fs touches | 0 | 0 |
| kurji boot peak | ~2× live | ≤ 1.2× live | ≤ 1.2× live |
| sweep transient (lanli) | ~4× corpus structures | old + changed rows + ~70 MB | same shape |

The numbers are commitments to measure against, not guarantees; each
milestone below ends with an `rss_watch` before/after and the honest
number goes in this table's history.

## Where the bytes actually are

### The seal lane (every spine service, and every savefile service)

| # | what | where | cost @274k |
|---|---|---|---|
| S-a | `Sealer.base` holds the serialized checkpoint in RAM forever | `common/src/spine/seal.rs:146` | 180 MB resident |
| S-b | every `envelope()` re-parses the base as `&RawValue` (full scan) and copies it into a fresh output `Vec` | `seal.rs:194-201` | ~360 MB churn + seconds of CPU per seal |
| S-c | `oplog_since(cp.seq-1, usize::MAX)` collects every op since the checkpoint into a `Vec` — observed 277,091 ops (27× policy) when seals fell behind | `seal.rs:193`, `spine/mod.rs:396` | 50+ MB per seal, growing |
| S-d | encrypt-then-ask: `seal_for` (zstd+AEAD) runs on **every** chunk before `has()` is consulted; a dedup hit paid full price | `pool/src/lib.rs:981-999` | 12 s CPU to write 0 bytes (seal 80) |
| S-e | checkpoint = `export()` materializes the whole `Data` + `to_vec` copies it again | `seal.rs:164-172`, `Schema::export` `spine/mod.rs:105` | 2× corpus per checkpoint |
| S-f | at a checkpoint, ops folded into `data` scatter across the id space → ~every CDC chunk changes; ~100% "new" seals after every checkpoint | envelope shape, `seal.rs:35-43` | full re-encrypt + re-store per checkpoint |
| S-g | restore parses the whole head into `serde_json::Value` first | `seal.rs:113` | 5–10× head size at boot/recovery — ~2 GB @274k, OOM @1M |
| S-h | the savefile lane's `seal()` serializes the **whole live DB** to a `Vec` per debounced save | `common/src/init/backup.rs:336-364` | 150 MB per seal (lanli) |
| S-i | `save_db` builds the whole DB as one JSON `String` — **pretty-printed in debug builds** | `common/src/init/mod.rs:247-251` | 191 MB String (dev), ~2× during growth |

The crypto makes the fix for S-d sound: the nonce is
`keyed-blake3(family_key, plaintext)` (`pool/src/seal.rs:219-223`), so
ciphertext — and therefore the address — is a deterministic function of
(key, plaintext, zstd version). A plaintext-hash cache legitimately
predicts the address.

The streaming machinery **already exists and is proven**:
`Pool::snapshot_reader` / `cut_stream` / `restore_head_reader`
(`pool/TO_FIX.md` item 1, done 2026-08-28; tests
`a_streamed_snapshot_is_the_buffered_one`,
`a_folder_seals_and_restores_as_a_stream`). The service lanes simply
don't call it. This plan is mostly *pointing the services at the door the
pool already built.*

### lanli

Live (savefile split, measured by key offsets in the 191.7 MB file):
`facts` 139.8 MB (73%), `vectors` offset+stamp maps 50.5 MB (26%),
`judgments` 0.7 MB, `leases` 1.0 MB, everything told ~1 KB. The 245 MB
f16 sidecar is mmap'd per question and is *not* the problem
(`near.rs:265-330` reuses one buffer per scan — that half is right).

| # | what | where | cost |
|---|---|---|---|
| L-a | `B3 = String` — 64-char hex, ~104 B/copy vs 32 raw; keys **and** cloned values in `facts`, `judgments`, `index`, `dup_index`, `media_index`, `clusters`, `dirs.files`, `leases`, `vectors.offsets`, `vectors.stamps`, every candidates `Vec` | `db/mod.rs:78` | 160–270 MB duplicated hex @274k; ~1 GB @1M |
| L-b | the sweep holds **four corpus-sized structures at once**: `rows: Vec<FactsRowIn>`, `spots` (every file's dir-chain as owned `String`s), the full replacement `new: BTreeMap<B3, Facts>`, and the old `facts` — then swaps and rebuilds every derived index | `sweep.rs:709-734`, `db/mod.rs:339-358` | ~1–1.3 GB peak per sweep @274k |
| L-c | `Facts` is fat: ~15 `String`s + 2 sets + 2 vecs per row; the look fields (`caption`, `seen_text`, `tagged`, `heard`) are cache-derived duplicates | `db/facts.rs:18-105` | 600 B–1.2 KB/row live |
| L-d | savefile + pool seal + 2-hourly `legacy_backup` are three separate whole-DB serializations (S-h, S-i above) | `serve.rs:63-84,187-194` | ~500 MB churn per settle |
| L-e | 15 threads × glibc arenas keep the peaks of L-b/L-d | `smaps_rollup`: 7.23 GB anon (151 arena maps + 664 MB `[heap]`), 11 MB file-backed, VmHWM 7.55 GB | the ratchet itself: ~370 MB retained per cycle, no plateau |

Watched live to the end (2026-09-10), the ratchet is **not a one-time
step**: under a judge load landing 39–96 changed rows per ~6-min cycle
(genuine progress — looks arriving from the model lane), each cycle runs
a full 278k-file sweep, a full 193 MB save and a full 146 MB seal, and
glibc keeps ~370 MB of the transients — 4.33 → 7.25 GB in 45 min
(+65 MB/min) with the box at 250 MB free. Two consequences for the design:
**S1 never fires here** (these seals are not no-ops; the work is real,
only its allocation shape is wrong), so the ratchet's antidote is
L2 + L3 + A2, not S1; and the envelope's `plain` grows ~370 KB/cycle
(~90 MB/day) of genuine judgment bytes — the streamed lane must assume a
corpus that grows *while it runs*, not a static one.

lanli already has the right patterns half-installed: `DBDataRef` (borrow,
don't clone — `db/savefile.rs:112-138`), `Arc<BTreeMap>` offsets with
`make_mut` (`db/vectors.rs:20-48`), mmap'd floats. The design below
finishes the thought.

### kurji

| # | what | where | cost |
|---|---|---|---|
| K-a | full RAM mirror: `HashMap<MediaId, LockedAtomic<Media>>` + 6 derived indexes, while redb is the declared truth | `db/mod.rs:555-651` | the resident floor |
| K-b | boot materializes the corpus **twice**: `spine.export()` → `DBData` → `From<DBData> for DB` | `db/spine.rs:575-591`, `db/def.rs:2666-2765` | 2× live at every boot |
| K-c | checkpoint export builds `DBData` (a `Vec<Media>` of everything) then serializes it to one 180 MB buffer (S-e) | `db/spine.rs:417-468` via `Schema::export` | 2× corpus per checkpoint |
| K-d | `From<&DB> for DBData` deep-clones every record **and iterates a `HashMap`** — `media` order is nondeterministic, the exact trap `sorted_versions` was built against, one field over | `db/def.rs:2818-2843` | latent dedup-destroyer (adopt/CLI paths today) |
| K-e | `Media` carries `Option<Probe>`/`Option<Exif>` **inline** (fat even when `None`), plus per-record `Arc<RwLock>` | `db/meta.rs:119-138`, `db/mod.rs:103-145` | observed ~7.9 KB/record RSS vs a few hundred B of truth |
| K-f | the seal cycle churns ~600 MB (S-a/b/c/e) every 30–70 s under load; arenas keep it | measured: 2013→2962 MB in 6 min, never returns | the ratchet + the pegged core |

chunk is light not because it is smarter but because its corpus is 1 MB
(`chunk.spine.redb`); kurji and lanli are the first slepau whose corpus
outgrew the "serialize the world" idioms. That is the actual answer to
"why aren't these light too" — the idioms don't scale, and these are the
first services to feel it.

## The design

Part I first — three lanes, ordered by leverage. Each item names its
compat pin and its test. Nothing here changes a wire format, a savefile
format (`FORMAT` stays 7), an envelope byte, or a pool address.

### Lane S — the seal lane (`common/src/spine/seal.rs`, `common/src/init/backup.rs`, `pool/`)

**S1. A seal with nothing to say costs nothing.** `Sealer` remembers
`(checkpoint_seq, oplog_end)` of its last successful seal;
`seal_spine` returns early when neither moved and no checkpoint is due.
Same for the savefile lane: the loop remembers a save-generation counter
bumped by `notify_saved` and skips the seal when nothing was saved since
(the 2-hourly tick still seals unconditionally — the heartbeat that keeps
one fresh head per day regardless).
*Kills:* the seal-80 class, kurji's pegged core at idle.
*GC note:* a skipped seal touches no blob clocks — safe, because GC marks
reachability from heads, and a skipped seal references nothing new; the
put-touch exists for the seal-races-GC window only.
*Test:* two seals, no writes between → the second returns without touching
the store (a store spy / `SealStats` of zero, and no head minted).

**S2. The checkpoint leaves RAM; the envelope becomes a `Read`.**
- `Sealer.base` (the 180 MB `Vec`) becomes a **spool file**,
  `<spine>.checkpoint.json`, written once per checkpoint through a new
  `Schema::export_writer(txn, &mut impl Write)` — default implementation
  delegates to today's `export()` + `to_writer`, so auth/chunk/zarci
  compile untouched (kurji overrides it, K1).
- `envelope()` grows a streaming twin `envelope_reader()`: an `impl Read`
  chaining `{"spine_seal":1,"checkpoint_seq":N,"data":` + the spool file +
  `,"ops":[` + ops serialized in bounded pages straight off a redb range
  iterator + `]}`. No `RawValue` re-parse, no output `Vec`, no
  `usize::MAX` collect (S-b, S-c).
- `seal_spine` hands it to the **existing** `pool.snapshot_reader`.
- The savefile lane (`seal()`, S-h): serialize the live DB with
  `to_writer` into a spool file under the read guard (same consistency as
  today's `to_vec` guard), read `applied` first exactly as today, then
  stream the spool through `snapshot_reader`. The ordering promise
  ("applied before the bytes") is untouched — the bytes are cut while the
  guard is held.
*Compat pin:* byte-for-byte identity with the buffered path, asserted the
way `a_streamed_snapshot_is_the_buffered_one` already does — same bytes,
same chunks, same addresses, so old and new dedup against each other.
*Kills:* S-a, S-b, S-c, S-h; kurji's 599 MB/cycle swing; lanli's seal
transient.

**S3. Ask before encrypting.** `snapshot_chunks` consults an in-process
`plain-hash → Address` map before `seal_for`:
key = `keyed-blake3(family_key, plain)` (the nonce derivation the seal
computes anyway, `pool/src/seal.rs:219`), value = the address it produced
last time. Hit → skip zstd+AEAD, `store.freshen(address)` (the same
mtime-touch `put` does on a dedup hit, same DirLock, same GC semantics),
count the chunk, write nothing. Miss → seal as today, then record.
- In-process only, never persisted: a restart re-warms on the first seal;
  a zstd bump or key swap can't poison it (still: clear it on family-key
  change, and key the map by `family_key_id`).
- Bounded: ~10⁶ entries max (72 B each ≈ 72 MB worst case; evict oldest
  wholesale by clearing when full — simplicity over LRU bookkeeping).
*Kills:* S-d — the steady-state between-checkpoint seal drops from
"zstd+AEAD over 180 MB" to "CDC scan + one keyed hash per chunk".
*Test:* seal twice with an appended tail; assert the second seal's
crypto-path ran only for the new chunks (a counter on the sealer), and
that heads/addresses equal the uncached path's.

**S4. The checkpoint policy scales with the corpus.**
`checkpoint_due` becomes `ops > max(CHECKPOINT_OPS, rows/4)` (rows =
the schema's core table count, read at checkpoint time), keeping the
day-with-one-op rule. At 274k records a mass ingest folds every ~68k ops
instead of every 10k — 4× fewer full-corpus re-seals — while the ops tail
stays a bounded fraction of the corpus and is streamed anyway (S2).
`checkpoint_due` is also evaluated on the loop's wake (not only inside
`envelope()`), so a due fold schedules a seal instead of waiting for the
2-hour tick.
*Kills:* the 277k-op runaway; bounds S-f's frequency. S-f's *cost per
fold* is inherent to the envelope shape and accepted at ≤1M (see
"deferred" for the 10M answer).

**S5. Restore without the `Value` bomb.** `fold_pool_head` probes the
format with a one-field struct (`Probe { spine_seal: Option<&RawValue> }`,
serde ignoring the rest) and then deserializes `EnvelopeIn` directly from
the bytes. Two scans, near-zero intermediate heap, same refusals
(`FromTheFuture` before any fold, torn bytes as `Parse`) — and a head with
no `spine_seal` (the pre-`family.md` plain-Data spelling) is a `Parse`
refusal too, not a fold.
*Kills:* S-g — the difference between "recovery works at 1M" and an OOM
loop on the one day recovery matters.

### Lane L — lanli (`slepau/lanli/`)

**L1. `B3` becomes a 32-byte value.**
`struct B3([u8; 32])` — `Copy + Ord + Hash`, `Display`/`FromStr` as
lowercase hex, serde as hex strings so **every savefile byte stays put**
(BTreeMap keys included; `FORMAT` stays 7). Doors keep speaking hex;
parsing happens once at the edge (`ends.rs`, sweep ingest). Every clone
in every index becomes a register-sized copy; BTree nodes densify.
The compiler finds every site; the fallback (`Arc<str>`) is *not* taken —
`Copy` is the point.
*Saves:* ~200 MB live @274k, ~0.8 GB @1M, and roughly halves every
sweep/save transient that remains.
*Test:* savefile round-trip byte-identity on a fixture; hex parse/format
property (`parse(format(x)) == x`, refuse non-64-hex).

**L2. The sweep diffs at the door.** Today: materialize all rows, all
spots, a full replacement map, then swap (L-b). Instead:
- `walk_tree` first, kept **compact**: intern the dir-chains (one table
  of `Arc<str>` paths — 278k files live in a few thousand dirs), per-file
  `(dir_idx: u32, name: String, entry: u64, mtime)`.
- Facts pages then stream: per row, `derive` one `Facts`, **fill its look
  from the judgment cache first** (so equality against the live row is
  honest — the live row carries looks the fresh derivation lacks), compare
  under a short read guard, stash only *changed* rows and every seen key
  (`BTreeSet<B3>` = 9 MB @274k).
- One write guard lands it: upsert changed, drop unseen, `retain_live`,
  one `rebuild_index`, one `regroup` — exactly today's `absorb_sweep`
  semantics, same atomicity for readers, same `lock_ms` honesty.
*Peak:* old facts + changed rows + seen-set + compact spots — a
nothing-changed sweep allocates ~tens of MB instead of ~1.3 GB.
*Test:* the existing sweep tests keep passing (semantics unchanged); a
new one asserts a no-change sweep reports `changed == 0` **and** the
facts map is not rebuilt (pointer-stable spot check under `cfg(test)`).

**L3. Save and seal stream.** `save_db` serializes with
`to_writer(BufWriter(tmp))` into `write_atomic`'s temp file (a
writer-variant of `write_atomic`), **compact JSON in every build** — the
debug/release pretty split (S-i) retires; `talebox doc`/`jq` are the
pretty-printers. The pool seal and `legacy_backup` ride Lane S2's spool.
*Kills:* L-d. *Compat:* compact JSON is what release always wrote; dev
savefiles get smaller, nothing changes shape. The two small hand-copies
of the pretty/compact split (`talebox/src/first_boot.rs:761-764`,
`auth/src/bin/reset_pass.rs:66-69`) fold into the same writer helper
(D5).

**L4. `Facts` goes on a diet — savefile bytes unchanged.** With serde
adapters so the JSON stays identical: `kind` and `arrived` become enums
(strings on the wire), `media` and `entry` become `Proquint<u64>` (24-B
`String` → 8-B int), `drop`/`ingest` batch ids intern to `Arc<str>`
(thousands of rows share one batch), `seen_text` is capped at capture
(OCR of a document page must not be a resident novel). The look fields
stay in `Facts` (they are the read model) but stop being *persisted* —
they are cache-derived (`fill_looks`) and reload from `judgments` at
boot, which shrinks the savefile ~independently.
*Gate:* measured after L1/L2 — do L4 only if the budget table misses.

**L5. Answer-time clones follow.** `hear_candidates` /
`look_candidates` / `text_candidates` return `Vec<B3>` — after L1 these
are 32-B copies and stay as they are. The per-call `told` set rebuild is
noise once B3 is `Copy`.

### Lane K — kurji (`slepau/kurji/`)

**K1. The checkpoint export streams.** `KurjiSchema` overrides
`export_writer` (S2): walk `RECORDS`/`OWNERS`/`CLAIMS`/`ENTRIES`/
`CHILDREN` writing JSON straight to the spool — no `Vec<Media>`, no
`DBData`, no 180 MB buffer. Field order fixed by the writer =
`DBData`'s serde order; redb's key order supplies determinism (u64 range
scan — already sorted, already what `export()` emits today).
*Compat pin:* byte-identity with `to_vec(&Schema::export(txn))` on a
populated fixture — the dedup-preservation assertion.

**K2. `From<&DB> for DBData` stops lying about order.** `media` sorts by
id (today: `HashMap` iteration order — K-d, the `sorted_versions` trap
one field over). The deep-clone stays confined to the two cold paths that
need ownership (`adopt`, tests); `Serialize for DB` goes through a
borrowing `DBDataRef` mirror of lanli's (`db/savefile.rs:112`).
*Test:* two serializations of one state are byte-identical.
*Part II note:* D1/D2 finish this by **deletion** — once the boot and
checkpoint paths stop producing `DBData` at all, the sort guards only
`adopt` and `Serialize for DB` goes entirely. K2 stays the wave-0
stopgap because the trap is live today.

**K3. Boot builds the DB in one pass.** `load()` streams redb rows
directly into the final maps (heal, `stamp_policy`, `conversion_bytes`,
index building folded into the row loop) instead of
`export() → DBData → From` (K-b). The `From<DBData>` path remains for the
recovery ladder, which starts from owned data anyway.
*Peak:* 1.2× live instead of 2×. The honesty benchmark
(`the_honesty_benchmark_200k_records_500k_entries`) is the regression
gate for boot time.

**K4. `Media` gets a size pin.** `probe`, `exif`, `arrival` move behind
`Box` (`Option<Box<T>>` — 8 B when absent instead of inline structs);
a `cfg(test)` assertion pins `size_of::<Media>()` (kept at 216 B) so
the next inline field is a conscious decision. Versions maps stay: an
empty std `HashMap` allocates nothing.
*Saves:* measured after the transients die — the 7.9 KB/record observation
is mostly K-f churn + arena retention, and K-e's real share emerges only
once the noise is gone.
*Amended 2026-09-11 (kurji's bytes half, S1):* the record's pool address
is `Option<Box<Address>>` and `_type` became `Box<str>` to pay for it —
`Media` lands exactly at the 216 B pin with the JSON byte-identical.

**K5. The mirror becomes a cache — committed, ordered.** Direction
committed: redb is the record of authority; `media` becomes a bounded
map (hot `Arc<RwLock<Media>>` entries, LRU by the `HitLog` signal that
already exists) with redb fallthrough on miss (~µs against a warm page
cache; the SPINE_CACHE_MB 256 MiB cap is the real bound). The compact
skeleton stays fully resident: `owner_ids`, `by_hash`
(1M × ~72 B ≈ 80 MB), `by_taken`, `claims`, the tree. Whole-corpus walks
(stats, eviction scan, breakdown) become redb range scans.
*Committed, not gated (2026-09-10 audit).* The mirror-as-cache is more
than a RAM fix: it is the architectural answer to "kurji reimplements a
query engine's job in RAM by hand" — the build-vs-buy audit's one real
finding. The spine's tables are already index-shaped and their comments
already promise the lazy read path (`db/spine.rs`, `db/tree.rs`); K5 is
redb used as the database it already is. M1 shapes the API seams
(`get`, `get_all`, iteration sites) and measures; K5 itself lands
**after P1/P2** (typed state, Part II) so kurji's call sites are
reshaped once, behind compile-checked seams — M1's measurement may move
its timing, never its landing. D3 rides the same open functions.

### Lane A — the allocator

The ratchet is glibc arena retention: 15 threads, per-thread arenas, each
caching the free peaks of multi-hundred-MB transients. Two moves, both in
code (no env coordination):

- **A1.** `common::alloc::tune()` — `mallopt(M_ARENA_MAX, 2)` at the top
  of every service main, before the runtime spawns threads
  (linux-gnu only, no-op elsewhere; `libc` is already a workspace dep).
- **A2.** `common::alloc::trim()` — `malloc_trim(0)` after the big
  cycles: seal completion (backup loops), `absorb_sweep`'s landing,
  `save_db`. Returns freed arena pages to the kernel; a few ms each, off
  the hot path.

These are hygiene, not the fix — S/L/K remove the transients that make
retention matter. A1+A2 make what remains visible and honest. If trim
disappoints on measurement, jemalloc (with background purge) is the named
fallback, one `#[global_allocator]` line per service — decided by
numbers, not taste.

## Part II — the debt underneath

Part I is the fire; this is the wiring. The 2026-09-10 audit's one-line
diagnosis:

> **Hard-won fixes stop at the border of the service where they were
> learned, and invariants are held by prose, audit-tests and memory
> instead of by construction.** The poison-recovery doctrine is written
> in `common/src/utils.rs:12-26` and applied to one service of ten. The
> typed-state pattern exists in tavla and propagated nowhere. 1,277 LOC
> of audits and lints (`config_audit.rs` 904, `route_audit.rs` 206,
> `lint_islands.js` 167) stand where structure should be.

Part II retires that debt. The build-vs-buy question ("should a real
database replace the custom structures?") was asked and answered **no**
— see "Deferred, by name"; the honest version of that instinct is K5,
which this part commits. What the audit found *sound* is also written
down there, so nobody "fixes" it: the pool's trust model, the `Schema`
boundary, the refusal ladders, chunk's one-lock COW model, lanli's
rebuild-wholesale doctrine, the CLI door.

### The rules we install

1. **Bare `cargo` works.** No compile reads the shell's env or needs a
   prior web build; `build.rs` owns the baking. rust-analyzer is green
   on a fresh clone.
2. **Stable, pinned toolchain.** The compiler is a fact of the repo,
   not of the machine.
3. **Every guard recovers.** All locks go through `rlock`/`wlock`/
   `mlock` (or wrappers that delegate); clippy refuses the raw calls.
4. **Handler dependencies are compile-checked.** Typed `State` per
   service; `Extension` is for per-request values only.
5. **Errors carry kinds.** Sentences — the house voice — live in
   `Display` at the doors; boundaries match on kinds, not strings.
6. **One implementation per mutation.** The live write and the replay
   call the same function; every index has one maintainer.
7. **Canonical bytes have one producer and one owner** — a single
   pinned test fails when any byte-determinism site drifts.
8. **Identity never derives from a filename.**
9. **Config resolves through two mechanisms** — `Conf` (plumbing) and
   knobs (choices) — not six.
10. **Every gate is a command, and the list is short enough to run.**
    (Not "on every push" — see T3: this repo has no CI, and a vendored
    workflow for a forge it does not use is dead config.)

### The Part II budget (countable, grep-checkable)

**"now" measured 2026-09-10, after waves 0–3.** Where a row landed
somewhere other than its target, the entry says so — a budget that
quietly moves its own goalposts is worth nothing.

| | today | after | now |
|---|---|---|---|
| nightly feature gates | 3 (`common/src/lib.rs:1`, `samn/src/lib.rs:3-4`) | 0, stable pinned | **0**; pinned, but on **nightly** — `rustfmt.toml`'s 11 nightly-only options don't error on stable, they warn and reformat (138 diffs in `common` alone). One decision, not one bug: the last code blocker is fixed and the target is 1.97.1, not `stable` |
| compile-time `env!` config sites | ~19 | 0 outside `build.rs`-owned | **0** — proven with `env -i`, no `web/dist` |
| raw guard unwraps | ~700 (auth 123) — the ~320 first counted was a plain grep, which misses `.read()\n\t.unwrap()` | 0, clippy-enforced | **0**, gated by `agent guards` (`scripts/gates/guard_scan.py`) — clippy measured at 54 allows and refused (see G2) |
| `: Extension<` extractor params | 297 | ~125 (per-request only) | **123, and every one is `UserClaims`/`ForUser`** — per-request, which is the pin |
| `Result<_, String>` at boundaries | ~96 sigs, `Intake` included | 0 | **319** signatures, not 96 — but 152 were never boundaries (82 are one `Schema` signature repeated, 54 are `client`'s rendered sentences, 16 are `app/`). The measure that moved: **places branching on a sentence, now 3**, each argued (see E1) |
| mutation implementations per kurji op | 2 | 1 | see D3 |
| producers of `DBData` bytes | 2 (one order-nondeterministic) | 1 | **1** |
| audit/lint LOC standing in for structure | 1,277 | config → schema check; island lint advisory; route_audit stays (deferred) | island lint **advisory**; config gained a **two-way schema check** over `config/names.toml` (75 names declared) — but `config_audit` did **not** shrink: most of it is structural audits, not dead-config policing, and the `WEB_DIST`/`DB_INIT` tests pin *why* in prose a schema can't carry |
| CI | none | **withdrawn** — `master` tracks `rad`, not GitHub, so a vendored workflow would be dead config with a YAML extension (see T3). The gates are the `agent *` lane, `agent guards` included; making them run on every push is a pre-push hook, a local decision |

**The table is the 2026-09-10 snapshot, kept as such.** Re-measured
2026-09-21, the `Result<_, String>` row's shape greps **400**
(`rg -e '-> *Result<[^>]*String>' --glob '*.rs'`; 278 at `6266b009`, the
day E1 landed), or **340** counting only the error position
(`rg -e '-> *Result<[^,<>]+, *(String|Box<String>)>'`). The count grew
with the tree — which is the row's own point: its "now" cell tracks
places that branch on a sentence, not the total.

### Lane T — toolchain & build self-sufficiency

**T1. Pin, then land on stable.** `rust-toolchain.toml` today — five
minutes; a repo that ships a self-updating binary with rollback builds
on a moving nightly. Then the three feature gates retire:
`stmt_expr_attributes` (`common/src/lib.rs:1`) is cosmetic `#[cfg]`
placement — two-branch it; `linked_list_remove`/`linked_list_retain`
(`samn/src/lib.rs:3-4`, used at `db/mod.rs:141,182,188`) become
`VecDeque` + index. Stable cargo also ends the target-dir hemorrhage
AGENTS.md documents (40 GB in two days, no GC on this nightly).
*Test:* the workspace builds on the pinned stable.

**T2. The env moves into `build.rs`.** A ~25-line `common/build.rs`
reads `config/regex.toml` (`toml` is already a workspace dep;
`slepau/talebox/build.rs` — which already reads `routes.toml` — is the
in-repo precedent) and emits `cargo:rustc-env=REGEX_*` +
`cargo:rerun-if-changed`, covering the 9 regexes in
`common/src/utils.rs:94-108` and `REGEX_PROQUINT`
(`chunk/src/format.rs`, `chunk/src/claims.rs`, `tavla/src/claims.rs`,
`notci/src/note.rs`). chunk's `include_str!(env!("CHUNK_PAGE_PATH"))`
(`ends.rs:89`) moves to a build.rs-resolved `OUT_DIR` copy with a
checked-in placeholder, so a type-check no longer needs a Parcel build.
JS keeps its Parcel baking — the Rust↔JS share is the *toml file*, not
the shell env.
*Kills:* "bare cargo fails" (AGENTS.md), red rust-analyzer outside a
nushell-blessed shell, silently-stale regexes (nothing tracked the
toml→shell step), most of `scripts/agent.nu`'s reason to exist, the
hand-parsed toml in `web/common/utils/formatting.test.js`.
*Test:* `cargo check` on a fresh clone, empty env, no `web/dist`.

**T3. ~~CI.~~ Withdrawn — this repo has no CI to write for.**

The item assumed a GitHub workflow: ~40 lines running `cargo fmt
--check`, `cargo check --workspace`, `cargo test --workspace`,
`node web/lint_islands.js` and one release-profile build. One was
written, and it was wrong twice over. **`master` tracks `rad`**
(Radicle) — the GitHub remote is 918 commits and eight months behind, so
nothing would ever have run it; and a vendored `.github/workflows/` is a
config for somebody else's machine sitting in a repo that does not use
it, which is the same class of lie as dead config (`WEB_DIST`, C1).

**The gates stay; the nushell lanes are where they live.** `agent fmt`,
`agent check`, `agent test`, `agent nginx` and the new `agent guards`
(G2's scanner) are the list, and they are the list AGENTS.md already
tells a human to run. What rule 10 ("every gate runs on every push")
actually wants here is a **pre-push hook**, which is a local decision
about a local workflow — not something this doc should have assumed.

*What did land from this lane:* T1's pin and T2's build scripts, which
are what made the gates runnable from a bare shell in the first place.
The `agent guards` command is the only new one.

### Lane G — the lock doctrine, finished

**G1. Migrate the remaining raw guard unwraps** — ~700, not the ~320
first counted: a plain grep misses the many sites where the `.unwrap()`
sits on its own line. auth first: 123 of them, ≈65 on prod paths (`db/mod.rs`,
`ends/admin.rs`, `ends/fed.rs`) — the front door retains the
brick-the-box failure mode kurji already diagnosed as severity-H and
paid to fix (`docs/kurji.md` §Hardening, R1); one panic under auth's
write guard poisons every later login until restart. Then
samn/progra/zarci/vreji and `common`'s own. The three coexisting
disciplines collapse to one: chunk's `db::read/write` and lanli's
`read_db/write_db` keep their extras and delegate to `LockRecover`.
Mechanical — kurji proved the migration at 662 sites.

**G2. The doctrine gets a gate — ~~clippy~~, `scripts/gates/guard_scan.py`
(built 2026-09-10; clippy measured and refused).**

The item said: `clippy.toml` `disallowed-methods` for `RwLock::read`,
`RwLock::write`, `Mutex::lock`, with *the recover shims carrying the one
`#[allow]`*. Measured with that exact config over
`--workspace --all-targets`, it needs **54 allows across 20 files** —
pool 21, common 19, talebox 6, chunk 5, lanli 2, and one each in
client/tavla/dacru. Four are the shims. **The other fifty are decisions:**
`pool/src/head.rs` declines a write on poison in ten places rather than
half-apply a pen; `init/backup.rs` refuses to seal a snapshot it can't
trust and logs why; `utils.rs`'s two tests *assert* the cascade.

`disallowed-methods` bans the **method**, not the mistake, so it cannot
tell `.read().unwrap()` — the bug — from `if let Ok(g) = x.read()`, which
is one of the fixes. A lint that must be `#[allow]`ed fifty times teaches
the opposite of what it is for, and this doc's own rule says not to land
it in that state.

Two independent problems finish the argument. `pool` and `client` sit
**below** `common` and cannot import `LockRecover`/`MutexRecover` at all
(`pool` may not even see `client` — `the_pool_never_reaches_the_app` pins
that), so a workspace-wide ban has *no legal spelling to offer them*. And
it has a hole: `pool/src/head.rs:890` takes `try_lock()`, which the ban
does not match.

What shipped instead refuses exactly one shape and nothing else:
`.read()`/`.write()`/`.lock()` followed by `.unwrap()`/`.expect()`, across
a line break, outside `//` prose. 40 lines, no config, no allows, 40 ms,
and it runs as `agent guards`. Two escape hatches, both demanding a
reason: `// raw guard: …` above a site, and `//! raw guards: …` for a
whole file — the second existing for exactly one caller, dacru, whose 66
sites are all under `#[cfg(test)]` across ten files while its production
locks go through its own `lock_ok`.

The tree is at zero. Lands after G1.

### Lane P — state plumbing

**P1. `router(deps) -> Router` in the six inline services.** kurji,
auth, lanli, samn, zarci, vreji get chunk's split (`chunk/serve.rs:60`:
"a second router written for the tests would agree with this one right
up until it didn't") so the real layer stacks are oneshot-testable
in-crate — today their Extension wiring is exercised only by the
it-suite spawning real binaries, the most expensive place to catch the
cheapest class of bug.

**P2. Typed `AppState` per service.** tavla is the template
(`tavla/src/serve.rs:53`, `.with_state` :171). The layered singletons —
db, cache, resource_tx, shutdown_rx, fence, staging, task_tx, hits,
saver, anchor, ceremony, radio_tx — become struct fields;
`UserClaims`/`ForUser` stay request extensions (that is what Extensions
are for). 297 `: Extension<` params today, each a runtime 500 when a
layer is missing; after P2 a missing dependency is a compile error, and
the next cross-cutting handle (one per quarter so far: fence, then
staging, then hits…) is a struct field, not a new layer plus N
extractor edits.
*Order:* P1/P2 land **before K5** reshapes kurji's `get`/`get_all`
seams — reshaping every call site twice is the expensive order.

**P3. ~~auth drops its per-user locks.~~ Withdrawn — the premise was
inverted (2026-09-10, found while building it).**

What this item said: a family roster is dozens of rows, so
`BTreeMap<String, LockedAtomic<User>>` (`db/mod.rs:36`) buys no
contention relief and costs a second lock layer, poison-per-user, and
durable spine commits made while both locks are held — every reader on
the box queueing behind an fsync. Take chunk's one-lock model:
`BTreeMap<String, Arc<User>>` + `Arc::make_mut`.

Why that is wrong. `record_session`, `revoke`, `revoke_self` and
`enroll_device` (`db/mod.rs:205,224,264,283`) all take **`&self`**, and
the comment there says why: *the user lives behind its own lock, so this
doesn't need the DB's write lock and logins stay concurrent.* Every call
site agrees — `ends/mod.rs:209,219,326,461,504` and `ends/admin.rs:124`
are all `db.rlock()`. So the per-user lock is not ceremony: **it is what
lets every login and device enrolment write, and durably commit, under
the DB's shared guard.** `Arc::make_mut` needs `&mut self` for all four,
which turns the box's hottest write path into an *exclusive* guard held
across the fsync. That is the stall this item claims to remove; this item
would create it.

The premise is inverted twice over: readers do **not** queue behind that
fsync today, and where they genuinely do (`mod_user`, `del_user`,
`reset`, invite redeem — all `db.wlock()`) it is the **outer** lock, which
P3 leaves untouched. The third stated cost, poison-per-user, is gone
anyway as of G1.

The obvious alternative — take the durable commit out from under the
outer write guard, a commit-sequencing change rather than a
data-structure one — **was then measured, and is also a no.**

The design is smaller than it first looks: `commit` passes
`durable: false` (redb `Durability::None`, the batch lane kurji already
uses) and each door barriers after its guards drop and before it acks.
The per-record ordering question dissolves, because the commit still
happens inside the same lock as the memory mutation; only the *sync*
moves out.

The numbers say it buys nothing here (throwaway probe, real auth spine,
40 commits each, this box's SSD): durable commit **571 µs/op**,
non-durable **169 µs**, one barrier **629 µs**, and a login's real shape
— row + one op, durable — **775 µs/op**. auth writes **one record per
human action**, so every request pays its own barrier: 169 + 629 =
**798 µs batched against 775 µs today.** The box does the same work. What
it buys is ~0.5 ms less *lock hold* per login, against a durable-ack
convention at 22 sites whose failure mode — a write acked but rolled back
on crash — is invisible to every test that doesn't kill the process, plus
8 restructures on the login path itself. kurji's batch lane pays off
because an ingest shares one barrier across hundreds of rows; auth has no
such burst, at boot either. A slower disk scales both sides equally.

Ruled out along the way: `enroll_device`'s two projection republishes
(every login is a heartbeat) are **not** a durable cost —
`device::publish`/`push::publish` are `fs::write` + rename with no fsync,
so they are page-cache writes.

So the standing position is: the only fsync per auth write is the
spine's, it is ~0.6 ms, and it blocks readers only on the `db.wlock()`
doors — admin edits and invite redeem, a few times a day. If someone
still wants it gone it is its own wave, and it wants a *structural*
barrier (a commit that cannot be acked un-synced), not a convention.

### Lane D — the data residue

**D1. First boot imports the ladder's data directly.**
`ladder → spine.import(&data) → load()` instead of today's
`ladder → DB::from → DBData::from(&DB) → import`
(`kurji/db/spine.rs:539-609`, the boot + adopt seam). Deletes one whole
conversion, halves first-boot peak (pairs with K3), and takes the
nondeterministic `From<&DB>` off the last boot path. `heal`/
`stamp_policy` already re-run on every load, so importing pre-heal rows
is safe; the count-verified import stays.

**D2. `DBData` demotes from hub to door.** Today it plays five roles —
savefile schema, checkpoint schema, import unit, replay substrate, CLI
export shape — owned and cloned for all of them. After K1/K3/D1 the
production byte-producer is `export_writer` alone: delete
`From<&DB> for DBData` and `Serialize for DB` (kurji first; chunk and
auth follow), leaving `DBData` deserialize-only — the ladder,
`fold_pool_head`, canon and import read it; exactly one implementation
writes its bytes. `MediaWire` already proved the deserialize-only shape
for one record; this is the same move one level up.

**D3. One implementation per mutation (kurji).** `oplog::apply`
(`db/oplog.rs:158-286`) becomes the only in-memory mutation; the live
write path becomes *apply(op) + rows + journal*. The seven derived
indexes' choreography — today written twice, independently, in
`def.rs`'s write path and the replay, with the boot rebuild as a third
statement, and `reconcile_*`/`heal()` as the drift scar tissue — exists
once. auth's shape (post-state ops, a ~40-line replay) is the model.
The split that needs care: *mutate* vs *persist/ack* —
rollback-on-refused-commit (`def.rs:976-990`) stays on the write path.
Done inside K5's seam work, while those functions are open.
*Test:* the replay-equivalence class shrinks from "every mutation ×
every index" to "apply maintains indexes".

**D4. The pool dataset gets a first-class name.**
`{SERVICE}_POOL_DATASET` on `Conf`, default = today's filename
derivation (`common/src/utils.rs:189`); a `talebox pool rename-dataset`
verb that moves heads. Today identity for the most durable data a box
holds hangs off a dead file's name — `KURJI_DB_PATH` must point at
`node/media.db.json`, a file renamed `.imported` at first boot, forever,
or the box orphans every sealed head (persistence.md's naming note; the
media→kurji rename already paid this once). The `config_audit` pin
flips from "don't fix" to "fixed".

**D5. Small deletions.** The `magic_bean` module — pinned dead
(`init/mod.rs:74-76`, mounted by no service) — deleted. `cache.json`
for the four spine services — a file, an atomic write and a
`LockedAtomic<Cache>` threaded through every `serve.rs` to persist one
u64 (`last_backup`) — becomes a spine config row; `Cache` stays for the
savefile services. The pretty/compact hand-copies fold into L3's
writer helper.

**D6. Canonical bytes get one owner.** "Same state, same bytes" is
today a distributed invariant across ≥7 unrelated sites —
`sorted_versions`, `TreeData`'s sort, redb range order, envelope field
order, `CHUNKER_VERSION`, the nonce derivation, and serde_json's own
float/escape formatting (`Probe` carries `f32`s inside every persisted
`Media`) — where a serde_json or zstd upgrade breaks nothing visible
and silently degrades pool dedup toward 0%. One shared test helper
seals a fixture and asserts the addresses; one place (the
`spine/seal.rs` module doc) names the toolchain dimension and pins the
crate versions that participate in it.

### Lane E — errors carry kinds

**E1. `thiserror` lands in `common`.** A small kinded enum — `Refused`,
`NotFound`, `Conflict`, `Invalid`, `Internal{source}` — replaces
string-typed boundaries. `DbError`'s `IntoResponse`
(`common/src/utils.rs:295-310`) stops answering 403 to everything and
500 to every `Custom`; `Intake::take`'s `Result<Took, String>`
(`common/src/node.rs:370`) and the client↔node boundary migrate first;
the ~96 `Result<_, String>` signatures follow boundary-by-boundary,
deleting `map_err(|e| format!(…))` prose as they go. **The house voice
is untouched**: the sentences AGENTS.md specifies live in `Display`,
rendered at the doors; what changes is that code in between can match
on a kind instead of grepping a sentence.

### Lane N — the plane becomes a handle

**N1. `Slepau::bind` takes an `Arc<Plane>`** (default: a solo plane);
`talebox::serve` builds the carried one and passes it down;
`Plane::install`/`Plane::current` become shims, then die.

**Re-scoped 2026-09-10, before building it. Two corrections:**

*The stated motivation is wrong.* This said unit tests "cannot install
one at all" and so the shipped topology is exercised only by the
expensive lanes. Not so: `common/src/node/tests.rs:106` and `:261` each
build a `Plane` **by hand**, join **two carried services'** fanouts to
it and assert the routing — in one process, no install, no spawning. The
test N1 promised to make possible is already in the tree, and
`cargo test -p talebox --lib` exercises a carried plane in the 45-second
tier, not a fed lane.

*What the global actually costs is different, and it is a real bug.* A
binary can install **one**, so three `talebox` test modules carry prose
about a `OnceLock` singleton harness — `fed/tests.rs:14-22` and
`:252-299` (a 45-line comment on why `plane()` must be the binary's only
installer), `union/tests.rs:139-143`, and `canon/tests.rs:88-95`, which
records an *observed* cross-file flake: "a second installer racing the
first would leave `fed::tests`' handle joined to nothing — which shows up
as one of its ping tests failing, in another file, on some runs." That is
the harm, in the tree, today. The fix is still worth it; the reason is
that, not the testability claim.

*And the size was under-counted by 4×.* Not "~10 `build()` call sites
plus `node.rs`'s free functions" — **46 production sites in 17 files
across 9 crates**: `Plane::current()` 32, the free functions
(`node::fence`/`doc`/`close_sessions`/`wire`) 11, `Slepau::bind` 10,
`.with_resource` 3, `Plane::install` 6. Four of them are not threading
problems but design decisions, each with a doc comment saying so:
`socket.rs:219`'s `PenWatch::of` (built per websocket connection),
`init/backup.rs:580`'s `applied` (inside the backup task),
`gossip.rs:607,693`, and `auth/db/mod.rs:388` — whose `node.rs:795`
counterpart says outright *"for a caller that has no plane to ask —
which is auth, whose DB cannot name the node type it is carried by."*

**Do it bottom-up, from the readers, not from `bind`.** Starting at
`bind` breaks ten services' `serve.rs` on the first commit and still
leaves 21 readers on the global, so the burn-down never starts. Reversed,
every commit is green and the count only falls:

1. `common::socket::PenWatch` takes a plane through `SocketOpts`.
2. `init::backup::applied` takes one through `backup_service`.
3. `common::gossip::{take, answer, exchange}` take `&Plane`.
4. `auth::DB` gets a close-sessions callback instead of the free
   function — the one that needs a design decision, not a parameter
   (a plane field on `DB` is a field the savefile must not serialize and
   that every `DB::default()` has to supply).
5. *Then* `bind` takes the `Arc<Plane>`, the ten call sites change
   mechanically, and `install`/`current` die with nothing left reading
   them.

Step 5 is this item as originally written. Steps 1–4 are the work.

### Lane C — config converges

**C1. The ambient names collapse.** 58 process-env `lazy_static` names
across 31 blocks (`SPINE_CACHE_MB`, `PUSH_PATH`, `KNOBS_PATH`, …) are
the same one-binary collision hazard `Conf` was built to kill
(`conf.rs:20-26` explains why an ambient name can't work; 58 remain).
Per-service names move to `Conf::var`; keeper-facing ones become knobs;
the true box-level residue (`K_FAMILY`…) gets one declared table so
declaredness is uniform. `config_audit.rs` (904 LOC of policing dead
config by hand) shrinks to a schema check. Six config mechanisms
become three — `Conf` (plumbing), knobs (choices), `routes.toml`
(topology) — and, after T2, zero compile-time ones.

**C2. tavla's debug≠release data dir** (`tavla/src/config.rs:55-58`:
repo `.tmp/` vs `./data`-relative-to-cwd) gets an absolute, knob-backed
release default — the one remaining `cfg(debug_assertions)` that moves
*where data lands*. (The wire and the seal are already clean: sealed
bytes are compact in every build, `backup.rs:690`.)

### Lane W — the stringly seams

**W1. Socket dispatch becomes a table.** The `split('/')` +
`pop_front()` hand-routers (`chunk/src/socket.rs:82,118` and five
siblings; ~7k LOC of `socket.rs` fleet-wide) become a declarative
resource table in `common::socket` — and the same table **emits the TS
constants**, closing the Rust↔TS seam that is today ~77 untyped string
literals in the app stores. The generation lane already exists (Rust
tests writing JS fixtures — `common/src/utils.rs:612`). vreji's ~43
stringly event names ride the same table. chunk first; adding a
resource becomes one row. The loop, replies, pings and broadcast
filtering are already shared (`common/src/socket.rs`) — this lane touches
only dispatch, and the per-service bodies that are genuinely domain
logic (chunk's `write_journaled`, kurji's `ViewPages`) stay put.

**W2. Cross-island navigation stops needing a lint.** The shell
subscribes to one history seam (pushState interception + `popstate`)
and swaps islands there, so `navigate()` anywhere *is* `show()` — the
invariant that a 167-line regex lint, a `Link.svelte` runtime guard and
an AGENTS.md training section currently hold by hand
(`web/apps/talebox/shell.js:44-94`). The `<a href>` delegation stays
(middle-click, new-tab, standalone doors). `lint_islands.js` demotes to
advisory.

## What must not change

- **Savefile formats.** lanli `FORMAT = 7`; hex map keys; field order.
- **Envelope bytes.** `{spine_seal, checkpoint_seq, data, ops}` byte-for-
  byte — streamed output asserted against buffered.
- **Pool addresses.** Same cuts (`CHUNKER_VERSION` pinned), same nonce,
  same zstd level → same addresses; old and new deployments dedup against
  each other.
- **Head self-containment.** Every head folds alone: `data` + `ops`, no
  multi-head reassembly. (This is why "cap the ops in one envelope" was
  rejected: a capped head is valid but under-acks durability; the fix is
  cheap seals, not shorter promises.)
- **The applied-before-bytes order** in both seal lanes
  (`backup.rs:343-349`) — the durable-ack promise.
- **`absorb_sweep` atomicity** for readers, and the "drop the savefile
  and re-sweep" regenerability doctrine.
- **GC's young-blob gate**: dedup hits keep refreshing mtimes
  (`freshen`), skipped seals touch nothing (safe by reachability).

And Part II's own pins:

- **The house voice.** E1 moves sentences into `Display`; not one
  user-facing wording changes. The tales still win.
- **Extensions for per-request values.** P2 is not "no Extensions" —
  `UserClaims`/`ForUser` are per-request and stay extensions; only the
  boot-time singletons move to typed state.
- **The recovery ladder's promises.** Part II deletes *producers* —
  never readers. Legacy backups and plain heads stay readable; the
  refusal rungs keep their tests.
- **The audits' roles.** `config_audit` (dead config is refused) and
  `route_audit` (two doors agree) survive as checks; C1/W2 shrink what
  they must hold by hand, they don't lower the bar.
- **What the audit found sound stays sound**: the pool's trust model
  and bought primitives, the `Schema` boundary, chunk's one-lock COW
  model (the in-house template), lanli's rebuild-wholesale doctrine,
  auth's post-state op shape, the CLI door, the comment density.

## Order of work

Wave 0 — surgical, same-day, no design needed:
1. S1 (skip no-op seals) + A1/A2. Expect: kurji idle CPU → ~0, both
   RSS curves flatten between cycles.
2. K2 (sort + `DBDataRef`) — closes the latent dedup trap while wave 1
   is designed.
3. T1's pin (`rust-toolchain.toml`, five minutes) and D5's deletions
   (`magic_bean.rs`). Chore in the same sitting: remove the merged
   11 GB worktree at `.claude/worktrees/lanli-smuni-hardening` per
   AGENTS.md's own rule.

Wave 1 — the structural lane (disjoint write scopes, one parallel wave):
- Agent S: S2, S3, S4, S5 (`common/src/spine/`, `common/src/init/`,
  `pool/src/`). New `Schema::export_writer` ships with the delegating
  default so nothing else recompiles differently.
- Agent L: L1, L2, L3 (`slepau/lanli/src/`).
- Agent K: K1, K3, K4 (`slepau/kurji/src/`) — K1 adopts `export_writer`
  after Agent S lands it; if run truly in parallel, K1 codes against the
  defaulted trait and flips the override in a follow-up commit.
- Agent T: T1's stable landing (the three features out) + T2
  (`common/build.rs`, chunk's page template) — build files, disjoint
  from Agent S's `src/`.
- Agent G: G1 (auth first, then samn/progra/zarci/vreji/common) —
  disjoint from every lane above.

Wave 1.5 — the enforcement seam (after wave 1 merges, before K5):
- P1 + P2 (routers extracted, typed state) — **must precede K5's
  reshape** of kurji's call sites.
- G2 (the guard gate) once G1 leaves zero raw sites.
- T3 — withdrawn, see the lane: this repo has no CI to write for.

Wave 2 — the committed rebuild, measured:
- K5 (bounded mirror — committed; M1's measurement informs timing)
  with D3 riding the same open functions; D1/D2 riding K1/K3's landed
  streams; P3 (auth's one lock) alongside — it touches nothing of
  kurji's.
- L4 (facts diet) and jemalloc — each only if the budget table says so
  at a synthetic 1M corpus (generator: the honesty benchmark's fixture
  scaled up).

Wave 3 — the remaining debt, independent, any order:
- E1 (`Intake` and `DbError` first, then boundary-by-boundary).
- N1 (plane handle), C1/C2 (config collapse), D4 (dataset name),
  D6 (canonical-bytes owner), W1 (socket table + TS), W2 (shell seam).

Validation, cost-ordered per the repo rule: `agent check <pkg>` →
`agent test common` / `pool` / `lanli` / `kurji` → `agent test talebox`
(the it-suite spawns real processes) → `test matrix`. **No fed lanes** —
nothing here touches federation or the wire (N1 refactors the plane's
*handle*, not its behavior; its gate is the matrix floor plus the
it-suite). RSS protocol per wave:
`sh .tmp/rss_watch.sh 10 36` before/after under a repeatable load (one
re-sweep, one ingest batch, three seal cycles), once plain and once with
`MALLOC_ARENA_MAX=2` as the retention control; numbers land in this doc.
The cheap gates are the `agent *` lane, run per wave.

## Deferred, by name

- **Sharded checkpoints** (per-id-range spool shards; fold only shards
  whose records changed; a manifest head lists shard addresses). The
  answer to S-f's *cost per fold* at 10M records — designed, not needed
  at ≤1M once S1–S4 land (one full fold per ~250k ops or per day is a
  budgeted, streamed pass). Revisit when a fold's wall-clock exceeds a
  minute on target hardware.
- **lanli offset maps as sorted `Vec<(B3, u64)>`** per model (binary
  search, ~40 MB @1M vs ~130 MB as BTree) — only if lanli misses budget
  after L1/L2.
- **jemalloc** — behind A1/A2's measurement.
- **`Facts` deep-slim beyond L4**; the look-fields-out-of-savefile move
  is independent and may ride any later format note.
- **The front-door collapse** — the built-in door (`talebox/src/web.rs`)
  as the only router in every flavor, nginx demoted to a dumb TLS shim,
  `route_audit.rs` and most per-flavor rendering retired. The fourth
  audit-standing-for-structure, deferred because it is the only one
  that trades a working prod path (`MEDIA_XACCEL`'s sendfile offload
  needs a door equivalent or an accepted loss). After W1/W2.
- **sqlite, or any second store** — asked and answered **no**
  (2026-09-10 build-vs-buy audit): net LOC ≈ 0 (index upkeep out, SQL
  strings + row mapping in), a live-data migration for four production
  spines, and it fixes nothing Part I measured — the fire is transients
  and the RAM mirror, not the engine. K5 is the honest version of the
  instinct: redb used as the database it already is. Never seal a
  database *file* either way — B-tree page churn re-addresses ~every
  CDC chunk (the S-f physics); the canonical logical export is
  load-bearing under any engine. Re-open only on a real relational
  need: ad-hoc cross-entity queries a human runs weekly, not covered by
  the CLI verbs. (If lanli still misses budget after L1–L4, its `facts`
  map alone is the one candidate for rows-on-disk — lanli is
  regenerable, so the migration risk there is nil.)
- **Svelte 5** — 74k web LOC accruing migration cost on Svelte 4; its
  own doc, after W2 stabilizes the shell.

## What landed (2026-09-10, waves 0–3)

Every lane in both parts was executed. Five lanes landed differently from
the plan and each says so where it is written: **P3** withdrawn (its
premise inverted; its named alternative then measured and also refused),
**G2** built as a 40-line gate rather than clippy (which measured at 54
allows), **N1** re-scoped bottom-up and not built, **L4** declined on
accounting, **D4**'s rename verb refused on correctness. Those five are
the plan being wrong, found by building it.

The corrections worth carrying forward, because each cost a real
investigation:

- **The counts in this doc were proxies, and three were wrong.** Raw
  guards were ~700, not ~320 (a plain grep misses `.read()` with the
  `.unwrap()` on the next line — and then a *second* blind spot, the
  `.map_err`/`if let Ok` spellings, is why "auth is at zero" was said
  twice before it was true). `Result<_, String>` was 319, not ~96.
  Ambient config names were 29 across 10 blocks, not 58 across 31.
- **A count is not the property.** auth's last two guards were
  `.map_err(|_| "auth's DB is poisoned")?` on the session-refresh door:
  one panic anywhere and *every* later refresh failed with that sentence
  until a restart, while `/login` — same records, same mint, through
  `rlock` — kept letting people in. No `.unwrap()` grep would ever have
  shown it.

Bugs the work found that nothing was looking for:

- **A fenced node was refusing two reads** (`POST /kurji/views/counts`,
  `POST /kurji/refs`), breaking `talebox_federation.md`'s promise that a
  fenced node serves reads. Found by P1's first oneshot test, which is
  the whole argument for P1.
- **Two mutexes taken in a `Drop`** (`lasna::Pending`, `tavla::TurnState`)
  — a panic while already unwinding aborts the process, not the request.
- **A refused share renamed the record anyway**, in RAM, on no row and in
  no journal, until a reboot quietly took it back (D3).
- **A deleted record's artifacts stayed on the cache budget** on one of
  three delete paths, so a box that folded a pool head evicted thumbnails
  for nothing (D3).
- **`app/` had 64 raw guards, every one production code** — the shell's
  node handle, cache, delete queue and notification spine, on a person's
  laptop where "restart the box" means force-quitting the app. It was in
  nobody's plan.
- **The workspace's test log folder was shared and wiped per process**,
  so any two test binaries run at once destroyed each other's records —
  the same shape as kurji's fixture race, five crates wide.
- **`talebox spine` decided whether the box was running by grepping
  redb's own wording.** A patch-release reword would have silently
  degraded the message with nothing failing.
- **serde_json writes `3.4028235e+38` but `1.1754944e-38`** — a positive
  exponent carries a `+`, a negative one does not. Every pool address
  depends on it; it is a named witness in `pool::canon` now.

Still open, by name: an `rss_watch` before/after on a real corpus (the
dev lane was down for this work, so every RAM claim here is structural —
the transients are gone by construction and pinned by tests — not
measured in bytes); the N1 burn-down's five steps; `fence_writes` failing
open when a router stops handing it a `Fence`; and W2's shell seam, whose
failure mode is a blank page that no unit test can see and which wants
one pass of a browser.

## Findings log (this investigation)

Beyond the incident notes, found and folded into the plan above:
- `Sealer.base` residency + per-seal `&RawValue` full re-parse (S-a/S-b)
  — the seal lane's *steady* cost was underestimated; it isn't just the
  churn, the base bytes live forever.
- The restore-path `Value` bomb (S-g) — recovery at 1M would OOM before
  the first serve; nothing in the incident hinted at it because nobody
  restored.
- Debug builds pretty-print corpus-sized savefiles (S-i) — a chunk of
  lanli-on-the-dev-box's pain is dev-lane-only amplification.
- lanli's sweep holds four corpus-sized structures at once (L-b) — the
  handoff saw the absorb double-hold; the fetch (`rows`) and the walk
  (`spots`, with per-file owned dir-chains) are two more of the same
  size sitting beside it.
- kurji boots at 2× (K-b) — fresh process measured at 1.46 GB before
  serving a request.
- kurji's `From<&DB>` nondeterminism (K-d) confirmed live on the
  adopt/CLI paths; the spine `export()` itself is safe (redb range order).
- The vector story (mmap sidecar, `get_into` buffer reuse, Arc'd offsets)
  is already right — lanli's RSS is *not* the vectors, despite the 245 MB
  sidecar on disk; `smaps_rollup` shows 4.32 GB anonymous vs 12 MB
  file-backed.
- kurji died again during this investigation (pid 919383 → 973918) with
  the same silhouette — the urgency is real.
- Watched lanli to confirmation (2026-09-10): 4.33 → 7.25 GB in 45 min,
  +65 MB/min monotonic, 151 anon arena maps, 11 MB file-backed — the
  earlier "one-time step, settles ~2 GB" reading was just a short watch.
  The cycles are genuine judgment progress (39–96 rows/~6 min), so
  no-op skipping (S1) never applies to them; only the transient shape
  (L2/L3) and arena trim (A2) stop this ratchet.

Part II's audit (2026-09-10; four passes — state plumbing, persistence,
build-vs-buy, cross-cutting), the findings that set its lanes:

- The poison doctrine holds at 1 of 10 services: ~320 raw guard sites
  remain, auth ~90 (≈65 on prod paths) — the exact severity-H class
  `docs/kurji.md` §Hardening R1 fixed, live on the box's front door (→ G1/G2).
- 297 runtime-checked `: Extension<` params; tavla's compile-checked
  `AppState` (`serve.rs:53`) never propagated; six services build their
  routers inline so the wiring is tested only by the it-suite (→ P1/P2).
- kurji maintains its seven derived indexes in two independent
  implementations (write path + replay) with the boot rebuild as a
  third statement and `reconcile_*`/`heal()` as the scar tissue; auth's
  post-state ops show the single-implementation shape (→ D3).
- `DBData` plays five roles with two byte-producers, one
  order-nondeterministic (→ D1/D2; K2 is the stopgap).
- Pool-dataset identity derives from a dead file's name
  (`pool_dataset`, `utils.rs:189`; media→kurji already paid) (→ D4).
- Byte-determinism for dedup spans ≥7 sites with no owning test (→ D6).
- ~19 compile-time `env!` config sites and no `common/build.rs` — bare
  cargo fails by design; 3 nightly feature gates, no toolchain pin
  (→ T1/T2). The "no CI" half of this finding was answered by withdrawing
  T3, not by building one: `master` tracks `rad`.
- Errors are strings at every boundary — zero thiserror/anyhow in the
  workspace, ~96 `Result<_, String>`, `Intake` included, `DbError`
  answering 403 to nearly everything (→ E1).
- The plane is a process-global unit tests cannot install — the shipped
  topology is the least-tested one (→ N1).
- Six config mechanisms, 58 ambient env names, policed by 904 LOC of
  audit (→ C1).
- The meta-pattern, and Part II's reason: 1,277 LOC of audits and lints
  standing where structure should be. The lanes above are the
  structure.
