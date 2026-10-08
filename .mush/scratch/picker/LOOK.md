# The chunk media picker, shot before and after

A scratch harness that builds **two** copies of the web tree — the old popup at
`bc312ef9` and the live one — with the repo's own Parcel, serves their poster
bytes over CDP (no server, no port), drives the repo's own CDP client
(`web/e2e/pixels/cdp.mjs`), and shoots the states the picker has to answer for
at **412×915 (coarse pointer)** and **1280×900 (fine pointer)**.

```
node harness.mjs before     # git archive bc312ef9 web  → .tmp/picker-trees/before
node harness.mjs after      # rsync the LIVE web/       → .tmp/picker-trees/after
node shoot.mjs before       # → shots/before-*.png + run-before.json
node shoot.mjs after        # → shots/after-*.png  + run-after.json
```

Extras (the findings below lean on these):

```
node shoot.mjs after --states=open --views=412x1600          # a phone that fits
node shoot.mjs after --states=open --views=900x915           # the desk at 900 wide
node shoot.mjs after --states=open --views=412x915 --probe=1 # geometry
node shoot.mjs after --states=open --views=412x915 --probe=2 # the row experiments
node shoot.mjs after --states=open --views=1280x900 --probe=3 # the failing tile, sampled
```

Nothing is edited in the repo: the fakes live only in the tree copies, and the
only files written are under `.mush/scratch/picker/**` and `.tmp/**`.

**The revision shot**: `aa0f35bc` ("the picker's grid keeps its pitch, its
chrome its height, and its ring on top"), plus a comment-only edit to
`web/apps/chunk/comps/picker.js` that was already in the working tree when the
after tree was rsynced (the tree copy is byte-identical to the live file; no
behaviour difference). The shots from the previous revision are kept beside
these as `*-v2.png`, so the four fixes can be compared image to image.

---

## The two surfaces

**Before** (`bc312ef9`): `web/apps/chunk/pages/Edit.svelte` held the popup
inline — a `<div class="media">` with a hidden `<input type=file>`, an
upload-arrow, `Select`, `Close`, and `<AllBasic>` =
`web/common/comps/AllSelectable.svelte`, which imports kurji's store and
kurji's `Media.svelte`. Fixed to the viewport: `width: calc(min(640px,100vw));
height: calc(min(640px,100vw)); left:50vw; top:50vh; transform:
translate(-50%,-50%)`.

**After** (`HEAD`): `web/apps/chunk/comps/MediaPicker.svelte` — the whole
picker, one component, mounting the shared `@comps/Modal.svelte` with `full`.
The pose is **CSS**: `@media (pointer: coarse)` turns the plate into the
screen. Inside it: the header (`×`, "Insert media", upload), a `type=search`
field, a row of the person's own saved views, a grid of square cells (each
mounting kurji's real `Media.svelte` in `grid` mode over the record's own
family mark), and a footer (`N shown`, `Cancel`, `Insert N`). The rules are
`web/apps/chunk/comps/picker.js`. The grid's row height is the same measured
number as its column width (`--cell`, `grid-auto-rows: var(--cell)` once
measured), and no tile is mounted before the grid has been measured.

### The harness's own fidelity

- **The after page mounts the real component stack**: real `MediaPicker`,
  real `Modal`/`Takeover`, real `Media.svelte` in `grid` mode, real
  `picker.js`, real `file_icons.js`, real `water.css`/`index.css`, plus
  chunk's island tilt (`--hue-offset: -15`, from `apps/chunk/page.scss`), and
  the real Parcel build.
- **The before page is a fixture of the old markup, not the app.** The popup's
  `<div class="media">` block (Edit.svelte 1225–1271) and its CSS are copied
  verbatim, and the real `AllSelectable.svelte` (+ real `Media.svelte`) is
  mounted inside them — without `grid`, which is what the old popup did and why
  it never reached `Media.svelte`'s binary card. Mechanical translations, all of
  which change nothing drawn: the child component's tag became an empty host
  `<div id="all-basic">`; the two self-closing `<div style="flex-grow:1;" />`
  spacers became `<div …></div>`; the Svelte directive attributes
  (`on:scroll={…}`, `bind:this={…}`, `on:change={…}`, three
  `on:click={() => …}`) were blanked to bare names — HTML cannot run them, and
  a raw `>` in their values derails the parser — and the same handlers are
  wired by hand; the `{#if showing_media}` wrapper became a comment.
  `Edit.svelte` itself is not mounted (it needs a server-rendered note, the
  editor and the socket), so no insert, no upload and no autosave are
  exercised on either side.
- **The stores are fakes, in the tree copy only.** `apps/kurji/store.js`
  exports `db`, `home_id$`, `views$` and the real (pure) `make_query`/
  `query_from_uri`. `db.subscribeTo(resource, …)` returns a store backed by
  **one module-level writable per resource string** (the socket's own shape:
  one subscription per resource, a reply lands on it whichever ask it answers),
  and the first subscriber gets the seeded first page; `db.send` answers ~150 ms
  later on the same resource, echoing the ask's `search`/`cursor`/`limit`.
- **The bytes are stand-ins** rendered per request: name + dimensions + border
  drawn into a vertical wash, so the *top* and the *bottom* of a picture can be
  told apart (otherwise a crop rule is invisible in a screenshot). The
  document/video/audio overlays in the shots are the app's own.
- **The door the fake models**, read off the source rather than observed (no
  kurji runs here): the words are folded and matched as the box matches them —
  `Sieve { search: … .map(str::to_lowercase) }`, then
  `m.name.to_lowercase().contains(s) || m.id.to_quint().contains(s)`
  (`slepau/kurji/src/socket.rs`) — so the name is a lowercased **substring**
  and `lake`/`Lake` are the same question. One id answers `202 + Retry-After: 2`
  and then succeeds (`ends.rs`'s "come back"); one id's **bytes are gone** — a
  bare `404` on a raster; and a record with **no probe at all** is never asked
  for a poster (its tile is the client's own binary card). A search of `boom` is
  refused through `on_err`, the way the door's own refusal reaches the picker.
- **The pose is emulated, then read back.** `Emulation.setEmulatedMedia` sets
  `pointer: coarse/fine`; the page reports what it believes, and the shoot
  shouts if it disagrees. It does not: 412×915 → `coarse: true`, 1280×900 →
  `coarse: false`. (`hover: hover` could **not** be forced — `matchMedia`
  reports `hover: false` in both poses in headless Chromium. The picker's pose
  only reads `(pointer: coarse)`, so nothing in these shots depends on it;
  anything keying off `(hover: hover)` would see the wrong answer here.)

### The library

61 records (`src/fixture.js`), one page of 30 at a time, in **the box's own
kind vocabulary** — `raster | raw | vector | video | audio | document`, and
**no probe at all** for a file the box could not measure: a `.srt`, a `.rs`, a
`.zip`, a `.docx`, a `.txt`, an unknown extension. (`SourceKind` has exactly
those six plus `Unknown`, so a `.zip` is not an `archive` and a `.rs` is not
`code` — an earlier draft of this fixture invented those two words, which made
the harness read as a bug in `Media.svelte`; that is fixed and the shots carry
the correction.) Rasters of every shape are in: a 12×12 tiny one, a 900×4800
scroll capture, a 6000×900 panorama, camera raws, an `image/svg+xml`, videos
with durations, audio with and without cover art, PDFs with page counts, and one
118-character filename. Three saved views: `library` (home, everything),
`photos` (pictures), `research` (4 documents). Two ids are made examples of:
`coast_landscape.jpg` gets `202` then succeeds, `long_read_screenshot.png` is a
bare `404` — **the bytes are gone**; both are on the first screen in both poses.

---

## The shots

`shots/<pass>-<state>-<view>.png` (this revision) and `…-v2.png` (the previous
one). `before-settled` is visually identical to `before-open`.

| shot | what it shows |
| --- | --- |
| `after-open-412x915.png` | the phone pose, full bleed, no backdrop: header, field, view row, grid, footer. **A clean 3-column grid of squares** — the rows keep their pitch (finding 1, fixed) — and the view row's labels are whole (finding 3, fixed). |
| `after-open-1280x900.png` | the desk pose: `Modal`'s plate over a scrim, 4 columns of cells, the video's play mark + `0:43`, the tiny 12×12 record as a small mark, the gone record as "Couldn't load — retry" (it says so for about a second, then rests as the mark — finding 6). |
| `after-open-phone-412x1600.png` | the phone pose on a screen tall enough to show all 30: the cleanest single view of the surface, and where the **binary card** is legible (`the_lake_in_…` / `SRT 88 KB`), beside the crop-top tile (light top), the tiny tile and the durations. |
| `after-open-desk-900x915.png` | the desk pose at 900 wide (extra): the plate is 582px and stays centred. |
| `after-selected-412x915.png`, `after-selected-1280x900.png` | two tiles tapped: the footer says **`Insert 2`** and **both tiles wear the green ring over their pictures** (finding 2, fixed; `zoom/after-selected-tile0.png` and `zoom/after-selected-ring-6x.png`). |
| `after-search-412x915.png`, `after-search-1280x900.png` | `lake`: 6 shown — `lake_house.jpg`, `the_lake_in_winter.mp4`, `akelake_edit.png`, `LAKE_map_scan.PNG`, `still_lake_at_dawn.png`, `the_lake_in_winter.srt`. `lak3_sunset.png` is not in the answer and `akelake` is, which is what a lowercased substring means; the sixth tile is the **binary card** for a record with no probe (`SRT 88 KB`), not a failed picture. |
| `after-caps-412x915.png`, `after-caps-1280x900.png` | `Lake`, capitalised: the **same six** (finding 7, retracted — the door folds the query). |
| `after-nomatch-412x915.png`, `after-nomatch-1280x900.png` | `zzzznothing`: "Nothing matches “zzzznothing”.", `0 shown`. |
| `after-refused-412x915.png`, `after-refused-1280x900.png` | `boom`: the grid is **empty** and the refusal stands alone (finding 5, fixed) — in the empty line *and* in the footer, which is the same sentence twice (finding 8). |
| `after-more-412x915.png`, `after-more-1280x900.png` | the hand reaches the floor of the list: the cursor step fetches the rest — **`61 shown`** (30 → 60 → the last one) — and the tail of the library is nine **binary cards** (`view.rs`, `readme.md`, `rows.csv`, `data.json`, `mystery_file.xyz`, …) drawn with the family mark, the name and the `EXT SIZE` chip, no poster asked. |
| `after-view-412x915.png`, `after-view-1280x900.png` | the `research` chip tapped: 4 shown, the chip underlined, each PDF a stack + `N pages` + filename strip. |
| `after-settled-412x915.png`, `after-settled-1280x900.png` | ~4 s in: the `202` record's picture has landed (the fallback works) and the gone record rests as the mark. |
| `after-reserve-*` | the bytes held 700 ms: 30 equal squares on the family marks, in a clean grid, in both poses — nothing moves or overlaps. |
| `before-open-412x915.png` | the old popup at 412: a **412×412 plate floating in the middle of a 915px screen**, a row of three buttons (upload / `Select` / `Close`), one 300×300 tile (picture letterboxed inside it) and the top of the next. No search, no view row, no count. |
| `before-open-1280x900.png` | the old popup at 1280: a **640×640 plate**, 2×2 tiles of 300×300 (pictures letterboxed at their own aspect), a `0:43` badge, and the rest of the 30 reachable only by scrolling inside the plate. |
| `before-selected-1280x900.png` | two tiles tapped: green rings on the boxes (visible — the old box is taller than its picture), `selectable` dashes on the others. |
| `before-selected-412x915.png` | scrolled inside the plate; one ring visible. At 412 the plate cannot show its action row and two tapped tiles at once. |
| `before-settled-*` | visually identical to `before-open-*`. |
| `before-reserve-*` | bytes held: the old tiles reserve a 300×300 pale block (the non-grid placeholder), 2×2 at the desk, one per row at 412. |

`zoom/after-selected-tile0.png` (3×) and `zoom/after-selected-ring-6x.png` (6×)
are the chosen tile and its corner with the picture loaded.

---

## The reservation check (delayed bytes, ~700 ms)

Each tile's box (`w`/`h`/`top`, 2 dp) is recorded the moment the grid exists and
again once the pictures are up. Paste of `run-*.json`:

| pass / view | tiles | pictures up, before → after | tiles whose box changed |
| --- | --- | --- | --- |
| after 412×915 | 30 | 0 → 27 | **0** |
| after 1280×900 | 30 | 0 → 27 | **0** |
| before 412×915 | 30 | 0 → 7 | **1** — `studio_portrait.jpg` 300×300 → **200×300** (top unchanged) |
| before 1280×900 | 30 | 0 → 12 | **1** — the same one |

The after boxes: `129×129` at 412×915 and `124.39–124.41×124.5` at 1280×900,
identical before and after the bytes — the row is `var(--cell)` while the track
is a `1fr`, so at the desk they differ by a **0.1px hair** (the same number,
rounded in two places). The old popup reserves 29 of 30 and lets one portrait
tile narrow itself once its picture lands.

---

## What I saw

### 1. The phone's rows no longer collapse — fixed, and measured

Before: `.tiles` was `395×718.45` with three `129px` tracks and tiles `129×129`
on a **72.23px** row pitch — every tile covered the bottom 57px of the one above
it, and 30 tiles needed ~1326px in a grid that reported `scrollHeight: 779`, so
the listing could not be scrolled to its end either.

Now (`.mush/scratch/picker/probe-rows.txt`):

```
412x915    tiles 395x704.17  cols=129px 129px 129px  rows=129px  tile 129x129  pitch=133
412x1600   tiles 395x1389.17 cols=129px 129px 129px  rows=129px  tile 129x129  pitch=133
1280x900   tiles 509.61x509.59 cols=124.39… 124.406px  rows=124.5px  tile 124.39x124.5  pitch=0
```

**133 = 129 + 4** at 412×915: the pitch is the cell plus the gap, as asked. The
four old experiments are kept in `probe-rows.txt` and now all read `pitch=133` —
there is no collapse left to reproduce, whatever property is overridden. The
phone's grid also lost 14px of height (`718.45 → 704.17`) to the taller chrome
row, and the shipped screenshots agree: `after-open-412x915.png` and
`after-reserve-412x915.png` are clean grids of squares (against their `-v2`
twins).

### 2. A chosen tile wears its ring over the picture — fixed

`after-selected-*`: `Insert 2` and two visible rings; `zoom/after-selected-tile0.png`
(3×) and `zoom/after-selected-ring-6x.png` (6×) show the house's 3px `--tone-ok`
inset 3px, drawn over the poster. Compare `zoom/after-open-tile0.png`, the same
cell unselected.

### 3. The view row keeps its height — fixed

Before: `.views` `16.88px` with `scrollHeight: 25` on the phone (labels cut
along the middle). Now: **`31.16px` with `scrollHeight: 31` — fits**, in both
phone views; the desk is `34.81/35`. It is whole in every phone shot.

### 4. A refused reset now clears the list — fixed, but it says so twice

`after-refused-*`: **0 tiles** left in the grid (the shoot asserts it), against
the `-v2` shot where the unfiltered 30 stayed. The one wrinkle: the sentence
appears **twice** — once as the empty state in the body ("The listing door
refused: 429 — come back in 5 s.") and once as the red footer hint. One refusal,
one screen, two lines; the footer's is the one at the thumb.

### 5. Nothing is asked for at an unmeasured cell — fixed

One navigation, the open state, 412×915 (`asks.txt`):

```
ids asked: 29            (30 tiles; the .srt has no probe, so its tile asks nothing)
ids asked at more than one rung: 0
rungs: 125_2 ×14, 500_2 ×15      statuses: 200 ×27, 202 ×2, 404 ×2
```

No id is asked at two rungs any more (the `-v2` first paint asked `max=125_2` at
`cell = 1` and then the real rung). The rung split that remains is the
**browser's own `srcset` pick** — `sizes="129px"`, `deviceScaleFactor: 1`, so a
landscape picture's best candidate is the `125` rung and a tall one's is `500`.

### 6. The one "couldn't load" left is a picture whose bytes are gone — and it says so for about a second

Sampled in the page every 250 ms (desk, one navigation):

```
t=958ms  "Couldn't load — retry"
t=1210ms ""                     ← and silent from here on (12 samples, 3s)
```

So the words are right (and are "Couldn't", not my earlier "Could not"), they
are shown once, and the tile then rests as the family mark with its dashed ring
— `after-open-*` catches the words, `after-selected-*`/`after-settled-*` catch
the silence. Nothing resolves the retry (the bytes are gone), which is fine; the
thing to know is that the message is *transient*, so a person who looks a beat
late sees a mark and no reason.

### 7. Retracted: `Lake` finding nothing was my fixture's own bug

`after-caps-*` now shows the **same six** as `after-search-*`. The door folds the
query (`Sieve { search: … .map(str::to_lowercase) }`); my fake had lowercased
only the name. Fixed in `src/store.kurji.js`, and the two shots are now the same
answer with a different word in the field.

### 8. Corrected: the no-probe records draw the binary card, and my `kind: "text"` was not a kind

With the box's own vocabulary the `.srt`, the `.zip`, the `.rs`, the `.docx` and
the unknown extensions have **no probe**, `kind_of` answers `unknown`, `as_of`
answers `binary`, and the tile is `Media.svelte`'s own card — family mark, name,
`EXT SIZE` chip — with **no poster asked and no wait**. Visible in
`after-search-*` (the `.srt`), in `after-more-*` (nine of them) and in
`after-open-phone-412x1600.png`. The `404` seed stays a *picture* whose bytes
are gone (finding 6), which is the only tile on the surface that earns the retry
words.

What the card costs in a 124px cell: the icon, **one line** of the name, and the
chip. The name is cut at the cell's edge without an ellipsis
(`mystery_file.`, `changelog.t`, `blob_9f2c.bi`) — `.binary .name` clamps to two
lines but the square has room for one, so the identifying half of a long name is
lost. It is the same idiom at the same size in the room's field, so it is not a
picker regression; it is worth knowing that in this cell the name is decoration
and the icon is the identification.

### 9. Smaller things, none of them bugs

- The row/track hair at the desk (124.5 vs 124.39) — one number, two roundings.
- The 12×12 record is a 12px smudge in its cell (the `tiny` rule, deliberate);
  the 900×4800 capture shows its light *top* (`crop-top`, deliberate).
- The desk plate re-centres vertically as the listing's height changes (30 rows
  vs 6 vs none) — expected of a centred dialog, but the field's y moves when a
  search lands.
- The family marks are quiet on the pale ground (oklch 0.68 on 0.975) — legible
  in the reserve shots, faint at a glance.
- A poster's own written name (the harness's stand-in text) collides with the
  `N pages` badge on document tiles. That is my bytes, not the app.

### 10. The old popup, as it was

`before-open-*`, `before-reserve-*`, `before-selected-*`:

- a fixed square (412×412 on the phone, 640×640 on the desk) floating in the
  middle of the screen, no full-bleed pose of its own;
- one 300px tile per row at 412 — a 915px screen shows one tile and a sliver,
  and even `Select`/`Close` and two tapped tiles cannot be seen at once;
- every picture letterboxed inside its 300×300 box at its own aspect (its own
  width when portrait — the one box that moves in the reservation check);
- no search, no view row, no count, no empty sentence; the only state words are
  `---------------------- Scroll for more 👇` at the bottom of the list;
- the actions are the words `Select` and `Close`, and the upload door is an
  unlabelled arrow;
- because the old listing mounts `Media` without `grid`, a record with no
  picture has no card here: it asks the image door and keeps whatever comes
  back — the binary card the new picker draws for the same record is new
  behaviour, not a moved rule.

---

## What I could not make work, or did not test

- **The before surface is a fixture, not `Edit.svelte`** (see above): no upload,
  no insert, no autosave, no editor around it. Its CSS is verbatim; its markup
  is verbatim except the directive attributes.
- **No upload and no insert.** `Insert N` and the file door go to the entry's
  stub props; what the editor does with them is untested. (The cursor step *is*
  exercised now — the `more` state fetches 30 then 1 — but Page 2 is never
  reached by a *search*.)
- **The stores are fakes**: one ask and one answer per resource, no socket, no
  `complete: false` page, no pings, no `Retry-After` on the listing door, no
  rename of a view.
- **The posters are stand-ins**: flat washes with the name and dimensions drawn
  in. Anything that depends on the *content* of a photograph is not in these
  shots.
- **`(hover: hover)` could not be forced** in headless Chromium (see above).
- **The phone row collapse, in the `-v2` set, is Chromium's answer.** I did not
  check Firefox or WebKit then, and the fix is verified the same way — by the
  measured pitch, not by a second engine.
- Three mistakes of my own, all fixed before the committed shots and all worth
  naming because two of them read as product bugs in my first report: the first
  before-fixture leaked a Svelte `on:click={() => …}` attribute into the HTML
  (its `>` ended the tag); the first fixture generator produced a duplicate
  record id, which a keyed `{#each}` silently swallowed; and the fixture's
  invented `text`/`code`/`archive` kinds plus a search that lowercased only one
  side (findings 7 and 8).

## Files

```
.mush/scratch/picker/
  harness.mjs          tree prep (git archive / rsync) + fake store + parcel build
  shoot.mjs            the states, the CDP byte server, the pose, the reservation check, the probes
  chrome-wrapper.sh    chromium --allow-file-access-from-files
  src/entry.html       the page both passes build
  src/entry.after.js   mounts the real MediaPicker
  src/entry.before.js  the verbatim old markup + the real AllSelectable
  src/fixture.js       61 records in the box's kind vocabulary, 3 views, the two seeded ids
  src/store.kurji.js   the fake listing door (one writable per resource, the box's own cut)
  shots/               30 PNGs (24 after, 6 before) + 28 *-v2.png from the previous revision
  zoom/                the ring, at 3× and 6×
  probe-rows.txt       the geometry and the row experiments
  asks.txt             what one open asks the poster door for
  run-before.json      requests, statuses, reservation numbers, and the pose the page reported
  run-after.json       the same for the after pass
  run-after-open.json  the two extra poses (412×1600, 900×915)
```

`profiles/` (the chromium profile each run launches) is written under this
directory and deleted before the snapshot — it is scratch, and 20 MB of it.
