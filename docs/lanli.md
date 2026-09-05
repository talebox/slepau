# lanli — the librarian

> **Status: built, L0 through L5, plus the look** — `slepau/lanli/src/
> {rules,sweep,clusters,vectors,tier2,tier4,proposals,look,told,search}.rs`,
> the facet and nudge doors in `socket.rs`, the proposals, told and search
> doors in `ends.rs`; port 4009, `node = true`, front-routed
> (`config/routes.toml`). Gated by
> `slepau/talebox/tests/it/{lanli,filing,mount_facets}.rs`. Kept as the
> record of why.

*This document records the design settled in the 2026-08-29 brainstorm.*
The anchor plan (`docs/anchor.md`) ends with a corpus that is safe,
deduped and mounted — and still a mess. lanli is the funnel's owner:
the service that makes the attic *feel* organized, tiers 0–3 on
household hardware, zero landlord. Parents: `docs/anchor.md` (the
funnel, the facet views, M4/M5), `docs/talebox_plan.md` §lanli (the
identity: derivable annotations, never writes other services' DBs,
relaxed pool policy, the wire's first fanout customer). Companion:
`docs/dacru.md` (the mount that renders lanli's output as folders).

The founding division of labor, stated once and enforced everywhere:

> **media states facts about bytes; lanli derives meaning from facts.**

media already probes MIME, dimensions, codecs and EXIF for its records
(`db/probe.rs`, `db/extract.rs`) — it holds the bytes, so it reads the
bytes. lanli never holds a byte. It reads the facts through views,
derives kinds, dates, labels, clusters and judgments, and serves them
back as queryable annotations. Anything lanli knows is recomputable at
inference cost — which is exactly its pool profile, and why losing its
disk is an inconvenience, never a loss.

## What lanli is not — the refusals, up front

- **Never a byte-mover.** No blob downloads, no uploads, no proxying
  bytes to facet consumers. Leaves carry a media id; the consumer
  fetches from media like everyone else.
- **Never writes another service's DB.** Not media's tree, not chunk's
  values — not even on an accepted proposal (the acceptance mechanics
  below keep this true).
- **Proposals, never actions.** Tiers 2–4 emit *proposed* moves; a
  human accepts; the undo window catches mistakes. lanli has no verb
  that changes what anyone else stores.
- **Never deletes, demotes or judges bytes out of existence.**
  "Garbage" is at most a label; byte operations belong to media's GC
  and to humans.
- **Not the inference gateway.** tavla earns its keep with the
  gateway and tools; lanli sends its own requests to a configured URL
  (the plan's words: a config-level choice, watched). It borrows
  tavla's *pattern*, not tavla's process.
- **Not the search box.** It answers `GET /search` over what it knows
  in words (the section below) — plain ranking over facts, captions
  and told text, scoped to the asker; the embedding-backed,
  cross-service search stays the front door's story.

A useful corollary: **a lanli with no model configured is still
useful.** Tiers 0–1 and the name-stem clusters are deterministic;
`by-date/` and `by-kind/` work on a box that has never loaded a model.
The semantic tiers are additive, never load-bearing.

## The datasets — hash first, id second

The anchor's rule is the schema: **every judgment is cached by content
hash.** Full blake3, the same address the blob store uses — because
dedup already matched the second machine's files to content the first
machine judged, and a hash-keyed cache makes every judgment transfer
across machines, hosts trees and renames for free. Node-prefixed
resource ids (the plan's phrasing) are the *second* key, reserved for
the day lanli annotates things that have no stable content — chunks,
conversations. v1 is about the attic, and the attic is
content-addressed, so v1 is hash-first with the id column present and
empty.

Five tables:

```
facts:      BlobHash → { kind, date (+ source: exif|name|mtime),
                         labels: [screenshot, camera, whatsapp, …],
                         name, entry, media, size, cluster }
judgments:  InputHash → { model, output (JSON: label, confidence, reason),
                          tokens, when }
vectors:    per model: flat f16 file, mmap'd; BlobHash → offset beside it
proposals:  ProposalId → { subjects: [entry], to: "tree/…", confidence,
                           evidence: InputHash, state: open|accepted|dismissed,
                           by, when }
told:       ToldId → { b3s: [BlobHash], text, by, when }   — a person's words
```

- **`facts`** — the deterministic tier's output, one row per unique
  content. `name`/`entry`/`media` are denormalized from media's tree
  at derivation time (a hash has many names across hosts; lanli picks
  one for display and heals it on the next ping) so facet rendering
  never has to walk media's tree live.
- **`judgments`** — the model-output cache. `InputHash` is the blake3
  of the exact canonical input sent (a directory listing, later a file
  excerpt) — same input, same judgment, zero tokens, on any machine.
  Small (thousands of rows) and the only table whose loss costs real
  recompute, so it is the one that most earns its persistence.
- **`vectors`** — never in the savefile. A flat file per model,
  append-only, mmap'd for scan; the offset map rides the savefile.
- **`proposals`** — the M5 seam's state, below.
- **`told`** — what people said, in their words; the one table nothing
  can re-derive ("The look, told facts and search", below).

**Persistence: the savefile pattern carries v1, with the numbers
stated.** The anchor's lesson was "2M records need journal-shaped
persistence" — but lanli's row count tracks *unique judged content*,
not files: on the plausible 1TB / 2M-file corpus, tier 0 leaves ~300k
uniques that matter, so `facts` is ~300k rows × ~120 B ≈ 40 MB of
savefile, settling in well under a second, with low churn after the
first sweep (only new content writes rows). That is inside the pattern
every other slepau uses, and unlike media, lanli's data is derived —
a lost savefile is a re-sweep, not a lost photo. Escape hatch, named:
if `facts` crosses ~1M rows or the settle crosses ~2 s, lanli moves to
redb behind the same API — the crate and the shape are already in-tree
(media M0b), so the move is mechanical, not research.

## Tiers 0–1 — the deterministic librarian

Tier 0 is already done by the time lanli hears about anything: dedup
and the reproducible-skip happened at ingest, receipted, and lanli
only ever sees what media anchored. Tier 1 is lanli's v1 core.

**Where the facts come from — the two options, costed.** For the
photo/video bulk, "organized" means EXIF dates — and media's kept tier
deliberately never ticks, so attic records today have no probe and no
EXIF. Someone has to read those headers once:

| option | cost | verdict |
|---|---|---|
| media grows a **probe-only pass** for `kept` | one more `TaskCriteria` on machinery that exists; header reads (~64 KB) local to the box that holds the bytes, no network; ~150k photos ≈ minutes-to-an-hour of background IO, once | **picked** |
| lanli pulls blobs and extracts itself | the same IO plus an HTTP round trip per file, plus a second extractor stack (exif, probing) drifting against media's forever, plus lanli becoming a byte-mover | refused |

The probe-only pass is *not* the pre-warm avalanche the tiers exist to
prevent: no thumbnails, no transcodes, no versions — it fills `probe`
and `exif` on the record and stops. Facts about bytes are media's
record data; lanli reads them through views like any client.

**The rule list** — named and testable, dacru's ingest `RULES` being
the precedent (a `const` table, unit-tested, order-independent):

| rule | matches | yields |
|---|---|---|
| `kind` | media's probe/MIME → image, video, audio, document, text, archive, code | `kind` fact |
| `exif-date` | EXIF DateTimeOriginal | `date`, source `exif` |
| `name-date` | `2019-07-04`, `20190704_123456`, `IMG-20190704-WA0001`, `PXL_20210613_…` | `date`, source `name` |
| `camera` | `IMG_1234`, `DSC…`, `PXL_…`, a `DCIM/` or `Camera/` ancestor | label `camera` |
| `whatsapp` | `IMG-…-WA0001`, `WhatsApp Images/` ancestor | label `whatsapp` |
| `screenshot` | `Screenshot*`, `Screen Shot…`, `Screenshots/` ancestor | label `screenshot` |
| `download` | `Downloads/` ancestor + installer/archive extensions | label `download` |
| `dir-signal` | the parent chain's names, verbatim | kept as evidence for tier 2, not a fact |

Date precedence, fixed: **EXIF > name > mtime** — copies and ingests
reset mtime, so it is the fallback of last resort and the `source`
field says so, which is what lets a UI render "date approximate"
honestly.

## Facets — organization renders as directories

The anchor's doctrine sentence is the contract: *organization renders
as directories without ever being directories.* Facets are derived,
read-only, regenerable views over `facts` — never rows in media's
tree, never a write into anyone's dataset.

**Who renders what:** lanli owns the facet *index* and serves facet
*views*; consumers render them as UI. dacru's media room grows a facet
subtree (`by-date/`, `by-kind/`, later `by-topic/`) whose `readdir` is
a lanli view request; the attic's web door (anchor M2b) renders the
same views as a browser page. The discipline rule is inherited from
dacru verbatim: **lanli only serves views any app could render** — a
consumer missing a field means the view gets richer, never a
consumer-special endpoint.

The view shape, over lanli's socket (`/lanli/stream`, standard
`common::socket` protocol):

```
facets                     → [ { facet: "date"|"kind"|…, count } ]
facets/date                → { dirs: [ { name: "2019", count } ] }
facets/date/2019/07        → { dirs: […],
                               files: [ { name, b3, media, size, mtime } ] }
facets/kind/image/…        → same shape
```

- **Leaves are contents, not entries.** One photo on three old
  laptops is one row in `by-date/2019/07/` — that is the payoff of
  hash-keying. Name clashes take the `_<quint>` suffix, dacru's
  convention, using `digest_to_quint` on the content hash (the u64
  short-hash's one honest job, again).
- **Bytes come from media.** The leaf's `media` id is the route —
  `/file/<id>`, thumbnails through M2b's on-demand machinery. lanli
  answers listings only, so a facet `readdir` is a range scan over a
  `(facet, key)` index in lanli's memory: milliseconds, no media
  round trip.
- **Regenerable, and proven so:** dropping lanli's savefile and
  re-sweeping must rebuild identical facets (L0's gate below).

## Tier 2 — directory-listing classification, designed

The funnel's tuning: the unit of intuition is the directory. One model
call labels a whole ambiguous subtree, and a few thousand calls cover
what two million files could not be individually judged for.

**The upstream is a configured URL,** exactly tavla's shape
(`upstream.url_small` in tavla's config — a smaller/faster household
model for auxiliary tasks): lanli carries its own
`[upstream] url_small` pointed, in the expected household, at the same
llama.cpp box tavla already uses. The plan already ruled on this:
inference is not a placement concern; tavla and lanli send requests to
a configured URL; pointing it at a cloud API is the landlord clause —
a per-household choice made with open eyes, watched, not architected.
Routing lanli's calls *through* tavla was considered and refused: it
makes tavla a broker for traffic it adds nothing to. The cost of the
refusal is honest too — budget metering lives in lanli (below), not
centrally.

**The prompt contract**, versioned as part of the input hash:

- **In:** the directory's relative path (under its host root), and a
  listing — child names, sizes, mtimes, subdirectory counts — sampled
  to a cap (~200 entries, deterministically: first N sorted). **Never
  file contents.**
- **Out:** strict JSON, `{ "verdict": "file"|"leave", "label"?: str,
  "confidence": 0..1, "reason": str }` — `file` places the dir at
  `label`, a proposed `tree/` path fragment ("home/apartment-2021");
  confidence gates whether the result becomes a proposal (high) or
  evidence for tier 4 (low); reason is what the inbox shows a human.
- **The librarian may say "leave it".** `leave` = this has no place in
  the tree — a project checkout, an app's own data, caches, build
  output, fixtures, tool internals — and `reason` says which. A leave
  is still a cached, named judgment (never re-asked while the version
  stands), never a proposal, and it covers the **whole subtree**: no
  tier asks about a dir or file beneath it, nothing beneath is
  proposed. `GET /left` lists them. A row with no verdict (before v3)
  reads as `file`.
- **Cached by `InputHash`** = blake3(prompt-version ‖ canonical
  listing text). Same dir content on the second machine → same
  listing → cache hit, zero tokens. A judgment is invalidated by its
  input changing, never by time.
- **A version bump keeps the old answer standing.** Each tier names
  its `PREVIOUS_VERSIONS` (tier 2 `v2, v1`; tier 4 likewise; the look
  `v1`). On a miss under the current version, the input is looked up
  under those; a hit is *standing*: it renders and proposes exactly
  as before, and the input goes to the **front** of that tier's
  budget (after the nudge), so the fresh answer replaces it first.
  `status.last_pass.standing` counts what is currently borrowed.
- **Budgeted:** a per-sweep call cap in config, spent lowest-hanging
  first (largest unjudged subtrees first), metered through vreji so
  the honesty widget can show "librarian: 3,120 calls this month, all
  local."
- **Tier 4 asks only what a person keeps, and only where it sits.**
  `document`, `text`, `image`, `video`, `audio` are filing questions
  (of those, only `text` rides the prompt — the rest are "not text");
  `code`, `archive`, `other` are refused as "not something a person
  files"; a file with no `hosts/` spot at all (a gallery paste) is
  "nowhere to reason from". All cached, named, final; the model is
  never asked to invent a home.

## Tier 3 — clusters and vectors

Near-dup arrives as a ladder, cheapest rung first:

1. **Exact dup — already solved.** Same hash, one `facts` row. Dedup
   did this at ingest; lanli inherits it by keying on content.
2. **Name-stem clustering — free, deterministic (v1.1).** Normalize
   the stem (strip `_final`, `_v2`, `(1)`, `copy`, case), group
   within kind. This alone catches `resume_final_v2.docx` × 14 when
   the fourteen are literal renames — no model, no vectors.
3. **Embedding near-dup (L4).** Same document re-exported, re-saved,
   OCR'd — different bytes, same meaning. Needs vectors.

**The embedding stack — the lean, with the decision parked properly.**
The constraint that decides everything: nothing ONNX-shaped links into
the talebox binary — the one-node release must stay small and
cross-compile to ARM. So embeddings are always *out of process*, two
candidate shapes:

- **Text: the upstream endpoint, probably free.** llama.cpp serves
  `/v1/embeddings` with a GGUF embedding model; the household that
  runs a model for tavla can serve vectors from the same box with
  zero new binaries on the node. This is the lean for text.
- **Image (CLIP-family): a sidecar probed from `PATH`,** exactly
  media's converter pattern — `lanli-embed` present unlocks image
  vectors, absent means the capability is off and nothing errors. A
  fastembed/ort-based sidecar is the plausible build; final model
  pick (CLIP ViT-B/32 vs SigLIP) is **parked to L4 with its
  criterion**: whatever a household CPU embeds ≥10 images/s with,
  under ~500 MB of weights.

Scale: MiniLM-class text vectors are 384-d — f16 is 768 B each, so
~100k text-ish uniques ≈ 75 MB flat file; image vectors ~1 KB each,
~150 MB when they land. Clustering at these counts is brute-force
scans, not a vector DB — 300k × 384-d dot products is a coffee-break
batch job on household hardware, and "one embedding space, computed
once, hash-cached" already has its second customer named in the
anchor's seam census: tavla retrieval.

## The look, told facts and search

Three powers on top of the tiers, all built and gated
(`slepau/lanli/src/{look,told,search}.rs`, the doors in `ends.rs`,
`slepau/talebox/tests/it/lanli.rs`): the librarian **looks** at photos,
**remembers** what people tell it, and **answers** searches in a
person's own words.

**The look.** Every image content is shown once to the household's
small multimodal model (`UPSTREAM_SMALL_URL`, the same box tier 2
dials) — as the JPEG thumb media renders for it, never the original:

```
GET {media}/librarian/thumb/{b3}?max=800   → image/jpeg (a tiny source: its own image/png)
    service token, like the byte lease; 415 not a picture, 404 unknown
```

The thumb rides the chat request as a `data:image/jpeg;base64,…` (or
`data:image/png`) content part. **JPEG or PNG, never WebP:** the
llama.cpp image loader can't decode WebP and hallucinates silently
(verified) — media's door renders JPEG by contract, hands a tiny source
back as the PNG it already is, and lanli refuses any other content type
rather than look through it.

Every model call is a **tool call**: the request carries one function
(`record_look`, `judge_directory`, `judge_file`) and `tool_choice:
required`, and the tier reads the call's arguments — typed by the box,
never fished out of prose. A box that answers in prose anyway is read
the old way, content as JSON. The prompt is versioned (`LOOK_VERSION`), the reply
strict JSON — `{caption, tags ≤8, people, text, when: YYYY|YYYYs,
kind: photo|screenshot|document|scan|art|other}` — one fence
tolerated, every loose field dropped rather than guessed, no caption a
named refusal. Cached under blake3(`LOOK_VERSION` ‖ b3): the input
*is* the picture, so one look is forever, on any machine. Refusals are
named: 415 and a thumb over 2 MB are final; a missing thumb (404), the
wrong type or a rambling reply cool off and are asked again. Budgeted
at `LOOK_BUDGET` looks per sweep (default 64) — curated before kept,
newest `created` first, the nudge ahead of all — metered to vreji as
`lanli_look` beside `lanli_tier2`, and shown in `status`
(`last_pass.look_*`). No `UPSTREAM_SMALL_URL`, zero looks, silently.

What the model saw rides `facts` — `caption`, `tags`, `seen_text`,
`people`, `when_guess`, `look_kind`, each skipped when empty — refilled
from the cache on every sweep's derive, so a dropped savefile and a
re-sweep rebuild them. The facet leaf carries `caption`. media's feed
grew two columns lanli reads too: `taken {ts, confidence:
exif|name|told}` (an EXIF- or person-confidence date counts as the
header's) and `tier: curated|kept` (the look's order).

**Told facts** — the fourth dataset, and the one thing here that is
**not regenerable**: what a person said about content, in their words.
Nobody can re-derive "grandma's lake trip" from bytes, so it rides the
savefile whole, sealed with the rest.

```
POST   /told         {b3s, text ≤2000}  → {id, b3s, text, by, when}
GET    /told?b3=<b3>                    → [rows]
DELETE /told/{id}                       → {id}   (the author only)
```

All three take the asker's own token and are scoped: you may only tell
about content you own — the rest of a request's hashes are dropped
quietly, none left is a 400; reads answer only what you own; a row
comes back only to whoever said it (403 otherwise, 404 when gone). Told
rows ride the facet leaf as `told: [{text, by, when}]`.

**Search** — plain, and honest about it:

```
GET /search?q=<words>&limit=50   → [{media, b3, name, caption, score}]
```

Your contents, ranked by case-insensitive word-prefix match over the
name, the caption, the tags, the readable text, what people told it and
the labels; every word must land somewhere; a hit in a told text or
the caption outranks a hit in the name — the name is what a machine
said, those are what the picture *is*. Empty `q` is a 400. Logged as
`lanli_search`. No embeddings yet: tier 3's vectors may join the
ranking later; the door's shape stays.

## The wire — how lanli hears

lanli is the wire's first fanout customer, and the plan's rule stands:
it consumes **the same resource pings apps do** — if that shape can't
carry its needs, the fix is the ping's shape, never a broker.

**v1, honestly:** on one box, the machinery already exists. lanli
holds a websocket to media's `/stream` as a client (its service
token), reacts to resource pings by re-requesting the affected views,
and runs a periodic full sweep besides. The self-healing shape is
copied from chunk's claims reconciler (`chunk/src/claims.rs`, the
registry's first customer): debounce a burst into one pass, retry on
failure, and let the periodic sweep catch anything a lagged
subscription dropped — correctness by construction, not by care. The
plan's "interim: view polling" is this sweep; the socket makes it
prompt, the sweep makes it honest. Cross-node fanout (annotating
content whose facts live on another box) waits for the wire's chapter
and changes nothing above — same pings, hop count 1, dataset-scoped
keys.

**The nudge door — on-demand jumps the queue.** The background sweep
runs at low priority; anything a human touches is judged next. The
door is a fire-and-forget socket message (no `id`, the protocol's
existing fire-and-forget shape):

```
nudge          value: { "path": "hosts/anna-old-laptop/Documents" }
               — or —  { "b3": "<hash>" }
```

Callers: the M2b browser on every directory open, dacru's facet room
on `readdir` of an unjudged dir. The nudge promotes the subtree to the
front of the judgment queue — rules immediately, a tier-2 call if the
dir is ambiguous and budget remains. The attic feels organized long
before the corpus is fully judged, because the parts someone looks at
are organized first.

## Proposals — the M5 seam, design only

The inbox contract, guarded by the anchor's sentence: an inbox item
must be *answerable*. A lanli proposal is exactly one decision:

> "These 214 files look like your 2021 apartment hunt — move to
> `tree/home/apartment-2021/`?" — accept / dismiss, with the evidence
> one tap away (the judgment's `reason`, the file list).

Mechanics, keeping every refusal above true:

- lanli serves `proposals/open` as a view; the chrome's inbox lists
  it beside chunk conflicts and auth approvals (the seam census
  already seats lanli there).
- **Only `file` verdicts propose** (`label ≥ FLOOR`; sure at `≥ SURE`);
  a standing answer from an older prompt proposes as a fresh one
  would. What sits nowhere or inside a left place never does.
- **The doors, scoped through owners** (`GET /proposals`, `/proposals/
  {id}`, `/left`; `/lanli/…` the same):

  ```
  GET /proposals        → [{ batch, why, count, sample: [row×5],
                             rows: [row×≤200], more, unsure: [row] }]
  row                   = { id, from, to, why, confidence,
                            name, kind, size, caption? }
  GET /proposals/{id}   → row + { rule, batch, state, media,
                            verdict, reason, confidence, model, standing,
                            listing: [name×≤40]  (tier-2 rows) }
  GET /left             → [{ what: "dir", path, name, reason, confidence,
                             count, when },
                           { what: "file", path, name, media, reason,
                             confidence, when }]   — newest judgment first
  ```

  A left dir is one unit: the topmost, its descendants folded into
  `count`; a `file` row is a tier-4 leave on its own. Nothing on
  `/left` is answerable — it is what the librarian would not touch.
- **Accept = the client acts, not lanli.** The inbox UI runs the
  `tree/` move against media *with the accepting user's token*, then
  marks the proposal accepted in lanli. lanli never writes media even
  when it wins — and provenance stays honest: vreji shows the human
  moved it, on which device, not "the librarian did something."
- Reject = state flip, nothing else. A dismissed proposal's judgment
  stays cached — re-proposing the same thing is a bug, not
  persistence.
- **Undo is the history window.** A wrongly-accepted proposal is a
  `tree/` op in media's op-log (anchor M0b), undone like any bad
  `mv`. The constraint is inherited, not restated: proposals ship
  only after the history window exists — accept without undo is a
  loaded gun in the inbox.
- tavla is the review surface for the ambiguous tail — "3k placed
  confidently; here are 200 I'm unsure about" — conversation for the
  residue, the inbox for the bulk.

**Batches — the librarian asks.** Twenty-seven polaroid scans dropped in
one minute — no EXIF, no date in the name — sit on the timeline's
undated shelf, and the look's "1990s" is a guess that must never land
there by itself. So the librarian treats them as ONE batch and asks ONE
question. A batch is one owner's image/video contents, all undated
(nothing better than mtime), whose `created` times chain with gaps of
≤ 15 minutes, at least 3 of them; its id is a quint of blake3(owner ‖
sorted hashes) — derived every sweep, never persisted, stable while the
membership holds. A content that gains a `taken` (told or otherwise)
leaves; a batch under 3 dissolves. Every `GET /proposals` group now says
its `kind` — `filing` for the moves above, `question` for a batch:

```
{ batch: "batch/<id>", kind: "question", question: "When was this?",
  count, when_guess?: "1990s", why: "27 scans came in together — lake,
  goose, sushi; most look like the 1990s.", rows: [row…],
  answer: { type: "date" } }
```

Rows carry `rule: "batch:undated"`, an empty `to` (nothing moves) and
the batch's one line as `why` (top tags, common era, ≤ 120 chars).
Answering is the accept door with an answer — `POST /proposals/accept
{batch, answer: {date: "YYYY" | "YYYY-MM" | "YYYY-MM-DD", text?}}` — a
batch REQUIRES a date (400 "Say when — a year is enough." otherwise; a
filing ignores it). The date becomes noon UTC of the day, the 1st of a
month or year, and the reply is the same contract as every accept —
lanli never calls media:

```
{ ids, count,
  ops:      [ { door: "taken", media, body: { taken: { ts } } } … ],
  undo_ops: [ { door: "taken", media, body: { taken: null } } … ],
  told: row | null }
```

The client runs each `taken` op as `PATCH {media}/media/{media}` with
`body` and its own token (media records the date at `told`
confidence); `undo_ops` puts them back. Filing accepts answer
`undo_ops: []` — their undo is media's journal seqs, as before. If
`text` rides the answer, lanli tells it about every member as the
asker (the told table, searchable from then on) and hands the row back
as `told`. A dismissed batch stays dismissed while its membership holds
— the ids hang off the batch's id, so the same batch never re-asks and a
changed one asks afresh. tavla's `review_filing` describes question
groups so the model asks the person, and its `accept` carries the
`answer` through, running the `taken` ops with the user's cookie.

## The shape — one short section

A standard slepau: axum, `ends.rs`/`db.rs`/`socket.rs`, savefile via
`common::init`, PASETO through the front door like everyone.
`config/routes.toml` grows:

```toml
[slepau.lanli]
port = 4009
stream = true
```

No pages in v1 — lanli's output surfaces in the media island (M2b),
dacru's facet room and the inbox; a librarian island can earn a page
later. Front-door routing lands when the first browser consumer does.

**Auth, interim and honest.** The plan's "broad read-only service
account" is chapter-2 machinery, but its skeleton exists today: a
service account is a user with caps (`auth/db/new.rs`), caps ride
`UserClaims` into every slepau, and auth's own source already names
`lanli:read` as the mechanism's next customer (beside the safety
screen's `status:read`). The interim is a down-payment on that
mechanism, not a detour: lanli runs as service account `lanli` holding
`lanli:read`; media checks the cap on its tree/meta views and serves
everything, read-only. Custody follows the plan: that token lives on
root-household nodes only.

**The scoping invariant, inherited from the anchor's strain test:**
the index is built with the read-everything account; **every query is
scoped at query time** to what the asker's own token can read. Facet
and search answers join hash → entries the asker owns before anything
leaves lanli. One household index, per-user visibility — anything
less is a side channel wearing a search box.

**The two media-side asks** (dacru's "chunk-side PR" being the
precedent for naming these):

1. the `lanli:read` cap check on media's tree/meta views (L0);
2. the probe-only pass for `kept` records (L1) — one `TaskCriteria`,
   headers only, no derivables.

## Cost and scale — the honest table

The plausible corpus from the anchor: 1 TB, 2M files, ~300k uniques
that matter after tier 0.

| thing | count | cost |
|---|---|---|
| `facts` rows | ~300k | ~40 MB savefile; settle < 1 s; churn ≈ new content only |
| first sweep (rules) | ~300k uniques | minutes — string rules over metadata already in memory |
| media's probe-only pass | ~150k photos/videos | header reads, local IO, once; minutes-to-an-hour background |
| tier-2 judgments | 3–5k ambiguous dirs | 3–5k small calls ≈ an evening on a household 7B, once, cached forever |
| text vectors | ~100k | ~75 MB flat file; overnight CPU batch to build, rebuildable |
| image vectors (L4, parked) | ~150k | ~150 MB when the sidecar lands |
| tier-4 residue | hundreds of files | budgeted, off by default — the landlord clause lives here |
| open proposals | hundreds | noise |

Meaning costs roughly half a GB per TB of matter — derived, never
replicated, rebuilt overnight if lost. The second machine costs almost
nothing: dedup already matched its files to judged content.

## Milestones — each pays alone

L0–L3 together are the anchor's **M4** (zero LLM tokens spent, most of
"organized" already true); L4 is tier 3; L5 is the anchor's **M5** and
inherits its dependency on the history window.

1. **L0 — the skeleton and the watcher.** Service on 4009, service
   account + the `lanli:read` cap check in media (ask #1), the
   socket-watcher + sweep, `kind` facts from what media already
   knows, `by-kind/` views. Gate: ingest a machine and `by-kind/`
   lists it; delete lanli's savefile and the re-sweep rebuilds
   identical facts from views alone — regenerability proven, not
   assumed.
2. **L1 — dates.** The probe-only pass (ask #2), the rule list,
   `by-date/`. Gate: a real ingested photo corpus dates ≥90% by
   EXIF/name (not mtime), and the rule table is unit-tested like
   dacru's `RULES`.
3. **L2 — the doors.** dacru's facet room and the M2b browser consume
   the views; the nudge door; nudged dirs judged next. Gate: a phone
   browses `by-date/2019/07/` and opens a file; opening an unjudged
   dir gets it judged ahead of the sweep.
4. **L3 — clusters, free.** Stem near-dup + kind/size grouping, a
   `clusters` view. Gate: a seeded `_final_v2` family of 14 is one
   cluster; vreji's meter still reads zero model calls.
5. **L4 — vectors.** Text embeddings via the upstream `/v1/embeddings`;
   the image-sidecar decision closes here (criterion recorded above);
   embedding near-dup; the space offered to search/tavla (the seam's
   second customer). Gate: a renamed re-export of the same document
   clusters with its original; a from-scratch vector rebuild is timed
   and written down.
6. **L5 — the semantic pass.** Tier-2 listing classification on the
   prompt contract, the judgment cache, proposals, the inbox, tavla
   review. Blocked, deliberately, on media's history window. Gate: a
   real messy dir yields proposals; accept moves files under the
   user's token and undo restores them; a second identical sweep
   spends zero tokens.

Validation stays cheap throughout: rules, facet scans, the input-hash
cache and the proposal state machine are pure and unit-testable
in-crate; the watcher's reconciler shape is already proven in chunk.
The fed lanes are not for this — lanli talks to one media like any
client, and nothing here touches placement.

## Open questions — parked, not lost

- **The image-embedding pick** — CLIP vs SigLIP vs skip-until-asked;
  decided at L4 by the recorded criterion (≥10 images/s on a
  household CPU, ≤500 MB weights, sidecar only).
- **OCR** — the plan names it as a lanli dataset; it is tier-4-shaped
  (per-file, contents, expensive) and waits for L5's budget
  machinery. The judgment cache's shape already fits it (input hash =
  content hash ‖ extractor version).
- **`by-topic/`'s vocabulary** — open label set from tier-2 outputs
  vs a curated household taxonomy. Lean open: labels are proposals,
  and humans correcting them *is* the taxonomy emerging. Revisit when
  L5's labels exist to argue about.
- **Nudge from observation** — should media accesses (mount opens,
  browser views) nudge implicitly via vreji events instead of callers
  calling the door? Lean explicit door first; observation is a
  second customer that can promote it later.
- **Facts for record-things** — annotating chunks/conversations (the
  resource-id key's purpose) waits until a facet or search customer
  actually asks for it; the column exists so the schema doesn't churn.
- **Cross-node fanout** — the wire's chapter; the ping shape is the
  contract and the plan already owns the rule (fix the ping, never a
  broker). Nothing in v1 pre-builds it.
- **Proposal staging in the mount** — the anchor parked `_proposed/`
  dirs humans `mv` to accept; if it lands there, lanli's proposal
  views are the source and the inbox rule (answerable, in place)
  still governs. Decide after L5 exists, same as the anchor said.
