# kurji — solid & fast: the hardening plan

> **Status: executed 2026-09-09. All seven waves landed; see the tracking
> table at the foot.** The one thing left is item 7 of the Definition of
> done — the real-box smoke on the 263k box, which only its owner can run.
> Measured after: one places page at 200k records + 500k entries takes
> **51 ms** (it took 30 s+ and hung the box), 200k journaled adds **202.7 s**
> against a 238.3 s baseline, boot load **7.46 s** against 7.9 s. Suites:
> kurji 420, common 245, client 193, dacru 137+65, chunk 137, talebox
> 234+190, matrix 12, web 780 — all green, `nginx check` clean.
>
> This document
> folds four read-only audits (deduplication, robustness, performance,
> seams — each ran with full source access and ran the crate's own tests)
> plus one **live production incident** (the `facts/places` hang, verified
> on a box with 263,388 records) into one execution plan. It exists so no
> executor ever has to re-derive the analysis: every finding carries its
> evidence citations, every work item carries its spec and acceptance
> gate, and every wave has **disjoint write sets** so its agents can run
> in parallel without stepping on each other.
> Parents: `docs/kurji.md` (the design this hardens — its promises are
> unchanged), `docs/kurji_planner.md`, `docs/room.md` (§2, the facts
> doors), `docs/anchor.md` (the spine).
>
> **Line numbers in this doc are as of 2026-09-09.** They will drift as
> waves land; the function names and quoted fragments are the durable
> anchors — search by those.

## How to execute this plan

- **Waves are sequential; agents inside a wave are parallel.** Every
  agent's write set is listed and disjoint from its wave-mates'. An agent
  must not touch a file outside its set — if a fix seems to need one,
  stop and report; the seam was mis-drawn and the orchestrator re-cuts it.
- **Cross-agent API contracts are pinned in this doc** (function names,
  wire fields). Where an agent consumes an API a wave-mate produces, both
  implement against the pinned contract, not against each other's diffs.
- **Commit after each agent's item lands green** (message prefix
  `kurji-hardening: <wave><agent> — <what>`). Waves 0–2 are each one
  commit-worthy seam; wave 3's agents commit independently.
- **Validation ladder per agent** (stop at the first failure):
  `nu -c 'source scripts/source.nu; agent check kurji'` →
  `agent fmt` → `agent test kurji <touched module>::` →
  `agent test kurji` (full crate, seconds). Wave-final: see
  [Definition of done](#definition-of-done). Never run `test e2e` /
  `test fed` / `test app` for this work — nothing here touches
  federation or the wire between boxes.
- **Web changes**: the user's `dev up` watch builds them — do not run
  `agent web` unless nothing is watching. `yarn test` inside `web/`
  covers `snapshot.test.js`.
- **Production-grade means**: no assertion weakened to pass, no behavior
  quietly changed outside the item's spec, doc-comments updated with the
  code they describe, new tests named as sentences in the repo's style,
  hard tabs / rustfmt (`agent fmt`), user-facing strings in the tales'
  voice (see AGENTS.md), proquints with underscores, **zero new
  dependencies** (every fix below is specced dependency-free).
- **Wire-together doctrine** (from `docs/kurji.md` seam 5): everything on
  a box updates to the same binary together, so wire shapes may change
  without deprecation windows — but client and server halves of one wave
  must land in the *same* wave, and old-server tolerance is still added
  where it costs one line (noted per item).

```mermaid
graph TD
    W0[Wave 0 — the hang: facts doors get an index and a cursor] --> W1[Wave 1 — common: poison-proof locks, spine commit surfacing]
    W1 --> W2[Wave 2 — kurji-wide: lock sweep + panic surface, solo]
    W2 --> W3[Wave 3 — the hot path becomes read-only; conversion economy]
    W3 --> W4[Wave 4 — trust boundary, fence, timeline]
    W4 --> W5[Wave 5 — cross-crate seams: client, dacru, web, docs]
    W5 --> W6[Wave 6 — parked items triage + final validation]
```

---

## The incident — `facts/places` hangs the box (I1, CRITICAL)

**Symptom.** The room asks for its places; kurji starts a walk it cannot
finish inside the 30 s `short_timeout`
(`slepau/kurji/src/serve.rs:135-139`, applied to `facts/*` in
`user_routes`), the request 408s, the client retries, and the box "goes
away" until a walk finishes ("unhung itself" = a walk completed).
Observed on a real box with **263,388 records**.

**Root cause, server** (`slepau/kurji/src/db/facts_mine.rs:173-202`,
VERIFIED-READ). `facts_places_page` does the whole box's work per page,
then throws away ~98% of it:

1. `ids` = **every** owned record's id (`owned(owner)` upgrades every
   weak ref and takes every per-record read lock,
   `facts_mine.rs:180-186`); the `after` cursor filters, but page 1 is
   all 263k. `limit` is applied at the very end (`rows.truncate(limit)`,
   `facts_mine.rs:200`).
2. `places_of(owner, &ids)` (`db/views.rs:2661-2700`) builds a
   `blob → id` want-map over **all** passed ids (another 263k lock
   acquisitions + hash lookups), then walks **every file entry in the
   tree** and calls `tree.path_of(entry.id)` — allocating a full path
   string — for every match. On page 1 that is ~263k strings built,
   ~258k discarded. Its own doc-comment says "a map of ninety-six"
   (`db/views.rs:2662-2666`) — the function was written for the socket's
   page-scoped call (`socket.rs:229-234`, `warm` ≤ 100 ids) and the
   facts door feeds it the box.
3. `mtimes_by_record()` (`db/views.rs:2611-2630`) walks the **entire
   tree a second time**, unfiltered.
4. All of it synchronously under `db.read()` in an async handler
   (`src/views.rs:606-616`) on a tokio worker.

**Root cause, client** (`web/apps/kurji/snapshot.js`, VERIFIED-READ).
`load_places` (L136-152) pages with `PAGE = 5000` (L33) until `!more` —
**53 sequential requests** at 263k records, each paying the full-box
walk above (the want-map shrinks by 5k per page; the two tree walks
never shrink). `facts_mine_page` (`facts_mine.rs:114-161`) has the
identical shape — builds a `MineRow` (with `name.clone()`, kind
derivation) for **all** matching owned records, sorts all of them, then
truncates to the page — and `load_snapshot` (snapshot.js L106-129) loops
it the same way. Total work across one snapshot load is quadratic in the
corpus.

**Why the whole box goes deaf (partially verified).** During the hang,
`/proc/<pid>/task/*/wchan` showed **no** thread in `do_epoll_wait` (one
Running, the rest on futexes); a healthy sample minutes later had a
worker parked in `do_epoll_wait`. Consistent with: every tokio worker
simultaneously inside these synchronous walks → no thread left to poll
the I/O driver → the process stops answering *everything*, not just
facts. Not proven to the stack-frame level (`ptrace_scope` was back to
`1`, `eu-stack` got nothing); to nail it during a future hang:
`sudo sysctl -w kernel.yama.ptrace_scope=0`, then `eu-stack -p <pid>`.
The fix removes the class regardless (bounded per-request work), and
wave 3's R5 finishes the policy (no unbounded sync work on the runtime).

Fixed by **Wave 0** below.

---

## Findings ledger

Complete, deduplicated inventory from the four audits. IDs are used by
the wave items. Severity: C=critical, H=high, M=medium, L=low.
Confidence and evidence class (VERIFIED-READ / VERIFIED-RUN / INFERENCE)
were recorded per audit; anything load-bearing below was VERIFIED-READ
at minimum, and every cited kurji test was run green on 2026-09-09.

### Dedup audit (D)

| id | sev | finding | evidence |
|----|-----|---------|----------|
| D1 | H | **Claim-by-hash grants ownership + full read without proof of possession; attic hands out the hashes.** Batch door skips a part's body when the blob exists (`ingest.rs:334-335`); the shared tail then `add_owner`s on a bare hash mention (`ingest.rs:180-196`); slice door same (`ingest.rs:672-684`); read access follows ownership (`attic.rs:524-529`); `attic::list/stat/lookup` expose `blake3` rows to any logged-in user (`attic.rs:110-145,188-258`) while `spots` correctly scopes by provenance (`attic.rs:332`); `have` confirms box-wide possession (`ingest.rs:101-108`). Attack chain: harvest hashes from another user's `hosts/` listings → `POST /ingest/blob/{hash}?size=1` empty body → owner → `GET /attic/blob/{hash}`. Tests bless the mechanism (`reposting_after_landed_is_a_noop_and_heals_orphans` `ingest.rs:1465-1480`; `reposting_is_idempotent_and_dedup_adds_owners` `ingest.rs:1884-1892`). |
| D2 | M | **Record-without-blob: no detector, no self-heal; the web door destroys the healing bytes.** Web-door dedup join discards its verified temp without checking the blob file exists (`ends.rs:1117-1120`); `have` is index-driven so ingest clients never re-send (`ingest.rs:72-74`); no index→store check anywhere (`heal()` drops errored versions only, `def.rs:1938-1980`; `orphan_sweep_in` scans store→index only, `def.rs:1893-1924`); failed `settle` is logged and swallowed (`ingest.rs:218-222`, `ends.rs:1213-1215`). |
| D3 | M | **Blob renames never fsync the parent directory while the record commit is fsynced** — power loss can persist the name without the bytes (rename inversion). `blobs.rs:105` bare `std::fs::rename`; `sync_temp` is file-data only (`ingest.rs:260-266`); record durability is real (`persist_barrier` → `Spine::barrier`, `common/src/spine/mod.rs:300-304`). Same class as R2's cache-artifact half. |
| D4 | M/L | **`settle` no-ops on a fresh land without re-checking the store** (`blobs.rs:135-137`), leaving one unlink window vs `release_blob` (`def.rs:784-791`) — reachable only given a pre-existing D2 anomaly. `record_landed`'s skip path re-checks `dest.exists()` under the write guard and is airtight (`ingest.rs:201`, refusal `LEFT_MEANWHILE` `ingest.rs:124-125`). |
| D5 | L | **"GC grace ≥ history window" is a shared constant, not an enforced invariant, and the doc overstates it.** Both read `MEDIA_HISTORY_WINDOW_SECS` (`def.rs:1856` sweep grace; `def.rs:1646` oplog trim); no pinning test; last-owner delete releases bytes immediately (`docs/anchor.md:223` "the one exception"), the real guard is the undo door's stat-and-refuse (`canon.rs:540-555`); `lib.rs:39-44` and `def.rs:1843-1846` read stronger than that. |
| D6 | L | **Cache artifacts are keyed `(record id, version)` as a u64 quint, not content** (`version.rs:472-474` `hash_stable("{id}:{version}")`): tenant twins and delete+re-upload churn re-pay conversions; a u64 collision would silently share one cache file (birthday ≈ N²/2⁶⁵, negligible; no detection). |
| D7 | L | **Stale doc-comment**: `meta.rs:73-74` still claims the quint is the dedup index key; the truth is full `BlobHash` (`db/mod.rs:477-486`). |
| D8 | L | **A crashed delete strands `tree/` names**: `unfile` runs after `del()`'s durable commit, outside it (`ends.rs:594-604`; commit at `def.rs:1390,1406`); no boot pass reconciles; listings show `media_id: None` rows until re-ingest. |

Races/crash-windows verified SOUND by the dedup audit (do not re-audit):
concurrent same-bytes uploads (write-once + re-check under write lock,
`def.rs:420-439`); upload vs last-owner delete (settle-under-guard,
`ingest.rs:179-224`, `ends.rs:1192-1217`); two slice writers
(`FlightSeat`, `ingest.rs:585-606,704-708`); torn append cut back to
acked (`ingest.rs:715-724,798-806`); crash-after-rename-before-commit
(orphan swept past grace; repost heals); crash mid-`stage` (`.part` +
boot reap); undo vs collected bytes (stat-and-refuse). Tenancy
accounting is closed under every path (adds: `def.rs:443-445`,
`oplog.rs:162-164`, `def.rs:1744`, boot `def.rs:2057-2063`; removes:
`def.rs:1401-1403`, `def.rs:1136-1138`, `oplog.rs:189-191`; `by_hash`
derived, never persisted).

### Robustness audit (R)

| id | sev | finding | evidence |
|----|-----|---------|----------|
| R1 | H | **Lock poisoning is fatal and unhandled.** `LockedAtomic<T> = Arc<std::sync::RwLock<T>>` (`common/src/utils.rs:9-19`); every site `.read().unwrap()` / `.write().unwrap()`; one panic under the write guard bricks every door until restart. Panic sites reachable under guards: `tree.rs:275,338` (`get_mut(&id).unwrap()`), `tree.rs:522` (`.expect("a slot always has its entry")`) inside `ingest::tree`'s write block (`ingest.rs:959-1062`); `def.rs:71` (`panic!("ID clashing too much")`) via `new_id()` under `record_landed`'s guard (`ingest.rs:202`); `def.rs:438` `.expect("just found by hash")`. A conversion panic caught by `catch_unwind` (`task/mod.rs:219`) can still poison a **per-media** lock via `convert.rs:63-68`, after which any listing read of that record panics. |
| R2 | M | **Power loss can pin a truncated conversion artifact under an immutable cache URL.** `convert.rs:948-963` (`finish`): rename with no `sync_all` and no dir fsync; the version row then commits **durably** (`def.rs:1026-1028`); served `Cache-Control: public, max-age=31536000, immutable` (`ends.rs:266-273`); boot `heal` drops errored rows only (`def.rs:1941`); `resolve_key` requeues only when the file is *missing* (`def.rs:1456-1466`). Kill-9 is fine (storm test green, `spine.rs:1236-1297`); power loss is the gap. Pairs with D3. |
| R3 | M | **`media_post` leaks `.part` spools on client abort/timeout** — streamed to temp (`ends.rs:1036-1087`), removed only on the in-band error path (`ends.rs:1083`); no drop-guard (contrast `ingest::TempGuard`, `ingest.rs:887-909`, whose doc names exactly this hazard); cleanup is boot-only (`serve.rs:98-99` → `clean_parts`, `def.rs:1672-1693`). Up to 200 MB per abort, unbounded between reboots. |
| R4 | M | **`task.started.expect(…)` runs outside the panic fence** (`task/mod.rs:288`, vs the `catch_unwind` at `task/mod.rs:216-226`): if the queue invariant ever breaks, the conversion service dies permanently — no thumbnails until restart, waiters hang to the 600 s timeout. |
| R5 | M | **Blocking disk I/O and redb write txns under the global lock, on runtime threads** (by design, now over budget): every artifact-read hit does stat + redb write txn under the read guard (`def.rs:1448-1468`); durable fsyncs under the write guard (`def.rs:682-692,1390,1406,1559`); socket `prewarm` stats ~100×N files under the **write** guard (`socket.rs:124,228` → `def.rs:343-364`). No `.await` under any guard anywhere (verified; e.g. `ends.rs:124-126`, `db/views.rs:1399-1426` `block_in_place`). Overlaps P2 — fixed together in wave 3. |
| R6 | M | **`VersionString`'s panicking `From`/`Deserialize`** (`version.rs:514-520,559-565` route through `Self::new(value).unwrap()`): one malformed persisted version key = boot panic-loop (spine rows deserialize `Media` incl. `versions` keys, `spine.rs:56`; oplog `oplog.rs:57`); a pre-planted bug for attic replication (`oplog.rs:7-9`). Not reachable from HTTP query strings (per-field deserializers → 400; `version_string_errors` green). |
| R7 | L | **Spine commit failure is swallowed**: `common/src/spine/mod.rs:231-251` — commit error → `error!` + continue; a durable `del`/`patch` still answers 200 (`def.rs:1354-1409` never checks); reboot resurrects deleted media on ENOSPC/EIO. |
| R8 | L | **No per-IP rate limit in kurji; unbounded task queue** (`serve.rs:180-191` has only `concurrency_limit(100)` + timeouts; queue merge `def.rs:298-336`; execution is slot-bounded `task/mod.rs:150-163`, per-media capped `VERSIONS_CAP=64` `plan.rs:68`). Memory/queue-time DoS only. Note: `views.rs:477-503` doc-comment claims rate limits exist — stale. |
| R9 | L | **Boot's `clean_parts` reaps the sliced door's resume state** (`def.rs:1672-1693` takes all top-level `*.part`/`*.off` older than boot; the resumable door's state is exactly that, `ingest.rs:554-565`) — an interrupted multi-GB resumable upload silently restarts from zero after any reboot. Cache byte budget defaults to off (`lib.rs:83`, `def.rs:1053-1056`) — that half is by design and stays. |

Verified SOLID by the robustness audit (do not re-audit): the subprocess
harness (`db/tool.rs:29-100` — null stdin, threaded pipe drains,
deadline kill+reap, `kills_on_deadline` green); no argument-injection
path into ffmpeg (every user value lands in argv value position,
`convert.rs:174-181,727-793,832-847`; input path is the store's, output
is hash-derived `.part`); decode-bomb defense in depth
(`MAX_SOURCE_PIXELS` `plan.rs:38,94-104`, `load_limited`
`convert.rs:907-916`, libwebp abort backstop `convert.rs:351-373`,
`catch_unwind` → error rows healed at boot `def.rs:1935-1952`); the
hand-rolled TIFF walk (`db/tiff.rs:43-63` bounded, capped); tree-path
validation (`ingest.rs:912-949`, `db/mod.rs:239-266`); body limits
(nginx 200M; `serve.rs:349-362`; `ends.rs:999-1060` in-stream cap);
socket dispatch always answers (`socket.rs:261-263`,
`common/src/socket.rs:282-298,447-460`), revocation re-checked per message
(`common/src/socket.rs:419-443`); two-speed durability with ack-after-barrier
(`spine/mod.rs:254-310`, `ingest.rs:504-508`, `ends.rs:1219-1221`);
one-txn import with marker-last (`spine/mod.rs:185-204`,
`spine.rs:523-532`); guests structurally can't schedule work
(`def.rs:204-251` `&self`).

### Performance audit (P)

| id | sev | finding | evidence |
|----|-----|---------|----------|
| P1 | C | **Cache-budget eviction is O(corpus × planner) per finished conversion, under the global read guard.** `evict_over_budget` (`def.rs:1053-1104`) called from `record_version` (`def.rs:1030`) inside the conversion loop's `db.read()` (`task/mod.rs:293-311`): iterates ALL media, per-media lock, `protected_keys` (`def.rs:949-969`) runs `plan::plan` 2–4× per record (each a serde_json round trip, `version.rs:492-551`); each evicted row is a **durable fsync** commit (`def.rs:1095`). ~1.5–6 s CPU per completed conversion at 300k records once `media.cache_max` is set. Unconfigured boxes short-circuit (`def.rs:1054-1056`). |
| P2 | C | **Every cache hit is a redb write txn under the global read guard; every socket page answer holds the global WRITE lock across ~O(page) stats + redb commits.** Hit side: `resolve_key` (`def.rs:1448-1468`) stats, bumps `count`/`last_hit` under the per-media write lock, then `persist_media(media,false)` = full `Media` clone + JSON serialize + redb `begin_write` (process-wide single-writer, `common/src/spine/mod.rs:254-298`) + 7 tables + commit — all while the handler holds `db.read()` (`ends.rs:126`); stand-ins too (`def.rs:274-281`). Page side: `views/all/paged` + `views/{id}/paged` end with `db.write().unwrap().prewarm(&ids)` (`socket.rs:124,228`; `def.rs:343-364`) — a warm 100-item page ≈ up to ~200 stats + ~200 redb txns under one global write hold (est. 10–50 ms release; anchored to a measured 1.19 ms/commit debug). The convoy: a durable commit holds redb's writer mutex; a thumb GET's persist waits on it holding the read guard; std RwLock is effectively write-preferring, so a queued writer blocks all new readers. No fsync per GET (refuted); one non-durable txn + full-row rewrite per hit (verified). |
| P3 | H | **Bare-URL media GET takes the global WRITE lock for its whole resolve** (`ends.rs:114-121` `db.write().unwrap().default_version_path(id)` → `def.rs:136-165`): plan + stat + bump + redb txn under `&mut self`; the bare URL is the stage's default (`db/mod.rs:424-433`). |
| P4 | H | **Conversion completion does an fsync + (raw/heic) a full image decode under the global read guard, on the async loop** (`task/mod.rs:292-316`: `learn_phash_from_render` `db/probe.rs:293-316` decodes the rendered artifact; `record_version` → `persist_media(true)` = durable fsync per completion; not `spawn_blocking`). |
| P5 | H | **View pages re-resolve and re-sort whole membership per page**, with one global-lock round trip **per member id** and blocking lanli on the socket loop (`socket.rs:148-252`: lanli resolve via `block_in_place` `views.rs:1406-1437`; `resolve_view` full corpus filter `db/views.rs:2410-2504`; per-id `db.read()` `socket.rs:187-190`; full `sort_by_cached_key`; cursor by linear `skip_while`; then P2's prewarm). Tens of ms per scroll step at 100k members + 1–2 lanli round trips. |
| P6 | H | **The conversion task reads the source ~3× and decodes its own output**: `convert.rs:50-61` `FileMeta::from_path` re-blake3s the whole original (record already carries `b3`, `db/meta.rs:161-181`); `probe::probe_path` unconditionally computes `phash_of` = full decode (`probe.rs:208-243,256-265`) before `raster_pass` decodes again (`convert.rs:269-270`); `finish` hashes AND re-probes the output (`convert.rs:948-963`). ≈ +60–120% CPU per build; for video, an extra full-file read per task. |
| P7 | M | **Timeline**: `undated_count` is O(owned) on every request (`timeline.rs:128-135`); undated mode sorts with `sort_by_key` taking a media read lock per *comparison* (`timeline.rs:144`; `sort_by_cached_key` is the fix, cf. `db/view.rs:250-256`). Dated paging correctly rides `by_taken` (`timeline.rs:164-166`, `def.rs:812-828`) — keep. |
| P8 | M | **Batch ingest fsyncs are one-per-file, sequential** (`ingest.rs:412-428` + `sync_temp` `ingest.rs:260-266`): worst case 1000 parts ≈ 0.5–2 s per batch; 10k-file home ingest ≈ 5–20 s syncing + ~10k batch-lane commits; the spine's "one fsync per request" holds (`ingest.rs:507`), the temps' doesn't. |
| P9 | M | **Ownership checks are linear scans**: `is_owner` scans a `Vec<Weak>` with `ptr_eq` (`def.rs:929-941`), `owners_of` scans every owner's vector (`def.rs:862-873`); per attic request and per `set_taken` (`db/taken.rs:156-174`). Right shape: id-keyed per-owner sets. |
| P10 | M | **Memory: the "300k ≈ 40 MB" claim (`docs/kurji.md:102`) is ~5–10× optimistic** (modeled: `Media`+probe ≈ 550–900 B, each version's `VersionInfo` embeds a full `FileMeta` ≈ 350–450 B ⇒ 1.5–2.5 KB gallery records ⇒ 200–400 MB at 300k), and the sealer pins a whole-DB JSON export between checkpoints (`common/src/spine/seal.rs:165-172,213-220`, refreshed per 10k ops). |
| P11 | M | **Task queue ops are linear scans under the global write lock** (`def.rs:298-336` O(n) `position` per enqueue; `pick_task` weighs with per-candidate media lock + serde parse `task/mod.rs:150-163` inside the fill loop's `db.write()` `task/mod.rs:196-232`; completion O(n) `position` + `VecDeque::remove` `task/mod.rs:276`). |
| P12 | L | **Probe sweep**: 100 ms/record pacing (`probe.rs:818`, deliberate) but each filled probe sends an **unscoped** `media/{id}` broadcast (`probe.rs:816`) — every client, every 100 ms, for hours on a big ingest. Scope to owners. |
| P13 | L | **Broadcast ring is 16** (`serve.rs:65`): completion waves overflow it; lagged sockets skip pings (`common/src/socket.rs:494-505`) and keep stand-ins until the next ask. |
| P14 | L | **`Version↔VersionString` round-trips through `serde_json::Value`** (`version.rs:492-551`) in the inner loops of P1/P2/P11. |
| P15 | L | **The X-Accel path still opens + sniffs the file** (`ends.rs:205-310`: open, fstat, 64-byte read, rewind) though `VersionInfo.meta._type` already knows the type. X-Accel correctly skips body work and ranges (`ends.rs:298-310`); charset guard refuses non-`[A-Za-z0-9_-]` offloads (`ends.rs:1612-1639` test). |
| P16 | L | **`folder_members` rebuilds the owner's full id set per folder path**, `subtract_folders_out` repeats it (`db/views.rs:2512-2558`); `views_list`/socket `views` take the **global write lock** per list to mint starters (`views.rs:56`, `socket.rs:288`). |
| P17 | — | **Measured baselines to preserve** (VERIFIED-RUN, debug): boot load 7.9 s at 200k records + 500k tree entries; post-load `get` ≈ 300 ns; honesty benchmark 200k journaled adds = 238.3 s ⇒ ~1.19 ms/non-durable commit. |

Verified FAST/right by the perf audit (do not re-audit, do not regress):
the demand gate (zero mints until asked — `def.rs:2073-2075`,
`nothing_pre_warms_at_birth_boot_or_promotion`,
`a_whole_home_ingest_mints_nothing_until_asked` green); single-pass
stream-and-hash ingest (`ends.rs:1039-1077`, `ingest.rs:342-368`,
`land_hashed` kills the read-back); two-speed durability + ack-after-
barrier; pixel-priced conversion slots (`task/mod.rs:91-142`), queue
merge by `_ref` (`queue_merges_by_reference` green), `Notify` wake;
lanli asked before locks; `by_taken`/`by_hash`/`by_owner` indexes; boot
never scans the media folders (`serve.rs:88-124`); 64 KiB `ReaderStream`,
correct 416s, immutable caching, stand-in `no-store` + eta.

### Seams audit (S)

| id | sev | finding | evidence |
|----|-----|---------|----------|
| S1 | H | **One `tree` (or unknown) layout bricks the mount's whole views tier.** Server `Shape` has `Tree`/`Unknown` and degrades unknowns (`db/views.rs:952-971`; `docs/kurji.md` L500-502); the client mirror has neither and no catch-all (`client/src/counter.rs:121-130`), and parses the whole list in one `from_str::<Vec<ViewMeta>>` (`counter.rs:399-402`) → one such view = `Ask::Failed` → EIO for all of `kurji/` (`dacru/src/kurji.rs:1264-1273`) or stale-forever. The web offers and persists `tree` (`web/apps/kurji/views.js:462-476,758`). |
| S2 | M | **`fence_commit` re-validates the view, not the plan** (`views.rs:364-400` plan under read lock → tolds over the wire, no lock → commit under write lock; `db/views.rs:2920-2922` re-checks owner+existence then blindly applies `added`): mid-flight view delete → tolds already written into lanli in the person's voice, never unsaid; mid-flight membership PATCH → semantically stale fence entries; `out`/`unin`/`unout` ids never validated; fence vectors unbounded (`db/views.rs:2929-2933`). Refusals can't be bypassed; phantom rows contained by `db/views.rs:2779-2782`. |
| S3 | M/L | **Layout parity is loose both ways, undocumented**: mount `by-kind` buckets are the pre-8-kind five (`dacru/src/kurji.rs:1653-1661`, `text|application → document`) vs the 8-kind facet (`docs/kurji.md` L535-539, `db/views.rs:5005` test); the web's built-view page sections only `by-date` — `by-kind`/`by-person`/`group-by` render flat (`web/apps/kurji/views.js:734-736`). Membership can never disagree (one `resolve_view` behind both — verified); grouping can. |
| S4 | L | **Seam 2's gate is narrower than its sentence**: `socket.rs:1255` only crosses the folder view through both doors; the meaning view is "faked absent" per its own comment. Partial compensation: `a_view_needing_a_down_lanli_answers_honestly_incomplete` (`socket.rs:1219`). |
| S5 | L | **Doc self-contradiction**: `docs/kurji.md` L217+L831 say plain `_2` collision names; L221-224 says "hash tiebreak". Built behavior is `_2`,`_3`… (`dacru/src/kurji.rs:1494-1524`, test green). Doc fix. |
| S6 | L | **`MEDIA_HW_ENCODE` bypasses the `KURJI_*` prefix rule** (`db/extract.rs:49-52` reads bare `std::env::var`; everything else uses `Conf::var`, `lib.rs:22-26`) — `KURJI_MEDIA_HW_ENCODE` is silently ignored. |
| S7 | L | **Old literal `/media/<id>` URLs in note bodies 404**, acknowledged only in a code comment (`web/apps/chunk/pages/Edit.svelte:374-384`); the `(media/<id>)` embed rewrites fine (`slepau/chunk/src/format.rs:46-49`, test L152). Doc the casualty. |
| S8 | L | **`/views/{id}/edge` failure carries no reason** (`views.rs:436-437` answers `{in: null, close: null, near: []}`; `Edge` `db/views.rs:1892-1897`) — the one honest-absent door with no "why"; and the mount never dials `/edge` (`.status` carries count only, `dacru/src/kurji.rs:1623-1632`; `docs/dacru.md` L285-292 admits it, `docs/kurji.md` L219 doesn't). |
| S9 | L | **Integration edges, verified but worth pinning**: XACCEL is well-fenced (every flavor renders `/_media/{original,cache}/` internal, `scripts/nginx.nu:187-201,264-266,515-533`; no lane ships it on) — residual: the renderer hardcodes `/_media/` and nothing cross-checks a divergent `MEDIA_XACCEL` value; a chunk box with no `KURJI_URL`/`KURJI_SOCKET` turns the claims registry off with a single boot warn (`slepau/chunk/src/claims.rs:167-172`) — delete-safety silently absent on a mis-wired box. |

Verified TIGHT by the seams audit (do not re-audit): seam gates 1, 3, 4,
5 hold as documented (gate table in the audit; 100+ tests run green);
the honesty line is bounded (20 s shared reqwest client,
`db/views.rs:1170-1173`), asked before locks in all four doors, and
failure is distinguishable from "matches nothing" everywhere (`count:
null`, `complete:false + reason`, per-chip nulls — tests green); mount
consumes the same `resolve_view` through the socket resources
(`client/src/counter.rs:179-182`); claims promises hold
(`a_claim_on_an_unknown_id_waits_quietly`; `collect_orphan` refuses
claimed/owned, `db/def.rs:1127-1131`); grammar items 0–11 of "What
landed" all exist as claimed; the sharing overlay is design-only and the
doc says so.

---

## Wave 0 — stop the bleeding: the facts doors (I1)

Ships alone, first, as a hotfix seam. Two agents, disjoint.

### Agent 0a — server: index the tree, cursor the doors

**Write set:** `slepau/kurji/src/db/tree.rs`,
`slepau/kurji/src/db/facts_mine.rs`, `slepau/kurji/src/db/views.rs`
(only `places_of` / `mtimes_by_record` and their callers' lines),
`slepau/kurji/src/db/def.rs` + `slepau/kurji/src/db/mod.rs` (the
`owner_ids` index), `slepau/kurji/src/views.rs` (the two facts
handlers), `docs/room.md` (§2 wire note).

**Spec — three structural pieces:**

1. **`Tree` grows a derived blob index.** The "no chokepoint" argument
   in `db/views.rs:2645-2652` is about an index living in `DB` — but
   every tree mutation already funnels through `Tree`'s own methods
   (`upsert`, `rm`, `mv`, `link`, `ensure_path`; verified callers:
   `canon.rs` mkdir/mv/rm/link/undo, `ingest::tree`, `def.rs` delete
   unfiling). So the index lives **inside `Tree`**:
   `by_blob: HashMap<BlobHash, BTreeSet<EntryId>>`, `#[serde(skip)]`,
   maintained by exactly those methods (upsert inserts/moves on blob
   change; rm removes; mv doesn't touch blobs; link inserts), rebuilt
   after deserialize/boot the way `DB`'s other derived indexes are
   (`def.rs:2015-2092`). Accessor:
   `pub fn entries_of(&self, b3: &BlobHash) -> impl Iterator<Item = EntryId> + '_`.
   If any `Tree` field that permits mutation bypassing these methods is
   `pub`/`pub(crate)`, make it private in the same change — the index's
   honesty is the point. `tree_mut()` stays (its callers use the
   methods).
2. **`places_of` and the facts mtime read ride the index.** Rewrite
   `places_of(owner, ids)`: per id — `is_owner` → `b3` →
   `tree.entries_of(b3)` → filter `provenance == owner` → `path_of` →
   drop `.receipts` paths → sort smallest-first, cap `MAX_PLACES` (all
   current semantics preserved verbatim, including the two scopings —
   they are tested behaviors). Complexity O(page × entries-per-blob),
   zero tree walks. Add
   `pub(super) fn place_facts_of(&self, owner: &str, ids: &[MediaId]) -> HashMap<MediaId, (Vec<String>, Option<u64>)>`
   that also folds the **newest mtime** per id from the same entries
   (same `mtime == 0` hand-drop exclusion and ns→s division as
   `mtimes_by_record`, `db/views.rs:2618-2623`) so the facts door never
   calls `mtimes_by_record` at all. `mtimes_by_record` itself stays for
   the view filters that genuinely need the whole-box map
   (`db/views.rs:2594-2597,3020-3023,3171-3173`) — unchanged this wave.
   The socket's page-scoped call (`socket.rs:229-234`) keeps its
   signature and gets the index for free.
3. **Both facts pages become cursor-range reads.** `DB` grows
   `owner_ids: HashMap<String, BTreeSet<MediaId>>` — derived, never
   persisted, maintained everywhere `by_owner` is (add, `add_owner`,
   del, boot rebuild — all in `def.rs`; the audit's list of tenancy
   paths above is the checklist). Then:
   - `facts_mine_page`: iterate
     `owner_ids[owner].range((Excluded(after), Unbounded))`, per id one
     record read; skip-and-continue `still_arriving` records; build rows
     up to `limit`, `more` = the range had another qualifying id. No
     full materialization, no sort (BTreeSet is ascending — the wire
     order today, keep it). **`arriving` becomes `Option<u64>`**, `Some`
     computed by one O(owned) counting pass **only when
     `after.is_none()`** (page 1), `None` (and skipped in serde)
     afterwards. Update the struct docs (`facts_mine.rs:62-66`) — the
     "same total on every page" sentence dies with the cost.
   - `facts_places_page`: rows exist only for tree-named records, so
     pages over an id range are **sparse**. Protocol: response gains
     `next: Option<MediaId>` = the last id *examined*; `more` = ids
     remain past `next`. Internally: scan `owner_ids` past the cursor in
     chunks (chunk = `limit` ids), `place_facts_of` per chunk, accumulate
     rows until `limit` rows or ids exhausted — bounded work per chunk,
     never a whole-box pass, and a request over a mostly-unnamed corpus
     still terminates in O(owned × index-lookup) worst case (~tens of
     ms, no tree walks, no path allocations for misses).
   - Handlers (`src/views.rs:584-616`) unchanged except passing through
     the new fields. They stay on the read guard — the work is now
     bounded; wave 3 owns the broader runtime policy (R5).

**Pinned wire contract (agent 0b implements against this):**
`MinePage { rows, more, arriving?: u64 }` (arriving present on first
page only); `PlacesPage { rows, more, next?: MediaId }`. Field names
exactly as today otherwise.

**Acceptance (new tests in `facts_mine.rs`/`tree.rs` test mods, run via
`agent test kurji facts_mine::` / `tree::`):**
- `facts_pages_are_cursored_without_touching_the_rest_of_the_box` —
  seed ~50 records, assert page contents/order identical to the old
  door's answers (golden), `arriving` on page 1 only.
- `a_places_page_is_sparse_and_carries_next` — owner with 30 records,
  only 5 tree-named, `limit=10`: rows may be < limit while `more`,
  cursor advances by `next`, union over pages = exactly the named 5
  with correct paths+mtimes, `.receipts` and foreign-provenance entries
  still excluded (port the existing scoping assertions).
- `the_blob_index_agrees_with_a_full_walk_after_upsert_mv_rm_and_reload`
  — property-style: interleave upsert/mv/rm/link, compare `entries_of`
  against a brute-force walk; then serialize/deserialize the tree and
  compare again.
- The existing `places_of`/spots scoping tests stay green untouched
  (`attic.rs` tests, `views.rs` room tests).
- Optional, `#[ignore]`d like the honesty benchmark: seed 200k records +
  500k entries, assert one places page completes in < 1 s debug (the
  old code takes ~30 s+; the assert is a cliff-guard, not a benchmark).

### Agent 0b — client: honor the cursor, stop the 53-walk loop

**Write set:** `web/apps/kurji/snapshot.js`,
`web/apps/kurji/snapshot.test.js`.

**Spec:** `load_places` (snapshot.js:136-152): advance
`after = page.next ?? rows[rows.length-1]?.id`; loop while `page.more`
**even when a page carries zero rows** (sparse pages are legal now);
add a no-progress guard (break if `!page.more || (after unchanged)`) so
a misbehaving server can't loop it. `load_snapshot` (L106-129): same
loop shape is already fine for `mine` (dense pages) — only fold
`arriving` when present (`page.arriving != null`); grep confirmed no
current consumer of `arriving` in `web/apps/kurji` — wire it into the
snap (`snap.arriving`) so the room's "still on their way in" line has
its number when it lands, and cover the fold in `snapshot.test.js`
(the `fold_places_page` tests at L67-76 are the pattern). `PAGE = 5000`
stays.

**Acceptance:** `yarn test` green in `web/` (extend
`snapshot.test.js`: sparse-page fold, next-cursor advance, no-progress
guard). Real-box smoke after both agents land: the user's 263k box
loads places without a 408 and the box stays responsive (manual,
noted in the wave commit).

---

## Wave 1 — foundation in `common/`: poison-proof locks, honest commits

One agent, alone in `common/` (nothing else this wave).

### Agent 1a

**Write set:** `common/src/utils.rs`, `common/src/spine/mod.rs`.

**Spec:**
1. **R1 (infrastructure half).** Add to `common::utils` a
   poison-recovering extension trait (zero new deps — **not**
   parking_lot):
   ```rust
   pub trait LockRecover<T: ?Sized> {
   	fn rlock(&self) -> std::sync::RwLockReadGuard<'_, T>;
   	fn wlock(&self) -> std::sync::RwLockWriteGuard<'_, T>;
   }
   impl<T: ?Sized> LockRecover<T> for std::sync::RwLock<T> {
   	fn rlock(&self) -> ... { self.read().unwrap_or_else(std::sync::PoisonError::into_inner) }
   	fn wlock(&self) -> ... { self.write().unwrap_or_else(std::sync::PoisonError::into_inner) }
   }
   ```
   Doc-comment the tradeoff honestly: the spine is the truth on disk and
   every in-memory index is derived/rebuilt at boot, so recovering a
   poisoned guard risks serving one record's half-applied mutation until
   the next boot — while *not* recovering converts one panic into a
   whole-box outage until restart (R1's blast radius). Recovery +
   removing the known panic sites under guards (wave 2) is strictly
   better than either alone. `LockedAtomic`/`LockedWeak` aliases stay —
   other slepau keep compiling untouched.
2. **R7.** `Spine` commit paths (`spine/mod.rs:231-251`): return the
   commit `Result` to callers instead of swallowing (keep the `error!`),
   and export a monotonic
   `pub fn commit_failures(&self) -> u64` counter. Do **not** change any
   caller behavior in this wave (kurji's callers adopt it in wave 3a;
   other spine users are out of scope and keep compiling — additive API
   only: keep the old infallible method as a thin wrapper if callers
   exist outside kurji).

**Acceptance:** unit test in `common`:
`a_poisoned_lock_recovers_instead_of_cascading` (panic a thread holding
the write guard, assert `rlock` then succeeds). `agent check` (whole
workspace) green — proves additive-only. `agent test common` green.

---

## Wave 2 — kurji-wide sweep: locks + panic surface (solo)

One agent, **alone**, because the write set is nearly every file in
`slepau/kurji/src/`. Nothing else runs this wave.

### Agent 2a

**Write set:** all of `slepau/kurji/src/**` (mechanical), with point
fixes in `db/tree.rs`, `db/def.rs`, `db/task/mod.rs`, `db/version.rs`,
`db/extract.rs`.

**Spec:**
1. **R1 (call-site half).** Mechanically migrate every
   `.read().unwrap()` / `.write().unwrap()` on `LockedAtomic`/`RwLock`
   guards in kurji to `.rlock()` / `.wlock()` (import `LockRecover`).
   Tests included (they're the majority of sites and the pattern must
   not re-seed). Grep-audit at the end:
   `grep -rn "read().unwrap()\|write().unwrap()" slepau/kurji/src` → empty.
2. **R1 (panic sites under guards).**
   - `tree.rs:275,338` `get_mut(&id).unwrap()` and `tree.rs:522`
     `.expect("a slot always has its entry")`: convert to
     `ok_or_else`-style internal errors propagated to the caller
     (`Tree`'s mutating methods already return `Result<_, String>` —
     route through that; never a panic for a structurally-possible
     miss).
   - `def.rs:71` `panic!("ID clashing too much")` in `new_id`: return
     `Result<MediaId, String>`; callers under guards (`record_landed`
     `ingest.rs:202`, web door) surface a 500 with a calm sentence.
   - `def.rs:438` `.expect("just found by hash")`: re-lookup or
     restructure so the window is closed by construction
     (single-lookup `entry` API), not asserted.
   - `task/mod.rs:288` `task.started.expect(…)` (R4): replace with
     `task.started.map(|s| s.elapsed()).unwrap_or_default()` + a
     `log::error!` naming the broken invariant. The conversion service
     must never die to its own bookkeeping.
3. **R6.** `version.rs:514-520,559-565`: `Deserialize for VersionString`
   stops routing through the unwrapping `From<&str>`. Malformed
   persisted keys deserialize into the raw string **un-normalized** with
   one `log::warn!` (a lying key still resolves nothing — safe), or
   error properly where the context can refuse (serde `Error::custom`)
   — pick per call context: spine/oplog rows must **load** (warn), HTTP
   already 400s via per-field deserializers (keep). Keep the panicking
   `From<&str>` **only** for code literals; doc-comment it as such.
   Test: `a_malformed_persisted_version_key_loads_with_a_warning_not_a_panic`
   (serialize a `Media` with a hostile key, deserialize, assert no
   panic and the record's other versions still serve).
4. **S6.** `db/extract.rs:49-52`: read `MEDIA_HW_ENCODE` through
   `crate::var(…)`/`Conf::var(serve::SERVICE, …)` like every other knob,
   so `KURJI_MEDIA_HW_ENCODE` works; keep the bare name as the
   documented fallback (that's `Conf::var`'s rule already).
5. **R8 (comment half only).** Delete the stale rate-limit claim in
   `views.rs:477-503` (the policy decision itself is wave 6).

**Acceptance:** `agent check kurji` + full `agent test kurji` green;
the grep-audit above empty; new tests from items 2–3 green. This wave
changes **zero** behavior on the happy path — reviewers should be able
to read the diff as "same code, poison-proof, panic-free under guards".

---

## Wave 3 — the hot path becomes read-only; the conversion economy

The big one. Three agents, disjoint. The API contracts between them are
pinned here — implement against the contract, not each other.

**Pinned contracts (all three agents):**

- `DB::resolve_version_read(&self, _ref: &VersionReference) -> ReadResolved`
  and `DB::resolve_default_read(&self, id: MediaId) -> ReadResolved`,
  where
  `enum ReadResolved { Serve(PathBuf, /*meta*/ FileMeta), StandIn(PathBuf, /*eta*/ u64), NeedsBuild(VersionReference), NotFound }`
  — **never mutates, never touches redb**. (3a implements; 3b/3c call.)
- `DB::queue_build(&mut self, _ref: VersionReference)` — the only write
  escalation the serving paths use (wraps today's `queue`, keeps merge
  semantics). (3a implements.)
- **Hit recording** happens *outside* every DB guard:
  `pub struct HitLog(Arc<Mutex<HashSet<MediaId>>>)` handed out of `DB`
  at boot exactly like `task_wake` (`db/mod.rs:518-522` is the
  pattern); serving code calls `hits.mark(id)` after dropping guards;
  a flusher owned by 3a persists. In-memory `count`/`last_hit` bumps
  stay where they are (per-media lock, cheap). (3a implements the type
  + flusher; 3b/3c call `mark`.)
- `DB::del` **absorbs tree unfiling** (D8): after 3a, `del` removes the
  record's `tree/` names inside the same guarded mutation (its commit
  already rides the spine), and boot reconciles stragglers (one pass:
  tree entries whose blob resolves to no record and whose wing is
  `tree/` → removed, journaled). 3b deletes the door-side `unfile` call.

### Agent 3a — resolve/persist/evict/convert core

**Write set:** `slepau/kurji/src/db/def.rs`,
`slepau/kurji/src/db/mod.rs`, `slepau/kurji/src/db/task/` (all),
`slepau/kurji/src/db/probe.rs`, `slepau/kurji/src/db/version.rs`,
`slepau/kurji/src/serve.rs`.

**Spec:**
1. **P2/R5 (hit side).** `resolve_key` (`def.rs:1448-1468`) and the
   stand-in path (`def.rs:271-281`) stop calling `persist_media`. They
   bump `count`/`last_hit` in memory (per-media write lock) only; the
   caller marks the `HitLog`. New flusher service (spawned in
   `serve.rs` beside the conversion service): every 5 s **or** 256
   dirty ids, whichever first, and once at graceful shutdown + before
   any seal/checkpoint (hook where the sealer checkpoints — the
   LRU signal may lag durability by ≤ 5 s, which is acceptable and
   documented): drain the set, take `db.read()`, persist all dirty rows
   in **one** batch-lane redb txn. The multi-row batch write lands in
   kurji's own spine glue, `slepau/kurji/src/db/spine.rs` (in this
   agent's write set) — wave 1a's `common/spine` API is closed and
   already sufficient (one `begin_write`, N inserts, one commit,
   `Durability::None`, no barrier).
2. **P3.** `default_version_path` splits: `resolve_default_read`
   (pinned above) serves the 99% under the read guard;
   `ends.rs`/socket escalate to `db.wlock().queue_build(...)` only on
   `NeedsBuild`. Same for the explicit-version path (`version_path` →
   `resolve_version_read`). The old `&mut self` entry points shrink to
   the queueing half.

   > **Amendment (2026-09-21, from the cold grid's finding —
   > `docs/matrix.md`, "The cold grid's held connections").** The *wait*
   > half of P3 has one spelling now: `db/wait.rs::build_or_come_back`
   > owns the eta, the `build_eta > patience` decision, the queueing and
   > the caller's oneshot, and both `ends.rs`'s versioned path and
   > `attic::thumb` call it. `Wait::Viewer` is `media_get`'s rule,
   > unchanged; `Wait::Cell` is the thumb door's for an ask whose snapped
   > rung is below its default (`max` < 500 — the grids' `THUMB_SMALL`):
   > never hold, queue at viewer priority `10`, answer `202 + Retry-After`,
   > and the client's probe asks again. `media_get`'s waiting task now
   > rides the conversion service's mpsc (`AppState.task_tx`, through
   > `MediaGet`) instead of `db.wlock().queue(task)`, so a box on its way
   > down answers its waiters instead of holding them to the route
   > timeout. Measured before/after in the matrix entry: 300 cold 125
   > rungs, six-way, 0→300 first asks answered on the spot, p50 1929 ms →
   > 1 ms, 98.5 s → 83.0 s until all bytes (both build-bound).
3. **P1.** Replace `evict_over_budget`'s full-corpus planner scan:
   - `DB` keeps `conversion_bytes: u64`, updated in `record_version`,
     version delete, eviction, and boot load (assert equality against a
     full recount in tests only).
   - **Protection is decided at write time, not scan time**: a version
     row gains `policy: bool` on `VersionInfo` (set in `record_version`
     by consulting `INITIAL_VERSIONS`/`DEFAULT_VERSION` for the media's
     criteria once — they are static; serde: `#[serde(default)]`, old
     rows load `false` and a one-shot boot pass stamps them using the
     same static tables).
   - Eviction runs **debounced** (at most once per 30 s, and only when
     `conversion_bytes > budget`): collect `(last_hit, size, id, key)`
     of non-`policy`, non-original rows (O(total versions), no planner,
     no serde), sort ascending by `last_hit`, evict until under budget,
     delete files, batch all row updates into **one** non-durable txn +
     one barrier at the end (not per-row fsync, `def.rs:1095` dies).
   - Keep the `0 = no budget` short-circuit and its doc
     (`lib.rs:69-83`).
4. **P4.** The completion path (`task/mod.rs:292-316`): move
   `learn_phash_from_render` **into** `do_convert` (already on the
   blocking pool, and it just decoded/encoded the artifact anyway —
   P6's decode-once makes this free); completions accumulate and
   `record_version` persists per completion **batch** (drain all
   finished tasks, one durable commit/barrier for the batch, not one
   fsync each).
5. **P6.** `do_convert` (`task/convert.rs:50-61`): take `b3` + size
   from the record (`FileMeta` already on it) instead of re-hashing the
   original; `probe_path` gains a variant that returns the decoded
   image (`probe_with_image`) so `raster_pass` reuses it (decode once);
   gate `phash_of` on "record lacks a phash" (`phash_read` /existing),
   not unconditional; `finish` (`convert.rs:948-963`) keeps hashing its
   output (that name must be honest) but stops re-decoding it for a
   probe when the pass already knows dimensions/type — construct the
   output `FileMeta` from what the encoder just produced.
6. **R2 + D3 (fsync discipline).** `finish`: `sync_all` the `.part`
   before its rename (originals already do — `ends.rs:1070`,
   `ingest.rs:260-266`), and fsync the destination directory after
   any rename that creates a new name in `CACHE_FOLDER` **and** in the
   blob store (`blobs.rs` is 4a's file — so: 3a does the cache side in
   `convert.rs`... `convert.rs` is in `db/task/`, 3a's set; the blob
   side lands in wave 4a with the same helper). Add
   `common`-independent helper `fsync_dir(path)` in `db/task/convert.rs`
   local to 3a, promoted to a shared `db` util in 4a's rebase (note in
   code).
7. **P11.** `task_queue` gains a companion
   `queued: HashSet<VersionReference>` for O(1) merge; `Task` caches
   its parsed `Version` + weight at enqueue so `pick_task` stops
   parsing per candidate per fill loop.
8. **P12.** The probe sweep's per-record broadcast (`probe.rs:816`)
   scopes to the record's owners (`ResourceSender` supports user
   scoping — `common/src/socket.rs:311-335`).
9. **P13.** Broadcast ring 16 → 256 (`serve.rs:65`) — cheap insurance;
   lagged-skip stays the backstop.
10. **R7 (adoption).** Where kurji calls spine commits on acked
    mutations (del/patch), check the wave-1 `Result`: on failure, the
    handler answers 500 with a calm sentence ("Couldn't make that
    stick — nothing was lost, try again.") and the mutation is rolled
    back in memory (or re-applied from spine state at next boot —
    pick per site the one that keeps memory ⊆ disk; document each).
11. **R9.** `clean_parts` (`def.rs:1672-1693`): spare the sliced
    door's `*.part`/`*.off` pairs (they are named `ingest_<hex>.part` —
    match the pattern) so resumable uploads survive a reboot; sweep
    them only past `MEDIA_HISTORY_WINDOW_SECS`.

**Acceptance:**
- New: `a_cache_hit_never_writes_through` (resolve a built version
  twice; assert spine row bytes unchanged until the flusher runs; then
  one batched txn covers both), `eviction_is_debounced_and_never_asks_the_planner`
  (instrument: budget tiny, N conversions → ≤1 eviction pass, planner
  call-count zero during it — expose a test-only counter),
  `completion_batches_share_one_barrier`,
  `a_conversion_reuses_the_records_hash_and_decodes_once` (test-only
  decode counter in probe), `a_resumable_slice_survives_a_reboot`
  (boot `clean_parts` with a fresh `.part`+`.off`, assert kept).
- Existing green untouched: the demand-gate pair
  (`nothing_pre_warms_at_birth_boot_or_promotion`,
  `a_whole_home_ingest_mints_nothing_until_asked`),
  `queue_merges_by_reference`, all of `def::test::`, `task::`.
- P17 baselines not regressed (`--ignored` honesty benchmark within
  10%; boot-load seeding test within 10%).

### Agent 3b — the REST serving door

**Write set:** `slepau/kurji/src/ends.rs`.

**Spec:**
1. **P3 call-site**: `media_get`'s bare-URL branch
   (`ends.rs:114-121`) → `db.rlock().resolve_default_read(id)`;
   `NeedsBuild` escalates to `db.wlock().queue_build(...)` then waits
   as today. Explicit-version branch same via
   `resolve_version_read`. `hits.mark(id)` after guards drop.
2. **R3**: wrap `media_post`'s temp (`ends.rs:1036-1087`) in the
   existing `TempGuard` pattern (`ingest.rs:887-909` is the model —
   import or mirror it locally; do not move `ingest.rs`'s, it's not in
   this write set), disarmed after `blobs::land`/`settle` completes.
   Test: `an_aborted_upload_leaves_no_part_behind` (drop the body
   stream mid-flight, assert `MEDIA_FOLDER` has no `.part`).
3. **D2**: the web-door dedup join (`ends.rs:1117-1120`) checks
   `blobs::path(&b3).exists()` before discarding its verified temp; if
   the blob file is missing, land the temp (the bytes were just
   verified — this is the heal path the ingest doors already have).
   Test: `a_reupload_heals_a_record_whose_blob_went_missing`.
4. **D8**: delete the door-side `unfile` call (`ends.rs:594-604`) —
   3a's `del` owns it now (pinned contract).
5. **P15**: the X-Accel branch uses `VersionInfo.meta._type` for
   content-type and skips the open+sniff when the type is on the row
   (keep the sniff as fallback for rows that predate it). Keep the
   charset refusal exactly as is.

**Acceptance:** `agent test kurji ends::` green (22 existing + new);
`accel_uris_carry_the_fanout_subpath` untouched green; range/416 tests
untouched green.

### Agent 3c — the socket door and view paging

**Write set:** `slepau/kurji/src/socket.rs`,
`slepau/kurji/src/views.rs`, `slepau/kurji/src/db/views.rs`.

**Spec:**
1. **P2 (page side)**: `prewarm` calls (`socket.rs:124,228`) stop
   taking the global write lock: split into
   `db.rlock()` resolve pass (which versions are missing — read-only,
   via `resolve_version_read`) + one `db.wlock()` **only when** there
   is something to queue, queueing all of it in one hold; no
   `persist_media` from prewarm at all (the imminent GETs mark hits
   themselves — double-persisting was pure amplification).
2. **P5**: per-(socket, view) page cache: on `views/{id}/paged`,
   resolve membership once, keep the **sorted id list** + the lanli
   answer keyed by a generation counter; invalidate on the same
   resource pings that already tell clients to re-ask
   (`media` mutations bump a `views_gen` in `DB`; the cached list is
   dropped when its gen is stale — the ping machinery is already
   there, `common/src/socket.rs` resource pings). Page answers then: slice
   the cached id list, fetch that page's records under **one**
   `db.rlock()` (kill the per-id lock round trips,
   `socket.rs:187-190`), cursor by binary search not `skip_while`.
   lanli stays asked-before-lock; `order=closest`'s second round trip
   rides the same cache.
3. **P16**: `folder_members`/`subtract_folders_out`
   (`db/views.rs:2512-2558`) compute the owner's id set once per
   resolve (thread it through), and `views_list`/socket `views`
   (`views.rs:56`, `socket.rs:288`) mint starters under the write lock
   **only when missing** (fast read-path check first).
4. **S8 (server half)**: `Edge` gains
   `reason: Option<String>` (`db/views.rs:1892-1897`), populated on
   lanli failure exactly like the paged door's `reason`
   (`socket.rs:158-168` is the pattern); `views.rs:436-437` passes it
   through. (dacru's consumption is wave 5a; additive field, old
   clients ignore it.)

**Acceptance:** `agent test kurji views` (95 existing) green;
`the_socket_and_the_rest_door_agree_on_one_views_definition` green
untouched; new: `a_second_page_reuses_the_resolution_until_a_ping`,
`prewarm_never_holds_the_write_lock_for_built_versions` (test-only
lock-hold counter or structural assertion via API — the write lock
path only reachable when the read pass found missing versions),
`an_edge_that_cant_ask_says_why`.

---

## Wave 4 — trust boundary, fence, timeline

Three agents, disjoint.

### Agent 4a — possession, settle, fsync, batch sync

**Write set:** `slepau/kurji/src/ingest.rs`,
`slepau/kurji/src/attic.rs`, `slepau/kurji/src/db/blobs.rs`.

**Spec:**
1. **D1 — the policy decision is made, implement it**: kurji is a
   household box, but auth maintains real user separation and `spots`/
   the blob door already chose owner-scoping — so the unscoped gates
   close to match:
   - `attic::list/stat/lookup` rows include `blake3` **only** for
     entries whose `provenance == asker` or whose record the asker
     owns (mirror `spots`' scoping, `attic.rs:332`); the rows
     themselves still list (paths aren't the secret; the hash is the
     capability).
   - Cross-user claim-by-hash requires possession: when the shared
     tail (`ingest.rs:180-196`) would `add_owner` a user who is not
     already an owner, require the door to have **measured the bytes
     this request** (batch parts already stream them when not skipped;
     the skip fast-path at `ingest.rs:334-335` and slice's
     `ingest.rs:672-684` only skip for users already on the record) —
     i.e. the skip-unread optimization becomes owner-scoped, everyone
     else streams and is verified (dedup still means no second copy
     lands — `land_hashed` keeps the temp path exactly as today).
   - `have` (`ingest.rs:101-108`) answers "missing" for hashes whose
     records the asker doesn't own and whose bytes they didn't just
     prove — the door then streams them, which is the honest cost of
     joining. (The second-machine trick — same *user*, new box — is
     preserved: same owner, skip stays.)
   - Update the two blessing tests to the new contract
     (`reposting_after_landed_is_a_noop_and_heals_orphans` becomes
     owner-scoped; `reposting_is_idempotent_and_dedup_adds_owners`
     asserts the streamed-and-verified join). Add
     `a_hash_alone_is_not_a_key_to_someone_elses_bytes` (user B, bare
     hash, empty body → refused; with full honest body → owner).
   - **Document the household stance** in `docs/kurji.md` (wave 5c
     carries the doc edit; 4a leaves a `TODO(kurji-hardening: wave5c)`
     marker comment).
2. **D3**: after `land`/`land_hashed`/`settle`/`stage` create a new
   name, fsync the leaf directory (promote 3a's `fsync_dir` helper into
   `db/blobs.rs` and re-point 3a's local copy — one-line follow-up
   noted in the commit).
3. **D4**: `settle` (`blobs.rs:135-146`) stats `dest` unconditionally;
   a fresh land whose blob is missing logs loud (`error!`) and answers
   the door so `record_landed` can refuse with `LEFT_MEANWHILE` instead
   of indexing a record that points at nothing.
4. **D2 (detector half)**: boot gains an index→store verification
   pass. The check itself lives in this agent's set:
   `blobs.rs` grows
   `pub fn verify<'a>(hashes: impl Iterator<Item = &'a BlobHash>) -> Vec<BlobHash>`
   (stat per known blob, answer the missing). The one-line call site at
   boot (beside the orphan sweep, in `def.rs`/`serve.rs`) is outside
   this set — leave `TODO(kurji-hardening: wire blobs::verify at boot)`
   at the function and report it; the orchestrator wires the line as a
   follow-up commit (it lands after wave 3, so `def.rs` is quiet).
   Missing blobs: log per-hash + a `media_orphans`-style vreji row;
   records stay (they can heal via D2's re-upload path from 3b).
5. **P8**: parallelize the batch door's phase-2 `sync_data` across a
   small `spawn_blocking` fan (min(parts, 8) workers) —
   `ingest.rs:412-428`; the ordering promise ("no name before its
   bytes are durable") is per-part and preserved.
6. **D5 (pin the invariant)**: add
   `the_gc_grace_covers_the_history_window` — a test that fails if
   the sweep grace and oplog trim window ever read different knobs;
   fix the overstating comments (`lib.rs:39-44`, `def.rs:1843-1846`)
   to name the *actual* guard (undo's stat-and-refuse).

**Acceptance:** full `ingest::tests::` + `blobs::` + `attic` suites
green (updated where the contract changed — each updated test's
doc-comment explains the new stance); new tests above green.

### Agent 4b — the fence's two-phase honesty

**Write set:** `slepau/kurji/src/views.rs` (fence handler),
`slepau/kurji/src/db/views.rs` (fence plan/commit).

**Spec (S2):**
1. Views gain an **edit generation** (bumped on PATCH/DELETE and on
   membership-affecting writes); `fence_plan` returns it; `fence_commit`
   refuses a stale generation with a polite sentence ("The view moved
   while we were asking — try again.") — the told-then-commit gap
   closes to told-then-verify-commit.
2. On commit refusal after tolds were said: **unsay what can be
   unsaid** — lanli's `/correct` door exists (`lanli/src/serve.rs`
   routes it; kurji already knows the client) — send the inverse told;
   where no inverse exists, log loud with the view id and told text.
3. `out`/`unin`/`unout` ids validate ownership/existence at commit
   (drop silently-invalid ids from the write, report them in the
   answer's `refused` with a sentence).
4. Fence vectors get a cap (e.g. 4096 per side, refuse past it with a
   sentence) and idempotent de-dup on append (`db/views.rs:2929-2933`).

**Acceptance:** existing fence gates green untouched
(`a_drag_out_always_works_and_survives_a_resweep`,
`an_undated_drop_into_a_date_range_view_refuses_politely`); new:
`a_stale_fence_plan_refuses_instead_of_applying`,
`a_refused_commit_unsays_its_tolds`,
`fence_ids_that_arent_yours_dont_land`.

### Agent 4c — timeline economy

**Write set:** `slepau/kurji/src/timeline.rs`,
`slepau/kurji/src/db/taken.rs`.

**Spec (P7, P9-partial):** `undated_count` computed only when the
response actually renders it (or served from a per-owner counter
maintained beside `by_taken` — `taken.rs` already maintains per-owner
state on `set_taken`; pick the counter if the maintenance points are
exactly `set_taken`/add/del, else compute-on-demand for undated mode
only); `timeline.rs:144` → `sort_by_cached_key`. `owners_of`'s callers
in `taken.rs` (`taken.rs:156-174`) switch to the wave-0 `owner_ids`
index for membership tests (O(log n)) — the `def.rs` internals of
`is_owner` belong to 3a/0a and are already landed by now; this agent
only consumes.

**Acceptance:** `agent test kurji timeline` + `taken::` green; dated
paging still index-backed (existing tests).

---

## Wave 5 — cross-crate seams

Three agents, disjoint (different crates/trees).

### Agent 5a — the client core and the mount

**Write set:** `client/src/counter.rs`, `dacru/src/kurji.rs`.

**Spec:**
1. **S1**: client `Shape` gains the server's own wire tolerance — a
   `ShapeWire`-style fallback (mirror `db/views.rs:952-971`): unknown
   strings (including `"tree"` until the mount renders it, and
   `"unknown"`) parse as `Shape::Unknown` and **degrade to flat** in
   `group_key`/`librarian_text` (`dacru/src/kurji.rs:1649` — degrade,
   never EIO). Additionally parse the views list **per element**
   (`counter.rs:399-402` → `Vec<serde_json::Value>` then per-item
   `from_value`, dropping only unreadable items with one warn) so one
   hostile view can never take the tier down.
2. **S3 (mount half)**: `by-kind` buckets (`dacru/src/kurji.rs:
   1653-1661`) adopt the 8-kind facet — the mapping is
   `smuni::rules::kind_of_parts`-derived and already rides the wire on
   facts rows as `kind`; use the record's own kind word where present
   instead of re-deriving from mime prefixes; keep `ungrouped/` as the
   degrade and **add the missing test pin** for it (the seams audit
   found no test on the `ungrouped/` degrade).
3. **S8 (mount half)**: `.status` renders the edge's `reason` when the
   paged answer carried one (field landed in 3c; additive).

**Acceptance:** `agent test client` + dacru's views-tier tests green
(`datetime_names_are_fact_derived_and_collide_with_a_plain_number`
etc.); new: `an_unknown_layout_renders_flat_never_eio`,
`one_unreadable_view_doesnt_take_the_list_down`,
`kind_buckets_speak_the_eight_words`,
`an_unshaped_group_lands_in_ungrouped`.

### Agent 5b — the web app's layout parity

**Write set:** `web/apps/kurji/views.js` (and its test file if present).

**Spec (S3 web half):** `sections_of` (`views.js:734-736`) learns
`by-kind` (8 words, same facet the wire's `kind` field carries) and
`group-by-<label>`/`by-person` (sections from the lanli answer where
present, `ungrouped` bucket where not — the same degrade the mount
does). Where a grouping genuinely can't render on the web yet, it
renders flat **with a one-line notice** (the honesty rule: degrade
visibly, never silently). `SHAPES` (`views.js:462-476`) keeps offering
only what at least one surface renders — `tree` stays offered only
because the mount is the renderer for it; note that in the option's
title text.

**Acceptance:** user's watch builds it; `yarn test` in `web/` green
(extend view tests if the file exists; else DOM-less unit of
`sections_of`).

### Agent 5c — the paper trail

**Write set:** `docs/kurji.md`, `docs/dacru.md`,
`slepau/kurji/src/db/meta.rs` (comment only),
`slepau/talebox/tests/it/config_audit.rs` (one pin, see below).

**Spec:**
- **S5**: resolve the `_2` vs "hash tiebreak" contradiction in favor of
  built behavior (`_2`,`_3`… — cite the dacru test).
- **P10**: correct the "300k ≈ 40 MB" memory claim with the modeled
  reality (~200–400 MB + sealer export) and a pointer to the parked
  P10 item (wave 6).
- **S4**: annotate seam 2's gate honestly ("the folder view is proven
  through both doors; the meaning view through the REST door plus the
  down-lanli socket test") — or leave as-is if wave 6 widens the test
  instead; coordinate with the wave 6 decision, default: annotate.
- **S7**: add old literal `/media/<id>` note-body URLs to seam 5's
  casualty list.
- **D1**: write the household stance paragraph the 4a marker points at
  (possession-scoped joins, provenance-scoped hash exposure).
- **D7**: fix `meta.rs:73-74`'s stale quint claim.
- **S9 (XACCEL residual)**: document the `/_media/` coupling
  (renderer hardcodes it; a divergent `MEDIA_XACCEL` value is the one
  remaining silent-404 path), and pin it: extend `config_audit.rs`
  with a test asserting the shipped configs either leave `MEDIA_XACCEL`
  unset or set exactly `/_media/`.
- **S8/S3**: sync `docs/kurji.md`'s honesty-line table (L219) and the
  "Two renderers, one spec" section with what wave 3c/5a/5b built.
- Fold a short "hardened 2026-09" note into `docs/kurji.md`'s status
  header pointing here.

**Acceptance:** `agent test talebox config_audit::` green; docs read
true against the landed code (spot-check the cited tests exist).

---

## Wave 6 — triage the parked items, then prove the whole

One closing agent (or the orchestrator), after all waves.

**Decisions to make with the user (each has its analysis above, none
blocks the waves):**
- **R8**: per-IP rate limiting for kurji's write doors (`serve.rs`) —
  auth/chunk have it; kurji's gallery bursts argue for the relaxed
  tier. Decide + implement or explicitly decline in `docs/kurji.md`.
- **P10 (sealer)**: slimming `VersionInfo.meta`, boxing `Probe`,
  streaming the sealer base (`common/src/spine/seal.rs`) — cross-slepau
  blast radius, own effort.
- **D6**: content-keyed cache artifacts (`(b3, version)` naming) —
  survives record churn but invalidates every warm cache on migration;
  park unless churn shows up in vreji rows.
- **S4**: widen seam 2's gate test to cross the meaning view through
  both doors (a fake-lanli fixture exists in `socket.rs` tests).
- **S9 (chunk half)**: a mis-wired chunk box loses delete-safety with
  one boot warn (`chunk/src/claims.rs:167-172`) — consider a status
  row; chunk's write set, own commit.
- **Sharing overlay** (`docs/kurji.md` L935-942): design-only today,
  stays parked; not this effort.

### Definition of done

1. `nu -c 'source scripts/source.nu; agent check'` — whole workspace,
   clean.
2. `agent fmt` clean.
3. `agent test kurji` (full crate), `agent test common`,
   `agent test client`, `agent test dacru` — green.
4. `nu -c 'source scripts/source.nu; test matrix'` (~11 s) — green
   (the client core rides real chunk doors there; wave 5a touches it).
5. `cargo test -p talebox` via
   `nu -c 'source scripts/source.nu; agent test talebox'` (~45 s) —
   green (config_audit, first_boot, the integration binary).
6. The two `--ignored` baselines within 10% of P17's numbers.
7. Real-box smoke by the user (the only honest test of I1): `dev up`,
   open the room on the 263k box — places load without a 408, the box
   answers other doors while loading, thumbs serve during a conversion
   wave.
8. `test e2e` / `test fed` / `test app`: **not run** — nothing here
   touches federation, placement, or the shell's offline seams. If a
   reviewer believes otherwise for a specific diff, say why first
   (AGENTS.md rule) and prefer `test fed --m1`.

### Tracking

| wave | agent | items | write set (top level) | done |
|------|-------|-------|----------------------|------|
| 0 | 0a | I1 server | kurji: tree/facts_mine/views(db)/def/mod/views.rs, docs/room.md | ☑ |
| 0 | 0b | I1 client | web/apps/kurji/snapshot.* | ☑ |
| 1 | 1a | R1-infra, R7 | common/utils, common/spine | ☑ |
| 2 | 2a | R1-sites, R4, R6, S6, R8-comment | kurji-wide (solo) | ☑ |
| 3 | 3a | P1 P2 P3 P4 P6 P11 P12 P13 R2 R5 R7-adopt R9 D8-core | kurji: def/mod/task/probe/version/serve/spine(db) | ☑ |
| 3 | 3b | P3-site R3 D2-heal D8-site P15 | kurji: ends.rs | ☑ |
| 3 | 3c | P2-page P5 P16 S8-server | kurji: socket/views/views(db) | ☑ |
| 4 | 4a | D1 D2-detect D3 D4 D5 P8 | kurji: ingest/attic/blobs | ☐☑ |
| 4 | 4b | S2 | kurji: views/views(db) | ☐☑ |
| 4 | 4c | P7 P9 | kurji: timeline/taken | ☑ |
| 5 | 5a | S1 S3-mount S8-mount | client/counter, dacru/kurji | ☐☑ |
| 5 | 5b | S3-web | web/apps/kurji/views.js | ☐☑ |
| 5 | 5c | S5 S7 D1-doc D7 P10-doc S4-doc S9-pin | docs, meta.rs comment, config_audit | ☐☑ |
| 6 | 6a/6b | R8 P10 D6 S4 S9-chunk + DoD | decided per item | ☑ |
