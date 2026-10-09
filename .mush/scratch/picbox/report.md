# picbox — the one-picture tile, frame by frame

Chromium headless over CDP, `file://` only, no server. Each row is one moment of
one animation frame of one scenario: the mutation of that frame, one rAF, a
task turn — and the PNG beside it is that same state (the PNG is
`frames/<scenario>/f<NN>.png`).

- `mode a` = `reserve_style` (`width: <w>px; aspect-ratio: auto <w> / <h>`)
  in the markup from the first paint; `mode b` = written `n` frames later;
  `mode c` = never written.
- `drop` = the app's own `landed`: the reservation is dropped the moment the
  bytes are here, so the size drawn afterwards is the image's own.
- `hold`/`released_at` = the picture's request is paused in the loader
  (`Fetch.requestPaused` sees `file://`) and released on that frame.
- `insert_at` = the frame the tile is drawn on — a cold row draws nothing at
  all until the box answers (`lib/media_band.js::draw_of`).

\* marks a frame whose box fills the media width **and** whose quotient is not
the picture's own — the flash. ~ marks a frame whose quotient is wrong without
filling the width (the same independent clamps, on a picture narrower than the
column). (A picture that legitimately fills the width — a landscape wider than
the column, once loaded — carries the right quotient and so no mark.)

Three rows per frame, three moments: 'Ni' = at insertion, before the first
layout flush; 'Np' = inside that frame's rAF callback (what Blink is about to
render — a load event is a task and cannot run here); 'N' = after that frame's
task turn, which is where a queued load (and MediaBand's landed, in the
microtask after it) takes effect. **The PNG is row 'N'.**

Images (copies, under `img/`):
- `tall` = `img/portrait-tall.png` — 562×1000, aspect 0.562 — portrait, narrower than the column
- `wide` = `img/portrait-wide.png` — 1125×2436, aspect 0.462 — portrait, **wider than the column**
- `land` = `img/landscape.png` — 1000×562 — landscape, the cap cannot bite

The column is 768px (`index.scss`'s `$column: 48rem`); `shape=user` puts the
picture in a `.band { max-width: 75% }` (576px). `max-height: 22rem` = 352px
(`html { font-size: 16px }`).

## Verdict

**The hypothesis is half right, and variant (a) is the one that flashes: it is not
the race — the reservation itself paints the wrong box.** With `reserve_style` in
the markup and the bytes not yet in hand, Chromium lays the tile out at
`min(<w>px, max-width 100%)` × `min(<w>/aspect, max-height 22rem)` — the two caps
clamped **independently**, no transfer through the ratio — so a 1125×2436
portrait reserves **768×352** (100% of the column, quotient 2.182 against the
picture's 0.462, PNG `frames/ad-wide-portrait-quick/f00.png`), where the same
picture with no reservation (variant c) reserves nothing and lands correctly at
162.5×351.9 in its very first loaded frame (`frames/c-wide-portrait/f01.png`).
Chromium *does* resolve the two caps through the ratio for a loaded image's own
intrinsic size — variant (c) and every post-`landed` frame prove it — so the
wrong box is the reservation's, and only the reservation's. It lives from the
tile's first paint until `landed` drops it (MediaBand's `reserved`), which is why
it is seen for exactly one painted frame when the bytes are nearly instant
(`f00.png` full width, `f01.png` the real shape) and for every frame until the
bytes arrive when they ride a network round trip (`cold-wide-portrait` f03–f05).

Why not the race (variant b): the app can never write a reservation onto an
already-painted tile. `draw_of` holds a tile with no shape, so the `<img>` exists
only once `$kinds$` has answered (or `size_of` remembers) — and at that instant
`size = dims_of(known) ?? size_of(id)` is already settled — while `reserved` only
ever grows, so after the bytes `reserve` is `""` for good. So the reservation is
always present from the tile's first paint, which is exactly arm (a). (Variant b
was still measured: a reservation written late lands in the same wrong box —
`b5-wide-portrait` f05, 768×352 — confirming the mechanism, but the app has no
path to it.)

Notes worth keeping:

- The distortion is not only for pictures wider than the column. A 562×1000
  portrait reserves **562×352** (quotient 1.597 where its own is 0.562, 73% of the
  column, `frames/a-tall-portrait/f00.png`): the width is not pulled back to the
  ~198px its ratio and the cap imply. A landscape wider than the column reserves
  768×352 where its own fit is 626×352 (`frames/a-landscape/f00.png` against the
  unreserved `frames/b5-landscape/f01.png`) — a 23% over-wide box with the wrong
  quotient, a size jump for a landscape too. Variant (a) differs from the drawn
  size for **every** picture the 22rem cap bites.
- The width of the bad box is `min(record width, media width)`: full column in the
  assistant shape (768), full band in a person's (576, `frames/ad-wide-portrait-user/f00.png`),
  full phone column at 390 (`frames/ad-wide-portrait-col390/f00.png`). On the
  human's column the picture is wider than the chat, which is why he reads it as
  "full width".
- Whether a frame is *painted* while the reservation holds is a race the bytes
  decide: with resident bytes the reservation can die inside the same frame and
  literally nothing flashes (`ad-wide-portrait-blob`, `ad-*-memcache`, whose only
  trace is the `insert` row `0i`). Whenever a frame *is* rendered while it holds,
  the box is the wrong one — and a frame with the bytes in hand *and* the
  reservation still on is ordinary, not exotic: the snippet below caught it live
  (`insert 0 … 100% FULL … natural=0x0` → `frame 1 … 100% FULL … natural=1125x2436`
  → `frame 2 … 21% quotient=0.462`), because the `load` event is a task and lands
  after that frame's paint.
- The mechanism is two caps that don't resolve through the ratio, so the fix
  belongs where those two numbers meet the ratio — the rule in `MediaBand.svelte`'s
  `<style>` (`.tile.one img`'s `max-width`/`max-height`) and/or the `width: <w>px`
  in `lib/sizes.js::reserve_style`, which is the specified width that switches
  Chromium onto the no-transfer path. (Firefox's resolution of the two together
  is the human's report, not measured here.)

## What was not tested

- **The live lane, and his record.** No request was sent to it (and no server was
  started anywhere: everything is `file://`). So two facts that decide the length
  of the flash are unmeasured: whether his picture's `HEAD` carries
  `x-media-width`/`-height` (that is what makes `reserve_style` non-empty on the
  tile's first paint) and how long his thumbnail fetch takes (that is how long the
  reservation lives).
- **Firefox.** Chromium only, per the brief. "Firefox resolves the two caps
  together" is the human's observation, not mine — the half of the hypothesis my
  numbers do support is that Chromium does **not** transfer the height clamp into
  the width on the reserved path, while it does on the intrinsic one.
- **The app itself.** `repro.html` copies `MediaBand.svelte`'s markup and its
  `<style>` block and `index.scss`'s column/band widths, but it is not the island:
  no parcel build ran, no transcript, no `$kinds$` store. The claim about the
  app's data flow (the reservation cannot be written onto an already-painted tile)
  is read off the source, not observed in the app.
- **Warm `file://`.** Chromium never disk-caches `file://` (every response line in
  this report is `fromDiskCache: false`, even on a second load), so "bytes already
  in cache" is modelled two ways instead: the bytes resident as a `blob:` (the
  decode still races the frame), and a second load in the same document. A real
  HTTP cache may behave like neither.
- **Everything but the one-picture tile.** The collage path (`.tile` / `.tile.top`,
  `width_style`) and video posters keep the same reservation rule and were not
  measured; the album tiles wear a ratio the sheet owns, which is a different
  question.

## The snippet for the real tile

Paste this in the dev lane's console **before** sending/opening the picture
(nothing else needed, no imports); it arms itself, starts logging the instant the
tile enters the DOM, and stops after 240 frames of it.

```js
(()=>{let n=0,seen=0;const read=()=>{const i=document.querySelector('.media .tile.one img'),m=document.querySelector('.media');if(!i)return null;const r=i.getBoundingClientRect(),c=getComputedStyle(i),mw=m?m.getBoundingClientRect().width:0;return r.width.toFixed(1)+'x'+r.height.toFixed(1)+' box of '+mw.toFixed(0)+' ('+(mw?(100*r.width/mw).toFixed(0):'0')+'%'+(mw&&r.width>=mw-0.5?' FULL':'')+') quotient='+(r.width/r.height).toFixed(3)+' css='+c.width+'/'+c.height+' aspect-ratio='+c.aspectRatio+' inline="'+(i.getAttribute('style')||'')+'" natural='+i.naturalWidth+'x'+i.naturalHeight+' complete='+i.complete};const say=(tag)=>{const s=read();if(s)console.log('#picbox',tag,n++,s)};const look=()=>{if(!seen&&document.querySelector('.media .tile.one img')){seen=1;say('insert')}return seen};new MutationObserver(look).observe(document.documentElement,{childList:1,subtree:1});const t=()=>{if(!look())return requestAnimationFrame(t);say('frame');if(n<240)requestAnimationFrame(t)};t();console.log('#picbox armed — the one-picture tile, every frame from its first paint')})()
```

It prints one line per frame: the frame index (`insert` = at insertion, before
the first layout flush; then the painted frames), the `getBoundingClientRect()`,
the media width and the `FULL` mark, the box quotient, the computed
`width`/`height`/`aspect-ratio`, the inline style, `naturalWidth×naturalHeight`
and `complete`. It is the same snippet that produced the three lines quoted in
the verdict — `t_snippet.mjs` runs it against `repro.html` over CDP and prints
the browser's console back. A copy is at `console_snippet.txt`.

## Every scenario at a glance

| scenario | media px | **PNG** rows that flash (fill the media, wrong quotient) | **paint** rows that flash | any wrong quotient (PNG / paint) | bytes released |
|---|---|---|---|---|---|
| a-wide-portrait | 768 | 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 / 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | 8 |
| a-tall-portrait | 768 | — | — | 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 / 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | 8 |
| a-landscape | 768 | 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 / 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | 8 |
| ad-wide-portrait | 768 | 0, 1, 2, 3, 4, 5, 6, 7 | 0, 1, 2, 3, 4, 5, 6, 7 | 0, 1, 2, 3, 4, 5, 6, 7 / 0, 1, 2, 3, 4, 5, 6, 7 | 8 |
| ad-tall-portrait | 768 | — | — | 0, 1, 2, 3, 4, 5, 6, 7 / 0, 1, 2, 3, 4, 5, 6, 7 | 8 |
| ad-wide-portrait-quick | 768 | 0 | 0 | 0 / 0 | 1 |
| ad-tall-portrait-quick | 768 | — | — | 0 / 0 | 1 |
| cold-wide-portrait | 768 | 3, 4, 5 | 3, 4, 5 | 3, 4, 5 / 3, 4, 5 | 6 |
| cold-tall-portrait | 768 | — | — | 3, 4, 5 / 3, 4, 5 | 6 |
| b1-wide-portrait | 768 | 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 / 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | 1 |
| b2-wide-portrait | 768 | 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 / 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | 1 |
| b5-wide-portrait | 768 | 5, 6, 7, 8, 9, 10, 11, 12, 13 | 5, 6, 7, 8, 9, 10, 11, 12, 13 | 5, 6, 7, 8, 9, 10, 11, 12, 13 / 5, 6, 7, 8, 9, 10, 11, 12, 13 | 1 |
| b1-tall-portrait | 768 | — | — | 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 / 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | 1 |
| b5-tall-portrait | 768 | — | — | 5, 6, 7, 8, 9, 10, 11, 12, 13 / 5, 6, 7, 8, 9, 10, 11, 12, 13 | 1 |
| b5-landscape | 768 | 5, 6, 7, 8, 9, 10, 11, 12, 13 | 5, 6, 7, 8, 9, 10, 11, 12, 13 | 5, 6, 7, 8, 9, 10, 11, 12, 13 / 5, 6, 7, 8, 9, 10, 11, 12, 13 | 1 |
| c-wide-portrait | 768 | — | — | — / — | 1 |
| c-tall-portrait | 768 | — | — | — / — | 1 |
| ad-wide-portrait-memcache | 768 | — | — | — / — | — |
| ad-tall-portrait-memcache | 768 | — | — | 0 / 0 | — |
| ad-wide-portrait-blob | 768 | — | — | — / — | — |
| ad-tall-portrait-blob | 768 | — | — | — / — | — |
| ad-wide-portrait-user | 576 | 0, 1, 2, 3, 4, 5, 6, 7 | 0, 1, 2, 3, 4, 5, 6, 7 | 0, 1, 2, 3, 4, 5, 6, 7 / 0, 1, 2, 3, 4, 5, 6, 7 | 8 |
| ad-wide-portrait-col390 | 390 | 0, 1, 2, 3, 4, 5, 6, 7 | 0, 1, 2, 3, 4, 5, 6, 7 | 0, 1, 2, 3, 4, 5, 6, 7 / 0, 1, 2, 3, 4, 5, 6, 7 | 8 |
| b5-wide-portrait-user | 576 | 5, 6, 7, 8, 9, 10, 11, 12, 13 | 5, 6, 7, 8, 9, 10, 11, 12, 13 | 5, 6, 7, 8, 9, 10, 11, 12, 13 / 5, 6, 7, 8, 9, 10, 11, 12, 13 | 1 |

## a-wide-portrait

`portrait-wide.png` 1125×2436 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 8 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0i |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  8 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |

PNGs: `frames/a-wide-portrait/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## a-tall-portrait

`portrait-tall.png` 562×1000 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 8 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0i |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  1 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  1p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  2 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  2p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  3 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  3p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  4 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  4p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  5 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  5p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  6 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  6p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  7 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  7p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  8 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  8p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  9 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  9p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 10 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 10p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 11 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 11p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 12 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 12p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 13 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 13p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |

PNGs: `frames/a-tall-portrait/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## a-landscape

`landscape.png` 1000×562 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 8 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  0i |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  0p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  1 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  1p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  2 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  2p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  3 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  3p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  4 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  4p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  5 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  5p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  6 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  6p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  7 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  7p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  8 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  8p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  9 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  9p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 10 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 10p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 11 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 11p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 12 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 12p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 13 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 13p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |

PNGs: `frames/a-landscape/` (f00…f13) · responses: [{"url":"landscape.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-wide-portrait

`portrait-wide.png` 1125×2436 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 8 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0i |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  8 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  8p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |

PNGs: `frames/ad-wide-portrait/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-tall-portrait

`portrait-tall.png` 562×1000 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 8 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0i |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  1 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  1p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  2 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  2p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  3 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  3p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  4 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  4p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  5 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  5p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  6 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  6p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  7 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  7p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  8 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  8p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  9 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  9p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 10 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 10p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 11 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 11p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 12 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 12p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 13 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 13p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |

PNGs: `frames/ad-tall-portrait/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-wide-portrait-quick

`portrait-wide.png` 1125×2436 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 1 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0i |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  1p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  2 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  2p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  3 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  3p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  4 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  4p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  5 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  5p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  6 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  6p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  7 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  7p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  8 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  8p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |

PNGs: `frames/ad-wide-portrait-quick/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-tall-portrait-quick

`portrait-tall.png` 562×1000 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 1 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0i |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  1 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  1p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  2 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  2p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  3 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  3p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  4 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  4p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  5 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  5p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  6 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  6p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  7 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  7p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  8 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  8p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  9 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  9p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 10 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 10p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 11 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 11p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 12 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 12p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 13 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 13p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |

PNGs: `frames/ad-tall-portrait-quick/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## cold-wide-portrait

`portrait-wide.png` 1125×2436 · mode=a n=1 · col=768 shape=assistant · inserted at frame 3 · bytes held, released at frame 6 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | true |
|  0p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | true |
|  1 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | true |
|  1p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | true |
|  2 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | true |
|  2p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | true |
|  3 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3i |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  6p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  7 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  7p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  8 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  8p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |

PNGs: `frames/cold-wide-portrait/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## cold-tall-portrait

`portrait-tall.png` 562×1000 · mode=a n=1 · col=768 shape=assistant · inserted at frame 3 · bytes held, released at frame 6 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | true |
|  0p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | true |
|  1 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | true |
|  1p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | true |
|  2 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | true |
|  2p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | true |
|  3 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  3i |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  3p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  4 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  4p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  5 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  5p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  6 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  6p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  7 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  7p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  8 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  8p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  9 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  9p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 10 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 10p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 11 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 11p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 12 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 12p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 13 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 13p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |

PNGs: `frames/cold-tall-portrait/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## b1-wide-portrait

`portrait-wide.png` 1125×2436 · mode=b n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 1 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0i |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  1 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  1p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  2 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  2p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  3 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  3p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  4 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  4p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  5 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  5p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |

PNGs: `frames/b1-wide-portrait/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## b2-wide-portrait

`portrait-wide.png` 1125×2436 · mode=b n=2 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 1 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0i |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  1 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  1p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  2 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  2p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  3 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  3p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  4 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  4p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  5 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  5p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |

PNGs: `frames/b2-wide-portrait/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## b5-wide-portrait

`portrait-wide.png` 1125×2436 · mode=b n=5 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 1 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0i |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  1 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  1p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  2 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  2p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  3 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  3p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  4 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  4p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  5 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  5p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13 \* |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13p |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |

PNGs: `frames/b5-wide-portrait/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## b1-tall-portrait

`portrait-tall.png` 562×1000 · mode=b n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 1 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0i |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  1 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  1p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  2 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  2p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  3 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  3p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  4 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  4p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  5 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  5p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  6 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  6p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  7 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  7p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  8 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  8p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  9 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  9p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 10 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 10p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 11 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 11p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 12 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 12p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 13 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 13p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |

PNGs: `frames/b1-tall-portrait/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## b5-tall-portrait

`portrait-tall.png` 562×1000 · mode=b n=5 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 1 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0i |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  1 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  1p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  2 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  2p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  3 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  3p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  4 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  4p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  5 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  5p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  6 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  6p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  7 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  7p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  8 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  8p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  9 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  9p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 10 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 10p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 11 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 11p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 12 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 12p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 13 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 13p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 562×1000 | true |

PNGs: `frames/b5-tall-portrait/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## b5-landscape

`landscape.png` 1000×562 · mode=b n=5 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 1 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0i |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  1 |   626.3× 352.0 | 0.815 | 1.779 | 1.779 | `—` | 1000×562 | true |
|  1p |   626.3× 352.0 | 0.815 | 1.779 | 1.779 | `—` | 1000×562 | true |
|  2 |   626.3× 352.0 | 0.815 | 1.779 | 1.779 | `—` | 1000×562 | true |
|  2p |   626.3× 352.0 | 0.815 | 1.779 | 1.779 | `—` | 1000×562 | true |
|  3 |   626.3× 352.0 | 0.815 | 1.779 | 1.779 | `—` | 1000×562 | true |
|  3p |   626.3× 352.0 | 0.815 | 1.779 | 1.779 | `—` | 1000×562 | true |
|  4 |   626.3× 352.0 | 0.815 | 1.779 | 1.779 | `—` | 1000×562 | true |
|  4p |   626.3× 352.0 | 0.815 | 1.779 | 1.779 | `—` | 1000×562 | true |
|  5 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  5p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  6 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  6p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  7 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  7p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  8 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  8p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  9 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  9p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 10 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 10p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 11 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 11p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 12 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 12p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 13 \* |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 13p |   768.0× 352.0 | 1.000 | 2.182 | 1.779 | `width: 1000px; aspect-ratio: auto 1000 / 562` | 1000×562 | true |

PNGs: `frames/b5-landscape/` (f00…f13) · responses: [{"url":"landscape.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## c-wide-portrait

`portrait-wide.png` 1125×2436 · mode=c n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 1 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0i |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  1 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  1p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  2 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  2p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  3 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  3p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  4 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  4p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  5 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  5p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  6 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  6p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  7 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  7p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  8 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  8p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |

PNGs: `frames/c-wide-portrait/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## c-tall-portrait

`portrait-tall.png` 562×1000 · mode=c n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 1 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0i |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  1 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  1p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  2 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  2p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  3 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  3p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  4 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  4p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  5 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  5p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  6 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  6p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  7 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  7p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  8 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  8p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  9 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  9p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 10 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 10p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 11 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 11p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 12 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 12p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 13 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 13p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |

PNGs: `frames/c-tall-portrait/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-wide-portrait-memcache

`portrait-wide.png` 1125×2436 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes not held · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  0i |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  1 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  1p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  2 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  2p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  3 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  3p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  4 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  4p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  5 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  5p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  6 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  6p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  7 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  7p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  8 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  8p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |

PNGs: `frames/ad-wide-portrait-memcache/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false},{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-tall-portrait-memcache

`portrait-tall.png` 562×1000 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes not held · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 ~ |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0i |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0p |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  1 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  1p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  2 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  2p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  3 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  3p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  4 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  4p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  5 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  5p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  6 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  6p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  7 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  7p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  8 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  8p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  9 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  9p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 10 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 10p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 11 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 11p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 12 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 12p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 13 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 13p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |

PNGs: `frames/ad-tall-portrait-memcache/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false},{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-wide-portrait-blob

`portrait-wide.png` 1125×2436 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes resident (blob:) · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  0i |   768.0× 352.0 | 1.000 | 2.182 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  1 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  1p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  2 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  2p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  3 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  3p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  4 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  4p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  5 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  5p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  6 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  6p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  7 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  7p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  8 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  8p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |

PNGs: `frames/ad-wide-portrait-blob/` (f00…f13) · responses: [{"url":"blob:","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-tall-portrait-blob

`portrait-tall.png` 562×1000 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes resident (blob:) · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  0i |   562.0× 352.0 | 0.732 | 1.597 | 0.562 | `width: 562px; aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  1 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  1p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  2 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  2p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  3 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  3p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  4 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  4p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  5 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  5p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  6 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  6p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  7 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  7p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  8 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  8p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  9 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
|  9p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 10 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 10p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 11 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 11p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 12 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 12p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 13 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |
| 13p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `—` | 562×1000 | true |

PNGs: `frames/ad-tall-portrait-blob/` (f00…f13) · responses: [{"url":"blob:","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-wide-portrait-user

`portrait-wide.png` 1125×2436 · mode=a n=1 · col=768 shape=user · inserted at frame 0 · bytes held, released at frame 8 · media 576px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0i |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  8 |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  8p |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9 |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9p |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10 |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10p |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11 |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11p |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12 |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12p |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13 |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13p |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |

PNGs: `frames/ad-wide-portrait-user/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-wide-portrait-col390

`portrait-wide.png` 1125×2436 · mode=a n=1 · col=390 shape=assistant · inserted at frame 0 · bytes held, released at frame 8 · media 390px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 \* |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0i |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0p |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1 \* |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1p |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2 \* |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2p |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3 \* |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3p |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4 \* |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4p |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5 \* |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5p |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6 \* |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6p |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7 \* |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7p |   390.0× 352.0 | 1.000 | 1.108 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  8 |   162.5× 351.9 | 0.417 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  8p |   162.5× 351.9 | 0.417 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9 |   162.5× 351.9 | 0.417 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  9p |   162.5× 351.9 | 0.417 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10 |   162.5× 351.9 | 0.417 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 10p |   162.5× 351.9 | 0.417 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11 |   162.5× 351.9 | 0.417 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 11p |   162.5× 351.9 | 0.417 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12 |   162.5× 351.9 | 0.417 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 12p |   162.5× 351.9 | 0.417 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13 |   162.5× 351.9 | 0.417 | 0.462 | 0.462 | `—` | 1125×2436 | true |
| 13p |   162.5× 351.9 | 0.417 | 0.462 | 0.462 | `—` | 1125×2436 | true |

PNGs: `frames/ad-wide-portrait-col390/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## b5-wide-portrait-user

`portrait-wide.png` 1125×2436 · mode=b n=5 · col=768 shape=user · inserted at frame 0 · bytes held, released at frame 1 · media 576px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0i |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  1 |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  1p |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  2 |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  2p |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  3 |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  3p |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  4 |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  4p |   162.5× 351.9 | 0.282 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  5 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  5p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13 \* |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13p |   576.0× 352.0 | 1.000 | 1.636 | 0.462 | `width: 1125px; aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |

PNGs: `frames/b5-wide-portrait-user/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]
