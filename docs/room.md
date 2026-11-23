# The room — one place for all of it

> **Status: ratified, built (swept 2026-09-26 at `51b5c4df`).** The contract the
> builder bench asked a human about, carrying the answers given there: the room
> merge is wanted (the tabs ARE the views), the play room's model is the model
> (one universe, filters narrow it), and **no round trip may sit inside the feel
> loop** — every hover and tap answers in the same frame, persistence rides a
> debounce behind it. Built means the merge landed — the delete list is done
> and §5's doors are live. This document supersedes the un-ratified "fourth
> room" comments in `Views.svelte`/`Index.svelte` and is the contract those
> files cite from now on.

The one-sentence design: **kurji's web island is one room rendering one question over
everything you own, evaluated locally from a snapshot the box ships you; the tabs are your
saved questions — one of them the room's own, minted for every owner; the rail is how you
change the one you're looking at.**

## 1. The IA

```
BASE                 → Room.svelte    the room's own view (the listing's `root`), browse mode
BASE/v/{id}          → Room.svelte    same room, that saved question loaded
BASE/new             → Room.svelte    the `+` scratch: blank question, rail open, nothing minted
BASE/views           → Views.svelte   the shelf: manage/rename/delete (the room's head line links here, never the bar)
BASE/albums/*rest    → Albums.svelte  unchanged — chunk notes are not questions
BASE/k/{id}          → Record.svelte  one record at its own address: the stage opens on it, the room behind
BASE/attic/*rest     → Attic.svelte   unchanged — a tree walk is not a question
BASE/views/new       → redirect       BASE/new
BASE/views/{id}      → redirect       BASE/v/{id}
BASE/views/{id}/edit → redirect       BASE/v/{id}, rail open

```

- **The room's own view is an ordinary stored view.** Every owner's listing
  carries **exactly one** view with `root: true` — `library` at birth, the
  blank question (everything you own, both wings), flat, newest; the
  **marker, never the name**, says so (names are not unique):
  `views.js`'s `is_home`/`home_of`/`needs_home`/`pin_home` (`views.test.js`),
  server half in `docs/kurji.md`'s "The room's own view — `library`".
- **`Tabs.svelte`** is only the tabs: **the room's own view first** (its name
  read off the record), then every *other* saved view by name, then **`+`**.
  Home is pinned by `pin_home` and **excluded from the rest** (the listing
  sorts by `created` ascending and home is newest on a migrated box); a
  listing with no `root` view **re-asks** once and never invents one. Nothing
  sits to the tabs' right, and a tab's tooltip is its **own name**.
- **The bar has one grammar**: one height (`2.5em`), one baseline (all
  `align-items: center`, text `1em`/`line-height: 1`, glyphs `1em`), one gap
  scale (`2px` between tabs · `0.25em` between a name and its pencil), and two
  treatments:

  | kind | treatment | who |
  |---|---|---|
  | a **view tab** | a segment of the bar's own bottom rule — a 2px `--selection` underline when it is the question you are looking at, bold and bright; never a box | the room's own view · saved views |
  | the **pencil** / **`+`** | a 1.6em/1.8em box of its own — the pencil inside the active tab (it toggles build/browse), `+` at the tabs' tail so it can't read as part of the last tab's name. The pencil is **drawn** (an SVG path), not the ✎ dingbat | the active tab · new view |

  The underline is a segment of the toolbar's own border (`padding-bottom: 0`,
  all four rooms); the bar is one row at every width. The rail's pane (build,
  ≤56em) keeps the corner off its **left** (the head indented by
  `--gear-notch-w`) and starts *below the toolbar*.
- **`BASE` is the home view's own address**: the room resolves the listing's
  `root` view, sets `view_id$` and loads its stored question, so any
  narrowing, layout, order or rename persists as any view's does;
  **`BASE/v/{root_id}` is the same room and view** and nothing redirects.
- **`+`** goes to **`BASE/new`** — a blank question, the rail open, and **no
  server mint until the person names it** (naming is the mint: the rail head's
  name input is the save affordance — `create_view`, then `navigate(v/{id})`).
  **Naming mints what the head counted**: the typed tail — already a filter,
  §3 — is crystallized into the librarian's own words (`Rail.svelte`'s
  `type_words`, deduped by `word_of`'s lower case) and the clock rides the
  record (`View.clock`). `BASE/new` is the **only** place `view_id$ === null`
  (`store.js`).
- **A view holds its question**: exactly what the membership answers, minus
  the fence's `out` (every filter keeps its say). `fence.in` is the **record**
  of a drop, never an exemption, and a drop the view still denies is answered
  with a sentence. The grid, the head, the rail's count line and the shelf's
  card are one set — and the server's `resolve_view` too.
- **Getting "everything" back.** The **active tab's name** reloads the
  *stored* question (`Room.svelte`'s `home`), dropping the transient narrowing
  and the typed tail and writing nothing; the field's `clear` in its
  nothing-matches state is the same reload. The rail's **`clear`** starts the
  question again (`empty_membership`) and lands as an ordinary edit — **that
  is how a saved narrowing is undone**. The rule: *the active tab's name drops
  what was never saved; `clear` saves "everything"*.
- **`ViewPage.svelte` is deleted** (its drop-to-fence moves onto `Room`, fired
  whenever a view is loaded, home included); **`ViewBuilder.svelte` and
  `ViewGrid.svelte` dissolve** into `Room` + `Rail` + `Field`.
- **Two grid modes, one honest signal**: rail closed = **browse** (the room's
  justified photo flow, big cells); rail open = **build** (the dense measured
  field, 34/40/46 px cells). The ✎ on the active tab toggles.
- **Pictures ask late, and a wait is not a failure.** A browse slice is up to
  `FLOW_STEP` — 240 tiles. A cell's picture mounts only when it comes near the
  screen: `Near.svelte` holds a tile's `Media`/attic `Thumb` back until the cell
  is *near*, then latches — until then the cell wears **the member's own tile**,
  never a hole. *Near* is one latch with two roads, because a screen of lead is
  worth having (owner, 2026-11-02: *bring back the optimistic fetch for
  scrolling*) and one of the roads cannot see it:
  - **the host's band** — `lens.js`'s `eager_band(scroll, view, content)`:
    the visible box widened by one screen each way, cut to the content. `Room`
    (the flow) and `Field` (the dense grid) compute it from their own
    `scrollTop`/`clientHeight`/`scrollHeight` and name the cells inside it with
    `band_range` — two binary searches over their own children, O(log cells) a
    frame, never a walk of the slice. Those cells hand `Near`'s `eager` and ask
    at once, so the row the hand is about to reach has its bytes.
  - **the cell's own observer** — `IntersectionObserver` at `ASK_MARGIN`
    (`"100% 0px"`, one screen each way), for what it can see; it stays because
    a field that is not itself the scroller hands the observer the window.
  The band is bounded at three screens' worth of cells, never the slice: what
  the room costs is still its density (the field's 34–46px cells put a few
  hundred tiles in one desk box, one ask each; the browse flow's 170–270px rows
  put ~16), and the levers past that are a *sparser* wall or one ask for many
  pictures.
- **…and the observer's margin is not the road a scrolling pane takes.**
  Counted on the `+` scratch's wall (`BASE/new`, 1,441 records, 1400×933, cache
  disabled): **340 cells visible, 340 latched, none latched above or below** —
  the same at `100%`, at 144px and at `0` (mush #63). A pane that scrolls
  (`.main`, `.gridwrap`) clips the observer's expanded root, so *that* pose asks
  nothing ahead of the hand; the host's band is the answer, and the margin is
  kept for the poses the observer does get the window in. So the knob is not
  mistaken for the fix: `ASK_MARGIN` is one road, `eager_band` the other.
- **The lens's marks ride over the picture, and the picture rides in a layer
  of its own**: `Near.svelte`'s wrapper says `z-index: 1`, so a mark the lens
  paints on the cell must out-rank it (`Field.svelte`'s `z-index: 2`) or it
  paints *under* the picture; `lens.test.js` reads both numbers back and fails
  if they drift.
- **The flat field renders a band around the screen.** The rows within
  `WINDOW_GRACE` (2) screens of the pane's own scroll are the DOM, two spacers
  carry the rest, and the rule is `lens.js`'s **`window_step`** (pure,
  `lens.test.js`; the cut is `window_of`). The band is **held**: laid again
  only when the viewport nears its edge, a `WINDOW_STEP` (half a screen) at a
  time, cut on row boundaries so every visible cell lands on the row it would
  have unwindowed. The list is reachable by scrolling, so the flat field has
  **no `show more`** (the tree keeps its own); the lightbox still walks the
  question's own order (`Room`'s `display_ids`), and the per-cell × is gone —
  removal goes through the rail's fence and `SelectedButtons`.
- **A derive is not a failure, and a grid cell never holds a connection.**
  `Media`'s placeholder is `lens.js`'s **`tile_wait`** (pure, `lens.test.js`):
  a wait while the door builds it (`building` — its `202` + `Retry-After`) or
  one past `SLOW_MS` (400 ms), the member's own tile under it and no spinner.
  In `grid` the state is **motion, not a word** (the arrival sweep); `Couldn't
  load — retry` is kept for a door whose last word was a real refusal — **a
  slow answer may never wear the failure sentence** — and **Show, don't tell**
  means a cell with no picture shows its own placeholder, never the browser's
  broken-image mark.
- **A grid cell asks the rung its box lands on, and the thumb door never
  holds.** The attic wing's `Thumb` measures its own box and asks `thumb_href`
  at `attic.js`'s **`thumb_max`** — the square with the cell's area at the
  screen's density, snapped down the planner's ladder (125/250/500). The
  counter wing's counted cells scale the same way through `utils/media.js`'s
  **`poster_q_box`** — `poster_rung` over `IMAGE_LADDER` (125/500/1000/2000) —
  so an image's tile asks `125_2`; a **recording** keeps the gallery's
  `500_2`, its only policy rung (a waveform is a whole-track decode, so a
  second small rung is a second decode for a key nothing pre-warms). A
  sound's cell is in the poster wing even off the counter (`lens.js`'s
  **`poster_cell`**): an ingested recording has no attic thumb, but the
  policy pre-warms its waveform-or-cover for every audio row anyway, so the
  wall asks for the picture the box already built. Cold looks **queue**: `attic::thumb`
  answers every ask with `202 + Retry-After` (`Wait::Cell`), the probe honours
  the header and is bounded by 45 asks / 90 s, and the cell shows a coming
  picture as *motion* (the viewer's own hold lives at `media_get` only,
  `dbs`'s `wait::media_wait`). An `<img>` is never handed the door's URL — the
  probe fetches and only a `200` becomes an element (`alt=""`), a `204` is the
  glyph *still*, a `404` empties the cell — and the rung is **warmed before
  the grid mounts** (`facts/mine` queues `attic::THUMB_SMALL` through
  `attic::prewarm_thumbs`).
- **The browse flow is windowed too.** `shown_count` grows by `FLOW_STEP` as
  the scroller nears its bottom, and the rows that leave the top collapse into
  the flow's own `padding-top` — exactly their measured height (`lens.js`'s
  **`flow_step`**, pure, `lens.test.js`) — mounted again, newest block first.
  No re-asking a settled tile.
- **On a sheet ≤56em the field behind the rail is not rendered**
  (`.split:not(.phone-field) .gridwrap { display: none }`): the rail's opaque
  pane covers it, and the ▤ brings the field on screen.
- **One shape picker, and it is the rail's.** A layout (`flat` · `by-date` ·
  `by-person` · `by-kind` · `group-by` · `tree`) is a property of the question
  (`views.js`'s `SHAPES`, `Rail.svelte`'s select); the grid's own `Flat |
  Tree` seg is **gone** — a local override that wrote nothing. With the rail
  closed a tree view can be read only as a tree.

## 2. The snapshot — the box ships you your own facts

The client pulls one snapshot per session (module-scope cache; re-pulled,
debounced, on `media` and `tree` pings and told writes — an **ingest's** pings
ask the runs door and refresh the facts alone on the naming leg,
`docs/ingest_status.md` §6 — and **once on every mount of the room**, because
the cache outlives the island: a room that comes back to a snapshot the last
visit left asks instead of trusting it, through the same coalesced door the
pings use; `store.js`'s `ensure_snapshot`, `snap_mount.test.js`):

| door | serves | shape |
|---|---|---|
| `GET /kurji/facts/mine?after&limit` | every owned record's local facts, bar the ones still crossing | rows `{id, b3, name, kind, size, created, taken?{ts,confidence}, arrival?{how,batch?,path?}, counted, w?, h?, dur?}`, paged ~10k, `more`, and — **first page only** — `arriving?` (records still crossing) and `now?` (the box's clock, unix seconds) |
| `GET /kurji/ingest/runs` | the runs the asker's own records belong to (`docs/ingest_status.md` §6) — the run card's own ask: one request, one `owned()` walk, no facts pages and no places walk | `{runs: [{run, files, crossing, bytes, first, last, plan_files?, plan_bytes?, verdict, seen?, receipt?{host,path,hash,size}}], now}` — newest first, at most 8, owner-scoped |
| `GET /kurji/facts/places?after&limit` | where those records sit, pulled lazily (tree layout, machine strip, mtime clock, the resolve readout) | rows `{id, paths:[..], mtime?}`, `more`, `next?` |
| `GET /kurji/marks` | the librarian's own scores, word-major | `{words: [{word, kind: label\|person\|event\|shelf, marks: [[id, score, told]]}], colours: [[id, anchor, purity]]}` — owner-scoped, floored at 0.01, scores 2 dp |

**A pull is one of four states, and a spinner is never the last word.**
`snapshot.js`'s pure `pull_state({snap, started, err})` reads `idle` (nobody
has looked), `loading` (a pull is out, nothing landed), `ready` (a snap is on
screen, whole or partial) or `failed` (nothing to show, with a sentence beside
it). A landed snap **beats an error**. The latch's clock lives there too —
`pull_open`, `pull_expired`, `PULL_DEADLINE_MS` (30 s): **a failed pull must
not latch the door shut, neither must one that never settles** — past it the
room says `PULL_TIMEOUT_LINE` and the next ask may pull. `store.js`'s `pull$`
carries the state and the sentence, and a failed pull's shelf counts wear a
dash with the quiet line saying why. Sizes are known: 10 k records ≈ 1–3 MB
facts + 0.7–1.5 MB marks raw, 5–10× smaller compressed; first paint renders as
pages land. Scale seam (≥100 k): a worker, then WASM/vectors — named, not
built.

**A page costs its own size, and `places` pages a range of ids.** Both doors
walk the asker's ids in order and stop at the page. `mine` is `limit` rows,
resumed from the last while `more`; `places` examines the `limit` ids after
`after` and answers however many are placed, so **`more` can be true with an
empty `rows`** and the cursor is `next` — the last id *examined*.

**Still crossing sits out.** dacru sends a run's content first and its paths
last (`docs/anchor.md` §ingest), so between the two an ingested record holds
its bytes and nothing else — no place and no name (the name comes off the tree
leg). A real home ingest makes tens of thousands at once, junk crowding out
everything that arrived, so `facts/mine` leaves them out and says how many in
`arriving` — **on the first page and no other** — and the client keeps what
page one said (`fold_arriving`), so a line drawn from it cannot flicker while
the snapshot pages. A record joins the moment its leg names it; a drop is
never this.

**A run's own end state has its own small door.** One row per distinct
`arrival.batch`, carried by `GET /kurji/ingest/runs` (table above): counts
from the asker's own records on one walk, the verdict from the box's per-run
state (`slepau/kurji/src/db/plans.rs`) — `done` when a receipt landed, `sent`
when the caller announced its end (`POST /kurji/ingest/end`) or the plan is
met, `stopped` after the quiet window (20 min, `DEFAULT_RUN_QUIET_SECS`), else
`live`. **`crossing` is never a gate** (dacru files the naming leg last). The
`now` beside the rows is the **box's** clock; the facts page carries none of
it, and an old box shows no card. The runs door is owner-scoped: rows are the
**asker's own** records, and the receipt's bytes open through the owner-gated
blob door (`/kurji/blob/<hash>`).

**Honesty rule.** Local evaluation must equal the server's for everything it
evaluates: same grammar, same floors (`certain 0.80 · likely 0.60 · maybe
0.01` — `Detent::floor`, `slepau/kurji/src/db/views.rs`; lanli's
`LABEL_FLOOR`), same scores. What the snapshot cannot answer is **settling,
never guessed**:

- **Semantic text / near**: the live grid gates on the literal claim first
  (substring over name + the record's own mark-words, score 1.0 — "literal
  beats near"), and the box's scored set folds in when `POST /kurji/members`
  answers (debounced ~300 ms, cached per word). The ask rides the island's one
  lanli bucket (`snapshot.js`'s `ask_sets`), so the Words tail and the rail's
  tones never spend the bucket a lightbox walk's `/kurji/about` needs.
- **The word strip's cut is the nearest thing to a floor on `near`, and it is
  a person's hand.** A `near` word clause whose `threshold` is the cut is
  already a field on the wire, so a saved view remembers it with no new field;
  the island asks at `threshold: 0` (a zero cosine is not a hit —
  `near_scored` drops it), so the cut slides against the landed map with **no
  second ask**. A cosine at or above the cut is in, and a **name-literal hit
  is in at any cut** (`near_scored`'s `literal ||`); **no fixed cut is right
  for every word**.
- **mtime clock / machine / tree / places spread**: absent until the whole
  `facts/places` walk lands; a short walk is a **state with the door's
  sentence** (`snap.sources.places`), never a zero count.
- **One answer state per source.** `snap.sources` says of each of the three
  reads whether it **landed**, is **loading**, came back **partial**, or
  **failed** — the box's sentence beside the last two. `facts`: the door
  states **no total** (`facts.rs`'s `MinePage`), so a short pull is `partial`
  and `of N` is `…`. `marks`: **a failed read is unanswered, not an empty
  vocabulary** — the marks-judged clauses settle and **every** strip's numbers
  read `…`. `places`: the tree walk above; a read that failed after something
  landed is a state on the snapshot.
- **The ask rules — one state per word-set, too.** `snap.sets` holds a `Map`
  when the answer landed, `null` while an ask is out **inside its deadline**,
  and `{refused: <sentence>}` for a definite no — the door's words, or the
  deadline's (`ASK_TIMEOUT_LINE`, `again: true`). A wait and a refusal must
  not read alike, and **the wait is bounded**: past `ASK_DEADLINE_MS` (20 s)
  the ask becomes that answer, and the one re-ask it is owed (`ASK_TRIES`)
  leaves only from the settling loop's own wake. `snap.asks` is the
  bookkeeping (`expire_asks`, `owed_sets`, `ask_wake_ms`).
- **An unreadable clause answers nothing** (§3): a kind, window, clock, seed
  or detent word this build doesn't speak — or a payload in a shape the wire
  never had — is the box's own sentence (`views.rs`'s `Filter::unreadable`,
  verbatim), never false and never vacuously true.
- **One source of truth for asks.** A `/kurji/members` answer is about a
  **corpus** (`snapshot.js`'s `same_corpus`); it lands only while that corpus
  is live, and a fresh facts page or marks read retires every answer asked
  before it: no re-pull keeps a stale set, no landing rewinds a fresh page,
  and no page of a pull primes the cache.

`docs/kurji.md` ("Per-record *strength* is still never invented — but it is no longer absent") updates, not inverts: strength is never *invented*, it is now *read*.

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
question = { membership, q, clock, order, layout }   // the clock is part of the question; q = the live tail
exclude  = fence.out    // the view's own subtraction
```

- **The grammar is `views.js`'s, exactly**: `all_of` AND, one `any_of` OR
  owned by one dimension, `none_of` NOT, `folders` union on top, `folders_out`
  subtracted (§5). **A strip's legend says which its own chips got**
  (`composition_word`: `any of` when another tap widens, `all of` when the one
  OR is another dimension's), so a second Place word that must AND says so
  rather than leaving a person to read an empty grid as a bug; a hovered
  slab's number is `of the rest` — the question without its own dimension —
  never "of these" on a grid it was not scoped to.
- **The live tail is a filter the moment it's typed** — it gates the grid,
  carries its own detent row, prices every strip; Enter only buys it a durable
  pill.
- **Closest** mirrors lanli's rank (weighted mean of per-clause bests at the
  0.01 floor, unranked absent).
- A chosen filter whose word-set hasn't landed **excludes nothing and says
  so** (`settling`), exactly as the server's `complete:false` refuses a
  subset. A set the box **refused** is not a wait: `why` carries the door's
  sentence, and a surface says it rather than "still asking".
- **A clause nobody here can read settles the whole question** (the guards:
  `views.js`'s `read_filter` + `FILTER_KINDS`). The server refuses such a view
  (`Filter::unreadable` → `count: null, members: null`), so the room may not
  judge a member false: an unknown kind, window, clock, seed kind or detent —
  or a payload in a shape the wire never had — settles its dimension, vacuous
  for its group's polarity. The grid stays the honest superset, `none_of`
  never becomes "the whole library" as a *number*, and `why` carries the box's
  sentence.
- **The reading is pinned by one corpus both languages answer to.**
  `config/view_membership_vectors.json` holds cases of records, a question, a
  stub librarian's answers and the held set; `web/apps/kurji/parity.test.js`
  runs it through `sweep`/`sweep_cold`, the server through
  `DB::resolve_membership`/`DB::resolve_view`
  (`slepau/kurji/src/db/parity.rs`). Every case answers identically on both
  sides or declines on both, and the constants kept twice (`WINDOW_SECS`,
  `FLOORS`, `NEAR_CUT`) are pinned by behaviour — a case puts a record exactly
  on the edge and one just outside it.
- **Settling carries why.** `settling` is the dimensions a screen names —
  `rail.js`'s `DIM_WORDS`: words · similar · machines · touched · folders ·
  the library · places · the librarian; `why` is the sentence for the ones
  that are not a wait.
- **One read of a filter**: `views.js`'s `read_filter` (the `FILTER_KINDS`
  table, one row per kind: its fields, payload normalization, which part of
  the snapshot judges it, whether it needs a `/kurji/members` ask) is the one
  door every key and cache goes through — `filter_key` (chip identity),
  `filter_sig` (`question_key`'s part), the members cache key and `need_sets`'
  skip.
- **One answer per question.** `sweep(snap, question, exclude)` is memoized
  per snapshot under **`question_key`** (exported; `rail.js`'s strips memoize
  under the same key). The key carries the membership's three groups and two
  folder lists (each filter's type, word, detent and payload), the typed tail,
  the clock and the order, the pinned `now` **only when the question rolls a
  window**, and the view's own `exclude` (`fence.out`, a sorted id set). Order
  is sorted out and `layout`/`group` are **not** in it (`sweep` never reads
  them). A changed tail, cut, clock or snapshot misses and derives again:
  `engine.test.js` holds every memoized row against `sweep_cold` over
  one-part-different questions. Bound: 8 questions per snap.

## 4. The rail — play's, faithfully, on the engine

`Rail.svelte` is the extraction of `ViewBuilder.svelte` (since dissolved, §1) plus the head,
re-based on the sweep. Its contract: **takes `question` + `sweep` (+ snapshot-derived offer),
calls `on_change(question)` once per commit — it owns no grid, no network.** Everything below
is play's spec, at its exact values:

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
| rings | told/rule (score ≥ 0.999): the certainty ring, the strips' own violet `hsl(265 70% 62%)`; a literal text hit: gold `hsl(50 90% 60%)` |
| wash loudness | browse `TINT_BROWSE` 0.4 · build `TINT_BUILD` 0.85 |
**The Words strip's row is `words` | bar.** One word, two filters, and the
mode says which one the question carries — the three-step detent row under the
ask is gone, and only for this strip: a label, a person, an event and the
shelf still price `certain · likely · maybe`.

- **`words` is not "exact".** It is the librarian's own words: `text` is
  lanli's search, a case-insensitive **token** match over the name, the look's
  caption, tags and readable text, what people told it, and the labels
  (`slepau/lanli/src/search.rs`), weighted so a told word (5) or a caption (4)
  outranks the file name (1).
- **`bar` is the correlation itself:** a `near` word clause scored by the
  model's own cosine (`near_scored`). Forty cells of 0.025 over 0 → 1
  (`correlation.js`'s `CELLS`/`BUCKET`), density as the strip's hue; a cell of
  at most `TICK_MAX` (8) hits draws individual dashes at their exact score,
  and past eight the cell is its colour alone. The cut is the bright vertical
  rule, and **the number behind the bar is allowed on screen while a person
  drags it**; at rest the line says what the cut includes (`412 of 1,078`).
**The two mode buttons are peers; the bar is the only inert thing.** The
selected one is *marked* (the strip's hue on its edge and ground) and the
unselected keeps the row's live grammar, so the pair reads *selected / not
selected*, never *on / broken*. Inert is a property of the correlation, not a
mode: under `words` the bar keeps its slot and its picture, greyed (`filter:
grayscale(1)`, `opacity: .42`) and deaf to the hand (`pointer-events: none`).
With no word in hand both are disabled.

**Where the cut lives, and why nothing new is on the wire.** The cut is the `near` clause's own
`threshold` — `Filter::Near { threshold: Option<f32> }` is already a field on the view blob
(`kurji/db/views.rs`) — so a saved view remembers a continuous cut with **no new field**.
Switching a word between `words` and the bar swaps the clause in place, same group, same index;
the distribution costs **one ask per word** at `threshold: 0`, and the floor then slides
locally.
The floor is coarse recall and the **rank is the real answer** (`Closest`): no single cut is right
for every word (`docs/kurji.md` holds the numbers), so the person sets the recall they can see.

**The rows in the words strip say what they count, and the axis keeps its slot.** The bar reads
`9 of 11 kept` (the word's landed near set, cut), the librarian's own words read `6 of 12 in the
words` (the word's members, of the box); while the box is still answering, the line *says* the wait
— `… asking`, never a bare `…`.

**The ask row is an input, and it is one line tall.** The row **cannot wrap**: the box's text
*is* the question's words — type to add, backspace to remove — so nothing can reflow under the
hand, and the input keeps a box and a floor inside the row's 2.15em (`.ask`'s `nowrap` and
`min-height`). The kept-word chips went with the field fold.

**Stillness.** `.head` rows fixed (top 2.4em, the two lines 1.5em, the modes
row 2em, the tip slot 1.4em) and nowrap; vocab row 6.4em (folded off —
`Rail.svelte`'s `SHOW_VOCAB`), People open 6.4em, Places open 10.7em — each a
fixed box that scrolls inside itself, and the strip hands each **two boxes'
worth** (`rail.js`'s `SLOTS`: 12, 12, 20); detent rows 1.9em always rendered;
the histogram always 48 bars; the Machines strip always present — **no slot
may appear, grow, or reflow under a finger.**

**And the lines in those slots fit — sentence or number.** A slot's height is fixed and its prose
wraps inside it, so nothing under it moves. The Words row's line gives what it needs to the bar
(`flex: 0 1 auto; min-width: 0`, an ellipsis as the guard) and its idle hint is `type a word to
see it land`; the head's count line is the one line left ellipsizing.

**On a sheet ≤56em the rail is not a column, it's a pose.** `Room.svelte` (≤56em) gives the rail
the whole area below the toolbar (a fixed, opaque pane over the grid, full width), and the field
gets the whole sheet when it's up, with a one-line bar at its foot (the head line + `strips ▴`).
The ▤ puts the rail away, the bar brings it back; build is still rail-open, browse still
rail-closed.

**Response**: every `pick`/`tune`/`drop`/type/drag hits the engine synchronously — grid, counts,
histogram, detents, tree repaint in the same frame. The only debounces left: the PATCH (800 ms),
the members ask (~300 ms), the marks/facts re-pull on pings. The filing poll **yields**: no
sooner than 5 s after any lanli ask (`lanli.js`'s `POLL_YIELD_MS`).

**The rest of §1.8, all in scope**: distinct lenses per strip (`person`,
`shelf`, `strength`, `token`, `word` join `date`/`kind`/`arrival`/`meaning`);
chip-to-select for detents (a chosen pill selects on tap, × removes); slab
first-hover paints from the local word-tone cache; the resolve *readout* (word
→ folders with counts, a pure marks×places join) with its × writing
`folders_out`; `+N` honest per the wire's grammar; quiet pills keep their
slots. The chip-hover paint and the pill must never disagree — both read the
same snapshot.

## 5. Server work — the doors

All live. The counted chip is `Filter::Counted(bool)` (kurji), speaking
`{"type":"counted","value":true}`;
`is_local`/`matches_local` = `DB::on_the_counter`, `dimension()` `"counted"`, invert refused naming
the PATCH verb. `Membership.folders_out` (kurji) is `#[serde(default)]`, the subtractive twin of
`folders` in `resolve_membership` — the resolve popover's ×. `GET /kurji/facts/mine` and
`GET /kurji/facts/places` are the facts-door idiom (`db/facts.rs`), owner-scoped and cursored over
the owner's own id index, shapes as §2: `places` reads the tree's blob index per record
(`Tree::entries_of`) and folds the same `mtime` clock the filter answers by — the box's own
reading, every machine's entry and receipts included — while listing only the records some entry of
the asker's names: the clock is never asker-scoped, the *row* is. Neither door walks the tree or
the corpus. `GET /kurji/marks` (lanli) is the `vocabulary()` walk floored at 0.01,
answering `(id, score, told)` per word plus the colours block; person is told-only, shelf derives in
the same walk. Unchanged: `POST /kurji/members`, `views` CRUD, `views/{id}/paged` (dacru, compat).
The counts door is retired, and **no per-record score rides the paged
answer** — the open question resolves client-side via marks.

**The membership's reading is pinned by one corpus both languages answer to** (§3 owns the corpus):
the Rust half is the parity test (`slepau/kurji/src/db/parity.rs`, through
`DB::resolve_membership`/`DB::resolve_view` with a stub librarian built from the case's own
answers), the room's half `web/apps/kurji/parity.test.js`. Every filter kind, both folder lists, the
`fence.out` subtraction and every word a newer box can write has a case, and the constants the two
sides keep twice (`Window::secs`/`WINDOW_SECS`, `Detent::floor`/`FLOORS`, `Near::cut`/`NEAR_CUT`)
are each pinned by a case whose held set moves when that number moves.

**How a missing answer is read is part of the corpus, not a code detail.** A clause with no
`answers` row models the door above it not answering: a `label`/`person`/`event`/`shelf` clause
is the marks read not answering (the client marks that source failed, the stub is honestly
absent), a `text`/`near` one a `/kurji/members` set that never landed. Both settle; neither
answers an empty set that would read as "this view is empty" —
`a_meaning_clause_the_stub_cannot_answer_declines` is that decision on the record.

**Spellings no writer in the tree produces are refused, and each is a corpus case**: a `counted`
that is not a bool (`{"type":"counted","value":"false"}`) is unreadable, never the on face a
`!!` would print; a `date_range` with no content (`{"type":"date_range","value":null}`, or the
`value` key absent) is unreadable, never "any date at all"; a `machine` naming no machine
(`{"type":"machine","value":""}` or `"//"`) is unreadable, because `hosts/` is *every*
machine's tree, never none; a word-valued clause whose word is not a string
(`{"type":"batch","value":5}`, `{"type":"label","value":5}` or `{"name":5}`) is not the word
`"5"` — the box's `String`/`Scored`/`SeedWire` decode fails the clause into `Filter::Unknown`;
and a non-string or blank entry in `folders`/`folders_out`, or a folder list that isn't a list,
is a `Membership` this box cannot decode — kept verbatim and never served. (`""` is the tree's
own root: the walk under it is *every* record the tree names, the same "everything" a machine name
that names no machine refuses.) The box's reading is the authority: where the box refuses, the room
settles with the box's own sentence and produces no number.

## 6. The head and the search box

The head reads play's line: `{count} of {total} · {places} places · {loose} added by hand ·
{undated} undated`, with the inventory sentence on the blank question, and it says when a narrowing
is transient — "wedding · narrowed — not saved" — until the PATCH lands. The count is the **held
set's**, so a view whose `fence.out` keeps records back says so beside it. A record with bytes and
no name is a member of no view (§2), so the held set is only what the box can describe: the head
also says how many owned records are still crossing — `everything · 1,111 · 247 of yours still
crossing` — off the box's own `arriving` (`snap.arriving`, folded once from page one, §2), never
off the sweep. The clause says **of yours** on purpose: the box counts every owned record still
crossing, a house fact and not a subset of the view on screen.

**No number on either head comes from a settling sweep.** A settling dimension makes every count a
superset, so the count *and* every clause counted off the same sweep — places, `added by hand`,
`undated`, the blank line's inventory rows — reads `…`, and the denominator too (the facts door
states no total, §2). The crossing count is the exception: it is the box's own (`snap.arriving`),
not the sweep's, so it prints beside a settling `…` — and when the box said nothing, or nobody is
crossing, it adds nothing, never a zero. Where the librarian hasn't answered the blank line says
`… about the librarian's words`, and the rail's strips read `…` too — **every** strip's numbers: a
strip is scoped all-but-its-own-dimension (§3), so a settling clause can only cut its count when
it lands, and a bound is not the answer. The rule is `rail.js`'s **`head_of`** (pure,
`rail.test.js`; `count` arrives as `null` when the sweep settles), and the `dirty` flag it is
handed is the persistence loop's own comparison (`asked_shape(question) != saved_shape(view)`,
plus a typed tail) — so the line and the PATCH can never disagree, and **every saved view, the
home view included, wears it**. The blank `+` scratch says nothing; `rail.js`'s `count_line` is
the other half — the blank question's inventory line, **two screens wear it**: the rail's head and
the phone's field bar.

**Waiting and failed must not read alike.** A pure wait owes **no sentence**: `rail.js`'s
**`settling_line`** answers `""` while every reason is a wait — the head's count is already a `…`
— and where the box refused or a clause can't be read it is that sentence, verbatim. The build
pose's head note is the same rule in the strips' own words (`Field.svelte` off `rail.js`'s
`settling_note`: `still settling: words · machines`, or the box's sentence). Those lines clear the
parked gear's top-left corner as one `.notch-clear` block (`Room.svelte`: the shell's own
`--gear-notch-w` plus its 12px of air).

Search lives in the rail's Words tail: one box, one direction, instant
literal, settling semantic. The chrome's overlay
(`@comps/Search.svelte`, on Ctrl-K) is the other search — filenames, one
island or all.
**The room keeps no second box**: a tab switch replaces `question$` and the
tail reads that `q` directly, so text can never outlive the question it was
asking.

## 7. What this killed from the findings ledger

(The bench plan itself is gone; `docs/lanli.md`, "The bench (open)", keeps ids 4.4–4.9.) Where
each surviving rule lives now:

- the 96-item cap, its local ids and the dead ←/→ (`view_list$`'s single
  writer) → §1's **windowed field** (`window_step`), a tab switch replacing
  the question; `FILTER_TYPES` → `FILTER_KINDS` is the table (§3), and this
  document is the missing contract.
- **a read that failed was rendered as a deletion** → the room's read states:
  `views.js`'s pure `load_state(err)` (only the door's own 404 is `gone`; a
  paced or broken door is `refused`), with `load_line`/`refusal_line` as the
  sentences and `refusal_sentence` never handing an HTML/JSON body through.
- **a failed or hung first pull was a wordless spinner forever** → §2's four
  pull states and the deadline; a failed pull's shelf counts read a dash.
- **the search box outliving its question** → §6's one box, on `question$`.
- **the shelf's three-thumb strip asked the image door for everything** →
  `lens.js`'s pure `strip_tile(fact)` is the shelf's whole ask — the member's
  own row, the pre-warmed poster key, `grid`.
- **the Library was not a view** → §1's home view: it *is* the home view, so
  it has a record to compare against and wears the same *narrowed — not saved*
  line (§6); the rail's name field renames it (a PATCH, never a mint); `+` has
  its own address (`BASE/new`). The old gate table is now ordinary view gates:
  `$view_id$ === view.id` guards the PATCH, the fence/drop/✕/edge gates need
  an id and have one, the shelf renders the home card with Rename and no
  Delete.
- **a wait wearing the failure sentence** → §6's `settling_line`: a pure wait
  answers no sentence, a refusal answers the box's.

Those rules are pinned where §1–§6 say they are (`views.test.js`, `rail.test.js`,
`engine.test.js`, `lens.test.js`, the pixel lane's shots). Owed items — K5, K7–K17, the tree
branch's own render limit, the phone's rail-up pose, and the visible half of the load
sentences (`store.js` is not node-testable, so the pure rules and call shapes are pinned,
the words not) — live in `docs/ui/plan.md` §Owed.