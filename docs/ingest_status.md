# Ingest status — one card per run

> **Status: phase 1 built, 2026-09-23.** The web card (two-lane bar, 60 s
> of silence) and the Rust half (the run view on `facts/mine`'s first
> page, the plan riding `X-Batch`) are on `master`; phase 2 (the small
> door) and phase 3 (the receipt) are not. **Amended 2026-09-23:** the
> browser's own drop announces its batch's plan on every file too
> (`media.ts`'s `plan_headers`), and the room's upload card reads
> `landed / announced` instead of summing the parts. The honest open ends
> are at the bottom of §6's phase 1. It answers the
> owner's question — how does a person see an ingest from `dacru`
> happening, live — and it names what cannot honestly be shown: a
> *percentage* is not one of the things this box knows. Read beside
> `docs/dacru.md` (the door's truth: integration by observation, never
> embedding), `docs/anchor.md` §The ingest (the pipeline), `docs/room.md`
> §2 (the snapshot doors and the `arriving` count), `docs/ui/chrome.md`
> (the machine is the only *ambient* status surface; words arrive as
> cards) and `docs/notifications.md` (a notification is a projection of
> domain state, never a stored row).

## The answer in five lines

1. **The unit is the run.** Every `dacru` verb stamps one run id —
   `ingest_<ts>_<6 rand>`, `takeout_<ts>_<6 rand>` (`client/src/batch.rs:69-84`)
   — on every call it makes, and the box keeps it per record as
   `arrival.batch` (`slepau/kurji/src/db/mod.rs:294-306`). Lanli already
   named the run the **arrival** — "the thing the settle line and the
   arrivals shelf speak about" (`docs/lanli.md:235-239`). One run, one
   card.
2. **The event is traffic the box already announces.** The ingest doors
   broadcast a bare `ingest/blobs` once per landed batch and
   `ingest/tree` once per journal call — **per request, never per file**
   (`slepau/kurji/src/ingest.rs:700`, `:1076`, `:1305`). The client
   already hears them (`web/apps/kurji/resource_ping.js:20-25`).
3. **The content is a view, not a counter.** A run's files, bytes and
   how-many-are-still-crossing are derivable from the records the box
   already holds. The same whole-corpus pass that computes `arriving`
   already runs for `GET /kurji/facts/mine`'s first page
   (`slepau/kurji/src/db/facts_mine.rs:151-157`); the run rows ride it.
   Nothing is stored, so nothing can go stale.
4. **The end is `dacru`'s receipt** — "the promise that nothing was
   skipped silently" (`dacru/src/receipt.rs:1-10`). A one-shot `ingest`
   already converges it to the node as one immutable blob and one tree
   entry under `hosts/<host>/.receipts/<out_key>.txt`
   (`dacru/src/send.rs:547-586`); that landing is the only honest "the
   run ended" the box will ever see, and the only place the *why* of a
   refusal exists.
5. **The surface is one card** in the bottom-left stack the islands
   already render (`web/common/comps/Notifications.svelte:6-18`), updated
   in place by id (`web/common/stores/notifications.ts:16-42`) — exactly
   the shape the browser's own upload uses today
   (`web/common/stores/media.ts:40-67`). Not a badge, not a strip: the
   doctrine spends no ambient pixels on status (`docs/ui/chrome.md:275-279`)
   and a fact that needs *reading* arrives as a card (`:290-292`).

**What the box cannot know on its own: the run's *plan*.** The caller
that announces it knows how many files and bytes it set out to send: the
daemon's CLI (`dacru/src/ingest.rs:244-255`, `dacru/src/send.rs:266-280`)
and the browser's own drop, which stamps the same two numbers on every
file of its batch (`web/common/stores/media.ts:27-38`); the box only ever
learns what landed. A caller that cannot say (a mount write, an older
client, a single-file `post`) announces nothing.

**Ruled by the owner, 2026-09-23: a fraction is wanted, and it rides the
simplest pass-through there is.** The plan goes on the run's *first*
request — the same call that already mints `X-Batch`
(`client/src/batch.rs:69-84`) — as two numbers, `files` and `bytes`. No new
endpoint, no new resource, no stored run state, no status file: one
addition to machinery that already crosses, forwarded with the run row the
box already computes. Where a caller cannot say (a mount write, an older
client, a `watch` cycle that has not re-walked), the same card falls back
to counts alone — "so far", never a made-up denominator.

## 1. What `dacru` does today

The pipeline is deterministic and already documented (`docs/anchor.md`
§The ingest, `docs/dacru.md` §Shape); what matters here is *which process
knows what*, and what crosses. The four doors' route constants are
`client/src/batch.rs:40-44`.

| verb | who walks and sends | the wire, in order | the run | on the box at the end |
|---|---|---|---|---|
| `dacru ingest <dir>` | one CLI process: local half `ingest::ingest` (`dacru/src/ingest.rs:244`), wire half `send::run` (`dacru/src/send.rs:122`) | `POST …/ingest/have` (`dacru/src/send.rs:246`) → `…/ingest/blobs` → `…/ingest/blob/<hash>` for what outgrows a batch → `…/ingest/tree` (`:339`) → the receipt (`:155`) | one, per invocation (`dacru/src/send.rs:131`) | records under `arrival.batch`; the receipt as a tree entry under `hosts/<host>/.receipts/` |
| `dacru watch <dirs>` | one poll loop, one pass over every folder (`dacru/src/watch.rs:399-497`) | the same four doors per folder, plus `have` for the receipt | **one per cycle**, shared by every folder (`dacru/src/watch.rs:452`) | records; **no receipt** — the rolling one stays local (`dacru/src/watch.rs:283`) |
| `dacru adopt <dir>` | `ingest::run_local` + `send::send` + a second `have` audit (`dacru/src/adopt.rs:405-460`) | as ingest | one (`dacru/src/adopt.rs:405`) | records |
| `dacru takeout <dir>` | a Takeout reader | `…/ingest/have` → `POST /kurji/kurji` per photo (a **drop**, with `X-Path`) | one, `takeout_…` (`dacru/src/takeout/mod.rs:657`) | named records — the door carries the filename (`slepau/kurji/src/ends.rs:1615-1617`) |
| the live mount | the client core's spool/journal, per op | `/kurji/tree/*` and the upload spool doors, `run = None` | none (empty batch) | records with an empty `arrival.batch` |
| the web's own drop | the browser | `POST /kurji/kurji` per file, `X-Batch = drop_<ts>_<rand>` and the batch's own plan (`X-Batch-Files`/`X-Batch-Bytes`) | one per drop (`web/common/stores/media.ts:7-8,40-46`) | named records; the run row draws the announced whole |

Three facts about the ingest lane decide this whole design.

- **The box's only durable fact is a record**, minted per landed part and
  per finished slice by `record_landed` (`slepau/kurji/src/ingest.rs:187`,
  `:633-641`, `:857`), durable before the door answers. On the ingest
  doors the filename is empty — the batch lane's parts carry none
  (`client/src/batch.rs:278-286`) and the slice lane passes
  `String::new()` (`slepau/kurji/src/ingest.rs:857`). An
  `arrival.how == Ingest` record with an empty `name` therefore means
  exactly "the bytes are here, the path isn't yet"
  (`slepau/kurji/src/db/facts_mine.rs:88-97`).
- **A name arrives only at the tree leg.** The tree door's naming pass
  fills an empty name from the leaf path the caller journals
  (`slepau/kurji/src/ingest.rs:1174-1176`, `:1257-1272`). dacru sends
  content first and paths last (`docs/anchor.md` §The ingest), so a run's
  whole blobs phase is nameless on the box, and the names land in the
  last phase. A run that never reaches its tree leg leaves nameless
  records — and they stay counted (see §3).
- **A refused blob leaves no server-side trace.** The blobs door answers
  the refusal to *dacru* by name (`client/src/batch.rs:114-130`) and
  counts only what landed in its log row (`slepau/kurji/src/ingest.rs:687-693`);
  the receipt is the only artefact that remembers it.

## 2. What is live today, and what it costs the room

**The pings exist and are per batch.** The ingest lane sends two
unaddressed, value-less pings: `ingest/blobs` after a batch (or a slice)
is durable (`slepau/kurji/src/ingest.rs:700`, `:1076`) and `ingest/tree`
when a journal call moved anything (`:1305`). Nothing announces a run
starting, a record being named, or `arriving` changing (`:1291-1299`
logs the receipt but pings nothing of its own). This is *already* the
coalescing the owner asked for: a thousand-file batch is one ping, not a
thousand — unlike the drop lane, which pings `media` once per uploaded
file (`slepau/kurji/src/ends.rs:1657-1659`, `:1529-1541`).

**The client already routes them, and pulls a lot behind them.**
`MediaDB.on_message` (`web/apps/kurji/store.js:231-243`) hands every bare
ping to `ping_effects` (`web/apps/kurji/resource_ping.js:20-25`):
`ingest/*` sets `snapshot: true`, which coalesces into one *whole-snapshot
re-pull* per 2 s window (`store.js:169`, `:218-229`). That pull is the
facts pages plus `/lanli/marks` (`web/apps/kurji/snapshot.js:167-190`)
**and the places walk** (`store.js:139`, `snapshot.js:226-233`) — every
page, from the start, every time. On a large box that is real work per
2 s during an ingest, and it is what the room currently pays for a
number it never draws.

**The count is already here and nobody draws it.** `MinePage.arriving`
is the number of owned records with bytes and no name, computed on the
first page only (`slepau/kurji/src/db/facts_mine.rs:71-80`, `:151-157`);
the client folds it (`web/apps/kurji/snapshot.js:87-93`) and **nothing
renders it** — `docs/ui/audit_kurji.md:195-210` (K5) recorded that gap
and where its line belongs. Two things K5 did not have: the number is
box-wide (all runs at once, no identity), and it can be a permanent
state, not a live one.

**The one visible signal today is unnamed.** `ingest/` is not in the
socket's `quiet_resources` (`web/apps/kurji/store.js:180-185` declares
only `media/`), so every ingest ping turns the corner gear
(`web/common/stores/socket.ts:713-715`). A large ingest is hours of
gear-pitches about a wait nothing names — precisely the state
`docs/ui/chrome.md:327-341` calls "stuck rather than ambient", and
precisely the thing the repo's own rule is about: a wait the screen
never names is a wait a person reads as broken
(`web/apps/kurji/correlation.js:231-234`, `docs/room.md:466-469`).

**The librarian's line does not cover it.** "Librarian: still reading…"
opens only for a drop the page itself watched
(`web/apps/kurji/Index.svelte:59-70`, `:163-167`), so a terminal or
watched-folder ingest gets no line at all. And `GET /lanli/arrivals`
rows an ingest run by `arrival.batch` with `files`/`reading`/`settled`
(`slepau/lanli/src/arrivals.rs:62-84`) is pull-only, settles by a
six-hour quiet window, and is read by nothing (`docs/lanli.md:670-673`).
It is the librarian's *reading* clock, not the box's *arriving* one.

## 3. What would be a lie

| the state | who knows it | what the box can say | what would be a lie |
|---|---|---|---|
| the run started, and how big it will be | the caller that announces it: the CLI (`dacru/src/ingest.rs:244-255`) or the browser's own drop (`web/common/stores/media.ts:27-38`) | the announced plan, kept with the run (`slepau/kurji/src/db/plans.rs`) | a denominator the caller never announced, a percentage the plan cannot give, any ETA |
| files landed, bytes landed | the box, from its own records | counts, summed sizes, per `arrival.batch` | — |
| still without a name | the box (`still_arriving`) | how many are crossing | "still working" — a dead run's crossing records stay counted (`slepau/kurji/src/db/facts_mine.rs:88-97`) |
| names, places | the box, at the tree leg | a record left the crossing count | "filed" before the tree leg lands |
| the run ended | `dacru` | the receipt's landing is the box's only end signal | "done" inferred from silence |
| refused, skipped, and why | only the receipt | nothing on the wire today | "N failed" from the box; refusals are not recorded server-side |

Two consequences worth writing down before any code:

- **No percentage, ever, from the box.** A fraction rides the caller's
  announced plan (§4's ruling): a denominator the caller said, never a
  rate the box guessed from the clock. Without a plan the card counts
  "so far" and says no total at all.
- **Silence is not success.** A run whose content the box already holds
  creates no records at all — `record_landed` joins the existing record
  and stamps nothing (`slepau/kurji/src/ingest.rs:244-268`) — so a
  re-run that moved nothing will card nothing. The CLI says it
  ("Your node already has every file.", `dacru/src/send.rs:258-262`);
  the box has nothing to say, and saying nothing is correct.

## 4. The decision

**One card per run, fed by a run view, resolved by the receipt.**

- **Why a card, and not a badge or a strip.** The chrome's doctrine is
  decided and dated: "the machine is the only status surface … no
  badges, no pills, no per-island status bars" and "if a fact needs
  *telling*, it turns, jams or tints the machine; if it needs *reading*,
  it arrives as a card" (`docs/ui/chrome.md:275-279`, `:290-292`). An
  ingest that a person wants to watch needs reading, not telling. An
  Attic badge would also be a place claim an in-flight record cannot
  answer — a crossing record has no place to be counted under
  (`docs/room.md:257-266`) — and would need new server paging machinery
  for a number that already exists.
- **Why not the room's head line (K5's placement).** K5 put the
  *`arriving`* count in the room's head because the librarian's line —
  the toast — is another number's voice, and two numbers must not both
  speak (`docs/ui/audit_kurji.md:204-210`). This design keeps that
  intact by giving the *ingest* a card only when it is a run with
  activity, and leaving `arriving`'s own quiet line for the box-wide
  residue (a crossing record from a dead run, a record the room can
  never draw). If both are built they must be one voice: the card while
  a run is live, the room's line for what outlives it, never both at
  once.
- **Why the view and not accumulated counts.** A count summed from pings
  on the client is "since you connected" the moment a socket lags or a
  page opens mid-run, and the repo refuses bookkeeping on principle
  ("the view is the content", `docs/notifications.md:45-52`). The run
  view is derived from the box's records per request, so it self-heals
  after any gap and can never accumulate a lie.
- **Why the receipt for the end.** It is dacru's own words, it is
  already durable and content-addressed on the node for the one-shot
  ingest, and it is the only place "12 skipped, 1 refused, and here is
  why" exists (`dacru/src/receipt.rs:1-10`).
- **The card's lifecycle.** Open on a run that is news; hold its id
  (the run's own id) so every update replaces the same node; resolve
  when the run's crossing is empty and its newest record has stopped
  moving; fade in 10 s like the browser's own upload card
  (`web/common/stores/media.ts:62-66`). A socket that missed everything
  shows a dot, not a bubble: open only when `crossing > 0` or the run's
  last record is within the news window (`docs/notifications.md:256-261`
  is the budget this borrows).
- **Its own drop stays the page's.** The browser's upload card already
  narrates a drop the page started (`web/common/stores/media.ts:40-67`),
  and the id it mints is the same string the box keeps as
  `arrival.batch` — so the card module suppresses any run id the page
  itself minted, and one arrival gets one voice.

### 4b. The bar — the owner's ruling, 2026-09-23

One card, **one bar with two overlaid lanes**, 2.6em tall — the rail's own
axis height, so the room keeps one bar language
(`web/apps/kurji/Correlation.svelte`'s `.axis`):

- **Top lane: files. Bottom lane: bytes.** Each fills left→right against
  its own total, one drawn over the other in the same 2.6em. The point is
  the *divergence*: four thousand small files race the file lane while the
  byte lane crawls; one big video does the reverse. The gap between the
  lanes is the shape of the wait, and it needs no sentence.
- **The lanes are told apart by weight, not colour**: the file lane as the
  rail's dashes (thin, brighter), the byte lane as the solid ground. Two
  same-hue halves otherwise read as one dirty bar.
- **The numbers sit inside the bar, at its two ends**: files left
  (`1,240 / 5,000`), bytes right (`184 MB / 2.1 GB`), pretty-printed by
  `bytes_to_pretty` (`web/common/utils/utils.js:98`) — with two traps to
  fix at the call site or in the function: it returns **`undefined` for
  0** (a bar at t0 must not read "undefined / 2.1 GB") and it is
  1024-based ("KB"). Counts are `count_word`'s; the two formats must not
  collide in one line.
- **Nothing jumps.** `font-variant-numeric: tabular-nums` (the rail's
  `.line` already sets it) plus a fixed `ch` width per end, sized for the
  worst case. Text over fill is the contrast risk: keep the fill
  low-alpha and prefer the unfilled side for the numbers.
- **The title is a nice-to-have, and only what falls out of the wire**:
  "Ingestion of `<folder>` from `<machine>`". The host is derivable from
  the tree leg (`hosts/<host>/…`); the path exists only if dacru's own
  batch carries it (ingest records land nameless; the name arrives at the
  tree leg) and one `watch` run spans every folder. Absent either, the
  card says "Ingestion" and no more.
- **Lifetime: updated in place, hidden 60 s after the last event**
  (owner, 2026-09-23). Every event refreshes the card and restarts its
  timer; 60 s of silence and it leaves. No separate "quiet" copy, no
  animated fill, no sound, no badge.
- **The browser card's own lane — amended 2026-09-23.** The drop's own
  card (`web/common/utils/uploads.js`'s `upload_row`) drew its files
  denominator as `done + left + failed`, but `batch_upload` splices the
  in-flight file out of its queue before awaiting it
  (`web/common/utils/utils.js`), so a three-file drop read `0 / 2` at the
  first progress report. The lane now reads `landed / announced`:
  `batch_upload` stamps the batch's whole (`files.length`, the same number
  `X-Batch-Files` carries) on every status event, so the denominator never
  shrinks — a failed file leaves it whole, and the files lane honestly
  stops short at `2 / 3`. The byte lane is unchanged: it already added the
  batch's real byte total to the in-flight `loaded`.
- **Everything else is optional** — a click-through to the receipt, a
  "crossing" shade, a stalled line — only where it falls out of data
  already in hand. This is a minimal status in the UI.

**The bar is the whole ask.** Owner, 2026-09-23: "the rest of the plumbing
shouldn't be hard either, it's just a good amount of touchpoints of
pass-through" — so every phase below takes the cheapest path that shows the
true number, and no phase adds machinery for the title, a percentage, a
rate or a graph.

## 5. The shapes

**Phase 1 — the run view rides the snapshot's first page** (additive,
`serde(skip_serializing_if)`; an old box sends nothing and an old client
cannot notice):

```jsonc
// GET /kurji/facts/mine — first page only, beside "arriving"
"runs": [
  { "run": "ingest_1a2b3c_x9y8z7", // arrival.batch, the run's own id
    "files": 3412,                  // my records this run landed (named + crossing)
    "crossing": 1204,               // of those, still without a name (still_arriving)
    "bytes": 138412032000,          // their sizes, summed
    "first": 1758092401,            // created of the oldest, unix seconds
    "last": 1758095998 }            // created of the newest — the client's liveness read
```

- **Minted** in `slepau/kurji/src/db/facts_mine.rs`'s `facts_mine_page`:
  the first page already makes one pass over `owned(owner)` for
  `arriving` (`:151-157`) — that `.count()` becomes a fold that yields
  both. A record whose `arrival.batch` is empty is not a run (the
  mount's write-through); the fold keeps only runs with a record newer
  than a window (proposal: 24 h) and at most a handful (proposal: 8),
  newest first, so an old box's map cannot grow with its history.
- **Consumed** by a new pure module beside `resource_ping.js` (proposed
  name `ingest.js`): `fold_runs(snap, page)` in `snapshot.js`'s
  page-one-only idiom (`web/apps/kurji/snapshot.js:87-93` — a page that
  omits the field leaves the snap alone, which is what keeps a line from
  flickering), with the diff, the words and the lifecycle beside it, so
  `node --test` can hold all of it without a socket.

**Phase 1 — the plan rides `X-Batch`** (the ruling in §4's amendment;
additive, and absent-safe in both directions):

- `client/src/batch.rs` stamps two more headers beside `X-Batch` on every
  call of a run — `X-Batch-Files: <n>`, `X-Batch-Bytes: <n>` — from the
  numbers its caller already computed (`dacru/src/ingest.rs:244-255`). A
  caller that cannot say omits them; an older client never sends them.
- The ingest door reads them beside `X-Batch` and keeps them **with the
  run**, never with each record: one entry per run id, written once, so
  nothing about a run's *progress* is ever stored. Where that entry lives
  is the implementer's call — whichever of the box's own tables already
  keys by run id — and it is not a file, a sidecar or a cache.
- **The browser's own drop announces it too** (owner's report,
  2026-09-23): `web/common/stores/media.ts`'s `plan_headers` stamps the
  two numbers on every file of a `post_many` drop, and the drop door
  (`slepau/kurji/src/ends.rs`'s `media_post`) keeps them with the run the
  same first-sight way the ingest doors do — one helper
  (`crate::ingest::note_plan`), both doors. A single-file `post` sends no
  `X-Batch` and carries no plan; zero and malformed numbers still read as
  "the caller could not say". The drop's `files` is what the person set
  out to send: content-hash dedup can land fewer records, and the run row
  then shows fewer files landed against the announced whole — the same
  asymmetry the daemon lane has.
- The run row grows two optional fields; an old box's row is what it was:

```jsonc
"plan_files": 3412,          // omitted when the caller could not say
"plan_bytes": 138412032000
```

- **The client's bar** draws `landed / plan` when both are present, and its
  "so far" fallback (counts, no denominator) when they are not.

**Phase 2 — the small door** (the cost fix, not a new truth):

```jsonc
// GET /kurji/ingest/runs   (owner-scoped, GET, no body)
{ "now": 1758096000, "runs": [ /* the same rows as above */ ] }
```

- One pass over `owned(user)`, no rows, no marks, no places — the walk
  `arriving` already pays once per snapshot pull. Rate: the client asks
  at most once per coalescing window while `ingest/*` pings arrive.
- With it, an ingest ping stops re-pulling the whole snapshot: the facts
  (and marks) refresh stays, the **places walk drops out of the ingest
  trigger** (`store.js:139`) — a crossing record has no place by
  definition (`docs/room.md:257-266`), and a newly named one keeps its
  place until the run resolves.

**Phase 3 — the receipt is the ending** (one ping, at the boundary, and
the bytes that are already on the node):

```jsonc
// a broadcast addressed to the run's owner:
// ResourceMessage::from((resource, users, value)) — common/src/socket.rs:139-152
{ "resource": "ingest/receipt",
  "value": { "run": "ingest_1a2b3c_x9y8z7",
             "host": "anna-laptop",
             "path": "hosts/anna-laptop/.receipts/<out_key>.txt",
             "hash": "<64hex blake3 of the receipt's bytes>",
             "size": 4123 } }
```

- **Minted** in the tree door's `.receipts` branch
  (`slepau/kurji/src/ingest.rs:1291-1299`), where the request's `X-Batch`
  (`:821`), the host and the user are already in hand, and the address
  precedent is the drop lane's own `media/<id>` ping
  (`slepau/kurji/src/ends.rs:1190-1194`). It carries no counts: the
  content is the receipt.
- **Consumed** by the card module, which fetches
  `GET /kurji/blob/<hash>?name=<out_key>.txt` — the attic's owner-gated
  blob door (`slepau/kurji/src/attic.rs:564-631`), already there — and
  folds it with a pure `receipt_summary(text)` reader. The reader must
  be pinned against the same fixture lines the Rust tests use
  (`dacru/src/receipt.rs:527-535`), because the receipt is a seam with
  three readers already (`:1-10`), and for a watcher's **rolling**
  receipt the summary is the newest `sync` line with matching `run`
  (`dacru/src/receipt.rs:112-133`) and the lines after it.
- If the receipt cannot be read, the card still resolves, with where the
  receipt is — never silence, never a red banner.

**What stays untouched.** No stored notification, no run table, no
dacru status file (`dacru/src/status.rs:8-14`), no change to
`facts/mine`'s rows, no new client socket, no `lanli` door, and nothing
about the ingest doors' request/response shapes.

## 6. The phases

### Phase 1 — one card, per run, from the box's own count

*The smallest honest thing: the number the box already computes, given a
run's identity, drawn where a fact that must be read already goes.*

- **Files.** `slepau/kurji/src/db/facts_mine.rs` (the fold, `MinePage.runs`,
  its tests: `facts_pages_are_cursored_without_touching_the_rest_of_the_box`
  grows a runs assertion); `slepau/kurji/src/views.rs` (`facts_mine`'s
  doc only); `web/apps/kurji/snapshot.js` (fold + the returned shape);
  a new pure `ingest.js` beside `web/apps/kurji/resource_ping.js` and its
  `node --test` file; the island wires it where the librarian's line
  lives today (`web/apps/kurji/Index.svelte:115-140`) and cleans it up
  on destroy (`:194-201`); `web/apps/kurji/store.js:185` gains `ingest/`
  to `quiet_resources` so the gear stops pitching on every batch.
- **The plan rides the run's first request** (§4b's ruling):
  `client/src/batch.rs` puts `files` and `bytes` on the run's opening call
  beside `X-Batch`, and the box keeps them with the run row — two numbers
  and no new message. Where they are absent the card draws counts with no
  denominator.
- **The bar.** The card's own markup (the two lanes, the two ends, the
  fixed widths) and a pure `bar_fraction(files, bytes, plan)` shaper in
  `ingest.js`, so the arithmetic and the `bytes_to_pretty` traps are held
  by `node --test` rather than by a template.
- **Risk.** `facts_mine` is load-bearing and cost-pinned; the new field
  must be optional, absent-able and page-one-only, and the fold must
  leave an old snap alone.
- **Measured, 2026-09-23.** The fold is **not** free: at 200k records an
  ignored test (`the_run_fold_stays_within_the_count_it_replaced`) has
  `count` at ≈ 5.8–7.0 ms and the fold at ≈ 11.7–14.9 ms, roughly 2× in
  a **debug** binary — the same single pass, but an arrival look-up and
  integer adds that a release build inlines away. The assertion allows
  4× + 50 ms, so it passes; the claim worth keeping honest is *"the same
  pass, no second corpus pass"*, not "no more than the count".
- **Where the plan lives** (the implementer's call, §5): the box has no
  run table, so the two numbers are one whole-restated JSON map under a
  new spine key `K_INGEST_PLANS` (`slepau/kurji/src/db/plans.rs`),
  written once per run, pruned at two run windows, mirrored in memory
  like the views. Not a file, not a sidecar — the spine is the truth.
- **Still owed, phase 1, 2026-09-23.** `slepau/talebox/tests/it/takeout.rs`
  asserts `arriving == 0` on its `facts_mine` answer and now also sees a
  run row; an end-to-end cell that a plan really rides the door
  (`slepau/talebox/tests/it/ingest.rs`) is unwritten; and the plan-store
  round trip through export/import is seeded in `populated_box` but not
  yet pinned by its own assertion. Quieting `ingest/` removes today's only
  visible signal — acceptable only because the card replaces it (an
  older client stops ticking and shows nothing; name that trade when
  shipping). The card's words are new user-facing copy; the repo has a
  voice audit (`docs/voice_audit_2026-09-12.md`) and §8 leaves the
  wording to the owner.
- **Measure.** One ingest of ~5k files, room open, dev lane: the card's
  final count must equal the CLI's own "Sending N files" line; the
  nginx log's `facts/mine` page asks and `/lanli/marks` asks before/after
  (the pull count must not rise); the gear's pitches during the ingest
  (zero after the quiet declaration); a person watching says whether the
  count *moves* legibly (it should step per batch, not flicker).

### Phase 2 — the cost under the card

*Independent of the notification: an ingest currently costs the room a
whole-snapshot re-pull every two seconds, places walk included.*

- **Files.** `slepau/kurji/src/serve.rs` (one route beside
  `facts/mine`'s, `:582-585`), a handler beside `views.rs`'s `facts_mine`
  reusing the phase-1 fold; `web/apps/kurji/resource_ping.js` (route an
  `ingest/*` ping to the runs ask, and say in the pure rule whether it
  is a *snapshot* trigger); `web/apps/kurji/store.js` (the ingest ping
  no longer fires `maybe_refresh_snapshot`, or fires it without the
  places walk).
- **Risk.** Two sources for one number during a transition; the room must
  still show newly named records (keep the facts refresh; only the
  places walk and the page count shrink); a new owner-scoped door is a
  new gate to keep honest (login required, no cross-member rows).
- **Measure.** The same 5k ingest, before/after: requests and bytes per
  ingest with the room open, `facts/mine` page count, `/lanli/marks`
  count, places pages (should fall out), and the box's pass cost per ask
  (one `owned()` walk — the same one `arriving` pays).

### Phase 3 — the receipt ends it

*The run's own words, once, at the boundary — and the watcher gains the
one thing it lacks.*

- **Files.** `slepau/kurji/src/ingest.rs` (the `.receipts` ping, addressed
  and valued); a pure `receipt_summary` beside the card module and its
  test; the card's resolve branch; `dacru/src/watch.rs` (converge the
  rolling receipt after a pass that carried something, as
  `dacru/src/send.rs:155` already does for a one-shot ingest).
- **Risk.** The receipt's format is a seam with three readers — the JS
  reader must be pinned to the Rust fixtures and must tolerate unknown
  line kinds. The watcher's rolling receipt grows forever and would be
  re-uploaded per changing pass (bounded by its size; a tail-only
  convergence is the alternative if it is ever a problem). The done
  event is best-effort by the notification doctrine: a socket that
  missed it shows nothing new and the receipt is still walkable in the
  Attic. And a *failed* convergence is dacru's own problem, already said
  on its terminal (`dacru/src/send.rs:155-165`).
- **Measure.** On a real run with a refusal: the card's summary equals
  the receipt's own totals, the refusal's `why` is readable through the
  card's click-through, and a watch pass's card (once convergence lands)
  names its own numbers. The fixture is the Rust test's own lines, so a
  format drift fails a test rather than a person.

## 7. What I ran, and what I did not verify

Nothing here was executed against a live box. This is a read of the tree
at `e39c248a`, file by file, plus three cheap things: the doc gate
(`nu -c 'use scripts/agent.nu *; agent guards'` — all four lanes green),
the pure routing suite `node --test web/apps/kurji/resource_ping.test.js`
(5/5), and the one-liner it pins, `ping_effects('ingest/blobs')` →
`{views: false, snapshot: true}` — the claim in §2 that an ingest ping
reaches the snapshot refresh with no subscription. No build, no dev
lane, no browser and no socket was opened; every latency and cost number
in this doc is either read off a constant in the tree
(`INGEST_IN_FLIGHT` = 4, `SNAP_COALESCE_MS` = 2000, `MAX_PARTS` = 1000)
or is a *proposal*, and no request counts were measured. The two cost
claims a fix must confirm first are §2's snapshot re-pull (facts + marks
+ places per 2 s window) and §6's pass cost per runs ask.

## 8. Open questions — the owner's to rule

1. **Voice.** The bar carries the status, so no three-state prose is
   needed (owner, 2026-09-23: minimal). Any words that survive must not
   invent a verb the room uses differently ("filed" is lanli's,
   `docs/kurji.md:1595-1605`; "Still on its way" is the mount's,
   `web/apps/kurji/Attic.svelte:345`).
2. **Reach.** The card lives in the island that renders the stack
   (`web/apps/kurji/Index.svelte:253`) — visible in the media room, not
   on home or in the editor. Making it page-global means the shell
   rendering the stack, which `docs/ui/chrome.md` would want a ruling on
   first.
3. **Should an ingest tick the gear at all?** Phase 1 proposes
   `ingest/` be declared quiet (`web/apps/kurji/store.js:185`). It is a
   person's act from another machine, not the box's homework — but it is
   also an hour of pitches about a wait the card now names.
4. **The suppression list.** The page's own drop is suppressed by id;
   should `takeout_…` runs (dacru, but a drop on the wire) card too, or
   are they imports that deserve their own sentence?
5. **Window and cadence.** Ruled in part (2026-09-23): the card hides
   **60 s after the last event** (§4b). Still open: how long a run stays
   in the view (proposal: 24 h), how many (proposal: 8), how often the
   card may ask (proposal: the 2 s window the pings already imply).
6. **The click.** Should the resolved card open the receipt (the Attic
   walk at `hosts/<host>/.receipts/`, or the blob directly), and does the
   card name the machine at all in phase 1–2 (the host is only knowable
   from the tree leg today)?
7. **Watched folders.** Phase 3 converges the rolling receipt per
   changing pass. A receipt names paths; a watcher's receipt names the
   folders a person keeps — a standing file. Ruling wanted before it
   ships, even though one-shot ingests already converge theirs.
8. **A fraction, ever?** **Ruled, 2026-09-23: yes** — files and bytes
   landed of their total, off the plan that rides the run's first request
   (§4b). A *percentage in words* stays out; the bar is the fraction.
