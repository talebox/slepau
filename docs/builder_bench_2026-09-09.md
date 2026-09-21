# Builder, room and bench (2026-09-09)

> **Status: §1–§2 resolved, and their subject since dissolved (swept 2026-09-11).** The open
> questions (§6) came back answered and were ratified into **`docs/room.md`**,
> which landed the same day: the room merge (the tabs are the views), the
> snapshot doors (`/kurji/facts/mine`, `/kurji/facts/places`, `/lanli/marks`),
> the local engine (`engine.js`), and the Room/Rail/Field split, which deleted
> `ViewBuilder`/`ViewGrid`/`ViewPage` (`a48a0757`). Track A and B below are
> done; **Track C — the bench (§3) — is still open** and is this document's
> remaining life. §1–§2's audit and §4's citations name the pre-merge
> components: read them as history — the cells the merge closed are marked so
> in §4.

> Produced 2026-09-09 at commit `9e0789d9`
> by three parallel read-only deep-dives — the builder's fidelity against the
> play prototype, kurji's information architecture, and lanli's test coverage
> and tuning surface. Every claim below is grounded in file+line evidence at
> that commit and the seven most consequential were re-verified by hand
> (marked ✔). **Line numbers will drift — grep the quoted code, not the
> number.**

Scope: what the port of the play view builder actually landed
(`631af0f8`, `5ba21a70`, `14751427`), why it does not feel like the room it
came from, whether Views should be a tab at all, and what it would take to
test the librarian without `dev up` and a folder of real photos.

**The one-sentence verdict.** The port is faithful *in structure* — same seven
strips, same detent grammar, same slab bars, same tree arithmetic — and
unfaithful in the three things a person actually feels: **colour** (six
distinct hues became four theme tokens, two pairs of which are the same
hue ✔), **response** (everything synchronous in the prototype is now one to
three debounced round trips, and the grid lags a chip tap by about a
second ✔), and **density** (a 34–46 px abstract cell grid became a 9 rem
photo grid ✔). None of the three is blocked by a missing door. Separately:
the Views tab was never ratified by any design doc and every doctrinal line
points the other way — but "the Library is a view with no chips" is **false
on the wire** until `Filter` can say *on the counter* ✔. And lanli's coverage
is far better than feared (159 tests in 1.5 s) while its *tuning* is almost
entirely unmeasured — `near.rs` has the only labelled fixture corpus in the
crate, and it is the one module whose thresholds are defensible.

---

## 0. How to work this doc

§1 is a fidelity report: read it as a work list, in the order given, because
the order is "how much of the felt difference each item buys". §2 is a
decision — it needs a human's nod before anything moves, and it names one
server change that must land first. §3 is a design brief for a thing that
does not exist yet. §4 is the findings ledger: the things that are bugs
regardless of what we decide about the rest. §5 sequences all of it.

Three conventions borrowed from `docs/robustness_2026-09-06.md`: findings
carry evidence, not opinion; "blocked" and "not built" are kept strictly
apart; and anywhere the docs and the code disagree, the disagreement is
itself the finding.

---

## 1. Why the builder doesn't feel like the play room

The port's structure is right. `.room` really is `position: absolute; inset: 0`
with the panes scrolling inside themselves (`ViewBuilder.svelte:1010–1019`),
and nothing in the shell fights it — `#island` is already
`position: relative; contain: layout paint; overflow: hidden`
(`web/apps/talebox/shell.scss:152–163`), which is exactly the contract that
CSS wants. `kurji/Bar.svelte` is a near-line-for-line port of
`play/Bar.svelte` including the pixel `fits()` measure; `Chip`, `Detents`,
`.strip`, `.sdot`, `.fold`, `.ask`/`.tok`, the histogram and `TreeBox` are
all faithful. So the gap is not "unfinished" — it is five specific
regressions.

### 1.1 Colour — the headline ✔

The prototype gives every strip its own hue, inline:

| strip | play (`Strips.svelte`) | real (`ViewBuilder.svelte`) | resolved |
|---|---|---|---|
| Words | `hsl(50 70% 55%)` `:1295` | `var(--tone-warn)` `:663` | oklch(.72 .15 **85**) |
| People | `hsl(330 60% 60%)` `:1385` | `var(--serration)` `:715` | oklch(.72 .15 **180**) |
| Places | `hsl(265 55% 62%)` `:1452` | `var(--links)` `:769` | oklch(.72 .20 **180**) |
| Shelf | — | `var(--tone-ok)` `:841` | oklch(.72 .15 **150**) |
| When | `hsl(35 80% 55%)` `:1578` | `var(--tone-warn)` `:869` | oklch(.72 .15 **85**) |
| Kind | `hsl(205 60% 55%)` `:1644` | `var(--tone-ok)` `:944` | oklch(.72 .15 **150**) |
| Arrival | `var(--text-muted)` `:1667` | `var(--text-muted)` `:965` | oklch(.68 .024 180) |

kurji's island is `hue_offset: 30` over `--hue: 150`
(`web/common/stores/registry.js:58–67`, `optics/styles/water.css:72–74`), so
`--h = 180`. **People and Places are the same hue**, differing only in
chroma; **Shelf and Kind are the same colour**; **Words and When are the same
colour**. Seven strips wear three perceptually distinct colours, all in the
green-cyan-olive quadrant. The prototype's rail is a spectrum you navigate by
colour; the real rail is monochrome teal with an olive stripe.

The same choice propagated down into the chips, and this is where it costs
information rather than just charm:

- **Kind chips lost their hue and their glyph.** Every kind chip is
  `var(--tone-ok)` (`:953`) with a plural word. `lens.js:23–32` *defines*
  eight per-kind hues and uses them for the grid lens and a tree mini's
  placeholder — but never for the chips. The glyph table
  (`play/corpus.js:257–266`) was not ported.
- **Shelf chips lost their traffic light.** keep/tuck/system were 150/45/0
  (`Strips.svelte:570`); all three are now `var(--tone-ok)` (`:850`).
- **Vocabulary chips lost their type hue.** `{label: 265, person: 330, event: 190}`
  (`Strips.svelte:744`) told you at a glance whether a suggestion was a
  place-word, a face or an occasion. Now all `var(--tone-warn)` (`:701`),
  with the type only in a tooltip.
- **Person hues got less separable.** `i * 360 / 14`, evenly spaced, at 60 %
  saturation (`play/corpus.js:339–341`) became a hash mod 360 at 45 %
  (`anchors.js:67–71`) — collisions and clumps are now possible, and every
  name is duller.

Two things did survive exactly: the ten anchor hues (`anchors.js:25–36`,
`anchor_css` at `:47–52`) and the date ramp (`lens.js:114–118`). Those are the
prototype's best colour ideas and they are intact, which is why the fix is
cheap — the basis is already there.

### 1.2 Response — a tap costs a second ✔

The prototype: `pick_chip` → `toggle_chip` → one reactive sweep
(`Strips.svelte:376–506`) → grid, counts, histogram, detents and tree all
repaint in the same frame. The grid *is* the acknowledgement of the tap.

The real one: `pick()` (`:280`) → `commit()` → `save()`, a **900 ms trailing
debounce** (`:179–191` ✔) → `PATCH /kurji/views/{id}` → `preview.refresh()`
→ a socket request (`ViewGrid.svelte:134–139`) → a new page → a thumbnail
fetch per new cell. Meanwhile the rail's own numbers ride a *separate* 400 ms
debounce (`:261`), and chip paint a third (`:383`), and the Places tints a
fourth (`:462`).

So: the pill lights now, the numbers move at ~400 ms, the grid moves at
~900 ms plus two round trips. A chip tap is not a keystroke and should not
be priced like one. The debounce exists because the only door that pages
records resolves *a stored membership* (`kurji/src/socket.rs:148–157`), so
anything the grid shows must be written to the record first — see §1.7.

### 1.3 Density — 6 cells across, not 25 ✔

One declaration:

```css
/* play — Strips.svelte:1911–1912, cols/row measured in JS at :935–941 */
.grid { grid-template-columns: repeat(var(--cols, 12), minmax(0, 1fr));
        grid-auto-rows: var(--row, 3em); gap: 3px; }   /* cell_px 34 | 40 | 46 */

/* real — ViewGrid.svelte:223 */
.cells { grid-template-columns: repeat(auto-fill, minmax(9rem, 1fr)); }
```

The measured `--cols`/`--row` machinery exists in the real one
(`ViewGrid.svelte:94–104`) and is applied **only** to `.cells.tree`
(`:231–232` ✔). The flat preview is the ordinary gallery at 144 px a cell —
about six across where the prototype had twenty-five. A lens sweep over six
big photographs does not produce a legible pattern, so the whole
"field of meaning you paint" reading survives only in Tree.

The cell itself lost four carriers of information:

| | play `.cell` (`:1916–1951`) | real `.cell` (`ViewGrid.svelte:250–272`) |
|---|---|---|
| paint | the cell **is** the colour (`color-mix`) | an `<i class="wash">` at `mix-blend-mode: color` |
| lens alpha | `var(--tint)`, default 0.4 | hardcoded 0.55 (`lens.js:177`) |
| certainty | `box-shadow: 0 0 0 2px var(--ring)` on a told or literal hit | **none** — `--ring` doesn't exist |
| person | a 6 px dot in the person's hue (`:1933–1941`) | none |
| date | a `0.6em` caption under the date lens (`:1942–1951`) | none |

`mix-blend-mode: color` over a photograph preserves luminance and replaces
chroma. That is the *right* call for real pictures and much weaker than a flat
swatch; combined with six-across it is why the lens reads as a tint rather
than a signal.

### 1.4 Stillness — four slots still move ✔

The prototype's header comment leads with the promise that nothing may grow,
shrink, appear or reflow while a finger is in the drawer
(`Strips.svelte:16–21`). Two slots were ported with it and four were not:

| slot | play | real |
|---|---|---|
| Words vocabulary | `height: 6.4em` `:2195` | `height: 6.1em` `:1349` ✅ |
| detent row | `height: 1.9em` `:2115` | same, `Detents.svelte:54` ✅ |
| People, open | `.row.people { height: 6.4em }` `:2203` | plain `.row.two` — **no height** ❌ |
| Places, open | `.row.scroll { height: 10.7em }` `:2210` | `max-height` ❌ |
| When histogram | always 48 bars `:1609` | `{#if has_span(...)}` else a one-line hint (`:892–926`) — the strip shrinks ~3.5 em when a clock places nothing ❌ |
| Machines / held folders | n/a | `{#if ...}` (`:981`, `:814`) — appear when a door answers ❌ |

And two rows above `.split` are conditional, so the *panes* resize under the
hand: the group-by input (`:580`) and `.tip` (`:590`). `.tip` is the worst —
`optics/styles/index.css:240–250` gives it a dashed outline, `1em` padding and
`1em` block margin, roughly 80 px, and it appears whenever
`counts.complete === false`, which on a box whose librarian is busy is
intermittent. `.head` also has no fixed height (`:1041–1048`) where the
prototype pinned it at `2.6em` with everything `nowrap` (`:1808–1814`).

### 1.5 Typing is no longer a direction

In the prototype the live tail is a token the moment you type it
(`Strips.svelte:284–296`): it gates matches (`:405–412`), carries its own
detent row, and paints. Enter only buys it a durable pill (`:662`).

In the real one `asked_q` lands 350 ms later (`:233–237`) and does exactly one
thing — filters the six vocabulary chips (`rail.js:163`). The membership is
untouched, so **the grid, the total, the histogram and every other strip's
number do not move until Enter** (`:297–305`). Typing `receipts` reorders six
pills and nothing else. That is the difference between a search box and a
direction.

The grid half is blocked (§1.7). The *counts* half is not: the counts door
already prices arbitrary candidate filters (`views.js:757–770`), so adding
`make_filter("text", q)` to `plan.candidates` would let the Words detent row
read `receipts — certain 41 · likely +250 · maybe +900` before Enter.

### 1.6 The rest of the diff, itemized

Ported faithfully, do not touch chasing parity: the detent grammar
(`Detents.svelte`, `views.js:573–582`), `?`-for-null (an improvement — the
prototype had no null case), pinning a chosen chip back into the top-N
(`rail.js:78–89`), quiet-but-present pills (`Chip.svelte:40`), the histogram
drag including reading live while the record waits for pointer-up (`:479–509`
— also an improvement), the clocks with their blank counts, `Recent/Closest`
as a *real* server order that says when it fell back
(`ViewGrid.svelte:156–158`), the tree's arithmetic and its two documented
improvements on the prototype (a record in two folders gets a cell in both;
boxes that don't fit dissolve with a line saying how many — `tree.js:249–252`,
`docs/kurji.md:652–669`), the near-misses strip, and the abandoned-draft
courtesy.

Regressions worth a line each:

- **You can't choose which chosen chip the detents drive.** The prototype
  lets you click a pill to select it (`Strips.svelte:820–834`); here clicking
  a chosen chip *removes* it (`views.js:368`), and `tuning()` falls back to
  the last one (`rail.js:150`). With two labels chosen the first is
  untunable.
- **Four strips paint the same lens** ✔ (`:664`, `:716`, `:770`, `:842` all
  `lens_on("meaning")`), and the legend says the same sentence four times
  (`:607–614`). Three of the prototype's lens kinds — `person`, `shelf`,
  `strength` — have no counterpart at all.
- **A slab's first hover paints nothing** for at least 400 ms plus a round
  trip, where the prototype painted from a local anchor
  (`Strips.svelte:763–767`). The Places bar is also one flat `var(--links)`
  until `/lanli/colours` answers (`:462–470`).
- **`+N` goes silent on the second dimension.** `widens` is only true inside
  `any_of`, and the flat three-group grammar allows exactly one `any_of` at a
  time (`views.js:322–351`). Choose a person then a label and the label
  strip's pills switch from `+250` to a bare `250` mid-gesture — a different,
  narrower claim. Honest, and blocked by the wire.
- **No render limit line.** The prototype says
  `{N} more match — narrow it down, or show more` with a doubling button
  (`:1238–1247`). The real grid is one page of ≤ 96 (`store.js:137–141`,
  server cap 100 at `socket.rs:26`) and **says nothing about the rest**,
  even though `counts.total` is on screen. This also starves the tree, which
  is built from the page rather than the membership.
- **Choosing Tree writes the view.** The prototype's Flat/Tree is a local
  toggle (`:1216`); here it is one of six options in a `<select>` that
  PATCHes (`:203–206`). Looking at your matches a different way should not be
  a write.
- **No drawer collapse.** `.split.closed` has the CSS shape (`:1892–1894` in
  play) but there is no ✎ toggle, so you can never see the result full width.
- **The head says less.** The prototype's line is
  `{count} of {total} · {places} places · {loose} added by hand · {undated} undated`
  (`:1191–1199`); the real head is `"N things"` plus the undated clause. And
  `inventory_line` — the function that renders the doc's own promised
  "3 people named, 14 events guessed, 61 things that look like invoices"
  (`docs/kurji.md:260–262`) — is **dead code**, referenced only by its test.
- Minor drift: pill rows no longer re-pack (`.row` lost its `auto-fill`
  `minmax`, so every row is hardcoded `.two` or `.three`); `.chip.soon`'s
  dashed "the wire can't ask this yet" border is gone, correctly, because
  items 4 and 7 closed those gaps; segmented controls became joined form
  controls; slabs sit on `var(--background)` rather than a hardcoded dark, so
  they read flatter in a dark room; the live `--speed` knob is gone (right for
  shipping).

### 1.7 Blocked vs not built

**Blocked, and correctly refusing to fake it:**

1. **Per-record strength**, hence the `strength` and `token` lenses and
   relevance tint. The paged answer carries no score; `lens.js:13–17` says so
   and `docs/kurji.md:684–686` refuses to invent one. `POST /lanli/closest`
   produces a rank that is consumed server-side and thrown away
   (`socket.rs:176–195`). *Unblock: put the score on the paged record.*
2. **A live preview of an uncommitted question.** Only
   `views/{id}/paged` pages records, and it resolves that view's *stored*
   membership (`socket.rs:148–157`). This is the root cause of §1.2 and half
   of §1.5. *Unblock: a read-only paging door that takes a membership.*
3. **The resolve popover** (`Strips.svelte:1695–1727`) — the readout of which
   real folders a word resolved to, each with an × to drop it. Needs a
   word→places door and a per-path exclusion in `Membership`. Note
   `docs/kurji.md:668–669` says "paths stay output — there is no folder
   picker and there never will be", which the popover does not violate: it is
   a readout with an escape hatch, not a picker.
4. **`+N` on every same-dimension chip** — needs a nested `any_of`, a real
   grammar change the doc argues against.
5. **A `person` or `shelf` strip lens**, and a **`mtime` date lens**
   (`lens.js:90–95`) — all three need per-record lanli facts on a page that
   carries kurji's `Media` and nothing else.
6. **A tree over more than a page** — `places` rides only on a paged answer
   (`socket.rs:229–243`), capped at 100.

**Just not built** (all pure client work): the `N more` line and page
accumulation — `All.svelte:544–570` already does exactly this against the same
resource; a live count for the word being typed; the header's spread line and
`inventory_line`; the drawer toggle; a local Flat/Tree toggle; per-kind,
per-shelf and per-type chip hues; the kind glyph; the person dot; the date
caption; the certainty ring; and the dense measured grid in the flat preview.

FIXED: `docs/ui/atlas.md` was re-rendered (`52f0dbf6`) — it carries
`Room.svelte` (`:181`) and all five doors this paragraph said it predated
(`views/counts`, `/lanli/colours`, `/lanli/anchors`, `/lanli/devices`,
`views/{id}/paged`).

### 1.8 The close-the-gap list, ordered by felt difference

| # | item | files | size |
|---|---|---|---|
| 1 | Per-strip hues again, pushed down into kind/shelf/type chips + the kind glyph | `ViewBuilder.svelte` (7 `--sc` sites, `:701`, `:731`, `:850`, `:953`), `lens.js` | S |
| 2 | Make tap→grid feel immediate: price a chip tap differently from a keystroke, refresh off the membership rather than the PATCH's completion | `ViewBuilder.svelte:179–197`, `ViewGrid.svelte:134–139` | M |
| 3 | Densify the builder's flat preview — apply the measured `--cols`/`--row` path that Tree already uses | `ViewGrid.svelte:94–104, 223–235`, `lens.js:175–179` | M |
| 4 | Stop the rail jumping: fix the four slots, pin `.head`, move `.tip` and group-by out of the column flow | `ViewBuilder.svelte:580–594, 727, 892–926, 1041–1048, 1341–1364` | S |
| 5 | Typing as a direction, as far as the doors allow (the counts half) | `ViewBuilder.svelte:233–244`, `rail.js:160–180` | S |
| 6 | Distinct strip lenses where the data allows; stop the legend repeating itself | `lens.js:120–171`, `ViewBuilder.svelte:607–624, 664–966` | M |
| 7 | `N more` + page accumulation (also fixes the thin tree) | `ViewGrid.svelte`, `store.js:137–141` | M |
| 8 | The head's honest spread; revive `inventory_line` for the blank question | `ViewBuilder.svelte:552–557`, `views.js:499–504` | S |
| 9 | Cell markers: the certainty ring, the person dot, the date caption | `ViewGrid.svelte:250–272`, `lens.js` | S–M |
| 10 | Drawer collapse; a local Flat/Tree that doesn't PATCH | `ViewBuilder.svelte:203–206, 574–576, 657` | S |
| 11 | The resolve popover | lanli + `kurji/db/views.rs` + web | L (blocked) |
| 12 | Per-record strength on the paged answer, then the strength lens | `kurji/src/socket.rs:148–250`, web | L (blocked) |
| 13 | `atlas render` | generated | S |

Items 1–5 are, in this reading, most of "nowhere close to what we had in
play", and none of them is blocked.

---

## 2. The room — should Views be a tab?

### 2.1 What it is today

`BASE = /app/kurji`. Four routes (`Index.svelte:199–211`): `attic/*rest`,
`albums/*rest`, `views/*rest`, and `All` as the fallback. `Views` is a
second-level router, string-parsed rather than routed
(`Views.svelte:41–45`): `""` → the card shelf, `new` → mint and redirect,
`{id}` → `ViewPage`, `{id}/edit` → `ViewBuilder`.

The room switcher is not in the shell — it is `LensBar.svelte:26–36`, a table
of four rooms, of which line 35 is Views. Every room mounts it with its own
`active` name. One asymmetry matters: `All`'s home tap clears facets *in
place* (`All.svelte:251–260`), while `ViewPage`'s and `ViewBuilder`'s navigate
*out* to the shelf. **Tapping "Views" while inside a view throws the view
away.**

State (`store.js`) is mostly not shared: `lens$`, `search$`, `kind$`, `sort$`,
`lanli_hits$` and `timeline_nudge$` are read by `All.svelte` and nothing else;
only `editing_id$` is genuinely island-wide. `ViewBuilder` and `ViewGrid`
touch **none** of them — they hold everything locally. Two consequences:
the builder's preview has no `on_open`, so you cannot open a cell in the
lightbox from the builder at all; and `ViewPage.open()` explicitly *blanks*
`view_list$` (`ViewPage.svelte:69`), so the lightbox's ←/→ is dead inside a
built view (§4.2 below).

### 2.2 The tab was never ratified

The phrase "a fourth room beside Library, Albums and Attic" appears exactly
twice in the tree: in the commit message that created it (`00d15c17`) and in
the comments that commit wrote about itself (`Views.svelte:3–5`,
`Index.svelte:206–209`). Both cite `docs/kurji.md`. **`docs/kurji.md` says no
such thing.** The decision that *was* deliberated is "a room, not a new
island" — and "a room beside …" rode in as its unexamined complement. The
brief those comments cite (`CONTRACT-views.md`, "the phase 7 brief", cited
from five places) is not in the tree, so there is no ratified document behind
the citation either.

Every doctrinal line points the other way:

- `docs/kurji.md:143–150` — "**The old facets stop being special —
  `by-date/` is just `view(everything, layout: by-date)`**", and the starter
  set ships as exactly that. `ensure_starters` really does mint `timeline` as
  `(Membership::default(), Shape::ByDate)` (`views.rs:2183–2205`): the
  Library as a blank question, already on disk.
- `docs/kurji.md:267–269` — in the mount, "**with exactly one view the level
  collapses — `kurji/` *is* that view**". A view is not a sub-room there.
- `docs/ui/interiors.md:144–147` — "**The family album is a lens on the
  warehouse, not another room.**" The house already ruled on this exact
  question for Moments.
- `docs/kurji.md:258–265`, the section the code cites, asks for "**a web
  surface** … inventory-first". Not a room, not a tab. And what landed is a
  card list with neither counts nor thumbs (`Views.svelte:108–124`) — not
  even the thing that sentence asked for.
- The organizing idea — "**the preview is the view — build it by
  touching it**", one screen, two panes — is what `631af0f8` built,
  inside a tab.

And the prototype's own IA is the answer in twelve lines
(`Strips.svelte:1170–1184`): **the tabs are views. "Library" is one of them.
There is no "Views" tab — there is a `+`.** The design line
("a view is a standing question") carried into the port; the IA line did not.

### 2.3 The blocker nobody wrote down ✔

**"The Library is a view with no chips" is false today.**

| surface | population | evidence |
|---|---|---|
| Library, gallery lens | owner's records where `on_the_counter` — **attic excluded** | `socket.rs:83, 93`; `def.rs:385–396` |
| Library, timeline lens | `owned` / `by_taken` — **both wings**, a/v/image only | `timeline.rs:1–4, 128–135, 166` |
| any view, blank membership | `owned` — **both wings, all kinds** | `views.rs:2377–2381` ✔ |

`on_the_counter(m) == Arrival(Drop) || m.counted` (`mod.rs:548–551`), and
`Filter` has **no variant for `counted`** ✔ — which is why the "added by
hand" starter is `all_of: [Arrival(Drop)]` and is *not* the Library. The
Library's exact population is inexpressible as a `Membership`.

Worse, the Library room already changes universe under the user: tapping
"Docs" or opening search flips `sync_door` from timeline (both wings) to
gallery (counter only) (`All.svelte:229–237`). That is the same dishonesty in
miniature, and any merge either fixes it or inherits it.

Fix options, in order of honesty: (i) add `Filter::Counted` — or
`Filter::Wing(gallery|attic)` — to the enum, which the `Unknown` codec
(`docs/kurji.md:480–503`) already makes forward- and backward-safe;
(ii) keep "which wing" as a room-level control *outside* the question, drawn
as a chip that says what it is; (iii) declare the merged Library to be both
wings and accept ingested attic files in the grid.

### 2.4 The one sentence that defends two rooms is stale ✔

`docs/kurji.md:155–158`: "the door is the counter's own listing and
**deliberately never sees the attic**, while the `timeline` starter is a view
over the whole corpus, attic included. Two surfaces, two jobs."

`slepau/kurji/src/timeline.rs:1–4`: "the caller's media by capture date …
Authenticated and owner-scoped, **both wings (the gallery and the attic** —
this is a *view for the owner*, not a listing others see)." Confirmed by
`:128–135`, `:143–145`, `:166`, all of which walk `db.owned`.

The doc's claim describes the *gallery* door (`views/all/paged` → `get_all` →
`on_the_counter`), not the timeline door it names. And the confusion it
creates was already logged: "Library says 'No dated memories yet' + an
'Undated 1028' chip; the `timeline` *view* says '1,029 in.' … **no user will
read that distinction off two rooms both reachable in two taps.**"

So the only doctrinal defence of two rooms is a sentence that is false about
the door it names. Fix the doc either way; it is a finding on its own (§4.3).

### 2.5 Overlap, and what a merge would cost

Duplicated today: two grids (justified-aspect vs fixed-square), three date
sectioners over three different date sources, five copies of the toolbar
shell, two refresh-after-write idioms, two socket paging queries, and two
conventions for `view_list$` (one of them broken).

What the Library can do that the builder cannot — the honest loss list, each
of which must be ported or explicitly dropped:

| capability | `All.svelte` | builder |
|---|---|---|
| paging / infinite scroll, both doors | `546–571`, `337–352` | **none**; ≤ 96 items, cap 100 |
| View Transitions with near-viewport naming and interruption handoff | `115–206` | none |
| justified aspect rows + per-cell `srcset`/`sizes` | `702–772` | fixed squares |
| selection mode | `467`, `523–533` | none |
| batch delete with a refs "conscience" | `503–521`, `refs.js` | none |
| make an album from a selection | `484–499` | none |
| upload (input, "Add one", drag hint) | `469–480`, `619–625` | none (the built *page* has a drop) |
| the lightbox and its ←/→ walk | `209` → `Details.svelte:163–169` | none |
| name/id search + librarian-hit folding | `588–616`, `store.js:43–58` | a `text` *meaning* filter — a different thing |
| the undated wing + era bands | `279–292`, `353–386`, `732–740` | none — "has no `taken`" is not a filter |
| day sections under month headers | `405–435` | months only, everything undated in one tail |
| "biggest first" + size chips | `246–249`, `773–777` | order is `newest \| closest` only |
| attic thumbs by content hash | `746–759` | none |
| per-facet empty states | `56–62`, `816–832` | one generic empty |

Of these, **paging is blocking**: a merged room rendering through `ViewGrid`
would cap the Library at 96 items. And `store.js:128–136` documents a real
objection to letting the Library's facets touch a view's query — "a kind
facet left on somewhere else would quietly shrink a view that says it holds
everything". The honest answer is that a *transient* narrowing of a loaded
question is a different thing from a *saved* membership, and the head must say
which is which.

### 2.6 Options

**(a) Leave the tab, improve the builder only.** Touches
`ViewBuilder`/`ViewGrid`/`Views`/`ViewPage`. Breaks nothing: no routes move,
`lint_islands` only refuses *cross-island* literals (`web/lint_islands.js:39–56`)
and every kurji path is intra-island; the kurji tests are all pure functions
and none asserts a route. Cost: the complaint stands, the full-viewport
builder stays squeezed under a bar that is trying to be a tab bar, editing
still means leaving the view, and the two-timelines confusion is unfixable
while there are two rooms.

**(b) The Library becomes the room; the rail is a drawer; `views/` becomes the
shelf.** `BASE` renders the room with the default (empty) question,
`BASE/v/{id}` the same room with a saved one loaded, `BASE/views` the shelf.
`/edit` redirects with the drawer open. `is_fresh_untouched` and the
mint-on-New dance disappear. Nothing in the test suite breaks;
`atlas render` after. The Library keeps its grid, its doors, its paging, its
transitions and its counter verbs — which is where the risk lives. The
tension: two ways to narrow (the chip row and the rail's Kind strip) unless
the chips become the rail's strip, pinned.

**(c) Full merge — the prototype's IA.** One room, one grid, one question;
the bar lists your views plus a `+`; Albums and Attic stay, because they
genuinely are not questions over the corpus (chunk notes and a tree walk).
Cannot be built honestly without `Filter::Counted` (§2.3), and the counter
verbs must move onto the merged grid, where "take out of the view" vs
"delete from the library" is exactly the confusion review §4.5 named.

### 2.7 Recommendation

**Do (b), shaped as the first half of (c), and land `Filter::Counted` first.**

```
BASE                 → Room.svelte    the library; question = the default (empty)
BASE/v/{id}          → Room.svelte    same room, question loaded from view {id}
BASE/views           → Shelf.svelte   saved questions, as cards with counts + thumbs
BASE/albums/*rest    → Albums.svelte  unchanged
BASE/attic/*rest     → Attic.svelte   unchanged
BASE/views/{id}      → redirect → BASE/v/{id}
BASE/views/{id}/edit → redirect → BASE/v/{id}, rail open
```

- **`Room.svelte`** is what `All.svelte` is today (`:627–875`), plus a saved
  question's name in the head and a rail toggle in the tool slot.
- **`Rail.svelte`** is `ViewBuilder.svelte:657–996` verbatim — the `<aside>` —
  plus the head's sentence/count/order/shape and the near-misses. It takes a
  question and emits a question; it owns no grid. Near-misses render only
  while the rail is open, which keeps `docs/kurji.md:224–234` satisfied by
  construction.
- **`ViewGrid`** retires into `Room`'s grid, or survives only as the `tree`
  branch inside it. Do not keep two grids.
- **`LensBar`** drops line 35; three lenses remain. The saved-question picker
  is a control in the tool slot, not a peer tab.
- **`ViewPage`** is deleted; its drop-to-fence moves onto `Room` and fires
  only when a saved question is loaded.
- **State**: one `question$` replacing `search$`/`kind$`/`sort$`, carrying
  `{membership, layout, order}` plus a transient `{search, kind, sort}`
  overlay that is explicitly *not* membership — and a head that says which is
  which ("wedding · narrowed to Docs"). `view_list$` gets one writer, in
  `Room`, which fixes the dead ←/→.

Do **not** merge Albums or Attic. "Everything is a view" stops exactly where
the data model does.

---

## 3. lanli — coverage is fine, tuning is absent

### 3.1 The verdict

The worry was "a bunch of that code is still heavily untested". Half right,
and the wrong half.

**Coverage is much better than feared.** 159 in-tree tests run in 1.48 s.
`pass.rs` already carries a full in-process fake box (`fake_box`, `:1907`)
serving `/v1/chat/completions`, `/v1/embeddings`, `/librarian/blob`,
`/librarian/thumb`, `/librarian/hear` and `/inference`, and drives the real
`pass_once` against it in ~20 tests. `sweep.rs` has a fake kurji (`:845` ✔)
and drives the real `sweep_once`. smuni adds 47 lib tests plus 5 goldens
against the model2vec 0.9.0 reference over 57 adversarial texts.

**The real coverage hole is the ingest half of the sweep**, not the pass:
`walk_tree` (`sweep.rs:315` ✔) has zero unit coverage, because `fake_kurji`
answers `{"entries": [], "more": false}` for **every** id (`:860` ✔). Its
only exercise is `slepau/talebox/tests/it/lanli.rs`, a 120-second
real-process gate.

**Tuning is where the worry lands.** `near.rs` already has exactly the bench
being asked for — a labelled 18-row fixture, three populations
(twins/siblings/strangers), printed distributions, and thresholds justified by
measured gaps (`:1107–1418`). **Nothing else in lanli has this.** `UP_DECAY`,
`LABEL_CONFIDENCE`, `REJUDGE_GROWTH`, `HAMMING_BITS`, the six search weights,
the group gaps, `PURITY_TEMP` and every budget are asserted *as mechanism*,
never measured *as quality*. There is no corpus anywhere that says "these six
files should group", "this folder should earn *finances*", "this judgment
should not fire".

And there is no `test lanli` lane at all: `docs/testing.md`'s layer table
has no lanli row, `test matrix` is federation only, `test e2e` never touches
it. The only ways in are `cargo test -p lanli` and the 120 s process gate.

### 3.2 The untested surface, ranked

**R1 — `walk_tree` (`sweep.rs:315–402`): five silent failure modes.**
`.receipts` darkening (`:334`) — break it and either the ingest audit trail
floods every view, or a user's own dot-folder gets swallowed; the *consumer*
of `hidden` is tested, the producer is not. Smallest-path-wins spot selection
(`:369`), which decides the displayed name, the `dirs` a rule sees (so the
`screenshot`/`camera`/`whatsapp` labels) and the mtime `settled()` gates on —
a flip to `>` would silently re-label a corpus. Pagination (`:383–390`),
which first bites at `PAGE = 5000` in one directory, i.e. never in a test and
always in a real home. `LISTING_CAP` truncation and sort (`:397–398`) — wrong
order means a different `input_hash`, every cached judgment misses, and the
big model is re-spent in full. And the `subdirs`/`total_files` accounting that
feeds the placard prompt. `fetch_facts` (`:272`) has the same paging blind
spot.

**R2 — the sweep loop (`sweep_service`, `:545–709`): one test, and it only
proves the shutdown race.** Untested: `DEBOUNCE` coalescing, `RETRY` vs
`period()`, the `failing` one-warning latch, the five `log_node` meters (the
honesty widget's whole data source), and — worst — the **save condition**
(`:643`): get it wrong and a pass that cost real model tokens is lost on
SIGKILL. `watch_service` (`:715–776`) has zero tests. And the nudge path is
never joined end to end: the tests construct `Nudges` by hand, so the door
that fills the global `NUDGED` is never tested against the pass that drains
it.

**R3 — `db.rs` candidate queues.** `look_candidates` (`:916`) and
`hear_candidates` (`:887`) each encode a five-key sort (standing → told →
kept → pixels → created → hash). Only "budget respected / never twice" is
asserted. **The order itself is never asserted** — if `kept` flipped, the
attic would eat the gallery's budget forever and nothing would notice.

**R4 — `groups.rs` (573 lines, 4 tests).** The unit of judgment, therefore
the unit of *spend*. Untested: the one-file-drop → owner-chain demotion
(`:213–229`, the "a phone's auto-upload is one group a day, not a big call
each" promise), the chain-closing gap loop, intermediate-folder synthesis,
and the deepest-first `total_files` roll-up that orders the judgment queue.

**R5 — `search.rs` (238 lines, 1 test).** Six weights, prefix semantics, the
`LIMIT_MAX` clamp, the `LABEL_FLOOR` gate, rule-labels merged in, and the
group-correction expansion. One test. This is the door a person types into.

**R6 — `ends.rs` (892 lines, 4 tests).** Mostly thin wrappers over tested
`DB` methods, but `land_then_read`'s ordering contract (`:189–226`, "the word
lands first") and `CORRECT_READ_SECS` are load-bearing and only partly
covered.

### 3.3 The three seams a bench needs

lanli **pulls**; there is no push, no socket ingest, no endpoint. Two kurji
doors, with a minted service token (`sweep.rs:255–261`): `GET /facts` paged,
and `GET /tree/{id}/list` paged, plus the three `/librarian/*` leases.
`kurji_url()` returning `None` makes `sweep_service` return immediately
(`:550`), so the whole loop is off.

The good news: **nothing in the meaning path needs the network to be
*reachable*, only configured.** With `PassEnv { media: None, chat: None,
upstream: None, hear: None, db_path: <tmp> }` you get the floor rules,
groups, facets, rung-1 embeddings, the whole cluster ladder, resolve, search,
about, told and arrivals. That is most of lanli. `PassEnv` (`pass.rs:241`) is
`pub`, `Default`, `Clone`, all 13 fields public — the single best seam in the
crate — and `near::Vectors::held(map)` (`:285`) gives in-memory vectors with
no sidecar file at all.

Three things block a bench, all mechanical:

1. **Privacy.** `sweep_once` (`:503`), `derive` (`:409`), `walk_tree`
   (`:315`), `fetch_facts` (`:272`), `FactsRowIn` (`:153`) and `Spot`
   (`:238`) are all private ✔, so a `tests/` binary cannot reach them.
   `pub(crate)` plus an in-crate `#[cfg(test)] mod bench` is the cheap
   answer, and it keeps `cargo test -p lanli` as the one command.
2. **The clock.** `get_secs()` (`common/src/utils.rs:24`) is bare
   `SystemTime::now()`, read by `pass_once`, `judge_pass`, `look_pass`,
   `settled()`, `mark_churn`, `arrivals` and `told`. There is **no injectable
   clock**, so ~40 % of the interesting cells — TTLs, backoff doubling, the
   churn day rollover, "settle, then judge", multi-day arrivals — can only be
   approximated by rewriting mtimes relative to *now*, which is what the
   current tests do and why they can only ever test one instant.
   `#[tokio::test(start_paused = true)]` does not help: it moves
   `sleep_until`, not `get_secs()`. The repo already has the right pattern in
   18 lines — `vreji::pulse::Clock` (`slepau/vreji/src/pulse.rs:96–108`), an
   `Arc<AtomicU64>` offset over the wall, deliberately "a value rather than an
   env var precisely so a suite can move it". Lift it into `common::utils`
   and thread it through `PassEnv`.
3. **Env-read knobs.** `settle_secs`, `group_gap`, `single_gap`,
   `listing_cap` and `blob_max` are read from the process environment, which
   is hostile to parallel tests and makes "sweep a threshold" mean
   `set_var` + `--test-threads 1`. Collect them into a `Tuning` struct
   defaulting to today's env resolution.

### 3.4 The bench

**Two layers.** Layer 1 is `slepau/lanli/src/bench/mod.rs`, `#[cfg(test)]`,
inside the crate — forced by the privacy above. Layer 2 is a `test lanli` lane
in `scripts/test.nu` that runs it with `--nocapture` so the quality numbers
print, and `--test-threads 1` because the knobs are process-global.

**The fixture** lives in `slepau/lanli/fixtures/`, `include_str!`'d, following
`smuni/tests/fixtures/`'s precedent. `corpus.json` is **the kurji side of the
wire, verbatim** — an array of `FactsRow` (`kurji/src/db/facts.rs:23`) plus a
tree keyed by directory id — so the fixture is what kurji actually answers,
not a lanli-internal shape. That means `fake_kurji` must grow from
`sweep.rs:845` into a real tree server, which closes R1 by itself.

About 120 records, each slice aimed at a decision:

| slice | n | measures |
|---|---:|---|
| phone camera roll, EXIF-dated, 3 burst triples within 4 bits, 2 pairs 24 bits apart | 30 | `HAMMING_BITS`, look-budget saving, timeline folding |
| WhatsApp dump, name-dated | 12 | `R_WHATSAPP`, `NAME_DATE_*`, chain grouping |
| screenshots in two shapes | 14 | the known `rules.rs::screenshot` miss — an **expected-red** cell |
| `Documents/Finances`: 3 invoices, 1 statement, 1 rescanned into Downloads | 5 | `NEAR_DUP_COSINE`, `NEAR_LIKE`, the `finances` placard |
| a Go checkout: `go.mod`, `vendor/`, 40 files, 6 dirs | 40 | `shelf: system` over a subtree, `left_places` |
| `resume_final_v{0..13}.docx` | 14 | the stem rung, `norm_stem` |
| three drops: 22-file, 1-file, 200-file | 24 | `Provenance::Drop` nesting, `SINGLE_GAP_SECS` demotion, `LISTING_CAP` |
| `hosts/laptop/.receipts/*` **and** `hosts/laptop/.config/*` | 8 | the `.receipts` gate — and that an ordinary dot-folder is *not* darkened |
| 4 audio + 2 video with tags | 6 | `hear_candidates`, `reads_sound` |
| a live build's output, mtime = now | 5 | `settled()`, churn queues last |

`labels.json` is the ground truth, and it is the half that makes this a
*tuning* bench: `groups`, `dups`, **`not_dups`**, `placards` (with a
`min_confidence`), `judged`, **`not_judged`**, `search` (with `want_top` and
`want_absent`), `near` seeds and `arrivals`. The negative sets are the point —
the false-positive side is what a threshold bench exists for, and it is
exactly what `near.rs`'s `populations()` (`:1290`) already does.

**The model never rings out.** A `CannedModel` keyed on what the prompt is
*about* — parse the group id out of `canonical_input`'s first line and answer
what `labels.json` says a competent model would say — with a noise mode
(`clean` / `low_confidence` / `malformed` / `silent`). That measures "does a
0.55-confidence placard reach a view at `UP_DECAY`² hops" without a GPU.

**The driver is a fixpoint, not a timer.**

```rust
struct Bench { db, env: PassEnv, kurji: FakeKurji, model, clock: Clock, dir: TmpDir }
impl Bench {
  fn load(corpus: &str) -> Self;                    // fake kurji up, PassEnv pointed at it
  async fn sweep(&self) -> (SweepStats, PassStats); // sweep_once + pass_once, one round
  async fn settle(&self, max: usize) -> usize;      // rounds until nothing moves
  fn advance(&self, secs: u64);                     // the Clock seam
}
```

`settle()` loops until `changed == 0 && !moved` and every call/embed/lease
counter is zero, and panics if it never quiesces. Budgets guarantee
termination. **The round count is itself an assertion** — "this corpus settles
in four sweeps and a fifth spends nothing" catches a re-judge rule that
thrashes, which is precisely the class of bug `wants_rejudge` can have and
nothing today would see.

**Behaviour cells** (red = a bug): the walk keeps `.receipts` out and an
ordinary dot-folder in; a hash at two paths takes the smaller one; a directory
over one page walks whole (with `PAGE = 3` in the bench env); the listing
sample is the first N sorted and the key is stable; the facts feed pages and
every row lands; a phone's day of one-file drops is one group; the look queue
is standing → told → gallery → biggest; the corpus quiesces in four sweeps;
a second bench from the same corpus holds identical facets; and **dropping the
savefile rebuilds identical shelves** — the regeneration promise, end to end.

**The quality report** prints always and asserts at floors, following
`near.rs:1327`'s pattern:

```
── lanli bench, corpus v1 (120 records, 14 groups) ───────────────────
grouping     precision 1.00  recall 0.93   (1 miss: screens/ chained by clock)
near-dups    precision 1.00  recall 0.86   folded 6/7 labelled sets
             worst false-fold margin 0.11  · tightest true fold 0.947
placards     shelf 14/14   label 11/14   (3 below LABEL_FLOOR after decay)
judgments    fired 12/12 wanted, 0/3 unwanted   calls 12, hits 26, refusals 0
search       MRR 0.81   recall@10 0.94
settle       4 rounds, 41 ms
```

with a `#[ignore]`d knob sweep (`test lanli --sweep`) that prints a row per
threshold value, so a tuning change becomes *a number that moved in a
committed file* rather than a vibe.

**Speed.** Target ≤ 5 s, comfortably: the 159 existing tests — several of
which already spawn axum servers and run the real embedder — total 1.48 s,
and `smuni::embed` does 33,498 recipes/s in release. No sleeps, no timers, no
model, no nginx, no processes. Scratch dirs under `std::env::temp_dir()`, not
`.tmp/`, which holds a live dacru mount.

**Docs.** A row in `docs/testing.md`'s layer table (lanli has none), a
`commands` entry, and the owed bench doc `lanli_bench.md` recording the fixture
format, the metric definitions and **the current numbers as a committed baseline**.

**One process note.** The fixture's `labels.json` is a contract document, and
by `AGENTS.md`'s blind rule its author should write what *should* happen from
`docs/lanli.md` and the promises — not from `pass.rs`. Whoever writes the
ground truth should not be the person who has just read the implementation,
or the bench can only ever re-derive the code.

### 3.5 The knobs a bench would want

**Measured already** (and the only ones that are): `NEAR_WORD` 0.10
(`near.rs:399`, gap 0.088 vs 0.131), `NEAR_LIKE` 0.55 (`:413`, 0.506 vs
0.559), `NEAR_DUP_COSINE` 0.88 (`:443`, 0.770 vs 0.947), and smuni's
`DIMS`/`MAX_TOKENS`/tokenizer constants, pinned by the goldens.

**Unmeasured, in order of "a wrong value here is visible to a person and
invisible to a test"**: `HAMMING_BITS` 10 of 64 (`smuni/src/clusters.rs:54`)
— the rung that folds *photos*, and smuni has **no dHash fixture at all**;
`UP_DECAY` 0.85 (`pass.rs:750`); `LABEL_CONFIDENCE`/`LABEL_FLOOR` 0.6
(`tier2.rs:50, 57`); `REJUDGE_GROWTH` 10 / "a fifth" (`judge.rs:72, 778`);
`SINGLE_GAP_SECS` 6 h (`groups.rs:29`); the six search weights 5/4/3/2/2/1
(`search.rs:25–30`); `SIZE_BAND` 2× (`clusters.rs:64`); `PURITY_TEMP` 0.05
(`near.rs:773`, separation asserted, temperature not swept);
`COSINE_THRESHOLD` 0.92 (`clusters.rs:59`, MiniLM-era, overridden per sidecar
at `pass.rs:1583–1588`); and the two name-date fences (`rules.rs:282, 294`,
documented as guesses).

**Settings, not constants** (the four real ones, `config/knobs.toml:256–283`):
`librarian.looks_per_sweep` 64, `judgments_per_sweep` 8, `listens_per_sweep`
32, `sweep_every` 300 s. **Env-read**: `LANLI_SETTLE_SECS`,
`LANLI_GROUP_GAP_SECS`, `LANLI_SINGLE_GAP_SECS`, `LANLI_LISTING_CAP`,
`LANLI_BLOB_MAX`. Everything else in `pass.rs`, `judge.rs`, `look.rs`,
`hear.rs`, `told.rs`, `search.rs` and `ends.rs` is a hard compile-time
constant with no override — fine, as long as the bench can reach them through
`Tuning`.

The single cheapest high-value addition in this whole section: **a dHash
fixture for `HAMMING_BITS`.** Twenty real hashes (burst frames, re-encodes,
two photos of one subject), a `populations()` clone, the gap printed. It
closes the one ladder rung that folds pictures — the visible error, and the
one `docs/lanli.md:680` says "folds about a third of the looks away".

---

## 4. Findings ledger

Things that are bugs whatever we decide above.

**4.1 The builder's grid caps the Library's own future at 96 items.** FIXED
by the room merge (`a48a0757`): the `ViewGrid` subscription at
`limit: 2 * PAGE` is gone. `Field.svelte` renders 400 and `show_more`
doubles toward `total` (`:98–99`, `:156`) over the whole-snapshot membership
(`store.js`'s `pull_snapshot`), so the tree no longer starves on a page.

**4.2 The lightbox's ←/→ is dead inside a built view.** FIXED by the room
merge (`a48a0757`): `Room.svelte` is the one writer of `view_list$` and
keeps it fed on sweeps while a lightbox is up (`:25–27`).

**4.3 `docs/kurji.md:155–158` is false about the door it names** ✔ — the
timeline door serves both wings (`timeline.rs:1–4`). It is currently the only
doctrinal defence of two rooms. Fix the sentence.

**4.4 `walk_tree` has no unit coverage and five silent failure modes** ✔
(§3.2 R1), because `fake_kurji` returns an empty tree for every id.

**4.5 The look and hear queues' orders are unasserted** (§3.2 R3). A flipped
key sends the attic to the front of a budgeted queue forever, silently.

**4.6 `sweep_service`'s save condition is untested** (`sweep.rs:643`). The
failure mode is losing a pass that spent real model tokens.

**4.7 Four dead or vestigial things.** `inventory_line` (`views.js:499–504`)
renders a doc-promised line and is referenced only by its own test.
`FILTER_TYPES` (`views.js:123–132`) is missing `shelf`, `machine` and `near`,
which `rail.js` builds anyway. `sections_of` (`:668`) honours only `by-date`,
so `By person` / `By kind` / `Group by a label` render flat — the
"offer only what renders" complaint, still open. And five files cite
`CONTRACT-views.md` / "the phase 7 brief", which are not in the tree.

**4.8 `docs/ui/atlas.md` was stale** — FIXED when it was re-rendered
(`52f0dbf6`); it carries `Room.svelte` now.

**4.9 `docs/testing.md`'s layer table has no lanli row**, and `commands` has
no lanli lane. The librarian is the only substantial service you cannot
exercise from a script.

Same day, different family: the large-file/streaming findings from the first
real `dacru watch` run are filed in `docs/matrix.md` §The first real watch
(2026-09-09) — nine entries, four with fixes in flight.

---

## 5. The plan

Three tracks, and they are genuinely independent — different files, different
languages, no shared write set.

### Track A — the builder feels right (web only, no server work)

1. §1.8 items 1 and 4 — colour and stillness. Both small, both pure CSS and
   inline style, and together they are most of the "it looks wrong".
2. §1.8 item 2 — the response time.
3. §1.8 items 3 and 5 — density, and typing as a direction (the counts half).
4. §1.8 items 7, 8, 9, 10 — `N more` and paging (which is also §4.1), the
   honest head, the cell markers, the drawer toggle.
5. `atlas render` (§4.8).

### Track B — the room (needs a decision, then a server change)

1. A human's nod on §2.7.
2. `Filter::Counted` (or `Wing`) in `slepau/kurji/src/db/views.rs`, with its
   `matches_local` arm and a chip in `rail.js`. Small; the `Unknown` codec
   already makes it safe both ways.
3. Paging in the grid — required before the Library can ever be rendered
   through a view's door. This is Track A item 4's paging work; do it once.
4. The route and component split of §2.7. Fix §4.2 while in there.
5. Fix `docs/kurji.md:155–158` (§4.3) and `atlas render`.

### Track C — the bench (Rust only, no web)

1. The three seams (§3.3): `pub(crate)`, the `Clock` lifted from
   `vreji::pulse` into `common::utils`, and the `Tuning` struct. Land this
   alone and green — it touches ~20 `get_secs()` call sites and wants its own
   commit.
2. `fake_kurji` grown into a real facts+tree server, and the behaviour cells
   of §3.4 that close R1 and R2. These are bug-finding cells; expect red.
3. The fixture corpus and `labels.json` — **by a fresh author, from the docs,
   not from the source** (§3.4's process note).
4. The quality report, the floors, the `#[ignore]`d knob sweep, the
   `test lanli` lane, the owed bench doc `lanli_bench.md` with a committed
   baseline, and the `docs/testing.md` row (§4.9).
5. The dHash fixture for `HAMMING_BITS` in smuni (§3.5) — the cheapest real
   tuning win available.

**Ordering across tracks.** A and C can run fully in parallel. B's step 2
should land before B's step 4, and B's step 3 is A's item 4 — assign it once,
to whoever gets there first, and let the other track rebase.

---

## 6. Open questions for a human

1. **§2.7 — is the room merge wanted?** The docs support it and the tab was
   never ratified, but it is a real IA change with a loss list (§2.5) and it
   needs `Filter::Counted` first. (a) is a legitimate answer.

**Decided YES** the room merge is wanted. The tabs ARE the rooms that both dacru mounts and Kurji renders, plain and simple.
2. **Which wing is the merged Library?** `Filter::Counted`, a room-level
   control outside the question, or "both wings and say so"? §2.3 has the
   trade; the current two-rooms behaviour is already confusing people
   (review §3.1).
The room that Play Strips has is the one type that should be used.
3. **Does a chip tap deserve a write?** The 900 ms debounce exists because
   there is no door that pages an uncommitted membership (§1.7, blocked item
   2). Cutting the debounce means more spine writes; a new read-only door
   means a server change. Both are defensible; the current cost is a
   one-second lag on every tap.
The Editor should respond as intant as possible, the strongest thing we can come up with is probably an editor that loads and performs ALL its permutations as a WASM module or something external to the editor JS that can scan and render all these filters FAST. Changes are persisted to the backend opportunistically on debounce... (either way the room/filter reactiveness shouldn't depened on a backend roundtrip or IF it does it should be FAST because EVERYTHING every action on those filters and the visualization (a hover a tap) has to be instantenous for the user immersion NOT to be broken)
4. **Is per-record strength worth a wire change?** It unblocks the prototype's
   best lens (§1.7 blocked item 1), and `docs/kurji.md:684–686` currently
   commits to *not* faking it — so the honest version is a server change or
   nothing.

Up to you based on my answer to #3.
