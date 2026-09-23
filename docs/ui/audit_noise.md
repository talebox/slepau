# Text doing a visual's job — an audit

> **Status: report, 2026-09-25.** A read-only audit of the current UI for
> places where text is doing a visual's job: the evidence under
> **Show, don't tell.** (`docs/ui/interiors.md` §The vocabulary; rule 5 of
> `docs/ui/plan.md`). Every `path:line` was read at `bec7f143`; nothing was
> built, run or probed, and no row is fixed here — row 1 is already in
> flight with the grid wave, the rest wait for a later one. Rows are ordered
> by how much noise a person actually meets: a screen's first paint before a
> state behind a scroll, a hover or a tap. A fixed row is deleted
> (`docs/best_practices.md` §9: delete, don't archive), so this stays a
> worklist and not a museum.

## The test

The term owns the rule; this doc owns the evidence. One sentence of it, so a
wave need not open two files: a screen says things with the picture, the
shape, the size, the position, the colour, the motion and the arrangement
itself, and spends words only on what a person must actually read — a name, a
date, a refusal's why, a count they came for, one teaching sentence at the
gesture. A glyph is not automatically better: a symbol nobody can read is
noise in another costume, and the test is whether the person *sees* the
meaning without reading. The glance must answer *what is this, what is it
doing, what can I do*; reading is for when the person chooses it.

## The offenders, worst first

| # | where | what it says now | the carrier that would mean it |
|---|---|---|---|
| 1 | `web/apps/kurji/Media.svelte:615` — **in flight; the grid wave owns it** | A cell whose picture isn't up yet says `deriving…` in words over a see-through sheet, so the tile's own `alt` (`:565`, the file name) can surface as the browser's broken-image mark | The cell's own mark — the kind's glyph plus a motion cue, the geometry the stage's `.ring`/`.sweep` already draws. This is the doctrine's worked example, and the grid wave is building it |
| 2 | `web/apps/kurji/Room.svelte:1251` | `Still asking — words · kind — nothing left out meanwhile.` — a prose line above the grid while dimensions settle | The counts' own `…` (already on the rail's slabs and in the head) as a pulse or hatch on the waiting slots; the box's refusal sentence, which `settling_line` also returns, stays as text |
| 3 | `web/apps/chunk/comps/ChunkCard.svelte:128` | An unlabeled age code (`4 d`, `2.4 M`) in the card's corner badge, wrapping inside its small slot | Freshness as the card's own edge — a hairline or tint that fades with age, the same value the well already sorts by; the real dates stay in `ChunkDetails` |
| 4 | `web/apps/tavla/App.svelte:700` | `The model can search the web, run commands, generate images & charts, check the weather…` — a capability list under the `h2` of every brand-new chat | Nothing (the `h2` already extends the invitation), or one faint strip of real answer shapes — an image, a chart, a weather tile — as the room's threshold |
| 5 | `web/apps/chunk/pages/Well.svelte:130` | `No chunks here 😲` with an `Add one` button (`:133`) whose plus glyph already says *add* | One ghost card in the well's own shape — dashed, a plus in the picture slot — as the door into writing the first note |
| 6 | `web/apps/kurji/Room.svelte:1275` | The shared `Empty` card's sentence: `Nothing in this view yet — drop a file here, or narrow it in the rail.` + `🗂️` — the same card in Room, Attic, Views and Albums | The card already draws the furniture (dashed drop-zone, drag hint, plus button); let the shape carry the invitation. Keep the refusal-shaped empty that a card cannot draw (`:1279`, `No results for "{q}".`) |
| 7 | `web/apps/tavla/App.svelte:632` | `Thinking: Off` / `Thinking: High` / `Thinking: Max` — the label repeated in every option of the header's one control | A three-segment effort meter as the control's face, the level as shape, the word *Thinking* said once |
| 8 | `web/apps/auth/Desk.svelte:265` | Under `Nobody's waiting on you.`, a hint: `Boxes asking to join, and links about to lapse, land here.` | The desk's two bands drawn empty in place — the knock and the torn ticket, auth's own ceremony marks; the bold verdict stays and is the whole text |
| 9 | `web/common/comps/gears/Rim.svelte:60` | `your story`, the tagline, etched on the gear's lower rim (twins `:66`, `:77`, `:100`) beside the family name | The bare rim: the name is the name, and the finish already carries the machine's texture. A slogan is prose cut into metal |
| 10 | `web/apps/kurji/Rail.svelte:636` | A word button reading `open` / `fold` (twin `:683`) as the strip's only disclosure state | A chevron in the strip's `h3`, rotating with the fold — the `.fold` class already carries the state, so the state *is* the control |
| 11 | `web/apps/auth/Users.svelte:450` | `Scroll for more 👇` at the list's foot, where the fetching branch two lines up mounts a spinner; the twin is `web/apps/kurji/Room.svelte:1370`, a hyphen rule plus the same phrase | Motion, not an instruction: the spinner the fetching branch already has, or a soft foot fade with a half-visible row |
| 12 | `web/apps/chunk/comps/Drawer.svelte:127` | The `Raw editor` row ends in a state word, `on` / `off` | The row's own switch: thumb position and colour carry the setting; the row's name stays |

## Load-bearing, deliberately not listed

These look wordy and are not noise; a wave that strips them breaks a promise
the screen made. Named so the list is a test of judgment, not a licence:

- **A name.** A note's title (`web/apps/chunk/comps/ChunkCard.svelte:57`), a
  person's name in a room (`web/apps/tavla/UserMessage.svelte`'s `who` row).
- **A date or a count the person came for.** `deleted <PassedSince/> ago`
  (`web/apps/chunk/pages/Trash.svelte:59`), vreji's story counts and backup
  age, samn's readings, the question in the person's own words
  (`web/apps/kurji/rail.js`'s `head_of`/`sentence_of` — with the rail closed
  it is the only statement of the narrowing).
- **A refusal's why, and its retry.** `Couldn't load — retry`
  (`web/apps/kurji/Media.svelte:612`), `This view is gone — it may have been
  deleted.` (`web/apps/kurji/Room.svelte:1151`), login's
  `This link doesn't work anymore…` (`web/apps/login/Invite.svelte:33`),
  `Not saved — ${reason}.` (`web/apps/chunk/pages/Edit.svelte:456`).
- **One-time teaching at the gesture.** `Drop to add to “{view?.name}” 📥`
  (`web/apps/kurji/Room.svelte:1424`), `Drop files to attach them`
  (`web/apps/tavla/App.svelte:725`), `This signs a note saying that box may
  sign. It sends nothing.` (`web/apps/auth/RootKey.svelte:83`), the install
  warning (`web/apps/talebox/Run.svelte:87`). These decay with competence or
  never fire again; deleting them deletes the scaffolding, not the noise.
- **State that colour alone must not carry.** auth's `active` / `disabled`
  (`web/apps/auth/Users.svelte:277`) is the word that replaced a mystery dot —
  a11y text is not decoration.
- **A shop's words are the goods.** `web/apps/zarci/Home.svelte`'s storefront
  copy reads as noise by this rule's letter and is the merchandise; the rule
  is for app surfaces, not a storefront's own pitch.
- **The machine-less doors' one status line.** `Status.svelte` renders text
  only where there is no shell and no gear to say it better (samn, zarci);
  the machine's own status is hue and mesh, and that half is already visual.

## Method

Read at `bec7f143`, 2026-09-25, with the read tools alone. Every anchor was
located by searching a distinctive literal and then confirmed against the
file, so no line number was counted by eye. Two read-only sweeps — kurji +
chunk, and the rest of `web/apps/**` + `web/common/comps/**` — were merged,
and their weaker rows dropped rather than padded. Screens judged already
visual-first and left alone: vreji's Canvas/Ledger/Rows, the gears' paint and
grain, the shell and launcher, login, emojis, and the kurji counter's
chip-and-slab readouts.
