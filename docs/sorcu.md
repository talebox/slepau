# sorcu — the household stock

> **Status: plan, nothing built (swept 2026-09-26 at `c79826f0`).** No
> `slepau/sorcu`, and zarci's spine (`slepau/zarci/src/store/spine.rs`)
> has neither `Recount` nor `admit` yet — M0 is where this starts.

*This document records the design settled in the 2026-09-01 brainstorm.*
It began as "can zarci generalize to a pantry?" and ended with a shared
ledger kernel, a friction doctrine, and a name coming back from the
dead. Parents: `docs/persistence.md` (the spine; zarci's migration is
the proof this builds on), `docs/anchor.md` (receipts as a blob-anchor
customer, the inbox contract, proposals-never-actions),
`docs/lanli.md` (the librarian who reads the receipts). Companion:
`docs/ui/plan.md` (the shell this island lives in).

**On the name.** anchor.md killed a same-day `sorcu` draft with the
line "a service that would earn its keep only by holding bytes does
not get to exist." That kill stands — this sorcu is a different
service wearing the name honestly. It holds almost no bytes: receipt
photos live in kurji, extraction facts live in lanli, and its own
truth is a tiny event ledger plus a catalog. It earns its keep with
the fold, the views, the gesture door and the loop. *Sorcu* the noun —
the stock, the reserve — not sorcu the byte-warehouse. The lojban
pairing is the roster's summary: **zarci** (market) sells, **sorcu**
(reserve) keeps.

The founding maxim, stated once and enforced everywhere:

> **Record reality, gate promises.**

A human eating the food, losing the jar, or recounting the shelf is
reality — the ledger records it, always, without argument. Only a
*promise* (zarci's customer order, backed by stock and money) gets a
gate. Every inventory system that failed a household failed by
arguing with reality at the moment of entry.

## What sorcu is not — the refusals, up front

- **Never a byte-holder.** Receipt photos and product pictures land in
  kurji (`kept`, sorcu registers the claim); sorcu stores ids.
- **Never an extractor.** lanli derives line items from receipt bytes
  — a hash-cached, re-sweepable fact. sorcu reads facts and renders
  proposals; it sends no vision requests itself.
- **Not zarci, and never merged with it.** They share the ledger
  kernel (below) — code, not a service. zarci stays commercial and
  off the front door behind the isolation wall (`docs/anchor.md`);
  sorcu is a household member *on* the front door, in the shell, in
  the inbox.
- **Not a chatbot.** The recipe stream is derived data start to
  finish; SSE is a transport, not a conversation store. Nothing from
  that surface persists except the human's final gesture.
- **No setup ceremony.** There is no "add your pantry" wizard — that
  wizard is the graveyard of every inventory app. The catalog grows
  by use (three lazy moments, below) or not at all.
- **The LLM never writes the ledger.** Proposals live outside the
  spine until a human accepts; the ledger is 100% human-gestured.
  That's what keeps it trustworthy — both as truth and as the taste
  profile the recommender reads.

## The ledger kernel — `Ledger<D>`

Three layers, each strictly narrower:

| layer | who | owns |
|---|---|---|
| `common::spine` | kurji, auth, chunk, zarci, sorcu… | the container: tables, op-log, durability, seals, boot ladder |
| `Ledger<D>` | fold-shaped services only: zarci, sorcu, future domains | events-as-truth-rows, the total fold, admit, `Recount` |
| domain `D` | each consumer | vocabulary, catalog shape, folded shape, admit policy |

chunk, kurji and auth have row-shaped truth — their truth is rows, not
events, so nothing to admit against and nothing to recount. The kernel
belongs to the inventory family alone.

zarci's spine (`slepau/zarci/src/store/spine.rs`, migration step 2)
already *is* `Ledger<Commerce>` with the types inlined: an `events`
truth table (append-only, never trimmed — the op-log carries the
trimmed delta copy), a catalog table, an items/lots table, ops that
carry post-state, a fold rebuilt at boot, every commit durable at ack
time. The extraction is type substitution, and it happens when sorcu
starts — the second consumer forces the genericity, per
persistence.md's own playbook. What the domain teaches the kernel:

```rust
trait InventoryDomain {
	type CatalogEntry;  // Product ↔ PantryItem
	type EventKind;     // Order/Fulfilled ↔ Consumed/Expired
	type Folded;        // stock-by-id ↔ count | have/low/out | lots
	/// Total: never errors, clamps at zero, replays any history.
	fn fold(folded: &mut Self::Folded, event: &Event<Self::EventKind>);
	/// The door's gate: fallible, per event *kind*, runs before append.
	fn admit(folded: &Self::Folded, event: &Event<Self::EventKind>)
		-> Result<(), Refusal>;
}
```

### admit / fold — validation split from accumulation

If the fold can refuse an event, *history* can refuse to fold — a bad
historical event would leave stock empty, events intact, numbers gone,
silently. Zarci's fold is total today (`slepau/zarci/src/store/fold.rs`
clamps at zero and names the units it clamped) and this is the rule that
keeps it so. So:

- **`fold` is total.** `Consumed 5` when the fold says 3 → stock is 0,
  not an error. Boot cannot fail; a pool head's checkpoint + ops-since
  replays deterministically and always lands.
- **`admit` gates at the door**, against the current folded state,
  before the append — and per event kind, not per domain. Reality
  events (`Stocked`, `Consumed`, `Lost`, `Recount`) always admit, in
  both domains. Promise events (zarci's `Order`) gate hard: this is
  where `NotEnoughInStock` moves — out of the fold, into a
  synchronous, human refusal at checkout ("Only 1 left"), never an
  error after payment.

### Recount — the healing event, shared

An absolute assertion, not a delta: "as of now, id X = N" (or
have/low/out). The fold *replaces*; later deltas stack on top.
Properties that fall out: idempotent (a double-tap is harmless),
drift between recounts is bounded and self-erasing, and every
correction is an append — history is never edited, which is what
keeps the ledger auditable and trivially replicable. sorcu uses it as
the daily healing mechanism; zarci would use the identical event for
cycle counts and shrinkage. It is also the honest healing for a history
that drifted: one recount asserts the shelf outright, where the total
fold can only clamp at zero and name the units it could not take.

### One gesture = one batch = one commit = one ack

The spine's commit already takes a `Vec` of events and ops. The
door's unit is the *gesture*, not the event: "made this recipe" is
one commit carrying ten approximate `Consumed` events; an accepted
receipt is one commit carrying its `Stocked` batch plus lot rows; a
shelf glance's recounts ride together. The human never pays per item,
and the ack still means everything landed.

## The domain — `Household`

One dataset. Pantry, fridge, freezer and the drinks bar are
*locations* — an attribute on the catalog entry, never separate
ledgers (separate ledgers would multiply checkpoint/seal machinery to
answer questions nobody asks).

**Catalog entry** (sorcu's mutable truth, spine rows): name, location,
tracking mode, unit, par level, default shelf life, and the **GTIN
memory** — barcode → entry, learned once at first scan, remembered
forever. The mapping is truth; the extraction that surfaced it is
lanli's fact. First scan of an unknown barcode asks the human once;
every receipt after that maps automatically.

**Events** (v1 vocabulary, deliberately four): `Stocked`, `Consumed`,
`Lost` (spoiled/expired/vanished — one event, the UI labels it),
`Recount`. Lots ride the items table with expiry dates where the item
opts into lot tracking.

**Folded**, per item by tracking mode:

| mode | folded shape | default for |
|---|---|---|
| three-state | `have / low / out` | almost everything |
| counted | integer (base units by convention) | bottles, cans, freezer meat |
| lots | expiry → count | the few things that genuinely spoil on a date |

Three-state is the resolution honesty at the heart of the friction
doctrine: most items should not be counted, because gram-level
precision is a lie nobody maintains. One tap, impossible to get
wrong, survives neglect. Counts and lots are opt-in per item, later,
from the item's own page.

**Views** (all derived, all refoldable): the shelf (stock by
location), expiring-soon, below-par (the shopping list's seed), and
per-item history. Budget: human-gesture-rate events, unbounded by
design, trivial in practice — the spine, sealed checkpoint + deltas,
same as zarci.

## Accounting friction — where these systems die

The doctrine, four moves, each leaning on the event+fold shape:

1. **Resolution honesty.** Three-state by default (above). The system
   never demands precision a human wouldn't volunteer.
2. **Recount as healing, not bookkeeping.** Nobody logs the handful
   of flour and it doesn't matter — the next time you're standing at
   the open shelf anyway, one glance-and-tap corrects everything.
   The UI's job is making the correction cheaper than the guilt of
   skipping it.
3. **Consumption is inferred, batched, approximate.** "Made it" emits
   ten approximate `Consumed` events in one commit. Wrong by 20%?
   Recount heals it. Drift skipped today is a recount healed
   tomorrow.
4. **Capture at chokepoints, not moments of use.** Coming home *is*
   the capture: the shopping list you checked off is already the
   proposed `Stocked` batch — "Put away 12 items?" → one tap. The
   receipt scan is the alternative path for unplanned shopping, not a
   mandatory ritual. GTIN scan for the singles.

## The receipt lane — existing seams, no new machinery

photo → **kurji** (`kept`, sorcu claims it through the reference
registry, so GC knows) → ping → **lanli** sweeps and extracts line
items — a hash-cached fact, recomputable at inference cost, re-swept
better when models improve (lanli sends its own requests to a
configured URL; her doc's words: borrows tavla's *pattern*, not
tavla's process) → **sorcu** renders the fact as an inbox proposal →
accept = one durable commit.

A dismissed proposal costs nothing — the fact stays in lanli, and a
re-sweep can re-propose. An accepted one is the only thing that
touches the spine. This is anchor.md's proposals-never-actions
doctrine with sorcu as its second customer.

## The recipe loop — SSE, derived start to finish

sorcu's own door: an axum SSE endpoint. Context in: the fold,
expiring-soon lots, and a summary folded from event history — **the
ledger is the taste profile, for free.** What gets cooked, what
expires unconsumed (bought aspirationally, never touched), what
restocks fastest. No separate preference store, no extra accounting.
Tokens stream from the configured upstream straight to the island;
the recipe renders as it builds, each ingredient line annotating live
with have/low/out badges from the fold.

Nothing persists except the terminal gesture: **"made it"** — one
commit of approximate `Consumed` events — followed by an optional,
always-skippable reconciliation strip (just the touched items, each a
one-tap have/low/out), because that gesture is where drift is born.

Later, when it earns it: recipe retrieval rides lanli's embedding
space (anchor.md's "one embedding space" seam) instead of prompt-only.

```mermaid
flowchart TD
    A[Receipt photo / GTIN scan] --> M[kurji: bytes, kept, sorcu claims]
    M -->|ping| L[lanli: line items - hash-cached fact]
    L --> C[sorcu inbox: proposed Stocked - not in spine]
    C -->|one-tap accept| D[ledger: one commit per gesture]
    E[Shelf glance] -->|Recount batch| D
    D --> F[fold: stock + lots + expiring-soon]
    F --> G[SSE door: recipe streams, badges live]
    G -->|made it| I[batch of approximate Consumed]
    I --> D
    D -.->|drift heals| E
```

## The UI — every screen reads, every read accepts corrections

sorcu is a front-door member: an island in the shell (next hue fan
slot), the inbox, `Resolve` for receipt photos, the standard socket
pattern (commit → resource ping → views re-request). The design
center, stated once:

> **The view is the form.** Displaying stock and correcting stock are
> the same surface; forms exist only in the inbox, and even there the
> primary path is accept-all.

- **The shelf** — the main screen, built for the ten seconds you're
  standing at the open fridge with one hand free. Stock by location;
  every row is an editable assertion. Three-state items: one big tap
  target cycling have → low → out, colored by the status tones
  (`--tone-ok/warn/bad` — they exist for exactly this and never
  rotate with the hue). Counted items: inline stepper — typing a
  number is a `Recount`, +/− are deltas. Optimistic overlay, pending
  until the ack, like the client cache taught.
- **Expiring-soon** — badge on the island icon, strip at the top of
  the shelf. "Used it / tossed it" is one tap (`Consumed`/`Lost`).
- **The shopping list** — below-par + everything marked out + free
  text. At the store it's a checklist; at home it's the proposed
  `Stocked` batch — one tap puts it all away.
- **The inbox card** (one per receipt): mapped lines with quantities,
  **accept-all as the primary button** — the 90% case is one tap.
  Unknown GTINs highlighted inline with a 5-second create (name +
  location + tracking mode) — the *only* moment sorcu ever asks a
  human to define anything. Odd lines edit inline or swipe away. The
  receipt photo renders via `Resolve` for when a line looks wrong.
- **Catalog grows by use** — entries are born at exactly three
  moments: first GTIN scan, free-text list add, unknown receipt line.
  Aggressive defaults (three-state, location guessed from siblings);
  refinement is opt-in, per item, later.
- **Item history** — the trust page: an item's slice of the ledger as
  a timeline ("stocked ×2 · recount → low · consumed (paella)").
  Nearly free (a filter over events), and it's what makes people
  trust the numbers enough to keep gesturing. Per-item settings live
  here.
- **zarci's one line from all this**: `admit` surfaces at checkout as
  "Only 1 left" *before* payment — the gate's entire user-facing
  footprint.

## Many phones, one fridge

The dataset stays single-writer (sorcu's process; the doc's classes
hold). Gestures from several phones arrive over the socket and
serialize at the door; offline gestures ride the client outbox
pattern (`docs/offline.md` — provisional journals, cleared on durable
ack) and land late. Late `Consumed`/`Stocked` deltas fold fine in any
interleaving; late `Recount`s are absolute assertions about one
physical fridge, so last-write-wins is not a compromise — the later
glance saw the truer shelf. No CRDT, no ceremony.

## Milestones — each pays alone

1. **M0 — recount + admit/fold in zarci.** Small, self-contained,
   lands the recount that heals drift and the door's per-kind gate,
   the first shared brick while the spine work is fresh.
2. **M1 — sorcu scaffolded, `Ledger<D>` extracted.** The kernel moves
   out of zarci's spine module; zarci refits as `Ledger<Commerce>`;
   sorcu boots as `Ledger<Household>` with an empty catalog. Routing,
   island slot, hue.
3. **M2 — the MVP.** Catalog + the four events, the shelf, three-state
   tracking, shopping list with the coming-home batch, item history.
   Usable — and useful — with zero inference anywhere.
4. **M3 — the receipt lane.** The kurji claim, lanli's extraction fact,
   the inbox card, GTIN memory.
5. **M4 — the recipe loop.** SSE door, live badges, "made it",
   the reconciliation strip.
6. **M5 — retrieval, if earned.** lanli embeddings for "what can I
   make"; taste summaries fold from history.

A useful corollary, lanli-style: **a sorcu with no model configured
is still useful.** M2 stands alone — the shelf, the list and the
history need no LLM, no lanli, no receipts. The semantic tiers are
additive, never load-bearing.

## Gotchas (keep current)

- **The kernel is code, not a service.** If a third domain shows up
  (workshop consumables, the medicine cabinet), it's a new `D` on the
  same crate — never a mode flag on sorcu, and never a merge with
  zarci.
- **Truth rows vs op-log, again.** Events are state-table rows,
  never trimmed; the op-log's `EventPush` copies trim behind
  checkpoints like every tenant. Don't let a future reader "dedupe"
  those — the redundancy is the design.
- **Proposals are derived.** Inbox cards rebuild from lanli's facts;
  losing them loses nothing. Only accepted gestures are truth.
- **GTIN memory is truth, extraction is fact.** The mapping rides
  sorcu's spine; the line items ride lanli. Keep the line sharp.
- **Recounts don't need locks.** Absolute assertions about one
  physical shelf; last-write-wins is correct, not lazy.
