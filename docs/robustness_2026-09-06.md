# Robustness 2026-09-06 — the whole-stack review, distilled for the next agent

> **Status: review 2026-09-06; Phases 0–4 and §6's suite repairs
> landed 2026-09-07** (§4's tables
> mark each row, §3's entries carry their commit and test); swept
> 2026-09-26 at `c79826f0`, with the LANLI rows' retired code and `conn/`'s
> split corrected in a second 2026-09-26 pass. Produced 2026-09-06 at
> commit `e887d5d3` by eight parallel deep-dives (pool, client, dacru,
> federation/wire/spine, auth+chunk+socket loop, kurji, the small services,
> web). `samn` and `zarci` were excluded (not built out). Every finding below
> was grounded in file+line evidence at the pinned commit and the three most
> consequential were re-verified by hand; **line numbers will drift — grep the
> quoted code, not the number.**

This doc is the handoff: the map of every mechanic, the systemic bug classes,
the full findings ledger, and a phased plan that pushes Talebox toward robust
and future-proof. It folds in what `docs/promises.toml` already knew (promise
5's hole, promise 17's cross-box gap) and what it didn't.

The one-sentence verdict for the whole stack: **the individual mechanisms are
unusually well-reasoned — the brittleness lives at the seams**: process
boundaries (CLI beside daemon, keys on disk, boot), error-taxonomy boundaries
(transient vs final, absent vs unreadable), and lock/await gaps
(check-then-act). The three most dangerous single findings are CLIENT-1
(reunion conflict copies never re-home — the "never lose a write" promise has
an untested hole on its production path), DACRU-1 (a stale token turns a
journaled offline queue into silent deletion), and CHUNK-1/2 (ordinary lock
contention can poison or deadlock the whole notes service).

---

## 0. How to work this doc

- **Red first, fix second, commit per seam.** For every finding you take on:
  write the failing test named in its "Red test" line, watch it fail, fix,
  commit test+fix together. These are *known* bugs being pinned — the blind
  rule (AGENTS.md) applies to hunting, not to regression tests.
- **Validation ladder** (AGENTS.md, cost-ordered): `agent check <crate>` →
  `cargo test -p <crate>` → `cargo test -p talebox --test it <module>::` →
  `test matrix` (~11 s). **Do not run `test fed`/`test e2e`** except as the
  final gate on Phase 4's federation items — say why first.
- **Severity classes** used below: `[DATA]` loses bytes or acked writes,
  `[DEATH]` kills/wedges a service or mount, `[SEC]` trust-boundary breach,
  `[LIE]` the UI/status tells the user something false, `[DEBT]` structural
  future-proofing. Each finding also carries high/med/low likelihood×blast.
- **Coordinate with the tavla rewrite.** `e887d5d3` is literally "baseline
  before the sync rewrite — the contract lands in `docs/tavla_sync.md`".
  Fold TAVLA-1..4 into that rewrite's contract instead of patching twice.
- **Don't "fix" the deliberate tradeoffs.** §3 ends each subsystem with its
  *ugly-but-fine* list. Those are named so nobody burns tokens on them.
- **When a fix changes a promise's shape, update `docs/promises.toml`** —
  a named `pending` absence is house style; a silently weakened promise is
  the bug that file exists to prevent. Several findings below should land
  there immediately as pendings (marked ⚑).

---

## 1. The map — every mechanic, where it lives, its health

### 1.1 Storage & sync core (the crates that hold the data)

| Crate | Mechanic | Key files | Health |
|---|---|---|---|
| `pool/` | Sealed content-addressed store: blobs + signed per-dataset **heads** (snapshots), family-key **seal**, **escrow** (recovery kit), **exit hatch** (plain-file export), **release channels** (self-update artifacts), scrub/GC/heal | `lib.rs` (GC/heal), `store.rs` (blob fanout, `persist()` = write→fsync→rename→fsync-dir), `head.rs` (heads, high-water, enrollment), `seal.rs` (family key), `escrow.rs`, `exit.rs`, `release.rs` (channels + updater boots), `scrub.rs`, `tree.rs`, `chunker.rs`, `cli.rs` | **A−.** The most disciplined crate in the repo; correct fsync core, enforced error taxonomy, design-doc comments. Brittle exactly where in-process reasoning ends: key files at the process boundary (POOL-1), a second process on one pool (POOL-3), and the strict-GC/promiscuous-head-acceptance asymmetry (POOL-2). |
| `client/` | The device-side core every consumer shares: **conn** (one socket home: session state machine, drain, union legs, uploads, renewal), **journal** (fsync'd oplog: append+`sync_data`, atomic compaction, torn-line-tolerant replay), **cache**, **demote/union** (conflict-copy planning: promise 6), **blobs** (pin/evict), **pocket**, **secret** (device key/token) | `conn/` (a directory since `c71c364a`, split by seam: `session.rs`, `dial.rs`, `http.rs`, `mod.rs`, `renew.rs`, `pocket.rs` — 4,019 lines plus 2,170 of tests, still large but *coherent*: one session machine, per-connect flags), `journal.rs`, `demote.rs`, `union.rs`, `cache.rs`, `blobs.rs`, `pocket.rs`, `secret.rs`, `canon.rs` (HTTP door for tree ops), `proto.rs` | **A−.** High-craft durability ordering and pure/testable splits. One genuine hole in its hardest property (CLIENT-1: Fresh re-home dead on the production path) plus small durability inconsistencies (secret writes, pins). |
| `dacru/` | The filesystem door: FUSE mount of chunk (**world** = drafts/buffers, **canon** = tree room, session-stable inodes, incumbency naming, frozen-stem, atomic-save dance), plus **ingest/adopt/watch** batch pipelines and **sync** (server pings → local view) | `fs.rs` (FUSE dispatch), `world.rs`, `canon.rs`, `sync.rs`, `ingest.rs`, `adopt.rs`, `watch.rs`, `tree.rs`, `names.rs`, `naming.rs`, `note.rs`, `main.rs` | **B.** Invariants on paper are excellent and well tested (names/title/adopt solid). Two structural faults: the wire's 4xx taxonomy inverts the journal's promise (DACRU-1), and blocking, deadline-free network I/O on the single FUSE dispatch thread (DACRU-2/3). |

### 1.2 Services (slepau)

| Service | Mechanic | Key files | Health |
|---|---|---|---|
| `auth` | Identity: PASETO v4 mint/verify, sessions, roles/claims, invites, revocation watermarks, blacklist | `ends/mod.rs` (mint), `validate/mod.rs` (authenticate middleware), `db/modify.rs` (claims), `revoke.rs`, `user/blacklist.rs`, `serve.rs` | **A−.** Defense-in-depth is real (token bit *and* live DB role; admin endpoints re-check the DB). Two holes: free-form claims reach an `unwrap` in every service's middleware (AUTH-1), and boot clobbers gossip-merged revocations on non-pen boxes (AUTH-2). |
| `chunk` | The notes graph: per-chunk `RwLock`s in a parent/child graph, views, diffs, journaled fast-forward, brotli socket replies | `socket.rs` (2763 — resource dispatch), `db/def.rs`, `db/dbchunk.rs` (props memo, invalidate), `ends.rs`, `format.rs` | **C+.** The weakest locking model in the repo: hand-rolled recursive per-chunk locks navigated in both directions, `unwrap()` discipline everywhere, view-building outside the DB guard. Three findings share one root (CHUNK-1/2/4); fix the model, not the instances. |
| `kurji` | Ingest→probe→plan→convert pipeline: dedup by blake3, planner (normalize→quantize→tighten), converter pool (ffmpeg + PATH-discovered tools, wall-clock kills), attic/librarian storage, X-Accel serving | `db/def.rs` (⅓ tests), `db/plan.rs` (genuinely clean), `db/task/convert.rs`, `tool.rs`, `attic.rs`, `librarian.rs`, `ingest.rs`, `ends.rs`, `serve.rs` | **B+.** Planner and tool harness are solid (no zombie path found; X-Accel traversal-proof). One data-destroying race (MEDIA-1: dedup TOCTOU + delete), boot-vs-service races, unbounded aggregate decode memory. |
| `vreji` | Time-series activity log on Sonnerie + the **safety screen** (promise 15) | `safety.rs` (pure `read(db, now)`, injected clock, gaps = amber, 110 tests), `fed.rs`, `ends.rs`; writer in `common/src/vreji.rs` | **A−.** The most defensive service; flaws are performance-shaped, not correctness-shaped (VREJI-1: `/safety` does O(everything) inline). |
| `tavla` | LLM proxy: turn registry (one answer per conversation), streaming, markdown conversations on disk | `proxy.rs`, `turns.rs`, `config.rs`, `ends.rs`, `conversation/` | **C — under rewrite.** Excellent turn-replay design undermined at every lifecycle edge: no timeouts, no drop-guard, no reaper, one auth hole (TAVLA-1..4). **Fold into `docs/tavla_sync.md`'s rewrite.** |
| `lanli` | Pass/sweep/judge (model-driven review) | `pass.rs` (half tests), `sweep.rs`, `judge.rs`, `db/` | **A−.** Impressively disciplined: budgets + backoff on every model door, locks never held across awaits, atomic saves before replies. Copy its wire hygiene into tavla. |
| `progra`, `lasna` | Program store; tunnel daemon | — | **Fine.** progra: idempotent blake3 push, 200 MB RAM bodies behind login (known). lasna: constant-time compares, capped handshakes, one 8 KiB header peek (fine behind nginx). |
| `talebox` | The one binary: first-boot ceremony, placement **doc**, spine, updater, fed node/transport, CLI | `first_boot.rs`, `doc.rs`, `update.rs`, `fed/node.rs`, `fed/transport.rs`, `fed/join.rs`, `fed/gate.rs`, `spine.rs` | See §1.3 — the federation seams live here. |

### 1.3 Coordination layer (`common/`)

| Module | Mechanic | Health |
|---|---|---|
| `socket.rs` | The shared ws server loop: request/reply ids, resource pings, `users`/`close_for_users` scoping, 20 s ping | Clean and message-level-tested, but **both liveness assumptions are false under load**: the validity timer starves on a chatty socket, and `Lagged` can drop a revocation close (SOCK-1). |
| `federation.rs` + `federation/doc_source.rs` | The placement doc: epochs, signatures, accept/adopt | `DocSource` fails *closed* on bad bytes (keep the doc in force) — the reference behavior. `serve.rs`'s boot path took the other philosophy (FED-2). Accept/sign has no cross-call serialization (FED-9). |
| `wire.rs`, `node.rs`, `gossip.rs` | Beacons, fanout, doc push, revocation gossip | Beacon identity is self-declared (FED-5); 4 KiB doc ceiling silently kills propagation at ~10-12 nodes (FED-7); watermark counter is a file mtime (FED-10). |
| `spine/` (`boot.rs`, `seal.rs`) | Service boot ladder + sealed envelope | No inner version fence; unparseable envelope falls through to *empty default* and reseals over the head — the doc-comment's `# Panics` promise is not what the code does (FED-8). |
| `fenced.rs`, `stage.rs` | The write fence and the stage (partition authorship, promise 7) | Fence is airtight **per process**; the "no window" claim in its module doc is false across processes (FED-4). `me=""` fails closed — good. |
| `init/` (`save_db`, backup) | Atomic save (tmp+rename), backup cadence | `save_db` is the atomic-write reference the rest of the repo should copy (tavla didn't). `common/src/init/backup.rs:582` logs GC failure and carries on — the swallow that makes POOL-2 silent. |
| `vreji.rs`, `sonnerie.rs` | The logging client every service uses | Sound: fire-and-forget unbounded mpsc → one batching writer; failures logged and dropped. Two smells: blocking commits on a runtime worker; `record_json` can panic on a foreign schema (`common/src/sonnerie.rs:87`). |

### 1.4 Web (`web/`, `app/`)

| Piece | Mechanic | Health |
|---|---|---|
| `web/common/stores/socket.ts` | `SocketDB`: subscription count *is* the connection lifecycle; request/reply ids; reconnect + re-request | Lifecycle inversion is genuinely good. Zombie writes (WEB-2), no 401 discrimination (WEB-4), `request_on:false` never healed on reconnect (WEB-5). |
| `web/apps/talebox/shell.js` + `islands.js` | The shell: one chrome root + per-island roots swapped in `show()` | One unguarded `await import()` on the hottest path (WEB-3). navigate() discipline: **0 live violations** — but enforcement is comments only (WEB-7). |
| `web/common/utils/honesty.ts`, `Status.svelte` | Promise 12: pending wears the grey check | Every status surface was retired in favor of the shell chrome, and the chrome mutes itself in a plain browser (WEB-1). |
| `web/apps/chunk/pages/Edit.svelte` | The editor autosave | Reverts the textarea to the last server value on *transient* failures — destroys typing in the browser door (WEB-6 / DATA). |
| `app/` (Tauri) | The shipped shell | Handles expired sessions correctly (`signed_out` + redirect-loop break) — the reference for WEB-4. Verify anything routing/storage-shaped under `app stack --bundled`, never `cargo tauri dev`. |

---

## 2. The ten patterns — fix the class, not the instance

Every finding in §3 is an instance of one of these. When fixing one instance,
grep for its siblings; when reviewing new code, reject the pattern.

**P1 — Unreadable collapses into absent, then fails open.** A read error
becomes `None`/default, and the caller mints/boots-empty/skips-the-fence.
Instances: POOL-1 (`read_key` → mint over the family key), `escrow.rs:326`
(`if let Ok(existing)` skips the overwrite guard), `release.rs:167-193`
(RootKey), FED-2 (corrupt doc at boot → `Fence::solo`), FED-8 (spine boot
ladder → empty default), AUTH-2 (`revoke.rs:74-77` missing file = nothing
revoked), `release.rs:1349` (`Boots::read` reset erases `poisoned`).
**Copy instead:** `pool/src/head.rs:776-785` (`high_water` refuses on read error, with
the comment explaining why) and `federation/doc_source.rs:110-117` (bad bytes
keep the doc already in force).

**P2 — Transient is classified as final (the 4xx taxonomy).** Instances:
DACRU-1 (`client/src/canon.rs:77` — `status < 500` ⇒ `Refused`, so 401/408/429
drop journaled writes), WEB-6 (editor revert on timeout), WEB-2 (queue vs
reply-timeout disagree about one write's fate).
**Copy instead:** `client/src/conn/http.rs`'s `Posted::from_http` carves out
401/408/429 as retry-later.

**P3 — Check-then-act across an await or lock gap.** Instances: MEDIA-1
(`get_by_hash` → seconds of awaits → `add`), CHUNK-3 (base hash checked under
read lock, applied under a later write lock), LANLI-1 (accept precheck vs
flip — retired, §3.7), FED-9 (`Fed::accept`/`sign`: two approvals both sign
epoch N+1), CHUNK-4 (cycle check by `Arc::ptr_eq` defeated by Arc
replacement), POOL-8 (stat-then-delete vs dedup-touch).
**Fix shape:** re-validate inside the critical section, or make the insert
itself the check (entry API / compare-and-swap).

**P4 — One process assumed where two are supported.** The CLI beside the
daemon is a first-class workflow (`store.rs:20-23`, `spine.rs:172`), but:
POOL-3 (head write lock is an in-process `Mutex`; **fixed** `.part` names in
`store.rs:231` and `federation.rs:827` are shared by both writers), FED-4
(CLI `checkout` fences the CLI process; the daemon reloads at the next beacon,
≤20 s later), POOL-7 (HealLedger whole-file RMW).
**Fix shape:** `flock` on the pool dir (new workspace dep — justify it), and
unique temp names (`.part.<pid>`), everywhere both processes write.

**P5 — `unwrap()` under a shared lock ⇒ poison cascade.** One panic under
`db.write()` and every subsequent `lock().unwrap()` panics forever.
Instances: CHUNK-1 (`def.rs:563` `try_write().unwrap()`), `def.rs:264`
(`del_chunk`'s `set_chunk(...).unwrap()`), CHUNK-4 (`link_all().unwrap()` at
boot), AUTH-1 (`UserClaims::from` unwrap inside every service's middleware),
`wire.rs:659` (`broadcast_ping_from` on a poisonable lock), LANLI-2 (its
named `derive` retired, §3.7).
**Fix shape:** contention is an event, not a bug — retry/queue on
`WouldBlock`; treat poisoning as recoverable (`into_inner()` at a chosen
boundary) or make the panic impossible.

**P6 — The ack outruns durability.** Instances: DACRU-3 (fsync acked while
the write sits in an unbounded in-memory channel; a dead syncer black-holes
saves silently), FED-4b (web flip's `push_doc` is fire-and-forget on a lossy
broadcast), SOCK-1 (`Lagged` skips a `close_for_users`), DACRU-6 (watch
writes its manifest *before* the send, then never retries on a quiet folder).

**P7 — No deadline on the wire.** Instances: TAVLA-3 (upstream client has
zero timeouts), DACRU-2 (`conn::get_raw` has connect timeout but none on
`read_to_end`, under a single-threaded FUSE dispatch), FED-6 (transport
`send().await` with no write deadline, no keepalive; the zombie holds the
`Links` slot so the recovered peer's fresh dial is refused).
**Copy instead:** lanli (`pass.rs:78-93`, `sweep.rs:489-493`): connect+request
timeouts, wake probe, doubling backoff.

**P8 — Unbounded buffering.** Instances: TAVLA-1b (`to_bytes(_, usize::MAX)`
unauthenticated), DACRU-4 (dirty buffers unmetered by the quota; `offset+len`
arithmetic can abort the process on a sparse write or `truncate -s 1T`),
MEDIA-3 (16 concurrent ~2 GB raster decodes), VREJI-2 (response cache never
evicts), CLIENT-2 (drain fires the whole queue before reading one reply —
write-write wedge at reunion scale), progra's 200 MB bodies (known, fine).

**P9 — Tests assert a proxy, not the promise.** Instances: promise 5's test
asserts `file.is_file()` — true of the *wrong* key (`join_ceremony.rs:516`);
`tests_release.rs:1225` "stranger's carrier head" reuses the *real* manifest,
so it never exercises the junk-manifest path that wedges GC; CLIENT-1's Fresh
path is proven only via `execute()` on an *empty* log — not the production
`drain()` on a populated one; `ever_opened` (`socket.ts:125`) is computed and
read by nothing. See §6.

**P10 — Prose outruns code.** Load-bearing claims that live only in comments:
`fenced.rs` "no window" (false across processes), `spine/boot.rs:25-28`
`# Panics` (code boots empty instead), pool `TO_FIX.md` #8 "readers skip them"
(GC's mark doesn't), `auth/fed.rs:1179-1184` `keys_for` "over the enrolled
channel — the wire this box is on" (the wire has no key message), `blobs.rs:16`
"pinned is never evicted" (pins don't survive restart), `release.rs:1544-1550`
"corrects itself" (the retry is `Refused`). When fixing, fix the sentence or
the code — never leave them disagreeing.

---

## 3. The findings ledger

Every finding below was closed and marked in §4's tables, except the two
rows that carry a named residual (LANLI-1/2) — those have no §4 row by
design, and the code they named has since retired (swept 2026-09-26; see
the rows).
The per-finding prose (evidence → scenario → fix shape → red test) was
trimmed to these tables in the 2026-09-16 sweep, landed 2026-09-21; the
ids are stable and are cited from
code — `CHUNK-1/2/4` from `slepau/chunk/src/db/graph.rs` and
`slepau/chunk/src/db/tests_graph.rs`, `TAVLA-1/2` from
`slepau/talebox/tests/it/tavla_blind.rs`. Each row carries the closing commit
and where the outcome lives; the named residuals under a table are the parts
the fix did not close.

### 3.1 pool/

| ID | Verdict | Commit | Pin / outcome |
|---|---|---|---|
| **POOL-1** [DATA · high] | A read error no longer mints: only `NotFound` is `None`, `open_at` refuses to mint over any blob or head on disk, and escrow's overwrite guard errors on an unreadable file | `6a820e49` | `tests.rs::an_unreadable_key_is_never_minted_over`, `::a_pool_with_history_never_mints_a_key`, `tests_escrow.rs::an_unreadable_live_key_is_still_guarded`; boot lands in `common::init::pool`'s "will serve, but not seal" |
| **POOL-2** [DEATH · high] | GC tolerates a channel head it cannot resolve (skips, warns, counts `GcResult::unresolvable`); owner heads stay strict; the clock and freshness gate read owner datasets only; `take_head` refuses `Junk` | `273608fe` | `tests_release.rs::a_junk_carrier_head_never_freezes_gc`, `::a_carrier_heads_clock_never_moves_the_freshness_gate`, `::an_unresolvable_carrier_head_is_forgotten_after_the_grace_window`, `::a_strangers_carrier_head_cannot_wedge_the_channel`, `::a_carried_channel_head_is_vetted_before_it_lands`. Deviation: a manifest that never arrived lands as `Pending` (it is itself the want), not refused |
| **POOL-3** [DATA · med-high] | `store::DirLock` (exclusive `rustix` flock, D4) around head writes, `<name>.<pid>-<n>.part` temp names, and an unparseable `high.json` rebuilt from the newest believable head | `4a880460` | `tests.rs::pools_over_one_folder_never_both_accept_the_same_seq`, `::a_torn_high_water_heals_from_the_newest_believable_head`, `::an_atomic_write_is_never_torn_by_a_second_writer` |
| **POOL-4** [DEATH · med] | One journaled flip (`<binary>.flip.json`) that `Updater::heal()` re-enters from any point; promote keeps the running binary in front at every instant; an unreadable journal is an error, not "nothing in progress" | `392acfd8`; boot re-exec `abf2bee0`, vreji record `2416621f` | `Updater::interrupted_after(step)` cells and `slepau/talebox/tests/it/release.rs`'s `POOL_FLIP_CRASH_AFTER` boots. Honest: the old code had no steps to go red against — the pool-level tests exercise the new machine only |
| **POOL-5** [DATA · med] | The first unbelievable owner head gates every deletion in its dataset (`GcSkipped::UnbelievableHead`); `<pool>/enrolled.json` stops enrollment from retroactively unbelieving history; `report_gc` warns and writes `pool_gc_frozen` | `7794fd13` | `tests.rs::a_flipped_byte_in_a_mid_history_head_freezes_the_sweep`, `::an_unenrolled_nodes_history_still_stands` |
| **POOL-6** [SEC/DEATH · low-med] | `tree::walk` uses `symlink_metadata` and skips links (and fifos, sockets, devices) rather than a prefix check, which does not stop `loop -> ..` | `7794fd13` | `tests_exit.rs::a_folder_walk_follows_neither_a_cycle_nor_an_escape` |
| **POOL-7** [DEBT · low] | `Boots::read` is fallible (fresh only on `NotFound`), every updater entry takes a `DirLock`, the heal ledger folds under the pool lock; the lenient `Updater::boots()` is deleted | `7794fd13` | `tests_release.rs::a_torn_boot_state_never_makes_a_poisoned_build_stageable`, `::two_updaters_over_one_folder_never_both_flip`, `tests_place.rs::two_heal_passes_finishing_together_lose_no_sighting` |
| **POOL-8** [DATA · low] | The dedup-touch and `Store::delete_if_abandoned` both take a `DirLock` on `blobs/` — its own lock, so a seal's touches never queue behind a head write | `7794fd13` | `tests.rs::a_touch_between_the_sweeps_look_and_its_delete_keeps_the_blob`; POOL-3's cosmetic tail rode along (`sweep_partials_in` reaps `.part`s under `blobs/` and `heads/`) |

**Named tradeoffs (don't re-litigate):** the 5 `expect`s are provably
unreachable; poisoned-lock handling fails safe on the paths traced;
`now_secs`'s expect; `draw`'s `-inf` corner (documented).

### 3.2 client/

| ID | Verdict | Commit | Pin / outcome |
|---|---|---|---|
| **CLIENT-1** [DATA · high] | `Log::push_op`'s already-present branch replaces the whole entry in place (resource and base too) — the op id is the write's identity | `f594b00f` | `client/src/journal/tests.rs::a_note_the_owner_never_heard_of_is_re_homed_in_the_log_it_drains_from`, `::a_create_whose_id_the_owner_took_is_re_homed_in_the_log_too` (§6 item 3) |
| **CLIENT-8** [DATA · med] | `Journal::drain` acks `covers[1..]` of every `FastForward`/`ConflictCopy` step as `Outcome::Dropped` — the content landed under the head's op, not its own | `d4b73fcc` | `client/src/journal/tests.rs::a_runs_drafts_leave_the_queue_when_its_head_drains` |
| **CLIENT-2** [DEATH · med] | The drain is a sliding window: `DRAIN_WINDOW = 32` unanswered writes, then the session reads replies, one send freed per answer | `a3e7450a` | `conn::tests::a_reunion_of_a_few_hundred_notes_drains_through_a_narrow_wire` (`--features conn`) |
| **CLIENT-3** [DEBT · med-low] | The cap is applied during replay through the same `trim_tail` the live log uses; no new record kind, nothing changes on disk | `6fde1547` | `journal/tests.rs::the_tail_stays_bounded_across_a_reopen_and_what_was_let_go_never_goes_again` |
| **CLIENT-4** [LIE · low] | The renewal's reply channel lives in `run`, above the reconnect loop, and `Renewal` grew an `awaiting()` bit so a session never mistakes a live renewal for a signed-out user | `cb022f2c` | `conn::tests::a_renewal_answered_after_its_session_died_is_the_next_sessions`. Gate note: `agent test client` runs without the `conn` feature |
| **CLIENT-5** [DEBT · low] | Pins persist in a `pins` sidecar beside the fanout (tmp+rename, removed when empty); the module doc now matches | `36aee921` | `blobs::tests::a_pin_outlives_a_restart` |
| **CLIENT-6** [DATA · low] | `write_restricted_with` (create_new, `0o600`, `sync_all`, rename, dir fsync); a failed fill removes its tmp and leaves the old file whole | `a75ef851` | `secret.rs::a_write_that_dies_halfway_leaves_the_old_key_whole`, `::a_leftover_from_a_killed_write_is_replaced_never_read` |
| **CLIENT-7** [DEBT · info] | Named at both redrain sites and on `AWAITING_MAX` — the window was real (the ring is per user, not per device) — and fixed in chunk: a stale base whose value is the note's current value lands as itself | `e6eb5ece` (named), `fb319bc6` (chunk fix) | matrix cell `redrain_past_the_ring` (floor A, `fed/tests/conn_driver.rs`); `chunk/src/db/tests.rs::a_stale_base_carrying_the_current_words_is_not_a_conflict` |

**Named tradeoffs (don't re-litigate):** infallible-serialization `expect`s;
`Cache`'s whole-file rewrite ("costs a round trip, not data"); `Pocket::save`
skipping fsync (justified in-code). The journal core (append+`sync_data`,
atomic compaction, torn-line replay, disk-before-UI ack ordering) is
genuinely solid — don't touch it while fixing CLIENT-1.

### 3.3 dacru/

| ID | Verdict | Commit | Pin / outcome |
|---|---|---|---|
| **DACRU-1** [DATA · high] | The taxonomy is a pure `classify(status, text)` in `client/src/canon.rs`; 401/408/429 join the 5xx carve-out exactly as `Posted::from_http` does | `58cf1338` | `client/src/canon.rs::a_transient_4xx_keeps_the_op_queued`; end to end, `dacru/src/canon.rs::a_401_mid_drain_keeps_the_birth_and_its_spool` |
| **DACRU-2** [DEATH · high] | D9: FUSE ops answer from local projection state (`HostsRoom`, `TreeRoom`, `FacetRooms`, a `Courier`, a `Waiting` stash); the syncer's runtime owns the wire; reads wait `PATIENCE` then answer `EAGAIN`; writes journal and nudge; Ctrl-C retries the unmount | `971d52c0` (a: `READ_IDLE`), `7a58c1b5` `a2797717` `70ccec7f` `55281c3f` (b), `e9fb5f38` (the gate's spool/journal fix) | `every_op_returns_when_the_node_stalls`, `every_read_returns_when_the_node_stalls`, `a_stalled_door_answers_wait_within_the_patience`, `a_queue_from_the_last_mount_drains_on_its_own`, `a_second_ctrl_c_tries_the_unmount_again`; `dacru/src/room/queue.rs::a_sweep_between_the_spool_and_the_line_cant_take_a_birth` |
| **DACRU-3** [DATA · high] | `dacru/src/outbox.rs`: the FUSE thread appends the `Action` to a journal before answering (a closed channel is `EIO`, never `.ok()`), and the journal/outbox/key open before the mount | `49f6e3ec` | `outbox.rs::a_dead_syncer_cant_black_hole_a_save`, `::the_line_is_down_before_the_nudge` (the red was structural — no seam existed before the outbox) |
| **DACRU-4** [DEATH · med-high] | Dirty bytes metered in `ensure_room`, notes capped at `MAX_NOTE` = 16 MiB, tree buffers bounded under `HOLD` = 1 GiB, every `offset + len`/`resize` checked and answering `EFBIG`/`ENOSPC` | `0687949c` | cells that were red with `Ok(1)` where `ENOSPC` was owed and with SIGABRT on `truncate -s 1T` |
| **DACRU-5** [DATA · med] | One compound `Op::Link { rewrite: bool }` (serde-default, old journals read unchanged) draining bytes → rm (refusal tolerated) → link; **not** Link-first, because kurji's `tree/link` answers 409 on an existing name | `975172b6` | `dacru/src/canon.rs::a_rewrite_the_journal_refuses_leaves_the_old_version_alone`, `::a_rewrite_drains_as_one_op_bytes_first`, `::a_rewrite_retried_after_its_rm_landed_still_links` |
| **DACRU-6** [DATA · med] | A "sent up to" mark (`ingest/<key>/sent.txt`, the manifest's blake3) written only after `send` answered; `pass_dir`'s gate is `first` or `pending` | `12df38b2` | `watch.rs::a_send_that_failed_goes_again_on_the_next_quiet_pass` |
| **DACRU-7** [DATA · low-med] | D7: `write()`/`truncate()` growth is judged before the buffer moves, on the merged window (`stays_text`), and answers `EINVAL` — `cp` of a binary into `chunks/` fails at its first bad write | `4caa3d4e` | six `world.rs` cells, five red first |
| **DACRU-8** [LIE · low] | The value ping applies through `World::apply_owner_value` under one lock hold, refuses a dirty note, and sets `value_hash = fnv1a(value)` (chunk's own hash) | `9fb26c79` | `world.rs::a_value_ping_moves_the_base_the_next_save_rides`, `::a_value_ping_never_lands_over_a_dirty_note` |
| **DACRU-9** [DEATH · low] | Both rooms guard pagination — the empty page *and* the repeating same page (`hosts.rs` had only the first) | `5671e63a` | scripted-door cells answering `more=true` with an empty and a repeating page, under a watchdog |

**Named residual (not closed):** DACRU-8's flicker half (`refresh()`'s
dirty-check → await → upsert) survived the D9 rewrite and stays deferred.
DACRU-2's caveats: `sync.rs` has no unit tests (the ack window and delete
retry are pinned by `write_journaled`'s contract); a blob bigger than ~10 s
of link needs a second `open` until `dacru pin` (M3); `Waiting` stashes are
evicted after 60 s; and `send_blobs` treating a locally unreadable spool file
as the node's final refusal is still a silent-drop path, named. DACRU-3's
residual window: the syncer acks the outbox line while the conn home's own
journal push is still async.

**Named tradeoffs (don't re-litigate):** `lock().unwrap()` in `fs.rs`
(single-threaded dispatch, which D9 keeps); rename-over-existing answers
`EPERM` (D8, named in `docs/dacru.md`); parent cycles vanish from `chunks/`
but stay reachable via `.by-id/`.

### 3.4 federation / wire / spine (`common/` + `slepau/talebox/src/fed/` + `slepau/auth/src/fed.rs`)

| ID | Verdict | Commit | Pin / outcome |
|---|---|---|---|
| **FED-1** [DEBT · the big one] | D1: the wire carries `Wire::Key(SealedKey)` — the family key sealed to the joiner's node key, offered at approval iff the signed doc says member/root, retried on the beacon (`Beacon::family_key`, `Node::offer_key`/`take_key`); the minted key is retired as `family.key.retired` for unsealing only | `084d8226` (merged `2a03060a`) | §6 item 1's acceptance test asserts byte equality with the root's `family.k`; twelve cells across `pool/src/seal/tests.rs`, `common/src/wire/tests.rs`, `fed/tests.rs`, `auth/src/fed/tests.rs` and the `it` |
| **FED-2** [SEC · high-blast] | Fenced, not refused: a held doc that can't be read installs `Fed::closed` with no wire — `doc()` is `None` and every write is refused with `why`; a box that never held a doc still boots solo. Since the session cutover the record is the session CA, so such a box is fenced *and* session-less | `80db06c0` | `tests/it/fed_boot.rs::a_doc_that_cant_be_read_boots_the_box_fenced_not_solo` (a real process) and two `federation/tests.rs` cells |
| **FED-3** [SEC · high-blast] | `push_to` takes the owner's name and refuses `peer.name != name`; a confirming beacon must also carry `node == name` | `cc695e29` | `fed/tests/identity.rs::a_checkout_is_confirmed_only_by_the_owner_it_named`, `::the_owner_answering_its_own_address_confirms_the_checkout` |
| **FED-4** [DATA · med] | (a) `checkout` POSTs the signed doc to the node's own gossip door (`Nudged::Took`, 15 s), and `reread_doc` closes moved sessions and demotes; (b) `Gossip::fence_owner` fences the named old owner before the new one accepts; (c) `PenWatch` joins the socket's three re-check points | `cc695e29` (also `c7265359`) | `it/doc.rs::checkout_fences_the_node_running_here_before_it_returns`, `::a_checkout_raced_by_an_approval_is_refused_and_nothing_is_forked`, `doc.rs::tests::dead_dials_nobody`, `fed/tests.rs::a_pen_that_moved_on_disk_closes_sessions_when_the_node_rereads_it`, `auth/src/fed/tests.rs::a_flip_whose_old_owner_never_confirms_signs_nothing`, `socket.rs::a_pen_move_the_socket_lagged_past_still_closes_it` |
| **FED-5** [SEC · med] | `Node::heard` refuses a beacon whose `node` differs from the authenticated `from`; peers are keyed by `from` | `cc695e29` | `fed/tests/identity.rs::a_beacon_in_another_nodes_name_is_not_that_nodes_heartbeat` |
| **FED-6** [DEATH · med] | `WRITE_SECS = 30` in three places (socket tune with keepalive and `TCP_USER_TIMEOUT`, the pump writer, `Link::send`), and `STALE_SECS = 40` lets a fresh authenticated claim replace a silent slot | `272fb75d` | five cells in `fed/tests/transport.rs`, four red before |
| **FED-7** [DEBT · low-now] | `SignedDoc::sign` ends with `fits_the_wire()` — a `Wire::Doc` over `WIRE_MAX_BYTES` is `Refused` naming bytes and node count; the realistic ceiling found is 17 nodes, pinned ≥ 12 | `80db06c0` | `federation/tests.rs::a_doc_is_refused_at_signing_time_the_moment_it_outgrows_the_wire` |
| **FED-8** [DATA · low-now] | `spine_seal`'s version is read off the raw value before folding; a future format is `FromTheFuture`, torn bytes are `Parse`, and a head the box holds and can't fold refuses to boot instead of falling through to an empty default | `e9d3629b` | `spine/seal.rs::an_envelope_from_a_newer_build_is_refused_by_name`, three `spine/boot.rs` cells, `common/src/init/mod.rs::a_verified_head_that_doesnt_parse_refuses_to_boot_rather_than_starting_empty` |
| **FED-9** [DEBT · low] | `accept`/`sign` run under `Hold` (mutex then `DirLock` on `fed/`), `write_json` uses `part_of`, and `sign` reads the doc's own epoch as the base and refuses a stale one rather than signing over it | `80db06c0` | four `federation/tests.rs` cells, incl. `concurrent_approvals_never_both_sign_one_epoch_and_none_vanishes` |
| **FED-10** [DEBT · low] | `revoked.json` is `{"counter","table"}` with a locked read-modify-write (`std::fs::File::lock`), mtime-seeded from a bare table; `SignedWatermark.counter` keeps the signature bytes (`serde(alias = "secs")`); hops are wired (`ResourceMessage.hops`, one increment) | `18acd3f4` | six `gossip.rs` cells, `wire/tests.rs::a_delivered_ping_never_goes_back_out_past_a_handle_that_never_saw_it`, two `auth/validate/tests.rs` cells |
| **FED-11** [DEBT · med] | Addresses are real: `first_boot::my_addrs()` joins the doc at bootstrap (`TALEBOX_ADDR`, else the bound host), the joiner posts its own, `Ceremony::wired()` asks whether a road exists, and `Ceremony` shares the node's `Fed` | `c7265359` (`d1fa45a0`) | `join_ceremony.rs::a_pasted_invite_and_one_click_enrol_a_second_box`, `::a_household_with_no_address_anywhere_is_told_so_and_forms_no_wire`, four `auth/src/fed/tests.rs` cells, two `federation/tests.rs`, one each in `first_boot/tests.rs` and `fed/join/tests.rs` |

**Named residuals (not closed):** the ex-owner's fence window still journals
nothing — walkthrough 4's replay tail is kept degraded, re-ratified
2026-09-07 and printed by `test fed` as a pending leg (`docs/testing.md`'s
two-node row); no vreji
row for FED-2's closed refusals; auth's federation screen calls a closed box
"on its own" (named in `docs/ui/auth.md`); zarci, on the spine but mounting no
`Fence`, still takes writes on a fenced box (as it does on any pen move today
— not a regression, but its own gap); FED-6 left for Phase 4 if wanted: an
app-level wedge is caught only by the link-replacement rule, and the accept
side's socket is hyper's behind nginx, untuned; FED-8 still named one layer
down: `init::pool_head_bytes` answers `None` when `restore_head` fails for a
reason other than the future; `scripts/fed.nu`'s by-hand addrs stay (it enrols
by editing the doc, not through the product join). Promise 17's cross-box
revocation leg (D5) rides FED-10's counter on the union gossip hop and every
pocket exchange — never beacons, never promise 16 — and stays `pending` until
a two-box lane asserts it.

**Named tradeoffs (don't re-litigate):** `fenced::check` with `me=""` fails
closed; refusal messages are exemplary.

### 3.5 auth + chunk + shared socket loop

| ID | Verdict | Commit | Pin / outcome |
|---|---|---|---|
| **CHUNK-1** [DEATH · critical] | D2: `Graph`/`DBChunk` are plain data under the DB guard, readers build views lock-free over an `Arc` clone, writers `Arc::make_mut`, `db::read`/`db::write` recover a poisoned guard, and no `unwrap`/`expect` remains in `db/{graph,dbchunk,def,view,mod}.rs` | `931ddd8e`, red tests `f92586b6`, call-site `706e8c2c`, review fixes `a85fcc8b` `f23b4e5f` `2ff20b18` | `db/tests_graph.rs::a_writer_relinking_under_a_listing_never_panics`; measured in the review (3001 notes: `views/notes` 4.8 ms, a leaf save in place 29 µs, boot 66 ms; no snapshot crosses an `await`) |
| **CHUNK-2** [DEATH · critical] | Nothing left to deadlock — there are no per-chunk locks; `modified` is `Graph::modified_dynamic`, one DFS over the snapshot | `931ddd8e` | `db/tests_graph.rs::an_edit_climbing_against_a_view_descending_completes` |
| **AUTH-1** [DEATH · high] | A shape table (`auth::claim_shape`) refuses at all three admin doors, `mint` drops a legacy bad claim, and `authenticate` resolves the revocation first, then the shape, answering 401 with a sentence | `034cee5d` | `db::tests::a_claim_that_wouldnt_read_back_is_refused_at_the_write`, `ends::tests::a_legacy_claim_that_wouldnt_read_back_stays_out_of_the_token`, `validate::tests::a_token_the_box_cant_read_is_a_401_not_a_panic`, `::a_revoked_token_is_public_before_its_shape_is_read` |
| **CHUNK-4** [DEATH · high] | `Graph::put` id-walks upward and refuses a loop with a sentence; boot's `cut_cycles` cuts one link per loop with a `warn!` and a `chunk_cycle_cut` record; `link_all` is gone | `931ddd8e` (review `a85fcc8b` `f23b4e5f` `2ff20b18`) | `a_loop_is_refused_and_both_notes_survive`, `a_persisted_loop_boots_with_one_link_cut_and_a_record`, `a_cut_loop_lets_body_edits_and_restores_land_and_stays_cut`, `socket::tests::an_edit_echo_is_built_after_the_guard` |
| **SOCK-1** [SEC · med-high] | A pinned `interval_at(now + PING_EVERY, PING_EVERY)` outside the loop, and on `Lagged` the credential is re-checked and the socket closed if revoked; the three checks share one `revoked()` closure | `41fe492e` | `socket::tests::a_chatty_socket_still_loses_its_revoked_credential_within_the_interval`, `::a_close_the_socket_lagged_past_still_closes_it` |
| **CHUNK-3** [DATA · med] | `DB::fast_forward(chunk, user, base)` checks and applies under one `&mut self`; `Ok(None)` falls into the ordinary conflict path and the read-locked pre-read is gone | `a80b4cb5` | `chunk/src/db/tests.rs::a_fast_forward_checks_its_base_where_it_applies` — the lock-gap race itself is not deterministically reachable without the per-chunk locks D2 deleted, so the seam is the durable pin |
| **CHUNK-5** [SEC · med] | D3: every `/page/{id}` answer (not-found too) carries `Content-Security-Policy: sandbox allow-scripts`; the probe found the module script and emoji font were CORS-blocked from the opaque origin, so `/web/` now sends `Access-Control-Allow-Origin *` | `eac08f9c` | the raw-HTML render test stands; a public note's `<script>` is still served and the header is the whole defense, probed in headless Chromium |
| **AUTH-2** [SEC · med-low] | Boot folds (max per user) instead of replacing; `NotFound`/unreadable/unparsable each keep the table in force with one loud line; an unreadable-but-present file is left for a human, corrupt bytes are rewritten from the DB | `74cf170c` | five `validate/tests.rs` cells, red first |

**Named residuals (not closed):** **CHUNK-6**, found on the way from
CHUNK-5 — the member app's editor pane, `Home.svelte` and the preview
`{@html}` a note's raw HTML unsanitized on the app origin (`innerHTML` runs
`onerror`/`onload`); a decision (sanitizer, sandboxed iframe, or accept) not
taken here, and `preview.html` is dead routing that cannot take the CSP
header. AUTH-2 went one step past the ratified sentences (noted in its row).

**Named tradeoffs (don't re-litigate):** `chunks_put`'s delete-race unwrap
and `verify_login`'s corrupt-hash expect kill one connection task, not the
service; the rate limiter's rightmost-non-loopback keying is solid; admin
endpoints re-check the DB; serde debug/release drift is actively defended; the
blacklist rejecting "maddie" is Scunthorpe, not a bug. One NAT'd family
sharing a 1-req/2s bucket will produce mystery 429s someday — watch it.

### 3.6 kurji/

| ID | Verdict | Commit | Pin / outcome |
|---|---|---|---|
| **MEDIA-1** [DATA · high] | `DB::add` re-checks `by_hash` under the write lock and joins the existing record as an owner; `by_hash` became `Tenancy { id, others }`, so a delete removes the original only with its last tenant | `02a958ab` | `def.rs::a_second_record_for_known_bytes_joins_the_first`, `::deleting_one_tenant_of_a_shared_blob_keeps_the_index_for_the_other`, `ends.rs::deleting_one_tenant_of_a_blob_keeps_the_bytes_for_the_other`, `ingest.rs::two_ingests_of_one_photo_make_one_record` (red 5/5) |
| **MEDIA-1b** [DATA · low-med] | The unlink moved under the guard (`DB::release_blob`), and `blobs::land` keeps its temp so the door can `settle` it under the same write guard as its `add` | `32859459` | `ends.rs::a_record_born_after_its_bytes_last_tenant_left_still_serves_them`, `blobs.rs::settling_relands_the_temp_when_the_blob_went_meanwhile`, `def.rs::a_blob_is_released_only_when_no_record_holds_it` |
| **MEDIA-2** [DEATH · med] | `conversion_service` takes a `oneshot` gate from maintenance (a dropped sender is the all-clear), and `clean_parts(since)`/`cache_sweep(db, since)` spare entries with mtime ≥ the sweep's start | `85cfb258` | `task::test::the_service_waits_for_the_boot_sweeps`, `def::test::a_sweep_leaves_files_younger_than_its_start_alone` |
| **MEDIA-3** [DEATH · med] | Raster weight is `clamp(⌈probe.pixels() / SLOT_PIXELS⌉, 1, cpus)` with `SLOT_PIXELS` = 16 MP (≈8 B/px peak, a slot ≈ 128 MB); the 250 MP ceiling runs alone | `fea702fb` | `raster_decodes_are_priced_by_their_pixels`, `a_burst_of_big_rasters_stays_inside_the_decode_budget` (20 × 50 MP on 16 cpus → exactly 4 in flight) |
| **MEDIA-4** [DEBT · low-med] | `def::orphan_sweep` counts orphans at once and removes only past `MEDIA_HISTORY_WINDOW_SECS`, with a `media_orphans` vreji row; `ingest::have` answers from the index, so a crashed ingest's blob gets its record back | `32859459` | `def.rs::an_orphaned_blob_is_counted_then_swept_past_the_grace_window`, `::a_sweep_against_an_empty_index_removes_nothing`, `ingest.rs::have_answers_the_missing_subset` |
| **MEDIA-5** [DEATH · low] | `DB::purge_tasks` takes queued work off with an answer — `410 Gone` for a deleted file, `503` for a vanished conversion (not "Receiver error" 500); the task loop cleans a task-miss artifact too | `32859459` | `task/mod.rs::a_delete_mid_conversion_cleans_up_the_artifact` (a real 25 MP decode), `def.rs::deleting_a_record_answers_its_conversions_waiters` |
| **MEDIA-6** [DEATH · low] | `WEBP_MAX_DIMENSION = 16383` with `normalize` fitting every webp target (the fitted key is its own normal form; the encoder downscales as a backstop), and the serve path's rewind is `?` | `32859459` | `plan.rs::a_webp_plan_never_asks_for_a_side_past_libwebps_limit`, `convert.rs::the_webp_encoder_never_takes_a_side_past_libwebps_limit`, `ends.rs::a_rewind_that_fails_is_an_answer_not_a_dead_task` |

**Explicitly checked and solid (don't re-litigate):** `tool.rs` (wall-clock
kills, pipe-drain threads, `nice`, `-nostdin` — no zombie/wedge path found);
`.part`+rename atomicity end-to-end; the planner parses stored keys
defensively; ffprobe JSON fully-`Option`al with tag truncation; X-Accel URI
building bans `.` outright, so traversal is impossible, and the alias contract
matches `scripts/nginx.nu`; lock ordering (`db` → `media`) consistent
everywhere traced.

### 3.7 vreji / tavla / lanli / progra / lasna

| ID | Verdict | Commit | Pin / outcome |
|---|---|---|---|
| **TAVLA-1** [SEC · high] | `auth_required` on both `/v1/{*rest}` spellings; `DefaultBodyLimit::max(BODY_MAX)` (2 MiB) with `forward` reading through `Bytes::from_request` (413); the standard two-tier governor, outmost | `8ddcc3c4` | `slepau/tavla/src/lifecycle.rs` — logged-out `/v1/completions` and `/v1/embeddings` answer 403 (the repo's `AuthError` shape), `BODY_MAX+1` → 413, a sixth request from one address → 429 |
| **TAVLA-2** [DEATH · high] | The registry record is the pen: `impl Drop for TurnState` finishes an unfinished turn, both spawn paths go through `spawn_driver` (`catch_unwind`), `stop_turn` signals then evicts after `STOP_GRACE` = 5 s, and `Turns::reaper` reaps at `TURN_TTL` = 15 min | `c4a69a46` | `lifecycle.rs` (a hang-up mid-answer still lands; Stop frees) and `proxy.rs` (a dropped and a panicked `TurnState` leave the registry empty); `docs/tavla_sync.md` says so (`4f159595`) |
| **TAVLA-3** [DEATH · high] | `connect_timeout(10 s)` + `read_timeout(300 s)` (idle, not total — a long answer is not a hang), both `AppConfig` knobs, one plain `wire_sentence`; deliberately not copied from lanli: the wake probe and doubling backoff | `b9ddd22b` | a listener that accepts and never answers, and a stream that goes quiet after "42 is" |
| **TAVLA-4** [DATA · med-low] | `common::init::write_atomic` for every save, a parse check of the existing file first, `InvalidData` counts as a collision in the hash walk, and the legacy-JSON migration path over a broken markdown is closed | `2e7c3f39` | `conversation/tests.rs` (torn file → `InvalidData`, bytes unchanged, `seq` not bumped; a normal save leaves no `.tmp`) |
| **VREJI-1** [DEATH · med] | The handler runs `spawn_blocking` behind a one-entry cache (`SCREEN_TTL_SECS` = 30, errors never cached), opens the reader with `?`, bounds the seal ruler to `HISTORY_WINDOW_SECS` = 90 days plus the newest seal, and folds per-node off a stream | `5f59e4ac` | `safety.rs::the_history_read_is_bounded_to_the_window`, `::a_missing_log_is_an_error_not_a_panic`, `::the_screen_is_computed_once_per_ttl`, `::a_head_older_than_the_window_still_counts` |
| **VREJI-2** [DEBT · low-med] | `cached` is a wrapper over testable `cached_in(cache, key, now, compute)`: an insert retains answers inside `CACHE_TTL_SECS` (30 s) and caps at `CACHE_MAX` = 64, dropping the oldest | `bc8fc4cd` | `ends.rs::tests::a_stale_answer_leaves_the_cache_on_the_next_insert`, `::the_cache_holds_at_most_a_room_of_answers` |
| **VREJI-3** [DEBT · low] | The writer takes its sink and runs each batch through `spawn_blocking`, surviving a `JoinError`; `record_json` returns `Option<Value>` via `get_checked` (an unknown column is one `error!`, its neighbours come through); the time column reads raw `timestamp_nanos()` | `a5f5614a` | `common/src/vreji.rs::tests::a_slow_disk_never_holds_the_runtime`, `common/src/sonnerie.rs::tests::a_foreign_column_is_skipped_not_a_panic` |
| **LANLI-1** [DEBT · low] | **Named instance retired (swept 2026-09-26)** — accept-flow TOCTOU (`proposals_accept`'s precheck and flip were separate acquisitions). The named code died with the whole card machinery at lanli's seam 4 (2026-09-08, `docs/lanli.md` "The seams"); nothing carries the shape today. Keep the P3 fix shape if it recurs | — | no §4 row; no red test |
| **LANLI-2** [DEATH · low] | **Named instance retired (swept 2026-09-26)** — the poison pattern under the longest lock (a 581-line `derive` under `LockedAtomic<DB>` with `.unwrap()` discipline; an accepted style trade). That `derive` is a `#[cfg(test)]` helper now and the sweep derives a page at a time under its own read guard (`slepau/lanli/src/sweep.rs`); the P5 shape stays for whatever lock is longest now | — | no §4 row; no red test |
| **PROGRA/LASNA** | Nothing urgent: progra's 200 MB bodies are fully buffered in RAM behind login (acceptable, known) and refs live only in memory between backups but a re-push heals; lasna's single 8 KiB `peek` fails a trickling client (fine behind nginx), and constant-time compares, capped handshakes and a `Pending` drop-guard are all present | — | — |

**Honest limit (VREJI-1, not closed):** sonnerie has no time index or reverse
read, so CPU is still one pass over each key's history per computation — what
is bounded is memory, rate and the runtime. A real CPU bound needs beacon
retention (VREJI-2/3). VREJI-3's sibling, named and not touched:
`RecordValues::parse` still uses panicking `r.get` on a known format with a
corrupt payload, reached only inside `cached_async`'s `spawn_blocking`, whose
`JoinError` is caught.

### 3.8 web/

| ID | Verdict | Commit | Pin / outcome |
|---|---|---|---|
| **WEB-1** [LIE · high] | D6: `honesty_status` no longer mutes — a reported drop is a fact whoever passes `watching_socket`, which now only decides whether *silence* may be called "Home ✓"; `Shell.svelte` feeds a `signed_out` input, and the channel is hue, not jam | `1ec7ab2e` | `honesty.test.js::in a plain browser a dropped socket is bad news whoever holds the socket`, `::signed out in a browser is actionable words, never a spinner, and beats a dropped socket`; canonical wording in `docs/ui/chrome.md` §"The gear is the status" |
| **WEB-2** [DATA · med-high] | The queue holds `{id, text}`; `transmit()` arms the 15 s clock only when the bytes leave ("queued, will send" is the honest grey-check) and drops any entry whose callback is gone, so nothing reported failed can land later | `e7dd9510` | `socket.test.js::a write queued while disconnected is never reported failed and then sent` (red before), plus two already-true pins |
| **WEB-3** [DEATH · high] | `mount_island`'s flow moved to a svelte-free `stranded.js`; on a failed import the host gets a plain-DOM island — `New version — reload to continue.` (or the offline sentence) with a Reload button — and re-tapping the link retries | `a7aef78a` | `web/common/stores/stranded.test.js` (5 of 6 red before) |
| **WEB-4** [LIE · med] | A close before open counts a refusal; two in a row call the injectable `probe` — a 401 or a `public` answer is signed out, and an unreachable box is asked again only while unknown. Signed out clears the reconnect timer, tints the shell and offers the way back in; `wake()` is the click-free return | `e7dd9510` | `socket.test.js`'s three cells, all red before |
| **WEB-5** [LIE · med] | A per-subscription `request_on_reconnect: true` re-requests a `request_on: false` view on every reconnect, never on the first open; wired on `chunks/<id>` (the view whose `value_hash` drives the hash heal) | `e7dd9510`, wiring `b50546df` | `socket.test.js::a push-fed view can ask to be re-requested on reconnect, once; one that didn't ask is left alone` |
| **WEB-6** [DATA · high] | The decision is a pure module (`pages/autosave.js`): transient is exactly the socket's own give-up sentences or no sentence — the editor is untouched and a retry rides the note's debounce; a true refusal reverts, but only after the typed text goes to the clipboard with a card saying so | `bab86546` | `autosave.test.js`, including a source-level guard that `TRANSIENT` equals the literals `socket.ts` hands to error callbacks |
| **WEB-7** [DEBT · low] | Both halves: `web/lint_islands.js` reads the island prefixes from `registry.js` and refuses literal cross-island `<Link to>`/`navigate()`/`href` (runs first in `build web`, and in `yarn test`), and the vendored `Link.svelte` refuses a cross-island `to` at dev time inside the shell | `7e47d620` | fifteen cells in `web/lint_islands.test.js`; the production bundle carries neither the sentence nor the branch |
| **WEB-8** [LIE · low] | (c) fixed: a rejected `socket_send` in `app/src/bridge.js` answers the caller through `_refuse` with the node's own `{id, type: "Err"}` shape instead of leaving it to the 15 s timeout; (a), (b), (d), (e) stand as named | `c600dbc0` | `app/src/bridge.test.js::a message the core refuses is answered with the core's sentence, not the 15 s timeout` |

**Named residuals (not closed):** WEB-5's partner trap — chunk's `socket.rs`
reads `chunks/<id>/value/<anything>` as `value`, so the diff view is
deliberately not re-requested until a one-line refusal lands (Phase 4, beside
CHUNK-5); WEB-8's (a) flat 10 s first reconnect, (b) the awaited per-frame
`arrayBuffer()` with no ordering contract, (d) stale queued view-requests
replaying after the on-open re-request, (e) the island-swap announce race;
WEB-2's zombie can still duplicate one write while the socket is down (Phase
3); and WEB-7's known gap is by design: a *computed* `navigate(x)` into
another island is caught by neither half.

**Named tradeoffs (don't re-litigate):** the SocketDB lifecycle inversion
(subscription count = connection lifecycle) is genuinely good — don't
redesign it to fix WEB-2; the callback map does not leak (timeout and `detach`
both clean it); no service workers and no web-side write queue is *consistent*
with "the guest door queues nothing" (`honesty.ts`) — the journal is
Rust-side by design.

---

## 4. The phased plan

Each phase is a mergeable seam; commit per finding (test+fix together).
Within a phase, items are independent unless noted — parallelize freely
across crates (disjoint write scopes), serialize within one file.

### Phase 0 — make the ledger honest (hours)

1. ✅ (2026-09-06) Pendings landed in `docs/promises.toml`: promise 5 (key
   half regressed — FED-1, decision D1 recorded), promise 12 (browser door
   shows no staleness — WEB-1, decision D6 recorded), promise 17 (socket
   floor starves on chatty connections — SOCK-1; cross-box decision D5
   recorded). `slepau/talebox/tests/it/promises.rs` keeps that file honest
   — re-run it after any further edit.
2. ✅ (2026-09-06) Fix the P10 prose-vs-code lies that are *pure comment
   fixes* (5 min each, zero risk): `fenced.rs` "no window" (scoped to
   within-a-process), `blobs.rs:16` (pins forgotten on restart, named),
   pool `TO_FIX.md` #8 (corrected: read_down skips, the mark errors).
   `release.rs:1544` deliberately left — POOL-4's Phase 2 fix makes the
   code match the sentence rather than the reverse.

### Phase 1 — stop losing data (the [DATA] highs)

| Item | Scope | Effort |
|---|---|---|
| ✅ `f594b00f` CLIENT-1 Fresh re-home through `drain` | `client/src/journal.rs` + `demote.rs` | S (red test is the hard part) |
| ✅ `58cf1338` DACRU-1 4xx taxonomy carve-out | `client/src/canon.rs` (+ dacru ack path) | XS — five lines |
| ✅ `49f6e3ec` DACRU-3 journal before ack; journal opens before mount | `dacru/src/fs.rs`, `main.rs`, `sync.rs` | M |
| ✅ `975172b6` DACRU-5 Link-before-Rm ordering (landed as one compound op) | `dacru/src/canon.rs` | S |
| ✅ `02a958ab` MEDIA-1 dedup under the write lock + refcounted delete | `slepau/kurji/src/db/def.rs`, `ends.rs`, `ingest.rs` | S-M |
| ✅ `6a820e49` POOL-1 strict `read_key` + no-mint-on-nonempty | `pool/src/seal.rs`, `head.rs`, `release.rs`, `escrow.rs` | S |
| ✅ `4a880460` POOL-3 flock + unique part names + high.json recovery | `pool/src/head.rs`, `store.rs` (decided §5-D4: `rustix` flock — already in the lockfile) | M |
| ✅ `a80b4cb5` CHUNK-3 re-check base in the critical section | `slepau/chunk/src/socket.rs` | S |
| ✅ `bab86546` WEB-6 never revert on transient failure | `web/apps/chunk/pages/Edit.svelte` | S |
| ✅ `a75ef851` CLIENT-6 tmp+rename for secrets | `client/src/secret.rs` | XS |
| ✅ `d4b73fcc` CLIENT-8 covered ops leave the queue when their head drains (found in flight) | `client/src/journal.rs` | XS |
| ✅ `51ae86b6` riders: `common::init::write_atomic` (fsync before rename) for `save_db` and the services' `cache.json` | `common/src/init/mod.rs`, `cache.rs` | XS |

Gate: `cargo test -p pool -p client -p kurji -p chunk`, dacru's suite,
`test matrix`.

### Phase 2 — stop dying (the [DEATH] criticals/highs)

| Item | Scope | Effort |
|---|---|---|
| ✅ `931ddd8e` (+`f92586b6` tests, `706e8c2c`, review fixes `a85fcc8b` `f23b4e5f` `2ff20b18`) CHUNK-1/2/4 locking model (one design, three bugs — decided §5-D2: structural) | `slepau/chunk/src/db/` | L — the biggest single item in this doc |
| ✅ `034cee5d` AUTH-1 typed claims + non-panicking `UserClaims::from` | `slepau/auth` | S |
| ✅ `41fe492e` SOCK-1 pinned interval + validity-on-Lagged | `common/src/socket.rs` | S |
| ✅ `273608fe` (+ vreji record `2416621f`) POOL-2 junk-head GC tolerance + accept-time vetting | `pool/src/lib.rs`, `head.rs`, `fed/node.rs` | M |
| ✅ `392acfd8` (+ boot re-exec `abf2bee0`) POOL-4 idempotent updater flip + heal at boot | `pool/src/release.rs` | M |
| ✅ `971d52c0` + `7a58c1b5` `a2797717` `70ccec7f` `55281c3f` `e9fb5f38` DACRU-2 read deadline + network off the dispatch thread | `dacru/`, `client/src/conn.rs` | L — decided §5-D9: the rewrite, syncer owns the wire |
| ✅ `0687949c` DACRU-4 metered buffers + checked arithmetic | `dacru/src/world.rs`, `canon.rs` | S |
| ✅ `5671e63a` DACRU-9 pagination guard | `dacru/src/canon.rs` | XS |
| ✅ `8ddcc3c4` `c4a69a46` `b9ddd22b` `2e7c3f39` (+ docs `4f159595`) TAVLA-1/2/3/4 auth + drop-guard/reaper + timeouts + atomic saves | `slepau/tavla` (the rewrite absorbed only 2's streaming half; the rest landed here) | S each |
| ✅ `85cfb258` `fea702fb` MEDIA-2 sequence boot sweeps; MEDIA-3 pixel-priced weights | `slepau/kurji` | S each |
| ✅ `5f59e4ac` VREJI-1 spawn_blocking + cache + bounded reads | `slepau/vreji` | S |
| ✅ `272fb75d` FED-6 keepalive + write deadline + link replacement | `slepau/talebox/src/fed/transport.rs` | S-M |
| ✅ `a7aef78a` WEB-3 catch the island import | `web/apps/talebox/shell.js`, `islands.js` | S |

Gate: per-crate tests, `cargo test -p talebox --test it` (the its spawn real
processes — POOL-4's kill-injection lives there), `test matrix`.

### Phase 3 — stop lying (honesty & sessions)

| Item | Scope | Effort |
|---|---|---|
| ✅ `1ec7ab2e` WEB-1 browser-door status surface (decided §5-D6: the gear — hue, not jam; canonical in `docs/ui/chrome.md` §"The gear is the status") | `web/common/utils/honesty.ts`, `web/apps/talebox/Shell.svelte` | S |
| ✅ `e7dd9510` WEB-2 queue/timeout reconciliation; WEB-4 401 discrimination (the probe, `signed_out$`); WEB-5 `request_on_reconnect` (wired on the editor's view in `b50546df`; not on the diff — see the entry); §6 item 4 `ever_opened` used | `web/common/stores/socket.ts`, `status.ts`, `user.ts` | S-M |
| ✅ `c600dbc0` WEB-8c forward bridge refusals | `app/src/bridge.js` (the ledger's `bridge.js`) | XS |
| ✅ `cb022f2c` CLIENT-4 renewal survives reconnect; ✅ `36aee921` CLIENT-5 persist pins (a `pins` sidecar) | `client/src/conn.rs`, `blobs.rs` | S each |
| ✅ `12df38b2` DACRU-6 watch send-watermark; ✅ `9fb26c79` DACRU-8 value-ping hash (the flicker half stays deferred) | `dacru/src/watch.rs`, `world.rs`, `sync.rs` | S each |
| ✅ `74cf170c` AUTH-2 merge-not-replace at boot; keep-last-on-unreadable | `slepau/auth/src/revoke.rs`, `serve.rs` | S |
| ✅ `bc8fc4cd` VREJI-2 cache retain + cap; ✅ `a5f5614a` VREJI-3 writer `spawn_blocking`, non-panicking `record_json` | `slepau/vreji/src/ends.rs`, `common/src/vreji.rs`, `common/src/sonnerie.rs` | S each |
| ✅ (Phase 2, `2e7c3f39`) TAVLA-4 tmp+rename saves — the rewrite hadn't; it landed in Phase 2's row | `slepau/tavla` | — |

Gate: `web/` unit tests (`yarn test` targets incl. `honesty.test.js`),
`agent web` only if nothing is watching; per-crate tests. The last-mile
surfaces that rode this phase are the timeline's (`docs/timeline.md` §Phase
3), not this ledger's.

### Phase 4 — future-proof (the [DEBT] and the federation seams)

Order matters less; each is independent. **This is the only phase where
`test fed --m1` is justified, once, at the end.**

| Item | Scope | Effort |
|---|---|---|
| ✅ `084d8226` (merged `2a03060a`) **FED-1** family-key delivery (decided §5-D1: `Wire::Key` sealed to the joiner's node key, tier-gated by the signed doc, the beacon as the retry; no interim `keys_for` patch; the acceptance test asserts key equality with the root's `family.k`) | `pool/src/seal.rs`, `common/src/wire.rs`, `fed/{node,transport}.rs`, `auth/src/fed.rs` | L — its own worktree |
| ✅ `80db06c0` FED-2 fail-closed boot on unverifiable doc (fenced; sessions need the record, so the authenticated doors close too — 2026-09-11); ✅ `cc695e29` FED-3 named-owner check; ✅ `cc695e29` FED-4 checkout nudge + confirmed delivery + the lagged `close_all`; ✅ `cc695e29` FED-5 beacon identity; ✅ `80db06c0` FED-7 fit-at-sign (ceiling: 17 realistic nodes); ✅ `e9d3629b` FED-8 spine seal version fence; ✅ `80db06c0` FED-9 serialized sign/accept + stale-base refusal; ✅ `18acd3f4` FED-10 monotonic watermark in the file body under a lock, hops wired | `common/src/{federation,fenced,gossip,wire,socket,spine/*}.rs`, `slepau/talebox/src/{serve,doc,union,fed/*}.rs`, `slepau/auth/src/{fed,revoke}.rs` | S each; FED-4 M |
| ✅ `7794fd13` POOL-5 GC freeze on unbelievable owner heads + `enrolled.json`; POOL-6 links skipped; POOL-7 `Boots` never resets, the updater and the heal ledger take the lock; POOL-8 the touch under a `blobs/` lock | `pool/src/{head,lib,tree,release,store,scrub}.rs` | M |
| ✅ `a3e7450a` CLIENT-2 windowed drain; ✅ `6fde1547` CLIENT-3 durable trim; ✅ `e6eb5ece` CLIENT-7 named + the matrix cell `redrain_past_the_ring` (its edit half was red → ✅ `fb319bc6` chunk lands a content-identical stale-base write as itself) | `client/src/{conn,journal}.rs`, `fed/tests/conn_driver.rs`, `chunk/src/db/def.rs` | S each |
| ✅ `32859459` MEDIA-4 orphan sweep + `media_orphans` row; MEDIA-1b the unlink under the guard; MEDIA-5 a delete mid-conversion answers; MEDIA-6 webp's ceiling + the rewind; and Phase 3's finds (the tree undo refusal, the search resource) | `slepau/kurji/src/{db/*,ends,ingest,canon,socket}.rs` | M |
| ✅ `4caa3d4e` DACRU-7 EINVAL at `write()` on the merged window (decided §5-D7); ✅ `eac08f9c` CHUNK-5 CSP sandbox on `/page` (decided §5-D3) + `/web/` CORS + the `value/<tail>` refusal | `dacru/src/world.rs`, `slepau/chunk/src/{ends,socket}.rs`, `scripts/nginx.nu` | S each |
| ✅ `7e47d620` WEB-7 navigate() lint in `build web` + `yarn test`, and a dev-time `Link` refusal | `web/lint_islands.js`, `web/common/routing/Link.svelte`, `scripts/build.nu` | S |
| ✅ `18acd3f4` Promise 17 cross-box revocation — decided §5-D5: the watermark rides FED-10's counter on the union gossip hop, never the promise-16 transport; stays `pending` (rewritten to say what travels) until the two-box lane asserts it | `common/src/gossip.rs` | — |
| ✅ `b615222c` (found by Phase 3) a local `/x/{id}` asks each kind's face in turn — kurji hits landed on chunk's page | `slepau/talebox/src/web/resolve.rs` | S |
| ✅ `87f8ea80` `ab763d1a` persistence residuals: auth's `max_age`/claims out of the data (`spine config` is the knob); one retention sweep (vreji by knob, samn to five-minute means) | `slepau/auth/src/db/*`, `common/src/sonnerie/retention.rs` | S-M |
| ✅ `c7265359` `d1fa45a0` FED-11 (found by FED-1): a product join records addresses, so a wire forms without a hand; auth signs on the node's own `Fed`; both flip doors accept from their base — see §3.4 | `common/src/federation.rs`, `fed/join.rs`, `first_boot.rs`, `doc.rs`, `auth/src/fed.rs` | S-M |
| ✅ `00595965` the review pass: a key swap that died finishes, a refused watermark redelivers, every boot-state reader refuses (`Updater::boots()` deleted), `pool_gc_frozen`, the plain ladder refuses a torn head | `pool/src/lib.rs`, `common/src/{gossip,init/*}.rs`, `talebox/src/{main,update}.rs` | S |

Gate: full ladder, then `test fed --m1` once for the federation batch, with
a stated reason.

---

## 5. Decisions — ratified by the owner, 2026-09-06

All nine are decided. Execute them; don't re-litigate them.

- **D1 (FED-1): the family key travels — option (a), ONLY.** Sealed to the
  joiner's node key, over the enrolled wire, at approval time (new `Wire`
  variant; a sealed 32-byte key is nowhere near FED-7's 4 KiB ceiling).
  Delivery is gated on the tier the just-signed doc records — the doc is
  the authority, never UI state — so a blind holder is structurally unable
  to receive it. The invite defaults to blind; choosing member makes the
  approval screen say the consequence in ceremony voice ("This machine
  will be able to read everything in the pool."). **No patches like (c):**
  `keys_for` gets honest by the key actually traveling, not by rewording,
  and the admin-carried artifact (b) is rejected — an invite is minted
  before the joiner has any key, so it would carry the family key
  effectively plaintext through QR/chat.
- **D2 (CHUNK-1/2/4): structural.** Immutable graph snapshots under the DB
  guard, props computed lock-free, per-chunk locks deleted, cycles checked
  by id-walk. The minimal fix is rejected: `props_per_user`'s memo-mutex
  *was* the minimal fix once, and the pattern returned — a lock-ordering
  invariant held by discipline is the thing this codebase has already
  proven it can't hold.
- **D3 (CHUNK-5): sandbox, the cheap way.** `/page` responses carry
  `Content-Security-Policy: sandbox allow-scripts` (no `allow-same-origin`)
  — an opaque origin: raw HTML still renders (the pinned test stands),
  scripts run without cookies or same-origin API reach. Named tradeoff for
  `docs/`: private `/media` embeds in pages lose credentials (public ones
  are unaffected); if that ever matters, the upgrade is a separate
  cookie-less pages origin in `routes.toml`.
- **D4 (POOL-3): signed — `rustix`.** Already in `Cargo.lock` transitively
  (1.1.4), so the direct dep adds zero new code to the build graph, no
  `unsafe`, and it's maintained. Not `fs2` (dead since 2018).
- **D5 (promise 17): rides FED-10's monotonic counter.** Revocation is a
  critical part of the system; the notification transport (promise 16)
  must stay inconsequential to it — a security floor never queues behind a
  feature. The watermark travels with the wire; the peer refuses the
  reconnection.
- **D6 (WEB-1): the pixel is the gear.** A gear is **always** on screen —
  the rest crescent at minimum, at whatever size — and the machine is the
  *only* status surface, in every door, plain browser included: connection
  state feeds it like everything else, and `honesty_status` stops muting
  on `watching_socket: false`. Nothing else distracts the user: no badges,
  no pills, no per-island `Status.svelte`, no launcher-only words. Words
  are the exception — the disappearing bottom-left card
  (`Notifications.svelte`) for in-app sentences, OS app notifications for
  the rare events that strictly need words (few by design; promise 16
  budgets them). Canonical wording lives in `docs/ui/chrome.md` §"The gear
  is the status"; `docs/offline.md` repeats it. Stop re-asking this one.
- **D7 (DACRU-7): refuse at `write()` with EINVAL.** The chunks room is
  markdown on a `String` store — accepting bytes would be a chunk model
  change, out of all proportion. Breaking `cp` of a binary into `chunks/`
  is the feature working. Validate incrementally with a carry-over tail (a
  multi-byte char may straddle two `write()`s); refuse only a sequence
  that can never resume into valid UTF-8. Named in `docs/dacru.md`.
- **D8 (dacru rename semantics): the anti-clobber stays.** `mv a.md b.md`
  onto an existing note keeps answering EPERM — silent clobber by rename
  is the loss-shape the journal exists to prevent, and this door is
  deliberately non-POSIX elsewhere too. Now named in `docs/dacru.md`,
  escape hatch included (`mv` to a fresh name, or `rm` then `mv`).
- **D9 (DACRU-2): the bigger rewrite — do it right.** FUSE ops answer from
  local state only; the syncer owns the wire. It's where the rest of this
  doc already points: DACRU-3 makes the journal the ack, DACRU-1 makes the
  syncer the retry-owner, and `client/` is "journal, cache, one connection
  home" by charter. Multi-threaded fuser + bounded pool is rejected — it
  converts freeze-risk into poison-risk (`fs.rs`'s `lock().unwrap()`s stop
  being fine) and keeps `block_on`. The `get_raw` deadline still lands
  first, as its own commit.

---

## 6. Hardening the suite — assert promises, not proxies

The single most corrosive pattern found (P9): a green test over a hole.
Concrete repairs, cheapest first:

1. ✅ (2026-09-07, `084d8226`) `join_ceremony.rs:516` — assert the joiner's `family.k` **equals** the
   root's, not `is_file()`. (Went red in 1.56 s; it pinned FED-1 and was
   the acceptance test for D1. A blind joiner's key is asserted *not* the
   root's in the same cell.)
2. ✅ (2026-09-07, `273608fe`) `tests_release.rs:1225` — the stranger's carrier head must carry a junk
   manifest address, not reuse the real one. (Goes red today against POOL-2.)
3. ✅ (2026-09-07, `f594b00f`) `client/src/journal/tests.rs` — add the drain-path Fresh test (CLIENT-1's
   red test). Keep the existing `execute()` tests; they cover re-runs.
4. ✅ (2026-09-07, `e7dd9510`) Delete or use `ever_opened` (`socket.ts:125`) — dead intelligence that
   *looks* like a safety net. Used: it decides "is this open a reconnect"
   for WEB-5's re-request; the test that read it now asserts `refused === 0`.
5. ✅ (2026-09-07, `e9d3629b`) `spine/boot.rs` — either implement the `# Panics` contract (FED-8) or
   rewrite the comment; then pin whichever with a test. Implemented: a head
   the box holds and can't fold refuses to boot; the comment says exactly
   that; three cells pin it.
6. Consider a `promises.toml` discipline extension: for each `covers` entry,
   a once-a-release mutation spot-check ("delete the mechanism, watch the
   test fail") — promise 5 survived precisely because nobody ever did this.
7. New matrix cells (blind-authored per AGENTS.md — these are *hunts*, so
   the author must not read the implementations): the flip window (FED-4),
   revocation on a chatty socket (SOCK-1), reunion with a deleted home
   (CLIENT-1's scenario end-to-end), a second process sealing beside the
   daemon (POOL-3).

---

## Appendix A — subsystem verdicts (one paragraph each, from the deep-dives)

**pool/** — Unusually disciplined: textbook persist core, enforced error
taxonomy, comments that read like a design doc. Brittleness concentrates at
two seams in-process reasoning doesn't cover — key files at the process
boundary, a second process on one pool — plus the strict-GC vs
promiscuous-head-acceptance asymmetry. All three top findings sit in the gap
between what comments claim and what code does.

**client/** — High-craft durability ordering and pure/testable splits;
`conn/`'s 4,000-odd lines (a directory since `c71c364a`) are coherent, not
accretion. The one real hole is the hardest property (Fresh reunion copies)
being validated only through a code path that doesn't match its production
caller.

**dacru/** — Thoughtful invariants (session-stable inodes, incumbency
naming, frozen stems, the atomic-save dance) that are genuinely well tested.
Brittleness concentrates at exactly two seams: the wire's error taxonomy
(one wrong 4xx rule inverts the journal's promise) and the threading model
(blocking, deadline-free network I/O on the single FUSE dispatch thread,
plus two in-memory hops between an acked fsync and the disk journal).

**federation/wire/spine** — Well-reasoned decision/IO split, monotonic
registers, domain-separated signatures, exemplary refusal messages. Brittle
at process boundaries (CLI vs daemon, boot fail-open, ceremony-vs-wire
confirmation), and several load-bearing claims live only in prose. The most
corrosive pattern: tests asserting a proxy instead of the promise — which is
how promise 5's hole survived its own regression test.

**auth + chunk + socket loop** — Auth's permission/revocation model is
coherent defense-in-depth; docs correspond to code. The brittleness is
concentrated in chunk's hand-rolled graph of per-chunk locks with
unwrap-everywhere discipline, where ordinary contention becomes poisoning or
deadlock of the whole service. The shared socket loop is clean at the
message level, but both of its liveness assumptions (the ping timer fires;
broadcasts are never dropped) are false under load — and promise 17 leans on
exactly those two in every deployment that isn't the one binary.

**kurji/** — The planner is genuinely clean and the promised bounds are
implemented; `def.rs`'s size is disciplined accretion. The remaining
brittleness is async handlers meeting the sync DB across await gaps — and
the dedup race is the one instance where that destroys data rather than
wasting work. Fix before multi-machine dacru ingest becomes routine.

**vreji / tavla / lanli / progra / lasna** — vreji is the most defensively
built (pure functions, injected clock, gaps-as-amber); its flaws are
performance-shaped. tavla's newest seams show: excellent turn-replay design
undermined by lifecycle gaps at every edge — no timeouts, no drop-guard, no
reaper, one auth hole; the sync rewrite should absorb all four findings.
lanli is impressively disciplined (budgets, backoff, atomic saves before
replies) — copy its wire hygiene. progra and lasna are small and sound.

**web/** — Better-than-typical production frontend (the SocketDB lifecycle
inversion, the injected-socket bridge, pure `honesty_status`), with
brittleness at the seams between individually-sound mechanisms: the shell
muting the honesty channel everything else retired toward, the send queue
and reply timeout not knowing about each other, one unguarded `await
import()` on the hottest path, and one genuinely dangerous UI reflex (the
editor reverting on transient failure). The architecture doesn't need to
move; findings 1-4 are small, local work.
