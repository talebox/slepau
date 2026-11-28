# rilti — slice one, audited

> **Status: the second reader's report — 2026-11-24.** The slice is
> `0bb5886e` (*"rilti §5: the rail's identity, the verbs on every object, and a
> list you can make"*), read against `docs/ui/rilti.md` §0–§7 and §9–§10,
> `docs/rilti.md` §3/§5, and `docs/ui/chrome.md` §The ladder. Nothing here is a
> fix; every finding names the file and the line it stands on.
>
> **Dated: this is a reader's report on `0bb5886e`, not a rule.** Its `file:line`s
> are that tree's. Where a finding is about a screen, a cue, cast, attach or the
> idle, the contract's one home is `docs/vidni.md` §7, and §7 plus the code decide
> it — not this page.
>
> **The gates, run:** `cd web && npm test` — 2838 tests, 2837 pass, 1 skipped,
> 0 fail. `cargo test -p rilti` — 49 pass (41 lib + 5 door + 3 fold).
> `svelte/compiler` `parse` + `compile` (`dom` and `ssr`) over all ten
> `web/apps/rilti/*.svelte` — 0 warnings. **The pixel lane was not run** (it is
> the owner's; no server, no port): it is read statically in §3.
>
> **What this audit did not do:** open a browser, take a shot, measure a font
> with a real layout engine, touch `.tmp/`, `.tmp/dev` or anything under
> `web/e2e/pixels/` (that file is read only), or edit a source, test or style.

---

## 1. The ranked defect list

Worst first. `[spec]` is `docs/ui/rilti.md`.

| # | finding | evidence | severity | the one-line fix |
|---|---|---|---|---|
| **1** | **The picker's *New list…* creates an empty list; the subject's tracks are never added.** §2.2 #16 says *"a new list holding the tracks, ticked"*; the build makes the list, drops the field and leaves the track unticked. The sheet's own empty-family sentence (*"Name one and this track starts it."*) is therefore false. | `Picker.svelte:63` (`store.create(name)` only); `lists.js:96-100`; `playlists.js:73-76` (`tracks: []`); `screens.test.js`'s C3 cell asserts the buggy call verbatim; `[spec]` §3.8, §2.2 #16. | **wrong** | Make `create` take the ids and send `pushed([], subject.ids)` as the create's `tracks`; the tick then derives from the fold. |
| **2** | **An empty list is drawn with a play press that cannot act.** The whole head is a play button; `begin(album_of(empty))` sets a queue with no tracks and `start` halts it — no bar, no sentence, nothing moves. The first thing the owner will do with his new named list is press it. | `Lists.svelte:27-36`; `playlists.js::album_of`; `web/common/stores/queue.js:98-102` (`index: null`), `:231-236`, `:295-299`; `[spec]` §8's "a control that cannot act is broken". | **wrong** | `disabled={!list.tracks.length}` with a title, or draw no play press on an empty row and let the empty sentence be the row's word. |
| **3** | **C6's other half is missing: the bar does not always carry the door.** The corner stands down whenever the bar is on screen, but the bar's `.attach` is drawn only when `attach_row` finds exactly one *active* screen. A passive screen — or two playing ones — has no door anywhere while the bar is up, which is the owner's own scenario (`active or passive`). | `Index.svelte:570-575`; `Bar.svelte:528-532`; `apps/talebox/cue_read.js:397-424` (`attach_row` filters `active_of`, returns `act:"card"` for >1, `null` for 0); `[spec]` C6/§3.9's "the bar already carries the same door". | **wrong** | Draw the bar's door for the card/no-active cases too (a `⋯`-style list of screens), or keep the corner while `!door_row \|\| door_row.act === "card"`. |
| **4** | **C8's affinity sentence breaks on the month path:** `you've played Mira Vane 12 times since in October`. `when_of` answers *"in March"*; the term says *"since {when}"*. The tests pin both halves but never the composition. | `slepau/rilti/src/rank.rs:486-491`; `when_of`'s `in {name}` at `:829`, `:831`; `a_reason_carries_when` (rank.rs) tests `when_of` alone. `[spec]` C8/§10 Q3. | **wrong** | Use a bare month (`since October`) or `since October 2022`, and pin the month path of the composed sentence. |
| **5** | **C2 stops at two of its three objects: no list row has a `⋯`.** The Playlists tab still has 27 controls for nine tracks, a head ✕ that deletes a family list with no confirm and no undo, and no rename — F10/F11 standing exactly where the design says they must not. | `Lists.svelte:27-50` (`.head > .open + .drop`; no `.more`); `screens.test.js`'s C2 cell checks `Play`/`Tracks` only; `[spec]` C2 ("every rail row, track row and list row") and §9's C11 fallback. | **short** | Land the list row's `⋯` with *Rename…* / *Delete list…* (or C11's page); otherwise say aloud that C2's third sentence is C11's. |
| **6** | **At 1600 the album page's sleeve sits under the facts, not beside them**, and the portrait carries the HEARD mark but not the `li.on` ring. | `Tracks.svelte:46-72`, `:168-181` (a separate `.album` block after the header); `Index.svelte`'s header holds `h1/p`; `[spec]` §3.4 ("below the facts at 390, beside them at 1600"; "wears the `li.on` ring and the HEARD mark"). | **short** | At ≥42rem grid the header and `.album` together (or lift the portrait into the header); add the `li.on`-style ring to the portrait. |
| **7** | **The `⋯` menu and the hand's sheet do not take focus, trap it or name themselves as modal.** Focus stays on the trigger; Tab walks the page behind; the sheet's picker has no dialog name; closing after a keyboard traversal drops focus on the body. Only the desk's picker gets the house `Modal`'s trap/restore. | `Menu.svelte:102-121` (no focus call, `role="dialog"` without `aria-modal`); `:103-107` (Modal only for `step === "picker" && pose === "menu"`); `[spec]` §3.7/§3.10. | **short** | Focus the first row on mount, trap Tab, restore on close, `aria-modal="true"`; name the desk picker `aria-label={picker_said(subject)}`. |
| **8** | **Escape in the picker's name field on the desk closes the dialog**, not only the field: `stopPropagation` does not cancel a modal `<dialog>`'s default Escape. On the hand it works (no Modal). | `Picker.svelte:71-77`; `Modal.svelte`'s `on:cancel` is the house's close road; `[spec]` §3.8 ("Escape in the field closes the field, and only the field"). | **short** | `preventDefault()` on the field's Escape as well, or give the Modal's `cancel` a flag the field sets. |
| **9** | **A refused list write shows the box's status line** — `400 A playlist needs a name (…).` — and the Playlists tab's *Try again* re-reads the fold instead of retrying the write. | `Index.svelte:518-521` (`{$lists.said}`); `lists.js:55`, `:69`; `Picker.svelte:80-81` at least wraps it in §5.3's sentence; `[spec]` §5.3. | **short** | Wrap a cleaned reason in §5.3's sentence, and have the write's retry re-post the saved body (or drop the button on a write refusal). |
| **10** | **An album under 30 s prints `0 min`.** The seeded lane's own two-second tracks read `Mira Vane · 9 tracks · 0 min` on the new rail and the album header. | `browse.js:129-134` (`Math.round(secs / 60)`; `0` is returned, because only `secs <= 0` returns `""`); used by `identity_said` (`drill.js:29-32`) on `Play.svelte:96` and the album header; `[spec]` C1/C5. | **short** | `mins < 1 ? "<1 min" : …`, or drop the length when it rounds to zero (the design's "each dropped when it has nothing to say"). |
| **11** | **C18's failure line is a suffix on the one ellipsized album line**, nested at 0.82em of 0.82em, and is drawn only when `own` (a queue) — so on a phone it clips, and for a streamed record (`stream`'s case) it is absent. | `Bar.svelte:502-508` (inside the `<span>`); `:826` (the ellipsis rule reaches the nested span too); `:366` (`own`); `bar_press` at `:336-339`; `[spec]` §5.3/§4.6. | **short** | When `$sound.error`, make the sentence the whole line (replace the album line), and draw it for a streamed record too. |
| **12** | **The picker's rows drop the list's running time**: `alice · 9 tracks`, where §3.8's drawing and §5.1's facts say `alice · 9 tracks · 34 min`. | `Picker.svelte:108-110` (author + `count_said`, no length); the picker is handed no `rows` to resolve the list's ids; `[spec]` §3.8. | **short** | Hand `rows` to the picker and use `resolved(...)`/`length_of`, or put the omission in the comment as C11's. |
| **13** | **The loading state is three row-plates on Play and Playlists, two card-plates on Artists**, where §6 asks for the level's own shape (four card boxes at the artist's root at the desk). | `Index.svelte:466`; `.plates.cards` `:899-911` (2-up, `span:nth-child(3)` hidden); `[spec]` §6 ("4 plate boxes at the cards' places"). | **short** | Four card plates at ≥42rem (or a repeating grid), keeping the level's count. |
| **14** | **The album card's press reads `＋ playlist`, where §3.3/§4.1 say `＋ list`.** With the `.length` beside it the 390 foot is three items in a 168 px card, and the count/length are the flex items that shrink first (`overflow: hidden` makes their automatic minimum zero; the `.keep`'s does not) — the lane's `CARD_CLIP` would record it as evidence, with no assertion to fail. | `Drill.svelte:91-98` (`<span>playlist</span>`); `[spec]` §3.3's `[＋ list]`, §4.1's "the album card's ＋ list"; `web/e2e/pixels/rilti.mjs`'s `CARD_CLIP` measures `.count`'s ellipsis (evidence only, no assertion). | **short** | Say `list` (title: *Make a list from “X”*) — the design's shorter word is the one the foot has room for. |
| **15** | **§6's "every press is 44 px" is not true of the bar:** its five acts are `2.1em` ≈ 35.7 px at 390; the back chip is 43.86 px; the places lens is ~55 px (not the drawing's 44). The slice's own four C16 controls do clear the floor. | `Bar.svelte:898-901`; `Index.svelte:818-827` (lens), `:711-722` (back, `3em × 0.86em`); `[spec]` §6/§3.0. | **short** | `2.6rem` on the bar's acts; the chip to `min-height: calc(44 / 0.86 * 1em)`; make the lens plate 44 with the count a sibling inside it, or stop claiming 44 for it. |
| **16** | **"Who made it" is "who last wrote it":** the fold's `author` is the winning change's hand, so adding one track to `alice`'s family list turns both the picker's line and the tab's row into `bob · 10 tracks`. | `slepau/rilti/src/playlist.rs:21-22, 78` (`Listed::author` = the winning fact's hand); `Lists.svelte:33`; `Picker.svelte:109`; `[spec]` §4.4's "who made it". | **short** | Say *"last edited by"* in the fold and the screen, or carry the creator's author on the first change and keep it in the fold. |
| **17** | **§3.3's artist header is missing** — no sleeve, no `8 albums · 44 tracks · 5 h 12 min` — and **no C row owns it**: the artist page is still the h1 and *"2 albums — a tap opens one, ▶ plays it through."* | `Drill.svelte:52-100` (the albums level), `Index.svelte`'s header; `[spec]` §3.3; §7 has no row for it. | **short** | Assign it (C1's second half, or a new C) or strike §3.3's header from the design — a page cannot be both "new" and unbuilt. |
| **18** | **Copy:** *"Untagged music is a later slice."* is a roadmap in a sentence; the empty Playlists line names controls in quotes and reads as a manual; the Lists empty line is mechanical. | `Index.svelte:309`, `:531-533`; `Lists.svelte:105-106`; `[spec]` §5.2. | **taste** | See §5. |
| **19** | **Small inconsistencies:** the lead card has a `⋯` §3.1 does not draw; the album menu's subject adds the artist where §3.7's is `“Night Ferry” · 9 tracks`; the places count's `0` is not in the accessible name (`Artists` at 0); the places lens / new-list / *Done* / *Cancel* have hover but no `:active`; the panel's section lines are `h3`s with no `h2`; the picker's auto-opened field is not focused, and Escape clears a typed name; a second tab sees a list only after a reload; §9's third named change (`ScreenDoor` bottom + `nav_h`) is stale against §3.0/§10 Q1 and correctly not implemented. | `Play.svelte:100`; `menu.js:39`; `Index.svelte:243`, `:251`; `Menu.svelte:131`, `Picker.svelte:60-68`; `lists.js` (no subscription); `[spec]` §9. | **taste** | Take them one at a time; none is structural. |

**Counts: 0 blocker · 4 wrong · 13 short · 2 taste.**

### The C rows, marked

| row | mark | one line |
|---|---|---|
| **C1** rail identity | **as specified** | sleeve 3.25 em, name 1.02/700, reason 0.92 (0.95 lead) in `--text-main`, ▶ on every sleeve, `artist · N tracks · length` on every row. The desk's 1 em reason (§3's scale) is not taken. |
| **C2** the `⋯` and its menu | **short** | rail and track rows have it, one component, two poses; **no list row has one**; *Play next* is C12's and is absent (argued in `Menu.svelte`'s header); the track menu is a one-row menu, which the design's own §3.4 calls a lie. |
| **C3** add a track/album to a list | **wrong** | the append is one `Change` (`store.add`); the picker's *New list…* creates an empty list instead of one holding the subject (row 1); rows lack the length (row 12). |
| **C4** a named, empty list | **short** | the tab's `＋ New list`, the field, Enter/Escape and the one `Change` are real; the empty *page's* state is C11's and absent; the picker's create is wrong (row 1); the empty row's play is dead (row 2). |
| **C5** the album page | **short** | the face, the facts, `▶ Play`, `＋ Add to a list` and the records are there; the desk layout (row 6) and the ring are not. |
| **C6** the corner door joins the bar | **wrong** | the pill's condition is right; the bar's door does not cover a passive or multi-screen set (row 3). |
| **C7** the panel says what is after | **as specified** | `What's on`, `After this`, `Then it ends — the album runs out.`; two columns at the desk; `through` untouched. |
| **C8** the reasons carry when | **wrong** | finished/skip/heard/habit/run/returning/seed all say when and the lane's `next` still holds both sides; the affinity says `since in October` (row 4). |
| **C14** the places row | **as specified** | marks, counts, plate, no rule, `Artists, 2 artists` on the button, the count a sibling (§3.0's lane-safe trick); the 44 px claim is row 15. |
| **C15** the states get shapes | **short** | plates, the library door, the partial line, red refusals with *Try again* are in; the plates' count/desk shape (row 13) and the refusal words (row 9) are not. |
| **C16** the thumb floor | **as specified** | `.keep` 44.6 px, the back chip 43.9 px, the card's ▶ 46.75 px, the row's `⋯` 44.2 px. |
| **C17** the reason is heard | **as specified** | the card's label is `Play “X”, by Y, Z tracks. <why>`; the `⋯`'s names are its own; the bar's title line is `aria-live="polite"`. |
| **C18** the sound's failure line | **short** | the sentence and the `resume()` retry exist; its placement and its `own` gate clip it / hide it for a streamed record (row 11). |

---

## 2. The seven-row scorecard

| area | verdict |
|---|---|
| **1. The spec against the code** | **Landed, not clean.** 5 of 13 rows as specified (C1, C7, C14, C16, C17); 5 short (C2, C4, C5, C15, C18); 3 wrong (C3, C6, C8). Nothing is wholly missing, and each deviation is argued in a comment except C2's list row and the C3 create, which are behaviour, not taste. |
| **2. The owner's two named gaps, end to end** | **Half-true.** A blank named list is one field and one real `Change` — the box takes `tracks: []` with a name. A track can be added from an album's row `⋯` to any list, family or not, and taken off again from the picker (or the tab's ✕); the box receives one `Change` with the whole ordered `tracks` array. But the picker's *New list…* drops the subject (row 1), the new empty list's play is dead (row 2), a family list's `alice` becomes `bob` on the first write (row 16), and a second tab sees the write only after a reload (row 19). |
| **3. The pixel lane, statically** | **Every checkpoint still passes by reading; no patch is needed.** The implementer's claim holds: the only `.count` the lane reads is `.rilti .shelf li .count`, whose text is unchanged; the new `.tabs .count` is outside every lane selector; the only text assertion that moved is `next`'s `why`, and it moves on both sides. §9's `playlist` four-edit patch is still owed, but it is C11's, not this slice's. |
| **4. The reading voice** | **Mostly a person.** The reasons, `add to a list…`, *"Nothing here yet."*, *"No lists yet. Name one and this track starts it."*, *"Then it ends — the album runs out."* and *"The sound stopped — the box isn't answering."* are the house's voice. Three strings are a form or a roadmap (§5), and the refused state can print an HTTP status. |
| **5. Reach and dignity** | **The new controls clear the floor; the bar's old ones do not, and the menu/sheet's keyboard story is missing.** Card ▶ 46.75, `.keep` 44.6, `.more` 44.2, back 43.9, lens ≥44 tall, picker rows 44. The bar's five acts are 35.7 px (row 15). The menu/sheet does not move or trap focus or restore it (row 7); the picker field's Escape is a step on the desk (row 8). The rail card's label does carry the reason, and the `⋯` has its own name — C17's two questions are answered yes. `screens.test.js` proves the words and the wiring exist and that every surface compiles; it cannot prove behaviour (and its C3 cell blesses row 1). |
| **6. What the slice broke or left inconsistent** | **The door regressed (row 3); the rest is deferred, not hidden.** The panel's *After this* is honest (`Then it ends` is what this build can say until C12) but it is a section that can never fill; `0 min` is a real number wrong on short records (row 10); §3.3's artist header is unassigned (row 17); the Play tab's lower half (F1) is C9/C10 and is untouched by design; the places count *is* drawn visibly and `pointer-events: none` keeps the press — it does not read as a numberless nav. The album page's verbs always have a shelf album behind them (a key the shelf no longer names falls back a level); the `[later]` keep is correctly not drawn. |
| **7. What is genuinely good** | **See §4.** The rail's identity, the album page, the picker's one-`Change` write, C7's panel, C14's plate and C15's shapes are the toy-removers the spec promised, and the lane's hooks are intact. |

---

## 3. The lane, checkpoint by checkpoint

No checkpoint fails by reading. The table is what each checkpoint reads and why the new markup does not move it; `rilti.mjs` line numbers are the selector or assertion, `[spec]` §9 is the contract.

| checkpoint | what it reads | by reading |
|---|---|---|
| **artists** | `HEAD` (`:849-873`): `data-level`, `header h1/p/.back`, `.tabs .lens` texts + `.active`; `CARDS` (`:826-846`) on the root; the artist card has no `.play`/`.foot`. | **pass.** `lens()` (`:750-751`) reads the button's `textContent`, and the count is a **sibling** span outside the button (`screens.test.js` pins the sibling); the lens's word is the only text node; the root's `.back` is null; the artist branch of `Drill.svelte` still has no `.play`/`.foot`. |
| **albums** | `cards.map(c => c.count)` exactly `N tracks`; `.by` = artist; `.play` + `.keep` present; `.play`'s `aria-label` = `Play “X”`; the cover/order. | **pass.** The card's `.count` text is untouched (the `.length` is a sibling — the spec's own §9); `.keep`'s word ("playlist") is not asserted; the sleeve's ▶ label is unchanged; `Cover`/`.open` unchanged. |
| **notch** | `NOTCH` (`:1189-1216`): `header h1/p/.back` boxes against the gear's corner and the serration; `.tabs` recorded only. | **pass.** The back chip is taller (43.9 px) and `margin-top: -0.15em`; the header sits at `serration + 0.9em` (`.serration-pad` + the page's `--serration-gap`), so all three tops stay below the serration by ~13 px, and `.notch-clear` keeps the horizontal indent. |
| **tracks** | `HEAD` h1/back/level; `SONGS` (`:875-890`): `ol.songs[data-album]`, one `li` per track, `.no` text (no svg before play), `.title`, `.time`. | **pass.** `.album`/`.verbs` are *outside* `ol.songs` and outside `header h1/p/.back`; the row's `.song/.no/.title/.time` are unchanged; `.more` is a sibling and is not read. |
| **cover** | `TILE` (`:903-930`) `card_of(title).querySelector(".open .cover")`; `NOW` (`:932-998`) `.now .cover`, `.what strong`, `.at .clock/.place`, `.progress i`, the bar's box. | **pass.** The card's `.open .cover` is unchanged; the bar's `.clock`/`.place` hooks are kept; `.at`'s size grows but no assertion reads a font size, and the grid gap is what `bar_holds` measures. |
| **background** | `QUEUE` (`:794-825`) data hooks, clock/place formats, `act("Stop the album")`. | **pass.** The bar's `data-*` and the transport labels are unchanged. |
| **play** | `CARDS`' `mark`/`on` on the album card; `QUEUE`'s `place` = `1 of N`. | **pass.** `li.on` and `Cover lit` are unchanged; `place_of` is untouched. |
| **tap** | `row_of(i) = .rilti .songs > li` and its `.song`; `SONGS`; `QUEUE`. | **pass.** The `.song` button is still the row's play press; the `.more` sibling does not overlap the button's centre. |
| **playing** | `BAR_FIT` (`:1347-1385`) + `cast_holds`; `act("Next track")`. | **pass.** `.now .what span` is still the album line; the bar's title/acts/`.at` boxes only move by the new `aria-live` (no box) and the `.at` font (the gap is the grid's 0.75em, and the what column gives way). The red proof writes a long line into the same span and asserts the ellipsis; the span's rules are unchanged. |
| **skip** | `act("Next track")`, `QUEUE`, the history's `skip` fact. | **pass.** Unchanged. |
| **through** | `act("Next track")` to the last row, then the bar gone; the history. | **pass.** Unchanged; the C7 panel is only drawn while the bar is up and is not opened by the walk. |
| **next** | `CARDS` on the Play rail + `why` compared verbatim to the answer's `picks` (`:4137-4173`), `>= 2` chars, `/^[a-z]/`. | **pass, and the one to watch.** The box's sentences changed (C8) on both sides of the comparison, the reason is still lowercase, and the pick's `title`/`why` are the same answer the page drew. The rail's new `.more`/`.by` do not touch `.name`/`.why`. |
| **playlist** | `list_of(name)` (`.lists > li .head .name`), `.head .open` (play), `.drop` (delete), `.tracks li .title`, `nth-child(1) button[aria-label="Move down"]`, a real `location.reload()`. | **pass.** The tab's markup is untouched except the empty-list `<p>` (not drawn for a list with tracks). §9's four-edit patch is still owed for C11; it is not this slice's. |
| **stream** | `NOW`, `act("Stop the sound")`, the bar's line and the no-queue `0 of 0`. | **pass.** The `.stopped` span only appears on `$sound.error`, which the lane does not provoke; the album line is unchanged. |
| **cast** | `NOW`, the `act` labels, the record naming. | **pass.** Unchanged. |
| **library flow** (artists, albums, notch, cover, history) | the same readers, `.rilti-library`'s own corpus. | **pass by reading, and unrun** — the flow needs the owner's box; this audit did not touch it. |

**The implementer's claim** — *"nothing moved but one `.count`"* — is **true for the lane's assertions**:
the new places-row `.count` is outside every lane selector; the album card's `.count` is unchanged; the
only text an assertion compares (the reason) changes on the box's side too. What did move is unasserted
by design: the new `.more`, `.album`, `.verbs`, `.add`, `.tabs .count`, `.new`, `.name-it` are shots in
the next run, not checkpoint changes. **No patch text is needed**; the only lane patch still named in
`[spec]` §9 is C11's `playlist` four-edit patch, for a later slice.

---

## 4. What is genuinely good — do not undo it

- **The rail's identity** (`Play.svelte:96`): `artist · N tracks · length` on every row and the `▶`
  on every sleeve. F2 and F4 are fixed by the cheapest change in the spec; the reasons are now in
  `--text-main` at reading size, and the box's own sentence is the loudest thing under the name.
- **The album page** (`Tracks.svelte`): the sleeve, the facts, `▶ Play`, `＋ Add to a list`, then the
  records — the page F6 said did not exist, with the two verbs as real buttons and the row's `⋯` a
  sibling, never a button in a button.
- **The picker's write** (`lists.js::add/take`): one `Change` carrying the whole ordered `tracks`
  array, the fold re-read before anything is called saved, the tick a drawn path and `on it` a
  sentence. This is the box's one shape used honestly; the `new_list` path is the whole first half of
  the owner's gap working.
- **C7's panel**: `What's on` / `After this` / `Then it ends — the album runs out.` is the one
  question a listening person has, said in the right place; the panel is still one element and the
  strip is still its head.
- **C14's places row**: marks, counts, the plate, no full-width rule — and the count as a
  pointer-events-none sibling is the right answer to the lane's `lens()` text search, with
  `Artists, 2 artists` as the button's own name. It does not read as a numberless nav.
- **C15's shapes and C17's label**: waiting, empty, partial and refused no longer look alike; the
  rail card's label carries the reason, and the `⋯` has a name of its own.
- **The comments argue the deviations** (C12's absence, the empty page, the design's *this month* and
  *most days*) — a reader can see the decision, which is what makes the shorts fixable instead of
  mysterious.

---

## 5. The three worst sentences, and their rewrites

1. **`Nothing tagged as an album yet. Untagged music is a later slice.`**
   (`Index.svelte:309`.) "A later slice" is a project plan; a person has files, not slices.
   **Rewrite:** `Nothing tagged as an album yet. This box files music by its album tag; untagged files aren't shown here yet.`

2. **`A list can start from an album's “Add to a list”, from any track's “More” — or right here.`**
   (`Index.svelte:531-533`.) Three clauses and two quoted labels: a manual, and "More" is a mark, not
   a word a person says.
   **Rewrite:** `No lists yet. Open an album and press Add to a list — or name one here and it's yours.`

3. **`400 A playlist needs a name (only a delete may leave it empty).`** — what the Playlists tab
   renders on a refused write, straight from `fetchE` through `$lists.said` (`Index.svelte:520`,
   `lists.js:55`). An HTTP status line is not the house's voice.
   **Rewrite (in the house wrapper):** `That list didn't save — a list needs a name. Try again.`

**Honourable mention:** `Nothing here yet. Add a whole album from its page, or one track from its
row's menu.` (`Lists.svelte:106`.) It is true and it is the only place the way in is said, but "its
row's menu" is a mechanism. **Rewrite:** `Nothing here yet. Open an album and press Add to a list —
every track on it lands here.`

---

## 6. Recommendation

**Let the owner look — after rows 1 and 2.** The gates are green, the lane reads clean, and the rail
and the album page are a real step out of the toy. But the first thing he will do is the named gap,
and the picker's first list will appear to swallow the track he named it for, and the empty list he
makes will have a play press that does nothing. Fix those two, take row 4's one-line fix with them,
and tell him plainly that the Playlists tab is still C11's — it is the one screen the slice leaves
looking exactly as it did.
