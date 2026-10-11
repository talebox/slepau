# lanli — the library

> **Status: the library, 2026-10-10 — the listener is gone.** The store, the
> read half and the loop are kurji's now (stages 1–3 of the change that
> carried this record), and stage 4 rewrote it as the library's. The engine
> below (the floor, groups, evidence, judgment, told, the keys) stands — it is
> what this
> crate is. What changed is what runs where: kurji owns the store
> (`<home>/library.spine.redb`) and runs the loop as its own task
> (`slepau/kurji/src/derive/`), and the read half answers from kurji's rows.
> This crate is a **library**: no server, no client, no HTTP, no tokio, no
> `async` in its `src/` at all; it takes X (bytes, a slice, words) and returns
> Y, holds nothing, and `models.*` is the whole of the removability story.
> The judgment describes (`describe_group`, seam 2), the inbox is gone whole
> (seam 4: no `/proposals*`, no receipts, no cards tool), and `told` gained
> structure (seam 3: `/correct`, `/resolve`, `b3s | group` corrections —
> §Corrections). Read `docs/kurji.md` first for the render layer, views,
> profiles and the watch discipline; read on here for the engine. Code:
> `slepau/lanli/src/` plus `db/` (the contracts and the store's tables); the
> floor rules, the near-dup ladder, the vector sidecar and the
> judgment-cache discipline live in `smuni/` (`docs/smuni.md`); the loop and
> the doors are `slepau/kurji/src/` (`derive/`, `read.rs`,
> `library_ends.rs`); gated by `slepau/talebox/tests/it/`. Companions:
> `docs/faces.md`, `docs/anchor.md`, `docs/dacru.md`, `docs/kurji.md`,
> `docs/smuni.md`.

The anchor plan (`docs/anchor.md`) ends with a corpus that is safe, deduped
and mounted — and still a mess. lanli is the funnel's owner: the library that
makes the corpus *feel* organized, on household hardware, zero landlord.
Parents: `docs/anchor.md`, `docs/talebox_plan.md` §lanli, `docs/dacru.md`.

> **kurji states facts about bytes; lanli derives meaning from facts.** The
> library never asks, never moves, never notifies, and holds nothing: it
> derives, and kurji remembers.

kurji holds the bytes, so it reads them. The library never holds a byte: it
is handed bytes, a slice or words and returns the meaning derived from them.
It has no door of its own — a quality of every other room, not a room. The
one thing it derives that nobody can re-derive is a person's own word, and
that word is a row kurji keeps.

The two designs before this one left one lesson each: kinds are the wrong
gate (**few gates about what is true, one good judgment with the whole
context, and the group — what arrived together — is the unit of judgment**),
and cards are permission machinery — `file | ask | leave | tuck` existed
only because `file` *moved things*, and a skippable question about files
someone chose not to sort is homework wearing an inbox's clothes.
**Annotate, never place.**

## The stance — four principles

1. **Annotate, never relocate.** Everything lanli produces is metadata; every
   organization a person sees is a *render* of metadata. `tree/` is one
   hundred percent human: read as the strongest signal, never written. No
   `lanli:file` cap — the library holds no pen.
2. **Wrong is cheap by construction.** A bad judgment is a weird shelf, not a
   lost file; the next render fixes it, and a better model re-renders
   everything it ever judged. No undo story, no trust ramp — those solved
   problems placement created.
3. **Unknown is a shelf, not a question.** Every file already has an arrival,
   a kind, a source and an owner — a deterministic floor that costs zero
   calls and is most of "organized". Ignorance renders humbly
   (`around-1999/`), correctable in place, or never — and never is fine.
4. **Pull, never push.** Corrections happen at the point of encounter. The
   parlor (tavla) is the one place questions live, and the *human* asks them.

## What lanli is not — the refusals, up front

- **Never a byte-mover.** No blob downloads, no proxying bytes. Shelf rows
  carry a media id; the consumer fetches from kurji.
- **Never asks first.** No question cards, no inbox, no badge, no count of
  wants anywhere. A question mark is worn by a shelf, answered whenever a
  person happens to care.
- **Never writes.** Not the tree, not a date, not anyone's dataset. A
  correction that changes a fact is run by the *client as the person* — the
  page or dacru PATCHes kurji with the person's own token, provenance honest.
  The library only parses the word; kurji remembers it.
- **Never invents a date.** A model's guess is a `when_guess` with a
  confidence, rendered as an approximate shelf, never written anywhere. Only
  a person's word, EXIF, or a name dates a thing.
- **Never hides, never resurfaces unbidden.** The system shelf drops out of
  the default lenses, never out of search or the mount; no "on this day", no
  memories push.
- **Never notifies.** At most one settle line per arrival, then silence — the
  librarian's row in `docs/notifications.md` is withdrawn.
- **Not the inference gateway.** The library builds a request and never
  sends one; kurji's loop dials the household's configured model rows (the
  landlord clause: a per-household choice, watched through the vreji meter).

**A lanli with no model configured is still useful**: the floor is
deterministic, and the models are an enhancement layer, never load-bearing for
correctness.

## The six layers

### 1. The floor — deterministic, instant, most of "organized"

Before any model runs: the timeline from EXIF/name/told dates, `by-kind/`,
dedup folding the second laptop, provenance (which machine, which path, which
drop, which day), and every hand placement in `tree/`. *Zero LLM tokens
spent; most of "organized" already true.* Nothing above may break it.

**A record kurji can't describe is not on a shelf** (`docs/kurji.md`, "A
record the box can't describe is not a member yet"): an ingest sends its
content first and its paths last, so between the two legs a record is bytes
with no name and no place — crossing, and no view, count or page of kurji's
holds it. The sweep reads kurji's own predicate
(`slepau/kurji/src/db/mod.rs::Media::still_arriving`) and holds those
records out of the shelves, so a media id never stands where a filename
belongs. (The sweep is kurji's task now; the predicate is its own.)

### 2. Groups — the unit of judgment

A person never meets a group; it is the unit of *judgment*, never of
*conversation*. Every content belongs to one group by **provenance**:

| provenance | key | how it is known |
|---|---|---|
| a drop | `drop_<ts>_<rand>` | the web mints one per `post_many` and stamps every file (`X-Batch`); kurji keeps it as `arrival {how: drop, batch}` |
| an ingested directory | `hosts/<machine>/<path>` | dacru's ingest, the spot's parent |
| a clock chain | `chain/<owners>/<first created>` | records that predate the stamp: one cohort's drops whose `created` sit within `GROUP_GAP_SECS`; and, stamped, one cohort's one-file drops within `SINGLE_GAP_SECS` (a phone's auto-upload is one group a day). `<owners>` is the whole owner set, sorted, joined with `+` |
| a single | `one/<b3>` | a file with no company |

No minimum size, no kind filter; groups nest (a judgment on the parent is
context for the child); identity is the provenance key, derived every sweep,
never persisted; a group's owners are its members' owners united.

A chain's key is a fact about the corpus and both halves move: an older record
syncing in later takes `<first created>` back, and a co-owner's file joining
takes `<owners>` from `anna` to `anna+bob`. A re-key must not be a forgetting —
judgment and people's answers follow the members onto the group now holding
most of them (`DB::regroup`): the judgment's move is box-local (a re-judgment
is a cache); a person's word is written down again as its own `ToldSet`, in the
stream of the person who said it, so the next boot reads it back and the union
lane carries it to the other boxes. An ingest run is stamped
(`ingest_<ts>_<rand>`, dacru ask #1, landed) — the **arrival** the settle line
and the arrivals shelf speak about.

**Residue, deliberately unfixed (N3).** A stamped one-file drop and an
unstamped record with the same owner set and the same `created` second collide
on `chain/<owners>/<first>` — both format that one id — and the second `insert`
silently wins, so one group's members vanish. Pre-existing, not caused by the
regroup; left alone because the fix re-keys chain ids a second time in the
release that already re-keys them once. The fix is to put the stamped flag in
the id and let the migration — generic over id shapes for exactly this — carry
the rows.

### 3. Evidence — gathered, not judged

Looks (captions for images, posters for video, first pages for PDFs), reads
(text heads), listens (speech to text), `phash` for near-dups, faces when the
sidecar is present. All cached by content hash, all budgeted, priority by cheap
signals, nothing excluded — the look must eventually reach every image, because
search is the escape hatch of last resort. Every token the small model spends
here becomes **search capital**: cached by blake3, it transfers across machines,
hosts trees and renames for free, and never expires.

### 4. Judgment — one prompt, one tool, per group

One request per group, one tool call back, cached under blake3(`JUDGE_VERSION`
‖ canonical input) — the current version only: a bump re-asks, and an answer
under an older key is not read. The prompt carries the group line, the
parent's description, told words, the member listing to `LISTING_CAP`, a
`profile:` line per distinct thing an owning person has said about themselves,
and the group's own free mtime evidence (`rhythm:`) — evidence, never an
instruction, same as `told:`. Since v5 the listing is
numbered and a part claims `rows` off it; since **v6** the stored claim is the
member's own hash (`Part.b3s`, row-unique where a name is not), with the
printed `names` kept beside it for a reader's eyes — a row with no hashes
claims nothing — and the reply is capped (`REPLY_MAX_TOKENS`).

**Out** — the one tool, `describe_group`, `tool_choice: required`. It
*describes*; it wants nothing:

```
what:         one sentence — "a format test corpus", "polaroid scans of one trip"
shelf:        keep | tuck | system   — where the pile sits relative to the lenses
label:        a topic fragment, optional — "finances/taxes", "trips/lake"
event:        a name when the pile is one occasion, optional
when_guess:   YYYY | YYYYs + confidence — renders as around-<era>, never applied
parts:        this is several things: [{rows, shelf, label?, event?}] — one
              level; a row no part claims stays covered by the description above
confidence, reason
```

The old verdicts map onto it (`leave` → `system`, `tuck` → `tuck`, `file`'s
label → `label`, `ask` → a low confidence and a `when_guess`, `split` →
`parts`), so seam 2 cost zero new calls once a group was fresh.

- **`system`** — build output, caches, fixtures, app internals: out of the
  default lenses, covering its subtree, children still looked at at low
  priority. **The root-leave guard is retired** — nothing files now.
- **`tuck`** — screenshots, memes, receipts: findable, off the timeline and out
  of the default gallery lens.
- **`when_guess`** — an approximate shelf and a marked band at that era; the
  approximation is worn in the name, which keeps a wrong guess feeling like
  modesty, not a lie. **`worth_a_look` retired at v5** — a highlight list
  nothing read.

**Judgments are re-asked by rule, not by every new file:** a standing judgment
covers new members until membership grows by ten files or a fifth, a person
told something about it, evidence lands that the judgment never saw, or members
are renamed. A nudge steps around the rule; the cache is by input, so an
unchanged group answers free.

### 5. Shelves → kurji's views (superseded 2026-09-08)

Shelves as lanli-shaped renders retire; organization is kurji's user-made views
(membership + layout + fence) and lanli's meaning is the vocabulary they filter
by. Two properties carry over intact — **idempotent and regenerable** (a render
is a pure function of the datasets) and **scoped at query time** to what the
asker's token can read, all the way down:

- **A fold is counted the way the asker can see it.** Two files only fold when
  they share an owner, so a near-dup component is cut back to one owner-closed
  group per owner before it leaves the ladder; a multi-owner file sits in each
  of theirs and no cut is dropped for being contained in another. The cut shown
  is the asker's own, so `dup_count` is exactly what their `dups/<cluster>/`
  listing holds.
- **A cut is named `<stem>_<quint>`** off its own hash-smallest member, and the
  name is **not stable across sweeps**: a smaller hash arriving, leaving or
  being renamed renames the facet. Accepted — clusters never ride the store
  and nothing persistent references a cluster name.
- **A caption is lent downhill only, and only by a near-dup.** A representative
  lends its look to a member only where its owners cover the member's *and* its
  own `phash` sits within `HAMMING_BITS` of the member's — a cut is a chain and
  the loan must not reach through it. The nearest eligible cut wins; refused,
  the member pays for its own look.
- **A headline is what its own cells add up to**; **an arrival is your own
  arrival** (`GET /kurji/arrivals` answers the asker's own chain); **an
  aggregate is an answer like any other** (`GET /kurji/devices`' rhythm,
  `POST /kurji/colours`' hue). A machine's *placard* is not scoped. **One
  named exception: `GET /kurji/librarian` and the socket's `status` are
  household-wide** — how much and how far, never whose and never what.
- **Every shelf explains itself**: a head carries `{what, why, confidence,
  judged}`. Leaves are contents, not entries; bytes come from kurji.

### 6. Memory — the floor nothing falls through

One table. **A correction is a told with structure; a hand move is a told
authored by the tree:**

```
told: ToldId → { b3s | group, text?, date?, label?, person?,
                 event?, shelf?, hand?: path, by, when }
```

- **Told** is the one dataset nobody can re-derive, a register in kurji's own
  store; scoped to what you own; `DELETE /kurji/told/{id}` (the author only)
  takes a word back and the next render forgets it. `GET /kurji/told` with no
  `b3` answers **your own words, newest first**; `GET /kurji/told?b3=` is the
  per-content lookup.
- **A hand move is the strongest word**: a move into `tree/<path>` is
  remembered against the file's group as `filed by hand → <path>` and rides
  into the next judgment. The tree itself is the taxonomy.
- **What died:** the answers state machine, trust counters, `GET /trust`,
  graduation; old answer *texts* fold into told.
- **Search** ranks over everything evidence and memory hold — name, caption,
  tags, seen text, told text, labels — scoped to the asker. A hit in what a
  person said outranks a hit in a name. `GET /kurji/search?q=` and
  `GET /kurji/about?b3=`
  remain the escape hatch of last resort; the chrome's overlay asks this door
  first (`web/apps/kurji/store.js`).

## Corrections — every room, its own verbs

**Built 2026-09-08 (seam 3).** `/correct`, the reader behind it (reused,
not forked, from `/kurji/when`), `DELETE /kurji/told/{id}` taking a structured correction
back whole, and `/resolve` — the door kurji's views ask meaning through — are
kurji's doors now (`slepau/kurji/src/library_ends.rs`, `read.rs`); the reader,
the parsers and the told table are the library's (`slepau/lanli/src/told.rs`,
`resolve.rs`).

```
POST /kurji/correct { b3s | group, text, label? }  → told with structure
```

`label` is the topic named outright by a caller that already knows it (kurji's
drop-in into a label view) and wins over anything the reader pulls out of the
sentence — most of all on a box with **no model at all**, where it is the only
other way a label gets set. `person` and `event` have their own told fields;
both used to be honestly empty.

A `group` targets a whole pile at once — name the band, not each scan; resolved
against the live groups at read time, so a pile that grows after the word still
carries it. **And a word reaches the members its author owns** (Ruling 3 / S2):
a pile belongs to everyone with a file in it, so a shared machine's directory
holds housemates' content — a correction is a person's word about their own
things, not a label stuck on the pile for the whole house. The same fence holds
wherever the word is read back — `/kurji/about`, the facet leaf, `/kurji/resolve`,
`/kurji/search`, the shelf walk, the evidence a vector composes from — so no two can
disagree; hashes named outright need no narrowing. The reply carries
`members`: the b3s and media ids it covers right now. A date lands through
kurji's `taken` door at told confidence, **run by the client as the person** —
one PATCH per member — and kurji remembers the word, so `about()`'s `when_guess`
drops out before any sweep and comes back if the told is taken back. A `Told`
has no field for a fact kurji owns (kind, arrival), by construction.

`/kurji/resolve` answers a view's meaning filters — `label`, `person`, `event`,
`text`, `shelf` — from the index and `told` alone, scoped like `/kurji/search`,
never
a model call. Filters in one request AND together; an `any_of` group asks once
per filter and unions. Answers media ids, matching kurji's `CursorQuery::ids`,
plus `near_capped` — true when the request's near scan hit `NEAR_SCAN_CAP` and
the answer is what the budget reached.

**The island's own tell takes the door it can (built 2026-09-22).** The
Inspector's "Add a word" field posted `/told` for every sentence while a drop
into a person or label view went through kurji's fence to `/correct` — one act,
two kinds of memory. It now posts `/correct`, as the person, for the fields the
sentence **plainly names** and only those the box already knows
(`web/apps/kurji/tell.js` reads the vocabulary off `GET /kurji/marks`); the
field says which of the two it will be before Send (`tell_hint`). A structured
tell never calls the reader (`land_then_read`, `library_ends.rs`), so a word the box
knows costs no model call.

**In the island:** the shelf head's one field (a date, a place, a word), the
Inspector's tell field and the stage's date field. In the mount, superseded by
`docs/kurji.md`'s contract — the directories a person would `mv` onto never
render, and **the sorting table is superseded too** (2026-09-08): review lives
in the view builder.

## Where the loop runs

The loop is not here. It is **kurji's own task** (`slepau/kurji/src/derive/`):
one round per wake, debounced, retried, cancellable at shutdown, weighed
against conversions through `DB::derive_in_flight`, and `202`-shaped at
`POST /kurji/derive`. There is no listener, no `/lanli/*` route and no
`[slepau.lanli]` row: the sweep reads the store it lives in (`DB::facts_page`,
`Tree::readdir`) and hands the bytes a contract needs to this crate in
process (`derive::bytes::Store`).

**Attention is the scheduler.** The nudge door (`nudge {path | b3}`,
fire-and-forget) is the engine of the seamless feel: the kurji island nudges on
a directory open, dacru's facet room on `readdir`, the stage on show. Whatever
a person looks at is judged and captioned first; the corpus nobody visits waits
for the night budget. A nudge is **capped and validated** and deliberately
**not owner-gated** — it buys no answer a person could not already ask for,
only moves their own place in a queue the box was going to spend anyway.

**Settling.** While an arrival (a drop, an ingest run, a chain's day) still
receives files the shelves sharpen quietly; when it settles — no new member for
`SETTLE_SECS` — the arrival is *in*: `GET /kurji/arrivals` flips it and the home
screen may say its one line. Every arrival buckets a second time by calendar
day, so a batch reused forever gets one row per day it carried something.
Gated on `Facts::mtime` instead of `created`, the same knob answers "is this
*content* still changing" for the look/hear/judge queues — a `dacru watch ~`
under a running build spends nothing on a hash that keeps being rewritten.
Churn queues last, never blocks (`docs/kurji.md`, "The watched home").

**Honesty about pace.** `GET /kurji/arrivals` carries `reading: n_of_m` and the mount
renders one quiet line: "still reading — 34,102 of 48,213." **One word for the
act: reading** — the kurji island's line speaks it aloud
(`web/apps/kurji/librarian.js`), built on `GET /kurji/librarian`.

## People — pull-only, in the companion

Faces keep their own doc (`docs/faces.md`) and their division of labor: **kurji
detects and embeds** (the optional sidecar), **lanli clusters and names are told**
(clusters derived, the names kurji's rows). The cluster *card* never ships; naming
is a rename in the mount, a field on the shelf head, or an entry on the sorting
table — whenever, or never. Off by default; on when the sidecar is present and
the household turns it on; embeddings never leave the box; a face can be told
forgotten, and search still finds the photos by everything else.

## The datasets — hash first, id second

Every judgment and every piece of evidence is cached by content hash (full
blake3, the blob store's address) or by input hash, so it transfers across
machines, hosts trees and renames for free.

```
facts:      BlobHash  → { kind, taken, labels, name, entry, media, size, cluster,
                          arrival, caption, tags, seen_text, people, when_guess,
                          look_kind, phash, near, faces: [{n, cluster}] }
judgments:  InputHash → { version, model, output (the tool call), tokens, when }
told:       ToldId    → { b3s | group, text?, date?, label?, person?,
                          event?, shelf?, hand?: path, by, when }
profile:    NoteId    → { text, by, when }                (docs/kurji.md, "profiles")
people:     PersonId  → { name, by, when, forgotten? }          (docs/faces.md)
vectors:    per model: flat f16 file, mmap'd; (BlobHash, n) → offset
```

Persistence is kurji's spine — redb (`<home>/library.spine.redb`, opened by
kurji at boot; ~300k `facts` rows ≈ 40 MB,
settle under a second). `judgments` is the one table whose loss costs real
recompute; `told`, `profile` and `people` the ones whose loss costs a person's
words. Shelves are never stored — losing them costs one sweep.

## The models — one row each, by job

A model is a row in the box's catalogue, and a job asks one through its
**binding** (`common::models::ask`, `config/knobs.toml`); kurji's loop reads
its four fresh every round and never dials an endpoint nobody picked. The
library builds the request and parses the reply; the call itself is the loop's.

| job | binding | why |
|---|---|---|
| looks and reads (per file) | `models.quick` — a small multimodal row, ~1 s a photo | many, cheap, cacheable forever: search capital |
| listens (per file) | `models.hear` — a whisper.cpp server or an OpenAI-shaped row; the row's name rides the form and its key the bearer | many, cheap, cacheable forever; **ten minutes automatically, the whole recording on a person's ask** (`docs/transcription.md`) |
| descriptions and the reader (per group, per sentence) | `models.judge` — the big row, ~20 s, one request at a time | few, and the whole context must fit in one head |
| embeddings | **built into the binary** (`smuni::embed`, potion-base-8M at f16) — and `models.embed`'s own address for `/v1/embeddings` as an optional upgrade where a household serves one | tier 3, on every box |

`Asked::None` — the binding is empty and the thinking row has nothing either,
or a row that has no address — is the ordinary *no model, no problem*: that job
idles and the deterministic floor stands. `Asked::Refused` is a binding naming a
row nobody wrote, or one that can't do the job, and it is recorded under the
binding's name (`knobs::record`) so the settings page says why beside the
dropdown that caused it.

## The shape — a crate, not a service

`lanli` is a workspace library beside `smuni`, `notci`, `pool` and `client`:
synchronous, holding nothing, fetching nothing. No server, no client, no HTTP
and no tokio in its `src/`; it takes X (bytes, a slice, words) and returns Y,
never a `b3`, never a fetch. It does not know kurji's doors, holds no token and
scopes nothing by owner — the visibility rule lives where the bytes are, and
kurji's views scope every answer to the asker's own token. What it carries: the
prompt contracts (`look`, `hear`, `judge`) and the embedding side, the reply
parsers and the refusal names, the cap→row resolution (`common::models::ask`),
the judgment keys, and the store's own tables and walks (`db/`).

**`models.*` is the switch.** Unset already means *no mind for this
capability*; it is the whole of the removability story — the `lanli` cargo
feature is gone with the router it gated.

What is left of the environment is plumbing, read through `Conf`
(`LANLI_<NAME>`, else `<NAME>`): `LISTING_CAP` for the prompt's member listing,
`NEAR_SCAN_CAP` for one `near` request's record budget (20 000 — the vector and
literal walks share it), `GROUP_GAP_SECS`/`SINGLE_GAP_SECS` for the chains,
`SETTLE_SECS` for arrivals. The **budgets and cadence are kurji's settings**
(`config/knobs.toml`'s "librarian" group: `kurji.looks_per_task`,
`kurji.judgments_per_task`, `kurji.hearings_per_task`, `kurji.derive_secs`), and
the per-call deadline is the loop's (`kurji::derive::pass::REQUEST_SECS`),
because a door's own failures are the door owner's business. A budget of zero
is the household's word whole: that job's box is never touched.

## Cost and scale — the honest table

The plausible corpus: 1 TB, 2M files, ~300k uniques after dedup. ~40 MB of
`facts` rows; ~150k looks/reads and 3–5k group descriptions, one at a time in
the background over days; near-dup clusters in the tens of thousands, folding
~a third of the looks away; meaning costs roughly half a GB per TB of matter —
derived, never replicated, rebuilt if lost. Day one is the floor; descriptions
arrive as they come. A second machine costs almost nothing, and the library
**ages well**: a model upgrade re-renders everything it ever judged — the one
property placement can never have.

## The seams — a ledger

| # | status | what, and the witness |
|---|---|---|
| 1 | superseded 2026-09-08 | lanli-shaped shelf directories never render; a `shelf: system` group is invisible to `label`/`event` facets but never to `kind`/`date` or search. `GET /left` retired at 4 |
| 2 | built 2026-09-08 | `describe_group` replaces the verdicts; `JUDGE_VERSION` bumped (old answers standing, since retired); the root-leave guard retired — `derive::pass::tests::a_system_shelf_covers_its_whole_subtree_with_nobody_asked` |
| 3 | built 2026-09-08 | `/kurji/correct`, `/kurji/resolve`, `DELETE /kurji/told/{id}`; the reader reused (`library_ends::read_sentence`); structure added additively — `told::a_told_row_missing_one_field_still_reads` |
| 4 | built 2026-09-08 | the inbox dies: no `/proposals*`, no receipts, no cards tool, no `lanli:file`; tavla's `review_filing` deleted; `docs/notifications.md` lost its librarian row |
| 5, 6 | superseded 2026-09-08 | the sorting table and the mount's verb matrix — kurji's view builder and mount contract own them |
| 7 | built 2026-09-08 | the settle line: `GET /kurji/arrivals` answers every arrival the asker owns any of, most recent day first, `{id, when, source, files, dated, reading, settled}` — `arrivals::tests::a_never_ending_ingest_gets_one_row_per_day_it_actually_carried_something` |
| 8 | built 2026-09-08; loan direct 2026-09-25 | the Hamming rung (`clusters::HAMMING_BITS`, keyed per owner) joins the stem/cosine ladder in one union-find over kurji's `phash`; a cluster folds to one timeline row while every member keeps its `kind/…`, `dups/<cluster>/` and `/kurji/about?b3=` — `db::tests::a_chained_cut_lends_no_further_than_its_own_budget` |
| 9 | built 2026-09-08 | tavla's tools (`find_photos`, `about.rs`, `views.rs`) are plain GETs with the asker's own cookie, never tavla's identity — `tools::about::tests::a_second_member_sees_nothing_of_the_firsts` |
| 10 | built 2026-09-09 | tier 3 wakes (`docs/smuni.md` seam 4): the loop embeds on its own, on every box, no door and no budget; the byte lease answers to kurji alone — `the_built_in_model_needs_no_door` |
| 11 | built 2026-09-09 | `smuni::rules::DateSource` gained `Told`: precedence **told > EXIF > name > mtime**, `R_TOLD_DATE` |
| 12 | open | people, pull-only: the sidecar and `faces` on kurji (ask #6), the cluster pass, `by-person/`, naming by rename or field |

Asks on other services: **kurji #3/#5/#7** landed (the converter's absolute
output path; `phash` on the probe, a 64-bit dHash gated by `phash_read`; tree
moves carrying the mover, scoped to household names that already own a record);
**kurji #4** withdrawn; **kurji #6** the face sidecar, `faces` versioned by
`FACE_MODEL`, the chip read in process; **dacru #1** landed (the ingest run id, the
arrival's spine), **dacru #2–#4** the verb matrix, `.librarian`/status files,
`user.talebox.*` xattrs; **web #1/#2** dropping a folder walks it
(`webkitGetAsEntry`), the approximate band's visual language; **tavla #1**
`search`, `about`, `views` as tools behind claims, the asker's token.

Validation stays cheap: grouping, the describe mapping, correction parsing and
the told table are pure and unit-testable in-crate; the door is gated by
`slepau/talebox/tests/it/` against a real kurji.

## The bench (open)

**Status: open — designed 2026-09-09, not built.** Its plan — Track C of
`builder_bench_2026-09-09.md` — is gone; this section absorbed §3 when the plan
was deleted, and its ledger numbers (4.4–4.7, 4.9) are kept here, so a citation
to them still resolves.

**Why it exists.** Coverage is not the problem: `derive::pass` drives the real
`pass_once` against a full in-process fake box, `derive::sweep` drives
`sweep_once` against a fake store, smuni adds its goldens. The problem is **tuning**:
`near.rs` carries the crate's only labelled fixture corpus and is the only place
a threshold is defensible. `UP_DECAY`, `LABEL_CONFIDENCE`, `REJUDGE_GROWTH`,
`HAMMING_BITS`, the six search weights, the group gaps, `PURITY_TEMP` and every
budget are asserted *as mechanism*, never measured *as quality*; nothing says
"these six files should group" or "this judgment should not fire". And no lane
runs it at all.

**Two layers, and where they sit.** The loop is kurji's task, so the bench
would be too: Layer 1 `#[cfg(test)]` inside `slepau/kurji/src/derive/` — forced
by privacy (`pass_once`, `sweep_once`, `walk_tree`) — so `cargo test -p kurji`
stays the one command. Layer 2 a `test kurji` lane running it `--nocapture`,
`--test-threads 1` (the knobs are process-global).

**Three seams it needs first**, each landing alone: `pub(crate)` on the sweep's
private surface; **an injectable clock** (lift `vreji::pulse::Clock`, an
`Arc<AtomicU64>` offset over the wall, into `common::utils` and thread it
through `PassEnv` — `get_secs()` is bare `SystemTime::now()` and test-paused
time moves `sleep_until`, not it, so ~40 % of the cells — TTLs, backoff, the
churn rollover, multi-day arrivals — can only be approximated); and **a `Tuning`
struct** for the tuning constants, defaulting to today's env resolution.

**The fixture is owed:** a corpus of `FactsRow`s plus a tree keyed by directory
id, `include_str!`'d. ~120 records, each slice aimed at a decision: a phone camera roll with
bursts (`HAMMING_BITS`, the look-budget saving, folding); a WhatsApp dump
(`R_WHATSAPP`, `NAME_DATE_*`, chain grouping); screenshots in two shapes (an
**expected-red** cell for the known `rules.rs::screenshot` miss);
`Documents/Finances` invoices (`NEAR_DUP_COSINE`, `NEAR_LIKE`); a Go checkout
(`shelf: system` over a subtree); `resume_final_v{0..13}` (the stem rung); three
drops (`Provenance::Drop` nesting, `SINGLE_GAP_SECS`, `LISTING_CAP`);
`.receipts/*` and an ordinary dot-folder (the gate, both directions); a live
build's output (`settled()`). `labels.json` is the ground truth — `groups`,
`dups`, **`not_dups`**, `placards`, `judged`, **`not_judged`**, `search`,
`near`, `arrivals`; the negative sets are the point. Its author should be fresh,
writing what *should* happen from this document and the promises (`AGENTS.md`'s
blind rule).

**The model never rings out.** A `CannedModel` keyed on what a prompt is *about*
answers what `labels.json` says a competent model would, with `clean` /
`low_confidence` / `malformed` / `silent` modes. **The runner is a fixpoint, not
a timer:** `Bench { db, env, kurji, model, clock, dir }` with `load`, `sweep`,
`settle(max)` (loops until `changed == 0 && !moved` and every counter is zero)
and `advance(secs)` — and **the round count is itself an assertion**: "this
corpus settles in four sweeps and a fifth spends nothing".

**Behaviour cells** (red = a bug): the `.receipts` gate both ways; a hash at two
paths takes the smaller one; a directory over one page walks whole; a phone's
day of one-file drops is one group; the look queue order is told →
gallery → biggest; the corpus quiesces in four sweeps; dropping the derived
tables and re-materializing rebuilds identical shelves. One cell is
**expected-red on purpose**: the screenshot slice. **The quality report** prints
always and asserts at floors, following `near.rs`: grouping and near-dup
precision/recall with the fold margins, placards by shelf and label, judgments
fired/wanted and calls/hits/refusals, search MRR and recall@10, rounds and
milliseconds to settle — plus a `#[ignore]`d knob sweep.

**Speed and the docs it owes.** Target ≤ 5 s; scratch dirs under
`std::env::temp_dir()`, not `.tmp/`, which holds a live dacru mount. Owed: a
`docs/testing.md` layer row (4.9), a `commands` entry, and the bench doc
recording the fixture format, the metric definitions and the current numbers as
a committed baseline.

**What is still open around it (checked 2026-09-16).**

- **4.4 — `walk_tree` has no unit coverage**: `fake_kurji` answers `{"entries":
  [], "more": false}` for every id, and four silent failure modes live there —
  `.receipts` darkening, smallest-path-wins spot selection (the shown name, the
  labels a rule sees, the mtime `settled()` gates on), pagination, and the
  `subdirs`/`total_files` accounting that feeds the placard prompt.
  `fetch_facts` has the same paging blind spot.
- **4.5 — the look and hear queue orders are unasserted.** The look's encodes a
  sort told → kept → pixels → created → hash (the hear's the same without
  pixels); only "budget
  respected / never twice" is asserted, so a flipped `kept` would send the attic
  to the front of a budgeted queue forever.
- **4.6 — `sweep_service`'s save condition is gone.** Every write commits through
  redb before the call returns, so a pass that spent real model tokens has
  nothing to lose on SIGKILL. Also untested there: `DEBOUNCE` coalescing,
  `RETRY` vs `period()`, the five `log_node` meters, `watch_service`, and the
  nudge path joined end to end.
- **4.7 — dead and vestigial things.** `FILTER_KINDS` is now the one table a kind
  is keyed off. What stands: five files cite a `CONTRACT-views.md` / "the phase 7
  brief" that are not in the tree.
- **4.9 — no way to run the loop from a script.** `docs/testing.md`'s layer
  table has no derive row and `commands` has no lane; the loop is the only
  substantial job that cannot be exercised from a script.

## Open questions — parked, not lost

- **N1 — the two sides still disagree about a date, in the day alone.** Both
  crates share `name_date_plausible` (1990-01-01 ..< 2050-01-01) and the name
  rung, but kurji's `db/probe.rs` `civil_secs` still takes day 31 in any month,
  so `2019-02-31.jpg` is undated by smuni and dated 2019-03-03 by kurji. Also
  open: kurji keeps the time of day from a name (`20190712_183000.mp4`) and
  reads the leaf only, while lanli reads a dated parent directory and drops the
  time — merging them means a three-state date source.
- **A file name claiming a pre-1990 date — open.** The shared window's floor is
  kurji's old guess about scanned photographs; a household whose scans are named
  by the date on the back of the print is refused by both crates. One constant
  and a product call, not a bug.
- **`search/` as a directory — a seam, a named bonus.** `kurji/search/` resolves
  and never lists, materializing a transient view per readdir; ships when its
  costs (query-as-dirname encoding, readdir latency) are paid.
- **`mv` shelf → `tree/` — a named refusal, permanently.** The mount refuses
  the verb with a sentence; it re-opens the views/placement boundary the whole
  design exists to hold.
- **A content-only vector for the fold rung — post-1.0, named.** The recipe
  carries the name and the folder, so it is a weaker duplicate detector: a photo
  exported under a new name into a new folder scores 0.559 and renamed notes
  0.794, against a fold threshold of 0.88. Worth a measurement on an actual
  library before a second table exists. **Contact sheets for the look** are the
  same post-1.0 family, cheaper now that the Hamming cluster is the natural
  unit.
- **A golden set — post-1.0, named.** A frozen corpus with expected
  *descriptions* is the only honest way to know a `JUDGE_VERSION` bump improved
  anything; it needs a real model and real money per run, and 1.0 must not gate
  on model quality.
- **Quiet hours — post-1.0.** `kurji.judgments_per_task` caps count, not when.
  Watch
  discipline took the case that mattered: nothing is spent on a file still being
  written.
- **Nudge from observation — a named refusal, for now.** Implicit nudging from
  vreji accesses would spend the look budget on whatever a crawler touched.
- **Cross-node fanout — post-1.0.** The wire's chapter.
- **Three still-open notes.** Profile notes cap at five *across* owners, so a
  talkative co-owner can crowd everyone else out of a judgment brief, and a
  profile note never trips `wants_rejudge`. A multi-sweep upload whose group
  keeps growing sinks toward the back of the meaning queues until midnight UTC.
  And `SETTLE_SECS >= GROUP_GAP_SECS` holds by constants alone — an env override
  silently breaks arrivals' promise that a settled row never regains a member,
  which a boot `warn!` would catch.
- **The screenshot rule is still name-shaped — open.** `rules.rs::screenshot`
  matches a name prefix or a `Screenshots` ancestor and nothing about the bytes.
  Candidate signals, cheapest first: a name that is *only* a timestamp; a
  `screens`/`captures` ancestor, case-folded; dimensions matching a known screen
  size; kurji's probe metadata. The bench keeps an expected-red cell for it.
- **Composing off the guard — a measured refusal (P12, 2026-09-10).** The
  streaming half landed (`stale_recipes` composes, marks and drops each non-stale
  text as it goes, removing the 300–450 MB spike); "hash outside the guard" did
  not: a consistent snapshot needs all seven datasets `recipes()` reads, two
  mutated in place on the hot path, and the numbers say the walk is not worth it
  — the hold is **58 ms of read guard**, once per pass, and doors keep answering
  through a read guard; one contended `Arc::make_mut` is 36 ms, 63 % of what it
  saves, and `absorb_sweep` holds the write guard longer than 58 ms every sweep.
  The alternative, if revisited, is chunked reads under repeated guards.

Retired, not parked: `_proposed/` staging dirs in the mount — the facet verbs are
that idea done right (the `mv` *is* the answer).
