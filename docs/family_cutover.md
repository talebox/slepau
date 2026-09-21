# The cutover — strip, envelope, receiver, then the ground it clears

> **Status: C0–C4 built and green — C4's deletions landed 2026-09-12;
> the full `test fed` run is what is owed (swept 2026-09-21).** It
> owns the row `docs/timeline.md` §5 gives it: the compatibility strip
> list, the fact envelope, the live receiver, the one-writer mailbox,
> marks→GC, then the deletions. C0 (the strip), C1 (the envelope and the
> one-transaction union), C2 (the two-lane receiver, chunk's and auth's
> adapters) and C3 (marks on every seal, the live floor gating the trim;
> **the floor's silence rule corrected 2026-09-11** — a member box with no
> provable floor withholds, see §5)
> are committed (`e9b4f5fd`, `c9398232`, `675984ab`, `e953ec17`) with
> their cells in `test matrix`. C4's routing deletions landed 2026-09-12
> (`c9129b9b`, `18ad25b4`, `0fed6d34`), while `stage`/`demote`/`fenced`
> stay for the one-writer path (item 3); `test e2e` and `test app` are
> green on the merged tree, and a full `test fed` run is still owed
> (§6's run status).
> `docs/family.md` and `docs/replication.md` are the
> design of record and win on what a mechanism is; `docs/best_practices.md`
> binds every wave. `docs/family_client.md` and `docs/family_services.md`
> are the parallel plans this one feeds: their slices consume §3's
> receiver seam and never invent a second envelope or registry.

**The stance. Strip first, then build.** The clean-install rule
(`docs/timeline.md` §0) is literal: every reader of a pre-`family.md`
spelling dies with the tests that pin it — no installed box is worth
keeping and `.tmp/` is wiped. The record this build writes *is* the
`family.md` record; from it on, the record is a compatibility floor.
**Then one envelope, one receiver, one gate.** A replicated fact carries
its author and the committing box's proof; the node hop hands it to the
service that owns the dataset; a member-writable dataset folds at any
member door, a single-writer dataset keeps the mailbox; adoption and
materialization are one transaction; `oplog_trim` drops nothing a live
mark needs. None of it is a fifth wire message — facts ride the HTTP hop
blobs already built.

## 0. Ground truth (verified 2026-09-11)

Every target below was read in the tree, and each wave names it with its
file and symbol. The gaps that set the shape: **marks never ride a sealed head** (`Spine::marks`/`Applied::with_marks` have tests and no
production caller; `common/src/init/backup.rs` seals only the D3 window,
`:630`, `seal_spine`, `:509`); **adoption is two transactions**
(`chunk/db/spine.rs:538`, `auth/db/union.rs:39`, and boot reads rows at
`chunk/db/spine.rs:568` without refolding); **the hop is entry-shaped**
(`Json<Cargo>` at `talebox/src/union.rs:136`, `Intake` at
`common/src/node.rs:366`, no auth intake). The fence is *not* a blocker:
`fenced::check` (`fenced.rs:156`) already passes for a non-blind member
on `write = "member"` (`Doc::writable_by`, `federation.rs:480`).
`K_PUBLIC`/`K_SECRET` are not only sessions — `auth::service::{mint,
verify}` (`service.rs:35-54`) keeps the pair — so only `K_PRIVATE`
(`keys.rs:30-68`) dies with the session path.

## Wave map

| wave | shape | what lands | gate |
|---|---|---|---|
| C0 | parallel, 5 slices | the clean strip: pre-`family.md` readers and their tests deleted | `agent check --warnings`; touched crates' tests; `agent fmt` |
| C1 | serial, 1 agent | the fact envelope and the atomic union (`common` only) | `agent test common` |
| C2 | parallel, 3 slices | the live receiver: node hop, chunk adapter, auth adapter; the lane split | `agent test chunk`, `agent test auth`, `agent test talebox union::`, `test matrix`, then `test fed --m1` |
| C3 | serial, 1 agent | marks on every seal; `oplog_trim_marks` and the live floor | `agent test common`, `agent test pool`, `agent test kurji`, `test matrix` |
| C4 | serial, later | deletions (foreign/307, prefix routing, the home claim) + promise restatement | `test fed`, `test e2e`, `test app` |

**C4 run status, 2026-09-12.** Items 1–2 landed: `foreign()`, `Placement::owner_of`/`Owned`, `Route::Owner` and the home claim (down to its `node` claim kind, its picker and its `config/claims.toml` row) are gone — `c9129b9b`, `18ad25b4`, `0fed6d34`. `/x/{id}` resolves locally, a foreign id 404s at the door, blob 307s stay. Item 3 stands as written (one writer keeps `stage`/`demote`/`fenced`). Item 4's promise 11 restatement and the 2/6 adds are in. `test e2e` and `test app` are green on the merged tree (2026-09-12); `test fed` is owed a full run.

C1 depends on C0 (the envelope must not grow defaults the clean cut
exists to remove). `family_client.md`'s F-waves must not start before C0
lands: C0.5 edits `client/src/conn.rs`, which F2/F3 own.

## 1. C0 — the clean strip

Five file-disjoint slices, one owner per file. Interfaces fixed here:
**`Doc::owner_of` is exactly `single_writer`** (promote it to `pub`; C2's
lane predicate reads it) and `Doc::owner_maps` keeps its `(box keys,
explicit writers)` shape. A slice red only because a sibling has not
landed reports that; the wave is committed whole.

### C0.1 — the record's old mirror and the prefix world

Files: `common/src/federation.rs` (+ tests), `slepau/auth/src/fed.rs`,
`slepau/talebox/src/{doc.rs,web.rs,canon/tests.rs,fed/node.rs}`,
`slepau/talebox/src/web/{plane.rs,tests.rs}`,
`slepau/talebox/tests/it/doc.rs`.

Delete `OldDoc`/`OldNode`/`OldPin`/`OldPolicy`/`OldPolicyTable`/
`OldDataset` and `OldDoc::normalize` (`federation.rs:832-960`) plus
`Doc::from_toml`'s `old` branch (`:743-759`). `NewDoc`/`impl Deserialize
for Doc` (`:762-830`) stay — how a current record's omitted `household`
gets a name, not a pre-`family.md` reader. Delete `Doc::owner_of_prefix`
(`:472`) and `owner_of`'s prefix fallback (`:462-467`). Callers:
`auth/src/fed.rs:779,1343` and `talebox/src/doc.rs:1101,1151` (the
`returning`/`default_owner` concepts go — a single-writer flip writes
`write`, there is no prefix to return to);
`slepau/talebox/src/web/plane.rs:88` re-spells its box lookup over
`doc.node(prefix)` (the id's first quint is a box name; the
dataset-prefix parser is what dies);
`talebox/src/doc.rs::last_sign`/`old_spelling` (`:1827-1861`) goes — with
one record shape there is no rewrite to name.

Tests deleted or rewritten: `federation/tests.rs::old_spelling` (`:241`),
`a_record_in_todays_spelling_parses_and_writes_the_new_one` (`:274`),
`an_old_body_with_no_root_field_keeps_verifying` (`:339`),
`nodes_own_what_they_mint`, `the_exception_table_wins...`, the three
prefix cells (`an_unknown_prefix_is_local_not_a_refusal`,
`a_named_writer_is_that_box...`) rewritten over bare names and `write`,
and `tests/it/doc.rs:302`'s old-spelling show cell. Keep
`Doc::owner_maps` (`:440`): only its prefix caller is a shim; its
override half is the live single-writer authority `Heads::bind_owners` →
`entitled` reads, and its callers (`canon/tests.rs:146`,
`fed/node.rs:253`) do not change.

### C0.2 — pool: the head layout and the name grammar

Files: `pool/src/{head.rs,tests.rs,lib.rs}`, `client/src/pocket.rs` (+
tests). One owner for all pool strip edits; the one-line `K_PRIVATE`
removal in `default_keyring` (`lib.rs:185-195`) is C0.3's change executed
here.

- `Heads::prefix_of` (`head.rs:1104`), `entitled`'s prefix branch
  (`:1031`), `check_name`'s `<prefix>/<service>` arm (`:1088-1091`): a
  name is bare only. **The stage/`Pen` tests hardcode prefixed names**
  (`tests.rs:1937+`, `tuvok/chunk`, `ridif/chunk`) and are rewritten over
  bare names plus an explicit `write`; they are the one-writer mailbox's
  tests and stay.
- `HEAD_FORMAT_PLAIN`/`HEAD_FORMAT_APPLIED` (`:45,54`),
  `Applied::head_format` (`:405`), `verify_any`'s
  `format < head_format()` branch (`:560`): one `HEAD_FORMAT: u32 = 3`
  stays; `> HEAD_FORMAT` refuses as `FromTheFuture`, anything else as
  `PoolError::Format`. `snapshot_chunks` (`lib.rs:1255`) writes
  `format: HEAD_FORMAT`.
- **The in-band marks key is compat, not the live format** — it exists so
  `head_applied` can parse a plain ops map. Delete `MARKS_KEY`,
  `Marks::encode/decode`, and `Applied`'s custom serde (`:285-308`);
  `Applied` derives as `{ ops, marks }` (`marks` defaulted/skipped when
  empty); `Applied::size` (`:340`) counts that shape.
  `Head::signing_payload` (`:493`) must emit today's bytes by calling
  `applied.sign_into` then `marks.sign_into` — pin with a byte test.
  `head_applied` reads `head.applied.ops`; `conn.rs` does not move.
- Delete `tests.rs::an_old_readers_applied_window_survives_the_marks`
  (`:1065`) and the format-1 literals (`:239`, `:896`);
  `a_head_with_no_marks_refuses_nothing` keeps its job at format 3.

### C0.3 — the shared-key session path (and K_PRIVATE)

Files: `slepau/auth/src/{session.rs,ends/mod.rs,keys.rs,serve.rs,test_env.rs,bin/gen_key.rs,validate/mod.rs}`,
`common/src/utils.rs`, `common/src/conf.rs` (tests),
`slepau/talebox/src/first_boot.rs`,
`slepau/talebox/tests/it/{first_boot.rs,node/mod.rs}`, `config/names.toml`.
(`pool/src/lib.rs` is C0.2's; `common/src/utils.rs` is this slice's alone,
and drops the plaintext-knobs comment C0.4 would touch.)

Delete `session::resolve`'s `iss.is_empty() || iss == ISSUER` branch
(`:186-190`), `ISSUER` (`:56`), `ends::mint`'s no-record fallback and
`mint_with(..., None)`'s arm (`:208-212`), and
`the_old_token_path_still_reads` (`:313`). A box with no record refuses
to mint — first boot signs the record before any login. **Keep
`validate::KP`, `Signer`, the footer/domain, and
`auth::service::{mint,verify}`**: service tokens keep the shared pair.
`keys.rs` stops minting `K_PRIVATE` (`present`, `generate`,
`GeneratedKeys` — two files, not three);
`first_boot::default_config`, `common::utils::K_PRIVATE`, the `conf.rs`
declaration test, and `config/names.toml` follow; `tests/it` that assert
`private.k` is minted assert it is not.

### C0.4 — the plaintext-backup boot rung

Files: `common/src/init/{mod.rs,backup.rs}`, `common/src/spine/boot.rs`,
`common/src/knobs/tests.rs`.

Delete `init_at`'s `newest_backup` rung (`init/mod.rs:125`) and
`newest_backup` (`:324`); `ladder_at`'s rung (`spine/boot.rs:66`); the
`plaintext_copies`/`plaintext_keep`/`keep`/`legacy_backup`/`prune_backups`
lane (`backup.rs:121-140,889-945`) and its call sites
(`backup.rs:181-240`); the `storage.plaintext_copies`/
`storage.plaintext_keep` knobs and tests. The ladder becomes savefile →
pool head → empty; `init::read_db` stays — the one-time transplant from
this build's own export, not a pre-`family.md` spelling. Same class one
layer down: `spine::seal::fold_pool_head`'s legacy plain-Data branch
(`seal.rs:192-211`) and `spine/boot.rs::a_legacy_plain_head_still_parses`
(`:221`) go too; a `spine_seal`-less object becomes `HeadError::Parse`
(refuse to boot). Stop and report if a non-pool caller needs plain heads.

### C0.5 — `Cargo`'s `Entry` default

Files: `client/src/{union.rs,journal.rs,conn.rs}`,
`client/src/journal/tests.rs`, `slepau/chunk/src/union.rs`,
`slepau/talebox/src/union.rs`, `slepau/auth/src/db/union.rs` (tests),
`slepau/talebox/src/fed/tests/{matrix.rs,matrix/auth.rs}`.
(`client/src/pocket.rs` is C0.2's; `conn.rs`'s `head_applied` call does
not move.)

Delete the `E = Entry` defaults on `Carried`/`Cargo`
(`client/src/union.rs:143,151`) so every cargo names its payload — the
fact lane `Cargo<Fact<O>>`, the entry lane `Cargo<Entry>`. Mechanical,
~15 sites (`git grep -n 'Cargo>\|Cargo<\|Carried>\|Carried<'`).

**Audit sweep, decided per row in the same commits.** Pre-`family.md`
readers the timeline does not name: chunk's `db/fold.rs::legacy_name`
(`:72`)/`Write.legacy` (`:100`) and its two tests (`:513,530`) — delete,
no op without an id can exist after the wipe; auth's `Stamped.counter`
serde default (`db/spine.rs:258`) — delete, keep the `op_id` hash shape
pinned. A default that encodes live semantics (`Op.base: None` =
create) stays.

Gate: each slice's `agent test <crate>`, then aggregate
`agent check --warnings`, the touched crates' tests, `agent fmt`; run
`test matrix` once at the seam (cheap, catches a `Doc` shape accident).

## 2. C1 — the fact envelope

**Decision: `Fact` gains a proof field; ops do not embed signatures; the
committing box signs, the receiving node verifies.**

`replication.md`'s Idempotence says "every fact carries its device
signature". The code cannot deliver that honestly: `Entry`'s signature
covers `resource`/`value`/`base`/`queued_at`, none of which survive into
chunk's or auth's `Op`, and a third box could not verify them from an
op. So the committing box signs the fact with the key the HTTP hop
already authenticates with (`talebox::blob::Plane::caller`), and device
attribution stays at the door (`auth::device::attribute` for chunk relay,
the session for auth's doors). C1 amends `replication.md`'s sentence to
say exactly that.

```rust
// common/src/spine/facts.rs
pub const FACT_DOMAIN: &[u8] = b"talebox-fact-v1";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Proof {
    #[serde(with = "hex::serde")] pub node: [u8; 32],
    #[serde(with = "hex::serde")] pub sig: [u8; 64],
}

pub struct Fact<O> {
    pub author: String,
    pub op: O,
    /// `None` only on a fact minted by a spine with no key (tests).
    pub proof: Option<Proof>,
}
```

`Proof::sign(&pool::head::NodeKey, author, &impl Serialize)` and
`Proof::verify(&self, author, &impl Serialize)`: payload
`FACT_DOMAIN ‖ len(author) ‖ author ‖ len(op-json) ‖ op-json`, where
`op-json = serde_json::to_vec(op)` — the canonical-bytes convention
auth's `op_id` uses; a byte-identity test pins it (best_practices §6.5).

`common/src/spine/mod.rs`: `OpEntry` (`:183`) gains
`proof: Option<Proof>` so `facts()` returns it after a reboot;
`Spine::sign_facts_with(NodeKey)` installs the box key once (each
service's `spine::boot` calls it with `NodeKey::load(K_NODE)`);
`commit_txn` attaches one proof per op when a key is installed;
`apply_facts` verifies `Some(proof)` and, **when a signer is installed
(i.e. production)**, refuses an unsigned fact. Enrollment
(`doc.node_by_key`) is the receiving face's check, not the spine's.

The author-local counter stays in the op, where the folds read it:
auth's `Stamped.counter` is the pattern, and `next_counter`
(`auth/db/spine.rs:544`) is promoted to
`Spine::next_counter(&self, author) -> u64` (max over this log's facts by
that author, + 1). `(author, op_id)` remains the whole identity.

Gate: `agent test common`.

## 3. C2 — the live receiver

**The lane.** In `slepau/talebox/src/union.rs`:

```rust
enum Lane { Mailbox, Fold }
/// Mailbox iff the record names exactly one writer (or there is no
/// record — a federation of zero is chapter 2). member, root and several
/// named writers merge by design.
fn lane(doc: Option<&Doc>, dataset: &str) -> Lane;
```

After C0.1 the predicate is
`doc.and_then(|d| d.owner_of(dataset)).is_some()`; unit tests enumerate
member/root/one/list/no-doc.

**The wire.** `Offer`/`Want` do not move — they are `(user, op_id)`
lists. Only `Cargo` differs, by type: `Cargo<Entry>` on the mailbox lane,
`Cargo<Fact<serde_json::Value>>` on the fold lane. `cargo_endpoint`
extracts `Json<serde_json::Value>`, reads `dataset`, asks `lane`, parses
the body as that lane's type (422 naming dataset and lane on failure);
the sender sets `Carried.user = fact.author` and a mismatch refuses.
`offer_endpoint` asks `intake.seen` on the mailbox lane and
`intake.facts_held()` on the fold lane — the same `client::union::wanted`
either way.

**The trait.** `common/src/node.rs::Intake` grows the facts face with
defaults ("not a folder"), so one registry stays one (the `canon` doc
already argues this at `:417-422`):

```rust
/// The facts this box holds for the dataset, as union names.
fn facts_held(&self) -> Option<Vec<Held>> { None }
/// The facts `want` names, as JSON `Fact<O>` values — the node cannot
/// name a slepau's op type. Built the way `Spine::cargo` builds one.
fn facts_cargo(&self, want: &[Held]) -> Option<Vec<serde_json::Value>> { None }
/// Parse, verify, adopt, fold, materialize — the receiver's one call.
fn adopt_facts(&self, facts: &[serde_json::Value])
    -> Result<usize, common::error::Error> { Err(Error::refused(…)) }
```

Each adapter does, per fact: `serde_json::from_value::<Fact<Op>>`;
`proof.verify(author, op)` else `Error::Invalid`; `proof.node` enrolled
in `Plane::doc()` else `Error::Refused`; then `spine.union_facts_with`
(§4); then swap in-memory state and broadcast one resource ping. A
malformed or forged fact refuses the whole cargo; the carrier keeps it
(`Landing::outcome = None`), the loud direction promise 2 wants.

**The splices.**

- **chunk.** `chunk/src/relay.rs::Relay` holds `LockedAtomic<DB>`:
  `facts_held`/`facts_cargo` read `db.spine().held()/.cargo(&want)`; the
  new `db::spine::adopt_facts` then `db::spine::reload` (a fresh export, so a
  row no fact can speak for survives the fold) and a
  ping. A client entry landing here is unchanged — `Relay::take` →
  `socket::write_journaled` (`chunk/src/socket.rs:777`) → `DB::commit` →
  `Spine::commit`, which now attaches the proof; **that is the client
  write becoming a fact.**
- **auth.** New `slepau/auth/src/relay.rs::AuthRelay` over
  `LockedAtomic<DBAuth>`, registered in `auth/serve.rs::build`. Its
  `adopt_facts` parses to `Fact<Stamped>`, calls a new
  `DBAuth::absorb_facts(&mut self, &[Fact<Stamped>])` (body: `absorb`,
  `db/union.rs:39`, through the atomic call), then re-projects
  `revoke::merge`/`device::publish`/`push` as boot does
  (`serve.rs:296-310`).
- **the hop.** `talebox/src/union.rs` gains
  `pub async fn deliver_facts(node, plane)` beside `deliver_held`, called
  from `fed/transport.rs::beacons` (`:919-939`) each tick: offer
  `facts_held()` for the fold-lane datasets, ship `facts_cargo(&want)` to
  each live peer (record boxes minus `mobile` and the down set), land
  answers through `Landing`.

**The one-writer mailbox (kept, not rebuilt).** For `Write::Boxes([one])`
nothing changes: `allowed`'s `fenced::check` refuses a non-writer, so a
non-writer never folds; the carrier path (`common::stage`,
`client::demote`, `talebox::union::{deliver_held, heard}`,
`Plane::stages`) remains the mailbox, and the pen applies entries through
`Intake::take`. C2 adds the coverage cell: a member dataset never reaches
`stage::decide` as `Staged`, and a single-writer cargo at a non-writer is
still `Fenced`.

**Tests.** `talebox/src/union/tests.rs`: lane enumeration; a fold cargo
folds through a fake intake; a mailbox cargo still calls `take`; author
mismatch and bad proof refuse. chunk/auth: adopt is idempotent, pings
once, replay lands nothing. Matrix: `live_receiver` (two in-process boxes
with node keys, one member dataset, fact offered and adopted through the
real endpoints) and a mailbox cell. Then `test fed --m1`.

## 4. One transaction (lands inside C1/C2)

`apply_facts` and the row write-back are two durable transactions and
boot trusts rows (`chunk/db/spine.rs:568`); a crash between them leaves
rows behind the log. Add to `common/src/spine/mod.rs`:

```rust
/// Append `facts`, fold, and write the fold's row diff — one durable
/// transaction. `rows_for` gets the transaction (pre-write state), the
/// fresh facts, and the fold.
pub fn union_facts_with<F>(&self, facts: &[Fact<S::Op>], rows_for: F)
    -> Result<(usize, S::Data), String>
where F: FnOnce(&redb::WriteTransaction, &[Fact<S::Op>], &S::Data)
    -> Result<S::Rows, String>;
```

Body: known-set + append; read the canonical set from the *same* write
transaction (`oplog_since` grows a `_txn` twin); `S::fold`; `rows_for`;
`S::apply_rows(txn, &rows)`; commit. chunk moves `materialize`'s body
(`db/spine.rs:455-532`) behind `rows_for`; auth moves
`refold_from`/`rows_against` (`db/union.rs:62-120`). Keep `materialize`
as the repair entry point. Tests: after `union_facts_with`, drop and
reopen the spine and assert rows already fold the log without a
`materialize` call; pin today's gap red-first.

## 5. C3 — marks gate GC

**Who records them.** C3 gives `with_marks` its missing caller: in
`seal_spine` (`common/src/init/backup.rs:509-539`),
`applied(conf).with_marks(sealer.marks())` (the `Sealer` exposes its
spine's `marks()`, `facts.rs:248`), so every sealed head carries coverage
`accept_locked` already merges and rollback-checks. **The live half** is
liveness plus heads: `Plane::live_peers()` / `talebox::fed::Node::down()`,
and `Heads::latest_by(dataset, peer_key)` (`pool/src/head.rs:1426`) answers
what each live peer last sealed.

**The floor**, new in `pool/src/head.rs`:

```rust
pub struct LiveMarks { pub floor: Marks, pub complete: bool }
impl Heads {
    /// Per author, the **minimum** mark among `keys`; `complete: false`
    /// when a live peer has no believable head (silence is not a claim —
    /// Marks::rollback's own rule).
    pub fn live_marks(&self, dataset: &str, keys: &[[u8; 32]])
        -> PoolResult<LiveMarks>;
}
```

The caller maps live names → keys through `common::node::doc()`.

**The gate.** Replace `oplog_trim(cutoff_secs)` with:

```rust
/// Drops each author's facts below `keep_from`, the newest installed
/// base, and the live floor — nothing else. `floor: None` = no record in
/// force; a member box is always `Some`, and an empty floor withholds.
/// With no base nothing drops. Wall time is not a reason to drop truth.
pub fn oplog_trim_marks(&self, keep_from: u64, floor: Option<&Marks>)
    -> Trimmed;

pub struct Trimmed { pub dropped: usize, pub withheld: Vec<(String, u64)> }
```

One walk counts each author's ordinal; an entry drops iff a **base**
installed at or after its seq covers it, `seq < min(keep_from, base.seq)`,
and (`floor` is `None` or `ordinal <= floor.get(author)`). An author the
floor does not name is withheld entirely; **with no base nothing drops**
(every author withheld, `dropped: 0`) — a schema that cannot fold over its
base keeps its facts, a visible disk cost and never silent corruption.
`checkpoint_at` stops dropping seqs itself; the seal lane installs the
base and then calls `oplog_trim_marks(cp.seq, floor)` — one trim, one
gate; kurji's `DB::trim_oplog` (`db/def.rs:2415`) becomes the same call
(and withholds until kurji's schema grows a `fold_over`).

**When the gate withholds.** `Trimmed::withheld` lists
`(author, mark_needed)`; the seal lane logs one `info!` per author, and
vreji's per-author replica currency (`slepau/vreji/src/safety.rs`, the
row wave 1e names) is the human surface. Nothing errors — a withheld
trim is the system working.

**Tests.** Common unit: A holds three anna facts and one john fact, B
holds only anna #1; A's floor from B's head is `{anna:1, john:silent}`,
so after a checkpoint anna #1 goes and anna #2/#3 and john's stay; a peer
with no head withholds all; with no base nothing drops at all
(`a_trim_without_a_base_drops_nothing`), and a base caps the cut
(`a_base_caps_the_trim`). The fold after a trim is the fold of the whole
(`the_fold_after_a_trim_is_the_fold_of_the_whole`), a trimmed auth spine
still folds its roster (`a_trimmed_spine_still_folds_the_roster`), auth's
seeded fold is exact against the whole (`fold_over_is_the_fold_of_prefix_and_tail`),
a restored spine reports the head's marks
(`a_restored_spine_reports_the_heads_marks`), and the matrix cell
`trim_keeps_the_fold` runs it over two in-process boxes with real
`Heads`. Gate: `agent test common`, `agent test pool`, `agent test
auth`, `test matrix`.

**Corrected 2026-09-11 (W6's live leg).** The first spelling read a
member box with nothing live as `None` too — "no wire, no peers" — so a
founding box's very first seal dropped its whole log: the imported
roster included, leaving its own union receiver to rebuild a blank
founder and a joiner nothing to fold. The rule is now the one
`docs/replication.md` already states: the union of *live* marks is the
oldest thing anyone still needs, and zero live heads is not a claim of
zero. `live_floor` answers `None` only for a box with no record in
force; every member box gets a floor, and an unprovable one is empty —
every author withheld, nothing dropped
(`common::init::backup::tests::a_member_with_no_live_floor_keeps_its_facts`).
The cost is deliberate and named: a single-box family keeps its log
until a live peer's seal covers it.

**The base (2026-09-11, the snapshot road).** Even a proving floor is not
enough to drop truth the box itself may still fold: `union_facts_with`
reads the live log, and auth's row write replaces the roster with that
fold — so a trim in front of a box's own refold blanks what the trim
covered. The checkpoint's `Data` is now the fold's base, kept durably (one
row, newest only, in the spine's `BASE` table), and `Fold::fold_over(base,
tail) -> Option<Data>` folds the surviving tail onto it (`None` is a
schema's honest "I cannot", which no one must paper over). The seal lane
probes, cuts the spool and records the base **before** the trim, so a
crash between leaves untrimmed facts, never an unfolded base. Auth's
`fold_over` is exact against the whole log by construction (its `AuthData`
carries the ordering witness the seeded fold rests on; the fuzz cell
splits prefix/tail both ways). kurji, with no `fold_over` yet, trims
nothing — its disk cost is the named burn-down.

A restored spine also seeds its dropped-marks ledger from the restored
head (`Spine::seed_marks`), so a pool-head restore no longer regresses the
marks it will seal under; every spine service's restore is wired — auth,
chunk, kurji, progra and zarci take their head's marks through
`ladder_with_marks` and seed them (the review's Q2, fixed 2026-09-11).

## 6. C4 — the deletions (hooks now)

After C2 is green on `test fed --m1`. Serial, one owner per file, gated
on `test fed`, `test e2e`, `test app` — once. **Items 1–2 built
2026-09-12** (see the wave map's run status); item 3 stands; item 4's
promise 11 and the 2/6 adds landed with them.

1. **Prefix routing, `foreign()`, page 307s.** **Built 2026-09-12.** Delete
   `slepau/talebox/src/web/plane.rs::foreign` (`:208`),
   `Placement::owner_of` and `enum Owned` (`:56-108`), `Route::Owner`
   (`web.rs:363`) and its serve arm
   (`web.rs:~300`), and `route()`'s `foreign` call (`:426`). `/x/{id}`
   stays, a local lookup across replicated indexes (`Route::Resolve`); a
   foreign id resolves locally or 404s. Blob 307s (`Route::Holder`,
   `slepau/talebox/src/web/plane.rs:161+`) stay — the only "dial another
   box" left. Tests that die:
   `a_foreign_prefix_goes_to_its_owner_with_a_307`,
   `the_first_id_in_the_path_decides_not_the_last`,
   `a_universal_link_to_a_foreign_id_goes_to_its_owner`; rewrite the
   no-address/blind-owner cells over local resolution and re-aim
   `tests_dialed.rs`'s foreign rows at `Route::Proxy | Route::Resolve`.
2. **The homing claim.** **Built 2026-09-12**, down to the `node` claim
   kind, `is_node_name`, `Claims.svelte`'s picker and the `home` row in
   `config/claims.toml` (`18ad25b4`, `0fed6d34`). `CLAIM_HOME` (`auth/lib.rs:69`), `home_parse`,
   `UserClaims::home`, `DBAuth::user_home`, `mint_with`'s home claim
   (`ends/mod.rs:126-137,186-188`) — the last consumer of a prefix.
3. **`stage`/`demote`/`fenced` stay for one writer.** `replication.md`
   step 7 keeps the single-writer fence (samn is the live example), so no
   module dies while `Write::Boxes([one])` exists; C4 deletes their
   multi-writer reachability — already structural after C2 — proves it
   with the coverage cell, and names the trigger for the wholesale
   deletion (no single-writer dataset left) so it cannot rot.
4. **Promises, same commits.** `docs/promises.toml` + the guard
   (`slepau/talebox/tests/it/promises.rs::every_test_named_as_keeping_a_promise_is_in_the_tree`):
   promise 11 loses `a_universal_link_to_a_foreign_id_goes_to_its_owner`
   and its `says` gains "resolves from replicated indexes at any box,
   with blob 307s the only redirect"; promise 2's covers gain the union
   receiver's cell (the member path is no longer staging) while the
   demote cover stays tied to the mailbox; promise 6 keeps
   `client/src/demote/tests.rs` only as the mailbox's copy rule and adds
   `chunk/src/db/fold.rs`'s conflict property; promise 17 keeps the pen
   covers that survive for one writer. `agent test talebox promises::` is
   part of the gate. If a promise's meaning moves, amend `says` and
   `docs/talebox_plan.md`'s prose together.

## 7. What this wave makes provable (the camping trip)

Item 3 — writes anywhere, every box folds the same facts, one conflict
copy — is C2's: matrix cells `live_receiver` +
`engine_convergence`/`chunk_fold`, then `test fed --m1` and `fed_walk_3`,
with the trip as the human confirmation. Item 6's custody half is C0.3's
(the shared-key fallback was the only path that ignored the record):
`fed_walk_2` plus `auth/db/union.rs`'s revocation test. Item 8 is C2's
receiver + mailbox cells and, at C4, `test e2e` and `fed_walk_3/5`. Item
9's "no re-sign to boot" is C0's plus first boot signing once and `test
fed` ending on `doc show`. Item 2 waits on `docs/family_client.md`.

## 8. Contradictions found (findings, not footnotes)

1. **Marks never ride a sealed head today.** Wave 2 landed the type, not
   the live seal. C3 is a build, not a wiring.
2. **`family_services.md` row 4 says "one transaction"; chunk's
   `adopt_facts` was two.** **Resolved 2026-09-11 by C1/C2**:
   `Spine::union_facts_with` appends, folds and applies the schema's row diff
   in one durable transaction, and chunk's and auth's adapters both go
   through it; the red-first cell reopens the spine and finds the rows
   already folding the log.
3. **The timeline calls `owner_maps` a shim; it is not.** Only its prefix
   caller is (`federation.rs:466`); its override half is the live
   single-writer authority `Heads::entitled` reads.
4. **`MARKS_KEY` is listed for deletion and is how format 3 encodes
   marks.** C0.2's resolution: the mechanism stays; the in-band key is a
   compat encoding for `head_applied`'s map parse and dies with it.
5. **`common::stage`/`client::demote`/`common::fenced` are listed as
   deletions and are the one-writer mailbox.** `replication.md` step 7
   keeps the single-writer path; G7 qualifies "for multi-writer
   datasets". The plan keeps them, proves the member lane never reaches
   them, and names the trigger for the wholesale deletion.
6. **`docs/family_client.md` says `client::demote` retires with the
   cutover; `client/src/journal.rs:864-902` calls
   `demote::plan`/`execute` on every `Journal::drain`** — the mailbox's
   run-folder. It retires with the mailbox, not with C4's routing
   deletions.

## 9. Open questions

- **`facts = N` and the offer set.** C2 offers among all live members,
  over-satisfying `"everywhere"` and any count at the cost of more copies
  than promised; whether a count narrows the offer set is
  `family_services.md`/G3's shape, and the receiver does not depend on it.
- **The counter's home.** Promoting `next_counter` to `Spine` is the
  plan; an op-local counter with another name is one small commit to
  reconcile and the envelope does not move.
- **Blind boxes and `facts = "everywhere"`.** Tiering already excludes
  them from writing and plaintext; whether a blind box should *relay*
  facts as ciphertext cargo is required by no promise, and C2 refuses at
  the fence.
