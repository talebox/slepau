# The services — one fold each

> **Status: built — waves 1–4 landed 2026-09-11, with tavla's room verbs
> since (2026-09-16); swept 2026-09-26 at `c79826f0`. This is the record
> of each replicated service's shape: its fact vocabulary, its merge
> rule, what materializes, what a first boot rebuilds, the tests that
> hold it, and what retires.** The envelope is built (`docs/replication.md`,
> "Idempotence"): a replicated op carries its author's proof, the
> committing box signs, and the live receiver hands a cargo to the
> service that owns the dataset. chunk and auth are the worked examples —
> pointers here, not plans.
>
> **Still owed, per service:** kurji's disk-pressure trim
> (`Fold::fold_over` landed, so `DB::trim_oplog` drops what the fold
> covers; `docs/kurji.md` owns the real-box smoke), zarci's events door
> and its savefile-row migration, samn's `Intake` (a carried entry at a
> non-writer door), vreji's registration — deliberately not called,
> its stop condition stands below — and rilti's two-box `it` cell over the
> join ceremony (its in-process cells hold the fold and the carriage;
> slice 2, below). `docs/timeline.md` §2 carries the
> order.

## The seam, and the checklist

Already built, and all a slice may lean on: `Fact<O>`/`Fold`
(`common/src/spine/facts.rs`) — `op_id(op)` is the op's stable name under
its author, `(author, op_id)` the whole identity, `fold` pure;
`Spine::{facts, apply_facts, union_facts, marks}` — the log as a set,
idempotent, marks per author for the seal; the receiver — one call per
landing cargo, chunk's `adopt_facts(spine, facts) -> (landed, DBData)` or
auth's `DBAuth::absorb(&mut self, facts)`. The envelope
(`docs/replication.md`) settles what a cargo carries to prove its author
and how the live hop lands it; the trim gate is
`docs/persistence.md`'s; the one-writer mailbox is
`docs/replication.md`'s. Every slice answers this list; one that cannot
says so and stops.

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
   as its section says); the service's own name is the dataset
   (`common::conf::Conf::pool_dataset`).
6. New fields default so this build's spines still read; pre-`family.md`
   spellings are deleted, not read.
7. No trim in front of a live mark: the gate is `oplog_trim_marks` over
   the installed base and the live floor (`docs/persistence.md`,
   "Checkpoints, deltas, trim").
8. A two-box convergence test **in the service's own crate**, in-process
   spines, no sockets; a matrix cell when the merge rule is load-bearing —
   the cell file is the slice's, the `mod` line the batch integrator's.
9. Docs touched tell the new truth; `agent fmt` and `agent check
   --warnings` are clean.

**No slice deletes a mechanism whose replacement has not landed**
(`docs/family_implementation.md`). The prefix world is gone; the fence,
stage and checkout survived the clean cut for the one-writer path
(`docs/replication.md`).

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

**Vocabulary.** One record is one fact: `LogRecord { key, at, ip, user,
id, bytes, subject }` — the columns `RecordValues::parse` already reads.
The author is **the box** (its record name): a record is the box's
observation of its own traffic, never the observed person's word. Proof
the box's node key; `op_id` is the canonical-bytes hash, with a per-author
counter beside it so `marks` can count.

**Merge.** `docs/replication.md`'s append-only series row: **union by
construction**, ordered by `(author, counter)` across authors and `(at,
op_id)` inside one author's run — the timestamp is payload, never a merge
key. Retention trims behind the union of live marks, never inside a live
window.

**Materialize. Migrate.** The fold writes sonnerie transactions under the
record's key, one `CreateTx` per batch, carrying a row a reader cannot
parse verbatim (VREJI-3's rule) and never re-appending an `(author,
op_id)` already in the log; the applied set lives in the spine of facts,
because sonnerie is append-only. **The activity log is the box's own** —
no `[datasets.vreji]` row, and the union verb never offers it, exactly as
`/var/log` is not family data; the vocabulary and fold still ship, with
their test, so a restore of the box's own log — and a future decision to
replicate — has a shape to stand on.

**Tests.** `slepau/vreji/src/db/`: two in-process spines, records adopted
in both orders fold to the same series, re-delivery appends nothing; a
retention test asserts a trim cannot cut inside a live mark. No matrix
cell until the policy question below is decided. **Retires:** nothing —
no pen, no fence, no stage.

**Stop condition.** If the family wants its activity log answerable at
any member box, that is a design change: sonnerie's local-only,
append-only store would need a spine of signed records with sonnerie
demoted to a derived index, and `facts = "everywhere"` on an unbounded
series is the opposite of "if it is big, place it". Stop and report;
`docs/replication.md`'s row and `docs/persistence.md`'s local-only rule
disagree (Contradictions).

## zarci — the store's series

**Vocabulary.** The three ops keep their names and gain `counter` and
`op_id` (the `Stamped` pattern); `EventPush.index` stays for old rows and
becomes advisory — the fold orders by `(counter, author, op_id)`, never
arrival. Authors: the person at the door; proof the session plus the
envelope's device signature where the client carried one.
`creation_time` stays a config row.

**Merge.** Events: append-only union by construction. Products: LWW by
`(counter, author, op_id)` per id, `ProductDel` a tombstone that wins
anything older (a newer `ProductSet` revives). The stock fold is
**total**: the old `take_stock_of_event` refused a subtraction the running
stock could not cover, and a union of two partitioned sales hits it for
one unit; the fold now lands every event, clamps at zero, and names the
shortfall in the folded state (`Store::shortfall`). "Two people sold the
same unit while parted" is a sentence on a screen, not a refusal that
keeps one sale out of the log.

**Materialize. Migrate.** Fold → `events` rows in canonical order,
`products` rows, `stock` rebuilt in memory; one transaction; `items` has
no op and no writer. Savefile-import rows have no facts, which is why
migration deletes them: the savefile rung and the ignored `stock` key
retire, first boot is empty, `.tmp/` wiped, old spine formats
dropped. A shop re-enters products; events are new.

**Tests.** In `slepau/zarci/src/store/`: two in-process spines, events
pushed in both orders converge; concurrent `ProductSet`s pick one winner
and a tombstone beats an older set; a partitioned oversell folds to one
clamped, named shortfall on both boxes. A matrix cell once the door
question below is settled. **Retires:** the fenced single-writer posture
(zarci mounts no `Fence`); `push`'s local refusal is the door's courtesy
check, not the merge rule — the fold never refuses. Naming one writer
stays the record's choice for "never oversell": `[datasets.zarci] write =
"<the shop's box>"`, a record choice, not a workaround.

## knobs — family words, box words

**Vocabulary.** New ops in auth's spine — knobs have no service of their
own, and auth owns the store and the file: `KnobSet { scope, name, value }`
and `KnobUnset { scope, name }`, `scope` being `family` or `box`. Author:
the keeper (their username); proof the session and envelope, as every
auth op; `Stamped`'s counter orders them, `op_id` is the hash.

**Merge.** The merge table's settings row: LWW by `(counter, author)` per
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
box-local restore path is the pool's self-snapshot.

**An upgrade does not carry a box's settings, and the keeper re-asks
them.** The values a pre-`knobs.json` box held are old *data shapes* —
a site's `max_age` in the imported savefile, the `max_age` config row on
its spine — and nothing reads them: `DBAuth::read_settings` asks
`node/knobs.json` alone (`signin.lasts`; nothing turned means the
binary's default), no savefile is written or read any more, and the spine
row is deliberately not read
(`slepau/auth/src/db/spine.rs`:
`a_stale_settings_row_on_the_spine_is_not_read`). The one road back,
`auth::knobs::materialize`, reads the pool's `knobs` head — and a box
that never turned a knob never sealed one. So an upgraded box comes up on
the defaults, and the setting it notices first is the sign-in: `max_age`
— 30 days on the box this was found on — falls to `MAX_AGE_DEFAULT`'s
**one day** (a token was never minted past a week anyway,
`TOKEN_MAX_AGE_CAP`). The settings page is where it comes back.

`SettingsSet` retires
with the savefile; `PUT /auth/settings` still saves the file and commits
it — the named residue.

**Tests.** In `slepau/auth/src/knobs` (or `common/src/knobs/tests.rs` for
the fold): two in-process boxes, a family model URL set at one answers at
the other; a box override shadows it and shows as divergence; a secret
never crosses; an unset uncovers the default. **Retires:** the
`<node>/knobs` spelling, `SettingsSet` as a live path, and the per-node
fence that kept another box's pen off these choices.

## tavla — the transcripts

**Vocabulary.** Messages are facts (`docs/replication.md`):
`MessageAdded { conversation, node, parent, message, at }`, carried whole
with `op_id` and a counter; `HeadMoved`, `TitleSet`, `EffortSet` and
`ConversationDeleted` are small registers with tombstones. The
conversation id is device-minted (`docs/tavla_sync.md`) and rides the
first fact, so a retried POST cannot make two. **Node keys are not a
count of nodes**: `node_key` derives a node's key from `(parent key,
author, counter, canonical message)`, so one fact computes one key
everywhere — and, once minted, the key is the node's identity: a drop moves
a tail without re-deriving it (`MessageDropped`, `docs/tavla.md` §2).
Authors: the person; the assistant's finished answer is a
fact **authored by the running box**, and a running turn is never a fact.

**A room is two more facts** (`docs/tavla.md` §1):
`MembersSet { conversation, user, members, assistant }` — the room's people
and whether the box is in it, a register any member may write, LWW under
the canonical order — and `Seen { conversation, user, node }`, the last
node a member has seen. `Seen` is the one op whose `user` is **not** the
conversation's owner: it is the member the watermark belongs to, and only
that member writes one. A log that holds no `MembersSet` reads as §1's
special case — `members = [the owner]`, `assistant = true` — a rule of the
fold, never a compat reader.

**Merge.** Messages: union by construction, a transcript their order by
`(counter, author, op_id)`; heads/titles/efforts/membership LWW per
conversation; watermarks LWW per `(conversation, member)` under the same
order, so a device that minted a low counter loses however late it
delivers — the mark never goes backwards on a box that has seen the higher
word, and the writer refuses a node at or before the one held. Deletion a
tombstone; a user's message and the box's answer are two facts from two
authors, ordered by the same rule, deterministic even when the model
answered before the union saw the ask.

**Materialize. Migrate.** The fold rebuilds tree and metrics in memory and
writes the affected markdown files (`write_atomic` per conversation) plus
`users/*.json`; one pass, changed files only. **One file per member**
(§1's placement): `conversations/<member>/<id>.md`, the same bytes, so the
per-user read, the per-user cache and the export door are unchanged — and
a member the room has let go keeps none. `seq` is a view counter
recomputed from the fold, never a fact; `last_seen`/`turn_count` derive
from the message facts' payload times; a watermark is never in a file, the
marks and the room living in the fold (`Folded::conversations[id]`). Old
`.json` conversations and the `.md` migration path are pre-`family.md`
spellings, deleted not read; `.tmp/tavla` wiped; first boot empty. A
conversation is not precious enough to justify a compat reader.

**The room's mechanics** (`docs/tavla.md` §0/§4, §9 step 3). A node
carries its author beside its message, and the markdown line carries it:
`role [stamp key speaker]: …`; **a person's line always carries their
name** — the doors sign the asker's message and the fold puts every fact's
author on its node — while the box's own words may stay unsigned, because a
box with no log has no name to sign them with and the role already reads an
answer as the box's. A person's line with no speaker was written before
there were speakers, and is not this shape: the reader refuses the file
whole, as it refuses a keyless line — and nothing on the box has to open a
drawer to find such a file, because `conversation::manager::survey` walks
`conversations/**` and names it, with the reason, for
`talebox spine tavla ls`. A save hangs its new nodes
under **the newest node the log holds**, so an answer never buries a
message that landed while the box was working. The registers — head,
title, effort, the room — are written under the conversation's **owner**,
whichever member's save moved them: register order is `(counter, author,
op_id)` and counters are per author, so written under the saver, whoever
has said the most would out-vote every later save. After a turn settles
the box asks what landed above the prompt's anchor and starts the next
turn itself for a person's mention (`spine::waiting_after`,
`proxy::chain_after_turn`). A device-minted message id is remembered per
conversation **in memory** (`once.rs`, a ring of 4096): a retry after a
lost reply saves nothing, and a restart forgets the ids — the residue is
one duplicate the room can see and delete.

**Tests.** In `slepau/tavla/src/conversation/`: two in-process spines;
concurrent messages under one parent converge to the same tree, keys and
all; a concurrent head move picks the same head on both; a delete removes
it everywhere; re-materializing changes no file; two boxes converge on
membership and materialize byte-identical per member; a late watermark
never moves the mark backwards; every member gets a copy and a leaver
keeps none. `docs/tavla_sync.md`'s device rules still hold against the
folded views. **Retires:** nothing with a pen; `seq` as truth — it is a
view counter, recomputed from the fold.

## kurji — records are facts, bytes are blobs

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
dedupes by hash first. Tree entry ids derive from `(parent, name)` at
creation, so a concurrent `TreeUpsert` of one path makes one entry. Facts
still carry the id they were born with for replay.

**Merge.** Records: registers — LWW per field by `(counter, author,
op_id)`, `MediaDel` a tombstone that wins older facts, `CounterSet` a LWW
boolean, `MediaPatch` per-field. Owners: grow-only sets (`OwnerAdd`
unions; `OwnerDel` wins the adds below it). Claims and public grants: LWW
per `(service, referrer)`. Views: `ViewSet` whole, `ViewDel` a tombstone.
Tree: each op replayed in `(counter, author)` order; a slot
(`parent/name`) is a register, so a concurrent `mv` leaves both names
pointing at the entry — visible, never silent loss. Re-ingest stays
idempotent by hash, so re-delivery is a no-op.

**Authorship is the clock.** Every fact that writes a record's fields is
authored by the person it belongs to — the uploader for `MediaAdd`, the
person whose hand renames, shares or dates it for `MediaPatch`, the same
person for `CounterSet` — so a record's birth and its later fields share
one counter stream and the fold's per-field rule (`write.order > exist`)
compares that person's order against itself. `(counter, author, op_id)` is
a total order over the whole fact set, but a clock only within an author's
stream. `DB::repair_dropped_names`, run by the boot sweep after the log
loads, restates a record whose name was written under a different author
as a new `MediaPatch` authored by the person, sorting above its existence
fact and its standing name write; it is idempotent, reads only rows the
box already holds, and is gated on the presence of a `""`-authored fact.

**Materialize. Migrate.** The fold writes the six tables in one
transaction. Conservative rule, chunk's: only ids the log can speak for
are touched; a row no fact accounts for survives. A tombstone never
cascades: tree entries, claims and owners that reference a deleted record
are dangling, the read paths skip a missing id, and GC is mark-and-sweep
with the marks as the permission slip. `VersionString`'s deserialize is
forgiving by design (`slepau/kurji/src/db/version.rs`; R6 in
`docs/kurji.md`'s hardening ledger), so a malformed version key off the
spine's rows or the op log is kept verbatim with one warning instead of
boot-looping the box. Migration deletes the savefile ladder and the
pre-fanout flat originals, wipes `.tmp/media`; first boot is empty, and a
re-ingest rebuilds records, owners, claims and the tree.

**The bytes half.** "Records are facts, bytes are blobs" comes true when
kurji's originals enter the pool; the blob plane already places, heals,
scrubs, claims and 307s (`slepau/talebox/src/blob.rs`). Every original is
sealed as a chunked, manifest-addressed blob before its record commits —
one barrier makes its chunks durable and the manifest is written after
them (`Pool::seal_file`; docs/kurji.md P18) — the address landing on
`FileMeta.pool` and in `MediaPatch.pool`; the ingesting box claims the
manifest through the pool's placer on a blocking hop before the ack
(amber on shortfall, never a failed upload); a registered `MarkSource`
(`kurji::serve`'s `Originals`) keeps the addresses — manifests and their
chunks — through
`Pool::gc` and export. The read path asks one question — `db::blobs::fare`
— the store first, then this box's own pool (`Pool::restore_file_reader`
reassembled into the store through `blobs::materialize`, the record's b3
checked on the way in), then a 307 to the first serving holder the record
names — never self, never a blind holder, never a peer the wire calls
down. `canon::undo` asks `fare`: the store, this box's pool or a holder
the record names all let the re-link land, and only `Missing` refuses;
`release_blob(b3, pool)` may evict a store copy a live record names when
every record that names it carries a pool address the store still has
(`DB::evictable`, asking `Pool::can_restore` — manifest and every chunk);
`blobs::verify` asks the pool once for the whole missing set, so a
deliberately evicted copy is a cache miss, not a loss. `Fold::fold_over`
lets `DB::trim_oplog` drop the op-log behind a checkpoint's base, and the
records fold back whole.

**Still owed.** Nothing evicts under disk pressure — a live record's copy
is reconsidered only when a delete or claim-GC runs `release_blob`; a
restored spine still installs no base (`adopt_with_marks` →
`Spine::import`), so a capable checkpoint after a pool-head restore would
fold only post-restore facts until that seam closes. Under a home ingest,
small control asks can sit behind the seal: `client::batch` floors every
ingest door at 300 s and the media plane nginx renders
(`proxy_read_timeout 300s`) matches.

**Tests.** In `slepau/kurji/src/db/`: two in-process spines, records
minted for the same b3 on both boxes fold to one row; concurrent patches
pick the same winner; a tombstone beats an older set and a newer re-add
revives; tree mv/rm converge; re-materializing is idempotent. Matrix cell
`fed/tests/matrix/kurji.rs` for the records half. The blobs half's gates
include `an_ingested_record_carries_its_pools_address`,
`re_ingesting_the_same_bytes_seals_nothing_new`,
`a_registered_mark_keeps_a_blob_no_head_reaches`,
`the_first_serving_holder_skips_self_the_down_and_the_blind`,
`the_bytes_decision_is_the_store_then_the_pool_then_a_holder`,
`an_original_the_store_lost_materializes_from_the_pool`,
`an_original_nobody_can_serve_is_still_the_honest_404`, and the two-box
cell
`tests/it/kurji_bytes::a_record_whose_bytes_live_only_at_the_other_box_opens_through_a_307`
(the closest the `it` harness can run honestly — the true floor-B lane is
`test fed`, where real nginx sits in front). **Retires:** the "one kurji
owns the anchor" posture and the `fence_writes` mount
(`slepau/kurji/src/serve.rs`) — kept only if a family names one writer.

## samn — the antenna keeps its pen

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
writer, not folded**. A box that is not the writer holds facts and must
not serve them as its own state.

**Materialize. Migrate.** The fold writes the blob's `addresses` and
`node_ui_data` and restates `schedule.txt`; one transaction for the blob,
the schedule's own fsynced write (`common::init::write_atomic`) for the file.
Runtime fields
stay untouched and are rebuilt by the radio loop. The old blob, the
schedule file and the savefile ladder are deleted; first boot empty and
nodes appear when they check in. `.tmp/` wiped.

**Tests.** In `slepau/samn/src/db/`: a writer box and a carrier box — the
carrier adopts facts and folds nothing, the writer folds them; a writer
flip replays the same addresses and schedule on the new writer; a
re-delivery is a no-op. No matrix cell: one writer is the point, and the
mailbox is `docs/replication.md`'s cell. **Retires:** nothing of samn's
own; the two-hourly snapshot retires behind the writer's spine, but the
pen, the fence and the refusal stay. **Still owed:** samn registers no
`Intake`, so a carried entry at a non-writer door is still the one-writer
mailbox to wire.

## progra — repos are registers

**Vocabulary.** `RepoOpened { id, owner, name, remote }` and `RepoPushed
{ id, refs, bundle, media, base }`, `base` being the bundle hash the push
was made against. `RepoId` derives from `(owner, remote-or-name)`
(blake3, proquint), so a repo asked for at two boxes is one repo.
Author: the pushing person; proof the session and envelope. `media` names
a kurji record, so a bundle is a blob fact and its bytes are placed, never
replicated.

**Merge.** LWW by `(counter, author, op_id)` per repo; `refs` is the
register's body (the map moves whole). A push whose `base` does not match
the standing bundle is a **loser**: the fold keeps the winner and names
the loser in a `lost` list on the repo view — nothing silently dropped,
and nothing lost anyway, since the loser's bundle is anchored under its
own hash and the person pulls and re-pushes. No tombstone: no door
deletes a repo. `updated` is the winning fact's counter, not a wall clock.

**Materialize. Migrate.** A new spine in the home, `repos_put` in
one transaction; the conservative rule (rows no fact speaks for survive),
the import run once from the pool head. The savefile is deleted, not
read; `.tmp/progra` wiped; first boot empty. Repos return on the next push
(the bundle header carries its refs); a repo nobody re-pushes does not
exist — the clean cut's price, said out loud.

**Tests.** In `slepau/progra/src/`: two in-process spines; opening the
same repo at both boxes converges to one id; concurrent pushes with
different bases pick one deterministic winner and name the loser; a
re-push of the standing bundle is `Unchanged`. No matrix cell: two
registers. **Retires:** nothing with a pen; the savefile ladder.

## rilti — the listening is the fact

**Vocabulary.** Two ops in one `Stamped` vocabulary. `Played { id, at, heard_ms,
ended }`: the record it is about (kurji's media id, the shelf's `id`), the
second the listener started it, how far it got, and `ended` = `done` | `skip`
| `stop`. A skip is not a second shape — it is `ended: "skip"` with
`heard_ms` saying where the hand left the bar. `Playlist(Change { id, name,
tracks, at, deleted })`: one change to one list — create, rename, reorder and
delete are the same verb shape, and a delete is `deleted: true`, a tombstone
fact rather than an absence (slice 4). `Stamped`'s `counter` is the author's
ordinal and rides inside the hashed op, so two identical plays are still two
facts. Author: the person the session names, never the body — ownership *is*
the fact's author, and the play fold keys every read by it (`docs/rilti.md`
§1). A playlist is the family's list: the fold keys by the playlist id and
keeps the author of its winning change. Proof the session, committed by the
box's node key.

**The dataset.** `[datasets.rilti] blobs = 0`, `facts = "everywhere"`,
`write = "member"`, `history = "90d,12m"` — the record's own line
(`docs/doc_format.toml`), because a phone's copies are never pool placement
and the play log's cut is the record's `history` word, never a job of ours.

**Merge.** Plays are append-only union by construction, ordered by
`(counter, author, op_id)` — never arrival. Two boxes that wrote while parted
keep both plays; a counter two parted devices both minted ties on `op_id`, so
both survive in one order on every box. Nothing is deleted and nothing merges
into a neighbour's play. **Playlists are LWW** by `(counter, author, op_id)`:
exactly one reorder, rename or delete survives, whole, and the loser's change
is gone — no conflict copies (Q1, answered with slice 4).

**Materialize. Migrate. No lane.** rilti keeps **no state table**: the log is
the whole state and every read is a fold over it — `GET /rilti/history` is
`fold(facts) -> History` and `GET /rilti/playlists` is the same log's playlist
fold, never a stored view (`docs/rilti.md` §1, "A spine and no rows"). So
there is nothing to materialize, nothing to import, and **no seal lane
deliberately**: a checkpoint's other half is a rows snapshot, and this schema
has none — the lane would spool an empty world in front of every play the box
still holds. The log's durability is the family's own replication (`facts =
"everywhere"`: every member box keeps it whole, so a dead box costs no
listening) and its cut is the record's `history` word; rilti trims nothing
(`docs/rilti.md` Q2).

**What's next is a read, not a shape.** `POST /rilti/suggest` ranks the asker's
shelf over that same fold (`slepau/rilti/src/rank.rs`) and stores nothing; the
history is folded by the door from the fact's author, so one member's plays
never move another's picks, and the asker cannot hand a history in. The
playlists are folded by the same door into the pool's membership term — *she's
on your Sunday list* — and the ranker's signature does not move.

**The two doors.** `POST /rilti/playlist` takes one change (create, rename,
reorder, delete; 403 without a session, 400 for a change about nothing) and
commits it durably before the ack. `GET /rilti/playlists` answers the fold:
`{playlists: [{id, name, tracks, at, rev, author}]}`, one winner per id, newest
first, no conflict copies.

**Tests.** `slepau/rilti/tests/fold.rs`: two in-process spines, plays pushed
in both orders (one re-delivered) fold to one `History`; a play committed on
one box is offered, carried and landed on the other by the union verb's own
three calls (`held`, `cargo`, `union_facts`), and reads there as the same
listening. Its playlist cell does the same for two concurrent reorders: each
box applies the other's fact last, both fold one list, and the loser's change
is gone (`two_spines_and_two_reorders_fold_to_one_playlist`).
`slepau/rilti/src/playlist.rs`'s own cell folds the same set in either order
(`two_concurrent_reorders_fold_to_one_winner_on_both_replicas`). `tests/door.rs`
drives the real router with a real session: a play posted, a history folded
back, a skip keeping its position, another member's play out of the asker's
read, `/suggest` ranking the shelf over the asker's own plays with a reason on
each pick, and `/playlist`'s create/reorder/rename/delete folded back by
`/playlists` with a tombstone that leaves no row. No matrix cell: the merges
are append-only union and LWW, and a real two-box cell waits on the harness's
join ceremony.
**Retires:** nothing — slice 2 adds a dataset and two doors, slice 4 two more.

## the library — told is a register, meaning is derived columns

**Vocabulary.** `FactSet { b3, facts }` (the deterministic tier's row),
`JudgmentCached { key, judgment }`, `ToldSet { told }` / `ToldUnset { id }`,
`ProfileSet { key, note }`. The lane answers under `lanli::SERVICE`'s name, but
the store and the intake are kurji's now: `<home>/library.spine.redb`, opened
at kurji's boot (`slepau/kurji/src/serve.rs`), carrying the same table shape
(`LanliSchema`). Authors: the loop is the box's (its own
derivation, box-key proof); told and profiles are people's (session and
envelope proof). `op_id`/counter ride every fact; a judgment key already
names the input, so a re-judgment of an unchanged input is one fact.

**Merge.** Registers, LWW by `(counter, author)` per key — facts per b3,
judgments per key (the model is not deterministic; the last word wins,
deterministically by counter — **except that an answer always outranks a
refusal**: answers race answers and refusals race refusals, so a box that
couldn't ask can never overwrite another box's description), told/profile per
their own ids.
`ToldUnset` is a tombstone (the author's `DELETE /kurji/told/{id}`); a later
`ToldSet` under the same id revives. Vectors are **never facts**: f16
sidecars are derived, stay where the bytes are, and a replica re-embeds
or reads numbers; leases are runtime state. No `blobs` policy: the library
places no bytes.

**Materialize. Migrate.** A spine in the home carrying the same
table shape (`LanliSchema`), one transaction per materialize; the index
and facets rebuild from the rows as they already do. A `JudgmentCached`
whose fact set has since moved is still a row — the cache is a cache.
Format 7 is a pre-`family.md` spelling: the savefile is not read, and
lanli's old `<home>/lanli.spine.redb` is not read, not fallen back to and not
backfilled from — the clean cut stage 1 made; `.tmp/lanli` wiped. A re-sweep
rebuilds facts and judgments for
whatever bytes are in kurji; **told, answers and profiles are gone** with
the old world — the one irrecoverable loss of this cut, and the
clean-install rule owns it.

**Tests.** In `slepau/lanli/src/db/`: two in-process spines; a told
written at one box answers at the other; an untell tombstones it on both;
concurrent judgments of one key converge on one row; a refusal never displaces
another box's answer; the facets rebuild identically from the folded tables.
No matrix cell. **Retires:** nothing with a pen; the savefile ladder and
format-7 readers.

## Cross-service hazards

1. **Children reference ids.** kurji's tree entries → media → b3, claims
   → media; progra repo → kurji media; tavla conversations → kurji
   images; lanli told → b3; samn schedule → node ids. Tombstones never
   cascade; a dangling id is a skipped row, and GC needs the marks.
2. **Retention and trim meet marks.** vreji's and samn's sonnerie sweeps,
   `oplog_trim_marks`, kurji's history window and GC, chunk's 32-step
   window: nothing trims inside a live mark's window — the gate is an
   installed base and the live floor (`docs/persistence.md`,
   "Checkpoints, deltas, trim").
3. **Two boxes mint ids.** Where a fact can be authored twice for one
   entity the id must be derivable (kurji records from b3, progra repos
   from the natural key, tavla node keys from content), or the fold makes
   two entities where a person sees one file. A random id in a fact is a
   fork by another name.
4. **Concurrency where losing is material.** progra's refs, zarci's
   stock, knobs' two keepers: LWW picks deterministically, but the
   loser's semantics differ from a serial check. The escape hatch is
   family.md's own: name one writer in the record.
5. **Secrets and visibility.** Facts are plaintext at rest on every
   member box; knobs' `Kind::Secret` values and any service token stay
   out of the fact lane.
6. **A fact may name bytes no box here holds.** Records are everywhere,
   blobs placed; every fold tolerates an absent blob (307 or an honest
   absence), and the safety screen reports shortfall, not failure.
7. **A spined DB never drops a fact row.** No fact says "gone" — there is
   no `FactUnset` — so a writer that stops carrying content keeps its row
   and its dangling id, and every reader tolerates a skipped row
   (`land_sweep`). Tombstones are per service, not a global delete.

## Contradictions found

- **zarci's events have no door.** `Store::push` — the sales events the
  readme and `docs/persistence.md` call the truth — is called only from
  tests: the socket dispatches `products` alone, `ends.rs` is empty,
  `web/apps/zarci` posts no events. The event path needs a door before it
  can be replicated anywhere.
- **zarci's socket is hand-rolled** (`split('/')` + `pop_front`,
  `slepau/zarci/src/socket.rs`), not a `common::resources!` table
  (`docs/best_practices.md` §2) — a burn-down item, one owner at a time.
- **vreji: replicate or not?** `docs/replication.md`'s merge table lists
  vreji as a replicated append-only series; `docs/persistence.md` says
  observation stores stay local, "sonnerie stays a leaf", and "lanli,
  vreji, lasna stay as they are". This record takes the local reading and
  names the stop.

## Open questions

1. Does the family want the activity log answerable at any box (vreji
   replicated), accepting an unbounded series on every member? This
   record says no; confirm.
2. The knobs' settings door still saves the file and commits
   `SettingsSet`; wiring `PUT /auth/settings` to the fact path is the
   named residue, and the box-local restore path for this box's own rows
   is the pool's self-snapshot until a new spelling is chosen.
3. zarci: multi-writer with a visible clamped shortfall, or one writer
   named in the record? This record prefers naming one writer for a shop
   that means "never oversell".
4. progra: the derived `RepoId` and the lost-push list change ids for new
   repos; confirm the clean cut makes that free (it should — no
   pre-family repo survives it).
5. lanli's `told` loss is accepted only because the clean-install rule
   says no installed box is worth keeping. If a real household's told
   rows must survive, that is a migration, not a wave.
