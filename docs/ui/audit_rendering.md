# The rendering audit — type, spacing, glyphs and overflow, measured

> **Status: report 2026-09-22**, measured at `87cf49bb` in the `mush/38` fork.
> **Docs only** — no CSS, no component changed. It exists because the owner
> looked at kurji's room and said, in substance: *"you shouldn't JUST be
> seeing the text but the glyphs and how things are rendered — there's gaps,
> the `clear` is cut off, the flat/tree isn't aligned right"* and *"the
> builder needs another display on smaller screens, it's already really
> compact as it is."* Those are symptoms of one rendering system; this doc
> counts it.

**Method.** Every `<style>` block under `web/` (122 of 160 `.svelte` files),
the 13 per-app `.scss` sheets (2,342 lines: `web/apps/*/*.scss` plus
`web/common/optics/styles/home.scss`),
`web/common/optics/styles/{water,index,preload}.css`,
`web/common/optics/fonts/{fonts,emoji}.css`, `web/apps/chunk/comps/Chunk.css`
— ~14,400 CSS lines, ≈2,284 rules — parsed with python; a "count" below is a
**declaration**, not a rule. Component `<style>` blocks hold half; the rest is
two shared sheets (`water.css` 1,895, `index.css` 356) and the per-app scss. The
root is itself fluid: `html { font-size: min(15px + 0.25vw, 19px) }`
(`web/common/optics/styles/index.css:77`) — 15.9px@360, 18.2px@1280,
19px@1920+. px figures below are computed from the CSS at those roots, not
sampled from a screen. Kurji's chrome is being edited by other children
right now; where this audit names it, it names the mechanism, not the fix.

## 1. The five-line answer

1. **There is no type scale.** 39 distinct `font-size` values over 303 declarations (scss counted); the top three (`0.85em` ×79, `0.8em` ×36, `0.9em` ×35) are 50% of uses and all three mean "small"; 193 sit below 1em. No heading below `h1` has a size — `h2`–`h6` inherit 1em (`web/common/optics/styles/water.css:444`, `:449`) — so hierarchy is bold and margins alone.
2. **There is no space scale.** 57 distinct `gap` values, 158 `padding`, 61 `margin`, 39 `border-radius`; the top three cover only 32% / 22% / 61% (and the 61% is `margin: 0`). Values are `em`, so they compound: `Chip.svelte:86` 0.85em → `Chip.svelte:165` 0.8em = 0.68em ≈ 10.8px on a phone.
3. **Baselines are aligned by accident.** 189 `align-items` declarations (145 `center`, 23 `baseline`, 12 `stretch`) against **43** `line-height` declarations for 303 sizes — only 14% of size changes carry their own leading, so the rest ride water.css's inherited 1.4 — and of 58 mixed word+glyph+control rows, 41 carry two or more font sizes. The tabs row alone mixes five control heights (≈46.4 / 46.7 / 44.1 / 36.3 / 30px at the 15.9px phone root) married by `stretch` plus per-child `center` (`web/apps/kurji/Tabs.svelte:144-172`).
4. **The element layer leaks layout into every component.** `button { margin-right: 6px; margin-bottom: 6px; padding: 10px 30px }` (`web/common/optics/styles/water.css:700-709`, `:793-800`); 15 component rules set a button's `padding` and never reset `margin` (`.seg button` `Field.svelte:289`, `.lens` `Tabs.svelte:156`, `.quiet` `Rail.svelte:936`, `.close` `Search.svelte:336`, 11 more). That is the "gaps", and it is the offset inside the flat/tree capsule.
5. **Overflow is guarded row by row, and the unguarded rows are the builder's.** A rule-level sweep found 227 horizontal rows: 86 wrap, 38 ellipsize, 33 push off-screen, 19 clip, 7 scroll, 6 overlap — and **90 with no guard on the row or its children** (96 `white-space`, 85 `nowrap`; 48 `text-overflow`; 102 `overflow: hidden`, only one of those in `water.css`). The rows that cut are the fixed-height rails — `Rail.svelte:401` `.hrow.modes` (the `clear`), `Rail.svelte:911` `.line`, `Tabs.svelte:144` `.nav-row`.

## 2. The inventory

### 2.1 The surface

| layer | files | CSS lines | rules |
|---|---|---|---|
| `water.css` (element layer) | 1 | 1,895 | ~310, incl. 86 `@media` |
| `index.css` (utility layer) | 1 | 356 | ~56 |
| fonts (`fonts.css` + generated `emoji.css`) | 2 | 110 | 13 `@font-face` |
| per-app `.scss` (auth, chunk, emojis, login, samn, talebox, tavla, vreji, zarci, optics) | 13 | 2,342 | ~353 |
| island `<style>` blocks | 122 of 160 `.svelte` | 9,615 | ~1,400 |

Per island (`font-size` distinct / declarations): kurji 20/85 with 57
distinct `padding` values; tavla 17/52; auth 8/51; play 10/30; chunk 8/26;
vreji 5/13; talebox 5/10; **samn and emojis declare no font-size at all**.

### 2.2 Type

| property | distinct | declarations | top three | 50% of uses at |
|---|---|---|---|---|
| `font-size` | 39 | 303 | 0.85em 26%, 0.8em 12%, 0.9em 12% = 50% | 3 values |
| `font-weight` | 7 | 91 | bold 43, 600 25, normal 16 | 2 |
| `line-height` | 15 | **43** | 1 ×13, 1.4 ×4, 1.6 ×4 | 4 |
| `letter-spacing` | 7 | 12 | 0.04em ×4, 0.05em ×2, 0.02em ×2 | — |

Units: 232 `em`, 52 `rem`, 6 `px` (9px `Field.svelte:352`, 11px
`Bar.svelte:81`, 12px `Field.svelte:423`), 11 `inherit`. 193 declarations
are below 1em, 39 at ≥1.2em. OpenSans is a 300–800 variable font
(`web/common/optics/fonts/fonts.css:13`), so `bold` is a real axis.

### 2.3 Space

| property | distinct | declarations | top three | 50% at |
|---|---|---|---|---|
| `gap` (+row/column) | 57 | 260 | 0.5em, 0.6em, 0.4em = 32% | 6 |
| `padding` | 158 | 321 | 0, 10px, 1em = 22% | 22 |
| `margin` | 61 | 250 | 61% is `margin: 0` | 1 |
| `border-radius` | 39 | 243 | 6px, 3px, 8px = 37% | 5 |

Pill radii are said four ways (`999px` ×15, `99px` ×14, `50%` ×16,
`9999px` ×2). The one
height token is `--button-icon-size: 64px` (`index.css:73`) — six files build
a 64px floating column from it, on phones too.

### 2.4 Alignment in mixed rows (word + glyph + control)

| mechanism | declarations | where |
|---|---|---|
| `align-items: center` | 145 | `index.css:224` `.fac` and most rows |
| `align-items: baseline` | 23 | play/Strips, `Albums.svelte:242` |
| `align-items: stretch` | 12 | `Tabs.svelte:146`, `:173`; `Chip.svelte:86` |
| `vertical-align` | 9 | `water.css:922/926`; zarci `10%/40%` |
| explicit control height | 177 `height` declarations, 78 distinct | `.gin{1.4em}`, `.line{1.5em}`, `.modes{2em}` |

The row-level sweep found **58** rows mixing a word, a glyph and an interactive item: 44 align by `center`, 7 by `stretch`, 6 by baseline, 4 by an explicit equal box, 4 by a magic offset (`align-self`, negative margins). **23 put a fixed-px svg/emoji beside fluid text**, and 41 of the 58 mix two or more font sizes. `Chip.svelte:131` documents the trap: an `overflow: hidden` child has no baseline, so the count "sat on the pill's floor" until the row switched to `center`. Nothing inherits an alignment rule; every mixed row is level because someone chose its `align-items`.

### 2.5 Overflow guards

`white-space` has 96 declarations, 85 of them `nowrap` (play/Strips 12,
`Rail.svelte` 7, `Chip.svelte` 5); `overflow: hidden` 102 — only 1 in
`water.css`, so clipping is chosen per component (play/Strips 16,
`Rail.svelte` 11, `Chip.svelte` 5) — `overflow-y: auto` 21, `overflow-x:
auto` 11, `text-overflow: ellipsis` 48 in eight areas (kurji 20, play 10,
tavla 7, auth 4, vreji 3, talebox 2, chunk 1, comps 1), `flex-wrap: wrap`
42. One rule states `text-overflow` with neither `nowrap` nor `overflow`
(`Details.svelte:347` `.name`, an `<input>` — a spec no-op). 29 rules state
`nowrap` with no `overflow` of their own: they can neither ellipsize nor
scroll, so a neighbour moves or clips.

### 2.6 Rows that clip — the `clear` class

A rule-level sweep of every 2+-child horizontal row in `web/` (227 rows)
found 19 that clip by `overflow: hidden` with no ellipsis, 33 that push a
child off-screen, and 6 that overlap; the `clear` is one of the 33.

| row | file:line | contents | guards | when space runs out | breaks below |
|---|---|---|---|---|---|
| `.hrow.modes` (the `clear`) | `Rail.svelte:401`; rules `:870-878`, `:927`, `:936`, `:1013` | seg(Recent·Closest) + `<select .shape>` + `.grow` + `clear` | `overflow:hidden`; nothing is `flex-shrink:0`; `<select>` has no `min-width` | last item sliced at the row's edge — **the owner's `clear`** | needs ≈362px at 1280 (seg≈130 + select≈151 + clear≈48 + gaps 27 + leaked margins 6) in a rail of `clamp(18.5em,23vw,21em)`≈333px — over budget at every width above 896px |
| `.line` (sentence, count) | `Rail.svelte:911` | one nowrap line, 0.85em | `height:1.5em`, ellipsis | ellipsized to one line | rail < ~330px: sentence halves |
| `.nav-row` + `.tools` | `Tabs.svelte:144`, `:234` | `Library ✎ +` · `Biggest 🔍 Albums Attic ⋯` | `.tabs{overflow-x:auto}`; `.tools` no `flex-shrink:0`/`min-width:0` | tools cannot shrink → row exceeds toolbar; `.main` (`Room.svelte:1074`, `overflow:auto`) scrolls sideways, `⋯` leaves the screen | ≈344px floor + any saved-view name, i.e. a 360px phone |
| `.head` (notes + Flat/Tree) | `Field.svelte:266`, `:272`, `:289` | 1–3 notes + `.seg` | `.note` ellipsis; `.seg flex-shrink:0` | notes ellipsize first, toggle keeps width | field < ~420px |
| `.cells` grid / tree | `Field.svelte:304-311`; `tree.js:144-146` | 34/40/46px cells, `cols=max(6,floor(inner/(cell+3)))` | `minmax(0,1fr)`, boxes capped at `cols/2` | JS steps cells at `gw<480`/`<900` — thresholds no CSS query matches | 480/900 vs the 896px collapse |
| `.bar` slab readout | `Bar.svelte:62-83` | n slabs, 11px labels | `overflow:hidden`; JS `fits()` = 6.1px/char + 14 | labels vanish on a proxy, not a measurement | bar < 6.1px×label |
| `.split` (builder) | `Room.svelte:1107`, `:1134` | field + rail | `minmax(0,1fr)` + `clamp(...)` | rail holds 291–334px; field shrinks to one column at 896px | cliff at 896px (see 2.7) |
| floating action column | `index.css:277-283`, `:336-343` | 64px buttons | `margin:0` | 64px + 30px offsets of a 360px screen | always |
| `.bar` (inspector actions) | `Inspector.svelte:644`, links nowrap `:651` | 3 word links in `repeat(3,minmax(0,1fr))` | no `overflow`, only nowrap | labels spill their track and **overlap** | below ≈3×label+12px, ≈400px |
| `.tag` (tree box) | `TreeBox.svelte:187` | 11px name + count in a fixed 15px box | none | text paints past the box | any name wider than ~15px×chars |
| `.tools a.lens` | `Tabs.svelte:213` | Albums / Attic / ⋯ links | `max-width:14em; overflow:hidden`, no ellipsis | clipped word, no ellipsis | label >14em, or the row squeezed |

### 2.7 Breakpoints

147 `@media` in `web/`: 89 `prefers-color-scheme`, **34 width**, 14 hover/pointer, 8 reduced-motion, 2 print, across 14 files. The width queries span **13 distinct values**: 500 (play), 599/600 and 736 `46em` (vreji), 640 (`40rem` ×7 in `tavla/index.scss`, `40em` in Tabs, `40rem` in index.css), 768 (chunk Edit min / Clock max), 799 (zarci ×2), **896** (`56em` Room collapse ×2, `56rem` Room flow ×2 — one number, two units; vreji again), 899 + 900 (Details and Inspector, one pair, two files), 1120 `70em` (play), 1152 `72rem` (index.css), 1472 `92em`. **Auth (21 `.svelte` files + `home.scss`) and login have no width query at all.**

1. **896 vs 900, four pixels apart, opposite decisions.** Below 896 the room is one column with a bottom-sheet rail and 170px cells (`Room.svelte:1134-1157`); at 900 the lightbox is two-pane with a 340px side rail (`Details.svelte:288`) and the inspector a side panel (`Inspector.svelte:482`). At 897–899 one screen is both.
2. **`56em` vs `56rem`, `40em` vs `40rem`** for one boundary (`Room.svelte:1134` vs `:1161`; `Tabs.svelte:300` vs `tavla/index.scss`); vreji tunes at 736/896/600/599, kurji at 640/896/900/1472.
3. **The builder exists twice** with different collapse rules (`Room.svelte:1134` vs `play/Strips.svelte:2455`, plus play's `70em` rule at `:2447`): a fix to one is not a fix to the other.
4. **JS thresholds no query matches**: `Field.svelte:73` (480/900), `tree.js` `TAG_PX = 84`, `Bar.svelte:32` (6.1px/char); zarci's `min-width: 799px` (`Cart.svelte:71`) has no phone counterpart.

### 2.8 Glyphs

Entry points: **101 literal emoji** (auth 24, kurji 24, tavla 23, talebox 9, login 9, chunk 8, comps 2, vreji 1), **89 inline `<svg>`** (chunk 38, comps 20, auth 12, kurji 7, samn 4, play/zarci 3, talebox 2), **48 `<i>`** (play 29, kurji 14, auth 3), **24 `<img>`** (kurji 17; app marks at `web/common/optics/icons/*.svg`), plus data-driven paths in `kurji/file_icons.js` (6 families, 44 extensions) and the `KIND_GLYPH` maps.

The default is a documented contradiction: `:where(svg:not([width])) { width: 1.5em }` (`index.css:100`) with `:where(svg:not([height])) { height: 1em }` (`index.css:302`) — an undeclared icon paints 1em tall in a 1.5em box. Overrides are fixed pixels while the words beside them scale with the fluid root: 16px (`Tabs.svelte:286`), 20px (`water.css:1169`), 24px (`Details.svelte:404`), 40px (`Attic.svelte:463`), 48px (`Media.svelte:859`), 64px (the token), 1.6/1.9/2.4/2.6/2.8em in auth/Identity — and 23 mixed rows put exactly such a fixed glyph beside fluid text (§2.4). Bare glyphs among labelled words: `🔍` (`Room.svelte:846`), `⋯` (`Tabs.svelte:136`), `✎` (`Tabs.svelte:85`, `Rail.svelte:397`), `+` (`Tabs.svelte:111`), `×`/`✕` (`Chip.svelte:79`, `Details.svelte:252`) — all carry `title`, none an `aria-label`. The `Biggest` glyph is the one that also carries a word — the asymmetry the owner read.

## 3. The ranked defect list

`one-liner` = one file, one session; `wave` = a shared decision plus a pass.

| id | in the owner's terms | file:line | "fixed" means | smallest version | size |
|---|---|---|---|---|---|
| R1 | "there's gaps" — the flat/tree capsule's words sit high, dead space at its edge | `water.css:700-709` leaking into `Field.svelte:289`, `Tabs.svelte:156`, `Rail.svelte:936`, `Search.svelte:336` + 11 | controls own their box: no margin unless asked; the element layer keeps margins off `button` | one `:where(button, a.button){margin:0}` in `index.css` + explicit margins where wanted | wave |
| R2 | "the `clear` is cut off" | `Rail.svelte:401-419`, rules `:870-878`, `:927`, `:936`, `:1013` | modes row fits the rail's floor, or wraps | `flex-shrink:0` on `.quiet`, `min-width:0` on `.shape`, allow wrap | one-liner |
| R3 | everything is the same three sizes | `water.css:444-459`; 39 values across 303 declarations (scss counted) | one scale: 5–6 steps declared once, every island uses them | `--fs-sm/note/body/ui/lead/display` in `water.css`, fold the 32 onto them | wave |
| R4 | "the flat/tree isn't aligned right" — two controls for one axis, neither level | `Field.svelte:185-186` + `Field.svelte:289` vs `Rail.svelte:414` + `:930` | one shape per job, one row height (`--ctl-h`) | equal-height controls, reset margins; decide who owns the axis | wave |
| R5 | "the builder needs another display on smaller screens" | `Room.svelte:1107`, `:1134`; `play/Strips.svelte:2455` | a middle tier where the rail overlays instead of squeezing the field | `clamp` → `min(21em,26vw)` + an `80em` band | wave |
| R6 | a screen that contradicts itself at 897px | `Room.svelte:1134` vs `Details.svelte:288`, `Inspector.svelte:482` | one breakpoint list, named, in one place | move the four to 900 | one-liner ×4 |
| R7 | text that can never ellipsize; rows that only push | `Details.svelte:347`; 29 nowrap rules without `overflow` | ellipsis always states `overflow` + `nowrap` | fix the one dead rule, then sweep the 29 | one-liner + sweep |
| R8 | four glyph vocabularies, five sizes | `index.css:100`, `:297`, `Tabs.svelte:286`, `Attic.svelte:463`, `Media.svelte:859` | one `em` icon token; glyph-only controls ≥24px and named | add `--icon: 1.1em`, replace fixed px sizes | wave |
| R9 | numbers in JS that must match CSS | `Bar.svelte:32`, `Field.svelte:73` vs `Field.svelte:308`, `tree.js` (`gap = 3`, `TAG_PX = 84`) | measure the box, or export the constant from one file | make the JS gap and the CSS `gap` one value | one-liner |
| R10 | 64px buttons on a phone | `index.css:73`, `:277-283` | the action column scales or becomes a 48px row on touch | phone query sets `--button-icon-size: 48px` | one-liner |
| R11 | two islands have no width query at all | auth (21 `.svelte` + `home.scss`), login (2); vreji and talebox carry only their scss's (5 and 1) | every island has a named phone rule where it actually breaks | after R3, one query per island | wave |
| R12 | leading is inherited, not chosen | `water.css:20` (1.4); 43 declarations for 303 sizes | lead tokens: 1.15 UI, 1.4 prose | set `line-height` on the three page containers | one-liner |

## 4. Drill-down on the top five

The exact rules, what a change ripples into, what could pin it (almost nothing
can), and the files a fix child touches.

| id | exact rules and selectors | ripple | tests that could pin it | files a fix child touches |
|---|---|---|---|---|
| **R1** | `water.css:700-709` `button { margin-right: 6px; margin-bottom: 6px; padding: 10px }`, then `:793-800` `padding: 10px 30px`; `index.css:104` `a.button`; the only reset is `index.css:279` `button.icon.fixed { margin: 0 }`. Leaking into `Field.svelte:289` `.seg button`, `Rail.svelte:936` `.quiet` + `:1013` `.seg.tiny button`, `Tabs.svelte:156` `.lens` + `:192` `.edit`, `Search.svelte:336` `.close`, 11 more. In a flex row the margin is part of the item's outer size: the Flat/Tree capsule is 6px taller than its words; the active tab's 3px underline floats 6px above the toolbar's border (`Tabs.svelte:165` vs `Room.svelte:1086`); every tab gap is `2px + 6px`. | every island — water.css is bundled everywhere; visible in kurji's tabs/rail/field, chunk's search close, auth's rows | none read CSS (`web/**/*.test.js` is all logic); lane 3 would pin `intersects(active_tab_border, toolbar_border) === false` + a control-box measure at 360/896/1280 | `water.css` **or** one `:where(button, a.button){margin:0}` in `index.css`, then the 15 rules — one commit per app |
| **R2** | `Rail.svelte:401` `.hrow.modes`; `:870` `.hrow{display:flex;align-items:center;gap:0.5em;overflow:hidden}`; `:876` `.hrow > *{white-space:nowrap}`; `:927` `.modes{height:2em}`; `:930` `.shape` is a `<select>` sized by its widest option ("Group by a label"); `:1013` `.seg.tiny button{padding:2px 8px}`; `:936` `.quiet{padding:0 4px;font-size:0.85em}` with no `flex-shrink`. `.grow` collapses to 0, so the row's floor is content: at 1280 (18.2px root) seg ≈130 + select ≈151 + `clear` ≈48 + gaps 27 + 6 leaked = ≈362px against the rail's `clamp(18.5em,23vw,21em)` − 0.2em ≈ 333px; the overflowing ≈29px **is** the `clear`, sliced by `overflow:hidden`. | `Rail.svelte` only (`Field.svelte:395` and `play/Strips.svelte:1830` share `.quiet`, but their rows wrap) | none; lane 3 at 1280×800, rail open: `clear.right ≤ rail.right` | `Rail.svelte` — kurji's own children |
| **R3** | `water.css` sizes five things: `h1` 2em (`:445`), `legend` 0.9em (`:1134`), form controls 1em; `h2`–`h6` have only bold + margins (`:449-560`). 39 values over 303 declarations (scss counted), 193 below 1em, compounding: `Chip.svelte:86` 0.85em → `Chip.svelte:165` 0.8em = 0.68em; `Tabs.svelte:156` 1.05em → `Tabs.svelte:192` 0.95em = 0.9975em. Proposed fold: `--fs-sm 0.8em` (0.6/0.65/0.7/0.72/0.75/0.78), `--fs-note 0.9em` (0.8/0.85/0.9/0.95 = 146 declarations, 57%), `--fs-body 1em`, `--fs-ui 1.15em` (1.05/1.1/1.2), `--fs-lead 1.4em` (1.3–1.6), `--fs-display 2em` (2/2.2) — a rule-level nearest-step fold (284 declarations) lands 47% on 0.9em and 33% on 0.8em, leaving only the fluid root and two odd values unmet. | every island plus `/play`; the token set is the thing R1's reset and R4's `--ctl-h` hang off | no DOM lane can hold it; a new unit test can parse the sheets and fail on a `font-size` outside the token set (`web/lint_islands.js` is the precedent) | `water.css` (tokens), then each island's `<style>` |
| **R4** | `Field.svelte:185-186` two-button `.seg` (`Field.svelte:282`, buttons `:289`: 0.85em, `padding: 0.15em 0.7em`, 1px border, 6px leaked margin) vs `Rail.svelte:414` + `:930` `<select class="shape">` carrying the same Flat/Tree plus By date / By person / By kind / Group by a label (`views.js:480-490`). `Field.svelte:81-85` documents that the field's toggle "never writes back", so the duplication is deliberate; the defect is that neither is level with the other or with its own box. Proposal: the rail's select owns the axis, the field's seg becomes a read-only chip on `--ctl-h` (`2em`, which `.modes` and `.head` already use). | `Field.svelte`, `Rail.svelte`, `play/Strips.svelte:1215-1220` (its own two segs) | `web/apps/kurji/views.test.js` pins the SHAPES list, not the controls; lane 3 asserts the two toggles share height and top edge within 1px | the two kurji components + the playground copy |
| **R5** | `Room.svelte:1107` `.split{grid-template-columns:minmax(0,1fr) clamp(18.5em,23vw,21em)}`; one query at `:1134` `(max-width:56em)` makes the rail a fixed 44vh sheet (`:1135-1153`) and pads the grid 46vh. 896–1300px keeps the rail at its 18.5em floor (291px at 15.9 root, 334px at 18.2) while the field's grid steps cells only at 480/900 (`Field.svelte:73`) — narrowest field exactly where the cells are largest. `play/Strips.svelte:2455` copies the collapse, `:2447` adds a `70em` rule. Proposal: three tiers — ≤48em sheet (today), 48–80em rail overlays with a scrim (`rail_open$`, `store.js`), ≥80em side rail. | `Room.svelte`, `Rail.svelte`, `play/Strips.svelte` | lane 3 at 768/1024/1280: field keeps ≥60% of the split and the rail never covers the field's first column | the three components' styles |

## 5. Not covered, and the first fix

**Not covered.** (1) Rendered pixels — every size above is CSS arithmetic at
an assumed ≈0.5em OpenSans advance; lane 3 turns it into fact. (2) Contrast,
OKLCH legibility, the darkroom theme (their own audit). (3) The chrome's
machine — serration, gear, dive, stacking (`docs/ui/chrome.md`; other children
are in it now). (4) Talebox's home strips and play's rooms row by row beyond
the sweep. (5) Webview-engine differences (`app run --bundled`). (6) Print,
focus rings, reduced-motion. (7) `web/e2e/pixels/` does not exist, so nothing
here is pinned by a test: lane 3's six flows carry no layout fact for a
toolbar row, and its `intersects(pill, close_button)` shape is exactly what
the `clear` and the tabs need.

**First fix: R1 as a shared decision, R3 as its companion.** R1 removes a
visible defect from every screen and needs the owner's eye because it
re-spaces all eleven islands — "there's gaps" is literally this rule. Land it
as a baseline, not a policy: one `:where(button, a.button) { margin: 0 }`
reset in `index.css` beside the icon defaults, then the 15 rules state their
own margins where they want space. R3 is the owner-decision that must come
with it: the five-step fold turns 39 accidental sizes (six of them meaning
"small") into one vocabulary. R1 alone buys the gaps back; R1 + R3 buys the
coherence. R2 and R5 are kurji's own children's calls — named here so the
shared scale lands before they restyle their rows.
