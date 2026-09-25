# the room's feel — latency and grammar, measured

> **Status: report** (dated audit, 2026-09-22). A *measure-and-read* audit of
> how kurji's room feels at the owner's own size — what a gesture costs, what
> the box is asked while it happens, and what the rail's grammar says while it
> is doing it. Measured at `067ea0b3`, in the `mush/72` fork, against the
> pixels lane's own stack (`auth, chunk, kurji, lanli`) with real chromium.
> **No source changed**: the diff is this doc and one row in
> `docs/readme.md`. The instrument that took the numbers is scratch —
> `web/e2e/pixels/feel.mjs`, a scaled `seed.mjs`, `stack.nu`'s `--services` —
> and is deliberately **not committed**; §2 states the method so a person can
> retake every number, and the main checkout's `.tmp/pixels/feel/` holds the
> PNGs, the `measurements.json` each number came from, and a copy of the
> harness itself (`feel/`-beside-the-evidence: `harness/feel.mjs`,
> `harness/seed.mjs`, `harness/stack-services.patch`).
>
> Read beside `docs/ui/audit_rendering.md` (the type/space/overflow audit whose
> method §4 reuses — its R1–R12 are not re-found here, they are cited) and
> `docs/ui/audit_kurji.md` (the read side; its K4 poster refusal is the one
> lit "broken" pixel this audit also hit). `docs/room.md` §1–§4 is the
> contract the grammar is judged against.

## 1. The answer in five lines

1. **The room answers in a frame or three, and then keeps working for
   seconds.** A boot paints the grid at 136–627 ms (`dcl` 54–258 ms), and the
   first screen then asks the picture door **142 times** — one per tile. On
   the owner's own box a single second holds **356** such asks (twelve seconds
   in its log hold ≥100), and a fresh record's picture took **3.5–4 s** each
   in the harness: the room is usable early and *finished* late, which is what
   "slow" feels like when you are looking at the grid.
2. **Every keystroke and every drag frame re-derives the whole room on the
   thread that paints** — one full-corpus sweep, all eight strips, one fence
   walk, and the field re-renders every cell the question holds (449
   measured; the owner's is 1,077). At 449 records a letter answered
   in 38–97 ms and the cut's worst frame gap was **60–113 ms**; at 12 records
   the same gestures were 36–46 ms and 17–37 ms. The curve bends with the
   corpus, on one machine, so the owner's 1,077 sits above everything measured
   here.
3. **The semantic settle is a flat 300 ms tax on a cheap ask.** `/lanli/members`
   answered in 9–20 ms (21 KB at 449 records) on the debug box; the wait a
   person sees is `debounce_trailing(…, 300)`, and the row spends it saying a
   bare `…`. The shared lanli bucket is what makes that wait sometimes much
   longer (the owner's log: 231 refusals on the stats poll alone).
4. **The clunk is real, and it is three things**: a peer mode button greyed
   like a disabled one (`words` while `bar` is on), a placeholder that reads as
   a clipped chip (`and…`), and hint sentences whose *actionable* tail is what
   the ellipsis eats — `no occasions named yet — type to search every word` is
   367 px in a 324 px box at 1600 wide, so it is cut at **every** width, not
   just the owner's.
5. **Nothing here needs a new subsystem.** The doors are fast at this size,
   the snapshot is one page, and the pulls are 106 KB/36 KB measured (356 KB
   worst on the owner's box). The cost is *how many pictures one screen asks
   for* and *how much is re-derived per event* — money that can be spent
   better without moving a single door.

## 2. The method — so the numbers can be retaken

**The lane.** `web/e2e/pixels/`'s harness (`cdp.mjs` + `shoot.mjs`) grew a
driver, `feel.mjs`, that builds the worktree's bundle, raises its **own**
stack on the stack lane (`stack up --services auth,chunk,kurji,lanli`, so the
room has a librarian), logs in as `alice`, lands a corpus through kurji's own
upload door, drives headless chromium over CDP, writes
`<checkpoint>-<w>x<h>.png` + `measurements.json` per flow to the **main
checkout's** `.tmp/pixels/feel/<flow>/`, and takes the stack down again.
Every command is in §7. `scripts/stack.nu`'s `--services` (auth, chunk, kurji,
lanli) and a scaled `seed.mjs` (`count`/`skip`) are the copies the pixels lane
already carries in this base's neighbourhood — scratch, uncommitted here.

**The corpus, and one honest failure.** Records land the way a person's do —
`POST /kurji/kurji` with a `Content-Disposition` filename, contents generated
as small distinct PNGs/text — so the room's own doors decide what exists.

| flow | records asked for | facts the room served | why |
|---|---|---|---|
| `small` | 12 | 12 | the lane's own corpus, for the shape of a small room |
| `large` | 1,077 (12 + 1,065) | **449** | see below |
| `walk` | — | — | the same `large` box, one size, for the lightbox drill |

The 1,077 landing **did not settle**: the upload door answered 200 for all
1,065, the blob store holds the bytes (985 files under the stack's `pool/`),
but 600-odd records never learned their content hash, and `facts/mine` skips
exactly those rows (`slepau/kurji/src/db/facts_mine.rs:163-168`), so the room
itself could only see 449. The stack lane's own service logs carry 1,221
`Couldn't commit log records: … No such file or directory` errors that the
owner's dev lane's logs **do not have** (0 matches in `.tmp/run/kurji.log`),
so this is named as a **lane artifact, not a product finding** — and the audit
therefore measured 12 and 449, and says which conclusions are linear in the
corpus (they are marked as such in §4). A room that only serves 449 of 1,065
accepted uploads *is* worth a look, but not from this seat: it needs the dev
lane's own eyes, not the stack's.

**The sizes**, and why each is in the sweep: `1600x1000` (a desktop window),
`1100x800` (the rail at its `clamp(18.5em, 23vw, 21em)` floor — 23vw only
reaches 18.5em below ~1528 px, and the owner's own screenshot is a roomy-window
shape), `390x844` and `320x844` (phones, where the rail takes the whole sheet
and `Tabs` scrolls sideways).

**The instruments.**

- **A gesture's own answer** — `changed_ms`: `performance.now()` at the event,
  then a `requestAnimationFrame` loop that evaluates a per-checkpoint predicate
  (the rail's count line, the axis' `off` class, the cut's `left`, the
  lightbox's presence) and records the first frame it differs. This is the
  number a person feels for that gesture.
- **When the screen stopped moving** — `settle_ms`: a `MutationObserver` over
  the body; the last mutation before two quiet frames. At 449 records this is
  usually *not* the gesture: it is the picture loads that follow, so it is
  reported as its own column and never as "the gesture".
- **Frames** — the same rAF loop counts frames and the worst inter-frame gap
  in the window (the drag's number).
- **The asks** — `Resource Timing` cleared per gesture: every resource that
  started in the window, with path, duration and bytes. (Attribution is by
  time, so a picture that was already in flight lands in whichever gesture
  window it started in — this is why some "asks" counts are large and are
  labelled as background traffic, not as the gesture's own.)
- **The doors, from node** — five timed `fetch`es per door with the same
  cookie (median/min/max), so a slow gesture can be split into client work and
  server work.
- **The owner's box, read-only** — `.tmp/nginx/dev/logs/access.log` (10,681
  lines, 16–22 Sep). Its format is the **common log format**: request, status,
  bytes, referer — **no timings at all**, so it is used for *what the box was
  asked and how often*, never for how long. The server half of every latency
  here is the debug profile, which is what the owner's own box runs too.

**The checkpoints** a flow drives, per size: `boot` (navigate → the first
tile/state), `browse`, `walk` (a tile → the lightbox, then Escape), `tab` (a
tab switch), `rail` (the pencil → the builder), `type1` (one letter into the
ask), `typed` (the word `guitar`, then the settle), `bar` (`words` → `bar`),
`drag` (the cut dragged across the axis), `ask3` (two words kept, then the
third typed — the owner's own `mom | cheese × | and…` pose), `rail_close`, and
`field` on phones (the rail's ▤ pose).

**Four caveats, said once.**

1. **Reduced motion is on** in every run above (`cdp.mjs` emulates
   `prefers-reduced-motion: reduce`, which `Room.svelte` reads to skip
   `startViewTransition`), because the harness wants stable screenshots. A
   `--motion` control run is in §3.4: it did not separate from the
   reduced-motion run on a shared box, so the transitions are a caveat on
   every number here rather than a measured term.
2. **The profile is debug** — kurji, lanli and nginx on this box are the same
   debug binaries the owner's dev lane runs, so the doors' 10–30 ms are the
   owner's own cost, not a colder machine's.
3. **The harness's corpus is drop-arrived, the owner's library is
   ingest-arrived.** A dropped record is on the counter wing and its tile asks
   the **conversion door** (the 3.5–4 s pictures); all 1,078 of the owner's
   records are `arrival: ingest`, so their grid renders the **attic wing** and
   asks the cheap thumb door (their log: 5,433 answers in ~2–4 ms of bytes,
   119 `202` warms). Both paths are reported where they differ; a fix for one
   is not automatically a fix for the other.
4. **The room's floor heights are the reason some clips are everywhere.**
   `.rail` is `clamp(18.5em, 23vw, 21em)` and every rail row is a fixed
   height, so a sentence that does not fit 324 px does not fit *any* window —
   §4's clipping findings are all of that kind, and the 320/390 px shots
   (rail full-sheet) are the control that shows it.

## 3. The numbers

### 3.1 What a gesture costs

`changed` is the gesture's own answer; `settle` is when the screen stopped
moving (usually the pictures). `worst` is the worst inter-frame gap inside
the window; `asks` is every resource that started in it (background picture
loads included, which is why `type1` can show 43).

| checkpoint | 12 records | 449 records | what it is |
|---|---|---|---|
| boot (grid visible) | 140–374 ms | **136–627 ms** | navigate → first tile (dcl 54–258 ms) |
| tab switch (`changed`) | 30–113 ms (settle) | **11–93 ms** | a lens tab, back to the Library |
| rail open (`changed`) | 50–164 ms (settle) | **82–235 ms** | the pencil → the builder |
| one letter (`changed`) | 36–46 ms (settle) | **38–97 ms** | `g` into the ask, local path only |
| the word + settle (`changed`) | 19–216 ms (settle) | **45–162 ms** | `guitar`: literal first, then the ask |
| `words` → `bar` (`changed`) | 34–76 ms (settle) | **49–173 ms** | a local cut, no round trip |
| drag the cut, worst frame | **17–37 ms** | **60–113 ms** | one cut per rAF, whole room per cut |
| drag, quiet again | 313–451 ms | 335–565 ms | the trailing re-render + pictures |
| rail close (`changed`) | 15–85 ms (settle) | **19–32 ms** | the pencil again |
| the walk (`changed`) | — | see §3.4 | a tile → the lightbox |

The 12-record column is `settle` throughout (that run predates the predicate
instrument); the 449 column is `changed` for the gestures marked so, and
`settle` for the two rows that say so. `changed` is the stricter number — the
comparison "12 → 449" is therefore settle-to-changed in places and reads as a
floor for the small room, not a like-for-like.

Three readings of that table, because they are not the same claim:

- **The small-room numbers are already ~40 ms a gesture.** At 12 records the
  room is not "instant" either; the floor is the room's own work (a sweep, the
  strips, a Svelte flush), not the corpus.
- **The corpus moves the drag first.** The cut's worst frame gap goes from
  17–37 ms to 60–113 ms between 12 and 449 records — a stutter a person sees.
  The keystroke's own answer moves far less (36–46 → 38–97 ms), because the
  grid under it renders a 240-tile slice at both sizes and the expensive
  per-word work (the literal set) is cached per (snap, word).
- **The settle after a gesture is mostly pictures**, not the gesture: 313–451
  ms at 12 records and 335–565 ms at 449, both tracking the picture loads that
  the boot and the drag leave in flight.

### 3.2 What one open dials (449-record box, debug stack)

Medians on a quiet box. The same doors measured **120–143 ms** when the box
was also cutting pictures and running a second chromium — so these are a
light-load floor, and the shape (a few fast bodies, then the pictures) is what
holds at any load.

| door | measured (median) | bytes | owner's box (log, avg/max) |
|---|---|---|---|
| `GET /kurji/facts/mine?limit=5000` | 22–30 ms | 105,468 B | 281,479 / 355,636 B |
| `GET /lanli/marks` | 21–24 ms | 35,871 B | 93,618 / 134,234 B |
| `GET /kurji/facts/places?limit=5000` | 12–27 ms | 57 B | 114,101 / 137,866 B |
| `GET /lanli/stats` | 11–16 ms | 508 B | 532 B, polled every ~3 s |
| `POST /lanli/members` (word) | 18–20 ms | 21,279 B | 7,919 avg (44 asks, 1 refused) |
| `GET /kurji/kurji/{id}?type=image…` (a picture) | 14–31 ms warm | 2,063 B | 527 × 200, avg 34,890 B |
| `GET /kurji/kurji/{id}?type=image…` (no picture) | **400** | 17 B | **34 × 400** on one record |

and the boot's own composition, from `Resource Timing` (a 1100×800 open at
449 records): **142 picture requests** (`/kurji/kurji/{id}`), one facts page
(105 KB), one marks body (36 KB), one stats ask, then the bundles. The first
screen renders 240 tiles (`Room.svelte:411` `STEP = 240`) and every one of
them asks; the 1600 and 390 runs caught the window before the pictures
started (26 and 34 resources), the 1100 and 320 runs caught it mid-burst.

### 3.3 The owner's own box, from its log

| what | count | bytes | note |
|---|---|---|---|
| `facts/mine` pulls | 30 | 281 KB avg | one page each (`limit=5000`, no `after=`): at 1,077 records the pull is **not** paged |
| `lanli/marks` | 29 | 94 KB avg | per boot |
| `facts/places` | 29 | 114 KB avg | the tree walk, per boot |
| `/kurji/blob/*/thumb` | 5,433 × 200, 119 × 202, 24 × 204 | ~2–4 KB each | the attic wing's tile door |
| thumb asks in one second | **356** (21/Sep 23:10:40) | — | twelve seconds hold ≥100 |
| picture conversions | 527 × 200, 34 × 400, 7 × 499 | 34.9 KB avg | the 400s are all one record — K4 |
| `lanli/stats` | 769 (231 × 429) | 520 B | the filing poll, ~3 s apart |
| `lanli/about` | 125 × 429 | — | the walk, refused with the same bucket |
| all refusals | 488 × 429, 63 × 404, 35 × 400, 33 × 403 | — | the door pacing itself is ordinary weather |

No timings: the format is the common one. What it establishes is shape and
frequency — a boot pulls three bodies (~490 KB) once, and then the *pictures*
are the traffic, hundreds at a time, which is the same story the harness
measured from the other end.

### 3.4 The walk, and the motion the harness turns off

| what | 12 records | 449 records |
|---|---|---|
| a tile → the lightbox (`walk`) | — | **71.5 ms** at 1100×800 (page clock, from just before the click to the frame the lightbox exists) |
| the walk's asks | — | `/kurji/kurji/{id}/spots` (27 ms), `/refs` (47 ms), `/lanli/about` (20 ms) — and then the **neighbour's** `spots`/`refs` prefetched: 7 asks for one click |
| the rail open with motion on (`--motion`) | — | 162 ms vs 156 ms with reduced motion — **inside the noise** of a shared, loaded box; the transitions are not the dominant cost (see §6) |

## 4. Findings, ranked by how often a person hits them

The rank is the *frequency × visibility* a person meets: the mode row and the
ask row are in front of them the whole time the builder is open; the picture
burst is on every open and every scroll; the drag stutter is once per drag.
`one-liner` = one file, one session; `wave` = a shared decision plus a pass.

| id | what a person hits | evidence | "fixed" means | smallest version | size |
|---|---|---|---|---|---|
| **FEEL-1** | "with **bar** selected, **words** looks *disabled*" — the owner's own words, and it is the only mode row they have. | `Correlation.svelte:170-192`: `.m` is `color: var(--text-muted)` on an 8% ground; `.m.on` is `--text-bright` on 20% with a 65% border; `:disabled` adds `opacity: .5` (`183-186`). The *axis* alone is genuinely inert under `words` (`207-211` `grayscale(1) opacity .42 pointer-events:none`) and its grey *is* honest. | the pair differs by **selection**, not by availability: both words bright; selection = border+ground (and the inert axis keeps its grey, because it is inert). | drop `color: var(--text-muted)` from `.m` (keep it for `:disabled` only) | one-liner |
| **FEEL-2** | "it's slow to show me the pictures" — every open, every scroll: the first screen asks the picture door **142 times**; a *fresh* record's picture took **3.5–4 s** each (drop-arrived → the conversion door). The owner's log: **356 asks in one second**, 5,433 thumbs over four days, 119 `202` (still working). | `Room.svelte:411` `STEP = 240`; `Room.svelte:943-949` a counter tile is a `<Media query="type=image/webp&max=500_2">`; `Room.svelte:952-962` an attic tile is `<img loading="lazy" src={thumb_href(…)}>`. Harness: 142 `/kurji/kurji/{id}` in the boot window. Log: the thumb door is fast when warm (2–4 ms) and the conversion door is not (the 3.5–4 s are the planner deriving). | fewer, later, cheaper picture asks: a first screen that asks for what is on screen (not 240), and a record that is *dropped* gets its cheap tile immediately instead of after a derive. | lazy margin / first-page `STEP` as a decision, and a placeholder tile for a counter record whose derive is still running | wave |
| **FEEL-3** | the grid *stutters while you drag the cut*: worst frame gap **60–113 ms** at 449 records (17–37 ms at 12), settle 335–565 ms. And every letter costs the whole room: `sweep` over all facts × all dimensions, then `strips_from` over all eight strips, then `apply_fence`, then the field re-renders every cell the question holds (449 measured; 1,077 on the owner's box). | `Room.svelte:180-183` (sweep/offer), `Rail.svelte:148-149` (`strips_from` per question), `engine.js:486-497` (the one pass), `618-623` (the sorts), `engine.js:116-155` (only per-*snap* caches), `correlation.js:134-159` (`bar_of`, three O(hits) passes, no memo), `Field.svelte:192` (`{#each cells}` — every cell, no window), `Correlation.svelte:70-80` (one cut per rAF → `Room.svelte:858` `question$.set`). | the drag path is *one* cheap update per frame, and a keystroke's cost stops scaling with the whole corpus | a memo keyed by the question's parts (the sweep already has per-snap caches), and a windowed `Field` (only the cells in view) | wave |
| **FEEL-4** | the words strip spends the wait on `…`: a word lands literally in the same frame, then the count stays `…` for ~300 ms + the ask (9–20 ms) — and sometimes far longer, because one lanli bucket serves the poll, the walk, the rail's colours and the typed word. | `Room.svelte:220-234` (`debounce_trailing(…, 300)`), `Correlation.svelte:89-98` (`…` while `row.settling`), `lanli.js:118-131` (one `Bucket`), `Index.svelte:86` (`HOLD_MS = 3000`), log: 231 × 429 on `/lanli/stats`, 125 × 429 on `/lanli/about`. | the wait is said in words ("still asking" with a count already on screen) and the poll never eats the person's ask | name the state in the row's own line (the `…` stays, one word beside it) | one-liner |
| **FEEL-5** | a hint whose **instruction** is what gets cut: `no occasions named yet — type to search ev…` — and it is cut at *every* width, because the rail is a fixed column. At the rail's floor, two chip labels are cut with no ellipsis at all. | `Rail.svelte:557-562` + `1335-1345` (`.vhint`, ellipsis, needs 367 px); measured: 367 > 324 at 1600×1000, 355 > 324 for the no-match variant, `em.svelte-5lojcj` "no place words yet …" 326 > 324; at 1100×800 the idle correlation row itself (293 > 286) and `span.lbl` "added by hand" 105 > 98, "on the counter" 104 > 98 clip (`.lbl` has `overflow: hidden` and no ellipsis; the ellipsis lives on its child, `Chip.svelte:171-192`). | a hint that fits or wraps, and truncated chips that ellipsize | shorten the sentence to its instruction ("type to search your words"), let `.vhint` wrap two lines in its 6.4 em box | one-liner |
| **FEEL-6** | the ask row's `and…` reads as a clipped chip, and the row **grows under the hand**: keeping a word wraps the input to a second line and pushes every strip below it down. Measured: `.ask` 34–41 px tall at all sizes; `.corr` (below it) keeps its 2.4 em grid (`Correlation.svelte:162`) — the strips under it do not. | `Rail.svelte:529-535`: `and…` is the `<input>`'s **placeholder** (`531`), no box, same row as the chips; `Rail.svelte:1236-1246` `.ask { flex-wrap: wrap; min-height: 2.15em }`; `.qin { flex: 1; min-width: 5em }` (`1247-1261`). | the input is visibly an input (or the row is a chip with a real `+`), and keeping a word does not move the strips | give `.qin` a visible boundary or make the placeholder a word that cannot be mistaken for a chip | one-liner |
| **FEEL-7** | the axis moves under the eye: idle it is **2–12 px** wide (1600: 12.1; 1100: 2.0; 320: 5.0) and with a word it is 144–212 px; in the same row `9 of 11` (bar: kept of hits) and `6 of 12` (words: the word's own members) are the same shape for two different populations. | `Correlation.svelte:196` (`.axis { flex: 1 1 auto; min-width: 0 }`) vs `263` (`.line { flex: 0 0 auto; white-space: nowrap }`) and `89-98` (the two readouts); measured names in §3.1. | the axis keeps a floor, and each mode's count says what it counts | `min-width: 3em` on `.axis` + one word in the line (`kept of hits` / `in the words`) | one-liner |
| **FEEL-8** | a label a person expected is simply **not there**: the vocabulary rows are fixed boxes — `words` 6, `people` 6, `places` 12 chips — and what overflows is cut (`overflow: hidden`, no scrollbar, no ellipsis on the box). | `rail.js:73` (`SLOTS`), `Rail.svelte:1328-1333` (`.row.vocab`, 6.4 em, `overflow: hidden`), `1346-1351` (`.row.people`, same); `.row.scroll` (Places, 10.7 em) *does* scroll — the two above do not. | a vocabulary row that can be reached (scroll or a count) and says how many it is not showing | make `.row.vocab`/`.row.people` scroll like `.row.scroll`, or put `+N more` in the hint slot | one-liner |
| **FEEL-9** | one refusal closes every lanli door: the filing poll, a walk's `/about`, the rail's colours and the typed word all draw the same bucket, so a poll can cost the word you just typed (the log's own incident: nine typed asks in four seconds, the ninth refused, then the walk's ask refused 8 s later). | `lanli.js:96-131`, `Index.svelte:86-116`, log: 231 × 429 stats, 125 × 429 about, 44 members (1 refused). | the person's ask outranks the poll (the poll already stands down for the lightbox — `may_poll`) | `may_poll` also stands down while a typed ask is in flight, or the poll's cadence falls to the sweep's | one-liner |
| **FEEL-10** | the snapshot pull is real bytes but **not** this size's problem: 356 KB worst on the owner's box, one page (PAGE 5,000), 22–30 ms from the harness. It becomes a paging problem only past 5,000 records. | `snapshot.js:43` (`PAGE = 5000`), `load_snapshot` (`123-152`); log: 30 pulls, no `after=`; harness doors §3.2. | nothing to fix now; the *places* walk (114 KB) is the lazy one | — | — |
| **FEEL-11** | one shelf card is a permanent "Couldn't load — retry": the 400 on a record with no picture. | Log: **34 × 400** on `fopuz_bopom_tinuf_junod` (`/kurji/kurji/{id}?type=image…`); harness: the same door answers `400` for a `.md` record. Already rowed: `docs/ui/audit_kurji.md` K4. | the strip draws the member's own tile instead of asking the image door for everything | pass the fact row (K4's one-liner) | one-liner (K4's) |

**FEEL-11 is closed, 2026-09-22.** The read-side wave merged that morning
(just after this base, `067ea0b3`) fixed exactly this path: the shelf's strip
now hands `Media` the real fact row through the pure `lens.js`, so a member
with no picture draws its own tile instead of asking the conversion door for
a poster (`docs/kurji.md` §Hardening carries it). The 34 × 400 above are the
history the fix ends — kept because the log is the owner's real week, not
because anything is still owed.
| **FEEL-12** | — nothing: the 800 ms persistence debounce and the debug profile are *not* what a person feels. The PATCH is etiquette (nothing on screen waits for it, `Room.svelte:15-24`), and the doors' 10–30 ms are the same debug binaries the owner's box runs. | `Room.svelte:241-246`; §3.2's doors. | — (named so they stop being suspects) | — | — |

## 5. The top five, drilled

### FEEL-1 — two peer modes that look like one enabled knob

**The path.** `Rail.svelte:537-542` mounts `<Correlation row={…} on_mode={set_word_mode}>`
into the Words strip; `Correlation.svelte:104-121` draws the pair as two
`<button class="m">`, `class:on` for the mode in hand. The three properties
that move are `border-color`, `background` and `color`
(`Correlation.svelte:170-192`); the *unselected* one is
`color: var(--text-muted)` on an 8% ground, which is the same register the
row's genuinely disabled state uses (`:disabled { opacity: .5 }`,
`183-186`), and the same register the inert axis uses
(`.axis.off`, `207-211`). So the row says three different things —
selected, other, unavailable — with two visual states, and the axis's honest
grey (it really is `pointer-events: none` under `words`) teaches the eye that
grey here means "not available".

**The honest grammar.** There are two modes and two states each: *in hand* vs
*not in hand*, and *available* vs *not available* (`disabled={!row}`, when no
word exists yet). The mode row should encode *in hand* by surface (border +
stronger ground) and keep both words' type bright; only a word-less row may
dim its buttons, and only the axis — which is genuinely inert under `words` —
keeps the greyscale treatment. The axis's grey is not a defect; the peer
button's muted type is.

**Edge cases a fix must not break.** `disabled={!row}` and the
`on:click={() => row && …}` guards (`118`, `121`) are the no-word state and
must keep a visible disabled look; the active habit `class:on` is also read by
`set_word_mode` (`Rail.svelte:257-263`) — the styles may move, the classes may
not; the bar-side dominance rule (`bar`'s cut is the bright rule,
`Correlation.svelte:249-256`) and the fixed 2.4 em row height
(`162`) must survive; and the owner's screenshot pose (two chips + the input,
bar lit) is the one to eyeball.

**Pinned by.** No test can read CSS in this repo (`web/**/*.test.js` is logic
only). A `Correlation` unit test cannot mount Svelte either. The cheapest
honest pin is a lane-3 assertion with the harness that took these numbers:
`getComputedStyle(.m:not(.on)).color === getComputedStyle(.m.on).color` at
bar-on, and `filter`/`pointer-events` still on `.axis.off`. **A fix child
touches** `web/apps/kurji/Correlation.svelte` (the styles only), then the
lane-3 checkpoint once lane 3 grows assertions.

### FEEL-2 — the first screen asks for 240 pictures

**The path.** Browse renders the flow (`Room.svelte:921`) with
`slice_ids = ordered_ids.slice(0, shown_count)` and `STEP = 240`
(`411-415`); every tile carries either a counter-wing `<Media>` (the
conversion door, `943-949`) or an attic `<img loading="lazy"
src={thumb_href(…)}>` (`952-962`). A 449-record open therefore starts ~142
picture requests in the boot window (measured; the browser's own per-host cap
queues the rest), and the counter wing's first ask per record is a *derive* —
3.5–4 s each in the harness, a score of them in flight at once. On the
owner's box the same shape appears as 5,433 thumb asks and twelve seconds with
≥100 in one second.

**Edge cases a fix must not break.** The attic door's `200`/`202`/`204`
vocabulary (`attic.js`'s `thumb_missed`) is honest and must keep its warm
state; the flow's justified rows need each cell's aspect ratio before layout
(`--ar`), so "ask later" must not become "lay out wrong"; the counter wing's
pre-warm is *per arrival* (`slepau/kurji/src/db/mod.rs:513-548`), so a fix
that only changes the client leaves the first drop after a restart slow; and
`STEP`'s append-on-scroll (`Room.svelte:577-580`) is the mechanism that keeps
the grid honest at any size.

**Pinned by.** Number-of-asks is exactly what Resource Timing can count: a
lane-3 checkpoint can assert `boot picture asks ≤ visible tiles + slack` at
1100×800, and the walk's ask count is already countable (`viewer.test.js`
counts one walk's asks — the precedent). **A fix child touches**
`Room.svelte` (the slice and the lazy margin), `Media.svelte` (a placeholder
while a derive runs), and — for a real fix at the source —
`slepau/kurji/src/db/mod.rs`'s pre-warm.

**Amendment (2026-09-22, the server half — measured, not read).** The
3.5–4 s is the **codec**, and the multiplier is the dev profile: a dropped
4032×3024 phone JPEG's `500_2` rung cost **4.58 s** (2.95 s decode, 1.46 s
resample, 0.14 s encode) and its upload probe 4.84 s; with the decode chain
at `opt-level = 3` in `[profile.dev]` (`Cargo.toml`) the same rung is
1.14 s and the door's held answer **1.61 s**. The 480×300 PNG corpus this
audit's harness seeded answers the same ask in **~12 ms** even before the
change — the source fits the bound, so after `normalize` the request
carries no size and the original stands in (its real webp build is 0.14 s
in the background). The figure above was the owner's photos' shape, never
the toy corpus.
Method and tables: `docs/kurji_planner.md`, "A cold derive's four
seconds"; the harnesses are `slepau/kurji`'s `profile_a_cold_derive` and
`profile_a_fresh_drop` (`#[ignore]`d, `--ignored --nocapture`). Still open,
measured: the resample and the phash are kurji's own monomorphizations of
generic pixel code (a whole-profile `opt-level = 1` takes the rung to
0.11 s — a dev-profile ruling, not a planner change), and an image's
pre-warm still does not queue the tile's own `500_2` rung *(fixed
2026-09-25: the image policy gained it — and, the same day, the dense
tile's `125_2`: the field's counted cells name the rung their own 34–46px
box lands on (`web/common/utils/media.js`'s `poster_q_box`, the poster
path's `thumb_max` shape), where `500_2` was 30–50× the pixels the cell
could paint and a cold derive besides — `docs/room.md` §6,
`docs/kurji_planner.md`'s pre-warm note)*.

### FEEL-3 — every event re-derives the whole room

**The path.** One keystroke makes a new `question` object
(`Rail.svelte:196` → `Room.svelte:858`), which re-runs `sweep(snap, question)`
(`Room.svelte:180`; one pass over every fact × every strip dimension, then two
sorts — `engine.js:486-497`, `618-623`), then `strips_from(...)`
(`Rail.svelte:148`; eight strips, each with its own vocabulary and bar, and
`bar_of` per word — `rail.js:279-518`, `correlation.js:134-159`), then
`apply_fence` (`Room.svelte:181`), then a Svelte flush that re-renders every
cell the field holds (`Field.svelte:192`, no window). A drag runs all of it
**once per animation frame** (`Correlation.svelte:70-80`), which is why its
worst frame gap triples between 12 and 449 records.

**Edge cases a fix must not break.** The parity contract
(`engine.js:1-60`) — a cached sweep must be keyed so it can never answer a
different question; the live tail's literal-first gate (a *typing* keystroke
must still change the grid in the same frame, `docs/room.md` §3); the
settling rule (a chosen text/near before its set lands excludes nothing and
says so); the strips' stillness (a strip's slot never moves — the counts may
change); and the drag's readout (one cut per rAF is deliberate,
`Correlation.svelte:74-80`).

**Pinned by.** `engine.test.js`/`rail.test.js` already pin the answers; what
is missing is a *cost* pin, and the honest one is the harness's frame
numbers: `drag.max_frame_ms < 32` at 449 records, `/lanli/members` count
unchanged per drag. **A fix child touches** `engine.js` (a question-keyed
memo), `rail.js`/`Rail.svelte` (only rebuild the strip that changed),
`Field.svelte` (a windowed cell list), `Room.svelte` (the reactive graph).

### FEEL-4 — the wait the room says with `…`

**The path.** A typed tail gates the grid literally in the same frame
(`engine.js:361-374`), then `ask_settling` fires 300 ms after the last edit
(`Room.svelte:220-234`), `need_sets` decides what to ask (`snapshot.js:198-225`),
`ask_sets` marks the keys in flight and folds the answer
(`snapshot.js:272-310`), and the row prints `…` while `row.settling`
(`Correlation.svelte:89-98`). The ask itself is cheap — 9–20 ms measured — so
the tax is the debounce plus whatever the shared lanli bucket is doing
(`lanli.js:96-131`); the owner's log has 231 refusals on the stats poll alone
and one members refusal.

**Edge cases a fix must not break.** `…` must stay for the genuinely-unknown
(a count is never faked — `row.line.n == null` is `…`); a superseded ask must
not un-land a newer answer (`snapshot.js:267-270`, `294-304`); the poll's stand-down while
the lightbox is up (`may_poll`) is deliberate; and a refusal must keep
re-questioning on the next edit (the keys are reverted, not poisoned).

**Pinned by.** `lanli.test.js` pins the bucket; `snapshot.test.js` pins the
folds; the wording needs lane 3 or a component test. **A fix child touches**
`Correlation.svelte` (the line's words), `Index.svelte` (the poll's
priority), `lanli.js` (a priority flag on the bucket).

### FEEL-5 — the hints and the chips that lose their words

**The path.** Two sentences live in fixed-height slots and are clipped by
their own ellipsis: `.vhint` (`Rail.svelte:557-562`, `1335-1345`) needs
367 px and gets 324 px at 1600×1000 — the *instruction* ("type to search
every word") is exactly what falls off; the Places strip's idle note
(`em.svelte-5lojcj`, 326 > 324 — `Detents.svelte:55`'s idle `<em>`, text
from `Rail.svelte:658`) never fits at 1600 either. At the rail's floor
(1100×800) two `Chip` labels are cut with no ellipsis at all:
`span.lbl` "added by hand" (105 > 98) and "on the counter" (104 > 98), because
`.lbl` (`Chip.svelte:171-175`) hides its overflow while the ellipsis sits on
its child `.ns` (`177-185`) — the child never gets to ellipsize when the
*parent* is the narrower box. The idle correlation row itself overflows
(293 > 286) because its line is `flex: 0 0 auto` and its axis `min-width: 0`
(§FEEL-7).

**Edge cases a fix must not break.** A hint that wraps must not move the
strips below it (the fixed-height doctrine, `Rail.svelte:15-21`); the no-match
variant (`none of your words match — Enter keeps it anyway`) is a different
sentence and must stay honest; `Chip`'s "the shelf gives way first, and takes
the ellipsis with it" (`Chip.svelte:183`) is a deliberate order (word before
count) and must survive; and the same `Chip` is used by People/Places/Shelf
strips and the play sandbox.

**Pinned by.** The rules are CSS; the numbers are exactly the harness's
`scrollWidth`/`clientWidth` sweep (§2), so a lane-3 assertion can hold them:
`every .vhint scrollWidth ≤ clientWidth` and `span.lbl scrollWidth ≤
clientWidth` at 1600 and 1100. **A fix child touches** `Rail.svelte` (the two
sentences and `.vhint`), `Chip.svelte` (which box carries the ellipsis).

## 6. What I could not measure, and why

- **A settled 1,077-record room.** The lane's box never learned the content
  hash of ~600 of the 1,065 uploads (its own logs carry 1,221 vreji commit
  errors the dev lane's don't), so the room served 449. Everything marked
  *linear in the corpus* is measured at 12 and 449 and extrapolated upward;
  the *shape* of every finding is size-independent, but the 449→1,077 factor
  is not measured here. The first thing a follow-up pass should take.
- **A release-profile server cost.** The doors' 10–30 ms are debug binaries
  — the same profile the owner's dev lane runs, so they are the felt number
  today, but not the number a shipped box would show. A release run was left
  out: the machine is shared and a cold release build of five services is
  tens of minutes.
- **The owner's own door latencies.** `.tmp/nginx/dev/logs/access.log` is the
  common log format — no `$request_time` — so the real box contributes shape
  and frequency (§3.3) and nothing timed. Timing it would need their login
  and their live stack, which this audit deliberately did not touch.
- **The attic picture path on the harness's own corpus.** My records are
  drop-arrived, so they exercise the counter wing (3.5–4 s derives); the
  owner's all-ingest library exercises the cheap thumb door. Both are in
  §3.2/§3.3, but a drop-arrived and an ingest-arrived corpus were never
  measured side by side on one box.
- **The rail's transition cost, cleanly.** A `--motion` run at 1100×800 was
  taken (motion on) beside a reduced-motion control, back to back: rail open
  162 ms vs 156 ms, tab 31 ms vs 27 ms, `typed` 207 ms vs 155 ms — the
  differences are inside the spread this shared box shows between any two
  runs (the same doors measured 22 ms and 123 ms an hour apart). The
  transitions are **not ruled out**, they are simply not the dominant term
  next to the picture work; a quiet box or a release build would be needed to
  price them.

## 7. The exact commands

From the worktree root, with the scratch harness in place (uncommitted here:
`scripts/stack.nu` with `--services`, `web/e2e/pixels/{seed,feel}.mjs` — the
exact copies that took these numbers are kept beside the evidence in
`.tmp/pixels/feel/harness/`):

```sh
# 12 records, four sizes, stack kept up for the next run
node web/e2e/pixels/feel.mjs --flow small --count 12 --keep-stack

# the same box at ~1,077 uploads (12 + 1,065), then the drive at 449 settled
node web/e2e/pixels/feel.mjs --base http://chunk.localhost:8123 \
     --flow large --count 1077 --skip 12
node web/e2e/pixels/feel.mjs --base http://chunk.localhost:8123 --flow large

# one size, the lightbox and the motion variant
node web/e2e/pixels/feel.mjs --base http://chunk.localhost:8123 --flow walk --sizes 1100x800
node web/e2e/pixels/feel.mjs --base http://chunk.localhost:8123 --flow motion --motion --sizes 1100x800

# the stack down when done (never `kill` it: the lane's own release)
nu -c 'source scripts/source.nu; stack down --dir .tmp/pixels/feel-stack'
```

Every number in §3 is read out of `.tmp/pixels/feel/<flow>/measurements.json`
in the **main checkout** beside its PNGs: `small`, `large`, `walk`, `motion`,
`nomotion`.

## 8. What to fix first

**Wave 1 — the words strip's grammar, one child, no server.** FEEL-1, FEEL-6,
FEEL-5: the peer mode buttons' type, the `and…` placeholder / the growing ask
row, and the two sentences that never fit. All three live in
`Correlation.svelte` + `Rail.svelte` (+ `Chip.svelte`'s ellipsis for the two
labels), none touches a door, and together they answer the owner's own
sentence — "the words the grayed out that's odd" — plus the clipped hint in
the same screenshot. Everything is verifiable by eye in one pose
(`ask3-1100x800.png`) and by the harness's own numbers.

**Wave 2 — the pictures, and it is a decision before it is code.** FEEL-2: how
much of the first screen asks at once, what a not-yet-derived tile shows, and
whether a drop pre-warms its own thumb. The client half is one child
(`Room.svelte`'s slice/`Field.svelte`'s cells/`Media.svelte`'s placeholder);
the server half (`db/mod.rs`'s pre-warm) is the part that makes a *drop* feel
like a person's own act instead of a five-second wait. Take the client half
first: it is the one that changes every open.

**Wave 3 — the feel loop.** FEEL-3: a question-keyed memo for the sweep and
the strips, and a field that renders what is on screen. This is the only
finding here whose cost visibly *scales* with the library, so it is the one
that gets worse as the owner's box grows (they are at 1,077; the drag's worst
frame was already 60–113 ms at 449). It is also the riskiest: the parity
contract and the live tail are pinned by tests, so it wants a child who reads
`engine.js:1-60` first.

**Then, cheaply, in any order:** FEEL-4 (say the wait in words), FEEL-7 (the
axis floor + the two counts' words), FEEL-8 (a vocabulary row that can be
reached), FEEL-9 (the poll yields to the person's ask). FEEL-10 and FEEL-12
are "no action, and stop calling them suspects"; FEEL-11 is K4's one-liner,
**merged 2026-09-22** — the 400s in it are the history that fix ends, so
nothing is owed there.


