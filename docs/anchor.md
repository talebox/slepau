# The anchor — kurji grows tiers, bytes converge

> **Status: built, M0a through M7 (swept 2026-09-16).** The spine, the tiers,
> the reference registry (`slepau/chunk/src/claims.rs`,
> `slepau/kurji/src/db/tree.rs`), `dacru ingest`/`adopt`/`watch`, the `hosts/`
> room and the tree at the mount's root (`docs/dacru.md` §The mount contract),
> the attic and filing rooms in the kurji island, lanli's tiers
> (`docs/lanli.md`). Gated by `slepau/talebox/tests/it/` — `ingest.rs`,
> `kurji_spine.rs`, `mount_tree.rs`, `mount_hosts.rs`, `mount_facets.rs`,
> `adopt.rs`, `progra.rs`, `anchor_blind_*.rs`. **The two parked ends landed
> 2026-09-11/12** — replication is the family plane (`docs/family.md`,
> `docs/replication.md`); see §Persistence. `docs/dacru.md` owns the mount and
> the history window, `docs/kurji_planner.md` the planner.

**Invert ownership.** A file's identity is its accidental location on one
machine; here the canonical collection lives in the household — replicated,
deduped, receipted — and every computer's folder is a rendered view of it (a
dacru mount). Organize means editing one tree once.

## The doctrine

Three kinds of thing; the pool's data-classes table
(`docs/talebox_plan.md` §storage plane) agrees:

| primitive | examples | fate |
|---|---|---|
| **immutable bytes** | media originals, ingested files, tavla's generated images, git objects | content-addressed, deduped, GC'd by mark-sweep |
| **mutable records** | chunk values, conversations, the tree, media metadata, refs, zarci's catalog | small, journaled, single-writer datasets |
| **derived data** | conversions, annotations, embeddings, indices | recomputable, never precious |

(vreji/samn/zarci's append-only series are the settled fourth — sonnerie,
sealed segments — and nothing here touches them.)

> **Bytes converge; meaning stays home; derived rebuilds.**

Immutable bytes flow into kurji, the closure anchor; every service keeps its
own journaled record dataset, because records are small and small things
federate. Nothing derivable is replicated, only rebuilt; leaves converge,
edges are the registry, mutations journal, and everything you see is a
regenerable rendering over graph + journal.

Each slepau earns its keep with the one thing that is *not* storage. chunk and
tavla anchor bytes in kurji by reference while their records stay home, so
kurji never becomes a runtime dependency for chunk serving a note — references
cross services, reads don't hop (the client resolves `/x/{id}`,
`Resolve.svelte`). Refused: chunk-values-as-blobs, tavla-conversations-as-
chunks (roles, tool calls and streaming are not an extractor's input).

## Tiers — the counter and the attic

Every media record carries a tier — as built, one `counted` bit, the wing
folded on load and never written back out (`slepau/kurji/src/db/mod.rs`'s
`MediaWire`; `docs/kurji.md` owns "The tier's two jobs"):

- **`curated`** — today's media: ticked (pre-warmed), on the counter,
  shareable, quota'd as before.
- **`kept`** — the attic: never ticked, derivables on demand only, off the
  counter — the counter's chip leaves it out, and the home view (the room's
  floor, whose question is everything) holds it. **`shared` is unreachable
  on `kept` — a refusal, not a convention**: `DB::patch_with` refuses a
  share on anything not on the counter, and `allow_public_post` can only
  ever birth `curated` records.

**Curation is a bit flip.** `kept → curated` promotes, zero bytes moving. The
attic takes no pre-warm of its own and no deletion by inference; the only
skips happen at ingest, by rule, with a receipt. **`curated`/`kept` are never
user words**: the places have names (the counter, the attic), and a UI string
that needs the word "tier" is wrong.

## The spine — what "incredibly fast and robust" concretely is

- **Blobs.** Content-addressed by full blake3, fanout dirs
  (`blobs/ab/cd/<hash>`), write-once, verified on land; the boot `read_dir`
  sweep is gone — the DB is the truth about what exists, and a stray file is
  never adopted. Small-file packing is **deferred, named**; fanout carries v1.
- **Records.** The in-memory savefile is what scale killed: the spine is an
  on-disk B-tree — redb, behind the *existing* `DB` API — with the savefile
  imported on first boot and an op-log table beside the state tables from day
  one (the history window and attic replication both read it).
- **The tree**, filesystem-shaped because it is one — never path strings on
  records: `EntryId = Proquint<u64>`, the inode, stable across renames and the
  route (`/x/{id}`); `entries: EntryId → { kind (dir|file), blob, size, mtime,
  created, provenance, history }`; `children: (parent EntryId, name) → EntryId`.

| op | cost |
|---|---|
| `stat` | one point lookup |
| `readdir` | one range scan over the parent's prefix |
| `mv`/rename | delete one key, insert one — **O(1) even for a directory of 100k files**; children point at the parent's id, which didn't change |
| dedup check | one `by_hash` point lookup, re-checked under the write lock: one blob, one record; identical bytes join that record as an owner, and a blob's bytes go only with its last record (MEDIA-1, 2026-09-07) |

**Two roots:** `hosts/<device id>/…`, provenance trees mirroring each
ingested machine's real paths (machine-written, read-only, the unjudged
backup), and **`tree/`**, the canonical tree — human-owned, writable, its
entries referencing the same blobs (hardlink semantics, content stored
once).

**The machine is a key, not a hostname.** dacru mints one Ed25519 device key
per install (its per-user data dir, `0600`, beside the session keys) and
presents it on every ingest; the machine id is a proquint of the public half
(`client::secret::device_id`). The tree slot is that id and nothing else —
**the hostname is the label**, display metadata on the machine root entry
beside its owner (the account that first ingested it) and its `adoptions` —
so a hostname change relabels and never mints a second tree. Only the owning
account may extend or adopt a tree, and `hosts/` lists *your* machines (the
read doors scope to the asker); a super-only box-wide view is named, not
built. Same key → normal updates in place: blob, size, mtime, provenance.
An unknown key meeting a taken label refuses with both roads —
`dacru ingest --adopt <name>` (the owner's explicit yes: it moves the key to
this install, revokes the old one, and journals `{at, by, from_id,
from_key}` on the entry, so a mistaken adopt is visible and re-adoptable) or
`--as <new name>` (a new tree; nothing auto-suffixes). A pre-keying tree
(`hosts/<hostname>`, no key) is claimed by its owner's first keyed ingest —
the slot moves to the id, the claim journaled — and refused to everyone
else. **Still owed, named:** an ingest never removes rows, so tombstones are
not built; rewind is built (`docs/dacru.md` §History).

**Rewind is prior pointers, never bytes.** A write that replaces an entry's
bytes — a re-scan finding different content, a restore of an older version —
pushes the state it displaced onto the entry's `history`, newest first: the
blob's address, its size and mtime, who held it, when it was displaced, and
the sealed manifest those bytes were held under. A write that says the same
thing adds no row (**same blob ⇒ no version**, mtime or provenance changes
included). The bound is the **box's, not the file's**: `REWIND_BUDGET_BYTES`
(1 GiB) of prior bytes across every entry, plus `REWIND_KEEP` (8) versions
an entry — oldest evicted first, a tie going to the smaller entry id and then
to the deeper row; **no per-file size threshold**, and a version bigger than
the whole budget is simply not kept (the live copy is untouched). Trimming
rides the tree's own flush barrier and the boot housekeeping — no timer — and
each trim journals the entries it cut, so the spine and memory agree.

**GC** is mark-and-sweep from both roots plus receipts plus the registry,
never automatic on unlink: `db::def::orphan_sweep` runs with the boot sweeps,
a blob no record holds goes only once it has sat past the history window, and
each pass writes one `media_orphans` row (found, bytes, swept, freed, the
grace). A prior version's sealed manifest is a pool mark in its own right
(`serve::Originals`, built from the tree's history), so the pool keeps those
bytes while a pointer stands and may sweep them once the box's trim drops
the last one — reachability, not a copy. **Invariant: GC's grace ≥ the
history window** (`docs/dacru.md`
§History), or a retention-window undo restores a record pointing at collected
bytes. Referenced things quietly survive their referrer's deletion; true
orphans wait out the grace, then collect. A record's own delete is the named
exception: its `tree/` names come off with its bytes (`DB::unfile`, journaled
as tree removals, so undo brings them back together), and an emptied folder
goes too, up to `tree/` itself (`Tree::prune`); a hand `rm` on the mount stays
POSIX. `hosts/` names stay — provenance, never a claim this box holds bytes.

**The birth semantic, settled:** curation is reached only by promotion or the
gallery's upload door; ingest, `watch` and progra's bundles land `kept`
records owned by the pushing user.

## The reference registry — the mega-seam

kurji's dedup already gives a record multiple owners (`add_owner`). Generalize
owner from "user" to "user *or* service claim": chunk registers as an owner of
every blob its values embed and releases when the reference goes — one table,
an existing mechanic doing federation work, with six customers: **GC** (no
owner, no tree entry, no receipt → collectable); **export closure** (one
walker follows references outward from any start); **share closure** (sharing
a note registers a scoped read grant on its blobs, so shared things arrive
whole — and the dialog *shows* the closure, "this shares the note + 2
images", or the seamlessness is a leak); **pin closure** (a pinned note's
media rides along under the same quota); **backlinks** (*which notes use this
image?* on any `/x/{id}`); **delete safety** (`rm` answers "two notes and an
album still point here" *before* acting).

**Backlinks, as built** (`web/apps/kurji/refs.js`): the inspector's "Used by"
row names **every place** a record sits, not just the notes — a note is its
title and its editor (`/app/chunk/edit/{id}`), a chat is the name tavla's
drawer gives it and the chat itself (`/app/tavla?c={id}`) — because the two
services that claim are chunk and tavla, and a count with nothing to press is
a dead end (owner, 2026-09-22: "2 places" under a record, no names, no way to
go). The row keeps the cap's promise and drops its silence: the count is every
place (`6 places`), the first four are named, and the rest open in place on
one press (the tags row's `+N`/`less`). A claim whose name the member cannot
read still gets its door and an honest label ("a note you can't see", "a chat
you can't see"). The **delete ask keeps its own question**: it names notes
only and counts the rest, because its sentence says "notes" (`named_notes`).

The registry is the **edge table of the household's graph**: an owner grants
gallery, quota and delete; a claim only keeps bytes alive and answers "who
points here" (M0d built that distinction); a tree entry is a name. Every
customer is a traversal — export outward, backlinks backward, GC
mark-and-sweep over all three, delete-safety an in-degree check — and a graph
is a data shape, not an interface. The cut is per-dataset consistent, never
transactional; owner registration keeps it bounded and repairable.

## The ingest — `dacru ingest <dir>`

dacru's inverse of the mount verb, likewise a client. All deterministic, zero
AI:

1. **Walk + hash** — parallel blake3, streamside, disk-bound.
2. **The ladder, locally.** *dedup*: content already anchored uploads
   nothing. *named-reproducible*: `node_modules`, `.cache`, `target/`, browser
   profiles, package caches, venvs — skipped **with a receipt line each**.
   *secrets*: `.ssh`, `.gnupg`, `.aws`, `.kube`, keyrings, `.env*`/`.netrc`,
   cookie jars — skips what is *not* rebuildable, because a key must never
   land on a possibly-shared node or in a model's reach; its receipt kind is
   `secret`, not `skip`. *git rule*: a clone with a remote records
   `remote + commit + dirty diff` and skips the bytes — progra upgrades this to
   native ingest, the receipt being the seam. *own-house rule*: the walk never
   enters dacru's own footprint (mountpoint, data dir, adoption trash), each
   wall matched by device and inode with one `house` receipt line; a symlink is
   recorded, never followed.
3. **The have-protocol** — POST a batch of hashes, get back the missing set,
   so a second computer's wire carries nearly nothing.
4. **Stream the missing blobs** — batched, resumable, verified by hash on
   land, idempotent by content address; a file bigger than one request crosses
   in bounded slices keeping a stable name, and resume is ask-by-sending (a
   slice at the wrong offset gets 409 with where to pick up).
5. **Journal the tree entries** under `hosts/<device id>/…`, in batches.
   This leg is also what **names** the run's records: until it lands they are
   bytes with no name and no place — counted (`facts/mine`'s `arriving`, the
   run rows) and members of no view (`docs/kurji.md`, the views seam).
6. **Write the receipt** — whole (tmp + fsync + rename), every path field
   escaped (`\\`, `\t`, `\n`) so a filename cannot forge a line in the file
   `dacru adopt` and progra both parse; readers unescape
   (`receipt::parse_unwindowed`). A takeout receipt can also carry `wall`,
   `skip` and `secret` lines, and `garbled\t<n>` when the previous manifest
   had lines that would not read.

A 1TB first ingest is an overnight job, resumable at any interruption; later
runs are incremental by the have-protocol.

## The mount — the attic in dacru's kurji room

`readdir` is the range scan and `stat` the point lookup, so the room maps 1:1.
Four roots: the **counter** (the room's records as files, placeholders
faulting in on `open()`, births through the upload door, `dacru pin` to fetch
ahead); **`hosts/`** (read-only, fault-in through the client blob cache —
*your old laptop, grep-able from your new one*, each machine under its nice
name); **the tree at the root
itself** (writable: `mv`, `mkdir`, `rename` journal tree ops, dropping a file
is a birth; `ENOSPC` and the placeholder rules inherited verbatim); **facet
views** (`kurji/by-date/`, `kurji/by-kind/`) — derived, read-only, regenerable
from lanli's annotations. Contract: `docs/dacru.md` §The mount contract.

## The funnel — inference that never visits every file

**The unit of intuition is the directory, not the file.** Dedup and
reproducible-skip remove 60–90% of the count; metadata rules place most bytes;
directory classification reads a *listing* (names, sizes, dates, never
contents) and labels whole subtrees, thousands of files per call; local
embeddings cluster the residue; per-file inference touches the last few
hundred, budgeted. The rules: **every judgment is cached by content hash**
(lanli owns the cache); **proposals, never actions** (a proposed move lands in
the inbox — accept runs the journal op, wrong is an undo); **on-demand jumps
the queue**; **tiers 0–3 run on household hardware** (`docs/talebox_plan.md`'s
landlord clause governs tier 4's cloud API).

## The seam census — interoperability, keep-earning only

A mechanic earns its keep with **multiple customers**; single-customer
abstractions are a tax.

| mechanic | customers |
|---|---|
| blob anchor (tiered media) | chunk, tavla, dacru, receipts, quota, progra-adjacent |
| reference registry | GC, export, shares, pins, backlinks, delete-safety |
| journal retention window (`docs/dacru.md` §History) | note history, trash, `mv` undo, proposal-accept; at wire length, attic replication |
| the have-protocol | ingest, dacru pins/offline closure, the app's uploads, pool blob replication someday |
| pings + service account + `/x/{id}` + Resolve | lanli, search, inbox badges; **scoped at query time** |
| one embedding space | attic organization, tavla retrieval |
| inbox contract | chunk conflicts, auth approvals, organization proposals, zarci orders someday; `Conflicts.svelte` is "the inbox" (`docs/ui/plan.md`) |

Cheap wins: **albums are chunks** (a note embedding media ids, rendered by
Resolve; kurji stays flat); **receipts are bytes** (a blob, a tree entry under
`hosts/<host>/.receipts/`, a vreji event); **quota lives at the anchor**
(`MediaStats` becomes the quota the chrome shows). Refused: a **universal
storage-service API** (the registry is a table, not an interface every slepau
implements); **the planner as a general derivable contract** (one live
customer; lift as a crate when attic thumbnails make two); **samn/zarci
hooks** (the shell's origin *can't reach their APIs* — `docs/ui/plan.md`;
zarci reaches the inbox via the telemetry side-channel the safety screen
reads, or not at all).

## Seams, per neighbor

- **chunk / tavla** — anchor bytes by reference; records stay home; tavla's
  generated images land `kept` (or `curated` on gesture).
- **lanli** — reads the anchor with the broad read-only service account,
  annotates by node-prefixed id; facet dirs and search are its visible output.
- **progra** — inherits the git receipt rule as its ingest seam.
- **vreji** — ingest runs, receipts, adopts, GC, promotions are logged events;
  "last ingest per host" is read from them.
- **auth** — attic access is the owner's; per-user roots before any sharing
  story; quotas ride the anchor.

## Persistence and replication — the honest paragraph

Attic replication — "the same op-log at wire length" — is the family data
plane: the spine journals every mutation locally, kurji's records are a pure
fold over that log (`slepau/kurji/src/db/{spine,fold,union}.rs`), folded on
every member box under `docs/replication.md`'s merge table, and original bytes
are sealed into the pool before their record commits — so a read materializes
them from this box's pool or answers a one-hop 307
(`docs/family_services.md` §kurji). **"Single-writer holds throughout" is
retired**, and a seal is a snapshot *plus the writer marks it covers*.
`Fold::fold_over` landed 2026-09-22, so `DB::trim_oplog` drops what the fold
covers. **Still owed, named: the disk-pressure trim**, and the restored spine
that installs no base until that `common/src/spine` seam closes.

## Milestones — each pays alone

All built; M0a–M3 are storage plumbing, and M5, the only research-flavored
piece, arrived holding an undo button and a budget. **M0a** blobs grow up
(fanout dirs, full blake3, boot scan retired); **M0b** the spine transplant
(redb behind the existing `DB` API, savefile imported, the mutation log riding
it — the one step that could regress a working service:
`slepau/talebox/tests/it/kurji_spine.rs`); **M0c** tiers (the `counted` field,
tick- and view-gating, the type-level `shared` wall); **M0d** the reference
registry (`add_owner` generalized to service owners, chunk registering
embedded media ids, GC counting it); **M1** `dacru ingest` (a real home dir
twice, kill -9 mid-send and resume, a receipt accounting for every skipped
byte (`slepau/talebox/tests/it/ingest.rs`, `anchor_blind_ingest.rs`); **M2**
the union, mounted (`hosts/` read path, placeholders, fault-in on open); **M2b**
the attic's web door (a read-only browser — tree, facets, on-demand
thumbnails: the planner's second customer, decided here between lift-as-crate
and a minimal resizer); **M3** the canonical tree, writable (`tree/` ops
journaled from the mount; two machines see one edit:
`slepau/talebox/tests/it/mount_tree.rs`); **M4** the deterministic librarian
(lanli tiers 0–3: EXIF dates, kinds, near-dup clusters, local embeddings; zero
LLM tokens); **M5** the semantic pass (tier-2 listing classification plus
tier-4 residue, proposals, the inbox, tavla review — only safe because the
history window's undo exists); **M6** `dacru adopt <dir>` (every byte acked,
the folder swapped for a window, originals to a local trash until confidence;
per-folder, opt-in, reversible); **M7** continuous mode (`watch` over adopted
and registered dirs).

## Invariants — what the strain test left

The 2026-08-29 stories ran under one pass rule: **a story that needs the words
"tier", "registry" or "closure" to make sense, fails.** Their findings, kept
as rules: the attic needs **M2b's read-only door** (never mass-promotion —
that re-triggers the pre-warm avalanche); **GC grace ≥ history window**;
**search is scoped at query time** (one household index, per-user
visibility); the **share dialog shows the closure**; **tier words are not user
words**; the **zarci/samn wall holds**; and **an inbox item must be
*answerable* — approve, dismiss, restore, accept**.

## Open questions — parked, not lost

- **Filename bytes** — store verbatim bytes in `children` keys, normalize
  (NFC) only for display and facet views; macOS NFD lands when its door does.
- **Small-file packing** — measure fanout first; pack only if inode overhead
  actually hurts.
- **Proposals in the mount** — an `_proposed/` staging dir humans `mv` to
  accept is filesystem-native; the inbox may be enough. Decide after M5.
- **Multi-user households** — per-user roots from day one; sharing *between*
  them is a later chapter.
- **`hosts/` retention** — in place per run (receipts carry the history) or
  snapshotted per run?
- **Whole-home adoption** — declined 2026-09-07: `watch ~` plus adopted cold
  subtrees is the posture (`docs/dacru.md` §Open questions).
