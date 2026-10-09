# picbox — the fix, before and after

The same rig as `report.md` (`probe.mjs` over CDP, `file://`, bytes held by
`Fetch.requestPaused`), re-run with the **fixed reservation**
(`lib/sizes.js::reserve_style(size, cap)`, the tile's cap `22rem` carried back
through the ratio). Frames: `fix-frames/<scenario>/f00…f13.png`.

- **before** = `width: <w>px; aspect-ratio: auto <w> / <h>` (today).
- **after** = `width: min(<w>px, calc(22rem * <w> / <h>)); aspect-ratio: auto <w> / <h>`.

`f00` is the tile's very first paint (the bytes still 0×0); `settled` is the
box the bytes fit into. `wrong frames` lists every frame that did not already
wear the settled box — the flash.

| scenario | f00 before | f00 after | settled | wrong before | wrong after |
|---|---|---|---|---|---|
| a-wide-portrait | 768.0×352.0 nat=0×0 | 162.6×351.9 nat=0×0 | 162.6×351.9 nat=1125x2436 | 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | — |
| a-tall-portrait | 562.0×352.0 nat=0×0 | 197.8×352.0 nat=0×0 | 197.8×352.0 nat=562x1000 | 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | — |
| a-landscape | 768.0×352.0 nat=0×0 | 626.3×352.0 nat=0×0 | 626.3×352.0 nat=1000x562 | 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | — |
| ad-wide-portrait | 768.0×352.0 nat=0×0 | 162.6×351.9 nat=0×0 | 162.5×351.9 nat=1125x2436 | 0, 1, 2, 3, 4, 5, 6, 7 | — |
| ad-tall-portrait | 562.0×352.0 nat=0×0 | 197.8×352.0 nat=0×0 | 197.8×352.0 nat=562x1000 | 0, 1, 2, 3, 4, 5, 6, 7 | — |
| ad-wide-portrait-quick | 768.0×352.0 nat=0×0 | 162.6×351.9 nat=0×0 | 162.5×351.9 nat=1125x2436 | 0 | — |
| ad-tall-portrait-quick | 562.0×352.0 nat=0×0 | 197.8×352.0 nat=0×0 | 197.8×352.0 nat=562x1000 | 0 | — |
| cold-wide-portrait | 768.0×352.0 nat=0×0 | 162.6×351.9 nat=0×0 | 162.5×351.9 nat=1125x2436 | 3, 4, 5 | — |
| cold-tall-portrait | 562.0×352.0 nat=0×0 | 197.8×352.0 nat=0×0 | 197.8×352.0 nat=562x1000 | 3, 4, 5 | — |
| b1-wide-portrait | 768.0×352.0 nat=1125×2436 | 162.6×351.9 nat=1125×2436 | 162.6×351.9 nat=1125x2436 | 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | — |
| b2-wide-portrait | 162.5×351.9 nat=1125×2436 | 162.5×351.9 nat=1125×2436 | 162.6×351.9 nat=1125x2436 | 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | — |
| b5-wide-portrait | 162.5×351.9 nat=1125×2436 | 162.5×351.9 nat=1125×2436 | 162.6×351.9 nat=1125x2436 | 5, 6, 7, 8, 9, 10, 11, 12, 13 | — |
| b1-tall-portrait | 562.0×352.0 nat=562×1000 | 197.8×352.0 nat=562×1000 | 197.8×352.0 nat=562x1000 | 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13 | — |
| b5-tall-portrait | 197.8×352.0 nat=562×1000 | 197.8×352.0 nat=562×1000 | 197.8×352.0 nat=562x1000 | 5, 6, 7, 8, 9, 10, 11, 12, 13 | — |
| b5-landscape | 626.3×352.0 nat=1000×562 | 626.3×352.0 nat=1000×562 | 626.3×352.0 nat=1000x562 | 5, 6, 7, 8, 9, 10, 11, 12, 13 | — |
| c-wide-portrait | 162.5×351.9 nat=1125×2436 | 162.5×351.9 nat=1125×2436 | 162.5×351.9 nat=1125x2436 | — | — |
| c-tall-portrait | 197.8×352.0 nat=562×1000 | 197.8×352.0 nat=562×1000 | 197.8×352.0 nat=562x1000 | — | — |
| ad-wide-portrait-memcache | 162.5×351.9 nat=1125×2436 | 162.5×351.9 nat=1125×2436 | 162.5×351.9 nat=1125x2436 | — | — |
| ad-tall-portrait-memcache | 562.0×352.0 nat=0×0 | 197.8×352.0 nat=562×1000 | 197.8×352.0 nat=562x1000 | 0 | — |
| ad-wide-portrait-blob | 162.5×351.9 nat=1125×2436 | 162.6×351.9 nat=0×0 | 162.5×351.9 nat=1125x2436 | — | — |
| ad-tall-portrait-blob | 197.8×352.0 nat=562×1000 | 197.8×352.0 nat=0×0 | 197.8×352.0 nat=562x1000 | — | — |
| ad-wide-portrait-user | 576.0×352.0 nat=0×0 | 162.6×351.9 nat=0×0 | 162.5×351.9 nat=1125x2436 | 0, 1, 2, 3, 4, 5, 6, 7 | — |
| ad-wide-portrait-col390 | 390.0×352.0 nat=0×0 | 162.6×351.9 nat=0×0 | 162.5×351.9 nat=1125x2436 | 0, 1, 2, 3, 4, 5, 6, 7 | — |
| b5-wide-portrait-user | 162.5×351.9 nat=1125×2436 | 162.5×351.9 nat=1125×2436 | 162.6×351.9 nat=1125x2436 | 5, 6, 7, 8, 9, 10, 11, 12, 13 | — |

## Why this arm, and not the two the brief guessed

Measured in the same Chromium (`arms_hold.mjs`, bytes held open by `Fetch`):

- **attributes-only** (`width`/`height` attributes, the app's
  `width: auto; height: auto` untouched): reserves **0×0** — the attributes
  are only presentational hints, and the `auto` declarations override them
  (`attrs-cls`/`attrs-bare`, where the sheet does *not* override, are the same
  independent-clamp box as today).
- **ratio-only** (`aspect-ratio: auto w / h`): also **0×0** — a replaced
  element with no intrinsic size and no definite dimension has no box.
- **today's width+ratio**: the wrong box (`768×352` for 1125×2436).
- **`min(<w>px, calc(<cap> * <w> / <h>))`**: the fitted box in every shape —
  portrait, tall, landscape, ultra-wide panorama (3000×562 → 768×143.9), the
  390 px column and the 576 px band.

A definite *height* also fits the portraits (`h-ratio`), but not a picture
wider than the column at the phone width (1000×562 at 390 px: `390×352`
against the fitted `390×219.2`) — so the width, with the cap carried back,
is the rule.

## Firefox

Not tested here (Chromium over CDP only), as before. The owner's hand test
found Firefox already correct: it transfers the `max-height` clamp into the
width on the specified-size path. The new rule does not rely on that — it
states the fitted width as a `min()`/`calc()` and Firefox computes the same
`162.6px` — so it should be unchanged there, and correct for the same reason.

## The rig's own limit

`repro_fix.html` copies `MediaBand.svelte`'s markup and `<style>` and
`index.scss`'s column/band widths but is not the island (the report says the
same). Its `shape=user` band is a block at `max-width: 75%`, so the dashed
`.media` outline stays 576 px there while the *tile* goes to 162.6 px; in the
app the band is a shrink-to-fit flex item and shrinks with the tile. The
per-frame tables above read the `<img>`'s own box, which is what moves.
