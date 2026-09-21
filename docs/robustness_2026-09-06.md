# Robustness 2026-09-06 — the whole-stack review, distilled for the next agent

> **Status: review 2026-09-06; Phases 0–4 and §6's suite repairs
> landed 2026-09-07** (§4's tables
> mark each row, §3's entries carry their commit and test). Produced 2026-09-06 at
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
| `client/` | The device-side core every consumer shares: **conn** (one socket home: session state machine, drain, union legs, uploads, renewal), **journal** (fsync'd oplog: append+`sync_data`, atomic compaction, torn-line-tolerant replay), **cache**, **demote/union** (conflict-copy planning: promise 6), **blobs** (pin/evict), **pocket**, **secret** (device key/token) | `conn.rs` (3819 lines — large but *coherent*: one flat session machine, per-connect flags), `journal.rs`, `demote.rs`, `union.rs`, `cache.rs`, `blobs.rs`, `pocket.rs`, `secret.rs`, `canon.rs` (HTTP door for tree ops), `proto.rs` | **A−.** High-craft durability ordering and pure/testable splits. One genuine hole in its hardest property (CLIENT-1: Fresh re-home dead on the production path) plus small durability inconsistencies (secret writes, pins). |
| `dacru/` | The filesystem door: FUSE mount of chunk (**world** = drafts/buffers, **canon** = tree room, session-stable inodes, incumbency naming, frozen-stem, atomic-save dance), plus **ingest/adopt/watch** batch pipelines and **sync** (server pings → local view) | `fs.rs` (FUSE dispatch), `world.rs`, `canon.rs`, `sync.rs`, `ingest.rs`, `adopt.rs`, `watch.rs`, `tree.rs`, `names.rs`, `title.rs`, `main.rs` | **B.** Invariants on paper are excellent and well tested (names/title/adopt solid). Two structural faults: the wire's 4xx taxonomy inverts the journal's promise (DACRU-1), and blocking, deadline-free network I/O on the single FUSE dispatch thread (DACRU-2/3). |

### 1.2 Services (slepau)

| Service | Mechanic | Key files | Health |
|---|---|---|---|
| `auth` | Identity: PASETO v4 mint/verify, sessions, roles/claims, invites, revocation watermarks, blacklist | `ends/mod.rs` (mint), `validate/mod.rs` (authenticate middleware), `db/modify.rs` (claims), `revoke.rs`, `user/blacklist.rs`, `serve.rs` | **A−.** Defense-in-depth is real (token bit *and* live DB role; admin endpoints re-check the DB). Two holes: free-form claims reach an `unwrap` in every service's middleware (AUTH-1), and boot clobbers gossip-merged revocations on non-pen boxes (AUTH-2). |
| `chunk` | The notes graph: per-chunk `RwLock`s in a parent/child graph, views, diffs, journaled fast-forward, brotli socket replies | `socket.rs` (2763 — resource dispatch), `db/def.rs`, `db/dbchunk.rs` (props memo, invalidate), `ends.rs`, `format.rs` | **C+.** The weakest locking model in the repo: hand-rolled recursive per-chunk locks navigated in both directions, `unwrap()` discipline everywhere, view-building outside the DB guard. Three findings share one root (CHUNK-1/2/4); fix the model, not the instances. |
| `kurji` | Ingest→probe→plan→convert pipeline: dedup by blake3, planner (normalize→quantize→tighten), converter pool (ffmpeg + PATH-discovered tools, wall-clock kills), attic/librarian storage, X-Accel serving | `db/def.rs` (⅓ tests), `db/plan.rs` (genuinely clean), `db/task/convert.rs`, `tool.rs`, `attic.rs`, `librarian.rs`, `ingest.rs`, `ends.rs`, `serve.rs` | **B+.** Planner and tool harness are solid (no zombie path found; X-Accel traversal-proof). One data-destroying race (MEDIA-1: dedup TOCTOU + delete), boot-vs-service races, unbounded aggregate decode memory. |
| `vreji` | Time-series activity log on Sonnerie + the **safety screen** (promise 15) | `safety.rs` (pure `read(db, now)`, injected clock, gaps = amber, 110 tests), `fed.rs`, `ends.rs`; writer in `common/src/vreji.rs` | **A−.** The most defensive service; flaws are performance-shaped, not correctness-shaped (VREJI-1: `/safety` does O(everything) inline). |
| `tavla` | LLM proxy: turn registry (one answer per conversation), streaming, markdown conversations on disk | `proxy.rs`, `turns.rs`, `config.rs`, `ends.rs`, `conversation/` | **C — under rewrite.** Excellent turn-replay design undermined at every lifecycle edge: no timeouts, no drop-guard, no reaper, one auth hole (TAVLA-1..4). **Fold into `docs/tavla_sync.md`'s rewrite.** |
| `lanli` | Pass/sweep/judge/proposals (model-driven review) | `pass.rs` (half tests), `sweep.rs`, `proposals.rs`, `judge.rs`, `db.rs` | **A−.** Impressively disciplined: budgets + backoff on every model door, locks never held across awaits, atomic saves before replies. Copy its wire hygiene into tavla. |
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
| `init/` (`save_db`, backup) | Atomic save (tmp+rename), backup cadence | `save_db` is the atomic-write reference the rest of the repo should copy (tavla didn't). `backup.rs:582` logs GC failure and carries on — the swallow that makes POOL-2 silent. |
| `vreji.rs`, `sonnerie.rs` | The logging client every service uses | Sound: fire-and-forget unbounded mpsc → one batching writer; failures logged and dropped. Two smells: blocking commits on a runtime worker; `record_json` can panic on a foreign schema (`sonnerie.rs:87`). |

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
**Copy instead:** `head.rs:776-785` (`high_water` refuses on read error, with
the comment explaining why) and `federation/doc_source.rs:110-117` (bad bytes
keep the doc already in force).

**P2 — Transient is classified as final (the 4xx taxonomy).** Instances:
DACRU-1 (`client/src/canon.rs:77` — `status < 500` ⇒ `Refused`, so 401/408/429
drop journaled writes), WEB-6 (editor revert on timeout), WEB-2 (queue vs
reply-timeout disagree about one write's fate).
**Copy instead:** `conn.rs:2547-2553` (`Posted::from_http` carves out
401/408/429 as retry-later).

**P3 — Check-then-act across an await or lock gap.** Instances: MEDIA-1
(`get_by_hash` → seconds of awaits → `add`), CHUNK-3 (base hash checked under
read lock, applied under a later write lock), LANLI-1 (accept precheck vs
flip), FED-9 (`Fed::accept`/`sign`: two approvals both sign epoch N+1),
CHUNK-4 (cycle check by `Arc::ptr_eq` defeated by Arc replacement), POOL-8
(stat-then-delete vs dedup-touch).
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
`wire.rs:659` (`broadcast_ping_from` on a poisonable lock), LANLI-2 (the
581-line `derive` under the write lock).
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

Format: **ID [class · severity] title** — evidence → scenario → fix shape →
red test. IDs are stable; grep them from commit messages.

### 3.1 pool/

**POOL-1 [DATA · high] Key read errors mint-and-overwrite the family/node/release keys.**
`seal.rs:155-165`: `let Ok(bytes) = fs::read(path) else { return Ok(None) }` —
every read error (EACCES after a sudo'd restore, EIO from a dying disk) reads
as "no key yet"; `FamilyKey::load_or_mint` (`seal.rs:83-93`), `head.rs:365`,
`release.rs:166` then mint and `persist` **over** the unreadable file (rename
needs only dir permissions). The box boots green; every pre-existing blob —
the whole estate — now answers "Decrypt failed" at restore time, months later.
The escrow copy inside the pool is under the dead key too. Same swallow defeats
`Secrets::write_into`'s overwrite guard (`escrow.rs:326`).
*Fix:* non-`NotFound` read error is fatal in `read_key`; `load_or_mint`
refuses to mint when the store is non-empty (mirror `high_water`'s refusal).
*Red test:* chmod-0 `family.k` + one sealed blob → `Pool::open_at` errors, no
mint; and: empty key + non-empty store → refuse.
*Fixed 2026-09-07 (`6a820e49`):* `read_key` maps only `NotFound` to `None`;
`Pool::open_at` refuses to mint over a store with any blob or head on disk
(`first_boot_or_refuse`); `Secrets::write_into`'s guard errors on an unreadable
file. Pinned by `pool/src/tests.rs::an_unreadable_key_is_never_minted_over`,
`a_pool_with_history_never_mints_a_key` and
`tests_escrow.rs::an_unreadable_live_key_is_still_guarded`. At boot the refusal
lands in `common::init::pool`'s existing "will serve, but not seal" branch.

**POOL-2 [DEATH · high] One junk carrier-signed release head permanently kills GC.**
`head.rs:973` accepts any channel head that `verify_carrier()`s (any keypair,
any manifest address); heads arrive from any fed peer (`fed/node.rs:472`
`take_head`). GC's mark is strict: `marked.extend(self.blobs_of(signed)?)`
(`lib.rs:1339`) errors `NotFound` on the junk manifest → **every** subsequent
`pool.gc()` fails before sweeping, forever, logged only as "Couldn't GC the
pool" (`common/src/init/backup.rs:582`). Retention freezes, so the junk head never
ages out; a far-future `secs` also squats the freshness gate (`scrub.rs:156`).
Fail-safe direction (freeze, not sweep) but peer-triggerable, unrecoverable
without hands, fills the disk over months. `TO_FIX.md` #8 claims "readers skip
them" — true of `Channel::read_down`, false of the mark.
*Fix:* both ends — validate manifest resolvability at `take_head` accept time,
*and* make GC's mark tolerate carrier-channel heads it can't resolve (skip +
loud vreji event), keeping strictness for owner heads.
*Red test:* junk carrier head with a nonexistent manifest address → `gc()`
still sweeps; the existing `tests_release.rs:1225` test must stop reusing the
real manifest (§6).
*Fixed 2026-09-07 (`273608fe`):* both ends, with one deviation. GC: `resolve_carried`
follows a channel head and any non-`Io` failure is skipped, warned and counted in
`GcResult::unresolvable`; owner heads stay strict; the reference clock and the
freshness gate read *owner* datasets only (which also closes the far-future `secs`
squat — the pointer here was really `lib.rs`'s `reference = max(now, newest)`, not
`scrub.rs`); an unresolvable carrier head older than grace by file mtime is forgotten;
channel retention runs over resolvable heads only. Accept: `Channel::vet(&head) ->
Carried { Release, Pending(err), Junk(err) }`, and `fed::Node::take_head` refuses
`Junk` (moved seq, non-manifest blob, another family's root) but lets `Pending` land —
**not** the accept-time resolvability the fix line asked for: `common::gossip::wants`
says a manifest that never arrived is itself the want, so release heads legitimately
precede their blobs; a hard gate would break pocket propagation. A junk head with a
nonexistent manifest therefore lands as `Pending` and is handled by GC's tolerance plus
ageing-out. Pinned by `pool/src/tests_release.rs::a_junk_carrier_head_never_freezes_gc`,
`a_carrier_heads_clock_never_moves_the_freshness_gate`,
`an_unresolvable_carrier_head_is_forgotten_after_the_grace_window`,
`a_strangers_carrier_head_cannot_wedge_the_channel` (§6 item 2 — the spam heads now
carry junk manifest addresses) and `a_carried_channel_head_is_vetted_before_it_lands`.
Found on the way: before this fix any box whose release channel had not been published
to in over `GC_GRACE_SECS` (a day) was already GC-frozen by the freshness gate reading
channel datasets — broader than the junk case. `TO_FIX.md` #8 corrected again.

**POOL-3 [DATA · med-high] The head write lock is in-process; two processes on one pool is supported.**
`head.rs:542` (`write: Mutex<()>` — its own comment names the race) protects
nothing against the CLI-beside-service workflow (`store.rs:20-23`,
`slepau/talebox/src/spine.rs:172`). No `flock` anywhere. Two writers both read
high-water, both sign seq n+1; second rename silently replaces a
durably-accepted head → its unique blobs go unreachable and are swept after
grace (promise 2's exact wording, violated). Compounding: `write_atomic` uses
a **fixed** part name (`store.rs:231` `path.with_extension("part")`), so both
writers share `high.part` → a torn `high.json` wedges every future accept for
the dataset (`head.rs:784`), and the only self-heal covers the `SEQ_CEILING`
band (`head.rs:792-805`), not unparseable JSON. The obvious human fix (delete
`high.json`) resets to seq 0 — new snapshots land *below* retained heads.
*Fix:* `flock` on the pool dir for head writes (decided §5-D4: `rustix`,
already in the lockfile); `.part.<pid>` temp names; a recovery path for
unparseable `high.json` that re-derives from the newest believable head
instead of seq 0.
*Red test:* two threads/processes signing seq n+1 → one wins, one *errors*
(never a silent replace); torn `high.json` → accept path heals, not wedges.
*Fixed 2026-09-07 (`4a880460`):* `store::DirLock` — an exclusive `rustix` flock
on the pool root, taken by `Heads::hold()` (mutex, then flock) around
`accept`/`accept_next`; `store::part_of` gives every atomic write a
`<name>.<pid>-<n>.part`; an unparseable `high.json` rebuilds from the newest
believable head (`rebuild_high_water`, shared with the ceiling band). Pinned by
`pool/src/tests.rs::pools_over_one_folder_never_both_accept_the_same_seq`
(eight handles, 32 rounds — two threads were not enough to make the race red
reliably), `a_torn_high_water_heals_from_the_newest_believable_head`,
`an_atomic_write_is_never_torn_by_a_second_writer`. POOL-7/8 should take
`DirLock::take(pool_root)`; a crash mid-write now leaves a uniquely named
`.part` under `heads/`/`keys/` that `sweep_partials` doesn't reap (cosmetic).

**POOL-4 [DEATH · med] The updater's crash windows disable automatic rollback.**
`release.rs:1544-1550` claims a crash before the rename "corrects itself" —
it doesn't: after `boots.write` (`:1586`, sets `previous: None`) and a crash
before `fs::rename` (`:1589`), the retry hits the `boots.previous` guard
(`:1561`) and is `Refused` — the poisoned binary crash-loops with
`can_roll_back: false`. Mirror in `promote`: crash between the two renames
(`:1644-1648`) leaves **no binary in front**; the heal (`:1607-1610`) only
runs on the next `promote` call, which nothing issues. Milliseconds-wide
windows, but power loss during an unattended overnight auto-update is exactly
the scenario this machinery exists for.
*Fix:* make the flip a single journaled state machine (write intent → rename →
confirm), idempotent on re-entry from any interruption point; run the heal at
boot, not at next promote.
*Red test:* kill -9 injected between each pair of steps (the its already spawn
real processes) → next boot always converges to "one binary in front, rollback
armed". Covers promise 10.
*Fixed 2026-09-07 (`392acfd8`):* one journaled flip, `<binary>.flip.json`
(`Flip::Promote { to, from, keep, digest, bytes, secs }` / `Flip::RollBack { record }`).
Promote: intent → keep (`hard_link(current, prev)`, copy fallback — the running binary
is never renamed away, so something is in front at every instant) → rename
(`next → current`) → confirm (boots, then remove `next.json` + journal). Rollback:
intent → rename → confirm. `Updater::heal()` re-enters from any point, deciding from
the disk alone; `mark_started` heals first (a process that finds a different build in
front is a lame duck); promoting the bytes already in front is refused; an unreadable
journal is an error, not "nothing in progress" (P1). The "corrects itself" sentence is
gone (P10). Pinned at the pool level by `Updater::interrupted_after(step)` —
`a_promote_cut_short_after_any_step_converges_at_the_next_start`,
`a_rollback_cut_short_after_any_step_converges_at_the_next_start` — and with a real
node in `slepau/talebox/tests/it/release.rs`: `POOL_FLIP_CRASH_AFTER=<step>` aborts the
process mid auto-update (`a_promote_cut_short_after_*_converges_at_the_next_boot`, one
per step) and mid crash-loop rollback
(`a_rollback_cut_short_after_any_step_converges_at_the_next_boot`); the next boot
converges. Honesty: the old code had neither the steps nor the hook, so the `it` cannot
go red *meaningfully* against it — the pool-level tests exercise the new machine only.
The flip journal is a second small ledger; it takes `DirLock` when POOL-7 lands.
The boot call site that finishes someone else's flip and re-execs, and the vreji
record for skipped carrier heads, landed as a follow-up — see the §4 row.

**POOL-5 [DATA · med] GC sweeps the blobs of heads it can't believe, while the head files stay.**
`head.rs:825-855`: bad JSON or failed signature loads as `Ok(None)` ("logged
and skippable"); the mark uses the same lenient loader, so an unbelievable
mid-history head's unique blobs are unmarked and swept — afterwards scrub
can't even report them missing (same loader). Triggers: (a) one flipped byte
in a head file quietly forfeits that snapshot; (b) `enroll_exactly`
(`head.rs:615`) dropping a node makes its historical heads unverifiable →
their unique blobs reaped, directly contradicting the docstring's "everything
it published while enrolled stands".
*Fix:* an unbelievable head freezes GC for its dataset (strict, like the
mark's `?`) rather than silently unmarking; enrollment changes must not
retroactively unbelieve history (keep a verified-at-accept record, or verify
against the enrollment set *of the head's epoch*).
*Red test:* flip one byte in a mid-history head → `gc()` refuses (or the blobs
stay); unenroll a node → its old heads' blobs survive GC.
*Fixed 2026-09-07 (`7794fd13`):* `Heads::read` sorts a head file into
believed / unbelievable-with-reason / absent; `all_checked` hands both halves
back, `all`/`latest` stay lenient for recovery. GC reads `all_checked`: the
first unbelievable **owner** head gates every deletion in its dataset
(`GcSkipped::UnbelievableHead`, counted in `GcResult::unbelievable`, warned
with the file's path) while marking still runs; channel heads keep POOL-2's
tolerance. Enrollment no longer retroactively unbelieves history:
`<pool>/enrolled.json` records every key a doc ever enrolled, grown under the
pool `DirLock` on each `enroll`/`enroll_exactly`, read at `Heads::new`
(unreadable = error, P1); accept stays exact against the doc in force, reads
verify against force ∪ ever — the cheaper honest option, since heads carry
only `key_epoch`, and accept being exact already means a key's heads landed
only while it was enrolled. Read-side `entitled` is dropped: a doc that moved
a pen must not unbelieve what the old pen wrote. On the way:
`reachable_lenient` counts unbelievable heads as its doc promised (P10),
`datasets` ignores `.part` files, `head_paths` reads only `<seq>.json`.
Pinned by `tests.rs::a_flipped_byte_in_a_mid_history_head_freezes_the_sweep`
and `::an_unenrolled_nodes_history_still_stands`. The vreji half of "loudly"
closed in the review pass: `init/backup.rs::report_gc` warns and writes a
`pool_gc_frozen` node record with the count when an unbelievable owner head
holds the sweep (its own key — a freeze is not a skip).

**POOL-6 [SEC/DEATH · low-med] `tree::walk` follows symlinks with no cycle or escape guard.**
`tree.rs:146-163`: `path.is_dir()` follows links; `loop -> ..` inside
`MEDIA_FOLDER` (user content) recurses to stack overflow, aborting the sealing
process every cadence; a link to `/etc` silently seals foreign files into the
family pool and every export.
*Fix:* `symlink_metadata`, skip links (or same-filesystem+prefix check).
*Red test:* a fixture with a cycle and an escape link → walk completes, seals
neither.
*Fixed 2026-09-07 (`7794fd13`):* `tree::walk` uses `symlink_metadata` and
**skips links** (warned), cycle or not, rather than a same-filesystem/prefix
check — a prefix check does not stop `loop -> ..`, and a tree has no entry for
a link a restore could honour. Fifos, sockets and devices are skipped too
(opening one would hold the packer for good). Pinned by
`tests_exit.rs::a_folder_walk_follows_neither_a_cycle_nor_an_escape` (ELOOP
and a foreign file in the header before).

**POOL-7 [DEBT · low] Cross-process last-writer-wins on the small ledgers.**
`HealLedger` whole-file RMW across a heal pass (`lib.rs:1137→1240`), no lock —
concurrent pass loses sightings (safe direction). `Boots::read` resets on
parse error (`release.rs:1349`) — erases `poisoned`, so a crash-looped version
becomes stageable without `--force`. Fold into POOL-3's flock work.
*Fixed 2026-09-07 (`7794fd13`):* `Boots::read -> PoolResult<Boots>` — fresh
only on `NotFound`; torn/unreadable is logged and `Err`, never reset (POOL-1's
discipline); every updater decision reads `Updater::read_boots()` and
`should_roll_back` answers `None` on an unreadable state. `Updater::hold()`
takes a `DirLock` on the binary's folder in every public entry point — two
concurrent `promote`s both returned `Ok(Promotion)` before, each "finishing"
the same journal. The heal ledger is read at pass start and folded under the
pool lock at the end (`fold_heal_ledger`: this pass's verdict for the blobs it
checked, the disk's word for everything else) instead of holding the lock
across a paced pass. The old tail of `a_crash_loop_inside_the_window_rolls_back_and_the_poison_holds`
asserted the bug and was flipped. The review pass then switched
`talebox/src/main.rs` and `update.rs` to `read_boots()` — a state that won't
read is one `error!` at each of the three sites (heal aftermath, start mark,
release poll) and never a decision — and **deleted `Updater::boots()`**, so
the lenient view can't come back by habit. Pinned by
`tests_release.rs::a_torn_boot_state_never_makes_a_poisoned_build_stageable`,
`::two_updaters_over_one_folder_never_both_flip` and
`tests_place.rs::two_heal_passes_finishing_together_lose_no_sighting`.

**POOL-8 [DATA · low] Stat-then-delete TOCTOU in the sweep.**
`lib.rs:1353-1361` vs `put`'s dedup-touch (`store.rs:85-89`): a chunk
re-referenced in exactly that gap is swept while its head lands moments later.
Local loss, scrub-detectable, heal can't repair locally (heal only pushes
outward, `lib.rs:1206`). *Fix rides POOL-3's flock; or re-stat under it.*
*Fixed 2026-09-07 (`7794fd13`):* `Store::put`'s dedup-touch and the new
`Store::delete_if_abandoned` (re-stat, then delete) both take a `DirLock` on
**`blobs/`** — its own lock, so a seal's thousands of touches never queue
behind a head write; the sweep's first look stays unlocked so only actual
deletions pay; a touch that finds the file gone falls through to a fresh
write. Pinned by `tests.rs::a_touch_between_the_sweeps_look_and_its_delete_keeps_the_blob`
through a `#[cfg(test)]` seam between the first look and the lock. POOL-3's
cosmetic tail rode along: `sweep_partials_in` reaps a crashed write's `.part`
under `blobs/` and `heads/` (`keys/` is not the pool's folder).

*Ugly but fine:* the 5 `expect`s are provably unreachable; poisoned-lock
handling fails safe on the paths traced; `now_secs`'s expect; `draw`'s `-inf`
corner (documented).

### 3.2 client/

**CLIENT-1 [DATA · high] `Landing::Fresh` conflict copies never re-home through the real `drain` path.** ⚑
`demote.rs:576-598` plans the fresh id and sets `copy.resource = fresh;
copy.base = None` — but the real caller `Journal::drain` (`journal.rs:848`)
builds its plan from `self.tail(user)`, entries *already in the log*, so
`push_op` takes its already-present branch (`journal.rs:1228-1244`) which by
its own doc "keeps its resource, base and queue position — only the value
moves". The rewrite is discarded. Every unit test proving Fresh works calls
raw `execute()` against an **empty** log. Scenario: edit note N offline; the
owner deleted N (or never replicated it); on reunion `drain` correctly plans
`ConflictCopy { landing: Fresh }` → the entry drains as an edit against a
version the owner doesn't hold → `NotFound` → `union::land` treats refusal as
"clears nothing" → queued forever; `Replayed.renamed` reports a rename that
didn't happen. Promises 2 and 6, on their production path.
*Fix (decision-light):* `push_op` gains a re-home: when the plan's landing
carries a fresh resource, the already-present branch rewrites resource+base
too (or `drain` removes+reinserts). Keep idempotent re-runs intact.
*Red test:* drive `Journal::drain` with a Fresh landing on a **populated**
log; assert the queue entry's resource actually changed and the entry clears
on the next drain. (The client reviewer offered to draft exactly this.)
*Fixed 2026-09-07 (`f594b00f`):* `Log::push_op`'s already-present branch
replaces the whole entry in place (resource and base too) — the op id is the
write's identity, the rule `replay` already kept on disk. Pinned by
`client/src/journal/tests.rs::a_note_the_owner_never_heard_of_is_re_homed_in_the_log_it_drains_from`
and `a_create_whose_id_the_owner_took_is_re_homed_in_the_log_too` (§6 item 3).

**CLIENT-8 [DATA · med] Covered ops of a run stay queued on the drain path; each lands with a stale base and mints a conflict copy per draft.**
(Found 2026-09-07 while fixing CLIENT-1.) `demote::plan` folds a resource's
run into its head (first op's id and base, last op's value) and `execute`
pushes only that head (`demote.rs`, `push_op(&run.op)`); `run.covers[1..]`
were never retired, and `Journal::drain` only acked `Replay::Duplicate`
steps. A stage's log holds one entry per op as they arrived (`accept_write`
folds nothing), and `union`'s `cargo` ships everything the queue holds.
Scenario: a phone drains forty successive edits to one note into a campsite
stage; on reunion the head goes home carrying the net effect, then the
thirty-nine drafts follow, each with the base the head just moved past →
`conflict` per draft (or `IdTaken` → re-planned `Fresh` → a fresh copy per
draft). Exactly the "paper-cut generator" `demote`'s module docs say
coalescing prevents, and `Journal::drain`'s own doc claimed the fold;
`forty_edits_to_one_note_are_one_write_home` asserted only the plan, so it
stayed green over this (P9). Promise 6 ("at most one conflict copy per
resource per reunion"), on its production path.
*Fixed 2026-09-07 (`d4b73fcc`):* `Journal::drain` acks `covers[1..]` of every
`FastForward`/`ConflictCopy` step out of the log as `Outcome::Dropped` — their
content landed under the head's op, not their own; `Dropped`'s doc-comment
names the case.
*Red test:* `client/src/journal/tests.rs::a_runs_drafts_leave_the_queue_when_its_head_drains`
— forty edits to one note and three to a moved note through `accept_write`,
then `drain`; one queue entry per note, only the heads in `Replayed.queued`
and in `cargo(held())`, and a reopen from disk agrees.

**CLIENT-2 [DEATH · med] The drain fires the entire queue before reading a single reply.**
`conn.rs:915-988`: `send!(…); mark_sent(…); continue;` per entry — `rx.next()`
unpolled until the queue is exhausted; `tx.send().await` (`:834`) can wedge
write-write against a peer waiting for us to read its replies. Fine at
handful scale; brittle for a stage's accumulated carry.
*Fix:* window the drain (N in flight, then read).
*Red test:* a reunion with a few hundred queued ops against a small
receive-window mock completes.
*Fixed 2026-09-07 (`a3e7450a`):* the drain is a sliding window.
`DRAIN_WINDOW = 32` journaled writes may sit unanswered; past that the session
falls through to its `select!` and reads replies, and every answer makes room
for one more send (`draining` stays set). 32 because the node answers each
frame before it reads the next, so what wedges is *replies nobody reads*
filling the node's send buffer — 32 replies are a few kilobytes, far under any
socket buffer, and enough pipelining that a slow link doesn't pay a round trip
per note. The mock grew a sized duplex pipe: 300 notes into 8 KiB wedged
write-against-write on a wire that never went silent. Nothing else in the
crate fires frames without reading. Pinned by
`conn::tests::a_reunion_of_a_few_hundred_notes_drains_through_a_narrow_wire`
(`--features conn`).

**CLIENT-3 [DEBT · med-low] `AWAITING_MAX` isn't durable.** `journal.rs:1401-1412`
trims in memory; replay (`:1580-1590`) rebuilds `awaiting` past the cap from
disk unless compaction happened to run. The guardrail is illusory across a
restart, and the redrain re-sends what was trimmed. *Fix:* record the trim (a
`Record::Trimmed` line) or cap during replay.
*Fixed 2026-09-07 (`6fde1547`):* the cap is applied during replay, per
`Durable` record, through one shared `trim_tail` the running log's
`trim_awaiting` also uses — the same drop in the same order `ack` made live,
so a reopen lands on the tail the dead process was holding. Chosen over a
`Record::Trimmed` line because a record of its own could tear, or never be
written between the in-memory trim and a crash — and then the cap is a
rumour again. No new record kind, nothing changes on disk, older builds keep
reading it. Pinned by `journal/tests.rs::the_tail_stays_bounded_across_a_reopen_and_what_was_let_go_never_goes_again`.

**CLIENT-4 [LIE · low] A renewed token is dropped if the socket dies between ask and answer.**
`conn.rs:813, 1934-1937`: renewal on a detached spawn; session exit drops
`renew_rx`, `renewal.asked` stays fresh so `may_ask()` (`:1907`) blocks for
`REFRESH_RETRY` (15 min) — a mount sits needlessly `SignedOut`. *Fix:* park
the fresh token on the `Renewal` struct, not the session channel.
*Fixed 2026-09-07 (`cb022f2c`):* the renewal's reply channel moved out of
`session` and into `run`, above the reconnect loop, so a socket that dies
between the ask at the home door and the door's answer no longer drops the
receiver — the answer buffers for the next session, which applies it. `Renewal`
grew a `pending` bit (`awaiting()`): a session that finds an ask still out
treats a `public` whoami as "renewing right now", not "signed out", so no
mount flashes `SignedOut` over a token already on its way, and none sits out
`REFRESH_RETRY` for a token that already arrived; the timer-arm ask site guards
on `!awaiting()`. Pinned by
`conn::tests::a_renewal_answered_after_its_session_died_is_the_next_sessions`
(a real-port `/auth/refresh` door whose answer is gated until session two; red
as a 5 s timeout, now 10 ms). Note for the gate: `agent test client` runs
without the `conn` feature — the conn tests need `cargo test -p client
--features conn`.

**CLIENT-5 [DEBT · low] Blob pins don't survive restart.** `blobs.rs:113-123`
rebuilds every slot `pinned: false`; module doc promises "never evicted"
(`:16`). *Fix:* persist pins (they're one bit per slot) or re-pin at mount.
*Fixed 2026-09-07 (`36aee921`):* pins persist. `BlobCache` writes the pinned
addresses to a `pins` sidecar beside the fanout (tmp+rename on every
`pin`/`unpin`, removed when empty) and `open` reads them back, marking those
slots — so a blob the person told the mount to keep is still kept, and skipped
by eviction, the next morning. There was no on-disk slot index to hang the bit
on (the hint above assumed one), so the sidecar is the minimal
one-bit-per-slot store. The module doc now matches (P10). Pinned by
`blobs::tests::a_pin_outlives_a_restart`.

**CLIENT-6 [DATA · low] Device key and token written in place, not tmp+rename.**
`secret.rs:87-93` — the only writer in the crate that skips the dance. A crash
mid-write corrupts the key → `DeviceKey::open` mints a new identity (`:214`)
→ device must re-enrol. *Fix:* use the same tmp+rename as journal/cache.
*Fixed 2026-09-07 (`a75ef851`):* `write_restricted_with(path, fill)` —
`create_new` + `0o600` on `<name>.tmp`, fill, `sync_all`, rename, dir fsync; a
failed fill removes its tmp and leaves the old file whole. Pinned by
`secret.rs::a_write_that_dies_halfway_leaves_the_old_key_whole` and
`a_leftover_from_a_killed_write_is_replaced_never_read`.

**CLIENT-7 [DEBT · info] Crash-redrain assumes chunk's `op_seen` ring outlives a seal cycle.**
`journal.rs:1380-1386` + `conn.rs:942`: acked-but-unsealed ops re-send on
reconnect trusting per-user dedup; if the ring evicted them, the write
double-applies. Small window; **name it** in a comment + a matrix cell rather
than redesign now.
*Named and hunted 2026-09-07 (`e6eb5ece`), then fixed in chunk (`fb319bc6`):*
the window is real and not small — chunk's `op_seen` is a ring of the last 256
ops per *user*, not per device, and `AWAITING_MAX` is the same 256, so a full
tail plus one write from the person's other phone has already evicted the
oldest tail op. Named at both redrain sites and on `AWAITING_MAX`. The matrix
cell `redrain_past_the_ring` (floor A, `fed/tests/conn_driver.rs`, over the
real wire): a create the ring forgot goes again and makes no second note —
green by accident (the door says `IdTaken`, `conn::remint` never re-mints a
tail entry); an edit the ring forgot went again and **minted a conflict copy
of its own content** — two notes where nobody had a conflict. Fixed where it
belongs: under CHUNK-3's guard, a stale base whose value *is* the note's
current value lands as itself — `Landed` with an empty diff, no `set_chunk`,
no history step, the socket answering `Applied` with a fresh `seq` and
recording the op so a third resend is a plain `Duplicate`. Not a merge:
nothing was combined; different words from the same stale base still
conflict. Pinned by both legs of the cell and
`chunk/src/db/tests.rs::a_stale_base_carrying_the_current_words_is_not_a_conflict`.

*Ugly but fine:* infallible-serialization `expect`s; `Cache`'s whole-file
rewrite ("costs a round trip, not data"); `Pocket::save` skipping fsync
(justified in-code). The journal core (append+`sync_data`, atomic compaction,
torn-line replay, disk-before-UI ack ordering) is genuinely solid — don't
touch it while fixing CLIENT-1.

### 3.3 dacru/

**DACRU-1 [DATA · high] Transient 4xx permanently drops journaled tree writes.**
`client/src/canon.rs:77` (`if status < 500 { … Refused }` — including 401,
408, 429) + `dacru/src/canon.rs:489-497` (a `Refused` op is acked
`Outcome::Dropped`, forgotten, and its spool swept, `:580-599`). Scenario:
laptop sleeps overnight, token expires; user drops files into `tree/` offline
(journaled, fsync'd — the promise held); wire returns; drain runs before the
token renews; every op answers 401 → dropped, spool emptied, next listing
reverts the view. Files vanish with only `warn!` lines — against the comment
two lines up: "silently dropping someone's mv is the thing this design exists
to prevent." 429 is the second trigger the moment a limiter fronts these
doors. The sibling upload path already classifies right
(`conn.rs:2547-2553`).
*Fix (five lines):* carve 401/408/429 out of `Refused` into the retryable
outer `Err`, exactly as `Posted::from_http` does.
*Red test:* drain against a mock answering 401 then 200 → op survives the 401,
lands on the 200, spool intact throughout.
*Fixed 2026-09-07 (`58cf1338`):* the taxonomy is a pure `classify(status, text)`
in `client/src/canon.rs`; 401/408/429 join the 5xx carve-out exactly as
`Posted::from_http` does. Pinned by
`client/src/canon.rs::a_transient_4xx_keeps_the_op_queued` and, end to end
against a scripted loopback door (`975172b6`),
`dacru/src/canon.rs::a_401_mid_drain_keeps_the_birth_and_its_spool` — the op
stays queued with its spool and backoff, then lands on the 200.

**DACRU-2 [DEATH · high] Blocking, deadline-free network I/O on the single FUSE dispatch thread.**
Every room call is `rt.block_on(...)` on the fuser thread (`hosts.rs:159-196`,
`canon.rs:239-273`, drain inside mkdir/rename/unlink/rmdir/release/listing —
`canon.rs:700, 758, 783, 813, 1011, 379`; `facets.rs:229-259` inside
mount-root readdir/lookup, `fs.rs:244, 941`). Underneath, `conn::get_raw` has
`CONNECT_TIMEOUT` on dial but **no timeout on `read_to_end`**
(`conn.rs:2472-2475`). One stalled GET freezes the whole mount for every
process; rate limiting makes the benign version chronic (a 20-file `cp`
serializes 40-60 round trips through `release()`). Ctrl-C then swallows the
unmount failure (`main.rs:529` `.ok()`) and the one-shot signal task never
fires again → `kill -9` + stranded mount.
*Fix (structural, two parts — decided §5-D9):* (a) a read deadline on
`get_raw`, first, as its own commit; (b) the rewrite: answer FUSE ops from
local state only and hand the wire to the syncer. The multi-threaded-fuser
stopgap is rejected — it converts freeze-risk into poison-risk and keeps
`block_on`.
*Red test:* a mock door that accepts and never answers → `ls` on the mount
returns (EIO) within the deadline; Ctrl-C unmounts.
*Fixed 2026-09-07 — (a) `971d52c0`, (b) `7a58c1b5` `a2797717` `70ccec7f` `55281c3f`:*
D9 as decided; the design is in `dacru/src/courier.rs` / `drain.rs` / `sync.rs`'s
module docs and `docs/dacru.md` ("The syncer owns the wire; a syscall never does").
(a) every hand-rolled HTTP answer in `client/src/conn.rs` reads under an *idle*
deadline, `READ_IDLE` = 30 s (idle, not total, so big blobs still stream); a source
pin says no bare `read_to_end` remains. (b) the FUSE thread holds the rooms
(`HostsRoom`, `TreeRoom`, `FacetRooms`) as pure projection state plus a `Courier`
handle and a `Waiting` stash — no runtime, no socket (`the_rooms_never_touch_a_socket`
scans the room files for `block_on`/`tokio::runtime`/`get_raw`). The syncer's runtime
owns the wire: `courier::Runner` runs fetches as tasks with in-flight dedup and a
per-door backoff; `drain` owns the tree room's journal+spool queue and drains it FIFO
on its own task (doubling backoff 5→60 s, nudged by ops, poked on `Online`). A read
that needs the wire hands over a `Fetch` and waits `PATIENCE` = 10 s once, then
`RECHECK` = 1 s per re-ask; past that the syscall answers `EAGAIN` (still on its way —
not `EIO`, which is the wire failing) and the fetch keeps going; a held listing answers
stale at once and refreshes behind; during `WIRE_BACKOFF` (5 s) errands answer "down"
without dialing. Writes journal, nudge, return; an outbox line leaves only after the
new, additive `Handle::write_journaled` answers (this closes DACRU-3's residual window
— an *answered* async push, not a synchronous one); a chunk delete retries like a
write (401/408/429/5xx/transport keep the line, `OUTBOX_RETRY` 30 s or sooner on
`Online`; a final 4xx drops it and resyncs). Ctrl-C prints an unmount failure and
every further signal retries. Pinned by `every_op_returns_when_the_node_stalls`
(tree), `every_read_returns_when_the_node_stalls` (hosts),
`a_stalled_door_answers_wait_within_the_patience`,
`a_queue_from_the_last_mount_drains_on_its_own`, `a_second_ctrl_c_tries_the_unmount_again`
(the stalled-door ones hung before). dacru 91 → 105 tests; the `mount_*` its settle
with an explicit `drain()` where they used to assert landing right after an op
returned (the old inline-drain contract). Caveats: `sync.rs` has no unit tests, so the
ack window and delete retry are pinned by `write_journaled`'s contract; a blob bigger
than ~10 s of link needs a second `open` until `dacru pin` (M3); `Waiting` stashes are
evicted after 60 s.
Found by the gate (`e9fb5f38`): the D9 drain had opened a durable-ack loss of its
own — `release()` spooled the bytes, then journaled the `link` line in a second hold
of the queue lock, and the drainer's end-of-pass `sweep_spool()` (keeps the spool to
what queued links name) could fall exactly between the two and delete the just-spooled
file; the `link` then drained as `send_blobs`' local refusal, was acked `Dropped` with
a `warn!`, and the other machine never saw the file (the flaky
`mount_tree::two_machines_see_one_edit`, 1 in 3). `TreeQueue::push_link` now spools
and journals in one hold, and the sweep takes the same lock. Pinned by
`dacru/src/canon.rs::a_sweep_between_the_spool_and_the_line_cant_take_a_birth`. Still
a silent-drop path, named: `send_blobs` treats a locally unreadable spool file as the
node's final refusal — reachable now only through real disk trouble.

**DACRU-3 [DATA · high] fsync/close acked while the write sits in an in-memory channel; a dead syncer black-holes saves.**
`fs.rs:802-804` (fsync) and `fs.rs:94-98` (`self.actions.send(a).ok()`) reply
OK once the `Action` is on an unbounded mpsc; it reaches the fsync'd journal
only when the syncer drains it, and that loop blocks for whole
`on_action`/`resync` awaits (`sync.rs:258-338` — minutes under rate limits).
Kill in that window: acked fsyncs gone. Worse: the sync thread boots with
`Journal::open(...).expect(...)` **after** the mount is up (`main.rs:534-538`)
— if it panics, the mount keeps serving, `.ok()` swallows the closed-channel
error on every save, success forever, no badge.
*Fix:* journal-append synchronously before acking fsync/close (the journal is
the cheap, local part); open the journal *before* mounting; a closed actions
channel must fail the FS op (EIO), not `.ok()`.
*Red test:* kill the syncer task, write+fsync a file → the op is in the
journal anyway (or the fsync errored); process restart replays it.
*Fixed 2026-09-07 (`49f6e3ec`):* `dacru/src/outbox.rs` — an `Outbox` over a
`client::journal::Journal` at `data/outbox`; `DacruFs::act` appends the
`Action` there on the FUSE thread and answers errno on failure (a closed
channel is `EIO`, never `.ok()`); the syncer takes a `()` nudge and drains the
outbox (`carry_out`) at startup and per nudge, acking each line after
`on_action`; `main.rs` opens the outbox, device key and conn journal *before*
the mount (clean exit 1 on failure); `dacru status` counts the outbox as
waiting. `docs/dacru.md` gained "The ack is the journal". Pinned by
`outbox.rs::a_dead_syncer_cant_black_hole_a_save` and
`the_line_is_down_before_the_nudge` (the red here is structural: the old
`act()` swallowed the closed channel behind fuser's reply types, so there was
no seam to assert against until the outbox existed). Residual window for D9:
the syncer hands a `Write` to `Handle::write` (a channel into the conn home)
and acks the outbox line at once, while the conn home's own journal push is
still async — closing it needs a synchronous push in `client/src/conn.rs`.

**DACRU-4 [DEATH · med-high] Unbounded allocations: quota misses uncommitted bytes; offset arithmetic can abort.**
`world.rs:531-537` (`ensure_room` sums only `queued`, populated at commit
`:711, 747`) — dirty buffers are unmetered, so `cp big-file chunks/x.md`
holds it all in RAM. `world.rs:580` / `canon.rs:924`
(`offset as usize + data.len()`) + truncate's `buf.resize(size as usize)`
(`world.rs:591`, `canon.rs:914`): one sparse write or `truncate -s 1T`
attempts the allocation → abort → the whole process dies, taking every
memory-only local/draft with it.
*Fix:* meter dirty bytes in `ensure_room`; cap single-buffer size; checked
arithmetic answering `EFBIG`/`ENOSPC`.
*Red test:* `truncate -s 1T` → `EFBIG`, process alive; oversized `cp` →
`ENOSPC` at the metered cap.
*Fixed 2026-09-07 (`0687949c`):* dirty bytes are metered in `ensure_room`, notes are
capped at `MAX_NOTE` = 16 MiB, the tree room's open buffers are bounded under `HOLD` =
1 GiB, and every `offset + len` / `resize` goes through checked arithmetic that
answers `EFBIG` / `ENOSPC` instead of aborting. Pinned by tests that were red with
`Ok(1)` where `ENOSPC` was owed and SIGABRT ("memory allocation of 1099511627776
bytes failed") on `truncate -s 1T`.

**DACRU-5 [DATA · med] Rewrite journals `Rm` before `Link`; a mid-release failure deletes both versions.**
`canon.rs:985-1008`: old entry's `Op::Rm` lands first; if the `Link`'s
`journal_op` fails (quota, `:442-445`) the buffer is already dropped (`:969`)
and the orphaned `Rm` still drains — the server deletes the old version, the
new one never existed. *Fix:* journal `Link` first (or a single compound op);
only journal `Rm` after `Link` durably landed.
*Red test:* inject journal failure between the two → old version survives.
*Fixed 2026-09-07 (`975172b6`):* Link-first is not viable — kurji's `tree/link`
answers 409 on an existing name — so it is the compound op:
`Op::Link { rewrite: bool }` (serde-default, skip-if-false; old journals read
unchanged), drained bytes → `rm` (refusal tolerated) → `link`; in `release` the
journal line lands before any local state changes, and a refusal removes the
spooled bytes. Side fix so "the old version stands" is true: `write()` /
`truncate()` no longer mutate `node.size`; `meta_of` reads the open buffer.
Pinned by `dacru/src/canon.rs::a_rewrite_the_journal_refuses_leaves_the_old_version_alone`,
`a_rewrite_drains_as_one_op_bytes_first`, `a_rewrite_retried_after_its_rm_landed_still_links`.

**DACRU-6 [DATA · med] `watch` never retries a failed send while the folder stays quiet.**
`ingest.rs:281` writes the manifest before sending; `watch.rs:159` gates the
send on `first || changed > 0 || !deleted.is_empty()` — a transient wire
failure on the pass that saw new files means those files stay unsent until
any other change or a restart. *Fix:* persist a "sent up to" watermark
separate from "hashed", retry while they differ.
*Red test:* fail the send once, run another quiet pass → it sends.
*Fixed 2026-09-07 (`12df38b2`):* the watcher keeps a "sent up to" mark beside
each folder's manifest — `ingest/<key>/sent.txt`, the blake3 fingerprint of the
manifest bytes (re-runs write the manifest byte-identical, already pinned) —
written atomically only after `send` answered; a mark that fails to land is
`.ok()`'d on purpose (the failure direction is one more send, cheap under the
have-protocol). `pass_dir`'s gate is now `first || pending` where `pending =
fingerprint(manifest) != sent mark`, which subsumes the old `changed > 0 ||
!deleted.is_empty()` (any hashed file or deletion changes the manifest bytes),
so the CLI's "next pass will try again" line is true; a retry says `<root>: N
files up — the ones that were waiting.` and `files_today` counts `max(changed,
sent)`. Siblings checked: `send::run` and `adopt.rs` are one-shot ceremonies
that end with "run it again" — not P6 instances. Pinned by
`watch.rs::a_send_that_failed_goes_again_on_the_next_quiet_pass`.

**DACRU-7 [DATA · low-med] `commit()` mangles non-UTF8 via `from_utf8_lossy`.**
`world.rs:637` — bytes the kernel acked verbatim become U+FFFD at commit,
silently; reads flip at release. *Decided (§5-D7):* refuse at `write()`
with EINVAL — validate incrementally with a carry-over tail so a multi-byte
char straddling two `write()`s doesn't false-positive. Contract named in
`docs/dacru.md`.
*Fixed 2026-09-07 (`4caa3d4e`):* `write()` and `truncate()` growth are judged
**before** the buffer is touched, on the merged window: `stays_text(buf,
offset, data)` walks back to the char before the splice (one a previous write
may have left half-written), forward over the continuation bytes after it,
pads one NUL for growth past the end, and `from_utf8`s that window — `Ok`, or
an unfinished char that reaches the buffer's true end, is text; anything else
is `EINVAL` and nothing moves, so `cp` of a binary into `chunks/` fails at its
first bad write and births nothing. Linear in the write. The buffer invariant
is stated: valid UTF-8 up to, at most, a char half-written at its very end;
`commit`/`try_birth` use `text_of` (`from_utf8` + a debug assertion), no
`lossy` left on the note path. One shape forced by the seams: `fs.rs::flush`
is a no-op and the kernel ignores `release`'s errno, so a save takes the text
it has and a half-written char waits in the buffer for the write that finishes
it — one nobody finishes is dropped at the last close with a `warn!`. The
tree room takes any bytes, pinned. Six `world.rs` cells, five red first.

**DACRU-8 [LIE · low] Sync TOCTOU flicker + the value-ping's stale hash.**
`sync.rs:357-391` (dirty-check, await, upsert — a local save in between is
transiently clobbered in view; journal still delivers) and `sync.rs:402-416`
(value ping updates `note.value` but not `value_hash` → next save carries a
stale base → avoidable server-side conflict fork). *Fix the hash half; the
flicker can wait.*
*Hash half fixed 2026-09-07 (`9fb26c79`):* post-rewrite the site is
`sync.rs::on_message`'s `(["chunks", id, "value"], Some(raw))` arm. The ping's
application moved into `World::apply_owner_value(id, value) -> bool`: it
refuses a dirty note (whose truth is local until the owner answers), otherwise
takes the value *and* sets `value_hash = fnv1a(value)` — chunk's own hash,
pinned by `fnv1a_matches_the_servers_value_hash` — under one lock hold instead
of two. Comments moved to the arms they describe (P10). The flicker half
(`refresh()`'s dirty-check → await → upsert) survived the D9 rewrite unchanged
and stays deferred. Pinned by
`world.rs::a_value_ping_moves_the_base_the_next_save_rides` and
`::a_value_ping_never_lands_over_a_dirty_note`.

**DACRU-9 [DEATH · low] Pagination loop lost its guard.** `canon.rs:389-406`
loops forever on a hostile `more=true`/empty page; `hosts.rs:292-295` has the
guard, canon lost it. *Fix:* copy the guard.
*Fixed 2026-09-07 (`5671e63a`):* both rooms guarded — `hosts.rs` had only the
empty-page half; the same-page case was unguarded there too. Pinned by a scripted
door answering `more=true` with an empty page, and one repeating the same page,
under a watchdog.

*Ugly but fine:* `lock().unwrap()` in `fs.rs` (single-threaded dispatch dies
before poisoning matters — and dispatch stays single-threaded under §5-D9);
rename-over-existing answers `EPERM` (deliberate anti-clobber, confirmed
§5-D8 and named in `docs/dacru.md`);
parent cycles vanish from `chunks/` but stay reachable via `.by-id/`.

### 3.4 federation / wire / spine (`common/` + `slepau/talebox/src/fed/` + `slepau/auth/src/fed.rs`)

**FED-1 [DEBT · the big one] Promise 5 is still open: the family key never travels.** ⚑
`first_boot.rs:148` runs `ensure_pool()` before the join; `pool/src/lib.rs:549`
mints a **fresh random `family.k` on every joiner**. Nothing replaces it: the
`Wire` enum (`wire.rs:95-100`) has no key message, the join is three HTTP
calls (`fed/join.rs:60-63`), gossip carries docs/heads/watermarks only. Yet
`keys_for(tier, wired=true)` (`auth/fed.rs:1179-1184`) tells the admin the
key travels "over the enrolled channel" — a channel that cannot carry it —
and the pinning test asserts only `file.is_file()` (`join_ceremony.rs:516`),
true of the wrong key. Every member-tier join yields a box that seals its own
data but can never unseal the household's; member/blind is void until a human
hand-copies the key, and the UI hides that. (`with_wire` did gain its
production caller — `auth/serve.rs:72` — so the *doc*-delivery half is
closed; the key half regressed from named workaround to named lie.)
*Fix (decided §5-D1):* carry the key sealed to the joiner's node key over
the enrolled wire at approval time, gated on the tier the just-signed doc
records — no admin-carried kit, and **no interim patches**: `keys_for` gets
honest by the key actually traveling, not by rewording. Rewrite the test to
assert **key equality with the root's `family.k`**. `promises.toml` pending
added (2026-09-06).
*Fixed 2026-09-07 (`084d8226`, D1):* the wire carries a fifth message,
`Wire::Key(SealedKey)` — the 32-byte family key sealed to the recipient's node
key (ephemeral X25519 against the Ed25519 key in Montgomery form →
`blake3::derive_key` → XChaCha20-Poly1305 with sender ‖ epoch ‖ recipient under
the tag; `FamilyKey::seal_for`), the envelope Ed25519-signed under its own
domain. No new dependency: `ed25519-dalek`'s `to_montgomery` and `mul_clamped`
suffice. `Ceremony::approve` hands it to the wire right behind the doc **iff
the tier the signed doc records is member/root** (`offer_family_key`) — a blind
holder never has a message built. A joiner is never on the wire at approval
(no doc to dial with), so **the retry is the beacon**: `Beacon::family_key`
carries a keyed-blake3 fingerprint of the key the box seals under, and the box
holding `root.k` answers any member-tier peer whose fingerprint differs with
the sealed key on that connection (`Node::offer_key`, once per beacon, until
they agree; the receipt is a beacon with the new id). `Node::take_key` believes
only a sender the doc records at root tier, signed by the key the doc records,
sealed to itself; a `root.k` holder never takes one. `Pool::take_family_key`
installs it (tmp+rename, `0o600`, and in memory behind a `RwLock`) and
**retires** the minted key as `family.k.retired` for unsealing only — refusing
on a pool with history would strand every joiner, since a box seals empty DBs
at boot before any key can land; a second, different key is refused out loud
with a `fed_key` vreji record. `keys_for` lost its `wired` flag and its
"workaround" comment; the invite defaults to blind and the approval screen
says `This machine will be able to read everything in the pool.`; first boot
prints `Family key: arrives over the wire, sealed to this box.` §6 item 1's
acceptance test asserts byte equality with the root's `family.k` (red in
1.56 s before). Pinned by twelve cells across `pool/src/seal/tests.rs`,
`common/src/wire/tests.rs`, `slepau/talebox/src/fed/tests.rs`,
`slepau/auth/src/fed/tests.rs` and the `it`. Found on the way — **FED-11**: a
product join records no addresses in either doc entry, so no wire forms until
an operator signs one in (every lane works around it by hand); see its entry.

**FED-2 [SEC · high-blast/low-likelihood] An unverifiable doc at boot fails open.**
`serve.rs:210-218`: any `fed::open` error (unreadable `root.pub`, torn
`doc.json` — `federation.rs:642, 724-733` propagates) logs "No federation
wire" and boots `node = None` → every fence is `Fence::solo` →
`fenced::check` returns `Ok` unconditionally (`fenced.rs:147`). An ex-owner
whose doc file rots reboots as "a federation of zero that owns everything"
and acks writes into datasets it signed away. Peers refuse its foreign heads
(`pool/src/head.rs:684-697`) so damage is stranded-writes + misrouted clients,
not poisoned lineage — still promise-2-adjacent. `DocSource`
(`doc_source.rs:110-117`) already embodies the right philosophy.
*Fix:* distinguish "no doc has ever existed" (solo is correct) from "a doc
exists and can't be verified" (fail closed: boot refuses, or boots fenced
read-only with a loud sentence).
*Red test:* corrupt `doc.json` on an enrolled box → boot does not ack writes
to signed-away datasets.
*Fixed 2026-09-07 (`80db06c0`) — fenced, not refused:* `Fed::held_a_doc`
says whether `fed/doc.json` or `fed/epoch.json` is anything but `NotFound`
(unreadable is held, P1). On `fed::open`'s error with a held doc, `serve.rs`
installs a `Plane` over `Fed::closed(pool_root, why)` and no wire: `doc()` is
`None` (every id routes locally) and `Fence::check_dataset`/`verdict` refuse
every write with `why` (a `Fenced.why` field, `Display`ed) — `DocSource`'s
rule is "keep serving under the safe state, never widen who may write", and
one boot line in the ceremony voice, the same sentence in the 409. A box
that never held a doc boots solo as before. **The session cutover
sharpened this (2026-09-11):** the record is the session CA
(`auth::session`), so a box with a torn record mints and verifies
nothing — it is fenced *and* session-less, not one you can still sign in
to and read. Only a pen-move fence (a readable doc) serves reads; the
unreadable-doc fence closes the authenticated doors too. Pinned by
`tests/it/fed_boot.rs::a_doc_that_cant_be_read_boots_the_box_fenced_not_solo`
(a real process; PUT answered 200 before; its session half asserts a fresh
login and a pre-tear cookie are both refused) and two `federation/tests.rs`
cells. Not done: no vreji row for the closed refusals; auth's federation
screen calls a closed box "on its own" (named in `docs/ui/auth.md`); and
zarci, on the spine but mounting no `Fence`, still takes writes on a fenced
box — as it does on any pen move today, so not a regression, but the gap is
its own.

**FED-3 [SEC · high-blast] `fence_owner` accepts any enrolled responder as the old owner's confirmation.**
`transport.rs:974-1009` (`push_to`): dials the old owner's addrs, returns
`Took::Epoch` on any beacon with `epoch >= next` — **never checking
`peer.name == name`**. The persistent dialer has exactly that check
(`transport.rs:669-678`, with an error message proving misrouted addrs
happened). A stale addr answered by any other enrolled box makes `checkout`
report "confirmed" (`transport.rs:922-935`) while the actual old owner never
saw the doc — the two-pen outcome the `Took` type exists to prevent.
*Fix: one comparison.* *Red test:* wrong peer answers the push → `checkout`
does not report confirmed.
*Fixed 2026-09-07 (`cc695e29`):* `push_to` takes the owner's name and refuses
`peer.name != name` (the dialer's sentence shape); a confirming beacon must
also carry `node == name`. Pinned by
`fed/tests/identity.rs::a_checkout_is_confirmed_only_by_the_owner_it_named`
(an enrolled impostor at the owner's address confirmed before) and
`::the_owner_answering_its_own_address_confirms_the_checkout`.

**FED-4 [DATA · med] The flip's fencing windows strand un-journaled writes.**
(a) Same box: CLI `checkout` fences the *CLI* process (`doc.rs:1287-1295`
skips delivery); the daemon reloads only in the beacon loop
(`transport.rs:734`, 20 s) — services ack writes for ≤20 s after the new
owner is armed. (b) Cross box: the web flip is fire-and-forget over a
droppable broadcast (`auth/fed.rs:550, 370-380`; `WIRE_QUEUE` lag drop
`transport.rs:357-359`), repaired only at the next beacon — and the divergent
tail an ex-owner accepts in the window is *not journaled anywhere*
(`fed/node.rs:736-745`: "this replays nothing, every time"). Acked writes
strand with no conflict copy — the quiet cousin of split brain.
*Fix:* (a) CLI checkout signals the daemon (a file the beacon loop watches is
already there — touch it synchronously; or a local socket nudge). (b) The
flip must get delivery confirmation from the *named* old owner (FED-3's
check) before the new owner opens, or the ex-owner's fence window must
journal what it accepts so `demote()` has something to replay.
*Red test:* flip while the old owner has an in-flight write → the write
either lands pre-fence, is refused, or comes back as a conflict copy — never
silently stranded.
*Named 2026-09-07 (from SOCK-1's fix):* the socket loop's `Lagged` re-check recovers a
skipped `close_for_users` (a revocation moves the watermark, so `valid()` sees it) but
**not** a skipped `close_all` from a pen move — nothing in `valid()` knows about the
doc. Same window as (b); take it with FED-4.
*Fixed 2026-09-07 (`cc695e29`), all three:* **(a)** the wire can't carry a
self-nudge (`verify_proof` refuses our own key), so `checkout`'s quiet case
POSTs the signed doc as a `Bundle{doc}` to the node's own union gossip door on
loopback, signed with the node key like any hop; that runs `Node::take_doc` —
accept, session close, demotion — and the answer's epoch is the confirmation
(`Nudged::Took`), bounded at 15 s; nobody at the door → accept on disk and
say "the node takes the doc at boot"; a node that answers and doesn't take it
→ refused like an undeliverable peer (`--dead` overrides). Found and closed on
the way: the beacon loop's re-read only *enrolled* — `Node::reread_doc` now
closes moved sessions and demotes when the epoch moved, so `doc sign --file`
from another process is a delivery too. **(b)** `Gossip` gained
`fence_owner(name, doc, signed)` (`Node` implements it: the transport for a
peer, in-process `take_doc` when the old owner is this box — also a hole in
the one binary, where auth's own `Fed` is not the node's); `Ceremony::flip` is
async, mints epoch+1 by hand, fences the *named* old owner, and only then
accepts and pushes; a silent owner refuses with nothing written and nothing on
the wire; attested `dead`, it dials nobody and says so (`FlipPlan.fenced` —
made true in `c7265359`; the flip dialed first before that). The review pass
then closed the FED-9 seam through this door: `flip` plans on the doc's own
epoch and accepts through `Fed::accept_from_base` under the hold, refusing a
doc that moved meanwhile instead of tiebreaking an approval away — and
`Ceremony` shares the node's `Fed` now (FED-11), so "auth's own `Fed` is not
the node's" no longer holds. The CLI's half followed: `doc checkout` plans on
the doc in force, refuses before any dial if the fence moved, accepts from
that base (raced, it names both epochs and says "run this again from the doc
in force" — in the red run the checkout won the tiebreak and an enrollment
vanished), and `--dead` dials nobody
(`it/doc.rs::a_checkout_raced_by_an_approval_is_refused_and_nothing_is_forked`,
`doc.rs::tests::dead_dials_nobody`). **(c)** a
`PenWatch` (the owner of `conf.pool_dataset` at open vs now) joins the
credential at the socket's three re-check points, so a pen move the socket
lagged past still closes. Pinned by `it/doc.rs::checkout_fences_the_node_running_here_before_it_returns`
(200 → 409), `fed/tests.rs::a_pen_that_moved_on_disk_closes_sessions_when_the_node_rereads_it`,
`auth/src/fed/tests.rs::a_flip_whose_old_owner_never_confirms_signs_nothing`,
`common/src/socket.rs::a_pen_move_the_socket_lagged_past_still_closes_it`, all
red first. Not done, by ruling: the ex-owner's fence window still journals
nothing — walkthrough 4's replay tail is kept degraded, re-ratified
2026-09-07 in `talebox_federation.md` and `test fed`'s pending line.

**FED-5 [SEC · med] Beacon identity is self-declared.**
`fed/node.rs:306-316`: `heard()` keys peers by `beacon.node`, ignoring the
handshake-authenticated `from`; `verify_proof` (`wire.rs:409-439`) checks
enrollment, not tier. A blind holder (the "semi-trusted relative" tier) can
keep a dead node out of the down set (blocking stage journaling via `Reach`,
`node.rs:578`), fake `live_peers` for flip deliverability
(`auth/fed.rs:612-619`), and inflate `wave_ready` (`gate.rs:82-85`) to
release an owner ahead of its readers. Beacons/pings are also the two
unsigned kinds — same applies to an on-path attacker on a plaintext hop.
*Fix: one comparison in `heard` (beacon.node must equal authenticated from).*
*Fixed 2026-09-07 (`cc695e29`):* `Node::heard(from, beacon)`: `beacon.node !=
from` → warn, answer nothing, record nothing; peers are keyed by `from`.
Pinned by `fed/tests/identity.rs::a_beacon_in_another_nodes_name_is_not_that_nodes_heartbeat`
(red: `c` was filed off `b`'s link). FED-1's key offer rides the same arm
with the authenticated `from`.

**FED-6 [DEATH · med] A black-holed peer wedges its pair.**
`transport.rs:296-379`: no write deadline, no keepalive (`:554` sets only
nodelay); `send().await` wedges on the kernel's ~15-30 min retransmission
timeout, holding the `Links` claim, so the recovered peer's fresh dial is
dropped as "a second connection to {name}; one per pair" (`:298-303`).
Down-detection fires, so the cost is a long needless wire outage + delayed
stage drains per event.
*Fix:* TCP keepalive + a write deadline; and/or let a fresh authenticated
dial *replace* a wedged link rather than be refused.
*Fixed 2026-09-07 (`272fb75d`):* `WRITE_SECS = 30` in three places — `tune()` on the
dialed socket (keepalive idle 20 s / probe 5 s / 3 retries, and `TCP_USER_TIMEOUT` 30 s
on linux/android — the real detector, since beacon bytes are always in flight), the
pump writer (a frame not gone in 30 s drops the sink and aborts the reader, so the
session hears `None`), and `Link::send` (30 s on a full outbox → `false`; a failed
opening beacon now ends the session instead of idling). `STALE_SECS = 40` (two
beacons): `Links` is a map of slots with a serial, a `heard` instant and a watch; a
fresh authenticated claim beside a slot silent ≥ 40 s takes it over (the old
session's `held.taken()` fires), a claim beside a talking slot is refused as before;
`holds()` unchanged. `socket2` joined the workspace deps (already in the graph).
Pinned by `slepau/talebox/src/fed/tests/transport.rs` (five tests; four red before).
Correction to the evidence above: the session's `send().await` sits behind a
256-deep mpsc and would only block after ~85 min at beacon cadence — the wedge is the
pump writer stuck in the kernel's retransmission tail while the session idles on
`recv`; `TCP_USER_TIMEOUT` plus the pump deadline is the detector, the session-level
deadline the floor. Not in the ratified shape and left for Phase 4 if wanted: an
app-level wedge (peer kernel alive, process hung) is caught only by the replace rule;
and the accept side's socket is hyper's behind nginx, untuned — `stream.part`'s
`proxy_read_timeout`/`proxy_send_timeout` are part of that contract.

**FED-7 [DEBT · low-now/nasty-later] A doc that outgrows 4 KiB silently kills wire propagation.**
`wire.rs:71` (`WIRE_MAX_BYTES=4096`) enforced at encode; `send` logs "Not
sending a doc" and carries on (`transport.rs:388-391`); nothing checks size
at sign time (`federation.rs:807-819`), no test pins "a full doc fits". At
~10-12 nodes the fleet looks healthy (beacons flow) and stops converging on
epochs. *Fix:* `fit()` at sign time (refuse or chunk the doc); a test that
signs a max-fanout doc and asserts it encodes under the ceiling.
*Fixed 2026-09-07 (`80db06c0`):* `SignedDoc::sign` (not only `Fed::sign` — it
covers `checkout`'s direct call) ends with `fits_the_wire()`: a `Wire::Doc`
over `WIRE_MAX_BYTES` is `Refused` naming the byte and node count, and
`Fed::sign` refuses before writing (epoch and fence unchanged). Found on the
way: **17 realistic nodes** (one addr, household, member) is the actual
ceiling; the test pins ≥ 12, `wire.rs`'s "family-sized… room to spare".
Pinned by `federation/tests.rs::a_doc_is_refused_at_signing_time_the_moment_it_outgrows_the_wire`.

**FED-8 [DATA · low-now/high-when] The spine seal has no inner version fence; the boot ladder boots empty over what it can't parse.**
`spine/seal.rs:70` treats any `spine_seal` value as v1 (`EnvelopeIn` doesn't
deserialize the version field); promise 10's "old code never reads data from
the future" is enforced only at the pool-head layer (`init/mod.rs:174-181`).
An unparseable envelope hits `boot.rs:82-85` → `None` → falls through to
legacy backups → **empty default**, and reseals over the head within the hour
— exactly what `boot.rs:25-28`'s `# Panics` comment promises can't happen.
*Fix:* a version field inside the envelope, refused when future; unparseable
envelope = refuse to boot that service (the panic the comment promises), never
the empty-default fallthrough.
*Red test:* seal an envelope with a bumped inner version → old code refuses;
corrupt the envelope → boot refuses rather than reseals empty.
*Fixed 2026-09-07 (`e9d3629b`):* `seal::fold_pool_head` reads `spine_seal`
off the raw value **before** folding a field and refuses a number above
`SPINE_SEAL_FORMAT` as `HeadError::FromTheFuture { format, reads }` (promise
10's refusal, one layer inside the pool head); torn bytes are
`HeadError::Parse`. `boot::pool_head` no longer answers `None` for a head it
holds and can't fold: it refuses in `init::refuse_the_future`'s voice for both
cases, so the ladder walks on to backups/default only for a box with **no**
head — the `# Panics` doc now says exactly that (§6 item 5, P10). Pinned by
`spine/seal.rs::an_envelope_from_a_newer_build_is_refused_by_name` and three
`spine/boot.rs` cells (the legacy-backup path still boots a box with no head).
The sibling `common/src/init/mod.rs::pool_head` (the plain ladder) closed in
the review pass: `refuse_torn` panics in the same voice for a verified head
that doesn't parse, so both ladders refuse a head that exists and can't be
read and only a box with *no* head walks on to backups/default (pinned by
`init/mod.rs::a_verified_head_that_doesnt_parse_refuses_to_boot_rather_than_starting_empty`).
Still named, one layer down: `init::pool_head_bytes` answers `None` when
`restore_head` fails for a reason other than the future (a missing blob, a
wrong key) — the same P1 shape, for both ladders.

**FED-9 [DEBT · low] `Fed::accept`/`sign` aren't serialized; concurrent approvals both sign epoch N+1.**
`federation.rs:761-819`: no lock across `seen_epoch → write → adopt`; plus
the fixed-name `.part` (`federation.rs:827`) is a CLI+daemon interleaving
hazard feeding FED-2. One enrollment silently vanishes. *Fix:* serialize
sign/accept behind one lock + unique part names (rides P4's flock work).
*Fixed 2026-09-07 (`80db06c0`), with one addition:* `Fed::accept`/`sign` run
under `Hold` (mutex, then `DirLock::take(<pool>/fed)` — `fed/`, not the pool
root, or `apply → Heads` would self-deadlock on the second OFD); `write_json`
uses `pool::store::part_of`. The lock alone left the harm intact — the second
approval would sign N+2 *from a stale base* and the first enrollment still
vanished — so `sign` also reads `doc.doc_epoch` as the base and refuses `base <
epoch on disk` ("The placement doc moved to epoch N+1 while this change was
being made… Start again from the doc in force."); `0` claims no base; no doc
on disk takes anything. Pinned by four `federation/tests.rs` cells
(`concurrent_approvals_never_both_sign_one_epoch_and_none_vanishes` — eight
handles, eight rounds; `an_approval_based_on_a_doc_that_moved_is_refused_not_signed_over_it`;
the part name; a wiped doc re-bootstraps above its fence).

**FED-10 [DEBT · low] Gossip watermark counter is a file mtime; `Ping::hops` is inert.**
`gossip.rs:189-195` + `<=` refusal on absorb (`:224`): a clock step-back or
same-second rewrite strands the newest revocation at peers. `wire.rs:651-654`:
nothing increments `hops`, so the documented loop "belt" catches nothing —
loop safety rests wholly on the `Recent` set. *Fix:* a monotonic counter in
the file body; either wire `hops` up or delete it and fix the comment (P10).
*Fixed 2026-09-07 (`18acd3f4`), hops kept and wired:* `revoked.json` is
`{"counter","table"}` (`gossip::Revoked`); a bare table still reads, its
counter seeded once from the file's mtime — what the old pen handed out last,
so the first counted write lands above every peer's held copy instead of at 1.
`RevokedEdit` is the one read-modify-write: `flock` on `revoked.lock` beside
the file (`std::fs::File::lock`, no new dep), held from read to rename;
`write()` bumps, `write_at()` takes the absorb's `max(held, carried)`.
`absorb_watermark` splits into the trust half and `absorb_verified`; it orders
on the counter alone and max-merges the file's counter, so a pen that moves
to another box hands out above the old one. `SignedWatermark.secs` → `counter`
with `#[serde(alias = "secs")]` — the same eight bytes under the signature, so
an old pen's watermark verifies at a new peer; a new pen's at an old peer is
refused (delay, never rewind) until it upgrades. auth's `publish`/`merge` go
through `RevokedEdit` (AUTH-2's seam is gone; `Revoked::fold` is the one
max-fold), a fold that moves nothing writes nothing, and the reload stamp is
`(mtime, ctime, ctime_nsec)`, so a `chmod` is a change and a failed read is
retried. **Hops:** `ResourceMessage.hops` (0 born here, 1 after delivery),
`From<Ping>` is the one increment, `broadcast_ping_from` refuses `hops > 0`
whichever handle is asked — the belt holds where the delivered-id braces (one
handle) don't. Pinned by six `gossip.rs` cells, `wire/tests.rs::a_delivered_ping_never_goes_back_out_past_a_handle_that_never_saw_it`
and two `auth/validate/tests.rs` cells. Promise 17's pending now says exactly
what travels: the close crosses at once as a wire ping; the refusal follows as
the signed watermark on the **union gossip hop** (`union::gossip_sweep`, ≈ 5
min idle) and every pocket exchange — never beacons, never promise 16.

**FED-11 [DEBT · med] A product join records no addresses, so no wire forms without an operator's hand.** (found by FED-1, 2026-09-07)
`Doc::bootstrap` wrote `addrs: vec![]` for the founder; `fed/join.rs::post_join`
sent `"addrs": []` whatever the box knew; `transport.rs::should_dial` answers
*false* both ways for two empty lists. So after a product join nobody dialed:
no beacons, no heads, and the family key FED-1 just made travel never left.
Every lane worked around it — the `it`'s `north_with_a_door` re-signed north's
doc by `doc sign --file` and rebooted it, `scripts/fed.nu` writes addrs by
hand. And `Ceremony::wired()` was `receiver_count() > 0`, false at every first
approval (the joiner has no doc to dial with), so `Approved.delivered` was
false and the screen told a fresh family to copy `doc.json`.
*Fix:* the founder's entry carries its address at epoch 1; the joiner posts
its own; `wired()` asks whether a wire *can* form; the screen prints the road,
and says so in one sentence when there is none.
*Red test:* the two-box `it` join with no by-hand `doc sign` forms a wire and
the key arrives.
*Fixed 2026-09-07 (`c7265359`):* `first_boot::my_addrs()` is what a box knows
about its own door — `TALEBOX_ADDR` when set (the front door's URL; empty
means none, a NAT'd box that dials out), else the bound `TALEBOX_WEB_SOCKET`
when the bind names a host (every test lane; the shipped `0.0.0.0` names
none). The founder writes it through `Doc::bootstrap_at` (first boot and `doc
init` both print it, or `No address yet — set TALEBOX_ADDR…`); the joiner
posts it. `Doc::wire_between(a, b)` is `should_dial`'s "does anybody" half;
`Ceremony::wired()` = a transport **and** a road to some peer; `Approved.why`
is the sentence the modal prints verbatim, and `NodeInviteLink.svelte` says
`This box has no address yet — the wire can't form until one is signed in.`
when the mint carries none. Found on the way, and the reason FED-1's keys cell
failed two runs in three: `Ceremony::open()` opened a *second* `Fed` over the
node's folder, so a signature in auth reached the node only on its 20 s
`reread_doc` — it now shares `Plane::fed()`, and the click enrolls the new box
at once (the hole the FED-4 entry named). The `it`'s by-hand `doc sign` is
gone; pinned by `join_ceremony.rs::a_pasted_invite_and_one_click_enrol_a_second_box`
(asserts `Wired to` on both boxes), `::a_household_with_no_address_anywhere_is_told_so_and_forms_no_wire`,
four `auth/src/fed/tests.rs` cells, two `federation/tests.rs`, one each in
`first_boot/tests.rs` and `fed/join/tests.rs`. Not done: `scripts/fed.nu`'s
by-hand addrs stay (it enrols by editing the doc, not through the product
join); a founded box signs a later address in with `doc sign --file`.

*Also carried from promises.toml:* promise 17's cross-box revocation
(watermark doesn't travel; close-ping never asserted across boxes) — see
AUTH-2/SOCK-1; decided §5-D5: it rides FED-10's monotonic counter, never
the promise-16 transport. *Ugly but fine:* `fenced::check` with `me=""` fails
closed; refusal messages are exemplary.

### 3.5 auth + chunk + shared socket loop

**CHUNK-1 [DEATH · critical] Poison cascade: `try_write().unwrap()` in `link_chunk` vs unguarded view-building.**
`def.rs:563` (`let mut chunk_lock = chunk.try_write().unwrap();`) collides
with view-building that iterates chunk read-locks **after** dropping the DB
guard (`socket.rs:142-149` get_notes, `:174-191` get_conflicts, `:756-759`
journaled path drops the write guard before `broadcast_edit`). A hit panics
under `db.write()` → `RwLock<DB>` poisoned → every `db.read().unwrap()` in
every handler panics. Service dead until restart, from one microsecond
collision. The codebase already learned this on the read side
(`socket.rs:154-156`: "it used to panic this socket task with WouldBlock") —
the write side kept the unwrap. `del_chunk`'s `set_chunk(...).unwrap()`
(`def.rs:264`) is the same bomb.
*Fix (decided §5-D2):* this and CHUNK-2/4 share one root; fix the model —
structural: graph snapshots under the DB guard, props computed lock-free,
per-chunk locks deleted. The minimal patch (wait-or-retry, no unwraps) is
rejected; it was tried once (`props_per_user`) and the pattern returned.
*Red test:* loop a writer linking under a parent against a reader iterating
that parent's views → zero panics over N seconds.
*Fixed 2026-09-07 (`931ddd8e`, red tests `f92586b6`, one talebox call-site
`706e8c2c`; review fixes in the follow-up commit named in §4):* D2 as decided — see
`slepau/chunk/src/db/graph.rs`'s module doc. `Graph` is plain data (`BTreeMap<ChunkId,
Arc<DBChunk>>` plus id indexes `parents`, `children`, `named_by`); `DBChunk` is plain
data, no lock, no memo; `DB { graph: Arc<Graph>, .. }` derefs to the graph so one read
API serves a guard and a snapshot; readers hold the guard for one `Arc` clone and build
views lock-free; writers `Arc::make_mut` under the write guard (in place, or
copy-on-write while a snapshot is out); mutations return `Landed { .. graph }` and the
echo view is built from that after the guard; `db::read`/`db::write` recover a poisoned
guard; no `unwrap`/`expect` remains in `db/{graph,dbchunk,def,view,mod}.rs`. Pinned by
`db/tests_graph.rs::a_writer_relinking_under_a_listing_never_panics` (red before at
exactly the `WouldBlock` unwrap, then `PoisonError` in every reader). Measured by the
review (3 001 notes, debug build): `views/notes` 4.8 ms, roots 5.6 ms, a 1 000-child
root's Well 24.6 ms, a depth-500 chain head 1.1 ms, a leaf save in place 29 µs, the COW
copy 1.7 ms, boot 66 ms — no snapshot ever crosses an `await`.

**CHUNK-2 [DEATH · critical] ABBA deadlock between `invalidate` (child→parents, write) and `modified_f` (parent→children, read).**
`dbchunk.rs:315-324` vs `:82-93`, reachable outside the DB lock via
get_conflicts' Well views and `broadcast_edit` (`socket.rs:759`). Chain
X→C→P: invalidate holds X.write+C.write wants P.write; a view builder holds
P.read wants C.read. Nobody panics; everything behind the DB lock queues
forever. The `props_per_user` doc-comment (`dbchunk.rs:47-54`) records this
shape "took the whole service with it" once — the memo-mutex fixed one
instance, not the pattern.
*Fix (decided §5-D2):* snapshot the graph under the DB guard and compute
props lock-free — traversal-order discipline is exactly what this codebase
has proven it can't hold.
*Fixed 2026-09-07 (`931ddd8e`):* nothing to deadlock — there are no per-chunk locks;
`modified` is `Graph::modified_dynamic`, one DFS over the snapshot. Pinned by
`db/tests_graph.rs::an_edit_climbing_against_a_view_descending_completes` (the X→C→P
chain under a deadline; red before by the same collision).

**AUTH-1 [DEATH · high] One wrong-typed claim bricks a user — or every member — across every slepau.**
`ends/mod.rs:104-124` copies arbitrary admin-edited claim values into tokens
(only `admin/super/caps/home` filtered); `db/modify.rs:127-167` validates only
`home`; verification then `serde_json::from_str(...).unwrap()` in
`UserClaims::from` (`lib.rs:168-171`) inside `authenticate`
(`validate/mod.rs:85`) — **before** the revocation check (`:90`), so revoking
doesn't help. `media_limit: "10gb"` in box settings bricks every member's
next login for up to 7 d.
*Fix:* typed validation at the claim-edit door (mint-time), and
`UserClaims::from` returns 401-with-sentence, never panics.
*Red test:* mint with `{"photo": 5}` → authenticate answers 401, service
alive.
*Fixed 2026-09-07 (`034cee5d`):* three layers. A shape table `auth::claim_shape(name,
&Value)` (the `home` node-name check moved into it) that `check_claims` loops, so all
three admin doors (`mod_user`, `mod_settings`, `new_invite`) refuse with a sentence —
`'media_limit' is a number of bytes, like 5000000000. "10gb" isn't.`; `mint` drops a
copied claim that fails it (with an `error!`), so a legacy bad row can't lock out every
member including the admin who would fix it; `UserClaims: TryFrom<&Claims>`, and
`authenticate`'s `resolve()` runs the revocation check first, then the shape — a shape
failure answers 401 with `Your login carries a claim this box can't read: <sentence> An
admin needs to fix it.` Pinned by `db::tests::a_claim_that_wouldnt_read_back_is_refused_at_the_write`,
`ends::tests::a_legacy_claim_that_wouldnt_read_back_stays_out_of_the_token`,
`validate::tests::a_token_the_box_cant_read_is_a_401_not_a_panic` and
`a_revoked_token_is_public_before_its_shape_is_read` (two of them red at the exact
`unwrap`). "Service alive" was already mostly true under hyper — a panicking
connection task dies alone; the damage was the *user* being bricked.

**CHUNK-4 [DEATH · high] A persisted parent-cycle makes chunk unbootable.**
Cycle check is `Arc::ptr_eq` (`def.rs:553-558`) but `set_chunk` replaces the
map Arc on every update (`def.rs:375-382`) — setting `A -> B` when `B -> A`
exists compares new-A against old-A and passes. Next boot,
`link_all().unwrap()` (`def.rs:646` via `db/spine.rs:387-397`) panics — every
boot, until hand-edited. Users can do this with ordinary `# Title -> parent`
syntax in two edits.
*Fix:* cycle detection by id-walk, not pointer identity; boot `link_all`
degrades a cycle to dangling-weak + vreji event, never a panic.
*Red test:* create A→B, B→A via two set_chunks → both survive; restart boots.
*Fixed 2026-09-07 (`931ddd8e`):* `Graph::put` id-walks upward from the parents a note
names before anything moves and refuses a loop with a sentence; dangling names resolve
the moment the note arrives (restore, out-of-order journal — the old model resolved
those only at reboot, and *that* is the reachable shape: a dangling name resolving, not
two plain edits, which `link_parent`'s carry-over already caught); boot `Graph::build`
never refuses — `cut_cycles` (iterative DFS, id order, deterministic) cuts one link per
loop with a `warn!` and a vreji `chunk_cycle_cut` (child, parent) record; `link_all` is
gone. Pinned by `a_loop_is_refused_and_both_notes_survive` and
`a_persisted_loop_boots_with_one_link_cut_and_a_record` (red before at `DB::from`'s
`link_all().unwrap()`).
*Review round 2026-09-07 (`a85fcc8b` red cells, `f23b4e5f`, `2ff20b18`):* the
reviewer's three should-fixes and the small ones. The echo view is built after the
guard (`db::write` returns a counted `WriteGuard`, `broadcast_edit` warns if one is
still held; `socket::tests::an_edit_echo_is_built_after_the_guard`); `Graph::put`
walks only a *new* link — a body edit never trips on a persisted, cut loop, a restore
lands, and a changed line 1 walks every name a note carries (resolved or dangling)
so `A -> N -> B` can't rebuild a loop through a dangling name
(`a_cut_loop_lets_body_edits_and_restores_land_and_stays_cut`); the refusal reaches
the editor as the sentence, naming the parent (`socket::reason()`,
`a_loop_is_refused_in_a_sentence`); `DB::create` is the check for a client-minted id
under one `&mut self` (`a_create_is_the_check_for_its_own_id` — the last P3 gap in
`write_journaled`); `del_chunk` plans every id before touching any
(`a_delete_with_a_bad_id_changes_nothing`); `cut` is returned, not stored; the DFS
walks the id indexes; `claims.rs` snapshots first; dead `props_diff` /
`SortType::Created` gone; the timed cells run 700/500 ms against their deadline.
chunk 121 → 126 tests. Review measurements are under CHUNK-1.

**SOCK-1 [SEC · med-high] The 20 s validity check never fires on an active connection; `Lagged` can drop a revocation close.** ⚑
`common/src/socket.rs:394`: `time::sleep(20s)` is recreated on **every**
`select!` iteration — the ping/`valid()` branch needs 20 *consecutive* silent
seconds; any broadcast resets it. Plus `RecvError::Lagged` skips messages
(`:364-367`) which can include `close_for_users` (capacity 128,
`chunk/serve.rs:234`). In the one-binary deployment `close_sessions`
(`common/src/node.rs:713`) covers it; in multi-process lanes the starving floor
is the *only* mechanism — a revoked phone that just listens keeps receiving
shared-note diffs while the box stays chatty. Promise 17's floor.
*Fix:* a pinned `tokio::time::interval` outside the loop; on `Lagged`,
re-check validity before resuming.
*Red test:* chatty broadcast stream + revoked token → socket closes within
the interval anyway.
*Fixed 2026-09-07 (`41fe492e`):* `handle_socket` splits the websocket and runs a
private `run_socket` generic over `Sink`/`Stream` (test plumbing; every service's
`upgrade_socket` unchanged); inside, `time::interval_at(now + PING_EVERY, PING_EVERY)`
with `MissedTickBehavior::Delay` is pinned before the loop (new `pub const
PING_EVERY`), and on `Lagged` the credential is re-checked and the socket closed if
revoked; the three checks share one `revoked()` closure. `common` gained a dev-only
`tokio` `test-util` feature for paused time. Pinned by
`socket::tests::a_chatty_socket_still_loses_its_revoked_credential_within_the_interval`
(a broadcast every 5 s forever; the old loop never closed in 60 virtual seconds) and
`a_close_the_socket_lagged_past_still_closes_it` (ring of 4, the close lagged past —
closes at once, not at the next tick). Promise 17's single-box pending is closed; the
⚑ above is done.

**CHUNK-3 [DATA · med] Lost update in the journaled fast-forward.**
`socket.rs:741-756`: `base == fnv1a(current)` under a read lock; apply under
a later write lock. A write landing between is silently overwritten — no
conflict copy (promise 2/6 edge on shared notes); loser survives only in the
32-step history ring. *Fix:* re-check base inside `update_chunk`'s critical
section; on mismatch take the ordinary conflict path.
*Red test:* interleave two fast-forwards from the same base → one lands, one
returns a conflict copy, never a silent overwrite.
*Fixed 2026-09-07 (`a80b4cb5`):* `DB::fast_forward(chunk, user, base)` — check
and apply are one call under one `&mut self`; `socket.rs` step 4 takes its one
write guard and calls it, `Ok(None)` falls into the step-5 conflict path, the
read-locked pre-read is gone. Pinned at the seam by
`slepau/chunk/src/db/tests.rs::a_fast_forward_checks_its_base_where_it_applies`
(the lock-gap race itself is not deterministically reachable without the
per-chunk locks D2 deletes — the seam is the durable pin). For D2: base
semantics now live in exactly one place; the socket never reads a value
outside the guard — keep it that way.

**CHUNK-5 [SEC · med] Stored XSS on `/page/{id}`, same-origin with every app.**
Raw HTML deliberately passes through markdown (`format.rs:6`, pinned by test
at `:189`); pages serve on the cookie's origin (`ends.rs:118-175`). HttpOnly
protects the token; a `<script>` in a shared/public note still runs as the
viewer and can call `/chunks` PUT, `/export`, `/auth/user/revoke` with their
cookie. The public-link tier makes "anyone with the link" the blast radius.
*Decided §5-D3: sandbox.* `/page` answers carry
`Content-Security-Policy: sandbox allow-scripts` (no `allow-same-origin`):
raw HTML keeps rendering (the pinned test stands), scripts run in an opaque
origin — no cookies, no same-origin API reach. Name the caveat in `docs/`:
private `/media` embeds in pages lose credentials; if that matters someday,
the upgrade is a separate cookie-less pages origin in `routes.toml`.
*Fixed 2026-09-07 (`eac08f9c`):* every `/page/{id}` answer — the not-found
page too — carries `Content-Security-Policy: sandbox allow-scripts`
(`ends::PAGE_CSP`, one `page_response` helper for both arms); nothing in nginx
or the node's proxy touches it, so `/x/{id}` carries it as well. The raw-HTML
render test stands; the new cell serves a public note with a `<script>` and
asserts the body still holds it — the header is the whole defense, probed in
headless Chromium (origin `null`, cookie unreachable, a same-origin fetch
CORS-refused, popups blocked, the navigation *to* the page still carrying the
cookie). The probe found what D3 didn't foresee: the built template's module
script and the emoji font are CORS-fetched and were blocked outright from the
opaque origin — the `/web/` block `scripts/nginx.nu` renders now sends
`Access-Control-Allow-Origin *` (public hashed bytes, identical for everyone;
`nginx check` green on every flavor). Tradeoff named in `talebox_family.md` §F.
The preview page (`preview.html`) is dead routing and cannot take the header
(it needs the cookie for its socket) — a sanitizer if ever revived. **Found on
the way — CHUNK-6:** the member app's editor pane, `Home.svelte` and the
preview `{@html}` a note's raw HTML unsanitized on the app origin; `innerHTML`
never runs `<script>` but does run `onerror`/`onload` handlers, so a shared
note can act as its reader *inside the app*. A decision (sanitizer, a
sandboxed iframe for the pane, or accept), not taken here. Beside it (WEB-5's
find): chunk's socket refuses anything past `value` and `history/{n}` instead
of answering the whole value under the tail's name.

**AUTH-2 [SEC · med-low] Boot clobbers gossip-merged revocations; a missing file un-revokes.**
`auth/serve.rs:77` republishes `db.revocations()` as a **full-table replace**
of `revoked.json`, while `gossip.rs:229-235` max-merges pen-signed watermarks
into the same file — on a non-pen replica every boot erases carried
watermarks until gossip re-delivers. And `revoke.rs:74-77`: unreadable/deleted
file clears the cache ("missing means nothing revoked") — P1 again.
*Fix:* boot merges (max) instead of replaces; unreadable file keeps the last
in-memory set + loud sentence.
*Fixed 2026-09-07 (`74cf170c`):* boot folds instead of replacing —
`revoke::merge` reads `revoked.json`, takes the max per user against the DB's
`revocations()`, and hands the result to `publish` (the pen's per-revoke
replace, untouched). The reader tells the three failures apart the way pool's
`read_key` does: `NotFound` on a box that never loaded a table is "nothing
revoked"; `NotFound` under a loaded table, an unreadable file, and unparsable
bytes keep the table in force and say one loud line (the mtime is stamped
before the read, so once per change — which makes the old "retry on the next
change" comment true, P10). One step past the ratified sentences: at boot an
unreadable-but-present file is **not** written over (a rename would drop what
gossip carried — the very loss), it is left for a human and the DB's marks are
folded into this process's cache; corrupt bytes at boot are rewritten from the
DB. `device.rs` has the same `Err(_) => clear()` shape but fails closed (an
absent registry makes every phone a stranger) — not P1. The fold never prunes
(gossip's merge already had that property; harmless). The max-fold now exists
here and in `gossip::absorb_watermark` — one helper in `common` when FED-10's
counter lands (`// FED-10:` marks the seam). Pinned by five
`validate/tests.rs` cells (`a_watermark_only_gossip_delivered_survives_a_boot_republish`,
`a_boots_own_newer_watermark_still_wins_the_max`,
`an_unreadable_revoked_file_keeps_the_last_set_in_force`,
`a_deleted_revoked_file_un_revokes_nobody`,
`a_boot_leaves_an_unreadable_file_alone_and_still_honours_the_db`), red first.

*Ugly but fine:* `chunks_put`'s delete-race unwrap (`ends.rs:347`) and
`verify_login`'s corrupt-hash expect kill one connection task, not the
service; the rate limiter's rightmost-non-loopback keying is solid; admin
endpoints re-check the DB (demotions genuinely revoke); serde debug/release
drift is actively defended (BTreeSet caps, skip-if-default); the blacklist
rejecting "maddie" (`contains("add")`) is Scunthorpe, not a bug. One NAT'd
family sharing a 1-req/2s bucket will produce mystery 429s someday — watch it.

### 3.6 kurji/

**MEDIA-1 [DATA · high] Dedup TOCTOU creates shared-blob records; delete destroys the survivor's bytes.**
`ends.rs:1030` (`get_by_hash` under a read guard) → seconds of awaits
(`blobs::land` rehash, `probe_path` up to 15 s) → `ends.rs:1114` `add` under
a later write guard; same shape `ingest.rs:225→253`. `DB::add` (`def.rs:372`)
blindly `by_hash.insert` (overwrites). Both delete doors then remove the
shared blob unconditionally (`ends.rs:507` `remove_file(original_path())`,
claims-GC `ends.rs:710`), and `del` (`def.rs:1097`) removes the `by_hash`
entry the other record still needs. Two dacru machines ingesting the same
photo → two records, one blob → user deletes one → the survivor 404s
forever. The one path in kurji where a race is *permanent, silent loss of an
original* — everything else self-heals.
*Fix:* re-check `by_hash` inside `add` under the write lock (return the
existing id); count same-`b3` records before deleting the file.
*Red test:* two concurrent ingests of one fixture → one blob, and deleting
either record leaves the other's bytes readable.
*Fixed 2026-09-07 (`02a958ab`):* `DB::add` re-checks `by_hash` under the write
lock and joins the existing record as an owner (the insert is the check);
`by_hash` became `HashMap<BlobHash, Tenancy { id, others }>` so a delete knows
how many records hold the bytes — `migrate_legacy` is a *live* source of
shared-blob records, not just the race; `remove_media_files` (shared by
`media_delete` and the claims-GC) removes the original only with its last
tenant, and `unfile` runs only when bytes actually went; `load_existing` no
longer adopts a stray flat file already on record. Pinned by `def.rs`'s
`a_second_record_for_known_bytes_joins_the_first` and
`deleting_one_tenant_of_a_shared_blob_keeps_the_index_for_the_other`,
`ends.rs`'s `deleting_one_tenant_of_a_blob_keeps_the_bytes_for_the_other`, and
`ingest.rs`'s `two_ingests_of_one_photo_make_one_record` (red 5/5 before).

**MEDIA-1b [DATA · low-med] Delete-vs-add ordering can still orphan a fresh record.**
(Found 2026-09-07 while fixing MEDIA-1; not fixed.) B's `land` sees the blob
exists and drops its temp → A's last-owner `del` under the lock finds no other
tenant → B's `add` under the lock finds no row and makes a new record → A's
caller unlinks the blob outside the lock → B 404s. Needs the unlink under the
DB lock *plus* `land` keeping its temp so the door can re-land after `add` —
it touches the `.part`+rename semantics, an M-sized change. Rides Phase 4's
MEDIA-4 orphan-sweep work (same refcount).
*Red test:* interleave land(B) / del(A) / add(B) / unlink(A) by hand → B's
bytes stay readable.
*Fixed 2026-09-07 (`32859459`):* the unlink moved under the guard —
`DB::release_blob` does the tenant check and the `remove_file` as one
critical section, and `remove_media_files` calls it. `blobs::land` answers a
`Landed { dest, temp }` and keeps its temp when the store already held the
bytes; the doors sniff from `Landed::own()` (a copy nobody can unlink under
them) and call `blobs::settle` under the *same* write guard as their `add` —
the temp steps in as the blob when a last-owner delete took it in between, or
goes. Siblings closed on the way: `media_post`'s fast path no longer
`expect`s `add_owner`, and `ingest::blobs` does the index and the file check
under one guard — a part whose bytes left mid-send is *refused* ("Those bytes
left while you were sending them — send them again."), not reported landed
with no record. Pinned by `ends.rs::a_record_born_after_its_bytes_last_tenant_left_still_serves_them`,
`blobs.rs::settling_relands_the_temp_when_the_blob_went_meanwhile`,
`def.rs::a_blob_is_released_only_when_no_record_holds_it`.

**MEDIA-2 [DEATH · med] Boot maintenance races the already-running conversion service.**
`serve.rs:77-103` spawns `clean_parts`/`migrate_legacy`/`cache_sweep`
concurrently with `conversion_service` (`serve.rs:362`); the queue is already
full at load (`def.rs:1631`). `cache_sweep` (`def.rs:1463`) snapshots
`referenced` once then deletes everything else — a conversion finishing
mid-walk has its fresh artifact or live `.part` reaped; `migrate_legacy`
(`def.rs:1421`) removes a legacy file a queued conversion holds as `path_in`
(`convert.rs:44`). All outcomes self-heal, but on exactly the boots that
matter (first boot after a big import) it's failed tasks + transient 404s.
*Fix:* sequence sweeps before spawning the conversion service, or exclude
files younger than the sweep's start.
*Fixed 2026-09-07 (`85cfb258`):* `conversion_service` takes a `oneshot` gate from the
maintenance task — it drains and queues while gated but picks nothing until the sweeps'
`spawn_blocking` finishes (a dropped sender counts as the all-clear, so a dead
maintenance task can't wedge conversions; bind is not delayed); and
`clean_parts(since)` / `cache_sweep(db, since)` leave entries with mtime ≥ the sweep's
start alone (unreadable mtime = leave it). Pinned by
`task::test::the_service_waits_for_the_boot_sweeps` and
`def::test::a_sweep_leaves_files_younger_than_its_start_alone` (both red before).

**MEDIA-3 [DEATH · med] Aggregate decode memory is unbounded.**
`task/mod.rs:117-121` charges every raster task 1 slot → 16 concurrent on a
16-core box; each is individually capped (`convert.rs:882` 1 GiB;
`plan.rs:85` 250 MP) but `save_webp_lossy` (`convert.rs:345-350`) makes a
second full `to_rgba8()` copy — ~2 GB peak each, ~32 GB aggregate. OOMs the
whole binary — the failure class the per-decode limit exists to prevent.
*Fix:* price raster weight by `probe.pixels()`.
*Fixed 2026-09-07 (`fea702fb`):* `weight = clamp(⌈probe.pixels() / SLOT_PIXELS⌉, 1,
cpus)` for `Raster | Raw`, `SLOT_PIXELS = 16 MP` — ~8 B/px peak (RGBA decode plus the
webp encoder's copy) makes a slot ≈ 128 MB, so the aggregate is ≤ cpus × 128 MB (2 GB
on 16 cores); the 250 MP ceiling costs every slot and runs alone via `pick_task`'s idle
rule (which now also means a huge still can wait on a box that never idles — the
pre-existing shape for video). Video/audio untouched; a row in `docs/kurji_planner.md`
"Bounded resources". Pinned by `raster_decodes_are_priced_by_their_pixels` and
`a_burst_of_big_rasters_stays_inside_the_decode_budget` (20 × 50 MP on 16 cpus → exactly
4 in flight; red before with 16).

**MEDIA-4 [DEBT · low-med] Crash between blob-land and record-add leaks blobs forever; no blob GC exists.**
`ingest.rs:200-217`; sweeps only cover `CACHE_FOLDER`/top-level parts;
`load_existing` (`def.rs:1432`) adopts only flat files — fanout orphans are
invisible even to the repair tool. Acknowledged as future work (`lib.rs:40`
"when GC arrives…") but it's silent, unbounded disk growth with no
operator-visible signal. *Fix:* an orphan sweep keyed on `by_hash` (rides the
MEDIA-1 refcount work), or at minimum a vreji counter so the growth is seen.
*Fixed 2026-09-07 (`32859459`):* `def::orphan_sweep` walks the fanout with
the boot sweeps (before the conversion service, inside MEDIA-2's gate): a blob
`by_hash` doesn't hold is an orphan — counted at once, removed only past
`MEDIA_HISTORY_WINDOW_SECS` (the anchor's invariant: GC's grace ≥ undo's
window). An empty index removes nothing (a lost spine, not a store of
leftovers — logged at error); leaf `.part`s from a crashed `stage` copy go with
the boot's cutoff; unknown names are left alone. Counts ride a `media_orphans`
vreji node row `[found, bytes, swept, freed, grace]`. Sibling: `ingest::have`
answers from the index, not a stat — a crashed ingest's blob is asked for
again and gets its record back on the next run instead of waiting ninety days
to be collected. Seam named: `canon::link` accepts record-less bytes the
sweep collects after the window. Pinned by `def.rs::an_orphaned_blob_is_counted_then_swept_past_the_grace_window`,
`::a_sweep_against_an_empty_index_removes_nothing`, `ingest.rs::have_answers_the_missing_subset`.
Phase 3's find rode along: undoing the unfiling of a deleted record refuses
(409, "bring the file back first") until its bytes are back
(`canon.rs::undoing_the_unfiling_of_a_deleted_record_refuses_until_its_bytes_are_back`),
and `views/all/paged/search` is a first-class socket resource while every
other tail past a known resource is refused (`views/all/pages` used to answer
the whole listing).

**MEDIA-5 [DEATH · low] Deleting media mid-conversion orphans the artifact and 500s waiters.**
`del` purges queue entries (`def.rs:1092`) while the conversion runs on a
blocking thread; at completion the finish handler finds no task
(`task/mod.rs:245`), the just-renamed cache file sits until the next boot's
sweep (cleanup at `task/mod.rs:268-271` only fires when the *media* lookup
fails), and `media_get` waiters' oneshots drop ("Receiver error").
*Fix:* finish handler cleans up on task-miss too; waiters get a sentence.
*Fixed 2026-09-07 (`32859459`):* `DB::purge_tasks` takes a record's queued
work off with an answer — every callback gets `Err(NotFound)`, which
`media_get` turns into `410 Gone` "That file was deleted while I was
converting it." (a dropped sender is now `503` "The conversion went away
before it answered — try again.", not "Receiver error" 500); `del`,
`collect_orphan` and the op-log replay all use it. The task loop removes the
finished artifact on a task-miss too, not only on a media-miss. Pinned by
`task/mod.rs::a_delete_mid_conversion_cleans_up_and_answers_the_waiter` (a real
25 MP decode, deleted while it runs) and `def.rs::deleting_a_record_answers_its_conversions_waiters`.

**MEDIA-6 [DEATH · low] WebP encode panics on legal inputs; one raw `unwrap` on the serve path.**
A raster >16383 px on a side but <250 MP passes the plan gate and
`webp::Encoder::encode` (`convert.rs:347`) panics; `catch_unwind`
(`task/mod.rs:192`) turns it into an opaque recorded error **retried every
boot to the same panic**. And `ends.rs:222` `file.rewind().await.unwrap()`
kills the connection task on an I/O hiccup.
*Fix:* clamp/downscale to libwebp's dimension limit at plan time; `?` the
rewind.
*Fixed 2026-09-07 (`32859459`):* `WEBP_MAX_DIMENSION = 16383`; `normalize`
fits every `image/webp` raster target (`fit_webp`, its step 7): when the
crop/source through `max` would exceed the limit on a side, `max` becomes a
bound on the long side alone — the constant itself, which quantizes and
tightens to itself, so the fitted key is its own normal form (pinned
idempotent); the encoder downscales as a backstop for a probe-less source.
`ends.rs`'s rewind is `?` → a 500 "Read error", pinned with a FIFO at the
original's path. Deviation: `huge_raster_is_rejected_before_decoding` stores
its "existing artifact" under the key the planner now produces — the old
literal key was a webp libwebp could never have made. Pinned by
`plan.rs::a_webp_plan_never_asks_for_a_side_past_libwebps_limit`,
`convert.rs::the_webp_encoder_never_takes_a_side_past_libwebps_limit`,
`ends.rs::a_rewind_that_fails_is_an_answer_not_a_dead_task`.

*Explicitly checked and solid (don't re-litigate):* `tool.rs` (wall-clock
kills, pipe-drain threads, `nice`, `-nostdin` — no zombie/wedge path found);
`.part`+rename atomicity end-to-end; planner parses stored keys defensively;
ffprobe JSON fully-`Option`al with tag truncation (`probe.rs:465`); X-Accel
URI building (`ends.rs:428-435`) bans `.` outright so traversal is
impossible, and the alias contract matches `scripts/nginx.nu:504-511`;
lock ordering (`db` → `media`) consistent everywhere traced.

### 3.7 vreji / tavla / lanli / progra / lasna

**TAVLA-1 [SEC · high] Anonymous LLM passthrough + unbounded body buffering.**
`serve.rs:95-96` routes `/v1/{*rest}` → `ends::forward` behind only
`authenticate`, which assigns `user: "public"` instead of rejecting
(`auth/src/validate/mod.rs:62-66`; the reject layer is only on
`member_routes`). `forward` never checks login (`chat_endpoint` checks
`user == "public"` itself; `forward` doesn't) — on an internet-facing box
anyone can POST `/tavla/v1/completions` or `/v1/embeddings` straight to the
family's inference upstream; only the exact-match `/v1/chat/completions`
route is gated. And `ends.rs:259` buffers with
`to_bytes(req.into_body(), usize::MAX)` — an unauthenticated memory DoS
(tavla has no rate limiter, unlike auth/chunk/lasna; it's `node = true` in
`config/routes.toml:87`).
*Fix:* `auth_required` on the passthrough + a body cap + the standard
limiter. **Fold into the `docs/tavla_sync.md` rewrite.**
*Red test:* unauthenticated POST to `/v1/completions` → 401; oversized body
→ 413.
*Fixed 2026-09-07 (`8ddcc3c4`):* `serve::router` split out of `build` (chunk's shape);
`auth_required` on both `/v1/{*rest}` spellings; `DefaultBodyLimit::max(BODY_MAX)`
(2 MiB, axum's `Json` default — one number for the door) and `forward` reads through
`Bytes::from_request` so nothing buffers past the cap (`LengthLimitError` → 413, "That's
too big to send along."); `tower_governor` with `ClientIpKey` outermost (a flood is
refused before a token is verified) in auth's two tiers — `rate_limit(2, 5)` on the
API, `rate_limit(5, 30)` on `/charts` because a transcript loads its charts in one
`<img>` burst. The repo's `auth_required` answers `AuthError` = **403**, not 401 — the
test asserts what the door says. Pinned by `slepau/tavla/src/lifecycle.rs` (logged-out
`/v1/completions`, `/tavla/v1/embeddings`, `GET /v1/models` → 403; `BODY_MAX+1` → 413;
the sixth request from one address → 429); the tests mint their own PASETO cookie.

**TAVLA-2 [DEATH · high] A leaked `Turn` permanently locks a conversation.**
`Turns` (`turns.rs:249`) is an in-memory lock keyed by (user, conversation)
whose only unlock is `finish_with_content` completing — but the driver can be
dropped (non-streaming handler future on client disconnect,
`proxy.rs:956-960` relies on code *after* the await), can panic (detached
`tokio::spawn(run_stream_loop)`, `proxy.rs:379, 677`, no catch), or can hang
forever (TAVLA-3). `stop_turn` only signals (`ends.rs:184` — `turn.cancel()`
and return); it never evicts. Result: that conversation answers 409 "Still
answering that one" to every device until restart, the turn's event log held
in memory forever.
*Fix:* a `Drop` guard on `TurnState` that evicts, + a TTL reaper, + Stop
evicts after signaling.
*Red test:* drop the handler future mid-answer → a second request on the
conversation succeeds.
*Fixed 2026-09-07 (`c4a69a46`):* the registry record is the pen. `impl Drop for
TurnState` → `finish(None)` if not closed (evicts, saves the head, ends the turn,
logs); the non-streaming loop runs in its own task like the streaming half; both spawn
paths go through `spawn_driver`, which `catch_unwind`s and logs a panic; `stop_turn`
signals, waits `STOP_GRACE = 5 s` for `finished()`, then evicts, ends and pings;
`Turns::reaper` ticks every 60 s and reaps turns idle ≥ `TURN_TTL = 15 min` (idle =
since the last delta/note/tool chip; the idle deadline and every tool timeout are
shorter, so a live loop can't be that quiet); a loop that lost the pen skips its saves
and records nothing, so it never writes over a successor's file. Pinned in
`lifecycle.rs` (hang-up mid-answer → the answer still lands and the next send is 202;
`reap` keeps the turn that just made progress; Stop frees) and `proxy.rs` (a dropped
and a panicked `TurnState` → registry empty). `docs/tavla_sync.md` says so (`4f159595`).

**TAVLA-3 [DEATH · high] The upstream client has no timeouts at all.**
`build_http_client` (`config.rs:139-146`) sets `no_gzip/no_brotli/no_deflate`
and nothing else — no connect timeout, no read timeout, no keepalive; chat
routes also lack a `TimeoutLayer` (vreji has 30 s, `vreji/serve.rs:59`). A
half-open connection to a hung GPU box waits forever in `post_upstream` /
`stream.next()` (`proxy.rs:702, 834`); the only escape is Stop — which
doesn't evict (TAVLA-2).
*Fix:* copy lanli's client config verbatim (`pass.rs:78-93`,
`sweep.rs:489-493`): connect+request timeouts, wake probe, doubling backoff.
*Fixed 2026-09-07 (`b9ddd22b`):* `connect_timeout(10 s)` + `read_timeout(300 s)` on
the client (reqwest's read timeout resets on every chunk and covers the wait for
headers) — no total timeout on purpose: a long answer is not a hang, silence is; 5 min
because a household box on CPU can be that quiet before its first token, and it matches
lanli's `REQUEST_SECS`. Both are `AppConfig` fields (`TAVLA_UPSTREAM_CONNECT_SECS`,
`TAVLA_UPSTREAM_IDLE_SECS`, zero refused). `wire_sentence` maps the error to one plain
line ("Couldn't reach the model." / "The model went quiet, so I stopped waiting." /
"Lost the connection to the model."); a mid-answer failure keeps the partial; `forward`
answers 502 with the same sentence. Deliberately *not* copied from lanli: the wake
probe and doubling backoff — a batch loop's discipline; for a person pressing send the
connect deadline is the probe and the person is the backoff. No `TimeoutLayer` either
(the chat POST's response *is* the answer). Pinned by a listener that accepts and never
answers, and a stream that goes quiet after "42 is".

**TAVLA-4 [DATA · med-low] Non-atomic conversation saves.**
`save_conversation` writes in place with `fs::write`
(`conversation/manager.rs:46`) — a crash mid-write truncates the transcript;
`from_markdown` then fails and `sync_conversation_tree` silently mints a
hash-keyed replacement (`proxy.rs:464-467`), orphaning the original. The
repo owns the fix: `common::init::save_db`'s tmp+rename
(`common/src/init/mod.rs:233-236`); lanli uses it before replying
(`ends.rs:660-667`).
*Fix:* one-line switch to the tmp+rename helper.
*Fixed 2026-09-07 (`2e7c3f39`):* `common::init::write_atomic` for every save; a parse
check of the existing file before writing ("That conversation's file is damaged; not
writing over it."); an `InvalidData` id counts as a collision in the hash walk so
`get_or_create_conversation` never hands it out; and a third overwrite path the finding
missed — `load_conversation` "migrating" a legacy JSON over a broken markdown — is
closed. Pinned in `conversation/tests.rs` (torn file → `InvalidData`, bytes unchanged,
`seq` not bumped; a normal save leaves no `.tmp`).

**VREJI-1 [DEATH · med] `/safety` does blocking, O(everything) work per request in the async handler.**
`safety::safety` (`safety.rs:657-665`) runs inline on a runtime worker: a
`df` subprocess (`:228`), a recursive stat-walk of the entire pool folder
(`folder_bytes`, `:190-201`), and `fed::status`, which materializes the
**full history** of five record kinds into Vecs (`fed.rs:581-608` via
`node_records`, `:288-296`). No cache and no `spawn_blocking` — unlike
`/query`/`/series`/`/records`, which get both (`ends.rs:110-122`) — and it's
the endpoint the low-privilege status account (`CAP_STATUS_READ`) polls.
Also `db()` is `DatabaseReader::new(...).unwrap()`
(`common/src/sonnerie.rs:67-69`) — a deleted log dir panics the connection here,
where the other endpoints contain the panic inside `spawn_blocking`.
*Fix:* `spawn_blocking` + `cached_async` like its siblings; bound
`node_records` to the windows safety actually reads; `?` the reader open.
*Fixed 2026-09-07 (`5f59e4ac`):* the handler runs `spawn_blocking` behind a one-entry
cache (`SCREEN_TTL_SECS = 30`, `safety::cached`, an error is never cached);
`screen(log, now)` opens the reader with `?` (`common::sonnerie` gained fallible
`open()`/`open_at(dir)`; `db()` is unchanged for `talebox status`); the seal ruler is
bounded to `fed::HISTORY_WINDOW_SECS = 90 days` plus the newest seal whatever its age
(so `seq` and "behind by N" stay honest), beacons/downs/syncs/epoch are per-node folds
off a streaming `node_stream`, and fence/heal/k_health use an O(1) `newest_node`.
`safety::read` untouched. Honest limit: sonnerie has no time index or reverse read, so
CPU is still one pass over each key's history per computation — what is bounded is
memory, rate and the runtime; a real CPU bound needs beacon retention (VREJI-2/3).
Pinned in `safety.rs` by `the_history_read_is_bounded_to_the_window`,
`a_missing_log_is_an_error_not_a_panic`, `the_screen_is_computed_once_per_ttl` and the
semantics guard `a_head_older_than_the_window_still_counts`.

**VREJI-2 [DEBT · low-med] The response cache never evicts.**
`CACHE` (`ends.rs:90-107`) is a `HashMap<raw-query-string, (time, Value)>` —
same-key entries overwrite but distinct `from=`/`to=` pairs (any sliding
dashboard window) accumulate forever, each holding up to 1000 records of
JSON. Supers-only, so a slow self-leak. *Fix:* a `retain` on insert.
*Fixed 2026-09-07 (`bc8fc4cd`):* `cached` became a wrapper over
`cached_in(cache, key, now, compute)` — map and clock as parameters, the
`coalesce` precedent, so the rule is testable without a 30 s wait. An insert
first `retain`s every answer inside `CACHE_TTL_SECS` (30 s), then, if the fresh
ones alone fill `CACHE_MAX` (64 — a paint is nine questions, the open drawer
five more), drops the oldest before inserting. Reads untouched; `safety.rs`'s
screen cache is a single value, no sibling. Pinned by
`ends.rs::tests::a_stale_answer_leaves_the_cache_on_the_next_insert` and
`::the_cache_holds_at_most_a_room_of_answers`.

**VREJI-3 [DEBT · low] The shared logging writer: blocking commits on a runtime worker; a panic on foreign schema.**
`common/src/vreji.rs` is otherwise the right shape (fire-and-forget unbounded
mpsc → one batching writer; every failure `error!`'d and dropped,
`write_batch` L223-252) — but the writer runs blocking sonnerie commits
directly on a worker (`writer_task` L204-221, no `spawn_blocking`): a hung
disk stalls the worker while the unbounded queue grows. And `record_json`
can `panic!("unknown format column")` (`common/src/sonnerie.rs:87`) on a
foreign-schema record. *Fix:* `spawn_blocking` in the writer; degrade the
panic to a logged skip.
*Fixed 2026-09-07 (`a5f5614a`):* `writer_task(rx, sink)` takes its sink
(`write_batch` in a running box, a test's own otherwise) and runs each batch
through `spawn_blocking`, awaited before the next batch is taken — same
batching, one transaction per wake-up, still one commit at a time for
sonnerie's lock; a `JoinError` (the sink panicked) is `error!`'d and the writer
takes the next batch instead of dying. `record_json` returns `Option<Value>`:
every column goes through `get_checked`, an unknown type is `InvalidData`, any
failure is one `error!` line and `None` — the neighbour under the same key
still comes through (samn's reader `filter_map`s accordingly). On the way: the
time column now reads the raw `timestamp_nanos()` — the old
`r.time()…unwrap_or_default()` unwrapped inside the fork's `time()` before the
default could apply, so its "0 on out-of-range dates" comment lied (P10).
Sibling named, not touched: `RecordValues::parse` still uses panicking `r.get`
on a known format with a corrupt payload — reached only inside `cached_async`'s
`spawn_blocking`, whose `JoinError` is caught. Pinned by
`vreji.rs::tests::a_slow_disk_never_holds_the_runtime` and
`sonnerie.rs::tests::a_foreign_column_is_skipped_not_a_panic`.

**LANLI-1 [DEBT · low] Accept-flow TOCTOU.** `proposals_accept`
(`lanli/ends.rs:215-251`): the asks/yes-no precheck (read lock) and the flip
(write lock) are separate acquisitions — two racing accepts can slip a
question past validation. Harmless at family scale; fix by re-validating
under the write lock (P3).

**LANLI-2 [DEATH · low] The poison pattern under the longest lock.** The
581-line `derive` runs under the shared `LockedAtomic<DB>` write lock with
`.unwrap()` discipline — one panic poisons the DB: the sweep dies *and*
every endpoint panics thereafter, while `save_db` refuses to persist a
poisoned DB except at shutdown (`common/src/init/mod.rs:212-224`). Accepted
style trade, but lanli is where it's most exposed; fold into the P5 pass.

**PROGRA/LASNA — nothing urgent.** progra: 200 MB bodies fully buffered in
RAM behind login (acceptable, known); refs live only in memory between
backups but a re-push heals. lasna: single 8 KiB `peek` for the Host header
(`client.rs:55`) fails a trickling client — fine behind nginx; constant-time
compares, capped/timeboxed handshakes, `Pending` drop-guard all present.

### 3.8 web/

**WEB-1 [LIE · high] In a plain browser, a dead socket is reported nowhere.** ⚑
The status surfaces were retired *toward* the shell chrome, and the chrome
mutes itself: `Status.svelte:32` renders only `{#if !IN_SHELL}` ("a dropped
socket is SyncStatus's"), chunk's `Views.svelte:65-68` dropped its header
because "the chrome shouts honesty for every island" — but `Shell.svelte`
calls `honesty_status({... watching_socket: false})` (`:112-117`) and for
`!in_app` that returns `undefined` unconditionally (`honesty.ts:54`:
`return watching_socket ? connection : undefined`); even when defined, the
words only render with the launcher open (`Shell.svelte:358`). So on flaky
wifi: socket drops, views go silently stale (first retry 10 s, backoff to
60 s), no pixel anywhere says so. Promise 12, violated by omission in the
most common member configuration. Three files each locally correct; the
contradiction lives across them.
*Fix (decided §5-D6):* the pixel is the gear — always on screen, and the
machine is the *only* status surface, browser door included: connection
state feeds it like everything else, `honesty_status` stops muting on
`watching_socket: false`, and no badge, pill or per-island surface returns.
Canonical wording: `docs/ui/chrome.md` §"The gear is the status".
*Red test:* `honesty.test.js`: browser-shell inputs with a dropped socket →
status ≠ ok.
*Fixed 2026-09-07 (`1ec7ab2e`):* `honesty_status` no longer mutes — a reported
drop is a fact whoever passes `watching_socket`; the flag only decides whether
*silence* may be called "Home ✓" (the guest door holds no socket and claims
nothing). `Shell.svelte` stops passing `watching_socket: false` and feeds a
`signed_out` input. The channel is **hue, not jam**: chrome.md's two channels
make a lost connection a standing state (like offline), while the jam is a
failed write that the next landed write clears — the frame already took
`news.tone`, so the fix was the unmute. The launcher's `SyncStatus` line is
gone (no launcher-only words); no badge or pill returns; standalone doors
(`!IN_SHELL`) keep `Status.svelte`'s dot, which now also carries the signed-out
sentence. Signed out is an *act*, not a status: one bottom-left `button.way-in`
rendered only while `news.actionable` (the stranded island's Reload rule).
Pinned by `honesty.test.js::in a plain browser a dropped socket is bad news
whoever holds the socket` and `::signed out in a browser is actionable words,
never a spinner, and beats a dropped socket`. Promise 12's pending closed.

**WEB-2 [DATA · med-high] Zombie writes: the send queue and the reply timeout disagree about one write's fate.**
`socket.ts:406` queues `m_str` with no TTL and no link to its callback; the
15 s timer (`:394-399`) deletes the callback and reports *failure*, but on
reconnect `tick_messages` (`:370-376`) sends the message anyway — the server
applies a write the UI reported failed (the late reply hits a deleted
callback, `:503-511`, silently). User retries → duplicate/conflicting write.
Meanwhile `detach()` (`:334`) silently discards the same queue — two
opposite fates for the same situation, neither told to the user.
*Fix:* tie queue entries to their callback ids — a timed-out entry leaves
the queue (or the timeout doesn't fire for queued-not-sent writes; "queued,
will send on reconnect" is the honest grey-check state).
*Red test:* send while disconnected, let the timeout fire, reconnect →
either the write lands AND the UI said pending, or it doesn't AND the UI
said failed — never "failed then landed".
*Fixed 2026-09-07 (`e7dd9510`):* the queue holds `{id, text}`; `send()`
registers the callback with no timer and `transmit()` arms the 15 s clock only
when the bytes leave — "queued, will send" is the honest grey-check, never a
failure — and `transmit` drops any entry whose callback is already gone, so
nothing the caller heard "failed" can land later. `detach()` was already
consistent (queued callbacks get "Connection released" and the queue empties in
the same breath); a sign-out (WEB-4) tells queued writes the same way with
home's sentence. The lifecycle inversion is untouched. Pinned by
`socket.test.js::a write queued while disconnected is never reported failed and
then sent` (red before), plus two already-true pins (`a write that timed out on
the wire is not resent by the reconnect`, `letting go tells a queued write it
will not be sent`).

**WEB-3 [DEATH · high] A failed island import leaves a permanently opaque shell.**
`shell.js:76-79`: `raise(next)` → `navigate` → `await show()` → `drop()`,
no try/catch anywhere (`show()` `:32-41` likewise); `mount_island`'s
`import()` (`islands.js:86`) rejects when offline or — the everyday case —
after a **deploy invalidates the old tab's hashed Parcel chunks**. The old
island is already destroyed, so the cover stays (`cover$ = "hold"`,
`drop()` unreached) or the host goes blank. Only a manual reload recovers.
*Fix:* catch around the import: restore the previous island or show a
"reload to continue" sentence (deploy-invalidation makes reload the right
answer).
*Red test:* reject the dynamic import in a shell test → the user sees the
sentence, not an opaque slab.
*Fixed 2026-09-07 (`a7aef78a`):* `mount_island`'s flow moved to a svelte-free
`web/common/stores/stranded.js` (`mount_with(host, entry, load, { root, announce,
online, reload })`); `islands.js` delegates and never rejects. On failure the host gets
a plain-DOM island — `New version — reload to continue.` (or `You're offline — reload
when you're back.` when `navigator.onLine` is false) with a Reload button; the entry is
announced so the machine poses as the island the URL names; the cover flow is untouched
(`show()` resolves, `drop()` runs — the sentence is what's under the slab, never a bare
cover). `shell.js`'s `on(entry)` treats a stranded island as not-the-one-you're-on, so
re-tapping the link retries the import. Pinned by `web/common/stores/stranded.test.js`
(5 of 6 red before). No routes, stores or links moved — no atlas re-render.

**WEB-4 [LIE · med] Expired session mid-use: infinite silent reconnect, no way back in.**
`socket.ts:258-271` retries forever with one message for every close reason
— a 401'd upgrade is indistinguishable from a down server; `ever_opened`
(`:125`, "no = likely an auth/server problem") is **read by nothing** but a
test; `user.ts:7` fetches claims once per load so the shell never re-learns
it's signed out. The Tauri side does it right (`signed_out` pending state,
`app/src/shell.js:33-35` breaks the redirect loop) — copy it.
*Fix:* on repeated immediate close-before-open, probe `/auth/user` once;
401 → surface "signed out — log in again" instead of reconnecting forever.
*Fixed 2026-09-07 (`e7dd9510`):* `attach()` marks `opened = false`; a close
before open counts a refusal; two in a row call an injectable `probe` (default
`fetchE("/auth/user")`) — a 401 *or* a `public` answer is signed out, an
unreachable box is "unknown" and is asked again only while unknown. Signed
out: the reconnect timer is cleared, the status reads `Signed out — log in
again`, a page-wide `signed_out$` (in `status.ts`, so the socket can write it
without `user.ts`'s load-time fetch; re-exported from `@stores/user`) tints the
shell and shows the act → `login()` → `/login?path=<here>`; queued writes are
told and dropped. `wake()` is the click-free way back: signed in elsewhere, the
page focuses, the dial opens, `on_open` clears it. The bridge socket never
closes, so the app path is untouched. The signed-out sentence is handed to
callbacks as a *refusal* constant (the editor hands the typed text to the
clipboard, per WEB-6), not a give-up — `autosave.test.js`'s guard reads give-up
literals only. §6 item 4 rode along: `ever_opened` now decides "is this open a
reconnect" for WEB-5 (WEB-4 needed a per-dial `opened` + `refused` run
instead); the dead read in the old test became `refused === 0`. Pinned by three
`socket.test.js` cells (`a socket home keeps refusing is asked why once, and a
401 means signed out — not reconnecting forever`; `a box that is merely down
keeps the reconnect loop, and is asked again`; `signed out, a queued write is
told with home's sentence and leaves the queue`), all red before.

**WEB-5 [LIE · med] `request_on: false` subscriptions are never healed after a reconnect.**
`socket.ts:233-237` re-requests only `!!request_on` subs on open;
`Edit.svelte`'s `chunks/<id>/value/diff` (`:52-54`) and `chunks/<id>` view
(`:66`) are both `request_on: false`, so a diff lost during a disconnect
isn't recovered — the hash-heal (`:76-88`) waits on a refresh only the
*next* edit by anyone triggers. A co-edited note that goes quiet stays wrong
indefinitely.
*Fix:* a `reconcile_on_reconnect` hook per sub (for the editor: re-request
the view once on reconnect while dirty).
*Fixed 2026-09-07 (`e7dd9510`, wiring `b50546df`):* a per-subscription
`request_on_reconnect: true` re-requests a `request_on: false` view on every
reconnect, never on the first open. Wired on `chunks/<id>` (the view, whose
`value_hash` drives the editor's existing hash heal). **Deliberately not wired
on `chunks/<id>/value/diff`:** chunk's `socket.rs` `piece == "value"` branch
ignores trailing segments, so a bare request for `…/value/diff` is answered
with the *whole value* echoed under the diff's resource, and `store.js` would
`applyDiff` it character by character — garbling the editor. Found on the way:
`chunks/<id>/value/<anything>` reads as `value` server-side, a latent trap that
wants a one-line refusal in chunk (Phase 4, beside CHUNK-5). Pinned by
`socket.test.js::a push-fed view can ask to be re-requested on reconnect, once;
one that didn't ask is left alone`.

**WEB-6 [DATA · high] A failed autosave reverts the editor, deleting what the user typed.**
`web/apps/chunk/pages/Edit.svelte:206-215`: on rejection,
`editor.value = v_` (last server value) — everything typed since the last
ack is discarded. Rejections include `"Request timed out"` (`socket.ts:397`,
fires at 15 s while reconnect backoff runs 10-60 s) and
`"Connection released"` (`socket.ts:340`) — *transient network events*. With
WEB-2, the sequence is: offline lied (WEB-1), then destroyed the paragraph,
then saved it after saying it failed. In-app the journal makes this
near-unreachable; in a browser it's a data-destroying reset on a timeout.
*Fix:* never revert on transient classes — keep the buffer, mark pending,
re-send; revert only on a true server refusal (and even then, offer the
typed text as a copy — promise 6's spirit).
*Red test:* reject an autosave with the timeout sentence → the textarea
still holds the typed text.
*Fixed 2026-09-07 (`bab86546`):* the decision is a pure module,
`web/apps/chunk/pages/autosave.js` — transient is exactly the socket's own
give-up sentences ("Request timed out", "Connection released") or no
sentence at all: the editor is untouched, `last_sent_value` stays at the last
ack, and a retry rides the note's own debounce (re-arming while the socket is
down — no second write queue); a true server refusal reverts, but the typed
text goes to the clipboard first with a card saying so (a conflict *chunk* per
failed autosave would spam; the clipboard is the cheapest honest copy). Same
seam: the debounce now captures the note id, so the last 500 ms of typing
before switching notes saves under the right note. Pinned by
`autosave.test.js`, including a source-level guard that `TRANSIENT` equals the
literals `socket.ts` hands to error callbacks. WEB-2's zombie can still
duplicate one write while the socket is down — Phase 3.

**WEB-7 [DEBT · low] navigate() discipline is enforced by comments only.**
Audit found **0 live violations** (the two cross-app buttons in chunk's
`Drawer.svelte:37-59` are commented out; Identity/Safety/Albums carry the
rule and use `app_href`) — but a cross-island `<Link to>` would silently
reintroduce the blank page: `routing/Link.svelte:31-36` preventDefaults, so
the shell delegator's `e.defaultPrevented` check (`shell.js:123`) skips it.
*Fix:* a grep-based check in `agent web`/CI (islands must not `<Link>` to
another island's prefix), or teach `Link.svelte` to refuse cross-island
`to`s at dev time.
*Fixed 2026-09-07 (`7e47d620`), both halves:* `web/lint_islands.js` reads
which prefixes are islands from `registry.js` (as text, like its own test),
blanks comments, and over `web/apps/**` + `web/common/**` refuses a literal
`<Link to>`/`navigate()` resolving to another island than the file's own, any
`navigate(app_href(…))`/`<Link to={app_href(…)}>`, and a literal `href` into
another island — told the exact `app_href` to write. One line per finding,
silent when clean, exit 1. It runs first in `build web`, so every producer of
`web/dist` refuses in ~50 ms, and in `yarn test`. The vendored
`web/common/routing/Link.svelte` (not `web/deps/`) refuses a cross-island `to`
at dev time inside the shell with the same sentence and no navigation; the
production bundle carries neither the sentence nor the branch (verified on the
dist). The real tree is clean, Search and Resolve included. Known gap by
design: a *computed* `navigate(x)` into another island is caught by neither
half. Fifteen cells in `web/lint_islands.test.js`.

**WEB-8 [LIE · low] Small honesty seams, batched.** (a) First reconnect
delay is a flat 10 s and backoff *starts* there (`socket.ts:121, 270`) —
mitigated only by `wake()` on refocus; consider 1-2 s first retry. (b)
Binary brotli frames are decoded via an awaited `arrayBuffer()` per frame
with no ordering contract (`socket.ts:455-464`) — chunk-only, FIFO in
practice; note it. (c) `bridge.js:247-250`: a core refusal of `socket_send`
is only a console.warn; the caller waits the full 15 s generic timeout
instead of hearing the core's sentence — forward the refusal. (d) Stale
queued view-requests replay after the on-open re-request and their replies
land last — benign for parameterless views, worth knowing for
`views/all/paged`. (e) The island-swap announce race (`islands.js:89` vs
`shell.js:39`) can leave the loser's body hue/dataset — cosmetic.
*(c) fixed 2026-09-07 (`c600dbc0`):* the finding lives in `app/src/bridge.js`
(the ledger's `bridge.js`; `web/common/stores/bridge.ts` holds no
`socket_send`). A rejected `socket_send` still logs and now also answers the
caller through `_refuse(text, why)` — the node's own `{id, type: "Err",
resource, value}` shape — immediately; fire-and-forget refusals stay silent (a
fake Ok would be invented data). Pinned by `app/src/bridge.test.js::a message
the core refuses is answered with the core's sentence, not the 15 s timeout`.
(a), (b), (d), (e) stand as named.

*Ugly but fine:* the SocketDB lifecycle inversion (subscription count = 
connection lifecycle) is genuinely good — don't redesign it to fix WEB-2;
the callback map itself doesn't leak (timeout and `detach` both clean it);
no service workers and no web-side write queue is *consistent* with "the
guest door queues nothing" (`honesty.ts`) — the journal is Rust-side by
design.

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
| ✅ `bc8fc4cd` VREJI-2 cache retain + cap; ✅ `a5f5614a` VREJI-3 writer `spawn_blocking`, non-panicking `record_json` | `slepau/vreji/src/ends.rs`, `common/src/vreji.rs`, `sonnerie.rs` | S each |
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
`conn.rs`'s 3819 lines are coherent, not accretion. The one real hole is the
hardest property (Fresh reunion copies) being validated only through a code
path that doesn't match its production caller.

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
