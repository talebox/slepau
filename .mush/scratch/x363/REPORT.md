# x363 — the editor's X over the pickers, and the pickers' one row

A browser harness for `web/` (commit `be810278`, "after") against its parent
`337c5813` ("before"), shot on a phone (412×915, touch emulation) and a desk
(1280×900, fine/hover pointer). Every byte the page asks for is served over
CDP `Fetch.enable`/`Fetch.fulfillRequest`; **no server, no port**. Chromium
runs with `--remote-debugging-port=0` and a scratch profile under this
harness's own `profiles/`.

- harness: `.mush/scratch/x363/harness.mjs` (tree prep + Parcel build)
- shoot: `.mush/scratch/x363/shoot.mjs` (CDP Fetch server, probes, real taps)
- page + fakes: `.mush/scratch/x363/src/`
- two tree copies built: `.tmp/x363/before/web/…` (from `git archive 337c5813 web`)
  and `.tmp/x363/after/web/…` (rsync of the live `web/`)
- raw numbers: `.mush/scratch/x363/run-before.json`, `run-after.json`, and one
  JSON per (arm, size, surface) in `shots/`
- PNGs: `.mush/scratch/x363/shots/`

Re-run: `node .mush/scratch/x363/harness.mjs && node .mush/scratch/x363/shoot.mjs before && node .mush/scratch/x363/shoot.mjs after`.

## What is mounted, and what is stubbed

**Real, from the tree copy's own file** — `apps/chunk/pages/Edit.svelte` (mounted
with **no `id` prop**: the takeover door the X lives behind), `apps/chunk/pages/History.svelte`,
`apps/chunk/comps/MediaPicker.svelte`, `common/comps/Emojis.svelte`,
`common/comps/Modal.svelte`, `common/comps/Takeover.svelte`, `common/stores/chrome.js`,
kurji's `Media.svelte`, `apps/chunk/{base,read}.js`, `pages/{autosave,fields,editor,history}.js`,
`comps/insert.js`, `common/{clipboard.js,utils/*}`.

**Replaced inside the copy only** (never in `web/`):

| file | why |
|---|---|
| `apps/chunk/store.js` | the chunk wire, reduced: `db` (sync answers for `chunks/<id>`, `…/value`, `…/history`, `views/trash`), `local_settings$` (`raw_editor: true`), `editing_id$` = the note, `draft$` = the create seed, `actions`, `marks`, `draft_answered`, `send`/`send_promise` = no-ops. `is_touch$` is **the real store's own shape**: `matchMedia("(hover: none) and (pointer: coarse)")` + its `change` event |
| `apps/kurji/store.js` + `apps/kurji/fixture.js` | the picker harness's own fabricated library, reused verbatim (61 records, 3 views) |
| `common/routing/index.js`, `common/stores/{notifications,status,user}.ts` | small stubs (no router tree, no toasts drawn, claims fixed to `john`) |
| `comps/{ChunkDetails,FieldEditor,TableHTML,UserPhotos}.svelte`, `common/comps/Resolve.svelte` | one-line `<span hidden>` stubs — none is mounted here (`raw_editor: true`, so `FieldEditor` never even instantiates) |

The note is `edit_preview.test.js`'s own world: `ID = "riguh_habuf"`, `VIEW`
(owner `john`, title "Trip"), `VALUE`, `DRAFT`. `may_write` is true, so the
emoji / media / history buttons are drawn. The surfaces are opened by **really
clicking the editor's own buttons** (`button[title="Insert media"]` etc.).

Measured proof the real components drew their own content (not just chrome),
per run: media picker **30 tiles / 3 view chips**, emoji picker **166 cells /
9 category tabs**, history panel **3 step rows** (the listing really came over
`GET /chunk/history/riguh_habuf` → 200 JSON; the step text door was never
opened, so `/chunk/history/<id>/<n>` was not asked). The page logged **no
uncaught errors** on any arm, size or surface.

Two things the harness does **not** have, and it matters below: **no `Machine`
/ `Chrome.svelte` is mounted**, so no gear is drawn and no `--gear-notch-*`
variable is ever written; and the CDP-served kurji posters are plain SVGs.

## 1. The X vs the picker head

The editor's X is `document.querySelector(".container > button.close")` — with
the emoji picker open there are **two** `.close` elements (the editor's and the
picker's own, `.modal .bar .close`), and only the child-combinator selector
names the editor's. Its box is the same everywhere: **64×64**
(`--button-icon-size: 64px`), `left = vw − 66`, `right = vw − 2`, `top = −2`,
`bottom = 62` (`.container` is `top:-2px; left:-2px; width:100%`); on the phone
`[346, −2] .. [410, 62]`, on the desk `[1214, −2] .. [1278, 62]`.

**The phone (412×915, touch).** All three surfaces `full` (`Modal`), i.e. their
panel box is exactly the viewport `[0,0]..[412,915]`, so **the X's centre
(378, 30) lies inside the panel in both arms** (`x_centre_in_panel = true`).
What differs is which element is *really* at that point:

| arm / surface | head box | head padding-right | last drawn child (right edge) | gap `X.left − lastChild.right` | element actually hit at the X's centre | what the X stands over (`__under_x`) |
|---|---|---|---|---|---|---|
| **before** media | `[8.5,8.5]..[403.5,45.89]` | `0px` | `button.icon[title=Upload]` → **403.5** | **−57.5 (overlap)** | `svg` → **the Upload button** | `button.icon[title=Upload]` |
| **before** emoji | `[11.05,10.19]..[400.95,53.19]` | `0px` | `button.close` (the picker's ×) → **400.95** | **−54.95 (overlap)** | `button.close` → **the picker's own ×** | `button.close` |
| **before** history | `[17,8.5]..[395,44.19]` | `0px` | `h2` → 194.63 | n/a (nothing in the corner) | `path` → **the editor's own X** | `div.head.fr.fac.notch-clear` |
| **after** media | `[8.5,8.5]..[403.5,48.78]` | **`64px`** | `button.insert` → 339.5 | **+6.5** | `path` → **the editor's X** | `header.head.corner` |
| **after** emoji | `[11.05,10.19]..[400.95,53.19]` | **`64px`** | `input` → 336.95 | **+9.05** | `path` → **the editor's X** | `div.bar.corner` |
| **after** history | `[17,8.5]..[395,44.19]` | **`64px`** | `h2` → 152.13 (the head's content box ends at 331) | **+15.0** | `path` → **the editor's X** | `div.head…corner` |

So in the after arm `X.left (346) ≥ lastChild.right` on all three, the gap is
6.5 / 9.05 / 15 px (the picker's own 0.5–0.65 rem inset), and the X's own
hit-test is the editor's X — the corner is reserved *and* the X paints above
the surface. In the before arm the media picker's **Upload button** and the
emoji picker's **own ×** are that corner.

Two honest notes:

- **the media head's last DOM child is not the Insert button** — it is
  `input.file` (the invisible file input, `opacity:0`, positioned at the head's
  left, box 20×20 at `[8.5..28.5]`). The last *drawn* child is `button.insert`,
  and that is the number above.
- **the history panel never covered the X**, even in the before arm. `.container`
  renders the history `Modal` *before* `button.close`, so with both at
  `z-index: auto` the X already painted on top of it (`hit = path`, chain
  `path → svg → button.close.icon[title="Close"]`). It is inside the panel's box
  (`x_centre_in_panel: true`) but not under its pixels. The pickers are mounted
  **after** the X, which is why they did cover it — and why the after arm's
  `z-index: 3` (`@media (pointer: coarse) { .close { z-index: 3 } }`) is what
  settles it.

**The desk (1280×900, pointer fine + hover).** Both arms identical. The plates
do not reach the corner (media/emoji plate `x = 348.8..931.2`, history plate
`x = 9.09..640`), `x_centre_in_panel = false`, `head padding-right = 0px`, and
the element at the X's centre is `div.modal-background` — **the wash**. A desk
tap on the X closes the layer through the wash (or, with no layer up, leaves
the note); the pickers keep their own closes (`button.icon[title=Close]` at
`[385.2,425.23]` media, `button.close` at `[858.51,894.8]` emoji — the desk is
unchanged by the commit).

## 2. The reserved corner appears and vanishes on a pointer flip, no reload

After arm, phone, media picker open, one page, no navigation
(`run-after.json` → `flip`):

| step | `(pointer: coarse)` | `(hover: none) and (pointer: coarse)` — `is_touch$` | `head.paddingRight` | picker's own × | overlay still up |
|---|---|---|---|---|---|
| touch on | true | true | **64px** | absent | yes |
| `Emulation.setTouchEmulationEnabled {enabled:false}`, +400 ms | false | **false** | **0px** | returns at `[64.11..99.38]` | yes |
| touch back on, +400 ms | true | true | **64px** | absent | yes |

The flip re-poses the whole surface (`Modal`'s coarse rule goes with the same
query): the plate's head jumps from `[8.5,8.5]..[403.5,48.78]` to
`[64.11,154.54]..[347.89,192.95]`, and `Insert`'s right edge from 339.5 to
347.89. The media query's `change` event fires (the store is the real one's
shape), and the corner padding follows it. Shot:
`shots/after-media-flipoff-412x915.png` (taken while the pointer is off).

One correction to the brief's expectation: in this launch configuration
(no hover blink-settings, touch emulation then disabled) headless Chromium
reports **`pointer: none`, not `pointer: fine`** — `coarse: false, fine: false,
hover: false`. `is_touch$`'s query is false either way and the reserved corner
goes, as claimed. (The desk arm *is* `fine: true, hover: true`, because that
browser is launched with `--blink-settings=primaryHoverType=2,availableHoverTypes=2,
primaryPointerType=4,availablePointerTypes=4`, which is `cdp.mjs`'s `launch({hover:true})`.)

## 3. `Insert [n]`'s new home

Phone, media picker, `.modal .insert` (the same element in both arms — only its
parent row changed):

| arm | `Insert` box | its row | `Cancel` | the `n shown` line | head's reserved corner |
|---|---|---|---|---|---|
| before | `[321.66,866.22]..[403.5,906.5]` | `footer.acts` `[8.5,855.22]..[403.5,906.5]` | **present** (`.acts .quiet`) | `.acts .hint` at `[151.36,876.23]..[216.09,896.47]` | none |
| after | `[257.66,8.5]..[339.5,48.78]` | `header.head` `[8.5,8.5]..[403.5,48.78]` | **gone** | `p.hint` at `[8.5,145.44]..[403.5,165.67]`, on its own line above the grid | `padding-right: 64px` |

The disabled rule is the same in both arms, measured with real taps on a tile:
`disabled: true`, label `Insert` on open → after one real tap → `disabled:
false`, label **`Insert 1`**, `.tile.selected` count 1 → after a second tap the
selection is 0 again (the tap is a toggle). On the desk the same numbers hold
(before `Insert` `[807.4,765.81]..[894.8,808.19]` in `.acts`; after
`[807.4,106.5]..[894.8,148.88]` in the head).

## 4. The grid's last row vs the machine's berth

**How the berth is derived.** `common/comps/Chrome.svelte`'s `.corner` is
`width: max(44px, var(--gear-notch-w, 0px)); height: max(44px, var(--gear-notch-h, 0px))`,
and `Takeover.svelte`'s default is `edge="bottom"`, `align="center"`. No
`Machine`/`Chrome` is mounted in this harness, so neither notch variable is
ever written (`getComputedStyle(document.documentElement)` returns `null` for
both, read in-page) and the floor is the bare 44×44. The berth is therefore a
centred bottom band:

- phone 412×915 → `[184, 871] .. [228, 915]`, 44×44
- desk 1280×900 → `[618, 856] .. [662, 900]`, 44×44

`window.__berth()` returns that rectangle **and** the two variables it read, so
the derivation is in the data, not in prose.

Media picker, `.tiles` scrolled to its end (`scrollTop = scrollHeight`; 30
tiles on every run recorded here — a mid-iteration shot caught the second page
as 60):

| arm (phone) | `.tiles` box | its `padding-bottom` | last tile box | berth band `y 871..915` |
|---|---|---|---|---|
| before | `[8.5,142.55]..[403.5,846.72]` | `0px` | `[274.5,717.55]..[403.5,846.55]` | the grid clears it, but **`footer.acts` `[8.5,855.22]..[403.5,906.5]` overlaps it by 35.5 px**; its hint "30 shown" (`x 151.36..216.09`) sits **inside the berth's x band 184..228**, i.e. the gear stands on the sentence |
| after | `[8.5,174.17]..[403.5,906.5]` | **`44px`** | `[274.5,733.17]..[403.5,862.17]` | **no overlap** — the last tile's bottom is 862.17, 8.83 px above the berth's top, and nothing else of the picker is drawn in the band |

On the desk there is no berth question to answer (before `.acts`
`[385.2,754.81]..[894.8,808.19]` stops 47.8 px short of `y = 856`; after has no
row there at all). Shots: `*-media-gridend-412x915.png` show the row in the
band (before) and the empty ~53 px floor (after).

## 5. The double padding (history)

Desk plate (1280×900), same page, the same note:

| arm | plate `Modal` `.modal` | plate padding | guest `.history.embedded` | guest padding | guest inside plate | head box | back arrow |
|---|---|---|---|---|---|---|---|
| before | `[9.09,9.09]..[640,890.91]` | `36.4px` (all sides) | `[45.48,45.48]..[603.61,854.52]` | **`18.2px` (all sides)** | 36.39 px | `[63.67,63.67]..[585.42,101.88]` | **present**, `[63.67..100.06]`, title "Back to the note" |
| after | `[9.09,9.09]..[640,890.91]` | `36.4px` (all sides) | `[45.48,45.48]..[603.61,854.52]` | **`0px`** | 36.39 px | `[45.48,45.48]..[603.61,83.69]` | **gone** |

The stack is visible in the numbers: before, the guest adds its own 18.2 px
inside the plate's 36.4 px, so the head starts **63.67 px** from the plate's own
edge (a 54.6 px double inset, and the head's own top is 54.6 px down); after,
the guest adds nothing and the head starts at the plate's inner edge,
**45.48 px** — 18.2 px less on every side. The plate itself is byte-for-byte
the same box in both arms. (Root font is 18.2 px here; "2em" is 36.4 px.)

Phone (412×915), the guest's own insets:

| arm | `.history.embedded` | padding |
|---|---|---|
| before | `[0,0]..[412,915]` | `8.5px 17px 17px` (top / inline / bottom) |
| after | `[0,0]..[412,915]` | `8.5px 17px 17px` — **unchanged** |

The phone's insets are the same numbers before and after (the coarse rule
already carried `0.5em`/`1em`); the double padding was a **desk** pose, and it
is the desk that changes. The phone's visible history change is the back arrow
gone (`button.back` `[17..51]` before, none after) and the head's reserved
corner (`padding-right: 64px` after, `0px` before), with the head's last drawn
child moving from the h2 (right 194.63) to the h2 (right 152.13, the head's own
content box now ending at 331).

## 6. The tap test (real events)

A real tap: `Input.dispatchTouchEvent` (`touchStart` then `touchEnd` with no
points) under touch emulation, `Input.dispatchMouseEvent`
(`mousePressed`/`mouseReleased`) otherwise, always at the **editor X's own
centre** (378, 30 on the phone; 1246, 30 on the desk).

| arm / size / surface | hit at the X's centre | after tap 1 | after tap 2 |
|---|---|---|---|
| **after** phone media | `path` (the editor's X) | overlay **gone**, editor mounted, `display: block` | editor **gone** (`querySelector('.container') === null`, textarea gone) |
| **after** phone emoji | `path` | overlay **gone**, editor mounted | editor gone |
| **after** phone history | `path` | overlay **gone**, editor mounted | editor gone |
| **before** phone media | the **Upload** button | **nothing happened** — picker still up, editor still mounted (that tap is the upload door) | still nothing |
| **before** phone emoji | the picker's **own ×** | picker closed, editor mounted (closed by the *picker's* ×, which happens to sit under the X) | editor gone (the X is bare now) |
| **before** phone history | `path` (the editor's X — it was never covered) | panel closed, editor mounted | editor gone |
| **after/before** desk media, emoji | `div.modal-background` (the wash) | overlay gone, editor mounted | editor gone |
| **after/before** desk history | `path` | overlay gone, editor mounted | editor gone |

`getComputedStyle(container).display` is `block` while the note is open; the
second tap clears `$editing_id$`, the `{#if open}` block unmounts and the
`.container` node is **gone** (not merely `display:none`) — which satisfies the
"the note left" assertion in its strongest form. `__navigated` stayed `[]`
throughout: nothing routed away.

The after arm does what the owner asked on all three surfaces: one tap closes
the layer and keeps the note, the second leaves it. The before arm's media
picker is the plain bug (the corner opens a file chooser); the before arm's
emoji picker shows the coincidence (the picker's own × is under the X); the
before arm's history panel was already reachable, so no visible change there.

## 7. Things that did not work, or that a reader should not over-read

- **The emoji search trie is loaded but never searched**; the sheet renders its
  catalog and Recent tab from the real code-split `emojis.json` (166 cells /
  9 tabs). No search was typed on any surface, so `emoji_index2.db` is in the
  request log but unexercised beyond its fetch.
- **No `Machine`/`Chrome` is mounted**, so the berth is a *derived* rectangle
  (item 4 explains exactly how) and no gear is drawn in any shot. Nothing in
  this report claims a gear's pixel position.
- **The harness answers no `/auth/user`**: the claims are the same fixed `john`
  object the repo's own DOM lane uses. No upload path, no restore, no save was
  exercised (the store's write doors are no-ops), so the media picker's
  `on_insert`/`on_upload` and the history panel's "Restore this" are only
  measured as *drawn/enabled*, never clicked to completion.
- **The editor is on the raw-textarea door** (`raw_editor: true`), which is why
  the stubbed `FieldEditor` is never mounted. The X, the three surfaces and the
  history padding do not depend on that choice; the field editor's own layout
  does, and is not measured here.
- The before arm's media tap really invokes the picker's hidden file input
  (`button.icon[title=Upload]` → `file.click()`); headless Chromium opens no
  usable chooser, and the state after the tap is what is reported (the picker
  stays up). The tap is not claimed to have uploaded anything.
- The PNG posters come from the harness's own SVG generator (this tree's
  `sharp` was not used), so tile text is cropped by `object-fit: cover` — a
  cosmetic property of the fabric, not of either arm.

## 8. Shots

`shots/` holds, per arm: `<arm>-media-412x915.png`, `<arm>-emoji-412x915.png`,
`<arm>-history-412x915.png`, `<arm>-media-gridend-412x915.png`,
`<arm>-media-1280x900.png`, `<arm>-emoji-1280x900.png`,
`<arm>-history-1280x900.png`, `<arm>-media-gridend-1280x900.png`, and (after
arm only) `after-media-flipoff-412x915.png`, each with a sibling `.json` of the
probe rectangles; plus `run-before.json` / `run-after.json` for the whole arm.
