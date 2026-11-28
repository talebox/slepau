# The deduplication audit (2026-11-25, read-only, at `9f3b2e74`)

> **Dated audit, kept as the record it is.** Its proposal is the one that landed:
> `apps/talebox/ScreenRow.svelte` exists, `Screens.svelte` is the room's column
> rather than a row of its own, and `@comps/SoundPill` is no longer the room's row
> body (its one mount is `Player.svelte:668`). **Nothing below is a rule**: the
> playhead it inventories is `docs/vidni.md` §7.1's clock (the device's `sampled_at`,
> the box's `at`, the page's own instant) and the row it wants is §7.15's one fold,
> and where a sentence here disagrees with the code, §7 and the code decide it.
> Its `file:line`s belong to `9f3b2e74`.

A read-only auditor (`#280`) was asked, on the owner's word — *"does this bring out
any simplification in the code we could do, seems to me like we could seeing as
there's so many places the same behaviour was happening"* — to inventory every
place a playhead is derived, held, extrapolated, clamped or drawn, name the seams
that collapse them, and propose one row for a screen.

Its worktree had no `node_modules`, so nothing below was run: it is a source read,
line-verified. Where a green run would prove something, §6 says which.

## The answer in six lines

1. **The same behaviour is in four folds**, and the earlier hunt (`#278`) was
   right: only `hand.js` holds *both* the box's sample and this hand's act.
   Collapse to **one hold, one memory** — deletes ~50 lines of `hand.js` and the
   entire second copy of the hold.
2. Two smaller, provable duplicates go first: **one `m:ss` spelling** (4 copies)
   and **one "a still is words, not a clock" gate** (3 copies).
3. The two cards are one row: **new `apps/talebox/ScreenRow.svelte`**,
   `Screens.svelte` 1032 → ~330 lines, **−510 net**. The strip, its `.where` block
   (4 copies), its two let-go SVGs and the room's `SoundPill` mounts all go.
4. `SoundPill` **stays** a component and stops being the room's row body — it has
   four other callers and the room already asks for its own peaks.
5. Folds: `in:` on every screen row (an intro holds no layout), `in:`+**height-
   collapsing** `out:` on the hand's own row (it is an `{#if}`, and it is last),
   **no `out:` inside the keyed `{#each}`** — a screen leaving stays a cut.
6. Seven commits, all green; five cells die with the rules they pinned (5, 15, 18
   in full; 8 and 14 retuned; 21 and 23 fixed first).

---

## 1. Inventory — every place a playhead exists

Identity column: **SA** = a device clock (`sampled_at`), **BS** = a box merge
stamp (`at`, never a second), **PI** = a page instant, **none** = a bare number.

| # | where | what the number is | identity | duplicates |
|---|---|---|---|---|
| 1 | `session.js:172 expected_at` | sample → second at an instant, clamped by `duration`, a paused/unanchored sample does not tick | SA + page `now` | **the one copy**; everything else calls it |
| 2 | `session.js:205 bar_at` | which sample draws, and a paused one is its own number | picks by `playing` | folded again by `row_at`; called at `hand.js:973,993`, `Screens:297`, `bar.js:377` |
| 3 | `session.js:236 bar_held` | one sample's number stands or climbs | `{key, at}` = **the box sample** + the published second | `hand.js:143` *and* `hand.js:839` — two memories, identical call |
| 4 | `cue_age.js:88 age_of` | how old a row is | BS `age_ms` + PI `heard_at` | one copy |
| 5 | `cue_age.js:127 seen_at` | age → page instant | PI | one copy |
| 6 | `cue_age.js:147 row_at` | a row's second on the page's clock (`seen_at` → `bar_at`) | PI | 4 callers re-derive its *gate* (`transport_of`) |
| 7 | `cue_acts.js:349 patched` | an act's projection: the second the act names, or the one the bar read | act's PI + anchor | one copy |
| 8 | `cue_read.js:556 drawn_row` | re-ages a moved clock at the act, carries the untouched channel to the same instant | act's PI | one copy |
| 9 | `cue_read.js:300 channel_of` | which group draws (film wins) | none | re-spelled in `hand.js:145` (`exclusive_of(show.kind) ? "show" : "bed"`) |
| 10 | `cue_read.js:866 channels_of` / `958 strip_of_bar` | **which number a bar shows** (loud channel's) | bar's `position` | `rilti/Bar:235 shown_at`, `SoundPill:168,173`, `Screens:297-301` — the same choice four times |
| 11 | `cue_read.js:809 clock` / `812 clock_of` | `m:ss` spelling (floored, `0:00`) | — | `media.js:294 time_readout` (rounds), `SoundPill:201`, `Player:398`, `Screens:298` |
| 12 | `hand.js:117 held_rows` + `143 held_row` | the **roster's** hold, per device+channel, page-lifetime; key = the box sample of `drawn_row(raw, answered)`; released when `acts[device].patch[ch].position` exists | SA of the raw row | **= #13** |
| 13 | `hand.js:823 line` + `839 held_at` | the **claim's** hold, one per reading, dies on detach; key = the box sample of `seen_row`; released by `seeks` (`953-956`) | SA of `seen_row` | **= #12**, same inputs, same release rule |
| 14 | `hand.js:973 / 993` | the two seconds published on `remote$` | — | #12/#13; only one is ever drawn |
| 15 | `bar.js:365 playing_on` | a record's second, on whatever screen plays it | PI (row age) | `Screens:297`, again |
| 16 | `bar.js:710 clock = film ? present : remote` | which channel's second the bar carries | — | `hand.js:993` same fork; `channels_of` reads only `bar.position`, so one clock is dead at all times |
| 17 | `bar.js:772 position: transport ? … : 0` | a still is words, not seconds | — | `Screens:297`'s gate, `cue_read.js:339 transport_of` |
| 18 | `screen.js:528 echo` (+ `beat` `327`) | **writes** the device's sample: `position`, `sampled_at`, `playing` | device clock | the writer — must stay separate |
| 19 | `screen.js:783` | a hand's seek is applied past **0.05 s** (`sampled_at` absent = intent) | none (an intent) | the *other* road is `sound`'s 1.5 s stride — a different question, keep both |
| 20 | `Screens:297-303 at_of/clock_of/secs_of_row` | the room's row clock, wave length, face | PI, page tick at `138` | #10, #11, `SoundPill:168` |
| 21 | `SoundPill:201 clock` / `168 wave_secs` / `173 total` | the pill's clock and wave length | props | #10, #11 |
| 22 | `Player:307-317 current/total/playing` + own `now` tick (`321-327`) | a **source choice** — `room`/`following`/`mine` | PI | #10's fold, a fourth time; `following` is a source choice, not a clock |
| 23 | `Player:398 clock_both` | `m:ss / m:ss` | — | #11 |
| 24 | `rilti/Bar:235 shown_at` / `242 clock` / `590 wave_secs` | the bar's clock and wave length | props | #10, #11 |
| 25 | `VidniTransport:23,127` + `Vidni.svelte:495-498` | the film's readout | `present$` | #11 |
| 26 | `ink.js:97 ink_at` (+ `65 INK_TAU_MS`, `70 INK_SEEK_S`) | **the drawing clock** — fraction per frame, never rewinds | PI: `Waveform:258,264` re-stamps `sampled_at = Date.now()` on every prop change | **the fifth hold**: "a pause is a hold", "a backwards number is a hand only after the flip" — the same rule as #3, with no identity |
| 27 | `screens_list.js:8,33` | says out loud that a row's clock is *not* here | — | the doc is right; #6 is the door |

**The finding the table makes plain:** rows 3, 12, 13 and 26 are four copies of
one rule, and two of them (#12, #13) are the *same function calls* —
`held_row` computes its key from `drawn_row(raw, answered[device], null)` and the
claim computes its key from `seen_row = drawn_row(state, answered[device], null)`.
Same fold, same clock, two memories, two spellings of the release.

---

## 2. The seams, ranked smallest first

### S1 — one readout (`m:ss`), one "which number does a face show"

**The one door:** `web/common/utils/media.js::clock(seconds)` and
`clock_of(position, duration)`, built on `duration_pretty` (floored at the call
site, the house rule `Player.svelte` already states). `media.js` is the layer both
apps can import (`rilti/Bar.svelte:79` already imports a sibling).
`cue_read.js:809-812` and `media.js:294 time_readout` both die; `cue.js`'s barrel
re-exports `clock_of` from media so `VidniNowPlaying`/`VidniTransport` do not
change.

**Memory:** none — it is a pure spelling.

**Stays the caller's:** a *refusal* (`unavailable`, `SoundPill:202`) and a *dash
for an unknown length* (`—:—`, `Player:398`). Those are words a surface owes, not
clock arithmetic; they stay where the surface is.

**Files that lose code:** `cue_read.js:805-812` (−8, a two-line re-export
survives), `media.js:287-299` (rewritten, −4), `SoundPill.svelte:201-206` (−6),
`Player.svelte:398-401` (−4), `Screens.svelte:298` (−1), `rilti/Bar.svelte:242`
(−1). Net **−20**.

**Invariant it restores, one sentence:** *a second is spelled once, so a pill, a
room row, rilti's bar and the television cannot disagree about the second of one
sound (today rilti's rounded clock is a second off the pill's floored one).*

### S2 — one hold, one memory (the real one)

**The one door:** `hand.js::hold(device, drawn, raw, now)` — today's `held_row`,
renamed and made the only caller of `session.js::bar_held`. `open_claim`'s `line`
(`823`), `held_at` (`839-844`) and `seeks` (`953-956`) are deleted; `publish`
draws from the same row the roster draws. Because the door reads
`acts[device].patch[channel].position` itself, **`seeks` is not a caller decision
— it is the door's own input**, which is why both folds already spell it and why
nothing is lost.

Alongside it, the same commit takes the dead second out of `remote$`: `at`,
`sampled_at` (`985-991`) are read by *nothing* (grep: only comments),
`present.position/sampled_at/until` are drawn by nothing (`channels_of` reads
`bar.position` for the film too), so `remote$` publishes **one second — the
channel it draws** — and the two `film ? present : remote` forks die
(`hand.js:993`, `bar.js:710`).

**What memory it needs, and whose:** **one `{bed, show}` per device, for the
page.** Not per surface, not per fold: the claim (a bar) and the roster (a row)
are two *drawings of one sample*, and a hold is a property of the **sample's
identity**, so the memory belongs to the sample. It is page memory and dies with
the document (today's `held_rows` already is). Two rules it needs that today's map
lacks: **forget** a device's line on `detach`/`let_go_here` (a fresh attach is a
fresh drawing — one line in each), and forget it when `screens$` stops naming the
device (one line in `push`). Without those, the merged map would carry a number
across a let-go, which is the one way this merge can be wrong.

**Stays the caller's:**

- **the tick** — the claim's `CLOCK_TICK_MS` repaint while playing, the roster's
  `FRESH_TICK_MS` and `beds$`;
- **whether the row is drawn at all** — `quiet`, `lost`, `fresh_rows`;
- **a cold viewer page with no history** — no entry in the map means the row's own
  second, never `0` and never a number the fold invented (`bar_held`'s
  `key === last?.key` with `last` undefined already returns `at`, so this is
  preserved by construction and should be a test cell);
- **a seek from another page** — not a decision: it moves the box's `sampled_at`,
  which is a new key, which releases the hold. That is the invariant, not a
  special case.

**Files that lose code, by line:** `hand.js` 111-116 (doc, folded into the door's),
**818-844** (−27: `line` + `held_at` + its 15-line doc), **953-956** (the `seeks`
closure), **973** (`position`), **985-995** (`at`, `sampled_at`,
`present.position`, `present.sampled_at`, `present.until`), **993** (−1);
`bar.js:710` (−1, `const clock = $remote`); `session.js:213-234` — `bar_held`'s doc
loses its "between two folds" half (−10) because there is one fold. New: ~14 lines
in `hold`. Net **≈ −50** with the second hold, its doc and five dead remote fields
gone.

**Invariant it restores, one sentence:** *a number may only go backwards when the
box's own sample does — identity is the sample's, so there is one hold per
(screen, channel) in the document, never one per fold, and a seek releases it by
being a new sample rather than by every fold remembering to say so.*

### S3 — one row for a screen (§3 below)

**The one door:** `web/apps/talebox/ScreenRow.svelte` — one component, five
states, no store it asks. Plus `cue_read.js::screen_at(row, now)` =
`transport_of(row) ? row_at(channel_of(row), row, now) : 0`, so the third copy of
"a still is words, not a clock" (`Screens:297`, `bar.js:371,772`) becomes one call.

**Memory:** none. The row is a drawing; its `now` is the caller's tick
(`Screens:138`), and `Waveform`'s own per-mount `clock` (`Waveform:275`) stays the
row's — see §5.

**Stays the caller's:** every fact (the folds: `said`, `face`, `$bar`), every verb
(events), the tick, and **which of the five states it is** (`pose`, `holds_of`,
`transport_of`).

**Files that lose code:** `Screens.svelte` 314-637 (−324 markup), the row CSS
640-1032 (−~250), the two inline let-go SVGs (`415`, `453`) and the local `ATTACH`
(`93`), which move to `marks.js` beside `SCREEN` (`55`). Net **−510**.

**Invariant it restores, one sentence:** *a screen is one object — the row you
press to attach and the bar you hold are the same markup with a mark added, so no
state change can move a word, a clock or a wave.*

---

## 3. One row for a screen

**New file: `web/apps/talebox/ScreenRow.svelte`** (Svelte 4 has no snippets; a
component is the only shared markup). It asks **no store** — that is the current
rule of `Screens.svelte` and it must survive, or the row becomes a sixth fold.

### Props (14, all folded by the caller)

```svelte
/** the screen this row is about — the `{#each}` key and the door's target; "" for this hand */
export let device = "";
/** the name it was given, or "" — an id is a handle, never glass (`docs/vidni.md` §7.13) */
export let name = "";
/** **the screen mark**: this row IS the screen the hand is attached to (the accent's ink) */
export let here = false;
/** the one sentence a pose owes (landing / quiet / where it rests) — "" for a row drawing facts */
export let said = "";
export let sleeve = "";   // a picture of it, "" draws no box
export let title = "";    // the strong line
export let line = "";     // the faint line (already led by the screen's name)
export let clock = "";    // "" draws no clock — a still has no seconds
export let wave = null;   // {peaks, secs, position, playing}, or null — no floor
/** the door: "" when the row is not a press (the attached head, a pose row) */
export let attach = "";
/** the row's own glyph, and the head's two extra (`skip` is a film's +10 s, §7.9) */
export let toggle = false;
export let prev = false;
export let skip = false;
/** the let-go: "" draws none; carries its **word** only on a row with nothing else to press */
export let let_go = "";
/** the hand's own row's door (the cast card), said — "" draws none */
export let cast = "";
```

Events (one `createEventDispatcher`): `take`, `leave`, `toggle`, `prev`, `skip`,
`seek`, `cast`.

### What each of the five states is

| state | `device` | `here` | `said` | `wave`/`clock` | glyphs | door |
|---|---|---|---|---|---|---|
| **attached head** (playing / film / list / still-with-bed) | the screen | **`true`** | `""` | from the row's own fold | `prev`, `toggle`, `skip`, let-go glyph | none — a hand already answered *where to?* |
| **blank** (at its gear) | screen | `true` | `rest_of($bar.home)` | none | let-go **with word** | none |
| **landing / quiet** | screen | `true` | `LANDING_SAID` / `QUIET_SAID` | none | let-go **with word** (quiet: "Let go and play here") | none |
| **detached screen** | screen | `false` | `""` | the row's own fold | `toggle` only (`press_of`) | `Attach to …`, whole row |
| **this hand's own sound** | `""` | `false` | `""` | from `$bar` (own pose) | `prev`, `toggle`, `cast`-door | `cast` = `$door$` |

Two things fall out for free: **`blank` and a detached idle screen are the same
row** (`!holds_of(row)`: name + `rest_of`), and **`landing`/`quiet` are one row
with a different sentence** — today those are two markup branches plus a whole
separate `.strip` block.

### What `SoundPill` keeps, and what it loses

`SoundPill` **stays a component** — `Machine.svelte`, `Player.svelte`,
`tavla/MediaBand.svelte`, `Home.svelte` mount it, and its shape is a *capsule*
(one line, the name woven through the wave), not a card with a floor. What it
loses is only the room: `Screens.svelte` stops mounting it (both mounts, `379-401`
and `609-635`), and with them the room loses the pill's own `wave_secs` (`168`),
`total` (`173`) and `clock` (`201`) — three folds the room *already* runs for every
row, including the attached one (`ask()` at `186` asks `peaks_of`/`row_words` for
**every** row in `rows`, and `rows` includes the attached device).

It is **not** the attached row's body: the pill owns the *element* (its `open` door
hands its own DOM to the cast card, and its `Download` chip saves the bytes) — the
room's row has neither, and giving the row a `src`/`name` just to keep the chip
would be adding a prop to delete an abstraction. The one thing the pill keeps that
the room borrows today is the *sleeve*: the row draws its own `.pic` from
`poster_of`, same rung.

### How the attached case gets the screen mark

`here={true}` → the row draws `SCREEN` in `--serration` (the accent) at the **left
of the words**, in the same slot a detached row leaves empty. That is the owner's
sentence exactly: *add a screen mark when attaching*. It also deletes the four
`.where` spans (mark + name inside a chip that read as *a stray tag*): the row's
faint line already leads with the screen's name (`line_with_name`, `Screens:265`),
so **the name is said once, in the line, and the mark is the only thing in the
slot**. The let-go becomes the row's last glyph, and `marks.js` gains `ATTACH` and
`LET_GO` beside `SCREEN` so the mark and its twin are spelled once (today the
let-go path is inline twice at `415` and `453`).

### The fold rules — precisely

- **A screen appearing: `in:fold` on its row's slot.** An *intro* does not defer
  insertion, so nothing holds the flow; `fold` = `fade` + a small `y`/scale,
  `DIP_MS` (`@utils/dip`), reduced-motion a cut. Applies to a new screen in the
  `{#each}` **and** to the head appearing at the top.
- **The hand's own row: `in:fold` + `out:fold`.** Legal because it is an `{#if}`
  and it is **last** — its outro holds only the container's own height, nothing
  below it moves. `fold`'s outro must animate **height/margin as well as ink**
  (`slide`+`fade` shapes), so the room's box *collapses* over the outro instead of
  standing 86 px tall and then jumping. That is the difference between a fold and
  the bug in `#268`.
- **No `out:` inside the keyed `{#each}`, ever** — Svelte 4 removes a keyed item
  with `outro_and_destroy_block`, which keeps its DOM *in the flow* until every
  pending outro ends (`screens.test.js` cell 8's own measurement: 10 frames,
  122 px). A **screen leaving is a cut**, and that is honest: a screen going quiet
  is not an act of the hand's, while the hand's row coming and going is.
- If the owner ever wants a leaving screen to fold: the *only* legal shape is
  `out:fold` with the height animation, so the flow shrinks smoothly rather than
  holding — and cell 8 becomes "every `out:` on a row animates its height", pinned
  by asserting the transition name in the source slice. **Recommend not doing it
  in this migration.**
- If Svelte 4 refuses `in:`/`out:` on a component (the house already records that
  it refuses `out:` — `dip.js`'s own note), put the transitions on a wrapper:
  `<div class="slot" in:fold><ScreenRow …/></div>` with `.slot { display: flex; }`
  — one extra element, no box drawn, and the height collapse works because the
  slot is what the flow sees.

---

## 4. The migration, as commits

Each is green, each is one read. Order is dependency order, which is also small →
large.

**0. `the five cells the last round left red`** — test-only, so the tree *has* a
green baseline. `web/apps/talebox/screens.test.js`: cell 21 `> 1.5` → `> 0.05`
(`screen.js:783`'s real threshold; the rule did not change, the constant did);
cell 23 add `Image` to `FREE` (`screens.test.js:539-557` — `Image` *is* a platform
global, so the surface at `rilti/Bar.svelte:490` is right and the list was short).
**Delete** cells 5, 15, 18 — the rules they pin (`a strip on the hand's own card`,
`==="where own"`, the pill's `open` in the room) describe markup `9f3b2e74`
removed; their surviving half (one card, one shape, two owners) is re-pinned
structurally in commit 6. `node --test apps/talebox/screens.test.js` green.

**1. `one readout`** (S1) — `media.js` gains `clock`/`clock_of`; `time_readout`
deleted; `cue_read.js:809-812` re-exported from media through the `cue.js` barrel;
`SoundPill:201-206`, `Player:398-401`, `Screens:298`, `rilti/Bar:242` call the
door. Retune `shell.test.js`'s "the room's clock is `@utils/media`'s…" cell (it
pins `cue_read.js`'s *spelling*; point it at `media.js`), `media.test.js`'s
`time_readout` cells (rename), `cue.test.js`'s `clock(61.7)` cell (import path
only).

**2. `a still is words, not a clock — once`** — `cue_read.js` gains
`screen_at(row, now)`; `Screens:297 at_of` deleted in its favour; `bar.js:371`
drops its own `transport_of` gate and uses `screen_at` for `position`;
`bar.js:772` keeps its own (it has a bar, not a row). −8. No test cells change
(`playing_on`'s cells read behaviour).

**3. `one hold, one memory`** (S2) — `hand.js` as §2: `held_row` → `hold`,
`line`/`held_at`/`seeks` deleted, `detach`/`let_go_here` forget the device,
`remote$` publishes one clock, five dead fields gone; `bar.js:710`.
**`room_draw.test.js`'s three cells must stay green untouched** — they pin the
behaviour, and that is the proof this commit is a refactor and not a change. Add
one cell: *a cold page's hold memory answers the row's own second* (call `hold`
twice with a device that has no entry). `screens.test.js:19` (one claim store) is
unaffected.

**4a. `the detached row is one component`** — new `ScreenRow.svelte` with the
*detached* shapes only (live + idle); `Screens.svelte:472-599` becomes one
`{#each}` of `<ScreenRow>` calls; the row CSS moves. `Screens.svelte`
`name_of/word/title_of_row/line_of/shown_name_of/line_with_name/pic_of/
peaks_of_row/secs_of_row/live_of/press` stay in `Screens.svelte` as the caller's
folds. Retune cells 6, 7, 9, 10, 12 by reading `ROOM + ROW`.

**4b. `the head is the same row`** — `Screens.svelte:314-423` (bar), `424-465`
(landing/quiet) and `605-637` (own) become three `<ScreenRow>` calls; `SoundPill`
leaves the room; `marks.js` gains `ATTACH`/`LET_GO`; `at_of`/`clock_of`/
`secs_of_row` collapse into the one `screen_at`+`face` call. Retune cells 11, 13,
14, 17, 20; delete cell 18's subject (`open` is no longer in the room — replace it
with *the room mounts no `SoundPill`*); retune `cast.test.js`'s three `SLOT` strip
cells (`PILL`'s own cells stay). **New cell:** *the own row and a screen row are
the same component* — `assert.match(ROOM, /<ScreenRow[\s\S]{0,200}?device=""/)` +
`assert.match(ROW, /export let here = false/)`.

**5. `the fold`** — `@utils/dip` gains `fold` (in/out, `DIP_MS`, height-collapsing
outro, reduced-motion a cut); `in:fold` on every row slot, `in:fold`+`out:fold` on
the own row's `{#if}` slot. Retune cell 8: keep the *source* rule
(`assert.doesNotMatch(others-block, /\bout:/)`) and the measured comment, replace
the compiled `create_out_transition` assertion with *the own row's outro is a
height-collapsing fold* (`assert.match(ROOM, /out:fold/)` +
`assert.match(dip_source, /height/)`).

**6. `the cells the row retired`** — sweep: any assertion still reading a `.strip`,
`.where`, `.strip-go` or the pill inside the room is deleted with a one-line note,
since the rule it pinned (a *second* box under the bar) no longer exists.
`home.test.js`'s `SLOT` cells and `cast.test.js`'s `SLOT` cells are re-pointed at
`ROOM + ROW`.

---

## 5. What I would NOT do

- **Don't merge `ink_at`'s drawing memory into the store.** It is the one thing
  that must stay per-surface: a *frame*'s fraction, at 60 Hz, on one face. The
  store answers a second once per tick; the ink answers a pixel per frame, and it
  carries `was` (`Waveform:275`) across frames of a mount. Two rooms drawing one
  screen at 1 Hz and 60 Hz need different memories and both are right.
- **But do delete ink's copy of the *flip* rule.** `ink.js`'s
  `if (!was.playing && position < was_at)` exemption exists only because a pause
  lands as a word merged onto an older sample — exactly what `bar_held` now
  prevents, with identity. Once S2 is in, every screen path into `Waveform`
  (`$bar.position`, `at_of(row, now)`, `playing_on`'s `follow.position`) is a held
  number; the generic `Math.max(carried, sample_at)` already holds the flip.
  Deleting the exemption keeps `ink.test.js`'s two cells green (they assert the
  *held* outcome) and removes six lines of a rule that is now stated twice. Ship
  it as a *separate* small commit after S2, so a red cell proves which layer owns
  the truth.
- **Don't touch `bar_held` / `expected_at` / `row_at` / `seen_at`.** These are the
  one copy of four different questions (stand-or-climb, sample→second,
  age→instant, is it still a hold) and each is already the only door.
- **Don't unify the two press roads.** `Screens.svelte::press` →
  `cast(device, press_of(row).verb, {row})` sends an act *at a screen this hand is
  not on* and carries the row it was read off; `bar_toggle`/`bar_seek`/`bar_prev`/
  `bar_skip` go through `press_act(bar_state(bar))` because the hand *holds* the
  transport and the film may own the channel. Different questions, different
  memory (a claim vs. none).
- **Don't unify `stores/screen.js::echo` with anything.** It is the *writer* of the
  sample (`position` + `sampled_at` on the device's own clock) and the only place a
  sample is created. A "one clock" pass that made the echo read a fold would put
  the page's arithmetic on the wire.
- ~~**Don't touch `rilti/Bar.svelte` beyond the clock spelling.**~~ **Superseded by
  the owner's word: *bar too*** (2026-12-03). The bullet looked right: the bar is a
  *fixed, panel-shaped* surface with its own two-ends readout (§11.4, §12.8), and it
  already reads `strip_of_bar`, which is the fold. But that is exactly the state the
  owner called the disease — **a third drawing of the one card** — and *redesign* is
  not what moving a drawing is: the truth was shared already, and only the **markup
  and geometry** were a third copy. They are `ScreenRow`'s `bar` shape now.
  `Bar.svelte` keeps what the bullet was protecting: its folds (`strip_of_bar`,
  `on_bar_of`, `named`, `live`, `door_row`, `playing_on`, `place`, `clock`, `cover`,
  `open_say`), its measured wrapper (`bind:clientHeight`, every `data-*` the lane
  pins, `--bar-tint`) and its verbs. **The geometry is still the bar's** — the
  numbers ride the peaks' band and *Playing on <screen>* takes its left end — which
  is why the row's one `shape` branch draws that band instead of a second surface.
- **Don't make the `{#each}` items outro.** Restated because it is the one thing
  in this list that would undo a measured fix.
- **Don't merge `screen.js::783`'s 0.05 s with `sound`'s 1.5 s stride.** One asks
  "did a hand name a second" (an intent, no anchor); the other asks "did the
  element jump" (a real discontinuity). `9f3b2e74`'s own bug was borrowing 1.5
  where 0.05 belonged.
- **Don't fold `Player.svelte`'s `room`/`following`/`mine` into `playing_on`.** It
  is a source choice with a fourth input (`mine`, *does this element hold the
  record*) that exists because of a measured backtrack; `playing_on` answers
  *which screen*, not *whose face is this*.

---

## 6. Where I am unsure, and the cheapest proof

1. **`in:`/`out:` on a component in Svelte 4.** The house says `out:` is refused
   (`dip.js`); the audit could not compile (no `node_modules`). Cheapest proof: a
   one-line `parcel build` of a throwaway `<Comp in:fade/>`, or just take the
   `.slot` wrapper — it costs one element and zero risk.
2. **Whether the merged hold survives a re-attach.** The claim is that a
   page-lifetime map is right *if* `detach`/`let_go` forget the device. Cheapest
   proof: in `room_draw.test.js` (the fake box already stands the room up),
   sequence pause → detach → attach → echo, and assert the bar's `data-position`
   never exceeds the truth and never stands on a pre-detach second.
3. **Whether the head can draw *entirely* from the row** (so `$bar` keeps only
   noise and verbs). `ask()` and `rows` suggest yes, but `$bar.id` (the
   transport's record) vs `said[device].record` (the list item) can differ by one
   read landing; if they can, the head's wave would be a record behind for one
   beat. Cheapest proof: a `room_draw.test.js` cell that mounts the room-attached
   state and asserts `peaks_of` was asked for exactly the record the pill would
   have asked for — one fake-box write, one `peaks` spy.
4. **Whether losing the download chip and the pill's `open` door on the room's own
   row is acceptable.** It is a *deletion*, and the chip lives in rilti's bar and
   the record's own player — but it is the owner's hand. Ask him in one line before
   commit 4b; if no, the row gains `src`/`name` props and the chip stays (and the
   "same component" claim holds anyway).
5. **`screens.test.js`'s churn in 4a/4b.** Twelve cells read `Screens.svelte`'s
   *text*. The audit has not measured how many break, because it could not run the
   suite. Cheapest proof: commit 4a alone, run the file, and let the failures write
   the retune list — that is why 4a and 4b are two commits.
6. **`FRESH_TICK_MS` vs the claims' 1 s tick after the merge.** The roster repaints
   every 5 s; the claim every 1 s. With one memory, the roster's 5 s repaint will
   pick up the claim's held numbers (fine, they only climb) — but on a page where
   *only* the roster runs (a picker, no attachment) a detached row's hold still
   lands at 5 s. That is today's behaviour; it is flagged so nobody is surprised
   that merging the memory does not merge the cadences.
