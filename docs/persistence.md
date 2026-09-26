# Persistence

> **Status: built** (2026-09-07; services re-counted 2026-09-26 at
> `c79826f0`). `common::spine` carries nine services — auth, chunk, kurji,
> lanli, progra, samn, tavla, vreji and zarci
> (`slepau/*/src/db/spine.rs`, `slepau/zarci/src/store/spine.rs`; tavla's
> is `slepau/tavla/src/conversation/spine.rs`), and eight of them run the
> spine backup lane (`slepau/*/src/serve.rs`) — vreji's is built and
> deliberately unregistered (`docs/family_services.md`); samn's schedule
> left the data blob for a spine config row (`schedule.txt` is its
> view); auth's
> `max_age`/default claims left it too (spine config rows, no row = the
> code default); the CLI door is `talebox spine
> <auth|chunk|kurji|zarci> ls|cat|oplog|export|verify|compact|config`
> (`slepau/talebox/src/spine.rs`), `config` being the knob; the retention
> sweep is one implementation (`common::sonnerie::retention`) run by
> samn's and vreji's 2-hourly upkeep. Kept as the laws and the record of
> why.
>
> **A naming note (2026-09-11).** `media` was renamed `kurji` — the
> service and its doors on 2026-09-08 (`docs/kurji.md` seam 5), its pool
> dataset and data-at-rest names on 2026-09-11. The delay was the point:
> `common::utils::pool_dataset` took a box's dataset name from the DB
> file's *filename*, so renaming the file would have booted a fresh empty
> spine and orphaned every sealed head the box already held — a blank
> gallery. D4 then named the dataset outright (`POOL_DATASET`, checked
> against the derivation by `common::conf`), which made the file name
> movable, and the clean-install rule made the move safe: no box in the
> field carries heads under `media`, and `.tmp/` is wiped between runs.
> So `KURJI_DB_PATH` reads `node/kurji.db.json`, `KURJI_CACHE_PATH` and
> `KURJI_DB_BACKUP_FOLDER` follow, the pool dataset is `kurji`, and
> `slepau/talebox/tests/it/config_audit.rs` pins it.
>
> Two things deliberately keep their names: the serving folders
> (`node/media`, `node/media_cache`, `MEDIA_FOLDER`/`CACHE_FOLDER`) and
> the vreji rows (`media_*`). They name a body of work, not a dataset.
> `common::conf::DATASET_ALIASES` still reads the retired spelling, so a
> head or a peer that says `media` resolves to kurji rather than becoming
> a channel this box doesn't have.

How anything in Slepau that holds data across a restart should behave — the
laws, the stores, the budgets, and the migration out of what we have now.
kurji's spine (`docs/kurji_planner.md`, `docs/anchor.md` M0b) is the built
reference; this doc generalizes what it proved.

## Background: what this replaces

The grandfathered pattern was one hand-written `DBData` struct per service:
mirror the whole in-memory DB into serde, write it as one JSON file (atomic
tmp-then-rename; no fsync until timeline Phase 1), on a 2-hour timer plus an
exit hook, with a
plaintext backup rotation (`backups/<days>.json`, 90d/12m) and a debounced
encrypted **pool seal** riding the same whole-DB serialization. It was simple,
debuggable, and wrong in four ways that only show up over time:

- **The crash window.** auth and zarci saved every 2 h + on exit — `kill -9`
  and up to two hours of *logins* and *sales* are gone. The ack was a lie.
- **Write amplification.** A kurji box with 100MB of metadata rewrote it 12×/day
  — ~1.2GB/day of writes carrying zero new information, on SD-card boxes.
- **A real bug.** chunk sealed to the pool ~5 s after every write, but the boot
  ladder preferred the db.json file, which only rewrote every 2 h. A hard crash
  left a pool head newer than the file — and boot silently took the stale file.
- **Policy in data.** Config maps rode inside `DBData`, freezing the
  initializing binary's defaults into every box with no interface to change
  them (see the planner's "Defaults, retuned" — cured there, then in
  samn's schedule and auth's `max_age`/default claims; no carrier is left).

kurji already left: `spine.redb`, write-through per mutation, an op-log,
two-speed durability (fsync on precious commits, one barrier per request on
the batch lane), verified one-time import, ≈0 acked loss. That is the model.

## The laws

1. **Two kinds of bytes, two laws.** *Truth* (acked user actions) is durable
   at ack time — locally write-through, replicated within a stated, small RPO.
   *Derivable* (indexes, caches, conversions, waveforms) is never backed up,
   only rebuilt — and the rebuild path is tested.
2. **The ack is the contract.** If the server said OK, a `kill -9` one
   millisecond later loses nothing. No timer between the user and durability.
3. **Append is the native shape of truth.** Every service's truth is an event
   stream (a chunk edit, a user created, a sale, an ingest). Snapshots are an
   optimization *of* the log, not the storage model.
4. **Policy is code, config is a CLI away, data is neither.** Defaults ship in
   the binary and retune with it; the sanctioned knobs live behind the CLI/
   admin door; neither rides inside the data store. A knob is a row *only
   while it's turned*: a setting put back to "the default" drops its row, so
   every box nobody configured follows the binary.

   **Amended 2026-09-08** (`docs/auth_super.md`, §9). The knobs are now one
   store, `knobs.json`, beside the pool — `config/knobs.toml` says what a
   setting *is* and holds every default, and `common::knobs` resolves
   `row → env → default`, so a keeper's phone beats what the installer
   shipped and *back to default* uncovers the env underneath rather than
   freezing today's number. Every service reads that file off the disk the
   way it reads `keys/`; **auth is the only writer**, which is what keeps it
   out of the data store and out of the wire both. The defaults still ship in
   the binary — they ship in the table the binary bakes in.

   And the half that changes: **a box restored from a head comes back with
   its choices, not on the code default.** Auth seals `knobs.json` as the
   bare `knobs` dataset on every save and materializes it at boot when the
   disk has none. Knobs are neither policy nor data — they are the box's
   *choices* — and the keeper who set eight things up on a Sunday should
   not do it again after a restore. The seal is box-local because it is
   signed by the box whose choices they are, which the pool accepts on the
   signer's own key; the record may spell the same thing as
   `[datasets.knobs] write = "<box>"`, but the seal does not wait on one.
   The dataset pickers leave `knobs` out: a pen on another box's choices
   means nothing.
5. **Transactional container, greppable rows, swappable encoding.** The
   problem with JSON was never JSON — it was one giant JSON file as a write
   unit. JSON rows inside redb keep atomic partial writes and human-readable
   records; if boot profiling ever complains, swap a table's row encoding
   (postcard) without touching the container.

## The stores — one winner per law

> **Truth goes in the spine. Observations go in sonnerie. The op-log is the
> spine's delta mechanism, never a data store.**

- **The spine** (`redb`, per service — extraction of kurji's into
  `common::spine`): rows + config + op-log, write-through, two-speed
  durability. Holds everything anyone needs in five years.
- **Sonnerie** holds *retained observations* — samn's sensor readings,
  vreji's activity records. Nothing replays them to rebuild state; they *are*
  the state, queried by key and time range. Two structural properties redb
  can't offer keep it in the tree: **multi-process shared append** (every
  slepau appends to vreji's dataset; each txn is its own file until
  compaction — redb holds an exclusive lock, one process, period) and
  **dense-series file size** (compacted sorted segments, tens of bytes per
  reading, vs. 3–10× that for row-per-reading in redb, which also never
  shrinks and doesn't compress).
- **The op-log** is a *trimmed replay log of mutations* — undo, audit, pool
  deltas. Its records expire behind checkpoints; an op-log that grows forever
  is a bug. Telemetry in the op-log breaks the trim rule for one of its
  tenants forever — don't.

The boundary is a property of the data, not a mood: *is it replayed or
queried? does anyone need it in five years?* Sonnerie stays a **leaf**, never
load-bearing for truth — if samn ever grows something precious, that datum
moves to its spine. Only truth gets pooled; observations are unrepeatable but
low-value-per-record, local-only, governed by retention.

## Checkpoints, deltas, trim

The pool lane seals **checkpoint + ops-since**, not a whole snapshot per seal.
Deltas are bytes-proportional-to-change, so chunk-class services can seal
per commit — household RPO ≈ 0 — while total pool bytes go *down*.

- **Checkpoint when** `ops_since_checkpoint > 10_000` OR
  `24 h elapsed && at least 1 op` — plus one free checkpoint on clean
  shutdown, so every clean restart is a fresh base.
- **Trim behind the checkpoint, a proven live floor, and an installed
  base.** The seal lane cuts a checkpoint and then drops each author's
  entries below the checkpoint, the newest base that covers it, and the
  lowest mark any live peer's head advertises — the union of live marks is
  the oldest thing anyone still needs. A member box whose floor cannot be
  proven — nothing live published yet, no believable head, an unreadable
  head — gets an **empty** floor and keeps every fact: silence is not a
  claim of zero, and a later joiner or a refold may still be owed it. And
  a drop needs a base at all: a schema that cannot fold over its
  checkpoint (`Fold::fold_over` answers `None`) keeps every fact,
  `dropped: 0` — a visible disk cost, never silent corruption. The price
  is named: a one-box family's log grows until a live peer's seal covers
  it. Wall time never drops truth.
- One heuristic, one trim rule derived from it, no independent timers. The
  2-hour backup ritual retires; "the timer" becomes the checkpoint policy,
  which is data-driven.
- **The envelope carries its own format number** (`spine_seal`), and the
  boot ladder refuses one from a newer build by name — the same "old code
  never reads data from the future" the pool head already enforces one
  layer down — and equally refuses a head that verified and doesn't fold.
  A head that *exists* never becomes an empty default: that DB would be
  sealed back over the real one within the hour. A head with no
  `spine_seal` at all is refused the same way, not folded as plain Data:
  the ladder is savefile → pool head → empty, and the savefile is a
  one-time transplant from this build's own export, not a rotation.

Plaintext dumps survive only as an **explicit, on-demand CLI export** —
break-glass against our own crypto bugs, eyes open — never a rotation writing
the household's notes to disk in the clear on a schedule.

## Budgets: what each service could consume

One household, decades. Nothing here ever needs a query engine — the worst
ceiling fits in RAM on a Pi. Slepau's scaling problem is write amplification
and crash windows, not read volume — which is why redb + sonnerie, not sqlite.

| Service | Truth ceiling | Shape | Store |
|---|---|---|---|
| auth | 10s of users, 100s of invites/sessions — **low MBs, forever** | tiny rows + audit ops | spine ✅ |
| chunk | decades of writing, 10–100k chunks — **10–200MB** + edit history (`db/history.rs`, the 32-step / 30-day window) | doc rows + op-log | spine ✅ |
| kurji | 50–500k records — **50–500MB** metadata (blobs separate) | rows + op-log | spine ✅ |
| zarci | sales/inventory events, unbounded by design | **pure event log**; `Store` is a fold | spine ✅ |
| samn | sonnerie history + KBs of config | time-series + config | spine ✅ (config; `schedule.txt` is its view) + sonnerie (a year raw, then 5-min means ✅) |
| vreji | activity records, unbounded | time-series | sonnerie (kept, or `storage.log_keep` in seconds ✅) |
| lanli | rebuildable facts + f16 sidecars ("a re-sweep, never a loss") | rows + op-log | spine ✅ (the old savefile is deleted, not read; the f16 sidecar stays a file) |
| lasna | stateless (fed doc is `common::federation`'s) | — | — |

## Retention (observations only)

Truth is never expired — it's trimmed behind checkpoints (ops) or kept (rows).
Observations get a shared retention sweep, one implementation
(`common::sonnerie::retention`), per-dataset policy:

- **vreji: indefinite by default**, configurable. Activity records are small
  and people grep old ones; deleting by default costs more trust than disk.
  The knob is `storage.log_keep` (`config/knobs.toml`), counted in
  **seconds**: `0` — the default — keeps everything. The old
  `LOG_RETENTION_DAYS` counted days and is deliberately **not** read as this
  knob, so a box that still sets it keeps everything
  (`slepau/vreji/src/serve.rs`).
- **samn: downsample after a year to 5-minute means.** Raw cadence matters for
  a week of debugging, not for last spring's temperature graph. One mean per
  limb per bucket, stamped at the bucket's start, in the wire's own encoding
  — sensors average, a light is on if it was on, a node's info keeps its
  last word — so the UI reads folded history exactly as it reads raw.

Neither store does retention automatically — we own the sweep either way, so
we own it once: `maintenance_service`, the 2-hourly beat that already
compacted the log, sweeps its service's dataset first and compacts second.
Sonnerie is append-only with delete *markers* (a marker hides the rows of
every transaction file sorted before it), so a fold commits its means first
under the name that sorts last, then the markers — a crash in between leaves
raws and means side by side and the next sweep folds from the raws again. A
row the sweep can't read is carried verbatim, never dropped. The compaction
right after is what rewrites `main` without the hidden rows.

## The CLI door

Phasing out db.json deletes the only inspection interface most services had;
the CLI replaces it and becomes the sanctioned config interface (law 4). It
lives in the one binary — `talebox` grows subcommands, no new artifact.

One wrinkle decides the design: **redb holds an exclusive lock**, so:

- **Box stopped** → open the spine file directly. **Built.**
- **Box running** → same verbs over localhost/unix socket with admin auth.
  **Owed**: today a running box wins the lock and every verb answers with
  one line — stop it first (`slepau/talebox/src/spine.rs`).

The verbs:

| Verb | What it answers |
|---|---|
| `ls` | what records does this service hold |
| `cat <id>` | one record, greppable JSON |
| `oplog tail` | what just happened / audit trail |
| `export` | break-glass plaintext dump, on demand |
| `verify` | do counts/hashes agree with the pool |
| `compact` | reclaim redb's never-shrinking file |
| `config [key [value]]` / `--unset` | the knobs (law 4): list, read, turn, or back to the code default; the core's bookkeeping rows list but never turn |

Design the verbs *before* extracting `common::spine` — "what would I ask a
stopped box" is the forcing function for which tables and cursors the crate
must expose.

## Migration order

All five steps below have landed, in this order; the interim rule at the
end no longer applies to any service.

1. **Extract `common::spine` while porting auth.** Smallest dataset, simplest
   rows, lowest blast radius — the second consumer that forces genericity.
   Closes auth's indefensible 2 h window and lands the op-log as a security
   feature: "who minted the invite that admitted this box" is auth's own
   truth, not vreji's expendable telemetry.
2. **zarci.** Most value at risk (money on a 2 h timer), and an event log is
   *less* code than what it has: the events become the spine's truth and
   `Store` becomes a fold rebuilt at boot.
3. **chunk.** The `OpRing` inside the savefile moves into its real home;
   per-commit pool deltas are the prize (household RPO ≈ 0 for the writing).
4. **samn's schedule** moves out of the data blob — same disease kurji's
   policy had, same cure (code default + a knob outside the data). Landed
   as `schedule.txt`; auth's `max_age`/default claims took the same cure
   after it (config rows the admin door and `spine auth config` turn, no
   row = the code default, an old savefile's copy lifted at import once).
5. kurji is done. lanli gained its spine with the record waves (the old
   savefile is deleted, not read); vreji's is built but deliberately
   unregistered, and lasna stays stateless (`docs/family_services.md`).

Until a service migrates, the interim rule stands: the boot ladder must
prefer **the newest of file vs. pool head** (the chunk bug), and mutations to
precious data call `notify_saved()` at minimum.

## Gotchas (keep current)

- **redb is single-process.** No CLI against a running box's file, no shared
  redb log across processes — that's why sonnerie keeps the shared-append
  role and why the CLI's running-box mode is still owed.
- **redb never shrinks.** Trim frees pages for reuse, not disk; `compact` is
  the reclaim story.
- **A seal is a snapshot too.** Killing db.json doesn't kill O(N)-per-save by
  itself — checkpoint+delta sealing does.
- **`save_db` and `cache.json` share one atomic write** —
  `common::init::write_atomic`: tmp → fsync → rename → fsync the directory,
  a failed save takes its tmp with it. Reach for it before copying a
  tmp-then-rename of your own; the older hand-rolled copies (auth's revoke
  table, `reset_pass`, first boot) predate it.
- **Trim serves two masters.** Undo depth is the checkpoint; federation
  catch-up is the live marks' floor. When the two disagree, the marks win —
  a trim the floor cannot prove is withheld, not guessed.
