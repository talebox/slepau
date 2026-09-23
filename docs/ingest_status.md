# Ingest status — one card per run

> **Status: built 2026-09-23 — the run's end state is the box's own.** The
> card (two lanes, the verdict's own words), the run view on
> `facts/mine`'s first page (with the box's clock beside it), the plan, the
> **end door** (`POST /kurji/ingest/end`), the run's stored state
> (`slepau/kurji/src/db/plans.rs`) and dacru's end calls are all on the
> branch. **Ruled 2026-09-23: a run is a lease, and the end request is a
> cheap, optional accelerator** — a lost end costs time, never truth
> (§4c). The study's three runs (two killed mid-stream, one finished
> with its receipt) are what the ruling was read from. The old
> phase 2 (a separate runs door) is **not built and this design does not
> need it**: the ingest ping's whole-snapshot re-pull is still the room's
> cost, named in §7. It answers the owner's question — how does a person
> see an ingest from `dacru` happening, and how do they know it ended — and
> it names what cannot honestly be shown: a *percentage* is not one of the
> things this box knows. Read beside `docs/dacru.md` (the door's truth:
> integration by observation, never embedding), `docs/anchor.md` §The
> ingest (the pipeline), `docs/room.md` §2 (the snapshot doors, the
> `arriving` count and the run rows) and `docs/notifications.md` (a
> notification is a projection of domain state, never a stored row).

## The answer in five lines

1. **The unit is the run.** Every `dacru` verb stamps one run id —
   `ingest_<ts>_<6 rand>`, `takeout_<ts>_<6 rand>` (`client/src/batch.rs:69-84`)
   — on every call it makes, and the box keeps it per record as
   `arrival.batch` (`slepau/kurji/src/db/mod.rs:294-306`). The run id keys
   the box's own small state too, one entry per run
   (`slepau/kurji/src/db/plans.rs`). Lanli already named the run the
   **arrival** — "the thing the settle line and the arrivals shelf speak
   about" (`docs/lanli.md:235-239`). One run, one card.
2. **The event is traffic the box already announces.** The ingest doors
   broadcast a bare `ingest/blobs` once per landed batch and
   `ingest/tree` once per journal call — **per request, never per file**
   (`slepau/kurji/src/ingest.rs:700`, `:1076`, `:1305`). The client
   already hears them (`web/apps/kurji/resource_ping.js:20-25`).
3. **The content is a view, not a counter.** A run's files, bytes,
   how-many-are-still-crossing **and its verdict** are derived from the
   box's own state on every read. The same whole-corpus pass that computes
   `arriving` already runs for `GET /kurji/facts/mine`'s first page
   (`slepau/kurji/src/db/facts_mine.rs`); the run rows ride it, and the
   page carries the box's clock (`now`) so no client ever subtracts its
   own. Nothing derived is stored, so nothing can go stale.
4. **The end is a lease with three words, and a receipt outranks them
   all.** The box heard from a run on every door call carrying its
   `X-Batch` (`seen`); the caller can *say* it is done
   (`POST /kurji/ingest/end`, `ended`); dacru's tail files the receipt
   (`receipt`) — the only artefact that carries *what was skipped and
   why*. A lost end costs time, never truth: the lease ages out to
   `stopped` on its own.
5. **The surface is one card**, in the bottom-left stack the islands
   already render (`web/common/comps/Notifications.svelte:6-18`), updated
   in place by id (`web/common/stores/notifications.ts:16-42`), wearing
   the box's verdict in its own words (§4c). Not a badge, not a strip: the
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
| `dacru ingest <dir>` | one CLI process: local half `ingest::ingest` (`dacru/src/ingest.rs:244`), wire half `send::run` (`dacru/src/send.rs:122`) | `POST …/ingest/have` (`dacru/src/send.rs:246`) → `…/ingest/blobs` → `…/ingest/blob/<hash>` for what outgrows a batch → `…/ingest/tree` (`:339`) → the receipt (`:155`) → `POST …/ingest/end` (`dacru/src/send.rs`'s `announce_end`) | one, per invocation (`dacru/src/send.rs:131`) | records under `arrival.batch`; the receipt as a tree entry under `hosts/<host>/.receipts/`, **kept with the run** (the card's `done`); the end stamp as `ended` |
| `dacru watch <dirs>` | one poll loop, one pass over every folder (`dacru/src/watch.rs:399-497`) | the same four doors per folder, plus `have` for the receipt, plus one `…/ingest/end` per cycle that carried something and left nothing home | **one per cycle**, shared by every folder (`dacru/src/watch.rs:452`) | records; **no receipt** — the rolling one stays local (`dacru/src/watch.rs:283`) — and the cycle's end, so a finished cycle reads `sent` instead of waiting out the lease |
| `dacru adopt <dir>` | `ingest::run_local` + `send::send` + a second `have` audit (`dacru/src/adopt.rs:405-460`) | as ingest, then the end only on the path that verified everything is on the node | one (`dacru/src/adopt.rs:405`) | records; the end stamp when the move is verified (a refusal or a wire failure says nothing — `stopped` after the lease, the honest word) |
| `dacru takeout <dir>` | a Takeout reader | `…/ingest/have` → `POST /kurji/kurji` per photo (a **drop**, with `X-Path`) → `…/ingest/end` when the import reached its end with nothing refused | one, `takeout_…` (`dacru/src/takeout/mod.rs:657`) | named records — the door carries the filename (`slepau/kurji/src/ends.rs:1615-1617`) — and the end stamp |
| the live mount | the client core's spool/journal, per op | `/kurji/tree/*` and the upload spool doors, `run = None` | none (empty batch) | records with an empty `arrival.batch` |
| the web's own drop | the browser | `POST /kurji/kurji` per file, `X-Batch = drop_<ts>_<rand>` and the batch's own plan (`X-Batch-Files`/`X-Batch-Bytes`), then one fire-and-forget `…/ingest/end` after a whole batch drains (`web/common/stores/media.ts`) | one per drop (`web/common/stores/media.ts:7-8,40-46`) | named records; the run row draws the announced whole; the end stamp turns the row `sent` without waiting out the lease |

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
- **The run's own end state is small, and it is kept with the run.** One
  entry per run id (`slepau/kurji/src/db/plans.rs`), written whole on the
  rare write and mirrored in memory: the plan, `seen` (the server clock at
  the run's last door call carrying its `X-Batch`), `ended` (the end door)
  and `receipt` (the `.receipts` tree leg). Everything else the card draws
  is still derived per read; this is the four facts the records cannot
  carry, and **none of them is progress**.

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
| the run ended | the caller (the end door) and `dacru` (the receipt) | four words, derived per read: `done` (a receipt landed), `sent` (the caller said so, or the plan is met), `stopped` (the lease ran out), else `live` | "done" inferred from silence — the lease answers `stopped`; an age from the browser's clock |
| refused, skipped, and why | dacru's receipt, and only the receipt | the receipt is kept with the run (`receipt`: host, path, hash, size) so the card can say `done` and open it | "N failed" from the box; refusals are not recorded server-side, and the box never guesses them |
| when the run was last heard from | the box, on every door call | `seen`, the server clock, shipped with the row | the browser's own clock as a stand-in for the box's |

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

**One card per run, fed by a run view, resolved by the box's own verdict.**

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
  why" exists (`dacru/src/receipt.rs:1-10`). It is the **rich** end:
  the verdict prefers it over every other word, and the card can open its
  bytes through the owner-gated blob door.
- **The card's lifecycle.** Open on a run that is news; hold its id
  (the run's own id) so every update replaces the same node; the 60 s
  clock is re-armed by the box hearing from the run (`seen`) as well as
  by its numbers moving, so a live card lasts as long as the run keeps
  talking. A socket that missed everything shows a dot, not a bubble:
  open a first-seen run only when the box heard from it within the news
  window (`web/apps/kurji/ingest.js`'s `is_news`, measured on the
  **box's** clock — `docs/notifications.md:256-261` is the budget this
  borrows). While any listed run is live the island re-pulls on a slow
  beat (`Index.svelte`'s `RUN_BEAT_MS`), so the turn to
  `sent`/`done`/`stopped` is *seen* in a room that otherwise went quiet.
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

### 4c. The ruling, 2026-09-23: the end state is a lease, and the box owns the verdict

Owner, verbatim: **"the end state should work for both drag and drops and
ingestions"**, and **"it should be a request that announces end (almost
like a DB transaction, but we also have to handle ends that never arrived,
network failures etc.)"**.

The data that ruled it (the owner's own box, read 2026-09-23): three runs —
one **finished** (1078 records, 86 s, a receipt filed) and two **killed**
(126 and 135 records, cut mid-stream, largest gaps 7–8 s). The only long
silence belonged to the *finished* run (41 s between its last file and its
receipt). **Silence is not a kill symptom**, and **a `crossing` count is
never a gate**: dacru files the naming leg last by design (p50 33 s, hours
in a big run), so a killed run and a finished one look alike from the
records alone — and a `done` run can still have hundreds of unnamed
records.

So the design is three small moving parts converging on one derived word:

1. **One small stored record per run** (`slepau/kurji/src/db/plans.rs`): the
   plan it already held, plus `seen` (the **server** clock at the run's
   last door call carrying its `X-Batch` — every door: the four
   `ingest/*` doors, the drop door and the end door), `ended` (the server
   clock the caller said it was done), and `receipt` (host, path, hash,
   size — filed when the `.receipts` tree leg lands). A later call
   **clears** `ended`: the last word wins, and a run that speaks again is
   live again. `seen` is persisted cheaply — a door call moves the mirror
   every time, the spine write is debounced to a minute
   (`plans::SEEN_FLUSH_SECS`) — and a crash losing that minute only makes
   `seen` conservative, because a run's records carry the floor the
   verdict falls back to.
2. **The end door** (`POST /kurji/ingest/end`, `X-Batch`, empty body,
   logged-in): stamps `ended`. Idempotent; a later request re-opens. The
   callers that can say it, say it: the browser after a whole drop's queue
   drains (one fire-and-forget `keepalive` call — safe to lose, safe to
   duplicate), and dacru at the end of `ingest`, `adopt`, a `watch` cycle
   and `takeout`. The doors that cannot (a mount write-through: no run id)
   say nothing and are not runs.
3. **The verdict is derived per read, never stored** (`slepau/kurji/src/db/plans.rs`'s
   `verdict`, attached in `facts_mine.rs`'s `fold_runs`): `done` when a
   receipt landed; else `sent` when `ended` is set **or** the plan is met
   (`plan_files` present and `files >= plan_files`); else `stopped` when
   `now − seen > W`; else `live`. `crossing` is drawn as a number the
   whole time and is never an input. The page carries the box's `now`, so
   no client ever subtracts its own clock again.

**`W` is a box knob** (`plans::DEFAULT_RUN_QUIET_SECS`, `KURJI_RUN_QUIET_SECS`
/ `RUN_QUIET_SECS` by the house's `Conf::var` rule), **default 20
minutes** — the owner's ruling, 2026-09-26. It must cover the worst single
in-flight request a run can make — one 128 MiB slice-lane body plus drain
and fsync is a single call that can take ~17 minutes on a slow uplink — so
the shipped default is that measurement with room to spare; the 15-minute
default it replaced could call a live-but-slow run `stopped` and then flip
it back when the word finally arrived. Two minutes only ever covered a
LAN, so a box on a slower uplink should still raise it. A shorter window
is never a lie, only an earlier `stopped`, and the run re-opens the moment
it speaks again. *(Pinned: `plans::DEFAULT_RUN_QUIET_SECS == 1200`. The
study's ≈17-minute worst case sits above the old 15-minute default and
under the shipped 20-minute one; that is the ruling the measurement
bought.)*

**The words the card wears** (the client draws the box's verdict, never its
own): `live` → today's card, and "quiet for 4m" once the box has not heard
from it for a minute; `sent` → "All sent — no receipt filed."; `done` →
"Done — everything's on your node.", opening the receipt's bytes through
`/kurji/blob/<hash>`; `stopped` with a plan → "Stopped — 1,240 of 5,000
files (184 MB of 2.1 GB).", without one → "Stopped — 126 files (1.0 GB)."
No percentage, never "failed". The 24 h view window and the 8-run cap are
unchanged — `stopped`/`done` are what a row *says* while listed.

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

(The row's own end-state fields — `verdict`, `seen`, `receipt` — ride it
too, below; the page carries the box's `now` beside the list.)

- **Minted** in `slepau/kurji/src/db/facts_mine.rs`'s `facts_mine_page`:
  the first page already makes one pass over `owned(owner)` for
  `arriving` — that `.count()` becomes a fold that yields both. A record
  whose `arrival.batch` is empty is not a run (the mount's
  write-through); the fold keeps only runs with a record newer than a
  window (24 h) and at most a handful (8), newest first, so an old box's
  map cannot grow with its history.
- **Consumed** by a new pure module beside `resource_ping.js`
  (`web/apps/kurji/ingest.js`): `fold_runs(snap, page)` in `snapshot.js`'s
  page-one-only idiom (`web/apps/kurji/snapshot.js` — a page that omits
  the field leaves the snap alone, which is what keeps a line from
  flickering), with the canonical row, the news rule, the box's words
  (`state_line`, `quiet_line`) and the lifecycle beside it, so
  `node --test` can hold all of it without a socket. The page's `now`
  folds on (`fold_now`) and the island's `card_runs` measures every age
  against it.

**Phase 1 — the plan rides `X-Batch`** (the ruling in §4b;
additive, and absent-safe in both directions):

- `client/src/batch.rs` stamps two more headers beside `X-Batch` on every
  call of a run — `X-Batch-Files: <n>`, `X-Batch-Bytes: <n>` — from the
  numbers its caller already computed (`dacru/src/ingest.rs:244-255`). A
  caller that cannot say omits them; an older client never sends them.
- The ingest door reads them beside `X-Batch` and keeps them **with the
  run**, never with each record: one entry per run id, written once, so
  nothing about a run's *progress* is ever stored. It lives in the box's
  own run state (`slepau/kurji/src/db/plans.rs`, §4c) — not a file, a
  sidecar or a cache.
- **The browser's own drop announces it too** (owner's report,
  2026-09-23): `web/common/stores/media.ts`'s `plan_headers` stamps the
  two numbers on every file of a `post_many` drop, and the drop door
  (`slepau/kurji/src/ends.rs`'s `media_post`) keeps them with the run the
  same first-sight way the ingest doors do — one helper
  (`crate::ingest::note_run`), both doors. A single-file `post` sends no
  `X-Batch` and carries no plan; zero and malformed numbers still read as
  "the caller could not say". The drop's `files` is what the person set
  out to send: content-hash dedup can land fewer records, and the run row
  then shows fewer files landed against the announced whole — the same
  asymmetry the daemon lane has. **Amended 2026-09-23 (the end state):**
  that helper is also where a run is *heard from* — every call carrying
  its `X-Batch` moves `seen` — and the row now carries the box's verdict,
  its clock and the receipt when one landed.
- The run row grows what the box knows beyond the counts; an old box's
  row is what it was, and an old client reads the additions as nothing:

```jsonc
"plan_files": 3412,          // omitted when the caller could not say
"plan_bytes": 138412032000,
"verdict": "live",           // "live" | "sent" | "done" | "stopped"
"seen": 1758095998,          // the box clock at the run's last door call; omitted pre-fix
"receipt": {                  // omitted until one lands
  "host": "anna-laptop",
  "path": "hosts/anna-laptop/.receipts/1a2b3c.txt",
  "hash": "<64hex blake3 of the receipt's bytes>",
  "size": 111
}
```

- …and **the page carries the box's clock** (`"now": 1758096000`, page
  one only, beside `arriving` and `runs`): every stamp in the rows is in
  that clock's unit, so the card's news window and its "quiet for 4m"
  are subtractions of two box readings, never the browser's clock.
- **The client's bar** draws `landed / plan` when both are present, and its
  "so far" fallback (counts, no denominator) when they are not.

**Built 2026-09-23 — the end door** (the lease's accelerator, not its
truth):

```jsonc
// POST /kurji/ingest/end   (logged-in, `X-Batch: <run>`, empty body)
{ "run": "ingest_1a2b3c_x9y8z7", "ended": 1758096000 }
```

- **Stamps `ended`** with the server's clock (`slepau/kurji/src/ingest.rs`'s
  `end`, `slepau/kurji/src/db/plans.rs`'s `note_run_end`). Idempotent — a
  duplicate is a no-op on the state — and a later call of the run
  re-opens it, so an end must be a run's last call. An empty `X-Batch` is
  a 400: there is nothing to end and the box never guesses.
- **The callers that can say it, say it.** The browser, once after a whole
  drop's queue drains (`web/common/stores/media.ts`'s `on_done`, one
  fire-and-forget `keepalive` call via `uploads.js`'s `end_call`); dacru
  at the end of `ingest` (`dacru/src/send.rs`'s `announce_end`), `adopt`
  (the verified path), a `watch` cycle that flowed and left nothing home,
  and `takeout` (an import that reached its end with nothing refused). A
  verb cut short on the wire — or one that left files behind with no
  receipt to confess them — says nothing and lets its lease converge.
- **Nothing is required of it.** A lost end costs the box time, never
  truth: the lease runs out and the run reads `stopped`, which is the
  same word a finished-but-silent run gets — and a run that speaks again
  after its lease ran out is `live` again at once.

**Built 2026-09-23 — the receipt is kept with the run** (the rich end, and
the bytes are already on the node):

- **Minted** in the tree door's `.receipts` branch
  (`slepau/kurji/src/ingest.rs`), where the request's `X-Batch`, the host,
  the entry's hash and size are already in hand: the run's `receipt`
  (host, path, hash, size) is written with the run
  (`DB::note_run_receipt`). It carries no counts — the content is the
  receipt — and the call's first hashed entry wins: one run converges one
  receipt (`dacru/src/send.rs`'s `converge_receipt`).
- **Consumed** by the card, which reads it off the run row and, on `done`,
  links `GET /kurji/blob/<hash>?name=<file>` — the attic's owner-gated
  blob door (`slepau/kurji/src/attic.rs:564-631`), already there. No
  client-side receipt parser, no `receipt_summary`, no new ping: the
  *what was skipped and why* is in the bytes, one click away, and the
  terminal still says the refusals.
- A run whose receipt has not landed (or never will) still resolves —
  `sent` or `stopped` — with no link and no silence.

**What stays untouched.** No stored notification, no run table, no
dacru status file (`dacru/src/status.rs:8-14`), no change to
`facts/mine`'s record rows, no new client socket, no `lanli` door, and
nothing about the ingest doors' request/response shapes.

## 6. What was built, and what stays open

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
  fixed widths) and a pure `bar_of` shaper in `ingest.js`, so the
  arithmetic and the `bytes_to_pretty` traps are held by `node --test`
  rather than by a template.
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
- **Where the run's state lives** (the implementer's call, §5): the box
  has no run table, so the plan and the three clocks are one
  whole-restated JSON map under the existing spine key `K_INGEST_PLANS`
  (`slepau/kurji/src/db/plans.rs`), written on the rare write (a plan's
  first sight, an end, a receipt, or a debounced `seen`), pruned at two
  run windows, mirrored in memory like the views. Not a file, not a
  sidecar — the spine is the truth. The key and the savefile field keep
  the name the plan map landed under; the entries have outgrown it.
- **Still owed, phase 1, 2026-09-23.** `slepau/talebox/tests/it/takeout.rs`
  asserts `arriving == 0` on its `facts_mine` answer and now also sees a
  run row; an end-to-end cell that a plan really rides the door
  (`slepau/talebox/tests/it/ingest.rs`) is unwritten; the plan-store
  round trip through export/import is seeded in `populated_box` but not
  yet pinned by its own assertion; and the drop door and the ingest door
  are pinned to the same run shape only in `kurji`'s unit tests
  (`a_drop_and_an_ingest_produce_the_same_run_shape`), never through the
  real front door. Quieting `ingest/` removes today's only visible
  signal — acceptable only because the card replaces it (an older client
  stops ticking and shows nothing; name that trade when shipping). The
  card's words are new user-facing copy; the repo has a voice audit
  (`docs/voice_audit_2026-09-12.md`) and §4c records the words this wave
  shipped.
- **Measure.** One ingest of ~5k files, room open, dev lane: the card's
  final count must equal the CLI's own "Sending N files" line; the
  nginx log's `facts/mine` page asks and `/lanli/marks` asks before/after
  (the pull count must not rise); the gear's pitches during the ingest
  (zero after the quiet declaration); a person watching says whether the
  count *moves* legibly (it should step per batch, not flicker).

### Built — the end state, 2026-09-23

*The lease, the end door, the verdict and the card's words: §4c's ruling,
built. All of it is on the branch; the red-before-green transcripts live
in the wave's report, and the gates are §7.*

- **Server.** `slepau/kurji/src/db/plans.rs` (the run state, `verdict`,
  `quiet_secs`/`DEFAULT_RUN_QUIET_SECS`, the whole-map persistence and
  prune); `slepau/kurji/src/db/facts_mine.rs` (`RunRow`'s `verdict`,
  `seen`, `receipt`; `MinePage.now`; the fold's one look-up per row; its
  tests `a_receipt_is_done_however_many_records_are_still_crossing` and
  `the_page_carries_the_boxes_clock_and_its_verdicts`);
  `slepau/kurji/src/ingest.rs` (`note_run`, the end door, the tree leg's
  receipt capture, its tests
  `the_end_door_stamps_the_run_and_a_later_call_reopens_it`,
  `a_receipt_landing_is_the_runs_rich_end` and
  `a_drop_and_an_ingest_produce_the_same_run_shape`);
  `slepau/kurji/src/ends.rs` (the drop door hears from its run too);
  `slepau/kurji/src/serve.rs` (the route); the spine/def plumbing
  (`run_states`, wire-renamed to `run_plans` so an old savefile still
  reads).
- **Client.** `web/apps/kurji/ingest.js` (`verdict`/`seen`/`receipt` on
  the canonical row, `state_line`, `quiet_line`, `duration_word`,
  `beat_wanted`, `receipt_name`, and the news rule on the box's clock);
  `web/apps/kurji/Ingest.svelte` (the line, the receipt link);
  `web/apps/kurji/Index.svelte` (the box's `now`, the slow beat);
  `web/apps/kurji/snapshot.js` (`fold_now`);
  `web/common/utils/uploads.js` (`end_call`) and
  `web/common/stores/media.ts` (the fire-and-forget goodbye after a whole
  batch).
- **dacru/client.** `client/src/batch.rs` (`END`, `end()`, the ingest
  lane's patience) and the four dacru verbs' `announce_end` call sites
  (`send`, `adopt`, `watch`, `takeout`), each only on its own completed
  path.
- **The words** are §4c's; the card draws them from the row, never from
  its own arithmetic.

### Still open — the cost under the card

*Independent of the end state: an ingest still costs the room a
whole-snapshot re-pull every two seconds, places walk included.*

- **Files.** `slepau/kurji/src/serve.rs` (one route beside
  `facts/mine`'s), a handler beside `views.rs`'s `facts_mine` reusing the
  fold; `web/apps/kurji/resource_ping.js` (route an `ingest/*` ping to
  the runs ask, and say in the pure rule whether it is a *snapshot*
  trigger); `web/apps/kurji/store.js` (the ingest ping no longer fires
  `maybe_refresh_snapshot`, or fires it without the places walk).
- **Risk.** Two sources for one number during a transition; the room must
  still show newly named records (keep the facts refresh; only the
  places walk and the page count shrink); a new owner-scoped door is a
  new gate to keep honest (login required, no cross-member rows). The
  old phase-2 shape (`GET /kurji/ingest/runs`) is **not built**; the end
  state did not need it, and this cost is still paid.
- **Measure.** The same 5k ingest, before/after: requests and bytes per
  ingest with the room open, `facts/mine` page count, `/lanli/marks`
  count, places pages (should fall out), and the box's pass cost per ask
  (one `owned()` walk — the same one `arriving` pays).

### Still open — the watcher's rolling receipt

*The one-shot verbs converge their receipt and get `done`; a watcher's
rolling receipt stays local, so its cycles read `sent` (the end door) or
`stopped` (the lease on a cycle cut short). The receipt's own lines are
still only on the machine.*

- **Files.** `dacru/src/watch.rs` (converge the rolling receipt after a
  pass that carried something, as `dacru/src/send.rs:155` already does
  for a one-shot ingest).
- **Risk.** The watcher's rolling receipt grows forever and would be
  re-uploaded per changing pass (bounded by its size; a tail-only
  convergence is the alternative if it is ever a problem).
- **Measure.** A real watch pass with a refusal: the cycle's card reads
  `done`, and the refusal's `why` is readable through the card's link —
  the receipt's format is a seam with three readers already
  (`dacru/src/receipt.rs:1-10`), and the blob is the third's own bytes.

## 7. What I ran, and what I did not verify

**This wave (2026-09-23), on the merged branch.** `agent test kurji` —
**529 passed / 8 skipped** (baseline 520/8); `agent test client` — test
OK, plus `cargo nextest run -p client --features conn` — 288 passed (the
wire tests live behind `conn`, which `cargo test -p client` alone does
not enable; dacru's build unifies the feature on); `agent test dacru` —
**383 passed, 1 failed** at the time, the failure being
`world::tests::the_incremental_rebuild_lands_where_the_full_one_does` —
the mount/rebuild red this machine had carried since 2026-09-11 (the file
is untouched by this wave): a listing built against a grace name that
moved under it, fixed the same day (`docs/timeline.md` §Health);
`cd web && node --test "common/**/*.test.js" "apps/**/*.test.js"
lint_islands.test.js` — **1261 passed / 0 fail** (baseline 1248/0);
`cargo fmt --all --check`; `agent guards`; `agent atlas check` — all
green.

**Nothing here was executed against a live box.** No dev lane, no
browser, no socket, no integration suite (`slepau/talebox/tests/it/`) was
run; the study's three runs were read from the owner's own box, not
replayed. The cost claims are still §2's (the ingest ping's whole-snapshot
re-pull per 2 s window, places walk included) and §6's — no request
counts were measured, and the end state did not change them. What was
*not* verified end to end: the drop's fire-and-forget end call against a
real door (`media.ts` is a thin shell, held at the pure level only), the
`done` click-through in a browser, and a watcher's cycle reading `sent`
against a real box.

**The earlier read** (kept as the study's own record): a read of the tree
at `e39c248a`, plus the doc gate, the pure routing suite
`node --test web/apps/kurji/resource_ping.test.js` (5/5), and the
one-liner it pins, `ping_effects('ingest/blobs')` →
`{views: false, snapshot: true}`.

## 8. Open questions — the owner's to rule

1. **Voice.** The bar carries the status and the verdict's own line
   carries the end (§4c's words), so no three-state prose is needed
   beyond it (owner, 2026-09-23: minimal). Any words that survive must
   not invent a verb the room uses differently ("filed" is lanli's,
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
   **60 s after the last event** (§4b), the view keeps a run for **24 h**
   and lists at most **8**, and a live run is re-asked on a **60 s beat**
   (`web/apps/kurji/Index.svelte`'s `RUN_BEAT_MS`, built) so its turn to
   `sent`/`done`/`stopped` is seen. Still open: whether the beat should
   be shorter near the lease's edge (`W` is 20 min by default), and
   whether the card should say the machine's name at all (the host is
   only knowable from the tree leg today).
6. **The click.** **Ruled and built, 2026-09-23:** a `done` card's line
   links the receipt's own bytes (`GET /kurji/blob/<hash>?name=<file>`,
   the owner-gated blob door). Whether the card should name the machine
   it came from is open (see 5).
7. **Watched folders.** The rolling receipt still stays local
   (dacru/src/watch.rs`), so a watcher's cycles read `sent` (the end
   door) or `stopped` (a cycle cut short), never `done`. Converging it
   needs a ruling first: a receipt names paths, and a watcher's receipt
   names the folders a person keeps — a standing file that would be
   re-uploaded per changing pass (see §6's "Still open").
8. **A fraction, ever?** **Ruled, 2026-09-23: yes** — files and bytes
   landed of their total, off the plan that rides the run's first request
   (§4b). A *percentage in words* stays out; the bar is the fraction.
9. **The words.** Shipped 2026-09-23 (§4c) and the owner's to overrule:
   "All sent — no receipt filed.", "Done — everything's on your node.",
   "Stopped — 1,240 of 5,000 files (184 MB of 2.1 GB).", "quiet for
   4m". They avoid lanli's "filed", the mount's "on its way"
   (`web/apps/kurji/Attic.svelte:345`) and every percentage.
