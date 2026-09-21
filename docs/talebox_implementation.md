# Talebox implementation — one journal, one pen

> **Status: the mechanisms are live and cited by code** (swept 2026-09-21).
> The client's journal (`client::journal::Journal`), the pen (`pool::head::Pen`,
> with `Heads::accept` refusing a stage-signed head), the budgeted store
> (`Journal::with_quota`, `pool::Budget`, `client/src/pocket.rs`), the
> signed register (`Heads`/`HighWater`, with releases riding it) and one
> `apply` (`slepau/chunk/src/db/conflict.rs`'s three callers,
> `client::demote::plan`) all landed; `common/src/stage.rs`,
> `client/src/journal.rs`, `pool/src/head.rs` and
> `slepau/talebox/src/union.rs` cite this document by name. Its end-state
> model — **one pen per name** — is superseded by `docs/replication.md`:
> several writers fold the same facts to the same state, so one writer is
> a policy (`write`), not a law.

`talebox_plan.md` says what the system promises. This document says what
the code converges *to*: four abstractions and one transport rule that replace the
plan's role taxonomy (client outbox, shared stage, demoted ex-owner,
owner intake) with two types the tree already has —
`client::journal::Journal` and `pool::head::Pen` — plus the smallest set
of deltas (D1–D7) that makes them general. The end state is one mesh with
one pen per dataset. Every promise survives; what gets spent — and it is
not nothing — is itemized out loud in "What this spends".

The test for everything below: it must *delete* mechanisms without
weakening a promise. An abstraction that adds a layer to unify two things
that were each one line does not get in.

## The map — two layers, three tiers

```mermaid
flowchart TD
    subgraph phones["Phone tier — token + identity key, never the family key"]
        PJ["Journal<br/>(own signed entries, D1)"]
        PC["Plaintext cache<br/>(own readable views)"]
        PK["Carried class<br/>(sealed containers + others' entries<br/>verify-without-read)"]
        PB["Budgeted store — one eviction ladder<br/>own unacked > carried > tail > pins > cache"]
        PJ --> PB
        PC --> PB
        PK --> PB
    end

    subgraph nodes["Node tier — full stack, one role-less binary"]
        SJ["Stage journals<br/>(one per user)"]
        POOL["Pool replica<br/>(sealed, compressed,<br/>content-addressed containers)"]
        REG["Registers<br/>(doc epoch, heads, releases,<br/>applied-set, revocation watermark)"]
        KEEP["Keeper loop<br/>(scrub, heal, GC, retention,<br/>repack — one Budget)"]
        POOL --- KEEP
        REG --- KEEP
    end

    subgraph owner["Owner of a dataset — a node holding its pen"]
        PEN["The pen (one per dataset)"]
        APPLY["apply — base compare,<br/>same arithmetic everywhere"]
        SEAL["compress then seal to pool<br/>sign head, bump high-water"]
        PEN --> APPLY --> SEAL
    end

    DOC["Placement doc — root-signed register<br/>who owns what, who may sign, epochs fence"]

    phones -- "entry union (D2)<br/>any authenticated edge" --> nodes
    nodes -- "entry union / wire" --> owner
    phones -- "pocket carry:<br/>entries, heads, envelopes (D5-D7)" --> owner
    owner -- "signed heads + applied-set<br/>ride back any path" --> nodes
    nodes -- "views under read rights<br/>grey checks fill" --> phones
    DOC -. "names every edge's endpoint<br/>authority never travels" .-> owner
    DOC -.-> nodes
```

Phones and nodes both run journals — one abstraction, two tiers of the
same shape. Only a doc-listed node holds a pen; the doc is the register
that says who signs the other registers. Facts flow up any edge;
authority never moves. The rest of this document fills in the four
abstractions and the one transport rule this map elides.

## How these were found (so the next one is found sooner)

The plan's second revision collapsed three replication mechanisms into two
planes, then stopped one level above the journals. The detector that finds
the remaining collapses, run over the plan and the tree:

1. **Role-named concepts.** "Stage", "demoted ex-owner", "client outbox"
   are situations, not data. Name the data and the roles merge.
2. **An assumption forbidding the general case.** "Clients are token-only"
   means entries can't be authenticated apart from the socket that carried
   them, means journals must be pipes to the owner, means every situation
   needs its own pipe. One custody line quietly forced a taxonomy.
3. **The same mechanism described twice.** "Heads get the epoch treatment"
   is one primitive wearing two names. So is a seal budget and a heal
   budget (the code caught that one: `pool::Budget` serves both).

## Ground truth — what the tree already says

The implementation is further along this road than the plan reads. The
roles have already half-collapsed, in these words:

| Plan role | What it is in the tree today |
|---|---|
| client outbox | `client::journal::Journal` — "every write lands here first, always. Online is just a journal that drains instantly" (`journal.rs` line 1) |
| shared stage | `common::stage::StageJournal` — "which **is** `client::journal::Journal` … one format, one set of bugs" (its own module docs) |
| demoted ex-owner | `client::demote::{plan, execute}` over the same `Journal` |
| owner intake | `chunk::write_journaled` (op-id dedupe, base-version rules 4/5) |
| the pen | `pool::head::Pen` — `Heads::accept` structurally refuses a stage-signed head |
| anti-rollback | `pool::head::HighWater` per dataset + `Fed`'s epoch file |
| pacing/retention | `pool::Budget` (seal, heal, onboarding), `Retention::select`, the heal hysteresis ledger, `AWAITING_MAX`, the cache's "losing it costs a round trip, not data" |

And the tree names its own gaps, honestly, in three places:

- ~~`common/src/stage.rs`: "*delivering* the re-queued writes to the owner
  is a connection a stage does not yet have, so today the drain is a
  truthful forecast and an unmoved queue."~~ **Closed by step 2** — that
  connection is `client::union` + `talebox::union`, built as the general
  verb rather than a stage-shaped pipe. See "Where step 2 landed".
- ~~`client/src/demote.rs`: canon is `talebox::fed::Unread`, "a `Canon` that
  answers 'I don't know' to every question", so every plan is a conflict
  copy~~ — **Closed by step 4**: canon is `talebox::canon`, built from the
  newest head the doc's owner signed and reassembled through the pool's own
  recovery path. `Unread` is gone; "I don't know" is what the same type
  degrades *to*. See "Where step 4 landed". The other half of that bullet is
  not closed and is not this abstraction's: "a node's own accepted writes are
  not journaled anywhere a demotion can read them."
- ~~`client/src/journal.rs`: acks travel only down the connection that
  queued the write (`Outcome` + seq as a socket reply), so nothing but the
  author's own live socket can ever clear an entry.~~ **Closed by step 3**
  for every journal that sees a head, which is every journal on a node: the
  owner's signed head says what its pen applied and how far it has sealed.
  A phone still learns from its own socket until registers ride pockets
  (D5, step 6). See "Where step 3 landed".

Read together, the three gaps are one gap: **there is no way to move
entries between journals except the socket a client happens to hold.**
That is where the first abstraction lands — not as new work on top of
finishing the plan, but as the same work done once instead of three times.

All three are closed, and **not one of them needed a mechanism of its own**
once the verb, the register and the recovery path existed: step 2 is
`client::union`, step 3 is one field on a head, step 4 is
`Pool::restore_head` with a different key argument. That is the argument,
tested.

## Abstraction 1 — Journal + Pen

**Everything that stores writes is a Journal. Per dataset, exactly one
journal also holds the Pen and turns entries into canon.** Stage, outbox,
ex-owner, owner intake stop being roles; they are one struct in four
situations, two of which (`StageJournal`, demote) already say so.

What makes it safe is what a journal entry already is:
`Entry { op, resource, value, base, queued_at }` — an immutable,
op-id'd fact. The plan's load-bearing asymmetry says transparent placement
is safe only for immutable data; entries qualify. So journals may exchange
entries by **set union with any authenticated peer** — store-and-forward,
any edge, any direction, no clocks, no vector anything — because union of
immutable facts is trivially convergent, and *applying* them stays behind
the one Pen, where conflict detection remains a single base-version
comparison (rules 4/5, unchanged).

The scenario this buys, concretely: John and Anna both write at the
campsite Pi. John walks out and reaches home. Today his journal drains his
writes; Anna's sit at the Pi until *it* comes home. With union, John's
journal picked up Anna's entries at the campsite (they were already
visible to him — see the custody rule below), his drain delivers both,
chunk's existing op-id dedupe makes the Pi's later replay a no-op, and
Anna's grey check fills while she's still off-grid. Before durable-ack,
the whole campsite is silently the backup, not just each author's phone —
promise 2 gets *stronger*.

The deltas, smallest first:

- **D1 — entries get author signatures.** Today authorship is implicit in
  the authenticated socket; the moment John relays Anna's entry, the owner
  cannot take his word for it. So the client core mints a device Ed25519
  key at login (`client::secret` already owns the "where secrets live"
  question), auth records the pubkey against the user, and entries are
  signed with the same length-prefixed, domain-separated payload shape
  every other signature in the tree uses (`talebox-entry-v1`). This is an
  *identity* key, never a read key — custody tiers do not move (see "What
  this spends").
- **D2 — one entry-union verb, on any authenticated connection.** "Here
  are the (dataset, op) pairs I hold; send me what I lack." At family
  scale this is an id-list exchange, not Willow's range fingerprints. It
  runs over the client socket (phone ↔ Pi, phone ↔ owner) and, when both
  ends are nodes, over the wire's connection with the wire's handshake.
  **This verb *is* the stage's missing delivery connection** — the gap
  `stage.rs` names — and building it as the general verb instead of a
  stage-shaped pipe is the whole point of this document.
- **D3 — the applied-set rides the head.** chunk's dedupe ring already
  lives inside the DB struct and ships with every snapshot; expose it (as
  a high-water per author-device plus a recent-ops window) so any journal
  that sees a new head learns which of its entries landed and clears them.
  This is what lets a *carrier* clear entries it relayed, and lets an
  author's entry clear via a path other than her own socket. The
  `Durable`/`Sealed` records and `AWAITING_MAX` tail in `journal.rs` don't
  move; the head becomes one more way to hear the same news.
- **D4 — runs relay whole.** Campsite ordering already exists as value-
  hash chains: Anna's write at the Pi is based on the hash of John's
  result, because the Pi applies staged writes to its local view before
  journaling. Union must not tear a run: a journal offers a resource's
  entries as the run it holds, oldest base to newest value, and
  `demote::plan`'s coalescing collapses it to one write on the wire as it
  always has. A partial carry (John left before Anna's last edit) is
  still safe — at worst the owner answers `conflict` where the plan said
  `applied`, which is the "planner predicts, owner decides" contract
  verbatim, and the Pi's later drain is a `duplicate`. Never loss.

What does **not** change: the Pen (`pool::head` refuses exactly as it
does), fencing (`common::fenced`, `Verdict` is untouched — union moves
*entries*, never authority), the wire's four messages (D2 is a verb on the
existing connection, not a fifth protocol), and `common/src/socket.rs`.

## Abstraction 2 — the budgeted store

A device holds four hoards today: the journal (fsync'd, precious), the
awaiting-durable tail (bounded at 256 by `AWAITING_MAX`), the cache
("losing it costs a round trip"), and — on the Pi — pinned replicas. With
union, a fifth appears: carried entries. These are one store with one
eviction loop over a **class ladder**, where the class is a *type*, not a
weight — "never evict" enforced by construction, because the day an
eviction heuristic can outbid an unacked write is the day promise 2 dies:

| Class | What | Rule |
|---|---|---|
| own unacked entries | your queue | **never evicted**; quota pressure here refuses new writes, visibly — backpressure the grey check can explain |
| carried entries | others' writes in your pocket | best-effort: evict before anything of your own, and never count toward anyone's durability ("pins hold, never count", the client edition) |
| awaiting-durable tail | acked, not yet sealed/K-durable | bounded, as today |
| pinned closures | the packing list and its photos | policy-driven |
| read cache | everything else | freely, LRU |
| derivable | thumbnails | first |

Anna's phone gets 1 GB: one constructor argument on the store, one loop,
no per-hoard negotiation. And the symmetry worth saying out loud: the
doc's `weight` field is the *same knob at node tier* — a node's keeper
loop (scrub, heal, GC, retention) and a phone's eviction ladder are one
loop shape over one budget vocabulary, which the tree has already
standardized as `pool::Budget`.

This is also where the plan's refused policy DSL gets its honest second
half. The refusal stands **at the doc surface** — `copies:2`,
`spread = "households"`, `keep = "90d,12m"` stay words a human reads on
one page. But underneath, the evaluator pieces already exist scattered:
`Budget` paces three different drains, `Retention::select` is pure, the
heal ledger is hysteresis, `HealOpts.missing_for_secs` is a demand with a
grace window. The move is to let **one keeper loop** evaluate all demands
— placement (rendezvous + pins), retention, quota, hysteresis — instead of
five loops each owning one. Refuse the language, unify the evaluator.

## Abstraction 3 — the signed register

Four things in the tree are `(name, monotonic counter, value, signature)`
with the rules *higher wins, lower refused, persist the high-water*: the
doc (epoch, root-signed), dataset heads (seq, node-signed), release
channels, and — after D3 — the applied-set.

This one is two-thirds built, and the built part already proves it pays:
`Heads::accept` + `HighWater` is the register, and `pool/src/release.rs`
says the rest — "a channel is a dataset, so heads, high-water, retention,
GC and export all already work on it." Releases got anti-rollback, GC and
export *for free* by riding the register instead of minting a mechanism.

Remaining deltas, deliberately modest:

- The applied-set (D3) publishes as a register value inside the head it
  already rides — nothing new to verify or persist.
- `Fed::accept`'s epoch file folds into the same accept shape (verify →
  compare high-water → persist head then high-water, in that crash-safe
  order) when someone is next in that file. Opportunistic, not urgent.
- The doc keeps its one specialness and is not forced further: it is the
  register that says who may sign the other registers. Two-tier
  verification, root bootstraps, exactly as `SignedDoc`/`Fed` do today.

The payoff is not code deleted this month; it is that anti-rollback — the
subtlest correctness property in the system — has **one test surface**,
and every future signed pointer (progra's refs are literally this) is a
register name, not a design meeting.

## Abstraction 4 — one `apply`

`demote.rs` already states the invariant: "planner predicts, owner
decides … they agree because they are the same arithmetic on the same two
strings." Make that literally true: extract the base-version comparison
that lives in chunk's `write_journaled` (rules 4/5) into the shared crate,
and have `demote::plan`, the client's optimistic overlay
(`client::cache`), and the owner call **the same function**. The owner
persists the result and signs a head; everyone else renders it and throws
it away. The owner is just the journal whose overlay drains instantly —
`journal.rs` line 1, promoted from comment to architecture.

The gain is not lines; it is that the preview and the verdict *cannot*
diverge — the classic local-first bug (phone shows a result the server
later contradicts) becomes unrepresentable. Conflict copies stop being a
mechanism and become `apply`'s second return value.

This is also what retires `Unread`: a `CanonView` built from the newest
verified head (fetch head → manifest → the values the plan needs — the
recovery path, reused) drops in as the `Canon` impl, and `demote.rs`'s
"the day a node can read the new owner's versions over HTTP" arrives with
no call-site moving. Plans stop forecasting a conflict copy for every
resource and start forecasting the truth.

## The transport rule — everything self-verifying rides every edge

Abstraction 1 freed one data class to travel; running the same detector
over *every* class finds the general law. Classify by "is it safe to hop
through an untrusted pocket?":

| Class | Safety property | Hops today | Should it |
|---|---|---|---|
| journal entries | immutable, signed (D1), idempotent | after D2: yes | ✓ |
| heads, docs, release channels | signed + monotonic + high-water | wire edges only | yes — D5 |
| append-only series (vreji, `fed/*`) | union-merge by construction | wire only | yes — D5 |
| blob payloads | content-addressed, or plaintext under read rights | node HTTP only | budget-gated — D6 |
| bearer secrets (tokens, invites) | none — until sealed to a device key | can't exist off a live TLS hop | yes — D7 |
| the pen, `K_SECRET` | — | never | **never** |

**Anything self-verifying may travel any edge; only authority stays
home — and D1 leaves no secret without an address.** Every edge still
terminates at a doc-listed node (see "What this spends"): a pocket syncs
when it touches a node, never by discovering another pocket.

- **D5 — registers and series gossip on any authenticated connection.**
  The return trip of the campsite story: writes already ride pockets
  outbound, but freshness never rides back. A returning phone carries
  the new heads (the stale album un-stales), the applied-set (grey
  checks fill, stage journals clear), and home's `fed/*` records (the
  Pi's safety screen says "home was green as of 6pm" instead of
  shrugging). Every property that makes this safe is already built —
  `pool::head::HighWater` exists precisely so a stale or malicious
  carrier can *delay* a dataset, never rewind it. It also fixes a wire
  asymmetry nobody ordered: doc fencing and release waves stop assuming
  a direct signer→target edge — a doc fences and a wave completes across
  any *path* of connections. Epidemic propagation of registers is not a
  protocol; it is permission to use `accept` off the wire.
- **D6 — payloads ride under the carried class.** Entries gossip
  eagerly; their payloads follow only as far as budget × demand allows.
  **Carry is want-driven, never a firehose**: the carrier computes a
  want list from what it knows of the destination — and it knows plenty,
  because it was just there (last heads seen, pin list, the free-space a
  `Beacon` already carries). Truth always rides (heads are KBs and are
  never budgeted out); bytes ride by priority: pinned closures, then
  recently-viewed, then derivable small variants before originals. The
  40 GB album uploaded after the family left camp travels as: one head
  (the campsite now *knows* it is 40 GB behind — the staleness badge
  gets numbers), 200 MB of thumbnails so the family can browse, and
  originals on demand up to budget. The failure mode is never "campsite
  believes stale data is current"; it is "campsite knows exactly what it
  is missing" — the grey-check promise, read direction.
- **D7 — addressed envelopes.** A value sealed to a device's public key
  (D1's registry), riding entry-union like any fact, cleared on
  receipt-ack. Carriers hold ciphertext they cannot spend — bearer
  secrets were the one class with no hop-safety property, and device
  keys *give* them one. First customer: **asynchronous token refresh**.
  A mint-request is a journal entry draining to auth's owner (a write to
  the one global dataset — existing machinery); the fresh token rides
  back as an envelope in whatever pocket comes home. Second customer:
  pre-minted invites in the glovebox. Mint-requests carry freshness
  windows (see "What this spends").

### The cabin — the walkthrough that needs all three

Walkthrough 5, sharpened from a weekend to five weeks. John drives to
town every Saturday for groceries and an hour of signal.

```mermaid
sequenceDiagram
    participant A as Anna's phone (cabin)
    participant P as Pi (auth replica, K_PUBLIC)
    participant J as John's phone (courier)
    participant H as Home (auth's pen)

    Note over A,P: Week at the cabin — partition holds
    A->>P: entries + mint-request<br/>(signed by device key, freshness window)
    P->>P: apply to local view, badge provisional
    P->>J: union — entries, mint-requests,<br/>Pi's own mint-request

    Note over J,H: Saturday, in town
    J->>H: drain — everyone's entries + requests
    H->>H: verify device sigs, check watermark,<br/>apply, seal, sign heads
    H->>J: heads + applied-set + revocation watermark (D5)<br/>tokens sealed to recipients' keys (D7)<br/>album bytes up to budget (D6)

    Note over J: carries ciphertext it cannot spend

    Note over J,P: Saturday evening, back at the cabin
    J->>P: union — heads, applied-set,<br/>watermark, envelopes, bytes
    P->>P: unseal own envelope — fresh session<br/>journals clear, badges resolve
    P->>A: her envelope + applied-set
    A->>A: unseal token, grey checks fill

    Note over A,H: Sessions renewed. Nobody did anything.
```

Without D5–D7, week 2 is a cliff, not a degradation: **tokens expire and
the Pi refuses everyone — reads included.** The packing list, which
survived the partition as a staged, badged, honest document, dies
because a TTL elapsed. And the plan's escape hatch doesn't reach:
`checkout tuvok/chunk` moves chunk's pen, but minting is *auth's* pen,
and auth never travels. Meanwhile every byte needed exists — the Pi
holds auth's replica, `K_PUBLIC` verifies locally, and John touches
auth's owner every Saturday. Today that hour refreshes exactly one
thing: his own token. The pocket exists; the architecture won't load it.

With them, one town trip is a full bidirectional sync for the whole
cabin: the family's entries ride out (D2), mint-requests ride out and
sealed tokens ride back (D7), heads and the applied-set ride back (D5 —
grey checks fill, the album un-stales, the Pi's journals clear), the
safety screen on both ends tells the truth with a timestamp, and as
many album bytes follow as John's budget allows (D6). Sessions renew
because John bought groceries.

### The proving consumer — dacru

The FS mount is the client core promoted to the OS, and it adds almost
nothing of its own — which is the evidence the abstractions are right.
FUSE glue, xattr badges for the pending state, and two rules:

- **Quota pressure is `ENOSPC`.** The class ladder's "never evict
  unacked writes; refuse new ones visibly" maps onto an error every
  program already handles. No silent queue into the void.
- **Placeholder reads never fault-in implicitly.** A thumbnailer,
  indexer or `grep -r` walking the mount gets metadata and derivable
  small variants, never a 40 GB fault-in — full payloads move only on an
  explicit open or a pin. This is D6's want-driven rule applied to a
  syscall: *the want list comes from a human gesture, not a crawler.*

Everything else — placeholders, fault-in on open, offline edits,
conflict copies as files beside their originals — it inherits.

## What this spends — said out loud

The plan's rule for revisions: weaken nothing silently. Ledger:

- **"Clients are token-only" gains a word: token-and-identity.** A device
  holds a signing key that proves *who wrote this entry* — it reads
  nothing, unseals nothing, and custody tiers (blind / member / root) do
  not move. A stolen phone can spend its token's read rights and sign as
  itself until revoked in auth — the same bounded, visible revocation
  story tokens already have (promise 17's wording covers it). What the
  family buys: relay, and a signed provenance trail on every write.
- **Carried plaintext follows read rights — and enforcing that moves
  authorization to the edge.** This is the biggest line on the bill.
  Today read rights are checked in exactly one place: a service checking
  a token on its own socket. A journal that *serves* union is making an
  authorization decision — the Pi filtering what a phone may receive, a
  phone deciding what to hand back at home. One sentence here, a
  distributed enforcement problem in the code, and a bug in it is a
  privacy leak inside the family, not a sync glitch. It gets tests
  before the mesh gets a second edge, and every union answer is computed
  by the same one function a service's socket already asks. What stays
  true: Anna's private note never rides John's pocket; it waits for the
  Pi.
- **Mesh edges terminate at doc-listed nodes.** Assumption 3 refuses
  discovery protocols, and this document does not spend that: a pocket
  syncs when it touches a *node* (the Pi, home, any member box), whose
  addr it has from the doc. Pure client↔client edges — two phones at a
  café with no node between them — would need local discovery (mDNS or
  worse) and therefore wait, indefinitely, as a named deferral. The
  campsite and the Saturday-in-town stories all survive: a node anchors
  every edge in them.
- **Retraction weakens, bounded.** Today an unsent write lives on your
  device and dies there if you delete it. In the mesh, a shared-readable
  entry may already sit in three carried classes; deletion propagates as
  a superseding fact, so "unsend" becomes eventual rather than local.
  Same trust floor — they could already read it — but the copies exist,
  until the applied-set clears them.
- **The owner grows a small held-runs buffer** for out-of-order arrivals
  (bounded, ages out to the normal conflict path). New state that can
  fill or misbehave; the price of carriers.
- **The applied-set touches the head format** — the most
  correctness-critical bytes in the system (anti-rollback). D3 is small
  but lands in the file where smallness matters most.
- **Async mints need freshness windows (D7).** A password change
  journaled at the cabin and arriving nine days later must expire, not
  apply. Mint-requests carry a validity window the owner enforces;
  token-refresh requests are the lenient case, credential changes the
  strict one.
- **The revocation watermark is D5's first passenger.** `auth`'s
  per-user watermark (`revoke::accepts`, an `iat` vs `revoked_at`
  compare) is already a monotonic per-user max — register-shaped — but
  today it travels only as a file the slepau on one box share; across
  the wire only `close_for_users` rides. So a revoked token reconnects
  at any other box until TTL. The day D5 lands, the watermark gossips
  like any series and a pocket carries the boot to the campsite; when
  D1 lands, the table gains a device axis.
- **One doctrinal line is spent.** The plan says "not a mesh … all
  journals drain to one serializer — no peer-to-peer reconciliation,
  ever." The *authority* half survives fully; the *transport* half is
  now false, and the code grows peer-to-peer paths it was proudly
  refusing. Union of immutable facts still needs no vector clocks and no
  reconciliation of canon — but "no p2p anything" was a real simplicity
  claim, and this trades it, out loud.
- **Carrying costs other people's devices.** Storage and battery in the
  carried class are spent on someone else's data — budget-bounded,
  evicted first, and visible in the store's accounting, but families
  notice battery.
- **Promises: all 17 kept.** Promise 2 strengthens (more silent backups
  before durable-ack). Assumptions 2 and 10 get one clause each ("clients
  journal, carry, and sign — never own, never merge"). Assumption 3 is
  *not* touched — see the edge rule above.

Device signatures, for the record, are the cheapest item here — the
expensive ones are edge authorization and the test surface it drags in.

## Sequencing — each step pays alone

Ordered so every step closes a named gap or red test on its own, and none
blocks the itch:

1. **Device keys + signed entries (D1).** auth grows the registry; the
   client core signs what it already journals. Pays alone: provenance in
   vreji, and the precondition for everything below.
2. **Entry union (D2), stage → owner first.** This is the stage's missing
   delivery connection — the drain stops being "a truthful forecast and an
   unmoved queue." Pays alone: walkthrough 5 actually completes.
3. **Applied-set on the head (D3).** Acks reach carriers and stages
   without the author's socket. Pays alone: a stage's journal clears even
   if the authors never reconnect through it.
4. **`CanonView` from heads; retire `Unread`.** Pays alone: demotion and
   drain plans stop over-forecasting conflict copies.
5. **Peer union (phone ↔ Pi ↔ phone).** The campsite mesh. Only now does
   John's pocket carry Anna's writes — everything before this was owed to
   the existing plan anyway.
6. **Register and series gossip (D5).** Heads, docs, release channels,
   `fed/*` records accepted off any authenticated edge. Pays alone:
   freshness rides pockets home*ward and camp*ward, and fencing stops
   assuming a direct edge.
7. **The budgeted store**: classes as types on the client core first
   (quota for Anna's phone), then merge the node's keeper loops. Pays
   alone at each tier.
8. **Payload carry (D6).** Needs the carried class; want-driven from the
   start. Pays alone: photos ride pockets, dacru's mount gets its two
   rules.
9. **Envelopes + async mints (D7).** Pays alone: the cabin's token cliff
   closes; invites work from the glovebox.
10. **Register folds** (epoch file, applied-set): opportunistic, when the
    files are next open.

### Where step 1 landed (2026-08-08)

D1 is in, end to end, and nothing above it moved:

- **The device's name.** `client::secret::DeviceKey` — an Ed25519 pair,
  raw 32 bytes at `0600`, the same on-disk convention every other key in
  this repo uses. It signs and opens nothing; custody tiers did not move.
  `device_id` is its short proquint label (`babab-dabab`), for logs and
  screens, never for verification.
- **The entry proves itself.** `journal::Entry` grew `device`/`sig` over a
  `talebox-entry-v1` payload built like every other signature here
  (domain string, each field length-prefixed, the device *inside* the
  payload so a signature can't be lifted onto another name). One verb
  answers the only question a reader has: `Entry::signed_by()` — `None`
  for unsigned *and* for a signature that doesn't verify, never a third
  answer. `Journal::signed_by(device)` signs what a device queues;
  `Journal::push_op` takes a whole entry and **refuses to store a proof
  that doesn't cover what it stores**, which is what makes a fold, a
  re-minted resource and a forgery one rule instead of three.
- **The registry.** `auth::device` is `auth::revoke` again: a
  `keys/devices.json` auth writes and every slepau reads, cached against
  its mtime. `POST /auth/user/device` enrols whoever holds the token, at
  every login. **Revoking a member clears their devices**, because a key
  has no TTL of its own — that is the whole answer to "a stolen phone can
  sign until revoked in auth".
- **The owner checks.** chunk attributes every journaled write before
  rule 1 (`auth::device::attribute`) and logs `chunk_signed` beside the
  landing record, with the device in the id column. The rule, said once:
  an **unknown** device is not a refusal — a member writing at a box that
  has never met their phone is a Saturday at the campsite, and the token
  still says who they are — while a proof that is *wrong*, or a key this
  box knows is somebody else's, is refused before anything is touched.
- **The stage holds the camper's proof verbatim**, clock included (the
  signature covers `queued_at`), and signs nothing as itself. That is
  D2's cargo, sitting on disk, waiting for the verb.

What this deliberately did **not** buy yet: nothing verifies *instead* of
the socket. Until D2 there is no relayed entry to verify, so an unknown
device stays a shrug rather than a door. When the mesh grows its second
edge, that shrug becomes the decision the ledger warned about — and it is
one function, in one place, to change.

### Where step 2 landed (2026-08-08)

D2 is in, stage → owner. The three gaps that were one gap are one
connection now, and it was built as the general verb rather than as a
stage-shaped pipe — which was the whole argument of this document:

- **The verb is a file, not a protocol.** `client::union` is four types
  and two pure functions — `Offer` → `Want` → `Cargo` → `Landings`,
  `wanted()` and `duplicates()` — with no transport, no I/O and no
  `async` anywhere in it. An id list, as promised: the day a family's
  journal stops fitting in one, that file changes and its callers don't.
- **The offer's cheap half pays for the round trip.** `Want` carries
  `known` beside `want`, spelled out rather than left as a subtraction
  two sides have to agree on. An op the owner already applied clears a
  camper's queue with one 32-bit proquint crossing and no entry at all —
  a phone that came home through another door, a delivery whose answer
  was lost, a re-drain after a reboot, all of them free.
- **Whole runs, and a filter that cannot tear one.** `StageJournal::cargo`
  ships in the *journal's* order, never the asker's, and the only thing
  the want list removes is an op the pen has already applied. Before a
  cargo goes out, `demote::plan`'s coalescing folds each resource's run
  into the one write that carries it — that fold is not an optimisation:
  without it, forty campsite edits arriving at an owner that moved are
  forty conflict copies instead of the one promise 6 allows.
- **A landing and a refusal are different facts.** `Landing::outcome` is
  an `Option`. Every *outcome* is the write landing (a conflict copy is
  the write landing, as a copy) and clears the entry; `None` is the pen
  refusing, and it clears nothing. The camper keeps their write, in the
  pending count, where a human can see it. A wedged entry is visible; a
  discarded one is not.
- **The owner's end is not a second door.** `common::node::Intake` is a
  two-question seam on the plane the carried services already share, and
  `chunk::relay` answers it by calling `write_journaled` — the same five
  rules, the same op-id dedupe, the same `auth::device::attribute`. There
  is no relay-shaped copy of the base-version comparison, because the day
  there are two of them is the day they disagree.
- **It rides HTTP, not the wire.** `talebox::union` mounts
  `POST /pool/union/{offer,cargo}` on the node's door, authenticated by
  `common::blob`'s one function against the doc. The wire's four messages
  did not change, and `common/src/socket.rs` was not opened.
- **A box that lost the pen refuses the union**, with `Fenced`'s own
  sentence and the owner's addresses in it. Taking the entries anyway
  would make the receiver a second carrier for writes it can only relay
  again, and a relay chain is how one refusal becomes three copies of a
  note nobody can account for. Union moves entries; it never moves
  authority and never acquires any.
- **Delivery is a pass, not only an event.** The down-sweep is still what
  *notices* the WAN came back, but a Pi that lost power at the campsite
  and boots at home never sees a peer leave a down set it was never in.
  So `union::deliver_held` sweeps whatever is actually on disk, every
  beacon tick, to whichever owner is answering — and a journal with
  nothing in it makes no request at all, which is every box that is not a
  Pi in a glovebox.

**What this spent, out loud.** On this path there is no token: the claimed
user is vouched for by the doc-enrolled node that handed the entry over,
plus the entry's own signature where it has one. That is the ledger's
"authorization moves to the edge", arriving — bounded, for now, by the one
edge that exists. The carrying node is trusted to have checked read rights
before it offered; this end checks the proof, the rules, and nothing about
the pocket. Step 5 (peer union) is where that trust needs its own tests,
and it is one function, in one place.

What this deliberately did **not** buy: canon is still `Unread`, so a plan
still forecasts a conflict copy for every resource whether or not one is
coming. The owner decides and the owner is right — but the number a human
reads beforehand is pessimistic. That is step 4, and nothing here has to
move for it.

### Where step 3 landed (2026-08-08)

D3 is in. The ack stopped needing the socket that queued the write, and it
cost one field — which is the register abstraction paying for itself:

- **The ack is a field, not a message.** `pool::head::Applied` is
  `(user, op)` pairs *inside* the head the owner was already signing. So
  the owner's signature already covers it, the high-water already orders
  it, `Heads::accept` already persists it, and there is nothing new to
  verify and nothing new to store. An ack anybody could mint would empty a
  queue on a stranger's say-so, which is the one failure promise 2 exists
  to refuse — riding inside the head is what makes that unrepresentable
  rather than checked.
- **A head with no news is chapter 2's head, byte for byte.** An empty set
  signs *zero* bytes, so every head already on a disk still verifies, and a
  head that carries news says so in its format (`HEAD_FORMAT_APPLIED`) so
  that a box which cannot read it refuses a **version** rather than a
  signature. "Signature does not verify" from an enrolled peer is the
  scariest line in the log, and it is not being spent on a peer that is
  merely newer.

  Said honestly, though: a dataset anybody is *writing* has news on nearly
  every seal, so once the owner takes this release, a holder that hasn't
  refuses its heads and its copy of that dataset stops advancing until it
  does. Ordering that is exactly what `pool::release`'s wave
  (`Gate { owner_last: true }`) is for, and it is the first release where
  skipping the gate costs something.
- **A window, not a ledger.** 2 KiB of a head (`APPLIED_MAX_BYTES`), which
  is the room a 4 KiB control plane has. chunk hands its ring over newest
  first and **round-robin across campers**, so one person's afternoon can
  never fill a head and make somebody else invisible. The newest ~150 ops,
  re-offered on every head rather than a per-seal delta — deliberately: a
  peer only ever gets sent the *latest* head, so a delta would be news a
  box that missed two seals never hears. Union is still the complete
  answer; this is the half that costs nothing.
- **Read before the bytes, or the ack is a lie.** The pen's ring is read
  *before* the DB is serialized, so every op a head names is inside the
  snapshot that head points at. The other order leaves a gap — a write that
  lands between the two would be cleared out of somebody's journal by a
  snapshot that never held it, which is silent loss with a signature on it.
  One statement, and the only reason it is the right one is written beside
  it.
- **A staged write is never news.** The load-bearing line, and it is one
  filter: a write this box took *for* an owner it couldn't reach is in the
  local view and in this box's journal, and no pen has seen it. Naming one
  in a head would tell a carrier to drop a write nobody applied. It is the
  same pairing `OpOutcome.staged` already keeps with `seq`.
- **News is only news from the pen.** Chapter 2 lets any holder seal its
  own snapshot of somebody else's dataset, and that head is perfectly
  legal; what a holder may not do is tell a camper their write landed. So
  `talebox::union::heard` looks the owner's **key** up in the doc and
  compares it to the key on the head — the key and not the name, because a
  node's name is sixteen bits of its key, which is a fine thing to print
  and a poor thing to authenticate with. One check, on the reading end,
  which is why the *writing* end needs no ownership question at all.
- **And a head is also the seal.** An entry acked under a sequence leaves
  the queue for the awaiting-durable tail and waits for a sentence that,
  until now, only the author's own socket to the owner could say — so a
  stage's tail had no way to empty at all. `StageJournal::sealed(head.seq)`
  is that sentence, from the one box entitled to say it, arriving on
  whatever path it arrived on.
- **It pays alone today, and not only as D5's precondition.** Anna's write
  rode home in her own phone; the campsite Pi is still holding its copy of
  it, and the thing that clears that copy is a round trip the Pi may not be
  able to make — a stage whose owner the doc gives no address for (the
  NAT'd owner that dials *us*) can never run a union at all, and
  `deliver_held` says so out loud and skips. That journal now empties on
  the heads the owner is already pushing down the connection it opened.
  Everywhere else it is the same clearing for one field instead of a round
  trip — plus the tail, which had no other way home.

The seam it added is one method: `Intake::applied()`, the same trait the
union verb asks "have you seen this op", asked the other way round. The
dedupe ring stays inside the slepau that holds the pen, and a second copy
of it in the seal loop would be a second opinion about what landed.

What this deliberately did **not** buy: heads still travel node to node,
so a phone's own journal still learns from its socket. The day a head
rides a pocket is D5 (step 6), and this is the field it will be carrying —
nothing here has to move for it.

### Where step 4 landed (2026-08-08)

`Unread` is gone, and what replaced it is not a new mechanism — it is the
recovery path with one argument changed. The third of the three gaps, and
the cheapest of them:

- **Canon is a head, and the head is the owner's or it is nothing.**
  `talebox::canon` is four lookups in a row — the doc says whose key holds
  the pen, `Pool::latest_head_by` finds that key's newest head *here*,
  `Pool::restore_head_by` reassembles it, the service reads it. The `_by`
  is the whole correctness argument: chapter 2 lets any holder seal its own
  snapshot of somebody else's dataset, so a replica's head is legal and
  routinely *newer* — it seals on its own schedule. Selecting by sequence
  would have planned a family's writes against a bystander's view of them.
  And it is selected by **key**, not by name, because a node's name is
  sixteen bits of its key: the same one check `union::heard` already made,
  now spelled once as `union::pen_key` and asked by both.
- **`restore_head` grew a second trust anchor, not a second body.**
  `Pool::restore_head` verified against `self.node_public()` — right for
  recovery, wrong for a head somebody else signed. So it became
  `restore_head_by(head, key)` with the old one calling it. The format
  checks, the manifest check and every byte's address check stay in one
  place; a second reassembly written for canon would have been a second,
  quieter answer to "are these the bytes the head points at".
- **Six ways to have nothing, one answer.** No doc, no owner, no slepau, no
  head from that owner, a blob this box doesn't hold, a snapshot that won't
  parse — every one of them lands on the empty `CanonSnapshot`, which
  answers `None` to every version and `false` to every op. That is `Unread`,
  exactly, which is why the type could retire rather than be kept as a
  fallback: "I don't know" was never a *kind* of canon, it was canon with
  nothing in it. Losing canon costs a pessimistic number on a screen; it
  cannot cost a wrong fast-forward, and there is a test per way of losing it.
- **A missing blob is a fallback, said out loud, and not a fetch.** Heads
  reach everybody and blobs are placed, so a box holding the owner's head
  without its bytes is ordinary rather than broken — it logs at `debug` and
  shrugs, where a signature that doesn't verify or an address that is wrong
  logs at `warn`, because one is a placement fact and the other is a human's
  problem. Pulling the manifest's chunks over `blob`'s HTTP to answer a
  *forecast* would put a round trip, a want list and a budget inside a
  planning step; the carrier is about to speak to the owner anyway, and the
  owner decides. That is D6's business.
- **The snapshot is old, and staleness is spent in the safe direction.** A
  head points at the last seal, so canon lags the owner's live DB. It cannot
  change what lands: the owner re-runs rules 4 and 5 on arrival and answers
  `conflict` where this said `applied` — "planner predicts, owner decides",
  verbatim, and the *reverse* error is what every plan did before step 4.
  The dedupe ring lags the same way: every op a snapshot names was genuinely
  applied, and one applied after the seal is simply missing, so it rides
  again and comes back `duplicate`. Under-reporting costs a round trip;
  over-reporting would ack a write nobody applied out of somebody's queue.
- **Canon is keyed by camper, and that is not fussiness.** `CanonSnapshot`
  holds the versions once and the absorbed ops per user; `of(user)` is a
  borrow, not a clone. An op id is a 32-bit proquint minted on a phone and
  `absorbed` turns into *ack this out of the queue* — so a shared op set
  would let anna's id landing empty john's entry, silently. It is the same
  reason `Intake::seen` has always taken a user, held to on the read side.
- **The seam is a third question on the same trait.** `Intake::canon` sits
  beside `seen` and `take` (D2) and `applied` (D3), because a snapshot's
  plaintext is one slepau's whole DB as JSON: what a resource is called and
  what its version is are that slepau's arithmetic. `chunk::canon` answers it
  with `fnv1a` of the raw value — the very string `write_journaled`'s rule 4
  compares against — read out of `DBData` rather than a restatement of its
  shape, and *through* `OpRing::applied`, so a staged write is not canon on
  this path either. A sibling trait would have been a second per-service
  registry on `Plane` and therefore a second place to forget to register.
  `common` and `client` learned nothing about chunk.
- **The call sites moved by one argument.** `drain_every_user` takes the
  dataset it is planning against; the three callers already had it. Canon is
  read once per journal and viewed per camper, and it is read after the three
  cheap refusals `deliver_held` already made — owner down, no address,
  nothing held — so a box that is not a stage with a queue pays nothing.

What this deliberately did **not** buy. There is still **no tail** for a
returning ex-owner to replay: a node's own accepted writes go into its
service's DB and are journaled nowhere `demote` can read them, so
`replay_owed` is a real trigger over an empty directory and says so. Canon
was the half of walkthrough 4 that could be closed by reusing something;
the tail wants sealed snapshots diffed past the new owner's last head, which
is work, not a seam. And canon is only ever as fresh as the newest head this
box happens to hold — no pull, no subscription, no HTTP. A box that has been
off for a week plans against a week-old snapshot and forecasts pessimistically,
which is precisely what it did before this step, and precisely what the owner
corrects.

### Where step 5 landed (2026-08-08)

Peer union is in — the campsite mesh has its second edge, and it is a
phone's. It cost one consolidation first, which was the document's own
test applied to the document's own abstraction:

- **The pocket was already built; the type was in the wrong crate.**
  `common::stage::StageJournal` was a directory of
  `client::journal::Journal`s keyed by author, living in a crate a phone
  can never import — so step 5 would have minted a third implementation
  of the same file format, which is detector #3 firing on this document's
  own plan. So the two folded into one: `Journal` is now a directory of
  per-author `Log`s — `mine` (this device's queue: signed, coalesced,
  never evicted) plus `theirs` (carried authors: proof verbatim, counted
  apart) — and stage, outbox, ex-owner and pocket are the one struct in
  four situations, as promised. The split that matters is structural:
  coalescing folds on `resource` alone and re-signs what it folds, so a
  carried entry that could share the local queue would let John typing on
  Anna's note silently rewrite and re-sign her write as his. `mine` and
  `theirs` being different fields is what makes that unrepresentable
  rather than checked. The consolidation deleted ~1,000 lines; the two
  steps it enabled added back less than half of that.
- **Read rights moved to the edge, and they answer the same question the
  socket already asks.** `Intake::readable(user, resource)` — defaulting
  to *refuse*, because a service that has never thought about read rights
  must not have its campers' writes handed to a pocket by omission — is
  answered by chunk with `DB::get_chunk`, the very lookup a `views/*`
  request goes through. `Journal::held_for`/`cargo_for` carry the one
  rule, written once: an entry is offerable to an asker iff it is theirs,
  or the predicate says they may read its resource. The first clause is
  load-bearing — a create names a resource nothing holds yet, so a real
  read answers false for it, and without the clause a camper's own new
  note would be the one thing their own phone couldn't carry home. The
  cargo re-asks the rule rather than trusting the want list it handed
  out, and filters entries rather than ids, because a design that
  filtered ids and shipped values beside them would leak the note while
  looking exactly like this one in every log.
- **The verb rides the socket the phone already holds.**
  `union/pickup|offer|cargo` on chunk's dispatch — `client::union`'s four
  types verbatim, brotli and all; `common/src/socket.rs` was not opened
  and the wire's four messages did not change. The fence's message-level
  verdict reads any `value` as a write and all three resources carry one,
  so the arms ask the fence by name: pickup and offer are reads served by
  every posture; cargo asks the two-valued `check`, never the stage's
  third answer — a box without the pen refuses the whole batch with
  `Fenced`'s own sentence, because taking it would make this box a second
  carrier, and a relay chain is how one refusal becomes three copies of a
  note nobody can account for.
- **The shrug became the decision, exactly where the ledger said it
  would.** Step 2 left an unknown device as a shrug, "bounded, for now,
  by the one edge that exists" — and said the mesh's second edge is where
  that trust needs its own tests, one function, in one place. That place
  is `chunk::union::vouch`: an entry carried for the token user is
  unchanged (the token already says who they are), and an entry carried
  for *somebody else* must prove itself — a signature that verifies, by a
  device auth's registry says is the claimed user's. Unsigned,
  unverifying, unknown, or somebody else's device is a refusal with
  `outcome: None`, which clears nothing on the carrier: the write stays
  in John's pocket and reaches Anna's box some other way, rather than
  being lost or forged.
- **The client side added no storage at all.** The pocket *is*
  `Journal.theirs`. `conn`'s session runs pickup → offer → cargo once per
  connect, after the own-queue drain, and the legs are three journal
  transitions over three answers with no socket in them — so the tests
  run the same code the session does, against a fake node that is three
  closures over `union`'s pure functions. `me` arrives at `whoami`, and
  until it does the offer carries only what this device holds for others
  — honest, not a gap, because the own queue just drained down this same
  socket. A socket that dies mid-exchange abandons it; nothing was
  cleared that wasn't answered, and the next connect re-runs from the
  journal on disk, where a delivered entry whose answer was lost reads as
  `known` and clears for free. `pending_count` did not move: a write John
  carries for Anna is not John's promise, and the grey check still counts
  only his own.

What this deliberately did **not** buy. Freshness still does not ride
pockets: a phone at the campsite picks up *entries*, but heads, docs and
revocation watermarks still travel node to node only — that is D5, step
6, and every field it needs is already on disk. The carried class grows
unbounded until step 7's eviction ladder exists; a pocket today is as big
as the campsite wrote. And two phones at a café with no node between them
still wait, indefinitely — every mesh edge terminates at a doc-listed
node, and this step did not spend assumption 3.

### Where step 6 landed (2026-08-09)

Register gossip is in — the third edge, and it is the one freshness was
waiting on. Heads, docs and the revocation watermark now ride the same
pockets entries already rode, on a second arm of the verb step 5 built:

- **The pocket carries what the node already verifies.** `client::pocket`
  is a bag of opaque facts — doc, heads, watermark — as `serde_json::Value`,
  newest-wins by seq/epoch/secs, plus the requests and envelopes step 9
  adds. It is the carrier a phone holds between edges; a node never trusts
  its bytes, only the signatures inside. The register class rides the
  `union/registers` arm on chunk's socket — the same dispatch, the same
  fence, the same brotli — and the phone's `conn` session runs it once per
  connect, after entries, before blobs. No fifth wire message: the pocket
  is the new edge, and the verb it speaks was already there.
- **`Gossip` is a sink on the Plane, and talebox is the one who installs
  it.** `common::gossip` defines the trait — what a node does with a
  bundle off a pocket (`take_doc`, `take_head`) — and `talebox::fed::Node`
  implements it, because the fed node is the one thing that already holds
  the doc and the accept path. A register off a pocket takes the wire's
  *own* accept path: `Heads::accept` verifies, compares high-water,
  persists. The D5 permission — "use accept off the wire" — is not a new
  function, it is this one sink, wired in one place (`serve::build`). A
  standalone chunk has no sink, and the registers arm answers politely
  with nothing, because a box that never held a doc has nothing to say
  about one.
- **The watermark is signed by the one pen that may move sessions.**
  `SignedWatermark` (`talebox-watermark-v1`, signed with auth-pen's node
  key) is what a pocket carries so a box that never saw the revocation
  hears it. `auth_pen()` finds the doc owner of auth's dataset;
  `watermark_handout()` signs a fresh mark if this box holds the pen, else
  carries the last one it saw. `absorb_watermark` verifies under the pen,
  max-merges into `revoked.json`, and closes sessions only for users whose
  mark actually advanced — not every user in the table, which would close
  unrelated logins. A box that lost the pen carries, never signs; the
  carried mark is the last honest word.
- **The beacon loop sweeps when there is something to say.**
  `gossip_sweep` in `talebox::fed::transport` posts the pocket's spool to
  auth's owner over `/pool/union/gossip` (one HTTP hop, not a socket — the
  fed transport already owns this edge) and absorbs the reply. It runs
  every tick while the pocket is non-empty, else every fifteen ticks
  (~five minutes) for watermark freshness. It skips if this box *is*
  auth's pen (everyone comes to us) or the owner is down — a dead peer is
  a later tick, not a stuck loop.

What this deliberately did **not** buy. The `fed/*` vreji series —
release channels, accepted-off-any-edge activity records — do not ride
pockets yet. Sonnerie's append-order storage makes that real work, not a
seam: a carried series row needs a wire shape that isn't a journal entry
and isn't a head, and the honest answer is a named deferral, not a
placeholder. The register class, the verb, and the sink are in; the
fifth customer (vreji) is not. And D5 added no new wire message — the
pocket and one HTTP hop are the whole edge.

### Where step 7 landed (2026-08-09)

The budgeted store is in, and it landed at two tiers that turned out to
need different amounts of work:

- **The client tier grew a quota.** `Journal::with_quota(bytes)` — Anna's
  phone holds a bounded amount of other people's writes, and the bound is
  hers to set. Own-unacked entries are never evicted: the eviction ladder
  walks `theirs` only, because the structural split between `mine` and
  `theirs` (step 5's consolidation) is what makes "never evict your own
  promise" unrepresentable-as-violation rather than checked. Carried
  entries evict oldest-first as `Outcome::Dropped`; when the queue is full
  of carried and a new one arrives, the oldest carried goes, not the new
  one — a pocket is a cache, not a queue that drops the tail. Under quota
  pressure, `push_at` refuses *own* writes visibly (returns `Dropped`),
  because a phone that silently dropped its own promise is a phone that
  lies about `pending_count`. The refusal is the honesty.
- **The node tier was already done.** `pool::Budget` — the one loop, one
  budget, one eviction ladder `heal.rs` documents — already standardizes
  the node's carried classes. Step 7 added no node code. Said out loud,
  because "the budget exists" is not the same as "we checked it covers
  this": it does, the heal loop's own docs say so, and the carried
  classes D5/D6 add (registers, blobs) are budgeted by the same `Budget`
  the pool already held.

What this deliberately did **not** buy. The quota is one number, not a
per-class budget — Anna's phone doesn't say "64MiB of entries, 8MiB of
blobs"; it says "64MiB, oldest-carried-first, full is full." Per-class
budgets are a named deferral: the structural rule (own never evicted,
carried oldest-first, refuse visibly at the wall) is the part that has
to be right for any budget to be honest, and that part is in.

### Where step 8 landed (2026-08-09)

Payload carry is in — the fourth class rides pockets, want-driven from
the start:

- **The address is the ciphertext's hash.** `blake3(ciphertext)` — so a
  carrier delivers a blob by handing over bytes whose address verifies
  without reading them, and a node that already has it says so by id. The
  want list is `Pool::blobs_of` minus `Store::has`: a node advertises the
  addresses it is missing, not the blobs it owns, because a pocket is a
  cache that fills demand, not a firehose.
- **The `union/blobs` arm carries, fetches, delivers — budget-gated.** On
  chunk's socket, beside `registers`: the pocket holds carried blobs under
  `BLOB_CARRY_MAX` (8MiB each), the whole pocket under `BUDGET_DEFAULT`
  (64MiB), and eviction is oldest-first by `BLOB_KEEP_SECS` (seven days).
  A pocket with wanted blobs sends them on the `union/blobs` leg; the
  node's reply says which it took. The arm refuses `user == "public"` —
  the lobby never sees family photos — and a no-pool node is a no-op,
  because a box that never held a pool has nothing to want.
- **Want-driven, not newer-than-X.** The rule from "What this refuses" is
  the rule the arm implements: a carrier moves what the destination
  *wants*, never "everything." A pocket that fetched unbidden would be a
  firehose wearing a cache's clothes; the want list is what keeps it a
  pocket.

What this deliberately did **not** buy. Media-level priority tiers —
thumbnails-then-originals, the evaluator inside the want list — are a
named deferral. The carried class and the want-driven rule are in; the
priority that decides which wanted blob a half-full pocket fetches first
is not. And dacru (the FS mount consumer) was out of scope entirely at the
time: its rules ("two: mount, and the mount is read-only") are documented,
and the mount itself has since been built as its own story
(`docs/dacru.md`).

### Where step 9 landed (2026-08-09)

Envelopes and async mints are in — the cabin's token cliff closes,
because a session renews the next time somebody bought groceries:

- **One key on disk, two curves in memory.** `client::envelope::Envelope`
  seals a value to a device's public key: Ed25519 → X25519 via
  `to_montgomery`, ephemeral key per envelope, `blake3::derive_key` over
  the shared secret and both public keys, XChaCha20-Poly1305 with the
  envelope's name and expiry as associated data. A ciphertext lifted onto
  another envelope's fields opens for nobody — not the carrier, not a
  re-addressed recipient, not a relabelled kind. The device's Ed25519
  identity key (D1) doubles as the sealing target, so there is no second
  key, no second enrolment, no second registry. The custody line holds:
  this key still opens *family* data never; what it can now unseal is only
  what was addressed to it.
- **The mint-request is a journalable fact.** `MintRequest` —
  `talebox-mint-v1` domain, device-signed, carrying a freshness window
  (`from_secs`/`until_secs`, capped at two weeks). It is idempotent by id
  (the envelope that answers wears the same name) and expiring by its own
  window: a password changed at the cabin and arriving nine days later
  expires, not applies. The minter checks the fence first — a box that
  lost auth's pen mints nothing — then the proof, the window, the device
  registry, the site, exactly as login does.
- **`auth::refresh::Refresh` is the minter, registered on the Plane.** It
  answers when the fence says this box holds auth's pen; it mints a plain
  member session (never admin, never super — those are a password's to
  say, whatever the requester held before); it seals the token to the
  asking device and records the session so an admin can revoke it. The
  envelope rides the pocket back; the phone's `conn` opens it (token →
  reconnect now), and a receipt clears both sides. The phone mints a
  refresh request two days before expiry — not at expiry, because a
  pocket that asks at the cliff is a pocket that drops the session.

What this deliberately did **not** buy. Pre-minted invites in the
glovebox — the second customer of the addressed envelope — are a named
deferral. The envelope's `kind` is `"token"` today; an invite is a
`kind: "invite"` the same construction carries, and the minter for it
is a second `Minter` impl the Plane already knows how to hold. One
customer, one kind, one minter — the shape is there for the second.

### Where step 10 landed (2026-08-09)

Register folds were already paid. `Fed::accept` already had the
crash-safe shape — verify under the doc, compare high-water, persist the
doc then the epoch file — and step 3's applied-set fold already gave
acks a path to carriers without the author's socket. Step 10 turned out
to be the one step in the sequence that cost no code: the files were
already open, the order was already right, and the fold was already
opportunistic. Said plainly, because "it was already done" is not the
same as "we checked": `Fed::accept` persists doc-then-epoch (crash-safe:
a half-written doc with a stale epoch re-accepts, not corrupts), the
applied-set fold is step 3's, and the epoch file is what makes a
re-accept idempotent. No code moved; this note is the deliverable.

What this deliberately did **not** buy. Nothing — step 10 was the check,
not the build. The honest deferral is that the *load* on the fold (many
pockets, many registers, one accept path) has no test beyond the
in-tree ones, and the fed lanes are the gate that would prove it under
traffic. That gate is intentionally not run here: this change touches
fed gossip but adds no new wire message, and the in-tree tests cover the
shape.

## What this refuses

Same doors, still shut, plus the new ones this discussion opened and
closed:

- **A policy DSL at the doc surface.** The doc stays a page a human
  reads. The keeper unifies the *evaluator*, never the vocabulary.
- **Pooling the journals.** Entries are immutable, but sealing needs keys
  phones must not hold. Same shape as the pool, different plane, forever.
- **Merging the wire and the client socket.** Union is a verb available
  on both, not a merger of either; `socket.rs` stays untouched and the
  guest-door browser inherits nothing.
- **Newest-wins across authors** (Willow's resolution rule): that is a
  machine merge and promise 6 refuses it. Newest-wins applies only within
  one author's own unacked run — which is coalescing, already built.
- **Conflicts living in journal-space.** Copies must be canon: exportable,
  visible in-place, surviving journal GC. Promise 9 wants files.
- **Range-fingerprint set reconciliation.** Id lists suffice for a
  family. The day they don't, the verb's *implementation* changes and its
  callers don't.
- **Firehose carry.** A carrier moves what the destination *wants*
  (heads first, then demand × budget), never "everything newer than X".
  The want-driven rule is what keeps a pocket a pocket.
- **Client↔client discovery.** Every mesh edge terminates at a
  doc-listed node. Two phones with no node between them wait —
  indefinitely — rather than spend assumption 3 on mDNS.

## Relatives — what this resembles, and the one question they all answer wrong

Each relative got one plane right: **DTN** (store-carry-forward as a
first-class transport — but bundles are opaque and trusted, ours are
self-verifying), **Secure Scuttlebutt** (signed facts gossiping on any
edge — but no canon, ever: feeds are the truth, where our journals are
outboxes that exist to be drained and emptied), **git** (immutable
objects + tiny signed refs — but its answer to concurrency is merge),
**Syncthing** (conflict copies, taken whole — but state syncs with no
authority anywhere, so detection needs version vectors), **Willow**
(entries + set reconciliation — but newest-wins is a machine merge by
timestamp), **Ceph** (placement by math — but cluster daemons where we
have a signed TOML file). The one question every relative answers wrong
is "what happens when two writers disagree?": automatic merge, timestamp
wins, no-canon-so-no-problem, or version-vector surprise. This design is
the only one whose answer is *a human, cheaply*: at most one copy per
resource per reunion, badged, in an inbox. The second thing none of them
have: custody as key tiers — durability and readability are fused
everywhere else.

## The model, finally — one mesh, one pen per name

After the deltas land, the role vocabulary compiles away. Every device
runs the same program — journal + budgeted store + union + apply — and
what used to be *kinds* become *degrees*, a config tuple:

| Axis | Values | Decided by |
|---|---|---|
| identity | device key / node key | login vs. join ceremony |
| keys held | none / family / root | invite tier (custody) |
| uptime promise | mobile / always-on | physics |
| budget | 1 GB … 16 TB | the human |
| pens held | zero or more datasets | the doc |

"Owner" is a device whose tuple includes a pen. "Blind holder" is a big
budget with no keys. Will's laptop is a device key, no pens, 20 GB; the
Pi is the same plus a node key and a pin. The node binary is the client
core plus three optional planes (pool, wire, pens), gated by the tuple —
`client` consumed by `common::stage` was the first brick of exactly
this.

Exactly three stratifications refuse to collapse, and each traces to a
physical or custody fact, never to architecture:

1. **Two membership registries with different churn.** Doc-enrolled
   nodes vs. auth-enrolled devices. The doc is the CA — ≤10 ceremonies
   ever; phones churn yearly. If every phone were a doc node, every
   cracked screen would be an epoch bump. Churn lives in auth (which is
   just a dataset); stability lives in the doc.
2. **Counting toward K.** Only always-on, doc-listed, non-mobile holders
   count — the campsite's three copies ride home in one car past one
   bear. The mesh makes everyone a *holder*; it must never make everyone
   *count*.
3. **Key possession bounds pen eligibility.** A pen seals snapshots and
   signs heads, which takes keys custody forbids on phones. A phone can
   carry every fact in the federation and never be eligible for a pen.

Nothing else on the old role list survives: who may write, hold, carry,
serve, or sync with whom is uniform. Uniform verbs, stratified nouns —
and the words "node" and "device" stay distinct in docs and UI because
the family experiences them differently (a ceremony vs. a tap), even
though the software converges.

## One-sentence version

One mesh, one pen per name: anyone may add immutable, self-verifying
facts and any pocket may carry them, but per dataset exactly one
human-chosen pen turns facts into canon in a sealed pool — durability is
arithmetic, authority is a signature, freshness is whoever drove to town,
and conflicts are for people.
