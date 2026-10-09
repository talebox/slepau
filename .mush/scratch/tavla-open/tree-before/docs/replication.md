# Replication — everywhere the index, placement for the bytes

How truth moves between boxes now that no box has to own it: every member
box holds the whole log, every replica folds the same way, and one writer is
a policy, not a law — facts by union, seals with per-author marks, blobs by
placement, the fold.

> **Status: built 2026-09-11 and matrix-proven; re-swept 2026-09-26 at
> `c79826f0`.** This is the engine behind `docs/family.md`'s record: that
> document is the identity and discovery half, this one the data and merge
> half.

## The stance

**Truth is an event log. Union is how logs meet. Every box folds the same
way. One writer is a policy, not a law.**

The old shape made a dataset's writer part of its identity — a prefix, a
routed front door, a 307 on every read of a foreign ID — and paid for
conflict detection at every read. The two now separate: **facts replicate**
(small, immutable, op-id'd; union converges, and ordering can be
deterministic instead of serialized); **bytes are placed**; **a single
writer survives as an option**, keeping today's fence and checks.

## The three layers

| layer | what it is | where it lives | how it moves |
|---|---|---|---|
| **facts** | one immutable, box-signed write: `Entry { op, resource, value, base }` | each box's journal + spine op-log | union (offer → want → cargo → landings), over any authenticated edge |
| **seals** | a snapshot of the fold plus the author marks it covers | the pool | spread by placement, pulled by address |
| **blobs** | content-addressed bytes (photos, videos, large files) | the pool | rendezvous placement, claims, 307 to a holder |

**Small replicates everywhere; big is placed; bolted to hardware stays
here.** A number on the record's `facts` or `blobs` counts households: two
copies under one roof are one fire.

## The engine

### Facts and union

The verb is built and does not change: `client::union`'s four types
(`Offer`, `Want`, `Cargo`, `Landings`) and the two pure functions behind
them. A journal offers the `(user, op)` pairs it holds; the other side asks
for what it lacks; entries ride FIFO, runs intact; the answers clear only
what landed, and a refusal clears nothing. The socket arms live on chunk's
dispatch and the `/pool/union/{offer,cargo,gossip}` hop.

Adoption is **one transaction**: a cargo's facts append, fold and write the
schema's row diff in a single durable commit (`Spine::union_facts_with`), so
a crash between the log and the rows can never leave rows behind the log.
Witness:
`common/src/spine/facts.rs:the_rows_land_with_the_facts_in_one_transaction`.
On a one-writer dataset any other box carries a fact to the writer instead
of folding it — the door is a mailbox, not a co-author.

### Author marks, not high-waters

A head carries one `seq`, one chain, one signer; a seal carries
**per-author marks** — for each author, the newest fact of theirs the fold
includes. Three jobs at once: **anti-rollback** is per author; **acks reach
carriers** without the author's socket, because the seal *is* the ack;
**GC knows what to keep**, the union of the marks live beacons advertise.
`Head`/`HighWater` generalize to this, and `verify_owned` asks "is this an
enrolled box that holds this dataset", not "is this the owner".

### The fold must be a pure function

Every replica applies the same facts and lands on the same state: **the
merge function takes a set of facts and returns state, with no dependence
on arrival order, wall time, or local history.**

| dataset shape | merge |
|---|---|
| chunk (text with base versions) | an entry whose `base` matches the current value applies to the main line; concurrent entries are ordered by `(base, op)`; the winner applies, each loser becomes a **conflict copy** under an id derived from its op. Deletes are tombstones: a fact, not an absence |
| auth (registers and monotone facts) | per-field last-writer-wins by `(counter, author)`; revocations and other grow-only facts **max-merge**; tombstones win over anything older |
| settings/knobs (small registers) | last-writer-wins by `(counter, author)`, per scope |
| append-only series (vreji, zarci) | union by construction; retention trims behind the seal, never inside a live window |
| tavla (message transcripts) | messages are facts; a transcript is their union ordered by `(counter, author)`. A running turn is runtime state on whichever box runs it; its finished answer is one fact |
| kurji (records + blobs) | records are facts, bytes are blobs. Ingest stays idempotent by hash, so a re-delivery is a no-op |
| samn (hardware) | `write = "ridif"`, `facts = "writer"`, `blobs = "writer"` — the antenna's word is local by policy |

**The fold has a base.** A sealed replica holds a checkpoint whose `Data`
*is* the fold of everything a trim has dropped, so state is `fold(prefix)`
carried forward, never re-derived from whatever history GC kept.
`Fold::fold_over(base, tail) -> Option<Data>` is the second half of the
purity contract; `None` means a schema that is never trimmed — a disk cost,
never a wrong fold. The trim is `docs/persistence.md`'s law; the witness is
`fold_over_is_the_fold_of_prefix_and_tail`.

**The clock rule:** no wall clock ever decides a merge. Versions are
per-author counters; a tie breaks by the author's name, derived from its key
and therefore stable. Wall time is for humans and logs only.

### Conflict copies, not merges

Promise 6 stands: **no machine merges your words.** The engine converges on
the same *set* of outputs — main line plus named copies — never a merged
note; a copy lands beside the original and a human empties the inbox. The
copy's id derives from the losing op, so every replica computes the same
one: two concurrent edits produce exactly one conflict copy on both,
deterministically, in whichever order either box receives them.

### Idempotence

Every fact carries a signature from the box that committed it
(`talebox-fact-v1` — the node key the HTTP hop already authenticates with)
and an op id minted by its author. The receiving node verifies the proof and
checks the signing box is enrolled in the record; device attribution stays
at the door. Re-delivery is a no-op by op id, and a torn or duplicated cargo
is harmless — which is what makes the union loop safe on a timer and safe to
retry after any crash.

## Scope: facts and bytes

`facts` governs **facts**; `blobs` governs **bytes**, defaulting
independently: a fact is cheap and answerable anywhere, a byte is expensive
and must be somewhere. A number on either counts **households**, never boxes.

- **`facts = "everywhere"`** (default) — every member box holds the log, so
  any box answers any read; blind holders are excluded by tier.
- **`facts = 2`** — only the boxes that hold the log answer reads; a named
  cost, not one discovered at a door.
- **`facts = "writer"`** — box-local by policy, for hardware-bound data;
  built from the box, dies with it, exactly one writer.
- **`blobs = 2`** (default) — that many copies, each in a distinct
  household; a pinned copy is extra and never counts.

## Identity under replication

Auth is `facts = "everywhere"` and `write = "member"` — the hardest dataset
to get right without consensus:

- **One key per box, one domain per job.** A box's `key` signs sessions
  under `talebox-session-v1` beside its node and seal duties; a token
  carries `iss = <box>`, verified against the record in force. One epoch
  bump kills every token the dropped key minted.
- **The roster is a fold.** `user-created`, `role`, `caps`, `claims`,
  `password-version`, `device-added`, `deleted` — one fact each, with a
  counter; per-field last-writer-wins, deletion a tombstone.
- **Revocation is a watermark and it only grows.** `revoked_before` per
  user, max-merged across boxes — the shape `revoke::accepts` reads; every
  box refuses a token issued at or before the mark.
- **Invites are pending users, not bearer coupons.** An admin creates
  `sara` with a setup secret; redeeming it at any box sets a password and
  enrolls the device — idempotent by username, offline at any box.
- **Sessions work at any box.** Mint with the box's own key, verify
  anywhere the record is known, log in at the nearest door.

## The pool under replication

- **A seal is a snapshot plus marks**, not an authority claim: any box
  holding the data may seal, and a blind holder may store but not read.
  Placement, heal, scrub, claims and the budget do not change — they were
  always address math (`Doc::serving_holders`, `pool::rendezvous`).
- **Remote holders claim and pull over HTTP.** A placement is
  `POST /pool/claim`; the holder fetches the bytes itself
  (`GET /pool/blob/{address}`) and re-derives the address before writing
  them, so a blind holder verifies every byte it stores;
  `GET /pool/holds/{address}` is the census (`slepau/talebox/src/blob.rs`).
  A heal pass measures against the record's **default** policy — a blob does
  not carry its dataset — so a per-dataset override is topped up by its
  next seal, never by heal (`slepau/talebox/src/heal.rs`).
- **The stage is one box's local posture, never a second writer.** On a
  multi-writer dataset every replica may fold, so a write is ordinary or
  merely carried; a one-writer dataset keeps the fence *and* the third
  answer — a box out of reach of the pen may still stage the write, and
  checkout/demotion replay keep moving that pen (`common/src/stage.rs`,
  `talebox checkout`, `client::demote`, opt-in via `TALEBOX_STAGE`).
- **Durable acks.** "Saved" means fsync'd in this box's log and queued to
  union; "durable" means the marks say N replicas hold it — two states,
  exactly as the client core reports them; nothing is promised that isn't a
  mark on a seal.

## Migration, per dataset, reversible by a signature

> **Superseded (2026-09-11) by the clean-install rule.** No installed box
> was worth keeping: `.tmp/` was wiped and a `family.md`-era record was
> signed once (`docs/timeline.md` §0). The steps are the build order they
> became, with `stage`/`demote`/`fenced` kept for the one-writer path.

0. **These two documents.** The shape gets argued with on paper first.
1. **Record fields.** Add `facts` / `blobs` / `write` / `history` and the
   box fields — `household` (kept), `pin` closed over, `mobile`. A
   pre-`family.md` spelling is **refused by name**
   (`an_old_spelling_record_is_refused_not_rewritten`,
   `slepau/talebox/tests/it/doc.rs`), replaced by a fresh install.
2. **Author marks in the pool.** Seals learn per-author marks beside the
   single high-water; both are accepted; behavior is still single-writer.
3. **The replicated-journal API.** `common::spine` exposes its op-log as
   union-able facts and its fold as a callback. Gate: two in-process boxes
   converge on one dataset.
4. **chunk, several writers.** The deterministic fold, conflict copies by
   op id, tombstones for deletes, prefix-free ids. Gate: a property test —
   any interleaving or partition converges to one state plus one copy.
5. **auth, several writers.** One key per box with a session domain, the
   roster fold, the growing watermark, pending-user invites. Gate: log in
   and revoke at either box.
6. **Settings get scope.** `scope = "family" | "box"` on knobs, family
   values replicated as registers, box overrides allowed and shown as
   divergence. Gate: a model URL set at one box answers at the other.
7. **Delete the homing layer.** Prefixes, `home`, `foreign()`, page 307s,
   stage, demote, and the checkout ceremony for multi-writer datasets; the
   single-writer path and its tests stay.

Each step ships alone, and step 7 is the only one that is a deletion.

## Honesty

- **Windows, not silence.** A revocation reaches another box at union
  latency; a password changed twice in a partition resolves by `(counter,
  author)`; a username claimed twice becomes `sara` and `sara~kilim`,
  visibly — each a sentence on a screen, bounded by the union cadence and
  the token TTL. Cross-partition uniqueness and one-shot spends are promised
  nowhere; a family that needs them names one writer in `write`.
- **Replication is visibility.** `facts = "everywhere"` means every member
  box holds the facts; a dataset that should not be everywhere says
  `facts = 2` (losing instant local reads) or `blobs = 2` (index everywhere,
  bytes placed).
- **A malicious member box can author facts** for any `write = "member"`
  dataset, including the roster. Audit facts, the revocation watermark and
  eviction at the next epoch bound the blast radius; a smaller radius costs
  `write = "root"` and ceremony.
- **Storage and clocks.** Small truths replicate N ways, blobs do not — a
  box with a small disk sets `share = 0` and `pin` for what it wants. Wall
  clocks never decide a merge; the UI may show local times that disagree.

## Testing

- **A convergence property, fuzzed.** For arbitrary fact sets and arbitrary
  partition and delivery orders, fold(union) is equal on every replica —
  the one property that makes everything else a policy question.
- **The matrix harness.** `test matrix` runs topologies under weather with
  in-process nodes; the spike is two of them, one multi-writer dataset, a
  partition, a concurrent edit — identical state plus one conflict copy.
- **The two-node lane.** `test fed` is the record's acceptance surface:
  discovery, reach-card churn, rollback refusal.
- **Promises.** `docs/promises.toml`'s promise 1 is restated without "home";
  the pending legs for staging and demotion replay stay tied to the
  one-writer path those mechanisms still serve.
