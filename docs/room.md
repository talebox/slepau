# The room — one place for all of it

> **Status: ratified, built (swept 2026-09-11).** The contract the builder
> bench asked a human about, carrying the answers given there: the room merge
> is wanted (the tabs ARE the views), the play room's model is the model (one
> universe, filters narrow it), and **no round trip may sit inside the feel
> loop** — every hover and tap answers in the same frame, persistence rides a
> debounce behind it; built means the merge landed — the delete list is done
> and §5's doors are live — `Filter::Counted`
> (`slepau/kurji/src/db/views.rs:185`), `/kurji/facts/{mine,places}`
> (`slepau/kurji/src/serve.rs:583–587`). This document supersedes the
> un-ratified "fourth room" comments in `Views.svelte`/`Index.svelte` and is
> the contract those files cite from now on.

The one-sentence design: **kurji's web island is one room rendering one
question over everything you own, evaluated locally from a snapshot the box
ships you; the tabs are your saved questions — one of them the room's own,
minted for every owner; the rail is how you change the one you're looking
at.**

## 1. The IA

```
BASE                 → Room.svelte    the room's own view (the listing's `root`), browse mode
BASE/v/{id}          → Room.svelte    same room, that saved question loaded
BASE/new             → Room.svelte    the `+` scratch: blank question, rail open, nothing minted
BASE/views           → Views.svelte   the shelf: manage/rename/delete (no bar link)
BASE/albums/*rest    → Albums.svelte  unchanged — chunk notes are not questions
BASE/attic/*rest     → Attic.svelte   unchanged — a tree walk is not a question
BASE/views/new       → redirect       BASE/new
BASE/views/{id}      → redirect       BASE/v/{id}
BASE/views/{id}/edit → redirect       BASE/v/{id}, rail open
```

- **The room's own view is an ordinary stored view** (built 2026-09-22,
  client half 2026-09-24; the server half is `docs/kurji.md`'s "The room's
  own view — `library`"). Every owner's listing carries **exactly one**
  view with `root: true` — named `library` at birth, the blank question
  (everything you own, both wings), flat, newest, `starter: false` — and
  it is **the marker, never the name**, that says so: names are not
  unique, so a person's own view may be called `library` too, and `created`
  ties are possible. The pure rules are `views.js`'s `is_home`/`home_of`/
  `needs_home`/`pin_home`, pinned in `views.test.js`.
- **`Tabs.svelte`** replaces `LensBar.svelte` everywhere, and it is only the
  tabs: **the room's own view first** — its name read off the record, so
  today it reads `library` and after a rename it reads whatever the person
  chose — then every *other* saved view by name (from the `views` socket
  sub), then **`+`**. The home view is pinned by `pin_home` and **excluded
  from the rest**: the server sorts the listing by `created` ascending, and
  the home view is the newest on a migrated box, so a row drawn as "home,
  then every view by name" would draw it twice, last. A listing that
  arrives with no `root` view is not this build's contract: the row
  **re-asks** (once per listing) and never promotes a view or invents one.
  Nothing sits to the tabs' right — the row scrolls, and the active tab
  stays visible. A tab's tooltip is its **own name** (`title={view.name}`,
  the record's), so no tab wears a special word. The prototype's twelve
  lines (`play/Strips.svelte:1170–1184`), grown a database.
- **The bar has one grammar** (rewritten 2026-09-21 — the owner's
  "everything on that top bar is YUK"; the tools and the places were cut
  2026-09-22 — "still too cluttered"). One height (`2.5em`), one baseline
  (all `align-items: center`, text at `1em`/`line-height: 1`, glyphs
  `1em`), one gap scale (`2px` seam between tabs · `0.25em` between a tab's
  name and its pencil), and two treatments:

  | kind | treatment | who |
  |---|---|---|
  | a **view tab** | a segment of the bar's own bottom rule — 2px `--selection` underline when it is the question you are looking at, bold and bright; never a box | the room's own view · saved views |
  | the **pencil** / **`+`** | a 1.6em/1.8em box of its own — the pencil inside the active tab (the one control inside a control, it toggles build/browse), `+` at the tabs' tail so it can't read as part of the last tab's name. The pencil is **drawn** (an SVG path), not the ✎ dingbat: U+270E falls back to whatever the reader's system has, and the owner's crop caught it as a paperclip | the active tab · new view |

  The active tab's underline is a segment of the toolbar's own border
  (`padding-bottom: 0`, all four rooms), not a line floating above it. The
  bar is one row at every width — the tabs scroll, the active tab stays in
  reach, and a soft cast off the bar's right edge says when more live
  off-screen. The rail's pane (build, ≤56em) keeps the
  shell's corner off its **left**: the head (`Rail.svelte`) is indented by
  `--gear-notch-w` (40px at 390 — the corridor `docs/ui/chrome.md` gives the
  gear), and the pane's top padding is its own plain 0.6em. The pane starts
  *below the toolbar*, which eats 93.9 of the corner's 128.2px height, and
  the head is the only block left inside that band — the first full-width
  row is the Words section, 111.7px below the gear's bottom edge — so
  nothing below the head owes the corner an offset. The old shape instead
  padded the whole pane down by `.notch-drop`'s formula — 128.2px of dead
  air over the head (its first row's top 231.7px → 103.5px at 390x844,
  measured 2026-09-22) — because the corner clipped the head's first rows:
  the name field read "ame it to keep it", and the sentence "verything" on
  the one-row-toolbar sheets where that row reaches into the corner. The
  values are this bar's own: there is no repo-wide type ramp to join (none
  exists), and inventing one is the owner's call, not a redesign's.
- **`BASE` is the home view's own address**: the room resolves the
  listing's `root` view, sets `view_id$` to its id and loads its stored
  question — so a narrowing, a layout, an order or a rename persists
  through exactly the path any other view's does. **`BASE/v/{root_id}` is
  the same room and the same view**: both work, and nothing redirects — the
  bare route stays the stable front door a bookmark wants, and the id
  addresses the same record for anyone who wants it. Until the listing
  arrives the bare route is a spinner (the pull's own failure sentence wins
  over it), never the `+` scratch.
- **`+`** goes to **`BASE/new`** — a blank question, the rail open, and
  **no server mint until the person names it** (the name input in the rail
  head is the save affordance: `create_view`, then `navigate(v/{id})`).
  **Naming mints what the head counted** (2026-09-23): a typed tail is a
  filter the moment it is typed (`engine.js`), so the mint crystallizes
  it into the librarian's own words — the same condition Enter writes
  (`views.js`'s `type_words`), deduped by `word_of`'s lower case — and
  the clock the question reads rides the record (`View.clock`), so the
  count cannot jump at the naming gesture and a When-clock pick cannot
  read as saved and reset on reload. The `is_fresh_untouched` mint-on-New
  dance and the abandoned-draft courtesy delete are gone. `BASE/new` is
  the **only** place `view_id$ === null` (`store.js`): the scratch
  question, nothing loaded, nothing saved. While it is on screen no saved
  view is, so the `+` box wears the active mark.
- A **saved view auto-saves**: edits PATCH on one trailing debounce (800 ms).
  The debounce is persistence etiquette only — nothing on screen waits for it.
  **Every write carries the version it was written from** (`at`,
  `View.edits`) and a view that moved under it refuses the whole PATCH
  with `409` and one sentence — *"The view moved while we were asking —
  try again."* — never laid over a newer question. A `409` re-reads and
  says so, and **never re-sends**: the question stays pending as
  *narrowed — not saved* until the person's next edit writes it from the
  record the re-read holds. Weather (a 429, a 5xx, a transport) is
  retried **once** by the loop that owns it, never by a keystroke. The
  refusal's sentence reaches the person in words (the rail's line, and a
  notification even if they have already moved to another view). A close
  or reload inside the debounce flushes on `pagehide`, `keepalive` on the
  wire, so the tail is not lost with the page. **A second tab is followed,
  not only refused** (2026-09-24): every view write pings `views`, and the
  listing the room already holds (`list$`) carries the moved record — an
  un-edited room adopts it, its question included (`save.js`'s
  `listed_record`), while a room that owes a question (an edit not yet
  written, a write in the air, a question left pending by a `409`) keeps
  its own and lets the *narrowed — not saved* line stand. The
  home view is a saved view like any other here: membership, layout,
  order and the fence all persist, and the ✎/name field is the record's own.
  The only thing it cannot do is be deleted — `DELETE` answers the door's
  **409** sentence, shown as given if it ever reaches a screen, and the
  shelf renders no Delete control for its card.
- **A view holds its question** (the owner's ruling, 2026-09-22):
  exactly what the membership answers, minus the fence's `out`. Every
  filter keeps its say — no filter is above another, and the fence least
  of all. `fence.in` is the **record** of a drop (the told the drop
  wrote, the sentence the person got, `unin`), never an exemption; a
  dropped-in file is in the view because the drop made the question
  true. A drop whose view still denies the file is answered with a
  sentence, never a silent nothing. The grid, the head, the rail's
  count line and the shelf's card are one set, and it is the server's
  `resolve_view` too.
- **Getting "everything" back** (the home view can be narrowed like any
  other, so the gestures have to exist, and they are the ordinary ones):
  tapping the **active tab's name** reloads the *stored* question
  (`Room.svelte`'s `home`) — dropping the transient narrowing and the
  typed tail, writing nothing — and a fresh landing on `BASE` reads the
  same stored question, so a reload cannot keep a narrowing nothing saved.
  (The field's own `clear`, in its nothing-matches state, is the same
  reload — `Room.svelte`'s `clear_question`.)
  The rail's **`clear`** is the other half: it starts the question again
  (`empty_membership`, tail dropped), which for a view is an ordinary edit
  and lands through the same 800 ms PATCH — **that is how a narrowing the
  person actually saved is undone**, home view included. So the rule is:
  *the active tab's name drops what was never saved; `clear` saves
  "everything"* — and the way back never depends on remembering what the
  question used to be.
- **`ViewPage.svelte` is deleted**; its drop-to-fence moves onto `Room` and
  fires whenever a view is loaded — the home view included (a drop onto the
  home view uploads and fences `in`, the same etiquette as any view's).
  **`ViewBuilder.svelte` and `ViewGrid.svelte` dissolve** into `Room` +
  `Rail` + `Field`.
- **Two grid modes, one honest signal**: rail closed = **browse** (the
  room's justified photo flow, view transitions, big cells); rail open =
  **build** (the dense measured field, 34/40/46 px cells — the field of
  meaning you paint). The ✎ on the active tab toggles; the density says which
  activity you're in.
- **Pictures ask late, and a wait is not a failure** (FEEL-2,
  `docs/ui/audit_feel.md` §3.2/§3.3). A browse slice is up to `STEP` — 240
  tiles — and mounting every tile's picture asked the picture door ~142 times
  before a person could look around (the owner's own box: 356 asks in one
  second). A cell's picture now mounts only when the cell comes near the
  screen: `Near.svelte` holds a tile's `Media`/attic `Thumb` back until an
  `IntersectionObserver` at `ASK_MARGIN` (`lens.js`: `"100% 0px"`, one screen
  each way) says it is near, then latches — and until then the cell wears
  **the member's own tile**: the kind's glyph on the kind's own quiet ground,
  or, for the kinds with no glyph of their own, the name's extension. A cell
  that has not asked is itself, never a hole.
- **The lens's marks ride over the picture, and the picture rides in a
  layer of its own** (2026-09-25). `Near.svelte`'s wrapper says
  `z-index: 1`, so the member's own tile stays the ground the picture
  lands on — and a mark the lens paints on the cell (the wash, the person
  dot, the date caption) is a plain positioned sibling of that layer, so
  it paints *under* the picture unless it out-ranks it (`Field.svelte`'s
  `z-index: 2`). It did not, and the owner saw the shape of it in the
  tree: the loose rows — records with no place, so the field's own cells —
  showed their photos bare while the same folder's minis lit, because a
  mini has no wrapper to hide behind. Both numbers live in two files;
  `lens.test.js` reads them back and fails if the two drift.
- **The flat field renders a band around the screen** (FEEL-3,
  `docs/ui/audit_feel.md` §4). Build's field used to mount a fixed 400 cells
  of whatever the question held, and every keystroke and every cut frame
  re-rendered all of them; at 449 records that was the drag's stutter. The
  field is **windowed** now: the rows within a band of the pane's own scroll
  — `WINDOW_GRACE` (2) screens of it each way — are the DOM, and two
  full-row spacers carry the rest as tracks. The rule is `lens.js`'s
  **`window_step`** (pure, `lens.test.js`; the cut itself is `window_of`),
  and the band is **held**: it is laid again only when the viewport comes
  near its edge, a `WINDOW_STEP` (half a screen) at a time, so a full screen
  of scrolling moves the slice once or twice, never once a row — and the
  rows the hand is about to reach are already mounted (the owner's scroll
  report: blank → glyph → picture read as three phases because every cell
  was mounted exactly as it became visible, and blanked by
  `content-visibility` until it painted). It is cut on row boundaries on
  purpose: the columns, the row height, the grid's scroll height and the row
  every visible cell lands on are exactly an unwindowed field's, so nothing
  about the layout is approximated. The whole list is reachable by scrolling,
  so the flat field has **no `show more`** left to offer; the tree keeps its
  own (its boxes span tracks up and down the grid, and its cells are the
  boxes' own sampling). What does *not* change: the lightbox walks the
  question's own order (`Room`'s `display_ids`, not the window), a cell's
  click and the drag/drop targets are the cell's own, and `Near` keeps every
  mounted cell's picture honest at the seam — a cell that mounts asks, and
  one that scrolls out does not ask again until it is back. Taking a record
  out of a view **is not the cell's verb**: the per-cell × sat under every
  picture (`.near`'s z-index) and read as noise, so it is gone — removal is
  asked for on purpose, through the rail's fence and the browse selection's
  own `SelectedButtons`.
- **A derive is not a failure, and a grid cell never holds a connection.**
  `Media`'s placeholder is `lens.js`'s **`tile_wait`** (pure, pinned by
  `lens.test.js`): a wait while the door is building it (`building` — its
  `202` + `Retry-After`) or one that outlasted `SLOW_MS` (400 ms), the
  member's own tile under it and no spinner; in `grid` the sheet is
  transparent and the state is **motion, not a word** — the house's arrival
  sweep across the tile (`docs/ui/interiors.md`: form carries the meaning). At
  the field's 34–46px cells there is no motion at all: the tile is its own
  mark and the field says its state in the head line — hundreds of tiny
  sweeps are noise and paint for nothing. A cell that has not asked yet is
  its own tile and nothing else: a record outside the flow's rendered slice
  is not on screen at all, and one that scrolls in wears the mark (with the
  placeholder silent for the first `SLOW_MS`) until its picture lands.
  `Couldn't load — retry` is kept for the one thing it is for: a door whose
  last word was a real refusal. **A slow answer may never wear the failure
  sentence** — the same order of branches the shelf learned in K4 of
  `docs/ui/audit_kurji.md`. The principle standing over this bullet is
  **Show, don't tell.** (`docs/ui/interiors.md` §The vocabulary, the owner's
  ruling 2026-09-25): a cell with no picture shows its own placeholder — the
  kind's glyph and a quiet motion cue — never the browser's broken-image
  mark with the file name standing in as `alt`.
- **A grid cell asks the rung its box lands on, and the thumb door never
  holds** (the owner's cold-scroll report, `docs/matrix.md` 2026-09-23). The
  attic wing's picture is a `Thumb` (`Room.svelte`, `Field.svelte`), which
  measures its own box and asks `thumb_href` at `attic.js`'s **`thumb_max`** —
  the side of the square with the cell's own area at the screen's density,
  snapped down the planner's ladder (125/250/500) — so a 170px phone cell asks
  a 250 build where the door's default made every cell wait on 500², and the
  widest legal cell asks the gallery's own 500. The **counter** wing's counted
  cells, which ride `Media` rather than the thumb door, scale the same way
  *(2026-09-25)*: their query is `utils/media.js`'s **`poster_q_box`** — the
  poster path's mirror of `thumb_max` over the rungs a poster may name
  (`poster_rung` over `IMAGE_LADDER`, 125/500/1000/2000, every one a policy
  rung) — so the field's 34–46px tiles ask `125_2` where they used to ask the
  gallery's `500_2` (30–50× the pixels their box can paint, 400 of them held
  decoded), and the key is warm for the page that is about to ask it. A box
  past the dense cells keeps `poster_q`: the browse flow's 170–270px rows ask
  its 500 and their `sizes`-driven srcset picks the same 500/1000 as ever, so
  nothing there gets blurrier. Cold looks **queue**: `attic::thumb` is a
  grid's door and every one of its asks answers `202 + Retry-After`
  (`Wait::Cell`), the probe honours that header exactly and is bounded by
  45 asks / 90 s, and the cell shows a coming picture as *motion* — the
  glyph plus the arrival sweep, no word (`docs/ui/interiors.md`). The
  viewer's own hold lives at `media_get` only (`dbs`'s `wait::media_wait`): a
  *grid rung* there — the gallery's `500_2` and below, the dense tile's
  `125_2` among them, what every poster ask names — queues too; the stage's
  own looks (the bare default's `2000_2`, a
  video stage's `1000_2`) are one picture a person opened and hold, exactly
  as they always did. An `<img>` is never handed the door's URL: the probe
  fetches, and only a `200` becomes an element (`alt=""`), so the browser's
  torn glyph and the file name as a failure message cannot be painted at all.
  A `204` is the glyph *still* (silence is the claim), a `404` empties the
  cell, a refusal shades it — ruled by `Thumb` and painted by the cell's own
  elements, **zero added nodes per cell**.
  *(2026-09-25)* The rung the cells ask is **warmed before the grid mounts**:
  the snapshot door the room draws those cells from (`GET /kurji/facts/mine`)
  queues `attic::THUMB_SMALL` for the ids it is about to answer
  (`attic::prewarm_thumbs`, the door's own key, background priority) — the
  page's demand signal, the same shape `socket::prewarm_page` has, never a
  whole-library sweep. Before it, every attic cell of a library that grew by
  ingest was one cold derive at `INITIAL_VERSIONS`' image entry not naming
  the key.
- **The browse flow is windowed too** (same wave). `shown_count` still grows
  by `FLOW_STEP` as the scroller nears its bottom (the feel the flow always
  had), and the rows that leave the top collapse into the flow's own
  `padding-top` — exactly their measured height (`lens.js`'s **`flow_step`**,
  pure, `lens.test.js`) — mounted again, newest block first, when the hand
  comes back. The field's held window (`window_step`) is the precedent; the
  flow's rows are the DOM's own (a justified row has no column count to
  compute), so the measurement is the DOM's and the rule is pure. A
  1,085-tile scroll ends
  with ~306 mounted cells, not the library: no jumping (the spacer is the
  rows it replaced), no re-asking a settled tile (the component's session
  map keeps a `204`/`404`; a picture comes back from the browser's HTTP
  cache), and the mounted cells carry the only observers and decodes there
  are.
- **A drop is its own demand signal.** A file that arrives by hand queues the
  record's own policy rungs the moment it lands (`socket::prewarm_page` in
  `media_post`; `docs/kurji.md` seam 1's 2026-09-22 amendment), so a fresh
  drop's tile paints from a pre-warmed rung instead of waiting out a cold
  derive. Bulk ingest still mints nothing on its own: that is the tree's door
  (`/kurji/ingest/*`), not the hand's.
- **On a sheet ≤56em the field behind the rail is not rendered**
  (`.split:not(.phone-field) .gridwrap { display: none }`): the rail's opaque
  pane covers it completely there, so an open in the build pose asks nothing
  for it (measured: **119** picture asks with the pane up, before → **0**
  after). The ▤ brings the field on screen and its near cells ask then.
- **One shape picker, and it is the rail's.** A layout (`flat` · `by-date` ·
  `by-person` · `by-kind` · `group-by` · `tree`) is a property of the
  question, and the rail is the room's one place to change the question
  (`views.js`'s `SHAPES`, `Rail.svelte`'s select — every option's note
  reaches a person). The grid's own `Flat | Tree` seg is **gone**: it was a
  *local override* (`Field.svelte`'s `picked`) — it wrote nothing, it reset
  itself whenever the question's layout changed, and with the same two
  words it meant something different from the rail's select. Two controls,
  one setting, two meanings. The cost, said plainly: with the rail closed a
  tree view can be read only as a tree — browse reads, build writes, and
  every other question edit (order, floors, chips) already needed the rail.

## 2. The snapshot — the box ships you your own facts

The client pulls one snapshot per session (module-scope cache; re-pulled,
debounced, on `media` and `tree` resource pings and told writes — an
**ingest's** pings no longer re-pull it: they ask the runs door and, on the
naming leg, refresh the facts alone, `docs/ingest_status.md` §6):

| door | serves | shape |
|---|---|---|
| `GET /kurji/facts/mine?after&limit` | every owned record's local facts, bar the ones still crossing | rows `{id, b3, name, kind, size, created, taken?{ts,confidence}, arrival?{how,batch?,path?}, counted, w?, h?, dur?}`, paged ~10k, `more`, and — **first page only** — `arriving?` (records still crossing) and `now?` (the box's clock, unix seconds) |
| `GET /kurji/ingest/runs` | the runs the asker's own records belong to (`docs/ingest_status.md` §6) — the run card's own ask: one request, one `owned()` walk, no facts pages and no places walk | `{runs: [{run, files, crossing, bytes, first, last, plan_files?, plan_bytes?, verdict, seen?, receipt?{host,path,hash,size}}], now}` — newest first, at most 8, owner-scoped |
| `GET /kurji/facts/places?after&limit` | where those records sit, pulled lazily (tree layout, machine strip, mtime clock, the resolve readout) | rows `{id, paths:[..], mtime?}`, `more`, `next?` |
| `GET /lanli/marks` | the librarian's own scores, word-major | `{words: [{word, kind: label\|person\|event\|shelf, marks: [[id, score, told]]}], colours: [[id, anchor, purity]]}` — owner-scoped, floored at 0.01, scores 2 dp |

**A pull is one of four states, and a spinner is never the last word.**
The rule is `snapshot.js`'s and it is pure: `pull_state({snap, started, err})`
reads `idle` (nobody has looked — an island that never opens the room),
`loading` (a pull is out, nothing has landed), `ready` (a snap is on screen,
whole or partial) or `failed` (nothing to show, with a sentence beside it).
A landed snap **beats an error**: page one may land and page three fail, and
the honest screen then is the partial library, never a failure notice over
it. The same module holds the latch's own clock — `pull_open` with
`pull_expired` and `PULL_DEADLINE_MS` (30 s, the doors' own request
timeout) — because **a failed pull must not latch the door shut for the
session, and neither must one that never settles**: past the deadline the
room stops waiting on it, says `PULL_TIMEOUT_LINE`, and the next ask may
pull. `store.js` is the thin shell: `pull$` carries the state and the
sentence, and `pull_wanted` (set the moment somebody asks for a snapshot)
is what lets a ping heal a failed first pull while an island that never
opens the room still pays for nothing. `Room.svelte` and the shelf render
it; a failed pull also stops the shelf's counts reading `…` forever — they
wear a dash, and the quiet line above the cards says why.

Sizes are known: 10 k records ≈ 1–3 MB facts + 0.7–1.5 MB marks raw, 5–10×
smaller compressed; the play room already swept 30 k records synchronously.
First paint renders as pages land. Scale seam (≥100 k): move the sweep to a
worker, then consider WASM/vectors — named, not built.

**A page costs its own size, and `places` pages a range of ids.** Both doors
walk the asker's ids in order and stop at the page — never the corpus. For
`mine` that reads the obvious way: `limit` rows, resume from the last one
while `more`. For `places` it doesn't, because a row exists only where a
tree names the record: a page examines the `limit` ids after `after` and
answers however many of them are placed, which on a box of drops is often
far fewer, sometimes none. So **`more` can be true with an empty `rows`**,
and the cursor to resume from is `next` — the last id *examined*, which
runs ahead of the last row — never the last row's id. A client loops while
`more`, advancing by `next`. (Before this, one `places` page walked every
tree entry twice and built a path string for every record on the box; a
263 k-record box spent that on each of the fifty-three pages a snapshot
pulls, 408'd every one of them, and stopped answering anything else while
it tried.)

**Still crossing sits out.** dacru sends a run's content first and its
paths last (`docs/anchor.md` §ingest), so between the two an ingested
record holds its bytes and nothing else — no place, and no name, because
the name comes off the tree leg. There is nothing the room can say about
such a row, and a real home ingest makes tens of thousands of them at
once, which is a library of junk crowding out everything that did arrive.
`facts/mine` leaves them out and says how many in `arriving` — **on the
first page and no other**: the count is a pass over everything the person
owns, and re-stating it on every page of a big box is exactly the cost that
hung one. The client keeps what page one said (`fold_arriving`), so a line
drawn from it still can't flicker while the snapshot pages. A record joins
the moment its leg names it. A drop is never this (it carries its filename on the door), and
neither is a record from before the arrival stamp — only an ingest names
its content after the fact.

This is the same idiom the door already had for a record that doesn't know
its full hash yet: sit out until you can answer, rather than answer with
nothing.

**A run's own end state has its own small door.** One row per distinct
`arrival.batch` — `{run, files, crossing, bytes, first, last, plan_files?,
plan_bytes?, verdict, seen?, receipt?{host,path,hash,size}?}` — carried by
`GET /kurji/ingest/runs` (`docs/ingest_status.md` §6), with the counts
derived from the asker's own records on one walk and the verdict derived
from the box's small per-run state (`slepau/kurji/src/db/plans.rs`):
`done` when a receipt landed, `sent` when the caller announced its end
(`POST /kurji/ingest/end`) or the announced plan is met, `stopped` once
the box has not heard from the run for its quiet window (20 min by
default, `slepau/kurji/src/db/plans.rs`'s `DEFAULT_RUN_QUIET_SECS`), else
`live`. **`crossing` is never a gate** — a `done` run with hundreds of
unnamed records is the normal shape, because dacru files the naming leg
last. The `now` beside the rows is the **box's** clock: every stamp above
is in that unit, so the card's news window and its "quiet for 4m" are
subtractions of two box readings, never the browser's clock. The door is
where the card is fed; the facts page carries none of it, so one number
never has two sources. An old box has no such door and the room simply
shows no run card.

An ownership note that is also a truth note: the rows are derived from
the **asker's own** records, and the receipt's bytes are openable through
the owner-gated blob door (`/kurji/blob/<hash>`) — so a "Done" card can
say where the receipt is without opening anybody else's business.

**Honesty rule.** Local evaluation must equal the server's answer for
everything it evaluates: same grammar (flat three groups + folders), same
floors (`certain 0.80 · likely 0.60 · maybe 0.01` — `kurji/db/views.rs:674`,
`lanli/judge.rs:65`), same scores (lanli's own, told/rule = 1.0). What the
snapshot cannot answer is **settling, never guessed**:

- **Semantic text / near**: the live grid gates on the literal claim first
  (substring over name + the record's own mark-words, score 1.0 — "literal
  beats near"), and the box's scored set folds in when `POST /lanli/members`
  answers (debounced ~300 ms, cached per word). The ask rides the island's
  one lanli bucket (`lanli.js` → `snapshot.js`'s `ask_sets`):
  while the door is refusing it does not leave the client at all, so the
  Words tail and the rail's tones (`POST /lanli/colours`) never spend the
  bucket a lightbox walk's `/lanli/about` needs. Counts wear `…` while a
  dimension settles; nothing is invented meanwhile.
- **The word strip's cut is the nearest thing to a floor on `near`, and it
  is a person's hand** (2026-09-23). A word is either the librarian's own
  words (`text`, §4) or the correlation bar — a `near` word clause whose
  `threshold` is the cut, already a field on the view wire, so a saved view
  remembers it with no new field. The island asks `near` at the widest cut
  it has (`snapshot.js`'s `lanli_clause` sends `threshold: 0`, where a
  cosine of zero is not a hit — `near.rs:660`'s `score > 0.0`), so the cut
  slides against the landed map with **no second ask**, exactly the trade
  `min: 0.01` already made for text. The local floor is the door's own rule:
  a cosine at or above the cut is in, and a **name-literal hit is in at any
  cut** (`near.rs:652`'s `literal ||`) — lanli keeps it, so the room must,
  and both sides read it through the room's literal claim (name + the
  record's own mark-words). The cut is a cosine, never a detent: `certain`
  over a word seed would answer nothing (`docs/kurji.md` item 10). And
  **no fixed cut is right for every word** — the strongest thing that must
  not answer sat at 0.088 and the weakest that must at 0.131 — which is
  the whole reason the floor is a hand on a distribution and not a number
  shipped in a constant.
- **mtime clock / machine / tree / places spread**: absent until the
  whole `facts/places` walk lands; the When strip's Touched clock says it
  can't read rather than reading another clock. A walk that stopped short
  — a failed page, an early end — is a **state with the door's sentence**
  (`snap.sources.places`), never a zero count and never a silent "0
  places".
- **One answer state per source** (2026-09-23). `snap.sources` says, of
  each of the three reads, whether it **landed** (wholly), is **loading**,
  came back **partial**, or **failed** — with the box's own sentence
  beside the last two. `facts` is the paging walk's own end: the
  `facts/mine` door states **no total** (`facts.rs`'s `MinePage`), so a
  pull that stopped early is `partial` and the count line's `of N` is
  `…` rather than the pages this session happened to pull; a walk whose
  very first page died is the pull's own failure (`store.js`'s
  `pull_state`). `marks` is `GET /lanli/marks` succeeding vs failing:
  **a failed read is unanswered, not an empty vocabulary** — the
  marks-judged clauses settle, **every** strip's numbers read `…` (a
  settling clause makes every scoped count a bound, §4), and a surface
  says the door's sentence, never a confident zero for
  every label, person, event or shelf. `places` is the tree walk above.
  A read that failed after something landed is a state on the snapshot —
  the honest part of the library with the sentence attached, never a
  throw over it.
- **One state per word-set, too.** `snap.sets` holds a `Map` when the
  answer landed, `null` while an ask is out **inside its deadline**, and
  `{refused: <sentence>}` for a definite no — the door's own words, or the
  deadline's (`ASK_TIMEOUT_LINE`, carried with `again: true`). The two must
  not read alike: a wait says what it is waiting on, and a refusal says
  what came back. **The wait is bounded** (`snapshot.js`): an ask past
  `ASK_DEADLINE_MS` (20 s) becomes that definite answer, so no `…` outlives
  the deadline, and the one re-ask it is owed (`ASK_TRIES`: the first ask
  and one more) leaves only from the settling loop's own wake with
  `lanli.js`'s bucket open — never off a keystroke, never a tight loop.
  `snap.asks` is the bookkeeping (`key → {at, tries}`): `expire_asks` reads
  it each pass, `owed_sets` tells an owed re-ask from a spent one, and
  `ask_wake_ms` says when the loop must wake.
- **An unreadable clause answers nothing** (§3): a kind, window, clock,
  seed or detent word this build doesn't speak — or a payload in a shape
  the wire never had — is the box's own sentence (`views.rs`'s
  `Filter::unreadable`, verbatim), never false and never vacuously true.
- **One source of truth for asks** (2026-09-23). A `/lanli/members`
  answer is about a **corpus** — the snapshot's own `facts` and `marks`
  maps (`snapshot.js`'s `same_corpus`). It lands only while that corpus is
  still the live one; a fresh facts page or marks read retires every
  answer asked before it (the settling loop re-asks the question's own
  words), a re-pull carries no old sets over its new corpus, and no page
  of a pull primes the module cache — so an ask in flight is never handed
  a half-pulled snapshot, and a landing can never rewind one.

`docs/kurji.md:684–686` ("per-record strength is absent and not faked")
updates, not inverts: strength is still never *invented* — it is now *read*,
because the marks a client holds are the librarian's own numbers.

## 3. The engine — `engine.js`, pure, tested

One synchronous sweep, the play prototype's, over the real grammar:

```js
sweep(snap, question, exclude) → {
  ids,                    // held, ordered (newest | closest) — the question's answer minus `exclude`
  total, settling,        // settling: every dimension (and read) that answered nothing
  why,                    // settling dim → the box's own sentence, where it isn't a wait
  sources,                // {facts, places, marks} — each read's own state: landed | loading | partial | failed
  excluded,               // question-matching records the view's `fence.out` kept back
  strips,                 // per dimension: word → {count, add} scoped all-but-own-dimension
  detents,                // filter_key → [n≥0.80, n≥0.60, n≥0.01] cumulative, scoped
  hist,                   // {from, to, buckets[48]} scoped all-but-date, per clock
  undated,                // {taken, created, mtime|null}
  strength,               // id → score: lanli's closest formula (mean of per-clause bests)
  conf,                   // (id, filter) → best score — rings and washes
  spread,                 // {places|null, loose, undated}
}
question = { membership, q, clock, order, layout }   // q = the live tail, transient
exclude  = fence.out    // the view's own subtraction: a view holds its question, minus this
```

- **The grammar is `views.js`'s, exactly**: `all_of` AND, one `any_of` OR
  owned by one dimension, `none_of` NOT, `folders` union on top,
  `folders_out` subtracted (new, §5). No play-ism survives where it disagrees
  with the wire.
- **The live tail is a filter the moment it's typed** (play `:284–296`): it
  gates the grid, carries its own detent row, prices every strip — Enter only
  buys it a durable pill. Typing is a direction again.
- **Closest** mirrors lanli's rank (weighted mean of per-clause bests at the
  0.01 floor, unranked absent) so the web's order and the mount's order are
  one order.
- A chosen filter whose word-set hasn't landed **excludes nothing and says
  so** (`settling`), exactly as the server's `complete:false` refuses a
  subset. A set the box **refused** is not a wait: `why` carries the door's
  sentence, and a surface says it rather than "still asking".
- **A clause nobody here can read settles the whole question**
  (2026-09-23, `views.js`'s `read_filter` + `FILTER_KINDS`). The server
  refuses a view whose membership holds a filter this build can't read
  (`Filter::unreadable` → `count: null, members: null`), so the room may
  not judge a member false: an unknown kind, window, clock, seed kind or
  detent — or a payload in a shape the wire never had — settles its
  dimension, vacuous for its group's polarity. The grid stays the honest
  superset (a wait is not a failure: no cell is hidden), `none_of` never
  becomes "the whole library" as a *number*, and `why` carries the box's
  sentence. It applies to all three groups.
- **The reading is pinned by one corpus both languages answer to**
  (2026-09-23). `config/view_membership_vectors.json` — the pattern
  `config/note_vectors.json` set for the note format — holds cases of
  records, a question, a stub librarian's answers and the held set;
  `web/apps/kurji/parity.test.js` runs it through `sweep`/`sweep_cold`
  and the server's own resolve runs the same file through
  `DB::resolve_membership`/`DB::resolve_view`
  (`slepau/kurji/src/db/parity.rs`). Every case must answer identically
  on both sides; a declined one must settle here — with the box's own
  sentence where the clause can't be read — and may not produce a number
  on either side. The constants this file and the server keep twice
  (`WINDOW_SECS`, `FLOORS`, `NEAR_CUT`) are pinned by behaviour, never by
  a copied number: a case puts a record exactly on the edge and one just
  outside it. (`NEAR_CUT`'s Rust copy is lanli's, and is asserted against
  the corpus's cut table directly there — kurji applies no cut to a
  `near`.) The corpus's own `doc` array is the contract text.
- **Settling carries why** (2026-09-23). `settling` is the list of words a
  screen names — `settling_line`'s own table: words · similar · machines ·
  touched · folders · the library · places · the librarian; `why` is the
  sentence for the ones that are not a wait. A settled sweep still carries
  `sources`: a local filter can be answered while the librarian never was,
  and the marks-fed strips say `…` all the same.
- **One read of a filter** (2026-09-23). `views.js`'s `read_filter` (the
  `FILTER_KINDS` table, one row per kind: its fields, how its payload
  normalizes, which part of the snapshot judges it, whether it needs a
  `/lanli/members` ask) is the one door every key and every cache goes
  through — `filter_key` (chip identity, the detent and the cut aside),
  `filter_sig` (`question_key`'s part, the detent and the cut included),
  the `/lanli/members` cache key and `need_sets`' skip. Two spellings of
  one question are one key; two questions are never one key.
- **One answer per question** (FEEL-3): `sweep(snap, question, exclude)` is
  memoized per snapshot, keyed by the question's own parts — **`question_key`**,
  exported and the same key `rail.js`'s strips memoize under. The key carries
  the membership's three groups and two folder lists (each filter's type,
  word, detent and payload: a near seed's threshold, a date window's
  clock/from/to/within), the typed tail, the clock and the order, the pinned
  `now` **only when the question rolls a window** — a `date_range` carrying
  `within`, whose edge is `now - WINDOW_SECS[within]`; the record clocks
  (`taken`, `created`) and the tree's `mtime` are stored stamps, so a question
  that names no `within` reads no clock and its answer may not turn over with
  one — and the view's own
  `exclude` (`fence.out`, an id set, sorted). The groups' and folders' *order*
  is sorted out of it because no judgement reads order (AND/OR/NOT over a set,
  `under_any` over a list), and `layout`/`group` are **not** in it because
  the sweep never reads them — the field and the rail do. A memo that
  answered a changed tail, a changed cut, another clock or a new snapshot is
  a wrong answer, not a slow path: `engine.test.js` holds every memoized row
  against `sweep_cold` (the sweep's own pure body) over questions that
  differ in exactly one part, and pins that the view's own `exclude`
  (`fence.out`) is one of the sweep's key parts — a fence never adds a row
  the question didn't answer, and a shared sweep is never written. The
  snapshot's immutability
  (`snapshot.js`: every fold a new object) is what makes the per-snap
  `WeakMap` safe — the same contract `literal_set`/`machines_in` already
  lean on. `offer` is memoized per snap the same way; the returned objects
  are shared and are read-only (`sweep`'s `ids` is never sorted in place).
  The bound is a working set (8 questions per snap): a gesture's own
  questions, not a history.

## 4. The rail — play's, faithfully, on the engine

`Rail.svelte` is the extraction of `ViewBuilder.svelte:657–996` plus the head,
re-based on the sweep. Its contract: **takes `question` + `sweep` (+
snapshot-derived offer), emits `change(question)` — it owns no grid, no
network.** Everything below is play's spec, carried over at its exact values:

**Colour** (§1.8 item 1 — the headline):

| surface | value |
|---|---|
| strip `--sc` | Words `hsl(50 70% 55%)` · People `hsl(330 60% 60%)` · Places `hsl(265 55% 62%)` · Shelf `hsl(150 55% 55%)` · When `hsl(35 80% 55%)` · Kind `hsl(205 60% 55%)` · Arrival/Machines `var(--text-muted)` |
| kind chips + lens + glyph | image 205/72 🖼️ · video 282/62 🎬 · audio 152/58 🎵 · document 34/78 📄 · text 58/52 📝 · archive 18/48 📦 · code 320/55 ⌨️ · other 220/8 ❔ — **one table** in `lens.js`, chips and grid agree |
| shelf traffic light | keep 150 · tuck 45 · system 0 |
| vocab chip type hue | label 265 · person 330 · event 190 |
| person hues | evenly spaced, `i·360/N` over the snapshot's people, 60 % sat — dot, chip, slab and ring all read the same table |
| date ramp | `hsl(220−a·195, 65%, 55%)` over the *visible* span |
| strength ramp | `hsl(168−26s, 10+62s%, 26+32s%)` — one hue rising out of the background |
| rings | told/rule (score ≥ 0.999): the certainty ring; literal text hit: gold `hsl(50 90% 60%)` |

**The Words strip's row is `words` | bar** (2026-09-23). One word, two
filters, and the mode says which one the question carries — the three-step
detent row that used to sit under the ask is gone, and only for this strip:
a label, a person, an event, the shelf still price `certain · likely ·
maybe`, and the number behind them still never reaches a screen.

- **`words` is not "exact".** It is the librarian's own words: `text` is
  lanli's search, a case-insensitive **token** match over the name, the
  look's caption, tags and readable text, what people told it, and the
  labels (`slepau/lanli/src/search.rs:1`), weighted so a told word (5) or
  a caption (4) outranks the file name (1) — "the name is what the machine
  said; those are what the picture *is*". Some of those words are the
  librarian's own prose, so the button says `words`. Its hits are what the
  gold literal ring already reads (the client's literal claim: name +
  the record's own mark-words, §2).
- **`bar` is the correlation itself:** a `near` word clause, whose score is
  the model's own cosine (`lanli/near.rs`'s `near_scored`). Twenty cells of
  0.05 over 0 → 1, density as the strip's hue `hsl(50 70% 55%)` — an empty
  cell the axis' faint tint, the busiest bucket full strength. A cell of at
  most **eight** hits draws them as individual dashes at their exact score
  (`correlation.js`'s `TICK_MAX`): a name-literal lift in the colour table's
  gold `hsl(50 90% 60%)`, taller, because it is a different kind of claim;
  a pure cosine in a muted tone. Past eight the cell is its colour alone —
  forty dashes six pixels apart are a smear that would lie about being
  forty individual hits. The cut is the bright vertical rule, and **the
  number behind the bar is allowed on screen while a person is dragging
  it**: a cut with no readout is a guess about which way is tighter. At
  rest the line says what the cut includes (`412 of 1,078`).

**The two mode buttons are peers; the bar is the only inert thing**
(2026-09-22, the owner's "when bar is selected the words the grayed out
that's odd"). `words` and `bar` are both live choices wherever a word is
in hand: the selected one is *marked* — the strip's hue on its edge and its
ground, bright text — and the unselected one keeps the row's live grammar
exactly (a `var(--border)` edge, the row's own colour, a pointer), the same
grammar the order seg beside it speaks, so the pair reads *selected / not
selected* and never *on / broken*. Inert is a property of the correlation,
never of a mode: under `words` the bar means nothing for a literal search,
so the axis keeps its slot and its picture, greyed (`filter: grayscale(1)`,
`opacity: .42`) and deaf to the hand (`pointer-events: none`). With no word
in hand both buttons are disabled and dimmed — there is no mode to choose
yet, and the row says so rather than pretending one side is live.

**Where the cut lives, and why nothing new is on the wire.** The cut is the
`near` clause's own `threshold` — `Filter::Near { threshold: Option<f32> }`
is already a field on the view blob (`kurji/db/views.rs`), so a saved view
remembers a continuous cut with **no new field**, and the server resolves
the saved view at exactly the cut the bar shows. The mode is the filter's
type: switching a word between `words` and the bar swaps the clause in
place, same group, same index, so the question never reshuffles under the
finger. The distribution costs **one ask per word** and no more — the ask
goes out at `threshold: 0` (the widest cut; a cosine of zero is never a hit,
`near.rs:660`) and the floor then slides locally, the same trade
`min: 0.01` already made for text.

**Why a cut and not a constant.** Three floors were three points on this
very axis (0.80 / 0.60 / 0.01), and the point of replacing them is not a
finer number: measured over a real corpus, *guitar* needs a floor above
0.170 to keep a taverna photo out and *grandma* one at or below 0.131 to
keep a chapter in — the strongest thing that should not answer sat at
0.088, the weakest that should at 0.131, and no number is in both
(`docs/kurji.md`). So the floor is coarse recall and the **rank is the real
answer** (`Closest`); the person sets the recall they can see.

**The rows in the words strip say what they count, and the axis keeps its
slot** (2026-09-23, FEEL-7, FEEL-4). Two numbers of the same shape can count
two different populations — `9 of 11` beside `6 of 12` read as one kind of
number — so each mode's line carries the word that says which: the bar reads
`9 of 11 kept` (the word's landed near set, cut), the librarian's own words
read `6 of 12 in the words` (the word's members, of the box). The axis holds
`min-width: 3em`: idle it was a 2–12px sliver, because `min-width: 0` under
a nowrap line let the prose eat it (`docs/ui/audit_feel.md` §4). Measured
2026-09-23 in `web/e2e/pixels/` at 1600x1000, 1100x800, 390x844 and
320x844, the axis swings 29–34px between idle and in-word (96.5 / 73.5 /
142.5 / 75.3 px in word against 62.1 / 41.3 / 113.6 / 46.6 idle), where it
swung 97–117px before. And while the box is still answering, the line
*says* the wait — `… asking`, never a bare `…` — with the head's own count
already on screen. The row's 2.4em holds for every one of those states.

**The ask row is an input, and it is one line tall** (2026-09-23, the
owner's `and…`; FEEL-6). The row **cannot wrap**: keeping a word used to
push the input to a second line, and every strip below it down with it, so
the kept words give way instead — they ellipsize down to their ×, which
never shrinks — and the input keeps a box and a floor of its own, so
`and…` is a placeholder in a field and never a chip that lost its count.
The row's height is its 2.15em whatever it holds, and the classes in it are
namespaced: a word on the bar side wears `barword`, not a bare `bar` — that
name matched the histogram's own `.bar` rule (`flex: 1`, `opacity: .3`,
`pointer-events: none`), so a bar-side word stretched to half the row,
dimmed, and was deaf to the hand that wanted to drop it. Measured
2026-09-23 in `web/e2e/pixels/` at 1600x1000, 1100x800, 390x844 and
320x844: with one, two and three kept words the row is one 2.15em line
(40.8 / 38.2 / 34.3 / 34.1 px), where the old row grew to 66 / 62.4 /
34.3 / 56.9 and pushed the vocab row down by 25.1 / 24.3 / 0 / 22.8 px.

**Stillness** (item 4): `.head` rows fixed (top 2.4em, the two lines 1.5em, the modes row 2em, the tip slot 1.4em) and nowrap; vocab row 6.4em, People
open 6.4em, Places open 10.7em — each a fixed box that scrolls inside
itself, and the strip hands each **two boxes' worth** (`rail.js`'s `SLOTS`:
12, 12, 20), so the word a person expected is a scroll away and never
simply gone (FEEL-8); detent rows 1.9em always rendered
(the Words row 2.4em — the bar above holds its height for every word,
every mode, and no word at all);
histogram always 48 bars (an empty clock is an empty strip, same height);
Machines strip always present (blank chips until the door answers); `.tip`
and the group-by input live in a fixed-height slot or float — **no slot may
appear, grow, or reflow under a finger.**

**And the lines in those slots fit — sentence or number** (2026-09-22, the
owner's `…type to search ev…`). A slot's height is fixed; its prose is not,
so prose wraps: the vocab row's empty-slot hint wraps inside its 6.4em, and
a detent row's idle sentence wraps inside the strip's own padding — the row
keeps its 1.9em and nothing under it moves. The Words row's own line gives
what it needs to the bar rather than pushing the row past the rail's floor
(`flex: 0 1 auto; min-width: 0`, an ellipsis as the guard), and its idle
hint was shortened to `type a word to see it land` for that floor: at 897
with the old `…to see where it lands` the row measured 285px of content in
a 277px box, and the hint's 191px had 180px to live in. The head's count
line is the one line left ellipsizing — a fixed 1.5em row and §6's own
sentence, carried in `docs/ui/audit_rendering.md` §2.6 since the 227-row
sweep. Measured 2026-09-22 at 1600x1000, 897x900, 390x844 and 320x844 in
`web/e2e/pixels/`.

**The modes row fits, at every rail width** (the owner's "the `clear` is
cut off"). The order seg is a fixed pair, the shape picker is the flexible
middle (`flex: 1 1 auto; min-width: 0; max-width: 12em`), `clear` is fixed:
a `<select>`'s min-content width is its **widest option** ("Group by a
label"), so with the old `width: auto` the row measured 306px inside a
293px rail and `clear` was clipped off the right edge. Seg buttons, the
picker and `clear` all stand 1.9em tall on the row's one baseline.

**On a sheet ≤56em the rail is not a column, it's a pose.** The old shape
— a 296px rail in a `max-height: 44vh` bottom sheet, with 46vh of grid
reserved under it — showed the Words strip and clipped People off the
bottom, which is what the owner rejected. Now `Room.svelte` (≤56em) gives
the rail the whole area below the toolbar (a fixed, opaque pane over the
grid, full width — 390px of pills and a 390px histogram, not 296), and
the field gets the whole sheet when it's up, with a one-line bar at its
foot (the room's head line + `strips ▴`). One state, two buttons: the ▤
box in the rail's head puts the rail away, the bar brings it back. Build
is still rail-open and browse is still rail-closed — the pose is how build
is *shown* on a narrow sheet, not a third mode, and the toolbar (and its
✎) stays visible above both poses.

**Response** (items 2, 5): every `pick`/`tune`/`drop`/type/drag hits the
engine synchronously — grid, counts, histogram, detents, tree repaint in the
same frame. The only debounces left: the PATCH (800 ms), the members ask
(~300 ms), the marks/facts re-pull on pings. And the filing poll **yields**:
it asks no sooner than 5 s after any lanli ask — its own included — because
the door refills one view every five seconds (`slepau/lanli/src/serve.rs`'s
relaxed tier) and the poll is the one asker here that is a courtesy (the
owner's log holds 231 refusals on `/lanli/stats` alone; FEEL-9's walk was
refused 8 s after a typed ask). A typed word, a walk and the rail's tones
all outrank it — `lanli.js`'s `POLL_YIELD_MS` is the number, `Bucket.spend`
the beat it reads.

**The rest of §1.8, all in scope**: distinct lenses per strip (`person`,
`shelf`, `strength`, `token`, `word` join `date`/`kind`/`arrival`/`meaning`;
the legend stops repeating itself — item 6); chip-to-select for detents (a
chosen pill selects on tap, × removes — play `:820–834`); slab first-hover
paints from the local word-tone cache (anchors are in the snapshot); the
resolve *readout* (word → folders with counts, a pure marks×places join) with
its × writing `folders_out` (item 11, unblocked); `+N` honest per the wire's
grammar; quiet pills keep their slots.

## 5. Server work — the doors

All live. `Filter::Counted(bool)` (kurji) speaks
`{"type":"counted","value":true}`; `is_local`/`matches_local` =
`DB::on_the_counter`, `dimension()` `"counted"`, invert refused naming the
PATCH verb — the old counter-only gallery is a chip and the room's universe
is everything. `Membership.folders_out` (kurji) is `#[serde(default)]`, the
subtractive twin of `folders` in `resolve_membership` — the resolve popover's
×. `GET /kurji/facts/mine` and `GET /kurji/facts/places` are the facts-door
idiom (`db/facts.rs`), owner-scoped and cursored over the owner's own id
index, shapes as §2: `places` reads the tree's blob index per record
(`Tree::entries_of`) and folds the same `mtime` clock the filter answers by,
and neither door walks the tree or the corpus. `GET /lanli/marks` (lanli) is
the `vocabulary()` walk floored at 0.01, answering `(id, score, told)` per
word plus the colours block; person is told-only by construction, shelf
derives in the same walk. Unchanged: `POST /lanli/members` (the settling
path), `views` CRUD, `views/{id}/paged` (dacru, compat), the timeline
door (compat). (The counts door was listed here — `other callers` — until
its retirement, 2026-09-26: it had no client caller since the engine
landed, and a view's price is its resolve, one door.) **No per-record
score rides the paged answer** — the open question resolves client-side
via marks.

**The membership's reading is pinned by one corpus both languages answer
to** (2026-09-23): `config/view_membership_vectors.json`, read by the
Rust parity test (`slepau/kurji/src/db/parity.rs`, through
`DB::resolve_membership`/`DB::resolve_view` with a stub librarian built
from the case's own answers) and by the room's own
(`web/apps/kurji/parity.test.js`, through `sweep`/`sweep_cold`) — the
same way `config/note_vectors.json` pins the note format. Every filter
kind, both folder lists, the `fence.out` subtraction and every word a
newer box can write has a case; a case answers identically on both sides
or declines on both, and the constants the two sides keep twice
(`Window::secs`/`WINDOW_SECS`, `Detent::floor`/`FLOORS`,
`Near::cut`/`NEAR_CUT`) are each pinned by a case whose held set moves
when that side's number moves — `Near::cut`'s lanli copy by a direct
equality assertion instead, because the resolve never applies it. The
corpus's own `doc` array is the contract text.

**How a missing answer is read is part of the corpus, not a code detail.**
A clause with no `answers` row models the door above it not answering, and
which door depends on who judges the clause: a `label`/`person`/`event`/
`shelf` clause with no row is the marks read not answering — the client
marks that source failed, the server's stub is honestly absent — and a
`text`/`near` one a `/lanli/members` set that never landed. Both settle;
neither answers an empty set that would read as "this view is empty" —
`a_meaning_clause_the_stub_cannot_answer_declines` is that decision on the
record.

**Spellings no writer in the tree produces are refused, and each is a
corpus case**: a `counted` value that is not a bool
(`{"type":"counted","value":"false"}`) is unreadable, never the on face a
`!!` would print; a `date_range` with no content
(`{"type":"date_range","value":null}`, or the `value` key absent) is
unreadable, never "any date at all"; a `machine` naming no machine
(`{"type":"machine","value":""}` or an all-slash spelling like `"//"` —
the box's walk drops the empty segments, so `hosts/<name>` is the whole
`hosts/` root) is unreadable — `hosts/` is *every* machine's tree, never
none, so the clause is refused rather than answered "everything" or
"nothing"; a word-valued clause whose word is not a string
(`{"type":"batch","value":5}`, `{"type":"machine","value":5}`,
`{"type":"label","value":5}` or `{"name":5}`) is not the word `"5"` — the
box's `String`/`Scored`/`SeedWire` decode fails the whole clause into
`Filter::Unknown`, so `word_field`/`scored`/`near` refuse it too; and a
non-string or blank entry in `folders`/`folders_out`, or a folder list that
isn't a list, is a `Membership` this box cannot decode at all — the view is
kept verbatim and never served — so the room refuses the question instead
of coercing a `5` into a path or dropping `""` and reading "nothing said".
(`""` is the tree's own root: the box's walk under it is *every* record the
tree names, the same "everything" a machine name that names no machine
refuses, so both sides refuse rather than answer it.) The box's reading is
the authority:
where the box refuses, the room settles with the box's own sentence and
produces no number.

## 6. The head and the search box

The head reads play's line: `{count} of {total} · {places} places · {loose}
added by hand · {undated} undated`, with the inventory sentence on the blank
question, and it says when a narrowing is transient — "wedding · narrowed —
not saved" — until the PATCH lands. The count is the **held set's** (the
view's own answer), so a view whose `fence.out` keeps records back says so
beside it — `everything · 29 · 1 kept out`, never "everything" over a short
count — and **no number on either head comes from a settling sweep**
(2026-09-23): a dimension still settling makes every count a superset, so
the count *and* every clause counted off the same sweep — the places,
`added by hand` and `undated` numbers, and the blank line's inventory rows
— reads `…`, and the denominator does too: the facts door states no total
(§2), so a pull that stopped short is `…`, never "of N" sold as the whole
library. Where the librarian hasn't answered, the blank line says so
(`… about the librarian's words`) instead of printing a row nobody counted,
and the rail's strips read `…` too — **every** strip's numbers, the ones in
other dimensions included: a strip is scoped all-but-its-own-dimension
(§3), so while any clause still settles its count rides a scope whose
settling clause excludes nothing yet and can only cut the count when it
lands. That makes the number an upper bound, and a bound is not the answer,
so it is `…`. The rule is `rail.js`'s
**`head_of`** (pure, pinned by `rail.test.js`; it takes `count` as `null`
when the sweep settles), and the `dirty` flag it is handed is the
persistence loop's own comparison (`Room.svelte`: `asked_shape(question) !=
saved_shape(view)`, plus a typed tail, which never persists) — so the line
and the PATCH can never disagree about what is saved, and **every saved
view, the home view included, wears it**. The blank `+` scratch says nothing
(the rail's name field is the whole message: name it to keep it); a narrowed
one says its sentence and count, because there is no record to be unsaved
from. `rail.js`'s `count_line` remains the other half — the blank question's
inventory line, which **two screens wear**: the rail's head, and the phone's
field bar (the build pose above) — so the two poses of one builder can't
drift into two counts of one question. A snapshot that hasn't landed is `…`,
never a count.

**Waiting and failed must not read alike** (2026-09-23, K6 of
`docs/ui/audit_kurji.md`). The one quiet line a settling room owes is
`rail.js`'s **`settling_line`**: while every reason is a wait it *names what
it is waiting on* (`Still asking — folders — nothing left out meanwhile.`),
and where the box refused or a clause can't be read it is that sentence,
verbatim — never "still asking the librarian" over a thing nobody is asking
about any more. The build pose's head note (`Field.svelte`) is the same rule
in the same words. Those lines sit in the top-left band the parked gear owns, so
the three of them clear the corner as one `.notch-clear` block
(`Room.svelte`: the shell's own `--gear-notch-w` plus its 12px of air) — a
fixed inset would be wrong because the gear's width is the shell's number,
not the room's, and a door with no machine has no corner to clear at all.
The field's own head note (the `+` scratch's "No one's been named yet…", the
phone's field pose) is the fourth line in that band and wears the same class
(`Field.svelte`'s `head notch-clear`), which is what the 2026-09-22 pictures
wave owed: measured at 390×844, the note's line starts at **x=60** against
the gear's hitbox ending at **x=44** (`max(44px, var(--gear-notch-w))`,
`Chrome.svelte:338`) — it began at x=8 before, inside the hitbox.

Search lives in the rail's Words tail: one box, one direction, instant
literal, settling semantic. The chrome's Ctrl-F overlay
(`@comps/Search.svelte`) is the other search — filenames, one island or all.
**The room keeps no second box**: a tab switch replaces `question$` (a saved
view's own `q` is always `""`), and the tail reads that `q` directly, so text
can never outlive the question it was asking — K3 of the 2026-09-21 read-side
audit (`docs/ui/audit_kurji.md`), closed by the bar's subtraction of the
room's own toolbar search rather than by a resync.

## 7. What this killed from the findings ledger

(The bench plan itself is gone; `docs/lanli.md`, "The bench (open)", keeps
ids 4.4–4.7 and 4.9.)

§4.1 (the 96-item cap — local ids, windowed render), §4.2 (dead ←/→ —
`view_list$` one writer), §4.7's dead code (`inventory_line` revived;
`FILTER_TYPES` deleted — `FILTER_KINDS` is the table; the missing contract —
this document), and the
two-timelines confusion (§2.4 — one room, one universe); `docs/kurji.md`'s
stale sentence (§4.3) and the strength doctrine (§2's note) were edited in
the same change.

The **2026-09-22 pass over `docs/ui/audit_kurji.md`'s read-side findings**
closed four of its ids; where each one's rule lives now:

- **K1 — a read that failed was rendered as a deletion.** `views.js` gained
the pure `load_state(err)` (only the door's own 404 is `gone`; a paced or
broken door is `refused`), `load_line`/`refusal_line` as the sentences, and
`refusal_sentence` stopped handing an HTML/JSON body through — a proxy's
502 page never reaches a person. The three sites read it: the room's
`load_view` (refused reads say the view may still be there, with a retry),
the album read (a note that stopped being an album keeps its own "gone"),
and the shelf's delete (a refusal keeps the card and says so).
- **K2 — a failed or hung first pull was a wordless spinner forever.**
§2's four pull states and the deadline are the rule; the room and the shelf
say the sentence and offer the retry, and a failed pull's shelf counts read
a dash rather than `…`.
- **K3 — the search box outliving its question.** Already dead: the room's
own toolbar search went with the bar's subtraction, and the one box is the
rail's, on `question$` (§6).
- **K4 — the shelf's three-thumb strip asked the image door for
everything.** The tile decision moved out of `Media.svelte` into the pure
`lens.js` (`as_of`, beside `media_of`), and `strip_tile(fact)` is the
shelf's whole ask — the member's own row, the pre-warmed poster key,
`grid` — so a record with no picture draws its own tile instead of asking
the conversion door for a poster it can never be served.

Owed from that pass, named rather than implied: K5 and K7–K17 stay open
in the audit (K6's line is closed by §6's `settling_line`, 2026-09-23),
and the visible half of K1/K2 — the sentences — is held by nothing
below lane 3 (`store.js` is not node-testable, and no pure test can mount a
component); the pure rules and the call shapes are pinned, the words are
not.

The **2026-09-24 client half of the home view** — the owner's "why is
Library STILL not just another view… it doesn't even have a name when you
go to edit it… can we please just make everything a view", after the server
half minted the stored view (`docs/kurji.md`) — revisited
`docs/ui/audit_views.md`'s ranked list and closed what the client half
owned:

- **K1 — the Library never said it wasn't saved, and three gestures threw a
  narrowing away.** Closed by construction: the Library *is* the home view
  now, so it has a record to compare against and wears the same
  "narrowed — not saved" line as any other view (§6). The three gestures
  now go through the record rather than around it: the active tab's name
  and `clear` reload the stored question (§1), `BASE` itself loads the view
  by id so a reload cannot lose a saved narrowing, and `+` has its own
  address (`BASE/new`) for the one question that really is unsaved. What is
  left of the old accident is the `+` scratch — which says nothing because
  there is nothing to be unsaved from.
- **K2 — naming the Library minted a view that wasn't the question you were
  looking at.** Half gone with the Library itself: the rail's name field
  renames the home view (a PATCH — never a mint), so no naming step can
  drop what is on screen. The one mint left is the `+` scratch's, where the
  typed tail still never persists (`asked_shape` ignores `q`); that half is
  a product call the owner has not taken (crystallize the tail, or ask),
  and this wave deliberately did not touch it.
- **§1's gate table**, which mapped every "the Library is not a view"
  branch, is now a list of ordinary view gates: `$view_id$ === view.id`
  guards the PATCH, the fence/drop/✕/edge gates need an id and have one,
  the shelf renders the home card with Rename and no Delete (the door's
  409 sentence is shown as it is given if it ever reaches a screen), and
  the head's `view &&` guard now means only "is a view loaded" — with the
  home view included.
- Named, not implied: `docs/ui/audit_views.md` is a point-in-time report
  and stays as written; the home view's own client rules are pinned by
  `views.test.js` (`is_home`/`home_of`/`needs_home`/`pin_home`) and
  `rail.test.js` (`head_of`), each shown red under a mutation, and the
  rendering is shown — not asserted — by the pixel lane's shots.

The **2026-09-22 pictures wave over `docs/ui/audit_feel.md`** — FEEL-2, the
owner's "it's slow to show me the pictures" — closed the ask side of the
finding and named the rest. Measured on the harness corpus (600 records,
**370 facts served** — the lane's own hash artifact, the audit's 449/1,077
not reachable on it), one open's picture asks (`/kurji/kurji/{id}`), boot and
after one two-screen scroll, worst frame gap while dragging the cut, and the
grid's first paint (`docs/ui/audit_feel.md` §3.2's instrument, real chromium):

| sheet | one open: before | one open: after | open + a 2-screen scroll: before → after | worst drag frame gap: before → after |
|---|---|---|---|---|
| 1600×1000 | 21 | **9** | 39 → 21 | 133 → 24–82 ms |
| 1100×800 | 168 | **6** | 168 → 14 | 68 → 23–27 ms |
| 390×844 | 217 | **4** | 217 → 10 | 103 → 23–28 ms |

The ranges are three runs of the after tree (the drag is one gesture on a
shared box; the ask counts are the same in each — a second run read 9/7/4,
the seventh tile's edge falling in or out of the window is timing, not
policy). The grid's **first paint** moved with it: 434 → 249–337 ms at
1600×1000, 586 → 149–357 at 1100, 472 → 127–168 at 390.

(The rail-pose pair — one probe, both trees: **119 → 0** picture asks while
the rail's pane covers the field, at 390; the field pose itself asks for its
visible cells — ~200 of them at that sheet's 34–46px cells, i.e. what is on
screen, never the whole slice.) The rules themselves are §1's; the four
records this wave adds are `Near.svelte`, `ASK_MARGIN`/`tile_wait` in
`lens.js` (pure, `lens.test.js`), `Media.svelte`'s wait block, and
`socket::prewarm_page` on the drop door (`ends.rs`, its own test).

Named, not fixed by that wave — and closed since on the grids it measured:
the **attic wing's own `<img loading="lazy" src={thumb_href(…)}>`** still
asked through the browser's lazy heuristic once `Near` had mounted it (the
asks were windowed, the heuristic inside the window was the browser's —
reviewed 2026-09-22 and left as it was: the window already bounds the
*count*, and inside it `lazy` only turned a cell the hand scrolled past into
one that never asks at all). The browse flow's cells moved to `Thumb.svelte`
first; the field's attic wing followed (the owner's cold tile in the view
editor, the browser's torn-image glyph over a thumb the door had merely
queued), so no grid hands an element the door's URL any more — the cell's own
glyph is the wait, a `204`/`404` is that same still glyph, and the rung is
the cell's own measured box. What still asks by a bare `<img>` is outside
those grids: the tree's minis (`TreeBox.svelte`) and the attic walk's rows
(`Attic.svelte`), both on `thumb_missed`'s older hide-on-error-then-probe
idiom. Not fixed by that wave, and still open: the client's **`warm_many`
warms nothing** — it PATCHes the record onto the counter (`db/def.rs`'s own
test says so), so the drop's warmth is the server's (`media_post`), never the
client's.

The **2026-09-22 poster-key pass** took the video half of that gap (K17's
first nit). The kind→key rule now lives once, in `utils/media.js`'s pure
`poster_q`: the gallery's rung (`500_2`) for every kind whose still is a
plain build, a video's own `500_2&ss=1` for a video, and that same video key
for a record we can't inspect (an album's embed, a note's inline media) —
`ss` is stripped as meaningless for every other source kind (`plan::gate`),
so one ask is right for whatever the id turns out to be. The policy agrees
with the rule instead of the other way round: `INITIAL_VERSIONS`' video entry
gained that exact rung, so a video that lands is warm for the tile that will
look at it (the drop door queues it — `socket.rs`'s own cell, beside the
image's in `ends.rs`), and the client's key and the pre-warm table cannot
drift again. The image half followed on 2026-09-25: its entry gained the plain
`500_2` its own tiles ask, which until then was built on demand the first time
a cell looked at it (`docs/kurji_planner.md`'s pre-warm note). Every poster ask
reads the one kind→key function: the browse flow's
cells (`Room.svelte`), the shelf's strip (`strip_tile`), the
tree's minis, the rail's near-misses, the picker, the albums' cells, and
`Media.svelte`'s own poster URLs — whose video *stage* keeps the 1000 rung.
The **dense** field's counted cells read the same rule through `poster_q_box`
(the rung scaled to the cell's own 34–46px box): they ask the policy's bottom
rung, `125_2`, instead of the gallery's `500_2`, and the image's policy
pre-warms that rung back *(2026-09-25)* — the counted half of the same wave
that gave the thumb door `?max=`.
`srcset_for` refuses to offer a video a ladder of plain rungs at all.

The **2026-09-22 derive profile** took the server half of FEEL-2 the
pictures wave had named and left open. The seconds were never the planner:
a dropped 4032×3024 phone JPEG's `500_2` rung cost **4.58 s** — 2.95 s of
it inside the JPEG decoder, 1.46 s the resample, 0.14 s the encode — and
the record's own probe 4.84 s, because the dev profile compiles the whole
pixel path unoptimized. Measured with two `#[ignore]`d harnesses in
`slepau/kurji` (the tables, the corpus and the exact commands are
`docs/kurji_planner.md`'s “A cold derive's four seconds”), the same rung
is **1.14 s** and the door's held answer **1.61 s** after the decode
chain (`image`, its JPEG/PNG readers, the SIMD resize, and the C encoder)
gets the dev-profile override `smuni` already had. Nothing about a key, a
rung, the fan-out's order or the door's queueing moved. Named, not taken:
the resample and the phash are kurji's own monomorphizations of library
generics, so they stay unoptimized while kurji does — at a whole-profile
`opt-level = 1` the same rung is 0.11 s and the door answers in 0.26 s, a
dev-profile decision for the owner, not a planner one.

The **2026-09-22 feel-loop wave over `docs/ui/audit_feel.md`** — FEEL-3, the
one finding whose cost visibly *scales* with the library — closed both halves
the audit named (a question-keyed memo for the sweep and the strips, a field
that renders what is on screen) and left FEEL-4's `…` where it stands. On the
same harness and the same lane — **439 facts served of 1,065 uploaded**; the
lane's own hash artifact again, so the audit's 449/1,077 corpus was not
reachable and everything below is the 439 ceiling — real chromium, the
harness's own gestures, before → after (two runs each, so a range is two
readings, not a distribution):

| gesture | 1600×1000 | 1100×800 | 390×844 |
|---|---|---|---|
| one letter (`changed` / settle) | 66–82 / 225–266 → 68–98 / 160–187 ms | — / 8–13 → — / 9 ms | 14.5–15.7 / 8–10 → 14.8–15.8 / 7–8 ms |
| one cut drag, **worst frame gap** | **118–143 → 51** ms | 21–25 → 20 ms | 23–24 → 25 ms |
| one cut drag, settle | 596–966 → 373–964 ms | 59–387 → 387–400 ms | 378–395 → 407 ms |
| mount / first paint | 251–307 → 249–264 ms | 159–183 → 185–195 ms | 149–170 → 143–147 ms |

The 1600×1000 drag row is the audit's own number and the noisiest of the
four: that size is always the first flow to run, so its window catches the
picture burst (`227` asks in the before lane, `16` in the after pair) — the
after pair itself reads **51** and **130** ms, and the before pair 118 and
143. The row's own claim is the one the window makes: **the field's cost
stops following the library**; the memo half is small and pure, and it is
measured in node, not in a frame — on one synthetic room with a landed near
set, `sweep`+`strips_from`+`bar_of` per gesture, the tree at `HEAD` against
the pre-wave copy of the same modules (439 / 1,077 records): one drag frame
on a new cut **1.15 / 2.23 → 0.84 / 1.84 ms**, one letter on a new tail
0.65 / 1.34 → 0.70 / 1.41 ms, the *same* question again **1.02 / 2.26 →
0.00 / 0.01 ms**, and `bar_of` alone on a new cut **0.06 / 0.16 →
0.02 / 0.04 ms**.

**The key, and what it deliberately does not cover.** The sweep is memoized
per snapshot by `engine.js`'s **`question_key`** (§3): the membership's three
groups and two folder lists (each filter's type, word, detent and payload —
a near seed's threshold, a date window's clock/from/to/within), the typed
tail (case-folded the way the engine folds it), the clock, the order, the
view's own `exclude` (`fence.out`, sorted as a set), and the
pinned `now` **only for a question that rolls a window** (a `date_range`
carrying `within` — the sweep's one reading of the wall clock; `taken`,
`created` and `mtime` are stored stamps, so a windowless question is the same
question in the next second and its settled answer is not re-walked). Group
and folder
*order* is sorted out because no judgement reads order, and **`layout` and
`group` are not in it because `sweep` never reads them** — the field and the
rail do. A changed tail, a changed cut, another clock, another order or a new
snapshot therefore all miss and derive again; the memo holds 8 questions per
snap (a working set, not a history) and hands back shared, read-only objects
(the view's `fence.out` is one of the sweep's own key parts, never a second
list laid over the answer). `rail.js`'s strips
memoize under the same key plus the rail's own `sel`, and `correlation.js`'s
`bar_of` memoizes its cut-independent analysis — the bucketing and each hit's
`lifted` name fold — per `(scores map, width, word, name reader)`, so the cut
a drag moves re-reads it instead of re-deriving it. The correctness rule is
held by `engine.test.js`/`rail.test.js`/`correlation.test.js`: every memoized
row is compared against `sweep_cold`/`strips_cold`/a cold map, red under the
mutation that drops the tail, the cut, the word or the snap from a key.

**The field's mounted cells are the pane's rows now**, and the three counts
are three different boxes: **439** at 1600×1000 for the 439-record question —
the whole list, because 24 columns make 19 rows (≈942 px) against a 930 px
pane, i.e. exactly one screen — **306** at 1100×800 (17 columns, a 734 px
pane), and **350** at 390×844 in the *rail-up* pose, where the pane is
`display: none` (`.split:not(.phone-field) .gridwrap`) and the field mounts
the whole narrowed list from its last measurement. The old **400 was a hard
cap, not a screenful**: it mounted 400 cells at every sheet alike, hid the
rest behind `N more match — show more`, and at 1600×1000 that left ~56 cells
that fitted on screen unmounted; `show more` doubled the cap (400 → 800 →
1,600 → the corpus), which is where the old cost really followed the library.
So the window mounts *more* than 400 at 1600 alone; at every other sheet it
mounts fewer. The rule itself is `lens.js`'s **`window_step`** (pure,
`lens.test.js`; the cut is `window_of`): the rows within `WINDOW_GRACE` (2)
screens of the pane's own scroll, held until the viewport comes near the
band's edge and then laid again a `WINDOW_STEP` (half a screen) at a time —
the two spacers plus the window always add up to the whole list, and the
window is cut on row boundaries so every visible cell lands on the row it
would have had unwindowed. The 439 and 306 above are still that corpus's
whole list (19 and 23 rows against a band of ~95 and ~75), so the numbers
stand; a larger library mounts up to five screens of rows — the band, still
never the list.

**The honest limit, named rather than smoothed over.** The memo does *not*
shrink a **new** question's sweep: a keystroke and a dragged cut are both new
questions, and the pure bench above reads them at 0.7–2.2 ms — the remaining
per-gesture cost is Svelte's DOM work over the mounted cells (a headless
profile puts one letter at 1600×1000 at ~8 ms of script, ~45–52 ms of layout
and ~11–19 ms of style for 439 cells, and at 1600×400 — 192 mounted cells —
at ~7 ms script and ~30–46 ms layout), which is exactly why the field window
is the half a person feels and the memo is the half that keeps repeated
questions honest and free. The 439-fact cap is the lane's, not the product's:
the owner's 1,077 could not be measured here, and the window's own bound —
the band around the pane's rows, wherever the pane is — is the claim that
carries to it. Left
for the next wave: the tree branch keeps its own render limit (its boxes span
tracks up and down the grid and its cells are the boxes' own sampling); the
phone's rail-up pose still mounts the field's window into a `display: none`
pane, because a hidden box gives the component no signal it can trust
(`bind:clientWidth` does not move for it — the one experiment this wave
reverted, rather than ship a field that could render nothing when the ▤
brings it back); and FEEL-4's wait-in-words is untouched.

**The 2026-09-23 honesty wave — every surface says only what was
answered.** The owner's ruling (2026-09-22: "every surface must say only
what was actually answered; a wait is not a failure, a failed read is not
an empty library, an unreadable question must not read as a confident
zero") is the doctrine above; this is the client half landing. Four
things moved.

**One answer state per read.** `snap.sources` carries `facts`, `places`
and `marks` as `idle | loading | landed | partial | failed` with the box's
own sentence beside the last two (`snapshot.js`'s `mark_source`, read back
by `facts_state`/`places_state`/`marks_state`/`source_refusal`). The
facts walk's end is the walk's own (`load_snapshot`), and since the door
states no total a short pull is `partial` — the shelf's cards, the count
line's denominator and the engine's `settling` all say `…` rather than
this session's page count. `walk_places` catches its own failing page and
answers a `partial`/`failed` snap (rows kept, `places: null` when nothing
was named, the door's sentence on the source) instead of throwing to a
caller that swallowed it; `load_places`'s error path is a state now, not
a silence. A failed `GET /lanli/marks` is the sharpest: it used to read
as an empty vocabulary — a confident zero for every label, person, event
and shelf question. Now the marks-judged clauses settle, the rail's
People/Places/Shelf strips and legends read `…`, the blank count line
says `… about the librarian's words`, and `why` carries the sentence.
Each word-set has a state of its own too: a `Map` landed, `null` in
flight inside its deadline, `{refused: <the sentence>}` refused — the
door's words or the deadline's — and the wait is bounded: a timed-out ask
is one of those refusals, one re-ask rides the bucket's own hold, and a
keystroke never re-asks it (§2).

**One rule at every surface: no number or detail from a settling sweep.**
`sweep` now carries `why` (the box's sentence per settling dimension,
absent while it is a plain wait) and `sources`. `count_line`'s count, its
inventory rows, its places/`added by hand`/`undated` clauses and its
denominator are all `…` while the sweep settles or the facts walk hasn't
landed; `head_of` takes `null` for a count and reads `…`; the rail's
chips, folded shares and detent rows read `…` in every dimension, not only
the settling one (a scoped count under a settling clause is an upper bound,
§4); the grid is unchanged — still the
honest superset, never a hidden cell. `rail.js`'s new `settling_line` is
the one quiet line: it names what is settling while it is a wait
(`Still asking — folders — nothing left out meanwhile.`, which is K6 of
`docs/ui/audit_kurji.md` finally closed) and says the box's sentence,
verbatim, when it isn't — a failed read never reads as a wait.

**An unanswerable question answers nothing.** `views.js`'s `read_filter`
/ `FILTER_KINDS` is the one read of a filter — one row per kind: its
fields, how its payload normalizes, which part of the snapshot judges it,
whether it needs a `/lanli/members` ask. A kind, window, clock, seed kind
or detent this build doesn't speak, or a payload in a shape the wire
never had, is **unreadable** — the box's own sentence
(`Filter::unreadable`, verbatim) — and settles its dimension in all three
groups. The `none_of` case was the dangerous one (vacuously true, the
whole library, where the box refuses the view); `all_of` used to answer a
confident 0. Both now settle the question, show the honest superset, and
put the sentence where a number would have been. Every key and every
cache rides the same read: `filter_key` (chip identity: the detent and
the cut aside), `filter_sig` (the question's own part, detent and cut
included, behind `question_key`), the `/lanli/members` cache key and
`need_sets`' skip. The three measured collisions are gone with it —
`near`/word seeds carrying `:` vs a seed kind named `word:x`, `counted`'s
`"false"` vs `false` (and `"false"` never means off), and a date range's
`{}` vs `{to:""}` vs `{clock:""}` — each a red-before pin in
`views.test.js`. The dead counts-door preview (`view_counts`,
`ids_painted` and its caps) is deleted; the rail has priced its own chips
off the sweep since the engine landed.

**One source of truth for asks.** An answer is about a corpus (the
snapshot's `facts` and `marks` maps, `same_corpus`): it lands only while
that corpus is still live — and on the live snapshot, never on the stale
`asking` object — and a fresh facts page or marks read retires every
answer asked before it. `store.js`'s re-pull carries no old sets over its
new corpus, no page of a pull primes the module cache, and the pull
re-checks its token after every await (places included). What that trades
is named: a re-pull during an ingest settles the question's word filters
for one ask's round trip, which is the price of never printing a set the
fresh library may have changed.

Left for later waves, named rather than implied: the cross-language
parity fixture the `FILTER_KINDS` table was shaped for — one vector file
of filters and their canonical reads, run by a Rust test and a JS test.
