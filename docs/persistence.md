# Persistence

> **Status: built** (2026-09-07; services re-counted 2026-09-26 at
> `c79826f0`, rilti's log added 2026-11-20). `common::spine` carries ten
> services — auth, chunk, kurji, lanli, progra, rilti, samn, tavla, vreji and
> zarci (`slepau/*/src/db/spine.rs`, `slepau/zarci/src/store/spine.rs`,
> `slepau/rilti/src/spine.rs`; tavla's
> is `slepau/tavla/src/conversation/spine.rs`), and eight of them run the
> spine backup lane (`slepau/*/src/serve.rs`) — vreji's is built and
> deliberately unregistered (`docs/family_services.md`), and rilti keeps a
> log and no rows, so it has no checkpoint to cut and runs none; samn's schedule
> left the data blob for a spine config row (`schedule.txt` is its
> view); auth's
> `max_age`/default claims left it too (`knobs.json`, no row = the
> code default); the CLI door is `talebox spine
> <auth|chunk|kurji|zarci> ls|cat|oplog|export|verify|compact|config`, plus
> `talebox spine tavla ls|cat|export` off its transcripts' files
> (`slepau/talebox/src/spine.rs`), `config` being the knob; the retention
> sweep is one implementation (`common::sonnerie::retention`) run by
> samn's and vreji's 2-hourly upkeep. Kept as the laws and the record of
> why.
>
> **The savefile lane is deleted** (2026-10-04). The whole-DB
> `db.json`/`cache.json` save-and-seal loop — `backup_service`, `save_db`,
> `Cache` and the folder it was kept in — is gone
> (`common/src/init/backup.rs`, `common/src/init/mod.rs`), and with it the
> last whole-DB serialization on a timer: what seals is
> `spine_backup_service`, checkpoint + ops-since, for every service, and
> the one atomic write left is `common::init::write_atomic_with`.
>
> **A naming note (2026-09-11).** `media` was renamed `kurji` — the
> service and its doors on 2026-09-08 (`docs/kurji.md` seam 5), its pool
> dataset and data-at-rest names on 2026-09-11. The delay was the point:
> `common::utils::pool_dataset` took a box's dataset name from the DB
> file's *filename*, so renaming the file would have booted a fresh empty
> spine and orphaned every sealed head the box already held — a blank
> gallery. D4 then named the dataset outright, which made the file name
> movable, and the clean-install rule made the move safe: no box in the
> field carries heads under `media`, and `.tmp/` is wiped between runs.
> The dataset is `kurji` because that is the service's own name
> (`common::conf::Conf::pool_dataset` — the home-relative sweep of
> 2026-10-04 retired the last spelling that could disagree with it), and
> `slepau/talebox/tests/it/config_audit.rs` pins it.
>
> One thing deliberately keeps its name: the vreji rows (`media_*`). They
> name a body of work, not a dataset.
> The retired dataset spelling is not read: a head or a peer that says
> `media` is a channel this box doesn't have (the compat sweep of
> 2026-09-26; `docs/timeline.md`'s compatibility rule).

## The laws

1. **Two kinds of bytes, two laws.** *Truth* (acked user actions) is durable
   at ack time — locally write-through, replicated within a stated, small
   RPO. *Derivable* (indexes, caches, conversions, waveforms) is never backed
   up, only rebuilt — and the rebuild path is tested.
2. **The ack is the contract.** If the server said OK, a `kill -9` a
   millisecond later loses nothing — no timer between the user and durability.
3. **Append is the native shape of truth.** Every service's truth is an event
   stream; snapshots are an optimization *of* the log, not the storage model.
4. **Policy is code, config is a CLI away, data is neither.** Defaults ship in
   the binary and retune with it; the sanctioned knobs live behind the CLI/
   admin door; neither rides inside the data store. A knob is a row *only
   while it's turned*: a setting put back to "the default" drops its row, so
   every box nobody configured follows the binary.

   **Amended 2026-09-08** (`docs/auth_super.md` §9): knobs are the box's
   *choices*, never policy or data — one `knobs.json` beside the pool,
   `config/knobs.toml` holding every default, `common::knobs` resolving
   `row → env → default`, **auth the only writer.** A box restored from a
   head comes back with its choices: auth seals the file as the bare `knobs`
   dataset and materializes it at boot when the disk has none.
5. **Transactional container, greppable rows, swappable encoding.** The
   problem with JSON was never JSON — one giant file as a write unit. JSON
   rows inside redb keep atomic partial writes and human-readable records;
   swap a table's encoding (postcard) without touching the container.

## The stores — one winner per law

> **Truth goes in the spine. Observations go in sonnerie. The op-log is the
> spine's delta mechanism, never a data store.**

- **The spine** (`redb`, per service — extraction of kurji's into
  `common::spine`): rows + config + op-log, write-through, two-speed
  durability — everything anyone needs in five years.
- **Sonnerie** holds *retained observations* — samn's sensor readings,
  vreji's activity records — queried by key and time range, never replayed to
  rebuild state. Two properties redb can't offer keep it in the tree:
  **multi-process shared append** (redb holds an exclusive lock, one process,
  period) and **dense-series file size** (compacted sorted segments, tens of
  bytes per reading, against 3–10× row-per-reading in redb, which never
  shrinks or compresses).
- **The op-log** is a *trimmed replay log of mutations* — undo, audit, pool
  deltas. Its records expire behind checkpoints; an op-log that grows forever
  is a bug. Telemetry in the op-log breaks the trim rule for one of its
  tenants forever — don't.

The boundary is the data's: *replayed or queried? needed in five years?*
Sonnerie stays a **leaf**, never load-bearing for truth.

## The room's durable facts

Most of chunk's `stage/{device}` row is **live**: `bed`, `show`, `error`, the
stamps and the freshness window are the room's present tense, and
`slepau/chunk/src/db/cue.rs`'s module doc says why a box that restarted owes
nobody a replay of them — a screen re-echoes its row on boot and a hand
re-casts.

**Two fields are facts, not state**: `name` (a hand's word for the screen,
`docs/vidni.md` §7.4) and `idle` (what the screen shows at rest, §7.5). The
fridge is still the fridge after a restart, and the kitchen should not have to
name it again — so they live in chunk's **`devices` table**, one JSON row per
device, written through the spine in the same durable transaction as the act
that accepted them, and loaded back at boot. `DBData` carries them beside the
member's `marks` and `reads`, so a checkpoint or a backup restores the names
and the pins with the notes. The row mints no op of its own: it is restated
whole, the way `history`'s rows are, and a checkpoint carries it.

**One stamp per field, one row per device.** The two fields have different
authors — `name` is a hand's, `idle` the device's own — so each carries its own
box stamp inside the row (`{name: {value, at, by}, idle: {value, at, by}}`),
and an act that names only one leaves the other exactly as it stood: a
device's boot `idle` cannot clobber a hand's rename, and a hand's rename cannot
clear what the fridge was showing. A field named `null` is cleared, and a
cleared field is a fact too: the row is restated with the field absent, never
deleted, so a reopen still says the screen has no name.

**A fact does not make a screen live.** The roster is the fresh live rows and
nothing else; a fact left in the map by a box that restarted, or by a screen
whose row was pruned, is not listed until the device echoes again. When it
does, the row comes back carrying the name and the idle it was showing.

## Checkpoints, deltas, trim

The pool lane seals **checkpoint + ops-since**, not a whole snapshot: deltas
are bytes-proportional-to-change, so chunk-class services seal per commit —
household RPO ≈ 0 — while pool bytes go *down*.

- **Checkpoint when** `ops_since_checkpoint > max(10_000, core_rows / 4)` —
  a fixed floor on a small spine, a quarter of the corpus once that is more
  — OR `24 h elapsed && at least 1 op` — plus one free checkpoint on clean
  shutdown, so every clean restart is a fresh base.
- **Trim behind the checkpoint, a proven live floor, and an installed
  base.** The seal drops each author's entries below the checkpoint, the
  newest base that covers it, and the lowest mark any live peer's head
  advertises: the union of live marks is the oldest thing anyone needs. A
  floor that cannot be proven — nothing live published, no believable head,
  an unreadable head — is **empty** and keeps every fact; silence is not a
  claim of zero, and a later joiner or refold may be owed it. A drop also
  needs a base that folds: where `Fold::fold_over` answers `None`, keep
  every fact, `dropped: 0` — disk cost, never silent corruption. Wall time
  never drops truth.
- **Trim serves two masters.** Undo depth is the checkpoint, federation
  catch-up the live marks' floor; when the two disagree the marks win.
- **Rewind pointers are pool marks, not copies.** An entry's prior versions
  keep their sealed manifest addresses in the pool's mark set
  (`slepau/kurji/src/serve.rs`'s `Originals`, which reads the tree's
  history), so GC leaves those bytes while a pointer stands and may sweep
  them once the tree's own box budget trims the last one — reachability, and
  no second timer: the trim rides `DB::flush_tree` and boot housekeeping.
  The grace is the op-log window, so a trim can never outrun the sweep.
- One heuristic, one trim rule derived from it, no independent timers.
- **The envelope carries its own format number** (`spine_seal`), and the
  boot ladder refuses one from a newer build by name — old code never reads
  data from the future, as the pool head enforces one layer down — and
  refuses equally a head that verified and doesn't fold. A head with no
  `spine_seal`, or one that *exists*, is never folded as plain Data or made
  an empty default: the ladder is pool head → empty, and the empty world is
  only for a box with no head at all.

Plaintext dumps survive only as an **explicit, on-demand CLI export** —
break-glass against our own crypto bugs, never a scheduled rotation in the
clear. The 2-hourly plaintext dump, and the `cache.json` tick that paced
it, went with the savefile lane (2026-10-04): the bytes a seal reads are
the checkpoint spool and the ops after it, and the pool holds them sealed.

## Retention (observations only)

Truth is never expired — trimmed behind checkpoints (ops) or kept (rows).
Observations get one shared sweep (`common::sonnerie::retention`),
per-dataset:

- **vreji: indefinite by default**, configurable. The knob is
  `storage.log_keep` (`config/knobs.toml`), counted in **seconds**: `0` — the
  default — keeps everything. The old `LOG_RETENTION_DAYS` counted days and
  is deliberately **not** read as this knob, so a box that still sets it
  keeps everything (`slepau/vreji/src/serve.rs`).
- **samn: downsample after a year to 5-minute means.** One mean per limb per
  bucket, stamped at the bucket's start, in the wire's own encoding — sensors
  average, a light is on if it was on, a node's info keeps its last word — so
  the UI reads folded history exactly as it reads raw.

The sweep runs in `maintenance_service`, the 2-hourly beat that already
compacted the log: sweep first, compact second. Sonnerie is append-only with
delete *markers*, so a fold commits its means first, then the markers — a
crash in between leaves raws and means side by side, and the next sweep
folds from the raws again. A row the sweep can't read is carried verbatim.

## The CLI door

The CLI is the inspection door and the sanctioned config interface (law 4),
in the one binary — `talebox` grows subcommands, no new artifact. **redb
holds an exclusive lock**: stopped, the CLI opens the spine file directly
(**built**); running, the same verbs need localhost/unix socket with admin
auth (**owed** — today the box wins the lock and every verb answers one
line: stop it first, `slepau/talebox/src/spine.rs`).

| Verb | What it answers |
|---|---|
| `ls` | what records does this service hold |
| `cat <id>` | one record, greppable JSON |
| `oplog tail` | what just happened / audit trail |
| `export` | break-glass plaintext dump, on demand |
| `verify` | do counts/hashes agree with the pool |
| `compact` | reclaim redb's never-shrinking file |
| `config [key [value]]` / `--unset` | the knobs (law 4): list, read, turn, or back to the code default; the core's bookkeeping rows list but never turn |

**tavla's arm is the one that reads files.** Its transcripts are the markdown
under `conversations/**` — the fact log's materialized view — not rows, so
`talebox spine tavla ls|cat <id>|export [out]` opens no redb and needs no
stopped box: it answers a running one too
(`slepau/talebox/src/spine.rs::tavla_arm`). `ls` is the one surface a file the
reader refuses is named on — with the reason — and it exits non-zero when
there is one, because the drawer skips such a file with a `warn!` and only
when somebody opens it (`conversation::manager::survey`).

## Migration order

All five steps landed, in order: 1 auth (`common::spine`), 2 zarci,
3 chunk, 4 samn's schedule (`schedule.txt`; auth's `max_age`/claims then),
5 kurji, lanli, vreji (built, deliberately unregistered), lasna stateless
(`docs/family_services.md`).

## Gotchas (keep current)

- **redb is single-process.** No CLI against a running box's file, no shared
  redb log across processes — why sonnerie keeps the shared-append role.
- **One atomic write.** `common::init::write_atomic_with` — tmp → fsync →
  rename → fsync the dir; a failed write takes its tmp — is what the seal
  lane's checkpoint spool, tavla's transcripts, `reset_pass` and first
  boot write through. The `db.json` save loop it used to serve is deleted
  (2026-10-04). The pool's *chunks* are the exception: one seal stages its
  thousands of them and pays a single `syncfs` before the manifest that
  names them (docs/kurji.md P18); a lone blob keeps the two fsyncs above.
