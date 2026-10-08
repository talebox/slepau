# The jump harness — `hotom_zodan` on open (BEFORE)

Measured **2026-10-08**, workspace `.mush/wt/355`, branch `mush/355`, before pass
snapshot of `git archive HEAD web` (`HEAD = 2dbdb9ac`). The live tree had
uncommitted fix work in progress (`lib/chart_shape.js`, `inline_charts.js`, …) at the
time this ran; the **before** tree is HEAD, so it does not carry it.

Everything here lives under `.mush/scratch/jump/`. No tracked file was edited, no
port was opened, nothing was served.

---

## 1. What the harness is

It plays the **real** log: the build's own compiler (Parcel 2.16.4, the repo's
`parcel-transformer-svelte-v4`) compiles the real `Log.svelte` and every row it
draws (`AssistantMessage`, `UserMessage`, `MediaBand`, `Clamp`, `Work`,
`MsgSlot`, `GutterAct`, plus `lib/inline_charts.js`, `lib/inline_sizes.js`,
`lib/autoscroll.js`, `lib/pin.js`, `lib/long.js`, `index.scss`, `water.css`).
Only the wire is faked.

* **Two isolated trees** under `trees/`: `trees/before/web/` is HEAD's web tree
  (2dbdb9ac); `trees/after/web/` is a snapshot of the live tree at the after run
  (f16842c6). Each
  gets `node_modules` symlinked back to the real install, and a `harness` Parcel
  target is added to its `package.json` (the repo's `targets` table means an
  anonymous CLI entry silently emits nothing).
* **The fake store** (`src/store.js`) replaces `apps/tavla/store.js` in the tree:
  the same names the components import, as `writable`s seeded by `src/entry.js`.
  Nothing else of the split is compiled.
* **The fixture** (`src/fixture.js`) is a fabricated transcript in the box's view
  shape, modelled on the owner's own log
  (`.tmp/dev/tavla/conversations/rubend/hotom_zodan.md`, read-only): a room of
  milo / rubend / sara + the box, a single-picture message, a 4-picture collage,
  a video, a long folding answer, **both "Vibe check" charts**
  (`/tavla/charts/dikof_navok.svg` as a `gen_chart` result, and
  `/kurji/hofos_vodit_fahol_zalat` as a `gen_chart` result whose url *is* a
  record), a markdown picture, and an answer with its ledger open
  (`work_keys`) so the ledger's `.pictures img` tiles render.
* **No port, no server.** The built page is opened from `file://` through
  `web/e2e/pixels/cdp.mjs` with `/usr/bin/chromium --allow-file-access-from-files`
  (a one-line wrapper, `chrome-wrapper.sh`). Every `/kurji/<id>` and
  `/tavla/charts/<f>.svg` request is answered over CDP's **Fetch** domain — a
  small PNG or the owner's real chart SVG — immediately for `HEAD` and after
  **N ms** for `GET`, or failed once (`failonce`). Verified: CDP Fetch *does*
  intercept `file://` sub-resource requests.
* **The timeline**: a `requestAnimationFrame` loop from the first frame after
  mount records, for each element of interest (`article.msg`, `.media`, each
  `.tile`/`.md img`/`svg.chart`/`.ledger .pictures img`/`.clamp`/`.clamp-body`/
  `.clamp-more`), its **height**, **viewport top**, **content top**
  (`rect.top − log.top + scrollTop` — scroll-invariant), its computed
  `--clamp-h`, plus the log's `scrollTop`/`scrollHeight`/`clientHeight`. A frame
  is recorded only when something changed. `analyze.mjs` turns that into the
  per-element movement events below.
* **Arms**: `d350` / `d700` / `d1200` (byte delay), `failonce` (first
  `/tavla/charts/dikof_navok.svg` ask dropped once), `warm` (the `tavla:sizes`
  cache seeded, i.e. a device that has seen these pictures many times). 5 arms ×
  3 viewports = 15 runs. `PIXELS_CHROME` is the wrapper; the page awaits
  `document.fonts.ready` before mount, so the window measures the log's drawing,
  not a font swap.

Run it: `node harness.mjs before` (or `after`) — `--arms=…`, `--views=…`, `--delay=…`.

**Caveats (stated, not hidden):** the primary timeline runs at **1280×1600**, a
desktop viewport tall enough that Chromium's lazy-image threshold covers the
whole (initially short) log; at 1280×900 and 412×915 the collage's
`loading="lazy"` tiles still load (the un-loaded log is short), but a real
conversation whose other pictures are already reserved starts taller and could
leave lazy tiles un-loaded at open. The fixture is a reproduction of the shape,
not the exact bytes, of `hotom_zodan`.

---

## 2. The before timeline (d700, 1280×1600, cold cache)

`dt` is ms after mount. The bytes were held 700 ms, so they land at **dt ≈ 737**
(request → fulfil → decode).

```
dt    0  scrollTop    0  scrollHeight 1600  clientHeight 1600
dt   30  scrollTop    0  scrollHeight 1600  clientHeight 1600
dt  737  scrollTop    0  scrollHeight 3371  clientHeight 1600   <-- the bytes land
dt  767  scrollTop  443  scrollHeight 3426  clientHeight 1600
dt  775  scrollTop  789  scrollHeight 3423  clientHeight 1600
...      (the autoscroll eases 25 %/frame)
dt 1142  scrollTop 1823  scrollHeight 3423  clientHeight 1600
```

The log's own scroll: **`scrollHeight` 1600 → 3423 (+1823 px) after mount**,
while `scrollTop` was still 0; the tail is then reached by an **eased** scroll
over ~375 ms (dt 767 → 1142), not a placement.

### Every element that moved (height, dt, and grew-vs-scrolled)

`contentTop` is the element's place in the log's content. A change of `contentTop`
with `scrollTop` unchanged is **"a box above grew"**; `contentTop` unchanged with
`scrollTop` changing is **"the view scrolled"**.

| element | height before → after | dt | what happened |
|---|---|---|---|
| video `.media` (#26) | **51.2 → 6.0** | +30 | kurji's `HEAD` types `clip.mp4` a video: the band's *card* is swapped for a poster tile whose bytes are not here yet. Every row below moves **−45.1 px** in content; `scrollTop` unchanged. |
| `a.card` (#27) | 51.2 → gone | +30 | the card the video wore before the kind answer. |
| single picture `.media` (#7) | 6.0 → **358.0** | +737 | its bytes land; `.tile.one img` 0 → 352. |
| collage `.collage` (#14) | 184.0 → **519.3** | +737 | top tile 110.1 → 320.6, each of the 3 rest tiles 59.9 → 184.7. The band is shrink-to-fit (`.msg`'s `align-items`), so the collage's *width* grows with its pictures' intrinsic width (~205 px → ~580 px) — this jump is **not** cured by the sizes cache. |
| video `.media` (#26) | 6.0 → **326.6** | +737 | the poster lands. |
| chart `/tavla/charts/dikof_navok.svg` `article` (#38) | 133.9 → **425.2** → **451.0** | +737 / +767 | the `<img>`'s bytes land, then `inline_charts` swaps it for `<svg class="chart">` and the row's **`Show more`** appears (`.clamp` 384 → 409.9, +25.9). |
| chart `/kurji/hofos_vodit_fahol_zalat` `article` (#46) | 133.9 → 425.2 → **454.3** → **451.0** | +737 / +767 / +775 | img lands, swap, then the clamp re-measure settles it. |
| `img(hofos_vodit_fahol_zalat)` (#53) | 0 → 330.2, then replaced by `svg.chart #68` | +737 | the record chart's markdown `<img>` (same row as above). |
| duck `img(kohuf…)` in her words (#63) | 0 → **340.0** | +737 | `lib/inline_sizes` had no learned size (cold), so the box was not reserved. |
| the long answer's fold (#34/#35/#37) | 409.9 / 384 / 23.5 — **unchanged** | — | already measured at mount (button #37 present at dt 0). The fold's `--clamp-h` pass *does* fire post-mount on the **chart** rows: `Show more` buttons #67/#69 are **born at dt 767 / 775**. |
| ledger `.pictures img` (#58) | 0 → 89.2 | +737 | `.ledger` itself stays 71.3 px — the growth is absorbed by its own cap/scroll, so it moves the log by nothing. |

Distinguishing the two causes, at the same instant:

```
#35 (long answer .clamp-body)   dt 737  h 384 → 384   contentTop +1007.8   scrollTop +0   → a box above grew
#62 (last answer  .bubble.md)   dt 737  h 25.6→373.2  contentTop +1590.3   scrollTop +0   → a box above grew
#42 (chart1 .clamp)             dt 737  h 92.8→384    contentTop +1007.9   scrollTop +0   → a box above grew
#42 (chart1 .clamp)             dt 767  h 384→409.9   contentTop    0.0   scrollTop +0   → grew itself (Show more)
```

After dt 767 the movement is the scroll: `contentTop` stops changing while
`scrollTop` walks 443 → 789 → … → 1823.

### The other viewports (d700)

* **1280×900**: `scrollHeight` 1433 → 3423 (**+1990 px**) between dt 736 and 771
  while `scrollTop` crawls 533 → 1441, then eases to 2523 by dt 1118 (~1.1 s).
  The old-route chart's `<img>` (0 px all along) is replaced by `svg.chart` at
  **dt 708**, the record chart's at **dt 757**.
* **412×915 (phone)**: `scrollHeight` 1499 → 2591 (**+1092 px**) across dt 710 →
  762 while `scrollTop` goes 594 → 978, then eases to 1686 by dt 1088. The
  collage tiles (lazy) load here too, since the un-loaded log is short.

---

## 3. The charts specifically

Both charts are real, both were inlined, and they behave differently:

| arm | `/tavla/charts/dikof_navok.svg` (old route, **no record**) | `/kurji/hofos_vodit_fahol_zalat` (**a record**) |
|---|---|---|
| **cold** | `img` box 0 until the bytes land: article **+291.3 px**, then the swap + fold button **+25.9 px** | **+291.3**, swap **+29.1**, settle **−3.3** |
| **warm** (sizes cache seeded) | **unchanged**: article **+291.3 px**, then **+25.8 px** — the same jump on a device that has seen it many times | the `img` **was reserved** by `inline_sizes` (it is a record): only the swap's **+8.1 / −3.3 px** |

So the owner's clue — *it jumps on every open even on a device that has seen it
many times* — is explained precisely: the **old-route chart is not a record**, so
`lib/inline_sizes.js` (`record_id` answers null) never reserves it and
`lib/sizes.js` never learns it; its `<img>` is a 0-px box until its bytes land,
on every open. The record chart is reserved once the cache is warm and then only
flickers by the img→svg box difference.

The warm arm still grows the log by **+933 px** after mount (2490 → 3423): the
video's kind swap (**+275.5**), the collage (**+335.3**) and the old-route chart
(**+317**) — surfaces `lib/sizes.js` does not cover. (The ledger's picture also
grows but is absorbed inside the ledger.)

---

## 4. The delayed requests, and `failonce`

Requests are paused in the order the page issues them; each is held `delay` ms
from *its own* pause, so a burst spreads out (d350, Node clock, relative):

```
  0 HEAD paused  /kurji/ranat_dozir_nisum_kudan
  3 HEAD head    /kurji/ranat_dozir_nisum_kudan      (HEAD answered immediately)
 85 GET  paused  /tavla/charts/dikof_navok.svg       <- first chart ask (inline_charts fetch)
 87 GET  paused  /kurji/hofos_vodit_fahol_zalat
105 GET  paused  /kurji/ranat_dozir_nisum_kudan
106 GET  paused  /kurji/kohuf_dukag_vodit_rukos
106 GET  paused  /tavla/charts/dikof_navok.svg       <- the chart <img>
110-122 GET paused  (the collage / video / more picture GETs)
479 GET  fulfilled /tavla/charts/dikof_navok.svg  image/svg+xml   (pause + 350 ms)
479 GET  fulfilled /kurji/hofos_vodit_fahol_zalat image/svg+xml
479 GET  fulfilled /kurji/ranat_dozir_nisum_kudan image/png
...      (the picture/collage/video GETs all fulfil at 479-505)
```

**`failonce`**: the *first* ask for `/tavla/charts/dikof_navok.svg` (the
`inline_charts` `fetch`, issued slightly before the `<img>`'s own request) is
`Fetch.failRequest`ed. The second ask is the `<img>`'s, and it is fulfilled —
so the chart still appears; only the **inline swap is lost**: the row grows
**+291.3 px** (a bare `<img>`, no `svg.chart`, no chart plate) and its `Show more`
adds only **+21.0 px** vs +25.9 px inlined. The chart's jump is unchanged by the
failure.

---

## 5. What contradicts the chart suspicion

The chart is confirmed as a cause — but it is **not the only** box that changes
height after mount, and on a warm device it is not even the largest:

1. **The collage** grows **+335.3 px** after mount **in the warm arm too** — the
   `warm` sizes cache does not touch it, because `MediaBand.svelte` hands
   `reserve_style` only to `.tile.one img`, never to a collage tile, and the
   band's width is shrink-to-fit (`index.scss`'s `.msg` `align-items`).
2. **The video message first *shrinks*** — `.media` **51.2 → 6.0 px** at dt 30,
   moving every row below it **up 45 px** — when kurji's `HEAD` types the record
   a video and the band's card becomes a poster tile. This is a kind-driven
   change, not an image load, and it happens on every open.
3. The **ledger's** call pictures (`.pictures img`) grow after mount but move
   nothing (the ledger caps and scrolls its own content).
4. The **long answer's fold** did *not* move post-mount at this fixture size
   (the `Show more` was already there at dt 0); the fold's `--clamp-h` pass shows
   up post-mount only on the **chart** rows, as their buttons appearing.

---

## 6. Screenshots (bytes still in flight, ~250 ms after mount)

Both before the 700 ms bytes land, so the unreserved boxes are visible as gaps.

```
.mush/scratch/jump/shots/before-d700-412x915.png     (412x915)
.mush/scratch/jump/shots/before-d700-1280x900.png    (1280x900)
.mush/scratch/jump/shots/before-d700-1280x1600.png   (1280x1600, the timeline view)
```

Also present, same moment, for the other arms: `before-d350-*`, `before-d1200-*`,
`before-failonce-*`, `before-warm-*` at all three viewports. In
`before-d700-1280x900.png` the two chart messages show only their caption
paragraphs and the `1 tool` strip — the chart boxes are 0 px tall. In
`before-warm-1280x900.png` the record chart (the plate above its “Updated…”
caption) and the duck are drawn as **blank reserved plates** from the sizes
cache — and the log is still 933 px shorter than it settles to, because the
old-route chart and the collage are not covered by that cache.

---

## 7. Deliverables

```
.mush/scratch/jump/harness.mjs         build + run, both passes
.mush/scratch/jump/analyze.mjs         raw frames -> movement events (one pass)
.mush/scratch/jump/compare.mjs         timeline-before vs timeline-after
.mush/scratch/jump/src/{entry.html,entry.js,fixture.js,store.js}
.mush/scratch/jump/trees/before/web/   HEAD (2dbdb9ac) snapshot + harness entry
.mush/scratch/jump/trees/after/web/    live-tree (f16842c6) snapshot + harness entry
.mush/scratch/jump/timeline-before.json  15 runs (5 arms x 3 viewports), raw frames
.mush/scratch/jump/timeline-after.json   15 runs, same arms/viewports
.mush/scratch/jump/shots/              before-<arm>-<WxH>.png, after-<arm>-<WxH>.png
.mush/scratch/jump/chrome-wrapper.sh    /usr/bin/chromium --allow-file-access-from-files
```

## 8. The after pass

`node harness.mjs after` snapshots the **live** `web/` tree (`rsync`, excluding
`node_modules`/`dist`/`dist_watch`) into `trees/after`, builds it with the same
recipe and runs the same 15 runs. Same fixture, same 700 ms delay, same arms.

**Two harness answers the fix needs** (both were added before this pass, and are
inert on the before tree):

* `HEAD` now answers `x-media-width` / `x-media-height` (`lib/kinds.js`'s box's
  own shape), from the fixture's manifest;
* the `warm` arm seeds `tavla:sizes` with the **old-route chart's url key**
  (`/tavla/charts/dikof_navok.svg` → 800×480) as well as the record ids — the key
  `lib/inline_charts.js` remembers a non-record chart's shape under.

---

## 9. After pass — comparison

Fix measured: **f16842c6**, snapshot of the live tree at the after run. The rows
below are the `article.msg` for each message (the box the log moves for); "own"
is the row's own post-mount height change, "above" what moved it in the content.

### The four asked-for elements — cold (`d700`) and warm

| element | arm | before | after | verdict |
|---|---|---|---|---|
| **route-A chart** `/tavla/charts/dikof_navok.svg` | cold | 133.9 → 451; own **+291.3 @ 706 ms**, +25.8 @ 745 ms (the bytes) | 135.5 → 451; own **+289.7 @ 697 ms**, +25.8 @ 706 ms | **still there** — no memory yet on a cold arm; *expected and honest* |
| | warm | 133.9 → 451; own **+291.3 @ 702 ms**, +25.8 @ 809 ms | **451 → 451; own: none** | **gone** — the remembered url shape reserves the `img.chart` at mount |
| **record chart** `/kurji/hofos_vodit_fahol_zalat` | cold | 133.9 → 451; own **+291.3 @ 745 ms**, +29.1 @ 763, −3.3 @ 773 | 135.5 → 451; own **+289.7 @ 76 ms**, +25.8 @ 99 ms | **moved to the box's answer** — the `HEAD`'s shape lands at +76 ms and the bytes then move nothing |
| | warm | 446.2 → 451; own **+8.1 @ 878 ms**, −3.3 @ 923 | **451 → 451; own: none** | **gone** — reserved at mount from the kind answer / cache |
| **single band picture** | cold | 71 → 423; own **+352.0 @ 745 ms** (the bytes) | 71 → 423; own **+352.0 @ 76 ms** (the `HEAD`) | **moved to the box's answer**; bytes add nothing |
| | warm | 423 → 423; own: none | 423 → 423; own: none | **unchanged (already reserved)** |
| **duck markdown picture** | cold | 142 → 489.6; own **+347.6 @ 745 ms** | 142 → 489.6; own **+347.6 @ 76 ms** | **moved to the box's answer**; bytes add nothing |
| | warm | 489.6 → 489.6; own: none | 489.6 → 489.6; own: none | **unchanged (already reserved)** |

### The log's own `scrollHeight` after mount

| run | before | after |
|---|---|---|
| cold `d700` @1280×1600 | 1600 → 3423 (**+1823**) | 1600 → 3423 (**+1823**) |
| cold `d700` @1280×900 | 1478 → 3423 (**+1945**) | 1482 → 3423 (**+1941**) |
| cold `d700` @412×915 | 1545 → 2591 (**+1046**) | 1548 → 2591 (**+1043**) |
| warm @1280×1600 | 2490 → 3423 (**+933**) | **2812** → 3423 (**+611**) |
| warm @1280×900 | 2490 → 3423 (**+933**) | **2812** → 3423 (**+611**) |
| warm @412×915 | 2137 → 2591 (**+454**) | **2324** → 2591 (**+267**) |

The log **still grows after mount in every arm** — the fix moves *where the height
comes from*, it does not make the log static:

* **cold**: the total is the same, but the records/charts now take their box from
the box's answer at **+76 ms** instead of from the bytes at **+740 ms** (one burst,
and the bytes then move nothing at all). Only the old-route chart still waits for
its bytes (no memory on a cold device).
* **warm**: the growth falls by **322 px** (1280) / **187 px** (412) — exactly the
old-route chart + record chart + duck + single picture contributions. What is left
is the two surfaces the fix does not cover (below).

### What still jumps (both arms — not covered by this fix)

| element | arm | own change | verdict |
|---|---|---|---|
| **collage** (4 pictures) | cold & warm | **+335.3 px @ the bytes** (≈730–810 ms) | **still there** — `MediaBand.svelte` hands `reserve_style` only to `.tile.one`, never to a collage tile, and the band's width is shrink-to-fit (`.msg`'s `align-items`), so the grid's width — and every tile's height — still waits for the pictures' intrinsic width. |
| **video** | cold & warm | **+275.5 px @ the kind answer** (38–76 ms) | **still there** — before the `HEAD` answers, `shape_of_name("clip.mp4")` reads a *card*; the kind answer swaps it for a poster tile. It no longer shrinks-then-grows (−45 then +320 before → one +276 step after), but the box still changes after mount. |
| ledger `.pictures img` | cold | 0 → 89.2 @ the bytes | **still there but absorbed** — `.ledger` caps and scrolls its own content, so the log's `scrollHeight` does not move. |

### `failonce`

The dropped first ask (the `fetch`) still leaves the old-route chart a bare
`<img>` — now inside the `img.chart` plate, so the row's own growth is
**+289.7 @ 739 ms + 25.8 @ 750 ms** (before: +291.3 + 21.0). Unchanged in
substance.

### After PNGs (bytes still in flight, ~250 ms after mount)

```
.mush/scratch/jump/shots/after-d700-412x915.png      (412x915, cold)
.mush/scratch/jump/shots/after-d700-1280x900.png     (1280x900, cold)
.mush/scratch/jump/shots/after-d700-1280x1600.png    (1280x1600, cold)
.mush/scratch/jump/shots/after-warm-412x915.png      (412x915, warm)
.mush/scratch/jump/shots/after-warm-1280x900.png     (1280x900, warm)
.mush/scratch/jump/shots/after-warm-1280x1600.png    (1280x1600, warm)
```

(`after-{d350,d1200,failonce}-*` are present too.) In
`after-d700-1280x900.png` the **record chart's reserved plate is already there at
250 ms with its `Show more`**, where the before shot showed only the caption —
the box's answer, not the bytes, holds it. `after-warm-1280x900.png` shows the
same, plus the duck's held plate.

### Verdict, one line

**Warm (the owner's device): the chart jump is gone** — both charts are 0-change
after mount and the log's post-mount growth drops from +933 to **+611 px**.
**Cold: the record/chart boxes now land with the box's own answer (~+76 ms) and the
bytes move nothing**; the old-route chart still grows at its bytes, as expected,
and the collage and the video kind-swap still jump on every arm.
