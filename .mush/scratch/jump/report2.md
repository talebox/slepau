# The log does not jump, take two — the album's own width

Harness: `.mush/scratch/jump/` (child #355's, extended). Real `Log.svelte` and
every row it draws, compiled by the repo's own Parcel, bytes over CDP Fetch on
`file://`, no port, no server. The message set is the owner's own tail
(`.tmp/dev/tavla/conversations/rubend/hotom_zodan.md`, branch 5): a `.txt` chip
×3, three `<audio controls>` strips, an album of three camera pictures (the
frames' own `collage.cols2`), an mp4, and two replies under them.

Three arms, 1280x900 and 412x915:

* `d700` — cold: nothing remembered, bytes 700 ms late.
* `warm` — `tavla:sizes` seeded (the device's memory of the pictures' shapes).
* `known` — `tavla:sizes` **and** `lib/kinds.js` seeded: **the recording's own
  state from its second open on** (the session already holds the box's answers;
  the nine opens are one page load).

---

## 1. Every box that lands late (1280x900)

`own` = the element's own height change; `above` = a box above it grew; both in
the log's *content* space. The scroller is separated: `scrollTop` follows the
tail (`lib/autoscroll.js`).

### `known` — the owner's device

| element | before (HEAD) | after |
|---|---|---|
| the log | scrollHeight 3973 → 4570, **grew +597** in 24 frames | 4906 → 4906, **grew 0** in 7 frames |
| `.media .collage` / `sukaf_linu` | 18.5 → **615.6 (+597.1) @ 724 ms** | 615.6 → 615.6, **no change** |
| every row under it | contentTop +597.2 @ 724 ms, scrollTop follows | no change |
| all the rest | — | **no element moves** |

The one mover is the album, and it is the *bytes* (700 ms late). At 412x915:
the log grew +347 (18.5 → 365.1), after: **0**.

### `warm` — shapes remembered, the box's answers not yet

| element | before | after |
|---|---|---|
| the album | 157.5 → 18.5 (**−139 @ 43 ms**, the kind answer) then 18.5 → 615.6 (**+597.1 @ 750 ms**, the bytes) | 157.5 → 615.6 (**+458.1 @ 33 ms**), then nothing at the bytes |
| the video | 51.2 → 326.6 (**+275.4 @ 43 ms**) | 51.2 → 326.6 (+275.4 @ 33 ms) |
| the three strips | 157.5 → 213.4 (**+55.9 @ 43 ms**) | 157.5 → 213.4 (+55.9 @ 33 ms) |
| the single picture | no change (reserved by `size_of`) | no change |

### `d700` — cold

The same movers, at 40-44 ms (the answers) instead of at the bytes, plus the
cold-only reservation landings (`sohat_mogi` +352, the chart, the duck). After
the fix the *bytes* move nothing in the tail; the route-A chart
(`/tavla/charts/dikof_navok.svg`, no box answers a non-record's shape) still
grows +289.6 + 25.8 at 703-721 ms — #355's own leftover #3.

### What does NOT move (measured, not assumed)

* the `strip-time` span (`duration_pretty`) lands at 762/769 ms and the
  `.audio` div stays **69.8 px** and its `.strip` **19 px** all along;
* `--clamp-h` never changes after mount, in any arm (the `Clamp` measure runs in
  the mount frame);
* the cards (`.txt` ×3) never change height — `card_line`'s second line is there
  before the answer, the answer only fills it in;
* the reply bars never change height.

## 2. The cause, per mover

1. **The album** (the recording's −342 ≈ #355's +335). `.msg` is
   `align-items: flex-end`, so `.band` is *shrink-to-fit*; the collage is
   `width: 100%` of it and its `1fr` tracks are sized from what their pictures
   ask. Before the bytes an `<img>` asks for nothing, so the album is 0 wide,
   and every tile's `aspect-ratio` height is still to come. Nothing reserved a
   collage tile — `reserve_style` was handed only to `.tile.one`.
2. **The video's card→poster step** (+275.4). `shape_of_name("clip.mp4")` reads
   *card*; the box's `HEAD` (`shape_of_type("video/mp4")`) swaps it for a poster
   tile at the answer. Deliberate and pinned by a cell (`media_band.test.js`,
   "a video cannot be told from a name"): `AttachmentView` carries no kind on
   purpose (`view.rs`), and the album's own `+458` is the same swap.
3. **The three audio strips** (+55.9, 18.6 px each). The same card→strip swap
   for `.ogg`/`.flac`.
4. **The single picture's reservation landing** (+352, cold) — #355's own
   design: the box lands with the box's answer, ~40 ms, and the bytes then move
   nothing. On a warm device `size_of` already holds it.

## 3. The fix

**A collage tile is reserved from the record's own answer — the same `dims_of(known) ?? size_of(id)` the one picture that *is* a message wears** — but as a *width* and nothing else (`lib/sizes.js::width_style`), because the tile's crop is its cell's `aspect-ratio` and the cell keeps the width (`MediaBand.svelte`'s `.tile img { max-width: 100% }`). The hint is what the shrink-to-fit pass is missing; it is the record's own width, never a guess, and the *loaded* layout is exactly what it was (the files' own answer vs their bytes: 615.6 = 615.6, 320.6, 281, 365.1, 375.3 — identical).

Nothing else changed: the video and the strips still land with the box's answer
(~40 ms), because **no answer for their shape exists before it** — and the house
refuses both a name reading (`media_band.js`) and a view-carried kind
(`view.rs`, "No kind here on purpose"). Naming them is the honest end of that
road.

## 4. The owner's call (nothing taken silently)

* **The album on a *cold* device (or the first open after a page load)**: it
  still lands at the box's answer (+458 at 1280, +208 at 412), because at the
  first paint there is no width to ask for. A composition ruling would remove
  even that: **the band owning its width inside a user message**
  (`.band { width: 100% }` — the words' bubble then needs
  `width: fit-content` back, and `GutterAct`'s anchor moves from the bubble's
  corner to the band's). I did **not** take it: it changes every person's
  message, and the hint fixes the recording's own jump (the every-open one)
  without it.
* **A wrong `size_of` entry now costs the album's width too** (it used to cost
  nothing there) — the sanctioned cost of `lib/sizes.js` ("a wrong or missing
  entry costs a jump"), and the bytes still decide.

## 5. Cells

* `lib/sizes.js::width_style` + `sizes.test.js` "an album tile asks for a width
  and nothing else" — red before: make `width_style` return `""` →
  `not ok 3 - an album tile asks for a width and nothing else` (11 pass, 1 fail).
* `sizes.test.js` "every tile of an album asks for a width, not only the one
  picture" (the component's own wiring, the way the file already holds
  `.tile.one`) — red before: drop `style={collage.top.width}` and
  `style={tile.width}` → `not ok 11 - every tile of an album asks for a width,
  not only the one picture` (11 pass, 1 fail).

## 6. Shots

* `shots/before-known-1280x900.png` / `shots/after-known-1280x900.png` — the
  same moment (~250 ms after mount, every byte still in flight): before, the
  album's box is **0 tall** and the video's play mark hangs in empty space where
  the album should be; after, the album's reserved box is already drawn and the
  tail is where it belongs.
* `shots/settled-{before,after}-known-{1280x900,412x915}.png` — after everything
  landed: the same drawing, the pictures cropped into the same cells.
* `timeline-before.json` / `timeline-after.json` — the raw ground truth;
  `compare2.mjs` prints the table in §1.
