# The first open does not move — a row waits for the shape it does not have

Harness: `.mush/scratch/imgjump/` (child #355's, extended; the prior take's
lives at `.mush/scratch/jump/`). The real `Log.svelte` and every row it draws,
compiled by the repo's own Parcel, bytes over CDP Fetch on `file://` — no port,
no server. Message set: the fixture's fabricated transcript (`src/fixture.js`,
modelled on the owner's `hotom_zodan` tail) — a single picture, a 4-square
`.png` album, a video, a raw-photo album (`dng`/`CR2`), three `.txt` cards,
three `<audio>` strips, her markdown duck and two charts.

Arms:
* `cold`  — no `tavla:sizes`, no kinds cache. A fresh device; the box's `HEAD`
  answers a shape at once.
* `warm`  — `tavla:sizes` seeded (the device's memory), kinds cold. *The
  album's first open after a page load.*
* `known` — both seeded; the every-open state (the prior take's arm).
* `hslow` — the bytes land at 400 ms, the box's `HEAD` at 900 ms: **the probe
  has not answered when the row is drawn**, which is the owner's recording (a
  0 px tile at 5.1–5.5 s, the shift at 5.9 s).

Views: 412×900 and 1280×800.

## The broken link

`web/apps/tavla/MediaBand.svelte` — its `$: band = band_of(files || [], $kinds$)`
and the `$: tiles` map — drew a file's row *before* the box's answer. The shape
comes from `lib/kinds.js::probe` (a `HEAD`, `dims_of`) and the kind from the
same answer, both asynchronous; `lib/media_band.js::shape_of` fell back to the
**name** while they were in flight. So a tile whose shape nobody had was the
0 px box the bytes then grew (the jump), and a name that misreads a record — a
`dng`/`CR2` is a *picture*, not a card — made the album appear only at the
answer (the parked note). The fallback `lib/sizes.js` was only ever consulted
for a tile that had *already* been called a tile, so a device that remembered
the raws still drew them as cards.

## The rule changed (`web/apps/tavla/lib/media_band.js`)

* `draw_of(file, known, sized)` — **new**. What a file may be drawn as *now*:
  the box's answer, else a shape this device measured (`sized`, from
  `lib/sizes.js::size_of` — a size is only ever learned from an `<img>` that
  drew, so a remembered shape *is* proof of a picture), else the name — and the
  name draws a **card** at once, because a card's box is the sheet's. A file the
  name calls a picture or video, with the ask still out, is `null`: the row
  waits, draws nothing and asks for no bytes.
* `shape_of(file, known, sized)` — the same fallbacks, plus `sized`; never null
  (what a *drawn* row wears).
* `band_of(files, kinds, sized)` — returns `{ tiles, others, held }`; `held`
  is not rendered.

`MediaBand.svelte` passes `sized = (file) => size_of(file.id) !== null` and
draws only `tiles`/`others`.

## Measured

Own-height changes of the message rows, `dt` from mount (ms), on the real Log
(`shifts.mjs`; raw: `timeline-{before,after}-full.json`).

| arm / view | before | after |
|---|---|---|
| `hslow` 1280×800 | `sohat_mogi` (the picture) **+352 at 428 ms = the bytes**; the album +335.3 at 428 | nothing at the paint; the picture +358 at **807 ms = the answer** |
| `hslow` 412×900 | the picture +208.8 at 431 ms (the bytes) | the picture +214.8 at 808 ms (the answer) |
| `warm` 1280×800 | the raw album **+458.1**, the video +275.4, the mp4 +275.4, the strips +55.9 — all at 76 ms | **only the strips +55.9** |
| `warm` 412×900 | the album +207.6, … | **only the strips +55.9** |
| `known` (both) | no mover | no mover |
| `cold` 1280×800 | the picture +352 at 123 ms (the answer) | the picture +358 at 91 ms (the answer) |

So: **the paint moves nothing** (the bytes never land in a 0 px box), and the
album's first open after a page load moves nothing at all. The cost: on a fresh
device the media appears at the box's answer — one `HEAD` round-trip after the
words — and the picture's bytes are only asked for then, so the picture lands
that RTT later (shots `after-hslow-412x900-t1000`: the reserved box drawn, the
image still loading; `-t1600`: painted).

Frames (412×900, the region around the picture, ~14 fps; before/after at the
same nominal times — `before-hslow-412x900-t450` has the picture and the album
painted, `after-…-t450` has both rows still waiting):
`rec/{before,after}-hslow-412x900.mp4`, `rec/{before,after}-hslow-412x900.gif`,
`rec/side-by-side-hslow-412x900.mp4`; the stills are `shots/*-hslow-412x900-t200|
t450|t1000|t1600.png`. The whole-log stills at the two views are
`shots/{before,after}-{cold,warm,known,hslow}-{412x900,1280x800}-{pre,paint}.png`.

## The cells (revert proof)

`cd web && node --test apps/tavla/media_band.test.js`, with `draw_of` put back
to the old name-only body and `band_of` back to `{tiles, others}`:

```
not ok 6 - the album splits the way the band draws it
not ok 7 - a tile nobody has measured is held, never guessed
  error: a picture's name is not a shape
    'picture' !== null
not ok 8 - the box's answer, or a shape this device measured, is what draws a tile
  error: the memory reads it as a picture
    'card' !== 'picture'
# tests 10 / # pass 7 / # fail 3
```

Restored: 10/10. Full gate: `cd web && yarn test` → **2088/2088** (2086 + 2).

## What the fixtures could not prove

* The harness *serves* the box: its `MANIFEST` gives every record a `w`/`h`, so
  the `HEAD`'s `x-media-width` is simulated, never kurji's own probe. A real
  box can answer a type with **no** shape (a legacy row the sweep has not
  reached, a codec nobody opened) — then a tile still shifts at its paint,
  because nobody measured it and a fresh device has nothing in `lib/sizes.js`.
  The fixture cannot produce that case.
* The page is `file://`, so the shell's own delegator (`apps/talebox/shell.html`)
  is not covered — only tavla's Log and its rows.
* His conversation is not in the tree; the message set is the harness's
  fabrication, and the recording's own timings are modelled by `hslow`
  (400 ms bytes, 900 ms HEAD), not observed.
* The audio strips still swap card→strip at the answer (a size `lib/sizes.js`
  cannot hold — they never drew in an `<img>`), and the route-A chart still
  jumps on a cold device (no box answers a non-record). Both are the house's
  documented limits, left where they are; `inline_sizes`/`inline_charts` (the
  pictures in her words) are a separate surface and untouched.
