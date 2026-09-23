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
| 4 | `web/apps/tavla/App.svelte:700` | `The model can search the web, run commands, generate images & charts, check the weather…` — a capability list under the `h2` of every brand-new chat | Nothing (the `h2` already extends the invitation), or one faint strip of real answer shapes — an image, a chart, a weather tile — as the room's threshold |
| 7 | `web/apps/tavla/App.svelte:632` | `Thinking: Off` / `Thinking: High` / `Thinking: Max` — the label repeated in every option of the header's one control | A three-segment effort meter as the control's face, the level as shape, the word *Thinking* said once |
| 8 | `web/apps/auth/Desk.svelte:265` | Under `Nobody's waiting on you.`, a hint: `Boxes asking to join, and links about to lapse, land here.` | The desk's two bands drawn empty in place — the knock and the torn ticket, auth's own ceremony marks; the bold verdict stays and is the whole text |
| 9 | `web/common/comps/gears/Rim.svelte:60` | `your story`, the tagline, etched on the gear's lower rim (twins `:66`, `:77`, `:100`) beside the family name | The bare rim: the name is the name, and the finish already carries the machine's texture. A slogan is prose cut into metal |
| 11 | `web/apps/auth/Users.svelte:450` | `Scroll for more 👇` at the list's foot, where the fetching branch two lines up mounts a spinner (the kurji twin is fixed: `Room.svelte`'s browse foot is a soft fade now, no words) | Motion, not an instruction: the spinner the fetching branch already has, or a soft foot fade with a half-visible row |

## Load-bearing, deliberately not listed

These look wordy and are not noise; a wave that strips them breaks a promise
the screen made. Named so the list is a test of judgment, not a licence:

- **A name.** A note's title (`web/apps/chunk/comps/ChunkCard.svelte:60`), a
  person's name in a room (`web/apps/tavla/UserMessage.svelte`'s `who` row).
- **A date or a count the person came for.** `deleted <PassedSince/> ago`
  (`web/apps/chunk/pages/Trash.svelte:59`), vreji's story counts and backup
  age, samn's readings, the question in the person's own words
  (`web/apps/kurji/rail.js`'s `head_of`/`sentence_of` — with the rail closed
  it is the only statement of the narrowing).
- **A refusal's why, and its retry.** `Couldn't load — retry`
  (`web/apps/kurji/Media.svelte:621`), `This view is gone — it may have been
  deleted.` (`web/apps/kurji/Room.svelte:1265`), login's
  `This link doesn't work anymore…` (`web/apps/login/Invite.svelte:33`),
  `Not saved — ${reason}.` (`web/apps/chunk/pages/Edit.svelte:456`).
- **One-time teaching at the gesture.** `Drop to add to “{view?.name}” 📥`
  (`web/apps/kurji/Room.svelte:1549`), `Drop files to attach them`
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
