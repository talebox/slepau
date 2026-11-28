# rilti — slices two and three, re-audited

> **Status: the second reader's report — 2026-11-30.** This reads the two slices
> nobody but their author has read: **slice two** (`6877b617`, `036a6b64` — a
> list became a place, *Lately* filled Play's lower half, the desk got two
> columns) and **slice three** (`85fe14e8`, `35a524d9` — *Play next* / *After
> this*, the library's search and kind switch, the sheet's field). It is read
> against `docs/ui/rilti.md` (§0, §2, §3.1–§3.6, §3.8b, §3.9, §5, §6, §9), the
> first audit (`docs/ui/rilti.audit.md`, whose nineteen rows are checked as
> answered below), `docs/rilti.md` §5, and `docs/ui/chrome.md` §The ladder.
>
> **Nothing here is a fix.** Every finding names the file and the line it stands
> on; the one-line remedy is a sentence, not an edit. **It is also dated**: the
> `file:line`s are the slices' own, and where a finding is about a screen, a cue,
> cast, attach or the idle, `docs/vidni.md` §7 owns the contract and decides it.
>
> **The gates, run.** `cd web && npm test` — **2917 tests, 2917 pass, 0 fail**
> (22.7 s). `cargo test -p rilti` — **50 pass** (42 lib + 5 door + 3 fold).
> `svelte/compiler` `parse` + `compile` (`dom` and `ssr`) over all twelve
> `web/apps/rilti/*.svelte` — **0 failures, 0 warnings**. The §9 lane patch was
> extracted verbatim from `docs/ui/rilti.md` and `git apply --check`ed against
> `web/e2e/pixels/rilti.mjs`: **exit 0** (it takes, unedited, from `HEAD`).
> Three scratch `node` probes (the queue's tail arithmetic, `search_of`'s answer
> counts, `lately_of`'s fold) were written, run and deleted; `git status` is
> clean but for this file.
>
> **What this audit did not do:** open a browser, take a shot, measure a font
> with a real layout engine, start a server or bind a port, touch `.tmp/dev`, or
> edit anything under `web/e2e/pixels/` (the lane is **read only**, and the
> patch above is only checked, never applied here). Reach numbers are the CSS's
> own (`2.6rem` at the house root = 44.2 px); no box was measured.

---

## 0. The counts

**0 blocker · 3 wrong · 12 short · 2 taste** — seventeen rows.
Every one of the first audit's nineteen rows is **answered** — by code, by copy,
or by a test (the two it named as unassigned, §3.3's artist header and the album
desktop ring, are built too), and the picker's create and the empty list's dead
play are real fixes, not re-arguments.

---

## 1. The ranked defect list

Worst first. `[spec]` is `docs/ui/rilti.md`; `lane` is
`web/e2e/pixels/rilti.mjs`.

| # | finding | evidence | severity | the one-line fix |
|---|---|---|---|---|
| **1** | **The back chip lies from the flat *Albums* list and from a search's album cards.** An album opened from the root's *Albums* kind (or from the Albums group of a search) leaves `place.artist` `null`, so the chip still wears the album's artist (`‹ Lady Gaga`) but the press lands on the *root* — `up_of` clears only `album_key` and the root is what is left. §9's As-built deviation ("an album opened from the root's *Albums* list goes back to its artist") is therefore only true of the *search* road (`on_find`), not of `on_album`. | `Index.svelte:310-314` (`on_album` = `into_album(place, album)`, artist untouched) vs `:318-324` (`on_find` sets `artist`); `drill.js:66` (`into_album`), `:114-115` (`up_word_of` names `opened.artist`); `Index.svelte:280-283` (`up`); `[spec]` §2.2 #8/#10, §2.3. | **wrong** | `into_album({ ...place, artist: album.artist }, album)` — one line, the same move `on_find`/`on_go_album` already make. |
| **2** | **A refused playlists read draws "No lists yet." under the refusal.** `$lists.said` is set and drawn, and the very next branch draws the empty family's three lines and a *New list* — the Play tab's own rule ("a refusal is not an empty library", `Index.svelte:536-544`) is not kept here. The box did not answer; the screen says the family has no lists. | `Index.svelte:860-870` (the refusal) and `:894-903` (`{#if !$lists.lists.length}` — no `$lists.said` gate); `lists.js:52-64` (`put([], reason)`). | **wrong** | Draw the empty family only when the fold answered: `{#if !$lists.lists.length && (!$lists.said \|\| $lists.write)}`. |
| **3** | **The tail's ✕ is a record id, not a row.** *Play next* does not dedupe (`queue_after` is a list a person built), so the same record can stand twice in *After this*. `drop_after(one.id)` then drops the **first** occurrence whatever row the ✕ belongs to, and `was_on` compares ids — pressing the ✕ on the past copy of a record that is *also* playing later in the tail posts a `stop` and **restarts the record that is playing**. A record queued once behaves exactly as §4.5 says. | `Bar.svelte:706-716` (`{#each $queue$.after as one, i}` … `drop_after(one.id)`); `queue.js:227-236` (`after_dropped` `findIndex` by id), `:465-484` (`drop_after`, `was_on` by id); `queue.js:217-224` (`queue_after` appends unkeyed); scratch probe: two *Venus*s, standing on the second, ✕ → index 2, still *Venus*. | **wrong** | Carry the row's own place: `after_dropped(queue, at)` / `drop_after(at)`, and `was_on = index === tracks.length + at`. |
| **4** | **The root's search answers a whole album or artist with every one of its records.** `holds_row` matches a track on `[track.title, album.title, album.artist]`, so one word on an artist tag returns the artist card, their album cards **and** every track of every album under *Tracks*: `mira` → **8 matches** on a two-album shelf (1 + 2 + 5), ~17 on the owner's library. It ranks what was named first, but the count line reads like a bad search. The library sheet *needs* the wide match (it is a track picker); the root's *Tracks* group does not — the Albums group has already explained the album. | `search.js:98-113` (`holds_row([track?.title, album?.title, album?.artist], q)`, the `count` at `:113`); scratch probe: `search_of(shelf,"mira")` → `count 8`, tracks = all 5; `gaga` → 4. `[spec]` §3.2b ("on album title, artist and track title"). | **short** | One flag: `search_of(albums, q, { records_by_album: true })` for the sheet; the root's *Tracks* group keeps only rows whose own title answered. |
| **5** | **`＋ New list` → a name → Enter leaves you where you are.** §2.2 #17 lands on the new list's page (*"→ list: the new list's page, empty"*); the build writes the `Change` and drops the field on the tab, and the focused input is destroyed with it (row 14). The list appearing as a row is the only feedback. | `Index.svelte:346-352` (`make_list` — no `show_list(made)`), `:301-304` (`show_list` exists); `[spec]` §2.2 #17. | **short** | `const made = await lists.create(...); if (made) show_list(made)` (the fold's own new object, or find it by id). |
| **6** | **Escape does not clear the root's search.** §2.2 #7's ways back are *Clear*, Escape, and emptying the field; the field has no key handler at all, so a keyboard's only road out of the matches is to tab to the ✕ (or select-all and delete). | `Index.svelte:716-746` (the `.find` block: `bind:value`, no `on:keydown`); `[spec]` §2.2 #7. | **short** | `on:keydown` Escape → `query = ""`, `stopPropagation` (as `naming_esc` does at `:353-358`). |
| **7** | **Escape in the library sheet's *Find a track* closes the whole sheet and drops the ticks.** The picker's name field got this guard in the first audit's row 8 (`Picker.svelte:79-86`); the sheet's field — the other half of C19 — did not. Type a query, tick three records, press Escape to clear the query: the sheet is gone and the selection with it. | `Library.svelte:88-103` (the field, no `on:keydown`); `Modal.svelte:83-86` + `:134` (native `cancel` → `on_close`); `[spec]` §3.8b, §5.3's "nothing is lost". | **short** | `on:keydown` on the field: Escape with a query clears the query (`preventDefault` + `stopPropagation`); Escape with none closes. |
| **8** | **One Escape closes the panel *and* the surface above it.** Both `Bar.svelte` and `Menu.svelte` listen on `window`; neither stops the other. With the panel open and a row's `⋯` (or the delete confirm) on top, Escape runs the bar's `shut()` first (registered at mount, before the menu's) and then the menu's own close: two levels of the ladder on one press, where `[spec]` §2.3 keeps "Escape closes the top-most one only". | `Bar.svelte:478` (`<svelte:window on:keydown={…shut()}>`); `Menu.svelte:191-200` (`svelte:window` → `esc`/`trap`, no `stopPropagation`); `docs/ui/chrome.md` §The ladder; `[spec]` §2.3. | **short** | The bar ignores Escape while a surface is up: `if (e.key === "Escape" && !document.querySelector(".surface, .modal")) shut()`. |
| **9** | **The list page's h1 is not a rename press.** §3.6 draws the name *editable in place* ("press the h1 → it becomes a field") and §4.4 lists "the page's h1" as one of the two ways to rename; the build's only road is the page's `⋯`. The tab's row keeps its `⋯` → *Rename…* (§3.5), so the row has both spellings the page has one of. | `Index.svelte:638`/`:645` (`<h1>{title}</h1>`, no press); `Index.svelte:371-378` (`open_list_rename` exists); `[spec]` §3.6, §4.4. | **short** | Wrap the h1 in a `<button class="h1-press" on:click={() => open_list_rename(open_list)}>` — the same field the `⋯` opens. |
| **10** | **A list's rows have no hover/focus arrows at the desk.** §3.6's own sentence — *"At the desk the arrows also appear on hover/focus at the row's right, because a mouse makes two presses cheaper than a menu"* — is unbuilt; a mouse's only reorder is `⋯` → *Move up/Down*, exactly the phone's cost. | `ListPage.svelte:80-101` (the row's acts) and `:140-200` (the rows: a play button and a `.more`, no up/down); `[spec]` §3.6. | **short** | Draw two `.nudge` buttons (UP/DOWN, 44 px) at `@media (hover: hover)` on the row's end, calling the same `store.move`; or strike the sentence from the design. |
| **11** | **"One so far." is never said.** §3.1 ("One album: the strip draws it and the line beside it says *One so far.*") and §5.2's table give the one-row state a sentence; the build's *Lately* draws the strip and nothing else at every count. The slice's argued deviation covers the **empty** log only. | `Lately.svelte:40-79` (no count line); `screens.test.js:431-438` (pins the *empty* silence only); `grep "One so far"` → nothing; `[spec]` §3.1, §5.2. | **short** | `{#if rows.length === 1}<p class="aside">One so far.</p>{/if}` beside the section line. |
| **12** | **The Playlists header says a sorting rule where §3.5 draws the family's facts.** §3.5's line is *"The family's lists — 3 lists, 27 tracks, 1 h 48 min."*; the build says *"The family's lists, newest first."* — true, but a list view's control label, and the one place the tab could say how much the family has made. It is also the worst sentence of the three below. | `drill.js:177`; the tab has `$lists.lists` and `rows` in hand (`Index.svelte:170`, `:239-241`); `[spec]` §3.5, §5.1. | **short** | `The family's lists — ${lists_said(n)}, ${count_said(tracks)}, ${time_said(secs)}.` from the tab's own fold (`playlists.js::run_of`). |
| **13** | **The library sheet has no words for an empty shelf, and none for a sheet where every record is already on the list.** With a library of no audio the sheet is a blank list and a disabled *Pick something*; with every record already on it, all rows are ticked and disabled and the only word is the same disabled pill. §6's "nothing here" state is missing from a surface C19 built. | `Library.svelte:139-151` (the groups; only the *query* has an empty line at `:148-150`), `:152-155` (the foot); `[spec]` §6, §5.3. | **short** | Two lines: `Nothing to add — the library has no music in it yet.` and `Every record here is already on this list.` |
| **14** | **Focus falls to `<body>` after a typed Enter, and after the confirm's Delete.** The new-list field, the list's rename field (page and row), and the picker's *New list…* all destroy the focused input on submit; the confirm's dialog restores a `previously_focused` that the delete (or the page's close) has already taken out of the document. A keyboard hand has to find its place again — the very thing `Menu.svelte:75-79` and `:129-131` were fixed for. | `Index.svelte:346-352` (`make_list`), `:378-384` (`save_list_rename`); `Lists.svelte:83-94` (`save_rename`); `Picker.svelte:66-73` (`make`); `Modal.svelte:106-110` (`previously_focused.focus()`), `Index.svelte:398-406` (`remove_list` closes the page). | **short** | After a create: focus the new row / land on its page (row 5). After a rename: focus the h1. After the confirm: focus the *Undo* button (or the tab's *New list*). |
| **15** | ***Play next*'s disabled sentence is false while a screen has the music.** `can_next = !!$queue$ && !$attached$` gives the row §3.7's *"Nothing is on."* even when the hand's queue is loaded and a screen is playing it — something *is* on; the tail just cannot ride a reading. The code's own comment calls the sentence honest; it is honest only in the queue-less case. | `Menu.svelte:136` (`NOTHING_ON`), `:141` (`can_next`), `:160` (`title`); `queue.js:394-398` (a hand's queue survives attaching); `[spec]` §3.7, §4.3. | **short** | Two titles: `Nothing is on. Play the album to start from here.` / `The music is on ${'<screen>'} — let go to queue here.` |
| **16** | **Small ones, one row:** (a) the *lead* card carries a `⋯` §3.1 does not draw; (b) the menu's album subject reads `“X” · artist · N tracks` where §3.7's is `“X” · N tracks`; (c) the sheet appends chosen records in **tick order**, where §3.8b says "the library's order"; (d) the sheet's and the picker's refused line can quote a *read* refusal (`$store.said` is the same store's fold reason) as "The box didn't take that"; (e) the file header still lists **search** as *"deliberately absent"*. | (a) `Play.svelte:122-136`; `[spec]` §3.1's drawing. (b) `menu.js:52-56` (`album_subject`), `[spec]` §3.7. (c) `Library.svelte:47-54` (`picked` in press order) → `lists.js:132-133` (`add`/`pushed`), `[spec]` §3.8b. (d) `Library.svelte:66-67`, `Picker.svelte:90-92`, `lists.js:52-64`. (e) `Index.svelte:67-69`. | **taste** | (a) drop it, or draw it in §3.1. (b) leave `artist` to the rail's own line. (c) `picked` sorted by the shelf's order. (d) wrap only when `$store.write`. (e) the header's list loses "search". |
| **17** | **A tail queued before attaching is invisible and does not reach the screen.** While a screen has the music the panel is the screen's (`own` only), so *After this* is hidden and un-droppable; the screen's session is built from `tracks` only (`session_of`), so the queued record is not played there either — it waits on this phone until detach. The design never says what a tail means to a cast; the build says nothing at all. | `Bar.svelte:263` (`waiting` gated `!strip`), `:643` (the body gated `own`); `apps/talebox/session.js::session_of` (`tracks`, no `after`); `queue.js:452-463` (`play_next` needs a queue, which attaching keeps). | **taste** | Say it: the menu's attached title (row 15) already admits the tail is the phone's; or `session_of` carries the tail. |

### The seams the three slices leave, named (no new row)

- **Two ways in, one way out of the album's back chip** — row 1.
- **The album page's track `⋯` offers *Add to a list…*; the list page's track `⋯` does not** (a record on a list cannot be copied to another). §3.6's row menu omits it and §4.3's table claims it for every track; the build follows §3.6. Pick one.
- **The new-list field** cancels on blur when empty (`Index.svelte:362-367`); the rename fields do not — §3.5 asks for the first only, so this is consistent, but a hand that taps away from a rename leaves the field open over the row's play press.
- **The picker's field** keeps its typed name on Escape (`Picker.svelte:79-86`); the sheet's search loses everything (row 7). One rule for both fields.
- **The Play tab's *Your lists* door** moves the tab to *Playlists* (`Index.svelte:301-304`) and the chip back says *Playlists*, so the way back to Play is the Play lens, not the chip. That is §2.3's rule (a tab press is a tab's root) read forward, and it is the only honest option while a list's page lives in the Playlists place — but it is the one place a press on Play's own screen changes the tab.
- **`＋ New list` and *Make one ›* and *New list…*** are three words for one act, all three in §5 — left as the design says.

---

## 2. The eight areas' verdicts

1. **Does it hold together as one app?** **Yes, with two lies.** One grammar runs from the rail to the album to the list to the bar: the same `ol.songs` rows, the same `⋯`, the same sleeve, the same picker. What does not hold is the back chip from the flat *Albums* list and from a search (row 1), the refused fold that reads as an empty family (row 2), and the create flow that never arrives anywhere (row 5).
2. **The four new surfaces.** `ListPage.svelte` — **as specified** in its head, its facts, its verbs, its `ol.songs` rows, its row menu, its empty list and its delete/undo; **short** on the h1 rename (9), the desk's hover arrows (10). `Library.svelte` — **as specified** (head, *Find a track*, album groups, drawn ticks, `on it`, one `Change`, the same search as the root); **short** on its two missing sentences (13) and the field's Escape (7). `Lately.svelte` — **as specified** (section line, strip, 4-up desk grid, `li.on`, the ranker's whens), with the empty-log silence argued and accepted; **short** on *One so far.* (11). `Search` in `Drill`/`Index` — **as specified** (field, mark, count line, three groups, the album page's marked-and-scrolled record, `data-level` unchanged, the switch hidden while searching); **short** on what *Tracks* means (4) and on Escape (6).
3. **The tail.** **The truth is told.** `1 of 9 + 2` is composed only while a tail waits (`waiting_of`), the queued record's own album line wins (`item_of`/`album_line`), the place word stays the album's (`place_of` clamps through `session.js`), the ✕ drops a waiting entry, dropping the *playing* entry is a `stop` and moves to what stands behind it (or ends), and `through` still ends where it ended with nothing queued (`departure` → `done` → `halt`). The store's cells are real and the store half is driven. Two edges stand: duplicate ids (row 3) and the attached bar (row 17).
4. **Search.** **Finds, ranks, and tells the truth when it finds nothing.** One rule (`@utils/match`), one module, three callers (the root's field, the kind switch's flat list through `shelf_tracks`, the sheet), and the album page marks the found row and scrolls to it without playing. Two words are missing from its truth: *Tracks* over-answers (row 4) and Escape does nothing (row 6).
5. **The lane.** **The patch is correct as written and every selector it uses exists** (§3 below); no other checkpoint is broken by reading. The lane *must* be patched before the owner runs it — that is the one required step of slice two, and it is the design's, not a defect.
6. **The states and the words.** Most of the new states are in the house's voice; one is a false claim (row 2), two are absent (rows 11, 13), and three sentences still sound like a form (row 12 and §4 below), with *Play next*'s disabled title the one that claims something untrue (row 15).
7. **Reach.** **Every new control clears 44 px** — the page's verbs, the row `⋯`s, the tail's ✕, the sheet's rows, field, clear, shut and foot, the search field and its clear, the kinds, the new-list `＋`, the confirm's two words, the undo pill. The keyboard is complete except four things: the search has no Escape (6), the sheet's search is destructive on Escape (7), one Escape closes two levels (8), and four typed Enters drop focus (14). Every new control has a name a screen reader can say; the new surfaces own or trap their focus (`Menu`'s hold/trap/restore, `Modal`'s native dialog).
8. **What still feels like a toy, and what is genuinely good.** The toy: the create flow that lands nowhere, a back chip that names one place and goes to another, a *Play next* that says "nothing is on" over a screen that is playing, and a *Tracks* search that answers a whole record collection. The good: §5 below — and it is more than the toy.

---

## 3. The lane, statically: **the patch is correct as written**

Extracted verbatim from `[spec]` §9's *As built (slice two)* and checked with
`git apply --check --verbose` against the unedited `web/e2e/pixels/rilti.mjs` at
`HEAD`: **exit 0** (all six hunks take). The hunks' line headers are three lines
north of the functions they edit (`-888` for the function at `:891`); `git
apply`'s offset tolerance is what takes them, and it does.

Every selector the patched walk now uses, against the current app:

| the patch's line | selector | exists? | where |
|---|---|---|---|
| the clean slate | `list_of(name).querySelector(".head .more")` | **yes** | `Lists.svelte:156-163` (`<button class="more">` inside `.head`, drawn unless the row is being renamed) |
| the menu's delete | `.surface .drop` | **yes** | `Menu.svelte:230` (`class:drop={row.drop}`), and the act carries `drop: true` at `Lists.svelte:93` |
| the confirm | `.modal` | **yes** | `common/comps/Modal.svelte:127` (`<dialog class="modal">`) |
| the confirm's word | `.modal button` with text `Delete` | **yes** | `Index.svelte:953` (`<button class="delete">Delete</button>`; no other button in the dialog) |
| the page | `list_of(name).querySelector(".head .sleeve")` | **yes** | `Lists.svelte:114` (its press is `on_open` → `show_list`) |
| the page's level | `data-level === "list"` | **yes** | `Index.svelte:571-573` (`data-level={open_list ? "list" : …}`) |
| the records | `.rilti .songs > li .title` | **yes** | `ListPage.svelte:140` (`<ol class="songs">`), rows at `:141-183` |
| the reorder's press | `.rilti .songs .more` | **yes** | `ListPage.svelte:174-180` (the first row's) |
| the menu's move | `.surface .row[aria-label="Move down"]` | **yes** | `Menu.svelte:231-232` (`aria-label={row.word}`), the act's word `Move down` at `ListPage.svelte:93` |
| the way up | `.rilti header .back` | **yes** | `Index.svelte:598` (the chip, drawn on a list's page by `open_list`) |

Two smaller things the patch gets right and one it does not say:

- **The play press is untouched**: a list row's name and ▶ are still `.head
  .open` (`Lists.svelte:134-146`), exactly the object the unpatched walk clicks —
  so the one assertion that matters most (`tapping it plays it`) is the same
  walk, one level up.
- **`LIST_TRACKS` loses its `null`**: the patched fold answers `[]` where there
  is no `.songs`, so a miss is an empty array against nine titles — still a
  failure, with a worse message. Harmless.
- **The patch does not settle.** The page's rows render synchronously from the
  fold, so the added `wait_for(level === "list")` is the whole wait; the reload's
  `page.settle()` is kept where it was.

**Every other checkpoint, by reading** (`rilti-albums` at both sizes, and the
unrun `rilti-library`):

| checkpoint | by reading |
|---|---|
| `artists` | **pass.** `data-level="artists"`, `h1` *Artists*, no `.back`; the new `.find` and `.kinds` are drawn *below* the places row and outside every lane selector; the lens's `textContent` is still its word (the count is a sibling, `Index.svelte:699-703`); the artist card still has no `.play`/`.foot`. |
| `albums` | **pass.** The card's `.count` is unchanged (the `.length` is its sibling); `.by`, `.play`, `.play`'s label, `.keep` present; the new artist header (`.face`) is the header's child, not a `.shelf li`. |
| `tracks` | **pass.** `header h1/p/back` are the page's; `ol.songs[data-album]` and `.song/.no/.title/.time` are untouched; the `.more` is a sibling; the verb block is outside both. |
| `notch` | **pass.** `h1`, `p`, `.back` and `.tabs` are the same boxes, the chip inside `.notch-clear`; the face's portrait is below/after them and is not read. |
| `cover`, `play`, `tap` | **pass.** `.open .cover`, `li.on`/`.mark`, the `.song` press and `place_of` are unchanged. |
| `playing` | **pass, and the one to watch.** `BAR_FIT` reads `.now .what span` and `.at`; the `.at` grew (0.86 em) and the gap is now the grid's, not the text's — no assertion reads a size, `bar_fit_holds` reads `gap > 0` and the .at's own left edge. **Unverifiable statically at both sizes**; the design's §9 argument (`.at` only moves left) is the claim. |
| `background`, `skip`, `through`, `stream`, `cast` | **pass.** `queue.js`'s new fields change nothing the walk reads with an empty tail: `place` is `1 of 9`, `data-index`/`data-tracks` are the album's, `departure` still ends the album, a streamed record still says `""`/`0 of 0`. `through`'s strict `^(\d+) of (\d+)$` (`lane:3326`) never sees a `+ n` because nothing queues itself. |
| `next` | **pass.** The rail is still `.rilti .shelf li` with `.name`/`.why`; *Lately* is `.strip li` and the desk's *Your lists* is `.doors li` — neither is a `.shelf`, so `CARDS`/`card_of` see the rail and only the rail. |
| `playlist` | **fails without the patch** (`LIST_TRACKS`'s `.tracks li .title`, the `.drop` at the row's head, `nth-child(1) button[aria-label="Move down"]`, `data-level`); **passes with it**, and `lane.test.js:106-141` pins each replacement selector so a refactor cannot quietly lose one. |
| `rilti-library` | **pass by reading, and unrun.** It never types, switches kinds, opens a list or queues a tail; its `card_of`, `into_albums`, `TILES`, `SONGS` and the history facts are the same objects. |

---

## 4. The three worst sentences, and their rewrites

1. **`Nothing is on. Play the album to start from here.`** — `Menu.svelte:136`,
   drawn as the `title` of *Play next* whenever `$attached$` is set
   (`:141`), where something *is* on: another body is playing this hand's queue.
   **Rewrite (two sentences, one per state):**
   `Nothing is on this phone. Play the album to start from here.` /
   `The music is on the screen — let go to queue here.`

2. **`It is the first track.` / `It is the last track.`** — `ListPage.svelte:89`,
   `:97`, the `title` of a disabled *Move up* / *Move down*. A form's voice
   ("It is …") on a row that is only saying *why* it is quiet.
   **Rewrite:** `Already first.` / `Already last.`

3. **`The family's lists, newest first.`** — `drill.js:177`, the Playlists tab's
   lede: a sorting rule where §3.5 asks for the family's own facts, and the one
   line on the tab that could say how much the family has made.
   **Rewrite:** `The family's lists — 3 lists, 27 tracks, 1 h 48 min.`

**Honourable mention:** `Already on the list — take it off from its row's menu.`
(`Library.svelte:127`.) Two mechanisms in one tooltip.
**Rewrite:** `Already on this list. Take it off on the list's page.`

---

## 5. What is genuinely good — do not undo it

- **The tail is a tail, and the store proves it.** `line_of`/`step_of`/
  `track_of`/`place_of` keep the album the album; `waiting_of` counts only what
  waits; `after_dropped` pulls the place down when a *past* entry goes (the cell
  most implementations miss); and `queue.test.js`'s *"an album with nothing after
  it still ends where it ends"* is the lane's `through` written as a test.
- **The un-duplicated truth of the bar**: `1 of 9 + 2` is composed in one place,
  from one function; `data-index`/`data-tracks` stay the album's; the tail's own
  album line comes from the record (`item_of`), not from the queue.
- **One search, and it is pure.** `search.js` uses the household's `holds` rule,
  ranks the named field first, keeps an album's records together, and the sheet
  and the root share the fold — `grouped_of` is the same rows grouped, not a
  second list. `search.test.js` holds it without a DOM.
- **`lately.js` is the ranker's own vocabulary**, cell for cell (`when_of`
  mirrors `rank.rs`), so *last night* on the rail and *last night* under a sleeve
  are one sentence, never two dialects. It also skips a play whose record the
  library no longer names — a strip row that cannot play is not drawn.
- **A list's page writes through one store and one `Change`**: no local reorder
  is ever shown as saved; a refused write keeps its body for *Try again*
  (`lists.js::retry`); the delete is a confirm with the two words that mean it,
  and the undo is a create at the same id — the fold's own revive.
- **The empty list is not drawn with a dead play** (the first audit's row 2, one
  level up), and the page's `▶ Play` exists only where there is a record to
  start. The rule travelled; that is what a re-audit wants to see.
- **The list row keeps `.head .open`, `.head .name` and the whole head as the
  play press**, so a lane written for the old tab still plays the list — the
  cheap, honest way to move a screen and keep a judge.
- **The `who made it` seam is closed in the box**: `Listed::creator` and its
  test ("a list keeps the hand that made it") — a reorder by bob no longer turns
  anna's list into bob's.
- **`Menu`'s focus discipline**: first row (or the picker's own field), Tab
  trapped, the trigger restored, `aria-modal`, a name; and the picker's field
  keeps its typed name on Escape while stopping the native dialog's cancel.
- **Comments argue deviations instead of hiding them** — Lately's empty
  silence, the sheet without C19's search at first, the album-back-to-artist
  rule, the `+ list` word. A fixer can read the decision.

---

## 6. Ship it, or not

**Let the owner look — after one line, one command, and, if he is willing, a
second line.** The gates are green (2917 / 50 / 0 warnings), the three places
and the bar are one grammar, and the two slices close F1, F10, F11, F12 and half
of F5 with the toy-feel they were meant to remove. The tail is honest, the list
is a place, the search is real, and *Lately* turns the Play tab's dead half into
a fact.

**Before he opens a browser:**

1. **Row 1** — `on_album` sets `artist` (`Index.svelte:310-314`). It is the
   press he will make from his own search, and the chip lies today.
2. **Apply the §9 lane patch** — `git apply` from the repository root, the text
   in `docs/ui/rilti.md` §9's *As built (slice two)*, checked clean here. Without
   it the `playlist` checkpoint fails at the first `.drop`/`tracks li` read.
3. **Row 2** — the refused fold's "No lists yet." gate. One line; the box being
   down is the moment a person is most likely to read the tab.

**Can wait** (the polish list, in this document's order): 3–15, then 16–17.
None of them breaks a flow; three of them (6, 7, 8) are one line each and are
the ones a keyboard hand will find.

**The four things that still feel like a toy**, if he wants a taste-verdict in
one breath: the create flow that lands nowhere (5), a *Tracks* search that
answers a record collection (4), a *Play next* that says nothing is on over a
playing screen (15), and a Playlists tab that says *newest first* where it could
say what the family has (12). Fix those four and the app stops looking like it
was built in slices.
