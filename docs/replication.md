# Replication — everywhere the index, placement for the bytes

How truth moves between boxes now that no box has to own it: every member
box holds the whole log, every replica folds the same way, and one writer
is a policy rather than a law.

> **Status: built (C0–C3, 2026-09-11) and matrix-proven; the banner's
> "not built" stood until the 2026-09-21 sweep, and the page was re-swept
> 2026-09-26 at `c79826f0`.** It is the engine
> behind `docs/family.md`'s record; that document is the identity and
> discovery half, this one is the data and merge half. The engine landed
> with the record — author marks on every seal, the live two-lane receiver
> (a member-writable dataset folds at any member door, a one-writer dataset
> keeps its mailbox), the matrix cells that converge two in-process boxes
> (C0–C4, 2026-09-11/12; `docs/timeline.md` §2). Everything it
> builds on is already in the tree — `client::journal`, `client::union`,
> `slepau/talebox/src/union.rs`, `common::spine`,
> `common::init::backup`, `pool::rendezvous`, `common::gossip` — which is
> why the migration is per-dataset and reversible.

## The stance

**Truth is an event log. Union is how logs meet. Every box folds the same
way. One writer is a policy, not a law.**

The old shape made a dataset's writer part of its identity: the ID carried
a prefix, the front door routed by it, and every read of a foreign ID was a
307. That bought conflict detection as a single base-version comparison and
bought it *permanently* — the cost of writing one note was paid by every
read of every note forever. This design separates the two:

- **The facts replicate.** They are small, immutable, op-id'd and
  self-verifying. Union of two sets of facts is trivially convergent; the
  pen was never needed for safety, only for ordering, and ordering can be
  made deterministic instead of serialized.
- **The bytes are placed.** They are content-addressed, big, and don't need
  to be everywhere. Rendezvous placement, heal, scrub and claims already do
  this and do not change.
- **A single writer survives as an option.** A dataset that names one
  box in `write` keeps today's fence and checks — a hardware-bound
  antenna, or a family that wants serialization. It is the exception now,
  and it is still available.

## The three layers

| layer | what it is | where it lives | how it moves |
|---|---|---|---|
| **facts** | one immutable, box-signed write: `Entry { op, resource, value, base }` | each box's journal + spine op-log | union (offer → want → cargo → landings), over any authenticated edge |
| **seals** | a snapshot of the fold plus the author marks it covers | the pool | spread by placement, pulled by address |
| **blobs** | content-addressed bytes (photos, videos, large files) | the pool | rendezvous placement, claims, 307 to a holder |

Rule of thumb: **if it is small, replicate it everywhere; if it is big,
place it; if it is bolted to hardware, keep it here.** The record's
`facts` field is that sentence for the log, and `blobs` the same sentence
for bytes; a number on either counts households, because two copies under
one roof are one fire.

## The engine

### Facts and union

The verb is already built and does not change: `client::union`'s four types
(`Offer`, `Want`, `Cargo`, `Landings`) and the two pure functions behind
them. A journal offers the `(user, op)` pairs it holds; the other side asks
for what it lacks; the entries ride FIFO, runs intact; the answers clear
only what landed, and a refusal clears nothing. The socket arms live on
chunk's dispatch (`union/pickup|offer|cargo|registers|blobs`); the
node-to-node hop lives on `/pool/union/{offer,cargo,gossip}`. None of it is
a fifth wire message: the control plane stays 4 KB, and facts ride the hop
blobs already built.

Adoption is **one transaction**: a cargo's facts append, fold and write
the schema's row diff in a single durable commit (`Spine::union_facts_with`),
so a crash between the log and the rows can never leave rows behind the
log — the fold is the log's, not a second write. Witness:
`common/src/spine/facts.rs:the_rows_land_with_the_facts_in_one_transaction`
(a reopen finds the rows already folded) and `docs/family_services.md`'s
seam checklist, item 4.

A fact can be handed to any door — writes are local first — and on a
dataset that names one writer, any other box carries the fact to the
writer instead of folding it. The door is a mailbox, not a co-author.

### Author marks, not high-waters

Today a head carries one `seq`, one chain, one signer. Under replication a
seal carries **per-author marks**: for each author, the newest fact of
theirs the fold includes. That single change does three jobs at once:

- **Anti-rollback** becomes per author: a replica refuses a mark lower than
  one it has already seen, for that author only.
- **Acks reach carriers** without the author's socket, exactly as D3's
  applied-set already does — the seal is the ack.
- **GC knows what to keep**: the union of the marks advertised by live
  beacons is the oldest thing anyone still needs.

The pool's `Head`/`HighWater` generalize to this; `verify_owned` stops
asking "is this the owner" for a dataset with several writers and asks
only "is this an enrolled box that holds this dataset".

### The fold must be a pure function

Every replica applies the same facts and lands on the same state. That is
the property the whole design rests on, so it is stated as a rule: **the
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

**The fold has a base.** A replica that has sealed holds a checkpoint
whose `Data` *is* the fold of everything a trim has dropped, so state is
`fold(prefix)` carried forward, never re-derived from whatever history GC
happened to keep. `Fold::fold_over(base, tail) -> Option<Data>` is that
second half of the purity contract; `None` is a schema honestly saying it
cannot fold over a base, and such a schema is simply never trimmed (it
keeps its facts — a disk cost, never a wrong fold). Auth's rows carry the
ordering witness its seeded fold rests on, and
`fold_over_is_the_fold_of_prefix_and_tail` splits a fact universe both
ways and asserts the two folds agree.

**The clock rule:** no wall clock ever decides a merge. Versions are
per-author counters; a tie is broken by the author's name, which is derived
from its key and therefore stable. Wall time is for humans and logs only.

### Conflict copies, not merges

Promise 6 stands: **no machine merges your words.** The engine's job is to
converge on the same *set* of outputs — main line plus named copies — not
to invent a merged note. The existing rules carry over untouched: a copy
lands beside the original and a human empties the inbox. What changes is
that every replica can compute the same copy, because the copy's id derives
from the losing op rather than from a decision the owner made.

Two concurrent edits to one note from two boxes now produce exactly one
conflict copy on both, deterministically, whichever box receives them in
whichever order.

### Idempotence

Every fact carries a signature from the box that committed it
(`talebox-fact-v1` — the node key the HTTP hop already authenticates with)
and an op id minted by its author. The receiving node verifies the proof
and checks the signing box is enrolled in the record; device attribution
stays at the door, where the relay or session that handed the write in is
known. Re-delivery is a no-op by op id; re-applying a landed fact changes
nothing; a torn or duplicated cargo is harmless. This is what makes the
union loop safe on a timer and safe to retry after any crash.

## Scope: facts and bytes

`facts` governs **facts**; `blobs` governs **bytes**. They default
independently, because the trade is the same one everywhere: a fact is
cheap and must be answerable anywhere; a byte is expensive and must be
somewhere, not everywhere. A number on either counts **households**, never
boxes: two copies under one roof are one fire, and a box with no household
is a household of its own.

- **`facts = "everywhere"`** (default) — every member box holds the whole
  log, so any box answers any read instantly. Blind holders are excluded
  by tier: they hold ciphertext and no key.
- **`facts = 2`** — only the boxes that hold the log can answer reads for
  that dataset. Allowed, useful for genuinely huge logs, and its cost is
  named in the record rather than discovered at a door.
- **`facts = "writer"`** — box-local by policy. The legal value for
  hardware-bound data; built from the box and dies with it, and it asks
  for exactly one writer.
- **`blobs = 2`** (default) — the pool places that many copies, each in a
  distinct household. A pinned copy is extra and never counts, so a box
  that drives away cannot satisfy a placement.

The safety screen's K-health stays exactly what it is: a report about
blobs. What changes is that "replica currency" is asked per author, and its
sentence says how far behind this box is on whose log.

## Identity under replication

Auth is `facts = "everywhere"` and `write = "member"`, which makes it the
most delicate dataset in the design. The shape that works without
consensus:

- **One key per box, one domain per job.** A box's `key` signs sessions
  under `talebox-session-v1` in addition to its node and seal duties. A
  token carries `iss = <box>`; verification looks that box's key up in the
  record in force. There is no shared secret to deliver, and evicting a
  box — one epoch bump that drops its key — kills every token it ever
  minted. This is strictly better custody than a shared signing key.
- **The roster is a fold.** `user-created`, `role`, `caps`, `claims`,
  `password-version`, `device-added`, `deleted`: each a fact with a
  counter. Per-field last-writer-wins; deletion a tombstone.
- **Revocation is a watermark and it only grows.** `revoked_before` per
  user, max-merged across boxes — the shape `revoke::accepts` already
  reads. Any box can revoke; every box refuses a token issued at or before
  the mark.
- **Invites are pending users, not bearer coupons.** An admin creates
  `sara` with a setup secret; redeeming it at any box sets a password and
  enrolls the device. Idempotent by username, works offline at any box,
  and there is no single-use race to lose.
- **Sessions work at any box.** Mint with the box's own key, verify
  anywhere the record is known. Log in at whichever door is nearest.

The windows this buys and costs are named in Honesty, below.

## The pool under replication

- **A seal is a snapshot plus marks**, not an authority claim. Any box that
  holds the data may seal; a blind holder may store but not read.
- **Placement, heal, scrub, claims and the budget** do not change. They
  were always about bytes and address math (`Doc::serving_holders`,
  `pool::rendezvous`), and bytes are still bytes.
- **Remote holders claim and pull over HTTP.** A placement is
  `POST /pool/claim`; the holder fetches the bytes itself
  (`GET /pool/blob/{address}`) and re-derives the address before writing
  them, so a blind holder verifies every byte it stores;
  `GET /pool/holds/{address}` is the census, no bytes
  (`slepau/talebox/src/blob.rs`). A heal pass measures against the
  record's **default** policy — a blob does not carry the dataset it was
  sealed under — so a stricter per-dataset override is topped up by its
  next seal, never by heal (`slepau/talebox/src/heal.rs`).
- **The stage is one box's local posture, never a second writer.** Its job
  was "apply a write this box doesn't own, provisionally". On a dataset
  with several writers every replica may fold, so there is nothing special
  to do — the write is ordinary, or a box that isn't the writer simply
  carries it. A dataset that names one writer keeps the fence *and* the
  third answer: a box that cannot reach the pen may still stage the write
  (`common/src/stage.rs` — the Pi at the campsite, `slepau/chunk/src/serve.rs`),
  opt-in via `TALEBOX_STAGE`; the multi-writer half's reachability is
  gone (C4, 2026-09-12).
- **Checkout and demotion replay move a pen that still exists.** A
  multi-writer dataset has no pen to move, so the *multi-writer* reading of
  checkout and demotion retires; a one-writer dataset keeps the fence, the
  refusal and the ceremony (`talebox checkout`, `client::demote`'s plan and
  its replay — live in `slepau/talebox/src/fed/node.rs`;
  `slepau/talebox/src/union.rs`, `canon.rs`), which is what the record's
  own `write` asks for.
- **Pins are extra.** A box may keep a dataset whole — its facts, its
  seals and the bytes they reach — beyond placement. A pinned copy never
  counts toward `blobs`, so it can never weaken a durability promise.
- **Durable acks.** "Saved" means fsync'd in this box's log and queued to
  union; "durable" means the marks say N replicas hold it. Two states,
  exactly as the client core already reports them; nothing is promised
  that isn't a mark on a seal.

## The docs and a client hold

A client's configuration is `{root public key, cached record, device key,
session, journal}` — no URL, no host, no port, no home. Reads are answered
by whichever box it reaches, because every index is complete. Writes are
journalled locally first (unchanged) and drained to whichever box answers,
which authorizes by the record and appends them. A box it has never met before
is as good as the one it used yesterday.

The front door's `foreign()` rule and page-level 307s are deleted
(2026-09-12); `/x/{id}` is a local lookup across the replicated indexes.
Blob 307s stay, and are now the only "dial another box" the system has
— and even those are computable by any box, because placement is a
function of the record and the address, not of local state.

## What exists, what this changes

| piece | today | under replication |
|---|---|---|
| `client::journal`, `client::union` | built | becomes the main road |
| `slepau/talebox/src/union.rs`, `chunk::union` | built | unchanged |
| applied set on the head (D3) | built | generalized to author marks on every seal |
| `common::spine` checkpoint + deltas | built | the log becomes the truth; rows become a fold |
| `pool` placement/heal/scrub/claims | built | unchanged |
| `common::stage` | built | kept for a dataset that names one writer (`TALEBOX_STAGE`); its multi-writer reachability is gone |
| `common::fenced`, `Fenced` | built | kept for a dataset that names one writer |
| `client::demote`, `talebox checkout` | built | kept for a dataset that names one writer; retired for multi-writer |
| ID prefixes, `home`, `foreign()`, page 307s | built | **deleted** 2026-09-12 (`c9129b9b`, `18ad25b4`, `0fed6d34`) |
| `pool::Head` / `HighWater` | built | becomes seal + per-author marks |
| per-box auth rosters, local invites | built | one family roster, any box |

## Migration, per dataset, reversible by a signature

> **Superseded (2026-09-11) by the clean-install rule.** No installed box
> was worth keeping, so there was no per-dataset migration: `.tmp/` was
> wiped and a `family.md`-era record was signed once (`docs/timeline.md`
> §0). The steps below are kept as the build order they became: 1–6 landed
> in the record waves (2026-09-10 → 2026-09-11), and step 7's homing half
> landed 2026-09-12 (C4), with
> `stage`/`demote`/`fenced` kept for the one-writer path.

0. **These two documents.** The shape gets argued with on paper first.
1. **Record fields.** Add `facts` / `blobs` / `write` / `history` and the
   box fields — `household` (kept), `pin` closed over, `mobile` — to the
   record. A pre-`family.md` spelling is **refused by name, never parsed
   into the new one** (`an_old_spelling_record_is_refused_not_rewritten`,
   `slepau/talebox/tests/it/doc.rs`): the old record is not migrated, it is
   replaced by a fresh install.
2. **Author marks in the pool.** Seals learn per-author marks beside the
   single high-water; both are accepted; behavior is still single-writer.
   Gate: existing head tests plus a fixture with interleaved authors.
3. **The replicated-journal API.** `common::spine` exposes its op-log as
   union-able facts and its fold as a callback; zarci (already a fold) is
   the first customer that isn't chunk. Gate: two in-process boxes in the
   matrix harness converge on one dataset.
4. **chunk, several writers.** The deterministic fold, conflict copies by
   op id, tombstones for deletes, prefix-free ids. Gate: a property test
   that arbitrary interleavings and partitions converge to identical state
   plus one copy; the camping trip's pending legs become assertable.
5. **auth, several writers.** One key per box with a session domain, the
   roster fold, the growing watermark, pending-user invites. Gate: log in
   at either box, revoke at either box, two-box tests for both.
6. **Settings get scope.** `scope = "family" | "box"` on knobs, family
   values replicated as registers, box overrides allowed and shown as
   divergence. Gate: a model URL set at one box answers at the other.
7. **Delete the homing layer.** Prefixes, `home`, `foreign()`, page 307s,
   stage, demote, and the checkout ceremony for multi-writer datasets. The
   single-writer path stays and its tests stay with it.

Each step ships alone, and step 7 is the only one that is a deletion.

## Honesty

- **Windows, not silence.** A revocation reaches another box at union
  latency. A password changed twice in a partition resolves by `(counter,
  author)`; the loser's holder is asked to log in again. A username claimed
  twice becomes `sara` and `sara~kilim`, visibly. Every window is bounded
  by the union cadence and the token TTL, and every one is a sentence on a
  screen, never a silent merge.
- **No consensus is the point.** Cross-partition uniqueness and one-shot
  spends are not promised anywhere in this design. Where a family truly
  needs them, the dataset names one writer in `write` and the old fence is
  still there.
- **Replication is visibility.** `facts = "everywhere"` means every
  member box holds the facts. Blind boxes are excluded by tier; a dataset
  that should not be everywhere says `facts = 2` (and loses instant local
  reads) or `blobs = 2` (and keeps the index everywhere while the bytes
  stay placed).
- **A malicious member box can author facts** for any `write = "member"`
  dataset, including the roster. The blast radius is bounded by audit
  facts, the growing revocation watermark, and the record's ability to
  evict a box at the next epoch. A family that wants a smaller radius
  sets `write = "root"` and pays for it in ceremony.
- **Storage grows with the family, not with the house.** Small truths are
  replicated N ways; blobs are not. A box with a small disk sets
  `share = 0` and `pin` for what it actually wants.
- **Wall clocks are irrelevant to correctness but visible to people.**
  Ordering in the UI can show local times that disagree across boxes;
  the data will not.

## Testing

- **A convergence property, fuzzed.** For arbitrary sets of facts,
  arbitrary partition and delivery orders, fold(union) is equal on every
  replica. This is the one property that, if it holds, makes everything
  else a policy question.
- **The matrix harness.** `test matrix` already runs topologies under
  weather with in-process nodes; the first spike is two of them, one
  dataset with several writers, a partition, a concurrent edit, asserting
  identical state plus one conflict copy.
- **The two-node lane.** `test fed` becomes the acceptance surface for the
  record: discovery, reach-card churn, and rollback refusal.
- **Promises.** `docs/promises.toml`'s promise 1 is restated without
  "home" (F7, 2026-09-12), and the pending legs that asked for staging and
  demotion replay stay tied to the one-writer path those mechanisms still
  serve.
