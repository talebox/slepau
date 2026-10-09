# Decisions

Evidence behind a cell: what the test is for, and the revert that makes it red.
One dated entry per change that adds or moves a cell.

## 2026-10-09 — mush/426: the mark rule lives in Rust (the other road)

The producer of a notification's `{face, mark, tint}` moves from the webview
(FNV-1a + `mark_of`/`hue_of` handed over the bridge, cached beside `push.json`,
read by a cold wake) to one pure module, `app/src-tauri/src/marks.rs`, that
mirrors `web/common/utils/identity.js` and folds the hue to sRGB itself.
`notify.rs` fills a line's mark from `marks::of(name)`; nothing crosses the
bridge and there is no cache. The Android half is unchanged but for the two
build-found fixes from `mush/422` (`2d462e06`) — the gear's ring as a `Path`,
the wave's `Paint.Cap.ROUND`.

**The pin.** `web/common/utils/marks.fixture.json` holds, per name, the hash,
mark and hue `identity.js` produced and the `#rrggbb` a real Chromium fold of
`oklch(0.72 0.16 <hue>)` gave (`node web/common/utils/marks_fixture.mjs`
regenerates it). A JS cell reads it and asserts the web rule still produces
those marks and hues; a Rust cell `include_str!`s the same file and asserts the
module produces all four. The pair is red if either rule moves alone.

New cells, and what turns each red:

- `marks::tests::the_rule_reproduces_the_fixtures_own_names` (Rust) — every
  fixture name's hash, mark, hue and browser rgb. **Revert:** hash UTF-8 bytes
  (`name.as_bytes()`) instead of UTF-16 code units → the non-ASCII names fail;
  spell `hue_of` as `h % 360` → many hues fail; fold the wrong `--paint-l` →
  every rgb fails.
- `marks::tests::a_non_bmp_name_hashes_as_utf16` (Rust) — `"🌊 Sea shanties"`
  is (3, 75) by the web's UTF-16 spelling and (0, 188) by a byte-walking one.
  **Revert:** walk `as_bytes` → the first pair is (0, 188), red.
- `marks::tests::every_name_that_names_somebody_wears_a_mark` (Rust) —
  `of(name)` is `Some` for every name and `None` for the empty one. **Revert:**
  return `None` for a non-empty name → red.
- `marks::tests::the_shades_lightness_is_the_csss_dark_value` (Rust) — reads
  `water.css` and refuses a `TINT_L` that is not the dark blocks' value.
  **Revert:** set `TINT_L = 0.55` (the light block) → red; move the CSS dark
  value without moving the constant → red.
- `marks::tests::the_mark_is_one_of_four_and_the_hue_is_on_the_wheel` (Rust) —
  every hue is out of her band and every box hue inside it. **Revert:** drop
  the `% 280` fold for `h % 360` → `milo`'s 101 becomes 261, in her band, red.
- `notify::tests::only_a_line_that_names_nobody_keeps_the_bundled_disc` (Rust)
  — `worn_by(None, marks::of("anna"))` has a mark, a picture outranks it, and
  `worn_by(None, marks::of(""))` has none. **Revert:** give the empty `who` a
  mark (or drop the empty-name guard in `of`) → red.
- `notify::tests::a_picture_outranks_a_mark` (Rust, renamed from
  `…a_cached_mark`; body now composes `worn_by` with `marks::of`) — the three
  states. **Revert:** let a mark stand beside a face → red.
- `web/common/utils/marks.test.js` (JS, three cells) — the fixture's hash, mark
  and hue come out of `identity.js`, every rgb is `#rrggbb`, and the spread
  really holds non-ASCII and non-BMP names. **Revert:** change `fnv1a`,
  `mark_of` or `hue_of` in `identity.js` → red, naming the stale file.

Deleted, with the road they belonged to: the `marks` Tauri command
(`commands.rs`), its `invoke` entry (`app/src/bridge.js`), the `TaleboxBridge.
marks` seam and `hand_marks`/`make_marks_sender`/`marks_of` (`stores/bridge.ts`
and its five cells), the roster call (`apps/tavla/store/room.js`), the
`marks.json` read/write and `Cache` (`marks.rs`), the cold read in `wake.rs`,
and `tint_of`/`hex_of` with the engine probe and their three cells
(`identity.js`/`identity.test.js`) — dead once nothing hands a hue over.

Not this road, and said so: Chromium's own oklch→sRGB fold and the standard
CSS Color 4 pipeline agree byte for byte except where the true 8-bit value sits
astride a rounding boundary — 10 of 360 hues (58, 66, 141, 198, 222, 233, 272,
279, 286, 350) differ by one step. No fixture name lands on one; a name that
did would make the Rust rgb cell red, which is the honest report, not a fudge.
