# lanli — the librarian

> **Status: seams 2, 3, 4, 7, 8 and 9 built 2026-09-08, seams 10 and 11
> on 2026-09-09; the render layer (seams 1, 5, 6) superseded the same
> day by `docs/kurji.md` — swept 2026-09-26 at `c79826f0`.** The engine
> below (the floor, groups, evidence, judgment, told, the budgets and
> caches) stands; what changed is where its output lands: shelves as
> lanli-shaped organization never ship — kurji's user-made views take
> that job — *lanli writes placards, not shelves* — and the mount
> contract shrinks to four doors. The judgment now describes
> (`describe_group`, seam 2), the inbox is gone whole (seam 4: no
> `/proposals*`, no receipts, no cards tool), and `told` gained
> structure (seam 3: `POST /correct`, `POST /resolve`, `b3s | group`
> corrections — `docs/lanli.md` §Corrections, below). Read `docs/kurji.md`
> first for the render layer, the mount contract, views, profiles and
> the watch discipline; read on here for the engine. The code today is
> `slepau/lanli/src/{sweep,groups,judge,pass,near,look,hear,
> told,resolve,search,about,when,arrivals,profile,rhythm,relay}.rs` plus
> `db/` (facts, grouping, human, render, cache, vectors, b3, data,
> fold, spine, union — the savefile ladder folded away 2026-09-11);
> the floor rules, the near-dup ladder, the vector sidecar and the
> judgment-cache discipline moved out to `smuni/` (`docs/smuni.md`);
> port 4009, `node = true`, front-routed (`config/routes.toml`); gated
> by `slepau/talebox/tests/it/{lanli,mount_facets}.rs` (the `filing`
> suite retired with the inbox, seam 4). This document is the design
> settled on 2026-09-06, after asking the 2026-09-05 card design one
> question it had no good answer to: *what happens when a whole home
> directory arrives?* That design — cards, accepts, receipts, trust —
> lives in git history; its lessons live in the two sections below.
> Companions: `docs/faces.md`, `docs/anchor.md`, `docs/dacru.md`,
> `docs/kurji.md`, `docs/smuni.md` (the deterministic core and the
> built-in embedder, extracted as a crate — seams 1–4 built
> 2026-09-09, lanli importing it throughout). What is built, seam by
> seam, and which defects survive the reshape: the seam list below.

The anchor plan (`docs/anchor.md`) ends with a corpus that is safe,
deduped and mounted — and still a mess. lanli is the funnel's owner:
the service that makes the library *feel* organized, on household
hardware, zero landlord. Parents: `docs/anchor.md` (the funnel, the
doctrine), `docs/talebox_plan.md` §lanli (derivable annotations,
relaxed pool policy, the wire's first fanout customer). Companion:
`docs/dacru.md` (the mount that renders lanli's output as folders).

The founding division of labor, stated once and enforced everywhere:

> **kurji states facts about bytes; lanli derives meaning from facts.**

kurji probes MIME, dimensions, codecs and EXIF for its records — it
holds the bytes, so it reads the bytes. lanli never holds a byte. It
reads facts through views, gathers evidence, judges, and serves the
result back as annotations and shelves. Anything lanli derives is
recomputable at inference cost; the one thing it holds that nobody can
re-derive is what people *told* it.

This revision adds the sentence the first two designs were missing.
It is the anchor's own doctrine — *"everything you see is a rendered
view; only the graph is real"* — finally applied to lanli's output:

> **The librarian never asks, never moves, never notifies.
> It maintains views.**

And the interiors taxonomy (`docs/ui/interiors.md`) already said where
it lives: lanli has *no door of its own*. That was a parenthesis; it
is now doctrine. The librarian is not a room — it is a quality of
every other room. You never visit it. You visit the warehouse, the
studio, the parlor, the drawer, and each is smarter than it should be.

## Two lessons, one per design

### Tiers: gates on kinds are rules-in-code pretending to be judgment

The first librarian (2026-08-29) was a stack of tiers by kind of thing
— a look per image, a listing judgment per directory, a batch question
per undated pile — each with its own gates, prompt, cache key and
budget. Watched on a real library, the gates did the wrong work: an
unrelated 33-file pile became one "batch of photos", documents were
never judged (no host spot), videos never seen, and the model never
saw the one thing that sorts a pile — the pile as a whole. The lesson,
kept: **few gates about what is true, one good judgment with the whole
context, and the group — what arrived together — is the unit of
judgment.** That part of the second design survives whole.

### Cards: permission machinery is homework

The second librarian (2026-09-05) judged groups — right — and spoke
in cards: `file | ask | leave | tuck`, each a decision for a person to
approve, dismiss or answer, behind a home strip that counted what the
librarian wanted. Asked *"what happens when a home directory
arrives?"*, the design answered, and the answer was damning:
thousands of directories become groups; the guard meant to stop a
silent root-`leave` turns the cheapest verdict into yes/no cards at
exactly the depths an ingest produces most; live directories re-judge
as they fill, so cards churn and re-key under a half-typed answer; and
the strip totals it all into "the librarian wants to file 48,213
files" — a number nobody can act on.

The deeper fault was not the flood. It was the premise:

- **The person with two hundred thousand loose files is not someone
  who lacked a tool.** Folders existed; they had years. They didn't
  organize because they didn't want to — and the librarian answered
  by inventing a politer way to make them. Every card is the same
  homework, redirected, with a badge.
- **The whole card apparatus was permission machinery.** Accept,
  dismiss, undo seqs, trust counters, the root-leave guard, receipts
  — all of it existed because `file` *moved things* in the canonical
  tree. Placement made wrongness expensive; expense demanded consent;
  consent demanded questions. Organization-as-placement was the
  inherited filing-cabinet ontology, and everything iffy followed
  from it.
- **The design's own tell:** dated photos existed twice. `by-date/`
  the facet rendered them for free — deterministic, no model, no
  consent — while `derive()` also minted proposals to move the same
  photos into `tree/photos/2019/07/`, with cards, ops, journal seqs,
  trust graduation and undo. The same organization, once free and
  once behind an entire consent economy.
- **Placement freezes; views re-render.** A placed file records the
  judgment of the day it moved; a smarter model next year cannot
  re-move a corpus. A view re-renders — retroactively, everywhere,
  free.
- The anchor's guarding sentence (`docs/anchor.md`) already ruled on
  this: *an inbox item must be answerable; merely informational
  belongs to vreji's story.* A skippable question about files someone
  chose not to sort is homework wearing an inbox's clothes.

The products that got this right all made the same move — annotation
over placement, and ignorance rendered humbly instead of asked about.
Labels beat folders; the photo library that never asks is the one
people call magic. This design makes that move.

## The stance — four principles

1. **Annotate, never relocate.** Everything lanli produces is
   metadata; every organization a person sees is a *render* of
   metadata. `tree/` is one hundred percent human: the librarian
   reads it as its strongest signal and never writes it. The
   `lanli:file` cap is withdrawn — the read-everything service holds
   no pen, which is also a custody win.
2. **Wrong is cheap by construction.** A bad judgment is a weird
   shelf, not a lost file. The next render fixes it; a better model
   re-renders everything it ever judged. No undo story, no trust
   ramp — those solved problems placement created.
3. **Unknown is a shelf, not a question.** Every file always has an
   arrival, a kind, a source and an owner — a deterministic floor
   that costs zero calls and is already most of "organized". The
   model only ever improves on the floor; ignorance renders as
   humble presentation (`around-1999/`), correctable in place, or
   never, and never is fine.
4. **Pull, never push.** Corrections happen at the point of
   encounter — you fix the polaroids' date when you are looking at
   the polaroids. For the rainy day there is the sorting table,
   where everything is pre-chewed into one-tap confirms. The parlor
   (tavla) is the one place in the system where questions live, and
   there the *human* asks them.

## What lanli is not — the refusals, up front

- **Never a byte-mover.** No blob downloads, no proxying bytes.
  Shelf rows carry a media id; the consumer fetches from kurji.
- **Never asks first.** No question cards, no inbox, no badge, no
  count of wants anywhere. A question mark is worn by a shelf
  (`around-1999/`), answered whenever a person happens to care.
- **Never writes.** Not the tree, not a date, not anyone's dataset:
  lanli holds zero write capabilities. A correction that changes a
  fact (a date) is run by the *client as the person* — the page or
  dacru PATCHes kurji with the person's own token, so provenance
  stays honest. lanli only remembers the word.
- **Never invents a date.** A model's guess is a `when_guess` with a
  confidence, rendered as an approximate shelf, never a value
  written anywhere. Only a person's word, EXIF, or a name dates a
  thing. A model *will* read `IMG_2019.jpg` as 2019; that is a
  guess wearing its question mark, not a fact.
- **Never hides.** The system shelf drops out of the default lenses,
  never out of search or the mount. Everything the librarian looked
  at stays findable, whatever it decided.
- **Never resurfaces unbidden.** No "on this day", no memories push.
  Rediscovery, if it ever exists, is a shelf you visit.
- **Never notifies.** At most one settle line on the home screen per
  arrival, then silence. Zero bubbles: the librarian's row in
  `docs/notifications.md` is withdrawn.
- **Not the inference gateway.** lanli sends its own requests to
  configured URLs (the landlord clause: a per-household choice,
  watched through the vreji meter).

The old corollary is now the foundation: **a lanli with no model
configured is still useful** — the floor is deterministic, and the
models are an enhancement layer, never load-bearing for correctness.
Model down: the floor stands. Model flaky: floor plus partial
shelves. Model upgraded: everything re-renders better.

## The six layers

```
floor      what is always true      — arrival, kind, dates, dedup; zero calls
groups     what arrived together    — the unit of judgment, never of conversation
evidence   what is known about one  — gathered, cached, never judged
judgment   one prompt, one tool     — per group; describes, never wants
shelves    what a person sees       — renders: idempotent, regenerable, scoped
memory     what a person said       — the floor nothing falls through
```

### 1. The floor — deterministic, instant, most of "organized"

Before any model runs: the timeline from EXIF/name/told dates,
`by-kind/`, dedup already folding the second laptop, provenance
(which machine, which path, which drop, which day), and every hand
placement in `tree/`. The anchor's own milestone said it: *zero LLM
tokens spent; most of "organized" already true.* Every layer above
only sharpens this; nothing above may break it.

### 2. Groups — the unit of judgment

Unchanged from the card design except in one word: groups are the
unit of *judgment*, and no longer the unit of *conversation* — a
person never meets one. Every content belongs to one group by
**provenance**:

| provenance | key | how it is known |
|---|---|---|
| a drop | `drop_<ts>_<rand>` | the web mints one per `post_many` and stamps every file (`X-Batch`); kurji keeps it as `arrival {how: drop, batch}` |
| an ingested directory | `hosts/<machine>/<path>` | dacru's ingest, the spot's parent |
| a clock chain | `chain/<owners>/<first created>` | records that predate the stamp: one cohort's drops whose `created` sit within `GROUP_GAP_SECS` (about a minute); and, stamped, one cohort's one-file drops within `SINGLE_GAP_SECS` (hours — a phone's auto-upload is one group a day, not a big call each). `<owners>` is the whole owner set, sorted and joined with `+` — a separator no username can carry — so one person's chain still keys on their bare name, and two cohorts can never derive the same id |
| a single | `one/<b3>` | a file with no company |

The rules hold as before: no minimum size, no kind filter; groups
nest (a judgment on the parent is context for the child; a drop is a
directory without a path); identity is the provenance key, derived
every sweep, never persisted; a group's owners are its members'
owners united.

A chain's key is a fact about the corpus rather than about the group,
and both halves move: an older record syncing in later takes `<first
created>` back, and a co-owner's file joining takes `<owners>` from
`anna` to `anna+bob`. So a chain re-keys, and re-keying must not be a
forgetting — the judgment and the people's answers follow the members
onto the group now holding most of them (`DB::regroup`), rather than
staying behind on an id nothing derives any more. The judgment's move is
box-local (a re-judgment is a cache, re-derived on demand); a person's
word is written down — the row committed again as its own `ToldSet`, in
the stream of the person who said it — so the next boot reads it back
and the union lane carries it to the other boxes. An ingest run is stamped (`ingest_<ts>_<rand>`, dacru
ask #1, landed) — the directory stays the judgment unit, and the run
is the **arrival**: the thing the settle line and the arrivals shelf
speak about.

### 3. Evidence — gathered, not judged

Unchanged: looks (captions for images, posters for video, first
pages for PDFs), reads (text heads), listens (speech to text),
`phash` for near-dups, faces when the sidecar is present. All cached
by content hash, all budgeted, priority by cheap signals, nothing
excluded — the look must eventually reach every image, because
search is the escape hatch of last resort. Every token the small
model spends here becomes **search capital**: cached by blake3, it
transfers across machines, hosts trees and renames for free, and it
never expires.

### 4. Judgment — one prompt, one tool, per group

The big model judges groups; groups are few where files are many.
One request per group, one tool call back, cached under
blake3(`JUDGE_VERSION` ‖ canonical input), standing across version
bumps (`PREVIOUS_VERSIONS`). The prompt carries the same summary as
before — the group line, parent's description, told words, the
member listing to `LISTING_CAP` — plus, since
`JUDGE_VERSION` v4 (`docs/kurji.md`'s profiles, seam 6, built
2026-09-08), a `profile:` line per distinct thing an owning person has
said about themselves and a `rhythm:` line, the group's own free mtime
evidence (`crate::rhythm`); both are evidence, never an instruction,
same as `told:`. Since v5 (2026-09-10) the member listing is numbered
and a part claims `rows` off it instead of echoing filenames, and the
reply is capped (`REPLY_MAX_TOKENS`): one description costs hundreds
of tokens, not thousands — what a household box at single-digit tok/s
can answer inside the request clock at all.

**Out** — the one tool, `describe_group`, `tool_choice: required`.
It *describes*; it wants nothing:

```
what:         one sentence — "a format test corpus", "polaroid scans of one trip"
shelf:        keep | tuck | system   — where the pile sits relative to the lenses
label:        a topic fragment, optional — "finances/taxes", "trips/lake"
event:        a name when the pile is one occasion, optional
when_guess:   YYYY | YYYYs + confidence — renders as around-<era>, never applied
parts:        this is several things: [{rows, shelf, label?, event?}] — one
              level; a part claims the listing's numbered rows (4, or
              [7, 31] inclusive), stored resolved to names; a row no part
              claims stays covered by the description above
confidence, reason
```

The old verdicts map onto it, which is why seam 2 costs zero new
calls once a group is fresh: `leave` → `system`, `tuck` → `tuck`,
`file`'s label → `label`, `ask` → a low confidence and a `when_guess`
rendered approximate, `split` → `parts`, flags → `worth_a_look`
(itself retired at v5, below). A
group already judged under the old verdict shape keeps standing on
that answer until the re-judgment rule fires — `JUDGE_VERSION` bumped,
`PREVIOUS_VERSIONS` names the one it stood on — so the migration
itself spent nothing either.

- **`system`** — build output, caches, fixtures, app internals: the
  pile drops out of the default lenses, covers its subtree, and its
  children are still looked at, at low priority — the wedding JPEG in
  a left `tmp/` still gets its look and still answers search.
  **The root-leave guard is retired**: it existed because `leave`
  silently unfiled a machine, and nothing files now, so nothing can
  unfile. A `system` near a machine's root is visible on the shelf,
  explained by its note, and one correction reverses it.
- **`tuck`** — screenshots, memes, receipts: findable, off the
  timeline and out of the default gallery lens.
- **`when_guess`** — the pile renders on an approximate shelf
  (`around-1999/`), in the timeline as a marked band at that era.
  Approximation is worn in the name, which is what keeps a wrong
  guess feeling like modesty instead of a lie.
- **`worth_a_look` — retired at v5.** It was a highlight list nothing
  ever read: no facet, no view, no door consumed it, so every reply
  paid tokens for a field that landed nowhere. Dropped from the tool;
  the highlight idea returns as its own seam if a view ever wants one.

**Judgments are re-asked by rule, not by every new file** — the rule
survives unchanged: a standing judgment covers new members until
membership grows by ten files or a fifth, a person told something
about it, evidence lands that the judgment never saw, or members are
renamed. A nudge steps around the rule and re-reads the group as it
stands; the cache is by input, so an unchanged group answers free.

### 5. Shelves — organization renders as directories

> **Superseded (2026-09-08, `docs/kurji.md`):** shelves as a set of
> lanli-shaped renders retire. Organization is kurji's user-made
> views (membership + layout + fence); lanli's meaning is the
> vocabulary they filter by; the old facets survive as layout
> presets and starter views. The properties below (idempotent,
> regenerable, scoped, self-explaining) carry over to views intact —
> they were the load-bearing part.

The facet doctrine, promoted from sideshow to the product:
*organization renders as directories without ever being
directories.* Shelves are derived, read-mostly, regenerable views
over `facts` + `judgments` + `told` — never rows in kurji's tree,
never a write into anyone's dataset.

| shelf | fed by | notes |
|---|---|---|
| `by-date/` + the timeline | floor (EXIF, names, told) | free, day one |
| `around-<era>/` | `when_guess` | the approximate band; dissolves into `by-date/` when a person dates it |
| `by-kind/` | floor | free, day one |
| `by-topic/` | labels + corrections + hand moves | the vocabulary emerges from people (open question, still) |
| `events/` | `event` names | "Lake trip — summer 1999?"; a name and a contact sheet, like an album nobody made |
| `by-person/` | faces + told names | `docs/faces.md`; pull-only naming |
| `arrivals/` | provenance | what came in, by arrival: the settle line's data, "what did I add Tuesday" |
| `system/` | `shelf: system` | out of the lenses, never out of search; absorbs the old `GET /left` |
| `tucked/` | `shelf: tuck` | keeps its `by-kind/tucked/` render |
| `dups/` | `phash` clusters | one row per cluster, folded in `by-date/` |
| `worth-a-look/` | `worth_a_look` | highlights, not questions |

Properties, each load-bearing:

- **Idempotent.** A render is a pure function of the datasets; there
  is no per-card state to churn or re-key. The card design's
  vanishing-under-your-answer bug class is unrepresentable.
- **Regenerable and proven so:** dropping the savefile and
  re-sweeping rebuilds identical shelves.
- **Scoped at query time** to what the asker's token can read — the
  scoping invariant, unchanged. It reaches all the way down, not
  just to which rows come back:
  - **A fold is counted the way the asker can see it.** Two files
    only ever fold when they share an owner, so a near-dup
    component is cut back to one owner-closed group per owner
    before it leaves the ladder. The cuts overlap: a file several
    people own sits in each of theirs, and no cut is dropped for
    being contained in another — collapsing them is precisely how
    a person ends up folded under a representative they cannot
    see. The cut someone is shown is their own, the one holding
    most of what they hold, so `dup_count` is exactly what their
    `dups/<cluster>/` listing holds, and the cluster's name derives
    off a file of theirs, never a fragment of a housemate's.
  - **A cut is named `<stem>_<quint>`** off its own hash-smallest
    member — the pile reads like the files in it, and the same
    corpus names the same cuts on every machine that holds it. That
    name is **not stable across sweeps**: a smaller hash arriving,
    leaving or being renamed renames the facet. Accepted, not
    overlooked. The churn is bounded to content the cut's own owner
    holds, no cluster name is written down anywhere (clusters never
    ride the savefile; a `dups/<cluster>/` path is resolved fresh
    on every read), so the cost is a facet URL's stability — and
    the alternative, a bare `dup_<quint>`, would cost every person
    a readable name in their own URL forever to buy back a link
    nobody bookmarks.
  - **A caption is lent downhill only, and only by a near-dup.** A
    cluster's representative lends its look to a member only where
    its owners cover the member's *and* its own `phash` sits within
    `HAMMING_BITS` of the member's — the ladder's own budget, checked
    at the borrow: a cut is a chain, and the loan must not reach
    through it. The nearest eligible cut wins. Refused, the member
    pays for a look of its own rather than sitting captionless or
    wearing a stranger's.
  - **A headline is what its own cells add up to.** `date/` counts
    the rows the timeline actually stands: a burst of twelve is one
    row there and one in the count.
  - **An arrival is your own arrival.** For records that predate
    the batch stamps, `GET /arrivals` answers the asker's own chain
    — so a file two people own is one row on each of their lists
    rather than two rows on both, and no housemate's name rides an
    arrival's id.
  - **An aggregate is an answer like any other.** `GET /devices`'
    rhythm is the asker's own years — one shared folder must not
    hand them the shape of a housemate's decade — and `POST
    /colours`' folder hue is the mean of their own members. A
    machine's *placard* is not scoped: it is the household's own
    account of what the box is for, and it is the sentence that door
    exists to carry.
- **One named exception: `GET /stats` and the socket's `status` are
  household-wide.** Table sizes, the last sweep's account, what the
  pass is spending on — logged-in, like kurji's. They say how much
  there is and how far the box has got, never whose and never what.
  Every door that names content is scoped.
- **Every shelf explains itself.** A shelf head carries `{what, why,
  confidence, judged}` — the ⓘ in the island, the `.librarian` note
  in the mount. Transparency is how a librarian that never asks
  earns trust: inspectable, not chatty.
- Leaves are contents, not entries (one photo on three laptops is
  one row); bytes come from kurji.

The doors keep their names for now (`facets`, `facets/date/2019/07`
over the socket; `/search`, `/about`, `/told`, `/when` over HTTP).
New: `GET /arrivals` (built, seam 7 — the last arrivals: `{when,
source, files, dated, reading: n_of_m, settled}`), `GET /table` (the
sorting table's ordering, superseded — see seam 5), `POST /correct`
(below). `POST /guesses` (built, a carried finding alongside seam 8):
`{b3s}` → `{b3: when_guess}`, `/about`'s `when_guess` field answered in
bulk so the web can band a whole page of thumbnails by era without one
request per thumbnail — scoped exactly like `/about`, never a model
call. `GET /left` folded into the system shelf's job (a shelf, not a
door, once kurji renders it); the `/proposals*` doors retired whole at
seam 4 — built, gone, no successor door. Renames (`facets` →
`shelves`) are a seam, not a prerequisite.

### 6. Memory — the floor nothing falls through

One table now. **A correction is a told with structure; a hand move
is a told authored by the tree:**

```
told: ToldId → { b3s | group, text?, date?, label?, person?,
                 event?, shelf?, hand?: path, by, when }
```

- **Told** stays the one dataset nobody can re-derive, sealed with
  the savefile whole; scoped to what you own; `DELETE /told/{id}`
  (the author only) takes a word back and the next render forgets it.
  It is a table, and it reads like one: `GET /told` with no `b3`
  answers **your own words, newest first** (author-scoped, like the
  delete it makes discoverable — without it nothing can show a person
  what they said, nor learn the id that delete wants), while `GET
  /told?b3=` stays the per-content lookup. Fixed 2026-09-08: the bare
  listing used to answer `[]` for its own author.
- **A hand move is the strongest word.** A person's move into
  `tree/<path>` is remembered against the file's group as `filed by
  hand → <path>` and rides into the next judgment — a `Downloads/`
  whose owner keeps dragging PDFs into `home/bills/` is judged with
  that in the prompt. The tree itself is the taxonomy.
- **What died:** the answers state machine (open/accepted/dismissed/
  undone/done), trust counters, `GET /trust`, graduation. Old answer
  *texts* fold into told; the states drop — a dismissal loses its
  object when nothing is proposed.
- **Search** ranks over everything evidence and memory hold — name,
  caption, tags, seen text, told text, labels — scoped to the asker.
  A hit in what a person said outranks a hit in a name. `GET
  /search?q=` and `GET /about?b3=` remain the escape hatch of last
  resort — and the chrome's overlay asks this door first now (kurji's
  source, `web/apps/kurji/store.js`): the ids it names ride on to
  kurji's paged view, which unions them into the page.

## Corrections — every room, its own verbs

> **Built 2026-09-08 (seam 3).** `POST /correct`, the reader behind it
> (reused, not forked, from `/when`), `DELETE /told/{id}` taking a
> structured correction back whole, and `POST /resolve` — the door
> kurji's views ask meaning through — all live in `slepau/lanli/src/
> {told,ends,resolve}.rs`. The island's own fields and the mount's verb
> matrix below are still design, not code — kurji's fence (its own
> seam 3) is the drop-in/drag-out surface that will call this door.

The reader survives whole: `POST /when` turns a sentence into
`{date, place, note}` — the page's own parser first, the big model
only when it finds nothing. On top of it, one correction door:

```
POST /correct { b3s | group, text, label? }  → told with structure
```

`label` is the topic named outright by a caller that already knows it
— kurji's drop-in into a label view (`docs/kurji.md`'s "a label is
**always invertible**") — and it wins over anything the reader pulls
out of the sentence. It matters most on a box with **no model at
all**: the reader is the only other way a `label` ever gets set, so
without this field a drop-in wrote words that `POST /resolve
{label}` could never find again. (Built 2026-09-08; the field used to
be accepted and silently dropped.) `person` still has no such path —
`docs/faces.md`'s naming is its own seam — and `event` has no told
field at all; both stay honestly empty, by name, not by accident.

A `group` targets a whole pile at once — the 27-scan gate: name the
band, not each scan; resolved against the live groups at read time, so
a pile that grows after the word still carries it. **And a word
reaches the members its author owns.** A pile belongs to everyone with
a file in it, so a folder on a shared machine holds housemates'
content — a correction is a person's word about their own things, not
a label stuck on the pile for the whole house. The fence is the same
wherever the word is read back afterwards: `/about`, the facet leaf,
`/resolve`, `/search`, the shelf walk, and the evidence a record's
vector is composed from, so no two of them can disagree. Hashes named
outright need no narrowing — a person can only ever name what they
own. The reply carries
`members`: the b3s and media ids it covers right now. The client
applies what changes facts: a date lands through kurji's `taken` door
at told confidence, **run by the client as the person** — the page or
dacru, the person's token, provenance honest, one PATCH per member in
`members`. lanli remembers the word and the next render agrees with it
— `about()`'s `when_guess` drops out the instant a told date covers a
content, before any sweep, and comes back the moment the told is taken
back. A correction can only ever assert what a person could truthfully
say: `Told`'s shape has no field for a fact kurji owns (kind, arrival),
only a date, a label, a name or the words themselves — the
write-semantics table's non-tellable rows never reach this door at all,
by construction, not by a refusal branch.

`POST /resolve` (`docs/kurji.md`'s view contract) answers a view's
meaning filters — `label`, `person`, `event`, `text`, `shelf` — from
the index and `told` alone, scoped like `/search`, never a model call.
Filters in one request AND together; an `any_of` group asks once per
filter and unions the answers itself. Answers media ids (`Facts::media`),
matching kurji's own `CursorQuery::ids` carve-out.

**All five resolve from the told as well as the index — `label`,
`person`, `event` and `text` since 2026-09-08, `shelf` since
2026-09-09.** `POST /correct` takes `label`, `person`, `event` and
`shelf` structured, `DB::correct` writes each to its own `Told` field, and
`person`/`event` union the told with the judgment's facets exactly as
`label` does. Before that, `person` was honestly empty and `Told` had no
`event` field at all — which meant a Person or Event drop-in into a view
joined that view's fence and nothing else in the house ever agreed with
it: `/resolve` couldn't find it, `/search` couldn't, no second view
could. The one thing a fence drop must never be is invisible to every
room but the one it happened in.

Naming a face from a photo is still its own seam (`docs/faces.md`) —
this is the correction path, not the recogniser.

**Built 2026-09-22 — the island's own tell takes the door it can.**
The Inspector's "Add a word" field used to post `/told` for every
sentence, while the same sentence dropped into a person or label view
went through kurji's fence to `/correct {label|person|event}`
(`slepau/kurji/src/db/views.rs`) — so one act left two kinds of memory:
"Rosa is in this one", typed, was searchable text `/resolve {person}`
could never find, and dropped it was a mark every room agreed with
(`docs/ui/audit_librarian.md`, L5; the fence paragraph in
`docs/kurji.md` is the other half of this). The field now posts
`/correct`, as the person, for the fields the sentence **plainly
names** — and only those the box already knows: `web/apps/kurji/tell.js`
reads the vocabulary off the snapshot's marks (`GET /lanli/marks`,
floored at the widest detent), the words the rail's strips offer and
`/resolve` answers for — a superset of the builder's inventory, which
is counted at the facet floor. Typing a name and dropping a file into
that name's view therefore leave the same memory; a sentence naming
nothing the box holds stays a plain `/told` — a note search still
finds, which is where most typed sentences land, and the field says
which of the two it will be before Send (`tell_hint`). It never invents
a word to make a mark of:

- a word the box knows under two kinds (a label "lake" and an event
  "lake") is left alone — the sentence can't say which one was meant;
- two words of one kind the box knows ("Rosa and Ana" as two known
  people) name one field and two people, so neither is sent — a name it
  doesn't know never blocks the one it does;
- a negated word ("Rosa isn't in this one") is not a name;
- a word that only contains a known one ("Rosario", "Rosa-Maria") is
  not that word.

The reader is never called for a structured tell — a caller that
names the fields outright has nothing left for it to sharpen
(`land_then_read`, `slepau/lanli/src/ends.rs`) — so a word the box
knows costs no model call, and the date offer is untouched: the page
still parses the when, offers it, and PATCHes kurji's `taken` as the
person.

**In the island:** the shelf head's one field (a date, a place, a
word); the Inspector's tell-the-librarian field (built — `/correct`
for a name the box already knows, a `/told` note otherwise,
`web/apps/kurji/tell.js`); the date field on the stage (built). You fix
the thing where you met it.

**In the mount** — the part the card design had nothing for, and now
superseded in turn by `docs/kurji.md`'s mount contract (seam 6): the
shelf directories a person would `mv` onto below never render (seam 1
is superseded too), so this table is the shape the idea takes, not a
door that exists. A person who lives in a terminal would get the
corrections in the language they already speak (dacru asks #2–#4):

| she does | the librarian hears |
|---|---|
| `mv around-1999/* by-date/1999/07/` | a told date — the scans join the timeline everywhere |
| `mv by-topic/misc/lease.pdf by-topic/finances/` | a label correction, remembered for the next lease |
| `mv by-person/_unknown_3 by-person/rosa` | forty faces named in one rename |
| organizes `tree/` by hand | the strongest word there is |
| `cat <shelf>/.librarian` | `{what, why, confidence}` — the shelf explains itself |
| `getfattr` / file-manager panel | `user.talebox.caption`, tags, told words as xattrs |
| anything destructive in a shelf | `EPERM`, with a sentence — shelves render, they don't own |

The verb matrix starts tiny — date, topic, person — and mirrors the
web's affordances exactly: dacru's discipline rule ("only views the
app could also render") extended to writes — *only verbs the app
also has.* Nobody is taught this; it is what `mv` already means.

## The sorting table

The filing room reborn as a pull surface. Not an inbox: nothing
counts it, nothing badges it, nothing on the home screen says it is
waiting — because nothing is. It is the room for the rainy day when
a person *feels like* tidying, and everything in it is pre-chewed:

- ordered by what a confirmation would improve most — the biggest
  approximate bands first, unnamed people clusters, unlabeled piles
  the person opens often;
- each pile is the shelf head plus its contact sheet plus the one
  field — a date, a name, a word — one tap or one sentence each;
- powered by `GET /table`, which is only an ordering over shelves.

Answering nothing forever is a valid life. The table exists so that
the moment of motivation, when it comes, lands on prepared ground.

## The wire — hearing, attention, settling

lanli holds a websocket to kurji's `/stream` as a client (its
service token), reacts to resource pings by re-requesting affected
views, and runs a periodic sweep besides — chunk's reconciler shape:
debounce a burst into one pass, retry on failure, let the sweep
catch what a lagged subscription dropped. Cross-node fanout waits
for the wire's chapter and changes nothing here.

**Attention is the scheduler.** The nudge door (`nudge {path | b3}`,
fire-and-forget) stays, and is the engine of the whole seamless
feel: the kurji island nudges on a directory open, dacru's facet
room on `readdir`, the stage on show. Whatever a person looks at is
judged and captioned first; the corpus nobody visits waits for the
night budget. The librarian works where you're standing — which is
how a pull system stays feeling instant without ever pushing.

A nudge is **capped and validated** — a path or a hash, a bounded
length, nonsense refused with a sentence — and deliberately **not**
owner-gated. It buys no answer a person could not already ask for; it
only moves their own place in a queue the box was going to spend
anyway. Gating it would be permission machinery guarding a scheduler
hint, which is the homework this design refuses.

**Settling.** While an arrival (a drop, an ingest run, a chain's
day) is still receiving files, the librarian judges freely and the
shelves sharpen quietly. When it settles — no new member for
`SETTLE_SECS` — the arrival is *in*: `GET /arrivals` flips it, and the
home screen may say its one line. **Built, 2026-09-08 (seam 7,
`arrivals.rs`).** What "settled" means for arrivals that never end
(`Downloads/`) was parked here; the ruling (dated under "Open
questions", below) is that every arrival buckets a second time by
calendar day, so a batch reused forever gets one row per day it
actually carried something, never one row held open and never a
repeated line.

**Honesty about pace.** The first pass over a machine takes a day or
two (the cost table below), and pretending otherwise would feel
broken. `GET /arrivals` carries `reading: n_of_m`; the mount renders
it as a status file at the shelf root, the counter as one quiet
line: "still reading — 34,102 of 48,213."

**One word for the act, and it is this one.** `sweep`, `pass`, `watch`
and `filed` can say what lanli does on the inside; a person is owed
**reading** — the word this page already gives them. The kurji island's
line is the one that speaks it aloud today (`web/apps/kurji/`
`Index.svelte`, `librarian.js`): "Librarian: still reading…" while a drop
of yours is being read, and "Librarian: read your library 20 minutes
ago. Everything's searchable." once a sweep has run since that drop.
That line is built on this service's own `GET /lanli/stats`
(`last_sweep.when` / `last_pass.when`, `slepau/lanli/src/db/data.rs`), not
on the `/arrivals` counter above — that door is built and read by nothing
yet (`docs/kurji.md`'s 2026-09-22 finding).

**`SETTLE_SECS` gates meaning-spend too — built 2026-09-08
(`docs/kurji.md`'s watch discipline, `pass.rs`).** The knob above
answers "has this arrival finished" for the home strip; the very same
knob, gated on `Facts::mtime` instead of `created`, also answers "is
this *content* still changing" for `look_pass`/`hear_pass`/
`judge_pass`'s own candidate queues — a `dacru watch ~` under a
running build spends no look, read or listen on a hash that keeps
getting rewritten, without touching the deterministic floor at all.
Churn (a group whose member set keeps changing) queues last, never
blocks — see `docs/kurji.md`, "The watched home."

## A day with the librarian

Three people, no notifications.

**Marta, terminal, never opens the web app.** `dacru ingest
~/old-laptop` prints the receipt and one sentence: the shelves fill
over the next day. `ls by-date/` — years. The polaroids sit in
`around-1999/`; she drags them onto `by-date/1999/07/` and they join
the timeline on every machine. `cat projects/.librarian` says "a
project checkout — left alone." She renames `_unknown_3` to `rosa`
and forty photos learn a name. Her library got smart in the shape of
her own tools.

**Her brother, on a phone.** The gallery was clean from day one —
junk on the system shelf, bursts folded. He types "rental contract"
and the scan appears, found by its own words (the look OCR'd it). He
browses the 90s, meets the marked band, taps the date field, types
"summer 1999 at the lake" — the band dissolves. He was never asked.

**Sunday, the parlor.** "Where are the photos from the trip with
grandma?" tavla calls `search`/`about`/`shelves` with his token and
answers with the shelf. The one place questions exist, and the human
asked it.

Where the feeling comes from, named — because "the models are
working" is not the same as "it feels smart":

| feeling | it reads as | paid by |
|---|---|---|
| recall | "three words and the half-remembered thing appeared" | the small model — captions, OCR, speech; the daily workhorse |
| placement | "I never sorted this, yet it's sorted" | the big model + the floor; humble marks keep wrong guesses feeling like modesty |
| memory | "I told it once, in passing, and it remembered" | told + hand moves riding into judgments |
| conversation | the parlor answering with the actual thing | the big model through tavla's tools |
| cleanliness | the absence of clutter, felt not praised | system/tucked/dups shelves; the negative space |

And the failure modes, each with its guard: **wrong-smart** (the
floor is deterministic, guesses wear marks, re-render heals
retroactively), **needy-smart** (refused above), **creepy-smart**
(never resurfaces unbidden; faces off by default, embeddings never
leave the box), **slow-smart** (the honesty line; attention-first
scheduling). In one sentence: **the small model buys recall, the big
model buys placement, the floor buys trust, attention buys priority
— and every one of them surfaces inside a room the person already
had, in that room's own verbs.**

## People — pull-only, in the companion

Faces keep their own doc (`docs/faces.md`) and their division of
labor: **kurji detects and embeds** (facts about bytes, the optional
sidecar), **lanli clusters and remembers names** (clusters derived,
names told). What changes here: the cluster *card* never ships.
`by-person/` renders named people and `_unknown/<n>/` clusters by
size; naming is a rename in the mount, a field on the shelf head in
the island, an entry on the sorting table — whenever, or never. Off
by default; on when the sidecar is present and the household turns
it on; embeddings never leave the box; a face can be told to be
forgotten, and search still finds the photos by everything else.

## The datasets — hash first, id second

Every judgment and every piece of evidence is cached by content hash
(full blake3, the blob store's address) or by input hash, so it
transfers across machines, hosts trees and renames for free.

```
facts:      BlobHash  → { kind, taken, labels, name, entry, media, size, cluster,
                          arrival, caption, tags, seen_text, people, when_guess,
                          look_kind, phash, near, faces: [{n, cluster}] }
judgments:  InputHash → { version, model, output (the tool call), tokens, when }
told:       ToldId    → { b3s | group, text?, date?, label?, person?,
                          event?, shelf?, hand?: path, by, when }
profile:    NoteId    → { text, by, when }                (docs/kurji.md, "profiles")
people:     PersonId  → { name, by, when, forgotten? }          (docs/faces.md)
vectors:    per model: flat f16 file, mmap'd; (BlobHash, n) → offset
```

Persistence: the spine — redb (`lanli.spine.redb`; ~300k `facts` rows
≈ 40 MB, settle under a second); the plaintext savefile is gone, deleted
not read (§4.6).
`judgments` is the one table whose loss costs real recompute; `told`,
`profile` and `people` are the ones whose loss costs a person's words,
so they seal with the rest. Shelves are never stored — they are
renders, and losing them costs one sweep.

## The models — two, by job

| job | model | why |
|---|---|---|
| looks and reads (per file) | `UPSTREAM_SMALL_URL` — the small multimodal box (~1 s a photo) | many, cheap, cacheable forever: search capital |
| listens (per file) | `HEAR_URL` — a whisper.cpp server (`HEAR_MODEL`/`HEAR_KEY` for an OpenAI-shaped door) | many, cheap, cacheable forever |
| descriptions and the reader (per group, per sentence) | `UPSTREAM_URL` — the big box (~20 s, one request at a time) | few, and the whole context has to fit in one head |
| embeddings | **built into the binary** (`smuni::embed`, potion-base-8M at f16) — and `UPSTREAM_URL/v1/embeddings` as an optional upgrade where a household serves one | tier 3, on every box |

## The shape

A standard slepau: axum, `ends.rs`/`db/`/`socket.rs`, savefile via
`common::init`, PASETO through the front door. Service account
`lanli` holding `lanli:read` and nothing else — kurji serves its
views read-only to it, and the pen stays with people. **The scoping
invariant:** the index is built with the read-everything account;
every answer is scoped at query time to what the asker's own token
can read.

Config (`config/lanli/*.toml`, `LANLI_*` in the one binary):
`UPSTREAM_SMALL_URL`/`LOOK_BUDGET` for evidence, `UPSTREAM_URL`/
`JUDGE_MODEL`/`JUDGE_BUDGET` for judgment, `LISTING_CAP` for the
prompt's member listing, `HEAR_*` for the listen,
`GROUP_GAP_SECS`/`SINGLE_GAP_SECS` for the chains, `SETTLE_SECS` for
arrivals, `FACES` (off | on) with
`FACE_CLUSTER_COS` for people, `BLOB_MAX` for the byte lease. A
`JUDGE_BUDGET` of zero is the household's word whole: the big box is
never touched — no judgment, and no asking whether it's awake.
`FILE`/`lanli:file` retired at seam 4 with the receipt pass they
gated. The `TIER2_*`/`TIER4_*` names read as aliases until the seam
that retires them.

## Cost and scale — the honest table

The plausible corpus: 1 TB, 2M files, ~300k uniques after dedup.

| thing | count | cost |
|---|---|---|
| `facts` rows | ~300k | ~40 MB savefile; settle < 1 s |
| looks + reads | ~150k pictures, ~50k texts | small calls, ~1 s each, once, in the background over days; never all at once |
| group descriptions | 3–5k directories + every drop | big calls, ~20 s each, one at a time: a day or two for a machine's first pass. Day one is the floor; descriptions arrive as they come, the shelves a person opens first |
| correction readings | one per sentence the page's parser can't read | a big call each, rare |
| worth-a-look rows | hundreds | a shelf row per pile, not a card per file |
| near-dup clusters | tens of thousands | Hamming over 64 bits per owner; folds ~a third of the looks away on a phone-heavy library |
| faces (optional) | ~225k, ~1.5 a photo | detect + embed on kurji's side, hours to a day once; ~250 MB of vectors |
| shelves wearing a question mark | dozens | the sorting table |

Meaning costs roughly half a GB per TB of matter — derived, never
replicated, rebuilt if lost. The second machine costs almost
nothing: dedup already matched its files to described content. And
the library **ages well**: a model upgrade re-renders everything it
ever judged, retroactively — the one property placement can never
have.

## Seams — each pays alone, in this order

What is built: facts and rules, groups by provenance, the evidence
passes (look, read, hear), `describe_group` (seam 2), told with
structure and `POST /correct`/`POST /resolve` (seam 3), search, about,
the reader (`/when`), facets `by-date/`/`by-kind/`. What died
whole at seam 4: the card machinery (proposals, accept/dismiss/undo,
receipts, flags), the filing page, the home strip's want-counts. What
follows reshapes the rest, one seam at a time, each gated in-crate and
by `tests/it/lanli.rs`:

1. **Superseded (2026-09-08, `docs/kurji.md`).** Shelves as
   lanli-shaped directories (`system/`, `tucked/`, `around-<era>/`,
   `arrivals/`) never render — kurji's views (membership + layout +
   fence) are the one render layer, and lanli's meaning (label, event,
   shelf, `when_guess`) is the vocabulary they filter
   by. `GET /left` retired at seam 4 with the rest of the inbox; a
   `shelf: system` group is invisible to `label`/`event` facets but
   never to `kind`/`date` or search — never hidden, per the doctrine.
2. **Built, 2026-09-08.** `describe_group` replaces `judge_group`'s
   verdicts; `JUDGE_VERSION` bumped to v3 with v2 answers standing
   (`PREVIOUS_VERSIONS`, `judge::input_hash_versioned`/
   `standing_hashes`); the root-leave guard retired
   (`leave_needs_a_person`, `LEAVE_ASKS_AT_DEPTH`/`SUBDIRS` deleted);
   the re-judgment rule and the nudge hold unchanged.
   `render_labels` carries the description's own `label`/`event` into
   the facet index instead of mapping verdicts (one function's
   `(labels, events)` pair, C7).
   Gate: `pass::a_system_shelf_covers_its_whole_subtree_with_nobody_
   asked` (a `shelf: system` at a machine's own root covers its
   subtree with no card, no guard) and
   `pass::a_v2_answer_stands_for_an_unjudged_group_after_the_version_
   bump` prove it; a new file in a described directory still spends
   nothing
   (`anchor_blind_filing::a_new_file_in_a_judged_directory_spends_
   nothing`).
3. **Built, 2026-09-08.** `POST /correct` (`told.rs`/`ends.rs`): `told`
   gained structure (`b3s | group`, `date?`, `label?`, `person?`,
   `hand?`) additively — the shape is a floor now (`docs/timeline.md`'s
   clean cut): a row missing one still reads at its default
   (`told::a_told_row_missing_one_field_still_reads`); the reader
   (`/when`) sits behind it, reused not forked
   (`ends::read_sentence`); date/label changes ride back to the
   caller as `members: [{b3, media}]` to PATCH, never applied here;
   `DELETE /told/{id}` takes a structured correction back whole,
   group target included. `POST /resolve` (`resolve.rs`) answers
   kurji's views' `label`/`person`/`event`/`text` filters from the
   index and `told` alone, never a model call. The island's own
   fields and the mount's verb matrix are not built — that render
   surface is superseded by kurji's fence (a drop-in/drag-out on a
   view), so they land under kurji's own seam. Gate:
   `about::a_dated_correction_dissolves_the_when_guess_band_and_
   undoing_it_restores` — "summer 1999 at the lake" typed on a group
   dates every scan in it and the `when_guess` band dissolves with no
   model call; `DELETE /told/{id}` takes it back and the next render
   forgets, for every member — proven again end-to-end by
   `tests/it/lanli.rs`'s
   `correcting_reads_a_date_and_taking_it_back_forgets_it_everywhere`.
4. **Built, 2026-09-08 — the inbox dies.** The `/proposals*` doors,
   receipts, trust counters (dead already — no code carried them),
   the DATES pass (the by-date facet already renders it for free),
   the filing inbox, the home strip's want-counts, the timeline's ask
   lines, and the `lanli:file` cap — all retired; kurji's own
   `librarian.rs` no longer has a hand to grant. tavla's `review_
   filing` tool deleted (its shared HTTP helpers moved to `tools/
   lanli_client.rs` for `find_photos`/`tell_librarian`, which stay).
   The `filing` it-suite retired with it (named in no promise);
   `docs/notifications.md` lost its librarian row. Gate: a whole-home
   ingest mints zero cards and zero notifications, and home says one
   settle line — proven by every remaining `anchor_blind_filing`
   cell running with zero `/proposals` traffic (the door 404s) and
   by `lanli::groups_are_judged_live_within_the_budget`'s exact facet
   counts.
5. **Superseded (2026-09-08, `docs/kurji.md`).** The sorting table —
   a pull room over lanli-shaped shelves — is replaced by the view
   builder's own review surface ("Reviewing lives in the builder and
   nowhere else"): near-misses sit in the view being edited, not a
   separate room fed by `GET /table`.
6. **Superseded (2026-09-08, `docs/kurji.md`).** The mount's verb
   matrix (`mv` onto a shelf dates it, etc.) assumed lanli-shaped
   shelf directories to `mv` onto. kurji's mount contract owns the
   verbs now, over views instead: drop-in/drag-out is the fence
   (kurji seam 3), and the four-door contract (kurji seam 4) is what
   dacru actually renders.
7. **Built, 2026-09-08.** The settle line: `GET /arrivals`
   (`arrivals.rs`) answers every arrival the asker owns any of, most
   recent day first — `{id, when, source, files, dated, reading,
   settled}`, an arrival being a drop's batch, an ingest run's batch,
   or (unstamped records) one owner's day, each bucketed a second time
   by calendar day so a batch a live watch reuses forever never holds
   one row open (the parked question, settled above). Settling is
   `now.saturating_sub(newest) >= SETTLE_SECS` alone — no push, no
   count, read only when a person looks. Gate: an ingest ends in
   exactly one line, and silence after — proven by
   `arrivals::tests::a_never_ending_ingest_gets_one_row_per_day_it_
   actually_carried_something` (one settled row per day that actually
   carried something, asking again later never changes it) and
   `arrivals::tests::an_arrival_settles_only_once_the_quiet_window_
   has_passed`.
8. **Built, 2026-09-08; the loan made direct, 2026-09-25.** Near-dups:
   the Hamming rung (`clusters::HAMMING_BITS`, keyed per owner) joins
   the stem/cosine ladder in `clusters.rs`'s one union-find, over
   `phash` from kurji (ask #5). A cluster folds to one row on the
   timeline (`db/render.rs`'s `rebuild_index` drops every member but the
   hash-smallest from `date/…`) while every member keeps answering its
   own `kind/…`, its `dups/<cluster>/` listing and `/about?b3=` —
   folding is a render, never a hiding. The look pass borrows the
   representative's caption for the rest (`DB::look_of`,
   `DB::borrows_a_look`) — where its owners cover theirs, downhill only
   — so a burst spends one look, never twelve. **The loan is direct**:
   the lender must sit within `HAMMING_BITS` of the borrower's own
   `phash`, the nearest eligible cut wins (ties by cut name, then row),
   and a member with no `phash` borrows nothing. A cut is a chain, not a
   burst, and the transitivity the fold is built on was reaching through
   it. Owner-reported 2026-09-25: a Hamming chain of 592 images had a
   chat screenshot as its hash-smallest member, and the wall photo
   `2026-05-28T10:42:33-04:00.png` sat at its fifth hop, **33 bits** from
   that representative, wearing its caption "A screenshot of a chat
   application interface with a console panel showing a connection
   error." — 528 facts in the corpus carried that caption, and the
   repair cleared it from 462 of them; those went back in the look queue
   (64 a sweep) and pay for their own look. The fold's union semantics
   and every member's own render are untouched. Gate: a burst of twelve
   is one row, and all twelve are still found by `/about` — proven by
   `db::tests::a_burst_of_twelve_is_one_row_on_the_timeline_and_all_
   twelve_still_answer`; the one-look budget saving by
   `db::tests::a_near_dup_borrows_its_representatives_look_and_never_
   queues_for_its_own`; the owner rule by
   `db::tests::a_housemates_caption_never_surfaces_on_a_photo_they_
   cant_see`; and the direct loan — a chain's far end borrows nothing,
   the nearest of two lenders wins, a `phash`-less member borrows
   nothing — by
   `db::tests::a_chained_cut_lends_no_further_than_its_own_budget`,
   `db::tests::the_nearest_lender_wins` and
   `db::tests::a_member_with_no_phash_borrows_nothing`.
9. **Built, 2026-09-08 — `shelves` superseded by kurji's `views`
   (`docs/kurji.md`).** tavla's tools (`slepau/tavla/src/tools/`):
   `find_photos` already was `search` over `GET /search` and stands as
   named; `about.rs` (net-new) is one GET to `/about?b3=`; `views.rs`
   (net-new) is GETs to kurji's `/kurji/views` and `/kurji/views/{id}`,
   a name lookup folded on top. Every one is a plain GET with the
   asker's own cookie, never tavla's service identity — the cards tool
   still never ships. **Phase 7 landed the members door** (`GET
   /kurji/views/{id}?after=<media_id>`, `slepau/kurji/src/views.rs`)
   and `views` rides it on a named lookup: "show me what's in it" now
   answers real media ids, paged by the tool's own `after` argument —
   the plain listing (no name) still answers only names and counts, so
   asking "what views do I have" never pages every view's members for
   nothing the question asked. Gate: a question in the chat returns
   media ids the asker can read and none they can't — proven by
   `tools::about::tests::a_second_member_sees_nothing_of_the_firsts`
   and `tools::views::tests::a_second_member_sees_nothing_of_the_firsts_
   views` (a second member's own token, asked about the first's content
   or views, gets nothing of theirs — extended by
   `a_second_member_sees_nothing_of_the_firsts_views`'s own named-lookup
   leg for the new members page) and
   `tools::views::tests::a_named_lookup_answers_with_its_actual_members_
   paged_by_after`, alongside `find_photos`' existing scoping.
10. **Tier 3 wakes — built 2026-09-09** (`docs/smuni.md` seam 4). The
    librarian embeds on its own, on every box, with no door and no
    budget — see the answered open question below for the recipe and
    the numbers. The byte lease came out from behind "is the big model
    awake" and answers to kurji alone, into its own `Lease` table, so a
    box with no `/v1/embeddings` reads its documents at last — and a
    read is not a judgment, so `status` no longer counts one as
    thinking. The household door survives as rung 2, and the cluster
    ladder reads it first where a household has one. Gate:
    `the_built_in_model_needs_no_door` — a pass with `chat`, `upstream`
    and `hear` all absent still vectors everything, embeds nothing on
    the second pass, and re-derives exactly one record after a told
    word.
11. **A person's word stopped being a camera's — built 2026-09-09.**
    `smuni::rules::DateSource` gained `Told` and `Input` gained
    `taken_told`; precedence is now **told > EXIF > name > mtime**, with
    `R_TOLD_DATE` riding the verdict. Both rungs used to arrive on the
    one `taken` field and both came out stamped `exif`, so a date
    somebody typed was indistinguishable from one the box read off the
    bytes — and only one of those can be argued with. Nothing else
    moves: a told date still files under `date/<year>/<month>` and still
    satisfies `confident()`, because every other reader asks only
    whether the source beats mtime. The canonical listing prints `told`
    where it printed `exif`, which does change what a judgment is asked
    about a group holding one.
12. **People.** `docs/faces.md`, pull-only: the sidecar and `faces`
    on kurji (ask #6), the cluster pass, `by-person/`, naming by
    rename or field. Gate: forty faces of one person become one
    shelf; "that's Rosa" via either verb; "forget this face" empties
    it and search still finds the photos.

Asks on other services:

- **kurji #3** — landed (already true, confirmed 2026-09-08): the
  raw converter's absolute output path (`extract_command`'s
  `dcraw_emu` arm, `db/task/convert.rs`, proven by
  `extract_commands_drive_their_tool`) and EXIF from CR2/DNG/HEIC
  surfacing as `taken` (`probe.rs`'s `exif_taken` is generic over any
  TIFF/EXIF container, so DNG rides the same path CR2 and HEIC do,
  proven by `raws_and_heics_date_by_their_headers`).
- **kurji #4** — *withdrawn.* The `lanli:file` cap and the scoped
  write path are no longer wanted; the librarian holds no pen.
- **kurji #5** — landed (2026-09-08): `phash` on the probe — a
  64-bit dHash of the display-space raster, gated by a `phash_read`
  flag exactly like `date_read`/`tags_read` so old records get one
  re-sweep and are never retried forever. `FactsRow` carries it.
- **kurji #6** — the face sidecar as an optional converter, `faces`
  on the probe versioned by `FACE_MODEL`, and the crop door so a
  shelf can show a chip without lanli holding a byte.
- **kurji #7** — landed (2026-09-08): tree moves carry the mover on
  the ping (`POST /tree/mv`'s broadcast), scoped to every household
  name that already owns a record — `tree/` is one shared room, not
  partitioned per user, so that's who could already see the move; an
  anonymous share-link reader gets nothing.
- **dacru #1** — the ingest run id on the wire (landed): the
  arrival's spine.
- **dacru #2** — the facet room's verb matrix (date, topic, person;
  `EPERM` else), each verb translating to the person's own PATCH +
  `POST /correct`.
- **dacru #3** — `.librarian` per shelf dir and the status file at
  the shelf root.
- **dacru #4** — `user.talebox.*` xattrs (caption, tags, told) on
  shelf and attic entries.
- **web #1** — dropping a *folder* walks it (`webkitGetAsEntry`) and
  sends relative paths as the group's structure.
- **web #2** — the approximate band's visual language: the marked
  era band in the timeline, the question-mark shelf head.
- **tavla #1** — `search`, `about`, `shelves` as tools behind
  claims, forwarding the asker's token.

Validation stays cheap: grouping, the describe mapping, shelf
rendering, correction parsing and the told table are pure and
unit-testable in-crate; the door is gated by `tests/it/lanli.rs`
against a real kurji. The fed lanes are not for this.

## The bench (open)

**Status: open — designed 2026-09-09, not built.** Its plan — Track C of
`builder_bench_2026-09-09.md` — is gone: §1–§2 dissolved into
`docs/room.md` the same day, and this section absorbed §3 when the plan
was deleted (`docs/readme.md`'s folded table names it too). Its own
ledger numbers (4.4–4.7, 4.9) are kept here, so a citation to them still
resolves.

**Why it exists.** Coverage is not the problem. On 2026-09-09 the crate
had 159 in-tree tests running in 1.48 s; `pass.rs` already drives the
real `pass_once` against a full in-process fake box, `sweep.rs` drives
the real `sweep_once` against a fake kurji, and smuni adds its goldens.
The problem is **tuning**: `near.rs` carries the crate's only labelled
fixture corpus (three populations, printed distributions, thresholds
justified by measured gaps), and it is the only place a threshold is
defensible. `UP_DECAY`, `LABEL_CONFIDENCE`, `REJUDGE_GROWTH`,
`HAMMING_BITS`, the six search weights, the group gaps, `PURITY_TEMP`
and every budget are asserted *as mechanism*, never measured *as
quality*; there is no corpus anywhere saying "these six files should
group" or "this judgment should not fire". And there is no `test
lanli` lane at all — `docs/testing.md`'s layer table has no lanli row,
`test matrix` is federation only, `test e2e` never touches it — so the
only ways in are `cargo test -p lanli` and a 120 s process gate.

**Two layers.** Layer 1 is `slepau/lanli/src/bench/mod.rs`,
`#[cfg(test)]`, inside the crate — forced by privacy (`sweep_once`,
`derive`, `walk_tree`, `fetch_facts`, `FactsRowIn` and `Spot` are all
private): `pub(crate)` plus an in-crate module is the cheap answer, and
it keeps `cargo test -p lanli` the one command. Layer 2 is a `test
lanli` lane that runs it `--nocapture` so the quality numbers print,
with `--test-threads 1` because the knobs are process-global.

**Three seams it needs first**, all mechanical, and they land alone —
they touch ~20 `get_secs()` call sites and want their own commit:

1. `pub(crate)` on the sweep's private surface.
2. **An injectable clock.** `get_secs()` is bare `SystemTime::now()`,
   read by `pass_once`, `judge_pass`, `look_pass`, `settled()`,
   `mark_churn`, `arrivals` and `told`;
   `#[tokio::test(start_paused = true)]` moves `sleep_until`, not
   `get_secs()`, so roughly 40 % of the interesting cells — TTLs,
   backoff doubling, the churn day rollover, multi-day arrivals — can
   only be approximated by rewriting mtimes relative to *now*. The repo
   already has the right pattern: lift `vreji::pulse::Clock` (an
   `Arc<AtomicU64>` offset over the wall, deliberately "a value rather
   than an env var precisely so a suite can move it") into
   `common::utils` and thread it through `PassEnv`.
3. **A `Tuning` struct** for the knobs read from the process environment
   (`LANLI_SETTLE_SECS`, `LANLI_GROUP_GAP_SECS`,
   `LANLI_SINGLE_GAP_SECS`, `LANLI_LISTING_CAP`, `LANLI_BLOB_MAX`),
   defaulting to today's env resolution — env reads are hostile to
   parallel tests and make "sweep a threshold" mean `set_var` plus
   `--test-threads 1`.

**The fixture** is `slepau/lanli/fixtures/corpus.json`, `include_str!`'d
(smuni's fixtures set the precedent): the kurji side of the wire
verbatim — an array of `FactsRow` plus a tree keyed by directory id —
so the fixture is what kurji actually answers, not a lanli-internal
shape. That forces `fake_kurji` to grow from its empty-tree stub into a
real tree server, which closes 4.4 by itself. About 120 records, each
slice aimed at a decision:

| slice | n | measures |
|---|---:|---|
| phone camera roll, EXIF-dated, burst triples within 4 bits | 30 | `HAMMING_BITS`, the look-budget saving, timeline folding |
| WhatsApp dump, name-dated | 12 | `R_WHATSAPP`, `NAME_DATE_*`, chain grouping |
| screenshots in two shapes | 14 | the known `rules.rs::screenshot` miss — an **expected-red** cell |
| `Documents/Finances`: invoices, a statement, one rescanned into Downloads | 5 | `NEAR_DUP_COSINE`, `NEAR_LIKE`, the `finances` placard |
| a Go checkout (`go.mod`, `vendor/`, 40 files) | 40 | `shelf: system` over a subtree, `left_places` |
| `resume_final_v{0..13}.docx` | 14 | the stem rung, `norm_stem` |
| three drops (22, 1 and 200 files) | 24 | `Provenance::Drop` nesting, `SINGLE_GAP_SECS` demotion, `LISTING_CAP` |
| `.receipts/*` **and** an ordinary dot-folder | 8 | the `.receipts` gate — both directions |
| 4 audio + 2 video with tags | 6 | `hear_candidates`, `reads_sound` |
| a live build's output, mtime = now | 5 | `settled()`, churn queues last |

`labels.json` is the ground truth and the half that makes this a
*tuning* bench: `groups`, `dups`, **`not_dups`**, `placards` (with a
`min_confidence`), `judged`, **`not_judged`**, `search` (`want_top`,
`want_absent`), `near` seeds and `arrivals`. The negative sets are the
point — the false-positive side is what a threshold bench exists for.
Its author should be fresh, writing what *should* happen from this
document and the promises rather than from `pass.rs` (`AGENTS.md`'s
blind rule), or the bench can only re-derive the code.

**The model never rings out.** A `CannedModel` keyed on what a prompt is
*about* — the group id out of `canonical_input`'s first line — answers
what `labels.json` says a competent model would, with a noise mode
(`clean` / `low_confidence` / `malformed` / `silent`). That measures
"does a 0.55-confidence placard reach a view at `UP_DECAY`² hops"
without a GPU.

**The runner is a fixpoint, not a timer.**
`Bench { db, env: PassEnv, kurji: FakeKurji, model, clock, dir }`, with
`load`, `sweep` (one `sweep_once` + `pass_once` round), `settle(max)`
(rounds until nothing moves) and `advance(secs)` (the clock seam).
`settle()` loops until `changed == 0 && !moved` and every
call/embed/lease counter is zero, and panics if it never quiesces —
budgets guarantee termination, and **the round count is itself an
assertion**: "this corpus settles in four sweeps and a fifth spends
nothing" catches a re-judge rule that thrashes.

**Behaviour cells** (red = a bug): the walk keeps `.receipts` out and an
ordinary dot-folder in; a hash at two paths takes the smaller one; a
directory over one page walks whole (`PAGE = 3` in the bench env); the
facts feed pages and every row lands; a phone's day of one-file drops is
one group; the look queue is standing → told → gallery → biggest; the
corpus quiesces in four sweeps; a second bench from the same corpus
holds identical facets; and dropping the derived tables and
re-materializing rebuilds identical shelves (the regeneration promise,
end to end — the savefile this cell was written against is gone;
`db/fold.rs` is the fold now). One cell is **expected-red on
purpose**: the screenshot slice, whose fixture asserts what
`rules.rs::screenshot` *should* say — the rule is name-shaped today, so
the cell reds until it learns the signals the open question below
names.

**The quality report** prints always and asserts at floors, following
`near.rs`'s pattern: grouping precision/recall, near-dup
precision/recall with the fold margins, placards by shelf and label,
judgments fired/wanted and calls/hits/refusals, search MRR and
recall@10, rounds and milliseconds to settle — plus a `#[ignore]`d knob
sweep that prints a row per threshold value, so a tuning change becomes
a number that moved in a committed file rather than a vibe.

**Speed and the docs it owes.** Target ≤ 5 s, comfortably (the 159
existing tests total 1.48 s and several spawn axum servers and run the
real embedder; `smuni::embed` does 33,498 recipes/s in release).
Scratch dirs go under `std::env::temp_dir()`, not `.tmp/`, which holds
a live dacru mount. Owed with it: a `docs/testing.md` layer row (4.9),
a `commands` entry, and the owed bench doc `lanli_bench.md` recording the
fixture format, the metric definitions and the current numbers as a
committed baseline.

**What is still open around it (checked 2026-09-16).**

- **4.4 — `walk_tree` has no unit coverage**, because `fake_kurji`
  answers `{"entries": [], "more": false}` for every id
  (`sweep.rs`). Four silent failure modes live there: `.receipts`
  darkening, smallest-path-wins spot selection (which decides the shown
  name, the labels a rule sees, and the mtime `settled()` gates on),
  pagination (first bites at `PAGE = 5000` in one directory), and the
  `subdirs`/`total_files` accounting that feeds the placard prompt.
  `fetch_facts` has the same paging blind spot, and
  `tests/it/lanli.rs` is the only exercise either gets.
- **4.5 — the look and hear queue orders are unasserted.** Both encode
  a five-key sort (standing → told → kept → pixels → created → hash);
  only "budget respected / never twice" is asserted, so a flipped
  `kept` would send the attic to the front of a budgeted queue forever,
  silently.
- **4.6 — `sweep_service`'s save condition is gone.** The sweep's
  `save_db` call was deleted (2026-09-25): after the spine, nothing read
  the plaintext savefile, and every judgment, lease and tell the pass
  wrote commits through redb before the call that took it returns — so a
  pass that spent real model tokens has nothing to lose on SIGKILL. Also
  untested there: `DEBOUNCE` coalescing, `RETRY` vs `period()`, the
  `failing` one-warning latch, the five `log_node` meters, all of
  `watch_service`, and the nudge path joined end to end (the tests
  construct `Nudges` by hand).
- **4.7 — dead and vestigial things.** The `FILTER_TYPES`
  (`web/apps/kurji/views.js`) half is closed — the stale offer table (8 of
  the 12 kinds, `batch` without a strip, consumed by nothing) is deleted,
  and `FILTER_KINDS` is the one table a kind is keyed off. What stands: five
  files cite
  `CONTRACT-views.md` / "the phase 7 brief", which are not in the tree.
  Two halves of this closed after 2026-09-09 (`inventory_line` is wired
  into `Rail.svelte`, and `sections_of` routes every grouping shape) —
  the rest stands.
- **4.9 — no way to run the librarian from a script.**
  `docs/testing.md`'s layer table has no lanli row and `commands` has no
  lanli lane; the librarian is the only substantial service that cannot
  be exercised from a script.

## Open questions — parked, not lost

- **Settling for arrivals that never end — settled 2026-09-08, seam
  7.** The question: a `Downloads/` that gets a file a day, a phone
  chain — is it one open arrival forever, or a day at a time
  (`SINGLE_GAP_SECS` says a day)? The settle line must not fire daily
  for a drip. **The ruling:** a day at a time, and the line only says
  something when that day actually carried something new. Every
  arrival — a drop's batch, an ingest run's batch, or (for records from
  before either stamp) one owner's unstamped chain — buckets a second
  time by the calendar day its members were recorded
  (`Facts::created`, UTC), so a batch a live watch reuses forever still
  gets exactly one row per day it carried something, never a row for a
  quiet day and never one row held open. `SETTLE_SECS` sits at or above
  the chain gaps (`GROUP_GAP_SECS`/`SINGLE_GAP_SECS`) on purpose, so a
  settled day can never regain a member under its own id and the line
  is never said twice. Built in `slepau/lanli/src/arrivals.rs`; gated
  by `arrivals::tests::a_never_ending_ingest_gets_one_row_per_day_it_
  actually_carried_something`.
- **`by-topic/`'s vocabulary — moot, 2026-09-08.** There is no
  `by-topic/` shelf to give a vocabulary to: a topic is
  `group-by-<label>` as a *layout* over whatever labels exist
  (`docs/kurji.md`). The open-set lean needed no decision in the end —
  people correcting labels is the taxonomy emerging, and a correction
  now reaches `POST /resolve` immediately rather than waiting for a
  pass.
- **`search/` as a directory — a seam, as a named bonus.**
  `docs/kurji.md` settles the shape: `kurji/search/` resolves and never
  lists, materializing a transient view per readdir with no state
  after. It ships when its costs (query-as-dirname encoding, readdir
  latency) are paid — a bonus, never a milestone.
- **Rendered shelf filenames — answered by kurji, 2026-09-08.** Names
  derive from **immutable facts** (datetime, a plain `_2` on collision —
  never the hash tiebreak an earlier draft promised, extension
  always kept), never from a caption. Churn only bites when a name
  derives from a *mutable* judgment; a fact-derived name is
  rsync-stable forever. The caption renames stay parked for good;
  xattrs carry the rest.
- **`mv` shelf → `tree/` — a named refusal, permanently.**
  `docs/kurji.md` closed this door on purpose, and the mount now
  refuses the verb with a sentence rather than moving a file. It
  re-opens the boundary between views and placement that the whole
  design exists to hold. Revisit only with a person asking for it, and
  then as a design question, not a patch.
- **Tier 3 — answered 2026-09-09, by `docs/smuni.md`.** The rung was
  off "until a box serves embeddings", and the answer turned out to be
  that no box has to: the weights ride the binary (potion-base-8M at
  f16, 15 MB), so every box embeds text from first launch with no door,
  no download and no configuration. `pass::embed_pass` composes each
  record's evidence into `near::record_text` — its name, its folder's
  words, its kind, its labels and events, the folder's placard, the
  caption, the tags, what people told it, the text seen, what was heard,
  and the head of its own bytes where the lease got them — and embeds
  it. 33,498 a second in release, so a fifty-thousand-record library is
  a second and a half of one core, and the rung takes no budget: a
  record left unvectored is a record `near` cannot find, for no reason a
  person could be told. A recipe's blake3 mark rides the offset map, so
  an unchanged corpus embeds nothing. **The image half is still open** —
  the criterion stands (≥10 images/s on a household CPU, ≤500 MB
  weights, sidecar only), and a picture with no caption still has only
  its name and its folder to say what it is.
- **The free rungs belong to the sweep — fixed 2026-09-09.** Shelves are
  promised idempotent and regenerable, and they were neither across a
  restart. Clusters never ride the savefile, and they were rebuilt only at
  the tail of the budgeted pass — behind look, hear, lease and judge —
  while the sweep publishes `uniques`, the one thing a reader can
  synchronise on, at the end of `sweep_once`. So a box that just restarted
  answered its shelves **unfolded** until the last judgment came back, and
  a burst of twelve read as twelve rows to anyone who looked in between.
  Rung 1's embedding and the near-dup ladder cost no model, no network and
  no budget, so the sweep now runs both before it publishes its account.
  Tier 3 waking did not cause this; it made it visible, because
  `recluster` used to read only the household door's sidecar, which no
  test configures.
- **A sidecar lost without its savefile was a silent, permanent loss —
  fixed 2026-09-09.** The offset map rides the savefile and the floats sit
  beside it, and nothing backs the floats up. A savefile restored without
  its `.vec.*` file, or a row cut short mid-append, left every stamp
  saying the vector stood — so those records were never embedded again and
  `near`, "like this" and the cosine rung answered nothing for them
  forever, with nothing logged. The queue asks the file now and not just
  the map: an offset reaching past the end of what it names is not a
  vector, and the next sweep rebuilds it. That is what "losing either half
  is a rebuild at inference cost, never a loss" has to mean.

  **The durability half is closed too, 2026-09-09.** Appending goes
  through one handle (`smuni::vectors::Sidecar`) whose `&mut` *is* the
  single-writer rule — two appenders both taking their offset from the
  file's length is how a record comes to address somebody else's vector,
  in bounds and therefore forever — and the pass calls `sync()` before
  the offsets reach the savefile. So the floats a stamp claims are on
  disk before the stamp is, and a crash in between costs a re-embed and
  never a wrong answer. A torn row is still not atomic and does not need
  to be: it reads as no vector, and the next sweep writes it again.

  **And the space half closed with it, 2026-09-09.** Every re-embed
  appends a row and leaks the one it replaced, so a corpus that churns
  used to grow a file nothing reads, forever. A pass now rewrites a
  model's sidecar without the dead rows once they are at least half of
  it and at least a mebibyte — half is the bound that makes the copying
  pay for itself once per byte over the life of the box, and the floor
  keeps a young box from rewriting every pass to reclaim nothing. The
  offsets map *is* the plan: what it names is what survives, in the
  order the old file held it, so the rewrite is one forward pass. A row
  the old file cannot hand back re-embeds, at inference cost, which is
  the sidecar's own promise. Two rules make it safe, and they are the
  same two the durability half taught: a **fresh file and a rename**,
  never a truncate — the file is mapped, and shortening it under a live
  mapping is a SIGBUS for this process and for any door mid-scan — and
  the new file durable **before** the offsets that name it, because a
  run of zero bytes decodes to a perfectly valid vector and nothing
  downstream could ever tell that from a text with nothing to say.
  Sidecars of models no index names are unlinked on the same pass.
- **Two services still disagree about a name's date — open, and it needs
  a decision, 2026-09-09.** Half of this is fixed: `smuni::rules::
  name_date` had no sanity bounds at all, so `19750304.dat` was undated
  in kurji and filed under `date/1975/03` here, and `20991231.dat` the
  same at the other end. `confident()` is true for a dated record, so
  **the old tier 2 never looked at a record dated off a bogus year** —
  the disagreement hid things rather than merely looking untidy. Both
  crates now share `name_date_plausible` (1990-01-01 ..< 2050-01-01,
  absolute because smuni reads no clock).

  The other half is a real decision nobody has made. kurji's
  `Confidence::Name` dates are **dropped at the wire** (`sweep.rs` trusts
  only `"exif" | "told"`), and lanli re-derives its own with its own
  regexes — and the two genuinely disagree:

  | name | kurji | lanli |
  |---|---|---|
  | `20190712_183000.mp4` | 2019-07-12 **18:30:00** | 2019-07-12 **00:00** |
  | `hosts/phone/2019-07-04/photo.jpg` | no date (leaf only) | 2019-07-04 (reads ancestors) |

  Neither is obviously right: kurji keeps the time of day, lanli reads a
  dated parent directory. Merging them means `taken_told: bool` becomes a
  three-state source (a name date must sit at the *name* rung, not above
  the probe) and `date_of`'s precedence is re-thought — and it changes
  what a whole corpus is dated by, which is why it has stayed open. The
  existing sweep test asserts today's behaviour *on purpose* ("a
  name-confidence taken isn't a header").

- **Should a file name claiming a pre-1990 date be believed? — open,
  2026-09-09.** The shared window's floor is kurji's old guess about
  scanned photographs. A household whose scans are named by the date on
  the back of the print (`19750304.jpg`) is refused by both crates
  today. It is one constant and a product call about a real library, not
  a bug — named here so the next person doesn't have to rediscover that
  the number was chosen rather than derived. The 2050 horizon has its own
  small tell: the rung goes quiet that year rather than wrong, which is
  the right direction to fail but still a date on a calendar somewhere.

- **A content-only vector for the fold rung — post-1.0, named.** The
  recipe carries the name and the folder because `docs/kurji.md`'s item
  11 requires siblings to differ, and that makes it a weaker duplicate
  detector than the leased text alone would be: measured, a photo
  exported under a new name into a new folder scores 0.559 and renamed
  notes 0.794, against a fold threshold of 0.88. A second sidecar over
  the leased head alone (512 bytes a text record, one more free embed)
  would fold both. Not built: rung 0's dHash already catches re-encoded
  pictures and the stem rung catches a plain rename, so the gap is *a
  rename plus a move, of text* — real, small, and worth a measurement on
  an actual library before a second table exists to keep in sync.
- **Contact sheets for the look — post-1.0.** Try after near-dups,
  which have now landed: the Hamming cluster is the natural unit for a
  sheet, so this is strictly cheaper than it was.
- **A golden set — post-1.0, named.** With `describe_group` replacing
  verdicts, a frozen corpus with expected *descriptions* is the only
  honest way to know a `JUDGE_VERSION` bump improved anything — but it
  needs a real model and real money per run, and 1.0 must not gate on
  model quality. Named as the thing that should exist before the prompt
  is tuned again.
- **Quiet hours — post-1.0.** `JUDGE_BUDGET` caps count, not when; a
  window ("only when the big box's queue is empty") is a comfort, not a
  correctness need. Watch discipline (seam 7) took the case that
  actually mattered: nothing is spent on a file still being written.
- **Nudge from observation — a named refusal, for now.** The explicit
  door ships and stands; nudging implicitly from vreji accesses is a
  second mechanism doing the first one's job, and would spend the look
  budget on whatever a crawler touched.
- **Cross-node fanout — post-1.0.** The wire's chapter; the ping shape
  is the contract, and nothing in the render layer needs the fanout.
- **Three still-open notes (2026-09-08).** Profile notes cap at five
  *across* owners, so a talkative co-owner can crowd everyone else out of
  a judgment brief (a per-owner cap would be fairer), and a profile note
  never trips `wants_rejudge`. A multi-sweep upload whose group keeps
  growing sinks toward the back of the meaning queues until midnight
  UTC; growth-only churn should not count against a drop someone is
  watching. And `SETTLE_SECS >= GROUP_GAP_SECS` holds by constants alone
  — an env override silently breaks arrivals' promise that a settled row
  never regains a member, which a boot `warn!` would catch.
- **The screenshot rule is still name-shaped — open, named 2026-09-09.**
  `rules.rs::screenshot` matches a name prefix or a `Screenshots`
  ancestor and nothing about the bytes, so a `screens/` folder of
  timestamp-named captures lands as ordinary photographs. Candidate
  signals, cheapest first: a name that is *only* a timestamp; a
  `screens`/`screenshots`/`captures` ancestor, case-folded; dimensions
  matching a known screen size; kurji's probe metadata (`Software`,
  `pixels`). The bench's fixture keeps an expected-red cell for it
  ("The bench (open)", above).

Retired, not parked: `_proposed/` staging dirs in the mount — the
facet verbs are that idea done right (the `mv` *is* the answer).
