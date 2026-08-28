# vreji — the caretaker's room

One screen (docs/ui/vreji.md). The caretaker's three questions are the head's
three lines — not three sections, and not three headings: nobody meets a band.

- **the verdict line** — *is our data safe?* Dot, headline, backup age. Tap it
  and it opens a drawer, two columns on desktop: the checks one side (dot-lines
  from the server's per-check states, the raw numbers folded behind them), the
  machine's history the other (peer lanes, growth, disk, marks).
- **the watch line** — *did anything happen that shouldn't have?* Two
  derived lenses (failures, new faces), or one quiet line. Ceremonies live
  in the ledger — they were already there as `auth_*` rows.
- **the story line** — *is the house alive?* The sentence. No spark — the
  bar chart below owns the shape.

The three lines share one grid (marker | text | trailing detail): structure
by alignment, not captions. Below them: the canvas — the activity paint
with the ledger under it (the same question at two zooms), and the people /
visitors / services lists beside them, each a row grid of name | count |
spark | last seen. The ledger is one full-width grid — when | what | who |
tail (×N · span, or a single record's id), thin day rules, folded runs
(`fold.js`), read churn dimmed, errors forward.

Super-only (`Gate` + `user_assert_super`). No nav, no routes: filters are
chips in the URL query, the window picker sits with them at room level, and
every name in every panel adds a chip. The observatory has no levers —
evidence lives here; the buttons live in the rooms that own them.

## How it holds together

- **One gather.** `store.js` runs a single orchestrated load per view change;
  each component renders its slice. One error surface, one first-paint state,
  one place the request budget lives. **Nine questions per paint**: the
  verdict, four Alive questions, three watchman lenses, one ledger page. The
  verdict's *history* is not among them — it loads when the drawer opens and
  repolls only while it's open.
- **One history entry per filter session.** Chips and the window are
  buttons, never `<a>`s (the island must not remount); the first change from
  the clean room pushes, every further tap replaces. Back returns to the
  unfiltered room in one press and leaves the island in two.
- **A repaint never blanks.** `room$.data` holds the last good answer while
  the next is in flight; `room$.first` is true only until the first one lands,
  so loading lines and the atoms threshold can't re-perform on the 30s poll.
  A chip or window change dims the old paint instead of clearing it.
- **One paint language.** No chart dependency: `@comps/paint/` — `Spark`
  (line), `Bars` (stacked), `Lanes` (presence) — all data-shaped props, all
  coloured from the CSS vars, all updating in place.
- **The threshold.** First paint plays `@comps/Atoms.svelte` where the head
  will stand and crossfades into the three lines. The empty box plays it
  once.
