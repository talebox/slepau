# kurji's read side — an audit

> **Status: report, 2026-09-21.** A reading audit of everything a person
> *reads* in the kurji island except the chrome and the rail (another child
> owns those): the grid and the walk, the lightbox's seams, the other
> rooms, the read-side verbs, and the states a real box produces. Nothing
> was built, run or probed: every file:line was read at `87cf49bb`, every
> number comes from the dev box's own
> `.tmp/nginx/dev/logs/access.log` and `.tmp/media/spine.redb.checkpoint.json`
> (read-only), and the pure-module tests were read for what they pin.
> Parents: `docs/kurji.md` (§Hardening owns the 2026-09-09 waves, the
> 2026-09-21 cold-grid amendment, the two-asks-per-walk finding and the
> refusal/pacing fix — none of it is re-reported here), `docs/room.md` (the
> island's contract), `docs/ui/interiors.md`. The library audited is the
> dev box's: **1,078 records, every one `arrival: ingest` and `counted:
> false`** — which is why the whole browse flow renders the attic wing's
> thumb door (`Room.svelte:996-1006`), not the counter wing's pre-warmed
> derives.

## 1. The five-line answer

1. The pictures are honest; the *weather* is not. In every state a real box
   spends its day in — slow, refusing, still working — the read side
   answers with something false, silent, or stuck.
2. A read that **failed** is rendered as a **deletion**: "This view is gone
   — it may have been deleted." (`Room.svelte:875`), "This album is gone."
   (`Albums.svelte:107`), and a view delete that says nothing at all
   (`Views.svelte:131`). Three sites, one thrown-away catch.
3. The one fact the room cannot work without — `GET /kurji/facts/mine` —
   has **no failure state at all**: a failed or hung pull is a wordless
   spinner for the session (`store.js:67-80`, `Room.svelte:879-880`), and
   the shelf reads the same silence as "…" forever (`Views.svelte:179-180`).
4. The room's one **waiting** line is about the wrong thing: "Still asking
   the librarian" also covers the tree's folders, mtime and machines
   (`engine.js:260`, `:276`, `:349-350`), never ends on a box with no
   librarian, and the records that are *still crossing* — counted, folded,
   drawn nowhere — are not mentioned at all (`snapshot.js:86`).
5. No part of this is a mystery bug. The grid, the walk's ask counting, the
   fence, the refusal vocabulary and the byte paths are the strongest
   things in the app; what feels broken is that the read side has no honest
   vocabulary for **"not now"**.

## 2. What is wrong, ranked by how often a person hits it

| id | what a person hits | file:line | fixed means | smallest version | size |
|---|---|---|---|---|---|
| K1 | "It told me my view was *deleted* — it was only slow." | `Room.svelte:138,141,875`; `Albums.svelte:47,50,107`; `Views.svelte:131` | only a 404 is gone; anything else is "couldn't load this" with a retry, and a refused delete says so | a pure `load_state(err)` beside `refusal_sentence` + one branch per site | one-liner ×3 |
| K2 | "The library spins forever and never says it can't reach the box." | `store.js:67-80,85-88,150-151`; `Room.svelte:879`; `Views.svelte:141,179` | a pull state with a sentence and **Try again**, and a failed/hung pull must not poison the session | a `pull_state$` + one retry chip in the `!snap` branch | wave (small) |
| K3 | "The search box still says *beach*, but the grid isn't filtered." | `Room.svelte:626-638` vs `:132-172` | the box follows `question$.q` across every route change | re-sync in `sync_route` | one-liner |
| K4 | "One card in my shelf is a permanent 'Couldn't load — retry'." | `Views.svelte:70,173`; `Media.svelte:83-96,604-608` | the strip draws the member's own tile (kind/glyph) instead of asking the image door for everything | pass the fact row + `grid`, as `Room.svelte:983-990` already does | one-liner |
| K5 | "I handed it a folder and it never said the rest was still coming." | `snapshot.js:86-88`; `docs/room.md:93`; `Room.svelte:596-602` | one quiet line: N still crossing, from the folded snap | one `{#if}` in the head area | one-liner |
| K6 | "'Still asking the librarian' — about my *folders*, and it never stops." | `engine.js:260,276,349-350`; `Room.svelte:926-930`; `snapshot.js:234` | name what is settling (a table exists: `Field.svelte:162-163`), and end the line honestly when nothing can answer | a pure `settling_line(dims)` + the sentence | one-liner |
| K7 | "I dropped a file into a Closest view and the whole grid reshuffled." | `views.js:684-692`; `Room.svelte:373-374`; pinned `views.test.js:930-943` | a union adds without re-ranking a non-date order | pass the question's order into `apply_fence` | one-liner |
| K8 | "I dropped 40 photos into a view and nothing happened for minutes." | `Room.svelte:786-806` vs `web/common/stores/media.ts:40-67` | one line for the whole drop, one batch id, one failure line | mint the batch id once, pass a progress callback | wave (small) |
| K9 | "I deleted during an upload and it said 'Uploaded 6 items successfully!'" | `web/common/utils/utils.js:226-241`; `store.js:282-283`; `web/common/stores/media.ts:40` | deletes are their own batch, with their own line | pass a key + its own notification id | one-liner |
| K10 | "Half my albums aren't on the Albums shelf." | `albums.js:129-138`; `slepau/chunk/src/serve.rs:87` (`governor(2,5)`); `common/src/utils.rs:276-282` | reads paced by the door, cards filling in, one honest line when some were refused | serial paced reads + a pending card | wave |
| K11 | "Flat and By date are the same screen; Closest drops my dates and says nothing." | `Room.svelte:424-436,443-483`; `views.js:788-811,944` | the layout word decides what draws, or the head says which clock is sectioning | one clause per case in `layout_notice` + the by-date+closest sentence | wave (small) |
| K12 | "The whole gallery is ordered by dates I can't trust and it never says so." | `Room.svelte:363-370,443-483`; `librarian.js:36-37`; `Rail.svelte:149` | the head says what the clock is read from, and how many records it cannot date | one quiet line when the reading is a guess (`taken.confidence`) | one-liner |
| K13 | "My empty view says 'drop a file here' — on a phone I can't drop anything." | `Room.svelte:947-951`; `Empty.svelte:18-31` | the card carries the button the Library's own card already gets | pass `{on_add}` | one-liner |
| K14 | "I found the bad photo in the lightbox and there was no way to delete it." | `Details.svelte:244-256`; `Inspector.svelte:436-455` | the walk's own delete (with `ConfirmDelete`'s conscience) and an "n of N" | one button + one counter in the bar | wave (small) |
| K15 | "Back left the photo *and* the library." | `Index.svelte:235`; `Inspector.svelte:180-192` | the lightbox is a place: one history entry per open, `replaceState` per walk, `popstate` closes | `pushState` on open / close on pop | wave |
| K16 | "Nothing in the tree opens without a mouse; the shelf's buttons are un-tappable." | `TreeBox.svelte:94-99`; `Views.svelte:289,299`; `Room.svelte:963-1030`; `drop_paths.js:31-38` | real controls, real tap targets, and a folder picker for touch (`picked` has no call site) | `padding: 0.5em` on those two buttons + a `webkitdirectory` input | one-liner each |
| K17 | Smaller honest-state nits | see below | each is a sentence or an attribute | one-liner each | — |

**K17's nit list.** `sizes` over-claims on a phone (`Room.svelte:988` says
`ar × 320px`, while the row is 170/230/270 px tall — `Room.svelte:1156-1168`),
so a phone fetches a rung up *(fixed 2026-09-22: `lens.js`'s `cell_sizes` says
the row the cell is really painted at — `ar × --row-h`, one media query per
breakpoint — and `lens.test.js` reads `Room.svelte`'s CSS back so the two
cannot drift)*; a **video** cell asks `max=500_2` (`Room.svelte:987`) — a key
nothing pre-warms and a plain frame 0, where every pre-warm and the attic's own
thumb door use `ss=1` (`slepau/kurji/src/db/mod.rs:523-527`,
`slepau/kurji/src/attic.rs:668-673`) *(fixed 2026-09-22: one pure `poster_q` —
`web/common/utils/media.js` — answers the kind's own key, and the video's
policy gained that gallery rung (`500_2&ss=1`), so the tile is warm and never a
frame 0; every poster ask reads the one function now — `docs/room.md` §7)*;
the Attic prints the door's own "Nothing there." with a retry that cannot work
(`Attic.svelte:171,191`, `slepau/kurji/src/attic.rs:138`) *(fixed 2026-09-22:
`attic.js` gained the pure `walk_failure` — it reads the 404 through
`views.js`'s `load_state` and answers the room's own sentence ("This folder is
gone — it may have been moved or removed.") with no retry, where a refused
door keeps `load_line` and the button that can change it; `attic.test.js`
holds the rule, the rendered sentence (as ever) lane 3's)*; `tree.js:355`
calls cells spilled past `MAX_BOXES` "from the smaller folders"
(`tree.js:46,256,320-329`) *(fixed 2026-09-22: the sentence now names
the mechanism — "from the folders that didn't earn a box", the code's own
phrase for both reasons (past the cap, or under `FOLD_UNDER`);
`tree.test.js` holds both cases)*; `InlineMedia.svelte:24-29` never lazy-loads
*(reviewed 2026-09-22, stays: the tile is eager on purpose — `Resolve.svelte`
latches on its `ready` inside `RESOLVE_MS`, so a below-the-fold embed's lazy
`load` would land after the bound and turn the picture into a link)*;
`Scrub.svelte:52-58` drops the whole bar without a word *(fixed 2026-09-22:
the bar stays in every state and says why — `media.js`'s pure `scrub_note`
names a sheet that wouldn't build ("Scrub previews couldn't be built — the
bar still seeks.") and a length the probe hasn't given yet ("No length known
yet — nothing to build previews from."); `media.test.js` holds both)*;
`Room.svelte:668` is the only native `prompt()` in `web/` *(fixed 2026-09-22:
the album's name is asked by the room's own `Modal` — a field that opens
focused with `albums.js`'s `ALBUM_FALLBACK` whole, Enter makes the album, Esc
or Cancel keeps the selection; `albums.test.js` holds the field's default to
the title `build_album` saves, the control itself (as ever) lane 3's)*.

## 3. The top five, in full

### K1 — a read that failed is rendered as a deletion

**The path.** Route `v/:id` → `Room.svelte:117 sync_route` → `:132 load_view` → `:138 get_view(...).catch(() => null)` → `:141 gone = true` → `:873-876` the tip. `get_view` (`views.js:982-987`) rejects with `"<status> <body>"` for a 4xx/5xx and a plain
`"Couldn't reach …"` for a transport failure (`web/common/utils/network.ts:43-65`); the catch
throws the distinction away. The same three lines are in Albums — `Albums.svelte:47` → `:50 gone =
!a` → `:107` — and the silent variant is `Views.svelte:131 await delete_view(...).catch(() => {})`:
a refused delete closes the dialog, keeps the card, and says nothing, two lines after the rename path
does notify (`Views.svelte:119`). The doors pace themselves (429 is ordinary: the dev box's log holds
484 of them over 16–21 Sep), so "the door refused" is weekly weather, and this code turns it into a claim about the
person's own data — they then go looking for something that still exists.

**Edge cases a fix must not break.** A real 404 must still say gone (a view deleted in another tab);
the `stamp`/`route_id` guard (`Room.svelte:139`) must keep beating a late answer; `gone`/`saving` are
also read by the toolbar and the empty-card branch; a note that stopped being an album is *not* a 404
(`albums.js:59-76`) and keeps its own sentence; and no raw door body may reach the screen —
`refusal_sentence` strips only the status code today (`views.js:654`), so a proxy's HTML 502 body
still rides through.

**Pinned by.** A pure `load_state(err) → "gone" | "refused"` beside `refusal_sentence`, tested in
`views.test.js`'s own style (`:213`); the sentences are components lanes 1–2 never mount, so only lane
3 can pin the words. **A fix child touches** `web/apps/kurji/views.js` + `views.test.js`, then the
state branch in `Room.svelte`, `Albums.svelte` and `Views.svelte`.

### K2 — a failed or hung first pull is a wordless spinner, forever

**The path.** `ensure_snapshot` (`store.js:85-88`) pulls once per mount → `store.js:67-80`: the first
`GET /kurji/facts/mine` page rejects → `:79` logs to the console and nothing else. `snap$` (`:57`)
stays null, so `Room.svelte:879-880` renders a `<Loading>` with no sentence; `maybe_refresh_snapshot`
(`:150-151`) re-pulls only *when `snap$` is truthy*, so pings cannot heal it; and `pulling` (`:68`)
clears only in `finally`, so a request that never settles latches the door shut for the session — a
drop then lands and never appears, because every post-write pull (`Room.svelte:658`, `:674`, `:806`)
is refused by the same latch. The shelf reads the same silence: `Views.svelte:141` spinner, and a count
stuck at "…" (`Views.svelte:179-180`).

**Edge cases a fix must not break.** The progressive first paint (`store.js:68-70`, page one's partial
snap) must survive an error flag; a re-pull must keep landed member sets (`store.js:75-76`) so
semantic pills don't re-settle; the 400 ms/2000 ms coalescing windows (`store.js:110-116`) exist so a
swap and a pull can't overlap; `ensure_snapshot` must stay free for an island that never opens the room.

**Pinned by.** A pure pull-state rule — loading / ready / failed, and "a failed pull doesn't latch" —
belongs in `snapshot.js`, beside the folds already pinned there (`snapshot.test.js:80`, `:89`).
`store.js` is not node-testable and lanes 1–2 mount no component, so the visible line is lane 3 or
nothing. **A fix child touches** `store.js`, `snapshot.js` + `snapshot.test.js`, the `!snap` branch in
`Room.svelte`, and `Views.svelte`'s spinner/`…`.

### K3 — the search box outlives the question it was asking

**The path.** The box is a component local, seeded once (`Room.svelte:626-627`) and written only by the
box itself (`:631-633`); it is re-read by `toggle_search` (`:635-638`) and reset only by
`home()`/`clear_question()` (`:346-347`, `:354`). `load_view` (`:132-158`) and `leave_view` (`:160-172`)
replace `question$` — with `q: ""` — and never touch it, so tapping any tab with a search open leaves
the text above an unfiltered grid. The tail is otherwise in good shape (literal this frame,
`engine.js:326`; the librarian's set rides the settling loop), which is what makes the stale box
convincing.

**Edge cases a fix must not break.** The tail must keep gating the grid literal-first the moment it is
typed (`engine.test.js:326`); clearing a tail is a scene change (`vt_wanted`, `Room.svelte:637-640`)
that must not fire for free on a tab switch; a saved view's own `q` is always "" (`Room.svelte:110`),
so the honest rule is simply "the box shows `question$.q`".

**Pinned by.** No pure seam exists today; a `shown_search(question, open)` in `views.js` would be
pinnable in `views.test.js`, otherwise lane 3. **A fix child touches** `Room.svelte` (the search bound
to the store).

### K4 — the shelf's three-thumb strip asks the image door for everything

**The path.** `Views.svelte:173` renders `<Media media={{ id: mid }} query={POSTER_Q} />` where
`POSTER_Q = "type=image/webp&max=500_2"` (`:70`). `Media` chooses what to draw from the record's kind
(`Media.svelte:83-96 as_of`), and the honest tile for a record with no picture needs `grid` (false
here) **and** `meta` (absent — a bare `{id}`): without them `as_of` falls through to `"image"`, so the
cell asks the conversion door for a poster whatever the member is. The counter wing got exactly this
fix on 2026-09-10 (`81fb9b8e`, "so `Room.svelte` can hand Media a real record instead of a bare
`{id}`"); the shelf was left behind. Measured on the dev box: the record `fopuz_bopom_tinuf_junod` —
`screens_40b2f92d.txt`, `meta.type: ""` in the spine checkpoint — answered **400** (the planner's "no
converter" refusal) to 5 GETs and 5 HEADs across four visits
(`.tmp/nginx/dev/logs/access.log`, referer `/app/kurji/views`), each visit painting "Couldn't load —
retry" (`Media.svelte:604-608`) over a tile whose retry re-asks the same impossible URL. This is the
one thing a person can point at and say *broken*, literally.

**Edge cases a fix must not break.** The strip must keep the pre-warmed poster key for members that
have one (a new query would rebuild artifacts); `preview.ids` is swept locally and a fix must not add a
request per card; the `Link` wraps the `Media`, so a real tile must not navigate on a stray click
(`Media.svelte:607` already stops propagation for its retry); and `Views.svelte` already holds `snap$`
and a local sweep, so the fact row is one lookup away (`media_of`, `lens.js:145`).

**Pinned by.** `lens.test.js:210` pins the counter/attic split; the "which tile" decision is `as_of`
inside a component, so a fix that moves it into the pure `lens.js`/`file_icons.js` can pin it —
otherwise lane 3. **A fix child touches** `Views.svelte`, `Media.svelte` (the `as_of` gate), `lens.js`
+ `lens.test.js`.

### K5 — what is still crossing is counted, folded, and never drawn

**The path.** The box counts the records it holds bytes for but cannot name yet and sends the count on
the first `facts/mine` page (`docs/room.md:63`; §2 promised a line from it at `:93`); the client folds
it onto the snapshot (`snapshot.js:86-88 fold_arriving`, pinned at `snapshot.test.js:80`, `:89`) — and
**nothing draws it**: `grep "arriving" web/apps/kurji/*.svelte` finds no reader. The room's heads are
`head_of` (`Room.svelte:596-602`, which returns `""` for the blank Library) and the settling line
(`:926-930`); neither knows the number. This library is the case in point: **all 1,078 records arrived
by `ingest`**, so an ingest is how it came to exist — and during one the grid is silently short with
nothing to say why.

**Edge cases a fix must not break.** The count rides page one only, so the line must be drawn from the
folded snap, never recomputed per page; zero is silence, not "0 still crossing"; the fold leaves a
snap alone when a page omits the field (`snapshot.js:87`), which is what keeps the line from flickering
while pages land (`docs/room.md:96`); and the filing notification (`Index.svelte`'s busy line) is a
*different* count, another child's — two numbers must not both speak, so this one belongs in the
grid's head, quiet, beside the lines at `Room.svelte:920-925`.

**Pinned by.** The fold is pinned (`snapshot.test.js:80`, `:89`); a pure `arriving_line(n)` beside
`count_label` (`views.js:561`, pinned `views.test.js:152`) would pin the words; the placement is lane
3. **A fix child touches** `Room.svelte` (the head), `views.js` + `views.test.js`.

## 4. What I deliberately did not cover

- **The chrome and the rail** (`Tabs.svelte`, `Rail.svelte`, `Field.svelte`, the room's toolbar) —
  another child's surface, mid-edit. Where a fix lands there (the count line, the dim-word table at
  `Field.svelte:162-163`) a row says so rather than drilling in.
- **The filing notification** (`Index.svelte`, `librarian.js`) — another child's; K5's line is a
  different count.
- **The server side, live.** I read what a claim needed — the thumb door and its `204`/`no-cache`
  answers (`slepau/kurji/src/attic.rs:702-708`), the pre-warm tables
  (`slepau/kurji/src/db/mod.rs:513-548`), chunk's governor (`slepau/chunk/src/serve.rs:87`) — but
  probed no door, ran no build, and ran none of the pure `node --test` suites. Nothing here is
  measured through a browser: where only a pixel lane could hold a fix, the row says so.
- **`docs/faces.md` / People at zero.** Not a defect of this surface: People is a plan with nothing
  built, the grid's people paint only what the librarian actually placed (`lens.js:288-296`), and an
  empty strip claims nothing untrue. The honest gap is a *sentence* ("you haven't named anyone yet"),
  and that strip is the rail's — named, not rowed.
- **The counter wing's own machinery** — `x-upgrade-eta` stand-ins, the warm/gate swap, the derive
  queue — beyond its seams with the walk and the shelf. It is §Hardening's and
  `docs/kurji_planner.md`'s ground, and on this box `counted: false` for all 1,078 records means it
  never runs in the browse flow at all.
- **A video's tiles.** K17 names the suspicion (the grid's key is `max=500_2`, a plain frame 0, while
  every pre-warm and the attic's own thumb door use `ss=1`), but I could not tell from this box: **0
  of its 1,078 records are video** (the checkpoint holds 2,603 raster probe blocks and one
  `unknown`). A box with video settles it in one look. *(Settled 2026-09-22 in the reading: the tile
  was asking a key nothing builds — fixed by `poster_q` + the video's `500_2&ss=1` policy rung, no
  video needed on the box; `docs/room.md` §7, `docs/kurji_planner.md`'s pre-warm note.)*

## 5. What to fix first

**K1, all three sites, as one child.** It is the only finding where the app makes a false claim about
the person's own data, it is the same catch copy-pasted three times (`Room.svelte:138`,
`Albums.svelte:47`, `Views.svelte:131`), and the whole fix — a pure `load_state(err)`, one reviewed
sentence, one retry — fits one worktree and one `views.test.js` entry beside `refusal_sentence`. Every
other row here is a silence or a rough edge; this one is a lie, and lies are what make a room feel
broken out of proportion to what is actually wrong.

After it, **K2** is the same theme at the socket (`store.js`) and would ride the same wave's habit:
name the state, offer the retry, never latch. **K3** and **K4** are the cheap ones — a one-line resync
and a one-line tile — and **K4** is worth taking early because it is the only thing in this audit a
person can *see* is broken.
