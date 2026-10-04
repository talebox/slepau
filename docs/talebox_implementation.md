# Talebox implementation — one journal, one pen

> **Status: the mechanisms are live and cited by code** (swept 2026-09-26 at c79826f0). The
> client's journal (`client::journal::Journal`), the pen (`pool::head::Pen`, with
> `Heads::accept` refusing a stage-signed head), the budgeted store (`Journal::with_quota`,
> `pool::Budget`, `client/src/pocket.rs`), the signed register (`Heads`/`HighWater`, with releases
> riding it) and one `apply` (`slepau/chunk/src/db/conflict.rs`'s three callers, `client::demote::plan`)
> all landed; `common/src/stage.rs`, `client/src/journal.rs`, `pool/src/head.rs` and
> `slepau/talebox/src/union.rs` cite this document by name. Its end-state model — **one pen per
> name** — is superseded by `docs/replication.md`: several writers fold the same facts to the same
> state, so one writer is a policy (`write`), not a law.

`docs/talebox_plan.md` says what the system promises; this document says what
the code converges *to* — four abstractions and one transport rule that
replace the plan's role taxonomy (client outbox, shared stage, demoted
ex-owner, owner intake) with two types the tree already has,
`client::journal::Journal` and `pool::head::Pen`, plus the smallest deltas
(D1–D7) that make them general. What they spend is itemized in "What this
spends"; where the engine went after is `docs/replication.md`'s. The test: it
must *delete* mechanisms without weakening a promise.

## The map — two layers, three tiers

| Tier | Holds |
|---|---|
| Phone — token + identity key, never the family key | `Journal` (own signed entries, D1), plaintext cache of own readable views, carried class (sealed containers + others' entries, verify-without-read) — one budgeted store, one eviction ladder |
| Node — full stack, one role-less binary | stage journals (one per user), pool replica (sealed, compressed, content-addressed containers), registers (doc epoch, heads, releases, applied-set, revocation watermark), keeper loop (scrub, heal, GC, retention, repack — one `Budget`) |
| Owner — a node holding a dataset's pen | the pen, `apply` (base compare, the same arithmetic everywhere), then compress and seal to the pool, sign a head, bump the high-water |

Facts flow up any edge — entry union (D2), pocket carry (D5–D7) for registers, envelopes and bytes —
and signed heads with the applied-set ride back any path. Only a doc-listed node holds a pen; the
placement doc is the root-signed register of who owns what, who may sign and which epochs fence.

## Abstraction 1 — Journal + Pen

**Everything that stores writes is a Journal. Per dataset, exactly one journal also holds the Pen
and turns entries into canon.** Stage, outbox, ex-owner and owner intake stop being roles: they are
one struct in four situations, half-built already — `common/src/stage.rs` says its type *is*
`client::journal::Journal`, and `client::demote` plans over the same struct.

An entry is already an immutable, op-id'd fact — `Entry { op, resource, value, base, queued_at }` —
so journals exchange entries by **set union with any authenticated peer**: no clocks, no vector
anything, because union of immutable facts is trivially convergent. *Applying* them stays behind the
one Pen, where conflict detection remains a single base-version comparison (rules 4/5, unchanged).

- **D1 — entries get author signatures.** A device Ed25519 key, minted at
  login (`client::secret`), signs each entry over the usual domain-separated
  shape (`talebox-entry-v1`), so authorship survives a relay. An *identity*
  key, never a read key.
- **D2 — one entry-union verb, on any authenticated connection.** An id-list
  exchange — the (dataset, op) pairs I hold, send me what I lack, not range
  fingerprints. **It *is* the stage's missing delivery connection**, and the
  general verb rather than a stage-shaped pipe is the argument.
- **D3 — the applied-set rides the head.** Chunk's dedupe ring on the head — a
  high-water per author-device plus a recent-ops window — so any journal that
  sees a new head clears what landed, a *carrier* included.
- **D4 — runs relay whole.** Ordering is already value-hash chains: a journal
  offers a resource's entries as the run it holds, and
  `client::demote::plan`'s coalescing folds it to one write. A partial carry
  is safe: at worst the owner answers `conflict` where the plan said
  `applied`.

What does **not** change: the Pen, fencing (`common::fenced`'s `Verdict`), the wire's four messages
(`common/src/wire.rs`), `common/src/socket.rs`.

## Abstraction 2 — the budgeted store

A device holds four hoards — fsync'd journal, awaiting-durable tail, cache ("losing it costs a round
trip, not data"), the Pi's pinned replicas — and union adds a fifth, carried entries: one store, one
eviction loop over a **class ladder** whose class is a *type*, not a weight.

| Class | What | Rule |
|---|---|---|
| own unacked entries | your queue | **never evicted**; quota pressure here refuses new writes, visibly — backpressure the grey check can explain |
| carried entries | others' writes in your pocket | best-effort: evict before anything of your own, and never count toward anyone's durability |
| awaiting-durable tail | acked, not yet sealed/K-durable | bounded, as today |
| pinned closures | the packing list and its photos | policy-driven |
| read cache | everything else | freely, LRU |
| derivable | thumbnails | first |

`Journal::with_quota` is that constructor argument on the client core; the
doc's `weight` is the same knob at node tier, both over one vocabulary,
`pool::Budget`.

The refused policy DSL gets its honest second half: the refusal stands **at
the doc surface** (`copies:2`, `spread = "households"`, `keep = "90d,12m"`
stay words a human reads) while the evaluator unifies underneath — `Budget`
paces three drains, `Retention::select` is pure, the heal ledger is
hysteresis, one keeper loop evaluates all demands. Refuse the language, unify
the evaluator.

## Abstraction 3 — the signed register

Four things in the tree are `(name, monotonic counter, value, signature)` with the rules *higher
wins, lower refused, persist the high-water*: the doc (epoch, root-signed), dataset heads (seq,
box-signed), release channels — monotonic in the root-signed document's `seq`, with no
high-water of their own — and, after D3, the applied-set.

`Heads::accept` + `HighWater` is the register, and `pool/src/release.rs` says
the rest: "a channel is a dataset, so heads, retention, GC and export all
already work on it" — with no high-water of its own: a channel's ordering is
the root-signed document's `seq`, and a taken sequence is first-writer-wins
(`docs/talebox_release.md`). Two deltas remain: the applied-set (D3)
publishes inside the head it already rides; `Fed::accept`'s epoch file folds
into the same accept shape when someone is next in that file. Anti-rollback
has **one test surface**.

## Abstraction 4 — one `apply`

`client::demote::plan` states the invariant: "planner predicts, owner decides … they agree because
they are the same arithmetic on the same two strings." One shared function — the base-version
comparison inside chunk's `write_journaled`, rules 4/5 — is called by the plan, by the client's
optimistic overlay and by the owner; the owner persists and signs a head, everyone else renders it.

The gain is not lines: the preview and the verdict *cannot* diverge, so the
classic local-first bug (a phone showing a result the server later
contradicts) becomes unrepresentable. Conflict copies stop being a mechanism
and become `apply`'s second return value, which
`slepau/chunk/src/db/conflict.rs` computes — and `Unread` retires, because a
`CanonView` from the newest verified head is that recovery path reused.

## The transport rule — everything self-verifying rides every edge

Classify every class by "is it safe to hop through an untrusted pocket?":

| Class | Safety property | Hops today | Should it |
|---|---|---|---|
| journal entries | immutable, signed (D1), idempotent | after D2: yes | ✓ |
| heads, docs, release channels | signed + monotonic (a channel's mark is its root-signed document) | wire edges only | yes — D5 |
| append-only series (vreji, `fed/*`) | union-merge by construction | wire only | yes — D5 |
| blob payloads | content-addressed, or plaintext under read rights | node HTTP only | budget-gated — D6 |
| bearer secrets (tokens, invites) | none — until sealed to a device key | can't exist off a live TLS hop | yes — D7 |
| the pen, `K_SECRET` | — | never | **never** |

**Anything self-verifying may travel any edge; only authority stays home.**
Every edge terminates at a doc-listed node: a pocket syncs by touching a node,
never by discovering another pocket.

- **D5 — registers and series gossip on any authenticated connection.** A
  returning phone carries new heads (the stale album un-stales) and the
  applied-set (grey checks fill, journals clear). `pool::head::HighWater`
  means a carrier can *delay* a dataset, never rewind it; a register off a
  pocket takes the wire's own accept path, `Heads::accept`, and the revocation
  watermark rides as `SignedWatermark`.
- **D6 — payloads ride under the carried class.** Payloads follow entries as
  far as budget × demand allows. **Carry is want-driven, never a firehose**:
  the want list comes from last heads seen, pins and a `Beacon`'s free space;
  bytes ride by priority — pinned closures, then recently-viewed, then
  derivable variants before originals. The failure mode is "campsite knows
  what it is missing", never "stale data is current".
- **D7 — addressed envelopes.** A value sealed to a device's public key (D1's
  registry), riding entry-union like any fact, cleared on receipt-ack:
  carriers hold ciphertext they cannot spend. First customer: **asynchronous
  token refresh** — a mint-request drains to auth's owner, the token rides
  back in whatever pocket comes home, with a freshness window. Pre-minted
  invites were the second customer; `docs/replication.md` owns invites.

### The cabin — the walkthrough that needs all three

Walkthrough 5: John drives to town every Saturday for groceries and an hour of
signal. A week at the cabin, Anna's phone writes to the Pi's replica — entries
and mint-requests, device-signed, badged; Saturday, John carries the family's
entries out (D2) and home verifies, applies, seals, signs heads; Saturday
evening heads, applied-set and revocation watermark (D5), sealed tokens (D7)
and as many album bytes as budget allows (D6) ride back. Without D5–D7 week 2
is a cliff: **tokens expire and the Pi refuses everyone — reads included.**
With them, sessions renew because John bought groceries.

### The proving consumer — dacru

The FS mount is the client core promoted to the OS. Two rules: **quota pressure is `ENOSPC`** (the
class ladder's "refuse visibly" maps onto an error every program already handles), and **placeholder
reads never fault-in implicitly** (a thumbnailer or `grep -r` gets metadata and derivable variants,
never a 40 GB fault-in — D6's want-driven rule applied to a syscall). `docs/dacru.md` owns the rest.

## What this spends — said out loud

The plan's rule for revisions: weaken nothing silently. The named costs:

- **"Clients are token-only" gains a word: token-and-identity.** The device
  key proves *who wrote this entry*, reads nothing and moves no custody tier;
  a stolen phone signs as itself until revoked.
- **Carried plaintext follows read rights, so authorization moves to the
  edge.** The biggest line on the bill: a journal that *serves* union decides
  what a peer may read, and a bug there is a privacy leak, not a sync glitch.
  Every union answer comes from the one function a socket already asks.
- **Retraction weakens, bounded.** A shared-readable entry may sit in three
  carried classes, so "unsend" becomes eventual rather than local — the copies
  exist until the applied-set clears them.
- **New state on both ends.** A bounded held-runs buffer on the owner (aging
  out to the conflict path) and the applied-set in the most
  correctness-critical bytes (anti-rollback), where smallness matters.
- **Async mints need freshness windows (D7).** A password change journaled at
  the cabin and arriving nine days later must expire, not apply — lenient for
  token refresh, strict for credentials.
- **The revocation watermark is D5's first passenger.** `revoke::accepts` is
  monotonic already but travels only as a file, so a revoked token reconnects
  elsewhere until TTL; D5 lets it gossip.
- **Carrying costs other people's devices.** Storage and battery spent on
  someone else's data — budget-bounded and evicted first, but families notice.
- **Promises: all 18 kept.** Promise 2 strengthens; assumptions 2 and 10 get
  one clause each ("clients journal, carry and sign — never own, never
  merge").

## Sequencing — each step pays alone

Ordered so every step closes a named gap or red test on its own. This is the build order the code
took; where the engine went after it is `docs/replication.md`'s.

1. **Device keys + signed entries (D1).** `client::secret::DeviceKey` signs
   what the client journals; `auth::device` is the registry the owner checks.
   Pays alone: relay, and provenance.
2. **Entry union (D2), stage → owner first.** `Intake` in
   `common/src/node.rs`, answered by `slepau/chunk/src/relay.rs` through
   `write_journaled` — `client::union`'s pure functions.
3. **Applied-set on the head (D3).** `pool::head::Applied` rides inside the
   signed head, read before the snapshot; a staged write is never news. A
   carrier's journal clears without the author's socket.
4. **`CanonView` from heads; `Unread` retired.** `slepau/talebox/src/canon.rs`
   reads the owner's newest head *by key* through `Pool::restore_head_by`.
   Owed: no tail for an ex-owner to replay.
5. **Peer union (phone ↔ Pi ↔ phone).** `common/src/stage.rs` folds into
   `client::journal::Journal` — `mine` (signed, never evicted) beside `theirs`
   (proof verbatim) — and `Intake::readable` moves read rights to the edge,
   refusing by default.
6. **Register and series gossip (D5).** `client/src/pocket.rs` carries doc,
   heads and watermark. Owed: the `fed/*` series need a wire shape that is
   neither entry nor head.
7. **The budgeted store.** `Journal::with_quota` bounds the carried class
   only; `pool::Budget` covers the node tier. Owed: one number, not per-class
   budgets; own never evicted, carried oldest-first.
8. **Payload carry (D6).** `union/blobs`: a blob's address is the hash of its
   ciphertext; the want list is what the destination lacks. Owed: media
   priority tiers; dacru's mount is `docs/dacru.md`'s.
9. **Envelopes + async mints (D7).** `client::envelope::Envelope` seals to the
   device's identity key (Ed25519 → X25519, XChaCha20-Poly1305 over name and
   expiry); `auth::refresh::Refresh` mints for the box holding auth's pen.
   Pays alone: the cabin's token cliff closes.
10. **Register folds** (epoch file, applied-set): opportunistic, and already
    paid — `Fed::accept`
    persists doc-then-epoch, the applied-set fold is step 3's.

## What this refuses

- **A policy DSL at the doc surface.** The doc stays a page a human reads; the keeper unifies the
  *evaluator*, never the vocabulary.
- **Pooling the journals.** Entries are immutable, but sealing needs keys phones must not hold —
  same shape as the pool, different plane, forever.
- **Merging the wire and the client socket.** Union is a verb available on both, not a merger of
  either; `common/src/socket.rs` stays untouched and the guest-door browser inherits nothing.
- **Newest-wins across authors** (Willow's rule): a machine merge, which promise 6 refuses.
  Newest-wins applies only within one author's own unacked run — that is coalescing, built.
- **Conflicts living in journal-space.** Copies must be canon: exportable, visible in-place,
  surviving journal GC. Promise 9 wants files.
- **Range-fingerprint set reconciliation.** Id lists suffice for a family; the day they don't, the
  verb's *implementation* changes and its callers don't.
- **Firehose carry.** A carrier moves what the destination *wants* (heads first, then demand ×
  budget), never "everything newer than X".
- **Client↔client discovery.** Every mesh edge terminates at a doc-listed node. Two phones with no
  node between them wait — indefinitely — rather than spend assumption 3 on mDNS.

## The model, finally — one mesh, one pen per name

After the deltas land, the role vocabulary compiles away. Every device runs the same program —
journal + budgeted store + union + apply — and what used to be *kinds* become *degrees*, a config
tuple:

| Axis | Values | Decided by |
|---|---|---|
| identity | device key / node key | login vs. join ceremony |
| keys held | none / family / root | invite tier (custody) |
| uptime promise | mobile / always-on | physics |
| budget | 1 GB … 16 TB | the human |
| pens held | zero or more datasets | the doc |

"Owner" is a device whose tuple includes a pen; "blind holder" is a big budget
with no keys. The node binary is the client core plus three optional planes
(pool, wire, pens), gated by the tuple. Three stratifications refuse to
collapse, each tracing to a physical or custody fact:

1. **Two membership registries with different churn.** Doc-enrolled nodes vs.
   auth-enrolled devices: churn lives in auth, stability in the doc, so a
   cracked screen is not an epoch bump.
2. **Counting toward K.** Only always-on, doc-listed, non-mobile holders count
   — the campsite's three copies ride home in one car past one bear. Everyone
   is a *holder*; not everyone *counts*.
3. **Key possession bounds pen eligibility.** A pen seals snapshots and signs
   heads, which takes keys custody forbids on phones; a phone may carry every
   fact and never be eligible.

Nothing else on the old role list survives: who may write, hold, carry, serve or sync with whom is
uniform — uniform verbs, stratified nouns, with "node" and "device" kept distinct in docs and UI.

## One-sentence version

One mesh, one pen per name: anyone may add immutable, self-verifying facts and
any pocket may carry them, but per dataset exactly one human-chosen pen turns
facts into canon in a sealed pool — durability is arithmetic, authority is a
signature, freshness is whoever drove to town, and conflicts are for people.
