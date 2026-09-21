# The services — one fold each

> **Status: waves 1–4 built (2026-09-11); samn (writer-only) landed.**
> **vreji** (fold, adapter, tests — registration deliberately not called,
> per its policy section), **zarci** (fold, one-transaction materialize,
> registered relay), **knobs** (family/box scopes with structural
> withholding), **progra** (derived ids, named losers, registered relay),
> **tavla** (five ops + tombstones, derived node keys, registered relay),
> **lanli** (five registers + tombstones, vectors stay local, registered
> relay), **kurji** (records half: pure fold, derived ids, registered
> relay; the bytes half's S0–S3 built — originals sealed into the pool,
> the address on the record, reads materializing from the pool or
> answering a one-hop 307, a delete evicting a copy the pool can
> restore; the disk-pressure trim and kurji's `fold_over` owed) and **samn** (writer-only:
> fact vocabulary + LWW fold, the carrier holds and serves nothing, the
> schedule file is the fold's view). One section per
> service: today's shape, the fact vocabulary, the merge rule, what
> materializes, what a first boot rebuilds, the tests that hold it, and
> what retires. It serves
> G3 (`docs/timeline.md`): vreji, zarci, tavla, kurji, samn, progra, lanli
> and the knobs each get an author-signed fact vocabulary and a pure fold
> per `docs/replication.md`'s merge table. chunk and auth are the worked
> examples: pointers here, not plans.
>
> **`docs/family_cutover.md` is built (C0–C4).** Cutover owns the
> envelope — what a replicated op carries to prove its author, how an
> author's counter is minted, how the live receiver hands a `Cargo<S::Op>`
> to a service, how marks gate trimming. Nothing here redesigns it.

## The seam, and the checklist

Already built, and all a slice may lean on: `Fact<O>`/`Fold`
(`common/src/spine/facts.rs`) — `op_id(op)` is the op's stable name under
its author, `(author, op_id)` the whole identity, `fold` pure;
`Spine::{facts, apply_facts, union_facts, marks}` — the log as a set,
idempotent, marks per author for the seal; the receiver — one call per
landing cargo, chunk's `adopt_facts(spine, facts) -> (landed, DBData)` or
auth's `DBAuth::absorb(&mut self, facts)`. Cutover settles the envelope,
the live hop, the `oplog_trim` gate and the one-writer mailbox. Every
slice answers this list; one that cannot says so and stops.

1. The ops are `<svc>_schema`'s `Op`; `op_id` is stable under `(author,
   op_id)` — a re-delivery appends nothing.
2. The fold is a function of the fact *set*: both delivery orders, equal
   `Data`.
3. Ops carry what a fold needs — an author-local counter where LWW
   decides, `op_id` where a write must be named, `base` where it stands on
   something.
4. Materialize writes state in **one transaction**, touching **only** ids
   the log can speak for; a row no fact accounts for survives (chunk's
   rule).
5. The dataset row is bare and explicit (`facts`/`blobs`/`write`/`history`
   as its section says); `POOL_DATASET` names it.
6. New fields default so this build's spines still read; pre-`family.md`
   spellings are deleted, not read.
7. No trim in front of a live mark; until cutover gates `oplog_trim`, the
   dataset's front stays and the slice says so.
8. A two-box convergence test **in the service's own crate**, in-process
   spines, no sockets; a matrix cell when the merge rule is load-bearing —
   the cell file is the slice's, the `mod` line the batch integrator's.
9. Docs touched tell the new truth; `agent fmt` and `agent check
   --warnings` are clean.

**No slice deletes a mechanism whose replacement has not landed**
(`docs/family_implementation.md`). The fence, stage, checkout and prefix
deletions are the cutover wave's.

## chunk and auth — the pattern to imitate

- **chunk** (`slepau/chunk/src/db/spine.rs`, `db/fold.rs`, `relay.rs`):
  `Op` whole, `ChunkSchema: Fold`, `adopt_facts` = apply → fold →
  `materialize` in one transaction; concurrent words become one conflict
  copy under an id derived from the losing op; deletes are tombstones.
  Witness: `adopting_facts_materializes_the_fold_whatever_the_order`,
  matrix cell `fed/tests/matrix/chunk.rs`.
- **auth** (`slepau/auth/src/db/spine.rs`, `db/union.rs`): `Stamped`
  counter beside the body, `next_counter` at mint, `commit_op` as the
  smallest door, `absorb`/`refold`; per-field LWW by `(counter, author,
  op_id)`, a tombstone a newer reclaim revives, a watermark that only
  grows. Witnesses in `union.rs`.

## vreji — the box's own record

**Today.** No spine and no `db/`: records are sonnerie's, under
`DB_PATH_LOG` (`common/src/sonnerie.rs`), written through
`common::vreji`'s batching writer by every slepau on the box (`log_actor*`,
`log_boot`, `log_samn`, `log_node`), read by `slepau/vreji/src/ends.rs`,
`safety.rs` and `fed.rs`. Multi-process append is sonnerie's reason to
exist (`docs/persistence.md`). No mutation door, no op-log, no
`POOL_DATASET`, nothing sealed. Retention is `storage.log_keep`, swept by
the 2-hourly upkeep.

**Vocabulary.** One record is one fact: `LogRecord { key, at, ip, user,
id, bytes, subject }` — the columns `RecordValues::parse` already reads.
The author is **the box** (its record name): a record is the box's
observation of its own traffic, never the observed person's word. `op_id`
is the canonical-bytes hash, as auth's counter-less facts are named; a
per-author counter rides beside it so `marks` can count. Proof: the box's
node key over the fact — cutover's envelope.

**Merge.** `docs/replication.md`'s append-only series row: **union by
construction**, ordered by `(author, counter)` across authors and `(at,
op_id)` inside one author's run — the timestamp is payload, never a merge
key. Retention trims behind the union of live marks, never inside a live
window.

**Materialize. Migrate.** The fold writes sonnerie transactions under the
record's key, one `CreateTx` per batch, carrying a row a reader cannot
parse verbatim (VREJI-3's rule) and never re-appending an `(author,
op_id)` already in the fact log; the applied set lives in the spine of
facts, because sonnerie is append-only and cannot rewrite a row it holds.
Clean install draws the honest line: **the activity log is the box's
own** — records are observations of this box's traffic, read by this
box's safety screen; it gets **no `[datasets.vreji]` row** and the union
verb never offers it, exactly as `/var/log` is not family data. The
vocabulary and fold still ship, with their test, so a restore of the
box's own log — and a future decision to replicate — has a shape to stand
on.

**Tests.** `slepau/vreji/src/db/` (new): two in-process spines, records
adopted in both orders fold to the same series, re-delivery appends
nothing; a retention test asserts a trim cannot cut inside a live mark
once cutover's gate exists. No matrix cell until the policy question
below is decided. **Retires:** nothing — no pen, no fence, no stage.

**Built 2026-09-11 (wave 1).** `db/{mod,spine}.rs` and `relay.rs` carry
the vocabulary (`Stamped<LogRecord>`, op id = blake3 of the canonical
JSON), the union-by-construction fold, the one-transaction materialize
into sonnerie's `s` column (VREJI-3-skippable), the `Intake` adapter and
boot signing. **Registration is deliberately not called** —
`register_intake` is what puts the log on the union ride the plan's
policy section refuses, so the adapter stands tested where it is and the
stop condition is honored, not silently decided.

**Stop condition.** If the family wants its activity log answerable at
any member box, that is a design change: sonnerie's local-only,
multi-process, append-only store would need a spine of signed records
with sonnerie demoted to a derived index, and `facts = "everywhere"` on
an unbounded series is the opposite of "if it is big, place it". Stop and
report; `docs/replication.md`'s row and `docs/persistence.md`'s
local-only rule disagree (Contradictions).

## zarci — the store's series

**Today.** A spine (`zarci.spine.redb`) with `events`, `products`,
`items`; `Store` is already a fold (`take_stock`, rebuilt at boot, never
serialized). Ops: `EventPush { index, event }`, `ProductSet { id,
product }`, `ProductDel { id }` (`store/spine.rs`); every commit durable;
`POOL_DATASET=zarci`. The **only** production door is the socket's
`products` resource — and it never reaches `Store::push`: `ends.rs` is
empty and no web code posts an event (Contradictions).

**Vocabulary.** The three ops keep their names and gain `counter` and
`op_id` (the `Stamped` pattern); `EventPush.index` stays for old rows and
becomes advisory — the fold orders by `(counter, author, op_id)`, never
arrival. Authors: the person at the door; proof the session plus the
envelope's device signature where the client carried one.
`creation_time` stays a config row.

**Merge.** Events: append-only union by construction. Products: LWW by
`(counter, author, op_id)` per id, `ProductDel` a tombstone that wins
anything older (a newer `ProductSet` revives). The stock fold must become
**total**: today `take_stock_of_event` returns `NotEnoughInStock`, and a
union of two partitioned sales can hit it for one unit. The fold lands
every event, clamps at zero, and names the shortfall in the folded state
— nothing silently merged or dropped, and "two people sold the same unit
while parted" is a sentence on a screen, not a refusal that keeps one
sale out of the log.

**Materialize. Migrate.** Fold → `events` rows in canonical order,
`products` rows, `stock` rebuilt in memory; one transaction; `items` has
no op and no writer (a row no fact speaks for survives). Savefile-import
rows have no facts, which is why migration deletes them: the savefile,
the recovery ladder and the ignored `stock` key retire, first boot is
empty, `.tmp/` wiped, old spine formats dropped. A shop re-enters
products; events are new.

**Tests.** In `slepau/zarci/src/store/`: two in-process spines, events
pushed in both orders converge; concurrent `ProductSet`s pick one winner
and a tombstone beats an older set; a partitioned oversell folds to one
clamped, named shortfall on both boxes. A matrix cell once the door
question below is settled. **Retires:** the fenced single-writer posture
if the family chooses multi-writer (zarci mounts no `Fence` today);
`push`'s local refusal becomes the door's courtesy check, not the merge
rule.

**Stop condition.** If the family wants "never oversell", the record
names one writer (`[datasets.zarci] write = "<the shop's box>"`); the
fold then has one author and today's refusal stays true. A record choice,
not a workaround.

**Built 2026-09-11 (wave 1).** `store/fold.rs`, `store/union.rs` and
`relay.rs` land the three ops as `Stamped` facts, the LWW/tombstone
product fold, the totalizing stock fold with the named clamped shortfall
(`Store::shortfall`), one-transaction materialization, the registered
`Intake` adapter (the relay is live on the beacon sweep), and boot
signing. 8 new cells (two-box convergence, order independence, tombstone
revival, the partitioned oversell, relay idempotence). Still open, named:
the events door (`Store::push` has none — not built here), and the
savefile-row migration, which the migration wave owns.

## knobs — family words, box words

**Today.** `config/knobs.toml` (schema, kinds, defaults, installer
aliases, baked in by `common::knobs`); `knobs.json` (turned rows, beside
the pool, mtime-cached, every service reads it, **auth is the only
writer**); `knobs.state.json` (dial outcomes, never sealed). The settings
door is `slepau/auth/src/knobs.rs`: `save` writes the file group by
group, `seal` seals it as the bare `knobs` dataset (box-local; the
clean strip renamed it — `docs/family_cutover.md` C0), `materialize`
brings a restored box's choices back. `Op::SettingsSet` in auth's spine
carried the old `max_age`/claims pair.

**Vocabulary.** New ops in auth's spine — knobs have no service of their
own, and auth owns the store and the file: `KnobSet { scope, name, value }`
and `KnobUnset { scope, name }`, `scope` being `family` or `box`. Author:
the keeper (their username); proof the session and envelope, as every
auth op; `Stamped`'s counter orders them, `op_id` is the hash.

**Merge.** `docs/replication.md` step 6: LWW by `(counter, author)` per
`(scope, name)` register; `KnobUnset` a tombstone; "back to default" an
unset. A **family** row folds on every box; a **box** row folds only into
the file of the box it names, and its presence is the divergence the page
shows. **A `Kind::Secret` value is never a family fact**: facts are
plaintext at rest on every member box, and a replicated fact cannot keep
the page's "the value only ever leaves this box". A secret stays a local
row.

**Materialize. Migrate.** The folded family rows plus this box's own rows
become `knobs.json` in one `common::init::write_atomic`, defaults
dropping rows (the reach-for-default rule); auth still writes, now the
fold and not the request alone. `<node>/knobs` is a legacy `box/name`
dataset name and is **not read** (the clean-install rule): family rows
come back from auth's facts, this box's rows live in its file, and the
slice names the box-local restore path it keeps (the pool's
self-snapshot is legal; a `box/name` *family* dataset is not). The
`SettingsSet` lift retires with the savefile.

**Tests.** In `slepau/auth/src/knobs` (or `common/src/knobs/tests.rs` for
the fold): two in-process boxes, a family model URL set at one answers at
the other; a box override shadows it and shows as divergence; a secret
never crosses; an unset uncovers the default — replication.md step 6's
own gate. **Retires:** the `<node>/knobs` spelling, `SettingsSet` as a
live path, and the per-node fence that kept another box's pen off these
choices.

**Built 2026-09-11 (wave 1).** `Scope { Family | Box { node } }` is the
one word; auth's spine carries `KnobSet`/`KnobUnset` with the LWW fold,
`AuthData` flattens the roster and the knob rows so old heads still read,
and box-localness is structural: a `Box` row is withheld at the source
(`Stamped::crosses()`, the only union-shaped reads both go through) and
selected at the materializer, so it can neither ride nor land anywhere
else; a secret is refused as a fact three times over. 11 new cells,
including a family row answering at the other box through the real
`Intake` lane and a box row proven absent from the cargo and the peer's
file. **Named residue:** `PUT /auth/settings` still saves the file and
commits `SettingsSet`; wiring the door to the fact path (and retiring
`SettingsSet` as a live path) is the follow-up.

## tavla — the transcripts

**Today.** Files, not tables: `TAVLA_DATA_FOLDER`'s
`conversations/<user>/<id>.md` (markdown trees, `save_conversation` whole
at a time, `write_atomic`) and `users/<user>.json`. `ConversationTree`
holds `nodes` (`key`, `parent_id`, `children`, `message`, `timestamp`)
and `ClientMetrics` (`seq`, `head`, `turn_count`, `effort`, …). Writes
come through the OpenAI-shaped HTTP proxy; the socket is read-only views
plus pings; a running turn is runtime state in `Turns`
(`docs/tavla_sync.md` is the sync contract). No spine, no `POOL_DATASET`.

**Vocabulary.** Messages are facts (`docs/replication.md`):
`MessageAdded { conversation, node, parent, message, at }`, carried whole
with `op_id` and a counter; `HeadMoved`, `TitleSet`, `EffortSet` and
`ConversationDeleted` are small registers with tombstones. The
conversation id is device-minted (`docs/tavla_sync.md`) and rides the
first fact, so a retried POST cannot make two. **Node keys stop being
"count of nodes"** — today's `mint_key` hands two boxes the same key for
two concurrent children; a node's key derives from `(parent key, author,
counter, canonical message)`, so one fact computes one key everywhere.
Authors: the person; the assistant's finished answer is a fact **authored
by the running box**, proof the envelope's, and a running turn is never a
fact.

**A room is two more facts** (`docs/tavla.md` §1):
`MembersSet { conversation, user, members, assistant }` — the room's people
and whether the box is in it, a register any member may write, LWW under
the canonical order like head and title — and
`Seen { conversation, user, node }`, the last node a member has seen. `Seen`
is the one op whose `user` is **not** the conversation's owner: it is the
member the watermark belongs to, and only that member writes one (its
author is the same name). A log that holds no `MembersSet` reads as §1's
special case — `members = [the owner]`, `assistant = true` — as a rule of
the fold, never a compat reader.

**Merge.** Messages: union by construction, a transcript their order by
`(counter, author, op_id)`; heads/titles/efforts/membership LWW per
conversation; watermarks LWW per `(conversation, member)` under the same
order, so a device that minted a low counter loses however late it
delivers — the mark never goes backwards on a box that has seen the higher
word, and the writer refuses a node at or before the one held (a place on
the head path, not a number: §5's monotone door). Deletion a tombstone. A
user's message and the box's answer are two facts from two authors, ordered
by the same rule — deterministic even when the model answered before the
union saw the ask.

**Materialize. Migrate.** The fold rebuilds tree and metrics in memory
and writes the affected markdown files (`write_atomic` per conversation)
plus `users/*.json`; one pass, changed files only; the "file that won't
parse is never written over" refusal stays on the load path. **One file per
member** (§1's placement): `conversations/<member>/<id>.md`, the same bytes,
so the per-user read, the per-user cache and the export door are unchanged —
and a member the room has let go keeps none, the copy going the way a
tombstone's file does (the fold remembers every folder the room ever wrote
under). `seq` is a view counter recomputed from the fold, never a fact;
`last_seen`/`turn_count` derive from the message facts' payload times. A
watermark is never in a file: the file is every member's bytes, so the marks
and the room itself live in the fold (`Folded::conversations[id]`).
Old `.json` conversations and the `.md` migration path are
pre-`family.md` spellings, deleted not read; `.tmp/tavla` wiped; first
boot empty. A conversation is not precious enough to justify a compat
reader, and the clean-install rule offers none.

**Tests.** In `slepau/tavla/src/conversation/`: two in-process spines;
concurrent messages under one parent converge to the same tree, keys and
all; a concurrent head move picks the same head on both; a delete removes
it everywhere; re-materializing changes no file. `docs/tavla_sync.md`'s
device rules still hold against the folded views. **Retires:** nothing
with a pen; `seq` stops being truth and becomes a view counter.

**Built 2026-09-11 (wave 2).** `conversation/spine.rs` carries the five
ops + tombstones with derived node keys (two boxes' concurrent children
never collide) and content-derived messages; the fold writes only changed
files and `materialize_all` repairs at boot; `relay.rs` registers the
facts face and pings affected users. 19 new cells including two boxes
converging on concurrent children with byte-identical files. **Both named
needs closed (2026-09-11):** `TAVLA_POOL_DATASET="tavla"` is said
outright in `config/talebox/{dev,prod}.toml` and
`config/tavla/{dev,prod}.toml` (its `Conf` has no `DB_PATH`, so the
derivation answered `db`), the one binary's `Carried` says `has_db` and
first boot's defaults name it, and its seal lane runs
`spine_backup_service` over `tavla.spine.redb` — sealing dataset `tavla`,
the zarci shape. File rendering now comes from the fold, so
`from`/`to`/`last_context` are not written and the time context re-injects
each turn.

**Built 2026-09-16 (the room's verbs, `docs/tavla.md` §9 step 1).**
`conversation/spine.rs` carries `MembersSet` and `Seen` beside the five;
`Owned` holds the room (its people, the box's place, the folders a
transcript may live under, and each member's watermark); `materialize`
writes one file per member and takes a copy away from a member the room has
let go; `materialize_room` is the per-conversation half a save uses to land
a room on its own box; `mark_seen` is the monotone writer the `/seen` door
will call; the markdown carries `members`/`assistant` lines, additive (a
file without them reads as the special case, so pre-room files are already
right). New cells: two boxes converge on membership (the same facts folded
in two orders, materialized byte-identical per member), a late watermark
never moves the mark backwards, every member gets a copy and a leaver keeps
none, a save lands the room. **No wipe is needed for this change:** no
`Owned` is ever persisted (tavla's `export` is empty and the files are its
view), old facts fold unchanged, and a file without the room's lines reads
as the special case — `.tmp/tavla` may be wiped as §1's wave hygiene,
nothing reads wrong if it is not. **Named residue (step 2's, since
built):** the doors and their membership checks, `Turns` keyed by
conversation, and `relay.rs`'s ping, which still pings `op.user()` — for a
room that is the owner, not the members (see below).

**Who said it** (`docs/tavla.md` §0/§9 step 3). A node carries its author —
the envelope's, the fact's — beside its message, and the markdown line
carries it too: `role [stamp key speaker]: …` (a tool result's call id
follows the speaker). Additive again, and the reading is stated rather than
guessed: a line with no speaker is the conversation's owner when a person
said it and the box when the answer did, which is what every pre-room file
means. The view names the box by the assistant's own name (`models.big_name`,
`assistant.name` behind it), so no device reads a knob. The sidebar's
`unread` is the member's `Seen` against the head path, authors and all, and
`last` is the newest message on it — the log's word wherever the log holds
the conversation, and the file's where there is no log, because the watermark
never reaches a copy.

**What a save does to a log a message just landed in** (`docs/tavla.md` §4).
A save hangs its new nodes under **the newest node the log holds**, so an
answer never buries a message that landed while the box was working, and a
tree loaded before that message never moves the head register back onto the
older one. The registers — head, title, effort, the room — are written under
the conversation's **owner**, whichever member's save moved them: register
order is `(counter, author, op_id)` and counters are per author, so written
under the saver, whoever has said the most would out-vote every later save
and could leave a message off the head path. After a turn settles the box
asks what landed above the prompt's anchor and starts the next turn itself
for a person's mention (`spine::waiting_after` and `proxy::chain_after_turn`
are its two halves). A device-minted message id is remembered per
conversation **in memory** (`once.rs`, a ring of 4096): a retry after a lost
reply saves nothing and answers the same receipt, and a restart forgets the
ids — the residue is one duplicate the room can see and delete.

## kurji — records are facts, bytes are blobs

**Today.** A spine (`spine.redb`) with `records`, `owners`, `claims`,
`tree_entries`, `tree_children`, `taken`, plus config keys (views, public
sources); an op-log (`db/oplog.rs`) whose `Op` vocabulary is already the
shape a fold wants: `MediaAdd`, `OwnerAdd/Del`, `MediaDel`, `CounterSet`,
`MediaPatch`, `ClaimsSet`, `PublicSet`, `ViewSet/Del`,
`TreeMkdir/Upsert/Link/Mv/Rm`. Ops are replay-ordered and carry no
`op_id`/counter; `DB::apply` is the order-dependent reader. Originals are
local files (`MEDIA_FOLDER/blobs/ab/cd/<hex>`), not pool blobs; the
socket writes nothing; every mutation is an HTTP door with a member token
or the librarian's `X-For` hand. `POOL_DATASET=kurji`; today one kurji box
owns the anchor (`docs/anchor.md`).

**Vocabulary.** The existing ops **are** the vocabulary — no new names
invented. Each gains `counter` and `op_id` beside its body (the `Stamped`
pattern; additive, so this build's spines read). Authors: the
uploader/patcher/owner for member ops; the claiming service for
`ClaimsSet`/`PublicSet` (its service token); the box for derived
migrations. Proof: the session and envelope for people, the service-token
mint for services.

**Identity, decided now because a fold cannot guess.** Two boxes
uploading the same bytes must fold to one record: new records' `MediaId`
is **derived from the blake3** (first 8 bytes, proquint; a re-derivation
salt on collision) instead of `new_id`'s random draw, and the fold
dedupes by hash first (the `facts.rs` feed is already keyed that way).
Tree entry ids derive from `(parent, name)` at creation, so a concurrent
`TreeUpsert` of one path makes one entry. The clean install means no
pre-family id space survives; facts still carry the id they were born
with for replay.

**Merge.** Records: registers — LWW per field by `(counter, author,
op_id)`, `MediaDel` a tombstone that wins older facts, `CounterSet` a LWW
boolean, `MediaPatch` per-field. Owners: grow-only sets (`OwnerAdd`
unions; `OwnerDel` wins the adds below it). Claims and public grants: LWW
per `(service, referrer)`. Views: `ViewSet` whole, `ViewDel` a tombstone.
Tree: each op replayed in `(counter, author)` order; a slot
(`parent/name`) is a register, so a concurrent `mv` leaves both names
pointing at the entry — visible, never silent loss. Re-ingest stays
idempotent by hash, so re-delivery is a no-op.

**Materialize. Migrate.** The fold writes the six tables in one
transaction. Conservative rule, chunk's: only ids the log can speak for
are touched; a row no fact accounts for survives. A tombstone never
cascades: tree entries, claims and owners that reference a deleted record
are dangling, the read paths skip a missing id, and GC is mark-and-sweep
with the marks as the permission slip. `VersionString`'s deserialize is
forgiving by design (`slepau/kurji/src/db/version.rs`; R6 in the ledger at
the foot of `docs/kurji.md`'s "Hardening (2026-09-09)"), so a malformed
version key off the spine's rows or the op log is kept verbatim with one
warning instead of boot-looping the box. Migration deletes the
savefile ladder and the pre-fanout flat originals, wipes `.tmp/media`,
and first boot is empty; a re-ingest rebuilds records, owners, claims and
the tree.

**The bytes half.** "Records are facts, bytes are blobs" comes true only
when kurji's originals enter the pool; the blob plane already places,
heals, scrubs, claims and 307s (`slepau/talebox/src/blob.rs`). **S0+S1
built 2026-09-11:** every original is sealed as a chunked,
manifest-addressed blob on the fsynced spool before its record commits
(`Pool::seal_file`, the address on `FileMeta.pool` and in
`MediaPatch.pool`); the ingesting box claims the manifest through the
pool's placer on a blocking hop before the ack (amber on shortfall,
never a failed upload); a registered `MarkSource` (`kurji::serve`'s
`Originals`) keeps the addresses — manifests and their chunks — through
`Pool::gc` and export, so a photo survives a sweep no head reaches. The
fanout stays the serving cache for now.

**S2 built 2026-09-12.** The read path asks one question —
`db::blobs::fare` — the store first, then this box's own pool
(`Pool::restore_file_reader` reassembled into the store through
`blobs::materialize`, the record's b3 checked on the way in), then a 307
to the first serving holder the record names — never self, never a blind
holder, never a peer the wire calls down, and the request's query intact.
`ends::media_get` acts on it before the ladder, so a `Restore` is what
lets the planner read a real source instead of queueing a build that must
fail; a still-missing original at the open answers the holder or stays
the honest 404 it always was. **S3 built 2026-09-12 but for the
trim** (`f2f17506`, `5a494bb2`): `canon::undo` asks `blobs::fare` — the
store, this box's pool or a holder the record names all let the re-link
land, and only `Missing` refuses — and `release_blob(b3, pool)` may
evict a store copy a live record names when every record that names it
carries a pool address the store still has (`DB::evictable`,
which asks `Pool::can_restore` — manifest and every chunk, not an
`is_file`); `blobs::verify` asks the pool once for the whole missing
set, so a
deliberately evicted copy is a cache miss, not a loss. **Still owed:**
nothing evicts under disk pressure — a live record's copy is
reconsidered only when a delete or claim-GC runs `release_blob` — and
`Fold::fold_over` for the kurji schema is not written, so
`DB::trim_oplog` runs and drops nothing. The snapshot road that trim
needs is built (`572234b4`); kurji's own ordering witness is the work,
and a restored spine still installs no base
(`adopt_with_marks` → `Spine::import`), so a capable checkpoint after
a pool-head restore would fold only post-restore facts until that
`common/src/spine` seam is closed.

**The other direction waits too** (2026-09-12, the drill). An upload's
answer comes only after the seal, and `have`/`tree` queue behind the same
pool, so under a home ingest small control asks can sit for minutes. The
door is busy, not silent, and the patience is sized for it: `client::batch`
floors every ingest door at 300 s and the media plane nginx renders
(`proxy_read_timeout 300s`) matches — nginx's 60 s default was the thing
that gave up first (a 504 to a sealing box), and a client's 30 s idle read
was the second. The drill's re-run check waits for the door and store to
settle before sampling, so a late-landing batch is not charged to the next
leg.

**Tests.** In `slepau/kurji/src/db/`: two in-process spines, records
minted for the same b3 on both boxes fold to one row; concurrent patches
pick the same winner; a tombstone beats an older set and a newer re-add
revives; tree mv/rm converge; re-materializing is idempotent. Matrix cell
`fed/tests/matrix/kurji.rs` for the records half; the blobs half's gates
are the cells `an_ingested_record_carries_its_pools_address` (a real
pool behind the door: the address is in the record, in the store, and
restores byte-for-byte), `re_ingesting_the_same_bytes_seals_nothing_new`,
the pool's mark cells (`a_registered_mark_keeps_a_blob_no_head_reaches`,
`a_mark_source_that_errs_freezes_the_sweep`,
`a_marked_manifest_keeps_its_chunks`, `seal_file_streams_a_file_and_a_reseal_writes_no_new_chunks`),
the export cell `an_export_carries_the_bytes_a_mark_source_registers`,
and `the_first_serving_holder_skips_self_the_down_and_the_blind`. **S2's
cells:** `db::blobs::test::the_bytes_decision_is_the_store_then_the_pool_then_a_holder`
(the whole order, on a real pool and a real record),
`materialize_refuses_a_pool_answer_that_isnt_the_name`,
`ends::tests::an_original_the_store_lost_materializes_from_the_pool`
(the door reassembles and serves, byte for byte),
`an_original_nobody_can_serve_is_still_the_honest_404`, and the two-box
cell
`tests/it/kurji_bytes::a_record_whose_bytes_live_only_at_the_other_box_opens_through_a_307`
(two real boxes, one record, a `share = 0` south: the 307's URL is
asserted and then followed to the bytes at north). That last cell is the
closest the `it` harness can run honestly — the true floor-B lane is
`test fed`, where real nginx sits in front. **Retires:** the "one kurji owns the anchor" posture and
the `fence_writes` mount (`slepau/kurji/src/serve.rs`) — kept only if a
family names one writer; the prefix-era `media` dataset name — **retired
2026-09-11**: the configs, first boot, `SEALS` and the shipped docs say
`kurji`, and the clean-install rule freed the data-at-rest names too
(`DATASET_ALIASES` still reads the old spelling).

**Built 2026-09-11 (wave 3, records half).** `db/spine.rs` carries every
op as `Stamped` with derived (blake3) op ids, `db/fold.rs` is the pure
fold (per-field registers, grow-only owners, view/tree registers), ids
derive from the b3 and from `(parent, name)`, and `db/union.rs`+`relay.rs`
adopt in one transaction and register the facts face; `DB::apply` stays
the boot replay and the union never calls it. 19 new cells including
two boxes folding the same bytes to one record. **Stopped, per plan:**
the bytes half (originals into the pool, the replica 307) — its owners are
`slepau/talebox/src/blob.rs` and a kurji→pool registration seam, outside
this slice; the matrix records cell is named for the wave that owns
`fed/tests/matrix/kurji.rs`. (R6 of `docs/kurji.md`'s hardening ledger:
`VersionString` is already forgiving in `db/version.rs`, so no red-first
cell was owed.)

**Built 2026-09-11 (bytes half, S0+S1).** `Pool::seal_file` (streaming,
chunk-at-a-time) seals each original's fsynced spool to a manifest
address, deterministic under the family key; `FileMeta.pool` and
`MediaPatch.pool` carry it (additive serde); the batch door folds the
seal into its sync fan and claims the manifest before the acks
(`blobs::seal_spool`/`claim_sealed`). `pool::MarkSource` +
`Pool::expand_marks` keep marked manifests and their chunks through SWEEP and
`pool::exit`; `Doc::first_serving_holder` is the one spelling of "who can
serve this". **S2 built 2026-09-12** (reads materialize-or-307; see the
bytes-half paragraph above); **S3 built but for the trim:** the undo
asks `fare`, a delete may evict a pool-backed copy and `verify` spares
it; `fold_over` and a disk-pressure trim are owed.

## samn — the antenna keeps its pen

**Today.** A JSON blob (`common::init::save_db`, sealed by
`backup_service`) holding `addresses` (`BiMap<NodeId, NodeAddress>`) and
`node_ui_data`; `schedule.txt` (`db/schedule.rs`) as its own
human-editable file; readings in sonnerie; radio queues and `radio_info`
runtime state (`#[serde(skip)]`). The socket writes
`set_ui_data`/`set_schedule`; the radio loop writes addresses and
readings. No spine, no `POOL_DATASET`.

**Vocabulary.** `NodeNamed { id, name }`, `AddressIssued { id, address,
radio }`, `ScheduleSet { raw }` — plus the readings samn already logs to
sonnerie (never facts). Author: **the box that owns the radio**, node-key
proof; the address a fact carries is the writer's word, never re-derived
by a replica. `facts = "writer"`, `blobs = "writer"`, `write = "<the
antenna's box>"` — the `[datasets.samn]` row `docs/doc_format.toml`
already shows.

**Merge.** `docs/replication.md`'s samn row: the antenna's word is local
by policy. The vocabulary still folds — LWW by `(counter, author)` per
node id, `ScheduleSet` a whole-text register — so a writer change replays
one history, and a fact that reaches any other door is **carried to the
writer, not folded** (family.md's mailbox). A box that is not the writer
holds facts and must not serve them as its own state.

**Materialize. Migrate.** The fold writes the blob's `addresses` and
`node_ui_data` and restates `schedule.txt`; one transaction for the blob,
the schedule's own fsynced tmp-then-rename for the file. Runtime fields
stay untouched and are rebuilt by the radio loop, as today. The old blob,
the schedule file and the savefile ladder are deleted; first boot empty
and nodes appear when they check in — samn's own "stateless by design"
readme says so. `.tmp/` wiped.

**Tests.** In `slepau/samn/src/db/`: a writer box and a carrier box — the
carrier adopts facts and folds nothing, the writer folds them; a writer
flip replays the same addresses and schedule on the new writer; a
re-delivery is a no-op. No matrix cell: one writer is the point, and the
mailbox is cutover's cell. **Retires:** nothing of samn's own; the
two-hourly snapshot retires behind the writer's spine, but the pen, the
fence and the refusal stay — G3's "a single-writer dataset still has
one."

**Built 2026-09-11 (wave 4, writer-only).** `db/spine.rs` carries the three
ops as `Stamped` facts with blake3 op ids, `fold_samn` is the pure
`(counter, author, op_id)` LWW fold, rows materialize in one transaction
and the schedule register restates `schedule.txt` through its fsynced
tmp-then-rename. `db/union.rs` splits the faces: the writer adopts, folds
and materializes; a carrier keeps every fact in its log and folds none of
them, so it can hand the writer a fact and serves nothing as its own
state. The socket and radio write paths journal their words; first boot is
empty and the old blob/savefile ladder is deleted. Tests: the carrier
fold-nothing and writer-fold cells, a writer flip replaying the same
addresses and schedule, a re-delivery no-op. **Not built here** (by the
plan's own line): samn registers no `Intake`, so a *carried entry* at a
non-writer door is still cutover's mailbox to wire; no matrix cell (one
writer is the point, and the mailbox is cutover's cell).

## progra — repos are registers

**Today.** One savefile (`PROGRA_DB_PATH`), repos keyed by random
`RepoId`, each `{ name, owner, remote, refs, bundle, media, updated }`;
`create_or_match` (owner+remote, else owner+name) and `set_bundle`
(idempotent on same bytes). Bundle bytes live in kurji through
`anchor.rs` (have → blobs → dedup echo → claims). No spine, no
`POOL_DATASET`; no repo-delete door.

**Vocabulary.** `RepoOpened { id, owner, name, remote }` and `RepoPushed
{ id, refs, bundle, media, base }`, `base` being the bundle hash the push
was made against. `RepoId` derives from `(owner, remote-or-name)`
(blake3, proquint), so a repo asked for at two boxes is one repo —
today's random `new_id` cannot promise that. Author: the pushing person;
proof the session and envelope. `media` names a kurji record, so a bundle
is a blob fact and its bytes are placed, never replicated.

**Merge.** LWW by `(counter, author, op_id)` per repo; `refs` is the
register's body (the map moves whole). A push whose `base` does not match
the standing bundle is a **loser**: the fold keeps the winner and names
the loser in a `lost` list on the repo view — nothing silently dropped,
and nothing lost anyway: the loser's bundle is anchored under its own
hash, so the person pulls and re-pushes. No tombstone: no door deletes a
repo.

**Materialize. Migrate.** A new spine beside the savefile, `repos_put` in
one transaction; the conservative rule (rows no fact speaks for survive),
the import run once and set aside as kurji's and chunk's ladders already
do. The savefile and the fallback are deleted, not read; `.tmp/progra`
wiped; first boot empty. Repos return on the next push (the bundle header
carries its refs); a repo nobody re-pushes does not exist — the clean
cut's price, said out loud.

**Tests.** In `slepau/progra/src/`: two in-process spines; opening the
same repo at both boxes converges to one id; concurrent pushes with
different bases pick one deterministic winner and name the loser; a
re-push of the standing bundle is `Unchanged`. No matrix cell: two
registers. **Retires:** nothing with a pen; the savefile ladder.

**Built 2026-09-11 (wave 1).** `db/` is a spine now (`RepoOpened`/
`RepoPushed`, `Stamped` counters, `Fold` with opens-before-pushes), the
id derives from `(owner, remote-or-name)` so two boxes agree by
construction, a base-mismatched push keeps the winner and names the loser
in `Repo.lost` (bundles stay anchored under their own hash), adoption is
one transaction, and the relay is registered on the plane with boot
signing and the spine backup service. 8 new cells including the two-box
convergence with the same loser named byte-for-byte. **Named choices:**
`updated` is now the winning fact's counter (no wall clock in merge
state); the ladder import is "once, then set aside" like kurji's and
chunk's; an explicit `PROGRA_POOL_DATASET` in the configs is still
unset (the derived name works — rename-safety only).

## lanli — told is a register, meaning is a cache

**Today.** A savefile (format 7, `db/savefile.rs`) holding facts (keyed
by blake3), judgments (keyed by the input hash), vector offset maps,
leases, and everything people said (`told`, `judged`, `answers`,
`profile`); the index, dirs, labels and clusters rebuild on load. Vector
floats are flat f16 sidecars outside the savefile (`smuni::vectors`),
derivative and local. No spine, no `POOL_DATASET`. `told` is the one
table nobody can re-derive (`docs/lanli.md`); its id is already
content-derived (`told_id`), and `untell` deletes it.

**Vocabulary.** `FactSet { b3, facts }` (the deterministic tier's row),
`JudgmentCached { key, judgment }`, `ToldSet { told }` / `ToldUnset { id }`,
`AnswerSet { key, answer }`, `ProfileSet { key, note }`. Authors: the
sweep is the box's (its own derivation, box-key proof); told, answers and
profiles are people's (session and envelope proof). `op_id`/counter ride
every fact; a judgment key already names the input, so a re-judgment of
an unchanged input is one fact.

**Merge.** Registers, LWW by `(counter, author)` per key — facts per b3,
judgments per key (the model is not deterministic; the last word wins,
deterministically by counter), told/answers/profile per their own ids.
`ToldUnset` is a tombstone (the author's `DELETE /told/{id}`); a later
`ToldSet` under the same id revives. Vectors are **never facts**: f16
sidecars are derived, stay where the bytes are, and a replica re-embeds
or reads numbers; leases are runtime state. No `blobs` policy: lanli
places no bytes.

**Materialize. Migrate.** A spine beside the savefile carrying the same
table shape (`LanliSchema`), one transaction per materialize; the index
and facets rebuild from the rows as they already do. The conservative
rule, plus one line: a `JudgmentCached` whose fact set has since moved is
still a row — the cache is a cache, and the sweep re-derives only what it
must. Format 7 is a pre-`family.md` spelling: the savefile is deleted,
not read, and `.tmp/lanli` wiped. A re-sweep rebuilds facts and judgments
for whatever bytes are in kurji; **told, answers and profiles are gone**
with the old world — the one irrecoverable loss of this cut, and the
clean-install rule owns it.

**Tests.** In `slepau/lanli/src/db/`: two in-process spines; a told
written at one box answers at the other; an untell tombstones it on both;
concurrent judgments of one key converge on one row; the facets rebuild
identically from the folded tables. No matrix cell. **Retires:** nothing
with a pen; the savefile ladder and format-7 readers.

**Built 2026-09-11 (wave 2).** `db/{spine,fold,union,data,relay}.rs`
land the five registers plus `ProfileUnset` and `ToldUnset` tombstones,
LWW by `(counter, author, op_id)` over blake3 op ids, vectors/leases/'judged'
as box-local rows that no cargo can carry, the registered facts face and
boot signing. The format-7 savefile and its debounced saver are deleted
(`forget_the_old_world` logs the one loss: told, answers and profiles);
facts and judgments come back from kurji on the next sweep. 15 new cells.
**Named:** no `FactUnset`/`JudgmentUnset`, so a gone-from-kurji content
and a GC'd judgment have no tombstone — the plan's "the cache is a
cache", made explicit.

## The waves

Every batch is one parallel wave, one agent per service, disjoint
directories; the `test matrix` `mod` lines are one integrator's commit at
the batch's seam. A wave ends green — its slices' tests, `agent check
--warnings`, `agent fmt`, `test matrix` where a cell landed — and the
orchestrator commits each slice.

| wave | services | write sets | gate |
|---|---|---|---|
| **0** | cutover settles the envelope + receiver | `docs/family_cutover.md`, `common/src/spine/`, `slepau/talebox/src/union.rs`, `pool/src/head.rs` | cutover's own (`test matrix` converges two in-process boxes) |
| **1** | vreji, zarci, knobs, progra | `slepau/vreji/src/**`; `slepau/zarci/src/**`; `common/src/knobs.rs` + `slepau/auth/src/knobs.rs` + `slepau/auth/src/db/spine.rs`; `slepau/progra/src/**` | `agent test vreji`, `agent test zarci`, `agent test auth`, `agent test progra`; `agent check --warnings`; `agent fmt` |
| **2** | tavla, lanli | `slepau/tavla/src/**`; `slepau/lanli/src/**` | `agent test tavla`, `agent test lanli`; then workspace `agent test` |
| **3** | kurji — records, then blobs | `slepau/kurji/src/**` (the blobs half may touch `slepau/talebox/src/blob.rs` — one owner, named) | `agent test kurji`, `test matrix` (records cell), a floor-B cell for the 307 |
| **4** | samn — writer-only **(built 2026-09-11)** | `slepau/samn/src/**` (plus the crate manifest's `redb`/`blake3`/`pool`; a `samn-common/` touch is a submodule bump: stop and report) | `agent test samn` |

The order is `docs/timeline.md` §4's: easy series first, then tavla, then
kurji's records + blobs, then samn's writer-only. progra sits in wave 1
because its merge is two registers and no bytes; lanli in wave 2 because
its registers are steady and its derived half is a cache. The fed lanes
(`test fed`, `test e2e`, `test app`) belong to the live receiver and the
deletion wave, not to these batches; a slice that believes it needs one
says why first, and prefers `test fed --m1`.

## Cross-service hazards

1. **Five of eight have no log.** progra, lanli, samn, tavla and vreji
   keep files or blobs, not spines; knobs keeps a JSON file, vreji
   sonnerie. A pure fold needs a fact log, so each slice's first task is
   a spine (chunk's/kurji's transplant shape) or an explicit no-spine
   decision (vreji). Wave 1's real cost; not a formality.
2. **Children reference ids.** kurji's tree entries → media → b3, claims
   → media; progra repo → kurji media; tavla conversations → kurji
   images; lanli told → b3; samn schedule → node ids. Tombstones never
   cascade; a dangling id is a skipped row, and GC needs the marks.
3. **Retention and trim meet marks.** vreji's and samn's sonnerie sweeps,
   `oplog_trim`, kurji's history window and GC, chunk's 32-step window:
   nothing trims inside a live mark's window. Until cutover's gate lands,
   a dataset's log front stays.
4. **Two boxes mint ids.** Where a fact can be authored twice for one
   entity the id must be derivable (kurji records from b3, progra repos
   from the natural key, tavla node keys from content), or the fold makes
   two entities where a person sees one file. A random id in a fact is a
   fork by another name.
5. **Concurrency where losing is material.** progra's refs, zarci's
   stock, knobs' two keepers: LWW picks deterministically, but the
   loser's semantics differ from a serial check. The escape hatch is
   family.md's own: name one writer in the record.
6. **Secrets and visibility.** Facts are plaintext at rest on every
   member box; knobs' `Kind::Secret` values and any service token stay
   out of the fact lane.
7. **A fact may name bytes no box here holds.** Records are everywhere,
   blobs placed; every fold tolerates an absent blob (307 or an honest
   absence), and the safety screen reports shortfall, not failure.

## Contradictions found

- **zarci's events have no door.** `Store::push` — the sales events the
  readme and `docs/persistence.md` call the truth — is called only from
  tests: the socket dispatches `products` alone, `ends.rs` is empty,
  `web/apps/zarci` posts no events. The event path needs a door before it
  can be replicated anywhere.
- **zarci's socket is hand-rolled** (`split('/')` + `pop_front`,
  `slepau/zarci/src/socket.rs`), not a `common::resources!` table
  (`docs/best_practices.md` §2). The W1 burn-down and this slice both
  touch that file; one owner at a time.
- **vreji: replicate or not?** `docs/replication.md`'s merge table lists
  vreji as a replicated append-only series; `docs/persistence.md` says
  observation stores stay local, "sonnerie stays a leaf", and "lanli,
  vreji, lasna stay as they are". This plan takes the local reading and
  names the stop.
- **`<node>/knobs` vs the clean install — resolved 2026-09-11.** C0
  renamed the box's dataset to **bare `knobs`** (`docs/family_cutover.md`
  C0.2; `docs/persistence.md`'s amendment now says `knobs`), so the
  legacy `box/name` spelling this section proposed to delete no longer
  exists. The section's fold (family rows in facts, box rows in the
  file) remains the plan for the wave that builds it.
- **kurji's op-log was never a fold.** `DB::apply` replays in order and
  `MediaPatch` is a diff; the vocab is fold-shaped but not fold-safe.
  Counters and id derivation are the gap, not new ops. Also
  R6 of `docs/kurji.md`'s hardening ledger: `VersionString`'s deserialize
  was a boot-panic foot-gun on exactly this path and is now forgiving
  (`slepau/kurji/src/db/version.rs`).

## Open questions

1. Does the family want the activity log answerable at any box (vreji
   replicated), accepting an unbounded series on every member? This plan
   says no; confirm.
2. The box-local restore path for knobs' own rows once `<node>/knobs` is
   deleted — pool self-snapshot, the recovery kit's data folder, or a new
   spelling? The knobs slice reports its call.
3. zarci: multi-writer with a visible clamped shortfall, or one writer
   named in the record? This plan prefers naming one writer for a shop
   that means "never oversell".
4. progra: the derived `RepoId` and the lost-push list change ids for new
   repos; confirm the clean cut makes that free (it should — no
   pre-family repo survives it).
5. lanli's `told` loss is accepted only because §0 says no installed box
   is worth keeping. If a real household's told rows must survive, that
   is a migration, not a wave.
