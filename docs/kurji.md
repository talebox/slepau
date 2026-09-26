# kurji — the caretaker

> **Status: design settled 2026-09-08. Every seam built 2026-09-08 —
> seam 1 (the corpus widens), seam 2 (views stand up), seam 3 (the fence),
> seam 4 (the mount renders views), seam 5 (the rename), seam 6 (profiles)
> and seam 7 (watch discipline). Hardened 2026-09-09 — the four audits
> (dedup, robustness, performance, seams) and the waves that answered
> them are folded into "Hardening (2026-09-09)" at the foot, id by id;
> the paragraphs below are corrected to what those waves landed. The
> bytes half landed 2026-09-11/12: every original is sealed into the
> pool, and a read materializes it or answers a one-hop 307 (S0–S3;
> `docs/family_services.md` §kurji).** This document
> records the brainstorm that asked `docs/lanli.md`'s shelf design one
> question it had no good answer to: *who decides the shape a person's
> library renders in?* Every answer that let the librarian shape
> folders — a bespoke taxonomy, adaptive roots, commissioned tidying —
> died on the table; their lessons live in the sections below. What
> survives is a smaller, harder stance: **annotation over placement,
> fully committed.** The slepau this names was `media`, renamed for what
> it evolved into; the crate, the door and the env prefix carry the new
> name as of seam 5, and the data at rest followed on 2026-09-11 under
> the clean-install rule (see seam 5). The old spelling survives only as
> the read-side alias (`DATASET_ALIASES`) and a name's `<node>/<service>`
> tail.
> Parents: `docs/anchor.md`, `docs/lanli.md` (meaning),
> `docs/dacru.md` (the mount that renders this design).

The division of labor, restated for three parties now:

> **kurji keeps the records and hangs the exhibitions; lanli writes
> the placards; the user's hands do all the placing.**

media probed bytes and served a gallery. What it evolved into is the
custodian of *everything* — every record, every kind, the whole
corpus — and the door where a person arranges how they see it. The
name says the job: `kurji`, caretaker (and "curator" is Latin
*curare*, to care — the word for custody quietly carries the
exhibiting half).

## Three lessons, one per dead design

**The bespoke taxonomy** — lanli derives the ideal folder structure
from everything it knows and renders it as the mount root, updating
after meaningful ingestions. Died of: the rug-pull (paths change
under a living user's bookmarks, scripts, muscle memory); two authors
in one namespace (whose word wins when the model re-derives against a
hand move — fossilize or betray, pick one); empty cold start (days of
big-model work before the first `ls` shows anything). A structure
that improves itself is a house whose rooms move at night.

**Commissioned placement** — the user says "tidy my Downloads", the
librarian plans, moves wholesale, hands back a manifest with total
undo. The best of the placement designs, and still dead: it puts the
model's judgment back in the load-bearing wall. A wrong caption is
one photo missing from a view; a wrong move is a wrong house. Every
way placement is split, somebody's mental map breaks.

**The lesson both taught:** the user already built a mental map over
their things — placement is *theirs*, has been all along, and every
design that borrowed the pen felt flaky because it was. The system's
whole job is to attach safety, meaning and findability to what the
user's own hands did — never to ask them to adopt its shape, never to
reshape theirs.

## The mount contract — four doors, one rule

```
~/tale/
  .by-id/     the stable-address room (docs/dacru.md)
  hosts/      every machine's ingested reality, by its own paths
  chunks/     the notes (docs/dacru.md, the chunk room)
  kurji/      the views — this document
  <anything else at the root is the user's own tree>
```

**We made four doors; every other folder is yours.** Authorship of
any path is decided by one glance. The root's free namespace is the
old `tree/` machinery (journal, clashes, multi-device merge —
`docs/dacru.md`) mounted at the root itself; the `tree/` *door*
retires, because a person's tree doesn't live inside a named room of
somebody else's house — it *is* the house. Dropping a file anywhere
in it is ingestion; organizing it is `mv`; both are the user's own
verbs, and both teach lanli without lanli ever writing.

`hosts/` stays the honest backdoor, and its mess is **final**: no
attic promotion, no unpacking ceremony, no second-class tier waiting
to be blessed. Views see *through* the mess; the mess itself is never
homework. ("Is `research/` organized?" — the old sense of that
question retires with the pen. The new answer is a view.)

No door is promotable to the root and nothing else joins the four:
a person who wants `~/research` at hand makes a symlink — their verb,
their namespace, their call.

The old castes die with the pen: media's `curated`/`kept` tier was a
meaning claim stored as a custody fact, in the wrong service, decided
by arrival path. **"Curated" now means: in somebody's view.** Nothing
else. kurji keeps custody facts; worth lives in what people made
visible.

## The household stance — a hash is an address, not a key

**Built 2026-09-09** (the hardening plan's D1). kurji is a household
box and its rooms are meant to be walked, but auth keeps real people
apart, and the doors that hand out *bytes* have to keep the same line
the doors that hand out records do. The stance, in one sentence: **a
blake3 is where content lives, never permission to have it.**

Four things follow, and all four are what shipped:

- **Joining somebody else's content costs the bytes.** The ingest
  tail adds an owner to an existing record only when the door hashed
  what was sent *this request* and it answered to the name. A bare
  hash from someone not already on the record is refused with one
  sentence — "Send the file itself — its name alone doesn't open it
  here." — and the honest send that follows is one upload
  (`slepau/kurji/src/ingest.rs`,
  `a_hash_alone_is_not_a_key_to_someone_elses_bytes`).
- **Dedup is untouched by that.** A verified copy of content the
  store already holds is never written twice: the land keeps its temp
  and the record joins the blob that is already there. The price of
  joining is the *transfer*, never a second copy on disk
  (`reposting_is_idempotent_and_dedup_adds_owners`).
- **The second-machine trick survives whole.** Both skip-unread fast
  paths — the batch door's per-part skip and the sliced door's
  already-home short circuit — are scoped to people already on the
  record, and `POST /ingest/have` answers *missing* for anything the
  asker doesn't own. Same person, new box: the answer is still "had",
  and nothing crosses the wire. Somebody else's file simply streams,
  which is what it always should have cost.
- **The attic scopes the hash, not the row.** `list`/`stat`/`lookup`
  still list every entry to anyone logged in — a path is not a secret,
  and a listing that hid rows would make the tree unwalkable — but a
  row's `blake3` rides only where it is already known: the entry this
  person journaled, or bytes they hold a record for. That is the
  scoping `spots` always had, applied to the rest of the walk
  (`slepau/kurji/src/attic.rs`,
  `listings_name_the_record_behind_the_bytes`).

**The librarian is exempt, deliberately.** lanli's sweep authenticates
as the service and needs every hash it can see, because the hash is how
it tells a file's spots from its record; take the exemption away and
the sweep silently stops joining. It costs nothing, because the blob
door itself stays owners-only and a service owns nothing — lanli can
read what the bytes are *called* and never read the bytes. If a future
reader finds that arm and reaches for the tidy-up, this paragraph is
why not.

**One residual, named rather than left unwritten.** The sliced door's
resume state is keyed by hash alone (`ingest_<hex>.part`), so
"measured this request" means *the door* measured the whole part — not
that one asker supplied every byte of it. Somebody who already knows
the exact remaining bytes of an in-flight upload can finish it and
become an owner. They substantially possess the content by then, which
is why this was judged an edge and not a hole; closing it properly
needs a per-user part name, and the boot reaper's carve-out for
resumable uploads matches that exact filename shape, so the two land
together or not at all.

## The tier's two jobs — performance without castes

The tier earned its keep twice, and only one job retires:

- **The meaning job — dies into a view, lossless.** `arrival {how:
  drop | ingest, batch}` is a provenance *fact* kurji keeps; "things
  I added by hand" is a one-filter starter view that reproduces the
  old curated wing exactly. The tier was a cached answer to a
  provenance query — keep the fact, drop the cache.
- **The scheduling job — survives, keyed by demand instead.** The
  expensive things were never records (the savefile pattern's proven
  scale; redb behind the same API past ~1M; view queries over in-memory
  maps answer in milliseconds at household size). **What a record
  actually costs, measured 2026-09-09** (the hardening plan's P10): a
  `Media` and its probe are ~550–900 B, and every version a record
  carries embeds a whole `FileMeta` in its `VersionInfo` (~350–450 B
  each) — so a gallery record with its thumb ladder is **1.5–2.5 KB**,
  and 300k of them are **200–400 MB**, not the 40 MB this paragraph
  claimed for a year. Add the sealer, which pins a whole-DB JSON export
  in memory between checkpoints (`common/src/spine/seal.rs`, refreshed
  per 10k ops or per day) — a second copy of the corpus, in the
  fattest encoding it has.

  **Both fixes are parked, and that is a decision** (2026-09-09, wave 6
  of the hardening below): slimming `VersionInfo.meta` to the
  fields serving actually reads, boxing `Probe`, and streaming the
  sealer's base instead of holding it. The first two are kurji's own
  and would land in an afternoon. The third isn't kurji's at all —
  `common/src/spine/seal.rs` is the one sealer *every* service with a
  spine runs (auth, chunk, kurji, lanli, progra, samn, tavla and zarci
  all spawn `spine_backup_service`), and its cached base is what makes a
  seal between checkpoints cheap. Changing that is a cross-slepau change
  with a cross-slepau gate, and it is not the tail of a kurji effort;
  it gets its own, or it rides along the next time someone is in
  `seal.rs` anyway. What un-parks it is a real box short of memory, not
  a model. The number moves; the shape of the argument doesn't —
  records are still the cheap half.

  The costs are conversion CPU and cache bytes, and those follow
  **visibility**: thumbs and conversions on first request, cached under
  a name derived from the *record and the version asked for* rather
  than from the bytes (`VersionReference::filename_out` — the originals
  behind them are content-addressed, the derivatives aren't; see the
  parked D6 below), pre-warmed only for what a view actually renders, a
  mount faults in, or a drop brings in (below); the probe reaches
  everything eventually — budgeted,
  attention-first, lanli's look discipline applied to bytes; the cache
  dir evicts by LRU. The dead laptop's 150k photos cost nothing until
  somebody opens a window onto them.

## Views — membership, layout, fence

A view is the unit of organization, and the only one:

```
view = membership   a query over everything kurji keeps
     + layout       how it renders — abstract, two renderers
     + fence        its accumulated human words
```

**Membership** is a filter over the whole corpus — kinds, dates,
people, events, labels, captions, seen text, told words: everything
lanli extracted, offered in the user's own vocabulary. Filters
**stack and compose**: `all of / any of / none of` groups, one level
of nesting (wedding AND 2024; dog OR cat; documents NONE-OF work) —
enough for every album anyone ever made, small enough to render as
three words in a UI and a flag in a grammar. The fence's drag-outs
are a built-in `none of`. Membership may include the user's real
folders *by reference*: a view can hold `quantum/` — the actual
folder from the user's tree — whole.

**Settled by seam 2's build:** an entirely blank membership (no
groups, no folders — the `timeline` starter's shape) means
*everything*; the moment anything is set, the filter groups stop
being vacuously true and answer only what they actually say, with
folders unioned on top. Without that rule a `research/`-only view
(empty groups, one folder) would be indistinguishable from "the
whole corpus, plus that folder" — the flat shape can't otherwise
tell "nothing said yet" from "folders only" apart.

**Layout** is a presentation spec, not a place: `flat | by-date |
by-person | by-kind | group-by-<label>`, plus a naming scheme.
The old facets stop being special — `by-date/` is just
`view(everything, layout: by-date)` — and the starter set ships as
exactly that: a few pre-made views (timeline, added by hand, recent
arrivals) that are worked examples, not fixtures; delete them and
nothing breaks. They mint on a person's first touch of their views,
the listing or a create alike.

Two lines of that are precise, not loose. The middle starter is
**added by hand** — `arrival: drop` **or on the counter**, the hand's
two ways in, and what `DB::ensure_starters` builds; "people" was a typo
for a view nothing mints. And `view(everything, layout: by-date)` is the *starter*, not
the legacy `GET /kurji/timeline` door — both of which serve the whole
corpus, attic included (`timeline.rs`: "a view *for the owner*, not a
listing others see"); it is the *gallery* listing (`views/all/paged`
→ `get_all`) that is the counter's own and deliberately never sees
the attic. One universe for the owner, one counter for listings — and
the web room now renders the one universe locally, with "on the
counter" as an ordinary chip (`Filter::Counted`, `docs/room.md`).

**The room's own view — `library`, built 2026-09-22.** The owner's
ruling: *the Library is an ordinary stored view* — the blank question
saved like any other, not the island's unsaved `question$` at a null
`view_id$`. So every owner has exactly one **home view**: `root: true`
on the view itself, named `library` (`HOME_VIEW_NAME` — lowercase,
like every other view name this island mints: `timeline`, `added by
hand`, `recent arrivals`; the name is the dirname under `kurji/` on
the mount, so the capital never had a place), content the blank
question (`Membership::default()` — the settled everything), `flat`,
given names, newest first, no fence, and `starter: false`. It is minted
by `DB::ensure_home` the first time this person's views are asked for
**whether or not they already had any** — the migration: a box in use
for a year meets its `library` on the next listing, minted new and
oldest-first only on a fresh owner (the home view is minted before the
starter set, so on a fresh owner it is the first `created` stamp; a
box that already had views gets a `library` created *now*, and its
place in the tab row is the client's to pin). Nothing is ever promoted
into it: a person's existing views are theirs, however they are named,
and the starter set's own rule is untouched — a box that already held
views gets the home view and no worked examples back.

The flag, never the name, is what makes a home view, and that is the
settled rule rather than a loophole: `clean_name` only trims, so two
views may both be called `library` — a person's own one keeps its
question and stays deletable, and the mount disambiguates the second
dirname the way it disambiguates any clash (`library_<id>`, the older
view keeping the clean name). What the home view cannot do is be
deleted: `DELETE /kurji/views/{id}` answers **`409`** with one sentence
— *"That's the room's own view — it stays."* — because a view that
plainly exists must not answer `404`, and the room's floor is not a
thing a person can be left without. Renaming and editing it are
ordinary: it is a view, and its owner is its person.

**Order among the mints is a coin flip, and said so.** `created`
carries whole seconds and `DB::views_of_read` sorts a `HashMap`'s
values stably, so a `library` and a starter minted in the same second
tie, and ties keep whatever order the map gave: the tab row may see
the home view second on one box and first on the next. Nothing here
invents a second ordering rule for it — a client that wants the home
view first pins its first tab itself.

**The fence** is the view's corrections, and the reason it sharpens
forever: dropping a file in is a told that makes the filter true;
dragging one out is a negative told (exceptions matter as much as
additions); a filter a drop can't make true — a date range over an
undated file — refuses with a sentence, never silently lies.

**In plain terms.** A view is a question plus a fence; the fence is the
person's own corrections, four verbs — `in` (drop a file in), `out`
(drag it out), `unin` (take a drop back), `unout` (take a drag-out
back). `out` is the one entry that changes the answer: subtracted last,
it works for every kind, always. `in` is a receipt, not an exemption —
the drop first says a word in the person's own voice that makes the
question true, and only then records the drop, which is why a drop
re-asks the question and is refused with a sentence when the question
still says no. And that is why the edit generation guards the adding
half only: an add is aimed at the question the plan read, an erase is
aimed at the view's own record and is never stale.

**The question is the whole rule** (the owner's ruling, 2026-09-22). A
view holds exactly what its membership answers, minus `fence.out`. No
filter is above another — not even the fence: `fence.in_` is not an
exemption, it is the **record** of a drop (the told behind it, the
sentence the person got, `unin` to take it back). A dropped-in file is
in the view because the drop made the question true, never because it
outranks the filters. `fence.out` is the one entry that changes the
answer: it is subtracted last, and dragging a file out works for every
filter kind, always. Every surface that describes a view — the server's
`resolve_view`, the mount, the room's grid, its head, the rail's count
line, the shelf's card — counts that same set.

**The reading is pinned by one corpus both languages answer to — built
2026-09-23.** `config/view_membership_vectors.json` is the membership's
`config/note_vectors.json`: cases of records, a question, the stub
librarian's answers and the held set, run by the server's own resolve
(`slepau/kurji/src/db/parity.rs`, `DB::resolve_membership` /
`DB::resolve_view`) and by the room's sweep
(`web/apps/kurji/parity.test.js`, `sweep`/`sweep_cold`). A case either
answers — both sides must produce exactly its held ids — or declines,
and then neither side may produce a number: a clause this build can't
read makes both say the box's own sentence, and a librarian that didn't
answer settles the room while the server is honestly absent. The
fixture is the matrix — every filter kind, both folder lists, the fence
subtraction and every word a newer box can write has a case — and the
constants that exist twice (a window's span, a detent's floor, a `near`
seed's own cut) are pinned **by behaviour**, with a record exactly on
the edge and one just outside it, so moving either side's copy alone
fails the fixture. The one copy a kurji runner cannot see move —
`Near::cut` in lanli, because kurji applies no cut to a `near` — is
asserted against the corpus's own cut table directly, in lanli's test.
The corpus's own `doc` array is the contract text.

**Built 2026-09-08 — the write-semantics table.** The parked question
below this section used to ask which filters a drop can invert; here
is the answer, one row per filter kind, and the rule underneath it:
*a drop-in is a told, and a told can only assert what a person could
truthfully say — judgments and names are tellable, facts about how
bytes arrived and what they are are not.*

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

Two invariants fall out of the table, and both are tested
(`slepau/kurji/src/db/views.rs`): **a drag-out always works** — every
kind's negative told is legal, for every member, always, because a
view the user can't take something out of is a view that lies — and
**a refusal names the door that works**, never "unsupported filter."
`POST /kurji/views/{id}/fence {in, out, unin, unout}` is the door, and
it has four verbs: drop in, drag out, and the undo of each. A drop-in
runs the table above per filter in the view's membership, writes the
told it needs through lanli's `POST /correct` **as the person** (their
own token, never kurji's service identity), and only then joins
`fence.in_` — the record of the drop, not a claim that outranks the
question. The told is a fact of record *before* that commit, so the
very next resolve — the server's, the mount's, the room's — already
holds the file, on the question the drop made true; nothing waits on
lanli's next extraction pass. A label rides across as a *label*
(`POST /correct {b3s, text, label}`), not only as the sentence: the
reader that pulls a topic out of words needs a model, and "always
invertible" has to hold on a box that has none — otherwise the drop
would be a sentence no other room in the house could find again. A
shelf rides across as a `shelf` (`POST /correct {b3s, text, shelf}`),
for the same reason: a shelf is a judgment lanli resolves off its own
judgments, and words alone leave it where it was — a drop into a shelf
view would vanish the moment the fence stopped outranking the question.
The
island's own word field obeys the same rule where it can: a sentence
naming a word the box already knows is sent structured — no model,
nothing to sharpen — and a sentence naming nothing the box holds stays
a note (`web/apps/kurji/tell.js`, the rule spelled out in
`docs/lanli.md`'s "Corrections"). A
folder-referenced view (`research/`'s shape) refuses a drop outright:
entering it is a real `mv`, not this door's verb.

**Rebuilt 2026-09-09 — the door says nothing it can't stand behind**
(the hardening plan's S2). Saying a told and writing the fence used to
be two steps with an open gap between them: the plan was made under a
read lock, the tolds went over the wire with no lock held, and the
commit took the write lock afterwards — so a view renamed, re-questioned
or deleted mid-flight got words written into lanli in the person's own
voice that nothing ever unsaid. Four changes close it, and none of them
is visible when nothing goes wrong:

- **A view carries an edit generation** (`View.edits`, bumped by the one
  door every view write goes through). `DB::fence_plan` hands it back;
  `DB::fence_commit` refuses a stale one. Told-then-commit became
  told-then-verify-commit. (Since 2026-09-23 that refusal is the
  *adding* half's alone — `out`/`unin`/`unout` are never stale; see the
  dated entry below.)
- **And so does every membership write** (2026-09-23): `PATCH
  /kurji/views/{id}` takes `at` — the `edits` the question was written
  from — and a view that has moved since refuses the whole write with
  `409` and `VIEW_MOVED`, nothing written. The room's 800 ms autosave
  sends the generation of the record it holds, and a `409` re-reads and
  says so — never re-sending, so a stale PATCH from a second tab can
  never replace a newer question; weather refusals (a 429, a 5xx) are
  retried once by the loop itself. A body with no `at` is an older
  client: last-writer-wins, exactly what every PATCH meant before the
  field existed. The question's clock rides the record too (`View.clock`; a
  date filter's own clock still wins where one exists), so a When-clock
  pick with no date filter is saved instead of reading as saved and
  resetting on reload. (A body that asks for nothing is not a write at
  all, and pings nobody — see the dated entry below.)
- **A stale commit is a `409`**, with one sentence — "The view moved
  while we were asking — try again." — and it is a *conflict*, not a
  missing view, because the thing to do about it is the thing the
  person was already doing.
- **Tolds already said are taken back.** A refused commit unsays each
  told lanli named, through the same `/correct` door that said it;
  where no inverse exists the failure is logged loud with the view id
  and the told's text, because a word in somebody's voice that nobody
  can retract is the one thing worth shouting about. **A flow that is
  dropped mid-told — the route's timeout, a closed tab — takes them
  back too**, from a task of its own (the dated entry below).
- **Every verb refuses per id, and neither side grows forever.** A
  drag-out for something that isn't yours or isn't there, an
  `unin`/`unout` for an id on neither list, an id past the
  4096-per-side ceiling: all of them come back in `refused` with a
  sentence, never as a silent no-op. Drop-ins are capped at *plan*
  time, before anything is said — an id that could never land must not
  cost a person a sentence in their own voice.

Gates: `a_stale_fence_plan_refuses_instead_of_applying`,
`a_refused_commit_unsays_its_tolds`,
`fence_ids_that_arent_yours_dont_land`,
`slepau/kurji/src/db/views.rs:a_stale_patch_refuses_instead_of_replacing_a_newer_question`,
`slepau/kurji/src/views.rs:a_stale_patch_answers_409_and_leaves_the_newer_question`.

**Adjusted 2026-09-23 — an unchanged save is not a write, and an undo is
never stale.** Two edges of the generation rule above, both about a
write that changed nothing being treated as one:

- **A `PATCH` that asks for what the record already holds writes
  nothing.** Every field it names is compared against the record —
  `name`, `membership`, `layout`, `order`, `clock` — structurally, on
  the decoded values, so a membership re-serialized into an equal one is
  equal and equal means no write; a body that names no field at all asks
  for nothing too. Such an edit does not bump `edits` and does not ping
  `views`; the door answers that same record back. The `at` guard still
  runs first, so a *stale* body is refused `409` whether or not it is
  unchanged: the claim it makes about what the writer holds is the thing
  that moved. The spurious conflict it removes: a second tab's 800 ms
  autosave used to bump the generation on every tick, and the first
  tab's next real write was refused `VIEW_MOVED` for a question nobody
  had changed.
- **The fence's `at` guards the adding half only.** `out`, `unin` and
  `unout` erase from the view's own record, so a plan whose generation
  moved still applies: a drag-out is never stale, and neither is the
  taking-back of a drop-in. `in` keeps the two-phase guard whole — a
  call carrying `added` ids and a stale `at` is refused as a call, its
  erasing ids included, because the tolds are aimed at the question the
  plan read and there is no honest half of a plan. **Ratified
  2026-09-26 (the owner's ruling):** erasures alone always apply, and a
  call that also adds is refused whole — erasures included — because
  one gesture is one plan, and a half-applied plan has no honest
  sentence to show. `fence_flow` stays its own answer: an erasure-only
  commit (the body erased something, or every told it tried to say
  failed) answers `{view, added: [], refused: [...], out/unin/unout:
  ...}` and pings, while a stale `in` unsays every told and answers the
  `409`.

Gates: `slepau/kurji/src/db/views.rs:an_unchanged_patch_writes_nothing_and_leaves_the_generation`,
`slepau/kurji/src/db/views.rs:an_unchanged_save_does_not_refuse_the_other_tabs_next_write`,
`slepau/kurji/src/views.rs:an_unchanged_patch_answers_the_record_and_pings_nobody`,
`slepau/kurji/src/db/views.rs:a_stale_drag_out_still_lands`,
`slepau/kurji/src/db/views.rs:a_stale_undo_of_a_drop_in_still_lands`,
`slepau/kurji/src/db/views.rs:a_stale_undo_of_a_drag_out_still_lands`,
`slepau/kurji/src/db/views.rs:a_stale_commit_that_adds_is_refused_whole`,
`slepau/kurji/src/views.rs:a_failed_tell_does_not_take_the_drag_out_with_it`.

### Two renderers, one spec

| | dacru (the mount) | the web UI |
|---|---|---|
| `research/` — folders by reference + strays | referenced folders render as pass-through subtrees (writes land in the real place — `.by-id/`'s trick); strays as files at the root | folder cards that open; file rows beneath |
| `wedding/` — flat, `name: datetime`, `group: by-month` | `2024_08/2024_08_01_12_01_01.jpg` — extension kept, collisions take `_2` | a photo grid with month section headers |
| drop in / drag out | `mv` in, `mv` out | drag in, drag out |
| the honesty line | the view dir's status file: how many are in, and why the view might be short | one quiet line on the view's page |

Filenames derive from **immutable facts** (the datetime a person means,
extension always kept), which settles the old parked question about
rendered names: churn only bites when names derive from *mutable*
judgments (captions); fact-derived names are rsync-stable forever.
**Two files that land the same second take a plain `_2`, `_3`, …** —
not a hash tiebreak, which an earlier draft of this paragraph promised
and no renderer ever built. A number says "these two share a timestamp"
plainly; a proquint would only look like an id
(`dacru/src/kurji.rs`,
`datetime_names_are_fact_derived_and_collide_with_a_plain_number`).

**Layout parity, spelled out 2026-09-09** (the hardening plan's S3/S1).
"One spec, two renderers" was true of *membership* from the start — one
`DB::resolve_view` sits behind both surfaces, so who is in a view can
never disagree — and loose about *grouping*, in both directions and
without saying so. It is written down now, and both halves were brought
up to the same words:

| layout | dacru (the mount) | the web UI |
|---|---|---|
| `flat` | no subdirectories | one long list |
| `by-date` | `YYYY_MM/` subdirectories | month headers, newest first |
| `by-kind` | the record's own kind word, the eight | the same eight, in the same order |
| `by-person` | one `ungrouped/` bucket | a section per person named, the rest in `ungrouped` |
| `group-by-<label>` | one `ungrouped/` bucket | has-it / hasn't, `ungrouped` when nobody answered |
| `tree` | real directories, folders merged by name (built 2026-09-25) | the grid's own Tree (`tree.js`) |

Three rules hold it together. **The eight kinds are one vocabulary** —
`smuni::rules::kind_of_parts` decides them, `KindFacet::word_of` puts
the word on a facts row, and both surfaces bucket by that word instead
of re-deriving five families off a mime prefix (the mount's
`Record::kind_word`, the web's `KIND_FACETS` order in `Room.svelte` and
now in `views.js`'s `sections_of` too). It is the one grouping that
needs no librarian, so it is the one that *cannot* degrade. **A degrade
is visible**: where a surface can't draw a grouping, its members land in
one bucket the other surface spells the same way (`ungrouped`), and the
web owes one line saying why — a layout that quietly does nothing is a
layout that lies. That line is written (`views.js`'s `layout_notice`,
one sentence per shape) and the room renders it — the field's head
(`Room.svelte`'s `layout_note`, `Field.svelte`) — and the sentence is
the part that had to be decided. **A layout the renderer has never
heard of draws flat and never fails**: the client
mirrors the server's own wire tolerance, an unreadable word parses as
`Shape::Unknown`, and the views list is parsed per item, so one hostile
or newer view can never take the whole `kurji/` tier down with it
(`client/src/counter.rs`, `one_unreadable_view_doesnt_take_the_list_down`;
`dacru/src/kurji.rs`, `an_unknown_layout_renders_flat_never_eio`,
`kind_buckets_speak_the_eight_words`,
`an_unshaped_group_lands_in_ungrouped`). `tree` is offered in the
builder because both renderers really draw it (item 5): the web's grid
lays it out off `tree.js`, and the mount renders it as real directories
(`dacru/src/kurji.rs`) — boxes keyed by the lowercased name chain,
folders merged across machines, corridors skipped, loose cells at the
view root. The option in the picker still says where the shape shows up
— a *list* can't draw a tree — and now promises the grid **and** the
mount, which is all a picker can honestly promise.

### Honesty — a view that can't lie about its edges

A silently incomplete wedding album is worse than none. Every view
carries its edge: **"212 in, 9 more look close"** — the near-misses
one confidence band out, on a pull surface (the view's page, its
status file), never a badge. **Reviewing lives in the builder and
nowhere else**: while composing or editing a view, the near-misses
sit right there — one tap in, one tap out, each a fence told. Once a
view is built it never asks, never interrupts, never counts at
anyone; the edge stays a passive line until the user next opens the
view for editing. There is no separate review room.

**Built 2026-09-08 — one confidence band out, defined per filter
kind.** `GET /kurji/views/{id}/edge` answers `{in, close, near}` —
`near` the ids, `close` its count — computed fresh on every call, a
pull surface never maintained (`DB::view_edge`,
`slepau/kurji/src/db/views.rs`):

- **A date range's band is real days past either bound** (a week,
  today — generous enough to catch a timezone-off EXIF stamp without
  pulling in a different trip). Purely local: no lanli ask needed.
- **A label, event or person's band is a plain text hit on the same
  word, through a weaker field than the exact match uses** — lanli's
  own `Text` filter over the same name, one extra `ask_lanli` call, no
  new lanli door. A caption mentioning "Rosa" that no told has tagged
  her name to yet is a near-miss on `Person("rosa")` this way; a label
  nobody's indexed shows up the same way on `Label`.
- **Kind, arrival and batch carry no band at all** — a file either is
  a photo or it isn't, and a drop can't change what it is (the
  write-semantics table, above), so "almost a photo" isn't a thing.
- **Free text has no band beyond itself** — lanli's `Text` filter is
  already the loosest match kurji has; there's no weaker field left to
  widen into.

**Which surface says what, corrected 2026-09-09** (the hardening plan's
S8). The near-miss half of the line is the `/edge` door's, and `/edge`
is REST — the mount reads views over the socket and **never dials it**,
so the sentence above ("the view's page, its status file") is only true
of the page. What a view's `.status` file carries in the mount is the
other half, and all of it honest: how many are in, and — when the
answer came back short or unranked — why. That "why" is new: the edge
door used to be the one honest-absent surface with no reason attached,
answering `{in: null, close: null, near: []}` whether nothing matched
or the librarian was down. `Edge` carries a `reason` now, populated on
a lanli failure exactly like a paged answer's, so a caller can tell
"nothing is close" from "I couldn't ask"
(`views::tests::an_edge_that_cant_ask_says_why`), and the mount renders
the paged answer's own reason into `.status` — including the case where
every member is there but the *order* isn't the one the view asked for,
which used to be dropped on the floor. Teaching the mount to dial
`/edge` is a follow-up; until then the near-miss count lives on the web
page alone, and no file claims otherwise.

### Where views are born, and live

Composing a view needs live counts and the corpus's own vocabulary —
a web surface (`kurji`'s UI: inventory-first, "3 people named, 14
events guessed, 61 things that look like invoices", live preview as
filters stack). Using a view is universal: the mount renders every
view as a directory; `dacru view` lists them; a terminal-born view
(a small query grammar, later) is a seam, not a prerequisite.

Paths: `kurji/<view>/`. The home view is a path like any other —
`kurji/library/`, wherever its owner renamed it to — and with exactly
one view the level used to collapse: `kurji/` *is* that view. That
collapse is an affordance for a lone view a person *made*, and it
never fires for the home view (`dacru/src/kurji.rs`'s `collapse_root`):
the home view is minted for every owner whether or not anyone chose
it, so counting it would turn `kurji/`'s own top into its members —
the whole corpus, attic included — for any household that merely
deleted the starters. In practice the collapse is retired by the home
view's arrival: "exactly one view" now means "the home view alone",
and a view #2's birth still adds paths without breaking one.

One cheap bonus for the terminal: **`kurji/search/` resolves and
never lists.** `ls kurji/search/dog/` materializes a transient view
of the query `dog` — fast interactive search in the shell's own
language — but `ls kurji/` never shows `search/` and no state
outlives the readdir. Costs stay what they were (query-as-dirname
encoding, readdir latency); the trick ships when they're paid,
as a bonus, never a milestone.

**Views are the sharing unit.** "Grandma gets `family photos`" is the
household story views unlock: a view shared is a scoped, living
window — never a copy, never a folder handed over.

### What the builder wanted and the grammar can't say (found 2026-09-08)

The builder was felt before it was written: a play room
(`web/apps/play/Strips.svelte`) over a corpus shaped from kurji's and
lanli's own types — 8,000 records, three clocks, namespaced labels,
rule labels, shelves, `hosts/<machine>/…` paths. Eleven things the
interaction wanted. The *commits* all land on today's doors nearly
verbatim; these eleven don't, and each is small.

Items 8–11 came from a second pass, once the room had real embeddings
under it (`web/apps/play/vectors.js`: MiniLM over the corpus's own
vocabulary, 64 dims, ten anchors clustered offline and frozen). They
are the ones that change what a filter *is* — and item 11 is what the
room learned when it tried to *use* them.

**1. A window has to roll.** `Filter::DateRange { from, to }` is
absolute seconds, and `DB::ensure_starters` freezes `now - 30 days`
into the *recent arrivals* starter at mint time — so the view is a
snapshot of the day it was made, not a standing question. "The last 30
days" must re-evaluate forever. A relative bound alongside the absolute
one (a trip *is* a real range; recency never is) is the whole change,
resolved at read time.

**2. A date filter must name its clock.** `matches_local` reads
`Media::taken` and returns `false` when it's absent — on a real corpus
that is about half of everything (a download, a screenshot, a PDF), so
the honest answer "I don't know when this is from" silently becomes
"no." Three clocks sit on the record and answer different questions:
**taken** (EXIF, a date in the name, a person's word — often nothing),
**created** (when this box first wrote the record — always there, and
never a memory), and the tree's **mtime** (what the machine said;
nothing for a hand drop). lanli already resolves the ladder for its own
timeline (`Facts.date`/`DateSource`). The filter should carry which
clock it means, and the builder should show what each one costs —
"3,922 with no taken date" — before a person picks one.

**3. No shelf filter, and no machine filter.** `Arrival` and `Batch`
cover *how* and *which drop*; the two words a person actually says
aren't there. **Shelf** (`keep` / `tuck` / `system`) is the judgment
that keeps a view from filling with build output and app data — it is
lanli's, so it resolves like the meaning quartet, not locally.
**Machine** is what someone names out loud ("my old laptop"), and the
tree already keys every path under `hosts/<machine>/`. "All my
downloads from every machine, from the last month" is the plainest
view a person will ask for, and today it can't be said.

**4. `Filter::Kind` has five buckets; the record knows eight.**
`KindFacet` is Image/Video/Audio/Document/Other off media's
`SourceKind`, while `rules::kind_of` also separates **text**,
**archive** and **code** — all three collapse into "other files," which
on any machine with a checkout on it is the biggest, blindest pile in
the box.

**5. `tree` is a layout, and the missing one.** `flat | by-date |
by-person | by-kind | group-by-<label>` has no shape for *where these
things live* — which is what "77 places on 4 devices" looks like when
you can see it: a box per folder, boxes inside boxes, loose cells for
what's in no folder, the same folder name on three machines merged into
one box, and a lone top box lifted away when everything on screen is
already inside it. A presentation spec like the others: same
membership, same fence, both renderers.

**6. Live counts need one door.** The builder's whole feel is that
every filter shows what the *rest* of the question left standing —
"everything but me" counts on every chip, and the date histogram drawn
the same way, recomputed on every change. `GET /lanli/vocabulary`
answers whole-corpus counts only, and kurji's per-filter probe
(one record patch per candidate) can't carry a rail of sixty chips. One door answers it:
the counts every candidate filter *would* have, given a membership,
computed in one pass.

**7. The rule labels are unreachable — a bug, not a gap.**
`smuni::rules::judge` sets `camera`, `screenshot`, `whatsapp` and `download` on
every record's `Facts.labels`, and on a box with no model they are the
only meaning it has (in the play corpus: 2,093 / 499 / 382 / 262).
But `pass.rs::render_labels` builds `DB::labels` from judgments and
tolds alone, so `rebuild_index` never files `label/download`,
`/vocabulary` never offers it, and `Filter::Label("download")` resolves
empty. The highest-volume meaning on a model-less box, invisible to
every view.

**8. A filter is a score, and the grammar has no room for one.** Every
signal under a view already carries confidence: a rule fired
(deterministic), a person typed it (certain), a placard guessed it
(`Placard::confidence`, and weaker the further up the tree it was
inherited from). `Filter::Label`/`Person`/`Event` are booleans over the
rendered index, so a placard that was 0.61 sure and a word a person
typed are the same claim, and the difference — the only thing a person
actually wants to tune — is thrown away. Two of the play's numbers
exist only because it can see it: `likely +250` under a chosen word
(what loosening would let in) and the grid's tint, which stops meaning
"how recent" and starts meaning **how strongly this answers what you
asked** — vivid is surely Mum, faint is maybe-Mum. The change is a
`min` on the scored filters, defaulting to today's behaviour, and the
honest reading of several chips is **min of max**: within a type the
best, across types the worst, so the weakest link is what the answer
is worth.

And it has teeth beyond the filter, because **the index throws the
low-confidence half away before a view can ask for it**:
`pass.rs::render_labels` only files a label at `conf >= 0.6`
(`judge::LABEL_CONFIDENCE`), so a `min` below 0.6 would have nothing
to find. Two detents of the three are reachable today; the third needs
the index to keep what it currently drops. Never show the number,
though — 0.62 means one thing for a face and another for a placard's
guess, so a single float across all of them lies. Three detents named
by outcome (**certain · likely · maybe**) and the counts do the
talking.

**9. Order is part of the question.** `Presentation` says how the
matches are grouped, but nothing says *what comes first*, and once
strength exists there are two honest answers: newest, or closest. It
has to be a mode the person picks and the view remembers — never a
side effect of tapping a chip, because relevance order and the layout
are the same real estate and a grid that re-sorted itself every time a
filter lit would move everything under a reaching finger.

**10. Nothing can ask "like this", and colour needs a fixed basis.**
"All my research, across all my files, from all my devices" is the
plainest research question a person has, and it is neither a folder
query nor a word query — no folder picker survives a thousand
ingested folders, and the word they'd type is one they never wrote
down. Where a model has run it is one filter: `Near { seed,
threshold }`, the seed being an item, a word, or a whole place. It's
also the only filter type that doesn't ask a person to remember what
their folders are called. On a box with no model the filter is simply
absent — not "coming", just not here.

The same vectors buy the one thing a folder view was missing, and this
part has a hard constraint: **colour must come from a basis that never
moves.** Ten anchors clustered once over the corpus and frozen with
their hues (in the play: finances, document, code, music, backups,
whatsapp, screenshots, trips, camera, family) means `Music/` is the
same colour on every box and in every view, and a legend printed once
stays true. A projection of whatever is on screen would repaint the
same folder after the next ingest. Hue is the *dominant* anchor and
chroma is how dominant — blending two anchor hues lands on a third
anchor's, so a mixed folder goes grey instead of lying, and grey is
real information about a junk drawer.

**11. Closeness ranks nothing until the vector is per record, and the
gate is not the order.** The play tried to order by strength and the
result was indistinguishable from newest-first, for three reasons
worth writing down before the real one is built.

- **A vector over a label bag has no siblings.** The room scored a
  record as the idf-weighted mean of *its terms'* vectors, so two
  records carrying the same labels are literally the same point: all
  2,093 `camera` records score identically against any question, tie,
  and fall through to the recency tie-break. The real vector has to
  carry what differs between siblings — the name and the path's own
  words, the folder's vector, the kind — or `Near { seed }` (item 10)
  returns a thousand things at one distance. A seed is only ever as
  sharp as the points it is compared against.
- **A gate and an order are two different numbers.** Min of max (item
  8) is the honest *membership* rule: the weakest link is what the
  answer is worth. It is the wrong *rank* — it pins the score to the
  coarsest signal in the question, and can't tell a thing that answers
  three words strongly from one that barely clears each. Order wants a
  sum (the weighted mean across signals); membership wants the min.
  Same inputs, two reducers, and only the second one is allowed to
  move the grid.
- **Nothing clamps.** "A thing whose name carries the word *is* that
  word" is true for the gate and fatal for the order: scoring a
  literal hit as exactly 1.0 flattens the whole top of the list into a
  tie. A literal match is a *floor* under its closeness, never a
  ceiling on it. And because the gate has already removed everything
  below it, asking for closest should loosen to the widest detent —
  the tail is precisely what an order is for.

The query side is the same lesson from the other end: a typed word
must be embedded, not looked up. The room resolves an ask against its
frozen vocabulary by prefix and substring, so a word the corpus never
wrote down ("grandma") has no direction at all and reads as a total
miss — which is exactly the failure `Near` exists to remove. Where a
model has run, the ask goes through the same model as the records.

None of this moves the fence. A rolling window's drop-in refuses
exactly like an absolute one's ("I don't know when this is from"); a
shelf is a judgment and therefore tellable; a machine, a clock and a
kind are facts about how bytes arrived and what they are, and stay on
the not-invertible side of the write-semantics table. A score is the
box's own confidence in a judgment, which the placard already carries
and a person already overrides by telling; a vector is derived from
bytes the box was given, like a thumbnail, and answers to the same
rules.

### What landed — built 2026-09-09

Ten of the eleven, plus one the list didn't contain. Item 5 is the wire
half only (nothing server-side renders a shape — there is still not one
match arm over `Shape` in kurji), and items 10 and 11 arrived on a
premise the list was written without: **smuni** (`docs/smuni.md`) makes
the model unconditional, so "on a box with no model the filter is simply
absent" describes a box that no longer exists.

**0. The wipe the list didn't see, closed first.** Adding a filter
variant armed a data-loss bug that was already sitting there. `K_VIEWS`
is one JSON blob holding every owner's views, `Filter` was adjacently
tagged with no catch-all, and `config_get_txn` swallows a decode error
as `None` — so a single view carrying a filter type the running binary
didn't know **reset the box's whole view set to empty**, after which
`ensure_starters` re-minted the three starters and the box looked
freshly healthy rather than broken. serde's own `#[serde(other)]` does
not fix it: on an adjacently-tagged enum an unknown tag routes to the
unit variant and then still deserializes the `value` into it, so
`{"type":"hologram","value":{…}}` — exactly what a newer box writes —
is still a hard error. `Filter` carries a hand-written codec over a
private wire mirror instead, and an unrecognized filter **keeps the
words it was written in and is written back verbatim**, which closes a
second hole: an older box that loads and re-persists any view would
otherwise flatten every newer filter on the box to `unknown`. Anything
unreadable — a filter type, a kind, a clock, a window, a detent, a
shelf, a seed — resolves **honest-absent**: never vacuously true, never
silently dropped, never a reason to lose the view it sits in. A layout
is the one exception and degrades to `flat`, because a render can fall
back and a question cannot. And kurji reads the blob's raw bytes at its
own load site, so no key and a failed decode are different answers, a
failure is loud, and every view that *can* be read is kept one at a
time.

**Item 0's three holes, closed 2026-09-23.** Item 0 kept the *type* it
couldn't read; it did not keep the *words*, and it kept only what
`View` could decode. So: (a) a view that failed to decode **whole** — an
unknown `layout.name`, not an unknown filter — was kept in the log line
and nowhere else, and `persist_view` restates the whole blob on any
write by any owner, so the next write anywhere erased it from the spine
(a lost home view then read as healthy, `ensure_home` having re-minted
it); (b) `Window`, `Clock`, `Detent`, `KindFacet`, `ShelfFacet`,
`Order` and `Shape` answered the literal `unknown` for a word they
couldn't read, so one write through an older box re-spelled every newer
box's `{"within":"45d"}`; (c) the client rebuilt a `date_range` payload
from `from/to/within/clock` alone, dropping a newer key the first time
the When strip edited it. The spine now keeps an undecodable view's
**JSON, by id** (`DB::unread_views`, carried through `DBData`, the fold
and the repair path) and every write puts it back verbatim — a blob
that cannot be built is a write that doesn't happen, never a shorter
one; every unknown word rides inside its variant (`Window::Unknown("45d")`)
and comes back as the same bytes; and `make_filter` starts from what it
was given. Gates: `slepau/kurji/src/db/spine.rs:an_undecodable_view_survives_a_later_write`,
`slepau/kurji/src/db/views.rs:an_unknown_window_keeps_its_words`, and
the client pin in `web/apps/kurji/views.test.js`.

**Two gaps left after those, closed 2026-09-23.** (a) **`Seed` was
not lossless.** It is adjacently tagged like `Filter`, and serde's own
`#[serde(other)]` is a hard error there — *"invalid type: map, expected
unit variant `Seed::Unknown`"* — so a `Near` whose seed kind a newer
box named was swallowed **whole** by `Filter::Unknown`: the JSON
survived on disk, but the view stopped saying it was a near question at
all (its dimension and its chip read `unknown`, and the seed's own kind
was no longer anywhere in the answer). `Seed` now carries
`Unknown(serde_json::Value)` over a `SeedWire` mirror, keeps **the JSON
it arrived as**, and writes it back byte for byte; a seed kind this
build can't read is still `Filter::unreadable`'s one sentence, and it
is never sent to lanli — `meaning_of` and `view_counts` skip every
filter that answers `unreadable()`, so the positive-list rule
`Filter::is_local` states holds at the value-level unknowns too. (b)
**One undecodable view cost the whole savefile.** `DBData` held `views:
BTreeMap<ViewId, View>` under a derived read, so one view whose shape no
catch-all covers failed the *entire* parse — and that parse is the
recovery ladder's savefile rung (`common::init::read_db::<DBData>`),
which logs and answers `None` on any decode error and walks on to the
pool head or an empty world; a sealed head goes through the same shape
in `seal::fold_pool_head`, where a decode error refuses the boot
outright. `DBData` now reads through a full field mirror
(`DBDataWire`, `views` as raw JSON) and decodes one view at a time: the
readable ones into `views`, the undecodable ones **verbatim** into
`unread_views`, a loud `error!` naming every id and its decode error,
and a readable view winning a duplicated id. Gates:
`slepau/kurji/src/db/views.rs:an_unknown_seed_keeps_the_json_it_came_in_as`
and
`slepau/kurji/src/db/def.rs:one_undecodable_view_does_not_cost_the_savefile`.

**1. A window rolls.** `Filter::DateRange` gains `within`
(`"7d" | "30d" | "90d" | "365d"`), resolved at read time and never at
mint time; when set it wins over `from`/`to`. `ensure_starters` mints
*recent arrivals* with `within: "30d"`, and a boot pass unfreezes the
ones already on disk — `starter: true` only, and only the one we
minted. A person's own absolute range is their question, and a trip
*is* a real range.

**2. A date filter names its clock.** `taken | created | mtime`, absent
meaning `taken`, which is what every blob written before the field
meant. There is deliberately **no ladder inside a filter** — a ladder
makes "when do I *not* know?" unanswerable, which was the whole
complaint — so the cost is reported instead: the counts door answered
`undated: {taken, created, mtime}` over the membership as it stands,
before anyone picks (retired 2026-09-26, item 6). An absent date still
isn't in a range; it is no longer *invisible*.

**3. A shelf and a machine.** `Filter::Shelf(keep|tuck|system)`
resolves through lanli, because it is a judgment — and being a
judgment, a drop into a shelf view is a told, so `POST /correct` grew a
`shelf` for the word to land in. `Filter::Machine` reads the tree's own
`hosts/<machine>/…` keying as a range scan per named machine per
resolve. Neither a denormalized field nor a maintained index would have
been honest: the same bytes live on several machines — the play's own
headline is that three machines' `Downloads` are one box — and
`tree_mut()` hands `&mut Tree` to four callers, so there is no
chokepoint to maintain an index at.

**4. Eight kinds, one classifier.** `KindFacet` gains `text`, `archive`
and `code`, and stops deciding them itself: it calls
`smuni::rules::kind_of_parts`, the one classifier the whole house shares,
so `kind/code` means one thing in the whole house.
`other` means *other*, not *unclassified*.

**5. `tree` is a layout — on the wire, and in both renderers.**
`Shape` gains `Tree`, and a `tree` view's paged rows carry the `paths`
the snapshot's `facts/places` door names (the same `DB::place_facts_of`
reading, so the two surfaces cannot disagree). The web draws it
(`tree.js`, `TreeBox.svelte`); the mount renders it as real directories
(`dacru/src/kurji.rs`) — the same rules with none of the grid's
arithmetic: no depth cap, no box cap, nothing folded away, because a
mount that hid a member would be lying about the corpus (see
`docs/dacru.md`, the views tier).

**6. Live counts, one door.** `POST /kurji/views/counts` takes
`{membership, candidates, buckets?}` and answers `{total, counts:
[{filter, count, add}], undated, histogram?, complete, reason?}` in one
pass, with every meaning filter — the question's and the chips' —
fetched from lanli in **one** `POST /lanli/members` before the scan.
Two rules make it honest: a candidate's `count` is scoped to **every
dimension but its own**, so a chip shows what it would leave standing
rather than what it matches in a vacuum, and `add` is what it would let
in that the question doesn't already hold. It reads and never writes —
the builder it replaces PATCHed the real view once per candidate, eight
spine writes to read seven counts. A chip lanli couldn't answer is
`null` with a reason, and the rest of the rail still answers.

*Retired 2026-09-26 (the owner's ruling). The door is gone: it had no
client caller — the rail has priced its own chips off the sweep since the
engine landed (`docs/room.md` §4) — and it could disagree with
`resolve_view`, because it priced the membership alone: no `fence.out`,
no `folders_out`. A view's price must be its resolve; one door.*

**7. The rule labels — a bug, fixed.** `camera`, `screenshot`,
`whatsapp` and `download` reach the index at last, at score **1.0**: a
rule is deterministic, and nothing in the house is more certain.
`smuni::rules::judge` had been writing them onto `Facts.labels` every sweep
and nothing had ever read them, so the highest-volume meaning on a box
with no model was invisible to every view, every facet and the room that
makes them. A rule and a judgment share one namespace on purpose.

**8. A filter is a score.** The float used to be thrown away twice —
`render_labels` gated a group's own topic at `LABEL_CONFIDENCE` and
dropped the rest, and the index had no slot for a number anyway, so a
placard that was 0.95 sure and one that barely cleared 0.6 were the same
claim. lanli's label and event maps are scored now, the render keeps
everything, and the *reader's* floor decides: **certain · likely ·
maybe** (0.80 / 0.60 / 0.01), named by outcome and never shown as a
number. Absent means `likely`, exactly today's gate, so nothing anyone
sees moved. Two things that must both hold are worth the weaker of them:
min of max. And the same bug's unreported half closed with it — events
and parts' labels were filed with **no confidence check at all**, as if
the model were certain.

**9. Order is part of the question.** `View.order` = `newest | closest`,
defaulted so every existing blob loads. The person's own mode, which the
view remembers — never a side effect of tapping a chip. `closest` is not
the gate: membership stays min-of-max and this field touches none of it,
and with nothing to be close to the mode is disabled rather than
silently equal to `newest`.

**10 and 11 — built 2026-09-09 (lanli's half).** `resolve::Filter`
gained `near`, answering scored through `POST /members` like every other
clause, and `Seed` is an item, a word, or a whole place; a word is
**embedded, never looked up**. Two things the items got wrong, both
found by measuring. One number cannot serve all three seeds — a word is
one token against a fifty-token recipe and an item is a recipe against a
recipe, and the two sit a factor of five apart (0.10 and 0.55) — so the
default follows the seed kind and `threshold` overrides. And a **detent
is not a threshold**: a detent is confidence in a judgment, a cosine is
a distance, and one float cannot mean both, so `near` carries
`threshold` alone. A word seed's entire population lives under 0.34;
asking for `certain` would have answered nothing and read as an empty
corpus rather than a mismatched unit.

Item 11's three lessons all landed, and a fourth arrived from the data.
The per-record vector carries the name (twice), the folder's own words
and the kind beside the meaning it shares, so two records with the same
labels are no longer the same point; the recipe is a version contract
and the sidecar's key carries its version. Membership is
`resolve::gate_scores` (min of max) and rank is `resolve::rank_scores`
(the weighted mean) — two named functions, with a test that makes them
disagree about who comes second. A literal hit is a floor and rises from
it, never a clamp to 1.0. `POST /closest` loosens every clause to the
widest detent and answers a **union rank, never a gate**. The fourth:
word seeds do not separate at any absolute number — *guitar* needs a
floor above 0.170 to keep a taverna photo out and *grandma* one at or
below 0.131 to keep a chapter in, and no number is in both — so the
floor is coarse recall and the rank is the real answer.

**10 and 11 — kurji's half, the same day.** The two halves were built
without meeting and joined afterwards, which is where the bug the shape
was always going to have showed up. `Filter::Near` stops being honestly
absent — `unreadable()` narrows to `Seed::Unknown`, a seed kind a newer
box named — and goes out as `{"near": {"seed", "threshold"?}}`, the
`Seed` re-serialized verbatim because both sides spell it the same way.
**It never carries a detent, and nothing on this side floors its answer
by one either**: `Filter::floor()` answers `0.0` for a `Near`. It used to
answer `likely`'s 0.60, and a word seed's whole population lives under
0.34 — so every member would have been cut and the view would have read
as an empty corpus rather than as a mismatched unit. Usually kurji sends
no `threshold` at all and lets the seed kind decide.

`Order::Closest` gets its number from `POST /lanli/closest`, asked once
per page with no lock held, and applied as a **stable** sort over the
membership already decided: a score for a record the view doesn't hold is
dropped, and a member lanli says nothing about is *unranked, not last* —
it keeps newest as its tie-break. The membership is byte-identical either
way and a test says so. With nothing to be close to, or no librarian to
ask, the page falls back to newest **and says so in the answer**, because
a page that claims an order it didn't apply is a page that lies.

And the one place lanli's fixed answer shape cannot carry the truth:
`/members` answers an empty set both for "nothing is like this" and for
"I never found the thing you pointed at". kurji draws that line itself,
off the two namespaces it is authoritative about — its own record ids and
its own tree — so a seed naming a file this box doesn't have is
`complete: false` with a reason, never a zero. A word is never unaskable,
because it is embedded rather than looked up.

**2026-09-22, the ground under a correlation slider (recon, no door
built).** A `near` word clause already *is* a per-word score list: one
`POST /lanli/members` with `{"near":{"seed":{"type":"word","value":…}}}`
answers `[[media id, cosine], …]` for the asker, and the room already
holds it as `Map<id, score>` (`web/apps/kurji/snapshot.js`'s
`lanli_clause`, `engine.js`'s `case "near"`). Three numbers a slider
would still have to carry. The set is cut server-side at the seed's own
threshold — `NEAR_WORD` 0.10 for a word, `NEAR_LIKE` 0.55 for an item or
place (`slepau/lanli/src/near.rs`) — so dashes below the cut never
arrive unless the ask carries `"threshold": 0.0`. A record whose
**name** carries the word is lifted to `LITERAL_FLOOR` 0.6 whatever its
cosine. And a record with no vector (unless its name carries the
word, the one row the scan cannot see) or a zero cosine is absent rather
than a dash at 0. So the existing door answers "every hit" for a typed
word once it is asked at 0.0 — at the price of the lift and the absent
rows — and a raw, complete list is a small `near` extension (a flag that
skips the lift and names the missing) or a new route, not a new
subsystem. The cut itself costs nothing once the list lands: an uncut
1,077-row answer is ~34 KiB of JSON, and the browser's own scan of
1,077×256 f32 is 0.46 ms (node, measured 2026-09-22). Shipping the
floats instead needs 539 KiB of f16 and still cannot answer the typed
word without a second door — the weight table is 15 MB.

**2026-09-23, the editor's half (the recon's ground, used).** The view
editor's Words strip now draws that correlation itself. A word is either
the librarian's own words (`text`) or the bar — a `near` word clause whose
`threshold` is a draggable cut — and the row buckets the landed
`Map<id, cosine>` at 0.05 into twenty cells, with per-hit ticks only while
a cell is sparse enough to read (`web/apps/kurji/correlation.js`). Two
things the wave measured, both the next one's business. **The island now
asks `near` at `threshold: 0`** (`snapshot.js`'s `lanli_clause`), the
widest cut on the cosine axis, so the cut slides locally with no new ask
— the trade `min: 0.01` already made for text; a cosine of zero is never
hit (`slepau/lanli/src/near.rs`'s `score > 0.0`), so nothing that could
answer is left out. And **the recon's raw flag is still the honest gap**: the
client can only *guess* a name-literal lift (score ≥ 0.6 and the word in the name,
`correlation.js`'s `is_lifted`), a lift whose cosine is negative sits
below the floor undetected, and a record with no vector is simply absent
with no word about why. The door ask the next wave owes is one flag on
`near` that names the family and the missing; the bar already has the two
kinds and the gap drawn, waiting for it.

**What the doc didn't say, said out loud.** The vector that separates
siblings is a *weaker* duplicate detector than a content-only one, by
construction. A re-export that changed both its name and its folder — a
photo off a camera roll (0.559), notes renamed off a phone (0.794) —
does not fold at 0.88, and the fixture says so rather than hiding it
under a lower threshold that would fold two invoices from two suppliers
(0.770). Rung 0's dHash still catches re-encoded pictures and the stem
rung still catches a plain rename, so the gap is *a rename plus a move,
of text*: real, small, and named for a measurement on an actual library.

**5, 7 and 10 — the web's half, the same day.** The four things the
ported builder named and couldn't build are built, off the doors that
landed beside them. **`tree` is a layout you can see**
(`web/apps/kurji/tree.js`, `TreeBox.svelte`): a view's page says where
each record lives, asked only by the renderer that needs it, and the tree
folds those paths **by name, not by path** — three machines' `Downloads`
are one box, which was always the headline. Corridors are skipped, a lone
top box is lifted and named, a sub-box under a handful folds back into
its parent's cells, and a child that can't fit dissolves rather than
clip, because a clipped box is a lie about size. Where the play cut at
twelve boxes and silently lost the rest, the rest dissolve into the cells
beside them and the line says how many — and it keeps "in no folder at
all", "from the smaller folders" and "inside the lifted one" apart, so
nothing that has a folder is drawn as if it hadn't one. A record really
in two folders gets a cell in **both**: showing it once would hide a real
place, which is the same lie the name-merge exists to remove, so a box's
total is placements, not records. Paths stay **output** — there is no
folder picker and there never will be.

**A folder wears its meaning** off one `POST /lanli/colours` for the
whole tree: hue is the dominant anchor, chroma is the purity, folders
that disagree go grey, and a folder the box said nothing about gets no
colour at all. **A chip paints**: hovering one lights the records behind
its own number — the counts door's `ids_for` until that door's
2026-09-26 retirement, the rail's own sweep since the engine landed
(`docs/room.md` §4) — collected in the same pass as the number so the
paint and the pill cannot disagree, and a list the box couldn't get
paints nothing and says nothing, because an empty set drawn as a paint
reads as "none of these". **A label's slab wears the
basis**, since a bare word can be placed now; a person's name keeps its
distinguisher, because a person is not a topic and every name in a
household would land on `family`, which would paint the People bar one
hue and destroy the only job it has. And **an order that couldn't be had
says so** on the page, quietly, with the reason, while `complete` stays
true because only the render fell back. Per-record *strength* is still
never invented — but it is no longer absent: `GET /lanli/marks` ships
the librarian's own scores to the room (`docs/room.md` §2), so the
strength a cell wears is a number lanli wrote, floored exactly where
the server floors it. There is still no such number on a paged answer,
and deriving one from anything but lanli's word remains what this
design refuses.

**A consequence worth writing down.** Item 10 assumed the colour basis
would have to be clustered once per box and frozen, which is a
persistence problem, a migration problem, and a "two boxes disagree"
problem. With the model vendored, **an anchor is just an embedded
phrase**: `embed("music and audio")` is the same 256 floats on every box,
forever. The legend printed once stays true by construction rather than
by each box clustering and hoping.

**2026-09-23, what the room says when the box didn't answer.** The client
half of the same honesty rule (`docs/room.md` §2/§3/§6). Three places the
web had to be taught to read this document's own refusals rather than
improvise around them. **`Filter::unreadable`'s sentence is the room's**,
verbatim: a kind, window, clock, seed kind or detent this build doesn't
speak — or a payload in a shape the wire never had, which the box keeps as
`Filter::Unknown` rather than refusing — makes the whole question
unanswerable locally too, in all three groups, with the sentence where a
number would have been (`web/apps/kurji/views.js`'s `UNREADABLE_LINE`).
The client's one read of the wire is a per-kind table (`FILTER_KINDS`: the
fields, the normalization, `judges: facts|marks|ask|tree`, whether a
`/lanli/members` ask is owed) — every key, every cache and the engine's
judgement ride it, which is what both sides of a future cross-language
parity fixture (one vector file of filters and their canonical reads) are
to be written against. **`GET /kurji/facts/mine` states no total** (`MinePage` carries
`rows`, `more` and the first page's `arriving`/`now` only), so the room
never sells the pages it pulled as "of N" the library: a walk that stopped
early is a `partial` state with the door's words, not a denominator.
**A failed `GET /lanli/marks` is unanswered, not an empty vocabulary**: the
marks-judged clauses settle and every marks-fed strip reads `…`, because a
read that failed is not a library with no labels in it. A refused
`POST /lanli/members` is a state of its own (`{refused: <sentence>}`),
distinct from the `null` that means an ask is still out.

## What lanli is, under this design

lanli's engine survives whole — the floor, groups by provenance,
evidence (looks, reads, listens), one judgment per group, told, the
scoping invariant, every budget and cache rule (`docs/lanli.md`).
What changes is where its output lands: **lanli writes placards, not
shelves.** Its meaning — kinds, dates, people, events, labels,
captions, transcripts, `when_guess` bands — becomes the vocabulary
kurji's views filter by. The librarian still never asks, never moves,
never notifies; now it also never *shapes*.

Two additions from this settlement, **built 2026-09-08 (seam 6)**:

- **The device profile.** `hosts/<machine>` is already a group; its
  judgment's `what` — sharpened as children's judgments land — is the
  machine's profile ("a personal dev laptop, photos and tax paperwork,
  active 2014–2019"). Rhythm joins the evidence: mtime recency curves
  per subtree, zero-cost, the "day to day" axis no listing shows.
  Worn as the group's placard, corrected by a told, never announced.
  `GET /devices` (`slepau/lanli/src/profile.rs::device_profiles`) answers
  every machine the asker owns any of — `{machine, what, shelf, label,
  when_guess, rhythm}` — from the judgment cache and `crate::rhythm`
  alone; rhythm is a plain `active <year>` or `active <first>-<last>`
  line off `Facts::mtime`, folded recursively over a group's own subtree
  (`rhythm::subtree_members`). A told targeting the machine's own group
  id already reaches its prompt through the correction mechanism seam 3
  built (`judge::canonical_input`'s `told:` lines) — no new plumbing
  needed for "corrected by a told, like everything else."
- **The person profile.** Told facts about the *person* — how they
  want things filed, named, dated — brief every judgment, and tavla
  reads the same profile into its context, so the mouth and the
  memory are one entity to the user. lanli owns it (it is told data:
  non-regenerable, savefile-whole, author-deletable); tavla consumes.
  `POST /profile {text}` / `GET /profile` / `DELETE /profile/{id}`
  (`slepau/lanli/src/profile.rs`, `ProfileNote`) — the same shape
  `told` gets, minus a `b3s`/`group` target, since it is said about the
  person, not a content. `judge::canonical_input` carries a `profile:`
  line per distinct thing an owner has said, newest first, capped like
  `told:` — evidence for every group they own, never an instruction
  (`judge::SYSTEM_PROMPT` says so explicitly). `JUDGE_VERSION` bumped to
  v4 for both new evidence lines — v5 since, with v4/v3/v2 still standing
  (`judge::PREVIOUS_VERSIONS`).

  **A small vocabulary door rode along**, carried from the view
  builder's own gap (`docs/kurji.md`'s "Where views are born" promises
  "3 people named, 14 events guessed, 61 things that look like
  invoices"): `GET /vocabulary` (`resolve.rs::vocabulary`) answers every
  label/person/event name with a real count, scoped to the asker,
  answered from the index and `told` alone — one `{filter: {type,
  value}, count}` row per name, the exact shape `web/apps/kurji/views.js`
  already renders (`inventory_line`). Never a model call.

## The watched home — churn discipline

**Built 2026-09-08 (seam 7).** `dacru watch ~` makes the corpus a
living thing, and two guards keep it from flooding meaning-spend
(dacru's skip ladder already guards the byte-spend at the door),
both in `slepau/lanli/src/pass.rs`:

- **Evidence waits for stillness.** Every save is a new blake3; no
  look, read or listen is spent on a hash younger than `SETTLE_SECS`.
  The floor still renders new content instantly — only the meaning
  spend waits for the file to sit still. `SETTLE_SECS` is the one knob
  `crate::arrivals` already minted for the settle line — shared, not
  duplicated (`pass::settled`) — and the gate reads `Facts::mtime`, not
  `created`: `created` is when kurji's *record* was made, which is
  "now" for every file a bulk ingest ever touches, so gating on it
  would delay a whole machine's first pass by `SETTLE_SECS` regardless
  of the bytes' real age. `mtime` is the source machine's own report of
  when the content last changed — an old drive settles on arrival, a
  running build's own output never does, for as long as it keeps
  rewriting it. Applied to `look_pass`'s and `hear_pass`'s candidate
  queues and to `judge_pass`'s per-group wants-check (any member still
  young holds the whole group back); a fact with no mtime at all is
  never gated.
- **Churn queues last.** A path that changed five times today is the
  desk, not the library; it goes to the back of the evidence queue
  and the front of nobody's. `DB::mark_churn`
  (`slepau/lanli/src/db/grouping.rs`) fingerprints
  every group's member set once a pass and counts how many times it's
  changed since midnight UTC — runtime-only, like `Patience`: a
  restart forgets today's count, which only ever costs a churny place
  its demotion for the little while it takes to change once more.
  `look_pass`/`hear_pass` weigh a candidate's own group's churn right
  after the nudge; `judge_pass`'s queue sorts by it the same way.

## Seams — each pays alone

1. **The corpus widens — built 2026-09-08.** kurji keeps
   records for everything the pool holds, not just gallery kinds; the
   `curated`/`kept` tier retires from the record — the "added by hand"
   starter view takes its meaning job (provenance is a fact),
   demand-driven conversion takes its scheduling job (thumb on
   request, pre-warm what views render or a drop brings, probe budgeted
   attention-first). Gate: a whole-home ingest leaves the gallery view
   identical and mints zero thumbs until a view or mount asks.
   **Amended 2026-09-25 — a page of facts is an ask.** `GET /facts/mine`'
   rows are the field's cells (`docs/room.md` §2), so the snapshot door
   queues the thumb door's own small rung for the ids it is about to render
   (`attic::prewarm_thumbs`, background priority, only what is genuinely
   missing) — a page's demand signal, bounded by the page, never a sweep of
   the attic. Nothing on the ingest side moves.
   **Amended 2026-09-22 — a drop is its own demand signal.** `media_post`
   queues the record's own policy rungs (`INITIAL_VERSIONS`) the moment
   the file lands, through the same one door the pages use
   (`socket::prewarm_page`, background priority, and only what is
   genuinely missing). A file a hand dropped is a person's act, and the
   tile it becomes asks exactly those rungs — so the picture paints from
   a pre-warmed rung instead of waiting out a cold derive. The ingest
   door (`/kurji/ingest/*`) is unchanged: a whole-home ingest still
   mints zero conversions on its own.
2. **Views stand up — built 2026-09-08.** membership + layout +
   starter set, read-only: the UI builder with live counts, the
   socket door dacru renders from. Gate: the wedding view and the
   research view of this document render in both surfaces from one
   definition — proven this far as one `DB::resolve_membership` behind
   both a socket and a REST handler
   (`slepau/kurji/src/socket.rs::the_socket_and_the_rest_door_agree_on_one_views_definition`);
   the mount surface itself is seam 4. **The meaning half crosses too,
   as of 2026-09-09** (the hardening plan's S4). That first test
   crosses the *folder* view and fakes the meaning view absent inside
   it, as its own comment says, because lanli's `/resolve` was a
   sibling seam when it was written. It is joined now by
   `socket::tests::the_socket_and_the_rest_door_agree_on_a_meaning_view_too`,
   which takes one label view through `views_get` and
   `views/{id}/paged` and requires the same membership from both,
   narrowed in both directions a librarian's answer has to be narrowed
   — a record it names that the asker doesn't own, and one under the
   view's floor. Everything under the fake is real: the floor, the
   owner's corpus, the fence, the page. What it fakes is the transport
   to lanli and nothing else, so `closest`'s rank still wants a real
   librarian.

   The two quiet-librarian tests stay, because a librarian that can't
   answer is a different failure than one that can:
   `views::tests::views_get_members_are_honestly_absent_when_meaning_cant_resolve`
   for the REST door and
   `socket::tests::a_view_needing_a_down_lanli_answers_honestly_incomplete`
   for the socket.

   Note for anyone widening this further: the fixture the hardening
   plan believed existed did not. The `MeaningAnswers` helpers live in
   `db/views.rs`'s own tests and reach `DB::resolve_view` directly,
   which neither door goes through — both call the librarian
   themselves. The thread-local stand-in at the transport
   (`views::fake_lanli`) was built for this gate.
3. **The fence — built 2026-09-08.** Drop-in/drag-out as tolds,
   refusals with a sentence, the honesty line. `DB::resolve_view`
   answers `DB::resolve_membership` minus `fence.out` (the 2026-09-22
   ruling below — before it, `fence.in_` was folded on top), so a
   mount and a web listing can never disagree;
   `DB::fence_plan`/`DB::fence_commit`
   are the verbs (`DB::fence_view` is the both-in-one wrapper the
   in-crate callers still use), `DB::view_edge` the honesty line
   (`slepau/kurji/src/db/views.rs`).
   **Fixed 2026-09-08 (the blind hunt's first red):** every meaning
   filter is asked of lanli *before* a DB lock is taken and over an
   async client (`views::lanli_resolve`, `views::answered`), and a
   drop-in's told is said between `DB::fence_plan` and
   `DB::fence_commit` with no lock held. It used to be a blocking
   client inside the async handlers, underneath a held read lock —
   which meant the meaning half of every view answered *nothing at
   all* on a box that actually had a librarian, and looked healthy
   only because no shipped config named one (`config/kurji/dev.toml`
   now does). Gate: a drag-out survives a re-sweep
   (`db::views::tests::a_drag_out_always_works_and_survives_a_resweep`);
   an undated drop into a date-range view refuses politely
   (`db::views::tests::an_undated_drop_into_a_date_range_view_refuses_politely`).
   **Rebuilt 2026-09-09 (the hardening plan's S2):** the told-then-commit
   gap closed — the plan carries the view's edit generation, a commit
   whose view moved answers `409` with "The view moved while we were
   asking — try again.", the tolds already said are taken back, all
   four verbs refuse per id in `refused`, and neither side of the fence
   grows past 4096 (the drop-in ceiling enforced at plan time, so a
   doomed id never costs a sentence). See "The fence" above; gates
   `a_stale_fence_plan_refuses_instead_of_applying`,
   `a_refused_commit_unsays_its_tolds`,
   `fence_ids_that_arent_yours_dont_land`. Since 2026-09-23 that `409`
   is the *adding* half's alone: an erasure-only commit applies against
   whatever the view has become.
   **Ruled 2026-09-22 — the question is the whole rule.** The owner,
   on a view whose fence held 23 hand-added ids and whose draft
   question matched nothing: *"ALL the filters interact with one
   another (one isn't higher than the other)."* `DB::resolve_view` no
   longer unions `fence.in_` over the membership — it is
   `resolve_membership` minus `fence.out`, full stop — and the web
   room's local sweep does the same. `fence.in_` stays the record of a
   drop (the told, the sentence, `unin`), and the two writers that had
   used it as membership retire: `put_on_the_counter`'s mirror and
   `migrate_hand_promotions`' fold. The "added by hand" starter's
   question now says what the hand's two ways in are — `arrival: drop`
   **or on the counter** — so a promotion shows up because the question
   holds it, not because the fence outvoted the filters. A drop-in
   whose question still denies the file is answered honestly: the told
   is recorded, and `added`/`refused` say the question doesn't hold it.
   **Fixed 2026-09-25 — a dropped flow still takes back what it said.**
   The route's 30 s timeout (`slepau/kurji/src/serve.rs`'s
   `short_timeout`) and a closed tab both drop the handler future, and a
   dropped future runs none of the take-back — so a multi-file drop could
   leave sentences standing in the person's voice for a membership that
   never happened, with no `409`, no log and no trace. Every sentence
   that lands now goes into an `Escrow` (`slepau/kurji/src/views.rs`):
   the committed `fence.in_` releases its told — the record of what the
   person grew — everything else is taken back, and a drop with
   sentences still held hands them to a task of its own through the
   pen's `detached` handle, so neither the flow's own death nor a second
   timeout interrupts the taking back. The intent of each told is logged
   *before* the say, because a `/correct` in flight when the future died
   leaves no id here to name it by. Gates:
   `slepau/kurji/src/views.rs:a_dropped_fence_flow_still_takes_its_tolds_back`,
   `slepau/kurji/src/views.rs:a_dropped_fence_flow_keeps_the_tolds_its_commit_landed`,
   `slepau/kurji/src/views.rs:a_dropped_fence_flow_does_not_cancel_a_take_back_under_way`.
4. **The mount contract — built 2026-09-08.** `tree/` door retires
   into the root; views render under `kurji/`; the single-view
   collapse with both forms resolving. Gate: a fresh mount lists
   exactly four doors; the user's root folders ride the old tree
   machinery unchanged (first half, `docs/dacru.md`'s "The mount
   contract"). Second half: every view a person has renders as
   `kurji/<view>/` — the counter room's own placeholder/open/read
   machinery reused wholesale, group layouts (`by-date`, `by-kind`)
   as subdirectories, `Datetime` names off immutable facts with a
   plain `_2` on collision, `.librarian` and a status file per view
   root — proven in-crate against a fake wire
   (`dacru/src/kurji.rs`'s views-tier tests), the same validation
   shape M3's dock room already uses; a real kernel mount is still
   the only thing that can prove the FUSE syscall wiring itself.
   `by-person`/`group-by-<label>` degrade to one `ungrouped/` bucket
   until dacru has a meaning door of its own — a follow-up, not a
   silent misgroup. **2026-09-09:** `by-kind`'s buckets speak the
   record's own eight kind words instead of five mime families, a
   layout this build can't draw lists flat instead of failing the
   tier, and `.status` renders the paged answer's reason — see "Two
   renderers, one spec" and "Honesty" above.
5. **The rename — built 2026-09-08, phase 8's first item.** `media` →
   `kurji`: the crate (`slepau/kurji`), the web app
   (`web/apps/kurji`, its parcel target and island-registry entry), the
   config folder (`config/kurji/`), the routing table's own entry, the
   door's label, and the env prefix (`MEDIA_DB_PATH` → `KURJI_DB_PATH`;
   the old doubling `MEDIA_MEDIA_FOLDER` reads `KURJI_MEDIA_FOLDER` now).
   Seam 5 was deliberately held back through phase 7 so the shape could be
   proven under the old name first, and taken *before* phase 8's expensive
   lanes (`test e2e`, `test app`, a real mount) so they prove the renamed
   shape rather than proving one shape and shipping another.

   **A clean cut at the door, and one asymmetry underneath it.**

   - **`/kurji/*` is the only prefix.** No alias, no deprecation window,
     no `/media/*` still answering quietly. Everything on a box — the
     node, the web dist, dacru, the app — updates to the same binary
     together, so there is no older client to stay compatible with, and a
     second spelling would only be a second thing to keep true.

     **The one casualty, named 2026-09-09 (the hardening plan's S7):**
     a `/media/<id>` URL that a person typed *into a note* is content,
     not a route this repo controls, and those 404 now. The `(media/<id>)`
     embed is fine — it is rewritten at render time
     (`slepau/chunk/src/format.rs`, `embedded_media_uses_canonical_keys`),
     so every picture and video in every note still resolves. What
     doesn't is the plain link the editor used to type when a single
     file was dropped onto a text selection; it writes `/kurji/<id>`
     today, and the old spelling survives only in note bodies written
     before the rename. Until now that was acknowledged in one comment
     in `web/apps/chunk/pages/Edit.svelte` and nowhere a person would
     look. Nobody has asked for a rewrite pass over stored bodies, and
     a redirect would be the second spelling this bullet refuses — so
     it stays a casualty, written down.
   - **The data at rest moved later, under the clean-install rule
     (2026-09-11).** For a while `KURJI_DB_PATH` still read
     `node/media.db.json`, because `common::utils::pool_dataset` derived
     a box's pool dataset name from the DB file's *filename*, and
     changing the value would have booted a fresh empty spine on every
     existing box and orphaned every sealed head it holds — a blank
     gallery. D4 named the dataset outright (`POOL_DATASET`), which freed
     the file name, and the clean install — no box in the field, `.tmp/`
     wiped between runs — let the values follow: `KURJI_DB_PATH` reads
     `node/kurji.db.json`, `KURJI_CACHE_PATH` and
     `KURJI_DB_BACKUP_FOLDER` follow, and the pool dataset is `kurji`.
     The serving folders (`node/media`, `node/media_cache`,
     `MEDIA_FOLDER`/`CACHE_FOLDER`) keep their names and the vreji rows
     stay `media_*`; they name the body of work, not the dataset.
     `slepau/talebox/tests/it/config_audit.rs` pins the dataset, and
     `common::conf::DATASET_ALIASES` still reads the retired spelling.

     The throwaway lanes (stack, e2e, drill, fed) already derived
     `DB_PATH` from the service name, so they carried a `kurji` dataset
     before this; every lane carries it now, and those homes are wiped at
     the start of every run either way.
6. **Profiles — built 2026-09-08.** Rhythm evidence
   (`slepau/lanli/src/rhythm.rs`) + the device profile placard
   (`GET /devices`); the person profile (`POST`/`GET`/`DELETE
   /profile`, `slepau/lanli/src/profile.rs`) briefing every judgment
   and read by tavla; the vocabulary door (`GET /vocabulary`) carried
   along. `JUDGE_VERSION` v5 (`judge::PREVIOUS_VERSIONS` holds v4–v2
   standing). Gate: the parlor answers "which machine
   has my tax stuff" from the profile, scoped to the asker — proven at
   lanli's layer by
   `profile::tests::the_device_profile_names_the_machine_with_tax_stuff_scoped_to_its_owner`
   (a machine's judgment mentioning tax paperwork answers for its owner
   and nobody else); tavla's own reading of the door is agent D2's seam.
7. **Watch discipline — built 2026-09-08.** `SETTLE_SECS` on evidence
   (`pass::settled`, gated on `Facts::mtime` not `created`) and churn-last
   ordering (`DB::mark_churn`/`churn_of`, `slepau/lanli/src/db/grouping.rs`)
   — the gates in `slepau/lanli/src/pass.rs`. Gate: a `watch ~` under a running build
   spends zero looks on build artifacts' hashes — proven by
   `pass::tests::a_look_waits_for_a_young_mtime_to_settle` (a hash whose
   mtime is "now" gets zero looks; the same hash once quiet gets
   exactly one) and
   `pass::tests::a_group_with_one_young_member_waits_to_be_judged` (the
   judgment half); churn ordering by
   `pass::tests::a_churny_group_queues_behind_a_quiet_one_even_though_it_would_win_on_size`.

## Open questions — parked, not lost

- **The `/_media/` handshake — a known edge, written down 2026-09-09**
  (the hardening plan's S9). kurji can hand a resolved file to nginx's
  `sendfile()` instead of streaming it (`MEDIA_XACCEL`, off by default
  — `docs/kurji_planner.md`'s serving endgame). Both sides have to name
  the same internal location, and only one of them can check: the
  renderer hardcodes `/_media/` (`scripts/nginx.nu`) and the service
  takes whatever the env says. Set the knob to anything else and every
  download 404s with nothing in any log to explain it — the last silent
  door left in this service. Every shipped config leaves it unset,
  every rendered flavor declares `/_media/` `internal`, and
  `slepau/talebox/tests/it/config_audit.rs`'s
  `the_shipped_configs_only_offload_under_media` keeps it that way, so
  the edge is only reachable by hand-editing a config. Closing it
  properly means the renderer taking the prefix from the same place the
  service does; nobody has needed that yet.
- **Per-IP rate limiting — declined 2026-09-09** (the hardening plan's
  R8). auth and chunk answer one request per 2 s per IP with a burst of
  5 (`common::utils::rate_limit`, plus a relaxed 5/s tier on some of
  auth's routes). kurji has `concurrency_limit(100)` and a per-route
  timeout and nothing else, and that stays. Four reasons, and the last
  one is a standing condition rather than an excuse:

  **kurji's write doors are the mount's doors.** `dacru` and the client
  core drive `/kurji/ingest/{have,blobs,blob,tree}` and
  `/kurji/tree/{mkdir,mv,rm,link}` (`client/src/batch.rs`,
  `client/src/canon.rs`). A home ingest is ten thousand files and a bulk
  rename is a thousand moves — legitimate bursts of exactly the shape a
  per-IP limit punishes. auth's and chunk's doors have no client like
  that, which is why the same knob is right there and wrong here; the
  test lanes already set `RATE_LIMIT_FACTOR=1000` to stop chunk's
  limiter from turning a mount burst into a crawl (AGENTS.md, under
  "Gotchas"), and that is the future this door would be buying.

  **The threat the finding names is the task queue, and a limit on the
  view doors wouldn't touch it.** The queue is fed by media GETs
  (`slepau/kurji/src/ends.rs` resolves, then queues what isn't built)
  and by the socket's page prewarm (`socket::prewarm_page`, which reads
  under the read guard and takes the write lock only when there is
  something to queue) — never by a view write. Rate-limiting only the doors
  it is safe to rate-limit would be a gesture at the finding, not a fix
  for it.

  **What bounds it today.** Conversion execution is slot-bounded and
  pixel-priced (`slepau/kurji/src/db/task/mod.rs`: a raster costs slots
  by its source pixels, at least one, never more than the box has);
  per-media versions are capped (`VERSIONS_CAP = 64`,
  `slepau/kurji/src/db/plan.rs`); wave 3 made the duplicate test a set
  lookup instead of a walk of the whole backlog and prices a task once
  at enqueue instead of re-weighing every candidate on every fill loop;
  `concurrency_limit(100)` caps requests in flight; every door carries a
  timeout; and every write door refuses a logged-out caller (`logged_in`
  on the mount's doors, `login_required` on the view doors). The cost of
  a flood is memory and queue time, not durability and not somebody
  else's data.

  **What would change the decision**: a queue that grows without bound
  in a real box's vreji rows; or a write door that stops requiring a
  login — `media.guest_posts` is precisely that door, off unless a
  keeper has made this box a guestbook, so a box that turns it on has
  already met this condition and should get the limiter; or a
  deployment where kurji faces the internet without the mount inside
  the same trust boundary. Any one of those, and the relaxed tier goes
  on first — the read doors before the mount's.

  The two comments that claimed a per-IP limit already existed were
  wrong and were deleted in wave 2 (`slepau/kurji/src/views.rs`), so
  the code no longer lies about this in either direction.
- **Content-keyed cache artifacts — parked 2026-09-09** (the hardening
  plan's D6). A derived artifact is named
  `hash_stable("{record id}:{version}")`
  (`VersionReference::filename_out`, `slepau/kurji/src/db/version.rs`),
  so the same bytes ingested under two records convert twice, and a
  delete-and-re-upload re-pays every rung of the ladder it had already
  climbed. Naming them `(blake3, version)` instead would survive that
  churn the way the originals already do — blobs are content-addressed
  (`slepau/kurji/src/db/blobs.rs`) — and would close a second, much
  smaller thing: the name is a u64 quint, so a collision would silently
  hand two records one cache file, with nothing anywhere to detect it
  (birthday odds ≈ N²/2⁶⁵ — negligible at household size, which is why
  it is a footnote and not a finding). The reason not to do it: it
  renames every cache file that exists, so the migration either walks
  the whole cache dir or throws away every warm artifact on every box,
  and **nothing has shown the churn is real**. The signal that un-parks
  it is evidence, not argument: tenant twins — two people ingesting the
  same file — or delete-and-re-upload churn showing up in a real box's
  vreji rows.
- **The sealer's pinned base — parked 2026-09-09** (the hardening plan's
  P10). The numbers, the reason and what would un-park it live in "The
  tier's two jobs" above, beside the record-memory figures they belong
  to; the short version is that `common/src/spine/seal.rs` is shared by
  every service with a spine, so it is its own effort with its own gate.
- **The write-semantics table — answered 2026-09-08.** Folded into
  "The fence" section above, verbatim, ahead of seam 3's build.
- **The terminal view grammar — post-1.0, 2026-09-08.**
  `kurji/search/` (resolves, never lists, no state outliving the
  readdir) is the terminal's real answer and already ships as a named
  bonus rather than a milestone. A parse-a-query CLI on top of it
  earns nothing 1.0 needs.
- **Carry cadence — answered 2026-09-08.** The second half answers
  the first: **the pool already chunks.** `pool/src/chunker.rs` is
  FastCDC (16K/64K/256K, `CHUNKER_VERSION` in every manifest, a
  streaming cut that holds one chunk at a time), so a rewritten 60 GB
  image is never a near-full re-seal — it is the changed chunks. The
  expensive part is the read-and-hash pass that discovers *which*
  chunks changed, and that is the only thing a cadence policy can
  spend or save.

  So the four modes collapse to two composable knobs per watched
  target, plus the wall we already have: **settle** (don't pay a pass
  on a file whose content changed less than this ago — the same
  `SETTLE_SECS` seam 7 gates meaning-spend with; one window, two
  consumers) and **at most** (never pay a pass on this target more
  often than this). `live` is settle at its default; `at-rest` is
  settle with a longer window; `daily` is `at most: 24h`, for a file
  that is *never* quiet, like a running VM's disk; `never` joins
  `dacru/src/rules.rs`'s skip ladder as a hand-placed rule and is
  receipted like every other refusal.

  The settle half ships with seam 7. The `at most` ceiling and the
  hand-placed `never` are a small dacru addition on top, and `watch ~`
  is honest on a dev box without them: the skip ladder already refuses
  build output, and the settle window already refuses the file being
  written this second.
- **The projects view — post-1.0, 2026-09-08.** It is the
  device-profile machinery one level down, and its interesting half —
  "which box has the newer checkout" — needs cross-machine freshness
  folded by dedup, which 1.0 does not build. Named as the starter
  set's likely fifth member on a watched dev box.
- **Sharing scope — answered 2026-09-08: the recipient gets their own
  overlay.** A shared view is scoped to the sharer's reads at render
  time; a recipient's fence writes into *their own* overlay of it,
  never into the sharer's. A view is one person's exhibition — a
  recipient must be able to take something out of their own window
  without editing somebody else's, and a recipient dropping *into*
  another person's view would be placement by proxy, which this design
  refuses everywhere else.

## Hardening (2026-09-09)

**Status: landed 2026-09-09; the plan's item 7 (the real-box smoke)
below is still owed.** The plan was
`kurji_hardening.md` — four read-only audits (dedup, robustness,
performance, seams), each with evidence citations, folded into seven
waves — executed 2026-09-09 and deleted when this section absorbed it
(`docs/readme.md`'s folded table names it too).
Ids like "the hardening plan's P2", above and in the code's comments,
resolve in the ledger at the foot of this section.

**Why it ran.** A real box with 263,388 records asked the room for its
places, and `GET /kurji/facts/places` paid for the whole box on every
page: every owned id, two whole-tree walks, a path string for every
entry — then truncated to the page. The request 408'd inside the 30 s
`short_timeout`, the client's 53 sequential pages retried, and the box
went deaf to every door while the walks ran. Wave 0 gave the facts
doors an index and a cursor (`slepau/kurji/src/db/facts_mine.rs`,
`one_places_page_stays_under_a_second_at_200k_records`, `#[ignore]`d);
the later waves took the write lock off the serving path and swept the
crate's locks, panics and hot spots.

**The numbers, debug, 2026-09-09** — the before and after this section
exists to keep:

| what | before | after |
|------|--------|-------|
| one `facts/places` page, 200k records + 500k entries | 30 s+, and the box hung (a 408) | ~51 ms |
| 200k journaled adds, the honesty benchmark | 238.3 s | 202.7 s |
| boot load, 200k records + 500k entries | 7.9 s | 7.46 s |

**Owed — the real-box smoke.** Item 7 of the plan's definition of done:
`dev up` on the 263k box and open the room — places load without a 408,
the box answers its other doors while they load, thumbs serve during a
conversion wave. The fix's acceptance is not complete until that box's
owner runs it.

**The ledger — what each id was, and where it went.** Every id the
plan minted is here, so the citations above and in the code's comments
resolve without the plan.

| id | what it was → where it went |
|----|------------------------------|
| I1 | the `facts/places` hang → fixed (wave 0); the incident above |
| D1 | a bare hash granted ownership, and read access followed it (attic handed the hashes out) → possession required; "The household stance" |
| D2 | a record with no blob, no detector (and the web door destroyed the bytes that would heal it) → `blobs::verify` at boot "knows"; a re-upload or the pool heals |
| D3 | renames never fsynced the parent dir, while the record commit was fsynced → the rename fsyncs its directory (no name without its bytes) |
| D4 | `settle` no-oped on a fresh land (reachable only given a pre-existing D2 anomaly) → the store is asked every time |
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
| S1 | one `tree`/unknown layout bricked the mount's views tier → the client mirrors `Shape` |
| S2 | `fence_commit` re-validated the view, not the plan → the edit generation, and tolds are unsaid |
| S3 | layout parity was loose both ways → "Layout parity, spelled out" |
| S4 | seam 2's gate was narrower than its sentence → the meaning-view test |
| S5 | the `_2` vs "hash tiebreak" contradiction → `_2`, `_3`, as built |
| S6 | `MEDIA_HW_ENCODE` bypassed the `KURJI_` prefix rule → fixed |
| S7 | old `/media/<id>` note-body URLs 404 → seam 5's casualty list |
| S8 | `/edge` failure carried no reason → `Edge.reason` |
| S9 | the `/_media/` handshake and a mis-wired chunk's claims → written down and pinned; "The `/_media/` handshake" above |

**Amendment (2026-09-21, from the cold grid's finding —
`docs/matrix.md`, "The cold grid's held connections").** The *wait*
half of P3 has one spelling now:
`slepau/kurji/src/db/wait.rs::build_or_come_back` owns the eta, the
`build_eta > patience` decision, the queueing, the caller's oneshot and
the error mapping; `ends.rs`'s versioned path and `attic::thumb` both
call it. `Wait::Viewer` is `media_get`'s rule, unchanged; `Wait::Cell`
is the thumb door's for an ask whose snapped rung is below its default
(`max` < 500 — `db/wait.rs`'s `GRID_RUNG`): never hold, queue at viewer
priority `10`, answer `202 + Retry-After`, and let the client's probe
re-ask. `media_get`'s waiting task now rides the conversion service's
mpsc (`AppState.task_tx`, through `MediaGet`) instead of
`db.wlock().queue(task)`, so a box on its way down answers its waiters.
Measured, 300 cold `max=125` rungs asked six ways: first asks answered
on the spot 0→300, first-ask p50 1929 ms → 1 ms, all 300 with bytes
98.5 s → 83.0 s (build-bound both sides).

**Finding (2026-09-21) — two asks per walk.** The lightbox asked
`GET /lanli/about` twice for every item a `→` opened: `gather`'s own door
(the walk's facts) and `relook` — the live refresh that exists so a told
word lands without a reload (`Details.svelte`). The second was not a
change: a subscription hands back a fresh object for the same record, and
`refresh` read identity (`view !== shown.media`). Counted in the dev box's
nginx log (`.tmp/nginx/dev/logs/access.log`): 142 duplicate pairs across 59
contents; 240 `/lanli/about` requests, **122 of them 429**. The door
answers one view per 5 s with a burst of 30 (`slepau/lanli/src/serve.rs`,
the relaxed tier — the bucket every view of that service shares, the
busy-box `/lanli/stats` poll included), so a few seconds of walking emptied
it. Fixed by adopting the live view at the turn: `with_live` in
`viewer.js` (now `Walker.turn`), and `viewer.test.js` goes
red if the adoption ever becomes a copy. A walk now owes only its *new*
neighbour's asks.

**Fixed the same day — a refusal is a fact, and the asks pace themselves.**
The hole that fix left: a 429 was invisible (`gather`'s doors were
`quiet()`, so a refusal read exactly like no librarian at all), and nothing
stopped the next walk — or the `/lanli/stats` poll behind the busy line —
from asking into the bucket the last one emptied. Now:

- `fetchE` keeps what the door answered (`web/common/utils/network.ts`):
  the rejection is still the `"<status> <body>"` sentence every caller
  matches on, with the response's `status` and `headers` attached, so the
  door's own `retry-after` / `x-ratelimit-after` is readable.
- `web/apps/kurji/lanli.js` is the client's half of the bucket: a refusal
  closes it for the wait the server named (no constant is guessed), a paced
  door refuses on the spot while it is closed — the ask never leaves — and
  `viewer.js`'s `Walker` prefetches no neighbour for the same window. **One
  bucket**, shared by `Details.svelte`'s walks, `Index.svelte`'s poll and
  now the question-driven asks, because every view of the service shares
  one in the server too. The poll also stands down while the lightbox is
  open: browsing has the bucket, and a busy line frozen mid-count beats a
  refused walk.
- **The typed asks ride it too (2026-09-22).** The last hole was the asks a
  typed question makes: `snapshot.js`'s `POST /lanli/members` (the settling
  set behind the Words tail and every chosen text/near pill) and
  `anchors.js`'s `POST /lanli/colours` (the rail's word tones) called
  `fetchJson` alone — no bucket, no refusal. The dev log's own sequence:
  nine `/lanli/members` asks in four seconds of typing (08:40:49–08:40:52,
  up to three in one second — the room's debounce is leading-edge + 300 ms
  trailing), the ninth refused at 08:40:52, then the lightbox's
  `/lanli/about` refused at 08:41:00. Now a held bucket means the ask never
  leaves the client at all, and a refusal of *any* ask — typed or walked —
  holds every other for the wait the server named, so the words keep their
  honest settling state instead of spending the walk's tokens. The debounce
  stays the room's own ~300 ms, and a word is asked once because a landed
  set is never asked again; an answer that lands after the question moved
  folds into the live cache rather than rewinding it (`snapshot.js`'s
  `ask_sets`, whose marks and landings read `cached()` at their own
  moment).
- A refusal is not silence in the inspector, and the voice rule is pinned
  both in the code and here: a *missing* lanli is silence (the box was never
  asked to have one — `Index.svelte`); a *refusing* one owes one quiet line
  where its words would have been, with the retry the lightbox already
  carries (`relook` → `Inspector.svelte`) — never a banner, never red.
  `gather` keeps the refusal on the bundle (`refused`, the ms the door
  named) so "not now" cannot read as "nothing to say".

**Finding (2026-09-21) — the filing line was the shelf, announced as
news.** `Librarian: 532 filed. Everything's searchable.` read `stats.facts`
— `db.facts.len()` (`slepau/lanli/src/db/data.rs`), the box's cumulative
count of contents the librarian holds facts for — so **any** busy window
re-announced it, whether or not the window itself filed anything. The dev
log (`.tmp/nginx/dev/logs/access.log`, 16:49–21:22) measured the noise: 769
`/lanli/stats` asks, 231 of them refused, 663 of the 768 gaps on the poll's
own 3 s clock, and the 17:14:03 window alone asking 107 times over five
minutes — 34 refused, each of the 73 answers the same 532 bytes. The line
spoke the run's delta (`filed_delta`): the baseline is the run's own first
answer (`Filing`) — the count when the queue last went idle was the other
candidate, but that baseline lives only in the page that watched it, and
persisting it would let another member's drop, a terminal `dacru ingest` or
the night pass arrive as this run's news — and it withheld a number it had
already said. A digest that filed nothing said nothing at all; a *missing*
lanli still says nothing; one quiet sentence, never red, never a banner.

**Fixed 2026-09-22 (the librarian audit's L1) — the line rides lanli's own
state, and the trigger moved to the ingest.** The delta was the right count
read off the wrong clock: the run still opened on a `tasks` edge — the
*webp derive queue* — so a browse of the attic (`attic::prewarm_thumbs`, queued
by the facts page) or a `dacru` ingest ended with a toast about the
librarian, and "Everything's searchable." was said before anything had been
read. `Index.svelte` no longer subscribes to `tasks`: a run opens on the one
ingest a component can witness — a drop (`post_many`) — and closes on
lanli's own clock, a sweep newer than the drop (`last_sweep.when`) and the
box's `facts` count held still for ten seconds (`SETTLED_SECS`; lanli's
arrival `SETTLE_SECS` is six hours and gates the arrivals door, not this
courtesy line). The words, pinned in `web/apps/kurji/librarian.js`
(`progress_line`) and `web/apps/kurji/librarian.test.js`:

- **"Librarian: nothing read yet."** — lanli runs and no sweep has landed:
  there are no facts rows, so nothing a drop adds can be found;
- **"Librarian: still reading…"** — the drop is not read; when the run's own
  count has moved, **"Librarian: N filed so far…"** says the delta
  (`filed_delta`), and a count that has not moved since it was said is
  silent;
- **"Librarian: read your library 20 minutes ago. Everything's
  searchable."** — a sweep newer than the drop landed and the count settled.
  The claim is gated on that sweep by construction (`read_at`), so it cannot
  be said about a box nothing has read; with no drop this page watched, the
  age is said alone.

`ingest/*` pings (`slepau/kurji/src/ingest.rs`'s `"ingest/blobs"` and
`"ingest/tree"` sends) carry no `value`, so no `subscribeTo` hears them
(`web/common/stores/socket.ts`): a drop is the one ingest the island can
watch, and `dacru`'s arrives as its sweeps do. Pacing is unchanged —
`lanli.js`'s one bucket, the lightbox
stand-down, the door's own refusal wait — and the cadence follows lanli's
own clock: 10 s while a sweep or pass is recent, 60 s once it is not.

**Owed (from these findings).** The count test landed where a count can
run: `viewer.test.js` drives `Walker` — `Details.svelte`'s whole ask
choreography, moved into `viewer.js` for exactly this — against counting
doors. "one walk = one ask per item, prefetch and live refresh included"
goes red if the turn stops adopting the live view; "while the librarian is
refusing: no prefetch, no re-ask" goes red if `Walker.ahead` loses its
bucket gate. `lanli.test.js` also watches a real 429 arrive over a real
socket: one request, then silence for exactly the hint the server named,
then one more. The typed asks' count is pinned the same way
(`snapshot.test.js`, `anchors.test.js`, 2026-09-22): a held bucket means
the ask never leaves; a refusal sets the hold to the server's number; an
answer that lands after the question moved — or after another ask already
landed its word — changes nothing; the room's debounce asks a settled word
once; and the word tones do not leave while the door refuses. Each goes
red under its mutation, and the real `/lanli/members` / `/lanli/colours`
doors are checked against the island's singleton bucket rather than a
fake. What does not exist yet is that count one level up — a real
walk in a browser, its requests counted off the wire. It wants lane 3
(`docs/app_testing.md`, still a plan): lanes 1 and 2 stop below the Svelte
component, and a lane's stack cannot provoke the refusal anyway — `stack
up` runs no lanli in its per-service shape and sets
`RATE_LIMIT_FACTOR=1000` (`scripts/stack.nu`), lifting the very limiter the
count is about. Until lane 3 exists, the per-walk wire count is covered by
machinery (`Walker`, `lanli.js`, `fetchE`) and not by a test that watches a
walk's requests go out; this paragraph is where that test goes.

**Fixed (2026-09-22) — the read side's own audit, K1/K2/K3/K4.**
`docs/ui/audit_kurji.md` read the island's read side and ranked seventeen
findings; its first four are closed. Where each one's rule lives now:

- **K1 — a read that failed was rendered as a deletion.** Three sites threw
the distinction away (the room's `catch(() => null)`, the album read, the
shelf's silent delete). `views.js` owns the pure split: `load_state(err)`
is `"gone"` for the door's own 404 and `"refused"` for everything else — a
paced door (429 is ordinary weather: the dev log holds 484 over six days),
a 5xx, a transport failure — with `load_line`/`refusal_line` composing the
sentence. `refusal_sentence` also stopped handing a door *body* through
when the body isn't a sentence (an nginx 502 is an HTML page), so no raw
door page reaches a person. The screens say:

  - the room, refused: **“Couldn't load this view — it's still there.”**,
    the door's own words after it when it gave words, and a **Try again**;
  - the album, refused: the same with “this album”;
  - the shelf's delete, refused: **“Couldn't delete “{name}”. {door}”** —
    the card stays and a notification says so, which is the rename path's
    rule three lines up.

  A real 404 still says gone, and a note that stopped being an album is not
  a 404 (`albums.js`'s strict parse) — its own sentence is untouched.

- **K2 — a failed or hung first pull was a wordless spinner, forever.**
`snapshot.js` owns the pure rule — `pull_state` (idle/loading/ready/failed),
`pull_open`/`pull_expired`, `PULL_DEADLINE_MS` (30 s, the doors' own request
timeout) — so a failed pull never latches the session shut and neither does
one that never settles; a landed snap beats an error, which is what keeps
the progressive first paint. The room and the shelf say the sentence with a
**Try again**, a failed pull's shelf counts read a dash instead of `…`, and
`store.js`'s `pull_wanted` lets a ping heal a failed first pull without an
island that never opened the room paying for one.

- **K3 — the search box outliving its question.** Already dead when its fix
was written: the room's own toolbar search went with the bar's subtraction,
and the one box left (the rail's Words tail) reads and writes `question$`,
so a tab switch empties it. Pinned by source in `views.test.js` — a new pure
seam for a box that no longer exists would be a lie.

- **K4 — the shelf's three-thumb strip asked the image door for
everything.** The tile decision moved out of `Media.svelte` into the pure
`lens.js` (`as_of`, beside `media_of`), and `strip_tile(fact)` is the
shelf's whole ask — the member's own row, the pre-warmed poster key, `grid`.
A record with no picture draws its own tile instead of asking the conversion
door for a poster it can never be served (the dev box's
`fopuz_bopom_tinuf_junod` answered 400 to 5 GETs and 5 HEADs across four
visits, each painting “Couldn't load — retry”).

**Owed from the read-side pass.** K5–K17 stay as the audit has them (K6's
waiting line was closed later, by `web/apps/kurji/rail.js`'s
`settling_line` — `docs/room.md` §6). The
visible half of K1/K2 — the sentences above — is held by nothing below lane
3: `store.js` is not node-testable and no pure test mounts a component, so
what is pinned is the pure rule (`snapshot.test.js`), the sentence builders
and `load_state` (`views.test.js`), the tile decision (`lens.test.js`) and
the call shapes (source scans in `views.test.js`). The rendered words are
the pixel lane's to shoot (`web/e2e/pixels/shoot.mjs --flow kurji-refused`
takes the stack's kurji service down and shoots the refusal states); K4's
visible half — a member with no picture drawing its own tile, and no request
leaving for it — wants a corpus that holds such a record, which that lane's
empty stack does not, so it stays the dev box's to confirm. And K4's own
twin is left in place, named rather than silent: the album's cells and cover
(`Albums.svelte`'s own `Media` calls) also hand it a bare `{id}` with no `grid`,
and the album shelf holds no snapshot to hand a row from — the audit rowed
the view strip, not this one.

**What died with the plan, deliberately.** The wave-by-wave execution
notes — write sets, agent briefs, per-item APIs, the tracking table —
were scaffolding for one day's parallel work; the code and the tests it
left carry the result. What survives is what a reader still needs: the
incident, the numbers, this ledger, the owed smoke, and the four
residuals, each in the open questions above with what would un-park it.
