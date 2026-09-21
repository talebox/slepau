# The room — one place for all of it

> **Status: ratified, built (swept 2026-09-11).** The contract the builder
> bench asked a human about, carrying the answers given there: the room merge
> is wanted (the tabs ARE the views), the play room's model is the model (one
> universe, filters narrow it), and **no round trip may sit inside the feel
> loop** — every hover and tap answers in the same frame, persistence rides a
> debounce behind it; built means the merge landed — the delete list is done
> and §5's doors are live — `Filter::Counted`
> (`slepau/kurji/src/db/views.rs:185`), `/kurji/facts/{mine,places}`
> (`slepau/kurji/src/serve.rs:583–587`). This document supersedes the
> un-ratified "fourth room" comments in `Views.svelte`/`Index.svelte` and is
> the contract those files cite from now on.

The one-sentence design: **kurji's web island is one room rendering one
question over everything you own, evaluated locally from a snapshot the box
ships you; the tabs are your saved questions; the rail is how you change the
one you're looking at.**

## 1. The IA

```
BASE                 → Room.svelte    the Library: the blank question, browse mode
BASE/v/{id}          → Room.svelte    same room, saved question loaded
BASE/views           → Views.svelte   the shelf: manage/rename/delete (the ⋯ overflow)
BASE/albums/*rest    → Albums.svelte  unchanged — chunk notes are not questions
BASE/attic/*rest     → Attic.svelte   unchanged — a tree walk is not a question
BASE/views/new       → redirect       BASE, rail open
BASE/views/{id}      → redirect       BASE/v/{id}
BASE/views/{id}/edit → redirect       BASE/v/{id}, rail open
```

- **`Tabs.svelte`** replaces `LensBar.svelte` everywhere. Left: **Library**,
  then every saved view by name (from the `views` socket sub), then **`+`**.
  Right (tool side): Albums · Attic, and a `⋯` to the shelf when the tabs
  overflow (the row scrolls; the active tab stays visible). The prototype's
  twelve lines (`play/Strips.svelte:1170–1184`), grown a database.
- **Library** is the fixed first tab: the blank question, unsaved, both wings.
  It is *not* the `timeline` starter — narrowing the Library writes nothing.
- **`+`** navigates to `BASE` with the rail open and a blank question. **No
  server mint until the person names it** — the name input in the rail head is
  the save affordance (`create_view`, then `navigate(v/{id})`). The
  `is_fresh_untouched` mint-on-New dance and the abandoned-draft courtesy
  delete are gone.
- A **saved view auto-saves**: edits PATCH on one trailing debounce (800 ms).
  The debounce is persistence etiquette only — nothing on screen waits for it.
- **`ViewPage.svelte` is deleted**; its drop-to-fence moves onto `Room` and
  fires only when a saved question is loaded. **`ViewBuilder.svelte` and
  `ViewGrid.svelte` dissolve** into `Room` + `Rail` + `Field`.
- **Two grid modes, one honest signal**: rail closed = **browse** (the
  Library's justified photo flow, view transitions, big cells); rail open =
  **build** (the dense measured field, 34/40/46 px cells — the field of
  meaning you paint). The ✎ on the active tab toggles; the density says which
  activity you're in.

## 2. The snapshot — the box ships you your own facts

The client pulls one snapshot per session (module-scope cache; re-pulled,
debounced, on `media` resource pings and told writes):

| door | serves | shape |
|---|---|---|
| `GET /kurji/facts/mine?after&limit` | every owned record's local facts, bar the ones still crossing | rows `{id, b3, name, kind, size, created, taken?{ts,confidence}, arrival?{how,batch?,path?}, counted, w?, h?, dur?}`, paged ~10k, `more`, `arriving?` (first page only) |
| `GET /kurji/facts/places?after&limit` | where those records sit, pulled lazily (tree layout, machine strip, mtime clock, the resolve readout) | rows `{id, paths:[..], mtime?}`, `more`, `next?` |
| `GET /lanli/marks` | the librarian's own scores, word-major | `{words: [{word, kind: label\|person\|event\|shelf, marks: [[id, score, told]]}], colours: [[id, anchor, purity]]}` — owner-scoped, floored at 0.01, scores 2 dp |

Sizes are known: 10 k records ≈ 1–3 MB facts + 0.7–1.5 MB marks raw, 5–10×
smaller compressed; the play room already swept 30 k records synchronously.
First paint renders as pages land. Scale seam (≥100 k): move the sweep to a
worker, then consider WASM/vectors — named, not built.

**A page costs its own size, and `places` pages a range of ids.** Both doors
walk the asker's ids in order and stop at the page — never the corpus. For
`mine` that reads the obvious way: `limit` rows, resume from the last one
while `more`. For `places` it doesn't, because a row exists only where a
tree names the record: a page examines the `limit` ids after `after` and
answers however many of them are placed, which on a box of drops is often
far fewer, sometimes none. So **`more` can be true with an empty `rows`**,
and the cursor to resume from is `next` — the last id *examined*, which
runs ahead of the last row — never the last row's id. A client loops while
`more`, advancing by `next`. (Before this, one `places` page walked every
tree entry twice and built a path string for every record on the box; a
263 k-record box spent that on each of the fifty-three pages a snapshot
pulls, 408'd every one of them, and stopped answering anything else while
it tried.)

**Still crossing sits out.** dacru sends a run's content first and its
paths last (`docs/anchor.md` §ingest), so between the two an ingested
record holds its bytes and nothing else — no place, and no name, because
the name comes off the tree leg. There is nothing the room can say about
such a row, and a real home ingest makes tens of thousands of them at
once, which is a library of junk crowding out everything that did arrive.
`facts/mine` leaves them out and says how many in `arriving` — **on the
first page and no other**: the count is a pass over everything the person
owns, and re-stating it on every page of a big box is exactly the cost that
hung one. The client keeps what page one said (`fold_arriving`), so a line
drawn from it still can't flicker while the snapshot pages. A record joins
the moment its leg names it. A drop is never this (it carries its filename on the door), and
neither is a record from before the arrival stamp — only an ingest names
its content after the fact.

This is the same idiom the door already had for a record that doesn't know
its full hash yet: sit out until you can answer, rather than answer with
nothing.

**Honesty rule.** Local evaluation must equal the server's answer for
everything it evaluates: same grammar (flat three groups + folders), same
floors (`certain 0.80 · likely 0.60 · maybe 0.01` — `kurji/db/views.rs:674`,
`lanli/tier2.rs:57`), same scores (lanli's own, told/rule = 1.0). What the
snapshot cannot answer is **settling, never guessed**:

- **Semantic text / near**: the live grid gates on the literal claim first
  (substring over name + the record's own mark-words, score 1.0 — "literal
  beats near"), and the box's scored set folds in when `POST /lanli/members`
  answers (debounced ~300 ms, cached per word). Counts wear `…` while a
  dimension settles; nothing is invented meanwhile.
- **mtime clock / machine / tree / places spread**: absent until
  `facts/places` lands; the When strip's Touched clock says it can't read
  rather than reading another clock.

`docs/kurji.md:684–686` ("per-record strength is absent and not faked")
updates, not inverts: strength is still never *invented* — it is now *read*,
because the marks a client holds are the librarian's own numbers.

## 3. The engine — `engine.js`, pure, tested

One synchronous sweep, the play prototype's, over the real grammar:

```js
sweep(snap, question) → {
  ids,                    // matched, ordered (newest | closest)
  total, settling,        // settling: dimensions awaiting a word-set
  strips,                 // per dimension: word → {count, add} scoped all-but-own-dimension
  detents,                // filter_key → [n≥0.80, n≥0.60, n≥0.01] cumulative, scoped
  hist,                   // {from, to, buckets[48]} scoped all-but-date, per clock
  undated,                // {taken, created, mtime|null}
  strength,               // id → score: lanli's closest formula (mean of per-clause bests)
  conf,                   // (id, filter) → best score — rings and washes
  spread,                 // {places|null, loose, undated}
}
question = { membership, q, clock, order, layout }   // q = the live tail, transient
```

- **The grammar is `views.js`'s, exactly**: `all_of` AND, one `any_of` OR
  owned by one dimension, `none_of` NOT, `folders` union on top,
  `folders_out` subtracted (new, §5). No play-ism survives where it disagrees
  with the wire.
- **The live tail is a filter the moment it's typed** (play `:284–296`): it
  gates the grid, carries its own detent row, prices every strip — Enter only
  buys it a durable pill. Typing is a direction again.
- **Closest** mirrors lanli's rank (weighted mean of per-clause bests at the
  0.01 floor, unranked absent) so the web's order and the mount's order are
  one order.
- A chosen filter whose word-set hasn't landed **excludes nothing and says
  so** (`settling`), exactly as the server's `complete:false` refuses a
  subset.

## 4. The rail — play's, faithfully, on the engine

`Rail.svelte` is the extraction of `ViewBuilder.svelte:657–996` plus the head,
re-based on the sweep. Its contract: **takes `question` + `sweep` (+
snapshot-derived offer), emits `change(question)` — it owns no grid, no
network.** Everything below is play's spec, carried over at its exact values:

**Colour** (§1.8 item 1 — the headline):

| surface | value |
|---|---|
| strip `--sc` | Words `hsl(50 70% 55%)` · People `hsl(330 60% 60%)` · Places `hsl(265 55% 62%)` · Shelf `hsl(150 55% 55%)` · When `hsl(35 80% 55%)` · Kind `hsl(205 60% 55%)` · Arrival/Machines `var(--text-muted)` |
| kind chips + lens + glyph | image 205/72 🖼️ · video 282/62 🎬 · audio 152/58 🎵 · document 34/78 📄 · text 58/52 📝 · archive 18/48 📦 · code 320/55 ⌨️ · other 220/8 ❔ — **one table** in `lens.js`, chips and grid agree |
| shelf traffic light | keep 150 · tuck 45 · system 0 |
| vocab chip type hue | label 265 · person 330 · event 190 |
| person hues | evenly spaced, `i·360/N` over the snapshot's people, 60 % sat — dot, chip, slab and ring all read the same table |
| date ramp | `hsl(220−a·195, 65%, 55%)` over the *visible* span |
| strength ramp | `hsl(168−26s, 10+62s%, 26+32s%)` — one hue rising out of the background |
| rings | told/rule (score ≥ 0.999): the certainty ring; literal text hit: gold `hsl(50 90% 60%)` |

**Stillness** (item 4): `.head` 2.6em nowrap; vocab row 6.4em; People open
6.4em; Places open 10.7em scroll-inside; detent rows 1.9em always rendered;
histogram always 48 bars (an empty clock is an empty strip, same height);
Machines strip always present (blank chips until the door answers); `.tip`
and the group-by input live in a fixed-height slot or float — **no slot may
appear, grow, or reflow under a finger.**

**Response** (items 2, 5): every `pick`/`tune`/`drop`/type/drag hits the
engine synchronously — grid, counts, histogram, detents, tree repaint in the
same frame. The only debounces left: the PATCH (800 ms), the members ask
(~300 ms), the marks/facts re-pull on pings.

**The rest of §1.8, all in scope**: distinct lenses per strip (`person`,
`shelf`, `strength`, `token`, `word` join `date`/`kind`/`arrival`/`meaning`;
the legend stops repeating itself — item 6); chip-to-select for detents (a
chosen pill selects on tap, × removes — play `:820–834`); slab first-hover
paints from the local word-tone cache (anchors are in the snapshot); the
resolve *readout* (word → folders with counts, a pure marks×places join) with
its × writing `folders_out` (item 11, unblocked); `+N` honest per the wire's
grammar; quiet pills keep their slots.

## 5. Server work — small, honest, forced by the compiler

1. **`Filter::Counted(bool)`** (kurji): wire `{"type":"counted","value":true}`.
   `is_local` + `matches_local` = `DB::on_the_counter`, `dimension()`
   `"counted"`, invert = Refuse naming the PATCH verb, rows in the three
   filter-enumeration tests. The old counter-only gallery becomes a chip;
   the room's universe is everything (`views.rs:2377` already resolves it).
2. **`Membership.folders_out`** (kurji): `#[serde(default)]`, subtractive twin
   of `folders` in `resolve_membership` — the resolve popover's ×.
3. **`GET /kurji/facts/mine`**, **`GET /kurji/facts/places`** (kurji): the
   facts-door idiom (`db/facts.rs`), owner-scoped and cursored over the
   owner's own id index, shapes as §2. `places` reads the tree's blob index
   per record (`Tree::entries_of`) and folds the same `mtime` clock the
   filter answers by; neither door walks the tree or the corpus.
4. **`GET /lanli/marks`** (lanli): the `vocabulary()` walk floored at 0.01,
   answering `(id, score, told)` per word plus the colours block. Person is
   told-only by construction; shelf derives in the same walk.
5. **Unchanged**: `POST /lanli/members` (the settling path), `views` CRUD,
   the counts door (other callers), `views/{id}/paged` (dacru, compat),
   timeline door (compat). **No per-record score rides the paged answer** —
   open question 4 resolves client-side via marks.

## 6. Web file plan

| file | fate |
|---|---|
| `engine.js`, `engine.test.js` | new — §3 |
| `snapshot.js`, `snapshot.test.js` | new — §2 pulls, cache, ping-driven refresh |
| `Room.svelte` | new — browse flow (All's justified grid + view transitions + selection/upload/delete verbs) ∪ build field; owns `question$`, `view_list$` (single writer — fixes §4.2), drop-to-fence when a view is loaded |
| `Rail.svelte` | new — §4, extracted from ViewBuilder |
| `Field.svelte` | new — the dense measured grid + cell markers (ring/dot/caption) + `N more — narrow it down, or [show more]` doubling (default 400) + tree branch (TreeBox over the *whole* membership — fixes §4.1) |
| `Tabs.svelte` | new — §1; `Albums`/`Attic` swap `LensBar` for it |
| `ViewBuilder.svelte`, `ViewGrid.svelte`, `ViewPage.svelte`, `LensBar.svelte` | deleted |
| `Views.svelte` | slims to the shelf (manage: rename, delete) |
| `All.svelte` | dissolves into `Room` (browse mode is its grid, verbs and transitions — ported, not lost) |
| `lens.js` | play's kind table + glyphs; `person`/`shelf`/`strength`/`token`/`word` lenses; `--tint` 0.4 browse / 0.85 build |
| `rail.js` | strips shaped from the sweep (plan/read-by-index retires); `pin`/`slab_bar`/`sentence_of` stay |
| `views.js` | grammar unchanged + `folders_out` helpers + `counted` chip; `inventory_line` revived for the blank question's head |
| `store.js` | `question$` replaces `lens$/search$/kind$/sort$/lanli_hits$`; `view_list$` fed by Room; MediaDB ping map drives snapshot refresh |

The head reads play's line: `{count} of {total} · {places} places · {loose}
added by hand · {undated} undated`, with the inventory sentence on the blank
question, and it says when a narrowing is transient ("wedding · narrowed —
not saved").

Search unifies: the toolbar search in browse mode **is** the Words tail —
one box, one direction, instant literal, settling semantic.

## 7. What this kills from the findings ledger

(The bench plan itself is gone; `docs/lanli.md`, "The bench (open)", keeps
ids 4.4–4.7 and 4.9.)

§4.1 (the 96-item cap — local ids, windowed render), §4.2 (dead ←/→ —
`view_list$` one writer), §4.7's dead code (`inventory_line` revived;
`FILTER_TYPES` reconciled; the missing contract — this document), and the
two-timelines confusion (§2.4 — one room, one universe). `docs/kurji.md`'s
stale sentence (§4.3) and the strength doctrine (§2's note) get edited in the
same change; `atlas render` last.

## 8. Validation gates

- `agent test kurji`, `agent test lanli` (new doors + filter rows green)
- `web: yarn test` (`node --test` — engine parity cases: the same fixtures
  through `engine.js` and through the server's semantics must agree; grammar
  edge cases from `views.test.js` reused)
- `agent fmt`, `agent check`
- No fed lanes — nothing here touches federation or the wire between boxes.
