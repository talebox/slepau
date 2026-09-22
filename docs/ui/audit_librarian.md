# The librarian audit — 2026-09-21

> **Status: report, 2026-09-21** — the kurji × lanli seam, walked from the
> screen down to both services. Scope: one object (a photo) and the words and
> numbers two services put around it. Not a fix plan; the ids below are brief
> material.
>
> **Not covered here (other live audits own it):** the filing sentence's
> number semantics, Library-as-a-view/the dacru seam, type/spacing — cited in
> one line where this doc touches their ground.

## 1. The five-line answer

1. **The thing that is off is a person-facing progress line whose trigger and
   count belong to the wrong service.** "Librarian: N filed…" fires while
   *kurji's thumbnail converter* is busy — `Index.svelte:59` subscribes to
   `tasks` (the conversion queue, `slepau/kurji/src/db/task/mod.rs:333-335`)
   and `Index.svelte:118-131` polls `/lanli/stats` every 3 s while that queue
   is nonempty, then one last ask 4 s after it empties — while lanli's own run
   state (`/stats.last_sweep`, `/stats.last_pass`,
   `slepau/lanli/src/db/data.rs:27-52`) and its own honest-pace line
   (`GET /arrivals`, `docs/lanli.md:583-585`) are read by nothing
   (`grep arrivals web/` finds one stale comment).
2. **The two numbers the owner compares are different populations.** The
   rail's "N things" is *my current records* (`Rail.svelte:134-150`;
   `slepau/kurji/src/db/facts_mine.rs:144-196`); the toast's "N filed" is
   *every unique blake3 the box has ever derived, household-wide, never
   dropped* (`slepau/lanli/src/db/data.rs:41-42`;
   `slepau/lanli/src/db/mod.rs:374-380`). They are not a subset pair.
3. **The rail's "Places" is not places.** It is lanli's `label` dimension
   (`rail.js:388-399`), and a chip like `screenshot` is a filename rule
   (`smuni/src/rules.rs:33,442-444`) rendered exactly like a model's guess or
   a person's word — the `told` bit arrives in the snapshot
   (`snapshot.js:64`) and no chip renders it. The same drawer's "N places"
   means tree paths (`Rail.svelte:145`; `engine.js:606`).
4. **The docs and the screen disagree about the librarian's voice.** "The
   librarian never asks, never moves, never notifies" (`docs/lanli.md:56-57`)
   and "no counts, nothing to poll … the librarian's whole voice is one
   settle line on the home screen per arrival" (`docs/notifications.md:115-121`)
   vs a toast headed *"Librarian: N filed. Everything's searchable."*
   (`librarian.js:289-290`).
5. **Ranked, fix first:** L1 (the line's trigger/claim), then L2+L4 as one
   counting decision, then L3 (what a word chip is). The word pair
   Library/Librarian is real but cosmetic by comparison — it is L6.

## 2. The word map

Occurrences: rendered = non-test component sites; code/doc counts are grep
occurrences, not render sites.

| term | what it names | who uses it | counts | collides with |
|---|---|---|---|---|
| `Library` | the room at the island base — a *question state* ("no saved view"), not a place | screen (`Tabs.svelte:83,92`), code (`store.js:45`, `Room.svelte:19`), docs (`room.md:33`) | 2 rendered; 30 code lines; `kurji.md` 3, `lanli.md` 9, `room.md` 6 | `Librarian` (one letter); "clears your library" (`refs.js:95-96` = the counter); "This is your library." (`Index.svelte:214`) |
| `Librarian` / `librarian` | the *service* lanli, spoken of in the third person | screen (`Inspector.svelte:313,315`, `Chip.svelte:73`, `Room.svelte:928`, `librarian.js:289-290`, `Inspector.svelte:135`, `views.js:563,609`), docs | 9 rendered (2 dead, below); 70 code lines; `kurji.md` 17, `lanli.md` 28, `room.md` 2, `dacru.md` 5, `notifications.md` 2 | `Library`; nothing ever speaks as "I" for the service |
| `lanli` / `kurji` | the two services | code only — imports, fetch paths, comments (`lanli.js:2`, `store.js:45`) | 0 rendered | neither name ever reaches a person; "the librarian" is the only one that does |
| `sweep` | *(lanli)* the periodic full derivation + watcher (`sweep.rs:1-6,926,1096`); *(island)* `engine.js`'s local view computation (`engine.js:2,210`); *(kurji)* boot maintenance `probe_sweep`/`orphan_sweep` (`slepau/kurji/src/db/def.rs`); *(docs)* lanli's act | code, docs | lanli `sweep.rs` 89 + `pass.rs` 77; island ~26; kurji `def.rs` 45; docs `lanli.md` 31, `kurji.md` 5, `room.md` 5 (all local) | 4 meanings, one word, no screen ever says it |
| `pass` | *(lanli)* the semantic pass after every sweep — look/hear/judge/embed (`pass.rs:1-6`, `db/mod.rs:111-152`) | code, docs | `lanli.md` ~25 lines; `pass.rs` is the module | "pass" as an ordinary verb in comments |
| `watch` / `nudge` / `arrivals` / `reading` | the prompt path, the scheduler hint, the settle unit, lanli's own person-facing word for the act | lanli code/docs; the island: 0 (`grep nudge web/` = none) | `docs/lanli.md:592-600` names nudge paths that no longer exist | the island neither nudges nor reads `/arrivals` |
| `filed` / `filing` | the island's word for `stats.facts`, and only that | screen (`librarian.js:289-290`), 1 rail legend (`rail.js:405`) | 2 rendered; docs use "filing room"/"unfiled"/"filed by hand" for *placement*, never for this count | docs never give this count a word |
| `digest` | **the owner's word** — appears in no doc, no UI, no service | nobody | 0 in `kurji.md`, `lanli.md`, `dacru.md`, `notifications.md`, `room.md`; elsewhere only blake3 digests | the closest single thing is the filing line; the act is lanli's sweep+pass, whose own person-facing word is "still reading" (`docs/lanli.md:583-585`) |
| `placard` | lanli's derived meaning, the output of the judgment | docs (`kurji.md` 10, `lanli.md` 8) | 0 rendered | "caption"/"tags"/"places" are its screen names |
| `Places` | *(strip)* lanli label words, "what a folder is about"; *(head)* distinct tree paths | screen (`Rail.svelte:559,593`; `:145`) | 2 rendered, opposite meanings | `facts/places`, "Also at", "From" = real spots |
| `label` | the wire kind behind "Places" | wire + chip title (`Rail.svelte:483` → `"label · N on the box"`), docs | 1 rendered title leaking the wire word | "Places", "about “x”" (`views.js:547`) |
| `facts` | *(kurji)* owned records (`facts_mine.rs`); *(lanli)* unique hashes; the two counts' shared wire word | code/docs | — | the count collision in L2 |
| `told` | a word a person said — the one non-derivable thing (`docs/lanli.md:431-441`) | wire (`resolve.rs:690-711`), snapshot (`snapshot.js:64`), grid lens (`lens.js:206-216`) | 1 rendered marker: the grid dot/ring; **0 on rail chips** | rule labels at 1.0 ring like told in the lens (`lens.js:305-310`) |

**Dead strings that name the librarian** (exported, tested, imported by no
component): `views.js:563` (`count_label`), `views.js:609` (`counts_gap`).
`Room.svelte:928` and the rail carry their own literals instead. Likewise
`era_bands`/`guess_targets`/`with_guesses` (`librarian.js:186-231`) name
`store.js`'s `ask_guesses` and `POST /lanli/guesses`, neither of which exists.

## 3. The ownership map — one photo, end to end

| step | who acts | truth lives in | file:line |
|---|---|---|---|
| **Arrives** | person drops (`Index.svelte:377-393`) or dacru ingests; kurji writes the record: `name`, `arrival{how,batch}`, `meta.b3`, probe | kurji (spine) | `slepau/kurji/src/ingest.rs`; `docs/kurji.md:160-168` |
| **Gets noticed** | lanli's watcher hears any kurji stream text, nudges, debounces 2 s, sweeps kurji's `/facts` + tree, lands `Facts` rows keyed by blake3, then the pass | lanli (derived; rebuildable) | `sweep.rs:36,926-1030,1096-1143`; `pass.rs:1-6`; `db/facts.rs:1-6` |
| **Is named** | kurji's `Media.name` — edited in the lightbox's top bar by PATCH | kurji | `Details.svelte:167-173`; lanli's own `Facts.name` is "the smallest path wins", never shown: `db/facts.rs:26-30` |
| **Is dated** | kurji's probe settles EXIF/name/told (`DateSource`); lanli guesses an era (`when_guess`) and the Inspector wears it as "looks like 1999" with a `?`; a typed date is parsed in the page and PATCHed to kurji | kurji for `taken`; lanli for the guess | `smuni/src/rules.rs:256-271`; `librarian.js:19-25,172-173`; `Inspector.svelte:153-174,221-256` |
| **Is tagged / named as people/events** | lanli's look (`tags`, `caption`, `seen_text`, `people`) via `/lanli/about`; told words via `/told` (text) or `/correct` (structured) | lanli — kurji's PATCH has no tag field | `db/facts.rs:96-120`; `Details.svelte:62-70`; `ends.rs:193-248` |
| **Is counted** | rail: my records (`sweep.total`/`snap.facts.size`); toast: the box's unique hashes | neither agrees | `Rail.svelte:134-150`; `librarian.js:286` |
| **May be deleted** | person, via `DELETE /kurji/kurji/{id}`, with a "Used by" conscience; a claim keeps the record alive — "this only clears your library" | kurji | `store.js:176-177,285`; `refs.js:62-106` |
| **Survives deletion** | lanli's row stays, with a dangling media id — a spined DB never drops a fact row | lanli | `db/mod.rs:374-380` |

## 4. The ranked inconsistency list

| id | in the owner's terms | evidence | consistent would mean | smallest version | 1-liner / wave |
|---|---|---|---|---|---|
| **L1** | "the librarian says it filed N and everything's searchable — but it says it while I'm *scrolling the attic*, and then the number never moves" | `Index.svelte:59,84,118-131`; `task/mod.rs:333-335`; `librarian.js:285-291`; `db/data.rs:27-52`; `docs/notifications.md:115-121`; `docs/lanli.md:56-57,583-585` | the line's trigger is lanli's own run (or an ingest), and it can say "not run yet / reading / settled" | render `last_sweep.when`/`last_pass.when` (already in the payload) beside the count; make "searchable" conditional on the sweep having run since the drop | wave (1 island child + 2 doc lines) |
| **L2** | "N things on the rail, M filed in the corner — which is a subset of which?" | `Rail.svelte:134-150`; `engine.js:599`; `slepau/kurji/src/db/facts_mine.rs:144-196`; `slepau/lanli/src/db/data.rs:41-42`; `slepau/lanli/src/db/facts.rs:1-6`; `slepau/lanli/src/db/mod.rs:374-380` | the two strings name their populations, or count one | say "N of yours" vs "N the box has read" | 1-liner (copy); wave if the counts change |
| **L3** | "why is `screenshot` a *place* I can filter by? Who said it?" | `Rail.svelte:559,593`; `rail.js:388-399`; `resolve.rs:606-610,690-711`; `rules.rs:33,442-444`; `snapshot.js:64`; `Chip.svelte:44-76`; `lens.js:300-310` | a chip says where its word came from (rule / person / the box's guess), and the strip is not called "places" | mark certainty on chips: certain (≥0.999) vs guessed | wave (wire `source` + snapshot + chip) |
| **L4** | "the librarian says 1,027 filed, but I deleted 300 photos and it didn't go down" | `slepau/lanli/src/db/mod.rs:374-380`; `slepau/lanli/src/ends.rs:187-189`; `librarian.js:289`; `search.rs` (owner-scoped); `store.js:176-177` | a count a person reads counts what they can still see, or names the box's memory | stop claiming "Everything's searchable"; count owner-scoped or subtract dangling rows | 1-liner (claim) / wave (scope or retire) |
| **L5** | "typing a word and dragging a photo into a view feel like the same act — one of them disappears from half the house" | `Inspector.svelte:99-140` (`/lanli/told`); `slepau/kurji/src/views.rs:395-440` + `slepau/kurji/src/db/views.rs:1573-1620` (`/correct`, server-side, as the person); `slepau/lanli/src/ends.rs:193-248`; `docs/lanli.md:465-520` | one door, or the two are told apart in the UI | send the Inspector's word through `/correct` when it names a filter, or say "this is only a note" | wave |
| **L6** | "Library, librarian — and saving a view means I left the Library?" | `Tabs.svelte:83,92`; `store.js:45`; `Room.svelte:91,123`; `librarian.js:289-290`; `Inspector.svelte:313` | the room and the service are not one letter apart | rename the unsaved-tab state ("Everything", "No view") | 1-liner-ish (copy; the view seam is another audit's) |
| **L7** | "nobody can agree on what to call the pass" | `sweep.rs:1-6`; `pass.rs:1-6`; `engine.js:2,210`; `slepau/kurji/src/db/def.rs` (`orphan_sweep`); `docs/lanli.md:583-585` ("reading"); 0 "digest" | one act, one word — the docs already have one for people: **reading** | use "reading" in the island's line, keep sweep/pass internal | 1-liner (copy) |
| **L8** | "N faces someone put a name to" is not faces | `Rail.svelte:543`; `rail.js:486-497` (sums per-word counts); `engine.js:563`; `resolve.rs:704-711` | the word matches the arithmetic ("N name-mentions", or count distinct) | reword the label | 1-liner |
| **L9** | "the map says the island nudges and /arrivals doesn't exist — neither is true" | `docs/lanli.md:592-600`; `Home.svelte:258-262`; `serve.rs:190-199`; `grep nudge web/` = 0 calls; `socket.rs:84-104` (unused) | the docs say what ships | fix the two sentences | 1-liner (docs) |

## 5. The drill-down on the top five

### L1 — the progress line rides the converter

**Path.** `Index.svelte:59` `tasks$ = db.subscribeTo("tasks")`; the server
broadcasts the queue length on spawn and completion
(`slepau/kurji/src/db/task/mod.rs:333-335`, `:373`, `:416`). On any nonzero
value `Index.svelte:118-131` starts `ask_timer` (`ASK_MS` 3000) and calls
`stats_ask` (line 84, `paced(lanli, GET /lanli/stats)`); when the queue is
empty for `SETTLED_MS` 4000 it runs `settle()` (107-113) — one last ask, then
a 6 s toast from `filing_line` (`librarian.js:285-291`). lanli's real state is
in the same payload — `last_sweep`/`last_pass` (`db/data.rs:35-37`,
`db/mod.rs:93-152`, written at `sweep.rs:920`, `pass.rs:769`) — and read
nowhere. The server-side sweep cadence is boot + 300 s + nudges
(`sweep.rs:211-217`; `config/knobs.toml:302-307`); the watcher nudges on any
stream text with a 2 s debounce (`sweep.rs:36,1096-1143`).

**Edge cases a fix must not break.** lanli absent → silence (`Index.svelte:71-81`);
lanli refusing (429) → the shared bucket holds every ask, and the poll must
not steal a walk's slot (`lanli.js:5-12`, `may_poll`); lightbox open → no
poll; a *browse* that queues thumbs (`task/mod.rs:176`, an attic listing) must
not be read as an ingest; two bursts overlapping; toast id reuse (`not_id`,
`Index.svelte:67,94-97`); unmount cleanup (`Index.svelte:155-166`).

**Tests.** `librarian.test.js:92-107` pins the two sentences; a new pure
`progress_line(stats)` (age of `last_sweep.when`/`last_pass.when`) is a
`node --test` suite. Service side already pinned:
`slepau/talebox/tests/it/lanli.rs:842-846,931-934` (the pass's `when`
advances; a second pass makes 0 calls), `anchor_blind_filing.rs:804-842`
(`last_pass`/`last_sweep` shape). If the fix used lanli's socket `status`
resource (`slepau/lanli/src/socket.rs:101-104`), no browser resource table
exists for lanli (only chunk has one, `web/common/stores/resources/chunk.ts`),
so pinning it needs a new lane or an it test — prefer HTTP and the pure suite.

**Files a fix child would touch.** `web/apps/kurji/Index.svelte`,
`web/apps/kurji/librarian.js` (+ `.test.js`), `docs/notifications.md:115-121`,
`docs/lanli.md:583-585`.

### L2 + L4 — the two counts (one decision)

**Path.** Rail: `snapshot.js:120-141` loads `/kurji/facts/mine`
(`views.rs:720-737`) paged; `facts_mine_page` skips `still_arriving` records
and answers one row per owned `MediaId` (`db/facts_mine.rs:144-196`);
`engine.js:599` `total: matched.length`; `Rail.svelte:134-150` renders
"N things" / "N of M". Toast: `GET /lanli/stats` → `DBStats::from`
(`ends.rs:187-189`, `db/data.rs:39-52`) `facts: db.facts.len()` — a map keyed
by `B3` (unique content), whole-box and unscoped, and on a spined box
**monotone**: `land_sweep` drops rows only when `spine.is_none()`
(`db/mod.rs:374-380`).

**Edge cases.** Two records, one hash (dedup) → 2 vs 1; shared content → one
row per owner, one hash, one lanli row; attic/kept records still owned →
counted by both; a half-hashed upload → absent from kurji's snapshot;
deletion → rail down, lanli flat; a fresh box before lanli's boot sweep → 0
filed; a spineless test DB → rows *do* drop (different behaviour under test
than in the lane).

**Tests.** `snapshot.test.js` (the folds);
`slepau/kurji/src/db/facts_mine.rs:327-369` (the page's skip/`more` rules);
lanli's `db` tests around `land_sweep`; the live shape in
`slepau/talebox/tests/it/lanli.rs` (stats fields). A new it lane would pin
"delete a record → kurji's count drops, lanli's does not".

**Files.** `librarian.js`/`Index.svelte` (copy or query),
`slepau/lanli/src/ends.rs` or `db/data.rs` only if the count gains a
scope/split; docs `docs/room.md:221` (the head line) and `docs/lanli.md`.

### L3 — what a chip's word is

**Path.** `engine.js:81` seeds strips for `label`/`person`/`event`;
`offer()` builds vocabulary from `snap.marks` with `count: e.marks.size`
(`engine.js:186-198`); `Rail.svelte:558-596` renders the Places strip
(dimension `label`, legend "N words", idle "no place words yet");
`rail.js:388-399`. The words come from `resolve::marks`
(`resolve.rs:690-711`): rule labels (`resolve.rs:610`, from `smuni::rules`),
rendered judgment labels, and told words unioned — with a `told` flag only
for the person's own (`resolve.rs:704-711`); rule words score exactly 1.0 and
`told:false` (`docs/kurji.md:753-757`). `R_SCREENSHOT` fires on a
filename/path (`rules.rs:33,442-444`), so `screenshot` in a Places chip is a
*filename rule*, not a person and not the model. The snapshot keeps `told`
(`snapshot.js:57-64`); `Chip.svelte:44-76` takes only
`{label, n, plus, settling}`; only the grid lens distinguishes
(`lens.js:206-216` told dot; `lens.js:300-310` ring for `told || s ≥ 0.999`).

**Edge cases.** A told word at 1.0 and a rule at 1.0 are indistinguishable
even in the lens (the docs' ring rule, `docs/room.md:176`, says so on
purpose); person marks are told-only by construction; shelf words are marks
too; a label with no marks on *my* records vanishes (scoping); namespaced
labels (`finances/receipts`) truncate to the tail on chips and slabs
(`rail.js:498-506`); the true places (folders held whole, `Rail.svelte:597-620`)
sit under the same title.

**Tests.** `rail.test.js` (chip shapes, `chip_ids`), `snapshot.test.js:47-58`
(the `told` flag folds), `lens.test.js:218,374` (dot/ring semantics), lanli
`ends.rs:1014` `the_marks_door_ships_every_kind_word_major_with_the_told_bit`
and `resolve.rs:1203`
`vocabulary_counts_labels_events_and_told_people_scoped_to_the_asker`. A
`source: rule|told|judged` on the marks row is the honest wave; a certainty
marker (≥0.999 vs else) is a pure-suite one-liner.

**Files.** `web/apps/kurji/rail.js`, `Chip.svelte`, `Rail.svelte`,
`snapshot.js` (already has `told`), `slepau/lanli/src/resolve.rs` (+ the
generated `web/common` copy only if a wire row changes), `docs/room.md:155-199`.

### L5 — one act, two doors

**Path.** The Inspector's "Add a word" posts `/lanli/told {b3s, text}`
(`Inspector.svelte:99-140`), and a date found in the text is PATCHed to kurji
by the page (`Inspector.svelte:120-170`). A drop-in on a saved view goes
browser → `POST /kurji/views/{id}/fence` (`views.rs:366-440`), and the
**kurji server** calls `/lanli/correct` with `label`/`person`/`event` as the
person (`db/views.rs:1573-1620`; `views.rs` `Lanli::say`). `/told`'s body has
no structured fields (`ends.rs:193-198`); `/correct`'s does
(`ends.rs:220-248`). Docs promise "one correction door"
(`docs/lanli.md:465-520`) and say the island's fields are built; they do not
say the two doors produce different kinds of memory.

**Edge cases.** "Rosa is in this one" typed → searchable text, but
`/resolve {person}` cannot find it; the same sentence dropped into a person
view → a structured mark every room agrees with. A typed date is offered as
"Date it X?" (kurji PATCH); a `/correct` date rides the told row and the
caller patches. Take-back (`DELETE /told/{id}`) is author-only
(`docs/lanli.md:431-441`). No lanli → the field must not render (it does not).

**Tests.** The pure parsers are pinned (`when_in.test.js`, `without.test.js`);
the Inspector's tell has no pure suite (component code) — a fix should
extract `tell_body(text)` into a pure module first. Service-side corrections
are covered in `slepau/talebox/tests/it/anchor_blind_filing.rs` and the fence
in `mount_facets.rs`; a UI change to use `/correct` needs a lane.

**Files.** `web/apps/kurji/Inspector.svelte` (+ a new pure module/`.test.js`);
`slepau/kurji/src/db/views.rs` only if the fence's hints are reused.

## 6. What I deliberately did not cover, and the first fix

**Not covered:** the topics named in the header; auth roles and the household
stance; the model upstream (no model was called); live service responses (only
code was read); `docs/faces.md` (unbuilt); family replication of lanli's
facts; the mount's `.librarian`/`.status` rendering. I also did not verify
at runtime that the owner's `screenshot` chip came from a rule rather than a
told — the §5/L3 path is the only one that yields it on a model-less box.

**First fix — L1, one child, one wave.** Make the librarian's line speak in
lanli's own state: render the age of `last_sweep`/`last_pass` from the
`/stats` payload the island already fetches, trigger the line on ingest
(`ingest/*`/`media` pings) or on lanli's own sweep, and stop claiming
"Everything's searchable" until a sweep's `when` is newer than the drop. The
pure suite is `librarian.test.js`; the two doc lines
(`docs/notifications.md:115-121`, `docs/lanli.md:583-585`) come along. That
removes the exact moment the owner is describing: a digest that appears while
nothing is being digested, and stops before what it describes has happened.
