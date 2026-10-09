# picbox — the one-picture tile, frame by frame

Chromium headless over CDP, `file://` only, no server. Each row is one moment of
one animation frame of one scenario: the mutation of that frame, one rAF, a
task turn — and the PNG beside it is that same state (the PNG is
`fix-frames/<scenario>/f<NN>.png`).

- `mode a` = the fixed `reserve_style` (`width: min(<w>px, calc(22rem * <w> / <h>));
  aspect-ratio: auto <w> / <h>`), the tile's own height cap carried back through
  the ratio — in the markup from the first paint; `mode b` = written `n` frames later;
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

## Every scenario at a glance

| scenario | media px | **PNG** rows that flash (fill the media, wrong quotient) | **paint** rows that flash | any wrong quotient (PNG / paint) | bytes released |
|---|---|---|---|---|---|
| a-wide-portrait | 768 | — | — | — / — | 8 |
| a-tall-portrait | 768 | — | — | — / — | 8 |
| a-landscape | 768 | — | — | — / — | 8 |
| ad-wide-portrait | 768 | — | — | — / — | 8 |
| ad-tall-portrait | 768 | — | — | — / — | 8 |
| ad-wide-portrait-quick | 768 | — | — | — / — | 1 |
| ad-tall-portrait-quick | 768 | — | — | — / — | 1 |
| cold-wide-portrait | 768 | — | — | — / — | 6 |
| cold-tall-portrait | 768 | — | — | — / — | 6 |
| b1-wide-portrait | 768 | — | — | — / — | 1 |
| b2-wide-portrait | 768 | — | — | — / — | 1 |
| b5-wide-portrait | 768 | — | — | — / — | 1 |
| b1-tall-portrait | 768 | — | — | — / — | 1 |
| b5-tall-portrait | 768 | — | — | — / — | 1 |
| b5-landscape | 768 | — | — | — / — | 1 |
| c-wide-portrait | 768 | — | — | — / — | 1 |
| c-tall-portrait | 768 | — | — | — / — | 1 |
| ad-wide-portrait-memcache | 768 | — | — | — / — | — |
| ad-tall-portrait-memcache | 768 | — | — | — / — | — |
| ad-wide-portrait-blob | 768 | — | — | — / — | — |
| ad-tall-portrait-blob | 768 | — | — | — / — | — |
| ad-wide-portrait-user | 576 | — | — | — / — | 8 |
| ad-wide-portrait-col390 | 390 | — | — | — / — | 8 |
| b5-wide-portrait-user | 576 | — | — | — / — | 1 |

## a-wide-portrait

`portrait-wide.png` 1125×2436 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 8 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0i |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  8 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |

PNGs: `fix-frames/a-wide-portrait/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## a-tall-portrait

`portrait-tall.png` 562×1000 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 8 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0i |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  1 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  1p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  2 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  2p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  3 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  3p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  4 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  4p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  5 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  5p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  6 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  6p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  7 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  7p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  8 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  8p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  9 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  9p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 10 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 10p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 11 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 11p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 12 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 12p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 13 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 13p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |

PNGs: `fix-frames/a-tall-portrait/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## a-landscape

`landscape.png` 1000×562 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 8 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  0i |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  0p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  1 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  1p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  2 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  2p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  3 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  3p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  4 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  4p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  5 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  5p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  6 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  6p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  7 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  7p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 0×0 | false |
|  8 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  8p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  9 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  9p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 10 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 10p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 11 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 11p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 12 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 12p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 13 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 13p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |

PNGs: `fix-frames/a-landscape/` (f00…f13) · responses: [{"url":"landscape.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-wide-portrait

`portrait-wide.png` 1125×2436 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 8 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0i |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  8 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  8p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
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

PNGs: `fix-frames/ad-wide-portrait/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-tall-portrait

`portrait-tall.png` 562×1000 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 8 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0i |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  1 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  1p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  2 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  2p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  3 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  3p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  4 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  4p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  5 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  5p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  6 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  6p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  7 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  7p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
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

PNGs: `fix-frames/ad-tall-portrait/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-wide-portrait-quick

`portrait-wide.png` 1125×2436 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 1 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0i |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  1p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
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

PNGs: `fix-frames/ad-wide-portrait-quick/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-tall-portrait-quick

`portrait-tall.png` 562×1000 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 1 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0i |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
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

PNGs: `fix-frames/ad-tall-portrait-quick/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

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
|  3 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3i |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  6p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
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

PNGs: `fix-frames/cold-wide-portrait/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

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
|  3 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  3i |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  3p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  4 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  4p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  5 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  5p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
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

PNGs: `fix-frames/cold-tall-portrait/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## b1-wide-portrait

`portrait-wide.png` 1125×2436 · mode=b n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 1 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0i |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  1 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  1p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  2 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  2p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  3 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  3p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  4 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  4p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  5 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  5p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |

PNGs: `fix-frames/b1-wide-portrait/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## b2-wide-portrait

`portrait-wide.png` 1125×2436 · mode=b n=2 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 1 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0i |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  1 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  1p |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  2 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  2p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  3 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  3p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  4 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  4p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  5 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  5p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |

PNGs: `fix-frames/b2-wide-portrait/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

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
|  5 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  5p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |

PNGs: `fix-frames/b5-wide-portrait/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## b1-tall-portrait

`portrait-tall.png` 562×1000 · mode=b n=1 · col=768 shape=assistant · inserted at frame 0 · bytes held, released at frame 1 · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0i |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  0p |     0.0×   0.0 | 0.000 | — | — | `—` | 0×0 | false |
|  1 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  1p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  2 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  2p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  3 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  3p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  4 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  4p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  5 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  5p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  6 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  6p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  7 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  7p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  8 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  8p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  9 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  9p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 10 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 10p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 11 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 11p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 12 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 12p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 13 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 13p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |

PNGs: `fix-frames/b1-tall-portrait/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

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
|  5 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  5p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  6 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  6p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  7 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  7p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  8 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  8p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  9 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  9p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 10 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 10p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 11 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 11p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 12 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 12p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 13 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
| 13p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |

PNGs: `fix-frames/b5-tall-portrait/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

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
|  5 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  5p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  6 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  6p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  7 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  7p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  8 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  8p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  9 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
|  9p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 10 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 10p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 11 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 11p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 12 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 12p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 13 |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |
| 13p |   626.3× 352.0 | 0.816 | 1.779 | 1.779 | `width: min(1000px, calc(22rem * 1000 / 562)); aspect-ratio: auto 1000 / 562` | 1000×562 | true |

PNGs: `fix-frames/b5-landscape/` (f00…f13) · responses: [{"url":"landscape.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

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

PNGs: `fix-frames/c-wide-portrait/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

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

PNGs: `fix-frames/c-tall-portrait/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-wide-portrait-memcache

`portrait-wide.png` 1125×2436 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes not held · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   162.5× 351.9 | 0.212 | 0.462 | 0.462 | `—` | 1125×2436 | true |
|  0i |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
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

PNGs: `fix-frames/ad-wide-portrait-memcache/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false},{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-tall-portrait-memcache

`portrait-tall.png` 562×1000 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes not held · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 562×1000 | true |
|  0i |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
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

PNGs: `fix-frames/ad-tall-portrait-memcache/` (f00…f13) · responses: [{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false},{"url":"portrait-tall.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-wide-portrait-blob

`portrait-wide.png` 1125×2436 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes resident (blob:) · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0i |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0p |   162.6× 351.9 | 0.212 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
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

PNGs: `fix-frames/ad-wide-portrait-blob/` (f00…f13) · responses: [{"url":"blob:","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-tall-portrait-blob

`portrait-tall.png` 562×1000 · mode=a n=1 · col=768 shape=assistant · inserted at frame 0 · bytes resident (blob:) · media 768px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0i |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
|  0p |   197.8× 352.0 | 0.258 | 0.562 | 0.562 | `width: min(562px, calc(22rem * 562 / 1000)); aspect-ratio: auto 562 / 1000` | 0×0 | false |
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

PNGs: `fix-frames/ad-tall-portrait-blob/` (f00…f13) · responses: [{"url":"blob:","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-wide-portrait-user

`portrait-wide.png` 1125×2436 · mode=a n=1 · col=768 shape=user · inserted at frame 0 · bytes held, released at frame 8 · media 576px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0i |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  8 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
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

PNGs: `fix-frames/ad-wide-portrait-user/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

## ad-wide-portrait-col390

`portrait-wide.png` 1125×2436 · mode=a n=1 · col=390 shape=assistant · inserted at frame 0 · bytes held, released at frame 8 · media 390px

| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |
|---|---|---|---|---|---|---|---|
|  0 |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0i |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  0p |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1 |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  1p |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2 |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  2p |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3 |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  3p |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4 |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  4p |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5 |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  5p |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6 |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  6p |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7 |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
|  7p |   162.6× 351.9 | 0.417 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 0×0 | false |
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

PNGs: `fix-frames/ad-wide-portrait-col390/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]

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
|  5 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  5p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  6p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  7p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  8p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
|  9p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 10p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 11p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 12p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13 |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |
| 13p |   162.6× 351.9 | 0.282 | 0.462 | 0.462 | `width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436` | 1125×2436 | true |

PNGs: `fix-frames/b5-wide-portrait-user/` (f00…f13) · responses: [{"url":"portrait-wide.png","status":200,"mime":"image/png","fromDiskCache":false,"fromMemoryCache":false}]
