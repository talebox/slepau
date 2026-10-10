# RAM at scale — kurji, lanli, and the seal lane

The complaint, measured on the dev box (15 GiB, no swap, 273,961 media records / 278,145 facts rows, 2026-09-10): kurji at 3.2 GB and one core pegged while "idle"; lanli at 4.33 GB and **7.25 GB (47%) 45 min later**; both killed mid-ingest — a 502 on `/kurji/ingest/have` was one. chunk sat at 25 MB on the same box. The target is **millions of records on both**, on Pi-class hardware.

The diagnosis: neither service's *live* data justifies its RSS. Both build **corpus-sized transients** — whole-DB serializations, full replacement maps, a checkpoint held in RAM and re-parsed per seal — and glibc's arenas keep the peak. The fix is a rule, not a tuning pass: **corpus-sized bytes may only exist as a stream.**

**Part I** (lanes S, L, K, A) is that fire. **Part II** (lanes T, G, P, D, E, N, C, W) is the debt underneath, found by the 2026-09-10 systemic audit — four passes: state plumbing, persistence, build-vs-buy, cross-cutting. Both are executed; done means they hold and enforce themselves (the compiler, the type system, a gate that runs), not by being remembered.

Every lane in both parts was executed (2026-09-10, waves 0–3). Five landed differently from the plan and each says so below: **P3** withdrawn, **G2** built as a gate, **N1** re-scoped, **L4** declined, **D4**'s rename verb refused.

## The rule

A slepau's resident set is `O(working set + compact indexes)`, never `O(corpus bytes)`. Concretely — and quoted in `docs/best_practices.md` §6 so no lane re-litigates it:

1. The truth lives on disk; RAM holds compact indexes and hot records.
2. No allocation scales with the corpus on any periodic path — streams with
   bounded (≤ `CHUNK_MAX`) buffers or spool files.
3. Work per cycle is proportional to what changed, not what exists.
4. Hashes are `[u8; 32]`, ids `u64`, in memory; hex and proquint are door
   formats.
5. Canonical bytes have one producer and one owner; a new export path ships
   with a byte-identity assertion (`pool::canon` is the witness for
   serde_json's float quirk).
6. Never bump `zstd`/`blake3`/`fastcdc`/`serde_json` casually — read
   `common::spine::seal`'s module doc first; the cost is a silent re-seal of
   every dataset in the family.

### The budget

| | today @274k | after this plan @274k | @1M (projected) |
|---|---|---|---|
| kurji RSS | 3.0–3.6 GB, ratcheting | ≤ 450 MB steady | ≤ 900 MB (M1), ≤ 350 MB (M2) |
| lanli RSS | 4.3→7.25 GB, +~370 MB/cycle unbounded | ≤ 700 MB steady | ≤ 1.2 GB |
| seal-lane transient | ~600 MB/cycle | ≤ 8 MB/cycle | ≤ 8 MB/cycle |
| no-op seal cost | 12 s CPU, 1938 fs touches | 0 | 0 |
| kurji boot peak | ~2× live | ≤ 1.2× live | ≤ 1.2× live |
| sweep transient (lanli) | ~4× corpus structures | old + changed rows + ~70 MB | same shape |

The numbers are commitments to measure against, not guarantees; each milestone ends with an `rss_watch` before/after and the honest number goes into this table's history. The budget is stated in RSS because glibc's arenas keep what transients peaked at. A count is a proxy, not the property (`docs/best_practices.md` §2; auth was declared at zero twice before it was true).

## Where the bytes actually are

The diagnosis as measured 2026-09-10 at 274k records, before Part II's waves; the rows below are the anchors the lane ids kill, and the code's comments still cite them.

- **Seal lane** (`common/src/spine/seal.rs`, `common/src/init/backup.rs`,
  `pool/`): `S-a` `Sealer.base` holds the serialized checkpoint in RAM
  forever; `S-b` every `envelope()` re-parses it as `&RawValue` and copies it
  into a fresh `Vec`; `S-c` `oplog_since` collects every op since the
  checkpoint (277,091 observed when seals fell behind); `S-d` encrypt-then-ask
  — `seal_for` runs before `has()` is consulted (12 s CPU to write 0 bytes,
  seal 80); `S-e` a checkpoint materializes the whole `Data` and copies it
  again; `S-f` a checkpoint scatters ops across the id space so ~every CDC
  chunk changes; `S-g` restore parses the whole head into `serde_json::Value`
  first (OOM at 1M); `S-h` the savefile lane's `seal()` serialized the whole
  live DB to a `Vec` per debounced save (150 MB per seal on lanli) and `S-i`
  `save_db` built the whole DB as one JSON `String`, pretty-printed in debug
  builds — **both are deleted with the lane (2026-10-04); the numbers stay
  as what it cost**.
- **lanli** (`slepau/lanli/`, and the loop in `slepau/kurji/src/derive/`
  since stage 3): `L-a` `B3 = String` — 64-char hex, ~104 B/copy
  against 32 raw, in every index and candidate `Vec` (160–270 MB duplicated
  hex @274k); `L-b` the sweep holds four corpus-sized structures at once
  (`rows`, the dir-chain `spots`, the replacement `facts` map, the old
  `facts`) then rebuilds every derived index (~1–1.3 GB peak per sweep); `L-c`
  `Facts` is fat (~15 `String`s plus sets and vecs per row, with cache-derived
  look fields); `L-d` savefile + pool seal + 2-hourly `legacy_backup` were
  three separate whole-DB serializations — the savefile's went with the lane
  (2026-10-04); `L-e` 15 threads × glibc arenas keep
  the peaks (4.33 → 7.25 GB in 45 min, +65 MB/min, ~370 MB retained per cycle,
  no plateau).
- **kurji** (`slepau/kurji/`): `K-a` a full RAM mirror plus six derived
  indexes over a redb that is the declared truth — the resident floor; `K-b`
  boot materializes the corpus twice (`spine.export()` → `DBData` → `From`);
  `K-c` checkpoint export builds `DBData` then one ~180 MB buffer; `K-d`
  `From<&DB> for DBData` deep-clones every record and iterates a `HashMap`
  (nondeterministic order — the `sorted_versions` trap one field over); `K-e`
  `Media` carries `Option<Probe>`/`Option<Exif>` inline plus a per-record
  `Arc<RwLock>` (~7.9 KB/record RSS observed); `K-f` the seal cycle churns
  ~600 MB every 30–70 s under load and arenas keep it.

- **What was already right** (do not "fix" it): the vector story — the 245 MB f16 sidecar is mmap'd and one buffer is reused per scan; lanli's RSS is not the vectors (4.32 GB anonymous vs 12 MB file-backed).

The streaming machinery already exists and is proven: `Pool::snapshot_reader` / `cut_stream` / `restore_head_reader`, witnesses `a_streamed_snapshot_is_the_buffered_one` and `a_folder_seals_and_restores_as_a_stream` — the lanes below point the services at the door the pool already built.

## The design

Nothing here changes a wire format, a savefile format (`FORMAT` stays 7), an envelope byte, or a pool address.

### Lane S — the seal lane (`common/src/spine/seal.rs`, `common/src/init/backup.rs`, `pool/`)

- **S1. A seal with nothing to say costs nothing.** `Sealer` remembers
  `(checkpoint_seq, oplog_end)` of its last successful seal and returns early
  when neither moved and no checkpoint is due; the savefile loop skips on an
  unchanged save generation (the 2-hourly tick still seals unconditionally —
  the heartbeat that keeps one fresh head per day). A skipped seal touches no
  blob clocks — safe, because GC marks reachability from heads. *Witness:* two
  seals with no writes between — the second returns `SealStats` of zero and
  mints no head. Kills the seal-80 class.
- **S2. The checkpoint leaves RAM; the envelope becomes a `Read`.** The base
  becomes a spool file written once per checkpoint through
  `Schema::export_writer`; `envelope_reader()` chains the header, the spool
  and the ops streamed in bounded pages off a redb range iterator, into the
  existing `pool.snapshot_reader`. The applied-before-bytes order is
  untouched. Kills S-a/S-b/S-c; S-h went with the savefile lane
  (2026-10-04).
  - *Compat pin:* byte-for-byte identity with the buffered path, asserted the
    way `a_streamed_snapshot_is_the_buffered_one` already does.
- **S3. Ask before encrypting.** `snapshot_chunks` consults an in-process
  plain-hash → `Address` map before `seal_for`: a hit skips zstd+AEAD, does
  `store.freshen(address)` and writes nothing; a miss seals and records.
  In-process, bounded (~10⁶ entries, cleared wholesale), keyed by
  `family_key_id`. *Witness:* seal twice with an appended tail — the second
  seal's crypto ran only for the new chunks, addresses equal the uncached
  path. Kills S-d.
- **S4. The checkpoint policy scales with the corpus.** `checkpoint_due` is
  `ops > max(CHECKPOINT_OPS, rows/4)` (rows = the schema's core table count,
  read at checkpoint time), the day-with-one-op rule kept, and it is evaluated
  on the loop's wake — a due fold schedules a seal instead of waiting for the
  2-hour tick. Bounds the ops runaway and S-f's frequency; S-f's cost per fold
  is accepted at ≤1M (the 10M answer is deferred).
- **S5. Restore without the `Value` bomb.** `fold_pool_head` probes with a
  one-field struct (`Probe { spine_seal: Option<&RawValue> }`, serde ignoring
  the rest) then deserializes `EnvelopeIn` directly: two scans, near-zero
  intermediate heap, same refusals (`FromTheFuture` before any fold, torn
  bytes as `Parse`, a head with no `spine_seal` as `Parse`). Kills S-g.
- **S-h. Deleted with the lane (2026-10-04).** The savefile's own whole-DB
  serialization per debounced save — 150 MB per seal on lanli — has no code
  left to fix; the measurement stands as what it cost.

### Lane L — lanli (`slepau/lanli/`, the loop in `slepau/kurji/src/derive/`)

- **L1. `B3` becomes a 32-byte value.** `struct B3([u8; 32])` — `Copy + Ord +
  Hash`, hex at the doors, serde as hex strings. Kills L-a. *Witness:* the hex
  parse/format property, and a map of hashes being a map of hex strings.
- **L2. The sweep diffs at the door.** `walk_tree` compact first (interned
  dir-chains, per-file `(dir_idx, name, entry, mtime)`); facts pages then
  stream — per row, derive one `Facts`, fill its look from the judgment cache
  so the comparison is honest, compare under a short read guard, stash only
  changed rows and every seen key; one write guard lands
  upserts/drops/`retain_live`/one `rebuild_index`/one `regroup` — the same
  `absorb_sweep` semantics and `lock_ms` honesty. Replaces L-b.
  - *Witness:* a no-change sweep reports `changed == 0` and does not rebuild
    the facts map.
- **L3. Save and seal stream — superseded (2026-10-04: the savefile lane is
  deleted).** It made `save_db` write compact JSON with
  `to_writer(BufWriter(tmp))` into `write_atomic`'s temp file in every build —
  the debug/release pretty split retired, `talebox doc` and `jq` are the
  pretty-printers — and the pool seal and `legacy_backup` ride S2's spool.
  Kills L-d; what is left of it is the one writer helper
  (`common::init::write_atomic_with`, D5).
- **L4. `Facts` goes on a diet — declined on accounting (2026-09-10).** The
  look fields stay persisted. The deep slim beyond this is deferred by name.
- **L5. Answer-time clones follow.** The candidate helpers return `Vec<B3>` —
  32-byte copies after L1 — and the per-call `told` set rebuild is noise.
- **L-b.** The sweep's four corpus-sized structures at once are what L2
  retires; the code's comments and tests still cite the anchor.

### Lane K — kurji (`slepau/kurji/`)

- **K1. The checkpoint export streams.** `KurjiSchema` overrides
  `export_writer` (S2): it walks the tables writing JSON straight to the spool
  — no `Vec<Media>`, no `DBData`, no 180 MB buffer; field order fixed to
  `DBData`'s serde order, redb's key order supplying determinism. Kills
  K-c/S-e.
  - *Compat pin:* byte-identity with `to_vec(&Schema::export(txn))` on a
    populated fixture.
- **K2. `From<&DB> for DBData` stops lying about order.** `media` sorts by id
  (not `HashMap` iteration order — the K-d trap); the deep clone stays
  confined to the cold paths that need ownership (`adopt`, tests), and
  `Serialize for DB` goes through a borrowing `DBDataRef` mirror of lanli's.
  *Witness:* two serializations of one state are byte-identical. Wave-0
  stopgap; D2 deletes what remains.
- **K3. Boot builds the DB in one pass.** `load()` streams redb rows directly
  into the final maps (heal, `stamp_policy`, `conversion_bytes`, index
  building folded into the row loop); `From<DBData>` remains for the recovery
  ladder. Kills K-b: boot peak 1.2× live, not 2×. The honesty benchmark
  (`the_honesty_benchmark_200k_records_500k_entries`) is the boot-time
  regression gate.
- **K4. `Media` gets a size pin.** `probe`, `exif`, `arrival` move behind
  `Box`, and a `cfg(test)` assertion pins `size_of::<Media>()` at 216 B, so
  the next inline field is a conscious decision. Kills K-e. *Amended
  2026-09-11:* the record's pool address is `Option<Box<Address>>` and `_type`
  became `Box<str>` to pay for it — `Media` lands exactly at the pin, JSON
  byte-identical.
- **K5. The mirror becomes a cache — committed, ordered.** redb is the record
  of authority; `media` becomes a bounded map (LRU by the `HitLog` signal that
  already exists) with redb fallthrough on miss; the compact skeleton
  (`owner_ids`, `by_hash`, `by_taken`, `claims`, the tree) stays resident;
  whole-corpus walks become redb range scans. Kills K-a/K-f. *Committed, not
  gated (2026-09-10 build-vs-buy audit):* the honest version of "should a real
  database replace the custom structures" — redb used as the database it
  already is. D3 rides the same functions.
- **K5's bound and seams:** the compact hot map is capped by `SPINE_CACHE_MB`
  (256 MiB); M1 shaped the API seams (`get`, `get_all`, iteration sites) that
  the redb fallthrough rides.

### Lane A — the allocator

- The ratchet is glibc arena retention: 15 threads, per-thread arenas, each
  caching the free peaks of multi-hundred-MB transients (L-e).
- **A1.** `common::alloc::tune()` — `mallopt(M_ARENA_MAX, 2)` at the top of
  every service main, before the runtime spawns threads (linux-gnu only, no-op
  elsewhere).
- **A2.** `common::alloc::trim()` — `malloc_trim(0)` after the big cycles:
  seal completion, `absorb_sweep`'s landing. (Its third caller, `save_db`,
  went with the savefile lane, 2026-10-04.) A few ms each, off the
  hot path. These are hygiene, not the fix; jemalloc (with background purge)
  is the named fallback, decided by measurement.

## Part II — the debt underneath

The 2026-09-10 audit's one-line diagnosis: **hard-won fixes stop at the border of the service where they were learned, and invariants are held by prose, audit-tests and memory instead of by construction** — the poison-recovery doctrine written in `common/src/utils.rs` and applied to one service of ten; the typed-state pattern existing in tavla and propagated nowhere; **1,277 LOC at 2026-09-10 of audits and lints** (`config_audit.rs`, `route_audit.rs`, `lint_islands.js`) standing where structure should be (1,511 at 2026-09-26, the audit files since moved under `slepau/talebox/tests/it/`). The build-vs-buy question was asked and answered **no** (see "Deferred, by name"); K5 is the honest version of that instinct. What the audit found *sound* is written down there too, so nobody "fixes" it.

### The rules we install

1. Bare `cargo` works — `build.rs` owns the baking, not the shell (T2).
2. Stable, pinned toolchain — the compiler is a fact of the repo (T1).
3. Every guard recovers: all locks through `rlock`/`wlock`/`mlock`, and `agent
   guards` refuses the raw calls (G1/G2).
4. Handler dependencies are compile-checked — typed `State` per service;
   `Extension` for per-request values only (P1/P2).
5. Errors carry kinds; sentences live in `Display` at the doors (E1).
6. One implementation per mutation; every index has one maintainer (D3).
7. Canonical bytes have one producer and one owner — one pinned test fails
   when any byte-determinism site drifts (D6; the rule, item 5).
8. Identity never derives from a filename (D4).
9. Config resolves through `Conf` (plumbing) and knobs (choices), not six
   mechanisms (C1).
10. Every gate is a command, and the list is short enough to run (T3).

### The Part II budget (countable, grep-checkable)

Measured 2026-09-10 after waves 0–3, re-measured 2026-09-21 and 2026-09-26; a budget that quietly moves its own goalposts is worth nothing.

- **nightly feature gates: 0.** Pinned, but still on **nightly** — the target
  is 1.97.1; `rustfmt.toml`'s 11 nightly-only options warn and reformat on
  stable (138 diffs in `common` alone). One decision, not one bug (T1).
- **compile-time `env!` sites: 0** outside `build.rs`-owned — proven with `env
  -i`, no `web/dist` (T2).
- **raw guard unwraps: 0**, gated by `agent guards`
  (`scripts/gates/guard_scan.py`); clippy was measured and refused (G2).
- **`: Extension<` params: 126 at 2026-09-26**, every one
  `UserClaims` — per-request, which is the pin (P2).
- **`Result<_, String>`: 319 at 2026-09-10** (not the ~96 first counted); the
  shape greps 400 at 2026-09-21 and 430 at 2026-09-26 — the count grew with
  the tree, which is the row's point. The measure that moved is **places
  branching on a sentence, now 3**, each argued (E1).
- **producers of `DBData` bytes: 1** (D2).
- **audit/lint LOC: 1,511 at 2026-09-26** (`config_audit.rs` 1,131,
  `route_audit.rs` 206, `lint_islands.js` 174), island lint advisory, config a
  two-way schema check (C1).
- **CI: none, permanently** — `master` tracks `rad`, so a vendored workflow
  would be dead config (T3).

### Lane T — toolchain & build self-sufficiency

- **T1. Pin, then land on stable.** `rust-toolchain.toml` pins; the three
  feature gates retire (`stmt_expr_attributes` was cosmetic placement;
  `linked_list_remove`/`linked_list_retain` become `VecDeque` + index).
  *Witness:* the workspace builds on the pinned toolchain. Open: the landing
  on stable 1.97.1 (see the budget).
- **T2. The env moves into `build.rs`.** `common/build.rs` reads
  `config/regex.toml` and emits `cargo:rustc-env=REGEX_*` +
  `cargo:rerun-if-changed`, covering the regexes `common/src/utils.rs` used to
  read and `REGEX_PROQUINT` in chunk/tavla/notci; chunk's
  `include_str!(env!("CHUNK_PAGE_PATH"))` moves to a build.rs-resolved
  `OUT_DIR` copy with a checked-in placeholder, JS keeping its Parcel baking —
  the Rust↔JS share is the *toml file*, not the shell env. *Witness:* `cargo
  check` on a fresh clone, empty env, no `web/dist`.
- **T3. CI — withdrawn (2026-09-10), not built.** The item assumed a GitHub
  workflow; `master` tracks `rad` (Radicle), the GitHub remote 1,601 commits
  behind and eight months stale (re-counted 2026-09-26), so nothing would ever
  have run it. The gates stay where they live — `agent fmt`, `agent check`,
  `agent test`, `agent nginx`, `agent guards`, the list AGENTS.md already
  tells a human to run; running them on every push is a pre-push hook, a local
  decision. What did land from this lane is T1's pin and T2's build scripts.

### Lane G — the lock doctrine, finished

- **G1. Migrate the remaining raw guard unwraps.** auth first — ≈65 of its 123
  on prod paths, where one panic under the write guard poisons every later
  login until restart (the severity-H class `docs/kurji.md` §Hardening, R1,
  paid in kurji) — then samn/progra/zarci/vreji and `common`'s own; chunk's
  and lanli's wrappers keep their extras and delegate to `LockRecover` — the
  migration kurji already proved at 662 sites. Claim: the tree is at zero,
  gated by G2.
- **G2. The doctrine gets a gate — not clippy, `scripts/gates/guard_scan.py`
  (built 2026-09-10; clippy measured and refused).** clippy's
  `disallowed-methods` needed **54 allows across 20 files**, bans the method
  rather than the mistake (it cannot tell `.read().unwrap()` from `if let
  Ok(g) = x.read()`), and has no legal spelling for `pool`/`client`, which sit
  below `common`. What shipped refuses exactly one shape —
  `.read()`/`.write()`/`.lock()` followed by `.unwrap()`/`.expect()`, across a
  line break, outside prose — with two escape hatches that demand a reason
  (`// raw guard: …`; `//! raw guards: …`, existing for dacru's 66 test-only
  sites). *Witness:* `agent guards`.

### Lane P — state plumbing

- **P1. `router(deps) -> Router` in the six inline services.** kurji, auth,
  lanli, samn, zarci, vreji get chunk's split so the real layer stacks are
  oneshot-testable in-crate — the alternative is the it-suite spawning real
  binaries, the most expensive place to catch the cheapest class of bug.
  *Witness:* the fenced node refusing two reads, found by P1's first oneshot
  test (2026-09-10).
- **P2. Typed `AppState` per service.** tavla is the template; the layered
  singletons — db, cache, resource_tx, shutdown_rx, fence, staging, task_tx,
  hits, saver, anchor, ceremony, radio_tx — become struct fields;
  `UserClaims` stays a request extension. After P2 a missing
  dependency is a compile error, and the next cross-cutting handle is a field,
  not a layer plus N extractor edits. Claim: 126 `: Extension<` params at
  2026-09-26, every one per-request — the pin.
- **P3. Withdrawn (2026-09-10) — the premise was inverted, found while
  building it.** The per-user lock is not ceremony: it is what lets every
  login and device enrolment write, and durably commit, under the DB's shared
  guard, so `Arc::make_mut` would turn the hottest write path into an
  *exclusive* guard held across the fsync. The named alternative — commit out
  from under the outer write guard — was measured and refused too: auth writes
  one record per human action, so every request pays its own barrier (~798 µs
  batched against ~775 µs today), against a durable-ack convention at 22 sites
  whose failure mode no test that doesn't kill the process sees. Standing
  position: the only fsync per auth write is the spine's (~0.6 ms), blocking
  readers only on the `db.wlock()` doors. If that is ever wanted gone it is
  its own wave, and it wants a structural barrier, not a convention.

### Lane D — the data residue

- **D1. First boot imports the ladder's data directly.** `ladder →
  spine.import(&data) → load()`, deleting the `DB::from → DBData::from(&DB) →
  import` conversion: one conversion fewer, first-boot peak halved (pairs with
  K3), the nondeterministic `From<&DB>` off the last boot path.
  `heal`/`stamp_policy` already re-run on every load, so importing pre-heal
  rows is safe; the count-verified import stays.
- **D2. `DBData` demotes from hub to door.** It plays five roles — savefile
  schema, checkpoint schema, import unit, replay substrate, CLI export shape;
  after K1/K3/D1 the production byte-producer is `export_writer` alone: delete
  `From<&DB> for DBData` and `Serialize for DB` (kurji first; chunk and auth
  follow), leaving `DBData` deserialize-only — the ladder, `fold_pool_head`,
  canon and import read it (`MediaWire` already proved that shape one level
  down). Claim: producers 2 → 1.
- **D3. One implementation per mutation (kurji).** `oplog::apply` becomes the
  only in-memory mutation; the live write path is *apply(op) + rows +
  journal*. The seven derived indexes' choreography — written twice
  independently, with the boot rebuild as a third statement and
  `reconcile_*`/`heal()` as the drift scar tissue — exists once. The split
  that needs care: *mutate* vs *persist/ack*; rollback-on-refused-commit stays
  on the write path. Done inside K5's seam work.
  - *Witness:* the replay-equivalence class shrinks to "apply maintains
    indexes".
- **D4. The pool dataset gets a first-class name.** Done, and past the plan
  (2026-10-04): the dataset is the service's own name — a `&'static str` on
  the handle and on the service's own `SERVICE` const
  (`common::conf::Conf::pool_dataset`) — so there is no spelling left to set
  and no filename left to derive it from. The `rename-dataset` verb stays
  refused (2026-09-10): identity for the most durable data a box holds must
  not hang off a dead file's name. The `config_audit` pin is "fixed".
- **D5. Small deletions.** The `magic_bean` module — pinned dead, mounted by
  no service — deleted; `cache.json` for the four spine services — a file, an
  atomic write and a `LockedAtomic<Cache>` threaded through every `serve.rs`
  to persist one u64 — becomes a spine config row; **the savefile lane
  itself is deleted (2026-10-04)** — `Cache`, `cache.json` and the
  `LockedAtomic<Cache>` every `serve.rs` carried are gone with it; the
  pretty/compact hand-copies fold into the one writer helper.
- **D6. Canonical bytes get one owner.** "Same state, same bytes" was a
  distributed invariant across ≥7 unrelated sites — `sorted_versions`,
  `TreeData`'s sort, redb range order, envelope field order,
  `CHUNKER_VERSION`, the nonce derivation, and serde_json's own float/escape
  formatting (a serde_json or zstd upgrade breaks nothing visible and silently
  degrades pool dedup toward 0%). One shared test helper seals a fixture and
  asserts the addresses; `common/src/spine/seal.rs`'s module doc names the
  toolchain dimension and pins the participating crate versions. *Witness:*
  `pool/src/tests.rs`'s substrate pin and `pool::canon`'s name for
  serde_json's positive-exponent `+` quirk.

### Lane E — errors carry kinds

- **E1. `thiserror` lands in `common`.** A kinded enum — `Refused`, `NotFound`, `Conflict`, `Invalid`, `Internal{source}` — replaces string-typed boundaries; `DbError`'s `IntoResponse` stops answering 403 to everything and 500 to every `Custom`; `Intake::take` and the client↔node boundary migrate first, the signatures following boundary-by-boundary. **The house voice is untouched**: sentences live in `Display`, rendered at the doors; code in between matches a kind instead of grepping a sentence. Claim: `Result<_, String>` 319 at 2026-09-10 (the ~96 first counted was a grep with a blind spot); **places branching on a sentence: 3**, each argued.

### Lane N — the plane becomes a handle

- **N1. `Slepau::bind` takes an `Arc<Plane>`** (default: a solo plane);
  `talebox::serve` builds the carried one and passes it down;
  `Plane::install`/`Plane::current` become shims, then die. *Re-scoped
  2026-09-10, before building it:* the stated motivation was wrong — unit
  tests can already build a `Plane` by hand and assert routing in the
  45-second tier; what the global actually costs is a real bug — a binary can
  install **one**, so three `talebox` test modules carry prose about a
  `OnceLock` singleton harness, and `canon/tests.rs` records an *observed*
  cross-file flake (a second installer racing the first leaves `fed::tests`'
  handle joined to nothing, read as one of its ping tests failing, in another
  file, on some runs).
- *And the size was under-counted by 4×.* **46 production sites in 17 files
  across 9 crates** (2026-09-10); re-counted 2026-09-26 by the same five
  spellings outside test files: **87 in 36 files — the burn-down has not
  fallen** (`Plane::current()` 32, the free functions
  `node::fence`/`doc`/`close_sessions`/`wire` 11, `Slepau::bind` 10,
  `.with_resource` 3, `Plane::install` 6).
- **Do it bottom-up, from the readers, not from `bind`** — starting at `bind`
  breaks ten services' `serve.rs` on the first commit and still leaves 21
  readers on the global, so the burn-down never starts; reversed, every commit
  is green and the count only falls: (1) `common::socket::PenWatch` takes a
  plane through `SocketOpts`; (2) `init::backup::applied` takes one through
  `spine_backup_service`; (3) `common::gossip::{take, answer, exchange}` take
  `&Plane`; (4) `auth::DB` gets a close-sessions callback instead of the free
  function — the one design decision, not a parameter; (5) *then* `bind` takes
  the `Arc<Plane>`, the ten call sites change mechanically, and
  `install`/`current` die. Four sites are design decisions, each with a doc
  comment saying so: `socket::PenWatch::of`, `init/backup.rs`'s `applied`,
  `gossip.rs`, and `auth/db/mod.rs`.
- **Open beside it:** `fence_writes` fails open when a router stops handing it
  a `Fence`.

### Lane C — config converges

- **C1. The ambient names collapse.** 58 process-env `lazy_static` names
  across 31 blocks (`SPINE_CACHE_MB`, `PUSH_DEBOUNCE_SECS`, `LOG_LEVEL`, …)
  were the one-binary collision hazard `Conf` was built to kill. Per-service
  names move to `Conf::var`; keeper-facing ones become knobs; the box-level
  residue — the household, the radio — gets one declared table. Six
  mechanisms become three — `Conf`
  (plumbing), knobs (choices), `routes.toml` (topology) — and after T2 zero
  compile-time ones. Claim: **24 `env::var` sites across 8 blocks at
  2026-09-26 — the burn-down fell, then stalled.** `config_audit.rs` did not
  shrink (see the budget); `route_audit` stays (deferred).
- **C2. tavla's debug≠release data dir gets an absolute, knob-backed release
  default** — the one remaining `cfg(debug_assertions)` that moves *where data
  lands*. The wire and the seal are already clean: sealed bytes are compact in
  every build.

### Lane W — the stringly seams

- **W1. Socket dispatch becomes a table.** The `split('/')` + `pop_front()`
  hand-routers (`chunk/src/socket.rs` and five siblings; ~7k LOC of
  `socket.rs` fleet-wide) become a declarative resource table in
  `common::socket`, and the same table **emits the TS constants**, closing the
  Rust↔TS seam that is ~77 untyped string literals in the app stores; vreji's
  ~43 stringly event names ride the same table. The generation lane exists
  (`common::resources!`, checked by
  `socket::table::the_browsers_copy_is_fresh`). Only dispatch moves — the
  per-service bodies that are genuinely domain logic stay put. Open
  (burn-down): the counts above, at 2026-09-10.
- **W2. Cross-island navigation stops needing a lint.** The shell subscribes
  to one history seam (pushState interception + `popstate`) and swaps islands
  there, so `navigate()` anywhere *is* `show()` — the invariant a regex lint,
  a `Link.svelte` runtime guard and an AGENTS.md training section held by
  hand. The `<a href>` delegation stays (middle-click, new-tab, standalone
  doors); `lint_islands.js` demotes to advisory. Landed:
  `web/apps/talebox/seam.js`, pinned by `seam.test.js`. Open: one pass of a
  real browser over the seam — its failure mode, a blank page, is what no unit
  test can see.

## What must not change

- Savefile formats: lanli's format-7 savefile is deleted at boot, never read —
  the spine is its truth; a savefile still written keeps its hex map keys and
  field order.
- Envelope bytes: `{spine_seal, checkpoint_seq, data, ops}` byte-for-byte —
  streamed output asserted against buffered.
- Pool addresses: same cuts (`CHUNKER_VERSION` pinned), same nonce, same zstd
  level → same addresses; old and new deployments dedup against each other.
- Head self-containment: every head folds alone (`data` + `ops`, no multi-head
  reassembly). Capping the ops in one envelope was rejected — a capped head is
  valid but under-acks durability; the fix is cheap seals, not shorter
  promises.
- The applied-before-bytes order in both seal lanes — the durable-ack promise.
- `absorb_sweep` atomicity for readers, and the "drop the savefile and
  re-sweep" regenerability doctrine.
- GC's young-blob gate: dedup hits keep refreshing mtimes (`freshen`); skipped
  seals touch nothing, safe by reachability.
- The two-hourly tick still seals unconditionally — the heartbeat that keeps
  one fresh head per day (S1).
- The house voice: E1 moves sentences into `Display`; not one user-facing
  wording changes. The tales still win.
- Extensions for per-request values: P2 is not "no Extensions"; only boot-time
  singletons move to typed state.
- The recovery ladder's promises: Part II deletes *producers*, never readers —
  legacy backups and plain heads stay readable, the refusal rungs keep their
  tests.
- The audits' roles: `config_audit` (dead config is refused) and `route_audit`
  (two doors agree) survive as checks; C1/W2 shrink what they hold by hand,
  they don't lower the bar.
- What the audit found sound stays sound: the pool's trust model and bought
  primitives, the `Schema` boundary, chunk's one-lock COW model, lanli's
  rebuild-wholesale doctrine, auth's post-state op shape, the CLI door, the
  comment density.

## Deferred, by name

- Sharded checkpoints — the answer to S-f's *cost per fold* at 10M records;
  designed, not needed at ≤1M once S1–S4 land. Revisit when a fold's
  wall-clock exceeds a minute on target hardware.
- lanli offset maps as sorted `Vec<(B3, u64)>` per model — only if lanli
  misses budget after L1/L2.
- jemalloc — behind A1/A2's measurement.
- `Facts` deep-slim beyond L4; the look-fields-out-of-savefile move is
  independent and may ride any later format note.
- The front-door collapse — the built-in door as the only router in every
  flavor, nginx a dumb TLS shim, `route_audit.rs` and most per-flavor
  rendering retired; deferred because it trades a working prod path
  (`MEDIA_XACCEL`'s sendfile offload needs a door equivalent or an accepted
  loss). After W1/W2.
- sqlite, or any second store — asked and answered **no** (2026-09-10
  build-vs-buy audit): net LOC ≈ 0, a live-data migration for four production
  spines, and it fixes nothing Part I measured; K5 is the honest version of
  the instinct. Never seal a database *file* either way — B-tree page churn
  re-addresses ~every CDC chunk (S-f's physics); the canonical logical export
  is load-bearing under any engine. Re-open only on a real relational need.
  (If lanli still misses budget after L1–L4, its `facts` map alone is the one
  candidate for rows-on-disk — lanli is regenerable, so the migration risk
  there is nil.)
- Svelte 5 — 74k web LOC accruing migration cost on Svelte 4; its own doc,
  after W2 stabilizes the shell.

## The meta-pattern

Where an invariant can be held by structure, it is; where an audit must stay,
it is a gate and it gets run — `scripts/gates/guard_scan.py` as `agent
guards`, `scripts/gates/doc_cites.py` beside it, the `agent *` lanes (T3).
Part II's reason: **1,277 LOC of audits and lints stood where structure should
be (2026-09-10; 1,511 at 2026-09-26)** — the lanes above are the structure.
- The dated claims: numbers here carry the day they were measured (2026-09-10,
  2026-09-21, 2026-09-26); a re-measure updates the row, never the rule.
- The doc's own gate: `python3 scripts/gates/doc_cites.py .` resolves every
  path, test and banner date, and refuses a fenced code block that teaches a
  shape `scripts/gates/guard_scan.py` bans (the lesson of the deleted
  `style.md`: a fence is invisible to the Rust gate); it runs with the
  `agent *` lanes.

## Open, by name

- A measured `rss_watch` before/after on a real corpus (one re-sweep, one
  ingest batch, three seal cycles, once plain and once with
  `MALLOC_ARENA_MAX=2` as the retention control). The dev lane was down for
  this work, so every RAM claim here is structural — the transients are gone
  by construction and pinned by tests — not measured in bytes.
- The N1 burn-down's five steps, and its counts.
- `fence_writes` failing open when a router stops handing it a `Fence`.
- One pass of a browser over W2's shell seam.
- The stable-toolchain landing of T1.
- The `DBData` producer residue in chunk and auth (D2).
- W1's hand-routers remain in five services; the table lands service by
  service, chunk first.
- K2's stopgap stands until D2 deletes it.
