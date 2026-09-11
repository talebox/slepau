# The family — implementation waves

How the record (`docs/family.md`, spec `docs/doc_format.toml`) and the
engine (`docs/replication.md`) get into the code: one serial bootstrap,
then waves of agents with disjoint write sets.

> **Status: Waves 0–3 landed (2026-09-11); the deletions are still to
> come.** Wave 0 put the record's vocabulary in code (`c7ff2fd4`), Wave 1
> moved each subsystem onto the new fields, Wave 2 proved the fold pure
> (`5af0f19e`), Wave 3 landed chunk's and auth's folds with their matrix
> cells (`459c9f2f`, `08228638`). Each wave's gates were run green at its
> seam, workspace `agent test` and `test matrix` included. What is **not**
> wired yet is the live union receiver on both services — the folds and
> their cells are real, but the running node-to-node hop still carries
> client entries — so the deletions below wait on that splice, not on
> this set.
>
> **Superseded on 2026-09-11:** the "Old records keep reading" rule under
> Rules of engagement — for pre-`family.md` spellings only. The cutover is
> a clean install, so that compatibility code is deleted, not kept; the
> `family.md` record itself becomes the compatibility floor from here on
> (`docs/timeline.md`, the clean-install rule).

## Rules of engagement

- **One wave at a time.** Wave 0 is serial and is the gate for everything
  that follows. Inside a parallel wave, one file has one owner, named
  below.
- **Agents do not run git.** They write, run their gates, and report the
  files they touched. The orchestrator commits each slice once the wave's
  checks are green — subagents block, so a wave is one batch.
- **A wave ends green**: `agent check` for the touched crates, their
  tests, `agent fmt`. Wave 2 ends on `test matrix`; the deletion wave ends
  on the expensive lanes.
- **The record is one artifact with one owner.** Only Wave 0 edits
  `common/src/federation.rs` as a type; later waves consume its methods.
  If a later slice believes the type itself is wrong, it reports that
  instead of editing it.
- **Deletions wait for their replacement.** Nothing deletes `common::stage`,
  `client::demote`, `common::fenced`, the front door's `foreign()`, page
  307s or dataset prefixes until Wave 3 is green and a record can name
  several writers.
- **Placement arithmetic never moves.** `talebox-place-v1` and the pinned
  test `pool/src/tests_place.rs::rendezvous_placement_is_pinned` are
  load-bearing: a vocabulary change must not re-place a single address. A
  wave that moves that fixture has broken a promise, not passed a test.
- **Old records keep reading.** The dev lane's `keys/` and `.tmp/` hold
  records in today's spelling. Wave 0 is additive in the reader: it parses
  both and writes only the new one. A box is never asked to re-sign just
  to boot.

## The wave map

| wave | shape | what it lands | gate |
|---|---|---|---|
| 0 | serial, 1 agent | the record's vocabulary in code; today's records still read | workspace green; old record round-trips |
| 1 | parallel, 5 agents | each subsystem reads the new fields | the crate's tests plus the named integration modules |
| 2 | serial, 1 agent | the fold contract: the log unions, marks go per author | `test matrix` converges two in-process boxes |
| 3 | parallel, 2 agents | chunk and auth fold with several writers | property test; a two-box lane per dataset |
| — | serial, later | deletions: stage, demote, prefix, 307, foreign; promises restated | `test fed`, `test e2e`, `test app` |

## Wave 0 — the vocabulary (serial)

One agent, no behavior change. After it, the code speaks the record's
words and today's records still parse.

**What changes**

1. `common/src/federation.rs`: the canonical record becomes
   `Doc { format, epoch, root, dataset_defaults, boxes, datasets }`, with
   `Box { key, household, share, at, root, blind, mobile, pin }` and a
   dataset policy of `facts` / `blobs` / `write` / `history`. Method names
   stay (`writable_by`, `holders_of`, `serving_holders`, `placement_nodes`,
   `node_by_key`, `node_name`, `check`) so consumers only change field
   access. A transition-shaped raw reader accepts today's spelling and
   normalizes it — `nodes` → `boxes`, `policy.default` →
   `dataset_defaults`, `policy.copies` → `blobs` (never `facts` — it was
   always the bytes' count), `policy.spread` dropped (a count means
   households), `keep` (retention) → `history`, `owner` → `write = [owner]`,
   `addrs` → `at`, `node_pk` → `key`, `caps` → `root` / `blind` / `mobile`,
   `weight` → `share`, `pin = [{dataset, closure}]` → names with closure
   implied. `to_toml` writes only the new spelling.
2. `pool/src/lib.rs`: `Policy { blobs, history }`, `Node { key, household,
   share }`; `Spread` is deleted; `rendezvous` keeps its arithmetic
   untouched.
3. `check` enforces the new rules (derived names, one live root, one
   dialable box, non-empty household, no blind root or writer, a `writer`
   policy naming exactly one writer). Fixtures that violate them are fixed
   here, not waived.

**Write set** — one agent owns all of it; the mechanical part is exactly
what this command lists:

```
git grep -l -E "NodeEntry|DatasetEntry|Doc::bootstrap|SignedDoc::sign|CAP_ROOT|CAP_MEMBER|CAP_BLIND|CAP_MOBILE|is_mobile|policy_for|\.copies|\.spread|\.keep\b|Spread::|\.weight|\.addrs" -- '*.rs'
```

plus `pool/src/tests_place.rs`, `slepau/talebox/tests/it/doc.rs`, and
`common/src/federation/tests.rs`. The files fall in these crates:

- `common/`: `federation.rs`, `federation/tests.rs`, `blob.rs` and tests,
  `fenced.rs` and tests, `wire.rs` and tests, `init/backup.rs`,
  `stage/tests.rs`
- `pool/`: `lib.rs`, `tests.rs`, `tests_place.rs`
- `slepau/auth/`: `fed.rs` and tests, `db/invite.rs`, `db/node.rs`,
  `db/tests.rs`, `ends/fed/tests.rs`
- `slepau/chunk/`: `serve.rs`, `socket.rs`, `ends.rs`
- `slepau/kurji/`: `db/task/mod.rs`
- `slepau/lasna/`: `tests/tls.rs`
- `slepau/talebox/`: `doc.rs`, `first_boot.rs`, `heal.rs`, `union.rs`,
  `blob.rs` and tests, `canon/tests.rs`, `web/` and tests, `fed/` and
  tests, `tests/it/doc.rs`
- `slepau/vreji/`: `safety.rs`

**Gates**

```
nu -c 'source scripts/source.nu; agent check'
nu -c 'source scripts/source.nu; agent test common'
nu -c 'source scripts/source.nu; agent test pool'
nu -c 'source scripts/source.nu; agent fmt'
```

…then the whole workspace test once: `agent test` (~1.5 min). New tests in
`common/src/federation/tests.rs`: a record in today's spelling parses and
comes out in the new one; a record in the new spelling round-trips; each
refusal in `check` has a fixture.

**Commit**: `record: the new vocabulary in code (no behavior change)`.

## Wave 1 — each subsystem reads the new fields (parallel, 5 agents)

One batch, five disjoint write sets, one commit per slice after the wave
returns. No slice deletes anything.

### 1a. pool — placement counts households

**Files**: `pool/src/lib.rs`, `pool/src/scrub.rs`, `pool/src/tests.rs`,
`pool/src/tests_place.rs`, `common/src/init/backup.rs`.
**Task**: `ensure_durable` / `holders_of` / `heal` count households (a box
with no household is its own), `share = 0` drains, a pinned copy never
counts, `history` (not a separate knob) bounds plaintext retention in
`init/backup.rs`. `rendezvous` arithmetic untouched.
**Gate**: `agent test pool`, `agent test common init::`, the pinned
placement test green.

### 1b. the door — holders, doors, and who gets a 307

**Files**: `slepau/talebox/src/web/` (all), `slepau/talebox/src/blob.rs`
and `blob/tests`.
**Task**: a box is a door iff the record can dial it (`at` non-empty and
not blind); durability holders may include blind boxes, serving holders
never do; the 307 set stays `serving_holders`. `foreign()` and page 307s
stay exactly as they are — they die in the deletion wave.
**Gate**: `agent test talebox web::`, `agent test talebox blob::`.

### 1c. cli and boot — the record a human sees

**Files**: `slepau/talebox/src/doc.rs`, `slepau/talebox/src/first_boot.rs`,
`config/names.toml`, `slepau/talebox/tests/it/doc.rs`,
`tests/it/first_boot.rs`, `tests/it/cli.rs`.
**Task**: `doc show` prints the family in one screen (boxes, policies,
epoch, what the last sign changed); first boot asks where the box lives
and writes `household` (its own name is the offered default); fix the
swapped `K_SECRET` / `K_PRIVATE` descriptions in `config/names.toml`.
**Gate**: `agent test talebox first_boot::`, `agent test talebox doc::`,
`agent test talebox cli::`.

### 1d. join — the ceremony writes the new record

**Files**: `slepau/talebox/src/fed/` (all), `slepau/auth/src/` (all),
`slepau/talebox/tests/it/join_ceremony.rs`, `tests/it/fed_boot.rs`,
`tests/it/recovery.rs`.
**Task**: the join posts its `household` and `at`; approval signs the new
record; the invite carries the root key, a one-time secret and optionally
one address; caps map to `root` / `blind` / `mobile`. The wire's five
messages and `SealedKey` do not change.
**Gate**: `agent test auth`, `agent test talebox join_ceremony::`,
`agent test talebox fed_boot::`.

### 1e. the safety screen — columns in the new words

**Files**: `slepau/vreji/src/safety.rs` and its tests.
**Task**: K-health reports households; replica currency names the author
it is behind on. No new mechanism.
**Gate**: `agent test vreji`.

## Wave 2 — the engine spike (serial)

The gate for everything after it. One dataset, two in-process boxes under
`test matrix`: the log unions and both folds agree.

**Files**: `common/src/spine/` (all), `pool/src/head.rs`,
`pool/src/seal/` (marks beside the high-water), `slepau/talebox/src/union.rs`
and tests, `client/src/union/`, and whatever the matrix harness needs.
**Task**: `common::spine` exposes its op-log as union-able facts and its
fold as a callback; seals carry per-author marks; a partition with a
concurrent edit converges to identical state plus one conflict copy,
deterministically, in either delivery order.
**Gate**: `test matrix` (~11 s) with the new cell, `agent test common`,
`agent test pool`.
**Stop condition**: if the fold cannot be made a pure function — no wall
clock, no arrival order, no local history — stop and report. Then `write`
stays one box on every dataset, and `family.md` loses its "several writers
merge" sentence. That is the honest stop, not a bug to work around.

## Wave 3 — several writers, per dataset (parallel, 2 agents)

Only after Wave 2 is green.

- **3a. chunk.** `slepau/chunk/src/db/`, `src/union*`, `src/socket.rs`,
  `src/serve.rs` and tests. Deterministic fold, conflict copies by op id,
  tombstones for deletes, prefix-free ids. Gate: a property test over
  arbitrary interleavings, plus a matrix cell.
- **3b. auth.** `slepau/auth/src/db/`, `src/fed.rs`, `src/validate.rs`
  and tests. One key per box for sessions, the roster fold, the growing
  revocation watermark, invites as pending users. Gate: two-box login and
  revoke tests, plus a matrix cell.

## After — the deletions (serial, not part of this set)

`common::stage`, `client::demote`, `common::fenced` (kept only for a
one-writer dataset), the front door's `foreign()` and page 307s, and
dataset prefixes go in one wave with `docs/promises.toml` rewritten in the
same commits (promises 2, 6, 11 and 17 lose their `demote` / `307` /
`foreign` covers; the guard in `slepau/talebox/tests/it/promises.rs` fails
if a covered test disappears, so the edit is deliberate). Gate: `test fed`,
`test e2e`, `test app` — the expensive lanes, once.

## The brief to hand an agent

```
One agent, one wave, one write set.

Context: docs/family.md, docs/doc_format.toml, docs/replication.md, and
docs/family_implementation.md's section for this slice.

Write set: <exact files>. Do not edit any file outside it. If a fix needs
one, stop and say so instead of reaching.

Task: <the slice's paragraph>.

Gates: <the commands>. Keep them green. Report the exact commands and what
they printed.

Do not run git. Do not rename anything the record does not name. Do not
delete a mechanism whose replacement has not landed.

Report: files written; gates run with results; what you left undone and
why; anything the design docs got wrong.
```

## What stays untouched through all of this

- The wire's five messages and `WIRE_MAX_BYTES`, the pool's
  `rendezvous` / claims / scrub arithmetic, the recovery kit, the join
  ceremony's shape, and the symmetric *family key* (`keys/family.k`) —
  the root key is public and named the family; the family key is the
  secret and keeps its name.
- `docs/talebox_federation.md`'s wire and pool workstreams: the record
  changes what the wire carries, not how it carries.
