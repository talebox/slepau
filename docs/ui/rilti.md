# rilti — the listening room, designed

> **Status: design, for the owner's veto — 2026-11-29.** Nothing in this file is
> built. No pixel moves until §10's four questions are answered (silence takes
> the answer written there).
>
> It reads with `docs/rilti.md` (§3's arithmetic and §5's screens are the
> authority it extends, and it changes none of their decisions except where §10
> says so), `docs/ui/plan.md` (the system: one hue, `oklch`, `em`, marks drawn
> from paths, no icon font), `docs/ui/chrome.md` (the serration, the visiting
> gear, the notch discipline, the ladder) and `docs/ui/atlas.md` (the screens as
> built).
>
> **The baseline is the lane's own shots** — `.tmp/pixels/rilti-albums/` and
> `.tmp/pixels/rilti-library/`, the 2026-11-23 run, 390×844 and 1600×1000 — plus
> the owner's pasted 566×969 Play tab of the current build. Where the build
> has moved since the shots (the Play tab's lead card, the bar's panel #220) the
> finding cites the code, and says which. The numbers quoted are the lane's own
> `measurements.json` (`rilti-library/measurements.json`), because they were
> measured at the same sizes this document is drawn at.
>
> **What this document is not.** It is not a mock. It does not pick hexes, it
> does not draw SVGs, and it does not re-argue the system: every colour is a
> `water.css` token, every size is in `em` off the house's root (17px at 390,
> 19px at 1600), and every mark is a path in `@comps/marks.js` — three new ones
> are named in §3 and none of them is an icon font.

---

## 0. The whole thing in twenty lines

1. **Rilti is three places and one surface.** *Play* (what to play now), *Artists*
   (the library: artists → albums → an album), *Playlists* (the family's lists →
   a list) — and the **bar**, which is the room's one player at every size — **one row, and
   it does not expand** (the panel it used to open into was retired by the owner,
   2026-12-03: `apps/rilti/Bar.svelte`:2-12). The bar is the surface; it is never a
   fourth tab.
2. **Every object gets its verbs where it is.** An album's verbs live on the
   album; a track's live on the track; a list's live on the list. Today the only
   verb anywhere is *play*, and *add to a list* has no home — that is the root
   cause of the toy feeling, not the spacing.
3. **An album becomes a page**: its sleeve, its facts, `▶ Play`, `＋ Add to a
   list`, then its records. A track row grows a `⋯`. **That `⋯` is the whole of
   the new machinery**: one menu, two poses (a menu at the desk, a sheet on the
   phone), and it holds *play next*, *add to a list*, *go to the album*.
4. **A playlist becomes a place**: the tab draws lists as rows (sleeve, name,
   whose, how many, how long, ▶); a list opens onto its own page with the
   tracks, `▶ Play`, `＋ Add tracks`, and *Rename* / *Delete*.
5. **You can make an empty list, by name, and put a track in it.** The box already
   allows both (`slepau/rilti/src/playlist.rs::Change`: a create is
   `{id, name, tracks, at}` and `tracks: []` is valid; only a tombstone may leave
   `name` empty — `ends.rs::playlist`). It was never the box's gap.
6. **The Play tab's dead half gets a fact**: *Lately*, the last albums played,
   from the door that already records them (`GET /rilti/history`), resolved
   against the shelf the page already holds. No box change.
7. **The reasons get a second line and a when.** *you finished it last night*.
   The ranker already knows the `at`; §7's C8 is the one box change in the 20%.
8. **The tail is counted, not drawn.** A record a hand puts after the album is
   `@stores/queue`'s `after` (`queue.js`:217-249), and the bar's place is the only
   place it shows: `1 of 6 + 2` while two wait (`apps/rilti/Bar.svelte`:249-255).
   The panel that said *Then it ends.* is retired with item 1.
9. **The corner door joins the bar.** The owner asked for it *"when rilti
   doesn't have its player out"*: a floating pill over a list is a row nobody can
   press, and the bar already carries the same door (`ScreenRow.svelte`'s
   `.attach`:162-173, the bar's own row since the dedup — `Bar.svelte` draws no
   markup).
10. **The tab strip stops being a web nav** without leaving the house: marks,
    words, counts, a plate instead of an underline — and a refusal, with numbers,
    of the bottom tab bar everybody reaches for first (§10, Q1).
11. **Every control is 44px**, including the ones that are 25.7px today
    (`measurements.json`: `.keep` 85×25.7 at 390).
12. **A screen reader hears the reason**, the refusal, and the row's verbs; today
    the card's `aria-label` swallows the ranker's sentence.
13. **Nothing starts a sound by surprise.** Browsing never plays — except a
    record's own row: *tap a track, it plays*; a ▶ marks what plays, and the
    rail's whole card plays because the whole card *is* the offer.
14. **The 20%**: eleven S-sized changes with no box (C1–C7, C14–C17) and one box
    file (C8). Two or three days of work; they close fourteen of §1's
    twenty-one findings. Everything else is the layer that makes it feel
    grown-up.
15. **The lane keeps its hooks**: every selector its walks click or read is the
    same name on the same object, except the Playlists tab's tracks, which move
    one level down — a stated, four-edit patch (§9).
16. **What I did not design**, with reasons: download (§8), a history screen,
    favourites, autoplay refill, drag-and-drop, a darkroom pose, the shell
    search source, addresses, and more.

---

## 1. The baseline, established

### 1.1 What is there today (the inventory, measured at 390 and 1600)

- **The shell of the app**: `main.rilti` is `position: absolute; inset: 0`, a
  flex column: `.scroll` (the island's own scroller) over `Bar.svelte`. The
  column is `.page`, max 68em, `--pad` 1.15em → **351px** of content at 390 and
  **1248px** at 1600, x = 19.5 / 175.8. A header block (`.notch-clear`), then
  `nav.tabs` (42.5px at 390, 47.5 at 1600, one full-width bottom rule, three
  text lenses, the active one bold + a `--selection` underline), then the tab's
  body. `main[data-level]` is `play` | `playlists` | `artists` | `albums` |
  `tracks`.
- **Play**: `<ol class="shelf rail">` — a lead card (6.2em sleeve, `▶` mark on
  the sleeve, name 1.15em/700, artist 0.86em muted, the reason 0.92em italic, the
  facts `6 tracks · 18 min` 0.8em) and up to four rows (3.1em sleeve, name
  0.98em/600, artist, reason 0.86em). One press anywhere plays the album
  (`@stores/queue::begin`). `PICKS = 5`.
- **Artists**: three levels — artists (a 2-up `cards`-grammar grid of borrowed
  sleeves, `2 albums` under each), one artist's albums (cards: sleeve, ▶ 2.2em
  on its corner, name/artist, foot = `9 tracks` · `34 min` · `＋ playlist`), and
  the album's track list (`Tracks.svelte`: `1.9em | minmax(0,1fr) | auto` rows,
  number, title, `m:ss`; a tap starts the album *there*).
- **Playlists**: one card per list: a head (a 1.8em ▶ disc, the name, `alice ·
  9 tracks`, a ✕) and every track as a row with a number, title, album, and
  **↑ ↓ ✕** (`Lists.svelte`). Nine tracks = 27 controls.
- **The bar** (rebuilt #220, 2026-11-28): one `.now` box, its top 2px the
  *track's* progress (draggable), the strip (sleeve 2.35em, title + one faint
  line, `.at` = clock over place, `.acts` = ⏮ ▶/⏸ ⏭ ■ and the screen door), and
  below it — only while open and only for this hand's own queue — the panel: a
  `Waveform` at `strip` pose with the clock at its two ends, the album's records,
  and the screen door in words at the foot. #220's rebuild kept the *two-row*
  strip at 390, which the lane's `rilti-library` run measured at **116.5px (13.8%
  of the screen)** and at **70.6px** at 1600. Its numbers are the smallest type in it:
  `.at` is 0.78em (**13.26px**) and `.place` 0.9em of that (**~11.9px**) against
  a title at 0.95em (16.15px).
- **The corner door** (`@comps/ScreenDoor`): one fixed pill per listed screen,
  `bottom: 0.8rem + bar_h`, right 0.8rem — a 44px disc at 390 that floats over
  the page's last rows.
- **The states**: one `.said` line in the body for loading (*Reading the
  library…*), empty (five different sentences), partial (*This isn't the whole
  library…*) and refused (a sentence + a `Try again` pill).
- **What is not there**: any verb but play; search; an up-next list; a history
  surface; a download state; a rename; an add.

### 1.2 What is wrong — twenty-one findings, each with its shot

Each line is a *thing*, not an adjective, and the shot is the proof the owner can
open. `alb/` = `.tmp/pixels/rilti-albums/`, `lib/` = `.tmp/pixels/rilti-library/`.

**F1. The Play tab's lower half is dead paper.** `alb/background-390x844.png`:
two offers end at y≈360 and the bar starts at y≈730 — **370px of nothing** on a
844 screen (the owner's 566×969 paste is worse). `alb/play-1600x1000.png`: at the
desk the artist level ends at y≈590 and the bar at y≈929 — 340px of paper under
two cards. *Why*: the tab is one list and the app has no second thing to say.
A recommendation screen that runs out of things to say reads as an unfinished
screen, not as a considered one.

**F2. Two albums cannot be told apart.** The owner's paste draws two rows both
named *Save Rock and Roll*; in `alb/background-390x844.png` the identifying fact
is a **14.6px muted artist line** under a 16.7px title, beside a **53px** sleeve.
*Why*: the row's one job is "which of these is it", and the answer — the artist,
the art — is the smallest thing on it.

**F3. The reasons are captions, not sentences.** `alb/background-390x844.png`
says *it's now* and *you heard it today*; `alb/next-390x844.png` says *it just
played*; the paste says *you finish this one*, *you were just playing them*.
*Why*: no *when*, and the one thing the box owns — its arithmetic — is set at
0.86em italic, smaller than the album's name. A person cannot check a claim that
does not say when.

**F4. A row has exactly one action.** `Play.svelte`: the row's `.open` is
`begin(pick)` and there is nothing else on it. *Why*: *add to a list*, *play
next*, *queue*, *send to the phone*, *go to the album* — the owner's list — have
nowhere to live, so they do not exist.

**F5. Nothing says what is after the album, and at the end the player
vanishes.** `alb/through-390x844.png`: the album ran out and **there is no bar**
(`queue.js::step` → `halt()`; `docs/rilti.md` §5 pins that end). *Why*: the
screen's last word about the music is a disappearing strip; "what happens next"
is the one question a listening person has at 0:02 of the last track.

**F6. The album page has no face and no play.** `alb/tracks-390x844.png`: the
heading, the tabs, and nine numbered rows — **no sleeve, no ▶, no verbs**. To
play the album through you must go *up* a level and press the card you just
left. *Why*: this is the screen a person came for, and it is the plainest one in
the app.

**F7. A track row's only action is play-from-here.** `Tracks.svelte`: the row is
one button; `begin_at`. *Why*: the three things a person does to a *track* (put
it on a list, play it next, find its album) do not exist.

**F8. A track cannot be added to a list, anywhere.** `Lists.svelte` offers ↑↓✕
per track; `lists.js` exports `load/save/keep/move/drop/forget` — there is no
`add`; `playlists.js::playlist_of` builds a list *from an album*. The only input
to the family's lists is an album card's ＋ (`alb/albums-390x844.png`). *Why*: a
list that can only hold a whole album is an album shortcut, not a list.

**F9. A named, empty list cannot be made.** `lists.js::keep(album)` is the only
create; the tab's own empty state says so: *No playlists yet — a list is made
from an album.* *Why*: the box takes `tracks: []` with a name today
(`playlist.rs`, `ends.rs`); the app has no affordance and no copy for the state
it would produce.

**F10. The Playlists tab is a spreadsheet.** `alb/playlist-390x844.png`: 27
controls for nine tracks, two of them disabled arrows at the ends, the delete ✕
for a *family* list at the head with no confirm and no undo. *Why*: editing
controls standing in the flow of what you listen to; and a destructive press one
thumb-width from the play press.

**F11. A list has no name edit, no cover, no running time.** `playlists.js` has
no rename caller; the head says `alice · 9 tracks` and nothing about how long,
what it starts with, or how to change its name. *Why*: the box's `Change` takes a
rename (same id, another `name`, same tracks) and nothing calls it.

**F12. There is no search.** `lib/albums-1600x1000.png`: ten albums, ten sleeves,
no field. `web/common/stores/registry.js`: rilti declares no `search` source, so
the shell's ⌘K cannot find music either. *Why*: ten albums is luck; a hundred is
the reason a library screen exists.

**F13. The tabs read as a web nav.** `alb/artists-390x844.png`: one 42.5px band,
three words, one underline, sitting at the top of the page where a thumb cannot
reach, with no mark, no count and no state. *Why*: it is the house's *room* tab
grammar (`apps/kurji/Tabs.svelte`) doing an app switcher's job; nothing on it
says "a music app" or "you are here".

**F14. The corner pill floats over content.** `alb/cover-390x844.png`: the 44px
screen disc at bottom-right, over the page's own rows, above the bar; in
`alb/playing-390x844.png` it stacks over the bar's round chevron — a column of
circles in the corner a thumb reaches for. *Why*: a fixed thing over a list is a
row nobody can press (the owner's own report, 2026-11-28), and the bar already
draws the same door.

**F15. The bar's two numbers are its smallest type.** `Bar.svelte` +
`measurements.json`: `.at` is 0.78em (**13.26px**) and `.place` 0.9em *of that*
(**~11.9px**) while the title is 0.95em/16.15px — the clock and the place, the two
numbers the owner asked for by name, are the quietest words in the player. *Why*: hierarchy says the number you check is a glance, and a glance is
bigger than the name you already know.

**F16. A screen reader never hears the reason.** `Play.svelte` puts
`aria-label="Play “Chromatica”"` on the card whose text is the ranker's sentence —
an `aria-label` replaces the content, so the one thing this screen exists for is
**not announced at all**. *Why*: accessibility is not a coat of paint; it is the
same hierarchy expressed a second way.

**F17. Every state is one grey sentence.** `Index.svelte`'s `.said`: *Reading the
library…*, *No pick right now.*, *Nothing to play yet — the library has no albums
in it.*, *No albums yet — the library has no tagged music.*, *No playlists yet — a
list is made from an album.*, *This isn't the whole library.* Waiting, empty,
partial and refused are the same size, the same place and the same ground; only a
refusal gets a button (`alb/background-390x844.png` shows the shape). *Why*: a
person cannot tell *wait* from *broken* from *empty*, and the first of those is
the one that makes an app feel slow.

**F18. The desk wastes its width.** `lib/albums-1600x1000.png`: four 299px sleeves
in a 1248px column, ~330px under them. `alb/playlist-1600x1000.png`: one 640px
list in the 1248px column with 600px of paper to its right. The Play rail is
capped at 52em inside the 68em column (`Play.svelte`). *Why*: the desk has room
for the queue beside the rail and for a list beside its own tracks, and spends it
on margin.

**F19. A level is still not an address.** `drill.js` is the island's own
(`docs/rilti.md` §5 keeps it that way), so an album cannot be sent to anyone and
a reload cannot be linked to a place. What #269 changed is the walk: a drill is
now an entry of this page's, so browser Back goes up a level at a time, a reload
adopts the entry it was mounted into, and a tab press or a kind switch replaces
the current entry in place. This one is the shell's shape, not a bug; it is
listed because §2 has to say what *Back* does instead.

**F20. One door, two homes.** The screen door is drawn twice (the corner pill and
the bar's `.attach`), hidden in one place when the panel is up and never in the
other; the panel's own toggle is a drawn chevron with no label. *Why*: two
spellings of one press is the house's own definition of noise.

**F21. The smallest press is the one you need most.** `measurements.json`: the
album card's `＋ playlist` is **85×25.7px**. It is the quiet control a thumb must
find on every library screen that is still under the 44px floor — the back chip
was ~24px tall and has been 45.9 × ≥84px since #269 (`Index.svelte`'s `.back`).
*Why*: a 25.7px pill is a miss on a hand, and a miss near a sleeve that *does*
play is a surprise start.

---

## 2. The flow map

### 2.1 The places, and the surface

```
                        ┌───────────────────────────────┐
                        │  THE BAR  (the room's player) │  always at the bottom edge
                        │  one row, no panel            │  the bar is not a place
                        └───────────────────────────────┘
   Play ◀────────────▶ Artists ◀────────────▶ Playlists          (the tab strip)
    │                    │                        │
    │                    │ artists root           │ lists
    │                    ▼                        ▼
    │                 an artist ──▶ an album    a list
    │                                 │           │
    │                                 └──▶ a track's ⋯ ──▶ “add to a list” ──▶ picker
    │                                                   └──▶ “play next”
    └── Lately (a strip) ──▶ plays an album        (a menu/sheet is not a place)
```

Three places, one surface, two overlays (a track's `⋯`, the list picker). Every
overlay closes back onto the place that opened it; no overlay starts a sound
(the picker and the menu have no play verbs except *play next*, which says so).

### 2.2 Tap by tap

`level` is `main[data-level]`; `❖` marks a press that starts a sound **on
purpose**; `→` is a place change; `↩` is where you come back from.

| # | standing in | press | lands | way back |
|---|---|---|---|---|
| 1 | anywhere | open the island | Play (`play`) | — |
| 2 | Play | the lead card, anywhere ❖ | the album is the queue, playing; the bar appears (`1 of 9`) | the bar |
| 3 | Play | a rail row, anywhere ❖ | that album plays | as above |
| 4 | Play | a rail row's `⋯` | the **album menu**: *Add the album to a list…*, *Go to the album* | Escape / a press outside / the same `⋯` |
| 5 | Play | a *Lately* sleeve ❖ | that album plays | as above |
| 6 | Play | *Artists* / *Playlists* | that place, at its root | the tab strip |
| 7 | Artists (root) | the search field, type | the root's list becomes the matches, grouped `Artists / Albums / Tracks`; `data-level` stays `artists` | `Clear`, or Escape, or emptying the field |
| 8 | Artists (root) | the kind switch *Albums* / *Tracks* | the flat grid / the flat track list (`all-albums` / `all-tracks`); the h1 says the kind | the switch back — a flat kind wears **no back chip**, because the switch is still on the screen |
| 9 | Artists (root) | an artist card (sleeve or name) | `→ albums`: that artist's page | `‹ Artists` |
| 10 | an artist | an album card's sleeve or name | `→ tracks`: the album page | `‹ <artist>` |
| 11 | an album | `▶ Play` ❖ | the album is the queue from track 1 | the bar |
| 12 | an album | a track row ❖ | the album at that track (`3 of 9`) | as above |
| 13 | an album | a track's `⋯` | the **track menu**: *Play next*, *Add to a list…*, *Go to the album* | Escape / a press outside |
| 14 | an album | `＋ Add to a list` | the **picker**: *Add 9 tracks from “Night Ferry” to…* | *Done* / Escape; the list stays where it was |
| 15 | a picker | a list's row | the album's tracks are added (a tick appears); the sheet stays open for a second list | *Done* |
| 16 | a picker | *New list…* → a name → Enter | a new list holding the tracks, ticked; you stay in the picker | *Done* → the new list is in *Playlists* |
| 17 | Playlists | `＋ New list` → a name → Enter | `→ list`: the new list's page, **empty** (`Nothing here yet…`) | `‹ Playlists` |
| 18 | Playlists | a list's sleeve | `→ list`: the list page | `‹ Playlists` |
| 19 | Playlists | a list's `▶` ❖ | the list plays (the bar says `playlist:<id>`, as today) | the bar |
| 20 | Playlists | a list's `⋯` | *Rename…*, *Delete list…* | Escape |
| 21 | a list | `▶ Play` ❖ / a track ❖ | the list plays / the list at that track | the bar |
| 22 | a list | `＋ Add tracks` | the **library sheet**: search + every track, ticks, *Add 3 tracks* | *Cancel* / Escape |
| 23 | a list | a track's `⋯` | *Move up*, *Move down*, *Take it off*, *Go to the album* | Escape |
| 24 | a list | `⋯` → *Delete list…* | a confirm: *Delete “Night Ferry”? It's a family list — everyone loses it.* | *Keep it* |
| 25 | a list | `⋯` → *Rename…* | the h1 becomes a field | Escape / Enter |
| 26 | the bar | the sleeve, or the words beside it | the album's own page — a list's own page when a list is on the bar (`Bar.svelte`'s `open_press`/`on_open`:514-523, `Index.svelte`'s `bar_open`:619-628); a lone record and a film name no key and stay a `span` | the page's own chip (§2.3) |
| 27 | the bar | the screen glyph, first in the acts | attach, or let go: `Detach from <name>` while this hand is on a screen, else `Attach to <name>` — the one hold `@stores/screen_door` owns (`cue_read.js::attach_row`:717-747, `ScreenRow.svelte`:162-173); more than one screen and the press asks (`ScreenDoor.svelte`'s `ask`) | the same glyph |
| 28 | the bar | ⏮ / ▶ / ⏸ / ⏭ | one fold (`@stores/screens::bar_toggle`/`bar_prev`/`bar_skip`): a cue at the screen while attached, this hand's element otherwise — the bar has no verb of its own | — |

**The bar has no ■ and no panel.** The stop was the queue's (`stop_bar`, `sound_stop`) until the row became one card (9f3b2e74) and it went with the second surface: a queue started in rilti plays out or is replaced, and a screen is stopped from the room's card (`ScreensPanel.svelte`:788).

### 2.3 How you get *back*

- **One chip, one level**: `‹ <the level it goes to>` sits above the h1 in the
  header block, `45.9px` tall and at least `84px` across at a hand's 17px root
  (it was ~24px before #269), in the notch block. It names its destination —
  `Artists`, the artist's name, `Playlists` — never "Back".
- **A tab press is a tab's root** (`drill.js::to_tab`, unchanged): pressing
  *Artists* while deep in an album goes to the artists' root, and your old place
  is not kept (a considered decision, `docs/rilti.md` §5).
- **Overlays close to where they were opened**; Escape closes the top-most one
  only (the house's modal rule, `docs/ui/chrome.md` §The ladder).
- **The chip goes up; Back is the drill's.** A press that **drills** — an
  artist in, an album in, a list's page — pushes one entry, so browser Back
  walks back out of it; a **top-level change** — a tab press, the kind switch —
  replaces the current entry in place, so a tab was never an entry to walk back
  through. The chip is one level up: a **pop** when the page has an entry of its
  own behind it, a **replace** when the island was mounted deep and has none.
  **A level is still not an address** (F19): nothing is written into the URL,
  and a reload adopts the entry it was mounted into.

### 2.4 The rule this map keeps

**A tap never starts a sound by surprise** (`docs/rilti.md` §5's drill rule):
browsing is inert; a ▶ or a card that *is* an offer plays; a row's own press
plays. The one place a whole surface plays is the Play tab's lead and rail rows,
and they carry a ▶ to say so. Every new verb in this document is inert.

---

## 3. The screens, drawn

**How to read the drawings.** Each frame is the island's own box:
`390 − 2×19.5 = 351px` of column at 390, `1248px` at 1600. `░` is the serration
and the gear (the house's, drawn by the shell — Rilti draws neither). Numbers in
`[brackets]` are sizes in `em` at the size named. Every control named in a box is
a real element with a word or a mark; nothing is a decoration.

Sizes the drawings use (add these to the app's own scale; no new tokens, no new
fonts):

| token | 390 | 1600 | where |
|---|---|---|---|
| `--tap` (the thumb floor) | 2.6em ≈ 44px | 2.4em ≈ 44px | every control |
| row sleeve | 3.25em (55px) | 3.5em (66px) | a rail row, a track's album line |
| card foot / verbs height | 2.6em (44px) | 2.4em (44px) | `.keep`, `▶ Play`, `＋ Add…` |
| header sleeve (album) | 9.5em (161px) | 12em (228px) | the album page |
| header sleeve (artist, list) | 7.5em (127px) | 8.5em (161px) | an artist, a list |
| lately sleeve | 5.5em (94px) | 6.5em (124px) | Play's *Lately* |
| section line | 0.82em / 600 | 0.82em / 600 | `Lately`, `Your lists`, `What's on`, `After this` |
| reason (the ranker's), the lead | 0.95em italic, `--text-main` | 1em italic | the lead card |
| reason, a row | 0.92em italic, `--text-main` | 1em italic | every rail row |
| facts | 0.8em, `--text-muted`, tabular | 0.82em | `9 tracks · 34 min` |

**Four marks to draw** (`@comps/marks.js`; the rest already exist — `PLAY`,
`PAUSE`, `BACK`, `FORWARD`, `STOP`, `PLUS`, `UP`, `DOWN`, `CROSS`, `CHEVRON`,
`HEARD`, `DISC_OUT`/`DISC_HOLE`, `SCREEN`):
`MORE` (three dots on a 16×16 grid, `r=1.1`), `SEARCH` (a circle outline and a
handle, `M8 2.6a4.6 4.6 0 1 0 0 9.2 4.6 4.6 0 0 0 0-9.2z` + a `M11 11l3 3`
stroke), `LIST` (three 1.6px bars at y 4.2 / 8 / 11.8, x 3…13) and `TICK`
(`M3.6 8.4 6.4 11.2 12.4 4.4`, stroked 2, round caps — the picker's tick, §3.8). `PLAY` is
already drawn and is the *Play* place's mark; `DISC_OUT`+`DISC_HOLE` are the
*Artists* place's (a record is the library); `LIST` is *Playlists*'.

### 3.0 The tab strip — the places row (both sizes, and the same markup)

It sits in the header block, under the lede, at both sizes (the house's top
grammar, `apps/kurji/Tabs.svelte`); the *bottom* placement is refused with
numbers in §10 Q1.

```
 390 ─────────────────────────────────────────── 1600
┌──────┬─────────┬───────────┐          ┌───────┬──────────┬────────────┐
│ ▶    │ ◉       │ ≡         │          │ ▶     │ ◉        │ ≡          │
│ Play │ Artists │ Playlists │          │ Play  │ Artists  │ Playlists  │
│      │ 2       │ 3         │          │       │ 2        │ 3          │
└──────┴─────────┴───────────┘          └───────┴──────────┴────────────┘
  44px tall; each lens min-width 5.5em, mark 1.05em over a 0.82em word
```

- Each lens is a **column**: mark (1.05em), word (0.82em / 600; the active one
  700 and `--text-bright`), count (0.72em, `--text-muted` — the number of
  artists / lists the shelf and fold hold; *Play* has none).
- **The active lens is a plate**: `--background-alt` ground, `inset 0 0 0 1px
  var(--border)`, radius 8px, and the mark in `--serration`. (§11.6's **T2**: in
  the 390 frame the plate's bottom edge runs *through* the count, because the
  count is absolutely placed and the plate's padding does not reach it.) No underline, and
  the nav draws **no full-width rule** — the header block keeps the one hairline
  under the lede instead (`nav.tabs { border-bottom: 0 }`).
- Targets: the whole lens is 44px tall and at least 5.5em wide.
- The marks are `aria-hidden`; the lens's text is its name (`Play`, `Artists`,
  `Playlists`), the count is `aria-label`-appended (`Playlists, 3 lists`).

### 3.1 Play — 390, and the desk's two columns

What is above the fold: the header, the lead, **three** rail rows, the *Lately*
section line and the first of its sleeves.

```
░ serration ░░░░░░░░░░░░░░░░░░░░░░░░░░░░ ◔ gear (top-left, 44×99.5)
┌──────────────────────────────────────────────┐ 351 wide
│ Play                                         │ header h1 1.9em (32px), .notch-clear
│ Next, from what you've been listening to.    │ header p 0.95em
│ ┌──────┬──────────┬───────────┐              │
│ │ ▶    │ ◉        │ ≡         │              │ the places row (3.0)
│ │ Play │ Artists  │ Playlists │              │
│ │      │ 2        │ 3         │              │
│ └──────┴──────────┴───────────┘              │
│                                              │
│ ┌──────────────────────────────────────────┐ │ LEAD (padding .85em, r 14,
│ │ ┌────────┐ Chromatica                  ⋯ │ │  --background-alt + 1px border)
│ │ │        │ Lady Gaga · 6 tracks · 18 min │ │ sleeve 6.2em (105px)
│ │ │  ▶     │ you finished it last night    │ │ name 1.15em/700
│ │ └────────┘                               │ │ by+facts 0.86em muted
│ └──────────────────────────────────────────┘ │ why 0.95em italic --text-main
│ ┌──────────────────────────────────────────┐ │
│ │ ┌─────┐ ART POP                    ⋯     │ │ ROW: 64px tall; sleeve 3.25em
│ │ │     │ Lady Gaga · 5 tracks · 21 min    │ │ name 1.02em/700; facts .8em;
│ │ └─────┘ you skip it after 12 s           │ │ why .92em italic; ⋯ 44×44
│ └──────────────────────────────────────────┘ │ ( --tap )
│ ┌──────────────────────────────────────────┐ │
│ │ ┌─────┐ Born This Way               ⋯    │ │
│ │ │     │ Lady Gaga · 6 tracks · 24 min    │ │
│ │ └─────┘ you play it around this hour     │ │
│ └──────────────────────────────────────────┘ │
│ ┌──────────────────────────────────────────┐ │
│ │ ┌─────┐ Joanne                     ⋯     │ │
│ │ │     │ Lady Gaga · 6 tracks · 27 min    │ │
│ │ └─────┘ you haven't played it yet        │ │
│ └──────────────────────────────────────────┘ │
│                                              │
│ Lately                                       │ section line .82em/600
│ ┌──────┐┌──────┐┌──────┐┌──────┐             │ sleeves 5.5em (94px),
│ │      ││      ││      ││      │             │ 4 visible, overflow scrolls
│ └──────┘└──────┘└──────┘└──────┘             │
│ Chromatica Born…  A Star… Joanne             │ name .78em, one line ellipsis
│ today     mon     last wk  mon               │ when .72em muted
│                                              │
├──────────────────────────────────────────────┤
│  ┌────┐ Sour Candy            0:08 / 2:38 ▸  │ THE BAR (the house's)
│  │    │ Chromatica · Lady Gaga   1 of 6      │ 116.5px, unchanged structure
│  └────┘ ⏮  ⏸  ⏭  ▭                          │ (lane hooks, §9)
└──────────────────────────────────────────────┘
```

Rules this screen keeps:

- **One press, one offer.** The lead card and each rail row play the album
  (`begin`). The lead's sleeve carries the `▶`; every row carries a `▶` in its
  sleeve's corner too (2.2em, `--tap` on the row) so the row's meaning is not
  guesswork.
- **The `⋯` is the only other press on a row** (44×44 at the row's right end,
  outside the row's play button) — **the lead card included** (its own corner,
  §9's as-built). It opens the album menu (§3.7): *Add the album to a list…*,
  *Go to the album*.
- **The facts line is the identity line.** `artist · N tracks · length` on every
  row (today only the lead has the count) — this is F2's fix.
- **The reason is a sentence in the reading ink**, the box's own words verbatim
  (the lane holds the DOM to the box's `why`, §9) and §7's C8 makes it carry
  *when*.
- **Lately** is a horizontal strip of the last 8 albums played (newest first),
  each sleeve a play press, the album's name and the day under it. One album:
  the strip draws it and the line beside it says *One so far.* Nothing played:
  see §6's cold state.
- **The bar is untouched** except that its corner door is now the only door
  (§3.9).

**Desk (1600): two columns.** The header, the places row and the bar are the
page's; the body is a 2-column grid, `40em | 1fr` (760 + 456 + 2em gap = 67em,
inside 68em):

```
┌──────────────────────────────────────────────────────────────────────────┐ 1248
│ Play                                                                     │
│ Next, from what you've been listening to.                                │
│ [▶ Play] [◉ Artists 2] [≡ Playlists 3]                                   │
│ ┌────────────────────────────────────┐  ┌─────────────────────────────┐ │
│ │ LEAD  (sleeve 8em, 3 facts)        │  │ Lately                      │ │
│ │ ┌─────┐ Chromatica                 │  │ ┌────┐┌────┐┌────┐┌────┐    │ │
│ │ │     │ Lady Gaga · 6 · 18 min     │  │ └────┘└────┘└────┘└────┘    │ │
│ │ └─────┘ you finished it last night │  │ ┌────┐┌────┐                │ │
│ └────────────────────────────────────┘  │ └────┘└────┘                │ │
│ ┌────────────────────────────────────┐  │ ┌─────────────────────────┐ │ │
│ │ ART POP   Gaga · 5 · 21 min   ⋯    │  │ │ Your lists              │ │ │
│ └────────────────────────────────────┘  │ │ ┌────┐ Night Ferry      │ │ │
│ ┌────────────────────────────────────┐  │ │ │    │ alice · 9 · 34m  │ │ │
│ │ Born This Way  Gaga · 6 · 24m  ⋯   │  │ │ └────┘                   │ │ │
│ └────────────────────────────────────┘  │ │ ┌────┐ Sunday           │ │ │
│ ┌────────────────────────────────────┐  │ │ │    │ alice · 4 · 15m  │ │ │
│ │ Joanne         Gaga · 6 · 27m  ⋯   │  │ │ └────┘                   │ │ │
│ └────────────────────────────────────┘  │ │ all 3 lists ›           │ │ │
│ ┌────────────────────────────────────┐  │ └─────────────────────────┘ │ │
│ │ A Star Is Born Gaga · 5 · 21m  ⋯   │  │                             │ │
│ └────────────────────────────────────┘  │                             │ │
├──────────────────────────────────────────────────────────────────────────┤
│ the bar (70.6px, unchanged)                                              │
└──────────────────────────────────────────────────────────────────────────┘
```

- The right column is **Lately** (a 4-up grid; 8 at most) and then **Your
  lists**: three rows a door each (the sleeve and the facts; a row opens the
  list's page) and `all 3 lists ›`, which presses the *Playlists* lens.
- **No transport and no "now playing" in the column.** The bar is on the same
  screen and the panel is one press away; a second strip of transports is the
  owner's *"two players, two transports"* (the 2026-11-28 report) wearing a
  column. The page's right column is **facts and doors**; the playing is the
  bar's.

> **Refused at the desk**: a third column for the artist drill. Two columns are
> a *rail and a fact*, a third would be a wall.

### 3.2 Artists — the root, 390, and the desk's masthead

```
░ serration ░░░░░░░░░░░░░░░░░░░░░░░░ ◔
┌──────────────────────────────────────────────┐
│ Artists                                      │ h1 1.9em
│ The library — 2 artists, 10 albums, 44       │ p 0.95em (a fact, not a spec)
│ tracks.                                      │
│ ┌──────────┬─────────┬──────────┐            │
│ │ ▶ Play   │ ◉ Artists│ ≡ Playl. │            │ places row
│ └──────────┴─────────┴──────────┘            │
│ ┌──────────────────────────────────────────┐ │ SEARCH (2.6em / 44px tall,
│ │ ⌕  Find an album, an artist, a track      │ │  radius 999, --background-alt,
│ └──────────────────────────────────────────┘ │  1px --border, ⌕ 1em muted)
│ Artists 2    Albums 10    Tracks 44          │ the KIND SWITCH (.kinds,
│ ───────                                      │  0.88em; active 700 bright + a
│                                              │  2px rule under its own width)
│ ┌────────────────┐┌────────────────┐         │ the shelf: 2-up, 15.3px gap
│ │                ││                │         │ sleeve 167.8
│ │      ◉         ││      ◉         │         │ li.on ring (the queue's artist)
│ │                ││                │         │
│ └────────────────┘└────────────────┘         │
│ Lady Gaga          Tony Bennett              │ name 1em/600
│ 8 albums           2 albums                  │ by 0.86em muted
│ └────────────────┘└────────────────┘         │
│                                              │
│ ── above the fold ends about here ──         │
└──────────────────────────────────────────────┘
├──────────────────────────────────────────────┤ the bar
```

- **The search field sits under the places row**, full column width at 390; it
  filters in place (no submit). While it holds text the shelf is replaced by
  the matches (§3.2b) and the h1 stays the place.
- **The kind switch** is three counted words, not a second tab strip: `.kinds`
  `.kind`, active = `--text-bright` / 700 with a 2px `--selection` rule hugging
  its own width. Its h1 is the kind (`Artists` / `Albums` / `Tracks`), and
  `data-level` is `artists` / `all-albums` / `all-tracks` (never `albums` or
  `tracks`, which are the drill's two levels — §9).
- **The artist card** is unchanged in grammar: a borrowed sleeve (the first of
  the artist's albums with a picture), the name, `N albums`. No ▶, no foot (a
  card that plays would have to pick an album). One addition: the sleeve's
  `li.on` ring marks the artist whose album the bar is on — the album the
  *screen* is on while a cast stands, this hand's queue otherwise
  (`@stores/bar::artist_lit`: an artist has no key in the echo, so the card is
  resolved on the shelf this page already holds, `browse.js::album_of`). A
  playlist on the bar lights no artist — a list is nobody's album, and its
  `artist` is its author.
- **Nothing here plays — except a record's own row.** An artist card and an
  album card only open. A row of the flat *Tracks* list (and a search's track
  result) is an offer: **tap a track, it plays** — the album as the queue, from
  that record (§2.4's *a row's own press plays*). Its 44×44 chevron is the
  album-reveal, one press away at the row's right.

**3.2b The same screen while searching** (`data-level` stays `artists`)

```
│ ⌕  born                                  ✕  │ the field holds the words; ✕ clears
│ 5 matches                                    │ a count line, .82em muted
│ Artists                                      │ group line (only kinds present)
│ ┌────────────────┐                           │
│ │      ◉         │                           │ (an artist card, as above)
│ └────────────────┘                           │
│ Albums                                       │
│ ┌────────────────┐┌────────────────┐         │ cards, as the shelf
│ └────────────────┘└────────────────┘         │
│ Tracks                                       │
│ ┌──────────────────────────────────────────┐ │ a flat row: sleeve 2.6em,
│ │ ┌──┐ Born This Way        Lady Gaga 3:41 │ │ title, artist · album, length;
│ └──┴──────────────────────────────────────┘ │  the row plays it; the chevron
│                                              │  opens its album at that track
```

- Search matches **the start of any word**, case folded, on album title, artist
  and track title (`@utils/match`'s rule, the house's one — the same rule the
  shell's search uses). Pure, in `search.js`, tested without a DOM.
- A **track** result plays it: **tap a track, it plays** — the album as the
  queue, started at that record (`@stores/queue::begin_at`, the album page's
  own road), and the row wears the album page's `li.on` mark while it is on.
  The **album-reveal** is still one press away: the 44×44 chevron at the row's
  right (`on_find`, *Show “Every High Has a Come Down” in “Burnout”*) opens its
  album's page with that row marked and scrolled into view.
- Empty: §6's *Nothing matches “born”.*

**Desk (1600)**: the header is a masthead — the h1 and its fact line on the
left, the search field (20em) at the right of the same band, the places row
under both, and the kind switch under that. The drawing:

```
│ Artists            2 artists, 10 albums, 44 tracks.     ┌──────────────┐ │
│                                                          │ ⌕ Find…      │ │
│ [▶ Play] [◉ Artists 2] [≡ Playlists 3]                  └──────────────┘ │
│ Artists 2   Albums 10   Tracks 44                                        │
│ ┌─────────┐┌─────────┐┌─────────┐┌─────────┐    the shelf: 4-up, 299.3   │
│ └─────────┘└─────────┘└─────────┘└─────────┘                             │
```

### 3.3 An artist — 390 and 1600

```
 390                                        1600
┌────────────────────────────────────────┐ ┌──────────────────────────────────┐
│ ‹ Artists                              │ │ ‹ Artists                        │
│ ┌────────┐ Lady Gaga                   │ │ ┌───────┐ Lady Gaga              │
│ │ sleeve │ 8 albums · 44 tracks ·      │ │ │       │ 8 albums · 44 tracks  │
│ │ 7.5em  │ 5 h 12 min                  │ │ └───────┘ · 5 h 12 min           │
│ └────────┘                              │ │                                  │
│ ┌────────────────┐┌────────────────┐   │ │ ┌───────────┐┌───────────┐       │
│ │  sleeve        ││  sleeve        │   │ │ ┌───────────┐┌───────────┐       │
│ │        ▶       ││        ▶       │   │ │ │           ││           │       │
│ └────────────────┘└────────────────┘   │ │ │     ▶     ││     ▶     │       │
│ A Star Is Born…    ARTPOP              │ │ └───────────┘└───────────┘       │
│ Lady Gaga          Lady Gaga           │ │ A Star Is Born  ARTPOP           │
│ 5 tracks · 21 min  5 tracks · 21 min   │ │ …                                │
│ [＋ list]          [＋ list]            │ │ [＋ list]                        │
└────────────────────────────────────────┘ └──────────────────────────────────┘
```

- The **artist header** is new: borrowed sleeve 7.5em / 8.5em, the name (h1),
  one fact line (`8 albums · 44 tracks · 5 h 12 min` — summed from the shelf's
  durations, `browse.js`'s `length_of`). Above the fold at 390: the header + two
  cards.
- The **album card** is today's, with three fixes: the foot's `＋ list` grows to
  44px (F21), the facts read `5 tracks · 21 min` — the count stays its own
  `.count` element and the length rides the `.length` sibling beside it, because
  the lane reads `.count` as the tracks' number and nothing else — and the
  sleeve's `▶` is 2.75em (44px) in the corner. The sleeve and the name are one press (they may stay two buttons, as
  today); the ▶ and ＋ are their own buttons and are never nested inside the
  press — one focusable control per button, always.
- The artist page has **no other content**: an artist with two albums is a short
  page, and that is honest. (A *Top songs* block derived from the history is a
  later, optional change — §7 C21.)

### 3.4 An album — 390 and 1600 (the page that does not exist today)

```
 390 (a 351 column)                          1600 (a 1248 column)
┌────────────────────────────────────┐  ┌───────────────────────────────────────┐
│ ‹ Lady Gaga                        │  │ ‹ Lady Gaga                           │
│ Night Ferry                        │  │ ┌────────────┐ Night Ferry            │
│ Lady Gaga · 9 tracks · 34 min      │  │ │            │ Lady Gaga · 9 tracks ·  │
│        ┌───────────────┐           │  │ │   sleeve   │ 34 min                  │
│        │               │           │  │ │   12em     │ ┌───────┐┌──────────────┐│
│        │    sleeve     │           │  │ │            │ │▶ Play ││＋ Add to a list││
│        │    9.5em      │           │  │ └────────────┘ └───────┘└──────────────┘│
│        └───────────────┘           │  │ ┌──────────────────────────────────────┐│
│   [▶ Play] [＋ Add to a list]       │  │ │ 1  Windward                    0:02 ⋯││
│ ┌────────────────────────────────┐ │  │ │ 2  Slack Tide                  0:02 ⋯││
│ │ 1  Windward              0:02 ⋯│ │  │ │ …                                    ││
│ │ 2  Slack Tide            0:02 ⋯│ │  │ └──────────────────────────────────────┘│
│ │ …                              │ │  │                                       │
│ └────────────────────────────────┘ │  └───────────────────────────────────────┘
└────────────────────────────────────┘
```

- **Header** (the lane's block, `header`): `.back`, `h1` = the album's title,
  `p` = `artist · N tracks · length`. Unchanged hooks (§9).
- **The portrait**: the album's sleeve at `9.5em` (161px) on the phone, centred
  in the column, `12em` (228px) at the desk, inside a new `.album` block: below
  the facts at 390, beside them at 1600. (§11.6's **T3** shrinks the phone's
  sleeve to `6.2em` and stands it *beside* the h1: the frames' first record sits
  at y 493.5 of 844, and 193 of those pixels are this band.) It wears the `li.on` ring and the `HEARD`
  mark when the bar is on it — and the two are **two questions** (`docs/vidni.md`
  §7.2): the *mark* is the record (`@stores/bar::mark_of`), the *ring* the
  container (`@stores/bar::lit_key_of` — the list the screen is on while a cast
  stands, this hand's queue otherwise), and the same ring is a list's row (§3.5),
  a lead pick and a `Lately` row (§3.1) and a list's page face (§3.6): one fold
  for every sleeve that marks a container. **A film** on the screen lights none of
  them — it is the bed's row that would ring, and the bed is paused under it
  (`bar.js::lit_key_of`:546-548); a picture over a playing bed keeps the bed's own
  ring, because the bed is what is playing.
- **The verbs**: `▶ Play` (a filled pill: `--background-alt` + 1px `--border`,
  or the `--serration` ink at 1.02em/600; 44px tall, 8.5em wide) and
  `＋ Add to a list` (a quiet pill, the same height). They are **the album's own
  two verbs**; no `⋯` on the album (the artist is one chip away, and a menu with
  one row is a lie).
- **The track list** (`.songs`, unchanged hooks): rows 48px tall. The song
  button keeps today's `1.9em | minmax(0,1fr) | auto` — `.no` (the number, or the
  `HEARD` mark while the bar is on that record), `.title`, `.time` — and the
  `.more` (the `⋯`, 2.6em) is a **sibling** beside it, outside the button (never
  a button in a button). **The row's press is play-from-here.** The mark is
  **the bar's record** (`@stores/bar::mark_of`): while a cast stands the room's
  reading wins, never this hand's queue index — one fold for the bar, this page
  and the list page (§3.6), so a marked row and the bar cannot name two records.
- The album page has no closing line: its list is the page, and a sentence
  after it would repeat what the facts already said.

### 3.5 Playlists — 390 and 1600

```
 390                                           1600
┌────────────────────────────────────────┐ ┌────────────────────────────────────┐
│ Playlists                        ＋    │ │ Playlists                       ＋  │
│ The family's lists — 3 lists, 27       │ │ 3 lists, 27 tracks, 1 h 48 min.    │
│ tracks, 1 h 48 min.                    │ │ ┌──────────────────────────┐┌─────┐ │
│ ┌────────────────────────────────────┐ │ │ │ Night Ferry        ▶  ⋯  ││ …   │ │
│ │ ┌────┐ Night Ferry        ▶    ⋯   │ │ │ └──────────────────────────┘└─────┘ │
│ │ │    │ alice · 9 tracks · 34 min    │ │ │ (two columns, 1.1em gap)           │
│ │ └────┘                             │ │ │                                     │
│ └────────────────────────────────────┘ │ │                                     │
│ ┌────────────────────────────────────┐ │ │                                     │
│ │ ┌────┐ Sunday              ▶    ⋯   │ │ │                                     │
│ │ │    │ alice · 4 tracks · 15 min    │ │ │                                     │
│ │ └────┘                             │ │ │                                     │
│ └────────────────────────────────────┘ │ │                                     │
│                                        │ │                                     │
│ ── while a name is being made: ──      │ │                                     │
│ ┌────────────────────────────────────┐ │ │                                     │
│ │ Name this list                  ⏎  │ │ │                                     │
│ └────────────────────────────────────┘ │ │                                     │
└────────────────────────────────────────┘ └────────────────────────────────────┘
```

- **`＋ New list`** sits in the header's right, a 44px `＋` with
  `aria-label="New list"`. (§11.6's **T5**: in the 1600 frame that disc stands
  1200 px from the h1 it belongs to; it becomes a labelled pill on the h1's
  line, and the tab's rows go two-up at the desk.) Pressing it grows the name field in place (a
  `--background-alt` row, 44px, focus in it, `Enter` creates, `Escape`/a press
  away cancels). It is **not a modal**: naming one thing is one line.
- **A list row**: the sleeve (2.9em; the first track's picture, or the `DISC`
  blank) **opens the list's page**; the name and the `▶` (44px) **play** the list,
  as they do today (`Lists.svelte`'s whole head is the play press, and
  `playlists.js::album_of` is unchanged); `whose · N tracks · length` sits under
  the name; and a `⋯` (44px) holds *Rename…*, *Delete list…*.
- The tab draws **no tracks** (F10). Nine rows of arrows become a page.
- The desk is two columns of rows (the tab's existing `column-count: 2` habit,
  kept).

### 3.6 A list — 390 and 1600

```
 390                                        1600
┌────────────────────────────────────────┐ ┌──────────────────────────────────────┐
│ ‹ Playlists                            │ │ ‹ Playlists                          │
│ Night Ferry                            │ │ ┌──────────────┐ Night Ferry         │
│ alice · 9 tracks · 34 min              │ │ │              │ alice · 9 tracks ·   │
│ ┌──────────────┐                       │ │ │  (sleeve     │ 34 min               │
│ │              │                       │ │ │   7.5em)     │ ┌────────┐┌────────┐ │
│ │   sleeve     │                       │ │ │              │ │ ▶ Play ││＋ Add  │ │
│ └──────────────┘                       │ │ └──────────────┘ └────────┘└────────┘ │
│      [▶ Play]  [＋ Add tracks]   ⋯     │ │              ⋯                         │
│ ┌────────────────────────────────────┐ │ │ ┌────────────────────────────────────┐ │
│ │ 1  Slack Tide   Night Ferry     ⋯  │ │ │ │ 1  Slack Tide   Night Ferry    ⋯   │ │
│ │ 2  Windward     Night Ferry     ⋯  │ │ │ │ …                                  │ │
│ │ …                                  │ │ │ │                                    │ │
│ │ 9  Landfall     Night Ferry     ⋯  │ │ │ │ 9  Landfall     Night Ferry    ⋯   │ │
│ └────────────────────────────────────┘ │ │ └────────────────────────────────────┘ │
└────────────────────────────────────────┘ └──────────────────────────────────────┘
```

- `‹ Playlists` is the way back; the **name is editable in place** (press the
  h1 → it becomes a field; `Enter` saves as a rename `Change` with the same
  tracks, `Escape` cancels; the page never shows the new name as saved before
  the box's fold answers — the tab's existing rule, `lists.js`).
- The verbs: `▶ Play`, `＋ Add tracks` (the library sheet, §3.8b), `⋯` (*Rename…*,
  *Delete list…* — the confirm's words are §5).
- A row's `⋯`: *Move up*, *Move down* (disabled with a `title` at the ends —
  disabled is fine in a menu, it is not standing in the flow), *Take it off*,
  *Go to the album*. **No arrows in the rows** (F10). At the desk the arrows
  *also* appear on hover/focus at the row's right, because a mouse makes two
  presses cheaper than a menu.
- A missing record (an id the library no longer names) keeps the row, italic
  `no longer in the library`, and its `⋯` says *Take it off*.
- **A row's mark is the bar's record** (the album page's rule, §3.4): `HEARD`
  where the number was while the bar is on that record — the room's reading
  while the list is cast to a screen, the hand's element otherwise
  (`@stores/bar::mark_of`). The row and the bar never name two records.
- An **empty list**: the rows are gone and one block says
  `Nothing here yet. Press ＋ Add tracks, or open any album and press ＋ on a track.`
  It is the *only* place the app says how a track gets into a list, so it says
  both ways.

### 3.7 A track's `⋯` — the menu on a desk, the sheet on a hand

**An album's two acts are the card's own two buttons** (2026-12-03, the owner
looking at an album's menu: *“this can be collapsed to two buttons instead”* —
and then, with the two drawn in a floating pair, *“no i mean WITHOUT the …”*).
The album menu was two rows — *Add to a list…* and *Go to the album* — reached
through a `⋯`, and a card that can wear both errands needs neither the surface
nor the press that opens it. So the rail's card draws a `＋` (`on_picker`,
the same picker the album page's `＋ Add tracks` opens) and a `◎` (`on_album`)
beside its play press: two 44×44 plates at the card's trailing end, siblings of
the press and never inside it. Nothing is unnamed — each carries the album it
acts on (*Add “Chromatica” to a list*, *Go to “Chromatica”*). **A record's menu
stays**: its rows are three or more (*Play next*, *Add to a list…*, *Go to the
album*), and a menu of verbs reads down.

**Desk: anchored at the press** (`--z-menu`, the house's menu grammar —
`MsgMenu`'s mark + word rows, `apps/tavla/MsgMenu.svelte`):

```
┌───────────────────────────────┐
│ “Bell Buoy” · Night Ferry     │  .72em muted, the subject
│ ▶  Play next                  │  44px rows, mark 1em + word .95em
│ ＋  Add to a list…            │
│ ◉  Go to the album            │  (not while you stand on it)
└───────────────────────────────┘
```

**Hand: a sheet from the bottom** (`--z-sheet`, the ladder's *a panel that covers
part of the island* — the house has no bottom-sheet component, so this is one new
`Menu.svelte` in Rilti with two poses, not a second `Drawer`), the same rows 52px
tall, the subject as its head, a grab rule 2em wide:

```
┌────────────────────────────────────────┐
│              ▬▬▬                       │
│ “Bell Buoy” · Night Ferry              │
│ ────────────────────────────────────── │
│ ▶   Play next                          │
│ ＋   Add to a list…                     │
│ ◉   Go to the album                    │
│ ────────────────────────────────────── │
│              Cancel                    │
└────────────────────────────────────────┘
```

- **The album's variant** is the same surface with two rows: the subject is
  `“Night Ferry” · 9 tracks`, and the rows are `＋ Add to a list…` and
  `◉ Go to the album`. **No album card grows a `⋯`**: a card's foot is already
  three things and the album's page is one press away; the rail's `⋯` is the
  album's menu because a rail row has room for nothing else.

- One component, two poses (`pose="menu" | "sheet"`), the house's own habit.
- **`Play next`** puts the track after the one on the bar (`@stores/queue`'s
  `after`, §7 C12); its words when it has nothing to follow:
  `Nothing is on this phone. Play the album to start from here.` and the row is
  disabled with that `title`. **While a screen has the bar** — the hand's queue
  is loaded but a screen is attached, playing or not (§7.2) — the sentence is the
  other true one: `The music is on the screen — let go to queue here.` The gate is
  the attachment, not a sound: `can_next = !!$queue$ && !$attached$`
  (`Menu.svelte`:147).
- **`Add to a list…`** moves the same surface to the picker step (§3.8) — one
  surface, two steps; Escape/back goes one step.
- **`Go to the album`** is absent while you are already standing in that album's
  page.
- Nothing in the menu plays except *play next*, which says so.

### 3.8 The picker — *which list?* (390; the desk is the same rows as a modal)

```
┌────────────────────────────────────────┐
│              ▬▬▬                       │
│ Add “Bell Buoy” to…                    │  the subject, with the count:
│                                        │  “Add 9 tracks from “Night Ferry”
│ ✓  Night Ferry                         │  to…” for an album
│    alice · 9 tracks · 34 min           │  a listed row: tick, name, facts
│    Sunday                              │  (the track is already on it:
│    alice · 4 tracks · 15 min           │   the tick is filled and the
│ ＋  New list…                           │   line says “on it”)
│ ────────────────────────────────────── │
│                         Done           │
└────────────────────────────────────────┘
```

- A press on a row **toggles** the track (or the album's tracks) on that list:
  one `Change` carrying the whole `tracks` array, in order — the box's one shape
  (`playlist.rs`), no new door.
- The tick is a drawn path — a `✓` is a glyph the reader's font owns (the
  house's own lesson, `marks.js`'s header). `TICK` is named in §3's four.
- *New list…* grows the name field at the sheet's foot; `Enter` creates a list
  whose `tracks` are the subject's and whose tick is already set. The family's
  list still appears in *Playlists* when the sheet closes.
- **Nothing is lost on a refusal**: the sheet stays, the row un-ticks, and the
  refusal is said at the foot in `--tone-bad` (§5).
- An empty family: `No lists yet. Name one and this track starts it.` with the
  field already open.

**The picker at the desk** is the same list as a `Modal` (`--z-modal`, the top
layer — a menu cannot nest a second decision, `docs/ui/chrome.md` §The ladder),
28em wide, centred, the rows 44px, the foot `＋ New list…` at the left and `Done`
at the right:

```
            ┌──────────────────────────────┐
            │ Add “Bell Buoy” to…          │
            │ ✓  Night Ferry               │
            │    alice · 9 tracks · on it  │
            │    Sunday                    │
            │    alice · 4 tracks · 15 min │
            │ ＋  New list…                 │
            │                    Done      │
            └──────────────────────────────┘
```

**3.8b The library sheet** (`＋ Add tracks` on a list; a takeover, `--z-modal`)

```
┌────────────────────────────────────────┐
│ Add tracks to “Night Ferry”       ✕    │
│ ┌────────────────────────────────────┐ │
│ │ ⌕  Find a track                     │ │
│ └────────────────────────────────────┘ │
│ Night Ferry                            │ group line .8em muted
│ ☐  Windward                    0:02    │ 44px rows, a box at the left
│ ☑  Slack Tide                  0:02    │ (already on the list: ticked,
│ ☐  Bell Buoy                   0:02    │  and it cannot be unticked here —
│ ARTPOP                                 │  taking it off is the list's row
│ ☐  Venus                       0:02    │  menu, where the ✕ means something)
│ ────────────────────────────────────── │
│ [Cancel]              Add 2 tracks     │ the count is the press's own word;
└────────────────────────────────────────┘  nothing ticked: “Pick something”
```

- One write on *Add*: the list's `tracks` with the chosen ones appended in the
  library's order. The sheet closes on success; the page's rows grow.
- This sheet is the **one L** in §7: it needs the same shelf the page already
  holds, a search field, and a selection model. It can ship after everything
  else; until it does, §3.6's empty state names the other way in.

### 3.9 The bar (both sizes; the house's, kept)

> **The panel is retired** (the owner, 2026-12-03: `apps/rilti/Bar.svelte`:2-12,
> `apps/rilti/Index.svelte`:1347-1349). The bar is one row and **does not expand**,
> so everything this section used to design below the collapsed strip — the open
> panel, its body, the desk's two columns — is *history*: what was built on
> 2026-12-02 and taken off the page the day after. What the tail *was* is still
> state: `@stores/queue`'s `after` (`queue.js`:217-249), counted in the bar's
> place and drawn nowhere else.
>
> **§12 supersedes this section's *one record* rule** (and every `1 of 6` drawn on
> the second line below): the bar names the channel the clock and the transport
> belong to, and says the other channel on its faint line — so a picture over the
> music wears the *song's* name and the picture's phrase, never the reverse.

**One row** — the sleeve and its words as one press, the two numbers riding the
peaks' band, the door and the transport (`ScreenRow.svelte`'s `bar` shape):

```
 390 ──────────────────────────────────────────
│▒▒▒▒ the track's own progress (2px, grabbable) ▒▒▒│
│ ┌────┐ Sour Candy                   0:08/2:38  ▭ │  the sleeve/the words open
│ │    │ Chromatica · Lady Gaga        1 of 6      │  the album's own page;
│ └────┘ ⏮  ⏸  ⏭                                │  ▭ = the screen door
```

- **The clock is bigger.** `.at` goes from 0.78em to **0.86em**, its `.clock`
  to 1.14em *of that* (**16.7px** — the second-loudest word in the bar after the
  title) in `--text-bright`, and `.place` stays 0.9em of `.at` (**13.6px**) in
  muted ink. A number you check is bright; a number you glance at is faint. This
  is F15, and it keeps the lane's `.at .clock` / `.at .place` hooks.
- **`1 of 6` becomes `1 of 6 + 2`** when two tracks wait in the queue's `after`
  (and only then: `waiting_of` → the bar's `place`, `Bar.svelte`:249-255).
- **The name is the record's own tag, and the faint line is its `album ·
  artist`.** The box names a record by its *file name* (`07 Take My Pain
  Away.flac`) and a playlist's items by no title at all; the bar asks the hand's
  queue **by id** (`@stores/bar::on_bar_of`) and says the page's tag (*Take My
  Pain Away*) and the record's own two words (*Burnout · The Pretty Reckless*) —
  never the list's name and its author (`Favorites · rubend`). The box's raw
  name is the fallback **only** for a record this page cannot name. **The place
  is drawn once**, in `.at .place`: the faint line does not repeat it.
- **The corner door is `@comps/ScreenDoor`'s, and the bar carries the same one**
  while it is up: the bar's acts lead with the screen glyph (`ScreenRow.svelte`'s
  `.attach`:162-173) and its word is `cue_read.js::attach_row`'s (`Attach to
  <name>` / `Detach from <name>` / `<n> screens`); the corner is drawn on the page
  always and stood down while the bar is up (`Index.svelte`:1361 — `quiet={on_air}`),
  and the bar's press with more than one screen hands the question back to it
  (`ScreenDoor.svelte`'s `ask`). One door, one home — and **no pencil for a device
  id**: the words are the fold's, never a `▭ <id>`.

**The panel that grew upward is retired** (the owner, 2026-12-03: *the panel the
bar used to open into was retired* — `Bar.svelte`:2-12). The body's rules went
with it: there is no `What's on` list, no `After this` tail and no second
surface; the bar's one row is the whole of it, and the tail it counted is
`@stores/queue`'s `after` (`queue.js`:217-249) read as the place's `+ n`
(`Bar.svelte`:249-255). §11.1–§11.5's face and numbers and §12.7's body are the
record of what was built on 2026-12-02, not states this page has.


### 3.10 The two overlays' *shapes* are the difference

A menu, a sheet, a takeover and a page are four levels of the house's ladder and
the design uses them for four different jobs, not four skins of one job:

| surface | level | why it is that shape |
|---|---|---|
| the `⋯` menu (desk) | `--z-menu` | anchored at the press; a row's verbs |
| the `⋯` sheet (hand) | `--z-sheet` | the thumb's own half of the glass; `Menu.svelte`'s second pose |
| the picker / the library sheet | `--z-modal` (top layer) | it holds a second decision, and a menu cannot nest one (the ladder's own argument) |
| a page (album, artist, list) | the island | a place, with a chip back to the place it came from |

---

## 4. The objects and their actions

One table per object: **what you can do to it**, **from where**, and **what it
says**. `[box]` marks a press that needs the box; `[later]` marks a press whose
store does not exist yet and which is therefore **not drawn** (the house's rule:
a control that cannot act is not quiet, it is broken).

### 4.1 Album

| action | from | says |
|---|---|---|
| play it through | the rail card, the album card's ▶, the album page's `▶ Play` | the album becomes the queue, track 1; the bar appears |
| play from a track | a track row | starts the album *there* (`3 of 9`) |
| add the whole album to a list | the album page's `＋ Add to a list`; the rail row's `⋯` | the picker, `Add 9 tracks from “Night Ferry” to…` |
| go to the album | a rail row's `⋯`; a list row's `⋯`; a search result | its page (a rail row's own press plays, so opening the album from the rail is the `⋯`'s job) |
| go to the artist | the album page's back chip `‹ Lady Gaga` | the artist's page |
| make a list from it | the album card's `＋ list` (kept — the lane's `.keep`) | a new list named after the album, and you land in *Playlists* (today's behaviour, kept whole) |
| keep it on this phone | — | `[later]` (slice 5, `docs/rilti.md` §4) — the row appears in the album page's verbs only when the pin store answers; the words are `Keep on this phone` / `Kept · 34 min on this phone` |

### 4.2 Artist

| action | from | says |
|---|---|---|
| open their albums | the artist card (sleeve or name) | their page |
| play one of their albums | that album's card ▶ | as 4.1 |
| nothing else | — | an artist has no verb of its own: no play-all (a queue is one album or one list, `@stores/queue`), no add-all (a list of everything by one artist is a list, made from an album) |

### 4.3 Track

| action | from | says |
|---|---|---|
| play from here | the row | the album at that track |
| play next | the row's `⋯` | puts it after the one on the bar; the bar's place says `+ 1` |
| add it to a list | the row's `⋯` → the picker | `Add “Bell Buoy” to…` |
| go to the album | the row's `⋯` when you are not on its page | its album's page |
| take it off a list | a list row's `⋯` | it leaves that list only (`Take it off`) |
| move it in a list | a list row's `⋯` (or hover at the desk) | `Move up` / `Move down`, disabled at the ends |
| keep it on this phone | — | `[later]`, slice 5 |
| everything else (share, send to the phone) | — | **not designed**: a link needs an address (F19) and a cast is the shell's door (§3.9), not a row's verb |

### 4.4 Playlist

| action | from | says |
|---|---|---|
| open it | the row's sleeve | its page |
| play it | the row's ▶, the page's `▶ Play` | the list plays, `playlist:<id>` on the bar (unchanged) |
| play from a track | a track row on the page | the list at that track |
| make an empty one | `＋ New list` in the tab's head; *New list…* in the picker | `Name this list` |
| rename it | the page's h1; the row's `⋯` → *Rename…* | a name field; `Enter` saves |
| add tracks | the page's `＋ Add tracks` (the library sheet); any track's `⋯` | `Add 3 tracks`, `Add “Bell Buoy” to…` |
| reorder | a row's `⋯` (and hover at the desk) | `Move up` / `Move down` |
| delete it | the page's `⋯` → *Delete list…* | `Delete “Night Ferry”? It's a family list — everyone loses it.` then `Deleted “Night Ferry”. Undo` |
| who made it, how long | the row and the page | `alice · 9 tracks · 34 min` |

### 4.5 A queue item (the tail, and *After this*)

| action | from | says |
|---|---|---|
| play it | the queue's own order — the bar's ⏭ (`@stores/queue`'s `step`) | the queue moves there (`begin_at`) |
| drop it | **nowhere**: the panel's ✕ was the only press | `@stores/queue::after_dropped` is still the store's (`queue.js`:230-241), and no surface presses it |
| the album's own end | — | the queue ends there; the bar has nothing left to step to |

**The tail is a count, not a list** (2026-12-03, §3.9): `@stores/queue` keeps `after` and `after_dropped` (`queue.js`:217-241) and the panel that drew their rows is retired — the one surface that still counts them is the bar's place (`+ n`, `Bar.svelte`:249-255).

### 4.6 The bar (the surface's own acts)

| action | says |
|---|---|
| the album's page | the sleeve or the words — `Go to the album` / `Go to the list`, the page's `bar_open` (`Bar.svelte`:514-523, `Index.svelte`:619-628); a lone record and a film stay a `span` |
| play / pause | ⏸ / ▶ — `bar_press` → the room's `bar_toggle` (`Bar.svelte`:344-359), and nothing at a screen that went quiet (`live`) |
| previous / next | ⏮ / ⏭ — `bar_prev`/`bar_skip` at a screen, the queue's own `step` for this hand's (`Bar.svelte`:361-368); a film's ends are `Back 10 seconds`/`Forward 10 seconds` (`:621-622`) |
| seek | **one press, two roads**: the band's hairline and the wave are the same handler (`Bar.svelte`:565-586) → `bar_seek` → `press_act`'s `seek` — this hand's element while the bar is the palm's, **an act at the screen while it is the screen's** |
| attach / let go | the screen glyph first in the acts (`ScreenRow.svelte`:162-173), its word the fold's: `Attach to <name>` / `Detach from <name>`, and `<n> screens` for a question (`cue_read.js::attach_row`:717-747) |
| the presentation | `✕` = a `dismiss`, drawn only where the fold says one can act (`ScreenRow.svelte`:217-227; `Bar.svelte`'s `take_down`:370-378) |
| the sound stopped | the faint line: `The sound stopped — the box isn't answering.` (▶ retries it, `resume` — `Bar.svelte`:589-593) |
| the panel, its `What's on` and its `After this` | **gone** (2026-12-03, §3.9): the bar does not expand, and the tail is the place's `+ n` |

**Nothing the bar writes is a verb.** Attaching is a claim (`hand.js::attach`:667-700), not a cue: `attach` is no word on the wire, the hand attaches on a `load` and on a `play` that named a record (`hand.js`:634-635), `stop` is the only detach (`:636-638`), and a `present` never attaches at all. The two presses that end a screen's bed — `stop` and `release`, the same groups written twice (`cue_acts.js`:249-251) — are the room's own rows, not the bar's (`ScreensPanel.svelte`'s `Stop`:788 and `Release to its home`:565-568).

---

## 5. The copy

The house writes sentences (`docs/ui/chrome.md`: the bar says *Let go*, the card
says *you skip it after 12 s*). Lowercase is the **box's** voice for a reason
and the **screen's** voice for a sentence: the ranker's clauses stay exactly as
`rank.rs` sends them (§9 holds the DOM to them); everything the screen says is a
sentence with a capital and a full stop.

### 5.1 The new controls

| where | the words | note |
|---|---|---|
| the rail row's `⋯` | `More about “ART POP”` | `aria-label` + `title`; the mark is `MORE` |
| the track row's `⋯` | `More for “Bell Buoy”` | ditto |
| the list row's `⋯` | `More for “Night Ferry”` | ditto |
| the album page's verbs | `Play` · `Add to a list` | the marks are `PLAY` and `PLUS` |
| the list page's verbs | `Play` · `Add tracks` · `More for “Night Ferry”` | |
| the header's new-list press | `New list` | a `＋`, `aria-label="New list"` |
| the new list's field | placeholder `Name this list`; hint `Enter to make it` | |
| the search field | placeholder `Find an album, an artist, a track`; the clear press `Clear the search` | |
| the kind switch | `Artists 2` · `Albums 10` · `Tracks 44` | the count is a fact, not a badge |
| a picker's head | `Add “Bell Buoy” to…` / `Add 9 tracks from “Night Ferry” to…` | |
| a picker's row, already on | `on it` | under the facts, 0.8em muted |
| a picker's foot | `New list…` · `Done` | |
| the library sheet's head | `Add tracks to “Night Ferry”` | |
| the library sheet's press | `Add 1 track` / `Add 3 tracks`; nothing picked: `Pick something` | the count is the press's own word |
| the confirm | `Delete “Night Ferry”?` / `It's a family list — everyone loses it.` / `Keep it` · `Delete` | not `Yes`/`No`: two words that mean the thing |
| the undo line | `Deleted “Night Ferry”. Undo` | 8 s, then gone; the undo is a create at the same id with a newer `at` |
| the menu's `Play next` with nothing on | `Nothing is on this phone. Play the album to start from here.` | disabled, with that `title` |
| the menu's `Play next` over an attached screen | `The music is on the screen — let go to queue here.` | disabled, with that `title` — the gate is `!$attached$`, playing or not (`Menu.svelte`:147) |
| the rail row's facts | `Lady Gaga · 5 tracks · 21 min` | the count and the length: F2 |
| the album page's facts | `Lady Gaga · 9 tracks · 34 min` | |
| the artist page's facts | `8 albums · 44 tracks · 5 h 12 min` | |
| the list page's facts | `alice · 9 tracks · 34 min` | |
| the places' counts | the artists and lists the app holds | `Play` has none |
| the desk's lists door | `all 3 lists ›` | the count is the fact; the arrow is `CHEVRON`, turned |

### 5.2 The empty and cold states

| screen | the words |
|---|---|
| Play, nothing played yet | the lede (kept): `Nothing played yet — so these come from the shape of your library.` |
| Play, *Lately*, nothing played | `Nothing played yet — as you listen, this fills with what you played.` |
| Play, one in *Lately* | `One so far.` (beside the sleeve) |
| Play, the ranker refused | `The box didn't answer with a pick.` + `Try again` (kept) |
| Play, no offers at all | `No pick right now.` (kept — it is the box's silence, not the library's) |
| the library is empty (any place) | `The library has no music in it yet.` + `Open kurji` (a door, `app_href`) |
| the library has rows but no albums | `Nothing tagged as an album yet. Untagged music is a later slice.` |
| Artists, a search with no match | `Nothing matches “born”.` + `Clear the search` |
| Playlists, no lists | `No lists yet.` / `A list can start from an album's ＋, from any track's ⋯ — or right here.` / `＋ New list` |
| a list, no tracks | `Nothing here yet.` / `Press ＋ Add tracks, or open any album and press ＋ on a track.` |
| the desk's *Your lists*, no lists | `No lists yet.` / `Make one ›` (which presses the *Playlists* lens) |

### 5.3 The refusals, and the states in flight

| moment | the words | where |
|---|---|---|
| the shelf read in flight | `Reading the library…` (kept) + the level's shape drawn as three quiet plates | the body |
| the shelf refused | `The box didn't answer — <reason>.` + `Try again` | the body, `--tone-bad` |
| a partial shelf | `This isn't the whole library: <said>.` (kept, one line) | the Play and Artists bodies |
| the playlists refused | `<reason>.` + `Try again` (kept: `$lists.said`) | the Playlists body |
| a list write refused | `The box didn't take that — <reason>. Try again.` | in the surface where the press was (the picker's foot, the page's head) |
| a play fact lost | **nothing** (best effort by design; the music never stops for it) | — |
| the sound stopped | `The sound stopped — the box isn't answering.` + ▶ retries | the bar's faint line, `--tone-bad` |
| the queue's end | no sentence: `Then it ends` already said it, and the bar going *is* the end (the lane's `through`) | — |
| a screen that hears nothing | the room's own words (`quiet`/`landing`, `cue.js`) — untouched | the bar |

---

## 6. The states, per screen

**What the thumb hits** is the same everywhere: every press is **44px** in its
short dimension (2.6em at 390, 2.4em at 1600), the bar's five acts are 44px
(today's are ~44.7 at the desk and ~58 at the phone — they already pass), and a
row's `⋯` is 44×44 **not** overlapping its row's play press (the lane clicks at
an element's centre, §9).

| screen | loading | nothing here | nothing played yet (cold) | the box didn't answer | one | many |
|---|---|---|---|---|---|---|
| **Play** | three quiet plates at the lead's and rows' boxes, the lede says *Reading the library…* | the empty-library sentence + the kurji door | the cold lede + the rail (the ranker's shape picks) + *Lately*'s own empty line | `The box didn't answer with a pick.` + `Try again`; the rail absent, never empty | the lead card + no rows; *Lately*: one sleeve, `One so far.` | 5 picks (lead + 4); *Lately* 8, scrolls horizontally at 390 |
| **Artists (root)** | 4 plate boxes at the cards' places | `The library has no music in it yet.` + `Open kurji` | indifferent (no history is read here) | the refusal + `Try again` | one artist card, and the grid stays 2-up (a lone card does not stretch) | 2-up at 390, 3-up ≥42rem, 4-up ≥64rem |
| **Artists (search)** | — (it filters what is held) | `Nothing matches “x”.` + `Clear the search` | — | — | one match, the groups with one line each | the groups scroll; the field stays at the head |
| **an artist** | the header + plates | n/a (a card exists only with albums) | — | the refusal + `Try again` | the header + one card (no stretch) | 2-up / 3 / 4; the dead half is the page's own end (F1's desk case is `Play`'s, not here) |
| **an album** | the header, a sleeve box, plates for the rows | n/a | — | the refusal + `Try again` | a one-track album: one row, no "and more" | 9 rows: the page scrolls a little at 390 (≈736px of page in 728) |
| **Playlists** | plates at the rows | `No lists yet.` + the three ways + `＋ New list` | — | the refusal + `Try again` | one row | 2 columns at the desk; rows scroll |
| **a list** | the head + plates | `Nothing here yet.` + both ways in | — | the refusal + `Try again` | one row | 9 rows + the sheet's 44 rows |
| **the picker** | the rows are already held (no ask) | `No lists yet. Name one and this track starts it.` | — | `The box didn't take that — <why>.` at the foot | one list | the sheet scrolls; the *New list…* row is the last, always reachable |

**One more state the design deliberately has**: the **partial library** is said
once, in the body, in muted ink with the reason (`said`), on Play and Artists —
never as a badge and never as a colour (green is quiet, red is the only loud
colour, `docs/ui/plan.md` §rules).

---

## 7. The ranked change list

**Size** is the implementer's: **S** ≤ half a day, **M** ≤ two days, **L** more.
**Box** says whether a `slepau` crate changes. The rank is *toy-feeling removed
per unit of work*, not importance in the abstract.

| # | change | fixes | size | box | lane | why here |
|---|---|---|---|---|---|---|
| **C1** | **The rail's identity**: every row carries `artist · N tracks · length`; the sleeve 3.25em; the name 1.02em/700 over a 0.92em *reading-ink* reason (0.95em on the lead); the `▶` mark on every row's sleeve | F2, F3 (half), F4 (half) | S | — | shots only | the app's one opinion gets believable for the cheapest possible work |
| **C2** | **The `⋯` and its menu** on every rail row, track row and list row — one component, two poses | F4, F7 | S | — | shots (a new button on rows) | every verb gets its first home; nothing can be added later without it |
| **C3** | **Add a track (or an album) to a list** — the picker, one `Change` with the tracks appended | F8, the owner's #2 | S | — | shots | the first of the owner's two named gaps |
| **C4** | **A named, empty list** — `＋ New list` in the tab, *New list…* in the picker, the empty page's state | F9, the owner's #1 | S | — | shots | the second named gap, and it is one field and one `Change` |
| **C5** | **The album page**: sleeve, facts, `▶ Play`, `＋ Add to a list`, then the records | F6 | S | — | no assertion changes (`.songs`, `header h1/p/back` kept) | the plainest screen becomes the best one |
| **C6** | **The corner door joins the bar**: the pill only while the bar is not on screen | F14, F20 | S | — | none | one press, one home; the owner's own condition ("when rilti doesn't have its player out") |
| **C7** | **The panel says what is after the album**: `What's on`, `After this`, *Then it ends.* | F5 | S | — | none (`through` untouched) | the question a listening person actually has |
| **C8** | **The reasons carry when**: `you finished it last night`, `you skipped it after 12 s, last night`, `you heard it this morning` — the ranker has `at` and `now` | F3 | S | **yes** (`rank.rs` + its tests) | `next` still holds (lowercase, complete, the DOM verbatim) | the one box change that is worth its own crate build |
| **C9** | ***Lately*** on the Play tab: the last 8 albums from `GET /rilti/history`, resolved to shelf albums by their `(artist, album)` pair | F1, and the log's missing surface | M | — | shots (a new strip) | fills the dead half with a fact and gives the log its only surface |
| **C10** | **The desk's Play tab, two columns**: the rail 40em \| *Lately* + *Your lists* 24em | F18, F1 (desk) | M | — | shots | the desk stops being a phone screenshot in a big window |
| **C11** | **Lists become places**: rows in the tab, a page per list with Rename/Delete/Add tracks, no arrows in rows | F10, F11 | M | — | **patch, §9** | the biggest "toy" screen in the app; the one change that dares the lane |
| **C12** | **Play next / After this**: `@stores/queue`'s `after` (items, not an album), `track_of`/`next`/`place_of` read it, the panel drops a row with ✕ | F5's second half | M | — | none (the walk never adds one, so `through` still ends) | "up next" is what a music app is; the shared store is the cost |
| **C13** | **The library's search + kind switch** (`search.js`, pure; `all-albums` / `all-tracks`) | F12 | M | — | none (the walk never types or switches) | with 10 albums it is a courtesy; with 100 it is the screen |
| **C14** | **The places row**: marks, counts, a plate instead of an underline | F13 | S | — | none (`.tabs .lens` texts and order kept) | the cheapest "not a web nav" there is (the bottom bar is refused, §10 Q1) |
| **C15** | **The states get shapes**: loading as the level's own plates, empty as a sentence **and** the next step, refusal red + `Try again`, partial in one muted line | F17 | S | — | none | waiting/broken/empty stop looking identical |
| **C16** | **The thumb floor**: `.keep` 25.7 → 44px, the back chip 24 → 44px, the card's ▶ 2.75em, the row's `⋯` 44 | F21 | S | — | shots only | cheap, and it is the difference between a demo and a tool |
| **C17** | **The reason is heard**: no `aria-label` swallowing the card's text; the card's label = `Play “X”, by Y, Z tracks. <the reason>`; the bar's title line `aria-live="polite"` | F16 | S | — | none | the same hierarchy, said twice |
| **C18** | **The sound's failure line** in the bar | the missing "box is down" state | S | — | none | silence is not an answer |
| **C19** | **The library sheet** (`＋ Add tracks` complete: search + ticks + one write) | F8's long tail | L | — | none | the one L; it can land last and the empty state names the way in until it does |
| **C20** | **Rilti as the shell's search source** (registry + a door) | F12's second half | M | **yes** | none | ⌘K finding music is the house's promise; a later slice |
| **C21** | **Download / keep on this phone** (the pin store, an album's and a track's verb, the state's words) | the absent §4 slice | L | **yes** (app) | none | a whole slice (`docs/rilti.md` §5, slice 5) and a near-irreversible cost: the owner's Q3 |
| **C22** | **A *Top songs* block on an artist page**, from the history | F18's artist case (optional) | M | — | none | nice, not needed; a small library's artist page is short and that is honest |

### The 20% that matters

**C1–C7, C14–C17** — eleven S-sized changes with **no box** and **no lane
break** — plus **C8**, one file in `slepau/rilti`. Together they close
**fourteen of §1's twenty-one findings** and every one of the owner's named gaps
but search and the memory of what was played. Two to three days.

The second tier is one decision each: **C9/C10** (the Play tab becomes a page at
both sizes), **C11** (the lists become places, and the lane is patched), **C12**
(the queue can hold something after the album). These are the "grown-up layer".

**C13, C19, C20, C21, C22** are the long tail, in that order.

**§11.6 is the second pass, and it comes first now.** Eight changes — seven of
them S — ranked by how much better a screen *looks* per unit of cost, because
the redesign is built (`C1–C19` landed) and the owner's verdict on the pictures
is the one open defect. None of §11.6's eight is in the table above; three of
them correct drawings in it.

---

## 8. What I deliberately did not design

- **Download / keep on this phone** — slice 5's pin store does not exist
  (`docs/rilti.md` §4). The verb has a named seat (§4.1, §4.3) and the state's
  words, and **no control is drawn** until the store answers: a control that
  cannot act is broken, not quiet.
- **A history screen** — the log is a strip (*Lately*) and the ranker's input.
  A screen of one's own listening is a place to feel bad about one's taste; the
  strip is the fact without the ledger.
- **Favourites / a liked button** — a new fact shape and a new fold on the box,
  and the owner has not asked; the ranker's terms are already tuned.
- **Autoplay / an endless refill** — `docs/rilti.md` §5 pins *it stops at the
  album's end* and the lane's `through` is that decision written as a test.
  Changing it is the owner's, not a designer's.
- **Drag and drop reorder** — a trap on touch (long-press vs scroll), and a
  keyboard's worse. The `⋯`'s two rows and the desk's hover arrows are the same
  act with an undoable step.
- **Addresses / deep links / browser Back inside the drill** — the shell owns
  URLs (F19); a level is not an address. If the owner wants `rilti/album/<key>`
  it is a shell decision, and this document does not fake one.
- **Sending a track to a screen from a row** — the cast is the room's door
  (`@stores/screen_door`, the bar, the corner pill); a second door on a row
  would be a second claim on one screen.
- **A share sheet / a copyable link** — no address exists to share.
- **The shell's ⌘K source** — C20, a slice of its own (registry + a door).
- **All music / untagged rows** — the shelf drops them (`shelf.rs`); showing
  them is a box slice, not a screen.
- **A darkroom for rilti** (`dark: true`, kurji's pose) — a hue and legibility
  decision for the owner; this design is ground-agnostic by construction (every
  colour is a token).
- **Lyrics, volume, an equaliser, crossfade, gapless** — none of them is what is
  wrong with the app, and each is a slice.
- **A second player, a mini-player inside a list, a floating queue** — the
  house has one bar and one element; this document adds none.
- **Tag editing** — kurji's job, and `docs/rilti.md` §5 refuses it here.
- **Multi-select** — the library sheet is a multi-select for one purpose (adding
  tracks); a generic selection mode is a desktop file manager's idiom in a music
  app.
- **The pixel values** — every colour token, every radius, every shadow: the
  implementer draws it in the house's system (`water.css`, `docs/ui/plan.md`).
  This document names sizes and order, not pixels.

---

## 9. The lane's cost

`web/e2e/pixels/rilti.mjs` is the acceptance test. It clicks **at an element's
own centre** (`cdp.mjs::click_expr` — a real hit-tested click), reads the DOM by
class, and holds the DOM's words to the box's own answers. Below: every
checkpoint, what this design does to it, and — where something breaks — the
patch, named.

### Unchanged (the hooks are the same object with the same name)

| checkpoint | what it holds | what changes |
|---|---|---|
| `artists` | `data-level="artists"`, the tab strip's three texts and order, `h1` *Artists* with no `.back`, one artist card with `by` = `2 albums`, no `.play`/`.foot` on it | the card's boxes and type (shots only). The root keeps `h1 = "Artists"` — **no rename**, see §10 Q4. |
| `albums` | two cards, `by` = the artist, `.count` exactly `N tracks`, `.play` with `aria-label="Play “X”"`, `.keep` present, `.foot` present, the sleeve's `.cover`/`img`/`.blank`, order | `.count` stays **only** the count (the length is the `.length` sibling — I keep `Drill.svelte`'s existing split); `.keep` grows to 44px (a shot, no assertion) |
| `tracks` | `header h1` = the album, `header p` = the facts, `.back` = the artist's name, `ol[data-album]`, one `<li>` per track with `.no` (text, no svg), `.title`, `.time`, and the row click playing from there | the sleeve and the verbs are **outside** `.songs` and outside the header's `h1/p/back`; the page's `p` gains `· 34 min` (not asserted) |
| `notch` | `header h1`, `header p`, `header .back` clear of the gear and below the serration; `.tabs` recorded | the places row stays under the lede at both sizes, so `.tabs` is still in the band and still clear |
| `cover`, `play`, `tap`, `playing`, `skip`, `background`, `next`, `stream`, `cast` | `.shelf li .open .cover`, the card's `.play`, `li.on`/`.mark`, the bar's `data-*`, `.now .what/.at/.acts`, the five `aria-label`s, `through`'s *the bar goes at the album's end* | none of them reads a selector this design removes. `through` holds because `after` is empty unless a hand adds something |

### Three small, named changes (do them with the build)

1. **`.now .at`'s size** 0.78em → 0.86em, its `.clock` 1em → 1.14em of that
   (16.7px), `.place` 0.9em of it unchanged. No assertion reads a font size; the
   `bar_holds` gap test still passes — `.at`'s left edge only moves left, and the
   words still end before it.
2. **`1 of 6 + 2`** — `place_of` is untouched; the bar composes the `+ n` only
   when `after.length > 0`. The walk never adds one, so `place` still reads
   `1 of 9`.
3. **`ScreenDoor`'s `bottom`** gains the places row's height (it is 0 at the
   desk): `Index.svelte` passes `bar_h + nav_h`. A prop, not a checkpoint.

### The one real break: `playlist` (C11)

The tab no longer draws tracks; a list is a page. **Four edits** (and one
`data-level` string no assertion reads) plus one new wait, all mechanical:

| the walk's line | today | after |
|---|---|---|
| the clean-slate delete loop | `list_of(name).querySelector(".drop")` | open the row's `⋯` (`list_of(name).querySelector(".head .more")`) → the menu's `.drop` → the confirm's `Delete` press |
| *tapping it plays it* | `list_of(name).querySelector(".head .open")` | **unchanged**: a list row's name and ▶ keep the `.head .open` play press (as today). The page opens from `.head .sleeve` |
| the tracks' order and the order after a reload | `.lists .tracks li .title` | the same selector on the page: `list_of(name).querySelector(".head .sleeve")`, then `page.wait_for(... level === "list")` (after the reload: `lens("Playlists")` → the row → the sleeve first) |
| the reorder | `.lists li:nth-child(1) button[aria-label="Move down"]` | the page's first row's `⋯` (`document.querySelector(".rilti .songs .more")`) and then the menu's `button[aria-label="Move down"]` — the menu is the phone's only path, so the walk takes it at both sizes |
| `data-level` | `playlists` | `list` on a page (`playlists` on the tab) |

If the owner would rather not touch the lane this round: **C11 can ship as a
restyle only** — the tracks stay in the tab, the arrows stay in the rows (their
look changes, not their place), the head gains a sleeve, a ▶ and a `⋯` for
*Rename…* / *Delete list…*, and the walk is untouched. That is the fallback: it
fixes the list's head (F11) and leaves F10's twenty-seven controls standing.

### What the walk will see that it did not before (shots, not assertions)

The places row's marks and counts; the album page's sleeve and verbs; the rail's
facts line and its `⋯`; *Lately*; the picker and the sheet when a checkpoint
happens to leave one open (none does); the bar's larger clock. **No checkpoint
asserts a picture**, so a shot changing is not a lane failure — but the owner
will read the new pictures, and that is the point of the lane.

### As built (slice two, 2026-11-30): the patch, verbatim

C11 landed as **the page**, not the fallback. The walk's `list_of`
(`.lists > li` + `.head .name`), its `.head .open` play press and its
`lens("Playlists")` are **unchanged**; what moved is the records (one level
down, into the page's `ol.songs`), the reorder (into the row's `⋯`), the delete
(the confirm's), and `data-level` (`list` on the page). Six hunks; the unified
diff below is exact against `3d6149c0` and `git apply` takes it from the
repository root. The lane file was **not** edited by this slice.

```diff
diff --git a/web/e2e/pixels/rilti.mjs b/web/e2e/pixels/rilti.mjs
--- a/web/e2e/pixels/rilti.mjs
+++ b/web/e2e/pixels/rilti.mjs
@@ -888,10 +888,10 @@
 	}
 })()`
 
-/** A list's track titles, in the order the tab draws them. */
-const LIST_TRACKS = (name) => `(() => {
-	const li = ${list_of(name)}
-	return li ? [...li.querySelectorAll(".tracks li .title")].map((t) => (t.textContent || "").trim()) : null
+/** A list's track titles, in the order its page draws them (C11: the records
+ *  are the page's, in the album page's own `ol.songs` grammar). */
+const LIST_TRACKS = () => `(() => {
+	return [...document.querySelectorAll(".rilti .songs > li .title")].map((t) => (t.textContent || "").trim())
 })()`
 
 /**
@@ -4211,15 +4211,23 @@
 	// ── playlist ──────────────────────────────────────────────────────
 	try {
 		// A clean slate, made through the app: a list this walk made on an
-		// earlier size (or an earlier kept run) is deleted on its own ✕ — the
-		// tombstone door — so each size's list is made from the album and its
-		// tracks are the album's, in the album's order.
+		// earlier size (or an earlier kept run) is deleted through its row's
+		// ⋯ → *Delete list…* → the confirm's *Delete* (C11: a family list is not
+		// thrown away by one press beside its play press, `docs/ui/rilti.md`
+		// §5.1) — so each size's list is made from the album and its tracks are
+		// the album's, in the album's order.
 		let lists = (await json_at(base, token, "/rilti/playlists"))?.playlists ?? []
 		for (const list of lists.filter((l) => l.name === night.title)) {
 			await page.click_expr(lens("Playlists"))
 			const row = await page.eval(`!!${list_of(night.title)}`)
 			if (!row) continue
-			await page.click_expr(`${list_of(night.title)}.querySelector(".drop")`)
+			await page.click_expr(`${list_of(night.title)}.querySelector(".head .more")`)
+			await wait_for(page, `!!document.querySelector(".surface .drop")`, "the row's menu")
+			await page.click_expr(`document.querySelector(".surface .drop")`)
+			await wait_for(page, `!!document.querySelector(".modal")`, "the delete's confirm")
+			await page.click_expr(
+				`[...document.querySelectorAll(".modal button")].find((b) => (b.textContent || "").trim() === "Delete")`
+			)
 			lists = await wait_lists(
 				`the “${night.title}” list to be gone`,
 				(ls) => !ls.some((l) => l.id === list.id)
@@ -4250,24 +4258,38 @@
 		// to draw after its own read lands, so the expression tolerates its absence
 		// (`?.`) and the wait is what decides. A `TypeError` here would fail the
 		// checkpoint on a frame, with none of the page's own words in the report.
+		// **A list's records are its page's** (C11): the row's sleeve opens it,
+		// and the page draws the records in the album page's own `ol.songs`.
+		await page.click_expr(`${list_of(night.title)}.querySelector(".head .sleeve")`)
 		await wait_for(
 			page,
-			`JSON.stringify([...(${list_of(night.title)}?.querySelectorAll(".tracks li .title") ?? [])].map((t) => t.textContent.trim())) === ` +
+			`(document.querySelector(".rilti")?.dataset.level || "") === "list"`,
+			"the list's page"
+		)
+		await wait_for(
+			page,
+			`JSON.stringify(${LIST_TRACKS()}) === ` +
 				JSON.stringify(JSON.stringify(night.tracks.map((t) => t.title))),
 			"the list's nine tracks in filename order"
 		)
-		const drawn = await page.eval(LIST_TRACKS(night.title))
+		const drawn = await page.eval(LIST_TRACKS())
 		add(
-			"playlist: the tab draws its tracks in filename order",
+			"playlist: the page draws its tracks in filename order",
 			JSON.stringify(drawn) === JSON.stringify(night.tracks.map((t) => t.title)),
-			`the tab draws ${JSON.stringify(drawn)}`
+			`the page draws ${JSON.stringify(drawn)}`
 		)
 
-		// A reorder, by the ↑↓ the tab offers: the first track down one place.
+		// A reorder, by the first row's ⋯ → *Move down* (C11: the arrows are not
+		// standing in the rows; the menu is the phone's only path, so the walk
+		// takes it at both sizes).
 		const moved = [want_ids[1], want_ids[0], ...want_ids.slice(2)]
-		await page.click_expr(
-			`${list_of(night.title)}.querySelector('.tracks li:nth-child(1) button[aria-label="Move down"]')`
+		await page.click_expr(`document.querySelector(".rilti .songs .more")`)
+		await wait_for(
+			page,
+			`!!document.querySelector('.surface .row[aria-label="Move down"]')`,
+			"the row's menu"
 		)
+		await page.click_expr(`document.querySelector('.surface .row[aria-label="Move down"]')`)
 		const reordered = await wait_lists(
 			"the reorder to land",
 			(ls) => JSON.stringify(ls.find((l) => l.id === list.id)?.tracks) === JSON.stringify(moved)
@@ -4281,8 +4303,14 @@
 		await wait_for(page, `!!document.querySelector(".rilti .tabs .lens")`, "the app after the reload")
 		await page.click_expr(lens("Playlists"))
 		await wait_for(page, `!!${list_of(night.title)}`, "the list after the reload")
+		await page.click_expr(`${list_of(night.title)}.querySelector(".head .sleeve")`)
+		await wait_for(
+			page,
+			`(document.querySelector(".rilti")?.dataset.level || "") === "list"`,
+			"the list's page after the reload"
+		)
 		await page.settle()
-		const after = await page.eval(LIST_TRACKS(night.title))
+		const after = await page.eval(LIST_TRACKS())
 		const want_titles = moved.map((id) => night.tracks.find((t) => t.id === id).title)
 		add(
 			"playlist: the reorder survives a reload",
@@ -4296,7 +4324,15 @@
 			`GET /rilti/playlists answers ${JSON.stringify(again.find((l) => l.id === list.id)?.tracks)}`
 		)
 
-		// A tap on the name plays it, in the order the hand left it.
+		// A tap on the name plays it, in the order the hand left it — the tab's
+		// row again, one level up through the page's own back chip (C11).
+		await page.click_expr(`document.querySelector(".rilti header .back")`)
+		await wait_for(
+			page,
+			`(document.querySelector(".rilti")?.dataset.level || "") === "playlists"`,
+			"the Playlists tab, one level up"
+		)
+		await wait_for(page, `!!${list_of(night.title)}`, "the list's row again")
 		await page.click_expr(`${list_of(night.title)}.querySelector(".head .open")`)
 		await wait_for(
 			page,
```

**What the patched walk still reads, on the same object with the same name**:
`list_of`'s `.rilti .lists > li` and `.head .name`; the row's `.head .open`
play press; `.head .more` (opened here instead of the old `.drop`); the tab's
`lens("Playlists")`; the bar's `.now[data-*]`; the fold's own
`GET /rilti/playlists`.

**As built, three deviations from §3.5–§3.6, each deliberate:**

1. **Lately draws nothing at all when the log is empty** (not §5.2's
   `Nothing played yet — as you listen, this fills with what you played.`).
   The slice's rule; the cold lede above the rail already says where a thin
   history's offers came from, and a section that says *nothing yet* is a
   caption on an absence.
2. **`＋ Add tracks` opens the library sheet without C19's search field**.
   The sheet is C19 and can land last; what cannot stay is a press that cannot
   act (§8) or an empty-state sentence that names a press which does nothing.
   So the sheet lists the shelf the page already holds, ticks what is already
   on the list (and cannot untick it — `§3.8b`), and writes one `Change`; the
   search and the per-track filter are C19's.
3. **The page's records are `ol.songs`** — the album page's own grammar —
   so the lane's new read is `.rilti .songs > li .title` and a row's `⋯` is
   `.rilti .songs .more`; the row says the album it came from where the album
   page says the length.

### As built (slice three, 2026-11-30): C12, C13, C19's search — no patch

The last functional slice. **The lane file is untouched and needs no edits**:
nothing it clicks, types or reads moved, and two of the three changes are only
drawn when a hand does something the walk never does.

- **C12 — `Play next` / *After this*.** The walk never presses *Play next* and
  adds nothing to the tail, so `after` is empty in every queue it opens and
  **nothing appends to it by itself** — that is the store's rule, not the
  walk's restraint (`@stores/queue::queue_after` is only reached from the
  menu's row, and `queue.test.js`'s *an album with nothing after it still ends
  where it ends* is the cell). `through` therefore still ends at the album's
  last record, `departure` still says `done`, the bar still goes, and
  `data-place` is the album's `1 of 9` for every checkpoint: the `+ n` is
  composed only while a tail waits (`waiting_of`), and `data-index`/
  `data-tracks` stay the album's while the queue stands in the tail
  (`Math.min(index, tracks.length - 1)`). `NOW`/`BAR_FIT` read the same
  `.now`, `.at` and `.place` objects. A run that *did* press the row would see
  the panel's *After this* rows with a ✕ and a place reading `9 of 9 + 1`;
  no checkpoint does, and that is the point.
- **C13 — the library's search + kind switch.** The walk never types (there is
  no `Input.insertText` or key event in `rilti.mjs`) and never presses a kind,
  so every artists' root it reaches is the artists kind: `data-level="artists"`,
  `header h1` *Artists*, no `.back`. The switch's words are `.kinds .kind`,
  **never** `.tabs .lens`, so `HEAD`'s `tabs` is still the three places; the
  `artists` checkpoint's `CARDS` are the same artist cards' markup
  (`.shelf li .name/.by`, no `.play`, no `.foot`). While a query holds words
  the switch goes and the shelf is the matches — a state no checkpoint enters.
  The root's lede is now the library's own fact (*The library — 1 artist,
  2 albums, 14 tracks.*, `drill.js::library_said`), which `HEAD.lede` records
  as evidence and no checkpoint asserts; `notch` holds `header h1/p/back`, and
  the field and switch sit **below** the places row, outside the header block.
- **C19's search — the library sheet.** No checkpoint opens the sheet. The
  sheet's head, rows, ticks and one `Change` are unchanged; the field and the
  album groups are drawn only while it is open.

**Two deviations from §3.2's drawings, each deliberate:**

1. **The search field is under the places row at both sizes** — full column
   width on a hand, capped at `20em` and right-aligned at the desk — rather
   than in the desk masthead's band beside the h1. One DOM order serves both
   drawings, and the band's hooks (`header h1/p/back`) are the page's: a field
   inside the header would put a second control in the block the lane's `notch`
   checkpoint measures. (§11.6's **T6** keeps the field where it is and moves
   the *kinds* into the h1's line instead, which is the band the root can spare.)
2. **An album opened from the root's *Albums* list goes back to its artist**,
   not to the flat list — the drill's only level above an album is its artist's
   albums (§3.3), and a second way back would be a second place. The back chip
   is the one the lane's `tracks` checkpoint already reads.

### As built (the second re-audit, 2026-12-01): the lead card's `⋯`, and the rest

§3.1's drawing printed the `⋯` only on the rail's rows; the build draws it on
the **lead card** too, in the card's own corner. That is the design's own rule
(*the `⋯` is the only other press on a row*) applied to the tab's first row:
without it the lead album is the one offer with no way to a list and no way to
its page. The drawing above is corrected; nothing else in §3.1 moved.

The same re-audit's small corrections, all within their sections' own words:
§3.7's album subject is `“Night Ferry” · 9 tracks` (the artist is the rail's
line, not the menu's); §3.8b's *Add* appends the chosen records in **the
library's order**, not the order they were ticked; §3.5's lede is the family's
fact (`The family's lists — 3 lists, 27 tracks, 1 h 48 min.`, from the tab's
own fold); §3.6's desk arrows are drawn on hover/focus only; §5.2's *One so
far.* and §6's two library-sheet sentences are said; §5.1's `Play next`
sentence no longer calls a playing screen *nothing*. None of these moves a hook
the lane reads.

### The lane's own last state

Read against the patched walk, **every other checkpoint still passes**:
`RILTI_NAMED` measures the same hooks it always did (the new `.lately`,
`.lists .head .sleeve`, `.side` and `.yours` are simply not in its list —
shots, not assertions); `HEAD`, `NOTCH`, `CARDS`, `SONGS`, `TILE`, `NOW`,
`BAR_FIT`, `through`, `playing`, `skip`, `background`, `cover`, `notch` read
objects this slice did not move. A list's page is the only new screen, and the
walk reaches it by the sleeve the patch names.

---

## 10. The four calls I need the owner's word on

**Q1 — The tab strip: top (this design) or bottom (what every phone music app
does)?**
This document keeps the house's top grammar (`apps/kurji/Tabs.svelte`) and makes
it not-a-web-nav with marks, counts and a plate. The honest alternative is a
**bottom** bar, and I refused it with numbers: at 390 the bar is **116.5px** and
a bottom nav is 48px more, **165px = 19.5% of an 844 screen**, and the bar cannot
shrink without losing the five acts the lane presses. *If you want it:* the bar
must lose its second row first — the acts are one row, and the panel that would
have taken ⏮ and the rest is retired (`Bar.svelte`:2-12, §3.9) — which is a bar
decision and a lane change; then the nav can be 48px and the page keeps its
height. **Silence: top, as drawn.**

**Q2 — The lists become pages (C11), and the lane is patched?**
The spreadsheet is the worst screen in the app, and the fix is a page. It costs
the `playlist` checkpoint five mechanical edits (§9) that **you** run. The
fallback keeps the tracks in the tab (half the fix, zero lane edits). **Silence:
pages, patched.**

**Q3 — May the ranker's sentences change (C8)?**
*you finish this one* → *you finished it last night* is `rank.rs` and its
witnesses, and it is the app's one opinion — the thing you have tuned twice. It
also touches the walk's `next`, which compares the DOM's `why` to the box's
answer verbatim (the comparison survives: the words change on both sides). **The
new table** (the term → the sentence):

| term | today | proposed |
|---|---|---|
| a play that ran out | `you finish this one` | `you finished it last night` / `…yesterday` / `…in March` |
| a stop | `you stop it partway` | `you stopped it partway, last night` |
| a skip | `you skip it after 12 s` / `at 2:10` | `you skipped it after 12 s, last night` |
| affinity | `you've played them 12 times` | `you've played them 12 times this month` |
| the run | `you were just playing them` | `you were playing them an hour ago` |
| time of day | `you play it around this hour` | `you play it around this hour, most days` |
| returning | `nothing from them in a week` | `nothing from them in three weeks` |
| repetition | `you just heard this` / `you heard it today` | `you heard this last night` / `you heard it this morning` |
| a list | `it's on your Sunday list` | unchanged |
| the shape | `your library keeps 8 of their albums` | unchanged |
| the seed | `it's on now` / `it just played` | `it's on the bar` / `it just ended` |
| nothing | `you haven't played it yet` | unchanged |

**Silence: C8 ships as tabled.**

**Q4 — The names stay: `Play`, `Artists`, `Playlists`.**
I considered `Listen` / `Library` / `Lists` — *Artists* is narrower than what is
behind it now (artists, albums, tracks, search) — and refused it: the three
words are honest, two of them are already the objects' names, and the lane pins
all three strings. **Silence: keep the three words.**

---

## 11. The tuning, as designed (2026-12-02)

> **Status: design, for the owner's veto.** Three slices and two audits went by
> before anybody photographed the redesign. Tonight the pixel lane did —
> `round1` for the screens, `panel-246` for the bar's open panel, the first
> pictures of either — and the owner read them: *"those ritli screens need a lot
> of tuning to look good."* This section is that tuning, and the thing he asked
> for by name:
>
> > *"we removed the expanded player from ritli...? I would've liked to have gone
> > all in on it and implement a whole playlist player system, no expanded player
> > is ok but at the very least allow seeking and use the same pretty view that
> > the peaks /seeking allows for songs everywhere else but implemented with more
> > space and controls here."*
>
> **Retired, 2026-12-03: the panel.** The surface §11.1–§11.5 designs — the bar
> grown upward, and the `{#if open && own && queue_item}` body the list below
> reads — was built on 2026-12-02 and taken off the page the next day
> (`apps/rilti/Bar.svelte`:2-12; §3.9 says the same at the bar's own door). What
> survives on the glass is the **face** (the strip, on the bar's own band:
> `ScreenRow.svelte`'s `.foot`, `pose="strip"`) and §11.0's two rules; the
> list, the numbers and the desk's layout are the record of a surface this page
> no longer has.
>
> It reads against the two runs' own numbers
> (`.tmp/pixels/round1/rilti-albums/measurements.json` and
> `.tmp/pixels/panel-246/measurements.json`), the panel's own code
> (`Bar.svelte`'s `{#if open && own && queue_item}` body), the face's component
> (`@comps/Waveform` — **another hand is inside it tonight**, making the played
> ink advance smoothly and giving both poses in/out transitions; this design
> takes "smooth" as given and the wave's box as free to grow), and the lane's
> hooks (`web/e2e/pixels/rilti.mjs`).
>
> **The two poses are the two this document already uses**: the 390 hand (351 px
> of column, 17 px root) and the 1600 desk (1248 px of column, 19 px root).
> Every size below is in `em` off those roots, or in px where px is the truth (a
> target's box, a contrast ratio, the lane's measured number).
>
> **What this section supersedes, exactly**: §3.9 entire (the panel), §3.4's
> centred sleeve on a hand, §3.0's plate, §3.2's kind row, §3.5's `＋`, and §7's
> ranking as *the next thing to build* — §11.6 comes first, because it is
> cheaper and it is what the owner is looking at. Nothing else in this document
> moves; §10's four answers stand.

### 11.0 What the pictures say — the numbers behind "a lot of tuning"

**The panel** (`panel-246`: `panel-*`, `panel-seek-*`, `panel-dark-*`, both
sizes). Every number is the lane's, out of `measurements.json`:

| the fact | the number | where |
|---|---|---|
| the panel's height is a percentage, not a need | `max-height: min(78%, 44em)` → **658.3 px of 844** | `panel-390x844.png` |
| the list is cut, and cut twice | the queue's content is **421 px** in a **395 px** box, and *After this* abuts the cut | ditto |
| nothing says the cut is a cut | no scrollbar, no fade: row 9's box is 40.8 px tall at a 46.8 px pitch and the box ends through it | ditto |
| the face has the width and not the height | the wave's box is 390×63.7; the drawing is **276.1×54.4** — 6.4 % of the screen's height | ditto |
| the one number a seeker needs is the quietest ink on the surface | `.end` = **0.76em (12.92 px)** in `--text-muted` = **4.24:1** on `--background` | ditto |
| a record's row has no visible press | the row is a button whose only mark is the *on* row's meter | ditto |
| at the desk the rows are a ribbon | **825.9 px** wide: the title's cell is 710 px and the time sits **650 px** from the title | `panel-1600x1000.png` |
| a third of the panel is dead | *After this* is **422 px** wide and 430 px tall, holding one sentence | ditto |
| the head's transport is an island | the words end at x≈340, the acts begin at **1209** — 900 px of nothing between | ditto |
| **the seek works, and must keep working** | a press at 60 % put the element at 1.2 s of 2 s, the clip at 0.6 and the head at x 82.5; `Home` → 0, `ArrowRight` → 2 s (5 s, clamped) — at **both** sizes | `panel-seek-*`, `seek`/`keys` in `measurements.json` |

**Every other screen** (`round1`), the six the owner is looking at, each
measured rather than described:

- **the album card's foot collides with itself** (`albums-390x844.png`): the
  foot is 167.8 px wide and holds `count · length · ＋ list`; `.count`'s box is
  **36.7 px for 53 px of text**, so the card says `9 tracks` as `9 tr…`.
- **the places row's plate is mis-registered** (`artists-390x844.png`): the
  plate is 55.4 px in a 61.4 px band and its bottom edge runs **through the
  count it is supposed to hold**.
- **the Artists root spends three bands of chrome before content**
  (`artists-390x844.png`): places 61.4 + search 44 + kinds 44 = **149 px**, and
  the first card sits at y 335.
- **the album page spends six bands on a phone** (`tracks-390x844.png`): back
  43.9, h1 35.5, lede 22.6, a centred 161 px sleeve, places 61.4, verbs 44 —
  the first record is at **y 493.5**, 58 % of the screen.
- **the desk's pages live in the column's left half** (`artists-1600x1000.png`,
  `albums-1600x1000.png`, `tracks-1600x1000.png`, `playlist-1600x1000.png`):
  two 299.3 px cards end at x 790; the album page's rows are 874 px wide with a
  600 px gap between title and time; the Playlists tab's `＋` floats **1200 px**
  from its h1.
- **the dark scheme is a swap, not a design** (`panel-dark-*`): the same layout
  with the other tokens — it survives the tuning, and §11.4 holds it to the same
  numbers as light.

The two rules this pass adds, and they are the only new rules:

1. **A number a person seeks by is never the quietest ink.** Muted ink is for
   captions (a section line, a name you already know). Both clocks, on every
   surface that has one, are `--text-main` or brighter.
2. **The panel's ceiling is the machine's corner, not a percentage.** A panel
   may not cover the gear whose notch the shell reserves
   (`--gear-notch-h`, 99.5 px at 390); below that line it is as tall as its
   content, and its list scrolls.

### 11.1 The face — the strip on the hand, the dial at the desk

The panel has exactly one face, and it is the family's own drawing
(`@comps/Waveform`) in one of its two poses. The question is which pose each
size wears, and it has a number on each side:

| | **strip at 390** | **dial at 390** | **strip at 1600** | **dial at 1600** |
|---|---|---|---|---|
| the box | 250×**104** | **319×319** (the column's width) | 1164×**132** | **319×319** |
| the panel it eats | 104 px (14 %) of 731 | 319 px (**44 %**) | 132 of ~460 | 319 of ~460 |
| the records it costs (9 tracks, 46 px pitch) | **0** | **4 of 9** | 0 | 0 |
| the seek's target | 250×104 = **26,000 px²** of rectangle | a band ~42 px deep (the hit stroke 85 px) round a 1,000 px rim, **and it is a circle** | 1164×132 = 153,648 px² | a band 42 px deep (hit 85) round a 1,000 px rim |
| the lane (`panel-246`) | **0 edits** | the three named edits, at every size | 0 | the same three, at the desk |

**The decision: the strip on the hand, the dial at the desk.** One component,
its own two poses, chosen once at mount by `matchMedia("(min-width: 40rem)")`
— the house's road (`Menu.svelte` reads the pointer the same way) — so a resize
across the boundary does not re-pose a panel under a finger, and the 390 panel's
seek keeps the exact proof the lane already holds.

**Why the hand wears the strip, in three numbers.** A panel opened on a phone is
a *queue with a face*: the album is nine records or forty, and the queue is why
the panel exists (the owner's *playlist player system*). A 319 px dial is 44 %
of the panel's 731 px and leaves **four of the album's nine rows**; the strip at
104 px takes none, and the nine fit whole (the arithmetic is §11.3). And the
seek: a thumb on a 250×104 rectangle can land anywhere in it and the gesture is
the one the whole world uses (across); a dial asks a thumb to find a 42 px band
and drag *round a circle*, and its own pointer maths is `turn_at` (an arc, not
an axis). The strip is the better tool; the dial is the better picture, and a
phone's panel is a tool.

```
 390 ──────────────────────────────────────────── 844; the panel 731
┌──────────────────────────────────────────────────────────┐
│ ░ serration ░  (the gear's corner is never covered)    │  the head = the collapsed bar, 120.6
│ ┌────┐ Windward                                ▾       │
│ │    │ Night Ferry · Mira Vane          1 of 9         │
│ └────┘ ⏮    ▶    ⏭    ■                                │
│ 0:01                                      2:38         │  .end ×2: 0.95em (16.15px) · 11.1:1
│  ╱╲╱╲╱╲╱  the strip 250×104  ╱╲╱╲╱╲╱╲╱╲╱╲╱╲╱╲          │  (was 276×54)
│                                                        │
│  What's on                                             │  .section 0.82em muted
│ ▍1  Windward                        2:38      ＋        │  44px rows, 46 pitch, ＋ = Play next
│  2  Slack Tide                     3:14      ＋         │
│  3  Bell Buoy                      3:02      ＋         │
│  …                                                     │  the scroller: thin bar + a fade
│                                                        │
│  After this                                            │  pinned; 3 rows, then it scrolls
│   Venus · ARTPOP                         ✕             │
│   Then it ends — the album runs out.                   │  verbatim — the lane asserts it
└──────────────────────────────────────────────────────────┘
```

**Why the desk wears the dial, in three numbers.** The desk's panel has 1292 px
(its own 68em measure) and spent 422 of them on a dead third; a **319×319** dial
in that column is what the same 422 px buys when it is asked to be a *face* —
101,761 px² of the pretty view, its band 42 px deep with an 85 px hit stroke, its
hollow 208 px across (the clocks live there). The queue, freed of the third,
becomes two columns of 435 (§11.3) instead of one ribbon of 826. And the desk's panel is
short (the arithmetic: **76.3 + 319 + tail ≈ 460 px** of 1000, against 640
today), so the page behind keeps 540 px instead of 360.

```
 1600 ────────────────────────────────────────────────────────────────── 1292 of column
┌────────────────────────────────────────────────────────────────────────┐
│ ┌────┐ Windward                                      ⏮  ▶  ⏭  ■  ▾     │
│ │    │ Night Ferry · Mira Vane · 1 of 9                                │
│ └────┘                                                                 │
│ ┌──────────────────┐   What's on                                       │
│ │                  │   ┌──────────────────────┬──────────────────────┐ │
│ │    the dial      │   │ 1 Windward     2:38 ＋│ 6 Two Lanterns      ＋│ │
│ │     319×319      │   │ 2 Slack Tide   3:14 ＋│ 7 Harbour Light     ＋│ │
│ │                  │   │ 3 Bell Buoy    3:02 ＋│ 8 Grey Fathom       ＋│ │
│ │  ┌────────────┐  │   │ 4 Charthouse   3:08 ＋│ 9 Landfall          ＋│ │
│ │  │    0:01    │  │   │ 5 Salt Marsh   3:22 ＋│                      │ │
│ │  │    2:38    │  │   └──────────────────────┴──────────────────────┘ │
│ │  └────────────┘  │                                                   │
│ │                  │                                                   │
│ └──────────────────┘                                                   │
│                                                                        │
│ After this                                                             │
│  Venus / ARTPOP             ✕                                          │
│  Then it ends — the album runs out.                                    │
└────────────────────────────────────────────────────────────────────────┘
```

- **The dial carries no transport.** The head already does (§3.9's own rule:
  *the transport is in the strip, so the wave is only the shape and the
  seconds*). The hollow holds the **two clocks**, stacked: the position at 1.15em
  (21.85 px) 600 weight in `--text-bright` (**17.7:1** light, 16.0:1 dark), the
  duration at 0.95em (18.05) in `--text-main` (**11.1:1** / 11.4:1). Two play
  buttons on one surface would be the owner's *two transports* wearing a circle.
- **The two clocks keep their class.** Both poses' clocks are the two `.end`
  spans inside `.wave` — at 390 in the strip's own grid ends, at 1600 passed
  into the dial's `centre` slot — so `wave.ends` reads two numbers at both sizes
  and the lane's read does not move.
- **The clock columns.** At 390 the strip's grid goes
  `2.6em | minmax(0, 1fr) | 2.6em` with a `0.35em` gap and the wave's own padding
  unchanged (1.15em): the drawing is **250 px** wide (was 276) and **104 px**
  tall (`6.1em`; was 54.4) — 26 px narrower for +25 % on the numbers and **+73 % of
  drawing area** (15,014 → 26,000 px²). That is the trade, stated: the numbers
  win the 26 px.
- The strip's `.head` cursor, the clip and the `.quiet`/`.loud` paths are the
  component's; the panel asks for none of them to change.

**What the panel needs from `Waveform`, written down because a second hand is in
it tonight** (five things, and this design assumes each survives):

1. the `.face` fills its box (`width/height: 100%`) in both poses — the panel's px
   are the panel's, and 104 px of box must draw 104 px of amplitude (the strip's
   units *are* its box since §12.19, so there is no stroke exemption left to keep
   in step);
2. both poses draw the same buckets, and the *ring* fits the largest square in
   its box (`min(100%, 21rem)` is the shell's; the panel's column already is
   square);
3. `role="slider"`, `aria-label="seek"`, `aria-valuenow`/`aria-valuemax`, the
   `seek` and `scrub` events; the strip's pointer handlers on the whole box and
   the ring's on the band's margin (`data-scrub`);
4. `Home`, `End`, `ArrowLeft/Right`, `ArrowUp/Down`, 5 s and 30 s with shift —
   the keyboard is a hand (`panel-seek` is where the lane proves it);
5. the class hooks `.quiet`, `.loud`, `line.head` and the clip/wedge, because
   the lane reads all four.

**The one thing the panel does not do**: it does not override the drawing's ink.
The line's colour is its level (the owner, 2026-11-01) in both schemes; the
panel's own ink is only the cursor (`.head`, `currentColor`, 11:1 light /
11.4:1 dark). The unplayed half at 0.45 opacity is a shape, not a fact, in both
schemes — and if the component's next slice wants a per-scheme quiet, that is
its decision, not the panel's.

### 11.2 The head, and the controls

**The head is the collapsed bar, and it does not change.** One transport, one
name, one clock: the panel grows out of it and the head keeps its five acts. At
390 it is the two-row strip (120.6 px) exactly as `round1/play-390x844.png`
draws it. At 1600 it is one row (76.3 px), and the tuning is an *alignment*, not
a new element: the head's two clusters each sit over the body column they belong
to — **the words over the queue** (x 235, the queue's first column starts at
167) and **the place + the acts over the dial** (the acts end at 1400, the
body's own right edge is 1433). The 900 px between them is the surface's width, and a
1248 px head whose transport is at its page's right edge is a bar, not a
floating control; what was wrong was that the *body* under it had no second
column to make the head's right end mean something. §11.3 supplies it.

**The controls beyond ⏮ ▶/❚❚ ⏭ ■.** The owner wanted a playlist player system
and accepts not having one; this is the smallest set that makes the panel feel
whole, ranked, and every row that needs a store the app does not have says so:

| # | the press | where | needs | rank | cost |
|---|---|---|---|---|---|
| 1 | **`＋` Play next on a record's row** | the queue's rows | `@stores/queue::queue_after` — **exists** (C12 landed) | **slice** | M |
| 2 | `✕` on an *After this* row | the tail | exists (with the re-audit's row 3 fix: drop by **row**, not by id) | slice, kept | — |
| 3 | the queue's own scroller (thin bar + fade) | the list | — | **slice** | S |
| 4 | the tail's scroller, 3 rows visible | the tail | — | **slice** | S |
| 5 | *Shuffle* | the head | **no store**: `@stores/queue` holds one order; a shuffled order is a second array, a seed that survives attach/detach, and a new answer to *what is next* | later | L |
| 6 | *Repeat* | the head | **no store**, and it rewrites the `through` pin (*the album runs out*) — an owner's decision, not a designer's | later | M |
| 7 | *Volume* | the head | **no store** (`@stores/sound` owns an `<audio>` element and no volume field; it would need a field, a persistence and a slider), and a phone has hardware keys | later | M |
| 8 | *Save this queue as a list* | the tail | `lists.create` exists; a naming surface and what to do with an album's queue does not | later | M |
| — | skip ±10 s | the head | — | **refused**: the seeker *is* the gesture, and two more buttons are a second way to do one thing | — |

Only **#1** is a slice, and it is the one the owner's sentence is asking for:
*"at the very least allow seeking and use the same pretty view … with more
space and controls here."* The panel is the only place the tail can be seen, so
the tail must be writable from the panel — otherwise *After this* is a section
written by a menu two places away.

**The `＋` on a record's row**, exactly: a 2.6rem (44.2 px) square at the row's
right end, the `PLUS` mark (already drawn), `--text-muted` at rest and
`--text-bright` on hover/focus, `aria-label` and `title` = `Play next`. It calls
the same `queue_after` the track menu's *Play next* calls, so the act has one
name and two homes — the menu (anywhere) and the panel (where you are
listening). It is a **sibling** of the row's play button, never inside it (one
focusable control per press, the album page's own rule). The record appears in
*After this* under the queue with its ✕, which is the undo of the same act one
section down. Two caveats, both the store's and both named already: *Play next*
appends to the tail's **end** (not after the track that is on), and the re-audit's
row 3 (drop by row) must land with this press, or the ✕ can restart the wrong
record.

### 11.3 The list — how the queue is laid out, and how the tail stays seen

**The panel's height is arithmetic, not a percentage.** At 390:

```
  the head (the bar, unchanged)                120.6
  the wave's own padding                         9.4
  the strip (the face)                        104.0
  What's on (a section line)                    26.9
  9 rows × 46 px pitch                       412.0
  After this (line + the empty sentence)       58.0
  ─────────────────────────────────────────────────
  the panel                                   730.9   ≤ 732.5 = 844 − 99.5 − 12
```

*(As built, 2026-12-02: a `2.6rem` row is **44.2 px** at the 17 px hand, not 44,
so the nine rows are **413.7** with their eight 2 px seams — and the panel
measures **726.7** of the 732.5 ceiling (the head 120.6 ✓, the two section
lines 25 each and the empty tail's band 54.3 rather than the 26.9/58 above).
The arithmetic above is the 44 px ideal; either way the ninth row is whole and
nothing else had to be trimmed. The lane's measured frame: the queue's content
413.69 in a 414 box, row 9's box ending on the list's own bottom edge.)*

The ceiling is `calc(100% - var(--gear-notch-h, 44px) - var(--notch-clear-gap,
12px))` — the gear's corner plus the house's own breath. That is **86.6 %** of
the island at 390, against today's arbitrary 78 %, and it is *why* the nine
records fit: the rows start at y 374 and the 9th row ends at **784**, so the
tail's own band (58 px) ends the panel at 844 exactly. A tenth record starts the
scroller. (If a person's phone is shorter than 844 the
cap does its job and the queue scrolls — the scroller and the fade are §11.3's
next paragraph.)

**A row.** 44 px tall (2.6rem — the floor, because the row is a press), a 2 px
gap (pitch 46), `padding: 0 0.45em`, radius 8: `1.7em | minmax(0, 1fr) | auto |
2.6rem` = number, title, time, `＋`. The row that is on wears the plate
(`--serration` at 7 % light / 12 % dark) and the `HEARD` meter where its number
was; the rows behind it are `--text-muted` titles; the title is `--text-main`
(11.1:1) — the queue is read, not glanced at.

**The row says it plays.** At rest the number is the queue's order; on
hover/focus the number becomes a `PLAY` mark — the same swap the album page makes
when a row is the one on (`Tracks.svelte`'s `.no` holds the mark), so a mouse
learns on the first row that the row is a press; on touch the `:active` plate is
the whole row. The `＋` at the row's right is the only other press, and
it is drawn always on the hand (there is no hover) and on hover/focus at the
desk (the list page's arrows' own rule).

**The scroller, and the cut.** The queue is the panel's only scroller at 390
(the head, the face, the section lines and the tail do not move):
`overflow-y: auto; overscroll-behavior: contain; scrollbar-width: thin;
scrollbar-color: var(--scrollbar-thumb) transparent`, and a cut that says so —
`mask-image: linear-gradient(to bottom, #000 calc(100% - 1.2em), transparent)`.
A 40-record album is then 1840 px of rows in a 412 px box: eight visible, a
thumb that says where you are, and an edge that fades instead of guillotining.
Today's failure was neither the length nor the scroll — it was that **nothing on
the surface admitted the list continued**.

**At the desk the queue is two columns**, not one ribbon: `columns: 2;
column-gap: 2em` on the same `ol.queue` (column-major — 1–5 down the left, 6–9
down the right — which is the Playlists tab's own idiom and reads in queue
order), each **435 px**, rows 44 px at a 46 px pitch. Nine records are five rows
(230 px) instead of nine (414). DOM order is untouched, so every hook
(`ol.queue > li`, `.no`, `.title`, `.time`, `li.on`) and the lane's row click
read the same list they read today.

**The tail.** Pinned to the panel's bottom (the second row of the panel's grid),
never scrolled away with the queue: the queue is *what is on*, the tail is *what
is after*, and the second question is only useful at 0:02 of the last record.
It keeps its 3-row cap (`max-height: 3 rows + the section line` ≈ 159 px) and
scrolls inside itself past three, so a five-record tail cannot eat the queue.
Its rows are 44 px; at 390 one line (`title · album` + a 2.6rem ✕), at the desk
two (`title` over `album`, the ✕ at the right) because the column is 319 wide.
The empty sentence stays **verbatim** — `Then it ends — the album runs out.` —
because it is the `through` fact the lane's `panel` unit asserts.

### 11.4 The numbers, and dark

**Where the clocks live, and how loud.** One rule (11.0's first): a number you
seek by is `--text-main` or brighter, in both schemes. The measured contrasts
are the tokens' own, computed off `water.css` (light ground `oklch(0.955…)`,
dark `oklch(0.23…)`):

| the clock | where | the size | the ink | light | dark |
|---|---|---|---|---|---|
| the position, 390 | the strip's left end | **0.95em = 16.15 px**, 600 | `--text-main` | **11.1:1** | 11.4:1 |
| the duration, 390 | the strip's right end | 0.95em = 16.15 px, 400 | `--text-main` | 11.1:1 | 11.4:1 |
| the position, 1600 | the dial's hollow | **1.15em = 21.85 px**, 600 | `--text-bright` | **17.7:1** | 16.0:1 |
| the duration, 1600 | the dial's hollow, under it | 0.95em = 18.05 px, 400 | `--text-main` | 11.1:1 | 11.4:1 |
| *(the bar's clock, collapsed)* | `.at .clock` | 1.14em of 0.86em = 16.7 px | `--text-bright` | 17.7:1 | 16.0:1 |
| *(a row's length, a fact)* | the queue's `.time` | 0.82em = 13.9 px | `--text-muted` | 4.24:1 | 5.88:1 |
| *(a section line, a caption)* | `h2.section` | 0.82em / 600 | `--text-muted` | 4.24:1 | 5.88:1 |

So the panel's clock goes **12.92 px → 16.15 px (+25 %)** and **4.24:1 →
11.1:1 (+2.6×)** at the hand, and 21.85 px at the desk. The row's own length
stays muted on purpose: it is the length of a record you have not reached, and
the number you are *in* is the clock. Nothing else on the surface gets smaller
than 4.24:1, and the owner's complaint (*the quietest ink is the one number a
seeker needs*) cannot recur without breaking a rule instead of a taste.

**Dark.** The panel's ground is `--background` (0.955 / 0.23); the scheme is the
house's `prefers-color-scheme` block, so the tuning is a table of *relations*,
not second hexes:

| the thing | light | dark | why |
|---|---|---|---|
| the ground | `--background` | `--background` | the bar's own; the panel adds no ground |
| the clocks | `--text-main` | `--text-main` | 11.1 / 11.4 — the rule |
| the sections, the empty sentence | `--text-muted` | `--text-muted` | 4.24 / 5.88 — a caption may be quiet |
| the on-row's plate | `--serration` **7 %** | `--serration` **12 %** | the serration is `oklch(0.72…)` in dark, i.e. louder; 7 % of it over 0.23 is invisible, so the plate takes a scheme of its own (one `@media` block) |
| the row's `＋` and `✕` at rest | `--text-muted` | `--text-muted` | 4.24 / 5.88 — a shape, not a word; `--text-bright` on hover/focus (17.7 / 16.0) |
| the scroller's thumb | `--scrollbar-thumb` (0.75) | `--scrollbar-thumb` (0.35) | the house's token, both schemes |
| the focus ring | `--focus` | `--focus` | the house's token; the wave's `outline` is the component's |
| the drawing | the level gradient | the level gradient | unchanged; the cursor `.head` is `currentColor` = 11:1 / 11.4:1 |

The dark frames already prove the layout holds (`panel-dark-390x844.png`,
`panel-dark-1600x1000.png` — the same panel, the same boxes, `overflowX: 0`);
what they show is the *contrast* wrong, which is the table above. The one dark
place worth naming: the *wave's* unplayed half at 0.45 over 0.23 reads at
≈1.8:1 — that is a shape's business, not a fact's, and the head's cursor is the
mark that carries the position. The panel does not raise it unilaterally.

### 11.5 The lane's cost — the panel

`panel-246` is a young unit and it holds five things. **At 390 this design
changes none of them**: the `.end` spans stay (bigger, same class, same place in
`.wave`), `.floor > svg` stays the strip, `path.quiet`/`path.loud`/`line.head`
stay, the clip rect stays (so `played` still reads 0.6), the press at 60 % of
the svg's box still lands on the strip's own handler, and `Home`/`ArrowRight`
still move it. `.wave .floor`'s box changes from 276×54.4 to 250×104 — evidence
only, no assertion.

**At 1600 the pose is the ring, and that costs the walk three named edits.**
They are the only lane change this section asks for:

| the read | today | after |
|---|---|---|
| `played` (`PANEL`) | the `.loud` clip's `<rect>` width ÷ the viewBox's width | `+svg.getAttribute("aria-valuenow") / +svg.getAttribute("aria-valuemax")` — the slider's own two numbers, **both poses**, and a better fact than a clip's width |
| the seek's press | `box.x + box.w * 0.6`, mid-height | at the ring: `x = cx + sin(0.6·2π)·r`, `y = cy − cos(0.6·2π)·r`, `r = 0.786 · box.w/2` (the band's middle) — 4 lines, and `want`/`tol` unchanged |
| *the wave is a face, not a hairline* | `H − y.min > H·0.05` on the strip's 40-unit box | on the ring the same numbers span ±98 (vacuous), so: ≥100 points **and** the hollow holds the two `.end` clocks (`wave.ends.length === 2`) — a real fact of a dial, and it fails if the clocks ever leave |

That is **~14 lines in `web/e2e/pixels/rilti.mjs`**, all inside `PANEL` and
`drive_panel`, and none of them touches a selector: the walk still reads
`.now .body`, `button.what`, `h2.section`, `ol.queue > li`, `p.nothing`,
`ul.tail > li` and `.foot .toward` on the same objects with the same names. If
the owner would rather not touch the walk this round, **the fallback is a strip
at the desk too** (1164×132, zero edits) — and the cost is the pretty view he
asked for by name, at the one size where there is room for it.

**As built (the panel, 2026-12-02).** `Bar.svelte`'s body is §11.1–§11.4 as
drawn. One `Waveform`, its pose read **once at mount**
(`matchMedia("(min-width: 40rem)")`, the house's road), and the body's own rules
follow that flag (`.now.desk`) rather than a second query — so the markup and the
boxes cannot disagree, and a resize cannot re-pose a panel under a finger. The
**strip** on the hand measures **250.7 × 103.7** at 390 and the drawing is
stretched into it; the **dial** at the desk is **319 × 319** at x 1113.7–1432.7,
its hollow holding the two clocks and no transport. The ceiling is the gear's
corner (`calc(100% - var(--gear-notch-h) - var(--notch-clear-gap))`): the open
panel measures **726.7 px of the 732.5 the ceiling allows** at 390 (the head's
own 120.6 + the body's 606.1) and **455.9** at 1600, so the page keeps 544. The
queue is **44.2 px rows at a 46.2 px pitch** in its own thin scroller, the tail
is pinned under it with its three-row cap, and the desk's list is `columns: 2` of
**435.2** beside the dial. One new press: `＋ Play next` on every row
(`play_next(queued(track, …))`, the menu's own act), whose undo is the tail's ✕ —
the lane drives the round trip and the bar's place counts it (`1 of 9 + 1`).

**The numbers, measured.** Both clocks at the hand are **16.15 px** in
`--text-main`, the position **600** and the duration 400 (§11.4's table); at the
desk **21.85 px 600 `--text-bright`** over **18.05 px 400 `--text-main`**. The
queue's scroller holds **413.69 px of rows in a 414 px box** at 390 (the frame
that failed was 421 in 395), and row 9's box ends on the list's own bottom edge
(789.7 = 789.7): nothing is cut. The row's length is 0.82em (13.9 px) muted, a
fact, as the table says.

**Two things the browser corrected.** (1) §11.3's 1.2em fade cannot be an
unconditional `mask-image`: the mask fades the list's last 1.2em whether or not a
row sits under it, and an album whose nine rows fit would wear a dimmed ninth row
— the same cut in a softer costume. The first measured frame did exactly that.
The fade is a class (`.list.more`), set from `scrollHeight > clientHeight` on
open, on a queue change and on resize. (2) A `height: 100%` on the row's play
button resolved against a row that was still being sized: Chromium made the
button **50.19 px in a 44.2 px row**, a 6 px overflow that gave the queue the
scrollbar and the fade in the first place. The row now `align-self: stretch`es
into its 44 px box — the same defect, one line, found in the measured numbers.

**The lane (§11.5).** The three named edits are in `PANEL`/`drive_panel`, and one
of them was re-read against the browser: `aria-valuenow`/`aria-valuemax` are
**whole seconds** (`Math.round(position)`/`Math.round(secs)`), and the lane's
corpus is two-second tones — 60 % of a track is `1 of 2`, a half-track
granularity that cannot assert a 60 % seek. The walk reads the component's
`[data-scrub][data-played]` (published in **both** poses — the `<g>` on the
dial), six decimals of the fraction the ink is drawn at, and keeps the slider's
two numbers as their own fact (± 0.5 s, the round's own granularity). The dial's
paint is a fourth, unnamed edit: both poses paint their played stretch as **one
dash on a mask** — the strip's across the band, the dial's round the rim — so
`ink` reads `1 − stroke-dashoffset / stroke-dasharray` in either, and since
§12.19 it reads one selector for both (`mask .window, mask .swept`). The rest of
the read is pose-aware — the head's fraction
from `translateX`/`rotate`, the press at `x = cx + sin(0.6·2π)·r`, `y = cy −
cos(0.6·2π)·r`, `r = 0.786 · w/2`, and the face assertion `≥ 100 points + the
hollow's two `.end` clocks` on the dial. New cells, all of them what a person
sees: the face's box, both clocks' size/weight/ink (against live `--text-main`,
`--text-bright` and `--text-muted` references), the hand's nine whole rows, the
desk's two 435 columns, the `＋` on every row, and the `＋`/✕ round trip through
the store. It is more than the ~14 lines this section costed; the three edits
are there, and every assertion that moved is a designed number above.

**What the design left open, and how it reads on the glass.** The tail's desk
row: §11.3's prose says two lines *"because the column is 319 wide"*, but the
tail is pinned across the panel's second row (its own sentence, and the drawing),
not in the dial's column — at 1248 px it is one line, and the two-line form is
only where a row is narrow. And the dial's *shape* on the lane's corpus is an
almost flat ring: the tones are constant-amplitude, so the rim sits at one radius
(the strip likewise draws one flat line at y = 25.88 of 40). The box is the fix
the design asked for (54.4 → 103.7 tall); a recording with dynamics fills it.

### 11.6 The tuning of every other screen — ranked by looks per unit of cost

Size is the implementer's (S ≤ half a day, M ≤ two days). **Hooks** is what the
lane reads on that screen and must keep reading with the same name on the same
object (`web/e2e/pixels/rilti.mjs` is the authority; a row that moves one says
so and names the replacement). Rank is *how much better the screen looks per
unit of cost*, not how interesting it is.

| # | the screen · the frame | what is wrong, in one sentence | the fix, in numbers | the hooks it must not move | cost |
|---|---|---|---|---|---|
| **T1** | the album card · `albums-390x844.png` | the foot's three facts fight for 167.8 px, so the count a card is *named* for is clipped to `9 tr…` | `.keep` becomes a **44×44** `＋` at the foot's right (`aria-label` `Make a list from “Night Ferry”`, `--background-alt` + 1px `--border`, the `PLUS` mark); the foot's line is `count · length` (53 + 6 + 55 = 114 ≤ 115.8); `.count` gets the room it needs and keeps its `text-overflow: ellipsis` for a 120 px card | `.shelf li .foot`, `.count` (its **text** is asserted exactly `N tracks`), `.keep` (a bool **and** a real centre click — it must stay a 44 px button with that class), `.play` + its `Play “X”` label, the `.cover`/`img`/`.blank` order | **S** |
| **T2** | the places row · `artists-390x844.png` | the plate is 55.4 px in a 61.4 px band and its bottom edge runs through the count, so the selected place looks mis-registered | `.lens` `padding-bottom` 0.95em → **1.15em**, `.count` `bottom` 0.3em → **0.35em**: all three lenses become **3.42em (58 px)** tall and the count sits **inside** the plate; the band is 58 and keeps no hairline | `.rilti .tabs`, `.tabs .lens` (three texts, order), `.lens.active`; the count stays a **sibling** with `pointer-events: none` (the lens's `textContent` must stay the place's word) | **S** |
| **T3** | the album page (and a list's page) · `tracks-390x844.png` | six bands — back, h1, lede, a **centred 161 px** sleeve, places, verbs — put the first record at **y 493.5 of 844** | the sleeve is **6.2em (105.4)** and stands *beside* the h1/facts in a two-column header (`105px` then `1fr`, 0.9em gap), wearing the `li.on` ring and the HEARD mark itself; the verbs stay a full-width 44 px row under the places; the first record lands at **y ≈ 300 (−193 px, four rows)** | `header h1` (the title), `header p` (the facts), `header .back` (the chip) — the sleeve and the verbs are **outside** `header`'s h1/p/back and outside `ol.songs`; `.songs > li .song/.no/.title/.time`, `li.dataset.id` | **M** |
| **T4** | the album page · `tracks-1600x1000.png` | the rows are **874 px** wide, so the title's cell is 710 px for a 90 px word and the time stands 600 px from it | `@media (min-width: 40rem)`: `ol.songs { columns: 2; column-gap: 2em }`, `.songs > li { break-inside: avoid }` → **2 × 427**, the title's cell **300**, the page's height halved (540 → 270) | `ol[data-album]`, `.songs > li` (order **and** `li.dataset.id` — `columns` lays out column-major but DOM order is untouched), `.song` (the clicked button), `.no` (text, no svg), `.title`, `.time` | **S** |
| **T5** | the Playlists tab · `playlist-1600x1000.png`, `playlist-390x844.png` | `＋ New list` is a 55 px disc **1200 px** from its h1, and the tab's rows are one 610 px column in a 1248 px column | the press becomes a labelled pill **`＋ New list` (9.5em × 44 = 180×44)** on the h1's line at the header's right (390: its left edge at 171, 31 px from the h1's right; 1600: the page's corner, flush with the rows' right edge); at ≥40rem the rows are `columns: 2` of **610** each (1.1em gap) | the tab's `h1` *Playlists*; `.rilti .lists > li` and `.head .name`, `.head .open` (the play press), `.head .more`, `.head .sleeve` (the page's door); `lens("Playlists")` — pressed **from a drilled page**, so the places row stays on every level | **S** |
| **T6** | the Artists root · `artists-390x844.png` | three bands of chrome (places 61.4 + search 44 + kinds 44 = **149 px**) plus a lede that says the kinds' own three numbers, before the first card at y 335 | the **kinds join the h1's line** (`header` becomes two cells: the h1, then `.kinds`, 0.9em apart, the kinds 0.82em/600 with their counts); the root's lede goes (its numbers *are* the kinds' words and they are pressable); the search keeps its own 44 px row. The first card lands at **y ≈ 250 (−85)** | `header h1` = *Artists*, `header .back` absent at the root, `.tabs .lens` texts/order, `.shelf li` (`.name`, `.by`, **no** `.play`, **no** `.foot`), `.kinds .kind` (never pressed by the walk). **`header p` is deleted at the root only** — the `notch` checkpoint asserts a `p` where `.back` stands (a drilled page) and the root has none | **S** |
| **T7** | the desk's shelves · `artists-1600x1000.png`, `albums-1600x1000.png` | the shelf is a fixed 4-up grid, so two albums sit in the left 474 px of 1248 and the rest is margin | `grid-template-columns: repeat(auto-fit, minmax(15.5em, 24em)); justify-content: start` → 2 cards stretch to **456** each (936 of 1248) with **456** sleeves; with 10+ albums the same rule settles at 4-up of 312 | `CARD_CLIP` (`.name`/`.by`/`.count` stay inside the card's box and the card inside `.shelf`), `.shelf li .cover`, `.play`, `.keep`, `.open` (the card's door) | **S** |
| **T8** | the album page · `tracks-1600x1000.png` | the verbs sit *under* the 221 px sleeve, so the header's right half (760–1141) is empty and the records start at **y 515.5** | the verbs (`▶ Play`, `＋ Add to a list`, 44 px) join the facts' line at the header's right end (`justify-content: flex-end`), so the header ends with the sleeve at **307** and the records start at **y ≈ 345 (−170)** | `header h1/p/back`, `.album`'s sleeve, the verbs (new elements, §3.4's), `ol.songs` | **S** |

**What the eight add up to**: seven S and one M, no new surface, no box change,
no store, and **no lane edit at all** — every selector above is the same name on
the same object, and the two deletions (T6's root lede, T1's pill label) are
replaced by a press that says more (the kinds' counts, the `＋`'s label).
Together they take the phone's album page from 58 % of its height before the
first record to 35 %, the desk's album page from a 600 px gap between title and
time to 180, the desk's shelf from one third of the column to three quarters,
and the two most-broken things on the most-visible card and the most-visible
strip off the screen.

**What they do *not* fix, said now so it is not a surprise**: the desk's left
half is still emptier than a big library would make it (T7 helps, but two albums
are two albums); the artists root is still one card on a 390 screen; the
`＋ list` and `＋ New list` presses still *create* rather than ask (the picker
and the naming field are the flow's, not this pass's); and the desk's panel rows
are 435 px wide, not 300 — a row's title cell of 275 px is the measure, and
narrowing it further would buy nothing.

**As built (the tuning, 2026-12-02).** T1–T8 are in, in the design's ranking
order, with no new state and no lane selector moved: the `rilti-albums` walk
passes every checkpoint at both sizes untouched, and `--only panel` still
proves Part 1's geometry. The numbers below are the frames' own
(`measurements.json`), not the design's arithmetic:

- **T1** — the foot is `count · length` + a **44.2×44.2** `＋` at the right (49.4
  at the desk, the same 2.6rem), named *Make a list from “X”*; `.count`'s box is
  **53.1 px** for the whole of `9 tracks` — no ellipsis at either size.
- **T2** — the plate is **58.8** tall at 390 (55.4 → 58.8; the design's 3.42em
  is 58.1, the browser drew 3.46em) and **65.7** at the desk, and the count sits
  wholly inside it. One browser correction: the count is absolutely placed in
  `.lens-box`, and a *stretched* box anchored it a few px below the lens, so
  `align-items: flex-start` on `.tabs` makes the box the plate's own height;
  1.15em/0.35em alone left the number on the border.
- **T3** — the sleeve is **105.4** (6.2em) beside the h1 and facts; the first
  record lands at **y 369** at 390 (was 493.5, **−124.5**, ~2.3 rows). The
  design's ~300 (−193) did not count the places row and the page's gaps: back
  43.9 + header 109 + places 64.8 + verbs 44 + three 1.15em gaps. The facts line
  takes `text-wrap: balance`, because in the 197.8 px say column an unbalanced
  wrap read `<1` / `min`.
- **T4** — at 1600 the nine rows are two columns of **418** (2em gap), the title
  cell **254.7** (was 710.7), the list **299.9** tall (was 540.7). The design's
  “2 × 427 / 300” is its arithmetic at a 20 px gap; the CSS is the design's. Row
  rules are dropped at the desk: in a multi-column flow the second column's first
  row is not `:first-child`, so its `border-top` drew one rule across the right
  column's top and nothing across the left's.
- **T5** — `＋ New list` is a **161.5 × 44.2** pill at the hand (left edge
  **209**, not the design's 171: 9.5em is 161.5 at the hand's 17 px root) and
  **180.5 × 49.4** at the desk, flush with the rows' right edge; the tab's rows
  are two **613.7** columns (the design's 610 at its own root).
- **T6** — the kinds are the h1's line (`0.82em/600`) and the root's lede is
  gone: the desk's first card is at **y 211.2** (was 371.5, **−160.3**). At 390
  the h1 (99) + the three counted words (~258) + 0.9em are ~372 px of a 351 px
  column, so they wrap to a second line *inside* the header and the first card
  is at **306.8** (was 335.3, −28.5) — not the design's ~250.
  **Plus the desk's masthead §11.6 did not spell out** (the owner's capture,
  *“all this wasted whitespace on desktop”*): at ≥40rem the search field stands at
  the right end of the header's band — the header reserves its 20em + 0.9em, so
  the h1/kinds wrap before it — and the phone keeps its own 44 px row under the
  places row. Same input, same DOM, same placeholder.
- **T7** — two albums stretch to **456** each with 456 sleeves (929 of 1248 with
  their gap); a full shelf settles at **299.3**; one artist card is 456.
- **T8** — the verbs stand on the facts' line at the header's right end; the
  records start at **y 442.1** at 1600 (was 515.5, **−73.4**). The design's ~345
  (−170) did not count the places row either; the verbs' band and its own gap are
  what the header absorbs. The page is a one-column grid at the desk and
  `Tracks.svelte`'s block shares the header's row; DOM order and every hook are
  untouched.
- **The flat row plays** (§3.2b, overturned the same day — *“i tap on the track
  section in artists … instead of playing it”*): a *Tracks*-list row and a
  search's track result press into `begin_at(album, at_of(album, track))` — the
  album as the queue, at that record — with the album page's `li.on` plate and
  the sleeve's HEARD mark; the **44×44** chevron at the row's right is the
  album-reveal (`on_find`), naming both records. `browse.js::at_of` is the
  pair→place rule, driven by its own cell.
- **The boundary band, probed** — the walk was also run at **640×900** and
  **900×900** (`doc 640/640` and `900/900`, no overflow, every checkpoint): the
  root's band holds with the field on it and the kinds wrapping under the h1 at
  640, T4's `columns` are already two at exactly 640 while T8's page grid waits
  for its 42rem (so a 640 album page keeps the hand's verbs row), and at 900 the
  verbs, the sleeve and the facts share one header line with nothing clipped.
- **One bug folded in, outside rilti** (`apps/talebox/screens_list.js`): a lone
  record's row set `by: String(facts?.artist ?? "")`, and the facts door has
  never carried an `artist` (or an `album`) — the column was permanently empty,
  and the roster row carries no name either. Deleted, with its own cell in
  `apps/talebox/screens.test.js`; a record *on a list* still says who it is by,
  from the list's own title.

### 11.7 What this pass deliberately does not do

- **A second transport, anywhere.** The dial's hollow holds the clocks, not a
  play button; the head keeps the five acts at both sizes; a row's `＋` is the
  only new press, and it is not a transport.
- **Shuffle, repeat, volume** — §11.2's table, each with the store it would
  need. A control that cannot act is broken, not quiet (§8's own rule).
- **Save the queue as a list** — the most interesting of the later four and the
  only one that is a *product* rather than a switch; it needs a name, a
  tombstone story and a decision about an album's queue, so it is a slice, not a
  tuning.
- **An *expanded player* of its own.** The panel at 390 now reaches 86.6 % of
  the island and looks like one; a *separate* full-screen player would be a
  second surface with the same facts, which is the owner's *two players*.
- **A desktop second column on the library pages** (a facts rail beside the
  shelf). T7 uses the width the shelf can use; a rail of facts is a new surface
  and it is not what is wrong tonight.
- **Moving the places row off a drilled page**, which would buy 61 px on every
  page and break the walk (`lens("Playlists")` is pressed from the album page —
  §9's `playlist` unit). If it is ever wanted it costs a lane patch, and it is
  named here so nobody does it silently.
- **Re-drawing the wave's ink or its stroke.** The component is another hand's
  tonight; §11.1 lists what the panel needs it to keep and asks for nothing new.

### 11.8 The three calls I need the owner's word on

**Q5 — Does the hand wear the dial too?** The desk gets the pretty view because
the desk has a 422 px dead third to pay for it. On a 390 screen the same dial is
**319×319 = 44 % of the panel** and costs **four of the album's nine rows**,
and a thumb seeking on a circle is a worse tool than a thumb on a 250×104
rectangle. *If you want it:* the hand's panel becomes a now-playing screen with
a queue peeking, the nine records become four, and the walk's 390 seek proof
(the clip at 0.6) goes with it. **Silence: strip on the hand, dial at the desk.**

**Q6 — May the panel reach the gear's corner?** This design's ceiling is
`100% − --gear-notch-h − 12px` = **86.6 % at 390** (731 px of 844), which is
what makes the nine records fit. The alternative is a smaller panel with the
queue always scrolling — honest, and it puts a 9-record album behind a thumb
for no reason. **Silence: the gear's corner.**

**Q7 — The desk's dial costs the walk three named edits (§11.5).** They are
mechanical, they are inside the `panel` unit, and they replace a clip's width
with the slider's own `aria-valuenow`/`max` — a better fact than the one it
replaces. The fallback is a **1164×132 strip at the desk**, zero edits, and no
dial where there is room for one. **Silence: the dial, patched as §11.5 says.**

---

## 12. The bar's two channels (2026-12-03)

> **Status: design, for the owner's veto.** The owner, by name:
>
> > *"right the player needs a real design pass then for how to display BOTH the
> > bed and what's on top gracefully and beautifully"*
>
> The screenshot that produced it, read back as the three sentences it says:
> a cast pill wearing **`tavla_….png`** over **`a picture over the music`** over
> **`2:42`**, with one play/pause — and the name is the **picture's**, the clock
> is the **song's**, and the press acts on the **song**. Three words, two
> channels, and not one of them true of the thing beside it.
>
> `docs/vidni.md` §7.3 says the room has two channels; `@stores/bar::bar$` names
> **one** record and draws **one** clock, and `strip_of_bar` hands that one fold
> to five surfaces. So this is not a bar tweak: **one fold, one design, five
> surfaces** — the hand's bar, the room's bar and the shell's pill, the corner
> card, the viewer's dial, the grid's tile.
>
> It reads against `apps/rilti/Bar.svelte` (the bar and its panel), `@stores/bar`
> with `apps/talebox/cue.js` (the fold), `@comps/SoundPill` under
> `apps/talebox/Screens.svelte` (the room's bar and the shell's pill),
> `apps/talebox/ScreensPanel.svelte` (the corner card; it was `Cast.svelte`), `@comps/Player`'s `pose="ring"`
> (kurji's viewer) and `apps/kurji/Room.svelte` (the grid). The two poses are
> §11's: **the 390 hand (351 px of column, 17 px root)** and **the desk (1248 px
> of column, 19 px root)**. Its hooks are `web/e2e/pixels/rilti.mjs`'s — no lane
> was run for this section, and none may be: its ports are held.

### 12.0 What is wrong, in one fold

The bar asks three questions of one record (`@stores/bar`, its own header) and
then draws the answers as if they were one thing:

```
named      which record the bar NAMES     ← the picture, when one is up
clock      whose seconds it draws        ← the bed's   (the film's, if a film)
transport  is there anything to press    ← the bed's, when the bed names a body
```

Those three were made the same question twice: `named` chose the presentation,
`clock` chose the bed, and no surface could then say either truthfully. What the
five surfaces draw tonight, each off that one fold:

| surface | the component | what it draws today, with a picture over the music |
|---|---|---|
| the hand's bar (rilti) | `apps/rilti/Bar.svelte` | `.what strong` = the picture's facts name (`tavla_….png`), `.at .clock` = the bed's `2:42`, `.at .place` = the bed's `1 of 6`, acts = the bed's |
| the room's bar / the shell's pill | `@comps/SoundPill` under `apps/talebox/Screens.svelte` | `strong` = the same file name; the faint line = `1 of 6 · Lady Gaga · a picture over the music` |
| the corner card | `apps/talebox/ScreensPanel.svelte` (then `Cast.svelte`) | `.who Kitchen · .place 1 of 6 · .clock 0:13 / 2:42 · .what playing · .over a picture over the music` — five facts, one wrapped paragraph |
| the viewer's dial | `@comps/Player`, `pose="ring"` | the record's own clock in its hollow, and nothing about the screen at all |
| the grid's tile | `apps/kurji/Room.svelte` | nothing: no mark, no clock, no cast |

And one defect the same fold causes one step away: **`mark_of` marks the
picture**, so while a picture stands no page's row can mark the song that is
playing — the album card, the queue's row and the tile all lose the mark, because
the bar's `id` is the presentation's. A row and the bar disagree about which
record is on.

### 12.1 The rule that settles every state

One sentence, and every state below is a consequence of it:

> **The loud line is the channel the clock and the transport belong to. The
> faint line is the other channel.**

Three reasons, and they are the whole argument:

- **A bar's loud word must be the thing its buttons act on.** The pause was the
  ownable one in the owner's screenshot because the bed is what the transport is
  for; a name over a press that acts on something else is a lie about the press.
- **A clock belongs to a channel only if its kind has one** (`stage.js`'s own
  tables: `audio` and `video` carry clocks; a `raster`, `raw`, `vector`, `note`,
  `document` or `unknown` does not, which is why a still never finishes, §7.3).
  So a still can never be loud while a song is under it: it has no clock to own.
- **A name is a thing you say about a channel you can check**, and a channel with
  no clock is checked by *looking*: a still's identity is its picture, and its
  uploaded file name is not a name (the owner, 2026-11-27, on exactly this:
  *"look at how ugly the attached now looks"*; `@comps/SoundPill`'s own rule,
  *"a bar with nothing to press says what kind of thing is up, never the
  record's name"*). **A list's item is different**: a session gave it a title
  (`Hall`), so a reel's item *is* named. A lone record has only a file name, and
  a file name is never drawn.

Put together, the two lines are two grammars and nothing else:

```
loud   (16.15 px / 600 / --text-bright)   the clock's channel: its name
faint  (13.94 px / 400 / --text-muted)   the other channel: its phrase … or,
                                          with no other channel, this one's own
                                          provenance
```

**One of everything, per channel** — the owner's complaint about the last
redesign (`two players, two transports, the name three times, the clock and the
place twice`) is kept, because the count is now *per channel* and every fact has
exactly one home:

| the fact | whose | drawn where | drawn how many times |
|---|---|---|---|
| a name | the loud channel's | `.what strong` | once (the faint channel is **shown**, never named) |
| a clock | the loud channel's | `.at .clock` | once — and in the panel, once more, in the wave's two ends, never at the same time (§11.1) |
| a place | the loud channel's | `.at .place` | once (a film and a still have none) |
| a transport | the loud channel's | `.acts` | one cluster: `⏮ play/pause ⏭` (a film: `−10 ❚❚ +10`) |
| an act on the presentation | the faint channel's | `.acts`' last glyph, `✕` | once, and only when `dismissable_of` says a press can act |
| the relationship (`▭`) | neither | `.acts`' door | once, as today |
| a phrase | the faint channel's | `.what span` | once |

The three states that look like exceptions and are not:

- **A film owns the clock, so a film is loud.** It pauses the bed (§7.3), holds
  the film's own seconds, and the bar's transport becomes the film's (±10 s,
  `bar_prev`/`bar_skip` already do this). The bed does not vanish: its one word
  is `paused`. *Does the bed appear at all?* **Yes, one line, one word:** the bed
  is not gone, it is under the film and comes back when the film ends, and a hand
  that forgot its music was stopped would be surprised twice.
- **A cast over a screen that plays nothing** is the one state where the
  presentation is loud — nothing else is up, so it is the only thing there is to
  say. It has no clock, so it is not named: the phrase carries the whole of it,
  and it gains the words `on the screen` (`a picture on the screen`), because
  `over the music` would be a lie when there is no music.
- **A slideshow** is a bed whose kind has no clock (a session of pictures, the
  `reel` of §7.3): its item is named by the list (`Hall`), its place is real
  (`2 of 5`), and it has **no transport and no clock at all** — the bar's
  `transport` becomes *the clock's* question rather than *the body's*, which is
  the same fix the owner asked for in another place (*"it says its in the gear
  and after attaching it still lets me seek?"*).
- **A bed whose list this page has not read** is the fourth, and it is not a
  blank: a screen cast an album is playing a track of it, and the item's words
  are the list owner's. The loud line says `reading the list…` (or `the list is
  gone` when the owner answers nothing — a refusal, `cue_said.js::LIST_WORDS`),
  the session is the reference's `kind:key` so the ring follows at once, and
  there is **no transport and no place** until the item lands: a press on a name
  nobody holds is the dead control §8 refuses. `blank` is therefore one job — a
  gear or an empty bed — and `@stores/bar`'s `unresolved`/`gone` are the two
  words beside it.

### 12.2 The two lines at 390

Every number below is measured or arithmetic on the built boxes (§11.2's
120.6 px head, `.strip`'s own padding and gaps, the 17 px root).

**Bed only** — unchanged, and it is the state the lane proves:

```
 390 ──────────────────────────────────────────────────────
│▒▒▒▒ the song's own progress (2 px, grabbable) ▒▒▒▒▒▒▒▒▒▒│
│ ┌────┐ Sour Candy                      0:47 / 2:38      │  loud   16.15 / 600 bright
│ │ ▤  │ Chromatica · Lady Gaga               1 of 6      │  faint  13.94 muted
│ └────┘        ⏮    ❚❚    ⏭              ▭              │  acts   44.2 each
└─────────────────────────────────────────────────────────┘
```

**A picture over a playing bed** — the owner's screenshot, honest:

```
 390 ──────────────────────────────────────────────────────
│▒▒▒▒ the song's own progress (2 px, grabbable) ▒▒▒▒▒▒▒▒▒▒│
│ ┌────┐ Sour Candy                      0:47 / 2:38      │  the song: named, clocked
│ │ ▨  │ a picture over the music             1 of 6      │  the picture: shown, said
│ └────┘        ⏮    ❚❚    ⏭          ▭    ✕              │  one transport, one act
└─────────────────────────────────────────────────────────┘
```

- **`▨` is the picture**, at `poster_url({id: present.record, kind})` in the
  2.35 em (39.95 px) sleeve box — *the file name is nowhere, because it is the
  sleeve*. A note has no picture and wears `Cover`'s blank (39.95 px), which is
  honest: a note's words belong on the screen.
- **`.what` measures 186 px** here (390 − 2 × 19.55 padding − 39.95 sleeve
  2 × 12.75 gap − 100 for `.at`'s `0:47 / 2:38`). The phrase is 23 characters of
  13.94 px ≈ **159 px** — it fits whole at the hand, and a longer phrase
  (`a slideshow over the music`, 25) still fits; anything longer ellipsises, as
  it does today, and the lane's `BAR_FIT` red proof still finds its ellipsis.
- **`.at` is unchanged** — `0:47 / 2:38` over `1 of 6`, the bed's both. The
  picture gets no number: it has no clock and no place.
- **`.acts` gains exactly one glyph**, `✕`, at the row's end: `⏮ ❚❚ ⏭ ▭ ✕` is
  5 × 44.2 + 4 × 2.55 = **231 px of the 350.9 px row**. There is no `■` in any
  state, and has been none since the row became one card (`Bar.svelte`:615-624 —
  the acts are the door, ⏮, play/pause, ⏭ and the `✕`). So the row does not
  crowd.
- The `✕`'s ink is `--text-muted` at rest, `--text-bright` on hover/focus,
  `--tone-bad` at 14 % as its hover ground — the pixel-for-pixel grammar of the
  panel's tail `✕` and nothing new.

**A note over a playing bed** differs in two places only: the sleeve is the
blank (a note is chunk's record — kurji's poster door can only refuse it), and
the phrase is `a note over the music`.

### 12.3 The desk — 1248 px, where the two lines breathe

```
 1248 ────────────────────────────────────────────────────────────────────────────
│▒▒ the song's own progress, 2 px, the strip's whole width ▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒│
│ ┌────┐ Sour Candy                                    0:47 / 2:38               │
│ │ ▨  │ a picture over the music                          1 of 6                │
│ └────┘                                                    ⏮  ❚❚  ⏭  ▭  ✕       │
└─────────────────────────────────────────────────────────────────────────────────
```

- **One drawing, both sizes** (the house's rule, §11.2's *"the tuning is an
  alignment, not a new element"*): the desk's strip is one grid row —
  `cover | what | at | acts` — and the two lines are the same two lines. The desk
  spends its room on **width**: `.what` gets **744 px** (1248 − 2 × 21.85 − 44.65
  sleeve − 3 × 14.25 gap − 114 for `.at` − 258 for the five acts), so the phrase
  never truncates, the sleeve is 44.65 px, and each act is a 49.4 px square.
  It does **not** spend it on a third fact: the faint line is one channel at both
  sizes, because a rule that holds at one size and not the other is two rules.
- The two lines are **43.6 px of the desk's row** (18.05 / 1.25 = 22.6 for the
  loud, 15.58 / 1.25 = 19.5 for the faint, 1.5 of gap), and the sleeve's 44.65
  is what makes the row tall — so the words cost the bar nothing at either size.

### 12.4 Every state, drawn

Each row carries the same four answers: **the loud line, the faint line, the
`.at` column, the acts.** The words are §12.5's; the drawings are the hand's
(the desk's are the same, in one row).

#### 12.4.1 Bed only, playing or paused — `Sour Candy / Chromatica · Lady Gaga / 1 of 6`

The drawing in §12.2, top. Paused changes two things and no words: the glyph is
`▶` and the hairline stands still.

#### 12.4.2 A picture over a playing bed

§12.2's second drawing. `loud` = the song, `faint` = `a picture over the music`,
`.at` = the bed's, acts = the bed's + `✕`.

#### 12.4.3 A note over a playing bed

```
│ ┌────┐ Sour Candy                      0:47 / 2:38      │
│ │ ▢  │ a note over the music                1 of 6      │  the blank sleeve
│ └────┘        ⏮    ❚❚    ⏭          ▭    ✕              │
```

#### 12.4.4 A slideshow — a reel, which is a bed with no clock

```
│ ┌────┐ Hall                          (no clock)         │  the list named it
│ │ ▨  │ a slideshow                          2 of 5      │  what it is, where it is
│ └────┘                                    ▭    ✕        │  no ⏮ ❚❚ ⏭: nothing to press
```

- `.at .place` carries `2 of 5` with **no clock above it** and no seek: a reel's
  own clock is `REEL_MS` = 8 s per item, and that clock is the room's, not the
  bar's. So the column's second line stands alone, right-aligned, which is the
  only state in which `.at` has one line.
- The `✕` takes the reel down as **one thing**: the cast *is* the reel, so the
  act is one press, not one per picture.

#### 12.4.5 A film — the exclusive channel, which owns the clock

```
 390 ──────────────────────────────────────────────────────
│▒▒▒▒ the film's own progress (2 px) ▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒│
│ ┌────┐ Aurora                         0:13 / 1:40       │  the film: named, clocked
│ │ ▥  │ the music, paused                    (no place)  │  the bed: one word
│ └────┘       −10    ❚❚    +10        ▭    ✕             │  the film's own transport
└─────────────────────────────────────────────────────────┘
```

- **The bed appears, and it appears as one word.** `the music, paused` — not its
  name, because a paused channel has no clock and a channel with no clock is not
  named (§12.1). What a hand needs is *why the sound stopped*, and it is one
  word long.
- **The place is empty** (§7.3's own rule: the bed is paused under a film, so
  `1 of 6` would number an album nobody is hearing). `data-place` is `""` and
  `.at .place` draws nothing — the desk's `.at` is then the film's clock alone.
- The film's sleeve is its poster (`poster_url({id, kind: "video"})`), the
  `−10/+10` labels are the built `Back 10 seconds`/`Forward 10 seconds`, and the
  `✕` takes the film down: a `dismiss` writes `show: null` and nothing else
  (`cue_acts.js`:280-281), so what was under it stands as it stood.

#### 12.4.6 A cast over a stopped or empty bed

```
 390 ──────────────────────────────────────────────────────
│ ┌────┐ a picture on the screen                          │  the only thing up
│ │ ▨  │ nothing playing                        (no clock)│  the bed's channel, empty
│ └────┘                              ▭    ✕              │  let go, take it down
└─────────────────────────────────────────────────────────┘
```

- **`on the screen`, not `over the music`** — there is no music. That is the one
  new string this pass adds (§12.5), and it is `present_said_of`'s third input:
  whether the bed *holds* a body, not whether the bar has something to press.
- **`.at` is empty** (no clock, no place) and therefore gives its 100 px back to
  the words: `.what` measures 286 px here.
- **`nothing playing`** is `state_said`'s third word, not a fourth spelling —
  the same three words the card and the room's row already use.

#### 12.4.7 Landing — a screen picked a beat ago

```
│ ┌────┐ Kitchen                                          │  the screen's name *is* the news
│ └────┘ waiting for the screen…                          │  LANDING_SAID, verbatim
│                                          ▭              │  the let-go
```

Built, and kept: the fail it was written for was `landing` falling back to the
palm's own last song. The `▭` is the only act, because there is no reading yet.

#### 12.4.8 Quiet — the screen went silent under the hand

```
│ ┌────┐ Kitchen                                          │
│ └────┘ The screen went quiet.                           │  QUIET_SAID, verbatim
│                                          ▭              │  let go (and play here)
```

`$bar.palm` decides whether the door says *let go and play here* — built, and it
stays the door's own word, never a second button.

#### 12.4.9 An act in flight, and an act the screen did not take

```
│ ┌────┐ Sour Candy                      0:47 / 2:38      │
│ │ ▨  │ sending…                             1 of 6      │  PENDING_SAID
│ └────┘        ⏮    ❚❚    ⏭          ▭    ✕              │
```

- **The sentence takes the faint line, and the phrase yields to it.** That is
  the one ordering rule the faint line needs: a transient sentence is news, a
  standing phrase is context, and at 186 px two of them are the owner's *two
  facts in one line* again. What the line gave up, **the sleeve still holds** —
  the picture is right there, so the phrase can stand aside for a beat.
- **The sentence sits on the channel whose act it was.** `cue.js::pending_of`
  already carries the verb; one pure function says which line it belongs to —
  `cue_said.js::act_channel` (`:148-150`) names the faint acts and nothing else:
  `FAINT_ACTS = ["present", "dismiss"]`, every other verb — `load`, `play`,
  `pause`, `seek`, `skip`, `stop`, `release`, `clear`, `present_toggle`,
  `present_step`, `name`, `pin`, `pose` (`cue_acts.js::act_of`:133) — rides the
  loud line's channel. A lost `dismiss` said on the song's line would be the same
  bug in a smaller font.
- `the screen didn't take it` (`LOST_SAID`) is the same slot, one beat later, in
  `--tone-bad`. So is `won't play: …` (`error_said_of`).

#### 12.4.10 Nothing at all — a screen at its gear, and a screen at a home that is not the gear

```
│ ┌────┐ Kitchen                                          │
│ └────┘ home: the gear                                   │  home_said_of, verbatim
│                                          ▭              │
```

Built; the only change is that the loud line is the screen's name and **never a
record's title** (the bug that read `jokik_tajas · jokik_tajas`, fixed in
`bar$`'s `word`). A screen resting on a pin says `home: an album` / `home: a
picture` from the same table, and a picture at home draws its own sleeve.

**The build had this one row the other way round** until §12's first pass: the
bar drew `home: the gear` as its loud line and the screen's name on the faint
one (`on_bar_of`'s early return). The rule above is what `channels_of` now
builds — the loud name is the screen's and `home_said` is the faint line — and
this row is the record of the fix, not of what stood before it.

#### 12.4.11 A playlist bed with a tail

```
│ ┌────┐ Slack Tide                    1:12 / 3:14        │
│ │ ▤  │ Night Ferry · Mira Vane        2 of 9 + 1        │  one place, one home
│ └────┘        ⏮    ❚❚    ⏭          ▭                │
```

Unchanged: the place is `place_of` clamped to the list, `+ 1` is the tail's count
(§3.9), and a film or a still has no place at all.

#### 12.4.12 Another hand holds it

```
│ ┌────┐ Sour Candy                      0:47 / 2:38      │
│ │ ▨  │ Held by ruben — a press takes it over.           │  claim_said, verbatim
│ └────┘        ⏮    ❚❚    ⏭          ▭    ✕              │
```

The relationship's sentence **replaces** the phrase (same slot, same rule as
12.4.9), and every press still acts: a press takes the screen over (§7.4).
`Another hand took the screen.` is the same slot, one beat earlier.

#### 12.4.13 The whole matrix, in one place

| the state | loud line | faint line | `.at .clock` | `.at .place` | the acts | the `✕` |
|---|---|---|---|---|---|---|
| a bed, playing or paused | the track's tag | `album · artist` | `0:47 / 2:38` | `1 of 6` | the bed's | — |
| a picture over a playing bed | the track's tag | `a picture over the music` | the bed's | the bed's | the bed's | `✕` |
| a note over a playing bed | the track's tag | `a note over the music` | the bed's | the bed's | the bed's | `✕` |
| a slideshow over a playing bed | the track's tag | `a slideshow over the music` | the bed's | the bed's | the bed's | `✕` |
| a reel, as the bed | the item's title | `a slideshow` | — | `2 of 5` | the door only | `✕` |
| a film | the film's name | `the music, paused` | the film's | — | `−10 ❚❚ +10` | `✕` |
| a film, no bed | the film's name | `nothing playing` | the film's | — | `−10 ❚❚ +10` | `✕` |
| a still, no bed | `a picture on the screen` | `nothing playing` | — | — | the door only | `✕` |
| a pinned picture | the track's tag | `a picture over the music` | the bed's | the bed's | the bed's | **—** (a dismiss cannot take a pin down, §7.5) |
| landing | the screen's name | `waiting for the screen…` | — | — | the door only | — |
| quiet | the screen's name | `The screen went quiet.` | — | — | the door only | — |
| an act in flight / lost | (unchanged) | the sentence, in the act's channel | (unchanged) | (unchanged) | (unchanged) | (unchanged) |
| another hand | (unchanged) | the relationship's sentence | (unchanged) | (unchanged) | (unchanged) | (unchanged) |
| nothing at all | the screen's name | `home: the gear` | — | — | the door only | — |

### 12.5 The copy, and why each sentence is true for every kind

The words are the whole design, so they are a table with the function that spells
each one — a surface that retypes one of them is the bug this section exists for.

| the state | the words | who says it | true for a picture | a note | a film | a slideshow |
|---|---|---|---|---|---|---|
| a bed's provenance | `Chromatica · Lady Gaga` | `on_bar.local` (the page's tags) | — | — | — | — |
| a still over a bed | `a picture over the music` | `present_said_of` (`bed_under` + the bed holds a body) | ✓ | — | — | — |
| a note over a bed | `a note over the music` | ditto | — | ✓ | — | — |
| a slideshow over a bed | `a slideshow over the music` | ditto (`word_of("reel")`) | — | — | — | ✓ |
| a film | `the music, paused` | `state_said` wrapped: `<channel>, <state word>` | — | — | ✓ | — |
| a still, nothing under it | `a picture on the screen` | `present_said_of`, third input | ✓ | ✓ (a note on the screen) | — | ✓ |
| a page / a sentence, nothing under it | `a page on the screen` / `a sentence on the screen` | ditto (`word_of`) | — | — | — | — |
| nothing under anything | `nothing playing` | `state_said` (the card's three words) | — | — | ✓ | — |
| a screen at its gear | `home: the gear` | `home_said_of` | ✓ | ✓ | ✓ | ✓ |
| landing | `waiting for the screen…` | `LANDING_SAID` | ✓ | ✓ | ✓ | ✓ |
| quiet | `The screen went quiet.` | `QUIET_SAID` | ✓ | ✓ | ✓ | ✓ |
| an act on its way | `sending…` | `PENDING_SAID` | ✓ | ✓ | ✓ | ✓ |
| an act nobody took | `the screen didn't take it` | `LOST_SAID` | ✓ | ✓ | ✓ | ✓ |
| a takeover | `Another hand took the screen.` | `TAKEN_SAID` | ✓ | ✓ | ✓ | ✓ |
| a holder | `Held by ruben — a press takes it over.` | `claim_said` | ✓ | ✓ | ✓ | ✓ |
| a refusal | `won't play: the element refused it` | `error_said_of` | — | — | ✓ | — |

**What is deliberately *not* in the words.** No file name (`tavla_f953e2a2-….png`,
`15 18 (Acoustic).flac` when the library cannot name it), no device id, no
`2:42` beside a clock that is not that thing's, and no fourth spelling of the
screen's three states. Every string above already exists in `cue_said.js` except
the `… on the screen` forms, which are the *same* phrase built from the same
`word_of` word with the bed's own answer (`holds: none`) instead of a second
sentence.

### 12.6 The height budget

**This design costs the bar 0 px, and that is the point of it.**

| the fact | at 390, px | at the desk, px |
|---|---|---|
| the loud line, 0.95 em / 1.25 | 20.2 | 22.6 |
| the faint line, 0.82 em / 1.25 | 17.4 | 19.5 |
| the gap between them, 0.08 em | 1.4 | 1.5 |
| **the words, together** | **39.0** | **43.6** |
| the sleeve (what sets the row's height) | 39.95 | 44.65 |
| **the bar's head, measured** | **120.6** | **76.3** |
| **this design** | **120.6** | **76.3** |

The words are **0.95 px shorter than the sleeve at the hand** and **1.05 px
shorter at the desk** — so the two lines live inside the row the bar already has
and the panel's body keeps every pixel §11.3 won for it: **726.7 of the 732.5 px
ceiling at 390**, the queue's nine rows whole (413.69 in a 414 box), and 455.9 px
at the desk.

**What a third line would have cost, in the numbers the frame measured.** A
third 0.82 em row plus its gap is **18.8 px**. At 390 the `.what` block becomes
57.8 px, taller than the sleeve's 39.95, so the row grows with it: the head is
**139.4 px**, the ceiling is fixed (`100% − --gear-notch-h − 12px` = 732.5), and
the body must give back 18.8 px. It has **5.8 px of slack** (§11.5's measured
726.7 of 732.5), so **13 px comes out of the queue's box** — and because the
ninth row's box ends exactly on the list's bottom edge, **the ninth record is cut
by 13 px** and the scroller and its fade appear. Ten records were nine; that is
the price of a band of nothing under two lines that already say everything.

*The third line is refused. The bar is the bar.*

### 12.7 The panel is gone — and the body was the bed's

**Retired with the second surface** (the owner, 2026-12-03: `apps/rilti/Bar.svelte`:2-12).
The three bullets this section carried — the head drawing the two lines while a
body drew one channel, the body being `own` only, a slideshow's rows *being* the
queue — are the design of a panel the page no longer has (§3.9 and §11's status
note say the same from their ends).

**What is still true, and is why no panel comes back under a screen's bar**: it
could not be built without a second player. `bar$`
carries the screen's session, its index and its length, but **not the bed's
items** (a list's catalogue lives at its owner; the fold caches the one *item*
the screen stands on, `bar.js::bed_at`, per `(kind, source)` — never the list) —
and `$queue$`
is the hand's own queue, which a cast never writes (`@stores/queue::begin_at`
says so and `lit_key_of` relies on it) — a body drawn from it under a screen's
head would be the hand's stale album over the screen's song. So the press a
thumb finds on a picture-over-bed bar is the one act that exists (§12.13 Q9), not
a panel; the lane's `picture` unit records the same finding (`head.pressable:
false`) and this paragraph is its answer. A screen's panel is an M of its own,
and it is not in §12.12's rows.

### 12.8 One fold, three surfaces: the room's bar, the pill, and the corner card

All three draw `strip_of_bar`, so all three draw the pair. What changes is only
**which line each one has room for** — never what a fact means.

**The room's bar is not a pill.** `apps/talebox/Screens.svelte` draws one
`<ScreenRow>` per screen (`:354-355`, the `read` shape) and hands it the two
words `cue.js::words_of` folds (`:126-135`) — the loud name over the other
channel's phrase — so the bar's pair is the same fold and a different drawing.
**`@comps/SoundPill` is the viewer's strip only** (`@comps/Player.svelte`:668;
the shell and home spell no second slot — `sound_pill.test.js`:49-50), and its
`cast` press is drawn but handed to no caller (`SoundPill.svelte`:257-270): the
pill has no door, and the card is the one press away that acts on a screen.

- **The room's head carries the loud name and the faint phrase** — `strong` and
  `span` are `words_of`'s (`Screens.svelte`:166-171): the loud channel's facts
  first, the other channel last, the record's own provenance when nothing else is
  up. The file name leaves by the fold, never by a patch to a component.
- **Neither surface grows an act for the presentation.** The pill's row already
  carries a sleeve, three glyphs, a wave and a clock; a fourth kind of press there
  is the owner's *"ugly"*. The presentation's act on these surfaces is the card's
  `Dismiss`, one press away because the card is the row's own door (§7.13).
- **The screen's own corner line** (`apps/talebox/Vidni.svelte`'s hairline
  cluster, §7.3) is untouched: on the screen the two channels are **never on one
  line** — the picture *is* the surface, and the corner line is the bed's
  (`15 18 (Acoustic).flac · 0:13 / 2:42`, which is why the owner's screenshot's
  right-hand side already reads true).

**The corner cast card** (`apps/talebox/ScreensPanel.svelte` in its popup mode —
the file that was `Cast.svelte`, `ScreensPanel.svelte`:4-11; its rows are
`ScreenRow.svelte`'s `panel` shape, `:276-336`) is the same fold as two rows
instead of a wrapped paragraph:

```
 390 ────────────────────────────── the machine's corner, 22rem = 
│ ✕                                                              │
│ Kitchen                 0:13 / 2:42                            │  loud: the screen's name,
│ playing · a picture over the music                   1 of 6    │  the bed's clock + place
│ ⏮ ❚❚ ⏭                                                         │  the bed's transport
│ ┌────┐ 15 18 (Acoustic)          Cast    Dismiss               │  row 2's one record
│ └────┘                                                         │
│ ⋯                                                              │
└────────────────────────────────────────────────────────────────┘
```

- **The card's loud word is the *screen's* name**, because a card about a screen
  says which screen first (`strip.name`, built); the two channels follow: the
  clock on the first line is the loud channel's with its place, and the second
  line is the screen's state word + the faint channel's phrase. The card keeps
  every `data-cast-*` hook it has (`data-cast-name`, `-clock`, `-place`, `-what`,
  `-over-said`, `-home-said`, `-title`, `-pending`): the **words** do not move,
  only the line they stand on.
- **`Dismiss` keeps its place in row 2** (§7.13) and is the same act as the bar's
  `✕` — one verb, one word per surface, and **two entries of one rule**: the card
  asks `dismissable_of` of a whole stage row (`ScreensPanel.svelte`:825,
  `cue_read.js`:1061), the bar asks `dismissable_facts` of the three facts its echo
  carries (`present`, `home`, the bed — `cue_read.js`:1137-1141), so neither can
  wear a press the other would refuse.
- **Row 1's transport follows the same question as the bar's** (`transport` =
  the clock's, §12.1): a *still* as the bed (a reel) has no play/pause, so the
  card's row 1 is not drawn for it. That is one cell to re-read in the `vidni`
  lane's reel unit — named here, and it is the only place this design reaches
  into §7.13's rows. **Not built in this pass:** B6 is the two *lines* (§12.12),
  and this reach would move a lane cell the pass may not edit; the card still
  draws its transport row for a reel (`{#if !claim?.quiet}`, `$bar.film` else the
  bed's three presses), and it is the one sentence of §12.8 the build does not
  yet obey. The two lines the row was built for are: `.who` / `.clock` / `.place`
  over `.what` / `.over`, with every `data-cast-*` span on the span it always
  was.

### 12.9 The same two facts at their own scale: the viewer's dial and the grid's tile

**The viewer's dial** (`@comps/Player`, `pose="ring"`, kurji's viewer) keeps the
record's clock in its hollow — `21.85 px / 18.05 px` at the desk — and the cast
is **one word beside it**, never a second dial:

```
 1600 ────────────────────────────────────────────────────────────────────────────
│                                                                                │
│                    ╭───────────────╮                                           │
│                 ╱   the dial 319   ╲                                           │
│                │    0:13            │                                          │
│                │    2:42            │   a picture over the                     │  0.85em, --text-muted
│                 ╲   ❚❚            ╱    music · Kitchen                         │  (the card's door)
│                    ╰───────────────╯                                           │
└─────────────────────────────────────────────────────────────────────────────────
```

- The line is `present_said_of` + the screen's name, `0.85 em` (16.2 px at the
  desk) in `--text-muted`, and **it is the door to the card** (`toggle_card`) —
  the pill's own grammar: a press that is not a transport is the way in. It does
  not move when the dial's clock ticks, and it draws no glyph of its own.
- **The dial's own clock is the record's, not the room's** — the viewer is
  looking at one record, and if that record is the bed the two agree. If it is
  not, the dial is still the record's and the line is still the screen's: two
  facts, two places, no lie. `data-played`, `.clock` and the `seek` slider are
  untouched (the `cast` unit asserts the ring).

**The grid's tile** (`apps/kurji/Room.svelte`) has no room for words at all — a
cell is tens of thousands of them, and the tile's own rule is *form carries the
meaning; words are for what a person must read* (`apps/kurji/Thumb.svelte`'s
header) — so it gets the two facts as two **marks**, both of them already spelled
elsewhere:

- **the bed's tile** wears `Cover`'s `lit` ring + the `HEARD` meter — the exact
  two marks rilti's rows wear for `mark_of`, so a grid and a list agree about
  which record is on;
- **the presentation's tile** wears the `SCREEN` path at 0.9 em in
  `--text-muted`, in the cell's own corner (the glyph the bar's door and the
  card's strip already draw) — one new mark in the whole pass, no wrapper, no
  words, no box.

Both read the fold once per render (`mark_of($bar, $queue$, $sound)` and
`$bar.present.record`), not once per cell.

### 12.10 The ink, the dark, the motion, and the 44 px floor

- **No new colour.** The loud line is `--text-bright` (17.7:1 light / 16.0:1
  dark), the faint line `--text-muted` (4.24 / 5.88), the `✕` `--text-muted` →
  `--text-bright` on hover/focus with `--tone-bad` at 14 % as its ground, the
  focus ring `--focus`. The desk's dial and the card are §11.4's table unchanged.
- **Dark is the same drawing**, because every one of those is a token with a
  measured dark value (§11.4) — the only new relation is the `✕`'s hover ground,
  and it is the panel's tail `✕`'s own, in both schemes.
- **No new motion.** The sleeve swaps (`<img>` src) with a 0.16 s opacity ease —
  the same duration the panel's chevron turns in — and `prefers-reduced-motion`
  makes it a cut. The room's own 2 s fade stays the room's.
- **The 44 px floor**, stated because the `✕` had to earn it: the acts row is
  already 2.6 rem = **44.2 px** at the hand and 49.4 at the desk, so the new
  press is born at the floor and no hit area is grown. **The faint line is
  deliberately not a press**: 17.4 px of words inside a 39 px block cannot carry
  a 44 px target without covering the loud line, and a target that steals the
  song's own line is worse than a glyph in the row where the thumb already is.

### 12.11 The lane's cost

`web/e2e/pixels/rilti.mjs` holds the bar's contract, and **every selector in it
keeps its name on the same object**:

| the read | today | after |
|---|---|---|
| `.now`, `data-playing`, `data-index`, `data-tracks`, `data-album` | the transport's record | **unchanged** — the transport's record is now *also* what `data-track` means, which it was not |
| `data-track` | the named record (the picture, when one is up) | the **transport's** record — the song. The `picture` unit (written after this section, #266) visits this state and asserts this **value**; the lane is updated to it — the bed's record, read off the screen's own echo's `bed.index` and the seeded album (§12.15) |
| `data-position` / `data-duration` / `data-place` | the clock channel's | **unchanged**, and now honest: they are the loud channel's in every state |
| `.now .what strong` | the named record | the **loud channel's name** — the song in every state a cell visits; the one cell that visits a picture-over-bed state read the picture's file name before B1/B2 and **asserts the song's title now** (§12.15) |
| `.now .what span` | `album · artist` (+ the sentences) | the faint line: the other channel's phrase, the bed's provenance, or one sentence. Same element, first span of `.what`, same ellipsis ⇒ `BAR_FIT`'s `sub` and its red proof read it unchanged |
| `.now .at .clock` / `.now .at .place` | the clock channel's | **unchanged** |
| `.now .acts button` | the transport's | **unchanged**, plus one `✕` whose `aria-label` names its own act; `bar_holds` reads the boxes as evidence |
| `.now .cover`, `.cover img`, `.cover .blank` | the named record's sleeve | the **presentation's** while one stands, else unchanged — the `picture` unit asserts this very state's sleeve is the picture's own poster at the poster rung (§12.15) |
| `.now .progress > i` | the track's progress | unchanged |
| the panel's `.end` clocks, `.wave .floor`, `data-played`, `aria-valuenow` | — | unchanged |

So: **zero selector edits, zero renames, zero new classes the lane must learn.**
What changes is a *value*, in one state (`a picture over the music`) — and the
fold's own cells (`common/stores/bar.test.js`, `apps/talebox/cue.test.js`) grow
the state table above. **One unit does visit that state**: the `picture` unit
(#266, written after this section) casts a picture over a playing bed and reads
the bar. Its frames still shoot; its clock, place and phrase cells still pass.
Its two cells that asserted the *old* fold — `data-track` is the picture and
`.what strong` is the picture's file-derived name — went red under B1 and B2,
and **the lane is edited to the shipped truth** (§12.15): `data-track` is the
bed's record, `.what strong` is the song's title, the sleeve is asserted to be
the picture's poster, the acts to be five with the `✕` last, and the bar's words
to hold no file name. No selector moved; two values did. The `cast` unit still
passes untouched (it never presents anything).

**One thing this reading turned up, not this pass's to fix**: `vidni.mjs`'s `BAR`
reads `now.classList.contains("remote")`, and `Bar.svelte` never sets
`class:remote` — that half of the read has been false since the class lost its
home. Named here so the next hand checks it rather than believing it.

### 12.12 The ranked rows — what to build first

Size is the implementer's (S ≤ half a day, M ≤ two days). Rank is *how much of
the owner's complaint a row removes per unit of cost*.

| # | the row | what it fixes, in one sentence | the fix, in numbers | the hooks it must not move | cost |
|---|---|---|---|---|---|
| **B1** | **the fold, two channels** — `@stores/bar::bar$`, `cue_read.js::strip_of_bar` | one record cannot be two channels: split `named` into `loud`/`faint`, take the clock from the loud one, and make `transport` the clock's question | `loud: {name, clock, place, playing}`; `faint: {said, kind, act}`; `id`/`track` = the transport's; `cover` = the presentation's when one stands; a still's `transport` becomes `false` | `data-track`'s meaning (it gains one), everything else | **S** |
| **B2** | **the bar's two lines** — `apps/rilti/Bar.svelte` | the picture's file name stops being the loudest word in the player | `.what strong` = the loud name; `.what span` = the faint line; the sleeve = the presentation's while it stands; 0 px of height | `.now .what strong/span`, `BAR_FIT`, `data-*` | **S** |
| **B3** | **the presentation's one act** — `Bar.svelte` + `dismissable_of` | a hand can take a picture off the screen from the bar it is listening on | one `✕`, 2.6 rem (44.2) at the row's end, `--text-muted` → `--text-bright`, `--tone-bad` 14 % ground, title `Take the picture down` / `Take the note down` / `Take the slideshow down` / `Take the video down` | `.acts button` (one more, none moved) | **S** |
| **B4** | **the copy's third input** — `cue_said.js::present_said_of` | `over the music` is a lie when nothing is under it | a third input — whether the bed **holds** a body — choosing between `over the music` and `on the screen`; the four existing strings do not move | the `vidni` lane's four `over_said` assertions | **S** |
| **B5** | **the room's bar and the pill** — `apps/talebox/Screens.svelte` | the same pill says the picture's name on one surface and the song's clock on the next | `words_of`'s pair on the `read` row (`:166-171`) — the loud name over the other channel's phrase; the file name leaves by the fold (`mark_of`/`on_bar_of`, `bar.js`:420-500) | `data-play="pill"`, `data-pose`, the bare branch's rule | **S** |
| **B6** | **the corner card's two lines** — `apps/talebox/ScreensPanel.svelte` (then `Cast.svelte`) | five facts in one wrapped paragraph are unreadable at 374 px | two rows: `.who`/`.clock`/`.place` then `.what`/`.over`; every `data-cast-*` span keeps its name | all `data-cast-*` | **S** |
| **B7** | **the sentences follow their act** — `Bar.svelte` + one pure `act_channel` | a lost `dismiss` said on the song's line is the same bug, smaller | `pending_of`'s verb → the line; the phrase yields to the sentence (the sleeve keeps the fact) | the card's `data-cast-pending` / `data-cast-pending-title` (the bar has no `data-pending` of its own) | **S** |
| **B8** | **the dial's line and the tile's two marks** — `@comps/Player`, `apps/kurji/Room.svelte` | the viewer never says what is on the screen, and the grid never says what is on at all | one `0.85 em` line under the dial's hollow (the card's door); the tile's `lit` ring + `HEARD` meter for the bed, one `SCREEN` glyph for the presentation | the ring's `.clock`/`data-played`, `Cover`'s `.cover/.blank/.mark`, `data-vt` | **M** |

**The five I would build first: B1, B2, B3, B5, B6** — the fold and the four
surfaces the owner is actually looking at (his screenshot is B1 + B2 + B5), all
S, none of them moving a lane selector, and together they remove the whole of
"two facts in one line, neither honest". B4 rides with B1 (its strings are how
B1's `faint` is spelled); B7 is ten lines and lands with B3; B8 is the pass's
only M and it is the only row that touches two apps.

**Built (2026-12-03): B1, B2, B3, B4, B5, B6, B7.** B8 was left, as the table
says it would be. What the build cost and what it measured is §12.15; the
places the build does not match this section's arithmetic or reach are named
there too.

### 12.13 The three calls I need the owner's word on

**Q8 — Which line is loud?** This design puts the **song** on top: the transport
and the clock are the song's, so the loudest word must be the one the buttons act
on, and a picture's name over a song's clock is the screenshot that started this.
*The argument the other way, fairly:* what is on the screen is the **news** — you
already know what you put on, and the bar is where you find out whether the
screen took it. *The answer to it:* the sleeve already carries the news (it is
the picture), the faint line carries the phrase, and the `✕` carries the act; the
loud line is the only place the transport can be honest. **Silence: the song.**

**Q9 — The presentation's act is one `✕` in the transport's row.** Not a word on
its own line (a 17.4 px line cannot hold a 44 px target without covering the
song's name) and not a second door on the room's pill (the card is one press
away). It is drawn only where `dismissable_of` says a dismiss can act, so a
pinned picture wears no dead `✕`. **Silence: one `✕` in the acts row, only when
it can act.**

**Q10 — The still is shown, not named, and the bed's `album · artist` yields to
the cast line.** A picture's or a note's only name today is the file it was
uploaded as, and the house already ruled on that in `@comps/SoundPill` (*"a bar
with nothing to press says what kind of thing is up, never the record's name"*).
So while a picture stands, the faint line is the phrase and the album·artist is
not drawn — the sleeve keeps the album's picture, the place keeps `1 of 6`, and
the panel keeps both words. **The bridge if you want a name:** a `lanli` caption
is a real name (`“the kitchen at dusk” — a picture over the music`), and that is
a later row with a store behind it. **Silence: shown, not named; the album·artist
yields.**

**The owner's answers, as the build took them (2026-12-03): silence on all
three — the defaults stand.** The song is loud (B1/B2), the presentation wears
one `✕` in the acts row and only where a dismiss can act (B3), and a still is
shown, not named, with the bed's `album · artist` yielding to the phrase (Q10).
The one place the build reads the third answer more strictly than the paragraph
above: the note's sleeve is the blank and its *name* is nowhere either, because
a note is chunk's record and has no face at kurji's door (§12.4.3).

### 12.14 What this pass deliberately does not do

- **A third line on the bar.** §12.6's arithmetic: 18.8 px of head, 13 px out of
  the queue, the ninth record cut. Refused rather than ranked.
- **A second transport, or a transport for a channel with no clock.** A slideshow
  loses its play/pause; a film keeps its own; a picture never gets one.
- **Naming a still.** No file names, no librarian captions until `lanli` can be
  asked (Q10). A *list's* item keeps its title (`Hall`), because a list is what
  named it.
- **A mark on the cast's sleeve.** The phrase beside it says which channel it is;
  if the owner's eye wants one, the `SCREEN` glyph at the sleeve's corner is an S
  with no box and no height, and it is named here so nobody adds it silently.
- **A reel's own place on the wire.** The echo's `present` carries `{record,
  kind}` and nothing about where in a reel it is — so a *presented* reel says
  `a slideshow over the music` and cannot say `2 of 5`. A bed-reel can, because
  the place is the session's. The field is a wire change (`db/cue.rs::Present`),
  one M, and it is the only fact this design owes and cannot draw. **The build
  found this reaches one step further than the sentence above:** for a reel the
  screen's echo publishes `present.record`/`present.kind` **empty** (a reel's show
  is a *list*, and `hand.js::publish` copies only the group's record and kind), so
  a presented reel is not drawn as a presentation at all — the bar sees the
  screen's `home` instead. The fold's rule is built and its cells drive it (a
  `present` of `{record, kind: "reel"}` says `a slideshow over the music` and
  `Take the slideshow down`); the wire is `hand.js`'s and is not this pass's.
- **The card's three rows, the room's row, the screen's corner line, the
  inspector's own column** — all §7's and §11's, and none of them moves except
  where 12.8 says one word does.

### 12.15 What the build measured (2026-12-03)

**B1–B7 are built.** The `picture` unit of the `rilti-albums` lane was run for
this pass — `node web/e2e/pixels/shoot.mjs --flow rilti-albums --only picture
--out .tmp/pixels/twochannels` — with its two cells that *wait on and assert the
old fold* relaxed locally and the file restored afterwards (no lane file was
edited by that run: `git status web/e2e/pixels` was empty then; the lane's own
update landed after it, §12.11). The shot is a picture cast over a
playing bed; the words below are what the bar drew.

| the read | before (#266, the old fold) | after, 390 | after, 1600 (the desk) |
|---|---|---|---|
| the bar's height | 115.6 / 76.3 | **115.6** | **76.3** |
| `.at` | 80.7 / 90.1 | **80.7** | **90.1** |
| `.what` | 204.8 / 840.7 | **204.8** | **782.5** |
| `.what strong` | the picture's file name, truncated | `Windward` (the song's tag) 16.15 px | `Windward` 18.05 px |
| `.what span` | `a picture over the music · Mira Vane`, 205/205 (zero slack) | `a picture over the music`, 156.5 px in 204.8 (**48.5 px slack**) | same phrase, 174.9 in 782.5 (**607.1 px slack**) |
| `.at .clock` / `.at .place` | the song's `0:00 / 0:02` / `1 of 9` | the song's, unchanged | the song's, unchanged |
| the sleeve | the album's | the picture's (a landed `image/webp` at `max=500_2`) | the picture's |
| the acts | door ⏮ ❚❚ ⏭, no ■, no ✕ | door ⏮ ❚❚ ⏭ ✕ (44.2 px each) | door ⏮ ❚❚ ⏭ ✕ (49.4 px each) |
| the panel's head | a `span` | a `span` (`pressable: false`) | a `span` |

**The height is 0 px of change, and the numbers say where the design's
arithmetic was wrong.** §12.2 put `.what` at 186 px and `.at` at 100 at the hand;
the built bar draws `.at` at 80.7 and `.what` at 204.8 — the clock's own type
(`1.14 × 0.86 em`, F15) and the sleeve's `2.35 em` are the numbers that set the
row, not the 39.95/100/186 the section added up. At the desk §12.3 put `.what`
at 744 and `.at` at 114; the built `.at` is 90.1 (the same clock), `.what` is
782.5 — and it is **58.2 px narrower than before** because the ✕ is a fifth
49.4 px act in the row, which is the one width this pass spends. The phrase's
slack is the gain Q10 bought: at 390 the old line carried the phrase *and* the
artist at exactly 205/205 (zero slack, one character from an ellipsis); the
phrase alone has 48.5 px of room, and at the desk 607.1.

The lane's own two stale cells — `data-track` is the picture, `.what strong` is
the picture's name — went red on the first run and green under the new rule on
the second; they read the *values* B1/B2 change, not a selector. **The lane is
now edited** (§12.11): the `data-track` cell asserts the **bed's** record (the
screen's own echo's `bed.index` resolved against the seeded album), the loud
line the song's title, the sleeve the picture's poster, the acts five with the
`✕` last, and the bar's words hold no file name. A re-run of the unit on this
state is the lane's own green. The `picture` unit's own panel finding stands: the
head is a `span` and the body is absent — §12.7's answer.

**Deviations from §12.4's drawings, as built:**

- **§12.4.10 was wrong about the build.** It said the loud line was already the
  screen's name; the bar drew `home: the gear` loud and the screen's name faint.
  `channels_of` builds the rule above now, and §12.4.10 records the fix.
- **A presented reel is not drawn at all** — the echo publishes no record and no
  kind for a list show (see §12.14). The fold's rule and its cells exist; the
  wire is `hand.js`'s and not this pass's.
- **A pinned picture is the one state where the loud line is the phrase** even
  though a record is pinned: nothing plays, so `a picture on the screen` over
  `nothing playing` is the honest pair, and the `✕` is absent (§12.13 Q9).
- **The card's transport row for a reel** is still drawn (§12.8); leaving it is
  this pass's one deliberate omission inside the card, named there.
- **The sentence's line** (§12.4.9) is built as `act_channel`: a transport's
  sentence rides `.what strong` after the name (the name never yields), and the
  presentation's takes the faint line, where the phrase yields to it. The
  narrow reading — every sentence replacing only the *phrase* — would have put a
  lost `dismiss` on the song's line again, which is the bug B7 exists for.

### 12.16 The layouts rilti reuses (2026-12-03)

The owner, looking at Play, Artists and Playlists side by side: *“these 3 pages
seem disconnected like if they're all a different thing… the things above the
nav buttons keeps changing in height and the layout of the pages themselves
feels like a completely different thing, we need to settle on some layouts and
keep re-using them throughout ritli.”*

**What the three rooms were drawing** — §11.6 T6's bill, as built:

| the band, top down | Play | Artists | Playlists |
|---|---|---|---|
| the title line | the h1 alone | the h1 + the kinds (44 px presses) | the h1 + the `＋ New list` pill |
| the line under it | the ranker's lede | **nothing** (T6 took it) | the family's sentence |
| a band of its own | — | the search field, **under the places row** | — |
| the places row | a plate whose count line was absent, so its box was shorter | a plate, count at an absolute `bottom` | the same, count landing outside the plate |
| the content starts | after two bands | after three | after two |

Three heights above the same nav — and the field's 44 px plus the column's
`1.15em` gap is ~62 px at a 16 px root, which is the whole of the third — one nav
whose count left its plate on one room and held it on another, and the plates
themselves at two heights because a place without a count (*Play*) drew a
shorter box. That is the “different thing”.

**The settled set — four layouts, and every screen is one of them:**

- **L1 · a room** (Play, Artists, Playlists): a **title band** of `2.6rem` (the
  h1 at the left; the tab's furniture at the right — the `＋ New list` pill on
  Playlists) · **one tool line** of `2.6rem` (the tab's sentence, or the
  library's search on the artist's root) · the page's one hairline · the places
  row · content. The artist's root has one band more, and it is **the kind
  switch standing under the places row, centred** — the room's level belongs
  with the rows it switches (the owner's word on its old place on the h1's
  line: *“these artists/albums/tracks at the top is dumb, put it underneath of
  the play/artists/playlists nav”*), drawn as the nav's own grammar a size down:
  a pressed plate at `2.1rem` with `0.75em` words, against the nav's `2.6rem`
  and `0.82em` *(“same vertical position and rough look, though smaller height
  of row and font size as the big nav items above”)*.
- **L2 · a place's page** (an artist, an album, a list): the face — sleeve, name
  and one fact line (`§3.3`, §11.6 T3) — the same hairline, the same places row,
  content. Unchanged here: it already had one shape.
- **L3 · a shelf** (a grid of sleeves with a name and its facts): the artists
  root's cards, an artist's albums, a search's matches, the picker's grid —
  `Drill.svelte`'s `.shelf`, drawn once and used four times.
- **L4 · a row** (a sleeve, a name, its facts, one press): the rail
  (`Play.svelte`'s `.shelf.rail`), the family's lists (`Lists.svelte`'s
  `.lists`), a list's records (`ListPage.svelte`), an album's songs
  (`Tracks.svelte`'s `.songs`). **Same grammar, four files** — and the one that
  has drifted: only the lists draw themselves as plates (`--background-alt` and
  a ring), the rail's rows are bare, and the songs carry a track number the
  other three have no place for. Which of the four *is* the row is the owner's
  call, not a pass's edit.

**What this pass changed** (one file, `apps/rilti/Index.svelte`; no lane
selector, no new component):

1. The header is **two bands of `2.6rem` on every room** (`.head`,
   `header > p`, `header > .find`), so the hairline — and everything after it —
   lands at one height whatever the tab.
2. **The search moved out of a band of its own** under the places row and into
   the room's tool line, where the sentence stood. On Artists that sentence was
   the library's numbers in a row, which the kinds already say; on a waiting or
   refused shelf the sentence is what the band draws, at the same height.
   `class:root` and its desk rules (which lifted the field beside the h1 at
   40rem) went with it: the field is one place at every width, capped at the
   drawing's 20em at a desk.
3. **The plate is the button, and the count rides inside it.** The count used to
   be a sibling of the button because §9 found a lens by its whole
   `textContent` — and the plate was drawn on the button while the count hung at
   an absolute `bottom`, so the two were measured apart (§11.6 T2 was the third
   patch on that seam). The owner then asked the question that ends the whole
   arrangement: *“why's the tap area of the nav items just the text even tho
   when they're selected it shows the actual div size of them?”* — a plate you
   only see under the active tab is a target you cannot aim at. So the wrapper
   (`.lens-box`) is **gone**: the button is the plate, drawn on all three — a
   very faint `color-mix(in srgb, var(--text-muted) 7%, transparent)` at radius
   8px, 14% on hover, `--background-alt` + a hairline ring when active — with its
   target equal to its size, and the nav reading *mark, word, number* on one
   line. The lane now reads a lens's word from `.word` (`rilti.mjs`'s `lens()`
   helper and its header eval), so the number is out of every lookup's way.
   Play's plate has no count and is the same height because every plate is one
   row.

**Second word, same session:** the kind switch came off the h1's line, stands
centred under the places row, and wears the nav's grammar a size down — a plate
per word, drawn like the nav's (faint, 14 % on hover, solid when active) instead
of the 2 px `--selection` rule. The title band is one band on all three rooms
after it (Artists has no furniture of its own), and the switch is a row of the
content's own — `2.1rem` presses, `0.75em` words, the active one at 700, gone
while a search asks its one question (§3.2b). §11.6 T6's saving was real but it
was taken out of the wrong band: the header is the room's, the switch is the
level's.

**A cast's wave had no peaks** (the owner, 2026-12-03: *why does our player
have no peaks when attached and playing a song?* — the bar drew the sleeve, the
name, the transport and a bare hairline where the wave should be). The bug is
older than this pass (`HEAD`'s bar asks the same question): the peaks ask was
`queue_item.id`, and `queue_item` is `own && current ? … : null` — while a hand
is attached **its own queue is untouched** (`@stores/queue::begin_at`: a start is
the screen's, not the palm's), so `own` is false, the item is `null`, the ask is
`""`, and `@stores/peaks` answers `null` without asking anything. The ask is now
`on_bar.id` — the record the room is on (`@stores/bar::on_bar_of`, the same id
the bar's `data-track` wears, and **the bed's own item when the bed is a list**,
which is what #275 made resolvable) — with the hand's queue item kept as the
fallback for a page that has not bound the bar yet. A film's or a still's id gets
the door's honest `null` and the hairline stays; the seek still works, because
the wave's clock is `face.secs` or the transport's own duration.

**The sleeve and the name were half-opacity on a cast** (the owner's next
question: *why is the name/cover lower opacity when attached?*). This one **is**
this pass's: the rewritten row wrapped the sleeve and both lines in
`<button class="open" disabled={!open_say}>`, and `open_say` needs `own` — the
hand's own queue — which is false while a screen takes the start. A
`<button disabled>` dims everything inside it at the UA's own opacity, so the
sleeve and the words went to roughly half while every other surface of the bar
was correct. The element is now `HEAD`'s own shape, `<svelte:element this={open_say
? "button" : "span"}>`: a press where there is a page to open (with `role` and the
hover wash) and the same box as a `span` where there is not — a control that
cannot act is not a control, and it must not be *drawn* as one either.

**…and the two states were two heights** (the owner, next: *why does the
attached/detached bar has different heights in player strip? one 59.8 the other
64.5 px?*). The same box, one rule further: `.open`'s sleeve is `2.35em` and its
two lines `1.05em`/`0.9em` — all of *its* font-size — and a `<button>` does not
inherit a font. `HEAD`'s `button.what` carried `font: inherit`; the rewrite's
`.open` did not, so the `button` state (detached) measured its sleeve and words
against the UA's 13.33 px while the `span` state (attached) measured them against
the page's `min(15px + 0.25vw, 19px)` (≈18.2 at 1280): `.open` is `2.8875em`,
so 52.6 px inside 64.4 with the inherited font and 38.5 px inside 59.1 with
the UA's — the acts' `2.6rem` (47.3) then rule the row in the second case, and
the two numbers are the owner's 64.5 and 59.8. `font: inherit` is on `.open`
now: one row, one name size, at every pose. (The detached name was also drawing
at ~14 px instead of ~19 px — the same missing line.)

**The sleeve's door is the bar's, not the hand's** (the owner, right after:
*detached the album/title is tappable and attached it isn't… fix that both
should be tappable*). §12.16's own rule was the bug: the door was `own &&
$queue$.key`, and `own` is false whenever a screen has the start — so the half of
the bar a person most wants to press went dead exactly when the room was
playing. The key is now the bar's own: this hand's queue while the bar is its,
else the room's **session** (`strip.session`, `kind:key`), which is the same key
`data-album` already wore. `Index.svelte`'s `bar_open` reads it — an album opens
where an album's page lives, and a **list opens its own page** (§3.6) now
instead of a press that landed nowhere. A film or a lone record names no key and
the sleeve is a `span` there, as it should be.

**The numbers went up into the peaks** (the owner, 2026-12-03: *push up those
numbers into the seeker/peaks — they're not interactive anyway*). `.at` is no
longer a line of its own under the wave: it is absolutely positioned inside
`.progress`'s band, tiny and tabular, with a soft ground-halo because the peaks
pass under it (`pointer-events: none`, so the band is still the seek). The line
it frees is the room's: **`Playing on <screen>`** sits at the band's left end —
and **only when the screen has a name**. `attach$` is written by
`hand.js::attach` with the screen's name as its fallback (`row?.name || key`,
`hand.js`:687-690; `bar.js`:104 only declares the empty shape), so the id is
filtered out (`named !== device`, `Bar.svelte`:293-304): a room nobody named says
nothing rather than small letters. Net: no new height, and the bar is one
numbers-line shorter.

**The numbers' end follows the sentence** (the owner, next: *i don't know how i
feel about these numbers on the right without the Playing on <dev> line… the
numbers only look good on the right with the playing on text there*). They are
**centred while they are the band's only sentence**, and `.at.side` moves them
flush to the right end whenever `Playing on` is there — the slide is the same
`left`/`translateX` pair in percentages, so it keeps the numbers' own width, and
it runs over 0.3 s on attach and on detach (the name arrives with a 0.3 s fade,
and reduced motion changes ends without travelling).

**The hue from the sleeve now is the sleeve's** (the owner: *fix hue on player
background from cover thumb image once and for all… its never worked properly*).
Two real bugs, both since 2026-11-24: the stale guard compared the remembered
**id** (`tint_for = cover`) with the sampler's **path** (`src`), so every sample
returned before computing anything and `--bar-tint` stayed empty for the bar's
whole life; and the angle was the **HSL** hue of the averaged RGB while the CSS
spends it as an **OKLCH** hue (`oklch(0.55 0.08 var(--bar-tint) / …)`) — a
yellow sleeve's 60° is orange in OKLCH. The pixels are averaged in **Oklab** now
(two chroma vectors; their angle is the number the CSS wants, the vector's
length is the grey test) and the inline `--bar-tint` is written only when there
is a hue (`tint || null`): an empty custom property made
`var(--bar-tint, 250)` substitute nothing, which invalidated the whole
`background` and took the bar's ground with it.

**The scrub is a press, on both channels** (the owner, 2026-12-03: *that
scrubber/peaks in a strip … not moving in subsecond increments smoothly*). The
rewrite left `on:seek={(e) => own && seek(e.detail)}` — the hand's element and
nothing else — so on a **cast** bar dragging the peaks dropped every seek and the
wave only moved when the screen's own echo landed, one second at a time. The
strip's seek now goes through the same fold as the arrows
(`@stores/screens::bar_seek` → `press.js::press_act`'s `seek`): this hand's
element while the bar is the palm's, **an act at the screen while it is the
screen's**. A drag is not sixty writes: the cast road sends one act per 90 ms and
always the last one (the wave's `scrub` false), while the local road sends every
move — the element is right here, and the wave must sit under the finger. The
bar's old `scrub_down`/`scrub_move`/`scrub_up` (a second scrub road that nothing
called) are gone. **And the screen's half applies a hand's seek at its face
value** (`screen.js`: the 1.5 s stride the *echo* uses was swallowing a drag's
fine steps until they jumped; a second with no sample anchor is a person's
intent).

**What it does not do:** L4 stays four files (above); and the desk's three
column schemes — the rail beside its facts on Play, the shelf's `auto-fit`
cards, two columns of list rows on Playlists — are each their layout's own, not
three variants of one that wants settling.

### 12.17 The card, and every block is a list of them

The owner, on §12.16's four L4 files: *“make everything a list of cards of the
same rough size, something similar to the sizing of each card in playlists.”*
§12.16 left the row in four files and asked which one *is* the row. This is the
answer: `Lists.svelte`'s row is the card, every content block in
`apps/rilti` is a vertical list of it, and the old grammars (square tiles, a
hero lead, a horizontal strip, hairline records, `column-count`) are deleted
rather than overridden.

**The card, as built** — the numbers are `Lists.svelte`'s, and the two that are
not are named at the end:

| part | as built |
|---|---|
| the plate | `padding: 0.55em 0.65em`, `border-radius: 10px`, `background: var(--background-alt)`, `box-shadow: inset 0 0 0 1px var(--border)`; on-state = the ring swapped to `var(--serration)` |
| the leading slot | a `Cover.svelte` sleeve in a **2.9em** box, `border-radius: 7px`; or, for a record, a **1.8em** number/meter column |
| the text column | the name at **1.02em**/600/`--text-bright`, over the facts at **0.82em**/`--text-muted`; both `overflow: hidden` + `text-overflow: ellipsis` + `nowrap`, so a long title never widens the card |
| the third line | **0.92em**/`--text-main`, italic — only where the block owns a sentence (Play's `why`) |
| the trailing slot | a `2.6rem` press (`⋯`, `＋`, the reveal's chevron) or a time |
| the height | 2.9em of sleeve + 1.1em of padding = **4.0em**; a record's card has no sleeve, so it takes the 2.6rem press floor |

**`Cover.svelte`'s innards are em-sized for a tile** (the blank disc at 2.6em,
the heard-meter at 1.9em). In a 2.9em sleeve the sleeve's `.cover` takes
`font-size: 0.55em`, so the disc is 1.43em of the box and the meter reads as a
corner badge — the rule every card file now says, `Lists.svelte` included, so
the six sleeves on Play are one sleeve.

**The list**, in every block: `margin: 0; padding: 0; list-style: none; display:
flex; flex-direction: column; gap: 0.6em`. At **`min-width: 40rem`** — the house's
desk line (§11.6 T5) — a block in the page's own column (`.page`'s 68em measure)
becomes `display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap:
0.6em 1.1em`: **row-major**, so the reading order is the DOM's order and an
album's 1–9 still reads down then across. A block in a **side column** stays one
column at every width (*Lately* and *Your lists*, both in Play's 24em aside).
**Play's rail is one column at every width**: a ranking reads top to bottom.

**What each block's card carries:**

- **Playlists** (`Lists.svelte`) — the reference, and the row that did not move:
  the sleeve opens the list's page, the middle is the play press (the name over
  `whose · N tracks · length`), `⋯` at the end. Only its desk columns and its
  sleeve's innards changed.
- **Play's rail** (`Play.svelte`) — sleeve (lit on the pick that is playing) |
  the name, the identity line (`artist · N tracks · length`) and the ranker's
  sentence | `⋯`. **The lead is the same card as the rows behind it**: its
  difference is the sentence, not the size (the 6.2em/8em sleeve, the 1.15em/700
  name, the 0.95em reason and the 3.2em right pad are gone). The `⋯` moved from
  an absolute corner into the card's trailing slot.
- **Play's *Your lists*** — the door is the card: plate, 2.9em sleeve, name,
  facts (it was a 2.4em sleeve on no plate).
- **Lately** — sleeve | the name over **one** facts line: the artist and the
  ranker's own *when*, two elements (`by`, `when`) on one line | no press: the
  whole card is the press.
- **The drill's shelf** (`Drill.svelte`: the artists' root, an artist's albums, a
  search's matches) — sleeve (with the album's ▶ on its corner) | the name over
  the artist (an artist's card: over its album count) | `count · length` and the
  `＋`, both in the trailing slot.
- **The drill's flat records** — sleeve | the title over `artist · album` | the
  length and the reveal's chevron.
- **An album's records** (`Tracks.svelte`) — the number (or the meter, when it is
  on) in the 1.8em leading slot | the title | the length and `⋯`.
- **A list's records** (`ListPage.svelte`) — the same card, with the album the
  record came from as its facts line, `⋯` (and the desk's hover arrows) at the
  end.

**Rules this deleted** (not overridden — gone):

- `Lists.svelte`: the desk `column-count: 2` + `column-gap` + `break-inside:
  avoid` + `margin-bottom`.
- `Play.svelte`: `.rail .lead .open` and `.rail li:not(.lead) .open` (two
  paddings, two radii, a 6.2em and a 3.25em sleeve, an 8em desk variant), the
  absolute `.more` and its lead corner, `li.on :global(.cover)`'s double ring,
  `li.on .open`'s tinted ground, `:global(.blank svg)`'s 1.5em override,
  `.shelf.rail`'s `max-width: 52em`, and `.doors`' 0.35em gap with the `.door`'s
  0.35em padding, 2.4em sleeve, 0.95em name and two background tints (the plate
  lifts on hover instead).
- `Lately.svelte`: the strip's `overflow-x: auto` scroller and `overscroll-behavior-x`,
  `.strip li { flex: none; width: 5.5em }`, the whole
  `@media (min-width: 42rem)` 4-up grid of 5.5em sleeves, `li.on :global(.cover)`'s
  ring, and the three 0.78/0.72/0.72em sizes.
- `Drill.svelte`: the `auto-fit` shelf grid (`repeat(auto-fit, minmax(15.5em,
  24em))`) with its `justify-content: start`, `.shelf li`'s column direction, the
  sleeve's 2.75em absolute ▶ and its two transforms, `.foot .keep { margin-left:
  auto }`, the `.tracks` `max-width: 46em` and its two-column row grid, the
  `.track`'s min-height, padding and two hover washes, and both `li.on` tints.
- `Tracks.svelte`: the `border-top` hairline and its `:first-child` exception,
  the desk `columns: 2` / `column-gap: 2em` / `break-inside: avoid`, the
  `max-width: 46em`, the row's 0.5em padding, 2.8em min-height and two hover
  washes, and `li.on`'s 7 % ground with its brightened title.
- `ListPage.svelte`: the same hairline and its `:first-child` exception, the
  `max-width: 46em`, the third grid column that held the album's name at
  `max-width: 12em`, the two hover washes, and `li.on`'s 7 % ground.

**Two numbers that are new, and why.** The album card's ▶ is **1.5em** on the
sleeve's corner, not the tile's `2.75em`/44px: a 44px disc is the whole 2.9em
sleeve. The `＋` and the reveal stay at the 2.6rem press floor.

**What a card is not.** It is not a **sheet** (`Menu.svelte`, `Picker.svelte`,
`Library.svelte`) — a surface that takes the focus is not a row that lists a
fact; not **the bar** (`Bar.svelte`'s `.now`, its queue, its panel) — the room's
transport and the bed's channel have their own grammar and this pass does not
touch that file; not the page's **face** (`Index.svelte`'s `.face`), which is a
place's header and not one item in a list; and not the **waiting skeleton**
(`Index.svelte`'s `.plates` still draws §6's four plate boxes where the cards
now stand).

### 12.18 The door is always there, and asking is the corner's list

The owner, 2026-12-03: *make the casting button always be there if there's any
screen (active or inactive) as long as the player is open. And make that screen
icon button in the player be a different (highlighted colour) when attached.
When hitting on it to attach if there's more than one screen active or inactive
it should always ask the caster component to see where to attach to… when the
player isn't open in rilti we'll show the screen button but i want to tune that
button as well make it circular with just the screen icon and the same
behaviour… if there's >1 screen ask which to attach to through the cast
component.* Three surfaces, one question.

**The row reads every screen** (`apps/talebox/cue_read.js::attach_row`, the same
row home draws under *you*). The `active_of` filter is gone: a passive screen is
where the next press plays, so it is offered like any other, and the button no
longer vanishes whenever nothing is audible. No screen → `null`; one →
`Attach to <its name>` (plus that screen's own transport when it is making a
sound); **more than one → `<n> screens` and `act: "card"`**; attached → the same
row named after its screen, and the press lets go.

**The bar draws the row whenever there is one** (`ScreenRow.svelte`'s `.acts …
.attach`:158-173 — the row is `ScreenRow`'s since the dedup, and the bar hands it
the fold; the screen glyph at the acts' 2.6rem): the old `door_row && act !==
"card"` gate is gone, so the >1 case has a button too — and its press hands the
question up (`on_door`) instead of doing nothing. The button wears
`class:on={door_row.act === "detach"}`: the accent's 16 % plate and
`--serration` ink while this hand is on a screen, so *attached* is a colour and
not only a word in the strip.

**The corner is one circular mark** (`common/comps/ScreenDoor.svelte`, rewritten):
`2.9rem`, the `SCREEN` glyph at `1.15rem`, the house's glass — no name, no pill
per screen. It wears the accent while this hand is on a screen (`class:here`,
the `--serration` ring and ground), breathes while one of them is playing, and
its one press is the hold's: attached → let go, one screen → attach, **more than
one → the list**. The list (`.choose`) is the bar's card grammar a size down —
the glyph, the name, a `--serration` dot for a playing screen, the accent plate
for the one you are on — and each row is its own press. `ask()` is exported for
the bar: the bar's own button cannot hold a list, so `Index.svelte` binds the
corner (`bind:this={corner}`), routes the bar's `on_door` to
`const ask_screen = () => corner?.ask()`, and the list opens over the bar. The
corner stands down while the bar is up (`quiet`), but the question still opens
it.

**The gate is the page's, and the door's is its own** (`Index.svelte`:1361):
`<ScreenDoor bar_h={on_air ? bar_h : 0} {hold} quiet={on_air} bind:this={corner} />`
— drawn on every page, and stood down by `quiet` while the bar is up
(`ScreenDoor.svelte`:55: `drawn = marks.length > 0 && (!quiet || asking)`), so
the page never hides the door and the corner keeps no press the bar cannot draw.
There is no `player_open` to gate on any more — *"the player has no panel to be
open any more"* (`Index.svelte`:1347-1349). The compound it replaced —
`{#if !player_open && (!on_air || !door || door.act === "card")}` — was the bug
the owner kept finding: the corner vanished with the player open and the bar's row
missing a screen.

### 12.19 The played window is a dash, not a clip (2026-11-25)

**The owner's eye, and what it was looking at.** "The smoothness of the position
white bar … one pose of the peaks has the smoothness the ring … and the other
doesn't."

**The head is innocent.** Headless chromium, a fresh profile, and each mark
measured as the difference between a frame and the same frame with the mark
hidden — so the number is that mark's own ink and nothing else. The dial's head
turned **0.0725° a step** against an ideal 0.072 (worst departure **0.002 px**);
the strip's head moved **0.1413 px a step** against an ideal 0.14 (departure
0.03 px, and the *same* numbers when its `vector-effect` was swapped for a
0.75-unit weight — so the hairline is not the fault either, *in chromium*: in
firefox the same head was guilty after all, and see the end of this section for
what it was). What *snapped* is
the **played window's edge**, the boundary between the bright half of the wave
and the dim one, which sits under the head: consecutive frames changed **0.56 of
ink in one frame and exactly 0.00 in the six after it**, at two different starts,
while the dial's arc changed 0.10 evenly every frame. Seven frames of stillness
and then a whole column, eight times a second — a judder, and the eye finds it
because it is staring at the mark that marks it.

**Why.** The strip revealed the played ink with `scaleX` on a `<g>` clipped by a
`clipPath`. A clip's edge is rounded to whole device pixels, so the window could
only ever move a column at a time. The dial has no clip: its played arc is a
`stroke-dashoffset` on a mask, and a mask is *painted*.

**The change** is the dial's mechanism, laid flat: the strip's window is a
`<mask>` holding one `<line>` with `stroke-dasharray={W}` and
`stroke-dashoffset={W * (1 - played)}` — one dash of the band's whole width,
covering the band with its `stroke-width={H}`, and only the offset moves per
frame. Measured on the same harness: **0.06–0.07 of ink every single step, 0 of
12 frames with no change at all.** Deleted with the clip: the two `<g>`s, the
`clipPath`, both `will-change: transform`s, and the counter-scale that kept the
wave from stretching — the drawing is never scaled in either pose now, and both
windows are read the same way (`web/e2e/pixels/rilti.mjs`).

**And then the head itself** (the owner, in firefox, the same night: *"the
geometry ones are smooth, others not"*). Six ways to move the same 1.5 px bar,
all creeping at the bar's own 2.4 px a second: a CSS transform and an SVG
`transform` attribute both step; the bar moved by its own `x1`/`x2` glides —
because a transformed element is slid as a **layer**, and gecko rounds a layer's
place to whole device pixels (one step every 0.42 s at that speed), while two
numbers a frame is a *paint*. So the strip's head is `x1={played * view_w}` now,
and it carries no transform and no `will-change`; the dial keeps its rotation,
which no rounding survives — which is also why the dial never had the bug.

**Which was the excuse to delete the stretch.** The strip had been a 40-unit band
stretched over whatever box the layout gave it, with `vector-effect` on every
stroke to keep the weight a pixel. The box is measured anyway (`box_w`, for
`columns_used`), so **the strip's `viewBox` *is* its box now**: one unit is one
CSS pixel, `stroke-width: 1.5` is a hairline, the mask's dash is `view_w`, the
head is at `played * view_w`, and `vector-effect` is gone from the file
altogether. `box_h` is measured beside `box_w` (the amplitude was always a
fraction of the box, so nothing about the wave's shape changed), and the columns
are spread across it (`step = view_w / W`, still a column per two device
pixels). Deleted with the band: `H = 40`, and the whole family of bug that comes
from a drawing whose units are nobody's pixels — a stroke weight that depended on
the box, an x-scale that moved with the device ratio, a geometry that had to be
exempted from a stretch. The dial keeps its fixed 196-unit face: a dial is a
*shape*, and a strip is a *band*, and a band is its box.

**And the cursor that jumped on a pause** (the owner, later the same night: *when
pausing on the hand from an attached screen the cursor jumps back then forward
again*). It was `@utils/ink`, not the drawing. A screen's row is a **beat**: while
it played, the hand extrapolated past the beat's number — that is the whole point
of the drawing clock — so the beat that says *paused* is **behind** the line
already drawn, and `ink_at` drew it anyway. The head fell back to it — **how far the
sample was old, not a fixed beat, which the measurement below settles** — and the next
beat, carrying the real pause position, pulled it forward again: back, then forward,
which is what he saw. A pause is now
a **hold**: the face keeps the line it drew, and only a number that moved
*backwards* moves it (a hand dragging the head — a scrub). A number that stands
still, or lands ahead, leaves the drawing alone — and an ahead number is taken at
once, because a paused face draws no frames to glide over. Found on the way: the
seek test's `expected` assumed the media had run between two samples, so a
**resume** read as a scrub back to where the sound had stopped; the gap now only
counts when the sample before it was playing.

**That hold was half the cure, and the frames say which half was missing** (the
same night, the bar instrumented at 40 ms: 297 frames, `data-played`, the head's
`x1`, the viewBox, and the bar's own `data-position`/`data-duration`/
`data-playing` side by side). One backstep, and it is not a beat's worth:
`data-played` fell from `0.453428` to `0.434405` — **5.35 s of a 281 s record,
11 px** — in the same 40 ms frame where `data-playing` flipped `true → false`
and `data-position` read `122` where it had read `127`; the next frame was
`0.452857` with `127` again, and it never moved after that. So the *sample*
moved, not just the drawing: **a pause is a word, and the clock the box merges
beside it is the screen's last written sample** — the media played on between
that sample and the act landing, so the row that says *paused* carries a second
that is older than the line the hand has drawn (`docs/vidni.md` §7.1). The
box's answer lands first (a merge, with the stale clock), the screen's own echo
lands ~40 ms later with the real one, and between them the bar stood five
seconds back. The ink drew it because a paused number that went *backwards* was
read as a hand on the head. It is now read as that only **from the next paused
sample on**: the flip is the one sample whose word is fresh and whose number is
not, and a paused face that has to keep following a finger cannot lose the rule
altogether — a drag is a run of samples, and only the run's first lands on the
flip.

---

*The end. §12 (the bar's two channels) is the owner's latest question and comes
first: its first five rows are S, none moves a lane selector, and the screenshot
that started it — a picture's name over a song's clock — is gone after B2. Then
the implementer's: §11.6 is seven S-sized changes and one M with no lane edit and
no box, and it is what the owner is looking at; §11.1–§11.5 (the panel) is the
second day. Build them in that order and the pictures that made him say "a lot
of tuning" are already the old ones.*
