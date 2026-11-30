# kurji — the caretaker

> **Status: design settled 2026-09-08; every seam built 2026-09-08 (seams 1–7 below). Hardened 2026-09-09 — the four audits
> and their waves, folded into "Hardening (2026-09-09)" below, id by id. The bytes half landed 2026-09-11/12: every original
> is sealed into the pool, and a read materializes it or answers a one-hop 307 (`docs/family_services.md` §kurji).** The
> design answers the question `docs/lanli.md`'s shelf design had no good answer to: *who decides the shape a person's library
> renders in?* **Annotation over placement, fully committed.** The slepau it names is `media`, renamed for what it evolved
> into (seam 5); the old spelling is not read at all — a dataset name is its service's bare name (`docs/timeline.md`, the
> compatibility rule, 2026-09-26). Parents: `docs/anchor.md`, `docs/lanli.md` (meaning), `docs/dacru.md` (the mount).

**Three refusals, one per dead design.** *A bespoke taxonomy* — lanli derives
the folder structure and renders it as the mount root — dies of the rug-pull,
of two authors in one namespace, and of the empty cold start. *Commissioned
placement* puts the model's judgment in the load-bearing wall: a wrong caption
is one photo missing from a view, a wrong move is a wrong house. *The lesson
both taught:* placement is the user's; the system attaches safety, meaning and
findability to what the user's own hands did.

> **kurji keeps the records and hangs the exhibitions; lanli writes the placards; the user's hands do all the placing.**

## The mount contract — four doors, one rule

```
~/tale/
  .by-id/     the stable-address room (docs/dacru.md)
  hosts/      your machines' ingested reality, keyed by device id
  chunks/     the notes (docs/dacru.md, the chunk room)
  kurji/      the views — this document
  <anything else at the root is the user's own tree>
```

**We made four doors; every other folder is yours**, so authorship of any path
is decided by one glance. The root's free namespace is the old `tree/`
machinery (journal, clashes, multi-device merge — `docs/dacru.md`) mounted at
the root itself; the `tree/` *door* retires, because a person's tree doesn't
live in a named room of somebody else's house — it *is* the house; dropping a
file anywhere in it is ingestion, organizing it is `mv`: the user's own verbs,
and both teach lanli without lanli writing.

`hosts/` stays the honest backdoor, and its mess is **final**: no attic
promotion, no second-class tier waiting to be blessed — views see *through*
the mess, which is never homework. No door is promotable and nothing else
joins the four: a person who wants `~/research` at hand makes a symlink.

**The ingest door is where a machine becomes a tree.** Every
`POST /kurji/ingest/tree` presents the device key — id, public half, and a
signature over the run (the shape is `docs/dacru.md`'s); the entries land at
`hosts/<device id>/…`, and the hostname rides as the **label** on the
machine root entry: display, never a path. The account that first ingested a
tree owns it — only that account may extend or adopt it, the read doors
answer *the asker's own* machines, and a super's box-wide view is a possible
later door, not built. A known key updates in place (label, blob, size,
mtime); an unknown key whose label is taken refuses — "`laptop` belongs to
another install. Is this that machine, reinstalled? `dacru ingest --adopt
laptop`. Otherwise file it as a new machine: `--as laptop-2`." — and
adoption moves the key, journals the claim, and leaves the old install's
next ingest refused ("this tree was adopted"). A legacy tree named by
hostname is claimed by its owner's first keyed ingest and refused to others.
Renaming is relabelling (`dacru machines rename`): the entry stays keyed by
its id and nothing moves. **Still owed, named:** tombstones (an ingest never
removes rows); rewind is built (prior pointers per entry, `docs/dacru.md`
§History).

**A record's type is read once, from its own bytes, and healed when a later
read knows better.** The door answers the record's `_type` (`ends.rs`'s
`media_get`) — never a guess per request — so the birth read is the one that
matters: magic bytes through `infer`, not a probe (ingest keeps no ffprobe at
birth, `ingest.rs`'s `record_landed` → `db/meta.rs`'s `mime_of`). The read
steps past an **ID3v2 tag**, whose size is the syncsafe word at bytes 6..10: a
tagger can write one ahead of the real magic, and `infer`'s mp3 matcher fires
on the bare `ID3` bytes alone — which is how a FLAC was born `audio/mpeg` and
refused by Firefox (the owner's report, 2026-11-29). What follows the tag is
the type; a tag that leads to nothing recognisable leaves the sniffer's own
answer exactly as it was. A record born under the old read keeps its wrong
word until something re-reads its bytes, and a re-upload cannot fix it — the
same bytes are the same `b3`, a dedup join, never a birth. Two passes do that
reading: the probe sweep, on a visit it already owes (`db/probe.rs`'s
`probe_sweep`), and a **one-shot boot heal** for the records it will never
revisit — scoped to `audio/mpeg` alone and to records whose bytes this box
holds (a peer's record is theirs to heal), at **one 8 KiB header window per
`audio/mpeg` record, once per box**: a config row in the spine
(`sniff_generation`) remembers the sniff generation the pass ran for, so a
second boot reads nothing and a spine restored from an older head is owed the
pass again (`retag_sweep`).

The old castes die with the pen: the `curated`/`kept` tier was a meaning claim
stored as a custody fact, in the wrong service, decided by arrival path.
**"Curated" now means: in somebody's view.** Nothing else. **Curation is a bit
flip** (`docs/anchor.md` owns the tiers): the attic is unpublishable until a
hand puts it out — the record was put there by a hand, and `counted` is that
hand's fact (`PATCH /kurji/{id}`; the retired `tier` spelling still works, and
`shared` is a custody fact of its own).

## The household stance — a hash is an address, not a key

**A blake3 is where content lives, never permission to have it.** Auth keeps
real people apart, so the doors that hand out *bytes* keep the line the doors
that hand out records do (D1):

- **Joining somebody else's content costs the bytes.** The ingest tail adds an
  owner only when the door hashed what was sent *this request* and it answered
  to the name; a bare hash from a stranger is refused with one sentence —
  "Send the file itself — its name alone doesn't open it here." (`ingest.rs`,
  `a_hash_alone_is_not_a_key_to_someone_elses_bytes`).
- **Dedup is untouched.** A verified copy of content the store holds is never
  written twice: the land keeps its temp and the record joins the blob already
  there (`reposting_is_idempotent_and_dedup_adds_owners`).
- **The second-machine trick survives whole.** Both skip-unread fast paths
  (the batch door's per-part skip, the sliced door's already-home short
  circuit) are scoped to people already on the record, and `POST /ingest/have`
  answers *missing* for anything the asker doesn't own — same person, new box,
  "had".
- **The attic scopes the hash, not the row.** `list`/`stat`/`lookup` list
  every entry to anyone logged in — a path is not a secret — but a row's
  `blake3` rides only where it is already known: this person's own journal
  entry, or bytes they hold a record for (`attic.rs`,
  `listings_name_the_record_behind_the_bytes`).

**The loop is exempt, deliberately.** It reads the tree in process
(`slepau/kurji/src/derive/`, `DB::facts_page`, `Tree::readdir`) and needs every
hash it can see — the hash is how it tells a file's spots from its record. It
costs nothing: the blob door stays owners-only, and the loop reads what bytes
are *called*, never the bytes. The service account that used to be handed that
read (`lanli:read`, `librarian::is_librarian`) retired with the listener.

**One residual, named.** The sliced door's resume state is keyed by hash alone
(`ingest_<hex>.part`): somebody who knows the exact remaining bytes can finish
an upload and become an owner — they substantially possess the content by
then. Closing it needs a per-user part name, and the boot reaper's carve-out
matches that filename shape, so the two land together.

## The tier's two jobs — performance without castes

- **The meaning job — dies into a view, lossless.** `arrival {how: drop |
  ingest, batch}` is a provenance *fact* kurji keeps; the `added` starter view
  answers it — `arrival: drop` **or on the counter**. The tier was a cached
  answer to a provenance query — keep the fact, drop the cache. The two words
  fold on load (`curated` → `counted: true`, `kept` → `false`) and are never
  written back out (`db/mod.rs`'s `MediaWire`; the tiers are
  `docs/anchor.md`'s).
- **The scheduling job — survives, keyed by demand instead.** The expensive
  things were never records (view queries over in-memory maps answer in
  milliseconds at household size). **What a record costs, measured
  2026-09-09** (P10): a `Media` and its probe are ~550–900 B, every version
  embeds a whole `FileMeta` in its `VersionInfo` (~350–450 B each) — a record
  with its thumb ladder is **1.5–2.5 KB**, and 300k are **200–400 MB**;
  the sealer pins a whole-DB JSON export in memory between checkpoints
  (`common/src/spine/seal.rs`). **Both fixes are parked, deliberately:**
  slimming `VersionInfo.meta` and boxing `Probe` (kurji's own, an afternoon),
  and streaming the sealer's base (not kurji's — `seal.rs` is every service's
  sealer) — a real box short of memory un-parks them.

Conversions and cache bytes follow **visibility**: thumbs on first request,
cached under a name derived from the *record and the version asked for*, not
the bytes (`VersionReference::filename_out`; the originals are
content-addressed, the derivatives aren't — D6, parked below); pre-warmed only
for what a view renders, a mount faults in, or a drop brings in (seam 1); the
probe reaches everything eventually, budgeted, attention-first; the cache dir
evicts by LRU.

**A sound's cell asks its poster whatever its arrival was.** The policy
pre-warms an audio record's waveform-or-cover for every row a page renders
(`db::INITIAL_VERSIONS`'s `audio` line, `socket::prewarm_page`), so the wall
asks that same rung — on the counter or not — and an imported album shows its
sleeves (`lens.js`'s `poster_cell`). It is the one kind whose attic cell has
no thumb door behind it (`attic::thumb_version` answers `None` for audio),
and the one whose dense cell keeps the gallery rung: a waveform is a
whole-track decode, so a second small rung would be a second decode for a key
nothing pre-warms. Before this the box built a picture for every ingested
recording and no cell asked for it (the owner's report, 2026-11-23).

## Views — membership, layout, fence

```
view = membership   a query over everything kurji keeps
     + layout       how it renders — abstract, two renderers
     + fence        its accumulated human words
```

**Membership** is a filter over the whole corpus — kinds, dates, people,
events, labels, captions, seen text, told words — offered **in the user's own
vocabulary**. Filters **stack and compose** (`all of / any of / none of`, one
level of nesting), small enough to render as three words in a UI and a flag in
a grammar; the fence's drag-outs are a built-in `none of`. Membership may hold
the user's real **folders (real tree paths, held whole), by reference**:
`quantum/` is that folder, whole.

**Settled by seam 2's build:** an entirely blank membership (no groups, no
folders) means *everything*; the moment anything is set, the groups answer
only what they say, folders unioned on top — else a `research/`-only view is
indistinguishable from "the whole corpus, plus that folder". **Layout is a
spec, not a place:** `flat | by-date | by-person | by-kind | group-by-<label>
| tree`, plus a naming scheme; `by-date/` is `view(everything, layout:
by-date)`.

**§The starter set.** The first time a person touches their views — the
listing *or* a create — they get three views, and that is all: the room's own
`library` (below) and the two worked examples, **added** and **recent**.
Nothing is marked as a worked example: a view is a view, editable and
deletable like any other, and **nothing upgrades anything** — a box is minted
with this shape, and an older box's stored views stay exactly what they are,
under whatever names they hold. **added** is `arrival: drop` **or on the
counter**, the hand's two ways in ("people" was a typo for a view nothing
mints). **recent** is the rolling thirty-day window (`Window::D30`), rendered
`by-date`. The mint is `DB::mint_views`, one pass over one list: the home
view first, then the two examples — and a person who already holds a view of
their own still meets the home view, and nothing else. The room's floor is
the home view — everything the owner holds, the attic included — and "on the
counter" is an ordinary chip (`Filter::Counted`, `docs/room.md`), never a
listing of its own.

**The room's own view — `library`, built 2026-09-22.** The owner's ruling:
*the Library is an ordinary stored view* — the blank question saved. Every
owner has exactly one **home view**: `root: true` (`View::root`), named
`library` (`HOME_VIEW_NAME`, lowercase — the name is the dirname under
`kurji/`), content `Membership::default()`, `flat`, given names, newest first,
no fence, minted by `DB::mint_views` the first time this
person's views are asked for **whether or not they already had any**; nothing
is promoted into it. The flag, never the name, makes a home view: `clean_name`
only trims, so a person's own view called `library` keeps its question and
stays deletable, and the mount disambiguates the second dirname like any clash
(`library_<id>`). It cannot be deleted: `DELETE /kurji/views/{id}` answers
**`409`** — *"That's the room's own view — it stays."*

**The fence** is the view's corrections, four verbs — `in`, `out`, `unin`,
`unout`. A drop in is a told that makes the filter true; a drag out is a
negative told (exceptions matter as much as additions); a filter a drop can't
make true — a date range over an undated file — refuses with a sentence, never
silently lies, and `out` subtracted last works for every kind. `in` is a
receipt, not an exemption — the drop first says a word in the person's own
voice that makes the question true, and only then records the drop, which is
why a drop re-asks the question and is refused when the question still says
no. That is why the edit generation guards the adding half only.

**The question is the whole rule** (2026-09-22). A view holds exactly what its
membership answers, minus `fence.out`; no filter is above another, not even
the fence — `fence.in_` is the **record** of a drop (the told behind it, the
sentence the person got, `unin` to take it back). Every surface —
`resolve_view`, the mount, the room's grid, its head, the rail's count line,
the shelf's card — counts that same set.

**A record the box can't describe is not a member yet** (2026-09-26). An
ingest sends its content first and its paths last, so in between a record is
bytes with no name and no place — **crossing**, not membership. It is counted
by `facts/mine`'s `arriving` and by the run rows' `crossing`; no view holds
it, no count, page or edge includes it, and it joins the moment its tree leg
names it — the same view, a count one higher. **A drop is never crossing**: it
carries its filename at the door, and a nameless record that never arrived is
not waiting on a leg either. One predicate, one home
(`Media::still_arriving`, `slepau/kurji/src/db/mod.rs`), read by the resolve's
last word, so the count and the page can never disagree about it.

**…and a made thing is never that shape.** The box files a picture it drew for
a member through the same door a hand uses (`POST /kurji`, with that member's
own token; `slepau/tavla/src/tools/kurji.rs::keep`), carrying its name in the
`Content-Disposition` and its moment in `X-Taken` — so the record is a **drop**:
theirs, named, on the counter, dated at the told rung, `facts/mine`'s to list
and the room's to draw. That is the invariant, not a coincidence of two callers,
and it has a cell at the door (`ends.rs`,
`a_picture_filed_for_a_member_is_on_that_members_wall`) plus the pixels lane's
`--flow kurji-arrival`, which lands one in exactly `keep`'s shape and asks the
open room for its tile. What is *not* promised here is freshness: the room pulls
one snapshot a session and re-pulls on the box's pings (`docs/room.md` §2), so a
record whose ping a room never heard is on the wall at that room's next pull.

**The reading is pinned by one corpus both languages answer to.**
`config/view_membership_vectors.json` is the membership's
`config/note_vectors.json`: cases of records, a question, the stub librarian's
answers and the held set, run by the server's own resolve (`db/parity.rs`,
`DB::resolve_membership` / `DB::resolve_view`) and by the room's sweep
(`web/apps/kurji/parity.test.js`, `sweep`/`sweep_cold`). A case either answers
— both sides produce exactly its held ids — or declines, and then neither may
produce a number. The fixture is the matrix (every filter kind, both folder
lists, the fence subtraction, every word a newer box can write), and constants
that exist twice (a window's span, a detent's floor, a `near` seed's own cut)
are pinned **by behaviour**, with a record on the edge and one just outside;
`Near::cut`, the one copy a kurji runner cannot see move, is asserted against
the corpus's own cut table in lanli's test.

**The write-semantics table.** *A drop-in is a told, and a told can only
assert what a person could truthfully say — judgments and names are tellable,
facts about how bytes arrived and what they are are not.*

| filter kind | a drop in means | a drag out means | when it can't |
|---|---|---|---|
| label / tag | a told: this wears that label | a negative told (the fence's `none of`) | always invertible |
| event | a told: this belongs to that event | negative told | always invertible |
| person | a told-name on the record ("Rosa is in this one") | negative told | invertible today by name; the face half waits on `docs/faces.md` |
| caption / free text | **not** invertible — a text match can't be forced without writing words nobody said | negative told (exceptions always work) | refuse, offering the label: "I can't put words in it. Want to tag it *wedding* instead?" |
| seen text / told words | same as caption | negative told | same refusal |
| date range | only via a real date — EXIF, or the person typing one | negative told | refuse with the field: "I don't know when this is from. Give it a date and it lands." |
| kind (image/video/document) | **not** invertible — a drop can't change what a file is | negative told | refuse plainly: "That's a PDF and this view is photos. It'll stay where you put it." |
| arrival (`how`, `batch`) | **not** invertible — provenance is a fact kurji keeps | negative told | refuse: "That's how it arrived; I can't rewrite that." |
| folder by reference | a real `mv` into that folder — the user's own verb, not a told | `mv` out, likewise | refuse only if the path is not writable |
| `near` | **not** invertible — closeness is worked out from the bytes, like a thumbnail | negative told (exceptions always work) | refuse, offering the tag: "I can't put something *near* a thing. Tell me a label or an event and I'll find it that way." |
| shelf | a told: this pile sits on that shelf | negative told | always invertible — a shelf is a judgment |
| machine / clock | **not** invertible — a fact about how the bytes arrived | negative told | refuse, naming the taken date, which *is* tellable |

Two invariants fall out, both tested (`db/views.rs`): **a drag-out always
works** — every kind's negative told is legal, always, because a view the user
can't take something out of is a view that lies — and **a refusal names the
door that works**, never "unsupported filter": show that sentence as it is
given. `POST /kurji/views/{id}/fence {in, out, unin, unout}` is the door: a
drop-in runs the table per filter, writes the told it needs through kurji's
`POST /kurji/correct` **as the person** (their own token, never kurji's service
identity), and only then joins `fence.in_`. The told is a fact of record
*before* that commit, so the very next resolve already holds the file. A label
rides across as a *label* (`POST /correct {b3s, text, label}`), not only as a
sentence: **a label is always invertible** on a box with no model, but only if
it was said as a label; a shelf rides across as a `shelf` for the same reason.
A folder-referenced view refuses a drop outright: entering it is a real `mv`.

**The door says nothing it can't stand behind** (S2). Saying a told and
writing the fence used to be two steps with an open gap, so a view that moved
mid-flight got words written in the person's own voice that nothing ever
unsaid. Four changes close it:

- **A view carries an edit generation** (`View.edits`, bumped by the one door
  every write goes through). `DB::fence_plan` hands it back;
  `DB::fence_commit` refuses a stale one
  (`a_stale_fence_plan_refuses_instead_of_applying`); since 2026-09-23 that
  refusal is the *adding* half's alone.
- **Every membership write too** (2026-09-23): `PATCH /kurji/views/{id}` takes
  `at` — the `edits` the question was written from — and a view that has moved
  refuses the whole write with `409` and `VIEW_MOVED`; the room's 800 ms
  autosave sends the generation of the record it holds, a `409` re-reads and
  says so, and no `at` is an older client, last-writer-wins. `View.clock`
  rides the record too (a date filter's own clock still wins).
- **A stale commit is a `409`** — "The view moved while we were asking — try
  again." — a *conflict*, not a missing view.
- **Tolds already said are taken back** through the same `/correct` door;
  where no inverse exists the failure is logged loud with the view id and the
  told's text. **A flow dropped mid-told — the route's timeout, a closed tab —
  takes them back too**, from a task of its own
  (`a_dropped_fence_flow_still_takes_its_tolds_back`).
- **Every verb refuses per id, and neither side grows forever.** A drag-out
  for something not yours or not there, an `unin`/`unout` for an id on neither
  list, an id past the **4096**-per-side ceiling: all come back in `refused`
  with a sentence. Drop-ins are capped at *plan* time.

Gates: `a_refused_commit_unsays_its_tolds`,
`fence_ids_that_arent_yours_dont_land`,
`slepau/kurji/src/db/views.rs:a_stale_patch_refuses_instead_of_replacing_a_newer_question`,
`slepau/kurji/src/views.rs:a_stale_patch_answers_409_and_leaves_the_newer_question`.
**An unchanged save is not a write, and an undo is never stale** (2026-09-23,
ratified 2026-09-26): a `PATCH` asking for what the record already holds
writes nothing — every named field compared structurally — bumps no `edits`
and pings nobody, and the `at` guard still runs first, so a *stale* body is
refused `409` whether or not it is unchanged. The fence's `at` guards the
adding half only: `out`, `unin` and `unout` erase from the view's own record
and apply against whatever it has become, while a call carrying `added` ids
and a stale `at` is refused **whole** — one gesture is one plan. Gates:
`an_unchanged_patch_writes_nothing_and_leaves_the_generation`,
`a_stale_drag_out_still_lands`, `a_stale_commit_that_adds_is_refused_whole`,
`a_failed_tell_does_not_take_the_drag_out_with_it`.

**The view contract** (ratified at seam 2):

| field | meaning |
|---|---|
| `owner: UserId` | views are one person's; the scoping invariant holds — every read and write is owner-checked |
| `id`, `name` | the id in every route; the dirname under `kurji/` (the mount disambiguates a clash) |
| `membership` | the question: `all_of` / `any_of` / `none_of` groups plus `folders`, one level of nesting |
| `layout` | `{shape, name}` — a spec, not a place |
| `order` | `newest` or `closest` — part of the question, remembered |
| `clock` | the fallback clock when the membership names none; a date filter's own clock wins |
| `fence` | `{in_, out}` — the record of drops, and the exceptions |
| `edits` | the edit generation every write bumps |
| `created`, `root` | whole seconds; the room's home view |

| door | what |
|---|---|
| `GET /kurji/views` | the asker's views, whole (they are small); mints the home view, and the starters for a person who has none |
| `POST /kurji/views` | `{name, membership, layout}` — mint |
| `GET /kurji/views/{id}` | the view + `count` — `null`, never 0, when a meaning filter can't resolve |
| `PATCH /kurji/views/{id}` | edit; carries `at`, the generation the question was written from |
| `DELETE /kurji/views/{id}` | `409` for the home view, ordinary otherwise |
| `GET /kurji/views/{id}/paged?after=` | one page of members, the cursor shape every page walks |
| `GET /kurji/views/{id}/edge` | `{in, close, near, reason}` |
| `POST /kurji/views/{id}/fence` | `{in, out, unin, unout}` |
| `POST /kurji/views/counts` | retired 2026-09-26 (item 6) |

**§Who resolves what.** Meaning filters — `label`, `person`, `event`, `text`,
`shelf`, `near` — are **resolved by the library's tables, in process**
(`db::views::lanli_resolve` is a call into `lanli::db::DB`) and come back as
ids scoped to the asker; kurji intersects/unions per the group and applies the
fence. `kind`,
date range, `arrival`, `batch` and `machine` are kurji's own, and
`Filter::is_local` is a positive list: a filter this build can't read never
falls through. Each answer is **scoped to the asker's token**, like
`/kurji/search` and `/kurji/about`.

**What must not happen.** A view that cannot resolve its meaning half says so
— `count: null`, never 0, `complete: false` with the reason — **never a
plausible subset**, never a silent lie. A view renders; it doesn't take drops
or make room for a hand-made subdirectory: `mkdir`, `create`, `unlink`,
`rename` into a view's directory answer `EPERM`, with the sentence naming the
fence. And **with exactly one view, `kurji/` *is* that view** — but never when
that one view is the home view, the room's floor, not a person's choice.

### Two renderers, one spec

| | dacru (the mount) | the web UI |
|---|---|---|
| `research/` — folders by reference + strays | referenced folders render as pass-through subtrees (writes land in the real place — `.by-id/`'s trick); strays as files at the root | folder cards that open; file rows beneath |
| `wedding/` — flat, `name: datetime`, `group: by-month` | `2024_08/2024_08_01_12_01_01.jpg` — extension kept, collisions take `_2` | a photo grid with month section headers |
| drop in / drag out | `mv` in, `mv` out | drag in, drag out |
| the honesty line | the view dir's status file: how many are in, and why the view might be short | one quiet line on the view's page |

**Filenames** derive from **immutable facts** (the datetime a person means),
extension kept, **collisions taking `_2` before the extension**: **two files
that land the same second take a plain `_2`, `_3`, …** — not a hash tiebreak,
which an earlier draft promised and no renderer ever built
(`dacru/src/kurji.rs`,
`datetime_names_are_fact_derived_and_collide_with_a_plain_number`).

**Layout parity, spelled out 2026-09-09** (S3/S1). "One spec, two renderers"
was true of *membership* from the start — one `DB::resolve_view` behind both
surfaces — and loose about *grouping*; it is written down now, both halves
brought to the same words:

| layout | dacru (the mount) | the web UI |
|---|---|---|
| `flat` | no subdirectories | one long list |
| `by-date` | `YYYY_MM/` subdirectories | month headers, newest first |
| `by-kind` | the record's own kind word, the eight | the same eight, in the same order |
| `by-person` | one `ungrouped/` bucket | a section per person named, the rest in `ungrouped` |
| `group-by-<label>` | one `ungrouped/` bucket | has-it / hasn't, `ungrouped` when nobody answered |
| `tree` | real directories, folders merged by name (built 2026-09-25) | the grid's own Tree (`tree.js`) |

Three rules hold it together. **The eight kinds are one vocabulary** —
`smuni::rules::kind_of_parts` decides them, `KindFacet::word_of` puts the word
on a facts row, and both surfaces bucket by that word (the mount's
`Record::kind_word`, the web's `KIND_FACETS` and `views.js`'s `sections_of`);
it needs no librarian, so it cannot degrade. **A degrade is visible**: where a
surface can't draw a grouping, its members land in one bucket the other spells
the same way (`ungrouped`), and the room renders one line saying why
(`views.js`'s `layout_notice`, `Room.svelte`'s `layout_note`). **A layout the
renderer has never heard of draws flat and never fails**: an unreadable word
parses as `Shape::Unknown`, the views list is parsed per item, and one hostile
or newer view can never take the whole `kurji/` tier down
(`client/src/counter.rs`, `one_unreadable_view_doesnt_take_the_list_down`;
`dacru/src/kurji.rs`, `an_unknown_layout_renders_flat_never_eio`,
`kind_buckets_speak_the_eight_words`, `an_unshaped_group_lands_in_ungrouped`).
`tree` is offered in the builder because both renderers really draw it (item
5).

### Honesty — a view that can't lie about its edges

A silently incomplete wedding album is worse than none. Every view carries its
edge: **"212 in, 9 more look close"** — the near-misses one confidence band
out, on a pull surface (the view's page, its status file), **never a badge,
never a count that nags**. **Reviewing lives in the builder and nowhere
else**: while composing or editing, the near-misses sit right there — one tap
in, one tap out, each a fence told; once built, a view never asks, never
interrupts, never counts at anyone. There is no separate review room. `GET
/kurji/views/{id}/edge` answers `{in, close, near, reason}` (`DB::view_edge`).
**One band out, per filter kind:** a date range's is real days past either
bound (a week), purely local; a label, event or person's is a plain text hit
on the same word through the library's weaker `Text` filter (one extra
in-process walk, no new door); kind, arrival and batch carry none — a file either is a
photo or it isn't; free text has none beyond itself. `/edge` is REST and the
mount never dials it: a view's `.status` file carries the other half — how
many are in, and, when the answer came back short or unranked, why — so a
caller can tell "nothing is close" from "I couldn't ask"
(`views::tests::an_edge_that_cant_ask_says_why`).

### Where views are born, and live

Composing a view needs live counts and the corpus's own vocabulary — a web
surface, inventory-first ("3 people named, 14 events guessed, 61 things that
look like invoices"), live preview as filters stack. Using a view is
universal: the mount renders every view as a directory, `dacru view` lists
them, and a terminal-born view (a small query grammar, later) is a seam.

Paths: `kurji/<view>/`; the home view is a path like any other —
`kurji/library/`, wherever its owner renamed it to. **With exactly one view
the level used to collapse**: `kurji/` *is* that view — an affordance for a
lone view a person *made*, and it never fires for the home view
(`dacru/src/kurji.rs`'s `collapse_root`), minted for every owner whether or
not anyone chose it; in practice the collapse is retired by the home view's
arrival. One cheap bonus: **`kurji/search/` resolves and never lists** — `ls
kurji/search/dog/` materializes a transient view of the query `dog`, but `ls
kurji/` never shows `search/` and no state outlives the readdir.

**Views are the sharing unit.** "Grandma gets `family photos`": a view shared
is a scoped, living window — never a copy, never a folder handed over.

### What the builder wanted and the grammar can't say (found 2026-09-08)

Eleven things the felt-first builder wanted — each with its ruling, its witness, and what shipped unless said otherwise.

**0. The wipe the list didn't see, closed first.** One view carrying a filter
type the running binary didn't know used to **reset the box's whole view set
to empty** (`K_VIEWS` is one JSON blob). `Filter` now carries a hand-written
codec over a private wire mirror, and anything unreadable — a filter type, a
kind, a clock, a window, a detent, a shelf, a seed — resolves
**honest-absent**: never vacuously true, never silently dropped, never a
reason to lose the view it sits in; a layout is the one exception and degrades
to `flat`. Since 2026-09-23 an undecodable view's **JSON is kept, by id**
(`DB::unread_views`), every unknown word rides inside its variant
(`Window::Unknown("45d")`). Gates:
`slepau/kurji/src/db/spine.rs:an_undecodable_view_survives_a_later_write`,
`slepau/kurji/src/db/views.rs:an_unknown_window_keeps_its_words`,
`slepau/kurji/src/db/views.rs:an_unknown_seed_keeps_the_json_it_came_in_as`,
`slepau/kurji/src/db/def.rs:one_undecodable_view_does_not_cost_the_savefile`.

**1. A window rolls.** `Filter::DateRange` gains `within` (`"7d" | "30d" |
"90d" | "365d"`), resolved at read time, never at mint time; set, it wins over
`from`/`to`. `DB::mint_views` gives *recent* `within: "30d"`, so the window
rolls at every read. A trip *is* a
real range.

**2. A date filter names its clock.** `taken | created | mtime`, absent
meaning `taken`. There is deliberately **no ladder inside a filter** — a
ladder makes "when do I *not* know?" unanswerable; an absent date still isn't
in a range, but it is no longer invisible.

**3. A shelf and a machine.** `Filter::Shelf(keep|tuck|system)` resolves
through lanli, because it is a judgment ("keep the build output out of this
view"), so a drop into a shelf view is a told and `POST /correct` grew a
`shelf`. `Filter::Machine` reads the tree's own `hosts/<machine>/…` keying as
a range scan per named machine per resolve — the same bytes live on several
machines, and `tree_mut()` has four callers, so no index has a chokepoint.

**4. Eight kinds, one classifier.** `Filter::Kind`'s five buckets become the
record's eight: `KindFacet` gains `text`, `archive` and `code`, and stops
deciding them itself — it calls `smuni::rules::kind_of_parts`, the one
classifier the whole house shares, so `kind/code` means one thing everywhere.
`other` means *other*, not *unclassified*.

**5. `tree` is a layout — on the wire, and in both renderers.** `Shape` gains
`Tree`; a `tree` view's paged rows carry the `paths` the snapshot's
`facts/places` door names (the same `DB::place_facts_of` reading, so the two
surfaces cannot disagree). The web draws it (`tree.js`, `TreeBox.svelte`); the
mount renders it as real directories (`dacru/src/kurji.rs`): boxes keyed by
the lowercased name chain, folders merged across machines, corridors skipped,
loose cells at the view root — nothing folded away, because a mount that hid a
member would be lying. The picker says a *list* can't draw a tree and promises
the grid **and** the mount.

**6. Live counts, one door** — `POST /kurji/views/counts` took `{membership,
candidates, buckets?}` (a candidate's `count` scoped to every dimension but
its own, `add` for what it would let in, `null` with a reason for a chip lanli
couldn't answer). **Retired 2026-09-26 (the owner's ruling):** it had no
client caller — the rail prices its own chips off the sweep (`docs/room.md`
§4) — and it could disagree with `resolve_view`, because it priced the
membership alone: no `fence.out`, no `folders_out`. *A view's price must be
its resolve.*

**7. The rule labels — a bug, fixed.** `camera`, `screenshot`, `whatsapp` and
`download` reach the index at last, at score **1.0**: a rule is deterministic,
and nothing is more certain. `smuni::rules::judge` had been writing them onto
`Facts.labels` every sweep and nothing read them, so the highest-volume
meaning on a model-less box was invisible to every view.

**8. A filter is a score.** lanli's label and event maps are scored, the
render keeps everything, and the *reader's* floor decides: **certain · likely
· maybe** (0.80 / 0.60 / 0.01), named by outcome, never shown as a number.
Absent means `likely`, exactly today's gate; two things that must both hold
are worth the weaker of them: min of max. Events and parts' labels, once filed
with **no confidence check at all**, now obey it. And **Per-record *strength*
is still never invented** — it is read, not derived: `GET /kurji/marks` ships
the librarian's own scores to the room (`docs/room.md` §2), floored exactly
where the server floors them; no such number rides a paged answer.

**9. Order is part of the question.** `Presentation` says how the matches are
grouped; `View.order` says what comes first — `newest` or `closest`, part of
the question and remembered, never a side effect of tapping a chip (defaulted,
so every existing blob loads). `closest` is not the gate: membership stays
min-of-max and this field touches none of it, and with nothing to be close to
the mode is disabled rather than silently equal to `newest`.

**10. "Like this".** `Filter::Near { seed, threshold }` — seed an item, a
word, or a whole place — resolves through the library's scored members walk
(`POST /kurji/members` is the door); the
answer carries `near_capped` beside the sets, true when the
per-request scan cap cut the walk (kurji reads the ids and drops the flag
today); a word is **embedded, never looked up**. One number cannot serve all
three seeds, so the default follows the seed kind and `threshold` overrides; a
**detent is not a threshold** (a detent is confidence in a judgment, a cosine
is a distance), so `near` carries a threshold alone, and `Filter::floor()`
answers `0.0` for a `Near` — a detent floor would have cut every word seed's
members. Colour needs a basis that never moves, and **an anchor is just an
embedded phrase** (`embed("music and audio")` is the same floats on every box,
forever), so the legend printed once stays true by construction; hue is the
dominant anchor, chroma the purity, disagreeing folders go grey.

**11. Closeness, once the vector is per record.** The per-record vector
carries the name, the folder's own words and the kind beside the meaning it
shares, so two records with the same labels are no longer the same point; the
recipe is a version contract and the sidecar's key carries its version.
Membership is `resolve::gate_scores` (min of max), rank is
`resolve::rank_scores` (the weighted mean) — two named functions with a test
that makes them disagree about who comes second; same inputs, two reducers,
and only the rank may move the grid — a literal hit is a floor, never a clamp.
`DB::closest` loosens every clause to the widest detent and answers a
**union rank, never a gate** — the floor is coarse recall and the rank is the
real answer (*guitar* needs above 0.170, *grandma* at or below 0.131).
`Order::Closest` gets its number in process from `DB::closest` — `{closest,
near_capped}`, a true flag meaning the rank is over what the cap reached —
computed once per page with no lock held and applied as a **stable** sort over the membership already
decided: a member lanli says nothing about is *unranked, not last*,
and with nothing to be close to, or no vector to rank by, the page falls back to
newest **and says so in the answer**. `/members` answers an empty set both for
"nothing is like this" and for "I never found the thing you pointed at": a
seed naming a file this box doesn't have is `complete: false` with a reason,
never a zero.

**The correlation slider's ground (2026-09-22 recon, used 2026-09-23).** A
`near` word clause already is a per-word score list: one `POST /kurji/members`
with a word seed answers `[[media id, cosine], …]` for the asker
(`snapshot.js`'s `lanli_clause`). The island asks `near` at `threshold: 0` —
the widest cut — so the view editor's Words strip slides the cut locally with
no new ask (`web/apps/kurji/correlation.js`). The honest gap: the client can
only *guess* a name-literal lift, and a record with no vector is simply absent
with no word about why — the door ask the next wave owes is one flag on `near`
that names the family and the missing.

## What lanli is, under this design

lanli's engine survives whole — the floor, groups by provenance, evidence, one
judgment per group, told, the scoping invariant, every cache rule
(`docs/lanli.md`) — and kurji's loop runs it. What changes is where its output lands: **lanli writes
placards, not shelves** — the division that keeps lanli a placard-writer. Its
meaning — kinds, dates, people, events, labels, captions, transcripts,
`when_guess` bands — becomes the vocabulary kurji's views filter by. The
librarian still never asks, never moves, never notifies; now it also never
*shapes*.

- **The device profile.** `hosts/<machine>` is already a group; its judgment's
  `what` is the machine's profile ("a personal dev laptop, photos and tax
  paperwork, active 2014–2019"), and mtime recency curves per subtree join the
  evidence as rhythm. `GET /devices` (`lanli/src/profile.rs::device_profiles`)
  answers every machine the asker owns any of — `{machine, what, shelf, label,
  when_guess, rhythm}` — from the judgment cache and `crate::rhythm` alone (a
  plain `active <year>` line off `Facts::mtime`); a told targeting the
  machine's group id reaches its prompt through seam 3's correction mechanism
  (`judge::canonical_input`'s `told:`).
- **The person profile.** Told facts about the *person* — how they want things
  filed, named, dated — brief every judgment, and tavla reads the same profile
  into its context; the register is kurji's now (told data: non-regenerable, a
  row in the library store, author-deletable), tavla consumes. `POST /profile {text}` / `GET /profile` /
  `DELETE /profile/{id}` (`lanli/src/profile.rs`, `ProfileNote`).
  `judge::canonical_input` carries a `profile:` line per distinct thing an
  owner has said, newest first, capped like `told:` — evidence, never an
  instruction (`judge::SYSTEM_PROMPT`). `JUDGE_VERSION` is v6, and nothing
  older stands: a bumped contract's answer is re-asked, never borrowed (the
  compat sweep of 2026-09-26).
- **A small vocabulary door rode along**: `GET /vocabulary`
  (`resolve.rs::vocabulary`) answers every label/person/event name with a real
  count, scoped to the asker, from the index and `told` alone — one `{filter:
  {type, value}, count}` row per name, the shape `web/apps/kurji/views.js`
  renders (`inventory_line`). Never a model call.

## The loop is kurji's — what that costs

The librarian's loop is a kurji task (`slepau/kurji/src/derive/`), and three
costs came with the move, taken deliberately rather than discovered later:

- **kurji is the fastest-changing binary.** A prompt or a budget change
  restarts the door that serves the family's photos. That is cheaper than a
  second process whose only job was to be restarted on its own.
- **The queue must not starve.** A derivation round takes exactly one
  conversion slot (`DB::derive_in_flight`), so a box busy converting keeps
  serving; the budgets are `kurji.{looks,judgments,hearings}_per_task`.
- **One failure domain.** A wedged model call is the task's own deadline
  (`derive/pass.rs::REQUEST_SECS`), never a stall behind a media door: the
  bytes a task reads are local, so there is no door left holding open.

## The watched home — churn discipline

`dacru watch ~` makes the corpus a living thing, and two guards keep it from
flooding meaning-spend (dacru's skip ladder already guards the byte-spend at
the door), both in the loop (`slepau/kurji/src/derive/pass.rs`, `sweep.rs`):

- **Evidence waits for stillness.** Every save is a new blake3; no look, read
  or listen is spent on a hash younger than `SETTLE_SECS` — one knob, shared
  with the arrival settle line (`crate::arrivals`; `pass::settled`). The gate
  reads `Facts::mtime`, not `created`: `created` is when kurji's *record* was
  made, while `mtime` is the source machine's own report, so an old drive
  settles on arrival and a running build's output never does. Applied to every
  evidence queue and to `judge_pass`'s per-group wants-check (any member still
  young holds the group back); a fact with no mtime is never gated, and the
  floor still renders new content instantly.
- **churn queues last.** A path that changed five times today is the desk, not
  the library; it goes to the back of the evidence queue and the front of
  nobody's. `DB::mark_churn` (`lanli/src/db/grouping.rs`) fingerprints every
  group's member set once a pass and counts how many times it's changed since
  midnight UTC — runtime-only, like `Patience`: a restart forgets today's
  count.

Gates: `derive::pass::tests::a_look_waits_for_a_young_mtime_to_settle`,
`derive::pass::tests::a_group_with_one_young_member_waits_to_be_judged`,
`derive::pass::tests::a_churny_group_queues_behind_a_quiet_one_even_though_it_would_win_on_size`.

## Seams — each pays alone

1. **The corpus widens.** kurji keeps records for everything the pool holds,
   not just gallery kinds; the `curated`/`kept` tier retires from the record —
   the `added` starter takes its meaning job, demand-driven conversion its
   scheduling job. Gate: a whole-home ingest leaves the gallery view identical
   and mints zero thumbs until a view or mount asks. **Amended:** a page of
   facts is an ask (`GET /facts/mine`'s rows queue the thumb door's own small
   rung for the ids about to render — `attic::prewarm_thumbs`, only what is
   genuinely missing, bounded by the page), and a drop is its own demand
   signal (`media_post` queues the record's own `INITIAL_VERSIONS` rungs
   through the same one door, `socket::prewarm_page`); the ingest door
   (`/kurji/ingest/*`) is unchanged.
2. **Views stand up.** membership + layout + starter set, read-only: the UI
   builder with live counts, the socket door dacru renders from. Gate: the
   wedding view and the research view render in both surfaces from one
   definition — one `DB::resolve_membership` behind a socket and a REST
   handler
   (`socket.rs::the_socket_and_the_rest_door_agree_on_one_views_definition`),
   joined by `the_socket_and_the_rest_door_agree_on_a_meaning_view_too` (one
   label view through `views_get` and `views/{id}/paged`, the same membership
   from both). A librarian that can't answer is a different failure than one
   that can:
   `views_get_members_are_honestly_absent_when_meaning_cant_resolve`,
   `a_view_needing_a_down_lanli_answers_honestly_incomplete`.
3. **The fence.** Drop-in/drag-out as tolds, refusals with a sentence, the
   honesty line. `DB::resolve_view` answers `DB::resolve_membership` minus
   `fence.out`, so a mount and a web listing can never disagree;
   `DB::fence_plan`/`DB::fence_commit` are the verbs (`DB::fence_view` the
   wrapper), `DB::view_edge` the honesty line. Every meaning filter is resolved
   in process *before* a DB lock is taken
   (`views::lanli_resolve`, a call into `lanli::db::DB`), and a drop-in's told is said between plan and
   commit with no lock held. Gates:
   `a_drag_out_always_works_and_survives_a_resweep`,
   `an_undated_drop_into_a_date_range_view_refuses_politely`. Rebuilt per S2,
   ruled 2026-09-22 (the question is the whole rule: `fence.in_` is a record,
   never membership) and 2026-09-25 (a dropped flow takes its tolds back —
   `views.rs`'s `Escrow`; `a_dropped_fence_flow_still_takes_its_tolds_back`).
4. **The mount renders views.** `tree/` retires into the root; views render
   under `kurji/`; the single-view collapse, both forms resolving. Gate: a
   fresh mount lists exactly four doors, and the user's root folders ride the
   old tree machinery unchanged (`docs/dacru.md`'s "The mount contract").
   Second half: every view renders as `kurji/<view>/` — group layouts as
   subdirectories, `Datetime` names off immutable facts with a plain `_2` on
   collision, `.librarian` and a status file per view root — proven in-crate
   against a fake wire (`dacru/src/kurji.rs`'s views-tier tests); a real
   kernel mount is still the only thing that can prove the FUSE wiring.
   `by-person`/`group-by-<label>` degrade to one `ungrouped/` bucket until
   dacru has a meaning door of its own; `by-kind`'s buckets speak the eight
   kind words, a layout this build can't draw lists flat instead of failing
   the tier, and `.status` renders the paged answer's reason.
5. **The rename.** `media` → `kurji`: the crate (`slepau/kurji`), the web app
   (`web/apps/kurji`, its parcel target and island-registry entry), the config
   folder (`config/kurji/`), the routing table's entry, the door's label, and
   the env prefix (`MEDIA_DB_PATH` → `KURJI_DB_PATH`; `MEDIA_MEDIA_FOLDER` →
   `KURJI_MEDIA_FOLDER`). **`/kurji/*` is the only prefix** — no alias, no
   deprecation window, no `/media/*` still answering quietly. **The one
   casualty, named (S7):** a `/media/<id>` URL a person typed *into a note* is
   content, not a route, and those 404 now; the `(media/<id>)` embed is fine
   (rewritten at render time, `chunk/src/format.rs`). **The data at rest moved
   later, under the clean-install rule (2026-09-11):** D4 named the pool
   dataset outright, so the dataset is `kurji` and the service's state is the
   home's own spine (`docs/data_dir.md`).
   `slepau/talebox/tests/it/config_audit.rs` pins the dataset, and the
   retired `media` spelling is not read.
6. **Profiles.** Rhythm evidence (`lanli/src/rhythm.rs`) + the device profile
   placard (`GET /devices`); the person profile (`POST`/`GET`/`DELETE
   /profile`) briefing every judgment and read by tavla; the vocabulary door
   (`GET /vocabulary`) carried along. `JUDGE_VERSION` v6 (an older answer is
   re-asked, never borrowed; the compat sweep of 2026-09-26). Gate:
   `profile::tests::the_device_profile_names_the_machine_with_tax_stuff_scoped_to_its_owner`
   — a machine's judgment mentioning tax paperwork answers for its owner and
   nobody else; tavla's own reading of the door is agent D2's seam.
7. **Watch discipline.** `SETTLE_SECS` on evidence (`derive::pass::settled`, gated on
   `Facts::mtime` not `created`) and churn-last ordering
   (`DB::mark_churn`/`churn_of`, `slepau/lanli/src/db/grouping.rs`); the gates
   are named under "The watched home".

## Open questions — parked, not lost

- **The `/_media/` handshake — a known edge (S9).** kurji can hand a resolved
  file to nginx's `sendfile()` instead of streaming it (`MEDIA_XACCEL`, off by
  default). Both sides must name the same internal location and only one can
  check: the renderer hardcodes `/_media/` (`scripts/nginx.nu`) and the
  service takes whatever the env says — set the knob to anything else and
  every download 404s with nothing in any log. Every shipped config leaves it
  unset, and `config_audit.rs`'s
  `the_shipped_configs_only_offload_under_media` keeps it that way.
- **Per-IP rate limiting — declined (R8).** auth and chunk answer one request
  per 2 s per IP with a burst of 5 (`common::utils::rate_limit`); kurji has
  `concurrency_limit(100)` and a per-route timeout, and that stays. **kurji's
  write doors are the mount's doors:** `dacru` and the client core drive
  `/kurji/ingest/{have,blobs,blob,tree}` and `/kurji/tree/{mkdir,mv,rm,link}`,
  and a home ingest is ten thousand files, exactly the bursts a per-IP limit
  punishes (the test lanes set `RATE_LIMIT_FACTOR=1000`); **the threat the
  finding names is the task queue**, fed by media GETs and the socket's page
  prewarm, never by a view write. **What bounds it today:** conversion
  execution is slot-bounded and pixel-priced; per-media versions are capped
  (`VERSIONS_CAP = 64`, `db/plan.rs`); `concurrency_limit(100)`; a timeout on
  every door; every write door refuses a logged-out caller. **What would
  change the decision:** a queue that grows without bound in a real box's
  vreji rows; a write door that stops requiring a login (`media.guest_posts`);
  or a deployment where kurji faces the internet without the mount inside the
  same trust boundary — then the relaxed tier goes on first, the read doors
  before the mount's.
- **Content-keyed cache artifacts — parked (D6).** A derived artifact is named
  `hash_stable("{record id}:{version}")` (`VersionReference::filename_out`,
  `db/version.rs`), so the same bytes under two records convert twice and a
  delete-and-re-upload re-pays every rung; naming them `(blake3, version)`
  would survive that churn the way the blobs already do (`db/blobs.rs`). The
  reason not to: it renames every cache file that exists, and **nothing has
  shown the churn is real** — the signal that un-parks it is tenant twins, or
  delete-and-re-upload churn in a real box's vreji rows.
- **The sealer's pinned base — parked (P10).** The numbers and the reason live
  in "The tier's two jobs"; the short version is that
  `common/src/spine/seal.rs` is shared by every service with a spine, so it is
  its own effort with its own gate.
- **Carry cadence — the pool already chunks.** `pool/src/chunker.rs` is
  FastCDC (16K/64K/256K, `CHUNKER_VERSION` in every manifest), so a rewritten
  60 GB image is the changed chunks; the expensive part is the read-and-hash
  pass that discovers *which*. The four modes collapse to two knobs per
  watched target — **settle** (the same `SETTLE_SECS`) and **at most** (never
  pay a pass on this target more often than this) — plus `never` joining
  `dacru/src/rules.rs`'s skip ladder as a hand-placed rule. The settle half
  ships with seam 7; `at most` and `never` are a small dacru addition.
- **The projects view — post-1.0.** The device-profile machinery one level
  down; its interesting half — "which box has the newer checkout" — needs
  cross-machine freshness folded by dedup, which 1.0 does not build.
- **Sharing scope — the recipient gets their own overlay.** A shared view is
  scoped to the sharer's reads at render time; a recipient's fence writes into
  *their own* overlay of it, never into the sharer's — and dropping *into*
  another person's view would be placement by proxy, which this design refuses
  everywhere else.

## Hardening (2026-09-09)

**Status: landed 2026-09-09; the plan's item 7 (the real-box smoke) below is
still owed.** The plan was four read-only audits (dedup, robustness,
performance, seams), each with evidence citations, folded into seven waves —
executed 2026-09-09 and deleted when this section absorbed it. Ids like "the
hardening plan's P2" resolve in the ledger below.

**Why it ran.** A real box with 263,388 records asked the room for its places,
and `GET /kurji/facts/places` paid for the whole box on every page — every
owned id, two whole-tree walks, a path per entry — then truncated to the page;
the request 408'd inside the 30 s `short_timeout` and the box went deaf to
every door. Wave 0 gave the facts doors an index and a cursor
(`db/facts_mine.rs`, `one_places_page_stays_under_a_second_at_200k_records`,
`#[ignore]`d).

**The numbers, debug, 2026-09-09:**

| what | before | after |
|------|--------|-------|
| one `facts/places` page, 200k records + 500k entries | 30 s+, and the box hung (a 408) | ~51 ms |
| 200k journaled adds, the honesty benchmark | 238.3 s | 202.7 s |
| boot load, 200k records + 500k entries | 7.9 s | 7.46 s |

**Owed — the real-box smoke.** Item 7 of the plan's definition of done: `dev
up` on the 263k box and open the room — places load without a 408, the box
answers its other doors while they load, thumbs serve during a conversion
wave. The fix's acceptance is not complete until that box's owner runs it.

**The detector is a `stat`, not a hash — said here so nobody assumes a
scrub.** `blobs::verify` (the boot walk) and `fare` (the read path's one
question) ask whether a blob's file is *there*; neither re-hashes the
bytes on the way past. A store copy that rots in place — right name,
wrong bytes — still answers to its name. The re-hashing pass is the
pool's (`pool/src/scrub.rs`, `scrub_flags_exactly_the_flipped_blob`), and
it checks the pool's own copies, not this store's fanout: D2's detector
is a missing file, and bit-rot at rest is the gap it leaves.

**The ledger — what each id was, and where it went.**

| id | what it was → where it went |
|----|------------------------------|
| I1 | the `facts/places` hang → fixed (wave 0); the incident above |
| D1 | a bare hash granted ownership, and read access followed it (attic handed the hashes out) → possession required; "The household stance" |
| D2 | a record with no blob, no detector (and the web door destroyed the bytes that would heal it) → `blobs::verify` at boot "knows"; a re-upload or the pool heals |
| D3 | renames never fsynced the parent dir, while the record commit was fsynced → the rename fsyncs its directory (no name without its bytes); the pool's seal lane keeps the property with one barrier per seal, before the manifest (P18) |
| D4 | `settle` no-oped on a fresh land (only reachable given a pre-existing D2 anomaly) → the store is asked every time; it also named `POOL_DATASET` (seam 5) |
| D5 | "GC grace ≥ history window" overstated → pinned by a test; the comments name the real guard (the undo door's stat-and-refuse) |
| D6 | cache artifacts keyed `(record, version)`, so tenant twins and delete+re-upload churn re-paid conversions → parked; "Content-keyed cache artifacts" above |
| D7 | a stale quint doc-comment in `db/meta.rs` → corrected |
| D8 | a crashed delete stranded `tree/` names (listings showed `media_id: None` until re-ingest) → `unfile` rides the delete's commit |
| R1 | lock poisoning was fatal → `LockRecover`, `common/src/utils.rs` |
| R2 | power loss could pin a truncated artifact under an immutable URL → fsync before naming |
| R3 | `media_post` leaked `.part` spools on abort (up to 200 MB per abort) → drop-guard |
| R4 | `task.started`'s `expect` sat outside the panic fence (the conversion service died with it) → inside it |
| R5 | blocking I/O under the global lock, on runtime threads → moved off, batched |
| R6 | `VersionString`'s panicking `From`/`Deserialize` (one malformed persisted key was a boot panic-loop) → forgiving; an unparseable key is kept verbatim |
| R7 | a spine commit failure was swallowed (a reboot could resurrect deleted media on ENOSPC/EIO) → surfaced, counted, answered |
| R8 | no per-IP limit, unbounded queue (memory/queue-time DoS only) → declined; "Per-IP rate limiting" above |
| R9 | the boot reaper ate the sliced door's resume state → spared; the cache byte budget's default-off stays by design |
| P1 | eviction was O(corpus × planner) per conversion → debounced and short-circuited |
| P2 | cache hits wrote under the read guard; a page held the write lock → the serving path is read-only |
| P3 | a bare-URL GET took the global write lock → read resolve; the wait half's amendment is below |
| P4 | completions fsynced and decoded on the async loop → blocking pool, one barrier per batch |
| P5 | view pages re-resolved and re-sorted whole membership per page → priced once |
| P6 | a build read its source ~3× and decoded its own output → once |
| P7 | `undated_count` was O(owned); sorting locked per comparison → cached key |
| P8 | batch ingest fsynced once per file → a shared fan |
| P9 | ownership checks were linear scans → id-keyed sets |
| P10 | "300k ≈ 40 MB" was 5–10× optimistic; the sealer pins a whole-DB export → parked; "The sealer's pinned base" |
| P11 | queue ops were linear scans under the write lock → priced once at enqueue |
| P12 | the probe's broadcast was unscoped → owner-scoped |
| P13 | the broadcast ring was 16 → 256 |
| P14 | `Version↔VersionString` round-tripped through `serde_json::Value` in the hot loops → the loops were fixed around it (P1/P2/P11); the round-trip itself stays in the helper |
| P15 | the X-Accel path opened and sniffed the file → trusts the record's own type |
| P16 | `folder_members` rebuilt the owner's whole id set per path → read, not rebuilt (`DB::owner_ids`); the views list mints starters under the write lock only when missing |
| P17 | the measured baselines (post-load `get` ≈ 300 ns; ~1.19 ms per non-durable commit) → kept as the two `#[ignore]`d tests |
| P18 | a seal paid two `fsync`s per 64 KiB chunk — ~3200 for a 100 MB upload, 21.4 s of barrier before the record could commit → the chunks are staged with no barrier of their own and one `syncfs` settles the seal before the manifest is written (D3 kept) |
| S1 | one `tree`/unknown layout bricked the mount's views tier → the client mirrors `Shape` |
| S2 | `fence_commit` re-validated the view, not the plan → the edit generation, and tolds are unsaid |
| S3 | layout parity was loose both ways → "Layout parity, spelled out" |
| S4 | seam 2's gate was narrower than its sentence → the meaning-view test |
| S5 | the `_2` vs "hash tiebreak" contradiction → `_2`, `_3`, as built |
| S6 | `MEDIA_HW_ENCODE` bypassed the `KURJI_` prefix rule → fixed |
| S7 | old `/media/<id>` note-body URLs 404 → seam 5's casualty list |
| S8 | `/edge` failure carried no reason → `Edge.reason` |
| S9 | the `/_media/` handshake and a mis-wired chunk's claims → written down and pinned; "The `/_media/` handshake" above |

**One barrier per seal (2026-10-07) — P18.** A 100 MB upload was 1328
64 KiB chunks through `Store::put`, so two `fsync`s each: 21.4 s before the
record could commit, which is the ~20 s the owner felt on a 65 MB video.
Now the chunks are staged with no barrier of their own, one `syncfs`
(`store::Store::barrier`) settles the seal, and the manifest is written
and fsynced after that — D3's "no name without its bytes" kept, pinned by
`a_seals_manifest_is_durable_after_every_chunk_it_names`. Same corpus:
**21.4 s → 0.55 s**; a re-seal (every chunk a dedup hit) 0.10 s before
and after. The other arm was built and measured too — write every chunk,
then sync them in one pass, 10.5 s: a file's first `fsync` costs the same
batched or not (the per-directory one *does* amortise to nothing), and
the count still grows with the chunk count, which is what
`a_seal_pays_one_barrier_however_many_chunks_it_has` catches. `syncfs`
also covers the chunks a seal only deduped onto, which fsyncing what
*this* seal wrote would not. The trade is worth saying out loud: it
flushes the whole filesystem, so an upload on a box transcoding a video
waits for the transcoder's dirty data and pushes it out early. Not Linux
(no `syncfs`) is unchanged: a chunk pays `put`'s two there.

**Amendment (2026-09-21, from the cold grid — `docs/matrix.md`, "The cold
grid's held connections").** The *wait* half of P3 has one spelling now:
`db/wait.rs::build_or_come_back` owns the eta, the `build_eta > patience`
decision, the queueing, the caller's oneshot and the error mapping;
`ends.rs`'s versioned path and `attic::thumb` both call it. `Wait::Viewer` is
`media_get`'s rule, unchanged; `Wait::Cell` is the thumb door's for an ask
whose snapped rung is below its default (`max` < 500 — `db/wait.rs`'s
`GRID_RUNG`): never hold, queue at viewer priority `10`, answer `202 +
Retry-After`, let the client's probe re-ask. `media_get`'s waiting task rides
the conversion service's mpsc through `MediaGet` instead of
`db.wlock().queue(task)`, so a box on its way down answers its waiters —
measured, 300 cold `max=125` rungs asked six ways: first-ask p50 1929 ms → 1
ms.

**A refusal is a fact, and the asks pace themselves (2026-09-21/22).** The
lightbox asked `GET /kurji/about` twice per item a `→` opened, and a few
seconds of walking emptied the door's shared bucket (one view per 5 s, burst
30). Fixed by adopting the live view at the turn (`viewer.js`'s `Walker.turn`,
`viewer.test.js`); then by making a refusal readable and contagious — `fetchE`
keeps the response's status and the door's `retry-after`
(`web/common/utils/network.ts`), and `web/apps/kurji/lanli.js` keeps this
side's own politeness bucket now — kurji carries no per-IP governor — closing
it for exactly the wait a refusal named, one bucket shared by every read of the
library. The typed asks ride it too
(`snapshot.js`'s `POST /kurji/members`, `anchors.js`'s `POST /kurji/colours`).
A box with no mind bound (`models.*` unset) is *off*: the deterministic floor
stands, its words are simply absent, and no refusal is owed. A bound mind that
fails is *failed*: one quiet line where its words would have been — never a
banner, never red.

**The filing line (2026-09-22, the librarian audit's L1).** `Librarian: 532
filed. Everything's searchable.` read the box's cumulative `facts` count, so
any busy window re-announced it. It speaks the run's own delta now, opens on
the one ingest a component can witness (a drop) and closes on lanli's own
clock (`SETTLED_SECS`; lanli's arrival `SETTLE_SECS` gates the arrivals door,
not this courtesy line). The words are pinned in `web/apps/kurji/librarian.js`
(`progress_line`, `librarian.test.js`): "nothing read yet" / "still reading…"
/ "read your library 20 minutes ago. Everything's searchable." — gated on that
sweep, so it cannot be said about a box nothing has read.

**The read side's own audit (2026-09-22, K1–K4), closed.** K1 — a read that
failed was rendered as a deletion: `views.js` owns the pure split
(`load_state` is `"gone"` for the door's own 404, `"refused"` for everything
else), and a door *body* that isn't a sentence never reaches a person. K2 — a
failed or hung first pull was a wordless spinner, forever: `snapshot.js` owns
the pure rule (`pull_state`, `pull_open`, `pull_expired`, `PULL_DEADLINE_MS` =
30 s), and `store.js`'s `pull_wanted` lets a ping heal a failed first pull. K3
— the search box outliving its question: dead when its fix was written, pinned
by source in `views.test.js`. K4 — the shelf's three-thumb strip asked the
image door for everything: the tile decision moved to the pure `lens.js`
(`as_of`, `strip_tile(fact)`).

**Owed from the read-side pass.** K5–K17 live in `docs/ui/plan.md` §Owed, with
the audit's evidence. The visible half of K1/K2 — the rendered sentences — is
held by nothing below lane 3: what is pinned is the pure rule
(`snapshot.test.js`), the sentence builders and `load_state`
(`views.test.js`), the tile decision (`lens.test.js`) and the call shapes; the
rendered words are the pixel lane's to shoot (`web/e2e/pixels/shoot.mjs --flow
kurji-refused`), and K4's visible half wants a corpus holding a picture-less
record. A real walk in a browser, its requests counted off the wire, wants
lane 3 (`docs/app_testing.md`, still a plan), where `stack up` runs no lanli
and sets `RATE_LIMIT_FACTOR=1000`, lifting the limiter the count is about.
