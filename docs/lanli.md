# lanli — the librarian

> **Status: built as tiers, being reshaped into groups.** The code today
> is `slepau/lanli/src/{rules,sweep,clusters,vectors,tier2,tier4,
> proposals,look,told,search,about,when}.rs`; port 4009, `node = true`,
> front-routed (`config/routes.toml`); gated by
> `slepau/talebox/tests/it/{lanli,filing,mount_facets}.rs`. This document
> is the design settled on 2026-09-05, after two weeks of watching the
> tiered librarian work on a real library, then reviewed the same day
> (`split`, the dated shortcut, the `when` rule, standing judgments,
> hand moves as answers, trust, near-dups, tavla's tools, people). The
> seams at the end say what is built and what is next. The 2026-08-29
> design it replaces lives in git history. Companion: `docs/faces.md`.

The anchor plan (`docs/anchor.md`) ends with a corpus that is safe,
deduped and mounted — and still a mess. lanli is the funnel's owner:
the service that makes the library *feel* organized, on household
hardware, zero landlord. Parents: `docs/anchor.md` (the funnel, the
facet views), `docs/talebox_plan.md` §lanli (derivable annotations,
relaxed pool policy, the wire's first fanout customer). Companion:
`docs/dacru.md` (the mount that renders lanli's output as folders).

The founding division of labor, stated once and enforced everywhere:

> **media states facts about bytes; lanli derives meaning from facts.**

media probes MIME, dimensions, codecs and EXIF for its records — it
holds the bytes, so it reads the bytes. lanli never holds a byte. It
reads facts through views, gathers evidence, judges, and serves the
result back as annotations and cards. Anything lanli derives is
recomputable at inference cost; the one thing it holds that nobody can
re-derive is what people *told* it.

## What went wrong with tiers — the lesson this design comes from

The first librarian was a stack of tiers by kind of thing: a look per
image, a listing judgment per directory, embeddings, a content judgment
per text file, a "batch" question per pile of undated photos, each with
its own gates, prompt, cache key, budget and output shape. Every gate
was added to stop one bad answer from a small model: no icons in
batches, no code in tier 4, nothing without a spot on a host, three or
more, fifteen minutes apart. Watched on a real library, the gates did
the wrong work:

- A drop of 30 format-test files plus two unrelated hand drops became
  one "batch of 33 photos", because none carried a stamp and the clock
  chain allowed fifteen minutes between files.
- The look called all twenty of them `photo`, an Android icon and a
  black rectangle included. The classifier *was* the filter, and it did
  not discriminate, so the gate on it was a no-op.
- Documents dropped in the gallery were never judged (no host spot).
  Videos were never seen (images only). Raw camera files were never
  dated (a converter bug), so the *dated* things in the pile read as
  undated.
- The person answered the question with "random files :/". The note
  was kept; the question stood, because the answer had no date.
- The model never saw the one thing that sorts such a pile: the pile
  as a whole, thirty names and captions side by side.

The lesson: **gates on kinds are rules-in-code pretending to be
judgment.** The librarian needs few gates about what is *true* (who
owns it, where it came from, whether a person already answered) and one
good judgment with the whole context. That is the design below.

## What lanli is not — the refusals, up front

- **Never a byte-mover.** No blob downloads, no proxying bytes. Leaves
  and cards carry a media id; the consumer fetches from media.
- **Never invents a date.** A date the model guessed is a `when_guess`
  on a card, never a value written anywhere. Only a person's word, EXIF,
  or a name dates a thing — and a receipt that files by date reads
  `facts.taken` alone, never the judgment. A model *will* read
  `IMG_2019.jpg` as 2019; that is a question, not a fact.
- **Never deletes, demotes or judges bytes out of existence.** `leave`
  and `tuck` are labels; byte operations belong to media's GC and to
  humans.
- **Never hides.** Leave means unfiled, never unseen: everything the
  librarian looked at stays searchable, whatever it decided.
- **Not the inference gateway.** lanli sends its own requests to
  configured URLs (the landlord clause: a per-household choice, watched
  through the vreji meter). It borrows tavla's pattern, not its process.
- **Writes exactly what a card says, and receipts it.** The first
  design said "proposals, never actions". Decided 2026-09-05: the
  librarian may *do* what is deterministic and undoable — file dated
  photos by their date — and tell you, with undo one tap away. It never
  does anything a person would need to be asked about. The write is a
  named, scoped cap (`lanli:file`) covering the ops a card lists,
  nothing else, and vreji records it as the librarian's own hand.

A corollary that still holds: **a lanli with no model configured is
still useful.** Facts, facets and stem clusters are deterministic;
`by-date/` and `by-kind/` work on a box that never loaded a model.

## The five layers

Tiers are gone as a concept. There are five layers, each with one
shape:

```
groups    what arrived together        — the unit of judgment
evidence  what is known about a file   — gathered, cached, never judged
judgment  one prompt, one tool         — per group, on the big model
cards     what a person sees           — a question or a receipt
memory    told, answers, search        — the floor nothing falls through
```

### 1. Groups — the unit of judgment

Every content belongs to one group by **provenance**, and a group is
the thing the librarian thinks about. Four provenances:

| provenance | key | how it is known |
|---|---|---|
| a drop | `drop_<ts>_<rand>` | the web mints one per `post_many` and stamps every file (`X-Batch`); media keeps it as `arrival {how: drop, batch}` |
| an ingested directory | `hosts/<machine>/<path>` | dacru's ingest, the spot's parent |
| a clock chain | `chain/<owner>/<first created>` | records that predate the stamp: one owner's drops whose `created` sit within `GROUP_GAP_SECS` (about a minute — a drop lands in seconds); and, stamped, one owner's one-file drops within `SINGLE_GAP_SECS` (hours — a phone's auto-upload, one file every few minutes, is one group a day, not a big call each) |
| a single | `one/<b3>` | a file with no company |

Rules about groups, and nothing else:

- **No minimum size, no kind filter.** One dropped document is a group
  of one. A drop of ten text files is a group. A drop of videos is a
  group. The judgment decides what it is looking at; the grouping does
  not pre-decide.
- **Groups nest.** An ingested directory's children are its member
  groups; a judgment on the parent is context for the child. A drop is
  a directory without a path; an ingest is a tree of them. One code
  path serves both doors.
- **Identity is the provenance key**, derived every sweep, never
  persisted; a chain's key is its first member's arrival, so a late
  member joins without re-keying it. Answers, dismissals and receipts
  hang off the identity and survive re-derivation. A group's owners are
  its members' owners, united: a shared machine or an event two people
  dropped is one group, asked once, answerable by any of them.
- **Dated members need no judgment.** A member whose `taken` stands on
  EXIF, a name or a person's word is filed by date deterministically
  (the corollary above: `by-date/` never needed a model). The judgment
  is for what is left: undated, or unplaced. A drop of 500 phone photos
  with EXIF costs zero calls.
- **An ingest run** is stamped (`ingest_<ts>_<rand>` on `X-Batch`, one
  per `dacru ingest`, `adopt` or `watch` cycle — dacru ask #1, landed),
  but the directory stays the unit: an ingest is folders by definition,
  and the run id is there for the day a night's ingest is the better
  one.

### 2. Evidence — gathered, not judged

Per content, cached by content hash and version, invalidated by its
input changing, never by time:

| evidence | from | cost |
|---|---|---|
| facts | media's views: name, type, size, pixels, duration, EXIF `taken` + camera, spots, arrival, tier, `phash`, `faces` | free |
| rules | `rules.rs`: kind, name-date, camera/whatsapp/screenshot/download labels, stem cluster, near-dup cluster (from `phash`) | free |
| a look | the small multimodal model, shown media's JPEG thumb: caption, tags ≤8, people, seen text, when-guess, kind | one small call, once |
| a read | the small model, shown the head of a text or a PDF's first page: what it is in a line, seen text | one small call, once |
| a listen | a transcriber (whisper.cpp's server, or an OpenAI-shaped door), sent the first minute of an audio file or a video's soundtrack as media's 16 kHz mono WAV: the words, verbatim (`heard`) | one transcriber call, once |
| tags | an audio file's own title, artist and album, read by media's probe (`tagged`) | free |
| told | what people said about it, verbatim (`told.rs`) | a person's time |
| answers | what the person decided on the group(s) it sat in: accepted, dismissed, undone, answered | remembered |

The look, the read and the listen are the **only per-file model
cost**. What they see and hear:

- images, as the JPEG or PNG thumb media renders (`GET
  {media}/librarian/thumb/{b3}?max=800`; never WebP — the llama.cpp
  loader can't decode it and hallucinates silently, verified);
- videos, as media's poster (the `ss=1` frame, never the black frame
  0) — the thumb door already serves it;
- PDFs and documents, as the first page media renders;
- text, as its head through the byte lease (`BLOB_MAX`);
- sound — an audio file, a video's soundtrack — as the first minute
  media renders (`GET {media}/librarian/hear/{b3}?secs=60`, 16 kHz
  mono WAV, what every transcriber takes bare). A song comes back as
  its lyrics, a hearing as its opening lines; a minute with no words is
  a named refusal, never a made-up line. This is the one evidence that
  tells three tracks with strange names apart before anyone plays them.

**Priority, by cheap signals.** The budget per sweep is finite and a
library is not, so the queue is ordered by what is likely to matter:
the nudge first, then anything a person touched or told about, then
by pixel size, camera make, `IMG_`/`DSC_`/`PXL_` names, curated before
kept, newest first. Icons and progress bars go last, and eventually.
The order is a heuristic for *when*; nothing is ever excluded from
being looked at.

**Near-dups are one row.** A perceptual hash is a fact about bytes,
so media computes it at probe time (`phash`, a 64-bit dHash on the
display-space raster; media ask #5) and lanli clusters on it
deterministically: Hamming distance ≤ `NEAR_DUP_BITS` (about 6) within
one owner's records. A burst of twelve near-identical shots is one
look (the cluster's sharpest member, by size then pixels), one line in
the listing (`IMG_4410.jpg ×12 similar`), and one row in `by-date/`
with the rest folded under it. This is the cheap half of parked tier
3 and needs no model at all.

The evidence rides `facts` (`caption`, `tags`, `seen_text`, `people`,
`when_guess`, `look_kind`, `heard`, `tagged`, `near`, each skipped when
empty), refilled from the cache on every derive, so a dropped savefile
and a re-sweep rebuild them.

### 3. Judgment — one prompt, one tool, per group

The big model (`UPSTREAM_URL`, tarak in the expected household) judges
**groups**; groups are few where files are many. One request per
group, one tool call back, cached under blake3(`JUDGE_VERSION` ‖
canonical input), standing across version bumps exactly as before
(`PREVIOUS_VERSIONS`; a standing answer renders and proposes as it did
and goes to the front of the budget).

**In** — the group's summary, canonical text, sampled deterministically
to `LISTING_CAP`:

```
group:     drop 2026-08-28 12:05 (30 files)      | hosts/laptop/old/tmp (7 files, 2 dirs)
owner:     rubend
parent:    leave — "a project checkout" (for a nested directory)
told:      "random files :/" (rubend, 2026-09-05)
answers:   sibling old/tmp2 → leave (dismissed 2026-09-01)
members:   name  type  size  taken  camera  people  kind  caption / read
           png_1_keyboard.png  image/png  48K  -  -  0  photo  a gray keyboard…
           cr2_1_IMG_8930.CR2  image/x-canon-cr2  22M  2019-07-04 (exif)  Canon  -  -  -
           …
```

**Out** — the one tool, `judge_group`, `tool_choice: required`, read
from the call's arguments (a box that answers in prose is read as JSON
content, as before):

```
what:        one sentence — "a format test corpus", "polaroid scans of one trip"
verdict:     file | ask | leave | tuck | split
label:       where, when verdict is file — a tree/ path fragment ("home/apartment-2021")
when_guess:  YYYY | YYYYs, from the evidence — prefills the question, is never applied
question:    the one thing to ask a person, with a hint for the field:
             { text, answer: date | name | label | yes_no }
parts:       when verdict is split — this is several things: [{ names, what,
             verdict, label?, when_guess?, question? }], each a group of its own
flags:       members that don't fit the verdict: [{ name, why }]
confidence, reason
```

The verdicts:

- **file** — this belongs in the tree at `label` (or, for dated
  photos, by their date). Deterministic and undoable → done and
  receipted; anything else → a card to accept.
- **ask** — the librarian can't place it without a person: an undated
  batch of scans, a pile of documents with no obvious home. The card
  carries `question`.
- **leave** — no place in the tree: build output, caches, fixtures,
  app internals, a test corpus. A cached, named judgment, never a
  card, and it covers the **subtree** for filing. It does *not* stop
  evidence: files beneath are still looked at, at low priority, and
  a contradiction flags (below). `GET /left` lists them.
- **tuck** — keep it, out of the way: screenshots, memes, receipts —
  things a person wants findable but not on the timeline or in the
  tree. Renders as a facet (`by-kind/tucked/`), never a move.
- **split** — this is several things. A drop of 33 unrelated files, a
  `Downloads/` with three thousand, has no directory seam to nest on,
  so the model draws the seam: each part is a group of its own
  (`part/<quint of parent ‖ members>`) with its own verdict and card.
  One level only — a part never splits again — and a member the parts
  don't name stays with the parent.

**Judgments are re-asked by rule, not by every new file.** The cache
key is the input, and a live directory's input changes with every
drop, so "cached forever" holds only for dead directories. The rule: a
standing judgment covers new members — a `file` label files them, an
`ask` stays asked — until its membership has grown by a fifth or ten
files since it was judged, a person told or answered something about it
(a dismissal is a word too), or evidence landed on its members that the
judgment never saw (a look that finished after it). Any of those
re-judges; a new file alone does not. A nudge steps around the rule and
re-reads the group as it stands: the cache is by input, so the same
input still answers for free, and only a changed one costs a call.

**`leave` near a machine's root is a question.** Leave covers the
subtree and is never a card, so a `leave` on `hosts/laptop/` would
unfile a whole machine in silence. A leave at depth two or less under
`hosts/`, or on a directory with three or more subdirectories, renders
as a yes/no card ("Leave `hosts/laptop/old` alone? It looks like a
project checkout.") and covers nothing until a person says yes.

**Flags are the escape hatch.** A group verdict says what the *group*
is; a member's own evidence can outrank it. Bride and groom, three
people, a 3890×5847 JPEG in a directory judged build output is not
build output. Flags come from the judgment itself — the model names
the members that don't fit — and evidence that arrives *after* a
judgment (a look that finished later) re-judges the group by the rule
above, so the model gets to flag with the new evidence in hand. There
is no rule-of-kinds deciding what deserves a flag; that was the old
species. Flagged members form a group of their own —
`flag/<parent identity>` — with one card: "7 files under `old/tmp`
look like photos of people. Keep them?" One question per folder, never
per file.

**Leave covers the subtree, questions are rare.** On a machine with
thousands of folders the librarian must not ask about each one. A
child under a `leave` is judged only when flagged. `ask` is reserved
for groups the model is unsure about *and* that hold what a person
keeps — photos of the world, documents, notes.

### 4. Cards — what a person sees

Every judgment that wants something becomes a card, the one shape the
media island, dacru and tavla all render:

```
{ group:   "drop/…" | "hosts/…" | "flag/…",
  what:    "27 polaroid scans of one trip",
  why:     "no EXIF, no date in the name; the look says the 1990s",
  count, sample: [row×5], rows: [row×≤200], more,
  ask:     { question: "What are these, and when?", answer: { type: "date" } }
         | { action: "file", ops: […], undo_ops: […] }
         | { receipt: "Filed 50 by the day they were taken", undo_ops: […], when },
  state:   open | answered | done | dismissed }
```

- **A question is answered in a person's words.** The answer text goes
  through the reader (`POST /when` today: the big model reads a
  sentence into `{date, note}`, the note being the sentence without
  its time words; the page's own parser runs first and the model only
  when it finds nothing). The date is applied at `told` confidence
  through media's `taken` door; the note is told about every member;
  the card is done. **An answer with no date still closes the card**
  — "random files :/" is an answer. What it says rides into the next
  judgment of that group as `told`, so a re-judgment can turn it into
  `leave` or `tuck`.
- **An action is accepted or dismissed.** Accept runs the ops with the
  accepting person's token (the client acts, provenance stays honest);
  dismiss flips state and is remembered against the group's identity
  *and* its files, however the judgment re-splits the group: a
  dismissed filing leaves the file where it is for good, a dismissed
  question is never asked again (a filing may still be proposed), and a
  file a person said a word about is never flagged as a stranger. A
  leave a person confirmed covers its flags too.
- **Any card takes a word back, and a place of the person's own.** The
  one field under every card reads three ways. A place ("put it in
  resumes", "home/finances/taxes", one word when the librarian asked
  where) is `accept` with `answer.to`: every open row of the card, the
  unsure tail included, files under it — `home/` on unless a root was
  named — as the person, and the place is told about the members so the
  next judgment knows where this person files such things. A date, on a
  question, dates the members. Anything else is `POST /proposals/reply
  {group|ids, text}`: the words are told about the rows, the card's
  rows come down, and the group is judged again first thing with the
  words in front of the model — whatever it says next comes back as a
  fresh card, the same one if it still thinks so, wearing what the
  person said (`said`). The page's own parser reads places and dates
  first; `POST /when` (the big model reading a sentence into `{date,
  place, note}`) only when it finds neither.
- **A card says where its files came from** (`from`: "dropped by hand,
  Sep 4 2026", "laptop · old/tmp", "one by one, Sep 4 2026") and shows
  a contact sheet of what's inside — a document's first page included —
  so the head alone is enough to decide.
- **The answer type is a hint for the field**, not a contract: the
  reader turns any sentence into a date and a note, and `name` and
  `label` only shape the field the page shows. `yes_no` belongs to the
  folder guard alone — a model's `yes_no` on an either/or question is
  shown as `name`, since two buttons would answer neither.
- **A receipt is what the librarian did alone**, with undo, and it is
  deterministic: members dated by EXIF, a name or a person's word are
  filed under `by-date/` in the tree with no model in the loop. Undo
  runs `undo_ops` — media's journal for tree moves, `taken: null` for
  dates — and marks the card undone, which the next judgment sees.
  `file` is tree-path-or-date, which is photo-shaped; a receipt for
  anything else waits for the open question at the end.
- **A receipt reads like any card and leaves like one.** It names the
  rows it filed (`ids`) and where each went, so a person can look;
  there is one per person, and it grows while it goes unread — a
  second pass adds to the sentence and to the undo rather than losing
  the first. "Got it" (`POST /proposals/seen`) puts it away: off the
  list, off the home strip, its one-tap undo folded with it (media's
  history still holds the moves). Left unread, it folds away on its
  own after a week. A receipt put away or put back never comes up
  again; the next filing starts a fresh one.
- **Undo is the history window**, inherited: cards that move things
  ship only where media's op-log can put them back.

The doors keep their names for now (`GET /proposals`, `POST
/proposals/accept`, `/proposals/reply`, `/proposals/undo`,
`/proposals/seen`, `/left`, `/about`, `/told`, `/search`, `/when`);
`kind: filing | question` becomes `ask.action | ask.question |
ask.receipt` when the card lands, and the rename to `/cards` is a
seam, not a prerequisite.

### 5. Memory — the floor

- **Told** is the one dataset nobody can re-derive, sealed with the
  savefile whole: `POST /told {b3s, text}`, `GET /told?b3=`, `DELETE
  /told/{id}` (the author only), scoped to what you own.
- **Answers** — accept, dismiss, undo, the text of every answer — are
  remembered against group identities and read back into the next
  judgment's prompt. The librarian is told once.
- **A hand move is an answer.** When a person moves a file in media's
  tree themselves, that is the strongest word the librarian will ever
  get — they filed it. lanli hears tree pings already; a move by a
  person's token into `tree/<path>` is remembered against the file's
  group as `filed by hand → <path>`, and a move *out* of where a card
  put it is a dismiss after the fact, against that card's label. Both
  ride into the next judgment like any answer, so a `Downloads/` whose
  owner keeps dragging PDFs into `home/bills/` is judged with that in
  the prompt. Nothing is asked; the tree itself is the taxonomy, which
  is the open question about `by-topic/`'s vocabulary answering itself.
- **Trust is counted, not felt.** Per verdict and per label prefix,
  `answers` already holds accept, dismiss and undo; a few counters
  over them (`GET /trust`) say how often the librarian's `file` cards
  are accepted as-is. Moves by label graduate from card to receipt
  when their acceptance sits above `TRUST_RATE` over `TRUST_MIN` cards,
  and fall back to cards when undo climbs. This is the mechanism
  behind "how much a receipt may do", below — per household,
  deterministic, no new layer.
- **Search** ranks over everything evidence and memory hold — name,
  caption, tags, seen text, told text, labels — scoped to the asker,
  whatever got filed. A hit in what a person said outranks a hit in a
  name. `GET /search?q=` and `GET /about?b3=` are the person's escape
  hatch of last resort, which is why the look must eventually reach
  every image, not just the ones a verdict favors.
- **tavla asks lanli.** "Where are the photos from the trip with
  grandma?" is a tool call, not a door: `search`, `about` and `cards`
  are exposed to tavla as claims-gated tools (`talebox_plan.md`
  §tavla), called with the asker's token so the scoping invariant
  holds, answering with media ids the chat renders. tavla talks, lanli
  knows; lanli never gets a chat loop of its own, and the one big
  model does the reading in tavla's process, not lanli's.

### People — the sixth facet, optional

Faces are the one thing every photo library wants and the one
derivation people are right to be careful about, so it has a doc of
its own: `docs/faces.md`. The division of labor is the founding one:
**media detects and embeds** (a fact about bytes — boxes, landmarks, a
512-d vector per face, from an optional sidecar it finds the way it
finds `pdftoppm`; media ask #6), **lanli clusters and remembers names**
(meaning: clusters are derived and recomputable, names are `told`).
No LLM is anywhere in identity — a multimodal model describes a face,
it cannot verify one. What lanli adds: `people` in memory (`PersonId →
{name, by, when}`), a cluster pass over `faces`, one card per cluster
("These 40 faces look like one person — who?", never one per photo),
a `person` answer type for the reader, names instead of a count in the
group listing (`people: Rosa, Pete, +1 unknown`), and `by-person/`
(`<name>/`, `_unknown/<n>/` by cluster size). Off by default; on when
the sidecar is present *and* the household turns it on; embeddings
never leave the box; a face can be told to be forgotten. The refusals
and the rest are in the companion.

## Facets — organization renders as directories

Unchanged from the anchor's doctrine: *organization renders as
directories without ever being directories.* Facets are derived,
read-only, regenerable views over `facts` — never rows in media's
tree, never a write into anyone's dataset. `by-date/`, `by-kind/`,
`by-kind/tucked/`, later `by-topic/` from `file` labels and
`by-person/` from named face clusters (`docs/faces.md`). lanli owns the
index and serves views over its socket (`facets`, `facets/date/2019/07`
→ `{dirs, files: [{name, b3, media, size, mtime, caption}]}`); dacru's
facet room and the media island render them. Leaves are contents, not
entries (one photo on three laptops is one row); bytes come from media.
Regenerable and proven so: dropping the savefile and re-sweeping
rebuilds identical facets.

## The datasets — hash first, id second

Every judgment and every piece of evidence is cached by content hash
(full blake3, the blob store's address) or by input hash, so it
transfers across machines, hosts trees and renames for free.

```
facts:      BlobHash  → { kind, taken, labels, name, entry, media, size, cluster,
                          arrival, caption, tags, seen_text, people, when_guess, look_kind,
                          phash, near, faces: [{n, cluster}] }
judgments:  InputHash → { version, model, output (the tool call), tokens, when }
answers:    GroupId   → { state, answer_text?, by, when, undo_ops?,
                          hand?: { path, by, when } }
told:       ToldId    → { b3s, text, by, when }
people:     PersonId  → { name, by, when, forgotten? }          (docs/faces.md)
vectors:    per model: flat f16 file, mmap'd; (BlobHash, n) → offset — faces first,
                          image embeddings when a box serves them
```

Persistence: the savefile pattern, with the numbers as before (~300k
`facts` rows ≈ 40 MB, settle under a second); redb behind the same API
if `facts` crosses ~1M rows. `judgments` is the one table whose loss
costs real recompute; `told` and `answers` are the ones whose loss
costs a person's words, so they seal with the rest.

## The models — two, by job

| job | model | why |
|---|---|---|
| looks and reads (per file) | `UPSTREAM_SMALL_URL` — the small multimodal box (rubendpc, ~1 s a photo) | many, cheap, cacheable forever |
| listens (per file) | `HEAR_URL` — a whisper.cpp server (rubendpc, half a second a minute of sound; `HEAR_MODEL`/`HEAR_KEY` for an OpenAI-shaped door) | many, cheap, cacheable forever |
| judgments and the reader (per group, per answer) | `UPSTREAM_URL` — the big box (tarak, ~20 s, one request at a time) | few, and the whole context has to fit in one head |
| embeddings | `UPSTREAM_URL/v1/embeddings` when the box serves them; off for the process when it 404s | tier 3's rung, parked |

Every call is a **tool call** (`tools` + `tool_choice: required`), typed
by the box, read from the arguments — never fished out of prose.
Patience is per box: a silent big model backs off (10 min → 4 h) and
is probed before the next pass; client timeouts (connect 10 s, request
300 s) keep a queued request from hanging the sweep; the savefile is
written after every pass and every told write.

## The wire — how lanli hears

lanli holds a websocket to media's `/stream` as a client (its service
token), reacts to resource pings by re-requesting the affected views,
and runs a periodic sweep besides — chunk's reconciler shape: debounce
a burst into one pass, retry on failure, let the sweep catch what a
lagged subscription dropped. The **nudge** door (`nudge {path | b3}`,
fire-and-forget) promotes a group to the front of every queue: the
media island on a directory open, dacru's facet room on `readdir`,
anything a person touches. Cross-node fanout waits for the wire's
chapter and changes nothing above.

## The shape

A standard slepau: axum, `ends.rs`/`db.rs`/`socket.rs`, savefile via
`common::init`, PASETO through the front door. Service account `lanli`
holding `lanli:read` (media serves its views read-only to it) and, with
receipts, `lanli:file` (the ops a card lists, nothing else). **The
scoping invariant:** the index is built with the read-everything
account; every answer is scoped at query time to what the asker's own
token can read.

Config (`config/lanli/*.toml`, `LANLI_*` in the one binary):
`UPSTREAM_SMALL_URL`/`LOOK_BUDGET` for evidence, `UPSTREAM_URL`/
`JUDGE_MODEL`/`JUDGE_BUDGET` for judgment, `GROUP_GAP_SECS`/
`SINGLE_GAP_SECS` for the chains, `NEAR_DUP_BITS` for near-dups,
`TRUST_RATE`/`TRUST_MIN` for receipts by label, `FACES` (off | on) with
`FACE_CLUSTER_COS` for people, `BLOB_MAX` for the byte lease. The
`TIER2_*`/`TIER4_*` names read as aliases until the seam that retires
them.

## Cost and scale — the honest table

The plausible corpus: 1 TB, 2M files, ~300k uniques after dedup.

| thing | count | cost |
|---|---|---|
| `facts` rows | ~300k | ~40 MB savefile; settle < 1 s |
| looks + reads | ~150k pictures, ~50k texts | small calls, ~1 s each, once, in the background over days; never all at once |
| group judgments | 3–5k directories + every drop | big calls, ~20 s each, one at a time: 17–28 hours for a machine's first pass. The first week is facets, dates and looks; judgments arrive as they come, the parts a person opens first |
| answer readings | one per question answered | a big call when the page's parser finds nothing |
| flags | hundreds | a card per folder, not per file |
| near-dup clusters | tens of thousands | Hamming over 64 bits per owner; folds ~a third of the looks away on a phone-heavy library |
| faces (optional) | ~225k, ~1.5 a photo | detect + embed on media's side, ~5–10 photos/s on a household CPU, hours to a day once; 1 KB per face → ~250 MB of vectors |
| open cards | dozens | the inbox |

Meaning costs roughly half a GB per TB of matter — derived, never
replicated, rebuilt if lost. The second machine costs almost nothing:
dedup already matched its files to judged content.

## Seams — each pays alone, in this order

What is built: facts and rules, facets, the look, told, search, about,
the answer reader (`/when`), the drop stamp on media, a group-shaped
"batch" for undated drops, directory and text judgments with `leave`,
standing answers, patience. What follows reshapes it, one seam at a
time, each gated in-crate and by `tests/it/lanli.rs`:

1. **Cards close on any answer, and the pile splits.** An answer with
   no date closes the question (the note is told, the state is
   answered); the clock chain's gap drops to `GROUP_GAP_SECS` ≈ 60 s;
   the raw converter gets an absolute `-Z` path so CR2/DNG/HEIC get
   thumbs and dates (media ask #3). Gate: "random files :/" ends the
   33's card; the same records re-derive as three groups; a CR2 dates
   by EXIF.
2. **Groups.** Provenance replaces the batch's gates: drop stamp,
   ingest directory, clock chain, single; no kind filter, no minimum;
   nesting with the parent's verdict as context. Gate: a one-file text
   drop is a group; an ingested tree judges parent before child.
3. **One judgment.** `judge_group` replaces `judge_directory`,
   `judge_file` and the batch's `why`; the prompt carries evidence,
   told and answers; verdicts `file | ask | leave | tuck | split` with
   `parts`; `when_guess` never applied; dated members short-circuit to
   the by-date receipt with no call; the re-judgment rule and the
   root-leave guard. Gate: the 30-file corpus judges `leave` in one
   call; 27 polaroids judge `ask` with a date question; a dated drop
   files by date with zero calls; a split yields part cards; a new file
   in a judged directory spends nothing.
4. **Evidence for everything.** Video posters and PDF first pages to
   the look; text heads to a read; priority by cheap signals; nothing
   excluded. Gate: a dropped video gets a caption; a dropped PDF reads
   its first page; an icon is looked at last, not never.
5. **Cards.** One shape for question, action and receipt; `state`
   remembered by group identity; undo on every kind. The island, dacru
   and tavla render the one shape. Gate: accept, answer, dismiss and
   undo on each kind round-trip through the door.
6. **Receipts.** `lanli:file` on media; dated photos filed by date
   without asking, receipted with undo; vreji shows the librarian's
   hand. Gate: 50 dated photos land under `by-date/` in the tree with
   no click, and one tap puts them back.
7. **Flags.** The model's flags and the deterministic contradiction
   check; `flag/<parent>` groups with one card per folder. Gate: a
   wedding JPEG in a left `tmp/` gets a card; ten icons in it do not.
8. **Memory in the prompt.** Answers and told text feed the next
   judgment; a re-judgment after "random files" turns `ask` into
   `leave`. Gate: the same group asked twice spends zero tokens and
   never re-asks what was answered.
9. **Hand moves and trust.** A person's tree move is remembered as an
   answer against the file's group; a move out of a card's label is a
   dismiss; `GET /trust` counts acceptance per verdict and label
   prefix, and `file` by label graduates to a receipt above
   `TRUST_RATE`. Gate: three PDFs dragged into `home/bills/` put
   `filed by hand → home/bills` in the next judgment of `Downloads/`;
   a label with ten accepts and no undo files the eleventh without a
   click, and one undo puts it back to cards.
10. **Near-dups.** `phash` from media (ask #5), the Hamming cluster in
    `rules.rs`, one look and one listing row per cluster, folded rows
    in `by-date/`. Gate: a burst of twelve is one look, one row, and
    all twelve are still found by `/about`.
11. **tavla's tools.** `search`, `about` and `cards` as claims-gated
    tools on tavla, called with the asker's token. Gate: a question in
    the chat returns media ids the asker can read and none they can't.
12. **People.** `docs/faces.md`, in its own seams: the sidecar and
    `faces` on media (ask #6), the cluster pass, `people`, the cluster
    card, `by-person/`. Gate: forty faces of one person become one
    card; "that's Rosa" names the cluster and `by-person/Rosa/` lists
    the photos; "forget this face" empties it and search still finds
    them by everything else.

Asks on other services, named as dacru named its chunk-side PR:

- **media #3** — the raw converter's absolute output path; EXIF from
  CR2/DNG/HEIC surfacing as `taken` (the probe reads headers media's
  decoder can't yet render).
- **media #4** — the `lanli:file` cap and the scoped write path for a
  card's ops (seam 6).
- **dacru #1** — an ingest run id on the wire, so a night's ingest can
  be one group when the directory is not the right unit.
- **media #5** — `phash` on the probe: a 64-bit dHash of the
  display-space raster (and of a video's poster), recorded once like
  dimensions are; `Raw` kinds get it from the converted thumb.
- **media #6** — the face sidecar as an optional converter found on
  the `PATH` at boot, `faces: [{box, landmarks, quality, vec}]` on the
  probe versioned by `FACE_MODEL`, and a crop door
  (`librarian/face/{b3}/{n}`) so a card can show a chip without lanli
  holding a byte. Detail in `docs/faces.md`.
- **media #7** — tree moves carry the mover on the ping (person's
  token vs. `lanli:file`), so a hand move and a receipt are told apart
  without lanli reading the op-log.
- **tavla #1** — `search`, `about`, `cards` as tools behind claims,
  forwarding the asker's token.
- **web #1** — dropping a *folder* walks it (`webkitGetAsEntry`) and
  sends relative paths as the group's structure; today a dropped
  directory is a useless `File`. Files dragged out of a folder carry
  no folder, by the browser's rules; that is not a gap we can close.

Validation stays cheap: canonicalization, hashing, parsing, grouping
and the card state machine are pure and unit-testable in-crate; the
door is gated by `tests/it/lanli.rs` against a real media. The fed
lanes are not for this.

## Open questions — parked, not lost

- **The image-embedding pick and tier 3** — vectors as evidence for
  semantic search; near-dup is now `phash`'s job, so what remains is
  the search half. The criterion stands (≥10 images/s on a household
  CPU, ≤500 MB weights, sidecar only). Off until a box serves
  embeddings; the face sidecar's runtime (`docs/faces.md`) is the
  natural place for it to land when it does.
- **`by-topic/`'s vocabulary** — open label set from `file` labels vs
  a household taxonomy. Lean open: people correcting labels *is* the
  taxonomy emerging, and hand moves now feed it without a card.
- **How much a receipt may do.** Dates by their own EXIF is the only
  receipt today. Moves by label graduate through `GET /trust` (seam
  9); what the thresholds should be is the open part.
- **Contact sheets for the look** — tile 9–16 thumbs into one image
  and caption the sheet in one small call, with an individual look
  only on nudge, flag or when the sheet says the members differ. 10×
  fewer look calls and the small model sees the pile; coarser per-file
  captions is the price. Try after near-dups land, which take the
  cheap third first.
- **A golden set** — the 33-file corpus, the polaroids, the wedding
  JPEG in `tmp/`, frozen with expected verdicts and a non-gating
  bench that prints agreement per `JUDGE_VERSION`. Today prompt edits
  are validated by watching a real library; this codifies that.
- **The librarian's note in the mount** — a read-only `.lanli` per
  directory in dacru's facet room with `what`, `verdict`, `reason`,
  when: the one way a `leave` becomes visible without becoming a card.
- **Quiet hours** — `JUDGE_BUDGET` caps count, not when; a window (or
  "only when the big box's queue is empty") turns the first pass into
  nights and keeps a daytime nudge from queuing behind old directories.
- **Nudge from observation** — media accesses nudging implicitly via
  vreji instead of callers calling the door. Explicit door first.
- **Proposal staging in the mount** — `_proposed/` dirs a person `mv`s
  to accept; if it lands, cards are the source.
- **Cross-node fanout** — the wire's chapter; the ping shape is the
  contract.
