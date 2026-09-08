# kurji — the caretaker

> **Status: design settled 2026-09-08. Seam 1 (the corpus widens) and
> seam 2 (views stand up) built 2026-09-08; seams 3–7 not yet.** This document
> records the brainstorm that asked `docs/lanli.md`'s shelf design one
> question it had no good answer to: *who decides the shape a person's
> library renders in?* Every answer that let the librarian shape
> folders — a bespoke taxonomy, adaptive roots, commissioned tidying —
> died on the table; their lessons live in the sections below. What
> survives is a smaller, harder stance: **annotation over placement,
> fully committed.** The slepau this names is today's `media`, renamed
> for what it evolved into; the crate keeps its name until the rename
> seam. Parents: `docs/anchor.md`, `docs/lanli.md` (meaning),
> `docs/dacru.md` (the mount that renders this design).

The division of labor, restated for three parties now:

> **kurji keeps the records and hangs the exhibitions; lanli writes
> the placards; the user's hands do all the placing.**

media probed bytes and served a gallery. What it evolved into is the
custodian of *everything* — every record, every kind, the whole
corpus — and the door where a person arranges how they see it. The
name says the job: `kurji`, caretaker (and "curator" is Latin
*curare*, to care — the word for custody quietly carries the
exhibiting half).

## Three lessons, one per dead design

**The bespoke taxonomy** — lanli derives the ideal folder structure
from everything it knows and renders it as the mount root, updating
after meaningful ingestions. Died of: the rug-pull (paths change
under a living user's bookmarks, scripts, muscle memory); two authors
in one namespace (whose word wins when the model re-derives against a
hand move — fossilize or betray, pick one); empty cold start (days of
big-model work before the first `ls` shows anything). A structure
that improves itself is a house whose rooms move at night.

**Commissioned placement** — the user says "tidy my Downloads", the
librarian plans, moves wholesale, hands back a manifest with total
undo. The best of the placement designs, and still dead: it puts the
model's judgment back in the load-bearing wall. A wrong caption is
one photo missing from a view; a wrong move is a wrong house. Every
way placement is split, somebody's mental map breaks.

**The lesson both taught:** the user already built a mental map over
their things — placement is *theirs*, has been all along, and every
design that borrowed the pen felt flaky because it was. The system's
whole job is to attach safety, meaning and findability to what the
user's own hands did — never to ask them to adopt its shape, never to
reshape theirs.

## The mount contract — four doors, one rule

```
~/tale/
  .by-id/     the stable-address room (docs/dacru.md)
  hosts/      every machine's ingested reality, by its own paths
  chunks/     the notes (docs/dacru.md, the chunk room)
  kurji/      the views — this document
  <anything else at the root is the user's own tree>
```

**We made four doors; every other folder is yours.** Authorship of
any path is decided by one glance. The root's free namespace is the
old `tree/` machinery (journal, clashes, multi-device merge —
`docs/dacru.md`) mounted at the root itself; the `tree/` *door*
retires, because a person's tree doesn't live inside a named room of
somebody else's house — it *is* the house. Dropping a file anywhere
in it is ingestion; organizing it is `mv`; both are the user's own
verbs, and both teach lanli without lanli ever writing.

`hosts/` stays the honest backdoor, and its mess is **final**: no
attic promotion, no unpacking ceremony, no second-class tier waiting
to be blessed. Views see *through* the mess; the mess itself is never
homework. ("Is `research/` organized?" — the old sense of that
question retires with the pen. The new answer is a view.)

No door is promotable to the root and nothing else joins the four:
a person who wants `~/research` at hand makes a symlink — their verb,
their namespace, their call.

The old castes die with the pen: media's `curated`/`kept` tier was a
meaning claim stored as a custody fact, in the wrong service, decided
by arrival path. **"Curated" now means: in somebody's view.** Nothing
else. kurji keeps custody facts; worth lives in what people made
visible.

## The tier's two jobs — performance without castes

The tier earned its keep twice, and only one job retires:

- **The meaning job — dies into a view, lossless.** `arrival {how:
  drop | ingest, batch}` is a provenance *fact* kurji keeps; "things
  I added by hand" is a one-filter starter view that reproduces the
  old curated wing exactly. The tier was a cached answer to a
  provenance query — keep the fact, drop the cache.
- **The scheduling job — survives, keyed by demand instead.** The
  expensive things were never records (~300k rows ≈ 40 MB in memory,
  the savefile pattern's proven scale; redb behind the same API past
  ~1M; view queries over in-memory maps answer in milliseconds at
  household size). The costs are conversion CPU and cache bytes, and
  those follow **visibility**: thumbs and conversions on first
  request, cached by content hash, pre-warmed only for what a view
  actually renders or a mount faults in; the probe reaches everything
  eventually — budgeted, attention-first, lanli's look discipline
  applied to bytes; the cache dir evicts by LRU. The dead laptop's
  150k photos cost nothing until somebody opens a window onto them.

## Views — membership, layout, fence

A view is the unit of organization, and the only one:

```
view = membership   a query over everything kurji keeps
     + layout       how it renders — abstract, two renderers
     + fence        its accumulated human words
```

**Membership** is a filter over the whole corpus — kinds, dates,
people, events, labels, captions, seen text, told words: everything
lanli extracted, offered in the user's own vocabulary. Filters
**stack and compose**: `all of / any of / none of` groups, one level
of nesting (wedding AND 2024; dog OR cat; documents NONE-OF work) —
enough for every album anyone ever made, small enough to render as
three words in a UI and a flag in a grammar. The fence's drag-outs
are a built-in `none of`. Membership may include the user's real
folders *by reference*: a view can hold `quantum/` — the actual
folder from the user's tree — whole.

**Settled by seam 2's build:** an entirely blank membership (no
groups, no folders — the `timeline` starter's shape) means
*everything*; the moment anything is set, the filter groups stop
being vacuously true and answer only what they actually say, with
folders unioned on top. Without that rule a `research/`-only view
(empty groups, one folder) would be indistinguishable from "the
whole corpus, plus that folder" — the flat shape can't otherwise
tell "nothing said yet" from "folders only" apart.

**Layout** is a presentation spec, not a place: `flat | by-date |
by-person | by-kind | group-by-<label>`, plus a naming scheme.
The old facets stop being special — `by-date/` is just
`view(everything, layout: by-date)` — and the starter set ships as
exactly that: a few pre-made views (timeline, people, recent
arrivals) that are worked examples, not fixtures; delete them and
nothing breaks.

**The fence** is the view's corrections, and the reason it sharpens
forever: dropping a file in is a told that makes the filter true;
dragging one out is a negative told (exceptions matter as much as
additions); a filter a drop can't make true — a date range over an
undated file — refuses with a sentence, never silently lies. The
query is the seed; the fence is what the user grew.

### Two renderers, one spec

| | dacru (the mount) | the web UI |
|---|---|---|
| `research/` — folders by reference + strays | referenced folders render as pass-through subtrees (writes land in the real place — `.by-id/`'s trick); strays as files at the root | folder cards that open; file rows beneath |
| `wedding/` — flat, `name: datetime`, `group: by-month` | `2024_08/2024_08_01_12_01_01.jpg` — extension kept, collisions take `_2` | a photo grid with month section headers |
| drop in / drag out | `mv` in, `mv` out | drag in, drag out |
| the honesty line | the view dir's status file | one quiet line on the view's page |

Filenames derive from **immutable facts** (datetime + hash tiebreak,
extension always kept), which settles the old parked question about
rendered names: churn only bites when names derive from *mutable*
judgments (captions); fact-derived names are rsync-stable forever.

### Honesty — a view that can't lie about its edges

A silently incomplete wedding album is worse than none. Every view
carries its edge: **"212 in, 9 more look close"** — the near-misses
one confidence band out, on a pull surface (the view's page, its
status file), never a badge. **Reviewing lives in the builder and
nowhere else**: while composing or editing a view, the near-misses
sit right there — one tap in, one tap out, each a fence told. Once a
view is built it never asks, never interrupts, never counts at
anyone; the edge stays a passive line until the user next opens the
view for editing. There is no separate review room.

### Where views are born, and live

Composing a view needs live counts and the corpus's own vocabulary —
a web surface (`kurji`'s UI: inventory-first, "3 people named, 14
events guessed, 61 things that look like invoices", live preview as
filters stack). Using a view is universal: the mount renders every
view as a directory; `dacru view` lists them; a terminal-born view
(a small query grammar, later) is a seam, not a prerequisite.

Paths: `kurji/<view>/`. With exactly one view the level collapses —
`kurji/` *is* that view — and both forms always resolve, so view #2's
birth adds paths without breaking one.

One cheap bonus for the terminal: **`kurji/search/` resolves and
never lists.** `ls kurji/search/dog/` materializes a transient view
of the query `dog` — fast interactive search in the shell's own
language — but `ls kurji/` never shows `search/` and no state
outlives the readdir. Costs stay what they were (query-as-dirname
encoding, readdir latency); the trick ships when they're paid,
as a bonus, never a milestone.

**Views are the sharing unit.** "Grandma gets `family photos`" is the
household story views unlock: a view shared is a scoped, living
window — never a copy, never a folder handed over.

## What lanli is, under this design

lanli's engine survives whole — the floor, groups by provenance,
evidence (looks, reads, listens), one judgment per group, told, the
scoping invariant, every budget and cache rule (`docs/lanli.md`).
What changes is where its output lands: **lanli writes placards, not
shelves.** Its meaning — kinds, dates, people, events, labels,
captions, transcripts, `when_guess` bands — becomes the vocabulary
kurji's views filter by. The librarian still never asks, never moves,
never notifies; now it also never *shapes*.

Two additions from this settlement:

- **The device profile.** `hosts/<machine>` is already a group; its
  judgment's `what` — sharpened as children's judgments land — is the
  machine's profile ("a personal dev laptop, photos and tax paperwork,
  active 2014–2019"). Rhythm joins the evidence: mtime recency curves
  per subtree, zero-cost, the "day to day" axis no listing shows.
  Worn as the group's placard, corrected by a told, never announced.
- **The person profile.** Told facts about the *person* — how they
  want things filed, named, dated — brief every judgment, and tavla
  reads the same profile into its context, so the mouth and the
  memory are one entity to the user. lanli owns it (it is told data:
  non-regenerable, savefile-whole, author-deletable); tavla consumes.

## The watched home — churn discipline

`dacru watch ~` makes the corpus a living thing, and two guards keep
it from flooding meaning-spend (dacru's skip ladder already guards
the byte-spend at the door):

- **Evidence waits for stillness.** Every save is a new blake3; no
  look, read or listen is spent on a hash younger than `SETTLE_SECS`.
  The floor still renders new content instantly — only the meaning
  spend waits for the file to sit still.
- **Churn queues last.** A path that changed five times today is the
  desk, not the library; it goes to the back of the evidence queue
  and the front of nobody's.

## Seams — each pays alone

1. **The corpus widens — built 2026-09-08.** kurji (media) keeps
   records for everything the pool holds, not just gallery kinds; the
   `curated`/`kept` tier retires from the record — the "added by hand"
   starter view takes its meaning job (provenance is a fact),
   demand-driven conversion takes its scheduling job (thumb on
   request, pre-warm what views render, probe budgeted
   attention-first). Gate: a whole-home ingest leaves the gallery view
   identical and mints zero thumbs until a view or mount asks.
2. **Views stand up — built 2026-09-08.** membership + layout +
   starter set, read-only: the UI builder with live counts, the
   socket door dacru renders from. Gate: the wedding view and the
   research view of this document render in both surfaces from one
   definition — proven this far as one `DB::resolve_membership` behind
   both a socket and a REST handler
   (`slepau/media/src/socket.rs::the_socket_and_the_rest_door_agree_on_one_views_definition`);
   the mount surface itself is seam 4.
3. **The fence.** Drop-in/drag-out as tolds, refusals with a
   sentence, the honesty line. Gate: a drag-out survives a re-sweep;
   an undated drop into a date-range view refuses politely.
4. **The mount contract.** `tree/` door retires into the root; views
   render under `kurji/`; the single-view collapse with both forms
   resolving. Gate: a fresh mount lists exactly four doors; the
   user's root folders ride the old tree machinery unchanged.
5. **The rename.** `media` → `kurji`: routes, targets, tokens, the
   door's label — one seam, after the shape is proven under the old
   name.
6. **Profiles.** Rhythm evidence + the device profile placard; the
   person profile read by tavla. Gate: the parlor answers "which
   machine has my tax stuff" from the profile, scoped to the asker.
7. **Watch discipline.** `SETTLE_SECS` on evidence, churn-last
   ordering. Gate: a `watch ~` under a running build spends zero
   looks on build artifacts' hashes.

## Open questions — parked, not lost

- **The write-semantics table.** Which filters are invertible by a
  drop (label: yes; person: a told-name; date range: only via EXIF or
  a refusal that offers the date field)? One table, per filter kind,
  before seam 3.
- **The terminal view grammar.** `dacru view 'dogs' kind:image
  tag:dog` — how small can the grammar stay and still be worth
  having?
- **Carry cadence — the heavy desk.** The skip ladder only refuses
  the provably rebuildable; a 60 GB VM image is precious *and*
  brutal to seal on every write. A per-watched-target policy, the
  user's word only: `live` (default, settle-gated) | `at-rest` (seal
  after N quiet minutes) | `daily` (one snapshot, phone-chain style)
  | `never` (a named wall, receipted like a skip). With it: does the
  pool chunk large blobs, or is every version of a big file a
  near-full re-seal? Both answered before `watch ~` is honest on a
  dev box.
- **The projects view.** Folders-by-reference wearing placards —
  lanli's group judgment at project scale ("a rust workspace, active
  daily") — with cross-machine freshness ("which box has the newer
  checkout") folded by dedup. The device-profile machinery one level
  down; likely the starter set's fifth member on any watched dev box.
- **Sharing scope.** A shared view is scoped to the sharer's reads at
  render time — does the recipient's fence write into the sharer's
  view, their own overlay, or nothing?

