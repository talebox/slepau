# Interiors — what each island is like inside

> **Status: plan, partly built** — the route table at the bottom says
> which move landed (kurji's facets, time sections and the Moments lens;
> the atoms playground at `/play/atoms`; vreji's reorder via
> `docs/ui/vreji.md`; auth's desk via `docs/ui/auth.md`) and which are
> still open (chunk's ghost labels, reveal and ancestry, the sync-ladder
> merge — `Status.svelte` is still there).

`docs/ui/plan.md` owns the system: the shell, the islands, the hue,
the launcher. This doc is one level down — the *inside* of each
island: what kind of room it is, and what its first screen owes the
person walking in. It exists because three of the four main apps
opened the same wrong way and nobody had words for it.

## The vocabulary

- **Arrival.** An app that "drops you in" opens with a jump cut — no
  establishing shot. Alexander's *Entrance Transition*: a room feels
  wrong when the street dumps you straight into it. The fix is never
  a splash screen; it's opening on the right question.
- **The three openings.** Every first screen answers one of: *what
  does the database contain?* (an inventory dump), *what's the state
  of my world?* (a verdict), *what was I doing?* (a resumption). A
  dump is almost always the wrong one.
- **Genre.** Each slepau owns a noun; the noun dictates the kind of
  room; the room dictates the opening. A studio opens on resumption,
  an instrument on a verdict, a front desk on the queue.
- **Verdict-first.** Shneiderman: overview first, zoom and filter,
  details on demand. The menu is never the headline.
- **Show, don't tell.** A screen says things with form — the picture,
  the shape, the size, the position, the colour, the motion, the
  arrangement itself — and spends words only on what a person must
  actually read: a name, a date, a sentence they asked for, a refusal's
  reason, a number they came for, the one teaching sentence at the
  gesture. Text as decoration, as status, as explanation, or as a label
  repeating what the visual already says is **noise**; the fix is the
  carrier that means it, never a better sentence. Glyphs are not
  automatically better — a symbol nobody can read is noise in another
  costume — so the test is whether the person *sees* the meaning without
  reading. The aspiration is the glance: *what is this, what is it
  doing, what can I do*, with reading saved for when the person chooses
  it. The worked example is the owner's ruling of 2026-09-25: a grid
  cell with no picture shows its **own** placeholder — the kind's glyph
  and a quiet motion cue, the motion being what separates *coming* from
  *won't come* — never the browser's broken-image mark with the file
  name standing in as `alt` (`docs/room.md`, "A derive is not a
  failure"). Its anchored offenders live in
  `docs/ui/audit_noise.md` — all fixed as of 2026-09-26 — and its
  load-bearing list says what the term is not a licence to strip.
- **Scent.** Cues on an item that tell you what's behind it before
  you click — name, kind, date, lineage. **Rhythm** is scent at grid
  scale: if every cell has equal weight, the eye can only wade.
- **Teleport vs. travel.** Search that lands you *at* a thing but not
  *in* its place strips context. Reveal-in-place restores it.
- **Decaying scaffolding.** Teaching that appears at the moment of
  the gesture and dissolves with demonstrated competence — the
  resolution of discoverable-at-first, invisible-thereafter.
- **One truth, one place.** Two indicators for rungs of the same
  ladder force the user to diff them. Merge to the deepest satisfied
  rung.
- **Ambient vs. glanceable.** Peripheral feedback (a background
  tint) suits sustained states; a glyph you can check suits rapid
  open-edit-close. Know which rhythm the screen actually has.

## The taxonomy

| slepau | owns | genre | arrival |
|---|---|---|---|
| chunk | **thought** — structured text, the graph | studio | resumption: *what was I doing?* |
| kurji | **matter** — bytes: images, audio, docs, binaries | warehouse | the counter: *find, drop, take stock* |
| vreji | **events** — what happened, when, by whom | observatory | the story: *does my box live?* |
| auth | **people** — identity, keys, invitations | front desk | the queue: *who's waiting on me?* |
| tavla | conversations | parlor | (when it lands) |
| lanli | **meaning** — derived, owns nothing primary | the librarian | (no door of its own) |
| dacru | nothing — it is a door, not a room | the drawer | (a mount, not a screen) |

Everything else stores structure; kurji stores matter — and it is
the **closure anchor**: the service everything points into and that
points at nothing. chunk embeds media ids, tavla will store generated
images there, exports and pins must follow references in
(`talebox_plan.md`, "the first cross-service closure").

The librarian's parenthesis is now doctrine (`docs/lanli.md`, the
shelf design): lanli is not a room — it is a quality of every other
room. You never visit it; you visit the warehouse, the studio, the
parlor, the drawer, and each is smarter than it should be — shelves
among the warehouse's facets, one settle line on home, corrections at
the point of encounter. No island gains a librarian door, an inbox,
or a badge of its wants; the filing room returns only as the sorting
table, a pull surface nothing counts.

## chunk — the studio

Already opens right: the well is a place shaped by your own past
activity. What remains are four named refinements, each hinging on
visual just-rightness — so each gets its playground moment before it
ships (*play before you tokenize*, the hue precedent).

- **Ghost labels** on the left/right click halves: `Edit` / `Open`
  at `opacity = 0.5 × remaining/5`, counted per action separately in
  localStorage — the label dissolves as competence arrives, no cliff.
  On `(hover: fine)` devices a faint tint on the hovered half is free
  scaffolding forever; the labels mostly serve touch.
- **Reveal, not open.** A search result's primary action navigates to
  the *parent's* well, scrolls to the target and pulses it once — you
  arrive as if you'd walked there. Implementation: navigate to the
  parent id with a `reveal=<id>` hint.
- **Ancestry as scent.** Each search result shows its lineage
  (`Projects › House › Plumbing › the thing`) — this often answers
  "where did I put it" with no click at all. The well's breadcrumb
  grows the same full lineage (today it shows only father and Root).
  One mechanism, two payoffs.
- **One sync ladder.** The bottom red/green dot and the Tauri
  bridge's top-right status are rungs of one ladder — keystroke →
  saved locally → accepted by server → synced home. They merge into
  one indicator in the chrome's honesty slot showing the deepest
  satisfied rung: syncing / saved / offline-will-retry / conflict.
  The two-dot state is retired. The slot is the machine itself — the
  always-on-screen gear (`docs/ui/chrome.md` §"The gear is the
  status", ratified 2026-09-06); no dot or badge returns, in any door.

Closed-chunk scent is done: title-dominant, content blurred to a
texture, emoji carrying weight. Don't touch it.

**The undo window — built (2026-09-07).** The owner's "carry
rollback/history into the UI tastefully" rule, in three pieces, none of
them a status surface: a delete leaves a *receipt* on the page you
deleted from (`Deleted "Grocery list"` · Undo · Got it — the
receipt-card pattern, `comps/Receipts.svelte`); `/trash` lists what you
deleted lately with one Restore per row, reached by the quiet `Trash`
at the right of the well's crumb bar and by the drawer's Trash entry;
and the editor's toolbar has a history door to `/history/:id` —
the note's steps back, each opening to what that write changed, `Restore
this` per step, the 32-step/30-day window said once at the top. Restore
is a new version through the ordinary edit door, so undo an undo and
you're where you were. The logic is `pages/history.js`, tested without
a DOM; the doors are chunk's `views/trash`, `chunks/<id>/history` and
`/chunk/history/{id}/{n}` — the same verbs dacru speaks.

## kurji — the warehouse

Not an album, and it must not fake being one: most matter arrives
and is consumed *through other apps*. The web grid is the
warehouse's **front counter**; dacru's mount is the **loading dock**
— two doors, one warehouse, kurji the single place bytes live. A
counter has exactly three jobs, and they are the whole UI:

1. **Find** — search (exists), plus kind facets (Images / Audio /
   Docs / Other — the mime is known) and, inside Images, time
   sections.
2. **Drop** — drag-and-drop anywhere (exists, good).
3. **Take stock** — quota (in the identity popover), what's big,
   and eventually *"is this referenced by anything, or can I toss
   it?"* — an orphans filter. Needs a reverse-reference index
   someday; noted, not designed.

**Kind-aware cells** are the fix for the grid's flatness: images as
thumbs, audio as a tile with duration and a play affordance, PDFs as
first-page thumb *plus filename*, binaries as name + size + kind
chip. Uniform squares of mystery matter were the problem, not the
grid.

**Moments** — the album experience — lands as a *lens inside kurji*:
an images-only view beside All, time-narrated (day sections, month
headers). The family album is a lens on the warehouse, not another
room.

What the counter **refuses**: file-manager features. No folders, no
move-into, no rename trees. Hierarchy is dacru's native talent and
chunk's job (notes referencing media); the counter stays flat with
facets.

## vreji — the observatory

vreji has two readers, and the split already exists in the plan:

- **The safety verdict** — *is our data okay?* — lives on the home
  island's one-line strip (`plan.md`, "Home island"). That reader
  never visits vreji.
- **The observatory** — *does my box live?* — is vreji's own first
  screen. The Dash opens with the story, not the menu: **"Your box
  had a busy week — 6 people, 214 visits, mostly chunk."** Five
  numbers and a sparkline: visits, distinct people, top app, top
  user, countries.

The existing nav (per-service, Ips, Users) survives untouched as the
zoom-ins — overview, zoom, detail. The minimalism survives too: same
data, reordered so the answer comes first and the menu beneath it.

## auth — the front desk

Settled in its own session: `docs/ui/auth.md` — the desk, the
access matrix, the ceremony grammar, the page-by-page pass. The
paragraph that seeded it: nobody browses auth for fun — it's the
ceremony app,
so its home sorts by *what needs a human*: pending node approvals
first (the plan already calls this the one thing that must not be
missable — a joining node is a person staring at "Waiting for
approval…"), expiring invites second, the passive roster of sites
and users last. The queue is the headline; the inventory is the
archive.

## The motion layer — atoms and gears

**Slepau means atoms, and the dots are slepau.** chunk's guest door
already speaks the language (`chunk/Home.svelte`): an open arc — a
big chunk, deliberately incomplete — with seven dots drifting inward
to complete it. That is not a decoration to imitate; it is a
vocabulary to conjugate. The precedent is the hue system: one shared
grammar, per-island dialects, differing by offset only.

**The grammar** — one particle vocabulary: chunk's dot radius, its
stagger (`0.1s × i`), the easing family already in
`web/common/optics/styles/home.scss` (`cubic-bezier(0, .9, .9, 1)`). Those
constants become motion tokens the way `--hue-offset` became color —
*after* the playground, never before. Each island's hue offset colors
its atoms.

**The dialects** — each island choreographs the same atoms by its
noun:

| island | the atoms… | reading |
|---|---|---|
| chunk | drift inward and cluster | a thought forming *(exists)* |
| kurji | settle into a grid | matter finding its shelf |
| vreji | stream past, each leaving a mark | time, recorded — the trace becomes the sparkline |
| auth | pair — two arcs meet, a link closes into a ring | the handshake |
| tavla | alternate sides | conversation *(later)* |

**Two altitudes, one meeting point.** Atoms say *what this app does
with your stuff*; they live at each island's **thresholds** — its
guest-door hero, its empty state, a loading moment. (The empty state
*is* the identity animation: kurji's "No media yet 🌱" is atoms
not-yet-settled.) Gears say *how the apps mesh into one machine*;
they live at the **seams** — the front door, the launcher, the
chrome's mark. The two vocabularies meet in exactly one place, which
plan.md already built: the mark — your island's gear meshing with a
fragment of the talebox ring, in your hue. A gear is what atoms look
like from the system's altitude; they never literally morph.

**Thresholds only** is the whole discipline. At a guest door, "what
is this app?" is genuinely the visitor's question and the animation
is the answer — rule 1 licenses it. Inside a working screen it
answers nobody's question — rule 2 refuses it. That one placement
constraint is the difference between each room having its character
and a theme park.

## The gear dive — entering an island

Tapping a gear in the launcher pushes the camera *into* it — a
container transform; in film grammar, a push-in with a match cut.
The entrance transition made literal: you watch yourself enter the
machine, and the island is grounded inside it forever after. It also
*absorbs the lazy-import latency* (30–220 KB on an island's first
visit) — the second it spends is a second the blank frame was going
to take anyway.

**Choreography (~1s):**

- **0–400ms — the push-in.** Scale + translate toward the tapped
  gear's center; a tilt ramps toward ~45–50° and *never completes* —
  a full 90° would ask the flat SVG to be a cylinder it isn't.
  Stopping short keeps the fiction inside its illusion budget. The
  machine keeps turning throughout — `--phi` advances; you enter a
  machine, not a screenshot.
- **~400ms — the cut.** The gear's face fills the frame and becomes
  the stage.
- **400–1000ms — the dialect.** The island's atoms play in its hue
  while the island mounts behind; the face dissolves onto the
  island's *real first screen*, never a splash. The dive is the
  hallway — the room still owes its right first question.
- **Zoom-out — reverse gears, no atoms.** Arrival deserves ceremony,
  departure doesn't; leaving returns you to the *system*, so the
  system's motif plays.

**Scope: the dive belongs to the gear gesture.** Cross-island
`<a href>` links never tapped a gear — they swap behind the shell's
slab instead (`@stores/cover`). The slab is a loading moment, and a
loading moment is a threshold — so it plays the *arrival's* dialect
in the arrival's hue over the departed ground, the same tuned
choreography from `/play/atoms`. The gear ceremony itself stays the
dive's: on its cover the same dialect plays on the gear's face while
the island mounts behind. Crossings home stay plain — home's ceremony
is the machine's own entrance, already waiting under the fade. If the
per-crossing atoms prove too much on the thirtieth chunk-crossing of
the day, they decay like scaffolding — the slab just goes back to
being a slab.

**The traps, named before the prototype hits them:**

1. **The blur trap** — the one real risk. A CSS transform on an SVG
   rasterizes at layout size *then* scales the texture: mush at
   10–20×. Animating the `viewBox` re-renders vector-crisp but pays
   paint per frame on a many-toothed machine. Likely answer: hybrid —
   compositor transform through the fast middle (blur is invisible
   during fast motion), a crisp re-rendered snap for the landing.
   Rides the viewBox-tween groundwork `Gears.svelte` already plans
   for its layout morph.
2. **One clock.** The component's own header warns: an element with
   its own timeline gets its own epoch, and two epochs grind. Dive
   progress is a value advanced by the *same* rAF loop as `--phi` —
   never a parallel CSS animation.
3. **`prefers-reduced-motion`** → crossfade. Non-negotiable, cheap
   if designed in now.
4. **The webview matrix tax.** 3D transforms + heavy compositing is
   exactly what differs on Tauri's asset protocol — acceptance runs
   under `app stack --bundled`.

**Sequencing — each step pays alone:**

1. **Atoms playground** beside `/hue` — the four choreographies,
   tuned by eye. Pays triple: guest-door heroes, empty states, and
   the dive's stage material.
2. **`Gears.svelte` grows a stage API** — `zoom_to(name, progress)`
   as a pure function of progress, a slot for the atoms overlay, a
   done callback. The shell owns the handoff (old island → stage →
   new island); islands stay ignorant, so the destroy contract stays
   clean. Same mechanism the layout morph wants anyway.
3. **The transition itself** — shell-side wiring: gesture → dive →
   mount → dissolve.

If the 1s test fails taste-wise, steps 1–2 were still worth their
keep — the mark of a safe bet.

## What this refuses

- **Full-screen tutorials and first-run tours.** Scaffolding decays
  at the gesture or doesn't ship.
- **A file manager in kurji's counter.** The loading dock exists.
- **Two status indicators for one ladder.**
- **A dashboard that opens with its menu.**
- **An album app.** Moments is a lens; the warehouse stays flat.
- **Atoms on working screens.** Thresholds only — guest door, empty
  state, loading. Anywhere else they answer nobody's question.
- **Atoms morphing into gears.** Two altitudes, one meeting point
  (the chrome's mark). A literal morph is the theme park.
- **A second clock.** Every motion the machine makes is a function
  of the one rAF loop's progress values.
- **The gear ceremony on every crossing.** The dive is the gear
  gesture's; links swap behind the slab — which plays the arrival's
  atoms, because a cover is a loading moment and loading moments are
  thresholds, but never grows a gear.

## Implementation notes — the route so far

The sections above are the compass; this table is the route's known
state, from reading the code (not running it). Three moves turned
out much cheaper than the philosophy suggested, and the two real
blockers are *decisions*, not code.

| Move | Frontend-only? | Backend work | Open decision |
|---|---|---|---|
| Ghost labels | ✓ | — | — |
| Trash, history door, delete receipts | **shipped** | — (`db::history` was already there) | — |
| Hover tint on halves | ✓ | — | — |
| Reveal-not-open | mostly | maybe none | settled: most recent parent |
| Ancestry scent + breadcrumb | ✗ | search payload + well view | settled: the canonical lineage |
| Sync ladder merge | mostly | one rung in `honesty.ts` | — |
| Media kind-aware cells | ✓ | — (payload has it all) | — |
| Media time sections | **shipped** | — (`created` is in the payload) | — |
| Media kind facets | **shipped** | `CursorQuery` grew `kind` + `sort` (`view::KindFacet`) | settled: Images / Video / Audio / Docs / Other, probe-first with mime fallback |
| PDF first-page thumbs | likely ✓ | verify the version query rasters PDFs (`pdftoppm` is registered) | — |
| Moments lens | **shipped** | — (it's the Images facet: day sections, month headers) | — |
| Orphans filter | ✗ | reverse-reference index | explicitly deferred |
| vreji Dash reorder | ✓ | — (`stats`, `by_user`, `by_ip` exist) | — |
| vreji countries | ✗ | offline geoip database | **ship or drop** |
| auth queue-first | ✗ | `GET /auth/desk` (see `auth.md`) | settled: `docs/ui/auth.md` |
| Atoms playground | ✓ | — | — |
| Gears stage API + dive | ✓ | — | the blur-trap hybrid |

What the research pinned down:

- **The sync ladder is mostly built.** `web/common/utils/honesty.ts`
  is already the merged, tested brain (socket + bridge pending +
  signed-out) — since 2026-09-07 rendered by the machine's hue alone
  inside the shell (`SyncStatus.svelte` survives only on the guest
  page; `docs/ui/chrome.md` §"The gear is the status"). The bottom dot
  (`Status.svelte`) carries exactly one thing honesty doesn't: the
  last-action promise from `stores/status`. The work: teach
  `honesty_status` one transient rung (action in flight / failed),
  render it, retire `Status.svelte` — and reverse the "complements
  Status.svelte instead of replacing it" comment, which is the
  sentence this move deletes.
- **kurji's cells are frontend-only.** The socket sends whole
  `Media` structs — `name`, `type`, `size`, `created`, and `probe`
  with width/height/duration/codecs. Kind detection, duration
  badges, filename chips, time sections: all already in the grid's
  payload. Only the facet *filter* is server-side.
- **Chunks are a DAG, not a tree** (`DBChunk.parents` is a `Vec`;
  multiple parents are legal), so "the lineage" needed a policy.
  **Decided: recency.** Reveal picks the most recently modified
  parent; the rule recurses — at every hop follow the most recently
  modified parent — which yields one deterministic **canonical
  lineage** for the scent line and the breadcrumb, no new state.
  Forks show as `+N more`; the printed path is canonical. Accepted
  side effect: the canonical path drifts as parents are edited — the
  breadcrumb tracks where life is happening, which is the path you
  recognize.
- **vreji records carry `ip, user, id, time` — nothing else.** No
  geo anywhere in the crate. Countries means an offline geoip
  database: new dependency, licensing, an update story — or the
  Dash ships without a map and loses little.

Sequencing that falls out: start with the ✓ rows (each pays alone,
all pure frontend), then the sync-ladder rung, then the facet param.
With the lineage policy decided, chunk's reveal + ancestry work is
unblocked (search payload and well view grow the canonical lineage);
the geoip decision can wait until the Dash reorder ships without it.
