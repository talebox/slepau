# The pair's sentence, and a pair's search hit — 2026-10-09

Worktree `mush/425`, forked from `master`'s tip (`1a29bb32`, `a351d88a`,
`b4048ba7` carry the sibling's marks wave — left exactly as found). Two
leftovers from the wave that made a pair's row read the other person
(`slepau/tavla/src/conversation/view.rs::row_title`): the notice sentence that
still named the room, and a search hit that still showed the stored name.

## 1. Where pair-ness lives

**The app side: the box's own row.** `view.rs::Summary::pair`, computed in
`summary()` as `others(&room, member).len() == 1`, from the new one-read helper
`others` that `row_title`'s pair rule itself now uses — one computation, one
home. `Summary::named` is untouched and keeps its meaning (a stored title is
still a name; a pair's is `named: true`). `notify::Item::pair` carries the
field across the wire; `chat_item` reads `row["pair"]` (absent → false, so a
row from an older box still names its room). `chat_notice` reads
`item.named && !item.pair` for its sentence, while `Notice::room` is
`(item.named || item.pair)` — a pair keeps its bubble title (the person) even
when the box stored no title, which is the half this change must not break.

**The web side: its own rule, the brief's prescribed fix.** It does not read
`pair`; `lib/notices.js::words` now passes `others(row.members, me)` to
`rooms.js::named_room`, and `create_chats` takes `me` (`store/views.js` hands
it in, as it already hands in `open`/`front`). `named_room`'s own doc no longer
states a gap.

### The sentences (before → after)

| | before | after |
|---|---|---|
| box, pair, person | `milo wrote in milo.` | `milo said something.` |
| box, pair, box | `Lyra finished in milo.` | `Lyra said something.` |
| box, group | `anna wrote in the kitchen.` | unchanged |
| box, pair, search hit title | `rubend` | `milo` |
| web, pair | `milo wrote in milo.` | `milo wrote.` |
| web, group | `anna wrote in the kitchen.` | unchanged |
| web, room with no name | `anna wrote in a chat.` | `anna wrote.` |

The two surfaces' prose differs on purpose (the brief: do not unify): the box
`says something.`, the web writes/finishes. The brief's parenthetical — "each
keeps the wording it already uses for a room it does not name" — holds for the
box but **not** the web: the web's old wording for a room with no name was
`anna wrote in a chat.`, itself a room clause. Rather than add a pair-only
branch beside it, `sentence` now drops the room clause whenever there is no
name to say (the `a chat` stand-in removed) — the box's own rule, in the web's
own prose.

## 2. Cells and their revert proofs

Each cell was reverted in place, watched to fail, then restored.

- **box, a pair's sentence** — `app/src-tauri/src/notify.rs::tests::a_pairs_sentence_names_no_room`.
  Revert `chat_notice`'s `let named = item.named && !item.pair;` to `item.named`
  → fails `milo wrote in milo.` vs `milo said something.`. Revert
  `room: (item.named || item.pair)` to `item.named` → fails the unnamed pair's
  `bare.room`, `None` vs `Some("milo")` (the bubble's own title).
- **box row says it, on the wire** — `view.rs::tests::a_pair_is_named_by_the_other_person_even_when_a_title_was_stored`
  (and `a_group_keeps_its_stored_name`). Revert `pair: beside.len() == 1` to
  `pair: false` → the cell fails on `row.pair` and the printed `pair`.
- **box search hit** — `view.rs::tests::a_pairs_search_hit_shows_the_person`.
  Revert `hit`'s `row_title(tree, &room, user)` to `title(tree)` → fails
  `"rubend"` vs `"milo"`.
- **web words/sentence** — `web/apps/tavla/notices.test.js`, `a pair's sentence
  names no room: ...`. Revert `words`'s `named_room(row?.title, others(people,
  me))` to `named_room(row?.title)` → fails `milo wrote in milo.` vs
  `milo wrote.`. Put the `a chat` fallback back in `sentence` → the same cell
  (and the words cell above) fails `milo wrote in a chat.`.

Changed fixtures that were not themselves new cells: the app's `chat_row_named`
now sets `"pair": people.len() == 2` (the box's own read, stood in for), and the
group sentence/record cells moved to three members — a two-person room is a
pair now, and those fixtures claimed to be a named group.

## 3. Gates (2026-10-09)

- `nu -c 'source scripts/source.nu; agent fmt; agent guards; agent check; agent clippy'`
  — all OK; `marks_draw OK`.
- `cargo test -p tavla` — 410 passed, 0 failed.
- `cd app && cargo test` — 163 passed, 0 failed. Needed
  `nu -c 'source scripts/source.nu; optics render'` first: `app/src-tauri/icons/`
  is generated and gitignored, so a fresh worktree cannot build the Tauri
  context without it.
- `cd web && yarn test` — **not fully run**: this worktree has no
  `web/node_modules` and installing is forbidden. Every failing file is one
  that imports `svelte` (`ERR_MODULE_NOT_FOUND`). The three tavla files that
  need no dependency pass: `node --test apps/tavla/notices.test.js
  apps/tavla/rooms.test.js apps/tavla/search.test.js` → 67 passed, 0 failed.

## 4. What waits for the owner's release

The box runs an Oct 8 build and he deploys by hand: `Summary::pair` and the
search title reach his phone only with the release he ships. The app-side
sentence would show at install, but the phone belongs to the other child
tonight, so it was not run here. Nothing was deployed, published or installed
on `rubendpc`; no server, port or phone was touched.

## 5. Where the brief and the code disagreed

- "the web's `milo wrote.` (each keeps the wording it already uses for a room it
  does not name)" — the web's existing wording for such a room was `milo wrote
  in a chat.`, not `milo wrote.`. Resolved as in §1: the brief's outcome is
  kept and the general rule behind it is one rule per surface, rather than a
  new pair-only branch.
- `Notice::room` had to widen to `item.named || item.pair`; the brief asks only
  that the bubble title keep working, and `item.named` alone would drop it for a
  pair the box never titled.
