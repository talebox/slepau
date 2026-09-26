# The anchor — kurji grows tiers, bytes converge

> **Status: built, M0a through M7 (swept 2026-09-16)** — the spine, tiers, the reference
> registry (`slepau/chunk/src/claims.rs`, `slepau/kurji/src/db/tree.rs`),
> `dacru ingest`/`adopt`/`watch`, the `hosts/` room and the tree room at
> the mount's root (`docs/dacru.md` §The mount contract), the
> attic and filing rooms in the kurji island, lanli's tiers (`docs/lanli.md`).
> Gated by `slepau/talebox/tests/it/{ingest,adopt,mount_*,lanli,
> progra,anchor_blind_*}.rs`. The history window it parks lives in
> `docs/dacru.md` §History. **Its two parked ends landed 2026-09-11/12:**
> the replication story is the family plane (`docs/family.md`,
> `docs/replication.md`), attic replication with it — see "Persistence
> and replication" below. Kept as the record of why.

*This document records the design settled in the 2026-08-29 brainstorm.*
It began as "ingest and organize every scattered file the family owns,
terabytes across every computer" and ended somewhere larger: a storage
doctrine for the whole system, one service becoming the household's byte
anchor, and a census of interoperability seams — each kept only because
it has multiple customers. It supersedes the same-day `sorcu` draft (a
separate archive slepau), reversed below with reasons. Companions:
`docs/dacru.md` (the mount this feeds, and §History — the retention
window promoted from parked here), `docs/kurji_planner.md` (the planner
this deliberately does *not* touch).

The founding itch, in one move: **invert ownership.** Today a personal
file's identity is its accidental location on one machine. After this
plan, the canonical collection lives in the household — replicated,
deduped, receipted — and every computer's folder is a rendered view of
it (a dacru mount). "Organize" means editing one tree once, and every
machine sees it, because there is only one thing to organize.

Three problems fused into one daunting blob, strictly ordered, each
solvable alone:

1. **Backup** — bytes off the scattered disks into the household. Easy.
2. **Unification** — one deduped corpus with provenance, browsable
   everywhere. Deterministic engineering.
3. **Organization** — a good tree over that corpus. The only fuzzy
   part, arriving last, operating on a safe replicated corpus instead
   of live disks — which is what makes AI judgment deployable at all.

## The doctrine

The system stores exactly three kinds of thing, and the pool's own
data-classes table (`talebox_plan.md` §storage plane) already agrees:

| primitive | examples | fate |
|---|---|---|
| **immutable bytes** | media originals, ingested files, tavla's generated images, git objects | content-addressed, deduped, GC'd by mark-sweep |
| **mutable records** | chunk values, conversations, the tree, media metadata, refs, zarci's catalog | small, journaled, single-writer datasets |
| **derived data** | conversions, annotations, embeddings, indices | recomputable at cost, never precious |

(vreji/samn/zarci's append-only series are a settled fourth — sonnerie,
sealed segments — and nothing here touches them.)

The doctrine, stated once:

> **Bytes converge; meaning stays home; derived rebuilds.**

All immutable bytes flow into kurji — the closure anchor
(`docs/ui/interiors.md`) finally living up to the name. Every service
keeps its own journaled record dataset: records are small, and small
things federate. Anything derivable is never replicated, only rebuilt.

One level up, the same doctrine as a single picture: **the household
is one graph — leaves converge, edges are the registry, mutations
journal, everything you see is a rendered view.** Gallery, facet
dirs, dacru's rooms, search results, exports: regenerable renderings
over graph + journal. Only the graph is real — which is why
organization can render as directories without ever being
directories, and why every closure below is a walk.

Each slepau then earns its keep with the one thing that is *not*
storage: chunk with extraction and the graph, tavla with the
inference/tool gateway, kurji with the anchor plus the planner, lanli
with recomputable meaning, dacru with the syscall boundary. A service
that would earn its keep only by holding bytes does not get to exist —
which is exactly what killed the sorcu draft.

What "backend" therefore means, split so the trick question stays
answered: chunk and tavla anchor their *bytes* in kurji by reference
(they already do — chunk embeds media ids, tavla's images were headed
here by plan). Their *records* never move: pushing constantly-edited
KB texts through a content-addressed immutable store buys nothing
(content addressing pays on stable content) and builds the broker the
reflex exists to kill. References cross services; reads don't hop —
the client resolves ids (`/x/{id}`, `Resolve.svelte`), and kurji being
the byte anchor must never make it a runtime dependency for chunk
serving a note.

Two radicals examined and parked, so they stay refused for reasons:
chunk-values-as-blobs (git-style, every edit a hash) — journal
retention already delivers that history without hashing keystroke
bursts; tavla-conversations-as-chunks — conversations have their own
semantics (roles, tool calls, streaming) that chunk's extractor would
mangle, and tavla earns its keep with the gateway regardless.

## Why kurji — the reversal, recorded honestly

The first draft made the archive its own slepau, off four facts read
in `kurji/src/db/`:

| kurji fact | archive requirement |
|---|---|
| `_tick` pre-warms thumbnails + transcodes on every `add` | 200k photos must **not** enqueue weeks of CPU |
| `DBData { media: Vec<Media> }` savefile; `backup_service` seals the whole serialized DB per settle | 2M records need journal-shaped persistence |
| `get_all(user)` returns everything; gallery/stats assume thousands | the corpus must never flood the counter's views |
| dedup hash is 64-bit (`digest_to_quint`, first 8 bytes of blake3) | an archive's one promise is byte safety — full blake3 |

Every row is real. But every row is a **one-time cost**, while
separation is a **forever cost**: two dedup domains (the same photo in
the gallery and the sweep, twice, under two ids), promotion as
byte-copying machinery between services, and two identity spaces for
the same matter — the closure anchor split in half, with exports, pins
and `/x/{id}` following both forever. Resolved inside kurji instead:

- `_tick` gates on **tier** — it already filters by `TaskCriteria`;
  tier is one more criterion, not surgery.
- The savefile becomes the one-time import into the new spine (below)
  — work that was going to be built anyway, just in the right crate.
- Views gate by tier: the counter queries `curated` and never sees the
  attic. Indices, not architecture.
- Full blake3 on records; `digest_to_quint` survives as the *filename*
  derivation, which is all the u64 was ever honestly good for.

One doctrine refinement, stated rather than snuck: "the counter refuses
folders — hierarchy over matter is chunk's job" (`docs/dacru.md`)
remains true **at the counter**. The gallery views and dacru's kurji
room stay flat; hierarchy over *curated* matter stays chunk's (albums
are chunks — see the seam census). The attic wing holds trees because
its hierarchy is the artifact being archived: a filesystem's tree is
data, not curation.

## Tiers — the counter and the attic

Every media record carries a tier — as built, one `counted` bit, the wing
folded on load and never written back out (`slepau/kurji/src/db/mod.rs`'s
`MediaWire`; `docs/kurji.md`'s "The tier's two jobs"):

- **`curated`** — today's media, exactly. Ticked (pre-warmed),
  gallery-visible, shareable, quota'd as before.
- **`kept`** — the attic. Never ticked; derivables on demand only.
  Invisible to the counter's views. **`shared` is unreachable on
  `kept` — a refusal, not a convention**: the public tier now shares a
  process with the most private data in the house, `DB::patch_with`
  refuses a share on anything not on the counter, and the wall must not
  be climbable by accident. Likewise `allow_public_post` can only ever
  birth `curated` records.

**Curation is a bit flip.** `kept → curated` promotes: the planner
warms it, the gallery shows it, `shared` becomes possible. Zero bytes
move. The cross-service promotion machinery of the sorcu draft
evaporates — this was the decisive elegance.

What the attic wing refuses, by design: no pre-warm of its own — an ingest
mints nothing, and the only rungs its records ever get are the ones a page
about to render them asks for (`docs/kurji.md` seam 1) — no public tier,
no deletion by inference — "garbage" is a demotion from views, never a
byte operation; the only skips happen at ingest, by rule, with a
receipt.

Vocabulary, settled by the strain test (below): **`curated`/`kept` are
never user words.** The stories only worked because they never said
them — the *places* have names (the gallery, the attic; the counter
and the loading dock in dacru's vocabulary) and the tiers stay
underwater. Any UI string that needs the word "tier" is wrong.

## The spine — what "incredibly fast and robust" concretely is

**Blobs.** Content-addressed by full blake3, fanout dirs
(`blobs/ab/cd/<hash>`), write-once, verified on land. The boot
`read_dir` sweep dies: the DB is the truth about what exists — a stray
file is nobody's record, never adopted. Small-file
packing (borg/git-style) is a real lever for the million-tiny-files
case and is **deferred, named**: fanout carries v1; packing
complicates delete and serve for a gain not yet measured as needed.

**Records.** The in-memory HashMap + whole-savefile model is exactly
what the scale killed. The spine is an on-disk B-tree — redb:
embedded, no daemon, crash-safe, fits the ethos — behind the
*existing* `DB` API, with the savefile imported on first boot and the
existing test suite holding the contract. This is the one honest
divergence from the savefile pattern the other slepau share; view
types still cross the socket like everyone's (and check `style.md`'s
debug/release serde notes before touching any of them).

**The tree.** Filesystem-shaped because it is one — never path strings
on records:

- `EntryId = Proquint<u64>` — the inode. Stable across renames; the id
  is the route (`/x/{id}`, chapter 3).
- `entries: EntryId → { kind (dir|file), blob: Option<Blake3>, size,
  mtime, created, provenance }`
- `children: (parent EntryId, name) → EntryId`

| op | cost |
|---|---|
| `stat` | one point lookup |
| `readdir` | one range scan over the parent's prefix |
| `mv`/rename | delete one key, insert one — **O(1) even for a directory of 100k files**: children point at the parent's id, which didn't change |
| dedup check | one `by_hash` point lookup — and the insert re-checks it under the write lock: one blob, one record; identical bytes join that record as an owner, and a blob's bytes go only with its last record (MEDIA-1, 2026-09-07) |

Scale math, so nobody argues from vibes: 2M entries × ~150 bytes ≈
300MB of B-tree; point lookups are microseconds cold. Shaped like
this, metadata is never the bottleneck — only the old shape was wrong.

Two roots, different contracts:

- **`hosts/<host>/…`** — provenance trees, one per ingested machine,
  mirroring its real paths. Machine-written by ingest runs, read-only
  to humans. This is the backup: faithful, unjudged, boring.
- **`tree/`** — the canonical tree. Human-owned, writable, the thing
  organization edits. Entries reference the same blobs as the
  provenance trees — hardlink semantics, content stored once.

Blob GC is mark-and-sweep from both roots plus receipts plus the
reference registry (next section), and never automatic on unlink. As
built (2026-09-07) it is kurji's orphan sweep, `db::def::orphan_sweep`,
run with the other boot sweeps and keyed on the record index: a blob no
record holds is counted at once and removed only once it has sat past
the history window, and each pass writes one `media_orphans` row —
found, bytes, swept, freed, the grace — so the growth is seen. An empty
index is not a sweep but a lost spine: everything counts, nothing goes.
**Invariant: GC's grace period ≥ the history
window** (`docs/dacru.md` §History) — otherwise a retention-window undo
restores a record pointing at collected bytes, and undo is a lie
exactly when it matters. This also settles deletion semantics for
humans: referenced things quietly survive their referrer's deletion;
true orphans wait out the grace window, then collect.

A record's own delete is the one exception with a name: when the last
owner deletes a record here, its names under `tree/` come off with the
bytes (`DB::unfile`, journaled as tree removals, so the tree's undo
brings them back with the bytes' return), and a folder that leaves
empty goes with them, up to `tree/` itself (`Tree::prune`) — a filing
makes its folders implicitly, so its unmaking takes them back the same
way; a hand `rm` on the mount stays POSIX and leaves the folder. `hosts/`
names stay — they are provenance, what a machine's disk held, never a
claim this box holds the bytes.

## The reference registry — the mega-seam

kurji's dedup already gives a record **multiple owners** (`add_owner`,
used when an upload dedups to existing content). Generalize owner from
"user" to "user *or* service claim": when chunk persists a value
embedding `babab_dabab`, chunk registers as an owner; when the
reference goes, it releases. One table, an existing mechanic doing
federation work — and it turns out to have six customers:

1. **GC** — no owners, no tree entry, no receipt → collectable.
2. **Export closure** — the exit hatch walks references outward: one
   walker for any starting point (a note, an album, a folder, a
   conversation). The plan's "exports and pins must follow references
   in" becomes mechanical.
3. **Share closure** — the sleeper hit. Today sharing a note with an
   embedded image ships a broken image. Access follows references:
   sharing a chunk registers a scoped read grant on its referenced
   blobs, and shared things arrive whole. One mandatory line of UI:
   the share dialog *shows* the closure ("this shares the note + 2
   images") — without it the seamlessness becomes a leak.
4. **Pin closure** — dacru pins and the app's offline story: pin a
   note, its media closure rides along under the same quota.
5. **Backlinks** — the reverse query, rendered by Resolve on any
   `/x/{id}`: *which notes use this image?*
6. **Delete safety** — `rm` answers "two notes and an album still
   point here" *before* acting, instead of dangling after.

Named for what it is: the registry is the **edge table of the
household's graph**, and ownership, claims and tree entries are typed
edges with different powers — an owner grants gallery, quota and
delete; a claim only keeps bytes alive and answers "who points here"
(M0d built exactly this distinction); a tree entry is a name. Every
customer above is a traversal: export walks the edges outward,
backlinks read them backward, GC is mark-and-sweep over all three
types, delete-safety is an in-degree check. A graph is a data shape,
not an interface — the refused universal storage API stays refused;
nobody implements anything, the walker just reads tables.

Honesty line, inherited: the cross-service cut is per-dataset
consistent, never transactional — a reference can dangle by one head
cadence (`talebox_plan.md` accepts this for tavla→kurji already).
Anchoring more bytes widens where that's true; owner registration is
what keeps it bounded and repairable.

## The ingest — `dacru ingest <dir>`

dacru grows the inverse of its mount verb (a client, forever — the
verbs ride the client core, and anything the core can't express dacru
must not do). The pipeline, all deterministic, zero AI:

1. **Walk + hash** — parallel blake3, streamside, disk-bound.
2. **The ladder, locally:**
   - *dedup* — content already anchored uploads nothing;
   - *named-reproducible* — `node_modules`, `.cache`, `target/`,
     browser profiles, package caches, venvs: skipped **with a receipt
     line each**;
   - *secrets* — `.ssh`, `.gnupg`, `.aws`, `.kube`, keyrings,
     `.env*`/`.netrc`, cookie jars: the one rung that skips what is
     *not* rebuildable, because a key must never land on a (possibly
     shared) node, in search, or within a model's reach. Its receipt
     kind is `secret`, not `skip`, so no summary ever calls a key
     rebuildable (added 2026-09-09);
   - *git rule* — a clone with a remote is reproducible: record
     `remote + commit + dirty diff` in the receipt, skip the bytes.
     When progra lands, the same rule upgrades to "ingest natively" —
     the receipt format is the seam, so nothing waits for it;
   - *own-house rule* — the walk never enters dacru's own footprint:
     the live mountpoint, the data dir (token, journal, the adoption
     trash). `watch ~` beside a mount at `~/tale` mirrors the home,
     never the box's render of it. Adopted windows are already safe —
     a symlink is recorded, never followed. (Decided 2026-09-07, built
     the same day: a wall is matched by device and inode rather than by
     name, and each one is its own `house` receipt line.)
3. **The have-protocol** — POST a batch of hashes, get back the
   missing set. On the *second* computer this is the whole trick: most
   of its files match content the first machine already sent, and the
   wire carries almost nothing.
4. **Stream the missing blobs** — batched (small files coalesce into
   one stream; 300k HTTP roundtrips is not a plan), resumable,
   verified by hash on land, idempotent by content address. The core
   grows batching as a core feature — the app's uploads want it too.
   A file bigger than one request's worth crosses its own door in
   bounded slices instead of riding alone into the body caps (added
   2026-09-09): the in-flight part keeps a stable name on the node,
   and resume is ask-by-sending — a slice at the wrong offset is
   answered 409 with where to pick up. The invariant doesn't move:
   verified on land, idempotent by content, a kill — either side —
   answered by running again.
5. **Journal the tree entries** under `hosts/<host>/…`, in batches.
6. **Write the receipt.** Since 2026-09-10 it is written whole (tmp + fsync +
   rename) and **every path field is escaped** — `\\`, `\t`, `\n` — because the
   receipt is tab-and-newline delimited and a filename holding either could
   forge a line in the file `dacru adopt` and progra both parse. Anything
   reading a receipt must unescape; `dacru`'s own reader is
   `receipt::parse_unwindowed`. A takeout receipt can also carry `wall`, `skip`
   and `secret` lines now, and a `garbled\t<n>` line when the previous
   manifest had lines that would not read.

Throughput honesty: hashing is disk-bound; a LAN moves 100MB/s–1GB/s.
A 1TB first ingest is an overnight job, once per machine, resumable at
any interruption. Every later run is incremental by the have-protocol.

## The mount — the attic in dacru's kurji room

The room maps 1:1 because the tree is already FS-shaped: `readdir` is
the range scan, `stat` the point lookup, xattr badges carry ids like
the chunk room. Per root:

- **the counter** — `kurji/` (`media/` when this was written), flat,
  curated tier only: the gallery's own paged view as files, placeholders
  that fault in on `open()`, births through the gallery's upload door,
  and `dacru pin` to fetch ahead
  (`docs/dacru.md` §The kurji room; built 2026-09-07).
- **`hosts/`** — read-only; placeholders with correct `st_size`;
  fault-in on `open()` through the client blob cache (dacru M3's
  machinery, shared). *Your old laptop, grep-able from your new one.*
- **the tree, at the root itself** (the `tree/` door retired into it —
  `docs/dacru.md` §The mount contract) — writable: `mv`, `mkdir`,
  `rename` journal tree ops;
  dropping a file is a birth (spool the blob, insert the entry). The
  placeholder rules and `ENOSPC` are inherited verbatim: quota
  pressure refuses visibly, reads never fault-in implicitly, a
  crawler earns metadata only.
- **facet views** (`kurji/by-date/`, `kurji/by-kind/`, later
  `by-topic/`; they are views now, `docs/kurji.md`) —
  derived, read-only, regenerable from lanli's annotations.
  Organization renders as directories without ever being directories.

## The funnel — inference that never visits every file

The tuning the whole idea depends on: **the unit of intuition is the
directory, not the file.** People already organized this mess once,
badly — folder names, file names and dates carry most of the signal.

| tier | mechanism | cost | what it removes |
|---|---|---|---|
| 0 | hash dedup + reproducible-skip (receipted) | free | 60–90% of *count* |
| 1 | metadata rules — MIME, EXIF, path shape | free | most of the *bytes*: photos/video organize by EXIF alone |
| 2 | **directory-level classification** — a model reads a *listing* (names, sizes, dates — never contents) and labels whole subtrees | one call per ambiguous dir | thousands of files per call |
| 3 | local embeddings (text + image) — clustering, near-dup (`resume_final_v2.docx` × 14), search | cheap, local, no landlord | groups the residue |
| 4 | per-file inference with content | expensive | the final few hundred, budgeted |

On a plausible 1TB / 2M-file machine: tier 0 leaves ~300k unique files
that matter; tier 1 auto-places the photo/video bulk; tier 2 is a few
thousand directory listings — a few thousand small calls, total; tier
4 touches hundreds. Not millions. Ever.

Rules that keep it honest:

- **Every judgment is cached by content hash.** The second machine
  re-derives almost nothing — dedup already matched its files to
  judged content. lanli owns the cache: derivable, recomputable at
  inference cost, exactly its profile.
- **Proposals, never actions.** Tiers 2–4 emit *proposed moves* into
  `tree/`, landing in the inbox (the contract below); tavla is the
  review surface — "3k placed confidently; here are 200 I'm unsure
  about" — because conversation is the right tool for the ambiguous
  tail and the wrong tool for the bulk. Accept = the journal op runs;
  wrong = an undo, not a loss (the history window is the undo).
- **On-demand jumps the queue.** The background sweep runs low
  priority; anything touched through the mount is judged next. The
  attic *feels* organized long before the corpus is fully judged.
- **Tiers 0–3 run on household hardware.** Embeddings and
  listing-classification don't need a frontier model. Tier 4 through a
  cloud API is a per-household config choice made with open eyes — the
  landlord clause (`talebox_plan.md`), watched.

## The seam census — interoperability, keep-earning only

The rule that governed the whole brainstorm: a mechanic earns its keep
when it has **multiple customers**; single-customer abstractions are a
tax and get refused. The census:

| mechanic | customers | status |
|---|---|---|
| blob anchor (tiered media) | chunk, tavla, dacru, receipts, quota, progra-adjacent | this plan |
| reference registry | GC, export, shares, pins, backlinks, delete-safety | one PR, six customers |
| journal retention window (`docs/dacru.md` §History) | note history, trash, `mv` undo, proposal-accept | **promoted from parked** — M5's accept is only safe because this undo exists; the same op-log at wire length is attic replication (the honest paragraph) |
| the have-protocol (hashes in → missing set out; batched, verified, idempotent streams) | ingest, dacru pins/offline closure, the app's uploads, pool blob replication someday | client half already in the core (`client/src/batch.rs`); one door semantic parked below |
| pings + service account + `/x/{id}` + Resolve | lanli, search, inbox badges | exists; search proves they compose — **scoped at query time** (invariant below) |
| one embedding space | attic organization, tavla retrieval | computed once, hash-cached |
| inbox contract | chunk conflicts, auth approvals, organization proposals, zarci orders someday | chrome-level; `Conflicts.svelte` already crowned "the inbox" (`docs/ui/plan.md`); its soul guarded below |

Cheap doctrine wins, no machinery:

- **Albums are chunks.** "Hierarchy over curated matter is chunk's
  job" taken literally: an album/playlist is a note embedding media
  ids, rendered as a gallery by Resolve. kurji stays flat; no new
  dataset. (Zarci's product pages are already this pattern.)
- **Receipts are bytes.** A receipt never changes, so it converges: an
  immutable blob in the anchor, a tree entry under
  `hosts/<host>/.receipts/`, a vreji event pointing at it. The audit
  trail is content-addressed and browsable through the mount for free.
- **Quota lives at the anchor.** Bytes converge → byte accounting
  converges: `MediaStats` grows tiers and becomes the quota the
  chrome's identity popover shows. chunk and tavla never count bytes
  because they never hold any.
- **Provenance standardized.** `born: host/device/run` on anchor
  records — dacru's second-device identity plus receipts already
  produce it; one shape lets any UI say "from anna-laptop, ingested
  2026-08" without asking.

Examined and refused, recorded so they stay refused:

- **A universal storage-service API** — the genres are real and a
  universal contract flattens them (`docs/dacru.md` said it first).
  The registry is a table, not an interface every slepau implements.
- **The planner as a general derivable contract** (note→preview,
  repo→tarball, attic thumbnails) — one live customer today. Parked
  until attic thumbnails become the second; lift-as-crate then.
- **samn/zarci hooks** — their classes are already unified at the pool
  level and they're deliberately off the front door: the shell's
  origin *can't reach their APIs* (`docs/ui/plan.md`), which the
  strain test ran straight into (a shop order in the inbox, "tavla,
  is the greenhouse warm?"). Named tension, **isolation wins**: zarci
  reaches the inbox via the telemetry side-channel the safety screen
  already reads (`fed/*` / vreji events) or not at all; a samn tool
  for tavla stays refused. No API holes in the wall.

## Seams, per neighbor

- **chunk / tavla** — anchor their bytes by reference through the
  registry; records stay home. tavla's generated images land `kept`
  (or `curated` on gesture) instead of needing their own story.
- **lanli** — reads the anchor with the broad read-only service
  account (chapter-2 mechanism), annotates by node-prefixed id,
  consumes the same resource pings apps do. Facet dirs and search are
  its visible output; the embedding space is its second customer.
- **progra** — inherits the git receipt rule as its ingest seam.
- **vreji** — ingest runs, receipts, adopts, GC, promotions are logged
  events; the honesty widget shows "last ingest per host" from them.
- **auth** — attic access is the owner's; multi-user households get
  per-user roots before any sharing story. Quotas ride the anchor.

## UX stories — the strain test

An architecture survives by breakfast-table sentences. Two rounds were
told against this plan (2026-08-29) — files first, then every slepau
interoperating at once. Compressed here because they are the doctrine's
test suite, with a pass rule: **a story that needs the words "tier",
"registry" or "closure" to make sense, fails.** Mechanics stay
underwater; only places and verbs surface.

### Round 1 — the files

1. **First backup.** `dacru ingest ~/` overnight: "1.2TB walked, 780GB
   skipped (receipt saved), 310GB uploaded, 96k deduped." Nothing
   organized yet; already sleeping better.
2. **Second machine.** Same command, 40 minutes — the have-protocol
   matched almost everything. "11GB new."
3. **The dead laptop.** `grep -r "lease" hosts/anna-old-laptop/` — the
   laptop is in a drawer with a broken hinge. The file opens.
4. **Organizing once.** A Sunday hour dragging things around `tree/` in
   a file manager; Monday the work machine is already organized. She
   never says "sync"; renaming a 60k-file folder is instant.
5. **Photos, free.** `by-date/2019/07/` exists unasked — EXIF did it.
6. **The librarian's question.** Inbox: "these 214 files look like your
   2021 apartment hunt — move to `tree/home/apartment-2021/`?" Accept
   is a move, reject is nothing, undo exists either way.
7. **Publish one thing.** "Add to gallery" — the bit flip. Now it has a
   thumbnail and can be shared; the other 90k photos stay private and
   cost no CPU.
8. **The unbroken share.** A shared note's embedded scan arrives
   *visible* — access followed the reference. Nobody exported anything.
9. **Delete with a conscience.** `dacru rm`: "a note ('Insurance 2022')
   and one album still point here." Kept.

### Round 2 — every slepau at once

10. **Search doesn't care what things are.** "fence" → the note, the
    attic's scanned letter, the tavla conversation — one list, each a
    `/x/{id}`, Resolve rendering each in place.
11. **Asking instead of finding.** The same question to tavla, answered
    in two sentences citing both — retrieval riding the embeddings
    lanli built to shelve them. Shelved once, quoted in the parlor.
12. **The dragon.** Kid asks tavla to draw one; the image is born
    `kept`, owned by the conversation. Promoted, shared with grandma.
    The conversation is deleted months later; the image survives —
    the gallery still owns it. GC knew.
13. **The album is a note.** Five photos dropped into a chunk, a
    `share:` line in its block for grandma; her link renders a gallery.
14. **The morning inbox.** One badge: a device approval (auth), a
    conflict copy (chunk), two proposals (lanli). Several services,
    one queue of decisions, each resolvable in place.
15. **The undo that works everywhere.** The teenager deletes homework
    from the mount, restores from chunk's history — the same window
    that undoes a bad `tree/` move and a wrongly-accepted proposal.
16. **The caretaker's glance.** Safety screen: green, except
    "anna-old-laptop: last ingest 94 days ago" — receipts read through
    vreji. And *who* mangled the note: `anna-laptop-mount`, Tuesday
    23:40 — mount and app are different devices, provenance free.
17. **The flight.** Pin *Portugal trip*; the closure brings the
    tickets, the booking notes, the map. Edits journal over the
    Atlantic; the conflict with her husband's edit lands in the inbox.
18. **The exit that isn't a threat.** "Export everything about the
    house": one walker from one note follows the registry outward —
    notes, scans, the `tree/` folder, the album. The same walker GC
    and pins use.

### What broke — findings, each with its disposition

- **The attic had no door for non-mounters.** Every round-1 story was
  Anna-on-Linux-with-FUSE; her brother on a phone couldn't *see* the
  attic at all, and "why isn't my ingested photo in my gallery?" reads
  as a bug to anyone whose mental model is "my photos." Disposition:
  **M2b** — a humble read-only attic browser in the kurji island
  (tree + facets), with on-demand thumbnails. Never mass-promotion,
  which would re-trigger the pre-warm avalanche the tiers exist to
  prevent. The parked thumbnail question became load-bearing.
- **Invariant: GC grace ≥ history window** (recorded at the GC
  paragraph). Story 15 breaks story 12 without it.
- **Invariant: search is scoped at query time.** The index is built
  with the read-everything account; the query must surface only what
  the asker can read. One household index, per-user visibility —
  anything less is a side channel, not search.
- **The share dialog shows the closure** (recorded at registry
  customer 3). Story 8 is lovely until the note embeds something she
  forgot was in it.
- **Tier words are not user words** (recorded at the tiers section).
- **The zarci/samn wall holds** (recorded at the refused list):
  stories 14's shop order and the greenhouse question hit the
  isolation doctrine; telemetry side-channel or nothing.
- **The inbox's soul, one guarding sentence:** an inbox item must be
  *answerable* — approve, dismiss, restore, accept. Merely
  informational belongs to vreji's story, not the inbox. Every
  platform that forgot this turned its inbox into a notification
  feed and ruined it.

What the stories proved: none needed the doctrine explained — six
registry customers, zero vocabulary. The one mechanic that surfaced
(story 12, "the gallery still owns it") is answered by the GC
invariant's human reading: referenced things survive, orphans wait
out the grace window.

## Persistence and replication — the honest paragraph

**The family plane landed 2026-09-11/12, and the two things this
paragraph parked are answered.** The redb spine still journals every
mutation locally (writes are local first — `docs/family.md`). What the
plan called *attic replication* — "the same op-log at wire length" —
is the family data plane: kurji's records are a pure fold over that log
(`slepau/kurji/src/db/{spine,fold,union}.rs`, derived ids, adopt in one
transaction), folded on every member box under `docs/replication.md`'s
merge table, and the original bytes are sealed into the pool before
their record commits (S0–S3), so a read materializes them from this
box's pool or answers a one-hop 307 (`docs/family_services.md`
§kurji). **"Single-writer holds throughout: one kurji owns the
anchor" is retired** — the family plane retires that posture (a
dataset with one writer is simply that writer's history, and the
`fence_writes` mount stays for exactly that case). **"The pool must
eventually learn 'big datasets journal, not snapshot'" is learned**: a
seal is a snapshot *plus the writer marks it covers*, spread by
placement and pulled by address, with no authority in it — the state
everyone folds is the log, not the snapshot. `Fold::fold_over` for
kurji's schema landed 2026-09-22, so `DB::trim_oplog` drops what the
fold covers; still owed, named rather than implied: a disk-pressure
trim, and the restored spine that installs no base until that
`common/src/spine` seam closes. Until then the honest promise is the
one written here, and it reads stronger now: **"your files are off
the laptops, deduped, receipted, on the household's biggest disk"** —
and, since the bytes half, in the pool across the household's boxes.

## Milestones — each pays alone

The transplant stages pay for *today's media* even if ingest never
lands; the risk is named where it lives.

1. **M0a — blobs grow up.** Fanout dirs, full blake3 on records
   (a pre-fanout savefile's flat originals are rehashed into the store
   as the import lands them; `digest_to_quint` stays for filenames),
   boot scan retired — the repair tool it was first demoted into is
   gone too. kurji boots instantly at any scale.
   Gate: `agent test kurji`; existing uploads/serving unchanged.
2. **M0b — the spine transplant.** redb behind the existing `DB` API;
   savefile imported on first boot. The mutation log rides the
   transplant: an op-log table beside the state tables, written from
   day one — the history window (M5's undo) and attic replication
   both read it, and retrofitting a journal onto snapshot-shaped
   state would be a second transplant. **The one step that can
   regress a working service** — the planner, stand-ins, public tier
   and xaccel are subtle; kurji's tests plus the `it` suites are
   the gate, and the API staying fixed is the mitigation.
3. **M0c — tiers.** The field, tick-gating, view-gating, the `shared`
   wall (type-level), public-post births curated only. Gate: a `kept`
   record is invisible to every existing view and unpublishable by
   construction.
4. **M0d — the reference registry.** `add_owner` generalized to
   service owners; chunk registers embedded media ids (the first
   customer); GC counts it. Gate: delete-safety answers correctly on
   a note's image.
5. **M1 — `dacru ingest`.** Walk, ladder, have-protocol, batched
   resumable streaming, receipts, git rule. Gate: ingest a real home
   dir twice — second run near-zero wire; kill -9 mid-run and resume;
   the receipt accounts for every skipped byte.
6. **M2 — the union, mounted.** `hosts/` read path: placeholders,
   fault-in on open (shares dacru M3's blob cache). Gate: grep the old
   laptop from the new one; a file manager browses 100k-file dirs
   without stutter.
7. **M2b — the attic's web door.** A read-only browser in the kurji
   island: the tree, the facets, on-demand thumbnails (the planner's
   second customer arrives — decide lift-as-crate vs a minimal
   resizer here, closing that parked question). The strain test's
   first finding: without this, "accessible everywhere" quietly means
   "accessible on Linux." Gate: a phone browses the attic and opens a
   file; the gallery still never shows `kept` records.
8. **M3 — the canonical tree, writable.** `tree/` ops journaled from
   the mount; organize by hand with a file manager, once, for every
   machine. Gate: the mv-torture script; two machines see one edit.
9. **M4 — the deterministic librarian.** lanli tiers 0–3: EXIF dates,
   kinds, near-dup clusters, local embeddings; facet dirs render.
   Zero LLM tokens spent; most of "organized" already true.
10. **M5 — the semantic pass.** Tier-2 listing classification + tier-4
    residue; proposals; the inbox; tavla review; budgeted, hash-cached.
    Requires the history window (the undo) — promoted with it.
11. **M6 — `dacru adopt <dir>`.** The cutover ceremony: verify every
    byte acked, swap the folder for a window, originals to a local
    trash until confidence. Per-folder, opt-in, reversible. Cold
    folders by doctrine — a live home is `watch`'s job
    (`docs/dacru.md` §Open questions).
12. **M7 — continuous mode.** Watch adopted and registered dirs; new
    files flow in; batch ceremony becomes standing sync. The personal
    cloud drive, complete.

M0a–M3 are plumbing with well-trodden shapes — the storage layer of
every sync tool ever built. M5 is the only research-flavored piece,
and it arrives holding an undo button and a budget.

Validation stays cheap: the spine, tree ops, ladder and registry are
pure and unit-testable in-crate; `agent test kurji` plus the `it`
suites gate the transplant. The fed lanes are not for this — dacru
talks to one node like any client, and nothing here touches placement.

## Open questions — parked, not lost

- **Filename bytes.** Linux names are bytes, not unicode. Lean: store
  verbatim bytes in `children` keys, normalize (NFC) only for display
  and facet views; macOS NFD lands when its door does (and
  `standardize`'s NFC pin in `docs/dacru.md` already points this way).
- **Small-file packing** — measure fanout first; pack only if inode
  overhead actually hurts.
- **Proposals in the mount** — an `_proposed/` staging dir humans `mv`
  to accept is filesystem-native and cute; the inbox may be enough.
  Decide after M5 exists.
- **Attic replication — landed 2026-09-11/12.** The pool's
  journal-not-snapshot lesson and kurji's records half both landed as
  the family plane; "Persistence and replication" above is the fold.
  Still owed: the disk-pressure trim (`Fold::fold_over` landed
  2026-09-22).
- **Multi-user households** — per-user roots from day one (the token
  scopes them); sharing *between* them is a later chapter.
- **`hosts/` retention** — updated in place per run (receipts carry
  the history) or snapshotted per run? Lean: in place; receipts are
  the history.
- **Whole-home adoption** — declined 2026-09-07: `watch ~` + adopted
  cold subtrees is the posture (`docs/dacru.md` §Open questions holds
  the reasoning); the verbs learn dacru's own footprint — mount, data
  dir, trash — with the timeline's Phase 6 guardrails.
Three former residents of this list moved out: attic thumbnails were
promoted to **M2b**, the tier vocabulary was settled by the strain
test (tiers invisible; places have names), and the blob door's birth
semantic held when the wire's second customer arrived — progra's
bundles land as `kept` records owned by the pushing user (their attic:
invisible, unpublishable, GC-safe under progra's claim). The birth is
the protocol, not a doorstep.
