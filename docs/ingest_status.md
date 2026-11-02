# Ingest status — one card per run

> **Status: built 2026-09-23 — swept 2026-09-26 at `c79826f0`.** The run's end
> state is the box's own; a run is a lease and the end request is a cheap,
> optional accelerator (§4c). One notification per run (§4), one card resolved
> by the box's own verdict, the two-lane bar (§4b), the run view on its own
> small door (§5–§6), and the cost under the card paid (§6). Read beside
> `docs/anchor.md` §The ingest (the pipeline), `docs/dacru.md` (the door's
> truth), `docs/room.md` §2 (the facts doors, the `arriving` count, the run
> rows) and `docs/notifications.md` (a notification is a projection of domain
> state, never a stored row).

## The rules

*(The three readings this doc opened with — what `dacru` does, what it costs the room, what would be a lie — are now the rules below.)*

- **One run per verb.** Every `dacru` verb stamps one run id — `ingest_<ts>_<6
  rand>`, `takeout_<ts>_<6 rand>` (`client/src/batch.rs`'s `run_id_for`) — on
  every call it makes; the box keeps it per record as `arrival.batch` and keys
  its own small run state by **(owner, run)** — an `X-Batch` means something
  only to its authenticated sender (`slepau/kurji/src/db/plans.rs`). One run,
  one card. Lanli already names the run the **arrival**. The live mount and a
  single-file `post` are not runs (empty batch).
- **One notification per run, never per file.** The ingest doors broadcast a
  bare `ingest/blobs` once per landed batch (or slice) and `ingest/tree` once
  per journal call (`slepau/kurji/src/ingest.rs`); a thousand-file batch is
  one ping. The client hears them in `web/apps/kurji/resource_ping.js`'s
  `ping_effects`.
- **The content is a view, not a counter.** Files, bytes, crossing count and
  verdict are derived from the box's own state on every read; nothing derived
  is stored, so nothing can go stale. The box's only durable facts are records
  (minted per landed part and slice by `record_landed`, durable before the
  door answers) plus the run's own small state — the plan, `seen`, `ended`,
  `receipt` — and **none of them is progress**. That map is bounded twice
  over: two run windows of age, 512 entries evicted least-recently-heard-from
  first (`plans::MAX_RUN_STATES`); and the receipt alone rides a spine key of
  its own, written at once — a receipt write that fails is a 500.
- **A name arrives only at the tree leg.** The blobs lane's records are
  nameless on the box (`arrival.how == Ingest`, empty `name`); the tree door's
  naming pass fills it. A run that never reached its tree leg leaves nameless
  records — they stay counted (`facts/mine`'s `arriving`, the run rows'
  `crossing`), and they are no view's member until a leg names them
  (`docs/kurji.md`, "A record the box can't describe is not a member yet").
- **A refusal leaves no server-side trace.** The blobs door answers the
  refusal to dacru by name (`client/src/batch.rs`'s `Refusal`) and counts only
  what landed; the receipt is the only artefact that remembers it.
- **Never a guessed denominator.** A fraction rides the caller's *announced*
  plan and nothing else; where the caller cannot say, the card counts "so far"
  with no total. No percentage in words, no ETA, no rate.
- **Silence is not success.** A finished run and a killed one look alike from
  the records alone (dacru files the naming leg last), so the end is a lease
  (§4c) and a `crossing` count is never a gate. A run whose content the box
  already holds creates no records at all (`record_landed` joins the existing
  record and stamps nothing) — a re-run that moved nothing cards nothing, and
  the CLI says so. The card is the name a wait is owed: a wait the screen
  never names is a wait a person reads as broken
  (`web/apps/kurji/correlation.js`'s `ASKING` correlation states,
  `docs/room.md` §4's FEEL-4).
- **The surface is one card**, in the bottom-left stack the islands render
  (`web/common/comps/Notifications.svelte`), updated in place by id. Not a
  badge, not a strip: the doctrine spends no ambient pixels on status
  (`docs/ui/chrome.md`) and a fact that needs *reading* arrives as a card.

## 4. The decision

**One card per run, fed by a run view, resolved by the box's own verdict.**

- **A card, not a badge or a strip.** An ingest a person wants to watch needs
  reading, not telling (`docs/ui/chrome.md`: the machine is the only status
  surface; a fact that needs telling turns or jams the machine, one that needs
  reading arrives as a card). An Attic badge would also be a place claim a
  crossing record cannot answer, and would need new paging machinery for a
  number that already exists.
- **Not the room's head line.** The `arriving` count's owed line is the
  librarian's quiet residue (a crossing record from a dead run, a record the
  room can never draw — `docs/ui/plan.md` §Owed, K5). The card covers the live
  run; if both are built they must be one voice — the card while a run is
  live, the room's line for what outlives it, never both at once.
- **The view, not accumulated counts.** A count summed from pings on the
  client is "since you connected" the moment a socket lags or a page opens
  mid-run; the repo refuses bookkeeping on principle ("the view is the
  content", `docs/notifications.md`). The run view is derived per request, so
  it self-heals after any gap and can never accumulate a lie.
- **The receipt for the end.** It is dacru's own words, already durable and
  content-addressed on the node, and the only place "12 skipped, 1 refused,
  and here is why" exists (`dacru/src/receipt.rs`). It is the **rich** end:
  the verdict prefers it over every other word, and the card can open its
  bytes through the owner-gated blob door.
- **The card's lifecycle.** Open on a run that is news; hold its id (the run's
  own) so every update replaces the same node; the 60 s clock is re-armed by
  the box hearing from the run (`seen`) as well as by its numbers moving, so a
  live card lasts as long as the run keeps talking. A socket that missed
  everything shows a dot, not a bubble: a first-seen run opens only when the
  box heard from it within the news window (`web/apps/kurji/ingest.js`'s
  `is_news`, measured on the **box's** clock — `docs/notifications.md` is the
  budget this borrows). While any listed run is live the island re-pulls on a
  slow beat (`web/apps/kurji/Index.svelte`'s `RUN_BEAT_MS`), so the turn to
  `sent`/`done`/`stopped` is *seen* in a room that otherwise went quiet.
- **An end announces once, and the box keeps the word.** The news window is a
  guess at "not seen yet"; a finished run the person has already been shown
  used to card again on every visit (and on the same person's other device),
  because the only memory was the island's, and that dies with the mount. So
  the card says so at the box (`ingest.js`'s `shown_call`,
  `POST /kurji/ingest/shown`) when it draws an **end**, and the row carries
  `shown` from then on: a marked run is news no more, for that member, on any
  of their devices. A **live** run is never marked — the card narrating the
  wait is the page's business, and the run's end is still owed its one card.
- **Its own drop stays the page's.** The browser's upload card already
  narrates a drop the page started (`web/common/stores/media.ts`'s
  `post_many`), and the id it mints is the same string the box keeps as
  `arrival.batch` — so the card module suppresses any run id the page itself
  minted. One arrival, one voice.

### 4b. The bar — the owner's ruling, 2026-09-23

One card, **one bar with two overlaid lanes**, 2.6em tall — the rail's own
axis height, so the room keeps one bar language
(`web/apps/kurji/Correlation.svelte`'s `.axis`):

- **Top lane: files. Bottom lane: bytes.** Each fills left→right against its
  own total, one drawn over the other in the same 2.6em. The point is the
  *divergence*: four thousand small files race the file lane while the byte
  lane crawls; one big video does the reverse. The gap between the lanes is
  the shape of the wait, and it needs no sentence.
- **The lanes are told apart by weight, not colour**: the file lane as the
  rail's dashes (thin, brighter), the byte lane as the solid ground
  (`web/common/comps/Lanes.svelte`). Two same-hue halves otherwise read as one
  dirty bar.
- **The numbers sit inside the bar, at its two ends**: files left, bytes
  right, pretty-printed by `bytes_to_pretty` (`web/common/utils/utils.js`) —
  with two traps to fix at the call site or in the function: it returns
  **`undefined` for 0** (a bar at t0 must not read "undefined / 2.1 GB") and
  it is 1024-based ("KB"). Counts are `count_word`'s; the two formats must not
  collide in one line.
- **Nothing jumps.** `font-variant-numeric: tabular-nums` plus a fixed `ch`
  width per end, sized for the worst case. Text over fill is the contrast
  risk: keep the fill low-alpha and prefer the unfilled side for the numbers.
- **The title is a nice-to-have, and only what falls out of the wire**:
  "Ingestion of `<folder>` from `<machine>`". The host is derivable from the
  tree leg (`hosts/<host>/…`); the path exists only if the batch carries it,
  and one `watch` run spans every folder. Absent either, the card says
  "Ingestion" and no more.
- **Lifetime: updated in place, hidden 60 s after the last event.** Every
  event refreshes the card and restarts its timer; 60 s of silence and it
  leaves. No separate "quiet" copy, no animated fill, no sound, no badge.
- **The browser card's own lane — amended 2026-09-23.** The drop's own card
  drew its files denominator as `done + left + failed`, but `batch_upload`
  splices the in-flight file out of its queue before awaiting it, so a
  three-file drop read `0 / 2` at the first progress report. The lane now
  reads `landed / announced`: `batch_upload` stamps the batch's whole (the
  same number `X-Batch-Files` carries) on every status event, so the
  denominator never shrinks — a failed file leaves it whole, and the files
  lane honestly stops short at `2 / 3`. *(2026-10-07: `batch_upload` now
  keeps `UPLOAD_POOL` files in flight and counts the crossing ones in
  `left`, so that old sum is exact for a plain batch — the announced whole
  still stands, because a second drop joining the same queue runs the sum
  past the plan it opened with.)*
- **Everything else is optional** — a click-through to the receipt, a
  "crossing" shade, a stalled line — only where it falls out of data already
  in hand. This is a minimal status in the UI: "the bar is the whole ask", and
  no phase adds machinery for the title, a percentage, a rate or a graph.

### 4c. The ruling, 2026-09-23: the end state is a lease, and the box owns the verdict

Owner, verbatim: **"the end state should work for both drag and drops and
ingestions"**, and **"it should be a request that announces end (almost like a
DB transaction, but we also have to handle ends that never arrived, network
failures etc.)"**.

The data that ruled it (the owner's own box, 2026-09-23): three runs — one
**finished** with a receipt filed, and two **killed** mid-stream; the only
long silence belonged to the finished run. **Silence is not a kill symptom**,
and **a `crossing` count is never a gate**: dacru files the naming leg last by
design, so a killed run and a finished one look alike from the records alone —
and a `done` run can still have hundreds of unnamed records. So the design is
three small moving parts converging on one derived word:

1. **One small stored record per (owner, run)**
   (`slepau/kurji/src/db/plans.rs`): the
   plan it already held, plus `seen` (the **server** clock at the
run's last door call carrying its `X-Batch` — every door: the four `ingest/*`
doors, the drop door and the end door), `ended` (the server clock the caller
said it was done), and `receipt` (host, path, hash, size — filed when the
`.receipts` tree leg lands). A later call **clears** `ended`: the last word
wins, and a run that speaks again is live again. The receipt rides a spine key
of its own, written at once and merged back at load; the rest of the record is
rewritten whole at most once a minute (`plans::SEEN_FLUSH_SECS`), and the flush
mark moves only on a write that landed. A crash losing that minute only makes
`seen` conservative — a run's records carry the floor the verdict falls back
to.
2. **The end door** (`POST /kurji/ingest/end`, `X-Batch`, empty body,
   logged-in): stamps `ended`. Idempotent; a later request re-opens. The
callers that can say it, say it: the browser after a whole drop's queue drains
(one fire-and-forget `keepalive` call — safe to lose, safe to duplicate), and
dacru at the end of `ingest`, `adopt`, a `watch` cycle and `takeout`. The
doors that cannot (a mount write-through: no run id) say nothing and are not
runs.
3. **The verdict is derived per read, never stored** (`plans.rs`'s `verdict`,
   attached in `facts_mine.rs`'s `fold_runs`): `done` when a
receipt landed; else `sent` when `ended` is set **or** the plan is met
(`plan_files` present and `files >= plan_files`); else `stopped` when `now −
seen > W`; else `live`. `crossing` is drawn as a number the whole time and is
never an input. The page carries the box's `now`, so no client ever subtracts
its own clock.

**`W` is a box knob** (`plans::DEFAULT_RUN_QUIET_SECS`, `KURJI_RUN_QUIET_SECS`
/ `RUN_QUIET_SECS` by the house's `Conf::var` rule), **default 20 minutes**.
It must cover the worst single in-flight request a run can make — one 128 MiB
slice-lane body plus drain and fsync is a single call that can take ~17
minutes on a slow uplink — so the shipped default is that measurement with
room to spare; a shorter window is never a lie, only an earlier `stopped`, and
the run re-opens the moment it speaks again. *(Pinned:
`plans::DEFAULT_RUN_QUIET_SECS == 1200`.)*

**The words the card wears** (the client draws the box's verdict, never its
own): `live` → today's card, and "quiet for 4m" once the box has not heard
from it for a minute; `sent` → "All sent — no receipt filed."; `done` → "Done
— everything's on your node.", opening the receipt's bytes through
`/kurji/blob/<hash>`; `stopped` with a plan → "Stopped — 1,240 of 5,000 files
(184 MB of 2.1 GB).", without one → "Stopped — 126 files (1.0 GB)." No
percentage, never "failed". The 24 h view window and the 8-run cap are
unchanged — `stopped`/`done` are what a row *says* while listed.

## 5. The shapes

**The run view has its own small door** (`GET /kurji/ingest/runs`, §6); the phase-1 field rode `facts/mine`'s first page before it:

```jsonc
// GET /kurji/ingest/runs   (logged-in; /kurji/ingest/runs and /ingest/runs)
{ "runs": [
    { "run": "ingest_1a2b3c_x9y8z7", // arrival.batch, the run's own id
      "files": 3412,                  // my records this run landed (named + crossing)
      "crossing": 1204,               // of those, still without a name (still_arriving)
      "bytes": 138412032000,          // their sizes, summed
      "first": 1758092401,            // created of the oldest, unix seconds
      "last": 1758095998,             // created of the newest — the client's liveness read
      "plan_files": 3412,             // omitted when the caller could not say
      "plan_bytes": 138412032000,
      "verdict": "live",              // "live" | "sent" | "done" | "stopped"
      "seen": 1758095998,             // the box clock at the run's last call; omitted pre-fix
      "receipt": {                    // omitted until one lands
        "host": "anna-laptop",
        "path": "hosts/anna-laptop/.receipts/1a2b3c.txt",
        "hash": "<64hex blake3 of the receipt's bytes>",
        "size": 111 },
      "shown": false }                // has THIS member's screen shown the card?
    // …newest first, at most 8
  ],
  "now": 1758096000 }                 // the box's clock, unix seconds
```

- **Minted** in `slepau/kurji/src/db/facts_mine.rs`'s `runs_page`: one walk
  over `owned(owner)` (`fold_runs`); `facts/mine`'s first page makes its own
  pass for `arriving` alone, so neither door pays for the other. A record
  whose `arrival.batch` is empty is not a run; the fold keeps runs with a
  record newer than a window (24 h), at most 8, newest first, so an old box's
  map cannot grow with its history.
- **Consumed** by a pure module beside `resource_ping.js`
  (`web/apps/kurji/ingest.js`): `fold_runs` over the runs door's answer,
  absent- safe like every fold (a page that omits the field leaves the snap
  alone, which keeps a line from flickering), with the canonical row, the news
  rule, the box's words (`state_line`, `quiet_line`) and the lifecycle beside
  it, so `node --test` can hold all of it without a socket. The door's `now`
  folds on (`fold_now`) and the island measures every age against it.

**Phase 1 — the plan rides `X-Batch`** (the ruling in §4b; additive, and absent-safe in both directions):

- `client/src/batch.rs` stamps two more headers beside `X-Batch` on every call
  of a run — `X-Batch-Files: <n>`, `X-Batch-Bytes: <n>`, how many files and
  bytes the walk has seen — from the numbers its caller already computed
  (`dacru/src/ingest.rs`). A caller that cannot say omits them; an older
  client never sends them.
- The ingest door reads them beside `X-Batch` and keeps them **with the run**,
  never with each record: one entry per (owner, run id), written once, so
  nothing about a run's *progress* is stored. It lives in the box's own run
  state (`slepau/kurji/src/db/plans.rs`, §4c) — not a file, a sidecar or a
  cache. A pre-upgrade id-only entry still reads, as unowned (`""`) and
  unclaimable: no authenticated caller is that owner.
- **The browser's own drop announces it too**: `web/common/stores/media.ts`'s
  `plan_headers` stamps the two numbers on every file of a `post_many` drop —
  a drop of one file included, because the web has no single-file upload door
  (2026-10-06) — and the drop door
  (`slepau/kurji/src/ends.rs`'s `media_post`) keeps them
  with the run the same first-sight way the ingest doors do — one helper
  (`crate::ingest::note_run`), both doors. A post that carries no `X-Batch`
  sends no plan; zero and malformed numbers read as "the
  caller could not say". Content-hash dedup can land fewer records than
  announced: the row then shows fewer files landed against the announced whole
  — the same asymmetry the daemon lane has. Every call carrying its `X-Batch`
  also moves `seen`, and the row carries the verdict, its clock and the
  receipt when one landed.
- **The client's bar** draws `landed / plan` when both are present, and its
  "so far" fallback (counts, no denominator) when they are not.

**The end door** (`POST /kurji/ingest/end`, logged-in, `X-Batch: <run>`, empty
body) answers `{ "run": "ingest_1a2b3c_x9y8z7", "ended": 1758096000 }`:

- **Stamps `ended`** with the server's clock (`slepau/kurji/src/ingest.rs`'s
  `end`, `plans.rs`'s `note_run_end`). Idempotent — a duplicate is a no-op —
  and a later call of the run re-opens it, so an end must be a run's last
  call. An empty `X-Batch` is a 400: there is nothing to end and the box never
  guesses.
- **The callers that can say it, say it:** the browser, once after a whole
  drop's queue drains (`media.ts`'s `post_many` results callback, one
  fire-and-forget `keepalive` call via `uploads.js`'s `end_call`); dacru at
  the end of `ingest` (`dacru/src/send.rs`'s `announce_end`), `adopt` (the
  verified path), a `watch` cycle that flowed and left nothing home, and
  `takeout`. A verb cut short on the wire — or one that left files behind with
  no receipt to confess them — says nothing and lets its lease converge.
- **Nothing is required of it.** A lost end costs the box time, never truth:
  the lease runs out and the run reads `stopped`, the same word a
  finished-but-silent run gets — and a run that speaks again after its lease
  ran out is `live` again at once.

**The shown door** (`POST /kurji/ingest/shown`, logged-in, `X-Batch: <run>`,
empty body) answers `{ "run": "ingest_1a2b3c_x9y8z7", "shown": 1758096000 }`:

- **The member's own word**, kept per `(owner, run)`
  (`slepau/kurji/src/ingest.rs`'s `shown`, `plans.rs`'s `note_run_shown`): the
  first stamp wins, and a duplicate — the same person's phone after their
  laptop — is a no-op that answers the first. Idempotent, and safe to lose: a
  lost word costs one more card, never a run.
- **It is not a call of the run.** `seen` stays where the run's own doors left
  it and `ended` is not cleared, because a glance is not the run speaking; on
  the client's side the same rule has a second half — the stamp must move
  nothing the card's diff reads (`web/apps/kurji/ingest.js`'s `MOVED`), or the
  acknowledgement would re-card the very run it quieted, on every ask.
- **The callers.** `web/apps/kurji/Index.svelte`'s `card_runs` fires it once
  per **end** it draws (`ingest.js`'s `shown_call`, a fire-and-forget
  `keepalive` POST, `quiet` like the drop's `end_call`). A live run's card is
  never acknowledged. Nothing requires the call: an unanswered one costs one
  more card, an old box has no such door, and a row the box never marks stays
  quiet on the news window's own terms.

**The receipt is kept with the run** (the rich end; the bytes are already on the node):

- **Minted** in the tree door's `.receipts` branch
  (`slepau/kurji/src/ingest.rs`), where the request's `X-Batch`, the host, the
  entry's hash and size are already in hand: the run's `receipt` (host, path,
  hash, size) is written at once on its own spine key, never through the
  debounced map (`DB::note_run_receipt`), and the door answers **500** if that
  write fails — the leg is sent again. It carries no counts — the content is
  the receipt — and a run converges one receipt (`dacru/src/send.rs`'s
  `converge_receipt`).
- **Consumed** by the card, which reads it off the row and, on `done`, links
  `GET /kurji/blob/<hash>?name=<file>` — the attic's owner- gated blob door
  (`slepau/kurji/src/attic.rs`, already there). No client-side receipt parser,
  no `receipt_summary`, no new ping: the *what was skipped and why* is in the
  bytes, one click away, and the terminal still says the refusals.
- A run whose receipt has not landed (or never will) still resolves — `sent`
  or `stopped` — with no link and no silence.

**What stays untouched.** No stored notification, no run table, no dacru
status file (`dacru/src/status.rs`), no change to `facts/mine`'s record rows,
no new client socket, no `lanli` door, and nothing about the ingest doors'
request/response shapes. The one thing kept is a **field on the run's own
state** — `shown`, a stamp the reader writes — beside the plan, the clock and
the receipt the state already held: the run view is still derived per request,
and nothing about a run's *progress* is stored.

## 6. What was built, and what stays open

**The cost under the card is paid** (2026-09-26). The ingest lane no longer
asks the room for a snapshot: `ingest/blobs` asks the runs door, and
`ingest/tree`, the naming leg, refreshes the facts alone — no places walk, no
`/kurji/marks` — because naming a record is the only thing an ingest does that
the room can see.

- **The door.** `GET {prefix}/ingest/runs` (both spellings, `short_timeout`,
  ordinary login like the facts doors); `MinePage.runs` is **deleted**, so
  `facts/mine`'s first page keeps `arriving` and `now` and the runs have
  exactly one source, and the facts page's first- page pass goes back to the
  plain `count_arriving`, so neither door pays for the other's question.
- **Owner scoping.** `runs_page(&user.user)`: the rows derive from the asker's
  own records only, a run id another member's records also carry is answered
  from *their* records
  (`the_runs_door_answers_one_owners_run_view_without_a_page`), and logged-out
  is 401 like `facts/mine`
  (`ingest_runs_answers_one_owners_runs_and_the_boxes_clock`).
- **The client.** `resource_ping.js`'s `ping_effects` holds five words —
  `views`, `snapshot`, `facts`, `runs`, `record` — and **an `ingest/*` ping is
  never a snapshot trigger**: `ingest/blobs` asks the runs door; `ingest/tree`
  asks the runs door and refreshes the facts (`snapshot.js`'s `refresh_facts`
  is folded onto the live snap, so places, marks, sets and runs survive it).
  One coalescer, three asks (`store.js`'s
  `maybe_refresh_snapshot`/`maybe_refresh_facts`/`maybe_refresh_runs`);
  `Index.svelte`'s `RUN_BEAT_MS` beat asks `maybe_refresh_runs()` instead of
  re-pulling the snapshot.
- **The cost claim, kept honest.** The fold is *the same single pass, no
  second corpus pass* — pinned by
  `the_runs_doors_fold_stays_within_the_count_beside_it` (`#[ignore]`d at 200k
  records); the assertion allows well over the debug measurement, so the claim
  worth keeping is the pass, not a multiple.
- **Risks open, named.** The room shows a newly named record before its place
  is walked: an ingest journals paths but no places walk runs off the lane's
  pings, so the record's folder and machine chip appear on the next walk — the
  trade the measure asked for, written down so nobody re-derives it as a bug.
  **An older client loses the card** with the deleted page-one field, and a
  box older than this wave 404s the runs door: one-directional degradations,
  never errors.

## 7. What I ran, and what I did not verify

**Nothing here was executed against a live box (either wave).** No dev lane,
no browser, no socket, no integration suite (`slepau/talebox/tests/it/`) was
run; the study's three runs were read from the owner's own box, not replayed.
The waves' gates (fmt, guards, atlas, the kurji/client/dacru cells, `node
--test`) are history; what stands is the pure-level pins — which asks a ping
causes and which walks each ask takes, the runs door's one `owned()` walk, and
`facts/mine`'s first page carrying no runs
(`the_facts_page_carries_its_clock_and_none_of_the_runs`) — and the live-box
checks still owed:

- The same 5k ingest against a real box, before/after: requests and bytes per
  ingest with the room open, `facts/mine` page count, `/kurji/marks` count
  (zero off the lane now), places pages (zero), and whether the card's count
  still moves legibly — it should step per batch, not flicker.
- The drop's fire-and-forget end call against a real door (`media.ts` is a
  thin shell, held at the pure level only), and the `done` click- through in a
  browser.
- A watcher's carrying cycle with a refusal: the card reads `done` and the
  refusal's `why` opens through its link.
- The runs door through a live login (its owner scoping is pinned in handler
  tests and its mounting/fence posture through the real router, never a live
  box), and the naming leg's facts refresh against a real ingest.

## 8. Open questions — the owner's to rule

1. **Voice.** The bar carries the status and the verdict's own line carries
   the end (§4c's words), so no three-state prose is needed beyond
it (owner, 2026-09-23: minimal). Any words that survive must not invent a verb
the room uses differently ("filed" is lanli's, `docs/lanli.md`; "Still on its
way" is the mount's).
2. **Reach.** The card lives in the island that renders the stack
   (`Index.svelte`) — visible in the media room, not on home or in the
editor. Making it page-global means the shell rendering the stack, which
`docs/ui/chrome.md` would want a ruling on first.
3. **Should an ingest tick the gear at all?** Phase 1 proposes `ingest/` be
   declared quiet (`store.js`'s `quiet_resources`). It is a
person's act from another machine, not the box's homework — but it is also an
hour of pitches about a wait the card now names. *(Still open after the cost
wave: the lane's pings still turn the gear.)*
4. **The suppression list.** The page's own drop is suppressed by id; should
   `takeout_…` runs (dacru, but a drop on the wire) card too, or
are they imports that deserve their own sentence?
5. **Window and cadence.** Ruled in part: the card hides 60 s after the last
   event (§4b), the view keeps a run for 24 h and lists at most 8,
and a live run is re-asked on a 60 s beat (`RUN_BEAT_MS`, built), so its turn
to `sent`/`done`/`stopped` is seen. Still open: whether the beat should be
shorter near the lease's edge, and whether the card should say the machine's
name at all (the host is only knowable from the tree leg today).
6. **The click.** **Ruled and built:** a `done` card's line links the
   receipt's own bytes — `GET /kurji/blob/<hash>?name=<file>`, the owner-
gated blob door.
7. **Watched folders.** **Ruled and built:** a watch cycle that carried
   something converges its rolling receipt — whole, under
`watch-receipt_<hash8>.txt` — so its card reads `done` with the receipt
linkable. The privacy trade is taken knowingly: the receipt names the folders
a person keeps, and it crosses per changing pass, bounded by one line per
carried pass.
8. **A fraction, ever?** **Ruled: yes** — files and bytes landed of their
   total, off the plan that rides the run's first request (§4b). A
*percentage in words* stays out; the bar is the fraction.
9. **The words.** Shipped 2026-09-23 (§4c) and the owner's to overrule: "All
   sent — no receipt filed.", "Done — everything's on your node.",
"Stopped — 1,240 of 5,000 files (184 MB of 2.1 GB).", "quiet for 4m". They
avoid lanli's "filed", the mount's "on its way" and every percentage.
